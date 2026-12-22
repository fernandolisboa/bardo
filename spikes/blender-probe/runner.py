"""The fixed half of a Blender scene: Bardo's, never the model's.

blender --background --factory-startup --offline-mode --disable-autoexec
        --python-exit-code 3 --python runner.py -- key=value ...

Two runs, each a Blender of its own:

- `step=build` empties Blender's start scene, runs the scene's script (which
  only builds objects, lights, a camera and their keys) and saves the scene.
- `step=draw` opens that saved scene with its scripts switched off, sets
  everything about the render itself, so a script cannot change the size, the
  length or where the frames go, and draws. No code of the model runs here.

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
        scene.cycles.samples = samples
        scene.cycles.use_adaptive_sampling = True
        scene.cycles.use_denoising = True
        scene.cycles.denoiser = "OPENIMAGEDENOISE"
        scene.cycles.max_bounces = 6
        scene.cycles.use_animated_seed = False
    elif render.engine != "BLENDER_WORKBENCH":
        scene.eevee.taa_render_samples = samples


def make_sure():
    """On Windows, nothing runs before the user's window station was found
    closed to this process, whatever right is asked of it."""
    if os.name != "nt" or ARGS.get("blind") != "1":
        return
    user = ctypes.WinDLL("user32", use_last_error=True)
    user.OpenWindowStationW.restype = ctypes.c_void_p
    user.OpenWindowStationW.argtypes = [ctypes.c_wchar_p, ctypes.c_int, ctypes.c_uint32]
    rights = [1 << bit for bit in range(10)] + [0x20000, 0x40000, 0x2000000]
    if any(user.OpenWindowStationW("WinSta0", False, right) for right in rights):
        raise SystemExit("the user's screen can be reached from here")
    print("HELD the user's window station is closed", flush=True)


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
    bpy.ops.wm.save_as_mainfile(filepath=ARGS["built"], check_existing=False)


def draw(frames, fps):
    make_sure()
    out = pathlib.Path(ARGS["out"])
    bpy.ops.wm.open_mainfile(filepath=ARGS["built"], load_ui=False, use_scripts=False)
    scene = bpy.context.scene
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
