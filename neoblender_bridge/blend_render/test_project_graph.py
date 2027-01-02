"""Bound both instruction count and simultaneous storage in the project VM."""

import sys
import unittest
from pathlib import Path
from unittest.mock import patch

bench = Path(__file__).resolve().parents[2] / "bench"
paths = [bench / "huge", bench / "huge/bridge", bench / "integrated/compat"]
with patch.object(sys, "path", [*map(str, paths), *sys.path]):
    from atlas_surface import Surface
    from node_graph import Unsupported
    from surfaces import ProjectSurface


class Graph(unittest.TestCase):
    def test_long_chain_reuses_registers(self):
        c = ProjectSurface(bench, {}, None, {}, None)
        tail = c.one
        for _ in range(4094):
            tail = c.emit("scalar", [tail])
        c.leaves = [[1, 0, [tail] * 28]]
        with patch.object(Surface, "compile", return_value={"node_graph": {}}):
            c.compile(None, None)
        with self.assertRaisesRegex(Unsupported, "4096"):
            c.emit("scalar", [tail])

    def test_wide_graph_rejected_before_gpu_upload(self):
        c = ProjectSurface(bench, {}, None, {}, None)
        values = [c.literal(i) for i in range(2, 386)]
        tail = c.one
        for v in values:
            tail = c.emit("math", [tail, v, c.zero], 5)
        with patch.object(Surface, "compile", return_value={"node_graph": {}}):
            with self.assertRaisesRegex(Unsupported, "live registers"):
                c.compile(None, None)
