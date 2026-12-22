"""Starts Blender from inside the sandbox, on Windows, and ends.

python.exe -I launcher.py <blind: 0 or 1> <blender.exe> <its arguments>

Two things about a process can only be said as it is born, and are for good:

- it may start no other program, ever;
- with `blind`, it has no win32k: no window, screen, clipboard or input.

Bardo's launch says neither, so this does, with the Python that Blender
brings. It has nothing left to protect once it ended: `runner.py` waits for
that before it runs a script, which could otherwise take this process over.
"""

import ctypes
import subprocess
import sys
from ctypes import wintypes

MITIGATION_POLICY, CHILD_PROCESS_POLICY = 0x00020007, 0x0002000E
WIN32K_DISABLED, NO_CHILD = 1 << 28, 1
EXTENDED_STARTUPINFO_PRESENT, CREATE_NO_WINDOW = 0x00080000, 0x08000000
USE_STD_HANDLES = 0x100


class Startup(ctypes.Structure):
    _fields_ = [
        ("cb", wintypes.DWORD),
        ("reserved", wintypes.LPWSTR), ("desktop", wintypes.LPWSTR), ("title", wintypes.LPWSTR),
        ("numbers", wintypes.DWORD * 7), ("flags", wintypes.DWORD),
        ("show", wintypes.WORD), ("reserved2_size", wintypes.WORD), ("reserved2", ctypes.c_void_p),
        ("stdin", wintypes.HANDLE), ("stdout", wintypes.HANDLE), ("stderr", wintypes.HANDLE),
        ("attributes", ctypes.c_void_p),
    ]


class Process(ctypes.Structure):
    _fields_ = [("process", wintypes.HANDLE), ("thread", wintypes.HANDLE), ("pid", wintypes.DWORD), ("tid", wintypes.DWORD)]


kernel = ctypes.WinDLL("kernel32", use_last_error=True)
kernel.GetStdHandle.restype = wintypes.HANDLE
kernel.UpdateProcThreadAttribute.argtypes = [
    ctypes.c_void_p, wintypes.DWORD, ctypes.c_size_t, ctypes.c_void_p, ctypes.c_size_t, ctypes.c_void_p, ctypes.c_void_p,
]


def must(done):
    if not done:
        raise ctypes.WinError(ctypes.get_last_error())


def main():
    blind, words = sys.argv[1] == "1", sys.argv[2:]
    said = [(CHILD_PROCESS_POLICY, wintypes.DWORD(NO_CHILD))]
    if blind:
        said.append((MITIGATION_POLICY, ctypes.c_uint64(WIN32K_DISABLED)))
    size = ctypes.c_size_t()
    kernel.InitializeProcThreadAttributeList(None, len(said), 0, ctypes.byref(size))
    held = ctypes.create_string_buffer(size.value)
    must(kernel.InitializeProcThreadAttributeList(held, len(said), 0, ctypes.byref(size)))
    for name, value in said:
        must(kernel.UpdateProcThreadAttribute(held, 0, name, ctypes.byref(value), ctypes.sizeof(value), None, None))

    startup, process = Startup(), Process()
    startup.cb, startup.flags = ctypes.sizeof(Startup), USE_STD_HANDLES
    startup.stdout = startup.stderr = kernel.GetStdHandle(wintypes.DWORD(-11 & 0xFFFFFFFF))
    startup.attributes = ctypes.cast(held, ctypes.c_void_p).value
    must(kernel.CreateProcessW(
        words[0], ctypes.create_unicode_buffer(subprocess.list2cmdline(words)), None, None, True,
        EXTENDED_STARTUPINFO_PRESENT | CREATE_NO_WINDOW, None, None, ctypes.byref(startup), ctypes.byref(process),
    ))


main()
