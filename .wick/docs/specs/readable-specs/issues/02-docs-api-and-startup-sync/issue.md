---
status: done
blocked_by: [01]
starting_point: 236b7f41f2bf3f7a277c4fac8d2f6248e341bab2
review: pass
check: pass
commit: 64844c376a3722f9f9a94020bcd4a7174f7b07dc
docs: docs/guide/docs.md
tier: top
---
# 02: Docs HTTP API, startup sync, and OpenAPI cutover

- Design: ../design.md, sections "Technical plan > 1. Storage layout, path scoping, and is_tracking_managed", "4. Per-file git tracking, .git/info/exclude, git check-ignore, and pre-commit hook", "Detailed implementation plan > Rollout phases"
- Decisions: ../decisions.md D1, D3, D6, D9, D12, D13, D15, D20, D21, D23, D24, D26, D27, D28, D29, D30

## What to build
Replace the legacy Issues HTTP surface with the unified Docs API and wire startup tracking sync:
- Endpoints under `/api/projects/{id}/docs*` for listing Project Docs (`Specs`, `Issues`, `ADRs`, `Repo Docs`), reading/creating/updating Docs with `baseVersion` conflict detection (`409`), moving a loose Issue folder into `.wick/docs/specs/<slug>/issues/<NN>-<slug>/`, toggling tracking (`Tracked` <-> `Local only`) strictly for `.wick/docs/**`, verifying and applying user-confirmed `ignore-fix` edits, and uploading per-ticket image attachments.
- Stop writing `issues/` to `.wick/.gitignore` on Issue creation.
- Run `startup_sync` on daemon boot across loaded Projects and on Project create/clone (fast-skipping Projects without `.wick/docs/` or a managed exclude block).
- Regenerate OpenAPI and generated TypeScript API definitions, and document the endpoints in the API reference and user guide.

## Acceptance criteria
- [ ] `cargo test -p api docs` passes integration tests for template Doc creation, Repo Docs in-place edit (rejecting `local: true` / tracking toggle with `400`), per-ticket attachments, loose-to-spec `move`, tracking toggle (`git rm --cached`, HEAD commit warning, `409` on stale `baseVersion`), `git check-ignore -v --no-index` warning, `ignore-fix` mismatch rejection + blast radius, and worktree-safe `exclude` sync.
- [ ] `cargo test -p api openapi` and `cargo test -p daemon` pass.
- [ ] `cargo run -p api --bin dump_openapi` and `bun --cwd web run generate:api` succeed and leave `openapi.json` and `web/src/lib/api/schema.d.ts` updated with `/api/projects/{id}/docs*` and zero `/issues` paths.
- [ ] `crates/api/AGENTS.md` and `docs/guide/docs.md` (replacing `docs/guide/issues.md` and updating `docs/guide/README.md`) accurately document the Docs endpoints, storage layout, and tracking behavior.
- [ ] Boundary: `crates/api/src/build.rs` keeps passing `cargo test -p api build`; `scripts/check-comments`, `cargo fmt --check`, and `cargo clippy --workspace --all-targets -- -D warnings` pass; lowered-bar grep in `ember-review` finds no unexplained match.

## Out of scope
- `doc_create` tool in `crates/tools` (ticket 03).
- Switching `crates/api/src/build.rs` from `.scratch/` to `.wick/docs/specs/` (ticket 04).
- Web client/UI migration from `Issues` to `Docs` (tickets 05-06).
