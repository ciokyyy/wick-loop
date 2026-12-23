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

`crates/api/src/project_clone.rs` splits `clone_into` -> `clone_within(..., timeout)` solely to inject a shorter test timeout (`CLONE_TIMEOUT`).

Fix: scope the test seam cleanly behind `#[cfg(test)]` or a test helper instead of keeping a dual production entry point.
