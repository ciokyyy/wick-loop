use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use crate::idle::{self, Activity, Clock, SystemClock, DEFAULT_IDLE_TIMEOUT};
use crate::tooldisplay::ToolTracker;
use api::driver::SessionDriver;
use api::routes::PromptImageDto;
use futures::StreamExt;
use harness::{Harness, HarnessError, HarnessEvent, HarnessRouter, HarnessSession, PromptImage};
use prompts::PromptStore;
use proxy::ProxyState;
use std::sync::Mutex as StdMutex;
use std::time::{Duration, Instant};
use store::{DataRoot, EventLog, ProjectsStore, SessionMeta, SessionsStore};
use tokio::sync::{Mutex, RwLock};
use tokio_util::sync::CancellationToken;
use wick_core::events::{EventBus, EventKind, SessionEvent};
use wick_core::steer::{
    deliver_idle, SteerEntry, SteerImage, SteerKind, SteerQueue, SteerQueues, SteerWaker,
};

const IDLE_CHECK_EVERY: Duration = Duration::from_secs(30);
const BACKGROUND_CHECK_EVERY: Duration = Duration::from_secs(2);
/// How long a cancelled turn may take to end before the runner ends it by force.
const CANCEL_GRACE: Duration = Duration::from_secs(10);
/// The daemon's turn loop: one harness process per Session, its event stream
/// folded into the Session log, and idle steer delivery at turn end.
pub struct SessionRunner {
    harness_router: Arc<HarnessRouter>,
    sessions: SessionsStore,
    projects: ProjectsStore,
    data_root: DataRoot,
    events: Arc<EventBus>,
    steers: SteerQueues,
    proxy: ProxyState,
    proxy_base: String,
    logs: Arc<RwLock<HashMap<String, EventLog>>>,
    handles: Arc<Mutex<HashMap<String, Arc<Handle>>>>,
    starting_turns: Mutex<HashMap<String, (u64, CancellationToken)>>,
    next_start_seq: AtomicU64,
    watched_bg: Arc<Mutex<HashMap<String, HashSet<String>>>>,
    titles: Option<crate::titles::Titles>,
    titles_enabled: Arc<AtomicBool>,
    models: Option<Arc<api::models::ModelCatalogue>>,
    config_root: Option<std::path::PathBuf>,
    global_skills: Option<std::path::PathBuf>,
    plugins: Option<Arc<dyn api::plugins::PluginController>>,
    prompts: Option<Arc<PromptStore>>,
    supervision: Arc<AtomicBool>,
    clock: Arc<dyn Clock>,
    idle_timeout: Duration,
    cancel_grace: Duration,
}

fn log_failure(error: Option<impl std::fmt::Display>, what: &str) {
    if let Some(error) = error {
        tracing::warn!(%error, "{what}");
    }
}

struct Handle {
    session: Arc<dyn HarnessSession>,
    queue: Arc<SteerQueue>,
    stop: tokio::sync::Notify,
    clock: Arc<dyn Clock>,
    last_active: StdMutex<Instant>,
}

impl Handle {
    fn new(
        session: Arc<dyn HarnessSession>,
        queue: Arc<SteerQueue>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        let last_active = StdMutex::new(clock.now());
        Self {
            session,
            queue,
            stop: tokio::sync::Notify::new(),
            clock,
            last_active,
        }
    }

    fn touch(&self) {
        let now = self.clock.now();
        if let Ok(mut last) = self.last_active.lock() {
            *last = now;
        }
    }

    fn idle_since(&self) -> Instant {
        self.last_active
            .lock()
            .map_or_else(|_| self.clock.now(), |last| *last)
    }
}

async fn retire(handle: &Handle) {
    handle.stop.notify_one();
    if let Err(error) = handle.session.close().await {
        tracing::warn!(%error, "harness did not close cleanly");
    }
}

impl SessionRunner {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        harness_router: Arc<HarnessRouter>,
        sessions: SessionsStore,
        projects: ProjectsStore,
        data_root: DataRoot,
        events: Arc<EventBus>,
        steers: SteerQueues,
        proxy: ProxyState,
        proxy_base: String,
        logs: Arc<RwLock<HashMap<String, EventLog>>>,
    ) -> Self {
        Self {
            harness_router,
            sessions,
            projects,
            data_root,
            events,
            steers,
            proxy,
            proxy_base,
            logs,
            handles: Arc::new(Mutex::new(HashMap::new())),
            starting_turns: Mutex::new(HashMap::new()),
            next_start_seq: AtomicU64::new(0),
            watched_bg: Arc::new(Mutex::new(HashMap::new())),
            titles: None,
            titles_enabled: Arc::new(AtomicBool::new(true)),
            models: None,
            config_root: None,
            plugins: None,
            global_skills: None,
            prompts: None,
            supervision: Arc::new(AtomicBool::new(true)),
            clock: Arc::new(SystemClock),
            idle_timeout: DEFAULT_IDLE_TIMEOUT,
            cancel_grace: CANCEL_GRACE,
        }
    }

    /// The clock the idle reaper reads; tests inject one that moves by hand.
    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    pub fn with_cancel_grace(mut self, grace: Duration) -> Self {
        self.cancel_grace = grace;
        self
    }

    pub fn with_idle_timeout(mut self, timeout: Duration) -> Self {
        self.idle_timeout = timeout;
        self
    }

    /// Closes every Session whose harness has been idle past the threshold, and returns their IDs.
    /// A Session with a running turn, a pending steer or a live background job is never closed.
    /// It resumes through the normal spawn path on its next message.
    pub async fn reap_idle(&self) -> Vec<String> {
        let now = self.clock.now();
        let mut reaped = Vec::new();
        {
            let mut handles = self.handles.lock().await;
            let idle = self.idle_ids(&handles, now).await;
            for id in idle {
                if let Some(handle) = handles.remove(&id) {
                    reaped.push((id, handle));
                }
            }
        }
        let mut ids = Vec::with_capacity(reaped.len());
        for (id, handle) in reaped {
            retire(&handle).await;
            tracing::info!(session = %id, "closed the idle harness");
            ids.push(id);
        }
        ids
    }

    async fn idle_ids(&self, handles: &HashMap<String, Arc<Handle>>, now: Instant) -> Vec<String> {
        let mut idle = Vec::new();
        for (id, handle) in handles {
            let activity = Activity {
                turn_running: handle.queue.is_turn_active(),
                steers_pending: handle.queue.pending_len().await > 0,
                background_running: tools::background::any_running(
                    &self.data_root.session_spill_dir(id),
                ),
                last_active: handle.idle_since(),
            };
            if idle::reapable(activity, now, self.idle_timeout) {
                idle.push(id.clone());
            }
        }
        idle
    }

    pub async fn reap_expired_batches(&self, now_ms: u64) {
        for meta in self.sessions.list(None).await {
            let queue = self.steers.queue(&meta.id);
            if !queue.has_open_batch().await {
                continue;
            }
            let released = queue.expire_batches(now_ms).await;
            if released.is_empty() {
                continue;
            }
            let events_dir = self.data_root.session_events_dir(&meta.id);
            publish_released(&self.events, &self.logs, &events_dir, &meta.id, &released).await;
            if !queue.is_turn_active() {
                self.deliver_pending(&meta.id).await;
            }
        }
    }

    /// Starts the idle watcher. It is the only caller of `reap_idle` outside tests.
    #[allow(clippy::disallowed_methods)]
    pub fn watch_idle(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let runner = Arc::clone(self);
        tokio::spawn(async move {
            loop {
                runner.reap_idle().await;
                runner.reap_expired_batches(wall_ms()).await;
                tokio::time::sleep(IDLE_CHECK_EVERY).await;
            }
        })
    }

    async fn seed_watched_background(&self) {
        let sessions = self.sessions.list(None).await;
        let mut seeded = HashMap::new();
        for meta in sessions {
            let spill = self.data_root.session_spill_dir(&meta.id);
            let running: HashSet<String> =
                tools::background::running_ids(&spill).into_iter().collect();
            if !running.is_empty() {
                seeded.insert(meta.id, running);
            }
        }
        if !seeded.is_empty() {
            self.watched_bg.lock().await.extend(seeded);
        }
    }

    /// Checks active and watched Sessions for exited background commands, queues
    /// notices, and wakes idle Sessions immediately.
    pub async fn poll_background(&self) {
        let mut ids: HashSet<String> = self.handles.lock().await.keys().cloned().collect();
        ids.extend(self.watched_bg.lock().await.keys().cloned());
        for session_id in ids {
            let spill = self.data_root.session_spill_dir(&session_id);
            let running: HashSet<String> =
                tools::background::running_ids(&spill).into_iter().collect();
            let prev = {
                let mut watched = self.watched_bg.lock().await;
                let prev = watched.get(&session_id).cloned().unwrap_or_default();
                if running.is_empty() {
                    watched.remove(&session_id);
                } else {
                    watched.insert(session_id.clone(), running);
                }
                prev
            };
            let notices = tools::background::collect_notices_for(&spill, &prev);
            if notices.is_empty() {
                continue;
            }
            let queue = self.steers.queue(&session_id);
            for notice in notices {
                queue.enqueue(SteerKind::Notice, notice).await;
            }
            self.drain_notices(&session_id).await;
            if !queue.is_turn_active() {
                if let Ok(handle) = self.ensure(&session_id).await {
                    let waker = SessionWaker {
                        handle: Arc::clone(&handle),
                        session_id: session_id.clone(),
                        events: Arc::clone(&self.events),
                        logs: Arc::clone(&self.logs),
                        events_dir: self.data_root.session_events_dir(&session_id),
                    };
                    let _ = deliver_idle(&handle.queue, &waker, &self.events, &session_id).await;
                }
            }
        }
    }

    /// Starts the background job watcher so exited background commands wake idle Sessions.
    #[allow(clippy::disallowed_methods)]
    pub fn watch_background(self: &Arc<Self>) -> tokio::task::JoinHandle<()> {
        let runner = Arc::clone(self);
        tokio::spawn(async move {
            runner.seed_watched_background().await;
            loop {
                runner.poll_background().await;
                tokio::time::sleep(BACKGROUND_CHECK_EVERY).await;
            }
        })
    }

    /// Forgets a handle the runner no longer trusts and closes its harness, so the next
    /// message spawns a new one. The handle is removed only while it is still the current one.
    async fn evict(&self, session_id: &str, handle: &Arc<Handle>) {
        let removed = {
            let mut handles = self.handles.lock().await;
            match handles.get(session_id) {
                Some(current) if Arc::ptr_eq(current, handle) => handles.remove(session_id),
                _ => None,
            }
        };
        if let Some(removed) = removed {
            retire(&removed).await;
        }
    }

    pub fn with_global_skills(mut self, root: std::path::PathBuf) -> Self {
        self.global_skills = Some(root);
        self
    }

    pub(crate) fn with_plugins(mut self, plugins: Arc<dyn api::plugins::PluginController>) -> Self {
        self.plugins = Some(plugins);
        self
    }

    pub fn with_prompts(mut self, prompts: Arc<PromptStore>) -> Self {
        self.prompts = Some(prompts);
        self
    }

    pub(crate) fn with_config_root(mut self, root: std::path::PathBuf) -> Self {
        self.config_root = Some(root);
        self
    }

    pub(crate) fn with_models(mut self, models: Arc<api::models::ModelCatalogue>) -> Self {
        self.models = Some(models);
        self
    }

    pub(crate) fn with_titles(mut self, titles: crate::titles::Titles) -> Self {
        self.titles = Some(titles);
        self
    }

    pub(crate) fn with_titles_enabled(mut self, enabled: Arc<AtomicBool>) -> Self {
        self.titles_enabled = enabled;
        self
    }

    pub(crate) fn with_supervision(mut self, supervision: Arc<AtomicBool>) -> Self {
        self.supervision = supervision;
        self
    }

    pub fn watch_updates(&self) -> tokio::task::JoinHandle<()> {
        watch_updates(
            self.data_root.clone(),
            Arc::clone(&self.handles),
            Arc::clone(&self.events),
        )
    }

    /// Remember the harness's id for the conversation, and drop the proxy's
    /// stored history when that conversation started over instead of loading.
    async fn settle_conversation(
        &self,
        session_id: &str,
        meta: &SessionMeta,
        session: &dyn HarnessSession,
    ) {
        if !session.resumed() {
            self.reset_proxy_history(session_id).await;
        }
        self.save_token(meta, session).await;
    }

    /// The CLI reports its conversation id only once the first message is out,
    /// so the token is settled again after a turn starts.
    async fn save_token(&self, meta: &SessionMeta, session: &dyn HarnessSession) {
        let token = session.resume_token();
        if token != meta.resume_token {
            let mut meta = meta.clone();
            meta.resume_token = token;
            self.store_meta(&meta).await;
        }
    }

    async fn reset_proxy_history(&self, session_id: &str) {
        let reset = self.proxy.reset_history(session_id).await;
        log_failure(reset.err(), "could not reset the proxy history");
    }

    async fn store_meta(&self, meta: &SessionMeta) {
        let saved = self.sessions.save(meta).await;
        log_failure(saved.err(), "could not store the resume token");
    }

    fn plugin_skills(&self) -> Vec<std::path::PathBuf> {
        self.plugins
            .as_ref()
            .map(|plugins| plugins.skill_roots())
            .unwrap_or_default()
    }

    /// Writes the Session's skill catalog once, before its harness starts. A skill made later
    /// reaches the next Session, never this one.
    fn freeze_catalog(
        &self,
        session_id: &str,
        project_root: &std::path::Path,
        policy: &store::ToolPolicy,
    ) {
        let dir = self.data_root.session_dir(session_id);
        let path = dir.join("skill-catalog.md");
        if path.exists() {
            return;
        }
        let intro = self
            .prompts
            .as_ref()
            .and_then(|store| store.text(prompts::SKILL_CATALOG))
            .unwrap_or_default();
        let global = self.global_skills.as_deref();
        let mcp_file = self.config_root.as_ref().map(|root| root.join("mcp.json"));
        let scope = tools::skills::Scope {
            extra: self.plugin_skills(),
            servers: Some(tools::mcpclient::McpRegistry::visible(
                mcp_file.as_deref(),
                Some(policy),
            )),
        };
        let text = tools::skills::catalog_in(&intro, global, project_root, &scope);
        let written = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, text));
        if let Err(error) = written {
            tracing::warn!(%error, %session_id, "could not write the skill catalog");
        }
    }

    async fn ensure(&self, session_id: &str) -> Result<Arc<Handle>, String> {
        self.ensure_inner(session_id, None)
            .await
            .map(|(handle, _)| handle)
            .map_err(|error| match error {
                EnsureError::Cancelled => "startup cancelled".to_string(),
                EnsureError::Failed(message) => message,
            })
    }

    async fn ensure_inner(
        &self,
        session_id: &str,
        startup_cancel: Option<CancellationToken>,
    ) -> Result<(Arc<Handle>, bool), EnsureError> {
        let existing = self.handles.lock().await.get(session_id).cloned();
        if let Some(handle) = existing {
            handle.touch();
            return Ok((handle, true));
        }
        if startup_cancel
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled)
        {
            return Err(EnsureError::Cancelled);
        }
        let meta = self
            .sessions
            .get(session_id)
            .await
            .ok_or_else(|| EnsureError::Failed("Session not found".to_string()))?;
        let project = self
            .projects
            .get(&meta.project_id)
            .await
            .ok_or_else(|| EnsureError::Failed("Project not found".to_string()))?;
        let image_input = match &self.models {
            Some(models) => models.image_input(&meta.model).await.unwrap_or(true),
            None => true,
        };
        let launch = crate::SessionLaunch::build(crate::LaunchParams {
            data_root: &self.data_root,
            project: &project,
            meta: &meta,
            image_input,
            config_root: self.config_root.as_deref(),
            global_skills: self.global_skills.as_deref(),
            base_url: &self.proxy_base,
            proxy_token: &self.proxy.token_for(session_id),
            supervision: Arc::clone(&self.supervision),
        });
        let launch = launch.with_plugin_skills(self.plugin_skills());
        let mut wiring = launch.wiring();
        wiring.startup_cancel = startup_cancel.clone();
        self.freeze_catalog(session_id, &project.root, &project.policy());
        let session = Arc::<dyn HarnessSession>::from(
            self.harness_router
                .spawn(session_id, wiring)
                .await
                .map_err(|error| match error {
                    HarnessError::Cancelled => EnsureError::Cancelled,
                    other => EnsureError::Failed(other.to_string()),
                })?,
        );
        self.settle_conversation(session_id, &meta, session.as_ref())
            .await;
        if startup_cancel
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled)
        {
            let _ = session.close().await;
            return Err(EnsureError::Cancelled);
        }
        let handle = Arc::new(Handle::new(
            session,
            self.steers.queue(session_id),
            Arc::clone(&self.clock),
        ));

        let mut handles = self.handles.lock().await;
        if let Some(existing) = handles.get(session_id).cloned() {
            drop(handles);
            retire(&handle).await;
            return Ok((existing, true));
        }
        handles.insert(session_id.to_string(), handle.clone());
        drop(handles);

        tokio::spawn(pump(
            handle.clone(),
            session_id.to_string(),
            Arc::clone(&self.events),
            Arc::clone(&self.logs),
            self.data_root.session_events_dir(session_id),
            self.data_root.clone(),
            self.steers.clone(),
            project.root.clone(),
            Arc::clone(&self.handles),
        ));
        Ok((handle, false))
    }

    /// Notices the tool process wrote while the daemon was down, or after a
    /// background exit it could not report itself.
    async fn drain_notices(&self, session_id: &str) {
        drain_notices(&self.data_root, &self.steers, session_id).await;
    }

    async fn handle(&self, session_id: &str) -> Option<Arc<Handle>> {
        self.handles.lock().await.get(session_id).cloned()
    }

    /// A prompt that never reached the harness still has to end its turn on screen: without the
    /// error and the idle status the Session stays "working" forever.
    async fn fail_turn(&self, session_id: &str, message: String) -> String {
        record_turn_failure(
            &self.events,
            &self.logs,
            &self.data_root.session_events_dir(session_id),
            session_id,
            message,
        )
        .await
    }

    /// Sealing at turn end releases any completed batch. Its reports are
    /// published here; the caller wakes the parent once.
    async fn seal_turn(&self, session_id: &str, queue: &SteerQueue) -> Vec<SteerEntry> {
        let released = queue.set_turn_active(false).await;
        publish_released(
            &self.events,
            &self.logs,
            &self.data_root.session_events_dir(session_id),
            session_id,
            &released,
        )
        .await;
        released
    }

    /// A failed prompt or wake still has to deliver a released batch, or the
    /// parent waits for the next user message.
    async fn deliver_pending(&self, session_id: &str) {
        let Ok(handle) = self.ensure(session_id).await else {
            return;
        };
        let waker = SessionWaker {
            handle,
            session_id: session_id.to_string(),
            events: Arc::clone(&self.events),
            logs: Arc::clone(&self.logs),
            events_dir: self.data_root.session_events_dir(session_id),
        };
        let queue = self.steers.queue(session_id);
        if let Err(error) = deliver_idle(&queue, &waker, &self.events, session_id).await {
            tracing::warn!(%error, "released batch entries remain queued");
        }
    }

    /// A harness that ignores a cancel never reports the turn over, and a running turn blocks a
    /// model change and is spared by the idle reaper for good. End it here and drop the harness;
    /// the stored resume token carries the conversation to the next one.
    #[allow(clippy::disallowed_methods)] // real-time poll of a live harness; no clock to inject
    async fn end_stuck_turn(&self, session_id: &str, handle: &Arc<Handle>) {
        let settled = tokio::time::timeout(self.cancel_grace, async {
            while handle.queue.is_turn_active() {
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        })
        .await;
        if settled.is_ok() {
            return;
        }
        tracing::warn!(session = %session_id, "the harness ignored a cancel; ending its turn");
        let released = self.seal_turn(session_id, &handle.queue).await;
        self.evict(session_id, handle).await;
        if !released.is_empty() {
            self.deliver_pending(session_id).await;
        }
    }
}

enum EnsureError {
    Cancelled,
    Failed(String),
}

struct PendingPrompt<'a> {
    session_id: &'a str,
    text: &'a str,
    images: Vec<PromptImage>,
    seq: u64,
    cancel: &'a CancellationToken,
}

impl SessionRunner {
    async fn clear_starting_turn(&self, session_id: &str, seq: u64) {
        let mut starting = self.starting_turns.lock().await;
        if starting.get(session_id).is_some_and(|(s, _)| *s == seq) {
            starting.remove(session_id);
        }
    }

    async fn finish_failed_send(
        &self,
        session_id: &str,
        handle: &Arc<Handle>,
        error: String,
    ) -> Result<(), String> {
        let released = self.seal_turn(session_id, &handle.queue).await;
        self.evict(session_id, handle).await;
        if !released.is_empty() {
            self.deliver_pending(session_id).await;
        }
        Err(self.fail_turn(session_id, error).await)
    }

    async fn respawn_and_send(
        &self,
        req: &PendingPrompt<'_>,
        stale: &Arc<Handle>,
    ) -> Result<Option<Arc<Handle>>, String> {
        self.evict(req.session_id, stale).await;
        let fresh = match self
            .ensure_inner(req.session_id, Some(req.cancel.clone()))
            .await
        {
            Ok((fresh, _)) => fresh,
            Err(EnsureError::Cancelled) => {
                let _ = self.seal_turn(req.session_id, &stale.queue).await;
                self.clear_starting_turn(req.session_id, req.seq).await;
                return Ok(None);
            }
            Err(EnsureError::Failed(error)) => {
                self.clear_starting_turn(req.session_id, req.seq).await;
                let released = self.seal_turn(req.session_id, &stale.queue).await;
                if !released.is_empty() {
                    self.deliver_pending(req.session_id).await;
                }
                return Err(self.fail_turn(req.session_id, error).await);
            }
        };
        if req.cancel.is_cancelled() {
            let _ = self.seal_turn(req.session_id, &fresh.queue).await;
            self.clear_starting_turn(req.session_id, req.seq).await;
            return Ok(None);
        }
        fresh.queue.set_turn_active(true).await;
        if let Err(error) = fresh.session.send(req.text, req.images.clone()).await {
            self.clear_starting_turn(req.session_id, req.seq).await;
            return self
                .finish_failed_send(req.session_id, &fresh, error.to_string())
                .await
                .map(|()| None);
        }
        Ok(Some(fresh))
    }

    async fn maybe_start_title(&self, session_id: &str, text: &str) {
        if self.titles_enabled.load(Ordering::Relaxed) {
            if let Some(titles) = &self.titles {
                titles.start(session_id, text).await;
            }
        }
    }

    async fn send_on_handle(
        &self,
        req: PendingPrompt<'_>,
        handle: Arc<Handle>,
        reused: bool,
    ) -> Result<(), String> {
        if req.cancel.is_cancelled() {
            self.clear_starting_turn(req.session_id, req.seq).await;
            return Ok(());
        }
        self.maybe_start_title(req.session_id, req.text).await;
        handle.queue.set_turn_active(true).await;
        let active_handle = match handle.session.send(req.text, req.images.clone()).await {
            Ok(()) => handle,
            Err(HarnessError::Process(_)) if reused => {
                match self.respawn_and_send(&req, &handle).await? {
                    Some(fresh) => fresh,
                    None => return Ok(()),
                }
            }
            Err(error) => {
                self.clear_starting_turn(req.session_id, req.seq).await;
                return self
                    .finish_failed_send(req.session_id, &handle, error.to_string())
                    .await;
            }
        };
        self.clear_starting_turn(req.session_id, req.seq).await;
        if req.cancel.is_cancelled() {
            let _ = active_handle.session.cancel().await;
        }
        if let Some(meta) = self.sessions.get(req.session_id).await {
            self.save_token(&meta, active_handle.session.as_ref()).await;
        }
        Ok(())
    }
}

#[async_trait::async_trait]
impl SessionDriver for SessionRunner {
    async fn prompt(
        &self,
        session_id: &str,
        text: &str,
        images: Vec<PromptImageDto>,
    ) -> Result<(), String> {
        if let Some(meta) = self.sessions.get(session_id).await {
            if let Err(message) = self.harness_router.preflight_for(Some(&meta.model)).await {
                return Err(self.fail_turn(session_id, message).await);
            }
        }
        self.drain_notices(session_id).await;
        let start_seq = self.next_start_seq.fetch_add(1, Ordering::Relaxed) + 1;
        let cancel_token = CancellationToken::new();
        self.starting_turns
            .lock()
            .await
            .insert(session_id.to_string(), (start_seq, cancel_token.clone()));
        let (handle, reused) = match self
            .ensure_inner(session_id, Some(cancel_token.clone()))
            .await
        {
            Ok(found) => found,
            Err(EnsureError::Cancelled) => {
                self.clear_starting_turn(session_id, start_seq).await;
                return Ok(());
            }
            Err(EnsureError::Failed(error)) => {
                self.clear_starting_turn(session_id, start_seq).await;
                return Err(self.fail_turn(session_id, error).await);
            }
        };
        let images: Vec<PromptImage> = images
            .into_iter()
            .map(|image| PromptImage {
                mime_type: image.mime_type,
                data_base64: image.data_base64,
            })
            .collect();
        self.send_on_handle(
            PendingPrompt {
                session_id,
                text,
                images,
                seq: start_seq,
                cancel: &cancel_token,
            },
            handle,
            reused,
        )
        .await
    }

    async fn cancel(&self, session_id: &str) -> Result<(), String> {
        let pending = self
            .starting_turns
            .lock()
            .await
            .get(session_id)
            .map(|(_, token)| token.clone());
        if let Some(token) = pending {
            token.cancel();
        }
        let Some(handle) = self.handle(session_id).await else {
            return Ok(());
        };
        handle
            .session
            .cancel()
            .await
            .map_err(|error| error.to_string())?;
        self.end_stuck_turn(session_id, &handle).await;
        Ok(())
    }

    async fn wake(
        &self,
        session_id: &str,
        text: &str,
        images: Vec<PromptImageDto>,
    ) -> Result<(), String> {
        let handle = self.ensure(session_id).await?;
        handle.queue.set_turn_active(true).await;
        let images = images
            .into_iter()
            .map(|image| PromptImage {
                mime_type: image.mime_type,
                data_base64: image.data_base64,
            })
            .collect();
        let woken = handle.session.wake(text, images).await;
        if woken.is_err() {
            let released = self.seal_turn(session_id, &handle.queue).await;
            self.evict(session_id, &handle).await;
            if !released.is_empty() {
                self.deliver_pending(session_id).await;
            }
        } else {
            let status_ev = SessionEvent::new(
                session_id,
                0,
                EventKind::Status,
                serde_json::json!({ "state": "working" }),
            );
            let events_dir = self.data_root.session_events_dir(session_id);
            if let Ok(stored) = append(&self.logs, &events_dir, &status_ev).await {
                self.events.publish(stored);
            }
        }
        woken.map_err(|error| error.to_string())
    }

    async fn connect(&self, session_id: &str) -> Result<(), String> {
        self.ensure(session_id).await.map(|_| ())
    }

    async fn configure_model(
        &self,
        session_id: &str,
        model: &str,
        effort: Option<&str>,
    ) -> Result<(), String> {
        let meta = self
            .sessions
            .get(session_id)
            .await
            .ok_or("Session not found")?;
        if self.steers.queue(session_id).is_turn_active() {
            return Err("Wait for the current turn to finish".into());
        }
        let Some(target) = self.harness_router.provider_id_for(Some(model)) else {
            return Err(format!("no enabled harness plugin handles model '{model}'"));
        };
        if self.harness_router.provider_id_for(Some(&meta.model)) != Some(target) {
            let removed = self.handles.lock().await.remove(session_id);
            if let Some(handle) = removed {
                retire(&handle).await;
            }
            return Ok(());
        }
        if let Some(handle) = self.handle(session_id).await {
            if let Err(error) = handle.session.configure_model(model, effort).await {
                if handle
                    .session
                    .configure_model(&meta.model, meta.thought_level.as_deref())
                    .await
                    .is_err()
                {
                    // Both new and rollback configure failed: handle is dead, so retire it for respawn
                    // while still surfacing the configuration refusal to the caller.
                    self.evict(session_id, &handle).await;
                    return Err(error.to_string());
                }
                return Err(error.to_string());
            }
        }
        Ok(())
    }

    async fn set_thought_level(&self, session_id: &str, level: &str) -> Result<(), String> {
        if let Some(handle) = self.handle(session_id).await {
            handle
                .session
                .set_thought_level(level)
                .await
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    async fn reload_history(&self, session_id: &str) -> Result<(), String> {
        self.proxy
            .reload_history(session_id)
            .await
            .map_err(|error| error.to_string())
    }
}

/// The longest an event waits for the persister's backlog before it is numbered anyway.
const PERSIST_BACKLOG_LIMIT: std::time::Duration = std::time::Duration::from_millis(250);

#[allow(clippy::too_many_arguments)]
async fn pump(
    handle: Arc<Handle>,
    session_id: String,
    events: Arc<EventBus>,
    logs: Arc<RwLock<HashMap<String, EventLog>>>,
    events_dir: std::path::PathBuf,
    data_root: DataRoot,
    steers: SteerQueues,
    project_root: std::path::PathBuf,
    handles: Arc<Mutex<HashMap<String, Arc<Handle>>>>,
) {
    let mut stream = handle.session.events();
    let mut tracker = ToolTracker::with_spill_dir(data_root.session_spill_dir(&session_id));
    loop {
        let next = tokio::select! {
            next = stream.next() => next,
            () = handle.stop.notified() => None,
        };
        let Some(event) = next else { break };
        let turn_over =
            note_turn_state(&handle, &session_id, &event, &events, &logs, &events_dir).await;
        if let Some(mapped) = map_event(&session_id, event, &mut tracker, &project_root) {
            publish_mapped(&events, &logs, &events_dir, &session_id, mapped).await;
        }
        if turn_over {
            finish_turn(
                &handle,
                &session_id,
                &data_root,
                &events,
                &logs,
                &events_dir,
                &handles,
                &steers,
            )
            .await;
        }
    }
    let released = handle.queue.set_turn_active(false).await;
    publish_released(&events, &logs, &events_dir, &session_id, &released).await;
    wake_idle(&handle, &session_id, &events, &logs, &events_dir).await;
    forget_handle(&handles, &session_id, &handle).await;
}

/// The settled turn-end path: notices, pending update, and one idle wake.
#[allow(clippy::too_many_arguments)]
async fn finish_turn(
    handle: &Arc<Handle>,
    session_id: &str,
    data_root: &DataRoot,
    events: &Arc<EventBus>,
    logs: &Arc<RwLock<HashMap<String, EventLog>>>,
    events_dir: &std::path::Path,
    handles: &Arc<Mutex<HashMap<String, Arc<Handle>>>>,
    steers: &SteerQueues,
) {
    handle.touch();
    drain_notices(data_root, steers, session_id).await;
    apply_pending_update(data_root, handles, events, Some(session_id)).await;
    wake_idle(handle, session_id, events, logs, events_dir).await;
}

/// Clears the running-turn flag when the event ends a turn or fails it; true when the turn
/// finished. Sealing here releases a completed batch into one wake below.
async fn note_turn_state(
    handle: &Arc<Handle>,
    session_id: &str,
    event: &HarnessEvent,
    events: &Arc<EventBus>,
    logs: &Arc<RwLock<HashMap<String, EventLog>>>,
    events_dir: &std::path::Path,
) -> bool {
    let finished = matches!(event, HarnessEvent::TurnFinished { .. });
    if finished || matches!(event, HarnessEvent::Error(_)) {
        let released = handle.queue.set_turn_active(false).await;
        publish_released(events, logs, events_dir, session_id, &released).await;
        if !finished && !released.is_empty() {
            wake_idle(handle, session_id, events, logs, events_dir).await;
        }
    }
    finished
}

async fn wake_idle(
    handle: &Arc<Handle>,
    session_id: &str,
    events: &Arc<EventBus>,
    logs: &Arc<RwLock<HashMap<String, EventLog>>>,
    events_dir: &std::path::Path,
) {
    let waker = SessionWaker {
        handle: Arc::clone(handle),
        session_id: session_id.to_string(),
        events: Arc::clone(events),
        logs: Arc::clone(logs),
        events_dir: events_dir.to_path_buf(),
    };
    let _ = deliver_idle(&handle.queue, &waker, events, session_id).await;
}

async fn forget_handle(
    handles: &Mutex<HashMap<String, Arc<Handle>>>,
    session_id: &str,
    handle: &Arc<Handle>,
) {
    let mut handles = handles.lock().await;
    if handles
        .get(session_id)
        .is_some_and(|current| Arc::ptr_eq(current, handle))
    {
        handles.remove(session_id);
    }
}

async fn publish_mapped(
    events: &EventBus,
    logs: &Arc<RwLock<HashMap<String, EventLog>>>,
    events_dir: &std::path::Path,
    session_id: &str,
    mapped: SessionEvent,
) {
    // The proxy's thinking is numbered by the persister, a hop behind; this event
    // happened after them, so it takes its number after theirs.
    events.settled(PERSIST_BACKLOG_LIMIT).await;
    let stored = match append(logs, events_dir, &mapped).await {
        Ok(stored) => stored,
        Err(error) => {
            let failure = SessionEvent::new(
                session_id,
                0,
                EventKind::Error,
                error_data(format!("event log error: {error}"), "event-log", false),
            );
            append(logs, events_dir, &failure).await.unwrap_or(failure)
        }
    };
    events.publish(stored);
}

fn wall_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

/// A released batch can carry several reports at once; each gets its own
/// `SteerQueued` event and the caller wakes the parent once.
async fn publish_released(
    events: &EventBus,
    logs: &Arc<RwLock<HashMap<String, EventLog>>>,
    events_dir: &std::path::Path,
    session_id: &str,
    released: &[SteerEntry],
) {
    for entry in released.iter().filter(|entry| entry.report.is_some()) {
        let event = SessionEvent::steer_queued(session_id, entry);
        if let Ok(stored) = append(logs, events_dir, &event).await {
            events.publish(stored);
        }
    }
}

struct SessionWaker {
    handle: Arc<Handle>,
    session_id: String,
    events: Arc<EventBus>,
    logs: Arc<RwLock<HashMap<String, EventLog>>>,
    events_dir: std::path::PathBuf,
}

#[async_trait::async_trait]
impl SteerWaker for SessionWaker {
    async fn wake(&self, text: &str, images: &[SteerImage]) -> Result<(), String> {
        self.handle.queue.set_turn_active(true).await;
        let images = images
            .iter()
            .map(|image| PromptImage {
                mime_type: image.mime_type.clone(),
                data_base64: image.data_base64.clone(),
            })
            .collect();
        let res = self
            .handle
            .session
            .wake(text, images)
            .await
            .map_err(|error| error.to_string());
        if res.is_err() {
            let released = self.handle.queue.set_turn_active(false).await;
            publish_released(
                &self.events,
                &self.logs,
                &self.events_dir,
                &self.session_id,
                &released,
            )
            .await;
        } else {
            let status_ev = SessionEvent::new(
                &self.session_id,
                0,
                EventKind::Status,
                serde_json::json!({ "state": "working" }),
            );
            if let Ok(stored) = append(&self.logs, &self.events_dir, &status_ev).await {
                self.events.publish(stored);
            }
        }
        res
    }
}

/// A harness prints its own retry banner inside the message stream. It is a status line, not an
/// answer, so the feed gets `(state, text)` for it and assistant prose everywhere else.
fn retry_status(text: &str) -> Option<(&'static str, String)> {
    let line = text.trim();
    if line == "Retry finished, resuming." {
        return Some(("finished", "Retry finished".to_string()));
    }
    let inner = line
        .strip_prefix("Retrying (attempt ")?
        .strip_suffix(")...")?;
    if !inner.contains(", waiting ") {
        return None;
    }
    Some(("retrying", format!("Retrying (attempt {inner})")))
}

fn map_event(
    session_id: &str,
    event: HarnessEvent,
    tracker: &mut ToolTracker,
    project_root: &std::path::Path,
) -> Option<SessionEvent> {
    let (kind, data) = match event {
        HarnessEvent::AssistantChunk(text) => match retry_status(&text) {
            Some((state, text)) => (
                EventKind::Notice,
                serde_json::json!({ "text": text, "route": "retry", "state": state }),
            ),
            None => (
                EventKind::AssistantChunk,
                serde_json::json!({ "text": text }),
            ),
        },
        HarnessEvent::ThoughtChunk(text) => (
            EventKind::ThinkingChunk,
            serde_json::json!({ "text": text }),
        ),
        HarnessEvent::ToolStarted {
            id,
            name,
            input,
            title,
        } => {
            let display = tracker.on_start(&id, &name, &input, title.as_deref(), project_root);
            if !tracker.mark_started(&id) {
                return None;
            }
            let mut obj = serde_json::json!({ "id": id, "name": name, "input": input });
            if let Some(display) = display {
                obj["display"] = display;
            }
            (EventKind::ToolStarted, obj)
        }
        HarnessEvent::ToolFinished { id, output, status } => {
            let (name, input, display, captured_output) =
                tracker.on_finish(&id, &output, project_root);
            let output = captured_output
                .map(serde_json::Value::String)
                .unwrap_or(output);
            let mut status = status.unwrap_or_else(|| "completed".to_string());
            let failed_execute = status == "completed"
                && name
                    .as_deref()
                    .is_some_and(crate::tooldisplay::is_execute_tool)
                && output
                    .as_str()
                    .is_some_and(tools::execute::output_indicates_failure);
            if failed_execute {
                status = "failed".to_string();
            }
            let mut obj = serde_json::json!({
                "id": id,
                "output": output,
                "status": status,
            });
            if let Some(name) = name {
                obj["name"] = serde_json::Value::String(name);
            }
            if let Some(input) = input {
                obj["input"] = input;
            }
            if let Some(display) = display {
                obj["display"] = display;
            }
            (EventKind::ToolFinished, obj)
        }
        HarnessEvent::TurnFinished { stop_reason, usage } => {
            tracker.clear_started();
            (
                EventKind::Status,
                serde_json::json!({ "state": "idle", "stopReason": stop_reason, "usage": usage }),
            )
        }
        HarnessEvent::Error(message) => {
            tracker.clear_started();
            (EventKind::Error, error_data(message, "harness", true))
        }
    };
    Some(SessionEvent::new(session_id, 0, kind, data))
}

async fn append(
    logs: &Arc<RwLock<HashMap<String, EventLog>>>,
    events_dir: &std::path::Path,
    event: &SessionEvent,
) -> Result<SessionEvent, String> {
    let log = {
        let mut logs = logs.write().await;
        match logs.get(&event.session_id) {
            Some(log) => log.clone(),
            None => {
                let log = EventLog::open(events_dir)
                    .await
                    .map_err(|error| error.to_string())?;
                logs.insert(event.session_id.clone(), log.clone());
                log
            }
        }
    };
    log.append(event.clone())
        .await
        .map_err(|error| error.to_string())
}

async fn drain_notices(data_root: &DataRoot, steers: &SteerQueues, session_id: &str) {
    let queue = steers.queue(session_id);
    for notice in tools::background::collect_notices(&data_root.session_spill_dir(session_id)) {
        queue.enqueue(SteerKind::Notice, notice).await;
    }
    let path = data_root.session_dir(session_id).join("notices.jsonl");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    if std::fs::write(&path, "").is_err() {
        return;
    }
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if let Some(message) = value.get("text").and_then(|text| text.as_str()) {
            queue.enqueue(SteerKind::Notice, message).await;
        }
    }
}

/// Apply a queued update once its requester is idle (all Sessions for an external request).
/// Active Sessions are saved in the update marker for continuation after restart.
async fn apply_pending_update(
    data_root: &DataRoot,
    handles: &Mutex<HashMap<String, Arc<Handle>>>,
    events: &EventBus,
    session_id: Option<&str>,
) {
    let active: Vec<String> = handles
        .lock()
        .await
        .iter()
        .filter(|(_, handle)| handle.queue.is_turn_active())
        .map(|(id, _)| id.clone())
        .collect();
    let Some(request) = crate::update::read_request(data_root.root()) else {
        return;
    };
    // Only the requester has to be idle; other running Sessions are cut off by the restart and
    // resumed by the new daemon. A request with no requester still waits for everyone.
    let busy = match &request.session {
        Some(requester) => active.contains(requester),
        None => !active.is_empty(),
    };
    if crate::update::due(data_root.root(), busy).is_none() {
        return;
    }
    let also: Vec<String> = active
        .into_iter()
        .filter(|id| Some(id) != request.session.as_ref())
        .collect();
    let root = crate::update::install_root();
    match crate::update::apply_request(&root, data_root.root(), also).await {
        Ok(Some(_)) => restart_into(&root),
        Ok(None) => {}
        Err(error) => match session_id {
            Some(id) => events.publish(update_failure_event(id, &error)),
            None => tracing::error!(error = %error, "update failed"),
        },
    }
}

/// An `wick update` run from a terminal only queues; this picks it up while the daemon is
/// idle. The first pass also covers a request queued while the daemon was down.
#[allow(clippy::disallowed_methods)]
fn watch_updates(
    data_root: DataRoot,
    handles: Arc<Mutex<HashMap<String, Arc<Handle>>>>,
    events: Arc<EventBus>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            apply_pending_update(&data_root, &handles, &events, None).await;
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        }
    })
}

fn restart_into(root: &std::path::Path) {
    log_failure(
        crate::update::link_launcher(&crate::update::launcher_path(), root).err(),
        "launcher not linked",
    );
    let error = crate::update::reexec(root);
    tracing::error!(%error, "restart into the new build failed");
}

fn error_data(message: impl Into<String>, source: &str, terminal: bool) -> serde_json::Value {
    serde_json::json!({
        "message": message.into(),
        "terminal": terminal,
        "source": source,
    })
}

async fn record_turn_failure(
    events: &EventBus,
    logs: &Arc<RwLock<HashMap<String, EventLog>>>,
    events_dir: &std::path::Path,
    session_id: &str,
    message: String,
) -> String {
    let items = [
        (EventKind::Error, error_data(&message, "runner", true)),
        (EventKind::Status, serde_json::json!({ "state": "idle" })),
    ];
    for (kind, data) in items {
        let event = SessionEvent::new(session_id, 0, kind, data);
        if let Ok(stored) = append(logs, events_dir, &event).await {
            events.publish(stored);
        }
    }
    message
}

fn update_failure_event(session_id: &str, error: &dyn std::fmt::Display) -> SessionEvent {
    SessionEvent::new(
        session_id,
        0,
        EventKind::Error,
        error_data(format!("update failed: {error}"), "update", false),
    )
}

#[cfg(test)]
mod tests {
    use super::{map_event, retry_status};
    use crate::tooldisplay::ToolTracker;
    use harness::HarnessEvent;
    use std::path::Path;
    use wick_core::events::EventKind;

    #[test]
    fn a_harness_retry_banner_becomes_a_status_notice_not_prose() {
        let mut tracker = ToolTracker::default();
        let root = Path::new("/tmp");
        let banner = |text: &str, tracker: &mut ToolTracker| {
            map_event(
                "ses_1",
                HarnessEvent::AssistantChunk(text.to_string()),
                tracker,
                root,
            )
            .expect("a mapped event")
        };

        let retrying = banner("Retrying (attempt 1/3, waiting 2s)...", &mut tracker);
        assert_eq!(retrying.kind, EventKind::Notice);
        assert_eq!(retrying.data["route"], "retry");
        assert_eq!(retrying.data["state"], "retrying");
        assert_eq!(retrying.data["text"], "Retrying (attempt 1/3, waiting 2s)");

        let finished = banner("Retry finished, resuming.", &mut tracker);
        assert_eq!(finished.data["state"], "finished");
        assert_eq!(finished.data["text"], "Retry finished");

        let prose = banner("Retrying the shell command once more.", &mut tracker);
        assert_eq!(prose.kind, EventKind::AssistantChunk);
    }

    #[test]
    fn retry_status_ignores_prose_that_is_not_the_banner() {
        for text in [
            "Retrying",
            "Retrying (attempt 1/3)",
            "Retry finished later",
            "Retry finished, resuming. And then I ran the tests.",
        ] {
            assert!(retry_status(text).is_none(), "for: {text}");
        }
    }

    #[tokio::test]
    async fn error_events_carry_terminal_and_source() {
        let mut tracker = ToolTracker::default();
        let root = Path::new("/tmp");
        let mapped = map_event(
            "ses_1",
            HarnessEvent::Error("boom".into()),
            &mut tracker,
            root,
        )
        .expect("mapped error");
        assert_eq!(mapped.kind, EventKind::Error);
        assert_eq!(mapped.data["message"], "boom");
        assert_eq!(mapped.data["terminal"], true);
        assert_eq!(mapped.data["source"], "harness");

        let dir = tempfile::tempdir().expect("tempdir");
        let events = super::EventBus::new(16);
        let mut rx = events.subscribe();
        let logs = std::sync::Arc::new(tokio::sync::RwLock::new(std::collections::HashMap::new()));

        let events_dir = dir.path().join("ok-events");
        std::fs::create_dir_all(&events_dir).expect("events dir");
        let msg =
            super::record_turn_failure(&events, &logs, &events_dir, "ses_1", "boom".into()).await;
        assert_eq!(msg, "boom");
        let failed = rx.recv().await.expect("runner error");
        assert_eq!(failed.kind, EventKind::Error);
        assert_eq!(failed.data["terminal"], true);
        assert_eq!(failed.data["source"], "runner");
        let idle = rx.recv().await.expect("idle status");
        assert_eq!(idle.kind, EventKind::Status);
        assert_eq!(idle.data["state"], "idle");

        let blocker = dir.path().join("not-a-dir");
        std::fs::write(&blocker, b"x").expect("write file");
        super::publish_mapped(
            &events,
            &logs,
            &blocker,
            "ses_bad",
            super::SessionEvent::new(
                "ses_bad",
                0,
                EventKind::Status,
                serde_json::json!({"state": "idle"}),
            ),
        )
        .await;
        let log_err = rx.recv().await.expect("event-log error");
        assert_eq!(log_err.kind, EventKind::Error);
        assert_eq!(log_err.data["terminal"], false);
        assert_eq!(log_err.data["source"], "event-log");

        let upd = super::update_failure_event("ses_1", &"disk full");
        assert_eq!(upd.kind, EventKind::Error);
        assert_eq!(upd.data["terminal"], false);
        assert_eq!(upd.data["source"], "update");
    }

    #[test]
    fn repeated_tool_input_updates_persist_one_started_and_finish_keeps_latest_input() {
        let mut tracker = ToolTracker::default();
        let root = Path::new("/tmp");
        let mut persisted = Vec::new();
        for step in 0..4 {
            if let Some(mapped) = map_event(
                "ses_1",
                HarnessEvent::ToolStarted {
                    id: "call-1".into(),
                    name: "edit".into(),
                    input: serde_json::json!({"step": step}),
                    title: None,
                },
                &mut tracker,
                root,
            ) {
                persisted.push(mapped);
            }
        }
        if let Some(mapped) = map_event(
            "ses_1",
            HarnessEvent::ToolFinished {
                id: "call-1".into(),
                output: serde_json::json!("ok"),
                status: Some("completed".into()),
            },
            &mut tracker,
            root,
        ) {
            persisted.push(mapped);
        }
        let starts: Vec<_> = persisted
            .iter()
            .filter(|event| event.kind == EventKind::ToolStarted)
            .collect();
        assert_eq!(starts.len(), 1);
        let finish = persisted
            .iter()
            .find(|event| event.kind == EventKind::ToolFinished)
            .expect("one tool_finished");
        assert_eq!(finish.data["input"], serde_json::json!({"step": 3}));
        assert_eq!(persisted.len(), 2);

        map_event(
            "ses_1",
            HarnessEvent::TurnFinished {
                stop_reason: Some("end_turn".into()),
                usage: None,
            },
            &mut tracker,
            root,
        );
        let next_turn = map_event(
            "ses_1",
            HarnessEvent::ToolStarted {
                id: "call-1".into(),
                name: "edit".into(),
                input: serde_json::json!({"fresh": true}),
                title: None,
            },
            &mut tracker,
            root,
        );
        assert!(
            next_turn.is_some_and(|event| event.kind == EventKind::ToolStarted),
            "each turn gets one tool_started again"
        );
    }
}
