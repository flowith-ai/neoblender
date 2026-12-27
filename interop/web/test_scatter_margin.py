"""Exercise the coloured diffuse bake's margin policy with actual Blender meshes."""
import ast
from pathlib import Path

import bpy
import numpy as np

tree = ast.parse(Path(__file__).with_name("blend_to_web.py").read_text())
fn = next(n for n in tree.body if isinstance(n, ast.FunctionDef) and n.name == "scattered_margin")
exec(compile(ast.Module([fn], []), "margin", "exec"))
obj = bpy.context.active_object
mesh = obj.data
mesh.materials.clear()
skin = bpy.data.materials.new("Skin")
mesh.materials.append(skin)
names = {skin.name}
for face in mesh.polygons:
    face.use_smooth = True

assert scattered_margin([obj], set()) == "EXTEND"
assert scattered_margin([obj], names) == "ADJACENT_FACES"
mesh.polygons[0].use_smooth = False
assert scattered_margin([obj], names) == "EXTEND"
mesh.polygons[0].use_smooth = True
mesh.edges[0].use_edge_sharp = True
assert scattered_margin([obj], names) == "EXTEND"
mesh.edges[0].use_edge_sharp = False
other = obj.copy()
other.data = mesh.copy()
other.data.materials.clear()
other.data.materials.append(bpy.data.materials.new("Paint"))
other.data.polygons[0].use_smooth = False
assert scattered_margin([obj, other], names) == "ADJACENT_FACES"
other.data.materials.append(skin)
assert scattered_margin([obj, other], names) == "EXTEND"
print("scatter margin ok")
