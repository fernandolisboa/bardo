"""Which 3D file formats bring a model in whole? Run by Blender:

blender -b --factory-startup --offline-mode -P formats.py -- <model.glb> <folder>

The model is written by Blender in each format and read back: a best case, as
files from other programs vary more.
"""

import pathlib
import sys

import bpy
from mathutils import Vector

model, folder = sys.argv[sys.argv.index("--") + 1 :]
folder = pathlib.Path(folder)
folder.mkdir(parents=True, exist_ok=True)


def look():
    bpy.context.view_layer.update()
    meshes = [o for o in bpy.context.scene.objects if o.type == "MESH"]
    corners = [o.matrix_world @ Vector(c) for o in meshes for c in o.bound_box]
    size = [round(max(c[i] for c in corners) - min(c[i] for c in corners), 3) for i in range(3)]
    images = {
        node.image.name
        for o in meshes for slot in o.material_slots if slot.material and slot.material.node_tree
        for node in slot.material.node_tree.nodes
        if node.type == "TEX_IMAGE" and node.image and node.image.has_data | bool(node.image.pixels)
    }
    return {"meshes": len(meshes), "triangles": sum(len(o.data.loop_triangles) or len(o.data.polygons) for o in meshes),
            "materials": len({s.material.name for o in meshes for s in o.material_slots if s.material}), "pictures": len(images), "size": size}


def empty():
    bpy.ops.wm.read_factory_settings(use_empty=True)


empty()
bpy.ops.import_scene.gltf(filepath=model)
print("FORMAT original", look())
for kind, write, read in (
    ("glb", lambda p: bpy.ops.export_scene.gltf(filepath=p), lambda p: bpy.ops.import_scene.gltf(filepath=p)),
    ("fbx", lambda p: bpy.ops.export_scene.fbx(filepath=p, path_mode="COPY", embed_textures=True), lambda p: bpy.ops.wm.fbx_import(filepath=p)),
    ("obj", lambda p: bpy.ops.wm.obj_export(filepath=p, path_mode="COPY"), lambda p: bpy.ops.wm.obj_import(filepath=p)),
    ("usdz", lambda p: bpy.ops.wm.usd_export(filepath=p), lambda p: bpy.ops.wm.usd_import(filepath=p)),
    ("stl", lambda p: bpy.ops.wm.stl_export(filepath=p), lambda p: bpy.ops.wm.stl_import(filepath=p)),
    ("ply", lambda p: bpy.ops.wm.ply_export(filepath=p), lambda p: bpy.ops.wm.ply_import(filepath=p)),
):
    path = str(folder / kind / f"model.{kind}")
    pathlib.Path(path).parent.mkdir(exist_ok=True)
    try:
        empty()
        bpy.ops.import_scene.gltf(filepath=model)
        write(path)
        empty()
        read(path)
        print("FORMAT", kind, look())
    except Exception as error:
        print("FORMAT", kind, "failed:", str(error).splitlines()[0])
