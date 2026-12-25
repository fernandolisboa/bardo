"""The test map: an island worked out from waves, with no data and no words.

Drawn on each device before it is used, and compared with a stored picture.
"""

import math

import bpy

SIDE, SPAN = 160, 10.0


def height(x, y):
    far = math.hypot(x * 0.8, y)
    land = 1.9 * math.exp(-(far / 2.6) ** 2)
    ridges = 0.32 * math.sin(1.9 * x + 0.7 * math.sin(1.3 * y)) + 0.22 * math.sin(2.7 * y - 0.9 * x) + 0.09 * math.sin(6.1 * x + 4.3 * y)
    return land + ridges * math.exp(-(far / 3.6) ** 2) - 0.35


def paint(name, colour, roughness):
    made = bpy.data.materials.new(name)
    made.use_nodes = True
    shader = next(node for node in made.node_tree.nodes if node.type == "BSDF_PRINCIPLED")
    shader.inputs["Base Color"].default_value = (*colour, 1)
    shader.inputs["Roughness"].default_value = roughness
    return made


def put(name, mesh, *materials):
    for one in materials:
        mesh.materials.append(one)
    held = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(held)
    return held


points = [
    (x, y, height(x, y))
    for x, y in (((i / (SIDE - 1) - 0.5) * SPAN, (j / (SIDE - 1) - 0.5) * SPAN) for j in range(SIDE) for i in range(SIDE))
]
faces = [(a, a + 1, a + SIDE + 1, a + SIDE) for a in (j * SIDE + i for j in range(SIDE - 1) for i in range(SIDE - 1))]
ground = bpy.data.meshes.new("ground")
ground.from_pydata(points, [], faces)
put("ground", ground, paint("shore", (0.62, 0.5, 0.3), 0.9), paint("green", (0.1, 0.26, 0.08), 0.9), paint("rock", (0.3, 0.27, 0.24), 0.85), paint("snow", (0.85, 0.87, 0.9), 0.6))
for face in ground.polygons:
    face.use_smooth = True
    up = sum(points[corner][2] for corner in face.vertices) / 4
    face.material_index = 0 if up < 0.12 else 1 if up < 0.85 else 2 if up < 1.45 else 3

sea = bpy.data.meshes.new("sea")
sea.from_pydata([(-60, -60, 0), (60, -60, 0), (60, 60, 0), (-60, 60, 0)], [], [(0, 1, 2, 3)])
put("sea", sea, paint("water", (0.02, 0.11, 0.2), 0.25))

sun = bpy.data.lights.new("sun", "SUN")
sun.energy, sun.angle = 3.5, 0.03
light = bpy.data.objects.new("sun", sun)
light.rotation_euler = (math.radians(52), 0, math.radians(-38))
bpy.context.scene.collection.objects.link(light)
sky = bpy.data.worlds.new("sky")
sky.use_nodes = True
sky.node_tree.nodes["Background"].inputs["Color"].default_value = (0.45, 0.62, 0.85, 1)
sky.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.6
bpy.context.scene.world = sky
bpy.context.scene.view_settings.view_transform = "Standard"

camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
camera.data.lens = 40
target = bpy.data.objects.new("target", None)
target.location.z = 0.3
for one in (camera, target):
    bpy.context.scene.collection.objects.link(one)
aim = camera.constraints.new("TRACK_TO")
aim.target, aim.track_axis, aim.up_axis = target, "TRACK_NEGATIVE_Z", "UP_Y"
for frame, angle in ((1, -65), (FRAMES, -20)):
    turn = math.radians(angle)
    camera.location = (9.5 * math.cos(turn), 9.5 * math.sin(turn), 5.2)
    camera.keyframe_insert("location", frame=frame)
bpy.context.scene.camera = camera
