import bpy, bmesh, math
from mathutils import Vector

scene = bpy.context.scene
bpy.ops.import_scene.gltf(filepath=ASSETS + "/antique-camera.glb")
parts = list(bpy.context.selected_objects) or list(scene.objects)
meshes = [o for o in scene.objects if o.type == "MESH"]
bpy.context.view_layer.update()

# measure the model, whatever size and place it came in
corners = [o.matrix_world @ Vector(c) for o in meshes for c in o.bound_box]
low = Vector(min(c[i] for c in corners) for i in range(3))
high = Vector(max(c[i] for c in corners) for i in range(3))
height = high.z - low.z
centre = (low + high) / 2

table = bpy.data.objects.new("turntable", None)
scene.collection.objects.link(table)
scale = 2.0 / height
for o in scene.objects:
    if o.parent is None and o is not table:
        o.location = (o.location - Vector((centre.x, centre.y, low.z)))
        o.parent = table
table.scale = (scale,) * 3
table.rotation_euler.z = math.radians(-30)
table.keyframe_insert("rotation_euler", frame=1)
table.rotation_euler.z = math.radians(330)
table.keyframe_insert("rotation_euler", frame=FRAMES)


def material(name, color, rough):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*color, 1)
    b.inputs["Roughness"].default_value = rough
    return m


bm = bmesh.new()
bmesh.ops.create_cone(bm, cap_ends=True, segments=128, radius1=1.3, radius2=1.3, depth=0.1)
me = bpy.data.meshes.new("plate")
bm.to_mesh(me)
me.materials.append(material("plate", (0.02, 0.02, 0.022), 0.25))
plate = bpy.data.objects.new("plate", me)
plate.location.z = -0.051
bevel = plate.modifiers.new("bevel", "BEVEL")
bevel.width = 0.015
bevel.segments = 3
scene.collection.objects.link(plate)

bm = bmesh.new()
bmesh.ops.create_grid(bm, x_segments=1, y_segments=1, size=30)
me = bpy.data.meshes.new("floor")
bm.to_mesh(me)
me.materials.append(material("floor", (0.012, 0.012, 0.014), 0.9))
floor = bpy.data.objects.new("floor", me)
floor.location.z = -0.101
scene.collection.objects.link(floor)

world = bpy.data.worlds.new("world")
world.use_nodes = True
world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.004, 0.004, 0.005, 1)
scene.world = world


def area(loc, target, size, power, color):
    d = bpy.data.lights.new("area", "AREA")
    d.size, d.energy, d.color = size, power, color
    o = bpy.data.objects.new("area", d)
    o.location = loc
    o.rotation_euler = (Vector(target) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()
    scene.collection.objects.link(o)


middle = (0, 0, 1)
area((-3, -3, 3.2), middle, 1.6, 420, (1, 0.93, 0.84))
area((2.6, 3.2, 2.6), middle, 1.2, 420, (0.75, 0.86, 1))
area((-2.6, 3.4, 1.8), middle, 0.8, 200, (1, 0.8, 0.6))
area((3.5, -3, 1.5), middle, 2.0, 120, (0.8, 0.9, 1))

cam = bpy.data.cameras.new("camera")
cam.lens = 56
o = bpy.data.objects.new("camera", cam)
o.location = (0, -6.4, 2.0)
o.rotation_euler = (Vector((0, 0, 0.98)) - o.location).to_track_quat("-Z", "Y").to_euler()
scene.collection.objects.link(o)
scene.camera = o
