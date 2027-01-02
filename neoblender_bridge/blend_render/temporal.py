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
    return bool(
        animation and (animation.action or animation.drivers or animation.nla_tracks)
    )


def has_channels(owner):
    """Blender can keep an active action and slot after its last curve is removed."""
    anim = getattr(owner, "animation_data", None)
    if not anim:
        return False
    if anim.drivers or anim.nla_tracks:
        return True
    if not anim.action:
        return False
    # Keep every non-empty channel, including sampled data and modifiers.
    return any(
        not hasattr(strip, "channelbags") or any(bag.fcurves for bag in strip.channelbags)
        for layer in anim.action.layers for strip in layer.strips
    )


def animated_shader(owner, *, world=False, mirrored=None, coordinates=None):
    changes = has_channels if coordinates is not None else animated
    if changes(owner):
        return True
    pending = [getattr(owner, "node_tree", None)]
    seen = set()
    while pending:
        tree = pending.pop()
        if not tree or tree in seen:
            continue
        seen.add(tree)
        if changes(tree) and tree != mirrored:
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
                and any(
                    s.is_linked and s.name in {"Camera", "Window"} for s in node.outputs
                )
            ):
                return True
            if node.type == "VECT_TRANSFORM" and "CAMERA" in {
                node.convert_from,
                node.convert_to,
            }:
                return True
            if node.type == "TEX_COORD" and node.object:
                if coordinates is None:
                    return True
                # Object coordinates use the evaluated matrix, including
                # constraints and parents. Never keep the evaluated object.
                coordinates.append((node.object.name_full, tuple(map(tuple, node.object.matrix_world))))
    return False


def mirror_volume_action(world, proxy):
    """Mirror only keyed defaults that belong exclusively to the copied fog.

    The world surface must stay constant. A shared animation slot drives
    the in-memory boundary during frame_set. Never edit the source action.
    Drivers, NLA, shared nodes and partial copies keep the full reader.
    """
    tree = world.node_tree
    anim = tree.animation_data
    if (
        not anim
        or not anim.action
        or not anim.action_slot
        or anim.drivers
        or anim.nla_tracks
        or anim.action_blend_type != "REPLACE"
        or anim.action_influence != 1
    ):
        return False
    if animated_shader(world, world=True, mirrored=tree):
        return False
    output = tree.get_output_node("CYCLES")

    def reachable(socket):
        nodes = set()
        pending = [socket]
        while pending:
            for link in pending.pop().links:
                if link.from_node not in nodes:
                    nodes.add(link.from_node)
                    pending.extend(link.from_node.inputs)
        return nodes

    ports = []
    for node in reachable(output.inputs[1]) - reachable(output.inputs[0]):
        dest = proxy.nodes.get(node.name)
        if dest and dest.type == node.type:
            sockets = node.outputs if node.type in {"VALUE", "RGB"} else node.inputs
            for socket in sockets:
                if socket.enabled and hasattr(socket, "default_value"):
                    ports.append(socket.path_from_id("default_value"))
    keys = {
        f.data_path
        for layer in anim.action.layers
        for strip in layer.strips
        for bag in strip.channelbags
        for f in bag.fcurves
    }
    if not keys or not keys.issubset(ports):
        return False
    try:
        target = proxy.animation_data_create()
        target.action = anim.action
        target.action_slot = anim.action_slot
        return True
    except (TypeError, RuntimeError, ValueError):
        proxy.animation_data_clear()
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
        path.startswith(
            ("location", "rotation_", "scale", "delta_", "hide_", "constraints[")
        )
        for path in paths
    )


def deform(obj):
    original = obj.original
    return (
        animated(original.data)
        or getattr(original.data, "shape_keys", None) is not None
        or any(
            # A particle system generates placements, not deformation of
            # its emitter surface. Strands have a separate rejection gate.
            m.type
            not in {
                "BEVEL",
                "WEIGHTED_NORMAL",
                "SUBSURF",
                "TRIANGULATE",
                "PARTICLE_SYSTEM",
            }
            for m in original.modifiers
            if m.show_render
        )
        or getattr(original.data, "bevel_object", None) is not None
    )


def slot_indices(triangles, data):
    # Match mesh_object: ascending *used* material slots, retaining loop
    # order inside each slot. Empty slots need not be consecutive.
    loops = data(triangles, "loops", 3, np.int32)
    slots = data(triangles, "material_index", 1, np.int32).ravel()
    return {int(slot): loops[slots == slot].ravel() for slot in np.unique(slots)}


def deformed(obj, capture, ids, slots, data):
    """Read a deforming object's geometry once, then partition its corners."""
    mesh = obj.data
    groups = slot_indices(mesh.loop_triangles, data)
    check(tuple(groups) == slots, f"{obj.name}: material partition changed")
    points = data(mesh.vertices, "co", 3)
    cn = data(mesh.loops, "vertex_index", 1, np.int32).ravel()
    normals = data(mesh.corner_normals, "vector", 3)
    maps = {}
    for i, idx in zip(ids, groups.values(), strict=True):
        asset = capture["assets"][i]
        material = capture["materials"][asset["mat"]]
        graph = material["node_graph"]
        check(
            not material["channels"]
            and "node_attr" not in material
            and not graph["original_coordinates"]
            and not graph["attribute"]
            and "MikkTSpace" not in graph["needs"],
            f"{obj.name}: deformation needs attribute recapture",
        )
        check(
            len(idx) == 3 * asset["count"],
            f"{obj.name}: material triangle count changed",
        )
        name = graph["uv_name"]
        if name not in maps:
            uv = (
                mesh.uv_layers.get(name)
                if name
                else next(
                    (l for l in mesh.uv_layers if l.active_render),
                    mesh.uv_layers.active,
                )
            )
            values = data(uv.data, "uv", 2) if uv else None
            check(
                values is None or len(values) == len(cn),
                f"{obj.name}: incomplete UV layer",
            )
            maps[name] = values
        tex = (
            maps[name][idx]
            if maps[name] is not None
            else np.zeros((len(idx), 2), np.float32)
        )
        yield (
            i,
            np.column_stack([points[cn[idx]], normals[idx], tex]).astype(
                "<f4", copy=False
            ),
        )


def identity(instance):
    obj = instance.object
    return (
        obj.original.name_full,
        tuple(s.name for s in obj.material_slots),
        instance.random_id if instance.is_instance else None,
    )


def strand_keys(instance, reader):
    """Legacy paths are captured in world space. Only immutable emitters may
    reuse them. Compare transform, source and counts at every sample too."""
    if not instance.show_particles:
        return
    obj = instance.object
    for ps in obj.particle_systems:
        source = reader.path_source(obj, ps)
        if source is None:
            continue
        _, parents, first, count, material = source
        settings = ps.settings
        src = obj.original
        check(not ps.use_hair_dynamics and not animated(settings.original)
              and not animated_shader(material) and not animated(src)
              and not deform(obj) and not src.parent and not src.constraints
              and all(m.type == "PARTICLE_SYSTEM" for m in src.modifiers if m.show_render),
              f"{obj.name} / {settings.name}: time-dependent strands")
        yield (identity(instance), settings.name_full, parents, first, count,
               tuple(tuple(row) for row in instance.matrix_world))


def bindings(dg, capture, reader):
    # Match the same order used by the geometry writer. Keep names and
    # offsets, never iterator pointers or attributes borrowed from Blender.
    records = []
    active = set()
    checked = set()
    meshes = {}
    hair = []
    for instance in dg.object_instances:
        if capture["stats"]["strands"]:
            hair.extend(strand_keys(instance, reader))
        if not instance.show_self:
            continue
        o = instance.object
        if o.type != "MESH":
            continue
        original = o.original
        key = original.as_pointer(), o.data.as_pointer()
        if key not in meshes:
            indices = reader.seen[key]
            check(allowed_animation(original), f"{o.name}: animated properties")
            moving = deform(o)
            slots = (
                tuple(slot_indices(o.data.loop_triangles, reader.data))
                if moving and indices
                else ()
            )
            check(
                not moving or len(slots) == len(indices),
                f"{o.name}: ambiguous material slots",
            )
            # Evaluated curves appear as mesh instances, including a
            # single converted object with an animated bevel or taper.
            # Check shared data at every sample, not just the first one.
            for slot in o.material_slots:
                mat = reader.project.material_slot(slot.material)
                if mat.name_full in checked:
                    continue
                checked.add(mat.name_full)
                if mat.displacement_method != "BUMP":
                    output = mat.node_tree.get_output_node("CYCLES")
                    check(
                        not output.inputs["Displacement"].is_linked,
                        f"{mat.name}: true displacement",
                    )
                if animated_shader(mat):
                    active.add(mat.name_full)
            meshes[key] = indices, slots
        ids, partition = meshes[key]
        records.append((identity(instance), ids, partition))
    count = sum(len(ids) for _, ids, _ in records)
    sentinel = int(bool(reader.project.post.get("empty_geometry")))
    check(count + len(hair) + sentinel == capture["stats"]["placements"], "non-mesh geometry")
    return records, active, hair


def instance_choices(records, capture):
    """Index only unambiguous, single-slot geometry from this capture.

    Geometry nodes may pick a different prototype per instance at each time.
    Deformation and topology are still checked once per live source. Never
    transfer a binding across objects or with per-placement attributes.
    """
    found = {}
    for (owner, slots, seed), ids, partition in records:
        if seed is None or len(ids) != 1 or not partition:
            continue
        asset = capture["assets"][ids[0]]
        material = capture["materials"][asset["mat"]]
        choice = None if material.get("instance_fields") else (ids, partition)
        if found.setdefault((owner, slots), choice) != choice:
            found[owner, slots] = None
    return found


def choose_instance(choices, expected, current, ids, capture):
    owner, slots, seed = expected
    if owner != current[0] or seed is None or current[2] is None:
        return None
    old = choices.get((owner, slots))
    new = choices.get(current[:2])
    if not old or not new or old[0] != ids:
        return None
    assets = capture["assets"]
    if assets[ids[0]]["count"] != assets[new[0][0]]["count"]:
        return None
    return new


def first_source(sources, key, source, label):
    """A mesh shared at capture must still have one shape at this time."""
    if key in sources:
        check(sources[key] == source, f"{label}: shared geometry split")
        return False
    sources[key] = source
    return True


def pose_block(instances):
    """Blender's RNA matrix storage is column-major, including translation."""
    count = len(instances)
    if count > 2_000_000:
        return None
    block = np.empty((count, 4, 4), dtype=np.float32)
    instances.foreach_get("matrix_world", block.ravel())
    return block[:, :, :3]


def same_copy(repeat, record, instance):
    """A same-owner object can still switch prototypes or disappear."""
    ids, binding, original, data = repeat
    wanted, ordered, _ = record
    if (ordered is not ids or wanted[2] is None or wanted[:2] != binding
            or not instance.is_instance or not instance.show_self
            or instance.random_id != wanted[2]):
        return False
    obj = instance.object
    return (obj.original.as_pointer() == original and obj.data is not None
            and obj.data.as_pointer() == data)


def sample(dg, capture, reader, records, active, base, step):
    project = reader.project
    cam = dg.scene_eval.camera
    check(cam and cam.name_full == base["camera"], "camera cut")
    project.check_view(dg)
    links = project.receivers
    check(
        (links.groups, links.unlisted, links.overrides) == base["links"],
        "light linking changed",
    )
    camera = reader.camera(cam, capture["camera"][5][:3])
    sky_bytes = 0
    refresh = base["animated_world"]
    if base["world_coordinates"]:
        current = []
        refresh = animated_shader(dg.scene_eval.world, world=True, coordinates=current) or (
            current != base["world_coordinates"]
        )
    if refresh:
        # Keep the original map intact. This step owns only the sampled
        # radiance, never another copy of the geometry or texture atlas.
        folder = reader.out / f"world-{step}"
        folder.mkdir()
        metadata = {}
        color, size = project.radiance(
            dg.scene_eval.world,
            folder,
            (
                np.array(cam.matrix_world.normalized().to_3x3(), np.float32),
                np.array(camera[4], np.float32),
            ),
            project.notes,
            metadata,
            cam.data.type == "ORTHO",
        )
        check(
            size == capture["environment"]
            and metadata.get("camera_environment") == capture["camera_environment"],
            "animated environment layout",
        )
        camera[5][:3] = color
        sky_bytes = sum(f.stat().st_size for f in folder.iterdir())
    lights = reader.lamps
    lights.clear()
    project.ranges.clear()
    placements = []
    shapes = {}
    sources = {}
    animated_materials = {}
    selections = []
    index = 0
    strand = 0
    project.initial_domain = None
    matrices = pose_block(dg.object_instances) if base["bulk"] else None
    bindings_by_source = {}
    # A run of identical one-slot meshes shares the already checked owner,
    # evaluated geometry and slot list. Check the random id for *each* copy.
    # Retain only integers, never objects borrowed from the iterator.
    repeat = None
    for ordinal, instance in enumerate(dg.object_instances):
        if repeat and index < len(records):
            if same_copy(repeat, records[index], instance):
                placements.append(ordinal)
                index += 1
                continue
            repeat = None
        if capture["stats"]["strands"]:
            for key in strand_keys(instance, reader):
                check(strand < len(base["hair"]) and key == base["hair"][strand],
                      f"{instance.object.name}: changing hair emitter")
                placements.append(base["transforms"][len(placements)].reshape(4, 3))
                strand += 1
        if not instance.show_self:
            continue
        obj = instance.object
        if obj.type == "LIGHT":
            reader.lamp(obj, project.transform(instance))
            continue
        if obj.type != "MESH":
            continue
        check(index < len(records), f"{obj.name}: new object")
        expected, ids, partition = records[index]
        index += 1
        label = expected[0]
        # The writer keys prototypes by original object and evaluated
        # mesh. A run of repeated copies only needs one material and
        # topology check per source, scoped to this depsgraph time.
        key = (obj.original.as_pointer(), obj.data.as_pointer())
        info = bindings_by_source.get(key)
        if info is None:
            owner, slots, _ = identity(instance)
            info = owner, slots, len(obj.data.loop_triangles)
            bindings_by_source[key] = info
        current = (info[0], info[1], instance.random_id if instance.is_instance else None)
        if current != expected:
            choice = choose_instance(base["choices"], expected, current, ids, capture)
            check(choice, f"{label}: geometry or material order changed")
            ids, partition = choice
            selections.append((len(placements), ids[0], project.random_id(instance)))
        if not ids:
            check(not info[2], f"{label}: new geometry")
            continue
        count = (capture["assets"][ids[0]]["count"] if len(ids) == 1
                 else sum(capture["assets"][i]["count"] for i in ids))
        check(info[2] == count, f"{label}: topology changed")
        domain = bool(project.domains) and (ids[0] in project.domains or len(ids) > 1)
        if matrices is None or domain:
            transform = project.transform(instance)
        if domain:
            for offset, i in enumerate(ids):
                if i in project.domains:
                    # The synthetic world box follows the sampled camera.
                    if (
                        capture["materials"][capture["assets"][i]["mat"]]["name"]
                        == base["world_medium"]
                    ):
                        check(
                            cam.data.clip_end == base["clip"],
                            "world clip distance changed",
                        )
                        transform = cam.matrix_world.to_euler().to_matrix().to_4x4()
                        transform.translation = cam.matrix_world.translation
                    project.place_domain(i, len(placements) + offset, obj, transform)
        if matrices is None:
            matrix = np.array(transform, dtype=np.float32)[:3].T
            placements.extend([matrix] * len(ids))
        else:
            if domain:
                matrices[ordinal] = np.asarray(transform, np.float32)[:3].T
            if len(ids) == 1:
                placements.append(ordinal)
                if not domain and not active and current == expected:
                    repeat = ids, current[:2], key[0], key[1]
            else:
                placements.extend([ordinal] * len(ids))
        # Pointers belong only to the current frame_set result.
        if partition and first_source(sources, ids[0], key[1], label):
            for i, corners in deformed(obj, capture, ids, partition, reader.data):
                start = capture["assets"][i]["base"]
                if not np.array_equal(
                    corners, base["corners"][start : start + len(corners)]
                ):
                    shapes[i] = corners
        if active:
            for slot in obj.material_slots:
                mat = project.material_slot(slot.material)
                key = mat.name_full
                if key in active and key not in animated_materials:
                    reader.programs.pop(key, None)
                    program = reader.program(mat)
                    check(
                        not program.get("boundary")
                        and not program["node_graph"]["original_coordinates"],
                        f"{key}: animated program needs geometry bindings",
                    )
                    animated_materials[key] = program
    initial = project.initial_domain[0] if project.initial_domain is not None else None
    check(initial == capture.get("camera_medium"), "camera crossed a volume boundary")
    if project.post.get("empty_geometry"):
        placements.append(base["transforms"][0].reshape(4, 3))
    check(index == len(records) and strand == len(base["hair"]), "animated visibility")
    check(len(reader.images) == base["images"], "animated image atlas")
    if matrices is not None:
        placements = matrices[placements]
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
        "world_map": bool(sky_bytes),
        "lamps": lights,
        "lamp_ranges": ranges,
        "placements": changed.tolist(),
        "meshes": list(shapes),
        "materials": animated_materials,
    }
    if selections:
        delta["selections"] = selections
    packet = json.dumps(delta, allow_nan=False)
    (reader.out / f"step-{step}.json").write_text(packet)
    return path.stat().st_size + len(packet) + sky_bytes


def capture_shutter(engine, dg, scene, reader):
    import fragments

    project = reader.project
    steps = project.post.get("shutter")
    frames = reader.req.get("sequence_frames")
    if frames:
        shutter = steps or [{"offset": 0.0}]
        steps = [{"offset": frame - frames[0] + step["offset"]}
                 for frame in frames for step in shutter]
    if not steps or reader.req.get("shutter_index") or reader.req.get("still"):
        return
    cache = "sequence_cache" if frames else "shutter_cache"
    path = reader.out / "summary.json"
    summary = json.loads(path.read_text())
    try:
        if frames:
            # Only reuse a single render layer with a fixed integration and
            # output contract. Time-dependent geometry is checked per sample.
            check(len(summary.get("pass_plan", {})) <= 1, "multiple view layers")
            check(not animated(dg.scene_eval.original), "animated scene settings")
            check(not project.post.get("empty_geometry"), "empty frame")
            check(not reader.req.get("bake_fields"), "baked input")
            check(not project.fixed, "objects excluded from motion blur")
            check(not any(m.camera and frames[0] < m.frame <= frames[-1]
                          for m in dg.scene_eval.timeline_markers), "camera cut")
        check(not project.post.get("stroke_geometry"), "view-dependent strokes")
        check(not (fragments.textures or fragments.pending), "UV field baking")
        check(frames or not scene["stats"]["strands"], "hair")
        coordinates = [] if frames else None
        world_changes = not project.mirrored_volume and animated_shader(
            dg.scene_eval.world, world=True, coordinates=coordinates
        )
        if world_changes or coordinates:
            check(project.world_medium is None, "animated world medium")
            pixels = sum(
                size[0] * size[1]
                for size in (scene["environment"], scene["camera_environment"])
                if size
            )
            if frames and pixels:
                length = max(1, ((256 << 20) // (12 * pixels) + 1) // len(shutter))
                frames = frames[:length]
                steps = steps[:len(frames) * len(shutter)]
            check(
                pixels * 12 * (len(steps) - 1) <= 256 << 20,
                "animated environment budget",
            )
        records, active, strands = bindings(dg, scene, reader)
        reader.geom.flush()
        reader.transforms.flush()
        base = {
            "hair": strands,
            "bulk": bool(frames and len(records) >= 1024 and not (strands or project.fixed)),
            "choices": instance_choices(records, scene)
            if frames and not (strands or active or project.domains)
            else {},
            "camera": summary["camera"],
            "animated_world": world_changes,
            "world_coordinates": None if world_changes else coordinates,
            "clip": dg.scene_eval.camera.data.clip_end,
            "world_medium": project.world_medium.name_full
            if project.world_medium
            else None,
            "corners": np.memmap(
                reader.out / "corners.bin", dtype="<f4", mode="r"
            ).reshape(-1, 8),
            "transforms": np.memmap(
                reader.out / "instances.bin", dtype="<f4", mode="r"
            ).reshape(-1, 16)[:, :12],
            "images": len(reader.images),
            "links": (
                project.receivers.groups,
                project.receivers.unlisted,
                project.receivers.overrides,
            ),
        }
        start = frames[0] if frames else project.post["frame"] + project.post["subframe"]
        total = 0
        for i, entry in enumerate(steps[1:], 1):
            instant = start + entry["offset"]
            frame = math.floor(instant)
            engine.frame_set(frame, subframe=instant - frame)
            total += sample(dg, scene, reader, records, active, base, i)
            check(total <= 256 << 20, "temporal delta budget")
        (reader.out / "shutter-cache").touch(exist_ok=False)
        summary[cache] = {
            "captures": 1,
            "deltas": len(steps) - 1,
            "bytes": total,
        }
        if frames:
            (reader.out / "sequence-ready").touch(exist_ok=False)
            summary[cache]["frames"] = frames
            if project.post.get("shutter"):
                summary["shutter_cache"] = {"captures": 1, "deltas": len(shutter) - 1}
        summary["notes"] = sorted(set(summary["notes"]) | project.notes)
    except (
        ValueError,
        AttributeError,
        TypeError,
        RuntimeError,
        KeyError,
        IndexError,
        OSError,
    ) as error:
        # The first snapshot is immutable. If any time sample needs a full
        # capture, all remaining samples go through the established path.
        summary[cache] = {"captures": 0 if frames else len(steps), "reason": str(error)}
        if frames:
            # Never let an incomplete patch leak into a fresh read.
            (reader.out / "shutter-cache").unlink(missing_ok=True)
            (reader.out / "sequence-ready").unlink(missing_ok=True)
    path.write_text(json.dumps(summary, allow_nan=False))
