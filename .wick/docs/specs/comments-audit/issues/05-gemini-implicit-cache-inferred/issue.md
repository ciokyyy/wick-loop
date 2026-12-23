---
status: open
blocked_by: []
starting_point:
review:
check:
commit:
docs:
---
# 05: Gemini implicit caching inclusion in promptTokenCount is unverified

## Problem

`crates/proxy/src/meter.rs` (`input_total`) assumes Gemini `promptTokenCount` includes implicit cached tokens without verifying against provider billing metadata.

## Acceptance

- Verify `cachedContentTokenCount` behavior on Gemini implicit caching responses and encode the verified rule in tests.

## Notes

- Out of scope: not recorded when this ticket was written.
