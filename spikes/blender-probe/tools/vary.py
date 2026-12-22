"""Temporary: whose clipboard is it?"""
import pathlib, subprocess, sys, tempfile
blender = pathlib.Path(sys.argv[1])
python = next(blender.parent.glob("*/python/bin/python.exe"))
narrow = (pathlib.Path(__file__).parents[1] / "wall.py").read_text()
def but(rights): return narrow.replace("START_THERE = hex(", f"START_THERE = hex({rights}) or hex(")
WIDE = narrow.replace('"AC": START_THERE, "S-1-15-2-2": START_THERE', '"AC": "GA", "S-1-15-2-2": "GA"'); assert WIDE != narrow
inside = r'''
import ctypes
u = ctypes.WinDLL("user32", use_last_error=True); k = ctypes.WinDLL("kernel32", use_last_error=True)
u.GetProcessWindowStation.restype = u.SetClipboardData.restype = u.GetClipboardData.restype = u.OpenWindowStationW.restype = ctypes.c_void_p
u.SetClipboardData.argtypes = [ctypes.c_uint, ctypes.c_void_p]; k.GlobalAlloc.restype = k.GlobalLock.restype = ctypes.c_void_p; k.GlobalLock.argtypes = k.GlobalUnlock.argtypes = [ctypes.c_void_p]
b = ctypes.create_unicode_buffer(99); s = u.GetProcessWindowStation(); u.GetUserObjectInformationW(ctypes.c_void_p(s), 2, b, 198, None)
def last(ok): return (bool(ok), 0 if ok else ctypes.get_last_error())
print("INSIDE", b.value, "open", last(u.OpenClipboard(None)), "formats", u.CountClipboardFormats(), "sequence", u.GetClipboardSequenceNumber(), "get", last(u.GetClipboardData(13)), "empty", last(u.EmptyClipboard()), flush=True)
h = k.GlobalAlloc(2, 20); p = k.GlobalLock(h); ctypes.memmove(p, "script\0".encode("utf-16-le"), 14); k.GlobalUnlock(h)
print("INSIDE set", last(u.SetClipboardData(13, h)), "close", last(u.CloseClipboard()), flush=True)
print("INSIDE rights", {hex(r): last(u.OpenWindowStationW(b.value, False, r)) for r in (0x4, 0x40, 0x40000, 0x80000, 0x10000)}, flush=True)
import bpy
s = bpy.context.scene; s.render.engine = "CYCLES"; s.cycles.samples = 1; s.render.resolution_x = 64; bpy.ops.render.render()
print("INSIDE drew", flush=True)
'''
def clip(*what): return subprocess.run(["powershell", "-NoProfile", "-Command", *what], capture_output=True, text=True).stdout.strip()
def run(code, apart):
    room = pathlib.Path(tempfile.mkdtemp(dir=pathlib.Path.home())); (room / "out").mkdir(); (room / "tmp").mkdir()
    done = subprocess.run([python, "-I", "-c", code, room, apart, "8", blender, "--background", "--factory-startup", "--python-expr", inside], capture_output=True, text=True, timeout=120)
    return [l for l in (done.stdout + done.stderr).splitlines() if "INSIDE" in l or "RAN" in l or "rror" in l]
for title, code, apart in (("wide", WIDE, "1"), ("narrow", narrow, "1"), ("least", but("0x20000 | 0x2"), "1"), ("no atoms", but("0x20000 | 0x103"), "1")):
    clip("Set-Clipboard -Value the-users-own")
    print("==", title, *run(code, apart), sep="\n")
    print("the user's clipboard after:", repr(clip("Get-Clipboard")), flush=True)
