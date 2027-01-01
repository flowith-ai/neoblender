"""blender -b -Y --factory-startup --python-exit-code 1 -P neoblender_bridge/test_camera_roll.py"""
import sys
import tempfile
from pathlib import Path

import bpy
from mathutils import Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compiler import compile_scene


def keys(a, b):
    return [{"frame": f, "value": v, "easing": {"type": "linear"}} for f, v in ((0, a), (2, b))]


def check(camera, motion, sample, reopen=False):
    scene = {"cameras": [dict(camera, id="cam")], "timeline": {"end_frame": 2}, "animations": [
        {"target_id": "cam", "channel": {"kind": kind}, "keyframes": data} for kind, data in motion.items()
    ]}
    with tempfile.TemporaryDirectory() as folder:
        path = str(Path(folder) / "scene.blend") if reopen else None
        compile_scene(scene, path)
        if reopen:
            bpy.ops.wm.open_mainfile(filepath=path, use_scripts=False)
        for obj in bpy.data.objects:
            if obj.animation_data:
                assert all(fc.driver.is_simple_expression for fc in obj.animation_data.drivers)
        s = bpy.context.scene
        for frame in (0., .25, .75, 1., 1.05, 1.5, 2., .5):
            s.frame_set(int(frame), subframe=frame % 1)
            eye, aim, up = map(Vector, sample(frame / 2))
            forward = (aim - eye).normalized()
            projected = forward.cross(up).cross(forward).normalized()
            matrix = s.camera.evaluated_get(bpy.context.evaluated_depsgraph_get()).matrix_world
            assert (matrix.translation - eye).length < 1e-6
            assert (matrix.col[2].xyz + forward).length < 1e-5
            assert (matrix.col[1].xyz - projected).length < 1e-5, (frame, matrix, projected)
        return s.camera


O, X, Y, Z = (0., 0., 0.), (1., 0., 0.), (0., 1., 0.), (0., 0., 1.)
# Overhead roll in place with no ordinary animation. Midpoints alone cannot
# distinguish linear up interpolation from a constant-speed rotation.
check(dict(position=Z, target=O, up_keys=keys(Y, X)), {}, lambda t: (Z, O, (t, 1-t, 0)), True)
check(dict(position=Z, target=O, up=Y, up_keys=keys(X, (-1, 0, 0))), {},
      lambda t: (Z, O, Y if t == .5 else (1-2*t, 0, 0)))
orbit = {"camera_pos": keys((0, -1, 2), (0, 1, 2))}
check(dict(target=O, up=X), orbit, lambda t: ((0, 2*t-1, 2), O, X))
check(dict(target=O), orbit, lambda t: ((0, 2*t-1, 2), O, Y if abs(2*t-1) < .08 else Z))
check(dict(up_keys=keys(Z, X)), dict(orbit, camera_target=keys(O, (.00016, 0, 0))),
      lambda t: ((0, 2*t-1, 2), (.00016*t, 0, 0), (t, 0, 1-t)), True)
legacy = check(dict(position=Y, target=O), {"camera_target": keys(O, X)}, lambda t: (Y, (t, 0, 0), Z))
assert not legacy.constraints[0].use_target_z
print("Camera roll and shutter samples passed")
