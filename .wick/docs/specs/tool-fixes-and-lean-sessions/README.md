---
type: note
---
# Handoff: tool fixes, lean Session dirs, codebase-memory removal

Goal: fewer wasted edit and polling rounds, archived Sessions stop holding 1.6 GB of loose parts, and the codebase-memory MCP is removed.

Files, in reading order:
- `decisions.md` (D1 to D13, D4 and D9 amended after audit), `questions.md` (Q1 to Q6, all recommended picks)
- `design.md` (In review; Phases P1 to P4), `audit/resolution.md` (what the audit changed)
- Tickets in `issues/`:
  1. `01-edit-grammar-and-parse-errors`
  2. `02-edit-stale-tag-apply-and-retryable-error` (blocked by 01)
  3. `03-result-pending-state`
  4. `04-steer-interrupts-sleep-bash` (blocked by 03)
  5. `05-seen-cap` (blocked by 02, 04)
  6. `06-session-archive-bundle` (blocked by 05)
  7. `07-legacy-migration-and-live-trim` (blocked by 06)
  8. `08-du-command` (blocked by 07)
  9. `09-remove-graph-daemon-side` (blocked by 08)
  10. `10-remove-graph-tools-side-and-docs` (blocked by 09, 04)

Check command: `scripts/check` (fmt, deny, machete, clippy, web checks, nextest, doctest).
commit: none (the tree already holds uncommitted `vendor/ember` changes; say `commit: per ticket` to change it).

Start: open a new Session at this file and read ember-build.

Build rule: decide mechanical choices and log them in `build-log.md`; park a ticket that needs a real decision; ask the human only when nothing unblocked is left. Tickets 01, 03 have no blockers and can run first.

## Runbook after ticket 10 (no diff, not a ticket)
1. Copy the data root (`cp -a ~/.local/share/emberloop-rs /tmp/er-copy`; about 3.4 GB). Run `emberloop-daemon --data-root /tmp/er-copy du` and keep the output.
2. Run the sweep on the copy with the new binary; run `du` again. Pass: archived `seen`, `spill`, `agent-work`, `splices.jsonl`, `steer_queue.json` bytes are 0 and the total falls by about 1.6 GB.
3. Open one migrated Session and prompt it: the prompt succeeds and `spill/` is back.
4. Ship with `emberloop-rs-ship-workflow`; on the new daemon make a stale-tag `edit` and a reviewer `result` and see `pending: true` then the steer.
