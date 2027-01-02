"""Top-down view of a receiver, a raised blocker and two holdout cutouts."""

import math
import sys
from pathlib import Path

import bpy

bpy.ops.wm.read_factory_settings(use_empty=True)
s = bpy.context.scene
s.render.engine = "CYCLES"
s.render.film_transparent = True
s.render.resolution_x = s.render.resolution_y = 128
s.render.resolution_percentage = 100
s.cycles.use_denoising = False
s.world = bpy.data.worlds.new("Black")
s.world.color = (0, 0, 0)
bpy.ops.object.camera_add(location=(0, 0, 8))
s.camera = bpy.context.object
s.camera.data.type = "ORTHO"
s.camera.data.ortho_scale = 8
bpy.ops.object.light_add(type="SUN", rotation=(0, -math.pi / 4, 0))
bpy.context.object.data.angle = 0
bpy.context.object.data.energy = 4


def plane(name, x, z, size):
    bpy.ops.mesh.primitive_plane_add(size=size, location=(x, 0, z))
    obj = bpy.context.object
    obj.name = name
    return obj


plane("Receiver", 0, 0, 12).is_shadow_catcher = True
plane("Blocker", -2, 2, 1.5)
plane("Behind", 2, 1, 2)
plane("Cut", 2, 2, 0.6).is_holdout = True
layer = bpy.data.collections.new("Mask")
s.collection.children.link(layer)
other = plane("Layer cut", 1.4, 2, 0.5)
s.collection.objects.unlink(other)
layer.objects.link(other)
bpy.context.view_layer.layer_collection.children["Mask"].holdout = True
bpy.ops.wm.save_as_mainfile(filepath=str(Path(sys.argv[-1]) / "matte.blend"))
