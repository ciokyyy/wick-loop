---
status: todo
blocked_by: [03]
starting_point:
review:
check:
commit:
docs: none
---
# 04: steer interrupts sleep-only bash

- Design: ../design.md, sections "Technical plan" (3. steer during bash); decisions D5

## What to build
A foreground `bash` whose command is only `sleep` or `wait` (optionally followed by `; echo ...`) ends within about 1 s once a steer is pending for the Session, and the result says it was interrupted and that the steer arrives with the next turn. Every other command behaves as before.

## Acceptance criteria
- [ ] `GET /api/sessions/{id}/steer/pending` answers `{"pending":N}` from `SteerQueue::pending_len()`; a route test in `crates/api/src/routes.rs` covers 0 and 1; the route has no `#[utoipa::path]`; the 47-path OpenAPI test passes unchanged.
- [ ] `Toolbox::session_url()` and `subagents::get_session` (2 s timeout) exist; a test in `crates/tools/tests/tools.rs` with a fake server: `sleep 30; echo waited` returns `interrupted by a pending steer after` within 5 s when the fake reports 1; the same command with 0 runs until the timeout; `sleep 1 && rg x` and `make` are never classified; a failing GET keeps waiting.
- [ ] No session URL means no ticker (test).
- [ ] `crates/core/AGENTS.md`, `crates/api/AGENTS.md`, `crates/tools/AGENTS.md` name the route and the interrupt.
- [ ] Boundary: `git diff --exit-code -- openapi.json web/src/lib/api/schema.d.ts` is clean after `scripts/check`; `bash_timeout_kills_process_group` and the other bash tests pass unchanged.

## Out of scope
- `sleep 90 && cmd`, `background wait`, `execute` waits (residual risk).
- Refusing sleep through `intercept.rs` (rejected alternative).
