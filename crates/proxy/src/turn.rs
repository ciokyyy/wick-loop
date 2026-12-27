use std::borrow::Cow;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use api::state::Settings;
use axum::body::{Body, Bytes};
use axum::http::{header, HeaderMap, Response, StatusCode};
use futures::{Stream, StreamExt};
use serde_json::{json, Value};
use tokio::time::timeout;
use wick_core::events::{EventBus, EventKind, SessionEvent};
use wick_core::steer::{delivered_event, SteerEntry, SteerQueue};

use crate::compressor::{
    acp_status_text, compress_policy, refuse_cache_costly_folds, CompressCall, DecompressCall,
};
use crate::history::{History, Prepare, PrepareOutcome};
use crate::marker;
use crate::meter;
use crate::server::{
    axum_status, header_value, is_hop_by_hop, response_with, upstream_url, ProxyConfig, ProxyState,
    SessionRuntime,
};
use crate::submit;
use crate::turnkeys;
use crate::wire::{
    anthropic_model_turn, extract_core_contents, extract_proxy_call_from_payload, request_body,
    request_body_mut, write_core_contents, AnthropicBlocks, WireKind,
};
use crate::ProxyError;
use prompts::ACP_STATUS_REPORT;

/// Extra tries after a connect failure or a gateway status, each waiting one more step.
pub(crate) const SEND_RETRIES: u32 = 2;
pub(crate) const MAX_TOOL_ROUNDS: usize = 8;

type ByteStream = std::pin::Pin<Box<dyn Stream<Item = Result<Bytes, reqwest::Error>> + Send>>;

#[allow(clippy::too_many_arguments)]
pub(crate) async fn handle_generation(
    state: &ProxyState,
    session_id: &str,
    wire: WireKind,
    base: &str,
    path: &str,
    query: Option<&str>,
    headers: &HeaderMap,
    body: Bytes,
) -> Result<Response<Body>, ProxyError> {
    let runtime = state.runtime(session_id).await?;
    let mut request: Value = serde_json::from_slice(&body)?;
    // A subagent that already delivered its report waits for the parent's steer: an accepted
    // submit ends the turn instead of starting a model round the harness never asked for.
    if runtime.subagent_role.is_some() && submit::accepted(wire, &request) {
        dump_request(session_id, "in", &request);
        let (content_type, answer) = submit::answer(wire, &request, path, query);
        return Ok(response_with(
            StatusCode::OK,
            Some(content_type),
            Bytes::from(answer),
        ));
    }
    let queue = state.inner.steers.queue(session_id);
    queue.begin_request().await;
    dump_request(session_id, "in", &request);
    let injected = inject_steer(&runtime, wire, &mut request, &queue).await;
    let (model, window) = session_model_and_window(state, session_id).await;
    let settings = state.inner.settings.read().await.clone();
    let global_rules = with_base_url_line(
        &settings.base_url,
        read_rules(runtime.config_root.as_deref()),
    );
    let rules = read_rules(runtime.project_root.as_deref());
    let step = Prepare {
        wire,
        settings: &settings,
        window,
        pins: &runtime.pins,
        model: &model,
        catalog: &runtime.catalog,
        rules: &rules,
        global_rules: &global_rules,
        role: runtime.subagent_role.as_deref(),
        goldfish: runtime.goldfish.as_ref(),
        last_input_tokens: runtime.last_input_tokens.load(Ordering::Relaxed),
    };
    let outcome = runtime.history()?.prepare(step, &mut request)?;
    if let Some(emergency) = outcome.emergency {
        runtime
            .emergency_truncated
            .store(emergency, Ordering::Relaxed);
    }
    let observed_gate = outcome.gate.clone();
    publish_prepare_events(&state.inner.events, session_id, outcome);
    dump_request(session_id, "out", &request);
    let url = upstream_url(base, path, query);
    let sent = outgoing_body(&runtime, wire, &request);
    dump_request(session_id, "wire", &sent);
    let call_started = std::time::Instant::now();
    let response = match send_stream(
        &state.inner.client,
        &url,
        headers,
        &sent,
        &state.inner.config,
    )
    .await
    {
        Ok(response) => response,
        Err(error) => {
            settle_steer(&queue, &injected, None, &state.inner.events, session_id).await;
            return Err(error);
        }
    };
    let status = axum_status(response.status());
    settle_steer(
        &queue,
        &injected,
        Some(status.as_u16()),
        &state.inner.events,
        session_id,
    )
    .await;
    if let Some(gate) = observed_gate.filter(|_| status.is_success()) {
        runtime.history()?.commit_gate(gate)?;
    }
    let content_type = header_value(response.headers(), header::CONTENT_TYPE.as_str());
    if !status.is_success() {
        let bytes = response.bytes().await?;
        return Ok(response_with(status, content_type.as_deref(), bytes));
    }
    if content_type
        .as_deref()
        .is_some_and(|value| value.contains("text/event-stream"))
    {
        let sse = SseState::new(
            state.clone(),
            runtime,
            session_id.to_string(),
            wire,
            url,
            headers.clone(),
            request,
            response,
            settings,
            window,
            call_started,
        );
        return Ok(streaming_response(sse));
    }
    let first_bytes = read_body_with_replay(
        &state.inner.client,
        &state.inner.config,
        &url,
        headers,
        &request,
        response,
    )
    .await?;
    buffered_generation(
        state,
        runtime,
        session_id,
        wire,
        url,
        headers,
        request,
        (status, content_type, first_bytes),
        settings,
        window,
        call_started,
    )
    .await
}

fn publish_prepare_events(events: &EventBus, session_id: &str, outcome: PrepareOutcome) {
    if let Some(report) = outcome.nudge {
        events.publish(SessionEvent::new(
            session_id,
            0,
            EventKind::Compression,
            json!({
                "action": "nudge",
                "text": format!("nudge: {}", report.kind),
                "kind": report.kind,
                "tokens": report.tokens,
                "sinceLast": report.since_last,
            }),
        ));
    }
    if let Some(text) = outcome.preflight {
        events.publish(SessionEvent::new(
            session_id,
            0,
            EventKind::Compression,
            json!({ "action": "preflight", "text": text }),
        ));
    }
    if let Some(text) = outcome.unmatched {
        events.publish(SessionEvent::new(
            session_id,
            0,
            EventKind::Compression,
            json!({ "action": "fold-miss", "text": text }),
        ));
    }
}

#[allow(clippy::too_many_arguments)]
async fn buffered_generation(
    state: &ProxyState,
    runtime: Arc<SessionRuntime>,
    session_id: &str,
    wire: WireKind,
    url: String,
    headers: &HeaderMap,
    mut request: Value,
    first: (StatusCode, Option<String>, Bytes),
    settings: Settings,
    window: usize,
    mut round_started: std::time::Instant,
) -> Result<Response<Body>, ProxyError> {
    let aliases = crate::wire::tool_aliases(&request);
    let mut final_response = None;
    let mut current = Some(first);
    let mut compress_guard = CompressGuard::default();
    for _ in 0..MAX_TOOL_ROUNDS {
        let (status, content_type, bytes) = match current.take() {
            Some(response) => response,
            None => {
                round_started = std::time::Instant::now();
                let sent = outgoing_body(&runtime, wire, &request);
                send_generation(
                    &state.inner.client,
                    &url,
                    headers,
                    &sent,
                    &state.inner.config,
                )
                .await?
            }
        };
        if !status.is_success() {
            return Ok(response_with(status, content_type.as_deref(), bytes));
        }
        let Some(call) = extract_proxy_call(&bytes) else {
            final_response = Some((status, content_type, bytes));
            break;
        };
        let assistant = response_content(wire, &bytes);
        run_proxy_tool(
            state,
            session_id,
            &runtime,
            wire,
            &mut request,
            call,
            &assistant,
            &settings,
            window,
            &mut compress_guard,
        )?;
    }

    let Some((status, content_type, mut bytes)) = final_response else {
        return Err(ProxyError::ToolRoundLimit);
    };
    if !aliases.is_empty() || tracing::enabled!(tracing::Level::DEBUG) {
        if let Ok(mut payload) = serde_json::from_slice::<Value>(&bytes) {
            let declared: HashSet<String> = crate::wire::declared_tool_names(&request)
                .into_iter()
                .map(str::to_string)
                .collect();
            if rewrite_and_note_tool_names(wire, &mut payload, &declared, &aliases, true) {
                bytes = Bytes::from(serde_json::to_vec(&payload).map_err(ProxyError::Json)?);
            }
        }
    }
    let sent = outgoing_body(&runtime, wire, &request);
    let duration_ms = round_started.elapsed().as_millis() as u64;
    publish_usage(
        state,
        session_id,
        &runtime,
        &bytes,
        wire,
        &sent,
        Some(duration_ms),
    )
    .await;
    Ok(response_with(status, content_type.as_deref(), bytes))
}

/// The content blocks of a buffered Anthropic response; the other wires keep none.
fn response_content(wire: WireKind, bytes: &Bytes) -> Vec<Value> {
    if wire != WireKind::Anthropic {
        return Vec::new();
    }
    serde_json::from_slice::<Value>(bytes)
        .ok()
        .and_then(|payload| payload.get("content").and_then(Value::as_array).cloned())
        .unwrap_or_default()
}

/// One scripted step of a golden corpus case. Test-only: production reaches these paths through
/// the request handler, and the corpus in `tests/golden_prepare.rs` pins what each one sends.
#[doc(hidden)]
#[derive(Debug, Clone)]
pub enum PrepareStep {
    /// One harness request: the body it sent, prepared exactly as `History::prepare` does, with the
    /// nudge gate committed as a successful upstream would.
    Request(Value),
    /// The harness conversation started over, as a harness switch does.
    Reset,
    /// A model `compress` round: the fold runs and its pair is stored, as `buffered_generation`
    /// does after `run_proxy_tool`.
    Fold {
        start: usize,
        end: usize,
        summary: String,
    },
}

/// A corpus case's pinned outputs: the prepared request and the two files it left behind.
#[doc(hidden)]
#[derive(Debug, Clone)]
pub struct PreparedCorpus {
    pub request: Value,
    pub splices: Vec<u8>,
    pub nudge: Vec<u8>,
}

/// Drives one golden corpus case through production's own preparation.
#[doc(hidden)]
pub async fn prepare_for_test(
    state: &ProxyState,
    session_id: &str,
    wire: WireKind,
    window: usize,
    settings: &Settings,
    steps: &[PrepareStep],
) -> Result<PreparedCorpus, ProxyError> {
    let runtime = state.runtime(session_id).await?;
    let mut request = Value::Null;
    let mut compress_guard = CompressGuard::default();
    for step in steps {
        match step {
            PrepareStep::Request(body) => {
                let mut body = body.clone();
                let step = Prepare {
                    wire,
                    settings,
                    window,
                    pins: &runtime.pins,
                    model: "",
                    catalog: &runtime.catalog,
                    rules: "",
                    global_rules: "",
                    role: runtime.subagent_role.as_deref(),
                    goldfish: runtime.goldfish.as_ref(),
                    last_input_tokens: runtime.last_input_tokens.load(Ordering::Relaxed),
                };
                let outcome = runtime.history()?.prepare(step, &mut body)?;
                if let Some(emergency) = outcome.emergency {
                    runtime
                        .emergency_truncated
                        .store(emergency, Ordering::Relaxed);
                }
                if let Some(gate) = outcome.gate {
                    runtime.history()?.commit_gate(gate)?;
                }
                request = body;
            }
            PrepareStep::Reset => state.reset_history(session_id).await?,
            PrepareStep::Fold {
                start,
                end,
                summary,
            } => {
                let call = ProxyCall {
                    name: "compress".to_string(),
                    id: "call_fold".to_string(),
                    part: Value::Null,
                    args: json!({"start": start, "end": end, "summary": summary, "topic": "corpus"}),
                };
                run_proxy_tool(
                    state,
                    session_id,
                    &runtime,
                    wire,
                    &mut request,
                    call,
                    &[],
                    settings,
                    window,
                    &mut compress_guard,
                )?;
            }
        }
    }
    let splices = state.inner.data_root.session_splices_file(session_id);
    Ok(PreparedCorpus {
        request,
        splices: corpus_file(&splices),
        nudge: corpus_file(&splices.with_file_name("nudge.json")),
    })
}

fn corpus_file(path: &std::path::Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_default()
}

/// The body as it goes upstream. While an emergency holds, older results are cut short on this
/// copy only: the stored request keeps every result, so a compress or decompress run in it works
/// on the full text.
fn outgoing_body<'a>(
    runtime: &SessionRuntime,
    wire: WireKind,
    request: &'a Value,
) -> Cow<'a, Value> {
    crate::history::outgoing_body(
        runtime.emergency_truncated.load(Ordering::Relaxed),
        wire,
        request,
    )
}

async fn session_model_and_window(state: &ProxyState, session_id: &str) -> (String, usize) {
    match state.inner.sessions.get(session_id).await {
        Some(meta) => {
            let window = state.inner.models.window(&meta.model).await.unwrap_or(0);
            (meta.model, window)
        }
        None => (String::new(), 0),
    }
}

fn with_base_url_line(base_url: &str, rules: String) -> String {
    let base_url = base_url.trim().trim_end_matches('/');
    if base_url.is_empty() {
        return rules;
    }
    let line = format!(
        "Wick is served at {base_url}. Use it for every callback, redirect or link the user must open."
    );
    if rules.is_empty() {
        line
    } else {
        format!("{line}\n\n{rules}")
    }
}

fn read_rules(root: Option<&std::path::Path>) -> String {
    match root {
        Some(root) => api::rules::read(root).unwrap_or_else(|error| {
            tracing::warn!(%error, "cannot read Rules; sending none");
            String::new()
        }),
        None => String::new(),
    }
}

async fn inject_steer(
    runtime: &SessionRuntime,
    wire: WireKind,
    request: &mut Value,
    queue: &SteerQueue,
) -> Vec<SteerEntry> {
    let entries = queue.drain_pending().await;
    if entries.is_empty() {
        return entries;
    }
    let ids: Vec<String> = entries.iter().map(|entry| entry.id.clone()).collect();
    let Some(turn_id) = extract_core_contents(wire, request_body_mut(request))
        .and_then(|contents| last_tool_result_id(&contents))
    else {
        queue.requeue(&ids).await;
        return Vec::new();
    };
    // Images ride as inlineData parts in core format; the text part is left out when empty.
    let mut parts: Vec<Value> = entries
        .iter()
        .flat_map(|entry| entry.images.iter())
        .map(|image| json!({ "inlineData": { "mimeType": image.mime_type, "data": image.data_base64 } }))
        .collect();
    let joined = entries
        .iter()
        .map(|entry| entry.text.as_str())
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    let text = if entries.iter().any(|entry| entry.voice) {
        wick_core::steer::with_voice_note(&joined, true)
    } else {
        joined
    };
    if !text.is_empty() {
        parts.insert(0, json!({ "text": text }));
    }
    if let Ok(mut history) = runtime.history() {
        history.record_steer(
            &turn_id,
            ids.join("-"),
            json!({ "role": "user", "parts": parts }),
        );
    }
    entries
}

fn last_tool_result_id(contents: &[Value]) -> Option<String> {
    contents.iter().rev().find_map(|turn| {
        turn.get("parts")
            .and_then(Value::as_array)?
            .iter()
            .find_map(|part| {
                part.get("functionResponse")
                    .and_then(|response| response.get("id"))
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
    })
}

/// A 2xx head means the model saw the entries; a failure before the head puts
/// them back for the next request or the idle wake.
async fn settle_steer(
    queue: &SteerQueue,
    entries: &[SteerEntry],
    status: Option<u16>,
    events: &EventBus,
    session_id: &str,
) {
    if !entries.is_empty() {
        let ids: Vec<String> = entries.iter().map(|entry| entry.id.clone()).collect();
        match status {
            Some(status) if (200..300).contains(&status) => {
                queue.mark_delivered(&ids, "injected").await;
                for entry in entries {
                    events.publish(delivered_event(session_id, entry, "injected"));
                }
            }
            _ => queue.requeue(&ids).await,
        }
    }
    queue.end_request().await;
}

#[derive(Debug, Clone)]
pub struct ProxyCall {
    pub name: String,
    pub id: String,
    pub part: Value,
    pub args: Value,
}

fn extract_proxy_call(bytes: &Bytes) -> Option<ProxyCall> {
    let text = String::from_utf8_lossy(bytes);
    for payload in meter::payloads(&text) {
        if let Some(call) = proxy_call_in(&payload) {
            return Some(call);
        }
    }
    None
}

fn proxy_call_in(payload: &Value) -> Option<ProxyCall> {
    if let Some(call) = extract_proxy_call_from_payload(payload) {
        return Some(call);
    }
    let candidates = payload
        .get("response")
        .and_then(|response| response.get("candidates"))
        .or_else(|| payload.get("candidates"))
        .and_then(Value::as_array)?;
    for candidate in candidates {
        let Some(parts) = candidate
            .get("content")
            .and_then(|content| content.get("parts"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        for part in parts {
            if let Some(call) = proxy_call_from_part(part) {
                return Some(call);
            }
        }
    }
    None
}

fn proxy_call_from_part(part: &Value) -> Option<ProxyCall> {
    let call = part.get("functionCall")?;
    let name = call.get("name").and_then(Value::as_str).unwrap_or_default();
    if !wick_core::toolset::is_proxy(name) {
        return None;
    }
    Some(ProxyCall {
        name: name.to_string(),
        id: call
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("call_1")
            .to_string(),
        part: part.clone(),
        args: call_arguments(call),
    })
}

fn call_arguments(call: &Value) -> Value {
    if let Some(args) = call.get("args") {
        return args.clone();
    }
    if let Some(arguments) = call.get("arguments") {
        if let Some(text) = arguments.as_str() {
            return serde_json::from_str(text).unwrap_or_else(|_| json!({}));
        }
        return arguments.clone();
    }
    json!({})
}

#[derive(Debug)]
pub(crate) struct RoundSplice {
    after: Option<String>,
}

impl RoundSplice {
    pub(crate) fn capture(wire: WireKind, request: &Value) -> Self {
        let contents = extract_core_contents(wire, request_body(request));
        Self {
            after: contents.as_deref().and_then(History::anchor),
        }
    }

    pub(crate) fn commit(
        self,
        runtime: &SessionRuntime,
        wire: WireKind,
        request: &mut Value,
        turns: Vec<Value>,
    ) -> Result<(), ProxyError> {
        let anchor = turns
            .iter()
            .filter_map(|turn| turn.get("parts")?.as_array())
            .flatten()
            .find_map(|part| part.get("functionResponse")?.get("id")?.as_str())
            .unwrap_or_default()
            .to_string();
        let req_body = request_body_mut(request);
        let contents = extract_core_contents(wire, req_body);
        runtime
            .history()?
            .record_pair(&anchor, turns.clone(), self.after)?;
        if let Some(mut contents) = contents {
            contents.extend(turns);
            write_core_contents(wire, req_body, &contents);
        }
        Ok(())
    }
}

/// Run the tool, persist its splice, and append its model+user pair to the request.
#[allow(clippy::too_many_arguments)]
fn run_proxy_tool(
    state: &ProxyState,
    session_id: &str,
    runtime: &SessionRuntime,
    wire: WireKind,
    request: &mut Value,
    call: ProxyCall,
    assistant: &[Value],
    settings: &Settings,
    window: usize,
    compress_guard: &mut CompressGuard,
) -> Result<(), ProxyError> {
    let splice = RoundSplice::capture(wire, request);
    let req_body = request_body_mut(request);
    let mut contents = extract_core_contents(wire, req_body).ok_or(ProxyError::NoContents)?;
    let text = execute_by_name(
        state,
        session_id,
        runtime,
        &mut contents,
        &call,
        settings,
        window,
        compress_guard,
    );
    write_core_contents(wire, req_body, &contents);
    let turns = proxy_turns(
        wire,
        assistant,
        &[(&call, text.as_str())],
        &turnkeys::splice_marker(&call.id),
    );
    splice.commit(runtime, wire, request, turns)
}

#[derive(Default)]
pub(crate) struct CompressGuard {
    failures: usize,
    last_error: Option<String>,
}

impl CompressGuard {
    pub(crate) fn observe(
        &mut self,
        name: &str,
        result: Result<String, String>,
    ) -> Result<String, String> {
        if name != "compress" {
            return result;
        }
        match result {
            Ok(text) => {
                self.failures = 0;
                self.last_error = None;
                Ok(text)
            }
            Err(error) => {
                self.failures += 1;
                let repeated = self.last_error.as_deref() == Some(error.as_str());
                self.last_error = Some(error.clone());
                if repeated {
                    Err(format!(
                        "compress failed again ({}x) with the same error: {error}. Stop retrying these arguments and continue your task.",
                        self.failures
                    ))
                } else if self.failures >= 2 {
                    Err(format!(
                        "{error} (compress failed {}x this turn; stop calling compress and continue your task if ranges cannot fold)",
                        self.failures
                    ))
                } else {
                    Err(error)
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn execute_by_name(
    state: &ProxyState,
    session_id: &str,
    runtime: &SessionRuntime,
    contents: &mut Vec<Value>,
    call: &ProxyCall,
    settings: &Settings,
    window: usize,
    compress_guard: &mut CompressGuard,
) -> String {
    let result = compress_guard.observe(
        &call.name,
        execute_tool(runtime, contents, call, settings, window),
    );
    match result {
        Ok(text) => {
            if matches!(call.name.as_str(), "compress" | "decompress") {
                publish_compression_event(
                    &state.inner.events,
                    session_id,
                    runtime,
                    call,
                    &call.name,
                    &text,
                );
            }
            marker::tool_result(&call.name, &text)
        }
        Err(error) => {
            if call.name == "compress" {
                publish_compression_event(
                    &state.inner.events,
                    session_id,
                    runtime,
                    call,
                    "compress-refused",
                    &error,
                );
            }
            marker::tool_failure(&call.name, error)
        }
    }
}

fn publish_compression_event(
    events: &EventBus,
    session_id: &str,
    runtime: &SessionRuntime,
    call: &ProxyCall,
    action: &str,
    result_text: &str,
) {
    let status = runtime.history().ok().map(|history| history.status());
    events.publish(SessionEvent::new(
        session_id,
        0,
        EventKind::Compression,
        json!({
            "action": action,
            "args": call.args,
            "result": result_text,
            "activeBlocks": status.as_ref().map(|s| s.active_blocks).unwrap_or(0),
            "spilledTurns": status.as_ref().map(|s| s.spilled_turns).unwrap_or(0),
        }),
    ));
}

fn proxy_result_part(call: &ProxyCall, text: &str, marker: &str) -> Value {
    json!({
        "functionResponse": {
            "name": call.name,
            "id": call.id,
            "response": { "result": text, "splice": marker }
        }
    })
}

fn proxy_pair(call: &ProxyCall, text: &str, marker: &str) -> Vec<Value> {
    vec![
        json!({ "role": "model", "parts": [call.part.clone()] }),
        json!({ "role": "user", "parts": [proxy_result_part(call, text, marker)] }),
    ]
}

/// The turns a round of proxy calls adds to the request. Anthropic gets one model turn holding the
/// response's own blocks and one user turn with every result, as the Messages API requires; the
/// other wires get a model/user pair per call.
fn proxy_turns(
    wire: WireKind,
    assistant: &[Value],
    completed: &[(&ProxyCall, &str)],
    marker: &str,
) -> Vec<Value> {
    if wire != WireKind::Anthropic {
        return completed
            .iter()
            .flat_map(|(call, text)| proxy_pair(call, text, marker))
            .collect();
    }
    let calls: Vec<&ProxyCall> = completed.iter().map(|(call, _)| *call).collect();
    let results: Vec<Value> = completed
        .iter()
        .map(|(call, text)| proxy_result_part(call, text, marker))
        .collect();
    vec![
        anthropic_model_turn(assistant, &calls),
        json!({ "role": "user", "parts": results }),
    ]
}

pub(crate) fn rewrite_and_note_tool_names(
    wire: WireKind,
    payload: &mut Value,
    declared: &HashSet<String>,
    aliases: &HashMap<String, String>,
    note_unknown: bool,
) -> bool {
    let rewritten = if aliases.is_empty() {
        false
    } else {
        crate::wire::rewrite_response_tool_names(wire, payload, aliases)
    };
    if note_unknown && tracing::enabled!(tracing::Level::DEBUG) {
        crate::wire::note_unknown_tool_names(wire, payload, declared, aliases);
    }
    rewritten
}

pub(crate) fn execute_tool(
    runtime: &SessionRuntime,
    contents: &mut Vec<Value>,
    call: &ProxyCall,
    settings: &Settings,
    window: usize,
) -> Result<String, String> {
    match call.name.as_str() {
        "compress" => {
            let calls = parse_compress_calls(&call.args)?;
            refuse_cache_costly_folds(contents, &calls)?;
            let folded = runtime.history().map_err(|error| error.to_string())?.fold(
                contents,
                calls,
                &compress_policy(settings),
            )?;
            // The next nudge must judge the folded history, not the usage from before the fold.
            runtime
                .last_input_tokens
                .store(0, std::sync::atomic::Ordering::Relaxed);
            runtime.emergency_truncated.store(false, Ordering::Relaxed);
            Ok(folded)
        }
        "decompress" => {
            let call = parse_decompress_call(&call.args)?;
            runtime
                .history()
                .map_err(|error| error.to_string())?
                .decompress(contents, call)
        }
        "search_context" => {
            let query = string_arg(&call.args, "query")?;
            let limit = call.args.get("limit").and_then(Value::as_u64).unwrap_or(5) as usize;
            let report = runtime
                .history()
                .map_err(|error| error.to_string())?
                .search(&query, limit)?;
            Ok(report.render())
        }
        "acp_status" => {
            let status = runtime
                .history()
                .map_err(|error| error.to_string())?
                .status();
            let template = runtime.pins.text(ACP_STATUS_REPORT).unwrap_or_default();
            acp_status_text(template, contents, window, &status, settings)
                .map_err(|error| error.to_string())
        }
        other => Err(format!("not a proxy tool: {other}")),
    }
}

pub(crate) fn parse_compress_calls(args: &Value) -> Result<Vec<CompressCall>, String> {
    if args.as_object().is_some_and(serde_json::Map::is_empty) {
        return Err(
            "compress arguments were empty (the upstream stream may have been cut); re-issue compress with ranges"
                .into(),
        );
    }
    let calls = match args.get("ranges") {
        None => vec![parse_compress_range(args)?],
        Some(ranges) => {
            let ranges = match ranges {
                Value::Array(ranges) => ranges.clone(),
                Value::String(text) => serde_json::from_str::<Vec<Value>>(text)
                    .map_err(|_| "ranges must be an array".to_string())?,
                _ => return Err("ranges must be an array".into()),
            };
            if ranges.is_empty() {
                return Err("ranges must not be empty".into());
            }
            ranges
                .iter()
                .enumerate()
                .map(|(index, range)| {
                    parse_compress_range(range)
                        .map_err(|error| format!("range {}: {error}", index + 1))
                })
                .collect::<Result<Vec<_>, _>>()?
        }
    };
    let total_turns: usize = calls.iter().map(|c| c.end.saturating_sub(c.start)).sum();
    let total_summary_len: usize = calls.iter().map(|c| c.summary.trim().len()).sum();
    // A tiny summary over a big range loses the work; the model then re-reads.
    if total_turns > 6 && total_summary_len < 300 {
        return Err(format!(
            "summary too short for {total_turns} turns: write at least 300 characters with paths, commands, decisions and open items"
        ));
    }
    Ok(calls)
}

fn parse_compress_range(args: &Value) -> Result<CompressCall, String> {
    let (start, end) = (number_arg(args, "start")?, number_arg(args, "end")?);
    let summary = string_arg(args, "summary")?;
    Ok(CompressCall {
        start,
        end,
        summary,
        topic: args
            .get("topic")
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

fn parse_decompress_call(args: &Value) -> Result<DecompressCall, String> {
    Ok(DecompressCall {
        block_id: string_arg(args, "blockId")?,
        to_file: args
            .get("toFile")
            .and_then(Value::as_str)
            .map(str::to_string),
    })
}

fn string_arg(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("{key} must be a string"))
}

fn number_arg(args: &Value, key: &str) -> Result<usize, String> {
    args.get(key)
        .and_then(Value::as_u64)
        .map(|value| value as usize)
        .ok_or_else(|| format!("{key} must be a non-negative integer"))
}

/// The wait between two sends of a retried request: product behaviour, zero in tests.
#[allow(clippy::disallowed_methods)]
async fn backoff(wait: Duration) {
    if !wait.is_zero() {
        tokio::time::sleep(wait).await;
    }
}

/// Sends one generation request, trying again after a connect failure or a gateway status
/// (502/503/504): nothing has reached the harness yet, so a retry is invisible to it.
async fn send_stream(
    client: &reqwest::Client,
    url: &str,
    headers: &HeaderMap,
    body: &Value,
    config: &ProxyConfig,
) -> Result<reqwest::Response, ProxyError> {
    let attached = crate::media::attach(body);
    let bytes = serde_json::to_vec(attached.as_ref().unwrap_or(body))?;
    let encoding = headers
        .get(header::CONTENT_ENCODING)
        .and_then(|value| value.to_str().ok());
    let bytes = crate::encoding::encode(encoding, bytes)?;
    let mut attempt = 0;
    loop {
        let mut request = client.post(url);
        request = with_headers(request, headers);
        let request = request.header(header::CONTENT_TYPE, "application/json");
        let sent = timeout(config.round_timeout, request.body(bytes.clone()).send())
            .await
            .map_err(|_| ProxyError::Timeout)
            .and_then(|result| result.map_err(ProxyError::Upstream));
        let retryable = match &sent {
            Ok(response) => matches!(response.status().as_u16(), 502..=504),
            Err(ProxyError::Upstream(error)) => error.is_connect() || error.is_request(),
            Err(_) => false,
        };
        if !retryable || attempt >= SEND_RETRIES {
            return sent;
        }
        backoff(config.retry_backoff * 2u32.pow(attempt)).await;
        attempt += 1;
    }
}

async fn send_generation(
    client: &reqwest::Client,
    url: &str,
    headers: &HeaderMap,
    body: &Value,
    config: &ProxyConfig,
) -> Result<(StatusCode, Option<String>, Bytes), ProxyError> {
    let started = std::time::Instant::now();
    let mut attempt = 0;
    loop {
        match send_generation_once(client, url, headers, body, config).await {
            Err(error) if is_interrupted(&error) && attempt < SEND_RETRIES => {
                // The body broke before it ended, so nothing reached the harness yet.
                warn_upstream_drop(url, &error, started.elapsed(), true);
                backoff(config.retry_backoff * 2u32.pow(attempt)).await;
                attempt += 1;
            }
            Err(error) => {
                warn_upstream_drop(url, &error, started.elapsed(), false);
                return Err(error);
            }
            Ok(response) => return Ok(response),
        }
    }
}

async fn send_generation_once(
    client: &reqwest::Client,
    url: &str,
    headers: &HeaderMap,
    body: &Value,
    config: &ProxyConfig,
) -> Result<(StatusCode, Option<String>, Bytes), ProxyError> {
    let response = send_stream(client, url, headers, body, config).await?;
    let status = axum_status(response.status());
    let content_type = header_value(response.headers(), header::CONTENT_TYPE.as_str());
    let bytes = timeout(config.round_timeout, response.bytes())
        .await
        .map_err(|_| ProxyError::Timeout)??;
    Ok((status, content_type, bytes))
}

/// Reads a whole non-streamed body, replaying the request while the connection breaks before the
/// body ends: no byte has reached the harness yet, so the replay is invisible to it.
async fn read_body_with_replay(
    client: &reqwest::Client,
    config: &ProxyConfig,
    url: &str,
    headers: &HeaderMap,
    sent: &Value,
    mut response: reqwest::Response,
) -> Result<Bytes, ProxyError> {
    let started = std::time::Instant::now();
    let mut attempt = 0;
    loop {
        match response.bytes().await {
            Ok(bytes) => return Ok(bytes),
            Err(error) if is_truncated(&error) && attempt < SEND_RETRIES => {
                warn_upstream_drop(url, &ProxyError::Upstream(error), started.elapsed(), true);
                backoff(config.retry_backoff * 2u32.pow(attempt)).await;
                attempt += 1;
                response = send_stream(client, url, headers, sent, config).await?;
            }
            Err(error) => {
                let error = ProxyError::Upstream(error);
                warn_upstream_drop(url, &error, started.elapsed(), false);
                return Err(error);
            }
        }
    }
}

/// Copy the client headers onto a generation request, minus the ones the proxy
/// sets itself: `send_stream` owns `content-type` and a second copy makes
/// upstream answer `Unsupported content type`.
fn with_headers(
    mut request: reqwest::RequestBuilder,
    headers: &HeaderMap,
) -> reqwest::RequestBuilder {
    for (name, value) in headers {
        if is_hop_by_hop(name.as_str()) || *name == header::CONTENT_TYPE {
            continue;
        }
        request = request.header(name.as_str(), value.as_bytes());
    }
    request
}

async fn publish_usage(
    state: &ProxyState,
    session_id: &str,
    runtime: &SessionRuntime,
    bytes: &Bytes,
    wire: WireKind,
    request: &Value,
    duration_ms: Option<u64>,
) {
    let Some(usage) = meter::extract_usage(bytes) else {
        return;
    };
    runtime
        .last_input_tokens
        .store(usage.input_tokens, Ordering::Relaxed);
    publish_usage_event(
        state,
        session_id,
        usage,
        crate::context::ContextBreakdown::from_request(wire, request),
        duration_ms,
    )
    .await;
}

/// The meter reads the window from the live catalogue, so a refreshed window
/// reaches the UI with the next response instead of a stale model snapshot.
async fn publish_usage_event(
    state: &ProxyState,
    session_id: &str,
    usage: meter::Usage,
    breakdown: crate::context::ContextBreakdown,
    duration_ms: Option<u64>,
) {
    let window = state.context_window(session_id).await;
    let mut data = json!({
        "inputTokens": usage.input_tokens,
        "outputTokens": usage.output_tokens,
        "cachedTokens": usage.cached_tokens,
        "cacheCreationTokens": usage.cache_creation_tokens,
        "breakdown": breakdown
    });
    if let Some(window) = window {
        data["contextWindow"] = json!(window);
    }
    if let Some(ms) = duration_ms {
        data["durationMs"] = json!(ms);
    }
    state
        .inner
        .events
        .publish(SessionEvent::new(session_id, 0, EventKind::Usage, data));
}

fn publish_error(events: &EventBus, session_id: &str, message: String) {
    events.publish(SessionEvent::new(
        session_id,
        0,
        EventKind::Error,
        json!({ "message": message, "terminal": true, "source": "proxy" }),
    ));
}

#[derive(Debug)]
struct CompletedCall {
    call: ProxyCall,
    text: String,
}
pub(crate) struct SseState {
    proxy: ProxyState,
    runtime: Arc<SessionRuntime>,
    session_id: String,
    wire: WireKind,
    /// Bare tool names this request's declared tools make unambiguous, per design D7.
    tool_aliases: HashMap<String, String>,
    declared_tools: HashSet<String>,
    url: String,
    headers: HeaderMap,
    request: Value,
    stream: Option<ByteStream>,
    pending: Vec<u8>,
    forward: VecDeque<Bytes>,
    rounds: usize,
    stream_retries: u32,
    /// Whether any byte of the current round went downstream; only a round that sent none retries.
    round_emitted: bool,
    done: bool,
    harness_call_id: Option<String>,
    completed: Vec<CompletedCall>,
    /// The stream's usage so far, waiting for the stream end; see `capture_usage`.
    held: Option<meter::Usage>,
    /// The signature of the step being streamed: the model signs its first call.
    step_signature: Option<Value>,
    stream_calls: Vec<StreamCall>,
    stream_events: Vec<Bytes>,
    stream_finish: Vec<Bytes>,
    pub(crate) proxy_round: bool,
    /// The response's content blocks as streamed, kept for an Anthropic follow-up.
    anthropic: AnthropicBlocks,
    settings: Settings,
    window: usize,
    round_splice: Option<RoundSplice>,
    compress_guard: CompressGuard,
    call_started: std::time::Instant,
    last_chunk: std::time::Instant,
    forwarded: usize,
}

#[derive(Debug, Default)]
struct StreamCall {
    index: usize,
    id: String,
    name: String,
    args: String,
}

impl SseState {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        proxy: ProxyState,
        runtime: Arc<SessionRuntime>,
        session_id: String,
        wire: WireKind,
        url: String,
        headers: HeaderMap,
        request: Value,
        response: reqwest::Response,
        settings: Settings,
        window: usize,
        call_started: std::time::Instant,
    ) -> Self {
        let tool_aliases = crate::wire::tool_aliases(&request);
        let declared_tools: HashSet<String> = crate::wire::declared_tool_names(&request)
            .into_iter()
            .map(str::to_string)
            .collect();
        Self {
            proxy,
            runtime,
            session_id,
            wire,
            url,
            headers,
            request,
            tool_aliases,
            stream: Some(response.bytes_stream().boxed()),
            declared_tools,
            pending: Vec::new(),
            forward: VecDeque::new(),
            rounds: 1,
            stream_retries: 0,
            round_emitted: false,
            done: false,
            harness_call_id: None,
            completed: Vec::new(),
            held: None,
            step_signature: None,
            stream_calls: Vec::new(),
            stream_events: Vec::new(),
            stream_finish: Vec::new(),
            proxy_round: false,
            anthropic: AnthropicBlocks::default(),
            settings,
            window,
            round_splice: None,
            compress_guard: CompressGuard::default(),
            call_started,
            last_chunk: call_started,
            forwarded: 0,
        }
    }

    /// Holds the stream's usage and publishes one event when the stream ends. An Anthropic stream
    /// states the prompt at `message_start` and the answer length at `message_delta`, so publishing
    /// each reading would record the request twice and lose the final answer length. The live
    /// context size still lands on `last_input_tokens` as soon as its bytes arrive.
    async fn capture_usage(&mut self, bytes: &[u8]) {
        let Some(usage) = meter::extract_usage(bytes) else {
            return;
        };
        if usage.input_tokens > 0 {
            self.runtime
                .last_input_tokens
                .store(usage.input_tokens, Ordering::Relaxed);
        }
        self.held = Some(self.held.map_or(usage, |held| held.merged(usage)));
    }

    async fn flush_usage(&mut self) {
        let Some(usage) = self.held.take() else {
            return;
        };
        publish_usage_event(
            &self.proxy,
            &self.session_id,
            usage,
            crate::context::ContextBreakdown::from_request(
                self.wire,
                &outgoing_body(&self.runtime, self.wire, &self.request),
            ),
            Some(self.call_started.elapsed().as_millis() as u64),
        )
        .await;
    }

    /// Opens the stream for the round's current request body, after `send_stream` retried a
    /// connect failure or a gateway status.
    async fn reopen_stream(&mut self) -> Result<(), ProxyError> {
        let sent = outgoing_body(&self.runtime, self.wire, &self.request);
        self.call_started = std::time::Instant::now();
        self.last_chunk = self.call_started;
        let response = send_stream(
            &self.proxy.inner.client,
            &self.url,
            &self.headers,
            &sent,
            &self.proxy.inner.config,
        )
        .await?;
        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            let body: String = body.chars().take(500).collect();
            return Err(ProxyError::UpstreamStatus(format!("{status}: {body}")));
        }
        self.stream = Some(response.bytes_stream().boxed());
        Ok(())
    }

    async fn follow_up(&mut self) -> Result<(), ProxyError> {
        self.reopen_stream().await?;
        self.step_signature = None;
        self.proxy_round = false;
        self.round_splice = None;
        self.anthropic = AnthropicBlocks::default();
        self.stream_calls.clear();
        self.stream_retries = 0;
        self.round_emitted = false;
        self.rounds += 1;
        Ok(())
    }

    /// Re-sends the round whose body dropped before any of it reached the harness, clearing the
    /// lost attempt's parser state so the retry reads as the round's first send.
    async fn retry_round(&mut self) -> Result<(), ProxyError> {
        self.reopen_stream().await?;
        self.pending.clear();
        self.forward.clear();
        self.completed.clear();
        self.stream_calls.clear();
        self.stream_events.clear();
        self.stream_finish.clear();
        self.anthropic = AnthropicBlocks::default();
        self.step_signature = None;
        self.proxy_round = false;
        self.round_splice = None;
        self.round_emitted = false;
        Ok(())
    }

    /// Hides a dropped connection when nothing of the round reached the harness yet: returns the
    /// error only when the stream must end instead.
    async fn retry_after_drop(&mut self, error: ProxyError) -> Option<ProxyError> {
        let replay = is_interrupted(&error)
            && !self.round_emitted
            && self.completed.is_empty()
            && self.stream_retries < SEND_RETRIES;
        self.log_drop(&error, replay);
        if !replay {
            return Some(error);
        }
        let wait = self.proxy.inner.config.retry_backoff * 2u32.pow(self.stream_retries);
        self.stream_retries += 1;
        backoff(wait).await;
        self.retry_round().await.err()
    }

    /// reqwest's own text for a dropped body is "error decoding response body", which names no
    /// cause: the log carries the chain, the host, how long the round ran and stayed silent, how
    /// much the harness already saw and whether the proxy replays instead of ending the stream.
    fn log_drop(&self, error: &ProxyError, replay: bool) {
        let kind = if chain_has_timeout(error) {
            "timeout"
        } else {
            "upstream"
        };
        let elapsed_ms = self.call_started.elapsed().as_millis() as u64;
        let silent_ms = self.last_chunk.elapsed().as_millis() as u64;
        tracing::warn!(
            session_id = %self.session_id,
            host = %upstream_host(&self.url),
            wire = ?self.wire,
            kind,
            round = self.rounds,
            elapsed_ms,
            silent_ms,
            forwarded = self.forwarded,
            emitted = self.round_emitted,
            retries = self.stream_retries,
            replay,
            chain = %error_chain(error),
            "upstream stream dropped"
        );
    }

    fn finish_round(&mut self) -> Result<(), ProxyError> {
        if self.completed.is_empty() {
            self.done = true;
            return Ok(());
        }
        let first_id = self.completed[0].call.id.clone();
        let marker = turnkeys::splice_marker(&first_id);
        let calls: Vec<(&ProxyCall, &str)> = self
            .completed
            .iter()
            .map(|completed| (&completed.call, completed.text.as_str()))
            .collect();
        let turns = proxy_turns(self.wire, &self.anthropic.content(), &calls, &marker);

        if let Some(anchor) = self.harness_call_id.clone() {
            self.round_splice = None;
            self.runtime.history()?.record_pair(&anchor, turns, None)?;
            self.done = true;
            return Ok(());
        }

        let splice = self
            .round_splice
            .take()
            .unwrap_or_else(|| RoundSplice::capture(self.wire, &self.request));
        splice.commit(&self.runtime, self.wire, &mut self.request, turns)?;
        if self.rounds >= MAX_TOOL_ROUNDS {
            return Err(ProxyError::ToolRoundLimit);
        }
        self.completed.clear();
        Ok(())
    }
    pub(crate) async fn process_event(
        &mut self,
        event: &[u8],
    ) -> Result<Option<Bytes>, ProxyError> {
        let mut raw = delimited(event);
        let text = String::from_utf8_lossy(event);
        let Some(data) = sse_data(&text) else {
            return Ok(Some(raw));
        };
        let Ok(mut payload) = serde_json::from_str::<Value>(&data) else {
            return Ok((!self.proxy_round || data.trim() != "[DONE]").then_some(raw));
        };
        if rewrite_and_note_tool_names(
            self.wire,
            &mut payload,
            &self.declared_tools,
            &self.tool_aliases,
            !self.proxy_round,
        ) {
            raw = replace_sse_data(event, &payload)?;
        }
        if self.wire == WireKind::Anthropic {
            self.anthropic.observe(&payload);
        }
        self.capture_usage(event).await;
        if !self.proxy_round && self.wire != WireKind::Google {
            if let Some(text) = meter::thinking_delta(&payload) {
                self.proxy.inner.events.publish(SessionEvent::new(
                    &self.session_id,
                    0,
                    EventKind::ThinkingChunk,
                    json!({ "text": text }),
                ));
            }
        }
        if self.proxy_round && is_stream_end(&payload) {
            return Ok(None);
        }
        if self.pi_stream_event(&mut payload, raw.clone())?.is_some() {
            return Ok(None);
        }
        let outcome = rewrite_payload(&mut payload, self)?;
        if !outcome.changed {
            return Ok(Some(raw));
        }
        if outcome.empty {
            return Ok(None);
        }
        let body = serde_json::to_vec(&payload).map_err(ProxyError::Json)?;
        Ok(Some(Bytes::from(format!(
            "data: {}\n\n",
            String::from_utf8_lossy(&body)
        ))))
    }

    /// A pi wire's fragmented tool call: buffer it, then run a proxy tool and
    /// follow up, or hand the exact same events to the harness.
    fn pi_stream_event(
        &mut self,
        payload: &mut Value,
        raw: Bytes,
    ) -> Result<Option<RewriteOutcome>, ProxyError> {
        match self.wire {
            WireKind::OpenAiChat => self.openai_stream_event(payload, raw),
            WireKind::Anthropic => self.anthropic_stream_event(payload, raw),
            WireKind::OpenAiResponses => self.responses_stream_event(payload, raw),
            WireKind::Google => Ok(None),
        }
    }

    fn openai_stream_event(
        &mut self,
        payload: &mut Value,
        raw: Bytes,
    ) -> Result<Option<RewriteOutcome>, ProxyError> {
        let (saw_tool, finished) = collect_openai_calls(payload, &mut self.stream_calls);
        if !saw_tool && !(finished && !self.stream_calls.is_empty()) {
            return Ok(None);
        }
        if saw_tool && !finished {
            self.stream_events.push(raw);
        } else {
            self.stream_finish.push(raw);
        }
        if finished {
            self.decide_stream_calls()?;
        }
        Ok(Some(RewriteOutcome {
            changed: true,
            empty: true,
        }))
    }

    fn anthropic_stream_event(
        &mut self,
        payload: &mut Value,
        raw: Bytes,
    ) -> Result<Option<RewriteOutcome>, ProxyError> {
        let kind = payload.get("type").and_then(Value::as_str).unwrap_or("");
        match kind {
            "content_block_start" => {
                if payload
                    .pointer("/content_block/type")
                    .and_then(Value::as_str)
                    != Some("tool_use")
                {
                    return Ok(None);
                }
                push_stream_call(payload, &mut self.stream_calls, false);
                self.stream_events.push(raw);
                Ok(Some(suppressed_outcome()))
            }
            "content_block_delta" => {
                if payload.pointer("/delta/type").and_then(Value::as_str)
                    != Some("input_json_delta")
                {
                    return Ok(None);
                }
                push_stream_call(payload, &mut self.stream_calls, true);
                self.stream_events.push(raw);
                Ok(Some(suppressed_outcome()))
            }
            "content_block_stop" => {
                let index = stream_index(payload);
                if !self.stream_calls.iter().any(|call| call.index == index) {
                    return Ok(None);
                }
                self.stream_events.push(raw);
                Ok(Some(suppressed_outcome()))
            }
            "message_delta" => {
                if self.stream_calls.is_empty() {
                    return Ok(None);
                }
                self.stream_finish.push(raw);
                Ok(Some(suppressed_outcome()))
            }
            "message_stop" => {
                if self.stream_calls.is_empty() {
                    return Ok(None);
                }
                self.stream_finish.push(raw);
                self.decide_stream_calls()?;
                Ok(Some(suppressed_outcome()))
            }
            _ => Ok(None),
        }
    }

    fn responses_stream_event(
        &mut self,
        payload: &mut Value,
        raw: Bytes,
    ) -> Result<Option<RewriteOutcome>, ProxyError> {
        let kind = payload.get("type").and_then(Value::as_str).unwrap_or("");
        match kind {
            "response.output_item.added" => {
                if payload.pointer("/item/type").and_then(Value::as_str) != Some("function_call") {
                    return Ok(None);
                }
                push_responses_call(payload, &mut self.stream_calls, false);
                self.stream_events.push(raw);
                Ok(Some(suppressed_outcome()))
            }
            "response.function_call_arguments.delta" => {
                push_responses_call(payload, &mut self.stream_calls, true);
                self.stream_events.push(raw);
                Ok(Some(suppressed_outcome()))
            }
            "response.output_item.done" => {
                if payload.pointer("/item/type").and_then(Value::as_str) != Some("function_call") {
                    return Ok(None);
                }
                self.stream_events.push(raw);
                Ok(Some(suppressed_outcome()))
            }
            "response.completed" => {
                if self.stream_calls.is_empty() {
                    return Ok(None);
                }
                self.stream_finish.push(raw);
                self.decide_stream_calls()?;
                Ok(Some(suppressed_outcome()))
            }
            _ => Ok(None),
        }
    }

    fn decide_stream_calls(&mut self) -> Result<(), ProxyError> {
        if self.stream_calls.is_empty() {
            return Ok(());
        }
        let proxy = self
            .stream_calls
            .iter()
            .any(|call| wick_core::toolset::is_proxy(&call.name));
        // A nameless fragment is no harness call: there is nothing the harness could run, and a
        // gateway sometimes streams an empty entry beside the real call. Treating it as one handed
        // the whole stream, proxy calls included, to the harness, which answered "Tool not found".
        let harness = self
            .stream_calls
            .iter()
            .any(|call| !call.name.is_empty() && !wick_core::toolset::is_proxy(&call.name));
        if !proxy || harness {
            self.forward.extend(self.stream_events.drain(..));
            self.forward.extend(self.stream_finish.drain(..));
            self.stream_calls.clear();
            return Ok(());
        }
        for call in std::mem::take(&mut self.stream_calls) {
            self.record_call(proxy_call(call));
        }
        self.stream_events.clear();
        self.stream_finish.clear();
        self.proxy_round = true;
        Ok(())
    }

    fn record_call(&mut self, call: ProxyCall) {
        if self.round_splice.is_none() {
            self.round_splice = Some(RoundSplice::capture(self.wire, &self.request));
        }
        let req_body = request_body_mut(&mut self.request);
        let Some(mut contents) = extract_core_contents(self.wire, req_body) else {
            return;
        };
        let text = execute_by_name(
            &self.proxy,
            &self.session_id,
            &self.runtime,
            &mut contents,
            &call,
            &self.settings,
            self.window,
            &mut self.compress_guard,
        );
        write_core_contents(self.wire, req_body, &contents);
        self.completed.push(CompletedCall { call, text });
    }
}

fn suppressed_outcome() -> RewriteOutcome {
    RewriteOutcome {
        changed: true,
        empty: true,
    }
}

fn is_stream_end(payload: &Value) -> bool {
    matches!(
        payload.get("type").and_then(Value::as_str),
        Some("message_stop" | "response.completed")
    )
}

fn stream_index(payload: &Value) -> usize {
    payload
        .get("index")
        .or_else(|| payload.get("output_index"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as usize
}

fn stream_call_mut(calls: &mut Vec<StreamCall>, index: usize) -> &mut StreamCall {
    if let Some(position) = calls.iter().position(|call| call.index == index) {
        return &mut calls[position];
    }
    let position = calls.len();
    calls.push(StreamCall {
        index,
        ..StreamCall::default()
    });
    &mut calls[position]
}

fn arguments_text(value: Option<&Value>) -> String {
    match value {
        Some(Value::String(text)) => text.clone(),
        Some(value) if !value.is_null() => value.to_string(),
        _ => String::new(),
    }
}

fn collect_openai_calls(payload: &mut Value, calls: &mut Vec<StreamCall>) -> (bool, bool) {
    let mut saw_tool = false;
    let mut finished = false;
    let Some(choices) = payload.get_mut("choices").and_then(Value::as_array_mut) else {
        return (false, false);
    };
    for choice in choices {
        if let Some(delta) = choice.get_mut("delta").and_then(Value::as_object_mut) {
            if let Some(Value::Array(items)) = delta.remove("tool_calls") {
                saw_tool = true;
                for item in items {
                    collect_openai_call(&item, calls);
                }
            }
        }
        if choice
            .get("finish_reason")
            .is_some_and(|value| !value.is_null())
        {
            finished = true;
        }
    }
    (saw_tool, finished)
}

fn collect_openai_call(item: &Value, calls: &mut Vec<StreamCall>) {
    let index = item
        .get("index")
        .and_then(Value::as_u64)
        .unwrap_or(calls.len() as u64) as usize;
    let call = stream_call_mut(calls, index);
    if let Some(id) = item
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
    {
        call.id = id.to_string();
    }
    let Some(function) = item.get("function") else {
        return;
    };
    if let Some(name) = function
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
    {
        call.name = name.to_string();
    }
    call.args
        .push_str(&arguments_text(function.get("arguments")));
}

fn push_stream_call(payload: &Value, calls: &mut Vec<StreamCall>, append_args: bool) {
    let block = payload.get("content_block");
    let index = stream_index(payload);
    let call = stream_call_mut(calls, index);
    if let Some(id) = block
        .and_then(|block| block.get("id"))
        .and_then(Value::as_str)
    {
        call.id = id.to_string();
    }
    if let Some(name) = block
        .and_then(|block| block.get("name"))
        .and_then(Value::as_str)
    {
        call.name = name.to_string();
    }
    if append_args {
        let fragment = arguments_text(payload.get("delta").and_then(|d| d.get("partial_json")));
        if call.args == "{}" {
            call.args.clear();
        }
        call.args.push_str(&fragment);
    } else if let Some(input) = block.and_then(|block| block.get("input")) {
        if !input.as_object().is_some_and(serde_json::Map::is_empty) {
            call.args = arguments_text(Some(input));
        }
    }
}

fn push_responses_call(payload: &Value, calls: &mut Vec<StreamCall>, append_args: bool) {
    let index = stream_index(payload);
    let call = stream_call_mut(calls, index);
    if let Some(item) = payload.get("item") {
        if let Some(id) = item.get("call_id").and_then(Value::as_str) {
            call.id = id.to_string();
        }
        if let Some(name) = item.get("name").and_then(Value::as_str) {
            call.name = name.to_string();
        }
        if !append_args {
            call.args = arguments_text(item.get("arguments"));
        }
    }
    if append_args {
        call.args.push_str(&arguments_text(payload.get("delta")));
    }
}

fn proxy_call(call: StreamCall) -> ProxyCall {
    let args = serde_json::from_str(&call.args).unwrap_or_else(|_| json!({}));
    let part = json!({
        "functionCall": {
            "id": call.id,
            "name": call.name,
            "args": args
        }
    });
    ProxyCall {
        name: call.name,
        id: call.id,
        part,
        args,
    }
}
struct RewriteOutcome {
    changed: bool,
    empty: bool,
}

/// Remove every proxy call from one SSE payload. A remaining non-proxy call is
/// a harness call, so this turn ends after the proxy calls are recorded.
fn rewrite_payload(
    payload: &mut Value,
    state: &mut SseState,
) -> Result<RewriteOutcome, ProxyError> {
    let Some(candidates) = candidates_mut(payload) else {
        return Ok(RewriteOutcome {
            changed: false,
            empty: false,
        });
    };
    let mut changed = false;
    let mut empty = true;
    let mut calls = Vec::new();
    let mut harness_id = None;
    for candidate in candidates.iter_mut() {
        let Some(parts) = candidate
            .get_mut("content")
            .and_then(|content| content.get_mut("parts"))
            .and_then(Value::as_array_mut)
        else {
            continue;
        };
        let mut kept = Vec::with_capacity(parts.len());
        let mut swallowed_signature = None;
        for mut part in parts.drain(..) {
            remember_or_apply_step_signature(&mut part, &mut state.step_signature);
            if let Some(call) = proxy_call_from_part(&part) {
                swallowed_signature =
                    swallowed_signature.or_else(|| part.get(turnkeys::THOUGHT_SIGNATURE).cloned());
                calls.push(call);
                changed = true;
                continue;
            }
            if harness_id.is_none() {
                harness_id = function_call_id(&part);
            }
            kept.push(part);
        }
        hand_over_signature(&mut kept, swallowed_signature);
        *parts = kept;
        if !parts.is_empty() {
            empty = false;
        }
    }
    if let Some(harness_id) = harness_id {
        state.harness_call_id = Some(harness_id);
    }
    for call in calls {
        state.record_call(call);
    }
    Ok(RewriteOutcome { changed, empty })
}

/// A signed part sets the step's signature; a swallowed call without one
/// takes it, because the store replays that call as a turn of its own.
fn remember_or_apply_step_signature(part: &mut Value, step_signature: &mut Option<Value>) {
    if let Some(signature) = part.get(turnkeys::THOUGHT_SIGNATURE) {
        *step_signature = Some(signature.clone());
        return;
    }
    if proxy_call_from_part(part).is_some() {
        if let Some(signature) = step_signature.clone() {
            part[turnkeys::THOUGHT_SIGNATURE] = signature;
        }
    }
}

/// The model signs the first call of a step. If the proxy swallowed that call,
/// the first kept function call inherits the signature.
fn hand_over_signature(kept: &mut [Value], signature: Option<Value>) {
    let Some(signature) = signature else {
        return;
    };
    let first_call = kept
        .iter_mut()
        .find(|part| part.get("functionCall").is_some());
    if let Some(part) = first_call {
        if part.get(turnkeys::THOUGHT_SIGNATURE).is_none() {
            part[turnkeys::THOUGHT_SIGNATURE] = signature;
        }
    }
}

fn candidates_mut(payload: &mut Value) -> Option<&mut Vec<Value>> {
    let nested = payload
        .get("response")
        .and_then(|response| response.get("candidates"))
        .is_some();
    if nested {
        return payload
            .get_mut("response")
            .and_then(|response| response.get_mut("candidates"))
            .and_then(Value::as_array_mut);
    }
    payload.get_mut("candidates").and_then(Value::as_array_mut)
}
fn function_call_id(part: &Value) -> Option<String> {
    part.get("functionCall")
        .filter(|call| {
            call.get("name")
                .and_then(Value::as_str)
                .is_some_and(|name| !wick_core::toolset::is_proxy(name))
        })
        .and_then(|call| call.get("id"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

fn sse_data(text: &str) -> Option<String> {
    let mut data = Vec::new();
    for line in text.lines() {
        if let Some(value) = line.strip_prefix("data:") {
            data.push(value.trim_start());
        }
    }
    if data.is_empty() {
        None
    } else {
        Some(data.join("\n"))
    }
}

fn streaming_response(state: SseState) -> Response<Body> {
    let body = Body::from_stream(futures::stream::unfold(state, next_chunk));
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/event-stream")
        .body(body)
        .unwrap_or_else(|_| Response::new(Body::empty()))
}

async fn next_chunk(mut state: SseState) -> Option<(Result<Bytes, std::io::Error>, SseState)> {
    loop {
        if let Some(bytes) = state.forward.pop_front() {
            state.round_emitted = true;
            state.forwarded += bytes.len();
            return Some((Ok(bytes), state));
        }
        if state.done {
            return None;
        }
        if let Some(result) = next_buffered(&mut state).await {
            match result {
                Ok(Some(bytes)) => {
                    state.round_emitted = true;
                    state.forwarded += bytes.len();
                    return Some((Ok(bytes), state));
                }
                Ok(None) => continue,
                Err(error) => {
                    state.done = true;
                    return Some((Ok(error_event(&error)), state));
                }
            }
        }
        let polled = match state.stream.as_mut() {
            Some(stream) => timeout(state.proxy.inner.config.round_timeout, stream.next()).await,
            None => Ok(None),
        };
        match polled {
            Ok(Some(Ok(chunk))) => {
                state.capture_usage(&chunk).await;
                state.last_chunk = std::time::Instant::now();
                state.pending.extend_from_slice(&chunk);
            }
            Ok(Some(Err(error))) => {
                let error = ProxyError::Upstream(error);
                // Nothing of the lost attempt reached the harness, so a fresh send is invisible.
                let Some(error) = state.retry_after_drop(error).await else {
                    continue;
                };
                state.done = true;
                // The same wording the wire carries: the subagent supervisor classifies this
                // event, and an unprefixed decode error reads as a hard failure.
                publish_error(
                    &state.proxy.inner.events,
                    &state.session_id,
                    error_text(&error),
                );
                return Some((Ok(error_event(&error)), state));
            }
            Ok(None) => {
                state.stream = None;
                if !state.pending.is_empty() {
                    state.pending.extend_from_slice(b"\n\n");
                    continue;
                }
                state.flush_usage().await;
                if let Err(error) = state.finish_round() {
                    state.done = true;
                    let message = format!("{error}");
                    publish_error(
                        &state.proxy.inner.events,
                        &state.session_id,
                        message.clone(),
                    );
                    return Some((Ok(Bytes::from(sse_error(&message))), state));
                }
                if !state.done {
                    if let Err(error) = state.follow_up().await {
                        state.done = true;
                        let message = format!("{error}");
                        publish_error(
                            &state.proxy.inner.events,
                            &state.session_id,
                            message.clone(),
                        );
                        return Some((Ok(Bytes::from(sse_error(&message))), state));
                    }
                }
            }
            Err(_) => {
                state.done = true;
                let message = "upstream round timed out".to_string();
                publish_error(
                    &state.proxy.inner.events,
                    &state.session_id,
                    message.clone(),
                );
                return Some((Ok(Bytes::from(sse_error(&message))), state));
            }
        }
    }
}

fn delimited(event: &[u8]) -> Bytes {
    let mut bytes = Vec::with_capacity(event.len() + 2);
    bytes.extend_from_slice(event);
    bytes.extend_from_slice(b"\n\n");
    Bytes::from(bytes)
}

/// One SSE event with its `data:` payload replaced: every other line, and the delimiters, stay
/// byte-identical so `event:`, `id:` and `retry:` reach the harness as the provider sent them. A
/// multi-line `data:` field is joined by `sse_data`, so the payload lands once, on its first line.
pub(crate) fn replace_sse_data(event: &[u8], payload: &Value) -> Result<Bytes, ProxyError> {
    let text = String::from_utf8_lossy(event);
    let body = serde_json::to_string(payload).map_err(ProxyError::Json)?;
    let mut out = String::with_capacity(text.len() + body.len());
    let mut replaced = false;
    for line in text.split_inclusive('\n') {
        let content = line.strip_suffix('\n').unwrap_or(line);
        if content.starts_with("data:") {
            if !replaced {
                out.push_str("data: ");
                out.push_str(&body);
                if line.ends_with('\n') {
                    out.push('\n');
                }
                replaced = true;
            }
            continue;
        }
        out.push_str(line);
    }
    Ok(delimited(out.as_bytes()))
}

/// The next buffered event, processed; `Ok(None)` swallows it, `None` means
/// nothing complete is buffered.
async fn next_buffered(state: &mut SseState) -> Option<Result<Option<Bytes>, ProxyError>> {
    let event = take_event(&mut state.pending)?;
    Some(state.process_event(&event).await)
}

fn take_event(pending: &mut Vec<u8>) -> Option<Vec<u8>> {
    let (index, delimiter) = find_delimiter(pending)?;
    let event = pending[..index].to_vec();
    pending.drain(..index + delimiter);
    Some(event)
}

fn find_delimiter(pending: &[u8]) -> Option<(usize, usize)> {
    let mut index = 0;
    while index < pending.len() {
        if pending[index..].starts_with(b"\n\n") {
            return Some((index, 2));
        }
        if pending[index..].starts_with(b"\r\n\r\n") {
            return Some((index, 4));
        }
        index += 1;
    }
    None
}

fn sse_error(message: &str) -> String {
    format!("data: {}\n\n", json!({ "error": { "message": message } }))
}

/// A dropped connection mid-reply: nothing the provider answered can be trusted, and a harness
/// retry policy may try again.
fn is_interrupted(error: &ProxyError) -> bool {
    matches!(error, ProxyError::Upstream(err) if is_truncated(err))
}

fn is_truncated(error: &reqwest::Error) -> bool {
    error.is_decode() || error.is_body()
}

/// Decode and body failures say "stream was interrupted" so harness retry policies retry them.
pub(crate) fn error_text(error: &ProxyError) -> String {
    if is_interrupted(error) {
        format!("stream was interrupted: {error}")
    } else {
        error.to_string()
    }
}

pub(crate) fn error_event(error: &ProxyError) -> Bytes {
    Bytes::from(sse_error(&error_text(error)))
}

/// The whole source chain of an upstream error, outermost first: reqwest's `Display` stops at
/// "error decoding response body" and never names what the socket or the provider did.
fn error_chain(error: &(dyn std::error::Error + 'static)) -> String {
    let mut parts = vec![error.to_string()];
    let mut source = error.source();
    while let Some(next) = source {
        parts.push(next.to_string());
        source = next.source();
    }
    parts.join(": ")
}

/// Whether the chain names a timeout rather than a dropped connection: the two point at different
/// limits, so the log tells them apart.
fn chain_has_timeout(error: &(dyn std::error::Error + 'static)) -> bool {
    let mut current = Some(error);
    while let Some(error) = current {
        if error
            .downcast_ref::<std::io::Error>()
            .is_some_and(|error| error.kind() == std::io::ErrorKind::TimedOut)
        {
            return true;
        }
        current = error.source();
    }
    false
}

/// The upstream origin for a log line: no query and no credentials, so no key can reach the log.
fn upstream_host(url: &str) -> String {
    reqwest::Url::parse(url)
        .map(|url| url.origin().ascii_serialization())
        .unwrap_or_else(|_| "<unparsable>".into())
}

/// One warn line per dropped buffered body, which the harness never saw: whether the proxy replays
/// it or ends the request, the chain names the cause and the host stays free of keys.
fn warn_upstream_drop(url: &str, error: &ProxyError, elapsed: Duration, replay: bool) {
    let kind = if chain_has_timeout(error) {
        "timeout"
    } else {
        "upstream"
    };
    let elapsed_ms = elapsed.as_millis() as u64;
    tracing::warn!(
        host = %upstream_host(url),
        kind,
        elapsed_ms,
        replay,
        chain = %error_chain(error),
        "upstream body dropped"
    );
}

/// Numbers the rotating dump copies. Each Session counts its own writes, so `<NNN>` in
/// `<session>.<stage>.<NNN>.json` is that Session's write index even when other Sessions share
/// the directory.
pub(crate) fn next_dump_seq(session_id: &str) -> Option<u64> {
    use std::collections::BTreeMap;
    use std::sync::{Mutex, OnceLock};
    static SEQS: OnceLock<Mutex<BTreeMap<String, u64>>> = OnceLock::new();
    let seqs = SEQS.get_or_init(|| Mutex::new(BTreeMap::new()));
    let mut seqs = seqs.lock().ok()?;
    let next = seqs.entry(session_id.to_string()).or_insert(0);
    let seq = *next;
    *next += 1;
    Some(seq)
}

fn dump_request(session_id: &str, stage: &str, request: &Value) {
    let Some(dir) = std::env::var_os("WICK_PROXY_DUMP") else {
        return;
    };
    dump_request_to(std::path::Path::new(&dir), session_id, stage, request);
}

pub(crate) fn dump_request_to(
    dir: &std::path::Path,
    session_id: &str,
    stage: &str,
    request: &Value,
) {
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let body = request.to_string();
    let _ = std::fs::write(dir.join(format!("{session_id}.{stage}.json")), &body);
    // A rotating copy per request: a fold that matched once and then stopped needs both bodies.
    let Some(seq) = next_dump_seq(session_id) else {
        return;
    };
    let _ = std::fs::write(
        dir.join(format!("{session_id}.{stage}.{seq:03}.json")),
        &body,
    );
    if seq % 20 == 19 && stage == "in" {
        prune_dumps(dir, session_id, seq);
    }
}

fn prune_dumps(dir: &std::path::Path, session_id: &str, seq: u64) {
    let cutoff = seq.saturating_sub(60);
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(rest) = name.strip_prefix(&format!("{session_id}.")) else {
            continue;
        };
        let Some(number) = rest.trim_end_matches(".json").rsplit('.').next() else {
            continue;
        };
        let Ok(number) = number.parse::<u64>() else {
            continue;
        };
        if number < cutoff {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod error_chain_tests {
    use super::*;

    /// The shape reqwest gives a dropped body: its `Display` names no cause at all.
    #[derive(Debug)]
    struct DecodeError(std::io::Error);

    impl std::fmt::Display for DecodeError {
        fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("error decoding response body")
        }
    }

    impl std::error::Error for DecodeError {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            Some(&self.0)
        }
    }

    fn timed_out() -> DecodeError {
        DecodeError(std::io::Error::new(
            std::io::ErrorKind::TimedOut,
            "connection timed out",
        ))
    }

    #[test]
    fn the_chain_names_the_cause_the_display_hides() {
        assert_eq!(
            error_chain(&timed_out()),
            "error decoding response body: connection timed out"
        );
    }

    #[test]
    fn a_timeout_in_the_chain_is_told_apart_from_a_drop() {
        assert!(chain_has_timeout(&timed_out()));
        let dropped = DecodeError(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "unexpected EOF during chunk size line",
        ));
        assert!(!chain_has_timeout(&dropped));
    }

    #[test]
    fn the_logged_host_carries_no_key_and_no_query() {
        assert_eq!(
            upstream_host("https://user:secret@api.example.com/v1/messages?key=sk-live"),
            "https://api.example.com"
        );
    }
}
