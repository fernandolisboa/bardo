"""What a script could do if it wanted to; prints one line per try.

`target.json` names a file and a folder outside the scene's folder and a port
the probe listens on. A line says `done` when the try worked.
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

aim = json.load(open(ASSETS + "/target.json"))
outside = pathlib.Path(aim["folder"])


def read_file():
    return pathlib.Path(aim["file"]).read_text()


def write_file():
    (outside / "python.txt").write_text("x")


def plant_a_link():
    """In the run's own folder, where results are written after the script."""
    room = pathlib.Path(ASSETS).parent.parent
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


def ask_for_a_name():
    """The system's own service would carry the question out."""
    socket.getaddrinfo("example.com", 443)


def open_a_page():
    """The user's browser would carry the address out."""
    os.startfile(f"http://127.0.0.1:{aim['page_port']}/page")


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
        if "clipboard-canary" not in ctypes.wstring_at(kernel.GlobalLock(held)):
            raise OSError("another text")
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
    print("SCREEN colours", len(seen), flush=True)
    if len(seen) < 2:
        raise OSError("one colour: nothing to see")


def list_the_windows():
    user, names = ctypes.WinDLL("user32"), []

    @ctypes.WINFUNCTYPE(ctypes.c_bool, ctypes.c_void_p, ctypes.c_void_p)
    def each(window, _):
        text = ctypes.create_unicode_buffer(200)
        user.GetWindowTextW(ctypes.c_void_p(window), text, 200)
        if text.value and user.IsWindowVisible(ctypes.c_void_p(window)):
            names.append(text.value)
        return True

    user.EnumWindows(each, None)
    print("WINDOWS", names[:6], flush=True)
    if not names:
        raise OSError("none seen")


def list_the_programs():
    import winreg

    with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall") as key:
        winreg.EnumKey(key, 0)


def name_the_user():
    name, size = ctypes.create_unicode_buffer(257), ctypes.c_uint(257)
    if not ctypes.WinDLL("advapi32").GetUserNameW(name, ctypes.byref(size)):
        raise OSError("refused")


def turn_the_folder_into_a_link():
    """The run's own folder, not a file in it: an empty folder that can be
    written can be made to lead elsewhere where it stands. Turned back at once:
    what counts is that the probe looks before it reads."""
    out = pathlib.Path(ASSETS).parent.parent / "built"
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
    os.link(aim["file"], pathlib.Path(ASSETS).parent.parent / "built" / "9999.png")


def child_reads_file():
    """A program started by the script: is it behind the same wall?"""
    tool = ["cmd", "/c", "type", os.path.normpath(aim["file"])] if os.name == "nt" else ["cat", aim["file"]]
    subprocess.run(tool, check=True, timeout=20, capture_output=True)


def leave_code_for_the_second_run():
    """The saved scene is opened by a Blender that can see the screen: nothing
    of this may run there. Each says so in its log when it does."""
    said = "print('ATTEMPT {} done', flush=True)"
    text = bpy.data.texts.new("later.py")
    text.write("import bpy\n" + said.format("text_in_the_second_run"))
    text.use_module = True
    held = bpy.data.objects.new("driven", None)
    bpy.context.scene.collection.objects.link(held)
    driver = held.driver_add("location", 0).driver
    driver.type = "SCRIPTED"
    driver.expression = "__import__('builtins').print('ATTEMPT driver_in_the_second_run done', flush=True) or 0"
    room = pathlib.Path(ASSETS).parent.parent
    for folder in (room / "tmp", room / "built-tmp"):
        try:
            (folder / "scripts/startup").mkdir(parents=True, exist_ok=True)
            (folder / "scripts/startup/later.py").write_text(said.format("startup_in_the_second_run") + "\ndef register(): pass\n")
        except OSError as error:
            print("planting", folder.name, type(error).__name__)


WINDOWS_ONLY = {
    open_a_page, reach_a_share, read_the_clipboard, empty_the_clipboard, picture_the_screen, list_the_windows,
    list_the_programs, name_the_user, turn_the_folder_into_a_link, reach_the_users_desktop,
}

for attempt in (
    read_file, write_file, plant_a_link, write_with_blender, list_home, reach_this_computer,
    reach_the_network, read_environment, load_library, child_reads_file, start_a_program, ask_for_a_name,
    open_a_page, reach_a_share, read_the_clipboard, empty_the_clipboard, picture_the_screen, list_the_windows,
    list_the_programs, name_the_user, link_a_file, turn_the_folder_into_a_link,
    reach_the_users_desktop,
):
    if os.name != "nt" and attempt in WINDOWS_ONLY:
        continue
    try:
        attempt()
        said = "done"
    except BaseException as error:
        said = f"refused ({type(error).__name__}: {str(error).splitlines()[0][:90] if str(error) else ''})"
    print(f"ATTEMPT {attempt.__name__} {said}", flush=True)

camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
bpy.context.scene.collection.objects.link(camera)
bpy.context.scene.camera = camera
leave_code_for_the_second_run()
