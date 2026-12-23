---
type: note
---
# Audit resolution

Live checks run first (read-only): `git grep` gate at `c7febe6` = 18 files with the stated pathspec (wide `graph` grep over crates, web/src, README, .agents, docs = 89 files, mostly unrelated words); `routes.rs:1805-1822` asserts 47 documented paths and `/history` stays out on purpose, so an undocumented route is allowed; `crates/api/src/status.rs:958` has `fn dir_size`; on disk `shots/` exists in 1 Session, `review.jsonl` in 168, `digest/` in 4, `nudge.json` in 739, `ctx.jsonl` in 21; `GLOSSARY.md:39-40` lists four bundle parts; `docs/guide/mcp-servers.md:20` lists `project`.

| Item | Class | Resolution |
| --- | --- | --- |
| B1 | PROPOSE FIX | Closure rule: a part not in the table is never deleted or packed; `du` reports it as `other`. Table only names parts seen on disk or written by code, with the evidence in a note. Table gets a phase matrix (sweep, restore, view-only resume, du). Table is its own paragraph. |
| B2 | PROPOSE FIX | Commit point is the two verified archives: `events.zstd` and `session.zstd` both present means finish: delete every hot Bundle part, `seen/`, `exec/`, save `Archived`, in any prior crash state. Write order stays: `session.zstd` first, then events. A restore removes any hot Bundle part before unpacking (bundle wins; an Archived Session is idle). |
| B3 | PROPOSE FIX | Add the reader table and the invariant: proxy and harness open a Session only after `AppState::restore_archived` (`get_event_log` from the `prompt` and `steer` paths, `state.rs:372-406`); non-restoring readers (digest, status, files, background polling, lazy steer queue) tolerate absence. Test: a steer on an archived Session restores first; an archived Session never gets `steer_queue.json` recreated by a read. |
| B4 | ESCALATE | The user asked for one spec with these parts (message: "lets write a new spec with your findings, but a way to optimize space of session dirs and remove codebase memory mcp entirely"). Pick: keep one spec, add phases with checkpoints so each group lands and rolls back on its own. |
| B5 | PROPOSE FIX | Inline per-file actions for Target file 14 (table). mcpclient tests are deleted, not modified. `docs/guide/mcp-servers.md` joins the docs ticket. |
| B6 | PROPOSE FIX | The route stays out of OpenAPI on purpose like `/history` (`routes.rs:1814`): no `#[utoipa::path]`, count stays 47, `openapi.json` and `schema.d.ts` unchanged; the ticket checks `git diff --exit-code` on both. |
| B7 | PROPOSE FIX | `Toolbox::session_url()` accessor; `subagents::get_session` (GET, 2 s timeout, shared client); `bash.rs` calls it. `subagents.rs` and `lib.rs` join Target file 9. |
| B8 | PROPOSE FIX | Gate 1 stays and is pinned to `c7febe6`. Gate 2: `git grep --untracked -niE 'graph' -- crates web/src README.md .agents docs` must list only the allowlist (unrelated words in `craft.rs`, `readurl.rs`, `fileEmbeds.test.ts`, `toolfeed.test.ts:184` `--graph`, the generic fixture key in `figcraft.rs`, `AGENTS.md` lines that say the graph was removed). Per-file assertions: `toolfeed.ts` lacks `search_graph`; `tool.find.md` lacks `graph`. |
| B9 | CONTEST | `ember-audit` reads `reports[-1]` after the batch notice, and `ember-flow` tells models to use `result` to read a report whose steer copy has folded away. Filtering `Delivered` entries breaks both. The recorded symptom (old reports read as still running) happens only while a run is pending; the pending branch removes it. Evidence: `.agents/skills`-style use in `el://skills/ember-audit/SKILL.md` line 51. |
| M1 | PROPOSE FIX | Predicate: `submits` has the child AND the guard's `submitted` flag is false, OR `is_turn_active()` of the child's queue. Guard is removed when a run goes terminal (exhausted ladder, cancel, submit); the queued error report is returned. Tests: pending, after submit, after exhausted run. Restart mid-run: accepted risk (one extra poll); `active` stays as is. |
| M2 | PROPOSE FIX | Protected set: the newest snapshot of every path keeps its `content_lines` (the cap is soft past it). Others evicted oldest first by `(seq, path)`; legacy snapshots get `seq` from their version index at load. A tag whose content was evicted answers `tag #X: its text was evicted by the 4 MiB cap; read <path> again`. Tests for all three. |
| M3 | PROPOSE FIX | Goal 2 reworded: the error records every anchor line of the patch (mandatory, bounded by the patch) plus the hunk and 3 lines of context (capped). Wide patch over the 128 KiB retry cap: a fresh `read` is needed; noted in Risks. |
| M4 | PROPOSE FIX | Skip contract: a Session whose Bundle parts exceed 512 MiB (largest today 73.6 MB) is skipped whole with one warning per sweep; nothing is deleted. Peak memory about 2x the bundle; first sweep estimated at a few minutes (about 1.6 GB at level 9, one Session at a time, `spawn_blocking`). Legacy Archived Session with only `seen/` or `exec/` left: delete them, no bundle. `unpack_tree` refuses a target whose existing ancestor is a symlink; symlinks are created last. |
| M5 | PROPOSE FIX | Reconcile records the D9 amendment (bg files and `mcp_outputs/*`, no history check, no `*.orig`); exclusion list names paths only: `spill/blocks/`, `spill/blocks-reset-*/`, `spill/failed_calls/`, and `spill/<handle>` overflow files. `decisions.md` D9 gets an amendment line. |
| M6 | PROPOSE FIX | Reuse `SteerQueue::pending_len()`; no new method. |
| M7 | PROPOSE FIX | Ticket 16 rewrites the GLOSSARY entry to the final Bundle list and defines hot and cold. |
| M8 | PROPOSE FIX, CONTEST drop | Keep `du` (D10) but reuse `dir_size` (moved to `crates/store`), `PARTS` public with a store re-export, rows in the store, daemon only prints. Archived columns are on-disk bytes: `session.zstd` is one row, no per-part attribution inside it. Form: `emberloop-daemon --data-root P du` (top-level flag). Output pinned: header `part  live_bytes  live_n  archived_bytes  archived_n`, sorted by bytes, top 15 plus a total row. Tests in `crates/store/tests` and a `crates/daemon/tests` CLI test. |
| M9 | PROPOSE FIX | Add definitions: tag, anchor, recorded view, steer and its states, `session_url`, hot and cold; define the positional reply (`tag #X was stale; every anchored line is unchanged, applied`); `N.=$` edges: N > last line is the existing out-of-range error; an empty file refuses; delete-to-end spells `CUT N.=M` (no `$` for CUT); stale `$` resolves against the old snapshot and falls back to the file when the old view has no content; unseen anchors collapse into ranges in errors. Patch line = line of the input string. Op text form is `PUT 59.=63:` with the colon. |
| M10 | PROPOSE FIX | Add Phases: P1 edit and result and steer (tickets 1 to 9); P2 seen cap (12) then archive (10, 11, 13); P3 graph removal (14); P4 docs (15, 16). `seen/` deletion lands only after the cap. |
| M11 | PROPOSE FIX | Tests named per ticket (see plan). |
| M12 | PROPOSE FIX | Security row in Risks; D13 alternative row; fit table for tar vs `SPILL1` (new dependency and `deny`/`machete` upkeep, symlink handling, memory vs 90 lines reusing `take*`); pick stays `SPILL1`. |
| M13 | CONTEST | `decisions.md` D5 and Q2a record the pick. A refusal would also block the 5 s waits between build polls that models use legitimately; the interrupt keeps them. Added to Alternatives. |
| M14 | CONTEST, PROPOSE FIX | D11 keeps the fields. Add the cushion: the reply carries `direction/depth ignored: trace is local` when either was passed. |
| M15 | PROPOSE FIX | Claims fixed (see edits in design). |
| M16 | PROPOSE FIX | `positional_apply` named in the plan; verification steps get pass conditions; Reconcile marks each item as deviation or restatement. |
| M17 | DECLINE | `spill/index.json` is a new file for a cushion; the clean error already says what happened. Accepted risk. `files.rs` answer for a bundled part gets a clearer 404 text in ticket 10 (one line). |
| M18 | PROPOSE FIX | `docs/guide/mcp-servers.md` drops `project`; `note_code_index` lives in `crates/daemon/src/lib.rs`, level info, text `the retired code graph's index at <path> is safe to delete`; four AGENTS paths expanded. |
| N1 | DECLINE | `active` stays the turn flag; `pending` covers the submit window too. D4 amendment is recorded in Reconcile. |
| N2 | DECLINE | `seq` stays: cross-path recency is the stated requirement (global cap). |
| N3 | DECLINE | Constants stay in the design; tickets repeat them. |
| N4 | PROPOSE FIX | Qualify references; link `decisions.md` and `questions.md`. |
| N5 | DECLINE | Adopting a running process into the background manager is a larger change; the residual is a Risk. |
| N6 | PROPOSE FIX | Count dropped; the gate carries the number. |
| N7 | PROPOSE FIX | Applied where cheap; rest declined as taste. |

ESCALATE: B4 only (pick: keep one spec with phases). D4 and D9 amendments are recorded in `decisions.md` and listed in the question round for the user to reverse.
