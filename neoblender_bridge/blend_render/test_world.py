"""Numerical tests for the world texture consumed directly by Metal."""

import math
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace as Stub

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "bench" / "huge" / "bridge"))
try:
    from world import orient, radiance, rotation
    from directional_world import WorldGraph
finally:
    sys.path.pop(0)


class WorldTests(unittest.TestCase):
    def test_object_space_background_transforms_the_hit_position(self):
        graph = WorldGraph(None)
        graph.direction = np.array([[1, 0, 0], [0, 0, -1]], np.float32)
        basis = [[0, -2, 0, 1], [4, 0, 0, 2], [0, 0, 1, -1], [0, 0, 0, 1]]
        node = Stub(name="Coordinates", type="TEX_COORD", object=Stub(name="Guide", matrix_world=basis))
        out = Stub(name="Object")
        np.testing.assert_allclose(graph.evaluate(node, out, 0), [[-0.5, 0, 1], [-0.5, 0.5, 0]])
        node.object.matrix_world = np.zeros((4, 4))
        with self.assertRaisesRegex(ValueError, "Guide"):
            graph.evaluate(node, out, 0)

    def test_rows_and_longitude_wrap(self):
        img = np.arange(24, dtype=np.float32).reshape(2, 4, 3)
        np.testing.assert_equal(orient(img, math.pi / 2, 1, None), img[::-1, [3, 0, 1, 2]])
        half = 0.5 * (img[::-1] + img[::-1, [1, 2, 3, 0]])
        np.testing.assert_equal(orient(img, -math.pi / 4, 1, None), half)

    def test_cap_precedes_exposure_and_preserves_chromaticity(self):
        img = np.array([[[12.0, 3.0, 6.0], [0.0, 0.0, 0.0], [2.0, 1.0, 0.25]]])
        np.testing.assert_equal(orient(img, 0, 2, 4), [[[8, 2, 4], [0, 0, 0], [4, 2, 0.5]]])

    def test_no_world_and_constant_world_are_different(self):
        self.assertEqual(radiance(None, None), ([0, 0, 0], None))
        world = Stub(node_tree=None, color=(0.1, 0.5, 0.7))
        self.assertEqual(radiance(world, None), ([0.1, 0.5, 0.7], None))

    def test_reject_live_unsupported_vector_with_node_name(self):
        node = Stub(type="NOISE", name="Wind distortion", mute=False)
        tex = Stub(
            inputs=[Stub(is_linked=True, node=Stub(name="Sky"), name="Vector", links=[Stub(from_node=node)])]
        )
        with self.assertRaisesRegex(ValueError, "Wind distortion .*Sky.Vector"):
            rotation(tex)
