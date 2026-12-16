#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::sync::Arc;

use api::{build_router, AppState};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::json;
use store::{DataRoot, ProjectsStore, SessionMeta, SessionsStore};
use tempfile::tempdir;
use tower::ServiceExt;
use wick_core::events::EventBus;

#[tokio::test]
async fn api_restore_writes_a_splice_the_proxy_store_applies_once() {
    let dir = tempdir().unwrap();
    let data_root = DataRoot::new(dir.path());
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
    let state = AppState::new(
        data_root.clone(),
        projects,
        sessions,
        Arc::new(EventBus::default()),
    );

    let blocks_dir = data_root.session_spill_dir("s1").join("blocks");
    tokio::fs::create_dir_all(&blocks_dir).await.unwrap();
    let block = json!({
        "blockId": "b1",
        "topic": "Earlier work",
        "summary": "summary text",
        "originals": [
            {"role": "user", "parts": [{"text": "first folded turn"}]},
            {"role": "model", "parts": [{"text": "second folded turn"}]}
        ],
        "summaryTurn": {"role": "user", "parts": [{"text": "summary text"}]},
        "start": 0,
        "restored": false
    });
    tokio::fs::write(
        blocks_dir.join("b1.json"),
        serde_json::to_vec_pretty(&block).unwrap(),
    )
    .await
    .unwrap();

    let response = build_router(state)
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/sessions/s1/blocks/b1/restore")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let splices_file = data_root.session_splices_file("s1");
    let mut store = proxy::SpliceStore::open(&splices_file);
    assert_eq!(store.turns().len(), 2);

    let mut contents = vec![
        json!({"role": "user", "parts": [{"text": "hi"}]}),
        json!({"role": "model", "parts": [{"text": "hello"}]}),
    ];
    let report = store.apply(&mut contents).unwrap();
    assert_eq!(report.applied, 1);
    assert_eq!(report.dropped, 0);
    assert_eq!(contents.len(), 4);
    assert_eq!(contents[1]["role"], "model");
    assert_eq!(
        contents[1]["parts"][0]["functionCall"]["name"],
        "decompress"
    );
    assert_eq!(
        contents[1]["parts"][0]["functionCall"]["args"]["blockId"],
        "b1"
    );
    assert_eq!(contents[2]["role"], "user");
    assert_eq!(
        contents[2]["parts"][0]["functionResponse"]["response"]["result"],
        "Restored 2 turns from block b1"
    );
    assert!(
        contents[2]["parts"][0]["functionResponse"]["response"]["splice"]
            .as_str()
            .unwrap()
            .starts_with("wick-splice:")
    );

    let second = store.apply(&mut contents).unwrap();
    assert_eq!(second.applied, 0);
    assert_eq!(second.dropped, 0);
    assert_eq!(contents.len(), 4);
}
