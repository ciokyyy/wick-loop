---
type: note
---

# Wick Plugin System — Wave 3: Optional Product Features as Built-in Plugins

Status: Ready (audited by goldfish `ses_9e136d873ca7`; all B1 & M2–M11 resolved)

## Scope (Part A — Tickets 01–03, 12 Built-in Plugins)
Convert 12 optional product features into toggleable built-in plugins registered via `PluginManager` (all default-enabled `true`, zero breaking changes when all enabled, no OpenAPI schema churn):
1. **Ticket 01 — View & Inspection Plugins**: `plugin.usage`, `plugin.status` (keeps Core `/api/status/sessions/events` always-on), `plugin.cache`, `plugin.spec`.
2. **Ticket 02 — Workspace Feature Plugins**: `plugin.skills`, `plugin.craft`, `plugin.prompts`, `plugin.personas`.
3. **Ticket 03 — Daemon Service Plugins**: `plugin.transcribe`, `plugin.push`, `plugin.titles`, `plugin.supervision`.

## Deferred to Part B (after user commits local `crates/proxy/*` WIP)
- `deferred/04-proxy-policy-plugins-compression-ponytail.md` (`plugin.compression`, `plugin.ponytail`): requires editing `crates/proxy/src/{server,history,wire,tests}.rs`, which currently hold uncommitted user changes. Deferred intentionally so Wave 3 Part A never touches or clobbers dirty `crates/proxy/*` files.

## Audited Architecture Rules
- **Backend gating**: reuse `crate::plugins::require_plugin("<id>", state.clone())` (`crates/api/src/plugins.rs:226-244`) on feature route groups. For daemon background/runtime services (`push`, `titles`, `supervision`), each `Plugin` registers a shared `Arc<AtomicBool>` set `true` in `apply(scope)` and reset `false` via `scope.on_dispose(...)`.
- **No OpenAPI churn**: keep `PluginStatusDto` / `openapi.json` / `schema.d.ts` unchanged; register clean human `{ title, description }` entries for all 12 new built-in IDs in `BUILTIN` (`web/src/lib/components/Plugins.svelte:8-13`).
- **Core Spine stays always-on**: `/api/status/sessions/events` (SSE stream for statuses & `plugins_changed`), sessions CRUD, turns, projects, models, settings, `/api/plugins`, `/ext/*`, `execute` REPL.
- **Zero-comment budget & fallow limits**: `crates/daemon/src/plugins.rs`, `crates/api/src/plugins.rs`, new `crates/api/tests/plugins.rs`, and all `web/src/**` files have comment budget 0 (or capped). Write zero whole-line comments in new/edited files (or update `scripts/comment-budget.tsv` cleanly if needed). Keep web functions <= 60 lines and files <= 600 lines.
- **Never touch dirty user files**: `crates/proxy/*`, `docs/adr/0077-proxy-compression-and-meter.md`, `.agents/skills/.usage.jsonl`, `.emberloop/`.
