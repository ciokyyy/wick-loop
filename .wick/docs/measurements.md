# Measurements

Rows are dated records of the harness (`scripts/bench.ts`) against a shipped
default. A commit that changes `Settings::default`, a nudge constant or a
default prompt text names its row here or says `unmeasured`.

| Date | Binary | Experiment | Arms | Verdict | Cost (USD) | Notes |
|---|---|---|---|---|---|---|
| 2026-12-24 | wick 0.0.223 (target/release/wick) | harness selftest only | A1/B stub | selftest: 44 passed | 0.000154 (stub) | No real experiment run; tasks are Wickety Split's (J8), no default changed. Runner proven end-to-end against a stub daemon; bwrap probe passed (checkout hidden, env cleared). |
| 2026-12-26 | wick 0.0.40 (target/release/wick) | session memory, bench.ts memory | pi, no external MCP | median PSS 1/3/5 Sessions: 133.8 / 251.8 / 341.7 MB; slope 52.0 MB per added Session | model calls only (one-word prompts, x3 repeats) | At 5 Sessions: daemon 101.7, harness 172.6, wick mcp 36.1, python 29.9 MB. keys.json unchanged. |
| 2026-12-26 | wick 0.0.40 (target/release/wick) | session memory, bench.ts memory --mcp | pi, live MCP set minus figcraft | 121.8 / 385.0 / 475.1 MB; slope 88.3 MB per added Session | model calls only (x1) | External MCP servers add ~36 MB per added Session (114.3 MB at 3 Sessions). |
| 2026-12-26 | wick 0.0.40 (target/release/wick) | session memory, bench.ts memory | claude, no external MCP | 199.3 / 268.7 / 334.0 MB; slope 33.7 MB per added Session | model calls only (x3) | Claude harness dominates (138.4 MB at 1 Session). .credentials.json and oauth-token unchanged. |
| 2026-12-26 | wick 0.0.40 (target/release/wick) | session memory, bench.ts memory --mcp | claude, live MCP set minus figcraft | 213.8 / 291.0 / 362.5 MB; slope 37.2 MB per added Session | model calls only (x1) | No external servers spawned under claude strict MCP config (external 0.0). Credentials unchanged. |
| 2026-12-26 | wick 0.0.40 (target/release/wick) | session memory, bench.ts memory | agy, no external MCP | 486.2 / 927.9 / 1369.9 MB; slope 220.9 MB per added Session | model calls only (x3) | Agy harness process is the largest cost in this benchmark (424.1 MB at 1 Session). acp_token.json content hash unchanged; mtime advanced (same content rewritten). |
| 2026-12-26 | wick 0.0.40 (target/release/wick) | session memory, bench.ts memory --mcp | agy, live MCP set minus figcraft | 488.1 / 930.2 / 1369.2 MB; slope 220.3 MB per added Session | model calls only (x1) | No external servers spawned (external 0.0). Token hash unchanged, mtime advanced. |

Largest cost per added Session, by harness: pi — the pi harness process (~31 MB per Session from the pi harness process, ~21 MB more from daemon/wick-mcp/python; external MCP servers add ~36 MB more per Session when configured). claude — the claude harness process (138 MB for the first Session, ~34 MB slope after). agy — the agy harness process by a wide margin (424 MB for the first Session, 221 MB per added Session). The daemon itself is nearly flat in all three (~45-105 MB total).
