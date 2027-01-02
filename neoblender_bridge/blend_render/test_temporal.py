"""Shutter updates are ordered like the first full geometry capture."""

import unittest
from types import SimpleNamespace as Stub

import numpy as np
from temporal import Recapture, deformed, identity


class TemporalTests(unittest.TestCase):
    def setUp(self):
        tris = {
            "loops": [[0, 1, 2], [3, 4, 5], [6, 7, 8]],
            "material_index": [5, 1, 5],
        }
        self.obj = Stub(
            name="animated",
            data=Stub(
                loop_triangles=tris,
                vertices={"co": [[i, i, 0] for i in range(9)]},
                loops={"vertex_index": range(9)},
                corner_normals={"vector": [[0, 0, 1]] * 9},
                uv_layers=Stub(
                    get=lambda _: Stub(data={"uv": [[i, 0] for i in range(9)]})
                ),
            ),
        )
        graph = {
            "attribute": None,
            "original_coordinates": False,
            "needs": [],
            "uv_name": "uv",
        }
        self.capture = {
            "assets": [{"count": 1, "mat": 0}, {"count": 2, "mat": 0}],
            "materials": [{"node_graph": graph, "channels": []}],
        }

    def sample(self):
        def data(items, name, width, dtype=np.float32):
            return np.asarray(items[name], dtype=dtype).reshape(-1, width)

        return dict(deformed(self.obj, self.capture, [0, 1], (1, 5), data))

    def test_interleaved_faces_and_unused_slots(self):
        result = self.sample()
        for slot, order in [(0, [3, 4, 5]), (1, [0, 1, 2, 6, 7, 8])]:
            np.testing.assert_array_equal(result[slot][:, 0], order)
            np.testing.assert_array_equal(result[slot][:, 6], order)

    def test_reject_slot_change_even_with_constant_total(self):
        for indices in ([5, 0, 5], [1, 1, 5]):
            self.obj.data.loop_triangles["material_index"] = indices
            with self.assertRaises(Recapture):
                self.sample()

    def test_instance_identity_includes_random_seed(self):
        self.obj.original = Stub(name_full="source")
        self.obj.material_slots = []
        instance = Stub(object=self.obj, is_instance=True, random_id=7)
        expected = identity(instance)
        instance.random_id += 1
        self.assertNotEqual(expected, identity(instance))
