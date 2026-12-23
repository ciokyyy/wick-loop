---
status: done
blocked_by: [05]
starting_point: 5e2719c4f328de6340aae37901d472cc761524b1
review: pass
check: pass
commit: b03e0eea9e8a29d001db43c66144bb481d284f5e
docs: docs/guide/docs.md
tier: mid
---
# 06: Web DocEditor templates, per-file tracking toggle, and ignore-fix UI

- Design: ../design.md, sections "Critical user journeys", "Technical plan > 3. Five built-in templates and doc_create tool", "4. Per-file git tracking", "5. Docs UI"
- Decisions: ../decisions.md D1, D2, D4, D5, D11, D12, D20, D21, D23, D28, D29

## What to build
Complete the interactive Docs editor workflows on top of the Docs panel:
- Extend the TipTap editor to all Doc types (`decisions`, `design`, `issue`, `adr`, `guide`, `note`, and Repo Docs) with `+ New` template selection, `Move to spec` on loose Issues, and non-blocking diagnostic warnings when required template sections are missing or an `openui` block uses a component outside that template's allowlist.
- Display the `Tracked` / `Local only` toggle on `.wick/docs/**` Docs (showing the git-history warning when switching a committed file to local), while rendering Repo Docs (`docs/**`, `README.md`, `GLOSSARY.md`, `CLAUDE.md`, `AGENTS.md`) as read-only `Tracked` with no toggle.
- Surface `git check-ignore` warnings with affected `file:line`, blast-radius count, and a user-confirmed `Apply fix` action (`ignore-fix`).

## Acceptance criteria
- [x] `bun --cwd web test` passes `DocEditor.test.ts`, updated `DocsPanel.test.ts` (template picker, soft validation diagnostics, `Tracked`/`Local only` toggle present on `.wick/docs/**` and absent on Repo Docs, `Move to spec`, and `Apply fix` confirmation flow), and updated OpenUI fixture tests.
- [x] `bun --cwd web run check` and `bun --cwd web run build` pass.
- [x] Visual check via `browser-python`: screenshots at `1280x800` and `390x844` confirm `DocEditor` template warnings, tracking toggle state, non-toggleable Repo Doc header, and `Apply fix` banner without overflow or clipped controls.
- [x] `web/AGENTS.md` and `docs/guide/docs.md` document `DocsPanel`, `DocEditor`, template diagnostics, tracking toggles, and `ignore-fix`.
- [x] Boundary: `scripts/check-comments` passes, `git grep -n "\.wick/issues" web/src` returns zero matches, and lowered-bar grep in `ember-review` finds no unexplained match.

## Out of scope
- Moving the 90 ADRs, `.wick/issues/`, `.wick/.gitignore`, and `.scratch/` folders on disk (ticket 07) or updating skill files (ticket 08).
