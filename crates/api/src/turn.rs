use axum::http::StatusCode;
use serde::Deserialize;
use std::time::{SystemTime, UNIX_EPOCH};
use utoipa::ToSchema;
use wick_core::events::{EventKind, SessionEvent};
use wick_core::steer::{PromptOrigin, SteerImage, SteerKind};

use crate::state::AppState;

/// The HTTP shape of a turn error: what the route layer turns into a response and what the
/// subagent layer logs.
pub(crate) type Error = (StatusCode, String);

#[derive(Deserialize, ToSchema)]
pub struct PromptImageDto {
    #[serde(rename = "mimeType")]
    pub mime_type: String,
    #[serde(rename = "dataBase64")]
    pub data_base64: String,
    /// The browser's file name, used only to name the copy saved under the Project.
    #[serde(default)]
    pub name: Option<String>,
}

/// A non-image attachment: saved to the Project, never sent on the model wire.
#[derive(Deserialize, ToSchema)]
pub struct PromptFileDto {
    pub name: String,
    #[serde(rename = "dataBase64")]
    pub data_base64: String,
}

#[derive(Deserialize, ToSchema)]
pub struct PromptRequest {
    pub text: String,
    #[serde(default)]
    pub images: Vec<PromptImageDto>,
    #[serde(default)]
    pub files: Vec<PromptFileDto>,
    #[serde(default)]
    pub voice: bool,
    #[serde(default)]
    #[schema(value_type = Option<String>)]
    pub origin: Option<PromptOrigin>,
}

#[derive(Deserialize, ToSchema)]
pub struct SteerRequest {
    pub text: String,
    #[serde(default)]
    pub images: Vec<PromptImageDto>,
    #[serde(default)]
    pub files: Vec<PromptFileDto>,
    #[serde(default)]
    pub voice: bool,
    #[serde(default)]
    #[schema(value_type = Option<String>)]
    pub origin: Option<PromptOrigin>,
}

/// Writes this prompt's attachments under the Session's Project and answers the Project-relative
/// path of each non-image file. A Session whose Project is gone saves nothing.
async fn save_attachments(
    state: &AppState,
    meta: &store::SessionMeta,
    id: &str,
    images: &[PromptImageDto],
    files: &[PromptFileDto],
) -> Result<Vec<String>, Error> {
    let Some(project) = state.projects.get(&meta.project_id).await else {
        return Ok(Vec::new());
    };
    crate::attachments::save(&project.root, id, images, files).map_err(|error| {
        let status = if error.kind() == std::io::ErrorKind::InvalidInput {
            StatusCode::BAD_REQUEST
        } else {
            StatusCode::INTERNAL_SERVER_ERROR
        };
        (status, format!("Could not save the attachment: {error}"))
    })
}

enum PreparedPrompt {
    Steered,
    Ready {
        text: String,
        images: Vec<PromptImageDto>,
        log: store::EventLog,
        working_seq: u64,
    },
}

async fn prepare_prompt(
    state: &AppState,
    id: &str,
    payload: PromptRequest,
) -> Result<PreparedPrompt, Error> {
    let meta = state
        .sessions
        .get(id)
        .await
        .ok_or_else(|| (StatusCode::NOT_FOUND, "Session not found".into()))?;
    state
        .plugins
        .is_model_available(&meta.model)
        .await
        .map_err(|msg| (StatusCode::CONFLICT, msg))?;
    crate::session_setup::validate_images(state, &meta, &payload.images).await?;
    if state.steers.queue(id).is_turn_active() {
        let steer = SteerRequest {
            text: payload.text,
            images: payload.images,
            files: payload.files,
            voice: payload.voice,
            origin: payload.origin,
        };
        self::steer(state, id, steer).await?;
        return Ok(PreparedPrompt::Steered);
    }
    let saved = save_attachments(state, &meta, id, &payload.images, &payload.files).await?;
    let clean = crate::attachments::with_saved_files(&payload.text, &saved);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    state
        .sessions
        .touch(id, now)
        .await
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;

    let log = state
        .get_event_log(id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let mut data = serde_json::json!({
        "text": clean,
        "imagesCount": payload.images.len()
    });
    if payload.voice {
        data["voice"] = serde_json::json!(true);
    }
    if let Some(origin) = payload.origin {
        data["origin"] = serde_json::json!(origin);
    }
    let event = SessionEvent::new(id, 0, EventKind::Prompt, data);
    let appended = log
        .append(event)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let prompt_seq = appended.seq;
    state.event_bus.publish(appended);

    let status_event = SessionEvent::new(
        id,
        0,
        EventKind::Status,
        serde_json::json!({ "state": "working" }),
    );
    let working_seq = match log.append(status_event).await {
        Ok(appended_status) => {
            let seq = appended_status.seq;
            state.event_bus.publish(appended_status);
            seq
        }
        Err(_) => prompt_seq,
    };

    Ok(PreparedPrompt::Ready {
        text: crate::attachments::with_voice_note(&clean, payload.voice),
        images: payload.images,
        log,
        working_seq,
    })
}

async fn publish_driver_failure(
    state: &AppState,
    log: &store::EventLog,
    session_id: &str,
    working_seq: u64,
    message: String,
) {
    let recent = log.replay(Some(working_seq)).await.unwrap_or_default();
    let has_error = recent.iter().any(|event| event.kind == EventKind::Error);
    let has_idle = recent
        .iter()
        .any(|event| event.kind == EventKind::Status && event.data["state"] == "idle");
    if !has_error {
        let error_event = SessionEvent::new(
            session_id,
            0,
            EventKind::Error,
            serde_json::json!({ "message": message, "terminal": true, "source": "api" }),
        );
        if let Ok(appended) = log.append(error_event).await {
            state.event_bus.publish(appended);
        }
    }
    if !has_idle {
        let idle_event = SessionEvent::new(
            session_id,
            0,
            EventKind::Status,
            serde_json::json!({ "state": "idle" }),
        );
        if let Ok(appended) = log.append(idle_event).await {
            state.event_bus.publish(appended);
        }
    }
}

pub async fn close_dead_turn(state: &AppState, meta: &store::SessionMeta, message: &str) {
    if meta.state == store::SessionState::Archived
        || !state.data_root.session_events_dir(&meta.id).is_dir()
    {
        return;
    }
    let Ok(log) = state.get_event_log(&meta.id).await else {
        return;
    };
    let latest = log.latest(&EventKind::Status).await.ok().flatten();
    let Some(working) = latest.filter(|status| status.data["state"] == "working") else {
        return;
    };
    if let Err(error) = crate::supervision::queue_death(state, meta, working.at, message).await {
        tracing::warn!(?error, session = %meta.id, "could not tell the parent of a dead turn");
    }
    append_end(&log, &meta.id, message).await;
}

async fn append_end(log: &store::EventLog, id: &str, message: &str) {
    let error = serde_json::json!({ "message": message, "terminal": true, "source": "api" });
    let idle = serde_json::json!({ "state": "idle" });
    for (kind, data) in [(EventKind::Error, error), (EventKind::Status, idle)] {
        if let Err(error) = log.append(SessionEvent::new(id, 0, kind, data)).await {
            tracing::warn!(%error, session = %id, "could not end a dead turn");
        }
    }
}
/// Axum drops a handler when its client leaves; a dropped engine start never ends its turn.
async fn outlive_client(
    turn: impl std::future::Future<Output = Result<(), Error>> + Send + 'static,
) -> Result<(), Error> {
    tokio::spawn(turn)
        .await
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?
}

/// Runs a prompt turn. A turn already running takes the message as a steer.
pub(crate) async fn prompt(
    state: &AppState,
    id: &str,
    payload: PromptRequest,
) -> Result<(), Error> {
    let (state, id) = (state.clone(), id.to_string());
    outlive_client(async move {
        match prepare_prompt(&state, &id, payload).await? {
            PreparedPrompt::Steered => Ok(()),
            PreparedPrompt::Ready { text, images, .. } => state
                .driver
                .prompt(&id, &text, images)
                .await
                .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error)),
        }
    })
    .await
}
pub(crate) async fn prompt_async(
    state: &AppState,
    id: &str,
    payload: PromptRequest,
) -> Result<(), Error> {
    let PreparedPrompt::Ready {
        text,
        images,
        log,
        working_seq,
    } = prepare_prompt(state, id, payload).await?
    else {
        return Ok(());
    };
    let state = state.clone();
    let session_id = id.to_string();
    tokio::spawn(async move {
        if let Err(error) = state.driver.prompt(&session_id, &text, images).await {
            publish_driver_failure(&state, &log, &session_id, working_seq, error).await;
        }
    });
    Ok(())
}

/// Queues a steer: the entry, its feed event, then the idle delivery a waiting Session needs.
pub(crate) async fn steer(state: &AppState, id: &str, payload: SteerRequest) -> Result<(), Error> {
    let (state, id) = (state.clone(), id.to_string());
    outlive_client(async move { queue_steer(&state, &id, payload).await }).await
}

async fn queue_steer(state: &AppState, id: &str, payload: SteerRequest) -> Result<(), Error> {
    let Some(meta) = state.sessions.get(id).await else {
        return Err((StatusCode::NOT_FOUND, "Session not found".into()));
    };
    crate::session_setup::validate_images(state, &meta, &payload.images).await?;
    let saved = save_attachments(state, &meta, id, &payload.images, &payload.files).await?;
    let text = crate::attachments::with_saved_files(&payload.text, &saved);

    let log = state
        .get_event_log(id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let queue = state.steers.queue(id);
    let images = payload
        .images
        .into_iter()
        .map(|image| SteerImage {
            mime_type: image.mime_type,
            data_base64: image.data_base64,
        })
        .collect();
    let entry = queue
        .enqueue_with_voice(
            SteerKind::Steer,
            text,
            images,
            payload.voice,
            payload.origin,
        )
        .await;
    let event = SessionEvent::steer_queued(id, &entry);
    let appended = log
        .append(event)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    state.event_bus.publish(appended);

    let _ = state.driver.connect(id).await;
    let waker = crate::driver::DriverWaker {
        driver: state.driver.as_ref(),
        session_id: id,
    };
    let _ = wick_core::steer::deliver_idle(&queue, &waker, &state.event_bus, id).await;

    Ok(())
}

/// Posts the `Status cancelled` event and cancels the driver. The caller marks the subagent run
/// terminal and notifies the parent.
pub(crate) async fn cancel(state: &AppState, id: &str) -> Result<(), Error> {
    if state.sessions.get(id).await.is_none() {
        return Err((StatusCode::NOT_FOUND, "Session not found".into()));
    }

    let log = state
        .get_event_log(id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let event = SessionEvent::new(
        id,
        0,
        EventKind::Status,
        serde_json::json!({"state": "cancelled"}),
    );
    let appended = log
        .append(event)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    state.event_bus.publish(appended);
    state
        .driver
        .cancel(id)
        .await
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;
    Ok(())
}
