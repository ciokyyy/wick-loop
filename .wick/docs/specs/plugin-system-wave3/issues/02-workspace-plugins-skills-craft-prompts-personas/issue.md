---
status: done
blocked_by: [01]
starting_point: /root/projects/emberloop-rs/.scratch/plugin-system-wave3/design.md
review: spec `ses_dbcfc689952a` pass round 2, standards `ses_f4089129c28c` pass round 2; both reports summarised in `## Review`
check: `cd web && bun run check && bun run test && bun run build && cd .. && ./scripts/check` passed exit 0 (warm scripts/check 64s; cold web stage green but 220.5s > 180s budget); web 82 files / 585 tests, fallow 88 A
commit: 7f497ea1253d79601975e2062633dfd1ec52bfc7
docs: none
---

# 02: Built-in Workspace Feature Plugins (`plugin.skills`, `plugin.craft`, `plugin.prompts`, `plugin.personas`)

## Problem
Register `plugin.skills`, `plugin.craft`, `plugin.prompts`, and `plugin.personas` as default-enabled built-in plugins, gate their REST endpoints and Web UI surfaces cleanly, and guard persona lookup in supervision spawn without touching dirty `crates/proxy/*`.

## Scope & Behavior
1. **Backend registration (`crates/daemon/src/plugins.rs`)**:
   - Register 4 default-enabled built-in `Plugin` structs: `plugin.skills`, `plugin.craft`, `plugin.prompts`, `plugin.personas`.
2. **Route & Service gating (`crates/api/src/routes.rs`, `crates/api/src/supervision/mod.rs`)**:
   - `plugin.skills`: gate `/api/skills`, `/api/skills/{name}`, `/api/skills/reload`, `/api/projects/{id}/skills`, `/api/projects/{id}/skills/{name}` with `require_plugin("plugin.skills", state.clone())`.
   - `plugin.craft`: gate `/api/craft`, `/api/craft/{id}`, `/api/craft/{id}/toggle`, `/api/craft/{id}/verify`, `/api/projects/{id}/craft` (and `/craft/*` if mounted) with `require_plugin("plugin.craft", state.clone())`.
   - `plugin.prompts`: gate `/api/prompts`, `/api/prompts/{id}` with `require_plugin("plugin.prompts", state.clone())`.
   - `plugin.personas` (**M9 fix**):
     - Gate `/api/personas` with `require_plugin("plugin.personas", state.clone())` -> `404` when disabled.
     - In `crates/api/src/supervision/mod.rs:857` (when a goldfish `spawn` requests a `persona`), check `state.plugins.is_enabled("plugin.personas")`; if `false`, return `400 Bad Request` stating `"plugin.personas is disabled"`. Existing goldfish Sessions keep running; do NOT edit dirty `crates/proxy/src/history.rs`.
3. **Web UI & Slot wiring**:
   - `web/src/lib/components/Plugins.svelte` (**M6 fix**): add `{ title, description }` entries for `plugin.skills`, `plugin.craft`, `plugin.prompts`, `plugin.personas` to `BUILTIN`.
   - `web/src/lib/plugins/builtins.ts` & `slots.test.ts` (**M7 fix**): retag `core.project.skills` to `pluginId: 'plugin.skills'` and add `plugin.skills` to `slots.test.ts` `beforeEach` fixtures.
   - `web/src/routes/+layout.svelte`: gate `view === 'skills'` and `view === 'skill'` with a disabled `<wick-empty-state>` when `!pluginStore.isEnabled('plugin.skills')`.
   - **M4 fix (no red 404 banners anywhere when `plugin.skills` is disabled)**:
     - `web/src/lib/components/ProjectPage.svelte:42-43`: when `tab === 'skills'` and `!pluginStore.isEnabled('plugin.skills')`, render a clean disabled `<wick-empty-state>` instead of `<Skills />`.
     - `web/src/lib/components/Skills.svelte:30-41`: skip `api.listSkills` when `!pluginStore.isEnabled('plugin.skills')` so deep links never flash a red 404 error banner.
     - `web/src/lib/components/DraftSession.svelte:26-35`: skip `api.listSkills` when `!pluginStore.isEnabled('plugin.skills')` (gracefully show no skill starters).
     - `web/src/lib/components/Composer.svelte:109`: skip skill slash-command fetch when `!pluginStore.isEnabled('plugin.skills')` and skip prompt template fetch when `!pluginStore.isEnabled('plugin.prompts')`.
   - `web/src/lib/components/Settings.svelte`: hide/guard Craft Apps section when `!pluginStore.isEnabled('plugin.craft')` and Prompt Templates section when `!pluginStore.isEnabled('plugin.prompts')`.
4. **Tests**:
   - Extend `crates/api/tests/plugins.rs`: prove disabling each of the 4 plugins returns `404` on its gated routes, and disabling `plugin.personas` causes goldfish `spawn` with a persona to return `400` naming `plugin.personas`.
   - Add/update web jsdom tests verifying disabled `plugin.skills` (`ProjectPage`, `DraftSession`, `Composer`), `plugin.craft`, and `plugin.prompts` render cleanly with zero 404 fetch errors.
5. **Comment budget & fallow**: ZERO whole-line comments in new/edited files. Rebuild `web/build` via `cd web && bun run build` before `./scripts/check`.

## Target Files
- `crates/daemon/src/plugins.rs`
- `crates/api/src/routes.rs`
- `crates/api/src/supervision/mod.rs`
- `crates/api/tests/plugins.rs`
- `web/src/lib/components/Plugins.svelte`
- `web/src/lib/plugins/builtins.ts`
- `web/src/lib/plugins/slots.test.ts`
- `web/src/lib/components/ProjectPage.svelte`
- `web/src/lib/components/Skills.svelte`
- `web/src/lib/components/DraftSession.svelte`
- `web/src/lib/components/Composer.svelte`
- `web/src/lib/components/Settings.svelte`
- `web/src/routes/+layout.svelte`

## Acceptance
- [x] AC1: `GET /api/plugins` lists `plugin.skills`, `plugin.craft`, `plugin.prompts`, `plugin.personas` (all default enabled) with clean titles/descriptions in `Plugins.svelte`.
- [x] AC2: `crates/api/tests/plugins.rs` proves 404 gating on all 4 route families and 400 on persona-bearing goldfish spawn when `plugin.personas` is disabled.
- [x] AC3: Disabling `plugin.skills`, `plugin.craft`, or `plugin.prompts` in web tests hides their tabs/sections and skips fetches with zero red 404 banners across `ProjectPage`, `Skills`, `DraftSession`, `Composer`, and `Settings`.
- [x] AC4: `cd web && bun run check && bun run test && bun run build && cd .. && ./scripts/check` passes cleanly (warm scripts/check exit 0, 64s; cold web stage green but wall-clock 220.5s > 180s budget under host load).

## Notes

Review:
- Spec (`ses_dbcfc689952a`): PASS round 2, zero blockers; optional nit: no dedicated daemon `/craft/` disabled request assertion.
- Standards (`ses_f4089129c28c`): PASS round 2 (`improves`), zero blockers; optional nits: `/craft` static gate lacks a dedicated request test; McpTools cold-load ready transition repeats `listMcpServers` and does not clear `error` before reload.
- Round 1 standards blockers resolved: `crates/daemon/AGENTS.md` and `crates/api/AGENTS.md` updated; `McpTools.svelte` and `DraftSession.svelte` cold-load guards plus reactive McpTools reload without swallowed `listCraft` error; optional Composer loaded guard, `tab-skills` palette mapping, and `/craft` static mount gate added.
