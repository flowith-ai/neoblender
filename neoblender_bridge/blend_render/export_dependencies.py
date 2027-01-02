"""Enumerate file-backed inputs, or decline reuse for an open-ended graph."""

import json
import os
from pathlib import Path


def inputs(bpy):
    data = bpy.data
    if not data.filepath or not data.is_saved:
        raise ValueError("unsaved document")
    if data.volumes or data.cache_files or data.movieclips:
        raise ValueError("volume, movie or external point cache")
    if any(image.source not in {"FILE", "GENERATED", "VIEWER"} for image in data.images):
        raise ValueError("animated or tiled image")
    if any(
        node.bl_idname.startswith(("GeometryNodeImport", "GeometryNodeSimulation", "GeometryNodeBake"))
        for group in data.node_groups if group.type == "GEOMETRY" for node in group.nodes
    ):
        raise ValueError("procedural file or simulation input")
    if any(mod.type in {"CLOTH", "FLUID", "SOFT_BODY", "DYNAMIC_PAINT", "MESH_CACHE", "MESH_SEQUENCE_CACHE"}
           for obj in data.objects for mod in obj.modifiers):
        raise ValueError("simulation or mesh cache")
    if any(s.rigidbody_world for s in data.scenes):
        raise ValueError("rigid body cache")
    if any(getattr(ps.point_cache, "use_external", False) or getattr(ps.point_cache, "use_disk_cache", False)
           for obj in data.objects for ps in obj.particle_systems):
        raise ValueError("particle disk cache")
    # Keep the spelling used for resolution. The reader checks both the
    # original path and its resolved target, including nested linked files.
    paths = {data.filepath}
    for library in data.libraries:
        if not library.packed_file:
            paths.add(bpy.path.abspath(library.filepath, library=library.parent))
    for image in data.images:
        if image.source == "FILE" and not image.packed_file:
            paths.add(bpy.path.abspath(image.filepath, library=image.library))
    # Main, linked libraries and referenced images must all resolve.
    # blend_paths can additionally retain old authoring paths (e.g.
    # appended node sources and disabled text scripts). Watch a definite
    # ENOENT for these exact names. Permission or expansion errors bypass.
    required = paths.copy()
    paths.update(bpy.utils.blend_paths(absolute=True, packed=False))
    files = {}
    missing = []
    for path in sorted(paths):
        if not path or not os.path.isabs(path) or any(c in path for c in "#*?<>"):
            raise ValueError("unresolved external input")
        try:
            st = os.stat(path)
        except FileNotFoundError:
            if path in required or not os.path.splitext(path)[1]:
                raise ValueError("missing library, texture or cache")
            missing.append(path)
            continue
        if not os.path.isfile(path):
            raise ValueError("open-ended external input")
        files[path] = (os.path.realpath(path), st.st_size, st.st_mtime_ns, st.st_ctime_ns)
    return dict(files=files, missing=missing, binary=bpy.app.binary_path, version=list(bpy.app.version),
                build=bpy.app.build_hash.decode("ascii"))


def observe(bpy):
    try:
        return inputs(bpy)
    except ValueError as exc:
        return {"reason": str(exc)}
    except Exception as exc:
        # An unsupported RNA data type must never prevent rendering.
        return {"reason": "cannot verify dependencies (" + type(exc).__name__ + ")"}


def finish(bpy, start, folder):
    end = observe(bpy)
    if start != end:
        end = {"reason": "dependencies changed during evaluation"}
    try:
        (Path(folder) / "inputs.json").write_text(json.dumps(end), encoding="utf-8")
    except (OSError, ValueError, UnicodeError):
        pass
