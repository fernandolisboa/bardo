"""Makes a window station no one looks at, on Windows, and keeps it.

python.exe -I station.py <the sandbox's identity, S-1-15-2-...>

A sandboxed program that starts on the user's desktop can photograph it, and
one that starts on another desktop of the same window station can open the
user's by its name. From another window station it can open neither
(`tools/screen.py`). Bardo's own, run outside the sandbox with the Python that
Blender brings; it ends, and the station with it, when its input closes.
"""

import ctypes
import sys
from ctypes import wintypes

GENERIC_ALL, NAME = 0x10000000, 2
Handle = ctypes.c_void_p


class Security(ctypes.Structure):
    _fields_ = [("size", wintypes.DWORD), ("descriptor", Handle), ("inherit", wintypes.BOOL)]


user = ctypes.WinDLL("user32", use_last_error=True)
advapi = ctypes.WinDLL("advapi32", use_last_error=True)


def api(lib, name, back, *takes):
    call = getattr(lib, name)
    call.restype, call.argtypes = back, takes

    def checked(*words):
        done = call(*words)
        if not done:
            raise ctypes.WinError(ctypes.get_last_error())
        return done

    return checked


text = wintypes.LPCWSTR
number = wintypes.DWORD
describe = api(advapi, "ConvertStringSecurityDescriptorToSecurityDescriptorW", wintypes.BOOL, text, number, Handle, Handle)
make_station = api(user, "CreateWindowStationW", Handle, text, number, number, Handle)
make_desktop = api(user, "CreateDesktopW", Handle, text, text, Handle, number, number, Handle)
move_to = api(user, "SetProcessWindowStation", wintypes.BOOL, Handle)
ask = api(user, "GetUserObjectInformationW", wintypes.BOOL, Handle, ctypes.c_int, Handle, number, Handle)

descriptor = Handle()
# People signed in to this computer and this sandbox, which must pass as
# both; open to a program of low integrity.
describe(f"D:P(A;;GA;;;IU)(A;;GA;;;{sys.argv[1]})S:(ML;;NW;;;LW)", 1, ctypes.byref(descriptor), None)
security = ctypes.byref(Security(ctypes.sizeof(Security), descriptor, False))
station = make_station(None, 0, GENERIC_ALL, security)
name, used = ctypes.create_unicode_buffer(200), number()
ask(station, NAME, name, ctypes.sizeof(name), ctypes.byref(used))
move_to(station)
desktop = make_desktop("bardo", None, None, 0, GENERIC_ALL, security)
print(f"{name.value}\\bardo", flush=True)
sys.stdin.read()
