import bpy, bmesh, math
from mathutils import Vector

scene = bpy.context.scene


def brass(name, color, rough):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nt = m.node_tree
    b = nt.nodes["Principled BSDF"]
    b.inputs["Base Color"].default_value = (*color, 1)
    b.inputs["Metallic"].default_value = 1
    b.inputs["Roughness"].default_value = rough
    noise = nt.nodes.new("ShaderNodeTexNoise")
    noise.inputs["Scale"].default_value = 30
    bump = nt.nodes.new("ShaderNodeBump")
    bump.inputs["Strength"].default_value = 0.05
    nt.links.new(noise.outputs["Fac"], bump.inputs["Height"])
    nt.links.new(bump.outputs["Normal"], b.inputs["Normal"])
    return m


MODULE = 0.1  # pitch diameter / teeth


def outline(teeth):
    pitch = MODULE * teeth / 2
    tip, root = pitch + MODULE * 0.95, pitch - MODULE * 1.15
    points = []
    step = 2 * math.pi / teeth
    for t in range(teeth):
        a = t * step
        for off, r in ((-0.30, root), (-0.23, pitch), (-0.12, tip), (0.12, tip), (0.23, pitch), (0.30, root)):
            points.append((r * math.cos(a + off * step), r * math.sin(a + off * step)))
    return points, root


def gear(name, teeth, thick, spokes, mat):
    curve = bpy.data.curves.new(name, "CURVE")
    curve.dimensions = "2D"
    curve.fill_mode = "BOTH"
    curve.extrude = thick / 2
    curve.bevel_depth = 0.008
    curve.bevel_resolution = 2

    def ring(points):
        s = curve.splines.new("POLY")
        s.points.add(len(points) - 1)
        for p, (x, y) in zip(s.points, points):
            p.co = (x, y, 0, 1)
        s.use_cyclic_u = True

    outer, root = outline(teeth)
    ring(outer)
    hub, rim = root * 0.28, root * 0.80
    ring([(0.06 * math.cos(a * math.pi / 24), 0.06 * math.sin(a * math.pi / 24)) for a in range(48)])
    gap = 0.09
    for s in range(spokes):
        a0, a1 = 2 * math.pi * s / spokes, 2 * math.pi * (s + 1) / spokes
        o0, o1 = a0 + gap / rim, a1 - gap / rim
        i0, i1 = a0 + gap / hub, a1 - gap / hub
        pts = [(rim * math.cos(o0 + (o1 - o0) * k / 24), rim * math.sin(o0 + (o1 - o0) * k / 24)) for k in range(25)]
        if i1 > i0:
            pts += [(hub * math.cos(i1 + (i0 - i1) * k / 12), hub * math.sin(i1 + (i0 - i1) * k / 12)) for k in range(13)]
        else:
            m = (a0 + a1) / 2
            pts.append((hub * 1.3 * math.cos(m), hub * 1.3 * math.sin(m)))
        ring(pts)
    curve.materials.append(mat)
    o = bpy.data.objects.new(name, curve)
    scene.collection.objects.link(o)
    return o


def cylinder(name, r, h, loc, mat, seg=48):
    bm = bmesh.new()
    bmesh.ops.create_cone(bm, cap_ends=True, segments=seg, radius1=r, radius2=r, depth=h)
    me = bpy.data.meshes.new(name)
    bm.to_mesh(me)
    me.materials.append(mat)
    o = bpy.data.objects.new(name, me)
    o.location = loc
    mod = o.modifiers.new("bevel", "BEVEL")
    mod.width = min(r, h) * 0.12
    mod.segments = 3
    scene.collection.objects.link(o)
    return o


gold = brass("brass", (0.80, 0.52, 0.20), 0.25)
pale = brass("pale brass", (0.88, 0.66, 0.32), 0.2)
steel = brass("steel", (0.55, 0.56, 0.58), 0.18)
dark = brass("plate", (0.10, 0.075, 0.05), 0.45)

teeth = (24, 16, 32)
a = gear("large", teeth[0], 0.14, 5, gold)
b = gear("small", teeth[1], 0.18, 4, pale)
c = gear("far", teeth[2], 0.12, 6, gold)
r = [MODULE * t / 2 for t in teeth]
a.location = (0, 0, 0)
ang_ab = math.radians(20)
b.location = ((r[0] + r[1]) * math.cos(ang_ab), (r[0] + r[1]) * math.sin(ang_ab), 0)
ang_bc = math.radians(75)
c.location = b.location + Vector(((r[1] + r[2]) * math.cos(ang_bc), (r[1] + r[2]) * math.sin(ang_bc), 0))


def mesh_phase(phase_a, ta, tb, angle):
    # the driven gear has a gap where the driver has a tooth on the line of centres
    return angle + math.pi + math.pi / tb - (phase_a - angle) * -1 * 0 + (angle - phase_a) * ta / tb


pa = 0.0
turn = math.radians(75)
pb = mesh_phase(pa, teeth[0], teeth[1], ang_ab)
pc = mesh_phase(pb, teeth[1], teeth[2], ang_bc)
for o, p, d in ((a, pa, turn), (b, pb, -turn * teeth[0] / teeth[1]), (c, pc, turn * teeth[0] / teeth[2])):
    o.rotation_euler.z = p
    o.keyframe_insert("rotation_euler", frame=1)
    o.rotation_euler.z = p + d
    o.keyframe_insert("rotation_euler", frame=FRAMES)
for o in (a, b, c):
    cylinder(o.name + " axle", 0.058, 0.5, o.location + Vector((0, 0, 0)), steel)
    cylinder(o.name + " cap", 0.13, 0.08, o.location + Vector((0, 0, 0.13)), steel)

bm = bmesh.new()
bmesh.ops.create_grid(bm, x_segments=1, y_segments=1, size=12)
me = bpy.data.meshes.new("plate")
bm.to_mesh(me)
me.materials.append(dark)
plate = bpy.data.objects.new("plate", me)
plate.location.z = -0.28
scene.collection.objects.link(plate)

world = bpy.data.worlds.new("world")
world.use_nodes = True
world.node_tree.nodes["Background"].inputs["Color"].default_value = (0.09, 0.06, 0.04, 1)
scene.world = world


def area(loc, target, size, power, color):
    d = bpy.data.lights.new("area", "AREA")
    d.size, d.energy, d.color = size, power, color
    o = bpy.data.objects.new("area", d)
    o.location = loc
    o.rotation_euler = (Vector(target) - Vector(loc)).to_track_quat("-Z", "Y").to_euler()
    scene.collection.objects.link(o)


area((-3, 2, 3), (0.5, 0.5, 0), 1.6, 220, (1, 0.78, 0.5))
area((4, 5, 2.5), (1, 1, 0), 2.5, 260, (1, 0.6, 0.3))
area((1, -4, 3), (1, 0, 0), 1.0, 60, (0.8, 0.9, 1))

cam = bpy.data.cameras.new("camera")
cam.lens = 60
o = bpy.data.objects.new("camera", cam)
o.location = (0.2, -3.2, 2.2)
target = Vector((0.9, 0.55, 0))
o.rotation_euler = (target - o.location).to_track_quat("-Z", "Y").to_euler()
scene.collection.objects.link(o)
cam.dof.use_dof = True
cam.dof.focus_distance = (Vector((0.5, -0.2, 0)) - o.location).length
cam.dof.aperture_fstop = 0.35
scene.camera = o
