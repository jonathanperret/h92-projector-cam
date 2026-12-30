#!/usr/bin/env python3
"""Local server for the emulator page: emulator/serve.py [--port 8692]

Serves web/ and the dumps that the emulator needs, on 127.0.0.1 only. /__reload is a server-sent event stream with a
fingerprint of web/, sent again whenever it changes; the page then reloads itself. Python standard library only. Stop it with Ctrl-C.
"""
import argparse
import hashlib
import time
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

WEB = Path(__file__).resolve().parent / "web"
DUMPS = WEB.parent.parent / "dumps"
REFERENCE = WEB.parent.parent / "docs" / "site" / "book"
SERVED_DUMPS = ("bootrom.bin", "flash.bin", "flash-identity.bin")
POLL_SECONDS = 0.3


def fingerprint():
    h = hashlib.sha1()
    for p in sorted(WEB.rglob("*")):
        try:
            st = p.stat()
        except OSError:
            continue
        if p.is_file():
            h.update(f"{p}\0{st.st_size}\0{st.st_mtime_ns}\n".encode())
    return h.hexdigest()[:16]


class Handler(SimpleHTTPRequestHandler):
    extensions_map = {**SimpleHTTPRequestHandler.extensions_map, ".wasm": "application/wasm", ".js": "text/javascript"}

    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(WEB), **kwargs)

    def translate_path(self, path):
        for name in SERVED_DUMPS:
            if path == "/dumps/" + name:
                return str(DUMPS / name)
        if path.startswith("/reference/"):   # as `mdbook build docs/site` left it
            self.directory = str(REFERENCE)
            path = path.removeprefix("/reference")
        return super().translate_path(path)

    def end_headers(self):
        self.send_header("Cache-Control", "no-store")
        super().end_headers()

    def allowed(self):
        """Refuses other host names, so that no web site can reach the dumps through a name that it points here."""
        if self.headers.get("Host", "").rsplit(":", 1)[0] in ("127.0.0.1", "localhost"):
            return True
        self.send_error(403)
        return False

    def do_HEAD(self):
        if self.allowed():
            super().do_HEAD()

    def do_GET(self):
        if not self.allowed():
            return
        if self.path == "/__reload":
            self.reload_stream()
        else:
            super().do_GET()

    def reload_stream(self):
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.end_headers()
        last, sent = None, 0.0
        try:
            while True:
                now = fingerprint()
                if now != last or time.monotonic() - sent > 15:   # sent again now and then, to notice a closed tab
                    self.wfile.write(f"data: {now}\n\n".encode())
                    self.wfile.flush()
                    last, sent = now, time.monotonic()
                time.sleep(POLL_SECONDS)
        except OSError:
            pass

    def log_message(self, format, *args):
        pass


class Server(ThreadingHTTPServer):
    daemon_threads = True


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--port", type=int, default=8692)
    port = parser.parse_args().port
    if not (WEB / "h92.wasm").exists():
        print("web/h92.wasm is missing: run ./build-web.sh")
    print(f"http://127.0.0.1:{port}/", flush=True)
    try:
        Server(("127.0.0.1", port), Handler).serve_forever()
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
