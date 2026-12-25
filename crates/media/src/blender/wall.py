"""The wall, on Windows: runs one Blender where it can do nothing but draw.

python.exe -I -c <this file> run <container> <room> <apart: 0 or 1> <MB of memory> <blender.exe> <its arguments>
python.exe -I -c <this file> remove <container>

Bardo's own, run outside the wall with the Python that Blender brings, and with
nothing of a model's in it. Windows has every part of this, but no crate gives
them together through a safe interface. No compiler checks it: it is reviewed
line by line as unsafe code would be, and `trial/hostile.py` looks for each
part on every computer.

It waits for a line on its input before it does anything, which Bardo sends
once this program is in a job that ends with Bardo. The end of its input ends
the run. What it says of the run is one line of JSON on its output, which
Blender has no way to: what Blender prints goes to this program's error output,
untouched.

- A container of its own (AppContainer) with no way to the network, to the
  user's files or to their devices, new for the run and deleted after. Of the
  least privileged kind: what Windows opens to every container, printers among
  it, stays closed. It may read the registry, or Blender does not start.
  Bardo names it and writes the name down first, so that the next start can
  `remove` what a run that was killed left.
- A job, which it is born in, with one process, a limit of memory, a low
  priority and no life after this program's; and no right to start another
  program, ever.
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
import json
import os
import pathlib
import re
import subprocess
import sys
import threading
import time
from ctypes import wintypes as w

Handle, Size, Text, Number = ctypes.c_void_p, ctypes.c_size_t, w.LPCWSTR, w.DWORD
GENERIC_ALL, MAKE_DESKTOPS, CREATE_ONLY = 0x10000000, 0x80000000 | 0x8, 0x1
# Read its permissions; list desktops, read attributes, atoms, enumerate.
START_THERE = hex(0x20000 | 0x1 | 0x2 | 0x20 | 0x100)
HANDLE_LIST, CAPABILITIES, JOB_LIST, CHILD_PROCESS, EVERY_PACKAGE = 0x20002, 0x20009, 0x2000D, 0x2000E, 0x2000F
EXTENDED_STARTUPINFO, UNICODE_ENVIRONMENT, NO_CONSOLE = 0x80000, 0x400, 0x8
ACTIVE_PROCESS, PRIORITY, JOB_MEMORY, DIE_ON_EXCEPTION, KILL_ON_CLOSE = 0x8, 0x20, 0x200, 0x400, 0x2000
BELOW_NORMAL = 0x4000
# Every container of the least privileged kind.
LEAST_PRIVILEGED = "S-1-15-2-2"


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


def remove(name):
    """Whether the container is gone. Windows may hold its folder a moment."""
    for _ in range(10):
        try:
            ctypes.OleDLL("userenv").DeleteAppContainerProfile(Text(name))
            return True
        except OSError:
            time.sleep(0.2)
    return False


def registry_read():
    """The one thing Blender needs of what every container is given."""
    derive = api("kernelbase", "DeriveCapabilitySidsFromName", w.BOOL, Text, Handle, Handle, Handle, Handle)
    groups, sids, one, two = Handle(), Handle(), Number(), Number()
    derive("registryRead", ctypes.byref(groups), ctypes.byref(one), ctypes.byref(sids), ctypes.byref(two))
    return SidAttributes(ctypes.cast(sids, ctypes.POINTER(Handle))[0], 4)


def lets_containers_in(descriptor):
    """Whether these permissions name the containers of this kind."""
    words = w.LPWSTR()
    api("advapi32", "ConvertSecurityDescriptorToStringSecurityDescriptorW", w.BOOL, Handle, Number, Number, Handle, Handle)(
        descriptor, 1, 4, ctypes.byref(words), None
    )
    return any(one.split(";")[-1] == LEAST_PRIVILEGED for one in re.findall(r"\(A;([^)]*)\)", words.value or ""))


def readable(program):
    """Whether a run could read this file. Bardo opens no folder it did not
    make, so one that is closed stays closed."""
    held = Handle()
    ask = ctypes.WinDLL("advapi32").GetNamedSecurityInfoW
    ask.restype, ask.argtypes = Number, (Text, ctypes.c_int, Number, Handle, Handle, Handle, Handle, Handle)
    refused = ask(program, 1, 4, None, None, None, None, ctypes.byref(held))
    if refused:
        raise ctypes.WinError(refused)
    return lets_containers_in(held)


def station(sid, desktop):
    """The two names, as a process is given them, who made the station, and
    whether it lets a run in. They end with this program."""
    describe = api("advapi32", "ConvertStringSecurityDescriptorToSecurityDescriptorW", w.BOOL, Text, Number, Handle, Handle)

    def security(**who):
        """These rights to these alone, also from a program of low integrity."""
        descriptor, grants = Handle(), "".join(f"(A;;{rights};;;{one})" for one, rights in who.items())
        describe(f"D:P{grants}S:(ML;;NW;;;LW)", 1, ctypes.byref(descriptor), None)
        return ctypes.byref(Security(ctypes.sizeof(Security), descriptor, False))

    # Everyone and restricted programs, as Windows does; and containers of both
    # kinds, with only what a program needs to start there: not the station's
    # clipboard, nor changing its permissions, nor ending the session.
    shared = security(**{"WD": "GA", "RC": "GA", "AC": START_THERE, LEAST_PRIVILEGED: START_THERE})
    # People signed in to this computer and this container, which must pass as
    # both.
    own = security(**{"IU": "GA", sid: "GA"})
    move_to = api("user32", "SetProcessWindowStation", w.BOOL, Handle)
    before = api("user32", "GetProcessWindowStation", Handle)()
    make = api("user32", "CreateWindowStationW", Handle, Text, Number, Number, Handle)
    try:
        made, ours = make(None, CREATE_ONLY, MAKE_DESKTOPS, shared), True
    except OSError:
        # Another program's, or of another run of Bardo's: opened as it is.
        made, ours = make(None, 0, MAKE_DESKTOPS, shared), False
    name, used = ctypes.create_unicode_buffer(200), Number()
    api("user32", "GetUserObjectInformationW", w.BOOL, Handle, ctypes.c_int, Handle, Number, Handle)(
        made, 2, name, ctypes.sizeof(name), ctypes.byref(used)
    )
    held = ctypes.create_string_buffer(8192)
    api("user32", "GetUserObjectSecurity", w.BOOL, Handle, Handle, Handle, Number, Handle)(
        made, ctypes.byref(Number(4)), held, len(held), ctypes.byref(used)
    )
    move_to(made)
    try:
        api("user32", "CreateDesktopW", Handle, Text, Text, Handle, Number, Number, Handle)(
            desktop, None, None, 0, GENERIC_ALL, own
        )
    finally:
        move_to(before)
    return f"{name.value}\\{desktop}", ours, lets_containers_in(ctypes.cast(held, Handle))


def job(memory):
    made = api("kernel32", "CreateJobObjectW", w.HANDLE, Handle, Text)(None, None)
    limits = Limits(
        flags=ACTIVE_PROCESS | PRIORITY | JOB_MEMORY | DIE_ON_EXCEPTION | KILL_ON_CLOSE,
        processes=1, priority=BELOW_NORMAL, job_memory=memory << 20,
    )
    api("kernel32", "SetInformationJobObject", w.BOOL, w.HANDLE, ctypes.c_int, Handle, Number)(
        made, 9, ctypes.byref(limits), ctypes.sizeof(limits)
    )
    return made


def run(sid, desktop, memory, words, room):
    log = api("kernel32", "GetStdHandle", w.HANDLE, Number)(-12 & 0xFFFFFFFF)
    api("kernel32", "SetHandleInformation", w.BOOL, w.HANDLE, Number, Number)(log, 1, 1)
    held, ends_with_this = registry_read(), job(memory)
    said = [
        (CAPABILITIES, Capabilities(sid, ctypes.addressof(held), 1, 0)),
        (EVERY_PACKAGE, Number(1)),
        (CHILD_PROCESS, Number(1)),
        (JOB_LIST, w.HANDLE(ends_with_this)),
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

    def end_it():
        """Bardo closes this program's input to end the run."""
        while os.read(0, 64):
            pass
        api("kernel32", "TerminateJobObject", w.BOOL, w.HANDLE, w.UINT)(ends_with_this, 1)

    threading.Thread(target=end_it, daemon=True).start()
    code, wait = Number(), ctypes.WinDLL("kernel32", use_last_error=True).WaitForSingleObject
    wait.restype, wait.argtypes = Number, (w.HANDLE, Number)
    if wait(process.process, 0xFFFFFFFF) != 0:
        raise ctypes.WinError(ctypes.get_last_error())
    api("kernel32", "GetExitCodeProcess", w.BOOL, w.HANDLE, Handle)(process.process, ctypes.byref(code))
    return code.value


def hold(name, room, apart, memory, words):
    if not readable(words[0]):
        return {"closed": "program"}
    # By its full path: a bare name is looked for in the current folder first.
    icacls = os.path.join(os.environ["SystemRoot"], "System32", "icacls.exe")
    # How often the user's clipboard changed: read without looking at it.
    copies = ctypes.WinDLL("user32").GetClipboardSequenceNumber
    before = copies()
    sid, text = container(name)
    try:
        for folder, right in ((room, "RX"), (room / "out", "M"), (room / "tmp", "M")):
            subprocess.run(
                [icacls, str(folder), "/grant", f"*{text}:(OI)(CI){right}"],
                check=True, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, creationflags=0x08000000,
            )
        desktop, ours, lets_in = station(text, name) if apart else (None, True, True)
        code = run(sid, desktop, memory, words, room)
    finally:
        removed = remove(name)
    # Windows says zero to who may not ask, and before anything was copied.
    after = copies()
    kept = "not known" if 0 in (before, after) else "as it was" if after == before else "changed"
    return {"code": code, "clipboard": kept, "own_station": ours, "station_open": lets_in, "removed": removed}


def main():
    if sys.argv[1] == "remove":
        said = {"removed": remove(sys.argv[2])}
    else:
        if not os.read(0, 3):
            os._exit(1)
        name, room, apart, memory, *words = sys.argv[2:]
        said = hold(name, pathlib.Path(room), apart == "1", int(memory), words)
    print(json.dumps(said), flush=True)


try:
    main()
except Exception as error:
    print(json.dumps({"failed": f"{type(error).__name__}: {error}"}), flush=True)
# At once: a thread may still wait for input.
os._exit(0)
