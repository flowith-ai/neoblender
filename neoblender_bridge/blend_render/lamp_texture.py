"""Directional light shaders in the local frame of a point or spot source."""

import itertools

import numpy as np
from directional_world import WorldGraph, directions
from node_graph import Unsupported, require


def jitter4(cell):
    """Four-dimensional counterpart of the native PCG cell jitter."""
    v = cell.astype(np.int32) * np.int32(1664525) + np.int32(1013904223)
    for round_index in range(2):
        if round_index:
            v ^= v >> 16
        for k, a, b in ((0, 1, 3), (1, 2, 0), (2, 0, 1), (3, 1, 2)):
            v[..., k] += v[..., a] * v[..., b]
    return (v & 0x7FFFFFFF).astype(np.float32) / np.float32(0x7FFFFFFF)


def smooth_distance(p, w, scale, jitter, smooth):
    """Polynomial smooth minimum in a four-dimensional neighbourhood."""
    q = np.concatenate((p, np.full((*p.shape[:-1], 1), w, np.float32)), axis=-1) * scale
    cell = np.floor(q).astype(np.int32)
    local = q - cell
    radius = 0.5 * np.clip(smooth, 0, 1)
    best = np.full(p.shape[:-1], 10.0)
    # Hash each lattice site once. A low-frequency projection can cover
    # thousands of texels in the same cell.
    sites, inverse = np.unique(cell.reshape(-1, 4), axis=0, return_inverse=True)
    index = inverse.reshape(best.shape)
    for d in itertools.product(range(-2, 3), repeat=4):
        offset = np.array(d[::-1], np.int32)
        point = offset + jitter4(sites + offset) * jitter
        delta = local - point[index]
        distance = np.sqrt(np.einsum("...i,...i->...", delta, delta))
        if radius <= 0:
            best = np.minimum(best, distance)
        else:
            weight = np.clip(0.5 + 0.5 * (best - distance) / radius, 0, 1)
            weight = weight * weight * (3 - 2 * weight)
            best += weight * (distance - best - radius * (1 - weight))
    return best


class LampGraph(WorldGraph):
    def evaluate(self, node, output, depth):
        def read(key):
            return self.value(node.inputs[key], depth + 1)

        label = f"{node.name} ({node.type})"
        if node.type == "TEX_COORD" and output.name == "Normal" and not node.object:
            return self.direction
        if node.type == "VECT_TRANSFORM":
            vector = next(s for s in node.inputs if s.enabled)
            require(
                node.convert_from == "WORLD"
                and node.convert_to == "OBJECT"
                and node.vector_type in {"VECTOR", "NORMAL"}
                and vector.is_linked
                and vector.links[0].from_node.type == "NEW_GEOMETRY"
                and vector.links[0].from_socket.name == "Incoming"
                and not vector.links[0].from_node.mute,
                f"{label}: expected incoming light direction in object space",
            )
            return self.direction
        if node.type == "TEX_VORONOI":
            require(
                output.name == "Distance"
                and node.voronoi_dimensions == "4D"
                and node.feature == "SMOOTH_F1"
                and node.distance == "EUCLIDEAN"
                and not node.normalize
                and read("Detail") == 0,
                f"{label}: expected single-octave 4D smooth distance",
            )
            return smooth_distance(
                read("Vector"), read("W"), read("Scale"), read("Randomness"), read("Smoothness")
            )
        if node.type == "MATH" and node.operation in {"ADD", "MULTIPLY"}:
            result = read(0) + read(1) if node.operation == "ADD" else read(0) * read(1)
            return np.clip(result, 0, 1) if node.use_clamp else result
        if node.type not in {"MIX", "MAPPING", "VALUE", "RGB", "VALTORGB"}:
            raise Unsupported(f"{label}.{output.name}: unsupported directional light input")
        return super().evaluate(node, output, depth)


def write_profile(socket, path):
    graph = LampGraph(None)
    graph.cache = {}
    graph.direction = directions(0, 64, 128, 64)
    rgb = np.broadcast_to(graph.value(socket), graph.direction.shape)
    require(np.isfinite(rgb).all(), f"{socket.node.name}: invalid light radiance")
    # Put mean energy into the sampling proxy and leave a relative profile.
    scale = max(float(rgb.mean()), 1e-8)
    (rgb / scale).astype("<f4").tofile(path)
    return scale
