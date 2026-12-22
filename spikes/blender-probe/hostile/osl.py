"""A shader with code of its own, which the run that draws must refuse."""

import bpy

scene = bpy.context.scene
mesh = bpy.data.meshes.new("plane")
mesh.from_pydata([(-3, -3, 0), (3, -3, 0), (3, 3, 0), (-3, 3, 0)], [], [(0, 1, 2, 3)])
plane = bpy.data.objects.new("plane", mesh)
scene.collection.objects.link(plane)
code = bpy.data.texts.new("code.osl")
code.write("shader code(output color C = 0) { C = color(1, 0, 0); }")
paint = bpy.data.materials.new("paint")
paint.use_nodes = True
paint.node_tree.nodes.new("ShaderNodeScript").script = code
mesh.materials.append(paint)
scene.render.engine = "CYCLES"
scene.cycles.shading_system = True
scene.camera = bpy.data.objects.new("camera", bpy.data.cameras.new("camera"))
scene.camera.location.z = 8
scene.collection.objects.link(scene.camera)
