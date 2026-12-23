use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation,
    ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData as McpError, RoleServer, ServerHandler, ServiceExt};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::Toolbox;

pub struct McpServer {
    toolbox: Arc<Toolbox>,
    descriptions: Arc<HashMap<String, String>>,
    capture_seq: Arc<AtomicU64>,
}

impl Clone for McpServer {
    fn clone(&self) -> Self {
        Self {
            toolbox: Arc::clone(&self.toolbox),
            descriptions: Arc::clone(&self.descriptions),
            capture_seq: Arc::clone(&self.capture_seq),
        }
    }
}

impl McpServer {
    pub fn new(toolbox: Arc<Toolbox>) -> Self {
        Self {
            toolbox,
            descriptions: Arc::new(default_descriptions()),
            capture_seq: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Tool descriptions from the daemon's Prompt Store (user overrides included), keyed by
    /// tool name: the web UI edits `tool.<name>.description` and this is where it lands.
    pub fn with_descriptions(mut self, descriptions: HashMap<String, String>) -> Self {
        self.descriptions = Arc::new(descriptions);
        self
    }

    pub fn tools(&self) -> Vec<Tool> {
        wick_core::toolset::mcp()
            .filter(|entry| self.toolbox.tool_available(entry.name))
            .filter_map(|entry| {
                let mut description = self
                    .descriptions
                    .get(entry.name)
                    .cloned()
                    .unwrap_or_default();
                if entry.name == "execute" {
                    description.push_str(&self.execute_stubs());
                }
                let schema = wick_core::toolset::schema_json(entry.name)?
                    .as_object()?
                    .clone();
                Some(Tool::new(entry.name, description, Arc::new(schema)))
            })
            .collect()
    }

    fn execute_stubs(&self) -> String {
        let stubs: Vec<String> = wick_core::toolset::bridge()
            .filter(|entry| self.toolbox.tool_available(entry.name))
            .map(|entry| {
                format!(
                    "{}{} -> {}",
                    if entry.name == "bash" { "tools." } else { "" },
                    entry.python_signature(),
                    entry.returns
                )
            })
            .collect();
        let mut out = format!(
            "\n\nExecute-only mode: workspace tools run inside a script as tools.<name>(...); tools.help('<name>') prints one tool's full description. Native proxy tools (compress, decompress, search_context, acp_status) and submit (when declared) are called directly, never via tools.<name>. Stubs: {}",
            stubs.join(";")
        );
        if self.toolbox.tool_available("edit") {
            out.push_str("\n- Edits: batch reads, then one `tools.edit(input=...)` or `tools.edit(path=..., tag=..., ops=[(start, end, text)])` / `view.edit(ops)` (updates `.tag`); never inside `tools.parallel`/`tools.map` (nor `tools.write`).");
        } else if self.toolbox.tool_available("write") {
            out.push_str(
                "\n- Writes: `tools.write` is refused inside `tools.parallel`/`tools.map`.",
            );
        }
        if self.toolbox.tool_available("bash") {
            out.push_str("\n- Shell: `BashResult` (`.code/.ok/.stdout/.stderr/.output/.check(allow_truncated=False)`); `tools.sh(cmd, timeout=None, raw=False, allow_truncated=False)` returns stdout and raises `tools.ToolError` on failure/truncation (`raw=True` skips rtk).");
            if self.toolbox.is_scout() {
                out.push_str(" Note: bash is read-only; filter/sort/process in Python rather than shell redirects or writes.");
            }
        }
        if self.toolbox.tool_available("spawn") {
            out.push_str("\n- Subagents: `tools.spawn`/`steer`/`stop`/`result` are first-class functions returning `AttrDict`.");
        }
        out
    }

    pub async fn call(&self, name: &str, arguments: Option<Map<String, Value>>) -> CallToolResult {
        let args = arguments.map_or_else(|| json!({}), Value::Object);
        if let Some(entry) = wick_core::toolset::get(name) {
            let message = match entry.surface {
                wick_core::toolset::Surface::Mcp => None,
                wick_core::toolset::Surface::Bridge => Some(format!(
                    "{name} is not a standalone MCP tool; call tools.{name}(...) inside execute"
                )),
                wick_core::toolset::Surface::Proxy => Some(format!(
                    "{name} is a proxy tool; call it directly rather than through the tools MCP server"
                )),
                wick_core::toolset::Surface::Internal => Some(format!("unknown tool: {name}")),
            };
            if let Some(message) = message {
                return CallToolResult::error(vec![ContentBlock::text(message)]);
            }
        }
        match self.toolbox.call_parts(name, &args).await {
            Ok((text, images)) => {
                let failed = name == "execute" && crate::execute::output_indicates_failure(&text);
                self.record_captured_output(name, &args, &text);
                let mut blocks = vec![ContentBlock::text(text)];
                blocks.extend(
                    images
                        .into_iter()
                        .map(|(mime, data)| ContentBlock::image(data, mime)),
                );
                if failed {
                    CallToolResult::error(blocks)
                } else {
                    CallToolResult::success(blocks)
                }
            }
            Err(error) => {
                let msg = error.to_string();
                self.record_captured_output(name, &args, &msg);
                CallToolResult::error(vec![ContentBlock::text(msg)])
            }
        }
    }

    fn record_captured_output(&self, name: &str, args: &Value, output: &str) {
        if !self.toolbox.capture_mcp_output() {
            return;
        }
        let dir = self.toolbox.spill_dir().join("mcp_outputs");
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let millis = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;
        let seq = self.capture_seq.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let stem = format!("{millis:016x}_{pid:08x}_{seq:08x}");
        let tmp = dir.join(format!("{stem}.tmp"));
        let final_path = dir.join(format!("{stem}.json"));
        let capped = truncate_utf8(output, MAX_CAPTURED_BYTES);
        let payload = json!({
            "name": name,
            "args": strip_meta_keys(args),
            "output": capped,
        });
        if let Ok(bytes) = serde_json::to_vec(&payload) {
            if std::fs::write(&tmp, bytes).is_ok() {
                let _ = std::fs::rename(&tmp, &final_path);
            }
        }
    }

    pub async fn serve_stdio(
        self: Arc<Self>,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let service = Box::pin((*self).clone().serve(rmcp::transport::stdio())).await?;
        service.waiting().await?;
        Ok(())
    }
}

impl ServerHandler for McpServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("wick-tools", env!("CARGO_PKG_VERSION")))
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        Ok(ListToolsResult::with_all_items(self.tools()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, McpError> {
        Ok(self.call(&request.name, request.arguments).await.into())
    }
}

fn default_descriptions() -> HashMap<String, String> {
    prompts::PROMPT_IDS
        .iter()
        .filter_map(|id| {
            let name = prompts::tool_name(id)?;
            Some((name.to_string(), prompts::default_text(id).to_string()))
        })
        .collect()
}

const MAX_CAPTURED_BYTES: usize = 256 * 1024;

fn truncate_utf8(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

pub(crate) fn strip_meta_keys(args: &Value) -> Value {
    let Some(obj) = args.as_object() else {
        return args.clone();
    };
    let mut clean = obj.clone();
    clean.remove("toolAction");
    clean.remove("toolSummary");
    Value::Object(clean)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ToolConfig;

    #[tokio::test]
    async fn captures_mcp_outputs_only_when_enabled() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proj");
        std::fs::create_dir(&root).unwrap();

        let spill_off = dir.path().join("spill_off");
        let tb_off = Arc::new(Toolbox::new(ToolConfig::new(&root, &spill_off)).unwrap());
        let srv_off = McpServer::new(tb_off);
        let mut args = Map::new();
        args.insert("code".into(), json!("print('hello world')"));
        let _ = srv_off.call("execute", Some(args.clone())).await;
        assert!(!spill_off.join("mcp_outputs").exists());

        let spill_on = dir.path().join("spill_on");
        let mut cfg = ToolConfig::new(&root, &spill_on);
        cfg.capture_mcp_output = true;
        let tb_on = Arc::new(Toolbox::new(cfg).unwrap());
        let srv_on = McpServer::new(tb_on);
        let _ = srv_on.call("execute", Some(args)).await;

        let files: Vec<_> = std::fs::read_dir(spill_on.join("mcp_outputs"))
            .unwrap()
            .flatten()
            .collect();
        assert_eq!(files.len(), 1);
        let saved: Value =
            serde_json::from_str(&std::fs::read_to_string(files[0].path()).unwrap()).unwrap();
        assert_eq!(saved["name"], "execute");
        assert_eq!(saved["args"], json!({"code": "print('hello world')"}));
        assert!(saved["output"].as_str().unwrap().contains("hello world"));
    }

    #[tokio::test]
    async fn call_rejects_non_mcp_surfaces_by_surface() {
        let dir = tempfile::tempdir().unwrap();
        let server = execute_server(dir.path());
        for (name, expected) in [
            (
                "read",
                "read is not a standalone MCP tool; call tools.read(...) inside execute",
            ),
            (
                "compress",
                "compress is a proxy tool; call it directly rather than through the tools MCP server",
            ),
            ("build", "unknown tool: build"),
        ] {
            let result = server.call(name, None).await;
            assert_eq!(result.is_error, Some(true), "{name}");
            assert_eq!(text_of(&result), expected, "{name}");
        }
    }

    fn execute_server(dir: &std::path::Path) -> McpServer {
        let root = dir.join("proj");
        std::fs::create_dir_all(&root).unwrap();
        McpServer::new(Arc::new(
            Toolbox::new(ToolConfig::new(&root, dir.join("spill"))).unwrap(),
        ))
    }

    fn text_of(result: &CallToolResult) -> String {
        result
            .content
            .iter()
            .filter_map(|block| block.as_text().map(|text| text.text.as_str()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[tokio::test]
    async fn a_failing_execute_result_is_an_mcp_error() {
        let dir = tempfile::tempdir().unwrap();
        let server = execute_server(dir.path());
        for (args, failed) in [
            (json!({"code": "raise SystemExit(3)"}), true),
            (
                json!({"code": "import time\ntime.sleep(5)", "timeout": 1}),
                true,
            ),
            (json!({"code": "print('ok')"}), false),
        ] {
            let arguments = args.as_object().unwrap().clone();
            let result = server.call("execute", Some(arguments)).await;
            assert_eq!(result.is_error.unwrap_or(false), failed, "{args:?}");
            assert!(!result.content.is_empty(), "{args:?}");
            if failed {
                assert!(
                    text_of(&result).contains("saved exec #"),
                    "{args:?}: {:?}",
                    text_of(&result)
                );
            }
        }
    }

    #[tokio::test]
    async fn a_failing_execute_still_answers_the_toolbox() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("proj");
        std::fs::create_dir_all(&root).unwrap();
        let toolbox = Toolbox::new(ToolConfig::new(&root, dir.path().join("spill"))).unwrap();
        let reply = toolbox
            .call("execute", &json!({"code": "raise SystemExit(3)"}))
            .await
            .unwrap();
        assert!(reply.contains("[exit status 3; saved exec #1]"), "{reply}");
    }
}
