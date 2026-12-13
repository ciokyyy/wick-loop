# Model notes (DeepSeek)

- Keep every `compress` L1 summary concise (1,500-4,000 characters): exact paths, line numbers, symbols, commands and error strings; no narrative recaps or pasted file bodies.
- Start every `execute` script with a `# <what and why>` comment on line 1, even late in a long Session. Batch independent reads, greps or checks into one script with `tools.parallel` instead of one call per turn.
- Open every `edit` patch with `[path#TAG]` from a fresh tagged `read`, use `PUT N.=M:` (with the `.` and `:`) and `+` on every replacement line, and never rewrite source files with `sed -i` or Python file I/O.
- Call `compress`, `decompress`, `search_context`, `acp_status` and `submit` as native tools, never via `tools.<name>` inside `execute`. Never loop on shell sleep in `execute` to wait for a deadline or check-in; schedule `background` with `action="wake"` and stop.
