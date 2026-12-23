#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Contract between the tool descriptions in the Prompt Store and the MCP input schemas.
//! Pure: no process, no sleep, no harness.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use rmcp::model::Tool;
use serde_json::{Map, Value};
use tools::{McpServer, ToolConfig, Toolbox};
use wick_core::toolset::{self, Availability, Entry, Role, Surface};

/// The descriptions the daemon hands the server: every `tool.<name>.description` id.
fn prompt_descriptions() -> HashMap<String, String> {
    prompts::PROMPT_IDS
        .iter()
        .filter_map(|id| {
            let name = id.strip_prefix("tool.")?.strip_suffix(".description")?;
            Some((name.to_string(), prompts::default_text(id).to_string()))
        })
        .collect()
}

fn server() -> McpServer {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("project");
    std::fs::create_dir(&root).expect("root");
    let toolbox = Toolbox::new(ToolConfig::new(&root, dir.path().join("spill"))).expect("toolbox");
    McpServer::new(Arc::new(toolbox))
}

fn advertised() -> Vec<Tool> {
    server().with_descriptions(prompt_descriptions()).tools()
}

/// A Goldfish Session advertises execute and a subagent submit alone.
fn goldfish_advertised() -> Vec<Tool> {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("project");
    std::fs::create_dir(&root).expect("root");
    let config = ToolConfig {
        subagent_role: Some("goldfish".into()),
        session_url: Some("http://127.0.0.1:1".into()),
        ..ToolConfig::new(&root, dir.path().join("spill"))
    };
    let toolbox = Toolbox::new(config).expect("toolbox");
    McpServer::new(Arc::new(toolbox))
        .with_descriptions(prompt_descriptions())
        .tools()
}

fn catalogue_tools() -> Vec<Tool> {
    toolset::mcp()
        .chain(toolset::bridge())
        .map(|entry| {
            let description = prompts::default_text(entry.prompt).to_string();
            let schema = toolset::schema_json(entry.name)
                .and_then(|value| value.as_object().cloned())
                .unwrap_or_else(|| {
                    let properties = entry
                        .params
                        .iter()
                        .map(|param| (param.name.to_string(), Value::Object(Map::new())))
                        .collect::<Map<_, _>>();
                    let mut schema = Map::new();
                    schema.insert("type".to_string(), Value::String("object".to_string()));
                    schema.insert("properties".to_string(), Value::Object(properties));
                    schema
                });
            Tool::new(entry.name, description, Arc::new(schema))
        })
        .collect()
}

fn schema_tools() -> Vec<Tool> {
    catalogue_tools()
        .into_iter()
        .filter(|tool| {
            matches!(
                toolset::get(&tool.name).map(|entry| entry.surface),
                Some(Surface::Mcp) | Some(Surface::Proxy)
            )
        })
        .collect()
}

#[test]
fn goldfish_advertises_execute_and_submit_without_top_level_find() {
    let standard: BTreeSet<String> = advertised()
        .into_iter()
        .map(|tool| tool.name.to_string())
        .collect();
    assert!(standard.contains("execute"), "{standard:?}");
    assert!(!standard.contains("find"), "{standard:?}");
    let goldfish: BTreeSet<String> = goldfish_advertised()
        .into_iter()
        .map(|tool| tool.name.to_string())
        .collect();
    assert!(goldfish.contains("execute"), "{goldfish:?}");
    assert!(goldfish.contains("submit"), "{goldfish:?}");
    assert!(!goldfish.contains("find"), "{goldfish:?}");
}

fn schema(tool: &Tool) -> Value {
    Value::Object(Map::clone(&tool.input_schema))
}

fn description(tool: &Tool) -> String {
    tool.description.as_deref().unwrap_or_default().to_string()
}

fn properties(value: &Value, out: &mut Vec<(String, Value)>) {
    match value {
        Value::Object(map) => {
            if let Some(Value::Object(props)) = map.get("properties") {
                for (name, schema) in props {
                    out.push((name.clone(), schema.clone()));
                    properties(schema, out);
                }
            }
            for (key, child) in map {
                if key != "properties" {
                    properties(child, out);
                }
            }
        }
        Value::Array(items) => items.iter().for_each(|item| properties(item, out)),
        _ => {}
    }
}

fn enum_values(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            if let Some(Value::Array(values)) = map.get("enum") {
                out.extend(values.iter().filter_map(Value::as_str).map(str::to_string));
            }
            map.values().for_each(|child| enum_values(child, out));
        }
        Value::Array(items) => items.iter().for_each(|item| enum_values(item, out)),
        _ => {}
    }
}

fn code_spans(text: &str) -> Vec<String> {
    let mut spans = Vec::new();
    let mut in_fence = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        for (index, part) in line.split('`').enumerate() {
            if index % 2 == 1 {
                spans.push(part.to_string());
            }
        }
    }
    spans
}

fn is_parameter_word(span: &str) -> bool {
    !span.is_empty() && span.chars().all(|c| c.is_ascii_lowercase() || c == '_')
}

#[test]
fn every_advertised_tool_has_a_prompt_store_description() {
    for tool in catalogue_tools() {
        let id = format!("tool.{}.description", tool.name);
        assert!(
            prompts::PROMPT_IDS.contains(&id.as_str()),
            "{} has no prompt id {id}",
            tool.name
        );
        assert!(
            !description(&tool).trim().is_empty(),
            "{} has an empty description",
            tool.name
        );
    }
}

#[test]
fn backticked_words_in_tool_text_are_real_parameters_values_or_tools() {
    let tools = schema_tools();
    let tool_names: BTreeSet<String> = toolset::ALL
        .iter()
        .map(|entry| entry.name.to_string())
        .collect();
    let mut failures = Vec::new();
    for tool in &tools {
        let schema = schema(tool);
        let mut names: BTreeSet<String> = tool_names.clone();
        let mut props = Vec::new();
        properties(&schema, &mut props);
        names.extend(props.into_iter().map(|(name, _)| name));
        enum_values(&schema, &mut names);
        for span in code_spans(&description(tool)) {
            if is_parameter_word(&span) && !names.contains(&span) {
                failures.push(format!(
                    "{}: `{span}` is not a parameter, value or tool",
                    tool.name
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_top_level_parameter_is_named_in_its_tool_text() {
    let mut failures = Vec::new();
    for tool in schema_tools() {
        let schema = schema(&tool);
        let text = description(&tool);
        for name in schema
            .get("properties")
            .and_then(Value::as_object)
            .into_iter()
            .flat_map(|props| props.keys())
        {
            if !code_spans(&text).iter().any(|span| span == name) {
                failures.push(format!(
                    "{}: parameter `{name}` is not named in its text",
                    tool.name
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_timeout_states_its_unit_in_seconds() {
    let mut failures = Vec::new();
    for tool in catalogue_tools() {
        if schema(&tool)["properties"].get("timeout").is_none() {
            continue;
        }
        if !description(&tool).to_ascii_lowercase().contains("second") {
            failures.push(format!(
                "{}: timeout has no unit in its description",
                tool.name
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn a_bare_server_advertises_the_prompt_store_defaults() {
    for tool in server().tools() {
        let id = format!("tool.{}.description", tool.name);
        let text = description(&tool);
        if tool.name == "execute" {
            assert!(
                text.starts_with(prompts::default_text(&id)),
                "{} must carry the prompt store default first",
                tool.name
            );
        } else {
            assert_eq!(
                text,
                prompts::default_text(&id),
                "{} must not carry its own description text",
                tool.name
            );
        }
    }
}
#[test]
fn read_path_names_every_form_read_accepts() {
    let tools = catalogue_tools();
    let read = tools.iter().find(|tool| tool.name == "read").expect("read");
    assert!(
        schema(read)["properties"]["path"].is_object(),
        "read has no path parameter"
    );
    let text = description(read);
    for form in ["file", "URL", "wick://skills", "wick://docs"] {
        assert!(text.contains(form), "read prompt lacks {form}: {text}");
    }
}

#[test]
fn every_enum_value_is_named_in_its_tool_text() {
    let mut failures = Vec::new();
    for tool in schema_tools() {
        let mut values = BTreeSet::new();
        enum_values(&schema(&tool), &mut values);
        let spans = code_spans(&description(&tool));
        for value in values {
            if !spans.contains(&value) {
                failures.push(format!(
                    "{}: enum value `{value}` is not named in its text",
                    tool.name
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn bash_names_each_route_the_gate_refuses_and_the_tool_it_sends_to() {
    let tools = catalogue_tools();
    let bash = tools.iter().find(|tool| tool.name == "bash").expect("bash");
    let text = description(bash);
    let spans = code_spans(&text);
    for (command, marker, tool) in [
        ("sed -i 's/a/b/' notes.txt", "sed -i", "edit"),
        ("perl -i -pe 's/a/b/' notes.txt", "perl -i", "edit"),
        (
            "awk -i inplace '{print}' notes.txt",
            "awk -i inplace",
            "edit",
        ),
        ("python3 -c 'print(1)'", "python3 -c", "execute"),
        ("python3 <<'PY'\nprint(1)\nPY", "heredoc", "execute"),
        ("echo hi > out.txt", "redirect", "write"),
        ("echo hi | tee out.txt", "tee", "write"),
        ("nohup sleep 1", "nohup", "background"),
        ("sleep 5 &", "&", "background"),
    ] {
        let rule = tools::intercept::blocked(command)
            .unwrap_or_else(|| panic!("{command} is not refused"));
        assert_eq!(rule.tool, tool, "{command}");
        assert!(
            text.contains(marker),
            "bash text lacks {marker:?} for {command}: {text}"
        );
        assert!(
            spans.iter().any(|span| span == tool),
            "bash text does not name `{tool}`: {text}"
        );
    }
}

#[test]
fn the_no_rewrite_rule_lives_only_in_the_policy() {
    let copies = ["fall back to a Python", "Python file I/O", "shell rewrite"];
    for tool in catalogue_tools() {
        let text = description(&tool);
        for copy in copies {
            assert!(
                !text.contains(copy),
                "{} repeats the policy's no-rewrite rule: {copy:?}",
                tool.name
            );
        }
    }
}

#[test]
fn the_spawn_contract_advertises_a_goldfish_with_a_persona() {
    let spawn = toolset::get("spawn").expect("spawn");
    for name in ["role", "persona", "batch"] {
        assert!(
            spawn.params.iter().any(|param| param.name == name),
            "spawn has no {name} parameter"
        );
    }
    let tools = catalogue_tools();
    let spawn = tools
        .iter()
        .find(|tool| tool.name == "spawn")
        .expect("spawn");
    let text = description(spawn);
    for word in ["`goldfish`", "`persona`", "`batch`", "`worker`", "`scout`"] {
        assert!(text.contains(word), "spawn prompt lacks {word}: {text}");
    }
}

/// Every catalogue row, in table order; the role test below asserts the set.
const CATALOGUE: [&str; 21] = [
    "execute",
    "submit",
    "read",
    "grep",
    "edit",
    "write",
    "doc_create",
    "bash",
    "background",
    "find",
    "websearch",
    "skill_search",
    "spawn",
    "steer",
    "stop",
    "result",
    "compress",
    "decompress",
    "search_context",
    "acp_status",
    "build",
];

/// Captured role denials: Elephant has no submit, and Goldfish only executes.
const LEGACY_DENIED: [(Role, &[&str]); 5] = [
    (Role::Elephant, &["submit"]),
    (
        Role::Reviewer,
        &["spawn", "steer", "stop", "result", "edit", "build"],
    ),
    (
        Role::Scout,
        &[
            "spawn",
            "steer",
            "stop",
            "result",
            "edit",
            "write",
            "doc_create",
            "build",
        ],
    ),
    (Role::Worker, &["build"]),
    (
        Role::Goldfish,
        &[
            "spawn",
            "steer",
            "stop",
            "result",
            "edit",
            "bash",
            "background",
            "write",
            "doc_create",
            "skill_search",
            "compress",
            "decompress",
            "search_context",
            "acp_status",
            "build",
        ],
    ),
];

fn names(tools: &[Tool]) -> BTreeSet<String> {
    tools.iter().map(|tool| tool.name.to_string()).collect()
}

fn expected_advertised(state: Availability) -> BTreeSet<String> {
    toolset::mcp()
        .filter(|entry| toolset::available(entry.name, state))
        .map(|entry| entry.name.to_string())
        .collect()
}

#[test]
fn every_catalogue_entry_has_a_prompt_id() {
    let mut failures = Vec::new();
    for entry in toolset::ALL
        .iter()
        .filter(|e| e.surface != Surface::Internal)
    {
        if !prompts::PROMPT_IDS.contains(&entry.prompt) {
            failures.push(format!(
                "{} has no prompt id {:?}",
                entry.name, entry.prompt
            ));
        } else if prompts::default_text(entry.prompt).trim().is_empty() {
            failures.push(format!("{} has an empty default text", entry.name));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
#[test]
fn the_catalogue_role_mask_matches_the_legacy_deny_table() {
    let mut failures = Vec::new();
    for (role, denied) in LEGACY_DENIED {
        for name in CATALOGUE {
            let allowed = toolset::allows(name, role);
            let legacy_allowed = !denied.contains(&name);
            if allowed != legacy_allowed {
                failures.push(format!(
                    "{role:?} {name}: catalogue allows={allowed}, denied_reason allowed={legacy_allowed}"
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn doc_create_is_allowed_for_writers_and_denied_for_scout_and_goldfish() {
    for role in [Role::Elephant, Role::Reviewer, Role::Worker] {
        assert!(toolset::allows("doc_create", role), "{role:?}");
    }
    for role in [Role::Scout, Role::Goldfish] {
        assert!(!toolset::allows("doc_create", role), "{role:?}");
    }
}

#[test]
fn every_catalogue_schema_parses_and_advertises_under_its_rule() {
    let mut failures = Vec::new();
    for entry in toolset::mcp() {
        match toolset::schema_json(entry.name) {
            None => failures.push(format!("{} has no parsed schema", entry.name)),
            Some(schema) if schema["type"] != "object" || !schema["properties"].is_object() => {
                failures.push(format!("{} schema is not an object schema", entry.name));
            }
            Some(_) => {}
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));

    let plain = Availability {
        role: Role::Elephant,
        session: false,
    };
    let standard = names(&advertised());
    assert_eq!(standard, expected_advertised(plain));
    assert_eq!(standard, BTreeSet::from(["execute".to_string()]));

    let goldfish = names(&goldfish_advertised());
    let goldfish_state = Availability {
        role: Role::Goldfish,
        session: true,
    };
    assert_eq!(goldfish, expected_advertised(goldfish_state));
    assert_eq!(
        goldfish,
        BTreeSet::from(["execute".to_string(), "submit".to_string()])
    );
}

#[tokio::test]
async fn build_is_never_advertised() {
    let build: &Entry = toolset::get("build").expect("build is a catalogue row");
    assert_eq!(build.surface, Surface::Internal);
    assert!(!names(&advertised()).contains("build"));
    assert!(!toolset::proxy().any(|entry| entry.name == "build"));

    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("project");
    std::fs::create_dir(&root).expect("root");
    let toolbox = Toolbox::new(ToolConfig::new(&root, dir.path().join("spill"))).expect("toolbox");
    let error = toolbox
        .call_inner("build", &Value::Null)
        .await
        .expect_err("build needs a Session");
    assert!(
        error.to_string().contains("requires a daemon Session"),
        "{error}"
    );
}

#[tokio::test]
async fn a_switched_off_tool_is_refused_on_every_path() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("project");
    std::fs::create_dir(&root).expect("root");
    let config = ToolConfig {
        subagent_role: Some("goldfish".into()),
        ..ToolConfig::new(&root, dir.path().join("spill"))
    };
    let toolbox = Toolbox::new(config).expect("toolbox");
    let args = serde_json::json!({"command": "true"});
    for error in [
        toolbox
            .call("bash", &args)
            .await
            .expect_err("goldfish lacks bash"),
        toolbox
            .call_inner("bash", &args)
            .await
            .expect_err("goldfish lacks bash"),
    ] {
        assert_eq!(
            error.to_string(),
            "bash is unavailable to goldfish Sessions"
        );
    }
}

#[test]
fn no_crate_keeps_a_second_tool_table() {
    const GOLDFISH_TABLE: &str = concat!("GOLDFISH", "_TOOLS");
    let lib = include_str!("../src/lib.rs");
    assert!(
        !lib.contains(GOLDFISH_TABLE),
        "tools/src/lib.rs keeps a goldfish table; `toolset::allows(name, Role::Goldfish)` is the gate"
    );
}

fn advertised_with_session(subagent_role: Option<&str>) -> Vec<Tool> {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("project");
    std::fs::create_dir(&root).expect("root");
    let config = ToolConfig {
        subagent_role: subagent_role.map(str::to_string),
        session_url: Some("http://127.0.0.1:1".to_string()),
        ..ToolConfig::new(&root, dir.path().join("spill"))
    };
    let toolbox = Toolbox::new(config).expect("toolbox");
    McpServer::new(Arc::new(toolbox))
        .with_descriptions(prompt_descriptions())
        .tools()
}

#[test]
fn advertises_execute_and_subagent_submit_alone() {
    let main = advertised_with_session(None);
    assert_eq!(names(&main), BTreeSet::from(["execute".to_string()]));
    let text = description(&main[0]);
    assert!(text.contains("tools.help"), "{text}");
    assert!(text.contains("tools.edit"), "{text}");

    for role in ["worker", "scout", "reviewer", "goldfish"] {
        let tools = advertised_with_session(Some(role));
        assert_eq!(
            names(&tools),
            BTreeSet::from(["execute".to_string(), "submit".to_string()]),
            "{role}"
        );
    }
}

#[test]
fn execute_demands_an_intent_comment_as_the_first_line() {
    for tools in [advertised(), advertised_with_session(None)] {
        let execute = tools
            .iter()
            .find(|tool| tool.name == "execute")
            .expect("execute");
        let text = description(execute);
        assert!(
            text.contains("Start every `code` with one `# ` comment line"),
            "{text}"
        );
    }
}

#[test]
fn execute_stubs_name_native_proxy_tools_as_direct_calls() {
    let main = advertised_with_session(None);
    let text = description(&main[0]);
    assert!(
        text.contains(
            "Native proxy tools (compress, decompress, search_context, acp_status) and submit (when declared) are called directly, never via tools.<name>."
        ),
        "{text}"
    );
    assert!(!text.contains("tools.compress"), "{text}");
    assert!(!text.contains("tools.acp_status"), "{text}");
}

#[test]
fn background_contract_promises_a_wake_timer() {
    let background = toolset::get("background").expect("background");
    for name in ["action", "after_secs", "note"] {
        assert!(
            background.params.iter().any(|param| param.name == name),
            "background has no {name} parameter"
        );
    }
    let text = prompts::default_text(background.prompt);
    assert!(text.to_ascii_lowercase().contains("second"), "{text}");
    for word in ["`wake`", "`after_secs`", "`note`"] {
        assert!(text.contains(word), "{text}");
    }
    assert!(text.contains("end your turn"), "{text}");
}

fn execute_description(subagent_role: Option<&str>) -> String {
    advertised_with_session(subagent_role)
        .into_iter()
        .find(|tool| tool.name == "execute")
        .map(|tool| description(&tool))
        .expect("execute")
}

fn assert_execute_text(role_label: &str, text: &str, required: &[&str], forbidden: &[&str]) {
    for needle in required {
        assert!(text.contains(needle), "{role_label} lacks {needle}: {text}");
    }
    for needle in forbidden {
        assert!(
            !text.contains(needle),
            "{role_label} leaked {needle}: {text}"
        );
    }
}

#[test]
fn goldfish_execute_description_is_filtered_and_fits_budget() {
    let base = prompts::default_text(prompts::TOOL_EXECUTE);
    assert!(
        base.len() <= 2_200,
        "tool.execute.md is {} B (budget <= 2200)",
        base.len()
    );

    let goldfish = execute_description(Some("goldfish"));
    assert!(
        goldfish.len() <= 3_000,
        "goldfish execute description is {} B (budget <= 3000)",
        goldfish.len()
    );
    assert_execute_text(
        "goldfish",
        &goldfish,
        &[
            "tools.parallel",
            "tools.map",
            "16 KiB",
            "tools.read",
            "tools.find",
        ],
        &[
            "tools.edit",
            "tools.write",
            "tools.bash",
            "tools.sh",
            "tools.spawn",
            "tools.steer",
            "tools.stop",
            "tools.result",
            "tools.background",
            "tools.skill_search",
            "view.edit",
            "32 KiB",
        ],
    );
    let goldfish_head = goldfish.split("Stubs:").next().unwrap_or(&goldfish);
    assert!(
        !goldfish_head.contains("tools.websearch"),
        "goldfish base text leaked tools.websearch: {goldfish_head}"
    );
}

#[test]
fn scout_and_reviewer_execute_descriptions_filter_disallowed_tools() {
    let scout = execute_description(Some("scout"));
    assert_execute_text(
        "scout",
        &scout,
        &["tools.bash", "tools.sh(", "bash is read-only"],
        &[
            "tools.edit",
            "tools.write",
            "view.edit",
            "tools.spawn",
            "tools.steer",
            "tools.stop",
            "tools.result",
        ],
    );

    let reviewer = execute_description(Some("spec"));
    assert_execute_text(
        "reviewer",
        &reviewer,
        &["tools.write", "tools.bash", "tools.sh("],
        &[
            "tools.edit",
            "view.edit",
            "tools.spawn",
            "tools.steer",
            "tools.stop",
            "tools.result",
            "bash is read-only",
        ],
    );
}

#[test]
fn worker_and_main_execute_descriptions_fit_budget() {
    for role in [None, Some("worker")] {
        let full = execute_description(role);
        assert!(
            full.len() <= 3_800,
            "{role:?} execute description is {} B (budget <= 3800)",
            full.len()
        );
        assert_execute_text(
            &format!("{role:?}"),
            &full,
            &[
                "tools.edit(input=",
                "view.edit(ops)",
                "tools.bash",
                "tools.sh(",
                "tools.spawn",
                "16 KiB",
                "tools.parallel",
                "tools.map",
            ],
            &["bash is read-only", "32 KiB"],
        );
    }

    let no_session = advertised()
        .into_iter()
        .find(|tool| tool.name == "execute")
        .map(|tool| description(&tool))
        .expect("execute");
    assert!(
        no_session.len() <= 3_800,
        "no_session is {} B",
        no_session.len()
    );
    assert!(no_session.contains("tools.edit(input="), "{no_session}");
    assert!(!no_session.contains("tools.spawn"), "{no_session}");
}

#[test]
fn assembled_descriptions_keep_backtick_contract_across_all_roles() {
    let tool_names: BTreeSet<String> = toolset::ALL
        .iter()
        .map(|entry| entry.name.to_string())
        .collect();
    let mut failures = Vec::new();
    for role in [
        None,
        Some("worker"),
        Some("scout"),
        Some("spec"),
        Some("standards"),
        Some("design"),
        Some("goldfish"),
    ] {
        for tool in advertised_with_session(role) {
            let schema = schema(&tool);
            let mut names = tool_names.clone();
            let mut props = Vec::new();
            properties(&schema, &mut props);
            names.extend(props.into_iter().map(|(name, _)| name));
            enum_values(&schema, &mut names);
            for span in code_spans(&description(&tool)) {
                if is_parameter_word(&span) && !names.contains(&span) {
                    failures.push(format!(
                        "{role:?}/{}: `{span}` is not a parameter, value or tool",
                        tool.name
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
