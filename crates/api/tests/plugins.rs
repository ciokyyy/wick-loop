#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use api::plugins::{
    ExternalProxyTarget, PluginApiError, PluginController, PluginStatusDto, PluginUpdateRequest,
};
use api::providers::{LoginError, LoginView, ProviderLogin, ProviderView, UsageView};
use api::status::{BinariesStatusDto, BinaryChecker};
use api::{build_router, AppState};
use async_trait::async_trait;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use serde_json::json;
use store::{DataRoot, Project, ProjectsStore, SessionMeta, SessionsStore};
use tower::ServiceExt;
use wick_core::events::EventBus;

#[derive(Default)]
struct TestPlugins {
    disabled: HashSet<String>,
}

impl TestPlugins {
    fn with_disabled(ids: &[&str]) -> Self {
        Self {
            disabled: ids.iter().map(|id| (*id).to_string()).collect(),
        }
    }
}

#[async_trait]
impl PluginController for TestPlugins {
    async fn list(&self) -> Vec<PluginStatusDto> {
        Vec::new()
    }
    async fn update(
        &self,
        id: &str,
        _patch: PluginUpdateRequest,
    ) -> Result<PluginStatusDto, PluginApiError> {
        Err(PluginApiError::NotFound(id.to_string()))
    }
    async fn reload(&self, id: &str) -> Result<PluginStatusDto, PluginApiError> {
        Err(PluginApiError::NotFound(id.to_string()))
    }
    async fn add_external(&self, _path: &str) -> Result<PluginStatusDto, PluginApiError> {
        Err(PluginApiError::Unavailable("unavailable".into()))
    }
    async fn remove_external(&self, id: &str) -> Result<(), PluginApiError> {
        Err(PluginApiError::NotFound(id.to_string()))
    }
    async fn logs(&self, id: &str) -> Result<Vec<String>, PluginApiError> {
        Err(PluginApiError::NotFound(id.to_string()))
    }
    async fn is_enabled(&self, id: &str) -> bool {
        !self.disabled.contains(id)
    }
    async fn is_model_available(&self, _model: &str) -> Result<(), String> {
        Ok(())
    }
    async fn resolve_external_target(
        &self,
        id: &str,
    ) -> Result<ExternalProxyTarget, PluginApiError> {
        Err(PluginApiError::NotFound(id.to_string()))
    }
    fn authenticate_plugin_token(&self, _token: &str) -> Option<api::plugins::PluginIdentity> {
        None
    }
}

struct TestLogin;

#[async_trait]
impl ProviderLogin for TestLogin {
    async fn usage(&self, _provider: &str, _refresh: bool) -> Result<UsageView, LoginError> {
        Ok(UsageView::default())
    }
    async fn providers(&self) -> Vec<ProviderView> {
        Vec::new()
    }
    async fn start(&self, _label: &str) -> Result<LoginView, LoginError> {
        Err(LoginError::unavailable("unavailable"))
    }
    async fn status(&self, _id: &str) -> Option<LoginView> {
        None
    }
    async fn cancel(&self, _id: &str) -> Result<(), LoginError> {
        Ok(())
    }
    async fn complete(&self, _id: &str, _address: &str) -> Result<LoginView, LoginError> {
        Err(LoginError::unavailable("unavailable"))
    }
    async fn sign_out(&self, _account_id: &str) -> Result<(), LoginError> {
        Ok(())
    }
}

struct TestBinaries;

#[async_trait]
impl BinaryChecker for TestBinaries {
    async fn binaries(&self, _refresh: bool) -> BinariesStatusDto {
        BinariesStatusDto {
            checked_at_ms: 0,
            binaries: Vec::new(),
        }
    }
}

async fn setup(path: &Path, disabled: &[&str]) -> AppState {
    let root = DataRoot::new(path.join("data"));
    let projects = ProjectsStore::load(root.projects_file()).await.unwrap();
    projects
        .insert(Project {
            id: "p".into(),
            name: "Project".into(),
            root: path.to_path_buf(),
            tools: Vec::new(),
            env: Default::default(),
            default_model: None,
            default_reasoning_effort: None,
            ..Default::default()
        })
        .await
        .unwrap();
    let sessions = SessionsStore::load(root.clone()).await.unwrap();
    sessions
        .insert(SessionMeta {
            id: "s".into(),
            project_id: "p".into(),
            ..SessionMeta::default()
        })
        .await
        .unwrap();
    AppState::new(root, projects, sessions, Arc::new(EventBus::default()))
        .with_plugins(Arc::new(TestPlugins::with_disabled(disabled)))
        .with_provider_login(Arc::new(TestLogin))
        .with_binaries(Arc::new(TestBinaries))
}

fn request(method: Method, uri: &str, body: Option<serde_json::Value>) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(value) => {
            builder = builder.header("content-type", "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    builder.body(body).unwrap()
}

async fn call_text(
    state: &AppState,
    method: Method,
    uri: &str,
    body: Option<serde_json::Value>,
) -> (StatusCode, String) {
    let response = build_router(state.clone())
        .oneshot(request(method, uri, body))
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

async fn call(
    state: &AppState,
    method: Method,
    uri: &str,
    body: Option<serde_json::Value>,
) -> StatusCode {
    build_router(state.clone())
        .oneshot(request(method, uri, body))
        .await
        .unwrap()
        .status()
}

fn write_spec(path: &Path) {
    let issues = path.join(".scratch/demo/issues");
    std::fs::create_dir_all(&issues).unwrap();
    std::fs::write(
        issues.join("01-demo.md"),
        "---\nstatus: todo\n---\n# 01: Demo\n",
    )
    .unwrap();
}

#[tokio::test]
async fn usage_plugin_gates_only_usage_routes() {
    let dir = tempfile::tempdir().unwrap();
    let enabled = setup(dir.path(), &[]).await;
    assert_eq!(
        call(&enabled, Method::GET, "/api/providers/claude/usage", None).await,
        StatusCode::OK
    );

    let disabled = setup(dir.path(), &["plugin.usage"]).await;
    assert_eq!(
        call(&disabled, Method::GET, "/api/providers/claude/usage", None).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&disabled, Method::GET, "/api/providers", None).await,
        StatusCode::OK
    );
}

#[tokio::test]
async fn status_plugin_gates_status_routes_but_not_session_events() {
    let dir = tempfile::tempdir().unwrap();
    let enabled = setup(dir.path(), &[]).await;
    for uri in [
        "/api/status/system",
        "/api/status/binaries",
        "/api/status/tokens",
    ] {
        assert_eq!(
            call(&enabled, Method::GET, uri, None).await,
            StatusCode::OK,
            "{uri}"
        );
    }

    let disabled = setup(dir.path(), &["plugin.status"]).await;
    for uri in [
        "/api/status/system",
        "/api/status/binaries",
        "/api/status/tokens",
    ] {
        assert_eq!(
            call(&disabled, Method::GET, uri, None).await,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
    }
    assert_eq!(
        call(&disabled, Method::GET, "/api/status/sessions/events", None).await,
        StatusCode::OK
    );
}

#[tokio::test]
async fn cache_plugin_gates_session_usage() {
    let dir = tempfile::tempdir().unwrap();
    let enabled = setup(dir.path(), &[]).await;
    assert_eq!(
        call(&enabled, Method::GET, "/api/sessions/s/usage", None).await,
        StatusCode::OK
    );

    let disabled = setup(dir.path(), &["plugin.cache"]).await;
    assert_eq!(
        call(&disabled, Method::GET, "/api/sessions/s/usage", None).await,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn spec_plugin_gates_build_routes() {
    let dir = tempfile::tempdir().unwrap();
    write_spec(dir.path());
    let enabled = setup(dir.path(), &[]).await;
    assert_eq!(
        call(&enabled, Method::GET, "/api/builds", None).await,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &enabled,
            Method::POST,
            "/api/sessions/s/build",
            Some(json!({"spec": "demo"}))
        )
        .await,
        StatusCode::OK
    );
    assert_eq!(
        call(&enabled, Method::GET, "/api/sessions/s/build", None).await,
        StatusCode::OK
    );
    let disabled = setup(dir.path(), &["plugin.spec"]).await;
    assert_eq!(
        call(&disabled, Method::GET, "/api/builds", None).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&disabled, Method::GET, "/api/sessions/s/build", None).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &disabled,
            Method::POST,
            "/api/sessions/s/build",
            Some(json!({"spec": "demo"}))
        )
        .await,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn workspace_plugins_gate_routes() {
    let dir = tempfile::tempdir().unwrap();
    let enabled = setup(dir.path(), &[]).await;
    for uri in ["/api/personas", "/api/skills", "/api/craft", "/api/prompts"] {
        assert_eq!(
            call(&enabled, Method::GET, uri, None).await,
            StatusCode::OK,
            "{uri}"
        );
    }

    let personas_off = setup(dir.path(), &["plugin.personas"]).await;
    assert_eq!(
        call(&personas_off, Method::GET, "/api/personas", None).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&personas_off, Method::GET, "/api/skills", None).await,
        StatusCode::OK
    );

    let skills_off = setup(dir.path(), &["plugin.skills"]).await;
    for uri in [
        "/api/skills",
        "/api/skills/demo",
        "/api/skills/demo/history",
    ] {
        assert_eq!(
            call(&skills_off, Method::GET, uri, None).await,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
    }
    assert_eq!(
        call(&skills_off, Method::GET, "/api/personas", None).await,
        StatusCode::OK
    );

    let craft_off = setup(dir.path(), &["plugin.craft"]).await;
    assert_eq!(
        call(&craft_off, Method::GET, "/api/craft", None).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&craft_off, Method::GET, "/api/prompts", None).await,
        StatusCode::OK
    );

    let prompts_off = setup(dir.path(), &["plugin.prompts"]).await;
    assert_eq!(
        call(&prompts_off, Method::GET, "/api/prompts", None).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&prompts_off, Method::GET, "/api/prompts/demo", None).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            &prompts_off,
            Method::PUT,
            "/api/prompts/demo",
            Some(json!({"text": "x"}))
        )
        .await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&prompts_off, Method::DELETE, "/api/prompts/demo", None).await,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&prompts_off, Method::GET, "/api/craft", None).await,
        StatusCode::OK
    );
}

#[tokio::test]
async fn service_plugins_gate_routes() {
    let dir = tempfile::tempdir().unwrap();
    let enabled = setup(dir.path(), &[]).await;
    assert_eq!(
        call(&enabled, Method::GET, "/api/push/key", None).await,
        StatusCode::OK
    );
    assert_eq!(
        call(
            &enabled,
            Method::POST,
            "/api/push/visible",
            Some(json!({"sessionId": "s"}))
        )
        .await,
        StatusCode::NO_CONTENT
    );
    let audio = Request::builder()
        .method(Method::POST)
        .uri("/api/transcribe")
        .header("content-type", "audio/webm")
        .body(Body::from("audio"))
        .unwrap();
    let response = build_router(enabled.clone()).oneshot(audio).await.unwrap();
    assert_eq!(response.status(), StatusCode::CONFLICT);

    let personas_off = setup(dir.path(), &["plugin.personas"]).await;
    let (status, body) = call_text(
        &personas_off,
        Method::POST,
        "/api/sessions/s/subagents",
        Some(json!({
            "action": "spawn",
            "role": "goldfish",
            "text": "check",
            "persona": "reviewer"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body, "plugin.personas is disabled");

    let disabled = setup(
        dir.path(),
        &["plugin.transcribe", "plugin.push", "plugin.supervision"],
    )
    .await;
    let audio = Request::builder()
        .method(Method::POST)
        .uri("/api/transcribe")
        .header("content-type", "audio/webm")
        .body(Body::from("audio"))
        .unwrap();
    let response = build_router(disabled.clone()).oneshot(audio).await.unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    for (method, uri, body) in [
        (Method::GET, "/api/push/key", None),
        (
            Method::POST,
            "/api/push/subscribe",
            Some(json!({"endpoint": "e", "p256dh": "k", "auth": "a"})),
        ),
        (
            Method::POST,
            "/api/push/unsubscribe",
            Some(json!({"endpoint": "e"})),
        ),
        (
            Method::POST,
            "/api/push/visible",
            Some(json!({"sessionId": "s"})),
        ),
        (Method::POST, "/api/push/test", None),
    ] {
        assert_eq!(
            call(&disabled, method, uri, body).await,
            StatusCode::NOT_FOUND,
            "{uri}"
        );
    }
    assert_eq!(
        call(
            &disabled,
            Method::POST,
            "/api/sessions/s/subagents",
            Some(json!({
                "action": "spawn",
                "role": "goldfish",
                "text": "check",
                "persona": "reviewer"
            }))
        )
        .await,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn disabled_personas_plugin_rejects_goldfish_persona_spawn() {
    let dir = tempfile::tempdir().unwrap();
    let disabled = setup(dir.path(), &["plugin.personas"]).await;
    let (status, body) = call_text(
        &disabled,
        Method::POST,
        "/api/sessions/s/subagents",
        Some(json!({
            "action": "spawn",
            "role": "goldfish",
            "text": "check",
            "persona": "reviewer"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body, "plugin.personas is disabled");
}

#[derive(Default)]
struct AppPlugins {
    disabled: std::sync::atomic::AtomicBool,
    secrets: std::sync::Mutex<std::collections::BTreeMap<String, String>>,
    calls: std::sync::Mutex<Vec<String>>,
}

#[async_trait]
impl PluginController for AppPlugins {
    async fn list(&self) -> Vec<PluginStatusDto> {
        vec![PluginStatusDto {
            id: "notes".into(),
            kind: "external".into(),
            enabled: !self.disabled.load(std::sync::atomic::Ordering::SeqCst),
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
        _patch: PluginUpdateRequest,
    ) -> Result<PluginStatusDto, PluginApiError> {
        self.calls.lock().unwrap().push(format!("update {id}"));
        Ok(self.list().await.remove(0))
    }
    async fn reload(&self, id: &str) -> Result<PluginStatusDto, PluginApiError> {
        Err(PluginApiError::NotFound(id.to_string()))
    }
    async fn add_external(&self, _path: &str) -> Result<PluginStatusDto, PluginApiError> {
        Err(PluginApiError::Unavailable("unavailable".into()))
    }
    async fn remove_external(&self, id: &str) -> Result<(), PluginApiError> {
        self.calls.lock().unwrap().push(format!("remove {id}"));
        Ok(())
    }
    async fn logs(&self, id: &str) -> Result<Vec<String>, PluginApiError> {
        Err(PluginApiError::NotFound(id.to_string()))
    }
    async fn is_enabled(&self, _id: &str) -> bool {
        true
    }
    async fn is_model_available(&self, _model: &str) -> Result<(), String> {
        Ok(())
    }
    async fn resolve_external_target(
        &self,
        id: &str,
    ) -> Result<ExternalProxyTarget, PluginApiError> {
        Err(PluginApiError::NotFound(id.to_string()))
    }
    fn authenticate_plugin_token(&self, _token: &str) -> Option<api::plugins::PluginIdentity> {
        None
    }
    async fn secret_names(&self, _id: &str) -> Result<Vec<String>, PluginApiError> {
        Ok(self.secrets.lock().unwrap().keys().cloned().collect())
    }
    async fn update_secrets(
        &self,
        _id: &str,
        set: std::collections::BTreeMap<String, String>,
        remove: Vec<String>,
    ) -> Result<(), PluginApiError> {
        let mut secrets = self.secrets.lock().unwrap();
        secrets.extend(set);
        secrets.retain(|name, _| !remove.contains(name));
        Ok(())
    }
    async fn quiesce(&self, id: &str) -> Result<(), PluginApiError> {
        self.calls.lock().unwrap().push(format!("quiesce {id}"));
        Ok(())
    }
}

async fn app_state(path: &Path) -> (AppState, Arc<AppPlugins>) {
    let state = setup(path, &[]).await;
    state
        .projects
        .upsert_app("notes", "Notes", path.join("apps/notes"), Vec::new())
        .await
        .unwrap();
    state
        .sessions
        .insert(SessionMeta {
            id: "app_s".into(),
            project_id: "app_notes".into(),
            ..SessionMeta::default()
        })
        .await
        .unwrap();
    let plugins = Arc::new(AppPlugins::default());
    (state.with_plugins(plugins.clone()), plugins)
}

#[tokio::test]
async fn apps_have_their_own_list_and_stay_out_of_the_project_list_and_delete() {
    let dir = tempfile::tempdir().unwrap();
    let (state, plugins) = app_state(dir.path()).await;
    let (_, projects) = call_text(&state, Method::GET, "/api/projects", None).await;
    let projects: serde_json::Value = serde_json::from_str(&projects).unwrap();
    let ids: Vec<_> = projects
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].clone())
        .collect();
    assert_eq!(ids, [json!("p")]);
    assert_eq!(projects[0]["kind"], "project");

    let (status, apps) = call_text(&state, Method::GET, "/api/apps", None).await;
    assert_eq!(status, StatusCode::OK);
    let apps: serde_json::Value = serde_json::from_str(&apps).unwrap();
    assert_eq!(apps[0]["id"], "app_notes");
    assert_eq!(apps[0]["kind"], "app");
    assert_eq!(apps[0]["appPluginId"], "notes");

    plugins
        .disabled
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let (_, apps) = call_text(&state, Method::GET, "/api/apps", None).await;
    assert_eq!(apps, "[]");

    let status = call(&state, Method::DELETE, "/api/projects/app_notes", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(state.projects.get("app_notes").await.is_some());
}

#[tokio::test]
async fn secrets_are_written_and_only_their_names_come_back() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _) = app_state(dir.path()).await;
    let put = json!({"set": {"API_TOKEN": "hunter2", "REGION": "eu"}, "remove": []});
    let (status, body) =
        call_text(&state, Method::PUT, "/api/plugins/notes/secrets", Some(put)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&body).unwrap(),
        json!({"names": ["API_TOKEN", "REGION"]})
    );
    let del = json!({"set": {}, "remove": ["REGION"]});
    call_text(&state, Method::PUT, "/api/plugins/notes/secrets", Some(del)).await;
    let (_, body) = call_text(&state, Method::GET, "/api/plugins/notes/secrets", None).await;
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&body).unwrap(),
        json!({"names": ["API_TOKEN"]})
    );
    assert!(!body.contains("hunter2"));
    let bad = json!({"set": {"1bad": "x"}, "remove": []});
    let status = call(&state, Method::PUT, "/api/plugins/notes/secrets", Some(bad)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn an_app_is_not_disabled_or_removed_during_a_turn_and_removal_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let (state, plugins) = app_state(dir.path()).await;
    state.steers.queue("app_s").set_turn_active(true).await;

    let off = json!({"enabled": false});
    let status = call(&state, Method::PUT, "/api/plugins/notes", Some(off.clone())).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let status = call(&state, Method::DELETE, "/api/plugins/external/notes", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(plugins.calls.lock().unwrap().is_empty());

    let uri = "/api/plugins/external/notes?confirm=true";
    let status = call(&state, Method::DELETE, uri, None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(*plugins.calls.lock().unwrap(), ["quiesce notes"]);
    assert!(!state.projects.get("app_notes").await.unwrap().removed);

    state.steers.queue("app_s").set_turn_active(false).await;
    assert_eq!(
        call(&state, Method::DELETE, uri, None).await,
        StatusCode::NO_CONTENT
    );
    let project = state.projects.get("app_notes").await.unwrap();
    assert!(project.removed);
    assert_eq!(
        state.sessions.get("app_s").await.unwrap().state,
        store::SessionState::Archived
    );
    assert_eq!(
        plugins.calls.lock().unwrap().last().map(String::as_str),
        Some("remove notes")
    );
    let (_, apps) = call_text(&state, Method::GET, "/api/apps", None).await;
    assert_eq!(apps, "[]");
    assert_eq!(
        call(&state, Method::PUT, "/api/plugins/notes", Some(off)).await,
        StatusCode::OK
    );
}
