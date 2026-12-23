---
title: Recent sessions only loads last x sessions globally, not per project you are in
status: done
resolution: fixed
---

## Problem

If I go in a different  project I need to, press load more until globally the sessions for that project are loaded, the limit should be per project not globally and fetch active + last x for that project

## Fix report (pending acceptance)

### Root cause
- `web/src/routes/+layout.svelte` calls `api.listSessionsPage` without `projectId` in `boot()` (~line 331), `refreshSessions()` (~443), `handleSessionFilterChange()` (~459) and `loadMoreSessions()` (~475). Only the project session-count lookup (~292) passes `projectId`.
- The backend `list_sessions` handler in `crates/api/src/routes.rs` (~1230) already accepts `?projectId=` and filters before computing `x-total-count` and `x-has-more`, so the missing query parameter makes the frontend page across all projects globally.
- `sessionsRootOffset`, `sessionsHasMore` and `sessionsTotal` are global values, and switching to a different Project changes the route/`activeProject` without reloading the first page for that Project. Older sessions of the current Project only appear after pressing Load more through the global pages.

### Proposed change
1. `web/src/routes/+layout.svelte`
   - Send the active `projectId` on every session page request (boot, refresh, filter change, load more).
   - Resolve Projects/active Project before the boot session-page request (or defer that request until `activeProject` is known) so the first request already carries `projectId`.
   - Watch `activeProject?.id`: on Project change, reset `sessionsRootOffset = 0`, clear the active family page state and load `{ projectId, ...sessionQueryFilter, limit: SESSION_PAGE_SIZE, offset: 0 }` for the new Project; keep the existing request token so stale responses are ignored.
   - Keep the existing `q: id, limit: 1` lookup for deep links and merge the active Session so it stays visible even if it is older than the latest page.
2. Tests in `web/src/routes/layout.test.ts`
   - Initial boot requests `{ projectId: 'p1', limit: 10, offset: 0 }`.
   - Load more requests `{ projectId: 'p1', limit: 10, offset: 10 }`.
   - Switching to a second Project resets the offset to 0 and requests that Project's first page rather than continuing the global offset.

### Notes
- No source changes made yet; implementation waits for ticket acceptance.


## Fix notes

- `web/src/routes/+layout.svelte`: added `sessionPageQuery` (omits empty filter values), resolves Projects/active Project before `boot()` requests the first page, and sends active `projectId` on boot, refresh, filter change and load-more. Added `sessionsProjectId` tracking and an `activeProject?.id` effect that resets `sessionsRootOffset`/pagination, clears the previous Project's session page state, loads the new Project's first page with the existing request token, and merges the active Session when it belongs to the new Project. Existing deep-link `q: id, limit: 1` lookup remains.
- Tests: made `layout.test.ts` page state reactive with `SvelteMap`, updated boot/load-more assertions to require `projectId: 'p1'`, and added a Project switch test verifying offset resets to 0 and requests `{ projectId: 'p2', limit: 10, offset: 0 }`.
- Verified: `cd web && bunx vitest run src/lib/components/SessionSplitPane.test.ts src/routes/layout.test.ts --reporter=dot` passed (2 files, 48 tests) before concurrent edits elsewhere. Latest rerun: `SessionSplitPane.test.ts` passed (31 tests), while `layout.test.ts` and `svelte-check` are blocked by `web/src/lib/openui/OpenUIBlock.svelte` and `web/src/lib/issues.test.ts`; full `scripts/check` was attempted and was not green (also unrelated nextest failures/timeouts). Updated `web/AGENTS.md` contract notes.