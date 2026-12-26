---
status: done
blocked_by: [01]
starting_point: da7ab12f814faf42fbd5d1198128704b8f4f0923
review: pass
check: pass
commit: 3f506055544cd1470732682abcaaf359e4ea5a79
docs: none
tier: mid
---
# 02: Task runner compares two configurations

- Design: /root/projects/emberloop-rs/.wick/docs/tickets/ticket-001-design.md, section "Slice 3: `scripts/bench.ts`"
- Decisions: ../../decisions.md D2, D7

## Problem
Nobody can say whether a prompt or setting earns its cost. After this ticket, `scripts/bench.ts` runs a fixed set of tasks per arm in a sandbox and says win, loss or no difference shown, by a rule fixed in advance. The draft is in the working tree, uncommitted, with its wiring.

## Acceptance
- [x] The uncommitted draft is compared with the design section line by line. Each gap is fixed or listed in `build-log.md`.
- [x] `bun scripts/bench.ts --selftest` passes and covers: win, loss, no difference, failed success guard, a repeat with no success, arm rotation, resume, the prompt-hash guard, the stop after repeat 1 and the $5 stop.
- [x] The $5 stop is checked before each run, and it counts failed and cancelled runs.
- [x] A sandbox probe shows that the live checkout, the tasks directory and old Sessions are not visible to the agent, and that a skill read succeeds although the skills directory is read-only.
- [x] `config/`, with the copied provider keys, is gone after a normal run, a cancelled run and a crashed run. No key appears in `results.jsonl`.
- [x] Wiring is committed with it: `scripts/check`, `scripts/check-budget.tsv`, `scripts/check-changed`, the CI step, the `AGENTS.md` line and the `.wick/docs/measurements.md` header.
- [x] `scripts/check` passes, and the lowered-bar grep in `ember-review` finds no hit that is not named.

## Notes
- Files of this ticket that are dirty at the start: `scripts/bench.ts`, `scripts/check`, `scripts/check-budget.tsv`, `scripts/check-changed`, `.github/workflows/ci.yml`, `AGENTS.md`, `.wick/docs/measurements.md`, `.wick/docs/tickets/ticket-001-slice-3-runner.md`.
- Close `.wick/docs/tickets/ticket-001-slice-3-runner.md` as done, with a pointer to this ticket.
- Out of scope: real tasks (03), paid runs (04), the `memory` command (spec `session-memory-benchmark`).
