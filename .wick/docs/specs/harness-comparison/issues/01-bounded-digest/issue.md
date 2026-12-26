---
status: done
blocked_by: []
starting_point: 8d7851ff6abc2de3e30e947ce62e4db514d4a2de
review: pass
check: pass
commit: 86d5979331c7c5eef4a4f97b7dc001b8c38e62f7
docs: none
tier: mid
---
# 01: `wick digest` reads only the Sessions it shows

- Decisions: ../../decisions.md D1

## Problem
`wick digest --limit 5` loads the event logs of all Sessions, so its memory grows with the whole history (4,467 MB peak with 406 Sessions). Inside a Session it can pass the 2,048 MB guard on the `wick mcp` process tree. After this ticket, memory follows the Sessions shown, and only one Session's event lines are held at a time where the output allows it.

## Acceptance
- [x] Digest output for a fixed set of Sessions is the same before and after: selection order, the "shown N of M" count (Sessions without events stay excluded) and `--session`. Existing tests in `crates/daemon/tests/digest.rs` pass unchanged.
- [x] A test fails on the old code and proves that event lines of Sessions outside the limit are not loaded.
- [x] The live command `wick digest --limit 5`, run with a release build under `systemd-run --scope -p MemoryMax=6G` and outside `execute`, reports its peak before and after. The peak after is below 1,000 MB. If five very large Sessions alone exceed that, record their event-file sizes and the peak instead.
- [x] One `scripts/canary` line reports `caught`.
- [x] `scripts/check` passes, and the lowered-bar grep in `ember-review` finds no hit that is not named.

## Notes
