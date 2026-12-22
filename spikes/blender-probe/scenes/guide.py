"""Draws a motion guide (`bardo.motion-guide/1`) in Blender.

Fixed, and Bardo's: the JSON is data, nothing in it is run. It follows
`motion-guide-probe/src/scene.rs`: metres, y up, keys eased `linear`, `smooth`
or `hold`, turns applied about z, x, then y.
"""

import json
import math

import bmesh
import bpy
from mathutils import Matrix, Vector

scene = bpy.context.scene
film = json.load(open(ASSETS + "/scene.json", encoding="utf-8"))
UP = Matrix.Rotation(math.pi / 2, 4, "X")  # y up to Blender's z up


def ease(kind, t):
    return {"hold": 0.0, "smooth": t * t * (3 - 2 * t)}.get(kind, t)


def blend(a, b, t):
    if isinstance(a, list):
        return [x + (y - x) * t for x, y in zip(a, b)]
    return a + (b - a) * t


def sample(keys, field, frame, default):
    """A field at a frame; a key that leaves it out keeps the one before."""
    held, filled = default, []
    for key in keys:
        held = key.get(field, held)
        filled.append((key["at"], held, key.get("ease", "linear")))
    if frame <= filled[0][0]:
        return filled[0][1]
    for (at, value, kind), (to, following, _) in zip(filled, filled[1:]):
        if frame < to:
            return blend(value, following, ease(kind, (frame - at) / (to - at)))
    return filled[-1][1]


def solid(kind, detail, taper):
    bm = bmesh.new()
    if kind == "box":
        bmesh.ops.create_cube(bm, size=1)
        for v in bm.verts:
            if v.co.y > 0:
                v.co.x *= taper[0]
                v.co.z *= taper[1]
    elif kind == "ball":
        bmesh.ops.create_uvsphere(bm, u_segments=detail, v_segments=max(3, detail // 2), radius=1)
    else:  # a tube is made to its own radii, below
        bmesh.ops.create_cone(bm, cap_ends=True, segments=detail, radius1=1, radius2=1, depth=1)
        bmesh.ops.transform(bm, matrix=Matrix.Rotation(-math.pi / 2, 4, "X"), verts=bm.verts)
    return bm


def turn(degrees):
    x, y, z = (math.radians(d) for d in degrees)
    return Matrix.Rotation(y, 4, "Y") @ Matrix.Rotation(x, 4, "X") @ Matrix.Rotation(z, 4, "Z")


root = bpy.data.objects.new("world", None)
root.matrix_world = UP
scene.collection.objects.link(root)
paints, joints = {}, {}
for shape in film["shapes"]:
    keys, kind = shape["keys"], shape["kind"]
    joint = bpy.data.objects.new(shape["name"], None)
    joint.rotation_mode = "QUATERNION"
    joint.parent = joints.get(shape.get("parent"), root)
    joints[shape["name"]] = joint
    scene.collection.objects.link(joint)

    size0 = keys[0]["size"]
    bm = solid(kind, shape.get("detail", 16), shape.get("taper", [1, 1]))
    if kind == "tube" and size0[0] != size0[2]:
        for v in bm.verts:
            ratio = (size0[2] if v.co.y > 0 else size0[0]) / max(size0[0], size0[2])
            v.co.x *= ratio
            v.co.z *= ratio
    mesh = bpy.data.meshes.new(shape["name"])
    bm.to_mesh(mesh)
    paint = (shape["color"], shape.get("unlit", False))
    if paint not in paints:
        red, green, blue = (int(paint[0][i : i + 2], 16) / 255 for i in (1, 3, 5))
        colour = tuple(((c + 0.055) / 1.055) ** 2.4 if c > 0.04045 else c / 12.92 for c in (red, green, blue))
        m = bpy.data.materials.new(paint[0])
        m.use_nodes = True
        m.diffuse_color = (*colour, 1)
        surface = m.node_tree.nodes["Principled BSDF"]
        surface.inputs["Base Color"].default_value = (*colour, 1)
        surface.inputs["Roughness"].default_value = 0.9
        if paint[1]:
            surface.inputs["Emission Color"].default_value = (*colour, 1)
            surface.inputs["Emission Strength"].default_value = 1
        paints[paint] = m
    mesh.materials.append(paints[paint])

    bodies = []
    repeat = shape.get("repeat", {"count": 1, "offset": [0, 0, 0]})
    for copy in range(repeat["count"]):
        body = bpy.data.objects.new(shape["name"], mesh)
        body.parent = joint
        body.location = Vector(repeat["offset"]) * copy
        scene.collection.objects.link(body)
        bodies.append(body)

    def place(frame, key):
        joint.location = sample(keys, "position", frame, [0, 0, 0])
        joint.rotation_quaternion = turn(sample(keys, "rotation", frame, [0, 0, 0])).to_quaternion()
        s = sample(keys, "size", frame, size0)
        if kind == "tube":
            s = [max(s[0], s[2]), s[1], max(s[0], s[2])]
        for body in bodies:
            body.scale = s
        if key:
            joint.keyframe_insert("location", frame=frame + 1)
            joint.keyframe_insert("rotation_quaternion", frame=frame + 1)
            for body in bodies:
                body.keyframe_insert("scale", frame=frame + 1)

    place(0, False)
    if len(keys) > 1:
        for frame in range(keys[0]["at"], min(keys[-1]["at"], FRAMES - 1) + 1):
            place(frame, True)
    if "from" in shape or "until" in shape:
        for body in bodies:
            for frame, hidden in ((0, shape.get("from", 0) > 0), (shape.get("from", 0), False), (shape.get("until", FRAMES), True)):
                body.hide_render = hidden
                body.keyframe_insert("hide_render", frame=frame + 1)

lens = bpy.data.cameras.new("camera")
lens.sensor_width = 36
lens.clip_end = 2000
eye = bpy.data.objects.new("camera", lens)
eye.rotation_mode = "QUATERNION"
scene.collection.objects.link(eye)
scene.camera = eye
start = 0
for shot in film["shots"]:
    keys = shot["camera"]
    for frame in range(shot["frames"]):
        position = UP @ Vector(sample(keys, "position", frame, [0, 0, 0]))
        target = UP @ Vector(sample(keys, "target", frame, [0, 0, 0]))
        eye.location = position
        roll = Matrix.Rotation(math.radians(sample(keys, "roll", frame, 0)), 4, "Z").to_quaternion()
        eye.rotation_quaternion = (target - position).to_track_quat("-Z", "Y") @ roll
        lens.lens = sample(keys, "lens", frame, 35)
        eye.keyframe_insert("location", frame=start + frame + 1)
        eye.keyframe_insert("rotation_quaternion", frame=start + frame + 1)
        lens.keyframe_insert("lens", frame=start + frame + 1)
    start += shot["frames"]

look = film.get("world", {})
sky = bpy.data.worlds.new("world")
sky.use_nodes = True
low = [c / 255 for c in look.get("sky_low", [220, 220, 215])]
sky.node_tree.nodes["Background"].inputs["Color"].default_value = (*(c**2.2 for c in low), 1)
sky.color = [c**2.2 for c in low]
scene.world = sky
sun = bpy.data.lights.new("sun", "SUN")
sun.energy = 3
lamp = bpy.data.objects.new("sun", sun)
lamp.rotation_euler = (UP @ -Vector(look.get("sun", [0.6, 0.8, 0.4]))).to_track_quat("-Z", "Y").to_euler()
scene.collection.objects.link(lamp)
scene.view_settings.view_transform = "Standard"
