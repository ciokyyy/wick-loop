#!/usr/bin/env python3
"""MCP stdio server: hermes_send / hermes_status via Hermes wick-bridge listener. Stdlib only."""
import json, os, sys, urllib.error, urllib.request

BASE = os.environ.get("HERMES_BRIDGE_URL", "http://127.0.0.1:9177").rstrip("/")
TOKEN_PATH = os.path.join(os.environ.get("HERMES_HOME") or "/root/.hermes", "wick-bridge", "token")

_OPEN = urllib.request.build_opener(urllib.request.ProxyHandler({}))  # loopback only: never via a proxy env


_MISSING_LOGGED = False

def _token():
    global _MISSING_LOGGED
    try:
        with open(TOKEN_PATH, encoding="utf-8") as f: t = f.read().strip()
    except FileNotFoundError:
        if not _MISSING_LOGGED:
            _MISSING_LOGGED = True
            print(f"hermes_bridge_mcp: no listener token at {TOKEN_PATH}; run hermes-bridge/install.sh or reload the Hermes plugin (sends fail closed)", file=sys.stderr, flush=True)
        return ""
    except (OSError, ValueError): return ""
    return "" if any(c.isspace() for c in t) else t  # a corrupt token fails closed, never into a header or an error

def _http(method, path, body=None, timeout=10):
    data = json.dumps(body, ensure_ascii=False).encode("utf-8", "replace") if body is not None else None
    t = _token() if body is not None else ""  # the token goes only on the POST that needs it, never on /health
    req = urllib.request.Request(BASE + path, data=data, method=method,
                                 headers={"Content-Type": "application/json", **({"X-Bridge-Token": t} if t else {})})
    try:
        with _OPEN.open(req, timeout=timeout) as r:
            return r.status, r.read().decode("utf-8", "replace")
    except urllib.error.HTTPError as e:
        return e.code, e.read().decode("utf-8", "replace")
    except Exception as e:
        return 0, str(e).replace(t, "<redacted>") if t else str(e)

def _text(t, is_error=False):
    return {"content": [{"type": "text", "text": t}], "isError": is_error}

TOOLS = [
    {"name": "hermes_send", "description": "Send a message to the paired Hermes session (wakes Hermes).",
     "inputSchema": {"type": "object", "properties": {
        "text": {"type": "string"},
        "wick_session": {"type": "string"},
        "hermes_session": {"type": "string"}}, "required": ["text"]}},
    {"name": "hermes_status", "description": "Check Hermes wick-bridge listener health.",
     "inputSchema": {"type": "object", "properties": {}}},
]

def _call(params):
    name = (params or {}).get("name")
    args = (params or {}).get("arguments") or {}
    if not isinstance(args, dict): args = {}
    if name == "hermes_status":
        st, body = _http("GET", "/health", timeout=10)
        if st == 200: return _text(body)
        return _text(json.dumps({"ok": False, "error": f"{st} {body[:200]}"}), True)
    if name == "hermes_send":
        text = args.get("text")
        if not isinstance(text, str) or not text:
            return _text(json.dumps({"ok": False, "error": "text required"}), True)
        if not _token() and not os.path.isfile(TOKEN_PATH):
            return _text(json.dumps({"ok": False, "error": f"no listener token at {TOKEN_PATH}; run hermes-bridge/install.sh or reload the Hermes plugin"}), True)
        wick = args.get("wick_session") or os.path.basename(os.environ.get("WICK_SESSION_DIR", "").rstrip("/")) or "unknown"
        payload = {"wick_session": wick, "text": text}
        if args.get("hermes_session"): payload["hermes_session"] = args["hermes_session"]
        st, body = _http("POST", "/incoming", payload, timeout=10)
        if st == 200: return _text(body)
        return _text(json.dumps({"ok": False, "error": f"{st} {body[:200]}"}), True)
    return _text(json.dumps({"ok": False, "error": f"unknown tool {name}"}), True)

def main():
    for line in sys.stdin:
        line = line.strip()
        if not line: continue
        try: req = json.loads(line)
        except Exception:
            print(json.dumps({"jsonrpc": "2.0", "id": None, "error": {"code": -32700, "message": "parse error"}}), flush=True); continue
        if not isinstance(req, dict):
            print(json.dumps({"jsonrpc": "2.0", "id": None, "error": {"code": -32600, "message": "invalid request"}}), flush=True); continue
        rid = req.get("id"); method = req.get("method"); params = req.get("params")
        if not isinstance(params, dict): params = {}
        if method == "notifications/initialized" or (isinstance(method, str) and method.startswith("notifications/")):
            continue
        if rid is None: continue
        if method == "initialize":
            result = {"protocolVersion": params.get("protocolVersion") or "2024-11-05",
                      "capabilities": {"tools": {}},
                      "serverInfo": {"name": "hermes-bridge", "version": "0.1.0"}}
        elif method == "ping":
            result = {}
        elif method == "tools/list":
            result = {"tools": TOOLS}
        elif method == "tools/call":
            try: result = _call(params)
            except Exception as e: result = _text(json.dumps({"ok": False, "error": str(e)}), True)
        else:
            print(json.dumps({"jsonrpc": "2.0", "id": rid, "error": {"code": -32601, "message": f"method not found: {method}"}}), flush=True); continue
        print(json.dumps({"jsonrpc": "2.0", "id": rid, "result": result}), flush=True)

if __name__ == "__main__":
    main()
