use anyhow::Result;
use opencode_mobile::{
    agent::{Gate, Prompt, Run},
    db::Session,
    provider::{Api, Credentials},
};
use serde_json::json;
use std::sync::{Arc, Mutex};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

// Exercise the actual SDK transport, streaming decoder, approvals and SQLite replay.
#[tokio::test]
async fn streamed_edit_and_replay() -> Result<()> {
    edit_round_trip("build", true, false, "Saved").await
}

#[tokio::test]
async fn denied_edit_does_not_write() -> Result<()> {
    edit_round_trip("build", false, false, "Tool failed: Denied").await
}

#[tokio::test]
async fn plan_rejects_unadvertised_write() -> Result<()> {
    edit_round_trip("plan", true, false, "Plan is read-only").await
}

#[tokio::test]
async fn project_can_veto_build_edit() -> Result<()> {
    edit_round_trip("build", true, true, "Denied by project policy").await
}

async fn edit_round_trip(
    mode: &'static str,
    allow: bool,
    project_denies: bool,
    expected: &'static str,
) -> Result<()> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let base = format!("http://{}/v1", listener.local_addr()?);
    let server = tokio::spawn(async move {
        for turn in 0..2 {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 65536];
            let mut n = 0;
            loop {
                let got = socket.read(&mut buf[n..]).await.unwrap();
                assert_ne!(got, 0);
                n += got;
                let request = String::from_utf8_lossy(&buf[..n]);
                if let Some((head, body)) = request.split_once("\r\n\r\n")
                    && serde_json::from_str::<serde_json::Value>(body).is_ok()
                {
                    assert!(head.starts_with("POST /v1/chat/completions"));
                    if turn == 1 {
                        assert!(body.contains(expected) && body.contains("call_1"))
                    } else {
                        let payload: serde_json::Value = serde_json::from_str(body).unwrap();
                        let tools = payload["tools"].as_array().unwrap();
                        assert_eq!(
                            tools.iter().any(|tool| tool["function"]["name"] == "write"),
                            mode == "build"
                        );
                    }
                    break;
                }
            }
            let delta = if turn == 0 {
                json!({"role":"assistant","tool_calls":[{"index":0,"type":"function","id":"call_1","function":{"name":"write","arguments":"{\"path\":\"answer.txt\",\"content\":\"42\"}"}}]})
            } else {
                json!({"role":"assistant","content":"Done"})
            };
            let end = if turn == 0 { "tool_calls" } else { "stop" };
            let chunk = |delta, reason| json!({"id":"chatcmpl-local","object":"chat.completion.chunk","created":1,"model":"local","choices":[{"index":0,"delta":delta,"finish_reason":reason}]});
            let body = format!(
                "data: {}\n\ndata: {}\n\ndata: [DONE]\n\n",
                chunk(delta, json!(null)),
                chunk(json!({}), json!(end))
            );
            socket.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).as_bytes()).await.unwrap();
        }
    });
    let t = tempfile::tempdir()?;
    let root = t.path().to_owned();
    if project_denies {
        std::fs::write(
            root.join("opencode.jsonc"),
            r#"{ "permission": {"edit":{"answer.txt":"deny"}} }"#,
        )?;
    }
    let id = Session::create(&root, "test", "turn")?;
    let cfg = serde_json::from_value(
        json!({"provider":"ollama","model":"local","base":base,"max_tokens":300,"effort":""}),
    )?;
    let gate = Arc::new(Gate::default());
    let controls = gate.clone();
    let seen = Arc::new(Mutex::new(String::new()));
    let received = seen.clone();
    let run = Run {
        session: Session::load(&root, "test", id)?,
        root: root.clone(),
        api: Api {
            cfg,
            auth: Credentials::default(),
        },
        gate,
        send: Arc::new(move |e| {
            if let Some(id) = e["ask"].as_u64() {
                assert_eq!(e["input"]["path"], "answer.txt");
                assert_eq!(mode, "build");
                assert!(!project_denies);
                // A decision for a different request must have no effect.
                controls.decide(id + 1, !allow);
                controls.decide(id, allow)
            }
            if let Some(d) = e["delta"].as_str() {
                received.lock().unwrap().push_str(d)
            }
        }),
    };
    tokio::time::timeout(
        std::time::Duration::from_secs(10),
        run.run(Prompt {
            text: "write".into(),
            mode: mode.into(),
            files: vec![],
            image: None,
        }),
    )
    .await??;
    server.await?;
    assert_eq!(*seen.lock().unwrap(), "Done");
    let path = root.join("answer.txt");
    if expected == "Saved" {
        assert_eq!(std::fs::read_to_string(path)?, "42");
    } else {
        assert!(!path.exists());
    }
    assert_eq!(Session::load(&root, "test", id)?.context()?.len(), 4);
    Ok(())
}

#[test]
fn trim_complete_turns_without_losing_history() -> Result<()> {
    use opencode_ai::Message;
    let home = tempfile::tempdir()?;
    let id = Session::create(home.path(), "project", "chat")?;
    let s = Session::load(home.path(), "project", id)?;
    for i in 0..40 {
        let prompt = format!("question {i}");
        let answer = format!("answer {i} {}", "я".repeat(4096));
        s.append("user", &prompt, &[Message::user(&prompt)])?;
        s.append("assistant", &answer, &[Message::assistant_text(&answer)])?;
    }
    let last = Message::user("continue");
    s.append("user", "continue", &[last])?;
    drop(s);
    let reopened = Session::load(home.path(), "project", id)?;
    let messages = reopened.context()?;
    assert!(messages.len() > 2 && messages.len() < 64);
    assert_eq!(messages.last().unwrap().text(), "continue");
    let (turns, remainder) = messages[..messages.len() - 1].as_chunks::<2>();
    for pair in turns {
        let prompt = pair[0].text();
        let n = prompt.strip_prefix("question ").unwrap();
        assert!(pair[1].text().starts_with(&format!("answer {n} ")));
    }
    assert!(remainder.is_empty());
    assert_eq!(reopened.history()?.as_array().unwrap().len(), 81);
    Ok(())
}
