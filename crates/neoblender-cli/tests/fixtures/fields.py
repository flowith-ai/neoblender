"""Non-nested absorbing slabs over a displaced white emitter."""

import sys
from pathlib import Path

import bpy

bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.engine = "CYCLES"
scene.render.resolution_x = 128
scene.render.resolution_y = 48
scene.render.resolution_percentage = 100
scene.cycles.use_denoising = False
scene.view_settings.view_transform = "Standard"
bpy.ops.object.camera_add(location=(0, 0, 8))
scene.camera = bpy.context.object
scene.camera.data.type = "ORTHO"
scene.camera.data.ortho_scale = 8


def material(name):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    bpy.context.object.data.materials.append(mat)
    graph = mat.node_tree
    graph.nodes.clear()
    return mat, graph, graph.nodes.new("ShaderNodeOutputMaterial")


bpy.ops.mesh.primitive_grid_add(x_subdivisions=8, y_subdivisions=8, size=10)
mat, tree, target = material("Emitter")
mat.displacement_method = "DISPLACEMENT"
emit = tree.nodes.new("ShaderNodeEmission")
tree.links.new(emit.outputs[0], target.inputs["Surface"])
coord = tree.nodes.new("ShaderNodeTexCoord")
noise = tree.nodes.new("ShaderNodeTexWhiteNoise")
tree.links.new(coord.outputs["Object"], noise.inputs["Vector"])
driver = tree.nodes.new("ShaderNodeDisplacement")
driver.inputs["Scale"].default_value = 0.1
tree.links.new(noise.outputs[0], driver.inputs["Height"])
tree.links.new(driver.outputs[0], target.inputs["Displacement"])

# Their ray intervals overlap for half a unit. Neither one encloses the other.
for x, z in [(-1, 3), (1, 2.5)]:
    bpy.ops.mesh.primitive_cube_add(location=(x, 0, z))
    bpy.context.object.scale = (2, 2, 0.5)
    _, tree, target = material("Slab")
    absorb = tree.nodes.new("ShaderNodeVolumeAbsorption")
    absorb.inputs["Color"].default_value = (0, 0, 0, 1)
    absorb.inputs["Density"].default_value = 1
    tree.links.new(absorb.outputs[0], target.inputs["Volume"])

bpy.ops.wm.save_as_mainfile(filepath=str(Path(sys.argv[-1]) / "fields.blend"))

# Camera-only portals jump below both slabs. Only the white one has
# unit throughput. The tinted portal must retain its transport weight.
for x, transmission in [(-1.5, 1.0), (1.5, 0.25)]:
    bpy.ops.mesh.primitive_plane_add(size=1, location=(x, 0, 6))
    _, tree, target = material("Window")
    switch = tree.nodes.new("ShaderNodeMixShader")
    path = tree.nodes.new("ShaderNodeLightPath")
    portal = tree.nodes.new("ShaderNodeBsdfRayPortal")
    portal.inputs["Color"].default_value = (transmission,) * 3 + (1,)
    destination = tree.nodes.new("ShaderNodeCombineXYZ")
    destination.inputs["Z"].default_value = 0.5
    tree.links.new(destination.outputs[0], portal.inputs["Position"])
    portal.inputs["Direction"].default_value = (0, 0, -1)
    tree.links.new(path.outputs["Is Camera Ray"], switch.inputs[0])
    tree.links.new(tree.nodes.new("ShaderNodeBsdfDiffuse").outputs[0], switch.inputs[1])
    tree.links.new(portal.outputs[0], switch.inputs[2])
    tree.links.new(switch.outputs[0], target.inputs["Surface"])

bpy.ops.wm.save_as_mainfile(filepath=str(Path(sys.argv[-1]) / "windows.blend"))
