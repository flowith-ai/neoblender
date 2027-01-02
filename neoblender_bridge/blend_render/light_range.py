"""Recognize finite light ranges without baking a distance-dependent shader."""

import math


def lamp_flags(mask, cycles):
    """Pack the Cycles light controls with the six visibility bits, exactly in a float."""
    cap = cycles.max_bounces
    if not (0 <= mask < 64 and 0 <= cap <= 1024):
        raise ValueError("unsupported lamp visibility or bounce limit")
    # A zero upper field keeps existing captures equivalent to the unlimited default.
    limit = 0 if cap == 1024 else cap + 1
    return mask | (int(not cycles.use_multiple_importance_sampling) << 6) | (limit << 7)


def area_spread(angle):
    """Tangent cutoff and inverse cosine integral of the grid transmission."""
    if angle >= math.pi:
        return (0.0, 0.0, 0.0)
    if angle <= 0:
        return (0.0, 0.0, -1.0)
    half = 0.5 * angle
    cutoff = math.tan(half)
    # Integral of (tan(half)-tan(theta)) * cos(theta) over the cone is
    # pi * (tan(half)-half). Avoid cancellation for a very narrow cone.
    integral = cutoff - half if half >= 1e-3 else half**3 * (1 / 3 + 2 / 15 * half**2)
    return cutoff, 1 / integral, -1.0


def _label(node):
    return f"{getattr(node, 'name', node.type)} ({node.type})"


def _link(socket, node_type, output=None):
    if not socket.is_linked:
        raise ValueError("unlinked distance graph")
    source = socket.links[0].from_socket
    if source.node.type != node_type or source.node.mute or (output and source.name != output):
        raise ValueError(f"{_label(source.node)}.{source.name}: expected {node_type} {output or ''}".rstrip())
    return source.node


def _value(socket):
    if socket.is_linked and getattr(socket, "links", None):
        raise ValueError(f"{_label(socket.links[0].from_socket.node)}: non-constant distance control")
    if socket.is_linked or not math.isfinite(socket.default_value):
        raise ValueError("non-constant distance control")
    return float(socket.default_value)


def emission_profile(root):
    """Return the emission shader and a Smoother Step weight as a function of ray length."""
    if root is None or (root.type == "EMISSION" and not root.mute):
        return root, [0.0, 0.0, 1.0, 1.0]
    if root.type != "MIX_SHADER" or root.mute:
        raise ValueError("unsupported light surface")
    first, second = root.inputs[1], root.inputs[2]
    if first.is_linked == second.is_linked:
        raise ValueError("expected a single emission branch")
    emission = _link(first if first.is_linked else second, "EMISSION")
    mapping = _link(root.inputs[0], "MAP_RANGE")
    if mapping.data_type != "FLOAT" or mapping.interpolation_type != "SMOOTHERSTEP":
        raise ValueError(f"{_label(mapping)}: unsupported light interpolation")
    ratio = _link(mapping.inputs[0], "MATH")
    if ratio.operation != "DIVIDE":
        raise ValueError(f"{_label(ratio)}: expected normalized ray distance")
    _link(ratio.inputs[0], "LIGHT_PATH", "Ray Length")
    reach = _value(ratio.inputs[1])
    lo, hi, a, b = [_value(mapping.inputs[i]) for i in range(1, 5)]
    if reach <= 0 or lo >= hi or (ratio.use_clamp and (lo < 0 or hi > 1)):
        raise ValueError(f"{_label(mapping)}: unsupported distance limits")
    if first.is_linked:
        a, b = 1.0 - a, 1.0 - b
    return emission, [lo * reach, 1.0 / ((hi - lo) * reach), a, b]


def light_strength(socket, profile, distant):
    """Convert Light Falloff to a power of ray length and optional smoothing."""
    if not socket.is_linked:
        return _value(socket), profile
    node = _link(socket, "LIGHT_FALLOFF")
    strength = _value(node.inputs["Strength"])
    smooth = max(0.0, _value(node.inputs["Smooth"]))
    power = ("Quadratic", "Linear", "Constant").index(socket.links[0].from_socket.name)
    if distant or (not power and not smooth):
        return strength, profile
    if profile[1]:
        raise ValueError(f"{_label(node)}: combined light falloff and range")
    # Positive slope is a Smoother Step. Negative tags -1..-3 encode
    # the three Light Falloff outputs in the same four-word record.
    return strength, [smooth, -1.0 - power, 0.0, 0.0]
