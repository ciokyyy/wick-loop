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

#[tokio::test]
async fn smoke_app_fixture_drives_own_sessions_and_gets_403_on_coding_session() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let data_root = dir.path().join("data");
    let models_dir = data_root.join("models");
    std::fs::create_dir_all(&models_dir).unwrap();
    std::fs::write(
        models_dir.join("catalogue.json"),
        serde_json::to_string(&json!([{
            "id": "opencode-go/glm-5",
            "provider": "opencode-go",
            "label": "GLM-5",
            "kind": "chat",
            "efforts": ["low", "high"],
            "image_input": true,
            "context_window": 200000,
            "source": "pi",
            "stale": false,
            "updated_at": 1
        }]))
        .unwrap(),
    )
    .unwrap();
    let agy_dir = data_root.join("agy-acp/1.5.2");
    std::fs::create_dir_all(&agy_dir).unwrap();
    let fake_agy = agy_dir.join("agy_acp_server.par");
    std::fs::write(&fake_agy, "#!/bin/sh\nexit 1\n").unwrap();
    std::fs::set_permissions(&fake_agy, std::fs::Permissions::from_mode(0o755)).unwrap();

    let pi_dir = data_root.join("pi/v0.12.77");
    std::fs::create_dir_all(&pi_dir).unwrap();
    let fake_pi = "#!/bin/sh\n\
        while IFS= read -r line; do\n\
          id=$(printf '%s' \"$line\" | sed -n 's/^{\"jsonrpc\":\"2.0\",\"id\":\\([^,}]*\\).*/\\1/p')\n\
          rpcid=$(printf '%s' \"$line\" | sed -n 's/.*\"id\":\\(\"[^\"]*\"\\).*/\\1/p')\n\
          case \"$line\" in\n\
            *\"get_available_models\"*)\n\
              printf '{\"id\":%s,\"success\":true,\"data\":{\"models\":[{\"id\":\"glm-5\",\"provider\":\"opencode-go\",\"name\":\"GLM-5\",\"reasoning\":true,\"input\":[\"text\",\"image\"],\"contextWindow\":200000}]}}\\n' \"$rpcid\"\n\
              ;;\n\
            *\"get_available_thinking_levels\"*)\n\
              printf '{\"id\":%s,\"success\":true,\"data\":{\"levels\":[\"low\",\"high\"]}}\\n' \"$rpcid\"\n\
              ;;\n\
            *\"set_model\"*)\n\
              printf '{\"id\":%s,\"success\":true,\"data\":{}}\\n' \"$rpcid\"\n\
              ;;\n\
            *\"initialize\"*)\n\
              printf '{\"jsonrpc\":\"2.0\",\"id\":%s,\"result\":{\"protocolVersion\":1,\"agentCapabilities\":{}}}\\n' \"$id\"\n\
              ;;\n\
            *\"session/new\"*)\n\
              printf '{\"jsonrpc\":\"2.0\",\"id\":%s,\"result\":{\"sessionId\":\"pi-s1\",\"configOptions\":[{\"id\":\"model\",\"name\":\"Model\",\"type\":\"select\",\"currentValue\":\"opencode-go/glm-5\",\"options\":[{\"value\":\"opencode-go/glm-5\",\"name\":\"opencode-go: GLM-5\"}]}]}}\\n' \"$id\"\n\
              ;;\n\
            *\"session/set_config_option\"*)\n\
              printf '{\"jsonrpc\":\"2.0\",\"id\":%s,\"result\":{\"configOptions\":[]}}\\n' \"$id\"\n\
              ;;\n\
            *\"session/prompt\"*)\n\
              printf '{\"jsonrpc\":\"2.0\",\"method\":\"session/update\",\"params\":{\"sessionId\":\"pi-s1\",\"update\":{\"sessionUpdate\":\"agent_message_chunk\",\"content\":{\"type\":\"text\",\"text\":\"from-pi\"}}}}\\n'\n\
              printf '{\"jsonrpc\":\"2.0\",\"id\":%s,\"result\":{\"stopReason\":\"end_turn\"}}\\n' \"$id\"\n\
              ;;\n\
          esac\n\
        done\n";
    let pi_bin = pi_dir.join("pi");
    std::fs::write(&pi_bin, fake_pi).unwrap();
    std::fs::set_permissions(&pi_bin, std::fs::Permissions::from_mode(0o755)).unwrap();

    let (daemon, app, _port, server) = start(&dir).await;
    let (status, text) = send(
        &app,
        Method::PUT,
        "/api/providers/opencode-go/key",
        None,
        Some(json!({"key": "sk-test"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let project_dir = dir.path().join("project");
    std::fs::create_dir_all(&project_dir).unwrap();
    let (status, text) = send(
        &app,
        Method::POST,
        "/api/projects",
        None,
        Some(json!({"name": "Coding", "root": project_dir.display().to_string()})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{text}");
    let project: Value = serde_json::from_str(&text).unwrap();
    let (status, text) = send(
        &app,
        Method::POST,
        "/api/sessions",
        None,
        Some(json!({"projectId": project["id"], "title": "Main", "model": "opencode-go/glm-5"})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{text}");
    let coding_session: Value = serde_json::from_str(&text).unwrap();
    let coding_sid = coding_session["id"].as_str().unwrap().to_string();

    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let (status, text) = send(
        &app,
        Method::POST,
        "/api/plugins/external",
        None,
        Some(json!({"path": fixtures.join("smoke-app-default").display().to_string()})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "smoke-app-default: {text}");
    wait_for_running(&app, "smoke-app-default").await;

    let drive_uri = format!(
        "/ext/smoke-app-default/smoke/drive?codingSessionId={coding_sid}&model=opencode-go%2Fglm-5"
    );
    let (status, text) = send(&app, Method::POST, &drive_uri, None, None).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let result: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(result["archiveStatus"], 200, "{result}");
    assert_eq!(result["codingGetStatus"], 403, "{result}");
    assert_eq!(result["codingPromptStatus"], 403, "{result}");
    let (status, text) = send(&app, Method::GET, "/api/sessions", None, None).await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let listed: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(listed.as_array().unwrap().len(), 1, "{listed}");
    assert_eq!(listed[0]["id"], coding_sid);

    let (status, text) = send(
        &app,
        Method::GET,
        "/api/sessions?projectId=app_smoke-app-default",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    let app_listed: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(app_listed[0]["id"], result["sessionId"], "{app_listed}");

    server.abort();
    drop(daemon);
}

#[tokio::test]
async fn smoke_app_custom_fixture_installs_and_serves_entry() {
    let dir = tempfile::tempdir().unwrap();
    let (daemon, app, _port, server) = start(&dir).await;
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let (status, text) = send(
        &app,
        Method::POST,
        "/api/plugins/external",
        None,
        Some(json!({"path": fixtures.join("smoke-app-custom").display().to_string()})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{text}");
    wait_for_running(&app, "smoke-app-custom").await;

    let (status, text) = send(
        &app,
        Method::GET,
        "/ext/smoke-app-custom/ui/app.mjs",
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{text}");
    assert!(text.contains("hostApi?.blocks?.mount"), "{text}");

    server.abort();
    drop(daemon);
}
