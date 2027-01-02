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
    def __init__(self, camera, ortho=False):
        self.camera = camera
        self.images = {}
        self.textures = set()
        self.issues = set()
        self.skies = {}
        self.procedural = False
        self.ortho = ortho
        self.separate = self.screen = self.check_only = self.primary = False
        self.uv = None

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
        if out.type == "VALUE" and socket.type in {"RGBA", "VECTOR", "SHADER"}:
            return np.repeat(np.asarray(v)[..., None], 3, axis=-1)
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
        if t == "LIGHT_PATH" and output.name == "Is Camera Ray":
            self.separate = True
            return float(self.primary)
        if t == "REROUTE":
            return read(0)
        if t == "MATH":
            a, b = read(0), read(1)
            if node.operation == "ADD":
                v = a + b
            elif node.operation == "MULTIPLY":
                v = a * b
            elif node.operation == "SUBTRACT":
                v = a - b
            elif node.operation == "MULTIPLY_ADD":
                v = a * b + read(2)
            elif node.operation == "MAXIMUM":
                v = np.maximum(a, b)
            elif node.operation == "MINIMUM":
                v = np.minimum(a, b)
            elif node.operation == "ABSOLUTE":
                v = np.abs(a)
            elif node.operation == "DIVIDE":
                v = np.divide(
                    a, b, where=np.asarray(b) != 0, out=np.zeros(np.broadcast(a, b).shape, np.float32)
                )
            else:
                raise Unsupported(f"{label}: unsupported operation {node.operation}")
            return np.clip(v, 0, 1) if node.use_clamp else v
        if t == "BRIGHTCONTRAST":
            gain = np.asarray(read(2))[..., None]
            return np.maximum(0, read(0) * (1 + gain) + np.asarray(read(1))[..., None] - 0.5 * gain)
        if t == "GAMMA":
            rgb, gamma = read(0), np.asarray(read(1))[..., None]
            return np.where(rgb > 0, np.maximum(rgb, 0) ** gamma, np.where(gamma == 0, 1, rgb))
        if t == "VALUE":
            return output.default_value
        if t == "RGB":
            return np.asarray(output.default_value[:3], np.float32)
        if t == "GROUP" and node.node_tree and not node.inputs:
            for end in node.node_tree.nodes:
                if end.type == "GROUP_OUTPUT" and end.is_active_output:
                    for socket in end.inputs:
                        if socket.identifier == output.identifier:
                            return self.value(socket, depth + 1)
        if t == "BLACKBODY" and not node.inputs[0].is_linked:
            from material_inputs import blackbody

            return np.asarray(blackbody(read(0)), np.float32)
        if t == "MIX" and node.data_type == "FLOAT":
            f = np.clip(read(0), 0, 1) if node.clamp_factor else read(0)
            v = read(2) * (1 - f) + read(3) * f
            return np.clip(v, 0, 1) if node.clamp_result else v
        if t == "ADD_SHADER":
            return read(0) + read(1)
        if t == "BACKGROUND":
            return read(0) * np.asarray(read(1))[..., None]
        if t in {"MIX_SHADER", "MIX_RGB"} or (t == "MIX" and node.data_type == "RGBA"):
            f = factor(0) if t != "MIX" or node.clamp_factor else np.asarray(read(0))[..., None]
            mode = "MIX" if t == "MIX_SHADER" else node.blend_type
            a, b = (6, 7) if t == "MIX" else (1, 2)
            if mode == "MIX" and f.size == 1 and float(f.item()) in (0, 1):
                value = read(b if f.item() else a)
            else:
                left, right = read(a), read(b)
                if mode == "MULTIPLY":
                    right = left * right
                elif mode == "DIFFERENCE":
                    right = np.abs(left - right)
                elif mode == "ADD":
                    right = left + right
                elif mode == "SUBTRACT":
                    right = left - right
                elif mode == "OVERLAY":
                    right = np.where(left < 0.5, 2 * left * right, 1 - 2 * (1 - left) * (1 - right))
                elif mode == "SCREEN":
                    right = 1 - (1 - left) * (1 - right)
                elif mode == "LIGHTEN":
                    right = np.maximum(left, right)
                elif mode == "DARKEN":
                    right = np.minimum(left, right)
                elif mode != "MIX":
                    raise Unsupported(f"{label}: unsupported color mix {mode}")
                value = left * (1 - f) + right * f
            clamp = (t == "MIX" and node.clamp_result) or (t == "MIX_RGB" and node.use_clamp)
            return np.clip(value, 0, 1) if clamp else value
        if t == "SEPXYZ":
            return read(0)[..., "XYZ".index(output.name)]
        if t == "COMBXYZ":
            return np.stack(np.broadcast_arrays(read(0), read(1), read(2)), axis=-1)
        if t == "VECT_MATH":
            if node.operation == "ADD":
                return read(0) + read(1)
            if node.operation == "SUBTRACT":
                return read(0) - read(1)
            if node.operation == "MULTIPLY":
                return read(0) * read(1)
            if node.operation == "MULTIPLY_ADD":
                return read(0) * read(1) + read(2)
            if node.operation == "SCALE":
                return read(0) * np.asarray(read("Scale"))[..., None]
            if node.operation == "NORMALIZE":
                return unit(read(0))
            if node.operation == "DOT_PRODUCT":
                return (read(0) * read(1)).sum(axis=-1)
            if node.operation == "LENGTH":
                return np.linalg.norm(read(0), axis=-1)
        if t == "TEX_WHITE_NOISE":
            # The resampled map cannot reproduce per-camera-sample white
            # noise. Preserve the mean offset and all following operations.
            import fragments

            require(not fragments.strict, f"{label}: stochastic world input")
            self.issues.add(f"{label}: using mean white noise, background grain and edge softness may differ")
            return np.full(3, 0.5, np.float32) if output.name == "Color" else np.float32(0.5)
        if t == "NEW_GEOMETRY" and output.name == "Position":
            return self.direction
        if t == "NEW_GEOMETRY" and output.name == "Incoming":
            return -self.direction
        if (
            t == "MAP_RANGE"
            and node.data_type == "FLOAT"
            and node.interpolation_type in {"LINEAR", "SMOOTHSTEP", "SMOOTHERSTEP"}
        ):
            x, lo, hi, a, b = (read(i) for i in range(5))
            u = np.divide(
                x - lo,
                hi - lo,
                where=np.asarray(hi) != lo,
                out=np.zeros(np.broadcast(x, lo, hi).shape, np.float32),
            )
            if node.clamp or node.interpolation_type != "LINEAR":
                u = np.clip(u, 0, 1)
            if node.interpolation_type == "SMOOTHSTEP":
                u = u * u * (3 - 2 * u)
            if node.interpolation_type == "SMOOTHERSTEP":
                u = u**3 * (10 + u * (6 * u - 15))
            return a + (b - a) * u
        if t == "HUE_SAT" and not any(s.is_linked for s in node.inputs[:4]):
            return hue_sat(read(4), read(0), read(1), read(2), read(3))
        if t == "VALTORGB" and output.name == "Color":
            return ramp_color(node.color_ramp, read(0))
        if t == "TEX_COORD" and output.name == "Object" and node.object:
            # For a background hit Cycles uses the ray direction as the
            # shading *position*. A referenced object therefore translates
            # the point as well as rotating and scaling it.
            obj = node.object
            try:
                inverse = np.linalg.inv(np.asarray(obj.matrix_world, np.float64))
            except np.linalg.LinAlgError as error:
                raise Unsupported(f"{label} / {obj.name}: singular world coordinate transform") from error
            require(np.isfinite(inverse).all(), f"{label} / {obj.name}: invalid world coordinate transform")
            transform = inverse.astype(np.float32)
            return self.direction @ transform[:3, :3].T + transform[:3, 3]
        if t == "TEX_COORD" and not node.object and not node.from_instancer:
            if output.name == "Camera":
                if self.check_only:
                    return self.direction
                return (self.direction @ self.camera[0]) * np.array([1, 1, -1], np.float32)
            if output.name == "Window":
                if self.primary:
                    self.screen = self.separate = True
                    if self.uv is not None:
                        return self.uv
                if self.check_only:
                    return self.direction
                if self.ortho and not self.primary:
                    self.issues.add(f"{node.name}.Window: indirect orthographic rays use the frame center")
                    return np.array([0.5, 0.5, 0.0], np.float32)
                return window(self.direction, self.camera)
            if output.name in {"Object", "Generated"}:
                return self.direction
        if t == "MAPPING" and node.vector_type in {"POINT", "VECTOR", "TEXTURE"}:
            from mathutils import Euler

            require(not node.inputs[2].is_linked, f"{label}: linked world rotation")
            matrix = np.asarray(Euler(node.inputs[2].default_value).to_matrix(), np.float32)
            if node.vector_type == "TEXTURE":
                scaled = (read(0) - read(1)) @ matrix
                scale = read(3)
                return np.divide(
                    scaled,
                    scale,
                    where=scale != 0,
                    out=np.zeros(np.broadcast(scaled, scale).shape, np.float32),
                )
            loc = read(1) if node.vector_type == "POINT" else 0
            return (read(0) * read(3)) @ matrix.T + loc
        if (
            t == "TEX_NOISE"
            and output.type in {"RGBA", "VALUE"}
            and node.noise_dimensions == "3D"
            and node.noise_type == "FBM"
        ):
            from displacement_values import noise

            controls = ("Scale", "Detail", "Roughness", "Lacunarity", "Distortion")
            require(not any(node.inputs[k].is_linked for k in controls), f"{label}: linked noise controls")
            points = read(0) if node.inputs[0].is_linked else self.direction
            self.procedural = True
            args = [read(k) for k in controls]

            def channel(seed):
                return noise(points.reshape(-1, 3), *args, node.normalize, seed).reshape(points.shape[:-1])

            if output.type == "VALUE":
                return channel(None)
            return np.stack([channel(seed) for seed in (None, 3, 4)], axis=-1)
        if t == "TEX_SKY":
            direction = unit(read(0)) if node.inputs[0].is_linked else self.direction
            if node.sky_type not in {
                "PREETHAM",
                "HOSEK_WILKIE",
                "SINGLE_SCATTERING",
                "MULTIPLE_SCATTERING",
            }:
                raise Unsupported(f"{label}: unsupported sky {node.sky_type}")
            if self.check_only:
                return direction
            if node.sky_type == "PREETHAM":
                return preetham(direction, node.sun_direction, node.turbidity)
            from atmosphere import SkyAtmosphere, hosek

            if node.sky_type == "HOSEK_WILKIE":
                return hosek(direction, node)
            if node not in self.skies:
                self.skies[node] = SkyAtmosphere(node)
                method = (
                    "angular mean multiple scattering"
                    if node.sky_type == "MULTIPLE_SCATTERING"
                    else "spectral single scattering"
                )
                if self.skies[node].tabulated:
                    method = "interpolated sky field"
                self.issues.add(f"{label}: {method} and filtered solar disc are approximate")
            return self.skies[node].radiance(direction)
        if t == "TEX_ENVIRONMENT" and output.name == "Color":
            require(
                node.image
                and node.projection in {"EQUIRECTANGULAR", "MIRROR_BALL"}
                and node.interpolation in {"Linear", "Cubic", "Closest", "Smart"},
                f"{label}: unsupported environment projection or filter",
            )
            direction = unit(read(0)) if node.inputs[0].is_linked else self.direction
            if self.check_only:
                return direction
            if node.image not in self.images:
                if not all(node.image.size):
                    import fragments

                    issue = f"{label}: missing world image {node.image.name}"
                    require(not fragments.strict, issue)
                    self.issues.add(f"{issue}, using Cycles missing-texture magenta")
                    self.images[node.image] = np.array([[[1, 0, 1]]], dtype=np.float32)
                else:
                    self.images[node.image] = read_image(node.image)
            u = 0.5 - np.arctan2(direction[..., 1], direction[..., 0]) / math.tau
            v = 0.5 + np.arcsin(np.clip(direction[..., 2], -1, 1)) / math.pi
            if node.projection == "MIRROR_BALL":
                q = direction.copy()
                q[..., 1] -= 1
                q = unit(q)
                u, v = 0.5 + 0.5 * q[..., 0], 0.5 + 0.5 * q[..., 2]
            return filter_environment(self.images[node.image], np.stack((u, v), axis=-1), node.interpolation)
        if t == "TEX_IMAGE" and output.name == "Color":
            require(
                node.image
                and node.projection == "FLAT"
                and node.extension == "REPEAT"
                and node.interpolation == "Linear"
                and node.inputs[0].is_linked,
                f"{label}: expected mapped flat, repeating image with linear filtering",
            )
            if self.check_only:
                return read(0)
            if node.image not in self.images:
                self.images[node.image] = read_image(node.image)
            return repeat_image(self.images[node.image], read(0))
        if t == "TEX_GRADIENT":
            v = read(0) if node.inputs[0].is_linked else self.direction
            x = np.clip(v[..., 0], 0, 1)
            if node.gradient_type == "QUADRATIC_SPHERE":
                f = np.maximum(1 - np.linalg.norm(v, axis=-1), 0) ** 2
            elif node.gradient_type == "SPHERICAL":
                f = np.maximum(1 - np.linalg.norm(v, axis=-1), 0)
            elif node.gradient_type == "QUADRATIC":
                f = x * x
            elif node.gradient_type == "DIAGONAL":
                f = np.clip((v[..., 0] + v[..., 1]) * 0.5, 0, 1)
            elif node.gradient_type == "RADIAL":
                f = np.arctan2(v[..., 1], v[..., 0]) / math.tau + 0.5
            elif node.gradient_type == "EASING":
                f = x * x * (3 - 2 * x)
            elif node.gradient_type == "LINEAR":
                f = x
            else:
                raise Unsupported(f"{label}: unsupported world gradient {node.gradient_type}")
            return np.repeat(f[..., None], 3, axis=-1) if output.type == "RGBA" else f
        raise Unsupported(f"{label}.{output.name}: unsupported directional world input")

    def validate(self, socket):
        self.check_only = True
        self.direction = directions(0, 1, 1, 1)
        for self.primary in (False, True):
            self.cache = {}
            self.value(socket)
        self.check_only = self.primary = False

    def export_map(self, socket, path, screen):
        # Constant branches (often a flat camera background) need one texel.
        width, height = (512, 256) if self.procedural and not self.skies else (2048, 1024)
        if width == 512:
            self.issues.add("procedural world noise resampled at 512 x 256, fine lighting detail can differ")
        with path.open("wb") as data:
            for start in range(0, height, 64):
                self.cache = {}
                if screen:
                    basis, bounds = self.camera
                    u = (np.arange(width) + 0.5) / width
                    v = 1 - (np.arange(start, start + 64)[:, None] + 0.5) / height
                    self.uv = np.stack(np.broadcast_arrays(u, v, 0.0), axis=-1).astype(np.float32)
                    plane = bounds[:2] + (bounds[2:] - bounds[:2]) * self.uv[..., :2]
                    self.direction = np.broadcast_to(-basis[:, 2], self.uv.shape)
                    if not self.ortho:
                        self.direction = unit(self.direction + plane @ basis[:, :2].T)
                else:
                    self.direction = directions(start, start + 64, width, height)
                rgb = np.asarray(self.value(socket), dtype="<f4")
                require(np.isfinite(rgb).all(), "nonfinite directional world radiance")
                rgb.tofile(data)
                if rgb.shape == (3,):
                    return [1, 1]
                require(rgb.shape == self.direction.shape, "unexpected world channel count")
        return [width, height]

    def export(self, socket, folder, metadata=None):
        self.validate(socket)
        lighting = self.export_map(socket, folder / "world.rgb", False)
        if self.separate:
            require(metadata is not None, "missing camera environment destination")
            self.primary = True
            size = self.export_map(socket, folder / "camera-world.rgb", self.screen)
            metadata["camera_environment"] = [*size, int(self.screen)]
        return [0.0] * 3, lighting


def unit(v):
    return v / np.maximum(np.linalg.norm(v, axis=-1, keepdims=True), 1e-20)


def hue_sat(rgb, hue, saturation, value, factor):
    # HSV rotation on scene-linear RGB, preserving HDR values.
    peak = rgb.max(axis=-1, keepdims=True)
    span = peak - rgb.min(axis=-1, keepdims=True)
    d = (np.roll(rgb, -1, axis=-1) - np.roll(rgb, 1, axis=-1)) / np.maximum(span, 1e-20)
    h = np.take_along_axis(d + [0, 2, 4], rgb.argmax(axis=-1)[..., None], axis=-1)
    h = h + (hue - 0.5) * 6
    weight = np.clip(np.abs((h + [0, 4, 2]) % 6 - 3) - 1, 0, 1)
    changed = value * (peak - np.minimum(peak, span * saturation) * (1 - weight))
    return np.maximum(rgb + (changed - rgb) * factor, 0)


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
        and 0 < w * h <= 33_554_432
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


def repeat_image(rgb, uv, poles=False):
    h, w = rgb.shape[:2]
    xy = uv[..., :2] * [w, h] - 0.5
    base = np.floor(xy).astype(np.int64)
    u, v = np.moveaxis(xy - base, -1, 0)[..., None]
    x, y = np.moveaxis(base, -1, 0)

    def row(i):
        return (1 - u) * rgb[i, x % w] + u * rgb[i, (x + 1) % w]

    if poles:
        return (1 - v) * row(np.clip(y, 0, h - 1)) + v * row(np.clip(y + 1, 0, h - 1))
    return (1 - v) * row(y % h) + v * row((y + 1) % h)


def filter_environment(rgb, uv, mode):
    """Wrap at the longitude seam and extend at each pole."""
    if mode == "Linear":
        return repeat_image(rgb, uv, poles=True)
    h, w = rgb.shape[:2]
    if mode == "Closest":
        x, y = np.moveaxis(np.floor(uv * [w, h]).astype(np.int64), -1, 0)
        return rgb[y.clip(0, h - 1), x % w]
    pos = uv * [w, h] - 0.5
    base = np.floor(pos).astype(np.int64)
    x, y = np.moveaxis(base, -1, 0)
    u, v = np.moveaxis(pos - base, -1, 0)

    def cubic(t):
        return (
            (1 - t) ** 3 / 6,
            (3 * t**3 - 6 * t * t + 4) / 6,
            (-3 * t**3 + 3 * t * t + 3 * t + 1) / 6,
            t**3 / 6,
        )

    wx = cubic(u)
    result = np.zeros((*x.shape, 3), dtype=np.float32)
    for j, wy in enumerate(cubic(v)):
        iy = (y + j - 1).clip(0, h - 1)
        for i, weight in enumerate(wx):
            result += rgb[iy, (x + i - 1) % w] * (wy * weight)[..., None]
    return result
