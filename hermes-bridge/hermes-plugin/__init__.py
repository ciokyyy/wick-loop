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
import secrets
import socket
import sqlite3
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request
import urllib.parse
from concurrent.futures import Future, TimeoutError as NotYet
from contextlib import closing, contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
_OPEN = urllib.request.build_opener(urllib.request.ProxyHandler({}))  # loopback calls only: a proxy env must not hijack them

WICK_API = os.environ.get("WICK_API_URL", "http://127.0.0.1:3000").rstrip("/")
STATE_DIR = os.path.join(os.environ.get("HERMES_HOME") or "/root/.hermes", "wick-bridge")  # the token file lives beside state.json; the MCP and install.sh resolve it the same way
STATE_PATH = os.path.join(STATE_DIR, "state.json")
LOG_PATH = os.path.join(STATE_DIR, "bridge.log")
HERMES_DB = "/root/.hermes/state.db"
DEFAULT_PROJECT = "proj_e4b40d5f94a3"
PORT = int(os.environ.get("WICK_BRIDGE_PORT") or 9177)
DEFAULT_TITLE = "Hermes"
RETRY_S = 5
REOPEN_S = 60
HERMES_WAKE = "/root/.local/bin/hermes-wake"
ACK_S = 1
START_S = 120
PENDING_MAX = 50
BODY_MAX = 64 * 1024
try: BRAKE_MAX = int(os.environ.get("WICK_BRIDGE_BRAKE_MAX") or 30)  # messages per BRAKE_S, both directions
except ValueError: BRAKE_MAX = 30
if BRAKE_MAX < 1: BRAKE_MAX = 30
try: BRAKE_S = int(os.environ.get("WICK_BRIDGE_BRAKE_WINDOW") or 3600)  # brake counting window, seconds
except ValueError: BRAKE_S = 3600
if BRAKE_S < 1: BRAKE_S = 3600
LATE_S = 3600  # a prompt Wick never got is old news after this
RESEND_S = 120  # a model that saw a timeout sends the same text again
_UNKNOWN = object()  # _start_failure could not read Wick's history: neither sent nor failed

# Process-wide holder so a gateway plugin reload (which re-imports this module) swaps the live
# listener's behaviour without rebinding the port: the listener thread started by the FIRST load
# dispatches every request to holder["serve"], which each reload replaces. Survives re-imports
# because it hangs off the `sys` module.
_EPOCH = 0  # this load's epoch, bound in register(): a superseded load's thread marks nothing in _due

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
        os.makedirs(STATE_DIR, 0o700, exist_ok=True)
        # cap ~1 MiB: truncate by rewriting tail when oversized
        try:
            if os.path.getsize(LOG_PATH) > 1024 * 1024:
                with open(LOG_PATH, "rb") as f:
                    f.seek(-512 * 1024, 2); data = f.read()
                cut = data.find(b"\n")  # keep whole lines only
                if cut >= 0: data = data[cut + 1:]
                with open(LOG_PATH, "wb") as f: f.write(data)
        except OSError: pass
        with open(LOG_PATH, "a", encoding="utf-8") as f:
            f.write(f"{time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime())} {msg}\n")
    except Exception: pass

def _load_state(edit=False):
    """`edit`: the result will be saved over the file, so an unreadable file must not count as an empty one."""
    try:
        with open(STATE_PATH, encoding="utf-8") as f: s = json.load(f)
        if isinstance(s, dict): return s
        raise ValueError("not an object")
    except FileNotFoundError: pass
    except ValueError as e:
        if edit:
            os.replace(STATE_PATH, STATE_PATH + ".broken")
            _log(f"state file is broken, kept as state.json.broken: {e}")
    except OSError:
        if edit: raise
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
    os.makedirs(STATE_DIR, 0o700, exist_ok=True)
    with open(STATE_PATH + ".lock", "w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        s = _load_state(edit=True)
        for key in ("pairs", "active", "routes", "pending", "starting"): s.setdefault(key, {})
        s.setdefault("default_project", DEFAULT_PROJECT)
        yield s
        if not _save_state(s) and must: raise OSError("bridge state not saved")

def _info(hermes_session):
    """Hermes's record of a chat, None without one. wick-say and hermes-wake have no ctx and read the database."""
    c = _ctx()
    if c: return c.sessions.get(hermes_session)
    with closing(sqlite3.connect(f"file:{HERMES_DB}?mode=ro", uri=True, timeout=3)) as db:
        db.row_factory = sqlite3.Row
        return db.execute("SELECT source, parent_session_id, session_key FROM sessions WHERE id = ?", (hermes_session,)).fetchone()

def _hermes_session(kwargs):
    """The calling chat; a subagent counts as the chat that started it, because its own id ends with its task."""
    # No HERMES_SESSION_ID fallback: in the gateway process it holds whichever chat ran last.
    h = (kwargs or {}).get("session_id") or None
    try:
        while h and (info := _info(h)) and info["source"] == "subagent" and info["parent_session_id"]:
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
    try: return _info(hermes_session)["source"] == "cron"
    except Exception: return False

def _runner():
    """The gateway of this process, None elsewhere (the CLI loads this plugin too)."""
    return getattr(sys.modules.get("gateway.run"), "_gateway_runner_ref", lambda: None)()

def _learn_route(hermes_session):
    """A messaging chat's route key is not made from its id. The gateway binds it in a tool call; the shell helpers
    find it in Hermes's record."""
    try:
        if _ctx():
            from gateway.session_context import bound_session_key
            route = bound_session_key()
        else: route = _info(hermes_session)["session_key"]
    except Exception: return
    if route and hermes_session and route != _route(_lineage(hermes_session)):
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
    try:
        from gateway.session_setting_commands import local_live_for_route
        return local_live_for_route(runner, route) is not None
    except Exception as e: _log(f"cannot see open chats: {e}"); return False

def _exists(hermes_session):
    try: return _info(hermes_session) is not None
    except Exception: return True

def _gone(ids):
    """Deleted in Hermes. The gateway can still hold such a chat as loaded; it then drops what it is sent."""
    return ":local:" in _route(ids) and not _exists(ids[-1])

def _successor(ids, wick_session, rows):
    """A deleted chat gets one new chat in its place, with its Wick sessions and what waits for it. Hermes answers
    the same title with the same chat, so messages that arrive together share it. If that fails, the ids of the
    deleted chat come back: messages wait under them, and _retry_pending tries again."""
    try:
        run = subprocess.run([HERMES_WAKE, "--create", _notice_name(wick_title(wick_session, rows))],
                             capture_output=True, text=True, timeout=5)
        new, why = run.stdout.strip(), run.stderr.strip()[-200:]
    except Exception as e: new, why = "", e
    if not new or new == "None":  # a gateway client that got no id prints None and still exits 0
        _log(f"no new chat for deleted hermes={ids[-1]}: {why}")
        return ids
    with _edit_state(must=True) as s:
        for pair in s["pairs"].values():
            if pair.get("hermes_session") in ids: pair["hermes_session"] = new
        for h in ids:
            s["routes"].pop(h, None)
            if h in s["active"]: s["active"].setdefault(new, s["active"].pop(h))
            if h in s["pending"]: s["pending"].setdefault(new, []).extend(s["pending"].pop(h))
        if s.get("last_hermes_session") in ids: s["last_hermes_session"] = new
        injected = _holder().get("injected") or set()
        for k in [k for k in injected if isinstance(k, tuple) and len(k) == 3 and k[0] in ids]:
            injected.discard(k); injected.add((new, k[1], k[2]))  # a flush in flight for the old ids must not resend under them
    _log(f"deleted hermes={ids[-1]} replaced by hermes={new}")
    return [new]

def _target(wick_session, rows, asked=None):
    """Ids of the Hermes chat that gets this Wick session's message: the asked one, else its owner, else the
    chat that used the bridge last."""
    if asked and not _gone(ids := _lineage(asked)): return ids
    key = owner_of(wick_session, rows) or asked or _load_state().get("last_hermes_session")
    if not key: return None
    ids = _lineage(key)
    return _successor(ids, wick_session, rows) if _gone(ids) else ids

def _clean(text):
    """Lone surrogates and control characters break a database or a terminal further on."""
    return re.sub(r"[\x00-\x08\x0b-\x1f\x7f]", "", text.replace("\r\n", "\n").encode("utf-8", "replace").decode())

def _valid_id(value):
    """Ids end up in a URL, a command line and the bridge's own note."""
    return isinstance(value, str) and re.fullmatch(r"[A-Za-z0-9][\w.:@-]{0,127}", value, re.ASCII) is not None

def _msg_id(*parts):
    return hashlib.sha256("\0".join(map(str, parts)).encode("utf-8", "replace")).hexdigest()[:12]

def _arrived(ids, message):
    """The chat's own transcript decides after a crash: the message can have been injected but not dequeued."""
    mark = f"msg={message.get('msg')}"
    return any(row["role"] == "user" and mark in row["text"] and row["timestamp"] >= message["at"]
               for h in ids for row in _ctx().sessions.transcript(h, limit=100))

def _submit(hermes_session, content):
    """Sends as a gateway client, like the desktop app does."""
    env = {k: v for k, v in os.environ.items() if k != "WICK_SESSION_DIR"}  # with it hermes-wake wants the state lock
    run = subprocess.run([HERMES_WAKE, "--raw", "--no-wait", "--session", hermes_session, "--", content],
                         env=env, capture_output=True, text=True, timeout=30)
    _log(f"client hermes={hermes_session} rc={run.returncode} {run.stderr.strip()[-200:]}")
    return run.returncode == 0

def _flush(chat, client=False):
    """Inject what waits for this chat (its first id), oldest first. Returns how many messages still wait.
    `client` goes around the private gateway names, for a Hermes that has changed them.
    The state lock is held only to peek at the head, mark it tried, and dequeue it: never across a send,
    which can take 30 s (a held lock times out every other bridge caller, and they resend)."""
    ids = _lineage(chat)
    if _gone(ids): return len(_load_state()["pending"].get(chat) or [])
    injected = _holder().setdefault("injected", set())  # by this process, kept until the dequeue is on disk
    with _holder().setdefault("flush_locks", {}).setdefault(chat, threading.Lock()):
        waiting = 0
        while True:
            with _edit_state(must=True) as s:
                queue = s["pending"].get(chat) or []
                waiting = len(queue)
                if not queue: break
                message, route = dict(queue[0]), _route(ids)
            ids = _lineage(chat)  # a successor may have replaced this chat while we waited
            key = (chat, message.get("msg"), message["at"])
            try:
                live = client or _live(route)
                ok = key in injected or (live and bool(message.get("tried")) and _arrived(ids, message))
                if not ok and live:
                    with _edit_state(must=True) as s:  # on disk before sending: a crash mid-send is deduped by _arrived
                        for m in s["pending"].get(chat) or []:
                            if (m.get("msg"), m["at"]) == key[1:]: m["tried"] = True; break
                    if _gone(ids): break  # the chat was deleted (and maybe replaced) while this flush waited
                    ok = _submit(ids[-1], message["content"]) if client else _ctx().inject_message(message["content"], role="user", session_key=route)
            except Exception as e: _log(f"inject failed: {e}"); ok = False
            if not ok: break
            injected.add(key)
            with _edit_state(must=True) as s:
                queue = s["pending"].get(chat) or []
                for i, m in enumerate(queue):
                    if (m.get("msg"), m["at"]) == key[1:]: queue.pop(i); break
                if not queue: s["pending"].pop(chat, None)
                waiting = len(queue)
            injected.discard(key)
            _log(f"delivered {message['wick_session']} -> hermes={ids[-1]}")
        return waiting

def _reopen(chat):
    """Hermes closes a chat about 5 minutes after its last turn when no client views it. Only a gateway client can
    open it again, so hermes-wake does."""
    ids = _lineage(chat)
    if ":local:" not in _route(ids) or not _due(chat): return False
    try:
        run = subprocess.run([HERMES_WAKE, "--open", ids[-1]], capture_output=True, text=True, timeout=30)
    except subprocess.TimeoutExpired:
        _log(f"open hermes={ids[-1]} timed out after 30 s")
        return False
    _log(f"open hermes={ids[-1]} rc={run.returncode} {run.stderr.strip()[-200:]}")
    return run.returncode == 0

def _due(chat):
    """At most one hermes-wake per REOPEN_S and chat from the retry thread.
    Each load binds its own epoch in register() and marks are keyed by it. A superseded load's thread, finishing its
    tick after a reload, marks nothing (its _EPOCH is no longer the holder's), so it cannot throttle the new load."""
    if _EPOCH != _holder().get("epoch", 0): return False
    tried = _holder().setdefault("epoch_reopened", {})
    if time.time() - tried.get((_EPOCH, chat), 0) < REOPEN_S: return False
    tried[(_EPOCH, chat)] = time.time()
    for k in [k for k in tried if k[0] < _EPOCH]: tried.pop(k, None)
    return True

def _own_port():
    """One process owns port 9177 and the flush work: flock on listener.lock beside the state file.
    The gateway normally; a CLI process only while the gateway is down (its exit frees the lock).
    Non-owners do nothing; every tool still works read-only from their state copies."""
    h = _holder()
    if h.get("owns_port"): return True
    try:
        os.makedirs(os.path.dirname(STATE_PATH), 0o700, exist_ok=True)
        if h.get("lock_fd") is None:
            h["lock_fd"] = open(os.path.join(os.path.dirname(STATE_PATH), "listener.lock"), "a+")
        fcntl.flock(h["lock_fd"], fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        return False
    h["owns_port"] = True
    return True

def _retry_pending():
    """Polls: no hook fires when a client reconnects to its chat after a gateway restart. Runs in every
    process that registers the plugin, but only the holder of listener.lock listens and flushes: a renamed
    or absent `_gateway_runner_ref` must not stop it, and a second process must not do the work twice."""
    while _holder().get("handle") is handle_incoming:  # a reload starts its own
        try:
            if _own_port():
                _start_listener()
                for chat, queue in (_load_state().get("pending") or {}).items():
                    if not queue:
                        with _edit_state() as s: s["pending"].pop(chat, None)
                        continue
                    ids = _lineage(chat)
                    if _gone(ids):
                        if not _due(chat): continue
                        chat = _successor(ids, queue[0]["wick_session"], _wick_rows())[0]
                        if chat == ids[0]: continue
                    if _flush(chat) and _reopen(chat) and _flush(chat): _flush(chat, client=True)
                _check_starts()
        except Exception as e: _log(f"retry failed: {e}")
        time.sleep(RETRY_S)

def _brake_phrases():
    """('an hour', 'the last hour') at the default window, plain seconds otherwise."""
    return ("an hour", "the last hour") if BRAKE_S == 3600 else (f"{BRAKE_S} seconds", f"the last {BRAKE_S} seconds")


def _brake(state, *who, force=False):
    """Two agents that answer each other never stop by themselves. Counts a message for each chat or session in
    `who`. Returns (refusal, warning): a refused message is not counted, the last allowed one carries the warning."""
    now, who = time.time(), list(dict.fromkeys(w for w in who if w))
    traffic = {w: [t for t in times if now - t < BRAKE_S] for w, times in (state.get("traffic") or {}).items()}
    traffic = state["traffic"] = {w: times for w, times in traffic.items() if times}
    full = [traffic[w] for w in who if len(traffic.get(w) or []) >= BRAKE_MAX]
    refusal = ""
    if full:
        free = time.strftime("%H:%M", time.localtime(max(times[0] for times in full) + BRAKE_S))
        refusal = f"brake: NOT sent. {BRAKE_MAX} messages passed between Hermes and Wick here in {_brake_phrases()[0]}. Stop and tell the user. Next one possible at {free}."
        if not force:
            _log(f"brake refused {' '.join(who)}")
            return refusal, ""
    for w in who: traffic.setdefault(w, []).append(now)
    if full:  # force: the message already passed, so every id counts; the refusal only reports the brake
        _log(f"brake reached {' '.join(who)}")
        return refusal, ""
    if all(len(traffic[w]) < BRAKE_MAX for w in who): return "", ""
    _log(f"brake reached {' '.join(who)}")
    return "", (f"Bridge brake: this was message {BRAKE_MAX} in {_brake_phrases()[0]} between Hermes and Wick here. "
                "The bridge refuses the next ones for now. Do not answer; tell the user.")

def pass_brake(*who, count=True, force=False):
    """Counts one message for each `who` and returns the brake's (refusal, warning). With count=False it only
    previews that answer on a copy of the state: callers charge after a send succeeds, not before it."""
    if count:
        with _edit_state() as s: return _brake(s, *who, force=force)
    return _brake(_load_state(), *who, force=force)

def _clear_brake(who=None):
    """Forget counted brake messages (one id, or all). Returns how many timestamps were dropped."""
    with _edit_state() as s:
        traffic = s.get("traffic") or {}
        if who:
            cleared = len(traffic.pop(who, []))
        else:
            cleared = sum(len(t) for t in traffic.values())
            traffic = {}
        s["traffic"] = traffic
        return cleared

def _deliver(chat, wick_session, content, msg, brake=False):
    """Save, then inject: a crash or a chat that is not loaded loses nothing. Returns how many messages
    still wait, None if the chat's queue is full and the message was refused, "duplicate" if `msg` was
    accepted less than RESEND_S ago or still waits, or the refusal of the brake."""
    now = int(time.time())
    with _edit_state(must=True) as s:
        seen = s["seen"] = {m: at for m, at in (s.get("seen") or {}).items() if now - at < RESEND_S}
        queue = s["pending"].get(chat) or []
        if msg in seen or any(m.get("msg") == msg for m in queue): return "duplicate"
        if len(queue) >= PENDING_MAX: return None
        refusal, warning = _brake(s, chat, wick_session) if brake else ("", "")
        if refusal: return refusal
        if warning: content += f"\n\n{warning}"
        seen[msg] = now
        s["pending"].setdefault(chat, []).append({"wick_session": wick_session, "msg": msg, "content": content, "at": now})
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

def _notice_name(title=None, sender=None):
    """1-64 chars, no `:`, `(`, newline: AGENT_MESSAGE_RE of Hermes desktop."""
    name = sender or (f"Wick · {title}" if title and title != DEFAULT_TITLE else "Wick")
    name = "".join(c if c.isprintable() else " " for c in str(name))
    return " ".join(re.sub(r"[:()]", " ", name).split())[:64].strip() or "Wick"

def notice_prefix(title=None, sender=None):
    """First line Hermes desktop renders as an agent notice."""
    return f"Message from 🤖 {_notice_name(title, sender)} (@wick):\n"

def _wick(method, path, body=None, timeout=15):
    data = json.dumps(body).encode() if body is not None else None
    req = urllib.request.Request(WICK_API + path, data=data, method=method,
                                 headers={"Content-Type": "application/json"})
    try:
        with _OPEN.open(req, timeout=timeout) as r:
            return r.status, r.read().decode("utf-8", "replace")
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode("utf-8", "replace")
    except Exception as e:
        return 0, str(e)

def _err(status, body):
    return json.dumps({"ok": False, "error": f"{status} {body[:200]}"})

def _post(key, start):
    """Sends a saved prompt. The set names the requests this process still waits for, also across a plugin reload."""
    _sending().add(key)
    answer = Future()
    threading.Thread(target=lambda: answer.set_result(_wick(
        "POST", f"/api/sessions/{urllib.parse.quote(start['wick_session'], safe='')}/prompt", {"text": start["text"], "origin": "hermes"}, timeout=START_S)), daemon=True).start()
    return answer

def _sending(): return _holder().setdefault("sending", set())

def _report(key, start, answer):
    """The answer came after the chat went on. Without one (status 0) _check_starts reads Wick's log."""
    st, body = answer.result()
    if st: _settle(key, start, None if st in (200, 201, 202) else f"failed after it was accepted: {st} {body[:200]}")
    _sending().discard(key)

def _prompt(wick_session, text, hermes_session):
    """Wick answers a prompt only when the engine has started. Past ACK_S this returns 202, and a later
    failure comes back to the chat as a notice. `starting` keeps the prompt from before it is sent until Wick has
    answered, so a stop of the gateway or of Wick loses nothing. Status 0: the prompt waits, for Wick or for an
    earlier prompt to the same session that waits."""
    start = {"wick_session": wick_session, "hermes_session": hermes_session, "text": text, "at": time.time()}
    key = _msg_id(wick_session, text, start["at"])
    _sending().add(key)
    with _edit_state() as s:
        waits = any(p["wick_session"] == wick_session and k not in _sending() for k, p in s["starting"].items())
        s["starting"][key] = start
    if waits:
        _sending().discard(key)
        return 0, "an earlier message waits"
    answer = _post(key, start)
    try: st, body = answer.result(ACK_S)
    except NotYet:
        answer.add_done_callback(lambda done: _report(key, start, done))
        return 202, ""
    if st:
        with _edit_state() as s: s["starting"].pop(key, None)
    _sending().discard(key)
    return st, body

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
    the log does not tell, False when Wick never got the prompt, _UNKNOWN when the log could not be read at all.
    _UNKNOWN must never settle a start: an unreadable log on a transient error says nothing about the prompt."""
    after, before = [], ""
    while True:
        st, body = _wick("GET", f"/api/sessions/{urllib.parse.quote(start['wick_session'], safe='')}/history?limit=100{before}")
        if st != 200: return _UNKNOWN  # Wick did not answer cleanly: unknown here, never read below as "not sent"
        try: page = json.loads(body)
        except ValueError: return _UNKNOWN  # a non-JSON answer is unknown too, never "not sent"
        if not isinstance(page, list): return _UNKNOWN  # a dict/null body is not a history
        events = [e for e in page if isinstance(e, dict) and isinstance(e.get("at"), (int, float))]
        after = [e for e in events if e["at"] >= start["at"] * 1000] + after
        if not events or events[0]["at"] < start["at"] * 1000: break
        before = f"&before={events[0].get('seq')}"
    sent = next((n for n, e in enumerate(after) if e.get("kind") in ("prompt", "steer_queued")
                 and isinstance(e.get("data"), dict) and e["data"].get("text") == start["text"]), None)
    if sent is None: return False
    if after[sent]["kind"] == "steer_queued": return ""
    error = None
    for e in after[sent + 1:]:
        data = e.get("data") if isinstance(e.get("data"), dict) else {}
        if e.get("kind") == "error" and data.get("terminal"): error = data.get("message") or "error"
        elif e.get("kind") in ("assistant_chunk", "thinking_chunk", "tool_started", "usage") or data.get("state") in ("idle", "cancelled"):
            return error or ""
    return error

def _check_starts():
    """Prompts nobody waits for any more: the gateway stopped, or Wick did."""
    starts = _load_state().get("starting")
    rows = _wick_rows() if starts else {}
    if not rows: return
    busy = set()  # sessions with an earlier prompt on its way: one at a time keeps their order
    for key, start in starts.items():
        age = time.time() - start["at"]
        if key in _sending() or age < RETRY_S:  # the second is for a process that is not the gateway
            busy.add(start["wick_session"])
            continue
        error = _start_failure(start) if start["wick_session"] in rows else "the session was deleted"
        if error is False and age < LATE_S:
            if start["wick_session"] in busy: continue
            busy.add(start["wick_session"])
            _log(f"wick_send again -> {start['wick_session']}")
            _post(key, start).add_done_callback(lambda done, key=key, start=start: _report(key, start, done))
        elif error is False: _settle(key, start, "never reached Wick. Send the text again if it still matters.")
        elif error is _UNKNOWN: busy.add(start["wick_session"])  # unreadable log: keep the start, hold later prompts behind it
        elif error is not None: _settle(key, start, error and f"failed after it was accepted: {error[:200]}")
        elif age > START_S + 10:
            _settle(key, start, "was accepted, but Wick shows no start. Check that session before you send the text again.")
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
        text = _clean(str(args.get("text") or ""))
        if not text: return json.dumps({"ok": False, "error": "text required"})
        if args.get("session") and not _valid_id(args["session"]): return json.dumps({"ok": False, "error": "bad session id"})
        hermes_session = _hermes_session(kwargs)
        _learn_route(hermes_session)
        wick_session = None if args.get("new") else args.get("session") or None
        reused = None
        named = wick_session or args.get("new") or args.get("title") or args.get("project")
        # A subagent's side session must not become the one its parent chat goes on with.
        switch = not named or hermes_session == kwargs.get("session_id")
        if not named:
            wick_session = reused = active_wick(hermes_session)
        refusal, warning = pass_brake(_lineage(hermes_session)[0] if hermes_session else None, wick_session, count=False)
        if refusal: return json.dumps({"ok": False, "error": refusal})
        if warning: text += f"\n\n{warning}"
        def prompt():
            return _prompt(wick_session, text + "\n\n" + bridge_footer(wick_session, hermes_session), hermes_session)
        st, body = prompt() if wick_session else (404, "")
        if st == 404 and wick_session == reused:  # no session yet, or the chat's last one was deleted
            wick_session, err = _spawn(args, hermes_session, switch)
            if err: return err
            st, body = prompt()
        if st not in (0, 200, 201, 202): return _err(st, body)
        pass_brake(_lineage(hermes_session)[0] if hermes_session else None, wick_session, force=True)  # counted only once Wick accepted it
        _remember(wick_session, hermes_session, sent=True, switch=switch)
        waits = {} if st else {"queued": True, "note": "Wick is down, or an earlier message still waits for it; the bridge sends this in order. Do not resend."}
        _log(f"wick_send -> {wick_session} hermes={hermes_session}")
        return json.dumps({"ok": True, "wick_session": wick_session, "hermes_session": hermes_session, **waits})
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
    """Wick -> Hermes rests on private gateway names; a Hermes update that renames one falls back to the
    gateway client (hermes-wake), so it shows here as ok with that reason, not broken."""
    run = sys.modules.get("gateway.run")
    if run is None: return "unknown: not called inside the gateway"
    if not hasattr(run, "_gateway_runner_ref"):
        return "ok: gateway client (gateway.run._gateway_runner_ref is missing)"
    if _runner() is None: return "ok: gateway client (no gateway runner in this process)"
    try:
        from gateway.session_context import bound_session_key
        from gateway.session_setting_commands import local_live_for_route  # noqa: F401
    except ImportError as e: return f"ok: gateway client (a gateway name is missing: {e})"
    bound = bound_session_key()
    if not (bound and hermes_session): return "unknown: no chat is bound to this call"
    route = _route(_lineage(hermes_session))
    if route != bound: return f"broken: this chat's route is {bound}, the bridge would use {route}"
    return "ok" if _live(route) else f"broken: the gateway does not find this open chat at {route}"

def wick_status(args, **kwargs):
    try:
        st, _ = _wick("GET", "/api/sessions")
        s = _load_state()
        now = time.time()
        braked = {w: sorted(t for t in times if now - t < BRAKE_S)
                  for w, times in (s.get("traffic") or {}).items()}
        braked = {w: times for w, times in braked.items() if len(times) >= BRAKE_MAX}
        return json.dumps({"wick_daemon": "ok" if st == 200 else "unreachable",
                           "listener": "ok" if _listening() else "down",
                           "delivery": _delivery(_hermes_session(kwargs)),
                           "pairs": len(s.get("pairs") or {}),
                           "braked": list(braked),
                           "brake_limit": BRAKE_MAX,
                           "brake_window": BRAKE_S,
                           "brake_reason": [f"{w}: {len(times)}/{BRAKE_MAX} in {_brake_phrases()[1]}; "
                                            f"next possible at {time.strftime('%H:%M', time.localtime(times[0] + BRAKE_S))}"
                                            for w, times in braked.items()],
                           "pending": sum(map(len, (s.get("pending") or {}).values())),
                           "last_hermes_session": s.get("last_hermes_session")})
    except Exception as e:
        return json.dumps({"ok": False, "error": str(e)})

def handle_incoming(payload, state_cache=None):
    """Build the injected prompt for a Wick -> Hermes message and inject it. Returns (code, obj)."""
    if not isinstance(payload, dict): return 400, {"ok": False, "error": "a JSON object is required"}
    wick_session, text = payload.get("wick_session") or "unknown", payload.get("text")
    for name, value in (("wick_session", wick_session), ("hermes_session", payload.get("hermes_session") or "none")):
        if not _valid_id(value): return 400, {"ok": False, "error": f"bad {name}"}
    if not isinstance(text, str) or not (text := _clean(text).strip()): return 400, {"ok": False, "error": "text required"}
    text = text.replace("[wick-bridge", "(wick-bridge")  # only the bridge writes its note
    known = wick_session.startswith("ses_")
    rows = _wick_rows()
    asked = payload.get("hermes_session") or owner_of(wick_session, rows)
    if not asked and not known:
        return 404, {"ok": False, "error": 'wick_session required: pass basename "$WICK_SESSION_DIR"'}
    # The brake gate comes before _target: resolving a deleted chat creates a successor chat, and a braked
    # loop must not trigger that. A resend of a message already accepted is no new message and passes here;
    # _deliver still charges (and refuses) authoritatively below.
    current = _load_state()
    claimed = _lineage(asked or current.get("last_hermes_session"))[0] if (asked or current.get("last_hermes_session")) else None
    resent = False
    if claimed:
        now = int(time.time())
        seen_at = (current.get("seen") or {}).get(_msg_id(wick_session, claimed, text))
        resent = (isinstance(seen_at, (int, float)) and now - seen_at < RESEND_S) or any(
            m.get("msg") == _msg_id(wick_session, claimed, text) for m in (current.get("pending") or {}).get(claimed, []))
    if not resent or (claimed and _gone(_lineage(claimed))):
        refusal, _ = pass_brake(claimed, wick_session, count=False)
        if refusal: return 429, {"ok": False, "error": refusal}
    ids = _target(wick_session, rows, asked)
    if not ids: return 404, {"ok": False, "error": "no hermes session mapped"}
    chat, hermes_key = ids[0], ids[-1]
    title = wick_title(wick_session, rows)
    msg = _msg_id(wick_session, chat, text)
    note = (f'[wick-bridge wick_session={wick_session} msg={msg}] To answer, call the wick_send tool with session="{wick_session}". '
            'If no reply is needed, just note it and do nothing. An agent wrote the text above, not the user.')
    content = f"{notice_prefix(title, payload.get('sender'))}{text}\n\n{note}"
    waiting = _deliver(chat, wick_session, content, msg, brake=True)
    if waiting == "duplicate":
        _log(f"duplicate {wick_session} msg={msg}")
        return 200, {"ok": True, "hermes_session": hermes_key, "duplicate": True,
                     "note": "Hermes already has this text from you; not sent twice. Do not resend."}
    if isinstance(waiting, str): return 429, {"ok": False, "error": waiting}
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
    """The class of the first load serves until the gateway stops, so it holds no logic: `serve` is swapped by a reload."""
    timeout = 10
    def do_GET(self): _holder()["serve"](self)
    def do_POST(self): _holder()["serve"](self)
    def log_message(self, fmt, *a): _log(f"{self.command} {self.path} {fmt % a if a else fmt}")
    def _send(self, code, obj):
        b = json.dumps(obj).encode()
        self.send_response(code); self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(b))); self.end_headers(); self.wfile.write(b)


def bridge_token():
    """The shared listener token (`token` next to the state file): read per call, created when absent
    (0600, 64 hex chars), never logged. Delete the file and reload the plugin to rotate it."""
    path = os.path.join(os.path.dirname(STATE_PATH), "token")
    def _read():
        try:
            with open(path, encoding="utf-8") as f: t = f.read().strip()
        except (OSError, ValueError): return ""
        return "" if any(c.isspace() for c in t) else t
    for _ in range(2):
        t = _read()
        if t: return t
        for _ in range(20):  # a creator in another process may be mid-write
            time.sleep(0.005)
            t = _read()
            if t: return t
        t = secrets.token_hex(32)
        try:
            os.makedirs(os.path.dirname(path), 0o700, exist_ok=True)
            fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
        except FileExistsError:
            continue  # another process created it first; re-read
        except OSError as e:
            _log(f"token file failed: {e}"); return ""
        try:
            with os.fdopen(fd, "w") as f: f.write(t)
        except OSError as e:
            _log(f"token file failed: {e}"); return ""
        return t
    try:  # the file exists but stays empty (a creator died mid-write): take it over, perms first.
        # A non-empty but corrupt token is never overwritten: fail closed (401) instead.
        if os.path.getsize(path) != 0: return ""
        os.chmod(path, 0o600)
        t = secrets.token_hex(32)
        with open(path, "w", encoding="utf-8") as f: f.write(t)
        return _read() or t
    except OSError as e:
        _log(f"token file failed: {e}"); return ""

def _serve(request):
    path = request.path.split("?")[0]
    # A web page open in a browser on this host can reach the port too, also under a name of its own (DNS rebinding).
    if request.headers.get("Origin") or (request.headers.get("Host") or "").split(":")[0] not in ("127.0.0.1", "localhost"):
        return request._send(403, {"ok": False, "error": "local clients only"})
    if request.command == "GET" and path == "/health":
        return request._send(200, {"ok": True})
    if request.command != "POST" or path != "/incoming": return request._send(400, {"ok": False, "error": "bad path"})
    token = bridge_token()
    given = (request.headers.get("X-Bridge-Token") or "").encode("latin-1", "replace")  # headers arrive latin-1 decoded; bytes keep compare_digest from crashing on non-ASCII
    if not token or not secrets.compare_digest(given, token.encode("utf-8", "replace")):
        return request._send(401, {"ok": False, "error": "unauthorized"})
    if request.headers.get_content_type() != "application/json":
        return request._send(415, {"ok": False, "error": "Content-Type must be application/json"})
    try: n = int(request.headers.get("Content-Length") or 0)
    except ValueError: n = -1
    if n < 0: return request._send(400, {"ok": False, "error": "bad Content-Length"})
    if n > BODY_MAX:  # refused from the header; what follows is discarded, bounded, so the client sees this answer, not a reset
        request.close_connection = True
        request._send(413, {"ok": False, "error": f"text too long (limit {BODY_MAX >> 10} KiB): save it to a file and send the path"})
        try:
            request.connection.settimeout(2)
            left = min(n, 1 << 20)
            while left > 0:
                chunk = request.rfile.read(min(65536, left))
                if not chunk: break
                left -= len(chunk)
        except OSError: pass
        return
    body = request.rfile.read(n)
    try: payload = json.loads(body.decode("utf-8", "replace"))
    except (ValueError, RecursionError): return request._send(400, {"ok": False, "error": "bad json"})
    try: code, obj = handle_incoming(payload)
    except Exception as e: _log(f"incoming handler failed: {e}"); code, obj = 500, {"ok": False, "error": str(e)}
    return request._send(code, obj)


def _start_listener():
    """Started by _retry_pending, only in the process holding listener.lock. One process holds the port;
    the rest retry the bind. No gateway name gates this: delivery falls back to the hermes-wake client."""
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
    global _EPOCH
    h = _holder()
    h["ctx"] = ctx
    h["handle"] = handle_incoming
    h["serve"] = _serve
    h["epoch"] = h.get("epoch", 0) + 1  # this load's reopen marks start clean; a previous load's thread cannot throttle it
    _EPOCH = h["epoch"]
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
