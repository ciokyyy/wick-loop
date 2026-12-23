---
status: todo
blocked_by: [08]
starting_point:
review:
check:
commit:
docs: none
---
# 09: remove graph, daemon side

- Design: ../design.md, sections "Technical plan" (5. Graph removal), "Target files" #14 (daemon bullets); decisions D11, D12

## What to build
The daemon no longer knows the codebase-memory MCP: no binary-checker row, no `mcp.json` seeding, no `codegraph` module. At startup it logs `the retired code graph's index at <path> is safe to delete` while `<config root>/code-index` exists.

## Acceptance criteria
- [ ] `crates/daemon/src/codegraph.rs` is gone; `binaries.rs` has no `CodebaseMemory`, `codebase_memory_mcp`, and `SPECS` holds 5 entries; `default_bin_dirs` is a private fn in `binaries.rs`; `crates/tools/src/graph.rs` still exists with its own copy until ticket 10.
- [ ] Test for `note_code_index`: logs when the dir exists, silent otherwise; `update_check.rs` and `figcraft.rs` tests updated and green.
- [ ] `crates/daemon/AGENTS.md` lines about the graph are removed or say it was removed.
- [ ] `git grep --untracked -nE 'codebase.memory|codegraph' -- crates/daemon` prints only allowlisted lines that say the graph was removed.
- [ ] Boundary: `scripts/check` green; the lowered-bar grep finds no unnamed hit.

## Out of scope
- Tools-side removal, README, skills and web (ticket 10).
