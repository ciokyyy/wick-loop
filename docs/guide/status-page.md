---
title: Status page
description: Read host, process, storage and external-binary telemetry, and filter the monthly token ledger.
sidebar:
  order: 2
---

# Status page

The Status view (`/status`) has a **System** tab for the daemon's machine and a **Tokens** tab for the subscription token ledger.

- **System**: the host line (`vm · Linux · v0.0.187 · up 19d 4h`), CPU, memory and disk rings, a `Processes & runtime` table of the daemon's own workers, the `Data root` bar split into harness homes, sessions, releases and config, and an `External binaries` table with an Installed and Latest version plus `Update available` / `Up to date` badges.
- `Live` polls every 5 seconds. A poll reuses the daemon's 30-second storage cache, so it never re-walks the data root; `Refresh` forces one. `Check updates` is the only call that re-probes binary versions.
- The page paints a skeleton for the first sample and shows a failed read as the message with a `Retry` button. Telemetry failing never hides the `External binaries` card.
- The Tokens tab paints the same kind of skeleton (month bar, four cards, filter row, table rows) while the ledger loads, and a failed read there also carries a `Retry` that reloads the selected month.
- **Tokens**: a month picker, `Total tokens`, `Cache hit`, `Avg latency` and `Top token sink` cards, filters for model, harness, project, latency and call count, a `Group: Model · Harness` selector and `Export CSV`. Each row carries calls, input, output, cached, time per call and total; `What uses the most tokens` lists the sinks behind the total.

Example: open `/status`, press `Refresh`, and the `Data root` bar refills from the cache while the panel stays readable; switch to `Tokens` and filter to one harness to see that model's cache-hit rate.

The storage panel shows `Measuring…` until the first walk finishes, which takes a few seconds on a large data root.
