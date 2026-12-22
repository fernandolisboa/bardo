"""The fixed half of a Blender scene: Bardo's, never the model's.

blender --background --factory-startup --offline-mode --disable-autoexec
        --python-exit-code 3 --python runner.py -- key=value ...

Two runs, each a Blender of its own:

- `step=build` empties Blender's start scene, runs the scene's script (which
  only builds objects, lights, a camera and their keys) and saves the scene.
- `step=draw` opens that saved scene with its scripts switched off, moves what
  is in it to a scene of its own and sets everything about the render there, so
  a script cannot change the size, the length or where the frames go. It
  refuses what would still be code: shaders and cameras written in OSL.

The script never has the card, and what has it runs no script. On Windows both
runs start where the user's screen cannot be seen; a card that is not reached
from there is used from the user's desktop, by the second run alone.

Keys: step, scene (a .py file), built (the saved scene), out (folder for
frames), assets (folder), blind (1 where the screen
must be out of reach), engine (CYCLES, EEVEE,
WORKBENCH), device (CPU, OPTIX, CUDA), size (WxH), frames, fps, samples, only
(frames to draw, comma separated; all when left out), report (JSON).
"""

import ctypes
import json
import os
import pathlib
import sys
import time

import bpy

ARGS = dict(pair.split("=", 1) for pair in sys.argv[sys.argv.index("--") + 1 :])


def engine_name(wanted):
    if wanted == "CYCLES":
        return "CYCLES"
    if wanted == "WORKBENCH":
        return "BLENDER_WORKBENCH"
    # 4.2 to 4.5 call EEVEE by another name than 4.1 and 5.0 onwards.
    return "BLENDER_EEVEE_NEXT" if bpy.app.version < (5, 0, 0) else "BLENDER_EEVEE"


def settle(scene, frames, fps):
    width, height = map(int, ARGS.get("size", "1920x1080").split("x"))
    samples = int(ARGS.get("samples", "32"))
    render = scene.render
    render.engine = engine_name(ARGS.get("engine", "CYCLES"))
    render.resolution_x, render.resolution_y = width, height
    render.resolution_percentage = 100
    render.fps, render.fps_base = fps, 1.0
    render.film_transparent = False
    render.use_compositing = render.use_sequencer = False
    render.use_persistent_data = True
    render.image_settings.file_format = "PNG"
    render.image_settings.color_mode = "RGB"
    render.image_settings.compression = 5
    scene.frame_start, scene.frame_end, scene.frame_step = 1, frames, 1
    if render.engine == "CYCLES":
        device = ARGS.get("device", "CPU")
        if device != "CPU":
            cycles = bpy.context.preferences.addons["cycles"].preferences
            cycles.compute_device_type = device
            cycles.get_devices()
            for one in cycles.devices:
                one.use = one.type == device
            if not any(one.use for one in cycles.devices):
                # Cycles would quietly draw on the processor.
                raise RuntimeError(f"Blender finds no {device} device from here")
            scene.cycles.device = "GPU"
        scene.cycles.shading_system = False
        scene.cycles.samples = samples
        scene.cycles.use_adaptive_sampling = True
        scene.cycles.use_denoising = True
        scene.cycles.denoiser = "OPENIMAGEDENOISE"
        scene.cycles.max_bounces = 6
        scene.cycles.use_animated_seed = False
    elif render.engine != "BLENDER_WORKBENCH":
        scene.eevee.taa_render_samples = samples


def make_sure():
    """On Windows, no script runs before this process was found out of reach
    of the user's screen. Asking for the user's window station is not enough:
    a sandbox is refused it even where it started, on the user's desktop."""
    if os.name != "nt" or ARGS.get("blind") != "1":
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
        raise SystemExit("the user's screen can be reached from here")
    print("HELD away from the user's screen", flush=True)


def clean(old):
    """A scene of Bardo's with what the script built: whatever the script set
    about rendering (borders, stamps, views, compositing) stays behind."""
    if old.camera is None or old.camera.type != "CAMERA":
        raise SystemExit("the saved scene has no camera")
    cuts = [mark for mark in old.timeline_markers if mark.camera]
    if any(one.type != "CAMERA" or one.data.type not in ("PERSP", "ORTHO") for one in [old.camera, *(mark.camera for mark in cuts)]):
        raise SystemExit("a camera of another kind")
    holders = [bpy.data.materials, bpy.data.worlds, bpy.data.lights]
    trees = [one.node_tree for held in holders for one in held if one.node_tree] + list(bpy.data.node_groups)
    if any(node.type == "SCRIPT" for tree in trees for node in tree.nodes):
        raise SystemExit("a shader with code of its own")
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


def build(frames, fps):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    scene = bpy.context.scene
    scene.render.fps = fps
    scene.frame_start, scene.frame_end = 1, frames
    # New keys are straight lines; a script asks for an ease where it wants one.
    bpy.context.preferences.edit.keyframe_new_interpolation_type = "LINEAR"

    path = pathlib.Path(ARGS["scene"])
    code = compile(path.read_text(encoding="utf-8"), path.name, "exec")
    make_sure()
    exec(code, {"__name__": "scene", "FRAMES": frames, "FPS": fps, "ASSETS": ARGS.get("assets", "")})
    if bpy.context.scene.camera is None:
        raise SystemExit("the script made no camera")
    bpy.ops.file.pack_all()
    bpy.ops.wm.save_as_mainfile(filepath=ARGS["built"], check_existing=False)


def draw(frames, fps):
    make_sure()
    out = pathlib.Path(ARGS["out"])
    bpy.ops.wm.open_mainfile(filepath=ARGS["built"], load_ui=False, use_scripts=False)
    scene = clean(bpy.context.scene)
    settle(scene, frames, fps)

    times = []
    only = [int(n) for n in ARGS["only"].split(",")] if "only" in ARGS else range(1, frames + 1)
    for frame in only:
        began = time.perf_counter()
        scene.frame_set(frame)
        scene.render.filepath = str(out / f"{frame:04d}.png")
        bpy.ops.render.render(write_still=True)
        times.append(round(time.perf_counter() - began, 3))
    report = {
        "blender": bpy.app.version_string,
        "engine": scene.render.engine,
        "size": [scene.render.resolution_x, scene.render.resolution_y],
        "samples": int(ARGS.get("samples", "32")),
        "objects": len(scene.objects),
        "frame_s": times,
    }
    pathlib.Path(ARGS["report"]).write_text(json.dumps(report) + "\n")
    print("REPORT", json.dumps(report))


{"build": build, "draw": draw}[ARGS["step"]](int(ARGS.get("frames", "150")), int(ARGS.get("fps", "30")))
