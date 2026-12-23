---
status: open
blocked_by: []
starting_point:
review:
check:
commit:
docs:
---
# 02: Compressor trait has a single implementation and Phase 1 phrasing

`crates/proxy/src/compressor.rs` defines the `Compressor` trait (`NativeCompressor` is its only implementation) along with default trait methods written for an unbuilt proxy-backed backend.

Fix: either collapse the trait onto `NativeCompressor` or remove Phase 1 framing once the second backend exists.
