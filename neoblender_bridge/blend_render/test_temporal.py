"""Shutter updates are ordered like the first full geometry capture."""

import unittest
from types import SimpleNamespace as Stub

import numpy as np
from temporal import (
    Recapture, animated_shader, choose_instance, deformed, first_source,
    identity, instance_choices, mirror_volume_action, pose_block, same_copy,
)


class NodeTree:
    def __init__(self, nodes, animation_data=None):
        self.nodes = nodes
        self.animation_data = animation_data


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

    def test_empty_action_does_not_rebake_a_constant_animation_world(self):
        curves = []
        strip = Stub(channelbags=[Stub(fcurves=curves)])
        action = Stub(layers=[Stub(strips=[strip])])
        anim = Stub(action=action, drivers=[], nla_tracks=[])
        tree = NodeTree([], anim)
        world = Stub(node_tree=tree)
        self.assertFalse(animated_shader(world, world=True, coordinates=[]))
        for channels in (curves, anim.drivers, anim.nla_tracks):
            channels.append(object())
            self.assertTrue(animated_shader(world, world=True, coordinates=[]))
            channels.clear()

    def test_world_object_snapshot_tracks_matrix_without_retaining_rna(self):
        obj = Stub(name_full="sky", matrix_world=np.eye(4))
        coords = Stub(type="TEX_COORD", object=obj, outputs=[])
        world = Stub(node_tree=NodeTree([coords]))
        before, after = [], []
        self.assertFalse(animated_shader(world, world=True, coordinates=before))
        obj.matrix_world[0, 3] += 1
        self.assertFalse(animated_shader(world, world=True, coordinates=after))
        self.assertNotEqual(before, after)
        coords.outputs = [Stub(is_linked=True, name="Window")]
        self.assertTrue(animated_shader(world, world=True, coordinates=[]))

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

    def test_pose_block_keeps_affine_columns_and_duplicate_prototype_order(self):
        transforms = np.arange(48, dtype=np.float32).reshape(3, 4, 4)

        class Copies:
            def __len__(self):
                return 3

            def foreach_get(self, field, out):
                if field != "matrix_world":
                    raise AssertionError(field)
                out[:] = transforms.transpose(0, 2, 1).ravel()

        order = [2, 0, 0, 1]
        expected = [transforms[i, :3].T for i in order]
        np.testing.assert_array_equal(pose_block(Copies())[order], expected)

    def test_switch_only_known_unambiguous_meshes_of_the_same_owner(self):
        a = ("original", ("first",), 77)
        b = ("original", ("second",), 52)
        records = [(a, [0], (0,)), (b, [1], (1,))]
        capture = self.capture
        capture["assets"][1]["count"] = 1
        catalog = instance_choices(records, capture)
        self.assertEqual(choose_instance(catalog, a, b, [0], capture), ([1], (1,)))
        self.assertIsNone(choose_instance(catalog, a, ("other", b[1], 52), [0], capture))
        self.assertIsNone(choose_instance(catalog, a, ("original", ("new",), 44), [0], capture))
        ambiguous = instance_choices([*records, (b, [0], (0,))], capture)
        self.assertIsNone(choose_instance(ambiguous, a, b, [0], capture))
        capture["assets"][1]["count"] = 2
        self.assertIsNone(choose_instance(catalog, a, b, [0], capture))
        capture["materials"][0]["instance_fields"] = ["per_copy"]
        self.assertIsNone(instance_choices(records, capture)[b[:2]])

    def test_repeated_copy_rechecks_visibility_owner_mesh_order_and_seed(self):
        ids = [3]
        record = (("owner", ("A",), 52), ids, ())
        previous = (ids, record[0][:2], 7, 15)
        obj = Stub(original=Stub(as_pointer=lambda: 7), data=Stub(as_pointer=lambda: 15))
        item = Stub(object=obj, random_id=52, show_self=True, is_instance=True)
        self.assertTrue(same_copy(previous, record, item))
        self.assertFalse(same_copy(previous, (record[0], [3], ()), item))
        for field, replacement in (("random_id", 17), ("show_self", False), ("is_instance", False)):
            self.assertFalse(same_copy(previous, record, Stub(**{**vars(item), field: replacement})))
        for owner, mesh in ((2, 15), (7, 16)):
            self.assertFalse(same_copy((*previous[:2], owner, mesh), record, item))

    def test_instance_identity_includes_random_seed(self):
        self.obj.original = Stub(name_full="source")
        self.obj.material_slots = []
        instance = Stub(object=self.obj, is_instance=True, random_id=7)
        expected = identity(instance)
        instance.random_id += 1
        self.assertNotEqual(expected, identity(instance))
