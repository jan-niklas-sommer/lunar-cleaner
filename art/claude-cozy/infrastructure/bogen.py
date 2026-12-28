"""Bildboegen aus echten GLBs. viele([(ziel, zeilen, ansichten, {optionen}), ...]); Pfade relativ zu art/. Ein Browser ohne Fenster arbeitet alle Auftraege ab."""
import http.server, json, os, queue, subprocess, tempfile, threading, functools
HERE = os.path.dirname(os.path.abspath(__file__)); ART = os.path.dirname(os.path.dirname(HERE))
CH = next((p for p in (r'C:\Program Files\Google\Chrome\Application\chrome.exe', r'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe') if os.path.exists(p)), 'chrome')
def viele(jobs, frist=100):
    Qj, Qf = queue.Queue(), queue.Queue()
    for i, j in enumerate(jobs): Qj.put(dict(id=i, spec=dict(zeilen=j[1], ansichten=j[2], **(j[3] if len(j) > 3 else {}))))
    class H(http.server.SimpleHTTPRequestHandler):
        def log_message(self, *a): pass
        def do_GET(self):
            if self.path != '/auftrag': return super().do_GET()
            try: b = json.dumps(Qj.get(timeout=5)).encode()
            except queue.Empty: b = b'null'
            self.send_response(200); self.send_header('Content-Length', str(len(b))); self.end_headers(); self.wfile.write(b)
        def do_POST(self):
            b = self.rfile.read(int(self.headers.get('Content-Length', 0))); Qf.put((self.path, b)); self.send_response(200); self.send_header('Content-Length', '0'); self.end_headers()
    s = http.server.ThreadingHTTPServer(('127.0.0.1', 0), functools.partial(H, directory=ART)); s.daemon_threads = True; threading.Thread(target=s.serve_forever, daemon=True).start()
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as t:
        p = subprocess.Popen([CH, '--headless=new', '--no-first-run', f'--user-data-dir={t}', '--remote-debugging-port=0', f'http://127.0.0.1:{s.server_address[1]}/claude-cozy/infrastructure/bogen.html'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            for _ in jobs:
                w, b = Qf.get(timeout=frist)
                if 'fertig?' not in w or 'fehler' in w: raise RuntimeError(b.decode()[:900])
                ziel = jobs[int(w.split('?')[1])][0]; os.makedirs(os.path.dirname(os.path.abspath(ziel)), exist_ok=True)
                if ziel.endswith('.jpg'):
                    import io; from PIL import Image; Image.open(io.BytesIO(b)).convert('RGB').save(ziel, quality=86)
                else: open(ziel, 'wb').write(b)
        finally: p.terminate(); p.wait(20); s.shutdown()
