"""Delta transport through two flat panes, viewed at normal incidence."""

import sys
from pathlib import Path

import bpy

bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.engine = "CYCLES"
scene.render.resolution_x = 80
scene.render.resolution_y = 40
scene.render.resolution_percentage = 100
scene.view_settings.view_transform = "Standard"
bpy.ops.object.camera_add(location=(0, 0, 5))
scene.camera = bpy.context.object
scene.camera.data.type = "ORTHO"
scene.camera.data.ortho_scale = 4
scene.world = bpy.data.worlds.new("Reflection")
scene.world.use_nodes = True
scene.world.node_tree.nodes["Background"].inputs["Color"].default_value = (0, 0, 1, 1)


def sheet(name, x, z, size):
    bpy.ops.mesh.primitive_plane_add(size=size, location=(x, 0, z))
    material = bpy.data.materials.new(name)
    material.use_nodes = True
    bpy.context.object.data.materials.append(material)
    tree = material.node_tree
    tree.nodes.clear()
    return tree, tree.nodes.new("ShaderNodeOutputMaterial").inputs["Surface"]


tree, output = sheet("Transmission", 0, 0, 8)
red = tree.nodes.new("ShaderNodeEmission")
red.inputs["Color"].default_value = (1, 0, 0, 1)
tree.links.new(red.outputs[0], output)
for x, ior in ((-1, 1.0), (1, 1.5)):
    tree, output = sheet("Pane", x, 1, 1.9)
    glass = tree.nodes.new("ShaderNodeBsdfGlass")
    glass.inputs["Color"].default_value = (1, 1, 1, 1)
    glass.inputs["IOR"].default_value = ior
    glass.inputs["Roughness"].default_value = 0
    if ior == 1:
        tree.links.new(glass.outputs[0], output)
    else:
        clear = tree.nodes.new("ShaderNodeBsdfTransparent")
        mix = tree.nodes.new("ShaderNodeMixShader")
        mix.inputs[0].default_value = 0.5
        tree.links.new(clear.outputs[0], mix.inputs[1])
        tree.links.new(glass.outputs[0], mix.inputs[2])
        tree.links.new(mix.outputs[0], output)

bpy.ops.wm.save_as_mainfile(filepath=str(Path(sys.argv[-1]) / "glass.blend"))
