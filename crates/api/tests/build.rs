#![allow(clippy::unwrap_used, clippy::expect_used)]
use api::{build_router, AppState};
use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};
use store::sessions::ReviewerAssignment;
use store::{DataRoot, Project, ProjectsStore, SessionMeta, SessionState, SessionsStore};
use tower::ServiceExt;
use wick_core::events::{EventBus, EventKind, SessionEvent};

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/build");
async fn setup_at(data_path: &Path, project_root: &Path) -> AppState {
    let root = DataRoot::new(data_path.join("data"));
    let projects = ProjectsStore::load(root.projects_file()).await.unwrap();
    projects
        .insert(Project {
            id: "p".into(),
            name: "Project".into(),
            root: project_root.into(),
            tools: Vec::new(),
            env: Default::default(),
            default_model: None,
            default_reasoning_effort: None,
            ..Default::default()
        })
        .await
        .unwrap();
    let sessions = SessionsStore::load(root.clone()).await.unwrap();
    for id in ["parent", "other"] {
        sessions
            .insert(SessionMeta {
                id: id.into(),
                project_id: "p".into(),
                ..SessionMeta::default()
            })
            .await
            .unwrap();
    }
    AppState::new(root, projects, sessions, Arc::new(EventBus::default()))
}

async fn setup(path: &Path) -> AppState {
    setup_at(path, path).await
}

async fn call(state: &AppState, id: &str, body: Value) -> (StatusCode, String) {
    let response = build_router(state.clone())
        .oneshot(
            Request::builder()
                .method("POST")
                .uri(format!("/api/sessions/{id}/build"))
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8(bytes.to_vec()).unwrap())
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn copy_fixture(root: &Path, spec: &str) {
    let from = Path::new(FIXTURE).join(".wick/docs/specs/demo");
    let target = root.join(".wick/docs/specs").join(spec);
    copy_tree(&from, &target);
}

fn write(root: &Path, spec: &str, folder: &str, text: &str) {
    let dir = root
        .join(".wick/docs/specs")
        .join(spec)
        .join("issues")
        .join(folder);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("issue.md"), text).unwrap();
}

fn saved(state: &AppState, id: &str) -> Value {
    serde_json::from_slice(
        &std::fs::read(state.data_root.session_dir(id).join("build.json")).unwrap(),
    )
    .unwrap()
}

#[tokio::test]
async fn a_link_answers_the_ticket_table_and_saves_the_spec() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    copy_fixture(dir.path(), "demo");

    let (status, body) = call(&state, "parent", json!({"spec": "demo"})).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let issues = std::fs::canonicalize(dir.path().join(".wick/docs/specs/demo/issues")).unwrap();
    let table = format!("{}\n", issues.display())
        + "01 in-progress -        First ticket\n\
           02 open        01       Second ticket\n\
           03 blocked     -        Third ticket\n\
           04 done        -        Fourth ticket\n\
           4 tickets: 1 open, 1 in-progress, 1 blocked, 1 done\n";
    assert_eq!(body, table);
    let link = saved(&state, "parent");
    assert_eq!(link["spec"], "demo");
    assert!(link["startedAtMs"].as_u64().unwrap() > 0);
    assert!(link.get("endedAtMs").is_none(), "{link}");
}

#[tokio::test]
async fn end_ends_the_link_for_that_spec_only() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    copy_fixture(dir.path(), "demo");
    assert_eq!(
        call(&state, "parent", json!({"spec": "demo"})).await.0,
        StatusCode::OK
    );

    let (status, body) = call(&state, "parent", json!({"spec": "demo", "end": true})).await;

    assert_eq!((status, body.as_str()), (StatusCode::OK, "ended demo"));
    assert!(saved(&state, "parent")["endedAtMs"].as_u64().unwrap() > 0);
    let (status, _) = call(&state, "other", json!({"spec": "demo", "end": true})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = call(&state, "other", json!({"spec": "else", "end": true})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn two_sessions_keep_their_own_link_and_start_times_do_not_decrease() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    copy_fixture(dir.path(), "demo");
    assert_eq!(
        call(&state, "parent", json!({"spec": "demo"})).await.0,
        StatusCode::OK
    );
    assert_eq!(
        call(&state, "other", json!({"spec": "demo"})).await.0,
        StatusCode::OK
    );

    let first = saved(&state, "parent")["startedAtMs"].as_u64().unwrap();
    let second = saved(&state, "other")["startedAtMs"].as_u64().unwrap();
    assert!(second >= first, "{second} < {first}");
}

#[tokio::test]
async fn a_typo_names_the_missing_issues_path() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;

    let (status, body) = call(&state, "parent", json!({"spec": "my-spce"})).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        body,
        format!(
            "no ticket with frontmatter in {}",
            dir.path().join(".wick/docs/specs/my-spce/issues").display()
        )
    );
    assert!(!state
        .data_root
        .session_dir("parent")
        .join("build.json")
        .exists());
}

#[tokio::test]
async fn a_ticket_without_frontmatter_is_rejected_with_its_file() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    write(dir.path(), "legacy", "01-old", "# 01: Old style\n");

    let (status, body) = call(&state, "parent", json!({"spec": "legacy"})).await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.contains("01-old/issue.md"), "{body}");
    assert!(body.ends_with(": no frontmatter"), "{body}");
}

#[tokio::test]
async fn a_subagent_caller_is_forbidden() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    copy_fixture(dir.path(), "demo");
    state
        .sessions
        .insert(SessionMeta {
            id: "worker".into(),
            project_id: "p".into(),
            reviewer: Some(ReviewerAssignment {
                parent_id: "parent".into(),
                role: "worker".into(),
                ticket_path: String::new(),
                starting_point: String::new(),
                tier: None,
                persona: None,
            }),
            ..SessionMeta::default()
        })
        .await
        .unwrap();

    let (status, body) = call(&state, "worker", json!({"spec": "demo"})).await;

    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(body.contains("Subagent"), "{body}");
    assert!(!state
        .data_root
        .session_dir("worker")
        .join("build.json")
        .exists());
}

#[tokio::test]
async fn a_symlinked_spec_cannot_leave_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(outside.path().join("issues/01-a")).unwrap();
    std::fs::write(
        outside.path().join("issues/01-a/issue.md"),
        "---\nstatus: todo\nblocked_by: []\n---\n# 01: A\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join(".wick/docs/specs")).unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join(".wick/docs/specs/escape")).unwrap();

    let (status, body) = call(&state, "parent", json!({"spec": "escape"})).await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.contains("escape"), "{body}");
    assert!(
        body.contains(&outside.path().display().to_string()),
        "{body}"
    );
}

#[tokio::test]
async fn a_symlinked_ticket_folder_cannot_leave_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    copy_fixture(dir.path(), "demo");
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(
        outside.path().join("issue.md"),
        "---\nstatus: open\nblocked_by: []\n---\n# 05: Outside\n",
    )
    .unwrap();
    let folder = dir.path().join(".wick/docs/specs/demo/issues/05-outside");
    std::os::unix::fs::symlink(outside.path(), &folder).unwrap();
    let real = std::fs::canonicalize(outside.path().join("issue.md")).unwrap();

    let (status, body) = call(&state, "parent", json!({"spec": "demo"})).await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.contains("05-outside/issue.md"), "{body}");
    assert!(body.contains(&real.display().to_string()), "{body}");
}

#[tokio::test]
async fn an_invalid_spec_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    for spec in ["Demo", "demo-", "-demo", "../demo", &"a".repeat(65)] {
        let (status, body) = call(&state, "parent", json!({ "spec": spec })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{spec}: {body}");
        assert!(body.contains("spec"), "{spec}: {body}");
        let (status, _) = call(&state, "nobody", json!({ "spec": spec })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{spec} on unknown Session");
        let (status, _) = call(&state, "parent", json!({ "spec": spec, "end": true })).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{spec} with end");
    }
}

#[tokio::test]
async fn an_unknown_field_or_session_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    copy_fixture(dir.path(), "demo");

    let (status, body) = call(&state, "parent", json!({"spec": "demo", "ticket": 1})).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body, "build takes spec and end, not ticket");
    let (status, _) = call(&state, "nobody", json!({"spec": "demo"})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn the_link_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    copy_fixture(dir.path(), "demo");
    assert_eq!(
        call(&state, "parent", json!({"spec": "demo"})).await.0,
        StatusCode::OK
    );
    let root = state.data_root.clone();

    let restored = AppState::new(
        root.clone(),
        ProjectsStore::load(root.projects_file()).await.unwrap(),
        SessionsStore::load(root).await.unwrap(),
        Arc::new(EventBus::default()),
    );
    let (status, body) = call(&restored, "parent", json!({"spec": "demo", "end": true})).await;

    assert_eq!((status, body.as_str()), (StatusCode::OK, "ended demo"));
}

async fn get(state: &AppState, uri: &str) -> (StatusCode, String) {
    let response = build_router(state.clone())
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8(bytes.to_vec()).unwrap())
}

async fn builds(state: &AppState) -> Vec<Value> {
    let (status, body) = get(state, "/api/builds").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    serde_json::from_str(&body).unwrap()
}

async fn status_event(state: &AppState, id: &str, word: &str) {
    state
        .get_event_log(id)
        .await
        .unwrap()
        .append(SessionEvent::new(
            id,
            0,
            EventKind::Status,
            json!({ "state": word }),
        ))
        .await
        .unwrap();
}

/// Pushes the ticket files and the link back by `minutes`, which is what `ageMs` reads.
fn backdate(state: &AppState, id: &str, root: &Path, spec: &str, minutes: u64) {
    fn touch_tree(path: &Path, back: SystemTime) {
        for entry in std::fs::read_dir(path).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                touch_tree(&entry.path(), back);
            } else {
                let handle = std::fs::File::options()
                    .write(true)
                    .open(entry.path())
                    .unwrap();
                handle.set_modified(back).unwrap();
            }
        }
    }
    let back = SystemTime::now() - Duration::from_secs(minutes * 60);
    let base = root.join(".wick/docs/specs").join(spec);
    touch_tree(&base, back);
    let file = state.data_root.session_dir(id).join("build.json");
    let handle = std::fs::File::options().write(true).open(file).unwrap();
    handle.set_modified(back).unwrap();
}

async fn working_child(state: &AppState, parent: &str) {
    state
        .sessions
        .insert(SessionMeta {
            id: "child".into(),
            project_id: "p".into(),
            reviewer: Some(ReviewerAssignment {
                parent_id: parent.into(),
                role: "worker".into(),
                ticket_path: String::new(),
                starting_point: String::new(),
                tier: None,
                persona: None,
            }),
            ..SessionMeta::default()
        })
        .await
        .unwrap();
    status_event(state, "child", "working").await;
}

#[tokio::test]
async fn a_working_build_stays_quiet_for_forty_minutes() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    copy_fixture(dir.path(), "demo");
    call(&state, "parent", json!({"spec": "demo"})).await;
    status_event(&state, "parent", "working").await;
    backdate(&state, "parent", dir.path(), "demo", 40);

    let listed = builds(&state).await;
    assert_eq!(listed.len(), 1, "{listed:?}");
    let build = &listed[0];
    assert_eq!(build["sessionId"], "parent");
    assert_eq!(build["projectId"], "p");
    assert_eq!(build["spec"], "demo");
    assert_eq!(build["total"], 4);
    assert_eq!(build["done"], 1);
    assert_eq!(build["parked"], 1);
    assert_eq!(build["building"], true);
    assert!(build["ageMs"].as_u64().unwrap() >= 2_300_000, "{build}");
}

#[tokio::test]
async fn a_working_build_is_dropped_after_six_quiet_hours() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    copy_fixture(dir.path(), "demo");
    call(&state, "parent", json!({"spec": "demo"})).await;
    status_event(&state, "parent", "working").await;
    backdate(&state, "parent", dir.path(), "demo", 400);

    assert_eq!(builds(&state).await, Vec::<Value>::new());
}

#[tokio::test]
async fn an_idle_build_is_dropped_after_thirty_quiet_minutes() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    copy_fixture(dir.path(), "demo");
    call(&state, "parent", json!({"spec": "demo"})).await;
    status_event(&state, "parent", "idle").await;
    backdate(&state, "parent", dir.path(), "demo", 40);

    assert_eq!(builds(&state).await, Vec::<Value>::new());
}

#[tokio::test]
async fn an_idle_build_session_with_a_working_child_stays() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    copy_fixture(dir.path(), "demo");
    call(&state, "parent", json!({"spec": "demo"})).await;
    status_event(&state, "parent", "idle").await;
    working_child(&state, "parent").await;
    backdate(&state, "parent", dir.path(), "demo", 40);

    let builds = builds(&state).await;
    assert_eq!(builds.len(), 1, "{builds:?}");
    assert_eq!(builds[0]["sessionId"], "parent");
}

#[tokio::test]
async fn a_complete_build_is_dropped_while_the_session_works() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    write(
        dir.path(),
        "done",
        "01-a",
        "---\nstatus: done\n---\n# 01: A\n",
    );
    write(
        dir.path(),
        "done",
        "02-b",
        "---\nstatus: blocked\nresolution: parked\n---\n# 02: B\n",
    );
    call(&state, "parent", json!({"spec": "done"})).await;
    status_event(&state, "parent", "working").await;

    assert_eq!(builds(&state).await, Vec::<Value>::new());
}

#[tokio::test]
async fn an_ended_build_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    copy_fixture(dir.path(), "demo");
    call(&state, "parent", json!({"spec": "demo"})).await;
    call(&state, "parent", json!({"spec": "demo", "end": true})).await;
    status_event(&state, "parent", "working").await;

    assert_eq!(builds(&state).await, Vec::<Value>::new());
}

#[tokio::test]
async fn a_newer_link_on_the_same_spec_supersedes_the_older_one() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    copy_fixture(dir.path(), "demo");
    call(&state, "parent", json!({"spec": "demo"})).await;
    call(&state, "other", json!({"spec": "demo"})).await;

    let builds = builds(&state).await;
    assert_eq!(builds.len(), 1, "{builds:?}");
    assert_eq!(builds[0]["sessionId"], "other");
}

#[tokio::test]
async fn a_single_broken_ticket_is_skipped_and_a_broken_spec_is_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    copy_fixture(dir.path(), "demo");
    call(&state, "parent", json!({"spec": "demo"})).await;
    write(dir.path(), "demo", "01-one", "# 01: no frontmatter\n");

    let listed = builds(&state).await;
    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0]["total"], 3);
    for (name, body) in [
        ("02-two", "# 02: legacy\n"),
        ("03-three", "# 03: legacy\n"),
        ("04-four", "# 04: legacy\n"),
    ] {
        write(dir.path(), "demo", name, body);
    }
    assert_eq!(builds(&state).await, Vec::<Value>::new());
}

#[tokio::test]
async fn an_archived_build_session_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    copy_fixture(dir.path(), "demo");
    call(&state, "parent", json!({"spec": "demo"})).await;
    status_event(&state, "parent", "working").await;
    let mut meta = state.sessions.get("parent").await.unwrap();
    meta.state = SessionState::Archived;
    state.sessions.save(&meta).await.unwrap();

    assert_eq!(builds(&state).await, Vec::<Value>::new());
}

async fn detail_of(state: &AppState, id: &str) -> (StatusCode, String) {
    get(state, &format!("/api/sessions/{id}/build")).await
}

fn log_lines(root: &Path, spec: &str, count: u64) {
    let dir = root.join(".wick/docs/specs").join(spec);
    std::fs::create_dir_all(&dir).unwrap();
    let mut text = String::from("---\ntype: note\n---\n");
    text.extend((1..=count).map(|n| format!("line {n}\n")));
    std::fs::write(dir.join("build-log.md"), text).unwrap();
}

#[tokio::test]
async fn detail_after_end_reports_ended_with_tickets_and_log_tail() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    copy_fixture(dir.path(), "demo");
    log_lines(dir.path(), "demo", 25);
    call(&state, "parent", json!({"spec": "demo"})).await;
    call(&state, "parent", json!({"spec": "demo", "end": true})).await;

    let (status, body) = detail_of(&state, "parent").await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let detail: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(detail["sessionId"], "parent");
    assert_eq!(detail["projectId"], "p");
    assert_eq!(detail["spec"], "demo");
    assert_eq!(detail["total"], 4);
    assert_eq!(detail["done"], 1);
    assert_eq!(detail["parked"], 1);
    assert_eq!(detail["building"], true);
    assert_eq!(detail["state"], "ended");
    assert!(detail.get("supersededBy").is_none(), "{detail}");
    let tickets = detail["tickets"].as_array().unwrap();
    assert_eq!(tickets.len(), 4);
    assert_eq!(tickets[0]["number"], "01");
    assert_eq!(tickets[0]["status"], "in-progress");
    assert_eq!(tickets[0]["blockedBy"], json!([]));
    assert_eq!(tickets[0]["title"], "First ticket");
    assert_eq!(tickets[0]["parked"], "");
    assert_eq!(tickets[1]["status"], "open");
    assert_eq!(tickets[1]["blockedBy"], json!(["01"]));
    assert_eq!(tickets[1]["title"], "Second ticket");
    assert!(tickets[1].get("resolution").is_none(), "{detail}");
    assert_eq!(tickets[2]["status"], "blocked");
    assert_eq!(tickets[2]["resolution"], "parked");
    assert_eq!(
        tickets[2]["parked"],
        "Which name does the third option take?"
    );
    let tail: String = (6..=25).map(|n| format!("line {n}\n")).collect();
    assert_eq!(detail["logTail"], tail.trim_end_matches('\n'));
}

#[tokio::test]
async fn detail_normalizes_aliases_and_ignores_docs_and_log_note_frontmatter() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    let base = dir.path().join(".wick/docs/specs/aliases");
    write(
        dir.path(),
        "aliases",
        "01-a",
        "---\nstatus: waiting-approval\nblocked_by: []\n---\n# 01: A\n",
    );
    write(
        dir.path(),
        "aliases",
        "02-b",
        "---\nstatus: fixed\nblocked_by: [01]\n---\n# 02: B\n",
    );
    write(
        dir.path(),
        "aliases",
        "03-c",
        "---\nstatus: blocked\nresolution: parked\nblocked_by: []\n---\n# 03: C\n",
    );
    write(
        dir.path(),
        "aliases",
        "04-d",
        "---\nstatus: done\nresolution: accepted\nblocked_by: []\n---\n# 04: D\n",
    );
    write(
        dir.path(),
        "aliases",
        "05-e",
        "---\nblocked_by: []\n---\n# 05: E\n",
    );
    std::fs::write(base.join("decisions.md"), "# Decisions\n").unwrap();
    std::fs::write(
        base.join("build-log.md"),
        "---\ntype: note\n---\nline one\nline two\n",
    )
    .unwrap();
    std::fs::create_dir_all(base.join("issues/not-a-ticket")).unwrap();
    std::fs::write(base.join("issues/not-a-ticket/notes.md"), "not a ticket\n").unwrap();

    let (status, body) = call(&state, "parent", json!({"spec": "aliases"})).await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let issues = std::fs::canonicalize(base.join("issues")).unwrap();
    let table = format!("{}\n", issues.display())
        + "01 in-progress -        A\n\
           02 done        01       B\n\
           03 blocked     -        C\n\
           04 done        -        D\n\
           05 open        -        E\n\
           5 tickets: 1 open, 1 in-progress, 1 blocked, 2 done\n";
    assert_eq!(body, table);

    let (status, body) = detail_of(&state, "parent").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let detail: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(detail["done"], 2);
    assert_eq!(detail["parked"], 1);
    assert_eq!(detail["building"], true);
    assert_eq!(detail["logTail"], "line one\nline two");
    let tickets = detail["tickets"].as_array().unwrap();
    assert_eq!(tickets.len(), 5);
    assert_eq!(tickets[0]["status"], "in-progress");
    assert!(tickets[0].get("resolution").is_none(), "{detail}");
    assert_eq!(tickets[1]["status"], "done");
    assert_eq!(tickets[1]["resolution"], "fixed");
    assert_eq!(tickets[2]["status"], "blocked");
    assert_eq!(tickets[2]["resolution"], "parked");
    assert_eq!(tickets[3]["status"], "done");
    assert_eq!(tickets[3]["resolution"], "accepted");
    assert_eq!(tickets[4]["status"], "open");
    assert!(tickets[4].get("resolution").is_none(), "{detail}");
}

#[tokio::test]
async fn detail_without_a_link_is_404_and_an_unknown_session_too() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;

    assert_eq!(detail_of(&state, "parent").await.0, StatusCode::NOT_FOUND);
    assert_eq!(detail_of(&state, "nobody").await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_archived_session_answers_without_restoring_its_archive() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    copy_fixture(dir.path(), "demo");
    call(&state, "parent", json!({"spec": "demo"})).await;
    let mut meta = state.sessions.get("parent").await.unwrap();
    meta.state = SessionState::Archived;
    state.sessions.save(&meta).await.unwrap();

    let (status, body) = detail_of(&state, "parent").await;

    assert_eq!(status, StatusCode::OK, "{body}");
    let reloaded = SessionsStore::load(state.data_root.clone()).await.unwrap();
    assert_eq!(
        reloaded.get("parent").await.unwrap().state,
        SessionState::Archived
    );
}

#[tokio::test]
async fn detail_reports_live_complete_unreadable_quiet_and_superseded() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    copy_fixture(dir.path(), "demo");
    call(&state, "parent", json!({"spec": "demo"})).await;
    status_event(&state, "parent", "working").await;
    let (_, body) = detail_of(&state, "parent").await;
    let detail: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(detail["state"], "live");

    let live_age = detail["ageMs"].as_u64().unwrap();
    status_event(&state, "parent", "idle").await;
    backdate(&state, "parent", dir.path(), "demo", 40);
    let (_, body) = detail_of(&state, "parent").await;
    let detail: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(detail["state"], "quiet");
    assert!(detail["ageMs"].as_u64().unwrap() > live_age);

    call(&state, "other", json!({"spec": "demo"})).await;
    let (_, body) = detail_of(&state, "parent").await;
    let detail: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(detail["state"], "superseded");
    assert_eq!(detail["supersededBy"], "other");
    let (_, body) = detail_of(&state, "other").await;
    let detail: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(detail["state"], "live");

    for name in ["01-one", "02-two", "03-three", "04-four"] {
        write(dir.path(), "demo", name, "# no frontmatter\n");
    }
    let (_, body) = detail_of(&state, "other").await;
    let detail: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(detail["state"], "unreadable");
    assert_eq!(detail["tickets"], json!([]));

    write(
        dir.path(),
        "done",
        "01-a",
        "---\nstatus: done\n---\n# 01: A\n",
    );
    write(
        dir.path(),
        "done",
        "02-b",
        "---\nstatus: blocked\nresolution: parked\n---\n# 02: B\n",
    );
    call(&state, "other", json!({"spec": "done"})).await;
    let (_, body) = detail_of(&state, "other").await;
    let detail: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(detail["state"], "complete");
}

#[tokio::test]
async fn mismatched_or_unknown_resolution_is_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    for (body, reason) in [
        (
            "---\nstatus: open\nresolution: parked\n---\n# 01: A\n",
            "resolution Some(\"parked\") does not fit status \"open\"",
        ),
        (
            "---\nstatus: blocked\nresolution: fixed\n---\n# 01: A\n",
            "resolution Some(\"fixed\") does not fit status \"blocked\"",
        ),
        (
            "---\nstatus: done\nresolution: parked\n---\n# 01: A\n",
            "resolution Some(\"parked\") does not fit status \"done\"",
        ),
        (
            "---\nstatus: done\nresolution: bogus\n---\n# 01: A\n",
            "unknown resolution \"bogus\"",
        ),
    ] {
        write(dir.path(), "bad", "01-a", body);
        let (status, body) = call(&state, "parent", json!({"spec": "bad"})).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert!(body.contains(reason), "{body}");
    }
}

#[tokio::test]
async fn a_symlinked_build_log_cannot_leave_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let state = setup(dir.path()).await;
    write(
        dir.path(),
        "demo",
        "01-a",
        "---\nstatus: open\n---\n# 01: A\n",
    );
    call(&state, "parent", json!({"spec": "demo"})).await;
    let secret = outside.path().join("secret.md");
    std::fs::write(&secret, "secret\n").unwrap();
    std::os::unix::fs::symlink(
        &secret,
        dir.path().join(".wick/docs/specs/demo/build-log.md"),
    )
    .unwrap();

    let (status, body) = detail_of(&state, "parent").await;

    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert!(body.contains("leaves the Project root"), "{body}");
}

#[tokio::test]
async fn every_repository_spec_builds() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let mut specs: Vec<String> = std::fs::read_dir(repo_root.join(".wick/docs/specs"))
        .unwrap()
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    specs.sort();
    assert!(!specs.is_empty(), "expected specs under .wick/docs/specs");

    let dir = tempfile::tempdir().unwrap();
    let state = setup_at(dir.path(), repo_root).await;
    for spec in specs {
        let (status, body) = call(&state, "parent", json!({ "spec": spec })).await;
        assert_eq!(status, StatusCode::OK, "{spec}: {body}");
        assert!(body.contains("tickets:"), "{spec}: {body}");
    }
}
