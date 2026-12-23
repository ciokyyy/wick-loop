---
status: open
blocked_by: []
starting_point:
review:
check:
commit:
docs:
---
# 11: Test-only timeout parameter on clone_within

## Problem

`crates/api/src/project_clone.rs` splits `clone_into` -> `clone_within(..., timeout)` solely to inject a shorter test timeout (`CLONE_TIMEOUT`).

## Acceptance

- Scope the test seam cleanly behind `#[cfg(test)]` or a test helper instead of keeping a dual production entry point.

## Notes

- Out of scope: not recorded when this ticket was written.
