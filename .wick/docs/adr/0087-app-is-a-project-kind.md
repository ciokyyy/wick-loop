# An App is a Project record of kind app

A plugin whose `plugin.json` has an `app` block (title, icon, entry, layout mode) is an App: it adds its own page to Wick, runs its own Sessions and keeps its own Rules, Skills, env and MCP tools. Wick stores each App as a Project record with `kind: "app"` and root `<data_root>/apps/<id>/`, one App per plugin. An App Session is a Session whose Project is an App, so Session storage, the runner, Rules, Skills and tool gating are reused without a second container type. The cost is a filter: every `projects.list()` caller must skip Apps, so they never appear in the Projects list, and App Sessions never appear in the main Session list.

A separate App store was rejected because it would duplicate the Project tabs, env rules and the tool gate for no gain; keeping Apps inside the plugin Project the User opened was rejected because a bot's runs would flood that Project and its data would mix with the User's code.

The App's server holds "Server secrets", write-only and injected only into the server process; the agent never sees them and reaches the outside world through the App's MCP tools. "Session env" is the App Project's normal env. Both are edited in App settings. A new App Project enables the App's own MCP server plus Wick defaults; `plugin.json` may set install-time on/off defaults for each global MCP server and each built-in Wick tool, and the User overrides them later. These switches are Project-level, so every Project gets them, not only Apps.

The App page has two layout modes, chosen in the `app` block. In `default` mode Wick keeps the left Sidebar listing the App's Sessions and the header, and mounts the App UI under the header. In `custom` mode the App draws its own sidebar and header and Wick keeps only a thin rail to leave the App and open the command palette. The App places Wick-rendered blocks (Session list, Session view, feed, Composer, new-Session button) with `hostApi.blocks.mount(element, kind, props)`, which returns `unmount`; it can set props, theme tokens and CSS parts, but Wick renders the inside of each block. Wick injects block styles into the App's shadow root, because host CSS does not reach it.

Disabling an App hides it and stops its server, keeping its data. Removing an App asks first, archives its Sessions and keeps its data folder.

Modules: crates/store/src/projects.rs, crates/store/src/sessions.rs, crates/api/src/routes.rs, crates/daemon/src/plugins.rs, crates/daemon/src/ext_plugins.rs, web/src/routes/+layout.svelte, web/src/lib/components/Sidebar.svelte, docs/guide/plugins.md
