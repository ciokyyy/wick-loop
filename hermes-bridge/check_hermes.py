#!/usr/bin/env python3
"""Checks that this Hermes still has the private names the bridge uses. Run it after each Hermes update.

  check_hermes.py [Hermes source folder]     prints OK or broken per check; exit code 1 when one is broken

It loads the Hermes source and the installed plugin in its own process. It sends nothing, writes nothing to a
chat and does not need the gateway. It cannot see a gateway that still runs the old code: restart that first.
"""
import inspect
import json
import os
import subprocess
import sys
import types

ROOT = next((a for a in sys.argv[1:] if not a.startswith("-")), "/root/.hermes/hermes-agent")


def session_store(ctx, chat):
    """The fields the plugin reads, from the chat that used the bridge last."""
    assert chat, "no chat has used the bridge yet, so there is none to check with"
    info = ctx.sessions.get(chat)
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

    yield "ctx.sessions", lambda: session_store(ctx, bridge["_load_state"]().get("last_hermes_session"))
    yield "ctx.inject_message", lambda: inspect.signature(ctx.inject_message).bind("text", role="user", session_key="key")

    def tool_call():
        from tools.registry import registry
        got = []
        bridge["wick_status"].__globals__.update(_hermes_session=got.append, _wick=lambda *a, **k: (0, ""))
        registry.dispatch("wick_status", {}, session_id="probe")
        assert got == [{"session_id": "probe"}], f"the plugin got {got}"
    yield "session_id in a tool call", tool_call

    def shell_names():
        from agent.delegation_context import DELEGATED_CHILD_ENV_MARKER
        from gateway.session_context import _VAR_MAP
        missing = {"HERMES_SESSION_ID", "HERMES_SESSION_CHAT_ID", "HERMES_CRON_SESSION"} - set(_VAR_MAP)
        if DELEGATED_CHILD_ENV_MARKER != "HERMES_DELEGATED_CHILD_CONTEXT": missing.add("HERMES_DELEGATED_CHILD_CONTEXT")
        assert not missing, f"not set by Hermes: {missing}"
    yield "shell variables for wick-say", shell_names

    def rpc():
        from tui_gateway import server
        missing = {"session.resume", "session.create", "session.most_recent", "prompt.submit"} - set(server._methods)
        assert not missing, f"unknown methods: {missing}"
    yield "gateway methods for hermes-wake", rpc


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
