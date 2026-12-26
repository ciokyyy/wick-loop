---
status: in-progress
blocked_by: [02]
starting_point: c047d533ebe0e00365ae9086e642f8498a928668
review:
check:
commit:
docs: none
tier: mid
---
# 03: Ten tasks with a hidden check

- Design: /root/projects/emberloop-rs/.wick/docs/tickets/ticket-001-design.md, section "Slice 3: `scripts/bench.ts`", paragraphs "Files" and "Task set"
- Decisions: ../../decisions.md D3, D4

## Problem
The runner has no tasks, so it can measure nothing. After this ticket, 8 tasks and 2 held-back ones exist outside git in `~/.local/share/wick-bench/`, and each check is proven able to fail.

## Acceptance
- [x] `tasks/` holds 4 small web fixes checked by vitest, 2 repository questions, 1 multi-file fixture edit and 1 long task built to pass 75,000 tokens. `held-back/` holds 2 more.
- [x] `bun scripts/bench.ts verify` passes for all 10: the check fails on the untouched directory and passes with the reference.
- [x] Prompts describe the symptom. No prompt names the commit, the fixed file or the check.
- [x] No task needs a Rust build, a browser, an external MCP server or network beyond the model and the task's own dependency install.
- [x] `build-log.md` lists per task: its name, type, source commit or fixture, time limit and what the check proves.
- [ ] The parent Session has checked the 10 tasks (`submit` with the paths and the `verify` output), and its answer is recorded in this ticket.

## Notes
- The tasks stay outside git, so the reviewers read them at that path.
- Out of scope: paid model runs.
