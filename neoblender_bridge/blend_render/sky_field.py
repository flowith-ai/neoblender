"""Tabulate a directional sky shader independently of cameras and geometry."""

import math

import numpy as np

ROWS, COLS = 128, 64
tables = {}


def key(node):
    # Solar disc and rotation are applied separately in SkyAtmosphere.
    return (node.sky_type, node.sun_elevation, node.altitude,
            node.air_density, node.aerosol_density, node.ozone_density)


def prepare(scene, notes):
    tables.clear()
    if not scene.world or not scene.world.node_tree:
        return
    for node in scene.world.node_tree.nodes:
        # Our coarse wavelength quadrature is calibrated at standard
        # ozone. Amplifying that absorption band distorts the entire
        # background and indirect light. Bake just the angular field in
        # a camera-free scene for enhanced ozone, never the user scene.
        if (node.type != "TEX_SKY" or node.mute or not node.outputs[0].is_linked
                or node.sky_type != "SINGLE_SCATTERING" or node.ozone_density <= 1
                or key(node) in tables):
            continue
        try:
            tables[key(node)] = sample(node, ROWS, COLS)
        except (ValueError, RuntimeError, TypeError, AttributeError) as error:
            notes.add(f"World / {scene.world.name} / {node.name}: sky table unavailable ({error}), approximating spectrum")


def sample(node, rows, cols):
    import bpy

    scene = bpy.data.scenes.new("Sky table")
    mesh = bpy.data.meshes.new("Direction field")
    obj = bpy.data.objects.new("Direction field", mesh)
    material = bpy.data.materials.new("Diffuse sky")
    image = bpy.data.images.new("Sky radiance", width=cols + 1, height=rows + 1, float_buffer=True)
    try:
        scene.collection.objects.link(obj)
        mesh.from_pydata([(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0)], [], [(0, 1, 2, 3)])
        mesh.uv_layers.new().uv.foreach_set("vector", [0, 0, 1, 0, 1, 1, 0, 1])
        material.use_nodes = True
        mesh.materials.append(material)
        tree = material.node_tree
        tree.nodes.clear()
        add, link = tree.nodes.new, tree.links.new
        sky = add("ShaderNodeTexSky")
        for name in ("sky_type", "sun_elevation", "altitude", "air_density", "aerosol_density", "ozone_density"):
            setattr(sky, name, getattr(node, name))
        sky.sun_rotation = math.pi / 2
        sky.sun_disc = False
        uv = add("ShaderNodeSeparateXYZ")
        link(add("ShaderNodeTexCoord").outputs["UV"], uv.inputs[0])

        def op(kind, a, b=0.0):
            n = add("ShaderNodeMath")
            n.operation = kind
            link(a, n.inputs[0])
            if isinstance(b, (float, int)):
                n.inputs[1].default_value = b
            else:
                link(b, n.inputs[1])
            return n.outputs[0]

        def axis(value, size):
            return op("SUBTRACT", op("MULTIPLY", value, (size + 1) / size), 0.5 / size)

        x = op("MULTIPLY", axis(uv.outputs[0], cols), math.pi)
        y = axis(uv.outputs[1], rows)
        y = op("MULTIPLY", op("MULTIPLY", y, y), math.pi / 2)
        direction = add("ShaderNodeCombineXYZ")
        horizontal = op("COSINE", y)
        link(op("MULTIPLY", horizontal, op("COSINE", x)), direction.inputs[0])
        link(op("MULTIPLY", horizontal, op("SINE", x)), direction.inputs[1])
        link(op("SINE", y), direction.inputs[2])
        link(direction.outputs[0], sky.inputs[0])
        emit = add("ShaderNodeEmission")
        link(sky.outputs[0], emit.inputs[0])
        link(emit.outputs[0], add("ShaderNodeOutputMaterial").inputs["Surface"])
        target = add("ShaderNodeTexImage")
        target.image = image
        tree.nodes.active = target
        scene.render.engine = "CYCLES"
        scene.render.threads_mode = "FIXED"
        scene.render.threads = 3
        scene.cycles.device = "CPU"
        scene.cycles.samples = 1
        scene.cycles.use_denoising = False
        layer = scene.view_layers[0]
        layer.objects.active = obj
        obj.select_set(True, view_layer=layer)
        with bpy.context.temp_override(scene=scene, view_layer=layer, object=obj,
                                       active_object=obj, selected_objects=[obj],
                                       selected_editable_objects=[obj]):
            if bpy.ops.object.bake(type="EMIT", margin=0, save_mode="INTERNAL") != {"FINISHED"}:
                raise ValueError("sky field failed")
        values = np.empty((rows + 1, cols + 1, 4), np.float32)
        image.pixels.foreach_get(values.ravel())
        if not image.is_dirty or not np.isfinite(values).all() or not np.all(values[..., 3] > 0):
            raise ValueError("incomplete sky table")
        return values[..., :3].copy()
    finally:
        bpy.data.scenes.remove(scene)
        bpy.data.objects.remove(obj, do_unlink=True)
        bpy.data.meshes.remove(mesh)
        bpy.data.materials.remove(material)
        bpy.data.images.remove(image)
