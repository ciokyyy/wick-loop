# AGENTS.md — crates/store

## Reviewer subagents

`sessions::ReviewerAssignment` is optional Session metadata: parent, role, current ticket path (`#[serde(default)]`) and captured starting point (`#[serde(default)]`). It persists subagent identity across reports, ticket changes and restarts; older Session files remain readable without it.


## Purpose

Filesystem persistence and storage layer:
- `DataRoot`: manages layout `<data_root>/projects.json`, `<data_root>/archive.db`, `<data_root>/models/catalogue.json`, and `<data_root>/sessions/<id>/{meta.json (carries `resumeToken`), events/NNNNNN.jsonl, events/index.json, splices.jsonl, images/, spill/, exec/}`
- `ProjectsStore`: atomic JSON store for Projects (`{id, name, root, tools: [{name, url, enabled, kind}]}`). `insert` and `update` validate tools (at most 128, `valid_tool_name` names, a `builtin` kind only for a toggleable built-in with an empty url, unique, empty or http(s) url) and answer `ProjectStoreError::Invalid`; `update` treats `None` as keep and `Some(vec![])` as clear. `ProjectTool`, `ProjectToolKind` and `ToolPolicy` live in `wick_core::tool_policy` and are re-exported here; `Project::policy()` is the one derivation of a Project's gate, and `enabled_tools` lists its enabled `mcp` names. `SessionLaunch` feeds the policy to both the harness wiring and the Toolbox.
- `SessionsStore`: atomic metadata store for Sessions (`{id, project_id, title, model, promptHashes, lastUsedAt, archivedAt, restoredAt, state, ...}`)
- `EventLog`: segmented append-only log with a sidecar segment/turn index, bounded live ring and tail reads. `session_event_lines(root, session_id)` returns every event line of one Session from the live `events/*.jsonl` files in name order, or from `archive.db` (then a legacy `events.zstd`) when the live files hold nothing; `crates/api` status and the digest read through it, so both see an archived Session the same way; `session_has_event_lines(root, db, session_id)` answers the same question from metadata only (live file present and non-empty, else `ArchiveDb::has_event_file`, else legacy file), so callers can filter before loading lines; scans open the db via `ArchiveDb::open_readonly`.
- `EventCoalescer` and `CoalescedWriter`: assistant-text buffer and one-event writes
- `ArchivalSweeper`: active -> archived -> restored lifecycle over `ArchiveDb`, the one SQLite file `<data_root>/archive.db` (`DataRoot::archive_db_file`) with `search` and `tool_stats` for retros
- `ProjectKind` (`project` default, `app`) and `Project.app_plugin_id`/`removed` mark App Projects (id `app_<plugin>`). `list_projects` is the user's list, `list_apps` the live Apps, `list_all` everything (skills, status); there is no bare `list`. `upsert_app` reuses the Project on reinstall, keeping Env and tool switches and adding only missing default tools. `DataRoot::app_dir` is `<data_root>/apps/<id>`.
- `PluginSecretsStore`: `<config root>/plugin-secrets.json`, `plugin_id -> NAME -> value`, written atomically with 0600; `names` never returns values. `SessionsStore::archive_project_sessions` and `ArchivalSweeper::archive_session_ids` archive every Session of a Project at once.
- `tool_keys`: the JSON file Settings writes tool keys into (`{ "BRAVE_API_KEY": "…" }`); `NAMES`/`variable` map the three Settings names to their stored names, `set` stores or removes one key, files are written atomically with 0600 because they hold keys.

## Event log

Segments rotate at 4 MiB. `events/index.json` records each segment (including `firstSeq`) and each Prompt
turn's segment plus byte offset; append rewrites it only on rotation or a turn
start. `open` reads the sidecar and the last segment, never older events. `tail`
reads newest segments until the window of N blocks is filled (`blocks.rs`: a chunk run, a whole tool call, or a prompt/notice/error is one block; a window never cuts a tool from its start). `page(before, blocks)` skips segments whose `firstSeq >= before`, and `page_to_turn_start(before)` walks backwards across segments until the enclosing `Prompt` (stopping at `Prompt` and capping at `MAX_TURN_EVENTS = 2_000` without pulling open tools past either bound). `latest(kind)` returns the newest event of one kind (ring first, then segments newest-first), for the open snapshot. `kind_tail(kind, n)` returns the newest n events of one kind, oldest first, stopping once n are found (the usage route). The in-memory ring keeps the
last 200 events; replay of anything older reads files. `SessionsStore::load` and
`list` read only `meta.json`.

## Archival

`ArchivalConfig` defaults to a 1-hour sweep, 12 idle hours before archiving and a
24-hour restore grace. `sweep_at` copies `events/*`, `splices.jsonl` and `spill/**`
into `archive.db` (`archive_db.rs`: zstd level 7 blobs deduplicated by sha256, a
`file` manifest per Session, one `evt` row per event except chunks, FTS5 `evt_fts`),
reads each file back, and only then removes the hot files, `events/`, `exec/` and
`seen/`. A restore writes the files back, keeps the database copy and records
`restoredAt` and `restoredSeq`. The next sweep after the grace either drops the
file copies of a resumed Session (event rows stay) or removes the hot copy of a viewed
one. An archived Session's leftover hot `spill/` or `splices.jsonl` moves in at the next
sweep. A pre-database `events.zstd` is imported once and deleted. `EventLog::with_index`
mirrors every append into the database, best effort. Blocking SQLite and file work runs
on `spawn_blocking`.

## Generated titles

`SessionsStore::set_generated_title` holds the metadata lock through atomic persistence and commits only when the current title is empty or `New Session`. Missing or manually renamed Sessions return `None`. `save` serializes writes and preserves an existing title when stale metadata still has a default title; explicit title resets use `update_title`.
