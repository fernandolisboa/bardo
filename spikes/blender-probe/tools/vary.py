"""Temporary: whose window station is it?"""
import ctypes, pathlib, subprocess, sys, tempfile, time
from ctypes import wintypes as w
P = ctypes.c_void_p
blender = pathlib.Path(sys.argv[1])
python = next(blender.parent.glob("*/python/bin/python.exe"))
wall = (pathlib.Path(__file__).parents[1] / "wall.py").read_text()
u, a = ctypes.WinDLL("user32", use_last_error=True), ctypes.WinDLL("advapi32", use_last_error=True)
for f in (u.CreateWindowStationW, u.OpenWindowStationW, u.GetProcessWindowStation): f.restype = P
u.CreateWindowStationW.argtypes = [w.LPCWSTR, w.DWORD, w.DWORD, P]
u.CloseWindowStation.argtypes = [P]
KIND = ctypes.WINFUNCTYPE(w.BOOL, w.LPWSTR, P)
def every():
    names = []
    u.EnumWindowStationsW(KIND(lambda n, _: names.append(n) or 1), None)
    return names
def name(h):
    b = ctypes.create_unicode_buffer(200); u.GetUserObjectInformationW(P(h), 2, b, 400, None); return b.value
def rights(h):
    sd, text = P(), w.LPWSTR()
    r = a.GetSecurityInfo(P(h), 7, 4 | 1, None, None, None, None, ctypes.byref(sd))
    if r: return f"error {r}"
    a.ConvertSecurityDescriptorToStringSecurityDescriptorW(sd, 1, 5, ctypes.byref(text), None); return text.value
print("mine", name(u.GetProcessWindowStation()), "all", every())
for flag in (1, 0, 1):
    h = u.CreateWindowStationW(None, flag, 0x10000000, None); e = ctypes.get_last_error()
    print("create flag", flag, h, e, name(h) if h else "", rights(h) if h else "", every())
    if flag == 0 and h: print("closed", u.CloseWindowStation(h), every())
h = u.CreateWindowStationW("bardo-x", 1, 0x10000000, None); print("named", h, ctypes.get_last_error(), every())
if h: u.CloseWindowStation(h)
own = "import os,time;print('INSIDE',flush=True);time.sleep(6)"
old = wall.replace("(None, CREATE_ONLY, GENERIC_ALL", "(None, 0, GENERIC_ALL")
assert old != wall
for title, code, both in (("one", old, 1), ("two at once", old, 2), ("again", old, 1), ("create only", wall, 1)):
    runs = []
    for _ in range(both):
        room = pathlib.Path(tempfile.mkdtemp(dir=pathlib.Path.home())); (room / "out").mkdir(); (room / "tmp").mkdir()
        runs.append(subprocess.Popen([python, "-I", "-c", code, room, "1", "4", python, "-I", "-c", own], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True))
        time.sleep(3)
    h = u.CreateWindowStationW(None, 0, 0x20000, None)
    print(title, "| during:", name(h) if h else ctypes.get_last_error(), rights(h) if h else "")
    if h: u.CloseWindowStation(h)
    print(title, [r.communicate()[0].splitlines()[-2:] for r in runs], every(), flush=True)
