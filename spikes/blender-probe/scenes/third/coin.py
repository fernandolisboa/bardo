import bpy, bmesh, math, random
from mathutils import Vector, noise

random.seed(1)
scene = bpy.context.scene


def material(name, color, metallic=0.0, rough=0.5):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = m.node_tree.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*color, 1)
    b.inputs["Metallic"].default_value = metallic
    b.inputs["Roughness"].default_value = rough
    return m


# The emperor's profile, facing right, as a closed outline (coin units, radius 1).
profile = [
    (-0.34, -0.66), (-0.27, -0.46), (-0.27, -0.28), (-0.38, -0.12), (-0.45, 0.08),
    (-0.43, 0.30), (-0.30, 0.47), (-0.10, 0.55), (0.10, 0.53), (0.23, 0.44),
    (0.29, 0.32), (0.305, 0.22), (0.30, 0.17), (0.335, 0.10), (0.385, 0.02),
    (0.385, -0.02), (0.325, -0.05), (0.325, -0.09), (0.345, -0.125), (0.325, -0.155),
    (0.335, -0.19), (0.31, -0.22), (0.33, -0.28), (0.30, -0.35), (0.20, -0.375),
    (0.08, -0.35), (0.03, -0.42), (0.05, -0.54), (0.12, -0.66), (-0.10, -0.74),
]


def spline(points, steps=6):
    """Catmull-Rom through the outline, so the head has no corners."""
    done = []
    n = len(points)
    for i in range(n):
        p0, p1, p2, p3 = (Vector(points[(i + k) % n]) for k in (-1, 0, 1, 2))
        for s in range(steps):
            t = s / steps
            q = 0.5 * (2 * p1 + (p2 - p0) * t + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t**2 + (3 * p1 - p0 - 3 * p2 + p3) * t**3)
            done.append((q.x, q.y))
    return done


profile = spline(profile)


def inside(x, y):
    hit = False
    j = len(profile) - 1
    for i in range(len(profile)):
        xi, yi = profile[i]
        xj, yj = profile[j]
        if (yi > y) != (yj > y) and x < (xj - xi) * (y - yi) / (yj - yi) + xi:
            hit = not hit
        j = i
    return hit


def edge(x, y):
    best = 9.0
    for i in range(len(profile)):
        a, b = Vector(profile[i - 1]), Vector(profile[i])
        d = b - a
        t = max(0, min(1, (Vector((x, y)) - a).dot(d) / d.length_squared))
        best = min(best, (a + d * t - Vector((x, y))).length)
    return best


def relief(x, y):
    r = math.hypot(x, y)
    h = 0.0
    if 0.93 < r < 0.99:
        h += 0.035
    # beaded border
    a = math.atan2(y, x)
    beads = 80
    ba = round(a / (2 * math.pi) * beads) / beads * 2 * math.pi
    bd = math.hypot(x - 0.87 * math.cos(ba), y - 0.87 * math.sin(ba))
    if bd < 0.026:
        h += 0.03 * math.sqrt(max(0, 1 - (bd / 0.026) ** 2))
    if inside(x, y):
        d = edge(x, y)
        k = min(1, d / 0.16)
        h += 0.055 * math.sqrt(k * (2 - k))
        # hair
        if y > 0.20 - 0.55 * (x + 0.1) - (0.25 if x < -0.16 else 0) and x < 0.16 and y > -0.05:
            h += 0.007 * math.sin(70 * (x * 0.5 + y) + 4 * math.sin(9 * x)) * k
        # laurel band
        band = abs(y - (0.26 + 0.10 * x))
        if band < 0.045:
            h += 0.02
        # eye
        e = math.hypot((x - 0.215) / 1.7, y - 0.115)
        if e < 0.03:
            h += 0.010 * (1 - e / 0.03)
        if abs(y - 0.165 + 0.3 * (x - 0.22) ** 2) < 0.014 and x > 0.13:
            h += 0.012
        # ear
        e = math.hypot(x + 0.10, (y - 0.03) / 1.5)
        if e < 0.05:
            h += 0.012 * math.sin(e / 0.05 * math.pi)
    h += 0.006 * noise.noise(Vector((x * 9, y * 9, 0)))
    return h


bm = bmesh.new()
rings, segs = 200, 540
centre = bm.verts.new((0, 0, 0.06 + relief(0, 0)))
last = None
for ring in range(1, rings + 1):
    r = ring / rings
    row = []
    for s in range(segs):
        a = 2 * math.pi * s / segs
        wobble = 1 + 0.012 * noise.noise(Vector((math.cos(a) * 2, math.sin(a) * 2, 3)))
        x, y = r * math.cos(a), r * math.sin(a)
        row.append(bm.verts.new((x * wobble, y * wobble, 0.06 + relief(x, y))))
    for s in range(segs):
        t = (s + 1) % segs
        if last is None:
            bm.faces.new((centre, row[s], row[t]))
        else:
            bm.faces.new((last[s], row[s], row[t], last[t]))
    last = row
bottom = [bm.verts.new((v.co.x, v.co.y, -0.06)) for v in last]
for s in range(segs):
    t = (s + 1) % segs
    bm.faces.new((last[s], bottom[s], bottom[t], last[t]))
bm.faces.new(list(reversed(bottom)))
mesh = bpy.data.meshes.new("coin")
bm.to_mesh(mesh)
for p in mesh.polygons:
    p.use_smooth = True
coin = bpy.data.objects.new("coin", mesh)
scene.collection.objects.link(coin)

silver = material("silver", (0.72, 0.70, 0.66), 1.0, 0.4)
nt = silver.node_tree
tex = nt.nodes.new("ShaderNodeTexNoise")
tex.inputs["Scale"].default_value = 14
tex.inputs["Detail"].default_value = 8
ramp = nt.nodes.new("ShaderNodeMapRange")
ramp.inputs["To Min"].default_value = 0.22
ramp.inputs["To Max"].default_value = 0.55
nt.links.new(tex.outputs["Fac"], ramp.inputs["Value"])
nt.links.new(ramp.outputs["Result"], nt.nodes["Principled BSDF"].inputs["Roughness"])
mesh.materials.append(silver)

coin.rotation_euler = (0, 0, math.radians(-25))
coin.keyframe_insert("rotation_euler", frame=1)
coin.rotation_euler = (0, 0, math.radians(20))
coin.keyframe_insert("rotation_euler", frame=FRAMES)
coin.location.z = 0.06

velvet = material("velvet", (0.004, 0.004, 0.005), 0, 1)
velvet.node_tree.nodes["Principled BSDF"].inputs["Sheen Weight"].default_value = 0.4
pm = bpy.data.meshes.new("cloth")
n = 120
verts = [((i / n - 0.5) * 10, (j / n - 0.5) * 10, 0) for j in range(n + 1) for i in range(n + 1)]
verts = [(x, y, 0.10 * max(0, math.hypot(x, y) - 1.3) * noise.noise(Vector((x * 0.8, y * 0.8, 1)))) for x, y, _ in verts]
faces = [(j * (n + 1) + i, j * (n + 1) + i + 1, (j + 1) * (n + 1) + i + 1, (j + 1) * (n + 1) + i) for j in range(n) for i in range(n)]
pm.from_pydata(verts, [], faces)
for p in pm.polygons:
    p.use_smooth = True
pm.materials.append(velvet)
cloth = bpy.data.objects.new("cloth", pm)
scene.collection.objects.link(cloth)

world = bpy.data.worlds.new("world")
world.use_nodes = True
world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.02, 0.025, 0.035, 1)
world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.6
scene.world = world


def area(name, loc, target, size, power, color):
    d = bpy.data.lights.new(name, "AREA")
    d.size, d.energy, d.color = size, power, color
    o = bpy.data.objects.new(name, d)
    o.location = loc
    o.rotation_euler = (Vector(target) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()
    scene.collection.objects.link(o)


area("key", (-3.2, 1.2, 1.5), (0, 0, 0), 0.8, 230, (1, 0.93, 0.82))
area("fill", (2.5, -2.0, 3.0), (0, 0, 0), 2.0, 25, (0.7, 0.8, 1))

cam = bpy.data.cameras.new("camera")
cam.lens = 85
o = bpy.data.objects.new("camera", cam)
o.location = (0, -3.4, 4.2)
o.rotation_euler = (Vector((0, 0, 0.05)) - o.location).to_track_quat("-Z", "Y").to_euler()
scene.collection.objects.link(o)
cam.dof.use_dof = True
cam.dof.focus_distance = o.location.length
cam.dof.aperture_fstop = 4
scene.camera = o
