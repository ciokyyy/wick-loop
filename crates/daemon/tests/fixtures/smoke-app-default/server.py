import http.server
import json
import os
import pathlib
import time
import traceback
import urllib.error
import urllib.parse
import urllib.request

PORT = int(os.environ["WICK_PLUGIN_PORT"])
TOKEN = os.environ.get("WICK_PLUGIN_TOKEN", "")
HOST_API = os.environ["WICK_HOST_API"]
APP_JS = (pathlib.Path(__file__).parent / "ui" / "app.mjs").read_bytes()


def call(method, path, payload=None):
    data = None if payload is None else json.dumps(payload).encode()
    headers = {"Authorization": f"Bearer {TOKEN}"}
    if data is not None:
        headers["Content-Type"] = "application/json"
    req = urllib.request.Request(HOST_API + path, data=data, headers=headers, method=method)
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            raw = resp.read().decode()
            return resp.status, json.loads(raw) if raw else {}
    except urllib.error.HTTPError as err:
        raw = err.read().decode()
        return err.code, json.loads(raw) if raw else {}


def run_smoke(coding_session_id, model):
    status, created = call("POST", "/sessions", {"title": "Smoke App Run", "model": model})
    assert status == 201, f"create failed: {status} {created}"
    sid = created["id"]

    status, body = call("POST", f"/sessions/{sid}/prompt", {"text": "hello smoke"})
    assert status == 200, f"prompt failed: {status} {body}"

    status, body = call("POST", f"/sessions/{sid}/steer", {"text": "follow up"})
    assert status == 200, f"steer failed: {status} {body}"

    deadline = time.monotonic() + 10.0
    events = {}
    archive_status = 0
    while time.monotonic() < deadline:
        status, detail = call("GET", f"/sessions/{sid}")
        assert status == 200, f"detail failed: {status} {detail}"
        state = (detail.get("status") or {}).get("state")
        status, events = call("GET", f"/sessions/{sid}/events?tail=50")
        assert status == 200, f"events failed: {status} {events}"
        if state == "idle" and len(events.get("events", [])) >= 2:
            archive_status, _ = call("POST", f"/sessions/{sid}/archive")
            if archive_status == 200:
                break
        time.sleep(0.01)
    else:
        archive_status, archive_body = call("POST", f"/sessions/{sid}/archive")
        assert archive_status == 200, f"archive failed: {archive_status} {archive_body}"

    coding_get_status, _ = call("GET", f"/sessions/{coding_session_id}")
    coding_prompt_status, _ = call(
        "POST", f"/sessions/{coding_session_id}/prompt", {"text": "forbidden"}
    )
    return {
        "sessionId": sid,
        "eventsCount": len(events.get("events", [])),
        "archiveStatus": archive_status,
        "codingGetStatus": coding_get_status,
        "codingPromptStatus": coding_prompt_status,
    }


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def send_json(self, code, payload):
        raw = json.dumps(payload).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def do_GET(self):
        path = urllib.parse.urlsplit(self.path).path
        if path == "/health":
            self.send_json(200, {"ok": True})
        elif path == "/ui/app.mjs":
            self.send_response(200)
            self.send_header("Content-Type", "text/javascript; charset=utf-8")
            self.send_header("Content-Length", str(len(APP_JS)))
            self.end_headers()
            self.wfile.write(APP_JS)
        else:
            self.send_response(404)
            self.send_header("Content-Length", "0")
            self.end_headers()

    def do_POST(self):
        parsed = urllib.parse.urlsplit(self.path)
        if parsed.path == "/smoke/drive":
            try:
                qs = urllib.parse.parse_qs(parsed.query)
                length = int(self.headers.get("Content-Length", "0"))
                body = json.loads(self.rfile.read(length).decode() or "{}") if length else {}
                coding_sid = body.get("codingSessionId") or qs["codingSessionId"][0]
                model = body.get("model") or qs["model"][0]
                self.send_json(200, run_smoke(coding_sid, model))
            except Exception as exc:
                self.send_json(500, {"error": str(exc), "trace": traceback.format_exc()})
        else:
            self.send_response(404)
            self.send_header("Content-Length", "0")
            self.end_headers()


http.server.ThreadingHTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
