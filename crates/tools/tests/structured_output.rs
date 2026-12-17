#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use tools::{ToolConfig, ToolOutput, Toolbox};

struct Fixture {
    _dir: TempDir,
    root: PathBuf,
    toolbox: Toolbox,
}

fn setup() -> Fixture {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("project");
    fs::create_dir_all(&root).expect("project root");
    let config = ToolConfig::new(&root, dir.path().join("spill"));
    let toolbox = Toolbox::new(config).expect("toolbox");
    Fixture {
        _dir: dir,
        root,
        toolbox,
    }
}

fn write(fixture: &Fixture, name: &str, content: &str) -> PathBuf {
    let path = fixture.root.join(name);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("parent");
    }
    fs::write(&path, content).expect("fixture write");
    path
}

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(future)
}

fn output(fixture: &Fixture, name: &str, args: Value) -> ToolOutput {
    block_on(fixture.toolbox.call_output(name, &args))
        .unwrap_or_else(|error| panic!("{name}: {error}"))
}

fn assert_data_fields(name: &str, output: &ToolOutput) {
    let entry = wick_core::toolset::get(name).expect("toolset entry");
    let data = output
        .data
        .as_ref()
        .and_then(Value::as_object)
        .unwrap_or_else(|| panic!("{name}: structured object expected, got {:?}", output.data));
    let mut actual: Vec<&str> = data.keys().map(String::as_str).collect();
    actual.sort_unstable();
    let mut expected = entry.data_fields.to_vec();
    expected.sort_unstable();
    assert_eq!(actual, expected, "{name}: {data:?}");
}

fn serve_once(body: &'static str, content_type: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("listener");
    let addr = listener.local_addr().expect("addr");
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut request = [0u8; 4096];
        let _ = stream.read(&mut request);
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(response.as_bytes()).expect("response");
        let _ = stream.flush();
    });
    format!("http://{addr}")
}

fn websearch_key(
    query: &str,
    count: usize,
    freshness: &str,
    domains: &[String],
    provider: &str,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(
        format!(
            "{query}\0{count}\0{freshness}\0{}\0{provider}",
            domains.join(",")
        )
        .as_bytes(),
    );
    hex::encode(hasher.finalize())
}

fn assert_read_grep_outputs(fixture: &Fixture) {
    write(fixture, "sub/note.txt", "alpha\nbeta\ngamma\n");
    write(fixture, "sub/demo.rs", "pub fn demo() -> i32 {\n    1\n}\n");
    write(
        fixture,
        ".agents/skills/demo/SKILL.md",
        "---\nname: demo\ndescription: demo skill\nmetadata:\n  origin: agent\n---\n# Demo\nBody\n",
    );

    let read_file = output(fixture, "read", json!({"path": "sub/note.txt"}));
    assert_data_fields("read", &read_file);
    let data = read_file.data.as_ref().expect("read data");
    assert_eq!(data["kind"], "file");
    assert!(data["tag"].is_string());

    let read_plain = output(
        fixture,
        "read",
        json!({"path": "sub/note.txt", "plain": true}),
    );
    assert_data_fields("read", &read_plain);
    let data = read_plain.data.as_ref().expect("plain data");
    assert_eq!(data["kind"], "file");
    assert!(data["tag"].is_null());
    assert_eq!(data["plain"], true);

    let read_dir = output(fixture, "read", json!({"path": "sub"}));
    assert_data_fields("read", &read_dir);
    let data = read_dir.data.as_ref().expect("dir data");
    assert_eq!(data["kind"], "dir");
    assert!(data["tag"].is_null());

    let read_skill = output(fixture, "read", json!({"path": "wick://skills/demo"}));
    assert_data_fields("read", &read_skill);
    let data = read_skill.data.as_ref().expect("skill data");
    assert_eq!(data["kind"], "skill");
    assert!(data["tag"].is_null());

    let read_doc = output(fixture, "read", json!({"path": "wick://docs"}));
    assert_data_fields("read", &read_doc);
    let data = read_doc.data.as_ref().expect("doc data");
    assert_eq!(data["kind"], "doc");
    assert!(data["tag"].is_null());

    let grep = output(
        fixture,
        "grep",
        json!({"pattern": "alpha", "path": "sub", "max_results": 10}),
    );
    assert_data_fields("grep", &grep);
    assert!(grep.data.as_ref().expect("grep data")["matches"].is_array());
}

fn assert_write_edit_outputs(fixture: &Fixture) {
    let written = output(
        fixture,
        "write",
        json!({"path": "written.txt", "content": "one\ntwo\nthree\n"}),
    );
    assert_data_fields("write", &written);

    let shown = output(fixture, "read", json!({"path": "written.txt"}));
    let tag = shown.data.as_ref().expect("shown")["tag"]
        .as_str()
        .expect("tag")
        .to_string();
    let shown_path = shown.data.as_ref().expect("shown")["path"]
        .as_str()
        .expect("path")
        .to_string();
    fs::write(fixture.root.join("written.txt"), "one\ntwo\nTHREE\n").expect("external change");
    let edited = output(
        fixture,
        "edit",
        json!({"input": format!("[{shown_path}#{tag}]\nPUT 1.=1:\n+ONE\n")}),
    );
    assert_data_fields("edit", &edited);
    assert_eq!(
        edited.data.as_ref().expect("edit data")["files"][0]["rebased"],
        true
    );
}

fn assert_bash_background_outputs(fixture: &Fixture) {
    let bash = output(
        fixture,
        "bash",
        json!({"command": "printf 'out\\n'; printf 'err\\n' >&2", "raw": true}),
    );
    assert_data_fields("bash", &bash);
    let data = bash.data.as_ref().expect("bash data");
    assert_eq!(data["stdout"], "out\n");
    assert_eq!(data["stderr"], "err\n");

    let started = output(
        fixture,
        "bash",
        json!({"command": "sleep 30", "background": true}),
    );
    assert_data_fields("bash", &started);
    let bg_id = started.data.as_ref().expect("bg data")["bg_id"]
        .as_str()
        .expect("bg id")
        .to_string();
    let wake = output(
        fixture,
        "background",
        json!({"action": "wake", "after_secs": 60, "note": "later"}),
    );
    assert_data_fields("background", &wake);
    let timer_id = wake.data.as_ref().expect("wake data")["id"]
        .as_str()
        .expect("timer id")
        .to_string();
    let list = output(fixture, "background", json!({"action": "list"}));
    assert_data_fields("background", &list);
    let data = list.data.as_ref().expect("list data");
    assert!(data["jobs"]
        .as_array()
        .expect("jobs")
        .iter()
        .any(|job| job["id"] == bg_id));
    assert!(data["timers"]
        .as_array()
        .expect("timers")
        .iter()
        .any(|timer| timer["id"] == timer_id));
    output(
        fixture,
        "background",
        json!({"action": "stop", "id": bg_id}),
    );
    output(
        fixture,
        "background",
        json!({"action": "stop", "id": timer_id}),
    );
}

fn assert_find_skill_outputs(fixture: &Fixture) {
    let search = output(
        fixture,
        "find",
        json!({"mode": "search", "query": "alpha", "grep_keywords": ["alpha"], "path": "sub"}),
    );
    assert_data_fields("find", &search);
    assert_eq!(search.data.as_ref().expect("search")["mode"], "search");
    let outline = output(
        fixture,
        "find",
        json!({"mode": "outline", "path": "sub/demo.rs"}),
    );
    assert_data_fields("find", &outline);
    assert_eq!(outline.data.as_ref().expect("outline")["mode"], "outline");
    let architecture = output(fixture, "find", json!({"mode": "architecture"}));
    assert_data_fields("find", &architecture);
    assert_eq!(
        architecture.data.as_ref().expect("architecture")["mode"],
        "architecture"
    );
    let trace = output(
        fixture,
        "find",
        json!({"mode": "trace", "query": "demo", "path": "sub/demo.rs"}),
    );
    assert_data_fields("find", &trace);
    assert_eq!(trace.data.as_ref().expect("trace")["mode"], "trace");

    let skill_search = output(fixture, "skill_search", json!({"query": "demo"}));
    assert_data_fields("skill_search", &skill_search);
    let matches = skill_search.data.as_ref().expect("skill data")["matches"]
        .as_array()
        .expect("skill matches");
    assert_eq!(matches[0]["uri"], "wick://skills/project/demo/SKILL.md");
}

#[test]
fn structured_output_fields_match_toolset() {
    let fixture = setup();
    assert_read_grep_outputs(&fixture);
    assert_write_edit_outputs(&fixture);
    assert_bash_background_outputs(&fixture);
    assert_find_skill_outputs(&fixture);
}

#[test]
fn read_url_output_matches_toolset() {
    let fixture = setup();
    let url = serve_once("hello url\n", "text/plain");
    std::env::set_var("WICK_EL_URL_ALLOW_LOOPBACK", "1");
    let output = output(&fixture, "read", json!({"path": format!("{url}/article")}));
    std::env::remove_var("WICK_EL_URL_ALLOW_LOOPBACK");
    assert_data_fields("read", &output);
    let data = output.data.as_ref().expect("url data");
    assert_eq!(data["kind"], "url");
    assert!(data["tag"].is_null());
    assert_eq!(data["content"], "hello url");
    assert!(data["mime"]
        .as_str()
        .expect("mime")
        .starts_with("text/plain"));
}

#[test]
fn websearch_json_cache_restores_text_and_data_and_ignores_legacy_txt() {
    let fixture = setup();
    let query = "rust cache";
    let key = websearch_key(query, 10, "", &[], "auto");
    let spill = fixture.toolbox.spill_dir().to_path_buf();
    fs::create_dir_all(&spill).expect("spill");
    let data = json!({
        "items": [{"title": "T", "url": "https://example.com", "snippet": "S", "published": ""}],
        "provider": "brave",
    });
    let cached = json!({"text": "cached text", "data": data});
    fs::write(
        spill.join(format!("websearch-{key}.json")),
        serde_json::to_string(&cached).expect("cached json"),
    )
    .expect("write json cache");
    fs::write(
        spill.join(format!("websearch-{key}.txt")),
        r#"{"text":"legacy text","data":{"items":[],"provider":"legacy"}}"#,
    )
    .expect("write legacy cache");
    let output = output(&fixture, "websearch", json!({"query": "rust   cache"}));
    assert_data_fields("websearch", &output);
    assert_eq!(output.text, "cached text\n[cached]");
    assert_eq!(output.data, Some(data));
}

#[test]
fn subagent_outputs_match_toolset_and_keep_non_json_fallback() {
    let fixture = setup();
    for (name, args, body) in [
        (
            "spawn",
            json!({"role": "worker", "tier": "fast", "text": "go"}),
            r#"{"id":"sub1","role":"worker","tier":"fast"}"#,
        ),
        (
            "steer",
            json!({"id": "sub1", "text": "turn"}),
            r#"{"id":"sub1","status":"steered"}"#,
        ),
        (
            "stop",
            json!({"id": "sub1"}),
            r#"{"id":"sub1","status":"stopped"}"#,
        ),
        (
            "result",
            json!({"id": "sub1"}),
            r#"{"id":"sub1","status":"done","reports":["ok"]}"#,
        ),
    ] {
        let session_url = serve_once(body, "application/json");
        let config = ToolConfig {
            session_url: Some(session_url),
            ..ToolConfig::new(&fixture.root, fixture.toolbox.spill_dir())
        };
        let toolbox = Toolbox::new(config).expect("subagent toolbox");
        let output = block_on(toolbox.call_output(name, &args)).expect("subagent output");
        assert_data_fields(name, &output);
        assert_eq!(output.text, body);
    }
    let session_url = serve_once("plain body", "text/plain");
    let config = ToolConfig {
        session_url: Some(session_url),
        ..ToolConfig::new(&fixture.root, fixture.toolbox.spill_dir())
    };
    let toolbox = Toolbox::new(config).expect("subagent toolbox");
    let output = block_on(toolbox.call_output(
        "spawn",
        &json!({"role": "worker", "tier": "fast", "text": "go"}),
    ))
    .expect("non json");
    assert_eq!(output.text, "plain body");
    assert!(output.data.is_none());
}
