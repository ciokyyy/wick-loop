---
status: todo
blocked_by: []
starting_point:
review:
check:
commit:
docs: none
---
# 03: result pending state

- Design: ../design.md, sections "Technical plan" (2. result); decisions D4 (amended)

## What to build
While a spawned or steered child run is outstanding, `result` for that child returns `pending: true`, no reports and a note that the report arrives as a steer. After the run, it returns every report as today. A run that ends without a submit (exhausted fallback ladder, cancel) stops being pending and its queued error report is returned.

## Acceptance criteria
- [ ] Tests in `crates/api/tests/subagents.rs` and `crates/api/tests/supervision.rs`: pending reply (`active`, `pending`, `reports: []`, `note`); reply after submit equals today's shape; reply after an exhausted run returns the error report with `pending` false or absent; `active` semantics unchanged.
- [ ] `crates/prompts/prompts/tool.result.md` says `pending: true` means end the turn; a test in `crates/prompts/src/tests.rs` pins it.
- [ ] `crates/api/AGENTS.md` records the predicate (`submits` guard not yet submitted, or child turn active).
- [ ] `ember-audit` still reads the latest report after a batch notice: the existing supervision tests that read `reports` after delivery pass unchanged.
- [ ] Boundary: `scripts/check` green; `openapi.json` and `web/src/lib/api/schema.d.ts` unchanged.

## Out of scope
- A timestamp filter on old reports (rejected in the design).
- Restart-surviving pending state (accepted risk).
