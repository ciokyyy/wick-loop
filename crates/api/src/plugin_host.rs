use axum::extract::{Path, State};
use axum::http::header::AUTHORIZATION;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use serde_json::json;

use crate::state::AppState;

const READ_PROJECTS: &str = "projects.read";

#[derive(Serialize)]
struct ProjectResolution {
    id: String,
    name: String,
    root: String,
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
        .with_state(state)
}
