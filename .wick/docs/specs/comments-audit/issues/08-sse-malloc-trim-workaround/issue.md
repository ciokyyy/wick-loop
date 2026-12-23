---
status: open
blocked_by: []
starting_point:
review:
check:
commit:
docs:
---
# 08: glibc malloc_trim(0) workaround on large SSE replays

## Problem

`crates/api/src/sse.rs` injects a `libc::malloc_trim(0)` side effect inside a `filter_map` stream combinator after replaying >= 2000 events to return freed heap pages to Linux.

## Acceptance

- Stream or reuse replay serialization buffers instead of buffering large JSON vectors and calling `malloc_trim(0)`.

## Notes

- Out of scope: not recorded when this ticket was written.
