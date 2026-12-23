---
status: todo
blocked_by: [01]
starting_point:
review:
check:
commit:
docs: docs/guide/edit-tool.md
---
# 02: edit stale-tag apply and retryable error

- Design: ../design.md, sections "Technical plan" (1. edit), "Definitions"; decisions D1

## What to build
A stale-tag `edit` applies when every anchored line is unchanged: through the existing rebase, or through `positional_apply` when the line count is equal and the anchored lines match line by line. The reply carries the new tag and says which path ran. When it cannot apply, the error shows the changed hunk and 3 lines around each anchor, records every anchor line of the patch plus every line it printed, and a retry with the tag from the error passes the anchor check.

## Acceptance criteria
- [ ] Tests in `crates/tools/tests/tools.rs` and `edit.rs`: positional apply after a far change that kept the line count replies `tag #X was stale; every anchored line is unchanged, applied`; the rebase reply text is unchanged; an anchor line changed gives the error with `changed lines A-B` and context; re-sending the same patch with the error's tag applies (CUJ 2); a patch whose anchors lie outside the 40 and 60 line caps still records every anchor; a `bash` view (no content) prints context only.
- [ ] The existing stale-tag tests (`tools.rs` around the `stale tag` and `lines shifted by +1` asserts) pass unchanged.
- [ ] `tool.edit.md` states the retry rule in one line, pinned in `crates/prompts/src/tests.rs`.
- [ ] `docs/guide/edit-tool.md` gains the stale-tag section; the `crates/tools/AGENTS.md` edit bullet names `positional_apply`.
- [ ] Boundary: `scripts/check` green; the lowered-bar grep finds no unnamed hit.

## Out of scope
- The 4 MiB cap on stored text (ticket 05).
- Wide patches over the 128 KiB `retry_call` cap: documented, not fixed.
