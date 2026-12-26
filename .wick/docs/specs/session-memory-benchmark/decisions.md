# Session memory benchmark: decisions

Sebastian accepted idea #6 on 2026-12-26 (score 8.3 in `.wick/docs/tickets/saved-posts-ideas/idea-scores-2026-12-26.md`). The design is `/root/projects/emberloop-rs/.wick/docs/tickets/ticket-001-design.md`, section "Slice 4: `bench.ts memory`". These decisions win where they differ.

- D1: Measure Pi, Claude and agy. This replaces "Only Pi" in the design. In one snapshot, one agy Session used about 277 MB (`agy_acp_server`) plus 181 to 204 MB (`localharness_external`), against 34 to 53 MB for `wick mcp`.
- D2: Measure 1, 3 and 5 Sessions, three repeats, median, as PSS. Stop when `MemAvailable` falls below 1.5 GB.
- D3: The run with external MCP servers leaves out `figcraft`. It stays unloaded because of the 4.3 GB case in Ticket 002. The live `mcp.json` still has it enabled, so remove it from the copy, never from the live file.
- D4: Never copy a login that can refresh itself. A refresh in the copy can end the live login. Use the account the way a live Session does, or ask the parent.
- D5: Measure only. No limit, default or harness behaviour changes.
- D6: Commit locally per ticket. Never push, publish, release or restart the live daemon.
