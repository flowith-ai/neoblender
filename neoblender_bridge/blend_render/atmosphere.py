"""Scene-linear sky models with an optional precomputed angular field."""

import math

import numpy as np
from hosek import sky_rows
from node_graph import SPECTRUM


def hosek(direction, node):
    """Use the same Hosek-Wilkie XYZ tables as the material VM."""
    sun, a, b, c, d, e, f, g, h, i, scale = np.asarray(sky_rows(node))[:, :3]
    z = np.maximum(direction[..., 2:], 0.001)
    mu = np.clip(direction @ sun, -1, 1)[..., None]
    mie = (1 + mu**2) / np.maximum(1 + i**2 - 2 * i * mu, 1e-8) ** 1.5
    gradient = 1 + a * np.exp(b / (z + 0.01))
    xyz = scale * gradient * (c + d * np.exp(e * np.arccos(mu)) + f * mu**2 + g * mie + h * np.sqrt(z))
    return np.maximum(
        xyz
        @ np.array(
            [
                [3.240970, -0.969244, 0.055630],
                [-1.537383, 1.875968, -0.203977],
                [-0.498611, 0.041555, 1.056972],
            ]
        ),
        0,
    )


# Kilometres. Use 20 nm samples of the existing CIE 1931 matching functions.
# Band-integrated solar irradiance and vertical optical depths are calibrated
# against an empty atmosphere and pure molecular / aerosol test skies.
EARTH = 6360.0
TOP = EARTH + 60
SOLAR = np.array([204.9, 179.8, 167.5])
WAVELENGTH = np.arange(380, 781, 20)
# Weight the bands by the 5778 K black-body spectrum, then normalize
# each channel to its top-of-atmosphere irradiance.
RESPONSE = SPECTRUM[::4] * ((550 / WAVELENGTH) ** 5 / np.expm1(2490 / WAVELENGTH))[:, None]
RESPONSE = RESPONSE * (SOLAR / RESPONSE.sum(axis=0))
GAUSS, WEIGHTS = np.polynomial.legendre.leggauss(8)


def distance(r, mu):
    """Distance to the atmosphere boundary for a ray starting at radius r."""
    return np.sqrt((r * mu) ** 2 + (TOP - r) * (TOP + r)) - r * mu


def altitude(r, mu, t):
    return np.sqrt(r**2 + t * (t + 2 * r * mu)) - EARTH


def profiles(h):
    return np.stack((np.exp(-h / 8), np.exp(-h / 1.2), np.maximum(0, 1 - np.abs(h - 25) / 15)), axis=-1)


class SkyAtmosphere:
    """Integrate a spherical atmosphere along eye and solar paths.

    Tabulate one symmetric half of the dome in relative azimuth, using
    quadratic elevation spacing to resolve long paths near the horizon.
    The small, much brighter solar disc is integrated separately.
    """

    def __init__(self, node):
        self.multiple = getattr(node, "sky_type", "") == "MULTIPLE_SCATTERING"
        self.radius = EARTH + max(0, node.altitude * 0.001)
        self.elevation = node.sun_elevation
        self.azimuth = math.pi / 2 - node.sun_rotation
        self.coefficients = np.array(
            [
                0.100 * (550 / WAVELENGTH) ** 4.04 * node.air_density / 8,
                np.full(len(WAVELENGTH), 0.0264 * node.aerosol_density / 1.2),
                (0.031 * np.exp(-(((WAVELENGTH - 595) / 80) ** 2))) * node.ozone_density / 15,
            ]
        )
        self.aerosol_albedo = 1.0 if self.multiple else 1 / 1.2
        self.response = RESPONSE
        if self.multiple:
            # Effective RGB optical depths from pure-component calibration
            # (a solar spectrum and attenuation, independent of scene content).
            self.coefficients = np.array(
                [
                    np.array([0.043, 0.103, 0.257]) * node.air_density / 8,
                    np.array([0.012, 0.015, 0.021]) * node.aerosol_density / 1.2,
                    np.array([0.039, 0.032, 0.001]) * node.ozone_density / 15,
                ]
            )
            self.response = np.diag([224.5, 206.0, 188.0])
        self.disc = node.sun_size / 2 if node.sun_disc and node.sun_intensity > 0 else 0
        self.horizon = -math.acos(EARTH / self.radius)
        if self.disc:
            edge = self.elevation + np.array([-self.disc, self.disc])
            attenuation = self.transmission(self.radius, np.sin(np.maximum(edge, self.horizon)), disc=True)
            self.sun = (
                node.sun_intensity
                * (attenuation @ self.response)
                / (4 * math.pi * math.sin(self.disc / 2) ** 2)
            )
        import sky_field

        self.rows = sky_field.ROWS
        self.cols = sky_field.COLS
        self.sky = None
        if getattr(node, "sky_type", None) == "SINGLE_SCATTERING":
            self.sky = sky_field.tables.get(sky_field.key(node))
        self.tabulated = self.sky is not None
        if not self.tabulated:
            self.sky = self.integrate()

    def transmission(self, r, mu, disc=False):
        half = distance(r, mu) * 0.5
        h = altitude(np.asarray(r)[..., None], mu[..., None], half[..., None] * (1 + GAUSS))
        density = profiles(np.maximum(0, h))
        columns = np.einsum("...ij,i->...j", density, WEIGHTS) * half[..., None]
        # The separate solar disc uses air and aerosols only.
        if disc and not self.multiple:
            columns[..., 2] = 0
        return np.exp(-columns @ self.coefficients)

    def diffuse_field(self):
        """Diffuse incident radiance by altitude, in units of solar irradiance.

        Integrate up and down through a stratified column in eight directions.
        Higher orders use the angular mean as an isotropic source. Use a
        Lambertian ground boundary and no incoming light at the top.
        """
        edges = np.linspace(0, 1, 49) ** 2 * (TOP - EARTH)
        heights = (edges[1:] + edges[:-1]) / 2
        coeff = profiles(heights)[..., None] * self.coefficients
        tau = coeff.sum(axis=1) * np.diff(edges)[:, None]
        albedo = (coeff[:, 0] + coeff[:, 1] * self.aerosol_albedo) / np.maximum(1e-12, coeff.sum(axis=1))
        mu = math.sin(self.elevation)
        direct = self.transmission(EARTH + heights, np.full_like(heights, mu))
        direct[mu < -np.sqrt(1 - (EARTH / (EARTH + heights)) ** 2)] = 0
        ground = max(mu, 0) * direct[0]
        field = np.zeros_like(direct)
        for _ in range(5):
            source = albedo * (field + direct / (4 * math.pi))
            result = np.zeros_like(field)
            irradiance = ground.copy()
            for cosine, weight in zip(GAUSS[::-1], WEIGHTS[::-1], strict=True):
                down = cosine > 0
                light = np.zeros(3) if down else 0.2 * irradiance / math.pi
                half = np.exp(-tau / (2 * abs(cosine)))
                for i in reversed(range(len(heights))) if down else range(len(heights)):
                    mid = source[i] + half[i] * (light - source[i])
                    result[i] += 0.5 * weight * mid
                    light = source[i] + half[i] * (mid - source[i])
                if down:
                    irradiance += (2 * math.pi * weight * cosine) * light
            field = result
        return heights, field

    def integrate(self):
        r = self.radius
        sun_z = math.sin(self.elevation)
        x = np.linspace(0, math.pi, self.cols + 1)
        y = np.linspace(0, 1, self.rows + 1)[:, None] ** 2 * (math.pi / 2)
        z = np.sin(y)
        mu = np.clip(sun_z * z + math.cos(self.elevation) * np.cos(y) * np.cos(x), -1, 1)
        # Rayleigh and Cornette-Shanks phase functions.
        rayleigh = (3 / (16 * math.pi)) * (1 + mu**2)
        g = 0.8 if self.multiple else 0.76
        mie = rayleigh * 2 * (1 - g**2) / ((2 + g**2) * (1 + g**2 - 2 * g * mu) ** 1.5)
        steps = 32
        length = distance(r, z) / steps
        accum = np.zeros((*mu.shape, len(self.response)))
        if self.multiple:
            heights, field = self.diffuse_field()
        depth = 0
        for k in range(steps):
            t = length * (k + 0.5)
            h = altitude(r, z, t)
            column = profiles(h) * length[..., None]
            tau = column @ self.coefficients
            solar_cos = (r * sun_z + t * mu) / (EARTH + h)
            lit = solar_cos > -np.sqrt(1 - (EARTH / (EARTH + h)) ** 2)
            light = self.transmission(EARTH + h, solar_cos)
            scattering = (
                rayleigh[..., None] * column[..., :1] * self.coefficients[0]
                + mie[..., None] * column[..., 1:2] * self.coefficients[1] * self.aerosol_albedo
            )
            source = lit[..., None] * light * scattering
            if self.multiple:
                diffuse = np.stack([np.interp(h, heights, band) for band in field.T], axis=-1)
                source += diffuse * (
                    column[..., :1] * self.coefficients[0]
                    + column[..., 1:2] * self.coefficients[1] * self.aerosol_albedo
                )
                accum += source * np.exp(-depth - 0.5 * tau)
            else:
                accum += source * np.exp(-depth - tau)
            depth = depth + tau
        return np.maximum(accum @ self.response, 0)

    def radiance(self, direction):
        el = np.arcsin(np.clip(direction[..., 2].astype(float), -1, 1))
        az = np.arctan2(direction[..., 1], direction[..., 0]) - self.azimuth
        x = np.abs((az + math.pi) % math.tau - math.pi) * (self.cols / math.pi)
        y = np.sqrt(np.maximum(el, 0) * (2 / math.pi)) * self.rows
        i = np.minimum(x.astype(int), self.cols - 1)
        j = np.minimum(y.astype(int), self.rows - 1)
        u, v = (x - i)[..., None], (y - j)[..., None]
        a = self.sky[j, i] * (1 - u) + self.sky[j, i + 1] * u
        b = self.sky[j + 1, i] * (1 - u) + self.sky[j + 1, i + 1] * u
        fade = np.clip(1 + el * 8 / math.pi, 0, 1) ** 3
        if self.multiple:
            fade = np.clip(1 + el / max(-self.horizon, 1e-5), 0, 1)
        sky = (a + v * (b - a)) * fade[..., None]
        if self.disc:
            sky += self.sun_radiance(az, el)
        return sky

    def sun_radiance(self, az, el):
        # Integrate partial coverage rather than dropping discs smaller
        # than a map texel. Filter only texels close to the Sun.
        pixel = math.pi / 1024
        se = self.elevation
        result = np.zeros((*el.shape, 3))
        near = np.sin(el) * math.sin(se) + np.cos(el) * math.cos(se) * np.cos(az) > math.cos(
            self.disc + pixel
        )
        if not near.any():
            return result
        n = min(64, max(4, math.ceil(6 * pixel / self.disc)))
        offsets = ((np.arange(n) + 0.5) / n - 0.5) * pixel
        row = np.zeros((near.sum(), 3))
        for dy in offsets:
            lat = el[near] + dy
            delta = az[near, None] + offsets
            chord = np.sin((lat - se) / 2)[:, None] ** 2
            chord = chord + (np.cos(lat) * math.cos(se))[:, None] * np.sin(delta / 2) ** 2
            t = chord / math.sin(self.disc / 2) ** 2
            limb = np.where(t < 1, 0.4 + 0.6 * np.sqrt(np.maximum(0, 1 - t)), 0)
            blend = np.clip(0.5 + (lat - se) / (2 * self.disc), 0, 1)
            color = self.sun[0] + blend[:, None] * (self.sun[1] - self.sun[0])
            row += color * (limb.mean(axis=-1) * (lat > self.horizon))[:, None]
        result[near] = row / n
        return result
