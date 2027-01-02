"""Project-only displacement textures, evaluated before acceleration structure construction."""

import numpy as np
from node_graph import Unsupported, require


def _hash(x, y, z, arity=3):
    """The same uint32 lattice and distortion offsets as the native material VM."""
    init = np.uint32(0xDEADBEEF + 4 * arity + 13)
    lanes = [x + init, y + init, z + init]
    for i, rotation in enumerate((14, 11, 25, 16, 4, 14, 24)):
        v = lanes[(i + 1) % 3]
        j = (i + 2) % 3
        lanes[j] = (lanes[j] ^ v) - ((v << rotation) | (v >> (32 - rotation)))
    return lanes[2]


def _offset(seed):
    y = np.arange(3, dtype=np.float32).view(np.uint32)
    bits = _hash(np.full(3, seed, np.float32).view(np.uint32), y, np.zeros_like(y), 2)
    return 100 + bits.astype(np.float32) * np.float32(100 / 4294967295)


def _signed(point):
    grid = np.floor(point)
    x, y, z = grid.astype(np.int32).view(np.uint32).T
    f = point - grid
    fade = f**3 * (f * (6 * f - 15) + 10)
    result = np.zeros(len(f), np.float32)
    for i in range(8):
        dx, dy, dz = i & 1, (i >> 1) & 1, i >> 2
        h = _hash(x + dx, y + dy, z + dz) & 15
        a, b, c = (f - np.array([dx, dy, dz], np.float32)).T
        u = np.where(h < 8, a, b)
        v = np.where(h < 4, b, np.where((h == 12) | (h == 14), a, c))
        weight = np.where([dx, dy, dz], fade, 1 - fade).prod(axis=1)
        result += weight * (np.where(h & 1, -u, u) + np.where(h & 2, -v, v))
    return result * np.float32(0.982)


def noise(points, scale, detail, roughness, lacunarity, distortion, normalize, channel=None):
    """Evaluate constant controls in bounded vertex batches. Preserve fractional detail."""
    result = np.empty((len(points), 1), np.float32)
    detail = np.clip(detail, 0, 15)
    for start in range(0, len(points), 65536):
        p = np.asarray(points[start : start + 65536], np.float32) * np.float32(scale)
        if distortion:
            p += np.float32(distortion) * np.column_stack([_signed(p + _offset(i)) for i in range(3)])
        if channel is not None:
            p += _offset(channel)
        total = np.zeros(len(p), np.float32)
        weight, maximum = 1.0, 0.0
        for i in range(int(detail) + 1):
            total += weight * _signed(p)
            maximum += weight
            weight *= max(roughness, 0)
            p *= lacunarity
        fraction = detail % 1
        value = total / maximum if normalize else total
        if fraction:
            extra = total + weight * _signed(p)
            if normalize:
                extra /= maximum + weight
            value = (1 - fraction) * value + fraction * extra
        result[start : start + len(p), 0] = 0.5 * value + 0.5 if normalize else value
    return result


def jitter(cell):
    # The VM uses PCG3D with a signed shift for negative lattice coordinates.
    lanes = cell.astype(np.uint32) * np.uint32(1664525) + np.uint32(1013904223)
    x, y, z = lanes.T
    for step in range(2):
        x += y * z
        y += z * x
        z += x * y
        if step == 0:
            lanes ^= (lanes.view(np.int32) >> 16).view(np.uint32)
    return (lanes & 0x7FFFFFFF).astype(np.float32) / np.float32(2147483647)


def cells(points, scale, randomness):
    result = np.empty((len(points), 1), np.float32)
    for start in range(0, len(points), 65536):
        p = np.asarray(points[start : start + 65536], np.float32) * np.float32(scale)
        base = np.floor(p).astype(np.int32)
        delta = p - base.astype(np.float32)
        distance = np.full(len(p), np.inf, np.float32)
        for i in range(27):
            offset = np.array([i % 3 - 1, i // 3 % 3 - 1, i // 9 - 1], np.int32)
            v = delta - offset.astype(np.float32) - jitter(base + offset) * np.float32(randomness)
            np.minimum(distance, np.einsum("ij,ij->i", v, v), out=distance)
        result[start : start + len(p), 0] = np.sqrt(distance)
    return result


def texture(node, output, get, generated):
    if node.type == "VECT_MATH" and node.operation in {"ADD", "SUBTRACT", "MULTIPLY"}:
        return {"ADD": np.add, "SUBTRACT": np.subtract, "MULTIPLY": np.multiply}[node.operation](
            get(0), get(1)
        )
    if node.type == "MAP_RANGE" and node.data_type == "FLOAT":
        value, lo, hi, a, b = (get(i) for i in range(5))
        width = hi - lo
        t = np.divide(value - lo, width, out=np.zeros_like(value, dtype=float), where=width != 0)
        method = node.interpolation_type
        if method == "STEPPED":
            steps = get(5)
            t = np.divide(np.floor(t * (steps + 1)), steps, out=np.zeros_like(t), where=steps > 0)
        elif method in {"SMOOTHSTEP", "SMOOTHERSTEP"}:
            t = t.clip(0, 1)
            t = t**2 * (3 - 2 * t) if method == "SMOOTHSTEP" else t**3 * (10 - 15 * t + 6 * t**2)
        else:
            require(method == "LINEAR", f"{node.name}: unsupported range {method}")
        result = np.where(width == 0, 0, a + (b - a) * t)
        if node.clamp and method in {"LINEAR", "STEPPED"}:
            result = np.clip(result, np.minimum(a, b), np.maximum(a, b))
        return result
    if node.type == "TEX_VORONOI":
        require(
            node.feature == "F1"
            and node.voronoi_dimensions == "3D"
            and node.distance == "EUCLIDEAN"
            and output.name == "Distance"
            and not node.normalize
            and not any(node.inputs[k].is_linked for k in ("Scale", "Detail", "Randomness"))
            and node.inputs["Detail"].default_value == 0,
            f"{node.name}: expected unnormalized 3D Euclidean F1 displacement with constant controls",
        )
        points = get("Vector") if node.inputs["Vector"].is_linked else generated
        return cells(points, node.inputs["Scale"].default_value, node.inputs["Randomness"].default_value)
    if node.type == "TEX_NOISE":
        keys = ["Scale", "Detail", "Roughness", "Lacunarity", "Distortion"]
        require(
            node.noise_type == "FBM"
            and node.noise_dimensions == "3D"
            and output.name == "Factor"
            and not any(node.inputs[k].is_linked for k in keys),
            f"{node.name}: displacement requires 3D fBM Factor with constant controls",
        )
        points = get("Vector") if node.inputs["Vector"].is_linked else generated
        return noise(points, *(node.inputs[k].default_value for k in keys), node.normalize)
    if node.type == "CURVE_RGB":
        mapping = node.mapping
        mapping.initialize()
        require(mapping.tone == "STANDARD", f"{node.name}: filmlike displacement curves")
        factor, color = get(0), get(1)
        black = np.asarray(mapping.black_level)
        x = (color - black) / np.maximum(1e-5, np.asarray(mapping.white_level) - black)
        # Evaluate each distinct value once. Height inputs are often
        # grayscale but can traverse different channel curves.
        result = np.empty_like(x)
        for i in range(3):
            values, index = np.unique(x[:, i], return_inverse=True)
            table = [
                mapping.evaluate(mapping.curves[i], mapping.evaluate(mapping.curves[3], float(v)))
                for v in values
            ]
            result[:, i] = np.asarray(table)[index]
        return color + factor * (result - color)
    if node.type == "VALTORGB":
        t = get(0)[:, 0].clip(0.0, 1.0)
        values, inverse = np.unique(t, return_inverse=True)
        table = np.array([node.color_ramp.evaluate(float(v)) for v in values], np.float32)
        return table[inverse, 3:] if output.name == "Alpha" else table[inverse, :3]
    raise Unsupported(f"{node.name} ({node.type}): unsupported displacement source")
