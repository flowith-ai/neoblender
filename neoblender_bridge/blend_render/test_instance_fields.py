import unittest
from types import SimpleNamespace as Attr

import numpy as np

from instance_fields import InstanceFields


class Data(list):
    def foreach_get(self, key, dst):
        dst[:] = np.asarray(self).ravel()


class InstanceTests(unittest.TestCase):
    def setUp(self):
        self.ids = Data([0, -3, 90])
        pts = Attr(attributes={
            "id": Attr(data=self.ids),
            "force": Attr(data_type="FLOAT_VECTOR", data=Data([(0, 0, 0), (1, 2, 3), (5, 6, 7)])),
        })
        geo = Attr(instances_pointcloud=lambda: pts)
        self.parent = Attr(as_pointer=lambda: 4, evaluated_geometry=lambda: geo)
        self.field = InstanceFields()
        self.rows = []
        self.notes = set()
        self.material = dict(
            name="Ink", project_object="Points",
            node_graph={"ops": [["instance_value", 1, [], self.rows]]},
            instance_fields=[(0, "force", "Attribute")],
        )

    def bind(self, key, owner, strict=False):
        item = Attr(is_instance=True, parent=self.parent, persistent_id=(0, key, 0x7fffffff))
        self.field.bind(item, owner, self.material, self.notes, strict)

    def test_signed_identity_shared_material_and_owned_arrays(self):
        self.bind(90, 1)
        self.parent.evaluated_geometry = None
        self.bind(-3, 4)
        self.bind(-3, 4)
        self.assertEqual(self.rows, [[1, 5, 6, 7], [4, 1, 2, 3]])
        self.assertFalse(self.notes)

    def test_missing_or_duplicate_ids_are_never_guessed(self):
        self.ids[0] = -3
        self.bind(-3, 1)
        self.assertEqual(self.rows, [])
        self.assertIn("Points / Ink / Attribute / force", next(iter(self.notes)))
        with self.assertRaisesRegex(ValueError, "instance ID"):
            self.bind(123, 2, True)
