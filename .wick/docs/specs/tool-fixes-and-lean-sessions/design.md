# Tool fixes from the retro, lean Session dirs, removal of the codebase-memory MCP

Status: In review (user pre-approved scope on 2026-11-29: "accept all recommended but follow the whole ember flow skills until done"). Decisions: [decisions.md](decisions.md) D1 to D13 (answers to [questions.md](questions.md) Q1 to Q6 are all the recommended picks). Audit: [audit/resolution.md](audit/resolution.md).

## Overview
One spec, four groups of work, built in four phases (see Phases) so each group lands and rolls back on its own. (1) `edit` and `result` waste fewer model rounds: a stale tag applies when the anchors are unchanged, parse errors name the op, `PUT N.=$:` works, `result` says a report is pending. (2) A steer interrupts a `sleep`-only `bash`. (3) Archived Sessions stop holding about 1.6 GB (measured sum of five parts) next to their `events.zstd`: a second archive `session.zstd`, `seen/` deleted, a live cap on `seen/`, a trim of old background logs, and a `du` command. (4) The codebase-memory MCP (`graph.*`) is removed; `find` becomes local only.

## The problem
- `edit`: 71 of 879 calls failed (8.1%); failed patches were 16% of all edit input characters (1.03M characters, 9 Sessions in the retro window); 6 stale-tag failures were followed by a second failure (`no recorded view`) because the error shows lines the store did not record. Parse errors drop every op and name no op.
- `result` on a persistent reviewer returns old reports next to the new one, so a model reads "still running" as "poll again": 118 polling rounds, 10.3M input tokens.
- A steer that arrives while `bash sleep 90` runs waits for it (observed 77 s).
- 582 archived Sessions hold about 1.6 GB (1,609 MB; the whole archived total is 1.8 GB with `events.zstd`) outside `events.zstd`: `seen/` 784 MB, `spill/` 687 MB, `agent-work/` 96 MB, `splices.jsonl` 31 MB, `steer_queue.json` 11 MB. The sweep archives `events/` only and deletes `exec/`.
- `graph.*`: a child process, 237 MB of index in `~/.config/emberloop-rs/code-index`, and plumbing in the files listed in Target files #14, for a feature called in 1 of 318 scanned Sessions.

## Definitions
- **Tag**: the four-hex digits in `[path#TAG]`, a content hash of the file as the tool last showed it. **Recorded view**: the `Snapshot` (`tag`, `hash`, `lines`, `content_lines`) in `seen/state.json`. **Anchor**: a line number the patch relies on: the whole replaced or deleted range of `PUT N.=M` and `CUT`, line N of `PUT <N` and `PUT >N`; `PUT >$` and appends have none (`op_anchors`, `edit.rs:518`). A **stale** tag names a hash that differs from the file on disk.
- **Steer**: a message queued for the model, delivered on its next request; states `Pending` (queued), `Held`, `InFlight`, `Delivered` (`crates/core/src/steer.rs:30`). **`session_url`**: `http://<daemon>/api/sessions/<id>`, the base the tools process uses to call the daemon.
- **Hot**: a file in the Session dir while the Session is Active or Restored. **Cold**: inside `events.zstd` or `session.zstd`. **Live Session**: not Archived.

## Goals
1. A stale-tag `edit` applies when every anchored line is identical in the recorded view and on disk (after the existing rebase, or by line number when the line count is equal), and replies with the new tag.
2. When a stale-tag `edit` cannot apply, the error shows the changed hunk (capped) and 3 lines around each anchor (capped), and records every anchor line of the patch plus every line it printed, so a retry with the error's tag passes the anchor check.
3. A parse error names the op text (`PUT 59.=63:`) and the 1-based line of the input string.
4. `PUT N.=$:` means line N through the last line.
5. `result` for a Session whose run is pending returns `pending: true`, no reports, and a note to end the turn.
6. A steer that is pending interrupts a foreground `bash` whose command is only `sleep` or `wait` within about 1 s, and the result says so.
7. The archive sweep writes `session.zstd` (`spill/`, `splices.jsonl`, `ctx.jsonl`, `nudge.json`, `steer_queue.json`, `agent-work/`, `digest/`), deletes the hot copies, `seen/` and `exec/`, and migrates the 582 already archived Sessions. Restore unpacks it. Sessions with no `session.zstd` still work.
8. A live Session keeps at most 4 MiB of `content_lines` in `seen/state.json`, except the newest snapshot of each path.
9. A live-Session sweep removes finished `bg_*` files and `mcp_outputs/*` older than 14 days.
10. `emberloop-daemon --data-root P du` prints per-part sizes, live against archived.
11. `graph.*`, `graph.rs`, `codegraph.rs`, the binary-checker row, the `project` injection, `call_within`, the cooldown and every doc mention are gone; `find` `architecture` and `trace` are local; `direction` and `depth` stay accepted and the reply says they are ignored.
12. The daemon logs the path of `<config root>/code-index` at startup while it exists.

## Non-goals
As in [decisions.md](decisions.md) (the authority): no replacement graph; the MCP bridge stays; `agy-acp/`, `claude-homes/`, `releases/`, `pi/` stay; `events.zstd` and `meta.json` stay; no auto-delete of `code-index/`.

## Open questions
None.

## Critical user journeys
1. A model edits a file after another tool changed lines far from its anchors, using an old tag. The edit applies and the reply carries the new tag and the note `tag #X was stale; rebased N ops` (rebase path) or `tag #X was stale; every anchored line is unchanged, applied` (positional path).
2. A model edits with an old tag where an anchored line changed. The error shows `changed lines 40-44` and lines around the anchors. The model copies the tag from the error and re-sends the same patch; it applies.
3. A model sends `PUT 59.=63:` with no `+` lines on line 14 of its input. The error is `patch line 14: PUT 59.=63: needs at least one body line starting with '+'`.
4. A model spawns two reviewers with `batch`, then calls `result`. It gets `pending: true` and the note, ends the turn and the batch notice wakes it.
5. A model runs `sleep 90; echo waited` and a reviewer report lands at second 20. The call returns at second 21 with `interrupted by a pending steer after 21s` and the steer follows in the next request.
6. The daemon starts. The sweep migrates an archived Session: `session.zstd` appears, `spill/`, `seen/` and `exec/` vanish, `events.zstd` is untouched. The user opens that Session; the prompt restores both archives; once `restore_keep_hours` (24, `ArchivalConfig`) passes without a new event the sweep deletes the hot copies again, as it does for `events/` today.
7. The user runs `emberloop-daemon --data-root P du` and sees per-part bytes and counts, live and archived, before and after.
8. The daemon starts on a machine that has `code-index/`; the log says the index is safe to delete. A `find` with `architecture` lists the Project's files and never connects to a child process.

## Technical plan

### 1. edit (D1 to D3), `crates/tools/src/edit.rs`
- Parse: add `PUT\s+(\d+)\.=\$:` to the op regexes; it builds `Replace` with `end = LAST` (`u32::MAX`). `prepare` resolves `LAST` right after reading: to the file's line count, or to the old snapshot's `content_lines.len()` when the tag is stale and the old view has content (so the rebase sees the numbering the model saw; with no old content it falls back to the file). N beyond the last line is the existing out-of-range error; an empty file refuses; `CUT N.=$` is not accepted (spell `CUT N.=M`). `op_anchors` and `rebase_ops` see only the resolved value.
- Parse errors: `parse_ops` tracks the 1-based line of each line of the input string and the op's trimmed text. Every `parse_op`, `validate_body` and `unexpected line` error is prefixed `patch line N: <op text>:` (op text form `PUT 59.=63:`). `named` still prefixes the path. A parse error still writes nothing.
- Stale tag: `prepare` keeps `rebase_ops`. When the rebase returns `None`, `positional_apply` runs: the old snapshot has content, its line count equals the file's, and every anchored line (`op_anchors`) is equal line by line. Then the ops apply unchanged. `rebase_ops` already covers a shifted change; `positional_apply` covers an unrelated change that kept the line count.
- Stale error: `stale_tag_error` prints (a) the changed hunk when the old content exists: prefix/suffix diff of old against new, at most 40 new lines; (b) 3 lines before and after every anchor, at most 60 lines in all. It always records every anchor line (the patch bounds them) plus every printed line (`record_with_content` under the actual hash; `content_lines` is the whole current file as now). Anchor lines have priority over the line caps. Unseen anchors in errors collapse into ranges. A `bash` view has no content, so only (b) prints. A `grep` view does record content. The `Use #{actual} in the header.` sentence stays. A patch wider than the 128 KiB retry cap (`failedcalls.rs`) cannot be retried with `retry_call`; it needs a fresh `read`.
- Not changed: tag algorithm, `check_seen` text, retry wiring.

### 2. result (D4), `crates/api/src/supervision/mod.rs`, `crates/prompts/prompts/tool.result.md`
`handle_result` reads the supervisor's `submits` map (`state.supervisor.state.lock().await.submits`, inserted by `begin_turn` on every spawn, steer and review). The child is **pending** when `submits` holds it and the guard's `submitted` flag is false, or when `is_turn_active()` is true for the child's own queue. A pending child gets `{"id","active":true,"pending":true,"reports":[],"note":"the report arrives as a steer; end your turn; do not sleep or poll"}`. Otherwise the reply is as today, `active` unchanged. The guard is removed when a run goes terminal (exhausted fallback ladder, cancel, submit); the queued error report of an exhausted run is then returned. A daemon restart mid-run drops the in-memory guard: `result` answers like today, one extra poll (accepted).

### 3. steer during bash (D5), `crates/core/src/steer.rs`, `crates/api/src/routes.rs`, `crates/tools/src/bash.rs`, `crates/tools/src/subagents.rs`, `crates/tools/src/lib.rs`
- Reuse `SteerQueue::pending_len()` (`steer.rs:555`, counts `Pending` only).
- `GET {session_url}/steer/pending` answers `{"pending":N}` beside `POST /steer` in `routes.rs`. It is left out of OpenAPI on purpose, like `/history` (`routes.rs:1814`): no `#[utoipa::path]`, the 47-path test stays, `openapi.json` and `web/src/lib/api/schema.d.ts` do not change.
- `Toolbox::session_url()` accessor (`lib.rs`); `subagents::get_session` GET helper with a 2 s timeout beside `post_session`; `bash.rs` calls both.
- `bash::run` classifies the original `args.command` (before `rtk_rewrite`): trimmed, matches `^(sleep [0-9]+(\.[0-9]+)?[smhd]?|wait( [0-9]+| %[0-9]+)?)(\s*(;|&&)\s*echo[^;&|]*)?$`. Only then `foreground` selects over `child.wait()`, the timeout and a 1 s ticker that calls the route; `pending > 0` runs `kill_group`, collects stdout, and returns `interrupted by a pending steer after {n}s (process group killed)\n` + stdout + `the steer arrives with your next turn\n`. A failed GET keeps waiting. No session URL, no ticker. Residual: `sleep 90 && rg foo`, `background wait` and `execute` timeouts still hold a steer for the whole wait.
- The steer stays `Pending`; `inject_steer` delivers it on the next request as today.

### 4. Session archive (D6 to D10, D13), `crates/store`
Parts table: `archive.rs` holds `pub PARTS: [(name, kind, Fate)]` (re-exported from `crates/store/src/lib.rs`), `Fate = Events | Bundle | Delete | Keep`. A part not in the table is never deleted or packed and `du` reports it as `other`. The names come from writers in the code or from disk: `shots/` and `review.jsonl` are on disk only (1 and 168 Sessions) and are kept.

| part | fate |
| --- | --- |
| `events/` | Events (`events.zstd`, ELOG1, as today) |
| `exec/`, `seen/` | Delete |
| `spill/`, `splices.jsonl`, `ctx.jsonl`, `nudge.json`, `steer_queue.json`, `agent-work/`, `digest/` | Bundle |
| `meta.json`, `skill-catalog.md`, `events.zstd`, `session.zstd`, `todos.json`, `notices.jsonl`, `build.json`, `scripts/`, `execute_store.json`, `images/`, `shots/`, `review.jsonl` | Keep |

What each fate means per phase:

| phase | Events | Bundle | Delete | Keep |
| --- | --- | --- | --- | --- |
| `sweep_active` (archive) | compress to `events.zstd`, then remove | pack into `session.zstd`, then remove | remove | stay |
| `sweep_archived` (legacy migration) | nothing | pack if hot and `session.zstd` absent, then remove | remove | stay |
| `restore_at` | unpack | unpack; hot copies are removed first (bundle wins) | nothing | stay |
| `sweep_restored`, only viewed | remove hot `events/` as today | remove hot copies | remove | stay |
| `sweep_restored`, new event | keep hot; remove `events.zstd` and `session.zstd` on resume | same | nothing | stay |
| `du` | sum | sum | sum | sum |

- Bundle format `SPILL1`: payload `u32 count (max 100_000)`, per entry `u32 path_len`, relative path with `/`, `u8 kind` (0 file, 1 symlink with the target as data), `u64 data_len`, bytes. `safe_rel_path` rejects empty, over 1024 bytes, absolute, `\`, NUL, `.`/`..` components. `unpack_tree` writes `<path>.tmp.<pid>` then renames, creates symlinks last, and refuses a target whose existing ancestor is a symlink. Compressed with zstd level 9 in `spawn_blocking`. `DataRoot::session_bundle_file` names the file.
- Sweep order for one Session: write `session.zstd` (pack, verify by unpack-and-count, tmp, rename); archive events (unchanged code); then the **commit point**: both `events.zstd` and `session.zstd` are verified present. From that state, whatever hot parts remain (any crash state), the sweep deletes every hot Bundle part, `seen/` and `exec/`, and saves meta `Archived`. Each step is idempotent. `sweep_archived` also migrates legacy Archived Sessions: `events.zstd` present, `session.zstd` absent, a Bundle part present: bundle, then delete. A legacy Session with only `seen/` or `exec/` left has those deleted and no bundle. A Session whose Bundle parts exceed 512 MiB (largest today 73.6 MB) is skipped whole with one warning per sweep and nothing is deleted. Peak memory is about twice the bundle. The first sweep takes an estimated few minutes (about 1.6 GB at level 9, one Session at a time). Free space needed: the bundle and a tmp copy of one Session at a time.
- Restore: `restore_at` removes hot Bundle parts, unpacks `session.zstd` when present, then `events.zstd`. `sweep_restored` removes `session.zstd` on resume and deletes the unpacked parts again when the Session was only viewed (`restore_keep_hours`, as for events). `seen/` is not restored: a restored Session starts with an empty seen store and `edit` says `read first`.
- Readers of Bundle parts (the invariant: **the proxy and harness open a Session only after `AppState::restore_archived`**, called by `get_event_log` from the `prompt` and `steer` paths, `crates/api/src/state.rs:372-406`):

| reader | opens a Bundle part | after restore |
| --- | --- | --- |
| `proxy/history.rs` `History::open`, `proxy/splice.rs`, `CtxStore` | `splices.jsonl`, `ctx.jsonl`, `nudge.json`, `spill/` | yes |
| `daemon/launch.rs` harness `workdir` | `agent-work/` | yes |
| lazy steer queue (`runner.rs:205`, `turn.rs:159`, `steer.rs:704`) | `steer_queue.json` | absent means empty; a read never recreates it |
| `digest.rs`, `status.rs`, `api/files.rs`, `background.rs` polling | any | tolerate absence; `files.rs` answers 404 until restore |

- D8 in `seen.rs`: `Snapshot` gets `#[serde(default)] seq: u64` (monotonic, global max + 1 on record; legacy snapshots get `seq` from their version index at load). `persist` and `load` evict `content_lines` (not `lines`, tag or hash) oldest `(seq, path)` first until the sum of line bytes is at most 4 MiB. The newest snapshot of each path keeps its `content_lines` (the cap is soft past it). A tag whose content was evicted answers `tag #X: its text was evicted by the 4 MiB cap; read <path> again`.
- D9 in the live sweep: `bg_*.log`, `.json`, `.exit` files whose `.exit` exists and is older than 14 days (a log with no `.exit` is never trimmed), plus `mcp_outputs/*` older than 14 days. Never `spill/blocks/`, `spill/blocks-reset-*/`, `spill/failed_calls/`, or `spill/<handle>` overflow files.
- D10: `emberloop-daemon --data-root P du`. Rows come from the store (`dir_size` moves from `crates/api/src/status.rs:958` to `crates/store`, symlink-safe): header `part  live_bytes  live_n  archived_bytes  archived_n`; per Session part (first path component) over live and archived Sessions; archived columns are on-disk bytes (`session.zstd` is one row, no attribution inside it); `other` for unlisted names; sorted by bytes, top 15 rows plus a `total` row, then the top-level data-root directories.

### 5. Graph removal (D11, D12)
Per-file actions are in Target files #14. `find` `direction` and `depth` stay in the schema; when either is passed, the reply carries `direction/depth ignored: trace is local`. `binaries.rs` loses its CBM row and gets a private `default_bin_dirs`. `crates/daemon/src/lib.rs` calls `note_code_index(&config.config_root)` where `codegraph::ensure` was: info level, text `the retired code graph's index at <path> is safe to delete`, only while `<config_root>/code-index` is a directory.

## Alternatives considered
- Combined archive replacing `events.zstd` (rejected, D6): two readers depend on ELOG1.
- Packing `seen/` (rejected, D7): range encoding made it larger (36.9 to 39.7 MB).
- D13 parts table versus a per-writer cleanup list: the table gives sweep, restore and `du` one source; per-writer cleanup was the state that left 1.6 GB behind.
- A tar crate versus `SPILL1`: tar would add a dependency (`deny` and `machete` upkeep, symlink and path handling to audit) and decompress into memory the same way; `SPILL1` is about 90 lines reusing `take*` from ELOG1 and ships its own path validator. Pick `SPILL1`.
- Diff crate for the stale hunk: none in `Cargo.lock`; prefix/suffix diff is enough because `rebase_ops` already uses it.
- Timestamp filter for `result` (D4 text): no per-reviewer spawn timestamp exists, and the pending state is exact while a run is outstanding. Filtering `Delivered` reports would hide a report that `ember-audit` reads after a batch notice.
- Cancelling any `bash` on a steer: kills builds (Q2b). Refusing a `sleep`-only command in `intercept.rs` (a routing gate): needs no endpoint, but blocks the 5 s waits models use legitimately; the interrupt keeps them (Q2a).
- A `spill/index.json` that answers "trimmed 12 days ago" for a dead handle: one more file per Session; declined, the clean error is enough.

## Risks & Limits
- Any other read path that opens a Bundle part breaks on an archived Session. Mitigation: the reader table above, one restore call site, and a test that a `steer` on an archived Session restores first. `files.rs` answers 404 for bundled parts until restore (accepted).
- Security: `SPILL1` is a new parser of on-disk data. Mitigation: `safe_rel_path`, the 100_000 count cap, symlinks created last, refusal of a target under a symlinked ancestor, tests for each rejection. A restored symlink keeps its target as written (one Session has a venv with an absolute `python3` link).
- Migrating 582 Sessions takes CPU and memory: level 9, `spawn_blocking`, one Session at a time, 512 MiB skip with one warning per sweep.
- A user `graph` entry in `mcp.json` keeps working as a plain bridge server through `execute`; the `project` argument is no longer injected, so a model passes it itself.
- The 14-day trim may remove a log a `ctx:` handle names; the handle then fails with `unknown ctx handle` (accepted, a deviation from D9).
- A daemon restart mid-run drops the `result` pending guard (one extra poll).
- `code-index/` stays (237 MB); the log line appears in the daemon log.

## Phases
Each phase ends with `scripts/check` green and can ship alone.
- **P1 edit, result, steer** (Target files #1 to #9). No on-disk format change.
- **P2 seen cap, then archive** (#12 first, then #10, #11, #13). `seen/` deletion lands only after the cap. The `du` baseline is measured before the migration runs.
- **P3 graph removal** (#14). Deletions come last in the ticket so `find.rs` compiles at each step.
- **P4 docs** (#15, #16).

## Detailed implementation plan

### Target files

#### 1. `crates/tools/src/edit.rs` (Modify)
Scope: D1 to D3.
Changes: add the `LAST` end sentinel and its regex; prefix parse errors with patch line and op text; add `positional_apply` to `prepare`; change `stale_tag_error` to print the hunk and anchor context and record them; unit tests.

#### 2. `crates/tools/tests/tools.rs` (Modify)
Scope: pinned strings and new tests for edit and bash.
Changes: update `unexpected line` and `body line` asserts (`:748`, `:752`) to expect the `patch line` prefix; add tests for `N.=$` (N beyond the end, empty file, stale resolution), `positional_apply` reply text, error hunk plus retry with the error tag (the CUJ 2 retry applies), a wide patch recording every anchor, bash interrupt with a fake `/steer/pending` server.

#### 3. `crates/prompts/prompts/tool.edit.md`, `crates/prompts/src/tests.rs` (Modify)
Scope: document `PUT N.=$:` and the stale-tag retry rule in one line each; pin both lines with an assertion in `tests.rs`.

#### 4. `crates/api/src/supervision/mod.rs`, `crates/api/src/supervision/submit.rs` (Modify)
Scope: D4. Changes: `handle_result` pending branch with the predicate above; remove the guard when a run goes terminal.

#### 5. `crates/api/tests/subagents.rs`, `crates/api/tests/supervision.rs` (Modify)
Scope: tests: pending reply; reply after submit; reply after an exhausted run (queued error report returned, `pending` false); unchanged post-run reply.

#### 6. `crates/prompts/prompts/tool.result.md` (Modify)
Scope: say `pending: true` means end the turn.

#### 7. `crates/api/src/routes.rs` (Modify)
Scope: D5. Changes: `GET /api/sessions/{id}/steer/pending` calling `pending_len()`; test; no OpenAPI annotation, path count stays 47.

#### 8. `crates/tools/src/bash.rs`, `crates/tools/src/subagents.rs`, `crates/tools/src/lib.rs` (Modify)
Scope: D5. Changes: `Toolbox::session_url()`; `subagents::get_session` (2 s timeout); sleep-only classifier on the original command; select loop with the ticker; interrupt text.

#### 9. `crates/core/AGENTS.md`, `crates/api/AGENTS.md`, `crates/tools/AGENTS.md` (Modify)
Scope: the route, `result` pending, the bash interrupt (graph lines of `crates/tools/AGENTS.md` belong to #14).

#### 10. `crates/store/src/archive.rs`, `crates/store/src/data_root.rs`, `crates/store/src/lib.rs` (Modify)
Scope: D6, D7, D9, D13. Changes: `PARTS` table and re-export; `SPILL1` pack/unpack/`safe_rel_path`; commit-point sweep, restore and legacy migration; 14-day trim; `DataRoot::session_bundle_file`; `dir_size` moved here from `crates/api/src/status.rs`; `files.rs` 404 text names `session.zstd`.

#### 11. `crates/store/tests/archival.rs` (Modify)
Scope: tests: bundle round trip including a symlink; each `safe_rel_path` rejection; crash resume from each state (session.zstd only, both archives with hot parts, parts half deleted); legacy migration; legacy with only `seen/` left; a Session over 512 MiB skipped untouched; view-only restore deletes unpacked parts; a restored archived Session has no `steer_queue.json` after a read; `steer` on an archived Session restores first; trim predicate (with and without `.exit`, 13 and 15 days).

#### 12. `crates/tools/src/seen.rs` (Modify)
Scope: D8. Changes: `seq` field, eviction in `persist` and `load`, protected newest snapshot, evicted-tag error; tests for the cap, legacy `seq`, the protected snapshot and the error text.

#### 13. `crates/daemon/src/lib.rs`, `crates/daemon/src/main.rs`, `crates/daemon/src/du.rs`, `crates/daemon/tests/du.rs`, `crates/store/tests/du.rs` (Modify, Modify, Create, Create, Create)
Scope: D10, D12. Changes: `Command::Du` printing rows computed by the store; `note_code_index` in `lib.rs`; tests for row shape, sort, top 15, no symlink following, `other` row, and `note_code_index` (logs only while the dir exists).

#### 14. Graph removal (Delete and Modify)
Delete: `crates/tools/src/graph.rs`, `crates/daemon/src/codegraph.rs`, `crates/tools/examples/live_cbm.rs`.
Modify, per file:
- `crates/tools/src/find.rs`: drop `GRAPH_*` consts (`:17-19`), `graph_answer`, `graph_skip_reason`, `graph_result`, `graph_failure`, `graph_fallback`, `graph_hit`, `compact_graph`, `graph_empty` (`:605-693`), the two call sites (`:541`, `:583`) and now-unused imports; `architecture_mode` and `trace_mode` lose `async` (`:107-108`) and become the local functions; the `direction/depth ignored` reply line.
- `crates/tools/src/lib.rs`: drop `pub mod graph`, `GRAPH_COOLDOWN_SECS`, `bin_dirs` (field, init, `ToolConfig`), `graph_unhealthy_until`, `has_mcp_server`, `is_graph_healthy`, `cool_graph`.
- `crates/tools/src/mcpclient.rs`: drop `call_within`, `WithinError`, `resolve_args`, `project()`, `resolve_project`, `Entry.project`, the projects cache, `bin_dirs` in `load_with`, the npx to native swap in `read()`, `has_server`, comment at `:723`; reword the comment at `:620`; keep `setup` and `SETUP_MARKER`.
- `crates/tools/tests/mcpclient.rs`: delete `the_npx_fallback_launches_the_native_binary_when_it_is_installed`, `graph_calls_get_the_project_cbm_reports_for_this_root`, `an_unindexed_root_falls_back_to_the_name_cbm_derives`, `project_names_follow_cbm` and `fake_graph_binaries`; retarget `the_graph_setup_runs_once_for_a_cache_dir_across_sessions`; rename the server label keys to `mini`.
- `crates/tools/src/docs.rs` (sample `:88-106`, fields `:117-118`), `crates/tools/fake/fake_mcp.rs` (`graph_reply`, the `get_architecture`/`trace_path` branch, `FAKE_MCP_PROJECTS`, the `list_projects` branch).
- `crates/tools/tests/find.rs`: delete the 8 graph tests (`:86`, `:123`, `:167`, `:184`, `:203`, `:225`, `:242`, `:259`) and their fixture; add 3: architecture lists files and writes no seen lines; an unpathed trace equals a local search; a pathed trace stays local.
- `crates/daemon/src/binaries.rs`: drop `Endpoints.codebase_memory_mcp`, `Bin::CodebaseMemory`, `SPECS` 6 to 5, the `latest` and `parse_version` arms, `Paths.codebase_memory_mcp`, the `for_bin` arm; make `default_bin_dirs` private here.
- `crates/daemon/src/figcraft.rs` (test key `:138`, assertion `:143`), `crates/daemon/tests/update_check.rs` (`:36`, `:4`).
- `crates/prompts/src/tests.rs` (rename `:27`, fix `:35-38`, delete the tombstone `:51-53`), `crates/proxy/src/wire.rs` (delete the test at `:1450` and assertion `:1455`), `crates/prompts/prompts/tool.find.md` (line 1).
- `web/src/lib/toolfeed.ts` (`:23`: drop `search_graph`, `trace_path`, `get_file_outline`, `get_architecture`, `get_code_snippet`), `web/src/lib/toolfeed.test.ts` (`:19`, `:27`, `:55` retarget to `mcp__figcraft__get_architecture`).
- `README.md` (`:79`, `:101`, `:152`, `:214`, `:341`, `:415`), `crates/daemon/AGENTS.md` (`:14`, `:18`, `:34`), `crates/tools/AGENTS.md` (`:24`, `:29`, `:31`), `crates/prompts/AGENTS.md` (`:19`, `:34`), `crates/proxy/AGENTS.md` (`:7`, `:65`).
- `.agents/skills/emberloop-rs-session-diagnostics/SKILL.md` (`:42`), `.agents/skills/emberloop-rs-ship-workflow/references/baked-in-subsystems.md` (`:5`, `:8`), `.agents/skills/emberloop-rs-live-wire-testing/references/goldfish-isolation-probe.md` (`:22`).
- `docs/guide/mcp-servers.md` (`:20`: drop `project`).
Keep: `docs/superpowers/specs/2026-11-16-goldfish-design.md`, `specs/phase-2/issues/02-skills.md`, `compression-pipeline-design.md`, `zoom_out_report.md` (history).
Scope: D11, D12.

#### 15. `docs/guide/edit-tool.md`, `docs/guide/session-storage.md`, `docs/guide/README.md` (Create, Create, Modify)
Scope: outside-visible behaviour. `edit-tool.md`: grammar, `N.=$`, stale tags, error reading, one example. `session-storage.md`: what archives hold, how to restore (open the Session), `emberloop-daemon --data-root P du`, `code-index/` note. README gets two links.

#### 16. `crates/store/AGENTS.md`, `GLOSSARY.md` (Modify)
Scope: owner docs for the parts table, bundle and commit point. `GLOSSARY.md` **Session archive** is rewritten to the final Bundle list (it names four parts today) and defines hot and cold.

### Verification plan
1. Gate 1, graph names: `git grep --untracked -lE 'codebase.memory|codegraph|graph\.(get_architecture|trace_path|search_graph)' -- . ':!docs/superpowers/**' ':!specs/**' ':!compression-pipeline-design.md' ':!zoom_out_report.md' ':!.scratch/**' ':!.agents/skills/**/.usage.jsonl'` lists 18 files at commit `c7febe6`; after the work it lists none.
2. Gate 2, wide: `git grep --untracked -niE 'graph' -- crates web/src README.md .agents docs ':!docs/superpowers/**' ':!.agents/skills/**/.usage.jsonl'` lists only the allowlist (unrelated words in `craft.rs`, `readurl.rs`, `fileEmbeds.test.ts`, `toolfeed.test.ts:184` `--graph`, the generic fixture key in `figcraft.rs`, `AGENTS.md` lines that say the graph was removed). `web/src/lib/toolfeed.ts` lacks `search_graph`; `tool.find.md` lacks `graph`.
3. Unit and integration tests per ticket, written first (`AGENTS.md` test-first).
4. `scripts/check` passes within budget and `git diff --exit-code -- openapi.json web/src/lib/api/schema.d.ts` is clean.
5. Live, on a copy of the data root: `emberloop-daemon --data-root <copy> du` before and after the migration sweep. Pass: archived `seen`, `spill`, `agent-work`, `splices.jsonl`, `steer_queue.json` bytes are 0 and the archived total falls by about 1.6 GB (the `session.zstd` rows hold the compressed bundles); then open one migrated Session and prompt it: the prompt succeeds and `spill/` is back.
6. Live, new daemon: a real stale-tag `edit` on a changed file replies with the new tag; a reviewer `result` answers `pending: true`, then the report arrives as a steer.

## Reconcile
Against [decisions.md](decisions.md). Deviations (deliberate):
- D2: errors name op and patch line; they do not repeat the parsed ops. `retry_call` patches over the failed input string, so a one-op retry costs one model round-trip instead of a longer error.
- D4: no "newer than latest spawn/steer" filter (no per-reviewer timestamp exists). The pending state governs; `decisions.md` D4 is amended to match.
- D6: bundle level 9 (not 19), name `session.zstd`, legacy Sessions migrated by the sweep (the 1.6 GB lives there), `ctx.jsonl`, `nudge.json`, `digest/` bundled too.
- D8: adds the protected newest snapshot per path and the evicted-tag error (the cap would otherwise undo D1).
- D9: narrowed to finished `bg_*` files and `mcp_outputs/*`; no `ctx:` history check (risk accepted); the `*.orig` clause is dropped (nothing writes one); `decisions.md` D9 is amended.
- D10: columns for archived Sessions are on-disk bytes.
- D11: `find` keeps `direction` and `depth` and says when they are ignored; the `tool.execute.md` graph advice named in `decisions.md` is already gone, nothing to remove.
- Model-facing prompt changes beyond `decisions.md`'s non-goal line: `tool.edit.md` (`N.=$`, retry rule) is deliberate, from goals 1 to 4.
Restatements (no deviation): D1 (`rebase_ops` shipped; this adds `positional_apply` and the better error), D3, D5, D7, D12, D13.
