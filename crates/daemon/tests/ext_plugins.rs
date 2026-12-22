#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use api::plugins::PluginApiError;
use axum::body::{to_bytes, Body};
use axum::http::{Method, Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use tempfile::TempDir;
use tower::ServiceExt;
use wick_daemon::{Config, Daemon};

struct Harness {
    dir: TempDir,
    config_root: PathBuf,
    data_root: PathBuf,
    daemon: Daemon,
    port: u16,
    _listener: std::net::TcpListener,
}

fn config(dir: &Path, config_root: PathBuf) -> Config {
    Config {
        port: 0,
        host: "127.0.0.1".to_string(),
        data_root: dir.join("data"),
        config_root,
        global_skills: dir.join("home/.agents/skills"),
        upstream: None,
        allow_remote: false,
        idle_timeout: wick_daemon::idle::DEFAULT_IDLE_TIMEOUT,
        base_url: None,
    }
}

async fn harness() -> Harness {
    let dir = tempfile::tempdir().unwrap();
    let config_root = dir.path().join("config");
    let data_root = dir.path().join("data");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let daemon = Daemon::open(config(dir.path(), config_root.clone()))
        .await
        .unwrap();
    daemon.set_bound_port(port).unwrap();
    Harness {
        dir,
        config_root,
        data_root,
        daemon,
        port,
        _listener: listener,
    }
}

const MOCK: &str = r#"import http.server
import os
import sys
import time

mode = sys.argv[1] if len(sys.argv) > 1 else "serve"
flag = os.environ.get("FLAG_FILE")
if mode == "crash" or (flag and os.path.exists(flag)):
    print("mock crash line", file=sys.stderr, flush=True)
    sys.exit(1)
pid_file = os.environ.get("PID_FILE")
if pid_file:
    with open(pid_file, "a") as f:
        f.write(str(os.getpid()) + "\n")
capture = os.environ.get("CAPTURE_FILE")
if capture:
    with open(capture, "w") as f:
        f.write(os.environ.get("WICK_HOST_API", "") + "\n" + os.environ.get("CAPTURED_API", ""))
delay = float(os.environ.get("START_DELAY", "0"))
if delay > 0:
    time.sleep(delay)
if flag:
    import threading
    def watch_flag():
        while True:
            if os.path.exists(flag):
                print("mock crash line", file=sys.stderr, flush=True)
                os._exit(1)
            time.sleep(0.02)
    threading.Thread(target=watch_flag, daemon=True).start()
port = int(os.environ["WICK_PLUGIN_PORT"])
class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/health":
            self.send_response(200)
            self.end_headers()
            self.wfile.write(b"ok")
        else:
            self.send_response(404)
            self.end_headers()
    def log_message(self, *args):
        pass
print("mock stderr marker", file=sys.stderr, flush=True)
http.server.HTTPServer(("127.0.0.1", port), Handler).serve_forever()
"#;

fn mock_script(dir: &Path) -> PathBuf {
    let path = dir.join("mock_plugin.py");
    std::fs::write(&path, MOCK).unwrap();
    path
}

fn write_plugin(dir: &Path, manifest: &Value) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(
        dir.join("plugin.json"),
        serde_json::to_string_pretty(manifest).unwrap(),
    )
    .unwrap();
    dir.to_path_buf()
}

fn server_manifest(id: &str, script: &Path, lazy: bool, env: Value) -> Value {
    json!({
        "schemaVersion": 1,
        "id": id,
        "title": id,
        "version": "1.0.0",
        "server": {
            "command": ["python3", script.display().to_string(), "serve", "${WICK_PLUGIN_PORT}"],
            "healthPath": "/health",
            "lazy": lazy,
            "env": env
        }
    })
}

fn mcp_manifest(id: &str, title: &str) -> Value {
    json!({
        "schemaVersion": 1,
        "id": id,
        "title": title,
        "version": "1.0.0",
        "mcp": {
            "command": ["python3", "-c", "print('mcp')"],
            "env": {"PLUGIN_DIR": "${WICK_PLUGIN_DIR}", "ROOT": "${PROJECT_ROOT}"}
        },
        "ui": {"entry": "ui.js"}
    })
}

async fn send(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, String) {
    let mut builder = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(value) => {
            builder = builder.header("content-type", "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

async fn send_json(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let (status, text) = send(app, method, uri, body).await;
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

async fn add_external(app: &Router, dir: &Path) -> (StatusCode, Value) {
    send_json(
        app,
        Method::POST,
        "/api/plugins/external",
        Some(json!({"path": dir.display().to_string()})),
    )
    .await
}

async fn plugin_status(app: &Router, id: &str) -> Value {
    let (status, body) = send_json(app, Method::GET, "/api/plugins", None).await;
    assert_eq!(status, StatusCode::OK);
    body.as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .cloned()
        .unwrap_or(Value::Null)
}

async fn wait_for_state(app: &Router, id: &str, wanted: &str, timeout: Duration) -> Value {
    let deadline = Instant::now() + timeout;
    let mut tick = tokio::time::interval(Duration::from_millis(50));
    tick.tick().await;
    loop {
        let value = plugin_status(app, id).await;
        if value["state"] == wanted {
            return value;
        }
        if Instant::now() >= deadline {
            panic!("{id} did not reach {wanted}: {value}");
        }
        tick.tick().await;
    }
}

fn read_pids(path: &Path) -> Vec<u32> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| line.trim().parse::<u32>().ok())
        .collect()
}

fn alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

async fn wait_dead(pid: u32) {
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut tick = tokio::time::interval(Duration::from_millis(50));
    tick.tick().await;
    while alive(pid) {
        if Instant::now() >= deadline {
            panic!("process {pid} is still alive");
        }
        tick.tick().await;
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

#[tokio::test]
async fn manifest_validation_discovery_and_delete_rules() {
    let dir = tempfile::tempdir().unwrap();
    let config_root = dir.path().join("config");
    let plugins_root = config_root.join("plugins");
    write_plugin(
        &plugins_root.join("disc"),
        &mcp_manifest("disc-plugin", "Disc"),
    );
    write_plugin(
        &plugins_root.join("shared"),
        &mcp_manifest("shared-id", "Discovered"),
    );
    let explicit = write_plugin(
        &dir.path().join("explicit"),
        &mcp_manifest("shared-id", "Explicit"),
    );
    std::fs::create_dir_all(&config_root).unwrap();
    std::fs::write(
        config_root.join("plugins.json"),
        json!({
            "version": 1,
            "disabled": [],
            "external": [{"path": explicit.display().to_string(), "devMode": false}]
        })
        .to_string(),
    )
    .unwrap();
    let daemon = Daemon::open(config(dir.path(), config_root.clone()))
        .await
        .unwrap();
    let app = daemon.router();

    let (_, plugins) = send_json(&app, Method::GET, "/api/plugins", None).await;
    let list = plugins.as_array().unwrap();
    let shared = list.iter().find(|p| p["id"] == "shared-id").unwrap();
    assert_eq!(shared["manifest"]["title"], "Explicit");

    let (status, text) = send(
        &app,
        Method::DELETE,
        "/api/plugins/external/disc-plugin",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{text}");
    assert!(
        text.contains(&format!(
        "plugin 'disc-plugin' is discovered from {}; remove its directory or disable it instead",
        plugins_root.display()
    )),
        "{text}"
    );

    let cases = [
        (
            json!({"schemaVersion": 2, "id": "bad-version", "title": "t", "version": "1", "mcp": {"command": ["true"]}}),
            "schemaVersion",
        ),
        (
            json!({"schemaVersion": 1, "id": "Bad_ID", "title": "t", "version": "1", "mcp": {"command": ["true"]}}),
            "id",
        ),
        (json!({}), "plugin.json"),
        (
            json!({"schemaVersion": 1, "id": "empty-plugin", "title": "t", "version": "1"}),
            "server",
        ),
        (
            json!({"schemaVersion": 1, "id": "bad-placeholder", "title": "t", "version": "1",
                "server": {"command": ["true", "${UNKNOWN_TOKEN}"]}}),
            "placeholder",
        ),
        (
            json!({"schemaVersion": 1, "id": "bad-dev-url", "title": "t", "version": "1",
                "server": {"command": ["true"], "devUrl": "http://example.com:1234"}}),
            "loopback",
        ),
    ];
    for (index, (manifest, needle)) in cases.iter().enumerate() {
        let plugin_dir = dir.path().join(format!("bad-{index}"));
        write_plugin(&plugin_dir, manifest);
        let (status, text) = send(
            &app,
            Method::POST,
            "/api/plugins/external",
            Some(json!({"path": plugin_dir.display().to_string()})),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{manifest} -> {text}");
        assert!(
            text.to_lowercase().contains(&needle.to_lowercase()),
            "{manifest} -> {text}"
        );
    }

    let (status, _) = send_json(
        &app,
        Method::POST,
        "/api/plugins/external",
        Some(json!({"path": "relative/plugin"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = add_external(&app, &dir.path().join("missing")).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let duplicate_a = write_plugin(
        &dir.path().join("dup-a"),
        &mcp_manifest("dup-plugin", "Dup A"),
    );
    let duplicate_b = write_plugin(
        &dir.path().join("dup-b"),
        &mcp_manifest("dup-plugin", "Dup B"),
    );
    let (status, body) = add_external(&app, &duplicate_a).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["state"], "running");
    assert_eq!(body["active"], true);
    let (status, text) = add_external(&app, &duplicate_b).await;
    assert_eq!(status, StatusCode::CONFLICT, "{text}");

    let (status, text) = send_json(
        &app,
        Method::PUT,
        "/api/plugins/dup-plugin",
        Some(json!({"devMode": true})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{text}");
}

#[tokio::test]
async fn lazy_single_flight_and_eager_nonblocking_start() {
    let h = harness().await;
    let app = h.daemon.router();
    let script = mock_script(h.dir.path());

    let lazy_pids = h.dir.path().join("lazy.pids");
    let lazy_dir = write_plugin(
        &h.dir.path().join("lazy"),
        &server_manifest(
            "lazy-plugin",
            &script,
            true,
            json!({"PID_FILE": lazy_pids.display().to_string()}),
        ),
    );
    let (status, body) = add_external(&app, &lazy_dir).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["state"], "idle");
    assert_eq!(body["active"], false);

    let plugins = h.daemon.app_state.plugins.clone();
    let resolve_one = {
        let plugins = plugins.clone();
        tokio::spawn(async move { plugins.resolve_external_target("lazy-plugin").await })
    };
    let resolve_two = {
        let plugins = plugins.clone();
        tokio::spawn(async move { plugins.resolve_external_target("lazy-plugin").await })
    };
    let resolve_three = {
        let plugins = plugins.clone();
        tokio::spawn(async move { plugins.resolve_external_target("lazy-plugin").await })
    };
    let resolve_four = {
        let plugins = plugins.clone();
        tokio::spawn(async move { plugins.resolve_external_target("lazy-plugin").await })
    };
    let results = futures::join!(resolve_one, resolve_two, resolve_three, resolve_four);
    let targets: Vec<_> = [results.0, results.1, results.2, results.3]
        .into_iter()
        .map(|joined| joined.unwrap().unwrap())
        .collect();
    let base = targets[0].upstream_base.clone();
    assert!(base.starts_with("http://127.0.0.1:"), "{base}");
    for target in &targets {
        assert_eq!(target.upstream_base, base);
        assert!(target.token.is_some());
        assert_eq!(target.prefix, "/ext/lazy-plugin");
    }
    drop(targets);
    let status = wait_for_state(&app, "lazy-plugin", "running", Duration::from_secs(5)).await;
    assert_eq!(status["active"], true);
    assert_eq!(read_pids(&lazy_pids).len(), 1);
    let orphan = h.data_root.join("ext-plugins").join("lazy-plugin.json");
    assert!(
        orphan.is_file(),
        "orphan record missing at {}",
        orphan.display()
    );

    let eager_pids = h.dir.path().join("eager.pids");
    let eager_dir = write_plugin(
        &h.dir.path().join("eager"),
        &server_manifest(
            "eager-plugin",
            &script,
            false,
            json!({
                "PID_FILE": eager_pids.display().to_string(),
                "START_DELAY": "0.8"
            }),
        ),
    );
    let started = Instant::now();
    let (status, body) = add_external(&app, &eager_dir).await;
    let elapsed = started.elapsed();
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["state"], "starting");
    assert_eq!(body["active"], false);
    assert!(
        elapsed < Duration::from_millis(600),
        "eager add blocked for {elapsed:?}"
    );
    let status = wait_for_state(&app, "eager-plugin", "running", Duration::from_secs(5)).await;
    assert_eq!(status["active"], true);
    assert_eq!(read_pids(&eager_pids).len(), 1);
    let (status, text) = send(
        &app,
        Method::DELETE,
        "/api/plugins/external/lazy-plugin",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{text}");
    let (status, text) = send(
        &app,
        Method::DELETE,
        "/api/plugins/external/eager-plugin",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{text}");
}

#[tokio::test]
async fn dev_mode_stops_child_and_restores_lazy_start() {
    let h = harness().await;
    let app = h.daemon.router();
    let script = mock_script(h.dir.path());
    let pids_file = h.dir.path().join("dev.pids");
    let manifest = json!({
        "schemaVersion": 1,
        "id": "dev-plugin",
        "title": "Dev",
        "version": "1.0.0",
        "server": {
            "command": ["python3", script.display().to_string(), "serve"],
            "healthPath": "/health",
            "lazy": true,
            "env": {"PID_FILE": pids_file.display().to_string()},
            "devUrl": "http://127.0.0.1:51999"
        }
    });
    let plugin_dir = write_plugin(&h.dir.path().join("dev"), &manifest);
    let (status, body) = add_external(&app, &plugin_dir).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let generation = body["generation"].as_u64().unwrap();

    let target = h
        .daemon
        .app_state
        .plugins
        .resolve_external_target("dev-plugin")
        .await
        .unwrap();
    assert!(target.token.is_some());
    drop(target);
    wait_for_state(&app, "dev-plugin", "running", Duration::from_secs(5)).await;
    let first_pid = read_pids(&pids_file)[0];
    assert!(alive(first_pid));

    let (status, body) = send_json(
        &app,
        Method::PUT,
        "/api/plugins/dev-plugin",
        Some(json!({"devMode": true})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["state"], "dev");
    assert_eq!(body["active"], true);
    assert_eq!(body["devMode"], true);
    assert_eq!(body["generation"], generation + 1);
    wait_dead(first_pid).await;
    let config: Value =
        serde_json::from_str(&std::fs::read_to_string(h.config_root.join("plugins.json")).unwrap())
            .unwrap();
    assert_eq!(config["external"][0]["devMode"], true);

    let target = h
        .daemon
        .app_state
        .plugins
        .resolve_external_target("dev-plugin")
        .await
        .unwrap();
    assert_eq!(target.upstream_base, "http://127.0.0.1:51999");
    assert!(target.token.is_none());
    assert_eq!(target.prefix, "/ext/dev-plugin");
    drop(target);

    let (status, body) = send_json(
        &app,
        Method::PUT,
        "/api/plugins/dev-plugin",
        Some(json!({"devMode": false})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["state"], "idle");
    assert_eq!(body["active"], false);
    assert_eq!(body["devMode"], false);
    assert_eq!(body["generation"], generation + 2);
    let config: Value =
        serde_json::from_str(&std::fs::read_to_string(h.config_root.join("plugins.json")).unwrap())
            .unwrap();
    assert_eq!(config["external"][0]["devMode"], false);

    let target = h
        .daemon
        .app_state
        .plugins
        .resolve_external_target("dev-plugin")
        .await
        .unwrap();
    drop(target);
    wait_for_state(&app, "dev-plugin", "running", Duration::from_secs(5)).await;
    let pids = read_pids(&pids_file);
    assert_eq!(pids.len(), 2);
    assert_ne!(pids[0], pids[1]);
    assert!(alive(pids[1]));
    let (status, text) = send(
        &app,
        Method::DELETE,
        "/api/plugins/external/dev-plugin",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{text}");
}

#[tokio::test]
async fn crash_loop_latches_and_reload_recovers() {
    let h = harness().await;
    let app = h.daemon.router();
    let script = mock_script(h.dir.path());
    let flag = h.dir.path().join("crash.flag");
    let pids_file = h.dir.path().join("crash.pids");
    let plugin_dir = write_plugin(
        &h.dir.path().join("crash"),
        &server_manifest(
            "crash-plugin",
            &script,
            false,
            json!({
                "FLAG_FILE": flag.display().to_string(),
                "PID_FILE": pids_file.display().to_string()
            }),
        ),
    );
    let (status, body) = add_external(&app, &plugin_dir).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    wait_for_state(&app, "crash-plugin", "running", Duration::from_secs(5)).await;
    std::fs::write(&flag, "crash").unwrap();
    let crashed = wait_for_state(&app, "crash-plugin", "crashed", Duration::from_secs(10)).await;
    assert_eq!(crashed["active"], false);
    assert!(crashed["error"]
        .as_str()
        .unwrap()
        .contains("mock crash line"));

    let error = h
        .daemon
        .app_state
        .plugins
        .resolve_external_target("crash-plugin")
        .await
        .err()
        .unwrap();
    match error {
        PluginApiError::Unavailable(message) => {
            assert!(message.contains("mock crash line"), "{message}");
        }
        other => panic!("expected Unavailable, got {other:?}"),
    }

    std::fs::remove_file(&flag).unwrap();
    let (status, text) = send(&app, Method::POST, "/api/plugins/crash-plugin/reload", None).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let running = wait_for_state(&app, "crash-plugin", "running", Duration::from_secs(5)).await;
    assert_eq!(running["active"], true);
    assert_eq!(read_pids(&pids_file).len(), 2);
    let (status, text) = send(
        &app,
        Method::DELETE,
        "/api/plugins/external/crash-plugin",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{text}");
}

#[tokio::test]
async fn idle_reaper_respects_active_request_guard() {
    let h = harness().await;
    let app = h.daemon.router();
    let script = mock_script(h.dir.path());
    let pids_file = h.dir.path().join("idle.pids");
    let manifest = json!({
        "schemaVersion": 1,
        "id": "idle-plugin",
        "title": "Idle",
        "version": "1.0.0",
        "server": {
            "command": ["python3", script.display().to_string(), "serve"],
            "healthPath": "/health",
            "lazy": false,
            "idleTimeoutMs": 50,
            "env": {"PID_FILE": pids_file.display().to_string()}
        }
    });
    let plugin_dir = write_plugin(&h.dir.path().join("idle"), &manifest);
    let (status, body) = add_external(&app, &plugin_dir).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    wait_for_state(&app, "idle-plugin", "running", Duration::from_secs(5)).await;
    let pid = read_pids(&pids_file)[0];
    assert!(alive(pid));

    let target = h
        .daemon
        .app_state
        .plugins
        .resolve_external_target("idle-plugin")
        .await
        .unwrap();
    h.daemon.plugins().reap_idle_at(now_ms() + 60_000).await;
    let status = plugin_status(&app, "idle-plugin").await;
    assert_eq!(status["state"], "running");
    assert!(alive(pid));
    drop(target);

    let after = now_ms() + 60_000;
    h.daemon.plugins().reap_idle_at(after).await;
    let status = wait_for_state(&app, "idle-plugin", "idle", Duration::from_secs(2)).await;
    assert_eq!(status["active"], false);
    wait_dead(pid).await;
    let record = h.data_root.join("ext-plugins").join("idle-plugin.json");
    assert!(!record.exists(), "orphan record left behind");
}

#[tokio::test]
async fn logs_expose_child_stderr_lines() {
    let h = harness().await;
    let app = h.daemon.router();
    let script = mock_script(h.dir.path());
    let plugin_dir = write_plugin(
        &h.dir.path().join("logs"),
        &server_manifest(
            "logs-plugin",
            &script,
            false,
            json!({"PID_FILE": h.dir.path().join("logs.pids").display().to_string()}),
        ),
    );
    let (status, body) = add_external(&app, &plugin_dir).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    wait_for_state(&app, "logs-plugin", "running", Duration::from_secs(5)).await;

    let deadline = Instant::now() + Duration::from_secs(3);
    let mut tick = tokio::time::interval(Duration::from_millis(50));
    tick.tick().await;
    loop {
        let (status, body) =
            send_json(&app, Method::GET, "/api/plugins/logs-plugin/logs", None).await;
        assert_eq!(status, StatusCode::OK);
        let lines = body["lines"].as_array().unwrap();
        if lines.iter().any(|line| line == "mock stderr marker") {
            break;
        }
        if Instant::now() >= deadline {
            panic!("stderr marker missing: {body}");
        }
        tick.tick().await;
    }
    let (status, text) = send(
        &app,
        Method::DELETE,
        "/api/plugins/external/logs-plugin",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{text}");
}

#[tokio::test]
async fn broken_reload_keeps_child_alive_and_valid_reload_restarts() {
    let h = harness().await;
    let app = h.daemon.router();
    let script = mock_script(h.dir.path());
    let pids_file = h.dir.path().join("reload.pids");
    let manifest = server_manifest(
        "reload-plugin",
        &script,
        false,
        json!({"PID_FILE": pids_file.display().to_string()}),
    );
    let plugin_dir = write_plugin(&h.dir.path().join("reload"), &manifest);
    let (status, body) = add_external(&app, &plugin_dir).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    wait_for_state(&app, "reload-plugin", "running", Duration::from_secs(5)).await;
    let first_pid = read_pids(&pids_file)[0];
    assert!(alive(first_pid));

    std::fs::write(
        plugin_dir.join("plugin.json"),
        json!({"schemaVersion": 2, "id": "reload-plugin"}).to_string(),
    )
    .unwrap();
    let (status, text) = send(
        &app,
        Method::POST,
        "/api/plugins/reload-plugin/reload",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{text}");
    assert!(alive(first_pid), "invalid reload killed the child");
    let status = plugin_status(&app, "reload-plugin").await;
    assert_eq!(status["state"], "running");
    assert_eq!(read_pids(&pids_file), vec![first_pid]);

    std::fs::write(
        plugin_dir.join("plugin.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    let (status, text) = send(
        &app,
        Method::POST,
        "/api/plugins/reload-plugin/reload",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    wait_dead(first_pid).await;
    wait_for_state(&app, "reload-plugin", "running", Duration::from_secs(5)).await;
    let pids = read_pids(&pids_file);
    assert_eq!(pids.len(), 2);
    assert_ne!(pids[0], pids[1]);
    assert!(alive(pids[1]));
    let (status, text) = send(
        &app,
        Method::DELETE,
        "/api/plugins/external/reload-plugin",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{text}");
}

#[tokio::test]
async fn mcp_only_plugin_reports_running_and_has_no_http_target() {
    let h = harness().await;
    let app = h.daemon.router();
    let plugin_dir = write_plugin(
        &h.dir.path().join("mcp-only"),
        &mcp_manifest("mcp-only-plugin", "MCP Only"),
    );
    let (status, body) = add_external(&app, &plugin_dir).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["state"], "running");
    assert_eq!(body["active"], true);
    assert_eq!(body["manifest"]["hasServer"], false);
    assert_eq!(body["manifest"]["hasMcp"], true);
    assert_eq!(body["manifest"]["ui"]["entry"], "ui.js");

    let error = h
        .daemon
        .app_state
        .plugins
        .resolve_external_target("mcp-only-plugin")
        .await
        .err()
        .unwrap();
    match error {
        PluginApiError::NotFound(message) => {
            assert_eq!(message, "plugin 'mcp-only-plugin' has no HTTP server");
        }
        other => panic!("expected NotFound, got {other:?}"),
    }
}

#[tokio::test]
async fn mcp_json_sync_reconcile_rollback_and_forget() {
    let dir = tempfile::tempdir().unwrap();
    let config_root = dir.path().join("config");
    std::fs::create_dir_all(&config_root).unwrap();
    let seeded = write_plugin(
        &dir.path().join("seeded"),
        &mcp_manifest("seeded-plugin", "Seeded"),
    );
    std::fs::write(
        config_root.join("plugins.json"),
        json!({
            "version": 1,
            "disabled": [],
            "external": [{"path": seeded.display().to_string(), "devMode": false}]
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        config_root.join("mcp.json"),
        json!({"mcpServers": {
            "keep": {"command": "true"},
            "plugin.stale": {"command": "true"}
        }})
        .to_string(),
    )
    .unwrap();
    let daemon = Daemon::open(config(dir.path(), config_root.clone()))
        .await
        .unwrap();
    let app = daemon.router();
    let mcp: Value =
        serde_json::from_str(&std::fs::read_to_string(config_root.join("mcp.json")).unwrap())
            .unwrap();
    assert_eq!(mcp["mcpServers"]["keep"]["command"], "true");
    assert!(mcp["mcpServers"]["plugin.stale"].is_null());
    let entry = &mcp["mcpServers"]["plugin.seeded-plugin"];
    assert_eq!(entry["enabled"], true);
    assert_eq!(entry["command"], "python3");
    assert_eq!(entry["args"][0], "-c");
    assert_eq!(entry["env"]["ROOT"], "{root}");
    assert!(entry["env"]["PLUGIN_DIR"]
        .as_str()
        .unwrap()
        .ends_with("/seeded"));

    let fresh = write_plugin(
        &dir.path().join("fresh"),
        &mcp_manifest("fresh-plugin", "Fresh"),
    );
    let (status, text) = send(
        &app,
        Method::POST,
        "/api/plugins/external",
        Some(json!({"path": fresh.display().to_string()})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{text}");

    let mcp_path = config_root.join("mcp.json");
    std::fs::remove_file(&mcp_path).unwrap();
    std::fs::create_dir(&mcp_path).unwrap();
    let failed = write_plugin(
        &dir.path().join("failed"),
        &mcp_manifest("failed-plugin", "Failed"),
    );
    let (status, text) = send(
        &app,
        Method::POST,
        "/api/plugins/external",
        Some(json!({"path": failed.display().to_string()})),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    let plugins_file: Value =
        serde_json::from_str(&std::fs::read_to_string(config_root.join("plugins.json")).unwrap())
            .unwrap();
    assert!(plugins_file["external"]
        .as_array()
        .unwrap()
        .iter()
        .all(|entry| !entry["path"].as_str().unwrap().ends_with("/failed")));
    assert_eq!(plugin_status(&app, "failed-plugin").await, Value::Null);

    std::fs::remove_dir(&mcp_path).unwrap();
    std::fs::write(&mcp_path, json!({"mcpServers": {}}).to_string()).unwrap();
    let (status, text) = send(
        &app,
        Method::PUT,
        "/api/plugins/fresh-plugin",
        Some(json!({"enabled": false})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let mcp: Value = serde_json::from_str(&std::fs::read_to_string(&mcp_path).unwrap()).unwrap();
    assert!(mcp["mcpServers"]["plugin.fresh-plugin"].is_null());

    let (status, text) = send(
        &app,
        Method::PUT,
        "/api/plugins/fresh-plugin",
        Some(json!({"enabled": true})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let mcp: Value = serde_json::from_str(&std::fs::read_to_string(&mcp_path).unwrap()).unwrap();
    assert_eq!(mcp["mcpServers"]["plugin.fresh-plugin"]["enabled"], true);

    let (status, text) = send(
        &app,
        Method::DELETE,
        "/api/plugins/external/fresh-plugin",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{text}");
    let mcp: Value = serde_json::from_str(&std::fs::read_to_string(&mcp_path).unwrap()).unwrap();
    assert!(mcp["mcpServers"]["plugin.fresh-plugin"].is_null());
    assert_eq!(plugin_status(&app, "fresh-plugin").await, Value::Null);
}

#[tokio::test]
async fn daemon_open_adopts_recorded_external_orphan() {
    let dir = tempfile::tempdir().unwrap();
    let data_root = dir.path().join("data");
    let orphan_dir = data_root.join("ext-plugins");
    let mut child = std::process::Command::new("sleep")
        .arg("30")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .unwrap();
    let pid = child.id();
    tools::orphans::write_record(&orphan_dir, "stale-plugin", pid).unwrap();
    let daemon = Daemon::open(config(dir.path(), dir.path().join("config")))
        .await
        .unwrap();
    let _ = daemon.router();
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut tick = tokio::time::interval(Duration::from_millis(50));
    tick.tick().await;
    while alive(pid) {
        if Instant::now() >= deadline {
            child.kill().ok();
            panic!("orphan process {pid} still alive");
        }
        tick.tick().await;
    }
    let _ = child.wait();
    let remaining: Vec<_> = std::fs::read_dir(&orphan_dir)
        .map(|entries| entries.flatten().collect())
        .unwrap_or_default();
    assert!(remaining.is_empty(), "{remaining:?}");
}

fn server_mcp_manifest(id: &str, title: &str, script: &Path, pid_file: &Path, lazy: bool) -> Value {
    json!({
        "schemaVersion": 1,
        "id": id,
        "title": title,
        "version": "1.0.0",
        "server": {
            "command": ["python3", script.display().to_string(), "serve", "${WICK_PLUGIN_PORT}"],
            "healthPath": "/health",
            "lazy": lazy,
            "env": {"PID_FILE": pid_file.display().to_string()}
        },
        "mcp": {
            "command": ["python3", "-c", "print('mcp')"]
        }
    })
}

fn read_mcp(path: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[tokio::test]
async fn disabled_plugin_omits_mcp_entry_on_add_and_reload() {
    let dir = tempfile::tempdir().unwrap();
    let config_root = dir.path().join("config");
    std::fs::create_dir_all(&config_root).unwrap();
    let plugin_dir = write_plugin(
        &dir.path().join("disabled"),
        &mcp_manifest("disabled-mcp", "Disabled"),
    );
    std::fs::write(
        config_root.join("plugins.json"),
        json!({"version": 1, "disabled": ["disabled-mcp"], "external": []}).to_string(),
    )
    .unwrap();
    std::fs::write(
        config_root.join("mcp.json"),
        json!({"mcpServers": {"plugin.disabled-mcp": {"command": "stale"}}}).to_string(),
    )
    .unwrap();
    let daemon = Daemon::open(config(dir.path(), config_root.clone()))
        .await
        .unwrap();
    let app = daemon.router();
    let mcp_path = config_root.join("mcp.json");
    assert!(read_mcp(&mcp_path)["mcpServers"]["plugin.disabled-mcp"].is_null());

    let (status, body) = add_external(&app, &plugin_dir).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["enabled"], false);
    assert_eq!(body["state"], "disabled");
    assert_eq!(body["active"], false);
    assert!(read_mcp(&mcp_path)["mcpServers"]["plugin.disabled-mcp"].is_null());

    std::fs::write(
        &mcp_path,
        json!({"mcpServers": {"plugin.disabled-mcp": {"command": "leaked"}}}).to_string(),
    )
    .unwrap();
    let (status, text) = send(&app, Method::POST, "/api/plugins/disabled-mcp/reload", None).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let reloaded: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(reloaded["enabled"], false);
    assert_eq!(reloaded["state"], "disabled");
    assert!(read_mcp(&mcp_path)["mcpServers"]["plugin.disabled-mcp"].is_null());

    let (status, text) = send(
        &app,
        Method::PUT,
        "/api/plugins/disabled-mcp",
        Some(json!({"enabled": true})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(
        read_mcp(&mcp_path)["mcpServers"]["plugin.disabled-mcp"]["enabled"],
        true
    );

    let (status, text) = send(&app, Method::POST, "/api/plugins/disabled-mcp/reload", None).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(
        read_mcp(&mcp_path)["mcpServers"]["plugin.disabled-mcp"]["enabled"],
        true
    );

    let (status, text) = send(
        &app,
        Method::PUT,
        "/api/plugins/disabled-mcp",
        Some(json!({"enabled": false})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(read_mcp(&mcp_path)["mcpServers"]["plugin.disabled-mcp"].is_null());
}

#[tokio::test]
async fn remove_external_mcp_failure_keeps_plugin_and_child() {
    let h = harness().await;
    let app = h.daemon.router();
    let script = mock_script(h.dir.path());
    let pid_file = h.dir.path().join("remove.pid");
    let plugin_dir = write_plugin(
        &h.dir.path().join("remove"),
        &server_mcp_manifest("remove-plugin", "Remove", &script, &pid_file, false),
    );
    let (status, body) = add_external(&app, &plugin_dir).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    wait_for_state(&app, "remove-plugin", "running", Duration::from_secs(5)).await;
    let pids = read_pids(&pid_file);
    assert_eq!(pids.len(), 1);
    let pid = pids[0];

    let mcp_path = h.config_root.join("mcp.json");
    std::fs::remove_file(&mcp_path).unwrap();
    std::fs::create_dir(&mcp_path).unwrap();
    let (status, text) = send(
        &app,
        Method::DELETE,
        "/api/plugins/external/remove-plugin",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(alive(pid));
    let current = plugin_status(&app, "remove-plugin").await;
    assert_eq!(current["state"], "running");
    assert_eq!(current["active"], true);
    let plugins_file: Value =
        serde_json::from_str(&std::fs::read_to_string(h.config_root.join("plugins.json")).unwrap())
            .unwrap();
    assert!(plugins_file["external"]
        .as_array()
        .unwrap()
        .iter()
        .any(|entry| {
            entry["path"]
                .as_str()
                .unwrap_or_default()
                .ends_with("/remove")
        }));
    assert!(h.data_root.join("ext-plugins/remove-plugin.json").exists());

    std::fs::remove_dir(&mcp_path).unwrap();
    std::fs::write(&mcp_path, json!({"mcpServers": {}}).to_string()).unwrap();
    let (status, text) = send(
        &app,
        Method::DELETE,
        "/api/plugins/external/remove-plugin",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{text}");
    assert!(!alive(pid));
    assert_eq!(plugin_status(&app, "remove-plugin").await, Value::Null);
}

#[tokio::test]
async fn reload_mcp_failure_keeps_running_child_and_manifest() {
    let h = harness().await;
    let app = h.daemon.router();
    let script = mock_script(h.dir.path());
    let pid_file = h.dir.path().join("reload.pid");
    let plugin_dir = h.dir.path().join("reload");
    write_plugin(
        &plugin_dir,
        &server_mcp_manifest("reload-plugin", "Original", &script, &pid_file, false),
    );
    let (status, body) = add_external(&app, &plugin_dir).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    wait_for_state(&app, "reload-plugin", "running", Duration::from_secs(5)).await;
    let pids = read_pids(&pid_file);
    assert_eq!(pids.len(), 1);
    let old_pid = pids[0];
    let before = plugin_status(&app, "reload-plugin").await;
    let generation = before["generation"].as_u64().unwrap();

    write_plugin(
        &plugin_dir,
        &server_mcp_manifest("reload-plugin", "Updated", &script, &pid_file, false),
    );
    let mcp_path = h.config_root.join("mcp.json");
    std::fs::remove_file(&mcp_path).unwrap();
    std::fs::create_dir(&mcp_path).unwrap();
    let (status, text) = send(
        &app,
        Method::POST,
        "/api/plugins/reload-plugin/reload",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(alive(old_pid));
    let failed = plugin_status(&app, "reload-plugin").await;
    assert_eq!(failed["state"], "running");
    assert_eq!(failed["active"], true);
    assert_eq!(failed["manifest"]["title"], "Original");
    assert_eq!(failed["generation"].as_u64().unwrap(), generation);

    std::fs::remove_dir(&mcp_path).unwrap();
    std::fs::write(&mcp_path, json!({"mcpServers": {}}).to_string()).unwrap();
    let (status, text) = send(
        &app,
        Method::POST,
        "/api/plugins/reload-plugin/reload",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let reloaded: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(reloaded["manifest"]["title"], "Updated");
    wait_for_state(&app, "reload-plugin", "running", Duration::from_secs(5)).await;
    assert!(!alive(old_pid));
    let pids = read_pids(&pid_file);
    assert_eq!(pids.len(), 2);
    assert!(alive(pids[1]));
    assert_eq!(
        read_mcp(&mcp_path)["mcpServers"]["plugin.reload-plugin"]["enabled"],
        true
    );

    let (status, text) = send(
        &app,
        Method::DELETE,
        "/api/plugins/external/reload-plugin",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{text}");
    assert!(!alive(pids[1]));
}

#[tokio::test]
async fn update_rolls_back_mcp_when_plugins_save_fails() {
    let h = harness().await;
    let app = h.daemon.router();
    let plugin_dir = write_plugin(
        &h.dir.path().join("rollback"),
        &mcp_manifest("rollback-plugin", "Rollback"),
    );
    let (status, body) = add_external(&app, &plugin_dir).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let plugins_path = h.config_root.join("plugins.json");
    let mcp_path = h.config_root.join("mcp.json");
    let original_plugins = std::fs::read_to_string(&plugins_path).unwrap();
    let generation = plugin_status(&app, "rollback-plugin").await["generation"]
        .as_u64()
        .unwrap();

    std::fs::remove_file(&plugins_path).unwrap();
    std::fs::create_dir(&plugins_path).unwrap();
    let (status, text) = send(
        &app,
        Method::PUT,
        "/api/plugins/rollback-plugin",
        Some(json!({"enabled": false})),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    let mcp = read_mcp(&mcp_path);
    assert_eq!(
        mcp["mcpServers"]["plugin.rollback-plugin"]["command"],
        "python3"
    );
    let unchanged = plugin_status(&app, "rollback-plugin").await;
    assert_eq!(unchanged["enabled"], true);
    assert_eq!(unchanged["state"], "running");
    assert_eq!(unchanged["generation"].as_u64().unwrap(), generation);

    std::fs::remove_dir(&plugins_path).unwrap();
    std::fs::write(&plugins_path, &original_plugins).unwrap();
    let (status, text) = send(
        &app,
        Method::PUT,
        "/api/plugins/rollback-plugin",
        Some(json!({"enabled": false})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(read_mcp(&mcp_path)["mcpServers"]["plugin.rollback-plugin"].is_null());
    let disabled_plugins = std::fs::read_to_string(&plugins_path).unwrap();

    std::fs::remove_file(&plugins_path).unwrap();
    std::fs::create_dir(&plugins_path).unwrap();
    let (status, text) = send(
        &app,
        Method::PUT,
        "/api/plugins/rollback-plugin",
        Some(json!({"enabled": true})),
    )
    .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR, "{text}");
    assert!(read_mcp(&mcp_path)["mcpServers"]["plugin.rollback-plugin"].is_null());
    let unchanged = plugin_status(&app, "rollback-plugin").await;
    assert_eq!(unchanged["enabled"], false);
    assert_eq!(unchanged["state"], "disabled");

    std::fs::remove_dir(&plugins_path).unwrap();
    std::fs::write(&plugins_path, &disabled_plugins).unwrap();
    let (status, text) = send(
        &app,
        Method::PUT,
        "/api/plugins/rollback-plugin",
        Some(json!({"enabled": true})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert_eq!(
        read_mcp(&mcp_path)["mcpServers"]["plugin.rollback-plugin"]["enabled"],
        true
    );
}

#[tokio::test]
async fn child_receives_host_api_for_bound_listener_port() {
    let h = harness().await;
    let app = h.daemon.router();
    let script = mock_script(h.dir.path());
    let capture = h.dir.path().join("host-api.txt");
    let plugin_dir = write_plugin(
        &h.dir.path().join("host-api"),
        &server_manifest(
            "host-api-plugin",
            &script,
            true,
            json!({
                "CAPTURE_FILE": capture.display().to_string(),
                "CAPTURED_API": "${WICK_HOST_API}"
            }),
        ),
    );
    let (status, body) = add_external(&app, &plugin_dir).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let target = h
        .daemon
        .app_state
        .plugins
        .resolve_external_target("host-api-plugin")
        .await
        .unwrap();
    drop(target);
    let expected = format!("http://127.0.0.1:{}/plugin-host/v1", h.port);
    assert_eq!(
        std::fs::read_to_string(&capture)
            .unwrap()
            .lines()
            .collect::<Vec<_>>(),
        vec![expected.as_str(), expected.as_str()]
    );
}

#[tokio::test]
async fn eager_plugin_waits_for_bound_port_and_port_is_set_once() {
    let dir = tempfile::tempdir().unwrap();
    let config_root = dir.path().join("config");
    let script = mock_script(dir.path());
    let pid_file = dir.path().join("deferred.pids");
    let capture = dir.path().join("host-api.txt");
    let mut manifest = server_manifest(
        "deferred-plugin",
        &script,
        false,
        json!({
            "PID_FILE": pid_file.display().to_string(),
            "CAPTURE_FILE": capture.display().to_string()
        }),
    );
    manifest["capabilities"] = json!(["projects.read"]);
    let plugin_dir = write_plugin(&dir.path().join("deferred"), &manifest);
    std::fs::create_dir_all(&config_root).unwrap();
    std::fs::write(
        config_root.join("plugins.json"),
        json!({
            "version": 1,
            "disabled": [],
            "external": [{"path": plugin_dir.display().to_string(), "devMode": false}]
        })
        .to_string(),
    )
    .unwrap();
    let daemon = Daemon::open(config(dir.path(), config_root)).await.unwrap();
    let app = daemon.router();
    let before = plugin_status(&app, "deferred-plugin").await;
    assert_eq!(before["state"], "starting");
    assert!(before["error"].is_null());
    assert_eq!(before["manifest"]["capabilities"], json!(["projects.read"]));
    assert!(!pid_file.exists(), "child started before host port was set");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    daemon.set_bound_port(port).unwrap();
    assert!(daemon.set_bound_port(port).is_ok());
    let second = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let second_port = second.local_addr().unwrap().port();
    assert_ne!(port, second_port);
    let error = daemon.set_bound_port(second_port).unwrap_err();
    assert!(error.to_string().contains("already bound"), "{error}");
    wait_for_state(&app, "deferred-plugin", "running", Duration::from_secs(5)).await;
    let pids = read_pids(&pid_file);
    assert_eq!(pids.len(), 1);
    assert!(alive(pids[0]));
    let expected = format!("http://127.0.0.1:{port}/plugin-host/v1");
    assert_eq!(
        std::fs::read_to_string(&capture).unwrap().lines().next(),
        Some(expected.as_str())
    );
    let (status, text) = send(
        &app,
        Method::DELETE,
        "/api/plugins/external/deferred-plugin",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{text}");
}

#[tokio::test]
async fn unbound_host_port_rejects_resolution_without_crashing_plugin() {
    let dir = tempfile::tempdir().unwrap();
    let config_root = dir.path().join("config");
    let script = mock_script(dir.path());
    let capture = dir.path().join("unbound-api.txt");
    let plugin_dir = write_plugin(
        &dir.path().join("unbound"),
        &server_manifest(
            "unbound-plugin",
            &script,
            true,
            json!({"CAPTURE_FILE": capture.display().to_string()}),
        ),
    );
    std::fs::create_dir_all(&config_root).unwrap();
    std::fs::write(
        config_root.join("plugins.json"),
        json!({
            "version": 1,
            "disabled": [],
            "external": [{"path": plugin_dir.display().to_string(), "devMode": false}]
        })
        .to_string(),
    )
    .unwrap();
    let daemon = Daemon::open(config(dir.path(), config_root)).await.unwrap();
    let app = daemon.router();
    let error = daemon
        .app_state
        .plugins
        .resolve_external_target("unbound-plugin")
        .await
        .err()
        .unwrap();
    match error {
        PluginApiError::Unavailable(message) => {
            assert!(message.contains("host API port is not bound"), "{message}");
        }
        other => panic!("expected Unavailable, got {other:?}"),
    }
    let after = plugin_status(&app, "unbound-plugin").await;
    assert_eq!(after["state"], "idle");
    assert!(after["error"].is_null());
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    daemon.set_bound_port(port).unwrap();
    let target = daemon
        .app_state
        .plugins
        .resolve_external_target("unbound-plugin")
        .await
        .unwrap();
    drop(target);
    let expected = format!("http://127.0.0.1:{port}/plugin-host/v1");
    assert_eq!(
        std::fs::read_to_string(&capture).unwrap().lines().next(),
        Some(expected.as_str())
    );
    let (status, text) = send(
        &app,
        Method::DELETE,
        "/api/plugins/external/unbound-plugin",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{text}");
}

fn app_manifest(id: &str, script: &Path, app: Value) -> Value {
    let mut manifest = server_manifest(id, script, true, json!({}));
    manifest["mcp"] = json!({"command": ["python3", "-c", "print('mcp')"]});
    manifest["app"] = app;
    manifest
}

#[tokio::test]
async fn an_app_manifest_makes_a_gated_tool_and_an_app_project() {
    let h = harness().await;
    let app = h.daemon.router();
    let script = mock_script(h.dir.path());
    let dir = write_plugin(
        &h.dir.path().join("notes"),
        &app_manifest(
            "notes",
            &script,
            json!({"entry": "app.js", "tools": {"builtin": {"disable": ["bash"]}}}),
        ),
    );
    let (status, body) = add_external(&app, &dir).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["manifest"]["app"]["layout"], "default");
    assert_eq!(body["appProjectId"], "app_notes");
    let (_, apps) = send_json(&app, Method::GET, "/api/apps", None).await;
    assert_eq!(apps[0]["id"], "app_notes");
    assert_eq!(apps[0]["kind"], "app");
    let tools = &apps[0]["tools"];
    assert!(tools
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["name"] == "plugin.notes" && t["enabled"] == true));
    assert!(tools
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["name"] == "bash" && t["kind"] == "builtin" && t["enabled"] == false));
    let mcp: Value =
        serde_json::from_str(&std::fs::read_to_string(h.config_root.join("mcp.json")).unwrap())
            .unwrap();
    assert_eq!(mcp["mcpServers"]["plugin.notes"]["gated"], true);
    assert!(h.data_root.join("apps/notes").is_dir());
    let (_, projects) = send_json(&app, Method::GET, "/api/projects", None).await;
    assert_eq!(projects, json!([]));
}

#[tokio::test]
async fn a_bad_app_block_is_rejected_and_custom_layout_is_kept() {
    let h = harness().await;
    let app = h.daemon.router();
    let script = mock_script(h.dir.path());
    let custom = write_plugin(
        &h.dir.path().join("custom"),
        &app_manifest(
            "custom",
            &script,
            json!({"entry": "a.js", "layout": "custom"}),
        ),
    );
    let (status, body) = add_external(&app, &custom).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["manifest"]["app"]["layout"], "custom");
    for (id, block) in [
        ("noentry", json!({})),
        ("badlayout", json!({"entry": "a.js", "layout": "wide"})),
        (
            "badtool",
            json!({"entry": "a.js", "tools": {"builtin": {"enable": ["build"]}}}),
        ),
    ] {
        let dir = write_plugin(&h.dir.path().join(id), &app_manifest(id, &script, block));
        let (status, body) = add_external(&app, &dir).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{id}: {body}");
    }
}

#[tokio::test]
async fn secrets_reach_the_child_env_and_never_the_project() {
    let h = harness().await;
    let app = h.daemon.router();
    let script = h.dir.path().join("secret_plugin.py");
    std::fs::write(
        &script,
        MOCK.replace(
            r#"os.environ.get("CAPTURED_API", "")"#,
            r#"os.environ.get("APP_SECRET", "")"#,
        ),
    )
    .unwrap();
    let capture = h.dir.path().join("secret.txt");
    let mut manifest = app_manifest("vault", &script, json!({"entry": "a.js"}));
    manifest["server"]["env"] = json!({"CAPTURE_FILE": capture.display().to_string()});
    let dir = write_plugin(&h.dir.path().join("vault"), &manifest);
    let (status, body) = add_external(&app, &dir).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let (status, text) = send(
        &app,
        Method::PUT,
        "/api/plugins/vault/secrets",
        Some(json!({"set": {"APP_SECRET": "hunter2"}, "remove": []})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(!text.contains("hunter2"));
    drop(
        h.daemon
            .app_state
            .plugins
            .resolve_external_target("vault")
            .await
            .unwrap(),
    );
    let captured = std::fs::read_to_string(&capture).unwrap();
    assert_eq!(captured.lines().nth(1), Some("hunter2"));
    let project = h.daemon.app_state.projects.get("app_vault").await.unwrap();
    assert!(project.env.is_empty());
}

#[tokio::test]
async fn removing_an_app_needs_confirm_and_keeps_its_data_dir() {
    let h = harness().await;
    let app = h.daemon.router();
    let script = mock_script(h.dir.path());
    let dir = write_plugin(
        &h.dir.path().join("gone"),
        &app_manifest("gone", &script, json!({"entry": "a.js"})),
    );
    let (status, body) = add_external(&app, &dir).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let uri = "/api/plugins/external/gone";
    let (status, _) = send(&app, Method::DELETE, uri, None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, text) = send(&app, Method::DELETE, &format!("{uri}?confirm=true"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{text}");
    assert!(h.data_root.join("apps/gone").is_dir());
    let mcp: Value =
        serde_json::from_str(&std::fs::read_to_string(h.config_root.join("mcp.json")).unwrap())
            .unwrap();
    assert!(mcp["mcpServers"]["plugin.gone"].is_null());
    let (_, apps) = send_json(&app, Method::GET, "/api/apps", None).await;
    assert_eq!(apps, json!([]));
}

async fn eager_app(h: &Harness, id: &str) -> (Router, PathBuf) {
    let app = h.daemon.router();
    let script = mock_script(h.dir.path());
    let pid_file = h.dir.path().join(format!("{id}.pids"));
    let mut manifest = app_manifest(id, &script, json!({"entry": "a.js"}));
    manifest["server"]["lazy"] = json!(false);
    manifest["server"]["env"] = json!({"PID_FILE": pid_file.display().to_string()});
    let dir = write_plugin(&h.dir.path().join(id), &manifest);
    let (status, body) = add_external(&app, &dir).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    wait_for_state(&app, id, "running", Duration::from_secs(5)).await;
    (app, pid_file)
}

async fn wait_pids(pid_file: &Path, count: usize) -> Vec<u32> {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut tick = tokio::time::interval(Duration::from_millis(50));
    tick.tick().await;
    loop {
        let pids = read_pids(pid_file);
        if pids.len() >= count || Instant::now() >= deadline {
            return pids;
        }
        tick.tick().await;
    }
}

#[tokio::test]
async fn a_secret_change_restarts_an_eager_app_server_at_once() {
    let h = harness().await;
    let (app, pid_file) = eager_app(&h, "eager").await;
    assert_eq!(wait_pids(&pid_file, 1).await.len(), 1);
    let (status, text) = send(
        &app,
        Method::PUT,
        "/api/plugins/eager/secrets",
        Some(json!({"set": {"K": "v"}, "remove": []})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let pids = wait_pids(&pid_file, 2).await;
    assert_eq!(pids.len(), 2, "{pids:?}");
    wait_dead(pids[0]).await;
    assert!(!plugin_status(&app, "eager").await["restartPending"]
        .as_bool()
        .unwrap_or(false));
}

#[tokio::test]
async fn a_secret_change_during_a_turn_waits_for_the_idle_boundary() {
    let h = harness().await;
    let (app, pid_file) = eager_app(&h, "busy").await;
    let first = wait_pids(&pid_file, 1).await;
    let state = &h.daemon.app_state;
    state
        .sessions
        .insert(store::SessionMeta {
            id: "busy_s".into(),
            project_id: "app_busy".into(),
            ..store::SessionMeta::default()
        })
        .await
        .unwrap();
    state.steers.queue("busy_s").set_turn_active(true).await;
    let (status, text) = send(
        &app,
        Method::PUT,
        "/api/plugins/busy/secrets",
        Some(json!({"set": {"K": "v"}, "remove": []})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(plugin_status(&app, "busy").await["restartPending"]
        .as_bool()
        .unwrap_or(false));
    h.daemon.plugins().reap_idle_at(now_ms()).await;
    assert_eq!(read_pids(&pid_file), first);
    assert!(alive(first[0]));
    state.steers.queue("busy_s").set_turn_active(false).await;
    h.daemon.plugins().reap_idle_at(now_ms()).await;
    assert!(!plugin_status(&app, "busy").await["restartPending"]
        .as_bool()
        .unwrap_or(false));
    assert_eq!(wait_pids(&pid_file, 2).await.len(), 2);
    wait_dead(first[0]).await;
}

#[tokio::test]
async fn a_discovered_app_is_refused_before_anything_is_archived() {
    let h = harness().await;
    let script = mock_script(h.dir.path());
    let discovered = h.config_root.join("plugins");
    write_plugin(
        &discovered.join("disc"),
        &app_manifest("disc", &script, json!({"entry": "a.js"})),
    );
    let daemon = Daemon::open(config(h.dir.path(), h.config_root.clone()))
        .await
        .unwrap();
    let app = daemon.router();
    let uri = "/api/plugins/external/disc?confirm=true";
    let (status, text) = send(&app, Method::DELETE, uri, None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{text}");
    let project = daemon.app_state.projects.get("app_disc").await.unwrap();
    assert!(!project.removed);
}

#[tokio::test]
async fn a_disabled_app_leaves_the_app_list_and_returns_when_enabled() {
    let h = harness().await;
    let app = h.daemon.router();
    let script = mock_script(h.dir.path());
    let dir = write_plugin(
        &h.dir.path().join("toggle"),
        &app_manifest("toggle", &script, json!({"entry": "a.js"})),
    );
    let (status, body) = add_external(&app, &dir).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let put = |enabled| {
        send(
            &app,
            Method::PUT,
            "/api/plugins/toggle",
            Some(json!({"enabled": enabled})),
        )
    };
    assert_eq!(put(false).await.0, StatusCode::OK);
    let (_, apps) = send_json(&app, Method::GET, "/api/apps", None).await;
    assert_eq!(apps, json!([]));
    assert_eq!(put(true).await.0, StatusCode::OK);
    let (_, apps) = send_json(&app, Method::GET, "/api/apps", None).await;
    assert_eq!(apps[0]["id"], "app_toggle");
}
