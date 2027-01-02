"""Bind explicitly enumerated UDIM files to the regular project image VM."""

from pathlib import Path
from types import SimpleNamespace

from export_dependencies import tile_paths
from node_graph import require


def coordinates(number):
    v, u = divmod(number - 1001, 10)
    return u, v


def prepare(bpy):
    # Create standalone image IDs before entering the render depsgraph.
    # Leave Blender's active editing tile and the linked datablock unchanged.
    global resolved
    resolved = {}
    loaded = {}
    for im in list(bpy.data.images):
        if im.source != "TILED" or not im.users or not 1 <= len(im.tiles) <= 8:
            continue
        template = bpy.path.abspath(im.filepath, library=im.library)
        try:
            files = tile_paths(template, im)
            if not files:
                continue
            table = []
            for tile in im.tiles:
                u, v = coordinates(tile.number)
                path = template.replace("<UDIM>", str(tile.number)).replace("<UVTILE>", f"u{u+1}_v{v+1}")
                require(path in files, f"{im.name}: ambiguous tile")
                if not Path(path).is_file():
                    table.append((u, v, None))
                    continue
                key = path, im.colorspace_settings.name, im.alpha_mode
                if key not in loaded:
                    source = bpy.data.images.load(path, check_existing=False)
                    source.colorspace_settings.name = im.colorspace_settings.name
                    source.alpha_mode = im.alpha_mode
                    loaded[key] = source
                table.append((u, v, loaded[key]))
            resolved[im.name_full] = table
        except (OSError, RuntimeError, TypeError, ValueError):
            continue


resolved = {}


def sample(c, node, uv, alpha, image):
    tiles = resolved.get(node.image.name_full)
    require(tiles and node.projection == "FLAT", f"{node.name} / {node.image.name_full}: unresolved tiled image")
    # Keep both coordinates separate. A negative u must not select the
    # last tile in the previous row. Missing tiles use the missing-image color.
    cell = c.emit("vector", [uv, c.zero, c.zero, c.zero], 16)
    local = c.emit("vector", [uv, cell, c.zero, c.zero], 1)
    axes = [c.emit("channel", [cell], k) for k in (0, 1)]
    result = c.one if alpha else c.literal((1, 0, 1, 1))
    for u, v, tile in tiles:
        if tile is None:
            issue = f"{node.name} / {node.image.name_full}: missing image tile {1001 + u + 10 * v}"
            if issue not in c.issues:
                c.issues.append(issue)
            continue
        match = [c.emit("math", [a, c.literal(index), c.literal(0.25)], 16)
                 for a, index in zip(axes, (u, v))]
        weight = c.emit("math", [*match, c.zero], 2)
        view = SimpleNamespace(image=tile, interpolation=node.interpolation, extension=node.extension,
                               projection="FLAT", projection_blend=node.projection_blend,
                               outputs=node.outputs, name=node.name)
        result = c.emit("mix", [weight, result, image(view, local, alpha)], 0)
    return result
