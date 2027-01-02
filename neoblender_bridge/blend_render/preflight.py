"""Cheap structural checks for large single-scene files, before viewport evaluation."""

import sys
from pathlib import Path

import bpy
from node_graph import require
from world import preflight


def check_camera(camera):
    data = camera.data
    if data.type == "PANO":
        require(
            data.panorama_type == "FISHEYE_EQUIDISTANT",
            f"{camera.name_full}: unsupported PANO camera {data.panorama_type}",
        )
        require(
            not data.shift_x and not data.shift_y,
            f"{camera.name_full}: shifted fisheye camera",
        )
    else:
        require(
            data.type in {"PERSP", "ORTHO"},
            f"{camera.name_full}: unsupported {data.type} camera",
        )


def check_file(job):
    # configure() checks the active camera, view layer and world before
    # rendering. When background load is lazy, importing the entire scene
    # as a separate library only duplicates that work.
    if "--disable-depsgraph-on-file-load" in sys.argv:
        return
    source = Path(job["blend"])
    if job.get("shutter_index") or job.get("still") or source.stat().st_size < 128 * 1024 * 1024:
        return
    # Opening the file normally builds a viewport depsgraph. Accessing the
    # scene as a library first needs no modifier, particle or geometry evaluation.
    # Do not guess the active scene, time-dependent camera or active view layer.
    with bpy.data.libraries.load(str(source), link=False) as (catalog, data):
        if len(catalog.scenes) == 1:
            data.scenes = catalog.scenes
    if not data.scenes or data.scenes[0] is None:
        return
    scene = data.scenes[0]
    enabled = [layer for layer in scene.view_layers if layer.use]
    name = job.get("layer")
    choices = [layer for layer in enabled if not name or layer.name == name]
    if not choices and not name and not job.get("strict"):
        return
    require(choices, f"select one enabled --layer from {[v.name for v in enabled]}")
    if job.get("frame") is None and not scene.timeline_markers:
        camera = scene.camera
        if not camera and not job.get("strict"):
            return
        require(camera, f"scene {scene.name}: no active camera")
        check_camera(camera)
    if len(choices) == 1 and job.get("strict"):
        world = getattr(choices[0], "world_override", None) or scene.world
        if world:
            try:
                preflight(world)
            except ValueError as error:
                raise ValueError(f"World / {world.name} / {error}") from error
