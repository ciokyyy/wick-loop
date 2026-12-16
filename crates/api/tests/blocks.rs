#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::path::Path;
use std::sync::Arc;

use api::{build_router, AppState};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{json, Value};
use store::{DataRoot, ProjectsStore, SessionMeta, SessionsStore};
use tempfile::tempdir;
use tower::ServiceExt;
use wick_core::events::{EventBus, EventKind, SessionEvent};

async fn state(dir: &Path) -> AppState {
    let data_root = DataRoot::new(dir);
    let projects = ProjectsStore::load(data_root.projects_file())
        .await
        .unwrap();
    let sessions = SessionsStore::load(data_root.clone()).await.unwrap();
    sessions
        .insert(SessionMeta {
            id: "s1".into(),
            project_id: "p1".into(),
            title: "Session".into(),
            ..SessionMeta::default()
        })
        .await
        .unwrap();
    AppState::new(data_root, projects, sessions, Arc::new(EventBus::default()))
}

async fn request(state: &AppState, method: &str, uri: &str) -> (StatusCode, Value) {
    let response = build_router(state.clone())
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let value = serde_json::from_slice(&bytes)
        .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()));
    (status, value)
}

async fn write_block(state: &AppState, filename: &str, value: Value) {
    let dir = state.data_root.session_spill_dir("s1").join("blocks");
    tokio::fs::create_dir_all(&dir).await.unwrap();
    tokio::fs::write(
        dir.join(filename),
        serde_json::to_vec_pretty(&value).unwrap(),
    )
    .await
    .unwrap();
}

async fn record(state: &AppState, kind: EventKind, data: Value) {
    let log = state.get_event_log("s1").await.unwrap();
    log.append(SessionEvent::new("s1", 0, kind, data))
        .await
        .unwrap();
}

fn block_json(
    id: &str,
    topic: Option<&str>,
    summary_len: usize,
    texts: &[usize],
    start: usize,
    restored: bool,
) -> Value {
    let originals: Vec<Value> = texts
        .iter()
        .map(|len| json!({"role": "user", "parts": [{"text": "a".repeat(*len)}]}))
        .collect();
    let mut value = json!({
        "blockId": id,
        "summary": "s".repeat(summary_len),
        "originals": originals,
        "summaryTurn": {"role": "user", "parts": [{"text": "summary"}]},
        "start": start,
        "restored": restored
    });
    if let Some(topic) = topic {
        value["topic"] = Value::String(topic.to_string());
    }
    value
}

#[tokio::test]
async fn list_blocks_returns_sorted_tokens_restored_and_saved_total() {
    let dir = tempdir().unwrap();
    let state = state(dir.path()).await;

    let (status, body) = request(&state, "GET", "/api/sessions/s1/blocks").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"blocks": [], "totalSavedTokens": 0}));

    // Two 40- and 20-char turns are 15 tokens, the 8-char summary is 2: saved 13.
    write_block(
        &state,
        "b1.json",
        block_json("b1", Some("Earlier work"), 8, &[40, 20], 4, false),
    )
    .await;
    // One 16-char turn is 4 tokens, the 4-char summary is 1: saved 3.
    write_block(&state, "b2.json", block_json("b2", None, 4, &[16], 8, true)).await;
    write_block(
        &state,
        "b3.json",
        block_json("wrong", None, 4, &[4], 1, false),
    )
    .await;
    let dir = state.data_root.session_spill_dir("s1").join("blocks");
    tokio::fs::write(dir.join("bad.json"), b"not json")
        .await
        .unwrap();

    let (status, body) = request(&state, "GET", "/api/sessions/s1/blocks").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["blocks"].as_array().unwrap().len(), 2);
    assert_eq!(body["totalSavedTokens"], 16);

    let first = &body["blocks"][0];
    assert_eq!(first["blockId"], "b1");
    assert_eq!(first["topic"], "Earlier work");
    assert_eq!(first["summary"], "ssssssss");
    assert_eq!(first["turnCount"], 2);
    assert_eq!(first["start"], 4);
    assert_eq!(first["restored"], false);
    assert_eq!(first["origTokens"], 15);
    assert_eq!(first["summaryTokens"], 2);
    assert_eq!(first["savedTokens"], 13);

    let second = &body["blocks"][1];
    assert_eq!(second["blockId"], "b2");
    assert!(second["topic"].is_null());
    assert_eq!(second["turnCount"], 1);
    assert_eq!(second["start"], 8);
    assert_eq!(second["restored"], true);
    assert_eq!(second["origTokens"], 4);
    assert_eq!(second["summaryTokens"], 1);
    assert_eq!(second["savedTokens"], 3);
}

#[tokio::test]
async fn unknown_session_returns_404_for_blocks_and_restore() {
    let dir = tempdir().unwrap();
    let state = state(dir.path()).await;
    let (status, _) = request(&state, "GET", "/api/sessions/missing/blocks").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = request(&state, "POST", "/api/sessions/missing/blocks/b1/restore").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn restore_marks_block_writes_proxy_splice_event_and_is_idempotent() {
    let dir = tempdir().unwrap();
    let state = state(dir.path()).await;
    write_block(
        &state,
        "b1.json",
        block_json("b1", Some("One"), 8, &[40, 20], 0, false),
    )
    .await;
    write_block(
        &state,
        "b2.json",
        block_json("b2", None, 4, &[4, 4, 4], 4, false),
    )
    .await;

    let (status, body) = request(&state, "POST", "/api/sessions/s1/blocks/b1/restore").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        body,
        json!({"ok": true, "blockId": "b1", "alreadyRestored": false})
    );

    let block_path = state
        .data_root
        .session_spill_dir("s1")
        .join("blocks/b1.json");
    let stored: Value =
        serde_json::from_slice(&tokio::fs::read(&block_path).await.unwrap()).unwrap();
    assert_eq!(stored["restored"], true);
    assert_eq!(stored["blockId"], "b1");
    assert_eq!(stored["originals"].as_array().unwrap().len(), 2);

    let splices_file = state.data_root.session_splices_file("s1");
    let text = tokio::fs::read_to_string(&splices_file).await.unwrap();
    let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
    assert_eq!(lines.len(), 1);
    let splice: Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(splice["id"], "restore-b1");
    assert_eq!(splice["tool_result_id"], "restore-b1");
    assert_eq!(splice["marker"], "wick-splice:restore-b1");
    assert_eq!(splice["append_parts"], json!([]));
    assert!(splice.get("after_turn").is_none());
    let turns = splice["turns"].as_array().unwrap();
    assert_eq!(turns.len(), 2);
    assert_eq!(turns[0]["role"], "model");
    let call = &turns[0]["parts"][0]["functionCall"];
    assert_eq!(call["id"], "restore-b1");
    assert_eq!(call["name"], "decompress");
    assert_eq!(call["args"]["blockId"], "b1");
    assert_eq!(turns[1]["role"], "user");
    let response = &turns[1]["parts"][0]["functionResponse"];
    assert_eq!(response["id"], "restore-b1");
    assert_eq!(response["name"], "decompress");
    assert_eq!(
        response["response"]["result"],
        "Restored 2 turns from block b1"
    );
    assert_eq!(response["response"]["splice"], "wick-splice:restore-b1");

    let log = state.get_event_log("s1").await.unwrap();
    let events = log.replay(None).await.unwrap();
    let compression: Vec<&SessionEvent> = events
        .iter()
        .filter(|event| event.kind == EventKind::Compression)
        .collect();
    assert_eq!(compression.len(), 1);
    assert_eq!(compression[0].data["action"], "decompress");
    assert_eq!(compression[0].data["args"]["blockId"], "b1");
    assert_eq!(
        compression[0].data["result"],
        "Restored 2 turns from block b1"
    );
    assert_eq!(compression[0].data["activeBlocks"], 1);
    assert_eq!(compression[0].data["spilledTurns"], 3);

    let (status, body) = request(&state, "POST", "/api/sessions/s1/blocks/b1/restore").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({"ok": true, "blockId": "b1", "alreadyRestored": true})
    );
    let text = tokio::fs::read_to_string(&splices_file).await.unwrap();
    assert_eq!(text.lines().filter(|line| !line.is_empty()).count(), 1);
    let events = log.replay(None).await.unwrap();
    assert_eq!(
        events
            .iter()
            .filter(|event| event.kind == EventKind::Compression)
            .count(),
        1
    );

    let (status, _) = request(&state, "POST", "/api/sessions/s1/blocks/b9/restore").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn fold_rejects_unknown_disabled_and_too_few_turns_then_queues_a_steer() {
    let dir = tempdir().unwrap();
    let state = state(dir.path()).await;

    let (status, _) = request(&state, "POST", "/api/sessions/missing/fold").await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, body) = request(&state, "POST", "/api/sessions/s1/fold").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(body.as_str().unwrap().contains("Cannot fold yet: 0 turns"));

    state.settings.write().await.proxy_compression = false;
    let (status, body) = request(&state, "POST", "/api/sessions/s1/fold").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(body
        .as_str()
        .unwrap()
        .contains("Proxy compression is disabled"));
    state.settings.write().await.proxy_compression = true;

    for index in 0..5 {
        let kind = if index % 2 == 0 {
            EventKind::Prompt
        } else {
            EventKind::SteerDelivered
        };
        record(&state, kind, json!({"text": format!("turn {index}")})).await;
    }
    let (status, body) = request(&state, "POST", "/api/sessions/s1/fold").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(body.as_str().unwrap().contains("5 turns"));
    assert!(body.as_str().unwrap().contains("need at least 6"));

    record(&state, EventKind::Prompt, json!({"text": "turn 5"})).await;
    let (status, body) = request(&state, "POST", "/api/sessions/s1/fold").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["ok"], true);
    assert_eq!(body["status"], "queued");
    assert!(body["message"]
        .as_str()
        .unwrap()
        .contains("preserving the latest 4"));

    let log = state.get_event_log("s1").await.unwrap();
    let events = log.replay(None).await.unwrap();
    let queued = events
        .iter()
        .find(|event| event.kind == EventKind::SteerQueued)
        .expect("fold must queue a steer event");
    let text = queued.data.to_string();
    assert!(text.contains("Call the compress tool"), "{text}");
    assert!(text.contains("latest 4 turns"), "{text}");
    assert!(text.contains("protected tools: none"), "{text}");
}
