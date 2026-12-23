---
title: Browser in a Session
description: Drive a browser from Python in execute with browser-python, choose Chrome or obscura, and understand why the old browser CLI is blocked.
sidebar:
  order: 5
---

# Browser in a Session

Sessions drive a browser from Python inside `execute` with the `browser-python` skill and its `pyagentbrowser` SDK. The SDK runs the browser in-process, returns typed snapshots, and lets a script scope a page to the markup it needs. The old browser CLI is blocked in `bash`: it prints `use browser-python in execute` to stderr and exits 127 without starting a browser.

## Setup

Load the `browser-python` skill for the install, API and scoping guidance. Its `scripts/setup.sh` installs the pinned `pyagentbrowser` package into `$EMBERLOOP_HOME/python/pyagentbrowser` and prints that path. Start every execute script with the skill's canonical preamble, replacing `<browser-python-skill>` with the skill's folder path.

`execute` inherits the browser environment exported by Session shells, so do not export `AGENT_BROWSER_*` variables by hand or run a separate browser installer.

## Example

```python
import os, sys, subprocess
sys.path.insert(0, subprocess.check_output(
    ["bash", "<browser-python-skill>/scripts/setup.sh"], text=True).strip())
os.environ.pop("NO_PROXY", None)
os.environ.pop("no_proxy", None)
os.environ.pop("AGENT_BROWSER_PROXY_BYPASS", None)
import agentbrowser.agent as browser_agent
from agentbrowser import SnapshotSpec

try:
    browser = browser_agent.create(name="work")
    browser.page.open("http://127.0.0.1:3000/")
    snapshot = browser.page.observe(SnapshotSpec(selector="main"))
    print(snapshot.text[:1500])
    browser.page.capture.screenshot("/tmp/session-page.png")
finally:
    browser_agent.close_all()
```

Scope `observe` with `SnapshotSpec(selector=...)` instead of reading the whole page. Close browsers with `browser_agent.close_all()` in `finally`; the SDK runs inside the Python process, so a killed execute script does not reap its browser for you.

## Browser engine

Chrome headless shell is the default engine. Session shells export `AGENT_BROWSER_ENGINE=chrome`, the resolved Chrome executable, Chrome arguments with a 512 MB V8 heap cap, and `AGENT_BROWSER_IDLE_TIMEOUT_MS` (5 minutes).

To use obscura, open the Project's **Project settings**, go to the **Env** tab, and set `AGENT_BROWSER_ENGINE=obscura`. Put the `obscura` binary on the Session's `PATH`. A Project Env value wins over the default, and obscura skips the Chrome arguments. Chrome remains the default for UI checks.

## Blocked old browser CLI

Session shells block the old browser CLI. Running it in `bash` prints `use browser-python in execute` on stderr and exits 127 without starting a browser. A `;` chain continues after it; an `&&` chain stops. Use `browser-python` in `execute` instead.
