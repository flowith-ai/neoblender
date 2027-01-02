"""A moving emitter and camera, a fixed receiver and a returning transform."""
import sys
from pathlib import Path

import bpy

folder = Path(sys.argv[-1])
scene = bpy.context.scene
scene.render.engine = "CYCLES"
scene.render.resolution_x, scene.render.resolution_y = 160, 96
scene.render.resolution_percentage = 75
scene.frame_start, scene.frame_end, scene.frame_step = 2, 6, 2
scene.render.fps, scene.render.fps_base = 30, 1.001
scene.cycles.use_denoising = False
cube = bpy.data.objects["Cube"]
light = bpy.data.objects["Light"]
bpy.ops.mesh.primitive_plane_add(size=12, location=(0, 0, -1))
for frame, x in [(2, 0.0), (4, 2.0), (6, 0.0)]:
    cube.location.x = x
    cube.keyframe_insert("location", frame=frame)
    light.data.energy = 900 + x * 300
    light.data.keyframe_insert("energy", frame=frame)
    scene.camera.data.lens = 40 + x * 3
    scene.camera.data.keyframe_insert("lens", frame=frame)
scene.frame_set(4)
bpy.ops.wm.save_as_mainfile(filepath=str(folder / "animation.blend"))
scene.render.use_motion_blur = True
scene.render.motion_blur_shutter = 0.7
bpy.ops.wm.save_as_mainfile(filepath=str(folder / "exposure.blend"))
# More than one curve acceleration-structure slice. A stationary
# emitter must keep every slice while the camera moves.
scene.render.use_motion_blur = False
bpy.ops.object.particle_system_add()
settings = bpy.context.object.particle_systems[-1].settings
settings.type = "HAIR"
settings.render_type = "PATH"
settings.count = 9000
settings.hair_length = 0.5
settings.render_step = 3
settings.radius_scale = 0.012
bpy.ops.wm.save_as_mainfile(filepath=str(folder / "strands.blend"))
