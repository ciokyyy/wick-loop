---
title: Harnesses
description: How Wick routes models to the claude, pi and agy harnesses and the shared ACP driver.
sidebar:
  order: 1
---

# Harnesses

A harness is the agent process that runs a Session. Wick ships three built-in harness plugins, `harness.claude`, `harness.pi` and `harness.agy`, plus the shared ACP driver in `crates/harness-acp`. Every harness sends model requests through Wick's local proxy (`/proxy/<session token>/<wire path>`) and shares the same MCP tools, skills, subagents, compression and policy.

## Routing by model

The model id picks the harness (`crates/daemon/src/harnesses.rs`):

| Model id | Harness |
| --- | --- |
| Starts with `claude/` | `harness.claude` (priority 10) |
| Provider part is `opencode-go` or `openai-codex`, or a provider with a saved API key | `harness.pi` (priority 10) |
| Anything else | `harness.agy` (priority -100, fallback) |

The provider part is the text before `/` in a model id such as `openrouter/<model>`. A model from a provider with no saved key is not routed to pi: pi refuses that provider before it starts.

## Claude Code

`harness.claude` drives the real `claude` binary over `stream-json` through the local proxy's claude route. It syncs the CLI's OAuth `.credentials.json` rotation and uses `--resume` so a Session keeps its conversation after an idle restart. Model ids are `claude/<model>` for every first-party model in Claude Code's published catalogue (for example `claude/claude-opus-5-6`), plus the `claude/<alias>` aliases (for example `claude/opus`) that the CLI resolves to the newest model the subscription serves; the daemon refreshes both from that catalogue without a release.

Binary lookup: `WICK_CLAUDE_BIN` if set, else `<data-root>/claude/2.1.354/claude`, else `claude` on `PATH`.

## pi

`harness.pi` runs `pi --mode acp` in an isolated per-Session `HOME` under `<data-root>/pi-homes/<session>`, talking ACP over SSE. That `HOME` gets `.pi/agent/models.json` pointing at the local proxy for each OAuth endpoint and saved key, plus `.pi/agent/mcp.json` exposing Wick's tools directly. It supports `opencode-go`, `openai-codex` (ChatGPT OAuth), and the 29 bundled API-key providers in `crates/core/src/providers.rs`. Its own model catalogue refreshes from pi.dev and opencode's zen list; see [Refreshing the model list](model-refresh.md).

Binary lookup: `WICK_PI_BIN` if set, else `<data-root>/pi/v0.12.77/pi`, else `pi` on `PATH`.

## agy

`harness.agy` runs the Antigravity ACP server `agy_acp_server.par` with live model and reasoning-effort discovery over ACP. It is the fallback for models the other two do not claim. Before a Session starts, Wick checks that the account home has `antigravity-acp/acp_token.json`; if no Antigravity account is signed in, the turn is refused with `no Antigravity account is signed in; open Providers to sign in`. Sign in from **Providers** first.

Binary lookup: `WICK_AGY_BIN` if set, else `<data-root>/agy-acp/1.5.2/agy_acp_server.par`, else `agy` on `PATH`.

## Generic ACP driver

`crates/harness-acp` is the shared ACP driver used by both `pi` and `agy`. It spawns the agent process, runs ACP `initialize` and `session/new` (or resumes an existing ACP Session), sends live `configure_model` and optional `thought_level` changes, auto-approves permission requests, and maps ACP updates to Wick events. The built-in `pi` and `agy` harnesses configure it with their own launch environment and binary.

There is no separate user-configurable generic ACP harness plugin in the current build: the only selectable harness plugins are the three built-ins. So a model id outside Claude, pi's providers and agy reaches agy, not an arbitrary ACP binary.

## Disabling a harness

All three built-ins are listed in **Plugins**. Disabling one stops Wick from starting a Session or turn whose model routes to it; the turn is refused with `model '<model>' requires disabled plugin '<id>'`. Models that route to a different harness still work.

## Binaries and configuration

| Harness | Environment override | Bundled path under `<data-root>` | `PATH` fallback |
| --- | --- | --- | --- |
| Claude | `WICK_CLAUDE_BIN` | `claude/2.1.354/claude` | `claude` |
| pi | `WICK_PI_BIN` | `pi/v0.12.77/pi` | `pi` |
| agy | `WICK_AGY_BIN` | `agy-acp/1.5.2/agy_acp_server.par` | `agy` |

An environment override wins over every other path. Otherwise Wick checks `<data-root>` and the default data root for the bundled path, then falls back to the `PATH` command name. Provider credentials are managed from **Providers** ([Providers and Usage](providers-and-usage.md)); the harness only receives proxy URLs and a per-Session credential environment.
