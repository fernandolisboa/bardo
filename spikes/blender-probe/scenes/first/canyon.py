import bpy, json, math
from mathutils import Vector

scene = bpy.context.scene
facts = json.load(open(ASSETS + "/canyon.json"))
image = bpy.data.images.load(ASSETS + "/canyon.png")
image.colorspace_settings.name = "Non-Color"
W, H = image.size
px = list(image.pixels)
channels = image.channels
KM = facts["width_m"] / 1000
KN = facts["height_m"] / 1000
low, span = facts["black_m"], facts["white_m"] - facts["black_m"]
EXAG = 1.5


def height(col, row):
    """Metres; row 0 is the south edge."""
    return low + span * px[(row * W + col) * channels]


STEP = 1
cols, rows = W // STEP, H // STEP
verts = []
for r in range(rows):
    for c in range(cols):
        verts.append((c / (cols - 1) * KM, r / (rows - 1) * KN, height(c * STEP, r * STEP) / 1000 * EXAG))
faces = [(r * cols + c, r * cols + c + 1, (r + 1) * cols + c + 1, (r + 1) * cols + c) for r in range(rows - 1) for c in range(cols - 1)]
me = bpy.data.meshes.new("canyon")
me.from_pydata(verts, [], faces)
for p in me.polygons:
    p.use_smooth = True
land = bpy.data.objects.new("canyon", me)
scene.collection.objects.link(land)

m = bpy.data.materials.new("rock")
m.use_nodes = True
nt = m.node_tree
b = nt.nodes["Principled BSDF"]
b.inputs["Roughness"].default_value = 0.95
geo = nt.nodes.new("ShaderNodeNewGeometry")
sep = nt.nodes.new("ShaderNodeSeparateXYZ")
nt.links.new(geo.outputs["Position"], sep.inputs["Vector"])
wobble = nt.nodes.new("ShaderNodeTexNoise")
wobble.inputs["Scale"].default_value = 1.5
wobble.inputs["Detail"].default_value = 8
add = nt.nodes.new("ShaderNodeMath")
add.operation = "MULTIPLY_ADD"
nt.links.new(geo.outputs["Position"], wobble.inputs["Vector"])
nt.links.new(wobble.outputs["Fac"], add.inputs[0])
add.inputs[1].default_value = 0.12
nt.links.new(sep.outputs["Z"], add.inputs[2])
span_n = nt.nodes.new("ShaderNodeMapRange")
span_n.inputs["From Min"].default_value = low / 1000 * EXAG
span_n.inputs["From Max"].default_value = facts["white_m"] / 1000 * EXAG
nt.links.new(add.outputs[0], span_n.inputs["Value"])
ramp = nt.nodes.new("ShaderNodeValToRGB")
nt.links.new(span_n.outputs["Result"], ramp.inputs["Fac"])
cr = ramp.color_ramp
cr.elements[0].color = (0.09, 0.05, 0.035, 1)
cr.elements[1].color = (0.13, 0.15, 0.07, 1)
for pos, col in (
    (0.10, (0.20, 0.09, 0.05, 1)), (0.22, (0.36, 0.20, 0.11, 1)), (0.32, (0.42, 0.14, 0.06, 1)),
    (0.45, (0.55, 0.22, 0.09, 1)), (0.55, (0.40, 0.13, 0.06, 1)), (0.66, (0.66, 0.46, 0.28, 1)),
    (0.74, (0.50, 0.33, 0.19, 1)), (0.82, (0.22, 0.20, 0.10, 1)),
):
    cr.elements.new(pos).color = col
nt.links.new(ramp.outputs["Color"], b.inputs["Base Color"])
me.materials.append(m)

# The river: the lowest cell of each column band, smoothed, west to east.
path = []
for k in range(0, 24):
    c0, c1 = int(k / 24 * (W - 1)), int((k + 1) / 24 * (W - 1))
    best = min(((height(c, r), c, r) for c in range(c0, c1, 4) for r in range(0, H, 4)))
    path.append(Vector((best[1] / (W - 1) * KM, best[2] / (H - 1) * KN, best[0] / 1000 * EXAG)))
for _ in range(3):
    path = [path[0]] + [(path[i - 1] + path[i] * 2 + path[i + 1]) / 4 for i in range(1, len(path) - 1)] + [path[-1]]


def along(t):
    x = t * (len(path) - 1)
    i = min(int(x), len(path) - 2)
    return path[i].lerp(path[i + 1], x - i)


world = bpy.data.worlds.new("world")
world.use_nodes = True
wt = world.node_tree
coord = wt.nodes.new("ShaderNodeTexCoord")
ws = wt.nodes.new("ShaderNodeSeparateXYZ")
sky = wt.nodes.new("ShaderNodeValToRGB")
wt.links.new(coord.outputs["Generated"], ws.inputs["Vector"])
wt.links.new(ws.outputs["Z"], sky.inputs["Fac"])
sky.color_ramp.elements[0].color = (1.0, 0.50, 0.22, 1)
sky.color_ramp.elements[1].color = (0.12, 0.22, 0.45, 1)
sky.color_ramp.elements[1].position = 0.6
sky.color_ramp.elements.new(0.12).color = (0.85, 0.48, 0.34, 1)
wt.links.new(sky.outputs["Color"], wt.nodes["Background"].inputs["Color"])
wt.nodes["Background"].inputs["Strength"].default_value = 0.5
scene.world = world

sun = bpy.data.lights.new("sun", "SUN")
sun.energy, sun.color, sun.angle = 5, (1, 0.62, 0.35), math.radians(0.6)
so = bpy.data.objects.new("sun", sun)
so.rotation_euler = Vector((0.55, 0.75, -0.32)).to_track_quat("-Z", "Y").to_euler()
scene.collection.objects.link(so)

cam = bpy.data.cameras.new("camera")
cam.lens = 26
cam.clip_start, cam.clip_end = 0.01, 200
o = bpy.data.objects.new("camera", cam)
scene.collection.objects.link(o)
scene.camera = o
for i in range(31):
    t = i / 30
    here = along(0.08 + 0.30 * t)
    ahead = along(0.08 + 0.30 * t + 0.28)
    o.location = here + Vector((0, 0, 3.4))
    target = ahead + Vector((0, 0, 0.6))
    o.rotation_euler = (target - o.location).to_track_quat("-Z", "Y").to_euler()
    f = 1 + t * (FRAMES - 1)
    o.keyframe_insert("location", frame=f)
    o.keyframe_insert("rotation_euler", frame=f)
