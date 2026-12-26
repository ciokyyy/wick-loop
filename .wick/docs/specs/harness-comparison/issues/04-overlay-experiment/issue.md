---
status: in-progress
blocked_by: [03]
starting_point: b334bd448aaabc7eeaed71622f00a60f36b2cb6d
review:
check:
commit:
docs: none
tier: mid
---
# 04: Measure the Muse Ember overlay

- Design: /root/projects/emberloop-rs/.wick/docs/tickets/ticket-001-design.md, section "Slice 3: `scripts/bench.ts`", paragraphs "Decision rule" and "Stop point"
- Decisions: ../../decisions.md D5, D6

## Problem
The Muse Ember overlay (`model.muse-ember` and `nudge.model.muse-ember`) is on for the default model and was never measured. After this ticket, one row says whether it helps, harms or shows no difference.

## Acceptance
- [ ] Arms A1 and A2 use the shipped prompts. Arm B switches off only the two overlay prompts, and the recorded prompt hashes prove it.
- [ ] After repeat 1 (24 runs) the stop conditions are checked and the result is written to `build-log.md`. Replaced tasks start a new experiment name; rows are never mixed.
- [ ] The full experiment has 72 rows, or the row says which stop ended it. Priced usage of all experiments together stays at or below $5.
- [ ] A win or loss is confirmed on the 2 held-back tasks (A1 and B, 3 repeats each) before it is reported as such.
- [ ] The longest and the cheapest successful runs are read for cheating, such as looking up the public repository. The finding is recorded.
- [ ] `.wick/docs/measurements.md` has the row: date, wick version, model, arms, numbers, verdict and decision "Sebastian decides". `bun scripts/bench.ts report <results.jsonl>` reproduces the numbers.
- [ ] No file under `crates/prompts` and no `Settings::default` value changes.

## Notes
- Run it as a background unit that survives a lost tool connection. Run nothing heavy beside it: no build, no check and no memory benchmark.
- Provider errors are `error` rows, not failures.
