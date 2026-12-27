"""Run in background Blender. Correct a reversed patch without moving either UV set."""
import ast
from pathlib import Path
import sys

import bpy
from mathutils import Matrix
import numpy as np

sys.path.insert(0, str(Path(__file__).parent))
from facing import behind, drawn_part, patches, viewpoints  # noqa: E402

tree = ast.parse(Path(__file__).with_name("blend_to_web.py").read_text())
fn = next(n for n in tree.body if isinstance(n, ast.FunctionDef) and n.name == "turn_to_viewer")
exec(compile(ast.Module([fn], []), "turn", "exec"))
sc = bpy.context.scene
sc.camera.matrix_world = Matrix.Translation((0, 0, 4))
mats, culled, ORBIT_LIMIT = {}, set(), 15
note = print


def orbit_centre(lo, hi):
    return (lo + hi) * 0.5


mesh = bpy.data.meshes.new("two patches")
mesh.from_pydata([(x, y, 0) for x in (-2, -1, 1, 2) for y in (-1, 1)], [],
                 [(0, 1, 3, 2), (4, 6, 7, 5)])
obj = bpy.data.objects.new("panels", mesh)
sc.collection.objects.link(obj)
meshes = [obj]
for name, offset in [("wood", 0), ("nb_atlas", 0.1)]:
    layer = mesh.uv_layers.new(name=name)
    for i, corner in enumerate(mesh.loops):
        layer.uv[i].vector = (offset + corner.vertex_index / 10, 0.1 + i % 3 / 7)


def mapping():
    return {(layer.name, loop.vertex_index): tuple(layer.uv[loop.index].vector)
            for loop in mesh.loops for layer in mesh.uv_layers}


before = mapping()
assert mesh.polygons[0].normal.z < 0 < mesh.polygons[1].normal.z
turn_to_viewer(meshes)
assert all(face.normal.z > 0 for face in mesh.polygons)
assert mapping() == before
print("packed face orientation ok")
