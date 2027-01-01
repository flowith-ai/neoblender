"""Retain one evaluated mesh capture across a project exposure.

RenderEngine.frame_set advances Blender's RENDER depsgraph, including drivers,
modifiers and animated cameras. Never retain an evaluated RNA object across
that call. The on-disk manifest is published only after all samples validate.
"""

import json
import math

import numpy as np


class Recapture(ValueError):
    """Time-dependent state outside the incremental representation."""


def check(ok, message):
    if not ok:
        raise Recapture(message)


def animated(owner):
    animation = getattr(owner, "animation_data", None)
    return bool(animation and (animation.action or animation.drivers or animation.nla_tracks))


def animated_shader(owner, *, world=False):
    if animated(owner):
        return True
    pending = [getattr(owner, "node_tree", None)]
    seen = set()
    while pending:
        tree = pending.pop()
        if not tree or tree in seen:
            continue
        seen.add(tree)
        if animated(tree):
            return True
        for node in tree.nodes:
            if node.type == "INPUT_SCENE_TIME":
                return True
            if node.type == "GROUP":
                pending.append(node.node_tree)
            if (
                node.type in {"TEX_IMAGE", "TEX_ENVIRONMENT"}
                and node.image
                and node.image.source in {"SEQUENCE", "MOVIE"}
            ):
                return True
            if (
                world
                and node.type == "TEX_COORD"
                and any(s.is_linked and s.name in {"Camera", "Window"} for s in node.outputs)
            ):
                return True
            if node.type == "VECT_TRANSFORM" and "CAMERA" in {node.convert_from, node.convert_to}:
                return True
            if node.type == "TEX_COORD" and node.object:
                return True
    return False


def allowed_animation(obj):
    # Object custom properties can feed per-corner attributes. Only allow
    # changes handled in the placement stream or checked by the iterator.
    if not animated(obj):
        return True
    anim = obj.animation_data
    if anim.nla_tracks:
        return False
    paths = [d.data_path for d in anim.drivers]
    if anim.action:
        for layer in anim.action.layers:
            for strip in layer.strips:
                for bag in strip.channelbags:
                    paths.extend(curve.data_path for curve in bag.fcurves)
    return all(
        path.startswith(("location", "rotation_", "scale", "delta_", "hide_", "constraints["))
        for path in paths
    )


def deform(obj):
    original = obj.original
    return (
        animated(original.data)
        or getattr(original.data, "shape_keys", None) is not None
        or any(
            m.type not in {"BEVEL", "WEIGHTED_NORMAL", "SUBSURF", "TRIANGULATE"}
            for m in original.modifiers
            if m.show_render
        )
        or getattr(original.data, "bevel_object", None) is not None
    )


def vertices(obj, material, asset, data):
    """Copy only a deforming, single-slot surface with no auxiliary attributes."""
    mesh = obj.data
    graph = material["node_graph"]
    check(
        not material["channels"]
        and "node_attr" not in material
        and not graph["original_coordinates"]
        and not graph["attribute"]
        and "MikkTSpace" not in graph["needs"],
        f"{obj.name}: deformation needs attribute recapture",
    )
    check(len(mesh.loop_triangles) == asset["count"], f"{obj.name}: topology changed")
    points = data(mesh.vertices, "co", 3)
    cn = data(mesh.loops, "vertex_index", 1, np.int32).ravel()
    idx = data(mesh.loop_triangles, "loops", 3, np.int32).ravel()
    normals = data(mesh.corner_normals, "vector", 3)
    uv = (
        mesh.uv_layers.get(graph["uv_name"])
        if graph["uv_name"]
        else next((l for l in mesh.uv_layers if l.active_render), mesh.uv_layers.active)
    )
    tex = data(uv.data, "uv", 2)[idx] if uv else np.zeros((len(idx), 2), np.float32)
    return np.column_stack([points[cn[idx]], normals[idx], tex]).astype("<f4", copy=False)


def bindings(dg, capture, reader):
    # Match the same order used by the geometry writer. Keep names and
    # offsets, never iterator pointers or attributes borrowed from Blender.
    records = []
    active = set()
    for instance in dg.object_instances:
        if not instance.show_self:
            continue
        o = instance.object
        check(
            not instance.is_instance or o.original.type in {"CURVE", "FONT", "SURFACE"},
            f"{o.name}: procedural instances",
        )
        if o.type != "MESH":
            continue
        original = o.original
        indices = reader.seen[(original.as_pointer(), o.data.as_pointer())]
        check(allowed_animation(original), f"{o.name}: animated properties")
        moving = deform(o)
        if moving:
            check(len(indices) <= 1, f"{o.name}: multiple deforming slots")
        for slot in o.material_slots:
            mat = reader.project.material_slot(slot.material)
            if mat.name_full in active:
                continue
            check(mat.displacement_method == "BUMP", f"{mat.name}: true displacement")
            if animated_shader(mat):
                active.add(mat.name_full)
        records.append((original.name_full, indices, moving, tuple(s.name for s in o.material_slots)))
    check(sum(len(ids) for _, ids, _, _ in records) == capture["stats"]["placements"], "non-mesh geometry")
    return records, active


def sample(dg, capture, reader, records, active, base, step):
    project = reader.project
    cam = dg.scene_eval.camera
    check(cam and cam.name_full == base["camera"], "camera cut")
    project.check_view(dg)
    links = project.receivers
    check((links.groups, links.unlisted, links.overrides) == base["links"], "light linking changed")
    camera = reader.camera(cam, capture["camera"][5][:3])
    lights = reader.lamps
    lights.clear()
    project.ranges.clear()
    placements = []
    shapes = {}
    animated_materials = {}
    index = 0
    for instance in dg.object_instances:
        if not instance.show_self:
            continue
        obj = instance.object
        check(
            not instance.is_instance or obj.original.type in {"CURVE", "FONT", "SURFACE"},
            f"{obj.name}: new instances",
        )
        if obj.type == "LIGHT":
            reader.lamp(obj, project.transform(instance))
            continue
        if obj.type != "MESH":
            continue
        check(index < len(records), f"{obj.name}: new object")
        label, ids, moving, slots = records[index]
        index += 1
        check(
            obj.original.name_full == label and tuple(s.name for s in obj.material_slots) == slots,
            f"{label}: geometry or material order changed",
        )
        if not ids:
            check(not len(obj.data.loop_triangles), f"{label}: new geometry")
            continue
        check(
            len(obj.data.loop_triangles) == sum(capture["assets"][i]["count"] for i in ids),
            f"{label}: topology changed",
        )
        matrix = np.array(project.transform(instance), dtype=np.float32)[:3].T
        placements.extend([matrix] * len(ids))
        if moving:
            asset = capture["assets"][ids[0]]
            corners = vertices(obj, capture["materials"][asset["mat"]], asset, reader.data)
            if not np.array_equal(corners, base["corners"][asset["base"] : asset["base"] + len(corners)]):
                shapes[ids[0]] = corners
        if active:
            for slot in obj.material_slots:
                mat = project.material_slot(slot.material)
                key = mat.name_full
                if key in active and key not in animated_materials:
                    reader.programs.pop(key, None)
                    program = reader.program(mat)
                    check(
                        not program.get("boundary") and not program["node_graph"]["original_coordinates"],
                        f"{key}: animated program needs geometry bindings",
                    )
                    animated_materials[key] = program
    check(index == len(records), "animated visibility")
    check(len(reader.images) == base["images"], "animated image atlas")
    transforms = np.asarray(placements, dtype="<f4").reshape(-1, 12)
    changed = np.flatnonzero(np.any(transforms != base["transforms"], axis=1))
    path = reader.out / f"step-{step}.bin"
    with path.open("xb") as stream:
        transforms[changed].tofile(stream)
        for corners in shapes.values():
            corners.tofile(stream)
    ranges = project.ranges if any(r[1] for r in project.ranges) else []
    delta = {
        "camera": camera,
        "lamps": lights,
        "lamp_ranges": ranges,
        "placements": changed.tolist(),
        "meshes": list(shapes),
        "materials": animated_materials,
    }
    packet = json.dumps(delta, allow_nan=False)
    (reader.out / f"step-{step}.json").write_text(packet)
    return path.stat().st_size + len(packet)


def capture_shutter(engine, dg, scene, reader):
    import fragments

    project = reader.project
    steps = project.post.get("shutter")
    if not steps or reader.req.get("shutter_index") or reader.req.get("still"):
        return
    path = reader.out / "summary.json"
    summary = json.loads(path.read_text())
    try:
        check(not project.post.get("stroke_geometry"), "view-dependent strokes")
        check(not (fragments.textures or fragments.pending), "UV field baking")
        check(not (scene["stats"]["strands"] or project.domains), "hair or volumes")
        check(not animated_shader(dg.scene_eval.world, world=True), "animated world")
        check(not project.post.get("empty_geometry"), "empty geometry")
        records, active = bindings(dg, scene, reader)
        reader.geom.flush()
        reader.transforms.flush()
        base = {
            "camera": summary["camera"],
            "corners": np.memmap(reader.out / "corners.bin", dtype="<f4", mode="r").reshape(-1, 8),
            "transforms": np.memmap(reader.out / "instances.bin", dtype="<f4", mode="r").reshape(-1, 16)[
                :, :12
            ],
            "images": len(reader.images),
            "links": (project.receivers.groups, project.receivers.unlisted, project.receivers.overrides),
        }
        start = project.post["frame"] + project.post["subframe"]
        total = 0
        for i, entry in enumerate(steps[1:], 1):
            instant = start + entry["offset"]
            frame = math.floor(instant)
            engine.frame_set(frame, subframe=instant - frame)
            total += sample(dg, scene, reader, records, active, base, i)
            check(total <= 256 << 20, "temporal delta budget")
        (reader.out / "shutter-cache").touch(exist_ok=False)
        summary["shutter_cache"] = {"captures": 1, "deltas": len(steps) - 1, "bytes": total}
        summary["notes"] = sorted(set(summary["notes"]) | project.notes)
    except (ValueError, AttributeError, TypeError, RuntimeError, KeyError, IndexError, OSError) as error:
        # The first snapshot is immutable. If any time sample needs a full
        # capture, all remaining samples go through the established path.
        summary["shutter_cache"] = {"captures": len(steps), "reason": str(error)}
    path.write_text(json.dumps(summary, allow_nan=False))
