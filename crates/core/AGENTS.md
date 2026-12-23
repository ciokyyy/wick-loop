# AGENTS.md — crates/core

## Reviewer subagents

`steer::is_reviewer_role` identifies reviewer roles (`spec`, `standards`, `design`); `steer::SubagentReport` carries subagent identity (`session_id`, `role`, optional `title` and `ticket_path`) and report metadata for every subagent role; `title` is report-card metadata and `enqueue_report`'s parent steer header never includes it, omitting an empty `ticket_path` for non-reviewer roles. `enqueue_report` persists each distinct submission before acceptance and rolls back failed writes; queue mutations save under the entries lock. Direct and factory queue loading both requeue in-flight entries. `tests/reviewer_reports.rs` covers repeated reports, restart and storage failure.


## Purpose

Defines shared workspace foundational types:
- `Context`: scoped services registry and cancellation token tree
- `EventBus`: typed event publish/subscribe. It counts unnumbered (seq 0) events a persister has not stored yet; `settled(limit)` waits for that backlog so the runner numbers its own events after the proxy's thinking and usage (`persister_started`, `event_stored`, `events_lost` are the persister's side). Without a persister it never waits.
- `id`: unique identifier generation
- `providers`: the endpoint registry (`ProviderEndpoint`: id, name, pi’s default `baseUrl`). `KEY_PROVIDERS` / `key_provider` feed the key UI; `OAUTH_PROVIDERS` adds Codex at `https://chatgpt.com/backend-api`. `proxy_provider` resolves both kinds for signed proxy routing. The pi harness uses the same descriptors; OAuth endpoints never appear as API-key providers and the registry contains no credentials
- `tool_policy`: `ProjectTool{name,url,enabled,kind}` (`ProjectToolKind` `mcp` default or `builtin`), `MAX_TOOLS` (128), `valid_tool_name` and `ToolPolicy`, the one per-Project gate for MCP servers (a listed server follows its switch, an unlisted one is on unless gated) and switchable built-ins (`toolset::is_toggleable`: `Surface::Bridge` rows only, 14 tools; `execute`, `submit`, proxy tools and `build` never switch).
- `toolset`: the single declaration of every tool's name, surface, ordered parameters, return shape, Prompt Store id, caller roles and availability needs. `ALL` has 21 rows across `Surface::Mcp` (`execute`, `submit`), `Surface::Bridge` (14 Python-callable built-ins with ordered `ParamSpec`, `returns`, `data_fields` and `summary`), `Surface::Proxy` (4) and `Surface::Internal` (`build`). `mcp()`/`bridge()`/`proxy()`/`schema_json()`/`allows()`/`available()`/`is_proxy()` and `Entry::python_signature()` are the questions the crates ask it; only `Mcp` and `Proxy` rows carry JSON schemas.

## Steering

`SteerQueue` persists entries to the Session's `steer_queue.json` and reloads
in-flight entries as pending. An entry is delivered when the upstream returns a
2xx response head; a non-2xx or a connection failure before the head requeues it.
`begin_request`/`end_request` hold a per-Session in-flight flag, so `wake_if_idle`
fires a waker only when no request is in flight and the queue is not empty. One
wake drains the whole queue as a single `"\n\n"`-joined prompt, with every queued image attached in order.
A voice steer sets `SteerEntry.voice` (serde default false); when any drained entry has it, the model-bound joined prompt gets `\n\n[Note: part of this message is voice-transcribed and may contain recognition errors.]` once via `with_voice_note`, while the stored entry and queued/delivered event payloads keep clean text and add `voice: true`.
`set_turn_active` is async and returns the entries a turn end releases: it seals
every open batch, and a sealed batch with no pending member flips its `Held`
reports to `Pending` together.
`SteerEntry.batch` names the barrier; `register_batch_member` rejects a sealed
batch or a child already pending in one, `unregister_batch_member` drops an
empty batch or releases a sealed one, and `complete_batch_member` moves a
finished child to `completed_ids`. The queue persists `{ entries, batches }`
while any batch is open and a bare array otherwise; reload preserves `Held` and
requeues only `InFlight` as `Pending`. `SessionEvent::steer_queued` builds the
one `SteerQueued` payload for a plain steer and a Subagent report, adding
`batch` when the entry belongs to a batch and `voice: true` when voice-transcribed.
`SteerQueue::delivered_event` carries `id`, `kind`, `text`, `route` and
`imagesCount`, plus `batch` and `report` when set and `voice: true` when voice-transcribed.
`expire_batches(now)` closes every batch past `deadline_at`: it prepends a
timeout notice, adds a synthetic `timed_out` report for each pending member and
releases the batch. `reconcile_on_startup` seals pre-restart batches, closes
orphaned pending members as `errored` reports when no turn is active, and
returns the released entries.

## Child DOX Index

(none)

## Title events

`EventKind::SessionTitle` serializes as `session_title` with `{ "title": "..." }` data after metadata persistence. It changes neither turn status nor usage.

## Plugin kernel

`Plugin` exposes a stable `name()` and a defaulted `meta()` returning `PluginMeta` (`id`, `title`, `description`, `PluginKind::Builtin/External`, `default_enabled`). `Context::registry<T>()` stores one typed `Registry<T>` on the shared root state, so child and sibling scopes see the same extension points while regular `provide`/`get` service shadowing stays scope-local. `Registry::register_scoped(ctx, item)` registers an item on the calling scope and attaches an `on_dispose` handler that removes that exact item when the scope is disposed; re-applying on a fresh scope restores it. `EventKind::PluginsChanged` serializes as `plugins_changed` for daemon-wide plugin lifecycle notifications.
