---
status: open
blocked_by: []
starting_point:
review:
check:
commit:
docs:
---
# 06: Hand-maintained OFFERED_TOOLS list in prompts tests

## Problem

`crates/prompts/src/tests.rs` duplicates `OFFERED_TOOLS` instead of reading `emberloop_core::toolset` directly because `prompts` avoids depending on `tools` or `core`.

## Acceptance

- Move or derive tool-name invariants from `emberloop-core::toolset` so prompt tests cannot drift from the catalogue.

## Notes

- Out of scope: not recorded when this ticket was written.
