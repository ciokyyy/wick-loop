---
status: todo
blocked_by: [09, 04]
starting_point:
review:
check:
commit:
docs: docs/guide/mcp-servers.md
---
# 10: remove graph, tools side and docs

- Design: ../design.md, sections "Technical plan" (5. Graph removal), "Target files" #14, "Verification plan" 1 and 2; decisions D11

## What to build
`find` `architecture` and `trace` are local only and never connect to a child process; `direction`/`depth` are accepted and the reply says they are ignored. `graph.rs`, `call_within`, the cooldown, the `project` injection and every doc mention are gone. A user `graph` entry in `mcp.json` still works as a plain bridge server.

## Acceptance criteria
- [ ] Deleted: `crates/tools/src/graph.rs`, `crates/tools/examples/live_cbm.rs`; the per-file edits of Target files #14 are done (`find.rs`, `lib.rs`, `mcpclient.rs`, `docs.rs`, `fake_mcp.rs`, both test files, prompts tests, `wire.rs`, `tool.find.md`, `toolfeed.ts` and its test).
- [ ] `crates/tools/tests/find.rs` has the 3 new local tests and none of the 8 graph tests; `tests/mcpclient.rs` keeps the generic setup test retargeted.
- [ ] Gate 1 from the design's Verification plan (the `git grep -lE` with its pathspec) prints no file; gate 2 (`graph`, case-insensitive) lists only the allowlist; `toolfeed.ts` lacks `search_graph`; `tool.find.md` lacks `graph`.
- [ ] README, the four `AGENTS.md` files, the three project skills and `docs/guide/mcp-servers.md` (`project` key removed) are updated.
- [ ] Boundary: `scripts/check` green including the web tests; the lowered-bar grep finds no unnamed hit.

## Out of scope
- Deleting `code-index/` (stays, D12).
- Historical specs under `docs/superpowers/`, `specs/`, `compression-pipeline-design.md`, `zoom_out_report.md`.
