---
status: done
blocked_by: [02]
starting_point: 9a54449a78c541924120f75d1a9b538678b050b3
review: pass
check: pass
commit: 500fb8bcf86edfada9420e91c7a12ddde644430a
docs: docs/guide/build-status.md
tier: mid
---
# 04: Build links read per-ticket folders under .wick/docs/specs

- Design: ../design.md, sections "Technical plan > 1. Storage layout, path scoping, and is_tracking_managed", "2. Unified Issue model, frontmatter contract, and status normalization"
- Decisions: ../decisions.md D6, D7, D8, D9, D11

## What to build
Move build-session spec resolution from `.scratch/<spec>/issues/NN-*.md` to `.wick/docs/specs/<spec>/issues/<NN>-<slug>/issue.md`, validate `spec` slugs consistently, normalize canonical and legacy ticket statuses (`open | in-progress | blocked | done` + optional `resolution`), and recognize `build-log.md` (`type: note`) without failing non-ticket specs. Update the hidden `build` tool description, tests, fixtures, OpenAPI schema, API guide, and `build-status` user guide.

## Acceptance criteria
- [x] `cargo test -p api build`, `cargo test -p api plugins`, `cargo test -p api openapi`, and `cargo test -p tools hidden_build` pass using `.wick/docs/specs/<spec>/issues/<NN>-<slug>/issue.md` fixtures and testing canonical + alias statuses and symlink rejection.
- [x] `cargo run -p api --bin dump_openapi` and `bun --cwd web run generate:api` match committed `openapi.json` and `web/src/lib/api/schema.d.ts`.
- [x] `crates/api/AGENTS.md` and `docs/guide/build-status.md` reflect `.wick/docs/specs/<spec>/issues/<NN>-<slug>/issue.md`, canonical statuses, and `build-log.md`.
- [x] Boundary: `cargo test -p api docs` keeps passing, `scripts/check-comments` passes, and lowered-bar grep in `ember-review` finds no unexplained match.

## Out of scope
- Web `SpecView.svelte` / `DocsPanel.svelte` changes (ticket 05) and migrating live `.scratch/` folders on disk (ticket 07).
