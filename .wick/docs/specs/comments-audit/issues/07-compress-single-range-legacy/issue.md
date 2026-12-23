---
status: open
blocked_by: []
starting_point:
review:
check:
commit:
docs:
---
# 07: Legacy single-range compress schema compatibility branch

## Problem

`crates/proxy/src/server.rs` (`parse_compress_calls`) accepts both `ranges: [...]` and top-level `{start, end, summary, topic}` with no deprecation boundary or retirement criterion.

## Acceptance

- Log usage of the top-level form and retire it once older prompts/models no longer send it.

## Notes

- Out of scope: not recorded when this ticket was written.
