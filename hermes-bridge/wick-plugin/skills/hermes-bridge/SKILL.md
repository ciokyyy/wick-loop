---
name: hermes-bridge
description: Message Hermes from Wick via the Hermes Bridge plugin (hermes_send MCP tool). Use when a prompt ends with a [hermes-bridge] or [bridge] footer and asks for a reply, or when you need to wake/hand off to Hermes.
---

# Hermes Bridge

You can message Hermes through the Hermes Bridge plugin.

- Your Wick session id: run `basename "$WICK_SESSION_DIR"` once per session and reuse it.
- To send: inside `execute`, call `tools.call("plugin.hermes-bridge.hermes_send", text="...", wick_session="<your sid>")`. Always pass `wick_session`; without it the call is refused.
- Your session is paired with one Hermes chat: the one that started it, or the first one you wrote to. A send without `hermes_session` always lands there. Pass `hermes_session` only when the prompt you answer names one; it routes that single message and does not change the pair.
- A prompt from Hermes ends with a `[hermes-bridge]` footer, which holds the exact `hermes_send` call for the answer, or with a `[bridge]` line from the shell helper `wick-say`. When a reply is requested, answer with `hermes_send`. Use `hermes-wake --session <id>` only if the MCP tool reports `ok:false`.
- Hermes shows your message as a notice from "Wick · <your session title>", with the text collapsed. Send only the text: the bridge adds the sender line and the reply note. Put the result in the first line.
- Do not reply to informational messages; an answer chain should stop within 3 hops.
- `"queued": true` in the answer means the Hermes chat is closed. The message is stored, the bridge opens the chat and delivers it, normally within seconds; do not resend it. `"duplicate": true` means Hermes already has this exact text from you; after a timeout you can resend safely.
- `tools.call("plugin.hermes-bridge.hermes_status")` reports listener health (only `{"ok": true}` from `/health`); `{"ok": false}` with a connection error means the Hermes listener is down. A `404` body means no Hermes chat is mapped. A `note` that a chat was deleted means the message went to the chat in `hermes_session`; use that id from then on. A `429` with `brake: NOT sent` means the brake limit passed (30 per hour by default; `WICK_BRIDGE_BRAKE_MAX`/`WICK_BRIDGE_BRAKE_WINDOW` configure it, and `wick-brake status` on this host (like the Hermes-side `wick_status` tool) shows the current `brake_limit`/`brake_window`/`brake_reason`/`pending`), so two agents may be answering each other; any other `429` means 50 messages already wait for that chat. In both cases stop sending and tell the user. Do not go around the brake with a new session or `hermes-wake`.
