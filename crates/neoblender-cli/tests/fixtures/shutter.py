"""One exposure tests camera-only, object and matched motion on a rolled orthographic camera."""

import math
import sys
from pathlib import Path

import bpy

bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.engine = "BLENDER_EEVEE"
scene.render.resolution_x, scene.render.resolution_y = 192, 144
scene.render.resolution_percentage = 100
scene.render.use_motion_blur = True
scene.render.motion_blur_shutter = 1
scene.render.motion_blur_position = "CENTER"
scene.view_settings.view_transform = "Standard"
scene.cycles.use_denoising = False
scene.cycles.film_exposure = 2.0
scene.world = bpy.data.worlds.new("Split")
scene.world.use_nodes = True
world = scene.world.node_tree
mix = world.nodes.new("ShaderNodeMixShader")
world.links.new(world.nodes.new("ShaderNodeLightPath").outputs["Is Camera Ray"], mix.inputs[0])
for i, color in enumerate([(0, 1, 0, 1), (0.125, 0, 0, 1)]):
    bg = world.nodes.new("ShaderNodeBackground")
    bg.inputs[0].default_value = color
    world.links.new(bg.outputs[0], mix.inputs[i + 1])
world.links.new(mix.outputs[0], world.get_output_node("CYCLES").inputs["Surface"])


def move(obj, velocity):
    for t in (-1, 1):
        obj.location.y = velocity * t
        obj.keyframe_insert("location", frame=7 + t)


bpy.ops.object.camera_add(location=(0, 0, 9), rotation=(0, 0, math.pi / 2))
scene.camera = camera = bpy.context.object
camera.data.type = "ORTHO"
camera.data.ortho_scale = 8
camera.data.shift_x = 0.0625
move(camera, 1)
for i, velocity in enumerate((0, 1, 2)):
    # Three rows at different depths should have the same magnification.
    bpy.ops.mesh.primitive_plane_add(size=0.45, location=((i - 1) * 1.5, 0, i * 2))
    obj = bpy.context.object
    mat = bpy.data.materials.new("Marker")
    mat.use_nodes = True
    tree = mat.node_tree
    emit = tree.nodes.new("ShaderNodeEmission")
    emit.inputs[0].default_value = (0, 0, 1, 1)
    tree.links.new(emit.outputs[0], tree.get_output_node("CYCLES").inputs[0])
    obj.data.materials.append(mat)
    move(obj, velocity)
bpy.ops.mesh.primitive_plane_add(size=1, location=(0, -2.5, 0))
mat = bpy.data.materials.new("Diffuse receiver")
mat.use_nodes = True
tree = mat.node_tree
tree.links.new(tree.nodes.new("ShaderNodeBsdfDiffuse").outputs[0], tree.get_output_node("CYCLES").inputs[0])
bpy.context.object.data.materials.append(mat)
scene.frame_set(7)
bpy.ops.wm.save_as_mainfile(filepath=str(Path(sys.argv[-1]) / "shutter.blend"))
