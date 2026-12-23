---
title: Find in a Session
description: Search loaded turns and tool calls with the find window, or walk delivered prompts as a turn navigator.
sidebar:
  order: 4
---

# Find in a Session

Press `⌘F` (`Ctrl+F` on Linux and Windows) to open the find window in the top-right of a Session. The search icon beside the Session header opens it too. `Esc` closes it, and switching Sessions closes it as well.

## Search loaded turns

Type in the field labeled `Find in session — prompts, messages, tools`. It searches every loaded turn: prompts, steers, assistant text, notices, compression rows, errors and tool calls. A tool hit matches the tool name, its target and its readable input, so a code block or shell command matches its own text rather than escaped JSON.

`Enter` and `↓` step forward, `Shift+Enter` and `↑` step back, and clicking a row jumps to that turn. The counter reads `3 / 42 matches`. A jump scrolls the feed to the row and flashes it for a moment.

The window has a **Turns (N)** toggle. With an empty query it lists every delivered prompt and steer as `Prompt 1`, `Prompt 2`, ... for use as a turn navigator. `Enter` steps to the next prompt, `Shift+Enter` to the previous one, and clicking a row jumps to that turn. If no turns are loaded yet it reads `No prompts loaded yet — use Load earlier for older turns.`

Only loaded turns are searched. Press `Load earlier` in the feed to pull the entire preceding turn in one request (`?toTurnStart=true`, capped at `2000` events per request for pathological turns); the find window then searches them too.

## Example

Open a long Session, press `⌘F`, type `worker`, and press `Enter` until the flash lands on the turn you want. Clear the query to walk the prompts instead.
