---
type: note
---
# Hermes ↔ Wick bridge — improvement loop (overnight 2026-12-31)

Owner: Hermes (this folder's spec). Implementer: dedicated Wick session on `claude/claude-opus-5-6`
thoughtLevel `high` ("Bridge improvement (opus 5.6)"). Loop runs until 2026-12-31T09:00 CET; Hermes
verifies each iteration (`improve-log.md`) and gives the next instruction.

## Goal (what the user asked)

1. **Fluid as possible**: bridge exchange should feel native in both apps — no manual CLI steps for a
   normal exchange, fast wake, reliable delivery, sane session pairing (a Wick session spawned from a
   Hermes chat always lands in that Hermes chat; a Hermes chat that started a Wick session owns its replies).
2. **Make bridge messages look like subagent / inter-agent messages in the UI — especially in Hermes.**
3. Keep everything already working working (tests + live roundtrip).

## Hard constraints

- Do NOT restart `hermes.service` / the Hermes gateway process. Hermes plugin changes are live-swapped by the
  gateway reload (the listener dispatches through `sys._wick_bridge_live`, so a reload replaces behaviour without
  rebinding 9177) — if a reload is needed, note it in `improve-log.md` and Hermes triggers it. Never kill the
  running Wick daemon from inside a turn (it kills your own turn); build + install a release, record it, Hermes
  handles the swap (`systemctl restart emberloop`).
- Do not edit `/root/.hermes/config.yaml` without saying so in `improve-log.md` first (Hermes applies it).
- Keep the bridge working between iterations: at the end of every turn, the Hermes listener `127.0.0.1:9177`
  must be up and `hermes_status` reachable.
- Do not put secrets in prompts/logs.
- One improvement theme per iteration; verify each with a real check (unit test / mock / live call); append a
  short entry to `improve-log.md` (what changed, files, evidence, open risks).

## Facts already established (starting point)

Hermes side (plugin at `/root/.hermes/plugins/wick-bridge/__init__.py`, state `/root/.hermes/wick-bridge/`):
- Hermes desktop renders a `role=user` message whose text matches
  `/^(?:Message from (?:🤖\s*)?([^:\n(]{1,64}?)(?:\s*\(@([a-z0-9][a-z0-9_-]{0,63})(?:@[a-zA-Z0-9][a-zA-Z0-9_-]{0,63})?\))?:\s*|\[Message from agent '([^']{1,64})'\]\s*)([\s\S]*)$/u`
  (`apps/desktop/src/components/assistant-ui/thread/user-message.tsx:122` `AGENT_MESSAGE_RE`) as a compact
  centered inter-agent notice `🤖 Message from <sender>` with the body behind "show message", and the assistant
  reply that follows it collapses into `Replied to <sender>` (`assistant-message.tsx:155-210`). This is exactly
  the "subagent message" look in Hermes. So the bridge inbound text must START with
  `Message from 🤖 Wick (@wick):` (sender <= 64 chars, no newline/colon/paren before the handle).
  DONE (2026-12-31 00:35): plugin listener + `hermes-wake` now both produce `Message from 🤖 Wick (@wick):\n<body>`;
  verified against the regex with node. Plugin hot-swaps on reload via `sys._wick_bridge_live`.
- `hermes-wake` (CLI used by Wick shell, `/root/.local/bin/hermes-wake`) — same prefix; `--raw` disables it.
  It sends through gateway WS `prompt.submit` (same user role).
- Wick 0.0.226 is installed and live: dotted MCP server names resolve by longest registered prefix. Hermes
  `bridge_footer()` now names `plugin.hermes-bridge.hermes_send` (alias `hermebridge` retired from mcp.json).
- `wick_send` tool (Hermes → Wick) posts `POST :3000/api/sessions/{sid}/prompt` `{text}`. Wick renders that as a
  plain user bubble followed by the footer text — not distinguishable from the human.
- Hermes plugin tools appear only in sessions created after the plugin loaded; injection (`ctx.inject_message`)
  needs config `plugins.entries.wick-bridge.allow_gateway_injection: true` (set).

Wick side:
- external plugin `/root/.config/emberloop-rs/plugins/hermes-bridge/` (`plugin.json`, `bin/hermes_bridge_mcp.py`
  stdio MCP `hermes_send{text,wick_session?,hermes_session?}` / `hermes_status{}`, `skills/hermes-bridge/SKILL.md`),
  MCP entry synced as `plugin.hermes-bridge`.
- Wick core dotted-name bug FIXED in 0.0.226 (`McpRegistry::split_call` longest-prefix in `crates/tools/src/mcpclient.rs`
  + `mcp_host.rs`), tests green. `ses_fdc2bb3d9063` is done; those files are free to edit again.
- Wick UI source: `web/` (built to `web/build`; served by daemon). Wick session DTO has `parentId`/`reviewerRole`
  for subagent-type sessions.

## Backlog (pick in order unless you find something better; update the order in improve-log.md)

All 7 items are done (iterations 1-4, see improve-log.md). The text below is the original request.

1. **Hermes inbound looks like subagent** — DONE by Hermes (listener + hermes-wake + footer + hot-reload shim). Remaining polish:
   `Message from 🤖 Wick (@wick):` + body; move the reply hint/footer into the body (hidden behind "show message"
   is fine) and keep it minimal; same prefix for `hermes-wake` (unless `--raw`); fix `bridge_footer` to the working
   alias; unit test the exact regex match with node/python re (paste evidence in improve-log).
2. **Fluidity: session pairing** — make the Wick↔Hermes pair explicit and sticky: when `wick_send` spawns a new
   Wick session from a Hermes session, that Wick session's replies always land in that Hermes session (no
   `last_hermes_session` guessing); a Wick session that was started by Hermes and replies later must not wake a
   different chat. Store title/name mapping file; show the Wick session title in the notice sender if useful
   (`Message from 🤖 Wick <title> (@wick):` must still match the regex).
3. **Fluidity: delivery when Hermes session is not live** — instead of 409 dropping the message, persist a pending
   queue per Hermes session and deliver on next resume/health; same for Hermes→Wick when the target session is busy
   (Wick queues anyway) or missing.
4. **Wick UI: Hermes messages look like agent/subagent messages** — investigate `web/` rendering of prompts
   (`prompt` events) and subagent sessions (`parentId`, `reviewerRole`); add a lightweight, honest visual marker for
   bridge-originated prompts (e.g. prefix convention in the prompt metadata/event, "from Hermes" badge, collapsed
   footer) without breaking normal user prompts. If a core event field is the right place, add it in the Wick core
   (not while ses_fdc2bb3d9063 is editing those crates). Rebuild web assets.
5. **Latency + no double hop** — Hermes→Wick: `wick_send` currently blocks up to 15s; make it fire-and-forget with
   an immediate ack; Wick→Hermes: listener must reply fast (inject is async). Measure roundtrip before/after.
6. **End-to-end test script** — one script that creates a throwaway Wick session, sends a message through the Hermes
   plugin path and back, checks both injected texts and the subagent regex, cleans up. Keep it in the spec folder.
7. **Docs & skills** — update `skills/hermes-bridge/SKILL.md` (alias `hermebridge`, subagent prefix convention,
   how to reply), this folder's README, and Hermes-side notes.

## Loop protocol

Each Hermes-driven iteration sends you a prompt `ITERATION <n> …`. Finish the turn with a 3-6 line summary and append
the entry to `improve-log.md` (paths + evidence). If you need Hermes to do something only Hermes can (restart, config),
say so in the summary and in `improve-log.md` under `NEEDS HERMES`. Stop if the instruction says `STOP`.
