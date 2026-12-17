use anyhow::{Context, Result, bail, ensure};
use opencode_ai::{
    Client, Message, Model, Provider, Request, ReqwestTransport, Tool, providers::*,
};
use reqwest::{RequestBuilder, Url};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
    time::Duration,
};

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Credentials {
    pub key: String,
    pub headers: BTreeMap<String, String>,
}

#[derive(Deserialize)]
pub struct Settings {
    pub provider: String,
    pub base: String,
    pub model: String,
    pub temperature: Option<f64>,
    pub max_tokens: u64,
    pub effort: String,
    pub mcp: Option<String>,
    #[serde(default)]
    pub auto_read: bool,
    #[serde(default)]
    pub plugins: bool,
    #[serde(default)]
    pub directory: String,
}

pub fn check_endpoint(url: &str, local: bool) -> Result<()> {
    let u = Url::parse(url)?;
    let lan = match u.host() {
        Some(url::Host::Ipv4(a)) => a.is_private() || a.is_loopback(),
        Some(url::Host::Ipv6(a)) => a.is_unique_local() || a.is_loopback(),
        _ => false,
    };
    ensure!(
        u.username().is_empty()
            && u.password().is_none()
            && u.query().is_none()
            && u.fragment().is_none()
            && (u.scheme() == "https" || (local && lan && u.scheme() == "http")),
        "Use HTTPS or a private IP for local Ollama"
    );
    Ok(())
}

#[allow(deprecated)] // The upstream SDK uses ring on Android.
pub fn http() -> Result<reqwest::Client> {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    if let Some(c) = CLIENT.get() {
        return Ok(c.clone());
    }
    let _ = rustls::crypto::ring::default_provider().install_default();
    let roots = rustls::RootCertStore::from_iter(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let tls = rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let c = reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(120))
        .timeout(Duration::from_secs(300))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    Ok(CLIENT.get_or_init(|| c).clone())
}

pub struct Api {
    pub cfg: Settings,
    pub auth: Credentials,
}
impl Api {
    pub fn validate(&self) -> Result<()> {
        let s = &self.cfg;
        check_endpoint(
            &s.base,
            s.provider == "ollama" && self.auth.key.is_empty() && self.auth.headers.is_empty(),
        )?;
        ensure!(
            (1..=131072).contains(&s.max_tokens)
                && s.temperature.is_none_or(|t| (0.0..=2.0).contains(&t)),
            "Invalid generation options"
        );
        Ok(())
    }
    pub fn client(&self) -> Result<Client> {
        Ok(Client::builder()
            .transport(Arc::new(ReqwestTransport::new(http()?)))
            .build()?)
    }
    pub fn model(&self) -> Result<Model> {
        self.validate()?;
        let s = &self.cfg;
        ensure!(!s.model.trim().is_empty(), "Model ID required");
        let p: Provider = match s.provider.as_str() {
            "openai" => openai::OpenAi::from_env().into(),
            "anthropic" => anthropic::Anthropic::from_env().into(),
            "google" => google::Google::from_env().into(),
            "openrouter" => openrouter::OpenRouter::from_env().into(),
            "groq" => groq::Groq::from_env().into(),
            "xai" => xai::Xai::from_env().into(),
            "mistral" => mistral::Mistral::from_env().into(),
            "deepseek" => deepseek::DeepSeek::from_env().into(),
            "custom" | "ollama" => openai_compatible::OpenAiCompatible::new(&s.base).into(),
            _ => bail!("Unknown provider"),
        };
        let mut p = if self.auth.key.is_empty() {
            p.no_auth()
        } else {
            p.api_key(self.auth.key.clone())
        };
        for (k, v) in &self.auth.headers {
            p = p.header(k, v)
        }
        Ok(p.base_url(s.base.trim_end_matches('/'))
            .try_model(s.model.clone())?)
    }
    pub fn request(
        &self,
        messages: Vec<Message>,
        system: &str,
        tools: Vec<Tool>,
    ) -> Result<Request> {
        let mut r = Request::messages(self.model()?, messages)
            .system(system)
            .max_tokens(self.cfg.max_tokens)
            .tools(tools);
        if let Some(t) = self.cfg.temperature {
            r = r.temperature(t)
        }
        if !self.cfg.effort.is_empty() {
            r = r.reasoning_effort(self.cfg.effort.as_str())
        }
        Ok(r)
    }
    fn auth(&self, mut r: RequestBuilder) -> RequestBuilder {
        let key = &self.auth.key;
        r = match self.cfg.provider.as_str() {
            "anthropic" => r
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01"),
            "google" => r.header("x-goog-api-key", key),
            "server" if !key.is_empty() => r.basic_auth("opencode", Some(key)),
            _ if !key.is_empty() => r.bearer_auth(key),
            _ => r,
        };
        for (k, v) in &self.auth.headers {
            r = r.header(k, v)
        }
        r
    }
    pub async fn models(&self) -> Result<Value> {
        self.validate()?;
        let url = format!("{}/models", self.cfg.base.trim_end_matches('/'));
        let body = response(self.auth(http()?.get(url))).await?;
        let data = body["data"]
            .as_array()
            .or_else(|| body["models"].as_array())
            .context("No model list")?;
        Ok(json!(
            data.iter()
                .filter_map(|m| m["id"].as_str().or_else(|| m["name"].as_str()))
                .map(|s| s.trim_start_matches("models/"))
                .collect::<Vec<_>>()
        ))
    }
    pub async fn remote(
        &self,
        session: &mut crate::db::Session,
        text: &str,
        mode: &str,
    ) -> Result<String> {
        self.validate()?;
        let base = self.cfg.base.trim_end_matches('/');
        let client = http()?;
        let id = match session.remote()? {
            Some(key) => {
                let (origin, id) = key.rsplit_once('|').context("Invalid session")?;
                ensure!(origin == base, "Start a new session for this server");
                id.to_string()
            }
            None => {
                let mut data = json!({"agent":mode});
                if !self.cfg.directory.is_empty() {
                    data["location"] = json!({"directory":self.cfg.directory})
                }
                let created = response(
                    self.auth(client.post(format!("{base}/api/session")))
                        .json(&data),
                )
                .await?;
                let id = created["data"]["id"]
                    .as_str()
                    .context("Server returned no session ID")?;
                session.set_remote(&format!("{base}|{id}"))?;
                id.to_owned()
            }
        };
        ensure!(
            id.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
            "Invalid session ID"
        );
        let path = format!("{base}/api/session/{id}");
        for (suffix, body) in [
            ("agent", json!({"agent":mode})),
            ("prompt", json!({"text":text})),
        ] {
            response(
                self.auth(client.post(format!("{path}/{suffix}")))
                    .json(&body),
            )
            .await?;
        }
        response(self.auth(client.post(format!("{base}/api/experimental/session/{id}/wait"))))
            .await?;
        let list =
            response(self.auth(client.get(format!("{path}/message?order=desc&limit=20")))).await?;
        let mut parts = Vec::new();
        for m in list["data"].as_array().context("Missing messages")? {
            if m["type"] == "user" {
                break;
            }
            if m["type"] == "assistant"
                && let Some(content) = m["content"].as_array()
            {
                parts.push(
                    content
                        .iter()
                        .filter(|v| v["type"] == "text")
                        .filter_map(|v| v["text"].as_str())
                        .collect::<String>(),
                )
            }
        }
        parts.reverse();
        let reply = parts.join("\n");
        ensure!(
            !reply.trim().is_empty(),
            "No remote answer. Check server permissions"
        );
        Ok(reply)
    }
}

pub async fn response(request: RequestBuilder) -> Result<Value> {
    let mut res = request
        .send()
        .await
        .map_err(|_| anyhow::anyhow!("Network error"))?;
    ensure!(res.status().is_success(), "HTTP {}", res.status());
    let mut bytes = vec![];
    while let Some(b) = res.chunk().await? {
        ensure!(bytes.len() + b.len() < 4_194_304, "Response too large");
        bytes.extend_from_slice(&b)
    }
    if bytes.is_empty() {
        return Ok(Value::Null);
    }
    Ok(serde_json::from_slice(&bytes)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endpoints() {
        assert!(check_endpoint("http://192.168.0.1:11434/v1", true).is_ok());
        assert!(check_endpoint("http://example.com", true).is_err());
        assert!(check_endpoint("https://user:secret@example.com", false).is_err());
    }
    #[test]
    fn providers() -> Result<()> {
        for (name, model) in [
            ("openai", "gpt-4.1"),
            ("anthropic", "claude-sonnet-4-5"),
            ("google", "gemini-2.5-flash"),
            ("openrouter", "openai/gpt-4.1"),
            ("groq", "qwen"),
            ("mistral", "mistral-large-latest"),
            ("xai", "grok-4"),
            ("deepseek", "deepseek-chat"),
            ("ollama", "llama3"),
            ("custom", "example"),
        ] {
            let cfg = serde_json::from_value(
                json!({"provider":name,"base":"https://example.test/v1","model":model,"effort":"","max_tokens":100}),
            )?;
            let api = Api {
                cfg,
                auth: Credentials {
                    key: "test".into(),
                    ..Default::default()
                },
            };
            let req = api.request(vec![Message::user("test")], "system", vec![])?;
            api.client()?.compile_request(&req)?;
        }
        Ok(())
    }
}
