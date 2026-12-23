---
status: todo
blocked_by: [07]
starting_point:
review:
check:
commit:
docs: none
tier: mid
---
# 08: Migrate skills to .wick/docs and pass final repo grep gate

- Design: ../design.md, sections "Detailed implementation plan > Target files 28", "Verification plan"
- Decisions: ../decisions.md D5, D15, D16, D18, D19

## What to build
Update every ember and repository skill (`vendor/ember/*` and `.agents/skills/*`, plus `vendor/ember/ember-build/scripts/tickets`) to use `.wick/docs/specs/<slug>/`, per-ticket `issues/<NN>-<slug>/issue.md` folders, `.wick/docs/adr/`, `doc_create`, canonical statuses (`open | in-progress | blocked | done` + `resolution`), and `tier:` ticket frontmatter support where validated, then sync `$HOME/.agents/skills` via `scripts/install-ember` and pass the repository-wide legacy path grep gate and `scripts/check`.

## Acceptance criteria
- [ ] `python3 -I vendor/ember/ember-build/scripts/tickets --selftest` passes and validates `.wick/docs/specs/*/issues/*.md` (including `tier:` metadata).
- [ ] `scripts/install-ember` succeeds and `$HOME/.agents/skills/ember-*` matches `vendor/ember/ember-*`.
- [ ] `git grep --untracked -Pn '(?<!\.wick/)docs/adr|\.wick/issues|\.scratch/' -- vendor/ember .agents/skills scripts/install-ember` returns zero matches across the migrated skill files (the negative lookbehind avoids the false hit on `.wick/docs/adr`; historical docs remain allowlisted per `design.md`).
- [ ] `scripts/check` passes cleanly on the whole repository.
- [ ] Boundary: lowered-bar grep in `ember-review` finds no unexplained match and no extraneous files remain under `.scratch/`.

## Out of scope
- Project-defined custom templates (`decisions.md` D5 defers custom templates beyond v1).
