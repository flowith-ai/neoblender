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
if info["denoising"]:
    clean = folder / "denoised.rgb"
    if clean.stat().st_size != w * h * 12:
        raise ValueError("invalid denoised film size")
    # Keep coverage from the actual camera samples. Only RGB is denoised.
    pixels[..., :3] = np.memmap(clean, dtype="<f4", mode="r", shape=(h, w, 3))[::-1]
    if np.any(pixels[..., 3] < 1):
        pixels[pixels[..., 3] <= 0, :3] = 0
# Cycles film exposure is a linear multiplier on Combined. Apply it once,
# before compositing. The saved OCIO exposure (in stops) remains independent.
# Neither operation changes the coverage of a premultiplied sample.
gain = info["film_exposure"]
if gain != 1:
    pixels[..., :3] *= np.float32(gain)
if not np.isfinite(pixels).all():
    raise ValueError("nonfinite native Combined film")
# Read the saved view curves as well as the look, display, exposure and gamma.
if bpy.ops.wm.open_mainfile(filepath=job["blend"], load_ui=False, use_scripts=False) != {"FINISHED"}:
    raise ValueError("cannot reload project color settings")
scene = bpy.context.scene
if job["frame"] is not None:
    scene.frame_set(info["frame"])
if not scene.camera and info["compositing"]:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from fallback_camera import ensure_camera

    ensure_camera(scene, False, set())
settings = scene.render.image_settings
settings.media_type = "IMAGE"
settings.file_format = "PNG"
settings.color_mode = "RGBA"
settings.color_depth = "8"
scene.render.dither_intensity = 0
image = bpy.data.images.new("NeoBlender Combined", width=w, height=h, alpha=True, float_buffer=True)
image.alpha_mode = "PREMUL"
image.pixels.foreach_set(pixels.ravel())
if info["compositing"]:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from compositor import compose

    compose(scene, scene.view_layers[info["view_layer"]], image, w, h, folder / "result.png")
else:
    image.save_render(str(folder / "result.png"), scene=scene)
