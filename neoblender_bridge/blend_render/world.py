"""Pack supported world inputs as linear, top-to-bottom equirectangular radiance.

No Blender render, bake or camera samples. The native integrator builds
the proposal and evaluates the map for both direct rays and BSDF misses.
"""

import math

import numpy as np
from material_inputs import color, source
from node_graph import require


def constant(socket):
    node = source(socket)
    if node:
        require(
            not node.mute
            and (node.type == "RGB" or node.type == "BLACKBODY" and not node.inputs[0].is_linked),
            f"{node.name} ({node.type}): unsupported color input",
        )
    return np.asarray(color(socket))


def _link(socket, kind, output=None):
    node = source(socket)
    if not node:
        raise ValueError(f"{socket.node.name}.{socket.name}: expected {kind}")
    require(
        not node.mute
        and node.type == kind
        and (output is None or socket.links[0].from_socket == node.outputs[output]),
        f"{node.name} ({node.type}): unsupported world input to {socket.node.name}.{socket.name}",
    )
    return node


def _capped_environment(combine):
    # Separate HSV -> keep H and S, replace V with min(V, threshold)
    # via a Greater Than comparison and a Mix. Verify every live edge.
    require(combine.mode == "HSV", f"{combine.name}: expected HSV")
    parts = _link(combine.inputs[0], "SEPARATE_COLOR", 0)
    require(
        parts.mode == "HSV" and _link(combine.inputs[1], "SEPARATE_COLOR", 1) == parts,
        f"{parts.name}: unsupported hue or saturation mapping",
    )
    mix = _link(combine.inputs[2], "MIX")
    require(
        mix.data_type == "RGBA" and mix.blend_type == "MIX" and not mix.clamp_result,
        f"{mix.name}: unsupported value mix",
    )
    compare = _link(mix.inputs[0], "MATH")
    threshold = _link(compare.inputs[1], "VALUE")
    require(
        compare.operation == "GREATER_THAN"
        and _link(compare.inputs[0], "SEPARATE_COLOR", 2) == parts
        and _link(mix.inputs[6], "SEPARATE_COLOR", 2) == parts
        and _link(mix.inputs[7], "VALUE") == threshold,
        f"{compare.name}: unsupported value transform",
    )
    return _link(parts.inputs[0], "TEX_ENVIRONMENT"), threshold.outputs[0].default_value


def rotation(texture):
    socket = texture.inputs[0]
    node = source(socket)
    if not node:
        return 0.0
    angle = 0.0
    if node.type == "MAPPING":
        x, y, angle = node.inputs[2].default_value
        require(
            not node.mute
            and node.vector_type in {"POINT", "VECTOR"}
            and not any(i.is_linked for i in node.inputs[1:4])
            and not any(node.inputs[1].default_value)
            and x == y == 0
            and tuple(node.inputs[3].default_value) == (1, 1, 1),
            f"{node.name}: environment mapping supports only rotation around Z",
        )
        socket = node.inputs[0]
    _link(socket, "TEX_COORD", "Generated")
    return angle


def orient(rgb, angle, gain, limit):
    # Blender pixels start at the bottom. u = 1/2 - atan2(y, x)/tau.
    pixels = rgb[::-1].copy()
    if limit is not None:
        peak = pixels.max(axis=2, keepdims=True)
        pixels *= np.minimum(1, max(0, limit) / np.maximum(peak, 1e-20))
    pixels *= gain
    delta = angle * pixels.shape[1] / math.tau
    step = math.floor(delta)
    f = delta - step
    if step:
        pixels = np.roll(pixels, step, axis=1)
    if f > 1e-5:
        pixels = (1 - f) * pixels + f * np.roll(pixels, 1, axis=1)
    return pixels


def _directional(root):
    if root.type != "BACKGROUND":
        return True
    texture = source(root.inputs[0])
    if (
        texture
        and texture.type == "TEX_ENVIRONMENT"
        and (texture.interpolation != "Linear" or texture.projection != "EQUIRECTANGULAR")
    ):
        return True
    return root.inputs[1].is_linked or (
        texture is not None and texture.type not in {"BLACKBODY", "RGB", "TEX_ENVIRONMENT", "COMBINE_COLOR"}
    )


def empty_medium(socket):
    if not socket.is_linked:
        return True
    node = source(socket)
    if not node or node.mute or node.type not in {"VOLUME_SCATTER", "VOLUME_ABSORPTION"}:
        return False
    density = node.inputs["Density"]
    return not density.is_linked and density.default_value <= 0


def supported_medium(node):
    if not node or node.mute:
        return False
    if node.type in {"VOLUME_SCATTER", "VOLUME_ABSORPTION"}:
        return True
    return (
        node.type == "ADD_SHADER"
        and all(s.is_linked for s in node.inputs)
        and {source(s).type for s in node.inputs} == {"VOLUME_SCATTER", "VOLUME_ABSORPTION"}
    )


def medium_graph(tree, node, label, strict, notes):
    """Copy a bounded world density graph to the native volume boundary.

    World and material nodes cannot share links. Recreate only the fields
    understood in both domains. Never import scripts, geometry or outputs.
    """
    copied = {}
    allowed = {
        "NEW_GEOMETRY",
        "TEX_NOISE",
        "SEPXYZ",
        "COMBXYZ",
        "INVERT",
        "BRIGHTCONTRAST",
        "MATH",
        "VECT_MATH",
        "VALUE",
        "RGB",
        "REROUTE",
        "GAMMA",
        "CLAMP",
        "RGBTOBW",
        "ADD_SHADER",
        "VOLUME_SCATTER",
        "VOLUME_ABSORPTION",
    }

    def duplicate(n, depth):
        if n in copied:
            return copied[n]
        require(n.type in allowed and not n.mute and depth < 24 and len(copied) < 96, n.name)
        target = tree.nodes.new(n.bl_idname)
        target.name = n.name
        for name in (
            "operation",
            "use_clamp",
            "clamp_type",
            "phase",
            "invert",
            "noise_dimensions",
            "noise_type",
            "normalize",
        ):
            if hasattr(n, name):
                setattr(target, name, getattr(n, name))
        for i, port in enumerate(n.inputs):
            if not port.enabled:
                continue
            if hasattr(port, "default_value"):
                target.inputs[i].default_value = port.default_value
            if port.is_linked:
                out = port.links[0].from_socket
                upstream = duplicate(out.node, depth + 1)
                tree.links.new(upstream.outputs[list(out.node.outputs).index(out)], target.inputs[i])
        if n.type == "TEX_NOISE" and not n.inputs["Vector"].is_linked:
            # The proxy box is arbitrary and must not supply generated
            # coordinates for a field in world space.
            position = tree.nodes.new("ShaderNodeNewGeometry").outputs["Position"]
            tree.links.new(position, target.inputs["Vector"])
        if n.type in {"VALUE", "RGB"}:
            target.outputs[0].default_value = n.outputs[0].default_value
        copied[n] = target
        return target

    try:
        return duplicate(node, 0)
    except (ValueError, TypeError, AttributeError, RuntimeError, KeyError, IndexError) as error:
        require(not strict, f"{label}: unsupported world density input {error}")
        notes.add(f"{label}: unsupported world density input {error}, using constant coefficients")

        # Avoid retaining a partially copied graph on the active output.
        def constant_branch(n):
            dest = tree.nodes.new(n.bl_idname)
            for i, port in enumerate(n.inputs):
                if port.type == "SHADER":
                    child = constant_branch(source(port))
                    tree.links.new(child.outputs[0], dest.inputs[i])
                elif port.enabled and hasattr(port, "default_value"):
                    dest.inputs[i].default_value = port.default_value
            return dest

        return constant_branch(node)


def preflight(world):
    """Reject unsupported active World links before building the render depsgraph."""
    if not world.node_tree:
        return
    output = world.node_tree.get_output_node("CYCLES")
    require(output, "missing World Output")
    require(
        empty_medium(output.inputs[1]) or supported_medium(source(output.inputs[1])),
        f"{output.name}.Volume: unsupported world medium {getattr(source(output.inputs[1]), 'name', '')}",
    )
    root = source(output.inputs[0])
    if root and _directional(root):
        from directional_world import WorldGraph

        WorldGraph(None).validate(output.inputs[0])


def radiance(world, folder, camera=None, notes=None, metadata=None, ortho=False):
    if not world:
        return [0.0, 0.0, 0.0], None
    if not world.node_tree:
        return list(world.color), None
    output = world.node_tree.get_output_node("CYCLES")
    require(output, "missing World Output")
    if not output.inputs[0].is_linked:
        return [0.0, 0.0, 0.0], None
    root = source(output.inputs[0])
    if _directional(root):
        from directional_world import WorldGraph

        graph = WorldGraph(camera, ortho)
        result = graph.export(output.inputs[0], folder, metadata)
        if notes is not None:
            for node in graph.textures:
                notes.add(f"World / {world.name_full} / {node}: resampled world radiance (up to 2048 x 1024)")
            for issue in graph.issues:
                notes.add(f"World / {world.name_full} / {issue}")
        return result
    bg = _link(output.inputs[0], "BACKGROUND")
    require(
        not bg.inputs[1].is_linked,
        f"{bg.name}.Strength: linked {getattr(source(bg.inputs[1]), 'name', '')}",
    )
    gain = bg.inputs[1].default_value
    node = source(bg.inputs[0])
    if not node or node.type in {"BLACKBODY", "RGB"}:
        return list(constant(bg.inputs[0]) * gain), None
    if node.type == "COMBINE_COLOR" and not node.mute:
        tex, limit = _capped_environment(node)
    else:
        tex, limit = _link(bg.inputs[0], "TEX_ENVIRONMENT"), None
    im = tex.image
    require(
        im
        and im.source == "FILE"
        and im.colorspace_settings.name in {"Linear Rec.709", "Raw", "Non-Color", "sRGB"}
        and tex.projection == "EQUIRECTANGULAR"
        and tex.interpolation == "Linear",
        f"{tex.name}: expected a linear, non-color or sRGB equirectangular image with linear interpolation",
    )
    width, height = im.size
    require(0 < width * height <= 8388608, f"{tex.name}: missing or oversized {im.name}")
    from directional_world import read_image

    rgb = read_image(im)
    pixels = orient(rgb, rotation(tex), gain, limit)
    require(np.isfinite(pixels).all(), f"{tex.name}: nonfinite radiance")
    pixels.astype("<f4", copy=False).tofile(folder / "world.rgb")
    return [0.0, 0.0, 0.0], [width, height]
