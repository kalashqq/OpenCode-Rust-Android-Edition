use crate::{
    agent::{self, Gate, Run},
    db::{self, Session},
    files,
    provider::{Api, Credentials, Settings},
};
use anyhow::{Context, Result, bail, ensure};
use jni::objects::{JString, JValue};
use serde_json::{Value, json};
use std::{
    fs,
    sync::{Arc, Mutex},
};
use tauri::{Manager, State, WebviewWindow, ipc::Channel};
use tokio::sync::{Mutex as AsyncMutex, oneshot};

#[derive(Default)]
struct Control {
    io: AsyncMutex<()>,
    gate: Arc<Gate>,
    cancel: Mutex<Option<oneshot::Sender<()>>>,
}

async fn native(window: &WebviewWindow, operation: &'static str, data: Value) -> Result<String> {
    let (tx, rx) = oneshot::channel();
    window.with_webview(move |view| {
        view.jni_handle().exec(move |env, activity, _| {
            let _ = tx.send(
                env.get_java_vm()
                    .and_then(|vm| Ok((vm, env.new_global_ref(activity)?))),
            );
        })
    })?;
    let (vm, activity) = rx.await??;
    tokio::task::spawn_blocking(move || -> Result<String> {
        let mut env = vm.attach_current_thread()?;
        let op = env.new_string(operation)?;
        let arg = env.new_string(data.to_string())?;
        let result = env.call_method(
            activity.as_obj(),
            "nativeRequest",
            "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            &[JValue::Object(&op), JValue::Object(&arg)],
        );
        if env.exception_check()? {
            env.exception_clear()?;
            bail!("Android operation failed ({operation})")
        }
        let text = JString::from(result?.l()?);
        Ok(env.get_string(&text)?.into())
    })
    .await?
}

#[tauri::command]
fn decide(state: State<'_, Control>, id: u64, allow: bool) {
    state.gate.decide(id, allow)
}

#[tauri::command]
fn stop(state: State<'_, Control>) {
    if let Some(tx) = state.cancel.lock().unwrap().take() {
        let _ = tx.send(());
    }
}

#[tauri::command]
async fn request(
    window: WebviewWindow,
    state: State<'_, Control>,
    op: String,
    data: Value,
    events: Channel<Value>,
) -> Result<Value, String> {
    dispatch(&window, &state, &op, data, events)
        .await
        .map_err(|e| e.to_string())
}

async fn dispatch(
    window: &WebviewWindow,
    state: &Control,
    op: &str,
    data: Value,
    events: Channel<Value>,
) -> Result<Value> {
    let _lock = state.io.lock().await;
    let home = window.app_handle().path().app_data_dir()?;
    let projects = home.join("projects");
    fs::create_dir_all(&projects)?;
    let arg = |key: &str| data[key].as_str().context("Missing argument");
    if op == "projects" {
        let mut names = Vec::new();
        for entry in fs::read_dir(projects)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().to_string();
            if entry.file_type()?.is_dir() && files::project(&home, &name).is_ok() {
                names.push(name)
            }
        }
        names.sort();
        return Ok(json!(names));
    }
    let project = arg("project")?;
    let root = files::project(&home, project)?;
    if matches!(op, "create" | "import" | "clone") {
        ensure!(!root.exists(), "Project exists");
        if op == "clone" {
            let path = native(window, "certificates", json!({})).await?;
            // SAFETY: every libgit2 call runs under the process-wide io mutex.
            unsafe { git2::opts::set_ssl_cert_file(path)? }
            let url = arg("url")?.to_owned();
            tokio::task::spawn_blocking(move || files::clone_repo(&url, &root)).await??;
        } else {
            let temp = tempfile::tempdir_in(&projects)?;
            if op == "import" {
                ensure!(
                    native(window, "import", json!({"path":temp.path()})).await? == "ok",
                    "Import cancelled"
                );
            }
            git2::Repository::init(temp.path())?;
            fs::rename(temp.path(), root)?;
        }
        return Ok(Value::Null);
    }
    ensure!(root.is_dir(), "Unknown project");
    let session = || Session::load(&home, project, data["id"].as_i64().context("No session")?);
    match op {
        "export" => ensure!(
            native(window, "export", json!({"path":root})).await? == "ok",
            "Export cancelled"
        ),
        "list" => return Ok(json!(files::list(&root, arg("query")?)?)),
        "read" => return Ok(json!(files::read(&root, arg("path")?)?)),
        "create_file" => {
            let path = arg("path")?;
            ensure!(!files::resolve(&root, path)?.exists(), "File exists");
            files::write(&root, path, "")?;
        }
        "write" => files::write(&root, arg("path")?, arg("content")?)?,
        "terminal" => return Ok(json!(files::terminal(&root, arg("command")?)?)),
        "git" => return files::git(&root),
        "branch" => files::branch(&root, arg("name")?, data["new"] == true)?,
        "commit" => files::commit(&root, arg("message")?, arg("author")?, arg("email")?)?,
        "config" => return agent::suggestions(&root),
        "sessions" => return db::sessions(&home, project),
        "new" => return Ok(json!(Session::create(&home, project, arg("title")?)?)),
        "history" => return session()?.history(),
        "save" | "models" | "chat" => {
            let cfg: Settings = serde_json::from_value(data["settings"].clone())?;
            let slot = serde_json::to_string(&(&cfg.provider, &cfg.base))?;
            let mut auth: Credentials =
                serde_json::from_str(&native(window, "load", json!({"slot":slot})).await?)?;
            if op == "save" {
                if data["clear"] == true {
                    auth = Credentials::default()
                }
                if let Some(key) = data["key"].as_str().filter(|k| !k.is_empty()) {
                    auth.key = key.into()
                }
                if let Some(headers) = data["headers"].as_str().filter(|h| !h.is_empty()) {
                    auth.headers = serde_json::from_str(headers)
                        .map_err(|_| anyhow::anyhow!("Expected a JSON object of header strings"))?;
                }
                let api = Api { cfg, auth };
                api.validate()?;
                let value = json!({"key":api.auth.key,"headers":api.auth.headers}).to_string();
                native(window, "store", json!({"slot":slot,"value":value})).await?;
                return Ok(Value::Null);
            }
            let api = Api { cfg, auth };
            if op == "models" {
                return api.models().await;
            }
            let agent = Run {
                root,
                session: session()?,
                api,
                gate: state.gate.clone(),
                send: Arc::new(move |v| {
                    let _ = events.send(v);
                }),
            };
            let prompt = serde_json::from_value(data["prompt"].clone())?;
            let (tx, rx) = oneshot::channel();
            *state.cancel.lock().unwrap() = Some(tx);
            let result = tokio::select! {r=agent.run(prompt)=>r,_=rx=>Ok(())};
            state.cancel.lock().unwrap().take();
            result?;
        }
        _ => bail!("Unknown request"),
    }
    Ok(Value::Null)
}

pub fn start() {
    tauri::Builder::default()
        .manage(Control::default())
        .invoke_handler(tauri::generate_handler![request, decide, stop])
        .run(tauri::generate_context!())
        .expect("OpenCode startup failed");
}
