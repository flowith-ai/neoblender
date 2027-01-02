"""Blender RENDER dependencies to native two-level Metal buffers. No chart bake."""

import json
import os
import sys
import time
import traceback
from contextlib import nullcontext
from pathlib import Path

import bpy
import numpy as np

req = json.loads(sys.argv[-1])
if not req.get("project"):
    sys.path.insert(0, str(Path(__file__).resolve().parent / "bridge"))
workers = req.get("workers", 0)
if workers:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from material_pool import WorkerAtlas, wait

    if req.get("base") or not 1 <= workers <= 3:
        raise ValueError("workers only support fresh captures")
    wait([Path(req["out"]) / f"worker-{n}" / "ready" for n in range(workers)])
start = time.perf_counter()
if req.get("parallel_post"):
    # The parent starts the compositor only after the following begin fence.
    # perf_counter uses a shared monotonic timebase across macOS processes.
    with (Path(req["out"]) / "first-clock").open("x") as clock:
        clock.write(repr(start))
if workers or req.get("staged"):
    (Path(req["out"]) / "begin").touch(exist_ok=False)
if req.get("project") and not globals().get("loaded_project"):
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from preflight import check_file

    try:
        check_file(req)
    except Exception as error:
        (Path(req["out"]) / "error.txt").write_text(str(error))
        raise
if not globals().get("loaded_project") and (
    bpy.ops.wm.open_mainfile(filepath=req["blend"], load_ui=False, use_scripts=False)
    != {"FINISHED"}
    or (bpy.app.autoexec_fail and not req.get("project"))
):
    reason = bpy.app.autoexec_fail_message if bpy.app.autoexec_fail else req["blend"]
    raise RuntimeError(f"project load failed (embedded scripts are disabled): {reason}")
project = None
if req.get("project"):
    # The CLI supplies these modules in its private, embedded bridge.
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import project_capture as project

    if req.get("track_inputs"):
        import export_dependencies
        initial_inputs = export_dependencies.observe(bpy)
    from generated_coords import render_color, texture_bounds
    from surfaces import ProjectSurface

    try:
        project.configure(req)
    except Exception as error:
        project.failure(Path(req["out"]), error)
        raise
opened = time.perf_counter()
alpha = bpy.context.scene.render.film_transparent
# The export-only configuration sets its own view. Preserve the actual
# project transform for a same-session first-frame composition.
view = bpy.context.scene.view_settings
project_view = (view.view_transform, view.look, view.gamma, view.use_curve_mapping)
project_post = bpy.context.scene.render.use_compositing
from config import out, sc
from material_inputs import active, color, source
from node_graph import Compiler, pointiness

sys.path.insert(0, str(Path(__file__).resolve().parent))
if req.get("pillow"):
    sys.path.append(req["pillow"])
from atlas_surface import Surface
from export_cache import (
    AtlasWriter,
    link_snapshot,
    patch_scene,
    placement_edits,
    vector_block,
)

if req.get("bulk_mesh"):
    sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "first_frame"))
    from bulk_mesh import Batch
from render_tangent import mikk_on_render_triangles, submit
from strand_cache import StrandWriter, checked_paths, checked_roots, copy_paths, curve_batches

base = Path(req["base"]) if req.get("base") else None
version = bpy.app.build_hash.decode()
atlas = (
    WorkerAtlas(out, version, workers) if workers else AtlasWriter(out, version, base)
)
if project and not workers:
    atlas.async_raw = atlas.async_pack = True
    atlas.native_png = req.get("native_png", False) and os.environ.get("NB_PACK_IMAGES") == "1"
parts = {"triangulate_ms": 0.0, "write_ms": 0.0, "tangents_ms": 0.0}
batch = None


def timed(fn):
    def measured(*args):
        t = time.perf_counter()
        result = fn(*args)
        parts[fn.__name__] = parts.get(fn.__name__, 0) + time.perf_counter() - t
        return result

    return measured


def data(items, field, n=1, dtype=np.float32):
    # Only the known dense mesh arrays. Keep owned copies even when
    # Blender exposes a contiguous span, never a view across RNA calls.
    if project and len(items) >= 2048 and field in {"co", "vertex_index", "loops", "uv", "vertices"}:
        from bulk_mesh import borrowed

        raw = borrowed(items, field, n, dtype)
        if raw is not None:
            return raw.copy()
    a = np.empty(len(items) * n, dtype=dtype)
    items.foreach_get(field, a)
    return a.reshape(-1, n)


def target(mat):
    out = next(
        n
        for n in mat.node_tree.nodes
        if n.type == "OUTPUT_MATERIAL"
        and n.is_active_output
        and n.target in ("CYCLES", "ALL")
    )
    return source(out.inputs[0]) or source(out.inputs[1])


images = {}
programs = {}
materials = []
assets = []
lamps = []
warnings = []
channel_bindings = []
stats = {
    "degenerate": 0,
    "points": 0,
    "corners": 0,
    "extra": 0,
    "strands": 0,
    "triangles": 0,
    "expanded": 0,
    "placements": 0,
}
seen = {}


edits = req.get("edits") or {}
incremental = req.get("incremental", False)
controls = {
    "images": {},
    "lights": [],
    "materials": {},
    "lens": sc.camera.data.lens,
    "version": bpy.app.build_hash.decode(),
}
if incremental:
    previous = json.loads((base / "controls.json").read_text())
    snapshot = json.loads((base / "native.json").read_text())
    if (
        previous["version"] != controls["version"]
        or snapshot["frame"] != sc.frame_current
    ):
        raise ValueError("renderer or frame changed, capture again")
    if any(
        bpy.data.images.get(key) and bpy.data.images[key].is_dirty
        for key in previous["images"]
    ):
        raise ValueError("dirty pixels")


def set_controls():
    if not isinstance(edits, dict) or set(edits) - {
        "lens",
        "lights",
        "materials",
        "locations",
    }:
        raise ValueError("unsupported incremental edit")
    for name, xyz in edits.get("locations", {}).items():
        o = bpy.data.objects[name]
        if (
            o.type != "MESH"
            or o.parent
            or o.children
            or o.constraints
            or o.particle_systems
            or o.modifiers
            or o.animation_data
            or o.data.shape_keys
            or o.library
            or o.is_instancer
            or any(
                not isinstance(u, (bpy.types.Collection, bpy.types.Scene))
                for u in bpy.data.user_map(subset=[o])[o]
            )
        ):
            raise ValueError("dependent geometry requires full capture")
        o.location = xyz
    if "lens" in edits:
        sc.camera.data.lens = float(edits["lens"])
    for name, energy in edits.get("lights", {}).items():
        bpy.data.lights[name].energy = float(energy)
    for change in edits.get("materials", []):
        m = bpy.data.materials[change["name"]]
        socket = m.node_tree.nodes[change["node"]].inputs[change["socket"]]
        if socket.is_linked or socket.type != "VALUE":
            raise ValueError("expected an unlinked numeric socket")
        socket.default_value = float(change["value"])


def update_snapshot(dg, cam):
    moved = edits.get("locations", {})
    locations = {}
    if edits.get("lights") or moved:
        for item in dg.object_instances:
            if not item.show_self:
                continue
            if edits.get("lights") and item.object.type == "LIGHT":
                lamp(item.object, item.matrix_world)
            name = item.object.name_full
            if name in moved:
                if item.is_instance or name in locations:
                    raise ValueError("instanced geometry requires full capture")
                locations[name] = list(item.matrix_world.translation)
    if locations.keys() != moved.keys():
        raise ValueError("missing moved object")
    if edits.get("lights"):
        if [a[0] for a in controls["lights"]] != [a[0] for a in previous["lights"]]:
            raise ValueError("lamp order changed")
    else:
        lamps.extend(snapshot["lamps"])
    for change in edits.get("materials", []):
        program(bpy.data.materials[change["name"]].evaluated_get(dg))
    if atlas.written or atlas.hits:
        raise ValueError("changed texture set, capture again")
    delta = patch_scene(snapshot, cam, lamps, programs)
    if locations:
        columns = placement_edits(base, snapshot["assets"], locations)
        if columns:
            delta["locations"] = columns
    if not delta:
        raise ValueError("edit had no effect")
    parts["change"] = link_snapshot(base, out, delta)
    stats.clear()
    stats.update(snapshot["stats"])
    warnings.extend(snapshot["notes"])
    channel_bindings.extend(snapshot.get("channel_bindings", []))


def visibility(o):
    return (
        o.visible_camera
        | (o.visible_diffuse << 1)
        | (o.visible_glossy << 2)
        | (o.visible_transmission << 3)
        | (o.visible_shadow << 4)
        | (o.visible_volume_scatter << 5)
    )


def shadow_terminator_geometry_offset(o):
    # Prefer the evaluated object's RNA. Older Blender versions used Cycles
    # settings. An explicit zero disables this correction.
    key = "shadow_terminator_geometry_offset"
    value = getattr(o, key, None)
    if value is None:
        value = getattr(getattr(o, "cycles", None), key, 0.1)
    if not 0.0 <= value <= 1.0:
        raise ValueError(f"invalid {key} on {o.name}")
    return float(value)


@timed
def program(mat):
    key = mat.name_full
    if key not in programs:
        compiler = ProjectSurface if project else Surface
        c = compiler(
            out,
            images,
            atlas,
            controls["images"],
            previous["images"] if incremental else None,
        )
        s = c.material(mat) if project else c.compile(target(mat), mat)
        controls["materials"][key] = [
            [n.name, j, v.name, v.default_value]
            for n in mat.node_tree.nodes
            for j, v in enumerate(n.inputs)
            if v.type == "VALUE"
            and not v.is_linked
            and v.enabled
            and hasattr(v, "default_value")
        ][:20]
        s.update(channels=c.channels, name=key)
        programs[key] = s
        print(
            "MATERIAL",
            key,
            len(c.ops),
            [a[0] for a in c.leaves],
            c.channels,
            flush=True,
        )
    return programs[key]


def bind(mat, lo, hi, o):
    if project:
        mat = project.material_slot(mat)
        with project.context(o.name_full, mat.name_full):
            try:
                m = program(mat).copy()
            except (ValueError, KeyError, IndexError, NotImplementedError) as error:
                if project.strict:
                    raise
                # Exhausted instruction/closure budgets cannot be recovered
                # inside a full register file. Keep other material slots.
                project.notes.add(f"{o.name_full} / {mat.name_full} / {error}: using default surface")
                m = program(project.default).copy()
                m["name"] = mat.name_full
            project.diagnostics(m)
        m["project_object"] = o.name_full
        matte = project.camera_matte(o)
        if matte:
            m["camera_matte"] = matte
        if project.selectors():
            m["matte_mask"] = project.selection_mask(o, mat)
        m["emission_sampling"] = getattr(mat.cycles, "emission_sampling", "AUTO")
    else:
        m = program(mat).copy()
    scale = np.divide(1.0, hi - lo, out=np.zeros(3), where=hi != lo)
    axes = np.eye(4)[:3].tolist()
    m["node_instance"] = [
        *axes,
        [*lo.tolist(), 0],
        [*scale.tolist(), 0],
        list(o.color),
        [0.0, 0.0, 0.0, o.pass_index],
        [mat.pass_index, 0.0, 0.0, 0.0],
        *axes,
    ]
    if "boundary" in m:
        volume = m.pop("boundary")
        m["medium_index"] = len(materials)
        interior = dict(volume, node_instance=m["node_instance"])
        if project:
            interior.update(project_object=o.name_full, surface_node=volume.get("surface_node", "Volume"))
        materials.append(interior)
    materials.append(m)
    return m


def channel(mesh, kind, name, corners, ix, material):
    if project and kind == "island":
        from generated_coords import island_colors

        values = island_colors(len(mesh.vertices), data(mesh.edges, "vertices", 2, np.int32))
        return np.repeat(values[corners[ix], None], 3, axis=1)
    if kind == "uv":
        layer = mesh.uv_layers.get(name)
        if layer:
            if project and not project.usable_uv(layer, len(corners), material):
                return np.zeros((len(ix), 2), np.float32)
            return data(layer.data, "uv", 2)[ix]
    # Cycles looks up the named geometry attribute even for UV Map. A
    # same-name corner color takes priority over an unrelated active UV.
    if project and name == "__ACTIVE_COLOR__":
        layer = render_color(mesh.color_attributes)
    else:
        layer = mesh.attributes.get(name)
    formats = {
        "FLOAT": ("value", 1),
        "FLOAT2": ("vector", 2),
        "FLOAT_VECTOR": ("vector", 3),
        "FLOAT_COLOR": ("color", 4),
        "BYTE_COLOR": ("color", 4),
    }
    if layer and project and kind == "attr":
        formats.update(INT=("value", 1), BOOLEAN=("value", 1))
    domains = ("POINT", "CORNER", "FACE", "EDGE") if project and kind == "attr" else ("POINT", "CORNER")
    if layer and layer.domain in domains and layer.data_type in formats:
        field, n = formats[layer.data_type]
        dtype = {"BOOLEAN": np.bool_, "INT": np.int32}.get(layer.data_type, np.float32)
        raw = data(layer.data, field, n, dtype).astype(np.float32, copy=False)
        if layer.domain == "FACE":
            # A triangulated polygon still owns all its original corners.
            starts = data(mesh.polygons, "loop_start", 1, np.int32).ravel()
            a = raw[np.searchsorted(starts, ix, side="right") - 1]
        elif layer.domain == "EDGE":
            # Interpolate the incident edge mean at each triangle vertex.
            edges = data(mesh.edges, "vertices", 2, np.int32)
            values = np.zeros((len(mesh.vertices), n), np.float32)
            for side in edges.T:
                np.add.at(values, side, raw)
            degree = np.bincount(edges.ravel(), minlength=len(mesh.vertices))
            values /= np.maximum(degree, 1)[:, None]
            a = values[corners[ix]]
            project.notes.add(
                f"{project.current_object} / {material['name']} / {name}: approximating edge values by vertex averages"
            )
        else:
            indices = corners[ix] if layer.domain == "POINT" else ix
            a = raw.take(indices, axis=0) if project else raw[indices]
        if kind == "uv":
            channel_bindings.append(
                [mesh.name, kind, name, layer.domain, layer.data_type]
            )
        return np.repeat(a, 3, axis=1) if n == 1 else a
    if project:
        project.missing_channel(material, kind, name, layer)
    elif layer is not None:
        warnings.append(
            [mesh.name, "unsupported " + kind, name, layer.domain, layer.data_type]
        )
    else:
        channel_bindings.append([mesh.name, kind, name, "absent", "black"])
    result = np.zeros((len(ix), 4), np.float32)
    result[:, 3] = 1
    return result


if project:
    from bulk_mesh import Curvature

    curvatures = Curvature()


deferred_tangents = []
ngons = {}


def has_ngons(mesh):
    addr = mesh.as_pointer()
    if addr not in ngons:
        sizes = data(mesh.polygons, "loop_total", 1, np.int32)
        ngons[addr] = bool(np.any(sizes > 4))
    return ngons[addr]


def write_tangents(mesh, name, idx, index, fallback=None):
    then = time.perf_counter()
    try:
        mesh.calc_tangents(uvmap=name)
        values = np.column_stack(
            (
                data(mesh.loops, "tangent", 3)[idx],
                data(mesh.loops, "bitangent_sign")[idx],
            )
        )
    except RuntimeError as error:
        if fallback is None:
            raise
        print("TANGENT", mesh.name, str(error), flush=True)
        p, cn, normals, tex = fallback
        args = p, cn[idx], normals[idx], tex[idx] if batch else tex
        jobs = parts.get("tangent_fallbacks", 0)
        if workers:
            submit(out / f"worker-{jobs % workers}", index, *args)
            values = None
        else:
            values = mikk_on_render_triangles(*args)
        parts["tangent_fallbacks"] = jobs + 1
    if values is not None:
        with (out / f"attr{index}.rgba").open("xb") as file:
            values.astype("<f4", copy=False).tofile(file)
    parts["tangents_ms"] += 1000 * (time.perf_counter() - then)


@timed
def mesh_object(o, mesh):
    if batch:
        record = batch.get(mesh)
        if record is None:
            return []
        p, cn, normals, active_uv, slots = record
    else:
        tris = mesh.loop_triangles
        if not tris:
            return []
        p = data(mesh.vertices, "co", 3)
        cn = data(mesh.loops, "vertex_index", 1, np.int32).ravel()
        normals = data(mesh.corner_normals, "vector", 3)
        tid = data(tris, "loops", 3, np.int32)
        face = mesh.attributes.get("material_index") if project else None
        if project and face is None:
            slots = [(0, tid)]
        else:
            indices = None
            if face and face.domain == "FACE" and face.data_type == "INT":
                indices = data(face.data, "value", 1, np.int32).ravel()
            if indices is not None and len(indices) and indices.min() == indices.max():
                slots = [(int(indices[0]), tid)]
            else:
                mids = data(tris, "material_index", 1, np.int32).ravel()
                slots = [(int(slot), tid[mids == slot]) for slot in np.unique(mids)]
    # Axis reductions on a strided view avoid the general 3-way ufunc loop.
    lo = np.array([row.min() for row in p.T])
    hi = np.array([row.max() for row in p.T])
    terminator = shadow_terminator_geometry_offset(o)
    ids = []
    if project:
        lo, hi = texture_bounds(mesh, lo, hi)
    sphere_tangents = curvature = uv_data = None
    last_uv = None
    for group_index, (slot, loops) in enumerate(slots):
        if project and not 0 <= slot < len(o.material_slots) and slot != 0:
            # Evaluated meshes with missing library overrides can have stale
            # polygon indices. Clamp to a real slot before touching RNA.
            issue = f"{o.name_full} / {mesh.name_full}: missing material slot {slot}"
            if project.strict:
                raise ValueError(issue)
            project.notes.add(f"{issue}, using first available surface")
            slot = 0
        mat = o.material_slots[slot].material if slot < len(o.material_slots) else None
        m = bind(mat, lo, hi, o)
        graph = m["node_graph"]
        rest = None
        if project:
            rest = project.generated(o, mesh, m, p, lo, hi)
        elif (
            graph.get("original_coordinates")
            or mat.displacement_method != "BUMP"
            and any(
                n.type == "OUTPUT_MATERIAL" and n.inputs["Displacement"].is_linked
                for n in mat.node_tree.nodes
            )
        ):
            raise ValueError("unevaluated true displacement " + mat.name)
        idx = loops.ravel()
        n = len(idx)
        uv = (
            mesh.uv_layers.get(graph["uv_name"])
            if graph["uv_name"]
            else next(
                (l for l in mesh.uv_layers if l.active_render), mesh.uv_layers.active
            )
        )
        if project and uv and not project.usable_uv(uv, len(cn), m):
            uv = None
        elif project and graph["uv_name"] and not uv:
            project.missing_channel(m, "uv", graph["uv_name"], None)
        # A Normal Map or Tangent node can name a different UV set.
        # Texture Coordinate.UV and an empty UV Map always read the
        # render-active layer, even if a tangent source is absent.
        tangent_uv = uv
        if project and graph["uv_name"]:
            uv = next((l for l in mesh.uv_layers if l.active_render), mesh.uv_layers.active)
            if uv and not project.usable_uv(uv, len(cn), m):
                uv = None
        if batch:
            tex = active_uv
            if graph["uv_name"] and not project:
                tex = batch.array(uv.data, "uv", 2) if uv else None
        elif uv:
            # Slots share the same loop array. Retain at most one UV map
            # within this mesh, never a view across a depsgraph update.
            if not project or uv.name != last_uv:
                uv_data = data(uv.data, "uv", 2)
                last_uv = uv.name
            tex = uv_data.take(idx, axis=0) if project else uv_data[idx]
        else:
            tex = np.zeros((n, 2), np.float32)
        if project and tex is not None:
            tex = project.finite_attribute(tex, m, uv.name if uv else "UV")
        attr = graph["attribute"]
        if attr == "__POINTINESS__":
            if curvature is None:
                args = p, data(mesh.vertices, "normal", 3), data(mesh.edges, "vertices", 2, np.int32)
                curvature = curvatures.evaluate(pointiness, *args) if project else pointiness(*args)
            values = np.ones((n, 4), np.float32)
            values[:, :3] = curvature[cn[idx], None]
        elif attr:
            values = channel(mesh, "attr", attr, cn, idx, m)
        elif project and "MikkTSpace" in graph["needs"] and not graph["uv_name"] and not uv:
            from render_tangent import spherical_tangents
            if sphere_tangents is None:
                sphere_tangents = spherical_tangents(p, cn, normals, slots)
            values = sphere_tangents[group_index]
            m["node_instance"][10][3] = 1.0
        elif "MikkTSpace" in graph["needs"] and tangent_uv:
            index = len(materials) - 1
            m["node_attr"] = index
            m["node_instance"][10][3] = 1.0
            if req.get("staged") and not has_ngons(mesh):
                # Keep Blender API work on this thread and inside this
                # render callback. Retain no object-instance iterator data.
                deferred_tangents.append((mesh, tangent_uv.name, idx.copy(), index))
            else:
                # Send n-gons first so worker-side Mikk overlaps the quads.
                tangent_tex = tex
                if project and (not uv or tangent_uv.name != uv.name):
                    tangent_tex = data(tangent_uv.data, "uv", 2)[idx]
                write_tangents(mesh, tangent_uv.name, idx, index, (p, cn, normals, tangent_tex))
            values = None
        else:
            values = None
        if values is not None:
            if project:
                values = project.finite_attribute(values, m, attr or "Tangent")
            m["node_attr"] = len(materials) - 1
            values.astype("<f4", copy=False).tofile(
                out / f"attr{len(materials) - 1}.rgba"
            )
        for kind, name in m["channels"]:
            if project and kind == "object":
                v = project.object_values(o, name, m, n)
            else:
                v = rest[cn[idx]] if kind == "generated" else channel(mesh, kind, name, cn, idx, m)
            if project:
                v = project.finite_attribute(v, m, name)
            if project and v.shape == (n, 4) and v.dtype == np.float32 and v.flags.c_contiguous:
                v.tofile(extra)
            else:
                rgba = np.zeros((n, 4), np.float32)
                rgba[:, 3] = 1
                rgba[:, : v.shape[1]] = v
                rgba.tofile(extra)
        if batch:
            batch.submit(record, loops, None, None, False, tex, local=True)
        elif project and n >= 8192 and project.material_slot(mat).displacement_method == "BUMP":
            from bulk_mesh import write_local

            write_local(geom, p, cn, normals, idx, tex)
        else:
            vertices = np.column_stack([p[cn[idx]], normals[idx], tex]).astype("<f4", copy=False)
            if project:
                with project.context(o.name_full, m["name"]):
                    try:
                        project.displace(o, mat, p, loops, cn, normals, vertices, mesh, data, stats)
                    except (ValueError, KeyError, NotImplementedError) as error:
                        if project.strict:
                            raise
                        vertices[:, :3] = p[cn[idx]]
                        project.notes.add(f"{o.name_full} / {m['name']} / Displacement: {error}, using evaluated mesh")
            vertices.tofile(geom)
        if project:
            project.register_domain(len(assets), m)
        ids.append(len(assets))
        assets.append(
            {
                "name": o.name,
                "mat": len(materials) - 1,
                "base": stats["corners"],
                "count": n // 3,
                "stride": 0,
                "channel": stats["extra"],
                "shadow_terminator_geometry_offset": terminator,
            }
        )
        stats["extra"] += n * len(m["channels"])
        stats["corners"] += n
        stats["triangles"] += n // 3
    return ids


def path_source(o, ps):
    s = ps.settings
    md = next(
        (
            m
            for m in o.modifiers
            if m.type == "PARTICLE_SYSTEM" and m.particle_system == ps
        ),
        None,
    )
    if not md or not md.show_render or s.type != "HAIR" or s.render_type != "PATH":
        return
    n = len(ps.child_particles)
    parents = len(ps.particles)
    first = parents if n else 0
    n = n or parents
    if not n:
        return
    material = o.material_slots[s.material - 1].material if 0 < s.material <= len(o.material_slots) else None
    return md, parents, first, n, material


@timed
def paths(o, ps, emitter_start):
    source = path_source(o, ps)
    if not source:
        return
    md, parents, first, n, mat = source
    s = ps.settings
    m = bind(mat, np.zeros(3), np.ones(3), o)
    if project:
        project.strand_diagnostics(m, s.name)
    step = (1 << s.render_step) + 1
    stride = step + 2  # Endpoint padding for cubic Catmull-Rom segments.
    if n * stride + stats["points"] > 44000000:
        raise ValueError("curve allocation budget")
    print("HAIR", o.name, s.name, parents, n, step, flush=True)
    total = 0
    mesh = o.data
    uv = next((j for j, l in enumerate(mesh.uv_layers) if l.active_render), 0)
    mode = m["channels"]
    # A single attribute fits in the legacy root. For several, keep the
    # active UV intact and interleave all named values in strand order.
    packed = project and len(mode) > 1
    if packed:
        m["strand_channels"] = [stats["extra"], stats["strands"]]
    parent = ps.particles[0]
    # The render depsgraph provides child paths in world coordinates. Keep
    # original endpoints, taper and source emitter coordinates for each strand.
    co = ps.co_hair
    pages = checked_paths(ps, o, first, n, step, bpy.app.build_hash)
    cached = None
    if pages is not None:
        cached = checked_roots(ps, md, mesh, first, n, uv, mode, bpy.app.build_hash)
        if cached is not None:
            parts["bulk_roots"] = parts.get("bulk_roots", 0) + n
        parts["bulk_keys"] = parts.get("bulk_keys", 0) + n * step
    print("BULK", s.name, pages is not None, flush=True)
    steps = range(step)
    profile = (
        s.radius_scale,
        s.tip_radius,
        s.root_radius,
        s.shape,
        sum(abs(v) for v in o.matrix_world.to_scale()) / 3.0,
        s.use_close_tip,
    )

    def emitter_uv(ids, layer):
        return vector_block(
            (
                ps.uv_on_emitter(md, particle=parent, particle_no=i, uv_no=layer)
                for i in ids
            ),
            len(ids),
            2,
        )

    for begin in range(first, first + n, max(64, 262144 // step)):
        ni = min(first + n - begin, max(64, 262144 // step))
        ids = range(begin, begin + ni)
        coords = (
            copy_paths(pages, begin - first, ni, step)
            if pages is not None
            else vector_block(
                (co(object=o, particle_no=i, step=j) for i in ids for j in steps),
                ni,
                step,
                3,
            )
        )
        root = np.zeros((ni, 8), np.float32)

        # Cycles numbers curves across the visible systems of one object.
        # Negative one-based IDs distinguish the new ordering from legacy
        # snapshots, which stored the RNA particle number (including parents).
        ordinal = stats["strands"] - emitter_start + begin - first
        root[:, 3] = -np.arange(ordinal + 1, ordinal + ni + 1, dtype=np.float32)
        if cached is not None:
            sel = slice(begin - first, begin - first + ni)
            root[:, :2] = cached[0][sel]
            if cached[1] is not None:
                root[:, 4:7] = cached[1][sel]
                root[:, 7] = 1
        loaded_uv = None
        if cached is None and mesh.uv_layers:
            root[:, :2] = emitter_uv(ids, uv)
            loaded_uv = uv
        if packed:
            layers = np.zeros((ni, len(mode), 4), np.float32)
        if cached is None and mode:
            for slot, (kind, name) in enumerate(mode):
                if kind == "uv":
                    layer = mesh.uv_layers.find(name)
                    if project and layer < 0 and begin == first:
                        project.missing_channel(m, kind, name, None)
                    if packed and layer >= 0:
                        layers[:, slot, :2] = emitter_uv(ids, layer)
                        layers[:, slot, 3] = 1
                    elif layer >= 0 and layer != loaded_uv:
                        root[:, :2] = emitter_uv(ids, layer)
                        loaded_uv = layer
                else:
                    layer = mesh.vertex_colors.find(name)
                    if layer >= 0:
                        target = layers[:, slot] if packed else root[:, 4:8]
                        target[:, :3] = vector_block(
                            (
                                ps.mcol_on_emitter(
                                    md, particle=parent, particle_no=i, vcol_no=layer
                                )
                                for i in ids
                            ),
                            ni,
                            3,
                        )
                        target[:, 3] = 1
                    elif project and begin == first:
                        project.missing_channel(m, kind, name, None)
                    elif begin == first:
                        warnings.append([o.name, "missing strand color", name])
        if packed:
            for slot, (kind, _) in enumerate(mode):
                if kind != "uv":
                    rgb = layers[:, slot, :3]
                    rgb[:] = np.where(rgb <= 0.04045, rgb / 12.92, ((rgb + 0.055) / 1.055) ** 2.4)
            layers.tofile(extra)
            stats["extra"] += ni * len(mode)
        elif root[0, 7]:
            rgb = root[:, 4:7]
            rgb[:] = np.where(
                rgb <= 0.04045, rgb / 12.92, ((rgb + 0.055) / 1.055) ** 2.4
            )
        strands.append(coords, root, profile)
        total += ni
    if total:
        index = len(assets)
        assets.append(
            {
                "name": s.name,
                "mat": len(materials) - 1,
                "base": stats["points"],
                "count": total,
                "stride": stride,
                "channel": stats["strands"],
            }
        )
        place([index], np.eye(4), o, 0)
        stats["strands"] += total
        stats["points"] += total * stride


def modern_curves(o):
    """Copy the render component (including generated hair), in object space."""
    curves = o.data
    count = len(curves.curves)
    if not count:
        return []
    n = len(curves.points)
    if n + 2 * count + stats["points"] > 44000000:
        raise ValueError(f"{o.name_full}: curve allocation budget")
    offsets = data(curves.curve_offset_data, "value", 1, np.int32).ravel()
    if len(offsets) != count + 1 or offsets[-1] != n:
        raise ValueError(f"{o.name_full}: invalid curve offsets")
    attrs = curves.attributes
    coords = data(attrs["position"].data, "vector", 3)
    radius = attrs.get("radius")
    radii = data(radius.data, "value").ravel() if radius else np.full(n, 0.005, np.float32)
    face = attrs.get("material_index")
    slots = data(face.data, "value", 1, np.int32).ravel() if face else np.zeros(count, np.int32)
    cyclic = attrs.get("cyclic")
    if cyclic and data(cyclic.data, "value", 1, np.bool_).any():
        issue = f"{o.name_full} / Curves: cyclic strands treated as open hair"
        if project.strict:
            raise ValueError(issue)
        project.notes.add(issue)
    if np.any(np.diff(offsets) < 2):
        project.notes.add(f"{o.name_full} / Curves: skipping strands with fewer than two points")
    if not n:
        return []
    lo, hi = coords.min(axis=0), coords.max(axis=0)
    channels = {}

    def values(name, material, kind):
        if name not in channels:
            attr = attrs.get(name)
            fmt = {
                "FLOAT2": ("vector", 2), "FLOAT_VECTOR": ("vector", 3),
                "FLOAT_COLOR": ("color", 4), "BYTE_COLOR": ("color", 4),
                "FLOAT": ("value", 1), "INT": ("value", 1),
            }
            if not attr or attr.domain not in ("POINT", "CURVE") or attr.data_type not in fmt:
                if material:
                    project.missing_channel(material, kind, name, attr)
                return None
            field, width = fmt[attr.data_type]
            arr = data(attr.data, field, width, np.int32 if attr.data_type == "INT" else np.float32)
            if attr.domain == "POINT":
                issue = f"{o.name_full} / {name}: varying Curves attribute sampled at the root"
                if project.strict:
                    raise ValueError(issue)
                project.notes.add(issue)
                arr = arr[np.minimum(offsets[:-1], n - 1)]
            channels[name] = np.repeat(arr, 3, axis=1) if width == 1 else arr
        return channels[name]

    uv = values("surface_uv_coordinate", None, "uv")
    assets_here = []
    for slot, step, order in curve_batches(offsets, slots):
        if not 0 <= slot < len(o.material_slots):
            if slot:
                issue = f"{o.name_full} / Curves: missing material slot {slot}"
                if project.strict:
                    raise ValueError(issue)
                project.notes.add(f"{issue}, using first available surface")
            slot = 0
        mat = o.material_slots[slot].material if o.material_slots else None
        m = bind(mat, lo, hi, o)
        project.strand_diagnostics(m, curves.name)
        if any(kind == 15 for kind, _, _ in m["node_graph"]["leaves"]):
            project.notes.add(
                f"{o.name_full} / {m['name']} / Principled Hair BSDF: Chiang scattering, "
                "ribbon visibility and self-shadowing in dense fur may differ from Cycles"
            )
        mode = m["channels"]
        arrays = [values(name, m, kind) for kind, name in mode]
        if len(mode) > 1:
            m["strand_channels"] = [stats["extra"], stats["strands"]]
        block = max(1, 262144 // step)
        for start in range(0, len(order), block):
            ids = order[start : start + block]
            ix = offsets[ids, None] + np.arange(step, dtype=np.int32)
            root = np.zeros((len(ids), 8), np.float32)
            root[:, 3] = -1 - ids
            if uv is not None:
                root[:, :2] = uv[ids, :2]
            if len(mode) > 1:
                packed = np.zeros((len(ids), len(mode), 4), np.float32)
            for index, arr in enumerate(arrays):
                if arr is None:
                    continue
                if len(mode) == 1 and mode[index][0] == "uv":
                    root[:, :2] = arr[ids, :2]
                    continue
                dst = packed[:, index] if len(mode) > 1 else root[:, 4:8]
                dst[:, 3] = 1
                dst[:, :arr.shape[1]] = arr[ids]
            if len(mode) > 1:
                packed.tofile(extra)
                stats["extra"] += len(ids) * len(mode)
            strands.append(coords[ix], root, radii[ix], modern=True)
        assets_here.append(len(assets))
        assets.append(dict(name=curves.name, mat=len(materials) - 1, base=stats["points"],
                           count=len(order), stride=step + 2, channel=stats["strands"]))
        stats["points"] += len(order) * (step + 2)
        stats["strands"] += len(order)
    return assets_here


@timed
def place(ids, matrix, o, rnd, instance=None):
    if not ids:
        return
    # Own the matrix before the depsgraph iterator advances. Pack a whole
    # block of transforms in column-major order in flush().
    cols = np.array(matrix, dtype=np.float32, copy=True)[:3]
    mask = visibility(o)
    if project and project.receivers.groups:
        mask |= project.receivers.mask(o) << 6
    placement = stats["placements"] + len(records) + 1 if project else 0
    for i in ids:
        if project and instance is not None:
            material = materials[assets[i]["mat"]]
            if material.get("instance_fields"):
                project.instance_fields.bind(instance, placement, material, project.notes, project.strict)
        if project and i in project.domains:
            project.place_domain(i, stats["placements"] + len(records), o, matrix)
        records.append((cols, (i, mask, rnd, placement)))
        if not assets[i]["stride"]:
            stats["expanded"] += assets[i]["count"]
    if len(records) > 16384:
        flush()


def flush():
    if records:
        matrices, metadata = zip(*records)
        block = np.empty((len(records), 16), dtype="<f4")
        block[:, :12].reshape(-1, 4, 3)[:] = np.asarray(matrices).transpose(0, 2, 1)
        block[:, 12:] = metadata
        block.tofile(transforms)
        stats["placements"] += len(records)
        records.clear()


def lamp(o, m):
    light = o.data
    if project and project.portal(o):
        return
    em = active(light.node_tree, "OUTPUT_LIGHT")
    rgb = np.array(light.color) * light.energy * 2**light.exposure
    if project:
        rgb, profile = project.lamp_power(o, em, rgb, out)
    elif em:
        if em.type != "EMISSION" or em.inputs[1].is_linked:
            raise ValueError("linked light " + o.name)
        rgb *= np.array(color(em.inputs[0])) * em.inputs[1].default_value
    k = ["AREA", "POINT", "SUN", "SPOT"].index(light.type)
    axis = m.col[0].xyz
    other = m.col[1].xyz
    x = axis.length * light.size if k == 0 else getattr(light, "shadow_soft_size", 0)
    y = (
        other.length
        * (light.size_y if light.shape in ("RECTANGLE", "ELLIPSE") else light.size)
        if k == 0
        else getattr(light, "angle", 0)
    )
    if k == 0 and light.shape in ("DISK", "ELLIPSE"):
        k = 4
    direction = axis.normalized()
    mask = visibility(o)
    if max(rgb) > 0:
        if project:
            mask = project.record_light(o, mask, profile)
            if light.type == "SPOT":
                k = 5  # point source with explicit cone in x.xy
                direction = project.spot_cone(light)
        controls["lights"].append([light.name_full, light.energy])
        lamps.append(
            [
                [*m.translation, k],
                [*direction, x],
                [*other.normalized(), y],
                [*-m.col[2].xyz.normalized(), float(light.use_shadow)],
                [*rgb.tolist(), mask],
                project.lamp_weights(o) if project else [
                    light.diffuse_factor,
                    light.specular_factor,
                    light.transmission_factor,
                    light.volume_factor,
                ],
            ]
        )


def camera(o, static_sky=None):
    m = o.matrix_world.normalized()
    c = o.data
    d = -m.col[2].xyz
    dof = c.dof
    focus = (
        abs((dof.focus_object.matrix_world.translation - m.translation).dot(d))
        if dof.focus_object
        else dof.focus_distance
    )
    frame = c.view_frame(scene=sc)
    ortho = project and c.type == "ORTHO"
    x = [v.x if ortho else v.x / -v.z for v in frame]
    y = [v.y if ortho else v.y / -v.z for v in frame]
    if project and c.type == "PANO":
        x = y = [-c.fisheye_fov / 2, c.fisheye_fov / 2]
    radius = 0.5 if ortho else 0.0005 * c.lens
    aperture = radius / max(0.00001, dof.aperture_fstop) if dof.use_dof else 0.0
    if static_sky is not None:
        sky = static_sky
    elif project:
        bounds = np.array([min(x), min(y), max(x), max(y)], np.float32)
        sky = project.background(sc.world, out, (np.array(m.to_3x3(), np.float32), bounds), ortho)
    else:
        bg = active(sc.world.node_tree, "OUTPUT_WORLD")
        if bg.type != "BACKGROUND" or bg.inputs[1].is_linked:
            raise ValueError("linked environment")
        sky = np.asarray(color(bg.inputs[0])) * bg.inputs[1].default_value
    cy = sc.cycles
    return [
        [*m.translation, c.clip_start],
        [*d, focus],
        [*m.col[0].xyz, aperture],
        [*m.col[1].xyz, c.clip_end],
        [min(x), min(y), max(x), max(y)],
        [*sky, float(sc.render.film_transparent)],
        [
            cy.max_bounces,
            cy.diffuse_bounces,
            cy.glossy_bounces,
            cy.transmission_bounces,
        ],
        [
            cy.transparent_max_bounces,
            cy.volume_bounces,
            cy.blur_glossy,
            cy.filter_width,
        ],
        [
            cy.sample_clamp_direct,
            cy.sample_clamp_indirect,
            float(cy.caustics_reflective),
            float(cy.caustics_refractive),
        ],
        [
            getattr(getattr(sc.world, "light_settings", None), "distance", 10.0),
            dof.aperture_blades,
            dof.aperture_ratio,
            dof.aperture_rotation,
        ],
    ]


def publish_programs(dg, cam):
    # Discover mesh and strand programs in the same order as bind(). Keep
    # no instance handles across iterations. program() memoizes image IDs
    # and nodes, while actual bindings still come from the geometry pass.
    seen_meshes = set()
    round_curves = False
    separate_channels = False
    for instance in dg.object_instances:
        o = instance.object
        if instance.show_self and o.type == "LIGHT":
            separate_channels |= bool(o.visible_diffuse) != bool(o.visible_glossy)
        if instance.show_particles:
            for ps in o.particle_systems:
                src = path_source(o, ps)
                if src:
                    round_curves = True
                    program(src[-1])
        if not instance.show_self or o.type != "MESH":
            continue
        mesh = o.data
        key = (o.original.as_pointer(), mesh.as_pointer())
        if key in seen_meshes or not mesh.polygons:
            continue
        seen_meshes.add(key)
        face = mesh.attributes.get("material_index")
        slots = np.unique(data(face.data, "value", 1, np.int32)) if face else [0]
        for slot in slots:
            program(o.material_slots[int(slot)].material)
    hint = {
        "inputs": {
            "depth": cam[6][0],
            "radius": cam[7][3],
            "w": sc.render.resolution_x,
            "h": sc.render.resolution_y,
            "round": round_curves,
            "separate_channels": separate_channels and not sc.cycles.use_light_tree,
        },
        "programs": list(programs.values()),
    }
    (out / "programs.json").write_text(json.dumps(hint, allow_nan=False))
    return time.perf_counter()


def empty_acceleration_structure(dg):
    # Metal requires an instance descriptor and a nonempty primitive buffer.
    # A zero intersection mask excludes this primitive from every ray. The
    # native camera, sky, transparency and postprocessing stay unchanged.
    project.post["empty_geometry"] = True
    project.notes.add(f"{sc.name} / {project.layer.name}: no renderable geometry, rendering background only")
    m = program(project.default).copy()
    m["node_instance"] = [*np.eye(4)[:3].tolist(), [0,0,0,0], [1,1,1,0], [1,1,1,1],
                          [0,0,0,0], [0,0,0,0], *np.eye(4)[:3].tolist()]
    materials.append(m)
    assets.append(dict(name=dg.scene_eval.name, mat=len(materials)-1, base=stats["corners"],
                       count=1, stride=0, channel=stats["extra"], shadow_terminator_geometry_offset=0.0))
    vertices = np.zeros((3,8), dtype="<f4")
    vertices[1,0] = vertices[2,1] = 1
    vertices[:,5] = 1
    vertices.tofile(geom)
    stats["corners"] += 3
    stats["triangles"] += 1
    records.append((np.eye(4,dtype=np.float32)[:3], (len(assets)-1, 0, 0, 1)))
    flush()


class Export(bpy.types.RenderEngine):
    bl_idname = "NB_INSTANCE_CAPTURE"
    bl_label = "Native instance capture"

    def render(self, dg):
        global complete
        try:
            assert dg.mode == "RENDER"
            parts["depsgraph"] = time.perf_counter() - opened
            if project:
                project.check_view(dg)
            cam = camera(dg.scene_eval.camera)
            if incremental:
                update_snapshot(dg, cam)
                self.end_result(self.begin_result(0, 0, 1, 1))
                complete = True
                return
            global \
                batch, \
                published_at, \
                published_atlas, \
                layout_at, \
                geometry_at, \
                manifest_at
            if req.get("precompile") and layout_at is None:
                layout_at = publish_programs(dg, cam)
                (out / "graph").touch(exist_ok=False)
            packer = Batch(geom, parts) if req.get("bulk_mesh") else nullcontext()
            # Batch drains all native jobs and drops the borrowed RNA views
            # before the graph callback returns, including on failure.
            with packer as batch:
                for i in dg.object_instances:
                    o = i.object
                    if project:
                        project.current_object = o.name_full
                    if i.show_particles:
                        emitter_start = stats["strands"]
                        for ps in o.particle_systems:
                            paths(o, ps, emitter_start)
                    if not i.show_self:
                        continue
                    matrix = project.transform(i) if project else i.matrix_world
                    if o.type == "LIGHT":
                        lamp(o, matrix)
                    elif o.type in ("CURVE", "FONT", "SURFACE"):
                        # Blender 5.3 enumerates evaluated mesh components separately
                        # from legacy curve containers. Converting those containers a
                        # second time also emits phantom particle copies. Cycles
                        # synchronizes mesh components, not each container.to_mesh().
                        stats["legacy_containers"] = (
                            stats.get("legacy_containers", 0) + 1
                        )
                        continue
                    elif project and o.type == "META":
                        # Only the basis of a metaball family has a surface.
                        key = (o.original.as_pointer(), o.data.as_pointer())
                        if key not in seen:
                            mesh = o.to_mesh()
                            try:
                                seen[key] = mesh_object(o, mesh) if mesh else []
                            finally:
                                o.to_mesh_clear()
                        place(seen[key], matrix, o, project.random_id(i), i)
                    elif o.type == "MESH":
                        stats["mesh_records"] = stats.get("mesh_records", 0) + 1
                        key = (o.original.as_pointer(), o.data.as_pointer())
                        if key not in seen:
                            seen[key] = mesh_object(o, o.data)
                        place(
                            seen[key],
                            matrix,
                            o,
                            project.random_id(i) if project else (i.random_id & 0xFFFFFFFF) / 4294967296.0,
                            i,
                        )
                    elif project and o.type == "CURVES":
                        key = (o.original.as_pointer(), o.data.as_pointer())
                        if key not in seen:
                            seen[key] = modern_curves(o)
                        place(seen[key], matrix, o, project.random_id(i), i)
                    elif o.type in ("VOLUME", "POINTCLOUD", "CURVES", "META"):
                        message = f"{o.name_full}: unsupported {o.type} geometry"
                        if not project or project.strict:
                            raise ValueError(message)
                        project.notes.add(f"{message}, object omitted")
                    elif project:
                        project.check_object(o)
                flush()
                strands.finish()
                if project and not stats["placements"]:
                    empty_acceleration_structure(dg)
                scene = {
                    "basis": "catmull_rom",
                    "assets": assets,
                    "materials": materials,
                    "lamps": lamps,
                    "light_tree": bool(sc.cycles.use_light_tree),
                    "stats": stats,
                    "camera": cam,
                    "notes": warnings,
                    "channel_bindings": channel_bindings,
                    "frame": sc.frame_current,
                    "width": sc.render.resolution_x,
                    "height": sc.render.resolution_y,
                    "atlas_bytes": sum(size * 16 for _, size in images.values()),
                }
                if project:
                    project.finish(scene, dg, out)
                (out / "controls.json").write_text(
                    json.dumps(controls, allow_nan=False)
                )
                (out / "native.json").write_text(json.dumps(scene, allow_nan=False))
                # Shader planning can proceed once the material program,
                # environment and graph inputs are immutable. Texture workers
                # and Blender still own their output until writer-ready/exit.
                if project and req.get("compile_ahead") and not project.post.get("shutter"):
                    import fragments

                    if not fragments.pending:
                        (out / "program-ready").touch(exist_ok=False)
                # Only graph layout and stream counts are stable here. Batch
                # still owns borrowed mesh buffers until its context exits.
                if req.get("early") and req.get("staged"):
                    manifest_at = time.perf_counter()
                    if req.get("precompile"):
                        (out / "manifest").touch(exist_ok=False)
                    else:
                        layout_at = manifest_at
                        (out / "graph").touch(exist_ok=False)
            batch = None
            if project and (project.post.get("shutter") or req.get("sequence_frames")):
                from temporal import capture_shutter

                capture_shutter(self, dg, scene, sys.modules[__name__])
            if req.get("early"):
                # The second fence permits reading the finished geometry.
                for stream in (geom, extra, points, roots, intercept, transforms):
                    stream.flush()
                if req.get("staged"):
                    geometry_at = time.perf_counter()
                    (out / "layout").touch(exist_ok=False)
                    try:
                        for task in deferred_tangents:
                            write_tangents(*task)
                    finally:
                        deferred_tangents.clear()
                published_atlas = atlas.finish()
                published_at = time.perf_counter()
                (out / "ready").touch(exist_ok=False)
            self.end_result(self.begin_result(0, 0, 1, 1))
            complete = True
        except Exception:  # noqa: BLE001 - bpy swallows callback errors. Check completion below.
            if project and atlas.pool:
                atlas.pool.shutdown()
            if project:
                project.failure(out, sys.exc_info()[1])
            traceback.print_exc()
            print("failed", stats, flush=True)


complete = False
published_atlas = published_at = layout_at = geometry_at = manifest_at = None
records = []
sc.render.use_compositing = False
sc.render.film_transparent = alpha
bpy.utils.register_class(Export)
sc.render.engine = Export.bl_idname
set_controls()
before_evaluation = False
restored = None
if req.get("reuse_from"):
    from restart import restore

    restored = restore(
        req,
        out,
        bpy.app.binary_path,
        bpy.utils.blend_paths(absolute=True, packed=False),
        sc.frame_current,
        (sc.render.resolution_x, sc.render.resolution_y),
    )
if restored:
    # The first clock and begin fence precede opening the project. Only
    # publish after all dependencies and all streams have been checked.
    warnings = restored["notes"]
    channel_bindings = restored.get("channel_bindings", [])
    stats = restored["stats"]
    published_atlas = {"hits": restored["textures"], "written": 0}
    layout_at = manifest_at = geometry_at = published_at = time.perf_counter()
    for fence in ("graph", "manifest", "layout", "ready"):
        (out / fence).touch(exist_ok=False)
    complete = True
elif req.get("precompile") and req.get("staged") and not incremental:
    from program_hint import publish

    try:
        layout_at = publish(sc, Compiler, target, out)
    except (
        AttributeError,
        IndexError,
        KeyError,
        RuntimeError,
        TypeError,
        ValueError,
    ) as exc:
        # Modifiers, generated images and linked datablocks may need the
        # evaluated scene. In that case keep the original discovery pass.
        print("PREVIEW deferred to render graph", exc, flush=True)
    else:
        before_evaluation = True
        (out / "graph").touch(exist_ok=False)
if not restored and incremental:
    bpy.ops.render.render()
elif not restored:
    with (
        (out / "corners.bin").open("x+b") as geom,
        (out / "channels.bin").open("xb") as extra,
        (out / "points.bin").open("xb") as points,
        (out / "roots.bin").open("xb") as roots,
        (out / "arcs.bin").open("xb") as intercept,
        (out / "instances.bin").open("xb") as transforms,
        StrandWriter(roots, points, intercept, stats) as strands,
    ):
        if project:
            bpy.ops.render.render(layer=project.layer.name)
        else:
            bpy.ops.render.render()
if (
    not complete
    or not (out / ("delta.json" if incremental else "native.json")).is_file()
):
    raise RuntimeError("incomplete export")
print(
    "RESULT",
    json.dumps(
        {
            "stats": stats,
            "atlas": published_atlas if published_atlas is not None else atlas.finish(),
            "before_evaluation": before_evaluation,
            "restored": restored,
            "started_at": start,
            "manifest_ms": 1000 * (manifest_at - start)
            if manifest_at is not None
            else None,
            "geometry_ms": 1000 * (geometry_at - start)
            if geometry_at is not None
            else None,
            "layout_ms": 1000 * (layout_at - start) if layout_at is not None else None,
            "published_ms": 1000 * (published_at - start)
            if published_at is not None
            else None,
            "parts": parts,
            "seconds": time.perf_counter() - start,
            "open_ms": 1000 * (opened - start),
            "notes": warnings,
            "channel_bindings": channel_bindings,
            "external": sorted(set(bpy.utils.blend_paths(absolute=True, packed=False)))
            if req.get("seal")
            else None,
        }
    ),
    flush=True,
)


if project and req.get("track_inputs"):
    export_dependencies.finish(bpy, initial_inputs, out, req.get("_sample_dependent", False))

# The CLI can keep this Blender process as its color-managed film writer.
# Only signal after closing the entire snapshot. No GPU work or project
# scripts run here while the parent owns the film.
if project and req.get("retain_writer"):
    import runpy

    summary = json.loads((out / "summary.json").read_text())
    if (
        len(summary["pass_plan"]) <= 1
        and not summary.get("bake_fields")
        and not summary.get("shutter")
        and stats["corners"] + stats["points"] <= 15_000_000
    ):
        (out / "writer-ready").touch(exist_ok=False)
        if os.read(0, 1) == b"1":
            view.view_transform, view.look, view.gamma, view.use_curve_mapping = project_view
            # The capture engine has no named passes. Switching back restores
            # Depth, Mist and the other saved Render Layers sockets before
            # the compositor substitutes our own input images.
            if summary["compositing"]:
                from compositor import image_only

                if not image_only(sc, summary["pass_plan"]):
                    sc.render.engine = summary["saved_engine"]
            sc.render.use_compositing = project_post
            runpy.run_path(str(out / "finish.py"), init_globals={"retained_scene": sc})
