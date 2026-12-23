---
type: note
---
# Ember-comments sweep audit (repo-wide)

Scope: `crates/` (`proxy`, `prompts`, `tools`, `core`, `store`, `daemon`, `api`, `spike`, `harness*`), `web/src/`, `web/vite.config.ts`, `scripts/`.
Excluded: `crates/proxy/tests/fixtures/`, `crates/proxy/parity/golden/`, `web/src/lib/api/schema.d.ts`, `web/src/app.css` (0 comments).

Note on prior sweep (`07c6c74`): `scripts/check-comments` only counts whole-line `//` comments (`///`, `//!`, `//`), ignoring `/** */` JSDoc/block comments, `<!-- -->`, and `#` script comments (`scripts/check-comments:5` excuse). Current whole-line `//` count is 2,282 vs 2,290 budget across 153/154 files; the remaining items below are doc-comment tautologies, JSDoc blocks, stale comments, excuses, and post-`07c6c74` decision records.

## Counts by bucket

| Area | Tautology | Excuse | Stale | Decision record | Out of scope / kept | Est. deletable lines (tautology + stale + excuse) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| `crates/proxy` + `crates/prompts` | 28 blocks (~55 lines) | 6 (~10 lines) | 5 (~7 lines) | ~350 blocks (~900 lines; ~10 policy records lack ADRs) | 3 | ~72–78 |
| `crates/tools` + `crates/core` + `crates/store` | 108 blocks (128 lines) | 0 | 2 blocks (4 lines) | 287 blocks (469 lines; 15 clusters lack ADRs) | 1 | ~132 |
| `crates/daemon` + `crates/api` + `crates/spike` | 141 lines | 5 | 4 | 215 lines (21 clusters lack/partial ADRs) | 3 | ~150 |
| `crates/harness*` | 16 lines | 1 | 5 | 112 lines (~13 items lack ADRs) | 2 | ~22 |
| `web/src` + `web/vite.config.ts` + `scripts/` | 26 units | 1 | 5 | 87 units (61 covered by ADRs 0067–0074, 26 lack ADRs) | 3 | ~105 (incl. 61 covered by 0067–0074) |
| **Total** | **~366 lines** | **13** | **21** | **~1,700+ lines (most already ADR-backed or contract `///`)** | **12** | **~480 lines** |

## Excuses (delete only after filing an issue)

| Path:line | Comment | Issue to file |
| --- | --- | --- |
| `crates/harness-claude/src/lib.rs:264` | `.claude.json` is only seeded. Best effort: a failure leaves the files as they were. | Credential sync failures in `sync_account`/`sync_credentials`/`Syncer::run` are silently swallowed with `let _ =`. |
| `crates/proxy/src/compressor.rs:149-150` | Phase 1 ships the native implementation; a future proxy-backed compressor implements the same operations. | `Compressor` trait has one impl (`NativeCompressor`) and dead default methods/docs for an unbuilt backend. |
| `crates/proxy/src/wire.rs:1512` | Accepted for parity; phase 1 has one tier | `decompress` advertises `full` parameter that `parse_decompress_call` ignores. |
| `crates/proxy/src/nudge.rs:141-143` | Phantom-pressure guard (reference a7cbfd12f, #5865): an estimate-grade reading runs ~3x the billed size... | Unmeasured 3x estimate-vs-billed workaround behind `NudgeConfig::estimate`. |
| `crates/proxy/src/meter.rs:118-122` | Gemini implicit caching: that inclusion is inferred, not verified. | Published usage infers Gemini implicit cache token inclusion without verification. |
| `crates/prompts/src/tests.rs:53-55` | The prompts crate cannot depend on the tools crate..., so this list is pinned here... | Hand-maintained `OFFERED_TOOLS` mirror in `prompts` tests instead of shared core metadata. |
| `crates/proxy/src/server.rs:1549-1550` | ...the single-range form (`start`, `end`, `summary`, `topic` at the top level) is still accepted. | Legacy single-range `compress` schema compatibility branch with no retirement plan. |
| `crates/api/src/sse.rs:74-82,102-107` | Stream `release_freed_heap()` (`libc::malloc_trim(0)`) injected via `filter_map` | Heap retention workaround during large SSE replays without an ADR or root-cause bound. |
| `crates/api/src/push.rs:25-26` | The VAPID contact; Chrome refuses a signed request that names none. (`mailto:emberloop@localhost`) | Hardcoded placeholder VAPID contact email + silent empty-key fallback in `generate_keys`. |
| `crates/api/src/supervision/mod.rs:70-81` | `Supervisor::with_retry_backoffs` test-only prod seam | Public constructor exists solely for tests to inject `[Duration::ZERO; 2]`. |
| `crates/api/src/project_clone.rs:44-49` | `clone_within(..., timeout)` test-only prod seam | Public timeout parameter exists solely for tests (`CLONE_TIMEOUT`). |
| `crates/daemon/src/runner.rs:930-933` | A question pending for the user is not visible to the daemon... | Partial settled-state check for todo reminders parked in `AGENTS.md`. |
| `scripts/check-comments:5` | `shortcut: counts only whole-line // comments; /* */ and <!-- --> are not counted, upgrade if they creep in.` | Comment ratchet ignores JSDoc `/** */`, `/* */`, `<!-- -->`, and `web/vite.config.ts`. |

## Stale comments (delete or fix code)

- `crates/harness/src/lib.rs:24` — lists `off`, `low`, `medium`, `high` (`EFFORTS` is `low`/`medium`/`high`/`xhigh`/`max`).
- `crates/harness/src/lib.rs:69` — documents unused `HarnessSession::resume`.
- `crates/harness/src/lib.rs:95` — claims `set_thought_level` updates live thinking effort (Claude returns `Ok(())` no-op).
- `crates/harness-acp/src/lib.rs:31` — describes `session/load` replay for model/level when primary path uses `thinking_level`.
- `crates/harness-pi/src/lib.rs:141` — documents `PiHarness::models()` as live probe; production uses `catalogue()`.
- `crates/proxy/src/compressor.rs:182` — references non-existent `apply` on `Compressor`.
- `crates/proxy/src/compressor.rs:149-150`, `wire.rs:1512` — "Phase 1" wording.
- `crates/prompts/src/defaults.rs:7` & `lib.rs:22-23` — `SUPERPOWERS` constant pointing at `prompts/ember.md`.
- `crates/prompts/src/tests.rs:49-51` — test asserting deleted `skill.codebase-memory` is absent.
- `crates/tools/src/read.rs:211-213` — cites deleted `crates/pi-mcp/src/output.rs`.
- `crates/tools/tests/contract.rs:382` — `LEGACY_DENIED` captured from deleted `Toolbox::denied_reason`.
- `crates/api/src/driver.rs:26` — "Failures must reach the caller" contradicted by default `Ok(())` at `:32-33`.
- `crates/api/src/driver.rs:41` — "any API router built without a daemon" (no such router exists).
- `crates/daemon/src/lib.rs:1041-1042` — duplicates `update.rs:525-533` update-notice claim.
- `crates/api/src/status.rs:37-47` — doc names one relation while enum has 4 variants.
- `web/src/lib/feed.ts:85` — `agy reports MCP tools as el_<name>, pi as mcp__el__<name>` (misses `mcp_el_`, which `:87` fails to strip).
- `web/src/lib/toolRuns.ts:3` — references "the Go tool feed model".
- `web/src/lib/api/types.ts:3,86` — dangling `(D2/D3)` / `D8` refs to untracked `.scratch/arch-review/decisions.md`.
- `web/src/lib/notify.ts:9` — `uisfx may only start an AudioContext...` (`uisfx` is not a browser API or repo symbol).

## Tautology paths (summary)

- `crates/tools`, `crates/core`, `crates/store`: 128 lines across 40 files (`mcpclient.rs` 14, `skills.rs` 14, `lib.rs` 8, `mcp_host.rs` 8, `core/providers.rs` 7, `core/toolset.rs` 7, `core/steer.rs` 6, `figcraft.rs` 5, `mcpclient/sse.rs` 5, `execute.rs` 4, `skillpath.rs` 4, etc.; full line list in `/root/.local/share/emberloop-rs/sessions/ses_a582a14b7bc8/agent-work/comments-sweep.tsv`).
- `crates/daemon`, `crates/api`: 141 lines (`api/src/state.rs` 16, `api/src/push.rs` 14, `daemon/src/lib.rs` 13, `api/src/build.rs` 12, `daemon/src/update.rs` 11, `api/src/routes.rs` 8, `api/src/supervision/mod.rs` 6, `daemon/src/runner.rs` 5, etc.).
- `crates/proxy`, `crates/prompts`: 28 short blocks (~55 lines).
- `crates/harness*`: 16 lines (`harness/src/lib.rs:85`, `harness-acp/src/lib.rs:35,61,67,92`, `harness-agy/src/lib.rs:68`, `harness-claude/src/lib.rs:131,337,371,571,603,1076`, `harness-claude/src/parser.rs:6,24`, `harness-claude/tests/claude.rs:1`, `harness-pi/src/lib.rs:158`).
- `web/src`: 26 units (`route.ts` 6, `cache.ts` 4, `feed.ts` 3, `SessionList.svelte` 3, `brands.ts` 2, `contextMeter.ts` 2, plus 6 singletons).

## Decision records needing ADRs (grouped)

- **Proxy & prompts**: fold/cache economics (`server.rs:1526-1541`), `compress` dual arg form, phantom-pressure guard (`nudge.rs:141-143`), nudge bands/floors (`nudge.rs:15-35`), estimate-vs-billed (`history.rs:403-409`), goldfish/reviewer proxy policy, `_raw` replay precedence, frozen schema table (`wire.rs:1501`), default-off `ctx_spill_enabled`.
- **Tools, core, store**: `craft.rs` D8/filmcraft, `jail.rs` vs `resolve_any`, `toolset.rs` `Advertise::Never`, `steer.rs` idle delivery (`deliver_idle`), `mcpclient.rs` backoff & warmup, `mcpclient/cache.rs` cache key, `browser.rs` idle close, `store/blocks.rs` & `event_log.rs` tail paging & `sessions.rs` archive guard, `skillpath.rs` backup/lock, `personas.rs` 4-level search, `execute.rs` per-turn NDJSON bridge, `lib.rs` env prelude & warming state.
- **Daemon & api**: `status.rs` 30s storage cache & `cpu_cache`, `sse.rs` 2000-event `malloc_trim`, `supervision/mod.rs` 2s/5s retry backoffs, `routes.rs` `/history` D8, `push.rs` 30s visibility grace, `project_clone.rs` clone policy, `login.rs` agy oauth loopback, `pidev.rs` pi.dev merge, `update.rs` `prune(3)` & non-GitHub fallback, `digest.rs` redaction/attribution, `runner.rs` switch/idle/banner rules, `tooldisplay.rs` FIFO finish, `build.rs` retention/caps, `skills.rs` BM25 rank, `attachments.rs` git-ignored storage.
- **Harnesses**: `harness/src/lib.rs` role/effort semantics, `harness-claude` credential sync & parser invariants, `harness-agy` startup/resume, `harness-pi` fake-pi env contract.
- **Web & scripts**: `vite.config.ts` dev proxy/CSS injection/`threads` pool, `notify.ts` 20s heartbeat, `types.ts`/`feed.ts`/`history.ts`/`markdown.ts` wire shapes, `gen-icons.ts` maskable safe circle. (61 existing JSDoc comments in `web/src/` duplicate ADRs `0067`–`0074` and can be deleted outright.)

## Ratchet gap

`scripts/check-comments` checks only whole-line `//` comments and skips `web/vite.config.ts`, `/** */` JSDoc blocks, `/* */`, `<!-- -->`, and `#` comments in `scripts/`. Extending `scripts/check-comments` (or adding a `--jsdoc` pass) with `scripts/comment-budget.tsv` seals the escape hatch.
