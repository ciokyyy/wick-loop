#![allow(clippy::unwrap_used, clippy::expect_used)]
use api::{build_router, AppState};
use axum::body::Body;
use axum::http::{Request, StatusCode};
use std::path::Path;
use std::sync::Arc;
use store::{DataRoot, ProjectsStore, SessionsStore};
use tempfile::{tempdir, tempdir_in};
use tower::ServiceExt;
use wick_core::events::EventBus;

async fn state(dir: &Path) -> AppState {
    let root = DataRoot::new(dir);
    let projects = ProjectsStore::load(root.projects_file()).await.unwrap();
    let sessions = SessionsStore::load(root.clone()).await.unwrap();
    AppState::new(root, projects, sessions, Arc::new(EventBus::default()))
}

async fn patch(router: &axum::Router, id: &str, body: &str) -> axum::response::Response {
    router
        .clone()
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/api/projects/{id}"))
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn post(router: &axum::Router, body: &str) -> axum::response::Response {
    router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/projects")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn delete(router: &axum::Router, id: &str) -> axum::response::Response {
    router
        .clone()
        .oneshot(
            Request::builder()
                .method("DELETE")
                .uri(format!("/api/projects/{id}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn body(response: axum::response::Response) -> String {
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

async fn json(response: axum::response::Response) -> serde_json::Value {
    serde_json::from_str(&body(response).await).unwrap()
}

#[tokio::test]
async fn project_tools_patch_validates_keeps_on_omit_and_clears_on_empty() {
    let dir = tempdir().unwrap();
    let router = build_router(state(dir.path()).await);

    let root = tempdir().unwrap();
    let created = post(
        &router,
        &format!(r#"{{"name":"P","root":"{}"}}"#, root.path().display()),
    )
    .await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let created = json(created).await;
    let id = created["id"].as_str().unwrap().to_string();
    assert_eq!(created["tools"], serde_json::json!([]));

    let patched = patch(
        &router,
        &id,
        r#"{"tools":[{"name":"photocraft","url":"https://box.ts.net/mcp"},{"name":"docs","enabled":false}]}"#,
    )
    .await;
    assert_eq!(patched.status(), StatusCode::OK);
    assert_eq!(
        json(patched).await["tools"],
        serde_json::json!([
            {"name": "photocraft", "url": "https://box.ts.net/mcp", "enabled": true, "kind": "mcp"},
            {"name": "docs", "url": "", "enabled": false, "kind": "mcp"}
        ])
    );

    let renamed = patch(&router, &id, r#"{"name":"Renamed"}"#).await;
    assert_eq!(renamed.status(), StatusCode::OK);
    let renamed = json(renamed).await;
    assert_eq!(renamed["name"], "Renamed");
    assert_eq!(renamed["tools"].as_array().unwrap().len(), 2);

    let rejected = patch(&router, &id, r#"{"tools":[{"name":"PhotoCraft"}]}"#).await;
    assert_eq!(rejected.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body(rejected).await,
        "project tools: name \"PhotoCraft\" is invalid"
    );

    let cleared = patch(&router, &id, r#"{"tools":[]}"#).await;
    assert_eq!(cleared.status(), StatusCode::OK);
    assert_eq!(json(cleared).await["tools"], serde_json::json!([]));
    let reloaded = ProjectsStore::load(DataRoot::new(dir.path()).projects_file())
        .await
        .unwrap();
    assert!(reloaded.get(&id).await.unwrap().tools.is_empty());
}

#[tokio::test]
async fn builtin_switches_persist_and_the_builtins_route_reports_them() {
    let dir = tempdir().unwrap();
    let router = build_router(state(dir.path()).await);
    let root = tempdir().unwrap();
    let created = post(
        &router,
        &format!(r#"{{"name":"P","root":"{}"}}"#, root.path().display()),
    )
    .await;
    let id = json(created).await["id"].as_str().unwrap().to_string();
    let builtins = |router: axum::Router, id: String| async move {
        let response = router
            .oneshot(
                Request::builder()
                    .uri(format!("/api/projects/{id}/builtins"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        (
            status,
            serde_json::from_str::<serde_json::Value>(&body(response).await).unwrap_or_default(),
        )
    };

    let (status, listed) = builtins(router.clone(), id.clone()).await;
    assert_eq!(status, StatusCode::OK);
    let names: Vec<&str> = listed
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 13);
    assert!(names.contains(&"bash") && !names.contains(&"build"));
    assert!(listed
        .as_array()
        .unwrap()
        .iter()
        .all(|row| row["enabled"] == true));

    let patched = patch(
        &router,
        &id,
        r#"{"tools":[{"name":"bash","kind":"builtin","enabled":false,"url":"https://ignored.example/mcp"}]}"#,
    )
    .await;
    assert_eq!(patched.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        body(patched).await,
        "project tools: a built-in tool has no url"
    );

    let refused = patch(
        &router,
        &id,
        r#"{"tools":[{"name":"execute","kind":"builtin","enabled":false}]}"#,
    )
    .await;
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);

    let saved = patch(
        &router,
        &id,
        r#"{"tools":[{"name":"bash","kind":"builtin","enabled":false}]}"#,
    )
    .await;
    assert_eq!(saved.status(), StatusCode::OK);
    assert_eq!(
        json(saved).await["tools"],
        serde_json::json!([{"name": "bash", "url": "", "enabled": false, "kind": "builtin"}])
    );
    let (_, listed) = builtins(router.clone(), id).await;
    let bash = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == "bash")
        .unwrap();
    assert_eq!(bash["enabled"], false);

    let (status, _) = builtins(router, "proj_missing".into()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn projects_root_check_refuses_missing_and_expands_tilde() {
    let dir = tempdir().unwrap();
    let router = build_router(state(dir.path()).await);

    let missing = dir.path().join("gone");
    let refused = post(
        &router,
        &format!(r#"{{"name":"P","root":"{}"}}"#, missing.display()),
    )
    .await;
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body(refused).await, "Folder not found");

    let home = tempdir_in(std::env::var("HOME").unwrap()).unwrap();
    let folder = home.path().file_name().unwrap().to_str().unwrap();
    let created = post(
        &router,
        &format!(r#"{{"name":"Home","root":"~/{folder}"}}"#),
    )
    .await;
    assert_eq!(created.status(), StatusCode::CREATED);
    assert_eq!(
        json(created).await["root"],
        home.path().display().to_string()
    );
}

#[tokio::test]
async fn projects_root_check_only_on_a_changed_root() {
    let dir = tempdir().unwrap();
    let router = build_router(state(dir.path()).await);
    let root = tempdir().unwrap();
    let root_text = root.path().display().to_string();

    let created = post(&router, &format!(r#"{{"name":"P","root":"{root_text}"}}"#)).await;
    let id = json(created).await["id"].as_str().unwrap().to_string();

    root.close().unwrap();
    let renamed = patch(
        &router,
        &id,
        &format!(r#"{{"name":"Renamed","root":"{root_text}"}}"#),
    )
    .await;
    assert_eq!(renamed.status(), StatusCode::OK);
    assert_eq!(json(renamed).await["name"], "Renamed");

    let moved = tempdir().unwrap();
    let moved_text = moved.path().display().to_string();
    let changed = patch(&router, &id, &format!(r#"{{"root":"{moved_text}"}}"#)).await;
    assert_eq!(changed.status(), StatusCode::OK);
    assert_eq!(json(changed).await["root"], moved_text);

    let refused = patch(
        &router,
        &id,
        &format!(r#"{{"root":"{}"}}"#, dir.path().join("gone").display()),
    )
    .await;
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    assert_eq!(body(refused).await, "Folder not found");
}

#[tokio::test]
async fn delete_project_keeps_its_sessions_and_refuses_a_running_one() {
    let dir = tempdir().unwrap();
    let state = state(dir.path()).await;
    let router = build_router(state.clone());
    let root = tempdir().unwrap();
    let created = post(
        &router,
        &format!(r#"{{"name":"P","root":"{}"}}"#, root.path().display()),
    )
    .await;
    let id = json(created).await["id"].as_str().unwrap().to_string();
    std::fs::write(root.path().join("keep.txt"), "keep").unwrap();
    state
        .sessions
        .insert(store::SessionMeta {
            id: "s1".into(),
            project_id: id.clone(),
            title: "S".into(),
            ..Default::default()
        })
        .await
        .unwrap();

    state.steers.queue("s1").set_turn_active(true).await;
    let refused = delete(&router, &id).await;
    assert_eq!(refused.status(), StatusCode::CONFLICT);
    assert_eq!(body(refused).await, "Stop its running Sessions first");

    state.steers.queue("s1").set_turn_active(false).await;
    let deleted = delete(&router, &id).await;
    assert_eq!(deleted.status(), StatusCode::OK);
    assert!(state.sessions.get("s1").await.is_some());
    assert!(state.projects.get(&id).await.is_none());
    assert!(root.path().join("keep.txt").exists());
}
#[tokio::test]
async fn project_defaults_set_inherit_and_reset_to_global() {
    let dir = tempdir().unwrap();
    let router = build_router(state(dir.path()).await);
    let root = tempdir().unwrap();
    let created = post(
        &router,
        &format!(r#"{{"name":"P","root":"{}"}}"#, root.path().display()),
    )
    .await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let created = json(created).await;
    let id = created["id"].as_str().unwrap().to_string();
    assert!(created.get("defaultModel").is_none());

    let set = patch(
        &router,
        &id,
        r#"{"defaultModel":"claude-opus-5-5","defaultReasoningEffort":"high"}"#,
    )
    .await;
    assert_eq!(set.status(), StatusCode::OK);
    let set = json(set).await;
    assert_eq!(set["defaultModel"], "claude-opus-5-5");
    assert_eq!(set["defaultReasoningEffort"], "high");

    let omitted = patch(&router, &id, r#"{"name":"Renamed"}"#).await;
    assert_eq!(omitted.status(), StatusCode::OK);
    let omitted = json(omitted).await;
    assert_eq!(omitted["defaultModel"], "claude-opus-5-5");
    assert_eq!(omitted["defaultReasoningEffort"], "high");

    let session = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/sessions")
                .header("content-type", "application/json")
                .body(Body::from(format!(r#"{{"projectId":"{id}"}}"#)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(session.status(), StatusCode::CREATED);
    let session = json(session).await;
    assert_eq!(session["model"], "claude-opus-5-5");
    assert_eq!(session["thoughtLevel"], "high");

    let explicit = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/sessions")
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"projectId":"{id}","model":"explicit-model","thoughtLevel":"low"}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(explicit.status(), StatusCode::CREATED);
    let explicit = json(explicit).await;
    assert_eq!(explicit["model"], "explicit-model");
    assert_eq!(explicit["thoughtLevel"], "low");

    let cleared = patch(
        &router,
        &id,
        r#"{"defaultModel":"","defaultReasoningEffort":""}"#,
    )
    .await;
    assert_eq!(cleared.status(), StatusCode::OK);
    let cleared = json(cleared).await;
    assert!(cleared.get("defaultModel").is_none());
    assert!(cleared.get("defaultReasoningEffort").is_none());

    let inherited = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/sessions")
                .header("content-type", "application/json")
                .body(Body::from(format!(r#"{{"projectId":"{id}"}}"#)))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(inherited.status(), StatusCode::CREATED);
    let inherited = json(inherited).await;
    assert_eq!(inherited["model"], "gemini-3.8-flash");
    assert!(inherited.get("thoughtLevel").is_none());

    let reloaded = ProjectsStore::load(DataRoot::new(dir.path()).projects_file())
        .await
        .unwrap();
    let stored = reloaded.get(&id).await.unwrap();
    assert_eq!(stored.default_model, None);
    assert_eq!(stored.default_reasoning_effort, None);
}
