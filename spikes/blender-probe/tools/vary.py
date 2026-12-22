"""Temporary: is the clipboard of another window station the user's?"""
import ctypes, subprocess
u = ctypes.WinDLL("user32", use_last_error=True); k = ctypes.WinDLL("kernel32", use_last_error=True)
P = ctypes.c_void_p
for f in (u.GetProcessWindowStation, u.CreateWindowStationW, u.CreateDesktopW, u.SetClipboardData, u.GetClipboardData, k.GlobalAlloc, k.GlobalLock): f.restype = P
u.CreateWindowStationW.argtypes = [ctypes.c_wchar_p, ctypes.c_uint, ctypes.c_uint, P]; u.SetProcessWindowStation.argtypes = [P]
u.SetClipboardData.argtypes = [ctypes.c_uint, P]; k.GlobalLock.argtypes = k.GlobalUnlock.argtypes = [P]
def clip(what): return subprocess.run(["powershell", "-NoProfile", "-Command", what], capture_output=True, text=True).stdout.strip()
def held():
    assert u.OpenClipboard(None), ctypes.get_last_error()
    h = u.GetClipboardData(13); text = ctypes.wstring_at(k.GlobalLock(h)) if h else None
    u.CloseClipboard(); return text
clip("Set-Clipboard -Value the-users-own")
mine = u.GetProcessWindowStation(); print("== at home:", held())
other = u.CreateWindowStationW(None, 0, 0x10000000, None); assert other and u.SetProcessWindowStation(other), ctypes.get_last_error()
print("there, before:", held())
assert u.OpenClipboard(None); print("emptied:", bool(u.EmptyClipboard()))
h = k.GlobalAlloc(2, 20); p = k.GlobalLock(h); ctypes.memmove(p, "script\0".encode("utf-16-le"), 14); k.GlobalUnlock(h)
print("set:", bool(u.SetClipboardData(13, h))); u.CloseClipboard()
print("there, after:", held()); u.SetProcessWindowStation(mine); print("at home, after:", held(), "| PowerShell:", clip("Get-Clipboard"))
