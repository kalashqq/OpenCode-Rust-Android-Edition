use crate::provider::{check_endpoint, http};
use anyhow::{Context, Result, ensure};
use opencode_ai::Tool;
use serde_json::{Value, json};

pub struct Mcp {
    url: String,
    session: Option<String>,
    version: String,
    id: u32,
    names: Vec<String>,
}

impl Mcp {
    pub async fn connect(url: String, tools: &mut Vec<Tool>) -> Result<Self> {
        check_endpoint(&url, false)?;
        let mut server = Self {
            url,
            session: None,
            version: "2025-06-18".into(),
            id: 0,
            names: vec![],
        };
        let init=server.send("initialize",json!({"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"opencode-mobile","version":"0.1.0"}})).await?;
        server.version = init["protocolVersion"]
            .as_str()
            .context("Missing MCP version")?
            .into();
        server.send("notifications/initialized", json!({})).await?;
        let list = server.send("tools/list", json!({})).await?;
        for item in list["tools"]
            .as_array()
            .context("Missing MCP tools")?
            .iter()
            .take(32)
        {
            let name = item["name"].as_str().context("Missing tool name")?;
            ensure!(
                name.len() <= 60
                    && name
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "_-".contains(c)),
                "Unsupported MCP name"
            );
            server.names.push(name.to_string());
            tools.push(Tool::raw(
                format!("mcp_{name}"),
                item["description"].as_str().unwrap_or(name),
                item["inputSchema"].clone(),
            ));
        }
        Ok(server)
    }
    pub async fn call(&mut self, name: &str, args: &Value) -> Result<String> {
        ensure!(self.names.iter().any(|n| n == name), "Unknown MCP tool");
        Ok(self
            .send("tools/call", json!({"name":name,"arguments":args}))
            .await?
            .to_string())
    }
    async fn send(&mut self, method: &str, params: Value) -> Result<Value> {
        self.id += 1;
        let notify = method.starts_with("notifications/");
        let mut data = json!({"jsonrpc":"2.0","method":method,"params":params});
        if !notify {
            data["id"] = json!(self.id)
        }
        let mut req = http()?
            .post(&self.url)
            .header("Accept", "application/json, text/event-stream")
            .json(&data);
        if self.id > 1 {
            req = req.header("MCP-Protocol-Version", &self.version)
        }
        if let Some(s) = &self.session {
            req = req.header("Mcp-Session-Id", s)
        }
        let mut res = req.send().await?.error_for_status()?;
        if self.id == 1 {
            self.session = res
                .headers()
                .get("Mcp-Session-Id")
                .and_then(|s| s.to_str().ok())
                .map(String::from)
        }
        if notify {
            return Ok(Value::Null);
        }
        let mut bytes = Vec::new();
        let mut offset = 0;
        while let Some(chunk) = res.chunk().await? {
            ensure!(
                bytes.len() + chunk.len() < 2_000_000,
                "MCP response too large"
            );
            bytes.extend_from_slice(&chunk);
            while let Some(pos) = bytes[offset..].iter().position(|c| *c == b'\n') {
                let line = &bytes[offset..offset + pos];
                offset += pos + 1;
                if let Some(s) = line.strip_prefix(b"data:")
                    && let Ok(v) = serde_json::from_slice::<Value>(s)
                    && v["id"] == self.id
                {
                    return v.get("result").cloned().context("MCP failed");
                }
            }
        }
        let v: Value = serde_json::from_slice(&bytes)?;
        ensure!(v["id"] == self.id, "Unexpected MCP response");
        v.get("result").cloned().context("MCP failed")
    }
}
