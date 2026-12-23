---
status: open
blocked_by: []
starting_point:
review:
check:
commit:
docs:
---
# 01: Silent error swallowing in Claude credential and config sync

## Problem

`crates/harness-claude/src/lib.rs` (`sync_account`, `sync_credentials`, `Syncer::run`) ignores filesystem errors with `let _ =` when seeding `.claude.json` and syncing `.credentials.json` between the Account home and Session config directory.

## Acceptance

- Surface real I/O or permission failures through tracing warnings or `HarnessError` so credential drift does not fail silently.

## Notes

- Out of scope: not recorded when this ticket was written.
