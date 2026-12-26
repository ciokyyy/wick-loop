# Measurements

Rows are dated records of the harness (`scripts/bench.ts`) against a shipped
default. A commit that changes `Settings::default`, a nudge constant or a
default prompt text names its row here or says `unmeasured`.

| Date | Binary | Experiment | Arms | Verdict | Cost (USD) | Notes |
|---|---|---|---|---|---|---|
| 2026-12-24 | wick 0.0.223 (target/release/wick) | harness selftest only | A1/B stub | selftest: 44 passed | 0.000154 (stub) | No real experiment run; tasks are Wickety Split's (J8), no default changed. Runner proven end-to-end against a stub daemon; bwrap probe passed (checkout hidden, env cleared). |
