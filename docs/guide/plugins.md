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

Global plugin state lives in `<config_root>/plugins.json` (default `~/.config/wick-loop/plugins.json`; `--config-root` moves it). A missing file uses the defaults: version `1`, empty disabled list.

```json
{
  "version": 1,
  "disabled": ["plugin.design"]
}
```

`disabled` lists the built-in plugin IDs switched off; those plugins stay off after a daemon restart. The daemon writes the file atomically through a temporary file and rename. Do not edit it while the daemon is running, because a toggle can overwrite the edit. Malformed JSON or a `version` greater than `1` stops the daemon at startup with an error naming the file. Fix the file or remove it to restore defaults, then start the daemon.

## HTTP API

The management endpoints are:

- `GET /api/plugins`: list every plugin as `PluginStatusDto` (`id`, `kind`, `enabled`, `active`, `state`, `generation`, `error`, `manifest`, `devMode`). Built-ins report `kind: "builtin"`, `manifest: null`, `state: "running"` when enabled or `"disabled"` when not, and a `generation` that starts at `0` at boot and increments on each toggle.
- `PUT /api/plugins/{id}`: update a plugin with `{ "enabled": bool }` (at least one of `enabled` or `devMode` is required; an empty body is `400`, an unknown id is `404`). Built-ins reject `devMode` with `400`.
- `POST /api/plugins/{id}/reload`: `400` for built-ins with `built-in plugins cannot be reloaded; toggle enabled instead`; an unknown id is `404`.
- `GET /api/plugins/{id}/logs`: `{ "lines": [] }` for built-ins; an unknown id is `404`.

Example: disable the Design plugin, then enable it again:

```sh
curl -X PUT http://127.0.0.1:3000/api/plugins/plugin.design   -H 'content-type: application/json'   -d '{"enabled":false}'

curl -X PUT http://127.0.0.1:3000/api/plugins/plugin.design   -H 'content-type: application/json'   -d '{"enabled":true}'
```

Disabling persists `plugin.design` in `plugins.json`, makes the FigCraft routes answer `404`, and increments `generation`. Re-enabling restores the routes immediately without restarting. Each toggle publishes a global `plugins_changed` event (`{ "pluginId": "plugin.design", "generation": N }`), and the SSE stream at `/api/status/sessions/events` forwards it as a named `plugins_changed` frame. The REST API is the management surface; there is no Settings page for plugins yet.
