#![allow(clippy::unwrap_used, clippy::expect_used)]
use store::EventLog;
use tempfile::tempdir;
use wick_core::events::{EventKind, SessionEvent};

fn ev(kind: EventKind, id: Option<&str>) -> SessionEvent {
    let data = id.map_or(serde_json::json!({}), |id| serde_json::json!({ "id": id }));
    SessionEvent::new("ses_1", 0, kind, data)
}

async fn log_of(events: Vec<SessionEvent>) -> (tempfile::TempDir, EventLog) {
    let dir = tempdir().unwrap();
    let log = EventLog::open(dir.path().join("events")).await.unwrap();
    for event in events {
        log.append(event).await.unwrap();
    }
    (dir, log)
}

fn seqs(events: &[SessionEvent]) -> Vec<u64> {
    events.iter().map(|event| event.seq).collect()
}

fn chunks(kind: EventKind, count: usize) -> Vec<SessionEvent> {
    (0..count).map(|_| ev(kind.clone(), None)).collect()
}

#[tokio::test]
async fn a_run_of_chunks_is_one_block() {
    let mut all = vec![ev(EventKind::Prompt, None)];
    all.extend(chunks(EventKind::ThinkingChunk, 3));
    all.extend(chunks(EventKind::AssistantChunk, 5));
    all.push(ev(EventKind::Prompt, None));
    all.extend(chunks(EventKind::AssistantChunk, 2));
    let (_dir, log) = log_of(all).await;

    assert_eq!(seqs(&log.tail(2).await.unwrap()), [10, 11, 12]);
    assert_eq!(
        seqs(&log.tail(3).await.unwrap()),
        [5, 6, 7, 8, 9, 10, 11, 12]
    );
    assert_eq!(
        seqs(&log.page(10, 2).await.unwrap()),
        [2, 3, 4, 5, 6, 7, 8, 9]
    );
}

#[tokio::test]
async fn the_window_starts_on_a_block_boundary() {
    let mut all = vec![ev(EventKind::Prompt, None)];
    all.extend(chunks(EventKind::AssistantChunk, 2));
    all.push(ev(EventKind::Prompt, None));
    all.push(ev(EventKind::AssistantChunk, None));
    let (_dir, log) = log_of(all).await;

    assert_eq!(seqs(&log.tail(2).await.unwrap()), [4, 5]);
}

#[tokio::test]
async fn a_tool_call_is_one_block_even_across_other_events() {
    let all = vec![
        ev(EventKind::ToolStarted, Some("a")),
        ev(EventKind::ToolStarted, Some("a")),
        ev(EventKind::ToolFinished, Some("a")),
        ev(EventKind::AssistantChunk, None),
    ];
    let (_dir, log) = log_of(all).await;

    assert_eq!(seqs(&log.tail(2).await.unwrap()), [1, 2, 3, 4]);
    assert_eq!(seqs(&log.tail(1).await.unwrap()), [4]);
}

#[tokio::test]
async fn a_window_never_cuts_a_tool_from_its_start() {
    let all = vec![
        ev(EventKind::ToolStarted, Some("a")),
        ev(EventKind::ToolStarted, Some("b")),
        ev(EventKind::ToolFinished, Some("a")),
        ev(EventKind::ToolFinished, Some("b")),
        ev(EventKind::AssistantChunk, None),
    ];
    let (_dir, log) = log_of(all).await;

    assert_eq!(seqs(&log.tail(2).await.unwrap()), [1, 2, 3, 4, 5]);
}

#[tokio::test]
async fn status_and_usage_ride_with_the_block_they_sit_in() {
    let all = vec![
        ev(EventKind::Prompt, None),
        ev(EventKind::AssistantChunk, None),
        ev(EventKind::Usage, None),
        ev(EventKind::Status, None),
    ];
    let (_dir, log) = log_of(all).await;

    assert_eq!(seqs(&log.tail(1).await.unwrap()), [2, 3, 4]);
}

#[tokio::test]
async fn page_skips_segments_with_first_seq_at_or_above_before() {
    let dir = tempdir().unwrap();
    let events_dir = dir.path().join("events");
    let log = EventLog::open_with_segment_bytes(&events_dir, 350)
        .await
        .unwrap();
    let mut seq = 0;
    for _ in 0..6 {
        seq = log.append(ev(EventKind::Prompt, None)).await.unwrap().seq;
    }
    assert!(seq >= 6);
    let newest = events_dir.join("000001.jsonl");
    assert!(newest.exists());
    assert!(!events_dir.join("000002.jsonl").exists());
    let first_of_newest = std::fs::read_to_string(&newest)
        .unwrap()
        .lines()
        .next()
        .map(|line| serde_json::from_str::<SessionEvent>(line).unwrap().seq)
        .unwrap();
    std::fs::remove_file(&newest).unwrap();

    let page = log.page(first_of_newest, 2).await.unwrap();
    assert_eq!(seqs(&page), [first_of_newest - 2, first_of_newest - 1]);
    let turn = log.page_to_turn_start(first_of_newest).await.unwrap();
    assert_eq!(seqs(&turn), [first_of_newest - 1]);
}

#[tokio::test]
async fn page_to_turn_start_stops_at_prompt_even_with_orphaned_open_tools() {
    let all = vec![
        ev(EventKind::ToolStarted, Some("old")),
        ev(EventKind::AssistantChunk, None),
        ev(EventKind::Prompt, None),
        ev(EventKind::ToolFinished, Some("old")),
        ev(EventKind::AssistantChunk, None),
        ev(EventKind::Prompt, None),
    ];
    let (_dir, log) = log_of(all).await;

    assert_eq!(seqs(&log.page_to_turn_start(6).await.unwrap()), [3, 4, 5]);
}

#[tokio::test]
async fn page_to_turn_start_returns_full_multi_tool_turn_in_one_call() {
    let mut all = vec![
        ev(EventKind::Prompt, None),
        ev(EventKind::AssistantChunk, None),
    ];
    all.push(ev(EventKind::Prompt, None));
    for i in 0..20 {
        let id = format!("t_{i}");
        all.push(ev(EventKind::ToolStarted, Some(&id)));
        all.push(ev(EventKind::ToolFinished, Some(&id)));
        all.push(ev(EventKind::AssistantChunk, None));
    }
    all.push(ev(EventKind::Prompt, None));
    let before = all.len() as u64;
    let (_dir, log) = log_of(all).await;

    let got = log.page_to_turn_start(before).await.unwrap();
    assert_eq!(got.first().unwrap().seq, 3);
    assert_eq!(got.last().unwrap().seq, before - 1);
    assert_eq!(got.len(), 61);
}

#[tokio::test]
async fn page_to_turn_start_caps_at_max_turn_events_with_open_tools() {
    let dir = tempdir().unwrap();
    let events_dir = dir.path().join("events");
    std::fs::create_dir_all(&events_dir).unwrap();
    let mut lines = String::new();
    let mut seq = 1u64;
    let mut push = |mut event: SessionEvent| {
        event.seq = seq;
        seq += 1;
        lines.push_str(&serde_json::to_string(&event).unwrap());
        lines.push('\n');
    };
    push(ev(EventKind::Prompt, None));
    push(ev(EventKind::ToolStarted, Some("orphan")));
    for _ in 0..2_050 {
        push(ev(EventKind::AssistantChunk, None));
    }
    push(ev(EventKind::ToolFinished, Some("orphan")));
    std::fs::write(events_dir.join("000000.jsonl"), lines).unwrap();
    let before = seq;
    let log = EventLog::open(&events_dir).await.unwrap();
    let got = log.page_to_turn_start(before).await.unwrap();
    assert_eq!(got.len(), 2_000);
    assert_eq!(got.first().unwrap().seq, before - 2_000);
    assert_eq!(got.last().unwrap().seq, before - 1);
}
