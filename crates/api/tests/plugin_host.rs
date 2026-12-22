#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::path::Path;
use std::sync::{Arc, Mutex};

use api::driver::SessionDriver;
use api::plugin_host;
use api::plugins::{PluginController, PluginIdentity, PluginStatusDto};
use api::routes::PromptImageDto;
use api::{build_router, AppState};
use async_trait::async_trait;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use axum::Router;
use futures::StreamExt;
use serde_json::{json, Value};
use store::sessions::ReviewerAssignment;
use store::{DataRoot, Project, ProjectsStore, SessionMeta, SessionState, SessionsStore};
use tower::ServiceExt;
use wick_core::events::EventBus;

struct TestPlugins;

#[async_trait]
impl PluginController for TestPlugins {
    async fn list(&self) -> Vec<PluginStatusDto> {
        vec![PluginStatusDto {
            id: "notes".into(),
            kind: "external".into(),
            enabled: true,
            dev_mode: false,
            active: true,
            state: "running".into(),
            generation: 1,
            error: None,
            manifest: None,
            app_project_id: Some("app_notes".into()),
            restart_pending: false,
            throttled: false,
        }]
    }
    async fn update(
        &self,
        id: &str,
        _patch: api::plugins::PluginUpdateRequest,
    ) -> Result<PluginStatusDto, api::plugins::PluginApiError> {
        Err(api::plugins::PluginApiError::NotFound(id.to_string()))
    }
    async fn reload(&self, id: &str) -> Result<PluginStatusDto, api::plugins::PluginApiError> {
        Err(api::plugins::PluginApiError::NotFound(id.to_string()))
    }
    async fn add_external(
        &self,
        _path: &str,
    ) -> Result<PluginStatusDto, api::plugins::PluginApiError> {
        Err(api::plugins::PluginApiError::Unavailable(
            "unavailable".into(),
        ))
    }
    async fn remove_external(&self, id: &str) -> Result<(), api::plugins::PluginApiError> {
        Err(api::plugins::PluginApiError::NotFound(id.to_string()))
    }
    async fn logs(&self, id: &str) -> Result<Vec<String>, api::plugins::PluginApiError> {
        Err(api::plugins::PluginApiError::NotFound(id.to_string()))
    }
    async fn is_enabled(&self, id: &str) -> bool {
        id != "off"
    }
    async fn is_model_available(&self, model: &str) -> Result<(), String> {
        if model == "bad-model" {
            return Err("unknown model 'bad-model'".into());
        }
        Ok(())
    }
    async fn resolve_external_target(
        &self,
        id: &str,
    ) -> Result<api::plugins::ExternalProxyTarget, api::plugins::PluginApiError> {
        Err(api::plugins::PluginApiError::NotFound(id.to_string()))
    }
    fn authenticate_plugin_token(&self, token: &str) -> Option<PluginIdentity> {
        match token {
            "read-token" => Some(PluginIdentity {
                id: "plugin.reader".into(),
                capabilities: vec!["projects.read".into()],
            }),
            "plain-token" => Some(PluginIdentity {
                id: "plugin.plain".into(),
                capabilities: Vec::new(),
            }),
            "notes-token" => Some(PluginIdentity {
                id: "notes".into(),
                capabilities: vec!["projects.read".into(), "sessions.write".into()],
            }),
            "other-token" => Some(PluginIdentity {
                id: "other".into(),
                capabilities: vec!["sessions.write".into()],
            }),
            "off-token" => Some(PluginIdentity {
                id: "off".into(),
                capabilities: vec!["sessions.write".into()],
            }),
            "noapp-token" => Some(PluginIdentity {
                id: "noapp".into(),
                capabilities: vec!["sessions.write".into()],
            }),
            _ => None,
        }
    }
}

#[derive(Default)]
struct RecordingDriver {
    prompts: Mutex<Vec<(String, String)>>,
    wakes: Mutex<Vec<(String, String)>>,
    cancels: Mutex<Vec<String>>,
}

#[async_trait]
impl SessionDriver for RecordingDriver {
    async fn prompt(
        &self,
        session_id: &str,
        text: &str,
        _images: Vec<PromptImageDto>,
    ) -> Result<(), String> {
        self.prompts
            .lock()
            .unwrap()
            .push((session_id.to_string(), text.to_string()));
        Ok(())
    }
    async fn cancel(&self, session_id: &str) -> Result<(), String> {
        self.cancels.lock().unwrap().push(session_id.to_string());
        Ok(())
    }
    async fn wake(
        &self,
        session_id: &str,
        text: &str,
        _images: Vec<PromptImageDto>,
    ) -> Result<(), String> {
        self.wakes
            .lock()
            .unwrap()
            .push((session_id.to_string(), text.to_string()));
        Ok(())
    }
    async fn connect(&self, _session_id: &str) -> Result<(), String> {
        Ok(())
    }
}

async fn setup(path: &Path) -> (AppState, String, Arc<RecordingDriver>) {
    let root = DataRoot::new(path.join("data"));
    let projects = ProjectsStore::load(root.projects_file()).await.unwrap();
    let project_root = path.join("project");
    std::fs::create_dir_all(&project_root).unwrap();
    projects
        .insert(Project {
            id: "p".into(),
            name: "Project One".into(),
            root: project_root.clone(),
            tools: Vec::new(),
            env: Default::default(),
            default_model: None,
            default_reasoning_effort: None,
            ..Default::default()
        })
        .await
        .unwrap();
    for id in ["notes", "other", "off"] {
        let app_root = root.app_dir(id);
        std::fs::create_dir_all(&app_root).unwrap();
        projects
            .upsert_app(id, &format!("App {id}"), app_root, Vec::new())
            .await
            .unwrap();
    }
    let sessions = SessionsStore::load(root.clone()).await.unwrap();
    let driver = Arc::new(RecordingDriver::default());
    let state = AppState::new(root, projects, sessions, Arc::new(EventBus::default()))
        .with_driver(driver.clone())
        .with_plugins(Arc::new(TestPlugins));
    (state, project_root.display().to_string(), driver)
}

async fn send(
    app: Router,
    method: Method,
    path: &str,
    authorization: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, axum::http::HeaderMap, Value) {
    let mut builder = Request::builder().method(method).uri(path);
    if let Some(value) = authorization {
        builder = builder.header("Authorization", value);
    }
    let body = match body {
        Some(value) => {
            builder = builder.header("content-type", "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    let response = app.oneshot(builder.body(body).unwrap()).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, headers, serde_json::from_slice(&bytes).unwrap())
}

async fn call(app: Router, path: &str, authorization: Option<&str>) -> (StatusCode, Value) {
    let (status, _, body) = send(app, Method::GET, path, authorization, None).await;
    (status, body)
}

fn app(state: AppState) -> Router {
    build_router(state.clone()).merge(plugin_host::router(state))
}

#[tokio::test]
async fn resolve_project_returns_project_for_token_with_capability() {
    let dir = tempfile::tempdir().unwrap();
    let (state, root, _) = setup(dir.path()).await;
    let (status, body) = call(
        app(state),
        "/plugin-host/v1/projects/p",
        Some("Bearer read-token"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({"id": "p", "name": "Project One", "root": root})
    );
}

#[tokio::test]
async fn resolve_project_rejects_missing_and_wrong_tokens_with_json_errors() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _, _) = setup(dir.path()).await;
    for authorization in [None, Some("Bearer wrong-token")] {
        let (status, body) = call(
            app(state.clone()),
            "/plugin-host/v1/projects/p",
            authorization,
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert!(body["error"].is_string(), "{body}");
        assert_eq!(body.as_object().unwrap().len(), 1, "{body}");
    }
}

#[tokio::test]
async fn resolve_project_rejects_token_without_capability() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _, _) = setup(dir.path()).await;
    let (status, body) = call(
        app(state),
        "/plugin-host/v1/projects/p",
        Some("Bearer plain-token"),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(body["error"].is_string(), "{body}");
    assert_eq!(body.as_object().unwrap().len(), 1, "{body}");
}

#[tokio::test]
async fn resolve_project_rejects_unknown_project() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _, _) = setup(dir.path()).await;
    let (status, body) = call(
        app(state),
        "/plugin-host/v1/projects/missing",
        Some("Bearer read-token"),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(body["error"].is_string(), "{body}");
    assert_eq!(body.as_object().unwrap().len(), 1, "{body}");
}

#[tokio::test]
async fn app_sessions_enforce_auth_capability_isolation_and_404() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _, _) = setup(dir.path()).await;
    state
        .sessions
        .insert(SessionMeta {
            id: "s_coding".into(),
            project_id: "p".into(),
            title: "Coding".into(),
            ..SessionMeta::default()
        })
        .await
        .unwrap();
    state
        .sessions
        .insert(SessionMeta {
            id: "s_other".into(),
            project_id: "app_other".into(),
            title: "Other".into(),
            ..SessionMeta::default()
        })
        .await
        .unwrap();

    for auth in [None, Some("Bearer revoked-token")] {
        let (status, _, body) = send(
            app(state.clone()),
            Method::GET,
            "/plugin-host/v1/sessions",
            auth,
            None,
        )
        .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
        assert!(body["error"].is_string());
    }

    for (auth, uri) in [
        ("Bearer read-token", "/plugin-host/v1/sessions"),
        ("Bearer plain-token", "/plugin-host/v1/sessions"),
        ("Bearer off-token", "/plugin-host/v1/sessions"),
        ("Bearer noapp-token", "/plugin-host/v1/sessions"),
        ("Bearer notes-token", "/plugin-host/v1/sessions/s_coding"),
        ("Bearer notes-token", "/plugin-host/v1/sessions/s_other"),
        (
            "Bearer notes-token",
            "/plugin-host/v1/sessions/s_coding/prompt",
        ),
        (
            "Bearer notes-token",
            "/plugin-host/v1/sessions/s_other/archive",
        ),
    ] {
        let method = if uri.ends_with("/prompt") || uri.ends_with("/archive") {
            Method::POST
        } else {
            Method::GET
        };
        let payload = uri.ends_with("/prompt").then(|| json!({"text": "hi"}));
        let (status, _, body) = send(app(state.clone()), method, uri, Some(auth), payload).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{auth} {uri}: {body}");
        assert!(body["error"].is_string());
    }

    let (status, _, body) = send(
        app(state),
        Method::GET,
        "/plugin-host/v1/sessions/s_missing",
        Some("Bearer notes-token"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
}

#[tokio::test]
async fn app_session_lifecycle_events_snapshot_sse_and_api_scoping() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _, driver) = setup(dir.path()).await;
    state
        .sessions
        .insert(SessionMeta {
            id: "s_coding".into(),
            project_id: "p".into(),
            title: "Coding".into(),
            ..SessionMeta::default()
        })
        .await
        .unwrap();

    let (status, _, body) = send(
        app(state.clone()),
        Method::POST,
        "/plugin-host/v1/sessions",
        Some("Bearer notes-token"),
        Some(json!({"title": "Bad", "model": "bad-model"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    let (status, _, created) = send(
        app(state.clone()),
        Method::POST,
        "/plugin-host/v1/sessions",
        Some("Bearer notes-token"),
        Some(json!({"title": "Scratchpad"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let session_id = created["id"].as_str().unwrap().to_string();
    assert_eq!(created["projectId"], "app_notes");

    let (status, all_sessions) = call(app(state.clone()), "/api/sessions", None).await;
    assert_eq!(status, StatusCode::OK);
    let ids: Vec<&str> = all_sessions
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["id"].as_str())
        .collect();
    assert_eq!(ids, vec!["s_coding"]);

    let (status, app_sessions) = call(
        app(state.clone()),
        "/api/sessions?projectId=app_notes",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(app_sessions.as_array().unwrap().len(), 1);
    assert_eq!(app_sessions[0]["id"], session_id);

    let (status, _, body) = send(
        app(state.clone()),
        Method::POST,
        &format!("/plugin-host/v1/sessions/{session_id}/prompt"),
        Some("Bearer notes-token"),
        Some(json!({"text": "first prompt"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        driver.prompts.lock().unwrap().as_slice(),
        &[(session_id.clone(), "first prompt".into())]
    );

    let (status, _, body) = send(
        app(state.clone()),
        Method::POST,
        &format!("/plugin-host/v1/sessions/{session_id}/steer"),
        Some("Bearer notes-token"),
        Some(json!({"text": "nudge"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        driver.wakes.lock().unwrap().as_slice(),
        &[(session_id.clone(), "nudge".into())]
    );

    let (status, _, detail) = send(
        app(state.clone()),
        Method::GET,
        &format!("/plugin-host/v1/sessions/{session_id}"),
        Some("Bearer notes-token"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{detail}");
    assert_eq!(detail["id"], session_id);
    assert_eq!(detail["status"]["state"], "working");

    let (status, _, snap) = send(
        app(state.clone()),
        Method::GET,
        &format!("/plugin-host/v1/sessions/{session_id}/events?tail=10"),
        Some("Bearer notes-token"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{snap}");
    assert!(snap["events"].as_array().unwrap().len() >= 2, "{snap}");
    assert_eq!(snap["status"]["state"], "working");

    let sse_resp = app(state.clone())
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!(
                    "/plugin-host/v1/sessions/{session_id}/events?tail=10&stream=1"
                ))
                .header("Authorization", "Bearer notes-token")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(sse_resp.status(), StatusCode::OK);
    let ct = sse_resp
        .headers()
        .get("content-type")
        .unwrap()
        .to_str()
        .unwrap();
    assert!(ct.starts_with("text/event-stream"), "{ct}");
    let mut stream = sse_resp.into_body().into_data_stream();
    let chunk = tokio::time::timeout(std::time::Duration::from_secs(2), stream.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let text = String::from_utf8_lossy(&chunk);
    assert!(text.contains("data:"), "{text}");
    state.steers.queue(&session_id).set_turn_active(true).await;
    let (status, _, body) = send(
        app(state.clone()),
        Method::POST,
        &format!("/plugin-host/v1/sessions/{session_id}/archive"),
        Some("Bearer notes-token"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");

    let (status, _, body) = send(
        app(state.clone()),
        Method::POST,
        &format!("/plugin-host/v1/sessions/{session_id}/cancel"),
        Some("Bearer notes-token"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    state.steers.queue(&session_id).set_turn_active(false).await;
    let (status, _, body) = send(
        app(state.clone()),
        Method::POST,
        &format!("/plugin-host/v1/sessions/{session_id}/archive"),
        Some("Bearer notes-token"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        state.sessions.get(&session_id).await.unwrap().state,
        SessionState::Archived
    );

    let (status, list) = call(
        app(state.clone()),
        "/plugin-host/v1/sessions",
        Some("Bearer notes-token"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list, json!([]));

    let (status, _, _) = send(
        app(state),
        Method::GET,
        &format!("/plugin-host/v1/sessions/{session_id}/events"),
        Some("Bearer notes-token"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn prompt_rejects_one_shot_goldfish_app_session_with_400() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _, _) = setup(dir.path()).await;
    state
        .sessions
        .insert(SessionMeta {
            id: "s_goldfish".into(),
            project_id: "app_notes".into(),
            title: "Goldfish".into(),
            reviewer: Some(ReviewerAssignment {
                parent_id: "s_parent".into(),
                role: "goldfish".into(),
                ticket_path: String::new(),
                starting_point: String::new(),
                tier: None,
                persona: None,
            }),
            ..SessionMeta::default()
        })
        .await
        .unwrap();

    let (status, _, body) = send(
        app(state),
        Method::POST,
        "/plugin-host/v1/sessions/s_goldfish/prompt",
        Some("Bearer notes-token"),
        Some(json!({"text": "hello"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body["error"].is_string());
}

#[tokio::test]
async fn app_breaker_throttles_over_30_creates_or_prompts_per_minute() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _, _) = setup(dir.path()).await;
    let mut first_id = String::new();
    for i in 0..30 {
        let (status, _, body) = send(
            app(state.clone()),
            Method::POST,
            "/plugin-host/v1/sessions",
            Some("Bearer notes-token"),
            Some(json!({"title": format!("s{i}")})),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED, "call {i}: {body}");
        if i == 0 {
            first_id = body["id"].as_str().unwrap().to_string();
        }
    }

    let (_, plugins_before) = call(app(state.clone()), "/api/plugins", None).await;
    let notes_before = plugins_before
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "notes")
        .unwrap();
    assert_ne!(notes_before["throttled"], json!(true));

    let (status, headers, body) = send(
        app(state.clone()),
        Method::POST,
        "/plugin-host/v1/sessions",
        Some("Bearer notes-token"),
        Some(json!({"title": "overflow"})),
    )
    .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    assert!(headers.get("retry-after").is_some(), "{headers:?}");

    let (status, headers, body) = send(
        app(state.clone()),
        Method::POST,
        &format!("/plugin-host/v1/sessions/{first_id}/prompt"),
        Some("Bearer notes-token"),
        Some(json!({"text": "throttled"})),
    )
    .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    assert!(headers.get("retry-after").is_some(), "{headers:?}");
    let (status, plugins_after) = call(app(state), "/api/plugins", None).await;
    assert_eq!(status, StatusCode::OK);
    let notes_after = plugins_after
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "notes")
        .unwrap();
    assert_eq!(notes_after["throttled"], json!(true));
}
