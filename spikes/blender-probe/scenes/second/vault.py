import bpy, bmesh, math, random
from mathutils import Vector

random.seed(6)
scene = bpy.context.scene


def material(name, color, metallic=0.0, rough=0.5, noise_scale=0.0):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nt = m.node_tree
    b = nt.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*color, 1)
    b.inputs["Metallic"].default_value = metallic
    b.inputs["Roughness"].default_value = rough
    if noise_scale:
        coord = nt.nodes.new("ShaderNodeTexCoord")
        tex = nt.nodes.new("ShaderNodeTexNoise")
        tex.inputs["Scale"].default_value = noise_scale
        tex.inputs["Detail"].default_value = 6
        span = nt.nodes.new("ShaderNodeMapRange")
        span.inputs["To Min"].default_value = rough * 0.6
        span.inputs["To Max"].default_value = min(1, rough * 1.6)
        nt.links.new(coord.outputs["Object"], tex.inputs["Vector"])
        nt.links.new(tex.outputs["Fac"], span.inputs["Value"])
        nt.links.new(span.outputs["Result"], b.inputs["Roughness"])
    return m


steel = material("steel", (0.42, 0.43, 0.44), 1, 0.28, 8)
bright = material("bright steel", (0.70, 0.70, 0.70), 1, 0.16, 12)
brass = material("brass", (0.80, 0.55, 0.22), 1, 0.25, 10)
gold = material("gold", (1.0, 0.66, 0.20), 1, 0.20, 6)
stone = material("stone", (0.22, 0.19, 0.16), 0, 0.6, 3)
marble = material("marble", (0.10, 0.09, 0.08), 0, 0.12, 2)
wood = material("wood", (0.12, 0.05, 0.022), 0, 0.35, 4)


def link(name, me, mat, loc=(0, 0, 0), rot=(0, 0, 0), bevel=0.0):
    if not me.materials:
        me.materials.append(mat)
    o = bpy.data.objects.new(name, me)
    o.location, o.rotation_euler = loc, rot
    if bevel:
        mod = o.modifiers.new("bevel", "BEVEL")
        mod.width, mod.segments = bevel, 3
    scene.collection.objects.link(o)
    return o


def box(name, loc, size, mat, bevel=0.0):
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1)
    bmesh.ops.scale(bm, vec=size, verts=bm.verts)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    return link(name, me, mat, loc, bevel=bevel)


def tube(name, loc, r, depth, mat, axis="Y", seg=96, bevel=0.0, inner=0.0):
    """A disc or, with inner, a ring; its axis along x, y or z."""
    bm = bmesh.new()
    if inner:
        loops = []
        for rr, z in ((r, -depth / 2), (r, depth / 2), (inner, depth / 2), (inner, -depth / 2)):
            loops.append([bm.verts.new((rr * math.cos(2 * math.pi * i / seg), rr * math.sin(2 * math.pi * i / seg), z)) for i in range(seg)])
        for k in range(4):
            p, q = loops[k], loops[(k + 1) % 4]
            for i in range(seg):
                j = (i + 1) % seg
                bm.faces.new((p[i], p[j], q[j], q[i]))
    else:
        bmesh.ops.create_cone(bm, cap_ends=True, segments=seg, radius1=r, radius2=r, depth=depth)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    rot = {"Y": (math.radians(90), 0, 0), "X": (0, math.radians(90), 0), "Z": (0, 0, 0)}[axis]
    return link(name, me, mat, loc, rot, bevel)


R = 1.25  # the opening
CZ = 1.35
# front wall with a round hole
bm = bmesh.new()
seg = 128
hole = [bm.verts.new((R * 1.08 * math.cos(2 * math.pi * i / seg), 0, CZ + R * 1.08 * math.sin(2 * math.pi * i / seg))) for i in range(seg)]
outer = []
for i in range(seg):
    a = 2 * math.pi * i / seg
    k = 6 / max(abs(math.cos(a)), abs(math.sin(a)))
    outer.append(bm.verts.new((k * math.cos(a), 0, CZ + k * math.sin(a))))
for i in range(seg):
    j = (i + 1) % seg
    bm.faces.new((hole[i], hole[j], outer[j], outer[i]))
me = bpy.data.meshes.new("front wall")
bm.to_mesh(me)
link("front wall", me, stone)
tube("jamb", (0, 0.25, CZ), R * 1.22, 0.7, bright, inner=R, bevel=0.03)
tube("jamb brass", (0, -0.14, CZ), R * 1.30, 0.08, brass, inner=R * 1.2, bevel=0.01)
for i in range(24):
    a = 2 * math.pi * i / 24
    tube("rivet", (R * 1.11 * math.cos(a), -0.12, CZ + R * 1.11 * math.sin(a)), 0.035, 0.05, brass, seg=20, bevel=0.01)

# the door, swung open to the left on its hinge
pivot = bpy.data.objects.new("hinge", None)
pivot.location = (-R * 1.25, -0.2, CZ)
scene.collection.objects.link(pivot)
parts = [
    tube("door", (R * 1.25, 0, 0), R * 1.02, 0.42, steel, bevel=0.03),
    tube("door plate", (R * 1.25, 0.24, 0), R * 0.86, 0.08, bright, bevel=0.02),
    tube("door ring", (R * 1.25, 0.29, 0), R * 0.60, 0.05, brass, inner=R * 0.54, bevel=0.01),
    tube("hub", (R * 1.25, 0.34, 0), 0.16, 0.16, brass, bevel=0.02),
]
for i in range(16):
    a = 2 * math.pi * i / 16
    bolt = tube("bolt", (R * 1.25 + R * 0.95 * math.cos(a), 0.12, R * 0.95 * math.sin(a)), 0.05, 0.28, bright, axis="Z", seg=24, bevel=0.008)
    bolt.rotation_euler = (0, math.pi / 2 - a, 0)
    parts.append(bolt)
for i in range(8):
    a = 2 * math.pi * i / 8
    rod = tube("rod", (R * 1.25 + R * 0.45 * math.cos(a), 0.32, R * 0.45 * math.sin(a)), 0.025, R * 0.75, brass, axis="Z", seg=16)
    rod.rotation_euler = (0, math.pi / 2 - a, 0)
    parts.append(rod)
for p in parts:
    p.parent = pivot
pivot.rotation_euler.z = math.radians(-105)
box("hinge post", (-R * 1.30, -0.12, CZ), (0.16, 0.22, 1.9), bright, 0.03)

# the room
DEPTH, HALF, TOP = 6.5, 2.1, 2.9
box("vault floor", (0, DEPTH / 2, -0.05), (2 * HALF, DEPTH + 0.4, 0.1), marble)
box("lobby floor", (0, -4, -0.05), (12, 8, 0.1), marble)
box("vault ceiling", (0, DEPTH / 2, TOP + 0.05), (2 * HALF, DEPTH, 0.1), stone)
box("sill", (0, 0.2, 0.0), (1.6, 0.9, 0.2), steel, 0.02)

# walls of deposit boxes: one mesh per cell, shared
def cell_mesh(w, h):
    bm = bmesh.new()
    bmesh.ops.create_cube(bm, size=1)
    bmesh.ops.scale(bm, vec=(0.05, w * 0.94, h * 0.92), verts=bm.verts)
    bmesh.ops.bevel(bm, geom=bm.edges[:], offset=0.008, segments=2, affect="EDGES")
    me = bpy.data.meshes.new("cell")
    bm.to_mesh(me)
    me.materials.append(steel)
    return me


def lock_mesh():
    bm = bmesh.new()
    bmesh.ops.create_cone(bm, cap_ends=True, segments=20, radius1=0.022, radius2=0.022, depth=0.03)
    me = bpy.data.meshes.new("lock")
    bm.to_mesh(me)
    me.materials.append(brass)
    return me


W, H = 0.36, 0.20
cell, lock = cell_mesh(W, H), lock_mesh()
plate_bm = bmesh.new()
bmesh.ops.create_cube(plate_bm, size=1)
bmesh.ops.scale(plate_bm, vec=(0.012, 0.09, 0.04), verts=plate_bm.verts)
plate = bpy.data.meshes.new("plate")
plate_bm.to_mesh(plate)
plate.materials.append(brass)
for side in (-1, 1):
    box("side wall", (side * (HALF + 0.05), DEPTH / 2 + 0.3, TOP / 2), (0.1, DEPTH, TOP), stone)
    for iy in range(int(DEPTH / W)):
        for iz in range(int(TOP / H)):
            y, z = 0.6 + W * (iy + 0.5), H * (iz + 0.5) + 0.05
            if y > DEPTH - 0.1:
                continue
            x = side * (HALF - 0.02)
            link("cell", cell, steel, (x, y, z))
            for dy in (-0.05, 0.05):
                link("lock", lock, brass, (x - side * 0.03, y + dy, z - 0.02), (0, math.pi / 2, 0))
            link("plate", plate, brass, (x - side * 0.028, y, z + 0.045))
# back wall of boxes
for ix in range(int(2 * HALF / W)):
    for iz in range(int(TOP / H)):
        x, z = -HALF + W * (ix + 0.5), H * (iz + 0.5) + 0.05
        link("cell", cell, steel, (x + 0.1, DEPTH - 0.05, z), (0, 0, math.pi / 2))
        link("lock", lock, brass, (x + 0.1, DEPTH - 0.08, z), (math.pi / 2, 0, 0))
box("back wall", (0, DEPTH + 0.05, TOP / 2), (2 * HALF, 0.1, TOP), stone)

# the table and its gold
ty = 4.2
box("table top", (0, ty, 0.80), (1.7, 0.95, 0.06), wood, 0.012)
for dx in (-0.75, 0.75):
    for dy in (-0.38, 0.38):
        box("table leg", (dx, ty + dy, 0.385), (0.08, 0.08, 0.77), wood, 0.01)


def bar_mesh():
    L, B, T = 0.25, 0.08, 0.045
    bm = bmesh.new()
    low = [bm.verts.new((x * L / 2, y * B / 2, 0)) for x, y in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
    top = [bm.verts.new((x * L / 2 * 0.92, y * B / 2 * 0.75, T)) for x, y in ((-1, -1), (1, -1), (1, 1), (-1, 1))]
    bm.faces.new(reversed(low))
    bm.faces.new(top)
    for i in range(4):
        j = (i + 1) % 4
        bm.faces.new((low[i], low[j], top[j], top[i]))
    bmesh.ops.bevel(bm, geom=bm.edges[:], offset=0.004, segments=2, affect="EDGES")
    me = bpy.data.meshes.new("bar")
    bm.to_mesh(me)
    me.materials.append(gold)
    return me


bar = bar_mesh()
for px, py, layers in ((-0.5, 0.05, 6), (0.0, 0.0, 9), (0.5, 0.06, 5), (-0.22, -0.28, 3), (0.27, -0.27, 2)):
    for k in range(layers):
        for q in range(3):
            off = (q - 1) * 0.088
            across = k % 2 == 1
            loc = (px + (off if across else 0), ty + py + (0 if across else off), 0.83 + k * 0.046)
            link("bar", bar, gold, loc, (0, 0, (math.pi / 2 if across else 0) + random.uniform(-0.02, 0.02)))

# hanging lamp over the table, green glass bankers' style shades are left out
def area(loc, target, size, power, color):
    d = bpy.data.lights.new("area", "AREA")
    d.size, d.energy, d.color = size, power, color
    o = bpy.data.objects.new("area", d)
    o.location = loc
    o.rotation_euler = (Vector(target) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()
    scene.collection.objects.link(o)


area((0, ty, TOP - 0.25), (0, ty, 0), 0.5, 130, (1, 0.80, 0.52))
area((0, 1.6, TOP - 0.15), (0, 1.6, 0), 0.5, 45, (1, 0.82, 0.58))
area((-2.5, -4.5, 3.6), (0.3, 0, 1.2), 1.5, 260, (1, 0.86, 0.66))
area((3.5, -3.5, 3), (-0.6, -0.5, 1.2), 1.5, 120, (0.75, 0.85, 1))

world = bpy.data.worlds.new("world")
world.use_nodes = True
world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.02, 0.017, 0.013, 1)
scene.world = world

cam = bpy.data.cameras.new("camera")
cam.lens = 30
o = bpy.data.objects.new("camera", cam)
scene.collection.objects.link(o)
scene.camera = o
cam.dof.use_dof = True
cam.dof.aperture_fstop = 2.8
for i in range(16):
    t = i / 15
    e = t * t * (3 - 2 * t)
    o.location = (0.35 * (1 - e), -3.9 + 6.0 * e, 1.55 - 0.10 * e)
    target = Vector((-0.25 * (1 - e), 4.2, 1.2 - 0.15 * e))
    o.rotation_euler = (target - o.location).to_track_quat("-Z", "Y").to_euler()
    cam.dof.focus_distance = (target - o.location).length
    f = 1 + t * (FRAMES - 1)
    o.keyframe_insert("location", frame=f)
    o.keyframe_insert("rotation_euler", frame=f)
    cam.dof.keyframe_insert("focus_distance", frame=f)
