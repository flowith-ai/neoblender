"""Resolve instancer attributes before Blender advances the depsgraph iterator."""

import numpy as np


def color(value):
    a = np.asarray(value, dtype=np.float32).ravel()
    if not np.isfinite(a).all() or len(a) not in (1, 2, 3, 4):
        raise ValueError("unsupported instancer attribute")
    if len(a) == 1:
        return np.array([a[0], a[0], a[0], 1.0], np.float32)
    result = np.array([0, 0, 0, 1], np.float32)
    result[:len(a)] = a
    return result


def values(points, name):
    attr = points.attributes.get(name)
    if not attr:
        return None
    key, width = {
        "FLOAT": ("value", 1), "BOOLEAN": ("value", 1), "INT": ("value", 1),
        "FLOAT2": ("vector", 2), "FLOAT_VECTOR": ("vector", 3),
        "BYTE_COLOR": ("color", 4), "FLOAT_COLOR": ("color", 4),
    }.get(attr.data_type, (None, 0))
    if not key:
        raise ValueError(f"unsupported instance field {attr.data_type}")
    table = np.empty((len(attr.data), width), dtype=np.float32)
    attr.data.foreach_get(key, table.ravel())
    return table


class InstanceFields:
    def __init__(self):
        self.tables = {}

    def lookup(self, instance, name):
        parent = instance.parent if instance and instance.is_instance else None
        if not parent:
            raise ValueError("no instancer")
        key = (parent.as_pointer(), name)
        if key not in self.tables:
            # Keep the GeometrySet alive until every RNA array is copied.
            geometry = parent.evaluated_geometry()
            points = geometry.instances_pointcloud()
            data = values(points, name) if points else None
            index = None
            if data is not None and (ids := points.attributes.get("id")):
                keys = np.empty(len(ids.data), np.int32)
                ids.data.foreach_get("value", keys)
                index = {}
                for i, item in enumerate(keys.tolist()):
                    index[item] = None if item in index else i
            self.tables[key] = (data, index)
        data, index = self.tables[key]
        if data is None:
            value = parent.get(name)
            if value is None:
                raise ValueError("field absent from evaluated instancer")
            return color(value)
        # Persistent IDs are signed 32-bit keys, not iterator ordinals.
        ids = instance.persistent_id
        candidates = [k for k in ids if k != 0x7fffffff]
        if not candidates:
            raise ValueError("missing instance identity")
        # For a realized reference slot followed by an instance ID the
        # slot may itself happen to equal an unrelated ID (often zero).
        if len(candidates) > 2:
            raise ValueError("nested instance without an unambiguous owner")
        key_id = candidates[-1]
        row = index.get(key_id) if index is not None else key_id
        if row is None:
            raise ValueError("ambiguous or missing instance ID")
        if not 0 <= row < len(data):
            raise ValueError("instance row outside attribute")
        return color(data[row])

    def bind(self, instance, owner, material, notes, strict):
        for op, name, node in material.get("instance_fields", ()):
            _, mode, _, rows = material["node_graph"]["ops"][op]
            if rows and rows[-1][0] == owner:
                continue
            try:
                item = self.lookup(instance, name)
            except (ValueError, TypeError, KeyError, AttributeError, ReferenceError, RuntimeError) as error:
                issue = f"{material['project_object']} / {material['name']} / {node} / {name}: {error}"
                if strict:
                    raise ValueError(issue) from error
                notes.add(f"{issue}, using zero")
                continue
            value = item[:3]
            if mode == 3:
                value = [item[3]] * 3
            elif mode in (2, 4):
                value = [value.mean()] * 3
            rows.append([owner, *map(float, value)])
