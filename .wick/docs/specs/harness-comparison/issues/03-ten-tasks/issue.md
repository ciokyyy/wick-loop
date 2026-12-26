---
status: done
blocked_by: [02]
starting_point: c047d533ebe0e00365ae9086e642f8498a928668
review: pass
check: pass
commit: 0d1554cdf3aa2159817b67dea8b40145ee77a7de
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
- [x] The parent Session has checked the 10 tasks (`submit` with the paths and the `verify` output), and its answer is recorded in this ticket. Six fixes applied and spec-reviewer PASS (2026-12-26); see build-log "Parent six fixes".

## Notes
- The tasks stay outside git, so the reviewers read them at that path.
- Out of scope: paid model runs.

## Parent check (D4), 2026-12-26

5 accepted as-is (web-feed-attachment, web-grill-progress, web-mcp-app-projects, web-panel-back, repo-question-harness after point 5). 6 fixes required before paid runs:

1. web-docs-accept: prompt must give the three exact strings the hidden tests need ("Spec is required.", "Add a spec first" for image upload into a new doc, "Frontmatter is required before accepting."); do not weaken the test.
2. long-rename: reference is a pure text substitution, solvable by one shell command and unlikely to reach 75,000 tokens. Replace with a task where each module must be read, discrepancies worded differently per module (e.g. code contradicting the prose rule above it); check must run code and test behaviour, not grep. Rename the task.
3. repo-question-digest: prompt asks what is checked (name the has-events function, the order, which end kept, fate of a Session with no event lines; say "event lines"). Check function name + order (ascending/oldest/least-recently-updated accepted); drop `truncate` and "prompt" greps; clean reference.
4. shop-tax-threshold: behavioural check (totalWithTax/buildInvoice at 99.99/100/100.01) + light wording check (README/invoice label no longer "over $100"). fixture-lint-heading: hidden good/bad files from task dir, plus deeper-jump and back-up cases.
5. Both repo questions: remove .wick/docs from work dir before agent starts (setup). repo-question-harness: also require `opencode-go` or `openai-codex` in the answer.
6. nudgeSeen in bench.ts counts any steerDelivered; count only the proxy fold nudge trace; add selftest (unrelated steer does not count).

Pilot approved: new long task, arm A1, one run, own experiment name, counts toward $5. Continue full HC04 without asking again only if pilot passes 75,000 tokens in one context, shows the fold nudge, and hits no time/token limit. If it misses size or nudge: adjust and re-pilot, at most 3 pilots, then submit. Parent-check box ticked once the six points are done and spec reviewer passes them.
