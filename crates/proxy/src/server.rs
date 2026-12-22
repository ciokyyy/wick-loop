use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::Duration;

use api::state::Settings;
use axum::body::{Body, Bytes};
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, Method, Response, StatusCode, Uri};
use axum::routing::{any, get};
use axum::Router;
use prompts::{PinnedPrompts, PromptStore, PromptVars};
use store::{DataRoot, ProjectsStore, SessionsStore};
use wick_core::events::EventBus;
use wick_core::steer::SteerQueues;

use crate::history::{GoldfishPersona, History};
use crate::token::TokenSigner;
use crate::turn::{error_text, handle_generation};
#[doc(hidden)]
pub use crate::turn::{prepare_for_test, PrepareStep, PreparedCorpus};
use crate::wire::WireKind;
pub use crate::ProxyError;
pub const DEFAULT_UPSTREAM: &str = "https://daily-cloudcode-pa.googleapis.com";
pub const DEFAULT_OPENCODE_UPSTREAM: &str = "https://opencode.ai/inference/go";
pub const DEFAULT_CLAUDE_UPSTREAM: &str = "https://api.anthropic.com";
const DEFAULT_ROUND_TIMEOUT: Duration = Duration::from_secs(120);
/// The kernel's limit on unacknowledged data, tied to the round timeout because a quiet stream may
/// stay silent for a whole round. reqwest's own 30 s default outran the 10 s keepalive's backoff and
/// killed healthy quiet streams at ~40 s.
#[cfg(any(target_os = "linux", target_os = "android", target_os = "fuchsia"))]
const UPSTREAM_TCP_USER_TIMEOUT: Duration = DEFAULT_ROUND_TIMEOUT;
/// Extra tries after a connect failure or a gateway status, each waiting one more step.
pub(crate) const DEFAULT_RETRY_BACKOFF: Duration = Duration::from_millis(500);
const MAX_BODY_BYTES: usize = 128 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct ProxyConfig {
    /// Absolute upstream origin, e.g. the Cloud Code CCPA endpoint.
    pub upstream_base: String,
    /// HMAC key for Session tokens. The daemon generates one per run.
    pub token_secret: Vec<u8>,
    /// OpenCode Go origin the pi wires (chat, responses, messages) stream to.
    pub opencode_upstream: String,
    /// Origin the `claude/<path>` route forwards to; tests point it at a fake.
    pub claude_upstream: String,
    /// Replaces every key provider's origin on `x/<id>/…` routes; tests point it at a fake.
    pub provider_origin: Option<String>,
    /// The global skills root: with the Project root it locates a goldfish's persona.
    pub global_skills: Option<std::path::PathBuf>,
    /// The daemon's config root: Global Rules are read from its `RULES.md` every turn.
    pub config_root: Option<std::path::PathBuf>,
    /// How long one upstream round may take to answer or to produce its next chunk.
    pub round_timeout: Duration,
    /// The wait before the first retry of a failed send; the next waits twice as long.
    pub retry_backoff: Duration,
}

impl ProxyConfig {
    pub fn new(token_secret: impl Into<Vec<u8>>) -> Self {
        Self {
            upstream_base: DEFAULT_UPSTREAM.to_string(),
            token_secret: token_secret.into(),
            opencode_upstream: DEFAULT_OPENCODE_UPSTREAM.to_string(),
            claude_upstream: DEFAULT_CLAUDE_UPSTREAM.to_string(),
            provider_origin: None,
            global_skills: None,
            config_root: None,
            round_timeout: DEFAULT_ROUND_TIMEOUT,
            retry_backoff: DEFAULT_RETRY_BACKOFF,
        }
    }

    pub fn with_upstream(mut self, upstream_base: impl Into<String>) -> Self {
        self.upstream_base = upstream_base.into();
        self
    }
}

impl ProxyConfig {
    pub fn with_opencode_upstream(mut self, upstream_base: impl Into<String>) -> Self {
        self.opencode_upstream = upstream_base.into();
        self
    }
}

impl ProxyConfig {
    pub fn with_claude_upstream(mut self, origin: impl Into<String>) -> Self {
        self.claude_upstream = origin.into();
        self
    }

    pub fn with_provider_origin(mut self, origin: impl Into<String>) -> Self {
        self.provider_origin = Some(origin.into());
        self
    }
    pub fn with_global_skills(mut self, global_skills: Option<std::path::PathBuf>) -> Self {
        self.global_skills = global_skills;
        self
    }

    pub fn with_config_root(mut self, config_root: Option<std::path::PathBuf>) -> Self {
        self.config_root = config_root;
        self
    }

    pub fn with_round_timeout(mut self, round_timeout: Duration) -> Self {
        self.round_timeout = round_timeout;
        self
    }

    pub fn with_retry_backoff(mut self, retry_backoff: Duration) -> Self {
        self.retry_backoff = retry_backoff;
        self
    }
}

#[derive(Clone)]
pub struct ProxyState {
    pub(crate) inner: Arc<ProxyInner>,
}

pub(crate) struct ProxyInner {
    pub(crate) config: ProxyConfig,
    signer: TokenSigner,
    pub(crate) sessions: SessionsStore,
    projects: ProjectsStore,
    pub(crate) data_root: DataRoot,
    prompts: Arc<PromptStore>,
    pub(crate) models: Arc<api::models::ModelCatalogue>,
    pub(crate) events: Arc<EventBus>,
    pub(crate) steers: SteerQueues,
    pub(crate) client: reqwest::Client,
    pub(crate) settings: Arc<tokio::sync::RwLock<Settings>>,
    runtimes: RwLock<HashMap<String, Arc<SessionRuntime>>>,
}

pub(crate) struct SessionRuntime {
    pub(crate) pins: PinnedPrompts,
    /// Frozen skill catalog and pinned reviewer instructions, read once per Session runtime.
    pub(crate) catalog: String,
    pub(crate) subagent_role: Option<String>,
    pub(crate) goldfish: Option<GoldfishPersona>,
    pub(crate) project_root: Option<std::path::PathBuf>,
    pub(crate) config_root: Option<std::path::PathBuf>,
    /// Every history guard, behind the one lock so a request, a fold and a steer cannot interleave.
    history: Mutex<History>,
    /// Set by an emergency nudge; while set, every outgoing request truncates its older large
    /// results, so the truncated prefix stays byte-identical. Cleared by a fold or a reset.
    /// In memory only: a restarted proxy starts clear.
    pub(crate) emergency_truncated: AtomicBool,
    /// Written by the streaming usage capture, read by the nudge: outside the lock so neither waits.
    pub(crate) last_input_tokens: AtomicU64,
}

impl SessionRuntime {
    fn new(
        pins: PinnedPrompts,
        spill_dir: std::path::PathBuf,
        splices_file: std::path::PathBuf,
    ) -> Result<Self, ProxyError> {
        let catalog = std::fs::read_to_string(splices_file.with_file_name("skill-catalog.md"))
            .unwrap_or_default();
        Ok(Self {
            pins,
            catalog,
            subagent_role: None,
            goldfish: None,
            project_root: None,
            config_root: None,
            history: Mutex::new(History::open(&spill_dir, &splices_file)?),
            emergency_truncated: AtomicBool::new(false),
            last_input_tokens: AtomicU64::new(0),
        })
    }

    pub(crate) fn history(&self) -> Result<MutexGuard<'_, History>, ProxyError> {
        self.history.lock().map_err(|_| ProxyError::Lock)
    }
}

impl ProxyState {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        config: ProxyConfig,
        sessions: SessionsStore,
        projects: ProjectsStore,
        data_root: DataRoot,
        prompts: Arc<PromptStore>,
        models: Arc<api::models::ModelCatalogue>,
        events: Arc<EventBus>,
        steers: SteerQueues,
        settings: Arc<tokio::sync::RwLock<Settings>>,
    ) -> Self {
        let signer = TokenSigner::new(config.token_secret.clone());
        Self {
            inner: Arc::new(ProxyInner {
                config,
                signer,
                sessions,
                projects,
                data_root,
                prompts,
                models,
                events,
                steers,
                client: upstream_client(),
                settings,
                runtimes: RwLock::new(HashMap::new()),
            }),
        }
    }

    pub fn prompts(&self) -> Arc<PromptStore> {
        Arc::clone(&self.inner.prompts)
    }

    /// The context window of the Session's model, `None` when the catalogue does not know it.
    pub async fn context_window(&self, session_id: &str) -> Option<usize> {
        let meta = self.inner.sessions.get(session_id).await?;
        self.inner.models.window(&meta.model).await
    }

    pub fn token_for(&self, session_id: &str) -> String {
        self.inner.signer.sign(session_id)
    }

    /// The Session's harness conversation started over, so the splices and
    /// compressed blocks stored for the old one no longer fit its history.
    pub async fn reset_history(&self, session_id: &str) -> Result<(), ProxyError> {
        let runtime = self.runtime(session_id).await?;
        runtime.emergency_truncated.store(false, Ordering::Relaxed);
        let mut history = runtime.history()?;
        history.reset()
    }

    /// Reloads disk compression state into the cached runtime, if the Session has one.
    pub async fn reload_history(&self, session_id: &str) -> Result<(), ProxyError> {
        if let Some(runtime) = self.cached_runtime(session_id)? {
            runtime.history()?.reload_from_disk()?;
        }
        Ok(())
    }

    pub(crate) async fn runtime(
        &self,
        session_id: &str,
    ) -> Result<Arc<SessionRuntime>, ProxyError> {
        if let Some(runtime) = self.cached_runtime(session_id)? {
            return Ok(runtime);
        }

        let meta = self
            .inner
            .sessions
            .get(session_id)
            .await
            .ok_or(ProxyError::UnknownSession)?;
        let project = self.inner.projects.get(&meta.project_id).await;
        let level = self
            .inner
            .settings
            .read()
            .await
            .ponytail_default_level
            .clone();
        let vars = PromptVars {
            project_name: project.as_ref().map(|p| p.name.clone()).unwrap_or_default(),
            project_root: project
                .as_ref()
                .map(|p| p.root.to_string_lossy().to_string())
                .unwrap_or_default(),
            level,
            date: String::new(),
            session_id: session_id.to_string(),
            ..Default::default()
        };
        let pins = PinnedPrompts::pin(&self.inner.prompts, &vars)?;
        let hashes = pins.hashes();
        if meta.prompt_hashes != hashes {
            // A resumed Session cannot recover text pinned by a previous
            // process, so it records the text it pins now.
            let _ = self
                .inner
                .sessions
                .set_prompt_hashes(session_id, hashes)
                .await;
        }
        let spill = self.inner.data_root.session_spill_dir(session_id);
        let splices = self.inner.data_root.session_splices_file(session_id);
        let mut runtime = SessionRuntime::new(pins, spill, splices)?;
        runtime.project_root = project.as_ref().map(|p| p.root.clone());
        runtime.config_root = self.inner.config.config_root.clone();
        if let Some(reviewer) = &meta.reviewer {
            runtime.subagent_role = Some(reviewer.role.clone());
            if let (true, Some(persona)) = (reviewer.role == "goldfish", &reviewer.persona) {
                runtime.goldfish = Some(GoldfishPersona {
                    id: persona.clone(),
                    global_skills: self.inner.config.global_skills.clone(),
                    project_root: project.as_ref().map(|p| p.root.clone()).unwrap_or_default(),
                });
            }
            if reviewer.is_reviewer() {
                let id = match reviewer.role.as_str() {
                    "spec" => prompts::REVIEWER_SPEC,
                    "design" => prompts::REVIEWER_DESIGN,
                    _ => prompts::REVIEWER_STANDARDS,
                };
                runtime.catalog.push_str("\n\n");
                runtime
                    .catalog
                    .push_str(runtime.pins.text(id).unwrap_or_default());
            }
        }
        let runtime = Arc::new(runtime);

        let mut runtimes = self.inner.runtimes.write().map_err(|_| ProxyError::Lock)?;
        Ok(runtimes
            .entry(session_id.to_string())
            .or_insert(runtime)
            .clone())
    }

    fn cached_runtime(&self, session_id: &str) -> Result<Option<Arc<SessionRuntime>>, ProxyError> {
        Ok(self
            .inner
            .runtimes
            .read()
            .map_err(|_| ProxyError::Lock)?
            .get(session_id)
            .cloned())
    }
}

pub fn router(state: ProxyState) -> Router {
    Router::new()
        .route("/health", get(|| async { "ok" }))
        .route("/proxy/{token}/{*rest}", any(handler))
        .with_state(state)
}

async fn handler(
    State(state): State<ProxyState>,
    Path((token, rest)): Path<(String, String)>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Body,
) -> Response<Body> {
    match dispatch(state, token, rest, method, uri, headers, body).await {
        Ok(response) => response,
        Err(error) => error_response(&error),
    }
}

async fn dispatch(
    state: ProxyState,
    token: String,
    rest: String,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Body,
) -> Result<Response<Body>, ProxyError> {
    let session_id = state.inner.signer.verify(&token)?;
    let body = axum::body::to_bytes(body, MAX_BODY_BYTES)
        .await
        .map_err(|_| ProxyError::BodyTooLarge)?;

    let config = &state.inner.config;
    let (base, path, wire) = if let Some(path) = rest.strip_prefix("claude/") {
        // The Claude CLI's own credential passes through; only the generation path is a wire.
        let wire = (path == "v1/messages").then_some(WireKind::Anthropic);
        (config.claude_upstream.clone(), path.to_string(), wire)
    } else {
        match provider_route(config, &rest)? {
            Some((origin, path)) => {
                let wire = WireKind::from_rest(&path).map(|(wire, _)| wire);
                (origin, path, wire)
            }
            None => match WireKind::from_rest(&rest) {
                Some((wire, Some(pi_path))) => {
                    (config.opencode_upstream.clone(), pi_path, Some(wire))
                }
                Some((wire, None)) => (config.upstream_base.clone(), rest, Some(wire)),
                None => (config.upstream_base.clone(), rest, None),
            },
        }
    };
    let Some(wire) = wire else {
        return forward_plain(&state, &method, &base, &path, uri.query(), &headers, body).await;
    };
    let encoding = headers
        .get(header::CONTENT_ENCODING)
        .and_then(|value| value.to_str().ok());
    let body = crate::encoding::decode(encoding, body, MAX_BODY_BYTES)?;
    handle_generation(
        &state,
        &session_id,
        wire,
        &base,
        &path,
        uri.query(),
        &headers,
        body,
    )
    .await
}

/// `x/<provider>/<path>` -> the provider's origin and `<path>`; `None` for any other route.
fn provider_route(
    config: &ProxyConfig,
    rest: &str,
) -> Result<Option<(String, String)>, ProxyError> {
    let Some(tail) = rest.strip_prefix("x/") else {
        return Ok(None);
    };
    let (id, path) = tail.split_once('/').unwrap_or((tail, ""));
    let provider = wick_core::providers::proxy_provider(id)
        .ok_or_else(|| ProxyError::UnknownProvider(id.to_string()))?;
    let origin = config
        .provider_origin
        .clone()
        .unwrap_or_else(|| provider.split().0.to_string());
    Ok(Some((origin, path.to_string())))
}

/// The OpenCode Go path for a pi wire, by the request path suffix pi appends
/// to its base URL; `None` for everything else (Cloud Code, plain forwards).
#[cfg(test)]
fn pi_upstream_path(rest: &str) -> Option<String> {
    if rest.ends_with("/chat/completions") {
        Some("openai/v1/chat/completions".to_string())
    } else if rest.ends_with("/responses") {
        Some("openai/v1/responses".to_string())
    } else if rest.ends_with("/messages") {
        Some("anthropic/v1/messages".to_string())
    } else {
        rest.strip_prefix("v1/models/")
            .map(|model| format!("google/v1beta/models/{model}"))
    }
}

async fn forward_plain(
    state: &ProxyState,
    method: &Method,
    base: &str,
    path: &str,
    query: Option<&str>,
    headers: &HeaderMap,
    body: Bytes,
) -> Result<Response<Body>, ProxyError> {
    let url = upstream_url(base, path, query);
    let mut request = state.inner.client.request(method.clone(), url);
    for (name, value) in headers {
        if is_hop_by_hop(name.as_str()) {
            continue;
        }
        request = request.header(name.as_str(), value.as_bytes());
    }
    let response = request.body(body).send().await?;
    let status = axum_status(response.status());
    let content_type = header_value(response.headers(), header::CONTENT_TYPE.as_str());
    let bytes = response.bytes().await?;
    Ok(response_with(status, content_type.as_deref(), bytes))
}

fn upstream_client() -> reqwest::Client {
    let builder = reqwest::Client::builder()
        .tcp_keepalive(Some(Duration::from_secs(10)))
        .pool_idle_timeout(Some(Duration::from_secs(20)));
    #[cfg(any(target_os = "linux", target_os = "android", target_os = "fuchsia"))]
    let builder = builder.tcp_user_timeout(Some(UPSTREAM_TCP_USER_TIMEOUT));
    builder.build().unwrap_or_else(|error| {
        tracing::warn!(%error, "upstream client keepalives rejected; using defaults");
        reqwest::Client::new()
    })
}

pub(crate) fn upstream_url(base: &str, rest: &str, query: Option<&str>) -> String {
    let mut url = format!(
        "{}/{}",
        base.trim_end_matches('/'),
        rest.trim_start_matches('/')
    );
    if let Some(query) = query.filter(|query| !query.is_empty()) {
        url.push('?');
        url.push_str(query);
    }
    url
}

pub(crate) fn is_hop_by_hop(name: &str) -> bool {
    ["host", "content-length", "accept-encoding"]
        .iter()
        .any(|hop| name.eq_ignore_ascii_case(hop))
}

pub(crate) fn axum_status(status: reqwest::StatusCode) -> StatusCode {
    StatusCode::from_u16(status.as_u16()).unwrap_or(StatusCode::BAD_GATEWAY)
}

pub(crate) fn header_value(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
}

pub(crate) fn response_with(
    status: StatusCode,
    content_type: Option<&str>,
    bytes: Bytes,
) -> Response<Body> {
    let mut builder = Response::builder().status(status);
    if let Some(content_type) = content_type {
        builder = builder.header(header::CONTENT_TYPE, content_type);
    }
    builder
        .body(Body::from(bytes))
        .unwrap_or_else(|_| Response::new(Body::empty()))
}

fn error_response(error: &ProxyError) -> Response<Body> {
    let status = match error {
        ProxyError::Token(_) | ProxyError::UnknownSession => StatusCode::UNAUTHORIZED,
        ProxyError::Json(_) | ProxyError::NoContents => StatusCode::BAD_REQUEST,
        ProxyError::BodyTooLarge | ProxyError::Encoding(crate::encoding::Error::TooLarge) => {
            StatusCode::PAYLOAD_TOO_LARGE
        }
        ProxyError::Encoding(_) => StatusCode::BAD_REQUEST,
        ProxyError::UnknownProvider(_) => StatusCode::NOT_FOUND,
        ProxyError::Prompt(_)
        | ProxyError::ToolRoundLimit
        | ProxyError::Timeout
        | ProxyError::Splice(_)
        | ProxyError::Compression(_)
        | ProxyError::Persona(_)
        | ProxyError::Lock => StatusCode::BAD_GATEWAY,
        ProxyError::Upstream(_) | ProxyError::UpstreamStatus(_) => StatusCode::BAD_GATEWAY,
    };
    response_with(
        status,
        Some("text/plain; charset=utf-8"),
        Bytes::from(error_text(error)),
    )
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
