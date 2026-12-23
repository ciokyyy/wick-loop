import http.server
import os
import pathlib
import urllib.parse

PORT = int(os.environ["WICK_PLUGIN_PORT"])
APP_JS = (pathlib.Path(__file__).parent / "ui" / "app.mjs").read_bytes()


class Handler(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        path = urllib.parse.urlsplit(self.path).path
        if path == "/health":
            body = b'{"ok":true}'
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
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


http.server.HTTPServer(("127.0.0.1", PORT), Handler).serve_forever()
