---
status: open
blocked_by: []
starting_point:
review:
check:
commit:
docs: none
tier: mid
---
# 01: `bench.ts memory` for Pi

- Design: /root/projects/emberloop-rs/.wick/docs/tickets/ticket-001-design.md, section "Slice 4: `bench.ts memory`"
- Decisions: ../../decisions.md D2, D3, D5

## Problem
Ticket 002 measured only the `wick mcp` process tree. Nobody can say what one more Session costs in total, or how long it takes to start. After this ticket, `bun scripts/bench.ts memory --harness pi` prints that table.

## Acceptance
- [ ] For 1, 3 and 5 Sessions the table shows median PSS from `/proc/<pid>/smaps_rollup`, apart for daemon, harness, `wick mcp`, Python REPL and external MCP servers. It also shows the cost per added Session and the time from prompt to first event.
- [ ] Every descendant process is counted once. A process that fits no group is shown as `other`, never dropped.
- [ ] `--mcp` copies the live `mcp.json` without `figcraft`. Without the flag, no external server starts.
- [ ] It refuses to start, and stops, when `MemAvailable` is below 1.5 GB, and it says at which Session count.
- [ ] After a normal end, a stop and Ctrl-C, no process and no copied key is left behind.
- [ ] `bun scripts/bench.ts --selftest` covers process grouping, the median, the memory stop and the `figcraft` filter, without a model call.
- [ ] `scripts/check` passes, and the lowered-bar grep in `ember-review` finds no hit that is not named.

## Notes
- Reuse the launcher in `scripts/bench.ts`. Needs `harness-comparison` ticket 02 committed first.
- Out of scope: Claude and agy (02), and any memory fix.
