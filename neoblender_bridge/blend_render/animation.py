"""Private one-process bridge for a CLI animation.

Blender evaluates the render graph and processes the native film. Only the
parent traces it. Requests are serialized, and EOF releases the worker.
"""

import gc
import hashlib
import json
import os
from pathlib import Path
import runpy
import sys
import traceback

import bpy

root = Path(__file__).resolve().parent
response = root / "reply.json"
initial = json.loads(sys.argv[-1])
search = sys.path[:]
modules = set(sys.modules)


def reply(data):
    staging = root / "sending"
    staging.write_text(json.dumps(data, allow_nan=False))
    os.replace(staging, response)


def open_file():
    if bpy.ops.wm.open_mainfile(filepath=initial["blend"], load_ui=False, use_scripts=False) != {"FINISHED"}:
        raise RuntimeError("could not open animation")
    return bpy.context.scene


def identify():
    scene = open_file()
    settings = scene.render
    # A completed PNG is reusable only with the same reader, project,
    # dependencies and output settings. Don't run an embedded text block.
    sys.path.insert(0, str(root))
    import export_dependencies

    external = set(bpy.utils.blend_paths(absolute=True, packed=False))
    external.add(initial["blend"])
    for image in bpy.data.images:
        if image.source == "TILED":
            path = bpy.path.abspath(image.filepath, library=image.library)
            try:
                external.update(export_dependencies.tile_paths(path, image))
            except ValueError:
                external.add(path)
    signature = hashlib.sha256()
    for key in sorted(external):
        signature.update(os.fsencode(key) + b"\0")
        if os.path.isabs(key) and os.path.isfile(key):
            with open(key, "rb") as file:
                signature.update(hashlib.file_digest(file, "sha256").digest())
        else:
            signature.update(b"missing\0")
    return dict(start=scene.frame_start, end=scene.frame_end, step=scene.frame_step,
                fps=settings.fps / settings.fps_base, blender=bpy.app.version_string,
                build=bpy.app.build_hash.decode("ascii"), input=signature.hexdigest())


def clear_reader():
    sys.path[:] = search
    # Per-capture module globals contain RNA handles, material programs
    # and export paths. Never retain them when files are reloaded.
    for name in set(sys.modules) - modules:
        source = getattr(sys.modules[name], "__file__", None)
        if source and Path(source).parent == root:
            del sys.modules[name]
    gc.collect()


def capture(job, loaded):
    args = dict(job, retain_writer=False, compile_ahead=False, track_inputs=False)
    sys.argv[-1] = json.dumps(args)
    result = runpy.run_path(str(root / "instanced.py"), init_globals={"loaded_project": loaded})
    scene = bpy.context.scene
    view = scene.view_settings
    view.view_transform, view.look, view.gamma, view.use_curve_mapping = result["project_view"]
    scene.render.use_compositing = result["project_post"]
    bpy.utils.unregister_class(result["Export"])


def finish(job, prepared):
    # Composition rewrites nodes. A layered graph, shutter subframe or
    # animated display setting needs the pristine project at the output time.
    meta = json.loads((Path(job["out"]) / "summary.json").read_text())
    scene = bpy.context.scene
    compose = meta["compositing"] and job.get("compositor", True)
    if not prepared and (compose or scene.animation_data or job.get("layer_paths")):
        scene = open_file()
        scene.frame_set(job["frame"])
    original = None
    if compose and not scene.animation_data and not job.get("layer_paths"):
        sys.path.insert(0, str(root))
        from compositor import image_only, trees

        tree = scene.compositing_node_group
        if tree and image_only(scene, meta["pass_plan"]) and len(list(trees(tree))) == 1:
            # Only the native image changes. Give compose a private top-level
            # graph each time so replacing the Render Layers sockets is safe.
            original = tree
            scene.compositing_node_group = tree.copy()
    existing = {im.as_pointer() for im in bpy.data.images}
    sys.argv[-1] = json.dumps(job)
    try:
        runpy.run_path(str(root / "finish.py"), init_globals={"retained_scene": scene})
    finally:
        if original:
            used = scene.compositing_node_group
            scene.compositing_node_group = original
            bpy.data.node_groups.remove(used)
        for im in list(bpy.data.images):
            if im.as_pointer() not in existing and im.source == "GENERATED":
                bpy.data.images.remove(im)
    return original is not None


def serve():
    reply(identify())
    loaded, prepared = True, False
    for request in sys.stdin.buffer:
        msg = json.loads(request)
        clear_reader()
        try:
            if msg["task"] == "capture":
                first, loaded, prepared = loaded, False, False
                capture(msg["job"], first)
            elif msg["task"] == "finish":
                reuse, prepared = prepared, False
                prepared = finish(msg["job"], reuse)
            else:
                raise ValueError("unknown animation operation")
        except Exception as exc:
            traceback.print_exc()
            reply({"error": str(exc) or type(exc).__name__})
        else:
            reply({"ok": True})


if bpy.app.version[:2] != (5, 3):
    raise ValueError(f"expected Blender 5.3, found {bpy.app.version_string}")
serve()
