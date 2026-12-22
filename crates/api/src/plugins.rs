use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use axum::extract::{Path, Query, Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::routes::{EnvDto, EnvRequest};
use crate::state::AppState;

pub struct ActivityTracker {
    in_flight: AtomicUsize,
    last_activity_ms: AtomicU64,
}

impl Default for ActivityTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl ActivityTracker {
    pub fn new() -> Self {
        Self {
            in_flight: AtomicUsize::new(0),
            last_activity_ms: AtomicU64::new(0),
        }
    }

    pub fn begin(self: &Arc<Self>) -> ActiveRequestGuard {
        self.in_flight.fetch_add(1, Ordering::AcqRel);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        self.last_activity_ms.store(now, Ordering::Release);
        ActiveRequestGuard(Arc::clone(self))
    }

    pub fn in_flight(&self) -> usize {
        self.in_flight.load(Ordering::Acquire)
    }

    pub fn last_activity_ms(&self) -> u64 {
        self.last_activity_ms.load(Ordering::Acquire)
    }
}

pub struct ActiveRequestGuard(Arc<ActivityTracker>);

impl ActiveRequestGuard {
    pub fn tracker(&self) -> &Arc<ActivityTracker> {
        &self.0
    }
}

impl Drop for ActiveRequestGuard {
    fn drop(&mut self) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        self.0.last_activity_ms.store(now, Ordering::Release);
        self.0.in_flight.fetch_sub(1, Ordering::AcqRel);
    }
}

pub struct ExternalProxyTarget {
    pub upstream_base: String,
    pub token: Option<String>,
    pub prefix: String,
    pub max_ws_bytes: usize,
    pub guard: ActiveRequestGuard,
}

#[derive(Debug, thiserror::Error)]
pub enum PluginApiError {
    #[error("{0}")]
    BadRequest(String),
    #[error("{0}")]
    NotFound(String),
    #[error("{0}")]
    Conflict(String),
    #[error("{0}")]
    BadGateway(String),
    #[error("{0}")]
    Unavailable(String),
    #[error("{0}")]
    Internal(String),
}

impl IntoResponse for PluginApiError {
    fn into_response(self) -> Response {
        let status = match &self {
            Self::BadRequest(_) => StatusCode::BAD_REQUEST,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::Conflict(_) => StatusCode::CONFLICT,
            Self::BadGateway(_) => StatusCode::BAD_GATEWAY,
            Self::Unavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        (status, self.to_string()).into_response()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ExternalPluginSummary {
    pub title: String,
    pub version: String,
    pub capabilities: Vec<String>,
    pub has_server: bool,
    pub has_dev_url: bool,
    pub has_mcp: bool,
    pub ui: Option<serde_json::Value>,
    pub app: Option<AppManifestDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct AppManifestDto {
    pub title: String,
    pub icon: Option<String>,
    pub entry: String,
    pub layout: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PluginStatusDto {
    pub id: String,
    pub kind: String,
    pub enabled: bool,
    pub dev_mode: bool,
    pub active: bool,
    pub state: String,
    pub generation: u64,
    pub error: Option<String>,
    pub manifest: Option<ExternalPluginSummary>,
    pub app_project_id: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub restart_pending: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub throttled: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PluginUpdateRequest {
    pub enabled: Option<bool>,
    pub dev_mode: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct PluginLogsDto {
    pub lines: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct RemoveQuery {
    confirm: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, Serialize, ToSchema)]
pub struct ExternalPluginRequest {
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginIdentity {
    pub id: String,
    pub capabilities: Vec<String>,
}

#[async_trait]
pub trait PluginController: Send + Sync {
    async fn list(&self) -> Vec<PluginStatusDto>;
    async fn update(
        &self,
        id: &str,
        patch: PluginUpdateRequest,
    ) -> Result<PluginStatusDto, PluginApiError>;
    async fn reload(&self, id: &str) -> Result<PluginStatusDto, PluginApiError>;
    async fn add_external(&self, path: &str) -> Result<PluginStatusDto, PluginApiError>;
    async fn remove_external(&self, id: &str) -> Result<(), PluginApiError>;
    async fn logs(&self, id: &str) -> Result<Vec<String>, PluginApiError>;
    async fn is_enabled(&self, id: &str) -> bool;
    async fn is_model_available(&self, model: &str) -> Result<(), String>;
    async fn resolve_external_target(
        &self,
        id: &str,
    ) -> Result<ExternalProxyTarget, PluginApiError>;
    fn authenticate_plugin_token(&self, token: &str) -> Option<PluginIdentity>;
    fn skill_roots(&self) -> Vec<std::path::PathBuf> {
        Vec::new()
    }
    async fn secret_names(&self, id: &str) -> Result<Vec<String>, PluginApiError> {
        Err(PluginApiError::NotFound(format!("plugin '{id}' not found")))
    }
    async fn update_secrets(
        &self,
        id: &str,
        _set: BTreeMap<String, String>,
        _remove: Vec<String>,
    ) -> Result<(), PluginApiError> {
        Err(PluginApiError::NotFound(format!("plugin '{id}' not found")))
    }
    async fn quiesce(&self, _id: &str) -> Result<(), PluginApiError> {
        Ok(())
    }
}

pub async fn project_turn_active(
    sessions: &store::SessionsStore,
    steers: &wick_core::steer::SteerQueues,
    project_id: &str,
) -> bool {
    sessions
        .list(Some(project_id))
        .await
        .into_iter()
        .any(|session| {
            steers
                .get(&session.id)
                .is_some_and(|queue| queue.is_turn_active())
        })
}

async fn app_project_id(state: &AppState, plugin_id: &str) -> Option<String> {
    let plugins = state.plugins.list().await;
    plugins
        .into_iter()
        .find(|plugin| plugin.id == plugin_id)?
        .app_project_id
}

#[derive(Debug, Default)]
pub struct NoopPluginController;

#[async_trait]
impl PluginController for NoopPluginController {
    async fn list(&self) -> Vec<PluginStatusDto> {
        Vec::new()
    }

    async fn update(
        &self,
        id: &str,
        _patch: PluginUpdateRequest,
    ) -> Result<PluginStatusDto, PluginApiError> {
        Err(PluginApiError::NotFound(format!("plugin '{id}' not found")))
    }

    async fn reload(&self, id: &str) -> Result<PluginStatusDto, PluginApiError> {
        Err(PluginApiError::NotFound(format!("plugin '{id}' not found")))
    }

    async fn add_external(&self, _path: &str) -> Result<PluginStatusDto, PluginApiError> {
        Err(PluginApiError::Unavailable(
            "external plugins are not available".into(),
        ))
    }

    async fn remove_external(&self, id: &str) -> Result<(), PluginApiError> {
        Err(PluginApiError::NotFound(format!("plugin '{id}' not found")))
    }

    async fn logs(&self, id: &str) -> Result<Vec<String>, PluginApiError> {
        Err(PluginApiError::NotFound(format!("plugin '{id}' not found")))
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
        Err(PluginApiError::NotFound(format!("plugin '{id}' not found")))
    }

    fn authenticate_plugin_token(&self, _token: &str) -> Option<PluginIdentity> {
        None
    }
}

pub const LEGACY_DESIGN_ID: &str = "plugin.design";
pub fn require_plugin(
    plugin_id: &'static str,
    state: AppState,
) -> impl Fn(Request, Next) -> Pin<Box<dyn Future<Output = Response> + Send + 'static>>
       + Clone
       + Send
       + Sync
       + 'static {
    move |request, next| {
        let state = state.clone();
        Box::pin(async move {
            if state.plugins.is_enabled(plugin_id).await {
                next.run(request).await
            } else {
                StatusCode::NOT_FOUND.into_response()
            }
        })
    }
}

pub fn require_figcraft(
    state: AppState,
) -> impl Fn(Request, Next) -> Pin<Box<dyn Future<Output = Response> + Send + 'static>>
       + Clone
       + Send
       + Sync
       + 'static {
    move |request, next| {
        let state = state.clone();
        Box::pin(async move {
            if state.plugins.is_enabled("plugin.craft").await
                && state.plugins.is_enabled(LEGACY_DESIGN_ID).await
            {
                next.run(request).await
            } else {
                StatusCode::NOT_FOUND.into_response()
            }
        })
    }
}

#[utoipa::path(
    get,
    path = "/api/plugins",
    responses((status = 200, description = "All registered plugins", body = Vec<PluginStatusDto>))
)]
pub async fn list_plugins(State(state): State<AppState>) -> Json<Vec<PluginStatusDto>> {
    let mut plugins = state.plugins.list().await;
    for plugin in &mut plugins {
        plugin.throttled = state.app_breaker.throttled(&plugin.id);
    }
    Json(plugins)
}

#[utoipa::path(
    put,
    path = "/api/plugins/{id}",
    request_body = PluginUpdateRequest,
    params(("id" = String, Path, description = "Plugin id")),
    responses(
        (status = 200, description = "Updated plugin", body = PluginStatusDto),
        (status = 400, description = "Invalid update"),
        (status = 404, description = "Unknown plugin")
    )
)]
pub async fn update_plugin(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(patch): Json<PluginUpdateRequest>,
) -> Result<Json<PluginStatusDto>, PluginApiError> {
    if patch.enabled.is_none() && patch.dev_mode.is_none() {
        return Err(PluginApiError::BadRequest(
            "at least one of enabled or devMode is required".into(),
        ));
    }
    if patch.enabled == Some(false) {
        if let Some(project_id) = app_project_id(&state, &id).await {
            if project_turn_active(&state.sessions, &state.steers, &project_id).await {
                return Err(PluginApiError::Conflict(
                    "Stop the App's running Sessions first".into(),
                ));
            }
        }
    }
    state.plugins.update(&id, patch).await.map(Json)
}

#[utoipa::path(
    get,
    path = "/api/plugins/{id}/secrets",
    params(("id" = String, Path, description = "Plugin id")),
    responses(
        (status = 200, description = "Names of the Server secrets; values never leave the daemon", body = EnvDto),
        (status = 404, description = "Unknown plugin")
    )
)]
pub async fn get_plugin_secrets(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<EnvDto>, PluginApiError> {
    let names = state.plugins.secret_names(&id).await?;
    Ok(Json(EnvDto { names }))
}

#[utoipa::path(
    put,
    path = "/api/plugins/{id}/secrets",
    request_body = EnvRequest,
    params(("id" = String, Path, description = "Plugin id")),
    responses(
        (status = 200, description = "Names of the Server secrets after the change", body = EnvDto),
        (status = 400, description = "Invalid variable name"),
        (status = 404, description = "Unknown plugin")
    )
)]
pub async fn put_plugin_secrets(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(request): Json<EnvRequest>,
) -> Result<Json<EnvDto>, PluginApiError> {
    if let Some(name) = request
        .set
        .keys()
        .chain(&request.remove)
        .find(|name| !store::plugin_secrets::valid_secret_name(name))
    {
        return Err(PluginApiError::BadRequest(format!(
            "{name} is not a valid variable name"
        )));
    }
    state
        .plugins
        .update_secrets(&id, request.set, request.remove)
        .await?;
    let names = state.plugins.secret_names(&id).await?;
    Ok(Json(EnvDto { names }))
}

#[utoipa::path(
    post,
    path = "/api/plugins/{id}/reload",
    params(("id" = String, Path, description = "Plugin id")),
    responses(
        (status = 200, description = "Reloaded plugin", body = PluginStatusDto),
        (status = 400, description = "Plugin cannot be reloaded"),
        (status = 404, description = "Unknown plugin")
    )
)]
pub async fn reload_plugin(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<PluginStatusDto>, PluginApiError> {
    state.plugins.reload(&id).await.map(Json)
}

#[utoipa::path(
    get,
    path = "/api/plugins/{id}/logs",
    params(("id" = String, Path, description = "Plugin id")),
    responses(
        (status = 200, description = "Recent plugin log lines", body = PluginLogsDto),
        (status = 404, description = "Unknown plugin")
    )
)]
pub async fn plugin_logs(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<PluginLogsDto>, PluginApiError> {
    state
        .plugins
        .logs(&id)
        .await
        .map(|lines| Json(PluginLogsDto { lines }))
}

#[utoipa::path(
    post,
    path = "/api/plugins/external",
    request_body = ExternalPluginRequest,
    responses(
        (status = 201, description = "Registered external plugin", body = PluginStatusDto),
        (status = 400, description = "Invalid plugin path or manifest"),
        (status = 409, description = "Duplicate plugin id")
    )
)]
pub async fn add_external_plugin(
    State(state): State<AppState>,
    Json(payload): Json<ExternalPluginRequest>,
) -> Result<(StatusCode, Json<PluginStatusDto>), PluginApiError> {
    state
        .plugins
        .add_external(&payload.path)
        .await
        .map(|status| (StatusCode::CREATED, Json(status)))
}

#[utoipa::path(
    delete,
    path = "/api/plugins/external/{id}",
    params(
        ("id" = String, Path, description = "Plugin id"),
        ("confirm" = Option<bool>, Query, description = "Required (true) to remove an App, which archives its Sessions")
    ),
    responses(
        (status = 204, description = "External plugin removed"),
        (status = 400, description = "Plugin is not removable, or an App without confirm=true"),
        (status = 404, description = "Unknown plugin"),
        (status = 409, description = "A Session of the App is running")
    )
)]
pub async fn remove_external_plugin(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<RemoveQuery>,
) -> Result<StatusCode, PluginApiError> {
    if let Some(project_id) = app_project_id(&state, &id).await {
        if query.confirm != Some(true) {
            return Err(PluginApiError::BadRequest(
                "removing an App archives its Sessions; pass confirm=true".into(),
            ));
        }
        state.plugins.quiesce(&id).await?;
        if project_turn_active(&state.sessions, &state.steers, &project_id).await {
            return Err(PluginApiError::Conflict(
                "Stop the App's running Sessions first".into(),
            ));
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as u64);
        let ids = state
            .sessions
            .archive_project_sessions(&project_id, now)
            .await
            .map_err(|error| PluginApiError::Internal(error.to_string()))?;
        store::ArchivalSweeper::new(
            state.data_root.clone(),
            state.sessions.clone(),
            store::ArchivalConfig::default(),
        )
        .archive_session_ids(&ids, now)
        .await
        .map_err(|error| PluginApiError::Internal(error.to_string()))?;
        state
            .projects
            .mark_removed(&project_id)
            .await
            .map_err(|error| PluginApiError::Internal(error.to_string()))?;
    }
    state.plugins.remove_external(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_tracker_counts_requests_and_stamps_activity() {
        let tracker = Arc::new(ActivityTracker::new());
        assert_eq!(tracker.in_flight(), 0);
        assert_eq!(tracker.last_activity_ms(), 0);
        let first = tracker.begin();
        let second = tracker.begin();
        assert_eq!(tracker.in_flight(), 2);
        assert!(tracker.last_activity_ms() > 0);
        drop(first);
        assert_eq!(tracker.in_flight(), 1);
        drop(second);
        assert_eq!(tracker.in_flight(), 0);
    }

    #[tokio::test]
    async fn noop_controller_defaults_are_permissive_and_missing_plugins_are_not_found() {
        let noop = NoopPluginController;
        assert!(noop.list().await.is_empty());
        assert!(noop.is_enabled("plugin.craft").await);
        assert!(noop.is_model_available("claude/haiku").await.is_ok());
        assert!(matches!(
            noop.logs("plugin.craft").await,
            Err(PluginApiError::NotFound(_))
        ));
        assert!(matches!(
            noop.add_external("/tmp/p").await,
            Err(PluginApiError::Unavailable(_))
        ));
    }
}
