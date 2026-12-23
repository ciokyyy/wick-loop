---
status: todo
blocked_by: []
starting_point:
review:
check:
commit:
docs: docs/guide/edit-tool.md
---
# 01: edit grammar and parse errors

- Design: ../design.md, sections "Technical plan" (1. edit), "Definitions"; decisions D2, D3

## What to build
A model can write `PUT N.=$:` for "line N through the last line", and every `edit` parse error names the op text (`PUT 59.=63:`) and the 1-based line of the input string it sits on. A parse error still writes nothing. The edit guide page exists and states the grammar.

## Acceptance criteria
- [ ] `cargo nextest run -p tools` has a test per edge: `PUT 3.=$:` replaces 3 to last; N beyond the last line gives the existing out-of-range error; an empty file refuses; `CUT 3.=$` is refused with the usual unexpected-line error; a stale tag resolves `$` against the old snapshot length when it has content, else the file.
- [ ] Tests assert `patch line 14: PUT 59.=63:` prefixes the missing-`+`, `unexpected line` and `CUT takes no body` errors; the old asserts in `crates/tools/tests/tools.rs` (`unexpected line`, `body line`) are updated, not deleted.
- [ ] `crates/prompts/prompts/tool.edit.md` gains one line for `PUT N.=$:`, pinned by an assertion in `crates/prompts/src/tests.rs`.
- [ ] `docs/guide/edit-tool.md` exists (grammar, `N.=$`, one example, how to read an error) and `docs/guide/README.md` links it.
- [ ] Boundary: `scripts/check` is green; `git diff --stat` shows no file outside `crates/tools/src/edit.rs`, `crates/tools/tests/tools.rs`, `crates/prompts/prompts/tool.edit.md`, `crates/prompts/src/tests.rs`, `docs/guide/`; the lowered-bar grep in `ember-review` finds no hit this ticket did not name.

## Out of scope
- Stale-tag apply and the changed-hunk error (ticket 02).
- Repeating parsed ops in the error (not done; see Reconcile D2).
