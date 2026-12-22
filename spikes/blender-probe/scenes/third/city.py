import bpy, bmesh, math, random
from mathutils import Vector

random.seed(7)
scene = bpy.context.scene

# One facade material: a grid of windows in object space, some of them lit.
m = bpy.data.materials.new("facade")
m.use_nodes = True
nt = m.node_tree
b = nt.nodes["Principled BSDF"]
b.inputs["Roughness"].default_value = 0.35
geo = nt.nodes.new("ShaderNodeNewGeometry")
sep = nt.nodes.new("ShaderNodeSeparateXYZ")
nt.links.new(geo.outputs["Position"], sep.inputs["Vector"])
normal = nt.nodes.new("ShaderNodeSeparateXYZ")
nt.links.new(geo.outputs["Normal"], normal.inputs["Vector"])


def math_node(op, a, c=None):
    n = nt.nodes.new("ShaderNodeMath")
    n.operation = op
    for i, v in enumerate((a, c)):
        if v is None:
            continue
        if isinstance(v, (int, float)):
            n.inputs[i].default_value = v
        else:
            nt.links.new(v, n.inputs[i])
    return n.outputs[0]


along = math_node("ADD", sep.outputs["X"], sep.outputs["Y"])
u = math_node("DIVIDE", along, 0.32)
v = math_node("DIVIDE", sep.outputs["Z"], 0.36)
fu, fv = math_node("FRACT", u), math_node("FRACT", v)
in_u = math_node("MULTIPLY", math_node("GREATER_THAN", fu, 0.25), math_node("LESS_THAN", fu, 0.80))
in_v = math_node("MULTIPLY", math_node("GREATER_THAN", fv, 0.30), math_node("LESS_THAN", fv, 0.78))
pane = math_node("MULTIPLY", in_u, in_v)
wall = math_node("LESS_THAN", math_node("ABSOLUTE", normal.outputs["Z"]), 0.5)
pane = math_node("MULTIPLY", pane, wall)
cell = nt.nodes.new("ShaderNodeCombineXYZ")
nt.links.new(math_node("FLOOR", u), cell.inputs["X"])
nt.links.new(math_node("FLOOR", v), cell.inputs["Y"])
info = nt.nodes.new("ShaderNodeObjectInfo")
nt.links.new(math_node("MULTIPLY", info.outputs["Random"], 1000), cell.inputs["Z"])
white = nt.nodes.new("ShaderNodeTexWhiteNoise")
nt.links.new(cell.outputs["Vector"], white.inputs["Vector"])
lit = math_node("MULTIPLY", math_node("GREATER_THAN", white.outputs["Value"], 0.72), pane)
split = nt.nodes.new("ShaderNodeSeparateColor")
nt.links.new(white.outputs["Color"], split.inputs["Color"])
warm = nt.nodes.new("ShaderNodeValToRGB")
warm.color_ramp.elements[0].color = (1.0, 0.45, 0.13, 1)
warm.color_ramp.elements[1].color = (0.85, 0.92, 1.0, 1)
warm.color_ramp.elements.new(0.75).color = (1.0, 0.72, 0.38, 1)
nt.links.new(split.outputs["Green"], warm.inputs["Fac"])
nt.links.new(warm.outputs["Color"], b.inputs["Emission Color"])
nt.links.new(math_node("MULTIPLY", lit, math_node("MULTIPLY", split.outputs["Blue"], 3.0)), b.inputs["Emission Strength"])
tone = nt.nodes.new("ShaderNodeValToRGB")
tone.color_ramp.elements[0].color = (0.10, 0.11, 0.14, 1)
tone.color_ramp.elements[1].color = (0.34, 0.29, 0.25, 1)
nt.links.new(info.outputs["Random"], tone.inputs["Fac"])
nt.links.new(tone.outputs["Color"], b.inputs["Base Color"])

# haze: far things take the sky's colour
out = nt.nodes["Material Output"]
view = nt.nodes.new("ShaderNodeCameraData")
far = nt.nodes.new("ShaderNodeMapRange")
far.inputs["From Min"].default_value = 25
far.inputs["From Max"].default_value = 190
far.inputs["To Max"].default_value = 0.96
air = nt.nodes.new("ShaderNodeEmission")
air.inputs["Color"].default_value = (0.80, 0.32, 0.17, 1)
mix = nt.nodes.new("ShaderNodeMixShader")
nt.links.new(view.outputs["View Distance"], far.inputs["Value"])
nt.links.new(far.outputs["Result"], mix.inputs["Fac"])
nt.links.new(b.outputs["BSDF"], mix.inputs[1])
nt.links.new(air.outputs["Emission"], mix.inputs[2])
nt.links.new(mix.outputs["Shader"], out.inputs["Surface"])


def flat(name, color, emit=0.0, rough=0.6):
    mm = bpy.data.materials.new(name)
    mm.use_nodes = True
    p = mm.node_tree.nodes["Principled BSDF"]
    p.inputs["Base Color"].default_value = (*color, 1)
    p.inputs["Roughness"].default_value = rough
    p.inputs["Emission Color"].default_value = (*color, 1)
    p.inputs["Emission Strength"].default_value = emit
    return mm


bm = bmesh.new()
bmesh.ops.create_cube(bm, size=1)
bmesh.ops.translate(bm, vec=(0, 0, 0.5), verts=bm.verts)
unit = bpy.data.meshes.new("block")
bm.to_mesh(unit)
unit.materials.append(m)


def block(x, y, z, w, d, h):
    o = bpy.data.objects.new("block", unit)
    o.location, o.scale = (x, y, z), (w, d, h)
    scene.collection.objects.link(o)


PITCH, STREET = 5.0, 1.4
for ix in range(-24, 25):
    for iy in range(-4, 44):
        cx, cy = ix * PITCH, iy * PITCH
        near = math.exp(-((cx / 22) ** 2 + ((cy - 60) / 30) ** 2))
        side = PITCH - STREET
        for qx in (-0.25, 0.25):
            for qy in (-0.25, 0.25):
                h = random.uniform(2.0, 5.0) + near * random.uniform(2, 22) * random.random()
                w, d = side / 2 * random.uniform(0.82, 0.98), side / 2 * random.uniform(0.82, 0.98)
                x, y = cx + qx * side, cy + qy * side
                block(x, y, 0, w, d, h)
                if h > 7:
                    k = random.uniform(0.55, 0.8)
                    block(x, y, h, w * k, d * k, h * random.uniform(0.1, 0.35))

bm = bmesh.new()
bmesh.ops.create_grid(bm, x_segments=1, y_segments=1, size=400)
me = bpy.data.meshes.new("ground")
bm.to_mesh(me)
me.materials.append(flat("asphalt", (0.05, 0.03, 0.035), 0, 1.0))
gt = me.materials[0].node_tree
ga, gm, gv, gf = (gt.nodes.new(k) for k in ("ShaderNodeEmission", "ShaderNodeMixShader", "ShaderNodeCameraData", "ShaderNodeMapRange"))
ga.inputs["Color"].default_value = (0.80, 0.32, 0.17, 1)
gf.inputs["From Min"].default_value, gf.inputs["From Max"].default_value = 25, 190
gt.links.new(gv.outputs["View Distance"], gf.inputs["Value"])
gt.links.new(gf.outputs["Result"], gm.inputs["Fac"])
gt.links.new(gt.nodes["Principled BSDF"].outputs["BSDF"], gm.inputs[1])
gt.links.new(ga.outputs["Emission"], gm.inputs[2])
gt.links.new(gm.outputs["Shader"], gt.nodes["Material Output"].inputs["Surface"])
scene.collection.objects.link(bpy.data.objects.new("ground", me))

# street glow, and traffic that moves along the avenues
bm = bmesh.new()
bmesh.ops.create_cube(bm, size=1)
car = bpy.data.meshes.new("car")
bm.to_mesh(car)
car_red = car.copy()
car.materials.append(flat("headlight", (1.0, 0.85, 0.6), 18))
car_red.materials.append(flat("taillight", (1.0, 0.05, 0.02), 12))
for ix in range(-12, 13):
    x = (ix + 0.5) * PITCH
    for _ in range(26):
        towards = random.random() < 0.5
        o = bpy.data.objects.new("car", car if towards else car_red)
        o.scale = (0.10, 0.22, 0.06)
        y = random.uniform(-10, 150)
        lane = -0.25 if towards else 0.25
        o.location = (x + lane, y, 0.08)
        o.keyframe_insert("location", frame=1)
        o.location.y += (-1 if towards else 1) * random.uniform(4, 8)
        o.keyframe_insert("location", frame=FRAMES)
        scene.collection.objects.link(o)

# dusk sky: orange at the horizon, blue above; haze through a volume-free trick
world = bpy.data.worlds.new("world")
world.use_nodes = True
wt = world.node_tree
coord = wt.nodes.new("ShaderNodeTexCoord")
ws = wt.nodes.new("ShaderNodeSeparateXYZ")
ramp = wt.nodes.new("ShaderNodeValToRGB")
wt.links.new(coord.outputs["Generated"], ws.inputs["Vector"])
wt.links.new(ws.outputs["Z"], ramp.inputs["Fac"])
ramp.color_ramp.elements[0].color = (0.95, 0.32, 0.10, 1)
ramp.color_ramp.elements[1].color = (0.01, 0.025, 0.09, 1)
ramp.color_ramp.elements[1].position = 0.55
ramp.color_ramp.elements.new(0.10).color = (0.55, 0.22, 0.22, 1)
ramp.color_ramp.elements.new(0.25).color = (0.09, 0.09, 0.22, 1)
wt.links.new(ramp.outputs["Color"], wt.nodes["Background"].inputs["Color"])
wt.nodes["Background"].inputs["Strength"].default_value = 1.3
scene.world = world

sun = bpy.data.lights.new("sun", "SUN")
sun.energy, sun.color, sun.angle = 1.2, (1, 0.5, 0.25), math.radians(3)
so = bpy.data.objects.new("sun", sun)
so.rotation_euler = Vector((0.8, -0.6, -0.18)).to_track_quat("-Z", "Y").to_euler()
scene.collection.objects.link(so)

cam = bpy.data.cameras.new("camera")
cam.lens = 32
cam.clip_end = 1000
o = bpy.data.objects.new("camera", cam)
scene.collection.objects.link(o)
scene.camera = o
for i in range(16):
    t = i / 15
    e = t * t * (3 - 2 * t)
    o.location = (2.5, -14 - 3 * e, 13 + 9 * e)
    pitch = -24 + 17 * e
    o.rotation_euler = (math.radians(90 + pitch), 0, 0)
    f = 1 + t * (FRAMES - 1)
    o.keyframe_insert("location", frame=f)
    o.keyframe_insert("rotation_euler", frame=f)
