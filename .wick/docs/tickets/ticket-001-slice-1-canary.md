---
status: done
starting_point: 147b89a03e7ac5a1423138d2e06eeaca2e1adb7d
check: scripts/check passed cleanly (39s stage sum, canary 1404/5000ms); bun scripts/canary --selftest 36 passed
commit: local only, not pushed
docs: AGENTS.md Check section canary rule (J7/J9)
review: spec + standards re-reviewed after fixes; both approve, no remaining blockers (accepted nits: --cmd/--timeout selftest seam, no signal handler during before-run, vitest cmdline substring fails safe, /proc refusal is Linux-only, check-comments does not scan extensionless scripts)
---

# Ticket 001 slice 1: canary

Design: [ticket-001-design.md](ticket-001-design.md) section "Slice 1: scripts/canary".
Audit: [ticket-001-audit-opus.md](ticket-001-audit-opus.md) section 5.

Build `scripts/canary` (bun): green-before, break one line, red-because-test-failed classification
(compile error and timeout are `invalid`, never caught), restore bytes with a new modification
time, hash-verified, backup outside the repo under `~/.local/state/wick-canary/<checkout-hash>/`,
signal-safe restore, `--recover`, leftover-backup and running-builder refusal, foreign edits never
overwritten. `--selftest` with stub commands covers caught, missed, compile-invalid, timeout-invalid,
SIGTERM restore, SIGKILL leftover + refusal + recover, foreign edit, new mtime.

Checks: canary selftest wired into `scripts/check` (budget 5s), `scripts/check-changed`, and CI next
to wire-diff. AGENTS.md Check section gains the canary rule (J7): one canary per new non-trivial
behaviour, at most three per ticket, line in the submit report, missing/`missed` is a standards
finding not a blocker for two weeks after merge (J9).

Live: one real Rust test caught, one real vitest file caught, one deliberately vacuous test missed.
No daemon behaviour, default or prompt changes.

Pre-existing dirty files, not part of this ticket: `.agents/skills/.usage.jsonl` (modified),
`.wick/docs/specs/ui-polish/`, `.wick/docs/tickets/saved-posts-ideas/`, `.wick/docs/tickets/ticket-001.md` (untracked).
