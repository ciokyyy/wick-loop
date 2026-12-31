---
type: spec
status: implemented and live (Wick 0.0.229; 0.0.230 built; history in build-log.md and improve-log.md)
---

# Hermes ↔ Wick native bridge (plugins on both sides)

## Goal

Two native plugins that make Hermes and Wick talk directly, with session context carried
automatically and the other side woken automatically:

- Hermes tool `wick_send` → wakes a Wick session (prompt via Wick daemon HTTP API).
- Wick MCP tool `plugin.hermes-bridge.hermes_send` (called inside `execute`) → wakes a Hermes
  session through Hermes's own `ctx.inject_message` (no WebSocket hack, no CLI hint).

The session pairing is remembered on the Hermes side, so Wick only has to say *which Wick
session it is*. The pairing rules are under "Pairing" below.

The shell helpers `wick-say` (Hermes side) and `hermes-wake` (Wick side) stay as the fallback and share the
same pairing state.

## Non-goals

- No panel, no streaming, no file transfer.
- No changes to Hermes core. Wick got three: dotted MCP server names (0.0.226), the feed row under "Wick feed" (0.0.227),
  a prompt or steer that finishes when its sender goes away (0.0.228), and an error plus `idle` at the daemon start
  for a turn that died with the daemon (0.0.229), which the parent agent of a subagent hears of once (0.0.230).
## Processes & ports (this host)

| Thing | Where |
|---|---|
| Wick daemon API (loopback, no auth) | `http://127.0.0.1:3000` |
| Hermes gateway + webapp + plugin host process | `hermes.service` (pid of `gateway run --replace`), WS gateway `127.0.0.1:9120` |
| Hermes plugin `wick-bridge` HTTP listener | `http://127.0.0.1:9177` (loopback; POSTs need the token) |
| Hermes plugin dir | `/root/.hermes/plugins/wick-bridge/` |
| Hermes plugin state/log | `/root/.hermes/wick-bridge/state.json`, `bridge.log` |
| Wick external plugin dir | `/root/.config/emberloop-rs/plugins/hermes-bridge/` |
| Wick config root | `/root/.config/emberloop-rs/` (mcp.json, plugins.json) |
| Wick repo (this spec) | `/root/projects/emberloop-rs` (project `proj_e4b40d5f94a3`) |

## Architecture

```
Hermes agent turn
  └─ tool wick_send(session|new, text)            [in-process Hermes plugin, gets session_id kwarg]
       ├─ target: session, else active[chat], else the chat's newest pair, else a new Wick session
       ├─ POST 127.0.0.1:3000/api/sessions/{sid}/prompt {text + footer, origin}
       └─ state.json: pairs[wick_session] = owner chat, active[chat] = wick_session

Wick session (agent inside execute)
  └─ tools.call("plugin.hermes-bridge.hermes_send", text=..., wick_session="ses_...")
       └─ MCP stdio server (spawned by Wick for plugin.hermes-bridge)
            └─ POST 127.0.0.1:9177/incoming {wick_session, text}
                 └─ Hermes plugin listener thread
                      ├─ target: hermes_session, else pairs[wick_session]
                      ├─ state.json: pending[chat] += message     (retry thread, every 5 s)
                      └─ ctx.inject_message(content, role="user", session_key=<route key of the chat>)
                           → "Message from 🤖 Wick · <title>" in that chat; Hermes replies with wick_send
```

Both directions are **async wake**: the sender gets an immediate delivery ack, the receiver
processes the message and answers by calling the opposite tool. No long-held HTTP waits.

### Session identity

- Hermes durable session key: `local-<sha256>` (same value as `HERMES_SESSION_ID` in the tool
  env and `session["session_key"]` in the TUI/desktop session table).
  The bridge tools take it only from the `session_id` kwarg injected into the handler
  (`tools/registry.py` signature-inspected kwargs). `HERMES_SESSION_ID` is not a fallback: in the
  gateway process it holds whichever chat ran last. A Hermes subagent counts as its parent chat.
- `inject_message` does not take that id. It takes the gateway route key, `agent:main:local:dm:<first id of
  the chat>`. With a wrong key it returns True and drops the text. `wick_send` records the key of a messaging
  chat (Telegram etc.) in `routes`, because it cannot be derived.
- Fragile: this depends on Hermes internals that are not plugin API: the route key format,
  `gateway.run._gateway_runner_ref`, `local_live_for_route` and `bound_session_key`. After a Hermes update run
  `hermes-bridge/check_hermes.py` and `python3 e2e.py`. `wick_status`, called by the model in a Hermes chat, checks these
  names (`delivery`). If a private name is gone, messages to local chats go through `hermes-wake` (see "Inbound listener"),
  later but not lost. Without `_gateway_runner_ref` the listener still starts (the process holding `listener.lock`
  runs the retry thread that starts it) and delivery goes through the `hermes-wake` client; `wick_status` then reports `delivery` as `ok: gateway client (...)`, not `broken`. Two more standing risks (iteration 24): a token file no other process can read makes every POST 401 until fixed (a deleted file is recreated on the next call; recovery is delete + reload, rotation is replace + reload), and the core/web commits behind this bridge — including the 0.0.230 subagent-death notice and the dotted-MCP-name fix — exist only locally, so a release built from a checkout without them loses the Hermes row in the Wick UI and makes `hermes_send` uncallable. Messaging chats (Telegram etc.) are also still untested live: none is configured on this Hermes.
- Wick session id: `ses_<hex>`. In `bash`/`execute`, `WICK_SESSION_DIR` is exported as
  `<data root>/sessions/<sid>` (crates/tools/AGENTS.md); the skill tells the agent to run
  `basename "$WICK_SESSION_DIR"` once per session and pass it.

### How the bridge works (one screen)

- **Inbound (Wick → Hermes):** `hermes_send` (MCP) → `POST 127.0.0.1:9177/incoming` with `X-Bridge-Token` (`wick-say` never posts here; it talks to Wick on :3000) →
  the process holding `listener.lock` → brake peek → pairing resolves the chat
  (asked → owner → `last_hermes_session`) → saved into `pending` (at most 50 per chat) → injected at once, or the retry thread
  (every 5 s, first tick immediate) opens the closed chat (`hermes-wake --open`, at most once a minute per chat, reset on
  reload), injects, or falls back to the gateway client (`hermes-wake --raw`). Same message id within 120 s or still
  pending → `"duplicate": true`, nothing sent twice.
- **Outbound (Hermes → Wick):** `wick_send`, `wick-say` or `hermes-wake` → the prompt is saved in `starting` → posted to
  Wick's prompt API (proxy-free, quoted id) → the start is confirmed from `/history`; an unreadable history never settles
  or guesses, it waits. Order is kept per session; a queued prompt is sent for up to 1 hour.
- **Pairing:** one Wick session belongs to one owning Hermes chat (the first it paired with; subagents count as their
  parent chat, cron never owns). Writing from another chat does not move the pair. A deleted chat gets one successor that
  inherits its pairs.
- **Brake:** both directions count per chat and per Wick session (preview before a deleted chat is resolved, charged only
  when a send is accepted, every id counted even at the limit). Over the limit (`WICK_BRIDGE_BRAKE_MAX`/
  `WICK_BRIDGE_BRAKE_WINDOW`, default 30/hour) → 429 `brake: NOT sent`. `wick-brake clear [who]` resets.
- **Token gate:** every POST needs `X-Bridge-Token` matching `~/.hermes/wick-bridge/token` (0600, 64 hex, read per call,
  constant-time compare; missing or wrong → 401). `/health` is open and returns only `{"ok": true}`. Recovery: delete the
  file and reload (a new token is created); rotation: replace its contents and reload — clients read per call.

## Part A — Hermes plugin `wick-bridge`

### Files

`/root/.hermes/plugins/wick-bridge/plugin.yaml`

```yaml
name: wick-bridge
version: "0.1.0"
description: Native bidirectional bridge between Hermes and Wick (send + wake, session-pinned).
author: Sebastian
```

`/root/.hermes/plugins/wick-bridge/__init__.py` — stdlib only, `def register(ctx): ...`
(pattern: `/root/.hermes/plugins/rtk-rewrite/__init__.py`).

### register(ctx)

1. `ctx.register_tool(name="wick_send", toolset="wick-bridge", schema=..., handler=..., description=...)`
   Signature: `register_tool(name, toolset, schema, handler, check_fn=None, requires_env=None, is_async=False, description="", emoji="", override=False, ...)`
   (`hermes_cli/plugins_context.py:560`).
2. `ctx.register_tool("wick_list_sessions", "wick-bridge", ...)`.
3. `ctx.register_tool("wick_status", "wick-bridge", ...)`.
4. Start the retry thread for `pending`. The one from before a reload stops by itself.
   It also starts the listener, but only in the process that owns the flock on `listener.lock` in the bridge state directory (held until the process exits): the owner alone binds `127.0.0.1:9177` and runs the pending flush and waiting-start checks (within 5 s); every other process that loads the plugin idles there, while `wick_status` still answers. `ThreadingHTTPServer(("127.0.0.1", 9177), Handler)`, port override env `WICK_BRIDGE_PORT`. A failed bind is logged once and tried again every 5 s; the tools still work. The state lock protects only state edits, never the network call: a pending flush sends outside any lock (under a per-chat mutex), so a slow delivery never blocks the other tools on `state.json`.
5. Keep `ctx` and `handle` in `sys._wick_bridge_live`, which survives a plugin reload. The old listener thread keeps
   the port and calls the new `handle`. The `Handler` class itself changes only with a gateway restart.

### Tool handlers

Handlers: `def handler(args: dict, **kwargs) -> str`, return a JSON string.
Hermes session: `kwargs.get("session_id")`.

`wick_send` args: `{session?: string, new?: bool, project?: string, title?: string, text: string}`
- If `session` given: `POST http://127.0.0.1:3000/api/sessions/{session}/prompt {"text": body, "origin": "hermes"}`.
- Else, without `new`, `title` or `project`: continue the chat's current Wick session. If it has
  none, or that one was deleted, create one.
- Create: `POST /api/sessions {"projectId": project or state.default_project or "proj_e4b40d5f94a3", "title": title or "Hermes"}`;
  take `id` from response, then prompt it.
- `body = text + bridge_footer(wick_session, hermes_session)` (exact footer below).
- Pair a created session before its first prompt, any other after the prompt was accepted.
- Return `{"ok": true, "wick_session": "...", "hermes_session": "..."}` or `{"ok": false, "error": "..."}`.

`wick_list_sessions` args: `{limit?: int (default 15), project?: string}` → `GET /api/sessions`,
return compact JSON `[{"id","title","updatedAt","projectId"}]` newest first (filter by projectId
if given).

`wick_status` args: `{}` → `{"wick_daemon": "ok"|"unreachable", "listener": "ok"|"down", "delivery": "ok"|"ok: gateway client (...)"|"broken: <what>"|"unknown: <why>", "pairs": n, "braked": ["<id>"], "brake_limit": n, "brake_window": seconds, "brake_reason": ["<id>: n/limit in the window; next possible at HH:MM"], "pending": n, "last_hermes_session": "..."}`.

A prompt is answered by Wick only when the engine has started. `wick_send` waits 1 s for that (normally 0.3 s for a
cold session, 0.01 s for a running one), then returns `ok: true`. If the start fails later, the chat gets a notice
`wick_send to <ses> failed after it was accepted: ...`. Wick's `?async=true` is not used, because it hides that failure.
The prompt is saved in `starting` before it is sent and stays there until the start is confirmed. After a gateway or Wick
stop the retry thread reads the outcome from `GET /api/sessions/<ses>/history`. If the prompt is not in that log it is sent
(again), for up to 1 hour; after that a notice says it never reached Wick. If it is in the log without an outcome for 130 s,
the notice says that Wick shows no start. While Wick is down, `wick_send` answers `ok: true` with `"queued": true`.
So does a newer `wick_send` to a session that still has an unsent one: they go out in order, one per pass (5 s). `wick-say` in a Hermes chat does the same: it queues behind a waiting start, and while Wick is down it saves its prompt in `starting` for the retry thread instead of failing. Plain-shell `wick-say` is unchanged.
HTTP to Wick: `urllib.request`, timeout 15s (prompts 120s), `Content-Type: application/json`, errors returned
as `{"ok": false, "error": "<status> <body[:200]>"}` (never raise into the agent).

### Inbound listener (Wick → Hermes)

- `GET /health` → 200 `{"ok": true}`. Open on purpose: it carries nothing else.
- `POST /incoming` body `{"wick_session": "ses_...", "text": "...", "hermes_session": optional}`.
  The Hermes chat is resolved by the rules under "Pairing"; none ⇒ 404
  `{"ok": false, "error": "no hermes session mapped"}`, and a `wick_session` that is not a `ses_` id
  without `hermes_session` ⇒ 404 `wick_session required: ...`.
  `content = "Message from 🤖 Wick · <Wick session title> (@wick):\n" + text + "\n\n" + reply_note`
  where reply_note = `[wick-bridge wick_session=<id> msg=<message id>] To answer, call the wick_send tool with session="<id>". ...`
  The content is saved in `pending` first, then injected, oldest first.
  Delivered → 200 `{"ok": true, "hermes_session": "..."}`.
  Chat not loaded in the gateway, or injection refused → 200 with `"queued": true` as well. A thread retries
  (it runs in every process that registers the plugin, gateway or not, so no `_gateway_runner_ref` is needed for it)
  every 5 s, also after a restart or reload. Do not resend. Hermes closes a chat about 5 minutes after its last turn when
  no client views it, so the thread first opens a local chat with `hermes-wake --open <id>`, at most once a minute per chat; a plugin reload resets that throttle, so its first tick can reopen at once (iteration 23).
  Still not delivered in the open chat (a Hermes update renamed a private name) → the thread sends it with
  `hermes-wake --raw`, as a gateway client like the desktop app. Log line `client hermes=<id> rc=0`.
  Same message id again while it waits, or within 120 s → 200 with `"duplicate": true`; nothing is sent. The id is a
  hash of Wick session, chat and text, so a resend after a timeout is caught. A changed text is a new message.
  After a crash between injection and save, the retry looks for `msg=<id>` in the newest 100 rows of the chat.
  Chat deleted → a new Hermes chat gets the message and `note` names the deleted one (Pairing rule 4). State not writable → 500.
  50 messages already waiting for that chat → 429; the new one is refused, the waiting ones stay.
  Brake reached (see "Brake") → 429 `brake: NOT sent. ...`.
  Body over 64 KiB → 413 from its Content-Length header, before the body is read (the rest is drained, bounded, so the client sees the 413); the reply asks for a file path instead. Bad JSON, a bad id or empty text → 400.
  An `Origin` header or a foreign `Host` → 403, a content type other than `application/json` → 415: a web page open in
  a browser on this host could otherwise write to a chat. Every POST also needs the listener token: a 64-hex secret in `~/.hermes/wick-bridge/token` (0600, created by the plugin or install.sh when absent, never logged), sent as `X-Bridge-Token` and compared in constant time; missing or wrong → 401. The plugin reads the file per call, and so do the Wick-side MCP, `wick-say`, check_hermes and the e2e, so rotating it is: write a new 64-hex secret into the file (or delete it and reload — a new one is created) and reload the plugin; clients pick it up at once. A deleted file is no outage: the plugin creates a fresh token on the next call.
  Control characters are dropped, `[wick-bridge` in the text becomes `(wick-bridge`, and the reply note says that an
  agent wrote the text, not the user.
- The listener's handler class stays from the first plugin load, so it only calls `_serve`, which a reload replaces.
- Listener never blocks: `inject_message` just queues; the Hermes turn runs on its own thread.
- Log every req line to `/root/.hermes/wick-bridge/bridge.log` (rotating-ish: append, cap ~1 MiB).

### Exact message formats (keep them stable; both UIs match on them)

Hermes → Wick prompt appended by `wick_send`:

```
[hermes-bridge] from Hermes session <hermes_session>. To reply, inside execute call:
tools.call("plugin.hermes-bridge.hermes_send", text="<your reply>", wick_session="<wick_session>", hermes_session="<hermes_session>")
Reply only when you have a substantive answer or a handoff; otherwise do not reply.
```

The shell helper `wick-say` ends its prompt with `[bridge] To reply to Hermes (session <id>) run in shell: hermes-wake ...`,
or with `[bridge] from Hermes` under `--no-hint`.

Wick → Hermes content:

```
Message from 🤖 Wick · <Wick session title> (@wick):
<text>

[wick-bridge wick_session=<id> msg=<message id>] To answer, call the wick_send tool with session="<id>". If no reply is needed, just note it and do nothing.
```

The first line must match Hermes desktop's `AGENT_MESSAGE_RE`, so the name loses `:()` and is cut at 64 characters.
Hermes then shows a subagent-style notice, not a user message. `hermes-wake` sends the same first line (not with `--raw`).

### Wick feed

`wick_send` and `wick-say` post `"origin": "hermes"`. Wick (0.0.227 and later) keeps it in the prompt and steer events,
and refuses an unknown value with 422. `FeedRows.svelte` shows such an event as a collapsed row `Message from Hermes`.
`hermesBody` in `web/src/lib/feed.ts` cuts the footer; a changed footer stays visible, but the row stays a Hermes row.
Older daemons ignore the field. Prompts stored before 0.0.227 have no origin and show as plain user bubbles.

### Pairing

1. The first Hermes chat a Wick session is paired with owns it for good: the chat that created it,
   or the first one it exchanged a message with. Later messages from other chats do not move it.
2. A reply without `hermes_session` goes to the owner. With `hermes_session` (the footer names the
   asking chat) that one message goes there and the owner stays.
3. A Wick subagent without a pair uses the owner of its `parentId` chain.
4. Only a Wick session without a pair falls back to `last_hermes_session` (never a cron run), and then keeps it.
   A deleted chat is replaced at the first message for it: `hermes-wake --create` makes one chat, named like the Wick
   session (a chat that already has this title is used), and it takes over all pairs, waiting messages and the current Wick
   session of the deleted one. If that fails, messages wait and the bridge tries again every minute. Archived is not deleted.
5. A Hermes subagent uses the pair of its parent chat. A session it names or starts does not become the parent's
   current one, unless the parent has none. The shell helpers find the parent in Hermes's `state.db`. Compaction keeps the chat id (Hermes compacts in place).
6. `wick-say` and `hermes-wake` load this plugin and use the same state, under a file lock. Like `wick_send`, plain
   `wick-say` starts a Wick session (default project) when the chat has none. Outside a Hermes chat it takes the latest one.

Check: `python3 test_pairing.py` in this folder (offline).

### Brake

Two agents that answer each other never stop by themselves. Rule: one Hermes chat, and one Wick session, takes part in at
most 30 bridge messages an hour by default, both directions together (`BRAKE_MAX`, `BRAKE_S`). The busiest real chat had 6.

- Message 30 is delivered and ends with `Bridge brake: this was message 30 in an hour ... Do not answer; tell the user.` The brake is peeked before the target is resolved and charged only once a send is confirmed (delivered, queued, waiting or parked), once per id per message; a failed send, a duplicate and a refused message are never counted.
- The next one is refused, not queued: `brake: NOT sent. ... Next one possible at HH:MM.` This holds for `wick_send`,
  `hermes_send`, `wick-say` and `hermes-wake`, and `new` does not get around it. It opens by itself as the hour passes.
- Not counted: duplicates, refused messages, and the bridge's own failure notices. A message that creates a Wick session
  counts for the chat only. `wick-say` from a plain shell is a person, so it has no brake.
- `braked` in `wick_status` lists the chats and sessions at the limit; `bridge.log` has `brake reached` and `brake refused`.
  `wick_status` also returns `brake_limit`, `brake_window` and `brake_reason` (per id at the limit: count over limit in the window, next possible time). The limit comes from `WICK_BRIDGE_BRAKE_MAX` at plugin load (default 30; invalid or below 1 falls back to 30) and the window from `WICK_BRIDGE_BRAKE_WINDOW` (default 3600 s; invalid or below 1 falls back to 3600), so changing either needs the gateway (or shell helper) restarted; at any other window the brake wording counts seconds instead of an hour. `wick-brake status` prints this `wick_status` JSON from a shell, and `wick-brake clear [who]` forgets the counts (everyone, or one chat/session id) to restart a braked loop by hand.
### State file

`/root/.hermes/wick-bridge/state.json` (created on demand, atomic replace via tmp+rename; one that does not parse is kept as `state.json.broken`):
`{"pairs": {"ses_...": {"hermes_session": "local-...", "title": "...", "updated": 1767...}}, "active": {"local-...": "ses_..."}, "routes": {"<chat id>": "agent:..."}, "pending": {"<first chat id>": [{"wick_session": "ses_...", "content": "...", "at": 1767..., "msg": "<message id>"}]}, "seen": {"<message id>": 1767...}, "last_hermes_session": "local-...", "starting": {"<message id>": {"wick_session": "ses_...", "hermes_session": "local-...", "text": "<prompt with footer>", "at": 1767...}}, "default_project": "proj_e4b40d5f94a3"}`
`pairs` maps a Wick session to its owner chat; `active` maps a chat to its current Wick session;
`pending` holds undelivered messages, at most 50 per chat (count in `wick_status`); `tried` marks one whose injection
has started. `seen` holds the message ids of the last 120 s. `starting` holds the prompts that are being sent or whose engine start is not confirmed yet.
`traffic` holds the times of the brake window's messages per chat and Wick session, for the brake.
### Hermes config activation

`/root/.hermes/config.yaml` under `plugins:` has `wick-bridge` in `enabled:`, and:

```yaml
plugins:
  entries:
    wick-bridge:
      allow_gateway_injection: true
```

Required: without `allow_gateway_injection` the listener gets False from `inject_message`
(log line "inject_message: gateway injection denied for plugin wick-bridge...").
A code change needs a plugin reload, not a restart: `reload_gateway_plugins(Path("/root/.hermes"))` from
`gateway.control_socket` in the Hermes checkout. `hermes plugins enable wick-bridge` does not reload a plugin that is
already enabled. Wick never restarts `hermes.service`.

## Part B — Wick external plugin `hermes-bridge`

Directory `/root/.config/emberloop-rs/plugins/hermes-bridge/` (model: `.../plugins/wickslate/`).
Follow Wick's own external-plugin contract in `.wick/docs/specs/plugin-system-wave3/` and
`crates/daemon/src/ext_plugins.rs` (RawManifest / RawMcp schema; `skills` = a single folder
name inside the plugin dir).

### plugin.json

```json
{
  "schemaVersion": 1,
  "id": "hermes-bridge",
  "title": "Hermes Bridge",
  "version": "0.1.0",
  "capabilities": ["sessions.write", "projects.read"],
  "mcp": {
    "command": ["python3", "${WICK_PLUGIN_DIR}/bin/hermes_bridge_mcp.py"],
    "env": {"HERMES_BRIDGE_URL": "http://127.0.0.1:9177"}
  },
  "skills": "skills"
}
```

`skills` is the name of one folder inside the plugin dir.

The daemon syncs the `mcp` block into `mcp.json` under key `plugin.hermes-bridge`, so inside
`execute` the tools are `tools.call("plugin.hermes-bridge.hermes_send", ...)`.

### MCP stdio server `bin/hermes_bridge_mcp.py`

- Python 3 stdlib only; newline-delimited JSON-RPC 2.0 on stdin/stdout; stderr for logs.
- Methods: `initialize` (reply protocolVersion echo/`2024-11-05`, serverInfo name
  `hermes-bridge` version `0.1.0`, capabilities `{"tools": {}}`), `notifications/initialized`
  (no reply), `tools/list`, `tools/call`; unknown method → -32601; malformed → -32700.
- Tools:
  - `hermes_send`: `{text: string, wick_session?: string, hermes_session?: string}`.
    `wick_session` default = basename of `WICK_SESSION_DIR` env if present, else `"unknown"`, which the listener
    refuses with 404 unless `hermes_session` is given.
    POST `{HERMES_BRIDGE_URL}/incoming` `{"wick_session","text","hermes_session"}` timeout 10s.
    Return text content = response JSON on 200; on non-200 or connection error return text
    `{"ok": false, "error": "..."}` with `isError: true` (so the Wick agent can fall back to
    `hermes-wake` if configured).
  - `hermes_status`: `{}` → GET `/health`; text content JSON.
- Never crash on bad input; always answer the request id.

### Skill `skills/hermes-bridge/SKILL.md`

Tells a Wick session how to find its id, send, answer, and read the result codes. The file is the source; do not copy it here.

### Registration

`POST http://127.0.0.1:3000/api/plugins/external {"path": "/root/.config/emberloop-rs/plugins/hermes-bridge"}` → 201.
Verify with `GET /api/plugins` (or the daemon's plugin status routes) that `hermes-bridge` is
present/enabled, `mcp.json` contains `plugin.hermes-bridge`, and a fresh session can call
`tools.call("plugin.hermes-bridge.hermes_send", ...)`.

## Testing

The source of the plugins and shell helpers is `hermes-bridge/` in this repository; its README says what goes where.

- `python3 test_pairing.py`: offline, 116 tests, about 68 s, tests `hermes-bridge/`. Pairing, queue, duplicates, listener guard, token and lock owner, formats, all shell helpers.
- `python3 e2e.py [Wick model]`: refuses to run when the installed copies differ; live round trip, a refused resend and a mid-turn delivery (a Wick message posted while Hermes is busy arrives once, after the turn), about a minute. It creates and removes its own Hermes chat and Wick
  session, and costs one short model turn on each side. Run it after each Hermes or Wick update.
- `hermes-bridge/check_hermes.py` (16 checks): about 3 s, checks the private Hermes names, that the gateway holds `listener.lock`, that `wick-brake status` reads the brake limit/window, that the installed copies match `hermes-bridge/`, and that the Wick daemon answers `/api/version`, that the token file is 0600, an unauthenticated POST is refused (401) and an authenticated one passes. The two token probes post a fake session the bridge refuses (no mapping), so nothing is delivered. Sends nothing else,
  costs nothing, exit code 1 when one is broken. Run it after each Hermes update, before `e2e.py`.
