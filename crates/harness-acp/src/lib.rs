#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::schema::{
    CancelNotification, ClientCapabilities, ClientSessionCapabilities, ContentBlock, ImageContent,
    Implementation, InitializeRequest, LoadSessionRequest, McpServer, NewSessionRequest,
    PermissionOptionKind, PromptRequest, RequestPermissionOutcome, RequestPermissionRequest,
    RequestPermissionResponse, SelectedPermissionOutcome, SessionConfigOptionValue,
    SessionNotification, SessionUpdate, SetSessionConfigOptionRequest, StopReason, TextContent,
    ToolCallStatus,
};
use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::{AcpAgent, AcpAgentConfig, Agent, Client};
use async_trait::async_trait;
use harness::{EventStream, HarnessError, HarnessEvent, HarnessSession, PromptImage};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc, oneshot, watch};
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::StreamExt;
use tokio_util::sync::CancellationToken;
use tracing::debug;

pub struct AcpLaunch {
    pub config: AcpAgentConfig,
    pub cwd: PathBuf,
    pub mcp_servers: Vec<McpServer>,
    pub meta: Option<serde_json::Map<String, serde_json::Value>>,
    pub model: Option<String>,
    pub thought_level: Option<String>,
    pub client_name: &'static str,
    pub label: &'static str,
    pub forward_thoughts: bool,
    pub resume: Option<String>,
    pub startup_cancel: Option<CancellationToken>,
}

enum Command {
    Close,
    Prompt(Vec<ContentBlock>),
    Cancel,
    SetThoughtLevel(String),
    Configure(String, Option<String>, oneshot::Sender<Result<(), String>>),
    ModelOptions(String, oneshot::Sender<Result<serde_json::Value, String>>),
}

type EventSlot = Arc<std::sync::Mutex<Option<broadcast::Sender<HarnessEvent>>>>;

pub struct AcpSession {
    pub config_options: serde_json::Value,
    token: String,
    resumed: bool,
    commands: mpsc::UnboundedSender<Command>,
    events: EventSlot,
    driver: tokio::sync::Mutex<Option<tokio::task::JoinHandle<()>>>,
    in_flight: watch::Receiver<bool>,
    send_quiesce_wait: std::time::Duration,
}

const CLOSE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);

// See .wick/docs/adr/0080-harnesses-sync-acp-and-pi.md
const SESSION_READY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(180);

fn event_stream(events: &EventSlot) -> EventStream {
    let sender = events.lock().ok().and_then(|slot| slot.clone());
    let Some(sender) = sender else {
        return Box::pin(tokio_stream::empty());
    };
    Box::pin(BroadcastStream::new(sender.subscribe()).filter_map(|event| event.ok()))
}

fn end_event_stream(events: &EventSlot) {
    if let Ok(mut slot) = events.lock() {
        slot.take();
    }
}

struct AcpTimeouts {
    ready: std::time::Duration,
    quiesce: std::time::Duration,
    send_quiesce_wait: std::time::Duration,
}

pub async fn start(launch: AcpLaunch, session_id: &str) -> Result<AcpSession, HarnessError> {
    start_with_timeouts(
        launch,
        session_id,
        AcpTimeouts {
            ready: SESSION_READY_TIMEOUT,
            quiesce: std::time::Duration::from_secs(10),
            send_quiesce_wait: std::time::Duration::from_secs(2),
        },
    )
    .await
}

async fn start_with_timeouts(
    launch: AcpLaunch,
    session_id: &str,
    timeouts: AcpTimeouts,
) -> Result<AcpSession, HarnessError> {
    if launch
        .startup_cancel
        .as_ref()
        .is_some_and(CancellationToken::is_cancelled)
    {
        return Err(HarnessError::Cancelled);
    }
    let label = launch.label;
    let (sender, _) = broadcast::channel(256);
    let events = Arc::new(std::sync::Mutex::new(Some(sender.clone())));
    let (commands, receiver) = mpsc::unbounded_channel();
    let (ready, mut ready_rx) = mpsc::channel(1);
    let (in_flight_tx, in_flight_rx) = watch::channel(false);
    let event_sink = sender.clone();
    let driver_events = Arc::clone(&events);
    let connection_sink = event_sink.clone();
    let ready_sender = ready.clone();
    let AcpLaunch {
        config,
        cwd,
        mcp_servers,
        meta,
        model,
        thought_level,
        client_name,
        resume,
        forward_thoughts,
        startup_cancel,
        label: _,
    } = launch;
    let replaying = Arc::new(AtomicBool::new(false));

    let driver = tokio::spawn(async move {
        let result = Client
            .v1()
            .name("wick")
            .on_receive_notification(
                {
                    let event_sink = event_sink.clone();
                    let replaying = Arc::clone(&replaying);
                    async move |notification: SessionNotification, _connection| {
                        if replaying.load(Ordering::SeqCst) {
                            return Ok(());
                        }
                        match notification_event(notification.update) {
                            Some(HarnessEvent::ThoughtChunk(_)) if !forward_thoughts => {}
                            Some(event) => {
                                let _ = event_sink.send(event);
                            }
                            None => {}
                        }
                        Ok(())
                    }
                },
                agent_client_protocol::on_receive_notification!(),
            )
            .on_receive_request(
                async move |request: RequestPermissionRequest, responder, _connection| {
                    let option = [
                        PermissionOptionKind::AllowOnce,
                        PermissionOptionKind::AllowAlways,
                    ]
                    .iter()
                    .find_map(|kind| {
                        request
                            .options
                            .iter()
                            .find(|option| option.kind == *kind)
                            .map(|option| option.option_id.clone())
                    });
                    let outcome = option.map_or(RequestPermissionOutcome::Cancelled, |id| {
                        RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(id))
                    });
                    responder.respond(RequestPermissionResponse::new(outcome))
                },
                agent_client_protocol::on_receive_request!(),
            )
            .connect_with(
                AcpAgent::new(config),
                move |connection: ConnectionTo<Agent>| async move {
                    let initialized = connection
                        .send_request(initialize_request(client_name))
                        .block_task()
                        .await?;
                    debug!(agent = ?initialized.agent_info, "{label} initialized");

                    let loaded = match resume.as_deref() {
                        Some(token) => {
                            try_load(
                                &connection,
                                token,
                                &cwd,
                                mcp_servers.clone(),
                                meta.clone(),
                                &replaying,
                            )
                            .await
                        }
                        None => None,
                    };
                    let mut opened_new = None;
                    let (session_id, options, resumed): (
                        agent_client_protocol::v1::schema::SessionId,
                        serde_json::Value,
                        bool,
                    ) = match loaded {
                        Some(options) => (
                            agent_client_protocol::v1::schema::SessionId::new(
                                resume.clone().unwrap_or_default(),
                            ),
                            options,
                            true,
                        ),
                        None => {
                            let mut request =
                                NewSessionRequest::new(&cwd).mcp_servers(mcp_servers.clone());
                            request.meta = meta.clone();
                            let started = connection
                                .build_session_from(request)
                                .block_task()
                                .start_session()
                                .await?;
                            let opened = (
                                started.response.session_id.clone(),
                                serde_json::to_value(&started.response.config_options)
                                    .unwrap_or_default(),
                                false,
                            );
                            opened_new = Some(started);
                            opened
                        }
                    };
                    if let Some(model) = model {
                        let picked = connection
                            .send_request(SetSessionConfigOptionRequest::new(
                                session_id.clone(),
                                "model",
                                SessionConfigOptionValue::value_id(model.clone()),
                            ))
                            .block_task()
                            .await;
                        if let Err(error) = picked {
                            let _ = ready_sender
                                .try_send(Err(format!("{label} refused model {model}: {error}")));
                            return Ok(());
                        }
                    }
                    let level_id = level_option(&options)
                        .unwrap_or("thought_level")
                        .to_string();
                    if let Some(level) = thought_level.filter(|l| !l.trim().is_empty()) {
                        let _ = connection
                            .send_request(SetSessionConfigOptionRequest::new(
                                session_id.clone(),
                                level_id.clone(),
                                SessionConfigOptionValue::value_id(level),
                            ))
                            .block_task()
                            .await;
                    }
                    let _ = ready_sender.try_send(Ok((session_id.clone(), options, resumed)));

                    run_command_loop(
                        LoopPrompt {
                            connection: &connection,
                            session_id: &session_id,
                            level_id: &level_id,
                            connection_sink: &connection_sink,
                            in_flight: &in_flight_tx,
                            quiesce: timeouts.quiesce,
                        },
                        receiver,
                    )
                    .await;
                    drop(opened_new);
                    Ok(())
                },
            )
            .await;

        if let Err(error) = result {
            let _ = ready.try_send(Err(error.to_string()));
            let _ = event_sink.send(HarnessEvent::Error(error.to_string()));
        }
        end_event_stream(&driver_events);
    });

    let ready_res = tokio::select! {
        res = tokio::time::timeout(timeouts.ready, ready_rx.recv()) => res,
        () = cancel_requested(startup_cancel.as_ref()) => {
            driver.abort();
            return Err(HarnessError::Cancelled);
        }
    };
    let (acp_session, config_options, resumed): (
        agent_client_protocol::v1::schema::SessionId,
        serde_json::Value,
        bool,
    ) = ready_res
        .map_err(|_| {
            driver.abort();
            HarnessError::Protocol(format!("{label} did not create session {session_id}"))
        })?
        .ok_or_else(|| HarnessError::Protocol(format!("{label} connection closed")))?
        .map_err(HarnessError::Protocol)?;

    debug!(session_id = %acp_session, "{label} session ready");
    Ok(AcpSession {
        config_options,
        token: acp_session.to_string(),
        resumed,
        commands,
        events,
        driver: tokio::sync::Mutex::new(Some(driver)),
        in_flight: in_flight_rx,
        send_quiesce_wait: timeouts.send_quiesce_wait,
    })
}

async fn cancel_requested(token: Option<&CancellationToken>) {
    match token {
        Some(token) => token.cancelled().await,
        None => std::future::pending().await,
    }
}

struct LoopPrompt<'a> {
    connection: &'a ConnectionTo<Agent>,
    session_id: &'a agent_client_protocol::v1::schema::SessionId,
    level_id: &'a str,
    connection_sink: &'a broadcast::Sender<HarnessEvent>,
    in_flight: &'a watch::Sender<bool>,
    quiesce: std::time::Duration,
}

struct PromptState {
    next_seq: u64,
    active_seq: Option<u64>,
    cancelled_seq: Option<u64>,
    quiesce_deadline: Option<tokio::time::Instant>,
}

impl PromptState {
    fn new() -> Self {
        Self {
            next_seq: 0,
            active_seq: None,
            cancelled_seq: None,
            quiesce_deadline: None,
        }
    }

    fn start_prompt(
        &mut self,
        ctx: &LoopPrompt<'_>,
        content: Vec<ContentBlock>,
        done_tx: &mpsc::UnboundedSender<(u64, Result<Option<String>, String>)>,
    ) {
        self.next_seq += 1;
        let seq = self.next_seq;
        self.active_seq = Some(seq);
        self.cancelled_seq = None;
        self.quiesce_deadline = None;
        let _ = ctx.in_flight.send(true);
        let connection = ctx.connection.clone();
        let session_id = ctx.session_id.clone();
        let done_tx = done_tx.clone();
        tokio::spawn(async move {
            let outcome = connection
                .send_request(PromptRequest::new(session_id, content))
                .block_task()
                .await
                .map(|response| stop_reason(response.stop_reason))
                .map_err(|error| error.to_string());
            let _ = done_tx.send((seq, outcome));
        });
    }

    fn cancel_active(&mut self, ctx: &LoopPrompt<'_>) {
        let _ = ctx
            .connection
            .send_notification(CancelNotification::new(ctx.session_id.clone()));
        if let Some(seq) = self.active_seq {
            if self.cancelled_seq != Some(seq) {
                self.cancelled_seq = Some(seq);
                self.quiesce_deadline = Some(tokio::time::Instant::now() + ctx.quiesce);
                let _ = ctx.connection_sink.send(HarnessEvent::TurnFinished {
                    stop_reason: Some("cancelled".into()),
                    usage: None,
                });
            }
        }
    }

    fn handle_completion(
        &mut self,
        ctx: &LoopPrompt<'_>,
        seq: u64,
        outcome: Result<Option<String>, String>,
    ) {
        if self.active_seq != Some(seq) {
            return;
        }
        self.active_seq = None;
        let _ = ctx.in_flight.send(false);
        self.quiesce_deadline = None;
        if self.cancelled_seq == Some(seq) {
            self.cancelled_seq = None;
            return;
        }
        let event = match outcome {
            Ok(reason) => HarnessEvent::TurnFinished {
                stop_reason: reason,
                usage: None,
            },
            Err(error) => HarnessEvent::Error(error),
        };
        let _ = ctx.connection_sink.send(event);
    }
}

async fn run_command(
    ctx: &LoopPrompt<'_>,
    state: &mut PromptState,
    done_tx: &mpsc::UnboundedSender<(u64, Result<Option<String>, String>)>,
    command: Command,
) -> bool {
    match command {
        Command::Close => return false,
        Command::Prompt(content) => state.start_prompt(ctx, content, done_tx),
        Command::Cancel => state.cancel_active(ctx),
        Command::Configure(model, effort, reply) => {
            let result = configure(
                ctx.connection,
                &ctx.session_id.to_string(),
                &model,
                effort.as_deref(),
                ctx.level_id,
            )
            .await;
            let _ = reply.send(result);
        }
        Command::SetThoughtLevel(level) => {
            let _ = ctx
                .connection
                .send_request(SetSessionConfigOptionRequest::new(
                    ctx.session_id.clone(),
                    ctx.level_id.to_string(),
                    SessionConfigOptionValue::value_id(level),
                ))
                .block_task()
                .await;
        }
        Command::ModelOptions(model, reply) => {
            let picked = ctx
                .connection
                .send_request(SetSessionConfigOptionRequest::new(
                    ctx.session_id.clone(),
                    "model",
                    SessionConfigOptionValue::value_id(model),
                ))
                .block_task()
                .await;
            let options = picked
                .map(|response| serde_json::to_value(&response.config_options).unwrap_or_default())
                .map_err(|error| error.to_string());
            let _ = reply.send(options);
        }
    }
    true
}

async fn run_command_loop(ctx: LoopPrompt<'_>, mut receiver: mpsc::UnboundedReceiver<Command>) {
    let (prompt_done_tx, mut prompt_done_rx) =
        mpsc::unbounded_channel::<(u64, Result<Option<String>, String>)>();
    let mut state = PromptState::new();
    loop {
        let quiesce_fut = async {
            if let Some(deadline) = state.quiesce_deadline {
                let _ = tokio::time::timeout_at(deadline, std::future::pending::<()>()).await;
            }
        };
        tokio::select! {
            command = receiver.recv() => {
                let Some(command) = command else { break };
                if !run_command(&ctx, &mut state, &prompt_done_tx, command).await {
                    break;
                }
            }
            Some((seq, outcome)) = prompt_done_rx.recv() => {
                state.handle_completion(&ctx, seq, outcome);
            }
            () = quiesce_fut, if state.quiesce_deadline.is_some() => break,
            () = ctx.connection.incoming_closed() => break,
        }
    }
}

async fn try_load(
    connection: &ConnectionTo<Agent>,
    token: &str,
    cwd: &Path,
    mcp_servers: Vec<McpServer>,
    meta: Option<serde_json::Map<String, serde_json::Value>>,
    replaying: &AtomicBool,
) -> Option<serde_json::Value> {
    replaying.store(true, Ordering::SeqCst);
    let mut request = LoadSessionRequest::new(token.to_string(), cwd).mcp_servers(mcp_servers);
    request.meta = meta;
    let loaded = connection.send_request(request).block_task().await;
    replaying.store(false, Ordering::SeqCst);
    let response = loaded.ok()?;
    Some(serde_json::to_value(&response.config_options).unwrap_or_default())
}

// See .wick/docs/adr/0080-harnesses-sync-acp-and-pi.md
fn level_option(config_options: &serde_json::Value) -> Option<&str> {
    config_options
        .as_array()?
        .iter()
        .find_map(|option| match option["id"].as_str() {
            Some(id @ ("thought_level" | "thinking_level")) => Some(id),
            _ => None,
        })
}

async fn configure(
    connection: &ConnectionTo<Agent>,
    session: &str,
    model: &str,
    effort: Option<&str>,
    level_id: &str,
) -> Result<(), String> {
    connection
        .send_request(SetSessionConfigOptionRequest::new(
            session.to_string(),
            "model",
            SessionConfigOptionValue::value_id(model.to_string()),
        ))
        .block_task()
        .await
        .map_err(|error| error.to_string())?;
    if let Some(level) = effort {
        let _ = connection
            .send_request(SetSessionConfigOptionRequest::new(
                session.to_string(),
                level_id.to_string(),
                SessionConfigOptionValue::value_id(level.to_string()),
            ))
            .block_task()
            .await;
    }
    Ok(())
}

fn initialize_request(client_name: &str) -> InitializeRequest {
    InitializeRequest::new(ProtocolVersion::V1)
        .client_capabilities(ClientCapabilities::new().session(ClientSessionCapabilities::new()))
        .client_info(Implementation::new(client_name, "0.0.0"))
}

fn stop_reason(reason: StopReason) -> Option<String> {
    serde_json::to_value(reason)
        .ok()
        .and_then(|value| value.as_str().map(str::to_string))
}

fn notification_event(update: SessionUpdate) -> Option<HarnessEvent> {
    match update {
        SessionUpdate::AgentMessageChunk(chunk) => match chunk.content {
            ContentBlock::Text(text) => Some(HarnessEvent::AssistantChunk(text.text)),
            _ => None,
        },
        SessionUpdate::AgentThoughtChunk(chunk) => match chunk.content {
            ContentBlock::Text(text) => Some(HarnessEvent::ThoughtChunk(text.text)),
            _ => None,
        },
        SessionUpdate::ToolCall(call) => {
            let title = acp_tool_title(call.name.as_deref(), Some(&call.title));
            let name = call.name.unwrap_or_else(|| call.title.clone());
            let done = matches!(
                call.status,
                ToolCallStatus::Completed | ToolCallStatus::Failed
            );
            if done {
                Some(HarnessEvent::ToolFinished {
                    id: call.tool_call_id.to_string(),
                    output: tool_output(call.raw_output, call.content),
                    status: Some(status_name(call.status)),
                })
            } else {
                Some(HarnessEvent::ToolStarted {
                    id: call.tool_call_id.to_string(),
                    name,
                    input: call.raw_input.unwrap_or_else(|| serde_json::json!({})),
                    title,
                })
            }
        }
        SessionUpdate::ToolCallUpdate(update) => {
            let done = matches!(
                update.fields.status,
                Some(ToolCallStatus::Completed | ToolCallStatus::Failed)
            );
            if !done {
                let raw_input = update.fields.raw_input?;
                let title = acp_tool_title(
                    update.fields.name.as_deref(),
                    update.fields.title.as_deref(),
                );
                let name = update
                    .fields
                    .name
                    .or(update.fields.title)
                    .unwrap_or_default();
                return Some(HarnessEvent::ToolStarted {
                    id: update.tool_call_id.to_string(),
                    name,
                    input: raw_input,
                    title,
                });
            }
            Some(HarnessEvent::ToolFinished {
                id: update.tool_call_id.to_string(),
                output: tool_output(
                    update.fields.raw_output,
                    update.fields.content.unwrap_or_default(),
                ),
                status: update.fields.status.map(status_name),
            })
        }
        _ => None,
    }
}
fn acp_tool_title(name: Option<&str>, title: Option<&str>) -> Option<String> {
    let title = title?.trim();
    if title.is_empty() || name.is_some_and(|n| n.trim() == title) {
        return None;
    }
    Some(title.to_string())
}

fn status_name(status: ToolCallStatus) -> String {
    match status {
        ToolCallStatus::Failed => "failed".to_string(),
        _ => "completed".to_string(),
    }
}

fn tool_output(
    raw: Option<serde_json::Value>,
    content: Vec<agent_client_protocol::v1::schema::ToolCallContent>,
) -> serde_json::Value {
    let value = serde_json::to_value(content).unwrap_or(serde_json::Value::Null);
    let texts: Vec<&str> = value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item.pointer("/content/text").and_then(|t| t.as_str()))
        .collect();
    if !texts.is_empty() {
        return serde_json::Value::String(texts.join("\n"));
    }
    if let Some(raw) = raw {
        if let Some(unwrapped) = unwrap_raw_output(&raw) {
            return serde_json::Value::String(unwrapped);
        }
        return raw;
    }
    value
}

fn unwrap_raw_output(raw: &serde_json::Value) -> Option<String> {
    if let Some(s) = raw.as_str() {
        return Some(s.to_string());
    }
    if let Some(arr) = raw.get("content").and_then(serde_json::Value::as_array) {
        let parts: Vec<&str> = arr
            .iter()
            .filter_map(|item| item.get("text").and_then(serde_json::Value::as_str))
            .collect();
        if !parts.is_empty() {
            return Some(parts.join("\n"));
        }
    }
    for key in ["output", "result", "text"] {
        if let Some(s) = raw.get(key).and_then(serde_json::Value::as_str) {
            return Some(s.to_string());
        }
    }
    None
}
impl AcpSession {
    pub async fn select_model(&self, model: &str) -> Result<serde_json::Value, HarnessError> {
        let (reply, received) = oneshot::channel();
        self.commands
            .send(Command::ModelOptions(model.to_string(), reply))
            .map_err(|_| HarnessError::Process("ACP connection closed".into()))?;
        tokio::time::timeout(std::time::Duration::from_secs(10), received)
            .await
            .map_err(|_| HarnessError::Protocol("model list timed out".into()))?
            .map_err(|_| HarnessError::Process("ACP connection closed".into()))?
            .map_err(HarnessError::Protocol)
    }
}

#[async_trait]
impl HarnessSession for AcpSession {
    async fn send(&self, prompt: &str, images: Vec<PromptImage>) -> Result<(), HarnessError> {
        if *self.in_flight.borrow() {
            let mut in_flight = self.in_flight.clone();
            if tokio::time::timeout(self.send_quiesce_wait, in_flight.wait_for(|busy| !*busy))
                .await
                .is_err()
            {
                return Err(HarnessError::Process(
                    "previous ACP turn did not finish cancelling".into(),
                ));
            }
        }
        let mut content = Vec::with_capacity(images.len() + 1);
        for image in images {
            content.push(ContentBlock::Image(ImageContent::new(
                image.data_base64,
                image.mime_type,
            )));
        }
        content.push(ContentBlock::Text(TextContent::new(prompt)));
        self.commands
            .send(Command::Prompt(content))
            .map_err(|_| HarnessError::Process("ACP connection closed".into()))
    }

    fn events(&self) -> EventStream {
        event_stream(&self.events)
    }

    async fn close(&self) -> Result<(), HarnessError> {
        let _ = self.commands.send(Command::Close);
        let driver = self.driver.lock().await.take();
        if let Some(mut driver) = driver {
            if tokio::time::timeout(CLOSE_TIMEOUT, &mut driver)
                .await
                .is_err()
            {
                driver.abort();
            }
        }
        Ok(())
    }

    async fn cancel(&self) -> Result<(), HarnessError> {
        self.commands
            .send(Command::Cancel)
            .map_err(|_| HarnessError::Process("ACP connection closed".into()))
    }

    fn resume_token(&self) -> Option<String> {
        Some(self.token.clone())
    }

    fn resumed(&self) -> bool {
        self.resumed
    }

    async fn wake(&self, text: &str, images: Vec<PromptImage>) -> Result<(), HarnessError> {
        self.send(text, images).await
    }

    async fn configure_model(&self, model: &str, effort: Option<&str>) -> Result<(), HarnessError> {
        let (reply, received) = oneshot::channel();
        self.commands
            .send(Command::Configure(
                model.to_string(),
                effort.map(str::to_string),
                reply,
            ))
            .map_err(|_| HarnessError::Process("ACP connection closed".into()))?;
        tokio::time::timeout(std::time::Duration::from_secs(10), received)
            .await
            .map_err(|_| HarnessError::Protocol("model change timed out".into()))?
            .map_err(|_| HarnessError::Process("ACP connection closed".into()))?
            .map_err(HarnessError::Protocol)
    }

    async fn set_thought_level(&self, level: &str) -> Result<(), HarnessError> {
        self.commands
            .send(Command::SetThoughtLevel(level.to_string()))
            .map_err(|_| HarnessError::Process("ACP connection closed".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_event_stream_ends_when_the_agent_connection_ends() {
        let (sender, _) = broadcast::channel(8);
        let slot: EventSlot = Arc::new(std::sync::Mutex::new(Some(sender)));
        let (commands, _receiver) = mpsc::unbounded_channel();
        let session = AcpSession {
            config_options: serde_json::json!([]),
            token: "s1".into(),
            resumed: true,
            commands,
            events: Arc::clone(&slot),
            driver: tokio::sync::Mutex::new(None),
            in_flight: watch::channel(false).1,
            send_quiesce_wait: std::time::Duration::from_secs(2),
        };
        let mut events = session.events();
        let open = tokio::time::timeout(std::time::Duration::from_millis(50), events.next()).await;
        assert!(open.is_err(), "a live connection keeps the stream open");
        end_event_stream(&slot);
        let ended = tokio::time::timeout(std::time::Duration::from_secs(1), events.next()).await;
        assert!(ended.unwrap().is_none(), "the pump must see the stream end");
    }
    #[test]
    fn level_option_follows_the_advertised_id() {
        let options = serde_json::json!([
            {"id": "model"},
            {"id": "thinking_level"},
        ]);
        assert_eq!(level_option(&options), Some("thinking_level"));
        let options = serde_json::json!([{"id": "thought_level"}]);
        assert_eq!(level_option(&options), Some("thought_level"));
        let options = serde_json::json!([{"id": "model"}]);
        assert_eq!(level_option(&options), None);
    }

    #[test]
    fn thought_level_request_carries_a_string_value() {
        let request = SetSessionConfigOptionRequest::new(
            "s1",
            "thinking_level",
            SessionConfigOptionValue::value_id("high"),
        );
        let json = serde_json::to_value(request).unwrap();
        assert_eq!(json["configId"], "thinking_level");
        assert_eq!(json["value"], "high");
    }

    #[test]
    fn initialize_carries_the_client_name() {
        let request = initialize_request("zed");
        assert_eq!(request.client_info.unwrap().name, "zed");
    }

    #[test]
    fn tool_updates_become_harness_events() {
        let started = notification_event(SessionUpdate::ToolCall(
            agent_client_protocol::v1::schema::ToolCall::new("call-1", "read file")
                .name("read")
                .raw_input(serde_json::json!({"path": "a"})),
        ));
        assert!(matches!(
            started,
            Some(HarnessEvent::ToolStarted { ref id, ref name, ref title, .. })
                if id == "call-1" && name == "read" && title.as_deref() == Some("read file")
        ));

        let finished = notification_event(SessionUpdate::ToolCallUpdate(
            agent_client_protocol::v1::schema::ToolCallUpdate::new(
                "call-1",
                agent_client_protocol::v1::schema::ToolCallUpdateFields::new()
                    .status(ToolCallStatus::Completed)
                    .raw_output(serde_json::json!({"ok": true})),
            ),
        ));
        assert!(matches!(
            finished,
            Some(HarnessEvent::ToolFinished { ref id, .. }) if id == "call-1"
        ));
    }

    #[test]
    fn tool_output_extracts_text_blocks_when_raw_output_is_absent() {
        let content = vec![agent_client_protocol::v1::schema::ToolCallContent::from(
            ContentBlock::from("file contents"),
        )];
        assert_eq!(
            tool_output(None, content),
            serde_json::Value::String("file contents".into())
        );
    }

    #[test]
    fn thought_chunks_and_mcp_raw_outputs_are_extracted() {
        let thought = notification_event(SessionUpdate::AgentThoughtChunk(
            agent_client_protocol::v1::schema::ContentChunk::new("thinking step".into()),
        ));
        assert!(matches!(
            thought,
            Some(HarnessEvent::ThoughtChunk(ref text)) if text == "thinking step"
        ));
        let mcp_raw = serde_json::json!({
            "content": [{"type": "text", "text": "line 1"}, {"type": "text", "text": "line 2"}]
        });
        assert_eq!(
            tool_output(Some(mcp_raw), Vec::new()),
            serde_json::Value::String("line 1\nline 2".into())
        );
    }
    fn write_fake_acp_script(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let bin = dir.join("fake-acp");
        std::fs::write(&bin, body).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        bin
    }

    fn test_acp_launch(bin: &Path, startup_cancel: Option<CancellationToken>) -> AcpLaunch {
        AcpLaunch {
            config: AcpAgentConfig::new(bin),
            cwd: bin.parent().unwrap().to_path_buf(),
            mcp_servers: Vec::new(),
            meta: None,
            model: None,
            thought_level: None,
            client_name: "wick",
            label: "fake-acp",
            forward_thoughts: false,
            resume: None,
            startup_cancel,
        }
    }

    #[tokio::test]
    async fn startup_cancel_aborts_waiting_acp_startup_without_error() {
        let dir = tempfile::tempdir().unwrap();
        let started = dir.path().join("started");
        let script = format!(
            "#!/bin/sh\nwhile IFS= read -r line; do\n  id=$(printf '%s' \"$line\" | sed -n 's/^{{\"jsonrpc\":\"2.0\",\"id\":\\(\"[^\"]*\"\\|[0-9][0-9]*\\),.*/\\1/p')\n  case \"$line\" in\n    *'\"initialize\"'*)\n      printf '{{\"jsonrpc\":\"2.0\",\"id\":%s,\"result\":{{\"protocolVersion\":1}}}}\\n' \"$id\"\n      : > \"{}\"\n      ;;\n    *'\"session/new\"'*)\n      while IFS= read -r _unused; do :; done\n      ;;\n  esac\ndone\n",
            started.display()
        );
        let bin = write_fake_acp_script(dir.path(), &script);
        let cancel = CancellationToken::new();
        let cancel_clone = cancel.clone();
        let task = tokio::spawn(async move {
            start_with_timeouts(
                test_acp_launch(&bin, Some(cancel_clone)),
                "ses_startup_cancel",
                AcpTimeouts {
                    ready: std::time::Duration::from_secs(3),
                    quiesce: std::time::Duration::from_millis(150),
                    send_quiesce_wait: std::time::Duration::from_millis(150),
                },
            )
            .await
        });
        let mut interval = tokio::time::interval(std::time::Duration::from_millis(10));
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(2);
        while !started.exists() {
            assert!(
                tokio::time::Instant::now() < deadline,
                "fake ACP did not start"
            );
            interval.tick().await;
        }
        cancel.cancel();
        let res = tokio::time::timeout(std::time::Duration::from_millis(500), task)
            .await
            .expect("startup_cancel must abort promptly")
            .unwrap();
        assert!(matches!(res, Err(HarnessError::Cancelled)));
    }

    #[tokio::test]
    async fn cancel_emits_single_turn_finished_and_drops_late_prompt_reply() {
        let dir = tempfile::tempdir().unwrap();
        let script = "#!/bin/sh\nprompt_id=''\nwhile IFS= read -r line; do\n  id=$(printf '%s' \"$line\" | sed -n 's/^{\"jsonrpc\":\"2.0\",\"id\":\\(\"[^\"]*\"\\|[0-9][0-9]*\\),.*/\\1/p')\n  case \"$line\" in\n    *'\"initialize\"'*)\n      printf '{\"jsonrpc\":\"2.0\",\"id\":%s,\"result\":{\"protocolVersion\":1}}\\n' \"$id\"\n      ;;\n    *'\"session/new\"'*)\n      printf '{\"jsonrpc\":\"2.0\",\"id\":%s,\"result\":{\"sessionId\":\"acp-1\"}}\\n' \"$id\"\n      ;;\n    *'\"session/prompt\"'*)\n      prompt_id=\"$id\"\n      ;;\n    *'\"session/cancel\"'*)\n      if [ -n \"$prompt_id\" ]; then\n        sleep 0.2\n        printf '{\"jsonrpc\":\"2.0\",\"id\":%s,\"result\":{\"stopReason\":\"end_turn\"}}\\n' \"$prompt_id\"\n        prompt_id=''\n      fi\n      ;;\n  esac\ndone\n";
        let bin = write_fake_acp_script(dir.path(), script);
        let session = start_with_timeouts(
            test_acp_launch(&bin, None),
            "ses_late_reply",
            AcpTimeouts {
                ready: std::time::Duration::from_secs(3),
                quiesce: std::time::Duration::from_secs(2),
                send_quiesce_wait: std::time::Duration::from_millis(200),
            },
        )
        .await
        .unwrap();
        let mut events = session.events();
        session.send("hi", Vec::new()).await.unwrap();
        session.cancel().await.unwrap();
        session.cancel().await.unwrap();
        let first = tokio::time::timeout(std::time::Duration::from_millis(120), events.next())
            .await
            .expect("cancel must emit TurnFinished promptly")
            .unwrap();
        assert_eq!(
            first,
            HarnessEvent::TurnFinished {
                stop_reason: Some("cancelled".into()),
                usage: None,
            }
        );
        let second =
            tokio::time::timeout(std::time::Duration::from_millis(350), events.next()).await;
        assert!(
            second.is_err(),
            "late PromptRequest reply must be dropped, got {second:?}"
        );
        let _ = session.close().await;
    }

    #[tokio::test]
    async fn quiesce_deadline_closes_hung_session_and_send_rejects_while_in_flight() {
        let dir = tempfile::tempdir().unwrap();
        let script = "#!/bin/sh\nwhile IFS= read -r line; do\n  id=$(printf '%s' \"$line\" | sed -n 's/^{\"jsonrpc\":\"2.0\",\"id\":\\(\"[^\"]*\"\\|[0-9][0-9]*\\),.*/\\1/p')\n  case \"$line\" in\n    *'\"initialize\"'*)\n      printf '{\"jsonrpc\":\"2.0\",\"id\":%s,\"result\":{\"protocolVersion\":1}}\\n' \"$id\"\n      ;;\n    *'\"session/new\"'*)\n      printf '{\"jsonrpc\":\"2.0\",\"id\":%s,\"result\":{\"sessionId\":\"acp-hung\"}}\\n' \"$id\"\n      ;;\n    *'\"session/prompt\"'*)\n      while IFS= read -r _unused; do :; done\n      ;;\n  esac\ndone\n";
        let bin = write_fake_acp_script(dir.path(), script);
        let session = start_with_timeouts(
            test_acp_launch(&bin, None),
            "ses_hung_quiesce",
            AcpTimeouts {
                ready: std::time::Duration::from_secs(3),
                quiesce: std::time::Duration::from_millis(250),
                send_quiesce_wait: std::time::Duration::from_millis(80),
            },
        )
        .await
        .unwrap();
        let mut events = session.events();
        session.send("hi", Vec::new()).await.unwrap();
        session.cancel().await.unwrap();
        let first = tokio::time::timeout(std::time::Duration::from_millis(120), events.next())
            .await
            .expect("cancel must emit TurnFinished promptly")
            .unwrap();
        assert!(matches!(first, HarnessEvent::TurnFinished { .. }));
        let err = session
            .send("follow up", Vec::new())
            .await
            .expect_err("hung in-flight prompt must reject new send after send_quiesce_wait");
        assert!(matches!(err, HarnessError::Process(_)));
        let ended = tokio::time::timeout(std::time::Duration::from_secs(1), events.next())
            .await
            .expect("quiesce deadline must close the hung ACP driver");
        assert!(
            ended.is_none(),
            "expected stream close after quiesce, got {ended:?}"
        );
    }
}
