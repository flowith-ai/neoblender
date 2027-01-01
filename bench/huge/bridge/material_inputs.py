"""Shared reads for active Cycles inputs, including constant Blackbody colors."""


def source(sock):
    return sock.links[0].from_node if sock and sock.is_linked else None


def active(tree, kind):
    if tree:
        outputs = [n for n in tree.nodes if n.type == kind and n.is_active_output]
        for n in sorted(outputs, key=lambda x: x.target != "CYCLES"):
            if n.target in ("ALL", "CYCLES"):
                return source(n.inputs[0])


def blackbody(k):
    # Planckian locus in xyY, converted to linear Rec.709, Y=1.
    t = min(25000, max(1667, k))
    if t < 4000:
        x = -0.2661239e9 / t**3 - 0.234358e6 / t**2 + 0.8776956e3 / t + 0.17991
        y = -0.9549476 * x**3 - 1.37418593 * x**2 + 2.09137015 * x - 0.16748867
    else:
        x = -3.0258469e9 / t**3 + 2.1070379e6 / t**2 + 0.2226347e3 / t + 0.24039
        y = 3.081758 * x**3 - 5.8733867 * x**2 + 3.75112997 * x - 0.37001483
    X, Z = x / y, (1 - x - y) / y
    return [
        max(0, v)
        for v in (
            3.2406 * X - 1.5372 - 0.4986 * Z,
            -0.9689 * X + 1.8758 + 0.0415 * Z,
            0.0557 * X - 0.204 + 1.057 * Z,
        )
    ]


def color(sock):
    n = source(sock)
    if not n:
        return list(sock.default_value)[:3]
    if n.type == "RGB":
        return list(n.outputs[0].default_value)[:3]
    if n.type == "BLACKBODY":
        return blackbody(n.inputs[0].default_value)
    return [1.0, 1.0, 1.0]
