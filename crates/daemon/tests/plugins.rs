#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::body::{to_bytes, Body};
use axum::http::{Method, Request, StatusCode};
use axum::Router;
use futures::StreamExt;
use serde_json::{json, Value};
use tempfile::TempDir;
use tower::ServiceExt;
use wick_daemon::{Config, Daemon};

struct Harness {
    _dir: TempDir,
    config_root: PathBuf,
    daemon: Daemon,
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
    let daemon = Daemon::open(config(dir.path(), config_root.clone()))
        .await
        .unwrap();
    Harness {
        _dir: dir,
        config_root,
        daemon,
    }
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

async fn project_and_session(app: &Router, root: &Path, model: Option<&str>) -> (String, String) {
    let (status, project) = send_json(
        app,
        Method::POST,
        "/api/projects",
        Some(json!({"name": "demo", "root": root.display().to_string()})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{project}");
    let project_id = project["id"].as_str().unwrap().to_string();
    let mut session_body = json!({"projectId": project_id, "title": "first"});
    if let Some(model) = model {
        session_body["model"] = json!(model);
    }
    let (status, session) = send_json(app, Method::POST, "/api/sessions", Some(session_body)).await;
    assert_eq!(status, StatusCode::CREATED, "{session}");
    (project_id, session["id"].as_str().unwrap().to_string())
}

async fn next_plugin_frame(
    stream: &mut std::pin::Pin<
        Box<dyn futures::Stream<Item = Result<axum::body::Bytes, axum::Error>> + Send>,
    >,
    buffer: &mut String,
    generation: u64,
) -> Value {
    let needle = format!("\"generation\":{generation}");
    while !buffer.contains(&needle) {
        let chunk = tokio::time::timeout(Duration::from_secs(3), stream.next())
            .await
            .expect("SSE stream stalled")
            .expect("SSE stream ended")
            .unwrap();
        buffer.push_str(&String::from_utf8_lossy(&chunk));
    }
    assert!(buffer.contains("event: plugins_changed"), "{buffer}");
    let data = buffer
        .lines()
        .filter_map(|line| line.strip_prefix("data:"))
        .find(|line| line.contains(&needle))
        .unwrap();
    serde_json::from_str(data.trim()).unwrap()
}

#[tokio::test]
async fn toggling_craft_plugin_persists_gates_routes_and_emits_generations() {
    let env = harness().await;
    let app = env.daemon.router();
    let root = env._dir.path().join("project");
    std::fs::create_dir_all(&root).unwrap();
    let (project_id, _) = project_and_session(&app, &root, None).await;

    let (status, plugins) = send_json(&app, Method::GET, "/api/plugins", None).await;
    assert_eq!(status, StatusCode::OK);
    assert!(plugins
        .as_array()
        .unwrap()
        .iter()
        .any(|plugin| plugin["id"] == "plugin.craft" && plugin["enabled"] == true));

    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/status/sessions/events")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let mut stream: std::pin::Pin<
        Box<dyn futures::Stream<Item = Result<axum::body::Bytes, axum::Error>> + Send>,
    > = Box::pin(response.into_body().into_data_stream());
    let mut buffer = String::new();

    let (status, dto) = send_json(
        &app,
        Method::PUT,
        "/api/plugins/plugin.craft",
        Some(json!({"enabled": false})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{dto}");
    assert_eq!(dto["enabled"], false);
    assert_eq!(dto["active"], false);
    assert_eq!(dto["state"], "disabled");
    assert_eq!(dto["generation"], 1);
    let frame = next_plugin_frame(&mut stream, &mut buffer, 1).await;
    assert_eq!(frame["pluginId"], "plugin.craft");
    assert_eq!(frame["generation"], 1);

    let saved: Value = serde_json::from_str(
        &std::fs::read_to_string(env.config_root.join("plugins.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(saved["version"], 1);
    assert_eq!(saved["disabled"], json!(["plugin.craft"]));

    for uri in [
        "/figcraft/".to_string(),
        "/craft/".to_string(),
        "/api/craft".to_string(),
        "/api/figcraft/live/?file=test&token=test".to_string(),
        format!("/api/projects/{project_id}/design"),
    ] {
        let (status, _) = send(&app, Method::GET, &uri, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }

    let (status, dto) = send_json(
        &app,
        Method::PUT,
        "/api/plugins/plugin.craft",
        Some(json!({"enabled": true})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{dto}");
    assert_eq!(dto["enabled"], true);
    assert_eq!(dto["active"], true);
    assert_eq!(dto["state"], "running");
    assert_eq!(dto["generation"], 2);
    let frame = next_plugin_frame(&mut stream, &mut buffer, 2).await;
    assert_eq!(frame["pluginId"], "plugin.craft");
    assert_eq!(frame["generation"], 2);

    let (status, _) = send(&app, Method::GET, "/figcraft/", None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(
        &app,
        Method::GET,
        "/api/figcraft/live/?file=test&token=test",
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = send(
        &app,
        Method::GET,
        &format!("/api/projects/{project_id}/design"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
}

#[tokio::test]
async fn a_stale_design_id_in_plugins_json_turns_only_figcraft_off() {
    let dir = tempfile::tempdir().unwrap();
    let config_root = dir.path().join("config");
    std::fs::create_dir_all(&config_root).unwrap();
    std::fs::write(
        config_root.join("plugins.json"),
        r#"{"version":1,"disabled":["plugin.design"],"external":[]}"#,
    )
    .unwrap();
    let daemon = Daemon::open(config(dir.path(), config_root)).await.unwrap();
    let app = daemon.router();
    let (status, _) = send(&app, Method::GET, "/figcraft/", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(&app, Method::GET, "/api/craft", None).await;
    assert_eq!(status, StatusCode::OK);
    let (_, plugins) = send_json(&app, Method::GET, "/api/plugins", None).await;
    assert!(!plugins
        .as_array()
        .unwrap()
        .iter()
        .any(|plugin| plugin["id"] == "plugin.design"));
}

#[tokio::test]
async fn lists_view_plugins_enabled_by_default() {
    let env = harness().await;
    let app = env.daemon.router();
    let (status, plugins) = send_json(&app, Method::GET, "/api/plugins", None).await;
    assert_eq!(status, StatusCode::OK);
    for id in [
        "plugin.usage",
        "plugin.status",
        "plugin.cache",
        "plugin.spec",
    ] {
        assert!(
            plugins
                .as_array()
                .unwrap()
                .iter()
                .any(|plugin| plugin["id"] == id && plugin["enabled"] == true),
            "{id}"
        );
    }
}

#[tokio::test]
async fn lists_workspace_plugins_enabled_by_default() {
    let env = harness().await;
    let app = env.daemon.router();
    let (status, plugins) = send_json(&app, Method::GET, "/api/plugins", None).await;
    assert_eq!(status, StatusCode::OK);
    for id in [
        "plugin.skills",
        "plugin.craft",
        "plugin.prompts",
        "plugin.personas",
    ] {
        assert!(
            plugins
                .as_array()
                .unwrap()
                .iter()
                .any(|plugin| plugin["id"] == id && plugin["enabled"] == true),
            "{id}"
        );
    }
}

#[tokio::test]
async fn lists_service_plugins_enabled_by_default() {
    let env = harness().await;
    let app = env.daemon.router();
    let (status, plugins) = send_json(&app, Method::GET, "/api/plugins", None).await;
    assert_eq!(status, StatusCode::OK);
    for id in [
        "plugin.transcribe",
        "plugin.push",
        "plugin.titles",
        "plugin.supervision",
    ] {
        assert!(
            plugins
                .as_array()
                .unwrap()
                .iter()
                .any(|plugin| plugin["id"] == id && plugin["enabled"] == true),
            "{id}"
        );
    }
}

#[tokio::test]
async fn toggling_service_plugins_updates_runtime_flags() {
    let env = harness().await;
    let app = env.daemon.router();
    let flags = env.daemon.plugins().service_flags();
    for (id, flag) in [
        ("plugin.titles", flags.titles.clone()),
        ("plugin.push", flags.push.clone()),
        ("plugin.supervision", flags.supervision.clone()),
    ] {
        let (status, dto) = send_json(
            &app,
            Method::PUT,
            &format!("/api/plugins/{id}"),
            Some(json!({"enabled": false})),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{id}: {dto}");
        assert!(!flag.load(Ordering::Relaxed), "{id}");
        let (status, dto) = send_json(
            &app,
            Method::PUT,
            &format!("/api/plugins/{id}"),
            Some(json!({"enabled": true})),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{id}: {dto}");
        assert!(flag.load(Ordering::Relaxed), "{id}");
    }
}

#[tokio::test]
async fn disabling_claude_harness_rejects_prompt_without_appending_events() {
    let env = harness().await;
    let app = env.daemon.router();
    let root = env._dir.path().join("project");
    std::fs::create_dir_all(&root).unwrap();
    let (_, session_id) = project_and_session(&app, &root, Some("claude/haiku")).await;

    let (status, dto) = send_json(
        &app,
        Method::PUT,
        "/api/plugins/harness.claude",
        Some(json!({"enabled": false})),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{dto}");
    assert_eq!(dto["enabled"], false);
    assert_eq!(dto["generation"], 1);

    let (status, body) = send(
        &app,
        Method::POST,
        &format!("/api/sessions/{session_id}/prompt"),
        Some(json!({"text": "hello"})),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(body.contains("harness.claude"), "{body}");
    assert!(body.contains("claude/haiku"), "{body}");

    let log = env
        .daemon
        .app_state
        .get_event_log(&session_id)
        .await
        .unwrap();
    assert!(log.replay(None).await.unwrap().is_empty());
}

#[tokio::test]
async fn corrupt_or_future_plugins_json_fails_daemon_open_naming_the_file() {
    for content in [
        "{ not json",
        r#"{"version": 2, "disabled": [], "external": []}"#,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let config_root = dir.path().join("config");
        std::fs::create_dir_all(&config_root).unwrap();
        let file = config_root.join("plugins.json");
        std::fs::write(&file, content).unwrap();
        let err = match Daemon::open(config(dir.path(), config_root)).await {
            Ok(_) => panic!("corrupt plugins.json must fail Daemon::open"),
            Err(error) => error,
        };
        let rendered = format!("{err:#}");
        assert!(
            rendered.contains("plugins.json"),
            "error must name the file: {rendered}"
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), content);
    }
}

#[tokio::test]
async fn builtin_plugin_reload_is_a_bad_request_and_logs_are_empty() {
    let env = harness().await;
    let app = env.daemon.router();
    let (status, body) = send(&app, Method::POST, "/api/plugins/plugin.craft/reload", None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        body,
        "built-in plugins cannot be reloaded; toggle enabled instead"
    );
    let (status, logs) = send_json(&app, Method::GET, "/api/plugins/plugin.craft/logs", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(logs, json!({"lines": []}));
}
