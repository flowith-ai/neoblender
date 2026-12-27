"""blender -b --factory-startup --python-exit-code 1 -P interop/web/test_area_light.py"""
import ast
import math
from pathlib import Path

import bpy
from mathutils import Matrix, Vector

# Avoid the module's top-level scene conversion.
tree = ast.parse(Path(__file__).with_name("blend_to_web.py").read_text())
fn = next(n for n in tree.body if isinstance(n, ast.FunctionDef) and n.name == "area_record")
env = {"Vector": Vector}
exec(compile(ast.Module([fn], []), "area_light", "exec"), env)
lamp = bpy.data.lights.new("Rect", "AREA")
lamp.shape = "RECTANGLE"
lamp.size, lamp.size_y = 0.75, 8
angle = math.radians(35)
matrix = Matrix.Rotation(angle, 4, "Z") @ Matrix.Diagonal((2, 0.5, 1, 1))
pos, target = [0, 0, 1], [0, 0, 0]
lamp.use_shadow = True
kind = env["area_record"](lamp, matrix, pos, target)
assert (Vector(kind.pop("up")) - Vector((-math.sin(angle), math.cos(angle), 0))).length < 1e-6
assert all(math.isclose(a, b, rel_tol=1e-6) for a, b in zip(kind["size"], (1.5, 4)))
lamp.use_shadow = False
assert env["area_record"](lamp, matrix, pos, target) == kind
print("area light ok")
