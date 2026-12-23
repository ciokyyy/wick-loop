---
title: Issues tab still has a back tick on phones
status: done
resolution: fixed
---

## Problem

![133639](attachments/133639.png)

As you can see the issues tab still has the back tick over there that I hate, again, like the editor, make the top header back button do the back execution instead of the issues, and don't even show a header, this is on phones, on windows we need a back button

## Fix report (pending acceptance)

### Root cause
- `issues` is registered as a normal `session.rightPanel` item with no `mobile: 'tab'`.
- On phones (compact layout), `SessionSplitPane` therefore opens it in the fullscreen overlay aside and renders `panelContent()`'s own header: the extra `← Issues` row, plus reload/close controls. That row is the circled back tick.
- `+layout.svelte`'s mobile header back link (`Back to Sessions`) only sets `rightPanelOpen = false`; it never runs `SessionSplitPane.back()`. So the top header skips the panel's registered back handler (`IssuesPanel` uses it to go from an issue detail back to the Issues list) and the one-step hub back behavior.

### Proposed change
1. `web/src/lib/components/SessionSplitPane.svelte`
   - Expose its `back()` through a `registerback` prop so the parent header can call the same back execution.
   - Hide the `panelContent()` header on compact screens when the active panel is the built-in `issues` panel (`compact && activeTab.panel?.id === 'issues'`).
   - Desktop (`compact` false) keeps the current header and its Back button, so Windows keeps a back button.
2. `web/src/routes/+layout.svelte`
   - Keep a reference to the back handler registered by `SessionSplitPane`.
   - When the right panel is open, the mobile header `Back to Sessions` link prevents navigation and calls that handler; if none is registered it closes the panel (`rightPanelOpen = false`).
   - Resulting phone behavior: top header back = issue detail → Issues list, Issues list → Menu hub, hub → close panel. This matches the back execution the removed Issues header currently performs.
3. Tests
   - `SessionSplitPane.test.ts`: compact active `issues` panel renders no panel `header`/Back button; desktop active `issues` panel keeps a header with Back.
   - `layout.test.ts`: with a right panel opened to a sub-panel (e.g. Context), clicking the mobile header `Back to Sessions` runs the panel back step (Menu hub appears, right panel stays open); on the hub it still closes the panel as the existing test expects.

### Notes
- No source changes made yet; implementation waits for ticket acceptance.
- Attachment screenshot reviewed; moved ticket lives at `.wick/issues/001-issues-tab-still-has-a-back-tick-on-phon/` in emberloop-rs.


## Fix notes

- `web/src/lib/components/SessionSplitPane.svelte`: added `registerback` prop/effect (registers `back()` and clears on cleanup) and hid the generic `panelContent()` header on compact screens for the built-in `issues` panel; desktop keeps its header and Back button.
- `web/src/routes/+layout.svelte`: stores the registered panel back handler, passes it to `SessionSplitPane`, and routes the mobile header `Back to Sessions` click through that handler while the right panel is open (falling back to closing the panel).
- Tests: added `SessionSplitPane.test.ts` coverage for `registerback`, compact Issues without header/Back, and desktop Issues header/Back; added `layout.test.ts` coverage for stepping from Context back to the hub via the mobile header then closing from the hub.
- Verified: `cd web && bunx vitest run src/lib/components/SessionSplitPane.test.ts src/routes/layout.test.ts --reporter=dot` passed (2 files, 48 tests) before concurrent edits elsewhere. Latest rerun: `SessionSplitPane.test.ts` passed (31 tests), while `layout.test.ts` and `svelte-check` are blocked by `web/src/lib/openui/OpenUIBlock.svelte` and `web/src/lib/issues.test.ts`; full `scripts/check` was attempted and was not green (also unrelated nextest failures/timeouts). Updated `web/AGENTS.md` contract notes.