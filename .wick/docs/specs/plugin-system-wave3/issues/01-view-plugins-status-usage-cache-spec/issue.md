---
status: done
blocked_by: []
starting_point: /root/projects/emberloop-rs/.scratch/plugin-system-wave3/design.md
review: spec `ses_dbcfc689952a` pass, standards `ses_f4089129c28c` pass; both reports summarised in `## Review`
check: `cd web && bun run check && bun run test && bun run build && cd .. && ./scripts/check` passed exit 0 (444.5s); fallow `88 A`, nextest 1306 passed / 8 skipped, comment budget 0
commit: 1269d3be6cdc267b11621fc230029fff7b16ab52
docs: none
---

# 01: Built-in View Plugins (`plugin.usage`, `plugin.status`, `plugin.cache`, `plugin.spec`)

## Problem
Register `plugin.usage`, `plugin.status`, `plugin.cache`, and `plugin.spec` in `PluginManager`, gate their REST routes with `require_plugin`, wire their UI surfaces through the Wave 2 slot registry and `pluginStore`, and add human titles/descriptions in `Plugins.svelte`.

## Scope & Behavior
1. **Backend registration (`crates/daemon/src/plugins.rs`)**:
   - Register 4 default-enabled built-in `Plugin` structs (`plugin.usage`, `plugin.status`, `plugin.cache`, `plugin.spec`) alongside `plugin.design` and harnesses.
2. **Route gating (`crates/api/src/routes.rs`)**:
   - `plugin.usage`: gate `/api/usage`, `/api/usage/by-model`, `/api/usage/by-project`, `/api/usage/daily` with `require_plugin("plugin.usage", state.clone())` (404 when disabled).
   - `plugin.status`: gate `/api/status` and `/api/status/sessions` with `require_plugin("plugin.status", state.clone())`. **CRITICAL**: `/api/status/sessions/events` MUST stay ungated (Core Spine SSE stream for session status & `plugins_changed`).
   - `plugin.cache`: gate `/api/sessions/{id}/usage` with `require_plugin("plugin.cache", state.clone())`.
   - `plugin.spec`: gate `/api/sessions/{id}/build` and `/api/sessions/{id}/spec` with `require_plugin("plugin.spec", state.clone())`.
3. **Web UI & Slot wiring**:
   - `web/src/lib/components/Plugins.svelte` (**M6 fix**): add `{ title, description }` entries for `plugin.usage`, `plugin.status`, `plugin.cache`, `plugin.spec` to `BUILTIN`.
   - `web/src/lib/plugins/builtins.ts`: retag `core.sidebar.usage` / `core.settings.usage` to `pluginId: 'plugin.usage'` and `core.sidebar.status` / `core.settings.status` to `pluginId: 'plugin.status'`.
   - `web/src/lib/plugins/slots.test.ts` (**M7 fix**): update `beforeEach` plugin fixtures to include `plugin.usage` & `plugin.status` and update the `pluginId` assertion on usage (`'plugin.usage'`).
   - `web/src/routes/+layout.svelte`:
     - Show disabled empty-state (`<wick-empty-state>`) when directly visiting `/usage`, `/status`, `/cache`, or `/spec` while the corresponding plugin is disabled (never firing a 404 API error).
     - Hide the Session header `Prompt cache` button when `!pluginStore.isEnabled('plugin.cache')`.
     - **M3 fix**: gate `pollBuilds` reactively in a `$effect` watching `pluginStore.isEnabled('plugin.spec')` (do NOT check once in `onMount`, because `pluginStore.loaded` is still `false` at mount). Clear/stop build polling immediately when `plugin.spec` is disabled.
   - `web/src/lib/components/SessionList.svelte` (**M3 fix**): hide `<BuildLine>` (`SessionList.svelte:476`) when `!pluginStore.isEnabled('plugin.spec')`.
   - `web/src/lib/components/ContextDetails.svelte` (**M8 fix**): guard the `api.sessionUsage(id, 200)` effect and cache-hit ring (`ContextDetails.svelte:30-38,56-69`) on `pluginStore.isEnabled('plugin.cache')` so opening Context Details from Core Composer never fires a 404 or renders an empty ring when `plugin.cache` is disabled.
4. **Tests (`crates/api/tests/plugins.rs` (new)) — M10 fix**:
   - Create `crates/api/tests/plugins.rs` with a lightweight test `PluginController` wired via `AppState::with_plugins` (since `NoopPluginController::is_enabled` always returns `true`).
   - Assert each of the 4 plugins returns `200`/normal when enabled, `404` when disabled, and `/api/status/sessions/events` STILL returns `200` when `plugin.status` is disabled.
   - Add jsdom tests covering disabled `plugin.usage`, `plugin.status`, `plugin.cache` (`ContextDetails`), and `plugin.spec` (`SessionList` / `BuildLine`).
5. **Comment budget & fallow**: ZERO whole-line comments in new/edited files (or register budget cleanly). Rebuild `web/build` via `cd web && bun run build` before `./scripts/check`.

## Target Files
- `crates/daemon/src/plugins.rs`
- `crates/api/src/routes.rs`
- `crates/api/tests/plugins.rs` (new)
- `web/src/lib/components/Plugins.svelte`
- `web/src/lib/plugins/builtins.ts`
- `web/src/lib/plugins/slots.test.ts`
- `web/src/lib/components/SessionList.svelte`
- `web/src/lib/components/ContextDetails.svelte`
- `web/src/routes/+layout.svelte`
- `web/src/lib/plugins/builtins.test.ts` (or extend existing test files)

## Acceptance
- [x] AC1: `GET /api/plugins` lists `plugin.usage`, `plugin.status`, `plugin.cache`, `plugin.spec` (all default enabled); `Plugins.svelte` displays their clean titles & descriptions.
- [x] AC2: `crates/api/tests/plugins.rs` proves disabling each plugin returns `404` on its gated endpoints while `/api/status/sessions/events` stays reachable when `plugin.status` is disabled.
- [x] AC3: Disabling `plugin.usage`/`plugin.status` hides sidebar & settings tabs; disabling `plugin.cache` hides Prompt cache button & skips `sessionUsage` in `ContextDetails`; disabling `plugin.spec` hides `BuildLine` in `SessionList` and stops `pollBuilds` reactively.
- [x] AC4: `cd web && bun run check && bun run test && bun run build && cd .. && ./scripts/check` passes cleanly (warm run exit 0; reviewer cold web rerun exceeded wall-clock budget with every stage green).

## Notes

Review:
- Spec (`ses_dbcfc689952a`): PASS; all blockers resolved, zero blockers/nits.
- Standards (`ses_f4089129c28c`): PASS (improves); all blockers resolved, zero blockers; optional nits only.
- Cold web rerun by standards reviewer exited 1 only on wall-clock budgets (`web 267069ms > 180000ms`, `total 351910ms > 240000ms`) after deleting `target/web-inputs.sha`; all stages and tests passed. Warm check command passed exit 0.
