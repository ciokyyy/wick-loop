---
title: Merge issue related issues into one
status: done
resolution: accepted
---

## Problem

Idea is we have seen that maybe it's better to move issues into html, we just find a way to render and edit them , the user can, but how? It would only be text editor, but it would allow the ai to show the user with diffed codes, and stuff like that, syntax highlighting, we basically provide components for the agent to use, like, grill questions, header and a multitude of them, what do you think

## Fix report (accepted)

### What I think
- Do not move Issues to raw `issue.html` yet, and do not merge the wickslate plugin into the built-in Issues plugin first. The useful merge is at the **document rendering layer**, not the storage or plugin boundary.
- Keep `issue.md` as the source of truth and keep the existing Issues API/panel (list, status, save/conflict, attachments, approval). Agent-authored bodies gain HTML-like components through Markdown fenced blocks, using the component renderer already in the app.
- Treat the wickslate Editor as a read-only embeddable board component, not as the issue editor. The hard "editor" problem disappears if users keep editing issue Markdown text and only interact with structured components in Preview; no WYSIWYG HTML editor is needed.
- Merge the feature ideas from 003 and 004 into this one component model: interactive question/approval UI and board proposals are components inside the same issue document, rather than separate bespoke formats.

### Current state
- Issues are built-in (`web/src/lib/plugins/builtins.ts`) with API routes in `crates/api/src/issues.rs`; storage is `.wick/issues/<NNN>-slug/issue.md` plus `attachments/`. Preview is single-pass `renderMarkdown` in `IssuesPanel.svelte`.
- The app already has a component library and renderer: `web/src/lib/openui/` (`MetricGrid`, `DataTable`, `Callout`, `BarChart`, `ActionBar`, `Grill`) and `splitOpenUIBlocks`; `Feed.svelte` already renders Markdown and fenced ```` ```openui ```` blocks side by side.
- Wickslate is a separate external plugin (`projects.read` only) that renders safety-checked HTML+Tailwind boards in a sandboxed frame; it has no write path for Issues and no single-board embed route yet.

### Proposed change
1. Shared issue document renderer
   - In `IssuesPanel.svelte`, render Preview with `splitOpenUIBlocks`: Markdown parts via `renderMarkdown`, `openui` parts via `OpenUIBlock`. Keep editor mode as the existing textarea/source editor; users edit text, not generated HTML.
   - Add the missing components: `CodeDiff` (before/after or unified diff with existing syntax highlighting) and a board embed backed by ticket 004 (`wickslate::<page>/<board>` or a `Board` OpenUI component). Markdown headings/code fences already cover headers and syntax highlighting.
   - Wire component actions to real issue actions (for example Grill answers update the issue or composer through one callback; buttons never mutate preview-only state silently).
2. Wickslate boundary (only touch needed)
   - Add a read-only single-board embed view to the wickslate plugin using its existing safety check, theme, fonts and watcher. IssuesPanel mounts it in a sandboxed iframe; it stays view-only.
   - If a feature later needs Issue editing inside the Editor tab, add a thin host route or plugin slot then; do not give the canvas plugin write access or move issue storage under `.wick/editor/pages`.
3. Tests
   - `IssuesPanel.test.ts`: Markdown + component blocks render together, unknown/malformed blocks fall back to raw code, interactive action calls the issue callback, save/conflict behavior is unchanged.
   - `openui` tests for `CodeDiff` and the board component; existing Feed renderer tests stay green.
   - Wickslate embed tests: board id resolution, path safety, missing/invalid board error card, and sandboxed rendering.
   - Update `docs/guide/issues.md` and `.agents/skills/wick-issues/SKILL.md` with the component vocabulary and board mention workflow.

### Why not merge plugins now
- The built-in Issues panel owns write APIs and complex edit state (attachments, conflict handling, transcription); wickslate is an external read-only canvas. Merging them would require widening plugin capabilities, duplicating the panel shell in the iframe, and building an HTML source editor for users, which is the hardest part for little gain.
- Raw HTML issue bodies also make user editing and agent diffs worse and require sanitizing/serialization everywhere. Markdown plus typed component blocks gives the same rendered result while keeping `issue.md` readable, editable, diffable and backward compatible.

### Open decision
- Default recommendation: keep `issue.md` and merge rendering/components with wickslate board embeds. Say if you explicitly want issues stored as `.html` files or surfaced as pages inside wickslate; that is a larger separate migration and changes the file/API contract.
- Implemented and accepted; see Fix notes.
## Fix notes

- Kept `issue.md` as Markdown source; Issues Preview now uses `splitOpenUIBlocks`, rendering Markdown with `renderMarkdown` and `openui` blocks with `OpenUIBlock` using an issue-specific library (`issueLibrary`/`parseIssueOpenUI`) that adds issue-only `CodeDiff` and `Board` while leaving the general OpenUI library/prompt unchanged. Invalid/incomplete/unknown blocks fall back to raw source.
- Added `CodeDiff` (read-only proposed changes cards, unified diff or before/after generation, syntax highlighting, no apply action) and `Board` (read-only sandboxed wickslate iframe, validation, inline errors, Editor-open hook). Wired `ActionBar` to insert into Session composer and `Grill` answers to append/save under `## Answers` through the existing PUT/version/conflict path; Accept remains separate.
- Cleaned IssuesPanel Preview/Edit hierarchy and toolbar per approved mockups; removed status clutter; kept textarea editor, attachments, transcription and conflict UI.
- Tests/docs: added OpenUI/IssuesPanel/issues tests for Markdown+components, CodeDiff, Board, Grill answers/save/conflict, ActionBar composer insert, raw fallback; plugin embed tests; updated `docs/guide/issues.md`, `docs/guide/README.md` and `.agents/skills/wick-issues/SKILL.md`.
- Verified focused suites: `cargo test -p api --test issues --offline list_` (2 passed); `bunx vitest run src/lib/components/IssuesPanel.test.ts src/lib/issues.test.ts src/lib/openui/OpenUIBlock.test.ts` (62 passed); plugin `cargo test --offline` (32 passed) and bun tests (25 passed).

- Final repository checks: `scripts/check-changed` passed (183s; svelte-check 0 errors/0 warnings, web 743 tests passed, nextest 1430 passed/8 skipped, clippy/fmt/openapi/comments passed) and `scripts/check` passed cleanly (92s wall; nextest 74.4s within 90s budget, doc tests and all stages green; web skipped as unchanged since check-changed).