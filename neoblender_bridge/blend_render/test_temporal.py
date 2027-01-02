"""Shutter updates are ordered like the first full geometry capture."""

import unittest
from types import SimpleNamespace as Stub

import numpy as np
from temporal import Recapture, deformed, first_source, identity, mirror_volume_action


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

    def test_only_mirror_fog_keys_when_independent_of_surface(self):
        class Block:
            pass

        tree = Block()
        fog = Block()
        fog.name, fog.type = "fog", "VOLUME_SCATTER"
        path = 'nodes["fog"].inputs[0].default_value'
        fog.inputs = [
            Stub(links=[], enabled=True, default_value=0.0, path_from_id=lambda _: path)
        ]
        tree.nodes = [fog]
        surface = Stub(links=[])
        volume = Stub(links=[Stub(from_node=fog)])
        tree.get_output_node = lambda _: Stub(inputs=[surface, volume])
        key = Stub(data_path=path)
        strip = Stub(channelbags=[Stub(fcurves=[key])])
        anim = tree.animation_data = Stub(
            action=Stub(layers=[Stub(strips=[strip])]),
            action_slot=object(),
            drivers=[],
            nla_tracks=[],
            action_blend_type="REPLACE",
            action_influence=1.0,
        )
        target = Stub()
        proxy = Stub(nodes={"fog": fog}, animation_data_create=lambda: target)
        world = Stub(node_tree=tree)
        self.assertTrue(mirror_volume_action(world, proxy))
        self.assertIs(target.action_slot, anim.action_slot)
        surface.links = volume.links
        self.assertFalse(mirror_volume_action(world, proxy))
        surface.links = []
        key.data_path = "other"
        self.assertFalse(mirror_volume_action(world, proxy))

    def test_interleaved_faces_and_unused_slots(self):
        result = self.sample()
        for slot, order in [(0, [3, 4, 5]), (1, [0, 1, 2, 6, 7, 8])]:
            np.testing.assert_array_equal(result[slot][:, 0], order)
            np.testing.assert_array_equal(result[slot][:, 6], order)

    def test_reuse_shared_deformation_only_within_one_evaluation(self):
        samples = {}
        self.assertTrue(first_source(samples, 7, 10, "Curve"))
        self.assertFalse(first_source(samples, 7, 10, "Curve"))
        with self.assertRaisesRegex(Recapture, "Curve: shared geometry split"):
            first_source(samples, 7, 11, "Curve")
        self.assertTrue(first_source({}, 7, 11, "Curve"))

    def test_short_uv_layer_requires_fresh_capture(self):
        self.obj.data.uv_layers = Stub(get=lambda _: Stub(data={"uv": []}))
        with self.assertRaisesRegex(Recapture, "incomplete UV layer"):
            self.sample()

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
