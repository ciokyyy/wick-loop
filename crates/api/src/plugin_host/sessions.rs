use axum::body::Bytes;
use axum::extract::rejection::QueryRejection;
use axum::extract::{Path, Query, State};
use axum::http::header::{ACCEPT, RETRY_AFTER};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use store::SessionState;

use super::{error, require_app_session_access, AppAccess};
use crate::routes::{self, CreateSessionRequest, SessionDto};
use crate::sse::{self, EventsQuery, MAX_PAGE_LIMIT, PAGE_LIMIT};
use crate::state::AppState;
use crate::turn::{self, PromptRequest, SteerRequest};

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct NewSession {
    title: Option<String>,
    model: Option<String>,
    thought_level: Option<String>,
}

#[derive(Serialize)]
struct SessionView {
    #[serde(flatten)]
    session: SessionDto,
    status: Option<Value>,
}

#[derive(Deserialize)]
pub(super) struct EventsParams {
    tail: Option<usize>,
    after_seq: Option<u64>,
    stream: Option<String>,
}

fn parse<T: DeserializeOwned + Default>(body: &Bytes) -> Result<T, Response> {
    if body.is_empty() {
        return Ok(T::default());
    }
    serde_json::from_slice(body)
        .map_err(|e| error(StatusCode::BAD_REQUEST, format!("invalid body: {e}")))
}

fn parse_required<T: DeserializeOwned>(body: &Bytes) -> Result<T, Response> {
    serde_json::from_slice(body)
        .map_err(|e| error(StatusCode::BAD_REQUEST, format!("invalid body: {e}")))
}

fn failed((status, message): (StatusCode, String)) -> Response {
    error(status, message)
}

fn ok() -> Response {
    Json(json!({})).into_response()
}

fn admit(state: &AppState, access: &AppAccess) -> Result<(), Response> {
    state.app_breaker.admit(&access.plugin_id).map_err(|wait| {
        let seconds = wait.as_secs_f64().ceil().max(1.0) as u64;
        let mut response = error(
            StatusCode::TOO_MANY_REQUESTS,
            format!("too many Session creates and prompts; retry in {seconds}s"),
        );
        response.headers_mut().insert(RETRY_AFTER, seconds.into());
        response
    })
}

pub(super) async fn list(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let access = match require_app_session_access(&state, &headers, None).await {
        Ok(access) => access,
        Err(response) => return response,
    };
    let mut sessions = state.sessions.list(Some(&access.app.id)).await;
    sessions.retain(|meta| meta.state != SessionState::Archived);
    sessions.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| b.id.cmp(&a.id))
    });
    Json(
        sessions
            .into_iter()
            .map(routes::session_dto)
            .collect::<Vec<_>>(),
    )
    .into_response()
}

pub(super) async fn create(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let access = match require_app_session_access(&state, &headers, None).await {
        Ok(access) => access,
        Err(response) => return response,
    };
    let request: NewSession = match parse(&body) {
        Ok(request) => request,
        Err(response) => return response,
    };
    if let Some(model) = &request.model {
        if let Err(message) = state.plugins.is_model_available(model).await {
            return error(StatusCode::BAD_REQUEST, message);
        }
    }
    if let Err(response) = admit(&state, &access) {
        return response;
    }
    let created = routes::create_session_in(
        &state,
        CreateSessionRequest {
            project_id: access.app.id,
            title: request.title,
            model: request.model,
            thought_level: request.thought_level,
        },
    )
    .await;
    match created {
        Ok(session) => (StatusCode::CREATED, Json(session)).into_response(),
        Err(rejected) => failed(rejected),
    }
}

pub(super) async fn get(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let access = match require_app_session_access(&state, &headers, Some(&id)).await {
        Ok(access) => access,
        Err(response) => return response,
    };
    let Some(meta) = access.session else {
        return error(StatusCode::NOT_FOUND, "Session not found");
    };
    let status = sse::latest_status(&state, &meta).await;
    Json(SessionView {
        session: routes::session_dto(meta),
        status,
    })
    .into_response()
}

pub(super) async fn prompt(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    let access = match require_app_session_access(&state, &headers, Some(&id)).await {
        Ok(access) => access,
        Err(response) => return response,
    };
    let request: PromptRequest = match parse_required(&body) {
        Ok(request) => request,
        Err(response) => return response,
    };
    if let Err(rejected) = routes::reject_one_shot(&state, &id).await {
        return failed(rejected);
    }
    if let Err(response) = admit(&state, &access) {
        return response;
    }
    match turn::prompt(&state, &id, request).await {
        Ok(()) => ok(),
        Err(rejected) => failed(rejected),
    }
}

pub(super) async fn steer(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    body: Bytes,
) -> Response {
    if let Err(response) = require_app_session_access(&state, &headers, Some(&id)).await {
        return response;
    }
    let request: SteerRequest = match parse_required(&body) {
        Ok(request) => request,
        Err(response) => return response,
    };
    if let Err(rejected) = routes::reject_one_shot(&state, &id).await {
        return failed(rejected);
    }
    match turn::steer(&state, &id, request).await {
        Ok(()) => ok(),
        Err(rejected) => failed(rejected),
    }
}

pub(super) async fn cancel(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Err(response) = require_app_session_access(&state, &headers, Some(&id)).await {
        return response;
    }
    match state.supervisor.cancel(&state, &id, true).await {
        Ok(()) => ok(),
        Err(rejected) => failed(rejected),
    }
}

pub(super) async fn archive(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let access = match require_app_session_access(&state, &headers, Some(&id)).await {
        Ok(access) => access,
        Err(response) => return response,
    };
    let Some(meta) = access.session else {
        return error(StatusCode::NOT_FOUND, "Session not found");
    };
    if meta.state == SessionState::Archived {
        return ok();
    }
    if state.steers.queue(&id).is_turn_active() {
        return error(
            StatusCode::CONFLICT,
            "Session has a running turn; cancel it first",
        );
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64);
    let archived = store::ArchivalSweeper::new(
        state.data_root.clone(),
        state.sessions.clone(),
        store::ArchivalConfig::default(),
    )
    .archive_session_ids(&[id], now)
    .await;
    match archived {
        Ok(()) => ok(),
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub(super) async fn events(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    params: Result<Query<EventsParams>, QueryRejection>,
) -> Response {
    let access = match require_app_session_access(&state, &headers, Some(&id)).await {
        Ok(access) => access,
        Err(response) => return response,
    };
    let Ok(Query(params)) = params else {
        return error(StatusCode::BAD_REQUEST, "invalid query");
    };
    let Some(meta) = access.session else {
        return error(StatusCode::NOT_FOUND, "Session not found");
    };
    if meta.state == SessionState::Archived {
        return error(StatusCode::CONFLICT, "Session is archived");
    }
    let wants_stream = params.stream.as_deref() == Some("1")
        || headers
            .get(ACCEPT)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|accept| accept.contains("text/event-stream"));
    if wants_stream {
        let query = EventsQuery {
            after: params.after_seq,
            limit: params.tail,
        };
        return sse::session_events_handler(state, id, Query(query))
            .await
            .into_response();
    }
    let Ok(log) = state.get_event_log(&id).await else {
        return error(StatusCode::NOT_FOUND, "Session has no events");
    };
    let events = match params.after_seq {
        Some(after) => log.replay(Some(after)).await,
        None => {
            log.tail(params.tail.unwrap_or(PAGE_LIMIT).min(MAX_PAGE_LIMIT))
                .await
        }
    };
    match events {
        Ok(events) => {
            let mut body = sse::snapshot_body(&log).await;
            body["events"] = json!(events);
            Json(body).into_response()
        }
        Err(e) => error(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}
