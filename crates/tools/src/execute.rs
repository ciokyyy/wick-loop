use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::Mutex as AsyncMutex;

use crate::{McpListing, ToolError, ToolResult, Toolbox};

const DEFAULT_TIMEOUT_SECS: u64 = 120;
const MAX_TIMEOUT_SECS: u64 = 600;
const TRACE_TAIL_LINES: usize = 30;
const AUTO_RETURN_CAP: usize = 2048;
const MAX_SPILL_BYTES: usize = 8 * 1024 * 1024;
const LAUNCHER: &str = "import sys, runpy; sys.path.insert(0, sys.argv[1]); import tools; runpy.run_path(sys.argv[2], run_name='__main__', init_globals={'tools': tools})";

#[derive(Deserialize)]
struct ExecuteArgs {
    #[serde(default)]
    code: String,
    #[serde(default)]
    timeout: Option<u64>,
    #[serde(default)]
    background: bool,
    #[serde(default)]
    reset: bool,
}

#[derive(Deserialize)]
struct BridgeRequest {
    #[serde(default)]
    id: i64,
    #[serde(default)]
    exec_id: u64,
    #[serde(default)]
    tool: String,
    #[serde(default)]
    op: String,
    #[serde(default)]
    args: Value,
}

#[derive(Serialize)]
struct BridgeResponse {
    id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    data: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
struct ExecChild {
    name: String,
    #[serde(skip_serializing_if = "String::is_empty", default)]
    target: String,
    ms: u64,
    status: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    files: Vec<ExecFile>,
}

#[derive(Clone, Serialize, Deserialize)]
struct ExecFile {
    path: String,
    status: String,
    added: u32,
    removed: u32,
}

/// MIME type and base64 data of an image a script read.
pub type Image = (&'static str, String);

fn session_exec_dir(spill_dir: &Path) -> PathBuf {
    spill_dir
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| spill_dir.to_path_buf())
        .join("exec")
}

pub(crate) type DescriptionCache = OnceLock<Mutex<HashMap<String, Option<String>>>>;

struct BridgeState {
    session_dir: PathBuf,
    exec_id: u64,
    pending_store: Mutex<HashMap<String, Value>>,
    children: Mutex<Vec<ExecChild>>,
    /// Images the script read: the bridge answers text only, so the execute result carries them.
    images: Mutex<Vec<Image>>,
    /// A background script has no caller left to flush on exit 0, so each `store` lands now.
    flush_store: bool,
    prompts_dir: Option<PathBuf>,
    descriptions: Arc<DescriptionCache>,
}

impl BridgeState {
    fn create(
        spill_dir: &Path,
        prompts_dir: Option<PathBuf>,
        descriptions: Arc<DescriptionCache>,
        code: &str,
        flush_store: bool,
    ) -> std::io::Result<(Self, PathBuf)> {
        let session_dir = spill_dir
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| spill_dir.to_path_buf());
        let exec_dir = session_exec_dir(spill_dir);
        fs::create_dir_all(&exec_dir)?;
        let max_id = fs::read_dir(&exec_dir)
            .ok()
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                e.file_name()
                    .to_str()?
                    .strip_suffix(".py")?
                    .parse::<u64>()
                    .ok()
            })
            .max()
            .unwrap_or(0);
        for offset in 0..1000 {
            let id = max_id + 1 + offset;
            let path = exec_dir.join(format!("{id}.py"));
            match fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(mut file) => {
                    std::io::Write::write_all(&mut file, code.as_bytes())?;
                    let state = Self {
                        session_dir,
                        exec_id: id,
                        pending_store: Mutex::new(HashMap::new()),
                        children: Mutex::new(Vec::new()),
                        images: Mutex::new(Vec::new()),
                        flush_store,
                        prompts_dir,
                        descriptions,
                    };
                    return Ok((state, path));
                }
                Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err),
            }
        }
        Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "failed to allocate exec id",
        ))
    }

    fn store_path(&self) -> PathBuf {
        self.session_dir.join("execute_store.json")
    }

    fn scripts_dir(&self, scope: &str) -> PathBuf {
        self.session_dir.join("scripts").join(scope)
    }

    fn exec_dir(&self) -> PathBuf {
        self.session_dir.join("exec")
    }

    fn exec_path(&self, id: u64) -> PathBuf {
        self.exec_dir().join(format!("{id}.py"))
    }

    fn children_path(&self) -> PathBuf {
        self.exec_dir()
            .join(format!("{}.children.json", self.exec_id))
    }
    fn load_store_map(&self) -> HashMap<String, Value> {
        fs::read_to_string(self.store_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn take_images(&self) -> Vec<Image> {
        std::mem::take(&mut *self.images.lock().unwrap_or_else(|e| e.into_inner()))
    }

    fn handle_op(&self, op: &str, args: &Value) -> Result<String, String> {
        match op {
            "store" => self.op_store(args),
            "load" => self.op_load(args),
            "save" => self.op_save(args),
            "scripts" => self.op_scripts(),
            "script" => self.op_script(args),
            "delete" => self.op_delete(args),
            "exec_path" => self.op_exec_path(args),
            "describe" => self.op_describe(args),
            other => Err(format!("unknown execute operation {other:?}")),
        }
    }

    fn op_store(&self, args: &Value) -> Result<String, String> {
        let key = args
            .get("key")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        if !valid_store_key(key) {
            return Err(format!(
                "invalid store key {key:?}: use [a-z][a-z0-9_.-]{{0,63}}"
            ));
        }
        let val = args.get("value").cloned().unwrap_or(Value::Null);
        let encoded = serde_json::to_string(&val).map_err(|e| e.to_string())?;
        if encoded.len() > 256 * 1024 {
            return Err(format!("value for {key:?} exceeds 256 KiB cap"));
        }
        let mut pending = self.pending_store.lock().unwrap_or_else(|e| e.into_inner());
        pending.insert(key.to_string(), val);
        if self.flush_store {
            drop(pending);
            self.flush();
        }
        Ok(format!("stored {key}"))
    }

    fn op_load(&self, args: &Value) -> Result<String, String> {
        let key = args
            .get("key")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        if !valid_store_key(key) {
            return Err(format!(
                "invalid store key {key:?}: use [a-z][a-z0-9_.-]{{0,63}}"
            ));
        }
        let pending = self.pending_store.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(val) = pending.get(key) {
            return Ok(json!({ "found": true, "value": val }).to_string());
        }
        drop(pending);
        let base = self.load_store_map();
        if let Some(val) = base.get(key) {
            return Ok(json!({ "found": true, "value": val }).to_string());
        }
        Ok(json!({ "found": false }).to_string())
    }

    fn op_save(&self, args: &Value) -> Result<String, String> {
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        if !valid_script_name(name) {
            return Err(format!(
                "invalid script name {name:?}: use [a-z][a-z0-9_]{{0,47}}"
            ));
        }
        let code = args.get("code").and_then(Value::as_str).unwrap_or_default();
        if code.trim().is_empty() {
            return Err("script source is empty".to_string());
        }
        let desc = args
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .lines()
            .next()
            .unwrap_or("")
            .trim();
        let scope = args
            .get("scope")
            .and_then(Value::as_str)
            .unwrap_or("project");
        if scope != "project" && scope != "user" {
            return Err("scope is project or user".to_string());
        }
        let dir = self.scripts_dir(scope);
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let header = if desc.is_empty() {
            format!("saved script {name}")
        } else {
            desc.to_string()
        };
        let body = format!("# description: {header}\n{code}\n");
        fs::write(dir.join(format!("{name}.py")), body).map_err(|e| e.to_string())?;
        Ok(format!("saved {name} ({scope} scope)"))
    }

    fn op_scripts(&self) -> Result<String, String> {
        let mut list = Vec::new();
        for scope in ["project", "user"] {
            let dir = self.scripts_dir(scope);
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let fname = entry.file_name().to_string_lossy().to_string();
                let Some(name) = fname.strip_suffix(".py") else {
                    continue;
                };
                if !valid_script_name(name) {
                    continue;
                }
                let raw = fs::read_to_string(entry.path()).unwrap_or_default();
                let desc = raw
                    .lines()
                    .find_map(|l| l.strip_prefix("# description:").map(str::trim))
                    .unwrap_or("")
                    .to_string();
                list.push(json!({
                    "name": name,
                    "description": desc,
                    "scope": scope,
                }));
            }
        }
        serde_json::to_string(&list).map_err(|e| e.to_string())
    }

    fn op_script(&self, args: &Value) -> Result<String, String> {
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        if !valid_script_name(name) {
            return Err(format!("invalid script name {name:?}"));
        }
        for scope in ["project", "user"] {
            let path = self.scripts_dir(scope).join(format!("{name}.py"));
            if let Ok(source) = fs::read_to_string(path) {
                return Ok(json!({ "source": source }).to_string());
            }
        }
        Err(format!("no saved script {name:?}"))
    }

    fn op_delete(&self, args: &Value) -> Result<String, String> {
        let name = args
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim();
        let scope = args
            .get("scope")
            .and_then(Value::as_str)
            .unwrap_or("project");
        let path = self.scripts_dir(scope).join(format!("{name}.py"));
        fs::remove_file(path).map_err(|_| format!("no saved script {name:?} in {scope} scope"))?;
        Ok(format!("deleted {name}"))
    }
    fn op_exec_path(&self, args: &Value) -> Result<String, String> {
        let id = args
            .get("id")
            .and_then(Value::as_u64)
            .filter(|&id| id >= 1)
            .ok_or_else(|| "invalid exec id".to_string())?;
        let path = self.exec_path(id);
        if !path.is_file() {
            return Err(format!("no saved exec #{id}"));
        }
        Ok(path.to_string_lossy().into_owned())
    }

    fn op_describe(&self, args: &Value) -> Result<String, String> {
        let name = args.get("name").and_then(Value::as_str).unwrap_or_default();
        let descriptions = self.descriptions.get_or_init(|| Mutex::new(HashMap::new()));
        let mut descriptions = descriptions.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(text) = descriptions.get(name) {
            return text
                .clone()
                .ok_or_else(|| format!("no description for {name:?}"));
        }
        let text = prompts::tool_description(self.prompts_dir.as_deref(), name);
        descriptions.insert(name.to_string(), text.clone());
        text.ok_or_else(|| format!("no description for {name:?}"))
    }

    fn flush(&self) {
        let pending = self.pending_store.lock().unwrap_or_else(|e| e.into_inner());
        if pending.is_empty() {
            return;
        }
        let mut map = self.load_store_map();
        for (k, v) in pending.iter() {
            map.insert(k.clone(), v.clone());
        }
        if let Ok(raw) = serde_json::to_string(&map) {
            let _ = fs::create_dir_all(&self.session_dir);
            let _ = fs::write(self.store_path(), raw);
        }
    }
    fn record_child(&self, tool: &str, args: &Value, ms: u64, ok: bool, files: Vec<ExecFile>) {
        let child = ExecChild {
            name: tool.to_string(),
            target: child_target(tool, args),
            ms,
            status: if ok { "completed" } else { "failed" }.to_string(),
            files,
        };
        let mut list = self.children.lock().unwrap_or_else(|e| e.into_inner());
        list.push(child);
    }

    fn write_children(&self) {
        let list = self.children.lock().unwrap_or_else(|e| e.into_inner());
        if list.is_empty() {
            return;
        }
        if let Ok(raw) = serde_json::to_string(&*list) {
            let _ = fs::create_dir_all(self.exec_dir());
            let _ = fs::write(self.children_path(), raw);
        }
    }
}

fn child_target(tool: &str, args: &Value) -> String {
    let Some(obj) = args.as_object() else {
        return String::new();
    };
    let pick_str = |keys: &[&str]| -> Option<String> {
        keys.iter()
            .find_map(|k| obj.get(*k).and_then(Value::as_str))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
    };
    let raw = match tool {
        "edit" => pick_str(&["path", "file_path", "filePath"]).or_else(|| {
            let input = obj.get("input").and_then(Value::as_str)?;
            let headers = crate::edit::headers(input);
            let (first, rest) = headers.split_first()?;
            Some(match rest.len() {
                0 => first.trim().to_string(),
                more => format!("{} (+{more} more)", first.trim()),
            })
        }),
        "read" | "write" => pick_str(&["path", "file_path", "filePath", "pattern", "glob"]),
        "grep" => pick_str(&["pattern", "regex", "query"]),
        "bash" => pick_str(&["command", "cmd", "script"]),
        "find" | "websearch" => pick_str(&["query", "pattern"]),
        _ => pick_str(&[
            "path",
            "file_path",
            "command",
            "query",
            "pattern",
            "url",
            "name",
            "id",
        ]),
    };
    let Some(text) = raw else {
        return String::new();
    };
    let line = text.lines().next().unwrap_or("").trim();
    if line.chars().count() <= 80 {
        line.to_string()
    } else {
        let mut out: String = line.chars().take(79).collect();
        out.push('…');
        out
    }
}
fn valid_store_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_lowercase()
        && key.len() <= 64
        && chars
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '.' | '-'))
}

fn valid_script_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_lowercase()
        && name.len() <= 48
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

type RunParts<'a> = std::pin::Pin<
    Box<dyn std::future::Future<Output = ToolResult<(String, Vec<Image>)>> + Send + 'a>,
>;

pub fn run_parts<'a>(toolbox: Arc<Toolbox>, args: &'a Value) -> RunParts<'a> {
    Box::pin(async move {
        if crate::IN_SCRIPT.try_with(|_| ()).is_ok() {
            return Err(ToolError::msg(
                "nested execute is not supported inside an execute script",
            ));
        }
        let args: ExecuteArgs = serde_json::from_value(args.clone())?;
        if args.background && args.reset {
            return Err(ToolError::msg("reset cannot be combined with background"));
        }
        if args.background && toolbox.is_goldfish() {
            return Err(ToolError::msg(
                "background execute is unavailable to goldfish Sessions",
            ));
        }
        if args.code.trim().is_empty() && !args.reset {
            return Err(ToolError::msg("code is required"));
        }
        let mcp = if toolbox.is_goldfish() {
            McpListing::default()
        } else {
            toolbox.mcp_tools_soon().await
        };
        if args.background {
            return run_background(&toolbox, &args.code, &mcp)
                .await
                .map(|text| (text, Vec::new()));
        }
        let timeout_secs = toolbox.call_secs(args.timeout, DEFAULT_TIMEOUT_SECS, MAX_TIMEOUT_SECS);
        run_repl(&toolbox, &args, timeout_secs, &mcp).await
    })
}

fn create_bridge_dir() -> ToolResult<PathBuf> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("el-exec-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

struct Bridge {
    exec_id: u64,
    dir: PathBuf,
    task: tokio::task::JoinHandle<()>,
    cmd: Command,
}

fn python_bin() -> String {
    std::env::var("WICK_EL_PYTHON")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "python3".to_string())
}

/// Writes the stub, starts the socket server and builds the background python command. The caller
/// spawns it and keeps the bridge alive for as long as the job runs.
fn prepare_bridge(
    toolbox: &Toolbox,
    dir: &Path,
    code: &str,
    mcp: &McpListing,
    exit_path: &Path,
) -> ToolResult<Bridge> {
    let (state, exec_path) = BridgeState::create(
        toolbox.spill_dir(),
        toolbox.prompts_dir().map(Path::to_path_buf),
        toolbox.description_cache(),
        code,
        true,
    )?;
    let exec_id = state.exec_id;
    let sock_path = dir.join("sock");
    let mcp_json = serde_json::to_string(&mcp_stub(mcp)).unwrap_or_else(|_| "{}".to_string());
    let builtins_json =
        serde_json::to_string(&builtins_stub(toolbox)).unwrap_or_else(|_| "{}".to_string());
    let stub = build_tools_py(&sock_path, &mcp_json, &builtins_json, &exec_path);
    fs::write(dir.join("tools.py"), stub)?;

    let listener = UnixListener::bind(&sock_path)?;
    let active = Arc::new(std::sync::Mutex::new(Some(Arc::new(state))));
    let tb_for_bridge = Arc::new(toolbox.without_repl());
    let active_for_bridge = Arc::clone(&active);
    let task = tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let tb = Arc::clone(&tb_for_bridge);
            let active = Arc::clone(&active_for_bridge);
            tokio::spawn(async move {
                serve_conn(tb, active, stream).await;
            });
        }
    });

    let py = python_bin();
    let prelude = toolbox.env_prelude();
    let tmp = crate::background::shell_quote(&crate::background::exit_tmp_path(exit_path));
    let exit = crate::background::shell_quote(exit_path);
    let script = format!(
        "{prelude}\"$@\" 2>&1; __wick_rc=$?; printf '%d\\n' \"$__wick_rc\" > {tmp} && mv -f {tmp} {exit}; exit \"$__wick_rc\""
    );
    let mut cmd = Command::new("sh");
    cmd.arg("-c")
        .arg(script)
        .arg("sh")
        .arg(&py)
        .arg("-I")
        .arg("-u")
        .arg("-c")
        .arg(LAUNCHER)
        .arg(dir)
        .arg(&exec_path)
        .current_dir(toolbox.root())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    toolbox.apply_session_env(&mut cmd);
    #[cfg(unix)]
    cmd.process_group(0);

    Ok(Bridge {
        exec_id,
        dir: dir.to_path_buf(),
        task,
        cmd,
    })
}

struct BridgeKeepalive {
    task: tokio::task::JoinHandle<()>,
    dir: PathBuf,
}

impl Drop for BridgeKeepalive {
    fn drop(&mut self) {
        self.task.abort();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Filled by the command builder once the job id, and so the exit sidecar, exist.
struct KeepaliveSlot {
    _keepalive: Arc<std::sync::Mutex<Option<BridgeKeepalive>>>,
}

async fn run_background(toolbox: &Toolbox, code: &str, mcp: &McpListing) -> ToolResult<String> {
    let dir = create_bridge_dir()?;
    let slot: Arc<std::sync::Mutex<Option<BridgeKeepalive>>> = Arc::default();
    let exec: Arc<std::sync::Mutex<Option<u64>>> = Arc::default();
    let exec_slot = Arc::clone(&exec);
    let started = toolbox
        .background()
        .spawn_with(
            Some(Box::new(KeepaliveSlot {
                _keepalive: Arc::clone(&slot),
            })),
            {
                let dir = dir.clone();
                move |log, exit| {
                    let Bridge {
                        exec_id,
                        dir: bridge_dir,
                        task,
                        cmd,
                        ..
                    } = prepare_bridge(toolbox, &dir, code, mcp, exit)?;
                    *exec_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(exec_id);
                    *slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(BridgeKeepalive {
                        task,
                        dir: bridge_dir,
                    });
                    let mut cmd = cmd;
                    cmd.stdout(Stdio::from(log));
                    Ok(cmd)
                }
            },
        )
        .await;
    let started = match started {
        Ok(started) => started,
        Err(err) => {
            let _ = fs::remove_dir_all(&dir);
            return Err(err);
        }
    };
    let exec_id = exec.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or(0);
    Ok(format!("{started}[saved exec #{exec_id}]\n"))
}

async fn serve_conn(
    toolbox: Arc<Toolbox>,
    active: Arc<std::sync::Mutex<Option<Arc<BridgeState>>>>,
    stream: UnixStream,
) {
    let (reader, mut writer) = stream.into_split();
    let mut lines = BufReader::new(reader).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        let req: BridgeRequest = match serde_json::from_str(&line) {
            Ok(r) => r,
            Err(e) => {
                let _ = write_resp(
                    &mut writer,
                    BridgeResponse {
                        id: 0,
                        result: None,
                        data: None,
                        error: Some(format!("bad bridge request: {e}")),
                    },
                )
                .await;
                continue;
            }
        };
        let candidate = active.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let resp = match candidate {
            None => BridgeResponse {
                id: req.id,
                result: None,
                data: None,
                error: Some("execute bridge idle".to_string()),
            },
            Some(state) if req.exec_id != 0 && req.exec_id != state.exec_id => BridgeResponse {
                id: req.id,
                result: None,
                data: None,
                error: Some(format!("execute bridge closed for exec #{}", state.exec_id)),
            },
            Some(state) => serve_one(&toolbox, &state, req).await,
        };
        if write_resp(&mut writer, resp).await.is_err() {
            break;
        }
    }
}

async fn serve_one(toolbox: &Toolbox, state: &BridgeState, req: BridgeRequest) -> BridgeResponse {
    if !req.op.is_empty() {
        if toolbox.is_goldfish() && matches!(req.op.as_str(), "store" | "save" | "delete") {
            return BridgeResponse {
                id: req.id,
                result: None,
                data: None,
                error: Some(format!("{} is unavailable to goldfish Sessions", req.op)),
            };
        }
        return match state.handle_op(&req.op, &req.args) {
            Ok(res) => BridgeResponse {
                id: req.id,
                result: Some(res),
                data: None,
                error: None,
            },
            Err(err) => BridgeResponse {
                id: req.id,
                result: None,
                data: None,
                error: Some(err),
            },
        };
    }
    if req.tool == "execute" {
        let message = if toolbox.is_goldfish()
            && req
                .args
                .get("background")
                .and_then(Value::as_bool)
                .unwrap_or(false)
        {
            "background execute is unavailable to goldfish Sessions".to_string()
        } else {
            "nested execute is not supported inside an execute script".to_string()
        };
        return BridgeResponse {
            id: req.id,
            result: None,
            data: None,
            error: Some(message),
        };
    }
    let snapshots = child_file_snapshots(toolbox, &req.tool, &req.args);
    let started = std::time::Instant::now();
    let image = (req.tool == "read")
        .then(|| crate::read::image(toolbox, &req.args))
        .flatten();
    let res = match image {
        Some(Ok((mime, data))) => {
            state
                .images
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((mime, data));
            let raw = req
                .args
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let path = crate::read::resolve(toolbox, raw)
                .map(|path| path.display().to_string())
                .unwrap_or_else(|_| raw.to_string());
            Ok((
                Some(format!("[image {mime}]")),
                Some(serde_json::json!({"kind": "image", "path": path, "mime": mime})),
            ))
        }
        Some(Err(err)) => Err(err),
        None => crate::IN_SCRIPT
            .scope((), toolbox.call_output(&req.tool, &req.args))
            .await
            .map(|out| {
                let duplicate_stub = req.tool == "read"
                    && out.text.lines().next().is_some_and(|line| {
                        line.ends_with("use .content/.lines or plain=True to re-read)")
                    });
                let omit = req.tool == "bash"
                    && !req
                        .args
                        .get("background")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
                    || req.tool == "read"
                        && !duplicate_stub
                        && out
                            .data
                            .as_ref()
                            .and_then(|data| data.get("kind"))
                            .and_then(Value::as_str)
                            == Some("file");
                (if omit { None } else { Some(out.text) }, out.data)
            }),
    };
    let ms = started.elapsed().as_millis() as u64;
    let files = if res.is_ok() {
        collect_child_files(snapshots)
    } else {
        Vec::new()
    };
    state.record_child(&req.tool, &req.args, ms, res.is_ok(), files);

    struct ChildFileSnapshot {
        path: String,
        full: PathBuf,
        before: Option<String>,
    }

    fn child_write_paths(tool: &str, args: &Value) -> Vec<String> {
        let short = tool.rsplit(['/', ':']).next().unwrap_or(tool);
        let Some(obj) = args.as_object() else {
            return Vec::new();
        };
        let pick = |keys: &[&str]| -> Option<String> {
            keys.iter()
                .find_map(|key| obj.get(*key).and_then(Value::as_str))
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(ToOwned::to_owned)
        };
        match short {
            "write" => pick(&["path", "file_path", "filePath"])
                .into_iter()
                .collect(),
            "edit" => {
                let mut paths = Vec::new();
                if let Some(raw) = pick(&["input", "patch", "text"]) {
                    paths.extend(
                        crate::edit::headers(&raw)
                            .into_iter()
                            .map(|header| {
                                header
                                    .split('#')
                                    .next()
                                    .unwrap_or(header)
                                    .trim()
                                    .to_string()
                            })
                            .filter(|path| !path.is_empty()),
                    );
                }
                if let Some(edits) = obj.get("edits").and_then(Value::as_array) {
                    paths.extend(
                        edits
                            .iter()
                            .filter_map(|edit| edit.get("path").and_then(Value::as_str))
                            .map(str::trim)
                            .filter(|path| !path.is_empty())
                            .map(ToOwned::to_owned),
                    );
                }
                if paths.is_empty() {
                    paths.extend(pick(&["path", "file_path", "filePath"]));
                }
                paths.dedup();
                paths
            }
            _ => Vec::new(),
        }
    }

    fn child_file_snapshots(toolbox: &Toolbox, tool: &str, args: &Value) -> Vec<ChildFileSnapshot> {
        let root = toolbox.root();
        child_write_paths(tool, args)
            .into_iter()
            .filter_map(|raw| {
                let full = toolbox.jail().resolve_writable(&raw).ok()?;
                let path = full
                    .strip_prefix(root)
                    .unwrap_or(&full)
                    .to_string_lossy()
                    .replace('\\', "/");
                let before = fs::read_to_string(&full).ok();
                Some(ChildFileSnapshot { path, full, before })
            })
            .collect()
    }

    fn collect_child_files(snapshots: Vec<ChildFileSnapshot>) -> Vec<ExecFile> {
        snapshots
            .into_iter()
            .filter_map(|snapshot| {
                let after = fs::read_to_string(&snapshot.full).ok()?;
                let before = snapshot.before.as_deref().unwrap_or_default();
                if snapshot.before.is_some() && before == after {
                    return None;
                }
                let (added, removed) = file_diff_counts(before, &after);
                Some(ExecFile {
                    path: snapshot.path,
                    status: if snapshot.before.is_none() { "A" } else { "M" }.to_string(),
                    added,
                    removed,
                })
            })
            .collect()
    }

    fn file_diff_counts(before: &str, after: &str) -> (u32, u32) {
        let old: Vec<&str> = before.lines().collect();
        let new: Vec<&str> = after.lines().collect();
        if old.is_empty() || new.is_empty() || old.len() * new.len() > 4_000_000 {
            let added = if old.is_empty() { new.len() } else { 0 };
            let removed = if new.is_empty() { old.len() } else { 0 };
            return (added as u32, removed as u32);
        }
        let mut lcs = vec![vec![0usize; new.len() + 1]; old.len() + 1];
        for i in (0..old.len()).rev() {
            for j in (0..new.len()).rev() {
                lcs[i][j] = if old[i] == new[j] {
                    lcs[i + 1][j + 1] + 1
                } else {
                    lcs[i + 1][j].max(lcs[i][j + 1])
                };
            }
        }
        let (mut i, mut j, mut added, mut removed) = (0usize, 0usize, 0u32, 0u32);
        while i < old.len() && j < new.len() {
            if old[i] == new[j] {
                i += 1;
                j += 1;
            } else if lcs[i + 1][j] >= lcs[i][j + 1] {
                removed += 1;
                i += 1;
            } else {
                added += 1;
                j += 1;
            }
        }
        added += (new.len() - j) as u32;
        removed += (old.len() - i) as u32;
        (added, removed)
    }
    match res {
        Ok((result, data)) => BridgeResponse {
            id: req.id,
            result,
            data,
            error: None,
        },
        Err(err) => BridgeResponse {
            id: req.id,
            result: None,
            data: None,
            error: Some(err.to_string()),
        },
    }
}

async fn write_resp(
    writer: &mut tokio::net::unix::OwnedWriteHalf,
    resp: BridgeResponse,
) -> std::io::Result<()> {
    let encoded = serde_json::to_string(&resp).unwrap_or_else(|_| "{}".to_string());
    writer.write_all(encoded.as_bytes()).await?;
    writer.write_all(b"\n").await?;
    writer.flush().await
}

/// The persistent worker's own protocol: one NDJSON request in, one reply line out, on the
/// duplicated control descriptors, so a script writing to fd 1 cannot corrupt the framing.
const REPL_LAUNCHER: &str = r#"import ast, builtins, json, os, sys, types

_DIR = sys.argv[1]
sys.path.insert(0, _DIR)
_CTRL_IN = os.fdopen(os.dup(0), "r", encoding="utf-8", buffering=1)
_CTRL_OUT = os.fdopen(os.dup(1), "w", encoding="utf-8", buffering=1)
os.dup2(os.open(os.devnull, os.O_RDWR), 0)
_STDOUT, _STDERR = sys.stdout, sys.stderr
import tools
_TOOLS_MOD = tools
__WICK_GOLDFISH_HOOK__
_NS = {"__name__": "__main__", "tools": tools}
tools._bind_namespace(_NS)


def _vars():
    parts = []
    for name in sorted(_NS):
        if name.startswith("_") or name == "tools":
            continue
        value = _NS[name]
        if isinstance(value, types.ModuleType) or isinstance(value, (types.BuiltinFunctionType, types.BuiltinMethodType)):
            continue
        kind = type(value).__name__
        if isinstance(value, (str, bytes)) and len(value) >= 1_000_000:
            kind = "%s(%dMB)" % (kind, len(value) // 1_000_000)
        elif isinstance(value, (list, dict, set, tuple, str, bytes)):
            kind = "%s(%d)" % (kind, len(value))
        parts.append("%s:%s" % (name, kind))
        if len(parts) == 8:
            break
    text = ", ".join(parts)
    return text[:159] + "\u2026" if len(text) > 160 else text

while True:
    line = _CTRL_IN.readline()
    if not line:
        break
    req = json.loads(line)
    out_fd = os.open(req["out_path"], os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    err_fd = os.open(req["err_path"], os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    _STDOUT.flush()
    _STDERR.flush()
    saved = (os.dup(1), os.dup(2))
    os.dup2(out_fd, 1)
    os.dup2(err_fd, 2)
    os.close(out_fd)
    os.close(err_fd)
    out = os.fdopen(os.dup(1), "w", encoding="utf-8", buffering=1)
    err = os.fdopen(os.dup(2), "w", encoding="utf-8", buffering=1)
    sys.stdout, sys.stderr = out, err
    if _NS.get("tools") is not _TOOLS_MOD:
        _NS["tools"] = _TOOLS_MOD
        print("[note: restored shadowed tools module]", file=sys.stderr)
    path = req["exec_path"]
    exit_code = 0
    try:
        tools._begin_call(req["exec_id"], path, req["mcp"])
        tree = ast.parse(req["code"], path, "exec")
        tail = tree.body[-1] if tree.body and isinstance(tree.body[-1], ast.Expr) else None
        if tail is not None:
            if len(tree.body) > 1:
                exec(compile(ast.Module(body=tree.body[:-1], type_ignores=[]), path, "exec"), _NS)
            value = eval(compile(ast.Expression(tail.value), path, "eval"), _NS)
        else:
            exec(compile(tree, path, "exec"), _NS)
            value = None
        if value is not None:
            shown = tools._format_auto_return(value)
            if len(shown) > __AUTO_RETURN_CAP__:
                shown = shown[:__AUTO_RETURN_CAP__] + "\u2026 (+%d chars; use print(...) for full output)" % (len(shown) - __AUTO_RETURN_CAP__)
            print(shown)
    except SystemExit as exc:
        code = exc.code
        if code not in (None, 0):
            exit_code = code if isinstance(code, int) else 1
            if not isinstance(code, int):
                print("SystemExit: %r" % (code,), file=sys.stderr)
    except BaseException:
        sys.stderr.write(tools._format_exception(sys.exc_info()[1]))
        exit_code = 1
    finally:
        try:
            out.flush()
            err.flush()
        except Exception:
            pass
        os.dup2(saved[0], 1)
        os.dup2(saved[1], 2)
        os.close(saved[0])
        os.close(saved[1])
        out.close()
        err.close()
        sys.stdout, sys.stderr = _STDOUT, _STDERR
    _CTRL_OUT.write(json.dumps({"exec_id": req["exec_id"], "exit_code": exit_code, "vars": _vars()}) + "\n")
    _CTRL_OUT.flush()
"#;

#[derive(Deserialize)]
struct ReplReply {
    #[serde(default)]
    exec_id: u64,
    #[serde(default)]
    exit_code: i32,
    #[serde(default)]
    vars: String,
}

pub(crate) struct ReplRuntime {
    worker: AsyncMutex<Option<ReplWorker>>,
    had_turn: AtomicBool,
}

impl ReplRuntime {
    pub(crate) fn new() -> Self {
        Self {
            worker: AsyncMutex::new(None),
            had_turn: AtomicBool::new(false),
        }
    }
}

struct ReplWorker {
    pid: u32,
    dir: PathBuf,
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<tokio::process::ChildStdout>,
    listener_task: tokio::task::JoinHandle<()>,
    crash: Arc<std::sync::Mutex<String>>,
    active: Arc<std::sync::Mutex<Option<Arc<BridgeState>>>>,
    turns: u64,
}

impl Drop for ReplWorker {
    fn drop(&mut self) {
        self.listener_task.abort();
        crate::bash::kill_group(self.pid);
        let _ = self.child.start_kill();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl ReplWorker {
    async fn spawn(toolbox: &Toolbox, mcp: &McpListing) -> ToolResult<Self> {
        let dir = repl_dir()?;
        let sock_path = dir.join("sock");
        let mcp_json = serde_json::to_string(&mcp_stub(mcp)).unwrap_or_else(|_| "{}".to_string());
        let builtins_json =
            serde_json::to_string(&builtins_stub(toolbox)).unwrap_or_else(|_| "{}".to_string());
        fs::write(
            dir.join("tools.py"),
            build_tools_py(&sock_path, &mcp_json, &builtins_json, Path::new("")),
        )?;
        let listener = UnixListener::bind(&sock_path)?;
        let active: Arc<std::sync::Mutex<Option<Arc<BridgeState>>>> = Arc::default();
        let tb_for_bridge = Arc::new(toolbox.without_repl());
        let active_for_bridge = Arc::clone(&active);
        let listener_task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let tb = Arc::clone(&tb_for_bridge);
                let active = Arc::clone(&active_for_bridge);
                tokio::spawn(async move {
                    serve_conn(tb, active, stream).await;
                });
            }
        });
        let launcher_base =
            REPL_LAUNCHER.replace("__AUTO_RETURN_CAP__", &AUTO_RETURN_CAP.to_string());
        let is_goldfish = toolbox.is_goldfish();
        let mut sandbox: Option<Arc<crate::sandbox::GoldfishSandbox>> = None;
        let py_label;
        let mut cmd;
        if is_goldfish {
            let py = crate::sandbox::resolve_python()
                .map_err(|e| ToolError::msg(format!("resolve python for goldfish: {e}")))?;
            let spill = toolbox.spill_dir();
            let session = spill
                .parent()
                .filter(|path| !path.as_os_str().is_empty())
                .unwrap_or(spill);
            let roots = toolbox.jail().goldfish_read_roots(Some(session));
            let built = crate::sandbox::GoldfishSandbox::new(&roots, &dir, &py)
                .map_err(|e| ToolError::msg(format!("goldfish sandbox: {e}")))?;
            let launcher =
                launcher_base.replace("__WICK_GOLDFISH_HOOK__", &built.audit_hook(&sock_path));
            sandbox = Some(Arc::new(built));
            let mut command = Command::new(&py);
            command
                .arg("-I")
                .arg("-u")
                .arg("-c")
                .arg(launcher)
                .arg(&dir)
                .current_dir(toolbox.root())
                .env_clear();
            for key in ["PATH", "LANG", "LC_ALL"] {
                if let Some(value) = std::env::var_os(key) {
                    command.env(key, value);
                }
            }
            command.env("HOME", &dir).env("TMPDIR", &dir);
            command.env("WICK_SESSION_DIR", session);
            if let Some(global) = toolbox.global_skills() {
                command.env("WICK_GLOBAL_SKILLS", global);
            }
            py_label = py.display().to_string();
            cmd = command;
        } else {
            let launcher = launcher_base.replace("__WICK_GOLDFISH_HOOK__", "");
            let prelude = toolbox.env_prelude();
            let py = python_bin();
            let mut command = Command::new("sh");
            command
                .arg("-c")
                .arg(format!("{prelude}exec \"$@\""))
                .arg("sh")
                .arg(&py)
                .arg("-I")
                .arg("-u")
                .arg("-c")
                .arg(launcher)
                .arg(&dir)
                .current_dir(toolbox.root());
            toolbox.apply_session_env(&mut command);
            py_label = py;
            cmd = command;
        }
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(unix)]
        {
            cmd.process_group(0);
            let sandbox = sandbox.clone();
            // SAFETY: prctl and Landlock `restrict_self` run in the child between fork and exec.
            unsafe {
                cmd.pre_exec(move || {
                    if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) != 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    if let Some(sandbox) = &sandbox {
                        sandbox.restrict_self()?;
                    }
                    Ok(())
                });
            }
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| ToolError::msg(format!("spawn {py_label}: {e}")))?;
        let pid = child.id().unwrap_or(0);
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| ToolError::msg("failed to open the repl control pipe"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| ToolError::msg("failed to read the repl control pipe"))?;
        let mut stderr = child
            .stderr
            .take()
            .ok_or_else(|| ToolError::msg("failed to read the repl stderr"))?;
        let crash = Arc::new(std::sync::Mutex::new(String::new()));
        let crash_for = Arc::clone(&crash);
        tokio::spawn(async move {
            let mut buf = Vec::new();
            let _ = stderr.read_to_end(&mut buf).await;
            *crash_for.lock().unwrap_or_else(|e| e.into_inner()) =
                String::from_utf8_lossy(&buf).to_string();
        });
        Ok(Self {
            pid,
            dir,
            child,
            stdin,
            stdout: BufReader::new(stdout),
            listener_task,
            crash,
            active,
            turns: 0,
        })
    }
}

fn repl_dir() -> ToolResult<PathBuf> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("el-repl-{}-{nanos}", std::process::id()));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&dir)?;
    Ok(fs::canonicalize(&dir)?)
}

struct ReplOutput {
    exec_id: u64,
    stdout: String,
    stderr: String,
    exit_code: i32,
    vars: String,
    images: Vec<Image>,
    rss: Option<u64>,
    exec_dir: PathBuf,
}

async fn repl_turn(
    worker: &mut ReplWorker,
    toolbox: &Toolbox,
    code: &str,
    mcp: &McpListing,
    exec_slot: &std::sync::Mutex<Option<u64>>,
) -> ToolResult<ReplOutput> {
    let (state, exec_path) = BridgeState::create(
        toolbox.spill_dir(),
        toolbox.prompts_dir().map(Path::to_path_buf),
        toolbox.description_cache(),
        code,
        false,
    )?;
    let state = Arc::new(state);
    *exec_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(state.exec_id);
    *worker.active.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::clone(&state));
    worker.turns += 1;
    let out_path = worker.dir.join(format!("turn_{}.out", state.exec_id));
    let err_path = worker.dir.join(format!("turn_{}.err", state.exec_id));
    let request = json!({
        "exec_id": state.exec_id,
        "exec_path": exec_path.to_string_lossy(),
        "code": code,
        "mcp": mcp_stub(mcp),
        "out_path": out_path.to_string_lossy(),
        "err_path": err_path.to_string_lossy(),
    });
    let mut line = String::new();
    let written = async {
        worker
            .stdin
            .write_all(format!("{request}\n").as_bytes())
            .await?;
        worker.stdin.flush().await
    }
    .await;
    let reply = match written {
        Ok(()) => match worker.stdout.read_line(&mut line).await {
            Ok(0) => Err(ToolError::msg("the repl exited")),
            Ok(_) => serde_json::from_str::<ReplReply>(line.trim())
                .map_err(|e| ToolError::msg(format!("bad repl reply: {e}"))),
            Err(e) => Err(ToolError::Io(e)),
        },
        Err(err) => Err(ToolError::Io(err)),
    };
    *worker.active.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let result = reply.and_then(|reply| {
        if reply.exec_id == state.exec_id {
            Ok(reply)
        } else {
            Err(ToolError::msg(format!(
                "the repl answered exec #{} for exec #{}",
                reply.exec_id, state.exec_id
            )))
        }
    });
    if let Ok(reply) = &result {
        if reply.exit_code == 0 {
            state.flush();
        }
    }
    state.write_children();
    let reply = result?;
    let stdout = fs::read(&out_path).unwrap_or_default();
    let stderr = fs::read(&err_path).unwrap_or_default();
    let _ = fs::remove_file(&out_path);
    let _ = fs::remove_file(&err_path);
    Ok(ReplOutput {
        exec_id: state.exec_id,
        stdout: String::from_utf8_lossy(&stdout).to_string(),
        stderr: String::from_utf8_lossy(&stderr).to_string(),
        exit_code: reply.exit_code,
        vars: reply.vars,
        images: state.take_images(),
        rss: repl_rss(worker.pid),
        exec_dir: state.exec_dir(),
    })
}

fn repl_rss(pid: u32) -> Option<u64> {
    let status = fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    status.lines().find_map(|line| {
        let kb = line.strip_prefix("VmRSS:")?.split_whitespace().next()?;
        kb.parse::<u64>().ok().map(|kb| kb * 1024)
    })
}

async fn take_worker(runtime: &ReplRuntime) -> Option<ReplWorker> {
    runtime.worker.lock().await.take()
}

async fn run_repl(
    toolbox: &Toolbox,
    args: &ExecuteArgs,
    timeout_secs: u64,
    mcp: &McpListing,
) -> ToolResult<(String, Vec<Image>)> {
    let runtime = toolbox.repl().cloned().ok_or_else(|| {
        ToolError::msg("nested execute is not supported inside an execute script")
    })?;
    let exec_dir = session_exec_dir(toolbox.spill_dir());
    let exec_slot = std::sync::Mutex::new(None);
    let acquired = AtomicBool::new(false);
    let restarted = AtomicBool::new(false);
    let attempt = tokio::time::timeout(Duration::from_secs(timeout_secs), async {
        let mut guard = runtime.worker.lock().await;
        acquired.store(true, Ordering::SeqCst);
        if args.reset {
            runtime.had_turn.store(false, Ordering::SeqCst);
            *guard = None;
            if args.code.trim().is_empty() {
                return Ok(None);
            }
        }
        if guard.is_none() {
            *guard = Some(ReplWorker::spawn(toolbox, mcp).await?);
            if runtime.had_turn.load(Ordering::SeqCst) && !args.reset {
                restarted.store(true, Ordering::SeqCst);
            }
        }
        let worker = match guard.as_mut() {
            Some(worker) => worker,
            None => return Err(ToolError::msg("the repl worker vanished")),
        };
        runtime.had_turn.store(true, Ordering::SeqCst);
        repl_turn(worker, toolbox, &args.code, mcp, &exec_slot)
            .await
            .map(Some)
    })
    .await;
    let mut prefix = String::new();
    if restarted.load(Ordering::SeqCst) {
        prefix.push_str("[repl restarted: prior variables cleared]\n");
    }
    if args.reset {
        prefix.push_str("[repl reset]\n");
    }
    match attempt {
        Ok(Ok(None)) => Ok(("[repl reset]".to_string(), Vec::new())),
        Ok(Ok(Some(out))) => {
            let outcome = ExecOutcome::Exit(out.exit_code);
            let rss = out
                .rss
                .filter(|&rss| toolbox.repl_rss_warn_bytes().is_some_and(|cap| rss > cap));
            let vars = (!out.vars.is_empty()).then_some(out.vars.as_str());
            let text = format_output(
                &out.stdout,
                &out.stderr,
                outcome,
                out.exec_id,
                vars,
                rss,
                OutputLimit {
                    exec_dir: &out.exec_dir,
                    cap: toolbox.max_execute_output_bytes(),
                },
            );
            Ok((format!("{prefix}{text}"), out.images))
        }
        Ok(Err(err)) => {
            let exec_id = exec_slot.lock().unwrap_or_else(|e| e.into_inner()).take();
            let crash = take_worker(&runtime).await.map(|worker| {
                worker
                    .crash
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
            });
            let Some(exec_id) = exec_id else {
                return Err(err);
            };
            let text = format_output(
                "",
                crash.as_deref().unwrap_or(""),
                ExecOutcome::Exit(-1),
                exec_id,
                None,
                None,
                OutputLimit {
                    exec_dir: &exec_dir,
                    cap: toolbox.max_execute_output_bytes(),
                },
            );
            Ok((format!("{prefix}{text}"), Vec::new()))
        }
        Err(_) if !acquired.load(Ordering::SeqCst) => Err(ToolError::msg(
            "another execute call is running; retry or use background: true",
        )),
        Err(_) => {
            let exec_id = exec_slot.lock().unwrap_or_else(|e| e.into_inner()).take();
            if let Some(worker) = take_worker(&runtime).await {
                if let Some(state) = worker
                    .active
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .take()
                {
                    state.write_children();
                }
            }
            let text = format_output(
                "",
                "",
                ExecOutcome::TimedOut(timeout_secs),
                exec_id.unwrap_or(0),
                None,
                None,
                OutputLimit {
                    exec_dir: &exec_dir,
                    cap: toolbox.max_execute_output_bytes(),
                },
            );
            Ok((format!("{prefix}{text}"), Vec::new()))
        }
    }
}

enum ExecOutcome {
    Exit(i32),
    TimedOut(u64),
}

struct OutputLimit<'a> {
    exec_dir: &'a Path,
    cap: usize,
}

fn format_output(
    stdout: &str,
    stderr: &str,
    outcome: ExecOutcome,
    exec_id: u64,
    vars: Option<&str>,
    rss: Option<u64>,
    limits: OutputLimit<'_>,
) -> String {
    let OutputLimit { exec_dir, cap } = limits;
    let stderr_part = match outcome {
        ExecOutcome::Exit(code) if code != 0 => tail_lines(stderr, TRACE_TAIL_LINES),
        _ => stderr.to_string(),
    };
    let mut text = stdout.to_string();
    if !stderr_part.trim().is_empty() {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&stderr_part);
    }
    let tag = match outcome {
        ExecOutcome::TimedOut(secs) => format!("[timed out after {secs}s; saved exec #{exec_id}]"),
        ExecOutcome::Exit(code) if code != 0 => {
            format!("[exit status {code}; saved exec #{exec_id}]")
        }
        ExecOutcome::Exit(_) => format!("[saved exec #{exec_id}]"),
    };
    let mut footers = Vec::new();
    if let Some(vars) = vars.filter(|vars| !vars.is_empty()) {
        footers.push(format!("[vars: {vars}]"));
    }
    if let Some(rss) = rss {
        footers.push(format!(
            "[repl rss: {} MiB; pass reset=true to clear]",
            rss / (1024 * 1024)
        ));
    }
    footers.push(tag);
    let footer = footers.join("\n");
    let sep = usize::from(!text.is_empty() && !text.ends_with('\n'));
    if text.len() + sep + footer.len() > cap {
        let path = exec_dir.join(format!("{exec_id}.out"));
        let spill = capped_spill(&text);
        let written = fs::create_dir_all(exec_dir).and_then(|_| fs::write(&path, spill.as_bytes()));
        let notice = match written {
            Ok(()) => format!(
                "\n... [output truncated: {} bytes; full output at {}; use tools.read({:?}, offset=..., limit=...)] ...\n",
                text.len(),
                path.display(),
                path
            ),
            Err(err) => format!(
                "\n... [output truncated: {} bytes; full output could not be written: {err}] ...\n",
                text.len()
            ),
        };
        let body_cap = cap.saturating_sub(footer.len() + 1);
        text = if stderr_part.trim().is_empty() {
            head_tail_preview(&text, &notice, body_cap)
        } else {
            stderr_tail_preview(&text, &stderr_part, &notice, body_cap)
        };
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(&footer);
    text
}

fn capped_spill(body: &str) -> std::borrow::Cow<'_, str> {
    if body.len() <= MAX_SPILL_BYTES {
        return std::borrow::Cow::Borrowed(body);
    }
    let marker = "\n... [spill truncated at 8 MiB] ...\n";
    let end = floor_char_boundary(body, MAX_SPILL_BYTES.saturating_sub(marker.len()));
    let mut capped = String::with_capacity(end + marker.len());
    capped.push_str(&body[..end]);
    capped.push_str(marker);
    std::borrow::Cow::Owned(capped)
}

fn floor_char_boundary(s: &str, mut index: usize) -> usize {
    index = index.min(s.len());
    while index > 0 && !s.is_char_boundary(index) {
        index -= 1;
    }
    index
}

fn assemble_preview(
    body: &str,
    notice: &str,
    cap: usize,
    head_budget: usize,
    tail: &str,
    max_head: usize,
) -> String {
    if cap == 0 {
        return String::new();
    }
    if notice.len() > cap {
        let end = floor_char_boundary(body, cap);
        return body[..end].to_string();
    }
    let content_budget = cap - notice.len();
    if content_budget == 0 {
        return notice.to_string();
    }
    let head_limit = floor_char_boundary(body, head_budget.min(content_budget));
    let mut head_end = match body[..head_limit].rfind('\n') {
        Some(index) => index + 1,
        None => head_limit,
    };
    if head_end > max_head {
        head_end = max_head;
    }
    let mut preview = String::with_capacity(head_end + notice.len() + tail.len());
    preview.push_str(&body[..head_end]);
    preview.push_str(notice);
    preview.push_str(tail);
    if preview.len() > cap {
        let end = floor_char_boundary(&preview, cap);
        preview.truncate(end);
    }
    preview
}

fn head_tail_preview(body: &str, notice: &str, cap: usize) -> String {
    let content_budget = cap.saturating_sub(notice.len());
    let head_budget = content_budget / 2;
    let tail_budget = content_budget - head_budget;
    let mut tail_start = body.len().saturating_sub(tail_budget);
    while tail_start < body.len() && !body.is_char_boundary(tail_start) {
        tail_start += 1;
    }
    if tail_start != 0 && !body[..tail_start].ends_with('\n') {
        if let Some(index) = body[tail_start..].find('\n') {
            tail_start += index + 1;
        }
    }
    assemble_preview(
        body,
        notice,
        cap,
        head_budget,
        &body[tail_start..],
        tail_start,
    )
}

fn stderr_tail_preview(body: &str, stderr: &str, notice: &str, cap: usize) -> String {
    let content_budget = cap.saturating_sub(notice.len());
    let stderr_start = body.len().saturating_sub(stderr.len());
    let tail_budget = if stderr_start == 0 {
        content_budget
    } else {
        content_budget - content_budget / 2
    };
    let tail = stderr_tail(stderr, tail_budget);
    let head_budget = content_budget.saturating_sub(tail.len());
    assemble_preview(body, notice, cap, head_budget, &tail, stderr_start)
}

fn stderr_tail(stderr: &str, budget: usize) -> String {
    if budget == 0 {
        return String::new();
    }
    if stderr.len() <= budget {
        return stderr.to_string();
    }
    let trimmed = stderr.trim_end_matches('\n');
    let line_start = trimmed.rfind('\n').map_or(0, |index| index + 1);
    let last_line = &stderr[line_start..];
    if last_line.len() >= budget {
        let end = floor_char_boundary(last_line, budget);
        return last_line[..end].to_string();
    }
    let mut start = stderr.len() - budget;
    while start < stderr.len() && !stderr.is_char_boundary(start) {
        start += 1;
    }
    if start != 0 && !stderr[..start].ends_with('\n') {
        if let Some(index) = stderr[start..].find('\n') {
            start += index + 1;
        }
    }
    stderr[start..].to_string()
}

pub fn output_indicates_failure(text: &str) -> bool {
    text.lines().any(|line| {
        let line = line.trim_end();
        let code = line
            .strip_prefix("[exit status ")
            .and_then(|rest| rest.split_once("; saved exec #").map(|(code, _)| code));
        if let Some(code) = code {
            return code.trim() != "0";
        }
        line.strip_prefix("[timed out after ")
            .is_some_and(|rest| rest.contains("; saved exec #"))
    })
}

fn tail_lines(s: &str, n: usize) -> String {
    let lines: Vec<&str> = s.lines().collect();
    if lines.len() <= n {
        return s.to_string();
    }
    lines[lines.len() - n..].join("\n")
}

/// The MCP tool list `tools.py` loads: specs for `search`/`help`, summaries for
/// `servers()`, and a bare alias for each name only one server exposes.
fn mcp_stub(listing: &McpListing) -> Value {
    let mut specs = Map::new();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for tool in &listing.tools {
        specs.insert(
            tool.call_name.clone(),
            json!({"sig": tool.signature, "desc": tool.description}),
        );
        *counts.entry(tool.name.as_str()).or_default() += 1;
    }
    let mut aliases = Map::new();
    for tool in &listing.tools {
        if counts.get(tool.name.as_str()) == Some(&1) {
            aliases.insert(tool.name.clone(), json!(tool.call_name));
        }
    }
    let mut servers: Map<String, Value> = listing
        .servers
        .iter()
        .map(|(server, summary)| (server.clone(), json!(summary)))
        .collect();
    let mut pending = Map::new();
    for unlisted in &listing.unlisted {
        let message = match &unlisted.error {
            Some(error) => error.clone(),
            None => format!(
                "server {} is starting; run this call again",
                unlisted.server
            ),
        };
        servers.insert(unlisted.server.clone(), json!(message));
        pending.insert(unlisted.server.clone(), json!(message));
    }
    json!({"specs": specs, "servers": servers, "aliases": aliases, "pending": pending})
}

fn builtins_stub(toolbox: &Toolbox) -> Value {
    let mut specs = Map::new();
    for entry in wick_core::toolset::bridge().filter(|entry| toolbox.tool_available(entry.name)) {
        specs.insert(
            entry.name.to_string(),
            json!({
                "sig": entry.python_signature(),
                "desc": entry.summary,
                "returns": entry.returns,
                "fields": entry.data_fields,
            }),
        );
    }
    Value::Object(specs)
}

fn build_tools_py(
    sock_path: &Path,
    mcp_json: &str,
    builtins_json: &str,
    exec_path: &Path,
) -> String {
    let sock_json = serde_json::to_string(&sock_path.to_string_lossy().to_string())
        .unwrap_or_else(|_| "\"\"".to_string());
    let exec_path_json = serde_json::to_string(&exec_path.to_string_lossy().to_string())
        .unwrap_or_else(|_| "\"\"".to_string());
    TOOLS_PY
        .replace("__SOCKET_PATH__", &sock_json)
        .replace("__EXEC_PATH__", &exec_path_json)
        .replace("__MCP__", mcp_json)
        .replace("__BUILTINS__", builtins_json)
}

const TOOLS_PY: &str = r#"import json as _json
import linecache as _linecache
import re as _re
import socket as _socket
import sys as _sys
import threading as _threading
import traceback as _traceback
from concurrent.futures import ThreadPoolExecutor as _ThreadPoolExecutor

class ToolError(Exception):
    pass

def _frame_label(name):
    m = _re.search(r"[/\\]exec[/\\](\d+)\.py$", name)
    return "exec #" + m.group(1) if m else name

def _format_exception(exc):
    frames = [f for f in _traceback.extract_tb(exc.__traceback__) if f.filename not in ("<string>", __file__) and not f.filename.startswith("<frozen ")]
    lines = []
    if len(frames) > 8:
        lines.append("... %d earlier frames hidden" % (len(frames) - 8))
        frames = frames[-8:]
    for f in frames:
        source = (f.line or "").strip()
        if len(source) > 200:
            source = source[:199] + "…"
        where = "" if f.name == "<module>" else " in " + f.name
        lines.append("%s line %d%s: %s" % (_frame_label(f.filename), f.lineno, where, source))
    if isinstance(exc, SyntaxError):
        if exc.lineno:
            text = (exc.text or "").rstrip("\n")
            shown = text.lstrip()
            head = "%s line %d: " % (_frame_label(exc.filename or ""), exc.lineno)
            lines.append(head + shown)
            if exc.offset:
                lines.append(" " * (len(head) + max(exc.offset - 1 - (len(text) - len(shown)), 0)) + "^")
        message = exc.msg
    else:
        message = str(exc)
    lines.append(type(exc).__name__ + (": " + message if message else ""))
    return "\n".join(lines) + "\n"

def _excepthook(kind, exc, tb):
    _sys.stderr.write(_format_exception(exc))

_sys.excepthook = _excepthook

_SOCKET_PATH = __SOCKET_PATH__
_EXEC_ID = 0
_EXEC_PATH = __EXEC_PATH__
_CALL_LIMIT = 500
_call_count = 0
_next_id = 0
_lock = _threading.Lock()
_tls = _threading.local()
_run_depth = 0
_REPL_NS = None
def _bind_namespace(ns):
    global _REPL_NS
    _REPL_NS = ns

_BUILTINS = __BUILTINS__
_BUILTIN_NAMES = frozenset(_BUILTINS)
_INTERNAL_SPECS = {
    "build": {"sig": "build(spec, end)", "desc": "Link this Session to the spec it builds under .wick/docs/specs/<spec>/issues; end ends the link."},
    "execute": {"sig": "execute(code=None, reset=False, timeout=120, background=False)", "desc": "Run Python in the persistent REPL."},
    "save": {"sig": "save(name, code, description, scope=\"project\")", "desc": "Save a reusable Python script under project or global scope."},
    "run": {"sig": "run(name, **args)", "desc": "Run a saved script or any .py file path, passing kwargs as args and returning scope['result']."},
    "delete": {"sig": "delete(name, scope=\"project\")", "desc": "Delete a saved Python script."},
    "scripts": {"sig": "scripts()", "desc": "List saved Python scripts."},
    "store": {"sig": "store(key, value)", "desc": "Persist a JSON value under key for this Session."},
    "load": {"sig": "load(key, default=None)", "desc": "Load a Session-stored JSON value by key, returning default if absent."},
    "exec_path": {"sig": "exec_path(exec_id)", "desc": "Return the saved .py file path for [saved exec #N]."},
    "to_toon": {"sig": "to_toon(value, indent=0)", "desc": "Render uniform lists of dicts or nested values as compact TOON text."},
    "parallel": {"sig": "parallel(calls, max_workers=4, strict=False)", "desc": "Run (name, kwargs) tuples or callables concurrently (max 16 workers, write guard active)."},
    "map": {"sig": "map(fn, items, max_workers=4, strict=True)", "desc": "Run fn(item) concurrently over items (max 16 workers, write guard active)."},
    "help": {"sig": "help(name)", "desc": "Return full signature and documentation for a workspace tool or REPL helper."},
    "search": {"sig": "search(query=\"\")", "desc": "Search available workspace and MCP tools by name or description."},
    "servers": {"sig": "servers()", "desc": "List enabled external MCP servers and their statuses."},
}
_MCP = __MCP__
_SPECS = {**_BUILTINS, **_MCP.get("specs", {})}

def _begin_call(exec_id, exec_path, mcp):
    global _call_count, _EXEC_ID, _EXEC_PATH, _MCP, _SPECS
    with _lock:
        _call_count = 0
    _EXEC_ID = int(exec_id)
    _EXEC_PATH = exec_path or ""
    _MCP = mcp
    _SPECS = {**_BUILTINS, **_MCP.get("specs", {})}

def _next():
    global _next_id
    with _lock:
        _next_id += 1
        return _next_id

def _count_call():
    global _call_count
    with _lock:
        _call_count += 1
        n = _call_count
    if n > _CALL_LIMIT:
        raise ToolError("this script has made %d tool calls: the cap is %d. Split the work into more execute calls." % (_CALL_LIMIT, _CALL_LIMIT))

def _connect():
    sock = getattr(_tls, "sock", None)
    if sock is None:
        sock = _socket.socket(_socket.AF_UNIX, _socket.SOCK_STREAM)
        sock.connect(_SOCKET_PATH)
        _tls.sock = sock
        _tls.reader = sock.makefile("r")
    return sock, _tls.reader

def _reset_socket():
    reader = getattr(_tls, "reader", None)
    sock = getattr(_tls, "sock", None)
    if reader is not None:
        try:
            reader.close()
        except OSError:
            pass
    if sock is not None:
        try:
            sock.close()
        except OSError:
            pass
    _tls.sock = None
    _tls.reader = None

def _exchange(payload):
    payload["id"] = _next()
    payload["exec_id"] = _EXEC_ID
    data = (_json.dumps(payload) + "\n").encode("utf-8")
    sock, reader = _connect()
    try:
        sock.sendall(data)
    except OSError:
        _reset_socket()
        sock, reader = _connect()
        sock.sendall(data)
    try:
        line = reader.readline()
    except OSError:
        _reset_socket()
        raise ToolError("execute bridge closed")
    if not line:
        _reset_socket()
        raise ToolError("execute bridge closed")
    resp = _json.loads(line)
    if resp.get("error"):
        raise ToolError(_re.sub(r" \(os error \d+\)", "", resp["error"]))
    return resp

def _op(op, args):
    return _exchange({"op": op, "args": args}).get("result", "")

_SPECIAL_START = frozenset("[]{}#-?:,|>!&*%@`'\"\\")
_NUMERIC = _re.compile(r"^[+-]?(?:[0-9]+(?:\.[0-9]*)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?\Z")

def _safe_text(value):
    try:
        text = str(value)
        if isinstance(text, str):
            return text
    except BaseException:
        pass
    try:
        text = repr(value)
        if isinstance(text, str):
            return text
    except BaseException:
        pass
    try:
        name = type(value).__name__
    except BaseException:
        name = "object"
    return "<unprintable %s>" % name

def _string_needs_quotes(text, cell):
    if not text or text != text.strip():
        return True
    for ch in text:
        code = ord(ch)
        if code < 32 or code == 127:
            return True
    if '"' in text or "\\" in text:
        return True
    if text.lower() in ("true", "false", "null"):
        return True
    if _NUMERIC.match(text):
        return True
    if text[0] in _SPECIAL_START:
        return True
    if cell and "," in text:
        return True
    return False

def _toon_scalar(value, cell=False):
    if value is None:
        return "null"
    if value is True:
        return "true"
    if value is False:
        return "false"
    if isinstance(value, (int, float)):
        try:
            return str(value)
        except BaseException:
            pass
    if isinstance(value, str):
        if _string_needs_quotes(value, cell):
            try:
                return _json.dumps(value, ensure_ascii=False)
            except BaseException:
                return _json.dumps(_safe_text(value), ensure_ascii=True)
        return value
    return _toon_scalar(_safe_text(value), cell)

def _toon_key(key):
    text = key if isinstance(key, str) else _safe_text(key)
    if not text or "\n" in text or "\r" in text:
        try:
            return _json.dumps(text, ensure_ascii=False)
        except BaseException:
            return _safe_text(text)
    return text

def _is_toon_scalar(value):
    return value is None or isinstance(value, (bool, int, float, str))

def _short_flat_list(value):
    if not value or len(value) > 8:
        return None
    for item in value:
        if not _is_toon_scalar(item):
            return None
    try:
        rendered = "[" + ", ".join(_toon_scalar(item, True) for item in value) + "]"
    except BaseException:
        return None
    return rendered if len(rendered) <= 100 else None

def _table_rows(value):
    keys = None
    for item in value:
        if not isinstance(item, dict):
            return None
        item_keys = list(dict.keys(item))
        if keys is None:
            keys = item_keys
            if not keys:
                return None
            for key in keys:
                if not isinstance(key, str) or any(mark in key for mark in "\n\r,{}"):
                    return None
        elif item_keys != keys:
            return None
        for key in item_keys:
            try:
                if not _is_toon_scalar(dict.__getitem__(item, key)):
                    return None
            except BaseException:
                return None
    return keys

def _toon_value(value, indent, seen):
    pad = " " * indent
    if _is_toon_scalar(value):
        return pad + _toon_scalar(value)
    if isinstance(value, dict):
        if id(value) in seen:
            return pad + "{...}"
        keys = list(dict.keys(value))
        if not keys:
            return pad + "{}"
        seen.add(id(value))
        try:
            lines = []
            for key in keys:
                item = dict.__getitem__(value, key)
                name = _toon_key(key)
                if _is_toon_scalar(item):
                    lines.append(pad + name + ": " + _toon_scalar(item))
                elif isinstance(item, dict):
                    if id(item) in seen or len(item) == 0:
                        lines.append(pad + name + ": " + _toon_value(item, 0, seen))
                    else:
                        lines.append(pad + name + ":")
                        lines.append(_toon_value(item, indent + 2, seen))
                elif isinstance(item, list):
                    if id(item) in seen or len(item) == 0:
                        lines.append(pad + name + ": " + _toon_value(item, 0, seen))
                    else:
                        inline = _short_flat_list(item)
                        if inline is not None:
                            lines.append(pad + name + ": " + inline)
                        else:
                            lines.append(pad + name + ":")
                            lines.append(_toon_value(item, indent + 2, seen))
                else:
                    lines.append(pad + name + ": " + _toon_scalar(item))
            return "\n".join(lines)
        finally:
            seen.discard(id(value))
    if isinstance(value, list):
        if id(value) in seen:
            return pad + "[...]"
        if not value:
            return pad + "[]"
        seen.add(id(value))
        try:
            keys = _table_rows(value)
            if keys is not None:
                lines = [pad + "[%d]{%s}:" % (len(value), ",".join(keys))]
                row_pad = " " * (indent + 2)
                for row in value:
                    cells = []
                    for key in keys:
                        try:
                            item = dict.__getitem__(row, key)
                        except BaseException:
                            item = None
                        cells.append(_toon_scalar(item, True))
                    lines.append(row_pad + ",".join(cells))
                return "\n".join(lines)
            inline = _short_flat_list(value)
            if inline is not None:
                return pad + inline
            lines = []
            for item in value:
                if isinstance(item, (dict, list)):
                    if id(item) in seen or len(item) == 0:
                        lines.append(pad + "- " + _toon_value(item, 0, seen))
                    else:
                        nested = _toon_value(item, indent + 2, seen).split("\n")
                        first = nested[0][indent + 2:] if len(nested[0]) >= indent + 2 else nested[0].lstrip()
                        lines.append(pad + "- " + first)
                        lines.extend(nested[1:])
                else:
                    lines.append(pad + "- " + _toon_scalar(item))
            return "\n".join(lines)
        finally:
            seen.discard(id(value))
    return pad + _toon_scalar(value)

def to_toon(value, indent=0):
    try:
        indent = max(0, int(indent))
    except BaseException:
        indent = 0
    try:
        return _toon_value(value, indent, set())
    except BaseException:
        try:
            return _toon_scalar(_safe_text(value))
        except BaseException:
            return "<unprintable>"

class ToonList(list):
    def __getitem__(self, item):
        if isinstance(item, slice):
            return ToonList(super().__getitem__(item))
        return super().__getitem__(item)
    def __str__(self):
        return to_toon(list(self))
    def __repr__(self):
        return str(self)

def _looks_like_json_container(text):
    if not isinstance(text, str):
        return False
    stripped = text.lstrip()
    if not stripped.startswith(("{", "[")):
        return False
    try:
        parsed = _json.loads(text)
    except BaseException:
        return False
    return isinstance(parsed, (dict, list))

def _missing_attr(obj, name, available):
    names = ", ".join(available) if available else "(none)"
    raise AttributeError("%s has no attribute %s; available: %s" % (type(obj).__name__, name, names))
class AttrDict(dict):
    def __getattr__(self, name):
        try:
            return self[name]
        except KeyError:
            _missing_attr(self, name, sorted(self))
    def __str__(self):
        text = getattr(self, "_text", None)
        if text is not None and not _looks_like_json_container(text):
            return text
        return to_toon(self)
    def __repr__(self):
        return str(self)

def _wrap(value):
    if isinstance(value, AttrDict):
        return value
    if isinstance(value, dict):
        obj = AttrDict()
        for key, item in value.items():
            dict.__setitem__(obj, key, _wrap(item))
        return obj
    if isinstance(value, list):
        return ToonList(_wrap(item) for item in value)
    return value

def _new_dict(cls, data, text=None):
    obj = cls()
    for key, value in (data or {}).items():
        dict.__setitem__(obj, key, _wrap(value))
    object.__setattr__(obj, "_text", text)
    return obj

def _file_render(values, result):
    if result is not None:
        return result
    if values["kind"] == "image":
        return "[image %s]" % values["mime"]
    if values["plain"]:
        return values["content"]
    if values["kind"] == "file":
        tag = values["tag"]
        lines = values["content"].splitlines()
        if values["end_line"] >= values["offset"]:
            first, last = values["offset"], values["end_line"]
        else:
            first, last = 0, 0
        out = "[%s#%s] (lines %d-%d)\n" % (values["path"], tag, first, last)
        for index, line in enumerate(lines):
            out += "%d\u2192%s\n" % (values["offset"] + index, line)
        return out
    return values["content"]

class FileView(str):
    _FIELDS = ("kind", "path", "tag", "content", "offset", "end_line",
               "total_lines", "truncated", "plain", "entries", "mime")
    def __new__(cls, data, result=None):
        values = dict(data or {})
        if "entries" not in values:
            values["entries"] = []
        values.setdefault("kind", "")
        values.setdefault("path", "")
        values.setdefault("tag", None)
        values.setdefault("content", "")
        values.setdefault("offset", 0)
        values.setdefault("end_line", 0)
        values.setdefault("total_lines", 0)
        values.setdefault("truncated", False)
        values.setdefault("plain", False)
        values.setdefault("mime", None)
        obj = str.__new__(cls, _file_render(values, result))
        for key in cls._FIELDS:
            object.__setattr__(obj, key, values[key])
        object.__setattr__(obj, "_result_text", result)
        return obj
    @property
    def lines(self):
        return self.content.splitlines()
    def __getattr__(self, name):
        _missing_attr(self, name, ("path", "tag", "content", "lines", "offset", "end_line", "total_lines", "truncated", "plain", "entries", "mime", "edit", "kind"))
    def __str__(self):
        values = {key: getattr(self, key) for key in self._FIELDS}
        return _file_render(values, getattr(self, "_result_text", None))
    def __repr__(self):
        label = str(self.path)
        if self.tag is not None:
            label += '#%s' % self.tag
        if self.plain:
            meta = "plain"
            if self.kind == "file":
                meta += ", lines %d-%d/%d" % (self.offset, self.end_line, self.total_lines)
        elif self.kind == "file":
            meta = "lines %d-%d/%d" % (self.offset, self.end_line, self.total_lines)
        elif self.kind == "image":
            meta = str(self.mime)
        elif self.entries:
            meta = "%d entries" % len(self.entries)
        else:
            meta = self.kind or "view"
        if self.truncated:
            meta += ", truncated"
        return "FileView(%s, %s)" % (label, meta)
    def __format__(self, spec):
        return format(str(self), spec)
    def edit(self, ops):
        if self.tag is None:
            raise ToolError("%s is a plain or non-file view and has no tag to edit" % self.path)
        result = edit(path=self.path, ops=ops, tag=self.tag)
        files = result.get("files") or []
        new_tag = files[0].get("tag") if files else None
        if new_tag is None:
            new_tag = (result.get("tags") or {}).get(self.path)
        if new_tag is not None:
            object.__setattr__(self, "tag", new_tag)
        return result

class BashResult(dict):
    def __init__(self, data, result=None, timeout=120):
        super().__init__(data or {})
        object.__setattr__(self, "_text", result)
        object.__setattr__(self, "_timeout", timeout)
    def __getattr__(self, name):
        try:
            return self[name]
        except KeyError:
            _missing_attr(self, name, sorted(set(self) | {"output", "check"}))
    @property
    def output(self):
        return (self.get("stdout") or "") + (self.get("stderr") or "")
    def check(self, allow_truncated=False):
        if not self.get("ok") or (self.get("stdout_truncated") and not allow_truncated):
            raise ToolError(str(self))
        return self
    def __str__(self):
        text = getattr(self, "_text", None)
        if text is not None:
            return text
        out = ""
        if self.get("timed_out"):
            out += "timeout after %ss (process group killed)\n" % getattr(self, "_timeout", 120)
        else:
            signal = self.get("signal")
            label = ("terminated by signal %s" % signal) if signal is not None else str(self.get("code"))
            out += "exit code: %s\n" % label
        out += self.get("stdout") or ""
        if self.get("stdout_truncated"):
            out += "\n[stdout truncated]\n"
        if (self.get("stderr") or "") or self.get("stderr_truncated"):
            out += "\nstderr:\n" + (self.get("stderr") or "")
            if self.get("stderr_truncated"):
                out += "\n[stderr truncated]\n"
        return out
    def __repr__(self):
        return str(self)

def _slice_list(cls, items, source, *attrs):
    obj = cls.__new__(cls)
    list.__init__(obj, items)
    for name in attrs:
        object.__setattr__(obj, name, getattr(source, name))
    object.__setattr__(obj, "_text", None)
    return obj

class GrepResult(list):
    def __init__(self, data, text=None):
        super().__init__(_wrap(match) for match in (data.get("matches") or []))
        self._files = _wrap(data.get("files") or [])
        self._tags = _wrap(data.get("tags") or {})
        self._truncated = bool(data.get("truncated"))
        self._text = text
    @property
    def matches(self):
        return self
    @property
    def files(self):
        return self._files
    @property
    def tags(self):
        return self._tags
    @property
    def truncated(self):
        return self._truncated
    def __getattr__(self, name):
        _missing_attr(self, name, ("matches", "files", "tags", "truncated"))
    def __getitem__(self, item):
        if isinstance(item, slice):
            return _slice_list(type(self), list.__getitem__(self, item), self,
                               "_files", "_tags", "_truncated")
        return list.__getitem__(self, item)
    def __str__(self):
        return self._text if self._text is not None else to_toon(list(self))
    def __repr__(self):
        return str(self)

class FindResult(list):
    def __init__(self, data, text=None):
        super().__init__(_wrap(hit) for hit in (data.get("hits") or []))
        self._mode = data.get("mode")
        self._paths = _wrap(data.get("paths") or [])
        graph = data.get("graph")
        if isinstance(graph, str):
            try:
                graph = _json.loads(graph)
            except ValueError:
                graph = None
        self._graph = _wrap(graph) if graph is not None else None
        self._text = text
    @property
    def mode(self):
        return self._mode
    @property
    def hits(self):
        return self
    @property
    def paths(self):
        return self._paths
    @property
    def graph(self):
        return self._graph
    def __getattr__(self, name):
        _missing_attr(self, name, ("mode", "hits", "paths", "graph"))
    def __getitem__(self, item):
        if isinstance(item, slice):
            return _slice_list(type(self), list.__getitem__(self, item), self,
                               "_mode", "_paths", "_graph")
        return list.__getitem__(self, item)
    def __str__(self):
        return self._text if self._text is not None else to_toon(list(self))
    def __repr__(self):
        return str(self)

class WebSearchResult(list):
    def __init__(self, data, text=None):
        super().__init__(_wrap(item) for item in (data.get("items") or []))
        self._provider = data.get("provider")
        self._text = text
    @property
    def items(self):
        return self
    @property
    def provider(self):
        return self._provider
    def __getattr__(self, name):
        _missing_attr(self, name, ("items", "provider"))
    def __getitem__(self, item):
        if isinstance(item, slice):
            return _slice_list(type(self), list.__getitem__(self, item), self,
                               "_provider")
        return list.__getitem__(self, item)
    def __str__(self):
        return self._text if self._text is not None else to_toon(list(self))
    def __repr__(self):
        return str(self)

class SkillSearchResult(list):
    def __init__(self, data, text=None):
        super().__init__(_wrap(match) for match in (data.get("matches") or []))
        self._text = text
    @property
    def matches(self):
        return self
    def __getattr__(self, name):
        _missing_attr(self, name, ("matches",))
    def __getitem__(self, item):
        if isinstance(item, slice):
            return _slice_list(type(self), list.__getitem__(self, item), self)
        return list.__getitem__(self, item)
    def __str__(self):
        return self._text if self._text is not None else to_toon(list(self))
    def __repr__(self):
        return str(self)

class EditResult(AttrDict):
    pass

class WriteResult(AttrDict):
    pass

class DocCreateResult(AttrDict):
    pass

class BackgroundResult(AttrDict):
    pass

def _format_auto_return(value):
    if isinstance(value, (FileView, BashResult, GrepResult, FindResult,
                          WebSearchResult, SkillSearchResult, AttrDict, ToonList)):
        return str(value)
    if isinstance(value, dict):
        return to_toon(value)
    if isinstance(value, list) and value and any(isinstance(item, (dict, list)) for item in value):
        return to_toon(value)
    return repr(value)

def _hydrate(tool, result, data, args=None):
    if data is None:
        if isinstance(result, str) and result.lstrip().startswith(("{", "[")):
            try:
                parsed = _json.loads(result)
            except BaseException:
                parsed = None
            if isinstance(parsed, dict):
                return _new_dict(AttrDict, parsed, None)
            if isinstance(parsed, list):
                return ToonList(_wrap(item) for item in parsed)
        return result if result is not None else ""
    if tool == "read":
        return FileView(data, result)
    if tool == "bash":
        timeout = 120
        if args and args.get("timeout") is not None:
            try:
                timeout = max(1, min(int(args.get("timeout")), 600))
            except (TypeError, ValueError):
                timeout = 120
        return BashResult(data, result, timeout)
    if tool == "background":
        return _new_dict(BackgroundResult, data, result)
    if tool == "grep":
        return GrepResult(data, result)
    if tool == "find":
        return FindResult(data, result)
    if tool == "websearch":
        return WebSearchResult(data, result)
    if tool == "skill_search":
        return SkillSearchResult(data, result)
    if tool == "edit":
        return _new_dict(EditResult, data, result)
    if tool == "write":
        return _new_dict(WriteResult, data, result)
    if tool == "doc_create":
        return _new_dict(DocCreateResult, data, result)
    if tool in ("spawn", "steer", "stop", "result"):
        return _new_dict(AttrDict, data, None)
    return result if result is not None else ""

def _call(tool, args):
    _count_call()
    args = {k: v for k, v in (args or {}).items() if v is not None}
    if tool in ("edit", "write", "doc_create") and getattr(_tls, "in_parallel", False):
        raise ToolError("%s is refused inside tools.parallel: two writes can race on one file" % tool)
    resp = _exchange({"tool": tool, "args": args})
    return _hydrate(tool, resp.get("result"), resp.get("data"), args)

def call(tool, **kwargs):
    return _call(tool, kwargs)

def read(path=None, **kwargs):
    if path is not None: kwargs["path"] = path
    return _call("read", kwargs)

def grep(pattern=None, **kwargs):
    if pattern is not None: kwargs["pattern"] = pattern
    return _call("grep", kwargs)

def _edit_int(value, name):
    if isinstance(value, bool) or not isinstance(value, int) or value < 1:
        raise ValueError("%s must be a positive integer" % name)
    return value

def _edit_pair(start, end):
    start = _edit_int(start, "start")
    end = _edit_int(end, "end")
    if start > end:
        raise ValueError("start must not exceed end")
    return start, end

def _edit_body(command, text):
    if not isinstance(text, str):
        raise ValueError("edit text must be a string")
    body = "\n".join("+" + line for line in text.splitlines())
    return command + ("\n" + body if body else "")

def _require_edit_keys(op, expected, kind):
    if set(op) != expected:
        raise ValueError(kind + " needs exactly " + ", ".join(sorted(expected)))

def _render_edit_op(op):
    if isinstance(op, tuple):
        if len(op) == 2:
            line, text = op
            line = _edit_int(line, "line")
            if text is None:
                return "CUT %d" % line
            return _edit_body("PUT %d.=%d:" % (line, line), text)
        if len(op) == 3:
            start, end = _edit_pair(op[0], op[1])
            text = op[2]
            if text is None:
                return "CUT %d.=%d" % (start, end)
            return _edit_body("PUT %d.=%d:" % (start, end), text)
        raise ValueError("edit tuple must have 2 or 3 items")
    if not isinstance(op, dict):
        raise ValueError("edit op must be a dict or tuple")
    kind = op.get("op")
    if kind == "put":
        _require_edit_keys(op, {"op", "start", "end", "text"}, "put")
        start, end = _edit_pair(op["start"], op["end"])
        return _edit_body("PUT %d.=%d:" % (start, end), op["text"])
    if kind == "cut":
        _require_edit_keys(op, {"op", "start", "end"}, "cut")
        start, end = _edit_pair(op["start"], op["end"])
        return "CUT %d.=%d" % (start, end)
    if kind == "insert_before":
        _require_edit_keys(op, {"op", "line", "text"}, "insert_before")
        line = _edit_int(op["line"], "line")
        return _edit_body("PUT <%d:" % line, op["text"])
    if kind == "insert_after":
        _require_edit_keys(op, {"op", "line", "text"}, "insert_after")
        line = _edit_int(op["line"], "line")
        return _edit_body("PUT >%d:" % line, op["text"])
    if kind == "append":
        _require_edit_keys(op, {"op", "text"}, "append")
        return _edit_body("PUT >$:", op["text"])
    raise ValueError("unknown edit op %r" % (kind,))

def _render_edit_dsl(path, tag, ops):
    if not isinstance(path, str) or not path.strip():
        raise ValueError("edit path must be a non-empty string")
    if not isinstance(tag, str) or not tag:
        raise ValueError("edit tag must be a non-empty string")
    if not isinstance(ops, (list, tuple)):
        raise ValueError("edit ops must be a list")
    lines = [_render_edit_op(op) for op in ops]
    section = "[%s#%s]\n" % (path, tag)
    if lines:
        section += "\n".join(lines) + "\n"
    return section

def edit(input=None, *, path=None, ops=None, tag=None, edits=None):
    if input is not None:
        if any(value is not None for value in (path, ops, tag, edits)):
            raise ValueError("edit input cannot combine with path, ops, tag or edits")
        return _call("edit", {"input": input})
    if edits is not None:
        if any(value is not None for value in (path, ops, tag)):
            raise ValueError("edit edits cannot combine with path, ops or tag")
        if not isinstance(edits, list) or not edits:
            raise ValueError("edit edits must be a non-empty list")
        dsl = ""
        for item in edits:
            if not isinstance(item, dict):
                raise ValueError("each edit must be an object")
            if item.get("path") is None or item.get("tag") is None or item.get("ops") is None:
                raise ValueError("each edit needs path, tag and ops")
            dsl += _render_edit_dsl(item["path"], item["tag"], item["ops"])
        return _call("edit", {"input": dsl})
    if path is None or ops is None or tag is None:
        raise ValueError("edit needs input, edits, or path/ops/tag")
    return _call("edit", {"input": _render_edit_dsl(path, tag, ops)})

def write(path=None, content=None, **kwargs):
    if path is not None: kwargs["path"] = path
    if content is not None: kwargs["content"] = content
    return _call("write", kwargs)

def doc_create(template, slug, title=None, spec=None, local=False):
    return _call("doc_create", {"template": template, "slug": slug, "title": title, "spec": spec, "local": local})

def bash(command=None, **kwargs):
    if command is not None: kwargs["command"] = command
    return _call("bash", kwargs)

def sh(cmd, timeout=None, raw=False, allow_truncated=False):
    args = {"command": cmd}
    if timeout is not None: args["timeout"] = timeout
    if raw: args["raw"] = True
    return _call("bash", args).check(allow_truncated=allow_truncated).stdout

def background(action=None, **kwargs):
    if action is not None: kwargs["action"] = action
    return _call("background", kwargs)

def find(query=None, **kwargs):
    if query is not None: kwargs["query"] = query
    return _call("find", kwargs)

def websearch(query=None, **kwargs):
    if query is not None: kwargs["query"] = query
    return _call("websearch", kwargs)

def skill_search(query=None, **kwargs):
    if query is not None: kwargs["query"] = query
    return _call("skill_search", kwargs)

def spawn(role=None, text=None, **kwargs):
    if role is not None: kwargs["role"] = role
    if text is not None: kwargs["text"] = text
    return _call("spawn", kwargs)

def steer(id=None, text=None, **kwargs):
    if id is not None: kwargs["id"] = id
    if text is not None: kwargs["text"] = text
    return _call("steer", kwargs)

def stop(id=None, **kwargs):
    if id is not None: kwargs["id"] = id
    return _call("stop", kwargs)

def result(id=None, **kwargs):
    if id is not None: kwargs["id"] = id
    return _call("result", kwargs)

def _in_parallel(fn):
    previous = getattr(_tls, "in_parallel", False)
    _tls.in_parallel = True
    try:
        return fn()
    finally:
        _tls.in_parallel = previous

def parallel(calls, max_workers=4, strict=False):
    calls = list(calls)
    if not calls:
        return []
    workers = max(1, min(int(max_workers or 4), 16, len(calls)))
    def invoke(call):
        if isinstance(call, tuple):
            name = call[0]
            kwargs = call[1] if len(call) > 1 else {}
            return _call(name, kwargs)
        if callable(call):
            return call()
        raise TypeError("parallel call must be a (name, kwargs) tuple or a zero-arg callable")
    def one(call):
        try:
            return _in_parallel(lambda: invoke(call))
        except ToolError as error:
            if strict:
                raise
            return error
    with _ThreadPoolExecutor(max_workers=workers) as pool:
        return list(pool.map(one, calls))

def map(fn, items, max_workers=4, strict=True):
    items = list(items)
    if not items:
        return []
    workers = max(1, min(int(max_workers or 4), 16, len(items)))
    def one(item):
        try:
            return _in_parallel(lambda: fn(item))
        except ToolError as error:
            if strict:
                raise
            return error
    with _ThreadPoolExecutor(max_workers=workers) as pool:
        return list(pool.map(one, items))

def store(key, value):
    return _op("store", {"key": key, "value": value})

def load(key, default=None):
    data = _json.loads(_op("load", {"key": key}))
    if not data.get("found"):
        return default
    return data.get("value", default)

def save(name, code, description, scope="project"):
    return _op("save", {"name": name, "code": code, "description": description, "scope": scope})

def delete(name, scope="project"):
    return _op("delete", {"name": name, "scope": scope})

def scripts():
    return _json.loads(_op("scripts", {}))

def servers():
    return _MCP["servers"]

def run(name, **args):
    global _run_depth
    if _run_depth >= 4:
        raise ToolError("saved scripts nest at most 4 deep")
    if name.endswith(".py"):
        with open(name) as f:
            source = f.read()
        label = name
        _linecache.checkcache(name)
        scope = _REPL_NS if _REPL_NS is not None else {}
    else:
        source = _json.loads(_op("script", {"name": name})).get("source", "")
        label = "<script %s>" % name
        scope = {}
    saved = None
    if scope is _REPL_NS:
        saved = {key: scope[key] for key in ("tools", "args", "result") if key in scope}
    scope["tools"] = _sys.modules[__name__]
    scope["args"] = args
    scope["result"] = None
    _run_depth += 1
    try:
        exec(compile(source, label, "exec"), scope)
        value = scope.get("result")
    finally:
        _run_depth -= 1
        if saved is not None:
            for key in ("tools", "args", "result"):
                scope.pop(key, None)
            scope.update(saved)
    return value

def _parse_exec_id(exec_id):
    try:
        eid = int(str(exec_id).strip().lstrip('#'))
    except (TypeError, ValueError):
        raise ToolError("invalid exec id %r" % (exec_id,))
    if eid < 1:
        raise ToolError("invalid exec id %r" % (exec_id,))
    return eid

def exec_path(exec_id):
    return _op("exec_path", {"id": _parse_exec_id(exec_id)})

def search(query=""):
    q = (query or "").lower()
    out = []
    for name in sorted(_SPECS):
        spec = _SPECS[name]
        if q in name.lower() or q in spec["desc"].lower():
            out.append("%s: %s" % (spec["sig"], spec["desc"]))
    if not out:
        return "no tools match %r; available: %s" % (query, ", ".join(sorted(_SPECS)))
    return "\n".join(out)

def help(name):
    name = _MCP["aliases"].get(name, name)
    spec = _SPECS.get(name) or _INTERNAL_SPECS.get(name)
    if spec is None:
        return "unknown tool %r; available: %s" % (name, ", ".join(sorted(_SPECS)))
    text = spec["desc"]
    if name in _BUILTIN_NAMES or name == "execute":
        try:
            text = _op("describe", {"name": name})
        except ToolError:
            pass
        if name == "execute":
            text = text + "\n\nHelpers: tools.save/run/delete/scripts/store/load/exec_path/to_toon/parallel/map/help/search/servers (call tools.help('<helper>') for details)."
    return "%s:\n%s" % (spec["sig"], text)

def __getattr__(name):
    target = _MCP["aliases"].get(name)
    if target is None and name in _SPECS:
        target = name
    if target is None:
        pending = _MCP.get("pending") or {}
        if pending:
            raise AttributeError("tools not listed yet: %s" % "; ".join(pending[key] for key in sorted(pending)))
        raise AttributeError("module %r has no attribute %r" % (__name__, name))
    return lambda **kwargs: _call(target, kwargs)
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{McpTool, ToolConfig, Unlisted};

    async fn run(toolbox: Arc<Toolbox>, args: &Value) -> ToolResult<String> {
        run_parts(toolbox, args).await.map(|(text, _)| text)
    }

    #[tokio::test]
    async fn execute_runs_python_and_calls_tools_over_bridge() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("notes.txt"), "alpha\nbeta\ngamma\n").unwrap();
        let tb = Arc::new(
            Toolbox::new(ToolConfig::new(dir.path(), spill.path().join("spill"))).unwrap(),
        );

        let out = run(
            Arc::clone(&tb),
            &json!({
                "code": "import tools\nres = tools.read(path='notes.txt')\ntools.store('k1', {'lines': len(res.splitlines())})\nprint(res)"
            }),
        )
        .await
        .unwrap();
        assert!(out.contains("alpha"), "got: {out}");

        let loaded = run(
            Arc::clone(&tb),
            &json!({
                "code": "import tools\nprint(tools.load('k1'))"
            }),
        )
        .await
        .unwrap();
        assert!(loaded.contains("lines"), "got: {loaded}");
    }

    #[tokio::test]
    async fn every_known_tool_is_a_tools_attribute() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = Arc::new(
            Toolbox::new(ToolConfig::new(dir.path(), spill.path().join("spill"))).unwrap(),
        );
        let out = run(
            tb,
            &json!({"code": "import tools\nprint(callable(tools.read), callable(tools.skill_search))"}),
        )
        .await
        .unwrap();
        assert!(out.contains("True True"), "got: {out}");
    }

    #[tokio::test]
    async fn the_stub_marks_a_pending_server_and_still_calls_listed_tools() {
        let dir = tempfile::tempdir().unwrap();
        let listing = McpListing {
            tools: vec![McpTool {
                server: "fast".to_string(),
                summary: "Fast.".to_string(),
                name: "echo".to_string(),
                call_name: "fast.echo".to_string(),
                signature: "fast.echo(text)".to_string(),
                description: "Echo.".to_string(),
            }],
            servers: BTreeMap::from([
                ("fast".to_string(), "Fast.".to_string()),
                ("slow".to_string(), "Slow.".to_string()),
            ]),
            unlisted: vec![Unlisted {
                server: "slow".to_string(),
                summary: "Slow.".to_string(),
                error: None,
            }],
        };
        let mcp_json = serde_json::to_string(&mcp_stub(&listing)).unwrap();
        fs::write(
            dir.path().join("tools.py"),
            build_tools_py(&dir.path().join("sock"), &mcp_json, "{}", Path::new("")),
        )
        .unwrap();
        let script = r#"import json, tools
out = {"servers": tools.servers()}
try:
    tools.slow_only
except AttributeError as e:
    out["pending"] = str(e)
try:
    tools.call("slow.other", x=1)
except AttributeError as e:
    out["call"] = "pending"
except OSError:
    out["call"] = "bridge"
print(json.dumps(out))
"#;
        let output = std::process::Command::new(python_bin())
            .current_dir(dir.path())
            .args(["-c", script])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let verdict: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(verdict["servers"]["fast"], "Fast.");
        assert_eq!(
            verdict["servers"]["slow"], "server slow is starting; run this call again",
            "servers() marks a pending server"
        );
        assert_eq!(
            verdict["call"], "bridge",
            "tools.call is not blocked by the pending guard"
        );
        assert!(
            verdict["pending"].as_str().is_some_and(|text| {
                text.contains("tools not listed yet: server slow is starting; run this call again")
            }),
            "{verdict}"
        );
    }

    #[tokio::test]
    async fn execute_parallel_runs_read_calls_and_refuses_write() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), "hello\n").unwrap();
        let tb = Arc::new(
            Toolbox::new(ToolConfig::new(dir.path(), spill.path().join("spill"))).unwrap(),
        );

        let out = run(
            Arc::clone(&tb),
            &json!({
                "code": "import tools\nres = tools.parallel([('read', {'path': 'a.txt'}), ('write', {'path': 'b.txt', 'content': 'x'})])\nprint(res[0])\nprint(type(res[1]).__name__)"
            }),
        )
        .await
        .unwrap();
        assert!(out.contains("hello"), "got: {out}");
        assert!(out.contains("ToolError"), "got: {out}");
    }

    #[tokio::test]
    async fn execute_loads_the_runtime_env_file() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let env = dir.path().join("env");
        fs::write(&env, "export WICK_TEST_TOKEN=abc\n").unwrap();
        let tb = Arc::new(
            Toolbox::new(ToolConfig {
                env_file: Some(env),
                ..ToolConfig::new(dir.path(), spill.path().join("spill"))
            })
            .unwrap(),
        );

        let out = run(
            Arc::clone(&tb),
            &json!({"code": "import os\nprint(os.environ.get('WICK_TEST_TOKEN'))"}),
        )
        .await
        .unwrap();
        assert!(out.contains("abc"), "got: {out}");
    }

    #[tokio::test]
    async fn execute_background_keeps_the_bridge_and_the_store_alive() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("notes.txt"), "alpha\nbeta\n").unwrap();
        let tb = Arc::new(
            Toolbox::new(ToolConfig::new(dir.path(), spill.path().join("spill"))).unwrap(),
        );

        let started = run(
            Arc::clone(&tb),
            &json!({
                "code": "import time, tools\nprint(tools.read(path='notes.txt').strip())\ntools.store('bg_key', 7)\ntime.sleep(0.3)\nprint('done')",
                "background": true
            }),
        )
        .await
        .unwrap();
        assert!(started.contains("started background"), "{started}");
        assert!(started.contains("[saved exec #1]"), "{started}");
        let id = started
            .split_whitespace()
            .nth(3)
            .expect("handle")
            .to_string();

        let waited = tb
            .call("background", &json!({"action": "wait", "id": id}))
            .await
            .unwrap();
        assert!(waited.contains("exited (0)"), "{waited}");
        let log = tb
            .call("background", &json!({"action": "read", "id": id}))
            .await
            .unwrap();
        assert!(log.contains("alpha"), "{log}");
        assert!(log.contains("done"), "{log}");

        let loaded = run(
            Arc::clone(&tb),
            &json!({"code": "import tools\nprint(tools.load('bg_key'))"}),
        )
        .await
        .unwrap();
        assert!(loaded.contains("7"), "{loaded}");
    }

    #[tokio::test]
    async fn a_saved_exec_is_a_file_that_run_executes_after_an_edit() {
        let dir = tempfile::tempdir().unwrap();
        let session = tempfile::tempdir().unwrap();
        let tb = Arc::new(
            Toolbox::new(ToolConfig::new(dir.path(), session.path().join("spill"))).unwrap(),
        );

        let first = run(Arc::clone(&tb), &json!({"code": "print(10 // 0)"}))
            .await
            .unwrap();
        assert!(
            first.contains("[exit status 1; saved exec #1]"),
            "got: {first}"
        );

        let second = run(
            Arc::clone(&tb),
            &json!({
                "code": "import tools\np = tools.exec_path(1)\nopen(p, 'w').write('print(10 // 5)')\ntools.run(p)"
            }),
        )
        .await
        .unwrap();
        assert!(second.contains("2\n"), "got: {second}");
        assert!(second.contains("[saved exec #2]"), "got: {second}");

        fs::write(dir.path().join("other.py"), "result = args['x'] * 2").unwrap();
        let third = run(
            Arc::clone(&tb),
            &json!({"code": "import tools\nprint(tools.run('other.py', x=21))"}),
        )
        .await
        .unwrap();
        assert!(third.contains("42"), "got: {third}");
    }

    #[tokio::test]
    async fn a_script_error_shows_the_script_frame_and_no_harness_noise() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = Arc::new(
            Toolbox::new(ToolConfig::new(dir.path(), spill.path().join("spill"))).unwrap(),
        );
        let out = run(
            tb,
            &json!({"code": "import tools\ntools.read('nope.txt')\n"}),
        )
        .await
        .unwrap();
        assert!(out.contains("tools.read('nope.txt')"), "got: {out}");
        assert!(out.contains("ToolError: "), "got: {out}");
        for noise in ["_exchange", "tools.py", "<string>", "os error"] {
            assert!(!out.contains(noise), "{noise} in: {out}");
        }
    }

    #[tokio::test]
    async fn a_failed_edit_inside_a_script_reports_only_the_edit_error() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = Arc::new(
            Toolbox::new(ToolConfig::new(dir.path(), spill.path().join("spill"))).unwrap(),
        );
        let out = run(
            tb,
            &json!({"code": "import tools\ntools.edit(input='bogus')"}),
        )
        .await
        .unwrap();
        assert!(out.contains("missing header"), "got: {out}");
        assert!(!out.contains("Retry with"), "got: {out}");
    }

    async fn failing_script(code: &str) -> String {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = Arc::new(
            Toolbox::new(ToolConfig::new(dir.path(), spill.path().join("spill"))).unwrap(),
        );
        run(tb, &json!({ "code": code })).await.unwrap()
    }

    #[tokio::test]
    async fn an_error_prints_exec_frames_and_one_final_line() {
        let out = failing_script("import tools\ntools.read('nope.txt')\n").await;
        assert!(
            out.contains("exec #1 line 2: tools.read('nope.txt')\nToolError: "),
            "got: {out}"
        );
        let out = failing_script("def helper():\n    raise ValueError('bad')\nhelper()\n").await;
        assert!(
            out.contains(
                "exec #1 line 3: helper()\nexec #1 line 2 in helper: raise ValueError('bad')\nValueError: bad\n"
            ),
            "got: {out}"
        );
        for noise in ["Traceback", "File \"", "~~~", "^^^"] {
            assert!(!out.contains(noise), "{noise} in: {out}");
        }
    }

    #[tokio::test]
    async fn an_error_message_keeps_its_lines_and_may_be_empty() {
        let out = failing_script("raise RuntimeError('a\\nb')").await;
        assert!(out.contains("RuntimeError: a\nb\n"), "got: {out}");
        let out = failing_script("raise RuntimeError()").await;
        assert!(out.contains("RuntimeError\n"), "got: {out}");
        assert!(!out.contains("RuntimeError:"), "got: {out}");
    }

    #[tokio::test]
    async fn an_error_shows_the_final_exception_without_its_chain() {
        let out = failing_script(
            "try:\n    raise KeyError('inner')\nexcept KeyError as e:\n    raise ValueError('outer') from e\n",
        )
        .await;
        assert!(out.contains("ValueError: outer"), "got: {out}");
        for chain in ["KeyError", "direct cause"] {
            assert!(!out.contains(chain), "{chain} in: {out}");
        }
    }

    #[tokio::test]
    async fn a_syntax_error_names_the_line_and_keeps_its_caret() {
        let out = failing_script("x = 1\ny = (\n").await;
        assert!(out.contains("exec #1 line 2: y = (\n"), "got: {out}");
        assert!(out.contains("^\nSyntaxError: "), "got: {out}");
        assert!(!out.contains("File \""), "got: {out}");
    }

    #[tokio::test]
    async fn deep_and_long_frames_are_cut() {
        let out = failing_script(
            "def f(n):\n    if n:\n        f(n - 1)\n    else:\n        raise ValueError('deep')\nf(11)\n",
        )
        .await;
        assert!(out.contains("... 5 earlier frames hidden\n"), "got: {out}");
        assert_eq!(out.matches("exec #1 line").count(), 8, "got: {out}");
        let long = format!("raise ValueError('{}')", "x".repeat(300));
        let out = failing_script(&long).await;
        let frame = out
            .lines()
            .find(|l| l.starts_with("exec #1 line 1: "))
            .unwrap();
        assert!(
            frame.chars().count() < 240 && frame.ends_with('\u{2026}'),
            "got: {frame}"
        );
    }

    #[tokio::test]
    async fn a_stdlib_frame_keeps_its_path() {
        let out = failing_script("import json\njson.loads('{')\n").await;
        assert!(
            out.contains("exec #1 line 2: json.loads('{')"),
            "got: {out}"
        );
        assert!(out.contains("JSONDecodeError: "), "got: {out}");
        assert!(out.contains("json/decoder.py line "), "got: {out}");
    }

    #[tokio::test]
    async fn a_background_script_prints_the_same_error_format() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = Arc::new(
            Toolbox::new(ToolConfig::new(dir.path(), spill.path().join("spill"))).unwrap(),
        );
        let started = run(
            Arc::clone(&tb),
            &json!({"code": "import tools\ntools.read('nope.txt')\n", "background": true}),
        )
        .await
        .unwrap();
        let id = started.split_whitespace().nth(3).unwrap().to_string();
        tb.call(
            "background",
            &json!({"action": "wait", "id": id, "timeout": 10}),
        )
        .await
        .unwrap();
        let log = tb
            .call("background", &json!({"action": "read", "id": id}))
            .await
            .unwrap();
        assert!(
            log.contains("exec #1 line 2: tools.read('nope.txt')\nToolError: "),
            "{log}"
        );
        for noise in ["Traceback", "File \"", "runpy", "<string>"] {
            assert!(!log.contains(noise), "{noise} in: {log}");
        }
    }

    #[tokio::test]
    async fn help_and_search_read_injected_builtins() {
        let out = failing_script(
            "import tools\nprint(tools.help('read'))\nprint(tools.help('nope'))\nprint(tools.search('grep'))",
        )
        .await;
        assert!(
            out.contains("read(path, offset=None, limit=None, plain=False):\n"),
            "got: {out}"
        );
        assert!(
            out.contains("Plain text only, 2 MiB cap, numbered lines."),
            "got: {out}"
        );
        assert!(
            out.contains("grep(pattern, path=None, glob=None, case_insensitive=False, context=0, max_results=None, output_mode=\"content\"):"),
            "got: {out}"
        );
        assert!(out.contains("unknown tool 'nope'"), "got: {out}");
    }

    #[tokio::test]
    async fn help_describes_execute_and_session_helpers() {
        let out = failing_script(
            "import tools\nfor name in ('execute', 'save', 'run', 'store', 'load', 'exec_path'):\n    print('===' + name + '===')\n    print(tools.help(name))",
        )
        .await;
        for needle in [
            "execute(",
            "save(name, code, description",
            "run(name, **args)",
            "store(key, value)",
            "load(key, default=None)",
            "exec_path(exec_id)",
        ] {
            assert!(out.contains(needle), "missing {needle} in: {out}");
        }
    }

    #[tokio::test]
    async fn execute_writes_inner_children_metadata_for_tool_display() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("notes.txt"), "alpha\nbeta\n").unwrap();
        let tb = Arc::new(
            Toolbox::new(ToolConfig::new(dir.path(), spill.path().join("spill"))).unwrap(),
        );

        let out = run(
            Arc::clone(&tb),
            &json!({
                "code": "import tools\ntools.read(path='notes.txt')\ntry:\n    tools.read(path='missing.txt')\nexcept tools.ToolError:\n    pass\nprint('ok')"
            }),
        )
        .await
        .unwrap();
        assert!(out.contains("[saved exec #1]"), "got: {out}");

        let children_path = spill.path().join("exec").join("1.children.json");
        let raw = fs::read_to_string(&children_path).expect("children.json written");
        let children: Vec<Value> = serde_json::from_str(&raw).unwrap();
        assert_eq!(children.len(), 2);
        assert_eq!(children[0]["name"], "read");
        assert_eq!(children[0]["target"], "notes.txt");
        assert_eq!(children[0]["status"], "completed");
        assert_eq!(children[1]["name"], "read");
        assert_eq!(children[1]["target"], "missing.txt");
        assert_eq!(children[1]["status"], "failed");
    }

    #[test]
    fn child_target_counts_every_file_in_a_multi_file_edit_patch() {
        let single = child_target("edit", &json!({ "input": "[a.rs#1A2B]\nPUT 1.=1:\n+x\n" }));
        assert_eq!(single, "a.rs");

        let multi = child_target(
            "edit",
            &json!({
                "input": "*** Begin Patch\n[a.rs#1A2B]\nPUT 1.=1:\n+x\n\n[b.rs#3C4D]\nPUT 1.=1:\n+y\n\n[dir/./c.rs#5E6F]\nPUT 1.=1:\n+z\n*** End Patch\n"
            }),
        );
        assert_eq!(multi, "a.rs (+2 more)");
    }

    #[tokio::test]
    async fn execute_records_modified_files_for_edit_and_write_children() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("notes.txt"), "alpha\nbeta\n").unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let script = "import tools\ntools.write(path='new.txt', content='one\\ntwo\\n')\ntag = tools.read(path='notes.txt').split('#')[1][:4]\ntools.edit(input=f'[notes.txt#{tag}]\\nPUT 2.=2:\\n+gamma\\n')";
        let out = run(Arc::clone(&tb), &json!({ "code": script }))
            .await
            .unwrap();
        assert!(out.contains("[saved exec #1]"), "got: {out}");
        let raw = fs::read_to_string(spill.path().join("exec/1.children.json")).unwrap();
        let children: Vec<Value> = serde_json::from_str(&raw).unwrap();
        let write_files = children[0]["files"].as_array().unwrap();
        assert_eq!(write_files[0]["path"], "new.txt");
        assert_eq!(write_files[0]["status"], "A");
        assert_eq!(write_files[0]["added"], 2);
        let edit_files = children[2]["files"].as_array().unwrap();
        assert_eq!(edit_files[0]["path"], "notes.txt");
        assert_eq!(edit_files[0]["status"], "M");
        assert_eq!(edit_files[0]["added"], 1);
        assert_eq!(edit_files[0]["removed"], 1);
    }

    fn basic_toolbox(dir: &std::path::Path, spill: &std::path::Path) -> Arc<Toolbox> {
        Arc::new(Toolbox::new(ToolConfig::new(dir, spill.join("spill"))).unwrap())
    }

    fn reply_pid(text: &str) -> u32 {
        text.lines()
            .find_map(|line| line.trim().parse::<u32>().ok())
            .expect("the script printed its pid")
    }

    #[tokio::test]
    async fn foreground_calls_share_state_and_keep_ndjson_framing() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());

        let first = run(
            Arc::clone(&tb),
            &json!({"code": "x = 41\nimport subprocess"}),
        )
        .await
        .unwrap();
        assert!(first.contains("[saved exec #1]"), "got: {first}");

        let second = run(
            Arc::clone(&tb),
            &json!({
                "code": "import os\nprint(x + 1)\nsubprocess.run(['echo', 'sub'])\nos.write(1, b'raw\\n')\nprint('tail')"
            }),
        )
        .await
        .unwrap();
        for needle in ["42", "sub", "raw", "tail", "[saved exec #2]"] {
            assert!(second.contains(needle), "missing {needle}: {second}");
        }
    }

    #[tokio::test]
    async fn auto_return_reports_the_tail_value_and_caps_it() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());

        let value = run(Arc::clone(&tb), &json!({"code": "1 + 1"}))
            .await
            .unwrap();
        assert!(value.contains("2"), "got: {value}");

        let none = run(Arc::clone(&tb), &json!({"code": "None"}))
            .await
            .unwrap();
        assert_eq!(none.trim(), "[saved exec #2]");

        let long = run(Arc::clone(&tb), &json!({"code": "'x' * 3000"}))
            .await
            .unwrap();
        assert!(
            long.contains("chars; use print(...) for full output"),
            "{long}"
        );
    }

    #[tokio::test]
    async fn vars_footer_lists_only_user_globals() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());

        let listed = run(
            Arc::clone(&tb),
            &json!({"code": "alpha = 1\n_hidden = 2\nimport os\nnames = [1] * 3"}),
        )
        .await
        .unwrap();
        assert!(listed.contains("[vars: "), "got: {listed}");
        assert!(listed.contains("alpha:int"), "got: {listed}");
        assert!(listed.contains("names:list(3)"), "got: {listed}");
        assert!(!listed.contains("_hidden"), "got: {listed}");
        assert!(!listed.contains("os:module"), "got: {listed}");

        let plain = run(
            Arc::clone(&tb),
            &json!({"reset": true, "code": "print('quiet')"}),
        )
        .await
        .unwrap();
        assert!(!plain.contains("[vars: "), "got: {plain}");
    }

    #[tokio::test]
    async fn vars_footer_caps_entries_and_chars() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());

        let many = run(
            Arc::clone(&tb),
            &json!({"code": "a=1\nb=2\nc=3\nd=4\ne=5\nf=6\ng=7\nh=8\ni=9\nj=10"}),
        )
        .await
        .unwrap();
        let line = many
            .lines()
            .find(|line| line.starts_with("[vars: "))
            .unwrap();
        assert_eq!(line.matches(":int").count(), 8, "got: {line}");
        assert!(!line.contains("i:int") && !line.contains("j:int"), "{line}");

        let long = run(
            Arc::clone(&tb),
            &json!({"reset": true, "code": "first_variable_name = 'aaaaaaaaaaaaaaaaaaaaaaaa'\nsecond_variable_name = 'bbbbbbbbbbbbbbbbbbbb'\nthird_variable_name = 'cccccccccccccccccccc'\nfourth_variable_name = 'dddddddddddddddddddd'\nfifth_variable_name = 'eeeeeeeeeeeeeeeeeeee'\nsixth_variable_name = 'ffffffffffffffffffff'\nseventh_variable_name = 'gggggggggggggggggg'\neighth_variable_name = 'hhhhhhhhhhhhhhhhhhhh'"}),
        )
        .await
        .unwrap();
        let line = long
            .lines()
            .find(|line| line.starts_with("[vars: "))
            .unwrap();
        assert!(line.ends_with("\u{2026}]"), "got: {line}");
        assert!(line.chars().count() <= 8 + 160, "got: {line}");
    }

    #[tokio::test]
    async fn vars_shows_a_large_string_in_megabytes() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let out = run(
            tb,
            &json!({"code": "big = 'a' * 5_000_000\nsmall = 'a' * 10"}),
        )
        .await
        .unwrap();
        assert!(out.contains("big:str(5MB)"), "got: {out}");
        assert!(out.contains("small:str(10)"), "got: {out}");
    }

    #[tokio::test]
    async fn reset_matrix_clears_state_and_rejects_background() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());

        let both = run_parts(
            Arc::clone(&tb),
            &json!({"reset": true, "background": true, "code": "print(1)"}),
        )
        .await
        .unwrap_err();
        assert!(
            both.to_string()
                .contains("reset cannot be combined with background"),
            "{both}"
        );

        run(Arc::clone(&tb), &json!({"code": "x = 9"}))
            .await
            .unwrap();
        let only_reset = run(Arc::clone(&tb), &json!({"reset": true})).await.unwrap();
        assert_eq!(only_reset, "[repl reset]");

        let fresh = run(
            Arc::clone(&tb),
            &json!({"reset": true, "code": "print('x' in dir())"}),
        )
        .await
        .unwrap();
        assert!(fresh.starts_with("[repl reset]\nFalse"), "got: {fresh}");

        let empty = run(Arc::clone(&tb), &json!({})).await.unwrap_err();
        assert!(empty.to_string().contains("code is required"), "{empty}");
    }

    #[tokio::test]
    async fn tools_sh_survives_a_reset_and_raises_on_a_failing_command() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());

        run(
            Arc::clone(&tb),
            &json!({"code": "def helper():\n    return 'mine'\nprint(helper())"}),
        )
        .await
        .unwrap();

        let after = run(
            Arc::clone(&tb),
            &json!({"reset": true, "code": "import tools\nprint(tools.sh('echo hello'))"}),
        )
        .await
        .unwrap();
        assert!(after.contains("\nhello\n"), "got: {after}");

        let failed = run(
            Arc::clone(&tb),
            &json!({"code": "import tools\ntools.sh('exit 3')"}),
        )
        .await
        .unwrap();
        assert!(failed.contains("exit code: 3"), "got: {failed}");
    }

    #[tokio::test]
    async fn nested_execute_is_refused_inside_a_script() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());

        let refused = crate::IN_SCRIPT
            .scope((), run_parts(Arc::clone(&tb), &json!({"code": "print(1)"})))
            .await
            .unwrap_err();
        assert!(
            refused
                .to_string()
                .contains("nested execute is not supported inside an execute script"),
            "{refused}"
        );
    }

    #[tokio::test]
    async fn inline_python_runs_in_a_script_but_other_gate_rules_stay() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let python = json!({"command": "echo 7 | python3 -c 'print(int(input()) + 1)'"});
        assert!(tb.call("bash", &python).await.is_err());
        let ran = crate::IN_SCRIPT
            .scope((), tb.call("bash", &python))
            .await
            .unwrap();
        assert!(ran.contains('8'), "{ran}");
        let redirect = json!({"command": "echo hi > out.txt"});
        let refused = crate::IN_SCRIPT.scope((), tb.call("bash", &redirect)).await;
        assert!(refused.is_err());
    }

    #[tokio::test]
    async fn a_busy_repl_times_out_instead_of_queueing() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let runtime = tb.repl().cloned().unwrap();
        let guard = runtime.worker.lock().await;

        let out = run(Arc::clone(&tb), &json!({"code": "print(1)", "timeout": 1}))
            .await
            .unwrap_err();
        assert!(
            out.to_string()
                .contains("another execute call is running; retry or use background: true"),
            "{out}"
        );
        drop(guard);
    }

    #[tokio::test]
    async fn a_timeout_tears_down_the_worker_and_the_next_call_recovers() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), "hello\n").unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());

        let slow = run(
            Arc::clone(&tb),
            &json!({"code": "import time, tools\ntools.read('a.txt')\ntime.sleep(30)", "timeout": 1}),
        )
        .await
        .unwrap();
        let children = spill.path().join("exec/1.children.json");
        assert!(children.exists(), "missing {}", children.display());
        assert!(
            slow.contains("[timed out after 1s; saved exec #1]"),
            "{slow}"
        );

        let recovered = run(Arc::clone(&tb), &json!({"code": "print(1 + 1)"}))
            .await
            .unwrap();
        assert!(recovered.contains('2'), "{recovered}");
        assert!(recovered.contains("[saved exec #2]"), "{recovered}");
    }

    #[tokio::test]
    async fn os_exit_reports_minus_one_and_recovers() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());

        let died = run(Arc::clone(&tb), &json!({"code": "import os\nos._exit(1)"}))
            .await
            .unwrap();
        assert!(died.contains("[exit status -1; saved exec #1]"), "{died}");
        assert!(!died.contains("[vars: "), "got: {died}");

        let recovered = run(Arc::clone(&tb), &json!({"code": "print('back')"}))
            .await
            .unwrap();
        assert!(recovered.contains("back"), "{recovered}");
    }

    #[tokio::test]
    async fn sys_exit_keeps_the_worker_and_its_state() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());

        let exited = run(
            Arc::clone(&tb),
            &json!({"code": "x = 5\nimport sys\nsys.exit(2)"}),
        )
        .await
        .unwrap();
        assert!(
            exited.contains("[exit status 2; saved exec #1]"),
            "{exited}"
        );

        let kept = run(Arc::clone(&tb), &json!({"code": "print(x)"}))
            .await
            .unwrap();
        assert!(kept.contains('5'), "{kept}");
    }

    #[tokio::test]
    async fn rss_warning_is_report_only_and_optional() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = Arc::new(
            Toolbox::new(ToolConfig {
                repl_rss_warn_bytes: Some(1),
                ..ToolConfig::new(dir.path(), spill.path().join("spill"))
            })
            .unwrap(),
        );

        let warned = run(Arc::clone(&tb), &json!({"code": "x = 7"}))
            .await
            .unwrap();
        assert!(warned.contains("[repl rss: "), "{warned}");
        assert!(
            warned.contains("MiB; pass reset=true to clear]"),
            "{warned}"
        );
        let kept = run(Arc::clone(&tb), &json!({"code": "print(x)"}))
            .await
            .unwrap();
        assert!(kept.contains('7'), "{kept}");

        let quiet = Arc::new(
            Toolbox::new(ToolConfig {
                repl_rss_warn_bytes: None,
                ..ToolConfig::new(dir.path(), spill.path().join("spill-quiet"))
            })
            .unwrap(),
        );
        let silent = run(Arc::clone(&quiet), &json!({"code": "1"}))
            .await
            .unwrap();
        assert!(!silent.contains("[repl rss:"), "{silent}");
    }

    #[tokio::test]
    async fn dropping_the_toolbox_kills_the_repl_child() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());

        let out = run(
            Arc::clone(&tb),
            &json!({"code": "import os\nprint(os.getpid())"}),
        )
        .await
        .unwrap();
        let pid = reply_pid(&out);
        drop(tb);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while std::time::Instant::now() < deadline {
            let state = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
            if state.is_empty() || state.split_whitespace().nth(2) == Some("Z") {
                return;
            }
            std::thread::yield_now();
        }
        panic!("the repl child {pid} outlived its Toolbox");
    }

    #[tokio::test]
    async fn positional_wrappers_and_parallel_limits_work() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), "hello\n").unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());

        let out = run(
            Arc::clone(&tb),
            &json!({
                "code": "import inspect\nprint(str(tools.read('a.txt')).strip())\nprint('hello' in str(tools.grep('hello')))\nprint(str(tools.bash('echo hi')).strip())\ntools.write('b.txt', 'written')\nprint(open('b.txt').read().strip())\ntag = str(tools.read('a.txt')).split('#')[1][:4]\ntools.edit(f'[a.txt#{tag}]\\nPUT 1.=1:\\n+world\\n')\nprint(open('a.txt').read().strip())\nprint('a.txt' in str(tools.find('hello', grep_keywords=['hello'])))\nprint([list(inspect.signature(f).parameters)[0] for f in (tools.read, tools.grep, tools.edit, tools.write, tools.bash, tools.background, tools.find, tools.websearch)])\nprint(tools.parallel([], max_workers=0))\nprint(len(tools.parallel([('read', {'path': 'a.txt'})], max_workers=17)))\ntry:\n    tools.parallel([('read', {'path': 'missing'})], strict=True)\nexcept tools.ToolError as e:\n    print('strict', 'missing' in str(e))\nprint(type(tools.parallel([('write', {'path': 'c', 'content': 'x'})])[0]).__name__)"
            }),
        )
        .await
        .unwrap();
        for needle in [
            "hello",
            "True",
            "hi",
            "written",
            "world",
            "['path', 'pattern', 'input', 'path', 'command', 'action', 'query', 'query']",
            "[]",
            "1",
            "strict True",
            "ToolError",
        ] {
            assert!(out.contains(needle), "missing {needle}: {out}");
        }
    }

    #[tokio::test]
    async fn the_thread_local_socket_survives_repeated_calls() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), "hello\n").unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());

        let out = run(
            Arc::clone(&tb),
            &json!({
                "code": "fds = set()\nfor _ in range(20):\n    tools.read('a.txt')\n    fds.add(tools._tls.sock.fileno())\nprint('fds', len(fds))"
            }),
        )
        .await
        .unwrap();
        assert!(out.contains("fds 1"), "got: {out}");
    }

    #[tokio::test]
    async fn a_scout_cannot_reach_a_denied_tool_from_execute() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), "hello\n").unwrap();
        let tb = Arc::new(
            Toolbox::new(ToolConfig {
                subagent_role: Some("scout".into()),
                session_url: Some("http://127.0.0.1:1/api/sessions/scout".into()),
                ..ToolConfig::new(dir.path(), spill.path().join("spill"))
            })
            .unwrap(),
        );

        let out = run(
            Arc::clone(&tb),
            &json!({"code": "import tools\ntools.edit(input='[a.txt#0000]\\nPUT 1.=1:\\n+x\\n')"}),
        )
        .await
        .unwrap();
        assert!(out.contains("unavailable to scout"), "got: {out}");
    }

    #[tokio::test]
    async fn the_session_env_reaches_foreground_and_background() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let skills = tempfile::tempdir().unwrap();
        let mut config = crate::ToolConfig::new(dir.path(), spill.path().join("spill"));
        config.env_file = None;
        config.global_skills = Some(skills.path().to_path_buf());
        let tb = Arc::new(crate::Toolbox::new(config).unwrap());
        let session = spill.path().display().to_string();
        let global = skills.path().display().to_string();

        let foreground = run(
            Arc::clone(&tb),
            &json!({"code": "import os\nprint(os.environ['WICK_SESSION_DIR'])\nprint(os.environ['WICK_GLOBAL_SKILLS'])"}),
        )
        .await
        .unwrap();
        assert!(foreground.contains(&session), "{foreground}");
        assert!(foreground.contains(&global), "{foreground}");

        let started = run(
            Arc::clone(&tb),
            &json!({"code": "import os\nprint(os.environ['WICK_SESSION_DIR'])", "background": true}),
        )
        .await
        .unwrap();
        let id = started
            .split_whitespace()
            .nth(3)
            .expect("the background reply names the job")
            .to_string();
        tb.call(
            "background",
            &json!({"action": "wait", "id": id, "timeout": 10}),
        )
        .await
        .unwrap();
        let log = tb
            .call("background", &json!({"action": "read", "id": id}))
            .await
            .unwrap();
        assert!(log.contains(&session), "{log}");
    }

    #[tokio::test]
    async fn the_bridge_rejects_idle_and_stale_exec_ids() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), "hello\n").unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let state = Arc::new(
            BridgeState::create(
                tb.spill_dir(),
                tb.prompts_dir().map(Path::to_path_buf),
                tb.description_cache(),
                "print(1)",
                false,
            )
            .unwrap()
            .0,
        );

        let stale = state.exec_id + 1;
        for (active, exec_id, needle) in [
            (
                Arc::new(std::sync::Mutex::new(None)),
                1u64,
                "execute bridge idle",
            ),
            (
                Arc::new(std::sync::Mutex::new(Some(state))),
                stale,
                "execute bridge closed for exec #",
            ),
        ] {
            let (client, server) = UnixStream::pair().unwrap();
            let tb_for = Arc::clone(&tb);
            let task = tokio::spawn(async move { serve_conn(tb_for, active, server).await });
            let request =
                json!({"id": 1, "exec_id": exec_id, "tool": "read", "args": {"path": "a.txt"}});
            let (reader, mut writer) = client.into_split();
            writer
                .write_all(format!("{request}\n").as_bytes())
                .await
                .unwrap();
            let mut lines = BufReader::new(reader).lines();
            let reply = lines.next_line().await.unwrap().unwrap();
            assert!(reply.contains(needle), "got: {reply}");
            drop(writer);
            drop(lines);
            task.await.unwrap();
        }
    }

    #[tokio::test]
    async fn a_failed_turn_does_not_flush_the_store() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());

        let failed = run(
            Arc::clone(&tb),
            &json!({"code": "import tools\ntools.store('k', 1)\nraise SystemExit(3)"}),
        )
        .await
        .unwrap();
        assert!(
            failed.contains("[exit status 3; saved exec #1]"),
            "{failed}"
        );

        let missing = run(
            Arc::clone(&tb),
            &json!({"code": "import tools\nprint(tools.load('k'))"}),
        )
        .await
        .unwrap();
        assert!(missing.contains("None"), "{missing}");

        run(
            Arc::clone(&tb),
            &json!({"code": "import tools\ntools.store('k', 2)"}),
        )
        .await
        .unwrap();
        let found = run(
            Arc::clone(&tb),
            &json!({"code": "import tools\nprint(tools.load('k'))"}),
        )
        .await
        .unwrap();
        assert!(found.contains('2'), "{found}");
    }

    #[tokio::test]
    async fn the_call_cap_resets_between_turns() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), "hello\n").unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());

        run(
            Arc::clone(&tb),
            &json!({"code": "import tools\ntools._call_count = 500"}),
        )
        .await
        .unwrap();
        let out = run(
            Arc::clone(&tb),
            &json!({"code": "import tools\nprint(tools.read('a.txt').strip())"}),
        )
        .await
        .unwrap();
        assert!(out.contains("hello"), "got: {out}");
    }
    fn serve_once(body: &'static str, content_type: &'static str) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 4096];
            let _ = stream.read(&mut request);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).unwrap();
        });
        format!("http://{addr}")
    }

    fn serve_json_sequence(responses: Vec<&'static str>) -> String {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for body in responses {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0u8; 4096];
                let _ = stream.read(&mut request);
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(response.as_bytes()).unwrap();
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn python_wrappers_expose_every_bridge_data_field() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let fields = wick_core::toolset::bridge()
            .map(|entry| format!("{:?}: {:?}", entry.name, entry.data_fields))
            .collect::<Vec<_>>()
            .join(", ");
        let script = format!(
            r##"
import tools
samples = {{
    "read": {{"kind": "file", "path": "a.txt", "tag": "abcd", "content": "hello", "offset": 1, "end_line": 1, "total_lines": 1, "truncated": False, "plain": False, "entries": [], "mime": None}},
    "grep": {{"matches": [{{"path": "a.txt", "tag": "abcd", "line": 1, "text": "hello"}}], "files": ["a.txt"], "tags": {{"a.txt": "abcd"}}, "truncated": False}},
    "edit": {{"files": [{{"path": "a.txt", "tag": "abcd", "changed_lines": 1, "rebased": False, "warning": None}}], "tags": {{"a.txt": "abcd"}}}},
    "write": {{"path": "a.txt", "tag": "abcd", "lines": 1}},
    "doc_create": {{"path": ".wick/docs/guides/a.md", "tag": "abcd", "template": "guide", "local": False, "warnings": []}},
    "bash": {{"code": 0, "ok": True, "timed_out": False, "signal": None, "stdout": "out", "stderr": "", "stdout_truncated": False, "stderr_truncated": False, "bg_id": None}},
    "background": {{"action": "list", "id": None, "status": None, "running": False, "done": False, "exit_code": None, "output": "", "next_offset": 0, "jobs": [], "timers": []}},
    "find": {{"mode": "search", "hits": [{{"path": "a.txt", "symbol": None, "kind": "file", "line": 1, "snippet": "hello"}}], "paths": [], "graph": None}},
    "websearch": {{"items": [{{"title": "T", "url": "https://example.com", "snippet": "S", "published": ""}}], "provider": "brave"}},
    "skill_search": {{"matches": [{{"name": "demo", "module": "demo", "description": "d", "path": "p", "uri": "u"}}]}},
    "spawn": {{"id": "ses_1", "role": "reviewer", "tier": "high"}},
    "steer": {{"id": "ses_1", "status": "steered"}},
    "stop": {{"id": "ses_1", "status": "stopped"}},
    "result": {{"id": "ses_1", "status": "done", "reports": []}},
}}
fields = {{{fields}}}
assert set(samples) == set(fields), "bridge samples mismatch"
for name, names in fields.items():
    obj = tools._hydrate(name, "fallback", samples[name])
    for field in names:
        try:
            getattr(obj, field)
        except AttributeError:
            raise AssertionError(name + " wrapper has no " + field)
print("fields-ok", len(fields))
"##
        );
        let out = run(tb, &json!({"code": script})).await.unwrap();
        assert!(out.contains("fields-ok 14"), "got: {out}");
    }

    #[tokio::test]
    async fn bridge_omits_result_for_file_reads_and_foreground_bash() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("notes.txt"), "alpha\nbeta\ngamma\n").unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let (state, _) = BridgeState::create(
            tb.spill_dir(),
            tb.prompts_dir().map(Path::to_path_buf),
            tb.description_cache(),
            "print(1)",
            false,
        )
        .unwrap();
        let cases = [
            ("read", json!({"path": "notes.txt"}), Some("file")),
            (
                "read",
                json!({"path": "notes.txt", "plain": true}),
                Some("file"),
            ),
            ("bash", json!({"command": "printf hi"}), None),
        ];
        for (tool, args, kind) in cases {
            let resp = serve_one(
                &tb,
                &state,
                BridgeRequest {
                    id: 1,
                    exec_id: state.exec_id,
                    tool: tool.to_string(),
                    op: String::new(),
                    args,
                },
            )
            .await;
            assert!(resp.error.is_none(), "{tool}: {:?}", resp.error);
            assert!(
                resp.result.is_none(),
                "{tool} result present: {:?}",
                resp.result
            );
            let data = resp.data.as_ref().expect("data");
            assert_eq!(data.get("kind").and_then(Value::as_str), kind, "{tool}");
        }
        let doc = serve_one(
            &tb,
            &state,
            BridgeRequest {
                id: 2,
                exec_id: state.exec_id,
                tool: "read".to_string(),
                op: String::new(),
                args: json!({"path": "wick://docs"}),
            },
        )
        .await;
        assert!(doc.error.is_none(), "{:?}", doc.error);
        assert!(doc.result.is_some(), "doc result omitted");
        assert_eq!(
            doc.data
                .as_ref()
                .and_then(|data| data.get("kind"))
                .and_then(Value::as_str),
            Some("doc")
        );
    }
    #[tokio::test]
    async fn python_file_views_render_all_kinds_and_edit_updates_tag() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("notes.txt"), "alpha\nbeta\ngamma\n").unwrap();
        fs::write(dir.path().join("plain.txt"), "p1\np2").unwrap();
        fs::write(dir.path().join("one.txt"), "only\n").unwrap();
        fs::write(dir.path().join("pic.png"), b"PNG").unwrap();
        let skill = dir.path().join(".agents/skills/demo");
        fs::create_dir_all(&skill).unwrap();
        fs::write(
            skill.join("SKILL.md"),
            "---\nname: demo\ndescription: demo skill\nmetadata:\n  origin: agent\n---\n# Demo\nBody\n",
        )
        .unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let url = serve_once("hello url\n", "text/plain");
        let script = r##"
import tools
from tools import ToolError
def bad(fn):
    try:
        fn()
    except ToolError:
        return
    raise AssertionError('expected ToolError')
v = tools.read('notes.txt')
assert type(v).__name__ == 'FileView'
assert v.kind == 'file' and v.path.endswith('notes.txt') and len(v.tag) == 4
assert v.content == 'alpha\nbeta\ngamma' and v.lines == ['alpha', 'beta', 'gamma']
assert (v.offset, v.end_line, v.total_lines, v.truncated, v.plain, v.entries, v.mime) == (1, 3, 3, False, False, [], None)
expected = '[%s#%s] (lines 1-3)\n%s' % (v.path, v.tag, ''.join('%d\u2192%s\n' % (i, line) for i, line in enumerate(v.lines, 1)))
assert str(v) == expected, (str(v), expected)
old_tag = v.tag
result = v.edit([(2, 'BETA')])
assert type(result).__name__ == 'EditResult'
assert result.files[0].path.endswith('notes.txt') and result.files[0].changed_lines == 1
assert isinstance(result.tags, tools.AttrDict)
fresh = tools.read('notes.txt')
assert fresh.content == 'alpha\nBETA\ngamma'
assert v.tag == fresh.tag and v.tag != old_tag
plain = tools.read('plain.txt', plain=True)
assert plain.tag is None and plain.plain is True and plain.kind == 'file'
assert plain.content == 'p1\np2' and str(plain) == 'p1\np2' and plain.lines == ['p1', 'p2']
dirv = tools.read('.')
assert dirv.kind == 'dir' and dirv.tag is None and any(e.startswith('one.txt') for e in dirv.entries)
assert str(dirv).startswith('[') and 'entries' in str(dirv)
doc = tools.read('wick://docs')
assert doc.kind == 'doc' and doc.tag is None and len(doc.content) > 0 and len(str(doc)) > 0
skill = tools.read('wick://skills/demo')
assert skill.kind == 'skill' and skill.tag is None and '# Demo' in skill.content
urlv = tools.read('__URL__')
assert urlv.kind == 'url' and urlv.tag is None and urlv.content == 'hello url'
assert urlv.mime.startswith('text/plain') and 'hello url' in str(urlv)
img = tools.read('pic.png')
assert img.kind == 'image' and img.tag is None and img.mime == 'image/png'
assert img.content == '' and img.lines == [] and str(img) == '[image image/png]'
for view in (plain, dirv, doc, skill, urlv, img):
    bad(lambda view=view: view.edit([]))
print('file-views ok')
"##.replace("__URL__", &format!("{url}/article"));
        std::env::set_var("WICK_EL_URL_ALLOW_LOOPBACK", "1");
        let result = run(tb, &json!({"code": script})).await;
        std::env::remove_var("WICK_EL_URL_ALLOW_LOOPBACK");
        let out = result.unwrap();
        assert!(out.contains("file-views ok"), "got: {out}");
    }

    #[tokio::test]
    async fn duplicate_read_stub_keeps_file_view_data_and_edit() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("a.txt"),
            "one\ntwo\nthree\nfour\nfive\nsix\n",
        )
        .unwrap();
        fs::write(dir.path().join("pic.png"), b"PNG").unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let script = r##"
import tools
first = tools.read('a.txt', offset=1, limit=5)
assert '1\u2192one' in str(first) and '5\u2192five' in str(first), str(first)
second = tools.read('a.txt', offset=1, limit=5)
expected = '[%s#%s] (lines 1-5 unchanged; already shown — use .content/.lines or plain=True to re-read)\n' % (second.path, second.tag)
assert str(second) == expected, (str(second), expected)
assert second.content == 'one\ntwo\nthree\nfour\nfive'
assert second.lines == ['one', 'two', 'three', 'four', 'five']
assert second.tag == first.tag and second.offset == 1 and second.end_line == 5 and second.total_lines == 6
assert second.truncated is True and second.plain is False
wider = tools.read('a.txt', offset=1, limit=6)
assert '6\u2192six' in str(wider), str(wider)
plain = tools.read('a.txt', offset=1, limit=5, plain=True)
assert str(plain) == 'one\ntwo\nthree\nfour\nfive\n', repr(str(plain))
dirv = tools.read('.')
dir_again = tools.read('.')
assert str(dir_again) == str(dirv) and 'already shown' not in str(dir_again), str(dir_again)
img = tools.read('pic.png')
assert str(img) == '[image image/png]' and str(tools.read('pic.png')) == '[image image/png]'
result = second.edit([(2, 'TWO')])
assert result.files[0].changed_lines == 1
assert second.tag != first.tag
path = second.path
with open(path, 'w') as handle:
    handle.write('one\ntwo\nthree\nfour\nfive\nseven\n')
reloaded = tools.read('a.txt', offset=1, limit=5)
assert '5\u2192five' in str(reloaded), str(reloaded)
assert 'unchanged; already shown' not in str(reloaded), str(reloaded)
assert reloaded.tag != second.tag
print('dedup ok')
"##;
        let out = run(tb, &json!({"code": script})).await.unwrap();
        assert!(out.contains("dedup ok"), "got: {out}");
    }

    #[tokio::test]
    async fn python_structured_edits_validate_render_and_record_children() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("ops.txt"), "one\ntwo\nthree\nfour\n").unwrap();
        fs::write(dir.path().join("ma.txt"), "a\n").unwrap();
        fs::write(dir.path().join("mb.txt"), "b\n").unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let script = r##"
import tools
from tools import ToolError
def value_error(fn):
    try:
        fn()
    except ValueError:
        return
    raise AssertionError('expected ValueError')
def edit(ops):
    tag = tools.read('ops.txt').tag
    return tools.edit(path='ops.txt', tag=tag, ops=ops)
edit([{'op': 'put', 'start': 1, 'end': 1, 'text': 'ONE'}, (2, 'TWO'), (3, None)])
assert tools.read('ops.txt').content == 'ONE\nTWO\nfour'
edit([{'op': 'insert_before', 'line': 1, 'text': 'first'}])
assert tools.read('ops.txt').content == 'first\nONE\nTWO\nfour'
edit([{'op': 'insert_after', 'line': 2, 'text': 'middle'}])
assert tools.read('ops.txt').content == 'first\nONE\nmiddle\nTWO\nfour'
edit([(1, 2, 'range')])
assert tools.read('ops.txt').content == 'range\nmiddle\nTWO\nfour'
edit([{'op': 'cut', 'start': 1, 'end': 1}])
assert tools.read('ops.txt').content == 'middle\nTWO\nfour'
edit([(2, 3, None)])
assert tools.read('ops.txt').content == 'middle'
edit([{'op': 'append', 'text': 'tail\nmore'}])
assert tools.read('ops.txt').content == 'middle\ntail\nmore'
tag = tools.read('ops.txt').tag
tools.edit(f'[ops.txt#{tag}]\nPUT 1.=1:\n+RAW\n')
assert tools.read('ops.txt').content == 'RAW\ntail\nmore'
before = tools.read('ops.txt')
tag = before.tag
bad_cases = [
    lambda: tools.edit(path='ops.txt', tag=tag, ops=[(3, 2, 'x')]),
    lambda: tools.edit(path='ops.txt', tag=tag, ops=[(3, 2, None)]),
    lambda: tools.edit(path='ops.txt', tag=tag, ops=[{'op': 'put', 'start': 3, 'end': 2, 'text': 'x'}]),
    lambda: tools.edit(path='ops.txt', tag=tag, ops=[{'op': 'cut', 'start': 3, 'end': 2}]),
    lambda: tools.edit(path='ops.txt', tag=tag, ops=[(True, 'x')]),
    lambda: tools.edit(path='ops.txt', tag=tag, ops=[(0, 'x')]),
    lambda: tools.edit(path='ops.txt', tag=tag, ops=[('1', 'x')]),
    lambda: tools.edit(path='ops.txt', tag=tag, ops=[(1, 123)]),
    lambda: tools.edit(path='ops.txt', tag=tag, ops=[(1,)]),
    lambda: tools.edit(path='ops.txt', tag=tag, ops=[(1, 2, 3, 'x')]),
    lambda: tools.edit(path='ops.txt', tag=tag, ops=[{'op': 'nope'}]),
    lambda: tools.edit(path='ops.txt', tag=tag, ops=[{'op': 'put', 'start': 1, 'end': 1, 'text': 'x', 'extra': 1}]),
    lambda: tools.edit(path='ops.txt', tag=tag, ops=[{'op': 'cut', 'start': 1, 'end': 1, 'text': 'x'}]),
    lambda: tools.edit('x', path='ops.txt', ops=[], tag=tag),
    lambda: tools.edit(edits=[]),
    lambda: tools.edit(edits=[{'path': 'ops.txt', 'tag': tag}]),
    lambda: tools.edit(path='ops.txt'),
    lambda: tools.edit(edits=[{'path': 'ops.txt', 'tag': tag, 'ops': []}], path='ops.txt'),
]
for fn in bad_cases:
    value_error(fn)
after = tools.read('ops.txt')
assert after.content == before.content and after.tag == before.tag
ta = tools.read('ma.txt').tag
tb = tools.read('mb.txt').tag
result = tools.edit(edits=[
    {'path': 'ma.txt', 'tag': ta, 'ops': [(1, 'A')]},
    {'path': 'mb.txt', 'tag': tb, 'ops': [(1, 'b\nB')]},
])
assert len(result.files) == 2 and result.tags[result.files[0].path] == result.files[0].tag
assert tools.read('ma.txt').content == 'A' and tools.read('mb.txt').content == 'b\nB'
ma = tools.read('ma.txt')
try:
    tools.edit(edits=[
        {'path': 'ma.txt', 'tag': ma.tag, 'ops': [(1, 'Z')]},
        {'path': 'missing.txt', 'tag': 'abcd', 'ops': [(1, 'X')]},
    ])
except ToolError:
    pass
else:
    raise AssertionError('multi-file failure must raise ToolError')
unchanged = tools.read('ma.txt')
assert unchanged.content == 'A' and unchanged.tag == ma.tag
print('structured-edits ok')
"##;
        let out = run(tb, &json!({"code": script})).await.unwrap();
        assert!(out.contains("structured-edits ok"), "got: {out}");
        let raw = fs::read_to_string(spill.path().join("exec/1.children.json")).unwrap();
        let children: Vec<Value> = serde_json::from_str(&raw).unwrap();
        let multi = children
            .iter()
            .find(|child| {
                child["files"]
                    .as_array()
                    .is_some_and(|files| files.len() == 2)
            })
            .expect("two-file edit child");
        let files = multi["files"].as_array().unwrap();
        let ma_file = files.iter().find(|f| f["path"] == "ma.txt").unwrap();
        assert_eq!(ma_file["status"], "M");
        assert_eq!(ma_file["added"], 1);
        assert_eq!(ma_file["removed"], 1);
        let mb_file = files.iter().find(|f| f["path"] == "mb.txt").unwrap();
        assert_eq!(mb_file["status"], "M");
        assert_eq!(mb_file["added"], 1);
        assert_eq!(mb_file["removed"], 0);
    }
    #[tokio::test]
    async fn python_bash_result_sh_and_truncation_follow_contract() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let script = r##"
import tools
from tools import ToolError
def bad(fn):
    try:
        fn()
    except ToolError:
        return
    raise AssertionError('expected ToolError')
r = tools.bash('printf out; printf err >&2', raw=True)
assert type(r).__name__ == 'BashResult'
assert (r.code, r.ok, r.timed_out, r.signal, r.stdout, r.stderr, r.stdout_truncated, r.stderr_truncated, r.bg_id) == (0, True, False, None, 'out', 'err', False, False, None)
assert r.output == 'outerr' and r.check() is r
assert str(r) == 'exit code: 0\nout\nstderr:\nerr', repr(str(r))
assert tools.sh('printf out; printf err >&2', raw=True) == 'out'
bad(lambda: tools.sh('printf bad; exit 7', raw=True))
failed = tools.bash('printf bad; exit 7', raw=True)
assert not failed.ok and failed.code == 7 and str(failed) == 'exit code: 7\nbad'
bad(lambda: failed.check())
timed = tools.bash('sleep 2', timeout=1, raw=True)
assert timed.timed_out and not timed.ok and timed.code == -1
assert str(timed).startswith('timeout after 1s (process group killed)\n'), repr(str(timed))
bad(lambda: tools.sh('sleep 2', timeout=1, raw=True))
print('bash ok')
"##;
        let out = run(tb, &json!({"code": script})).await.unwrap();
        assert!(out.contains("bash ok"), "got: {out}");

        let config = ToolConfig {
            max_output_bytes: 5,
            ..ToolConfig::new(dir.path(), spill.path().join("spill"))
        };
        let capped = Arc::new(Toolbox::new(config).unwrap());
        let script = r##"
import tools
from tools import ToolError
def bad(fn):
    try:
        fn()
    except ToolError:
        return
    raise AssertionError('expected ToolError')
r = tools.bash('printf 123456789', raw=True)
assert r.stdout == '12345' and r.stdout_truncated and not r.stderr_truncated
assert str(r) == 'exit code: 0\n12345\n[stdout truncated]\n', repr(str(r))
bad(lambda: r.check())
assert r.check(allow_truncated=True) is r
bad(lambda: tools.sh('printf 123456789', raw=True))
assert tools.sh('printf 123456789', raw=True, allow_truncated=True) == '12345'
r = tools.bash('printf 123456789 >&2', raw=True)
assert r.code == 0 and r.ok and r.stdout == '' and r.stderr == '12345'
assert r.stderr_truncated and not r.stdout_truncated
assert r.check() is r
assert str(r) == 'exit code: 0\n\nstderr:\n12345\n[stderr truncated]\n', repr(str(r))
assert tools.sh('printf 123456789 >&2', raw=True) == ''
print('truncation ok')
"##;
        let out = run(capped, &json!({"code": script})).await.unwrap();
        assert!(out.contains("truncation ok"), "got: {out}");
    }

    #[tokio::test]
    async fn python_collections_subagents_and_websearch_wrappers_follow_contract() {
        use sha2::{Digest, Sha256};
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("note.txt"), "alpha beta\n").unwrap();
        let skill = dir.path().join(".agents/skills/demo");
        fs::create_dir_all(&skill).unwrap();
        fs::write(
            skill.join("SKILL.md"),
            "---\nname: demo\ndescription: demo skill\nmetadata:\n  origin: agent\n---\n# Demo\nBody\n",
        )
        .unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let digest = Sha256::digest(format!("rust cache\0{}\0\0\0auto", 10).as_bytes());
        fs::create_dir_all(tb.spill_dir()).unwrap();
        fs::write(
            tb.spill_dir().join(format!("websearch-{}.json", hex::encode(digest))),
            r#"{"text":"cached text","data":{"items":[{"title":"T","url":"https://example.com","snippet":"S","published":""}],"provider":"brave"}}"#,
        )
        .unwrap();
        let script = r##"
import tools
from tools import ToolError
d = tools.AttrDict({'items': 'shadow', 'keys': 'shadow-key', 'text': 'payload'})
assert callable(d.items) and callable(d.keys)
assert d['items'] == 'shadow' and d['text'] == 'payload' and d.text == 'payload'
assert 'items' in d.keys()
wrapped = tools._wrap({'nested': {'x': 1}})
assert isinstance(wrapped, tools.AttrDict) and wrapped.nested.x == 1
obj = tools._new_dict(tools.AttrDict, {'items': 'k'}, 'payload')
assert str(obj) == 'payload' and obj['items'] == 'k' and list(obj.items()) == [('items', 'k')]
g = tools.grep('alpha')
assert type(g).__name__ == 'GrepResult' and g.matches is g and len(g) == 1
m = g[0]
assert isinstance(m, tools.AttrDict) and m.path.endswith('note.txt') and m.line >= 1 and 'alpha' in m.text
assert isinstance(g.files, list) and isinstance(g.tags, tools.AttrDict) and g.truncated is False
assert 'alpha' in str(g)
f = tools.find('alpha', path='.')
assert type(f).__name__ == 'FindResult' and f.hits is f and f.mode == 'search' and len(f) >= 1
assert isinstance(f[0], tools.AttrDict) and f[0].path.endswith('note.txt') and isinstance(f.paths, list)
syn = tools._hydrate('find', 'find text', {'hits': [], 'mode': 'graph', 'paths': ['note.txt'], 'graph': '{"nodes": [{"id": "a"}]}'})
assert isinstance(syn.graph, tools.AttrDict) and syn.graph.nodes[0].id == 'a' and str(syn) == 'find text'
skills = tools.skill_search('demo')
assert type(skills).__name__ == 'SkillSearchResult' and skills.matches is skills and len(skills) >= 1
skill = skills[0]
assert isinstance(skill, tools.AttrDict) and skill.name == 'demo' and skill.uri.endswith('demo/SKILL.md')
assert 'demo' in str(skills)
ws = tools.websearch('rust   cache')
assert type(ws).__name__ == 'WebSearchResult' and ws.items is ws and ws.provider == 'brave'
assert len(ws) == 1 and isinstance(ws[0], tools.AttrDict) and ws[0].title == 'T'
assert ws[0].url == 'https://example.com' and ws[0].snippet == 'S' and ws[0].published == ''
assert str(ws) == 'cached text\n[cached]'
bg = tools.background('list')
assert type(bg).__name__ == 'BackgroundResult' and bg.action == 'list'
assert isinstance(bg.jobs, list) and isinstance(bg.timers, list)
assert callable(bg.items) and 'jobs' in bg and 'timers' in bg and 'action' in dict(bg.items())
wr = tools.write('written.txt', 'one\ntwo\n')
assert type(wr).__name__ == 'WriteResult'
assert wr.path.endswith('written.txt') and wr.lines == 2 and len(wr.tag) == 4
assert tools.read('written.txt').content == 'one\ntwo' and len(str(wr)) > 0
assert tools._hydrate('spawn', 'plain', None) == 'plain'
print('collections ok')
"##;
        let out = run(tb, &json!({"code": script})).await.unwrap();
        assert!(out.contains("collections ok"), "got: {out}");

        let base = serve_json_sequence(vec![
            r#"{"id":"ses_1","role":"reviewer","tier":"high"}"#,
            r#"{"id":"ses_1","status":"steered"}"#,
            r#"{"id":"ses_1","status":"stopped"}"#,
            r#"{"id":"ses_1","status":"done","reports":[{"role":"reviewer","report":"ok"}]}"#,
        ]);
        let config = ToolConfig {
            session_url: Some(base),
            ..ToolConfig::new(dir.path(), spill.path().join("spill"))
        };
        let subagents = Arc::new(Toolbox::new(config).unwrap());
        let script = r##"
import tools
sp = tools.spawn(role='reviewer', text='check', title='review')
assert isinstance(sp, tools.AttrDict) and sp.id == 'ses_1' and sp.role == 'reviewer' and sp.tier == 'high'
st = tools.steer(id='ses_1', text='more')
assert isinstance(st, tools.AttrDict) and st.id == 'ses_1' and st.status == 'steered'
so = tools.stop(id='ses_1')
assert isinstance(so, tools.AttrDict) and so.id == 'ses_1' and so.status == 'stopped'
rs = tools.result(id='ses_1')
assert isinstance(rs, tools.AttrDict) and rs.id == 'ses_1' and rs.status == 'done'
assert isinstance(rs.reports, list) and isinstance(rs.reports[0], tools.AttrDict)
assert rs.reports[0].role == 'reviewer' and rs.reports[0].report == 'ok'
print('subagents ok')
"##;
        let out = run(subagents, &json!({"code": script})).await.unwrap();
        assert!(out.contains("subagents ok"), "got: {out}");
    }

    #[tokio::test]
    async fn python_map_parallel_and_in_parallel_guards_follow_contract() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("note.txt"), "alpha beta\n").unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let script = r##"
import tools
from tools import ToolError
def expect(fn, kind):
    try:
        fn()
    except kind:
        return
    raise AssertionError('expected ' + kind.__name__)
assert tools.map(lambda x: x * 2, [1, 2, 3]) == [2, 4, 6]
assert tools.map(lambda x: x, []) == [] and tools.parallel([]) == []
assert tools.map(lambda x: x, [1, 2], max_workers=0) == [1, 2]
assert tools.map(lambda x: x, [1, 2], max_workers=17) == [1, 2]
assert tools.parallel([('read', {'path': 'note.txt'})], max_workers=0)[0].kind == 'file'
def flaky(i):
    if i == 1:
        raise ToolError('boom')
    return i
expect(lambda: tools.map(flaky, [0, 1, 2]), ToolError)
res = tools.map(flaky, [0, 1, 2], strict=False)
assert res[0] == 0 and res[2] == 2 and isinstance(res[1], ToolError)
def boom():
    raise ToolError('boom')
expect(lambda: tools.parallel([boom], strict=True), ToolError)
res = tools.parallel([boom, lambda: 7], strict=False)
assert isinstance(res[0], ToolError) and res[1] == 7
for strict in (True, False):
    expect(lambda strict=strict: tools.map(lambda item: item['missing'], [{}], strict=strict), KeyError)
    expect(lambda strict=strict: tools.map(lambda item: len(item), [5], strict=strict), TypeError)
    expect(lambda strict=strict: tools.parallel([lambda: 1 / 0], strict=strict), ZeroDivisionError)
    expect(lambda strict=strict: tools.parallel([lambda: {}['missing']], strict=strict), KeyError)
pair = tools.parallel([('read', {'path': 'note.txt'}), lambda: tools.read('note.txt')])
assert len(pair) == 2 and pair[0].kind == 'file' and str(pair[0]) == str(pair[1])
tag = tools.read('note.txt').tag
edit_dsl = '[note.txt#%s]\nPUT 1.=1:\n+alpha beta\n' % tag
res = tools.parallel([('write', {'path': 'out.txt', 'content': 'x'})], strict=False)
assert isinstance(res[0], ToolError) and 'refused' in str(res[0])
res = tools.parallel([('edit', {'input': edit_dsl})], strict=False)
assert isinstance(res[0], ToolError) and 'refused' in str(res[0])
res = tools.parallel([('doc_create', {'template': 'guide', 'slug': 'parallel-guide'})], strict=False)
assert isinstance(res[0], ToolError) and 'refused' in str(res[0])
res = tools.parallel([lambda: tools.write('out2.txt', 'x'), lambda: tools.edit(edit_dsl)], strict=False)
assert len(res) == 2 and all(isinstance(item, ToolError) and 'refused' in str(item) for item in res)
expect(lambda: tools.parallel([lambda: tools.write('out3.txt', 'x')], strict=True), ToolError)
def missing(path):
    try:
        tools.read(path)
    except ToolError:
        return True
    return False
assert missing('out.txt') and missing('out2.txt') and missing('out3.txt')
assert missing('.wick/docs/guides/parallel-guide.md')
assert tools.read('note.txt').content == 'alpha beta'
tools._tls.in_parallel = True
try:
    expect(lambda: tools.write('still.txt', 'x'), ToolError)
    expect(lambda: tools.edit(edit_dsl), ToolError)
    expect(lambda: tools.doc_create('guide', 'parallel-guide'), ToolError)
finally:
    tools._tls.in_parallel = False
assert missing('still.txt') and missing('.wick/docs/guides/parallel-guide.md')
guide = tools.doc_create('guide', 'wrapper-guide')
assert type(guide).__name__ == 'DocCreateResult' and guide.path == '.wick/docs/guides/wrapper-guide.md'
assert guide.template == 'guide' and guide.local is False and guide.warnings == [] and guide.tag
print('parallel ok')
"##;
        let out = run(tb, &json!({"code": script})).await.unwrap();
        assert!(out.contains("parallel ok"), "got: {out}");
    }
    #[test]
    fn head_tail_preview_caps_on_utf8_and_newline_boundaries() {
        let body = format!("HEAD\n{}TAIL\n", "é🙂 line\n".repeat(200));
        let path = "/tmp/session/exec/1.out";
        let notice = format!(
            "\n... [output truncated: {} bytes; full output at {path}; use tools.read({path:?}, offset=..., limit=...)] ...\n",
            body.len()
        );
        let cap = 512;
        let preview = head_tail_preview(&body, &notice, cap);
        assert!(preview.len() <= cap, "{} > {cap}", preview.len());
        assert!(preview.starts_with("HEAD\n"), "{preview:?}");
        assert!(preview.ends_with("TAIL\n"), "{preview:?}");
        assert!(!preview.contains('\u{fffd}'));
        let (head, tail) = preview.split_once(&notice).expect("notice");
        assert!(head.ends_with('\n'), "head not a line: {head:?}");
        assert!(tail.ends_with('\n'), "tail not a line: {tail:?}");
        assert!(
            head.lines()
                .all(|line| line == "HEAD" || line == "é🙂 line"),
            "{head:?}"
        );
        assert!(
            tail.lines()
                .all(|line| line == "é🙂 line" || line == "TAIL"),
            "{tail:?}"
        );
        let tiny = head_tail_preview(&body, &notice, 40);
        assert!(tiny.len() <= 40);
        assert!(std::str::from_utf8(tiny.as_bytes()).is_ok());
        let single = "é".repeat(1000);
        let line = head_tail_preview(&single, &notice, 512);
        assert!(line.len() <= 512);
        assert!(line.starts_with('é') && line.ends_with('é'));
        assert!(line.contains("output truncated:"));
    }

    #[test]
    fn format_output_at_cap_passes_through_without_spill() {
        let dir = tempfile::tempdir().unwrap();
        let exec_dir = dir.path().join("exec");
        let expected = "out\nerr\n[saved exec #12]";
        let text = format_output(
            "out\n",
            "err",
            ExecOutcome::Exit(0),
            12,
            None,
            None,
            OutputLimit {
                exec_dir: &exec_dir,
                cap: expected.len(),
            },
        );
        assert_eq!(text, expected);
        assert!(!exec_dir.join("12.out").exists());
    }

    #[test]
    fn format_output_spills_over_cap_and_caps_at_eight_mib() {
        let dir = tempfile::tempdir().unwrap();
        let exec_dir = dir.path().join("exec");
        fs::create_dir_all(&exec_dir).unwrap();
        let body = format!("HEAD\n{}\nTAIL\n", "é🙂 line\n".repeat(200));
        let cap = 512;
        let text = format_output(
            &body,
            "",
            ExecOutcome::Exit(0),
            3,
            None,
            None,
            OutputLimit {
                exec_dir: &exec_dir,
                cap,
            },
        );
        let preview = text.strip_suffix("[saved exec #3]").expect("tag");
        assert!(preview.len() <= cap, "{} > {cap}", preview.len());
        assert!(preview.starts_with("HEAD\n"));
        assert!(preview.ends_with("TAIL\n"));
        let path = exec_dir.join("3.out");
        assert_eq!(fs::read_to_string(&path).unwrap(), body);
        assert!(
            preview.contains(&format!(
                "[output truncated: {} bytes; full output at {}; use tools.read({:?}, offset=..., limit=...)]",
                body.len(),
                path.display(),
                path,
            )),
            "{preview}"
        );

        let exec_big = dir.path().join("exec-big");
        fs::create_dir_all(&exec_big).unwrap();
        let big = format!("HEAD\n{}\nTAIL\n", "é".repeat(MAX_SPILL_BYTES / 2 + 64));
        assert!(big.len() > MAX_SPILL_BYTES);
        let text = format_output(
            &big,
            "",
            ExecOutcome::Exit(0),
            4,
            None,
            None,
            OutputLimit {
                exec_dir: &exec_big,
                cap: 1024,
            },
        );
        assert!(text.starts_with("HEAD\n"));
        assert!(
            text.ends_with("\nTAIL\n[saved exec #4]"),
            "{:?}",
            &text[text.len().saturating_sub(80)..]
        );
        let preview = text.strip_suffix("[saved exec #4]").unwrap();
        assert!(preview.len() <= 1024, "{}", preview.len());
        assert!(preview.contains("output truncated:"));
        let spilled = fs::read(exec_big.join("4.out")).unwrap();
        assert!(spilled.len() <= MAX_SPILL_BYTES, "{}", spilled.len());
        let spilled = std::str::from_utf8(&spilled).expect("valid UTF-8 spill");
        assert!(spilled.starts_with("HEAD\n"));
        assert!(
            spilled.contains("spill truncated at 8 MiB"),
            "{:?}",
            &spilled[spilled.len().saturating_sub(80)..]
        );
        assert!(!spilled.contains('\u{fffd}'));
    }

    #[tokio::test]
    async fn execute_output_at_cap_spills_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let config = ToolConfig {
            max_execute_output_bytes: 512,
            ..ToolConfig::new(dir.path(), spill.path().join("spill"))
        };
        let tb = Arc::new(Toolbox::new(config).unwrap());
        let script = "import sys\nprint('small')\nprint('err', file=sys.stderr)\n";
        let out = run(tb, &json!({"code": script})).await.unwrap();
        assert_eq!(out, "small\nerr\n[saved exec #1]");
        assert!(!spill.path().join("exec/1.out").exists());
    }

    #[tokio::test]
    async fn execute_spills_oversized_output_and_reads_it_back() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let config = ToolConfig {
            max_execute_output_bytes: 512,
            ..ToolConfig::new(dir.path(), spill.path().join("spill"))
        };
        let tb = Arc::new(Toolbox::new(config).unwrap());
        let script = r##"
import sys
print('HEAD_START')
print('é🙂' * 400)
print('OUT_MIDDLE')
print('ERR_START', file=sys.stderr)
print('🙂' * 300, file=sys.stderr)
print('TAIL_END', file=sys.stderr)
"##;
        let out = run(Arc::clone(&tb), &json!({"code": script}))
            .await
            .unwrap();
        let path = spill.path().join("exec/1.out");
        let spilled = fs::read_to_string(&path).unwrap();
        assert!(spilled.starts_with("HEAD_START\n"));
        assert!(spilled.contains("OUT_MIDDLE") && spilled.contains("ERR_START"));
        assert!(spilled.ends_with("TAIL_END\n"));
        assert!(spilled.len() > 512);
        assert!(
            out.contains(&format!(
                "[output truncated: {} bytes; full output at {}",
                spilled.len(),
                path.display()
            )),
            "{out}"
        );
        assert!(
            out.contains("HEAD_START") && out.contains("TAIL_END"),
            "{out}"
        );
        let read_back = format!(
            "import tools\nv = tools.read({})\nassert v.content.startswith('HEAD_START')\nassert 'OUT_MIDDLE' in v.content and 'TAIL_END' in v.content\nprint('readback ok')\n",
            json!(path.to_string_lossy())
        );
        let out = run(tb, &json!({"code": read_back})).await.unwrap();
        assert!(out.contains("readback ok"), "{out}");
    }

    #[tokio::test]
    async fn default_execute_output_cap_is_16_kib_and_spills_within_it() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let config = ToolConfig::new(dir.path(), spill.path().join("spill"));
        assert_eq!(config.max_execute_output_bytes, 16 * 1024);
        let tb = Arc::new(Toolbox::new(config).unwrap());
        let script = "noise = 'x' * 20000\nprint('HEAD_START')\nprint(noise)\nprint('TAIL_END')\n";
        let out = run(tb, &json!({"code": script})).await.unwrap();
        let path = spill.path().join("exec/1.out");
        assert!(path.exists(), "{out}");
        assert!(out.len() <= 16 * 1024, "{} > 16384", out.len());
        assert!(out.contains("[vars: noise:str(20000)]"), "{out}");
        assert!(out.contains("[saved exec #1]"), "{out}");
        assert!(
            out.contains("output truncated:") && out.contains("tools.read("),
            "{out}"
        );
    }

    #[tokio::test]
    async fn execute_exception_after_large_stdout_keeps_exception_footer_and_pointer() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = Arc::new(
            Toolbox::new(ToolConfig::new(dir.path(), spill.path().join("spill"))).unwrap(),
        );
        let script = "print('x' * 40000)\nraise RuntimeError('unique_boom_marker')\n";
        let out = run(tb, &json!({"code": script})).await.unwrap();
        let path = spill.path().join("exec/1.out");
        let spilled = fs::read_to_string(&path).unwrap();
        assert!(spilled.len() >= 40000);
        assert!(spilled.contains("RuntimeError: unique_boom_marker"));
        assert!(out.len() <= 16 * 1024, "{} > 16384", out.len());
        assert!(out.contains("RuntimeError: unique_boom_marker"), "{out}");
        assert!(out.contains("[exit status 1; saved exec #1]"), "{out}");
        assert!(
            out.contains("output truncated:") && out.contains("tools.read("),
            "{out}"
        );
    }

    #[test]
    fn format_output_keeps_stderr_exception_when_final_line_exceeds_tail_budget() {
        let dir = tempfile::tempdir().unwrap();
        let exec_dir = dir.path().join("exec");
        let stdout = "out\n".repeat(2000);
        let stderr = format!(
            "exec #5 line 2 in run: raise RuntimeError(...)\nRuntimeError: unique_boom_marker {}\n",
            "x".repeat(400)
        );
        let text = format_output(
            &stdout,
            &stderr,
            ExecOutcome::Exit(1),
            5,
            None,
            None,
            OutputLimit {
                exec_dir: &exec_dir,
                cap: 512,
            },
        );
        assert!(text.len() <= 512, "{} > 512", text.len());
        assert!(text.contains("RuntimeError: unique_boom_marker"), "{text}");
        assert!(text.ends_with("[exit status 1; saved exec #5]"), "{text}");
        assert!(text.contains("tools.read("), "{text}");
    }

    #[test]
    fn format_output_spills_when_footer_pushes_past_cap() {
        let dir = tempfile::tempdir().unwrap();
        let exec_dir = dir.path().join("exec");
        let stdout = "a".repeat(250);
        let text = format_output(
            &stdout,
            "",
            ExecOutcome::Exit(0),
            1,
            None,
            None,
            OutputLimit {
                exec_dir: &exec_dir,
                cap: 256,
            },
        );
        let path = exec_dir.join("1.out");
        assert!(path.exists(), "{text}");
        assert!(text.len() <= 256, "{} > 256", text.len());
        assert!(
            text.contains("output truncated:") && text.contains("tools.read("),
            "{text}"
        );
        assert!(text.ends_with("[saved exec #1]"), "{text}");
    }

    #[test]
    fn format_output_stderr_only_uses_full_body_budget_for_tail() {
        let dir = tempfile::tempdir().unwrap();
        let exec_dir = dir.path().join("exec");
        let stderr = format!(
            "{}\nEARLY_STDERR_MARKER\n{}\nRuntimeError: unique_boom\n",
            "a".repeat(300),
            "b".repeat(200)
        );
        let text = format_output(
            "",
            &stderr,
            ExecOutcome::Exit(1),
            5,
            None,
            None,
            OutputLimit {
                exec_dir: &exec_dir,
                cap: 512,
            },
        );
        assert!(text.len() <= 512, "{} > 512", text.len());
        assert!(text.contains("EARLY_STDERR_MARKER"), "{text}");
        assert!(text.contains("RuntimeError: unique_boom"), "{text}");
        assert!(text.contains("tools.read("), "{text}");
        assert!(text.ends_with("[exit status 1; saved exec #5]"), "{text}");
    }

    #[tokio::test]
    async fn goldfish_reads_its_spilled_execute_output() {
        let session = tempfile::tempdir().unwrap();
        let base = fs::canonicalize(session.path()).unwrap();
        let project = base.join("project");
        fs::create_dir_all(&project).unwrap();
        let config = ToolConfig {
            subagent_role: Some("goldfish".into()),
            max_execute_output_bytes: 512,
            ..ToolConfig::new(&project, base.join("spill"))
        };
        let tb = Arc::new(Toolbox::new(config).unwrap());
        let script = r##"
import sys
print('HEAD_START')
print('é🙂' * 200)
print('OUT_MIDDLE')
print('ERR_START', file=sys.stderr)
print('🙂' * 200, file=sys.stderr)
print('TAIL_END', file=sys.stderr)
"##;
        let out = run(Arc::clone(&tb), &json!({"code": script}))
            .await
            .unwrap();
        let path = base.join("exec/1.out");
        assert!(path.exists(), "{out}");
        assert!(out.contains("output truncated:"), "{out}");
        assert!(
            out.contains("HEAD_START") && out.contains("TAIL_END"),
            "{out}"
        );
        let read_back = format!(
            "import tools\nv = tools.read({})\nassert v.content.startswith('HEAD_START')\nassert 'OUT_MIDDLE' in v.content and 'TAIL_END' in v.content\nprint('goldfish readback ok')\n",
            json!(path.to_string_lossy())
        );
        let out = run(tb, &json!({"code": read_back})).await.unwrap();
        assert!(out.contains("goldfish readback ok"), "{out}");
    }

    #[tokio::test]
    async fn python_to_toon_formats_compact_and_safe() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let script = r##"
import json, tools
rows = [
    {"path": "a.txt", "line": 1, "text": "alpha"},
    {"path": "b.txt", "line": 2, "text": "beta"},
]
toon = tools.to_toon(rows)
assert toon == "[2]{path,line,text}:\n  a.txt,1,alpha\n  b.txt,2,beta", toon
raw = json.dumps(rows)
assert len(toon) < len(raw) and len(toon.encode()) < len(raw.encode()), (len(toon), len(raw))
nested = {"title": "x", "meta": {"count": 2, "ok": True, "flag": None}, "tags": ["a", "b"], "empty_map": {}, "empty_list": []}
assert tools.to_toon(nested) == "title: x\nmeta:\n  count: 2\n  ok: true\n  flag: null\ntags: [a, b]\nempty_map: {}\nempty_list: []", tools.to_toon(nested)
mixed = [1, "two", {"a": 1}, {"b": 2}, [3, 4], None, True]
assert tools.to_toon(mixed) == "- 1\n- two\n- a: 1\n- b: 2\n- [3, 4]\n- null\n- true", tools.to_toon(mixed)
esc = tools.to_toon([
    {"a": "a,b", "b": "line1\nline2", "c": "true", "d": 123},
    {"a": "123", "b": 'say "hi"', "c": "x\\y", "d": "456"},
])
assert esc.startswith("[2]{a,b,c,d}:\n  "), esc
assert '"a,b"' in esc and '"line1\\nline2"' in esc and '"true"' in esc, esc
assert '"123"' in esc and '"say \\"hi\\""' in esc and '"x\\\\y"' in esc, esc
assert ',"456"' in esc and esc.count("\n") == 2, esc
assert tools.to_toon([]) == "[]" and tools.to_toon({}) == "{}"
assert tools.to_toon(None) == "null" and tools.to_toon(True) == "true" and tools.to_toon(False) == "false"
assert tools.to_toon(5) == "5" and tools.to_toon(1.5) == "1.5"
assert tools.to_toon("plain") == "plain"
assert tools.to_toon("true") == '"true"' and tools.to_toon("42") == '"42"' and tools.to_toon("  pad") == '"  pad"'
assert tools.to_toon("a,b") == "a,b" and tools.to_toon({"s": "a,b"}) == "s: a,b"
assert tools.to_toon([{"s": "a,b"}]) == '[1]{s}:\n  "a,b"'
assert tools.to_toon([{"a,b": 1}, {"a,b": 2}]) == "- a,b: 1\n- a,b: 2"
assert tools.to_toon([{"a{b": 1}, {"a{b": 2}]) == "- a{b: 1\n- a{b: 2"
assert tools.to_toon([{"a}b": 1}, {"a}b": 2}]) == "- a}b: 1\n- a}b: 2"
class StrFail:
    def __str__(self): raise RuntimeError("no str")
    def __repr__(self): return "<repr-ok>"
assert "repr-ok" in tools.to_toon({"obj": StrFail()})
class BothFail:
    def __str__(self): raise RuntimeError("no str")
    def __repr__(self): raise RuntimeError("no repr")
assert "BothFail" in tools.to_toon(BothFail())
assert tools.to_toon({"raw": b"hi"}).startswith("raw: ")
cyc = {}
cyc["self"] = cyc
assert "self: {...}" in tools.to_toon(cyc)
lst = []
lst.append(lst)
assert tools.to_toon(lst) == "- [...]"
assert isinstance(tools.to_toon({"a": {"b": cyc}}), str)
print("toon ok")
"##;
        let out = run(tb, &json!({"code": script})).await.unwrap();
        assert!(out.contains("toon ok"), "got: {out}");
    }

    #[tokio::test]
    async fn python_wrapper_reprs_and_slices_use_compact_rendering() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("note.txt"),
            "alpha one\nalpha two\nalpha three\n",
        )
        .unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let script = r##"
import tools
v = tools.read('note.txt')
rv = repr(v)
assert rv.startswith('FileView(') and 'note.txt#' in rv and v.tag in rv, rv
assert 'lines 1-3/3' in rv and '\n' not in rv, rv
plain = tools.read('note.txt', plain=True)
assert repr(plain).startswith('FileView(') and '\n' not in repr(plain), repr(plain)
dv = tools.read('.')
assert repr(dv) == 'FileView(%s, %d entries)' % (dv.path, len(dv.entries)) and '\n' not in repr(dv), repr(dv)
g = tools.grep('alpha')
assert type(g).__name__ == 'GrepResult' and len(g) >= 2, len(g)
s = g[:2]
assert type(s).__name__ == 'GrepResult' and s.matches is s and len(s) == 2 and s._text is None
assert s.tags == g.tags and s.files == g.files and s.truncated == g.truncated
assert str(s).startswith('[2]{'), str(s)
assert repr(s) == str(s) and "{'path':" not in str(s), str(s)
assert 'path' in str(s) and 'note.txt' in str(s)
empty = g[:0]
assert type(empty).__name__ == 'GrepResult' and len(empty) == 0 and empty._text is None, type(empty)
assert empty.tags == g.tags and empty.files == g.files and empty.truncated == g.truncated
assert str(empty) == '[]' and repr(empty) == '[]', (str(empty), repr(empty))
assert repr(g[0]).startswith('path: ') and "{'path':" not in repr(g[0]), repr(g[0])
assert repr(g[0]) == str(g[0])
f = tools.find('alpha', path='.')
assert type(f).__name__ == 'FindResult' and len(f) >= 1
fslice = f[:1]
assert type(fslice).__name__ == 'FindResult' and fslice.hits is fslice and len(fslice) == 1 and fslice._text is None
assert fslice.mode == f.mode and fslice.paths == f.paths and fslice.graph == f.graph
assert str(fslice).startswith('[1]{') and repr(fslice) == str(fslice) and "{'path':" not in str(fslice), str(fslice)
ws = tools._hydrate('websearch', 'cached', {'items': [{'title': 'T', 'url': 'https://example.com', 'snippet': 'S', 'published': ''}], 'provider': 'brave'})
w = ws[:1]
assert type(w).__name__ == 'WebSearchResult' and w.items is w and w._text is None and w.provider == 'brave'
assert str(w).startswith('[1]{') and repr(w) == str(w) and "{'title':" not in str(w), str(w)
sk = tools._hydrate('skill_search', 'text', {'matches': [{'name': 'demo', 'module': 'm', 'description': 'd', 'path': 'p', 'uri': 'u'}]})
ss = sk[:1]
assert type(ss).__name__ == 'SkillSearchResult' and ss.matches is ss and ss._text is None
assert str(ss).startswith('[1]{') and repr(ss) == str(ss) and "{'name':" not in str(ss), str(ss)
r = tools.bash('printf out', raw=True)
assert repr(r) == str(r) and "{'code':" not in repr(r)
wr = tools.write('written.txt', 'one\ntwo\n')
assert type(wr).__name__ == 'WriteResult' and repr(wr) == str(wr) and "{'path':" not in repr(wr)
er = v.edit([(2, 'ALPHA TWO')])
assert type(er).__name__ == 'EditResult' and repr(er) == str(er) and "{'files':" not in repr(er)
bg = tools.background('list')
assert type(bg).__name__ == 'BackgroundResult' and repr(bg) == str(bg) and "{'action':" not in repr(bg)
attr = tools._new_dict(tools.AttrDict, {'a': 1, 'b': 'x'}, None)
assert str(attr) == 'a: 1\nb: x' and repr(attr) == str(attr)
print('reprs ok')
"##;
        let out = run(tb, &json!({"code": script})).await.unwrap();
        assert!(out.contains("reprs ok"), "got: {out}");
    }

    #[tokio::test]
    async fn auto_return_renders_file_views_and_structured_lists_without_escaping() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("note.txt"), "one\ntwo\n").unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());

        let view = run(
            Arc::clone(&tb),
            &json!({"code": "import tools\ntools.read('note.txt')"}),
        )
        .await
        .unwrap();
        assert!(
            view.contains("note.txt#") && view.contains("(lines 1-2)"),
            "{view}"
        );
        assert!(
            view.contains("1\u{2192}one") && view.contains("2\u{2192}two"),
            "{view}"
        );
        assert!(!view.contains("\\n"), "{view}");

        let toon = run(
            Arc::clone(&tb),
            &json!({"code": "[{'a': 1, 'b': 'x'}, {'a': 2, 'b': 'y'}]"}),
        )
        .await
        .unwrap();
        assert!(toon.contains("[2]{a,b}:"), "{toon}");
        assert!(toon.contains("\n  1,x\n  2,y"), "{toon}");
        assert!(!toon.contains("{'a':"), "{toon}");

        let flat = run(Arc::clone(&tb), &json!({"code": "[1, 'two']"}))
            .await
            .unwrap();
        assert!(flat.contains("[1, 'two']"), "{flat}");
    }

    #[tokio::test]
    async fn external_mcp_json_hydrates_to_typed_wrappers_and_plain_text_stays_string() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let script = r##"
import tools
obj = tools._hydrate('figcraft.inspect', ' {"name": "frame", "count": 2, "frames": [{"id": 1}]} ', None)
assert isinstance(obj, tools.AttrDict)
assert obj.name == 'frame' and obj['count'] == 2 and obj.frames[0].id == 1
assert str(obj) == 'name: frame\ncount: 2\nframes:\n  [1]{id}:\n    1', str(obj)
assert repr(obj) == str(obj)
items = tools._hydrate('figcraft.list', '[{"name": "a", "n": 1}, {"name": "b", "n": 2}]', None)
assert isinstance(items, tools.ToonList) and items[0].name == 'a' and items[1]['n'] == 2
assert str(items) == '[2]{name,n}:\n  a,1\n  b,2' and repr(items) == str(items), str(items)
part = items[:1]
assert isinstance(part, tools.ToonList) and isinstance(part, list) and len(part) == 1
assert str(part) == '[1]{name,n}:\n  a,1' and repr(part) == str(part), (str(part), repr(part))
assert isinstance(obj.frames, tools.ToonList) and isinstance(obj.frames, list)
frame = obj.frames[:5]
assert isinstance(frame, tools.ToonList) and repr(frame) == '[1]{id}:\n  1', repr(frame)
plain = tools._hydrate('fast.ping', 'ping:{"x":1}', None)
assert type(plain) is str and plain == 'ping:{"x":1}'
bad = tools._hydrate('fast.bad', '{not json', None)
assert type(bad) is str and bad == '{not json'
assert tools._hydrate('fast.empty', '', None) == ''
print(obj)
print('mcp-hydrate-ok')
"##;
        let out = run(tb, &json!({"code": script})).await.unwrap();
        assert!(out.contains("mcp-hydrate-ok"), "got: {out}");
        assert!(
            out.contains("name: frame") && out.contains("frames:"),
            "got: {out}"
        );
        assert!(!out.contains("{'name'"), "got: {out}");
    }
    #[tokio::test]
    async fn none_kwargs_are_stripped_before_bridge_validation() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("notes.txt"), "foo\nbar\n").unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let out = run(
            Arc::clone(&tb),
            &json!({
                "code": "import tools\ng = tools.grep(pattern='foo', path=None, glob=None)\nprint(type(g).__name__, len(g), g.matches[0].path)"
            }),
        )
        .await
        .unwrap();
        assert!(out.contains("GrepResult 1 notes.txt"), "got: {out}");
    }

    #[tokio::test]
    async fn shadowed_tools_is_restored_on_the_next_turn_with_a_note() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), "hello\n").unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let shadow = run(
            Arc::clone(&tb),
            &json!({"code": "tools = 123\nprint(tools)"}),
        )
        .await
        .unwrap();
        assert!(shadow.contains("123"), "{shadow}");
        let out = run(
            Arc::clone(&tb),
            &json!({"code": "line = tools.read('a.txt').lines[0]\nprint(line)"}),
        )
        .await
        .unwrap();
        assert!(out.contains("hello"), "got: {out}");
        assert_eq!(
            out.matches("[note: restored shadowed tools module]")
                .count(),
            1,
            "got: {out}"
        );
        let quiet = run(Arc::clone(&tb), &json!({"code": "print('again')"}))
            .await
            .unwrap();
        assert!(!quiet.contains("restored shadowed tools module"), "{quiet}");
    }

    #[tokio::test]
    async fn repl_restart_is_announced_after_timeout_and_crash_but_not_first_call_or_reset() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let first = run(Arc::clone(&tb), &json!({"code": "x = 7\nprint('first')"}))
            .await
            .unwrap();
        assert!(!first.contains("[repl restarted:"), "{first}");
        let reset = run(
            Arc::clone(&tb),
            &json!({"reset": true, "code": "print('after reset')"}),
        )
        .await
        .unwrap();
        assert!(reset.starts_with("[repl reset]\n"), "{reset}");
        assert!(!reset.contains("[repl restarted:"), "{reset}");
        run(Arc::clone(&tb), &json!({"code": "y = 8"}))
            .await
            .unwrap();
        let slow = run(
            Arc::clone(&tb),
            &json!({"code": "import time\ntime.sleep(30)", "timeout": 1}),
        )
        .await
        .unwrap();
        assert!(slow.contains("[timed out after 1s"), "{slow}");
        let after_timeout = run(
            Arc::clone(&tb),
            &json!({"code": "print('x' in globals(), 'y' in globals())"}),
        )
        .await
        .unwrap();
        assert!(
            after_timeout.contains("[repl restarted: prior variables cleared]"),
            "{after_timeout}"
        );
        assert!(after_timeout.contains("False False"), "{after_timeout}");
        let crash = run(Arc::clone(&tb), &json!({"code": "import os\nos._exit(1)"}))
            .await
            .unwrap();
        assert!(crash.contains("[exit status -1"), "{crash}");
        let after_crash = run(Arc::clone(&tb), &json!({"code": "print('back')"}))
            .await
            .unwrap();
        assert!(
            after_crash.contains("[repl restarted: prior variables cleared]"),
            "{after_crash}"
        );
        assert!(after_crash.contains("back"), "{after_crash}");
    }

    #[tokio::test]
    async fn python_exec_files_share_repl_globals_and_named_scripts_stay_scoped() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let first = run(
            Arc::clone(&tb),
            &json!({"code": "base = 40\nargs = 'outer-args'\nresult = 'outer-result'"}),
        )
        .await
        .unwrap();
        assert!(!first.contains("exit status 1"), "{first}");
        let script = r#"import tools
p = tools.exec_path(1)
open(p, 'w').write('result = base + 2\n')
print('exec', tools.run(p))
print('restored', args, result)
tools.save('double_x', 'result = args["x"] * 2', 'double x')
print('named', tools.run('double_x', x=21))
print('after', args, result)
"#;
        let out = run(Arc::clone(&tb), &json!({"code": script}))
            .await
            .unwrap();
        for needle in [
            "exec 42",
            "restored outer-args outer-result",
            "named 42",
            "after outer-args outer-result",
        ] {
            assert!(out.contains(needle), "missing {needle}: {out}");
        }
    }

    #[tokio::test]
    async fn wrapper_attribute_errors_list_available_names() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("notes.txt"), "alpha\nbeta\n").unwrap();
        let tb = basic_toolbox(dir.path(), spill.path());
        let script = r#"import tools
checks = []
def check(obj, cls, *names):
    try:
        getattr(obj, "definitely_missing")
    except AttributeError as e:
        text = str(e)
        assert cls in text, text
        assert "definitely_missing" in text, text
        for name in names:
            assert name in text, (cls, name, text)
        checks.append(cls)
    else:
        raise AssertionError(cls + " did not raise")
v = tools.read("notes.txt")
check(v, "FileView", "path", "tag", "content", "lines", "offset", "end_line", "total_lines", "truncated", "plain", "entries", "mime", "edit")
check(tools.grep("alpha"), "GrepResult", "matches", "files", "tags", "truncated")
check(tools.find("alpha", path="."), "FindResult", "mode", "hits", "paths", "graph")
check(tools.bash("printf hi"), "BashResult", "output", "check", "code", "stdout")
ws = tools._hydrate("websearch", "cached", {"items": [], "provider": "brave"})
check(ws, "WebSearchResult", "items", "provider")
ss = tools._hydrate("skill_search", "cached", {"matches": []})
check(ss, "SkillSearchResult", "matches")
d = tools.AttrDict({"alpha": 1, "beta": 2})
check(d, "AttrDict", "alpha", "beta")
plain = tools.read("notes.txt", plain=True)
assert isinstance(plain.plain, bool) and plain.plain is True
print("attr-ok", len(checks))
"#;
        let out = run(Arc::clone(&tb), &json!({"code": script}))
            .await
            .unwrap();
        assert!(out.contains("attr-ok 7"), "got: {out}");
    }
    #[tokio::test]
    async fn bridge_descriptions_use_prompt_overrides_and_pin_per_session() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let prompts_dir = tempfile::tempdir().unwrap();
        let read_file = prompts_dir.path().join("tool.read.description.md");
        fs::write(&read_file, "Custom read").unwrap();
        fs::write(prompts_dir.path().join("tool.write.description.md"), "  \n").unwrap();
        let mut config = ToolConfig::new(dir.path(), spill.path().join("spill"));
        config.prompts_dir = Some(prompts_dir.path().to_path_buf());
        let tb = Arc::new(Toolbox::new(config).unwrap());
        let prompts_path = tb.prompts_dir().map(Path::to_path_buf);
        let descriptions =
            prompts::tool_descriptions(&prompts::PromptStore::new(prompts_dir.path()));
        let default_write = descriptions["write"].clone();
        let (state, _) = BridgeState::create(
            tb.spill_dir(),
            prompts_path.clone(),
            tb.description_cache(),
            "print(1)",
            false,
        )
        .unwrap();
        assert_eq!(
            state.op_describe(&json!({"name": "read"})),
            Ok("Custom read".to_string())
        );
        assert_eq!(
            state.op_describe(&json!({"name": "write"})),
            Ok(default_write.clone())
        );
        fs::write(&read_file, "Changed read").unwrap();
        assert_eq!(
            state.op_describe(&json!({"name": "read"})),
            Ok("Custom read".to_string())
        );
        let (fresh, _) = BridgeState::create(
            tb.spill_dir(),
            prompts_path,
            tb.description_cache(),
            "print(1)",
            false,
        )
        .unwrap();
        assert_eq!(
            fresh.op_describe(&json!({"name": "read"})),
            Ok("Custom read".to_string())
        );
        let (plain, _) = BridgeState::create(
            tb.spill_dir(),
            None,
            Arc::new(DescriptionCache::new()),
            "print(1)",
            false,
        )
        .unwrap();
        assert_eq!(
            plain.op_describe(&json!({"name": "write"})),
            Ok(default_write)
        );
        assert!(state.op_describe(&json!({"name": "missing"})).is_err());
        assert!(state.op_describe(&json!({"name": "policy"})).is_err());
        for name in ["read", "write", "execute", "submit"] {
            assert_eq!(
                state.op_describe(&json!({"name": name})),
                Ok(descriptions[name].clone()),
                "{name}"
            );
        }
    }

    #[tokio::test]
    async fn execute_bridge_descriptions_pin_an_override_for_the_session() {
        let dir = tempfile::tempdir().unwrap();
        let spill = tempfile::tempdir().unwrap();
        let prompts_dir = tempfile::tempdir().unwrap();
        let read_file = prompts_dir.path().join("tool.read.description.md");
        fs::write(&read_file, "Custom read").unwrap();
        let mut config = ToolConfig::new(dir.path(), spill.path().join("spill"));
        config.prompts_dir = Some(prompts_dir.path().to_path_buf());
        let tb = Arc::new(Toolbox::new(config.clone()).unwrap());
        let script = json!({"code": "import tools\nprint(tools.help('read'))"});
        let first = run(Arc::clone(&tb), &script).await.unwrap();
        assert!(first.contains("Custom read"), "{first}");
        fs::write(&read_file, "Changed read").unwrap();
        let second = run(Arc::clone(&tb), &script).await.unwrap();
        assert!(second.contains("Custom read"), "{second}");
        let fresh = Arc::new(Toolbox::new(config).unwrap());
        let next_session = run(fresh, &script).await.unwrap();
        assert!(next_session.contains("Changed read"), "{next_session}");
    }
}
