---
status: open
blocked_by: []
starting_point:
review:
check:
commit:
docs:
---
# 03: decompress schema exposes ignored `full` parameter

## Problem

`crates/proxy/src/wire.rs` (`FROZEN`) advertises `full: boolean` on `decompress` with `"Accepted for parity; phase 1 has one tier"`, while `parse_decompress_call` ignores it.

## Acceptance

- Either implement multi-tier decompression or remove `full` from the `decompress` schema.

## Notes

- Out of scope: not recorded when this ticket was written.
