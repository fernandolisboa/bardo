import bpy, json, math
from mathutils import Vector

scene = bpy.context.scene
facts = json.load(open(ASSETS + "/rio.json"))
image = bpy.data.images.load(ASSETS + "/rio.png")
image.colorspace_settings.name = "Non-Color"
W, H = image.size
px = list(image.pixels)
ch = image.channels
SCALE = 10 / facts["width_m"]
MX, MY = 10.0, facts["height_m"] * SCALE
EXAG = 2.0
low, span = facts["black_m"], facts["white_m"] - facts["black_m"]
RISE = 60


def metres(c, r):
    return low + span * px[(r * W + c) * ch]


verts = [((c / (W - 1) - 0.5) * MX, (r / (H - 1) - 0.5) * MY, metres(c, r) * SCALE * EXAG) for r in range(H) for c in range(W)]
faces = [(r * W + c, r * W + c + 1, (r + 1) * W + c + 1, (r + 1) * W + c) for r in range(H - 1) for c in range(W - 1)]
me = bpy.data.meshes.new("rio")
me.from_pydata(verts, [], faces)
for p in me.polygons:
    p.use_smooth = True
scene.collection.objects.link(bpy.data.objects.new("rio", me))

m = bpy.data.materials.new("land")
m.use_nodes = True
nt = m.node_tree
b = nt.nodes["Principled BSDF"]
b.inputs["Roughness"].default_value = 0.9
geo = nt.nodes.new("ShaderNodeNewGeometry")
sep = nt.nodes.new("ShaderNodeSeparateXYZ")
rng = nt.nodes.new("ShaderNodeMapRange")
rng.inputs["From Min"].default_value = 0
rng.inputs["From Max"].default_value = 1000 * SCALE * EXAG
ramp = nt.nodes.new("ShaderNodeValToRGB")
nt.links.new(geo.outputs["Position"], sep.inputs["Vector"])
nt.links.new(sep.outputs["Z"], rng.inputs["Value"])
nt.links.new(rng.outputs["Result"], ramp.inputs["Fac"])
nt.links.new(ramp.outputs["Color"], b.inputs["Base Color"])
cr = ramp.color_ramp
cr.elements[0].color = (0.62, 0.55, 0.42, 1)   # the built, low city
cr.elements[1].color = (0.34, 0.30, 0.22, 1)
cr.elements.new(0.06).color = (0.52, 0.47, 0.34, 1)
cr.elements.new(0.11).color = (0.10, 0.20, 0.06, 1)  # forest
cr.elements.new(0.6).color = (0.07, 0.15, 0.05, 1)
me.materials.append(m)

# haze: far things take the sky's colour
out = nt.nodes["Material Output"]
view = nt.nodes.new("ShaderNodeCameraData")
far = nt.nodes.new("ShaderNodeMapRange")
far.inputs["From Min"].default_value = 5
far.inputs["From Max"].default_value = 11
far.inputs["To Max"].default_value = 1.0
air = nt.nodes.new("ShaderNodeEmission")
air.inputs["Color"].default_value = (0.30, 0.384, 0.492, 1)
mix = nt.nodes.new("ShaderNodeMixShader")
nt.links.new(view.outputs["View Distance"], far.inputs["Value"])
nt.links.new(far.outputs["Result"], mix.inputs["Fac"])
nt.links.new(b.outputs["BSDF"], mix.inputs[1])
nt.links.new(air.outputs["Emission"], mix.inputs[2])
nt.links.new(mix.outputs["Shader"], out.inputs["Surface"])

water = bpy.data.materials.new("water")
water.use_nodes = True
wn = water.node_tree
wb = wn.nodes["Principled BSDF"]
nt, b = wn, wb
# haze: far things take the sky's colour
out = nt.nodes["Material Output"]
view = nt.nodes.new("ShaderNodeCameraData")
far = nt.nodes.new("ShaderNodeMapRange")
far.inputs["From Min"].default_value = 5
far.inputs["From Max"].default_value = 11
far.inputs["To Max"].default_value = 1.0
air = nt.nodes.new("ShaderNodeEmission")
air.inputs["Color"].default_value = (0.30, 0.384, 0.492, 1)
mix = nt.nodes.new("ShaderNodeMixShader")
nt.links.new(view.outputs["View Distance"], far.inputs["Value"])
nt.links.new(far.outputs["Result"], mix.inputs["Fac"])
nt.links.new(b.outputs["BSDF"], mix.inputs[1])
nt.links.new(air.outputs["Emission"], mix.inputs[2])
nt.links.new(mix.outputs["Shader"], out.inputs["Surface"])
wb.inputs["Base Color"].default_value = (0.01, 0.10, 0.17, 1)
wb.inputs["Roughness"].default_value = 0.12
wb.inputs["Alpha"].default_value = 1.0
noise = wn.nodes.new("ShaderNodeTexNoise")
noise.inputs["Scale"].default_value = 60
bump = wn.nodes.new("ShaderNodeBump")
bump.inputs["Strength"].default_value = 0.05
wn.links.new(noise.outputs["Fac"], bump.inputs["Height"])
wn.links.new(bump.outputs["Normal"], wb.inputs["Normal"])
sea = bpy.data.meshes.new("sea")
s = 60
sea.from_pydata([(-s, -s, 0), (s, -s, 0), (s, s, 0), (-s, s, 0)], [], [(0, 1, 2, 3)])
sea.materials.append(water)
so = bpy.data.objects.new("sea", sea)
scene.collection.objects.link(so)
for i in range(11):
    t = i / 10
    e = t * t * (3 - 2 * t)
    so.location.z = (0.5 + RISE * e) * SCALE * EXAG
    so.keyframe_insert("location", frame=20 + t * (FRAMES - 35))

world = bpy.data.worlds.new("world")
world.use_nodes = True
world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.50, 0.64, 0.82, 1)
world.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.6
scene.world = world
sun = bpy.data.lights.new("sun", "SUN")
sun.energy, sun.color, sun.angle = 3.5, (1, 0.9, 0.75), math.radians(1)
sl = bpy.data.objects.new("sun", sun)
sl.rotation_euler = Vector((-0.9, 0.5, -0.6)).to_track_quat("-Z", "Y").to_euler()
scene.collection.objects.link(sl)

cam = bpy.data.cameras.new("camera")
cam.lens = 35
o = bpy.data.objects.new("camera", cam)
scene.collection.objects.link(o)
scene.camera = o
focus = Vector((0.2, -0.6, 0))
for i in range(11):
    t = i / 10
    a = math.radians(-72 + 14 * t)
    d = 5.4 - 0.4 * t
    o.location = focus + Vector((d * 0.84 * math.cos(a), d * 0.84 * math.sin(a), d * 0.54))
    o.rotation_euler = (focus - o.location).to_track_quat("-Z", "Y").to_euler()
    f = 1 + t * (FRAMES - 1)
    o.keyframe_insert("location", frame=f)
    o.keyframe_insert("rotation_euler", frame=f)
