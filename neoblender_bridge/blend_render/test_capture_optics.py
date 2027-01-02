"""Blender-independent tests for camera exposure and radiance lookup."""

import sys
import unittest
from pathlib import Path
from types import SimpleNamespace

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "bench" / "huge" / "bridge"))
try:
    from atmosphere import SkyAtmosphere, hosek
    from directional_world import directions, hue_sat, repeat_image
    from displacement_values import cells, texture
    from generated_coords import island_colors, object_random
    from lamp_texture import jitter4, smooth_distance
    from light_links import Receivers
    from light_range import area_spread
    from shutter import schedule
finally:
    sys.path.pop(0)


class ExposureTests(unittest.TestCase):
    def test_positions_and_nonuniform_exposure(self):
        for pos, start in (("START", 0.0), ("CENTER", -0.25), ("END", -0.5)):
            steps = schedule(4, 0.5, pos, [1, 1])
            np.testing.assert_allclose([s["offset"] for s in steps], start + (np.arange(4) + 0.5) / 8)
        rising = schedule(8, 1, "START", np.linspace(0, 1, 257))
        np.testing.assert_allclose(
            [s["offset"] for s in rising], np.sqrt((np.arange(8) + 0.5) / 8), atol=2e-5
        )
        with self.assertRaisesRegex(ValueError, "empty shutter"):
            schedule(2, 1, "END", [0, 0, 0])

    def test_object_random_matches_linear_emission(self):
        # Blender 5.3, Object Info.Random connected directly to Emission.
        for name, expected in [("Cube", 0.31314194), ("Panel.001", 0.0781503), ("立方体", 0.45130032)]:
            self.assertAlmostEqual(object_random(name), expected, places=6)

    def test_light_links_with_both_default_policies(self):
        plain, lit = (SimpleNamespace(name_full=n) for n in ("plain", "lit"))

        def lamp(state):
            entry = SimpleNamespace(light_linking=SimpleNamespace(link_state=state))
            group = SimpleNamespace(
                name_full=state,
                children=[],
                collection_children=[],
                objects=[lit],
                collection_objects=[entry],
            )
            return SimpleNamespace(
                type="LIGHT",
                light_linking=SimpleNamespace(receiver_collection=group, blocker_collection=None),
            )

        a, b = lamp("INCLUDE"), lamp("EXCLUDE")
        links = Receivers([a, b], set())
        self.assertEqual(links.mask(plain), links.lamp(a))
        self.assertEqual(links.mask(lit), links.lamp(b))

    def test_temporal_budget_is_exact(self):
        for samples in (2, 17, 33, 115, 8192):
            plan = schedule(samples, 1, "CENTER", [1, 1])
            self.assertEqual(sum(s["samples"] for s in plan), samples)
            self.assertLessEqual(len(plan), 32)
            self.assertAlmostEqual(sum(s["samples"] * s["offset"] for s in plan), 0.0)
            self.assertTrue(all(s["samples"] >= 1 and -0.5 < s["offset"] < 0.5 for s in plan))

    def test_area_grid_preserves_total_power(self):
        self.assertEqual(area_spread(np.pi), (0, 0, 0))
        self.assertEqual(area_spread(0), (0, 0, -1))
        for half in (0.0001, 0.2, 0.8, 1.5):
            slope, gain, marker = area_spread(2 * half)
            self.assertLess(marker, 0)
            theta = (np.arange(1000) + 0.5) * (half / 1000)
            power = (slope - np.tan(theta)) * gain * np.sin(2 * theta)
            self.assertAlmostEqual(float(half * power.mean()), 1, places=5)

    def test_reversed_displacement_range(self):
        node = SimpleNamespace(
            name="range", type="MAP_RANGE", data_type="FLOAT", interpolation_type="SMOOTHSTEP", clamp=True
        )
        values = [np.array([[x]], dtype=float) for x in (0.75, 1, 0, -1, 3)]
        self.assertAlmostEqual(texture(node, None, values.__getitem__, None).item(), -0.375)
        values[1] = values[2]
        self.assertEqual(texture(node, None, values.__getitem__, None).item(), 0)

    def test_displacement_cell_distance(self):
        sites = np.array([[0, 0, 0], [0.75, 0.25, 1], [-1.75, 2.25, 3]], np.float32)
        np.testing.assert_allclose(cells(sites, 1, 0).ravel(), [0, np.sqrt(0.125), np.sqrt(0.125)])
        self.assertTrue(np.all(cells(sites, 2, 1) > 0))

    def test_environment_clamps_poles_and_wraps_seam(self):
        image = np.arange(12).reshape(2, 2, 3)
        uv = np.array([[0, 1], [1, 0], [0.75, 0.75]])
        actual = repeat_image(image, uv, poles=True)
        np.testing.assert_allclose(actual, [image[1].mean(axis=0), image[0].mean(axis=0), image[1, 1]])

    def test_hdr_color_rotation(self):
        red = np.array([[[4.0, 0.0, 0.0]]])
        np.testing.assert_allclose(hue_sat(red, 0.5 + 1 / 3, 1, 1, 1), [[[0, 4, 0]]], atol=1e-6)
        np.testing.assert_array_equal(hue_sat(red, 0.5, 0, 0.5, 1), [[[2, 2, 2]]])

    def test_analytic_sky_uses_ground_and_sun_direction(self):
        model = SimpleNamespace(sun_direction=[0.0, 0.8, 0.6], turbidity=2.2, ground_albedo=0.3)
        xyz = directions(0, 20, 40, 20)
        a = hosek(xyz, model)
        self.assertTrue(np.isfinite(a).all())
        self.assertGreater(a[6, 9].mean(), a[6, 29].mean())
        model.ground_albedo = 0
        self.assertFalse(np.allclose(a, hosek(xyz, model)))

    def test_enhanced_ozone_field_is_shared_only_by_equivalent_domes(self):
        from unittest.mock import patch
        import sky_field

        sky = SimpleNamespace(type="TEX_SKY", sky_type="SINGLE_SCATTERING",
                              name="Atmosphere", mute=False, outputs=[SimpleNamespace(is_linked=True)],
                              altitude=0, sun_elevation=0.4, sun_rotation=0, sun_disc=False,
                              air_density=1, aerosol_density=1, ozone_density=2)
        baseline = SimpleNamespace(**{**vars(sky), "ozone_density": 1})
        rotated = SimpleNamespace(**{**vars(sky), "sun_rotation": 1.2})
        scene = SimpleNamespace(world=SimpleNamespace(name="World", node_tree=SimpleNamespace(
            nodes=[baseline, sky, rotated])))
        pixels = np.ones((sky_field.ROWS + 1, sky_field.COLS + 1, 3))
        with patch.object(sky_field, "tables", {}), patch.object(sky_field, "sample", return_value=pixels) as bake:
            sky_field.prepare(scene, set())
            bake.assert_called_once_with(sky, sky_field.ROWS, sky_field.COLS)
            self.assertIs(SkyAtmosphere(rotated).sky, pixels)
            self.assertNotIn(sky_field.key(baseline), sky_field.tables)
            bake.side_effect = ValueError("unavailable")
            notes = set()
            sky_field.prepare(scene, notes)
            self.assertFalse(sky_field.tables)
            self.assertIn("World / World / Atmosphere", notes.pop())

    def test_atmosphere_ground_occlusion_and_disc_rotation(self):
        model = SimpleNamespace(
            altitude=0.0,
            sun_elevation=0.5,
            sun_rotation=0.0,
            air_density=0,
            aerosol_density=0,
            ozone_density=0,
            sun_size=0.01,
            sun_disc=True,
            sun_intensity=1,
        )
        view = np.array([[0, np.cos(0.5), np.sin(0.5)], [0, 0, -1], [np.cos(0.5), 0, np.sin(0.5)]])
        a = SkyAtmosphere(model).radiance(view)
        self.assertGreater(a[0].min(), 1e6)
        np.testing.assert_array_equal(a[1:], 0)
        model.sun_rotation = np.pi / 2
        b = SkyAtmosphere(model).radiance(view)
        np.testing.assert_allclose(b[2], a[0])
        np.testing.assert_array_equal(b[:2], 0)

    def test_multiple_scattering_includes_diffuse_radiance(self):
        model = SimpleNamespace(
            sky_type="MULTIPLE_SCATTERING",
            altitude=0.0,
            sun_elevation=np.pi / 3,
            sun_rotation=0.0,
            air_density=1,
            aerosol_density=1,
            ozone_density=1,
            sun_disc=False,
        )
        view = np.array([[0.0, 0.0, 1.0], [0.0, 0.0, -1.0]])
        multi = SkyAtmosphere(model).radiance(view)
        # Empty world, 60 degree elevation, Blender 5.3 scene-linear zenith.
        np.testing.assert_allclose(multi[0], [1.90, 3.39, 6.39], rtol=0.18)
        np.testing.assert_array_equal(multi[1], 0)
        model.sky_type = "SINGLE_SCATTERING"
        self.assertGreater(multi[0, 2], SkyAtmosphere(model).radiance(view)[0, 2])

    def test_components_share_one_value_per_island(self):
        edges = np.array([[0, 2], [1, 3], [3, 2], [5, 4]])
        colors = island_colors(6, edges)
        self.assertTrue((colors[:4] == colors[0]).all())
        self.assertEqual(colors[4], colors[5])
        self.assertNotEqual(colors[0], colors[5])

    def test_four_dimensional_distance(self):
        sites = np.array([[2, -3, 5, 0], [2, -3, 5, 1]])
        self.assertFalse(np.array_equal(*jitter4(sites)))
        p = np.array([[0.25, 0.25, 0.25]])
        np.testing.assert_allclose(smooth_distance(p, 0.25, 1, 0, 0), [0.5])
