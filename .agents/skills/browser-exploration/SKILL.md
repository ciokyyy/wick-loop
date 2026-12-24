---
name: browser-exploration
description: Use when driving or debugging a page in a browser from a Session (screenshots, console errors, network, hydration timing), when choosing an engine/tool (browser routing by need, pyagentbrowser/browser-python, playwright-cli, a browser MCP server, Obscura vs Chromium), or when cleaning up browser processes so none leak. Mandatory routing, hard caps, and cleanup contract live here.
---

# Browser exploration

## MANDATORY: route by need first, clean up last

2026-12-24 VPS melt: 22 `chrome-headless` processes, load 54, UI unusable —
leaked and parallel Chromium instances, not one careful browser. Measured
here: one Chromium page is 17 processes and 1432 MB RSS; Obscura is about
270 MB against about 450 MB for Chrome. Trust these local measurements over
web claims. The rules below are part of the task, not advice: a task that
routes wrong or leaves a browser running is not done.

Before `browser_agent.create`, classify the need, pick the lightest
sufficient tier, and state the route in the script (comment or first
`print`). Engine selection is the env trio at `create()` time — the exact
per-task obscura↔chrome switch (snapshot, close, set, verify, restore) is
`Switching engine for one task` below; `AGENT_BROWSER_IDLE_TIMEOUT_MS` is
never part of a switch (see Hard caps).

| Need | Engine — mandatory | Notes |
|---|---|---|
| Text/DOM extraction, research reading, form inspection | Lightest engine available (Obscura/Lightpanda-class) — no Chromium | Form *inspection* means reading fields, labels and state. Submitting or filling a sensitive form is the sensitive row below. |
| Screenshots of own/local UI | Lightweight render engine acceptable | Proves the page rendered; Obscura screenshots have no real layout (measured). Chromium only for pixel-truth or visual regression, with a one-line justification printed before launching |
| SENSITIVE DATA: logged-in sessions, credentials, personal/financial data, anti-bot/stealth needs | Real Chromium (Cloak-class where stealth is needed) — mandatory | Accuracy over RAM. Never route sensitive work to a lightweight or unknown engine, whatever the saving |
| Debugging console, network, hydration | Chromium | Nothing beats Chrome here (measured). Lightweight engines hide exactly these signals |

`Justification:` line for a Chromium screenshot launch, printed before
`create`: `Browser justification: pixel-truth visual regression against <baseline>`.
A layout claim about Obscura output is a pixel-truth claim, so it takes
Chromium or it is not made. Interaction that must update the page (clicks,
fills, tab switches) is a trial on a lightweight engine, not a guarantee:
Obscura clicks do not update the page (measured), so a no-op click is an
escalation trigger below, not a reason to loop. "Lightest available" means
an engine actually installed and opted in on this machine
(`AGENT_BROWSER_ENGINE` set, binary on `PATH`); if none is available, say
so and use the next tier with that stated — do not install a new browser
mid-task to chase a tier.

### Hard caps

1. Max **1 browser instance per Session**: one `browser_agent.create(name="work")`,
   reused across `execute` calls via `browser_agent.get("work")`. No second
   instance for a parallel subtask, a retry, or a second page-load check.
2. Tab-per-task: open the page/tab for the task slice, close it (tab/page
   close) when that slice is done. Tabs do not accumulate across slices.
3. Reuse the single instance (cap 1); never spawn a browser per step.
4. Do not override `AGENT_BROWSER_ARGS` beyond the switch below: the
   `--max-old-space-size=512` heap cap it exports is already set. Never raise
   the heap value in a script or env edit. The one allowed changes are the
   scoped switch restoring exactly the prelude value (chrome) or removing it
   for obscura (which rejects Chrome args), each restored in `finally`.
5. Respect the idle timeout (5 minutes, `AGENT_BROWSER_IDLE_TIMEOUT_MS`):
   never disable it, set it to 0, or set it infinite. The in-process SDK
   does not apply it (see below) — that is why the cleanup contract exists,
   not a reason to turn it off for the engines that do.

### Cleanup contract (definition of done)

1. In `finally`: close the tabs/pages/contexts you opened, then
   `browser_agent.close_all()`.
2. Verify no orphan remains:
   `pgrep -a -f 'chrome-headless-shell|obscura' || echo "no browser processes"`.
   For heavy browser work, count before the first launch and after cleanup
   (`pgrep -c -f chrome-headless-shell || echo 0`) and report both numbers.
3. Kill leftovers **you spawned** only (your `elchrome` cgroup, your execute
   process tree, or started during your task): `pkill -f chrome-headless-shell`
   only when every match is yours. This VPS is shared — never kill another
   Session's browser; an orphan you did not spawn is reported (pid +
   command line), not killed.
4. An `execute` timeout or `SIGKILL` kills Python before `finally` runs, so
   verification still runs afterwards. A timeout is not an excuse for a leak.

Do not report the browser part of a task done until the check shows zero
processes you spawned, or the specific pids you could not kill are reported
as the blocker.

### Escalation (one tier, stated reason, no brute force)

Engine failure means: clicks/fills no-op (state or `aria-selected`
unchanged), layout wrong for the claim being made, or a bot wall/stealth
challenge. On engine failure, escalate exactly one tier — lightweight →
Chromium headless shell → Cloak-class Chromium (last tier only for the
sensitive/stealth row) — printing the reason before relaunching:
`Escalating <from> -> <to>: <observed failure>`. Never silently retry-loop
the same engine: one retry is allowed only for a named script-side cause
(wrong selector, page not yet hydrated) with the fix stated; an engine
failure escalates. Never spawn parallel browsers to brute-force a page.
Sensitivity is classified before launch, not discovered by escalation:
if a need touches sensitive data, it starts at Chromium and never tries a
lightweight tier first.

### Switching engine for one task (obscura ↔ chrome)

How selection actually works (ADR 0055, `crates/tools/src/browser.rs` prelude,
pyagentbrowser 0.43.0.2 as used by `browser-python`):

- The prelude exports a *coherent pair* per shell, all with `:=` so an env-file
  value wins: default `AGENT_BROWSER_ENGINE=chrome` with the resolved Chrome path
  (Playwright `chromium_headless_shell-*` first, then `chromium-*`, then the
  `~/.agent-browser` cache, then system Chrome) and
  `AGENT_BROWSER_ARGS=--js-flags=--max-old-space-size=512 --disable-dev-shm-usage`;
  or, when the env file sets `AGENT_BROWSER_ENGINE=obscura` and `obscura` is on
  `PATH`, `AGENT_BROWSER_EXECUTABLE_PATH` pointing at the obscura binary,
  `OBSCURA_ALLOW_PRIVATE_NETWORK=1`, and **no** `AGENT_BROWSER_ARGS` at all
  (Obscura rejects Chrome args). `AGENT_BROWSER_IDLE_TIMEOUT_MS=300000` in both.
- `browser_agent.create(name, session=...)` has no engine knob: `SessionOptions`
  carries session/restore/timeout fields only, and the `LaunchOptions`
  engine/executable/args fields belong to `Browser.launch()`, which the registry
  `create()` path does not use. The env present at `create()` time is the
  selector; the native core launches that engine + executable (+ Chrome args).
- On this machine the available lightweight engine is obscura 0.2.9 at
  `/usr/local/bin/obscura` (confirmed; Lightpanda is not installed). Editing the
  env file or Project Env is the *session-default* mechanism — it changes the
  prelude pair for every later shell. Per-task switching is Python-env only,
  scoped to the one task, and must leave both prelude defaults untouched.

Procedure — snapshot, close, set the trio coherently, verify, restore:

```python
KEYS = ["AGENT_BROWSER_ENGINE", "AGENT_BROWSER_EXECUTABLE_PATH", "AGENT_BROWSER_ARGS",
        "OBSCURA_ALLOW_PRIVATE_NETWORK", "AGENT_BROWSER_IDLE_TIMEOUT_MS"]
saved = {k: os.environ.get(k) for k in KEYS}  # prelude values, before the first switch

browser_agent.close_all()  # env change under a live "work" does nothing; get() returns the old engine
if route == "obscura":
    os.environ["AGENT_BROWSER_ENGINE"] = "obscura"
    os.environ["AGENT_BROWSER_EXECUTABLE_PATH"] = "/usr/local/bin/obscura"
    os.environ.pop("AGENT_BROWSER_ARGS", None)  # obscura rejects Chrome args
    os.environ["OBSCURA_ALLOW_PRIVATE_NETWORK"] = "1"  # only for local/private targets
else:  # chrome: restore the prelude pair; never invent args above the cap
    os.environ["AGENT_BROWSER_ENGINE"] = "chrome"
    if saved["AGENT_BROWSER_EXECUTABLE_PATH"]:
        os.environ["AGENT_BROWSER_EXECUTABLE_PATH"] = saved["AGENT_BROWSER_EXECUTABLE_PATH"]
    else:
        os.environ.pop("AGENT_BROWSER_EXECUTABLE_PATH", None)  # SDK resolves Chrome itself
    os.environ["AGENT_BROWSER_ARGS"] = saved["AGENT_BROWSER_ARGS"] or \
        "--js-flags=--max-old-space-size=512 --disable-dev-shm-usage"
print({k: os.environ.get(k) for k in KEYS})  # state the actual route before create()
b = browser_agent.create(name="work")
```

Then, in `finally`: `browser_agent.close_all()`, restore every key from `saved`
(pop keys that were absent). Restoring is mandatory, not tidy-up: the `execute`
REPL keeps `os.environ` across calls, so an unrestored switch silently reroutes
the next task. Fresh `bash` shells are unaffected either way — the prelude
re-derives the pair and the env file was never edited. Never touch
`AGENT_BROWSER_IDLE_TIMEOUT_MS` during a switch. After `open`, verify the
launched binary matches the route (`pgrep -a obscura` vs `chrome-headless-shell`,
same check as the cleanup contract); a mismatch or a native
`Obscura not found` launch error means stop and report, not retry-loop.

Known Obscura limits (measured here, ADR 0055): clicks/fills do not update the
page — a tab click leaves `aria-selected` unchanged and an SPA can sit on its
initial `Loading…` while its API returns 200, with an empty console; screenshots
have no real layout, so no geometry or pixel claim may rest on them. Any task
that needs interaction to take effect, layout truth, or console/network signals
has therefore already failed on Obscura: print the `Escalating obscura -> chrome:`
line, close Obscura (cap 1 still holds), and relaunch via the chrome switch
above. Text/DOM extraction that already succeeded needs no escalation.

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
inherits that environment in `execute`. Do not change `AGENT_BROWSER_EXECUTABLE_PATH`
or `AGENT_BROWSER_ARGS` by hand outside the scoped switch above (`Switching
engine for one task`: engine + executable set coherently, args removed for
obscura and restored to the prelude value for chrome, everything restored in
`finally`), never change `AGENT_BROWSER_IDLE_TIMEOUT_MS`, and do not run the old CLI installer; use the
`browser-python` skill and its `scripts/setup.sh` to install the pinned SDK.
Obscura is opt-in (`AGENT_BROWSER_ENGINE=obscura` in the Project Env tab or
the env file, with the `obscura` binary on `PATH`): about 270 MB against 450
MB for Chrome (both measured here). Its routing role is the lightweight tier
above — text/DOM extraction and coarse rendered proof — not a debugging or
pixel-truth engine: clicks do not update the page and screenshots have no
real layout. If it is not installed or not opted in, it is not "available"
for routing purposes; state that and take the next tier. Per-task switching
without touching the env file is `Switching engine for one task` above.
The old browser CLI in bash exits 127 with `use browser-python in execute`;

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
6. `browser_agent.close_all()` in `finally` when done, then run the
   cleanup-contract verification above — the Session must not leak a
   browser, and the task is not done while yours are still running.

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
Always end with `browser_agent.close_all()` in `finally` and the
cleanup-contract verification above. Because the SDK runs in-process, the
env idle timeout does not apply, and `execute` timing out kills Python
before `finally`: leaked browsers are how one machine reached 6 GB and,
on 2026-12-24, how this VPS reached 22 chrome-headless processes at load
54. If a cgroup is wedged, `printf 1 > /sys/fs/cgroup/elchrome/cgroup.kill`
clears it.

Detect the loop before the cap fires: `diagnostics.console()` repeating the
same message, or `page.evaluate("performance.memory.usedJSHeapSize")` climbing
between two calls. Page heap over ~300 MB on a dev page is the loop, not the
app.
