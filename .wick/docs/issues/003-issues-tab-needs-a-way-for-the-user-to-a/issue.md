---
title: Issues tab needs a way for the user to accept a ticket , a button
status: done
resolution: accepted
---

## Problem

Currently there's no button for the user to accept a tickets recommendation,and questions, the user answer the questions in the file but needs to accept it, he doesn't need to know statuses, he presses a button, the button should show only if a status put by the agent for egg, waiting user approval is set

## Fix report (accepted)

### Root cause / current state
- Issue files only support `status: open` and `status: fixed`; `parse_front` in `crates/api/src/issues.rs` maps every other value to `open`, so an agent cannot signal "waiting for user approval".
- `IssuesPanel.svelte` renders raw status pills in the list and detail header and has no Accept action.
- The existing `PUT /api/projects/{id}/issues/{issue}` endpoint (with `baseVersion`) can already rewrite `issue.md`, so the Accept button can use the same save/conflict path as normal edits.
- `docs/guide/issues.md` and the `wick-issues` skill only describe `open`/`fixed` and have no report-then-accept step.

### Proposed change
1. Status vocabulary (`crates/api/src/issues.rs`)
   - Preserve exact known statuses: `open`, `waiting-approval`, `accepted`, `fixed`. Unknown values still read as `open` for tolerant loading.
   - Agent writes its report/recommendation/questions in `issue.md` and sets `status: waiting-approval`; user presses Accept, which sets `status: accepted`; the agent then implements and sets `status: fixed`.
2. Issues UI (`web/src/lib/components/IssuesPanel.svelte`, `web/src/lib/issues.ts`)
   - Stop showing status text/pills in the issue list and detail header.
   - Show an Accept button in the issue detail only when `current.status === 'waiting-approval'`.
   - On click, rewrite the frontmatter `status:` line to `accepted` while preserving the body, save via `api.saveIssue` with the current `version`, and refresh the detail so the button disappears. Reuse existing conflict/error handling (409 reload/overwrite and error banner).
   - Add a small `acceptIssueText` helper in `web/src/lib/issues.ts` that changes only the frontmatter status line.
3. Docs and agent contract
   - Update `docs/guide/issues.md` status section and the `wick-issues` skill: report + questions first, set `waiting-approval`, wait for user Accept (`accepted`), then implement and set `fixed` with `## Fix notes`.
4. Tests
   - Rust tests in `crates/api/tests/issues.rs`: list/detail return `waiting-approval`, `accepted` and `fixed` unchanged; unknown status still falls back to `open`.
   - `IssuesPanel.test.ts`: list/detail hide status pills; Accept appears only for `waiting-approval`, saves the rewritten `issue.md` with the current version, and disappears after acceptance; save conflict keeps the existing recovery UI.

### Notes
- Proposed status strings are lowercase slugs (`waiting-approval`, `accepted`) to match existing `open`/`fixed`; say if the frontmatter should instead use a spaced phrase.
- Implemented and accepted; see Fix notes.
## Fix notes

- `crates/api/src/issues.rs`: `parse_front` preserves `open`, `waiting-approval`, `accepted` and `fixed`; unknown values still fall back to `open`.
- `web/src/lib/issues.ts`: added `acceptIssueText` to rewrite/insert the frontmatter `status: accepted` line while preserving the body.
- `web/src/lib/components/IssuesPanel.svelte`: removed status pills from list/detail; added Accept only for `current.status === 'waiting-approval'`, saving through the existing versioned `api.saveIssue`/409 conflict path and hiding after refresh.
- Tests/docs: added Rust status preservation test, IssuesPanel status/Accept/conflict tests, updated `docs/guide/issues.md` and `.agents/skills/wick-issues/SKILL.md` with report/questions -> `waiting-approval` -> Accept (`accepted`) -> implementation -> `fixed` + `## Fix notes`.
- Verified: `cd /root/projects/emberloop-rs && cargo test -p api --test issues --offline list_` (2 passed); `cd /root/projects/emberloop-rs/web && bunx vitest run src/lib/components/IssuesPanel.test.ts src/lib/issues.test.ts src/lib/openui/OpenUIBlock.test.ts` (62 passed).

- Final repository checks: `scripts/check-changed` passed (183s; svelte-check 0 errors/0 warnings, web 743 tests passed, nextest 1430 passed/8 skipped, clippy/fmt/openapi/comments passed) and `scripts/check` passed cleanly (92s wall; nextest 74.4s within 90s budget, doc tests and all stages green; web skipped as unchanged since check-changed).