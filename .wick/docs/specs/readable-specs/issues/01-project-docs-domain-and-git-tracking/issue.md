---
status: done
blocked_by: []
starting_point: 4fd54bafe82d5dd8911efaf21e0374e82a9583d0
review: pass
check: pass
commit: c94c93e14fcefcb2bfbff6f02d2332c419f98804
docs: none
tier: top
---
# 01: Project Docs domain and per-file git tracking core

- Design: ../design.md, sections "Technical plan > 1. Storage layout, path scoping, and is_tracking_managed", "2. Unified Issue model, frontmatter contract, and status normalization", "4. Per-file git tracking, .git/info/exclude, git check-ignore, and pre-commit hook", "6. Untangle check"
- Decisions: ../decisions.md D2, D5, D6, D12, D17, D20, D21, D23, D26, D27, D28, D29

## What to build
A pure and async Project Docs domain core (prefactor, no route or UI change yet) providing:
- Canonical status normalization (`open | in-progress | blocked | done`) with optional `resolution` (`fixed | accepted | parked`) and read-time aliases (`todo` -> `open`, `in-review`/`waiting-approval` -> `in-progress`, `fixed`/`accepted`/`done` -> `done` + resolution, `parked` -> `blocked` + `resolution: parked`).
- Lowercase frontmatter parsing and serialization that preserves unknown keys and omits `local` unless `local: true`.
- Built-in skeleton metadata and allowed OpenUI component lists for the five Wick templates (`decisions`, `design`, `issue`, `adr`, `guide`) plus `type: note` (`build-log.md`).
- Path confinement and `is_tracking_managed(rel)` returning `true` solely for `.wick/docs/**`, rejecting traversal and `..` segments.
- Async git helpers (`GIT_TERMINAL_PROMPT=0`, `-c core.quotepath=false`, timeout, `kill_on_drop`) for worktree-safe `.git/info/exclude` `# >>> wick-docs-local` sync with an advisory file lock, batched `git check-ignore -v --no-index -z --stdin`, `ignore-fix` blast-radius verification, `startup_sync`, and a pre-commit hook installer plus standalone hook script blocking staged `.wick/docs/**` files whose leading frontmatter has `local: true`.

```text
canonical status: open | in-progress | blocked | done
resolution:       fixed | accepted | parked
```

## Acceptance criteria
- [ ] `cargo test -p api project_docs` passes unit tests covering frontmatter round-trip, canonical/alias statuses, `is_tracking_managed`, worktree-safe `.git/info/exclude` merge/lock, `git check-ignore -v --no-index -z` exit codes (`0` match, `1` clean, `>1` error), and pre-commit frontmatter-only inspection (body prose mentioning `local: true` passes; leading frontmatter `local: true` fails; existing user pre-commit hook chains).
- [ ] `.githooks/pre-commit` is executable (`0755`) and passes shell checks (`bash -n .githooks/pre-commit`).
- [ ] Boundary: `cargo test -p api issues` and `cargo test -p api build` continue passing unchanged (no existing `/issues` or `/build` route altered).
- [ ] `scripts/check-comments` passes with `crates/api/src/project_docs.rs` registered in `scripts/comment-budget.tsv`, and lowered-bar grep in `ember-review` finds no unexplained match.

## Out of scope
- HTTP `/api/projects/{id}/docs*` handlers and removal of `/issues` endpoints (ticket 02).
- `doc_create` tool and prompt updates (ticket 03).
- Build-link `.wick/docs/specs/` cutover (ticket 04) and Web UI (tickets 05-06).
