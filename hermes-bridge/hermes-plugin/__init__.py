"""Hermes<->Wick native bridge plugin (stdlib only).

wick_send wakes a Wick session via the Wick daemon HTTP API; an HTTP
listener on 127.0.0.1:9177 receives Wick->Hermes messages and injects them
via ctx.inject_message. Fail-open: nothing here raises into the agent.
"""
import fcntl
import hashlib
import json
import os
import re
import socket
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request
from concurrent.futures import Future, TimeoutError as NotYet
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

WICK_API = os.environ.get("WICK_API_URL", "http://127.0.0.1:3000").rstrip("/")
STATE_DIR = "/root/.hermes/wick-bridge"
STATE_PATH = os.path.join(STATE_DIR, "state.json")
LOG_PATH = os.path.join(STATE_DIR, "bridge.log")
DEFAULT_PROJECT = "proj_e4b40d5f94a3"
PORT = int(os.environ.get("WICK_BRIDGE_PORT") or 9177)
DEFAULT_TITLE = "Hermes"
RETRY_S = 5
REOPEN_S = 60
HERMES_WAKE = "/root/.local/bin/hermes-wake"
ACK_S = 1
START_S = 120
PENDING_MAX = 50
RESEND_S = 120  # a model that saw a timeout sends the same text again

# Process-wide holder so a gateway plugin reload (which re-imports this module) swaps the live
# listener's behaviour without rebinding the port: the listener thread started by the FIRST load
# dispatches every request to holder["handle"], which each reload replaces. Survives re-imports
# because it hangs off the `sys` module.
def _holder():
    h = getattr(sys, "_wick_bridge_live", None)
    if not isinstance(h, dict):
        h = {"ctx": None, "handle": None, "started": False}
        sys._wick_bridge_live = h
    return h

def _ctx():
    return _holder().get("ctx")

def _log(msg):
    try:
        os.makedirs(STATE_DIR, exist_ok=True)
        # cap ~1 MiB: truncate by rewriting tail when oversized
        try:
            if os.path.getsize(LOG_PATH) > 1024 * 1024:
                with open(LOG_PATH, "rb") as f:
                    f.seek(-512 * 1024, 2); data = f.read()
                with open(LOG_PATH, "wb") as f: f.write(data)
        except OSError: pass
        with open(LOG_PATH, "a", encoding="utf-8") as f:
            f.write(f"{time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())} {msg}\n")
    except Exception: pass

def _load_state():
    try:
        with open(STATE_PATH, encoding="utf-8") as f: s = json.load(f)
        if isinstance(s, dict): return s
    except Exception: pass
    return {"pairs": {}, "last_hermes_session": None, "default_project": DEFAULT_PROJECT}

def _save_state(s):
    try:
        os.makedirs(STATE_DIR, exist_ok=True)
        tmp = STATE_PATH + ".tmp"
        with open(tmp, "w", encoding="utf-8") as f: json.dump(s, f)
        os.replace(tmp, STATE_PATH)
        return True
    except Exception as e: _log(f"state save failed: {e}"); return False

@contextmanager
def _edit_state(must=False):
    """Read-modify-write under a file lock: wick-say and hermes-wake edit the same file. `must` raises if not saved."""
    os.makedirs(STATE_DIR, exist_ok=True)
    with open(STATE_PATH + ".lock", "w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        s = _load_state()
        for key in ("pairs", "active", "routes", "pending", "starting"): s.setdefault(key, {})
        s.setdefault("default_project", DEFAULT_PROJECT)
        yield s
        if not _save_state(s) and must: raise OSError("bridge state not saved")

def _hermes_session(kwargs):
    """The calling chat; a subagent counts as the chat that started it, because its own id ends with its task."""
    # No HERMES_SESSION_ID fallback: in the gateway process it holds whichever chat ran last.
    h = (kwargs or {}).get("session_id") or None
    c = _ctx()
    try:
        while c and h and (info := c.sessions.get(h)) and info["source"] == "subagent" and info["parent_session_id"]:
            h = info["parent_session_id"]
    except Exception as e: _log(f"parent chat lookup failed: {e}")
    return h

def _lineage(hermes_session):
    """Hermes gives a chat a new id on compaction; every id it had, newest last."""
    c = _ctx()
    try: ids = list(c.sessions.lineage(hermes_session)) if c else []
    except Exception as e: _log(f"lineage failed: {e}"); ids = []
    return ids or [hermes_session]

def _remember(wick_session, hermes_session, sent=False, title=None, switch=True):
    """The first Hermes chat a Wick session is paired with owns its replies for good. `sent` marks a
    Hermes -> Wick message, which also makes it that chat's current Wick session; without `switch` only
    when the chat has none."""
    if not hermes_session: return
    cron = _cron(hermes_session)
    with _edit_state() as s:
        pair = s["pairs"].setdefault(wick_session, {"hermes_session": hermes_session})
        pair["updated"] = int(time.time())
        if title: pair["title"] = title
        if sent:
            if switch or hermes_session not in s["active"]: s["active"][hermes_session] = wick_session
            if not cron: s["last_hermes_session"] = hermes_session
def _cron(hermes_session):
    """A scheduled run: nobody reads its chat, so new Wick sessions must not land there."""
    c = _ctx()
    if not c: return os.environ.get("HERMES_CRON_SESSION") == "1"
    try: return (c.sessions.get(hermes_session) or {}).get("source") == "cron"
    except Exception: return False

def _runner():
    """The gateway of this process, None elsewhere (the CLI loads this plugin too)."""
    return getattr(sys.modules.get("gateway.run"), "_gateway_runner_ref", lambda: None)()

def _learn_route(hermes_session):
    """Inside a tool call the gateway binds the chat's route key: the only source for a messaging chat's."""
    try:
        from gateway.session_context import bound_session_key
        route = bound_session_key()
    except Exception: return
    if route and hermes_session and (_load_state().get("routes") or {}).get(hermes_session) != route:
        with _edit_state() as s: s["routes"][hermes_session] = route

def _route(ids):
    """inject_message takes the gateway's route key, not a chat id. A local chat's names its first id."""
    routes = _load_state().get("routes") or {}
    return next((routes[h] for h in reversed(ids) if h in routes), f"agent:main:local:dm:{ids[0]}")

def _live(route):
    """inject_message returns True for a chat the gateway has not loaded and then drops the text."""
    runner = _runner()
    if runner is None: return False
    if ":local:" not in route: return True
    from gateway.session_setting_commands import local_live_for_route
    return local_live_for_route(runner, route) is not None

def _exists(hermes_session):
    try: return _ctx().sessions.get(hermes_session) is not None
    except Exception: return True

def _gone(ids):
    """Deleted in Hermes. The gateway can still hold such a chat as loaded; it then drops what it is sent."""
    return ":local:" in _route(ids) and not _exists(ids[-1])

def _forget(hermes_session):
    with _edit_state(must=True) as s:
        s["pairs"] = {w: p for w, p in s["pairs"].items() if p.get("hermes_session") != hermes_session}
        for key in ("active", "routes"): s[key].pop(hermes_session, None)
        if s.get("last_hermes_session") == hermes_session:
            newest = max((p for p in s["pairs"].values() if not _cron(p.get("hermes_session"))), key=lambda p: p.get("updated") or 0, default={})
            s["last_hermes_session"] = newest.get("hermes_session")
    _log(f"forgot deleted hermes={hermes_session}")

def _target(wick_session, rows, asked=None):
    """Ids of the Hermes chat that gets this Wick session's message: the asked one, else its owner, else the
    chat that used the bridge last. A deleted chat is forgotten, so the next in line takes over for good."""
    while key := asked or owner_of(wick_session, rows) or _load_state().get("last_hermes_session"):
        ids = _lineage(key)
        if not _gone(ids): return ids
        _forget(key)
        asked = None
    return None

def _rehome(chat):
    """What waits for a deleted chat follows its Wick session to the next one. With no chat left it keeps
    waiting for the first that uses the bridge."""
    rows = _wick_rows()
    heirs = {m["wick_session"]: _target(m["wick_session"], rows) for m in _load_state()["pending"][chat]}
    with _edit_state(must=True) as s:
        for m in s["pending"].pop(chat, []):
            s["pending"].setdefault((heirs.get(m["wick_session"]) or [chat])[0], []).append(m)
    for wick_session, ids in heirs.items():
        if ids and wick_session.startswith("ses_"): _remember(wick_session, ids[-1])

def _msg_id(*parts):
    return hashlib.sha256("\0".join(map(str, parts)).encode("utf-8", "replace")).hexdigest()[:12]

def _arrived(ids, message):
    """The chat's own transcript decides after a crash: the message can have been injected but not dequeued."""
    mark = f"msg={message.get('msg')}"
    return any(row["role"] == "user" and mark in row["text"] and row["timestamp"] >= message["at"]
               for h in ids for row in _ctx().sessions.transcript(h, limit=100))

def _flush(chat):
    """Inject what waits for this chat (its first id), oldest first. Returns how many messages still wait."""
    ids, done = _lineage(chat), []
    injected = _holder().setdefault("injected", set())  # by this process, kept until the dequeue is on disk
    with _edit_state(must=True) as s:
        queue = s["pending"].get(chat) or []
        while queue:
            message, route = queue[0], _route(ids)
            key = (message.get("msg"), message["at"])
            try:
                ok = key in injected or (_live(route) and bool(message.get("tried")) and _arrived(ids, message))
                if not ok and _live(route):
                    message["tried"] = True
                    ok = _save_state(s) and _ctx().inject_message(message["content"], role="user", session_key=route)
            except Exception as e: _log(f"inject failed: {e}"); ok = False
            if not ok: break
            injected.add(key); done.append(key)
            _log(f"delivered {queue.pop(0)['wick_session']} -> hermes={ids[-1]}")
        if not queue: s["pending"].pop(chat, None)
    injected.difference_update(done)
    return len(queue)

def _reopen(chat):
    """Hermes closes a chat about 5 minutes after its last turn when no client views it. Only a gateway client can
    open it again, so hermes-wake does. At most once per REOPEN_S and chat."""
    ids, tried = _lineage(chat), _holder().setdefault("reopened", {})
    route = _route(ids)
    if ":local:" not in route or _live(route) or time.time() - tried.get(chat, 0) < REOPEN_S: return False
    tried[chat] = time.time()
    run = subprocess.run([HERMES_WAKE, "--open", ids[-1]], capture_output=True, text=True, timeout=30)
    _log(f"open hermes={ids[-1]} rc={run.returncode} {run.stderr.strip()[-200:]}")
    return run.returncode == 0

def _retry_pending():
    """Polls: no hook fires when a client reconnects to its chat after a gateway restart."""
    while _holder().get("handle") is handle_incoming:  # a reload starts its own
        try:
            if _runner():
                _start_listener()
                for chat in list(_load_state().get("pending") or {}):
                    if _gone(_lineage(chat)): _rehome(chat)
                    elif _flush(chat) and _reopen(chat): _flush(chat)
                _check_starts()
        except Exception as e: _log(f"retry failed: {e}")
        time.sleep(RETRY_S)

def _deliver(chat, wick_session, content, msg):
    """Save, then inject: a crash or a chat that is not loaded loses nothing. Returns how many messages
    still wait, None if the chat's queue is full and the message was refused, "duplicate" if `msg` was
    accepted less than RESEND_S ago or still waits."""
    now = int(time.time())
    with _edit_state(must=True) as s:
        seen = s["seen"] = {m: at for m, at in (s.get("seen") or {}).items() if now - at < RESEND_S}
        queue = s["pending"].setdefault(chat, [])
        if msg in seen or any(m.get("msg") == msg for m in queue): return "duplicate"
        if len(queue) >= PENDING_MAX: return None
        seen[msg] = now
        queue.append({"wick_session": wick_session, "msg": msg, "content": content, "at": now})
    return _flush(chat)

def _wick_rows():
    st, body = _wick("GET", "/api/sessions", timeout=3)
    try: return {r["id"]: r for r in json.loads(body)} if st == 200 else {}
    except Exception: return {}

def owner_of(wick_session, rows):
    """Hermes chat paired with this Wick session, or with the session that spawned it."""
    pairs, seen = _load_state().get("pairs") or {}, set()
    while wick_session and wick_session not in seen:
        if wick_session in pairs: return pairs[wick_session].get("hermes_session")
        seen.add(wick_session)
        wick_session = (rows.get(wick_session) or {}).get("parentId")
    return None

def active_wick(hermes_session):
    """Wick session this Hermes chat last wrote to, else the last one that wrote to it."""
    if not hermes_session: return None
    s, ids = _load_state(), _lineage(hermes_session)
    active = s.get("active") or {}
    paired = {w: p.get("updated") or 0 for w, p in (s.get("pairs") or {}).items() if p.get("hermes_session") in ids}
    return next((active[h] for h in reversed(ids) if h in active), None) or max(paired, key=paired.get, default=None)

def wick_title(wick_session, rows):
    return ((rows.get(wick_session) or {}).get("title")
            or ((_load_state().get("pairs") or {}).get(wick_session) or {}).get("title"))

def notice_prefix(title=None, sender=None):
    """First line Hermes desktop's AGENT_MESSAGE_RE renders as an agent notice (name: 1-64 chars, no `:`, `(`, newline)."""
    name = sender or (f"Wick · {title}" if title and title != DEFAULT_TITLE else "Wick")
    name = " ".join(re.sub(r"[:()]", " ", str(name)).split())[:64].strip() or "Wick"
    return f"Message from 🤖 {name} (@wick):\n"
def _wick(method, path, body=None, timeout=15):
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(WICK_API + path, data=data, method=method,
                                 headers={"Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            return r.status, r.read().decode("utf-8", "replace")
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode("utf-8", "replace")
    except Exception as e:
        return 0, str(e)

def _err(status, body):
    return json.dumps({"ok": False, "error": f"{status} {body[:200]}"})

def _prompt(wick_session, text, hermes_session):
    """Wick answers a prompt only when the engine has started. Past ACK_S this returns 202, and a later
    failure comes back to the chat as a notice. `starting` keeps the prompt until then: see _check_starts."""
    sent_at = time.time()
    answer = Future()
    threading.Thread(target=lambda: answer.set_result(_wick(
        "POST", f"/api/sessions/{wick_session}/prompt", {"text": text, "origin": "hermes"}, timeout=START_S)), daemon=True).start()
    try: return answer.result(ACK_S)
    except NotYet: pass
    key = _msg_id(wick_session, text, sent_at)
    start = {"wick_session": wick_session, "hermes_session": hermes_session, "prompt": _msg_id(text), "at": sent_at}
    with _edit_state() as s: s["starting"][key] = start
    def report(done):
        st, body = done.result()
        _settle(key, start, None if st in (200, 201, 202) else f"failed after it was accepted: {st} {body[:200]}")
    answer.add_done_callback(report)
    return 202, ""

def _settle(key, start, failure):
    """Tells the chat first and forgets the start second. A stop in between repeats the notice, and its id drops
    the repeat."""
    wick_session, hermes_session = start["wick_session"], start["hermes_session"]
    if failure and hermes_session:
        rows = _wick_rows()
        text = f"{notice_prefix(wick_title(wick_session, rows))}wick_send to {wick_session} {failure}\n\n[wick-bridge msg={key}]"
        if _deliver((_target(wick_session, rows, hermes_session) or [hermes_session])[0], wick_session, text, key) is None: return
    if failure: _log(f"late wick_send failure {wick_session}: {failure}")
    with _edit_state() as s: s["starting"].pop(key, None)

def _start_failure(start):
    """What Wick's event log says about a prompt: "" when its engine started, the error when it did not, None when
    the log does not tell."""
    after, before = [], ""
    while True:
        st, body = _wick("GET", f"/api/sessions/{start['wick_session']}/history?limit=100{before}")
        page = json.loads(body) if st == 200 else []
        after = [e for e in page if e["at"] >= start["at"] * 1000] + after
        if not page or page[0]["at"] < start["at"] * 1000: break
        before = f"&before={page[0]['seq']}"
    sent = next((i for i, e in enumerate(after) if e["kind"] in ("prompt", "steer_queued")
                 and _msg_id(e["data"].get("text")) == start["prompt"]), None)
    if sent is None: return None
    if after[sent]["kind"] == "steer_queued": return ""
    error = None
    for e in after[sent + 1:]:
        if e["kind"] == "error" and e["data"].get("terminal"): error = e["data"].get("message") or "error"
        elif e["kind"] in ("assistant_chunk", "thinking_chunk", "tool_started", "usage") or e["data"].get("state") in ("idle", "cancelled"):
            return error or ""
    return error

def _check_starts():
    """A gateway stop ends the wait for these answers."""
    starts = _load_state().get("starting")
    rows = _wick_rows() if starts else {}
    if not rows: return
    for key, start in starts.items():
        error = _start_failure(start) if start["wick_session"] in rows else None
        if error is None and time.time() - start["at"] < START_S + 10: continue  # the request itself can still answer
        _settle(key, start, "was accepted, but Wick shows no start. Check that session before you send the text again."
                if error is None else error and f"failed after it was accepted: {error[:200]}")
def bridge_footer(wick_session, hermes_session):
    # Naming the asking chat lets a second chat get its answer without taking over the pair.
    to = f', hermes_session="{hermes_session}"' if hermes_session else ""
    return (f'[hermes-bridge] from Hermes session {hermes_session}. To reply, inside execute call:\n'
            f'tools.call("plugin.hermes-bridge.hermes_send", text="<your reply>", wick_session="{wick_session}"{to})\n'
            'Reply only when you have a substantive answer or a handoff; otherwise do not reply.')

def _spawn(args, hermes_session, switch):
    """Create a Wick session and pair it before its first prompt. Returns (id, error json)."""
    title = args.get("title") or DEFAULT_TITLE
    proj = args.get("project") or _load_state().get("default_project") or DEFAULT_PROJECT
    st, body = _wick("POST", "/api/sessions", {"projectId": proj, "title": title})
    try: wick_session = json.loads(body)["id"] if st in (200, 201) else None
    except Exception: wick_session = None
    if not wick_session: return None, _err(st, body)
    _remember(wick_session, hermes_session, sent=True, title=title, switch=switch)
    return wick_session, None

def wick_send(args, **kwargs):
    try:
        args = args or {}
        text = args.get("text") or ""
        if not text: return json.dumps({"ok": False, "error": "text required"})
        hermes_session = _hermes_session(kwargs)
        _learn_route(hermes_session)
        wick_session = None if args.get("new") else args.get("session") or None
        reused = None
        named = wick_session or args.get("new") or args.get("title") or args.get("project")
        # A subagent's side session must not become the one its parent chat goes on with.
        switch = not named or hermes_session == kwargs.get("session_id")
        if not named:
            wick_session = reused = active_wick(hermes_session)

        def prompt():
            return _prompt(wick_session, text + "\n\n" + bridge_footer(wick_session, hermes_session), hermes_session)
        st, body = prompt() if wick_session else (404, "")
        if st == 404 and wick_session == reused:  # no session yet, or the chat's last one was deleted
            wick_session, err = _spawn(args, hermes_session, switch)
            if err: return err
            st, body = prompt()
        if st not in (200, 201, 202): return _err(st, body)
        _remember(wick_session, hermes_session, sent=True, switch=switch)
        _log(f"wick_send -> {wick_session} hermes={hermes_session}")
        return json.dumps({"ok": True, "wick_session": wick_session, "hermes_session": hermes_session})
    except Exception as e:
        return json.dumps({"ok": False, "error": str(e)})
def wick_list_sessions(args, **kwargs):
    try:
        args = args or {}
        limit = int(args.get("limit") or 15)
        st, body = _wick("GET", "/api/sessions")
        if st != 200: return _err(st, body)
        rows = json.loads(body)
        if args.get("project"): rows = [r for r in rows if r.get("projectId") == args["project"]]
        rows = sorted(rows, key=lambda r: r.get("updatedAt") or r.get("createdAt") or 0, reverse=True)[:limit]
        out = [{"id": r.get("id"), "title": r.get("title"), "updatedAt": r.get("updatedAt"), "projectId": r.get("projectId")} for r in rows]
        return json.dumps(out)
    except Exception as e:
        return json.dumps({"ok": False, "error": str(e)})

def _listening():
    try: socket.create_connection(("127.0.0.1", PORT), 1).close()
    except OSError: return False
    return True

def _delivery(hermes_session):
    """Wick -> Hermes rests on private gateway names; a Hermes update that renames one shows here."""
    run = sys.modules.get("gateway.run")
    if run is None: return "unknown: not called inside the gateway"
    try:
        from gateway.session_context import bound_session_key
        from gateway.session_setting_commands import local_live_for_route  # noqa: F401
    except ImportError as e: return f"broken: {e}"
    if not hasattr(run, "_gateway_runner_ref"): return "broken: gateway.run._gateway_runner_ref is missing"
    if _runner() is None: return "unknown: not called inside the gateway"
    bound = bound_session_key()
    if not (bound and hermes_session): return "unknown: no chat is bound to this call"
    route = _route(_lineage(hermes_session))
    if route != bound: return f"broken: this chat's route is {bound}, the bridge would use {route}"
    return "ok" if _live(route) else f"broken: the gateway does not find this open chat at {route}"

def wick_status(args, **kwargs):
    try:
        st, _ = _wick("GET", "/api/sessions")
        s = _load_state()
        return json.dumps({"wick_daemon": "ok" if st == 200 else "unreachable",
                           "listener": "ok" if _listening() else "down",
                           "delivery": _delivery(_hermes_session(kwargs)),
                           "pairs": len(s.get("pairs") or {}),
                           "pending": sum(map(len, (s.get("pending") or {}).values())),
                           "last_hermes_session": s.get("last_hermes_session")})
    except Exception as e:
        return json.dumps({"ok": False, "error": str(e)})

def handle_incoming(payload, state_cache=None):
    """Build the injected prompt for a Wick -> Hermes message and inject it. Returns (code, obj)."""
    wick_session = str(payload.get("wick_session") or "")
    known = wick_session.startswith("ses_")
    text = payload.get("text") or ""
    rows = _wick_rows()
    asked = payload.get("hermes_session") or owner_of(wick_session, rows)
    if not asked and not known:
        return 404, {"ok": False, "error": 'wick_session required: pass basename "$WICK_SESSION_DIR"'}
    ids = _target(wick_session, rows, asked)
    if not ids: return 404, {"ok": False, "error": "no hermes session mapped"}
    chat, hermes_key = ids[0], ids[-1]
    title = wick_title(wick_session, rows)
    msg = _msg_id(wick_session, chat, text)
    note = (f'[wick-bridge wick_session={wick_session} msg={msg}] To answer, call the wick_send tool with session="{wick_session}". '
            'If no reply is needed, just note it and do nothing.')
    content = f"{notice_prefix(title, payload.get('sender'))}{text}\n\n{note}"
    waiting = _deliver(chat, wick_session, content, msg)
    if waiting == "duplicate":
        _log(f"duplicate {wick_session} msg={msg}")
        return 200, {"ok": True, "hermes_session": hermes_key, "duplicate": True,
                     "note": "Hermes already has this text from you; not sent twice. Do not resend."}
    if waiting is None:
        return 429, {"ok": False, "error": f"{PENDING_MAX} messages already wait for this Hermes chat; it is not open"}
    if known: _remember(wick_session, hermes_key, title=title)
    _log(f"incoming {wick_session} -> hermes={hermes_key} waiting={waiting}")
    answer = {"ok": True, "hermes_session": hermes_key}
    notes = [f"Hermes chat {asked} was deleted; this went to the chat named here."] if asked and asked not in ids else []
    if waiting:
        answer["queued"] = True
        notes.append("Hermes chat is closed; the bridge opens it and then delivers. Do not resend.")
    if notes: answer["note"] = " ".join(notes)
    return 200, answer

class _Handler(BaseHTTPRequestHandler):
    def log_message(self, fmt, *a): _log(f"{self.command} {self.path} {fmt % a if a else fmt}")
    def _send(self, code, obj):
        b = json.dumps(obj).encode()
        self.send_response(code); self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(b))); self.end_headers(); self.wfile.write(b)
    def do_GET(self):
        if self.path.split("?")[0] == "/health":
            s = _load_state()
            self._send(200, {"ok": True, "plugin": "wick-bridge", "pairs": len(s.get("pairs") or {})})
        else: self._send(400, {"ok": False, "error": "bad path"})
    def do_POST(self):
        if self.path.split("?")[0] != "/incoming": return self._send(400, {"ok": False, "error": "bad path"})
        try: n = int(self.headers.get("Content-Length") or 0)
        except Exception: n = 0
        if n > 64 * 1024: return self._send(400, {"ok": False, "error": "body too large"})
        try: payload = json.loads(self.rfile.read(n).decode("utf-8", "replace") or "{}")
        except Exception: return self._send(400, {"ok": False, "error": "bad json"})
        fn = _holder().get("handle") or handle_incoming
        try: code, obj = fn(payload)
        except Exception as e: _log(f"incoming handler failed: {e}"); code, obj = 500, {"ok": False, "error": str(e)}
        return self._send(code, obj)


def _start_listener():
    """Only _retry_pending calls this, and only inside the gateway: any `hermes` command loads the plugin,
    and one that held the port would answer for a gateway that is down."""
    h = _holder()
    if h.get("started"): return
    h["started"] = True
    def run():
        try:
            srv = ThreadingHTTPServer(("127.0.0.1", PORT), _Handler)
            _log(f"listener on 127.0.0.1:{PORT}")
            srv.serve_forever()
        except OSError as e:
            if not h.get("bind_failed"): _log(f"listener bind failed, retrying (tools still work): {e}")
            h["bind_failed"] = True
            h["started"] = False
    threading.Thread(target=run, daemon=True, name="wick-bridge-listener").start()

def _schema(name, description, props, required=None):
    return {"name": name, "description": description, "parameters": {"type": "object", "properties": props,
            "required": required or []}}

def register(ctx):
    h = _holder()
    h["ctx"] = ctx
    h["handle"] = handle_incoming
    threading.Thread(target=_retry_pending, daemon=True, name="wick-bridge-retry").start()
    try:
        ctx.register_tool(
            name="wick_send", toolset="wick-bridge",
            schema=_schema("wick_send", "Send a message to a Wick session and wake Wick. The reply arrives later in this chat.", {
                "session": {"type": "string", "description": "Wick session id ses_... Omit to continue with this chat's current Wick session (created if none)"},
                "new": {"type": "boolean", "description": "Force a new Wick session (so do title/project without session)"}, "project": {"type": "string"},
                "title": {"type": "string"}, "text": {"type": "string"}}, ["text"]),
            handler=wick_send)
        ctx.register_tool(
            name="wick_list_sessions", toolset="wick-bridge",
            schema=_schema("wick_list_sessions", "List recent Wick sessions (newest first).", {"limit": {"type": "integer"}, "project": {"type": "string"}}),
            handler=wick_list_sessions)
        ctx.register_tool(
            name="wick_status", toolset="wick-bridge",
            schema=_schema("wick_status", "Report Wick daemon/listener/pairing status for wick-bridge.", {}),
            handler=wick_status)
    except Exception as e:
        _log(f"register_tool failed: {e}")
