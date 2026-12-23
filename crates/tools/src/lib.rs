#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
pub mod background;
pub mod bash;
mod bm25;
pub mod browser;
pub mod build;
pub mod craft;
pub mod doc_create;
pub mod docs;
pub mod edit;
pub mod execute;
pub mod figcraft;
pub mod find;
pub mod grep;
pub mod greprewrite;
pub mod intercept;
pub mod jail;
pub mod mcp;
pub mod mcp_config;
pub mod mcp_host;
pub mod mcpclient;
pub mod orphans;
pub mod personas;
pub mod project_docs;
pub mod read;
pub mod readurl;
pub mod sandbox;
pub mod seen;
pub mod skillpath;
pub mod skills;
pub mod skillsearch;
pub mod skillstore;
pub mod skillview;
pub mod subagents;
pub mod tag;
pub mod websearch;
pub mod write;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;

tokio::task_local! {
    /// Set while a tool call runs for an `execute` script.
    pub(crate) static IN_SCRIPT: ();
}

pub use jail::ProjectJail;
pub use mcp::McpServer;
pub use mcpclient::{McpListing, McpTool, Unlisted};
pub use seen::SeenLines;

#[derive(Clone, Debug, Default)]
pub struct ToolOutput {
    pub text: String,
    pub data: Option<Value>,
}

impl ToolOutput {
    pub fn text(text: String) -> Self {
        Self { text, data: None }
    }

    pub fn structured(text: String, data: Value) -> Self {
        Self {
            text,
            data: Some(data),
        }
    }
}

impl std::fmt::Display for ToolOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::ops::Deref for ToolOutput {
    type Target = str;

    fn deref(&self) -> &str {
        &self.text
    }
}

impl AsRef<str> for ToolOutput {
    fn as_ref(&self) -> &str {
        &self.text
    }
}

impl PartialEq<str> for ToolOutput {
    fn eq(&self, other: &str) -> bool {
        self.text == other
    }
}

impl PartialEq<&str> for ToolOutput {
    fn eq(&self, other: &&str) -> bool {
        self.text == *other
    }
}

impl PartialEq<String> for ToolOutput {
    fn eq(&self, other: &String) -> bool {
        &self.text == other
    }
}

impl PartialEq<ToolOutput> for &str {
    fn eq(&self, other: &ToolOutput) -> bool {
        *self == other.text
    }
}

impl PartialEq<ToolOutput> for String {
    fn eq(&self, other: &ToolOutput) -> bool {
        self == &other.text
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    #[error("{0}")]
    Message(String),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

impl ToolError {
    pub fn msg(message: impl Into<String>) -> Self {
        Self::Message(message.into())
    }
}

pub type ToolResult<T> = std::result::Result<T, ToolError>;

/// How long a failed graph call keeps `find` on its local path.
const GRAPH_COOLDOWN_SECS: u64 = 60;

#[derive(Clone, Debug)]
pub struct ToolConfig {
    pub root: PathBuf,
    pub spill_dir: PathBuf,
    pub max_read_bytes: usize,
    pub max_output_bytes: usize,
    /// Combined stdout/stderr cap for `execute`; overflow spills to `<session_dir>/exec/<exec_id>.out`.
    pub max_execute_output_bytes: usize,
    /// Sourced by every shell, so a new `PATH` entry applies to the next command without a
    /// rebuild or a daemon restart. Tool keys do not live here.
    pub env_file: Option<PathBuf>,
    pub project_env: BTreeMap<String, String>,
    pub tool_keys_file: Option<PathBuf>,
    /// `<config root>/mcp.json`: the MCP servers `execute` can reach.
    pub mcp_file: Option<PathBuf>,
    pub tool_policy: Option<wick_core::tool_policy::ToolPolicy>,
    /// The global skills root (`~/.agents/skills`), readable beyond the project root.
    pub global_skills: Option<PathBuf>,
    pub plugin_skills: Vec<PathBuf>,
    /// `<config root>/prompts`: the prompt overrides `wick://docs` lists.
    pub prompts_dir: Option<PathBuf>,
    pub mcp_host_url: Option<String>,
    pub session_url: Option<String>,
    pub reviewer: bool,
    pub subagent_role: Option<String>,
    pub supervision_enabled: bool,
    /// False when the Session's model takes no image input: `read` then refuses image files.
    pub image_input: bool,
    /// A harness cuts an MCP call that blocks longer (Antigravity: 3 minutes) and then dies, so
    /// every blocking tool wait is clamped to this many seconds. `None` keeps each tool's own cap.
    pub max_call_secs: Option<u64>,
    /// Record MCP tool results into `spill_dir/mcp_outputs/` for harnesses (like agy) that drop
    /// live tool outputs on the wire.
    pub capture_mcp_output: bool,
    /// A persistent `execute` interpreter above this RSS warns; `None` disables the report-only check.
    pub repl_rss_warn_bytes: Option<u64>,
}
impl ToolConfig {
    pub fn new(root: impl Into<PathBuf>, spill_dir: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            spill_dir: spill_dir.into(),
            max_read_bytes: 2 * 1024 * 1024,
            max_output_bytes: 1024 * 1024,
            max_execute_output_bytes: 16 * 1024, // matches SKILL_PAGE_BYTES; Pi cuts MCP output over 20 KB
            env_file: default_env_file(),
            project_env: BTreeMap::new(),
            tool_keys_file: None,
            mcp_file: None,
            tool_policy: None,
            global_skills: None,
            plugin_skills: Vec::new(),
            prompts_dir: None,
            session_url: None,
            mcp_host_url: None,
            reviewer: false,
            subagent_role: None,
            supervision_enabled: true,
            max_call_secs: None,
            image_input: true,
            capture_mcp_output: false,
            repl_rss_warn_bytes: Some(512 * 1024 * 1024),
        }
    }
}

/// `$XDG_CONFIG_HOME/wick-loop/env`, or `~/.config/wick-loop/env`: the User's runtime
/// environment. The daemon names `<config root>/env` explicitly, because a Session's `HOME` is a
/// harness pi-home.
fn default_env_file() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))?;
    Some(config.join("wick-loop").join("env"))
}

#[derive(Clone)]
pub struct Toolbox {
    config: ToolConfig,
    jail: ProjectJail,
    seen: Arc<SeenLines>,
    background: Arc<background::BackgroundManager>,
    mcp: Arc<mcpclient::McpRegistry>,
    /// A graph RPC failure spends the rest of the 60s cooldown, so `find` goes local first.
    graph_unhealthy_until: Arc<std::sync::Mutex<Option<std::time::Instant>>>,
    repl: Option<Arc<execute::ReplRuntime>>,
    descriptions: Arc<execute::DescriptionCache>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SubagentKind {
    None,
    Reviewer,
    Scout,
    Worker,
    Goldfish,
}

impl SubagentKind {
    /// The catalogue role this Session's gate asks about.
    fn role(self) -> wick_core::toolset::Role {
        use wick_core::toolset::Role;
        match self {
            SubagentKind::None => Role::Elephant,
            SubagentKind::Reviewer => Role::Reviewer,
            SubagentKind::Scout => Role::Scout,
            SubagentKind::Worker => Role::Worker,
            SubagentKind::Goldfish => Role::Goldfish,
        }
    }
}

impl Toolbox {
    pub fn new(config: ToolConfig) -> io::Result<Self> {
        let spill_dir = config.spill_dir.clone();
        let seen_dir = spill_dir
            .parent()
            .map(|session| session.join("seen"))
            .unwrap_or_else(|| spill_dir.join("seen"));
        let mut jail = ProjectJail::new(&config.root)?.with_plugin_skills(&config.plugin_skills);
        if let Some(global) = &config.global_skills {
            jail = jail.with_extra_root(global);
        }
        let background = Arc::new(background::BackgroundManager::new(spill_dir, &config.root));
        let mcp = mcpclient::McpRegistry::load_with(
            &config.root,
            config.mcp_file.as_deref(),
            config.tool_policy.as_ref(),
        );
        let mcp = mcp.with_project_env(config.project_env.clone());
        let mcp = match &config.mcp_host_url {
            Some(url) => mcp.with_host(mcp_host::HostLink::new(url.clone())),
            None => mcp,
        };
        let mcp = Arc::new(mcp);
        Ok(Self {
            background,
            config,
            jail,
            seen: Arc::new(SeenLines::open(seen_dir)),
            mcp,
            graph_unhealthy_until: Arc::new(std::sync::Mutex::new(None)),
            repl: Some(Arc::new(execute::ReplRuntime::new())),
            descriptions: Arc::new(execute::DescriptionCache::new()),
        })
    }

    /// Hand background exit notices to the daemon by appending them to the
    /// Session's notice file. Draining here makes the hand-off exactly once.
    pub async fn flush_notices(&self) -> io::Result<()> {
        let notices = self.background.take_notices().await;
        if notices.is_empty() {
            return Ok(());
        }
        let path = self
            .config
            .spill_dir
            .parent()
            .map(|session| session.join("notices.jsonl"))
            .unwrap_or_else(|| self.config.spill_dir.join("notices.jsonl"));
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)?;
        for notice in notices {
            let line = serde_json::json!({ "text": notice });
            std::io::Write::write_all(&mut file, format!("{line}\n").as_bytes())?;
        }
        Ok(())
    }

    pub fn root(&self) -> &Path {
        self.jail.root()
    }

    pub fn global_skills(&self) -> Option<&Path> {
        self.config.global_skills.as_deref()
    }

    pub fn plugin_skills(&self) -> &[PathBuf] {
        &self.config.plugin_skills
    }

    pub fn skill_scope(&self) -> skills::Scope {
        skills::Scope {
            extra: self.config.plugin_skills.clone(),
            servers: Some(self.mcp.visible_servers()),
        }
    }
    pub fn prompts_dir(&self) -> Option<&Path> {
        self.config.prompts_dir.as_deref()
    }

    /// The longest a blocking call may wait: `max`, lowered to the harness cap.
    pub(crate) fn cap_secs(&self, max: u64) -> u64 {
        self.config
            .max_call_secs
            .map_or(max, |cap| cap.min(max))
            .max(1)
    }

    /// `requested` seconds (else `default`), at least 1, at most `max` and the harness cap.
    pub fn call_secs(&self, requested: Option<u64>, default: u64, max: u64) -> u64 {
        requested.unwrap_or(default).clamp(1, self.cap_secs(max))
    }

    pub fn spill_dir(&self) -> &Path {
        &self.config.spill_dir
    }

    pub(crate) fn repl(&self) -> Option<&Arc<execute::ReplRuntime>> {
        self.repl.as_ref()
    }

    pub(crate) fn description_cache(&self) -> Arc<execute::DescriptionCache> {
        Arc::clone(&self.descriptions)
    }

    pub(crate) fn repl_rss_warn_bytes(&self) -> Option<u64> {
        self.config.repl_rss_warn_bytes
    }

    /// A clone that reaches no interpreter: any long-lived task that keeps a Toolbox alive must use
    /// this, or the REPL's child and task outlive the Session that owns it.
    pub(crate) fn without_repl(&self) -> Self {
        Self {
            repl: None,
            ..self.clone()
        }
    }

    pub(crate) fn apply_session_env(&self, cmd: &mut tokio::process::Command) {
        if let Some(session_dir) = self.config.spill_dir.parent() {
            cmd.env("WICK_SESSION_DIR", session_dir);
        }
        if let Some(global_skills) = self.global_skills() {
            cmd.env("WICK_GLOBAL_SKILLS", global_skills);
        }
    }

    pub fn seen(&self) -> &SeenLines {
        &self.seen
    }

    pub fn jail(&self) -> &ProjectJail {
        &self.jail
    }

    pub fn background(&self) -> &background::BackgroundManager {
        &self.background
    }

    pub(crate) fn mcp(&self) -> &mcpclient::McpRegistry {
        &self.mcp
    }

    pub(crate) fn has_mcp_server(&self, name: &str) -> bool {
        self.mcp.has_server(name)
    }

    pub(crate) fn is_graph_healthy(&self) -> bool {
        let until = *self
            .graph_unhealthy_until
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        match until {
            Some(until) => std::time::Instant::now() >= until,
            None => true,
        }
    }

    pub(crate) fn cool_graph(&self) {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(GRAPH_COOLDOWN_SECS);
        *self
            .graph_unhealthy_until
            .lock()
            .unwrap_or_else(|error| error.into_inner()) = Some(until);
    }

    pub fn image_input(&self) -> bool {
        self.config.image_input
    }

    pub fn capture_mcp_output(&self) -> bool {
        self.config.capture_mcp_output
    }

    pub fn max_read_bytes(&self) -> usize {
        self.config.max_read_bytes
    }

    /// tool_key reads a stored tool key from the file Settings writes, so a key saved in the UI
    /// reaches the next tool call without a shell, an export or a restart.
    pub fn tool_key(&self, variable: &str) -> Option<String> {
        let path = self.config.tool_keys_file.as_ref()?;
        let bytes = std::fs::read(path).ok()?;
        let keys: std::collections::BTreeMap<String, String> =
            serde_json::from_slice(&bytes).ok()?;
        keys.get(variable)
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    }

    /// The MCP tools `execute` exposes; a cached server is listed without starting.
    pub async fn mcp_tools(&self) -> ToolResult<Vec<McpTool>> {
        self.mcp.tools().await
    }

    /// Like `mcp_tools`, but gives up waiting after a few seconds so a slow start (cold
    /// `npx`) never stalls a script: the start goes on and the server is `unlisted`.
    pub async fn mcp_tools_soon(&self) -> McpListing {
        let tools = self
            .mcp
            .tools_within(std::time::Duration::from_millis(1500))
            .await;
        McpListing {
            tools,
            servers: self.mcp.summaries(),
            unlisted: self.mcp.unlisted().await,
        }
    }

    /// The shell prelude that loads the runtime env file and resolves the browser. Empty only
    /// when there is neither.
    pub fn env_prelude(&self) -> String {
        let mut prelude = String::new();
        if let Some(path) = &self.config.env_file {
            let path = path.display().to_string().replace('\'', "'\\''");
            prelude.push_str(&format!(
                "export WICK_ENV_FILE='{path}'\n[ -f '{path}' ] && . '{path}'\n"
            ));
        }
        for (name, value) in &self.config.project_env {
            let valid = name
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            if !valid {
                continue;
            }
            let value = value.replace('\'', "'\\''");
            prelude.push_str(&format!("export {name}='{value}'\n"));
        }
        prelude.push_str(&browser::env_prelude());
        prelude
    }

    pub fn max_output_bytes(&self) -> usize {
        self.config.max_output_bytes
    }

    pub fn max_execute_output_bytes(&self) -> usize {
        self.config.max_execute_output_bytes
    }

    pub async fn call(&self, name: &str, args: &Value) -> ToolResult<String> {
        self.call_parts(name, args).await.map(|(text, _)| text)
    }

    /// Like `call`, plus the images the model must see: only `execute` produces them, from a
    /// script's `read` of an image.
    pub async fn call_parts(
        &self,
        name: &str,
        args: &Value,
    ) -> ToolResult<(String, Vec<execute::Image>)> {
        if let Some(reason) = self.denied_reason(name) {
            return Err(ToolError::msg(reason));
        }
        match name {
            "execute" => execute::run_parts(Arc::new(self.clone()), args).await,
            other => self
                .dispatch_output(other, args)
                .await
                .map(|output| (output.text, Vec::new())),
        }
    }
    fn subagent_kind(&self) -> SubagentKind {
        match self.config.subagent_role.as_deref() {
            Some(role) if wick_core::steer::is_reviewer_role(role) => SubagentKind::Reviewer,
            Some("scout") => SubagentKind::Scout,
            Some("goldfish") => SubagentKind::Goldfish,
            Some(_) => SubagentKind::Worker,
            None if self.config.reviewer => SubagentKind::Reviewer,
            None => SubagentKind::None,
        }
    }

    pub(crate) fn is_scout(&self) -> bool {
        self.subagent_kind() == SubagentKind::Scout
    }

    pub(crate) fn is_goldfish(&self) -> bool {
        self.subagent_kind() == SubagentKind::Goldfish
    }

    /// Resolve a `read` path. A goldfish reads only the Project, the skill roots and its own
    /// Session directory; every other caller reads any path the account can open.
    pub(crate) fn resolve_read(&self, raw: &str) -> ToolResult<PathBuf> {
        if !self.is_goldfish() {
            return self.jail.resolve_any(raw);
        }
        let spill = &self.config.spill_dir;
        let session = spill
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
            .unwrap_or(spill);
        self.jail.resolve_goldfish(raw, session)
    }

    fn denied_reason(&self, name: &str) -> Option<String> {
        if self.builtin_disabled(name) {
            return Some(format!("{name} is disabled for this Project"));
        }
        if !self.config.supervision_enabled && matches!(name, "spawn" | "steer" | "stop" | "result")
        {
            return Some("plugin.supervision is disabled".into());
        }
        let kind = self.subagent_kind();
        if wick_core::toolset::allows(name, kind.role()) {
            return None;
        }
        let audience = match kind {
            SubagentKind::Goldfish => "goldfish",
            _ if matches!(name, "spawn" | "steer" | "stop" | "result" | "build") => "subagent",
            SubagentKind::Scout => "scout",
            SubagentKind::Reviewer => "reviewer",
            _ => "subagent",
        };
        Some(format!("{name} is unavailable to {audience} Sessions"))
    }

    fn availability(&self) -> wick_core::toolset::Availability {
        wick_core::toolset::Availability {
            role: self.subagent_kind().role(),
            session: self.config.session_url.is_some(),
        }
    }
    fn builtin_disabled(&self, name: &str) -> bool {
        self.config
            .tool_policy
            .as_ref()
            .is_some_and(|policy| policy.blocks_builtin(name))
    }
    pub(crate) fn tool_available(&self, name: &str) -> bool {
        if self.builtin_disabled(name) {
            return false;
        }
        if !self.config.supervision_enabled && matches!(name, "spawn" | "steer" | "stop" | "result")
        {
            return false;
        }
        wick_core::toolset::available(name, self.availability())
    }

    pub async fn call_inner(&self, name: &str, args: &Value) -> ToolResult<String> {
        self.call_output(name, args).await.map(|output| output.text)
    }

    pub async fn call_output(&self, name: &str, args: &Value) -> ToolResult<ToolOutput> {
        if let Some(reason) = self.denied_reason(name) {
            return Err(ToolError::msg(reason));
        }
        if name == "execute" {
            return execute::run_parts(Arc::new(self.clone()), args)
                .await
                .map(|(text, _)| ToolOutput::text(text));
        }
        self.dispatch_output(name, args).await
    }

    async fn dispatch_output(&self, name: &str, args: &Value) -> ToolResult<ToolOutput> {
        match name {
            "read" => {
                if args
                    .get("path")
                    .and_then(Value::as_str)
                    .is_some_and(readurl::is_url_target)
                {
                    readurl::run(self, args).await
                } else {
                    read::run(self, args)
                }
            }
            "grep" => grep::run(self, args),
            "skill_search" => skillsearch::run(self, args),
            "find" => find::run(self, args).await,
            "edit" => edit::run(self, args),
            "write" => write::run(self, args),
            "doc_create" => doc_create::run(self, args).await,
            "bash" => bash::run(self, args).await,
            "background" => {
                self.background
                    .run_capped(args, self.cap_secs(background::MAX_WAIT_SECS))
                    .await
            }
            "websearch" => websearch::run(self, args).await,
            "build" => {
                let url = self
                    .config
                    .session_url
                    .as_deref()
                    .ok_or_else(|| ToolError::msg("build requires a daemon Session"))?;
                build::run(url, args).await
            }
            "spawn" | "steer" | "stop" | "result" | "submit" => {
                let url = self
                    .config
                    .session_url
                    .as_deref()
                    .ok_or_else(|| ToolError::msg("Subagent tools require a daemon Session"))?;
                subagents::run(url, name, args).await
            }
            other if other.contains('.') => self.mcp.call(other, args).await.map(ToolOutput::text),
            other => Err(ToolError::msg(format!("unknown tool {other:?}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supervision_disabled_hides_subagent_tools() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        let spill = dir.path().join("spill");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&spill).unwrap();
        let toolbox = Toolbox::new(ToolConfig {
            session_url: Some("http://127.0.0.1:3000/api/sessions/s".into()),
            supervision_enabled: false,
            ..ToolConfig::new(&root, &spill)
        })
        .unwrap();
        for name in ["spawn", "steer", "stop", "result"] {
            assert!(!toolbox.tool_available(name), "{name}");
            assert_eq!(
                toolbox.denied_reason(name).as_deref(),
                Some("plugin.supervision is disabled"),
                "{name}"
            );
        }
        assert!(toolbox.denied_reason("read").is_none());
        let enabled = Toolbox::new(ToolConfig {
            session_url: Some("http://127.0.0.1:3000/api/sessions/s".into()),
            ..ToolConfig::new(&root, &spill)
        })
        .unwrap();
        assert!(enabled.tool_available("spawn"));
    }

    #[test]
    fn a_disabled_builtin_is_denied_and_hidden_and_the_rest_stay() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        let spill = dir.path().join("spill");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&spill).unwrap();
        let toolbox = Toolbox::new(ToolConfig {
            tool_policy: Some(wick_core::tool_policy::ToolPolicy::from_names(
                [],
                [],
                ["bash", "execute"],
            )),
            ..ToolConfig::new(&root, &spill)
        })
        .unwrap();
        assert!(!toolbox.tool_available("bash"));
        assert_eq!(
            toolbox.denied_reason("bash").as_deref(),
            Some("bash is disabled for this Project")
        );
        assert!(toolbox.tool_available("read") && toolbox.tool_available("execute"));
        assert!(toolbox.denied_reason("execute").is_none());
    }
}
