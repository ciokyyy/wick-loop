---
title: Plugins
description: Manage built-in plugins, build external plugins and Web UI panels, and call the plugin host API.
sidebar:
  order: 1
---

# Plugins

Wick's daemon owns a plugin kernel and manages built-in plugins at runtime. Built-in toggles are global, persist in `<config_root>/plugins.json`, and take effect without a restart.

## Built-in plugins

Fifteen built-in plugins ship in the daemon, all enabled by default. Disabling a built-in persists in `<config_root>/plugins.json` and takes effect without a restart. Routes owned by a disabled plugin answer `404 Not Found`.

View and workspace plugins:

- `plugin.craft`: owns the Craft route family `/craft/*`, `/api/craft` and the FigCraft routes `/figcraft/*`, `/api/figcraft/live/` and `/api/projects/{id}/design`. While disabled they return `404 Not Found`, and Skills from external plugins are hidden. The Craft and FigCraft MCP servers keep following their `mcp.json` `enabled` flag. FigCraft was `plugin.design` before; a leftover `plugin.design` entry in `disabled` still turns off the FigCraft routes only.
- `plugin.usage`: gates `/api/providers/{provider}/usage`.
- `plugin.status`: gates `/api/status/system`, `/api/status/binaries`, and `/api/status/tokens`; `/api/status/sessions/events` stays available.
- `plugin.cache`: gates `/api/sessions/{id}/usage`.
- `plugin.spec`: gates `/api/builds` and `/api/sessions/{id}/build`.
- `plugin.skills`: gates `/api/skills`, `/api/skills/{name}`, and `/api/skills/{name}/history`.
- `plugin.craft` (see above): also gates `/craft/*` and `/api/craft`.
- `plugin.prompts`: gates `/api/prompts` and `/api/prompts/{id}`.
- `plugin.personas`: gates `/api/personas` and rejects a Subagent `spawn` that names a persona with `400` and `plugin.personas is disabled`.

Service plugins:

- `plugin.transcribe`: gates `POST /api/transcribe` and hides the Composer and Issue dictation buttons while disabled.

  Dictated prompts and steers carry `voice: true`; the event log and copied text stay clean, while the model-bound text gets `\n\n[Note: part of this message is voice-transcribed and may contain recognition errors.]` once. Feed user and steer bubbles show a subtle `Voice` badge; the Composer stores the draft flag in `wick-loop:draft-voice:<sessionId>`.
- `plugin.push`: gates `/api/push/key`, `/api/push/subscribe`, `/api/push/unsubscribe`, `/api/push/visible`, and `/api/push/test`. While disabled the push watcher drops alerts for hidden `Notify` blocks, question floors, and terminal errors without updating the guard, and Settings hides the notification controls.
- `plugin.titles`: controls automatic Session title generation. While disabled, new title runs make no model call and persist nothing, in-flight retries stop promptly, and the runner does not start title generation.
- `plugin.supervision`: gates `/api/sessions/{id}/subagents`, hides the `spawn`, `steer`, `stop`, and `result` tools from the model Toolbox with denied reason `plugin.supervision is disabled`, and launches tool processes with `WICK_SUPERVISION_ENABLED=0`.

Harness plugins:

- `harness.claude`: handles Claude models (`claude/*`).
- `harness.pi`: handles `opencode-go/*`, `openai-codex/*`, and models from the provider registry.
- `harness.agy`: fallback harness for models not claimed by Claude or Pi; it requires the Antigravity account token.

A prompt for a model whose harness plugin is disabled returns `409 Conflict` naming that plugin, for example `model 'claude/haiku' requires disabled plugin 'harness.claude'`, before any Session event is appended. The proxy-policy plugins `plugin.compression` and `plugin.ponytail` are not registered yet.

## plugins.json

Global plugin state lives in `<config_root>/plugins.json` (default `~/.config/wick-loop/plugins.json`; `--config-root` moves it). A missing file uses the defaults: version `1`, empty disabled and external lists.

```json
{
  "version": 1,
  "disabled": ["plugin.craft"],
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
  "capabilities": ["projects.read"],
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

`schemaVersion` must be `1` and `id` must match `^[a-z0-9][a-z0-9-]{0,63}$`. A manifest must define `server`, `mcp`, `skills`, or any mix. `skills` is the name of one folder inside the plugin directory (no `/`, `..` or empty name) that holds Skill folders; the daemon adds it as a read-only Skill root while the plugin is enabled (see [Skills](skills.md)). `capabilities` is an optional string list allowing `projects.read` and `sessions.write`; any other name rejects the manifest, and the accepted list appears in the plugin status summary. Commands are argv arrays and never pass through a shell. `server` defaults: `healthPath` `/health`, `lazy` true, `idleTimeoutMs` 900000 (`0` disables idle reaping), `maxWsBytes` 16 MiB capped at 64 MiB. `server.devUrl` must be an `http` or `https` loopback URL (`127.0.0.1`, `::1`, or `localhost`); it is used only when the plugin's `devMode` is true. Server command, `cwd`, and `env` expand `${WICK_PLUGIN_PORT}`, `${WICK_PLUGIN_DIR}`, `${WICK_CONFIG_ROOT}`, and `${WICK_HOST_API}`; `mcp` expands `${WICK_PLUGIN_DIR}` and `${WICK_CONFIG_ROOT}` and rewrites `${PROJECT_ROOT}` to `{root}` for Session-root expansion. Unknown `${...}` placeholders are rejected. `ui` is preserved verbatim on the plugin status summary.

### Example: wickslate

The `wickslate` plugin (a view-only board canvas, `<config_root>/plugins/wickslate/`) is a native server plus a Session right-panel tab. It reads the Session Project root through the host API (`projects.read`) and never takes a path from the browser. Its Rust server serves its own `/ui/*` assets through `/ext/wickslate/*`; the board canvas runs in a `sandbox="allow-scripts"` iframe.

```json
{
  "schemaVersion": 1,
  "id": "wickslate",
  "title": "Wickslate",
  "version": "0.1.0",
  "capabilities": [
    "projects.read"
  ],
  "server": {
    "command": [
      "${WICK_PLUGIN_DIR}/bin/wickslate-server"
    ],
    "healthPath": "/health",
    "lazy": true,
    "idleTimeoutMs": 600000
  },
  "ui": {
    "entry": "ui/entry.js",
    "css": "ui/ui.css",
    "slots": [
      {
        "slot": "session.rightPanel",
        "id": "wickslate",
        "label": "Editor",
        "icon": "layout",
        "defaultWidth": "50%"
      }
    ]
  }
}
```

## App plugins

An external plugin may add one `app` block to `plugin.json` and become an App: a plugin with its own Project-like workspace.

```json
"app": { "title": "Notes", "icon": "notebook", "entry": "ui/app.js", "layout": "default",
         "tools": { "mcp": { "enable": [], "disable": [] }, "builtin": { "enable": [], "disable": ["bash"] } } }
```

`entry` falls back to `ui.entry`; a manifest with neither is rejected. `layout` is `default` or `custom` (default `default`). `tools` lists the switches the App Project starts with: `mcp` names pass `valid_tool_name`, `builtin` names must be switchable built-ins (see [MCP servers](mcp-servers.md)); anything else rejects the manifest. When the plugin has an `mcp` block, its `plugin.<id>` entry in `mcp.json` is written `gated: true` and the App Project starts with that tool on.

The daemon creates `<data_root>/apps/<id>/` and an App Project `app_<id>` (kind `app`, `appPluginId` set) when the plugin loads or is enabled. Reinstalling reuses the same Project: its Env and User tool switches stay, and only missing default tools are added. `GET /api/apps` lists the App Projects of enabled plugins (disabling hides an App, keeping its Sessions and data); `GET /api/projects` does not, and `DELETE /api/projects/{id}` answers `400` for one.

Secrets are plugin-owned variables in `<config_root>/plugin-secrets.json` (mode 0600). `GET /api/plugins/{id}/secrets` returns only names (`{ "names": [...] }`); `PUT` takes `{ "set": {NAME: value}, "remove": [NAME] }` and `400`s a name outside `[A-Za-z_][A-Za-z0-9_]*`. The daemon adds them to the plugin server's environment before its `WICK_*` variables. They never enter a Session Toolbox, Project Env or the status API. A change restarts a running server at once (an eager server starts again; a lazy one on its next request), or sets `restartPending` (present only when true) and restarts when the App has no active turn. A corrupt secrets file is an error; the daemon never overwrites it.

Disabling an App plugin answers `409` while its Project has an active turn. `DELETE /api/plugins/external/{id}?confirm=true` removes an App: the daemon revokes the plugin token, stops the server, answers `409` if a turn is active, archives the App's Sessions, marks the Project removed and drops `plugin.<id>` from `mcp.json`. `apps/<id>/` stays on disk. Without `confirm=true` an App answers `400`; other plugins need no confirmation. A repeated call finishes the removal.

`GET /api/sessions` omits App-project Sessions unless `?projectId=app_<id>` explicitly asks for that App; `/api/status/sessions/events` status frames include `projectId`, and Web Push payloads add `projectKind` (`"app"` or `"project"`) and `appId` (for App Sessions).

### Web UI routes and layouts

Enabled Apps appear in the Sidebar **Apps** section with their manifest icon, title, and a status dot; clicking opens `/apps/<pluginId>`. `/apps/<pluginId>/s/<sessionId>` opens that App's Session with the normal feed and composer, and `/apps/<pluginId>/settings/<tab>` reuses the Project settings tabs with a breadcrumb back to the App. Visiting `/p/<appProjectId>/...` redirects to the matching `/apps/<pluginId>/...` path. App routes render their own shell instead of the Project switcher and main Session list: the App sidebar header shows the App icon, title, `App` label, and `+` New App Session button, with the `App Sessions` list below. App Sessions never enter the main Session list; `/api/status/sessions/events` status frames route by `projectId` to the App store.

`layout: "default"` draws Wick's App sidebar and header (App badge, server state pill, App settings button, plus App home and Panel controls in Session view) around the mounted App UI. `layout: "custom"` hides Wick's sidebar and header and shows a 44 px rail with Back to Wick, command palette (`⌘K`), and App settings next to the full-bleed mounted App UI; settings pages still use the Wick settings shell.

When the App breaker throttles an App (30 creates or prompts in 60 seconds), `GET /api/plugins` reports `throttled: true` and the Sidebar shows a `Throttled` badge with the `Archive all + disable` action. The current action disables the App plugin; archiving all App Sessions needs a daemon endpoint that is not exposed yet.

## External lifecycle

`lazy: true` plugins start in `state: "idle"` and spawn on first target resolution (bound to an ephemeral loopback port with a 256-bit `WICK_PLUGIN_TOKEN`, health-checked for up to 5 seconds, with one early-exit retry). `lazy: false` plugins start asynchronously at boot, registration, or enable, reporting `state: "starting"` until healthy. `devMode` stops the managed child and reports `state: "dev"` (`active: true`); leaving `devMode` returns to `idle` or starts a non-lazy child. Unexpected exits retry with 1s/2s/4s backoff and latch `state: "crashed"` after three crashes within 60 seconds; target resolution then answers `503`, and `reload` or disable-then-enable clears the crash window. Idle reaping runs every 60 seconds and skips plugins with in-flight requests. Process-group records live in `<data_root>/ext-plugins/` and are adopted and cleaned at daemon startup. MCP-only plugins (`server` omitted) report `state: "running"` with `active: true` once synced and have no HTTP target. Managed children receive `WICK_HOST_API=http://127.0.0.1:<bound daemon port>/plugin-host/v1`, the base URL of the plugin host capability API, and `${WICK_HOST_API}` expands in server command, `cwd`, and env values.

## `/ext/<id>/*` HTTP and WebSocket proxy

External plugins with a `server` block are reachable through the daemon at `/ext/<plugin_id>/<rest>` over HTTP, SSE, and WebSocket, inheriting the same listener and auth boundary as `/api/*` (ADR 0084). Requests to unknown, disabled, or MCP-only plugins return `404`; a `crashed` plugin returns `503`; upstream connect errors return `502` and a 30-second connect/header timeout returns `503`. Invalid plugin IDs and percent-decoded `..` segments or NUL bytes in the path return `400`. The proxy never reaches outside loopback: managed children bind `127.0.0.1` on an ephemeral port, and `server.devUrl` is restricted to loopback hosts.

The proxy strips inbound `Cookie`, `Authorization`, `X-Wick-Plugin-Token`, `X-Wick-Plugin-Prefix`, and hop-by-hop headers, rewrites `Host` to the loopback `host:port`, and injects `X-Wick-Plugin-Prefix: /ext/<id>`. Managed children also receive `X-Wick-Plugin-Token: <WICK_PLUGIN_TOKEN>` (a per-child 256-bit secret); `devMode` targets `server.devUrl` without the token. On responses it strips `Set-Cookie` and hop-by-hop headers, sets `X-Content-Type-Options: nosniff`, and rewrites root-relative `Location: /...` values to `/ext/<id>/...` while leaving external locations untouched. Because daemon cookies and authorization never reach plugins, plugin UI code uses its own scoped credentials.

SSE and other streaming responses pass through without buffering, and WebSocket upgrades require the same origin, connect upstream before returning `101 Switching Protocols`, forward the negotiated `Sec-WebSocket-Protocol`, and enforce `maxWsBytes` (16 MiB default, capped at 64 MiB). In-flight HTTP streams and WebSocket sessions hold an `ActiveRequestGuard` so idle reaping cannot stop their plugin child until the request closes. Malformed or oversized WebSocket frames close the relay.

The manifest `ui` field is preserved for tools and status today; Wave 2 adds Native ESM `ui` assets served through this proxy inside a shadow-root Workbench slot. See [ADR 0084](../adr/0084-external-plugins-local-trust-and-ext-proxy.md).

## Plugin host API

Managed plugin children with a `WICK_PLUGIN_TOKEN` call the daemon's host capability API at `WICK_HOST_API` (`http://127.0.0.1:<bound daemon port>/plugin-host/v1`). `GET /plugin-host/v1/projects/{id}` with `Authorization: Bearer <WICK_PLUGIN_TOKEN>` resolves a Project to `{ "id", "name", "root" }` when the plugin's manifest declares `capabilities: ["projects.read"]`. Errors are JSON `{"error": "<text>"}`: `401` for a missing, malformed, or unknown token, `403` when the authenticated plugin lacks `projects.read`, and `404` for an unknown Project id. App servers declaring `"sessions.write"` can also drive Sessions inside their own `app_<id>` workspace: `GET /sessions`, `POST /sessions` (`201`, rejects invalid `model` with `400`), `GET /sessions/{id}` (`SessionDto` + `status`), `POST /sessions/{id}/prompt` (`400` on `goldfish` one-shot Sessions), `POST /sessions/{id}/steer`, `POST /sessions/{id}/cancel`, `POST /sessions/{id}/archive` (idle only, `409` while a turn is active), and `GET /sessions/{id}/events` (JSON snapshot `{events, status, usage}` with `?tail` and `?after_seq`, or SSE with `Accept: text/event-stream` or `?stream=1`; `409` if archived). Requests against missing Sessions return `404`; missing capability, disabled plugins, coding Projects, or another App's Sessions return `403`. Creating or prompting more than 30 times in a sliding 60-second window per App returns `429` with `Retry-After` and marks `throttled: true` on `GET /api/plugins`. A token authenticates the plugin as soon as its child is live, including during the startup health check, and stops working when the child stops. In `devMode` the daemon starts no child and sends no token, so the host API is unavailable; develop with the normal lazy start instead. The capability gate bounds the plugin server only: plugin UI runs on the Wick origin and shares the local-trust boundary of ADR 0084. All `/plugin-host/v1/*` routes are excluded from `openapi.json`; see [ADR 0085](../adr/0085-plugin-host-capability-api.md) and [ADR 0088](../adr/0088-plugin-host-sessions-write.md).

## HTTP API

The management endpoints are:

- `GET /api/plugins`: list every plugin as `PluginStatusDto` (`id`, `kind`, `enabled`, `active`, `state`, `generation`, `error`, `manifest`, `devMode`, and optional `restartPending` / `throttled`). Built-ins report `kind: "builtin"`, `manifest: null`, `state: "running"` when enabled or `"disabled"` when not, and a `generation` that starts at `0` at boot and increments on each toggle. External entries report `kind: "external"` and a manifest summary (`title`, `version`, `capabilities`, `hasServer`, `hasDevUrl`, `hasMcp`, `ui`, `app`).
- `PUT /api/plugins/{id}`: update a plugin with `{ "enabled": bool }` or `{ "devMode": bool }` (at least one field is required; an empty body is `400`, an unknown id is `404`). Built-ins reject `devMode` with `400`; `devMode` is valid only for external plugins declaring `server.devUrl`.
- `POST /api/plugins/external`: register an external plugin directory with `{ "path": "/absolute/path" }` and return `201`; relative or missing paths are `400`, duplicate IDs are `409`.
- `DELETE /api/plugins/external/{id}`: remove an explicit external plugin (`204`). Directory-discovered plugins return `400`; remove their directory or disable them instead.
- `GET /api/plugins/{id}/secrets`, `PUT /api/plugins/{id}/secrets`: App secret names and updates (see App plugins). `GET /api/apps` lists the App Projects of enabled plugins.
- `POST /api/plugins/{id}/reload`: reload an external plugin from `plugin.json`. Invalid manifests return `400` and leave any running child untouched; a valid reload stops and restarts the plugin when enabled outside `devMode` and non-lazy, and resets the crash window. Built-ins return `400` with `built-in plugins cannot be reloaded; toggle enabled instead`; an unknown id is `404`.
- `GET /api/plugins/{id}/logs`: `{ "lines": [...] }` from the child stderr ring buffer (last 200 lines, each capped at 4 KiB) for external plugins; `{ "lines": [] }` for built-ins; an unknown id is `404`.

Enabled external plugins with an `mcp` block are synced into `<config_root>/mcp.json` under the reserved `plugin.<id>` key with `enabled: true`. Registration rolls back `plugins.json` if the `mcp.json` write fails; disabling or removing calls `McpHost::forget` for the server. Daemon startup reconciles `mcp.json` by pruning stale `plugin.*` entries and restoring entries for enabled external plugins.

Example: disable the Design plugin, then enable it again:

```sh
curl -X PUT http://127.0.0.1:3000/api/plugins/plugin.craft   -H 'content-type: application/json'   -d '{"enabled":false}'

curl -X PUT http://127.0.0.1:3000/api/plugins/plugin.craft   -H 'content-type: application/json'   -d '{"enabled":true}'
```

Disabling persists `plugin.craft` in `plugins.json`, makes the Craft and FigCraft routes answer `404`, and increments `generation`. Re-enabling restores the routes immediately without restarting. Each toggle publishes a global `plugins_changed` event (`{"pluginId": "plugin.craft", "generation": N}`), and the SSE stream at `/api/status/sessions/events` forwards it as a named `plugins_changed` frame. Manage plugins live in **Settings -> Plugins** (`/plugins`), including global switches, `devMode`, reload, logs, and external plugin add/remove.

## Wave 2 Web UI plugins

External plugins with a `server` block can ship a Native ESM UI that Wick mounts in an open Shadow Root inside Workbench slots. There are no iframes: the host fetches the module and stylesheet through `/ext/<id>/*`, applies the stylesheet with `adoptedStyleSheets`, and calls your module's `mount(shadowRoot, hostApi)`.

### Manifest `ui` block and asset MIME types

Add `ui` to `plugin.json`:

```json
{
  "schemaVersion": 1,
  "id": "demo-panel",
  "title": "Demo Panel",
  "version": "1.0.0",
  "server": {
    "command": ["node", "${WICK_PLUGIN_DIR}/server.mjs", "--port", "${WICK_PLUGIN_PORT}"],
    "healthPath": "/health"
  },
  "ui": {
    "entry": "ui/panel.mjs",
    "css": "ui/panel.css",
    "slots": [
      {
        "slot": "session.rightPanel",
        "id": "demo-panel.inspector",
        "label": "Demo Inspector",
        "icon": "panel-right",
        "defaultWidth": "50%"
      }
    ]
  }
}
```

`ui.entry` and `ui.css` are paths relative to the plugin's `/ext/<id>/` proxy prefix. The daemon's `/ext` proxy sets `X-Content-Type-Options: nosniff`, so your server MUST return `Content-Type: text/javascript; charset=utf-8` for the entry module (`.mjs`/`.js`) and `Content-Type: text/css; charset=utf-8` for the stylesheet. The stylesheet is fetched with `?v=<generation>` and applied synchronously before `mount` runs.

Slot declarations in `ui.slots` use `{ slot, id, label, title?, icon?, order?, defaultWidth?, mobile?, frameless?, group?, hint? }`. `defaultWidth` is a pixel number or a percentage string such as `"50%"`; percentages resolve against the panel container, re-derive on container resize until the user drags, and clamp to 320px minimum and 60% maximum. Malformed or out-of-range values are ignored and the 420px default applies. `mobile` accepts `"tab"` on `session.rightPanel` to opt into the compact segmented view; other values are ignored. `frameless: true` on `session.rightPanel` omits the host header (title, switcher, reload, close) and lets the plugin fill the panel edge to edge; on desktop the host draws a visible Close pill in the panel's top-right corner, while compact viewports close via the session header Back control. Icons come from the host allow-map (`chart-column`, `key`, `activity`, `folder`, `settings`, `plug`, `panel-right`, `layers`, `sparkles`, `code`, `layout`, `terminal`, `file-text`, `eye`, `wrench`) and fall back to `plug`. Enabled external plugins are synced into the Workbench immediately; disabling a plugin removes its slots and clears its composer context.

The complete Workbench slot set is:

- `sidebar.nav`: navigation item; `href` routes to the plugin page.
- `page.view`: full page view that mounts the plugin's `ui.entry` by `view` id.
- `session.header.actions`: action button; dispatches `wick:plugin-action` on `window` with `{ detail: { pluginId, id } }`.
- `session.rightPanel`: collapsible/resizable Session side panel; supports `defaultWidth` (px or percent), `mobile: "tab"` for a compact segmented-tab layout, `frameless: true` for a headerless full-bleed panel, and mounts `ui.entry`/`ui.css`.
- `session.composer.actions`: Composer toolbar action.
- `session.composer.context`: reactive composer context chip store.
- `project.tabs`: Project settings tab.
- `settings.tabs`: Settings tab.
- `commandPalette.commands`: command palette entry; dispatches `wick:plugin-action`.

External `ui.slots` declarations may use `sidebar.nav`, `page.view`, `session.rightPanel`, `session.header.actions`, and `commandPalette.commands`; the remaining slots are currently built-in host slots. Built-in plugins may register, hide, and replace items in all nine slots.

### `mount(shadowRoot, hostApi) -> unmount()`

The module must export a synchronous `mount(shadowRoot, hostApi)` function. It receives the plugin's open Shadow Root and must return an `unmount()` cleanup function (or `undefined`). Wick calls `unmount` before hot-reloading or removing the plugin, then clears the Shadow Root and tears down Host API subscriptions.

```js
export function mount(shadowRoot, hostApi) {
  shadowRoot.innerHTML = `
    <wick-panel title="Demo Inspector">
      <div class="inspector">
        <wick-input aria-label="Note" placeholder="Type a note"></wick-input>
        <wick-button variant="primary">Add to composer</wick-button>
      </div>
    </wick-panel>`;
  const input = shadowRoot.querySelector('wick-input');
  const button = shadowRoot.querySelector('wick-button');
  const onClick = () => hostApi.composer.addContext({
    id: 'demo-panel.selection',
    label: 'Demo selection',
    content: input.value || 'Selected element'
  });
  button.addEventListener('click', onClick);
  return () => button.removeEventListener('click', onClick);
}
```

The host is `web/src/lib/components/PluginMount.svelte`; the runtime is `web/src/lib/plugins/runtime.ts`. Asset URLs are generation-busted (`/ext/<id>/ui/panel.mjs?v=<generation>`), so a daemon reload produces a fresh module instance. If `mount` throws during load, the host shows a sibling `<wick-empty-state>` error boundary with a `Reload plugin` button; the plugin host element is not left in the DOM. The next generation bump or reload recovers cleanly.

Your stylesheet is scoped to the plugin's Shadow Root. Rules such as `button { background: red !important; }` affect only elements inside that Shadow Root; they do not leak to host controls or other plugins. Use `:host` and CSS custom properties from the host theme rather than global selectors.

### Host API v1

`hostApi` is created per mounted plugin:

- `pluginId`: your manifest `id`.
- `apiBase`: `/ext/<pluginId>`.
- `fetch(path, init?)`: `fetch` scoped under `/ext/<pluginId>/`; rejects absolute URLs, protocol-relative URLs, backslashes, and `..` path segments.
- `wsUrl(path)`: builds a `ws:`/`wss:` URL for `/ext/<pluginId>/<path>` on the current host.
- `session`: `{ id, projectId, subscribe(fn) }`. `subscribe` calls `fn` immediately with the current `{ id, projectId }` and again when the Session changes; it returns an unsubscribe function. Subscriptions are cleaned up automatically on unmount.
- `theme`: `{ current(), subscribe(fn) }`. `current()` returns `'dark'` or `'light'` from `<html data-theme="light">`; `subscribe` invokes immediately and on `data-theme` changes, returning an unsubscribe function. Subscriptions are auto-cleaned on unmount.
- `composer`: `{ addContext({ id, label, content }), removeContext(id) }`. Chips are deduped by `(pluginId, id)`; the store keeps at most **5 chips** and **8 KiB** of UTF-8 content total. Oversized chip content is truncated with `\n[truncated]`; adding chips over the byte budget drops the oldest chips until the total fits.
- `state`: `{ get<T>(), set<T>(value) }`. JSON-serialized best-effort storage in `sessionStorage` under `wick:plugin-state:<pluginId>`.
- `panel`: `{ close() }`. Closes the active Session right panel.
- `blocks`: `{ mount(target, kind, props?) }`. App plugins only; mounts a Wick Session block into `target` (`Element`) and returns an `unmount()` callback that is also registered with the plugin's cleanup set. `kind` is `sessionList`, `sessionView`, `feed`, `composer`, or `newSessionButton`. Throws when the plugin has no App Project, `target` is not an Element, `kind` is unknown, props are invalid, or `props.projectId`/`props.sessionId` belongs to another Project or App. Mounted blocks inherit the App's Session runtime and are cleaned up automatically on plugin unmount.

### App blocks and Shadow DOM styling

Supported `blocks.mount` props: `sessionId` (bind a block to an App Session; `sessionView`, `feed`, `composer` and `sessionList` also use the current runtime Session when omitted), `onselect` (override default navigation), `compact`, `placeholder`, `showHeader`, `label`, and `composerLabel` (`sessionView`). Passing `sessionId` makes that Session the active App Session stream, and the last explicit binding wins. Blocks expose CSS parts: `session-list`, `session-row`, `session-view`, `feed`, `composer`, and `new-session-button`. Style them in your plugin stylesheet with `[part="..."]` or `::part(...)`.

`applyWickStyles` keeps the plugin's own adopted stylesheet and appends the missing host sheets (`WICK_STYLES` and `WICK_BLOCKS_STYLES`) to `root.adoptedStyleSheets`; where `adoptedStyleSheets` is unavailable it injects `style[data-wick-style]` tags instead. Blocks consume the host `--fg-*`, `--surface-*`, `--border*`, `--brand*`, `--status-*`, `--font-*` and radius tokens with fallbacks, so they follow light/dark theme changes without leaking styles between plugins. Custom feed-row renderers are not supported in v1.

### Design System elements and CSS tokens

Register once by the host; all `<wick-*>` tags work inside nested plugin Shadow Roots because their own Shadow Roots use the host tokens:

- `<wick-panel title subtitle>`: titled panel with an optional `slot="actions"` slot and default body slot.
- `<wick-button variant="primary|ghost|danger" size="sm" disabled>`: native button inside its Shadow Root; supports `disabled`.
- `<wick-badge tone="accent|ok|warn|danger">`: inline badge.
- `<wick-input value placeholder disabled type aria-label>`: input with `delegatesFocus`; re-emits composed `input` and `change` events.
- `<wick-switch checked disabled aria-label>`: toggle switch; emits composed `change` with `detail.checked`.
- `<wick-tabs value tabs='[{"id":"a","label":"A"}]'>`: tab strip; invalid JSON logs a warning and renders empty; emits composed `change` with `detail.value`.
- `<wick-empty-state title description>`: empty/error state with default slot for actions.

Use the `:root` tokens defined in `web/src/app.css`: `--surface-0` to `--surface-3`, `--sidebar`, `--fg-1` to `--fg-4`, `--fg-disabled`, `--border`, `--border-strong`, `--input`, `--ring`, `--track`, `--on-accent`, `--brand`, `--brand-strong`, `--status-working`, `--status-needs`, `--status-done`, `--status-failed`, `--status-paused`, `--code-bg`, `--code-border`, `--font-sans`, `--font-mono`. Design System styles also reference legacy aliases (`--fg`, `--fg-muted`, `--accent`, `--danger`, `--ok`, `--warn`, `--radius-sm`, `--radius-md`) with fallbacks to these tokens. Example:

```css
.inspector {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 12px;
  background: var(--surface-1);
  border: 1px solid var(--brand);
}
```

### Session right panel and Composer context

A `session.rightPanel` plugin mounts beside the Session feed. The header shows the panel title, a panel switcher when multiple panels are available, `Reload`, and `Close`; drag the separator or use `ArrowLeft`/`ArrowRight` to resize between 320px and 60% of the container, persisted in `localStorage` under `wick:right-panel-width`. A `defaultWidth` string such as `"50%"` resolves against the container and re-derives on resize until the user resizes; a pixel number keeps its pixel width. On desktop the panel slides in from the right at `--dur-standard`. On viewports at or below 900px the panel becomes an overlay drawer that appears instantly with no slide; `Escape` or the backdrop closes it. With `"mobile": "tab"` in the slot declaration, viewports at or below 900px instead show a segmented `Session`/panel bar: both sides stay mounted, the hidden side uses `visibility: hidden` with `inert`, switching preserves the feed scroll position and plugin state, and Close, Escape or `hostApi.panel.close()` returns to Session. Flagged panels stay out of the overlay tab list while core tabs keep the overlay; changing `projectId` remounts the plugin. With `"frameless": true`, the host omits that header and fills the panel with the plugin's `ui.entry`; the plugin renders its own controls and closes via `hostApi.panel.close()` or the host's panel toggle. On desktop the host draws a visible `× Close` pill in the panel's top-right corner; compact viewports use the session header's Back control. The `Reload` button calls `POST /api/plugins/{id}/reload` and the SSE `plugins_changed` event bumps the generation, remounting the plugin with fresh assets.

Chips added through `hostApi.composer.addContext` appear above the Composer input with a remove button. On submit, Wick prepends each chip as:

```html
<plugin-context plugin="<pluginId>" label="<label>">
<content>
</plugin-context>
```

followed by a blank line and the user's prompt (after slash-command expansion). The serialized block is not written into the visible draft; optimistic send clears chips and restores them if sending fails. Disabling a plugin closes its panel and clears its chips.

### Development workflow

Run the daemon and web dev server with the `/ext` proxy:

```sh
WICK_DEV_API=http://127.0.0.1:3000 bun run dev --prefix web
```

`web/vite.config.ts` proxies `/api`, `/figcraft`, `/health`, and `/ext` (including WebSockets) to `WICK_DEV_API`. For a plugin with a Vite dev server, add a loopback `server.devUrl` to `plugin.json` and enable dev mode with `PUT /api/plugins/<id>` `{ "devMode": true }`; the daemon stops the managed child and proxies `/ext/<id>/*` to `devUrl` (no plugin token in dev mode). After changing `plugin.json` or assets, call `POST /api/plugins/<id>/reload`; the resulting `plugins_changed` SSE event refreshes the plugin list and remounts panels with a new `?v=<generation>` query. Re-enable the managed server by setting `devMode: false`.

The committed end-to-end fixture is `web/src/lib/plugins/__fixtures__/demo-panel/`: `plugin.json`, a loopback `server.mjs` serving `/health`, `/ui/panel.mjs` (`text/javascript; charset=utf-8`), and `/ui/panel.css` (`text/css; charset=utf-8`), plus `panel.mjs` and `panel.css` with a `?fail=1` throw-on-mount switch. `web/src/lib/plugins/integration.test.ts` covers list -> slot sync -> right panel -> Shadow Root mount -> composer chip -> submit -> generation hot reload -> sibling error boundary -> disable cleanup.


## New subsystems and views: prefer external plugins

Build new optional subsystems, views and panels as out-of-tree external plugins (`ext-plugins`) rather than adding them to the core daemon and embedded web bundle. An external plugin lives under `<config root>/plugins/<id>/` with its own `plugin.json`, managed server and UI assets; it hot-reloads through `POST /api/plugins/<id>/reload` without a core daemon release, rebuild or restart. Add a field to the core daemon only when it needs trusted core capabilities or process access that the plugin host does not expose; see `crates/daemon/src/ext_plugins.rs` and `crates/api/src/ext_proxy.rs`.
