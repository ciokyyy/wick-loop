---
status: done
blocked_by: [03, 04, 06]
starting_point: 1bc30d293f3fcb9b77672bcbbc7aa896eff992a1
review: pass
check: pass
commit: 5da0527a7d994b15cf56cef16f7e4d50ddd76908
docs: none
tier: top
---
# 07: Migrate ADRs, .wick/issues, repo docs, comments, and live .scratch specs

- Design: ../design.md, sections "Technical plan > 1. Storage layout", "Risks & Limits", "Detailed implementation plan > Target files 24-27"
- Decisions: ../decisions.md D13, D14, D15, D16, D19, D24, D30

## What to build
Migrate repository documents, code comments, site/board references, and workspace folders to `.wick/docs/`:
- `git mv` all 90 ADRs from `docs/adr/` to `.wick/docs/adr/`, rewrite internal `docs/adr/` links across ADRs, and amend ADR 0090's wording so per-file tracking and the UI toggle are strictly scoped to `.wick/docs/**`.
- Move the 10 existing `.wick/issues/` directories into `.wick/docs/issues/` (`mv` + `git add`, normalizing status/resolution) and delete the `issues/` line from `.wick/.gitignore` while keeping `files/`.
- Update `GLOSSARY.md` (`Issue` and `Docs` definitions), `AGENTS.md`, `CLAUDE.md`, `docs/agents/domain.md`, `docs/agents/issue-tracker.md`, `site/src/components/SiteFooter.astro`, `.wick/editor/pages/` boards, `scripts/check-comments`, and ADR path comments in Rust files (`design.rs`, `files.rs`, `sse.rs`, `read.rs`, `harness-acp`, `harness-agy`, `harness-pi`).
- Migrate active `.scratch/` folders into `.wick/docs/specs/<slug>/` (converting ticket files to `<NN>-<slug>/issue.md`), and present the explicit `.scratch/` deletion list for User confirmation before deleting any `.scratch/` folder.

## Acceptance criteria
- [ ] `.wick/docs/adr/` contains all 90 ADRs (`git log --follow` traces history across the `git mv`) and `docs/adr/` no longer exists; `.wick/.gitignore` no longer ignores `issues/`.
- [ ] `git grep --untracked -nE 'docs/adr|\.wick/issues' -- crates site docs/agents .wick/editor scripts AGENTS.md CLAUDE.md GLOSSARY.md` returns zero hits (excluding explicit migration history text in `docs/guide/docs.md` or ADR body history notes).
- [ ] Every active `.scratch/` spec lives under `.wick/docs/specs/` and passes `cargo test -p api build`; no `.scratch/` directory is deleted without recorded User confirmation of the deletion list.
- [ ] `scripts/check` passes (Rust tests, Web tests, `fmt`, `clippy`, `comments`, `openapi`, `generated`).
- [ ] Boundary: `scripts/check-comments` passes with no unbudgeted comments, and lowered-bar grep in `ember-review` finds no unexplained match.

## Out of scope
- Updating skill instructions in `vendor/ember/` and `.agents/skills/` (ticket 08).
