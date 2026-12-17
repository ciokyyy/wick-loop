use std::path::{Path, PathBuf};
use std::time::SystemTime;

fn newest(path: &Path) -> Option<SystemTime> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.is_file() {
        return meta.modified().ok();
    }
    std::fs::read_dir(path)
        .ok()?
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| newest(&entry.path()))
        .max()
}

fn web() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web")
}

#[test]
fn the_embedded_web_bundle_is_newer_than_its_sources() {
    let web = web();
    let newest_source = [
        "src",
        "static",
        "package.json",
        "tsconfig.json",
        "vite.config.ts",
    ]
    .iter()
    .map(|name| web.join(name))
    .filter_map(|path| newest(&path))
    .max();
    let Some(bundle) = newest(&web.join("build")) else {
        panic!("web/build is missing: run `npm --prefix web run build` before building");
    };
    let Some(newest_source) = newest_source else {
        panic!("web sources are missing");
    };
    assert!(
        bundle >= newest_source,
        "web/build ({bundle:?}) is older than the newest web source ({newest_source:?}): run `npm --prefix web run build` before building"
    );
}

#[test]
fn the_bundle_ships_the_manifest_and_the_push_worker() {
    for name in [
        "manifest.webmanifest",
        "sw.js",
        "icon-192.png",
        "icon-512.png",
        "icon-maskable-512.png",
        "apple-touch-icon.png",
        "favicon.ico",
    ] {
        let path = web().join("build").join(name);
        assert!(path.is_file(), "web/build/{name} is missing");
    }
}
