# App servers drive their own Sessions through the sessions.write capability

ADR 0085 made the plugin host API read-only with one capability, `projects.read`. An App (ADR 0087) must start and run Sessions with no browser open, so the host API gains a second capability, `sessions.write`. With it, a plugin server can create, prompt, steer, cancel, archive, read status and read the event stream of Sessions in its own App Project only. Its token never reaches a normal Project or another App's Sessions, and those requests answer `403`. The token, error bodies, `devMode` rule and `openapi.json` exclusion of ADR 0085 are unchanged.

Driving Sessions from the App UI through the browser API was rejected, because a bot must run while no page is open. A plugin-side copy of the runner was rejected, because it would bypass Wick's Rules, tool gate and Session history.

A run's result reaches the App server in two ways. The agent calls one of the App's own MCP tools with a structured result, and the server reads Session status and events through the host API. Wick puts no cap on concurrent App Sessions, so the App must throttle itself.

Modules: crates/api/src/plugin_host.rs, crates/api/src/plugins.rs, crates/daemon/src/plugins.rs, docs/guide/plugins.md
