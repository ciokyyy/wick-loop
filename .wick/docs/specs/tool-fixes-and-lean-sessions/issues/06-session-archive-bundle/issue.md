---
status: todo
blocked_by: [05]
starting_point:
review:
check:
commit:
docs: docs/guide/session-storage.md
---
# 06: session archive bundle

- Design: ../design.md, sections "Technical plan" (4. Session archive), "Definitions", "Risks & Limits"; decisions D6, D7, D13; glossary **Session archive**

## What to build
When the sweep archives a Session it also writes `session.zstd` holding the Bundle parts, then deletes the hot Bundle parts, `seen/` and `exec/`; `events.zstd` is untouched. A prompt or steer on an archived Session restores both archives; the view-only sweep removes the unpacked copies again after `restore_keep_hours`. Sessions with no `session.zstd` still work. One `PARTS` table drives sweep, restore and the fate of every named part; an unlisted part is never touched.

## Acceptance criteria
- [ ] `crates/store/tests/archival.rs`: bundle round trip including a symlink and an empty `spill/`; each `safe_rel_path` rejection (empty, over 1024 bytes, absolute, `\`, NUL, `.`/`..`); a target under a symlinked ancestor is refused; count over 100_000 refused; unlisted part untouched through sweep and restore.
- [ ] Crash resume tests: `session.zstd` written only; both archives present with hot parts left; events archived with parts half deleted; each ends `Archived` with no hot Bundle part, `seen/` or `exec/`.
- [ ] A Session whose Bundle parts exceed 512 MiB is skipped whole, nothing deleted, one warning per sweep.
- [ ] Restore removes hot Bundle parts then unpacks (bundle wins); view-only resume deletes unpacked parts; a new event removes both archives; a read of an archived Session never creates `steer_queue.json`; a `steer` on an archived Session restores first (test in `crates/api/tests`).
- [ ] Legacy Sessions (events.zstd only) still restore (existing tests pass unchanged).
- [ ] `crates/api/src/files.rs` 404 text names `session.zstd` for a bundled part.
- [ ] `docs/guide/session-storage.md` (what archives hold, how to restore) exists and `docs/guide/README.md` links it; `crates/store/AGENTS.md` and the **Session archive** glossary entry match the design's final list.
- [ ] Boundary: `scripts/check` green; `crates/store/tests/event_lines.rs` and the existing archival tests pass unchanged.

## Out of scope
- Migrating already archived Sessions and the live trim (ticket 07).
- `du` (ticket 08).
