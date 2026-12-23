---
status: open
blocked_by: []
starting_point:
review:
check:
commit:
docs:
---
# 10: Test-only constructor on production Supervisor

## Problem

`crates/api/src/supervision/mod.rs` exposes `Supervisor::with_retry_backoffs` solely so integration tests can pass `[Duration::ZERO; 2]`.

## Acceptance

- Make `with_retry_backoffs` `#[cfg(test)]` or test backoff scheduling via an explicit clock/delay abstraction.

## Notes

- Out of scope: not recorded when this ticket was written.
