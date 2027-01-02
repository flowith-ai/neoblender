import unittest
from types import SimpleNamespace as Stub

import numpy as np
from fallback_camera import fit, render_window


class Framing(unittest.TestCase):
    def test_off_origin_small_geometry_and_portrait_gate(self):
        for scale in (0.01, 10):
            box = np.array([[100, 50, 2], [110, 52, 6]]) * scale
            for x, y in [(0.36, 0.18), (0.14, 0.36)]:
                center, margin, depth = fit(box, x, y)
                np.testing.assert_allclose(center, np.mean(box, axis=0))
                self.assertAlmostEqual(depth, 2 * scale)
                coverage = (box[1, :2] - center[:2]) / (margin * np.array([x, y]))
                self.assertAlmostEqual(max(coverage), 1 / 1.1)

    def test_render_border_rounds_edges_separately_and_flips_y(self):
        r = Stub(
            border_min_x=0.32559,
            border_min_y=0.25,
            border_max_x=0.62582,
            border_max_y=1.0,
        )
        self.assertEqual(render_window(r, 455, 256), (148, 0, 136, 192))
        r.border_max_x = r.border_min_x
        with self.assertRaises(ValueError):
            render_window(r, 455, 256)
