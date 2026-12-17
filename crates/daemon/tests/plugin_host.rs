#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::path::Path;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use axum::Router;
use serde_json::{json, Value};
use tempfile::TempDir;
use tower::ServiceExt;
use wick_daemon::{Config, Daemon};

const MOCK: &str = r#"import http.server
import json
import os
import urllib.error
import urllib.request

port = int(os.environ["WICK_PLUGIN_PORT"])
token = os.environ.get("WICK_PLUGIN_TOKEN", "")
host_api = os.environ["WICK_HOST_API"]
project_id = os.environ["PROJECT_ID"]
capture_file = os.environ["CAPTURE_FILE"]
token_file = os.environ.get("TOKEN_FILE")
if token_file:
    with open(token_file, "w") as f:
        f.write(token)

def resolve():
    request = urllib.request.Request(
        host_api + "/projects/" + project_id,
        headers={"Authorization": "Bearer " + token},
    )
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            return response.status, response.read().decode()
    except urllib.error.HTTPError as error:
        return error.code, error.read().decode()

class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass
    def do_GET(self):
        if self.path == "/health":
            status, body = resolve()
            with open(capture_file, "w") as f:
                json.dump({"host_api": host_api, "status": status, "body": body}, f)
            payload = b"ok" if status == 200 else b"host api failed"
            self.send_response(200 if status == 200 else 503)
            self.send_header("Content-Length", str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)
        elif self.path == "/info":
            payload = json.dumps(
                {"authorization": self.headers.get("Authorization", "")}
            ).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(payload)))
            self.end_headers()
            self.wfile.write(payload)
        else:
            self.send_response(404)
            self.send_header("Content-Length", "0")
            self.end_headers()

http.server.HTTPServer(("127.0.0.1", port), Handler).serve_forever()
"#;

fn config(dir: &Path, config_root: std::path::PathBuf) -> Config {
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

async fn send(
    app: &Router,
    method: Method,
    uri: &str,
    authorization: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, String) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(value) = authorization {
        builder = builder.header("Authorization", value);
    }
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
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

async fn wait_for_running(app: &Router, id: &str) {
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut tick = tokio::time::interval(Duration::from_millis(50));
    tick.tick().await;
    loop {
        let (status, text) = send(app, Method::GET, "/api/plugins", None, None).await;
        assert_eq!(status, StatusCode::OK, "{text}");
        let plugins: Value = serde_json::from_str(&text).unwrap();
        if let Some(plugin) = plugins
            .as_array()
            .unwrap()
            .iter()
            .find(|plugin| plugin["id"] == id)
        {
            if plugin["state"] == "running" {
                return;
            }
            if plugin["state"] == "crashed" {
                panic!("plugin crashed: {plugin}");
            }
        }
        assert!(Instant::now() < deadline, "plugin did not start: {text}");
        tick.tick().await;
    }
}

async fn start(dir: &TempDir) -> (Daemon, Router, u16, tokio::task::JoinHandle<()>) {
    let config_root = dir.path().join("config");
    let daemon = Daemon::open(config(dir.path(), config_root)).await.unwrap();
    let app = daemon.router();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    daemon.set_bound_port(port).unwrap();
    let served = app.clone();
    let server = tokio::spawn(async move {
        let _ = axum::serve(listener, served).await;
    });
    (daemon, app, port, server)
}

#[tokio::test]
async fn plugin_child_resolves_project_during_health_check_with_host_api_token() {
    let dir = tempfile::tempdir().unwrap();
    let (daemon, app, port, server) = start(&dir).await;
    let project_dir = dir.path().join("project");
    std::fs::create_dir_all(&project_dir).unwrap();

    let (status, text) = send(
        &app,
        Method::POST,
        "/api/projects",
        None,
        Some(json!({
            "name": "Host API Project",
            "root": project_dir.display().to_string(),
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{text}");
    let project: Value = serde_json::from_str(&text).unwrap();
    let project_id = project["id"].as_str().unwrap().to_string();
    let project_root = project["root"].as_str().unwrap().to_string();

    let plugin_dir = dir.path().join("config/plugins/host-api-child");
    std::fs::create_dir_all(&plugin_dir).unwrap();
    let script = plugin_dir.join("mock.py");
    std::fs::write(&script, MOCK).unwrap();
    let capture = dir.path().join("capture.json");
    let token_file = dir.path().join("token.txt");
    let manifest = json!({
        "schemaVersion": 1,
        "id": "host-api-child",
        "title": "Host API Child",
        "version": "1.0.0",
        "capabilities": ["projects.read"],
        "server": {
            "command": ["python3", script.display().to_string()],
            "healthPath": "/health",
            "lazy": false,
            "env": {
                "PROJECT_ID": project_id,
                "CAPTURE_FILE": capture.display().to_string(),
                "TOKEN_FILE": token_file.display().to_string(),
            }
        }
    });
    std::fs::write(plugin_dir.join("plugin.json"), manifest.to_string()).unwrap();
    let (status, text) = send(
        &app,
        Method::POST,
        "/api/plugins/external",
        None,
        Some(json!({"path": plugin_dir.display().to_string()})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{text}");

    wait_for_running(&app, "host-api-child").await;
    let captured: Value =
        serde_json::from_str(&std::fs::read_to_string(&capture).unwrap()).unwrap();
    assert_eq!(
        captured["host_api"],
        format!("http://127.0.0.1:{port}/plugin-host/v1")
    );
    assert_eq!(captured["status"], 200, "{captured}");
    let resolved: Value = serde_json::from_str(captured["body"].as_str().unwrap()).unwrap();
    assert_eq!(
        resolved,
        json!({"id": project_id, "name": "Host API Project", "root": project_root})
    );

    let token = std::fs::read_to_string(&token_file).unwrap();
    assert!(!token.is_empty());
    let (status, text) = send(
        &app,
        Method::GET,
        &format!("/plugin-host/v1/projects/{project_id}"),
        Some(&format!("Bearer {token}")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let (status, text) = send(&app, Method::GET, "/ext/host-api-child/info", None, None).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(!text.contains(&token), "{text}");

    let (status, text) = send(
        &app,
        Method::DELETE,
        "/api/plugins/external/host-api-child",
        None,
        None,
    )
    .await;
    assert!(status.is_success(), "{status} {text}");
    let (status, text) = send(
        &app,
        Method::GET,
        &format!("/plugin-host/v1/projects/{project_id}"),
        Some(&format!("Bearer {token}")),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{text}");

    server.abort();
    drop(daemon);
}
