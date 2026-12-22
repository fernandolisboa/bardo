"""Temporary: which part of wall.py keeps Blender from starting."""
import pathlib, subprocess, sys, tempfile
blender = pathlib.Path(sys.argv[1])
python = next(blender.parent.glob("*/python/bin/python.exe"))
wall = (pathlib.Path(__file__).parents[1] / "wall.py").read_text()
own_code = "import ctypes;b=ctypes.create_unicode_buffer(99);u=ctypes.windll.user32;u.GetProcessWindowStation.restype=ctypes.c_void_p;u.GetUserObjectInformationW(ctypes.c_void_p(u.GetProcessWindowStation()),2,b,198,None);print('INSIDE',b.value,flush=True)"
CONSOLE = ("UNICODE_ENVIRONMENT, NO_CONSOLE = 0x80000, 0x400, 0x8", "UNICODE_ENVIRONMENT, NO_CONSOLE = 0x80000, 0x400, 0x8000000")
CHILD = ("        (CHILD_PROCESS, Number(1)),\n", "")
LEAST = ("        (EVERY_PACKAGE, Number(1)),\n", "")
JOB = ("        (JOB_LIST, w.HANDLE(job())),\n", "")
AAP = ("(A;;GA;;;{sid})", "(A;;GA;;;{sid})(A;;GA;;;S-1-15-2-2)")
CAPS = ("processes=1", "processes=9")
for name, apart, changes in (
    ("as it is", 1, []), ("on the user's desktop", 0, []), ("no-window console", 1, [CONSOLE]), ("no-window, children", 1, [CONSOLE, CHILD]),
    ("no-window, user's desktop", 0, [CONSOLE]), ("children", 1, [CHILD]), ("ordinary container", 1, [LEAST]), ("no job", 1, [JOB]),
    ("open to restricted packages", 1, [AAP]), ("nine processes, children, no-window", 1, [CONSOLE, CHILD, CAPS]),
    ("ordinary, children, no-window", 1, [CONSOLE, CHILD, LEAST]),
):
    code = wall
    for old, new in changes:
        assert old in code, old
        code = code.replace(old, new)
    room = pathlib.Path(tempfile.mkdtemp(dir=pathlib.Path.home()))
    (room / "out").mkdir(); (room / "tmp").mkdir()
    for who, words in (("python", [python, "-I", "-c", own_code]), ("blender", [blender, "--background", "--factory-startup", "--python-expr", own_code])):
        try:
            done = subprocess.run([python, "-I", "-c", code, room, str(apart), *words], capture_output=True, text=True, timeout=60)
            said = [line for line in (done.stdout + done.stderr).splitlines() if "INSIDE" in line or "RAN" in line or "Error" in line]
        except subprocess.TimeoutExpired:
            said = "too long"
        print(f"{name} | {who} | {said}", flush=True)
