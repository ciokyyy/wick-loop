#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::borrow::Cow;
use std::path::Path;

use axum::body::{to_bytes, Body};
use axum::http::{Request, StatusCode};
use tower::ServiceExt;
use wick_daemon::{Config, Daemon};

fn config(dir: &Path) -> Config {
    Config {
        port: 0,
        host: "127.0.0.1".to_string(),
        data_root: dir.join("data"),
        config_root: dir.join("config"),
        global_skills: dir.join("home/.agents/skills"),
        ..Config::default()
    }
}

async fn get(app: &axum::Router, uri: &str) -> axum::response::Response {
    app.clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap()
}

async fn body_text(response: axum::response::Response) -> String {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[tokio::test]
async fn explicit_web_dir_serves_disk_files_and_reflects_edits() {
    let dir = tempfile::tempdir().unwrap();
    let web = dir.path().join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<html>one</html>").unwrap();
    std::fs::write(web.join("app.js"), "console.log('one')").unwrap();
    let daemon = Daemon::open(config(dir.path()))
        .await
        .unwrap()
        .with_web_dir(Some(web.clone()));
    let app = daemon.router();

    let response = get(&app, "/app.js").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "console.log('one')");

    std::fs::write(web.join("app.js"), "console.log('two')").unwrap();
    let response = get(&app, "/app.js").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "console.log('two')");
}

#[tokio::test]
async fn deep_links_fall_back_to_index_but_api_stays_404() {
    let dir = tempfile::tempdir().unwrap();
    let web = dir.path().join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "spa-index").unwrap();
    let daemon = Daemon::open(config(dir.path()))
        .await
        .unwrap()
        .with_web_dir(Some(web));
    let app = daemon.router();

    let response = get(&app, "/p/proj/s/ses").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "spa-index");

    let response = get(&app, "/api/nope").await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn traversal_never_escapes_the_web_root() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("secret.txt"), "top-secret").unwrap();
    let web = dir.path().join("web");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "spa-index").unwrap();
    let daemon = Daemon::open(config(dir.path()))
        .await
        .unwrap()
        .with_web_dir(Some(web));
    let app = daemon.router();

    for uri in ["/../secret.txt", "/%2e%2e/secret.txt", "/..%2fsecret.txt"] {
        let response = get(&app, uri).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
        assert!(!body_text(response).await.contains("top-secret"), "{uri}");
    }
}

fn embedded(path: &str) -> Option<Cow<'static, [u8]>> {
    match path {
        "index.html" => Some(Cow::Borrowed(b"embedded-index".as_slice())),
        "app.js" => Some(Cow::Borrowed(b"embedded-app".as_slice())),
        _ => None,
    }
}

#[tokio::test]
async fn embedded_assets_are_the_fallback_without_web_dir() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = Daemon::open(config(dir.path()))
        .await
        .unwrap()
        .with_embedded_assets(Some(embedded));
    let app = daemon.router();

    let response = get(&app, "/app.js").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "embedded-app");

    let response = get(&app, "/deep/link").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_text(response).await, "embedded-index");

    let response = get(&app, "/api/nope").await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}
