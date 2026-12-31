---
type: note
---
# Hermes bridge build log

History of the first build. The alias `hermebridge`, the 409 answer and the pending installs below no longer exist.
Current design: README.md. Later changes: improve-log.md.

Implemented 2026 (Wick session `ses_fdc2bb3d9063`). Spec: `README.md` in this folder.
Did NOT edit `/root/.hermes/config.yaml`, did NOT restart `hermes.service` (Hermes side activation pending).

## Deliverables written

- Hermes: `/root/.hermes/plugins/wick-bridge/plugin.yaml`, `/root/.hermes/plugins/wick-bridge/__init__.py`
  (`wick_send`/`wick_list_sessions`/`wick_status`, listener thread on `127.0.0.1:9177` env `WICK_BRIDGE_PORT`,
  state `/root/.hermes/wick-bridge/state.json` atomic tmp+rename, log `bridge.log` capped ~1 MiB, exact footers per spec).
- Wick: `/root/.config/emberloop-rs/plugins/hermes-bridge/plugin.json` (`skills: "skills"` confirmed correct:
  `ext_plugins.rs` requires one folder name, no slash), `bin/hermes_bridge_mcp.py`,
  `skills/hermes-bridge/SKILL.md` (frontmatter `name: hermes-bridge`).
- Registered: `POST /api/plugins/external {"path": "/root/.config/emberloop-rs/plugins/hermes-bridge"}` → **201**
  `state: running, enabled: true, hasMcp: true`. `plugins.json` external[] contains it; `mcp.json` contains
  `plugin.hermes-bridge` `{command: python3, args: [.../bin/hermes_bridge_mcp.py], env: {HERMES_BRIDGE_URL: http://127.0.0.1:9177}, enabled: true}`.
- Skill discovery: `GET /api/skills` lists `hermes-bridge` at `.../skills/hermes-bridge/SKILL.md`. PASS.

## Tests (raw results)

### Test 1 — MCP handshake: PASS
Piped `initialize`, `notifications/initialized`, `tools/list`, bogus method, malformed line into the stdio server:

```
{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05","capabilities":{"tools":{}},"serverInfo":{"name":"hermes-bridge","version":"0.1.0"}}}
{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"hermes_send",...},{"name":"hermes_status",...}]}}
{"jsonrpc":"2.0","id":3,"error":{"code":-32601,"message":"method not found: bogus"}}
{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"parse error"}}
```

### Test 2 — spoon-feed mock `HERMES_BRIDGE_URL`: PASS
Mock received exactly `{"wick_session":"ses_abc","text":"hello hermes"}` and
`{"wick_session":"ses_abc","text":"REFUSE me","hermes_session":"local-x"}` (second, mock 409 → `isError: true`
with `409 ... hermes session not live / injection refused`). `hermes_status` 200 passthrough. Missing
`text` → `{"ok": false, "error": "text required"}` isError. Unknown tool → isError. Nothing hung.

### Test 3 — real listener down (`127.0.0.1:9177` connection refused, Hermes not restarted): PASS
`hermes_status` and `hermes_send` both returned cleanly:
`{"content":[{"type":"text","text":"{\"ok\": false, \"error\": \"0 <urlopen error [Errno 111] Connection refused>\"} "}],"isError":true}`

### Hermes plugin unit test (fake ctx + mock Wick API, listener on 19177): PASS
Registered tools `['wick_list_sessions','wick_send','wick_status']`; `GET /health` 200 pairs:0;
`/incoming` unpaired → 404 `no hermes session mapped`; `wick_send new` created `ses_new1` and prompted with
exact footer `[hermes-bridge] from Hermes session local-test1. To reply, inside execute call: tools.call("plugin.hermes-bridge.hermes_send", ...)` written to real state file then removed;
paired `/incoming` → fake `inject_message` received `[hermes-bridge] Message from Wick session ses_new1:\nreply from wick\n\n(To answer, call the wick_send tool...)`, 200;
injection refused → 409; bad path → 400. Test state/log deleted afterwards (`state.json` recreated on demand).

### Test 4 — throwaway Wick session calling the plugin tool: **FAIL (Wick core bug, not plugin)**
Throwaway `ses_b5a69fc2b4b4` created, prompted to call `tools.call("plugin.hermes-bridge.hermes_status")`:
`tools.servers()` includes `'plugin.hermes-bridge': ''` and `tools.search('hermes')` lists both tools with
call names `plugin.hermes-bridge.hermes_send` / `plugin.hermes-bridge.hermes_status` — so registration,
mcp.json sync, spec advertisement and `POST /api/sessions/{id}/mcp/list` (200, both tools) all work.
But every actual call fails before reaching the MCP server:

```
ToolError: unknown tool "plugin.hermes-bridge.hermes_status"
hermes-bridge.hermes_status ERR unknown tool "hermes-bridge.hermes_status"
plugin-hermes-bridge.hermes_status ERR unknown tool "plugin-hermes-bridge.hermes_status"
hermes_status ERR unknown tool "hermes_status"
POST /api/sessions/{id}/mcp/call {"name":"plugin.hermes-bridge.hermes_status"} -> 404 {"error":"unknown tool \"plugin\"","kind":"failed"}
```

Root cause (repo `crates/tools/src/mcpclient.rs` `attempt`/`call_within` and `crates/tools/src/mcp_host.rs` `call`):
server name is derived by `name.split_once('.')`, so for `plugin.hermes-bridge.hermes_status` the server
resolves to `"plugin"`, which is not a registered server. Any dotted MCP server name (i.e. every external
plugin MCP server, synced as `plugin.<id>`) is therefore uncallable from `execute`; specs are advertised but
unreachable. Existing ext_plugins tests only assert mcp.json sync, never an end-to-end dotted-name call.
Throwaway session deleted: `DELETE /api/sessions/ses_b5a69fc2b4b4` → 200, absent from `GET /api/sessions`.

Fix needed in Wick core (outside this spec's non-goals; for Hermes/user decision): resolve the server by
`split_once('.')` in `mcpclient.rs` (~lines 592, 796, 878) and `mcp_host.rs` (~line 73), then rebuild/redeploy
daemon and re-run test 4. No workaround inside the plugin exists (server name is always `plugin.<id>`).

## Hermes-side activation still required (tests 5-6)
Add `wick-bridge` to `plugins.enabled` + `plugins.entries.wick-bridge.allow_gateway_injection: true` in
`/root/.hermes/config.yaml`, restart `hermes.service`, verify `hermes plugins list`, listener on 9177, e2e ping-pong.
## Follow-up (Hermes review: alias + Wick core fix)

### (1) Dotless alias in SKILL.md: DONE
`/root/.config/emberloop-rs/plugins/hermes-bridge/skills/hermes-bridge/SKILL.md` now instructs
`tools.call("hermebridge.hermes_send", text=..., wick_session=...)` and `tools.call("hermebridge.hermes_status")`,
notes the `hermebridge` dotless alias MCP server in `mcp.json` (same plugin binary), and states `plugin.json` is
unchanged. Hermes verified `POST /api/sessions/{id}/mcp/call {"name":"hermebridge.hermes_status","args":{}}` →
`{"ok":"{\"ok\": true, \"plugin\": \"wick-bridge\", \"pairs\": 1}"}`. Hermes side live: plugin enabled,
listener 127.0.0.1:9177 /health ok, `ctx.inject_message` returned 200 on a real POST /incoming.

### (2) Wick core dotted-name fix: DONE, built, not yet installed/live
Root cause: `split_once('.')` in `crates/tools/src/mcpclient.rs` and `crates/tools/src/mcp_host.rs` resolved
`plugin.hermes-bridge.hermes_status` to server `plugin` instead of `plugin.hermes-bridge`.
Fix: new `McpRegistry::split_call` resolves the longest registered server name that is a prefix of the call
name (non-empty tool remainder), plus `pub(crate) server_for_call` for `McpHost::call`; used in
`attempt_retry`, `call_within`, `attempt` (mcpclient.rs) and `call` (mcp_host.rs). Errored servers intentionally
still match so their config error surfaces (existing test
`entries_without_a_command_or_url_are_refused_and_unknown_servers_stay_unknown` pins this).

Regression tests added:
- `crates/tools/tests/mcpclient.rs`: `dotted_server_names_resolve_by_longest_prefix` (fake server
  `plugin.myplug`, `Toolbox.call("plugin.myplug.echo")` and `call_within`).
- `crates/tools/tests/mcp_host.rs`: `a_dotted_server_name_resolves_by_longest_prefix` (`McpHost::call`).

Raw results:
```
cargo test -p tools --test mcpclient --test mcp_host dotted
  test a_dotted_server_name_resolves_by_longest_prefix ... ok
  test dotted_server_names_resolve_by_longest_prefix ... ok

cargo test -p tools --test mcpclient --test mcp_host
cargo test: 37 passed (2 suites, 3.80s)   # after removing the error-filter in split_call

cargo nextest run -p tools
     Summary [   5.868s] 429 tests run: 429 passed, 1 skipped

cargo nextest run --workspace --test-threads 8
     Summary [  18.153s] 1593 tests run: 1593 passed, 8 skipped   (EXIT:0)

scripts/check: fmt, deny, machete, comment budget, clippy, openapi, generated, icons,
wire-diff stages passed (background/foreground harness time limits killed the in-script
nextest stage repeatedly with no target/*.failed markers; the detached workspace nextest
above is the same command and passed). First workspace run exposed one failure,
api::build every_repository_spec_builds: "hermes-bridge: no ticket with frontmatter in
.../specs/hermes-bridge/issues" — fixed by adding issues/01-hermes-wick-bridge/issue.md;
re-run passed.
```
Release built with `WICK_HOME=/root/.local/share/emberloop-rs HOME=/root scripts/release`:
```
release 0.0.226 (x86_64-unknown-linux-gnu) written to target/release-dist
timings: web 0.0s mitts 63.2s total 63.4s
not published; rerun with --publish to upload
target/release/wick --version  ->  wick 0.0.226
md5 target/release/wick == target/release-dist/wick-x86_64-unknown-linux-gnu (73439ad73293fdbeddc6b404938c17c9)
```
NOT installed and daemon NOT restarted by this session (per Hermes instruction): live daemon still
`GET /api/version -> {"version":"0.0.225"}`, process still `/root/.local/share/emberloop-rs/current/wick`
(current -> releases/0.0.225). To install when Hermes schedules the restart:
`target/release/wick --data-root /root/.local/share/emberloop-rs update --file "$PWD/target/release/wick" --session <id>`.
After that restart, re-run test 4 against `plugin.hermes-bridge.hermes_status` and the alias can be retired.

## Live re-verification on 0.0.226 (daemon restarted by user/Hermes)

Daemon updated 0.0.225 -> 0.0.226 outside this session; verified `GET /api/version -> {"version":"0.0.226"}`.
Throwaway session `ses_aaa9e812c4d9` created (201, projectId proj_e4b40d5f94a3), used, then DELETED (200) and verified absent from `GET /api/sessions?projectId=proj_e4b40d5f94a3` list. Raw results:

```
POST /api/sessions/{id}/mcp/call {"name":"plugin.hermes-bridge.hermes_status","args":{}}
  -> 200 {"ok":"{\"ok\": true, \"plugin\": \"wick-bridge\", \"pairs\": 1}"}
POST /api/sessions/{id}/mcp/call {"name":"hermebridge.hermes_status","args":{}}
  -> 200 {"ok":"{\"ok\": true, \"plugin\": \"wick-bridge\", \"pairs\": 1}"}
tools.call("plugin.hermes-bridge.hermes_status")
  -> ok: true / plugin: wick-bridge / pairs: 1
DELETE /api/sessions/ses_aaa9e812c4d9 -> 200; session absent from list afterwards
GET /api/sessions/ses_aaa9e812c4d9 -> 405 (endpoint does not support that verb; absence verified via list)
```

Test 4 PASS on the live build: dotted `plugin.hermes-bridge.<tool>` resolves by longest registered
server prefix (`split_call`/`server_for_call`). The dotless `hermebridge` alias in mcp.json and the
alias wording in SKILL.md may now be retired at Hermes' discretion; plugin.json was never changed.
