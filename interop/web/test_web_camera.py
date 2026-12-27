"""Check the camera metadata sent to the viewer in background Blender.

blender -b --factory-startup --python-exit-code 1 -P interop/web/test_web_camera.py
"""
import ast
import math
from pathlib import Path

import bpy
from mathutils import Vector

# Running the whole module would bake the scene and replace its materials.
tree = ast.parse(Path(__file__).with_name("blend_to_web.py").read_text())
fn = next(n for n in tree.body if isinstance(n, ast.FunctionDef) and n.name == "cam_record")
sc = bpy.context.scene
env = {"math": math, "sc": sc, "Vector": Vector, "PIVOT": 0.0}
exec(compile(ast.Module([fn], []), "web_camera", "exec"), env)
cam_record = env["cam_record"]
cam = sc.camera
data = cam.data
data.dof.use_dof = True
data.dof.focus_distance = 7
data.dof.focus_object = None
for scale in (0.001, 0.01, 0.1, 1, 10):
    sc.unit_settings.scale_length = scale
    data["neoblender_aperture_scale"] = scale
    data.dof.aperture_fstop = 2.8 * scale
    for pivot in (0.0, 3.25):
        env["PIVOT"] = pivot
        record = cam_record(cam)
        assert math.isclose(record["fstop"], 2.8, rel_tol=1e-5), record
        assert record["focus"] == 7
        assert record.get("pivot", 0.0) == pivot
    # A third-party scene has a literal f-number, even in millimetres.
    del data["neoblender_aperture_scale"]
    data.dof.aperture_fstop = 4
    assert cam_record(cam)["fstop"] == 4

for invalid in (0, -2, "cm"):
    data["neoblender_aperture_scale"] = invalid
    assert cam_record(cam)["fstop"] == 4
data.dof.use_dof = False
record = cam_record(cam)
assert record["fstop"] is None and record["focus"] is None
print("web camera ok")
