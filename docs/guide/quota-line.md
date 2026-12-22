---
title: Quota line
description: Read subscription quota windows in the Session header pill or the compact phone Session menu row.
sidebar:
  order: 7
---

# Quota line

A thin pill under a Session's header and a compact row in the phone Session menu show how much of the model's subscription quota is used.

- It appears for Claude, Antigravity and ChatGPT (Codex) models. API-key models show nothing.
- The header pill shows the 5-hour window: `5-hour 42% [bar] resets in 2h 10m`. Click it to open a popover with every quota window, its meter and reset time.
- On phones, open the Session menu (right panel) to see the compact row above Session pages. Tap it to expand or collapse every window with reset times.
- Both views share one 60-second poll per provider, through the daemon's usage cache.
- The last known windows stay visible during a working turn and when a refresh fails; the next poll retries. When the provider has no quota, or the Usage plugin is disabled, the line hides.

Example: open a Claude Session and let a turn run; the header pill keeps `5-hour 42%` while the turn is working. On a phone, open the Session menu and tap the quota row to see Weekly and its reset time.
