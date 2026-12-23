---
status: open
blocked_by: []
starting_point:
review:
check:
commit:
docs:
---
# 02: Background commands report `exited (code unknown)` after a restart

Status: open (local ticket, not published)

## Problem

A `bash` command started with `background: true` reports `exited (code unknown)` when it
finishes after the Toolbox that started it is gone (daemon update or restart). The model then
cannot tell a passing `scripts/check` from a failing one and reruns it or guesses.
The first retro saw the notice in 3 of its 20 digests; event logs hold the string in 21 Sessions
(that count includes text that only quotes it).

## Cause

By design today (`crates/tools/AGENTS.md:47-53`): a new Toolbox adopts the process group by
pid, start time and boot id, but it is not the parent, so it cannot wait for the exit status.
Every adopted path sets the label without a code:
`crates/tools/src/background.rs:239`, `:287`, `:370`, `:437`, `:513`.

## Fix

Have the spawned shell write its own exit status beside the log, for example run the command as
`( <command> ); echo $? > <id>.exit` inside the same process group. The subshell keeps an `exit`
inside the command from skipping the write. Adopted paths read `<id>.exit`
and report `exited (code N)`. Use `code unknown` only when the file is missing (killed by signal,
machine reboot).

## Acceptance

- Extend the adoption tests (`background.rs:653`, `:685`, `crates/tools/tests/tools.rs:1088`,
  `crates/daemon/tests/runner.rs:910`): an adopted command that exits 3 reports `exited (code 3)`.
- A test where the exit file is missing still reports `exited (code unknown)`.
- Update the `crates/tools/AGENTS.md` paragraph.

## Notes

- Out of scope: not recorded when this ticket was written.
