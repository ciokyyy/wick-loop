---
status: done
blocked_by: [02, 04]
starting_point: 91b2d4b94b074357f41ff9632aa2ab92cbd1d3c5
review: pass
check: pass
commit: 5e2719c4f328de6340aae37901d472cc761524b1
docs: docs/guide/docs.md
tier: mid
---
# 05: Web Docs tab, typed client, status badge, and shell wiring

- Design: ../design.md, sections "Technical plan > 5. Docs UI (DocsPanel, DocEditor, DocStatusBadge, OpenUI)", "Risks & Limits > Parallel spec overlaps"
- Decisions: ../decisions.md D3, D6, D7, D8, D9, D10, D12, D24

## What to build
Replace the Web UI's `Issues` right-panel tab, client API methods, status badge, and layout navigation wiring with **Docs**:
- Rename the built-in `session.rightPanel` slot item to `docs` (`title: 'Docs'`, `mobile: 'tab'`) and update layout, split-pane compact header, project bar, settings menu, session hub, and spec view wiring.
- Replace the Issues helper module with the Docs helper module supporting canonical statuses (`open | in-progress | blocked | done`), `resolution` (`fixed | accepted | parked`), legacy read aliases, per-ticket `attachments/` preview resolution, and `grill-compact` D4 answer formatting.
- Group the Docs panel list into `Specs` (with `decisions.md`, `design.md`, `build-log.md`, and `issues/`), `Issues` (loose Issues), `ADRs`, and `Repo Docs`.

## Acceptance criteria
- [x] `bun --cwd web test` passes updated unit and component tests (`docs.test.ts`, `slots.test.ts`, `SessionSplitPane.test.ts`, `ProjectBar.test.ts`, `SettingsMenu.test.ts`, `SubagentReport.test.ts`, `DocStatusBadge.test.ts`, `DocsPanel.test.ts`).
- [x] `bun --cwd web run check` and `bun --cwd web run build` pass with zero errors.
- [x] Visual check via `browser-python`: screenshots of the Docs panel list and detail header captured at `1280x800` and `390x844` (mobile `Docs` tab) confirm readable layout, `DocStatusBadge` rendering, and `>= 44px` phone touch targets.
- [x] `docs/guide/docs.md` documents the `Docs` tab, grouped tree, and canonical statuses.
- [x] Boundary: `scripts/check-comments` passes, `git grep -n "issuesPanelId\|onissues\|issuesDisabledReason" web/src` returns zero matches, and lowered-bar grep in `ember-review` finds no unexplained match.

## Out of scope
- Extending TipTap `DocEditor` template validation, per-file tracking toggle UI, `Move to spec`, and `Apply fix` banner (ticket 06).
