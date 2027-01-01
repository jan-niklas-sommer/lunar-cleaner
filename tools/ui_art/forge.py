"""Rendert die ALW-Symbole aus echten Spielmodellen und eigener Geometrie.

python -B tools/ui_art/forge.py <seite.html> <zielordner> [parameter]
Die Seite zeichnet im Headless-Chrome und schickt fertige PNGs per POST an
diesen lokalen Prozess. Kein Spielbuild, keine Python-Zusatzpakete.
three.js 0.170.0 (MIT) wird nur fuer diesen Werkzeuglauf geladen.
"""
import http.server, os, pathlib, re, subprocess, sys, tempfile, threading

REPO = pathlib.Path(__file__).resolve().parents[2]
CHROME = [r"C:\Program Files\Google\Chrome\Application\chrome.exe",
          r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"]
NAME = re.compile(r"[a-z0-9][a-z0-9_-]*\.(png|jpg)\Z")


def main():
    page, out = sys.argv[1], pathlib.Path(sys.argv[2]).resolve()
    query = sys.argv[3] if len(sys.argv) > 3 else ""
    out.mkdir(parents=True, exist_ok=True)
    done, failed = threading.Event(), threading.Event()

    class H(http.server.SimpleHTTPRequestHandler):
        def __init__(self, *a):
            super().__init__(*a, directory=str(REPO))

        def log_message(self, *_):
            pass

        def send_error(self, code, *a, **k):
            if "favicon" not in self.path:
                print(f"FEHLER {code}: {self.path}", flush=True)
                failed.set()
                done.set()
            super().send_error(code, *a, **k)

        def do_POST(self):
            data = self.rfile.read(int(self.headers["Content-Length"]))
            name = self.path.lstrip("/")
            self.send_response(204)
            self.end_headers()
            if name == "done":
                done.set()
            elif name == "log":
                print(data.decode("utf-8", "replace"), flush=True)
                if data.startswith(b"FEHLER"):
                    failed.set()
                    done.set()
            elif NAME.fullmatch(name):
                (out / name).write_bytes(data)
                print(f"{name}: {len(data)} Bytes", flush=True)

    srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    exe = next(p for p in CHROME if os.path.isfile(p))
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as profile:
        p = subprocess.Popen([exe, "--headless=new", "--use-angle=d3d11", "--enable-unsafe-swiftshader",
            "--no-first-run", f"--user-data-dir={profile}", "--window-size=800,600",
            f"http://127.0.0.1:{srv.server_port}/tools/ui_art/{page}?{query}"],
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        ok = done.wait(60) and not failed.is_set()
        p.terminate()
        p.wait()
    sys.exit(0 if ok else "Abgebrochen, Ausgabe unvollstaendig")


main()
