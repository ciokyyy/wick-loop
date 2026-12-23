---
title: Issues need a way to, mention boards inside editor and render them
status: done
resolution: accepted
---

## Problem

Sometimes an issue might be UI related, and the agent must propose an UI change and show it to the user. Best way is to do it with the editor, we either make a way to mention like wickslate:: some markdown specific: that points to a board on a page or directly the agent needs to take screenshots of it, also it might need a skill change

## Fix report (accepted)

### Root cause / current state
- Issue descriptions are plain Markdown rendered by `IssuesPanel.svelte` through `renderMarkdown` in `web/src/lib/markdown.ts`; there is no way to reference a wickslate board, so a UI proposal cannot appear inside an issue.
- Wickslate boards live under `<project>/.wick/editor/pages/<page>/page.json` and `boards/<file>.html` and are served by the external wickslate plugin. Its page endpoint returns validated board HTML, and the plugin renders boards in a sandboxed frame. There is no single-board embed route or deep link yet.
- The issue workflow (`docs/guide/issues.md`, `.agents/skills/wick-issues/SKILL.md`) only covers text and image attachments, not pointing an issue at an editor board.

### Proposed change
1. Mention syntax
   - Support a standalone line `wickslate::<page-slug>/<board-id>` in issue Markdown, for example `wickslate::session-sidebar/01-phone-session`.
   - Resolve it through the project's `.wick/editor/pages/<page>/page.json` (match board `id`); keep the original text visible in the editor and keep invalid/missing references as a clear inline error, not a broken block.
   - Update `docs/guide/issues.md` and `.agents/skills/wick-issues/SKILL.md`: for UI-related work, write the board under `.wick/editor/pages/...` using the wickslate skill, include its `wickslate::` mention in the report/question, then follow the approval flow.
2. Inline rendering
   - Extend the wickslate plugin with a read-only single-board embed view (same sandbox and Tailwind/fonts/theme pipeline as the Editor, refreshed by its existing file watcher).
   - In `IssuesPanel.svelte`, replace `wickslate::` lines in the Preview render with a sandboxed iframe pointing at that embed view for the active project; show an error card if the plugin is disabled or the page/board is missing.
   - Clicking the embed header can open the Editor panel on that page; no board HTML is injected into the app DOM.
3. Tests
   - Frontend Markdown/IssuesPanel tests: directive becomes one embed block, preserves surrounding Markdown, rejects malformed references and uses the active project id.
   - Wickslate plugin embed route tests: resolves a board id, rejects path traversal/missing ids, and returns the same safety-checked HTML as the Editor.
   - Docs/skill checks for the new mention format.

### Notes
- This proposes inline board rendering rather than screenshot generation; image attachments remain available as a fallback.
- Requires a small wickslate plugin addition in addition to emberloop-rs UI/docs changes.
- Implemented and accepted; see Fix notes.
## Fix notes

- Approved implementation uses the issue-only OpenUI `Board(page, board, title?, height?)` component instead of `wickslate::<page>/<board>` Markdown syntax; `issue.md` remains Markdown with fenced `openui` blocks.
- Wickslate plugin (`/root/.config/wick-loop/plugins/wickslate`): added single-board `embed_board` resolution with path/slug safety, partial inlining and `safety::check`; added guarded routes `GET /api/projects/{pid}/embed/{slug}/{board}` and `/events` with theme CSS, fonts, inline Tailwind, CSP and watcher-driven reload; rebuilt/copied `bin/wickslate-server`.
- Issues UI: `Board.svelte` validates refs, preflights page/board, renders read-only `sandbox="allow-scripts"` iframe via `wickslateEmbedUrl` for the active project, shows inline error cards for disabled plugin/invalid/missing/unsafe boards, and opens Editor via callback or `wick:open-wickslate` event. Plugin `ui/entry.js` selects the page on that event.
- Tests/docs: plugin embed route/safety/watcher tests (32 Rust tests, 25 bun tests passed); frontend Board tests in IssuesPanel/OpenUI; documented Board workflow in `docs/guide/issues.md` and `.agents/skills/wick-issues/SKILL.md`.
- Remaining integration gap: `web/src/lib/components/SessionSplitPane.svelte` / `web/src/routes/+layout.svelte` are owned by another worker and still need a host hook to activate the wickslate Editor panel when `wick:open-wickslate` fires (or pass an `openEditor` callback into IssuesPanel). Plugin-side page selection is already wired.

- Final repository checks: `scripts/check-changed` passed (183s; svelte-check 0 errors/0 warnings, web 743 tests passed, nextest 1430 passed/8 skipped, clippy/fmt/openapi/comments passed) and `scripts/check` passed cleanly (92s wall; nextest 74.4s within 90s budget, doc tests and all stages green; web skipped as unchanged since check-changed).