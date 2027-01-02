"""One disposable process per capture. Never save changes to the project."""

import json
import math
from contextlib import contextmanager

import bpy
import numpy as np
from compositor import matte_mask, plan
from generated_coords import (
    bind_generated,
    from_rest,
    object_random,
    request_rest_positions,
    volume_coordinates,
)
from instance_fields import InstanceFields
from light_links import Receivers
from light_range import area_spread, emission_profile, lamp_flags, light_strength
from node_graph import require
from preflight import check_camera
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
    global layer, default, current_object, strict, world_medium
    strict = req.get("strict", False)
    require(
        bpy.app.version[:2] == (5, 3),
        f"expected Blender 5.3, found {bpy.app.version_string}",
    )
    # The CLI always uses --disable-autoexec and use_scripts=False. A
    # registered Text block may be unrelated to the frame. A blocked
    # driver, on the other hand, can change the evaluated scene.
    if bpy.app.autoexec_fail:
        reason = bpy.app.autoexec_fail_message
        texts = [t.name for t in bpy.data.texts if t.use_module]
        owners = [
            *bpy.data.objects,
            *bpy.data.node_groups,
            *bpy.data.materials,
            *bpy.data.worlds,
            *bpy.data.scenes,
        ]
        harmless = set()
        for data in owners:
            animation = data.animation_data
            if animation:
                for curve in animation.drivers:
                    d = curve.driver
                    if d.type == "SCRIPTED" and not d.is_simple_expression:
                        # A comment makes an otherwise constant driver
                        # non-simple. Never run it. Verify the saved boolean
                        # already has the requested value, even in a library.
                        if curve.data_path.endswith(".show_viewport") or curve.data_path == "hide_viewport":
                            harmless.add(f"Driver '{d.expression}'")
                            notes.add(
                                f"{data.name_full} / {curve.data_path}: ignored disabled viewport-only driver"
                            )
                            continue
                        literal = d.expression.partition("#")[0].strip()
                        if literal in {"True", "False"} and "\n" not in d.expression:
                            saved = data.path_resolve(curve.data_path, True)
                            if saved is (literal == "True"):
                                harmless.add(f"Driver '{d.expression}'")
                                notes.add(
                                    f"{data.name_full} / {curve.data_path}: disabled constant driver, using saved {literal}"
                                )
                                continue
                        label = f"{data.name_full} / {curve.data_path}: disabled script driver"
                        if strict:
                            raise ValueError(label)
                        harmless.add(f"Driver '{d.expression}'")
                        notes.add(f"{label}, using saved value; animation may differ")
        require(
            reason in harmless or reason in {f"Text '{name}'" for name in texts},
            f"embedded scripts are disabled: {reason}",
        )
        for name in texts:
            notes.add(f"{bpy.context.scene.name} / {name}: registered text script disabled, using saved data")
    for library in bpy.data.libraries:
        if library.is_missing:
            label = f"missing linked library {library.name_full}: {library.filepath}"
            require(not strict, label)
            notes.add(f"{label}, linked objects or materials may be absent")
    scene = bpy.context.scene
    if req.get("frame") is not None:
        scene.frame_set(req["frame"])
    r = scene.render
    from fallback_camera import ensure_camera

    ensure_camera(scene, strict, notes)
    current_object = scene.camera.name_full
    require(not r.use_multiview, f"{current_object}: multiview is unsupported")
    check_camera(scene.camera)
    post["saved_engine"] = r.engine
    post["film_exposure"] = scene.cycles.film_exposure
    if r.engine.startswith("BLENDER_EEVEE"):
        notes.add(
            f"{scene.name}: saved with EEVEE, rendering with NeoBlender ray tracing, lighting and effects may differ"
        )
    layers = [v for v in scene.view_layers if v.use]
    name = req.get("layer")
    if not name and not layers and not strict:
        layers = [bpy.context.view_layer]
        notes.add(f"{scene.name}: no enabled layer, using {layers[0].name} for this render")
    post["pass_plan"] = plan(scene, notes, strict) if req.get("compositor", True) else {}
    if name:
        layers = [v for v in layers if v.name == name]
    elif post["pass_plan"]:
        # Start with a layer the output consumes. The CLI will also trace
        # the remaining reachable layers in their own render depsgraphs.
        choices = [v for v in layers if v.name in post["pass_plan"]]
        layers = [bpy.context.view_layer] if bpy.context.view_layer in choices else choices[:1]
    if not name and len(layers) > 1:
        selected = bpy.context.view_layer if bpy.context.view_layer in layers else layers[0]
        notes.add(
            f"{scene.name}: rendering only {selected.name} from enabled layers "
            f"{[v.name for v in layers]}, use --layer to select another"
        )
        layers = [selected]
    require(
        len(layers) == 1,
        f"select one enabled --layer from {[v.name for v in scene.view_layers if v.use]}",
    )
    layer = bpy.context.scene.view_layers[layers[0].name]
    # Rendering explicitly requests this layer. Activating it in a
    # window would also build the viewport depsgraph, including modifiers
    # hidden from the render. Only pencil conversion needs that graph.
    if getattr(layer, "world_override", None):
        scene.world = layer.world_override
    post["compositing"] = bool(post["pass_plan"])
    post["denoising"] = req.get("denoise", True) and scene.cycles.use_denoising and layer.cycles.use_denoising
    if post["denoising"]:
        cy = scene.cycles
        if cy.denoiser != "OPENIMAGEDENOISE" or cy.denoising_input_passes != "RGB_ALBEDO_NORMAL":
            notes.add(
                f"{scene.name} / {layer.name}: using OpenImageDenoise with native albedo and normal guides "
                f"for {cy.denoiser or 'automatic'} / {cy.denoising_input_passes}"
            )
    if r.use_sequencer and scene.sequence_editor and scene.sequence_editor.strips:
        notes.add(f"{scene.name}: rendering the camera, skipping the video sequencer")
    if r.use_border:
        from fallback_camera import render_window

        w, h = dimensions(r, req.get("height"))
        window = render_window(r, w, h)
        if window != (0, 0, w, h):
            post["render_window"] = window
            post["crop_to_border"] = bool(r.use_crop_to_border)
    # A custom RenderEngine callback can run once for every enabled
    # layer even with render(layer=...). Keep only the selected one live.
    for other in scene.view_layers:
        other.use = other == layer
    if scene.world:
        with context("World", scene.world.name_full):
            from world import preflight

            if strict:
                preflight(scene.world)
    default = bpy.data.materials.new("Default surface")
    default.use_nodes = True
    from surfaces import disconnect_muted

    for group in bpy.data.node_groups:
        if group.type == "SHADER":
            disconnect_muted(group)
    for material in bpy.data.materials:
        if material.node_tree:
            disconnect_muted(material.node_tree)
    request_rest_positions(bpy.data.objects)
    from shutter import apply

    import sky_field
    from displacement_field import prepare as displacement_fields

    sky_field.prepare(scene, notes)


    global fixed, prepared_fields
    prepared_fields = displacement_fields(scene, layer.material_override)
    fixed = apply(scene, req, notes, post)
    import fragments

    if not strict:
        import pencil

        if pencil.prepare(scene, layer, notes):
            post["stroke_geometry"] = True
    fragments.prepare(req, scene, notes)
    world_medium = make_world_medium(scene)
    global mirrored_volume
    mirrored_volume = False
    if world_medium and post.get("shutter") and not req.get("shutter_index"):
        from temporal import mirror_volume_action

        mirrored_volume = mirror_volume_action(scene.world, world_medium.node_tree)


def make_world_medium(scene):
    """Reuse the native medium integrator for the world volume.

    A finite boundary lets the tracer sample a flight even for camera rays
    that would otherwise miss the scene. Put it just inside the clip planes.
    """
    from world import empty_medium, medium_graph, source, supported_medium

    world = scene.world
    if not world or not world.node_tree:
        return None
    output = world.node_tree.get_output_node("CYCLES")
    if not output or empty_medium(output.inputs[1]):
        return None
    node = source(output.inputs[1])
    label = f"World / {world.name_full} / {node.name if node else output.name}.Volume"
    if not supported_medium(node):
        require(not strict, f"{label}: unsupported world medium")
        notes.add(f"{label}: skipping unsupported world medium, haze and absorption may differ")
        return None
    material = bpy.data.materials.new("World medium")
    material.use_nodes = True
    tree = material.node_tree
    result = tree.get_output_node("CYCLES")
    tree.links.remove(result.inputs[0].links[0])
    volume = medium_graph(tree, node, label, strict, notes)
    tree.links.new(volume.outputs[0], result.inputs[1])
    camera = scene.camera
    distance = camera.data.clip_end * 0.99
    mesh = bpy.data.meshes.new("World extent")
    corners = [
        (x * distance, y * distance, z * distance)
        for z in (-1, 1)
        for x, y in ((-1, -1), (1, -1), (1, 1), (-1, 1))
    ]
    mesh.from_pydata(
        corners,
        [],
        [
            (3, 2, 1, 0),
            (4, 5, 6, 7),
            (0, 1, 5, 4),
            (1, 2, 6, 5),
            (2, 3, 7, 6),
            (3, 0, 4, 7),
        ],
    )
    mesh.materials.append(material)
    boundary = bpy.data.objects.new("World extent", mesh)
    scene.collection.objects.link(boundary)
    boundary.location = camera.matrix_world.translation
    boundary.rotation_euler = camera.matrix_world.to_euler()
    notes.add(f"{label}: world medium integrated to the camera clip extent, distant light may differ")
    return material


def transform(instance):
    if fixed and not instance.is_instance:
        return fixed.get(instance.object.name_full, instance.matrix_world)
    return instance.matrix_world


def random_id(instance):
    if instance.is_instance:
        return (instance.random_id & 0xFFFFFFFF) / 4294967296.0
    return object_random(instance.object.name)


def check_view(dg):
    global current_object, receivers, render_camera, instance_fields
    instance_fields = InstanceFields()
    receivers = Receivers(dg.objects, notes)
    render_camera = camera = dg.scene_eval.camera
    current_object = camera.name_full
    check_camera(camera)
    require(
        dg.view_layer.name == layer.name,
        f"expected layer {layer.name}, got {dg.view_layer.name}",
    )


# Only an actual inward domain can cover the first camera segment. The
# bounds are a cheap rejection test. Check outward crossings on the evaluated
# surface too, so empty space in a concave mesh remains empty.
domains = {}
domain_placements = []
initial_domain = None


def register_domain(index, material):
    medium = material.get("medium_index") is not None or any(
        kind in (11, 12, 13) for kind, *_ in material["node_graph"]["leaves"]
    )
    if medium:
        domains[index] = (
            material.get("project_object", current_object),
            material["name"],
        )


def place_domain(index, placement, o, matrix):
    global initial_domain
    if len(domain_placements) < 3:
        domain_placements.append(index)
    if index not in domains or o.type != "MESH" or not o.visible_camera:
        return
    label = f"{o.name_full} / {domains[index][1]} / Volume"
    p = matrix.inverted_safe() @ render_camera.matrix_world.translation
    if any(x < lo or x > hi for x, lo, hi in zip(p, o.bound_box[0], o.bound_box[6])):
        return
    from mathutils import Vector

    for direction in ((1, 0.21, 0.17), (-0.23, 1, 0.39), (0.11, -0.29, -1)):
        d = Vector(direction)
        found, _, normal, _ = o.ray_cast(p, d)
        if not found or normal.dot(d) <= 0:
            return
    if initial_domain is not None:
        notes.add(f"{label}: multiple camera volumes, keeping {initial_domain[1]}")
        return
    initial_domain = (placement, label)
    if render_camera.data.type == "ORTHO":
        notes.add(f"{label}: using the camera center for orthographic volume membership")


def check_object(obj):
    if obj.type not in ("CAMERA", "EMPTY", "ARMATURE", "LATTICE", "LIGHT_PROBE", "SPEAKER"):
        label = f"{obj.name_full}: unsupported {obj.type}"
        require(not strict, label)
        notes.add(f"{label} geometry, object omitted")


def camera_matte(obj):
    # Collection holdouts are per view layer. The evaluated object may
    # also be an instance whose source is not present in this layer.
    if obj.is_holdout or obj.original.holdout_get(view_layer=layer):
        return "holdout"
    if obj.is_shadow_catcher:
        label = f"{obj.name_full} / Shadow Catcher"
        require(not strict, f"{label}: full indirect shadow separation is unsupported")
        notes.add(f"{label}: catching direct light and environment shadows, indirect color spill may differ")
        return "catcher"
    return None


def material_slot(mat):
    selected = mat if mat and mat.original == world_medium else layer.material_override or mat or default
    if not selected.node_tree and not strict:
        notes.add(f"{current_object} / {selected.name_full}: missing node tree, using default surface")
        return default
    require(
        selected.node_tree,
        f"{current_object} / {selected.name_full}: missing node tree",
    )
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


def finite_attribute(values, material, name):
    if not np.isfinite(values).all():
        issue = f"{current_object} / {material['name']} / {name}: non-finite attribute"
        require(not strict, issue)
        notes.add(f"{issue}, invalid components replaced with zero")
        return np.nan_to_num(values, nan=0.0, posinf=0.0, neginf=0.0)
    return values


def object_values(o, name, material, n):
    # Resolve Blender ID properties from the evaluated object, not the first
    # object sharing this material. Do not evaluate Python expressions.
    try:
        value = o.path_resolve(name) if name.startswith("[") else o.get(name)
        if value is None and name.isidentifier():
            value = getattr(o, name, None)
        a = np.asarray(value, dtype=np.float32).reshape(-1)
        if len(a) not in (1, 3, 4) or not np.isfinite(a).all():
            raise ValueError("not a color or a scalar")
    except (TypeError, ValueError, AttributeError, KeyError):
        message = f"{o.name_full} / {material['name']} / Attribute {name}: missing object value"
        require(not strict, message)
        notes.add(message + ", using black")
        a = np.zeros(3, np.float32)
    if len(a) == 1:
        a = np.repeat(a, 3)
    return np.broadcast_to(a, (n, len(a)))


def usable_uv(layer, corners, material):
    # Evaluated geometry may advertise UVMap but have no corner storage.
    # Treat that like a missing channel, including for implicit UV inputs.
    if len(layer.data) == corners:
        return True
    node = material.get("input_nodes", {}).get(layer.name, "UV Map")
    label = f"{current_object} / {material['name']} / {node} / {layer.name}"
    reason = f"{label}: {len(layer.data)} UV values for {corners} corners"
    require(not strict, reason)
    notes.add(f"{reason}, using default coordinates")
    return False


def missing_channel(material, kind, name, layer):
    node = material["input_nodes"].get(name, kind)
    label = f"{current_object} / {material['name']} / {node} / {name}"
    if layer is not None:
        require(not strict, f"{label}: unsupported {layer.domain} {layer.data_type}")
        notes.add(f"{label}: unsupported {layer.domain} {layer.data_type}, using default values")
        return
    notes.add(f"{label}: missing {kind} channel, using default values, linked masks and highlights may differ")


def generated(o, mesh, program, points, lo, hi):
    graph = program["node_graph"]
    if volume_coordinates(mesh, program):
        return None
    rest = from_rest(o.original, mesh, graph)
    if graph["original_coordinates"] and rest is None:
        rest = np.divide(points - lo, hi - lo, out=np.full_like(points, 0.5), where=hi != lo)
    if rest is not None:
        if len(program["channels"]) >= 8 and not strict:
            notes.add(
                f"{o.name_full} / {program['name']} / Generated: no free rest channel, "
                "using the evaluated bounds, textures may move with deformation"
            )
            return None
        bind_generated(program)
    return rest


def displace(o, mat, points, loops, corners, normals, vertices, mesh, data, stats):
    from displacement import apply, displacement_source
    from displacement_values import texture

    mat = material_slot(mat)
    if mat.displacement_method == "BUMP":
        return
    output = mat.node_tree.get_output_node("CYCLES")
    socket = output.inputs["Displacement"]
    if not socket.is_linked:
        return
    node = displacement_source(socket)
    require(
        getattr(node, "space", "") == "OBJECT",
        f"{node.name}: require object-space displacement",
    )

    key = prepared_fields.get(o.name_full)
    if key and (field := mesh.attributes.get(key)) and field.domain == "CORNER" and field.data_type == "FLOAT":
        from displacement import move

        indices = loops.ravel()
        heights = data(field.data, "value", 1).reshape(-1, 1)[indices]
        moved = move(vertices.reshape(-1, 3, 8), corners[loops], heights * normals[indices],
                     mat.displacement_method == "BOTH")
        stats["displaced_vertices"] = stats.get("displaced_vertices", 0) + moved["vertices"]
        return

    def displacement_input(source, output, get, generated):
        if source.type == "OBJECT_INFO" and output.name == "Random":
            if o.is_instancer:
                notes.add(
                    f"{o.name_full} / {source.name}: shared displacement uses the emitter's random value"
                )
            return np.full((len(generated), 1), object_random(o.name), np.float32)
        if source.type == "UVMAP" and source.uv_map and not source.from_instancer:
            layer = mesh.uv_layers.get(source.uv_map)
            require(layer, f"{source.name}: missing displacement UV map {source.uv_map}")
            uv = data(layer.data, "uv", 2)[loops.ravel()]
            return np.column_stack([uv, np.zeros(len(uv), np.float32)])
        return texture(source, output, get, generated)

    with context(mat.name_full, node.name):
        moved = apply(
            mat,
            points,
            loops,
            corners,
            normals,
            np.eye(4),
            vertices.reshape(-1, 3, 8),
            mesh,
            data,
            displacement_input,
        )
    stats["displaced_vertices"] = stats.get("displaced_vertices", 0) + moved["vertices"]


def portal(o):
    # Portals only steer world sampling. In particular, a portal must not
    # contribute radiance when seen through a refracting surface.
    light = o.data
    if light.type != "AREA" or not getattr(light.cycles, "is_portal", False):
        return False
    notes.add(f"{o.name_full} / {light.name_full}: Area portal, sampling the world without portal guidance")
    return True


def lamp_power(o, em, rgb, folder):
    with context(o.name_full, em.name if em else o.data.name):
        emission, profile = emission_profile(em)
        if emission:
            from pathlib import Path

            power = emission.inputs[1]
            ies = power.links[0].from_node if power.is_linked else None
            if (
                ies
                and ies.type == "TEX_IES"
                and ies.mode == "EXTERNAL"
                and not ies.mute
                and not ies.inputs["Strength"].is_linked
                and not Path(bpy.path.abspath(ies.filepath, library=o.data.library)).is_file()
            ):
                # An unreadable IES slot has a defined constant in Cycles.
                strength = 100 * ies.inputs["Strength"].default_value
                notes.add(
                    f"{o.name_full} / {ies.name}: missing {ies.filepath}, using Cycles' empty IES factor 100"
                )
            else:
                strength, profile = light_strength(power, profile, o.data.type == "SUN")
            color = emission.inputs[0]
            node = color.links[0].from_node if color.is_linked else None
            if node and node.type not in {"RGB", "BLACKBODY"} and o.data.type in {"POINT", "SPOT"}:
                from lamp_texture import write_profile

                require(
                    not profile[1],
                    f"{node.name}: combined range and directional light texture",
                )
                with context(o.name_full, node.name):
                    rgb *= write_profile(color, folder / f"lamp-{len(ranges)}.rgb") * strength
                profile = [0.0, -4.0, 0.0, 0.0]
                notes.add(f"{o.name_full} / {node.name}: light texture sampled to 128 x 64 local directions")
            else:
                rgb *= constant(color) * strength
        return rgb, profile


def lamp_weights(o):
    light = o.data
    # Cycles ignores the EEVEE gains. Reuse this row for receiver sets
    # and the angular transmission of an area light's grid.
    receiver = receivers.lamp(o) if receivers.groups else 0
    if light.type == "AREA":
        if 0 < light.spread < 0.1:
            notes.add(f"{o.name_full} / {light.name_full} / Spread: narrow cone may need more light samples")
        return [receiver, *area_spread(light.spread)]
    return [receiver, 0, 0, 0]


def record_light(o, mask, profile):
    ranges.append(profile)
    return lamp_flags(mask, o.data.cycles)


def spot_cone(light):
    cutoff = math.cos(light.spot_size / 2)
    return cutoff, (1 - cutoff) * light.spot_blend, 0.0


def background(world, out, camera, ortho):
    global environment
    with context("World", world.name_full if world else "None"):
        try:
            sky, environment = radiance(world, out, camera, notes, post, ortho)
            return sky
        except (ValueError, KeyError, NotImplementedError) as error:
            if strict or not world:
                raise
            notes.add(
                f"World / {world.name_full} / {error}: using world color, environment lighting may differ"
            )
            environment = None
            post.pop("camera_environment", None)
            return list(world.color)


def selectors():
    return post["pass_plan"].get(layer.name, {}).get("mattes", [])


def selection_mask(obj, material):
    return matte_mask(obj, material, selectors())


def setup_passes(scene, dg):
    pins = set(post["pass_plan"].get(layer.name, {}).get("passes", []))
    masks = selectors()
    scene["project_guides"] = bool(pins & {"Denoising Normal", "Denoising Albedo"})
    scene["project_mattes"] = len(masks)
    scene["project_normal"] = "Normal" in pins
    extended = masks or pins & {"Depth", "Mist", "Ambient Occlusion", "Normal", "Environment", "Emission"}
    post["film_planes"] = 3
    if extended:
        mist = getattr(dg.scene_eval.world, "mist_settings", None)
        start, depth, power = 5.0, 25.0, 2.0
        if mist:
            start, depth = mist.start, mist.depth
            power = {"LINEAR": 1.0, "QUADRATIC": 2.0, "INVERSE_QUADRATIC": 0.5}[mist.falloff]
        scene["camera_passes"] = [start, 1 / max(1e-6, depth), power, int("Ambient Occlusion" in pins)]
        if "Depth" in pins:
            scene["depth_alpha_threshold"] = layer.pass_alpha_threshold
        post["film_planes"] = 4 + (len(masks) + 3) // 4 + int(scene["project_normal"])
    for i, selector in enumerate(masks):
        if selector["names"] and not any(m.get("matte_mask", 0) & (1 << i) for m in scene["materials"]):
            notes.add(
                f"{layer.name} / {selector['key'][1]}: no renderable {selector['kind']} matches "
                f"{selector['names']}, using an empty mask"
            )


def paired_media(scene):
    import sys

    if (sys.platform != "darwin" or len(domain_placements) != 2 or scene["light_links"]
            or scene["stats"]["placements"] >= 65535 or initial_domain is not None):
        return False
    for index in domain_placements:
        mat = scene["materials"][scene["assets"][index]["mat"]]
        if mat.get("medium_index") is not None:
            mat = scene["materials"][mat["medium_index"]]
        graph = mat["node_graph"]
        if len(graph["leaves"]) != 1:
            return False
        kind, _, args = graph["leaves"][0]
        if kind not in (11, 12, 13):
            return False
        phase = graph["ops"][args[4]]
        if kind != 11 and (phase[0] != "constant" or phase[3][0][0] != 0):
            return False
    return True


def finish(scene, dg, out):
    setup_passes(scene, dg)
    cy = dg.scene_eval.cycles
    scene.update(
        project=True,
        project_denoise=post["denoising"],
        light_links=bool(receivers.groups),
        pixel_filter=cy.pixel_filter_type,
        environment=environment,
        camera_environment=post.get("camera_environment"),
        orthographic=dg.scene_eval.camera.data.type == "ORTHO",
        equidistant=dg.scene_eval.camera.data.type == "PANO",
        round_strands=dg.scene_eval.render.hair_type == "STRAND",
        view_layer=layer.name,
        lamp_ranges=ranges if any(r[1] for r in ranges) else [],
    )
    if initial_domain is not None:
        scene["camera_medium"] = initial_domain[0]
    if paired_media(scene):
        scene["paired_media"] = True
    elif len(domains) > 1:
        for obj, material in domains.values():
            notes.add(f"{obj} / {material} / Volume: overlapping media use a single active interval")
    if not scene["lamps"]:
        seen = set()
        for material in scene["materials"]:
            if not material.get("emission") or material["name"] in seen:
                continue
            seen.add(material["name"])
            node = material.get("surface_node", "Material Output")
            notes.add(
                f"{material.get('project_object', 'Mesh')} / {material['name']} / {node}: "
                "mesh lighting may appear dark or noisy at low sample counts"
            )
    if cy.use_fast_gi and dg.scene_eval.world:
        ao = dg.scene_eval.world.light_settings
        if cy.fast_gi_method == "REPLACE" and cy.ao_bounces_render > 0:
            scene["fast_gi"] = [cy.ao_bounces_render, ao.distance, ao.ao_factor]
            for obj in dg.scene_eval.objects:
                if getattr(obj.cycles, "ao_distance", 0):
                    notes.add(f"{obj.name_full} / Fast GI: using the world AO distance")
        else:
            notes.add(f"{dg.scene_eval.name} / Fast GI {cy.fast_gi_method}: using full indirect lighting")
    if environment and dg.scene_eval.world.cycles.sampling_method == "NONE":
        scene["environment_bsdf_only"] = True
    scene["notes"].extend(sorted(notes))
    summary = {k: scene[k] for k in ("frame", "width", "height", "stats", "view_layer", "notes")}
    if post.get("empty_geometry"):
        summary["stats"] = dict(summary["stats"], placements=0, triangles=0, corners=0)
    summary["camera"] = dg.scene_eval.camera.name_full
    summary.update(post)
    if post.get("crop_to_border"):
        # The native film is local to the window. Camera rays, texture
        # differentials and random numbers still use full-frame coordinates.
        scene["border"] = post["render_window"]
        summary["width"], summary["height"] = scene["border"][2:]
    import fragments

    if fragments.pending:
        summary["bake_fields"] = sorted(fragments.pending)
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
