---
status: todo
blocked_by: [03]
starting_point: /root/projects/emberloop-rs/.scratch/plugin-system-wave3/design.md
review: [spec, standards]
check: cd web && bun run check && bun run test && bun run build && cd .. && ./scripts/check
commit: per ticket
docs: [docs/guide/plugins.md, crates/api/AGENTS.md, crates/core/AGENTS.md]
---

# 04 (DEFERRED — run after committing local `crates/proxy/*` WIP): Proxy Policy Plugins (`plugin.compression`, `plugin.ponytail`)

## Problem

Add the proxy policy plugins `plugin.compression` and `plugin.ponytail`; deferred until the local `crates/proxy/*` WIP is committed.

## Why Deferred
`crates/proxy/src/{compressor,history,server,tests,wire}.rs` and `crates/proxy/AGENTS.md` had pre-existing uncommitted local user edits when Wave 3 ran overnight. Once those proxy changes are committed or stashed, move this file into `issues/` and run `ember-build`.

## Audited Implementation Plan (from goldfish `ses_9e136d873ca7`)
1. **Init ordering (`crates/daemon/src/lib.rs:509-536`)**:
   - Construct the two shared `Arc<AtomicBool>` flags (`compression_enabled`, `ponytail_enabled`, default `true`) BEFORE `ProxyState::new(proxy_config, ...)` (`lib.rs:515-525`) and pass them into BOTH `ProxyConfig` AND `PluginManager::new` (`lib.rs:528-536`).
2. **Proxy enforcement (`crates/proxy/src/{server,history,wire,tests}.rs`)**:
   - Add `pub compression_enabled: Arc<AtomicBool>` and `pub ponytail_enabled: Arc<AtomicBool>` (default `true`) to `ProxyConfig` (`server.rs:56-96`).
   - Thread per-request booleans into `Prepare` (`history.rs:46-58,155-167`, literals `server.rs:546,826`, `tests.rs:4120`).
   - When `!compression_enabled`: skip `inject_tools_for_wire` (`history.rs:194-196`), skip preflight auto-fold (`history.rs:247-251`), and skip compression nudge (`history.rs:258-263`) without mutating user `Settings`.
   - When `!ponytail_enabled`: skip `prompts::PONYTAIL` / `prompts::VOICE` injection in `prompt_text_for_model` (`wire.rs:50-68`) per request (even for active Sessions whose `PinnedPrompts` are already cached) without mutating user `Settings`.
3. **Built-in plugins (`crates/daemon/src/plugins.rs`)**:
   - Register `plugin.compression` and `plugin.ponytail` (default enabled), flipping their respective `Arc<AtomicBool>` in `apply`/`on_dispose`.
4. **Web UI (`web/src/lib/components/Plugins.svelte`, `web/src/lib/components/Settings.svelte`) — M2 + M6 fixes**:
   - Add `plugin.compression` and `plugin.ponytail` to `BUILTIN` in `Plugins.svelte:8-13`.
   - In `Settings.svelte:188-201` (Ponytail level picker) and `:310-330` (compression controls), show a subtle disabled notice linking to `/plugins` when the corresponding plugin is disabled (NOT `DraftSession.svelte`, which has no Ponytail picker).
5. **Docs**: update `docs/guide/plugins.md`, `crates/api/AGENTS.md:37,52`, `crates/core/AGENTS.md:51`.

## Acceptance

- See the audited implementation plan above.

## Notes

- Out of scope: not recorded when this ticket was written.
