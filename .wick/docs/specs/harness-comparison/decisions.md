# Harness comparison: decisions

Sebastian accepted idea #2 on 2026-12-26 (score 7.5 in `.wick/docs/tickets/saved-posts-ideas/idea-scores-2026-12-26.md`). The design is `/root/projects/emberloop-rs/.wick/docs/tickets/ticket-001-design.md`, section "Slice 3: `scripts/bench.ts`". It stays there because the audit cites it. These decisions win where they differ.

- D1: Fix the `wick digest` memory peak first. `wick digest --limit 5` peaked at 4,467 MB because `select()` in `crates/daemon/src/digest.rs` reads the events of every Session before it applies the limit.
- D2: Finish the uncommitted `scripts/bench.ts` and its wiring. Do not rewrite it.
- D3: One Worker does everything, the 10 tasks included. This replaces J8, which kept the tasks from Ember. Both arms are the same model in fresh Sessions, and the sandbox hides the tasks, so a Worker that has read them favours neither arm.
- D4: The parent Session checks the 10 tasks before any paid run. The Worker asks through `submit`.
- D5: The first experiment is the Muse Ember overlay on and off, with arms A1, A2 and B. Priced usage stops at $5 in total, replaced tasks and held-back runs included. Expected cost is about $1.40.
- D6: No shipped default changes. The verdict goes to `.wick/docs/measurements.md`, and Sebastian decides.
- D7: Commit locally per ticket. Never push, publish, release or restart the live daemon.
