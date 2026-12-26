# Harness comparison: handoff

Goal: say with numbers whether a wick-loop prompt or setting earns its cost, starting with the Muse Ember overlay.

- Decisions: [decisions.md](decisions.md)
- Design: `/root/projects/emberloop-rs/.wick/docs/tickets/ticket-001-design.md`, section "Slice 3: `scripts/bench.ts`"
- Build log: [build-log.md](build-log.md), created by the Worker
- Tickets: [01 bounded digest](issues/01-bounded-digest/issue.md), [02 task runner](issues/02-task-runner/issue.md), [03 ten tasks](issues/03-ten-tasks/issue.md), [04 overlay experiment](issues/04-overlay-experiment/issue.md)
- Order across both specs: 01 and 02 here, then all of `../session-memory-benchmark/`, then 03 and 04 here. One Worker builds both, because both edit `scripts/bench.ts`.

Check: `scripts/check`
commit: per ticket (local only, never push)

Start: read ember-build. The Worker spawns its own spec and standards reviewers for each ticket. The parent spawns none.

Decide mechanical choices and log them in `build-log.md`. Ask the parent through `submit` for a real decision, and take the next unblocked ticket when there is one.
