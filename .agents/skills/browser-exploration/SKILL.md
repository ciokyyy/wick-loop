---
name: browser-exploration
description: Use when driving or debugging a page in a browser from a Session (screenshots, console errors, network, hydration timing) or when choosing between browser-python, playwright-cli and a browser MCP server.
---

# Browser exploration

## Pick the tool

`execute` is the only route to any browser tool. `browser-python` drives the
browser in-process through the `pyagentbrowser` SDK inside `execute` and is the
default. An MCP server costs nothing
until it is called: `mcpclient.rs` loads `<config root>/mcp.json` and exposes
each tool as `tools.<server>.<tool>(...)`, so its schemas never enter the
model's tool list. Cost is the tool's *output*, plus one `tools.search`/`help`
call to learn its names.

| Tool | Tools | Catalog tokens | Runtime footprint | Debugging | Verdict |
|---|---|---|---|---|---|
| `browser-python` (in `execute`) | Python SDK | 0 (no MCP schemas) | Rust + Chrome | console, errors, network, react tree, vitals, a11y, diff | default |
| `chrome-devtools-mcp --slim` | 3 | ~359 (claim, unverified) | Node + Chrome | navigate, evaluate, screenshot | best small MCP |
| `charlotte` | 7 / 23 / 43 profiles | profiled, published benchmarks | Node + Chrome | console, requests, dev_serve | good profiles, young |
| `caveman-browse` | 4 | 297 (measured) | one Go binary + Chrome | weak | token winner, thin |
| `microsoft/playwright-mcp` | 24 | 3.4k (measured) | Node + Chromium | weak for debugging | avoid, upstream says use its CLI |
| `hangwin/mcp-chrome` | 20+ | large | no bundled browser | network, screenshots | uses your real Chrome |
| `browserbase` MCP | 6 | small | cloud | logs only | zero local RAM, network + cost |

Measured here: 17 Chromium processes, 1432 MB RSS total for one page. The
browser is the RAM cost; the wrapper is noise. Nothing beats Chrome for
debugging, and nothing beats "few tools, compact text" for tokens. Both
requirements point at the same shape: one small tool set over CDP.

## Chrome is already resolved

The tool prelude exports the browser environment for every Session shell:
`AGENT_BROWSER_ENGINE=chrome`, the resolved Chrome path as
`AGENT_BROWSER_EXECUTABLE_PATH`, heap-capped `AGENT_BROWSER_ARGS` (V8 heap at
512 MB), and `AGENT_BROWSER_IDLE_TIMEOUT_MS` (5 minutes). `browser-python`
inherits that environment in `execute`. Do not export `AGENT_BROWSER_*`
variables by hand and do not run the old CLI installer; use the
`browser-python` skill and its `scripts/setup.sh` to install the pinned SDK.
Obscura is opt-in (`AGENT_BROWSER_ENGINE=obscura` in the Project Env tab or
the env file, with the `obscura` binary on `PATH`): about 270 MB against 450
MB, but clicks do not update the page and screenshots have no real layout.
The old browser CLI in bash exits 127 with `use browser-python in execute`;
run browser scripts in `execute` instead.

## The loop

1. `page.open(url)` — opens the page.
2. `diagnostics.errors()` and `diagnostics.console()`. A dev server that is
   still mounting shows up here, not in a screenshot.
3. `page.wait_for_selector(selector)` or `page.wait_for_text(text)` for the
   element that proves hydration finished. Sleeping is guessing.
4. `page.observe(SnapshotSpec(selector=...))` for a scoped accessibility
   snapshot, then act on refs with `snap.one(role=..., name=...).click()` and
   `.fill(value)`. Text, not pixels.
5. `page.capture.screenshot("/tmp/x.png")` last, and only as proof for the
   user. Check the file size; a 0-byte or tiny PNG means a blank page.
6. `browser_agent.close_all()` in `finally` when done, so the Session does not
   leak a browser.

Prefer one `execute` script over many calls. Prefer `page.evaluate(...)` for
one value over dumping a snapshot.

Start every script with the canonical preamble from the `browser-python`
skill (replace `<browser-python skill>` with the skill's folder path):

```python
import os, sys, subprocess
sys.path.insert(0, subprocess.check_output(
    ["bash", "<browser-python skill>/scripts/setup.sh"], text=True).strip())
os.environ.pop("NO_PROXY", None)
os.environ.pop("no_proxy", None)
os.environ.pop("AGENT_BROWSER_PROXY_BYPASS", None)
import agentbrowser.agent as browser_agent
from agentbrowser import SnapshotSpec

try:
    b = browser_agent.create(name="work")
    b.page.open("http://127.0.0.1:3000/")
    print(b.diagnostics.errors())
    print(b.diagnostics.console())
    b.page.wait_for_selector("main")
    b.page.wait_for_text("Ready")
    snapshot = b.page.observe(SnapshotSpec(selector="main"))
    print(snapshot.text[:1500])
    snapshot.one(role="button", name="Save").click()
    snapshot.one(role="textbox", name="Name").fill("demo")
    print(b.page.evaluate("performance.memory.usedJSHeapSize"))
    b.page.capture.screenshot("/tmp/session-page.png")
finally:
    browser_agent.close_all()
```

## Cap the browser before it eats the machine

A page with a reactive loop (Svelte `$effect` reading state it writes, Vue
watcher ping-pong, React `setState` in render) grows the V8 heap until the box
swaps. The heap cap is already exported: `--max-old-space-size=512` per
renderer. Add a cgroup around the whole browser tree when the machine must
survive: children inherit it, and the kernel kills at the limit instead of at
6 GB.

Create the leaf `/sys/fs/cgroup/elchrome`, set `memory.max` and
`memory.swap.max`, and write the Python pid to
`/sys/fs/cgroup/elchrome/cgroup.procs` before `browser_agent.create`.
Python memory counts toward `memory.max` and `memory.peak`, so the cap must
sit above the Python baseline. Read `memory.peak` after the run to see what
it really used (example.com peaks at 284 MB). `memory.events` reports
`oom_kill 1` when the cap fired.

```python
import os
import agentbrowser.agent as browser_agent  # after the setup preamble above

C = "/sys/fs/cgroup/elchrome"
os.makedirs(C, exist_ok=True)
with open(f"{C}/memory.max", "w") as f:
    f.write("1G")
with open(f"{C}/memory.swap.max", "w") as f:
    f.write("0")
with open(f"{C}/cgroup.procs", "w") as f:
    f.write(str(os.getpid()))
try:
    b = browser_agent.create(name="work")
    b.page.open("<url>")
finally:
    browser_agent.close_all()
    with open("/sys/fs/cgroup/cgroup.procs", "w") as f:
        f.write(str(os.getpid()))
    with open(f"{C}/memory.peak") as f:
        print(f.read().strip())
    with open(f"{C}/cgroup.kill", "w") as f:
        f.write("1")
```

`cgroup.kill` kills every process in the leaf, so after
`browser_agent.close_all()` write the Python pid back to the parent
`/sys/fs/cgroup/cgroup.procs` before writing `1` to `cgroup.kill` (or kill
only Chrome descendants) so the execute process survives.
Always end with `browser_agent.close_all()` in `finally`. Because the SDK runs
in-process, the env idle timeout does not apply. `execute` timing out kills
Python before `finally`: leaked browsers are how one machine reached 6 GB, so a
`pgrep` check for leftover Chrome processes remains useful. If a cgroup is
wedged, `printf 1 > /sys/fs/cgroup/elchrome/cgroup.kill` clears it.

Detect the loop before the cap fires: `diagnostics.console()` repeating the
same message, or `page.evaluate("performance.memory.usedJSHeapSize")` climbing
between two calls. Page heap over ~300 MB on a dev page is the loop, not the
app.
