---
status: done
blocked_by: [02]
starting_point: /root/projects/emberloop-rs/.scratch/plugin-system-wave3/design.md
review: spec `ses_f1fb8e91ee67` pass, standards `ses_e1935c2d3cd4` pass (`improves`); both reports summarised in `## Review`
check: `cd web && bun run check && bun run test && bun run build && cd .. && ./scripts/check` passed exit 0 (svelte-check 0 errors/0 warnings; vitest 82 files / 587 tests; vite build passed; scripts/check 102s)
commit: cdb5a5f98c1eab6b0c2eb337845abcab34b5230a
docs: docs/guide/plugins.md (also docs/guide/README.md, crates/api/AGENTS.md, crates/daemon/AGENTS.md)
---

# 03: Built-in Daemon Service Plugins (`plugin.transcribe`, `plugin.push`, `plugin.titles`, `plugin.supervision`)

## Problem
Register `plugin.transcribe`, `plugin.push`, `plugin.titles`, and `plugin.supervision` as toggleable built-in plugins with live runtime `Arc<AtomicBool>` flags flipped by `apply`/`on_dispose`, gating HTTP routes, background title/push loops, and subagent `Toolbox` tools cleanly.

## Scope & Behavior
1. **Live runtime flags (`crates/daemon/src/plugins.rs` + `crates/daemon/src/lib.rs`)**:
   - Create a small shared `ServiceFlags` struct holding `push: Arc<AtomicBool>`, `titles: Arc<AtomicBool>`, `supervision: Arc<AtomicBool>` (all initialized `true` when their plugins apply; flipped to `false` in each plugin's `scope.on_dispose(...)` and back to `true` on re-apply).
   - Register 4 default-enabled built-in `Plugin` structs: `plugin.transcribe`, `plugin.push`, `plugin.titles`, `plugin.supervision`.
2. **`plugin.transcribe`**:
   - Gate `/api/transcribe` (`crates/api/src/routes.rs`) with `require_plugin("plugin.transcribe", state.clone())` -> `404` when disabled.
   - Hide the mic / voice-recording button in `web/src/lib/components/Composer.svelte` when `!pluginStore.isEnabled('plugin.transcribe')`.
3. **`plugin.push`**:
   - Gate `/api/push/*` routes (`crates/api/src/routes.rs`) with `require_plugin("plugin.push", state.clone())` -> `404` when disabled.
   - In `crates/api/src/push.rs` (`push::watch` / `notify`), skip sending Web Push notifications immediately when `!state.plugins.is_enabled("plugin.push")`.
   - Hide/disable the Web Push notification toggle in `web/src/lib/components/Settings.svelte` when `!pluginStore.isEnabled('plugin.push')`.
4. **`plugin.titles` (M11 fix)**:
   - Thread `titles_enabled: Arc<AtomicBool>` into `Titles` (`crates/daemon/src/titles.rs` + `SessionRunner::new` / `runner.rs:332-335,579-581`; default `Arc::new(AtomicBool::new(true))` in test helpers so existing runner tests stay green).
   - Check `self.enabled.load(Ordering::Relaxed)` BOTH in `runner.rs:579-581` (skip spawning new title tasks) AND inside `Titles::title_model` / `Titles::run` (`crates/daemon/src/titles.rs:53-85`) so an already-in-flight retry loop exits immediately when `plugin.titles` is disabled!
5. **`plugin.supervision` (M5 fix)**:
   - Gate `/api/sessions/{id}/spawn`, `/api/sessions/{id}/steer`, `/api/sessions/{id}/stop`, `/api/sessions/{id}/result`, `/api/sessions/{id}/children` (`crates/api/src/routes.rs`) with `require_plugin("plugin.supervision", state.clone())` -> `404` when disabled.
   - Add `pub supervision_enabled: bool` (default `true`) to `ToolConfig` (`crates/tools/src/lib.rs:75-97`). When `supervision_enabled == false`, `Toolbox::tool_available` returns `false` and `Toolbox::denied_reason` returns a clear `"plugin.supervision is disabled"` message for `"spawn"`, `"steer"`, `"stop"`, `"result"` (preventing newly launched/re-wired Sessions from advertising or calling subagent tools).
   - Thread the live `supervision: Arc<AtomicBool>` into `LaunchParams` / `SessionLaunch::tool_config()` (`crates/daemon/src/launch.rs:83-98`, `crates/daemon/src/lib.rs:683-700`).
6. **Web UI & Docs**:
   - `web/src/lib/components/Plugins.svelte` (**M6 fix**): add `{ title, description }` entries for `plugin.transcribe`, `plugin.push`, `plugin.titles`, `plugin.supervision` to `BUILTIN`.
   - Update `docs/guide/plugins.md` with the complete table of all built-in plugins (`plugin.design`, `harness.*`, and all 12 Wave 3 built-in plugins) plus a brief note on deferred proxy-policy plugins (`plugin.compression`, `plugin.ponytail`).
7. **Tests**:
   - Extend `crates/api/tests/plugins.rs`: prove disabling `plugin.transcribe`, `plugin.push`, and `plugin.supervision` returns `404` on their gated routes.
   - Add Rust unit/integration tests proving:
     - Disabling `plugin.titles` flips the flag and causes `Titles::title_model` / in-flight retry loop to exit without persisting a title.
     - `ToolConfig { supervision_enabled: false, .. }` removes `spawn`/`steer`/`stop`/`result` from `Toolbox::tool_available` and returns a clear denied reason.
   - Add jsdom tests for Composer mic button (`plugin.transcribe`) and Settings push toggle (`plugin.push`).
8. **Comment budget & fallow**: ZERO whole-line comments in new/edited files. Rebuild `web/build` via `cd web && bun run build` before `./scripts/check`.

## Target Files
- `crates/daemon/src/plugins.rs`
- `crates/daemon/src/lib.rs`
- `crates/daemon/src/runner.rs`
- `crates/daemon/src/titles.rs`
- `crates/daemon/src/launch.rs`
- `crates/tools/src/lib.rs`
- `crates/api/src/routes.rs`
- `crates/api/src/push.rs`
- `crates/api/tests/plugins.rs`
- `web/src/lib/components/Plugins.svelte`
- `web/src/lib/components/Composer.svelte`
- `web/src/lib/components/Settings.svelte`
- `docs/guide/plugins.md`

## Acceptance
- [x] AC1: `GET /api/plugins` lists all 16 built-in plugins (`plugin.design`, 3 `harness.*`, and 12 Wave 3 feature plugins), all default-enabled with clean titles/descriptions in `Plugins.svelte`.
- [x] AC2: `crates/api/tests/plugins.rs` proves 404 gating on `/api/transcribe`, `/api/push/*`, and supervision routes when disabled.
- [x] AC3: Unit/integration tests prove `plugin.titles` stops both new and in-flight title generation retries, `plugin.push` skips Web Push delivery when disabled, and `plugin.supervision` removes `spawn`/`steer`/`stop`/`result` from `Toolbox`.
- [x] AC4: Web tests prove Composer hides mic button when `plugin.transcribe` disabled and Settings hides/guards Push when `plugin.push` disabled.
- [x] AC5: `docs/guide/plugins.md` documents the full built-in plugin catalog accurately.
- [x] AC6: `cd web && bun run check && bun run test && bun run build && cd .. && ./scripts/check` passes cleanly.

## Notes

Review:
- Spec (`ses_f1fb8e91ee67`): PASS, zero blockers; verified AC1-AC6 with focused tests and full chain; optional nit: no direct runner-level test for `titles_enabled == false` (covered by titles tests and daemon plugin toggle test).
- Standards (`ses_e1935c2d3cd4`): PASS (`improves`), zero blockers; lowered-bar grep 0 hits; removed-test grep 1 hit (renamed/expanded `Plugins.test.ts`); `scripts/check-comments` and `rustfmt --check` clean; optional nits: duplicate supervision match in `crates/tools/src/lib.rs` `denied_reason`/`tool_available`; unchecked `.then` in `Settings.svelte` push effect (pre-existing pattern); redundant `plugin.push` gate in `push::watch` before `notify`.
- Optional nits declined: runner `titles_enabled` is covered indirectly by `titles.rs` and daemon toggle tests; the two-line supervision match stays readable without a helper; Settings keeps the pre-existing notify pattern; the double push gate is harmless since `notify` is private and tested directly.
