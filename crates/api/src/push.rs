//! Web Push: the alert while the app is closed. The page owns the in-app notice and its sound, so
//! the daemon sends a push only when no page reported that Session visible within [`GRACE`], which
//! wakes exactly one client instead of two.
mod reply;
use crate::AppState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ct_codecs::{Base64UrlSafeNoPadding, Encoder};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use web_push::{
    request_builder::build_request, ContentEncoding, SubscriptionInfo, VapidSignatureBuilder,
    WebPushError, WebPushMessageBuilder,
};
use wick_core::events::{EventKind, SessionEvent};

/// How long a page's heartbeat stands for that page being open.
pub const GRACE: Duration = Duration::from_secs(30);
const VAPID_FILE: &str = "push-vapid.json";
const SUBSCRIPTIONS_FILE: &str = "push-subscriptions.json";
const CONTACT: &str = "mailto:wick@localhost";
const PUSH_TIMEOUT: Duration = Duration::from_secs(10);

/// The server's VAPID public key, the one `pushManager.subscribe` needs.
#[derive(Serialize, utoipa::ToSchema)]
#[schema(as = PushKey)]
pub struct PushKey {
    pub key: String,
}

/// One browser's push subscription, exactly as `pushManager.subscribe` reports it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, utoipa::ToSchema)]
#[schema(as = PushSubscription)]
pub struct Subscription {
    pub endpoint: String,
    pub p256dh: String,
    pub auth: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct VapidKeys {
    private: String,
    public: String,
}

#[cfg(test)]
type RecordedPush = (String, String, String, Option<String>);

/// Subscriptions and visibility stamps. A browser subscribes once; the daemon keeps the keypair.
pub struct Push {
    root: PathBuf,
    keys: VapidKeys,
    subscriptions: Mutex<Vec<Subscription>>,
    visible: Mutex<HashMap<String, Instant>>,
    http: reqwest::Client,
    #[cfg(test)]
    sends: std::sync::atomic::AtomicUsize,
    #[cfg(test)]
    sent: Mutex<Vec<RecordedPush>>,
}
impl Push {
    /// Reads the keypair and the subscriptions from the data root, creating the keypair once.
    pub fn load(root: &Path) -> Push {
        let keys = read_keys(root).unwrap_or_else(|error| {
            tracing::warn!(%error, "push keypair unreadable; generating one");
            generate_keys(root)
        });
        Push {
            root: root.to_path_buf(),
            keys,
            subscriptions: Mutex::new(read_subscriptions(root)),
            visible: Mutex::new(HashMap::new()),
            http: reqwest::Client::builder()
                .timeout(PUSH_TIMEOUT)
                .build()
                .unwrap_or_default(),
            #[cfg(test)]
            sends: std::sync::atomic::AtomicUsize::new(0),
            #[cfg(test)]
            sent: Mutex::new(Vec::new()),
        }
    }

    pub fn public_key(&self) -> &str {
        &self.keys.public
    }

    pub fn seen(&self, session_id: &str) {
        self.seen_at(session_id, Instant::now());
    }

    fn seen_at(&self, session_id: &str, now: Instant) {
        if let Ok(mut visible) = self.visible.lock() {
            visible.insert(session_id.to_string(), now);
        }
    }

    /// No page held this Session within [`GRACE`], so an alert has to come from the push service.
    pub fn hidden(&self, session_id: &str) -> bool {
        self.hidden_at(session_id, Instant::now())
    }

    fn hidden_at(&self, session_id: &str, now: Instant) -> bool {
        let Ok(visible) = self.visible.lock() else {
            return true;
        };
        visible
            .get(session_id)
            .is_none_or(|seen| now.duration_since(*seen) >= GRACE)
    }

    pub fn subscribe(&self, subscription: Subscription) {
        if let Ok(mut subscriptions) = self.subscriptions.lock() {
            subscriptions.retain(|held| held.endpoint != subscription.endpoint);
            subscriptions.push(subscription);
            write_subscriptions(&self.root, &subscriptions);
        }
    }

    pub fn unsubscribe(&self, endpoint: &str) {
        if let Ok(mut subscriptions) = self.subscriptions.lock() {
            subscriptions.retain(|held| held.endpoint != endpoint);
            write_subscriptions(&self.root, &subscriptions);
        }
    }

    pub fn subscribers(&self) -> usize {
        self.subscriptions
            .lock()
            .map(|held| held.len())
            .unwrap_or(0)
    }

    pub async fn send(&self, title: &str, body: &str, url: &str, app_id: Option<&str>) {
        #[cfg(test)]
        {
            self.sends
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if let Ok(mut sent) = self.sent.lock() {
                sent.push((
                    title.to_string(),
                    body.to_string(),
                    url.to_string(),
                    app_id.map(str::to_string),
                ));
            }
        }
        let payload = payload(title, body, url, app_id);
        let held = self
            .subscriptions
            .lock()
            .map(|subscriptions| subscriptions.clone())
            .unwrap_or_default();
        for subscription in held {
            self.deliver(&subscription, payload.as_bytes()).await;
        }
    }

    /// One message to one browser: a gone endpoint is forgotten here, so `send` stays a flat loop.
    async fn deliver(&self, subscription: &Subscription, payload: &[u8]) {
        match self.send_one(subscription, payload).await {
            Ok(()) => {}
            Err(Outcome::Gone) => self.forget(subscription),
            Err(Outcome::Failed(error)) => tracing::warn!(%error, "push failed"),
        }
    }

    fn forget(&self, subscription: &Subscription) {
        tracing::info!(endpoint = %subscription.endpoint, "push subscription is gone");
        self.unsubscribe(&subscription.endpoint);
    }

    async fn send_one(&self, subscription: &Subscription, payload: &[u8]) -> Result<(), Outcome> {
        let info = SubscriptionInfo::new(
            subscription.endpoint.clone(),
            subscription.p256dh.clone(),
            subscription.auth.clone(),
        );
        let failed = |error: WebPushError| Outcome::Failed(error.to_string());
        let mut signature = VapidSignatureBuilder::from_base64_no_sub(&self.keys.private)
            .map_err(failed)?
            .add_sub_info(&info);
        signature.add_claim("sub", CONTACT);
        let mut builder = WebPushMessageBuilder::new(&info);
        builder.set_payload(ContentEncoding::Aes128Gcm, payload);
        builder.set_ttl(600);
        builder.set_vapid_signature(signature.build().map_err(failed)?);
        let request = build_request::<Vec<u8>>(builder.build().map_err(failed)?);
        let mut outgoing = self
            .http
            .request(reqwest::Method::POST, request.uri().to_string());
        for (name, value) in request.headers() {
            outgoing = outgoing.header(name.as_str(), value.as_bytes());
        }
        let response = outgoing
            .body(request.into_body())
            .send()
            .await
            .map_err(|error| Outcome::Failed(error.to_string()))?;
        if matches!(response.status().as_u16(), 404 | 410) {
            return Err(Outcome::Gone);
        }
        if !response.status().is_success() {
            return Err(Outcome::Failed(format!(
                "push service {}",
                response.status()
            )));
        }
        Ok(())
    }
}

enum Outcome {
    Gone,
    Failed(String),
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/push/key", get(public_key))
        .route("/api/push/subscribe", post(subscribe))
        .route("/api/push/unsubscribe", post(unsubscribe))
        .route("/api/push/visible", post(visible))
        .route("/api/push/test", post(test))
}

/// The server's VAPID public key, the one `pushManager.subscribe` needs.
#[utoipa::path(
    get,
    path = "/api/push/key",
    responses((status = 200, description = "The public key", body = PushKey))
)]
pub async fn public_key(State(state): State<AppState>) -> Json<PushKey> {
    Json(PushKey {
        key: state.push.public_key().to_owned(),
    })
}

/// Stores a browser's subscription; an empty field is refused.
#[utoipa::path(
    post,
    path = "/api/push/subscribe",
    request_body = Subscription,
    responses(
        (status = 204, description = "Stored"),
        (status = 400, description = "A subscription field is empty")
    )
)]
pub async fn subscribe(
    State(state): State<AppState>,
    Json(subscription): Json<Subscription>,
) -> StatusCode {
    if subscription.endpoint.is_empty()
        || subscription.p256dh.is_empty()
        || subscription.auth.is_empty()
    {
        return StatusCode::BAD_REQUEST;
    }
    state.push.subscribe(subscription);
    StatusCode::NO_CONTENT
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[schema(as = PushEndpoint)]
pub struct Endpoint {
    pub endpoint: String,
}

/// Forgets the subscription for this endpoint.
#[utoipa::path(
    post,
    path = "/api/push/unsubscribe",
    request_body = Endpoint,
    responses((status = 204, description = "Forgotten"))
)]
pub async fn unsubscribe(State(state): State<AppState>, Json(body): Json<Endpoint>) -> StatusCode {
    state.push.unsubscribe(&body.endpoint);
    StatusCode::NO_CONTENT
}

#[derive(Debug, Deserialize, utoipa::ToSchema)]
#[schema(as = PushVisibleRequest)]
pub struct Seen {
    #[serde(rename = "sessionId")]
    pub session_id: String,
}

/// Stamps the Session visible, so no push goes out for it.
#[utoipa::path(
    post,
    path = "/api/push/visible",
    request_body = Seen,
    responses((status = 204, description = "Visible"))
)]
pub async fn visible(State(state): State<AppState>, Json(body): Json<Seen>) -> StatusCode {
    state.push.seen(&body.session_id);
    StatusCode::NO_CONTENT
}

/// Sends a test alert to every subscribed browser.
#[utoipa::path(
    post,
    path = "/api/push/test",
    responses((status = 204, description = "Sent"))
)]
pub async fn test(State(state): State<AppState>) -> StatusCode {
    state
        .push
        .send("Wick", "Notifications work.", "/", None)
        .await;
    StatusCode::NO_CONTENT
}

fn read_keys(root: &Path) -> Result<VapidKeys, String> {
    let text = std::fs::read_to_string(root.join(VAPID_FILE)).map_err(|error| error.to_string())?;
    serde_json::from_str(&text).map_err(|error| error.to_string())
}

fn generate_keys(root: &Path) -> VapidKeys {
    let pair = jwt_simple::algorithms::ES256KeyPair::generate();
    let Ok(private) = Base64UrlSafeNoPadding::encode_to_string(pair.to_bytes()) else {
        return VapidKeys::default();
    };
    let public = VapidSignatureBuilder::from_base64_no_sub(&private)
        .ok()
        .and_then(|builder| Base64UrlSafeNoPadding::encode_to_string(builder.get_public_key()).ok())
        .unwrap_or_default();
    let keys = VapidKeys { private, public };
    if let Ok(text) = serde_json::to_string(&keys) {
        if let Err(error) = std::fs::write(root.join(VAPID_FILE), text) {
            tracing::warn!(%error, "push keypair not saved");
        }
    }
    keys
}

fn read_subscriptions(root: &Path) -> Vec<Subscription> {
    std::fs::read_to_string(root.join(SUBSCRIPTIONS_FILE))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn write_subscriptions(root: &Path, subscriptions: &[Subscription]) {
    let Ok(text) = serde_json::to_string(subscriptions) else {
        return;
    };
    if let Err(error) = std::fs::write(root.join(SUBSCRIPTIONS_FILE), text) {
        tracing::warn!(%error, "push subscriptions not saved");
    }
}
/// Routes top-level Session reply notices, question/error floors, and the per-Session guard to subscribed browsers.
pub fn watch(state: AppState) {
    let mut events = state.event_bus.subscribe();
    tokio::spawn(async move {
        let mut watcher = Watcher::new();
        watcher.seed_existing(&state).await;
        loop {
            let next_wake = watcher.next_deadline();
            tokio::select! {
                recv = events.recv() => match recv {
                    Ok(event) => {
                        watcher.on_event_at(&state, &event, Instant::now()).await;
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                        watcher.resync_at(&state, Instant::now()).await;
                    }
                    Err(_) => break,
                },
                () = async {
                    if let Some(deadline) = next_wake {
                        tokio::time::sleep_until(tokio::time::Instant::from_std(deadline)).await;
                    } else {
                        std::future::pending::<()>().await;
                    }
                } => {
                    watcher.flush_at(&state, Instant::now()).await;
                }
            }
        }
    });
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    #[default]
    Idle,
    Active,
    Suppressed,
}

#[derive(Debug, Default)]
struct TurnState {
    phase: Phase,
    last_prompt_seq: Option<u64>,
}

struct Watcher {
    window: Duration,
    last_seq: HashMap<String, u64>,
    turns: HashMap<String, TurnState>,
    guards: HashMap<String, reply::GuardState>,
    stale: HashSet<String>,
}

impl Watcher {
    fn new() -> Self {
        Self::with_window(reply::GUARD_WINDOW)
    }

    fn with_window(window: Duration) -> Self {
        Self {
            window,
            last_seq: HashMap::new(),
            turns: HashMap::new(),
            guards: HashMap::new(),
            stale: HashSet::new(),
        }
    }

    async fn seed_existing(&mut self, state: &AppState) {
        for meta in state.sessions.list(None).await {
            if meta.reviewer.is_some() || meta.state == store::SessionState::Archived {
                continue;
            }
            if let Ok(log) = state.get_event_log(&meta.id).await {
                self.last_seq.insert(meta.id, log.last_seq().await);
            } else {
                self.stale.insert(meta.id);
            }
        }
    }

    fn next_deadline(&self) -> Option<Instant> {
        self.guards
            .values()
            .filter_map(reply::GuardState::next_deadline)
            .min()
    }

    async fn on_event_at(&mut self, state: &AppState, event: &SessionEvent, now: Instant) {
        if event.seq != 0 && !event.session_id.is_empty() && self.stale.contains(&event.session_id)
        {
            let _ = self.replay_session(state, &event.session_id, now).await;
        }
        self.handle_event_at(state, event, now).await;
        self.flush_at(state, now).await;
    }

    async fn resync_at(&mut self, state: &AppState, now: Instant) {
        for meta in state.sessions.list(None).await {
            if meta.reviewer.is_some() || meta.state == store::SessionState::Archived {
                continue;
            }
            let _ = self.replay_session(state, &meta.id, now).await;
        }
        self.flush_at(state, now).await;
    }

    async fn replay_session(&mut self, state: &AppState, session_id: &str, now: Instant) -> bool {
        let Some(meta) = state.sessions.get(session_id).await else {
            self.stale.remove(session_id);
            return true;
        };
        if meta.reviewer.is_some() || meta.state == store::SessionState::Archived {
            self.stale.remove(session_id);
            return true;
        }
        let after = self.last_seq.get(session_id).copied();
        let Ok(log) = state.get_event_log(session_id).await else {
            self.stale.insert(session_id.to_string());
            return false;
        };
        let Ok(events) = log.replay(after).await else {
            self.stale.insert(session_id.to_string());
            return false;
        };
        self.stale.remove(session_id);
        for ev in &events {
            self.handle_event_at(state, ev, now).await;
        }
        true
    }

    async fn handle_event_at(&mut self, state: &AppState, event: &SessionEvent, now: Instant) {
        if event.seq == 0 || event.session_id.is_empty() {
            return;
        }
        if self
            .last_seq
            .get(&event.session_id)
            .is_some_and(|&prev| event.seq <= prev)
        {
            return;
        }
        let Some(meta) = state.sessions.get(&event.session_id).await else {
            return;
        };
        if meta.reviewer.is_some() {
            self.last_seq.insert(event.session_id.clone(), event.seq);
            return;
        }

        match &event.kind {
            EventKind::Prompt => {
                let turn = self.turns.entry(event.session_id.clone()).or_default();
                turn.phase = Phase::Active;
                turn.last_prompt_seq = Some(event.seq);
                self.last_seq.insert(event.session_id.clone(), event.seq);
            }
            EventKind::Status => self.handle_status_event(state, &meta, event, now).await,
            EventKind::Error => self.handle_error_event(state, &meta, event, now).await,
            _ => {
                self.last_seq.insert(event.session_id.clone(), event.seq);
            }
        }
    }

    async fn handle_status_event(
        &mut self,
        state: &AppState,
        meta: &store::SessionMeta,
        event: &SessionEvent,
        now: Instant,
    ) {
        match event.data["state"].as_str() {
            Some("working") => {
                self.turns
                    .entry(event.session_id.clone())
                    .or_default()
                    .phase = Phase::Active;
                self.last_seq.insert(event.session_id.clone(), event.seq);
            }
            Some("cancelled") => {
                self.turns
                    .entry(event.session_id.clone())
                    .or_default()
                    .phase = Phase::Suppressed;
                self.last_seq.insert(event.session_id.clone(), event.seq);
            }
            Some("idle") => self.handle_idle_status(state, meta, event, now).await,
            _ => {
                self.last_seq.insert(event.session_id.clone(), event.seq);
            }
        }
    }

    async fn handle_idle_status(
        &mut self,
        state: &AppState,
        meta: &store::SessionMeta,
        event: &SessionEvent,
        now: Instant,
    ) {
        let reason = event.data["stopReason"].as_str();
        if matches!(reason, Some("refusal" | "cancelled")) {
            self.turns
                .entry(event.session_id.clone())
                .or_default()
                .phase = Phase::Idle;
            self.last_seq.insert(event.session_id.clone(), event.seq);
            return;
        }
        let (was_active, hint_prompt_seq) = {
            let turn = self.turns.entry(event.session_id.clone()).or_default();
            (turn.phase == Phase::Active, turn.last_prompt_seq)
        };
        if !was_active || meta.state == store::SessionState::Archived {
            if let Some(turn) = self.turns.get_mut(&event.session_id) {
                turn.phase = Phase::Idle;
            }
            self.last_seq.insert(event.session_id.clone(), event.seq);
            return;
        }
        match read_turn_reply(state, &event.session_id, event.seq, hint_prompt_seq).await {
            Err(()) => {
                self.stale.insert(event.session_id.clone());
            }
            Ok(maybe_reply) => {
                self.stale.remove(&event.session_id);
                if let Some(turn) = self.turns.get_mut(&event.session_id) {
                    turn.phase = Phase::Idle;
                }
                self.last_seq.insert(event.session_id.clone(), event.seq);
                if let Some(reply) = maybe_reply {
                    if let Some(alert) = reply::idle_alert(&meta.title, &reply) {
                        self.deliver_or_queue(state, meta, alert, now).await;
                    }
                }
            }
        }
    }

    async fn handle_error_event(
        &mut self,
        state: &AppState,
        meta: &store::SessionMeta,
        event: &SessionEvent,
        now: Instant,
    ) {
        let is_terminal = event.data["terminal"].as_bool() == Some(true);
        let should_alert = {
            let turn = self.turns.entry(event.session_id.clone()).or_default();
            let active = turn.phase == Phase::Active;
            if is_terminal {
                turn.phase = Phase::Suppressed;
            }
            is_terminal && active
        };
        self.last_seq.insert(event.session_id.clone(), event.seq);
        if should_alert {
            let message = event.data["message"].as_str().unwrap_or_default();
            let alert = reply::error_floor_alert(&meta.title, message);
            self.deliver_or_queue(state, meta, alert, now).await;
        }
    }

    async fn deliver_or_queue(
        &mut self,
        state: &AppState,
        meta: &store::SessionMeta,
        alert: reply::Alert,
        now: Instant,
    ) {
        if !state.plugins.is_enabled("plugin.push").await || !state.push.hidden_at(&meta.id, now) {
            if let Some(guard) = self.guards.get_mut(&meta.id) {
                guard.drop_pending();
            }
            return;
        }
        let window = self.window;
        let guard = self
            .guards
            .entry(meta.id.clone())
            .or_insert_with(|| reply::GuardState::with_window(window));
        if let reply::GuardOffer::Send(out) = guard.offer(alert, now) {
            send_session_alert(state, meta, &out).await;
        }
    }

    async fn flush_at(&mut self, state: &AppState, now: Instant) {
        let pending_ids: Vec<String> = self
            .guards
            .iter()
            .filter(|(_, guard)| guard.has_pending())
            .map(|(id, _)| id.clone())
            .collect();
        for id in pending_ids {
            let due = self
                .guards
                .get(&id)
                .and_then(reply::GuardState::next_deadline)
                .is_none_or(|deadline| now >= deadline);
            if !due {
                continue;
            }
            let Some(meta) = state.sessions.get(&id).await else {
                if let Some(guard) = self.guards.get_mut(&id) {
                    guard.drop_pending();
                }
                continue;
            };
            if meta.state == store::SessionState::Archived
                || !state.plugins.is_enabled("plugin.push").await
                || !state.push.hidden_at(&id, now)
            {
                if let Some(guard) = self.guards.get_mut(&id) {
                    guard.drop_pending();
                }
                continue;
            }
            let flushed = self
                .guards
                .get_mut(&id)
                .map(|guard| guard.flush(now))
                .unwrap_or(reply::GuardFlush::Empty);
            if let reply::GuardFlush::Send(out) = flushed {
                send_session_alert(state, &meta, &out).await;
            }
        }
    }
}

async fn read_turn_reply(
    state: &AppState,
    session_id: &str,
    idle_seq: u64,
    hint_prompt_seq: Option<u64>,
) -> Result<Option<String>, ()> {
    let log = state.get_event_log(session_id).await.map_err(|_| ())?;
    let after = hint_prompt_seq.map(|seq| seq.saturating_sub(1));
    let events = log.replay(after).await.map_err(|_| ())?;
    let prompt_seq = events
        .iter()
        .rev()
        .find(|ev| ev.seq < idle_seq && ev.kind == EventKind::Prompt)
        .map(|ev| ev.seq);
    let Some(prompt_seq) = prompt_seq else {
        return Ok(None);
    };
    let mut text = String::new();
    for ev in events {
        if ev.seq > prompt_seq && ev.seq < idle_seq && ev.kind == EventKind::AssistantChunk {
            if let Some(chunk) = ev.data["text"].as_str() {
                text.push_str(chunk);
            }
        }
    }
    Ok(Some(text))
}

async fn send_session_alert(state: &AppState, meta: &store::SessionMeta, alert: &reply::Alert) {
    let url = format!("/p/{}/s/{}", meta.project_id, meta.id);
    let app_id = match state.projects.get(&meta.project_id).await {
        Some(project) if project.kind == store::ProjectKind::App => project.app_plugin_id,
        _ => None,
    };
    state
        .push
        .send(&alert.title, &alert.body, &url, app_id.as_deref())
        .await;
}

fn payload(title: &str, body: &str, url: &str, app_id: Option<&str>) -> String {
    let mut payload = serde_json::json!({
        "title": title,
        "body": body,
        "url": url,
        "projectKind": if app_id.is_some() { "app" } else { "project" },
    });
    if let Some(app_id) = app_id {
        payload["appId"] = app_id.into();
    }
    payload.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::{
        ExternalProxyTarget, PluginApiError, PluginController, PluginStatusDto, PluginUpdateRequest,
    };
    use async_trait::async_trait;
    use ct_codecs::Decoder;
    use std::sync::Arc;
    use store::sessions::ReviewerAssignment;
    use store::{DataRoot, ProjectsStore, SessionMeta, SessionState, SessionsStore};
    use wick_core::events::EventBus;

    struct Toggle(bool);

    #[async_trait]
    impl PluginController for Toggle {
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
        async fn is_enabled(&self, _id: &str) -> bool {
            self.0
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
        fn authenticate_plugin_token(
            &self,
            _token: &str,
        ) -> Option<crate::plugins::PluginIdentity> {
            None
        }
    }

    impl Push {
        fn sends(&self) -> usize {
            self.sends.load(std::sync::atomic::Ordering::Relaxed)
        }

        fn sent_items(&self) -> Vec<RecordedPush> {
            self.sent.lock().map(|g| g.clone()).unwrap_or_default()
        }
    }

    fn push() -> (tempfile::TempDir, Push) {
        let dir = tempfile::tempdir().unwrap();
        let push = Push::load(dir.path());
        (dir, push)
    }

    async fn test_state(enabled: bool) -> (tempfile::TempDir, AppState) {
        let dir = tempfile::tempdir().unwrap();
        let root = DataRoot::new(dir.path());
        let projects = ProjectsStore::load(root.projects_file()).await.unwrap();
        let sessions = SessionsStore::load(root.clone()).await.unwrap();
        sessions
            .insert(SessionMeta {
                id: "s".into(),
                project_id: "p".into(),
                title: "Session Title".into(),
                ..Default::default()
            })
            .await
            .unwrap();
        let state = AppState::new(root, projects, sessions, Arc::new(EventBus::default()))
            .with_plugins(Arc::new(Toggle(enabled)));
        (dir, state)
    }

    async fn append_event(
        state: &AppState,
        session_id: &str,
        kind: EventKind,
        data: serde_json::Value,
    ) -> SessionEvent {
        let log = state.get_event_log(session_id).await.unwrap();
        log.append(SessionEvent {
            v: 1,
            seq: 0,
            session_id: session_id.into(),
            kind,
            at: 0,
            data,
        })
        .await
        .unwrap()
    }

    #[test]
    fn a_page_seen_within_the_grace_window_suppresses_the_push() {
        let (_dir, push) = push();
        let now = Instant::now();
        push.seen_at("session", now);
        assert!(!push.hidden_at("session", now + Duration::from_secs(10)));
        assert!(push.hidden_at("session", now + GRACE));
        assert!(push.hidden_at("other", now));
    }

    #[test]
    fn the_keypair_survives_a_restart_and_names_a_usable_public_key() {
        let (dir, first) = push();
        let public = first.public_key().to_string();
        let bytes = Base64UrlSafeNoPadding::decode_to_vec(&public, None).unwrap();
        assert_eq!(bytes.len(), 65);
        assert_eq!(Push::load(dir.path()).public_key(), public);
    }

    #[test]
    fn a_subscription_is_stored_once_and_removed_by_its_endpoint() {
        let (dir, push) = push();
        let one = Subscription {
            endpoint: "https://push.example/1".into(),
            p256dh: "key".into(),
            auth: "secret".into(),
        };
        push.subscribe(one.clone());
        push.subscribe(one.clone());
        assert_eq!(push.subscribers(), 1);
        assert_eq!(Push::load(dir.path()).subscribers(), 1);
        push.unsubscribe(&one.endpoint);
        assert_eq!(push.subscribers(), 0);
        assert_eq!(Push::load(dir.path()).subscribers(), 0);
    }

    #[test]
    fn payload_marks_app_sessions_and_nothing_else() {
        let project: serde_json::Value =
            serde_json::from_str(&payload("t", "b", "/u", None)).unwrap();
        assert_eq!(project["projectKind"], "project");
        assert!(project.get("appId").is_none());
        let app: serde_json::Value =
            serde_json::from_str(&payload("t", "b", "/u", Some("notes"))).unwrap();
        assert_eq!(app["projectKind"], "app");
        assert_eq!(app["appId"], "notes");
        assert_eq!(app["url"], "/u");
    }

    #[tokio::test]
    async fn seq0_and_empty_session_events_are_ignored() {
        let (_dir, state) = test_state(true).await;
        let mut watcher = Watcher::new();
        let now = Instant::now();
        let seq0 = SessionEvent {
            v: 1,
            seq: 0,
            session_id: "s".into(),
            kind: EventKind::Error,
            at: 0,
            data: serde_json::json!({"message": "raw", "terminal": true}),
        };
        let empty_sid = SessionEvent {
            v: 1,
            seq: 1,
            session_id: String::new(),
            kind: EventKind::Error,
            at: 0,
            data: serde_json::json!({"message": "raw", "terminal": true}),
        };
        watcher.on_event_at(&state, &seq0, now).await;
        watcher.on_event_at(&state, &empty_sid, now).await;
        assert_eq!(state.push.sends(), 0);
    }

    #[tokio::test]
    async fn persisted_prompt_and_chunks_extract_only_last_turn_and_notify_beats_floor() {
        let (_dir, state) = test_state(true).await;
        let mut watcher = Watcher::new();
        let t0 = Instant::now();

        let p1 = append_event(
            &state,
            "s",
            EventKind::Prompt,
            serde_json::json!({"text": "turn 1"}),
        )
        .await;
        let _c1 = append_event(
            &state,
            "s",
            EventKind::AssistantChunk,
            serde_json::json!({"text": "Proceed?\n\n```openui\nroot = Notify(\"T1\", \"B1\")\n```"}),
        )
        .await;
        let i1 = append_event(
            &state,
            "s",
            EventKind::Status,
            serde_json::json!({"state": "idle"}),
        )
        .await;
        watcher.on_event_at(&state, &p1, t0).await;
        watcher.on_event_at(&state, &i1, t0).await;
        assert_eq!(state.push.sends(), 1);
        assert_eq!(
            state.push.sent_items()[0],
            ("T1".into(), "B1".into(), "/p/p/s/s".into(), None)
        );

        let p2 = append_event(
            &state,
            "s",
            EventKind::Prompt,
            serde_json::json!({"text": "turn 2"}),
        )
        .await;
        let _c2 = append_event(
            &state,
            "s",
            EventKind::AssistantChunk,
            serde_json::json!({"text": "All finished cleanly."}),
        )
        .await;
        let i2 = append_event(
            &state,
            "s",
            EventKind::Status,
            serde_json::json!({"state": "idle"}),
        )
        .await;
        watcher
            .on_event_at(&state, &p2, t0 + Duration::from_secs(700))
            .await;
        watcher
            .on_event_at(&state, &i2, t0 + Duration::from_secs(700))
            .await;
        assert_eq!(state.push.sends(), 1);
    }

    #[tokio::test]
    async fn refusal_cancelled_idle_and_status_cancelled_never_notify() {
        let (_dir, state) = test_state(true).await;
        let mut watcher = Watcher::new();
        let t0 = Instant::now();

        for (i, stop_reason) in ["refusal", "cancelled"].into_iter().enumerate() {
            let p = append_event(
                &state,
                "s",
                EventKind::Prompt,
                serde_json::json!({"text": "q"}),
            )
            .await;
            let _c = append_event(
                &state,
                "s",
                EventKind::AssistantChunk,
                serde_json::json!({"text": "Would you like to retry?"}),
            )
            .await;
            let idle = append_event(
                &state,
                "s",
                EventKind::Status,
                serde_json::json!({"state": "idle", "stopReason": stop_reason}),
            )
            .await;
            let now = t0 + Duration::from_secs((i as u64 + 1) * 700);
            watcher.on_event_at(&state, &p, now).await;
            watcher.on_event_at(&state, &idle, now).await;
        }

        let p3 = append_event(
            &state,
            "s",
            EventKind::Prompt,
            serde_json::json!({"text": "q"}),
        )
        .await;
        let _c3 = append_event(
            &state,
            "s",
            EventKind::AssistantChunk,
            serde_json::json!({"text": "Should I?"}),
        )
        .await;
        let cancelled = append_event(
            &state,
            "s",
            EventKind::Status,
            serde_json::json!({"state": "cancelled"}),
        )
        .await;
        let idle3 = append_event(
            &state,
            "s",
            EventKind::Status,
            serde_json::json!({"state": "idle"}),
        )
        .await;
        watcher
            .on_event_at(&state, &p3, t0 + Duration::from_secs(2100))
            .await;
        watcher
            .on_event_at(&state, &cancelled, t0 + Duration::from_secs(2100))
            .await;
        watcher
            .on_event_at(&state, &idle3, t0 + Duration::from_secs(2100))
            .await;
        assert_eq!(state.push.sends(), 0);
    }

    #[tokio::test]
    async fn terminal_error_pushes_once_while_non_terminal_and_duplicates_do_not() {
        let (_dir, state) = test_state(true).await;
        let mut watcher = Watcher::new();
        let t0 = Instant::now();

        let p1 = append_event(
            &state,
            "s",
            EventKind::Prompt,
            serde_json::json!({"text": "go"}),
        )
        .await;
        let non_term = append_event(
            &state,
            "s",
            EventKind::Error,
            serde_json::json!({"message": "warn", "terminal": false, "source": "event-log"}),
        )
        .await;
        let term1 = append_event(
            &state,
            "s",
            EventKind::Error,
            serde_json::json!({"message": "first failure", "terminal": true, "source": "harness"}),
        )
        .await;
        let term2 = append_event(
            &state,
            "s",
            EventKind::Error,
            serde_json::json!({"message": "runner failure", "terminal": true, "source": "runner"}),
        )
        .await;
        let _c = append_event(
            &state,
            "s",
            EventKind::AssistantChunk,
            serde_json::json!({"text": "Should not question-floor?"}),
        )
        .await;
        let idle = append_event(
            &state,
            "s",
            EventKind::Status,
            serde_json::json!({"state": "idle"}),
        )
        .await;

        watcher.on_event_at(&state, &p1, t0).await;
        watcher.on_event_at(&state, &non_term, t0).await;
        assert_eq!(state.push.sends(), 0);
        watcher.on_event_at(&state, &term1, t0).await;
        watcher.on_event_at(&state, &term2, t0).await;
        watcher.on_event_at(&state, &idle, t0).await;
        assert_eq!(state.push.sends(), 1);
        assert_eq!(state.push.sent_items()[0].1, "first failure");
    }

    #[tokio::test]
    async fn subagent_and_reviewer_sessions_never_notify() {
        let (_dir, state) = test_state(true).await;
        state
            .sessions
            .insert(SessionMeta {
                id: "sub".into(),
                project_id: "p".into(),
                title: "Worker".into(),
                reviewer: Some(ReviewerAssignment {
                    parent_id: "s".into(),
                    role: "worker".into(),
                    ticket_path: String::new(),
                    starting_point: String::new(),
                    tier: None,
                    persona: None,
                }),
                ..Default::default()
            })
            .await
            .unwrap();
        let mut watcher = Watcher::new();
        let t0 = Instant::now();
        let p = append_event(
            &state,
            "sub",
            EventKind::Prompt,
            serde_json::json!({"text": "go"}),
        )
        .await;
        let _c = append_event(
            &state,
            "sub",
            EventKind::AssistantChunk,
            serde_json::json!({"text": "```openui\nroot = Notify(\"Sub\", \"Should not fire\")\n```"}),
        )
        .await;
        let idle = append_event(
            &state,
            "sub",
            EventKind::Status,
            serde_json::json!({"state": "idle"}),
        )
        .await;
        watcher.on_event_at(&state, &p, t0).await;
        watcher.on_event_at(&state, &idle, t0).await;
        assert_eq!(state.push.sends(), 0);
    }

    #[tokio::test]
    async fn disabled_plugin_and_visible_session_drop_without_updating_guard() {
        let (_dir, mut state) = test_state(false).await;
        let mut watcher = Watcher::new();
        let t0 = Instant::now();
        let p1 = append_event(
            &state,
            "s",
            EventKind::Prompt,
            serde_json::json!({"text": "1"}),
        )
        .await;
        let err1 = append_event(
            &state,
            "s",
            EventKind::Error,
            serde_json::json!({"message": "dropped disabled", "terminal": true}),
        )
        .await;
        watcher.on_event_at(&state, &p1, t0).await;
        watcher.on_event_at(&state, &err1, t0).await;
        assert_eq!(state.push.sends(), 0);

        state.plugins = Arc::new(Toggle(true));
        state.push.seen_at("s", t0 + Duration::from_secs(5));
        let p2 = append_event(
            &state,
            "s",
            EventKind::Prompt,
            serde_json::json!({"text": "2"}),
        )
        .await;
        let err2 = append_event(
            &state,
            "s",
            EventKind::Error,
            serde_json::json!({"message": "dropped visible", "terminal": true}),
        )
        .await;
        watcher
            .on_event_at(&state, &p2, t0 + Duration::from_secs(10))
            .await;
        watcher
            .on_event_at(&state, &err2, t0 + Duration::from_secs(10))
            .await;
        assert_eq!(state.push.sends(), 0);

        let p3 = append_event(
            &state,
            "s",
            EventKind::Prompt,
            serde_json::json!({"text": "3"}),
        )
        .await;
        let err3 = append_event(
            &state,
            "s",
            EventKind::Error,
            serde_json::json!({"message": "delivered immediately", "terminal": true}),
        )
        .await;
        let hidden_now = t0 + Duration::from_secs(10) + GRACE;
        watcher.on_event_at(&state, &p3, hidden_now).await;
        watcher.on_event_at(&state, &err3, hidden_now).await;
        assert_eq!(state.push.sends(), 1);
        assert_eq!(state.push.sent_items()[0].1, "delivered immediately");
    }

    #[tokio::test]
    async fn lag_resync_replays_once_without_duplicates_and_skips_archived_sessions() {
        let (_dir, state) = test_state(true).await;
        state
            .sessions
            .insert(SessionMeta {
                id: "arch".into(),
                project_id: "p".into(),
                title: "Archived".into(),
                state: SessionState::Archived,
                ..Default::default()
            })
            .await
            .unwrap();
        let mut watcher = Watcher::new();
        watcher.seed_existing(&state).await;
        let t0 = Instant::now();

        let _p1 = append_event(
            &state,
            "s",
            EventKind::Prompt,
            serde_json::json!({"text": "1"}),
        )
        .await;
        let _c1 = append_event(
            &state,
            "s",
            EventKind::AssistantChunk,
            serde_json::json!({"text": "Need input?"}),
        )
        .await;
        let _i1 = append_event(
            &state,
            "s",
            EventKind::Status,
            serde_json::json!({"state": "idle"}),
        )
        .await;

        watcher.resync_at(&state, t0).await;
        watcher
            .resync_at(&state, t0 + Duration::from_secs(700))
            .await;
        assert_eq!(state.push.sends(), 1);
        assert_eq!(state.push.sent_items()[0].1, reply::QUESTION_BODY);
    }

    #[tokio::test]
    async fn event_log_failure_marks_stale_and_recovers_on_subsequent_event() {
        let (_dir, state) = test_state(true).await;
        let mut watcher = Watcher::new();
        let t0 = Instant::now();

        let p = append_event(
            &state,
            "s",
            EventKind::Prompt,
            serde_json::json!({"text": "go"}),
        )
        .await;
        watcher.on_event_at(&state, &p, t0).await;

        let events_dir = state.data_root.session_events_dir("s");
        let backup = events_dir.with_extension("bak");
        state.event_logs.write().await.remove("s");
        std::fs::rename(&events_dir, &backup).unwrap();
        std::fs::write(&events_dir, b"not-a-dir").unwrap();

        let idle_bad = SessionEvent {
            v: 1,
            seq: 2,
            session_id: "s".into(),
            kind: EventKind::Status,
            at: 0,
            data: serde_json::json!({"state": "idle"}),
        };
        watcher.on_event_at(&state, &idle_bad, t0).await;
        assert_eq!(state.push.sends(), 0);
        assert!(watcher.stale.contains("s"));

        std::fs::remove_file(&events_dir).unwrap();
        std::fs::rename(&backup, &events_dir).unwrap();
        let _c = append_event(
            &state,
            "s",
            EventKind::AssistantChunk,
            serde_json::json!({"text": "Ready?"}),
        )
        .await;
        let _idle = append_event(
            &state,
            "s",
            EventKind::Status,
            serde_json::json!({"state": "idle"}),
        )
        .await;
        let notice = append_event(
            &state,
            "s",
            EventKind::Notice,
            serde_json::json!({"ok": true}),
        )
        .await;

        watcher
            .on_event_at(&state, &notice, t0 + Duration::from_secs(1))
            .await;
        assert!(!watcher.stale.contains("s"));
        assert_eq!(state.push.sends(), 1);
        assert_eq!(state.push.sent_items()[0].1, reply::QUESTION_BODY);
    }

    #[tokio::test]
    async fn app_session_alert_carries_app_id_and_app_url() {
        let (_dir, state) = test_state(true).await;
        let app = state
            .projects
            .upsert_app(
                "notes",
                "Notes",
                std::path::PathBuf::from("/tmp/notes"),
                Vec::new(),
            )
            .await
            .unwrap();
        state
            .sessions
            .insert(SessionMeta {
                id: "app_s".into(),
                project_id: app.id.clone(),
                title: "App Session".into(),
                ..Default::default()
            })
            .await
            .unwrap();
        let mut watcher = Watcher::new();
        let t0 = Instant::now();
        let p = append_event(
            &state,
            "app_s",
            EventKind::Prompt,
            serde_json::json!({"text": "hi"}),
        )
        .await;
        let _c = append_event(
            &state,
            "app_s",
            EventKind::AssistantChunk,
            serde_json::json!({"text": "Ready?"}),
        )
        .await;
        let idle = append_event(
            &state,
            "app_s",
            EventKind::Status,
            serde_json::json!({"state": "idle"}),
        )
        .await;
        watcher.on_event_at(&state, &p, t0).await;
        watcher.on_event_at(&state, &idle, t0).await;
        assert_eq!(state.push.sends(), 1);
        assert_eq!(
            state.push.sent_items()[0],
            (
                "App Session".into(),
                reply::QUESTION_BODY.into(),
                format!("/p/{}/s/app_s", app.id),
                Some("notes".into()),
            )
        );
    }

    #[tokio::test]
    async fn watcher_guard_merges_and_flushes_at_deadline_and_drops_deleted_session() {
        let (_dir, state) = test_state(true).await;
        state
            .sessions
            .insert(SessionMeta {
                id: "s2".into(),
                project_id: "p".into(),
                title: "Second Session".into(),
                ..Default::default()
            })
            .await
            .unwrap();
        let mut watcher = Watcher::new();
        let t0 = Instant::now();

        let p1 = append_event(
            &state,
            "s",
            EventKind::Prompt,
            serde_json::json!({"text": "1"}),
        )
        .await;
        let e1 = append_event(
            &state,
            "s",
            EventKind::Error,
            serde_json::json!({"message": "first", "terminal": true}),
        )
        .await;
        let p2 = append_event(
            &state,
            "s",
            EventKind::Prompt,
            serde_json::json!({"text": "2"}),
        )
        .await;
        let e2 = append_event(
            &state,
            "s",
            EventKind::Error,
            serde_json::json!({"message": "second", "terminal": true}),
        )
        .await;
        let p3 = append_event(
            &state,
            "s",
            EventKind::Prompt,
            serde_json::json!({"text": "3"}),
        )
        .await;
        let e3 = append_event(
            &state,
            "s",
            EventKind::Error,
            serde_json::json!({"message": "third", "terminal": true}),
        )
        .await;

        watcher.on_event_at(&state, &p1, t0).await;
        watcher.on_event_at(&state, &e1, t0).await;
        watcher
            .on_event_at(&state, &p2, t0 + Duration::from_secs(10))
            .await;
        watcher
            .on_event_at(&state, &e2, t0 + Duration::from_secs(10))
            .await;
        watcher
            .on_event_at(&state, &p3, t0 + Duration::from_secs(20))
            .await;
        watcher
            .on_event_at(&state, &e3, t0 + Duration::from_secs(20))
            .await;
        assert_eq!(state.push.sends(), 1);

        watcher
            .flush_at(&state, t0 + Duration::from_secs(599))
            .await;
        assert_eq!(state.push.sends(), 1);
        watcher
            .flush_at(&state, t0 + Duration::from_secs(600))
            .await;
        assert_eq!(state.push.sends(), 2);
        assert_eq!(
            state.push.sent_items()[1].1,
            "second\n\nSession Title — third"
        );

        let sp1 = append_event(
            &state,
            "s2",
            EventKind::Prompt,
            serde_json::json!({"text": "1"}),
        )
        .await;
        let se1 = append_event(
            &state,
            "s2",
            EventKind::Error,
            serde_json::json!({"message": "initial", "terminal": true}),
        )
        .await;
        let sp2 = append_event(
            &state,
            "s2",
            EventKind::Prompt,
            serde_json::json!({"text": "2"}),
        )
        .await;
        let se2 = append_event(
            &state,
            "s2",
            EventKind::Error,
            serde_json::json!({"message": "orphan", "terminal": true}),
        )
        .await;
        watcher.on_event_at(&state, &sp1, t0).await;
        watcher.on_event_at(&state, &se1, t0).await;
        watcher
            .on_event_at(&state, &sp2, t0 + Duration::from_secs(10))
            .await;
        watcher
            .on_event_at(&state, &se2, t0 + Duration::from_secs(10))
            .await;
        state.sessions.delete("s2").await.unwrap();
        watcher
            .flush_at(&state, t0 + Duration::from_secs(600))
            .await;
        assert_eq!(state.push.sends(), 3);
    }

    #[tokio::test]
    async fn watch_timer_wake_flushes_pending_alert_on_deadline() {
        let (_dir, state) = test_state(true).await;
        let mut events = state.event_bus.subscribe();
        let mut watcher = Watcher::with_window(Duration::from_millis(25));
        let loop_state = state.clone();
        let handle = tokio::spawn(async move {
            loop {
                let next_wake = watcher.next_deadline();
                tokio::select! {
                    recv = events.recv() => match recv {
                        Ok(event) => watcher.on_event_at(&loop_state, &event, Instant::now()).await,
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            watcher.resync_at(&loop_state, Instant::now()).await;
                        }
                        Err(_) => break,
                    },
                    () = async {
                        if let Some(deadline) = next_wake {
                            tokio::time::sleep_until(tokio::time::Instant::from_std(deadline)).await;
                        } else {
                            std::future::pending::<()>().await;
                        }
                    } => {
                        watcher.flush_at(&loop_state, Instant::now()).await;
                    }
                }
            }
        });

        let p1 = append_event(
            &state,
            "s",
            EventKind::Prompt,
            serde_json::json!({"text": "1"}),
        )
        .await;
        let e1 = append_event(
            &state,
            "s",
            EventKind::Error,
            serde_json::json!({"message": "first", "terminal": true}),
        )
        .await;
        let p2 = append_event(
            &state,
            "s",
            EventKind::Prompt,
            serde_json::json!({"text": "2"}),
        )
        .await;
        let e2 = append_event(
            &state,
            "s",
            EventKind::Error,
            serde_json::json!({"message": "batched", "terminal": true}),
        )
        .await;
        state.event_bus.publish(p1);
        state.event_bus.publish(e1);
        state.event_bus.publish(p2);
        state.event_bus.publish(e2);

        tokio::time::timeout(Duration::from_secs(2), async {
            let mut ticker = tokio::time::interval(Duration::from_millis(10));
            loop {
                if state.push.sends() >= 2 {
                    break;
                }
                ticker.tick().await;
            }
        })
        .await
        .unwrap();
        handle.abort();
        assert_eq!(state.push.sent_items()[1].1, "batched");
    }

    #[tokio::test]
    async fn push_test_handler_sends_static_test_notification() {
        let (_dir, state) = test_state(true).await;
        let status = test(State(state.clone())).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        assert_eq!(
            state.push.sent_items(),
            vec![(
                "Wick".into(),
                "Notifications work.".into(),
                "/".into(),
                None
            )]
        );
    }
}
