mod breaker;
mod sessions;

use axum::extract::{Path, State};
use axum::http::header::AUTHORIZATION;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Serialize;
use serde_json::json;

pub use breaker::AppBreaker;

use crate::state::AppState;

const READ_PROJECTS: &str = "projects.read";
const WRITE_SESSIONS: &str = "sessions.write";

#[derive(Serialize)]
struct ProjectResolution {
    id: String,
    name: String,
    root: String,
}

struct AppAccess {
    plugin_id: String,
    app: store::Project,
    session: Option<store::SessionMeta>,
}

fn error(status: StatusCode, message: impl Into<String>) -> Response {
    (status, Json(json!({"error": message.into()}))).into_response()
}

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let token = value.strip_prefix("Bearer ")?;
    if token.is_empty() {
        return None;
    }
    Some(token)
}

async fn require_app_session_access(
    state: &AppState,
    headers: &HeaderMap,
    session_id: Option<&str>,
) -> Result<AppAccess, Response> {
    let Some(token) = bearer_token(headers) else {
        return Err(error(
            StatusCode::UNAUTHORIZED,
            "missing or invalid Authorization bearer token",
        ));
    };
    let Some(identity) = state.plugins.authenticate_plugin_token(token) else {
        return Err(error(StatusCode::UNAUTHORIZED, "invalid plugin token"));
    };
    if !identity
        .capabilities
        .iter()
        .any(|cap| cap == WRITE_SESSIONS)
    {
        return Err(error(
            StatusCode::FORBIDDEN,
            "plugin lacks 'sessions.write' capability",
        ));
    }
    if !state.plugins.is_enabled(&identity.id).await {
        return Err(error(StatusCode::FORBIDDEN, "plugin is disabled"));
    }
    let app_id = format!("app_{}", identity.id);
    let Some(app) = state
        .projects
        .get(&app_id)
        .await
        .filter(|project| project.kind == store::ProjectKind::App && !project.removed)
    else {
        return Err(error(
            StatusCode::FORBIDDEN,
            "plugin has no active App Project",
        ));
    };
    let session = match session_id {
        Some(id) => {
            let Some(meta) = state.sessions.get(id).await else {
                return Err(error(
                    StatusCode::NOT_FOUND,
                    format!("Session '{id}' not found"),
                ));
            };
            if meta.project_id != app.id {
                return Err(error(
                    StatusCode::FORBIDDEN,
                    "Session does not belong to this App",
                ));
            }
            Some(meta)
        }
        None => None,
    };
    Ok(AppAccess {
        plugin_id: identity.id,
        app,
        session,
    })
}

async fn resolve_project(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let Some(token) = bearer_token(&headers) else {
        return error(
            StatusCode::UNAUTHORIZED,
            "missing or invalid Authorization bearer token",
        );
    };
    let Some(identity) = state.plugins.authenticate_plugin_token(token) else {
        return error(StatusCode::UNAUTHORIZED, "invalid plugin token");
    };
    if !identity.capabilities.iter().any(|cap| cap == READ_PROJECTS) {
        return error(
            StatusCode::FORBIDDEN,
            "plugin lacks 'projects.read' capability",
        );
    }
    let Some(project) = state.projects.get(&id).await else {
        return error(StatusCode::NOT_FOUND, format!("project '{id}' not found"));
    };
    (
        StatusCode::OK,
        Json(ProjectResolution {
            id: project.id,
            name: project.name,
            root: project.root.display().to_string(),
        }),
    )
        .into_response()
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/plugin-host/v1/projects/{id}", get(resolve_project))
        .route(
            "/plugin-host/v1/sessions",
            get(sessions::list).post(sessions::create),
        )
        .route("/plugin-host/v1/sessions/{id}", get(sessions::get))
        .route(
            "/plugin-host/v1/sessions/{id}/prompt",
            post(sessions::prompt),
        )
        .route("/plugin-host/v1/sessions/{id}/steer", post(sessions::steer))
        .route(
            "/plugin-host/v1/sessions/{id}/cancel",
            post(sessions::cancel),
        )
        .route(
            "/plugin-host/v1/sessions/{id}/archive",
            post(sessions::archive),
        )
        .route(
            "/plugin-host/v1/sessions/{id}/events",
            get(sessions::events),
        )
        .with_state(state)
}
