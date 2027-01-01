"""Write the independent native Combined film through the project's OCIO settings."""

import json
import sys
from pathlib import Path

import bpy
import numpy as np

job = json.loads(sys.argv[-1])
folder = Path(job["out"])
info = json.loads((folder / "summary.json").read_text())
w, h = info["width"], info["height"]
film = folder / "combined-0.film"
if film.stat().st_size != w * h * 48:
    raise ValueError("invalid native Combined film size")
raw = np.memmap(film, dtype="<f4", mode="r", shape=(h, w, 3, 4))
pixels = raw[::-1, :, 0] / np.float32(job["samples"])
if not np.isfinite(pixels).all():
    raise ValueError("nonfinite native Combined film")
# Read the saved view curves as well as the look, display, exposure and gamma.
# Do not run the compositor or any scene render operator.
if bpy.ops.wm.open_mainfile(filepath=job["blend"], load_ui=False, use_scripts=False) != {"FINISHED"}:
    raise ValueError("cannot reload project color settings")
scene = bpy.context.scene
if job["frame"] is not None:
    scene.frame_set(info["frame"])
settings = scene.render.image_settings
settings.file_format = "PNG"
settings.color_mode = "RGBA"
settings.color_depth = "8"
scene.render.dither_intensity = 0
image = bpy.data.images.new("NeoBlender Combined", width=w, height=h, alpha=True, float_buffer=True)
image.alpha_mode = "PREMUL"
image.pixels.foreach_set(pixels.ravel())
image.save_render(str(folder / "result.png"), scene=scene)
