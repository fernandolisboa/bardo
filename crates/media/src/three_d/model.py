"""A 3D model the user brought, shown. Bardo read the file's outside before;
what is in it is still a stranger's. Its size, its triangles and what lies
under each place of the picture are told in lines that start with FACT.
"""

import json
import math
import pathlib

import bpy
import mathutils
import numpy

HERE = pathlib.Path(FILES)
SHOT = json.loads((HERE / "shot.json").read_text(encoding="utf-8"))
SCENE = bpy.context.scene
PITCH = math.radians(SHOT["pitch"])
AHEAD = mathutils.Vector((0, math.cos(PITCH), -math.sin(PITCH)))
UP = mathutils.Vector((0, math.sin(PITCH), math.cos(PITCH)))
RIGHT = mathutils.Vector((1, 0, 0))
WIDE, TALL = SHOT["halves"]


def put(name, data=None):
    held = bpy.data.objects.new(name, data)
    SCENE.collection.objects.link(held)
    return held


def tell(*words):
    """A whole line at once: Blender writes its own between two of these."""
    print("\nFACT", *words, flush=True)


def bring():
    path = str(HERE / SHOT["file"])
    if path.endswith(".glb"):
        bpy.ops.import_scene.gltf(filepath=path)
    else:
        bpy.ops.wm.usd_import(filepath=path, import_cameras=False, import_lights=False, import_textures_mode="IMPORT_PACK")
    still()


def still():
    """Leaves only plain meshes where they stand now: nothing that moves, no
    light or camera of the file's, and nothing that reads the file again."""
    seen = bpy.context.evaluated_depsgraph_get()
    came = list(bpy.data.objects)
    made, stand = {}, []
    for one in seen.object_instances:
        if one.object.type != "MESH" or not one.show_self:
            continue
        name = one.object.original.name
        if name not in made:
            made[name] = bpy.data.meshes.new_from_object(one.object, preserve_all_data_layers=True, depsgraph=seen)
        stand.append((made[name], one.matrix_world.copy()))
    for one in came:
        bpy.data.objects.remove(one)
    for mesh, place in stand:
        put("part", mesh).matrix_world = place
    for one in bpy.data.materials:
        one.animation_data_clear()
        if one.node_tree:
            one.node_tree.animation_data_clear()
    bpy.data.batch_remove([*bpy.data.sounds, *bpy.data.cache_files, *bpy.data.actions])
    bpy.context.view_layer.update()


def places():
    """Every corner of what it shows, where it stands, and its triangles."""
    found, triangles = [], 0
    for one in bpy.data.objects:
        mesh = one.data
        if not mesh.vertices or not mesh.polygons:
            continue
        held = numpy.empty(len(mesh.vertices) * 3, dtype="f4")
        mesh.vertices.foreach_get("co", held)
        turn = numpy.array(one.matrix_world, dtype="f8")
        found.append(held.reshape(-1, 3) @ turn[:3, :3].T + turn[:3, 3])
        mesh.calc_loop_triangles()
        triangles += len(mesh.loop_triangles)
    if not found:
        raise SystemExit("there is nothing to show in the 3D model")
    all_of_it = numpy.concatenate(found)
    if not numpy.isfinite(all_of_it).all():
        raise SystemExit("the 3D model has places that are nowhere")
    return all_of_it, triangles


def stand(corners):
    """Puts it in the middle of a turning table, as large as a ball of one."""
    low, high = corners.min(axis=0), corners.max(axis=0)
    middle = (low + high) / 2
    around = float(numpy.hypot(corners[:, 0] - middle[0], corners[:, 1] - middle[1]).max())
    tall = float(high[2] - low[2]) / 2
    size = math.hypot(around, tall)
    if size < 1e-9:
        raise SystemExit("the 3D model has no size")
    table = put("table")
    inside = put("inside")
    inside.parent = table
    inside.matrix_world = mathutils.Matrix.Scale(1 / size, 4) @ mathutils.Matrix.Translation([-float(at) for at in middle])
    for one in list(bpy.data.objects):
        if one.parent is None and one not in (table, inside):
            one.parent = inside
            one.matrix_parent_inverse = mathutils.Matrix.Identity(4)
    return table, around / size, tall / size, [round(float(side) * 1000) for side in high - low]


def far(around, tall):
    """How far the camera stands to see all of it, however it is turned."""
    share = 0.8
    least = 1.2
    for step in range(72):
        turn = math.radians(step * 5)
        for up in (-tall, tall):
            place = mathutils.Vector((around * math.cos(turn), around * math.sin(turn), up))
            for along, half in ((RIGHT, WIDE), (UP, TALL)):
                least = max(least, abs(place.dot(along)) / (half * share) - place.dot(AHEAD))
    return math.ceil(least * 1000)


def tell_hits(turn, distance):
    """What lies under each place of the picture, before it is turned."""
    longest = max(WIDE, TALL)
    columns, rows = (max(1, round(96 * half / longest)) for half in (WIDE, TALL))
    bpy.context.view_layer.update()
    seen = bpy.context.evaluated_depsgraph_get()
    eye = -AHEAD * distance
    back = mathutils.Matrix.Rotation(-turn, 4, "Z")
    tell("hits", columns, rows)
    for row in range(rows):
        line = []
        for column in range(columns):
            across, down = (column + 0.5) / columns * 2 - 1, 1 - (row + 0.5) / rows * 2
            way = (AHEAD + RIGHT * across * WIDE + UP * down * TALL).normalized()
            hit, place, *_ = SCENE.ray_cast(seen, eye, way)
            line.append(",".join(str(max(-1000, min(1000, round(at * 1000)))) for at in back @ place) if hit else "-")
        # In short lines: a long one is cut on its way.
        for at in range(0, columns, 20):
            tell("row", *line[at : at + 20])


def material(name, colour, roughness):
    made = bpy.data.materials.new(name)
    made.use_nodes = True
    shader = next(node for node in made.node_tree.nodes if node.type == "BSDF_PRINCIPLED")
    shader.inputs["Base Color"].default_value = (*colour, 1)
    shader.inputs["Roughness"].default_value = roughness
    return made


def ground(tall):
    """A floor that bends up into a wall: no line where they meet."""
    bend, back = 6.0, 5.0
    side = [(-30.0, 0.0), (back, 0.0)]
    side += [(back + bend * math.sin(turn), bend - bend * math.cos(turn)) for turn in (math.radians(step * 5) for step in range(1, 19))]
    side += [(back + bend, 60.0)]
    corners = [(x, y, z - tall) for y, z in side for x in (-60.0, 60.0)]
    faces = [(at, at + 1, at + 3, at + 2) for at in range(0, len(corners) - 2, 2)]
    mesh = bpy.data.meshes.new("floor")
    mesh.from_pydata(corners, [], faces)
    mesh.shade_smooth()
    mesh.materials.append(material("floor", SHOT["colour"], 0.8))
    put("floor", mesh)


# Each light: watts, how large, and where it stands; a sun has no place. Then
# how much comes from all around, and its colour.
LIGHTS = {
    "studio": ([(300, 3.0, (-3.2, -3.4, 3.6)), (90, 4.0, (4.2, -3.0, 1.4)), (220, 2.0, (1.6, 4.0, 3.4))], 0.35, (1, 1, 1)),
    "side": ([(520, 1.4, (-5.0, -0.9, 1.6)), (50, 2.0, (4.0, 3.0, 2.0))], 0.07, (1, 1, 1)),
    "dark": ([(340, 1.6, (2.2, 4.0, 2.6)), (240, 1.4, (-3.8, 2.8, 2.0)), (26, 3.0, (0.0, -5.0, 2.0))], 0.02, (1, 1, 1)),
    "daylight": ([(4.4, None, (-3.0, -2.6, 4.0))], 0.75, (0.62, 0.77, 1.0)),
}


def light():
    lamps, around, colour = LIGHTS[SHOT["light"]]
    for watts, size, place in lamps:
        lamp = bpy.data.lights.new("lamp", "AREA" if size else "SUN")
        lamp.energy = watts
        if size:
            lamp.shape, lamp.size = "DISK", size
        else:
            lamp.angle, lamp.color = 0.02, (1.0, 0.95, 0.86)
        held = put("lamp", lamp)
        held.location = place
        held.rotation_euler = (-mathutils.Vector(place)).to_track_quat("-Z", "Y").to_euler()
    sky = bpy.data.worlds.new("sky")
    sky.use_nodes = True
    tree = sky.node_tree
    shine = tree.nodes["Background"]
    shine.inputs["Color"].default_value = (*colour, 1)
    shine.inputs["Strength"].default_value = around
    # The camera sees the channel's colour behind it, and not what lights it.
    behind = tree.nodes.new("ShaderNodeBackground")
    behind.inputs["Color"].default_value = (*SHOT["colour"], 1)
    either, ray = tree.nodes.new("ShaderNodeMixShader"), tree.nodes.new("ShaderNodeLightPath")
    tree.links.new(ray.outputs["Is Camera Ray"], either.inputs[0])
    tree.links.new(shine.outputs[0], either.inputs[1])
    tree.links.new(behind.outputs[0], either.inputs[2])
    out = next(node for node in tree.nodes if node.type == "OUTPUT_WORLD")
    tree.links.new(either.outputs[0], out.inputs["Surface"])
    SCENE.world = sky
    SCENE.view_settings.view_transform = "Standard"


def camera(distance):
    lens = bpy.data.cameras.new("camera")
    lens.lens, lens.sensor_width, lens.sensor_fit = 50, 36, "AUTO"
    lens.clip_start, lens.clip_end = 0.01, 1000
    held = put("camera", lens)
    held.rotation_euler = (math.pi / 2 - PITCH, 0, 0)
    SCENE.camera = held
    return held


bring()
corners, triangles = places()
table, around, tall, size = stand(corners)
distance = far(around, tall)
tell("model", triangles, *size, distance)
moves = numpy.fromfile(HERE / "moves.bin", dtype="<f4").reshape(-1, 2).tolist()
eye = camera(distance)
for frame, (turn, near) in enumerate(moves, 1):
    table.rotation_euler = (0, 0, turn)
    table.keyframe_insert("rotation_euler", index=2, frame=frame)
    eye.location = -AHEAD * (distance / 1000 * near)
    eye.keyframe_insert("location", frame=frame)
if SHOT["hits"]:
    SCENE.frame_set(1)
    tell_hits(moves[0][0], distance / 1000 * moves[0][1])
if SHOT["ground"]:
    ground(tall)
light()
