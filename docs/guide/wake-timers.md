---
title: Wake timers
description: Schedule a zero-process wakeup with background(action="wake") so a Session can end its turn.
sidebar:
  order: 4
---

# Wake timers

Schedule a daemon-managed wakeup for a Session without keeping a foreground sleep loop or background shell alive. A wake timer writes one JSON file in the Session's spill directory, starts no process, and survives a daemon restart.

## Actions

- `wake`: schedule a timer. Takes `after_secs` (`1` to `86400`) and an optional `note` string. Returns a timer id (`bg_t_...`). End your turn after scheduling; when the timer is due, the daemon removes the timer file once and wakes the idle Session with `background <id> timer fired: <note>` (or `background <id> timer fired` when `note` is empty).
- `list`: includes pending timers alongside background commands, showing remaining seconds and the note.
- `stop`: cancels a pending timer by `id` and replies `cancelled timer <id>`.

## Example

```python
print(tools.background(action="wake", after_secs=900, note="Check nightly build status"))
```

End the turn right after that call. While waiting, the Session consumes zero tokens and spawns no shell process; if a steer or subagent report arrives earlier, the Session still wakes normally.
