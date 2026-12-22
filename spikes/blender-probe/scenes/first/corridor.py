import bpy, bmesh, math, random
from mathutils import Vector

random.seed(5)
scene = bpy.context.scene
LENGTH, WIDTH, HEIGHT = 22.0, 2.6, 2.8


def painted(name, color, rough, stain, scale=2.0, bump=0.15):
    """A dirty surface: two colours mixed by noise, with a bump."""
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nt = m.node_tree
    b = nt.nodes["Principled BSDF"]
    b.inputs["Roughness"].default_value = rough
    coord = nt.nodes.new("ShaderNodeTexCoord")
    noise = nt.nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = scale
    noise.inputs["Detail"].default_value = 10
    noise.inputs["Roughness"].default_value = 0.65
    ramp = nt.nodes.new("ShaderNodeValToRGB")
    ramp.color_ramp.elements[0].position = 0.42
    ramp.color_ramp.elements[1].position = 0.62
    ramp.color_ramp.elements[0].color = (*stain, 1)
    ramp.color_ramp.elements[1].color = (*color, 1)
    bm_ = nt.nodes.new("ShaderNodeBump")
    bm_.inputs["Strength"].default_value = bump
    nt.links.new(coord.outputs["Object"], noise.inputs["Vector"])
    nt.links.new(noise.outputs["Fac"], ramp.inputs["Fac"])
    nt.links.new(ramp.outputs["Color"], b.inputs["Base Color"])
    nt.links.new(noise.outputs["Fac"], bm_.inputs["Height"])
    nt.links.new(bm_.outputs["Normal"], b.inputs["Normal"])
    return m


def glow(name, color, strength):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (0, 0, 0, 1)
    b.inputs["Emission Color"].default_value = (*color, 1)
    b.inputs["Emission Strength"].default_value = strength
    return m


def box(name, centre, size, mat, rot=0.0, bevel=0.0):
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1)
    bmesh.ops.scale(bm, vec=size, verts=bm.verts)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    me.materials.append(mat)
    o = bpy.data.objects.new(name, me)
    o.location = centre
    o.rotation_euler.z = rot
    if bevel:
        mod = o.modifiers.new("bevel", "BEVEL")
        mod.width = bevel
        mod.segments = 2
    scene.collection.objects.link(o)
    return o


upper = painted("plaster", (0.42, 0.45, 0.40), 0.8, (0.16, 0.14, 0.10), 1.6)
lower = painted("green paint", (0.10, 0.20, 0.16), 0.45, (0.06, 0.07, 0.05), 2.2)
ceiling = painted("ceiling", (0.40, 0.40, 0.37), 0.9, (0.12, 0.10, 0.07), 1.2)
wood = painted("door", (0.24, 0.27, 0.24), 0.5, (0.10, 0.09, 0.07), 3)
metal = painted("metal", (0.35, 0.36, 0.36), 0.35, (0.16, 0.09, 0.05), 5)

# wet chequered floor
floor = painted("floor", (0.2, 0.2, 0.2), 0.25, (0.05, 0.05, 0.05), 3)
nt = floor.node_tree
check = nt.nodes.new("ShaderNodeTexChecker")
check.inputs["Scale"].default_value = 2.5
check.inputs["Color1"].default_value = (0.24, 0.24, 0.22, 1)
check.inputs["Color2"].default_value = (0.05, 0.06, 0.055, 1)
coord = next(n for n in nt.nodes if n.type == "TEX_COORD")
noise = next(n for n in nt.nodes if n.type == "TEX_NOISE")
nt.links.new(coord.outputs["Object"], check.inputs["Vector"])
nt.links.new(check.outputs["Color"], nt.nodes["Principled BSDF"].inputs["Base Color"])
rough = nt.nodes.new("ShaderNodeMapRange")
rough.inputs["From Min"].default_value = 0.35
rough.inputs["From Max"].default_value = 0.65
rough.inputs["To Min"].default_value = 0.05
rough.inputs["To Max"].default_value = 0.5
nt.links.new(noise.outputs["Fac"], rough.inputs["Value"])
nt.links.new(rough.outputs["Result"], nt.nodes["Principled BSDF"].inputs["Roughness"])

mid = LENGTH / 2
box("floor", (0, mid, -0.05), (WIDTH, LENGTH, 0.1), floor)
box("ceiling", (0, mid, HEIGHT + 0.05), (WIDTH, LENGTH, 0.1), ceiling)
for side in (-1, 1):
    x = side * (WIDTH / 2 + 0.05)
    box("wall low", (x, mid, 0.6), (0.1, LENGTH, 1.2), lower)
    box("wall high", (x, mid, 1.2 + (HEIGHT - 1.2) / 2), (0.1, LENGTH, HEIGHT - 1.2), upper)
    box("rail", (side * (WIDTH / 2 - 0.03), mid, 1.0), (0.05, LENGTH, 0.12), wood, bevel=0.01)
    box("skirting", (side * (WIDTH / 2 - 0.01), mid, 0.06), (0.03, LENGTH, 0.12), metal)
    for i, y in enumerate((3.2, 7.4, 11.6, 15.8)):
        y += 0.9 if side > 0 else 0
        w = side * (WIDTH / 2)
        box("frame", (w, y, 1.08), (0.10, 1.12, 2.2), metal, bevel=0.01)
        box("door", (w - side * 0.03, y, 1.04), (0.10, 0.96, 2.06), wood, bevel=0.01)
        box("window", (w - side * 0.085, y, 1.55), (0.01, 0.3, 0.45), glow("dark glass", (0.02, 0.03, 0.04), 0.3))
        box("handle", (w - side * 0.11, y - 0.38, 1.02), (0.05, 0.12, 0.03), metal)

# end wall with an opening, and a door standing ajar in it
gap = 1.0
side_w = (WIDTH - gap) / 2
for side in (-1, 1):
    box("end", (side * (gap / 2 + side_w / 2), LENGTH, HEIGHT / 2), (side_w, 0.12, HEIGHT), upper)
box("lintel", (0, LENGTH, 2.1 + (HEIGHT - 2.1) / 2), (gap, 0.12, HEIGHT - 2.1), upper)
hinge = bpy.data.objects.new("hinge", None)
hinge.location = (-gap / 2, LENGTH - 0.05, 0)
scene.collection.objects.link(hinge)
door = box("ajar", (gap / 2, 0, 1.04), (gap - 0.02, 0.05, 2.08), wood, bevel=0.008)
door.parent = hinge
hinge.rotation_euler.z = math.radians(-32)
box("room beyond", (0, LENGTH + 4, 1.5), (6, 0.1, 5), glow("cold", (0.45, 0.70, 1.0), 6))

light = bpy.data.lights.new("cold", "AREA")
light.shape = "RECTANGLE"
light.size, light.size_y, light.energy, light.color = 1.2, 2.2, 500, (0.55, 0.75, 1)
o = bpy.data.objects.new("cold", light)
o.location = (0.2, LENGTH + 1.2, 1.4)
o.rotation_euler = (math.radians(-90), 0, 0)
scene.collection.objects.link(o)

# ceiling lamps, one of them flickering
for i, y in enumerate((4, 9, 14, 19)):
    alive = i == 1
    lamp = glow(f"tube {i}", (0.85, 1.0, 0.9), 12 if alive else 0.05)
    box("housing", (0, y, HEIGHT - 0.04), (0.3, 1.3, 0.08), metal)
    box("tube", (0, y, HEIGHT - 0.1), (0.08, 1.2, 0.05), lamp)
    if alive:
        d = bpy.data.lights.new("flicker", "AREA")
        d.shape = "RECTANGLE"
        d.size, d.size_y, d.color = 0.2, 1.2, (0.82, 1.0, 0.88)
        lo = bpy.data.objects.new("flicker", d)
        lo.location = (0, y, HEIGHT - 0.16)
        scene.collection.objects.link(lo)
        socket = lamp.node_tree.nodes["Principled BSDF"].inputs["Emission Strength"]
        frame = 1
        while frame <= FRAMES:
            on = random.random() > 0.35
            level = random.uniform(0.7, 1) if on else random.uniform(0.0, 0.12)
            for f in (frame, frame + 2):
                d.energy = 90 * level
                d.keyframe_insert("energy", frame=f)
                socket.default_value = 14 * level
                socket.keyframe_insert("default_value", frame=f)
            frame += random.choice((3, 4, 6, 9, 14))

# debris and a trolley
for _ in range(90):
    s = random.uniform(0.02, 0.09)
    x = random.choice((-1, 1)) * random.uniform(0.55, 1.25)
    box("debris", (x, random.uniform(1.5, 21), s * 0.25), (s, s * random.uniform(0.5, 1.6), s * 0.4), upper, random.uniform(0, 3))
bed = (0.75, 10.4)
box("mattress", (bed[0], bed[1], 0.78), (0.65, 1.8, 0.10), painted("sheet", (0.45, 0.44, 0.38), 0.9, (0.2, 0.14, 0.08), 4), 0.06, 0.03)
box("frame", (bed[0], bed[1], 0.68), (0.68, 1.85, 0.05), metal, 0.06)
for dx in (-0.28, 0.28):
    for dy in (-0.8, 0.8):
        box("leg", (bed[0] + dx, bed[1] + dy, 0.34), (0.035, 0.035, 0.66), metal)

world = bpy.data.worlds.new("world")
world.use_nodes = True
world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.004, 0.006, 0.009, 1)
scene.world = world

cam = bpy.data.cameras.new("camera")
cam.lens = 28
o = bpy.data.objects.new("camera", cam)
scene.collection.objects.link(o)
scene.camera = o
for i in range(0, 11):
    t = i / 10
    o.location = (0.04 * math.sin(t * 9), 0.8 + 5.2 * t, 1.5 + 0.02 * math.sin(t * 18))
    o.rotation_euler = (math.radians(89), 0, math.radians(0.6 * math.sin(t * 5)))
    f = 1 + t * (FRAMES - 1)
    o.keyframe_insert("location", frame=f)
    o.keyframe_insert("rotation_euler", frame=f)
