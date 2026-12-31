"""Live round trip of the bridge. Run: python3 e2e.py [Wick model]

wick_send (this process) -> Wick -> hermes_send -> listener in the gateway -> Hermes chat -> wick_send (gateway) -> Wick.
Also: a Wick message that arrives while the Hermes chat is mid-turn is queued, delivered after the turn, once.
"""
import fcntl
import os
import json
import re
import sqlite3
import subprocess
import sys
import time
import urllib.request
import uuid

from test_pairing import BRIDGE, HERMES_WAKE, MESSAGE_TSX, PLUGIN, load

MODEL = sys.argv[1] if len(sys.argv) > 1 else "opencode-go/deepseek-v4.1-flash"
TOKEN = "e2e-" + uuid.uuid4().hex[:8]
plugin, wake = load(PLUGIN, "bridge_plugin"), load(HERMES_WAKE, "hermes_wake")


def hermes_rows(chat):
    db = sqlite3.connect("file:/root/.hermes/state.db?mode=ro", uri=True)
    try: return db.execute("SELECT role, content, timestamp FROM messages WHERE session_id = ? ORDER BY id", (chat,)).fetchall()
    finally: db.close()


def wick_events(session):
    """The event stream never ends; read what is there."""
    events = []
    try:
        with urllib.request.urlopen(f"{plugin.WICK_API}/api/sessions/{session}/events", timeout=1) as stream:
            for line in stream:
                if line.startswith(b"data: "): events.append(json.loads(line[6:]))
    except TimeoutError: pass
    return events


def wait(what, probe, seconds=180):
    end = time.time() + seconds
    while time.time() < end:
        found = probe()
        if found: return found
        time.sleep(0.5)
    raise AssertionError(f"no {what} within {seconds} s")


def run(chat, wick):
    start = time.time()
    answer = json.loads(plugin.wick_send({"session": wick, "text":
        f'Bridge check. Call hermes_send once as described below, with text "{TOKEN}: answer with wick_send, text pong-{TOKEN}". Then stop.'},
        session_id=chat))
    print(f"wick_send returned     {time.time() - start:6.2f} s")
    assert answer.get("ok") and answer["wick_session"] == wick, answer

    notice, at = wait("message in the Hermes chat", lambda: next(
        ((text, at) for role, text, at in hermes_rows(chat) if role == "user" and TOKEN in (text or "")), None))
    delivered_s = at - start
    print(f"hermes_send delivered  {delivered_s:6.2f} s")
    with open(MESSAGE_TSX, encoding="utf-8") as f: regex = re.search(r"AGENT_MESSAGE_RE =\s*(/\^.*/u)", f.read()).group(1)
    sender = subprocess.run(["node", "-e", f"console.log({json.dumps(notice)}.match({regex})?.slice(1, 3).join(' @'))"],
                            capture_output=True, text=True, check=True).stdout.strip()
    assert sender == f"Wick · {TOKEN} @wick", sender

    text = notice.split("\n", 1)[1].rsplit("\n\n[wick-bridge ", 1)[0]
    request = urllib.request.Request(f"http://127.0.0.1:{plugin.PORT}/incoming", headers={"Content-Type": "application/json", "X-Bridge-Token": plugin.bridge_token()},
                                     data=json.dumps({"wick_session": wick, "text": text}).encode())
    with plugin._OPEN.open(request, timeout=10) as response: again = json.load(response)
    assert again.get("duplicate"), again
    print("resend refused")

    pong = wait("answer in the Wick session", lambda: next(
        (e for e in wick_events(wick) if isinstance(e["data"], dict) and str(e["data"].get("text")).startswith(f"pong-{TOKEN}")
         and f"from Hermes session {chat}." in e["data"]["text"]), None))
    print(f"Hermes answered        {pong['at'] / 1000 - start:6.2f} s")
    print(f"latency: wick_send->Hermes-row {delivered_s:.2f} s (includes the Wick turn, not bridge-only)")
    assert plugin.owner_of(wick, plugin._wick_rows()) == chat
    assert sum(role == "user" and TOKEN in (text or "") for role, text, _ in hermes_rows(chat)) == 1


def live_checks():
    brake = os.path.expanduser("~/.local/bin/wick-brake")
    env = {**os.environ, "WICK_BRIDGE_BRAKE_MAX": "7", "WICK_BRIDGE_BRAKE_WINDOW": "60"}
    status = json.loads(subprocess.run([brake, "status"], env=env, capture_output=True, text=True, check=True).stdout)
    assert status["brake_limit"] == 7 and status["brake_window"] == 60, status
    print("wick-brake env limits live: 7 per 60 s")
    lock = os.path.join(os.path.dirname(plugin.STATE_PATH), "listener.lock")
    with open(lock, "a+") as fh:
        try:
            fcntl.flock(fh, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError:
            print("listener.lock held by the gateway: single owner live")
        else:
            fcntl.flock(fh, fcntl.LOCK_UN)
            print("WARNING: listener.lock free (gateway not reloaded on the new plugin yet)")



def mid_turn(ids):
    """A Wick message arriving while the Hermes chat is mid-turn is queued, delivered after the turn, once."""
    token2, marker, done = TOKEN + "-mid", f"MIDTURN-{TOKEN}", f"TURN1DONE-{TOKEN}"
    exe = os.path.expanduser("~/.local/bin/hermes-wake")
    ids["chat"] = chat = wake.ensure_session(wake.Bridge(), token2, None, True)
    status, body = plugin._wick("POST", "/api/sessions", {"projectId": plugin.DEFAULT_PROJECT, "title": token2, "model": MODEL})
    assert status == 201, (status, body)
    ids["wick"] = wick = json.loads(body)["id"]
    plugin._remember(wick, chat)
    print(f"mid-turn chat {chat}\nmid-turn wick {wick}")
    turn = subprocess.Popen([exe, "--session", chat, "--timeout", "240",
                             f"Run this with your shell tool: sleep 25. Then reply with exactly: {done}"],
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    start = time.time()
    wait("mid-turn start", lambda: any("sleep 25" in (t or "") for r, t, _ in hermes_rows(chat) if r == "user"))
    assert not any(done in (t or "") for r, t, _ in hermes_rows(chat) if r == "assistant"), "the turn finished before the Wick message arrived; rerun"
    request = urllib.request.Request(f"http://127.0.0.1:{plugin.PORT}/incoming", headers={"Content-Type": "application/json", "X-Bridge-Token": plugin.bridge_token()},
                                     data=json.dumps({"wick_session": wick, "text": marker}).encode())
    with plugin._OPEN.open(request, timeout=10) as response: posted = json.load(response)
    print(f"mid-turn message posted  {time.time() - start:6.2f} s ({posted})")
    out = turn.communicate(timeout=300)[0]
    print(f"mid-turn turn finished  {time.time() - start:6.2f} s")
    wait("mid-turn message in the chat", lambda: sum(r == "user" and marker in (t or "") for r, t, _ in hermes_rows(chat)) == 1)
    print("mid-turn message delivered once, after the turn")
    again = subprocess.run([exe, "--session", chat, "--timeout", "240",
                            "While you were busy a message arrived from Wick. Reply with its exact text and nothing else."],
                           capture_output=True, text=True, timeout=300)
    assert marker in again.stdout, again.stdout[-500:]
    print("Hermes received the mid-turn message")


def main():
    subprocess.run([f"{BRIDGE}/install.sh", "--check"], check=True)  # the gateway runs the installed copy
    live_checks()
    last = plugin._load_state().get("last_hermes_session")
    chat = wick = None
    mid = {}
    try:
        chat = wake.ensure_session(wake.Bridge(), TOKEN, None, True)
        status, body = plugin._wick("POST", "/api/sessions", {"projectId": plugin.DEFAULT_PROJECT, "title": TOKEN, "model": MODEL})
        assert status == 201, (status, body)
        wick = json.loads(body)["id"]
        print(f"chat {chat}\nwick {wick} on {MODEL}")
        run(chat, wick)
        mid_turn(mid)
        print("OK")
    finally:
        # Chat first: a Hermes turn that finds its Wick session gone starts a new one.
        for c, w in ((chat, wick), (mid.get("chat"), mid.get("wick"))):
            if c: wait("deletion of the Hermes chat (refused while its turn runs)", lambda c=c: subprocess.run(
                ["hermes", "sessions", "delete", "--yes", c], capture_output=True).returncode == 0)
            if w: print("delete Wick session:", plugin._wick("DELETE", f"/api/sessions/{w}")[0])
        with plugin._edit_state() as s:
            for c, w in ((chat, wick), (mid.get("chat"), mid.get("wick"))):
                for x in [x for x, pair in s["pairs"].items() if pair["hermes_session"] == c]:
                    del s["pairs"][x]
                    if x != w: print("the chat also used Wick session", x, "- check and delete it by hand")
                for part in ("active", "routes", "pending"): s[part].pop(c, None)
            if s.get("last_hermes_session") in (chat, mid.get("chat")): s["last_hermes_session"] = last


if __name__ == "__main__":
    main()
