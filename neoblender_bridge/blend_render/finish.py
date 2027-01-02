"""Write the independent native Combined film through the project's OCIO settings."""

import json
import os
import sys
from pathlib import Path

import bpy
import numpy as np

job = json.loads(sys.argv[-1])
folder = Path(job["out"])
info = json.loads((folder / "summary.json").read_text())
w, h = info["width"], info["height"]
spp = np.float32(job["samples"])
compositing = info["compositing"] and job.get("compositor", True)


def floats(path, shape):
    if path.stat().st_size != np.prod(shape) * 4:
        raise ValueError(f"invalid native film size for {path.name}")
    return np.memmap(path, dtype="<f4", mode="r", shape=shape)[::-1]


def image(name, values, color=False):
    if not np.isfinite(values).all():
        raise ValueError(f"nonfinite native {name} film")
    if values.ndim == 2:
        values = values[..., None]
    if values.shape[-1] != 4:
        rgba = np.ones((h, w, 4), dtype=np.float32)
        rgba[..., :3] = values
        values = rgba
    if info.get("render_window") and not info["crop_to_border"]:
        # Blender keeps the full canvas but clears pixels outside the
        # region on every pass, before any compositor effects.
        left, top, width, height = info["render_window"]
        bottom = h - top - height
        masked = np.zeros_like(values)
        region = np.s_[bottom : bottom + height, left : left + width]
        masked[region] = values[region]
        values = masked
    result = bpy.data.images.new(f"NeoBlender {name}", width=w, height=h, alpha=True, float_buffer=True)
    if not color:
        result.colorspace_settings.name = "Non-Color"
    result.alpha_mode = "PREMUL"
    result.pixels.foreach_set(values.ravel())
    result.update()
    return result


def load_layer(path, name):
    layer = json.loads((path / "summary.json").read_text())
    if (layer["width"], layer["height"], layer["view_layer"]) != (w, h, name):
        raise ValueError(f"{name}: mismatched native layer")
    raw = floats(path / "combined-0.film", (h, w, layer["film_planes"], 4))
    plan = info["pass_plan"].get(name, {}) if compositing else {}
    pins = plan.get("passes", []) if compositing else ["Image"]
    gain = np.float32(layer["film_exposure"])
    for pin in pins:
        if pin in {"Image", "Noisy Image"}:
            pixels = raw[:, :, 0] / spp
            if pin == "Image" and layer["denoising"]:
                # Keep coverage from the camera. Only RGB is denoised.
                pixels[..., :3] = floats(path / "denoised.rgb", (h, w, 3))
                pixels[pixels[..., 3] <= 0, :3] = 0
            pixels[..., :3] *= gain
        elif pin == "Alpha":
            pixels = raw[:, :, 0, 3] / spp
        elif pin == "Depth":
            pixels = raw[:, :, 1, 3]
        elif pin == "Mist":
            pixels = raw[:, :, 3, 3] / spp
        elif pin == "Normal":
            pixels = raw[:, :, -1, :3] / spp
        elif pin in {"Denoising Normal", "Denoising Albedo"}:
            pixels = floats(path / (pin.split()[-1].lower() + ".rgb"), (h, w, 3))
        else:
            index = {"Emission": 1, "Ambient Occlusion": 2, "Environment": 3}[pin]
            pixels = raw[:, :, index, :3] / spp
            if index != 2:
                pixels *= gain
        images[name, pin] = image(pin, pixels, pin in {"Image", "Noisy Image"})
    for i, selection in enumerate(plan.get("mattes", [])):
        mask = np.clip(raw[:, :, 4 + i // 4, i % 4] / spp, 0, 1)
        images[tuple(selection["key"])] = image(selection["kind"], mask)


# A single-layer still may already own a fully loaded project. Multi-layer
# jobs and compositor retries always use a clean copy of the original.
scene = globals().get("retained_scene")
if scene is None:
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
if os.name == "nt":
    # High saved PNG compression levels can take seconds after tracing.
    # Keep the lossless pixels and OCIO transform, and honor lower levels.
    settings.compression = min(settings.compression, 25)
scene.render.dither_intensity = 0
# EOF is cancellation, including when the CLI exits unexpectedly. The
# parent only signals after all strata and denoising completed.
if job.get("wait_for_film") and os.read(0, 1) != b"1":
    raise SystemExit(0)
images = {}
primary = info["view_layer"]
load_layer(folder, primary)
if compositing:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from compositor import compose

    for name, path in job.get("layer_paths", {}).items():
        load_layer(Path(path), name)
    compose(scene, scene.view_layers[primary], images, w, h, folder / "result.png")
else:
    images[primary, "Image"].save_render(str(folder / "result.png"), scene=scene)
