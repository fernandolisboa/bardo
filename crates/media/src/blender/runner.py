"""The fixed half of a 3D scene: Bardo's, never a model's.

blender --background --factory-startup --offline-mode --disable-autoexec
        --python-exit-code 3 --python runner.py -- key=value ...

Two runs draw a scene, each a Blender of its own behind the wall:

- `step=build` empties Blender's start scene, runs the scene's script (which
  only builds objects, lights, a camera and their keys) and saves the scene.
- `step=draw` opens that saved scene with its scripts switched off, moves what
  is in it to a scene of its own and sets everything about the render there, so
  a script cannot change the size, the length or where the frames go. It
  refuses what would still be code: shaders and cameras written in OSL.

`step=devices` runs no script and names what Cycles can draw with.

Keys: step (version, devices, build, draw), blind (1 where the screen must be out of reach), scene (a .py
file), files (the folder of what it reads), built (the saved scene), out
(folder for frames), device (CPU, OPTIX, CUDA, HIP, ONEAPI), size (WxH),
frames, fps, samples, only (a file with the frames to draw, in order).

It says `DREW <frame> <seconds>` as each frame is whole in its file.

Its first line is `READY <version>`: Blender started, in its wall.
`step=version` ends there.
"""

import ctypes
import os
import pathlib
import sys
import time

import bpy

print("READY", bpy.app.version_string, flush=True)
ARGS = dict(pair.split("=", 1) for pair in sys.argv[sys.argv.index("--") + 1 :])


def cards(kind):
    """The devices of a kind, asked of its driver."""
    held = bpy.context.preferences.addons["cycles"].preferences
    try:
        held.compute_device_type = kind
    except TypeError:
        # This Blender was built without it.
        return held, []
    held.get_devices()
    return held, [one for one in held.devices if one.type == kind]


def settle(scene, frames, fps):
    render = scene.render
    render.engine = "CYCLES"
    render.resolution_x, render.resolution_y = map(int, ARGS["size"].split("x"))
    render.resolution_percentage = 100
    render.fps, render.fps_base = fps, 1.0
    render.film_transparent = False
    render.use_compositing = render.use_sequencer = False
    render.use_persistent_data = True
    render.image_settings.file_format = "PNG"
    render.image_settings.color_mode = "RGB"
    render.image_settings.color_depth = "8"
    render.image_settings.compression = 5
    scene.frame_start, scene.frame_end, scene.frame_step = 1, frames, 1
    kind = ARGS["device"]
    if kind != "CPU":
        held, found = cards(kind)
        for one in held.devices:
            one.use = one in found
        if not found:
            # Cycles would quietly draw on the processor.
            raise SystemExit(f"NO DEVICE {kind}")
        scene.cycles.device = "GPU"
    scene.cycles.shading_system = False
    scene.cycles.samples = int(ARGS["samples"])
    scene.cycles.use_adaptive_sampling = True
    scene.cycles.use_denoising = True
    scene.cycles.denoiser = "OPENIMAGEDENOISE"
    scene.cycles.max_bounces = 6
    scene.cycles.use_animated_seed = False


def make_sure():
    """On Windows, no script runs before this process was found out of reach
    of the user's screen. Asking for the user's window station is not enough:
    a sandbox is refused it even where it started, on the user's desktop."""
    if os.name != "nt" or ARGS["blind"] != "1":
        return
    user = ctypes.WinDLL("user32", use_last_error=True)
    for call in (user.GetProcessWindowStation, user.OpenWindowStationW, user.OpenDesktopW, user.OpenInputDesktop):
        call.restype = ctypes.c_void_p
    user.GetUserObjectInformationW.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_void_p, ctypes.c_uint32, ctypes.c_void_p]
    name = ctypes.create_unicode_buffer(200)
    if not user.GetUserObjectInformationW(user.GetProcessWindowStation(), 2, name, 400, None):
        raise ctypes.WinError(ctypes.get_last_error())
    rights = [1 << bit for bit in range(10)] + [0x20000, 0x40000, 0x2000000]
    if (
        name.value.lower() == "winsta0"
        or any(user.OpenWindowStationW("WinSta0", False, right) for right in rights)
        or any(user.OpenDesktopW("Default", 0, False, right) for right in rights)
        or any(user.OpenInputDesktop(0, False, right) for right in rights)
    ):
        raise SystemExit("SEEN the user's screen can be reached from here")
    print("HELD away from the user's screen", flush=True)


def is_plain(camera):
    return camera.type == "CAMERA" and camera.data.type in ("PERSP", "ORTHO")


def has_code(camera):
    """A lens written in OSL, whatever kind the camera says it is now: a key
    or a driver can change that at any frame."""
    return any(getattr(camera, item, None) for item in ("custom_shader", "custom_bytecode", "custom_bytecode_hash", "custom_filepath"))


def clean(old):
    """A scene of Bardo's with what the script built: whatever the script set
    about rendering (borders, stamps, views, compositing) stays behind."""
    if old.camera is None or old.camera.type != "CAMERA":
        raise SystemExit("REFUSED no camera")
    cuts = [mark for mark in old.timeline_markers if mark.camera]
    if any(map(has_code, bpy.data.cameras)):
        raise SystemExit("REFUSED a shader with code of its own")
    if not all(is_plain(one) for one in [old.camera, *(mark.camera for mark in cuts)]):
        raise SystemExit("REFUSED a camera of another kind")
    holders = [bpy.data.materials, bpy.data.worlds, bpy.data.lights]
    trees = [one.node_tree for held in holders for one in held if one.node_tree] + list(bpy.data.node_groups)
    if any(node.type == "SCRIPT" for tree in trees for node in tree.nodes):
        raise SystemExit("REFUSED a shader with code of its own")
    new = bpy.data.scenes.new("bardo")
    new.world, new.camera = old.world, old.camera
    for item in ("view_transform", "look", "exposure", "gamma"):
        setattr(new.view_settings, item, getattr(old.view_settings, item))
    for mark in cuts:
        new.timeline_markers.new(mark.name, frame=mark.frame).camera = mark.camera
    for child in old.collection.children:
        new.collection.children.link(child)
    for one in old.collection.objects:
        new.collection.objects.link(one)
    bpy.context.window.scene = new
    for other in list(bpy.data.scenes):
        if other != new:
            bpy.data.scenes.remove(other)
    return new


def build():
    frames, fps = int(ARGS["frames"]), int(ARGS["fps"])
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.render.fps = fps
    scene.frame_start, scene.frame_end = 1, frames
    # New keys are straight lines; a script asks for an ease where it wants one.
    bpy.context.preferences.edit.keyframe_new_interpolation_type = "LINEAR"

    path = pathlib.Path(ARGS["scene"])
    code = compile(path.read_text(encoding="utf-8"), path.name, "exec")
    make_sure()
    exec(code, {"__name__": "scene", "FRAMES": frames, "FPS": fps, "FILES": ARGS["files"]})
    if bpy.context.scene.camera is None:
        raise SystemExit("REFUSED no camera")
    bpy.ops.file.pack_all()
    bpy.ops.wm.save_as_mainfile(filepath=ARGS["built"], check_existing=False)


def draw():
    make_sure()
    out = pathlib.Path(ARGS["out"])
    bpy.ops.wm.open_mainfile(filepath=ARGS["built"], load_ui=False, use_scripts=False)
    scene = clean(bpy.context.scene)
    settle(scene, int(ARGS["frames"]), int(ARGS["fps"]))
    for frame in map(int, pathlib.Path(ARGS["only"]).read_text(encoding="ascii").split()):
        began = time.perf_counter()
        scene.frame_set(frame)
        # The camera as this frame has it, moved by its keys and drivers.
        if not is_plain(scene.camera.evaluated_get(bpy.context.evaluated_depsgraph_get())):
            raise SystemExit("REFUSED a camera of another kind")
        scene.render.filepath = str(out / f"{frame:04d}.png")
        bpy.ops.render.render(write_still=True)
        print("DREW", frame, round(time.perf_counter() - began, 3), flush=True)


def devices():
    make_sure()
    for kind in ("OPTIX", "CUDA", "HIP", "ONEAPI"):
        for one in cards(kind)[1]:
            print("DEVICE", kind, one.name, flush=True)


{"version": lambda: None, "build": build, "draw": draw, "devices": devices}[ARGS["step"]]()
