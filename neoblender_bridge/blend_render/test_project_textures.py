"""CPU checks for the project texture domains, without loading Blender."""

import sys
import unittest
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "bench" / "huge" / "bridge"))
try:
    from directional_world import directions, preetham, repeat_image, window
    from displacement_values import noise
    from node_graph import pointiness
finally:
    sys.path.pop(0)


class TextureTests(unittest.TestCase):
    def test_world_object_applies_the_inverse_affine_matrix_to_ray_positions(self):
        from directional_world import WorldGraph
        from types import SimpleNamespace

        graph = WorldGraph(None)
        graph.direction = np.eye(3, dtype=np.float32)
        mat = [[0, -2, 0, 3], [2, 0, 0, -1], [0, 0, 1, 0], [0, 0, 0, 1]]
        obj = SimpleNamespace(name="Frame", matrix_world=mat)
        coord = SimpleNamespace(type="TEX_COORD", name="Coordinates", object=obj)
        sampled = graph.evaluate(coord, SimpleNamespace(name="Object"), 0)
        np.testing.assert_array_equal(sampled, [[0.5, 1, 0], [1, 1.5, 0], [0.5, 1.5, 1]])

    def test_project_weld_preserves_pointiness_and_reduction_order(self):
        rng = np.random.default_rng(987)
        points = rng.integers(-3, 4, (200, 3)).astype(np.float32)
        points[0] = [0, -0.0, 0]
        points[1] = [-0.0, 0, 0]
        normals = rng.normal(size=points.shape).astype(np.float32)
        edges = rng.integers(0, len(points), (500, 2), dtype=np.int32)
        for pairs in (edges[:0], edges, np.vstack([edges, edges[:, ::-1]])):
            np.testing.assert_array_equal(
                pointiness(points, normals, pairs, project=True),
                pointiness(points, normals, pairs),
            )

    def test_displacement_matches_noise_texture_factor(self):
        # Blender 5.3 Noise Texture evaluated on four points in a geometry
        # node tree, with and without distortion. Include negative cells.
        p = np.array([[0, 0, 0], [0.21, 0.52, 0.87], [-0.25, 1.34, -0.67], [0.6, 0.5, 0.789]], np.float32)
        for detail, distortion, expected in [
            (2.5, 0, [0.5, 0.5800426, 0.59606588, 0.5281077]),
            (4, 0.2, [0.47702748, 0.56980908, 0.56491417, 0.48390436]),
            (2, 1, [0.43717855, 0.51218271, 0.58930552, 0.42423606]),
        ]:
            result = noise(p, 5, detail, 0.5, 2, distortion, True)
            np.testing.assert_allclose(result[:, 0], expected, atol=2e-6)

    def test_direction_grid_and_sky(self):
        v = directions(0, 16, 32, 16)
        self.assertTrue((v[0, :, 2] > 0).all() and (v[-1, :, 2] < 0).all())
        self.assertTrue((v[:, :16, 1] > 0).all())
        np.testing.assert_allclose(np.linalg.norm(v, axis=-1), 1, atol=1e-6)
        sky = preetham(v, [0, 0, 1], 3)
        self.assertTrue(np.isfinite(sky).all() and sky.max() > 0)
        np.testing.assert_allclose(sky, sky[:, ::-1], atol=1e-5)

    def test_world_mapping_preserves_roll_and_sensor_shift(self):
        camera = (np.array([[0, -1, 0], [1, 0, 0], [0, 0, 1]]), np.array([0, -1, 2, 1]))
        xy = window(np.array([[0, 1, -1], [1, 0, -1]]), camera)
        np.testing.assert_allclose(xy, [[0.5, 0.5, 0], [0, 0, 0]])

    def test_repeat_interpolates_across_image_seam(self):
        rgb = np.array([[[1, 0, 0], [0, 0, 1]]], np.float32)
        uv = np.array([[0, 0], [-0.25, 0], [1.25, 0]])
        np.testing.assert_allclose(repeat_image(rgb, uv), [[0.5, 0, 0.5], [0, 0, 1], [1, 0, 0]])
