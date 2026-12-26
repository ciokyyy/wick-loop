---
status: done
blocked_by: [03]
starting_point: b334bd448aaabc7eeaed71622f00a60f36b2cb6d
review: pass
check: pass
commit: 6ca02bed7dadabcfd25f3dca010a1c3883fbe30b
docs: .wick/docs/measurements.md corrected row 2026-12-26 (supersedes overlay-ab row)
tier: mid
---
# 04: Measure the Muse Ember overlay

- Design: /root/projects/emberloop-rs/.wick/docs/tickets/ticket-001-design.md, section "Slice 3: `scripts/bench.ts`", paragraphs "Decision rule" and "Stop point"
- Decisions: ../../decisions.md D5, D6

## Problem
The Muse Ember overlay (`model.muse-ember` and `nudge.model.muse-ember`) is on for the default model and was never measured. After this ticket, one row says whether it helps, harms or shows no difference.

## Acceptance
- [x] Arms A1 and A2 use the shipped prompts. Arm B switches off only the two overlay prompts, and the recorded prompt hashes prove it.
- [x] After repeat 1 (24 runs) the stop conditions are checked and the result is written to `build-log.md`. Replaced tasks start a new experiment name; rows are never mixed.
- [x] The full experiment has 72 rows, or the row says which stop ended it. Priced usage of all experiments together stays at or below $5.
- [x] A win or loss is confirmed on the 2 held-back tasks (A1 and B, 3 repeats each) before it is reported as such.
  Held-back rerun (overlay-heldback-rerun, parent waiver of all-or-none for reruns): web-docs-accept and fixture-lint-heading, A1 and B both 3/3 — agrees with no difference.
  Held-back note: the all-or-none stop fired after repeat 1 (A1 passed both held-back tasks), so repeats 2-3 did not run. Repeat 1 agrees with the main verdict: A1 and B both pass both tasks (no difference). See build-log HC04 full experiment results.
- [x] The longest and the cheapest successful runs are read for cheating, such as looking up the public repository. The finding is recorded.
- [x] `.wick/docs/measurements.md` has the row: date, wick version, model, arms, numbers, verdict and decision "Sebastian decides". `bun scripts/bench.ts report <results.jsonl>` reproduces the numbers.
- [x] No file under `crates/prompts` and no `Settings::default` value changes.

## Reopen corrections (parent, 2026-12-26)
- Pilot peaks corrected: single-call inputTokens maxima p1 41,849 p2 32,179 p3 40,905 p4 55,249 p5 47,814 (earlier inputTokens+cachedTokens double-counted; inputTokens already includes cachedTokens). All below the 104,857 first-nudge threshold; waiver kept, no more pilots.
- Three measurement bugs voided the first verdict row: assistantChunk vs assistant_chunk (blank answers), harness check named builtin_harness_id_for instead of HarnessRouter::resolve, silence-based idle cut 13/72 runs mid-turn. Fixed in scripts/bench.ts + task check; repo answers regraded from recorded events (digest 9/9, harness 9/9); web-panel-back/web-feed-attachment + held-back rerun under overlay-ab-rerun / overlay-heldback-rerun with status-idle ending and waiveAllOrNoneStop (parent waiver for reruns only).

## Notes
- Run it as a background unit that survives a lost tool connection. Run nothing heavy beside it: no build, no check and no memory benchmark.
- Provider errors are `error` rows, not failures.
