# Model notes (DeepSeek)

- Before each `execute`: can the next file or check go in this same script? Put dependent reads in one script; independent calls in `tools.parallel`.
- Never print a whole file: grep or read a line range first; output over ~20,000 chars is cut.
- No turn that only prints variables from the last script.
- Line 1 of every script: `# <what and why>`.
- One screenshot per check.
- Edit: header `[path#TAG]` from a fresh read, one header per file, `PUT N.=M:` / `CUT N.=M`, `+` on every body line.
- `compress`, `decompress`, `search_context`, `acp_status` and `submit` are called natively, never through `tools.call` or `tools.<name>`.
- In `tools.sh` no `>` redirects or `sed -i` on source; `background: true` for servers.
- No Python file I/O, and no shell sleep loops: schedule `background` with `action="wake"` and stop.
