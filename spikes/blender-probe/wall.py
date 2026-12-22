"""The wall, on Windows: runs one Blender where it can do nothing but draw.

python.exe -I wall.py <room> <apart: 0 or 1> <GB of memory> <blender.exe> <its arguments>

Bardo's own, run outside the wall with the Python that Blender brings, and with
nothing of a model's in it. Windows has every part of this, but no crate gives
them together through a safe interface. It says `RAN <exit code>` at the end,
and whether the user's clipboard is as it was.
What Blender prints goes to this program's error output, untouched.

- A container of its own (AppContainer) with no way to the network, to the
  user's files or to their devices, new for the run and deleted after. Of the
  least privileged kind: what Windows opens to every container, printers among
  it, stays closed. It may read the registry, or Blender does not start.
- A job, which it is born in, with one process, a limit of memory and no life
  after this program's; and no right to start another program, ever.
- With `apart`, a window station of its own. From the user's desktop a
  container can photograph the screen; from another desktop beside it, it can
  open the user's by its name; from another station, neither. Windows
  names that station after the user's session and gives everyone the same one,
  the sandbox of their browser included, so it is open to every container.
  The desktop in it is this run's alone. Its clipboard is not the user's.
- An environment of its own, and no handle but its log.

Only `out` and `tmp` in the room can be written, and nothing else on the
computer gets a permission.
"""

import ctypes
import os
import pathlib
import subprocess
import sys
import time
from ctypes import wintypes as w

Handle, Size, Text, Number = ctypes.c_void_p, ctypes.c_size_t, w.LPCWSTR, w.DWORD
GENERIC_ALL, MAKE_DESKTOPS = 0x10000000, 0x80000000 | 0x8
# Read its permissions; list desktops, read attributes, atoms, enumerate.
START_THERE = hex(0x20000 | 0x1 | 0x2 | 0x20 | 0x100)
HANDLE_LIST, CAPABILITIES, JOB_LIST, CHILD_PROCESS, EVERY_PACKAGE = 0x20002, 0x20009, 0x2000D, 0x2000E, 0x2000F
EXTENDED_STARTUPINFO, UNICODE_ENVIRONMENT, NO_CONSOLE = 0x80000, 0x400, 0x8
ACTIVE_PROCESS, JOB_MEMORY, DIE_ON_EXCEPTION, KILL_ON_CLOSE = 0x8, 0x200, 0x400, 0x2000


def shape(name, *fields):
    return type(name, (ctypes.Structure,), {"_fields_": fields})


Security = shape("Security", ("size", Number), ("descriptor", Handle), ("inherit", w.BOOL))
SidAttributes = shape("SidAttributes", ("sid", Handle), ("attributes", Number))
Capabilities = shape("Capabilities", ("sid", Handle), ("held", Handle), ("count", Number), ("reserved", Number))
Process = shape("Process", ("process", w.HANDLE), ("thread", w.HANDLE), ("pid", Number), ("tid", Number))
Startup = shape(
    "Startup", ("cb", Number), ("reserved", w.LPWSTR), ("desktop", w.LPWSTR), ("title", w.LPWSTR), ("numbers", Number * 7),
    ("flags", Number), ("show", w.WORD), ("size2", w.WORD), ("reserved2", Handle), ("stdin", w.HANDLE),
    ("stdout", w.HANDLE), ("stderr", w.HANDLE), ("attributes", Handle),
)
Limits = shape(
    "Limits", ("process_time", ctypes.c_int64), ("job_time", ctypes.c_int64), ("flags", Number), ("smallest", Size),
    ("largest", Size), ("processes", Number), ("affinity", Size), ("priority", Number), ("scheduling", Number),
    ("io", ctypes.c_uint64 * 6), ("process_memory", Size), ("job_memory", Size), ("peak", Size * 2),
)


def api(lib, name, back, *takes):
    """A call that raises when Windows says no."""
    call = getattr(ctypes.WinDLL(lib, use_last_error=True), name)
    call.restype, call.argtypes = back, takes

    def checked(*words):
        done = call(*words)
        if not done:
            raise ctypes.WinError(ctypes.get_last_error())
        return done

    return checked


def container(name):
    sid, text = Handle(), w.LPWSTR()
    userenv = ctypes.OleDLL("userenv")
    userenv.CreateAppContainerProfile(Text(name), Text(name), Text(name), None, 0, ctypes.byref(sid))
    api("advapi32", "ConvertSidToStringSidW", w.BOOL, Handle, Handle)(sid, ctypes.byref(text))
    return sid, text.value


def registry_read():
    """The one thing Blender needs of what every container is given."""
    derive = api("kernelbase", "DeriveCapabilitySidsFromName", w.BOOL, Text, Handle, Handle, Handle, Handle)
    groups, sids, one, two = Handle(), Handle(), Number(), Number()
    derive("registryRead", ctypes.byref(groups), ctypes.byref(one), ctypes.byref(sids), ctypes.byref(two))
    return SidAttributes(ctypes.cast(sids, ctypes.POINTER(Handle))[0], 4)


def station(sid, desktop):
    """The two names, as a process is given them. They end with this program."""
    describe = api("advapi32", "ConvertStringSecurityDescriptorToSecurityDescriptorW", w.BOOL, Text, Number, Handle, Handle)

    def security(**who):
        """These rights to these alone, also from a program of low integrity."""
        descriptor, grants = Handle(), "".join(f"(A;;{rights};;;{one})" for one, rights in who.items())
        describe(f"D:P{grants}S:(ML;;NW;;;LW)", 1, ctypes.byref(descriptor), None)
        return ctypes.byref(Security(ctypes.sizeof(Security), descriptor, False))

    # Everyone and restricted programs, as Windows does; and containers of both
    # kinds, with only what a program needs to start there: not the station's
    # clipboard, nor changing its permissions, nor ending the session.
    shared = security(**{"WD": "GA", "RC": "GA", "AC": START_THERE, "S-1-15-2-2": START_THERE})
    # People signed in to this computer and this container, which must pass as
    # both.
    own = security(**{"IU": "GA", sid: "GA"})
    move_to = api("user32", "SetProcessWindowStation", w.BOOL, Handle)
    before = api("user32", "GetProcessWindowStation", Handle)()
    made = api("user32", "CreateWindowStationW", Handle, Text, Number, Number, Handle)(None, 0, MAKE_DESKTOPS, shared)
    name, used = ctypes.create_unicode_buffer(200), Number()
    api("user32", "GetUserObjectInformationW", w.BOOL, Handle, ctypes.c_int, Handle, Number, Handle)(
        made, 2, name, ctypes.sizeof(name), ctypes.byref(used)
    )
    move_to(made)
    api("user32", "CreateDesktopW", Handle, Text, Text, Handle, Number, Number, Handle)(desktop, None, None, 0, GENERIC_ALL, own)
    move_to(before)
    return f"{name.value}\\{desktop}"


def job(memory):
    made = api("kernel32", "CreateJobObjectW", w.HANDLE, Handle, Text)(None, None)
    limits = Limits(flags=ACTIVE_PROCESS | JOB_MEMORY | DIE_ON_EXCEPTION | KILL_ON_CLOSE, processes=1, job_memory=memory << 30)
    api("kernel32", "SetInformationJobObject", w.BOOL, w.HANDLE, ctypes.c_int, Handle, Number)(
        made, 9, ctypes.byref(limits), ctypes.sizeof(limits)
    )
    return made


def run(sid, desktop, memory, words, room):
    log = api("kernel32", "GetStdHandle", w.HANDLE, Number)(-12 & 0xFFFFFFFF)
    api("kernel32", "SetHandleInformation", w.BOOL, w.HANDLE, Number, Number)(log, 1, 1)
    held = registry_read()
    said = [
        (CAPABILITIES, Capabilities(sid, ctypes.addressof(held), 1, 0)),
        (EVERY_PACKAGE, Number(1)),
        (CHILD_PROCESS, Number(1)),
        (JOB_LIST, w.HANDLE(job(memory))),
        (HANDLE_LIST, w.HANDLE(log)),
    ]
    size = Size()
    begin = ctypes.WinDLL("kernel32", use_last_error=True).InitializeProcThreadAttributeList
    begin(None, len(said), 0, ctypes.byref(size))
    kept = ctypes.create_string_buffer(size.value)
    if not begin(kept, len(said), 0, ctypes.byref(size)):
        raise ctypes.WinError(ctypes.get_last_error())
    say = api("kernel32", "UpdateProcThreadAttribute", w.BOOL, Handle, Number, Size, Handle, Size, Handle, Handle)
    for name, value in said:
        say(kept, 0, name, ctypes.byref(value), ctypes.sizeof(value), None, None)

    scratch = str(room / "tmp")
    own = {name: os.environ[name] for name in ("SystemRoot", "SystemDrive", "windir", "ProgramData") if name in os.environ}
    own |= dict.fromkeys(("TEMP", "TMP", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "BLENDER_USER_RESOURCES"), scratch)
    block = ctypes.create_unicode_buffer("".join(f"{name}={own[name]}\0" for name in sorted(own, key=str.upper)) + "\0")
    startup, process = Startup(), Process()
    startup.cb, startup.flags, startup.desktop = ctypes.sizeof(Startup), 0x100, desktop
    startup.stdout = startup.stderr = log
    startup.attributes = ctypes.addressof(kept)
    api("kernel32", "CreateProcessW", w.BOOL, Text, Handle, Handle, Handle, w.BOOL, Number, Handle, Text, Handle, Handle)(
        words[0], ctypes.create_unicode_buffer(subprocess.list2cmdline(words)), None, None, True,
        EXTENDED_STARTUPINFO | UNICODE_ENVIRONMENT | NO_CONSOLE, block, scratch, ctypes.byref(startup), ctypes.byref(process),
    )
    code = Number()
    ctypes.WinDLL("kernel32").WaitForSingleObject(w.HANDLE(process.process), 0xFFFFFFFF)
    api("kernel32", "GetExitCodeProcess", w.BOOL, w.HANDLE, Handle)(process.process, ctypes.byref(code))
    return code.value


def main():
    room, apart, memory, words = pathlib.Path(sys.argv[1]), sys.argv[2] == "1", int(sys.argv[3]), sys.argv[4:]
    # By its full path: a bare name is looked for in the current folder first.
    icacls = os.path.join(os.environ["SystemRoot"], "System32", "icacls.exe")
    # A new one each time: what a run keeps in its container's own folder or
    # registry must not be there for the next.
    name = f"Bardo.BlenderProbe.{time.time_ns()}"
    # How often the user's clipboard changed: read without looking at it.
    copies = ctypes.WinDLL("user32").GetClipboardSequenceNumber
    before = copies()
    sid, text = container(name)
    try:
        for folder, right in ((room, "RX"), (room / "out", "M"), (room / "tmp", "M")):
            subprocess.run([icacls, str(folder), "/grant", f"*{text}:(OI)(CI){right}"], check=True, stdout=subprocess.DEVNULL)
        code = run(sid, station(text, name) if apart else None, memory, words, room)
    finally:
        ctypes.OleDLL("userenv").DeleteAppContainerProfile(Text(name))
    # Windows says zero to who may not ask, and before anything was copied.
    after = copies()
    kept = "not known" if 0 in (before, after) else "as it was" if after == before else "changed"
    print("RAN", hex(code), "CLIPBOARD", kept, flush=True)


main()
