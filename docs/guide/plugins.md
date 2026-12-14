# Plugins

Wick's daemon owns a plugin kernel and manages built-in plugins at runtime. Built-in toggles are global, persist in `<config_root>/plugins.json`, and take effect without a restart.

## Built-in plugins

Four built-in plugins ship in the daemon:

- `plugin.design`: owns the FigCraft route family. While disabled, `/figcraft/*`, `/api/figcraft/live/`, and `/api/projects/{id}/design` return `404 Not Found`. `/craft/*` and `/api/craft` are not affected.
- `harness.claude`: handles Claude models (`claude/*`).
- `harness.pi`: handles `opencode-go/*`, `openai-codex/*`, and models from the provider registry.
- `harness.agy`: fallback harness for models not claimed by Claude or Pi; it requires the Antigravity account token.

All four are enabled by default. A prompt for a model whose harness plugin is disabled returns `409 Conflict` naming that plugin, for example `model 'claude/haiku' requires disabled plugin 'harness.claude'`, before any Session event is appended.

## plugins.json

Global plugin state lives in `<config_root>/plugins.json` (default `~/.config/wick-loop/plugins.json`; `--config-root` moves it). A missing file uses the defaults: version `1`, empty disabled and external lists.

```json
{
  "version": 1,
  "disabled": ["plugin.design"],
  "external": [{ "path": "/srv/wick/my-plugin", "devMode": false }]
}
```

`disabled` lists plugin IDs switched off (built-ins or registered external plugins); they stay off after a daemon restart. `external` lists explicit external plugin directories or `plugin.json` paths; `devMode` is stored per entry. The daemon writes the file atomically through a temporary file and rename. Do not edit it while the daemon is running, because a toggle can overwrite the edit. Malformed JSON or a `version` greater than `1` stops the daemon at startup with an error naming the file. Fix the file or remove it to restore defaults, then start the daemon.

## External plugin manifest (v1)

External plugins live in `<config_root>/plugins/*/plugin.json` (directory discovery) or in an absolute path registered through `POST /api/plugins/external` (or the `external` array in `plugins.json`). Explicit entries override a discovered plugin with the same `id` and log a warning.

```json
{
  "schemaVersion": 1,
  "id": "my-plugin",
  "title": "My Plugin",
  "version": "0.1.0",
  "server": {
    "command": ["node", "${WICK_PLUGIN_DIR}/server.js"],
    "cwd": "${WICK_PLUGIN_DIR}",
    "env": { "PORT": "${WICK_PLUGIN_PORT}" },
    "healthPath": "/health",
    "lazy": true,
    "idleTimeoutMs": 900000,
    "maxWsBytes": 16777216,
    "devUrl": "http://127.0.0.1:5173"
  },
  "mcp": {
    "command": ["node", "${WICK_PLUGIN_DIR}/mcp.js"],
    "env": { "ROOT": "${PROJECT_ROOT}" }
  },
  "ui": { "entry": "ui/index.js" }
}
```

`schemaVersion` must be `1` and `id` must match `^[a-z0-9][a-z0-9-]{0,63}$`. A manifest must define `server`, `mcp`, or both. Commands are argv arrays and never pass through a shell. `server` defaults: `healthPath` `/health`, `lazy` true, `idleTimeoutMs` 900000 (`0` disables idle reaping), `maxWsBytes` 16 MiB capped at 64 MiB. `server.devUrl` must be an `http` or `https` loopback URL (`127.0.0.1`, `::1`, or `localhost`); it is used only when the plugin's `devMode` is true. Server command, `cwd`, and `env` expand `${WICK_PLUGIN_PORT}`, `${WICK_PLUGIN_DIR}`, and `${WICK_CONFIG_ROOT}`; `mcp` expands `${WICK_PLUGIN_DIR}` and `${WICK_CONFIG_ROOT}` and rewrites `${PROJECT_ROOT}` to `{root}` for Session-root expansion. Unknown `${...}` placeholders are rejected. `ui` is preserved verbatim on the plugin status summary.

## External lifecycle

`lazy: true` plugins start in `state: "idle"` and spawn on first target resolution (bound to an ephemeral loopback port with a 256-bit `WICK_PLUGIN_TOKEN`, health-checked for up to 5 seconds, with one early-exit retry). `lazy: false` plugins start asynchronously at boot, registration, or enable, reporting `state: "starting"` until healthy. `devMode` stops the managed child and reports `state: "dev"` (`active: true`); leaving `devMode` returns to `idle` or starts a non-lazy child. Unexpected exits retry with 1s/2s/4s backoff and latch `state: "crashed"` after three crashes within 60 seconds; target resolution then answers `503`, and `reload` or disable-then-enable clears the crash window. Idle reaping runs every 60 seconds and skips plugins with in-flight requests. Process-group records live in `<data_root>/ext-plugins/` and are adopted and cleaned at daemon startup. MCP-only plugins (`server` omitted) report `state: "running"` with `active: true` once synced and have no HTTP target.

## `/ext/<id>/*` HTTP and WebSocket proxy

External plugins with a `server` block are reachable through the daemon at `/ext/<plugin_id>/<rest>` over HTTP, SSE, and WebSocket, inheriting the same listener and auth boundary as `/api/*` (ADR 0084). Requests to unknown, disabled, or MCP-only plugins return `404`; a `crashed` plugin returns `503`; upstream connect errors return `502` and a 30-second connect/header timeout returns `503`. Invalid plugin IDs and percent-decoded `..` segments or NUL bytes in the path return `400`. The proxy never reaches outside loopback: managed children bind `127.0.0.1` on an ephemeral port, and `server.devUrl` is restricted to loopback hosts.

The proxy strips inbound `Cookie`, `Authorization`, `X-Wick-Plugin-Token`, `X-Wick-Plugin-Prefix`, and hop-by-hop headers, rewrites `Host` to the loopback `host:port`, and injects `X-Wick-Plugin-Prefix: /ext/<id>`. Managed children also receive `X-Wick-Plugin-Token: <WICK_PLUGIN_TOKEN>` (a per-child 256-bit secret); `devMode` targets `server.devUrl` without the token. On responses it strips `Set-Cookie` and hop-by-hop headers, sets `X-Content-Type-Options: nosniff`, and rewrites root-relative `Location: /...` values to `/ext/<id>/...` while leaving external locations untouched. Because daemon cookies and authorization never reach plugins, plugin UI code uses its own scoped credentials.

SSE and other streaming responses pass through without buffering, and WebSocket upgrades require the same origin, connect upstream before returning `101 Switching Protocols`, forward the negotiated `Sec-WebSocket-Protocol`, and enforce `maxWsBytes` (16 MiB default, capped at 64 MiB). In-flight HTTP streams and WebSocket sessions hold an `ActiveRequestGuard` so idle reaping cannot stop their plugin child until the request closes. Malformed or oversized WebSocket frames close the relay.

The manifest `ui` field is preserved for tools and status today; Wave 2 adds Native ESM `ui` assets served through this proxy inside a shadow-root Workbench slot. See [ADR 0084](../adr/0084-external-plugins-local-trust-and-ext-proxy.md).

## HTTP API

The management endpoints are:

- `GET /api/plugins`: list every plugin as `PluginStatusDto` (`id`, `kind`, `enabled`, `active`, `state`, `generation`, `error`, `manifest`, `devMode`). Built-ins report `kind: "builtin"`, `manifest: null`, `state: "running"` when enabled or `"disabled"` when not, and a `generation` that starts at `0` at boot and increments on each toggle. External entries report `kind: "external"` and a manifest summary (`title`, `version`, `hasServer`, `hasDevUrl`, `hasMcp`, `ui`).
- `PUT /api/plugins/{id}`: update a plugin with `{ "enabled": bool }` or `{ "devMode": bool }` (at least one field is required; an empty body is `400`, an unknown id is `404`). Built-ins reject `devMode` with `400`; `devMode` is valid only for external plugins declaring `server.devUrl`.
- `POST /api/plugins/external`: register an external plugin directory with `{ "path": "/absolute/path" }` and return `201`; relative or missing paths are `400`, duplicate IDs are `409`.
- `DELETE /api/plugins/external/{id}`: remove an explicit external plugin (`204`). Directory-discovered plugins return `400`; remove their directory or disable them instead.
- `POST /api/plugins/{id}/reload`: reload an external plugin from `plugin.json`. Invalid manifests return `400` and leave any running child untouched; a valid reload stops and restarts the plugin when enabled outside `devMode` and non-lazy, and resets the crash window. Built-ins return `400` with `built-in plugins cannot be reloaded; toggle enabled instead`; an unknown id is `404`.
- `GET /api/plugins/{id}/logs`: `{ "lines": [...] }` from the child stderr ring buffer (last 200 lines, each capped at 4 KiB) for external plugins; `{ "lines": [] }` for built-ins; an unknown id is `404`.

Enabled external plugins with an `mcp` block are synced into `<config_root>/mcp.json` under the reserved `plugin.<id>` key with `enabled: true`. Registration rolls back `plugins.json` if the `mcp.json` write fails; disabling or removing calls `McpHost::forget` for the server. Daemon startup reconciles `mcp.json` by pruning stale `plugin.*` entries and restoring entries for enabled external plugins.

Example: disable the Design plugin, then enable it again:

```sh
curl -X PUT http://127.0.0.1:3000/api/plugins/plugin.design   -H 'content-type: application/json'   -d '{"enabled":false}'

curl -X PUT http://127.0.0.1:3000/api/plugins/plugin.design   -H 'content-type: application/json'   -d '{"enabled":true}'
```

Disabling persists `plugin.design` in `plugins.json`, makes the FigCraft routes answer `404`, and increments `generation`. Re-enabling restores the routes immediately without restarting. Each toggle publishes a global `plugins_changed` event (`{ "pluginId": "plugin.design", "generation": N }`), and the SSE stream at `/api/status/sessions/events` forwards it as a named `plugins_changed` frame. The REST API is the management surface; there is no Settings page for plugins yet.
