#![allow(clippy::unwrap_used, clippy::expect_used)]
use store::archive::{ArchivalConfig, ArchivalSweeper};
use store::{DataRoot, EventLog, SessionMeta, SessionsStore};
use tempfile::tempdir;
use wick_core::events::{EventKind, SessionEvent};

const DAY: u64 = 24 * 60 * 60 * 1000;

fn meta(id: &str, last_used_at: u64) -> SessionMeta {
    SessionMeta {
        id: id.into(),
        project_id: "proj_1".into(),
        title: "Old Session".into(),
        created_at: last_used_at,
        updated_at: last_used_at,
        last_used_at: Some(last_used_at),
        ..SessionMeta::default()
    }
}

#[tokio::test]
async fn reads_a_live_and_an_archived_session() {
    let now = 10 * DAY;
    let dir = tempdir().unwrap();
    let data_root = DataRoot::new(dir.path());
    let sessions = SessionsStore::load(data_root.clone()).await.unwrap();
    sessions.insert(meta("ses_1", now - 4 * DAY)).await.unwrap();
    let log = EventLog::open(data_root.session_events_dir("ses_1"))
        .await
        .unwrap();
    log.append(SessionEvent::new(
        "ses_1",
        0,
        EventKind::Prompt,
        serde_json::json!({"text": "live prompt"}),
    ))
    .await
    .unwrap();

    let live = store::session_event_lines(&data_root, "ses_1");
    assert_eq!(live.len(), 1, "{live:?}");
    assert!(live[0].contains("live prompt"), "{live:?}");

    let sweeper = ArchivalSweeper::new(
        data_root.clone(),
        sessions.clone(),
        ArchivalConfig::default(),
    );
    sweeper.sweep_at(now).await.unwrap();
    assert!(!data_root.session_events_dir("ses_1").exists());

    let archived = store::session_event_lines(&data_root, "ses_1");
    assert_eq!(archived, live);
}

#[test]
fn has_event_lines_covers_live_archive_and_legacy_sources() {
    let dir = tempdir().unwrap();
    let root = DataRoot::new(dir.path());

    let live_dir = root.session_events_dir("ses_live");
    std::fs::create_dir_all(&live_dir).unwrap();
    std::fs::write(live_dir.join("000000.jsonl"), b"{}\n").unwrap();
    assert!(store::session_has_event_lines(&root, None, "ses_live"));

    let empty_dir = root.session_events_dir("ses_empty");
    std::fs::create_dir_all(&empty_dir).unwrap();
    std::fs::write(empty_dir.join("000000.jsonl"), b"").unwrap();
    assert!(!store::session_has_event_lines(&root, None, "ses_empty"));

    let legacy = root.session_archive_file("ses_legacy");
    std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
    std::fs::write(&legacy, b"x").unwrap();
    assert!(store::session_has_event_lines(&root, None, "ses_legacy"));
    assert!(!store::session_has_event_lines(&root, None, "ses_missing"));

    let db = store::archive_db::ArchiveDb::open(&root.archive_db_file()).unwrap();
    db.put_file("ses_arch", "events/000000.jsonl", b"{}\n")
        .unwrap();
    db.put_file("ses_zero", "events/000000.jsonl", b"").unwrap();
    db.put_file("ses_meta", "meta.json", b"{}").unwrap();
    let readonly = store::archive_db::ArchiveDb::open_readonly(&root.archive_db_file()).unwrap();
    assert!(store::session_has_event_lines(
        &root,
        Some(&readonly),
        "ses_arch"
    ));
    assert!(!store::session_has_event_lines(
        &root,
        Some(&readonly),
        "ses_zero"
    ));
    assert!(!store::session_has_event_lines(
        &root,
        Some(&readonly),
        "ses_meta"
    ));
}
