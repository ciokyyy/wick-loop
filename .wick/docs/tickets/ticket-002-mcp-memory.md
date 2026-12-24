# Ticket 002: MCP tool server balloons to 4.3 GB (fix before Ticket 001)

Incident 2026-12-24 ~17:03 EET: Wick unresponsive, load 22.7, swap full. Culprit: MCP process for goldfish reviewer session ses_a467298b1201 (wa-reaudit-names-safety, perla project, spawned 16:53 by ses_6b5d0d4228d4) at 4,296,780 KB RSS within ~10 min. Session spill/events tiny (80K/188K) — in-process growth.
Command included --project-tools droidpod,effectcraft,figcraft,gridcraft,lightcraft,photocraft,vectorcraft despite figcraft disabled in ~/.config/wick-loop/plugins.json (disabled:["figcraft"], 2026-12-24 13:05).

Sebastian: pause Ticket 001 validation stack, fix this first.

Investigate: reproduce marginal MCP RSS per plugin/tool set; why disabled plugin still spawns; eager asset/model loading vs leak; per-session MCP duplication.
Fix: respect disabled list everywhere; lazy-load craft plugins; cap/guard MCP RSS with kill+report; share/pool read-only catalog where safe.
Verify: 1/3/5 session RSS table before/after, scripts/check pass, mitts-first, no chromium, local commits, DO NOT PUSH.
