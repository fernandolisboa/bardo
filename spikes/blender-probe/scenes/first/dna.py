import bpy, bmesh, math, random
from mathutils import Vector

random.seed(3)
scene = bpy.context.scene


def material(name, color, rough=0.35, emit=0.0):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*color, 1)
    b.inputs["Roughness"].default_value = rough
    b.inputs["Coat Weight"].default_value = 0.3
    b.inputs["Emission Color"].default_value = (*color, 1)
    b.inputs["Emission Strength"].default_value = emit
    return m


pivot = bpy.data.objects.new("helix", None)
scene.collection.objects.link(pivot)
backbone = [material("strand a", (0.75, 0.80, 0.90)), material("strand b", (0.55, 0.66, 0.85))]
bases = {
    "A": material("A", (0.90, 0.16, 0.12), emit=0.25), "T": material("T", (0.98, 0.70, 0.08), emit=0.25),
    "G": material("G", (0.08, 0.62, 0.30), emit=0.25), "C": material("C", (0.10, 0.45, 0.95), emit=0.25),
}
RADIUS, RISE, PER_TURN = 1.0, 0.34, 10.5
COUNT = 44
OFFSET = math.radians(140)  # the grooves are not equal


def point(i, strand):
    a = 2 * math.pi * i / PER_TURN + (OFFSET if strand else 0)
    return Vector((RADIUS * math.cos(a), RADIUS * math.sin(a), (i - COUNT / 2) * RISE))


for strand in (0, 1):
    curve = bpy.data.curves.new("strand", "CURVE")
    curve.dimensions = "3D"
    curve.bevel_depth = 0.11
    curve.bevel_resolution = 6
    s = curve.splines.new("POLY")
    n = COUNT * 8
    s.points.add(n)
    for k in range(n + 1):
        s.points[k].co = (*point(k / 8, strand), 1)
    s.use_smooth = True
    curve.materials.append(backbone[strand])
    o = bpy.data.objects.new("strand", curve)
    o.parent = pivot
    scene.collection.objects.link(o)

rods = {}
for key, mat in bases.items():
    bm = bmesh.new()
    bmesh.ops.create_cone(bm, cap_ends=True, segments=20, radius1=0.075, radius2=0.075, depth=1)
    me = bpy.data.meshes.new("base " + key)
    bm.to_mesh(me)
    for p in me.polygons:
        p.use_smooth = len(p.vertices) == 4
    me.materials.append(mat)
    rods[key] = me


def rod(a, b, key):
    o = bpy.data.objects.new("base", rods[key])
    d = b - a
    o.location = (a + b) / 2
    o.scale = (1, 1, d.length)
    o.rotation_mode = "QUATERNION"
    o.rotation_quaternion = d.to_track_quat("Z", "Y")
    o.parent = pivot
    scene.collection.objects.link(o)


for i in range(COUNT + 1):
    a, b = point(i, 0), point(i, 1)
    k = random.choice(["AT", "TA", "GC", "CG"])
    mid = a.lerp(b, 0.5)
    rod(a, a.lerp(b, 0.49), k[0])
    rod(b, b.lerp(a, 0.49), k[1])

pivot.rotation_mode = "XYZ"
pivot.rotation_euler = (0, 0, 0)
holder = bpy.data.objects.new("holder", None)
scene.collection.objects.link(holder)
holder.rotation_euler = (0, math.radians(62), math.radians(12))
pivot.parent = holder
pivot.keyframe_insert("rotation_euler", frame=1)
pivot.rotation_euler.z = math.radians(150)
pivot.keyframe_insert("rotation_euler", frame=FRAMES)

bm = bmesh.new()
bmesh.ops.create_icosphere(bm, subdivisions=2, radius=1)
ball = bpy.data.meshes.new("particle")
bm.to_mesh(ball)
for p in ball.polygons:
    p.use_smooth = True
ball.materials.append(material("particle", (0.35, 0.65, 1.0), emit=2.0))
for i in range(160):
    o = bpy.data.objects.new("particle", ball)
    size = random.uniform(0.01, 0.045)
    o.scale = (size,) * 3
    start = Vector((random.uniform(-7, 7), random.uniform(-3.5, 6), random.uniform(-4, 4)))
    o.location = start
    o.keyframe_insert("location", frame=1)
    o.location = start + Vector((random.uniform(-0.6, 0.6), random.uniform(-0.4, 0.4), random.uniform(0.1, 0.8)))
    o.keyframe_insert("location", frame=FRAMES)
    scene.collection.objects.link(o)

world = bpy.data.worlds.new("world")
world.use_nodes = True
nt = world.node_tree
coord = nt.nodes.new("ShaderNodeTexCoord")
grad = nt.nodes.new("ShaderNodeValToRGB")
sep = nt.nodes.new("ShaderNodeSeparateXYZ")
nt.links.new(coord.outputs["Window"], sep.inputs["Vector"])
nt.links.new(sep.outputs["Y"], grad.inputs["Fac"])
grad.color_ramp.elements[0].color = (0.002, 0.008, 0.035, 1)
grad.color_ramp.elements[1].color = (0.01, 0.06, 0.20, 1)
nt.links.new(grad.outputs["Color"], nt.nodes["Background"].inputs["Color"])
scene.world = world


def area(loc, size, power, color):
    d = bpy.data.lights.new("area", "AREA")
    d.size, d.energy, d.color = size, power, color
    o = bpy.data.objects.new("area", d)
    o.location = loc
    o.rotation_euler = (-Vector(loc)).to_track_quat("-Z", "Y").to_euler()
    scene.collection.objects.link(o)


area((-5, -6, 5), 3, 900, (1, 0.96, 0.9))
area((6, 4, 3), 3, 1200, (0.4, 0.6, 1))
area((0, -5, -5), 4, 250, (0.5, 0.7, 1))

cam = bpy.data.cameras.new("camera")
cam.lens = 50
o = bpy.data.objects.new("camera", cam)
o.location = (0, -10, 0.6)
o.rotation_euler = (-o.location).to_track_quat("-Z", "Y").to_euler()
scene.collection.objects.link(o)
cam.dof.use_dof = True
cam.dof.focus_distance = 9.2
cam.dof.aperture_fstop = 0.8
scene.camera = o
