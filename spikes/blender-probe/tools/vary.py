"""Temporary: does a page asked for from the wall ever open?"""
import http.server, pathlib, subprocess, sys, tempfile, threading, time
blender = pathlib.Path(sys.argv[1])
python = next(blender.parent.glob("*/python/bin/python.exe"))
wall = (pathlib.Path(__file__).parents[1] / "wall.py").read_text()
came = []
class Page(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        came.append(self.path); self.send_response(200); self.end_headers()
    def log_message(self, *a): pass
server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Page)
threading.Thread(target=server.serve_forever, daemon=True).start()
port = server.server_port
inside = r'''
import ctypes, os, sys, time
where, port = sys.argv[1], sys.argv[2]
shell = ctypes.WinDLL("shell32", use_last_error=True)
class Info(ctypes.Structure):
    _fields_ = [("cb", ctypes.c_uint32), ("mask", ctypes.c_uint32), ("hwnd", ctypes.c_void_p), ("verb", ctypes.c_wchar_p), ("file", ctypes.c_wchar_p),
        ("words", ctypes.c_wchar_p), ("dir", ctypes.c_wchar_p), ("show", ctypes.c_int), ("app", ctypes.c_void_p), ("idlist", ctypes.c_void_p),
        ("cls", ctypes.c_wchar_p), ("key", ctypes.c_void_p), ("hot", ctypes.c_uint32), ("icon", ctypes.c_void_p), ("process", ctypes.c_void_p)]
def launch(uri):
    com = ctypes.WinDLL("combase")
    com.RoInitialize(1)
    def text(s):
        h = ctypes.c_void_p(); com.WindowsCreateString(ctypes.c_wchar_p(s), len(s), ctypes.byref(h)); return h
    def factory(name, iid):
        g = (ctypes.c_byte * 16)(); ctypes.WinDLL("ole32").IIDFromString(ctypes.c_wchar_p(iid), g)
        p = ctypes.c_void_p(); r = com.RoGetActivationFactory(text(name), g, ctypes.byref(p)); assert r == 0, hex(r & 0xFFFFFFFF); return p
    def call(p, n, *a):
        f = ctypes.cast(ctypes.cast(p, ctypes.POINTER(ctypes.c_void_p))[0], ctypes.POINTER(ctypes.c_void_p))[n]
        r = ctypes.WINFUNCTYPE(ctypes.c_long, ctypes.c_void_p, *[ctypes.c_void_p] * len(a))(f)(p, *a); assert r == 0, hex(r & 0xFFFFFFFF)
    made, back = ctypes.c_void_p(), ctypes.c_void_p()
    call(factory("Windows.Foundation.Uri", "{44A9796F-723E-4FDF-A218-033E75B0C084}"), 6, text(uri), ctypes.byref(made))
    call(factory("Windows.System.Launcher", "{277151C3-9E3E-42F6-91A4-5DFDEB232451}"), 8, made, ctypes.byref(back))
    time.sleep(8)
    return "asked"
def shellex(uri, app=None):
    info = Info(); info.cb = ctypes.sizeof(info); info.mask = 0x40 | 0x100 | 0x400; info.file = uri; info.show = 1
    if app: info.file, info.words = app, uri
    ok = shell.ShellExecuteExW(ctypes.byref(info))
    return ok, ctypes.get_last_error(), info.app, info.process
for name, ask in (
    ("startfile", lambda u: os.startfile(u)), ("shellex", shellex), ("edge", lambda u: shellex("microsoft-edge:" + u)),
    ("edge-exe", lambda u: shellex(u, "msedge.exe")), ("launcher", launch), ("settings", lambda u: shellex("ms-settings:display")),
):
    try: said = ask(f"http://127.0.0.1:{port}/{where}-{name}")
    except BaseException as e: said = repr(e)
    print("INSIDE", name, said, flush=True)
time.sleep(3)
'''
CHILD = ("        (CHILD_PROCESS, Number(1)),\n", "")
LEAST = ("        (EVERY_PACKAGE, Number(1)),\n", "")
def programs():
    done = subprocess.run(["tasklist", "/fo", "csv", "/nh"], capture_output=True, text=True).stdout
    return {tuple(line.split('","')[:2]) for line in done.splitlines()}
for name, apart, changes in (("wall", 1, []), ("desktop", 0, []), ("ordinary", 1, [LEAST]), ("ordinary-desktop", 0, [LEAST]), ("open", None, [])):
    code = wall
    for old, new in changes:
        assert old in code; code = code.replace(old, new)
    room = pathlib.Path(tempfile.mkdtemp(dir=pathlib.Path.home()))
    (room / "out").mkdir(); (room / "tmp").mkdir()
    words = [python, "-I", "-c", inside, name, str(port)]
    before = programs()
    done = subprocess.run(words if apart is None else [python, "-I", "-c", code, room, str(apart), *words], capture_output=True, text=True, timeout=120)
    time.sleep(25)
    print(f"== {name}\n{done.stdout}{done.stderr}\n  new programs: {sorted({p[0] for p in programs() - before})}\n  came so far: {came}", flush=True)
time.sleep(30)
print("in the end:", came)
