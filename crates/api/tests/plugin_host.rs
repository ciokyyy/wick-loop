#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::path::Path;
use std::sync::Arc;

use api::plugin_host;
use api::plugins::{PluginController, PluginIdentity};
use api::{build_router, AppState};
use async_trait::async_trait;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use store::{DataRoot, Project, ProjectsStore, SessionsStore};
use tower::ServiceExt;
use wick_core::events::EventBus;

struct TestPlugins;

#[async_trait]
impl PluginController for TestPlugins {
    async fn list(&self) -> Vec<api::plugins::PluginStatusDto> {
        Vec::new()
    }
    async fn update(
        &self,
        id: &str,
        _patch: api::plugins::PluginUpdateRequest,
    ) -> Result<api::plugins::PluginStatusDto, api::plugins::PluginApiError> {
        Err(api::plugins::PluginApiError::NotFound(id.to_string()))
    }
    async fn reload(
        &self,
        id: &str,
    ) -> Result<api::plugins::PluginStatusDto, api::plugins::PluginApiError> {
        Err(api::plugins::PluginApiError::NotFound(id.to_string()))
    }
    async fn add_external(
        &self,
        _path: &str,
    ) -> Result<api::plugins::PluginStatusDto, api::plugins::PluginApiError> {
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
    async fn is_enabled(&self, _id: &str) -> bool {
        true
    }
    async fn is_model_available(&self, _model: &str) -> Result<(), String> {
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
            _ => None,
        }
    }
}

async fn setup(path: &Path) -> (AppState, String) {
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
    let sessions = SessionsStore::load(root.clone()).await.unwrap();
    let state = AppState::new(root, projects, sessions, Arc::new(EventBus::default()))
        .with_plugins(Arc::new(TestPlugins));
    (state, project_root.display().to_string())
}

async fn call(app: Router, path: &str, authorization: Option<&str>) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(Method::GET).uri(path);
    if let Some(value) = authorization {
        builder = builder.header("Authorization", value);
    }
    let response = app
        .oneshot(builder.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, serde_json::from_slice(&bytes).unwrap())
}

fn app(state: AppState) -> Router {
    build_router(state.clone()).merge(plugin_host::router(state))
}

#[tokio::test]
async fn resolve_project_returns_project_for_token_with_capability() {
    let dir = tempfile::tempdir().unwrap();
    let (state, root) = setup(dir.path()).await;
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
    let (state, _) = setup(dir.path()).await;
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
    let (state, _) = setup(dir.path()).await;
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
    let (state, _) = setup(dir.path()).await;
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
