---
status: open
blocked_by: []
starting_point:
review:
check:
commit:
docs:
---
# 01: Mid-tier subagents die on `error decoding response body`

Status: open (local ticket, not published)

## Problem

Subagent Sessions on the `mid` tier end their turn with
`stream was interrupted: upstream error: error decoding response body` and no report.
The first retro (`~/.local/share/emberloop-rs/retros/20261120T085037Z.md`) saw it as the
Session-level error in 8 of its 20 digests.

## Evidence (event logs, 2026-11-17 09:47 to 2026-11-20 02:31 UTC)

- 70 `error` events with that message in 39 Sessions; 30 of the 39 are subagent Sessions.
- 34 of the 39 Sessions ran `opencode-go/deepseek-v4.1-flash`. Others: `gemini-4-hydrogen` 3,
  `claude/sonnet` 1, `claude/opus` 1. The fault is mostly one provider, not the proxy in general.
- The proxy wraps the reqwest body failure: `crates/proxy/src/server.rs:141`
  (`upstream error: {0}`) and `:3034-3037` (prefix `stream was interrupted`).
- `crates/api/src/subagent_recovery.rs` classifies the message as transient
  (test at `:532-533`), so the ladder retries on the same rung.
- `subagent_tiers.mid` in `~/.local/share/emberloop-rs/settings.json` has one rung
  (`opencode-go/deepseek-v4.1-flash`), so retries can never move to another model.
- Earlier report: mid scout `ses_50b87190003` failed twice; after the retries the turn ended
  `end_turn` with no output and the ladder did not escalate.
  Reviewers `ses_954a4f85927f`, `ses_ecdcbec3633a`, `ses_9402b6ee525a`, `ses_69138d1069a4` died the same way.

## Work

1. Reproduce against the OpenCode Go endpoint with a long streamed answer and find the hop:
   does the upstream close the chunked body early, send a malformed chunk, or does the proxy
   read timeout cut it?
2. After the same-rung retries are spent on a transient error, escalate to the next rung
   instead of ending the turn. A transient error that never clears is hard for that rung.
3. Settings, no code: give `mid` a second rung from another provider so step 2 has somewhere to go.

## Acceptance

- A test in `crates/api` drives a rung that fails transient N+1 times and asserts escalation.
- A subagent whose only rung keeps failing ends with an `error` event the parent sees, never
  a silent `end_turn` with no report.

## Notes

- Out of scope: not recorded when this ticket was written.
