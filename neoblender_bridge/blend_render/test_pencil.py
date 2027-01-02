"""Geometry checks that do not require a Blender interpreter."""

import importlib.util
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import numpy as np

spec = importlib.util.spec_from_file_location("pencil", Path(__file__).with_name("pencil.py"))
pencil = importlib.util.module_from_spec(spec)
with patch.dict(
    sys.modules,
    {
        "bpy": SimpleNamespace(),
        "mathutils": SimpleNamespace(Vector=None),
        "mathutils.geometry": SimpleNamespace(tessellate_polygon=None),
    },
):
    spec.loader.exec_module(pencil)


class Drawing(unittest.TestCase):
    def test_textured_ribbon_has_continuous_uv_even_on_the_closing_segment(self):
        points = np.array([[0, 0, 0], [3, 0, 0], [3, 4, 0]], np.float32)
        args = (points, np.ones(3), np.array([0, 0, 1]), True)
        textured = pencil.strip(*args, (0.25, 1))
        np.testing.assert_allclose(textured[:, :3], pencil.strip(*args))
        np.testing.assert_allclose(textured[::6, 3:], [[1, 0], [1.75, 0], [2.75, 0]])
        np.testing.assert_allclose(textured[-1, 3:], [4, 1])

    def test_2d_order_ignores_depth_inside_a_drawing_but_preserves_projection(self):
        transform = SimpleNamespace(inverted_safe=lambda: np.eye(4))
        obj = SimpleNamespace(matrix_world=np.eye(4))
        for mode in ("ORTHO", "PERSP"):
            camera = SimpleNamespace(matrix_world=transform, data=SimpleNamespace(type=mode))
            pts = np.asarray([[1, 0, -2, 0], [1, 2, -5, 1], [-1, 1, -3, 2]], float)

            def project():
                return pts[:, :2] / (pts[:, 2:3] if mode == "PERSP" else 1)

            before = project()
            pencil.order_layers({0: [pts]}, obj, camera)
            self.assertTrue(np.all(np.diff(pts[:, 2]) > 0))
            np.testing.assert_allclose(project(), before)
