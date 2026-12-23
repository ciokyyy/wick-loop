#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use api::{build_router, AppState};
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use axum::response::Response;
use serde_json::json;
use tempfile::tempdir;
use tower::ServiceExt;
use wick_core::events::EventBus;

async fn state(root: &Path) -> AppState {
    let data = store::DataRoot::new(root.to_path_buf());
    data.ensure_layout().await.unwrap();
    let projects = store::ProjectsStore::load(data.projects_file())
        .await
        .unwrap();
    let sessions = store::SessionsStore::load(data.clone()).await.unwrap();
    AppState::new(data, projects, sessions, Arc::new(EventBus::default()))
}

async fn create_project(router: &axum::Router, root: &Path) -> String {
    let response = post(
        router,
        "/api/projects",
        json!({"name": "Docs", "root": root.display().to_string()}),
    )
    .await;
    assert_eq!(response.status(), StatusCode::CREATED);
    json(response).await["id"].as_str().unwrap().to_string()
}

async fn request(
    router: &axum::Router,
    method: Method,
    uri: &str,
    payload: Option<serde_json::Value>,
) -> Response {
    let mut builder = Request::builder().method(method).uri(uri);
    let body = match payload {
        Some(value) => {
            builder = builder.header("content-type", "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    router
        .clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap()
}

async fn get(router: &axum::Router, uri: &str) -> Response {
    request(router, Method::GET, uri, None).await
}

async fn post(router: &axum::Router, uri: &str, payload: serde_json::Value) -> Response {
    request(router, Method::POST, uri, Some(payload)).await
}

async fn put(router: &axum::Router, uri: &str, payload: serde_json::Value) -> Response {
    request(router, Method::PUT, uri, Some(payload)).await
}

async fn json(response: Response) -> serde_json::Value {
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn encoded(bytes: &[u8]) -> String {
    use ct_codecs::{Base64, Encoder};
    Base64::encode_to_string(bytes).unwrap()
}

fn git(cwd: &Path, args: &[&str]) -> std::process::Output {
    Command::new("git")
        .arg("-C")
        .arg(cwd)
        .args(args)
        .output()
        .expect("git command should execute")
}

fn init_git(root: &Path) {
    assert!(git(root, &["init"]).status.success());
    assert!(git(root, &["config", "user.name", "Test"]).status.success());
    assert!(git(root, &["config", "user.email", "test@example.com"])
        .status
        .success());
    std::fs::write(root.join("README.md"), "# Repo\n").unwrap();
    assert!(git(root, &["add", "README.md"]).status.success());
    assert!(git(root, &["commit", "-m", "init"]).status.success());
}

fn q(path: &str) -> String {
    let mut out = String::new();
    for b in path.as_bytes() {
        match b {
            b'/' => out.push_str("%2F"),
            b' ' => out.push_str("%20"),
            _ => out.push(*b as char),
        }
    }
    out
}

async fn setup(with_git: bool) -> (tempfile::TempDir, tempfile::TempDir, axum::Router, String) {
    let data = tempdir().unwrap();
    let root = tempdir().unwrap();
    if with_git {
        init_git(root.path());
    }
    let router = build_router(state(data.path()).await);
    let project_id = create_project(&router, root.path()).await;
    (data, root, router, project_id)
}

#[tokio::test]
async fn create_templates_allocate_paths_and_never_write_issues_gitignore() {
    let (_data, root, router, pid) = setup(false).await;
    let uri = format!("/api/projects/{pid}/docs");

    let loose = post(
        &router,
        &uri,
        json!({"template": "issue", "title": "First bug", "body": "body one"}),
    )
    .await;
    assert_eq!(loose.status(), StatusCode::CREATED);
    let loose = json(loose).await;
    assert_eq!(loose["path"], ".wick/docs/issues/001-first-bug/issue.md");
    assert_eq!(loose["kind"], "issue");
    assert_eq!(loose["status"], "open");
    assert_eq!(loose["trackingManaged"], true);
    assert_eq!(loose["local"], false);
    assert!(!root.path().join(".wick/.gitignore").exists());

    let dec = post(
        &router,
        &uri,
        json!({"template": "decisions", "title": "Auth decisions", "spec": "auth-flow"}),
    )
    .await;
    assert_eq!(dec.status(), StatusCode::CREATED);
    assert_eq!(
        json(dec).await["path"],
        ".wick/docs/specs/auth-flow/decisions.md"
    );

    let dup_dec = post(
        &router,
        &uri,
        json!({"template": "decisions", "title": "Auth decisions", "spec": "auth-flow"}),
    )
    .await;
    assert_eq!(dup_dec.status(), StatusCode::CONFLICT);

    let des = post(
        &router,
        &uri,
        json!({"template": "design", "title": "Auth design", "spec": "auth-flow"}),
    )
    .await;
    assert_eq!(des.status(), StatusCode::CREATED);
    assert_eq!(
        json(des).await["path"],
        ".wick/docs/specs/auth-flow/design.md"
    );

    let spec_issue = post(
        &router,
        &uri,
        json!({"template": "issue", "title": "Add token check", "spec": "auth-flow"}),
    )
    .await;
    assert_eq!(spec_issue.status(), StatusCode::CREATED);
    assert_eq!(
        json(spec_issue).await["path"],
        ".wick/docs/specs/auth-flow/issues/01-add-token-check/issue.md"
    );

    let adr = post(
        &router,
        &uri,
        json!({"template": "adr", "title": "Use JWT tokens"}),
    )
    .await;
    assert_eq!(adr.status(), StatusCode::CREATED);
    assert_eq!(
        json(adr).await["path"],
        ".wick/docs/adr/0001-use-jwt-tokens.md"
    );

    let guide = post(
        &router,
        &uri,
        json!({"template": "guide", "title": "Auth Guide", "slug": "auth-guide"}),
    )
    .await;
    assert_eq!(guide.status(), StatusCode::CREATED);
    assert_eq!(json(guide).await["path"], ".wick/docs/guides/auth-guide.md");

    let listed = json(get(&router, &uri).await).await;
    let items = listed.as_array().unwrap();
    assert_eq!(items.len(), 6);
    assert!(!root.path().join(".wick/.gitignore").exists());
}

#[tokio::test]
async fn list_normalizes_status_aliases_and_put_preserves_unknown_frontmatter() {
    let (_data, root, router, pid) = setup(false).await;
    let spec_dir = root.path().join(".wick/docs/specs/demo/issues/01-legacy");
    std::fs::create_dir_all(&spec_dir).unwrap();
    std::fs::write(
        spec_dir.join("issue.md"),
        "---\ntitle: Legacy\nstatus: waiting-approval\ncustom_key: keep-me\n---\n\nbody",
    )
    .unwrap();
    std::fs::write(
        root.path().join(".wick/docs/specs/demo/build-log.md"),
        "---\ntype: note\ntitle: Build log\n---\n\nlog",
    )
    .unwrap();
    let loose = root.path().join(".wick/docs/issues/001-parked");
    std::fs::create_dir_all(&loose).unwrap();
    std::fs::write(
        loose.join("issue.md"),
        "---\ntitle: Parked\nstatus: parked\n---\n\nwait",
    )
    .unwrap();

    let listed = json(get(&router, &format!("/api/projects/{pid}/docs")).await).await;
    let arr = listed.as_array().unwrap();
    let legacy = arr
        .iter()
        .find(|d| d["path"] == ".wick/docs/specs/demo/issues/01-legacy/issue.md")
        .unwrap();
    assert_eq!(legacy["status"], "in-progress");
    assert_eq!(legacy["spec"], "demo");

    let note = arr
        .iter()
        .find(|d| d["path"] == ".wick/docs/specs/demo/build-log.md")
        .unwrap();
    assert_eq!(note["kind"], "note");

    let parked = arr
        .iter()
        .find(|d| d["path"] == ".wick/docs/issues/001-parked/issue.md")
        .unwrap();
    assert_eq!(parked["status"], "blocked");
    assert_eq!(parked["resolution"], "parked");

    let item_uri = format!(
        "/api/projects/{pid}/docs/item?path={}",
        q(".wick/docs/specs/demo/issues/01-legacy/issue.md")
    );
    let detail = json(get(&router, &item_uri).await).await;
    let ver = detail["version"].as_str().unwrap().to_string();

    let updated_text =
        "---\ntitle: Legacy\nstatus: done\nresolution: fixed\ncustom_key: keep-me\n---\n\nupdated";
    let saved = put(
        &router,
        &format!("/api/projects/{pid}/docs/item"),
        json!({
            "path": ".wick/docs/specs/demo/issues/01-legacy/issue.md",
            "text": updated_text,
            "baseVersion": ver
        }),
    )
    .await;
    assert_eq!(saved.status(), StatusCode::OK);
    let saved = json(saved).await;
    assert_eq!(saved["status"], "done");
    assert_eq!(saved["resolution"], "fixed");
    assert!(saved["text"]
        .as_str()
        .unwrap()
        .contains("custom_key: keep-me"));

    let stale = put(
        &router,
        &format!("/api/projects/{pid}/docs/item"),
        json!({
            "path": ".wick/docs/specs/demo/issues/01-legacy/issue.md",
            "text": "overwrite",
            "baseVersion": ver
        }),
    )
    .await;
    assert_eq!(stale.status(), StatusCode::CONFLICT);
}

#[tokio::test]
async fn repo_docs_edit_in_place_and_reject_local_tracking() {
    let (_data, root, router, pid) = setup(false).await;
    std::fs::write(root.path().join("README.md"), "# Hello\n").unwrap();
    std::fs::create_dir_all(root.path().join("docs/guide")).unwrap();
    std::fs::write(root.path().join("docs/guide/intro.md"), "# Intro\n").unwrap();

    let list = json(get(&router, &format!("/api/projects/{pid}/docs")).await).await;
    let readme = list
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["path"] == "README.md")
        .unwrap();
    assert_eq!(readme["kind"], "repo");
    assert_eq!(readme["trackingManaged"], false);
    assert_eq!(readme["local"], false);

    let detail = json(
        get(
            &router,
            &format!(
                "/api/projects/{pid}/docs/item?path={}",
                q("docs/guide/intro.md")
            ),
        )
        .await,
    )
    .await;
    let ver = detail["version"].as_str().unwrap().to_string();

    let reject_local_put = put(
        &router,
        &format!("/api/projects/{pid}/docs/item"),
        json!({
            "path": "docs/guide/intro.md",
            "text": "---\nlocal: true\n---\n\n# Intro\n",
            "baseVersion": ver
        }),
    )
    .await;
    assert_eq!(reject_local_put.status(), StatusCode::BAD_REQUEST);

    let reject_toggle = post(
        &router,
        &format!("/api/projects/{pid}/docs/tracking"),
        json!({"path": "docs/guide/intro.md", "local": true, "baseVersion": ver}),
    )
    .await;
    assert_eq!(reject_toggle.status(), StatusCode::BAD_REQUEST);

    let ok_put = put(
        &router,
        &format!("/api/projects/{pid}/docs/item"),
        json!({
            "path": "docs/guide/intro.md",
            "text": "# Intro\n\nUpdated.\n",
            "baseVersion": ver
        }),
    )
    .await;
    assert_eq!(ok_put.status(), StatusCode::OK);
    assert_eq!(
        std::fs::read_to_string(root.path().join("docs/guide/intro.md")).unwrap(),
        "# Intro\n\nUpdated.\n"
    );
}

#[tokio::test]
async fn attachments_work_on_loose_and_spec_issues_and_move_preserves_them() {
    let (_data, root, router, pid) = setup(true).await;
    let docs_uri = format!("/api/projects/{pid}/docs");
    let created = json(
        post(
            &router,
            &docs_uri,
            json!({"template": "issue", "title": "Move me", "local": true}),
        )
        .await,
    )
    .await;
    let loose_path = created["path"].as_str().unwrap().to_string();
    assert_eq!(loose_path, ".wick/docs/issues/001-move-me/issue.md");

    let att = post(
        &router,
        &format!("{docs_uri}/attachments"),
        json!({
            "path": loose_path,
            "name": "shot.png",
            "imageBase64": encoded(b"pngdata"),
            "originalName": "orig.jpg",
            "originalBase64": encoded(b"jpgdata")
        }),
    )
    .await;
    assert_eq!(att.status(), StatusCode::OK);
    assert_eq!(json(att).await["path"], "attachments/shot.png");

    let dec = json(
        post(
            &router,
            &docs_uri,
            json!({"template": "decisions", "title": "D", "spec": "alpha"}),
        )
        .await,
    )
    .await;
    let non_issue_att = post(
        &router,
        &format!("{docs_uri}/attachments"),
        json!({"path": dec["path"], "name": "x.png", "imageBase64": encoded(b"x")}),
    )
    .await;
    assert_eq!(non_issue_att.status(), StatusCode::BAD_REQUEST);

    let moved = post(
        &router,
        &format!("{docs_uri}/move"),
        json!({"path": loose_path, "spec": "alpha", "baseVersion": created["version"]}),
    )
    .await;
    assert_eq!(moved.status(), StatusCode::OK);
    let moved = json(moved).await;
    assert_eq!(
        moved["path"],
        ".wick/docs/specs/alpha/issues/01-move-me/issue.md"
    );
    assert_eq!(moved["spec"], "alpha");
    assert!(root
        .path()
        .join(".wick/docs/specs/alpha/issues/01-move-me/attachments/shot.png")
        .is_file());
    assert!(root
        .path()
        .join(".wick/docs/specs/alpha/issues/01-move-me/attachments/originals/shot.jpg")
        .is_file());

    let exclude = std::fs::read_to_string(root.path().join(".git/info/exclude")).unwrap();
    assert!(!exclude.contains(".wick/docs/issues/001-move-me/"));
    assert!(exclude.contains(".wick/docs/specs/alpha/issues/01-move-me/"));
}

#[tokio::test]
async fn tracking_toggle_unstages_committed_files_with_head_warning_and_re_stages() {
    let (_data, root, router, pid) = setup(true).await;
    let docs_uri = format!("/api/projects/{pid}/docs");
    let created = json(
        post(
            &router,
            &docs_uri,
            json!({"template": "issue", "title": "Committed"}),
        )
        .await,
    )
    .await;
    let path = created["path"].as_str().unwrap().to_string();
    let ver = created["version"].as_str().unwrap().to_string();
    assert!(git(root.path(), &["add", &path]).status.success());
    assert!(git(root.path(), &["commit", "-m", "commit issue"])
        .status
        .success());

    let stale = post(
        &router,
        &format!("{docs_uri}/tracking"),
        json!({"path": path, "local": true, "baseVersion": "stale"}),
    )
    .await;
    assert_eq!(stale.status(), StatusCode::CONFLICT);

    let to_local = post(
        &router,
        &format!("{docs_uri}/tracking"),
        json!({"path": path, "local": true, "baseVersion": ver}),
    )
    .await;
    assert_eq!(to_local.status(), StatusCode::OK);
    let to_local = json(to_local).await;
    assert_eq!(to_local["local"], true);
    let warning = to_local["warning"].as_str().unwrap();
    assert!(warning.contains("next commit deletes this Doc"));
    assert!(warning.contains("git history retains earlier versions"));

    let exclude = std::fs::read_to_string(root.path().join(".git/info/exclude")).unwrap();
    assert!(exclude.contains(".wick/docs/issues/001-committed/issue.md"));
    assert!(exclude.contains(".wick/docs/issues/001-committed/"));
    let tracked =
        String::from_utf8_lossy(&git(root.path(), &["ls-files", &path]).stdout).to_string();
    assert!(tracked.trim().is_empty());

    let to_tracked = post(
        &router,
        &format!("{docs_uri}/tracking"),
        json!({"path": path, "local": false, "baseVersion": to_local["version"]}),
    )
    .await;
    assert_eq!(to_tracked.status(), StatusCode::OK);
    let to_tracked = json(to_tracked).await;
    assert_eq!(to_tracked["local"], false);
    let exclude_after = std::fs::read_to_string(root.path().join(".git/info/exclude")).unwrap();
    assert!(!exclude_after.contains("001-committed"));
    let staged =
        String::from_utf8_lossy(&git(root.path(), &["ls-files", &path]).stdout).to_string();
    assert_eq!(staged.trim(), path);
}

#[tokio::test]
async fn ignore_warnings_and_ignore_fix_validate_rule_and_blast_radius() {
    let (_data, root, router, pid) = setup(true).await;
    std::fs::write(root.path().join(".gitignore"), "issues/\n").unwrap();
    let docs_uri = format!("/api/projects/{pid}/docs");

    let one = json(
        post(
            &router,
            &docs_uri,
            json!({"template": "issue", "title": "Hidden one"}),
        )
        .await,
    )
    .await;
    assert_eq!(one["ignoreHits"][0]["source"], ".gitignore");
    assert_eq!(one["ignoreHits"][0]["line"], 1);
    assert_eq!(one["ignoreHits"][0]["pattern"], "issues/");

    let two = json(
        post(
            &router,
            &docs_uri,
            json!({"template": "issue", "title": "Hidden two", "spec": "beta"}),
        )
        .await,
    )
    .await;
    let p1 = one["path"].as_str().unwrap();
    let p2 = two["path"].as_str().unwrap();

    let preview = get(&router, &format!("{docs_uri}/ignore-fix?path={}", q(p1))).await;
    assert_eq!(preview.status(), StatusCode::OK);
    let preview = json(preview).await;
    assert_eq!(preview["source"], ".gitignore");
    assert_eq!(preview["line"], 1);
    let affected = preview["affectedPaths"].as_array().unwrap();
    assert!(affected.iter().any(|v| v == p1));
    assert!(affected.iter().any(|v| v == p2));

    let mismatch = post(
        &router,
        &format!("{docs_uri}/ignore-fix"),
        json!({
            "path": p1,
            "source": ".gitignore",
            "line": 99,
            "baseVersion": preview["sourceVersion"],
            "edit": ".wick/issues/\n"
        }),
    )
    .await;
    assert_eq!(mismatch.status(), StatusCode::CONFLICT);

    let stale_ver = post(
        &router,
        &format!("{docs_uri}/ignore-fix"),
        json!({
            "path": p1,
            "source": ".gitignore",
            "line": 1,
            "baseVersion": "wrong",
            "edit": ".wick/issues/\n"
        }),
    )
    .await;
    assert_eq!(stale_ver.status(), StatusCode::CONFLICT);

    let fixed = post(
        &router,
        &format!("{docs_uri}/ignore-fix"),
        json!({
            "path": p1,
            "source": ".gitignore",
            "line": 1,
            "baseVersion": preview["sourceVersion"],
            "edit": ".wick/issues/\n"
        }),
    )
    .await;
    assert_eq!(fixed.status(), StatusCode::OK);
    let fixed = json(fixed).await;
    assert!(fixed["remainingHits"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn create_project_startup_sync_handles_worktree_excludes() {
    let data = tempdir().unwrap();
    let repo = tempdir().unwrap();
    init_git(repo.path());
    std::fs::create_dir_all(repo.path().join(".wick/docs/issues/001-main")).unwrap();
    std::fs::write(
        repo.path().join(".wick/docs/issues/001-main/issue.md"),
        "---\ntitle: Main local\nstatus: open\nlocal: true\n---\n\nsecret",
    )
    .unwrap();

    let wt_dir = tempdir().unwrap();
    let wt_path = wt_dir.path().join("wt");
    assert!(git(
        repo.path(),
        &[
            "worktree",
            "add",
            wt_path.to_str().unwrap(),
            "-b",
            "wt-branch"
        ]
    )
    .status
    .success());
    std::fs::create_dir_all(wt_path.join(".wick/docs/issues/002-wt")).unwrap();
    std::fs::write(
        wt_path.join(".wick/docs/issues/002-wt/issue.md"),
        "---\ntitle: WT local\nstatus: open\nlocal: true\n---\n\nwt secret",
    )
    .unwrap();

    let router = build_router(state(data.path()).await);
    let _p1 = create_project(&router, repo.path()).await;
    let _p2 = create_project(&router, &wt_path).await;

    let exclude = std::fs::read_to_string(repo.path().join(".git/info/exclude")).unwrap();
    assert!(exclude.contains(".wick/docs/issues/001-main/issue.md"));
    assert!(exclude.contains(".wick/docs/issues/002-wt/issue.md"));
    assert!(repo.path().join(".git/hooks/pre-commit").is_file());
}
