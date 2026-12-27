"""Procedural and Box-projected textures and normal maps keep their place when parts are joined for the bakes, with
Vector plugged in or not:
blender -b --factory-startup --python-exit-code 1 --python interop/web/test_coord_swap.py"""
import ast
import os
import sys
import tempfile

import bpy
import numpy as np

here = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, here)
import box_projection  # noqa: E402
import object_random  # noqa: E402
from flat_styles import trees  # noqa: E402
from mathutils import Matrix  # noqa: E402
from rays import unseen  # noqa: E402

tree = ast.parse(open(os.path.join(here, "blend_to_web.py")).read())
names = {"CoordSwap", "sphere_map", "part_attrs", "bake_proxy", "coord_attrs", "unmirror"}
selected = [n for n in tree.body if getattr(n, "name", "") in names or
            isinstance(n, ast.Assign) and getattr(n.targets[0], "id", "") == "PART_ATTRS"]
exec(compile(ast.Module(selected, []), "coords", "exec"))
PART_ATTRS += box_projection.AXES  # noqa: F821
own_normals = own_tangents = True
unnamed_colors = False
tangent_name = "nb_tangent"
turned, instance_random, named_uvs = set(), {}, set()

bpy.ops.wm.read_factory_settings(use_empty=True)
sc, vl = bpy.context.scene, bpy.context.view_layer
sc.render.engine, sc.cycles.samples, sc.cycles.use_denoising = "CYCLES", 1, False
sc.cycles.pixel_filter_type, sc.cycles.filter_width = "BOX", 0.01
sc.render.resolution_x = sc.render.resolution_y = 96
sc.view_settings.view_transform, sc.render.image_settings.file_format = "Raw", "OPEN_EXR"
tmp = tempfile.TemporaryDirectory()
sc.render.filepath = os.path.join(tmp.name, "shot.exr")
sc.render.use_file_extension = True
mat = bpy.data.materials.new("m")
mat.use_nodes = True
nt = mat.node_tree
# Rounded parts, so every side of a Box projection and the blends between them are seen; none has a UV map.
parts, without_uvs = [], set()
for x, turn in ((-1.7, (0.4, 0.3, 0.5)), (1.7, (0.6, 1.5, 0.2)), (0, (2.9, -0.7, 1.9))):
    bpy.ops.mesh.primitive_uv_sphere_add(segments=48, ring_count=24, radius=1.4, location=(x, 0, 0), rotation=turn,
                                         calc_uvs=False)
    o = bpy.context.object
    bpy.ops.object.shade_smooth()
    o.data.materials.append(mat)
    parts.append(o)
    without_uvs.add(o.data.name)
# Generated has a space of its own: set by hand on one sphere and one flat part, Blender's own on another flat part.
for x in (-1.2, 1.2):
    bpy.ops.mesh.primitive_plane_add(size=1.4, location=(x, 2.3, 0), rotation=(0.2, 0.3, 0.4), calc_uvs=False)
    bpy.context.object.data.materials.append(mat)
    parts.append(bpy.context.object)
    without_uvs.add(bpy.context.object.data.name)
for o in parts[1], parts[3]:
    o.data.use_auto_texspace = False
    o.data.texspace_location, o.data.texspace_size = (0.1, 0.0, 0.2), (1.0, 2.0, 0.5)
# Exercise the production join. It retains the transform of the rotated first part.
vl.update()
for o in parts:
    o.data.uv_layers.new(name="UVMap")
    o.data.uv_layers.new(name="nb_atlas")
    o.data.uv_layers["UVMap"].active_render = True
proxy, done = bake_proxy(parts)  # noqa: F821
assert not np.allclose(np.array(proxy.matrix_world.to_3x3()), np.eye(3))
for o in parts:
    for u in ("nb_atlas", "UVMap"):
        o.data.uv_layers.remove(o.data.uv_layers[u])
picture = bpy.data.images.new("picture", 64, 64, alpha=True, float_buffer=True)
v, u = np.mgrid[0:64, 0:64] / 64
picture.pixels.foreach_set(np.stack([u, v, (u * 8 % 1 > 0.5) * 1.0, 0.3 + 0.7 * v], -1).astype(np.float32).ravel())
cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
cam.location, sc.camera = (0, 0, 9), cam
sc.collection.objects.link(cam)


def shot(joined):
    proxy.hide_render = not joined
    for o in parts:
        o.hide_render = joined
    bpy.ops.render.render(write_still=True)
    img = bpy.data.images.load(sc.render.filepath)
    a = np.array(img.pixels[:])
    bpy.data.images.remove(img)
    return a


def check(what, limit=2e-3, rows=96):
    """`rows`: how much of the picture counts, from the bottom; the flat parts are at the top."""
    apart, before = shot(False), (len(nt.links), len(nt.nodes))
    undo = coord_attrs(parts)  # noqa: F821
    swap = CoordSwap([mat])  # noqa: F821
    try:
        joined, alone = shot(True), shot(False)
    finally:
        swap.restore()
        undo()
    assert all(not o.data.uv_layers for o in parts), what
    apart, joined, alone = (a[:rows * 96 * 4] for a in (apart, joined, alone))
    assert apart.std() > 0.05, what
    assert np.abs(joined - apart).mean() < limit, (what, "joined", np.abs(joined - apart).mean())
    assert np.abs(alone - apart).mean() < limit, (what, "left alone", np.abs(alone - apart).mean())
    assert (len(nt.links), len(nt.nodes)) == before, what


def shader(kind):
    nt.nodes.clear()
    tex, emit, out = (nt.nodes.new("ShaderNode" + k) for k in (kind, "Emission", "OutputMaterial"))
    nt.links.new(next(o for o in tex.outputs if o.enabled), emit.inputs[0])
    nt.links.new(emit.outputs[0], out.inputs[0])
    return tex, emit


for kind in ("Brick", "Checker", "Gabor", "Gradient", "Magic", "Noise", "Voronoi", "Wave", "WhiteNoise"):
    for coord in (None, "Object"):
        tex, _ = shader("Tex" + kind)
        if coord:
            nt.links.new(nt.nodes.new("ShaderNodeTexCoord").outputs[coord], tex.inputs["Vector"])
        if kind == "WhiteNoise" and coord:
            # White Noise hashes the exact floats. One ULP from interpolation changes the hash.
            swap = CoordSwap([mat])  # noqa: F821
            assert tex.inputs["Vector"].links[0].from_node.attribute_name == "nb_obj"
            swap.restore()
            assert tex.inputs["Vector"].links[0].from_socket.name == coord
        else:
            check((kind, coord), 5e-3)

for blend in (0.0, 0.2, 1.0):
    for output in ("Color", "Alpha"):
        tex, emit = shader("TexImage")
        tex.image, tex.projection, tex.projection_blend = picture, "BOX", blend
        nt.links.new(nt.nodes.new("ShaderNodeTexCoord").outputs["Object"], tex.inputs["Vector"])
        nt.links.new(tex.outputs[output], emit.inputs[0])
        check(("Box", blend, output), 5e-3)

tex, emit = shader("TexCoord")
nt.links.new(tex.outputs["Normal"], emit.inputs[0])
check("Normal")

tex, emit = shader("NormalMap")
tex.inputs["Color"].default_value = 0.8, 0.35, 0.8, 1
# Flat parts can have degenerate spherical UVs, so compare the round parts alone.
check("Normal Map", 3e-3, rows=70)
assert tex.uv_map == ""
done()
tmp.cleanup()
print("coord swap ok")
