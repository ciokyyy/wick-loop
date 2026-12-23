#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::json;
use tempfile::TempDir;
use tools::tag::content_tag;
use tools::{McpServer, ToolConfig, Toolbox};

struct Fixture {
    _dir: TempDir,
    root: PathBuf,
    toolbox: Arc<Toolbox>,
}

fn setup() -> Fixture {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("project");
    fs::create_dir(&root).expect("project root");
    let spill = dir.path().join("spill");
    let config = ToolConfig::new(&root, spill);
    let toolbox = Arc::new(Toolbox::new(config).expect("toolbox"));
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
    fs::write(&path, content).expect("write fixture");
    path
}

fn tag_of(output: &str) -> String {
    let start = output.find('#').expect("tag marker") + 1;
    output[start..start + 4].to_string()
}
fn read(fixture: &Fixture, path: &Path, offset: usize, limit: usize) -> String {
    let args = json!({"path": path.to_string_lossy(), "offset": offset, "limit": limit});
    futures_lite_block(fixture.toolbox.call("read", &args))
}

/// Tiny synchronous driver so tests can stay `#[test]` and fast.
fn futures_lite_block(
    future: impl std::future::Future<Output = tools::ToolResult<String>>,
) -> String {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(future)
        .expect("tool result")
}

fn call(fixture: &Fixture, name: &str, args: serde_json::Value) -> tools::ToolResult<String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(fixture.toolbox.call(name, &args))
}

fn output(fixture: &Fixture, name: &str, args: serde_json::Value) -> tools::ToolOutput {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime")
        .block_on(fixture.toolbox.call_output(name, &args))
        .expect("tool result")
}

#[test]
fn read_numbers_lines_and_returns_tag() {
    let fixture = setup();
    let path = write(&fixture, "a.txt", "alpha\nbeta\ngamma\n");
    let output = read(&fixture, &path, 1, 0);
    assert!(
        output.starts_with(&format!("[{}#", path.display())),
        "{output}"
    );
    assert!(output.contains("(lines 1-3)"), "{output}");
    assert!(
        output.lines().any(|line| line == "1\u{2192}alpha"),
        "{output}"
    );
    assert!(
        output.lines().any(|line| line == "3\u{2192}gamma"),
        "{output}"
    );
    assert_eq!(tag_of(&output), content_tag(b"alpha\nbeta\ngamma\n"));
}

#[test]
fn read_offset_limit_and_directory_listing() {
    let fixture = setup();
    let path = write(&fixture, "b.txt", "one\ntwo\nthree\nfour\n");
    let output = read(&fixture, &path, 2, 2);
    assert!(output.contains("(lines 2-3)"), "{output}");
    assert!(!output.contains("one"), "{output}");
    assert!(!output.contains("four"), "{output}");

    let listing = read(&fixture, fixture.root.as_path(), 1, 0);
    assert!(
        listing.contains("[") && listing.contains("entries"),
        "{listing}"
    );
    assert!(listing.contains("b.txt"), "{listing}");
}

#[test]
fn read_suppresses_duplicate_windows_and_keeps_data() {
    let fixture = setup();
    let path = write(&fixture, "dedup.txt", "one\ntwo\nthree\nfour\nfive\nsix\n");
    let first = read(&fixture, &path, 1, 5);
    let tag = tag_of(&first);
    assert!(first.contains("1\u{2192}one\n"), "{first}");
    assert!(first.contains("5\u{2192}five\n"), "{first}");

    let second = output(
        &fixture,
        "read",
        json!({"path": path, "offset": 1, "limit": 5}),
    );
    assert_eq!(
        second.text,
        format!(
            "[{}#{tag}] (lines 1-5 unchanged; already shown \u{2014} use .content/.lines or plain=True to re-read)\n",
            path.display()
        )
    );
    let data = second.data.as_ref().expect("read data");
    assert_eq!(data["content"], "one\ntwo\nthree\nfour\nfive");
    assert_eq!(data["tag"], tag);
    assert_eq!(data["offset"], 1);
    assert_eq!(data["end_line"], 5);
    assert_eq!(data["total_lines"], 6);
    assert_eq!(data["truncated"], true);
    assert_eq!(data["plain"], false);

    let wider = read(&fixture, &path, 1, 6);
    assert!(wider.contains("6\u{2192}six\n"), "{wider}");

    let plain = output(
        &fixture,
        "read",
        json!({"path": path, "offset": 1, "limit": 5, "plain": true}),
    );
    assert_eq!(plain.text, "one\ntwo\nthree\nfour\nfive\n");
}

#[test]
fn read_only_suppresses_unchanged_tagged_windows() {
    let fixture = setup();
    let path = write(
        &fixture,
        "changed.txt",
        "one\ntwo\nthree\nfour\nfive\nsix\n",
    );
    let tag = tag_of(&read(&fixture, &path, 1, 5));
    fs::write(&path, "one\ntwo\nthree\nfour\nfive\nchanged\n").expect("external change");
    let modified = read(&fixture, &path, 1, 5);
    assert!(modified.contains("5\u{2192}five\n"), "{modified}");
    assert!(!modified.contains("unchanged; already shown"), "{modified}");
    assert_ne!(tag_of(&modified), tag);

    let empty = write(&fixture, "empty.txt", "");
    let first_empty = read(&fixture, &empty, 1, 0);
    let second_empty = read(&fixture, &empty, 1, 0);
    assert!(
        !first_empty.contains("unchanged; already shown"),
        "{first_empty}"
    );
    assert!(
        !second_empty.contains("unchanged; already shown"),
        "{second_empty}"
    );
}

#[test]
fn read_caps_at_300_lines_and_raw_reads_the_whole_file() {
    let fixture = setup();
    let content = (1..=400)
        .map(|n| format!("line {n}"))
        .collect::<Vec<_>>()
        .join("\n");
    let path = write(&fixture, "big.txt", &content);
    let output = read(&fixture, &path, 1, 0);
    assert!(!output.contains("[overflow]"), "{output}");
    assert!(output.contains("line 300\n"), "{output}");
    assert!(!output.contains("line 301"), "{output}");
    let raw = read(
        &fixture,
        Path::new(&format!("{}:raw", path.display())),
        1,
        0,
    );
    assert!(raw.contains("line 400"), "{raw}");
}

#[test]
fn read_skill_uri_catalog_and_item() {
    let fixture = setup();
    write(
        &fixture,
        ".agents/skills/my-skill/SKILL.md",
        "---\nname: my-skill\ndescription: A helpful skill.\nmetadata:\n  origin: agent\n---\n\n## Instructions\nDo test.\n",
    );
    write(
        &fixture,
        ".agents/skills/my-skill/references/notes.txt",
        "Subpath note content.\n",
    );

    let catalog = call(&fixture, "read", json!({"path": "wick://skills"})).expect("catalog");
    assert!(catalog.contains("my-skill"), "{catalog}");
    assert!(catalog.contains("Modules: 0"), "{catalog}");
    assert!(!catalog.contains("A helpful skill"), "{catalog}");

    let skill_out =
        call(&fixture, "read", json!({"path": "wick://skills/my-skill"})).expect("skill read");
    assert!(skill_out.contains("Do test"), "{skill_out}");
    assert!(skill_out.contains("my-skill/SKILL.md#"), "{skill_out}");

    let long_body = (1..=320)
        .map(|n| format!("skill line {n}"))
        .collect::<Vec<_>>()
        .join("\n");
    write(&fixture, ".agents/skills/my-skill/wrap.md", &long_body);
    let whole = call(
        &fixture,
        "read",
        json!({"path": "wick://skills/my-skill/wrap.md"}),
    )
    .expect("whole skill file");
    assert!(whole.contains("skill line 320"), "{whole}");

    let alt1 = call(&fixture, "read", json!({"path": "skills://my-skill"})).expect("skills://");
    assert!(alt1.contains("unchanged; already shown"), "{alt1}");
    assert!(alt1.contains("my-skill/SKILL.md#"), "{alt1}");
    let alt2 = call(&fixture, "read", json!({"path": "skill:my-skill"})).expect("skill:");
    assert!(alt2.contains("unchanged; already shown"), "{alt2}");
    assert!(alt2.contains("my-skill/SKILL.md#"), "{alt2}");

    let sub = call(
        &fixture,
        "read",
        json!({"path": "wick://skills/my-skill/references/notes.txt"}),
    )
    .expect("subpath read");
    assert!(sub.contains("Subpath note content"), "{sub}");

    let err = call(
        &fixture,
        "read",
        json!({"path": "wick://skills/nonexistent"}),
    )
    .unwrap_err();
    assert!(err.to_string().contains("not found"), "{err}");
}

#[test]
fn read_skill_pages_instead_of_letting_a_harness_cut_it() {
    let fixture = setup();
    let body = (1..=2000)
        .map(|n| format!("skill line {n} padded to fifty characters.............."))
        .collect::<Vec<_>>()
        .join("\n");
    write(
        &fixture,
        ".agents/skills/big/SKILL.md",
        &format!("---\nname: big\ndescription: A long skill.\n---\n{body}\n"),
    );
    let mut offset = 1;
    let mut text = String::new();
    for _ in 0..20 {
        let page = call(
            &fixture,
            "read",
            json!({"path": "wick://skills/big", "offset": offset}),
        )
        .expect("skill page");
        assert!(
            page.len() < 20 * 1024,
            "a page pi would cut: {}",
            page.len()
        );
        text.push_str(&page);
        match page.lines().next_back().and_then(|line| {
            line.strip_prefix("[skill continues at line ")?
                .split(": read again with offset ")
                .nth(1)?
                .trim_end_matches(']')
                .parse::<usize>()
                .ok()
        }) {
            Some(next) => offset = next,
            None => break,
        }
    }
    assert!(
        text.contains("skill line 2000"),
        "the last line was reached"
    );
}

#[test]
fn read_wick_docs_index_topics_and_unknown_topic_error() {
    let fixture = setup();

    let index = call(&fixture, "read", json!({"path": "wick://docs"})).expect("docs index");
    assert!(index.contains("1. `mcp`"), "{index}");
    assert!(index.contains("2. `config`"), "{index}");
    let trailing =
        call(&fixture, "read", json!({"path": "wick://docs/"})).expect("docs index slash");
    assert_eq!(index, trailing);

    let mcp = call(&fixture, "read", json!({"path": "wick://docs/mcp"})).expect("mcp docs");
    assert!(mcp.contains("mcpServers"), "{mcp}");
    assert!(mcp.contains("(not configured)"), "{mcp}");

    let err = call(&fixture, "read", json!({"path": "wick://docs/nope"})).unwrap_err();
    assert!(err.to_string().contains("mcp, config"), "{err}");
}

#[test]
fn read_wick_docs_config_shows_paths_but_never_secret_contents() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("project");
    fs::create_dir(&root).expect("project root");
    fs::create_dir_all(root.join(".agents/skills")).expect("project skills");
    let config_root = dir.path().join("config");
    fs::create_dir_all(&config_root).expect("config root");
    fs::write(
        config_root.join("tool-keys.json"),
        r#"{"WEBSEARCH_API_KEY": "super-secret-value"}"#,
    )
    .expect("tool keys");
    fs::write(config_root.join("env"), "SECRET_TOKEN=hidden-value\n").expect("env");
    let prompts_dir = config_root.join("prompts");
    let global_skills = config_root.join("skills");

    let config = ToolConfig {
        mcp_file: Some(config_root.join("mcp.json")),
        env_file: Some(config_root.join("env")),
        tool_keys_file: Some(config_root.join("tool-keys.json")),
        prompts_dir: Some(prompts_dir.clone()),
        global_skills: Some(global_skills.clone()),
        ..ToolConfig::new(&root, dir.path().join("spill"))
    };
    let toolbox = Arc::new(Toolbox::new(config).expect("toolbox"));
    let fixture = Fixture {
        _dir: dir,
        root: root.clone(),
        toolbox,
    };

    let config_docs =
        call(&fixture, "read", json!({"path": "wick://docs/config"})).expect("config");
    assert!(
        config_docs.contains(&config_root.join("mcp.json").display().to_string()),
        "{config_docs}"
    );
    assert!(
        config_docs.contains(&config_root.join("env").display().to_string()),
        "{config_docs}"
    );
    assert!(
        config_docs.contains(&config_root.join("tool-keys.json").display().to_string()),
        "{config_docs}"
    );
    assert!(
        config_docs.contains(&prompts_dir.display().to_string()),
        "{config_docs}"
    );
    assert!(
        config_docs.contains(&global_skills.display().to_string()),
        "{config_docs}"
    );
    assert!(
        config_docs.contains(&root.join(".agents/skills").display().to_string()),
        "{config_docs}"
    );
    assert!(config_docs.contains("WICK_ENV_FILE"), "{config_docs}");
    assert!(config_docs.contains("skill-modules.json"), "{config_docs}");
    assert!(
        config_docs.contains("skill_search \"<module>\""),
        "{config_docs}"
    );
    assert!(!config_docs.contains("super-secret-value"), "{config_docs}");
    assert!(!config_docs.contains("hidden-value"), "{config_docs}");
}

#[test]
fn grep_stays_inside_the_project_root() {
    let fixture = setup();
    let outside = fixture._dir.path().join("outside.txt");
    fs::write(&outside, "secret").expect("outside");

    let error = call(
        &fixture,
        "grep",
        json!({"pattern": "secret", "path": "../outside.txt"}),
    )
    .expect_err("relative escape refused");
    assert!(
        error.to_string().contains("outside the project root"),
        "{error}"
    );

    let error = call(
        &fixture,
        "grep",
        json!({"pattern": "secret", "path": outside.to_string_lossy()}),
    )
    .expect_err("absolute escape refused");
    assert!(
        error.to_string().contains("outside the project root"),
        "{error}"
    );

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, fixture.root.join("link.txt")).expect("symlink");
        let error = call(
            &fixture,
            "grep",
            json!({"pattern": "secret", "path": "link.txt"}),
        )
        .expect_err("symlink escape");
        assert!(
            error.to_string().contains("outside the project root"),
            "{error}"
        );
    }
}

#[test]
fn read_write_and_edit_reach_outside_the_project_root() {
    let fixture = setup();
    let base = fs::canonicalize(fixture._dir.path()).expect("base");
    let outside = base.join("outside/notes.txt");
    let written = call(
        &fixture,
        "write",
        json!({"path": outside.to_string_lossy(), "content": "one\ntwo\n"}),
    )
    .expect("write outside");
    assert!(written.contains("written (2 lines)"), "{written}");
    assert_eq!(fs::read_to_string(&outside).unwrap(), "one\ntwo\n");

    let output = read(&fixture, &outside, 1, 0);
    assert!(
        output.starts_with(&format!("[{}#", outside.display())),
        "{output}"
    );
    let tag = tag_of(&output);
    let patch = format!("[{}#{tag}]\nPUT 2.=2:\n+two edited\n", outside.display());
    let reply = call(&fixture, "edit", json!({"input": patch})).expect("edit outside");
    assert!(reply.contains("updated successfully"), "{reply}");
    assert_eq!(fs::read_to_string(&outside).unwrap(), "one\ntwo edited\n");

    let patch = format!("[{}#dead]\nPUT 1.=1:\n+zero\n", outside.display());
    let error = call(&fixture, "edit", json!({"input": patch})).expect_err("stale outside");
    assert!(error.to_string().contains("stale tag"), "{error}");

    let reply = call(
        &fixture,
        "write",
        json!({"path": "../sibling/rel.txt", "content": "rel\n"}),
    )
    .expect("write ../");
    assert!(reply.contains("written"), "{reply}");
    assert_eq!(
        fs::read_to_string(base.join("sibling/rel.txt")).unwrap(),
        "rel\n"
    );
}

#[test]
fn goldfish_read_is_limited_to_project_skill_roots_and_own_session() {
    let dir = tempfile::tempdir().unwrap();
    let base = fs::canonicalize(dir.path()).unwrap();
    let files = [
        "project/a.txt",
        "sessions/own/spill/s.txt",
        "sessions/own/notes.txt",
        "sessions/parent/events.jsonl",
        "claude-homes/parent/x",
        "pi-homes/parent/x",
        "home/.ssh/id",
        "home/.agents/skills/egm/resources/r.md",
    ];
    for file in files {
        let path = base.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "secret\n").unwrap();
    }
    std::os::unix::fs::symlink(base.join("home/.ssh/id"), base.join("project/link")).unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let toolbox = |role: Option<&str>| {
        let mut cfg = ToolConfig::new(base.join("project"), base.join("sessions/own/spill"));
        cfg.global_skills = Some(base.join("home/.agents/skills"));
        cfg.subagent_role = role.map(Into::into);
        Toolbox::new(cfg).unwrap()
    };
    let read = |toolbox: &Toolbox, path: String| {
        runtime.block_on(toolbox.call("read", &json!({"path": path})))
    };
    let goldfish = toolbox(Some("goldfish"));
    for ok in [
        "project/a.txt",
        "sessions/own/spill/s.txt",
        "sessions/own/notes.txt",
        "home/.agents/skills/egm/resources/r.md",
    ] {
        let path = base.join(ok).display().to_string();
        assert!(read(&goldfish, path).is_ok(), "{ok}");
    }
    assert!(read(&goldfish, "a.txt".into()).is_ok());
    for bad in [
        base.join("sessions/parent/events.jsonl")
            .display()
            .to_string(),
        base.join("claude-homes/parent/x").display().to_string(),
        base.join("pi-homes/parent/x").display().to_string(),
        base.join("home/.ssh/id").display().to_string(),
        "../sessions/parent/events.jsonl".into(),
        "../home/.ssh/id".into(),
        "link".into(),
    ] {
        let error = read(&goldfish, bad.clone()).unwrap_err().to_string();
        assert!(error.contains("outside"), "{bad}: {error}");
    }
    for role in [None, Some("worker"), Some("scout")] {
        let open = toolbox(role);
        let path = base
            .join("sessions/parent/events.jsonl")
            .display()
            .to_string();
        assert!(read(&open, path).is_ok(), "{role:?}");
    }
}

#[test]
fn a_goldfish_cannot_call_a_tool_outside_its_allowlist() {
    let fixture = setup();
    fs::write(fixture.root.join("a.txt"), "found\n").unwrap();
    let mut cfg = ToolConfig::new(&fixture.root, fixture.root.parent().unwrap().join("spill"));
    cfg.subagent_role = Some("goldfish".into());
    let toolbox = Toolbox::new(cfg).unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    for name in [
        "edit",
        "write",
        "bash",
        "skill_search",
        "server.tool",
        "spawn",
        "steer",
        "stop",
        "result",
    ] {
        let error = runtime
            .block_on(toolbox.call(name, &json!({})))
            .unwrap_err()
            .to_string();
        assert!(error.contains("unavailable to goldfish"), "{name}: {error}");
    }
    let read = runtime
        .block_on(toolbox.call("read", &json!({"path": "a.txt"})))
        .unwrap();
    assert!(read.contains("found"), "{read}");
}

struct GoldfishFixture {
    _dir: TempDir,
    skill_file: PathBuf,
    session_file: PathBuf,
    toolbox: Arc<Toolbox>,
}

fn goldfish_execute_fixture() -> GoldfishFixture {
    let dir = tempfile::tempdir().expect("tempdir");
    let base = fs::canonicalize(dir.path()).expect("canonical tempdir");
    let project = base.join("project");
    fs::create_dir_all(&project).expect("project root");
    fs::write(project.join("a.txt"), "alpha\nneedle\n").expect("project file");
    let skill_file = base.join("skills/egm/resources/r.md");
    fs::create_dir_all(skill_file.parent().unwrap()).expect("skill root");
    fs::write(&skill_file, "skill-secret\n").expect("skill file");
    let session = base.join("session");
    let spill = session.join("spill");
    fs::create_dir_all(&spill).expect("session spill");
    let session_file = session.join("notes.txt");
    fs::write(&session_file, "own-session\n").expect("session file");
    let env_file = base.join("env");
    fs::write(&env_file, "export EL_ENV_FILE_SECRET=leaked\n").expect("env file");
    let mut config = ToolConfig::new(&project, spill);
    config.global_skills = Some(base.join("skills"));
    config.env_file = Some(env_file);
    config
        .project_env
        .insert("EL_GOLDFISH_SECRET".into(), "do-not-leak".into());
    config.subagent_role = Some("goldfish".into());
    let toolbox = Arc::new(Toolbox::new(config).expect("toolbox"));
    GoldfishFixture {
        _dir: dir,
        skill_file,
        session_file,
        toolbox,
    }
}

fn goldfish_execute(fixture: &GoldfishFixture, code: &str) -> tools::ToolResult<String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(fixture.toolbox.call("execute", &json!({"code": code})))
}

#[test]
fn goldfish_execute_allows_reads_tools_and_worker_writes() {
    let fixture = goldfish_execute_fixture();
    let code = format!(
        r##"# Verify allowed Goldfish execute reads tools and scratch writes
import os
assert open("a.txt").read() == "alpha\nneedle\n"
assert open({skill:?}).read() == "skill-secret\n"
assert open({session:?}).read() == "own-session\n"
assert open(tools.exec_path(1)).read().startswith("#")
assert "needle" in tools.read("a.txt")
grep = tools.grep("needle", path=".")
assert any(match.path == "a.txt" and "needle" in match.text for match in grep), grep
assert "needle" in str(grep), grep
find = tools.find("needle", grep_keywords=["needle"])
assert any(hit.path == "a.txt" for hit in find), find
assert "read" in tools.help("read").lower()
try:
    tools.websearch("x", provider="bogus")
except tools.ToolError as exc:
    assert "unknown provider" in str(exc), str(exc)
else:
    raise AssertionError("bogus websearch provider was accepted")
tools.scripts()
tools.servers()
home = os.environ["HOME"]
tmp = os.environ["TMPDIR"]
assert home == tmp, (home, tmp)
scratch = os.path.join(home, "scratch.txt")
with open(scratch, "w") as handle:
    handle.write("scratch-ok")
with open(scratch) as handle:
    assert handle.read() == "scratch-ok"
assert "WICK_ENV_FILE" not in os.environ
assert "EL_GOLDFISH_SECRET" not in os.environ
assert "EL_ENV_FILE_SECRET" not in os.environ
assert "do-not-leak" not in os.environ.values()
assert "leaked" not in os.environ.values()
print("GOLDFISH-ALLOWED-OK")
"##,
        skill = fixture.skill_file,
        session = fixture.session_file,
    );
    let output = goldfish_execute(&fixture, &code).expect("allowed execute");
    assert!(output.contains("GOLDFISH-ALLOWED-OK"), "{output}");
}

#[test]
fn goldfish_execute_denies_escapes_network_processes_and_mutating_tools() {
    let fixture = goldfish_execute_fixture();
    let code = r##"# Verify Goldfish execute denies escapes network processes and mutations
import ctypes
import os
import socket
import subprocess

def expect_denied(label, fn):
    try:
        result = fn()
    except (PermissionError, tools.ToolError):
        return
    raise AssertionError(label + " was allowed: " + repr(result))

def expect_unavailable(label, fn):
    try:
        result = fn()
    except AttributeError:
        return
    except tools.ToolError as exc:
        assert "unavailable" in str(exc), str(exc)
        return
    raise AssertionError(label + " was available to Goldfish")

project = os.getcwd()
expect_denied("read /etc/passwd", lambda: open("/etc/passwd").read())
expect_denied("write project", lambda: open(os.path.join(project, "escape.txt"), "w").write("x"))
expect_denied("unlink project", lambda: os.unlink(os.path.join(project, "a.txt")))
expect_denied("subprocess.run /bin/sh", lambda: subprocess.run(["/bin/sh", "-c", "true"]))
expect_denied("os.system", lambda: os.system("true"))
def tcp():
    sock = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    try:
        sock.settimeout(0.2)
        sock.connect(("127.0.0.1", 9))
    finally:
        sock.close()
expect_denied("TCP connect", tcp)
def udp():
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try:
        sock.sendto(b"x", ("127.0.0.1", 9))
    finally:
        sock.close()
expect_denied("UDP sendto", udp)
expect_denied("getaddrinfo", lambda: socket.getaddrinfo("example.com", 80))
expect_denied("ctypes.CDLL", lambda: ctypes.CDLL("libc.so.6"))
expect_denied("tools.bash", lambda: tools.bash(command="true"))
expect_denied("tools.edit", lambda: tools.edit(input="[a.txt#0000]\nPUT 1: x"))
expect_denied("tools.write", lambda: tools.write(path="escape.txt", content="x"))
expect_denied("tools.background", lambda: tools.background(action="list"))
expect_unavailable("tools.spawn", lambda: tools.spawn(role="worker", text="hi"))
expect_unavailable("tools.skill_search", lambda: tools.skill_search(query="x"))
expect_denied("MCP external tool", lambda: tools.call("server.tool", x=1))
expect_denied("tools.store", lambda: tools.store("k", "v"))
expect_denied("tools.save", lambda: tools.save("n", "result = 1", "d"))
expect_denied("tools.delete", lambda: tools.delete("n"))
expect_denied("nested execute", lambda: tools.call("execute", code="print(1)"))
print("GOLDFISH-DENIED-OK")
"##;
    let output = goldfish_execute(&fixture, code).expect("denied execute script");
    assert!(output.contains("GOLDFISH-DENIED-OK"), "{output}");
}

#[test]
fn goldfish_execute_refuses_mcp_background() {
    let fixture = goldfish_execute_fixture();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let error = runtime
        .block_on(fixture.toolbox.call(
            "execute",
            &json!({"code": "# background\nprint(1)", "background": true}),
        ))
        .expect_err("goldfish background execute");
    let message = error.to_string();
    assert!(message.contains("background"), "{message}");
    assert!(message.contains("goldfish"), "{message}");
}

#[test]
fn goldfish_audit_hook_fails_closed_when_paths_cannot_resolve() {
    let fixture = goldfish_execute_fixture();
    let code = r##"# Verify fail-closed path resolution
import os

real_getcwd = os.getcwd
os.getcwd = lambda: "/etc"
try:
    try:
        os.listdir(None)
    except PermissionError as exc:
        assert "goldfish sandbox" in str(exc), str(exc)
    else:
        raise AssertionError("listdir(None) outside roots was allowed")
finally:
    os.getcwd = real_getcwd

real_fsdecode = os.fsdecode
def bad_decode(value):
    raise ValueError("bad path")
os.fsdecode = bad_decode
try:
    try:
        open("/etc/passwd")
    except PermissionError as exc:
        assert "goldfish sandbox" in str(exc), str(exc)
    else:
        raise AssertionError("failed path decode was allowed")
finally:
    os.fsdecode = real_fsdecode
try:
    os.fdopen(999999, "w")
except PermissionError as exc:
    assert "goldfish sandbox" in str(exc), str(exc)
else:
    raise AssertionError("invalid file descriptor was allowed")
print("GOLDFISH-FAILCLOSED-OK")
"##;
    let output = goldfish_execute(&fixture, code).expect("fail-closed script");
    assert!(output.contains("GOLDFISH-FAILCLOSED-OK"), "{output}");
}

#[test]
fn goldfish_audit_hook_stays_enforced_for_other_threads() {
    let fixture = goldfish_execute_fixture();
    let code = r##"# Verify one blocked hook does not disable another thread's checks
import os
import socket
import threading

assert open("a.txt").read() == "alpha\nneedle\n"
entered = threading.Event()
release = threading.Event()
real_realpath = os.path.realpath
holder_name = "goldfish-hook-holder"
def blocking_realpath(path):
    if threading.current_thread().name == holder_name:
        entered.set()
        if not release.wait(5):
            raise RuntimeError("release timed out")
    return real_realpath(path)
os.path.realpath = blocking_realpath
results = []
def hold_hook():
    try:
        with open("a.txt") as handle:
            assert "needle" in handle.read()
        results.append("holder-ok")
    except Exception as exc:
        results.append("holder-error: " + repr(exc))
def send_udp():
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try:
        sock.sendto(b"x", ("127.0.0.1", 9))
    except PermissionError as exc:
        results.append("sender-denied: " + str(exc))
    except Exception as exc:
        results.append("sender-error: " + repr(exc))
    else:
        results.append("sender-allowed")
    finally:
        sock.close()
holder = threading.Thread(target=hold_hook, name=holder_name)
sender = threading.Thread(target=send_udp, name="goldfish-hook-sender")
holder.start()
try:
    assert entered.wait(5), "hook did not block holder"
    sender.start()
    sender.join(5)
    assert not sender.is_alive(), "sender thread hung"
finally:
    release.set()
    holder.join(5)
    os.path.realpath = real_realpath
assert not holder.is_alive(), "holder thread hung"
assert "holder-ok" in results, results
assert any(item.startswith("sender-denied") and "goldfish sandbox" in item for item in results), results
assert "sender-allowed" not in results, results
print("GOLDFISH-THREADS-OK")
"##;
    let output = goldfish_execute(&fixture, code).expect("threaded audit script");
    assert!(output.contains("GOLDFISH-THREADS-OK"), "{output}");
}

#[test]
fn read_refuses_binary_and_oversized_files() {
    let fixture = setup();
    let binary = fixture.root.join("bin.dat");
    fs::write(&binary, [0u8, 1, 2, 3]).expect("binary");
    let error = call(&fixture, "read", json!({"path": binary.to_string_lossy()}))
        .expect_err("binary refused");
    assert!(error.to_string().contains("binary"), "{error}");

    let big = fixture.root.join("huge.txt");
    fs::write(&big, vec![b'a'; 2 * 1024 * 1024 + 1]).expect("big");
    let error = call(&fixture, "read", json!({"path": "huge.txt"})).expect_err("size cap");
    assert!(error.to_string().contains("byte read limit"), "{error}");
    assert!(
        error.to_string().contains("grep") && error.to_string().contains("sed -n"),
        "the refusal names a next step: {error}"
    );
}

#[test]
fn grep_respects_gitignore_and_supports_modes() {
    let fixture = setup();
    write(&fixture, ".gitignore", "ignored/\n");
    write(
        &fixture,
        "src/main.rs",
        "fn main() {\n    let needle = 1;\n}\n",
    );
    write(&fixture, "ignored/secret.txt", "needle in ignored\n");
    write(&fixture, "notes.md", "Needle upper\n");

    let output = call(&fixture, "grep", json!({"pattern": "needle"})).expect("grep");
    assert!(output.contains("src/main.rs:2:"), "{output}");
    assert!(!output.contains("ignored"), "{output}");
    assert!(!output.contains("notes.md"), "{output}");

    let insensitive = call(
        &fixture,
        "grep",
        json!({"pattern": "needle", "case_insensitive": true}),
    )
    .expect("grep case");
    assert!(insensitive.contains("notes.md:1:"), "{insensitive}");

    let files = call(
        &fixture,
        "grep",
        json!({"pattern": "needle", "output_mode": "files"}),
    )
    .expect("files mode");
    assert_eq!(files.trim(), "src/main.rs");

    let counts = call(
        &fixture,
        "grep",
        json!({"pattern": "needle", "output_mode": "count"}),
    )
    .expect("count mode");
    assert_eq!(counts.trim(), "src/main.rs:1");

    let context =
        call(&fixture, "grep", json!({"pattern": "needle", "context": 1})).expect("context");
    assert!(context.contains("src/main.rs:1:fn main"), "{context}");
    assert!(context.contains("src/main.rs:3:}"), "{context}");
}

#[test]
fn grep_refuses_a_parameter_it_does_not_have() {
    let fixture = setup();
    write(&fixture, "dots.txt", "a.c\nabc\n");
    let error = call(&fixture, "grep", json!({"pattern": "a.c", "fixed": true}))
        .expect_err("fixed is not a grep parameter");
    assert!(error.to_string().contains("fixed"), "{error}");
}

#[test]
fn grep_records_seen_lines_for_edit() {
    let fixture = setup();
    let content = "alpha\nneedle here\ngamma\n";
    let path = write(&fixture, "seen.txt", content);
    let tag = content_tag(content.as_bytes());
    call(&fixture, "grep", json!({"pattern": "needle"})).expect("grep");

    let patch = format!("[{}#{tag}]\nPUT 2.=2:\n+replaced\n", path.display());
    let output = call(&fixture, "edit", json!({"input": patch})).expect("edit seen line");
    assert!(output.contains("updated successfully"), "{output}");
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "alpha\nreplaced\ngamma\n"
    );

    let other = write(&fixture, "unseen.txt", "one\ntwo\nthree\n");
    let other_tag = content_tag(b"one\ntwo\nthree\n");
    call(&fixture, "grep", json!({"pattern": "two"})).expect("grep");
    let patch = format!("[{}#{other_tag}]\nPUT 3.=3:\n+THREE\n", other.display());
    let error = call(&fixture, "edit", json!({"input": patch})).expect_err("unseen line");
    assert!(error.to_string().contains("did not show"), "{error}");
}

#[test]
fn edit_replaces_and_returns_new_tag() {
    let fixture = setup();
    let path = write(&fixture, "edit.txt", "one\ntwo\nthree\n");
    let output = read(&fixture, &path, 1, 0);
    let tag = tag_of(&output);
    let patch = format!("[{}#{tag}]\nPUT 2.=2:\n+TWO\n", path.display());
    let reply = call(&fixture, "edit", json!({"input": patch})).expect("edit");
    assert!(
        reply.starts_with(&format!("[{}#", path.display())),
        "{reply}"
    );
    assert!(reply.contains("updated successfully (3 lines)"), "{reply}");
    assert_eq!(fs::read_to_string(&path).unwrap(), "one\nTWO\nthree\n");
    assert_eq!(tag_of(&reply), content_tag(b"one\nTWO\nthree\n"));
    assert!(reply.contains("TWO"), "{reply}");
    assert!(reply.lines().any(|line| line == "1\u{2192}one"), "{reply}");
    assert!(reply.lines().any(|line| line == "2\u{2192}TWO"), "{reply}");
}

#[test]
fn edit_accepts_bracketed_route_paths() {
    let fixture = setup();
    let path = write(&fixture, "routes/[slug]/page.txt", "one\ntwo\n");
    let tag = tag_of(&read(&fixture, &path, 1, 0));
    let patch = format!("[{}#{tag}]\nPUT 2.=2:\n+TWO\n", path.display());
    call(&fixture, "edit", json!({"input": patch})).expect("bracketed path");
    assert_eq!(fs::read_to_string(&path).unwrap(), "one\nTWO\n");
}

#[test]
fn edit_applies_all_ops_against_original_numbering() {
    let fixture = setup();
    let path = write(&fixture, "ops.txt", "a\nb\nc\n");
    let tag = tag_of(&read(&fixture, &path, 1, 0));
    let patch = format!(
        "[{}#{tag}]\nCUT 1\nPUT <2:\n+X\nPUT >2:\n+Y\nPUT 3.=3:\n+CC\nPUT >$:\n+Z\n",
        path.display()
    );
    let reply = call(&fixture, "edit", json!({"input": patch})).expect("edit all ops");
    assert!(reply.contains("updated successfully"), "{reply}");
    assert_eq!(fs::read_to_string(&path).unwrap(), "X\nb\nY\nCC\nZ\n");
}

#[test]
fn edit_refuses_stale_tags_with_current_lines() {
    let fixture = setup();
    let path = write(&fixture, "stale.txt", "one\ntwo\n");
    let old_tag = tag_of(&read(&fixture, &path, 1, 0));
    fs::write(&path, "one\nchanged\n").expect("external change");
    let patch = format!("[{}#{old_tag}]\nPUT 1.=1:\n+X\n", path.display());
    let error = call(&fixture, "edit", json!({"input": patch})).expect_err("stale");
    let message = error.to_string();
    assert!(message.contains("stale tag"), "{message}");
    assert!(message.contains("changed"), "{message}");
    assert!(
        message.lines().any(|line| line == "2\u{2192}changed"),
        "{message}"
    );
    assert!(
        message.contains(&content_tag(b"one\nchanged\n")),
        "{message}"
    );
}

#[test]
fn edit_rebases_stale_tag_when_change_is_distant() {
    let fixture = setup();
    let path = write(&fixture, "rebase.txt", "one\ntwo\nthree\nfour\nfive\n");
    let old_tag = tag_of(&read(&fixture, &path, 1, 0));
    fs::write(&path, "zero\none\ntwo\nthree\nfour\nfive\n").expect("external insert at top");
    let patch = format!("[{}#{old_tag}]\nPUT 5.=5:\n+FIVE\n", path.display());
    let reply = call(&fixture, "edit", json!({"input": patch})).expect("rebased edit");
    assert!(reply.contains("Warnings: tag"), "{reply}");
    assert!(reply.contains("lines shifted by +1"), "{reply}");
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "zero\none\ntwo\nthree\nfour\nFIVE\n"
    );
}

#[test]
fn edit_refuses_unseen_and_overlapping_ops() {
    let fixture = setup();
    let path = write(&fixture, "lines.txt", "1\n2\n3\n4\n");
    let tag = tag_of(&read(&fixture, &path, 1, 1));
    let unseen = format!("[{}#{tag}]\nPUT 1.=1:\n+X\nPUT 3.=3:\n+Z\n", path.display());
    let error = call(&fixture, "edit", json!({"input": unseen})).expect_err("unseen");
    assert!(error.to_string().contains("did not show"), "{error}");

    let tag = tag_of(&read(&fixture, &path, 1, 0));
    let overlap = format!("[{}#{tag}]\nPUT 1.=3:\n+A\nPUT 2.=4:\n+B\n", path.display());
    let error = call(&fixture, "edit", json!({"input": overlap})).expect_err("overlap");
    assert!(error.to_string().contains("overlap"), "{error}");
}

#[test]
fn edit_rejects_bad_grammar() {
    let fixture = setup();
    let path = write(&fixture, "grammar.txt", "one\n");
    let tag = tag_of(&read(&fixture, &path, 1, 0));

    let missing = format!("[{}#{tag}]\n", path.display());
    let error = call(&fixture, "edit", json!({"input": missing})).expect_err("no ops");
    assert!(error.to_string().contains("no operations"), "{error}");

    let placeholder = format!("[{}#TAG]\nPUT 1.=1:\n+x\n", path.display());
    let error = call(&fixture, "edit", json!({"input": placeholder})).expect_err("placeholder");
    assert!(error.to_string().contains("four hex digits"), "{error}");

    let no_body = format!("[{}#{tag}]\nPUT 1.=1:\n", path.display());
    let error = call(&fixture, "edit", json!({"input": no_body})).expect_err("no body");
    assert!(error.to_string().contains("body line"), "{error}");

    let body_on_op = format!("[{}#{tag}]\nPUT 1.=1: x\n", path.display());
    let error = call(&fixture, "edit", json!({"input": body_on_op})).expect_err("body on op");
    assert!(error.to_string().contains("unexpected line"), "{error}");
}

#[test]
fn bash_merges_output_and_reports_exit_code() {
    let fixture = setup();
    let output = call(
        &fixture,
        "bash",
        json!({"command": "echo hello; echo oops >&2; exit 3"}),
    )
    .expect("bash");
    assert!(output.contains("exit code: 3"), "{output}");
    assert!(output.contains("hello"), "{output}");
    assert!(output.contains("oops"), "{output}");
}

#[test]
fn bash_tells_its_command_which_session_it_runs_in() {
    let fixture = setup();
    let output = call(
        &fixture,
        "bash",
        json!({"command": "printf %s \"$WICK_SESSION_DIR\""}),
    )
    .expect("bash");
    let session_dir = fixture.toolbox.spill_dir().parent().unwrap();
    assert!(
        output.contains(&session_dir.display().to_string()),
        "{output}"
    );
}

#[test]
fn bash_timeout_kills_process_group() {
    let fixture = setup();
    let started = std::time::Instant::now();
    let output = call(
        &fixture,
        "bash",
        json!({"command": "sleep 5", "timeout": 1}),
    )
    .expect("bash timeout");
    assert!(output.starts_with("timeout after 1s"), "{output}");
    assert!(started.elapsed() < std::time::Duration::from_secs(4));
}

/// Whether `pid` has exited: gone from /proc, or a zombie nobody has reaped yet.
#[cfg(target_os = "linux")]
fn process_is_dead(pid: i32) -> bool {
    match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        Err(_) => true,
        Ok(stat) => stat
            .rsplit_once(')')
            .and_then(|(_, rest)| rest.trim_start().chars().next())
            .is_some_and(|state| state == 'Z'),
    }
}

#[cfg(target_os = "linux")]
#[test]
fn bash_kills_a_detached_child_left_after_the_command_exits() {
    let fixture = setup();
    let output = call(
        &fixture,
        "bash",
        json!({"command": "sleep 30 >/dev/null 2>&1 & echo $!; echo done"}),
    )
    .expect("bash detached sleeper");
    let pid: i32 = output
        .lines()
        .find_map(|line| line.trim().parse().ok())
        .expect("pid line");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while !process_is_dead(pid) && std::time::Instant::now() < deadline {
        std::thread::yield_now();
    }
    let dead = process_is_dead(pid);
    let _ = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status();
    assert!(dead, "detached sleeper {pid} outlived bash: {output}");
}

#[test]
fn bash_cat_feeds_seen_lines() {
    let fixture = setup();
    let content = "one\ntwo\nthree\n";
    let path = write(&fixture, "cat.txt", content);
    call(&fixture, "bash", json!({"command": "cat cat.txt"})).expect("bash cat");
    let tag = content_tag(content.as_bytes());
    let patch = format!("[{}#{tag}]\nPUT 3.=3:\n+THREE\n", path.display());
    let reply = call(&fixture, "edit", json!({"input": patch})).expect("edit after cat");
    assert!(reply.contains("updated successfully"), "{reply}");
}

#[test]
fn bash_views_feed_only_the_lines_they_printed() {
    let fixture = setup();
    let content = "foo1\nbar2\nfoo3\nbar4\nfoo5\n";
    let path = write(&fixture, "views.txt", content);
    let tag = content_tag(content.as_bytes());
    let patch = |line: u32| format!("[{}#{tag}]\nPUT {line}.={line}:\n+X\n", path.display());
    for command in [
        "grep -n -v foo views.txt",
        "cat views.txt | head -2",
        "grep -n 'foo1\\|bar5' views.txt",
        "grep -n -A 1 foo1 views.txt",
        "grep -rn foo views.txt",
        "grep -n nomatch views.txt",
    ] {
        let _ = call(&fixture, "bash", json!({"command": command}));
        let error = call(&fixture, "edit", json!({"input": patch(5)})).expect_err(command);
        assert!(
            error.to_string().contains("did not show"),
            "{command}: {error}"
        );
    }
    call(
        &fixture,
        "bash",
        json!({"command": "grep -n foo3 views.txt"}),
    )
    .expect("grep");
    let reply = call(&fixture, "edit", json!({"input": patch(3)})).expect("edit shown line");
    assert!(reply.contains("updated successfully"), "{reply}");
}

#[test]
fn background_start_wait_read_list_and_stop() {
    let fixture = setup();
    let started = call(
        &fixture,
        "bash",
        json!({"command": "echo first; sleep 0.3; echo last", "background": true}),
    )
    .expect("background start");
    assert!(started.contains("started background command"), "{started}");
    assert!(started.contains("first"), "{started}");
    let id = started
        .split_whitespace()
        .nth(3)
        .expect("handle")
        .to_string();

    let waited = call(&fixture, "background", json!({"action": "wait", "id": id})).expect("wait");
    assert!(waited.contains("exited (0)"), "{waited}");

    let log = call(&fixture, "background", json!({"action": "read", "id": id})).expect("read");
    assert!(log.contains("last"), "{log}");
    assert!(log.contains("[next offset:"), "{log}");

    let listed = call(&fixture, "background", json!({"action": "list"})).expect("list");
    assert!(listed.contains(&id), "{listed}");
    assert!(listed.contains("exited(0)"), "{listed}");

    let stopped = call(
        &fixture,
        "bash",
        json!({"command": "sleep 10", "background": true}),
    )
    .expect("stop start");
    let stop_id = stopped
        .split_whitespace()
        .nth(3)
        .expect("handle")
        .to_string();
    let stopped = call(
        &fixture,
        "background",
        json!({"action": "stop", "id": stop_id}),
    )
    .expect("stop");
    assert!(stopped.contains("stopped"), "{stopped}");
}

#[test]
fn mcp_serves_tools_and_errors() {
    let fixture = setup();

    write(&fixture, "mcp.txt", "hello\n");
    let server = McpServer::new(fixture.toolbox.clone());
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");

    let names: Vec<String> = server
        .tools()
        .into_iter()
        .map(|tool| tool.name.to_string())
        .collect();
    assert_eq!(names, vec!["execute"]);
    let found = runtime
        .block_on(fixture.toolbox.call(
            "find",
            &json!({"query": "hello", "grep_keywords": ["hello"]}),
        ))
        .expect("find");
    assert!(found.contains("mcp.txt"), "{found}");
    let bridged = runtime
        .block_on(fixture.toolbox.call(
            "execute",
            &json!({"code": "import tools\nprint(tools.find(query='hello', grep_keywords=['hello']))"}),
        ))
        .expect("execute find");
    assert!(bridged.contains("mcp.txt"), "{bridged}");

    for (name, args, expected) in [
        (
            "read",
            json!({"path": "mcp.txt"}),
            "read is not a standalone MCP tool; call tools.read(...) inside execute",
        ),
        (
            "compress",
            json!({}),
            "compress is a proxy tool; call it directly rather than through the tools MCP server",
        ),
        ("build", json!({}), "unknown tool: build"),
    ] {
        let call = runtime
            .block_on(server.call(name, Some(serde_json::from_value(args).expect("arguments"))));
        let call = serde_json::to_value(call).expect("call result");
        assert_eq!(call["isError"], true, "{name}: {call:?}");
        assert!(
            call["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains(expected),
            "{name}: {call:?}"
        );
    }
}

#[test]
fn background_survives_a_daemon_restart_by_pid_adoption() {
    let fixture = setup();
    let started = call(
        &fixture,
        "bash",
        json!({"command": "sleep 30", "background": true}),
    )
    .expect("background start");
    let id = started
        .split_whitespace()
        .nth(3)
        .expect("handle")
        .to_string();

    let config = ToolConfig::new(&fixture.root, fixture.toolbox.spill_dir());
    let restarted = Toolbox::new(config).expect("restarted toolbox");
    let list = futures_lite_block(restarted.call("background", &json!({"action": "list"})));
    assert!(list.contains(&id), "{list}");
    assert!(list.contains("running"), "{list}");

    let read =
        futures_lite_block(restarted.call("background", &json!({"action": "read", "id": id})));
    assert!(read.contains("[next offset:"), "{read}");

    let stopped =
        futures_lite_block(restarted.call("background", &json!({"action": "stop", "id": id})));
    assert!(stopped.contains("stopped"), "{stopped}");
}

#[test]
fn seen_lines_survive_a_restart() {
    let fixture = setup();
    let path = write(&fixture, "seen.txt", "alpha\nbeta\n");
    let shown = read(&fixture, &path, 1, 0);
    let tag = tag_of(&shown);

    let config = ToolConfig::new(&fixture.root, fixture.toolbox.spill_dir());
    let restarted = Toolbox::new(config).expect("restarted toolbox");
    let patch = format!("[{}#{}]\nPUT 2.=2:\n+changed\n", path.display(), tag);
    let output = futures_lite_block(restarted.call("edit", &json!({"input": patch})));
    assert!(output.contains("updated successfully"), "{output}");
    assert_eq!(fs::read_to_string(&path).unwrap(), "alpha\nchanged\n");
}

fn restart_with_meta(fixture: &Fixture, id: &str, field: &str) -> (String, String) {
    let meta_path = fixture.toolbox.spill_dir().join(format!("{id}.json"));
    let mut meta: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&meta_path).unwrap()).unwrap();
    meta[field] = serde_json::Value::String("different".into());
    fs::write(&meta_path, serde_json::to_string(&meta).unwrap()).unwrap();
    let config = ToolConfig::new(&fixture.root, fixture.toolbox.spill_dir());
    let restarted = Toolbox::new(config).expect("restarted toolbox");
    let list = futures_lite_block(restarted.call("background", &json!({"action": "list"})));
    let stop =
        futures_lite_block(restarted.call("background", &json!({"action": "stop", "id": id})));
    (list, stop)
}

fn kill_group(pid: &str) {
    let _ = std::process::Command::new("kill")
        .args(["-9", "--", &format!("-{pid}")])
        .status();
}

#[test]
fn background_rejects_a_mismatched_start_time() {
    let fixture = setup();
    let started = call(
        &fixture,
        "bash",
        json!({"command": "sleep 30", "background": true}),
    )
    .expect("background start");
    let id = started.split_whitespace().nth(3).unwrap().to_string();
    let (list, stop) = restart_with_meta(&fixture, &id, "start_time");
    assert!(list.contains(&id), "{list}");
    assert!(list.contains("lost"), "{list}");
    assert!(stop.contains("not killed"), "{stop}");
    let pid = list
        .split("pid ")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap();
    kill_group(pid);
}

#[test]
fn background_rejects_a_mismatched_boot_id() {
    let fixture = setup();
    let started = call(
        &fixture,
        "bash",
        json!({"command": "sleep 30", "background": true}),
    )
    .expect("background start");
    let id = started.split_whitespace().nth(3).unwrap().to_string();
    let (list, stop) = restart_with_meta(&fixture, &id, "boot_id");
    assert!(list.contains("lost"), "{list}");
    assert!(stop.contains("not killed"), "{stop}");
    let pid = list
        .split("pid ")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .unwrap();
    kill_group(pid);
}

#[test]
fn an_exit_while_down_notices_exactly_once() {
    let fixture = setup();
    let started = call(
        &fixture,
        "bash",
        json!({"command": "true", "background": true}),
    )
    .expect("background start");
    let pid = started
        .split("pid ")
        .nth(1)
        .and_then(|rest| rest.split(')').next())
        .expect("pid");
    wait_until_exited(pid);

    let config = ToolConfig::new(&fixture.root, fixture.toolbox.spill_dir());
    let restarted = Toolbox::new(config.clone()).expect("restarted toolbox");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let notices = runtime.block_on(restarted.background().take_notices());
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(notices[0].contains("exited (0)"), "{notices:?}");

    let again = Toolbox::new(config).expect("third toolbox");
    let notices = runtime.block_on(again.background().take_notices());
    assert!(notices.is_empty(), "{notices:?}");
}

#[test]
fn a_job_without_a_sidecar_falls_back_to_code_unknown() {
    let fixture = setup();
    let started = call(
        &fixture,
        "bash",
        json!({"command": "true", "background": true}),
    )
    .expect("background start");
    let id = started
        .split_whitespace()
        .nth(3)
        .expect("job id")
        .to_string();
    let pid = started
        .split("pid ")
        .nth(1)
        .and_then(|rest| rest.split(')').next())
        .expect("pid");
    wait_until_exited(pid);
    fs::remove_file(fixture.toolbox.spill_dir().join(format!("{id}.exit"))).expect("sidecar");

    let config = ToolConfig::new(&fixture.root, fixture.toolbox.spill_dir());
    let restarted = Toolbox::new(config).expect("restarted toolbox");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let notices = runtime.block_on(restarted.background().take_notices());
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(notices[0].contains("exited (code unknown)"), "{notices:?}");
}

#[test]
fn execute_background_reports_the_python_exit_code() {
    let fixture = setup();
    let started = call(
        &fixture,
        "execute",
        json!({"code": "import sys; sys.exit(2)", "background": true}),
    )
    .expect("background execute");
    let id = started
        .split_whitespace()
        .nth(3)
        .expect("job id")
        .to_string();
    let waited = call(
        &fixture,
        "background",
        json!({"action": "wait", "id": id, "timeout": 20}),
    )
    .expect("wait");
    assert_eq!(waited, "exited (2)\n");
}
fn wait_until_exited(pid: &str) {
    let path = format!("/proc/{pid}/stat");
    for _ in 0..100_000 {
        let Ok(stat) = fs::read_to_string(&path) else {
            return;
        };
        let state = stat
            .rfind(')')
            .and_then(|end| stat[end + 1..].split_whitespace().next());
        if state == Some("Z") {
            return;
        }
        std::thread::yield_now();
    }
    panic!("process {pid} did not become a zombie");
}

fn fixture_with_env_file(content: &str) -> Fixture {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("project");
    fs::create_dir(&root).expect("project root");
    let spill = dir.path().join("spill");
    let env_file = dir.path().join("env");
    fs::write(&env_file, content).expect("env file");
    let config = ToolConfig {
        env_file: Some(env_file),
        ..ToolConfig::new(&root, spill)
    };
    let toolbox = Arc::new(Toolbox::new(config).expect("toolbox"));
    Fixture {
        _dir: dir,
        root,
        toolbox,
    }
}

#[test]
fn a_saved_tool_key_reaches_the_tool_without_any_environment() {
    let dir = tempfile::tempdir().unwrap();
    let root_dir = dir.path().join("project");
    fs::create_dir(&root_dir).expect("project root");
    let keys = dir.path().join("tool-keys.json");
    fs::write(&keys, r#"{"EXA_API_KEY":"from-file"}"#).expect("keys file");
    let config = ToolConfig {
        tool_keys_file: Some(keys),
        ..ToolConfig::new(&root_dir, dir.path().join("spill"))
    };
    let toolbox = Toolbox::new(config).expect("toolbox");
    assert_eq!(
        toolbox.tool_key("EXA_API_KEY"),
        Some("from-file".to_string())
    );
    assert_eq!(toolbox.tool_key("BRAVE_API_KEY"), None);
}

#[test]
fn bash_loads_the_runtime_env_file_on_every_command() {
    let fixture = fixture_with_env_file("export WICK_TEST_TOKEN=abc\n");
    let output = call(
        &fixture,
        "bash",
        json!({"command": "printf %s \"$WICK_TEST_TOKEN\""}),
    )
    .expect("bash env");
    assert!(output.contains("abc"), "{output}");
}

#[test]
fn project_env_reaches_bash_after_the_global_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("project");
    fs::create_dir(&root).expect("project root");
    let env_file = dir.path().join("env");
    fs::write(
        &env_file,
        "export WICK_TEST_TOKEN=global\nexport WICK_ONLY_GLOBAL=g\n",
    )
    .expect("env file");
    let config = ToolConfig {
        env_file: Some(env_file),
        project_env: BTreeMap::from([
            ("WICK_TEST_TOKEN".to_string(), "project".to_string()),
            ("WICK_ONLY_PROJECT".to_string(), "p'q".to_string()),
            ("BAD; echo INJECTED".to_string(), "x".to_string()),
        ]),
        ..ToolConfig::new(&root, dir.path().join("spill"))
    };
    let fixture = Fixture {
        toolbox: Arc::new(Toolbox::new(config).expect("toolbox")),
        root,
        _dir: dir,
    };
    let output = call(
        &fixture,
        "bash",
        json!({"command": "printf %s \"$WICK_TEST_TOKEN $WICK_ONLY_GLOBAL $WICK_ONLY_PROJECT\""}),
    )
    .expect("bash env");
    assert!(output.ends_with("project g p'q"), "{output}");
    assert!(!output.contains("INJECTED"), "{output}");
}

#[test]
fn background_loads_the_runtime_env_file_too() {
    let fixture = fixture_with_env_file("export WICK_TEST_TOKEN=abc\n");
    let started = call(
        &fixture,
        "bash",
        json!({"command": "printf %s \"$WICK_TEST_TOKEN\"", "background": true}),
    )
    .expect("background env");
    assert!(started.contains("abc"), "{started}");
}

#[test]
fn bash_tool_blocks_the_agent_browser_cli() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("project");
    fs::create_dir(&root).expect("project root");
    let spill = dir.path().join("spill");
    let config = ToolConfig {
        env_file: None,
        ..ToolConfig::new(&root, spill)
    };
    let fixture = Fixture {
        toolbox: Arc::new(Toolbox::new(config).expect("toolbox")),
        root,
        _dir: dir,
    };
    let direct = output(
        &fixture,
        "bash",
        json!({"command": "agent-browser open http://127.0.0.1:1"}),
    );
    let data = direct.data.as_ref().expect("bash data");
    assert_eq!(data["code"], 127);
    assert_eq!(data["ok"], false);
    assert_eq!(data["timed_out"], false);
    assert_eq!(data["signal"], serde_json::Value::Null);
    assert_eq!(data["stdout"], "");
    assert_eq!(data["stderr"], "use browser-python in execute\n");

    let chained = output(
        &fixture,
        "bash",
        json!({"command": "agent-browser open http://127.0.0.1:1; echo after"}),
    );
    let data = chained.data.as_ref().expect("bash data");
    assert_eq!(data["code"], 0);
    assert_eq!(data["stdout"], "after\n");
    assert_eq!(data["stderr"], "use browser-python in execute\n");
}

#[test]
fn bash_routes_python_to_execute() {
    let fixture = setup();
    let error = call(
        &fixture,
        "bash",
        json!({"command": "python3 -c 'print(1)'"}),
    )
    .expect_err("python -c");
    assert!(error.to_string().contains("Blocked:"), "{error}");
    assert!(error.to_string().contains("execute tool"), "{error}");
    let heredoc = call(
        &fixture,
        "bash",
        json!({"command": "python3 <<'PY'\nprint(1)\nPY"}),
    )
    .expect_err("python heredoc");
    assert!(heredoc.to_string().contains("execute tool"), "{heredoc}");
}

#[test]
fn bash_leaves_ordinary_python_runs_alone() {
    let fixture = setup();
    let output =
        call(&fixture, "bash", json!({"command": "python3 --version"})).expect("python version");
    assert!(output.contains("Python"), "{output}");
}

#[test]
fn bash_routes_in_place_editors_to_edit() {
    let fixture = setup();
    write(&fixture, "notes.txt", "one\n");
    for command in [
        "sed -i 's/one/two/' notes.txt",
        "perl -pi -e 's/one/two/' notes.txt",
        "awk -i inplace '{print}' notes.txt",
    ] {
        let error = call(&fixture, "bash", json!({"command": command})).expect_err(command);
        assert!(
            error.to_string().contains("edit tool"),
            "{command}: {error}"
        );
    }
    assert_eq!(
        fs::read_to_string(fixture.root.join("notes.txt")).unwrap(),
        "one\n"
    );
}

#[test]
fn bash_routes_file_writes_to_write_and_leaves_quoted_arrows_alone() {
    let fixture = setup();
    let error =
        call(&fixture, "bash", json!({"command": "echo hi > out.txt"})).expect_err("redirect");
    assert!(error.to_string().contains("write tool"), "{error}");
    assert!(!fixture.root.join("out.txt").exists());
    let error = call(
        &fixture,
        "bash",
        json!({"command": "echo hi | tee out.txt"}),
    )
    .expect_err("tee");
    assert!(error.to_string().contains("write tool"), "{error}");
    let output = call(
        &fixture,
        "bash",
        json!({"command": "echo 'a -> b'; ls missing 2>/dev/null; true"}),
    )
    .expect("quoted arrow");
    assert!(output.contains("a -> b"), "{output}");
}

#[test]
fn bash_refuses_tee_only_for_typed_text() {
    let fixture = setup();
    for command in ["printf x | tee out.txt", "cat notes.txt | tee out.txt"] {
        call(&fixture, "bash", json!({"command": command})).expect_err(command);
    }
    let output = call(
        &fixture,
        "bash",
        json!({"command": "sh -c 'echo built' | tee build.log"}),
    )
    .expect("captured output");
    assert!(output.contains("built"), "{output}");
    assert!(fixture.root.join("build.log").exists());
    call(&fixture, "bash", json!({"command": "grep -rn tee ."})).expect("word tee in a pattern");
}

#[test]
fn bash_routes_long_running_commands_to_background() {
    let fixture = setup();
    for command in ["nohup sleep 1", "sleep 5 &"] {
        let error = call(&fixture, "bash", json!({"command": command})).expect_err(command);
        assert!(
            error.to_string().contains("background tool"),
            "{command}: {error}"
        );
    }
    call(&fixture, "bash", json!({"command": "true && true"})).expect("plain chain");
}

#[test]
fn max_call_secs_caps_every_blocking_wait_below_the_harness_limit() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("project");
    fs::create_dir(&root).expect("project root");
    let config = ToolConfig {
        max_call_secs: Some(1),
        ..ToolConfig::new(&root, dir.path().join("spill"))
    };
    let fixture = Fixture {
        toolbox: Arc::new(Toolbox::new(config).expect("toolbox")),
        root,
        _dir: dir,
    };

    let output = call(
        &fixture,
        "bash",
        json!({"command": "sleep 5", "timeout": 600}),
    )
    .unwrap();
    assert!(output.starts_with("timeout after 1s"), "{output}");

    let started = call(
        &fixture,
        "bash",
        json!({"command": "sleep 5", "background": true}),
    )
    .unwrap();
    let id = started.split_whitespace().nth(3).unwrap().to_string();
    let waited = call(
        &fixture,
        "background",
        json!({"action": "wait", "id": id, "timeout": 600}),
    )
    .unwrap();
    assert!(waited.starts_with("timeout after 1s"), "{waited}");
    call(&fixture, "background", json!({"action": "stop", "id": id})).unwrap();
}

/// A script's `read` of an image must reach the model as an image block, like a direct `read`.
#[test]
fn execute_script_image_read_becomes_an_image_content_block() {
    let fixture = setup();
    fs::write(fixture.root.join("pic.png"), b"\x89PNG\r\n\x1a\nfake").expect("image");
    let runtime = tokio::runtime::Runtime::new().expect("runtime");
    let server = McpServer::new(Arc::clone(&fixture.toolbox));
    let result = runtime.block_on(
        server.call(
            "execute",
            Some(
                serde_json::from_value(
                    json!({"code": "import tools\nprint(tools.read(path='pic.png'))"}),
                )
                .unwrap(),
            ),
        ),
    );
    let value = serde_json::to_value(result).unwrap();
    assert_eq!(value["isError"], false, "{value:?}");
    let image = value["content"]
        .as_array()
        .unwrap()
        .iter()
        .find(|block| block["type"] == "image")
        .unwrap_or_else(|| panic!("no image block in {value:?}"));
    assert_eq!(image["mimeType"], "image/png", "{image:?}");
    assert!(
        image["data"].as_str().unwrap().starts_with("iVBORw0KGg"),
        "{image:?}"
    );
}

struct Skills {
    fixture: Fixture,
    global: PathBuf,
}

fn skills_fixture() -> Skills {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path().join("project");
    fs::create_dir(&root).expect("project root");
    fs::create_dir_all(root.join(".agents/skills")).expect("project skills");
    let global = dir.path().join("home/.agents/skills");
    fs::create_dir_all(&global).expect("global skills");
    let config = ToolConfig {
        global_skills: Some(global.clone()),
        ..ToolConfig::new(&root, dir.path().join("spill"))
    };
    let toolbox = Arc::new(Toolbox::new(config).expect("toolbox"));
    Skills {
        fixture: Fixture {
            _dir: dir,
            root,
            toolbox,
        },
        global,
    }
}

fn hand_skill(dir: &Path, name: &str, origin: Option<&str>, body: &str) -> PathBuf {
    let folder = dir.join(name);
    fs::create_dir_all(&folder).expect("skill folder");
    let origin = origin
        .map(|origin| format!("metadata:\n  origin: {origin}\n"))
        .unwrap_or_default();
    fs::write(
        folder.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: the {name} skill\n{origin}---\n{body}"),
    )
    .expect("skill file");
    folder.join("SKILL.md")
}

fn usage_lines(root: &Path) -> Vec<String> {
    fs::read_to_string(root.join(".usage.jsonl"))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

#[test]
fn read_shows_the_root_named_skill_path() {
    let skills = skills_fixture();
    hand_skill(&skills.global, "ember-flow", Some("agent"), "# flow\n");
    let first = output(
        &skills.fixture,
        "read",
        json!({"path": "wick://skills/ember-flow"}),
    );
    assert!(
        first
            .text
            .contains("[wick://skills/global/ember-flow/SKILL.md#"),
        "got: {}",
        first.text
    );
    let folder = fs::canonicalize(skills.global.join("ember-flow")).expect("skill folder");
    let folder_line = format!("Folder: {}\n", folder.display());
    assert!(first.text.contains(&folder_line), "got: {}", first.text);

    let second = output(
        &skills.fixture,
        "read",
        json!({"path": "wick://skills/ember-flow"}),
    );
    assert!(
        second.text.contains("unchanged; already shown"),
        "got: {}",
        second.text
    );
    assert!(second.text.contains(&folder_line), "got: {}", second.text);
    assert!(
        second
            .data
            .as_ref()
            .and_then(|data| data["content"].as_str())
            .is_some_and(|content| content.contains("# flow")),
        "got: {:?}",
        second.data
    );
}

#[test]
fn a_symlinked_skill_folder_reads_then_edits_without_a_stale_tag() {
    let skills = skills_fixture();
    let folder = skills.fixture._dir.path().join("real");
    fs::create_dir_all(&folder).expect("real folder");
    let target = hand_skill(&folder, "linked", Some("agent"), "one\ntwo\n");
    std::os::unix::fs::symlink(
        target.parent().expect("skill folder"),
        skills.global.join("linked"),
    )
    .expect("symlink");

    let out = call(
        &skills.fixture,
        "read",
        json!({"path": "wick://skills/global/linked"}),
    )
    .expect("read symlinked skill");
    let tag = tag_of(&out);
    let edited = call(
        &skills.fixture,
        "edit",
        json!({"input": format!("[wick://skills/global/linked/SKILL.md#{tag}]\nPUT >$:\n+three")}),
    )
    .expect("edit symlinked skill");
    assert!(edited.contains("updated"), "got: {edited}");
    let text = fs::read_to_string(&target).expect("skill text");
    assert!(text.contains("three"), "{text}");
    let views: Vec<String> = usage_lines(&skills.global)
        .into_iter()
        .filter(|line| line.contains("\"view\""))
        .collect();
    assert!(
        views.iter().any(|line| line.contains("\"linked\"")),
        "{views:?}"
    );
}

#[test]
fn edit_refuses_a_human_skill_through_a_skill_path() {
    let skills = skills_fixture();
    hand_skill(&skills.global, "hand-made", None, "one\n");
    let out = call(
        &skills.fixture,
        "read",
        json!({"path": "wick://skills/global/hand-made"}),
    )
    .expect("read");
    let tag = tag_of(&out);
    let error = call(
        &skills.fixture,
        "edit",
        json!({"input": format!("[wick://skills/global/hand-made/SKILL.md#{tag}]\nPUT >$:\n+two")}),
    )
    .expect_err("human skill refused");
    assert!(
        error
            .to_string()
            .contains("only agent-origin skills change"),
        "{error}"
    );
}

#[test]
fn edit_and_write_refuse_the_short_form_and_name_the_root_named_form() {
    let skills = skills_fixture();
    hand_skill(&skills.global, "ember-flow", Some("agent"), "one\n");
    call(
        &skills.fixture,
        "read",
        json!({"path": "wick://skills/ember-flow"}),
    )
    .expect("read");

    let error = call(
        &skills.fixture,
        "edit",
        json!({"input": "[wick://skills/ember-flow/SKILL.md#0000]\nPUT 1.=1:\n+x"}),
    )
    .expect_err("short form edit refused");
    let message = error.to_string();
    assert!(
        message.contains("wick://skills/global/<name>/"),
        "{message}"
    );
    assert!(
        message.contains("wick://skills/project/<name>/"),
        "{message}"
    );

    let error = call(
        &skills.fixture,
        "write",
        json!({"path": "wick://skills/ember-flow/SKILL.md", "content": "x"}),
    )
    .expect_err("short form write refused");
    assert!(
        error.to_string().contains("wick://skills/global/<name>/"),
        "{error}"
    );
}

#[test]
fn write_creates_a_skill_with_agent_origin() {
    let skills = skills_fixture();
    call(
        &skills.fixture,
        "write",
        json!({
            "path": "wick://skills/project/fresh-one/SKILL.md",
            "content": "---\nname: fresh-one\ndescription: a fresh skill\n---\n# fresh\n"
        }),
    )
    .expect("create skill");
    let text = fs::read_to_string(
        skills
            .fixture
            .root
            .join(".agents/skills/fresh-one/SKILL.md"),
    )
    .expect("created skill");
    assert!(text.contains("origin: agent"), "{text}");
    let ops: Vec<String> = usage_lines(&skills.fixture.root.join(".agents/skills"))
        .into_iter()
        .filter(|line| line.contains("\"create\""))
        .collect();
    assert_eq!(ops.len(), 1, "{ops:?}");
}

#[test]
fn write_refuses_reserved_and_taken_names_and_a_support_file_without_skill_md() {
    let skills = skills_fixture();
    hand_skill(&skills.global, "taken", Some("agent"), "one\n");

    let error = call(
        &skills.fixture,
        "write",
        json!({"path": "wick://skills/global/global/SKILL.md", "content": "x"}),
    )
    .expect_err("reserved name");
    assert!(error.to_string().contains("reserved"), "{error}");

    let error = call(
        &skills.fixture,
        "write",
        json!({
            "path": "wick://skills/project/taken/SKILL.md",
            "content": "---\nname: taken\ndescription: again\n---\n"
        }),
    )
    .expect_err("name taken in the other root");
    assert!(error.to_string().contains("already exists"), "{error}");

    let error = call(
        &skills.fixture,
        "write",
        json!({
            "path": "wick://skills/global/empty-one/references/note.md",
            "content": "note"
        }),
    )
    .expect_err("support file with no SKILL.md");
    assert!(error.to_string().contains("SKILL.md"), "{error}");
}

#[test]
fn write_over_an_existing_skill_file_needs_a_read_first() {
    let skills = skills_fixture();
    let path = hand_skill(&skills.global, "grow", Some("agent"), "one\n");
    let text = fs::read_to_string(&path).expect("skill text");
    let error = call(
        &skills.fixture,
        "write",
        json!({"path": "wick://skills/global/grow/SKILL.md", "content": text}),
    )
    .expect_err("unread skill");
    assert!(
        error.to_string().contains("with read before changing it"),
        "{error}"
    );

    call(
        &skills.fixture,
        "read",
        json!({"path": "wick://skills/global/grow"}),
    )
    .expect("read");
    call(
        &skills.fixture,
        "write",
        json!({"path": "wick://skills/global/grow/SKILL.md", "content": text}),
    )
    .expect("read then write");
}

#[test]
fn a_disk_path_edit_of_a_human_skill_succeeds() {
    let skills = skills_fixture();
    let path = hand_skill(&skills.global, "hand-made", None, "one\n");
    let out = call(
        &skills.fixture,
        "read",
        json!({"path": path.display().to_string()}),
    )
    .expect("read by disk path");
    let tag = tag_of(&out);
    let edited = call(
        &skills.fixture,
        "edit",
        json!({"input": format!("[{}#{tag}]\nPUT >$:\n+two", path.display())}),
    )
    .expect("human skill by disk path");
    assert!(edited.contains("updated"), "got: {edited}");
}

#[test]
fn a_write_then_an_anchored_edit_of_the_same_skill_works() {
    let skills = skills_fixture();
    let written = call(
        &skills.fixture,
        "write",
        json!({
            "path": "wick://skills/project/fresh/SKILL.md",
            "content": "---\nname: fresh\ndescription: x\n---\n# fresh\n"
        }),
    )
    .expect("create");
    let tag = tag_of(&written);
    let edited = call(
        &skills.fixture,
        "edit",
        json!({"input": format!(
            "[wick://skills/project/fresh/SKILL.md#{tag}]\nPUT 7.=7:\n+# fresh and clear\n"
        )}),
    )
    .expect("anchored edit after write");
    assert!(edited.contains("updated"), "got: {edited}");
}

#[test]
fn a_stale_tag_edit_after_a_write_rebases_instead_of_refusing() {
    let skills = skills_fixture();
    let written = call(
        &skills.fixture,
        "write",
        json!({
            "path": "wick://skills/project/fresh/SKILL.md",
            "content": "---\nname: fresh\ndescription: x\n---\n# fresh\n"
        }),
    )
    .expect("create");
    let stale = tag_of(&written);
    fs::write(
        skills.fixture.root.join(".agents/skills/fresh/SKILL.md"),
        "---\nname: fresh\ndescription: x\nmetadata:\n  origin: agent\n---\n# fresh!\n",
    )
    .expect("the file changes behind the tool");
    let edited = call(
        &skills.fixture,
        "edit",
        json!({"input": format!(
            "[wick://skills/project/fresh/SKILL.md#{stale}]\nPUT 3.=3:\n+description: y\n"
        )}),
    )
    .expect("rebased edit after write");
    assert!(edited.contains("updated"), "got: {edited}");
}

#[test]
fn bash_exports_the_global_skills_root() {
    let skills = skills_fixture();
    let out = call(
        &skills.fixture,
        "bash",
        json!({"command": "printf %s \"$WICK_GLOBAL_SKILLS\""}),
    )
    .expect("bash");
    assert!(
        out.contains(&skills.global.display().to_string()),
        "got: {out}"
    );
}
