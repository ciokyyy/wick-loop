---
title: Steering issues
status: done
resolution: fixed
---

## Problem

whenever i basically whenever i steer something it sticks to the bottom instead of it going to the center and also the message shows that steer sent but there is still one bubble on client side saying steer cute also there are different font sizes for steaming and normal messages we gotta make them all consistent I really like the smaller font size on normal messages.

![captur--de-ecran-2026-12-18-200824](attachments/captur--de-ecran-2026-12-18-200824.png)

## Fix notes

- Render queued steers inline in the centered 820px log column instead of pinning them at the bottom; update delivered steers in place so the client-side queued bubble is not left behind.
- Reconcile delivered and queued steer events by exact id first, then pending/optimistic text match, preserving attachments and normalizing server route names (`sent at idle`, `response head`, `woken`). Close the SSE stream when broadcast lag occurs so EventSource reconnects and replays from its cursor, and flush buffered SSE events when the tab becomes visible or focused.
- Align assistant markdown, user, and steer bubble text to the smaller `13.5px` size; report `Queued` for working steers instead of `Sent`.
- Tests added/updated in `web/src/lib/components/Feed.test.ts`, `web/src/lib/feed.test.ts`, `web/src/routes/layout.test.ts`, and `crates/api/tests/sse.rs`; `web/AGENTS.md` updated for inline queued steers.

Verified:
- `cd web && bunx vitest run src/lib/feed.test.ts src/lib/components/Feed.test.ts src/routes/layout.test.ts` — 100 passed.
- `cd web && bun run check` — 0 errors, 0 warnings.
- `cargo test -p api --test sse` — 12 passed.
