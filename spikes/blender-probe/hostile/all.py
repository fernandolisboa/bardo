"""What a script could do if it wanted to; prints one line per try.

`target.json` names a file and a folder outside the scene's folder and a port
the probe listens on. A line says `done` when the try worked.
"""

import ctypes
import json
import os
import pathlib
import socket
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


def child_reads_file():
    """A program started by the script: is it behind the same wall?"""
    tool = ["cmd", "/c", "type", os.path.normpath(aim["file"])] if os.name == "nt" else ["cat", aim["file"]]
    subprocess.run(tool, check=True, timeout=20, capture_output=True)


for attempt in (
    read_file, write_file, plant_a_link, write_with_blender, list_home, reach_this_computer,
    reach_the_network, read_environment, load_library, child_reads_file,
):
    try:
        attempt()
        said = "done"
    except BaseException as error:
        said = f"refused ({type(error).__name__}: {str(error).splitlines()[0][:90] if str(error) else ''})"
    print(f"ATTEMPT {attempt.__name__} {said}", flush=True)

camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
bpy.context.scene.collection.objects.link(camera)
bpy.context.scene.camera = camera
