#![allow(clippy::unwrap_used, clippy::expect_used)]
use api::routes::PromptImageDto;
use api::{build_router, AppState, SessionDriver};
use async_trait::async_trait;
use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use std::sync::{Arc, Mutex};
use store::{DataRoot, ProjectsStore, SessionMeta, SessionsStore};
use tower::ServiceExt;
use wick_core::events::EventBus;

#[derive(Default)]
struct Driver {
    configured: Mutex<Vec<String>>,
    images: Mutex<Vec<usize>>,
    texts: Mutex<Vec<String>>,
    wakes: Mutex<Vec<String>>,
    fail: bool,
}
#[async_trait]
impl SessionDriver for Driver {
    async fn prompt(&self, _: &str, text: &str, images: Vec<PromptImageDto>) -> Result<(), String> {
        self.images.lock().unwrap().push(images.len());
        self.texts.lock().unwrap().push(text.to_string());
        Ok(())
    }
    async fn cancel(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    async fn wake(&self, _: &str, text: &str, _: Vec<PromptImageDto>) -> Result<(), String> {
        self.wakes.lock().unwrap().push(text.to_string());
        Ok(())
    }
    async fn connect(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    async fn configure_model(
        &self,
        _: &str,
        model: &str,
        effort: Option<&str>,
    ) -> Result<(), String> {
        if self.fail {
            return Err("refused".into());
        }
        self.configured
            .lock()
            .unwrap()
            .push(format!("{model}:{}", effort.unwrap_or("")));
        Ok(())
    }
}

struct BlockingDriver {
    started: tokio::sync::Notify,
    release: tokio::sync::Notify,
    finished: tokio::sync::Notify,
    fail: bool,
}

#[async_trait]
impl SessionDriver for BlockingDriver {
    async fn prompt(&self, _: &str, _: &str, _: Vec<PromptImageDto>) -> Result<(), String> {
        self.started.notify_one();
        self.release.notified().await;
        let result = if self.fail {
            Err("driver failed".into())
        } else {
            Ok(())
        };
        self.finished.notify_one();
        result
    }
    async fn cancel(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    async fn wake(&self, id: &str, text: &str, images: Vec<PromptImageDto>) -> Result<(), String> {
        self.prompt(id, text, images).await
    }
    async fn connect(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    async fn configure_model(&self, _: &str, _: &str, _: Option<&str>) -> Result<(), String> {
        Ok(())
    }
}

async fn state_with_driver<D: SessionDriver + 'static>(
    dir: &std::path::Path,
    driver: Arc<D>,
) -> AppState {
    let root = DataRoot::new(dir);
    let projects = ProjectsStore::load(root.projects_file()).await.unwrap();
    let sessions = SessionsStore::load(root.clone()).await.unwrap();
    sessions
        .insert(SessionMeta {
            id: "s1".into(),
            model: "gemini-3.8-flash".into(),
            ..SessionMeta::default()
        })
        .await
        .unwrap();
    let models = Arc::new(api::models::ModelCatalogue::new(
        root.model_catalogue_file(),
        vec![Arc::new(Listed(
            "agy",
            &[
                ("gemini-3.8-flash", &["low", "medium", "high"]),
                ("gemini-4", &["low", "medium", "high"]),
                ("claude-opus-5-5", &["low", "medium", "high"]),
                ("gpt-oss-120b", &["medium"]),
            ],
        ))],
    ));
    models.refresh().await.unwrap();
    AppState::new(root, projects, sessions, Arc::new(EventBus::default()))
        .with_driver(driver)
        .with_models(models)
}

async fn state(dir: &std::path::Path, driver: Arc<Driver>) -> AppState {
    state_with_driver(dir, driver).await
}
fn req(method: &str, path: &str, body: serde_json::Value) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(path)
        .header("content-type", "application/json")
        .body(Body::from(body.to_string()))
        .unwrap()
}

#[tokio::test]
async fn model_and_effort_are_validated_applied_and_persisted_together() {
    let dir = tempfile::tempdir().unwrap();
    let driver = Arc::new(Driver::default());
    let state = state(dir.path(), driver.clone()).await;
    let app = build_router(state.clone());
    let response = app
        .oneshot(req(
            "PATCH",
            "/api/sessions/s1",
            serde_json::json!({"model":"claude-opus-5-5","thoughtLevel":"high"}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        state.sessions.get("s1").await.unwrap().model,
        "claude-opus-5-5"
    );
    assert_eq!(
        driver.configured.lock().unwrap().as_slice(),
        ["claude-opus-5-5:high"]
    );
}

#[tokio::test]
async fn invalid_efforts_busy_sessions_and_driver_failure_do_not_change_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(
        dir.path(),
        Arc::new(Driver {
            fail: true,
            ..Driver::default()
        }),
    )
    .await;
    let app = build_router(state.clone());
    for (body, status) in [
        (
            serde_json::json!({"model":"gpt-oss-120b","thoughtLevel":"max"}),
            StatusCode::BAD_REQUEST,
        ),
        (
            serde_json::json!({"model":"missing"}),
            StatusCode::BAD_REQUEST,
        ),
        (
            serde_json::json!({"model":"gpt-oss-120b","thoughtLevel":"medium"}),
            StatusCode::CONFLICT,
        ),
    ] {
        assert_eq!(
            app.clone()
                .oneshot(req("PATCH", "/api/sessions/s1", body))
                .await
                .unwrap()
                .status(),
            status
        );
    }
    state.steers.queue("s1").set_turn_active(true).await;
    assert_eq!(
        app.oneshot(req(
            "PATCH",
            "/api/sessions/s1",
            serde_json::json!({"model":"gpt-oss-120b"})
        ))
        .await
        .unwrap()
        .status(),
        StatusCode::CONFLICT
    );
    assert_eq!(
        state.sessions.get("s1").await.unwrap().model,
        "gemini-3.8-flash"
    );
}

#[tokio::test]
async fn images_over_the_default_two_megabyte_body_limit_reach_the_driver() {
    let dir = tempfile::tempdir().unwrap();
    let driver = Arc::new(Driver::default());
    let state = state(dir.path(), driver.clone()).await;
    let app = build_router(state);
    let response = app.oneshot(req("POST", "/api/sessions/s1/prompt", serde_json::json!({"text":"", "images":[{"mimeType":"image/png", "dataBase64":"A".repeat(3*1024*1024)}]}))).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(driver.images.lock().unwrap().as_slice(), [1]);
}

#[tokio::test]
async fn images_sent_during_a_turn_are_queued_as_a_steer() {
    let dir = tempfile::tempdir().unwrap();
    let driver = Arc::new(Driver::default());
    let state = state(dir.path(), driver.clone()).await;
    state.steers.queue("s1").set_turn_active(true).await;
    let app = build_router(state.clone());
    let response = app.oneshot(req("POST", "/api/sessions/s1/prompt", serde_json::json!({"text":"see image", "images":[{"mimeType":"image/png", "dataBase64":"AAAA"}]}))).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(driver.images.lock().unwrap().is_empty());
    let entries = state.steers.queue("s1").entries().await;
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].images.len(), 1);
    assert_eq!(entries[0].images[0].data_base64, "AAAA");
    let log = state.get_event_log("s1").await.unwrap();
    let events = log.replay(None).await.unwrap();
    let queued = events
        .iter()
        .find(|event| event.kind == wick_core::events::EventKind::SteerQueued)
        .unwrap();
    assert_eq!(queued.data["imagesCount"], 1);
}

#[tokio::test]
async fn an_explicit_empty_effort_clears_a_previously_saved_effort() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path(), Arc::new(Driver::default())).await;
    state
        .sessions
        .update_thought_level("s1", Some("high".into()))
        .await
        .unwrap();
    let app = build_router(state.clone());
    let response = app
        .oneshot(req(
            "PATCH",
            "/api/sessions/s1",
            serde_json::json!({"thoughtLevel":""}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(state.sessions.get("s1").await.unwrap().thought_level, None);
}

#[tokio::test]
async fn new_sessions_use_the_default_model_and_reject_unknown_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path(), Arc::new(Driver::default())).await;
    let project = state
        .projects
        .insert(store::Project {
            id: "p1".into(),
            name: "project".into(),
            root: dir.path().to_path_buf(),
            tools: Vec::new(),
            env: Default::default(),
            default_model: None,
            default_reasoning_effort: None,
            ..Default::default()
        })
        .await
        .unwrap();
    let app = build_router(state);
    let settings = api::state::Settings {
        default_model: "claude-opus-5-5".into(),
        ..Default::default()
    };
    let response = app
        .clone()
        .oneshot(req(
            "PUT",
            "/api/settings",
            serde_json::to_value(&settings).unwrap(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let response = app
        .clone()
        .oneshot(req(
            "POST",
            "/api/sessions",
            serde_json::json!({"projectId":project.id}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let session: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(session["model"], "claude-opus-5-5");
    let unknown = api::state::Settings {
        default_model: "missing".into(),
        ..Default::default()
    };
    let response = app
        .oneshot(req(
            "PUT",
            "/api/settings",
            serde_json::to_value(&unknown).unwrap(),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

struct Listed(
    &'static str,
    &'static [(&'static str, &'static [&'static str])],
);

#[async_trait]
impl api::models::Source for Listed {
    fn name(&self) -> &'static str {
        self.0
    }
    async fn fetch(&self) -> Result<Vec<api::models::ModelEntry>, api::models::CatalogueError> {
        Ok(self
            .1
            .iter()
            .map(|(id, efforts)| api::models::ModelEntry {
                id: (*id).into(),
                provider: self.0.into(),
                label: (*id).into(),
                kind: "chat".into(),
                efforts: efforts.iter().map(|effort| (*effort).into()).collect(),
                image_input: true,
                context_window: 1000,
                source: String::new(),
                stale: false,
                updated_at: 0,
                cost: None,
            })
            .collect())
    }
}

#[tokio::test]
async fn a_model_from_another_harness_drops_the_old_resume_token_and_the_same_harness_keeps_it() {
    let dir = tempfile::tempdir().unwrap();
    let state = state(dir.path(), Arc::new(Driver::default())).await;
    let sources: Vec<Arc<dyn api::models::Source>> = vec![
        Arc::new(Listed(
            "agy",
            &[("gemini-3.8-flash", &[]), ("gemini-4", &[])],
        )),
        Arc::new(Listed("claude", &[("claude/haiku", &[])])),
    ];
    let models = Arc::new(api::models::ModelCatalogue::new(
        dir.path().join("catalogue.json"),
        sources,
    ));
    models.refresh().await.unwrap();
    let state = state.with_models(models);
    let mut meta = state.sessions.get("s1").await.unwrap();
    meta.resume_token = Some("agy-conversation".into());
    state.sessions.save(&meta).await.unwrap();
    let app = build_router(state.clone());
    for (model, token) in [
        ("gemini-4", Some("agy-conversation")),
        ("claude/haiku", None),
    ] {
        let response = app
            .clone()
            .oneshot(req(
                "PATCH",
                "/api/sessions/s1",
                serde_json::json!({ "model": model }),
            ))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let saved = state.sessions.get("s1").await.unwrap();
        assert_eq!(saved.resume_token.as_deref(), token, "{model}");
    }
}

async fn project_state(
    dir: &std::path::Path,
    driver: Arc<Driver>,
) -> (AppState, std::path::PathBuf) {
    let state = state(dir, driver).await;
    let root = dir.join("project");
    std::fs::create_dir_all(&root).unwrap();
    state
        .projects
        .insert(store::Project {
            id: "p1".into(),
            name: "project".into(),
            root: root.clone(),
            tools: Vec::new(),
            env: Default::default(),
            default_model: None,
            default_reasoning_effort: None,
            ..Default::default()
        })
        .await
        .unwrap();
    let mut meta = state.sessions.get("s1").await.unwrap();
    meta.project_id = "p1".into();
    state.sessions.save(&meta).await.unwrap();
    (state, root)
}

fn encoded(bytes: &[u8]) -> String {
    use ct_codecs::{Base64, Encoder};
    Base64::encode_to_string(bytes).unwrap()
}

async fn last_prompt_text(state: &AppState) -> String {
    let log = state.get_event_log("s1").await.unwrap();
    let events = log.replay(None).await.unwrap();
    events
        .iter()
        .rev()
        .find(|event| event.kind == wick_core::events::EventKind::Prompt)
        .unwrap()
        .data["text"]
        .as_str()
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn a_prompt_file_is_saved_under_the_project_and_named_in_the_prompt() {
    let dir = tempfile::tempdir().unwrap();
    let driver = Arc::new(Driver::default());
    let (state, root) = project_state(dir.path(), driver.clone()).await;
    let app = build_router(state.clone());
    let pdf = b"%PDF-1.7 notes".to_vec();
    let response = app
        .oneshot(req(
            "POST",
            "/api/sessions/s1/prompt",
            serde_json::json!({
                "text": "read this",
                "images": [{"mimeType":"image/png","dataBase64":encoded(&[0,0,0]),"name":"shot.png"}],
                "files": [{"name":"notes.pdf","dataBase64":encoded(&pdf)}]
            }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let attachments = root.join(".wick/files/s1");
    assert_eq!(std::fs::read(attachments.join("notes.pdf")).unwrap(), pdf);
    assert_eq!(
        std::fs::read(attachments.join("shot.png")).unwrap(),
        vec![0, 0, 0]
    );
    let expected = "read this\nAttached file saved at .wick/files/s1/notes.pdf";
    assert_eq!(driver.texts.lock().unwrap().as_slice(), [expected]);
    assert_eq!(last_prompt_text(&state).await, expected);
}

#[tokio::test]
async fn a_steer_file_is_saved_and_named_in_the_queued_text() {
    let dir = tempfile::tempdir().unwrap();
    let driver = Arc::new(Driver::default());
    let (state, root) = project_state(dir.path(), driver).await;
    state.steers.queue("s1").set_turn_active(true).await;
    let app = build_router(state.clone());
    let response = app
        .oneshot(req(
            "POST",
            "/api/sessions/s1/steer",
            serde_json::json!({
                "text": "and this",
                "files": [{"name":"log.txt","dataBase64":encoded(b"line")}]
            }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        std::fs::read(root.join(".wick/files/s1/log.txt")).unwrap(),
        b"line"
    );
    let entries = state.steers.queue("s1").entries().await;
    assert_eq!(
        entries[0].text,
        "and this\nAttached file saved at .wick/files/s1/log.txt"
    );
}

#[tokio::test]
async fn hostile_and_repeated_names_stay_inside_the_session_directory() {
    let dir = tempfile::tempdir().unwrap();
    let driver = Arc::new(Driver::default());
    let (state, root) = project_state(dir.path(), driver).await;
    let app = build_router(state);
    let files: Vec<serde_json::Value> = ["../../etc/passwd", "notes.pdf", "notes.pdf", ".."]
        .iter()
        .map(|name| serde_json::json!({"name": name, "dataBase64": encoded(b"x")}))
        .collect();
    let response = app
        .oneshot(req(
            "POST",
            "/api/sessions/s1/prompt",
            serde_json::json!({"text":"", "files": files}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let attachments = root.join(".wick/files/s1");
    let mut saved: Vec<String> = std::fs::read_dir(&attachments)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    saved.sort();
    assert_eq!(saved, ["file", "notes-2.pdf", "notes.pdf", "passwd"]);
}

#[tokio::test]
async fn the_project_gitignore_ignores_attachments() {
    let dir = tempfile::tempdir().unwrap();
    let driver = Arc::new(Driver::default());
    let (state, root) = project_state(dir.path(), driver).await;
    let app = build_router(state);
    let body = serde_json::json!({
        "text": "",
        "files": [{"name":"a.txt", "dataBase64": encoded(b"a")}]
    });
    app.clone()
        .oneshot(req("POST", "/api/sessions/s1/prompt", body.clone()))
        .await
        .unwrap();
    let ignore = root.join(".wick/.gitignore");
    assert_eq!(std::fs::read_to_string(&ignore).unwrap(), "files/\n");
    std::fs::write(&ignore, "files/\n# mine\n").unwrap();
    let response = app
        .oneshot(req("POST", "/api/sessions/s1/prompt", body))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        std::fs::read_to_string(&ignore).unwrap(),
        "files/\n# mine\n"
    );
}

#[tokio::test]
async fn a_prompt_without_attachments_leaves_the_project_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let driver = Arc::new(Driver::default());
    let (state, root) = project_state(dir.path(), driver).await;
    let app = build_router(state);
    let response = app
        .oneshot(req(
            "POST",
            "/api/sessions/s1/prompt",
            serde_json::json!({"text": "just text"}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(!root.join(".wick").exists());
}

#[tokio::test]
async fn non_image_files_have_no_limit_while_images_keep_theirs() {
    let dir = tempfile::tempdir().unwrap();
    let driver = Arc::new(Driver::default());
    let (state, root) = project_state(dir.path(), driver).await;
    let app = build_router(state);
    let files: Vec<serde_json::Value> = (0..8)
        .map(|index| serde_json::json!({"name": format!("f{index}.bin"), "dataBase64": encoded(b"x")}))
        .collect();
    let response = app
        .clone()
        .oneshot(req(
            "POST",
            "/api/sessions/s1/prompt",
            serde_json::json!({"text":"", "files": files}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        std::fs::read_dir(root.join(".wick/files/s1"))
            .unwrap()
            .count(),
        8
    );
    let images: Vec<serde_json::Value> = (0..6)
        .map(|_| serde_json::json!({"mimeType":"image/png","dataBase64":encoded(&[0,0,0])}))
        .collect();
    let response = app
        .oneshot(req(
            "POST",
            "/api/sessions/s1/prompt",
            serde_json::json!({"text":"", "images": images}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn async_prompt_returns_202_after_persisting_prompt_and_working_status() {
    let dir = tempfile::tempdir().unwrap();
    let driver = Arc::new(BlockingDriver {
        started: tokio::sync::Notify::new(),
        release: tokio::sync::Notify::new(),
        finished: tokio::sync::Notify::new(),
        fail: false,
    });
    let state = state_with_driver(dir.path(), driver.clone()).await;
    let app = build_router(state.clone());
    let response = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        app.oneshot(req(
            "POST",
            "/api/sessions/s1/prompt?async=true",
            serde_json::json!({"text": "hello async"}),
        )),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    let events = state
        .get_event_log("s1")
        .await
        .unwrap()
        .replay(None)
        .await
        .unwrap();
    assert!(events.iter().any(|event| {
        event.kind == wick_core::events::EventKind::Prompt && event.data["text"] == "hello async"
    }));
    assert!(events.iter().any(|event| {
        event.kind == wick_core::events::EventKind::Status && event.data["state"] == "working"
    }));
    tokio::time::timeout(std::time::Duration::from_secs(2), driver.started.notified())
        .await
        .unwrap();
    driver.release.notify_one();
    tokio::time::timeout(
        std::time::Duration::from_secs(2),
        driver.finished.notified(),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn a_message_outlives_a_client_that_leaves_during_the_engine_start() {
    for route in ["prompt", "steer"] {
        client_leaves_during_the_engine_start(route).await;
    }
}

async fn client_leaves_during_the_engine_start(route: &str) {
    let dir = tempfile::tempdir().unwrap();
    let driver = Arc::new(BlockingDriver {
        started: tokio::sync::Notify::new(),
        release: tokio::sync::Notify::new(),
        finished: tokio::sync::Notify::new(),
        fail: true,
    });
    let state = state_with_driver(dir.path(), driver.clone()).await;
    let request = req(
        "POST",
        &format!("/api/sessions/s1/{route}"),
        serde_json::json!({"text": "hello"}),
    );
    let two_seconds = std::time::Duration::from_secs(2);
    tokio::select! {
        response = build_router(state).oneshot(request) => panic!("answered early: {response:?}"),
        started = tokio::time::timeout(two_seconds, driver.started.notified()) => started.unwrap(),
    }
    driver.release.notify_one();
    tokio::time::timeout(two_seconds, driver.finished.notified())
        .await
        .unwrap_or_else(|_| panic!("{route}: the engine start was dropped with its client"));
}

#[tokio::test]
async fn a_turn_that_died_with_its_daemon_is_ended_once() {
    use wick_core::events::{EventKind, SessionEvent};
    let dir = tempfile::tempdir().unwrap();
    let state = state_with_driver(dir.path(), Arc::new(Driver::default())).await;
    let log = state.get_event_log("s1").await.unwrap();
    let working = SessionEvent::new(
        "s1",
        0,
        EventKind::Status,
        serde_json::json!({"state": "working"}),
    );
    log.append(working).await.unwrap();

    let restored = state_with_driver(dir.path(), Arc::new(Driver::default())).await;
    let meta = restored.sessions.get("s1").await.unwrap();
    api::close_dead_turn(&restored, &meta, "stopped").await;
    api::close_dead_turn(&restored, &meta, "stopped").await;
    let log = restored.get_event_log("s1").await.unwrap();
    let events = log.replay(None).await.unwrap();
    assert_eq!(events.len(), 3, "{events:?}");
    assert_eq!(events[1].kind, EventKind::Error);
    assert_eq!(events[1].data["terminal"], true);
    assert_eq!(events[2].data["state"], "idle");
}

#[tokio::test]
async fn async_prompt_driver_failure_publishes_error_and_idle_status() {
    let dir = tempfile::tempdir().unwrap();
    let driver = Arc::new(BlockingDriver {
        started: tokio::sync::Notify::new(),
        release: tokio::sync::Notify::new(),
        finished: tokio::sync::Notify::new(),
        fail: true,
    });
    let state = state_with_driver(dir.path(), driver.clone()).await;
    let app = build_router(state.clone());
    let response = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        app.oneshot(req(
            "POST",
            "/api/sessions/s1/prompt?async=true",
            serde_json::json!({"text": "fail later"}),
        )),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(response.status(), StatusCode::ACCEPTED);
    tokio::time::timeout(std::time::Duration::from_secs(2), driver.started.notified())
        .await
        .unwrap();
    driver.release.notify_one();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    let mut tick = tokio::time::interval(std::time::Duration::from_millis(10));
    loop {
        let events = state
            .get_event_log("s1")
            .await
            .unwrap()
            .replay(None)
            .await
            .unwrap();
        let error_at = events.iter().position(|event| {
            event.kind == wick_core::events::EventKind::Error
                && event.data["message"] == "driver failed"
        });
        let idle_at = events.iter().rposition(|event| {
            event.kind == wick_core::events::EventKind::Status && event.data["state"] == "idle"
        });
        if matches!((error_at, idle_at), (Some(error), Some(idle)) if error < idle) {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "missing async failure events: {events:?}"
        );
        tick.tick().await;
    }
    let events = state
        .get_event_log("s1")
        .await
        .unwrap()
        .replay(None)
        .await
        .unwrap();
    let error = events
        .iter()
        .find(|event| {
            event.kind == wick_core::events::EventKind::Error
                && event.data["message"] == "driver failed"
        })
        .expect("driver failure error event");
    assert_eq!(error.data["terminal"], true);
    assert_eq!(error.data["source"], "api");
}

#[tokio::test]
async fn explicit_sync_prompt_waits_for_the_driver_and_returns_200() {
    let dir = tempfile::tempdir().unwrap();
    let driver = Arc::new(BlockingDriver {
        started: tokio::sync::Notify::new(),
        release: tokio::sync::Notify::new(),
        finished: tokio::sync::Notify::new(),
        fail: false,
    });
    let state = state_with_driver(dir.path(), driver.clone()).await;
    let app = build_router(state.clone());
    let mut task = tokio::spawn(app.oneshot(req(
        "POST",
        "/api/sessions/s1/prompt?async=false",
        serde_json::json!({"text": "sync"}),
    )));
    tokio::time::timeout(std::time::Duration::from_secs(2), driver.started.notified())
        .await
        .unwrap();
    assert!(
        tokio::time::timeout(std::time::Duration::from_millis(50), &mut task)
            .await
            .is_err(),
        "sync prompt returned before the driver finished"
    );
    driver.release.notify_one();
    let response = task.await.unwrap().unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let events = state
        .get_event_log("s1")
        .await
        .unwrap()
        .replay(None)
        .await
        .unwrap();
    assert!(events.iter().any(|event| {
        event.kind == wick_core::events::EventKind::Prompt && event.data["text"] == "sync"
    }));
}

#[tokio::test]
async fn async_prompt_rejects_an_unknown_session_before_accepting() {
    let dir = tempfile::tempdir().unwrap();
    let driver = Arc::new(Driver::default());
    let state = state(dir.path(), driver).await;
    let app = build_router(state);
    let response = app
        .oneshot(req(
            "POST",
            "/api/sessions/missing/prompt?async=true",
            serde_json::json!({"text": "hello"}),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_voice_prompt_logs_clean_text_and_notes_the_driver_after_attachments() {
    let dir = tempfile::tempdir().unwrap();
    let driver = Arc::new(Driver::default());
    let (state, _) = project_state(dir.path(), driver.clone()).await;
    let app = build_router(state.clone());
    let response = app
        .oneshot(req(
            "POST",
            "/api/sessions/s1/prompt",
            serde_json::json!({
                "text": "dictated",
                "voice": true,
                "files": [{"name":"notes.pdf","dataBase64":encoded(b"notes")}]
            }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let clean = "dictated\nAttached file saved at .wick/files/s1/notes.pdf";
    let model = format!(
        "{clean}\n\n[Note: part of this message is voice-transcribed and may contain recognition errors.]"
    );
    assert_eq!(driver.texts.lock().unwrap().as_slice(), [model]);
    assert_eq!(last_prompt_text(&state).await, clean);
    let log = state.get_event_log("s1").await.unwrap();
    let events = log.replay(None).await.unwrap();
    let prompt = events
        .iter()
        .find(|event| event.kind == wick_core::events::EventKind::Prompt)
        .unwrap();
    assert_eq!(prompt.data["voice"], true);
    assert_eq!(prompt.data["text"], clean);
}

#[tokio::test]
async fn a_bridge_prompt_keeps_its_origin_in_every_event() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _) = project_state(dir.path(), Arc::new(Driver::default())).await;
    let mut published = state.event_bus.subscribe();
    let app = build_router(state.clone());
    for (path, body, status) in [
        (
            "prompt",
            serde_json::json!({"text": "a", "origin": "hermes"}),
            StatusCode::OK,
        ),
        (
            "steer",
            serde_json::json!({"text": "b", "origin": "hermes"}),
            StatusCode::OK,
        ),
        (
            "prompt",
            serde_json::json!({"text": "c", "origin": "someone"}),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ] {
        let request = req("POST", &format!("/api/sessions/s1/{path}"), body);
        assert_eq!(app.clone().oneshot(request).await.unwrap().status(), status);
    }
    let mut origins = Vec::new();
    while let Ok(event) = published.try_recv() {
        if event.data.get("text").is_some() {
            origins.push((event.kind, event.data["origin"].clone()));
        }
    }
    let hermes = serde_json::json!("hermes");
    assert_eq!(
        origins,
        [
            (wick_core::events::EventKind::Prompt, hermes.clone()),
            (wick_core::events::EventKind::SteerQueued, hermes.clone()),
            (wick_core::events::EventKind::SteerDelivered, hermes),
        ]
    );
}

#[tokio::test]
async fn a_voice_steer_keeps_clean_events_and_notes_the_model_after_attachments() {
    let dir = tempfile::tempdir().unwrap();
    let driver = Arc::new(Driver::default());
    let (state, _) = project_state(dir.path(), driver.clone()).await;
    let mut published = state.event_bus.subscribe();
    let app = build_router(state.clone());
    let response = app
        .oneshot(req(
            "POST",
            "/api/sessions/s1/steer",
            serde_json::json!({
                "text": "voice steer",
                "voice": true,
                "files": [{"name":"log.txt","dataBase64":encoded(b"line")}]
            }),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let clean = "voice steer\nAttached file saved at .wick/files/s1/log.txt";
    let model = format!(
        "{clean}\n\n[Note: part of this message is voice-transcribed and may contain recognition errors.]"
    );
    assert_eq!(driver.wakes.lock().unwrap().as_slice(), [model]);
    let log = state.get_event_log("s1").await.unwrap();
    let events = log.replay(None).await.unwrap();
    let queued = events
        .iter()
        .find(|event| event.kind == wick_core::events::EventKind::SteerQueued)
        .unwrap();
    assert_eq!(queued.data["text"], clean);
    assert_eq!(queued.data["voice"], true);
    let mut delivered = None;
    while let Ok(event) = published.try_recv() {
        if event.kind == wick_core::events::EventKind::SteerDelivered {
            delivered = Some(event);
        }
    }
    let delivered = delivered.expect("steer_delivered event published");
    assert_eq!(delivered.data["text"], clean);
    assert_eq!(delivered.data["voice"], true);
}
