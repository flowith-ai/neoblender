"""Carry generated texture coordinates through Blender's deformation stack."""

import numpy as np

DEFORM = frozenset(
    {
        "ARMATURE",
        "CAST",
        "CORRECTIVE_SMOOTH",
        "CURVE",
        "DISPLACE",
        "HOOK",
        "LAPLACIANDEFORM",
        "LAPLACIANSMOOTH",
        "LATTICE",
        "MESH_DEFORM",
        "SHRINKWRAP",
        "SIMPLE_DEFORM",
        "SMOOTH",
        "SURFACE_DEFORM",
        "WARP",
        "WAVE",
    }
)


def request_rest_positions(objects):
    """Request a depsgraph attribute. Do not touch pre-existing user attributes."""
    for obj in objects:
        if obj.type != "MESH" or obj.library or obj.hide_render:
            continue
        if not (obj.data.shape_keys or any(m.show_render and m.type in DEFORM for m in obj.modifiers)):
            continue
        if "rest_position" not in obj.data.attributes and hasattr(obj, "add_rest_position_attribute"):
            obj.add_rest_position_attribute = True


def render_color(colors):
    """Blank Color Attribute names use the render selection, not the paint layer."""
    index = getattr(colors, "render_color_index", -1)
    return colors[index] if 0 <= index < len(colors) else colors.active_color


def texture_bounds(mesh, lo, hi):
    """Explicit texture space can extend far outside the geometry bounds."""
    if getattr(mesh, "use_auto_texspace", True):
        return lo, hi
    center = np.asarray(mesh.texspace_location, np.float32)
    radius = np.asarray(mesh.texspace_size, np.float32)
    return center - radius, center + radius


def volume_coordinates(mesh, program):
    """A point in a medium has no surface triangle to interpolate rest_position on."""
    graph = program["node_graph"]
    if not any(kind in (11, 12, 13) for kind, *_ in graph["leaves"]):
        return False
    if "Generated" in graph["needs"] and hasattr(mesh, "texspace_size"):
        # Even automatic texture space can differ from the bounds of the
        # evaluated mesh after e.g. a Displace modifier.
        size = np.asarray(mesh.texspace_size, np.float32)
        center = np.asarray(mesh.texspace_location, np.float32)
        scale = np.divide(0.5, size, out=np.zeros_like(size), where=size != 0)
        program["node_instance"][3:5] = [[*(center - size).tolist(), 0], [*scale.tolist(), 0]]
    return True


def from_rest(original, mesh, graph):
    if (
        not original
        or "Generated" not in graph["needs"]
        or not getattr(original, "add_rest_position_attribute", False)
    ):
        return None
    attr = mesh.attributes.get("rest_position")
    if attr is None or attr.domain != "POINT" or attr.data_type != "FLOAT_VECTOR":
        return None
    source = original.data
    if not hasattr(source, "texspace_size"):
        return None
    value = np.empty((len(mesh.vertices), 3), dtype=np.float32)
    attr.data.foreach_get("vector", value.ravel())
    size = np.asarray(source.texspace_size, np.float32)
    value -= np.asarray(source.texspace_location, np.float32)
    value *= np.divide(0.5, size, out=np.zeros(3, np.float32), where=size != 0)
    value += 0.5
    return value


def bind_generated(material):
    """Only change the per-mesh instance. The same graph may also be on an undeformed mesh."""
    graph = material["node_graph"]
    index = len(material["channels"])
    if index >= 8:
        raise ValueError("generated coordinates exceed instance channel budget")

    def remap(op):
        code, mode, ids, data = op
        if code != "coord" or mode not in (0, 32, 64):
            return op
        field = {0: 0, 32: 5, 64: 6}[mode]
        return ["channel_data", index * 8 + field, ids, data]

    material["node_graph"] = dict(graph, ops=[remap(op) for op in graph["ops"]])
    material["channels"] = [*material["channels"], ("generated", "rest_position")]


def island_colors(vertices, edges):
    """Connected components over original mesh edges, shared across material slots."""
    parent = np.arange(vertices, dtype=np.int32)
    a, b = edges.T
    while True:
        left, right = parent[a], parent[b]
        if np.array_equal(left, right):
            break
        np.minimum.at(parent, np.maximum(left, right), np.minimum(left, right))
        while not np.array_equal(parent, parent[parent]):
            parent = parent[parent]
    # Deterministic per-island decorrelation, independent of camera and frame.
    v = parent.astype(np.uint32)
    v = (v ^ (v >> 16)) * np.uint32(0x7FEB352D)
    v = (v ^ (v >> 15)) * np.uint32(0x846CA68B)
    return ((v ^ (v >> 16)) / 4294967295.0).astype(np.float32)


def object_random(name):
    """Cycles Object Info.Random for non-instanced objects.

    The evaluated instance ID is zero for every ordinary object. Hash the
    UTF-8 name, then use the same two-key finalizer as the strand attribute.
    """
    mask = 0xFFFFFFFF
    key = 0
    for byte in name.encode("utf-8"):
        key = (key * 37 + byte) & mask
    b = c = 0xDEADBEEF + 8 + 13
    a = (b + key) & mask
    for rotate in (14, 11, 25, 16, 4, 14, 24):
        c = ((c ^ b) - ((b << rotate) | (b >> (32 - rotate)))) & mask
        a, b, c = b, c, a
    return b / 4294967296.0
