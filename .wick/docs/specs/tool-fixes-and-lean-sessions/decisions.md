# Tool fixes from the retro, lean Session dirs, removal of the codebase-memory MCP: decisions

## Problem
The retro of 2026-11-29 measured three costs. Models lose 8.1% of `edit` calls to patch and tag errors and burn 10.3M input tokens polling `result` and `sleep` while reviewers run; a steer waits for a running `bash`. 582 archived Sessions still hold 1.7 GB (`seen/`, `spill/`, `splices.jsonl`, `agent-work/`) because the sweep archives only `events/` and `exec/`. The codebase-memory MCP (`graph.*`) costs a child process, a 237 MB index and daemon plumbing for a feature nobody called in 317 of 318 scanned Sessions.

## Facts

- Written before the Facts section joined the decisions template; the measured facts sit in Problem above.

## Decisions
- D1: `edit` applies a patch with a stale tag when every anchored line is byte-identical in the recorded view and on disk, and returns the new tag. Otherwise the error shows the changed hunk and records those lines in `SeenLines`. Why: 19 stale-tag failures, 6 followed by a second failure. Rejected: refuse every stale tag (status quo; costs a read and a full re-send).
- D2: Every `edit` parse error names the op (`PUT 59.=63`) and the patch line, and repeats the ops it parsed. Why: 22 missing-`+` errors re-sent 6.1K characters each; a one-op retry through `retry_call` is cheap. Rejected: none.
- D3: `PUT N.=$:` is accepted and means "line N through the last line of the file" (the same as `PUT N.=<last>:`). Why: models made it up twice, and one parse arm is cheaper than a failed call. Rejected: refuse with `PUT >$:` in the error (Q1b).
- D4: For a persistent reviewer, `result` adds one line while a run is pending (the report arrives as a steer; end your turn; do not sleep or poll) and returns no reports then. Why: 118 polling rounds; the old-report list reads as "still running". Rejected: leave it to skill text (already added; polling continued in 5 of 6 later Sessions). **Amended after audit:** the first text said "only reports newer than the latest spawn or steer"; no such timestamp exists, so the pending state (a `submits` guard not yet submitted, or a turn active) decides. After the run all reports are returned as today.
- D5: A steer that arrives during a `bash` call interrupts it only when the command is only `sleep`/`wait`-like, and the tool result says so (Q2a). Why: smallest change that removes the observed 77 s wait without killing builds. Rejected: cancel any `bash` (Q2b, kills real builds), keep (Q2c, the wait is the bug).
- D6: The archive sweep packs `spill/`, `splices.jsonl`, `agent-work/` and `steer_queue.json` into a second per-Session archive `session.zstd` (tar plus zstd, `SPILL1` magic), removes the hot copies, and leaves `events.zstd` untouched (Q6a). Restore unpacks both. Old Sessions with no second archive keep working. Why: old readers (`read_archived_events`, `session_event_lines`) stay valid. Rejected: one combined archive replacing `events.zstd` (Q6b, changes a format two readers use).
- D7: `seen/` is deleted at archive time and not packed. After a restore, `edit` needs a `read` first, which the error `tag #X has no recorded view` already says. Why: 815 MB of the 905 MB sits in archived Sessions and a range encoding does not shrink it.
- D8: A live Session keeps at most 4 MiB of `content_lines` in `seen/state.json`; the oldest tag is dropped first (Q3a). Why: the largest file is 37 MB. Rejected: hash only (Q3b, loses the changed-hunk error in D1), no cap (Q3c).
- D9: Finished `bg_*` files (`.log`, `.json`, `.exit` with an `.exit` older than 14 days) and `mcp_outputs/*` older than 14 days in a live Session are removed. Why: 8,495 spill files, 855 MB. **Amended after audit:** the first text also removed overflow files, dropped `*.orig` copies and checked the history for `ctx:` handles. Now: never `spill/blocks/`, `spill/blocks-reset-*/`, `spill/failed_calls/` or `spill/<handle>` overflow; no `*.orig` clause (nothing writes one); no history check, so a trimmed log named by a `ctx:` handle fails with `unknown ctx handle` (accepted).
- D10: `emberloop-daemon du` prints per-part sizes of the data root (the table in design.md) so the measurement is repeatable.
- D11: Remove `graph.*` and the codebase-memory MCP entirely now (Q4a): `find` keeps `search`, `outline`, and local `architecture` and `trace`; delete `graph.rs`, `codegraph.rs`, the binary-checker entry, the `codegraph::ensure` call, the `project` argument injection for the server `graph`, the `live_cbm` example, `call_within` and the cooldown if no other caller, the docs, the web `toolfeed` mention, and the three project skills' mentions. `McpRegistry` and `mcp.json` stay. Why: the user asked for entire removal; the cost list is certain. Rejected: measure one more cycle (Q4b).
- D12: `~/.config/emberloop-rs/code-index/` (237 MB) stays on disk. The daemon prints its path once at startup when it exists and says it is safe to delete (Q5a). Why: no delete of user data without asking. Rejected: auto-delete (Q5b).
- D13 (deepening, taken): `archive.rs` gets one list of Session parts (`events/`, `exec/`, `spill/`, `splices.jsonl`, `agent-work/`, `steer_queue.json`, `seen/`) with a per-part fate (pack, delete, keep), used by sweep, restore and `du`. Why: today the part set is implicit in `sweep_active`, `sweep_archived`, `remove_hot_dirs`, `archive` and `restore_at`; one list is the seam D6, D7 and D10 all need. Rejected: three separate edits to those functions.

## Non-goals
- A replacement code graph, tree-sitter index or any new `find` mode.
- Removing the generic MCP bridge (`mcp.json`, `tools.<server>.<tool>` in `execute`).
- Cleaning `agy-acp/` (1.7 GB), `claude-homes/`, `releases/`, `pi/` (about 2.4 GB; own spec).
- Removing `events.zstd` or `meta.json` from any Session.
- Changing skill text about `batch`; `ember-review`, `ember-build`, `ember-audit` were already patched.
- An automatic delete of `code-index/`.
- A change to model-facing prompts beyond dropping the `graph.*` advice and adding the `result` pending line.

## Open questions
None. The user answered Q1 to Q6 with the recommended picks (message: "accept all recommended but follow the whole ember flow skills until done"). The earlier six questions live in `questions.md`.

## Deepening candidates
- `crates/store/src/archive.rs` (`sweep_active`, `sweep_archived`, `remove_hot_dirs`, `archive`, `restore_at`): the set of Session parts is spread over five functions; adding `spill/` and `splices.jsonl` touches all of them. Deletion test: a parts list concentrates the knowledge (the five functions each shrink to a loop over it). Strength: Strong. Report: none (no human-answered FigCraft round; the user took the recommended pick in advance). Asked in round 1, taken as D13.
- `crates/tools/src/seen.rs` `SeenLines` (`record_with_content`, `persist`, `load`): persists the whole map on each record; a cap (D8) needs eviction in one place. Deletion test: moves, not concentrates, if a second store is added. Strength: Speculative; dropped: D8 fits inside the existing `persist`.

## Prototypes
None.

## Docs touched
- GLOSSARY.md: **Session archive** added (below).
- docs/adr: none. D6/D7 are reversible; D11 is a scope removal, not a lock-in.

## Understanding played back
Four deliverables in this order: (1) `edit` applies stale-tag patches when the anchors are unchanged, names the failing op, accepts `N.=$`, and `result` says a report is pending (D1 to D4); (2) a steer interrupts a `sleep`-only `bash` (D5); (3) archived Sessions shrink: a second archive for spill, splices, agent-work and the steer queue, `seen/` deleted, a 4 MiB live cap, 14-day spill trim, a `du` report, all through one parts list (D6 to D10, D13); (4) the codebase-memory MCP is removed with `find` local only, and `code-index/` is left in place with a printed path (D11, D12). The user pre-approved this by accepting every recommended answer and asking to run the whole flow without stopping, so the confirmation step is satisfied by that message.
