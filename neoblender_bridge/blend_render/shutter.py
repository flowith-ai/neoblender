"""Deterministic shutter quadrature in frame time, independent of spatial sampling."""

import math
from pathlib import Path

import numpy as np


def schedule(samples, duration, position, weights):
    """Stratify in exposure, conserving the exact integer camera budget.

    A stratum can represent multiple spatial samples. Its time is the
    midpoint in *cumulative exposure*, not the midpoint of a time bin.
    """
    start = {"START": 0.0, "CENTER": -0.5, "END": -1.0}[position]
    weights = np.maximum(np.asarray(weights, dtype=float), 0)
    integral = np.cumsum((weights[1:] + weights[:-1]) * 0.5)
    if not len(integral) or not 0 < integral[-1] < math.inf:
        raise ValueError("empty shutter curve")
    cdf = np.r_[0.0, integral / integral[-1]]
    t = np.linspace(0, 1, len(cdf))
    # Limit simultaneous geometry to one dependency graph. Long exposures
    # at high spp still need sufficient spatial samples in each stratum.
    count = min(32, samples)
    result = []
    for j in range(count):
        a, b = j * samples // count, (j + 1) * samples // count
        u = (a + b) / (2 * samples)
        offset = float(duration * (start + np.interp(u, cdf, t)))
        result.append({"offset": offset, "samples": b - a})
    return result


def apply(scene, req, notes, post):
    r = scene.render
    if req.get("still") or not r.use_motion_blur or r.motion_blur_shutter <= 0:
        return {}
    # Even the single-sample fallback depends on this option. Record the
    # decision at the requested frame, before evaluating any subframes.
    req["_sample_dependent"] = True
    camera = scene.camera.name_full
    problem = None
    if req["samples"] == 1:
        problem = "one camera sample"
    elif scene.cycles.rolling_shutter_type != "NONE":
        problem = "rolling shutter"
    else:
        curve = r.motion_blur_shutter_curve
        curve.initialize()
        weights = [curve.evaluate(curve.curves[0], i / 256) for i in range(257)]
        try:
            plan = schedule(req["samples"], r.motion_blur_shutter, r.motion_blur_position, weights)
        except (ValueError, KeyError) as error:
            problem = str(error)
    if problem:
        notes.add(f"{camera} / Motion Blur: {problem}, rendering without motion blur")
        return {}
    (Path(req["out"]) / "shutter-camera").write_text(camera)
    post["shutter"] = plan
    post["frame"] = scene.frame_current
    post["subframe"] = scene.frame_subframe
    notes.add(f"{camera} / Motion Blur: {len(plan)} shutter times, fast motion can show discrete steps")
    # Objects explicitly excluded from motion blur keep their frame transform.
    # A deforming mesh or an instancer may also need the original geometry.
    fixed = {}
    for obj in scene.objects:
        if obj.hide_render or obj.type in {"CAMERA", "EMPTY"}:
            continue
        if not obj.cycles.use_motion_blur:
            fixed[obj.name_full] = obj.matrix_world.copy()
            if obj.modifiers or getattr(obj.data, "shape_keys", None) or obj.is_instancer:
                notes.add(
                    f"{obj.name_full} / Motion Blur: fixed transform, deformation and instances still sampled"
                )
        elif not obj.cycles.use_deform_motion and (obj.modifiers or getattr(obj.data, "shape_keys", None)):
            notes.add(
                f"{obj.name_full} / Deformation: disabled deformation blur, evaluating geometry at shutter times"
            )
    instant = scene.frame_current + scene.frame_subframe + plan[req.get("shutter_index", 0)]["offset"]
    frame = math.floor(instant)
    scene.frame_set(frame, subframe=instant - frame)
    if not scene.camera or scene.camera.name_full != camera:
        raise ValueError(f"{camera} / Motion Blur: camera cut inside shutter")
    return fixed
