---
status: done
blocked_by: []
starting_point: 73a52705f3e4b7a53d832910556967b6e854ce08
security: none
review: pass
check: pass
commit: 7206282
docs: none
tier: mid
# 01: `bench.ts memory` for Pi

- Design: /root/projects/emberloop-rs/.wick/docs/tickets/ticket-001-design.md, section "Slice 4: `bench.ts memory`"
- Decisions: ../../decisions.md D2, D3, D5

- [x] For 1, 3 and 5 Sessions the table shows median PSS from `/proc/<pid>/smaps_rollup`, apart for daemon, harness, `wick mcp`, Python REPL and external MCP servers. It also shows the cost per added Session and the time from prompt to first event.
- [x] Every descendant process is counted once. A process that fits no group is shown as `other`, never dropped.
- [x] `--mcp` copies the live `mcp.json` without `figcraft`. Without the flag, no external server starts.
- [x] It refuses to start, and stops, when `MemAvailable` is below 1.5 GB, and it says at which Session count.
- [x] After a normal end, a stop and Ctrl-C, no process and no copied key is left behind.
- [x] `bun scripts/bench.ts --selftest` covers process grouping, the median, the memory stop and the `figcraft` filter, without a model call.
- [x] `scripts/check` passes, and the lowered-bar grep in `ember-review` finds no hit that is not named.
- [ ] It refuses to start, and stops, when `MemAvailable` is below 1.5 GB, and it says at which Session count.
- [ ] After a normal end, a stop and Ctrl-C, no process and no copied key is left behind.
- [ ] `bun scripts/bench.ts --selftest` covers process grouping, the median, the memory stop and the `figcraft` filter, without a model call.
- [ ] `scripts/check` passes, and the lowered-bar grep in `ember-review` finds no hit that is not named.

## Notes
- Reuse the launcher in `scripts/bench.ts`. Needs `harness-comparison` ticket 02 committed first.
- Out of scope: Claude and agy (02), and any memory fix.
