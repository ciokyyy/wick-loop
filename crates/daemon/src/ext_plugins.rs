use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{anyhow, Context as _};
use api::plugins::{
    ActivityTracker, AppManifestDto, ExternalPluginSummary, ExternalProxyTarget, PluginApiError,
    PluginIdentity, PluginStatusDto, PluginUpdateRequest,
};
use regex::Regex;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use store::{
    valid_tool_name, PluginSecretsStore, ProjectTool, ProjectToolKind, ProjectsStore, SessionsStore,
};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::{watch, Mutex as AsyncMutex};
use tools::mcp_config;
use tools::mcp_host::McpHost;
use wick_core::events::{EventBus, EventKind, SessionEvent};
use wick_core::steer::SteerQueues;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PluginsFile {
    pub(crate) version: u32,
    #[serde(default)]
    pub(crate) disabled: Vec<String>,
    #[serde(default)]
    pub(crate) external: Vec<ExternalEntry>,
}

impl Default for PluginsFile {
    fn default() -> Self {
        Self {
            version: 1,
            disabled: Vec::new(),
            external: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ExternalEntry {
    pub(crate) path: String,
    #[serde(default)]
    pub(crate) dev_mode: bool,
}

pub(crate) fn load_plugins_file(path: &Path) -> anyhow::Result<PluginsFile> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(PluginsFile::default());
        }
        Err(error) => return Err(error).with_context(|| format!("reading {}", path.display())),
    };
    let file: PluginsFile = serde_json::from_str(&text)
        .with_context(|| format!("{}: invalid plugins.json", path.display()))?;
    if file.version != 1 {
        anyhow::bail!(
            "{}: unsupported plugins.json version {}",
            path.display(),
            file.version
        );
    }
    Ok(file)
}

pub(crate) fn save_plugins_file(path: &Path, file: &PluginsFile) -> anyhow::Result<()> {
    let text = serde_json::to_string_pretty(file)?;
    let parent = path
        .parent()
        .ok_or_else(|| anyhow!("plugins.json has no parent directory"))?;
    std::fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
    let tmp = parent.join(".plugins.json.tmp");
    std::fs::write(&tmp, text).with_context(|| format!("writing {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("renaming {}", path.display()))?;
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawManifest {
    schema_version: u32,
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    capabilities: Vec<String>,
    #[serde(default)]
    server: Option<RawServer>,
    #[serde(default)]
    mcp: Option<RawMcp>,
    #[serde(default)]
    skills: Option<String>,
    #[serde(default)]
    ui: Option<Value>,
    #[serde(default)]
    app: Option<RawApp>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawApp {
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    entry: Option<String>,
    #[serde(default)]
    layout: Option<String>,
    #[serde(default)]
    tools: RawAppTools,
}

#[derive(Debug, Default, Deserialize)]
struct RawAppTools {
    #[serde(default)]
    mcp: RawSwitches,
    #[serde(default)]
    builtin: RawSwitches,
}

#[derive(Debug, Default, Deserialize)]
struct RawSwitches {
    #[serde(default)]
    enable: Vec<String>,
    #[serde(default)]
    disable: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawServer {
    command: Vec<String>,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    #[serde(default)]
    health_path: Option<String>,
    #[serde(default)]
    lazy: Option<bool>,
    #[serde(default)]
    idle_timeout_ms: Option<u64>,
    #[serde(default)]
    max_ws_bytes: Option<usize>,
    #[serde(default)]
    dev_url: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawMcp {
    command: Vec<String>,
    #[serde(default)]
    env: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
struct Manifest {
    id: String,
    title: String,
    version: String,
    capabilities: Vec<String>,
    server: Option<ServerConfig>,
    mcp: Option<McpConfig>,
    skills: Option<String>,
    ui: Option<Value>,
    app: Option<AppConfig>,
}

#[derive(Debug, Clone)]
struct AppConfig {
    title: String,
    icon: Option<String>,
    entry: String,
    layout: String,
    tools: Vec<ProjectTool>,
}

fn manifest_summary(manifest: &Manifest) -> ExternalPluginSummary {
    ExternalPluginSummary {
        title: manifest.title.clone(),
        version: manifest.version.clone(),
        capabilities: manifest.capabilities.clone(),
        has_server: manifest.server.is_some(),
        has_dev_url: manifest
            .server
            .as_ref()
            .and_then(|server| server.dev_url.as_ref())
            .is_some(),
        has_mcp: manifest.mcp.is_some(),
        ui: manifest.ui.clone(),
        app: manifest.app.as_ref().map(|app| AppManifestDto {
            title: app.title.clone(),
            icon: app.icon.clone(),
            entry: app.entry.clone(),
            layout: app.layout.clone(),
        }),
    }
}

#[derive(Debug, Clone)]
struct ServerConfig {
    command: Vec<String>,
    cwd: Option<String>,
    env: BTreeMap<String, String>,
    health_path: String,
    lazy: bool,
    idle_timeout_ms: u64,
    max_ws_bytes: usize,
    dev_url: Option<String>,
}

#[derive(Debug, Clone)]
struct McpConfig {
    command: Vec<String>,
    env: BTreeMap<String, String>,
}

const ALLOWED_CAPABILITIES: &[&str] = &["projects.read", "sessions.write"];
const SERVER_PLACEHOLDERS: &[&str] = &[
    "WICK_PLUGIN_PORT",
    "WICK_PLUGIN_DIR",
    "WICK_CONFIG_ROOT",
    "WICK_HOST_API",
];
const MCP_PLACEHOLDERS: &[&str] = &["WICK_PLUGIN_DIR", "WICK_CONFIG_ROOT", "PROJECT_ROOT"];
const DEFAULT_IDLE_TIMEOUT_MS: u64 = 900_000;
const DEFAULT_MAX_WS_BYTES: usize = 16 * 1024 * 1024;
const MAX_WS_BYTES_CAP: usize = 64 * 1024 * 1024;

fn validate_placeholders(text: &str, allowed: &[&str]) -> Result<(), String> {
    let mut rest = text;
    while let Some(start) = rest.find("${") {
        let after = &rest[start + 2..];
        let Some(end) = after.find('}') else {
            return Err(format!("invalid placeholder in '{text}'"));
        };
        let name = &after[..end];
        if !allowed.contains(&name) {
            return Err(format!("unknown placeholder '${{{name}}}' in '{text}'"));
        }
        rest = &after[end + 1..];
    }
    Ok(())
}

fn validate_command(command: &[String], allowed: &[&str], field: &str) -> Result<(), String> {
    if command.is_empty() || command[0].is_empty() {
        return Err(format!("{field} must be a non-empty argv"));
    }
    for arg in command {
        validate_placeholders(arg, allowed)?;
    }
    Ok(())
}

fn validate_env(env: &BTreeMap<String, String>, allowed: &[&str]) -> Result<(), String> {
    for value in env.values() {
        validate_placeholders(value, allowed)?;
    }
    Ok(())
}

fn validate_dev_url(url: &str) -> Result<(), String> {
    let parsed =
        reqwest::Url::parse(url).map_err(|error| format!("invalid server.devUrl: {error}"))?;
    let scheme = parsed.scheme();
    if scheme != "http" && scheme != "https" {
        return Err("server.devUrl must use http or https".into());
    }
    let host = parsed.host_str().unwrap_or_default();
    if !matches!(host, "127.0.0.1" | "::1" | "localhost") {
        return Err(format!(
            "server.devUrl must resolve to loopback (127.0.0.1, ::1 or localhost), got '{host}'"
        ));
    }
    Ok(())
}

fn validate_manifest(raw: RawManifest) -> Result<Manifest, String> {
    if raw.schema_version != 1 {
        return Err(format!(
            "schemaVersion must be 1, got {}",
            raw.schema_version
        ));
    }
    let id_pattern = Regex::new(r"^[a-z0-9][a-z0-9-]{0,63}$")
        .map_err(|error| format!("id pattern failed: {error}"))?;
    if !id_pattern.is_match(&raw.id) {
        return Err(format!(
            "id '{}' must match ^[a-z0-9][a-z0-9-]{{0,63}}$",
            raw.id
        ));
    }
    for capability in &raw.capabilities {
        if !ALLOWED_CAPABILITIES.contains(&capability.as_str()) {
            return Err(format!("unknown capability '{capability}'"));
        }
    }
    if raw.server.is_none() && raw.mcp.is_none() && raw.skills.is_none() {
        return Err("plugin.json must define at least one of server, mcp or skills".into());
    }
    if let Some(skills) = &raw.skills {
        if matches!(skills.as_str(), "" | "." | "..") || skills.contains(['/', '\\']) {
            return Err(format!(
                "skills '{skills}' must be one folder name inside the plugin"
            ));
        }
    }
    let server = match raw.server {
        Some(server) => {
            validate_command(&server.command, SERVER_PLACEHOLDERS, "server.command")?;
            if let Some(cwd) = &server.cwd {
                validate_placeholders(cwd, SERVER_PLACEHOLDERS)?;
            }
            validate_env(&server.env, SERVER_PLACEHOLDERS)?;
            if let Some(dev_url) = &server.dev_url {
                validate_dev_url(dev_url)?;
            }
            let health_path = match server.health_path.unwrap_or_else(|| "/health".into()) {
                path if path.starts_with('/') => path,
                path => format!("/{path}"),
            };
            Some(ServerConfig {
                command: server.command,
                cwd: server.cwd,
                env: server.env,
                health_path,
                lazy: server.lazy.unwrap_or(true),
                idle_timeout_ms: server.idle_timeout_ms.unwrap_or(DEFAULT_IDLE_TIMEOUT_MS),
                max_ws_bytes: server
                    .max_ws_bytes
                    .unwrap_or(DEFAULT_MAX_WS_BYTES)
                    .min(MAX_WS_BYTES_CAP),
                dev_url: server.dev_url,
            })
        }
        None => None,
    };
    let mcp = match raw.mcp {
        Some(mcp) => {
            validate_command(&mcp.command, MCP_PLACEHOLDERS, "mcp.command")?;
            validate_env(&mcp.env, MCP_PLACEHOLDERS)?;
            Some(McpConfig {
                command: mcp.command,
                env: mcp.env,
            })
        }
        None => None,
    };
    let title = if raw.title.is_empty() {
        raw.id.clone()
    } else {
        raw.title
    };
    let app = raw
        .app
        .map(|app| validate_app(app, &raw.id, &title, raw.ui.as_ref(), mcp.is_some()))
        .transpose()?;
    Ok(Manifest {
        id: raw.id,
        title,
        version: raw.version,
        capabilities: raw.capabilities,
        server,
        mcp,
        skills: raw.skills,
        ui: raw.ui,
        app,
    })
}

fn validate_app(
    raw: RawApp,
    id: &str,
    title: &str,
    ui: Option<&Value>,
    has_mcp: bool,
) -> Result<AppConfig, String> {
    let entry = raw
        .entry
        .or_else(|| ui?.get("entry")?.as_str().map(str::to_string))
        .filter(|entry| !entry.trim().is_empty())
        .ok_or("app needs an entry (app.entry or ui.entry)")?;
    let layout = raw.layout.unwrap_or_else(|| "default".into());
    if !matches!(layout.as_str(), "default" | "custom") {
        return Err(format!("app.layout '{layout}' must be default or custom"));
    }
    let mut switches: BTreeMap<(String, ProjectToolKind), bool> = BTreeMap::new();
    if has_mcp {
        switches.insert((format!("plugin.{id}"), ProjectToolKind::Mcp), true);
    }
    let groups = [
        (ProjectToolKind::Mcp, raw.tools.mcp),
        (ProjectToolKind::Builtin, raw.tools.builtin),
    ];
    for (kind, group) in groups {
        let named = group
            .enable
            .into_iter()
            .map(|name| (name, true))
            .chain(group.disable.into_iter().map(|name| (name, false)));
        for (name, enabled) in named {
            let known = match kind {
                ProjectToolKind::Mcp => valid_tool_name(&name),
                ProjectToolKind::Builtin => {
                    wick_core::toolset::get(&name).is_some_and(wick_core::toolset::is_toggleable)
                }
            };
            if !known {
                return Err(format!("app.tools names an unknown tool '{name}'"));
            }
            switches.insert((name, kind), enabled);
        }
    }
    let tools = switches
        .into_iter()
        .map(|((name, kind), enabled)| ProjectTool {
            name,
            url: String::new(),
            enabled,
            kind,
        })
        .collect();
    Ok(AppConfig {
        title: raw.title.unwrap_or_else(|| title.to_string()),
        icon: raw.icon,
        entry,
        layout,
        tools,
    })
}

fn parse_manifest_file(manifest_path: &Path) -> Result<Manifest, String> {
    let text = std::fs::read_to_string(manifest_path)
        .map_err(|error| format!("{}: {error}", manifest_path.display()))?;
    let raw: RawManifest = serde_json::from_str(&text)
        .map_err(|error| format!("{}: {error}", manifest_path.display()))?;
    validate_manifest(raw).map_err(|error| format!("{}: {error}", manifest_path.display()))
}

fn resolve_manifest_dir(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute() {
        return Err(format!("plugin path {} must be absolute", path.display()));
    }
    let metadata = std::fs::metadata(path)
        .map_err(|error| format!("plugin path {} is not accessible: {error}", path.display()))?;
    let dir = if metadata.is_dir() {
        path.to_path_buf()
    } else if path.file_name().and_then(|name| name.to_str()) == Some("plugin.json") {
        path.parent().unwrap_or(path).to_path_buf()
    } else {
        return Err(format!("plugin path {} is not a directory", path.display()));
    };
    std::fs::canonicalize(&dir)
        .map_err(|error| format!("plugin path {} is not accessible: {error}", dir.display()))
}

fn substitute(text: &str, values: &[(&str, &str)]) -> String {
    let mut out = text.to_string();
    for (key, value) in values {
        out = out.replace(&format!("${{{key}}}"), value);
    }
    out
}

fn expand_server_value(
    value: &str,
    port: u16,
    plugin_dir: &Path,
    config_root: &Path,
    host_api: &str,
) -> String {
    let port = port.to_string();
    let dir = plugin_dir.to_string_lossy();
    let root = config_root.to_string_lossy();
    substitute(
        value,
        &[
            ("WICK_PLUGIN_PORT", &port),
            ("WICK_PLUGIN_DIR", &dir),
            ("WICK_CONFIG_ROOT", &root),
            ("WICK_HOST_API", host_api),
        ],
    )
}

fn expand_mcp_text(text: &str, plugin_dir: &Path, config_root: &Path) -> String {
    let dir = plugin_dir.to_string_lossy();
    let root = config_root.to_string_lossy();
    let expanded = substitute(
        text,
        &[("WICK_PLUGIN_DIR", &dir), ("WICK_CONFIG_ROOT", &root)],
    );
    expanded.replace("${PROJECT_ROOT}", "{root}")
}

fn mcp_entry(manifest: &Manifest, plugin_dir: &Path, config_root: &Path) -> Option<Value> {
    let mcp = manifest.mcp.as_ref()?;
    let mut entry = Map::new();
    entry.insert(
        "command".into(),
        json!(expand_mcp_text(&mcp.command[0], plugin_dir, config_root)),
    );
    let args: Vec<String> = mcp.command[1..]
        .iter()
        .map(|arg| expand_mcp_text(arg, plugin_dir, config_root))
        .collect();
    entry.insert("args".into(), json!(args));
    if !mcp.env.is_empty() {
        let env: Map<String, Value> = mcp
            .env
            .iter()
            .map(|(key, value)| {
                (
                    key.clone(),
                    json!(expand_mcp_text(value, plugin_dir, config_root)),
                )
            })
            .collect();
        entry.insert("env".into(), Value::Object(env));
    }
    entry.insert("enabled".into(), json!(true));
    if manifest.app.is_some() {
        entry.insert("gated".into(), json!(true));
    }
    Some(Value::Object(entry))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn truncate_log_line(line: &str) -> String {
    if line.len() <= 4096 {
        return line.to_string();
    }
    let mut end = 4096;
    while end > 0 && !line.is_char_boundary(end) {
        end -= 1;
    }
    line[..end].to_string()
}

fn lock_file(file: &Arc<Mutex<PluginsFile>>) -> std::sync::MutexGuard<'_, PluginsFile> {
    file.lock().unwrap_or_else(|poison| poison.into_inner())
}

#[derive(Debug, Clone)]
enum Origin {
    Discovered,
    Explicit(PathBuf),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Disabled,
    Idle,
    Starting,
    Running,
    Dev,
    Crashed,
}

impl State {
    fn as_str(self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::Idle => "idle",
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Dev => "dev",
            Self::Crashed => "crashed",
        }
    }
}

#[derive(Debug, Clone)]
struct ManagedChild {
    pid: u32,
    port: u16,
    token: String,
    started_at_ms: u64,
}

struct Status {
    enabled: bool,
    dev_mode: bool,
    state: State,
    generation: u64,
    error: Option<String>,
    child: Option<ManagedChild>,
    live_token: Option<String>,
    crash_times: Vec<u64>,
    restart_pending: bool,
}

struct PluginRuntime {
    id: String,
    manifest_dir: PathBuf,
    manifest_path: PathBuf,
    origin: Origin,
    manifest: Mutex<Manifest>,
    status: Mutex<Status>,
    startup: AsyncMutex<()>,
    logs: Mutex<VecDeque<String>>,
    last_stderr: Mutex<String>,
    tracker: Arc<ActivityTracker>,
    events: Arc<EventBus>,
    config_root: PathBuf,
    host_api_port: Arc<OnceLock<u16>>,
    orphan_dir: PathBuf,
    secrets: PluginSecretsStore,
}

impl PluginRuntime {
    fn manifest(&self) -> Manifest {
        self.manifest
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    fn status(&self) -> std::sync::MutexGuard<'_, Status> {
        self.status
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    fn explicit_path(&self) -> Option<PathBuf> {
        match &self.origin {
            Origin::Discovered => None,
            Origin::Explicit(path) => Some(path.clone()),
        }
    }

    fn push_log(&self, line: String) {
        let mut logs = self
            .logs
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if logs.len() >= 200 {
            logs.pop_front();
        }
        logs.push_back(line);
    }

    fn log_lines(&self) -> Vec<String> {
        self.logs
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .iter()
            .cloned()
            .collect()
    }

    fn last_stderr_line(&self) -> String {
        self.last_stderr
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }

    fn remove_orphan(&self) {
        tools::orphans::remove_record(&self.orphan_dir, &self.id);
    }

    fn emit(&self, generation: u64) {
        self.events.publish(SessionEvent::new(
            "",
            0,
            EventKind::PluginsChanged,
            json!({ "pluginId": self.id, "generation": generation }),
        ));
    }

    fn dto(&self) -> PluginStatusDto {
        let manifest = self.manifest();
        let summary = manifest_summary(&manifest);
        let st = self.status();
        PluginStatusDto {
            id: self.id.clone(),
            kind: "external".into(),
            enabled: st.enabled,
            dev_mode: st.dev_mode,
            active: matches!(st.state, State::Running | State::Dev),
            state: st.state.as_str().into(),
            generation: st.generation,
            error: st.error.clone(),
            manifest: Some(summary),
            app_project_id: manifest.app.as_ref().map(|_| format!("app_{}", self.id)),
            restart_pending: st.restart_pending,
            throttled: false,
        }
    }
}

pub struct ExternalPluginHost {
    config_root: PathBuf,
    data_root: PathBuf,
    config_path: PathBuf,
    mcp_file: PathBuf,
    events: Arc<EventBus>,
    mcp_host: Arc<McpHost>,
    file: Arc<Mutex<PluginsFile>>,
    plugins: Mutex<HashMap<String, Arc<PluginRuntime>>>,
    ops: AsyncMutex<()>,
    host_api_port: Arc<OnceLock<u16>>,
    secrets: PluginSecretsStore,
    apps: OnceLock<AppStores>,
}

#[derive(Clone)]
pub(crate) struct AppStores {
    pub(crate) projects: ProjectsStore,
    pub(crate) sessions: SessionsStore,
    pub(crate) steers: SteerQueues,
}

impl ExternalPluginHost {
    pub(crate) fn new(
        config_root: PathBuf,
        data_root: PathBuf,
        events: Arc<EventBus>,
        mcp_host: Arc<McpHost>,
        file: Arc<Mutex<PluginsFile>>,
    ) -> anyhow::Result<Arc<Self>> {
        let host = Arc::new(Self {
            config_path: config_root.join("plugins.json"),
            mcp_file: config_root.join("mcp.json"),
            secrets: PluginSecretsStore::new(config_root.join("plugin-secrets.json")),
            apps: OnceLock::new(),
            config_root,
            data_root,
            events,
            mcp_host,
            file,
            plugins: Mutex::new(HashMap::new()),
            ops: AsyncMutex::new(()),
            host_api_port: Arc::new(OnceLock::new()),
        });
        host.discover()?;
        host.spawn_reaper();
        Ok(host)
    }

    pub(crate) fn set_bound_port(&self, port: u16) -> anyhow::Result<()> {
        match self.host_api_port.set(port) {
            Ok(()) => {
                self.start_eager();
                Ok(())
            }
            Err(_) => match self.host_api_port.get().copied() {
                Some(existing) if existing == port => Ok(()),
                Some(existing) => Err(anyhow!(
                    "host API port already bound to {existing}, refusing {port}"
                )),
                None => Err(anyhow!("could not set host API port {port}")),
            },
        }
    }

    pub(crate) fn authenticate_plugin_token(&self, token: &str) -> Option<PluginIdentity> {
        if token.is_empty() {
            return None;
        }
        let runtimes: Vec<Arc<PluginRuntime>> = self
            .plugins
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .values()
            .cloned()
            .collect();
        let mut matched = None;
        for runtime in runtimes {
            let candidate = {
                let status = runtime.status();
                if status.enabled {
                    status.live_token.clone()
                } else {
                    None
                }
            };
            let Some(candidate) = candidate else {
                continue;
            };
            if Self::tokens_match(&candidate, token) {
                let manifest = runtime.manifest();
                matched = Some(PluginIdentity {
                    id: runtime.id.clone(),
                    capabilities: manifest.capabilities,
                });
            }
        }
        matched
    }

    pub(crate) fn skill_roots(&self) -> Vec<PathBuf> {
        let runtimes: Vec<Arc<PluginRuntime>> = self
            .plugins
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .values()
            .cloned()
            .collect();
        let mut found: Vec<(String, PathBuf)> = runtimes
            .iter()
            .filter(|runtime| runtime.status().enabled)
            .filter_map(|runtime| {
                let name = runtime.manifest().skills?;
                let base = std::fs::canonicalize(&runtime.manifest_dir).ok()?;
                let root = std::fs::canonicalize(base.join(name)).ok()?;
                root.starts_with(&base).then(|| (runtime.id.clone(), root))
            })
            .collect();
        found.sort();
        found.into_iter().map(|(_, root)| root).collect()
    }
    fn tokens_match(a: &str, b: &str) -> bool {
        let a_bytes = a.as_bytes();
        let b_bytes = b.as_bytes();
        let mut diff = a_bytes.len() ^ b_bytes.len();
        let len = a_bytes.len().max(b_bytes.len());
        for index in 0..len {
            let left = a_bytes.get(index).copied().unwrap_or(0);
            let right = b_bytes.get(index).copied().unwrap_or(0);
            diff |= usize::from(left ^ right);
        }
        diff == 0
    }

    fn start_eager(&self) {
        let eager: Vec<Arc<PluginRuntime>> = self
            .plugins
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .values()
            .filter(|runtime| runtime.status().state == State::Starting)
            .cloned()
            .collect();
        for runtime in eager {
            spawn_background(runtime);
        }
    }

    fn spawn_reaper(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(Duration::from_secs(60));
            tick.tick().await;
            loop {
                tick.tick().await;
                let Some(host) = weak.upgrade() else {
                    break;
                };
                host.reap_idle_at(now_ms()).await;
            }
        });
    }

    fn runtime(
        &self,
        manifest: Manifest,
        manifest_dir: PathBuf,
        manifest_path: PathBuf,
        origin: Origin,
        dev_mode: bool,
    ) -> Arc<PluginRuntime> {
        let enabled = {
            let file = lock_file(&self.file);
            !file
                .disabled
                .iter()
                .any(|disabled| disabled == &manifest.id)
        };
        let dev_mode = dev_mode
            && manifest
                .server
                .as_ref()
                .and_then(|server| server.dev_url.as_ref())
                .is_some();
        let state = if !enabled {
            State::Disabled
        } else if dev_mode {
            State::Dev
        } else if manifest.server.is_none() {
            State::Running
        } else if manifest.server.as_ref().is_some_and(|server| !server.lazy) {
            State::Starting
        } else {
            State::Idle
        };
        Arc::new(PluginRuntime {
            id: manifest.id.clone(),
            manifest_dir,
            manifest_path,
            origin,
            manifest: Mutex::new(manifest),
            status: Mutex::new(Status {
                enabled,
                dev_mode,
                state,
                generation: 0,
                error: None,
                child: None,
                live_token: None,
                crash_times: Vec::new(),
                restart_pending: false,
            }),
            startup: AsyncMutex::new(()),
            logs: Mutex::new(VecDeque::new()),
            last_stderr: Mutex::new(String::new()),
            tracker: Arc::new(ActivityTracker::new()),
            events: Arc::clone(&self.events),
            config_root: self.config_root.clone(),
            host_api_port: Arc::clone(&self.host_api_port),
            orphan_dir: self.data_root.join("ext-plugins"),
            secrets: self.secrets.clone(),
        })
    }

    fn discover(&self) -> anyhow::Result<()> {
        let file = lock_file(&self.file).clone();
        let mut runtimes: HashMap<String, Arc<PluginRuntime>> = HashMap::new();
        let plugins_root = self.config_root.join("plugins");
        if let Ok(entries) = std::fs::read_dir(&plugins_root) {
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_dir() {
                    continue;
                }
                let Ok(dir) = std::fs::canonicalize(&path) else {
                    continue;
                };
                let manifest_path = dir.join("plugin.json");
                if !manifest_path.is_file() {
                    continue;
                }
                match parse_manifest_file(&manifest_path) {
                    Ok(manifest) => {
                        let runtime =
                            self.runtime(manifest, dir, manifest_path, Origin::Discovered, false);
                        runtimes.insert(runtime.id.clone(), runtime);
                    }
                    Err(error) => eprintln!(
                        "plugin discovery: skipping {}: {error}",
                        manifest_path.display()
                    ),
                }
            }
        }
        for entry in &file.external {
            let raw_path = PathBuf::from(&entry.path);
            let abs = if raw_path.is_absolute() {
                raw_path
            } else {
                self.config_root.join(raw_path)
            };
            let dir = match resolve_manifest_dir(&abs) {
                Ok(dir) => dir,
                Err(error) => {
                    eprintln!("plugin load: skipping {}: {error}", entry.path);
                    continue;
                }
            };
            let manifest_path = dir.join("plugin.json");
            let manifest = match parse_manifest_file(&manifest_path) {
                Ok(manifest) => manifest,
                Err(error) => {
                    eprintln!("plugin load: skipping {}: {error}", manifest_path.display());
                    continue;
                }
            };
            if runtimes
                .get(&manifest.id)
                .is_some_and(|existing| matches!(existing.origin, Origin::Discovered))
            {
                eprintln!(
                    "plugin discovery: explicit entry {} overrides discovered plugin '{}'",
                    entry.path, manifest.id
                );
            }
            let runtime = self.runtime(
                manifest,
                dir.clone(),
                manifest_path,
                Origin::Explicit(dir),
                entry.dev_mode,
            );
            runtimes.insert(runtime.id.clone(), runtime);
        }
        {
            let mut plugins = self
                .plugins
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            *plugins = runtimes;
        }
        Ok(())
    }

    fn runtime_for(&self, id: &str) -> Result<Arc<PluginRuntime>, PluginApiError> {
        self.plugins
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(id)
            .cloned()
            .ok_or_else(|| PluginApiError::NotFound(format!("plugin '{id}' not found")))
    }

    pub(crate) fn list(&self) -> Vec<PluginStatusDto> {
        let plugins = self
            .plugins
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let mut listed: Vec<PluginStatusDto> =
            plugins.values().map(|runtime| runtime.dto()).collect();
        listed.sort_by(|left, right| left.id.cmp(&right.id));
        listed
    }

    pub(crate) fn is_enabled(&self, id: &str) -> bool {
        self.plugins
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .get(id)
            .is_some_and(|runtime| runtime.status().enabled)
    }

    pub(crate) fn logs(&self, id: &str) -> Result<Vec<String>, PluginApiError> {
        Ok(self.runtime_for(id)?.log_lines())
    }

    fn write_mcp_entry(
        &self,
        id: &str,
        manifest: &Manifest,
        manifest_dir: &Path,
    ) -> Result<(), String> {
        let Some(entry) = mcp_entry(manifest, manifest_dir, &self.config_root) else {
            return Ok(());
        };
        let name = format!("plugin.{id}");
        mcp_config::update(&self.mcp_file, |servers| {
            servers.insert(name.clone(), entry.clone());
            Ok(())
        })
    }

    fn write_mcp_for(&self, runtime: &Arc<PluginRuntime>) -> Result<(), String> {
        let manifest = runtime.manifest();
        self.write_mcp_entry(&runtime.id, &manifest, &runtime.manifest_dir)
    }

    fn remove_mcp_entry(&self, name: &str) -> Result<(), String> {
        mcp_config::update(&self.mcp_file, |servers| {
            servers.remove(name);
            Ok(())
        })
    }

    pub(crate) fn reconcile_mcp(&self) -> anyhow::Result<()> {
        let desired = {
            let plugins = self
                .plugins
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            let mut desired = HashMap::new();
            for runtime in plugins.values() {
                if !runtime.status().enabled {
                    continue;
                }
                let manifest = runtime.manifest();
                if let Some(entry) = mcp_entry(&manifest, &runtime.manifest_dir, &self.config_root)
                {
                    desired.insert(format!("plugin.{}", runtime.id), entry);
                }
            }
            desired
        };
        mcp_config::update(&self.mcp_file, |servers| {
            let stale: Vec<String> = servers
                .keys()
                .filter(|key| key.starts_with("plugin.") && !desired.contains_key(*key))
                .cloned()
                .collect();
            for key in stale {
                servers.remove(&key);
            }
            for (key, value) in desired {
                servers.insert(key, value);
            }
            Ok(())
        })
        .map_err(|error| anyhow!("syncing {}: {error}", self.mcp_file.display()))?;
        Ok(())
    }

    pub(crate) async fn add_external(&self, path: &str) -> Result<PluginStatusDto, PluginApiError> {
        let _ops = self.ops.lock().await;
        let requested = PathBuf::from(path);
        let dir = resolve_manifest_dir(&requested).map_err(PluginApiError::BadRequest)?;
        let manifest_path = dir.join("plugin.json");
        let manifest = parse_manifest_file(&manifest_path).map_err(PluginApiError::BadRequest)?;
        if self
            .plugins
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .contains_key(&manifest.id)
        {
            return Err(PluginApiError::Conflict(format!(
                "plugin '{}' already exists",
                manifest.id
            )));
        }
        let path_string = dir.to_string_lossy().into_owned();
        {
            let mut file = lock_file(&self.file);
            let mut next = file.clone();
            next.external.push(ExternalEntry {
                path: path_string.clone(),
                dev_mode: false,
            });
            save_plugins_file(&self.config_path, &next)
                .map_err(|error| PluginApiError::Internal(error.to_string()))?;
            *file = next;
        }
        let runtime = self.runtime(
            manifest.clone(),
            dir.clone(),
            manifest_path,
            Origin::Explicit(dir),
            false,
        );
        if manifest.mcp.is_some() {
            let mcp_name = format!("plugin.{}", runtime.id);
            let sync = if runtime.status().enabled {
                self.write_mcp_for(&runtime)
            } else {
                self.remove_mcp_entry(&mcp_name)
            };
            if let Err(error) = sync {
                let mut file = lock_file(&self.file);
                let mut next = file.clone();
                next.external.retain(|entry| entry.path != path_string);
                let rollback = save_plugins_file(&self.config_path, &next);
                if rollback.is_ok() {
                    *file = next;
                }
                let message = match rollback {
                    Ok(()) => error,
                    Err(rollback_error) => format!("{error}; rollback failed: {rollback_error}"),
                };
                return Err(PluginApiError::Internal(message));
            }
            if !runtime.status().enabled {
                self.mcp_host.forget(&mcp_name).await;
            }
        }
        let id = runtime.id.clone();
        self.plugins
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(id, Arc::clone(&runtime));
        runtime.emit(0);
        if runtime.status().enabled {
            self.provision(&manifest).await?;
        }
        if runtime.status().state == State::Starting {
            spawn_background(Arc::clone(&runtime));
        }
        Ok(runtime.dto())
    }

    pub(crate) async fn update(
        &self,
        id: &str,
        patch: PluginUpdateRequest,
    ) -> Result<PluginStatusDto, PluginApiError> {
        let _ops = self.ops.lock().await;
        let runtime = self.runtime_for(id)?;
        if patch.enabled.is_none() && patch.dev_mode.is_none() {
            return Err(PluginApiError::BadRequest(
                "at least one of enabled or devMode is required".into(),
            ));
        }
        let manifest = runtime.manifest();
        if patch.dev_mode == Some(true)
            && manifest
                .server
                .as_ref()
                .and_then(|server| server.dev_url.as_ref())
                .is_none()
        {
            return Err(PluginApiError::BadRequest(
                "devMode is only valid for external plugins with a dev URL".into(),
            ));
        }
        let _gate = runtime.startup.lock().await;
        let (old_enabled, old_dev) = {
            let status = runtime.status();
            (status.enabled, status.dev_mode)
        };
        let new_enabled = patch.enabled.unwrap_or(old_enabled);
        let new_dev = patch.dev_mode.unwrap_or(old_dev);
        if new_enabled == old_enabled && new_dev == old_dev {
            return Ok(runtime.dto());
        }
        let change = UpdateTransition {
            old_enabled,
            old_dev,
            new_enabled,
            new_dev,
        };
        self.persist_update(&runtime, id, change, manifest.mcp.is_some())
            .await?;
        let (state, spawn_eager) = update_state(&manifest, new_enabled, new_dev);
        let generation = {
            let mut status = runtime.status();
            status.enabled = new_enabled;
            status.dev_mode = new_dev;
            status.state = state;
            status.child = None;
            status.live_token = None;
            status.error = None;
            status.crash_times.clear();
            status.restart_pending = false;
            status.generation += 1;
            status.generation
        };
        runtime.emit(generation);
        if new_enabled {
            self.provision(&manifest).await?;
        }
        if spawn_eager {
            spawn_background(Arc::clone(&runtime));
        }
        Ok(runtime.dto())
    }

    async fn persist_update(
        &self,
        runtime: &Arc<PluginRuntime>,
        id: &str,
        change: UpdateTransition,
        manifest_has_mcp: bool,
    ) -> Result<(), PluginApiError> {
        let mcp_name = format!("plugin.{id}");
        if change.enabling() && manifest_has_mcp {
            self.write_mcp_for(runtime)
                .map_err(PluginApiError::Internal)?;
        }
        if change.disabling() && manifest_has_mcp {
            self.remove_mcp_entry(&mcp_name)
                .map_err(PluginApiError::Internal)?;
        }
        self.save_update_file(runtime, id, change, manifest_has_mcp)?;
        if change.disabling() || change.entering_dev() {
            stop_child(runtime).await;
        }
        if change.disabling() && manifest_has_mcp {
            self.mcp_host.forget(&mcp_name).await;
        }
        Ok(())
    }

    fn save_update_file(
        &self,
        runtime: &Arc<PluginRuntime>,
        id: &str,
        change: UpdateTransition,
        manifest_has_mcp: bool,
    ) -> Result<(), PluginApiError> {
        let mcp_name = format!("plugin.{id}");
        let mut file = lock_file(&self.file);
        let mut next = file.clone();
        if change.new_enabled != change.old_enabled {
            if change.new_enabled {
                next.disabled.retain(|disabled| disabled != id);
            } else if !next.disabled.iter().any(|disabled| disabled == id) {
                next.disabled.push(id.to_string());
            }
        }
        if change.new_dev != change.old_dev {
            if let Some(path) = runtime.explicit_path() {
                for entry in &mut next.external {
                    if same_entry_path(entry, &path, &self.config_root) {
                        entry.dev_mode = change.new_dev;
                    }
                }
            }
        }
        if let Err(error) = save_plugins_file(&self.config_path, &next) {
            let rollback = if change.enabling() && manifest_has_mcp {
                self.remove_mcp_entry(&mcp_name)
            } else if change.disabling() && manifest_has_mcp {
                self.write_mcp_for(runtime)
            } else {
                Ok(())
            };
            let message = match rollback {
                Ok(()) => error.to_string(),
                Err(rollback_error) => format!("{error}; rollback failed: {rollback_error}"),
            };
            return Err(PluginApiError::Internal(message));
        }
        *file = next;
        Ok(())
    }

    pub(crate) async fn remove_external(&self, id: &str) -> Result<(), PluginApiError> {
        let _ops = self.ops.lock().await;
        let runtime = self.runtime_for(id)?;
        let path = match &runtime.origin {
            Origin::Discovered => {
                return Err(PluginApiError::BadRequest(format!(
                    "plugin '{id}' is discovered from {}; remove its directory or disable it instead",
                    self.config_root.join("plugins").display()
                )));
            }
            Origin::Explicit(path) => path.clone(),
        };
        let _gate = runtime.startup.lock().await;
        let manifest_has_mcp = runtime.manifest().mcp.is_some();
        let mcp_name = format!("plugin.{id}");
        if manifest_has_mcp {
            self.remove_mcp_entry(&mcp_name)
                .map_err(PluginApiError::Internal)?;
        }
        let saved = {
            let mut file = lock_file(&self.file);
            let mut next = file.clone();
            next.external
                .retain(|entry| !same_entry_path(entry, &path, &self.config_root));
            match save_plugins_file(&self.config_path, &next) {
                Ok(()) => {
                    *file = next;
                    Ok(())
                }
                Err(error) => Err(error),
            }
        };
        if let Err(error) = saved {
            let rollback = if manifest_has_mcp {
                self.write_mcp_for(&runtime)
            } else {
                Ok(())
            };
            let message = match rollback {
                Ok(()) => error.to_string(),
                Err(rollback_error) => format!("{error}; rollback failed: {rollback_error}"),
            };
            return Err(PluginApiError::Internal(message));
        }
        if manifest_has_mcp {
            self.mcp_host.forget(&mcp_name).await;
        }
        stop_child(&runtime).await;
        let generation = {
            let mut status = runtime.status();
            status.generation += 1;
            status.generation
        };
        runtime.emit(generation);
        self.plugins
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(id);
        Ok(())
    }

    pub(crate) async fn reload(&self, id: &str) -> Result<PluginStatusDto, PluginApiError> {
        let _ops = self.ops.lock().await;
        let runtime = self.runtime_for(id)?;
        let manifest =
            parse_manifest_file(&runtime.manifest_path).map_err(PluginApiError::BadRequest)?;
        if manifest.id != runtime.id {
            return Err(PluginApiError::BadRequest(format!(
                "plugin.json id changed from '{}' to '{}'",
                runtime.id, manifest.id
            )));
        }
        let _gate = runtime.startup.lock().await;
        let dev_mode = runtime.status().dev_mode;
        if dev_mode
            && manifest
                .server
                .as_ref()
                .and_then(|server| server.dev_url.as_ref())
                .is_none()
        {
            return Err(PluginApiError::BadRequest(
                "devMode is only valid for external plugins with a dev URL".into(),
            ));
        }
        let old_manifest = runtime.manifest();
        let old_has_mcp = old_manifest.mcp.is_some();
        let new_has_mcp = manifest.mcp.is_some();
        let enabled = runtime.status().enabled;
        let mcp_name = format!("plugin.{id}");
        let sync = if enabled && new_has_mcp {
            self.write_mcp_entry(id, &manifest, &runtime.manifest_dir)
        } else if old_has_mcp || new_has_mcp {
            self.remove_mcp_entry(&mcp_name)
        } else {
            Ok(())
        };
        if let Err(error) = sync {
            return Err(PluginApiError::Internal(error));
        }
        if (!enabled || !new_has_mcp) && (old_has_mcp || new_has_mcp) {
            self.mcp_host.forget(&mcp_name).await;
        }
        stop_child(&runtime).await;
        *runtime
            .manifest
            .lock()
            .unwrap_or_else(|poison| poison.into_inner()) = manifest.clone();
        let mut spawn_eager = false;
        let generation;
        {
            let mut status = runtime.status();
            status.child = None;
            status.live_token = None;
            status.error = None;
            status.crash_times.clear();
            status.restart_pending = false;
            if !enabled {
                status.state = State::Disabled;
            } else if status.dev_mode {
                status.state = State::Dev;
            } else if manifest.server.is_none() {
                status.state = State::Running;
            } else if manifest.server.as_ref().is_some_and(|server| !server.lazy) {
                status.state = State::Starting;
                spawn_eager = true;
            } else {
                status.state = State::Idle;
            }
            status.generation += 1;
            generation = status.generation;
        }
        runtime.emit(generation);
        if enabled {
            self.provision(&manifest).await?;
        }
        if spawn_eager {
            spawn_background(Arc::clone(&runtime));
        }
        Ok(runtime.dto())
    }

    pub(crate) async fn resolve_external_target(
        &self,
        id: &str,
    ) -> Result<ExternalProxyTarget, PluginApiError> {
        let runtime = self.runtime_for(id)?;
        let manifest = runtime.manifest();
        let Some(server) = manifest.server.as_ref() else {
            return Err(PluginApiError::NotFound(format!(
                "plugin '{id}' has no HTTP server"
            )));
        };
        {
            let status = runtime.status();
            if !status.enabled {
                return Err(PluginApiError::NotFound(format!(
                    "plugin '{id}' is disabled"
                )));
            }
            if status.state == State::Crashed {
                return Err(PluginApiError::Unavailable(
                    status
                        .error
                        .clone()
                        .unwrap_or_else(|| format!("plugin '{id}' crashed")),
                ));
            }
            if status.dev_mode {
                return Ok(ExternalProxyTarget {
                    upstream_base: server.dev_url.clone().unwrap_or_default(),
                    token: None,
                    prefix: format!("/ext/{id}"),
                    max_ws_bytes: server.max_ws_bytes,
                    guard: runtime.tracker.begin(),
                });
            }
        }
        ensure_managed_running(&runtime).await?;
        let status = runtime.status();
        if status.state == State::Crashed {
            return Err(PluginApiError::Unavailable(
                status
                    .error
                    .clone()
                    .unwrap_or_else(|| format!("plugin '{id}' crashed")),
            ));
        }
        let child = status
            .child
            .as_ref()
            .ok_or_else(|| PluginApiError::Unavailable(format!("plugin '{id}' is not running")))?;
        let target = ExternalProxyTarget {
            upstream_base: format!("http://127.0.0.1:{}", child.port),
            token: Some(child.token.clone()),
            prefix: format!("/ext/{id}"),
            max_ws_bytes: server.max_ws_bytes,
            guard: runtime.tracker.begin(),
        };
        Ok(target)
    }

    pub(crate) fn attach_apps(&self, stores: AppStores) {
        let _ = self.apps.set(stores);
    }

    pub(crate) async fn provision_apps(&self) -> anyhow::Result<()> {
        let manifests: Vec<Manifest> = {
            let plugins = self
                .plugins
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            plugins
                .values()
                .filter(|runtime| runtime.status().enabled)
                .map(|runtime| runtime.manifest())
                .collect()
        };
        for manifest in manifests {
            self.provision(&manifest)
                .await
                .map_err(|error| anyhow!("provisioning App '{}': {error:?}", manifest.id))?;
        }
        Ok(())
    }

    async fn provision(&self, manifest: &Manifest) -> Result<(), PluginApiError> {
        let (Some(app), Some(stores)) = (&manifest.app, self.apps.get()) else {
            return Ok(());
        };
        let dir = store::DataRoot::new(&self.data_root).app_dir(&manifest.id);
        std::fs::create_dir_all(&dir)
            .map_err(|error| PluginApiError::Internal(format!("{}: {error}", dir.display())))?;
        stores
            .projects
            .upsert_app(&manifest.id, &app.title, dir, app.tools.clone())
            .await
            .map_err(|error| PluginApiError::Internal(error.to_string()))?;
        Ok(())
    }

    async fn app_busy(&self, runtime: &Arc<PluginRuntime>) -> bool {
        let Some(stores) = self.apps.get() else {
            return false;
        };
        runtime.manifest().app.is_some()
            && api::plugins::project_turn_active(
                &stores.sessions,
                &stores.steers,
                &format!("app_{}", runtime.id),
            )
            .await
    }

    async fn restart_for_secrets(&self, runtime: &Arc<PluginRuntime>, respawn: bool) {
        let eager = respawn && runtime.manifest().server.as_ref().is_some_and(|s| !s.lazy);
        let generation = {
            let _gate = runtime.startup.lock().await;
            stop_child(runtime).await;
            let mut status = runtime.status();
            status.restart_pending = false;
            status.child = None;
            if status.state == State::Running && !status.dev_mode {
                status.state = if eager { State::Starting } else { State::Idle };
            }
            status.generation += 1;
            status.generation
        };
        runtime.emit(generation);
        if eager {
            spawn_background(Arc::clone(runtime));
        }
    }

    pub(crate) fn secret_names(&self, id: &str) -> Result<Vec<String>, PluginApiError> {
        self.runtime_for(id)?;
        self.secrets
            .names(id)
            .map_err(|error| PluginApiError::Internal(error.to_string()))
    }

    pub(crate) async fn update_secrets(
        &self,
        id: &str,
        set: BTreeMap<String, String>,
        remove: Vec<String>,
    ) -> Result<(), PluginApiError> {
        let runtime = self.runtime_for(id)?;
        self.secrets
            .update(id, &set, &remove)
            .map_err(|error| match error.kind() {
                std::io::ErrorKind::InvalidInput => PluginApiError::BadRequest(error.to_string()),
                _ => PluginApiError::Internal(error.to_string()),
            })?;
        if runtime.status().child.is_none() {
            return Ok(());
        }
        if self.app_busy(&runtime).await {
            runtime.status().restart_pending = true;
            runtime.emit(runtime.status().generation);
        } else {
            self.restart_for_secrets(&runtime, true).await;
        }
        Ok(())
    }

    pub(crate) async fn quiesce(&self, id: &str) -> Result<(), PluginApiError> {
        let runtime = self.runtime_for(id)?;
        if matches!(runtime.origin, Origin::Discovered) {
            return Err(PluginApiError::BadRequest(format!(
                "plugin '{id}' is discovered from {}; remove its directory or disable it instead",
                self.config_root.join("plugins").display()
            )));
        }
        self.restart_for_secrets(&runtime, false).await;
        Ok(())
    }

    pub(crate) async fn reap_idle_at(&self, now_ms: u64) {
        let runtimes: Vec<Arc<PluginRuntime>> = self
            .plugins
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .values()
            .cloned()
            .collect();
        for runtime in runtimes {
            if runtime.status().restart_pending && !self.app_busy(&runtime).await {
                self.restart_for_secrets(&runtime, true).await;
            }
            let manifest = runtime.manifest();
            let Some(server) = manifest.server.as_ref() else {
                continue;
            };
            if server.idle_timeout_ms == 0 {
                continue;
            }
            if runtime.tracker.in_flight() > 0 {
                continue;
            }
            let started_at = {
                let status = runtime.status();
                if !status.enabled
                    || status.dev_mode
                    || status.state != State::Running
                    || status.child.is_none()
                {
                    continue;
                }
                status
                    .child
                    .as_ref()
                    .map(|child| child.started_at_ms)
                    .unwrap_or(0)
            };
            let last_activity = {
                let value = runtime.tracker.last_activity_ms();
                if value == 0 {
                    started_at
                } else {
                    value
                }
            };
            if now_ms.saturating_sub(last_activity) < server.idle_timeout_ms {
                continue;
            }
            let _gate = runtime.startup.lock().await;
            let should_stop = {
                let status = runtime.status();
                status.enabled
                    && !status.dev_mode
                    && status.state == State::Running
                    && status.child.is_some()
                    && runtime.tracker.in_flight() == 0
            };
            if !should_stop {
                continue;
            }
            stop_child(&runtime).await;
            {
                let mut status = runtime.status();
                status.state = State::Idle;
                status.child = None;
                status.live_token = None;
                status.error = None;
            }
        }
    }
}

fn same_entry_path(entry: &ExternalEntry, target: &Path, config_root: &Path) -> bool {
    let raw = PathBuf::from(&entry.path);
    let abs = if raw.is_absolute() {
        raw
    } else {
        config_root.join(raw)
    };
    match std::fs::canonicalize(&abs) {
        Ok(path) => path == target,
        Err(_) => abs == target,
    }
}

#[derive(Clone, Copy)]
struct UpdateTransition {
    old_enabled: bool,
    old_dev: bool,
    new_enabled: bool,
    new_dev: bool,
}

impl UpdateTransition {
    fn disabling(self) -> bool {
        self.old_enabled && !self.new_enabled
    }

    fn enabling(self) -> bool {
        !self.old_enabled && self.new_enabled
    }

    fn entering_dev(self) -> bool {
        self.new_enabled && self.new_dev && !self.old_dev
    }
}

fn update_state(manifest: &Manifest, enabled: bool, dev: bool) -> (State, bool) {
    if !enabled {
        return (State::Disabled, false);
    }
    if dev {
        return (State::Dev, false);
    }
    if manifest.server.is_none() {
        return (State::Running, false);
    }
    if manifest.server.as_ref().is_some_and(|server| server.lazy) {
        (State::Idle, false)
    } else {
        (State::Starting, true)
    }
}

fn backoff_ms(crash_count: usize) -> u64 {
    match crash_count {
        0 | 1 => 1000,
        2 => 2000,
        _ => 4000,
    }
}

fn record_crash(runtime: &Arc<PluginRuntime>, error: &str) -> (bool, usize, Option<u64>) {
    let now = now_ms();
    let mut status = runtime.status();
    status.error = Some(error.to_string());
    status
        .crash_times
        .retain(|time| now.saturating_sub(*time) <= 60_000);
    status.crash_times.push(now);
    let count = status.crash_times.len();
    if count >= 3 {
        status.state = State::Crashed;
        status.child = None;
        status.live_token = None;
        status.generation += 1;
        (true, count, Some(status.generation))
    } else {
        status.state = State::Starting;
        (false, count, None)
    }
}

fn schedule_restart(runtime: Arc<PluginRuntime>, delay: u64) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(delay));
        tick.tick().await;
        tick.tick().await;
        let proceed = {
            let status = runtime.status();
            status.enabled && !status.dev_mode && status.state == State::Starting
        };
        if proceed {
            let _ = ensure_managed_running(&runtime).await;
        }
    });
}

fn spawn_background(runtime: Arc<PluginRuntime>) {
    if runtime.host_api_port.get().is_none() {
        return;
    }
    tokio::spawn(async move {
        let _ = ensure_managed_running(&runtime).await;
    });
}

fn path_alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

async fn stop_child(runtime: &Arc<PluginRuntime>) {
    let child = {
        let mut status = runtime.status();
        status.live_token = None;
        status.child.take()
    };
    let Some(child) = child else {
        runtime.remove_orphan();
        return;
    };
    runtime.remove_orphan();
    tools::orphans::terminate_group(child.pid);
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    let mut tick = tokio::time::interval(Duration::from_millis(25));
    while path_alive(child.pid) && std::time::Instant::now() < deadline {
        tick.tick().await;
    }
    tools::orphans::terminate_group(child.pid);
    runtime.remove_orphan();
}

async fn ensure_managed_running(runtime: &Arc<PluginRuntime>) -> Result<(), PluginApiError> {
    let _gate = runtime.startup.lock().await;
    {
        let status = runtime.status();
        if !status.enabled {
            return Err(PluginApiError::Unavailable(format!(
                "plugin '{}' is disabled",
                runtime.id
            )));
        }
        if status.state == State::Crashed {
            return Err(PluginApiError::Unavailable(
                status
                    .error
                    .clone()
                    .unwrap_or_else(|| format!("plugin '{}' crashed", runtime.id)),
            ));
        }
        if status.dev_mode {
            return Ok(());
        }
        if status.state == State::Running && status.child.is_some() {
            return Ok(());
        }
    }
    let manifest = runtime.manifest();
    let Some(server) = manifest.server.as_ref() else {
        return Ok(());
    };
    let Some(host_port) = runtime.host_api_port.get().copied() else {
        return Err(PluginApiError::Unavailable(
            "host API port is not bound".into(),
        ));
    };
    let mut last_error = String::new();
    for attempt in 0..2 {
        let token: String = crate::random_secret()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        {
            let mut status = runtime.status();
            if !status.enabled || status.dev_mode {
                return Err(PluginApiError::Unavailable(
                    "plugin state changed while starting".into(),
                ));
            }
            status.live_token = Some(token.clone());
        }
        match spawn_and_health(runtime, &manifest, server, host_port, &token).await {
            Ok((child, exit_rx)) => {
                let pid = child.pid;
                {
                    let mut status = runtime.status();
                    if !status.enabled || status.dev_mode {
                        status.live_token = None;
                        drop(status);
                        runtime.remove_orphan();
                        tools::orphans::terminate_group(pid);
                        return Err(PluginApiError::BadRequest(
                            "plugin state changed while starting".into(),
                        ));
                    }
                    status.child = Some(child);
                    status.state = State::Running;
                    status.error = None;
                }
                spawn_monitor(Arc::clone(runtime), pid, exit_rx);
                return Ok(());
            }
            Err(error) => {
                last_error = error.clone();
                runtime.status().live_token = None;
                let (crashed, count, generation) = record_crash(runtime, &error);
                if crashed {
                    if let Some(generation) = generation {
                        runtime.emit(generation);
                    }
                    let message = runtime
                        .status()
                        .error
                        .clone()
                        .unwrap_or_else(|| error.clone());
                    return Err(PluginApiError::Unavailable(message));
                }
                if attempt == 0 {
                    continue;
                }
                schedule_restart(Arc::clone(runtime), backoff_ms(count));
            }
        }
    }
    Err(PluginApiError::BadGateway(last_error))
}

fn spawn_monitor(
    runtime: Arc<PluginRuntime>,
    pid: u32,
    mut exit_rx: watch::Receiver<Option<String>>,
) {
    tokio::spawn(async move {
        while exit_rx.borrow().is_none() {
            if exit_rx.changed().await.is_err() {
                return;
            }
        }
        let last = runtime.last_stderr_line();
        let description = exit_rx.borrow().clone().unwrap_or_default();
        let error = if last.is_empty() { description } else { last };
        handle_unexpected_exit(runtime, pid, error).await;
    });
}

async fn handle_unexpected_exit(runtime: Arc<PluginRuntime>, pid: u32, error: String) {
    let _gate = runtime.startup.lock().await;
    {
        let mut status = runtime.status();
        if status.child.as_ref().map(|child| child.pid) != Some(pid) {
            return;
        }
        status.child = None;
        status.live_token = None;
        if status.state != State::Running {
            return;
        }
        status.state = State::Starting;
    }
    runtime.remove_orphan();
    let (crashed, count, generation) = record_crash(&runtime, &error);
    if crashed {
        if let Some(generation) = generation {
            runtime.emit(generation);
        }
    } else {
        let generation = {
            let mut status = runtime.status();
            status.generation += 1;
            status.generation
        };
        runtime.emit(generation);
        schedule_restart(Arc::clone(&runtime), backoff_ms(count));
    }
}

fn pick_port() -> Result<u16, String> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")
        .map_err(|error| format!("binding loopback port: {error}"))?;
    let port = listener
        .local_addr()
        .map_err(|error| format!("reading loopback port: {error}"))?
        .port();
    drop(listener);
    Ok(port)
}

fn spawn_stderr_reader(runtime: Arc<PluginRuntime>, stderr: tokio::process::ChildStderr) {
    tokio::spawn(async move {
        let mut reader = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            let line = truncate_log_line(&line);
            runtime.push_log(line.clone());
            *runtime
                .last_stderr
                .lock()
                .unwrap_or_else(|poison| poison.into_inner()) = line;
        }
    });
}

fn spawn_watcher(
    mut child: tokio::process::Child,
    pid: u32,
    plugin_id: String,
) -> watch::Receiver<Option<String>> {
    let (exit_tx, exit_rx) = watch::channel(None::<String>);
    tokio::spawn(async move {
        let description = match child.wait().await {
            Ok(status) => format!("plugin '{plugin_id}' exited with {status}"),
            Err(error) => format!("plugin '{plugin_id}' wait failed: {error}"),
        };
        let _ = exit_tx.send(Some(description));
    });
    let _ = pid;
    exit_rx
}

async fn spawn_and_health(
    runtime: &Arc<PluginRuntime>,
    manifest: &Manifest,
    server: &ServerConfig,
    host_port: u16,
    token: &str,
) -> Result<(ManagedChild, watch::Receiver<Option<String>>), String> {
    let port = pick_port()?;
    let host_api = format!("http://127.0.0.1:{host_port}/plugin-host/v1");
    let command: Vec<String> = server
        .command
        .iter()
        .map(|arg| {
            expand_server_value(
                arg,
                port,
                &runtime.manifest_dir,
                &runtime.config_root,
                &host_api,
            )
        })
        .collect();
    let mut process = Command::new(&command[0]);
    process.args(&command[1..]);
    if let Some(cwd) = &server.cwd {
        process.current_dir(expand_server_value(
            cwd,
            port,
            &runtime.manifest_dir,
            &runtime.config_root,
            &host_api,
        ));
    }
    for (key, value) in &server.env {
        process.env(
            key,
            expand_server_value(
                value,
                port,
                &runtime.manifest_dir,
                &runtime.config_root,
                &host_api,
            ),
        );
    }
    let secrets = runtime
        .secrets
        .values(&runtime.id)
        .map_err(|error| format!("reading secrets of '{}': {error}", runtime.id))?;
    process.envs(secrets);
    process.env("WICK_PLUGIN_PORT", port.to_string());
    process.env("WICK_PLUGIN_DIR", &runtime.manifest_dir);
    process.env("WICK_CONFIG_ROOT", &runtime.config_root);
    process.env("WICK_PLUGIN_TOKEN", token);
    process.env("WICK_HOST_API", &host_api);
    process.stdin(std::process::Stdio::null());
    process.stdout(std::process::Stdio::null());
    process.stderr(std::process::Stdio::piped());
    process.process_group(0);
    let mut child = process
        .spawn()
        .map_err(|error| format!("spawning plugin '{}': {error}", manifest.id))?;
    let pid = child
        .id()
        .ok_or_else(|| format!("plugin '{}' has no process id", manifest.id))?;
    if let Some(stderr) = child.stderr.take() {
        spawn_stderr_reader(Arc::clone(runtime), stderr);
    }
    if let Err(error) = tools::orphans::write_record(&runtime.orphan_dir, &runtime.id, pid) {
        eprintln!(
            "plugin '{}': cannot record orphan process group {pid}: {error}",
            runtime.id
        );
    }
    let exit_rx = spawn_watcher(child, pid, manifest.id.clone());
    let client = Client::builder()
        .timeout(Duration::from_millis(500))
        .build()
        .map_err(|error| format!("building health client: {error}"))?;
    let url = format!("http://127.0.0.1:{port}{}", server.health_path);
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    let mut poll = tokio::time::interval(Duration::from_millis(100));
    poll.tick().await;
    loop {
        if let Some(description) = exit_rx.borrow().clone() {
            runtime.remove_orphan();
            let last = runtime.last_stderr_line();
            return Err(if last.is_empty() { description } else { last });
        }
        let healthy = match client.get(&url).send().await {
            Ok(response) => response.status().is_success(),
            Err(_) => false,
        };
        if healthy {
            break;
        }
        if let Some(description) = exit_rx.borrow().clone() {
            runtime.remove_orphan();
            let last = runtime.last_stderr_line();
            return Err(if last.is_empty() { description } else { last });
        }
        if std::time::Instant::now() >= deadline {
            runtime.remove_orphan();
            tools::orphans::terminate_group(pid);
            return Err(format!(
                "plugin '{}' health check timed out after 5s",
                manifest.id
            ));
        }
        poll.tick().await;
    }
    Ok((
        ManagedChild {
            pid,
            port,
            token: token.to_string(),
            started_at_ms: now_ms(),
        },
        exit_rx,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(value: Value) -> Result<Manifest, String> {
        let raw: RawManifest = serde_json::from_value(value).map_err(|error| error.to_string())?;
        validate_manifest(raw)
    }

    #[test]
    fn capabilities_are_allowlisted_and_listed_in_summary() {
        let allowed = manifest(json!({
            "schemaVersion": 1,
            "id": "cap-plugin",
            "capabilities": ["projects.read"],
            "mcp": {"command": ["true"]}
        }))
        .unwrap();
        assert_eq!(allowed.capabilities, vec!["projects.read"]);
        assert_eq!(
            manifest_summary(&allowed).capabilities,
            vec!["projects.read"]
        );

        let error = manifest(json!({
            "schemaVersion": 1,
            "id": "bad-cap-plugin",
            "capabilities": ["nope"],
            "mcp": {"command": ["true"]}
        }))
        .unwrap_err();
        assert!(error.contains("capability"), "{error}");
        assert!(error.contains("nope"), "{error}");
    }

    #[test]
    fn manifest_without_capabilities_stays_valid() {
        let old = manifest(json!({
            "schemaVersion": 1,
            "id": "old-plugin",
            "mcp": {"command": ["true"]}
        }))
        .unwrap();
        assert!(old.capabilities.is_empty());
        assert!(manifest_summary(&old).capabilities.is_empty());
    }

    #[test]
    fn skills_folder_is_one_name_and_may_be_the_only_part() {
        let only = manifest(json!({"schemaVersion": 1, "id": "s", "skills": "skills"})).unwrap();
        assert_eq!(only.skills.as_deref(), Some("skills"));
        for bad in ["", ".", "..", "a/b", "..\\x"] {
            let error =
                manifest(json!({"schemaVersion": 1, "id": "s", "skills": bad})).unwrap_err();
            assert!(error.contains("skills"), "{bad}: {error}");
        }
    }
    #[test]
    fn host_api_placeholder_expands_and_unknown_names_stay_rejected() {
        let parsed = manifest(json!({
            "schemaVersion": 1,
            "id": "host-plugin",
            "server": {
                "command": ["node", "${WICK_HOST_API}/script.js"],
                "env": {"API": "${WICK_HOST_API}"}
            }
        }))
        .unwrap();
        let server = parsed.server.unwrap();
        let host_api = "http://127.0.0.1:41234/plugin-host/v1";
        let dir = Path::new("/tmp/plugin");
        let root = Path::new("/tmp/config");
        assert_eq!(
            expand_server_value(&server.command[1], 9999, dir, root, host_api),
            format!("{host_api}/script.js")
        );
        assert_eq!(
            expand_server_value(&server.env["API"], 9999, dir, root, host_api),
            host_api
        );

        let error = manifest(json!({
            "schemaVersion": 1,
            "id": "bad-host-plugin",
            "server": {
                "command": ["node"],
                "env": {"API": "${WICK_HOST_API_TYPO}"}
            }
        }))
        .unwrap_err();
        assert!(error.contains("placeholder"), "{error}");
    }
}
