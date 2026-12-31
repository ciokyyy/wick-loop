#!/usr/bin/env python3
"""Checks that this Hermes still has the private names the bridge uses. Run it after each Hermes update.

  check_hermes.py [Hermes source folder]     prints OK or broken per check; exit code 1 when one is broken

It also checks the bridge invariants: listener.lock held by the gateway, the listener token file and gate, wick-brake readable, every
install.sh copy undrifted, Wick daemon answering. It loads the Hermes source and the installed plugin
in its own process; that process never sends a message and must not end up owning listener.lock.
"""
import contextlib
import fcntl
import filecmp
import inspect
import json
import os
import sqlite3
import subprocess
import sys
import urllib.error
import urllib.request
import types

ROOT = next((a for a in sys.argv[1:] if not a.startswith("-")), "/root/.hermes/hermes-agent")

MIN_DAEMON = (0, 0, 230)  # dotted MCP names + the subagent-died-with-the-daemon notice


def _version_tuple(v):
    parts = str(v).strip().split(".")
    return tuple(int(p) for p in parts) if len(parts) == 3 and all(p.isdigit() for p in parts) else None


def session_store(ctx):
    """The fields the plugin reads, from the newest chat that is not deleted while this runs."""
    chats = [row["session_id"] for row in ctx.sessions.list_sessions(limit=20)]
    chat, info = next(((c, i) for c in chats if (i := ctx.sessions.get(c))), (None, None))
    assert chat, "Hermes lists no chat to check with"
    info["source"], info["parent_session_id"]
    assert chat in ctx.sessions.lineage(chat), "lineage does not name the chat"
    for row in ctx.sessions.transcript(chat, limit=100): row["role"], row["text"], row["timestamp"]
    assert ctx.sessions.get("no-such-chat") is None, "a missing chat is not None"


def checks():
    from hermes_cli.plugins import discover_plugins
    discover_plugins()
    holder = getattr(sys, "_wick_bridge_live", None) or {}
    assert holder.get("ctx"), "Hermes did not load the wick-bridge plugin"
    bridge = holder["handle"].__globals__
    holder["handle"] = None  # ends its retry thread
    ctx = holder["ctx"]

    def runner_ref():
        import gateway.run
        assert gateway.run._gateway_runner_ref() is None, "a gateway runs in this process"
        assert "_gateway_runner_ref" in inspect.getsource(gateway.run.GatewayRunner), "GatewayRunner does not set it"
    yield "gateway.run._gateway_runner_ref", runner_ref

    def bound_key():
        from gateway.session_context import bound_session_key, scoped_session_key
        with scoped_session_key("probe"): assert bound_session_key() == "probe"
    yield "bound_session_key", bound_key

    def route():
        from gateway.config import Platform
        from gateway.session import SessionSource, build_session_key
        from gateway.session_authority import LiveSession
        from gateway.session_setting_commands import local_live_for_route
        source = SessionSource(platform=Platform.LOCAL, chat_id="local-probe")
        want, have = build_session_key(source), bridge["_route"](["local-probe"])
        assert want == have, f"Hermes uses {want}, the bridge {have}"
        authority = types.SimpleNamespace(sessions={"local-probe": LiveSession(source=source, route=want)})
        gateway = types.SimpleNamespace(session_authority=authority)
        assert local_live_for_route(gateway, have), "an open chat is not found by its route"
        assert local_live_for_route(gateway, have + "x") is None, "a closed chat is found"
    yield "route key of a chat, local_live_for_route", route

    yield "ctx.sessions", lambda: session_store(ctx)

    def database():
        with contextlib.closing(sqlite3.connect(f"file:{bridge['HERMES_DB']}?mode=ro", uri=True)) as db:
            db.execute("SELECT id, source, parent_session_id, session_key FROM sessions LIMIT 1").fetchall()
    yield "Hermes database for wick-say", database
    yield "ctx.inject_message", lambda: inspect.signature(ctx.inject_message).bind("text", role="user", session_key="key")

    def tool_call():
        from tools.registry import registry
        got = []
        bridge["wick_status"].__globals__.update(_hermes_session=got.append, _wick=lambda *a, **k: (0, ""))
        registry.dispatch("wick_status", {}, session_id="probe")
        assert got == [{"session_id": "probe"}], f"the plugin got {got}"
    yield "session_id in a tool call", tool_call

    def shell_names():
        from gateway.session_context import _VAR_MAP
        missing = {"HERMES_SESSION_ID", "HERMES_SESSION_CHAT_ID"} - set(_VAR_MAP)
        assert not missing, f"not set by Hermes: {missing}"
    yield "shell variables for wick-say", shell_names

    def rpc():
        from tui_gateway import server
        missing = {"session.resume", "session.create", "session.most_recent", "prompt.submit"} - set(server._methods)
        assert not missing, f"unknown methods: {missing}"
    yield "gateway methods for hermes-wake", rpc

    def lock_owner():
        path = os.path.join(bridge["STATE_DIR"], "listener.lock")
        assert os.path.exists(path), f"no listener.lock at {path}"
        assert not holder.get("owns_port"), "this check process took listener.lock: the gateway is not running it"
        with open(path, "a+") as fh:
            try:
                fcntl.flock(fh, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except OSError:
                assert not holder.get("owns_port"), "this check process took listener.lock: the gateway is not running it"
                return  # held by the gateway: single owner live
            fcntl.flock(fh, fcntl.LOCK_UN)
        raise AssertionError("listener.lock is free: no process owns port 9177 (gateway down or not reloaded)")
    yield "listener.lock held by the gateway", lock_owner

    def _listener(method, path, body=None, token=None):
        headers = {"Content-Type": "application/json"}
        if token: headers["X-Bridge-Token"] = token
        req = urllib.request.Request(f"http://127.0.0.1:{bridge['PORT']}" + path, data=body, method=method, headers=headers)
        try:
            with bridge["_OPEN"].open(req, timeout=5) as r: return r.status, r.read().decode()
        except urllib.error.HTTPError as e:
            return e.code, e.read().decode()

    def _token_value():
        # a corrupt token must fail the checks below, never echo into a header error
        try: value = open(os.path.join(bridge["STATE_DIR"], "token"), encoding="utf-8").read().strip()
        except (OSError, ValueError): return "0" * 64
        return value if len(value) == 64 and all(c in "0123456789abcdef" for c in value) else "0" * 64

    def token_file():
        path = os.path.join(bridge["STATE_DIR"], "token")
        assert os.path.isfile(path), f"no listener token at {path} (run install.sh or reload the plugin)"
        assert os.stat(path).st_mode & 0o777 == 0o600, "the listener token is not 0600"
        try: value = open(path, encoding="utf-8").read().strip()
        except (OSError, ValueError): raise AssertionError("the listener token is not valid UTF-8 text") from None
        assert len(value) == 64 and all(c in "0123456789abcdef" for c in value), "the listener token is not 64 hex chars"
    yield "listener token file (0600, 64 hex)", token_file

    def token_gate():
        code, _ = _listener("POST", "/incoming", b"not json")
        assert code == 401, f"a POST without the token got {code}, want 401"
        code, _ = _listener("POST", "/incoming", b"not json", token="0" * 64)
        assert code == 401, f"a POST with a wrong token got {code}, want 401"
        code, _ = _listener("POST", "/incoming", b"not json", token=_token_value())
        assert code == 400, f"a POST with the token got {code}, want 400 (bad json: auth passed, nothing delivered)"
    yield "listener refuses POSTs without the token (401), accepts it", token_gate

    def health_open():
        code, body = _listener("GET", "/health")
        assert code == 200 and json.loads(body) == {"ok": True}, f"/health answered {code} {body[:120]}"
    yield "listener /health open, ok only", health_open

    def brake_helper():
        exe = os.path.expanduser("~/.local/bin/wick-brake")
        assert os.path.isfile(exe), f"wick-brake not installed at {exe} (run install.sh)"
        env = {**os.environ, "WICK_BRIDGE_BRAKE_MAX": "7", "WICK_BRIDGE_BRAKE_WINDOW": "60"}
        out = subprocess.run([exe, "status"], env=env, capture_output=True, text=True, timeout=15)
        assert out.returncode == 0, f"wick-brake status rc={out.returncode}: {out.stderr.strip()[-200:]}"
        status = json.loads(out.stdout)
        assert status.get("brake_limit") == 7 and status.get("brake_window") == 60, status
        assert "braked" in status and "brake_reason" in status, status
    yield "wick-brake installed, brake limit/window readable", brake_helper

    def no_drift():
        here = os.path.dirname(os.path.abspath(__file__))
        hermes_dir = os.path.join(os.environ.get("HERMES_HOME") or os.path.expanduser("~/.hermes"), "plugins/wick-bridge")
        wick_dir = os.path.join(os.environ.get("XDG_CONFIG_HOME") or os.path.expanduser("~/.config"), "emberloop-rs/plugins/hermes-bridge")
        pairs = [(os.path.join(here, "hermes-plugin/__init__.py"), os.path.join(hermes_dir, "__init__.py")),
                 (os.path.join(here, "hermes-plugin/plugin.yaml"), os.path.join(hermes_dir, "plugin.yaml")),
                 (os.path.join(here, "wick-plugin/plugin.json"), os.path.join(wick_dir, "plugin.json")),
                 (os.path.join(here, "wick-plugin/bin/hermes_bridge_mcp.py"), os.path.join(wick_dir, "bin/hermes_bridge_mcp.py")),
                 (os.path.join(here, "wick-plugin/skills/hermes-bridge/SKILL.md"), os.path.join(wick_dir, "skills/hermes-bridge/SKILL.md")),
                 (os.path.join(here, "bin/hermes-wake"), os.path.expanduser("~/.local/bin/hermes-wake")),
                 (os.path.join(here, "bin/wick-say"), os.path.expanduser("~/.local/bin/wick-say")),
                 (os.path.join(here, "bin/wick-brake"), os.path.expanduser("~/.local/bin/wick-brake"))]
        drift = [i for s, i in pairs if not os.path.isfile(i) or not filecmp.cmp(s, i, shallow=False)]
        assert not drift, f"installed copy differs or is missing: {drift} (run hermes-bridge/install.sh)"
    yield "installed copies match hermes-bridge/ (no drift)", no_drift

    def daemon_version():
        raw = bridge["_OPEN"].open(bridge["WICK_API"] + "/api/version", timeout=5).read().decode()
        version = json.loads(raw).get("version")
        assert version, f"/api/version answered {raw[:120]!r}"
        print(f"Wick daemon version: {version}", file=sys.stderr)
        parsed = _version_tuple(version)
        if parsed is None:
            print(f"WARN    Wick daemon version {version!r} not understood; cannot require >= {'.'.join(map(str, MIN_DAEMON))}", file=sys.stderr)
        else:
            assert parsed >= MIN_DAEMON, f"Wick daemon {version} < {'.'.join(map(str, MIN_DAEMON))}: upgrade the daemon (the bridge needs the dotted-name fix and the subagent-died notice)"
    yield "Wick daemon reachable, version >= 0.0.230", daemon_version


def main():
    sys.path.insert(0, ROOT)
    import hermes_bootstrap  # noqa: F401  (makes the packages of Hermes importable)
    broken, out = 0, sys.stdout  # tui_gateway points sys.stdout at stderr
    todo = checks()
    while True:
        name = "loading Hermes and the plugin"
        try:
            step = next(todo, None)
            if step is None: break
            name, check = step
            check()
            print(f"OK      {name}", file=out)
        except Exception as e:
            broken += 1
            print(f"broken  {name}: {type(e).__name__}: {e}", file=out)
    print(f"broken: {broken} checks failed; Wick <-> Hermes messages can get lost" if broken else "OK", file=out)
    return 1 if broken else 0


if __name__ == "__main__":
    if "--in-hermes" not in sys.argv:
        command = subprocess.run([f"{ROOT}/.hermes/bin/hermes", "--print-runtime-command"], capture_output=True, text=True, check=True)
        python = json.loads(command.stdout)[0]
        os.execv(python, [python, "-I", os.path.abspath(__file__), ROOT, "--in-hermes"])
    sys.exit(main())
