---
status: todo
blocked_by: [06]
starting_point:
review:
check:
commit:
docs: docs/guide/session-storage.md
---
# 07: legacy migration and live trim

- Design: ../design.md, sections "Technical plan" (4. Session archive: sweep order, D9 bullet); decisions D6, D9 (amended)

## What to build
The sweep migrates Sessions that were archived before `session.zstd` existed: it bundles their hot Bundle parts, deletes them and `seen/`/`exec/`. A Session with only `seen/` or `exec/` left has those deleted with no bundle. In a live Session the sweep removes finished `bg_*` files and `mcp_outputs/*` older than 14 days.

## Acceptance criteria
- [ ] Tests in `crates/store/tests/archival.rs`: legacy Archived Session with `spill/` becomes bundle-only with the same unpacked bytes; legacy with only `seen/` leaves no `session.zstd`; migration is idempotent on a second sweep.
- [ ] Trim tests: a `bg_*.log` with `.exit` at 15 days is removed with its `.json` and `.exit`; at 13 days it stays; a log with no `.exit` stays; `mcp_outputs/*` at 15 days removed; `spill/blocks/`, `spill/blocks-reset-*/`, `spill/failed_calls/`, `spill/<handle>` files never removed.
- [ ] `docs/guide/session-storage.md` gains the trim and migration lines.
- [ ] Boundary: `scripts/check` green; tests of ticket 06 pass unchanged.

## Out of scope
- Measuring size (ticket 08); running the migration on the real data root (Runbook).
