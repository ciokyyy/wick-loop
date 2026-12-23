---
status: todo
blocked_by: [02, 04]
starting_point:
review:
check:
commit:
docs: none
---
# 05: seen cap

- Design: ../design.md, sections "Technical plan" (4. Session archive, D8 bullet); decisions D8 (amended in Reconcile)

## What to build
A live Session keeps at most 4 MiB of recorded file text in `seen/state.json`, except the newest snapshot of each path. Older text is dropped oldest first; a tag whose text was dropped answers with a message that says so and asks for a fresh read.

## Acceptance criteria
- [ ] Tests in `crates/tools/src/seen.rs` or its test file: over the cap, oldest `(seq, path)` loses `content_lines` first; the newest snapshot per path keeps them even when the sum stays above 4 MiB; `lines`, `tag` and `hash` survive; a legacy `state.json` without `seq` loads with `seq` from the version index and the same cap applies.
- [ ] A test in `crates/tools/tests/tools.rs`: editing with an evicted tag answers `tag #X: its text was evicted by the 4 MiB cap; read <path> again`, not `no recorded view`.
- [ ] Existing seen tests (`unseen`, `lookup_tag`, max 4 versions) pass unchanged.
- [ ] `crates/tools/AGENTS.md` records the cap.
- [ ] Boundary: `scripts/check` green; the lowered-bar grep finds no unnamed hit.

## Out of scope
- Deleting `seen/` at archive time (ticket 06).
- Making `persist` incremental.
