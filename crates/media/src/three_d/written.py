"""A scene a text model wrote, built. This half is Bardo's: it reads the
script before it runs, gives it what the contract promises, and refuses what a
saved scene cannot carry, each with a reason the model can mend.

None of this is the wall. Python has other ways to the same places, and
nothing counts on what is refused here.
"""

import ast
import json
import pathlib
import random
import time
import traceback

import bpy

HERE = pathlib.Path(FILES)
TOLD = json.loads((HERE / "told.json").read_text(encoding="utf-8"))
NAME = "scene script"
IMPORTS = {"bpy", "bmesh", "mathutils", "math", "random", "json"}
NAMES = {"open", "exec", "eval", "__import__"}
LATER = {
    "handlers": "a handler (bpy.app.handlers)",
    "timers": "a timer (bpy.app.timers)",
    "driver_add": "a driver (driver_add)",
}
SIMULATED = {"CLOTH", "DYNAMIC_PAINT", "EXPLODE", "FLUID", "PARTICLE_INSTANCE", "PARTICLE_SYSTEM", "SOFT_BODY"}
ENOUGH = 50_000_000


def refuse(why):
    """Ends the build: what follows the last WRONG is what a model is told."""
    print("\nWRONG\n" + why.encode("utf-8", "backslashreplace").decode("utf-8"), flush=True)
    raise SystemExit("the scene script was not taken")


def read(text):
    """The script as Python's own parser has it, or why it may not run."""
    try:
        tree = ast.parse(text, NAME)
    except SyntaxError as error:
        refuse(f"line {error.lineno}: it is not valid Python: {error.msg}")
    except (MemoryError, RecursionError, ValueError) as error:
        refuse(f"it is not valid Python: {error}")
    for node in ast.walk(tree):
        line = f"line {getattr(node, 'lineno', 0)}"
        if isinstance(node, (ast.Import, ast.ImportFrom)):
            wanted = [one.name for one in node.names] if isinstance(node, ast.Import) else [node.module or "."]
            for module in wanted:
                if module.split(".")[0] not in IMPORTS or getattr(node, "level", 0):
                    refuse(f"{line}: it imports {module}; only {', '.join(sorted(IMPORTS))} may be imported")
        for name in names_of(node):
            if name in NAMES:
                refuse(f"{line}: it uses {name}, which is not allowed")
            if "__" in name:
                refuse(f"{line}: it uses the name {name}; no name may have two underscores together")
            if name in LATER and isinstance(node, ast.Attribute):
                refuse(f"{line}: it sets {LATER[name]}, which a saved scene does not keep: use keyframes")
    try:
        return compile(tree, NAME, "exec")
    except SyntaxError as error:
        refuse(f"line {error.lineno}: it is not valid Python: {error.msg}")
    except (MemoryError, RecursionError, ValueError) as error:
        refuse(f"it is not valid Python: {error}")


def names_of(node):
    """Every name a part of the script says."""
    for item in ("id", "attr", "arg", "name", "asname", "rest"):
        name = getattr(node, item, None)
        if isinstance(name, str):
            yield name
    if isinstance(node, (ast.Global, ast.Nonlocal)):
        yield from node.names
    if isinstance(node, ast.ImportFrom):
        yield node.module or ""
    if isinstance(node, ast.MatchClass):
        yield from node.kwd_attrs
    # A name given as text: getattr(x, "__class__").
    if isinstance(node, ast.Constant) and isinstance(node.value, str) and node.value.startswith("__"):
        yield node.value


def run(code):
    random.seed(0)
    frames, fps = FRAMES, FPS
    cues = {int(word): min(frames, max(1, round(at * fps) + 1)) for word, at in TOLD["cues"].items()}
    colours = {name: (*light, 1.0) for name, light in TOLD["colours"].items()}
    began = time.monotonic()
    try:
        exec(code, {"__name__": "scene", "FRAMES": frames, "FPS": fps, "CUES": cues, "COLOURS": colours})
    except SystemExit:
        refuse("it ended Blender by itself")
    except BaseException as error:
        refuse(said(error))
    return time.monotonic() - began


def said(error):
    """An error with the script's own lines, and none of Bardo's."""
    lines = (HERE / "script.py").read_text(encoding="utf-8").splitlines()
    places = []
    for place in traceback.extract_tb(error.__traceback__):
        if place.filename == NAME and place.lineno and place.lineno <= len(lines):
            places.append(f"line {place.lineno}: {lines[place.lineno - 1].strip()[:200]}")
    what = str(error).strip()[:1500]
    return "\n".join(places[-4:] + [f"{type(error).__name__}: {what}"])


def held():
    """Every block of data Blender has, by what holds it."""
    for name in dir(bpy.data):
        blocks = getattr(bpy.data, name, None)
        if isinstance(blocks, bpy.types.bpy_prop_collection):
            for block in blocks:
                if isinstance(block, bpy.types.ID):
                    yield block
                    tree = getattr(block, "node_tree", None)
                    if tree:
                        yield tree


def check():
    """What a saved scene would lose, or Bardo cannot answer for."""
    data = bpy.data
    nodes = [node.bl_idname for tree in data.node_groups for node in tree.nodes]
    if data.fonts or any(isinstance(one, bpy.types.TextCurve) for one in data.curves) or "GeometryNodeStringToCurves" in nodes:
        refuse("it makes a text object; the scene may hold no text")
    for block in held():
        moved = getattr(block, "animation_data", None)
        if moved and moved.drivers:
            refuse(f"it sets a driver on {block.name}; use keyframes")
    if any(calls for name, calls in handlers() if len(calls) > BEFORE.get(name, 0)):
        refuse("it sets a handler, which a saved scene does not keep: use keyframes")
    for one in data.objects:
        kinds = {change.type for change in one.modifiers} & SIMULATED
        if kinds or len(one.particle_systems) or one.rigid_body or one.rigid_body_constraint:
            refuse(f"it simulates {one.name} (physics or particles); move things with keyframes")
    if any("Simulation" in name for name in nodes):
        refuse("it has a simulation in geometry nodes; move things with keyframes")
    for scene in data.scenes:
        moved = scene.animation_data
        if moved and (moved.action or moved.nla_tracks):
            refuse("it sets keyframes on the scene's own settings, which are not kept: move objects, lights, cameras or materials")
    read_in = [one.name for one in data.images if one.source in {"FILE", "MOVIE", "SEQUENCE", "TILED"} and (one.filepath or one.packed_file)]
    if read_in or data.libraries or data.sounds or data.movieclips or data.cache_files:
        refuse("it reads a file; the scene may use none")


def handlers():
    for name in dir(bpy.app.handlers):
        calls = getattr(bpy.app.handlers, name)
        if isinstance(calls, list):
            yield name, calls


def triangles():
    """How many there are to draw, each copy counted."""
    seen = bpy.context.evaluated_depsgraph_get()
    counted, total = {}, 0
    for one in seen.object_instances:
        shape = one.object
        if shape.type not in {"MESH", "CURVE", "SURFACE", "META"}:
            continue
        key = (shape.original.name, shape.data.session_uid if shape.data else 0)
        if key not in counted:
            mesh = shape.data if shape.type == "MESH" else shape.to_mesh()
            counted[key] = max(0, len(mesh.loops) - 2 * len(mesh.polygons)) if mesh else 0
            if shape.type != "MESH":
                shape.to_mesh_clear()
        total += counted[key]
        if total > ENOUGH:
            break
    return total


BEFORE = {name: len(calls) for name, calls in handlers()}
TOOK = run(read((HERE / "script.py").read_text(encoding="utf-8")))
check()
print("\nFACT seconds", round(TOOK), flush=True)
try:
    print("\nFACT triangles", triangles(), flush=True)
except Exception as error:  # A hint, and no fault of the script's.
    print("\nnot counted:", type(error).__name__, flush=True)
