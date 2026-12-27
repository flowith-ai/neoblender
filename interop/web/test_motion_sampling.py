"""Check a fast turn at its middle frame and the orbit of an offset mesh between keys."""
import json
import math
from pathlib import Path
import runpy
import struct
import sys
import tempfile

import bpy

here = Path(__file__).parent
sc = bpy.context.scene
sc.frame_start, sc.frame_end = 1, 3
obj = bpy.context.active_object


def empty(name):
    node = bpy.data.objects.new(name, None)
    sc.collection.objects.link(node)
    return node


pivot = empty("Pivot")
joint = empty("Joint")
joint.parent = pivot
empty("Unrelated")
bpy.ops.mesh.primitive_cube_add()
child = bpy.context.active_object
child.name = "Offset"
child.parent = joint
child.location.x = 4
for frame, degrees in enumerate((0, 120, 240), 1):
    for part in (obj, pivot):
        part.rotation_euler.z = math.radians(degrees)
        part.keyframe_insert(data_path="rotation_euler", frame=frame)


def read(track):
    accessor = gltf["accessors"][track]
    view = gltf["bufferViews"][accessor["bufferView"]]
    width = {"SCALAR": 1, "VEC4": 4}[accessor["type"]]
    offset = view.get("byteOffset", 0) + accessor.get("byteOffset", 0)
    stride = view.get("byteStride", 4 * width)
    return [struct.unpack_from("<" + "f" * width, blob, offset + i * stride) for i in range(accessor["count"])]


with tempfile.TemporaryDirectory() as out:
    sys.argv = ["blender", "--", "--out", out, "--anim", "--frame", "2", "--path-step", "2", "--preview", "0.5",
                "--cycles-device", "CPU", "--atlas", "64", "--probe-width", "32", "--probe-samples", "1"]
    runpy.run_path(str(here / "blend_to_web.py"), run_name="__main__")
    from glb_grid import read_glb

    info = json.loads((Path(out) / "scene.json").read_text())
    assert info["path"]["step"] == 2
    gltf, blob = read_glb(Path(out) / "scene.raw.glb")
    tracks = {(c["target"]["node"], c["target"]["path"]): anim["samplers"][c["sampler"]]
              for anim in gltf["animations"] for c in anim["channels"]}
    nodes = gltf["nodes"]
    ids = {n["name"]: i for i, n in enumerate(nodes)}
    assert "Unrelated" not in ids
    assert ids["Joint"] in nodes[ids["Pivot"]]["children"]
    assert ids["Offset"] in nodes[ids["Joint"]]["children"]
    # Between two keys a flattened translation would shrink the radius from 4 to 2.
    # A fixed local offset under the rotation follows the full arc.
    assert math.isclose(nodes[ids["Offset"]]["translation"][0], 4)
    assert not any(node in (ids["Offset"], ids["Joint"]) for node, _ in tracks)
    for name in ("Cube", "Pivot"):
        sampler = tracks[ids[name], "rotation"]
        times, rotations = read(sampler["input"]), read(sampler["output"])
        assert len(times) == len(rotations) == 3, "the camera stride must not remove the middle pose"
        assert math.isclose(times[1][0] * 2, times[0][0] + times[2][0], abs_tol=1e-6)
        # The scalar component is cos(half the angle), up to the quaternion sign.
        assert math.isclose(abs(rotations[1][3]), 0.5, abs_tol=1e-5)
    preview, _ = read_glb(Path(out) / "preview.raw.glb")
    assert {n["name"] for n in preview["nodes"]} == {"Cube", "Offset"}
print("animation sampling ok")
