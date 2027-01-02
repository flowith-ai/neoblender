"""A linked emitter with an unpacked, library-relative image."""

from pathlib import Path
import sys

import bpy


folder = Path(sys.argv[-1]).resolve()
assets = folder / "assets"
assets.mkdir()
bpy.ops.wm.read_factory_settings(use_empty=True)
for name, color in (("color", (1, 0, 0)), ("changed", (0, 1, 0))):
    image = bpy.data.images.new(name, width=4, height=4)
    image.pixels[:] = (*color, 1) * 16
    image.filepath_raw = str(assets / (name + ".png"))
    image.file_format = "PNG"
    image.save()
    bpy.data.images.remove(image)

bpy.ops.mesh.primitive_plane_add(size=1)
plane = bpy.context.object
mat = bpy.data.materials.new("Paint")
mat.use_nodes = True
tree = mat.node_tree
tree.nodes.clear()
tex = tree.nodes.new("ShaderNodeTexImage")
tex.image = bpy.data.images.load(str(assets / "color.png"))
emit = tree.nodes.new("ShaderNodeEmission")
tree.links.new(tex.outputs[0], emit.inputs[0])
tree.links.new(emit.outputs[0], tree.nodes.new("ShaderNodeOutputMaterial").inputs[0])
plane.data.materials.append(mat)
for name, scale in (("mesh", 1.0), ("larger", 1.8)):
    plane.scale = (scale, scale, scale)
    bpy.data.libraries.write(str(assets / (name + ".blend")), {plane}, path_remap="RELATIVE_ALL")

bpy.ops.wm.read_factory_settings(use_empty=True)
with bpy.data.libraries.load(str(assets / "mesh.blend"), link=True) as (source, dest):
    dest.objects = list(source.objects)
scene = bpy.context.scene
scene.collection.objects.link(dest.objects[0])
bpy.ops.object.camera_add(location=(0, 0, 4))
scene.camera = bpy.context.object
scene.render.engine = "CYCLES"
scene.cycles.use_denoising = False
scene.render.resolution_x = scene.render.resolution_y = 64
scene.render.resolution_percentage = 100
bpy.ops.wm.save_as_mainfile(filepath=str(folder / "scene.blend"))
