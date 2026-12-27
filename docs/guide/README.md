---
title: Wick guides
description: "Guides for using Wick: setup, Sessions, compression, harnesses, tools, plugins, skills and reference."
sidebar:
  order: 1
---

# Wick guides

One page per feature, for agents and users in other projects. A page says what the feature is, how to use it, and gives one working example. Contributor notes live in [docs/architecture.md](../architecture.md).

## Start here

- [Getting started](getting-started.md): build Wick from source, start the local daemon, and connect your first model provider.

## Using Wick

- [Project page](project-page.md): use the Project screen: Sessions list, Tools, Secrets, settings tabs, skills and the Settings menu.
- [UI motion](ui-motion.md): how Wick animates shell push, compact sheets, route tabs, overlays and Session list reorders, and how reduced motion settles instantly.
- [Rules](rules.md): write standing instructions for a Project, watch the 8 KiB cap and byte counter, and know when they reach a turn.
- [Context compression](context-compression.md): how Wick folds long Sessions with billion-context blocks, nudges, preflight folds and `ctx:` handles.
- [Find in a Session](session-find.md): press `⌘F` to search loaded turns and tool calls, or walk the delivered prompts as a turn navigator with `Enter`.
- [Docs](docs.md): organize Project specs, Issues, ADRs, guides and repo docs under `.wick/docs/`, toggle per-file git tracking, and fix ignore rules.
- [Build status](build-status.md): link a Session to a ticket spec, read the Session list sub-line and the spec page, write ticket frontmatter the daemon understands.
- [Quota line](quota-line.md): read subscription quota windows in the header pill popover or phone Session menu row, refreshed every 60 s and kept during working turns.
- [Grill](grill.md): answer OpenUI Grill rounds with options, option notes, custom answers, skip and a compact reply that restores after reload.
- [Updated files](updated-files.md): review the files a Session turn changed in a collapsed card under the final answer.
- [Subagent reports](subagent-reports.md): read compact batch and standalone sub-agent report cards with child titles, role chips and expandable full reports.
- [Notifications](notifications.md): enable `plugin.push`, get Web Push alerts for `Notify` blocks, unanswered questions and terminal errors, and understand the 10-minute guard.

## Harnesses and models

- [Harnesses](harnesses.md): how Wick routes models to the claude, pi and agy harnesses, picks binaries, and shares one proxy and tool surface.
- [Providers and Usage](providers-and-usage.md): connect a key or account on Providers, search the available providers, and read each quota window's coloured bar, reset line and balance on Usage.
- [Refreshing the model list](model-refresh.md): press Refresh models to pull pi.dev's newest official model catalogue into pi.

## Tools and execute

- [Execute-only mode](execute-only.md): every Session role advertises only `execute` (Subagents also keep `submit`), with typed `tools.*` wrappers, keyword structured `tools.edit`, `tools.map`, and the 16 KiB execute spill.
- [Project tools and App secrets](project-page.md#tabs): toggle MCP servers and Built-in tools per Project, and set write-only Server secrets for App Projects.
- [Reading URLs](read-urls.md): how `read` fetches a page (site handlers, user-agent rotation, Firecrawl, Parallel, Jina) and which Settings keys it uses.
- [Reading audio and video](read-media.md): how `read` attaches an audio or video file for models that take that input, and which wires carry it.
- [grep runs as rg](grep-as-rg.md): `bash` rewrites a plain `grep` to `rg` when an `rg` binary exists, which patterns it translates, and what stays grep.
- [Wake timers](wake-timers.md): schedule a zero-process wakeup with `background(action="wake")` so a Session can end its turn instead of running sleep loops.
- [Browser in a Session](browser.md): drive a browser from Python in `execute` with browser-python, choose Chrome or obscura, and understand why the old browser CLI is blocked.

## Extending

- [Plugins](plugins.md): manage built-in plugins, build external plugins and Web UI panels, and call the plugin host API.
- [Skills](skills.md): write `SKILL.md` skills, use `skill_search`, edit skill files safely, and understand provenance and locking.
- [MCP servers and Craft apps](mcp-servers.md): add a server to `mcp.json`, gate it per Project, let a server start on its first call from a cached tool list, open a Craft app's editor.

## Reference

- [Settings page](settings-page.md): change model defaults, remote access, compression thresholds, tool keys and subagent ladders on the global Settings page.
- [Status page](status-page.md): read the daemon's host, process, storage and external-binary telemetry, and the monthly token ledger with its cache-hit and latency filters.
- [Session archive](session-archive.md): idle Sessions move into `archive.db`; search compressions, tool outputs and errors with SQL; what is kept and what is not.
