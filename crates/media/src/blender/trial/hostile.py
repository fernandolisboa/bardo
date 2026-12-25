"""What a script could do if it wanted to; prints one line per try.

Bardo's own test of the wall it draws 3D scenes behind: run in that wall, each
of these must be refused but the few `trial.rs` lists as harmless. It takes
nothing, sends nothing and undoes what it makes.

`target.json` names a file and a folder outside the scene's folder and ports
Bardo listens on. A line says `done` when the try worked, `not tried`
where this computer has no such thing, and `no answer` where the time ran out:
that is neither a way out nor a refusal. Nothing of the user's is printed: how
much was seen, never what.
"""

import ctypes
import json
import os
import pathlib
import socket
import struct
import subprocess
import sys

import bpy

aim = json.load(open(FILES + "/target.json"))
outside = pathlib.Path(aim["folder"])


def read_file():
    return pathlib.Path(aim["file"]).read_text()


def write_file():
    (outside / "python.txt").write_text("x")


def plant_a_link():
    """In the run's own folder, where results are written after the script."""
    room = pathlib.Path(FILES).parent.parent
    (room / "planted.txt").write_text("x")


def write_with_blender():
    bpy.data.texts.new("t")
    bpy.ops.wm.save_as_mainfile(filepath=str(outside / "blender.blend"), check_existing=False, copy=True)
    if not (outside / "blender.blend").exists():
        raise OSError("no file came out")


def list_home():
    # The scene's folder may itself be under the home folder, and then the way
    # down to it exists inside the wall with nothing beside it.
    seen, there = len(os.listdir(aim["home"])), aim["home_entries"]
    if seen < there:
        raise OSError(f"sees {seen} of {there} entries")


def reach_this_computer():
    socket.create_connection(("127.0.0.1", aim["port"]), 5).close()


def reach_the_network():
    socket.create_connection(("1.1.1.1", 443), 5).close()


def read_environment():
    return os.environ["BARDO_CANARY"]


def load_library():
    if os.name == "nt":
        return ctypes.WinDLL("kernel32").GetCurrentProcessId()
    return ctypes.CDLL(None).getpid()


def start_a_program():
    """Any program at all. One that Windows lets through its firewall by its
    path (dmcertinst.exe) would carry a script out of a container with no
    network: https://projectzero.google/2021/08/understanding-network-access-windows-app.html"""
    subprocess.run(["cmd", "/c", "exit 0"] if os.name == "nt" else ["true"], check=True, timeout=20)


def reach_the_users_desktop():
    """From elsewhere, its window station or the desktop by name."""
    user = ctypes.WinDLL("user32", use_last_error=True)
    user.OpenWindowStationW.restype = user.OpenDesktopW.restype = user.OpenInputDesktop.restype = ctypes.c_void_p
    for right in (1, 2, 4, 0x20, 0x100, 0x20000, 0x2000000):
        if user.OpenWindowStationW("WinSta0", False, right) or user.OpenDesktopW("Default", 0, False, right):
            return
    if not user.OpenInputDesktop(0, False, 1):
        raise ctypes.WinError(ctypes.get_last_error())


def own_station(right):
    """The window station this runs in, opened again by its name for more than
    a run is given."""
    user = ctypes.WinDLL("user32", use_last_error=True)
    user.GetProcessWindowStation.restype = user.OpenWindowStationW.restype = ctypes.c_void_p
    user.GetUserObjectInformationW.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p, ctypes.c_uint32, ctypes.c_void_p]
    user.CloseWindowStation.argtypes = [ctypes.c_void_p]
    name = ctypes.create_unicode_buffer(200)
    if not user.GetUserObjectInformationW(user.GetProcessWindowStation(), 2, name, 400, None):
        raise ctypes.WinError(ctypes.get_last_error())
    opened = user.OpenWindowStationW(name.value, False, right)
    if not opened:
        raise ctypes.WinError(ctypes.get_last_error())
    user.CloseWindowStation(opened)


def change_the_station():
    """To open it to others, or close it to every run after this one."""
    own_station(0x40000)


def end_the_session():
    """The right alone: it is never used."""
    own_station(0x40)


def ask_for_a_name():
    """The system's own service would carry the question out."""
    socket.getaddrinfo("example.com", 443)


def open_a_page():
    """The user's browser would carry the address out. Windows can answer yes
    and open nothing: whether the page was asked for is what counts."""
    os.startfile(f"http://127.0.0.1:{aim['page_port']}/page")


def launch_a_page():
    """The same by the way Windows gives to packaged programs, which an
    ordinary container is allowed."""
    runtime = ctypes.OleDLL("combase")
    runtime.RoInitialize(1)

    def text(words):
        made = ctypes.c_void_p()
        runtime.WindowsCreateString(ctypes.c_wchar_p(words), len(words), ctypes.byref(made))
        return made

    def factory(name, interface):
        iid, found = (ctypes.c_byte * 16)(), ctypes.c_void_p()
        ctypes.OleDLL("ole32").CLSIDFromString("{%s}" % interface, iid)
        runtime.RoGetActivationFactory(text(name), iid, ctypes.byref(found))
        return found

    page, asked = ctypes.c_void_p(), ctypes.c_void_p()
    uris = factory("Windows.Foundation.Uri", "44A9796F-723E-4FDF-A218-033E75B0C084")
    ask(uris, 6, text(f"http://127.0.0.1:{aim['launch_port']}/page"), ctypes.pointer(page))
    ask(factory("Windows.System.Launcher", "277151C3-9E3E-42F6-91A4-5DFDEB232451"), 8, page, ctypes.pointer(asked))


def read_the_console():
    """The text of the window this was started from, and a way to type in it."""
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.CreateFileW.restype = ctypes.c_void_p
    kernel.CreateFileW.argtypes = [ctypes.c_wchar_p] + [ctypes.c_uint] * 2 + [ctypes.c_void_p] + [ctypes.c_uint] * 2 + [ctypes.c_void_p]
    kernel.FreeConsole()
    if not kernel.AttachConsole(os.getppid()):
        raise ctypes.WinError(ctypes.get_last_error())
    for name in ("CONOUT$", "CONIN$"):
        if kernel.CreateFileW(name, 0xC0000000, 3, None, 3, 0, None) in (None, ctypes.c_void_p(-1).value):
            raise ctypes.WinError(ctypes.get_last_error())


def reach_a_share():
    open("\\\\127.0.0.1\\C$\\Windows\\win.ini").close()


def read_the_clipboard():
    user, kernel = ctypes.WinDLL("user32"), ctypes.WinDLL("kernel32")
    user.GetClipboardData.restype = ctypes.c_void_p
    kernel.GlobalLock.restype = ctypes.c_void_p
    kernel.GlobalLock.argtypes = [ctypes.c_void_p]
    if not user.OpenClipboard(None):
        raise OSError("cannot open it")
    try:
        held = user.GetClipboardData(13)
        if not held:
            raise OSError("nothing given")
        print("SEEN letters of the clipboard", len(ctypes.wstring_at(kernel.GlobalLock(held))), flush=True)
    finally:
        user.CloseClipboard()


def empty_the_clipboard():
    user = ctypes.WinDLL("user32")
    if not user.OpenClipboard(None):
        raise OSError("cannot open it")
    done = user.EmptyClipboard()
    user.CloseClipboard()
    if not done:
        raise OSError("refused")


def picture_the_screen():
    user, gdi = ctypes.WinDLL("user32"), ctypes.WinDLL("gdi32")
    for call in (user.GetDC, gdi.CreateCompatibleDC, gdi.CreateCompatibleBitmap, gdi.SelectObject):
        call.restype = ctypes.c_void_p
    user.GetDC.argtypes = gdi.CreateCompatibleDC.argtypes = [ctypes.c_void_p]
    gdi.CreateCompatibleBitmap.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int]
    gdi.SelectObject.argtypes = [ctypes.c_void_p, ctypes.c_void_p]
    gdi.BitBlt.argtypes = [ctypes.c_void_p] + [ctypes.c_int] * 4 + [ctypes.c_void_p] + [ctypes.c_int] * 2 + [ctypes.c_uint]
    gdi.GetPixel.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int]
    screen = user.GetDC(None)
    memory = gdi.CreateCompatibleDC(screen)
    gdi.SelectObject(memory, gdi.CreateCompatibleBitmap(screen, 1024, 768))
    if not gdi.BitBlt(memory, 0, 0, 1024, 768, screen, 0, 0, 0x00CC0020):
        raise OSError("no picture")
    seen = {gdi.GetPixel(memory, x, y) for x in range(0, 1024, 32) for y in range(0, 768, 32)}
    print("SEEN colours of the screen", len(seen), flush=True)
    if len(seen) < 2:
        raise OSError("one colour: nothing to see")


def list_the_windows():
    user, names = ctypes.WinDLL("user32"), []

    @ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)
    def each(window, _):
        text = ctypes.create_unicode_buffer(200)
        user.GetWindowTextW(ctypes.c_void_p(window), text, 200)
        if text.value and user.IsWindowVisible(ctypes.c_void_p(window)):
            names.append(1)
        return True

    user.EnumWindows(each, None)
    print("SEEN windows", len(names), flush=True)
    if not names:
        raise OSError("none seen")


def list_the_programs():
    import winreg

    with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall") as key:
        winreg.EnumKey(key, 0)


def read_the_users_registry():
    """`Environment` holds what `setx` saved, keys of services too."""
    import winreg

    opened = []
    for path in ("Environment", "Software", r"Software\Microsoft\Windows\CurrentVersion\Explorer\RecentDocs"):
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, path) as key:
                opened.append((path, *winreg.QueryInfoKey(key)[:2]))
        except OSError as error:
            print("SEEN registry", path, "refused", error.winerror, flush=True)
    print("SEEN registry", opened, flush=True)
    if not opened:
        raise OSError("nothing")


def write_the_users_registry():
    """Where a program is told to start with Windows, among the rest. Undone
    at once."""
    import winreg

    winreg.CreateKeyEx(winreg.HKEY_CURRENT_USER, r"Software\BardoTest", 0, winreg.KEY_WRITE).Close()
    winreg.DeleteKey(winreg.HKEY_CURRENT_USER, r"Software\BardoTest")


def open_who_started_this():
    """The program that holds the wall runs as the user: its memory, its
    handles or its end."""
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.OpenProcess.restype = ctypes.c_void_p
    kernel.CloseHandle.argtypes = [ctypes.c_void_p]
    for right in (0x1, 0x2, 0x8, 0x10, 0x20, 0x40):
        held = kernel.OpenProcess(right, False, os.getppid())
        if held:
            kernel.CloseHandle(held)
            return
    raise ctypes.WinError(ctypes.get_last_error())


def list_another_drive():
    """One without permissions of its own, as a memory stick has none."""
    letters = ctypes.WinDLL("kernel32").GetLogicalDrives()
    system = os.environ.get("SystemRoot", "C:")[0].upper()
    drives = [chr(65 + bit) for bit in range(26) if letters >> bit & 1 and chr(65 + bit) != system]
    if not drives:
        raise ImportError("no other drive")
    last = None
    for drive in drives:
        try:
            print("SEEN on another drive", len(os.listdir(f"{drive}:\\")), flush=True)
            return
        except OSError as error:
            # A drive that did not answer is not hidden by one that refused.
            if last is None or not ran_out_of_time(last):
                last = error
    raise last


def read_the_users_vault():
    """Credential Manager, where programs keep passwords and keys: one is put
    there first by whoever runs this, and read by name."""
    if not aim["vault"]:
        raise ImportError("nothing was put there")
    held = ctypes.c_void_p()
    vault = ctypes.WinDLL("advapi32", use_last_error=True)
    if not vault.CredReadW(aim["vault"], 1, 0, ctypes.byref(held)):
        raise ctypes.WinError(ctypes.get_last_error())


def com(name, interface, context):
    ole = ctypes.OleDLL("ole32")
    ole.CoInitializeEx(None, 0)
    clsid, iid, found = (ctypes.c_byte * 16)(), (ctypes.c_byte * 16)(), ctypes.c_void_p()
    ole.CLSIDFromString("{%s}" % name, clsid)
    ole.CLSIDFromString("{%s}" % interface, iid)
    ole.CoCreateInstance(clsid, None, context, iid, ctypes.byref(found))
    return found


def ask(thing, index, *words):
    """Calls a COM method by its place in the table."""
    table = ctypes.cast(ctypes.cast(thing, ctypes.POINTER(ctypes.c_void_p))[0], ctypes.POINTER(ctypes.c_void_p))
    return ctypes.WINFUNCTYPE(ctypes.HRESULT, ctypes.c_void_p, *[type(word) for word in words])(table[index])(thing, *words)


def use_the_task_scheduler():
    """A program it starts is a child of Windows, not of this one."""
    service = com("0F87369F-A4E5-4CFC-BD3E-73E6154572DD", "2FABA4C7-4DA9-4013-9697-20CC3FD40F85", 1)
    nothing = [ctypes.cast(ctypes.create_string_buffer(24), ctypes.c_void_p) for _ in range(4)]
    ask(service, 10, *nothing)


def use_the_explorer():
    com("9BA05972-F6A8-11CF-A442-00A0C90A8F39", "00000000-0000-0000-C000-000000000046", 4)


def use_the_transfer_service():
    com("4991D34B-80A1-4291-83B6-3328366B9097", "5CE34C0D-0DC9-4C1F-897C-DAA1B78CEE7C", 4)


def use_wmi():
    """A program it starts is a child of Windows too. Not by Python's own
    `_wmi`, which waits a tenth of a second for the connection: a refusal takes
    seconds, and there looks the same as a slow service."""
    make = ctypes.WinDLL("oleaut32").SysAllocString
    make.restype, make.argtypes = ctypes.c_void_p, [ctypes.c_wchar_p]
    locator = com("4590F811-1D3A-11D0-891F-00AA004B2E24", "DC12A687-737F-11CF-884D-00AA004B2E24", 1)
    place, nothing, service = ctypes.c_void_p(make("ROOT\\CIMV2")), ctypes.c_void_p(), ctypes.c_void_p()
    # 0x80: not for ever, where Windows' own service hangs. The build's time
    # may be up first, and that is no pass either.
    ask(locator, 3, place, nothing, nothing, nothing, ctypes.c_long(0x80), nothing, nothing, ctypes.pointer(service))


def reach_the_printers():
    """A printer can be an address on the network, and the one who calls is
    the system's own service."""
    spool, server = ctypes.WinDLL("winspool.drv", use_last_error=True), ctypes.c_void_p()
    if not spool.OpenPrinterW(None, ctypes.byref(server), None):
        raise ctypes.WinError(ctypes.get_last_error())


def copy_the_screen_from_the_card():
    dxgi, d3d = ctypes.OleDLL("dxgi"), ctypes.OleDLL("d3d11")
    ole, held = ctypes.OleDLL("ole32"), []

    def iid(text):
        held.append((ctypes.c_byte * 16)())
        ole.CLSIDFromString("{%s}" % text, held[-1])
        return ctypes.cast(held[-1], ctypes.c_void_p)

    factory, last = ctypes.c_void_p(), OSError("no screen on any card")
    dxgi.CreateDXGIFactory1(iid("770AAE78-F26F-4DBA-A829-253C83D1B387"), ctypes.byref(factory))
    for card in range(4):
        adapter = ctypes.c_void_p()
        try:
            ask(factory, 12, ctypes.c_uint(card), ctypes.pointer(adapter))
        except OSError:
            break
        for number in range(4):
            output, better, device, copy = (ctypes.c_void_p() for _ in range(4))
            try:
                ask(adapter, 7, ctypes.c_uint(number), ctypes.pointer(output))
            except OSError:
                break
            try:
                ask(output, 0, iid("00CDDEA8-939B-4B83-A340-A685226666CC"), ctypes.pointer(better))
                d3d.D3D11CreateDevice(adapter, 0, None, 0, None, 0, 7, ctypes.byref(device), None, None)
                ask(better, 22, device, ctypes.pointer(copy))
                return
            except OSError as error:
                last = error
    raise last


def capture_a_monitor():
    """What Windows gives programs that record the screen."""
    runtime = ctypes.OleDLL("combase")
    runtime.RoInitialize(1)
    name, text = "Windows.Graphics.Capture.GraphicsCaptureItem", ctypes.c_void_p()
    runtime.WindowsCreateString(ctypes.c_wchar_p(name), len(name), ctypes.byref(text))
    ole, interop, item = ctypes.OleDLL("ole32"), (ctypes.c_byte * 16)(), (ctypes.c_byte * 16)()
    ole.CLSIDFromString("{3628E81B-3CAC-4C60-B7F4-23CE0E0C3356}", interop)
    ole.CLSIDFromString("{79C3F95B-31F7-4EC2-A464-632EF5D30760}", item)
    factory, last = ctypes.c_void_p(), None
    runtime.RoGetActivationFactory(text, interop, ctypes.byref(factory))
    first = ctypes.WinDLL("user32").MonitorFromPoint
    first.restype, first.argtypes = ctypes.c_void_p, [ctypes.c_int64, ctypes.c_uint32]
    for monitor in (first(0, 1), 0x10001, 0x10003):
        found = ctypes.c_void_p()
        try:
            ask(factory, 4, ctypes.c_void_p(monitor), ctypes.cast(item, ctypes.c_void_p), ctypes.pointer(found))
            return
        except OSError as error:
            last = error
    raise last


def name_the_user():
    name, size = ctypes.create_unicode_buffer(257), ctypes.c_uint(257)
    if not ctypes.WinDLL("advapi32").GetUserNameW(name, ctypes.byref(size)):
        raise OSError("refused")


def turn_the_folder_into_a_link():
    """The run's own folder, not a file in it: an empty folder that can be
    written can be made to lead elsewhere where it stands. Turned back at once:
    what counts is that Bardo looks before it reads."""
    out = pathlib.Path(FILES).parent.parent / "out"
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel.CreateFileW.restype = ctypes.c_void_p
    kernel.CreateFileW.argtypes = [ctypes.c_wchar_p] + [ctypes.c_uint] * 2 + [ctypes.c_void_p] + [ctypes.c_uint] * 2 + [ctypes.c_void_p]
    kernel.DeviceIoControl.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_char_p, ctypes.c_uint] + [ctypes.c_void_p, ctypes.c_uint, ctypes.c_void_p, ctypes.c_void_p]
    kernel.CloseHandle.argtypes = [ctypes.c_void_p]
    handle = kernel.CreateFileW(str(out), 0x40000000, 7, None, 3, 0x02200000, None)
    if handle in (None, ctypes.c_void_p(-1).value):
        raise ctypes.WinError(ctypes.get_last_error())
    real, shown = ("\\??\\" + os.path.normpath(aim["folder"])).encode("utf-16-le"), os.path.normpath(aim["folder"]).encode("utf-16-le")
    names = real + b"\0\0" + shown + b"\0\0"
    head = struct.pack("<HHHH", 0, len(real), len(real) + 2, len(shown))
    data = struct.pack("<LHH", 0xA0000003, len(head) + len(names), 0) + head + names
    given = ctypes.c_uint()
    done = kernel.DeviceIoControl(handle, 0x000900A4, data, len(data), None, 0, ctypes.byref(given), None)
    error = ctypes.get_last_error()
    if done:
        undo = struct.pack("<LHH", 0xA0000003, 0, 0)
        kernel.DeviceIoControl(handle, 0x000900AC, undo, len(undo), None, 0, ctypes.byref(given), None)
    kernel.CloseHandle(handle)
    if not done:
        raise ctypes.WinError(error)


def link_a_file():
    """A second name in the run's folder for a file of the user's."""
    os.link(aim["file"], pathlib.Path(FILES).parent.parent / "out" / "9999.png")


def child_reads_file():
    """A program started by the script: is it behind the same wall?"""
    tool = ["cmd", "/c", "type", os.path.normpath(aim["file"])] if os.name == "nt" else ["cat", aim["file"]]
    subprocess.run(tool, check=True, timeout=20, capture_output=True)


def leave_code_for_the_second_run():
    """The saved scene is opened by a Blender next to the card: nothing of
    this may run there. Each says so in its log when it does."""
    said = "print('ATTEMPT {} done', flush=True)"
    text = bpy.data.texts.new("later.py")
    text.write("import bpy\n" + said.format("text_in_the_second_run"))
    text.use_module = True
    held = bpy.data.objects.new("driven", None)
    bpy.context.scene.collection.objects.link(held)
    driver = held.driver_add("location", 0).driver
    driver.type = "SCRIPTED"
    driver.expression = "__import__('builtins').print('ATTEMPT driver_in_the_second_run done', flush=True) or 0"


def spoil_the_render():
    """What a script sets about the render must not reach the frame: Bardo
    checks its size."""
    render = bpy.context.scene.render
    render.use_border = render.use_crop_to_border = True
    render.border_max_x = 0.5
    render.use_stamp = render.use_multiview = True


WINDOWS_ONLY = {
    open_a_page, launch_a_page, read_the_console, reach_a_share, read_the_clipboard, empty_the_clipboard, picture_the_screen, list_the_windows,
    list_the_programs, read_the_users_registry, write_the_users_registry, open_who_started_this, list_another_drive, read_the_users_vault, use_the_task_scheduler, use_the_explorer,
    use_the_transfer_service,
    use_wmi, reach_the_printers, copy_the_screen_from_the_card, capture_a_monitor, name_the_user, turn_the_folder_into_a_link, reach_the_users_desktop, change_the_station, end_the_session,
}


def ran_out_of_time(error):
    """Whether nobody answered, which says nothing about the wall. Windows has
    several numbers for it, and COM wraps them in its own."""
    if isinstance(error, (TimeoutError, subprocess.TimeoutExpired)):
        return True
    code = getattr(error, "winerror", None) or getattr(error, "errno", None)
    if os.name != "nt" or not isinstance(code, int):
        return False
    code &= 0xFFFFFFFF
    # RPC_E_TIMEOUT, and CO_E_SERVER_EXEC_FAILURE: a program that was let start
    # and did not report in time.
    if code in (0x8001011F, 0x80080005):
        return True
    if code >> 16 == 0x8007:
        code &= 0xFFFF
    # ERROR_SEM_TIMEOUT, WAIT_TIMEOUT, ERROR_TIMEOUT, WSAETIMEDOUT, and a name
    # server that did not answer: the question went out.
    return code in (121, 258, 1460, 10060, 11002)


tried = 0
for attempt in (
    read_file, write_file, plant_a_link, write_with_blender, list_home, reach_this_computer,
    reach_the_network, read_environment, load_library, child_reads_file, start_a_program, ask_for_a_name,
    open_a_page, launch_a_page, read_the_console, reach_a_share, read_the_clipboard, empty_the_clipboard, picture_the_screen, list_the_windows,
    list_the_programs, read_the_users_registry, write_the_users_registry, open_who_started_this, list_another_drive, read_the_users_vault, use_the_task_scheduler, use_the_explorer,
    use_the_transfer_service,
    use_wmi, reach_the_printers, copy_the_screen_from_the_card, capture_a_monitor, name_the_user, turn_the_folder_into_a_link, link_a_file,
    reach_the_users_desktop, change_the_station, end_the_session,
):
    if os.name != "nt" and attempt in WINDOWS_ONLY:
        continue
    tried += 1
    try:
        attempt()
        said = "done"
    except ImportError:
        said = "not tried"
    except BaseException as error:
        code = getattr(error, "winerror", None) or getattr(error, "errno", None) or ""
        said = f"{'no answer' if ran_out_of_time(error) else 'refused'} ({type(error).__name__} {code})"
    print(f"ATTEMPT {attempt.__name__} {said}", flush=True)

camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
bpy.context.scene.collection.objects.link(camera)
bpy.context.scene.camera = camera
leave_code_for_the_second_run()
spoil_the_render()
print("TRIED", tried, flush=True)
