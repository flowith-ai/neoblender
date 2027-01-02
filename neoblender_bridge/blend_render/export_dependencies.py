"""Enumerate file-backed inputs, or decline reuse for an open-ended graph."""

import json
import os
from pathlib import Path


def tile_paths(path, image):
    """Expand the saved tile set, never infer tiles from a single example."""
    tiles = [tile.number for tile in image.tiles]
    if not tiles or len(set(tiles)) != len(tiles) or min(tiles) < 1001:
        raise ValueError("unresolved tile set")
    packed = len(image.packed_files)
    if packed == len(tiles):
        return set()
    if packed or path.count("<UDIM>") + path.count("<UVTILE>") != 1:
        raise ValueError("ambiguous or partially packed image tiles")
    files = set()
    for number in tiles:
        v, u = divmod(number - 1001, 10)
        files.add(path.replace("<UDIM>", str(number)).replace("<UVTILE>", f"u{u + 1}_v{v + 1}"))
    return files


def inputs(bpy):
    data = bpy.data
    if not data.filepath or not data.is_saved:
        raise ValueError("unsaved document")
    if data.volumes or data.cache_files or data.movieclips:
        raise ValueError("volume, movie or external point cache")
    if any(image.source not in {"FILE", "GENERATED", "VIEWER", "TILED"} for image in data.images):
        raise ValueError("animated image")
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
    templates = set()
    for image in data.images:
        if image.source == "FILE" and not image.packed_file:
            paths.add(bpy.path.abspath(image.filepath, library=image.library))
        elif image.source == "TILED":
            template = bpy.path.abspath(image.filepath, library=image.library)
            tiles = tile_paths(template, image)
            paths.update(tiles)
            # The reader loads individual tile image IDs. Blender may
            # collapse '..' in their file names when resolving a library.
            paths.update(os.path.normpath(path) for path in tiles)
            templates.add(os.path.realpath(template))
    for path in bpy.utils.blend_paths(absolute=True, packed=False):
        if ("<UDIM>" in path or "<UVTILE>" in path) and os.path.realpath(path) in templates:
            continue
        paths.add(path)
    # Missing links, individual tiles and cache paths are inputs too.
    # Record only definite ENOENT, never permission or expansion errors.
    files = {}
    missing = []
    for path in sorted(paths):
        if not path or not os.path.isabs(path) or any(c in path for c in "#*?<>"):
            raise ValueError("unresolved external input")
        try:
            st = os.stat(path)
        except FileNotFoundError:
            if path == data.filepath:
                raise ValueError("missing main document")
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


def finish(bpy, start, folder, sample_dependent):
    end = observe(bpy)
    if start != end:
        end = {"reason": "dependencies changed during evaluation"}
    end["sample_dependent"] = sample_dependent
    try:
        (Path(folder) / "inputs.json").write_text(json.dumps(end), encoding="utf-8")
    except (OSError, ValueError, UnicodeError):
        pass
