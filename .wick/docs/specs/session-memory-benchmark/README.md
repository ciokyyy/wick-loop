# Session memory benchmark: handoff

Goal: show what one more Session costs in memory and startup time, for Pi, Claude and agy.

- Decisions: [decisions.md](decisions.md)
- Design: `/root/projects/emberloop-rs/.wick/docs/tickets/ticket-001-design.md`, section "Slice 4: `bench.ts memory`"
- Build log: [build-log.md](build-log.md), created by the Worker
- Tickets: [01 memory command for Pi](issues/01-memory-command-pi/issue.md), [02 Claude, agy and the table](issues/02-claude-agy-table/issue.md)
- Starts after tickets 01 and 02 of `../harness-comparison/`. The same Worker builds both specs.

Check: `scripts/check`
commit: per ticket (local only, never push)

Start: read ember-build. The Worker spawns its own spec and standards reviewers for each ticket. The parent spawns none.

Decide mechanical choices and log them in `build-log.md`. Ask the parent through `submit` for a real decision.
