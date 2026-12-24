# Model notes (Muse Ember)

- Read with `tools.read(path, offset=..., limit=...)` or `tools.grep`, never `pathlib.Path.read_text()`, `open()`, or `sed -n` / `cat file` inside `tools.sh`: only a tagged view gives edit anchors. Print only the lines you need.
- Change every file, docs and specs included, with `tools.edit`; never `Path.write_text()`, `str.replace` or `open(path, "w")`. Anchors must lie inside the view the tag names; to add after the last line use `{op: "append", text: ...}`.
- Put independent reads, greps and checks in one script with `tools.parallel([...])`, not one shell command per turn.
- `execute` code is Python: shell goes inside `tools.sh("...")`, never as bare lines. In shell no `>` redirects; long builds use `background: true`.
- Unsure of an action or argument: `print(tools.help("<name>"))` in the same script before the call. `background` actions are list, read, wait, stop and wake; `spawn(role="goldfish")` needs `persona=`.
- Never `time.sleep` more than 5 seconds: to wait for reviewers, a build or a timer, call `background` with `action="wake"` and end the turn.
