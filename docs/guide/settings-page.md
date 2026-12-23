---
title: Settings page
description: Change model defaults, remote access, compression thresholds, tool keys and subagent ladders on the global Settings page.
sidebar:
  order: 1
---

# Settings page

The global Settings page (`/settings`) holds the defaults the daemon uses for new Sessions and tuning that applies to turns. Open it from the Settings menu, or pick **Preferences** in the tab bar above the page.

The tab bar above the form opens **Preferences**, **Providers**, **Usage**, **Status**, **Prompts** and **Plugins**. Plugin-backed tabs appear only while their plugin is enabled.

## Sections

Preferences is one scrolling form made of these sections, in order:

1. **New sessions**: the default model picker and the Ponytail level (off, lite, full or ultra). The level applies to new Sessions only.
2. **Remote access**: the Base URL used for share links, callbacks, redirects and OAuth logins. It must be a reachable origin, usually `https` and tailnet-only.
3. **Session titles**: a switch to generate titles automatically, the title model picker and how saved provider credentials are used.
4. **Notifications**: only shown when `plugin.push` is enabled. Switch browser push alerts on or off for hidden `Notify` blocks, question floors, and terminal errors (at most once per 10 minutes per Session), or click **Send test** (`Wick` / `Notifications work.`, opens `/`).
5. **Context**: the compression thresholds. Every slider shows its current value on the right.
6. **Tools and proxy**: switches for Billion context, injecting tools and injecting nudges, plus a comma-separated list of protected tools whose results never fold.
7. **Web search and fetching**: save API keys for web search and page readers. The tools read the saved keys on their next call; an empty value removes a key.
8. **Prompts**: shown when the prompts plugin is enabled.
9. **Sub-agents**: ordered model fallback ladders.

## Context controls

- **Pressure band** sets the share of the context window where the model gets a nudge to compress, checked every turn. Preset buttons set it to `60%`, `70%` or `80%`.
- **Emergency band** sets the share of the context window where large tool output gets cut short. Presets are `90%`, `95%` and `98%`.
- **Pressure floor** sets the smallest saving a fold must make. The value is either `auto` or a token count (`N tokens`). Auto picks the value itself.
- **Preserved recent messages** sets how many newest messages never fold. Presets are `2`, `4` and `8`.
- **Tier 2 blocks** and **Tier 3 blocks** set the active-block counts that trigger the higher-tier compression nudges.

The saved values live in `<data-root>/settings.json` as `max_context_limit`, `emergency_threshold_percent`, `min_pressure_benefit_tokens`, `preserve_recent_messages`, `tier2_trigger` and `tier3_trigger`.

## Tool keys

The **Web search and fetching** section has one password field per key:

- **Brave search**: `BRAVE_API_KEY`
- **Exa search**: `EXA_API_KEY`
- **Jina reader**: `JINA_API_KEY`
- **Firecrawl reader**: `FIRECRAWL_API_KEY`
- **Parallel reader**: `PARALLEL_API_KEY`
- **GitHub token (reads)**: `GITHUB_TOKEN`

Each field shows whether its key is set, and saves independently.

## Sub-agent ladders

The Sub-agents section edits ordered fallback ladders for the spec reviewer, standards reviewer and design reviewer, then the presets for the smol, mid and top worker and scout tiers, then the goldfish reviewer ladders. Each reviewer card shows its purpose and the note `The edit tool is unavailable. Shell and other tools remain available; this is not a sandbox.` A ladder lists Rung 1 (Primary), any fallback rungs, a model picker and a reasoning effort. Use **Add fallback** to append a rung and the row buttons to move or remove one. Transient errors retry up to twice before escalating to the next rung.

An empty goldfish ladder uses the matching subagent ladder.

## Saving

The bar at the bottom of the form stays visible while you edit. When the form differs from the daemon's copy it shows an amber dot and `1 unsaved change` or `N unsaved changes`. **Revert** drops local edits and **Save changes** writes them; both stay disabled until something changes. While a save runs, the text gains ` · Saving…`, and a `Settings saved` toast appears when the write finishes.
