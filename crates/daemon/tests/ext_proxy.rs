#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::http::{HeaderMap, Method, StatusCode};
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use futures::StreamExt;
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::task::JoinHandle;
use tower::ServiceExt;
use wick_daemon::{Config, Daemon};

struct Running {
    dir: TempDir,
    daemon: Daemon,
    app: Router,
    addr: SocketAddr,
    server: JoinHandle<()>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.server.abort();
    }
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

async fn running() -> Running {
    let dir = tempfile::tempdir().unwrap();
    let config_root = dir.path().join("config");
    let daemon = Daemon::open(config(dir.path(), config_root)).await.unwrap();
    let app = daemon.router();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    daemon.set_bound_port(addr.port()).unwrap();
    let served = app.clone();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, served).await;
    });
    Running {
        dir,
        daemon,
        app,
        addr,
        server,
    }
}

impl Running {
    fn base(&self) -> String {
        format!("http://{}", self.addr)
    }
    fn ws_base(&self) -> String {
        format!("ws://{}", self.addr)
    }
}

const MOCK: &str = r#"import base64
import hashlib
import http.server
import json
import os
import struct
import sys
import threading
import time
import urllib.parse

pid_file = os.environ.get("PID_FILE")
if pid_file:
    with open(pid_file, "a") as f:
        f.write(str(os.getpid()) + "\n")
port = int(os.environ["WICK_PLUGIN_PORT"])
token = os.environ.get("WICK_PLUGIN_TOKEN", "")
flag = os.environ.get("FLAG_FILE")
if flag:
    def watch():
        while True:
            if os.path.exists(flag):
                print("mock crash line", file=sys.stderr, flush=True)
                os._exit(1)
            time.sleep(0.02)
    threading.Thread(target=watch, daemon=True).start()
print("mock stderr marker", file=sys.stderr, flush=True)

def read_exact(stream, n):
    data = b""
    while len(data) < n:
        chunk = stream.read(n - len(data))
        if not chunk:
            return None
        data += chunk
    return data

def read_frame(stream):
    head = read_exact(stream, 2)
    if head is None:
        return None, None
    b1, b2 = head[0], head[1]
    opcode = b1 & 0x0f
    masked = (b2 & 0x80) != 0
    length = b2 & 0x7f
    if length == 126:
        ext = read_exact(stream, 2)
        if ext is None:
            return None, None
        length = struct.unpack("!H", ext)[0]
    elif length == 127:
        ext = read_exact(stream, 8)
        if ext is None:
            return None, None
        length = struct.unpack("!Q", ext)[0]
    mask = read_exact(stream, 4) if masked else b""
    if masked and mask is None:
        return None, None
    payload = read_exact(stream, length) if length else b""
    if payload is None:
        return None, None
    if masked:
        payload = bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
    return opcode, payload

def send_frame(wfile, opcode, payload):
    n = len(payload)
    header = bytes([0x80 | opcode])
    if n < 126:
        header += bytes([n])
    elif n < 65536:
        header += bytes([126]) + struct.pack("!H", n)
    else:
        header += bytes([127]) + struct.pack("!Q", n)
    wfile.write(header + payload)
    wfile.flush()

class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    def log_message(self, *args):
        pass
    def headers_dict(self):
        return {k.lower(): v for k, v in self.headers.items()}
    def send_bytes(self, status, payload, content_type="text/plain", extra=None):
        self.send_response(status)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(payload)))
        if extra:
            for k, v in extra:
                self.send_header(k, v)
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(payload)
        self.wfile.flush()
    def do_GET(self):
        parsed = urllib.parse.urlparse(self.path)
        path = parsed.path
        if path == "/health":
            self.send_bytes(200, b"ok")
        elif path == "/headers":
            info = {
                "method": "GET",
                "path": self.path,
                "headers": self.headers_dict(),
                "token_env": token,
                "port_env": os.environ["WICK_PLUGIN_PORT"],
                "query": parsed.query,
            }
            self.send_bytes(
                200,
                json.dumps(info).encode(),
                "application/json",
                [("Set-Cookie", "sid=secret; Path=/; HttpOnly"), ("X-Content-Type-Options", "off")],
            )
        elif path == "/redirect":
            self.send_response(302)
            self.send_header("Location", "/foo")
            self.send_header("Set-Cookie", "sid=secret")
            self.send_header("Content-Length", "0")
            self.end_headers()
            self.wfile.flush()
        elif path == "/external":
            self.send_response(302)
            self.send_header("Location", "https://example.com/out")
            self.send_header("Content-Length", "0")
            self.end_headers()
            self.wfile.flush()
        elif path == "/sse":
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.send_header("Cache-Control", "no-cache")
            self.end_headers()
            self.wfile.write(b"data: one\n\n")
            self.wfile.flush()
            while True:
                time.sleep(0.05)
                try:
                    self.wfile.write(b"data: tick\n\n")
                    self.wfile.flush()
                except Exception:
                    break
        elif path == "/ws":
            self.handle_ws(parsed.query)
        elif path == "/ws-reject":
            self.send_bytes(404, b"no")
        else:
            self.send_bytes(404, b"not found")
    def do_POST(self):
        length = int(self.headers.get("Content-Length", "0") or 0)
        body = self.rfile.read(length) if length else b""
        info = {
            "method": "POST",
            "path": self.path,
            "headers": self.headers_dict(),
            "body": body.decode("utf-8", "replace"),
            "token_env": token,
        }
        self.send_bytes(200, json.dumps(info).encode(), "application/json")
    def handle_ws(self, query):
        key = self.headers.get("Sec-WebSocket-Key", "")
        accept = base64.b64encode(
            hashlib.sha1((key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()
        ).decode()
        offered = self.headers.get("Sec-WebSocket-Protocol", "")
        selected = offered.split(",")[0].strip() if offered else ""
        self.send_response(101)
        self.send_header("Upgrade", "websocket")
        self.send_header("Connection", "Upgrade")
        self.send_header("Sec-WebSocket-Accept", accept)
        if selected:
            self.send_header("Sec-WebSocket-Protocol", selected)
        self.end_headers()
        self.wfile.flush()
        if "big=1" in query:
            send_frame(self.wfile, 1, b"x" * 4096)
            try:
                read_frame(self.rfile)
            except Exception:
                pass
            self.close_connection = True
            return
        info = {"headers": self.headers_dict(), "token_env": token, "selected": selected}
        send_frame(self.wfile, 1, json.dumps(info).encode())
        while True:
            opcode, payload = read_frame(self.rfile)
            if opcode is None:
                break
            if opcode == 8:
                send_frame(self.wfile, 8, b"")
                break
            if opcode == 9:
                send_frame(self.wfile, 10, payload)
                continue
            if opcode in (1, 2):
                send_frame(self.wfile, opcode, payload)
        self.close_connection = True

class Server(http.server.ThreadingHTTPServer):
    daemon_threads = True
    allow_reuse_address = True

Server(("127.0.0.1", port), Handler).serve_forever()
"#;

fn mock_script(dir: &Path) -> PathBuf {
    let path = dir.join("mock_proxy_plugin.py");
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

fn plugin_manifest(id: &str, script: &Path, server_extra: Value) -> Value {
    let mut server = json!({
        "command": ["python3", script.display().to_string()],
        "healthPath": "/health",
        "lazy": true,
        "env": {}
    });
    if let (Some(base), Some(extra)) = (server.as_object_mut(), server_extra.as_object()) {
        for (k, v) in extra {
            base.insert(k.clone(), v.clone());
        }
    }
    json!({
        "schemaVersion": 1,
        "id": id,
        "title": id,
        "version": "1.0.0",
        "server": server
    })
}

fn mcp_only_manifest(id: &str) -> Value {
    json!({
        "schemaVersion": 1,
        "id": id,
        "title": id,
        "version": "1.0.0",
        "mcp": {
            "command": ["python3", "-c", "print('mcp')"],
            "env": {"PLUGIN_DIR": "${WICK_PLUGIN_DIR}", "ROOT": "${PROJECT_ROOT}"}
        }
    })
}

async fn send_json(
    app: &Router,
    method: Method,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = axum::http::Request::builder().method(method).uri(uri);
    let body = match body {
        Some(value) => {
            builder = builder.header("content-type", "application/json");
            axum::body::Body::from(value.to_string())
        }
        None => axum::body::Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn add_external(app: &Router, dir: &Path) -> Value {
    let (status, value) = send_json(
        app,
        Method::POST,
        "/api/plugins/external",
        Some(json!({"path": dir.display().to_string()})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{value}");
    value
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
    let mut tick = tokio::time::interval(Duration::from_millis(25));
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

async fn remove_plugin(app: &Router, id: &str) {
    let (status, value) = send_json(
        app,
        Method::DELETE,
        &format!("/api/plugins/external/{id}"),
        None,
    )
    .await;
    assert!(
        status == StatusCode::NO_CONTENT || status == StatusCode::NOT_FOUND,
        "{status}: {value}"
    );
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

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

async fn raw_get(addr: SocketAddr, path: &str) -> String {
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    let request = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    stream.read_to_end(&mut out).await.unwrap();
    String::from_utf8_lossy(&out).into_owned()
}

#[tokio::test]
async fn lazy_plugin_proxies_http_and_strips_headers_and_rewrites_location() {
    let run = running().await;
    let script = mock_script(run.dir.path());
    let pid_file = run.dir.path().join("pids");
    let dir = write_plugin(
        &run.dir.path().join("headers-plugin"),
        &plugin_manifest(
            "headers-plugin",
            &script,
            json!({"env": {"PID_FILE": pid_file.display().to_string()}}),
        ),
    );
    add_external(&run.app, &dir).await;
    assert_eq!(
        plugin_status(&run.app, "headers-plugin").await["state"],
        "idle"
    );
    assert!(read_pids(&pid_file).is_empty());

    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let response = client
        .get(format!("{}/ext/headers-plugin/headers?x=1", run.base()))
        .header("Cookie", "session=secret")
        .header("Authorization", "Bearer secret")
        .header("X-Wick-Plugin-Token", "spoof")
        .header("X-Wick-Plugin-Prefix", "/spoof")
        .header("X-Custom", "kept")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get_all("set-cookie").into_iter().count(),
        0
    );
    assert_eq!(
        response
            .headers()
            .get("x-content-type-options")
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );
    let body: Value = response.json().await.unwrap();
    let headers = &body["headers"];
    let port = body["port_env"].as_str().unwrap();
    assert_eq!(headers["host"], format!("127.0.0.1:{port}"));
    assert!(headers.get("cookie").is_none());
    assert!(headers.get("authorization").is_none());
    assert_eq!(headers["x-wick-plugin-prefix"], "/ext/headers-plugin");
    assert_eq!(headers["x-wick-plugin-token"], body["token_env"]);
    assert!(!body["token_env"].as_str().unwrap().is_empty());
    assert_eq!(headers["x-custom"], "kept");
    assert_eq!(body["query"], "x=1");
    assert_eq!(
        plugin_status(&run.app, "headers-plugin").await["state"],
        "running"
    );
    assert!(!read_pids(&pid_file).is_empty());

    let response = client
        .get(format!("{}/ext/headers-plugin/redirect", run.base()))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FOUND);
    assert_eq!(
        response
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok()),
        Some("/ext/headers-plugin/foo")
    );
    assert_eq!(
        response.headers().get_all("set-cookie").into_iter().count(),
        0
    );
    assert_eq!(
        response
            .headers()
            .get("x-content-type-options")
            .and_then(|v| v.to_str().ok()),
        Some("nosniff")
    );

    let response = client
        .get(format!("{}/ext/headers-plugin/external", run.base()))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FOUND);
    assert_eq!(
        response
            .headers()
            .get("location")
            .and_then(|v| v.to_str().ok()),
        Some("https://example.com/out")
    );

    let response = client
        .post(format!("{}/ext/headers-plugin/echo", run.base()))
        .json(&json!({"hello": "world"}))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let echoed: Value = response.json().await.unwrap();
    assert_eq!(echoed["body"], "{\"hello\":\"world\"}");

    remove_plugin(&run.app, "headers-plugin").await;
}

async fn dev_echo(headers: HeaderMap) -> impl IntoResponse {
    let mut map = serde_json::Map::new();
    for (name, value) in headers.iter() {
        map.insert(
            name.as_str().to_string(),
            Value::String(value.to_str().unwrap_or("").to_string()),
        );
    }
    Json(json!({"headers": map}))
}

#[tokio::test]
async fn dev_mode_proxies_dev_url_without_token_and_returns_502_when_down() {
    let run = running().await;
    let script = mock_script(run.dir.path());
    let dev_app = Router::new().route("/check", get(dev_echo));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dev_addr = listener.local_addr().unwrap();
    let dev_server = tokio::spawn(async move {
        let _ = axum::serve(listener, dev_app).await;
    });
    let dev_url = format!("http://127.0.0.1:{}", dev_addr.port());
    let dir = write_plugin(
        &run.dir.path().join("dev-plugin"),
        &plugin_manifest(
            "dev-plugin",
            &script,
            json!({"devUrl": dev_url, "idleTimeoutMs": 10}),
        ),
    );
    add_external(&run.app, &dir).await;
    let (status, updated) = send_json(
        &run.app,
        Method::PUT,
        "/api/plugins/dev-plugin",
        Some(json!({"devMode": true})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["state"], "dev");
    let client = reqwest::Client::new();
    let response = client
        .get(format!("{}/ext/dev-plugin/check", run.base()))
        .header("Cookie", "session=secret")
        .header("Authorization", "Bearer secret")
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: Value = response.json().await.unwrap();
    assert_eq!(body["headers"]["x-wick-plugin-prefix"], "/ext/dev-plugin");
    assert!(body["headers"].get("x-wick-plugin-token").is_none());
    assert_eq!(
        body["headers"]["host"],
        format!("127.0.0.1:{}", dev_addr.port())
    );
    assert!(body["headers"].get("cookie").is_none());
    assert!(body["headers"].get("authorization").is_none());

    dev_server.abort();
    let _ = dev_server.await;
    let response = client
        .get(format!("{}/ext/dev-plugin/check", run.base()))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    remove_plugin(&run.app, "dev-plugin").await;
}

#[tokio::test]
async fn path_status_and_traversal_checks() {
    let run = running().await;
    let script = mock_script(run.dir.path());
    let server_dir = write_plugin(
        &run.dir.path().join("server-plugin"),
        &plugin_manifest("server-plugin", &script, json!({})),
    );
    add_external(&run.app, &server_dir).await;
    let mcp_dir = write_plugin(
        &run.dir.path().join("mcp-only"),
        &mcp_only_manifest("mcp-only"),
    );
    add_external(&run.app, &mcp_dir).await;

    let raw = raw_get(run.addr, "/ext/server-plugin/%2e%2e/%2e%2e/secret").await;
    assert!(raw.starts_with("HTTP/1.1 400"), "{raw}");
    let raw = raw_get(run.addr, "/ext/server-plugin/a%00b").await;
    assert!(raw.starts_with("HTTP/1.1 400"), "{raw}");
    let raw = raw_get(run.addr, "/ext/Bad_ID/health").await;
    assert!(raw.starts_with("HTTP/1.1 400"), "{raw}");

    let client = reqwest::Client::new();
    let response = client
        .get(format!("{}/ext/mcp-only/anything", run.base()))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert!(response
        .text()
        .await
        .unwrap()
        .contains("has no HTTP server"));

    let response = client
        .get(format!("{}/ext/unknown-plugin/anything", run.base()))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    let (status, body) = send_json(
        &run.app,
        Method::PUT,
        "/api/plugins/server-plugin",
        Some(json!({"enabled": false})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let response = client
        .get(format!("{}/ext/server-plugin/headers", run.base()))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    remove_plugin(&run.app, "server-plugin").await;
    remove_plugin(&run.app, "mcp-only").await;
}

#[tokio::test]
async fn sse_stream_holds_guard_until_stream_drop() {
    let run = running().await;
    let script = mock_script(run.dir.path());
    let pid_file = run.dir.path().join("sse-pids");
    let dir = write_plugin(
        &run.dir.path().join("sse-plugin"),
        &plugin_manifest(
            "sse-plugin",
            &script,
            json!({"idleTimeoutMs": 10, "env": {"PID_FILE": pid_file.display().to_string()}}),
        ),
    );
    add_external(&run.app, &dir).await;
    let client = reqwest::Client::new();
    let response = client
        .get(format!("{}/ext/sse-plugin/sse", run.base()))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut stream = response.bytes_stream();
    let first = tokio::time::timeout(Duration::from_secs(2), stream.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert!(String::from_utf8_lossy(&first).contains("data: one"));
    let pid = *read_pids(&pid_file).first().unwrap();
    run.daemon
        .plugins()
        .reap_idle_at(now_ms() + 1_000_000)
        .await;
    assert_eq!(
        plugin_status(&run.app, "sse-plugin").await["state"],
        "running"
    );
    assert!(alive(pid));
    drop(stream);

    let deadline = Instant::now() + Duration::from_secs(2);
    let mut tick = tokio::time::interval(Duration::from_millis(25));
    tick.tick().await;
    loop {
        run.daemon
            .plugins()
            .reap_idle_at(now_ms() + 1_000_000)
            .await;
        if plugin_status(&run.app, "sse-plugin").await["state"] == "idle" {
            break;
        }
        if Instant::now() >= deadline {
            panic!("idle plugin was not reaped after SSE stream closed");
        }
        tick.tick().await;
    }
    assert!(!alive(pid));
    remove_plugin(&run.app, "sse-plugin").await;
}

#[tokio::test]
async fn crashed_plugin_returns_503() {
    let run = running().await;
    let script = mock_script(run.dir.path());
    let flag = run.dir.path().join("crash.flag");
    let pid_file = run.dir.path().join("crash-pids");
    let dir = write_plugin(
        &run.dir.path().join("crash-plugin"),
        &plugin_manifest(
            "crash-plugin",
            &script,
            json!({"env": {"FLAG_FILE": flag.display().to_string(), "PID_FILE": pid_file.display().to_string()}}),
        ),
    );
    add_external(&run.app, &dir).await;
    let client = reqwest::Client::new();
    let response = client
        .get(format!("{}/ext/crash-plugin/health", run.base()))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    std::fs::write(&flag, b"1").unwrap();
    let status = wait_for_state(&run.app, "crash-plugin", "crashed", Duration::from_secs(10)).await;
    assert_eq!(status["active"], false);
    let response = client
        .get(format!("{}/ext/crash-plugin/health", run.base()))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    remove_plugin(&run.app, "crash-plugin").await;
}

fn ws_request(
    url: &str,
    origin: Option<&str>,
    protocol: Option<&str>,
) -> tokio_tungstenite::tungstenite::handshake::client::Request {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    let mut request = url.into_client_request().unwrap();
    if let Some(origin) = origin {
        request
            .headers_mut()
            .insert("origin", axum::http::HeaderValue::from_str(origin).unwrap());
    }
    if let Some(protocol) = protocol {
        request.headers_mut().insert(
            "sec-websocket-protocol",
            axum::http::HeaderValue::from_str(protocol).unwrap(),
        );
    }
    request.headers_mut().insert(
        "cookie",
        axum::http::HeaderValue::from_static("session=secret"),
    );
    request.headers_mut().insert(
        "authorization",
        axum::http::HeaderValue::from_static("Bearer secret"),
    );
    request.headers_mut().insert(
        "x-wick-plugin-token",
        axum::http::HeaderValue::from_static("spoof"),
    );
    request.headers_mut().insert(
        "x-wick-plugin-prefix",
        axum::http::HeaderValue::from_static("/spoof"),
    );
    request
}

#[tokio::test]
async fn websocket_relay_enforces_origin_protocol_token_and_size() {
    let run = running().await;
    let script = mock_script(run.dir.path());
    let pid_file = run.dir.path().join("ws-pids");
    let dir = write_plugin(
        &run.dir.path().join("ws-plugin"),
        &plugin_manifest(
            "ws-plugin",
            &script,
            json!({"idleTimeoutMs": 10, "maxWsBytes": 1024, "env": {"PID_FILE": pid_file.display().to_string()}}),
        ),
    );
    add_external(&run.app, &dir).await;

    let bad = ws_request(
        &format!("{}/ext/ws-plugin/ws", run.ws_base()),
        Some("http://evil.example"),
        Some("chat"),
    );
    let error = tokio_tungstenite::connect_async(bad).await.unwrap_err();
    match error {
        tokio_tungstenite::tungstenite::Error::Http(response) => {
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
        }
        other => panic!("expected HTTP 403 rejection, got {other:?}"),
    }
    let missing = ws_request(
        &format!("{}/ext/ws-plugin/ws", run.ws_base()),
        None,
        Some("chat"),
    );
    let error = tokio_tungstenite::connect_async(missing).await.unwrap_err();
    match error {
        tokio_tungstenite::tungstenite::Error::Http(response) => {
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
        }
        other => panic!("expected HTTP 403 rejection, got {other:?}"),
    }

    let reject_url = format!("{}/ext/ws-plugin/ws-reject", run.ws_base());
    let origin = format!("http://{}", run.addr);
    let reject = ws_request(&reject_url, Some(&origin), Some("chat"));
    let error = tokio_tungstenite::connect_async(reject).await.unwrap_err();
    match error {
        tokio_tungstenite::tungstenite::Error::Http(response) => {
            assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
        }
        other => panic!("expected upstream 404 mapped to 502, got {other:?}"),
    }

    let url = format!("{}/ext/ws-plugin/ws", run.ws_base());
    let request = ws_request(&url, Some(&origin), Some("chat"));
    let (mut ws, response) = tokio_tungstenite::connect_async(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::SWITCHING_PROTOCOLS);
    assert_eq!(
        response
            .headers()
            .get("sec-websocket-protocol")
            .and_then(|v| v.to_str().ok()),
        Some("chat")
    );
    let first = tokio::time::timeout(Duration::from_secs(2), ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let info: Value = serde_json::from_str(first.into_text().unwrap().as_ref()).unwrap();
    let headers = &info["headers"];
    let port = info["headers"]["host"]
        .as_str()
        .unwrap()
        .split(':')
        .next_back()
        .unwrap();
    assert_eq!(headers["host"], format!("127.0.0.1:{port}"));
    assert_eq!(headers["x-wick-plugin-prefix"], "/ext/ws-plugin");
    assert_eq!(headers["x-wick-plugin-token"], info["token_env"]);
    assert!(headers.get("cookie").is_none());
    assert!(headers.get("authorization").is_none());
    assert_eq!(headers["sec-websocket-protocol"], "chat");
    assert_eq!(info["selected"], "chat");

    use futures::SinkExt;
    ws.send(tokio_tungstenite::tungstenite::Message::Text(
        "hello".into(),
    ))
    .await
    .unwrap();
    let echoed = tokio::time::timeout(Duration::from_secs(2), ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(echoed.into_text().unwrap().as_str(), "hello");

    let pid = *read_pids(&pid_file).first().unwrap();
    run.daemon
        .plugins()
        .reap_idle_at(now_ms() + 1_000_000)
        .await;
    assert_eq!(
        plugin_status(&run.app, "ws-plugin").await["state"],
        "running"
    );
    assert!(alive(pid));
    ws.close(None).await.unwrap();
    drop(ws);
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut tick = tokio::time::interval(Duration::from_millis(25));
    tick.tick().await;
    loop {
        run.daemon
            .plugins()
            .reap_idle_at(now_ms() + 1_000_000)
            .await;
        if plugin_status(&run.app, "ws-plugin").await["state"] == "idle" {
            break;
        }
        if Instant::now() >= deadline {
            panic!("idle plugin was not reaped after WS closed");
        }
        tick.tick().await;
    }
    assert!(!alive(pid));

    let big_url = format!("{}/ext/ws-plugin/ws?big=1", run.ws_base());
    let big_req = ws_request(&big_url, Some(&origin), Some("chat"));
    let (mut big_ws, _) = tokio_tungstenite::connect_async(big_req).await.unwrap();
    let next = tokio::time::timeout(Duration::from_secs(2), big_ws.next())
        .await
        .unwrap();
    match next {
        Some(Ok(tokio_tungstenite::tungstenite::Message::Text(text))) => {
            panic!(
                "oversized frame reached the browser client: {}",
                text.as_str().len()
            );
        }
        Some(Ok(tokio_tungstenite::tungstenite::Message::Close(_))) | Some(Err(_)) | None => {}
        other => panic!("unexpected oversized frame result: {other:?}"),
    }

    let normal_url = format!("{}/ext/ws-plugin/ws", run.ws_base());
    let normal_req = ws_request(&normal_url, Some(&origin), Some("chat"));
    let (mut normal_ws, _) = tokio_tungstenite::connect_async(normal_req).await.unwrap();
    let _info = tokio::time::timeout(Duration::from_secs(2), normal_ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let send_result = normal_ws
        .send(tokio_tungstenite::tungstenite::Message::Text(
            "y".repeat(2048).into(),
        ))
        .await;
    let after = if send_result.is_ok() {
        tokio::time::timeout(Duration::from_secs(2), normal_ws.next())
            .await
            .unwrap()
    } else {
        None
    };
    assert!(
        !matches!(after, Some(Ok(tokio_tungstenite::tungstenite::Message::Text(ref text))) if text.as_str().len() >= 2048),
        "oversized client frame reached the upstream server"
    );

    remove_plugin(&run.app, "ws-plugin").await;
}
