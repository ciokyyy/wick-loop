#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
#![recursion_limit = "256"]
//! Daemon composition root: stores, prompts, API, proxy, tools and the agy
//! harness. The `wick` binary crate is a thin CLI over this module.

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::Read;
use std::net::IpAddr;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use api::plugins::PluginController;
use api::AppState;
use axum::body::Body;
use axum::http::{header, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::Router;
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};
use harness::HarnessRouter;
use harness_agy::AgyHarness;
use harness_claude::ClaudeHarness;
use harness_pi::PiHarness;
use prompts::{PromptStore, PromptWatcher};
use proxy::{ProxyConfig, ProxyState};
use serde_json::Value;
use store::{DataRoot, ProjectsStore, SessionsStore};
use tools::{mcp_host::McpHost, McpServer, ToolConfig, Toolbox};
use wick_core::events::{EventBus, EventKind, SessionEvent};

pub mod binaries;
pub mod claude_login;
pub mod codex;
pub mod digest;
pub mod ext_plugins;
pub mod figcraft;
pub mod harnesses;
pub mod idle;
pub mod launch;
pub mod login;
mod pidev;
pub mod plugins;
pub mod runner;
mod titles;
pub mod tooldisplay;
pub mod update;
mod usage;

pub use launch::{LaunchParams, SessionLaunch};

/// Where the three built-in harness binaries live: the environment override, the data root, or
/// the bare name the spawn searches on PATH.
pub(crate) struct BinPaths {
    pub(crate) agy: PathBuf,
    pub(crate) pi: PathBuf,
    pub(crate) claude: PathBuf,
}

pub(crate) fn resolve_bin_paths(data_root: &std::path::Path) -> BinPaths {
    BinPaths {
        agy: resolve_bin(
            "WICK_AGY_BIN",
            data_root,
            "agy-acp/1.5.2/agy_acp_server.par",
            "agy",
        ),
        pi: resolve_bin("WICK_PI_BIN", data_root, "pi/v0.12.77/pi", "pi"),
        claude: resolve_bin(
            "WICK_CLAUDE_BIN",
            data_root,
            "claude/2.1.354/claude",
            "claude",
        ),
    }
}

const CLAUDE_CATALOG_URL: &str = "https://downloads.claude.ai/model-catalog/v1/catalog.json";

/// Fetches the catalogue Claude Code publishes for its model picker, so new
/// models appear without a daemon release.
struct ClaudeSource;

#[async_trait::async_trait]
impl api::models::Source for ClaudeSource {
    fn name(&self) -> &'static str {
        "claude"
    }

    async fn fetch(&self) -> Result<Vec<api::models::ModelEntry>, api::models::CatalogueError> {
        let doc = reqwest::Client::new()
            .get(CLAUDE_CATALOG_URL)
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| api::models::CatalogueError::new(error.to_string()))?
            .json::<serde_json::Value>()
            .await
            .map_err(|error| api::models::CatalogueError::new(error.to_string()))?;
        let entries = claude_entries(&doc);
        if entries.is_empty() {
            return Err(api::models::CatalogueError::new(
                "claude model catalog listed no models",
            ));
        }
        Ok(entries)
    }
}

fn claude_entries(doc: &Value) -> Vec<api::models::ModelEntry> {
    let Some(config) = doc.pointer("/surfaces/cc/model_selector_config/0") else {
        return Vec::new();
    };
    let mut models = Vec::new();
    for model in config
        .get("models")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if let Some(offered) = model.get("offered_on").and_then(Value::as_array) {
            if !offered
                .iter()
                .any(|surface| surface.as_str() == Some("first_party"))
            {
                continue;
            }
        }
        let Some(id) = model.get("id").and_then(Value::as_str) else {
            continue;
        };
        let runtime = model.get("runtime");
        let efforts = runtime
            .and_then(|runtime| runtime.get("effort_levels"))
            .and_then(Value::as_array)
            .map(|levels| {
                levels
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let context_window = runtime
            .and_then(|runtime| runtime.get("max_input_tokens"))
            .and_then(Value::as_u64)
            .and_then(|tokens| usize::try_from(tokens).ok())
            .unwrap_or(0);
        let name = model.get("name").and_then(Value::as_str).unwrap_or(id);
        models.push(api::models::ModelEntry {
            id: format!("claude/{id}"),
            provider: "claude".to_string(),
            label: format!("Claude {name}"),
            kind: "chat".to_string(),
            efforts,
            image_input: model
                .pointer("/capabilities/mm_images")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            context_window,
            source: "claude".to_string(),
            stale: false,
            updated_at: 0,
            cost: None,
        });
    }
    let mut entries = Vec::new();
    for (alias, target) in config
        .get("provider_alias_targets")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let Some(target_id) = target.get("default").and_then(Value::as_str) else {
            continue;
        };
        let Some(model) = models
            .iter()
            .find(|entry| entry.id.strip_prefix("claude/") == Some(target_id))
        else {
            continue;
        };
        let mut entry = model.clone();
        entry.id = format!("claude/{alias}");
        entry.label = format!("{} (latest)", model.label);
        entries.push(entry);
    }
    entries.extend(models);
    entries
}

struct AgySource {
    harness: Arc<AgyHarness>,
}

#[async_trait::async_trait]
impl api::models::Source for AgySource {
    fn name(&self) -> &'static str {
        "agy"
    }

    async fn fetch(&self) -> Result<Vec<api::models::ModelEntry>, api::models::CatalogueError> {
        let models = self
            .harness
            .models()
            .await
            .map_err(|error| api::models::CatalogueError::new(error.to_string()))?;
        Ok(models
            .into_iter()
            .map(|model| api::models::ModelEntry {
                id: model.id,
                provider: "agy".to_string(),
                label: model.label,
                kind: "chat".to_string(),
                efforts: model.efforts,
                image_input: model.image_input,
                context_window: model.context_window,
                source: "agy".to_string(),
                stale: false,
                updated_at: 0,
                cost: None,
            })
            .collect())
    }
}

struct PiSource {
    harness: Arc<PiHarness>,
    pi_models_cache: PathBuf,
}

#[async_trait::async_trait]
impl api::models::Source for PiSource {
    fn name(&self) -> &'static str {
        "pi"
    }

    async fn fetch(&self) -> Result<Vec<api::models::ModelEntry>, api::models::CatalogueError> {
        if let Err(error) =
            pidev::refresh(&self.pi_models_cache, &self.harness.provider_ids()).await
        {
            tracing::warn!(%error, "pi.dev model list refresh failed; keeping the cached list");
        }
        let models = self
            .harness
            .catalogue()
            .await
            .map_err(|error| api::models::CatalogueError::new(error.to_string()))?;
        let costs = load_pi_costs(&self.pi_models_cache);
        Ok(models
            .into_iter()
            .map(|model| api::models::ModelEntry {
                cost: costs.get(&model.id).cloned(),
                id: model.id,
                provider: model.provider,
                label: model.label,
                kind: "chat".to_string(),
                efforts: model.efforts,
                image_input: model.image_input,
                context_window: model.context_window,
                source: "pi".to_string(),
                stale: false,
                updated_at: 0,
            })
            .collect())
    }
}

fn load_pi_costs(path: &std::path::Path) -> HashMap<String, api::models::ModelCostDto> {
    let Some(root) = std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
    else {
        return HashMap::new();
    };
    let mut costs = HashMap::new();
    for (provider, models) in root.as_object().into_iter().flatten() {
        for model in models.as_array().into_iter().flatten() {
            let Some(id) = model.get("id").and_then(|value| value.as_str()) else {
                continue;
            };
            let Some(cost) = model.get("cost").filter(|value| value.is_object()) else {
                continue;
            };
            let price = |key: &str| {
                cost.get(key)
                    .and_then(|value| value.as_f64())
                    .unwrap_or(0.0)
            };
            costs.insert(
                format!("{provider}/{id}"),
                api::models::ModelCostDto {
                    input_per_m: price("input"),
                    output_per_m: price("output"),
                    cache_read_per_m: price("cacheRead"),
                    cache_write_per_m: price("cacheWrite"),
                },
            );
        }
    }
    costs
}

#[derive(Clone, Debug)]
pub struct Config {
    pub port: u16,
    pub host: String,
    pub data_root: PathBuf,
    pub config_root: PathBuf,
    pub global_skills: PathBuf,
    pub upstream: Option<String>,
    pub allow_remote: bool,
    pub idle_timeout: std::time::Duration,
    pub base_url: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            port: 3000,
            host: "127.0.0.1".to_string(),
            data_root: default_data_root(),
            config_root: default_config_root(),
            global_skills: default_global_skills(),
            upstream: None,
            allow_remote: false,
            idle_timeout: idle::DEFAULT_IDLE_TIMEOUT,
            base_url: None,
        }
    }
}

impl Config {
    pub fn validate(&self) -> anyhow::Result<()> {
        if !is_loopback(&self.host) && !self.allow_remote {
            anyhow::bail!(
                "host {} is not loopback; pass --allow-remote to bind it",
                self.host
            );
        }
        Ok(())
    }

    pub fn from_cli(cli: &Cli) -> Self {
        let mut config = Self::default();
        if let Some(port) = cli.port {
            config.port = port;
        }
        if let Some(host) = &cli.host {
            config.host = host.clone();
        }
        if let Some(data_root) = &cli.data_root {
            config.data_root = data_root.clone();
        }
        if let Some(config_root) = &cli.config_root {
            config.config_root = config_root.clone();
        }
        config.upstream = cli.upstream.clone();
        config.allow_remote = cli.allow_remote;
        if let Some(minutes) = cli.idle_timeout_minutes {
            config.idle_timeout = std::time::Duration::from_secs(minutes * 60);
        }
        config.base_url = cli.base_url.clone();
        config
    }
}

/// Save `--base-url` once, when settings hold none; a stored value always wins.
async fn seed_base_url(config: &Config, state: &api::AppState) -> anyhow::Result<()> {
    let Some(flag) = config.base_url.as_deref() else {
        return Ok(());
    };
    let flag = api::state::normalize_base_url(flag).map_err(|error| anyhow::anyhow!("{error}"))?;
    let mut settings = state.settings.write().await;
    if settings.base_url.is_empty() {
        settings.base_url = flag;
        api::state::save_settings(state.data_root.root(), &settings)
            .map_err(|error| anyhow::anyhow!("{error}"))?;
    } else if settings.base_url != flag {
        tracing::warn!(
            base_url = %settings.base_url,
            ignored = %flag,
            "settings.json already holds base_url; ignoring --base-url"
        );
    }
    Ok(())
}

pub fn default_data_root() -> PathBuf {
    home().join(".local/share/wick-loop")
}

pub fn default_config_root() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home().join(".config"))
        .join("wick-loop")
}

pub fn default_global_skills() -> PathBuf {
    home().join(".agents/skills")
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn resolve_bin(env_var: &str, data_root: &std::path::Path, rel: &str, fallback: &str) -> PathBuf {
    if let Some(bin) = std::env::var_os(env_var) {
        return PathBuf::from(bin);
    }
    for root in [data_root.to_path_buf(), default_data_root()] {
        let candidate = root.join(rel);
        if candidate.is_file() {
            return candidate;
        }
    }
    PathBuf::from(fallback)
}

fn is_loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<IpAddr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false)
}

#[derive(Debug, Parser)]
#[command(name = "wick", about = "wick-loop daemon")]
pub struct Cli {
    #[arg(long)]
    pub port: Option<u16>,
    #[arg(long)]
    pub host: Option<String>,
    #[arg(long)]
    pub data_root: Option<PathBuf>,
    #[arg(long)]
    pub config_root: Option<PathBuf>,
    #[arg(long)]
    pub upstream: Option<String>,
    #[arg(long)]
    pub allow_remote: bool,
    /// Address a browser reaches the daemon at, for share links and the design view.
    #[arg(long, env = "WICK_BASE_URL")]
    pub base_url: Option<String>,
    /// Minutes a Session may sit idle before its harness is closed; it resumes on its next message.
    #[arg(long)]
    pub idle_timeout_minutes: Option<u64>,
    #[arg(long, env = "WICK_WEB_DIR")]
    pub web_dir: Option<PathBuf>,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Clone, Debug, Subcommand)]
pub enum Command {
    /// Serve one Session's tools over MCP stdio.
    Mcp {
        #[arg(long)]
        root: PathBuf,
        #[arg(long)]
        spill: PathBuf,
        /// Global skills root, readable beyond the project root; omit for none.
        #[arg(long)]
        global_skills: Option<PathBuf>,
        /// A skill root of an enabled plugin, readable like the global root; repeat per plugin.
        #[arg(long)]
        plugin_skills: Vec<PathBuf>,
        /// Comma-separated names of the Project's enabled tools; empty hides every gated server.
        #[arg(long)]
        project_tools: Option<String>,
        /// Comma-separated names of the Project's switched-off MCP servers.
        #[arg(long)]
        disabled_mcp: Option<String>,
        #[arg(long)]
        disabled_builtin: Option<String>,
    },
    /// Write LLM-free facts about recent Sessions, for the retro skill.
    Digest {
        /// Unix milliseconds; only Sessions updated after this count.
        #[arg(long)]
        since: Option<u64>,
        /// Sessions to show, oldest first; defaults to 20.
        #[arg(long)]
        limit: Option<usize>,
        /// Digest this one Session and ignore `--since` and `--limit`.
        #[arg(long)]
        session: Option<String>,
        /// Write `index.md` and one file per Session here instead of stdout.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Install the newest release under `releases/` and switch `current` to it.
    Update {
        /// Release manifest; defaults to WICK_UPDATE_URL or the GitHub release.
        #[arg(long)]
        manifest: Option<String>,
        /// Session to resume once the new binary starts.
        #[arg(long)]
        session: Option<String>,
        /// Report the version available without installing it.
        #[arg(long)]
        check: bool,
        /// Point `current` at the release before it instead of fetching one.
        #[arg(long)]
        rollback: bool,
        /// Install a binary already on this machine (a local build), one version up; the last
        /// number steps by one unless `--major` is given.
        #[arg(long)]
        file: Option<PathBuf>,
        /// Step the first number instead of the last: 0.0.12 becomes 1.0.0.
        #[arg(long)]
        major: bool,
        /// Print the version the next release would carry, then exit.
        #[arg(long)]
        next_version: bool,
    },
}

pub type EmbeddedAssetFn = fn(&str) -> Option<Cow<'static, [u8]>>;

#[derive(Clone)]
struct WebAssetSource {
    explicit_dir: Option<PathBuf>,
    embedded: Option<EmbeddedAssetFn>,
}

pub struct Daemon {
    config: Config,
    pub data_root: DataRoot,
    pub projects: ProjectsStore,
    pub sessions: SessionsStore,
    pub prompts: Arc<PromptStore>,
    pub app_state: AppState,
    pub proxy_state: ProxyState,
    pub mcp_host: Arc<McpHost>,
    harness: Arc<HarnessRouter>,
    _plugins: Arc<plugins::PluginManager>,
    _watcher: PromptWatcher,
    web_assets: WebAssetSource,
    resume: Vec<(Arc<runner::SessionRunner>, String, String)>,
}

async fn sync_project_docs(projects: &ProjectsStore) {
    for project in projects.list_all().await {
        if !project.removed && project.kind == store::projects::ProjectKind::Project {
            if let Err(error) = api::project_docs::startup_sync(&project.root).await {
                tracing::warn!(project = %project.id, %error, "project docs startup sync failed");
            }
        }
    }
}

impl Daemon {
    pub async fn open(config: Config) -> anyhow::Result<Self> {
        config.validate()?;
        let data_root = DataRoot::new(config.data_root.clone());
        data_root.ensure_layout().await?;
        std::fs::create_dir_all(config.config_root.join("prompts"))?;

        let projects = ProjectsStore::load(data_root.projects_file()).await?;
        let sessions = SessionsStore::load(data_root.clone()).await?;
        sync_project_docs(&projects).await;
        let prompts = Arc::new(PromptStore::new(config.config_root.join("prompts")));
        let watcher = prompts::watch(Arc::clone(&prompts), Duration::from_millis(500), |error| {
            tracing::warn!(%error, "prompt reload failed; keeping last good text");
        });
        let events = Arc::new(EventBus::default());
        let bins = resolve_bin_paths(&config.data_root);
        let accounts_dir = config.config_root.join("accounts/agy");
        let agy_harness = Arc::new(AgyHarness::new(
            bins.agy.clone(),
            accounts_dir.join("default"),
        ));
        let keys_file = config.config_root.join("keys.json");
        let pi_auth = config.config_root.join("pi/agent/auth.json");
        let pi_models_cache = data_root.root().join("models/pi-dev.json");
        let pi_harness = Arc::new(
            PiHarness::new(
                bins.pi,
                data_root.root().join("pi-homes"),
                keys_file.clone(),
            )
            .with_auth(pi_auth.clone())
            .with_extra_models(pi_models_cache.clone()),
        );
        let claude_homes = data_root.root().join("claude-homes");
        let claude_harness = Arc::new(ClaudeHarness::new(
            bins.claude.clone(),
            claude_homes.clone(),
        ));
        let models = Arc::new(api::models::ModelCatalogue::new(
            data_root.model_catalogue_file(),
            vec![
                Arc::new(AgySource {
                    harness: Arc::clone(&agy_harness),
                }),
                Arc::new(PiSource {
                    harness: Arc::clone(&pi_harness),
                    pi_models_cache,
                }),
                Arc::new(ClaudeSource),
            ],
        ));
        McpHost::adopt_orphans(&config.data_root);
        tools::orphans::adopt_orphans(&config.data_root.join("ext-plugins"));
        let reaped = tools::browser::reap_orphans();
        tracing::info!(reaped, "killed orphaned headless browsers");
        let mcp_host = Arc::new(McpHost::new(
            Some(config.config_root.join("mcp.json")),
            config.config_root.clone(),
            config.data_root.clone(),
        ));
        let mut app_state = AppState::with_prompts(
            data_root.clone(),
            projects.clone(),
            sessions.clone(),
            Arc::clone(&events),
            Arc::clone(&prompts),
        )
        .with_models(models)
        .with_tool_keys_file(config.config_root.join("tool-keys.json"))
        .with_config_root(config.config_root.clone())
        .with_figcraft(config.config_root.join("mcp.json"))
        .with_mcp_host(Arc::clone(&mcp_host))
        .with_global_skills(config.global_skills.clone())
        .with_groq_keys(keys_file.clone(), api::transcribe::GROQ_URL)
        .with_binaries(Arc::new(binaries::BinariesChecker::new(&config.data_root)))
        .with_build_version(crate::update::VERSION);
        app_state.models.spawn_refresher();
        seed_base_url(&config, &app_state).await?;

        let updated = announce_update(&app_state, &events, &data_root).await;
        let _ = figcraft::ensure(&config.config_root);
        let mut proxy_config = ProxyConfig::new(random_secret())
            .with_global_skills(Some(config.global_skills.clone()))
            .with_config_root(Some(config.config_root.clone()));
        if let Some(upstream) = &config.upstream {
            proxy_config = proxy_config.with_upstream(upstream.clone());
        }
        let proxy_state = ProxyState::new(
            proxy_config,
            sessions.clone(),
            projects.clone(),
            data_root.clone(),
            Arc::clone(&prompts),
            Arc::clone(&app_state.models),
            Arc::clone(&events),
            app_state.steers.clone(),
            Arc::clone(&app_state.settings),
        );

        let account_home = accounts_dir.join("default");
        let plugin_manager = Arc::new(plugins::PluginManager::new(
            &config,
            Arc::clone(&events),
            Arc::clone(&mcp_host),
            agy_harness,
            pi_harness,
            claude_harness,
            account_home.clone(),
        )?);
        let service_flags = plugin_manager.service_flags();
        let harness = plugin_manager.harness_router();
        plugin_manager.reconcile_mcp()?;
        plugin_manager
            .provision_apps(ext_plugins::AppStores {
                projects: projects.clone(),
                sessions: sessions.clone(),
                steers: app_state.steers.clone(),
            })
            .await?;
        let login = Arc::new(
            login::AgyLogin::new(accounts_dir, bins.agy)
                .with_keys(keys_file.clone())
                .with_pi_auth(pi_auth.clone())
                .with_claude(claude_login::ClaudeLogin::new(bins.claude, claude_homes)),
        );
        let proxy_base = format!("http://{}:{}", config.host, config.port);
        let runner = Arc::new(
            runner::SessionRunner::new(
                harness.clone(),
                sessions.clone(),
                projects.clone(),
                data_root.clone(),
                Arc::clone(&events),
                app_state.steers.clone(),
                proxy_state.clone(),
                proxy_base,
                Arc::clone(&app_state.event_logs),
            )
            .with_titles(titles::Titles::new(
                sessions.clone(),
                Arc::clone(&app_state.settings),
                Arc::clone(&events),
                keys_file,
                pi_auth,
                Arc::clone(&service_flags.titles),
            ))
            .with_titles_enabled(Arc::clone(&service_flags.titles))
            .with_supervision(Arc::clone(&service_flags.supervision))
            .with_plugins(plugin_manager.clone())
            .with_models(Arc::clone(&app_state.models))
            .with_config_root(config.config_root.clone())
            .with_global_skills(config.global_skills.clone())
            .with_prompts(Arc::clone(&prompts))
            .with_idle_timeout(config.idle_timeout),
        );
        runner.watch_updates();
        runner.watch_idle();
        runner.watch_background();
        let resume = updated.map_or_else(Vec::new, |pending| {
            let mut resume = Vec::new();
            if let Some(session) = pending.session.clone() {
                resume.push((
                    Arc::clone(&runner),
                    session,
                    update::resume_prompt(&pending),
                ));
            }
            for session in &pending.also {
                resume.push((Arc::clone(&runner), session.clone(), "continue".to_string()));
            }
            resume
        });
        app_state = app_state
            .with_driver(runner)
            .with_provider_login(login)
            .with_plugins(plugin_manager.clone());
        api::persist::spawn_persister(app_state.clone());
        let _ = app_state.supervisor.start(app_state.clone());
        api::push::watch(app_state.clone());

        spawn_archival_sweep(data_root.clone(), sessions.clone());

        Ok(Self {
            config,
            data_root,
            projects,
            sessions,
            prompts,
            app_state,
            mcp_host,
            proxy_state,
            harness,
            _plugins: plugin_manager,
            _watcher: watcher,
            web_assets: WebAssetSource {
                explicit_dir: None,
                embedded: None,
            },
            resume,
        })
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn plugins(&self) -> Arc<plugins::PluginManager> {
        Arc::clone(&self._plugins)
    }

    pub fn with_build_version(mut self, version: impl Into<String>) -> Self {
        self.app_state.build_version = version.into();
        self
    }

    pub fn with_web_dir(mut self, dir: Option<PathBuf>) -> Self {
        self.web_assets.explicit_dir = dir;
        self
    }

    pub fn with_embedded_assets(mut self, assets: Option<EmbeddedAssetFn>) -> Self {
        self.web_assets.embedded = assets;
        self
    }

    pub fn set_bound_port(&self, port: u16) -> anyhow::Result<()> {
        self._plugins.set_bound_port(port)
    }

    pub fn prompts(&self) -> Arc<PromptStore> {
        Arc::clone(&self.prompts)
    }

    pub fn reload_prompts(&self) {
        for error in self.prompts.reload() {
            tracing::warn!(%error, "prompt reload failed; keeping last good text");
        }
    }

    pub fn token_for(&self, session_id: &str) -> String {
        self.proxy_state.token_for(session_id)
    }

    pub fn harness(&self) -> &dyn harness::Harness {
        self.harness.as_ref()
    }

    pub fn router(&self) -> Router {
        let figcraft = Router::new()
            .nest_service(
                "/figcraft",
                tower_http::services::ServeDir::new("/usr/local/share/figcraft"),
            )
            .layer(axum::middleware::from_fn(api::plugins::require_figcraft(
                self.app_state.clone(),
            )));
        let craft = Router::new()
            .nest_service(
                "/craft",
                tower_http::services::ServeDir::new(tools::craft::web_root()),
            )
            .layer(axum::middleware::from_fn(api::plugins::require_plugin(
                "plugin.craft",
                self.app_state.clone(),
            )));
        let ext = Router::new()
            .route(
                "/ext/{plugin_id}/{*rest}",
                axum::routing::any(api::ext_proxy::proxy),
            )
            .with_state(self.app_state.clone());
        let web_assets = self.web_assets.clone();
        api::build_router(self.app_state.clone())
            .merge(figcraft)
            .merge(craft)
            .merge(ext)
            .merge(api::plugin_host::router(self.app_state.clone()))
            .merge(proxy::router(self.proxy_state.clone()))
            .fallback(move |uri: Uri| {
                let web_assets = web_assets.clone();
                async move { static_asset(web_assets, uri).await }
            })
    }

    /// The one launch value both adapters use: the harness wiring and the Toolbox.
    pub async fn session_launch(&self, session_id: &str) -> anyhow::Result<Option<SessionLaunch>> {
        let Some(meta) = self.sessions.get(session_id).await else {
            return Ok(None);
        };
        let Some(project) = self.projects.get(&meta.project_id).await else {
            return Ok(None);
        };
        let image_input = self
            .app_state
            .models
            .image_input(&meta.model)
            .await
            .unwrap_or(true);
        let base_url = format!("http://{}:{}", self.config.host, self.config.port);
        let proxy_token = self.token_for(session_id);
        let mut launch = SessionLaunch::build(LaunchParams {
            data_root: &self.data_root,
            project: &project,
            meta: &meta,
            image_input,
            config_root: Some(self.config.config_root.as_path()),
            global_skills: Some(self.config.global_skills.as_path()),
            base_url: &base_url,
            proxy_token: &proxy_token,
            supervision: self.plugins().service_flags().supervision,
        });
        if !self.plugins().is_enabled("plugin.craft").await {
            launch = launch.without_mcp("figcraft");
        }
        Ok(Some(launch))
    }

    pub async fn toolbox_for(&self, session_id: &str) -> anyhow::Result<Option<Toolbox>> {
        let Some(launch) = self.session_launch(session_id).await? else {
            return Ok(None);
        };
        let toolbox = Toolbox::new(launch.tool_config())?;
        toolbox.flush_notices().await?;
        Ok(Some(toolbox))
    }

    pub async fn mcp_server_for(&self, session_id: &str) -> anyhow::Result<Option<McpServer>> {
        let Some(toolbox) = self.toolbox_for(session_id).await? else {
            return Ok(None);
        };
        Ok(Some(
            McpServer::new(Arc::new(toolbox)).with_descriptions(tool_descriptions(&self.prompts)),
        ))
    }

    async fn close_dead_turns(&self) {
        for meta in self.app_state.sessions.list(None).await {
            if !self
                .resume
                .iter()
                .any(|(_, resumed, _)| *resumed == meta.id)
            {
                let message = "The daemon stopped during this turn.";
                api::close_dead_turn(&self.app_state, &meta, message).await;
            }
        }
    }

    pub async fn serve(self) -> anyhow::Result<()> {
        let _figcraft = if self.plugins().is_enabled("plugin.craft").await {
            match figcraft::start(&self.config.config_root).await {
                Ok(child) => Some(child),
                Err(error) => {
                    tracing::warn!(%error, "FigCraft unavailable");
                    None
                }
            }
        } else {
            None
        };
        let app = self.router();
        let listener = listen(&self.config).await?;
        self._plugins
            .set_bound_port(listener.local_addr()?.port())?;
        warn_if_remote(&self.config);
        self.close_dead_turns().await;
        let recovery = self.app_state.clone();
        tokio::spawn(async move {
            if let Err(error) = recovery.supervisor.recover(&recovery).await {
                tracing::error!(?error, "could not recover reviewer report delivery");
            }
        });
        for (runner, session, prompt) in self.resume.clone() {
            let state = self.app_state.clone();
            tokio::spawn(async move {
                use api::driver::SessionDriver;
                if let Err(error) = runner.wake(&session, &prompt, Vec::new()).await {
                    tracing::warn!(%error, %session, "could not re-prompt the Session after the update");
                    if let Some(meta) = state.sessions.get(&session).await {
                        api::close_dead_turn(&state, &meta, &error).await;
                        if let Err(error) = state.supervisor.recover(&state).await {
                            tracing::warn!(?error, %session, "could not tell its parent");
                        }
                    }
                }
            });
        }
        let mcp_host = Arc::clone(&self.mcp_host);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(30));
            loop {
                tick.tick().await;
                let stopped = mcp_host.stop_idle(Instant::now()).await;
                if stopped > 0 {
                    tracing::info!(stopped, "stopped idle MCP servers");
                }
            }
        });
        axum::serve(listener, app)
            .with_graceful_shutdown(shutdown_signal())
            .await?;
        Ok(())
    }
}

/// The path of this daemon's own binary. Linux appends " (deleted)" to it once
/// a rebuild replaces the file under a running daemon; the new file at the
/// same path is what agy must launch for the tool server.
pub fn daemon_exe() -> Option<PathBuf> {
    std::env::current_exe().ok().map(strip_deleted)
}

fn strip_deleted(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_suffix(" (deleted)") {
        Some(live) => PathBuf::from(live),
        None => path,
    }
}

fn spawn_archival_sweep(data_root: DataRoot, sessions: SessionsStore) {
    store::ArchivalSweeper::new(data_root, sessions, store::ArchivalConfig::default())
        .spawn_scheduler(log_sweep);
}

fn log_sweep(report: Result<store::SweepReport, store::ArchivalError>) {
    match report {
        Ok(report) => sweep_done(&report),
        Err(error) => sweep_failed(&error),
    }
}

fn sweep_done(report: &store::SweepReport) {
    tracing::info!(?report, "archival sweep finished");
}

fn sweep_failed(error: &store::ArchivalError) {
    tracing::warn!(%error, "archival sweep failed");
}

async fn listen(config: &Config) -> anyhow::Result<tokio::net::TcpListener> {
    let addr = format!("{}:{}", config.host, config.port);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!(%addr, "wick daemon listening");
    Ok(listener)
}

fn warn_if_remote(config: &Config) {
    if !is_loopback(&config.host) {
        tracing::warn!(host = %config.host, "daemon bound to a non-loopback address");
    }
}

pub fn tool_descriptions(prompts: &PromptStore) -> HashMap<String, String> {
    prompts::tool_descriptions(prompts)
}

fn mcp_policy(
    project_tools: Option<String>,
    disabled_mcp: Option<String>,
    disabled_builtin: Option<String>,
) -> Option<wick_core::tool_policy::ToolPolicy> {
    let any = project_tools.is_some() || disabled_mcp.is_some() || disabled_builtin.is_some();
    let names = |list: Option<String>| -> Vec<String> {
        list.iter()
            .flat_map(|list| list.split(','))
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_string)
            .collect()
    };
    any.then(|| {
        wick_core::tool_policy::ToolPolicy::from_names(
            names(project_tools),
            names(disabled_mcp),
            names(disabled_builtin),
        )
    })
}

pub async fn run_mcp(
    root: PathBuf,
    spill: PathBuf,
    config_root: PathBuf,
    global_skills: Option<PathBuf>,
    plugin_skills: Vec<PathBuf>,
    tool_policy: Option<wick_core::tool_policy::ToolPolicy>,
) -> anyhow::Result<()> {
    let descriptions = tool_descriptions(&PromptStore::new(config_root.join("prompts")));
    let mut config = mcp_tool_config(root, spill, &config_root, global_skills, tool_policy);
    config.plugin_skills = plugin_skills;
    let toolbox = Toolbox::new(config)?;
    toolbox.flush_notices().await?;
    spawn_rss_watchdog();
    Arc::new(McpServer::new(Arc::new(toolbox)).with_descriptions(descriptions))
        .serve_stdio()
        .await
        .map_err(|error| anyhow::anyhow!("{error}"))
}

pub fn mcp_tool_config(
    root: PathBuf,
    spill: PathBuf,
    config_root: &std::path::Path,
    global_skills: Option<PathBuf>,
    mut tool_policy: Option<wick_core::tool_policy::ToolPolicy>,
) -> ToolConfig {
    let session_url = std::env::var("WICK_SESSION_URL").ok();
    let mcp_host_url = session_url.as_ref().map(|url| format!("{url}/mcp"));
    if plugins::figcraft_disabled(config_root) {
        if let Some(policy) = tool_policy.as_mut() {
            policy.disable_mcp("figcraft");
        }
    }
    ToolConfig {
        env_file: Some(config_root.join("env")),
        tool_keys_file: Some(config_root.join("tool-keys.json")),
        mcp_file: Some(config_root.join("mcp.json")),
        prompts_dir: Some(config_root.join("prompts")),
        tool_policy,
        global_skills,
        session_url,
        mcp_host_url,
        reviewer: std::env::var("WICK_REVIEWER").as_deref() == Ok("1"),
        subagent_role: std::env::var("WICK_SUBAGENT_ROLE")
            .ok()
            .filter(|v| !v.is_empty()),
        image_input: std::env::var("WICK_IMAGE_INPUT").as_deref() != Ok("0"),
        supervision_enabled: std::env::var("WICK_SUPERVISION_ENABLED").as_deref() != Ok("0"),
        max_call_secs: std::env::var("WICK_MAX_CALL_SECS")
            .ok()
            .and_then(|value| value.parse().ok()),
        capture_mcp_output: std::env::var("WICK_CAPTURE_MCP_OUTPUT").as_deref() == Ok("1"),
        project_env: match std::env::var("WICK_PROJECT_ENV") {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|error| {
                tracing::warn!(%error, "ignoring a malformed WICK_PROJECT_ENV");
                Default::default()
            }),
            Err(_) => Default::default(),
        },
        ..ToolConfig::new(root, spill)
    }
}

#[allow(clippy::disallowed_methods)]
fn spawn_rss_watchdog() {
    let cap_mb: u64 = std::env::var("WICK_MCP_RSS_CAP_MB")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(2048);
    if cap_mb == 0 {
        return;
    }
    tokio::spawn(async move {
        let cap_kb = cap_mb * 1024;
        loop {
            tokio::time::sleep(Duration::from_secs(5)).await;
            let me = std::process::id();
            let kb = tree_rss_kb(me);
            if kb > cap_kb {
                eprintln!(
                    "wick mcp RSS guard: {kb} KB exceeds {cap_kb} KB cap; killing server tree"
                );
                for pid in descendant_pids(me) {
                    let _ = std::process::Command::new("kill")
                        .args(["-9", &pid.to_string()])
                        .status();
                }
                std::process::exit(1);
            }
        }
    });
}

fn process_table() -> Vec<(u32, u32, u64)> {
    let mut rows = Vec::new();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return rows;
    };
    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        let Ok(status) = std::fs::read_to_string(entry.path().join("status")) else {
            continue;
        };
        let mut ppid = 0u32;
        let mut rss_kb = 0u64;
        for line in status.lines() {
            if let Some(value) = line.strip_prefix("PPid:") {
                ppid = value.trim().parse().unwrap_or(0);
            } else if let Some(value) = line.strip_prefix("VmRSS:") {
                rss_kb = value
                    .split_whitespace()
                    .next()
                    .and_then(|value| value.parse().ok())
                    .unwrap_or(0);
            }
        }
        rows.push((pid, ppid, rss_kb));
    }
    rows
}

fn descendant_pids(root: u32) -> Vec<u32> {
    let table = process_table();
    let mut out = Vec::new();
    let mut frontier = vec![root];
    while let Some(pid) = frontier.pop() {
        for (child, ppid, _) in &table {
            if *ppid == pid && !out.contains(child) {
                out.push(*child);
                frontier.push(*child);
            }
        }
    }
    out
}

fn tree_rss_kb(root: u32) -> u64 {
    let table = process_table();
    let rss_of = |pid: u32| {
        table
            .iter()
            .find(|(child, _, _)| *child == pid)
            .map_or(0, |(_, _, rss)| *rss)
    };
    descendant_pids(root)
        .iter()
        .fold(rss_of(root), |total, pid| total + rss_of(*pid))
}

#[cfg(test)]
mod rss_guard_tests {
    use super::tree_rss_kb;

    #[test]
    fn tree_rss_counts_this_process() {
        if std::path::Path::new("/proc/self/status").exists() {
            assert!(tree_rss_kb(std::process::id()) > 0);
        }
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(error) = tokio::signal::ctrl_c().await {
            tracing::error!(%error, "failed to listen for Ctrl-C");
            std::future::pending::<()>().await;
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!(%error, "failed to listen for SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
    tracing::info!("shutdown signal received");
}

pub(crate) fn random_secret() -> Vec<u8> {
    let mut bytes = [0u8; 32];
    if let Ok(mut file) = std::fs::File::open("/dev/urandom") {
        if file.read_exact(&mut bytes).is_ok() {
            return bytes.to_vec();
        }
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let seed = format!(
        "{now}:{}:{:?}",
        std::process::id(),
        std::thread::current().id()
    );
    seed.bytes().cycle().take(bytes.len()).collect()
}

fn active_web_dir(source: &WebAssetSource) -> Option<PathBuf> {
    if let Some(dir) = &source.explicit_dir {
        return Some(dir.clone());
    }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.join("web");
    dir.join("index.html").is_file().then_some(dir)
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if index + 2 >= bytes.len() {
                return None;
            }
            let high = hex_digit(bytes[index + 1])?;
            let low = hex_digit(bytes[index + 2])?;
            out.push(high * 16 + low);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn safe_relative_path(raw: &str) -> Option<String> {
    let decoded = percent_decode(raw)?;
    if decoded.contains('\0') || decoded.contains('\\') || decoded.starts_with('/') {
        return None;
    }
    for segment in decoded.split('/') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return None;
        }
    }
    let path = Path::new(&decoded);
    if path
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return None;
    }
    Some(decoded)
}

fn asset_response(bytes: Vec<u8>, served: &str) -> Response {
    match Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type(served))
        .body(Body::from(bytes))
    {
        Ok(response) => response,
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn disk_asset(root: &Path, requested: &str) -> Response {
    let Ok(canon_root) = root.canonicalize() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(relative) = safe_relative_path(requested) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let candidate = canon_root.join(&relative);
    if let Ok(canon_file) = candidate.canonicalize() {
        if !canon_file.starts_with(&canon_root) || !canon_file.is_file() {
            return StatusCode::NOT_FOUND.into_response();
        }
        return match tokio::fs::read(&canon_file).await {
            Ok(bytes) => asset_response(bytes, &relative),
            Err(_) => StatusCode::NOT_FOUND.into_response(),
        };
    }
    let index = canon_root.join("index.html");
    let Ok(canon_index) = index.canonicalize() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !canon_index.starts_with(&canon_root) || !canon_index.is_file() {
        return StatusCode::NOT_FOUND.into_response();
    }
    match tokio::fs::read(&canon_index).await {
        Ok(bytes) => asset_response(bytes, "index.html"),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

fn embedded_asset_response(assets: EmbeddedAssetFn, requested: &str) -> Response {
    let served = if assets(requested).is_some() {
        requested
    } else {
        "index.html"
    };
    let Some(asset) = assets(served) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    asset_response(asset.into_owned(), served)
}

async fn static_asset(source: WebAssetSource, uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("api/") {
        return StatusCode::NOT_FOUND.into_response();
    }
    let requested = if path.is_empty() { "index.html" } else { path };
    if let Some(dir) = active_web_dir(&source) {
        return disk_asset(&dir, requested).await;
    }
    match source.embedded {
        Some(assets) => embedded_asset_response(assets, requested),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("webmanifest") => "application/manifest+json",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        _ => "application/octet-stream",
    }
}

/// announce_update reads the marker a swap left behind and says so once, on the Session that asked
/// for it: the harness resume token in meta.json is what carries the conversation across.
async fn announce_update(
    app_state: &AppState,
    events: &EventBus,
    data_root: &DataRoot,
) -> Option<update::PendingUpdate> {
    let pending = update::take_pending(data_root.root())?;
    tracing::info!(from = %pending.from, to = %pending.to, session = ?pending.session, "binary updated");
    if let Some(ref session_id) = pending.session {
        store_resent_notice(app_state, events, session_id, &pending).await;
    }
    Some(pending)
}

async fn store_resent_notice(
    app_state: &AppState,
    events: &EventBus,
    session_id: &str,
    pending: &update::PendingUpdate,
) {
    let stored = match app_state.get_event_log(session_id).await {
        Ok(log) => log
            .append(update_notice(session_id, pending))
            .await
            .map_err(|error| error.to_string()),
        Err(error) => Err(error.to_string()),
    };
    match stored {
        Ok(stored) => events.publish(stored),
        Err(error) => tracing::warn!(%error, %session_id, "update notice not stored"),
    }
}

fn update_notice(session_id: &str, pending: &update::PendingUpdate) -> SessionEvent {
    SessionEvent::new(
        session_id.to_string(),
        0,
        EventKind::Notice,
        pending.notice(),
    )
}

#[derive(Debug, Clone)]
pub struct UpdateRequest {
    pub manifest_url: String,
    pub session: Option<String>,
    pub check: bool,
    pub rollback: bool,
    pub data_root: PathBuf,
    pub file: Option<PathBuf>,
    pub major: bool,
    pub next_version: bool,
    pub current_version: String,
}

/// run_update installs the newest release under `releases/` and switches `current` to it. Inside
/// a Session it only queues the request and tells the model to go idle: the daemon installs,
/// restarts and re-prompts that Session once nothing is running.
pub async fn run_update(request: UpdateRequest) -> anyhow::Result<()> {
    let inside = update::in_session(
        std::env::var_os("WICK_SESSION_DIR")
            .map(PathBuf::from)
            .as_deref(),
    );
    let root = inside
        .as_ref()
        .map(|found| found.data_root.clone())
        .unwrap_or_else(update::install_root);
    let queue_root = inside
        .as_ref()
        .map(|found| found.data_root.clone())
        .unwrap_or_else(|| request.data_root.clone());
    if request.next_version {
        let base =
            update::current_version(&root).unwrap_or_else(|| request.current_version.clone());
        println!("{}", update::next_version(&base, request.major));
        return Ok(());
    }
    if request.rollback {
        let version = update::rollback(&root)?;
        println!("rolled back to {version}; restart the daemon to run it");
        return Ok(());
    }
    if let Some(file) = &request.file {
        return install_local_update(&request, &root, &queue_root, file, inside.as_ref());
    }
    if request.check {
        check_update(&request).await;
        return Ok(());
    }
    let latest = update::fetch(&request.manifest_url, &request.current_version).await?;
    if !update::is_newer(&latest.version, &request.current_version) {
        println!("wick {} is up to date", request.current_version);
        return Ok(());
    }
    let artifact = latest.artifact().ok_or_else(|| {
        anyhow::anyhow!(
            "release {} has no artifact for {}",
            latest.version,
            update::target()
        )
    })?;
    let session = request
        .session
        .or_else(|| inside.as_ref().map(|found| found.id.clone()));
    update::write_request(
        &queue_root,
        &update::InstallRequest {
            to: latest.version.clone(),
            artifact: Some(artifact.clone()),
            file: None,
            session,
        },
    )?;
    println!(
        "{}",
        update::installed_message(&request.current_version, &latest.version, inside.is_some())
    );
    Ok(())
}

/// `update --check` reports the daemon and every external binary, even when the manifest fetch
/// fails or the daemon is current.
async fn check_update(request: &UpdateRequest) {
    match update::fetch(&request.manifest_url, &request.current_version).await {
        Ok(latest) if update::is_newer(&latest.version, &request.current_version) => {
            match latest.artifact() {
                Some(artifact) => println!(
                    "{} -> {} available: {}",
                    request.current_version, latest.version, artifact.url
                ),
                None => println!(
                    "{} -> {} available (no artifact for {})",
                    request.current_version,
                    latest.version,
                    update::target()
                ),
            }
        }
        Ok(latest) => println!(
            "wick {} is up to date (latest {})",
            request.current_version, latest.version
        ),
        Err(error) => println!(
            "wick {}: update check failed: {error}",
            request.current_version
        ),
    }
    let checker = binaries::BinariesChecker::new(&request.data_root);
    let status = checker.status(true).await;
    print!("{}", binaries::table(&status));
}

/// install_local_update queues a local build for the running daemon, which installs it and
/// restarts into it once idle. No manifest and no download: the build names its own version
/// (`wick --version`).
fn install_local_update(
    request: &UpdateRequest,
    root: &std::path::Path,
    queue_root: &std::path::Path,
    file: &std::path::Path,
    inside: Option<&update::InSession>,
) -> anyhow::Result<()> {
    let base = update::current_version(root).unwrap_or_else(|| request.current_version.clone());
    let session = request
        .session
        .clone()
        .or_else(|| inside.map(|found| found.id.clone()));
    let version = update::queue_local(queue_root, file, session)?;
    println!(
        "{}",
        update::installed_message(&base, &version, inside.is_some())
    );
    Ok(())
}

pub fn parse_cli(build_version: &'static str) -> Cli {
    let matches = <Cli as CommandFactory>::command()
        .version(build_version)
        .get_matches();
    <Cli as FromArgMatches>::from_arg_matches(&matches).unwrap_or_else(|error| error.exit())
}

pub async fn run_cli(
    cli: Cli,
    build_version: &'static str,
    embedded_assets: EmbeddedAssetFn,
) -> anyhow::Result<()> {
    update::set_runtime_version(build_version);
    let command = cli.command.clone();
    let web_dir = cli.web_dir.clone();
    let config = Config::from_cli(&cli);
    match command {
        Some(Command::Mcp {
            root,
            spill,
            global_skills,
            plugin_skills,
            project_tools,
            disabled_mcp,
            disabled_builtin,
        }) => {
            run_mcp(
                root,
                spill,
                config.config_root.clone(),
                global_skills,
                plugin_skills,
                mcp_policy(project_tools, disabled_mcp, disabled_builtin),
            )
            .await
        }
        Some(Command::Digest {
            since,
            limit,
            session,
            out,
        }) => digest::run(
            &config,
            digest::DigestArgs {
                since,
                limit,
                session,
                out,
            },
        ),
        Some(Command::Update {
            manifest,
            session,
            check,
            rollback,
            file,
            major,
            next_version,
        }) => {
            run_update(UpdateRequest {
                manifest_url: manifest.unwrap_or_else(update::default_manifest_url),
                session,
                check,
                rollback,
                data_root: config.data_root.clone(),
                file,
                major,
                next_version,
                current_version: build_version.to_string(),
            })
            .await
        }
        None => {
            Daemon::open(config)
                .await?
                .with_build_version(build_version)
                .with_web_dir(web_dir)
                .with_embedded_assets(Some(embedded_assets))
                .serve()
                .await
        }
    }
}

#[cfg(test)]
mod exe_tests {
    use super::*;

    #[test]
    fn the_installed_app_is_served_with_its_own_media_types() {
        assert_eq!(
            content_type("manifest.webmanifest"),
            "application/manifest+json"
        );
        assert_eq!(content_type("sw.js"), "text/javascript; charset=utf-8");
        assert_eq!(content_type("icon-192.png"), "image/png");
    }

    #[test]
    fn a_replaced_binary_keeps_its_launchable_path() {
        let replaced = PathBuf::from("/work/target/debug/wick (deleted)");
        assert_eq!(
            strip_deleted(replaced),
            PathBuf::from("/work/target/debug/wick")
        );
        let live = PathBuf::from("/work/target/debug/wick");
        assert_eq!(strip_deleted(live.clone()), live);
    }

    #[test]
    fn claude_models_come_from_the_published_catalog() {
        let doc = serde_json::json!({
            "surfaces": {"cc": {"model_selector_config": [{
                "id": "cc",
                "models": [
                    {
                        "id": "claude-opus-5-6",
                        "name": "Opus 5.6",
                        "capabilities": {"mm_images": true},
                        "runtime": {
                            "max_input_tokens": 1_000_000,
                            "effort_levels": ["low", "medium", "high", "xhigh", "max"]
                        },
                        "offered_on": ["first_party", "bedrock"]
                    },
                    {
                        "id": "claude-haiku-4-5-20251001",
                        "name": "Haiku 4.5",
                        "capabilities": {"mm_images": false},
                        "runtime": {"max_input_tokens": 200_000},
                        "offered_on": ["first_party"]
                    },
                    {
                        "id": "claude-opus-4-1-20250805",
                        "name": "Opus 4.1",
                        "capabilities": {"mm_images": true},
                        "runtime": {"max_input_tokens": 200_000},
                        "offered_on": ["bedrock"]
                    }
                ],
                "provider_alias_targets": {
                    "opus": {"default": "claude-opus-5-6"},
                    "sonnet": {"default": "claude-sonnet-5-6"}
                }
            }]}}
        });
        let entries = claude_entries(&doc);
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.id.as_str())
                .collect::<Vec<_>>(),
            [
                "claude/opus",
                "claude/claude-opus-5-6",
                "claude/claude-haiku-4-5-20251001",
            ]
        );
        let opus = &entries[1];
        assert_eq!(opus.label, "Claude Opus 5.6");
        assert_eq!(opus.efforts, ["low", "medium", "high", "xhigh", "max"]);
        assert_eq!(opus.context_window, 1_000_000);
        assert!(opus.image_input);
        assert_eq!(entries[0].label, "Claude Opus 5.6 (latest)");
        assert_eq!(entries[0].efforts, opus.efforts);
        let haiku = &entries[2];
        assert_eq!(haiku.efforts, Vec::<String>::new());
        assert_eq!(haiku.context_window, 200_000);
        assert!(!haiku.image_input);
    }
}
