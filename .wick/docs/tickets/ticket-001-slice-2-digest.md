---
status: done
starting_point: b09cbb3758ef5d3d0d07de401e69a6f52b07555d
check: scripts/check passed cleanly (84s wall, nextest 48162/90000ms, clippy 16803/120000ms); cargo nextest run -p wick-daemon --test digest 3 passed
commit: local only, not pushed
docs: crates/daemon/AGENTS.md digest bullet (Totals section) + test bullet
review: spec + standards re-reviewed after fixes; both approve, no remaining blockers (accepted nits: grandchildren totalled but get no per-subagent section, nested children.json counted regardless of status, render_session 8-arg allow precedented)
---

# Ticket 001 slice 2: `wick digest`

Design: [ticket-001-design.md](ticket-001-design.md) section "Slice 2: `wick digest`".
Audit: [ticket-001-audit-opus.md](ticket-001-audit-opus.md).

Per Session and subagent in `crates/daemon/src/digest.rs`: model time (sum of `durationMs`,
"n of m requests timed"), cost at the Session's current model from the catalogue snapshot
(`api::models::load_snapshot` made public, no refresh; unpriced labelled and excluded),
breakdown shares only (never token counts), first-request floor (system + tool definitions).
Token split reuses `api::usage::record_from`. Fix `facts()`: one tool call per id, first
`seq`, first non-empty name. Index `## Totals` first section over selected Sessions and
subagents: uncached/cached/output split, model time, cost plus unpriced-session count,
calls per tool (finished calls plus nested `<session>/exec/*.children.json`), never-called
versus `wick_core::toolset::ALL`. Nothing renamed or removed for existing readers.

No daemon behaviour, default or prompt changes. No new whole-line comments (comment budgets:
digest.rs 12, models.rs 3).

Pre-existing dirty files, not part of this ticket: `.agents/skills/.usage.jsonl` (modified),
`.wick/docs/specs/ui-polish/`, `.wick/docs/tickets/saved-posts-ideas/`, `.wick/docs/tickets/ticket-001.md` (untracked).
