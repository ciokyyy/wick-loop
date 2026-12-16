#![allow(clippy::unwrap_used, clippy::expect_used)]
use api::{build_router, AppState};
use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use serde_json::{json, Value};
use std::sync::Arc;
use store::{sessions::ReviewerAssignment, DataRoot, ProjectsStore, SessionMeta, SessionsStore};
use tempfile::tempdir;
use tower::ServiceExt;
use wick_core::events::{EventBus, EventKind, SessionEvent};

async fn app(sessions: Vec<SessionMeta>) -> (tempfile::TempDir, AppState) {
    let dir = tempdir().unwrap();
    let root = DataRoot::new(dir.path());
    let projects = ProjectsStore::load(root.projects_file()).await.unwrap();
    let store = SessionsStore::load(root.clone()).await.unwrap();
    for session in sessions {
        store.insert(session).await.unwrap();
    }
    let state = AppState::new(root, projects, store, Arc::new(EventBus::default()));
    (dir, state)
}

fn root(
    id: &str,
    project: &str,
    title: &str,
    model: &str,
    created: u64,
    updated: u64,
) -> SessionMeta {
    SessionMeta {
        id: id.into(),
        project_id: project.into(),
        title: title.into(),
        model: model.into(),
        created_at: created,
        updated_at: updated,
        ..SessionMeta::default()
    }
}

fn child(
    id: &str,
    parent: &str,
    title: &str,
    model: &str,
    created: u64,
    updated: u64,
) -> SessionMeta {
    SessionMeta {
        id: id.into(),
        project_id: "p1".into(),
        title: title.into(),
        model: model.into(),
        created_at: created,
        updated_at: updated,
        reviewer: Some(ReviewerAssignment {
            parent_id: parent.into(),
            role: "goldfish".into(),
            ticket_path: String::new(),
            starting_point: String::new(),
            tier: None,
            persona: None,
        }),
        ..SessionMeta::default()
    }
}

fn seeded() -> Vec<SessionMeta> {
    vec![
        root("r1", "p1", "Alpha", "model-a", 1000, 5000),
        root("r2", "p1", "Beta", "model-b", 900, 4000),
        child("c2", "r2", "Beta subagent", "model-c", 950, 4500),
        root("r3", "p1", "Gamma", "model-d", 800, 3000),
        root("r4", "p1", "Delta", "model-e", 700, 2000),
        child("c4", "r4", "Delta worker", "model-f", 710, 2500),
        child("gc4", "c4", "Delta grandchild", "model-g", 720, 2200),
        root("r5", "p1", "Epsilon", "model-h", 600, 1000),
    ]
}

fn header(headers: &HeaderMap, name: &str) -> String {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_string()
}

async fn list(state: &AppState, uri: &str) -> (StatusCode, Value, String, String) {
    let response = build_router(state.clone())
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let total = header(response.headers(), "x-total-count");
    let more = header(response.headers(), "x-has-more");
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let body = serde_json::from_slice(&bytes).unwrap();
    (status, body, total, more)
}

fn ids(body: &Value) -> Vec<&str> {
    body.as_array()
        .unwrap()
        .iter()
        .map(|session| session["id"].as_str().unwrap())
        .collect()
}

async fn mark(state: &AppState, id: &str, value: &str) {
    let log = state.get_event_log(id).await.unwrap();
    log.append(SessionEvent::new(
        id,
        0,
        EventKind::Status,
        json!({"state": value}),
    ))
    .await
    .unwrap();
}

#[tokio::test]
async fn unpaginated_default_returns_every_session_with_root_count() {
    let (_dir, state) = app(seeded()).await;
    let (status, body, total, more) = list(&state, "/api/sessions").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        ids(&body),
        ["r1", "c2", "r2", "r3", "c4", "gc4", "r4", "r5"]
    );
    assert_eq!(total, "5");
    assert_eq!(more, "false");
}

#[tokio::test]
async fn paginated_pages_slice_root_families_newest_first() {
    let (_dir, state) = app(seeded()).await;
    let (status, body, total, more) = list(&state, "/api/sessions?limit=2&offset=0").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids(&body), ["r1", "c2", "r2"]);
    assert_eq!(total, "5");
    assert_eq!(more, "true");

    let (status, body, total, more) = list(&state, "/api/sessions?limit=2&offset=2").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids(&body), ["r3", "c4", "gc4", "r4"]);
    assert_eq!(total, "5");
    assert_eq!(more, "true");

    let (status, body, total, more) = list(&state, "/api/sessions?limit=2&offset=4").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids(&body), ["r5"]);
    assert_eq!(total, "5");
    assert_eq!(more, "false");

    let (_, body, total, more) = list(&state, "/api/sessions?limit=2&offset=10").await;
    assert!(ids(&body).is_empty());
    assert_eq!(total, "5");
    assert_eq!(more, "false");
}

#[tokio::test]
async fn subagent_families_stay_whole_and_count_as_one_root() {
    let (_dir, state) = app(seeded()).await;
    let (status, body, total, more) = list(&state, "/api/sessions?limit=1&offset=1").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids(&body), ["c2", "r2"]);
    assert_eq!(total, "5");
    assert_eq!(more, "true");

    let (status, body, total, more) = list(&state, "/api/sessions?limit=1&offset=3").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids(&body), ["c4", "gc4", "r4"]);
    assert_eq!(total, "5");
    assert_eq!(more, "true");
}

#[tokio::test]
async fn limit_is_clamped_to_one_through_two_hundred() {
    let (_dir, state) = app(seeded()).await;
    let (_, body, total, more) = list(&state, "/api/sessions?limit=0").await;
    assert_eq!(ids(&body), ["r1"]);
    assert_eq!(total, "5");
    assert_eq!(more, "true");

    let (_, body, total, more) = list(&state, "/api/sessions?limit=999").await;
    assert_eq!(ids(&body).len(), 8);
    assert_eq!(total, "5");
    assert_eq!(more, "false");
}

#[tokio::test]
async fn query_matches_root_or_child_titles_ids_and_models() {
    let (_dir, state) = app(seeded()).await;
    let (_, body, total, more) = list(&state, "/api/sessions?q=SUBAGENT").await;
    assert_eq!(ids(&body), ["c2", "r2"]);
    assert_eq!(total, "1");
    assert_eq!(more, "false");

    let (_, body, total, _) = list(&state, "/api/sessions?q=model-h").await;
    assert_eq!(ids(&body), ["r5"]);
    assert_eq!(total, "1");

    let (_, body, _, _) = list(&state, "/api/sessions?q=gam").await;
    assert_eq!(ids(&body), ["r3"]);

    let (_, body, total, more) = list(&state, "/api/sessions?q=r4&limit=1").await;
    assert_eq!(ids(&body), ["c4", "gc4", "r4"]);
    assert_eq!(total, "1");
    assert_eq!(more, "false");
}

#[tokio::test]
async fn since_ms_filters_by_family_recency() {
    let (_dir, state) = app(seeded()).await;
    let (_, body, total, more) = list(&state, "/api/sessions?sinceMs=4200").await;
    assert_eq!(ids(&body), ["r1", "c2", "r2"]);
    assert_eq!(total, "2");
    assert_eq!(more, "false");

    let (_, body, total, _) = list(&state, "/api/sessions?sinceMs=2100").await;
    assert_eq!(ids(&body), ["r1", "c2", "r2", "r3", "c4", "gc4", "r4"]);
    assert_eq!(total, "4");

    let (_, body, total, _) = list(&state, "/api/sessions?sinceMs=5001").await;
    assert!(ids(&body).is_empty());
    assert_eq!(total, "0");
}

#[tokio::test]
async fn active_only_keeps_families_with_working_member() {
    let (_dir, state) = app(seeded()).await;
    mark(&state, "c2", "working").await;
    mark(&state, "r5", "working").await;
    mark(&state, "r3", "idle").await;
    let (_, body, total, more) = list(&state, "/api/sessions?activeOnly=true").await;
    assert_eq!(ids(&body), ["c2", "r2", "r5"]);
    assert_eq!(total, "2");
    assert_eq!(more, "false");

    let (_, body, total, more) = list(&state, "/api/sessions?activeOnly=false").await;
    assert_eq!(ids(&body).len(), 8);
    assert_eq!(total, "5");
    assert_eq!(more, "false");
}

#[tokio::test]
async fn project_id_filter_remains_backwards_compatible() {
    let sessions = vec![
        root("a", "p1", "One", "m", 10, 20),
        root("b", "p2", "Two", "m", 10, 30),
    ];
    let (_dir, state) = app(sessions).await;
    let (_, body, total, more) = list(&state, "/api/sessions?projectId=p1").await;
    assert_eq!(ids(&body), ["a"]);
    assert_eq!(total, "1");
    assert_eq!(more, "false");
    let (_, body, total, _) = list(&state, "/api/sessions").await;
    assert_eq!(ids(&body), ["b", "a"]);
    assert_eq!(total, "2");
}

#[tokio::test]
async fn equal_timestamps_tie_break_created_at_then_id_descending() {
    let sessions = vec![
        root("t1", "p1", "A", "m", 400, 500),
        root("t2", "p1", "B", "m", 600, 500),
        root("t3", "p1", "C", "m", 400, 500),
    ];
    let (_dir, state) = app(sessions).await;
    let (_, body, total, _) = list(&state, "/api/sessions").await;
    assert_eq!(ids(&body), ["t2", "t3", "t1"]);
    assert_eq!(total, "3");
}

#[tokio::test]
async fn equal_family_timestamps_tie_break_on_root_id_descending() {
    let sessions = vec![
        root("fam-a", "p1", "A", "m", 10, 500),
        root("fam-b", "p1", "B", "m", 10, 500),
    ];
    let (_dir, state) = app(sessions).await;
    let (_, body, total, _) = list(&state, "/api/sessions").await;
    assert_eq!(ids(&body), ["fam-b", "fam-a"]);
    assert_eq!(total, "2");
}
