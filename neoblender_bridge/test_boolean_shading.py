"""Run: blender -b --factory-startup --python-exit-code 1 -P neoblender_bridge/test_boolean_shading.py"""
import math
import sys
import tempfile
from pathlib import Path

import bpy
from mathutils import Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compiler import compile_scene


def turned(profile, hollow=False):
    """Revolve a radial section. Solid end caps are triangle fans."""
    n = 24
    points, faces = [], []
    for r, z in profile:
        for i in range(n):
            a = math.tau * i / n
            points.append([r * math.cos(a), r * math.sin(a), z])
    for row in range(len(profile) if hollow else len(profile) - 1):
        lo, hi = row * n, (row + 1) * n % len(points)
        for i in range(n):
            j = (i + 1) % n
            faces.extend([[lo + i, lo + j, hi + j], [lo + i, hi + j, hi + i]])
    if not hollow:
        last = len(points) - n
        for i in range(n):
            j = (i + 1) % n
            faces.extend([[len(points), j, i], [len(points) + 1, last + i, last + j]])
        # Offset the fan to avoid coincident radial edges at the drill vertices.
        points.extend([[0.017, 0.031, profile[0][1]], [0.017, 0.031, profile[-1][1]]])
    return {"positions": points, "indices": faces}


# A rounded boss with a through bore. A second drill starts clear of the part.
rim = [(1, -0.5)]
for i in range(5):
    angle = i * math.pi / 8
    rim.append((0.75 + 0.25 * math.cos(angle), 0.25 + 0.25 * math.sin(angle)))
step = {"operation": "DIFFERENCE", "tool": turned([(0.16, -1), (0.16, 1)]),
        "offsets": [[0, 0, 0], [2, 0, 0]]}
boss = turned(rim + [(0.16, 0.5), (0.16, -0.5)], hollow=True)
scene = {
    "timeline": {"start_frame": 1, "end_frame": 3},
    "objects": {"boss": {"mesh_id": "boss"}},
    "meshes": {"boss": boss},
    "editable_booleans": {"boss": {"base": turned(rim), "steps": [step]}},
}


def check_normals(obj, angle):
    me = obj.evaluated_get(bpy.context.evaluated_depsgraph_get()).data
    # Independently run Blender's static mesh rule on the current intersection.
    ref = me.copy()
    try:
        ref.shade_smooth()
        ref.set_sharp_from_angle(angle=math.radians(angle))
        ref.update()
        assert len(me.corner_normals) == len(ref.corner_normals) > 0
        for got, want in zip(me.corner_normals, ref.corner_normals):
            assert (got.vector - want.vector).length < 1e-5, (got.vector, want.vector)
    finally:
        bpy.data.meshes.remove(ref)
    return me


def check_profile(me):
    """Flat bore lips, radial wall normals and a smooth 45-degree bevel ring."""
    flat = wall = bevel = 0
    for face in me.polygons:
        for i in face.loop_indices:
            p = me.vertices[me.loops[i].vertex_index].co
            normal = me.corner_normals[i].vector
            radius = math.hypot(p.x, p.y)
            if abs(radius - 0.16) < 1e-5:
                if abs(face.normal.z) > 0.99:
                    assert normal.dot(face.normal) > 0.99999
                    flat += 1
                else:
                    assert normal.dot(Vector((-p.x, -p.y, 0)).normalized()) > 0.9999
                    wall += 1
            if abs(p.z - rim[3][1]) < 1e-5 and radius > 0.9:
                assert abs(normal.z - math.sqrt(0.5)) < 0.01
                bevel += 1
    assert min(flat, wall, bevel) > 0, (flat, wall, bevel)


with tempfile.TemporaryDirectory() as tmp:
    path = str(Path(tmp) / "boss.blend")
    stats = compile_scene(scene, out_blend=path)
    assert stats["editable_booleans"] == {"boss": 2}, stats
    obj = bpy.data.objects["boss"]
    drill = obj.modifiers[1].object
    drill.keyframe_insert(data_path="location", frame=1)
    drill.location.x = 0.5
    drill.keyframe_insert(data_path="location", frame=3)
    bpy.ops.wm.save_as_mainfile(filepath=path)
    bpy.ops.wm.open_mainfile(filepath=path)
    obj = bpy.data.objects["boss"]
    for t in (1, 2.25, 3, 1.5):
        bpy.context.scene.frame_set(int(t), subframe=t % 1)
        me = check_normals(obj, 35)
        if t == 1:
            initial = len(me.vertices)
        elif t == 3:
            assert len(me.vertices) > initial  # a second through hole, after reloading
            check_profile(me)
        elif t == 2.25:
            assert initial < len(me.vertices)  # animated drill crosses the outer wall
        else:
            assert len(me.vertices) == initial  # rewind to the original hole
    assert [m.type for m in obj.modifiers] == ["BOOLEAN", "BOOLEAN", "NODES"]

    # A tighter angle makes the same 15-degree cylinder facets intentionally sharp.
    boss["smooth_angle_deg"] = 10
    stats = compile_scene(scene, out_blend=path)
    assert stats["editable_booleans"] == {"boss": 2}, stats
    check_normals(bpy.data.objects["boss"], 10)

    for angle in (0, 180):
        boss["smooth_angle_deg"] = angle
        stats = compile_scene(scene, out_blend=path)
        obj = bpy.data.objects["boss"]
        assert [m.type for m in obj.modifiers] == ["BOOLEAN", "BOOLEAN"], stats
        me = obj.evaluated_get(bpy.context.evaluated_depsgraph_get()).data
        assert all(f.use_smooth == (angle > 0) for f in me.polygons)
        assert not any(e.use_edge_sharp for e in me.edges)
print("Live Boolean shading regression passed")
