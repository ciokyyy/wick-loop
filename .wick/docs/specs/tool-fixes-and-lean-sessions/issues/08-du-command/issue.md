---
status: todo
blocked_by: [07]
starting_point:
review:
check:
commit:
docs: docs/guide/session-storage.md
---
# 08: du command

- Design: ../design.md, sections "Technical plan" (4. Session archive, D10 bullet); decisions D10

## What to build
`emberloop-daemon --data-root P du` prints, per Session part, live and archived bytes and counts, an `other` row for unlisted names, then the top-level data-root directories. `dir_size` moves from `crates/api/src/status.rs` to `crates/store` and both use it.

## Acceptance criteria
- [ ] `crates/store/tests/du.rs`: rows over a fixture data root with a live and an archived Session: header `part  live_bytes  live_n  archived_bytes  archived_n`, sorted by bytes, top 15 plus a `total` row, `session.zstd` as one archived row, unlisted name in `other`, symlinks not followed.
- [ ] `crates/daemon/tests/du.rs` runs the CLI on a temp data root and checks the header and one row.
- [ ] The status storage panel tests (`crates/api` status tests) pass unchanged after `dir_size` moves.
- [ ] `docs/guide/session-storage.md` documents the command and columns; `crates/daemon/AGENTS.md` names `du`.
- [ ] Boundary: `scripts/check` green; `openapi.json` unchanged.

## Out of scope
- Per-part attribution inside `session.zstd`.
- Any delete behaviour.
