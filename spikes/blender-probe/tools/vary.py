"""Temporary: runs beside each other and beside a browser."""
import ctypes, http.server, pathlib, subprocess, sys, tempfile, threading, time
blender = pathlib.Path(sys.argv[1])
python = next(blender.parent.glob("*/python/bin/python.exe"))
new = (pathlib.Path(__file__).parents[1] / "wall.py").read_text()
old = (pathlib.Path(__file__).parent / "wall_old.py").read_text().replace("(None, CREATE_ONLY, GENERIC_ALL", "(None, 0, GENERIC_ALL")
came = []
class Page(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        came.append(self.path); self.send_response(200); self.send_header("Content-Type", "text/html"); self.end_headers()
        if self.path.startswith("/page"): self.wfile.write(b"<script>fetch('/ran-" + self.path[6:].encode() + b"')</script>")
    def log_message(self, *a): pass
server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Page)
threading.Thread(target=server.serve_forever, daemon=True).start()
edge = next(p for p in (pathlib.Path("C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe"), pathlib.Path("C:/Program Files/Microsoft/Edge/Application/msedge.exe")) if p.exists())
def browse(name):
    return subprocess.Popen([edge, "--no-first-run", f"--user-data-dir={tempfile.mkdtemp()}", f"http://127.0.0.1:{server.server_port}/page-{name}"])
def stop(p): subprocess.run(["taskkill", "/f", "/t", "/pid", str(p.pid)], capture_output=True); time.sleep(3)
u = ctypes.WinDLL("user32"); KIND = ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_wchar_p, ctypes.c_void_p)
def every():
    names = []; u.EnumWindowStationsW(KIND(lambda n, _: names.append(n) or True), None); return names
def start(code, words):
    room = pathlib.Path(tempfile.mkdtemp(dir=pathlib.Path.home())); (room / "out").mkdir(); (room / "tmp").mkdir()
    return subprocess.Popen([python, "-I", "-c", code, room, "1", "8", *words], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
own = "import time;print('INSIDE',flush=True);time.sleep(%d)"
draw = [blender, "--background", "--factory-startup", "--python-expr", "import bpy,time;s=bpy.context.scene;s.render.engine='CYCLES';s.cycles.samples=1;s.render.resolution_x=64;bpy.ops.render.render();print('INSIDE',flush=True);time.sleep(5)"]
def told(runs): return [[l for l in r.communicate()[0].splitlines() if "INSIDE" in l or "RAN" in l or "rror" in l] for r in runs]
print("at first", every(), flush=True)
for title, code in (("new", new), ("old", old)):
    print(title, "one", told([start(code, draw)]), every(), flush=True)
    runs = [start(code, draw)]; time.sleep(2); runs.append(start(code, draw))
    print(title, "two at once", told(runs), every(), flush=True)
    run = start(code, [python, "-I", "-c", own % 30]); time.sleep(3)
    b = browse(title + "-second"); time.sleep(20)
    print(title, "a browser opened after", came, every(), flush=True)
    stop(b); told([run]); print(title, "left", every())
    b = browse(title + "-first"); time.sleep(15)
    print(title, "a browser opened before", every(), told([start(code, draw)]), came, flush=True)
    stop(b)
