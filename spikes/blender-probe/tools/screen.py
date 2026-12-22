"""What hides the user's screen from a program in an AppContainer?

python screen.py <python.exe every AppContainer can read> <blender.exe>

Throwaway: it answered the question of docs/spikes/blender-scenes.md, *Second
look at the wall*, on a Windows runner (run 51144986688) and is kept to ask it
again of another Windows. Its two earlier rounds, in the runs named there, also
tried the limits of a job, a Less Privileged AppContainer and no win32k.
"""

import ctypes
import itertools
import os
import pathlib
import subprocess
import sys
import tempfile
from ctypes import wintypes as w

P = ctypes.c_void_p
kernel = ctypes.WinDLL("kernel32", use_last_error=True)
user = ctypes.WinDLL("user32", use_last_error=True)
gdi = ctypes.WinDLL("gdi32", use_last_error=True)


def api(lib, name, back, *takes):
    call = getattr(lib, name)
    call.restype, call.argtypes = back, takes
    return call


def child(marks):
    say = lambda *words: print("  ", *words, flush=True)
    GetDC = api(user, "GetDC", P, P)
    Compatible = api(gdi, "CreateCompatibleDC", P, P)
    Bitmap = api(gdi, "CreateCompatibleBitmap", P, P, ctypes.c_int, ctypes.c_int)
    Select = api(gdi, "SelectObject", P, P, P)
    Blt = api(gdi, "BitBlt", w.BOOL, P, *[ctypes.c_int] * 4, P, ctypes.c_int, ctypes.c_int, w.DWORD)
    Pixel = api(gdi, "GetPixel", w.DWORD, P, ctypes.c_int, ctypes.c_int)
    Print = api(user, "PrintWindow", w.BOOL, P, P, w.UINT)

    def colours(source, window=None):
        memory = Compatible(source)
        Select(memory, Bitmap(source, 1024, 768))
        if window:
            done = Print(window, memory, 2)
        else:
            done = Blt(memory, 0, 0, 1024, 768, source, 0, 0, 0x00CC0020)
        if not done:
            return f"refused ({ctypes.get_last_error()})"
        return len({Pixel(memory, x, y) for x in range(0, 1024, 16) for y in range(0, 768, 16)})

    def windows():
        names = []

        @ctypes.WINFUNCTYPE(w.BOOL, P, P)
        def each(window, _):
            text = ctypes.create_unicode_buffer(200)
            user.GetWindowTextW(P(window), text, 200)
            if text.value:
                names.append(text.value[:30])
            return True

        user.EnumWindows(each, None)
        return len(names), names[:3]

    import winreg

    for root, path in (("HKCU", "Environment"), ("HKCU", "Software"), ("HKCU", "Control Panel\\Desktop"), ("HKLM", "Software"), ("HKLM", "Software\\Microsoft\\Windows NT\\CurrentVersion")):
        try:
            hive = winreg.HKEY_CURRENT_USER if root == "HKCU" else winreg.HKEY_LOCAL_MACHINE
            with winreg.OpenKey(hive, path) as key:
                say("registry", root, path, winreg.QueryInfoKey(key)[:2])
        except OSError as error:
            say("registry", root, path, "refused", error.winerror)
    server = P()
    say("printers", bool(ctypes.WinDLL("winspool.drv").OpenPrinterW(None, ctypes.byref(server), None)))
    say("screen colours", colours(GetDC(None)))
    say("windows", windows())
    CreateDC = api(gdi, "CreateDCW", P, w.LPCWSTR, w.LPCWSTR, P, P)
    for display in ("DISPLAY", "\\\\.\\DISPLAY1"):
        dc = CreateDC(display, None, None, None)
        say(f"screen as {display}", colours(dc) if dc else "refused")
    for mark in marks:
        window = P(int(mark))
        say("that window: dc", colours(GetDC(window)), "print", colours(GetDC(None), window))
    Station = api(user, "OpenWindowStationW", P, w.LPCWSTR, w.BOOL, w.DWORD)
    given = {hex(bit): bool(Station("WinSta0", False, bit)) for bit in (1, 2, 4, 8, 0x10, 0x20, 0x40, 0x100, 0x200, 0x20000, 0x2000000)}
    say("open WinSta0 with", [bit for bit, ok in given.items() if ok] or "nothing")
    input_desktop = api(user, "OpenInputDesktop", P, w.DWORD, w.BOOL, w.DWORD)(0, False, 1)
    say("open the input desktop", bool(input_desktop), ctypes.get_last_error())
    for bit, ok in given.items():
        if ok and api(user, "SetProcessWindowStation", w.BOOL, P)(Station("WinSta0", False, int(bit, 16))):
            say("moved to WinSta0 with", bit)
            break
    for access in (0x01, 0x02, 0x04, 0x40, 0x80, 0x20000, 0x2000000):
        desktop = api(user, "OpenDesktopW", P, w.LPCWSTR, w.DWORD, w.BOOL, w.DWORD)("Default", 0, False, access)
        say(f"open Default with {access:#x}", bool(desktop), ctypes.get_last_error())
        if desktop:
            break
    if desktop:
        import threading

        def there():
            done = api(user, "SetThreadDesktop", w.BOOL, P)(desktop)
            say("  move to it", done, ctypes.get_last_error())
            if done:
                say("  screen colours there", colours(GetDC(None)), "windows", windows())

        thread = threading.Thread(target=there)
        thread.start()
        thread.join()


class SidAttributes(ctypes.Structure):
    _fields_ = [("sid", P), ("attributes", w.DWORD)]


class Capabilities(ctypes.Structure):
    _fields_ = [("sid", P), ("capabilities", P), ("count", w.DWORD), ("reserved", w.DWORD)]


class Startup(ctypes.Structure):
    _fields_ = [
        ("cb", w.DWORD), ("reserved", w.LPWSTR), ("desktop", w.LPWSTR), ("title", w.LPWSTR), ("numbers", w.DWORD * 7),
        ("flags", w.DWORD), ("show", w.WORD), ("size2", w.WORD), ("reserved2", P), ("stdin", w.HANDLE),
        ("stdout", w.HANDLE), ("stderr", w.HANDLE), ("attributes", P),
    ]


class Process(ctypes.Structure):
    _fields_ = [("process", w.HANDLE), ("thread", w.HANDLE), ("pid", w.DWORD), ("tid", w.DWORD)]


class Security(ctypes.Structure):
    _fields_ = [("size", w.DWORD), ("descriptor", P), ("inherit", w.BOOL)]


def must(done):
    if not done:
        raise ctypes.WinError(ctypes.get_last_error())
    return done


def main():
    import msvcrt

    python = sys.argv[1]
    room = pathlib.Path(tempfile.mkdtemp())
    script = room / "screen.py"
    script.write_text(pathlib.Path(__file__).read_text())
    subprocess.run(["icacls", str(room), "/grant", "*S-1-15-2-1:(OI)(CI)RX", "*S-1-15-2-2:(OI)(CI)RX"], check=True, capture_output=True)

    advapi, userenv = ctypes.WinDLL("advapi32", use_last_error=True), ctypes.WinDLL("userenv")
    sid = P()
    name = f"Bardo.Screen.{os.getpid()}"
    result = userenv.CreateAppContainerProfile(name, name, name, None, 0, ctypes.byref(sid))
    print("container", hex(result & 0xFFFFFFFF))
    text = w.LPWSTR()
    must(api(advapi, "ConvertSidToStringSidW", w.BOOL, P, P)(sid, ctypes.byref(text)))
    print("sid", text.value)

    # A desktop of its own that the container may use.
    descriptor = P()
    rule = f"D:(A;;GA;;;WD)(A;;GA;;;{text.value})S:(ML;;NW;;;LW)"
    must(api(advapi, "ConvertStringSecurityDescriptorToSecurityDescriptorW", w.BOOL, w.LPCWSTR, w.DWORD, P, P)(rule, 1, ctypes.byref(descriptor), None))
    security = Security(ctypes.sizeof(Security), descriptor, False)
    private = f"bardo{os.getpid()}"
    must(api(user, "CreateDesktopW", P, w.LPCWSTR, P, P, w.DWORD, w.DWORD, P)(private, None, None, 0, 0x10000000, ctypes.byref(security)))

    # A window station of its own, with one desktop.
    before = api(user, "GetProcessWindowStation", P)()
    station = must(api(user, "CreateWindowStationW", P, w.LPCWSTR, w.DWORD, w.DWORD, P)(None, 0, 0x10000000, ctypes.byref(security)))
    text2, used = ctypes.create_unicode_buffer(200), w.DWORD()
    must(api(user, "GetUserObjectInformationW", w.BOOL, P, ctypes.c_int, P, w.DWORD, P)(station, 2, text2, 400, ctypes.byref(used)))
    must(api(user, "SetProcessWindowStation", w.BOOL, P)(station))
    must(user.CreateDesktopW("apart", None, None, 0, 0x10000000, ctypes.byref(security)))
    must(user.SetProcessWindowStation(before))
    apart = text2.value + "\\apart"
    print("station", apart)

    marks = [str(user.FindWindowW("Progman", None))]
    print("Progman", marks)
    kernel.UpdateProcThreadAttribute.argtypes = [P, w.DWORD, ctypes.c_size_t, P, ctypes.c_size_t, P, P]
    api(kernel, "CreateJobObjectW", P, P, P)
    api(kernel, "AssignProcessToJobObject", w.BOOL, P, P)
    api(kernel, "SetInformationJobObject", w.BOOL, P, ctypes.c_int, P, w.DWORD)
    api(kernel, "ResumeThread", w.DWORD, P)
    api(kernel, "WaitForSingleObject", w.DWORD, P, w.DWORD)
    api(kernel, "GetExitCodeProcess", w.BOOL, P, P)
    api(kernel, "TerminateProcess", w.BOOL, P, w.UINT)

    for key in ("HKCU:\\", "HKCU:\\Environment", "HKLM:\\Software"):
        rights = f"(Get-Acl {key}).Access | % {{ \"$($_.IdentityReference) $($_.RegistryRights) $($_.AccessControlType)\" }}"
        print(key, subprocess.run(["powershell", "-NoProfile", "-Command", rights], capture_output=True, text=True).stdout)
    print(subprocess.run(["icacls", python], capture_output=True, text=True).stdout)
    derive = ctypes.WinDLL("kernelbase").DeriveCapabilitySidsFromName

    def capability(name):
        groups, sids, n, m = P(), P(), w.DWORD(), w.DWORD()
        must(derive(ctypes.c_wchar_p(name), ctypes.byref(groups), ctypes.byref(n), ctypes.byref(sids), ctypes.byref(m)))
        return ctypes.cast(sids, ctypes.POINTER(P))[0]

    some = ["registryRead"]
    many = some + ["lpacCom", "lpacAppExperience", "lpacInstrumentation", "lpacMedia", "lpacCryptoServices", "lpacIdentityServices"]
    blender = sys.argv[2]
    ask = [python, "-I", str(script), "child", *marks]
    seen = script.with_name("seen.py")
    seen.write_text("import sys\nsys.argv=['x','child']+%r\nexec(compile(open(%r).read(),'screen.py','exec'),{'__name__':'__main__'})\nimport bpy\nbpy.ops.mesh.primitive_cube_add()\nprint('  BUILT', len(bpy.data.objects), flush=True)\n" % (marks, str(script)))
    build = [blender, "--background", "--factory-startup", "--offline-mode", "--python", str(seen)]
    drawn = [blender, "--background", "--factory-startup", "--python-expr", "import bpy; s=bpy.context.scene; s.render.engine='CYCLES'; s.cycles.samples=1; s.render.resolution_x=64; s.render.resolution_y=36; bpy.ops.render.render(); print('  DREW', len(bpy.data.images))"]
    for less, desktop, names, blind, words in [
        (False, apart, [], False, ask),
        (True, apart, [], False, ask),
        (True, apart, some, False, ask),
        (True, apart, ["lpacCom"], False, ask),
        (True, apart, ["lpacCryptoServices"], False, ask),
        (True, apart, ["lpacInstrumentation"], False, ask),
        (True, apart, [], False, build),
        (True, apart, ["lpacCom"], False, build),
        (True, apart, ["lpacCryptoServices"], False, build),
        (True, apart, ["lpacInstrumentation"], False, build),
        (True, apart, [n for n in many if n != "registryRead"], False, build),
        (True, apart, [], False, drawn),
        (True, apart, [n for n in many if n != "registryRead"], False, drawn),
        (True, apart, some, False, drawn),
    ]:
        limits = True
        print(f"== lpac={less} desktop={desktop or 'Default'} capabilities={','.join(names) or 'none'} no_win32k={blind} {os.path.basename(words[0])}", flush=True)
        entries = (SidAttributes * max(1, len(names)))(*[SidAttributes(capability(n), 4) for n in names])
        said = [(0x00020009, Capabilities(sid, ctypes.cast(entries, P) if names else None, len(names), 0))]
        if less:
            said.append((0x0002000F, w.DWORD(1)))
        if blind:
            said.append((0x00020007, ctypes.c_uint64(1 << 28)))
        size = ctypes.c_size_t()
        kernel.InitializeProcThreadAttributeList(None, len(said), 0, ctypes.byref(size))
        held = ctypes.create_string_buffer(size.value)
        must(kernel.InitializeProcThreadAttributeList(held, len(said), 0, ctypes.byref(size)))
        for key, value in said:
            must(kernel.UpdateProcThreadAttribute(held, 0, key, ctypes.byref(value), ctypes.sizeof(value), None, None))
        log = open(room / "log.txt", "w+", errors="replace")
        os.set_inheritable(log.fileno(), True)
        handle = msvcrt.get_osfhandle(log.fileno())
        os.set_handle_inheritable(handle, True)
        startup, process = Startup(), Process()
        startup.cb, startup.flags = ctypes.sizeof(Startup), 0x100
        startup.stdout = startup.stderr = handle
        startup.desktop = desktop or None
        startup.attributes = ctypes.cast(held, P).value
        line = ctypes.create_unicode_buffer(subprocess.list2cmdline(words))
        must(kernel.CreateProcessW(words[0], line, None, None, True, 0x00080000 | 0x08000000 | 0x4, None, str(room), ctypes.byref(startup), ctypes.byref(process)))
        job = kernel.CreateJobObjectW(None, None)
        if limits:
            must(kernel.SetInformationJobObject(job, 4, ctypes.byref(w.DWORD(0xFF)), 4))
        must(kernel.AssignProcessToJobObject(job, process.process))
        kernel.ResumeThread(process.thread)
        if kernel.WaitForSingleObject(process.process, 60000):
            print("   stuck")
            kernel.TerminateProcess(process.process, 1)
        code = w.DWORD()
        kernel.GetExitCodeProcess(process.process, ctypes.byref(code))
        log.seek(0)
        print(log.read().rstrip())
        print("   ended", hex(code.value), flush=True)
    userenv.DeleteAppContainerProfile(name)


if len(sys.argv) > 1 and sys.argv[1] == "child":
    child(sys.argv[2:])
else:
    main()
