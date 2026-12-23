---
status: open
blocked_by: []
starting_point:
review:
check:
commit:
docs:
---
# 04: Unmeasured 3x estimate-vs-billed workaround in NudgeConfig

`crates/proxy/src/nudge.rs` (`MAX_ESTIMATE_HOLD_ROUNDS` under `config.estimate`) holds pressure nudges when only token estimates are available under the assumption that estimates run ~3x billed tokens.

Fix: calibrate estimation against actual billed counts per wire so band checks do not depend on a magic hold counter.
