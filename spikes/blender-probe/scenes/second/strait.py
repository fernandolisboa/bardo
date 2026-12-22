import bpy, json, math
from mathutils import Vector

scene = bpy.context.scene
facts = json.load(open(ASSETS + "/gibraltar.json"))
image = bpy.data.images.load(ASSETS + "/gibraltar.png")
image.colorspace_settings.name = "Non-Color"
W, H = image.size
px = list(image.pixels)
ch = image.channels
SCALE = 10 / facts["width_m"]  # the map is ten units wide
MX, MY = 10.0, facts["height_m"] * SCALE
EXAG = 5.0
low, span = facts["black_m"], facts["white_m"] - facts["black_m"]


def metres(c, r):
    return low + span * px[(r * W + c) * ch]


def mercator(lat):
    return math.log(math.tan(math.pi / 4 + math.radians(lat) / 2))


def spot(lat, lon):
    x = (lon - facts["west"]) / (facts["east"] - facts["west"])
    s, n = mercator(facts["south"]), mercator(facts["north"])
    y = (mercator(lat) - s) / (n - s)
    c, r = min(W - 1, int(x * (W - 1))), min(H - 1, int(y * (H - 1)))
    z = max(0, metres(c, r)) * SCALE * EXAG
    return Vector(((x - 0.5) * MX, (y - 0.5) * MY, z))


verts = [((c / (W - 1) - 0.5) * MX, (r / (H - 1) - 0.5) * MY, metres(c, r) * SCALE * EXAG) for r in range(H) for c in range(W)]
faces = [(r * W + c, r * W + c + 1, (r + 1) * W + c + 1, (r + 1) * W + c) for r in range(H - 1) for c in range(W - 1)]
me = bpy.data.meshes.new("land")
me.from_pydata(verts, [], faces)
for p in me.polygons:
    p.use_smooth = True
land = bpy.data.objects.new("land", me)
scene.collection.objects.link(land)

m = bpy.data.materials.new("land")
m.use_nodes = True
nt = m.node_tree
b = nt.nodes["Principled BSDF"]
b.inputs["Roughness"].default_value = 0.9
geo = nt.nodes.new("ShaderNodeNewGeometry")
sep = nt.nodes.new("ShaderNodeSeparateXYZ")
rng = nt.nodes.new("ShaderNodeMapRange")
rng.inputs["From Min"].default_value = 0
rng.inputs["From Max"].default_value = facts["white_m"] * SCALE * EXAG
ramp = nt.nodes.new("ShaderNodeValToRGB")
nt.links.new(geo.outputs["Position"], sep.inputs["Vector"])
nt.links.new(sep.outputs["Z"], rng.inputs["Value"])
nt.links.new(rng.outputs["Result"], ramp.inputs["Fac"])
nt.links.new(ramp.outputs["Color"], b.inputs["Base Color"])
cr = ramp.color_ramp
cr.elements[0].color = (0.30, 0.33, 0.16, 1)
cr.elements[1].color = (0.62, 0.52, 0.40, 1)
cr.elements.new(0.15).color = (0.42, 0.40, 0.20, 1)
cr.elements.new(0.45).color = (0.45, 0.33, 0.19, 1)
me.materials.append(m)


def flat(name, color, rough=0.5, emit=0.0):
    mm = bpy.data.materials.new(name)
    mm.use_nodes = True
    p = mm.node_tree.nodes["Principled BSDF"]
    p.inputs["Base Color"].default_value = (*color, 1)
    p.inputs["Roughness"].default_value = rough
    p.inputs["Emission Color"].default_value = (*color, 1)
    p.inputs["Emission Strength"].default_value = emit
    return mm


sea = bpy.data.meshes.new("sea")
s = 40
sea.from_pydata([(-s, -s, 0.002), (s, -s, 0.002), (s, s, 0.002), (-s, s, 0.002)], [], [(0, 1, 2, 3)])
sea.materials.append(flat("sea", (0.015, 0.07, 0.13), 0.25))
scene.collection.objects.link(bpy.data.objects.new("sea", sea))

tangier, tarifa = spot(35.79, -5.81), spot(36.01, -5.60)
red = flat("route", (0.9, 0.02, 0.02), 0.4, 1.2)
curve = bpy.data.curves.new("route", "CURVE")
curve.dimensions = "3D"
curve.bevel_depth = 0.022
curve.bevel_resolution = 4
sp = curve.splines.new("POLY")
n = 60
sp.points.add(n)
for i in range(n + 1):
    t = i / n
    p = tangier.lerp(tarifa, t)
    sp.points[i].co = (p.x, p.y, p.z + 0.04 + 0.16 * math.sin(math.pi * t), 1)
curve.materials.append(red)
curve.bevel_factor_end = 0
curve.keyframe_insert("bevel_factor_end", frame=15)
curve.bevel_factor_end = 1
curve.keyframe_insert("bevel_factor_end", frame=int(FRAMES * 0.75))
scene.collection.objects.link(bpy.data.objects.new("route", curve))

cam = bpy.data.cameras.new("camera")
cam.lens = 45
o = bpy.data.objects.new("camera", cam)
scene.collection.objects.link(o)
scene.camera = o
focus = (tangier + tarifa) / 2
for i in range(11):
    t = i / 10
    e = t * t * (3 - 2 * t)
    a = math.radians(-100 + 16 * e)
    d = 7.4 - 0.8 * e
    o.location = focus + Vector((d * 0.75 * math.cos(a), d * 0.75 * math.sin(a), d * 0.66))
    o.rotation_euler = (focus - o.location).to_track_quat("-Z", "Y").to_euler()
    f = 1 + t * (FRAMES - 1)
    o.keyframe_insert("location", frame=f)
    o.keyframe_insert("rotation_euler", frame=f)

white = flat("label", (1, 1, 1), 0.6, 1.0)
for name, place, off in (("Tangier", tangier, Vector((-0.62, 0.05, 0.22))), ("Tarifa", tarifa, Vector((-0.52, 0.10, 0.20)))):
    pin = bpy.data.meshes.new("pin")
    seg, r = 24, 0.06
    vs = [(0, 0, 0)] + [(r * math.cos(2 * math.pi * i / seg), r * math.sin(2 * math.pi * i / seg), 0.14) for i in range(seg)] + [(0, 0, 0.18)]
    fs = [(0, 1 + (i + 1) % seg, 1 + i) for i in range(seg)] + [(seg + 1, 1 + i, 1 + (i + 1) % seg) for i in range(seg)]
    pin.from_pydata(vs, [], fs)
    pin.materials.append(red)
    po = bpy.data.objects.new("pin", pin)
    po.location = place
    scene.collection.objects.link(po)
    text = bpy.data.curves.new(name, "FONT")
    text.body = name
    text.size = 0.27
    text.align_x = "CENTER"
    text.extrude = 0.006
    text.materials.append(white)
    to = bpy.data.objects.new(name, text)
    to.location = place + off
    con = to.constraints.new("COPY_ROTATION")
    con.target = o
    scene.collection.objects.link(to)

world = bpy.data.worlds.new("world")
world.use_nodes = True
world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.45, 0.6, 0.8, 1)
world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.5
scene.world = world
sun = bpy.data.lights.new("sun", "SUN")
sun.energy, sun.color, sun.angle = 4, (1, 0.92, 0.8), math.radians(1)
so = bpy.data.objects.new("sun", sun)
so.rotation_euler = Vector((1, -0.6, -0.65)).to_track_quat("-Z", "Y").to_euler()
scene.collection.objects.link(so)
