# Usage guides

One page per feature, for agents and users in other projects. A page says what the feature is, how to use it, and gives one working example. Contributor notes live in `docs/architecture.md`.

- [MCP servers and Craft apps](mcp-servers.md): add a server to `mcp.json`, gate it per Project, let a server start on its first call from a cached tool list, open a Craft app's editor.
- [Build status](build-status.md): link a Session to a ticket spec, read the Session list sub-line and the spec page, write ticket frontmatter the daemon understands.
- [Refreshing the model list](model-refresh.md): press Refresh models to pull pi.dev's newest official model catalogue into pi.
- [Project page](project-page.md): use the Project screen: Sessions list, tabs, skills and the Settings menu.
- [Rules](rules.md): write standing instructions for a Project, watch the 8 KiB cap and byte counter, and know when they reach a turn.
- [Execute-only mode](execute-only.md): every Session role advertises only `execute` (Subagents also keep `submit`), with typed `tools.*` wrappers, keyword structured `tools.edit`, `tools.map`, and the 32 KiB execute spill.
- [Reading URLs](read-urls.md): how `read` fetches a page (site handlers, user-agent rotation, Firecrawl, Parallel, Jina) and which Settings keys it uses.
- [grep runs as rg](grep-as-rg.md): `bash` rewrites a plain `grep` to `rg` when an `rg` binary exists, which patterns it translates, and what stays grep.
- [Session archive](session-archive.md): idle Sessions move into `archive.db`; search compressions, tool outputs and errors with SQL; what is kept and what is not.
- [Quota line](quota-line.md): read a subscription model's 5-hour and weekly quota in a thin line under the Session header.
- [Wake timers](wake-timers.md): schedule a zero-process wakeup with `background(action="wake")` so a Session can end its turn instead of running sleep loops.
- [Find in a Session](session-find.md): press `⌘F` to search loaded turns and tool calls, or walk the delivered prompts as a turn navigator with `Enter`.
- [Status page](status-page.md): read the daemon's host, process, storage and external-binary telemetry, and the monthly token ledger with its cache-hit and latency filters.
- [Providers and Usage](providers-and-usage.md): connect a key or account on Providers, search the available providers, and read each quota window's coloured bar, reset line and balance on Usage.
- [Settings page](settings-page.md): jump between the Settings sections with the chip bar, use the slider presets, and read the sticky dirty-state save bar.
- [Plugins](plugins.md): toggle the fifteen built-in plugins (the workspace plugins, the service plugins, and the three harness plugins), read `<config_root>/plugins.json`, and call the `/api/plugins` endpoints.
- [Issues](issues.md): file a bug from the Session right panel, accept agent proposals and questions, preview Markdown with OpenUI blocks, CodeDiff and live read-only Board embeds, and press Fix to insert the fix instruction into the composer.
- [Skills](skills.md): the three Skill roots, plugin Skill folders, and `requires-mcp` to show a Skill only while its MCP server is on.
