---
title: When starting a new session, theres no way to acces the right sidebar
status: done
resolution: fixed
---

## Problem

![captur--de-ecran-2026-12-18-200704](attachments/captur--de-ecran-2026-12-18-200704.png)

As you can see, if i want to add an issue before a session, i cant, tehres no way to acces it, specifically on desktop, on a phone theres another way of doing it

## Report (waiting for approval)

### Root cause
- On `/p/[project]/new` (`view === 'new'`) desktop has no way into the right panel. The `Toggle session panel` button (`web/src/routes/+layout.svelte:1142-1169`) needs a current session. The header `SettingsMenu`, which holds the Issues row, is wrapped in `lg:hidden` (`:1186`). `view === 'new'` renders only `DraftSession` (`:1316-1320`), never `SessionSplitPane`.
- On phones the gear menu shows and `openProjectPanel` (`:671-684`) navigates to the project's latest session with Issues open.

### Proposed change
- Show the header `SettingsMenu` on desktop when `view === 'new'` (`<div class={view === 'new' ? '' : 'lg:hidden'}>`). Issues then behaves as on phones.
- Add a `layout.test.ts` regression: on the new route the gear has no `lg:hidden` ancestor, and clicking Issues calls `goto` with the latest session path.

### Questions
```openui
root = Grill("Issue 008 decisions", [{question: "What should Issues do from the new-session page on desktop?", options: [{label: "Go to the latest session with Issues open", detail: "Same as phone; small change", recommended: true}, {label: "Open Issues beside the draft", detail: "Needs SessionSplitPane on /new, a panel toggle and a draft-session id for composer inserts"}]}, {question: "Projects with no session yet: Issues is disabled ('No session yet').", options: [{label: "Leave as is", detail: "Out of scope", recommended: true}, {label: "Support it", detail: "Separate change; needs Issues without a session host"}]}])
```

## Answers

Grill: Issue 008 decisions
1. What should Issues do from the new-session page on desktop?:
  custom answer — it should behave like the session sidebar, but without session specific, stuff, cuz theres no session right? we already did that on mobile
2. Projects with no session yet:
  Issues is disabled ('No session yet').: A · Leave as is — Out of scope

## Fix notes

### Changed
- `web/src/routes/+layout.svelte`: the header `SettingsMenu` wrapper is now `class={view === 'new' ? '' : 'lg:hidden'}`, so on `/p/[project]/new` desktop shows the same project/global settings sheet as phones (SessionHub-style menu without session-specific rows and New session). Issues still opens the latest project session's Issues panel; projects with no session stay disabled.
- `web/src/routes/layout.test.ts`: added a regression test on `/p/[project]/new` asserting the gear has no `lg:hidden` ancestor and clicking Issues calls `goto` with the latest session path (`/p/p1/s/s2`).

### Verified
- `cd web && bun run test -- src/routes/layout.test.ts --reporter=dot`: 23 tests passed.
- `cd web && bunx svelte-check --tsconfig ./tsconfig.json`: 0 errors, 0 warnings.
