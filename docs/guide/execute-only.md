---
title: Execute-only mode
description: Every Session advertises one workspace tool, execute, with typed tools.* wrappers and a shared 16 KiB output spill.
sidebar:
  order: 1
---

# Execute-only mode

Every Session role, including Goldfish, advertises one workspace tool, `execute`. Every other tool (`read`, `edit`, `bash`, `grep` and the rest) stays callable inside a script as `tools.<name>(...)`. A Subagent (Worker, Scout, Reviewer or Goldfish) also keeps `submit`, because it ends its turn with it.

Execute-only is permanent; there is no per-Project toggle.

## What the model sees

- One workspace tool, `execute`. Its description ends with a list of `tools.<signature> -> <returns>` stubs. Native proxy tools (`compress`, `decompress`, `search_context`, `acp_status`) and `submit` (when declared) stay direct calls, never `tools.<name>`.
- `tools.help('edit')` prints one tool's full description. A Prompt Store override applies to new Sessions and stays pinned for the Session's life. `tools.search('file')` finds tools by word.
- The shared policy text still names tools like `read` and `edit`; the `execute` description tells the model to call them as `tools.<name>(...)`.

## Example

```python
view = tools.read('src/main.rs')
print(view.path, view.total_lines, view.tag)
view.edit([(3, 3, 'fn main() {}')])   # also: tools.edit(path=view.path, tag=view.tag, ops=[...])
job = tools.bash('cargo build', background=True)
print(job.bg_id)
print(tools.sh('git status --short', raw=True))
```

## Fix a failed script

Each `execute` call is saved as a file, and the reply ends with `[saved exec #N]`. Inside a script, `tools.exec_path(N)` returns that file's path. Fix it with `tools.edit`, then run it again with `tools.run(path)`. `tools.run` runs any `.py` file, so shared helper scripts work too.


## Typed Python results

Every `tools.<name>(...)` call returns a typed wrapper whose structured fields come from the bridge's `ToolOutput.data`; `str(result)` renders the model-facing text.

- `tools.read` returns `FileView`, a `str` subclass with `.kind`, `.path`, `.tag`, `.content`, `.lines`, `.offset`, `.end_line`, `.total_lines`, `.truncated`, `.plain`, `.entries`, `.mime` and `.edit(ops)`. Plain and non-file views have no tag and cannot be edited; a file view's `.edit(ops)` uses its path and tag and updates `.tag` after a successful patch.
- `tools.bash` returns `BashResult`, a `dict` subclass with `.code` (`-1` on timeout or signal), `.ok`, `.timed_out`, `.signal`, `.stdout`, `.stderr`, `.stdout_truncated`, `.stderr_truncated`, `.bg_id`, `.output` (stdout followed by stderr) and `.check(allow_truncated=False)`. `check` raises `tools.ToolError` on a non-zero exit or truncated stdout unless `allow_truncated=True`. `stdout` and `stderr` are separate pipes; both drain past the 1 MiB cap so the child does not receive `SIGPIPE`. `raw=True` skips `rtk` rewriting while keeping `rg` rewriting and routing.
- `tools.grep` returns `GrepResult`, a `list` subclass with `.matches` (the items), `.files`, `.tags` and `.truncated`. `tools.find` returns `FindResult`, a `list` subclass with `.hits`, `.paths`, `.mode` and `.graph`. `tools.websearch` returns `WebSearchResult`, a `list` subclass with `.items` and `.provider`. `tools.skill_search` returns `SkillSearchResult`, a `list` subclass with `.matches`. Each wrapper's `str()` gives its rendered text.
- `tools.edit`, `tools.write` and `tools.background` return `EditResult`, `WriteResult` and `BackgroundResult`, `dict` wrappers with attribute access and `str()` rendered text. `tools.skill_search`, `tools.spawn`, `tools.steer`, `tools.stop` and `tools.result` are also first-class functions on `tools`.
- `tools.sh(cmd, timeout=None, raw=False, allow_truncated=False)` runs one shell command through `tools.bash`, returns its stdout text and raises `tools.ToolError` on a non-zero exit or truncated stdout unless `allow_truncated=True`.

### Structured edits

`tools.edit` accepts the hashline DSL (`input=...`), keyword form `tools.edit(path=..., tag=..., ops=...)`, or atomic multi-file `tools.edit(edits=[{'path': ..., 'tag': ..., 'ops': ...}, ...])`. `FileView.edit(ops)` uses the view's path and tag. Ops render to the same hashline DSL and keep its validation, anchor rules and stale-tag checks:

- Dicts: `{'op': 'put', 'start': 3, 'end': 4, 'text': '...'}`, `{'op': 'cut', 'start': 3, 'end': 4}`, `{'op': 'insert_before', 'line': 3, 'text': '...'}`, `{'op': 'insert_after', 'line': 3, 'text': '...'}`, `{'op': 'append', 'text': '...'}`.
- Tuples: `(line, text)` or `(start, end, text)`, and `(line, None)` or `(start, end, None)` cuts the range.

### Bounded fan-out

`tools.map(fn, items, max_workers=4, strict=True)` calls `fn(item)` over a `ThreadPoolExecutor`; `tools.parallel(calls, max_workers=4, strict=False)` accepts `(name, kwargs)` tuples or zero-arg callables. Both cap workers at 16. `tools.parallel` returns `ToolError` objects in place unless `strict=True`; `tools.map` raises the first failure unless `strict=False`. Both set a write guard that refuses `edit` and `write` while parallel, while `bash` remains allowed for independent checks.

## Output cap and spill

`execute` caps combined stdout and stderr at 16 KiB (`ToolConfig::max_execute_output_bytes`). When output exceeds the cap, the full body is written to `<session_dir>/exec/<exec_id>.out`, capped at 8 MiB with a truncation marker. The reply returns a UTF-8-safe head plus tail preview including `[vars: ...]`, RSS and exit-status footers strictly within 16 KiB, preserves stderr/exception tails with up to half the body budget, and includes a notice with the total byte count, the spill path and a `tools.read(path, offset=..., limit=...)` call to read it. Output at or below the cap writes no `.out` file and passes through unchanged. Spill files live in the Session directory and are not stored in the Session archive.

## Migration for saved scripts

Scripts kept with `tools.save` survive upgrades, but returned wrappers changed string-only assumptions:

- `FileView` subclasses `str`, so existing string operations on `tools.read` still work; structured attributes and `.edit(ops)` are additive.
- `BashResult`, `EditResult`, `WriteResult` and `BackgroundResult` subclass `dict`. Indexing and `str(result)` work, but `'text' in result` checks dictionary keys rather than a substring; use `str(result)` for old text checks and `.stdout`/`.stderr`/`.ok` for bash data. Prefer `.check()` over matching the rendered string.
- `GrepResult`, `FindResult`, `WebSearchResult` and `SkillSearchResult` subclass `list`. Iteration, indexing and `len()` still work, but `.splitlines()`, slicing as text or concatenating with `str` fails; use `str(result)` for rendered text or read `.matches`, `.hits` and `.items` for structured entries.
- `tools.edit(input=...)` and `tools.parallel` tuple calls keep working; add keyword structured edits and callable `tools.map`/`tools.parallel` where needed.

## Goldfish

Goldfish advertises `execute` and direct `submit`. Its scripts can read the Project root, skill roots and its own Session directory (including spilled `<session_dir>/exec/<exec_id>.out` files), and write only its worker directory. Subprocesses, network access and denied bridge tools (`bash`, `edit`, `write`, `background`, `spawn`, `skill_search`, `store`, `save`, `delete`) are refused. Linux enforces this with Landlock plus a Python audit hook; on platforms without Landlock, the audit hook remains the boundary for network and tool refusals.

## Errors

A failed script prints one line per frame, then the exception, and nothing else:

```
exec #430 line 3: helper()
exec #430 line 2 in helper: tools.read('nope.txt')
ToolError: nope.txt: No such file or directory
```

`exec #N` is the saved file, so `tools.exec_path(N)` opens it. Launcher and bridge frames, the `Traceback` header, `~~~^^^` marks and exception chains are left out. A syntax error keeps one caret line. A background script prints the same text. In the web UI a failed `execute` row shows the last frame and the exception line in a red card.

`tools.help('edit')` prints the full description of a built-in tool, including the `edit` patch syntax, using the Session's pinned Prompt Store override when one exists.
## What the feed shows

The tool description asks the model to start each script with a `# ` comment line saying what it does. The web UI shows that line as the title. While a turn runs, the feed shows one live line: the intent, the latest call and the elapsed time. When the turn ends, the calls fold into one line such as `Worked for 1m 12s · 2 scripts · 4 calls · +2 −1`. Click it to see every call. The answer and the diff counts stay outside the fold.

## Memory

The Python REPL keeps every variable until you delete it or pass `reset=true`. An image read inside a script leaves only a short marker in Python, so images cost nothing there. A large text file does cost its size. The `[vars: ...]` footer shows a string or bytes value of 1 MB or more in megabytes, such as `big:str(200MB)`. A footer `[repl rss: N MiB; pass reset=true to clear]` appears above 512 MiB.
