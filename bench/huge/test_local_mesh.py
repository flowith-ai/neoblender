"""Numerical checks for the project reader, without Blender."""
import sys
import tempfile
import unittest
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "first_frame"))
from bulk_mesh import Curvature, write_local


class PackedMesh(unittest.TestCase):
    def test_split_normals_uv_and_block_boundary(self):
        rng = np.random.default_rng(7)
        p, normals = rng.random((130, 3), dtype=np.float32), rng.random((256, 3), dtype=np.float32)
        cn = rng.integers(0, len(p), len(normals), dtype=np.int32)
        ids = rng.integers(0, len(cn), 3 * ((1 << 17) + 5), dtype=np.int32)
        uv = rng.random((len(ids), 2), dtype=np.float32)
        with tempfile.TemporaryFile() as out:
            write_local(out, p, cn, normals, ids, uv)
            out.seek(0)
            self.assertEqual(out.read(), np.column_stack([p[cn[ids]], normals[ids], uv]).astype("<f4").tobytes())

    def test_welding_depends_on_all_three_evaluated_streams(self):
        calls = []

        def compute(p, n, e, project=False):
            self.assertTrue(project)
            calls.append(1)
            return np.zeros(len(p), dtype=np.float64)

        memo = Curvature()
        inputs = [np.zeros((8192, 3), np.float32), np.ones((8192, 3), np.float32),
                  np.zeros((8, 2), np.int32)]
        first = memo.evaluate(compute, *inputs)
        self.assertIs(memo.evaluate(compute, *(a.copy() for a in inputs)), first)
        for a in inputs:
            a[-1, -1] += 1
            self.assertIsNot(memo.evaluate(compute, *inputs), first)
        self.assertEqual(len(calls), 4)
        memo.remaining = 0
        inputs[0][0, 0] = -2
        for _ in range(2):
            memo.evaluate(compute, *inputs)
        self.assertEqual(len(calls), 6)
