---
status: done
starting_point: 971b9ed8a0354629b0059214f351c47b1e795aa0
check: pass (scripts/check; bench selftest 44 passed)
commit: 3f506055544cd1470732682abcaaf359e4ea5a79
docs:
review: pass
---

# Ticket 001 slice 3: task runner (`scripts/bench.ts`)

Done in harness-comparison ticket 02: [02-task-runner/issue.md](../specs/harness-comparison/issues/02-task-runner/issue.md).
Design: [ticket-001-design.md](ticket-001-design.md) section "Slice 3: task runner".
Audit: [ticket-001-audit-opus.md](ticket-001-audit-opus.md). Slices 1-2 done:
`b09cbb3` (canary), `88f91d6` + `971b9ed` (digest).

`scripts/bench.ts` with `verify`, `run`, `report`, `--selftest`. One copied `wick`
binary per run inside `bwrap` (read-only `/`, empty `/root` + `/tmp`, read-only
`~/.bun`, skills and `pi` binds, run dir read-write, environment cleared), per-arm
`data/` + `config/` roots via the HTTP API, idle = all Sessions quiet 20 s (subtracted
from wall), limits = task `minutes` and 10M input tokens, rows appended to
`runs/<experiment>/results.jsonl` (resume skips existing rows), the fixed decision
rule (better/worse over 6 baseline vs 3 B values, success guard, win/loss/no-difference,
no-success repeat = highest value), prompt-hash guard (A vs B may differ only in
`model.muse-ember` / `nudge.model.muse-ember`), stop-after-repeat-1 checks and the
$5 priced stop. Wiring: `scripts/check` + budget, `check-changed`, CI step,
`AGENTS.md` measurements rule, `.wick/docs/measurements.md` header + first row.

No experiment run and no default change in this slice: the 8 tasks + 2 held-back are
Wickety Split's (J8, outside git at `~/.local/share/wick-bench/`). Runner is proven
against a stub daemon, its own fixture tasks and a live `bwrap` probe.
