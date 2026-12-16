//! Compressed block inspection, manual restore, and manual fold endpoints.

use std::path::Path as FsPath;
use std::sync::atomic::{AtomicU64, Ordering};

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;
use utoipa::ToSchema;
use wick_core::events::{EventKind, SessionEvent};

use crate::state::AppState;

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SessionBlocksDto {
    pub blocks: Vec<CompressedBlockDto>,
    pub total_saved_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CompressedBlockDto {
    pub block_id: String,
    pub topic: Option<String>,
    pub summary: String,
    pub turn_count: usize,
    pub start: usize,
    pub restored: bool,
    pub orig_tokens: u64,
    pub summary_tokens: u64,
    pub saved_tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RestoreBlockResponseDto {
    pub ok: bool,
    pub block_id: String,
    pub already_restored: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FoldResponseDto {
    pub ok: bool,
    pub status: String,
    pub message: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredBlock {
    block_id: String,
    #[serde(default)]
    topic: Option<String>,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    originals: Vec<Value>,
    #[serde(default)]
    start: usize,
    #[serde(default)]
    restored: bool,
}

fn is_valid_block_id(block_id: &str) -> bool {
    !block_id.is_empty()
        && block_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

fn text_tokens(text: &str) -> u64 {
    let total = text.chars().count();
    let cjk = text.chars().filter(|c| is_cjk(*c)).count();
    let rest = total - cjk;
    u64::try_from(cjk + rest.div_ceil(4)).unwrap_or(u64::MAX)
}

fn json_tokens(value: &Value) -> u64 {
    text_tokens(&value.to_string())
}

fn is_cjk(c: char) -> bool {
    matches!(
        c,
        '\u{4e00}'..='\u{9fff}' | '\u{3040}'..='\u{30ff}' | '\u{ac00}'..='\u{d7af}'
    )
}

fn turn_tokens(turn: &Value) -> u64 {
    turn.get("parts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(part_tokens)
        .sum()
}

fn turns_tokens(turns: &[Value]) -> u64 {
    turns.iter().map(turn_tokens).sum()
}

fn part_tokens(part: &Value) -> u64 {
    if let Some(text) = part.get("text").and_then(Value::as_str) {
        return text_tokens(text);
    }
    if let Some(call) = part.get("functionCall") {
        let name = call
            .get("name")
            .and_then(Value::as_str)
            .map_or(0, text_tokens);
        let args = call.get("args").map_or(0, json_text_tokens);
        return name + args;
    }
    if let Some(result) = part.get("functionResponse") {
        let mut strings = Vec::new();
        collect_strings(result.get("response").unwrap_or(&Value::Null), &mut strings);
        return strings.iter().map(|text| text_tokens(text)).sum();
    }
    0
}

fn json_text_tokens(value: &Value) -> u64 {
    match value {
        Value::String(text) => text_tokens(text),
        other => json_tokens(other),
    }
}

fn collect_strings<'a>(value: &'a Value, out: &mut Vec<&'a str>) {
    match value {
        Value::String(text) => out.push(text),
        Value::Array(items) => items.iter().for_each(|item| collect_strings(item, out)),
        Value::Object(map) => map.values().for_each(|item| collect_strings(item, out)),
        _ => {}
    }
}

async fn load_blocks(spill_dir: &FsPath) -> std::io::Result<Vec<(StoredBlock, Value)>> {
    let dir = spill_dir.join("blocks");
    let mut entries = match tokio::fs::read_dir(&dir).await {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut blocks = Vec::new();
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
            continue;
        };
        if !is_valid_block_id(stem) {
            continue;
        }
        let Ok(bytes) = tokio::fs::read(&path).await else {
            continue;
        };
        let Ok(value) = serde_json::from_slice::<Value>(&bytes) else {
            continue;
        };
        let Ok(block) = serde_json::from_value::<StoredBlock>(value.clone()) else {
            continue;
        };
        if block.block_id != stem {
            continue;
        }
        blocks.push((block, value));
    }
    Ok(blocks)
}

fn block_dto(block: &StoredBlock) -> CompressedBlockDto {
    let orig_tokens = turns_tokens(&block.originals);
    let summary_tokens = text_tokens(&block.summary);
    let saved_tokens = orig_tokens.saturating_sub(summary_tokens);
    CompressedBlockDto {
        block_id: block.block_id.clone(),
        topic: block.topic.clone(),
        summary: block.summary.clone(),
        turn_count: block.originals.len(),
        start: block.start,
        restored: block.restored,
        orig_tokens,
        summary_tokens,
        saved_tokens,
    }
}

async fn active_totals(spill_dir: &FsPath) -> (u64, u64) {
    let blocks = load_blocks(spill_dir).await.unwrap_or_default();
    let live = blocks
        .iter()
        .map(|(block, _)| block)
        .filter(|block| !block.restored && !block.originals.is_empty());
    let active = live.clone().count() as u64;
    let spilled = live.map(|block| block.originals.len() as u64).sum::<u64>();
    (active, spilled)
}

#[utoipa::path(
    get,
    path = "/api/sessions/{id}/blocks",
    params(("id" = String, Path, description = "Session id")),
    responses(
        (status = 200, description = "compressed blocks stored for the session", body = SessionBlocksDto),
        (status = 404, description = "session not found")
    )
)]
pub async fn list_blocks(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
) -> Result<Json<SessionBlocksDto>, (StatusCode, String)> {
    if state.sessions.get(&session_id).await.is_none() {
        return Err((
            StatusCode::NOT_FOUND,
            format!("Session {session_id} not found"),
        ));
    }
    let spill_dir = state.data_root.session_spill_dir(&session_id);
    let mut blocks = load_blocks(&spill_dir)
        .await
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    blocks.sort_by(|(left, _), (right, _)| {
        left.start
            .cmp(&right.start)
            .then_with(|| left.block_id.cmp(&right.block_id))
    });
    let blocks: Vec<CompressedBlockDto> =
        blocks.iter().map(|(block, _)| block_dto(block)).collect();
    let total_saved_tokens = blocks
        .iter()
        .map(|block| block.saved_tokens)
        .fold(0u64, u64::saturating_add);
    Ok(Json(SessionBlocksDto {
        blocks,
        total_saved_tokens,
    }))
}

#[utoipa::path(
    post,
    path = "/api/sessions/{id}/blocks/{block_id}/restore",
    params(
        ("id" = String, Path, description = "Session id"),
        ("block_id" = String, Path, description = "Compressed block id")
    ),
    responses(
        (status = 200, description = "block restored", body = RestoreBlockResponseDto),
        (status = 404, description = "session or block not found")
    )
)]
pub async fn restore_block(
    State(state): State<AppState>,
    Path((session_id, block_id)): Path<(String, String)>,
) -> Result<Json<RestoreBlockResponseDto>, (StatusCode, String)> {
    if state.sessions.get(&session_id).await.is_none() {
        return Err((
            StatusCode::NOT_FOUND,
            format!("Session {session_id} not found"),
        ));
    }
    if !is_valid_block_id(&block_id) {
        return Err((StatusCode::NOT_FOUND, format!("Block {block_id} not found")));
    }
    let spill_dir = state.data_root.session_spill_dir(&session_id);
    let blocks_dir = spill_dir.join("blocks");
    let path = blocks_dir.join(format!("{block_id}.json"));
    let bytes = match tokio::fs::read(&path).await {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err((StatusCode::NOT_FOUND, format!("Block {block_id} not found")));
        }
        Err(error) => return Err((StatusCode::INTERNAL_SERVER_ERROR, error.to_string())),
    };
    let mut value: Value = serde_json::from_slice(&bytes)
        .map_err(|_| (StatusCode::NOT_FOUND, format!("Block {block_id} not found")))?;
    let block: StoredBlock = serde_json::from_value(value.clone())
        .map_err(|_| (StatusCode::NOT_FOUND, format!("Block {block_id} not found")))?;
    if block.block_id != block_id {
        return Err((StatusCode::NOT_FOUND, format!("Block {block_id} not found")));
    }
    if block.restored {
        return Ok(Json(RestoreBlockResponseDto {
            ok: true,
            block_id,
            already_restored: true,
        }));
    }

    let Some(object) = value.as_object_mut() else {
        return Err((StatusCode::NOT_FOUND, format!("Block {block_id} not found")));
    };
    object.insert("restored".to_string(), Value::Bool(true));
    let serialized = serde_json::to_vec_pretty(&value)
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    let counter = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = blocks_dir.join(format!(".{block_id}.{}.{counter}.tmp", std::process::id()));
    if let Err(error) = tokio::fs::write(&tmp, &serialized).await {
        return Err((StatusCode::INTERNAL_SERVER_ERROR, error.to_string()));
    }
    if let Err(error) = tokio::fs::rename(&tmp, &path).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err((StatusCode::INTERNAL_SERVER_ERROR, error.to_string()));
    }

    let result_text = format!(
        "Restored {} turns from block {}",
        block.originals.len(),
        block_id
    );
    let call_id = format!("restore-{block_id}");
    let marker = format!("wick-splice:{call_id}");
    let splice = json!({
        "id": &call_id,
        "tool_result_id": &call_id,
        "marker": &marker,
        "turns": [
            {
                "role": "model",
                "parts": [{"functionCall": {"id": &call_id, "name": "decompress", "args": {"blockId": &block_id}}}]
            },
            {
                "role": "user",
                "parts": [{"functionResponse": {"id": &call_id, "name": "decompress", "response": {"result": &result_text, "splice": &marker}}}]
            }
        ],
        "append_parts": []
    });
    let splices_file = state.data_root.session_splices_file(&session_id);
    if let Some(parent) = splices_file.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    }
    let mut line = serde_json::to_string(&splice)
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    line.push('\n');
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&splices_file)
        .await
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    file.write_all(line.as_bytes())
        .await
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    file.flush()
        .await
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;

    let (active_blocks, spilled_turns) = active_totals(&spill_dir).await;
    let log = state
        .get_event_log(&session_id)
        .await
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    let event = SessionEvent::new(
        &session_id,
        0,
        EventKind::Compression,
        json!({
            "action": "decompress",
            "args": {"blockId": &block_id},
            "result": &result_text,
            "activeBlocks": active_blocks,
            "spilledTurns": spilled_turns,
        }),
    );
    let appended = log
        .append(event)
        .await
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    state.event_bus.publish(appended);
    let _ = state.driver.reload_history(&session_id).await;

    Ok(Json(RestoreBlockResponseDto {
        ok: true,
        block_id,
        already_restored: false,
    }))
}

#[utoipa::path(
    post,
    path = "/api/sessions/{id}/fold",
    params(("id" = String, Path, description = "Session id")),
    responses(
        (status = 200, description = "fold queued", body = FoldResponseDto),
        (status = 404, description = "session not found"),
        (status = 409, description = "compression disabled or too few turns")
    )
)]
pub async fn fold_session(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
) -> Result<Json<FoldResponseDto>, (StatusCode, String)> {
    if state.sessions.get(&session_id).await.is_none() {
        return Err((
            StatusCode::NOT_FOUND,
            format!("Session {session_id} not found"),
        ));
    }
    let settings = state.settings.read().await.clone();
    if !settings.proxy_compression {
        return Err((
            StatusCode::CONFLICT,
            "Proxy compression is disabled; enable it in Settings before folding.".to_string(),
        ));
    }
    let preserve = settings.preserve_recent_messages as usize;
    let minimum = preserve.saturating_add(2);
    let log = state
        .get_event_log(&session_id)
        .await
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    let events = log
        .replay(None)
        .await
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    let turns = events
        .iter()
        .filter(|event| matches!(event.kind, EventKind::Prompt | EventKind::SteerDelivered))
        .count();
    if turns < minimum {
        return Err((
            StatusCode::CONFLICT,
            format!(
                "Cannot fold yet: {turns} turns in this session, need at least {minimum} (preserve_recent_messages {preserve} + 2)."
            ),
        ));
    }
    let protected = if settings.protected_tools.is_empty() {
        "none".to_string()
    } else {
        settings.protected_tools.join(", ")
    };
    let text = format!(
        "Run a compression fold now. Call the compress tool to fold older turns, keeping the latest {preserve} turns in context and never folding results from these protected tools: {protected}. Write a concise summary of each folded range."
    );
    crate::turn::steer(
        &state,
        &session_id,
        crate::turn::SteerRequest {
            text,
            images: Vec::new(),
            files: Vec::new(),
        },
    )
    .await?;
    Ok(Json(FoldResponseDto {
        ok: true,
        status: "queued".to_string(),
        message: format!(
            "Fold request queued; the model will compress older turns while preserving the latest {preserve}."
        ),
    }))
}
