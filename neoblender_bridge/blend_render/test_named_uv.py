"""Regression for UV Map -> procedural texture -> Bump in imported projects."""

import sys
import unittest
from pathlib import Path
from types import SimpleNamespace as Stub
from unittest.mock import patch

bench = Path(__file__).resolve().parents[2] / "bench"
paths = [bench / "huge", bench / "huge/bridge", bench / "integrated/compat"]
with patch.object(sys, "path", [*map(str, paths), *sys.path]):
    from surfaces import ProjectSurface


class NamedUV(unittest.TestCase):
    def setUp(self):
        self.c = ProjectSurface(bench, {}, None, {}, None)
        self.c.sources = {}
        self.c.channel("attr", "mask", 0)
        self.pin = Stub(node=Stub(type="UVMAP", name="coords", uv_map="second", mute=False, from_instancer=False))

    def test_width_and_channel_survive_common_subexpression_elimination(self):
        c = self.c
        c.bump_width = 0.25
        ops = [c.ops[c.output(self.pin, axis)] for axis in range(3)]
        self.assertEqual(c.channels, [("attr", "mask"), ("uv", "second")])
        self.assertEqual([op[:2] for op in ops], [["channel_data", m] for m in (9, 13, 14)])
        self.assertEqual([op[3][0][0] for op in ops[1:]], [0.25, 0.25])

    def test_geometry_attribute_vectors_are_sampled_at_each_bump_offset(self):
        c = self.c
        c.bump_width = 0.75
        node = Stub(type="ATTRIBUTE", name="Coordinates", attribute_type="GEOMETRY",
                    attribute_name="rest", mute=False)
        pin = Stub(name="Vector", node=node)
        ops = [c.ops[c.output(pin, axis)] for axis in range(3)]
        self.assertEqual(c.channels, [("attr", "mask"), ("attr", "rest")])
        self.assertEqual([op[1] for op in ops], [9, 13, 14])
        self.assertEqual(ops[2][3][0][0], 0.75)
        pin.name = "Fac"
        self.assertEqual(c.ops[c.output(pin, 1)][:2], ["vector", 8])

    def test_nested_offsets_are_combined_in_coordinate_space(self):
        c = self.c
        center = c.output(self.pin, 0)
        self.assertEqual(c.output(self.pin, (0, 0)), center)
        x = c.output(self.pin, (0.1, 0))
        y = c.output(self.pin, (0, 0.3))
        add = c.ops[c.output(self.pin, (0.1, 0.3))]
        self.assertEqual(add[:2], ["vector", 0])
        self.assertEqual(add[2][0], x)
        sub = c.ops[add[2][1]]
        self.assertEqual(sub[:2], ["vector", 1])
        self.assertEqual(sub[2][:2], [y, center])

    def test_projected_displacement_filter_is_independent_of_linked_bump(self):
        c = self.c
        c.bump_width = 0.75
        base = c.coord("Normal")
        linked = c.emit("bump", [c.zero, c.one, c.one, base, c.one, c.one])
        c.leaves.append([2, 0, [c.one, c.one, linked]])
        root = Stub(type="BSDF_DIFFUSE")
        displacement = Stub(type="MATH", name="Multiply")

        class Sockets(list):
            def __getitem__(self, key):
                return super().__getitem__(2 if key == "Displacement" else key)

        sockets = Sockets([Stub(is_linked=node is not None, links=[Stub(from_node=node)])
                           for node in (root, None, displacement)])
        out = Stub(type="OUTPUT_MATERIAL", is_active_output=True, target="ALL", inputs=sockets)
        mat = Stub(node_tree=Stub(nodes=[out]), displacement_method="BUMP")
        with patch.object(c, "shader_link"), patch.object(c, "input", lambda _, axis: c.coord("UV", axis)):
            graph = c.compile(root, mat)["node_graph"]
        reference = graph["bump_reference"]
        bump = c.ops[c.leaves[0][2][2]]
        self.assertEqual(c.ops[reference][3][0][0], 0.1)
        self.assertEqual([op[3][0][0] for op in c.ops if op[0] == "coord" and op[1] >= 32], [0.1, 0.1])
        self.assertEqual(bump[2][3], reference)
        self.assertEqual(bump[3][0][0], 0.75)
        self.assertEqual(c.bump_width, 0.75)
