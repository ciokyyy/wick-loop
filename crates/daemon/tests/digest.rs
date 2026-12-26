#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;
use store::sessions::ReviewerAssignment;
use store::{ArchivalConfig, ArchivalSweeper, DataRoot, EventLog, SessionMeta, SessionsStore};
use wick_core::events::{EventKind, SessionEvent};
use wick_daemon::digest::{digest, write, DigestArgs, Roots};

const DAY_MS: u64 = 24 * 60 * 60 * 1000;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64
}

fn meta(id: &str, updated: u64, parent: Option<&str>) -> SessionMeta {
    SessionMeta {
        id: id.to_string(),
        project_id: "p1".to_string(),
        title: format!("title {id}"),
        model: "model-x".to_string(),
        created_at: updated - 1000,
        updated_at: updated,
        reviewer: parent.map(|parent_id| ReviewerAssignment {
            parent_id: parent_id.to_string(),
            role: "worker".to_string(),
            ticket_path: String::new(),
            starting_point: String::new(),
            tier: None,
            persona: None,
        }),
        ..SessionMeta::default()
    }
}

async fn append(root: &DataRoot, id: &str, events: Vec<(EventKind, serde_json::Value)>) {
    let log = EventLog::open(root.session_events_dir(id)).await.unwrap();
    for (seq, (kind, data)) in events.into_iter().enumerate() {
        log.append(SessionEvent::new(id, seq as u64, kind, data))
            .await
            .unwrap();
    }
}

fn write_skill(dir: &std::path::Path, name: &str, origin: &str) {
    let folder = dir.join(name);
    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join("SKILL.md"),
        format!(
            "---\nname: {name}\ndescription: a skill\nmetadata:\n  origin: {origin}\n---\n# {name}\n"
        ),
    )
    .unwrap();
}

#[tokio::test]
async fn a_digest_reports_facts_skills_and_redacts_secrets() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    fs::create_dir_all(&data).unwrap();
    let project = tmp.path().join("proj");
    fs::create_dir_all(&project).unwrap();
    let global = tmp.path().join("global");
    write_skill(&global, "alpha", "agent");
    write_skill(&project.join(".agents/skills"), "beta", "agent");
    fs::write(
        global.join("skill-modules.json"),
        json!({"media": {"about": "audio", "skills": ["alpha"]}}).to_string(),
    )
    .unwrap();
    fs::write(
        data.join("projects.json"),
        json!([{"id": "p1", "name": "P", "root": project}]).to_string(),
    )
    .unwrap();

    let now = now_ms();
    let root = DataRoot::new(data.clone());
    let sessions = SessionsStore::load(root.clone()).await.unwrap();
    sessions
        .insert(meta("ses_live", now - 2000, None))
        .await
        .unwrap();
    sessions
        .insert(meta("ses_archived", now - 4 * DAY_MS, None))
        .await
        .unwrap();
    sessions
        .insert(meta("ses_child", now - 1000, Some("ses_live")))
        .await
        .unwrap();

    append(
        &root,
        "ses_live",
        vec![
            (
                EventKind::Prompt,
                json!({"text": "make it faster, token abcdefghij1234567890"}),
            ),
            (EventKind::SteerDelivered, json!({"text": "focus on tests"})),
            (
                EventKind::ToolStarted,
                json!({"id": "t1", "name": "bash", "input": {"command": "cargo test"}}),
            ),
            (
                EventKind::ToolFinished,
                json!({"id": "t1", "output": "tests pass\nexit code: 0\n"}),
            ),
            (
                EventKind::ToolStarted,
                json!({"id": "t2", "name": "bash", "input": {"command": "false"}}),
            ),
            (
                EventKind::ToolFinished,
                json!({"id": "t2", "output": "error: boom\nexit code: 1\n"}),
            ),
            (
                EventKind::Usage,
                json!({"inputTokens": 100, "outputTokens": 50, "cachedTokens": 10, "cacheCreationTokens": 5}),
            ),
            (EventKind::Compression, json!({"start": 1, "end": 2})),
            (EventKind::Error, json!({"message": "upstream 500"})),
        ],
    )
    .await;
    append(
        &root,
        "ses_archived",
        vec![(EventKind::Prompt, json!({"text": "old work"}))],
    )
    .await;
    append(
        &root,
        "ses_child",
        vec![(EventKind::Prompt, json!({"text": "subagent work"}))],
    )
    .await;

    let sweeper = ArchivalSweeper::new(root.clone(), sessions.clone(), ArchivalConfig::default());
    let report = sweeper.sweep_at(now).await.unwrap();
    assert_eq!(report.archived, vec!["ses_archived".to_string()]);

    fs::write(
        root.session_dir("ses_live").join("skill-catalog.md"),
        "- alpha: a skill\n- media (1 skills): audio. Use skill_search \"media\" to list.\n",
    )
    .unwrap();
    let now_secs = (now - 3000) / 1000;
    let old_secs = (now - 8 * DAY_MS) / 1000;
    fs::write(
        global.join(".usage.jsonl"),
        format!(
            "{{\"time\":{old_secs},\"name\":\"alpha\",\"op\":\"create\",\"result\":\"ok\"}}\n{{\"time\":{now_secs},\"name\":\"alpha\",\"op\":\"view\",\"result\":\"ok\"}}\n"
        ),
    )
    .unwrap();

    let env_file = tmp.path().join("env");
    fs::write(&env_file, "OTHER_TOKEN=abcdefghij1234567890\n").unwrap();
    let roots = Roots {
        data_root: data.clone(),
        global: global.clone(),
        env_file: Some(env_file),
    };
    let since = now - 10 * DAY_MS;
    let report = digest(
        &roots,
        &DigestArgs {
            since: Some(since),
            limit: None,
            session: None,
            out: None,
        },
    )
    .unwrap();
    assert_eq!(
        report.line,
        format!(
            "data-root: {} window: since={since} through={} shown 2 of 2",
            data.display(),
            now - 2000
        )
    );
    assert_eq!(report.sessions.len(), 2);
    assert_eq!(report.sessions[0].0, "ses_archived");
    assert!(report.sessions[0].1.contains("old work"));

    let live = &report.sessions[1].1;
    assert!(live.contains("title ses_live"), "{live}");
    assert!(live.contains(&project.display().to_string()), "{live}");
    assert!(live.contains("- prompt: make it faster, token [redacted]"));
    assert!(
        live.contains("3. `bash` in: {\"command\":\"cargo test\"} exit: 0"),
        "{live}"
    );
    assert!(
        live.contains("5. `bash` in: {\"command\":\"false\"} exit: 1 error: error: boom"),
        "{live}"
    );
    assert!(live.contains("## Subagent ses_child (worker)"));
    assert!(live.contains("subagent work"));
    assert!(live.contains("- calls: 1"));
    assert!(live.contains("- input tokens: 100"));
    assert!(live.contains("- events: 1"));
    assert!(live.contains("upstream 500"));
    assert!(live.contains("- steer: focus on tests"));

    let index = &report.index;
    assert!(index.contains("| alpha | agent | false |"), "{index}");
    assert!(index.contains("| 1 | 1 | 1 |"), "{index}");
    assert!(index.contains("Unattributed skill changes"));
    assert!(
        index.contains(&global.join("alpha").join("SKILL.md").display().to_string()),
        "{index}"
    );
    let empty = digest(
        &roots,
        &DigestArgs {
            since: Some(now + 10_000),
            limit: None,
            session: None,
            out: None,
        },
    )
    .unwrap();
    assert!(empty.line.contains("shown 0 of 0"), "{}", empty.line);
    assert!(
        empty.line.contains(&format!("through={}", now + 10_000)),
        "{}",
        empty.line
    );
    let one = digest(
        &roots,
        &DigestArgs {
            since: None,
            limit: Some(1),
            session: Some("ses_archived".to_string()),
            out: None,
        },
    )
    .unwrap();
    assert!(one.line.contains("shown 1 of 1"), "{}", one.line);

    let out = tmp.path().join("out");
    write(
        &roots,
        DigestArgs {
            since: Some(since),
            limit: Some(1),
            session: None,
            out: Some(out.clone()),
        },
    )
    .unwrap();
    assert!(out.join("index.md").is_file());
    assert!(out.join("ses_archived.md").is_file());
    assert_eq!(fs::read_dir(&out).unwrap().count(), 2);
}

fn meta_model(id: &str, updated: u64, parent: Option<&str>, model: &str) -> SessionMeta {
    let mut meta = meta(id, updated, parent);
    meta.model = model.to_string();
    meta
}

fn catalogue_entry(id: &str, cost: Option<serde_json::Value>) -> serde_json::Value {
    let mut entry = json!({
        "id": id,
        "provider": "test",
        "label": id,
        "kind": "chat",
        "efforts": [],
        "image_input": false,
        "context_window": 100000,
        "source": "test",
        "stale": false,
        "updated_at": 1
    });
    if let Some(cost) = cost {
        entry["cost"] = cost;
    }
    entry
}

#[tokio::test]
async fn dedupes_repeated_tool_starts_and_totals_cost_shares_and_nested_calls() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    fs::create_dir_all(&data).unwrap();
    let project = tmp.path().join("proj");
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(data.join("models")).unwrap();
    let priced =
        json!({"inputPerM": 1.0, "outputPerM": 1.0, "cacheReadPerM": 0.0, "cacheWritePerM": 0.0});
    fs::write(
        data.join("models").join("catalogue.json"),
        json!([
            catalogue_entry("priced-model", Some(priced)),
            catalogue_entry("free-model", None)
        ])
        .to_string(),
    )
    .unwrap();
    fs::write(
        data.join("projects.json"),
        json!([{"id": "p1", "name": "P", "root": project}]).to_string(),
    )
    .unwrap();

    let now = now_ms();
    let root = DataRoot::new(data.clone());
    let sessions = SessionsStore::load(root.clone()).await.unwrap();
    sessions
        .insert(meta_model("ses_a", now - 2000, None, "priced-model"))
        .await
        .unwrap();
    sessions
        .insert(meta_model("ses_b", now - 3000, None, "free-model"))
        .await
        .unwrap();
    sessions
        .insert(meta_model(
            "ses_a_child",
            now - 1000,
            Some("ses_a"),
            "priced-model",
        ))
        .await
        .unwrap();
    sessions
        .insert(meta_model(
            "ses_a_grandchild",
            now - 500,
            Some("ses_a_child"),
            "free-model",
        ))
        .await
        .unwrap();

    append(
        &root,
        "ses_a",
        vec![
            (EventKind::Prompt, json!({"text": "work"})),
            (EventKind::ToolStarted, json!({"id": "t1", "name": "read", "input": {"path": "a.rs"}})),
            (EventKind::ToolStarted, json!({"id": "t1", "name": ""})),
            (EventKind::ToolStarted, json!({"id": "t2", "name": "", "input": {"command": "ls"}})),
            (EventKind::ToolStarted, json!({"id": "t2", "name": "bash"})),
            (EventKind::ToolStarted, json!({"id": "t3", "name": "edit", "input": {"path": "b.rs"}})),
            (EventKind::ToolFinished, json!({"id": "t1", "output": "ok\nexit code: 0\n"})),
            (EventKind::ToolFinished, json!({"id": "t2", "output": "ok\nexit code: 0\n"})),
            (
                EventKind::Usage,
                json!({"inputTokens": 1000, "outputTokens": 200, "cachedTokens": 400, "cacheCreationTokens": 100, "durationMs": 1500,
                    "breakdown": {"system": 100, "toolDefinitions": 50, "toolCalls": 100, "toolResults": 400, "compression": 200, "conversation": 100, "images": 50, "estimatedTokens": 1000}}),
            ),
            (
                EventKind::Usage,
                json!({"inputTokens": 500, "outputTokens": 100, "cachedTokens": 100, "cacheCreationTokens": 0,
                    "breakdown": {"system": 100, "toolDefinitions": 50, "toolCalls": 50, "toolResults": 100, "compression": 0, "conversation": 100, "images": 0, "estimatedTokens": 400}}),
            ),
        ],
    )
    .await;
    append(
        &root,
        "ses_a_child",
        vec![(
            EventKind::Usage,
            json!({"inputTokens": 200, "outputTokens": 60, "cachedTokens": 0, "cacheCreationTokens": 0, "durationMs": 500,
                "breakdown": {"system": 50, "toolDefinitions": 25, "toolCalls": 0, "toolResults": 25, "compression": 0, "conversation": 0, "images": 0, "estimatedTokens": 100}}),
        )],
    )
    .await;
    append(
        &root,
        "ses_b",
        vec![
            (EventKind::ToolStarted, json!({"id": "t9", "name": "mcp__wick__grep", "input": {"q": "x"}})),
            (EventKind::ToolFinished, json!({"id": "t9", "output": "ok\nexit code: 0\n"})),
            (
                EventKind::Usage,
                json!({"inputTokens": 100, "outputTokens": 10, "cachedTokens": 0, "cacheCreationTokens": 0, "durationMs": 100}),
            ),
        ],
    )
    .await;
    append(
        &root,
        "ses_a_grandchild",
        vec![(
            EventKind::Usage,
            json!({"inputTokens": 100, "outputTokens": 10, "cachedTokens": 0, "cacheCreationTokens": 0, "durationMs": 50,
                "breakdown": {"system": 10, "toolDefinitions": 10, "toolCalls": 10, "toolResults": 10, "compression": 0, "conversation": 10, "images": 0, "estimatedTokens": 50}}),
        )],
    )
    .await;
    let exec_dir = root.session_dir("ses_a").join("exec");
    fs::create_dir_all(&exec_dir).unwrap();
    fs::write(
        exec_dir.join("1.children.json"),
        r#"[{"name":"mcp__wick__grep","target":"x","ms":5,"status":"completed"},{"name":"grep","target":"y","ms":3,"status":"completed"},{"name":"find","target":"z","ms":1,"status":"error"}]"#,
    )
    .unwrap();

    let roots = Roots {
        data_root: data.clone(),
        global: tmp.path().join("global"),
        env_file: None,
    };
    let report = digest(
        &roots,
        &DigestArgs {
            since: None,
            limit: None,
            session: None,
            out: None,
        },
    )
    .unwrap();
    assert_eq!(report.sessions.len(), 2);
    assert_eq!(report.sessions[0].0, "ses_b");
    let b = &report.sessions[0].1;
    assert!(b.contains("- cost: unpriced"), "{b}");
    assert!(
        b.contains("- model time: 100 ms (1 of 1 requests timed)"),
        "{b}"
    );

    let a = &report.sessions[1].1;
    assert!(
        a.contains("2. `read` in: {\"path\":\"a.rs\"} exit: 0"),
        "{a}"
    );
    assert!(
        a.contains("4. `bash` in: {\"command\":\"ls\"} exit: 0"),
        "{a}"
    );
    assert!(a.contains("6. `edit` in: {\"path\":\"b.rs\"}"), "{a}");
    assert_eq!(a.matches(" in: {").count(), 3, "{a}");
    assert!(
        a.contains("- model time: 1500 ms (1 of 2 requests timed)"),
        "{a}"
    );
    assert!(
        a.contains("- cost: $0.0012 at the Session's current model"),
        "{a}"
    );
    assert!(
        a.contains("- first-request floor: 150 tokens (system + tool definitions)"),
        "{a}"
    );
    assert!(a.contains("toolResults 35.7%"), "{a}");
    assert!(a.contains("compression 14.3%"), "{a}");
    assert!(a.contains("system 14.3%"), "{a}");
    assert!(a.contains("toolDefinitions 7.1%"), "{a}");
    assert!(!a.contains("toolResults: 500"), "{a}");
    assert!(a.contains("## Subagent ses_a_child (worker)"), "{a}");
    assert!(
        a.contains("- model time: 500 ms (1 of 1 requests timed)"),
        "{a}"
    );
    assert!(
        a.contains("- cost: $0.0003 at the Session's current model"),
        "{a}"
    );

    let index = &report.index;
    let totals_at = index.find("## Totals").unwrap_or(usize::MAX);
    let skills_at = index.find("## Skill stats").unwrap_or(usize::MAX);
    assert!(totals_at < skills_at, "{index}");
    assert!(index.contains("- uncached input tokens: 1300"), "{index}");
    assert!(index.contains("- cached input tokens: 500"), "{index}");
    assert!(index.contains("- cache creation tokens: 100"), "{index}");
    assert!(index.contains("- output tokens: 380"), "{index}");
    assert!(
        index.contains("- model time: 2150 ms (4 of 5 requests timed)"),
        "{index}"
    );
    assert!(index.contains("- cost: $0.0015"), "{index}");
    assert!(index.contains("- unpriced sessions: 2"), "{index}");
    assert!(index.contains("toolResults 34.5%"), "{index}");
    assert!(index.contains("- read: 1"), "{index}");
    assert!(index.contains("- bash: 1"), "{index}");
    assert!(index.contains("- grep: 3"), "{index}");
    assert!(!index.contains("mcp__"), "{index}");
    assert!(index.contains("- find: 1"), "{index}");
    let never = index
        .lines()
        .find(|line| line.contains("never called:"))
        .unwrap_or("");
    assert!(never.contains("execute"), "{index}");
    assert!(never.contains("edit"), "{never}");
    assert!(!never.contains("read"), "{never}");
}

#[tokio::test]
async fn a_request_without_duration_ms_is_not_timed() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    fs::create_dir_all(&data).unwrap();
    let now = now_ms();
    let root = DataRoot::new(data.clone());
    let sessions = SessionsStore::load(root.clone()).await.unwrap();
    sessions
        .insert(meta("ses_solo", now - 1000, None))
        .await
        .unwrap();
    append(
        &root,
        "ses_solo",
        vec![(
            EventKind::Usage,
            json!({"inputTokens": 10, "outputTokens": 1, "cachedTokens": 0, "cacheCreationTokens": 0}),
        )],
    )
    .await;
    let roots = Roots {
        data_root: data.clone(),
        global: tmp.path().join("global"),
        env_file: None,
    };
    let report = digest(
        &roots,
        &DigestArgs {
            since: None,
            limit: None,
            session: None,
            out: None,
        },
    )
    .unwrap();
    let body = &report.sessions[0].1;
    assert!(
        body.contains("- model time: 0 ms (0 of 1 requests timed)"),
        "{body}"
    );
    assert!(body.contains("- cost: unpriced"), "{body}");
    assert!(
        report.index.contains("- unpriced sessions: 1"),
        "{}",
        report.index
    );
}

#[tokio::test]
async fn digest_does_not_read_event_files_outside_the_limit() {
    use std::sync::mpsc;
    use std::time::Duration;

    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let project = tmp.path().join("proj");
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&data).unwrap();
    fs::write(
        data.join("projects.json"),
        json!([{"id": "p1", "name": "P", "root": project}]).to_string(),
    )
    .unwrap();
    let global = tmp.path().join("global");
    fs::create_dir_all(&global).unwrap();
    let now = now_ms();
    let root = DataRoot::new(data.clone());
    let sessions = SessionsStore::load(root.clone()).await.unwrap();
    for (id, updated) in [
        ("ses_1", now - 4000),
        ("ses_2", now - 3000),
        ("ses_3", now - 2000),
        ("ses_fifo", now - 1000),
    ] {
        sessions.insert(meta(id, updated, None)).await.unwrap();
    }
    for id in ["ses_1", "ses_2", "ses_3"] {
        append(
            &root,
            id,
            vec![(EventKind::Prompt, json!({"text": "work"}))],
        )
        .await;
    }
    let fifo_dir = root.session_events_dir("ses_fifo");
    fs::create_dir_all(&fifo_dir).unwrap();
    let fifo = fifo_dir.join("000000.jsonl");
    let made = std::process::Command::new("mkfifo")
        .arg(&fifo)
        .status()
        .unwrap();
    assert!(made.success(), "mkfifo failed");

    let (tx, rx) = mpsc::channel();
    let thread_roots = Roots {
        data_root: data.clone(),
        global: global.clone(),
        env_file: None,
    };
    std::thread::spawn(move || {
        let _ = tx.send(
            digest(
                &thread_roots,
                &DigestArgs {
                    since: None,
                    limit: Some(2),
                    session: None,
                    out: None,
                },
            )
            .map(|report| {
                (
                    report.line,
                    report
                        .sessions
                        .into_iter()
                        .map(|(id, _)| id)
                        .collect::<Vec<_>>(),
                )
            }),
        );
    });
    let (line, ids) = rx
        .recv_timeout(Duration::from_secs(15))
        .expect("digest did not return: it reads event files outside the limit")
        .unwrap();
    assert!(line.contains("shown 2 of 3"), "{line}");
    assert_eq!(ids, vec!["ses_1".to_string(), "ses_2".to_string()]);
}
