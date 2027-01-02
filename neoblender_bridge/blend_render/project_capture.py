"""One disposable process per capture. Never save changes to the project."""

import json
import math
from contextlib import contextmanager

import bpy
import numpy as np
from compositor import usable
from generated_coords import (
    bind_generated,
    from_rest,
    request_rest_positions,
    volume_coordinates,
)
from light_range import emission_profile, lamp_flags, light_strength
from node_graph import require
from world import constant, radiance

current_object = ""
ranges = []
notes = set()
environment = None
post = {}


def dimensions(render, height):
    x, y = render.resolution_x, render.resolution_y
    if height is None:
        pct = render.resolution_percentage
        w, h = x * pct // 100, y * pct // 100
    else:
        w, h = round(height * x / y), height
    require(
        min(w, h) >= 4 and max(w, h) <= 65536 and w * h <= 10_000_000,
        f"image size {w} x {h} outside the native budget, use --height",
    )
    return w, h


def configure(req):
    global layer, default, current_object
    require(bpy.app.version[:2] == (5, 3), f"expected Blender 5.3, found {bpy.app.version_string}")
    # The CLI always uses --disable-autoexec and use_scripts=False. A
    # registered Text block may be unrelated to the frame. A blocked
    # driver, on the other hand, can change the evaluated scene.
    if bpy.app.autoexec_fail:
        reason = bpy.app.autoexec_fail_message
        texts = [t.name for t in bpy.data.texts if t.use_module]
        owners = [*bpy.data.objects, *bpy.data.node_groups, *bpy.data.materials, *bpy.data.worlds, *bpy.data.scenes]
        for data in owners:
            animation = data.animation_data
            if animation:
                for curve in animation.drivers:
                    d = curve.driver
                    if d.type == "SCRIPTED" and not d.is_simple_expression:
                        raise ValueError(f"{data.name_full} / {curve.data_path}: disabled script driver {d.expression}")
        require(reason in {f"Text '{name}'" for name in texts}, f"embedded scripts are disabled: {reason}")
        for name in texts:
            notes.add(f"{bpy.context.scene.name} / {name}: registered text script disabled, using saved data")
    for library in bpy.data.libraries:
        require(not library.is_missing, f"missing linked library {library.name_full}: {library.filepath}")
    scene = bpy.context.scene
    if req.get("frame") is not None:
        scene.frame_set(req["frame"])
    r = scene.render
    require(scene.camera, f"scene {scene.name}: no active camera")
    current_object = scene.camera.name_full
    require(not r.use_multiview, f"{current_object}: multiview is unsupported")
    require(not r.use_motion_blur, f"{current_object}: motion blur is unsupported")
    layers = [v for v in scene.view_layers if v.use]
    name = req.get("layer")
    if name:
        layers = [v for v in layers if v.name == name]
    require(
        len(layers) == 1, f"select one enabled --layer from {[v.name for v in scene.view_layers if v.use]}"
    )
    layer = bpy.context.scene.view_layers[layers[0].name]
    bpy.context.window.view_layer = layer
    if getattr(layer, "world_override", None):
        scene.world = layer.world_override
    post["compositing"] = req.get("compositor", True) and usable(scene, layer, notes)
    post["denoising"] = (
        req.get("denoise", True) and scene.cycles.use_denoising and layer.cycles.use_denoising
    )
    if post["denoising"]:
        cy = scene.cycles
        if cy.denoiser != "OPENIMAGEDENOISE" or cy.denoising_input_passes != "RGB_ALBEDO_NORMAL":
            notes.add(
                f"{scene.name} / {layer.name}: using OpenImageDenoise with native albedo and normal guides "
                f"for {cy.denoiser or 'automatic'} / {cy.denoising_input_passes}"
            )
    if r.use_sequencer and scene.sequence_editor and scene.sequence_editor.strips:
        notes.add(f"{scene.name}: rendering the camera, skipping the video sequencer")
    if r.use_border and (r.border_min_x, r.border_min_y, r.border_max_x, r.border_max_y) != (0, 0, 1, 1):
        notes.add(f"{current_object}: rendering the full camera frame, skipping the render border")
    default = bpy.data.materials.new("Default surface")
    default.use_nodes = True
    request_rest_positions(bpy.data.objects)


def check_view(dg):
    global current_object
    camera = dg.scene_eval.camera
    current_object = camera.name_full
    require(camera.data.type == "PERSP", f"{current_object}: unsupported {camera.data.type} camera")
    require(dg.view_layer.name == layer.name, f"expected layer {layer.name}, got {dg.view_layer.name}")


def check_object(obj):
    require(
        obj.type in ("CAMERA", "EMPTY", "ARMATURE", "LATTICE", "LIGHT_PROBE", "SPEAKER"),
        f"{obj.name_full}: unsupported {obj.type}",
    )


def material_slot(mat):
    selected = layer.material_override or mat or default
    require(selected.node_tree, f"{current_object} / {selected.name_full}: missing node tree")
    return selected


@contextmanager
def context(obj, material):
    try:
        yield
    except Exception as error:
        raise ValueError(f"{obj} / {material} / {error}") from error


def diagnostics(material):
    for m in [material, material.get("boundary")]:
        if m:
            for issue in m["node_graph"]["limits"]:
                notes.add(f"{current_object} / {m['name']} / {issue}")


def strand_diagnostics(material, system):
    # This is a property of the binding. The same diffuse or glossy graph
    # on an ordinary mesh does not depend on the native strand frame.
    if any(kind in (0, 1, 2) for kind, _, _ in material["node_graph"]["leaves"]):
        notes.add(
            f"{material['project_object']} / {material['name']} / {material['surface_node']} "
            f"({system}): surface BSDF on particle hair uses the native curve normal, "
            "fur highlights and self-shadowing can be too dark"
        )


def missing_channel(material, kind, name, layer):
    node = material["input_nodes"].get(name, kind)
    label = f"{current_object} / {material['name']} / {node} / {name}"
    if layer is not None:
        raise ValueError(f"{label}: unsupported {layer.domain} {layer.data_type}")
    notes.add(f"{label}: missing {kind} channel, using default values")


def generated(o, mesh, program, points, lo, hi):
    graph = program["node_graph"]
    if volume_coordinates(mesh, program):
        return None
    rest = from_rest(o.original, mesh, graph)
    if graph["original_coordinates"] and rest is None:
        rest = np.divide(points - lo, hi - lo, out=np.full_like(points, 0.5), where=hi != lo)
    if rest is not None:
        bind_generated(program)
    return rest


def displace(o, mat, points, loops, corners, normals, vertices, mesh, data, stats):
    from displacement import apply
    from displacement_values import texture

    mat = material_slot(mat)
    if mat.displacement_method == "BUMP":
        return
    output = mat.node_tree.get_output_node("CYCLES")
    socket = output.inputs["Displacement"]
    if not socket.is_linked:
        return
    node = socket.links[0].from_node
    require(getattr(node, "space", "") == "OBJECT", f"{node.name}: require object-space displacement")
    with context(mat.name_full, node.name):
        moved = apply(mat, points, loops, corners, normals, np.eye(4), vertices.reshape(-1, 3, 8), mesh, data, texture)
    stats["displaced_vertices"] = stats.get("displaced_vertices", 0) + moved["vertices"]


def portal(o):
    # Portals only steer world sampling. In particular, a portal must not
    # contribute radiance when seen through a refracting surface.
    light = o.data
    if light.type != "AREA" or not getattr(light.cycles, "is_portal", False):
        return False
    notes.add(f"{o.name_full} / {light.name_full}: Area portal, sampling the world without portal guidance")
    return True


def lamp_power(o, em, rgb):
    with context(o.name_full, em.name if em else o.data.name):
        emission, profile = emission_profile(em)
        if emission:
            strength, profile = light_strength(emission.inputs[1], profile, o.data.type == "SUN")
            rgb *= constant(emission.inputs[0]) * strength
        return rgb, profile


def record_light(o, mask, profile):
    ranges.append(profile)
    return lamp_flags(mask, o.data.cycles)


def spot_cone(light):
    cutoff = math.cos(light.spot_size / 2)
    return cutoff, (1 - cutoff) * light.spot_blend, 0.0


def background(world, out, camera):
    global environment
    with context("World", world.name_full if world else "None"):
        sky, environment = radiance(world, out, camera, notes)
        return sky


def finish(scene, dg, out):
    cy = dg.scene_eval.cycles
    scene.update(
        project=True,
        project_denoise=post["denoising"],
        pixel_filter=cy.pixel_filter_type,
        environment=environment,
        view_layer=layer.name,
        lamp_ranges=ranges if any(r[1] for r in ranges) else [],
    )
    if environment and dg.scene_eval.world.cycles.sampling_method == "NONE":
        scene["environment_bsdf_only"] = True
    scene["notes"].extend(sorted(notes))
    summary = {k: scene[k] for k in ("frame", "width", "height", "stats", "view_layer", "notes")}
    summary["camera"] = dg.scene_eval.camera.name_full
    summary.update(post)
    labels = []
    for asset in scene["assets"]:
        material = scene["materials"][asset["mat"]]
        node = material.get("surface_node", "Material Output")
        labels.append(f"{asset['name']} / {material['name']} / {node}")
    summary["surface_labels"] = labels
    (out / "summary.json").write_text(json.dumps(summary, allow_nan=False))


def failure(out, error):
    reason = str(error) or type(error).__name__
    if current_object and current_object not in reason:
        reason = f"{current_object} / {reason}"
    (out / "error.txt").write_text(reason)
