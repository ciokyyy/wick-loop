#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use api::{build_router, AppState};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use serde_json::{json, Value};
use store::{DataRoot, Project, ProjectsStore, SessionMeta, SessionsStore};
use tempfile::tempdir;
use tower::ServiceExt;
use wick_core::events::{EventBus, EventKind, SessionEvent};

async fn state(data_dir: &Path, project_root: &Path) -> AppState {
    let data_root = DataRoot::new(data_dir);
    let projects = ProjectsStore::load(data_root.projects_file())
        .await
        .unwrap();
    let sessions = SessionsStore::load(data_root.clone()).await.unwrap();
    let state = AppState::new(data_root, projects, sessions, Arc::new(EventBus::default()));
    state
        .projects
        .insert(Project {
            id: "p1".into(),
            name: "Project".into(),
            root: project_root.to_path_buf(),
            tools: Vec::new(),
            env: BTreeMap::new(),
            default_model: None,
            default_reasoning_effort: None,
            ..Default::default()
        })
        .await
        .unwrap();
    state
        .sessions
        .insert(SessionMeta {
            id: "s1".into(),
            project_id: "p1".into(),
            title: "Session".into(),
            ..SessionMeta::default()
        })
        .await
        .unwrap();
    state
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

async fn record(state: &AppState, kind: EventKind, data: Value) {
    let log = state.get_event_log("s1").await.unwrap();
    log.append(SessionEvent::new("s1", 0, kind, data))
        .await
        .unwrap();
}

fn git(root: &Path, args: &[&str]) {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn find_file<'a>(body: &'a Value, path: &str) -> &'a Value {
    body["files"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["path"] == path)
        .unwrap_or_else(|| panic!("missing file {path}: {body}"))
}

#[tokio::test]
async fn session_source_lists_touched_files_with_diffs_and_truncation() {
    let data_dir = tempdir().unwrap();
    let project_root = tempdir().unwrap();
    let state = state(data_dir.path(), project_root.path()).await;

    record(
        &state,
        EventKind::ToolStarted,
        json!({"id": "e1", "name": "edit", "input": {"path": "src/main.rs"}}),
    )
    .await;
    record(
        &state,
        EventKind::ToolFinished,
        json!({
            "id": "e1",
            "status": "completed",
            "display": {"diff": "--- a/src/main.rs\n+++ b/src/main.rs\n@@ -1,2 +1,2 @@\n-old\n+new\n+extra\n"}
        }),
    )
    .await;
    record(
        &state,
        EventKind::ToolStarted,
        json!({"id": "e2", "name": "mcp_wick_edit", "input": {"arguments": {"filePath": "src/main.rs"}}}),
    )
    .await;
    record(
        &state,
        EventKind::ToolFinished,
        json!({
            "id": "e2",
            "status": "completed",
            "display": {"diff": "--- a/src/main.rs\n+++ b/src/main.rs\n@@ -5,0 +5,1 @@\n+added line\n"}
        }),
    )
    .await;
    record(
        &state,
        EventKind::ToolStarted,
        json!({"id": "w1", "name": "write", "input": {"path": "docs/new.md"}}),
    )
    .await;
    record(
        &state,
        EventKind::ToolFinished,
        json!({
            "id": "w1",
            "status": "completed",
            "display": {"diff": "--- /dev/null\n+++ b/docs/new.md\n@@ -0,0 +1,2 @@\n+one\n+two\n"}
        }),
    )
    .await;
    record(
        &state,
        EventKind::ToolStarted,
        json!({"id": "w2", "name": "write", "input": {"patch": "[old.txt#AA11]\n"}}),
    )
    .await;
    record(
        &state,
        EventKind::ToolFinished,
        json!({
            "id": "w2",
            "status": "completed",
            "display": {"diff": "--- a/old.txt\n+++ /dev/null\n@@ -1,1 +0,0 @@\n-old\n"}
        }),
    )
    .await;
    record(
        &state,
        EventKind::ToolFinished,
        json!({
            "id": "failed",
            "name": "edit",
            "status": "failed",
            "input": {"path": "ignored.rs"},
            "display": {"diff": "--- a/ignored.rs\n+++ b/ignored.rs\n@@ -1 +1 @@\n-a\n+b\n"}
        }),
    )
    .await;
    record(
        &state,
        EventKind::ToolFinished,
        json!({
            "id": "escape",
            "name": "edit",
            "status": "completed",
            "input": {"path": "../escape.rs"},
            "display": {"diff": "--- a/escape.rs\n+++ b/escape.rs\n@@ -1 +1 @@\n-a\n+b\n"}
        }),
    )
    .await;
    let big_diff = format!(
        "--- /dev/null\n+++ b/big.txt\n@@ -0,0 +1,1400 @@\n{}",
        "+0123456789\n".repeat(1400)
    );
    record(
        &state,
        EventKind::ToolFinished,
        json!({
            "id": "big",
            "name": "write",
            "status": "completed",
            "input": {"path": "big.txt"},
            "display": {"diff": big_diff}
        }),
    )
    .await;

    let (status, body) = request(&state, "GET", "/api/sessions/s1/files").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["source"], "session");
    assert_eq!(body["isGitRepo"], false);
    assert_eq!(body["files"].as_array().unwrap().len(), 4);

    let main = find_file(&body, "src/main.rs");
    assert_eq!(main["status"], "M");
    assert_eq!(main["added"], 3);
    assert_eq!(main["removed"], 1);
    assert_eq!(main["truncated"], false);
    assert!(main["diff"].as_str().unwrap().contains("-old"));
    assert!(main["diff"].as_str().unwrap().contains("+added line"));

    let new = find_file(&body, "docs/new.md");
    assert_eq!(new["status"], "A");
    assert_eq!(new["added"], 2);
    assert_eq!(new["removed"], 0);

    let deleted = find_file(&body, "old.txt");
    assert_eq!(deleted["status"], "D");
    assert_eq!(deleted["added"], 0);
    assert_eq!(deleted["removed"], 1);

    let big = find_file(&body, "big.txt");
    assert_eq!(big["status"], "A");
    assert_eq!(big["added"], 1400);
    assert_eq!(big["truncated"], true);
    assert_eq!(big["diff"].as_str().unwrap().len(), 12 * 1024);
}

#[tokio::test]
async fn unknown_session_and_unknown_source_are_rejected() {
    let data_dir = tempdir().unwrap();
    let project_root = tempdir().unwrap();
    let state = state(data_dir.path(), project_root.path()).await;

    let (status, _) = request(&state, "GET", "/api/sessions/missing/files").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = request(&state, "GET", "/api/sessions/s1/files?source=bogus").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.as_str().unwrap().contains("Unknown source"));
}

#[tokio::test]
async fn working_tree_on_non_git_directory_reports_not_a_repo() {
    let data_dir = tempdir().unwrap();
    let project_root = tempdir().unwrap();
    let state = state(data_dir.path(), project_root.path()).await;

    let (status, body) = request(&state, "GET", "/api/sessions/s1/files?source=working_tree").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["source"], "working_tree");
    assert_eq!(body["isGitRepo"], false);
    assert_eq!(body["files"], json!([]));
}

#[tokio::test]
async fn working_tree_lists_modified_added_and_deleted_files_in_a_git_repo() {
    let data_dir = tempdir().unwrap();
    let project_root = tempdir().unwrap();
    git(project_root.path(), &["init", "-q"]);
    git(
        project_root.path(),
        &["config", "user.email", "test@example.com"],
    );
    git(project_root.path(), &["config", "user.name", "Test"]);
    git(project_root.path(), &["config", "color.ui", "false"]);
    std::fs::write(project_root.path().join("tracked.txt"), "line1\nline2\n").unwrap();
    std::fs::write(project_root.path().join("delete.txt"), "gone\n").unwrap();
    git(project_root.path(), &["add", "tracked.txt", "delete.txt"]);
    git(project_root.path(), &["commit", "-qm", "init"]);

    std::fs::write(
        project_root.path().join("tracked.txt"),
        "line1\nline2 changed\n",
    )
    .unwrap();
    std::fs::remove_file(project_root.path().join("delete.txt")).unwrap();
    std::fs::write(project_root.path().join("new.txt"), "hello\nworld\n").unwrap();

    let state = state(data_dir.path(), project_root.path()).await;
    let (status, body) = request(&state, "GET", "/api/sessions/s1/files?source=working_tree").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["source"], "working_tree");
    assert_eq!(body["isGitRepo"], true);
    assert_eq!(body["files"].as_array().unwrap().len(), 3);

    let tracked = find_file(&body, "tracked.txt");
    assert_eq!(tracked["status"], "M");
    assert_eq!(tracked["added"], 1);
    assert_eq!(tracked["removed"], 1);
    assert!(tracked["diff"].as_str().unwrap().contains("-line2"));
    assert!(tracked["diff"].as_str().unwrap().contains("+line2 changed"));

    let deleted = find_file(&body, "delete.txt");
    assert_eq!(deleted["status"], "D");
    assert_eq!(deleted["removed"], 1);
    assert!(deleted["diff"].as_str().unwrap().contains("-gone"));

    let added = find_file(&body, "new.txt");
    assert_eq!(added["status"], "A");
    assert_eq!(added["added"], 2);
    assert_eq!(added["removed"], 0);
    assert!(added["diff"].as_str().unwrap().contains("+hello"));
    assert!(added["diff"].as_str().unwrap().contains("+world"));
}
