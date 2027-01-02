"""Sample direction-only world graphs into the native light sampler's latitude-longitude map."""

import math

import numpy as np
from node_graph import Unsupported, require


def directions(start, end, width, height):
    longitude = (0.5 - (np.arange(width) + 0.5) / width) * math.tau
    theta = (np.arange(start, end)[:, None] + 0.5) * (math.pi / height)
    x = np.sin(theta) * np.cos(longitude)
    y = np.sin(theta) * np.sin(longitude)
    return np.stack((x, y, np.broadcast_to(np.cos(theta), x.shape)), axis=-1).astype(np.float32)


def window(direction, camera):
    # For a perspective world the camera origin cancels. Project the
    # incoming direction with the same shifted frustum as the native rays.
    basis, bounds = camera
    view = np.asarray(direction, np.float32) @ basis
    z = -view[..., 2:]
    plane = np.divide(view[..., :2], z, out=np.zeros_like(view[..., :2]), where=z != 0)
    uv = (plane - bounds[:2]) / (bounds[2:] - bounds[:2])
    return np.concatenate((uv, np.zeros_like(z)), axis=-1)


def ramp_color(ramp, factor):
    table = np.array([ramp.evaluate(i / 256)[:3] for i in range(257)], np.float32)
    t = np.clip(factor, 0, 1) * 256
    index = np.minimum(t.astype(np.int32), 255)
    return table[index] + (table[index + 1] - table[index]) * (t - index)[..., None]


class WorldGraph:
    def __init__(self, camera):
        self.camera = camera
        self.images = {}
        self.textures = set()

    def value(self, socket, depth=0):
        if not socket.is_linked:
            if socket.type == "SHADER":
                return np.zeros(3, np.float32)
            if socket.type == "VALUE":
                return socket.default_value
            return np.array(socket.default_value[:3], np.float32)
        out = socket.links[0].from_socket
        node = out.node
        require(depth < 32 and not node.mute, f"{node.name}: muted or recursive world input")
        if out not in self.cache:
            self.cache[out] = self.evaluate(node, out, depth)
        v = self.cache[out]
        if socket.type == "VALUE" and out.type == "RGBA":
            return v @ np.array([0.2126, 0.7152, 0.0722], np.float32)
        return v

    def evaluate(self, node, output, depth):
        def read(key):
            return self.value(node.inputs[key], depth + 1)

        def factor(key):
            return np.clip(read(key), 0, 1)[..., None]

        t = node.type
        if t.startswith("TEX_") or t == "VALTORGB":
            self.textures.add(node.name)
        label = f"{node.name} ({t})"
        if t == "BACKGROUND":
            return read(0) * np.asarray(read(1))[..., None]
        if t == "MIX_SHADER":
            f = factor(0)
            return read(1) * (1 - f) + read(2) * f
        if t == "MIX" and node.data_type == "RGBA" and node.blend_type == "MIX":
            f = factor(0) if node.clamp_factor else np.asarray(read(0))[..., None]
            value = read(6) * (1 - f) + read(7) * f
            return np.clip(value, 0, 1) if node.clamp_result else value
        if t == "VALTORGB" and output.name == "Color":
            return ramp_color(node.color_ramp, read(0))
        if t == "TEX_COORD" and not node.object and not node.from_instancer:
            if output.name == "Window" and self.camera is not None:
                return window(self.direction, self.camera)
            if output.name in {"Object", "Generated"}:
                return self.direction
        if t == "MAPPING" and node.vector_type == "POINT":
            from mathutils import Euler

            require(not node.inputs[2].is_linked, f"{label}: linked world rotation")
            matrix = np.asarray(Euler(node.inputs[2].default_value).to_matrix(), np.float32)
            return (read(0) * read(3)) @ matrix.T + read(1)
        if t == "TEX_SKY" and node.sky_type == "PREETHAM" and not node.inputs[0].is_linked:
            return preetham(self.direction, node.sun_direction, node.turbidity)
        if t == "TEX_IMAGE" and output.name == "Color":
            require(
                node.image
                and node.projection == "FLAT"
                and node.extension == "REPEAT"
                and node.interpolation == "Linear"
                and node.inputs[0].is_linked,
                f"{label}: expected mapped flat, repeating image with linear filtering",
            )
            if node.image not in self.images:
                self.images[node.image] = read_image(node.image)
            return repeat_image(self.images[node.image], read(0))
        if t == "TEX_GRADIENT":
            v = read(0) if node.inputs[0].is_linked else self.direction
            x = np.clip(v[..., 0], 0, 1)
            if node.gradient_type == "QUADRATIC_SPHERE":
                f = np.maximum(1 - np.linalg.norm(v, axis=-1), 0) ** 2
            elif node.gradient_type == "EASING":
                f = x * x * (3 - 2 * x)
            elif node.gradient_type == "LINEAR":
                f = x
            else:
                raise Unsupported(f"{label}: unsupported world gradient {node.gradient_type}")
            return np.repeat(f[..., None], 3, axis=-1) if output.type == "RGBA" else f
        raise Unsupported(f"{label}.{output.name}: unsupported directional world input")

    def export(self, socket, folder, width=2048, height=1024):
        with (folder / "world.rgb").open("wb") as data:
            for start in range(0, height, 64):
                self.direction = directions(start, min(start + 64, height), width, height)
                self.cache = {}
                rgb = np.broadcast_to(self.value(socket), self.direction.shape)
                require(np.isfinite(rgb).all(), "nonfinite directional world radiance")
                rgb.astype("<f4", copy=False).tofile(data)
        return [0.0] * 3, [width, height]


def preetham(direction, sun, turbidity):
    """Preetham, Shirley & Smits (1999), daylight distribution in Yxy."""
    sun = np.asarray(sun, np.float64)
    sun /= np.linalg.norm(sun)
    zenith = math.acos(np.clip(sun[2], -1, 1))
    t = turbidity
    chi = (4 / 9 - t / 120) * (math.pi - 2 * zenith)
    # Blender's historical Preetham scale is 0.06 per kcd/m^2.
    lum = 0.06 * ((4.0453 * t - 4.9710) * math.tan(chi) - 0.2155 * t + 2.4192)
    coefficients = np.array(
        [
            [
                [0.00166, -0.00375, 0.00209, 0],
                [-0.02903, 0.06377, -0.03202, 0.00394],
                [0.11693, -0.21196, 0.06052, 0.25886],
            ],
            [
                [0.00275, -0.00610, 0.00317, 0],
                [-0.04214, 0.08970, -0.04153, 0.00516],
                [0.15346, -0.26756, 0.06670, 0.26688],
            ],
        ]
    )
    chroma = [t**2, t, 1] @ coefficients @ [zenith**3, zenith**2, zenith, 1]
    a, b, c, d, e = np.array(
        [
            [0.1787, -0.0193, -0.0167],
            [-0.3554, -0.0665, -0.0950],
            [-0.0227, -0.0004, -0.0079],
            [0.1206, -0.0641, -0.0441],
            [-0.0670, -0.0033, -0.0109],
        ]
    ) * t + np.array(
        [
            [-1.4630, -0.2592, -0.2608],
            [0.4275, 0.0008, 0.0092],
            [5.3251, 0.2125, 0.2102],
            [-2.5771, -0.8989, -1.6537],
            [0.3703, 0.0452, 0.0529],
        ]
    )

    def perez(cos_theta, cos_gamma):
        return (1 + a * np.exp(b / cos_theta)) * (1 + c * np.exp(d * np.arccos(cos_gamma)) + e * cos_gamma**2)

    center = np.array([lum, *chroma]) / perez(1, sun[2])
    gamma_cos = np.clip(direction @ sun, -1, 1)[..., None]
    y_lum, x, y = np.moveaxis(center * perez(np.maximum(direction[..., 2:], 0.001), gamma_cos), -1, 0)
    xyz = np.stack((x, y, 1 - x - y), axis=-1) * (y_lum / y)[..., None]
    return np.maximum(
        xyz
        @ np.array(
            [
                [3.2404542, -0.969266, 0.0556434],
                [-1.5371385, 1.8760108, -0.2040259],
                [-0.4985314, 0.041556, 1.0572252],
            ]
        ),
        0,
    )


def read_image(image):
    w, h = image.size
    space = image.colorspace_settings.name
    require(
        image.source == "FILE"
        and 0 < w * h <= 24_000_000
        and space in {"sRGB", "Linear Rec.709", "Raw", "Non-Color"},
        f"{image.name}: missing, oversized or unsupported world texture {space}",
    )
    pixels = np.empty((h, w, 4), np.float32)
    image.pixels.foreach_get(pixels.ravel())
    rgb = pixels[..., :3]
    if space == "sRGB" and not image.is_float:
        # Decode the byte lattice once, before linear interpolation.
        values = np.linspace(0, 1, 256, dtype=np.float32)
        lut = np.where(values <= 0.04045, values / 12.92, ((values + 0.055) / 1.055) ** 2.4)
        rgb = lut[np.rint(rgb * 255).astype(np.uint8)]
    return rgb


def repeat_image(rgb, uv):
    h, w = rgb.shape[:2]
    xy = uv[..., :2] * [w, h] - 0.5
    base = np.floor(xy).astype(np.int64)
    u, v = np.moveaxis(xy - base, -1, 0)[..., None]
    x, y = np.moveaxis(base, -1, 0)

    def row(i):
        return (1 - u) * rgb[i, x % w] + u * rgb[i, (x + 1) % w]

    return (1 - v) * row(y % h) + v * row((y + 1) % h)
