"""Small asymmetric camera fixture. No renderer or reference image is used to build it."""

import math
import sys
from pathlib import Path

import bpy

folder = Path(sys.argv[-1])
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.resolution_x = 256
scene.render.resolution_y = 192
scene.render.resolution_percentage = 100
scene.view_settings.view_transform = "Standard"
scene.view_layers[0].name = "Markers"
scene.frame_set(7)
scene.cycles.use_denoising = True
scene.view_layers[0].cycles.use_denoising = True
bpy.ops.object.camera_add(location=(0, 0, 8), rotation=(0, 0, math.radians(30)))
scene.camera = bpy.context.object
scene.camera.data.lens = 36
scene.camera.data.sensor_width = 36


def square(name, color):
    bpy.ops.mesh.primitive_plane_add(size=0.7)
    obj = bpy.context.object
    obj.name = name
    material = bpy.data.materials.new(name + " material")
    material.use_nodes = True
    tree = material.node_tree
    emit = tree.nodes.new("ShaderNodeEmission")
    emit.inputs["Color"].default_value = (*color, 1)
    tree.links.new(emit.outputs[0], tree.get_output_node("CYCLES").inputs["Surface"])
    obj.data.materials.append(material)
    return obj


red = square("Red key", (1, 0, 0))
red.shape_key_add(name="Basis")
key = red.shape_key_add(name="Offset")
for vertex in key.data:
    vertex.co.x += 1.5
key.value = 1.0

green = square("Green nodes", (0, 1, 0))
tree = bpy.data.node_groups.new("Shift", "GeometryNodeTree")
for side in ("INPUT", "OUTPUT"):
    tree.interface.new_socket(name="Geometry", in_out=side, socket_type="NodeSocketGeometry")
move = tree.nodes.new("GeometryNodeTransform")
move.inputs["Translation"].default_value = (-1.5, 0, 0)
tree.links.new(tree.nodes.new("NodeGroupInput").outputs[0], move.inputs["Geometry"])
tree.links.new(move.outputs["Geometry"], tree.nodes.new("NodeGroupOutput").inputs[0])
green.modifiers.new("Translate", "NODES").node_group = tree
# This sampling guide should contribute no visible emission.
bpy.ops.object.light_add(type="AREA", location=(0, 0, 4))
portal = bpy.context.object
portal.name = "Window guide"
portal.data.cycles.is_portal = True
portal.data.energy = 100000
bpy.ops.wm.save_as_mainfile(filepath=str(folder / "rolled camera.blend"))

# Off-center render border. Keep the red marker and reject the green one.
scene.render.use_border = scene.render.use_crop_to_border = True
scene.render.border_min_x, scene.render.border_max_x = 0.5, 0.875
scene.render.border_min_y, scene.render.border_max_y = 0.125, 0.625
bpy.ops.wm.save_as_mainfile(filepath=str(folder / "crop.blend"))
scene.render.use_border = scene.render.use_crop_to_border = False

# The compositor should invert the native red and green markers. A
# disconnected pass must not block Combined.
scene.render.engine = "CYCLES"
scene.render.use_compositing = True
tree = bpy.data.node_groups.new("Project grade", "CompositorNodeTree")
scene.compositing_node_group = tree
tree.interface.new_socket(name="Image", in_out="OUTPUT", socket_type="NodeSocketColor")
output = tree.nodes.new("NodeGroupOutput")
rl = tree.nodes.new("CompositorNodeRLayers")
rl.layer = "Markers"
negative = tree.nodes.new("CompositorNodeInvert")
tree.links.new(rl.outputs["Image"], negative.inputs["Color"])
tree.links.new(negative.outputs[0], output.inputs[0])
tree.links.new(rl.outputs["Alpha"], tree.nodes.new("NodeReroute").inputs[0])
bpy.ops.wm.save_as_mainfile(filepath=str(folder / "graded.blend"))
tree.links.new(rl.outputs["Alpha"], negative.inputs["Fac"])
bpy.ops.wm.save_as_mainfile(filepath=str(folder / "extra-pass.blend"))
scene.view_layers[0].use_pass_vector = True
tree.links.new(rl.outputs["Vector"], negative.inputs["Fac"])
bpy.ops.wm.save_as_mainfile(filepath=str(folder / "vector-pass.blend"))

# A material mask in one layer gates the inversion of a second layer
# where both objects have the same material. No wire carries the mask.
scene.view_layers[0].use_pass_cryptomatte_material = True
selector = tree.nodes.new("CompositorNodeCryptomatteV2")
selector.layer_name = "Markers.CryptoMaterial"
selector.matte_id = green.data.materials[0].name
tree.links.new(selector.outputs["Matte"], negative.inputs["Fac"])
secondary = scene.view_layers.new("Paint")
secondary.material_override = green.data.materials[0]
other = tree.nodes.new("CompositorNodeRLayers")
other.layer = secondary.name
tree.links.new(other.outputs["Image"], negative.inputs["Color"])
bpy.ops.wm.save_as_mainfile(filepath=str(folder / "layers.blend"))
scene.view_layers.remove(secondary)

# Check three camera passes simultaneously. Background has unit mist and
# zero normal. Both front-facing markers are about halfway into the mist.
scene.world = bpy.data.worlds.new("Fog")
scene.world.mist_settings.start = 0
scene.world.mist_settings.depth = 16
scene.world.mist_settings.falloff = "LINEAR"
layer = scene.view_layers[0]
layer.use_pass_z = layer.use_pass_normal = layer.use_pass_mist = True
channels = tree.nodes.new("CompositorNodeCombineColor")
for i, pin in enumerate(("Depth", "Mist", "Normal")):
    tree.links.new(rl.outputs[pin], channels.inputs[i])
tree.links.new(channels.outputs[0], output.inputs[0])
bpy.ops.wm.save_as_mainfile(filepath=str(folder / "channels.blend"))
scene.world = None
scene.render.use_compositing = False

# A fixed repeat is evaluated in the native material
# program, including the implicit Vector -> Emission conversion.
nodes = green.data.materials[0].node_tree
end = nodes.nodes.new("GeometryNodeRepeatOutput")
start = nodes.nodes.new("GeometryNodeRepeatInput")
start.pair_with_output(end)
end.repeat_items.new("FLOAT", "Intensity")
start.inputs["Iterations"].default_value = 3
start.inputs["Intensity"].default_value = 0.0
add = nodes.nodes.new("ShaderNodeMath")
add.operation = "ADD"
add.inputs[1].default_value = 0.25
nodes.links.new(start.outputs["Intensity"], add.inputs[0])
nodes.links.new(add.outputs[0], end.inputs["Intensity"])
combine = nodes.nodes.new("ShaderNodeCombineXYZ")
nodes.links.new(end.outputs["Intensity"], combine.inputs["Y"])
material_output = nodes.get_output_node("CYCLES")
nodes.links.new(combine.outputs[0], material_output.inputs["Surface"])
# The second marker punches out alpha even with a solid film background.
red_tree = red.data.materials[0].node_tree
red_out = red_tree.get_output_node("CYCLES").inputs["Surface"]
saved = red_out.links[0].from_socket
red_tree.links.new(red_tree.nodes.new("ShaderNodeHoldout").outputs[0], red_out)
bpy.ops.wm.save_as_mainfile(filepath=str(folder / "repeat.blend"))
red_tree.links.new(saved, red_out)
emit = next(n for n in nodes.nodes if n.type == "EMISSION")
nodes.links.new(emit.outputs[0], material_output.inputs["Surface"])
noise = nodes.nodes.new("ShaderNodeTexNoise")
noise.name = "Hybrid field"
noise.noise_type = "HYBRID_MULTIFRACTAL"
nodes.links.new(nodes.nodes.new("ShaderNodeTexCoord").outputs["UV"], noise.inputs["Vector"])
noise.noise_dimensions = "4D"
nodes.links.new(noise.outputs["Color"], emit.inputs["Color"])
bpy.ops.wm.save_as_mainfile(filepath=str(folder / "unsupported.blend"))
red.hide_render = green.hide_render = True
scene.world = bpy.data.worlds.new("Backdrop")
scene.world.use_nodes = True
scene.world.node_tree.nodes.get("Background").inputs["Color"].default_value = (0, 0, 1, 1)
bpy.ops.wm.save_as_mainfile(filepath=str(folder / "empty.blend"))
