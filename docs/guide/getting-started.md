---
title: Getting started
description: Build Wick from source, start the local daemon, connect a provider, and run it safely.
sidebar:
  order: 2
---

# Getting started

Wick is a local daemon with an embedded web UI. It runs Sessions through an agent harness and sends every model request through one local proxy. This page builds it from source, starts it, checks it, and connects a model provider.

## Prerequisites

- Rust stable and `cargo`
- Bun 1.x (the `web/` workspace uses Bun only)
- `git`
- Python 3 (the `execute` bridge runs on it)
- At least one agent binary (`agy`, `pi` or `claude`) on `PATH`, or set `WICK_AGY_BIN`, `WICK_PI_BIN` or `WICK_CLAUDE_BIN` to its path

Optional: `rg` and `rtk` improve `bash` output, and the `figcraft` CLI enables its MCP tools.

## Build and start

```bash
git clone https://github.com/ciokyyy/wick-loop.git
cd wick-loop
(cd web && bun install --frozen-lockfile && bun run build)
cargo build --release -p wick
./target/release/wick
```

Build the web UI first: the release binary embeds `web/build` at compile time with `rust-embed`. If you change `web/`, rebuild it and rebuild the binary. A directory passed with `--web-dir` (or `<exe dir>/web`) is served instead of the embedded copy.

The daemon binds `127.0.0.1:3000`. Open <http://127.0.0.1:3000>, or check that it is up:

```bash
curl http://127.0.0.1:3000/health
```

It prints `ok`. The first start creates `~/.local/share/wick-loop` for data and `~/.config/wick-loop` for configuration unless you pass `--data-root` or `--config-root`.

## Connect a provider

Open **Settings** and choose **Providers** (or go to `/providers`). Save an API key with **Save key**, or use **Add account** for browser sign-in where the provider offers it. The provider list shows which providers are connected and lets you refresh the available models.

[Harnesses](harnesses.md) explains which harness handles a model id. [Providers and Usage](providers-and-usage.md) covers usage limits and keys.

## Run on a network address

Wick has no authentication and binds loopback by default. A non-loopback `--host` is refused unless you also pass `--allow-remote`. Anyone who can reach the port can drive your Projects and spend the provider accounts connected to Wick. Only bind a network address behind an authenticating reverse proxy.

```bash
./target/release/wick --host 0.0.0.0 --allow-remote --base-url https://wick.example.com
```

Set `--base-url` (or `WICK_BASE_URL`) to the address a browser reaches the daemon at, for links and remote MCP OAuth callbacks. The same value can be stored from **Settings -> Remote access** as **Base URL**.

## Daemon flags

| Flag | Default | Meaning |
| --- | --- | --- |
| `--port` | `3000` | HTTP and SSE listening port |
| `--host` | `127.0.0.1` | Bind address; non-loopback needs `--allow-remote` |
| `--allow-remote` | off | Allow binding a non-loopback `--host` |
| `--base-url` | none (`WICK_BASE_URL`) | Origin a browser reaches the daemon at |
| `--web-dir` | embedded UI (`WICK_WEB_DIR`) | Serve the web UI from disk instead |
| `--data-root` | `~/.local/share/wick-loop` | Projects, Sessions, `settings.json`, models, releases |
| `--config-root` | `~/.config/wick-loop` | Provider keys, `tool-keys.json`, `mcp.json`, runtime `env`, prompts |
| `--upstream` | none | Upstream HTTP proxy for outbound provider requests |
| `--idle-timeout-minutes` | harness default | Close idle harness processes; the next prompt resumes the Session |

## Subcommands

```bash
wick mcp --root <PROJECT_DIR> --spill <SPILL_DIR> [--global-skills <DIR>]
wick digest [--since <UNIX_MS>] [--limit <N>] [--session <ID>] [--out <DIR>]
wick update --check
wick update
wick update --rollback
```

`wick mcp` serves one Session's workspace tools over MCP stdio. `wick digest` writes LLM-free Session and skill facts for the retro workflow; its index leads with a Totals section (token split, model time, cost at each Session's current model from the catalogue snapshot, breakdown shares, per-tool calls, never-called tools). `wick update` installs the newest release under `<data-root>/releases/<version>` and switches the `current` symlink; `--check` only reports the available version, and `--rollback` points `current` at the release before it.

## Next steps

- [Harnesses](harnesses.md): which harness runs a model, and where it finds its binary.
- [Project page](project-page.md): create a Project, open its rules, skills and MCP tools.
- [Context compression](context-compression.md): how long Sessions fold their history instead of overflowing.
