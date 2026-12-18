#![allow(clippy::unwrap_used, clippy::expect_used)]
use api::{build_router, AppState};
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use axum::response::Response;
use serde_json::json;
use std::path::Path;
use std::sync::Arc;
use store::{DataRoot, ProjectsStore, SessionsStore};
use tempfile::tempdir;
use tower::ServiceExt;
use wick_core::events::EventBus;

async fn state(dir: &Path) -> AppState {
    let root = DataRoot::new(dir);
    let projects = ProjectsStore::load(root.projects_file()).await.unwrap();
    let sessions = SessionsStore::load(root.clone()).await.unwrap();
    AppState::new(root, projects, sessions, Arc::new(EventBus::default()))
}

async fn project(router: &axum::Router, root: &Path) -> String {
    let response = router
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/projects")
                .header("content-type", "application/json")
                .body(Body::from(format!(
                    r#"{{"name":"Issues","root":"{}"}}"#,
                    root.display()
                )))
                .unwrap(),
        )
        .await
        .unwrap();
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

async fn setup() -> (tempfile::TempDir, tempfile::TempDir, axum::Router, String) {
    let data = tempdir().unwrap();
    let root = tempdir().unwrap();
    let router = build_router(state(data.path()).await);
    let project_id = project(&router, root.path()).await;
    (data, root, router, project_id)
}

fn issues_uri(project_id: &str) -> String {
    format!("/api/projects/{project_id}/issues")
}

#[tokio::test]
async fn create_numbers_issues_and_lists_newest_first() {
    let (_data, root, router, project_id) = setup().await;
    let uri = issues_uri(&project_id);
    let first_text = "---\ntitle: First bug\nstatus: open\n---\n\nbody one";
    let first = post(
        &router,
        &uri,
        json!({"title": "First bug", "body": "body one"}),
    )
    .await;
    assert_eq!(first.status(), StatusCode::CREATED);
    let first = json(first).await;
    assert_eq!(first["id"], "001-first-bug");
    assert_eq!(first["title"], "First bug");
    assert_eq!(first["status"], "open");
    assert_eq!(first["path"], ".wick/issues/001-first-bug/issue.md");
    assert_eq!(first["text"], first_text);
    assert!(!first["version"].as_str().unwrap().is_empty());
    assert_eq!(
        std::fs::read_to_string(root.path().join(".wick/issues/001-first-bug/issue.md")).unwrap(),
        first_text
    );

    let second = post(
        &router,
        &uri,
        json!({"title": "Second bug", "body": "body two"}),
    )
    .await;
    assert_eq!(second.status(), StatusCode::CREATED);
    assert_eq!(json(second).await["id"], "002-second-bug");

    let list = get(&router, &uri).await;
    assert_eq!(list.status(), StatusCode::OK);
    assert_eq!(
        json(list).await,
        json!([
            {"id": "002-second-bug", "title": "Second bug", "status": "open"},
            {"id": "001-first-bug", "title": "First bug", "status": "open"}
        ])
    );
}

#[tokio::test]
async fn list_orders_numbers_numerically_and_normalises_summary_fields() {
    let (_data, root, router, project_id) = setup().await;
    let issues = root.path().join(".wick/issues");
    std::fs::create_dir_all(issues.join("009-nine")).unwrap();
    std::fs::create_dir_all(issues.join("010-ten")).unwrap();
    std::fs::write(
        issues.join("009-nine/issue.md"),
        "---\ntitle: Nine\nstatus: fixed\n---\n\nnine",
    )
    .unwrap();
    std::fs::write(
        issues.join("010-ten/issue.md"),
        "---\ntitle:\nstatus: strange\n---\n\nten",
    )
    .unwrap();

    let list = json(get(&router, &issues_uri(&project_id)).await).await;
    assert_eq!(
        list,
        json!([
            {"id": "010-ten", "title": "010-ten", "status": "open"},
            {"id": "009-nine", "title": "Nine", "status": "fixed"}
        ])
    );
}
#[tokio::test]
async fn list_and_detail_preserve_known_statuses_and_fallback_for_unknown() {
    let (_data, root, router, project_id) = setup().await;
    let issues = root.path().join(".wick/issues");
    for (id, status, expected) in [
        ("001-waiting", "waiting-approval", "waiting-approval"),
        ("002-accepted", "accepted", "accepted"),
        ("003-fixed", "fixed", "fixed"),
        ("004-unknown", "strange", "open"),
    ] {
        std::fs::create_dir_all(issues.join(id)).unwrap();
        let text = format!("---\ntitle: {id}\nstatus: {status}\n---\n\nbody");
        std::fs::write(issues.join(id).join("issue.md"), text).unwrap();
        let detail = json(get(&router, &format!("{}/{}", issues_uri(&project_id), id)).await).await;
        assert_eq!(detail["status"], expected, "detail {id}");
        let list = json(get(&router, &issues_uri(&project_id)).await).await;
        let item = list
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["id"] == id)
            .expect("issue in list");
        assert_eq!(item["status"], expected, "list {id}");
    }
}
#[tokio::test]
async fn create_slugifies_titles_with_a_fallback_and_40_char_cap() {
    let (_data, _root, router, project_id) = setup().await;
    let uri = issues_uri(&project_id);

    let first = json(
        post(
            &router,
            &uri,
            json!({"title": "  Composer loses focus!  ", "body": ""}),
        )
        .await,
    )
    .await;
    assert_eq!(first["id"], "001-composer-loses-focus");

    let second = json(post(&router, &uri, json!({"title": "!!!", "body": ""})).await).await;
    assert_eq!(second["id"], "002-issue");

    let third = json(
        post(
            &router,
            &uri,
            json!({"title": "A very long title that keeps going well past forty characters", "body": ""}),
        )
        .await,
    )
    .await;
    let id = third["id"].as_str().unwrap();
    let slug = id.strip_prefix("003-").unwrap();
    assert!(slug.len() <= 40, "slug too long: {slug}");
    assert_eq!(slug, "a-very-long-title-that-keeps-going-well");
}

#[tokio::test]
async fn create_normalises_title_newlines_and_refuses_empty_titles() {
    let (_data, root, router, project_id) = setup().await;
    let uri = issues_uri(&project_id);

    let created = post(&router, &uri, json!({"title": "Line\nBreak", "body": ""})).await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let created = json(created).await;
    assert_eq!(created["title"], "Line Break");
    assert_eq!(created["id"], "001-line-break");

    let empty = post(&router, &uri, json!({"title": "  \n  ", "body": "x"})).await;
    assert_eq!(empty.status(), StatusCode::BAD_REQUEST);
    let blank = post(&router, &uri, json!({"title": "", "body": "x"})).await;
    assert_eq!(blank.status(), StatusCode::BAD_REQUEST);
    assert!(!root.path().join(".wick/issues/002-issue").exists());
}

#[tokio::test]
async fn first_issue_create_adds_issues_to_gitignore_once() {
    let (_data, root, router, project_id) = setup().await;
    let uri = issues_uri(&project_id);
    assert_eq!(
        post(&router, &uri, json!({"title": "One", "body": ""}))
            .await
            .status(),
        StatusCode::CREATED
    );
    let ignore = root.path().join(".wick/.gitignore");
    assert_eq!(std::fs::read_to_string(&ignore).unwrap(), "issues/\n");
    assert_eq!(
        post(&router, &uri, json!({"title": "Two", "body": ""}))
            .await
            .status(),
        StatusCode::CREATED
    );
    assert_eq!(std::fs::read_to_string(&ignore).unwrap(), "issues/\n");
}

#[tokio::test]
async fn get_and_put_round_trip_issue_text() {
    let (_data, root, router, project_id) = setup().await;
    let uri = issues_uri(&project_id);
    let created = json(
        post(
            &router,
            &uri,
            json!({"title": "First bug", "body": "body one"}),
        )
        .await,
    )
    .await;
    let id = created["id"].as_str().unwrap().to_string();
    let issue_uri = format!("{uri}/{id}");

    let got = get(&router, &issue_uri).await;
    assert_eq!(got.status(), StatusCode::OK);
    let got = json(got).await;
    assert_eq!(got["id"], id);
    assert_eq!(got["title"], "First bug");
    assert_eq!(got["status"], "open");
    assert_eq!(got["text"], created["text"]);
    assert_eq!(got["version"], created["version"]);
    assert_eq!(got["path"], format!(".wick/issues/{id}/issue.md"));

    let updated = "---\ntitle: Renamed issue\nstatus: fixed\n---\n\nfixed body that is longer";
    let saved = put(
        &router,
        &issue_uri,
        json!({"text": updated, "baseVersion": got["version"]}),
    )
    .await;
    assert_eq!(saved.status(), StatusCode::OK);
    let saved = json(saved).await;
    assert_eq!(saved["title"], "Renamed issue");
    assert_eq!(saved["status"], "fixed");
    assert_eq!(saved["text"], updated);
    assert_ne!(saved["version"], got["version"]);
    assert_eq!(saved["path"], format!(".wick/issues/{id}/issue.md"));
    assert_eq!(
        std::fs::read_to_string(root.path().join(format!(".wick/issues/{id}/issue.md"))).unwrap(),
        updated
    );

    let reread = json(get(&router, &issue_uri).await).await;
    assert_eq!(reread["text"], updated);
    assert_eq!(reread["version"], saved["version"]);
    let listed = json(get(&router, &uri).await).await;
    assert_eq!(listed[0]["title"], "Renamed issue");
    assert_eq!(listed[0]["status"], "fixed");
}

#[tokio::test]
async fn put_rejects_stale_base_version_unless_forced() {
    let (_data, root, router, project_id) = setup().await;
    let uri = issues_uri(&project_id);
    let created = json(post(&router, &uri, json!({"title": "One", "body": "first"})).await).await;
    let id = created["id"].as_str().unwrap().to_string();
    let issue_uri = format!("{uri}/{id}");
    let initial_version = created["version"].as_str().unwrap().to_string();
    let first_text = "---\ntitle: One\nstatus: open\n---\n\nfirst save";
    let _saved = json(
        put(
            &router,
            &issue_uri,
            json!({"text": first_text, "baseVersion": initial_version}),
        )
        .await,
    )
    .await;
    let second_text = "---\ntitle: Two\nstatus: fixed\n---\n\nsecond save";

    let stale = put(
        &router,
        &issue_uri,
        json!({"text": second_text, "baseVersion": initial_version}),
    )
    .await;
    assert_eq!(stale.status(), StatusCode::CONFLICT);
    assert_eq!(
        std::fs::read_to_string(root.path().join(format!(".wick/issues/{id}/issue.md"))).unwrap(),
        first_text
    );

    let forced = put(
        &router,
        &issue_uri,
        json!({"text": second_text, "baseVersion": initial_version, "force": true}),
    )
    .await;
    assert_eq!(forced.status(), StatusCode::OK);
    assert_eq!(json(forced).await["text"], second_text);
    assert_eq!(
        std::fs::read_to_string(root.path().join(format!(".wick/issues/{id}/issue.md"))).unwrap(),
        second_text
    );
}

#[tokio::test]
async fn put_refuses_text_over_the_cap() {
    let (_data, root, router, project_id) = setup().await;
    let uri = issues_uri(&project_id);
    let created =
        json(post(&router, &uri, json!({"title": "Capped", "body": "small"})).await).await;
    let id = created["id"].as_str().unwrap().to_string();
    let huge = "x".repeat(256 * 1024 + 1);
    let response = put(
        &router,
        &format!("{uri}/{id}"),
        json!({"text": huge, "baseVersion": created["version"]}),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        std::fs::read_to_string(root.path().join(format!(".wick/issues/{id}/issue.md"))).unwrap(),
        created["text"].as_str().unwrap()
    );
}

#[tokio::test]
async fn bad_issue_ids_are_400_and_missing_issue_or_project_is_404() {
    let (_data, _root, router, project_id) = setup().await;
    let uri = issues_uri(&project_id);
    for bad in ["..%2Fx", "1-low", "001-Bad", "001-"] {
        let response = get(&router, &format!("{uri}/{bad}")).await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "id {bad:?}");
    }
    assert_eq!(
        get(&router, &format!("{uri}/009-missing")).await.status(),
        StatusCode::NOT_FOUND
    );
    let unknown = "/api/projects/no-such-project/issues";
    assert_eq!(get(&router, unknown).await.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        post(&router, unknown, json!({"title": "X", "body": ""}))
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn attachment_names_are_validated_before_any_write() {
    let (_data, root, router, project_id) = setup().await;
    let uri = issues_uri(&project_id);
    let id = json(post(&router, &uri, json!({"title": "Attachments", "body": ""})).await).await
        ["id"]
        .as_str()
        .unwrap()
        .to_string();
    let attach_uri = format!("{uri}/{id}/attachments");
    for name in [
        "../evil.png",
        "a/b.png",
        "a\\b.png",
        "x.txt",
        "",
        "evil..png",
        ".png",
        ".hidden.png",
        "-dash.png",
        "#hash.png",
        " shot.png",
    ] {
        let response = post(
            &router,
            &attach_uri,
            json!({"name": name, "imageBase64": encoded(b"image")}),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST, "name {name:?}");
    }
    assert!(!root
        .path()
        .join(format!(".wick/issues/{id}/attachments"))
        .exists());
}

#[tokio::test]
async fn attachment_names_are_mapped_to_safe_names_and_deduplicated() {
    let (_data, root, router, project_id) = setup().await;
    let uri = issues_uri(&project_id);
    let id = json(post(&router, &uri, json!({"title": "Map", "body": ""})).await).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let attach_uri = format!("{uri}/{id}/attachments");

    let first = post(
        &router,
        &attach_uri,
        json!({"name": "My Shot #1.PNG", "imageBase64": encoded(b"one")}),
    )
    .await;
    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(json(first).await["path"], "attachments/my-shot--1.png");
    assert_eq!(
        std::fs::read(
            root.path()
                .join(format!(".wick/issues/{id}/attachments/my-shot--1.png"))
        )
        .unwrap(),
        b"one"
    );

    let second = post(
        &router,
        &attach_uri,
        json!({"name": "My Shot #1.PNG", "imageBase64": encoded(b"two")}),
    )
    .await;
    assert_eq!(second.status(), StatusCode::OK);
    assert_eq!(json(second).await["path"], "attachments/my-shot--1-2.png");
}

#[tokio::test]
async fn baked_attachment_keeps_original_under_originals() {
    let (_data, root, router, project_id) = setup().await;
    let uri = issues_uri(&project_id);
    let id = json(post(&router, &uri, json!({"title": "Original", "body": ""})).await).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let attach_uri = format!("{uri}/{id}/attachments");

    let first = post(
        &router,
        &attach_uri,
        json!({
            "name": "shot.png",
            "imageBase64": encoded(b"baked"),
            "originalName": "photo.jpeg",
            "originalBase64": encoded(b"original")
        }),
    )
    .await;
    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(json(first).await["path"], "attachments/shot.png");
    assert_eq!(
        std::fs::read(
            root.path()
                .join(format!(".wick/issues/{id}/attachments/shot.png"))
        )
        .unwrap(),
        b"baked"
    );
    assert_eq!(
        std::fs::read(
            root.path()
                .join(format!(".wick/issues/{id}/attachments/originals/shot.jpeg"))
        )
        .unwrap(),
        b"original"
    );

    let second = post(
        &router,
        &attach_uri,
        json!({
            "name": "shot.png",
            "imageBase64": encoded(b"baked two"),
            "originalName": "photo.JPG",
            "originalBase64": encoded(b"original two")
        }),
    )
    .await;
    assert_eq!(second.status(), StatusCode::OK);
    assert_eq!(json(second).await["path"], "attachments/shot-2.png");
    assert_eq!(
        std::fs::read(
            root.path()
                .join(format!(".wick/issues/{id}/attachments/shot-2.png"))
        )
        .unwrap(),
        b"baked two"
    );
    assert_eq!(
        std::fs::read(root.path().join(format!(
            ".wick/issues/{id}/attachments/originals/shot-2.jpg"
        )))
        .unwrap(),
        b"original two"
    );
}

#[tokio::test]
async fn attachment_without_original_leaves_originals_absent() {
    let (_data, root, router, project_id) = setup().await;
    let uri = issues_uri(&project_id);
    let id = json(post(&router, &uri, json!({"title": "Plain", "body": ""})).await).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let response = post(
        &router,
        &format!("{uri}/{id}/attachments"),
        json!({"name": "plain.webp", "imageBase64": encoded(b"plain")}),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(json(response).await["path"], "attachments/plain.webp");
    assert!(!root
        .path()
        .join(format!(".wick/issues/{id}/attachments/originals"))
        .exists());
}

#[tokio::test]
async fn oversize_baked_attachment_is_refused_and_writes_nothing() {
    let (_data, root, router, project_id) = setup().await;
    let uri = issues_uri(&project_id);
    let id = json(post(&router, &uri, json!({"title": "Big", "body": ""})).await).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let attach_uri = format!("{uri}/{id}/attachments");
    let big = "A".repeat(((10 * 1024 * 1024usize).div_ceil(3) + 1) * 4);

    let baked = post(
        &router,
        &attach_uri,
        json!({"name": "big.png", "imageBase64": big}),
    )
    .await;
    assert_eq!(baked.status(), StatusCode::BAD_REQUEST);
    assert!(!root
        .path()
        .join(format!(".wick/issues/{id}/attachments"))
        .exists());
}

#[tokio::test]
async fn oversize_original_attachment_is_refused_and_writes_nothing() {
    let (_data, root, router, project_id) = setup().await;
    let uri = issues_uri(&project_id);
    let id = json(post(&router, &uri, json!({"title": "Big", "body": ""})).await).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let attach_uri = format!("{uri}/{id}/attachments");
    let big = "A".repeat(((10 * 1024 * 1024usize).div_ceil(3) + 1) * 4);

    let original = post(
        &router,
        &attach_uri,
        json!({
            "name": "small.png",
            "imageBase64": encoded(b"small"),
            "originalName": "big.png",
            "originalBase64": big
        }),
    )
    .await;
    assert_eq!(original.status(), StatusCode::BAD_REQUEST);
    assert!(!root
        .path()
        .join(format!(".wick/issues/{id}/attachments"))
        .exists());
}
#[tokio::test]
async fn create_refuses_composed_text_over_the_cap() {
    let (_data, root, router, project_id) = setup().await;
    let uri = issues_uri(&project_id);
    let header = "---\ntitle: Capped\nstatus: open\n---\n\n";
    let oversized = post(
        &router,
        &uri,
        json!({"title": "Capped", "body": "x".repeat(256 * 1024)}),
    )
    .await;
    assert_eq!(oversized.status(), StatusCode::BAD_REQUEST);
    assert!(!root.path().join(".wick/issues").exists());

    let body = "x".repeat(256 * 1024 - header.len());
    let created = post(&router, &uri, json!({"title": "Capped", "body": body})).await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let created = json(created).await;
    assert_eq!(created["text"].as_str().unwrap().len(), 256 * 1024);
}

#[tokio::test]
async fn frontmatter_requires_closing_fence_and_stops_at_it() {
    let (_data, root, router, project_id) = setup().await;
    let issues = root.path().join(".wick/issues");
    std::fs::create_dir_all(issues.join("001-unclosed")).unwrap();
    std::fs::create_dir_all(issues.join("002-closed")).unwrap();
    std::fs::write(
        issues.join("001-unclosed/issue.md"),
        "---\ntitle: Unclosed\nstatus: fixed\n\nstatus: fixed\n",
    )
    .unwrap();
    std::fs::write(
        issues.join("002-closed/issue.md"),
        "---\ntitle: Closed\nstatus: open\n---\n\nstatus: fixed\n",
    )
    .unwrap();
    let uri = issues_uri(&project_id);
    let unclosed = json(get(&router, &format!("{uri}/001-unclosed")).await).await;
    assert_eq!(unclosed["title"], "001-unclosed");
    assert_eq!(unclosed["status"], "open");
    let closed = json(get(&router, &format!("{uri}/002-closed")).await).await;
    assert_eq!(closed["title"], "Closed");
    assert_eq!(closed["status"], "open");
    let listed = json(get(&router, &uri).await).await;
    assert_eq!(
        listed,
        json!([
            {"id": "002-closed", "title": "Closed", "status": "open"},
            {"id": "001-unclosed", "title": "001-unclosed", "status": "open"}
        ])
    );
}

#[tokio::test]
async fn create_removes_orphan_directory_when_gitignore_write_fails() {
    let (_data, root, router, project_id) = setup().await;
    let wick = root.path().join(".wick");
    std::fs::create_dir_all(wick.join(".gitignore")).unwrap();
    let response = post(
        &router,
        &issues_uri(&project_id),
        json!({"title": "Cleanup", "body": "x"}),
    )
    .await;
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert!(!wick.join("issues/001-cleanup").exists());
}

#[tokio::test]
async fn write_endpoints_reject_bad_and_missing_issue_ids_without_writing() {
    let (_data, root, router, project_id) = setup().await;
    let uri = issues_uri(&project_id);
    for bad in ["..%2Fx", "1-low", "001-Bad", "001-"] {
        let updated = put(
            &router,
            &format!("{uri}/{bad}"),
            json!({"text": "body", "baseVersion": "version"}),
        )
        .await;
        assert_eq!(updated.status(), StatusCode::BAD_REQUEST, "PUT id {bad:?}");
        let attached = post(
            &router,
            &format!("{uri}/{bad}/attachments"),
            json!({"name": "shot.png", "imageBase64": encoded(b"image")}),
        )
        .await;
        assert_eq!(
            attached.status(),
            StatusCode::BAD_REQUEST,
            "attach id {bad:?}"
        );
    }
    let missing_update = put(
        &router,
        &format!("{uri}/009-missing"),
        json!({"text": "body", "baseVersion": "version"}),
    )
    .await;
    assert_eq!(missing_update.status(), StatusCode::NOT_FOUND);
    let missing_attach = post(
        &router,
        &format!("{uri}/009-missing/attachments"),
        json!({"name": "shot.png", "imageBase64": encoded(b"image")}),
    )
    .await;
    assert_eq!(missing_attach.status(), StatusCode::NOT_FOUND);
    assert!(!root.path().join(".wick/issues").exists());
}

#[tokio::test]
async fn original_name_extension_is_restricted_and_lowercased() {
    let (_data, root, router, project_id) = setup().await;
    let uri = issues_uri(&project_id);
    let id = json(post(&router, &uri, json!({"title": "Original", "body": ""})).await).await["id"]
        .as_str()
        .unwrap()
        .to_string();
    let attach_uri = format!("{uri}/{id}/attachments");
    for original_name in ["x.html", "x.svg"] {
        let response = post(
            &router,
            &attach_uri,
            json!({
                "name": "shot.png",
                "imageBase64": encoded(b"baked"),
                "originalName": original_name,
                "originalBase64": encoded(b"original")
            }),
        )
        .await;
        assert_eq!(
            response.status(),
            StatusCode::BAD_REQUEST,
            "originalName {original_name:?}"
        );
    }
    let missing_name = post(
        &router,
        &attach_uri,
        json!({
            "name": "shot.png",
            "imageBase64": encoded(b"baked"),
            "originalBase64": encoded(b"original")
        }),
    )
    .await;
    assert_eq!(missing_name.status(), StatusCode::BAD_REQUEST);
    assert!(!root
        .path()
        .join(format!(".wick/issues/{id}/attachments"))
        .exists());

    let valid = post(
        &router,
        &attach_uri,
        json!({
            "name": "shot.png",
            "imageBase64": encoded(b"baked"),
            "originalName": "photo.JPG",
            "originalBase64": encoded(b"original")
        }),
    )
    .await;
    assert_eq!(valid.status(), StatusCode::OK);
    assert_eq!(json(valid).await["path"], "attachments/shot.png");
    assert_eq!(
        std::fs::read(
            root.path()
                .join(format!(".wick/issues/{id}/attachments/originals/shot.jpg"))
        )
        .unwrap(),
        b"original"
    );
}
