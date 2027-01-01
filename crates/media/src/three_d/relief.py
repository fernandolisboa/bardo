"""A relief map. Bardo worked out every number here is: the ground with its
colours, the camera for each frame, the route and the water. This only puts
them in a scene.
"""

import json
import math
import pathlib

import bpy
import numpy

HERE = pathlib.Path(FILES)
MAP = json.loads((HERE / "map.json").read_text(encoding="utf-8"))
SCENE = bpy.context.scene


def numbers(name):
    return numpy.fromfile(HERE / name, dtype="<f4")


def put(name, data):
    held = bpy.data.objects.new(name, data)
    SCENE.collection.objects.link(held)
    return held


def material(name):
    made = bpy.data.materials.new(name)
    made.use_nodes = True
    tree = made.node_tree
    return made, tree, next(node for node in tree.nodes if node.type == "BSDF_PRINCIPLED")


def ground():
    side, span = MAP["side"], MAP["span"]
    line = numpy.linspace(-span / 2, span / 2, side, dtype="f4")
    places = numpy.empty((side * side, 3), dtype="f4")
    places[:, 0] = numpy.tile(line, side)
    places[:, 1] = numpy.repeat(-line, side)
    places[:, 2] = numbers("heights.bin")
    first = (numpy.arange(side - 1)[:, None] * side + numpy.arange(side - 1)).ravel()
    corners = numpy.stack((first, first + side, first + side + 1, first + 1), axis=1).ravel().astype("i4")
    mesh = bpy.data.meshes.new("ground")
    mesh.vertices.add(side * side)
    mesh.vertices.foreach_set("co", places.ravel())
    mesh.loops.add(len(corners))
    mesh.loops.foreach_set("vertex_index", corners)
    mesh.polygons.add(len(first))
    mesh.polygons.foreach_set("loop_start", numpy.arange(0, len(corners), 4, dtype="i4"))
    mesh.update(calc_edges=True)
    mesh.shade_smooth()
    colours = numbers("colours.bin").reshape(-1, 4)
    rough = mesh.attributes.new("rough", "FLOAT", "POINT")
    rough.data.foreach_set("value", colours[:, 3].copy())
    colours[:, 3] = 1
    mesh.attributes.new("colour", "FLOAT_COLOR", "POINT").data.foreach_set("color", colours.ravel())
    made, tree, shader = material("ground")
    for name, socket, out in (("colour", "Base Color", "Color"), ("rough", "Roughness", "Fac")):
        read = tree.nodes.new("ShaderNodeAttribute")
        read.attribute_name = name
        tree.links.new(read.outputs[out], shader.inputs[socket])
    mesh.materials.append(made)
    put("ground", mesh)


def route():
    drawn = MAP["route"]
    places = numbers("route.bin").reshape(-1, 3)
    line = bpy.data.curves.new("route", "CURVE")
    line.dimensions = "3D"
    line.bevel_depth, line.bevel_resolution, line.use_fill_caps = 0.05, 3, True
    line.bevel_factor_mapping_end = "SPLINE"
    spline = line.splines.new("POLY")
    spline.points.add(len(places) - 1)
    spline.points.foreach_set("co", numpy.column_stack((places, numpy.ones(len(places), dtype="f4"))).ravel())
    made, _, shader = material("route")
    colour = (*drawn["colour"], 1)
    shader.inputs["Base Color"].default_value = colour
    shader.inputs["Roughness"].default_value = 0.6
    shader.inputs["Emission Color"].default_value = colour
    shader.inputs["Emission Strength"].default_value = 0.55
    line.materials.append(made)
    held = put("route", line)
    for frame, end in ((drawn["from"], 0.0), (drawn["to"], 1.0)):
        line.bevel_factor_end = end
        line.keyframe_insert("bevel_factor_end", frame=frame)
    # Nothing of it is seen before its word, not even its first cap.
    for frame, hidden in ((0, True), (drawn["from"], False)):
        held.hide_render = hidden
        held.keyframe_insert("hide_render", frame=frame)


def water():
    drawn, half = MAP["water"], MAP["span"] / 2
    mesh = bpy.data.meshes.new("water")
    mesh.from_pydata([(-half, -half, 0), (half, -half, 0), (half, half, 0), (-half, half, 0)], [], [(0, 1, 2, 3)])
    made, _, shader = material("water")
    shader.inputs["Base Color"].default_value = (*drawn["colour"], 1)
    shader.inputs["Roughness"].default_value = 0.25
    shader.inputs["Alpha"].default_value = 0.86
    mesh.materials.append(made)
    held = put("water", mesh)
    for frame, height in ((drawn["from"], drawn["low"]), (drawn["to"], drawn["high"])):
        held.location.z = height
        held.keyframe_insert("location", index=2, frame=frame)


def camera():
    lens = bpy.data.cameras.new("camera")
    lens.lens, lens.sensor_width, lens.sensor_fit = 50, 36, "AUTO"
    lens.clip_start, lens.clip_end = 0.01, 1000
    held = put("camera", lens)
    held.rotation_mode = "XYZ"
    for frame, place in enumerate(numbers("camera.bin").reshape(-1, 6), 1):
        held.location, held.rotation_euler = place[:3].tolist(), place[3:].tolist()
        held.keyframe_insert("location", frame=frame)
        held.keyframe_insert("rotation_euler", frame=frame)
    SCENE.camera = held


def light():
    sun = bpy.data.lights.new("sun", "SUN")
    sun.energy, sun.angle, sun.color = 4.4, 0.02, (1.0, 0.94, 0.85)
    # From the north west, as maps are lit.
    put("sun", sun).rotation_euler = (math.radians(54), 0, math.radians(-135))
    sky = bpy.data.worlds.new("sky")
    sky.use_nodes = True
    shine = sky.node_tree.nodes["Background"]
    shine.inputs["Color"].default_value = (0.55, 0.7, 0.95, 1)
    shine.inputs["Strength"].default_value = 0.55
    SCENE.world = sky
    SCENE.view_settings.view_transform = "Standard"


ground()
if "route" in MAP:
    route()
if "water" in MAP:
    water()
camera()
light()
