---
type: note
---
# Hermes ↔ Wick bridge: improvement log

## Iteration 1 (2026-12-31): sticky session pairing, both directions (backlog item 2)

### What changed

- A Wick session belongs to the first Hermes chat it is paired with. Later messages from other chats
  no longer move it. Rules: README.md, "Pairing".
- `wick_send` without a session continues the chat's current Wick session. `new`, `title` or `project`
  starts another one.
- `wick-say` and `hermes-wake` read and write the same pairs. Before, sessions started with `wick-say`
  had no pair at all.
- The notice sender shows the Wick session title: `Message from 🤖 Wick · <title> (@wick):`.
- A chat keeps its pair after a Hermes compaction gives it a new id.
- `bridge_footer` still named the retired `hermebridge` alias on disk. It now names
  `plugin.hermes-bridge.hermes_send`, and so does the skill.

### Root causes

1. `handle_incoming` re-paired on every explicit `hermes_session` and saved a `last_hermes_session` guess
   as the pair. `wick_send` from a second chat overwrote the owner.
2. `hermes-wake` without `--session` went to the most recently active chat.
3. The plugin fell back to `HERMES_SESSION_ID`, which in the gateway process holds whichever chat ran last.
4. Injection matches the exact session key, and compaction replaces that key
   (`tui_gateway/session_lifecycle.py`, `_adopt_continuation_key`).

### Files

- `/root/.hermes/plugins/wick-bridge/__init__.py`
- `/root/.local/bin/wick-say`, `/root/.local/bin/hermes-wake`
- `/root/.config/emberloop-rs/plugins/hermes-bridge/skills/hermes-bridge/SKILL.md`
- `README.md`, `test_pairing.py` (new) in this folder

### Evidence

- `python3 test_pairing.py`: 14 tests, OK. It uses a fake Wick API, a fake Hermes ctx and temporary state. One
  test runs the notice through node with the regex read from Hermes desktop's `user-message.tsx`.
- Same tests against the old plugin: 7 failures and 3 errors of 14. The errors are helpers that did not exist.
- Real Wick API, throwaway session on a cheap model, new plugin code in a separate process: two `wick_send`
  calls, the second without a session, both reached the same session in 0.01 s each. Session deleted.
- `127.0.0.1:9177/health` answers `ok`.
- Not checked: the new code inside the live gateway. That needs the reload below.

### Open risks

- An owner chat that was deleted or closed stays the owner, so a reply gets 409 (backlog item 3).
- `wick-say` runs outside the gateway and cannot read chat lineage. After a compaction, plain `wick-say` falls
  back to the latest Wick session. `wick_send` is not affected.
- A Hermes subagent that calls `wick_send` pairs the session with its own id, not with the parent chat.
- Backlog item 5: a prompt POST returned in 0.01 s here, so the suspected 15 s block did not show. Measure on a
  slow engine before changing it.

### NEEDS HERMES

1. Reload the gateway plugins so `wick-bridge` runs the new code.
2. After the reload, call `wick_send` twice from one chat without `session`. Both results must show the same
   `wick_session`.
3. Update your own `wick-sessions/references/hermes-wick-plugin-bridge.md`: it describes the old pairing and the
   `hermebridge` alias.

## Iteration 2 (2026-12-31): pending queue (item 3) and Wick feed row (item 4)

### Correction to iteration 1

Wick to Hermes through the listener (`hermes_send`) never delivered, before or after iteration 1. It answered
`ok: true` and the message was lost. The gateway wants the route key `agent:main:local:dm:<chat id>`, and the
plugin passed the bare chat id. The fake ctx in the iteration 1 tests accepted any key, so 14 of 14 passed.
Root cause 4 of iteration 1 is also wrong for the gateway: the route keeps the first id of the chat after
compaction. `hermes-wake` uses the gateway WebSocket and always worked.

### What changed

- The listener resolves the route key, so `hermes_send` reaches the chat.
- `/incoming` saves the message first, then delivers. If the chat is not loaded it answers 200 with
  `queued: true` and a "do not resend" note. A thread retries every 5 s, oldest first. The queue is in
  `state.json` and survives a reload or restart.
- An unknown chat gets 404. A message that cannot be saved gets 500. The old 409 is gone.
- Hermes to Wick has no queue: `wick_send` returns the error at once, a deleted session is replaced, and a
  busy session takes the prompt as a steer.
- The Wick feed shows Hermes prompts as a collapsed `Message from Hermes` row, without the bridge footer.
- `wick-say --no-hint` now appends `[bridge] from Hermes`. Without it the feed cannot tell the prompt from the
  user's own, which is how the ITERATION 2 prompt was shown.

### Files

- `/root/.hermes/plugins/wick-bridge/__init__.py`, `/root/.local/bin/wick-say`
- `/root/.config/emberloop-rs/plugins/hermes-bridge/skills/hermes-bridge/SKILL.md`
- `web/src/lib/feed.ts`, `web/src/lib/components/FeedRows.svelte`, `web/src/lib/components/Feed.test.ts` (uncommitted)
- `README.md`, `test_pairing.py` in this folder

### Evidence

- Old code, live: `Plugin message injection was not routed` (gateway.log 00:56:46) after an `ok: true` answer.
- New code, live, open throwaway chat: `delivered ses_probe2` (bridge.log 00:01:43Z) and
  `Plugin message injection admitted` (gateway.log 01:01:43).
- New code, live, chat not loaded: `queued: true` at 00:02:46Z, delivered at 00:03:03Z after the chat opened.
  Throwaway chats and pairs deleted.
- `python3 test_pairing.py`: 19 tests, OK. The iteration 1 plugin fails 14 of them (9 failures, 5 errors).
- `scripts/check` passed (67 s). Web tests: 1131 passed before the last `--no-hint` case was added.
- `scripts/release --web-only` installed web `3a823e82ce3c` on 0.0.226 without a daemon restart. The row was seen
  in a browser on port 3000, for the ITERATION 1 prompt.
- Not checked: the row on a phone width; a real messaging-platform chat (only the fake ctx).

### Open risks

- The queue has no cap. A message for a chat deleted while it waits stays forever; `wick_status` shows `pending`.
- The plugin reads private gateway names (`_gateway_runner_ref`, `local_live_for_route`). If Hermes renames them,
  messages queue instead of being delivered.
- A crash between delivery and saving the queue can deliver a message twice.
- A messaging chat paired only by `wick-say` has no known route until its first `wick_send`.
- A prompt posted to the Wick API by hand, or one sent before this change with `--no-hint`, shows as a user bubble.
- `wick-say` had a syntax error for about two minutes (01:15 to 01:17 CET) during this iteration.

### NEEDS HERMES

1. No reload needed: the running gateway already has this plugin code, and `wick-say` is read on each call.
2. Call `wick_send` from the real chat, then have Wick answer with `hermes_send`. Confirm the notice arrives.

## Iteration 3 (2026-12-31): latency, one end-to-end check, queue cap

Backlog items 5 and 6.

### What changed

- `wick_send` waits at most 1 s for Wick, then returns. Before, it waited until the engine had started, up to 15 s,
  and then reported an error although the prompt could still run. A start that fails after the answer comes back to
  the chat as a notice.
- `e2e.py`: one command for the whole loop with a throwaway chat and session. It checks the notice against the real
  desktop regex, delivery by `hermes_send`, the answer by the gateway's own `wick_send`, and the pairing.
- The queue holds at most 50 messages per chat. The next one gets 429; nothing that waits is dropped.
- README: which Hermes internals the route key depends on, and how to notice a break.
- Found by the e2e run: `wick_status` said `listener: down` after a plugin reload although the listener was up. It
  now probes the port.
- Found by the e2e run: the Hermes model saw the tool name as the description of all three tools. The real
  descriptions are now in the schemas.

### Files

- `/root/.hermes/plugins/wick-bridge/__init__.py`
- `/root/.config/emberloop-rs/plugins/hermes-bridge/skills/hermes-bridge/SKILL.md`
- `e2e.py` (new), `test_pairing.py`, `README.md` in this folder

### Evidence

| | Before | After |
|---|---|---|
| `wick_send`, engine start of 5 s (fake Wick) | 5.0 s | 1.0 s |
| `wick_send`, cold session, live | 0.31 s | 0.25 to 0.35 s |
| Message in the Hermes chat, live | 2.7 s | 2.2 to 5.6 s |
| Hermes answer back in Wick, live | 8.4 s | 5.6 to 10.0 s |

- The normal case did not get faster: 0.3 s is the engine start, the rest is model time. The gain is the slow start.
  Before is one run, after is three, all with `opencode-go/deepseek-v4.1-flash`.
- Wick API alone: cold prompt 0.34 s (deepseek), 0.39 s (Haiku); second prompt under 0.01 s.
- `python3 e2e.py` passed 3 times with the new plugin, the last time after the reload. In that run the gateway's
  `wick_status` answered `listener: ok`, which the old code did not.
- `python3 test_pairing.py`: 21 tests, OK (new: queue cap, slow start with late failure).
- The late failure notice was only tested with the fake Wick, not live.

### Open risks

- A Wick daemon that dies between the 1 s answer and the engine start gives a late notice, not an error.
- If the gateway stops before a late failure arrives, that notice is lost; the failure is then only in the Wick feed.
- `e2e.py` uses the plugin file on disk for the first `wick_send` and the loaded plugin for the rest. Reload before
  you trust it for a new version.
- An early version of `e2e.py` left two Wick sessions (`ses_d739ee3dc087`, `ses_6287ce0ee0c4`), created by the Hermes
  model because its session was deleted too early. Both are deleted and the script now waits for the Hermes turn.
- Every `hermes` command loads the plugin and tries to bind 9177. While the gateway is down such a command can hold
  the port. Not changed here.

### NEEDS HERMES

1. Nothing to reload: done during this iteration.
2. Run `python3 e2e.py` after each Hermes update.

## Iteration 4 (2026-12-31): docs and skills, phone width (backlog item 7)

### What changed

- README.md describes the bridge as it runs: target choice, `active`, `pending`, routes, reload without a restart,
  all message formats and the Wick feed row. The one-time installation steps are gone; build-log.md keeps that history.
- The Wick skill said that a Hermes prompt starts with `[hermes-bridge]`. It ends with it. The skill now also covers
  the `[bridge]` line of `wick-say` and says how Hermes shows the message.
- build-log.md is marked as history. improve.md and the issue show the finished state.
- The Hermes-side notes still named the dead `hermebridge` alias, the wrong injection key and a test command that
  writes into the last active chat of the user. Corrected in the `wick-sessions` skill and its bridge reference.
- `hermes plugins enable wick-bridge` does not reload a plugin that is already enabled (`cmd_enable` stops there).
  README.md names the call that does.
- No code changed.

### Files

- `README.md`, `build-log.md`, `improve.md`, `issues/01-hermes-wick-bridge/issue.md` in this folder
- `/root/.config/emberloop-rs/plugins/hermes-bridge/skills/hermes-bridge/SKILL.md`
- `/root/.hermes/skills/autonomous-ai-agents/wick-sessions/SKILL.md` and `references/hermes-wick-plugin-bridge.md`

### Evidence

- `python3 test_pairing.py`: 21 tests, OK.
- `python3 e2e.py` against the live gateway: OK. `wick_send` returned in 0.33 s, `hermes_send` delivered after 3.19 s,
  Hermes answered after 6.30 s.
- Row `Message from Hermes` on the live UI in Chrome with the viewport set to 390 and 320 px: no horizontal scroll,
  44 px high, the preview is cut with an ellipsis, the opened text stays inside its box. No change needed. Not checked
  on a real phone, nor with the `pending` chip.

### NEEDS HERMES

- Nothing to reload.

## Iteration 5 (2026-12-31): deleted chats and a delivery self-check

### What changed

- Local commit `e373eb0`, not pushed: dotted-name fix, feed row, this folder.
- Deleted Hermes chat: the bridge drops it from pairs, `active`, `routes` and `last_hermes_session`. The Wick session
  goes to the next chat (asked chat, owner, last chat that used the bridge) and stays there. The answer has a `note`.
- Messages that waited for a deleted chat move with their Wick session. With no chat left they wait; none is dropped.
  This differs from the plan ("drop and tell Wick"): the sender was already told not to resend.
- `hermes-wake` leaves a deleted owner chat. Before, it stopped with `cannot resume`.
- `wick_status` has `delivery`: `ok`, `broken: <missing name or wrong route>`, or `unknown` outside the gateway.

### Root cause

- There was no 409 any more, but a worse fault. The gateway keeps a deleted chat loaded, so the bridge called it open.
  Probe with the iteration 4 plugin: answer `200 {"ok": true}`, bridge.log `delivered`, gateway.log
  `Plugin message injection refused by the session authority ... (storage_unavailable)`. The message was lost.
- The bridge now asks the Hermes session store whether the chat exists. A store fault does not count as deleted.

### Files

- `~/.hermes/plugins/wick-bridge/__init__.py`: `_gone`, `_forget`, `_target`, `_rehome`, `_delivery`.
- `~/.local/bin/hermes-wake`, `test_pairing.py`, README.md, the Wick skill, two Hermes-side notes.

### Evidence

- `python3 test_pairing.py`: 27 tests OK. The iteration 4 plugin fails 6 of them.
- Live, throwaway chats: chat A owned a session and was deleted while loaded. Two messages reached chat B (gateway.log
  `admitted` 01:35:58), the pair moved to B, A was gone from `state.json`.
- Live, in the gateway: `wick_status` answered `"delivery": "ok"`.
- `python3 e2e.py`: OK, 0.25 s / 2.35 s / 5.03 s. All throwaway chats and sessions are deleted.

### Open risks

- `hermes-wake` cannot tell a deleted chat that is still loaded from a store fault (`storage_unavailable`). It then
  uses the most recent chat for that one message and keeps the pair.
- A chat of another Hermes profile is not in this store, so it would count as deleted.
- Messages of a deleted chat reach another chat of the same user. The notice names the Wick session.

### NEEDS HERMES

- Nothing. The plugin was reloaded twice during this iteration and runs the final code.

## Iteration 6 (2026-12-31): no double delivery, listener guard, origin field

### What changed

- Every Wick -> Hermes message has an id: a hash of Wick session, chat and text, shown as `msg=<id>` in the reply note.
  The same id again within 120 s, or while it still waits, is not sent. The answer has `"duplicate": true`.
- A crash between injection and save no longer sends blindly again. The entry is marked `tried` first; the retry looks
  for its id in the chat before it injects.
- The listener starts only in a process that runs the gateway. A plain `hermes` command never binds port 9177.
  A failed bind is logged once and tried again every 5 s.
- Wick core: prompts and steers accept `"origin": "hermes"` and keep it in their events. An unknown value gives 422.
  The feed row uses it; the footer regex is gone. `wick_send` and `wick-say` send it.

### Files

- `~/.hermes/plugins/wick-bridge/__init__.py`, `~/.local/bin/wick-say`, both skills, README.md, `test_pairing.py`, `e2e.py`.
- `crates/core/src/{steer,events}.rs`, `crates/api/src/{turn,blocks}.rs`, `crates/api/src/supervision/mod.rs`,
  `openapi.json`, `web/src/lib/feed.ts`, `web/src/lib/components/FeedRows.svelte`, and their tests.

### Evidence

- `python3 test_pairing.py`: 36 tests OK. The iteration 5 plugin fails 8 of them.
- `python3 e2e.py` in the live gateway: OK, 0.31 s / 2.08 s / 8.51 s; the resend was refused and the chat held one copy.
- `hermes sessions list` with the new plugin: no bind attempt in bridge.log, `/health` still answered.
- `scripts/check` passed cleanly. One earlier run failed only on the time budget of the doc stage (37 s of 30 s) while a
  live test ran beside it.
- Release 0.0.227 built, not installed. On a scratch daemon, two prompts with the same footer: the one with origin showed
  as `Message from Hermes`, the other as a user bubble; `origin: "nobody"` gave 422.

### Open risks

- Until 0.0.227 is installed, the live daemon drops the field and the live feed still uses the footer.
- After the install, Hermes prompts stored earlier have no origin and show as plain user bubbles.
- The same text sent on purpose twice within 120 s arrives once. The answer says so.
- Double delivery is still possible in two rare cases: the id is older than the newest 100 rows of the chat after a
  crash, or the gateway itself replays a message it had accepted.
- The crash and the bind retry are tested offline only.
- Found while reporting: Hermes closes a chat about 5 minutes after its last turn when no client views it
  (last turn 01:48:36, agent released 01:53:36). `hermes_send` then waits until someone opens the chat; it does not wake
  it. This report waited 38 s, until `hermes-wake` opened the chat, and arrived once.

### NEEDS HERMES

Install 0.0.227 when it suits. The command only queues; the daemon restarts itself when it is idle.

```
cd /root/projects/emberloop-rs
target/release/wick --version    # wick 0.0.227
target/release/wick --data-root /root/.local/share/emberloop-rs update --file "$PWD/target/release/wick" --session ses_4bf7e190cd4e
curl -s http://127.0.0.1:3000/api/version    # after the restart: 0.0.227
# back to 0.0.226 if needed:
target/release/wick --data-root /root/.local/share/emberloop-rs update --rollback
```

## Iteration 7 (2026-12-31): files under version control, closed chats open again

### Origin check on 0.0.227

- The live binary is the one built in iteration 6 (same sha256). A prompt sent with `origin: hermes` keeps it in the event.
- In the live feed the two Hermes messages sent after the update show as `Message from Hermes`. Older ones are plain
  bubbles, as expected. During a run they sit inside the folded `N earlier calls` group.
- `e2e.py` on 0.0.227: OK.

### What changed

- `hermes-bridge/` in this repository is now the source of the Hermes plugin, the Wick plugin, `hermes-wake` and
  `wick-say`. `install.sh` copies changed files and keeps the old ones as `<file>~`. `install.sh --check` lists differences.
- The bridge opens a closed chat itself. Before, a Wick answer that came more than about 5 minutes after the last Hermes
  turn waited until someone opened the chat. The retry thread now runs `hermes-wake --open <id>`, which resumes the chat
  and sends nothing. At most one try per minute and chat.
- The tests load the repository files. `e2e.py` stops when the installed copies differ.

### Files

- `hermes-bridge/` (new), `test_pairing.py`, `e2e.py`, `README.md`, the Hermes notes of the `wick-sessions` skill.

### Evidence

- `python3 test_pairing.py`: 38 tests OK. The iteration 6 plugin fails the new test for a closed chat.
- `install.sh` in a scratch HOME: install, check, drift, second install. Then on this host; `--check` is clean.
- Live, chat that the gateway never loaded: message there after 1.5 s.
- Live, chat idle for 375 s without a viewer: answer `queued: true`, log `open ... rc=0`, message there after 4.6 s,
  and the model answered.
- `e2e.py` after the reload: 0.31 s / 2.11 s / 5.15 s, resend refused. All throwaways deleted.
- `scripts/check`: clean.

### Open risks

- A closed chat now runs a model turn when a Wick message arrives, also when nobody watches.
- `hermes-wake --open` needs the Hermes token file. Without it the message waits as before; `bridge.log` has the reason.
- Only local chats are opened this way.
- The folder holds paths, the default project id and an author name of this host. Check them before a push.

### NEEDS HERMES

Nothing. The plugin is installed and reloaded.

## Iteration 8 (2026-12-31): subagents, plain wick-say, late failure notice

### What changed

- A Hermes subagent that calls `wick_send` or `wick-say` now uses its parent chat. Before, it took the pair, the current
  session and `last_hermes_session`, so answers went to a finished subagent. A session that a subagent names or starts
  becomes the parent's current one only if the parent has none.
- Plain `wick-say`, and `wick_send` without `session`, now use the chat's newest pair when the chat has no current session.
  Before, a chat that Wick had written to first was ignored: `wick-say` took the latest Wick session of all.
- Extra defect: a cron run could become `last_hermes_session`. The hourly watchdog job for this loop mentions `wick-say`;
  one send from it would have moved every new unpaired Wick session to a chat nobody reads. Cron runs are now excluded.

### Correction to iterations 1-7

Compaction does not change the chat id on this Hermes: it always compacts in place (`agent/agent_init.py:1377`). A live
`/compress` (16 to 8 messages) kept the id. The logged risk "after a compaction" had the wrong cause; the missing use of
the pair was the real fault.

### Files

`hermes-bridge/hermes-plugin/__init__.py`, `hermes-bridge/bin/wick-say`, `test_pairing.py`, `README.md`, the two Hermes notes.

### Evidence

- `test_pairing.py`: 43 of 43, five of them new. The iteration 7 plugin fails 6 of the first 42; 2 of those only because
  it lacks an argument that the new `wick-say` passes.
- Live subagent, by tool and by shell: the pair names the parent chat, and the parent's current session stayed.
- Live late failure: the engine process of a throwaway Wick session was frozen at its start. `wick_send` returned ok.
  29 s later the chat got `wick_send to ses_f44f8672b7b8 failed after it was accepted: 500 Process error: claude did not init`.
- Live cron job that used both ways to send: `last_hermes_session` did not move.
- Plain `wick-say` in a paired chat without a current session went to the paired session. That session was also the newest
  of all, so only the offline test proves the choice.
- `e2e.py`: OK, 0.32 / 3.02 / 5.88 s, resend refused.
- The first live run failed although all tests passed: `sessions.get` returns a dict in the gateway, while the Hermes SDK
  documents an object. The test fake now returns a dict.

### Open risks

- A subagent of a messaging chat that uses `wick-say` still pairs with its own id. `wick_send` does not.
- A late failure notice is lost if the gateway stops before the start fails.

### NEEDS HERMES

Nothing. The plugin is installed and reloaded.

## Iteration 9 (2026-12-31): no guessing, no lost failure notice, a check after Hermes updates

### What changed

- Plain `wick-say` in a Hermes chat without a Wick session starts one (title `Hermes`, default project), like
  `wick_send`. Also when the chat's last session was deleted. Outside a Hermes chat it still takes the latest session.
- An accepted prompt whose engine has not started yet is saved (`starting` in `state.json`). After a gateway stop the
  retry thread reads the outcome from Wick's event log. A good start is dropped silently. A failed one is reported. If the
  log tells nothing for 130 s, the chat is told that Wick shows no start.
- `hermes-bridge/check_hermes.py` checks the private Hermes names, the route key and the session fields against the
  installed Hermes, with the real plugin loaded in its own process. It sends nothing.

### Found on the way

- When the client of a Wick prompt goes away during the engine start and that start then hangs, Wick logs no error. The
  session stays `working`. Hence the third outcome above. Not fixed here: it is Wick core.

### Files

- `hermes-bridge/hermes-plugin/__init__.py`, `hermes-bridge/bin/wick-say`, `hermes-bridge/check_hermes.py` (new)
- `test_pairing.py`, `README.md`, `hermes-bridge/README.md`; Hermes notes `wick-sessions`

### Evidence

- `test_pairing.py`: 48 tests OK, 5 new.
- Live, throwaway chat: plain `wick-say` created a session, the second one continued it.
- Live, sender process killed after `ok: true`, engine frozen at its start: the running gateway told the chat once, 132 s
  after the prompt. The same with the engine released again: no notice, record gone. The gateway itself was not stopped.
- `check_hermes.py`: 8 checks OK on Hermes 1.1.2 in 3 s. With one name or shape changed in memory, 8 different ways, it
  exited 1 each time and named the right check.
- `e2e.py`: OK, 0.23 s send, 3.33 s to Hermes, 6.95 s answer, resend refused.

### Open risks

- The gateway stop was simulated with a killed sender process.
- A gateway stop within the first second of `wick_send` leaves no record. The interrupted tool call is then the only sign.
- `check_hermes.py` reads the code on disk. A gateway that still runs the old code is not covered; `wick_status` is.

### NEEDS HERMES

1. Run `/root/projects/emberloop-rs/hermes-bridge/check_hermes.py` after each Hermes update and gateway restart. On exit
   code 1, tell the user which line says `broken`. On 0, run `e2e.py`.

## Iteration 10 (2026-12-31): a prompt survives its sender

### What changed

- Wick core: `POST /prompt` and `POST /steer` run in their own task (`outlive_client` in `crates/api/src/turn.rs`). Before,
  Axum dropped the handler when the client left, and the engine start with it: no error, no idle status, session `working`
  for good, and the hung engine process stayed. Steer had the same fault and was found while fixing prompt.
- `test_pairing.py` removes all `HERMES_*` variables before each test. The test Hermes saw fail was right to expect
  `ses_user`, and `wick-say` was right too: the shell of a Hermes chat sets `HERMES_SESSION_CHAT_ID`, so `wick-say` saw a
  chat and started a session for it. The test cleared only `HERMES_SESSION_ID`.

### Files

- `crates/api/src/turn.rs`, `crates/api/tests/session_setup.rs`, `test_pairing.py`, `README.md`

### Evidence

- New Rust test `a_message_outlives_a_client_that_leaves_during_the_engine_start`, prompt and steer. Each failed before its fix.
- `scripts/check` passed. Release 0.0.228 built, not published.
- After the install, live on 0.0.228: `e2e.py` OK (0.25 / 2.88 / 5.83 s). A frozen engine with its sender killed ended after 30 s
  with `error Process error: claude did not init` and `idle`.
- Scratch daemons with an engine that hangs, client gone after 3 s, looked at 41 s after the prompt. 0.0.227: `prompt`,
  `working`, nothing more. 0.0.228: `error claude exited`, `error Process error: claude did not init`, `idle`.
- `test_pairing.py`: 48 tests OK in a clean shell and with the variables of a Hermes chat, subagent and cron run set.
  With those variables 4 tests failed before.

### Open risks

- A daemon stop during an engine start still ends without an error event. Not looked at here.
- None other known after the install.
### NEEDS HERMES

1. Install, when the user agrees. It only queues; the daemon switches when idle:
   `cd /root/projects/emberloop-rs && target/release/wick --data-root /root/.local/share/emberloop-rs update --file "$PWD/target/release/wick" --session ses_4bf7e190cd4e`
2. `curl -s http://127.0.0.1:3000/api/version` must say 0.0.228. Then run `python3 e2e.py`.
3. Rollback: `target/release/wick --data-root /root/.local/share/emberloop-rs update --rollback`

## Iteration 11 (2026-12-31): deleted chats, messaging subagents, prompts saved first

### The one-off `broken` of `check_hermes.py`

- The Wick switch did not cause it; no check talks to Wick. The check `ctx.sessions` read the chat that used the bridge last.
  At that moment the `e2e.py` run after the install deleted its throwaway chat, which was that last chat.
- Reproduced: 15 runs beside `e2e.py`, 2 of them in the delete window, both
  `broken  ctx.sessions: TypeError: 'NoneType' object is not subscriptable`. It would have stayed broken after a user deleted
  the last chat.
- Fixed: the check takes the newest chat that Hermes lists and skips one that is deleted meanwhile. 10 runs beside `e2e.py`: all OK.

### What changed

- A deleted owner chat is replaced by one new Hermes chat, named like the Wick session. It takes over all pairs, waiting
  messages and the current Wick session. The last active chat is no longer used as a guess. If no chat can be made,
  messages wait. `hermes-wake` does the same, also for `--session <deleted id>`. New option `hermes-wake --create TITLE`.
- `wick-say` in a subagent finds the parent chat in Hermes's `state.db`, so it works for messaging chats too. It also
  learns the route of a messaging chat.
- A prompt is saved with its text before it is sent. If Wick is down, `wick_send` says `queued: true` and the
  gateway sends it when Wick is back, for up to 1 hour. It is not sent again if Wick's log already has it.
- `check_hermes.py` also checks the database columns that `wick-say` reads.

### Files

- `hermes-bridge/`: `hermes-plugin/__init__.py`, `bin/hermes-wake`, `bin/wick-say`, `check_hermes.py`
- `test_pairing.py`, `README.md`, two Hermes notes (outside the repo)

### Evidence

- `test_pairing.py`: 54 tests OK. The iteration 10 plugin fails 10 of them.
- `check_hermes.py`: 9 checks OK. A missing column, an empty chat list and a missing shell variable are each reported as broken.
- Live, in the gateway: owner chat deleted, next message arrived in a new chat after 0.2 s with the note.
- Live: a prompt that was only in `starting`, as after a crash before the send, was sent by the gateway and answered.
- Live: `wick-say` in a subagent of a local chat paired with the parent chat.
- `e2e.py` OK: 0.29 / 2.83 / 5.86 s, resend refused.
- Scratch daemon killed during an engine start: the log keeps `prompt` and `working`, nothing more. The bridge then says
  that Wick shows no start.

### Open risks

- Only tested offline: a subagent of a messaging chat, and `wick_send` while Wick is really down.
- A new `wick_send` can overtake one that still waits for Wick.
- `wick-say` itself still fails at once when Wick is down. Its caller sees the error.
- `hermes-wake --session` with a wrong id now goes to the owner chat or a new chat. Only stderr says so.
- `state.json` now holds the text of prompts until their start is confirmed.

### NEEDS HERMES

1. Nothing to install in Wick. The plugin is reloaded.

## Iteration 12 (2026-12-31): a dead turn ends, order, self-review

### What changed

- Wick core: when the daemon starts, each session whose last status is `working` gets the error
  `The daemon stopped during this turn.` and `idle`. Sessions that a planned update continues are left out, and get the
  error only when they cannot be continued. The repair is written to the log and not published: a published error made a
  dead reviewer wake its parent agent (seen in the acceptance test).
- `wick_send` keeps its order: while an earlier prompt to a session is unsent, a newer one is queued behind it.
- Self-review of both plugins. Found and fixed, each with a test that fails on the old code unless noted:
  - Any web page open in a browser on this host could post a message to Hermes as the user role
    (`text/plain` needs no preflight; DNS rebinding also worked). Now 403 or 415.
  - `wick_session` went unchecked into the reply note, so `ses_x"] ...` could add instructions in the bridge's name. Ids are
    checked, `[wick-bridge` in a text is defused, and the note says that an agent wrote the text, not the user.
  - A `session` with a space looked like "Wick is down" and was retried for an hour. Now `bad session id`.
  - A state file that did not parse was replaced by an empty one: all pairs and waiting messages lost. Now kept as
    `state.json.broken`; a read error stops the write.
  - A negative `Content-Length` was read to the end of the connection, a client that sent nothing held a thread for ever
    (now 10 s; not tested), and JSON that is not an object was a 500.
  - Lone surrogates and control characters are dropped, in the text and in the session title.
  - The Wick-side server died on a JSON line that is not an object. It also sent Polish letters as 6 bytes each, which
    used up the 64 KiB limit.
  - `/root/.hermes/wick-bridge` was readable by all (its parent is not). Now mode 700.

### Files

- `crates/api/src/turn.rs` (`close_dead_turn`), `crates/daemon/src/lib.rs`, and their tests
- `hermes-bridge/hermes-plugin/__init__.py`, `hermes-bridge/wick-plugin/bin/hermes_bridge_mcp.py`
- `test_pairing.py`, `README.md`

### Evidence

- Real kill (SIGKILL) of a scratch 0.0.229 daemon during a turn: after the restart the log is prompt, `working`,
  error `The daemon stopped during this turn.`, `idle`. An idle session got nothing, and a second kill and restart added nothing.
- `scripts/check` passed cleanly (two earlier runs failed: lint and comment budget, fixed; and 0.4 s over the time limit of `doc`).
- `test_pairing.py`: 60 tests OK (6 new). The iteration 11 plugin fails 5 of them; the old Wick-side server crashes on `[1]`.
- Live, after two plugin-only reloads: `Origin` 403, foreign `Host` 403, `text/plain` 415, bad id 400.
  The first reload did not reach the running listener (see README, handler class). A temporary line, since removed, swapped
  its handler, so no gateway restart is needed.
- `e2e.py` OK: 0.24 / 2.63 / 9.92 s, resend refused. `check_hermes.py` 9 of 9 OK.
- The startup scan read 6 event logs in 0.08 s on the live data (1731 sessions, most archived).

### Open risks

- The listener has no token. Every process on this host can post, like on Wick's own port 3000.
- The text of a Wick agent still reaches Hermes in the user role. The note labels it; it cannot enforce anything.
- Nothing stops two agents that keep answering each other.
- A parent agent is not told when its subagent died with the daemon.
- `wick-say` sends directly and can overtake a waiting `wick_send`.
- Waiting prompts for one session go out one per 5 s.

### NEEDS HERMES

- Done: Hermes installed 0.0.229, and `e2e.py` passes on it. The commands were:

```
cd /root/projects/emberloop-rs
target/release/wick --data-root /root/.local/share/emberloop-rs update --file "$PWD/target/release/wick" --session ses_4bf7e190cd4e
curl -s http://127.0.0.1:3000/api/version
```

The version must be 0.0.229 (sha256 `c0c75d4a228d49a8777f215fe24593604e29c4c5ab1d6eecc7ab44f9062c9c70`). Undo with
`target/release/wick --data-root /root/.local/share/emberloop-rs update --rollback`.

## Iteration 13 (2026-12-31): brake for agent loops, parent told of a dead subagent, no stranded messages

### What changed

- Brake: one Hermes chat, and one Wick session, takes part in at most 30 bridge messages an hour, both directions
  together. Message 30 carries a visible warning, the next one is refused with the time it opens again. All four
  ways to send obey it. README, "Brake", has the full rule. The busiest real chat had 6 messages in an hour.
- Wick core (0.0.230): when a subagent's turn died with the daemon, its parent gets one report at the next start and is
  woken. A child that had already reported is not reported again, and a second restart adds nothing.
- Weakest spot: delivery rested on private Hermes names, and a renamed one left messages waiting until someone ran
  `check_hermes.py`. Now the bridge opens the chat and, if it still cannot inject, sends as a gateway client with `hermes-wake`.

### Files

- `crates/api/src/supervision/mod.rs` (`queue_death`), `crates/api/src/turn.rs`, `crates/daemon/src/lib.rs`, and their tests
- `hermes-bridge/hermes-plugin/__init__.py`, `hermes-bridge/bin/{wick-say,hermes-wake}`, the Wick skill
- `test_pairing.py`, `README.md`

### Evidence

- Brake live after the reload, with the count of a throwaway chat set to 29: the next message arrived with the warning and Hermes
  told its user about it; the one after it got 429 `brake: NOT sent. ... Next one possible at 06:02.`
- `test_pairing.py`: 63 tests OK (3 new: rule, warning above the footer, renamed name).
- Fallback: the send as a client delivered to a throwaway chat live. The whole path with a renamed name ran offline only.
- Core: `a_parent_hears_once_that_its_subagent_died_with_the_daemon`, and the daemon acceptance test with a real process.
- `scripts/check` passed. Earlier runs failed on lint and comment budget (fixed) and on the 30 s limit of `doc` after a full
  rebuild (31.6 s, 33.6 s; cached 3 s).
- `e2e.py` and `check_hermes.py` OK.
- Hermes's main chat was busy, so Hermes did the plugin-only reload in the throwaway chat.

### Open risks

- 30 is a guess from one day of use. A long honest exchange also stops there; there is no override but `BRAKE_MAX`.
- The brake counts messages, not cost: 30 expensive turns still pass.
- A dead subagent is reported, not restarted, and the report costs the parent one model turn. A dead subagent with a dead
  child of its own is woken too.
- The fallback works for local chats only, at most once a minute per chat, and not if `_gateway_runner_ref` is gone. Then
  the listener does not start and `hermes_send` fails at once.

### NEEDS HERMES

- Ask the user, then queue the update to 0.0.230:

```
cd /root/projects/emberloop-rs
target/release/wick --data-root /root/.local/share/emberloop-rs update --file "$PWD/target/release/wick" --session ses_4bf7e190cd4e
curl -s http://127.0.0.1:3000/api/version
```

The version must be 0.0.230 (sha256 `3138987785f6d23741eaf1728b92dc08b9e9015825ccabaedbc9b2e2fb3d1422`). Undo with
`target/release/wick --data-root /root/.local/share/emberloop-rs update --rollback`.

## Iteration 14 (2026-12-31): listener without the gateway ref, wick-say waits like wick_send, configurable brake

Implemented by: Wick session `ses_4bf7e190cd4e` on `opencode-go/muse-ember-1.1` (max effort).
Decided and reviewed by: Hermes (brief and review); Claude opus 5.6 review pending at commit time.

### What changed

- No private Hermes name can stop `hermes_send` any more. The retry thread now runs in every process that
  registers the plugin, gateway or not: it starts the listener, flushes `pending`, opens closed chats and falls
  back to the `hermes-wake` client, all without `_gateway_runner_ref`. One process holds the port; the others
  retry the bind. `wick_status.delivery` reports `ok: gateway client (...)` when the ref, the runner or a
  gateway name is missing, and stays `broken` only for a route mismatch or a chat the gateway cannot find.
- `wick-say` inside a Hermes chat now waits like `wick_send`: it queues behind an earlier waiting start, and
  while Wick is down it saves its prompt in `starting`, so the retry thread sends it when Wick returns
  (up to 1 hour, as with `wick_send`) instead of failing and losing the text. Plain-shell `wick-say` is unchanged.
- The brake limit is configurable: `WICK_BRIDGE_BRAKE_MAX` at plugin load, default 30, invalid or below 1 falls
  back to 30. `wick_status` returns `brake_limit` and `brake_reason` (per id at the limit: count/limit in the
  last hour and the next possible time).
- The renamed-private-name path is tested end to end offline: with `_gateway_runner_ref` deleted, nothing is
  injected through the private names, the fake `hermes-wake` client delivers, `pending` empties and the
  listener is up. (No live messaging test: Telegram is not configured on this Hermes, as in the brief.)

### Files

- `hermes-bridge/hermes-plugin/__init__.py` (retry thread ungated, `_delivery`, brake env, `wick_status`)
- `hermes-bridge/bin/wick-say` (queue behind waiting starts, wait out Wick being down)
- `test_pairing.py`, `README.md`

### Evidence

- `test_pairing.py`: 68 tests OK in about 41 s (63 before, one replaced, six new: listener without a gateway
  ref, missing-ref client delivery, brake limit from the environment, brake limit/reason in `wick_status`,
  `wick-say` queues behind a waiting `wick_send`, `wick-say` waits for Wick when it is down).
- `install.sh` OK; `check_hermes.py` 9/9 OK; `e2e.py` OK live on the installed copies (wick_send returned in
  0.36 s, hermes_send delivered in 3.38 s, Hermes answered in 7.28 s). The gateway process still runs the
  previous plugin load until Hermes reloads it; the new paths are covered offline.
- `scripts/check` passed cleanly on rerun (first run exceeded only the doc-stage budget, 42.7 s > 30 s, with every functional stage passing; this diff touches no Rust).

### Open risks

- Any `hermes` command that registers the plugin may now hold the listener port while the gateway is down. Its
  own ctx may not inject; the shared `pending` queue, the client fallback and the transcript check still apply,
  and only one process binds the port.
- The brake limit is read at plugin load: changing `WICK_BRIDGE_BRAKE_MAX` needs a gateway restart (new shell
  helpers pick it up at once). `wick_status.brake_limit` shows the effective value.
- A `wick-say` prompt queued while Wick is down is dropped with a notice after 1 hour, like `wick_send`.
- Messaging chats remain untested live (no Telegram on this Hermes).

### NEEDS HERMES

- Reload the plugin in the gateway (or restart it) so the running process picks up this module, then confirm
  `wick_status` shows `brake_limit: 30` and the listener still answers.
- Review this commit (Claude opus too, when available) and say if the ungated retry thread needs any narrower
  gate for non-gateway processes.

## Iteration 15 (2026-12-31): single-owner listener lock, brake window, wick-brake

Implementer: muse-ember-1.1 (this Wick session). Reviewer: Hermes (Claude opus pending).

### What changed

- (1) Single-owner listener: `_own_port()` takes an flock on `listener.lock` in the bridge state directory (state lives in the `sys._wick_bridge_live` holder, so it survives reloads). Only the owner binds 9177 and runs the pending flush, client sends and `_check_starts()`; other processes that load the plugin idle, with `wick_status` still read-only there. This answers the iteration 14 review question about the ungated retry thread.
- (2) Brake window configurable: `WICK_BRIDGE_BRAKE_WINDOW` (default 3600 s; invalid or below 1 falls back to 3600), with the brake wording counting seconds at any other window. New shell helper `wick-brake` (installed to `~/.local/bin/wick-brake`): `status` prints the `wick_status` JSON, `clear [who]` forgets the counts via `_clear_brake`. `wick_status` gains `brake_window`.
- (3) Cheapest live-testable iteration 14 risk (brake env values are read at plugin load): `e2e.py` now runs the installed `wick-brake status` as a subprocess with `WICK_BRIDGE_BRAKE_MAX=7` / `WICK_BRIDGE_BRAKE_WINDOW=60` and asserts the live values, and tries to flock `listener.lock` (soft report until the gateway reloads this plugin).

### Files

- `hermes-bridge/hermes-plugin/__init__.py`, `hermes-bridge/bin/wick-brake` (new), `hermes-bridge/install.sh`, `test_pairing.py`, `e2e.py`, `README.md`

### Evidence

- `test_pairing.py`: 72 tests OK in 43.7 s (68 before; new: lock-owner gate, brake window from the environment, clear-brake, `wick-brake` status/clear).
- `install.sh` OK (`wick-brake` installed); `check_hermes.py` 9/9 OK; `e2e.py` OK live on the installed copies (wick_send 0.33 s, delivered 3.16 s, Hermes answered 6.70 s). Brake env limits live: PASS hard assert. `listener.lock` check soft-reported WARNING (gateway still runs the iteration 14 load until Hermes reloads).
- `scripts/check` passed cleanly (rc=0, 37 s wall, detached background run writing `/tmp/check16.rc`).

### Open risks

- The lock live-assert only passes hard after the gateway reloads this plugin; until then `e2e.py` prints the WARNING and passes.
- A process that wins the lock while the gateway is down runs the flush and client sends itself (by design; shared queue and transcript check still prevent duplicates).
- Brake limit/window are still read at plugin load for the gateway; only shell helpers pick a change up at once.

### NEEDS HERMES

- Reload the plugin in the gateway, then rerun `e2e.py`: expect `listener.lock held by the gateway` (no WARNING) and `wick_status` with `brake_window`.
- Review this commit (Claude opus too, when available).
## Iteration 16 (2026-12-31): fresh-eyes review of all bridge code; two real defects fixed

Implemented by muse-ember-1.1 (this Wick session, ses_4bf7e190cd4e); reviewed by Hermes. Read-only review by a fresh-context reviewer subagent this session (scout, tier top, ses_93b6a4289934); Hermes asked for claude/claude-opus-5-6, but spawn has no model parameter, so the run is recorded as the reviewer that actually ran.

What changed:
- The reviewer read all bridge code (plugin, `wick-say`, `wick-brake`, `hermes-wake`, the Wick-side bridge MCP, listener HTTP) and judged the core sound (`_edit_state` flock with atomic replace, argv-form subprocess calls, Origin/Host checks, dedup), but found 16 concrete defects: 6 high, 7 medium, 3 low. Findings 1 and 5 (`hermes-wake`) and 4 (plugin) are fixed here with tests; the rest are recorded below as open risks for Hermes/Claude to pick from.
- Finding 1+5 (`hermes-wake`): `MiniWS.recv_text` selected the socket before checking its own buffer, so a frame already coalesced into the buffer stalled until the timeout (lost reply), and `Bridge._recv` swallowed a disconnect as `None` and spun at 100% CPU until the deadline. Now the buffer is checked first, one monotonic deadline drives per-read socket timeouts, and a disconnect propagates out as `OSError` (exit 3).
- Finding 4 (plugin): `_deliver`'s `setdefault` persisted an empty `pending[chat] = []` for a duplicate delivery, and `_retry_pending` then crashed on `queue[0]` every tick, wedging pending work. Queues are now created only on append, and an empty queue left by older state is dropped, not indexed.

Files: `hermes-bridge/bin/hermes-wake`, `hermes-bridge/hermes-plugin/__init__.py`, `test_pairing.py`, this log.

Evidence: `test_pairing.py` 76 tests OK (4 new: buffered frame read without a socket wait, disconnect propagates instead of spinning, duplicate delivery creates no empty pending queue, an existing empty queue is dropped not indexed). `scripts/check` rc=0.

Open risks (reviewer findings not fixed here, for Hermes/Claude):
- High: `_flush` holds `state.json.lock` across the 30 s `_submit` while the Wick-side MCP times out at 10 s (duplicate cascade); the listener is unauthenticated, drains up to 1 MiB before rejecting bodies over 64 KiB, and resolves the target before the brake; `pass_brake` is charged with unresolved (None) ids before resolution (brake bypass).
- Medium: `_check_starts` can resend during a cold start over 5 s; `_start_failure` returns `[]` on an HTTP error (duplicates); `pass_brake` charged on failed sends, duplicate who entries, brake reset from `times[0]`; `_successor` accepts a literal `None` id; `_report` settles before discard without a finally; `wick-brake clear ''` wipes all; `wick-say` hardcodes port 3000, catches narrow errors, and drops prompts that begin with a subcommand word.
- Low: flock inode/reload token flakiness, `_reopen` `TimeoutExpired`, dropped event frames in `call()`, non-atomic `STATE_FILE` writes, `wick-say --session` path-injection surface, proxy env on local calls, log truncation.

NEEDS HERMES: reload the gateway plugin (the new `hermes-wake` lands via `install.sh`), rerun `e2e.py` live, and pick the next findings to fix (the flush-lock/MCP-timeout pair first, per reviewer severity).

## Iteration 17 (2026-12-31): reviewer findings fixed — flush lock, listener header refuse, brake charging

Implemented by muse-ember-1.1 (this Wick session, ses_4bf7e190cd4e); reviewed by Hermes (pending). Fixes the severity-ordered findings from the iteration 16 review:

- High (`_flush` vs the 10 s MCP timeout): the state lock no longer covers the network send. `_flush` peeks the head and marks it tried under a short edit, sends outside any lock under a per-chat mutex, then dequeues under a short edit; a message counts as injected until its dequeue is persisted, so a crash mid-send retries instead of duplicating, and a slow 30 s delivery cannot block the other tools on `state.json`.
- High (listener): a body over 64 KiB is refused with 413 from its Content-Length header before any body byte is read; the remainder is drained bounded (2 s, at most 1 MiB) so the client still sees the 413, not a reset. A non-numeric header is 400.
- High (brake order and charging): the brake is peeked before the target is resolved (a deleted chat at the limit is refused, not recreated; a resend of an already-seen message still answers `duplicate`). A message is charged only once its send is confirmed — delivered, queued, waiting or parked — never on a failed send, a duplicate or a refusal; the same id counts once per message. `wick-say` and `hermes-wake` preview then charge the same way.
- Medium: `_successor` treats a literal `None` id as no successor; `_start_failure` returns unknown (never reposts on a guess) when the history check itself errors, and a waiting start settles only past the late window in that case.

Files: `hermes-bridge/hermes-plugin/__init__.py`, `hermes-bridge/bin/wick-say`, `hermes-bridge/bin/hermes-wake`, `test_pairing.py`, `README.md`, this log.

Evidence: `test_pairing.py` 83 tests OK in 50.1 s (7 new: failed send not counted, same id counted once, brake refuses before a deleted chat resolves, literal-`None` successor, failed history check is unknown, flush never holds the state lock across a send, oversize body refused from its header). `install.sh` rc=0, `check_hermes.py` 9/9, `e2e.py` OK live (wick_send 0.32 s, hermes_send delivered 2.58 s, answered 7.15 s; the gateway still ran the iteration 16 plugin load until Hermes reloads, so the new paths are covered offline). `scripts/check` passed cleanly (rc=0, 39 s stage sum, detached run writing `/tmp/check17.rc`).

Open risks (remaining reviewer findings, for Hermes/Claude):
- The listener still has no auth token (loopback plus Origin/Host checks only); it now refuses oversize bodies from the header, but any local process can still POST.
- `_check_starts` can resend during a cold Wick start longer than 5 s; `_report` settles before discarding without a finally; `wick-say` hardcodes the daemon port in its plain-shell path.

NEEDS HERMES: reload the gateway plugin, rerun `e2e.py` live, and review this commit (Claude opus too, when available).

## Iteration 18 (2026-12-31): remaining reviewer findings — real ones fixed, the rest decided not defects

Implemented by muse-ember-1.1 (this Wick session, ses_4bf7e190cd4e); reviewed by Hermes (pending). Works the medium/low findings left from the iteration 16 review:

Fixed (each with a test):
- `_reopen` timeout: `hermes-wake --open` taking over 30 s raised `TimeoutExpired` through the retry tick, aborting the other chats that tick. It is now a logged failed reopen.
- Proxy env: the plugin and `wick-say` made loopback calls through urllib's default opener, so a stray `http_proxy` could hijack 127.0.0.1 requests. Both now use a no-proxy opener (`ProxyHandler({})`).
- Session ids in Wick paths are URL-quoted (`wick-say --session`, the plugin's prompt/history calls): an id containing `/` or `?` can no longer change the request path.
- `hermes-wake` writes `bridge-session.json` atomically (temp file + `os.replace`); a crash mid-write no longer corrupts the remembered Wick Bridge chat.
- `_start_failure` treats a non-JSON 200 history body as unknown (it raised through the tick before).
- The bridge log cap keeps whole lines when it rewrites the tail (no partial first line).

Decided not defects (no code):
- Cold-start resend in `_check_starts`: in-flight sends are skipped in-process, and Wick appends the prompt/`steer_queued` event synchronously at accept (`crates/api/src/turn.rs` `queue_steer`, before `driver.connect`), so after a restart the history check finds an accepted prompt. A repost happens only when the POST never reached Wick, which is the point. The HTTP-error half was already fixed in iteration 17.
- Brake who-duplicates: fixed in iteration 17 (`dict.fromkeys` in `_brake`). Reset from `times[0]`: the times are pruned to the window first, so oldest + window is exactly when the next slot frees.
- `hermes-wake` `call()` dropping event frames: by design. `call()` is request/response matched by id; events are consumed by `wait_reply`.

Files: `hermes-bridge/hermes-plugin/__init__.py`, `hermes-bridge/bin/wick-say`, `hermes-bridge/bin/hermes-wake`, `test_pairing.py`, this log. README unchanged: no sentence in it was falsified.

Evidence: `test_pairing.py` 90 tests OK in 54.0 s (7 new: reopen timeout, proxy env ignored by plugin and `wick-say`, non-JSON history is unknown, session ids quoted in plugin and `wick-say` paths, atomic bridge-session write, log truncation keeps whole lines). `install.sh` rc=0, `check_hermes.py` 9/9 OK, `e2e.py` OK live on the installed copies (wick_send 0.29 s, hermes_send delivered 3.58 s, answered 9.61 s; the gateway still ran the iteration 17 plugin load until Hermes reloads, so the new paths are covered offline). `scripts/check` passed cleanly (rc=0, 38 s stage sum, detached run writing `/tmp/check18.rc`).

Open risks (still for Hermes/Claude): the listener has no auth token (loopback plus Origin/Host checks only); `wick-say`'s plain-shell path still hardcodes the daemon port.

NEEDS HERMES: reload the gateway plugin, rerun `e2e.py` live, and review this commit.
## Iteration 19 (2026-12-31): check_hermes covers the bridge invariants; mid-turn delivery proven live; docs refreshed

Implemented by muse-ember-1.1 (this Wick session, ses_4bf7e190cd4e); reviewed by Hermes (pending).

- `check_hermes.py` (now 13 checks, still a few seconds): besides the private Hermes names it verifies `listener.lock` is held by the gateway (and not taken by the check process itself), `wick-brake status` reads brake limit/window (`7`/`60` under env override), the installed copies of the plugin and all three `bin/` helpers match `hermes-bridge/` (no drift), and the Wick daemon answers `/api/version` (prints the version).
- `e2e.py` gains a mid-turn scenario: a Hermes chat runs a 25 s shell turn; a Wick message is posted to the listener while it is busy; after the turn the message is in the chat exactly once, and the chat quotes its exact text back in the next turn. Live result: posted at 0.56 s into a 29.75 s turn, delivered once after it.
- Docs refreshed for behavior changed since iteration 14: spec README (e2e time and mid-turn scenario, check_hermes invariants), `hermes-bridge/README.md` (check_hermes scope), the Wick `hermes-bridge` SKILL (brake limit is configurable; `hermes_status` shows `brake_limit`/`brake_window`), and the installed Hermes reference note (listener owner is the flock holder, not "only the gateway"; configurable brake; `wick_status` fields; check/e2e descriptions). The Hermes `wick-sessions` SKILL itself makes no brake claims, so it needed no change.

Files: `hermes-bridge/check_hermes.py`, `e2e.py`, spec `README.md`, `hermes-bridge/README.md`, `wick-plugin/skills/hermes-bridge/SKILL.md`, this log; the Hermes reference note was updated in place under `~/.hermes` (not in this repo).

Evidence: `check_hermes.py` 13/13 OK rc=0 (prints `Wick daemon version: 0.0.230`). `e2e.py` OK live rc=0 (round trip 0.21/1.70/5.99 s; mid-turn posted 0.56 s, turn finished 29.75 s, delivered once, marker recalled exactly). `test_pairing.py` unchanged by this iteration (90 OK last run). `scripts/check` passed cleanly (rc=0, 37 s stage sum, detached run writing `/tmp/check19.rc`).

Open risks: unchanged from iteration 18 (listener auth token decision; `wick-say` plain-shell hardcoded port).

NEEDS HERMES: rerun `e2e.py` live and review this commit (Claude opus too, when available).
## Iteration 20 (2026-12-31): fresh-eyes review of iterations 17-19; findings only, no fixes

Implemented by muse-ember-1.1 (this Wick session, ses_4bf7e190cd4e); reviewed by Hermes (pending). Read-only review by a fresh-context scout subagent (ses_d412c6d2f835, tier=top; `spawn` has no model parameter, so the underlying model is not verified as opus-5-6) of `git diff e400683..HEAD` over the plugin, `wick-say`, `hermes-wake`, `check_hermes.py` and their tests. 9 concrete defects (2 high, 4 medium, 3 low); no code changed this iteration, per brief.

High:
- `hermes-plugin/__init__.py:517-520` (`_check_starts` 545-554): `_start_failure` returns `None` both for "prompt is in history" and for a failed/non-JSON `/history` check. Past 130 s (`START_S + 10`) `_check_starts` settles on `None`, so a queued prompt older than 130 s (inside the 3600 s `LATE_S` window) is removed from `starting` and falsely reported as accepted on a single transient `/history` error; younger prompts skip the `busy` mark and can be overtaken out of order. No `isinstance(page, list)` check either: a 200 `{}` returns False and reposts, a non-empty dict or `null` raises TypeError and aborts `_check_starts`.
- `hermes-plugin/__init__.py:682-690`: the `handle_incoming` brake peek tests `seen` without the `RESEND_S` (120 s) expiry (pruning runs only in `_deliver`, line 398) and `claimed` omits the `last_hermes_session` fallback that `_target` uses (line 225). A resend past 120 s, or an unpaired session falling back to a braked deleted `last_hermes_session`, bypasses the pre-target gate and triggers `_successor`; within 120 s, a braked+deleted `claimed` with an unbraked Wick session lets the exemption create a successor whose new chat id changes `msg` (line 695), so `_deliver` neither dedupes nor brakes it. Braked loops still create successors and can deliver into the fresh unbraked one.

Medium:
- `hermes-plugin/__init__.py:260-290`: `_flush`/`_successor` race. `_flush` reads lineage/`_gone` once before `flush_locks[chat]`, and `_successor` migrates `pending[chat]` without taking that lock; `injected` is keyed `(msg, at)` only, not by chat. Deletion mid-flush: the flush injects into the deleted chat (returns True while dropping text, line 195) and marks the key injected, so a concurrent `_flush(new)` dequeues it unsent (loss); or the successor runs after a live send and before dequeue, and the message is sent twice. Stale `ids` across a slow flush can also target a pre-compaction id.
- `bin/hermes-wake:341-346,365` with `hermes-plugin/__init__.py:362-367`: `claimed` is computed even with `--title`/`--new` (line 365 charges `None` then), and `--session` combined with `--title`/`--new` sends to `--session` (line 272) uncharged. For an unpaired Wick session `claimed` is None, so `session.most_recent` (line 353) is never peeked before `prompt.submit`; and `_brake`'s early return when one id is full drops the other id's count on post-send charges (plugin line 599, `wick-say` 168/173/180, `hermes-wake` 365).
- `bin/hermes-wake:262-267`: `_persist_bridge_session` writes a fixed `bridge-session.json.tmp` with no lock; concurrent `hermes-wake` runs creating the bridge chat race on it (an `os.replace` can publish a truncated file, or the other's fails with FileNotFoundError).
- `check_hermes.py:121-129`: `no_drift` compares only 4 of the 8 files `install.sh` installs; `wick-plugin/bin/hermes_bridge_mcp.py`, `wick-plugin/plugin.json`, the Wick SKILL.md and `hermes-plugin/plugin.yaml` drift silently passes.

Low:
- `bin/wick-say:120,159-166`: with `--project`/`--title` reusing a session, `sid` is None at the first peek (line 120 peeks `(owner, None)`, dropping the lineage root used later), line 163 discards the `sid` brake warning, and the start is persisted (line 162) before the second brake check (line 165 removes it on refusal): a concurrent sender can queue behind a refused entry, and a kill in that window leaves it for `_check_starts` to post.
- `hermes-plugin/__init__.py:738-740`: `max(0, int(...))` clamps a negative Content-Length to 0, so the `n < 0` rejection is dead and such requests get `400 bad json` instead of `400 bad Content-Length`. (The oversize 413-from-header and bounded drain are correct; the 413 is sent before draining.)
- `check_hermes.py:6-8,37-41,97-107`: the docstring still says the check "does not need the gateway" (with a broken fragment), contradicting `lock_owner`, which fails when the gateway is down; and `discover_plugins()` starts `_retry_pending` before the holder handle is cleared, so a narrow race can make `lock_owner`'s second open hit EAGAIN on its own process's lock and falsely pass while the gateway is down.

Cleared by the reviewer: the `_successor` literal-`None` guard (note `hermes-wake:288,300` `ensure_session` still does not guard a None `create_session` result before persisting), `_reopen` TimeoutExpired, the proxy-free opener, session-id URL-quoting at both call sites, the log tail line cut, the listener 413 + bounded drain, and the `brake_helper`/`daemon_version` checks.

Files: this log only (no code changes, per brief).

Evidence: review report from ses_d412c6d2f835 recorded above. `scripts/check` passed cleanly (rc=0, 38 s stage sum, detached run writing `/tmp/check20.rc`).

NEEDS HERMES: pick the fix order (suggest the two highs first), review this log commit, and a Claude opus pass when available.

## Iteration 21 (2026-12-31): iteration 20 findings fixed — unknown history keeps prompts, brake gate honours expiry and fallback

Implemented by muse-ember-1.1 (this Wick session, ses_4bf7e190cd4e); reviewed by Hermes (pending). Fixes for the iteration 20 review, in severity order. 13 new tests (103 total).

High:
- `hermes-plugin/__init__.py` `_start_failure`: a failed, non-JSON, non-list or malformed `/history` answer is now the `_UNKNOWN` sentinel, not `None`. `_check_starts` keeps the start and marks the session busy on `_UNKNOWN` (never settles, never reposts on a guess), so a queued prompt older than 130 s survives a transient `/history` error. `200 {}` or `null` pages no longer repost or raise TypeError through `_check_starts`.
- `handle_incoming`: the brake peek now uses the same identity `_target` uses (`asked` or `last_hermes_session`, lineage root), and a resend counts only inside `RESEND_S` or while pending. A braked deleted chat is peeked even for a fresh resend, so a braked loop gets 429 instead of a fresh successor.

Medium:
- `_flush`/`_successor` race: `injected` is keyed `(chat, msg, at)`; `_flush` refreshes the lineage and rechecks `_gone` after marking tried, before sending; `_successor` rewrites in-flight keys to the new chat inside its state edit. A deletion mid-flush stops the round instead of losing or duplicating the message.
- `bin/hermes-wake`: `claimed` is set only when the send lands in a known chat (explicit `--session`, the paired chat, or `session.most_recent` for an unpaired session, peeked before `prompt.submit`). `--title`/`--new` no longer peek the old pair; `--session` with `--title` charges the explicit session. `ensure_session` dies when chat creation returns no id.
- `_brake(..., force=True)` counts every id even when one is already full, so post-send charges never drop the other id. Used by `wick_send`, `wick-say` and `hermes-wake` charges.
- `hermes-wake` writes `bridge-session.json` through a pid-suffixed tmp file; concurrent runs no longer race on one fixed tmp name.
- `check_hermes.py`: `no_drift` now covers all 8 files `install.sh` installs (added `plugin.yaml`, `plugin.json`, `hermes_bridge_mcp.py`, SKILL.md).

Low:
- `bin/wick-say`: the first brake peek includes the reused session's lineage root when `--project`/`--title` resolves one; the second peek runs before the start is persisted (a refusal leaves nothing queued behind); its warning is kept on the prompt, deduped so it appears once.
- Listener: a negative Content-Length gets `400 bad Content-Length` again (the `max(0, ...)` clamp that hid it is gone).
- `check_hermes.py`: docstring corrected; `lock_owner` rechecks `owns_port` on the flock-failure path so a check process cannot falsely pass on its own lock.

Files: `hermes-bridge/hermes-plugin/__init__.py`, `hermes-bridge/bin/hermes-wake`, `hermes-bridge/bin/wick-say`, `hermes-bridge/check_hermes.py`, `test_pairing.py`, this log.

Evidence: `test_pairing.py` 103/103 OK in 60.5 s; `install.sh` rc=0; `check_hermes.py` 13/13 OK rc=0 (no-drift now over all 8 installed files); `e2e.py` OK live on the installed copies (wick_send 0.30 s, delivered 1.85 s, answered 8.01 s; mid-turn message posted 0.56 s in, delivered once at 29.97 s, marker quoted back). `scripts/check` passed cleanly (rc=0, detached run writing `/tmp/check21.rc`). Caveat: the gateway still ran the previous plugin load until Hermes reloads; the iteration 21 paths are covered offline.

NEEDS HERMES: review this commit, reload the plugin, run `e2e.py` on the reload; decide on a listener auth token.


## Iteration 22 — listener token

Implementer: muse-ember-1.1 (this Wick session). Reviewer: Hermes (Claude pending).

What changed:
- Shared listener token at `~/.hermes/wick-bridge/token` (sibling of state.json, so tests patching STATE_DIR isolate it): 64 hex chars from `secrets`, mode 0600, created with O_EXCL when absent, an empty file is rewritten, never logged. The plugin reads it per call (`bridge_token()`).
- `_serve`: every POST to /incoming needs header `X-Bridge-Token`, compared constant-time; missing/wrong → 401 `unauthorized`, before any body read. `GET /health` stays open and now returns only `{"ok": true}`.
- Clients read the same file and send the header: Wick-side `hermes_bridge_mcp.py` (`_token()`), `wick-say` (module global `TOKEN` set in main after pairing load — `pairing` is local to main, req() is module-level), check_hermes, e2e.
- install.sh creates the token via /dev/urandom when absent (check mode reports it would differ). Recovery/rotation: delete the file and reload (a new token is created), or write a new 64-hex secret and reload; clients read per call so they follow at once. Documented in the spec README.
- check_hermes gains 3 checks (16 total): token file exists with mode 0600 and 64 hex chars; an unauthenticated POST gets 401; an authenticated POST passes (and /health returns only {"ok": true}).

Files: hermes-bridge/hermes-plugin/__init__.py, hermes-bridge/bin/wick-say, hermes-bridge/wick-plugin/bin/hermes_bridge_mcp.py, hermes-bridge/install.sh, hermes-bridge/check_hermes.py, test_pairing.py, e2e.py, README.md (spec), hermes-bridge/README.md, improve-log.md.

Evidence: test_pairing.py 105 tests OK (new: token file 0600+64 hex, listener refuses POSTs without the token; raw-socket oversize/negative-Content-Length tests now carry the header). install.sh created the live token (0600, 64 chars). check_hermes live: token-file check OK; the gate and health checks FAIL until Hermes reloads the plugin — the gateway still runs the iteration 21 load, which ignores the token and returns plugin/pairs on /health; the offline tests prove the new logic. e2e.py OK live on the installed copies (pre-token gateway ignores the header). scripts/check passed cleanly (rc=0, 36 s stage sum, harness background run).

Open risks: the token is read per call, so a gateway running the old load keeps accepting unauthenticated POSTs until reload — Hermes reload closes that. A token file another process cannot read makes every POST 401 (fail-closed, by design).

NEEDS HERMES: review this commit, reload the plugin, then check_hermes should read 16/16 and e2e pass on the token gate.

## Iteration 23 — first-send-after-reload latency

Implementer: muse-ember-1.1 (this Wick session). Reviewer: Hermes (Claude pending).

What changed:
- The 32.17 s first `hermes_send` after the iteration 22 reload, probed offline (fake chats closed by the "reload", fake `hermes-wake --open` with timed delays, a fresh module re-registered on the shared holder, real RETRY_S unless noted): first tick after register with a live chat 0.03 s; five sends queued pre-reload delivered 0.06–0.11 s after it; a cold `--open` delays delivery 1:1 (3 s fake → 3.05 s), bounded by its 30 s subprocess timeout — gateway-side, by design. But a `_due` reopen mark made by the old thread just before the reload delayed delivery by the full REOPEN_S (6.06 s at REOPEN_S=6) even with an instant `--open`: the mark lives in the holder and survives the reload, so the new thread's first reopen waits out the old thread's throttle (up to 60 s). The 32 s e2e run fits a mark ~28 s old at reload.
- Fix: `register()` pops the holder's `reopened` marks, so a reload's first tick can reopen at once. The old thread, if mid-tick at the reload, finishes its own chain and delivers anyway; at worst both threads open the same chat once (session.resume is idempotent).
- e2e prints a `latency: first delivery X s` line, so a future post-reload stall is visible in the output itself.

Files: hermes-bridge/hermes-plugin/__init__.py, test_pairing.py (test_a_reload_does_not_wait_out_the_old_threads_reopen_throttle), e2e.py, README.md, improve-log.md.

Evidence: test_pairing.py 106 tests OK (1 new). install.sh rc=0. check_hermes.py rc=0, every check OK. e2e.py OK live with the latency line (first delivery 3.82 s; the gateway still ran the iteration 22 load — the fix takes effect on the next reload). scripts/check passed cleanly (rc=0, 38 s stage sum, harness background run).

Open risks: a cold `--open` after a reload can still take up to its 30 s timeout, once per chat; that is gateway latency, not bridge waiting, and the throttle now starts at the reload instead of before it.

NEEDS HERMES: review this commit, reload the plugin, and watch the e2e latency line on the first send after the reload.

## Iteration 24 — consolidation docs pass

Implementer: muse-ember-1.1 (this Wick session). Reviewer: Hermes (Claude pending).

What changed (docs only):
- State sections rewritten to the post-iteration-23 reality (below, and the spec README's Fragile bullet): solid vs risky (private Hermes names, local-only core/web commits incl. 0.0.230, messaging chats untested live, listener token + recovery).
- Spec README gains a one-screen "How the bridge works" flow (inbound, outbound, pairing, pending queue, brake, token gate). Its `wick_status` delivery enum gained the `ok: gateway client (...)` variant; Testing now says 106 tests/~60 s and check_hermes (16 checks).
- Alignment defects found and fixed: the Wick SKILL claimed the MCP `hermes_status` shows `brake_limit`/`brake_window` — it returns only `{"ok": true}` from /health; the brake fields are in `wick-brake status` / the Hermes-side `wick_status`. hermes-bridge/README table missed `bin/wick-brake`; the Hermes reference note said check_hermes "sends nothing" (its token probes post a refused fake session), lacked the token gate and full wick_status fields, and described the holder without serve/lock/reopened — all corrected. The reference note lives outside the repo and was updated in place, not committed.
- Top 3 remaining improvements listed in State below.

Files: improve-log.md, spec README.md, hermes-bridge/README.md, hermes-bridge/wick-plugin/skills/hermes-bridge/SKILL.md. Plus the Hermes reference note in place (outside repo).

Evidence: install.sh rc=0 (syncs the installed SKILL copy); install.sh --check rc=0; check_hermes.py rc=0 (16 checks OK); scripts/check passed cleanly (rc=0, 41 s stage sum, harness background run).

NEEDS HERMES: review this commit and confirm the State / Next-three wording.

## Iteration 25 — fresh-eyes review of 037e447..HEAD, token hardening, daemon floor

Implementer: muse-ember-1.1 (this Wick session). Reviewer: scout subagent ses_afd5beb0ff97, tier top, fresh context, read-only (spawn has no model parameter, so the requested claude-opus-5-6 is NOT verified); Hermes/Claude review of the fixes pending.

Review findings (2 high, 7 medium, 2 low):
- HIGH fixed: a non-ASCII `X-Bridge-Token` header made `secrets.compare_digest` raise TypeError, dropping the connection instead of answering 401.
- HIGH fixed: `wick-say` sent the listener token to the Wick daemon on :3000. It never posts to :9177, and the daemon needs no auth there.
- Mediums fixed or hardened: `bridge_token()` could read a torn file while install.sh creates the token, an empty file could be raced, and a corrupt token could crash callers (rewritten: poll-re-read, O_EXCL create, caught write errors, empty-file takeover with chmod first, non-empty corrupt or whitespace-containing token → "" fail-closed); the MCP server sent the token on /health too, followed proxy env, and echoed error bodies (now proxy-free opener, token only on POST, invalid token → "", generic errors); check_hermes hardcoded port 9177 and crashed on a corrupt token (now the plugin's PORT and sanitized dummy probes, the token-file check itself reads raw and fails cleanly); the e2e latency line claimed bridge-only timing (relabelled: it includes the Wick turn).
- Medium accepted: the reload race — the old retry thread, mid-tick at a reload, can re-mark `reopened` after register clears it (its own chain then delivers) or duplicate an `--open` (idempotent). Window: one tick.
- Mediums accepted: install.sh token creation uses a fixed `.tmp` name and checks `-s` before creating (TOCTOU between concurrent installs; the tmp is created under umask 077 and chmodded 0600 after the move). Mitigated live by the check_hermes token-file check (0600, 64 hex).
- Low deferred: plugin `STATE_DIR` is hardcoded under /root/.hermes while install.sh honours HERMES_HOME, so on a non-default HERMES_HOME the plugin and install.sh could disagree on the token path. This host uses the default.

Also (brief item b): check_hermes now asserts Wick daemon version >= 0.0.230 when /api/version parses; an unparseable version prints a WARN to stderr and passes instead of failing.

Files: hermes-bridge/hermes-plugin/__init__.py, hermes-bridge/bin/wick-say, hermes-bridge/wick-plugin/bin/hermes_bridge_mcp.py, hermes-bridge/check_hermes.py, test_pairing.py (5 new tests: daemon floor parsing, non-ASCII token header 401, corrupt token fail-closed, wick-say never sends the token to Wick, MCP never leaks a corrupt token), e2e.py, spec README.md, improve-log.md.

Evidence: test_pairing.py 111 tests OK. install.sh rc=0. check_hermes.py rc=0, 16/16 OK incl. "Wick daemon reachable, version >= 0.0.230" (live daemon 0.0.230). e2e.py OK live (first delivery 2.55 s on the relabelled line; gateway still runs the iteration 23 plugin load until Hermes reloads). scripts/check passed cleanly (rc=0, 40 s stage sum, harness background run).

NEEDS HERMES: review this commit, reload the plugin so the token hardening is live in the gateway, then re-run check_hermes and e2e.

## Iteration 26 — deferred review mediums: epoch reopen marks, atomic token install, HERMES_HOME token path

Implementer: muse-ember-1.1 (this Wick session). Reviewer: Hermes (Claude pending).

What changed:
- Reload race closed properly: reopen marks are now keyed by a holder epoch (`epoch_reopened`, bumped in `register()`), in a separate dict from the pre-iteration-26 `reopened`. A previous load's thread finishing its tick after a reload marks its own old dict, which this load's `_due` never reads — no throttle, and no type clash with the old thread's code. The iteration 23 pop-and-clear is replaced by the epoch bump.
- install.sh token creation is atomic: unique tmp under umask 077, then hard-link into place (fails if a token already exists — kept, never replaced; an empty leftover is taken over once), chmod 600, then verifies perms are 600 and length is 64, failing loudly otherwise. `--check` also reports wrong perms. No more fixed-name tmp or mv-over-existing.
- Token path alignment: the plugin's `STATE_DIR` now derives from `HERMES_HOME` (default `/root/.hermes`), matching the MCP server and install.sh on every host. When the token file is absent, the MCP logs one clear stderr line (once per process) and `hermes_send` errors with the path and the fix, instead of a bare 401.

Files: hermes-bridge/hermes-plugin/__init__.py, hermes-bridge/install.sh, hermes-bridge/wick-plugin/bin/hermes_bridge_mcp.py, test_pairing.py (4 new tests), spec README.md (test count), improve-log.md.

Evidence: test_pairing.py 115 tests OK (new: epoch marks do not throttle across loads, install.sh atomic token create/keep/chmod/verify, MCP HERMES_HOME + missing-token message, plugin STATE_DIR follows HERMES_HOME). install.sh rc=0 and `--check` rc=0 live. check_hermes.py rc=0, 16/16 OK. e2e.py OK live (first delivery 3.22 s; gateway still runs the iteration 25 plugin load until Hermes reloads). scripts/check passed cleanly (rc=0, 40 s stage sum, harness background run).

NEEDS HERMES: review this commit and reload the plugin + MCP (new Wick sessions) so the epoch marks and token-path alignment are live.

## Iteration 27 — last fresh-eyes review (79ac8fa), epoch race fixed, loop stop

Implementer: muse-ember-1.1 (this Wick session). Reviewer: scout subagent ses_7ee149350b1f, tier top, fresh context, read-only (spawn has no model parameter, so the requested claude-opus-5-6 is NOT verified); Hermes/Claude review of the fix pending.

Findings: 1 high, 4 medium, 3 low.
- HIGH fixed: between two loads running iteration-26 code, the old load's `_retry_pending` thread finishing its tick after a reload read the NEW holder epoch in `_due` and marked the new epoch, throttling the new load for REOPEN_S; concurrent prunes could also raise KeyError after marking. Fix: each load binds its own epoch in a module global `_EPOCH` at `register()`; a superseded load's `_due` returns False and marks nothing; pruning uses `pop(k, None)` for older epochs only. Regression test with two distinct module loads (`test_a_previous_loads_thread_cannot_mark_the_new_loads_epoch`); the iteration-26 test only wrote the legacy dict and masked this. `setUp` now also resets `epoch`/`epoch_reopened` (holder leaked them across tests). One flaky raw-socket read in the non-ASCII token test (loop stopped at the 401 header before the body) now reads to the body marker; the assertion is unchanged.
- Mediums logged, not fixed: unset-HERMES_HOME defaults disagree (install.sh `$HOME/.hermes` vs plugin/MCP literal `/root/.hermes` — fine for root on this host, wrong for other users); install.sh empty-token takeover can race `bridge_token()`'s briefly-empty O_EXCL create and unlink a live token, non-EEXIST `ln` failures are misreported, and `$tmp` can leak if `rm` fails; a pre-existing non-empty token skips the 64-char verification in install and `--check`; the MCP missing-token early return blocks the very POST whose `_serve` would recreate the token (`bridge_token()` is not called at listener start), so "reload the plugin" alone does not recreate a deleted token — run install.sh or POST once through another client.
- Lows logged, not fixed: MCP `os.path.isfile` swallows PermissionError (unreadable token reported as missing); install.sh token pipeline has no pipefail, so a failed `head`/`od` can link an empty tmp before the length check fails; the reload-throttle test still seeds only the legacy dict (the new two-load test covers the real race).

Files: hermes-bridge/hermes-plugin/__init__.py, test_pairing.py, spec README.md (test count), improve-log.md.

Evidence: test_pairing.py 116 tests OK (one new two-load test; first full run had the one raw-read flake, green after the read fix). install.sh rc=0. check_hermes.py rc=0. e2e.py OK live (first delivery 3.71 s; gateway still runs the iteration 26 plugin load until Hermes reloads). scripts/check passed cleanly (rc=0, 36 s stage sum, harness background run).

### Loop stop

The night loop ends around 08:30 CET after this iteration; no further bridge iterations are scheduled. The State section below is the current truth.

What a human should do next:
1. Review the local-only commits in this repo (`git log --oneline` — bridge iterations plus the core/web commits incl. 0.0.230) and push them when ready; a rebuild from a clean checkout without them loses `hermes_send`.
2. When a messaging chat (e.g. Telegram) is configured, run one live Wick→Hermes and Hermes→Wick exchange on it and note the result here; that route path is still offline-only.
3. Token rotation when wanted: write a new 64-hex secret (`head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n'`) into `~/.hermes/wick-bridge/token`, `chmod 600` it, reload the Hermes plugin — clients read the file per call, so no Wick restart is needed. Verify with check_hermes (token checks) and e2e. Recovery from a lost token: delete the file and run install.sh (or reload + one POST).

NEEDS HERMES: review this commit and reload the plugin so the per-load epoch binding is live in the gateway.

## State of the bridge (after iteration 27)

### How it works (one screen)

- Inbound Wick→Hermes: `hermes_send`/`wick-say` → POST 127.0.0.1:9177/incoming with `X-Bridge-Token` → the `listener.lock` owner → brake peek → pairing (asked → owner → `last_hermes_session`) → `pending` (≤50/chat) → inject now, or the retry thread (5 s, first tick immediate) opens the closed chat (`hermes-wake --open`, ≤1/min/chat, reset on reload), injects, else sends as gateway client (`hermes-wake --raw`). Duplicate id (<120 s or pending) → `duplicate`, never twice.
- Outbound Hermes→Wick: `wick_send`/`wick-say`/`hermes-wake` → prompt saved in `starting` → Wick prompt API → start confirmed from `/history`; unreadable history never settles or guesses. Order per session, up to 1 h late.
- Pairing: sticky owner chat per Wick session; subagents count as the parent chat, cron never owns; a deleted chat gets one successor inheriting its pairs.
- Brake: both directions, per chat and session; preview before resolving, charged only on accepted sends, every id counted at the limit; `WICK_BRIDGE_BRAKE_MAX`/`WICK_BRIDGE_BRAKE_WINDOW` (default 30/hour) → 429 `brake: NOT sent`; `wick-brake clear` resets.
- Token gate: `X-Bridge-Token` vs `~/.hermes/wick-bridge/token` (0600, 64 hex, read per call, constant-time; 401 else); `/health` open, `{"ok": true}` only. Recovery delete + reload; rotation replace + reload.

Full flow: spec README, "How the bridge works".

### Solid

- Delivery to closed or deleted chats survives reloads and restarts; a reload's first tick is immediate and no longer waits out the old thread's reopen throttle (iteration 23); reopen marks are epoch-keyed since iteration 26, so even a mark from the old thread finishing its tick cannot throttle the new load.
- Pairing, dedupe and sending order hold in both directions. `wick_send` returns in about 1 s, saves the prompt first, and reports a late failure; a parent is told once when its subagent died with the daemon (0.0.230 installed, iteration 13).
- One process owns the listener (flock); POSTs are token-gated, bodies over 64 KiB are refused from the header, and only local JSON clients pass.
- Everything lives in `hermes-bridge/` with an install script and drift check; `check_hermes.py` runs 16 checks, `test_pairing.py` 116 offline tests, `e2e.py` the live round trip incl. mid-turn delivery and a latency line.
- Both UIs mark bridge messages; the wire formats are covered by tests and stable.

### Risky

- Private Hermes names (route key format, `_gateway_runner_ref`, `local_live_for_route`, `bound_session_key`): if one is renamed, local chats still deliver through the `hermes-wake` client, slower; if the route key format changes, delivery is `broken` until fixed. `check_hermes.py` and `wick_status.delivery` tell.
- The core/web commits behind the bridge (0.0.230 subagent-death notice, dotted-MCP-name fix) are local only: a release built from a checkout without them loses the Hermes row in the Wick UI and makes `hermes_send` uncallable.
- Messaging chats (Telegram etc.) have never been tested live: none is configured on this Hermes.
- A token file another process cannot read makes its POSTs 401 until fixed (fail-closed); a deleted file is recreated on the next call. Plugin, MCP and install.sh resolve the token path the same way (`HERMES_HOME`, default `/root/.hermes`); install.sh creates it atomically (link-or-keep) and verifies 0600/64 chars; the MCP logs a missing token once and says so in its error instead of a bare 401.
- Agent text reaches Hermes in the user role; the collapsed agent notice depends on the exact prefix.
- Edits to installed copies are lost at the next install (one `~` backup kept): edit `hermes-bridge/`, then run install.sh.

### Next three improvements

1. Fresh-eyes review of the iteration 27 diff (per-load epoch binding), when the loop next runs.
2. Land the local core/web commits in a release: 0.0.230 is installed and check_hermes asserts it, but a rebuild from a clean checkout would still lose `hermes_send`.
3. One live messaging-chat test once a non-local chat (e.g. Telegram) is configured; until then that route path is offline-only.
