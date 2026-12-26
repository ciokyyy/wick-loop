---
status: done
blocked_by: [01]
starting_point: 491d460d80431875d642bef40a23ee79d02cbce7
review: pass
check: pass
commit: 7648cc1ffdd84d7ceff0fdae79800f942976cc7f
docs: none
tier: mid
---
# 02: Claude and agy, and the recorded table

- Decisions: ../../decisions.md D1 to D5

## Problem
Pi alone hides the largest harness. After this ticket, `--harness claude` and `--harness agy` work too, and one recorded table names the largest cost per added Session.

## Acceptance
- [x] `bun scripts/bench.ts memory --harness claude` and `--harness agy` print the same table as Pi. Their child processes land in the harness group, `agy_acp_server` and `localharness_external` included.
- [x] Live logins are unchanged: the modification time and hash of each credential file are the same before and after, or a change is explained by a live Session. No credential is copied into a run directory.
- [x] Each harness is measured live for 1, 3 and 5 Sessions, three repeats, without external MCP servers, and once with `--mcp`. A memory stop is a valid result and is recorded with its Session count.
- [x] Prompts are one word, on the cheapest model each harness offers.
- [x] `.wick/docs/measurements.md` has the rows, and one sentence names the largest cost per added Session for each harness.
- [x] `scripts/check` passes, and the lowered-bar grep in `ember-review` finds no hit that is not named.

## Notes
- Run nothing heavy beside the measurement.
- When a harness cannot run without copying a login, park that harness and ask the parent. Record the others.
- Out of scope: reducing the memory. A fix is a new ticket.
