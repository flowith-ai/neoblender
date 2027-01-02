"""Approximate evaluated Grease Pencil strokes with camera-facing geometry.

Generate ordinary meshes and unlit materials in the disposable scene. The
project renderer still intersects and shades all triangles, including fills.
"""

from collections import defaultdict

import bpy
import numpy as np
from mathutils import Vector
from mathutils.geometry import tessellate_polygon


def field(drawing, name, length, default):
    attribute = drawing.attributes.get(name)
    if attribute is None:
        return np.full(length, default)
    values = np.empty(length, dtype={"INT": np.int32, "BOOLEAN": np.bool_}.get(attribute.data_type, np.float32))
    attribute.data.foreach_get("value", values)
    return values


def flat(color, materials):
    key = tuple(color)
    if key in materials:
        return materials[key]
    mat = bpy.data.materials.new("Pencil ink")
    mat.use_nodes = True
    tree = mat.node_tree
    emit = tree.nodes.new("ShaderNodeEmission")
    emit.inputs[0].default_value = key[:4]
    shader = emit.outputs[0]
    texture = None
    if key[4]:
        texture = tree.nodes.new("ShaderNodeTexImage")
        texture.image = key[4]
        mix_color = tree.nodes.new("ShaderNodeMixRGB")
        mix_color.inputs[0].default_value = key[5]
        mix_color.inputs[1].default_value = key[:4]
        tree.links.new(texture.outputs["Color"], mix_color.inputs[2])
        tree.links.new(mix_color.outputs[0], emit.inputs[0])
    if key[-1]:
        light = tree.nodes.new("ShaderNodeVertexColor")
        light.layer_name = "PencilLight"
        lit = tree.nodes.new("ShaderNodeMixRGB")
        lit.blend_type = "MULTIPLY"
        lit.inputs[0].default_value = 1
        lit.inputs[1].default_value = key[:4]
        if texture:
            tree.links.new(mix_color.outputs[0], lit.inputs[1])
        tree.links.new(light.outputs[0], lit.inputs[2])
        tree.links.new(lit.outputs[0], emit.inputs[0])
    if key[3] < 1 or texture:
        mix = tree.nodes.new("ShaderNodeMixShader")
        mix.inputs[0].default_value = key[3]
        if texture:
            opacity = tree.nodes.new("ShaderNodeMath")
            opacity.operation = "MULTIPLY"
            opacity.inputs[1].default_value = key[3]
            tree.links.new(texture.outputs["Alpha"], opacity.inputs[0])
            tree.links.new(opacity.outputs[0], mix.inputs[0])
        tree.links.new(tree.nodes.new("ShaderNodeBsdfTransparent").outputs[0], mix.inputs[1])
        tree.links.new(shader, mix.inputs[2])
        shader = mix.outputs[0]
    tree.links.new(shader, tree.get_output_node("CYCLES").inputs["Surface"])
    mat.cycles.emission_sampling = "NONE"
    materials[key] = mat
    return mat


def strip(points, width, view, cyclic, texture=None):
    if cyclic:
        points = np.vstack([points, points[0]])
        width = np.append(width, width[0])
    tangent = np.gradient(points, axis=0)
    side = np.cross(tangent, view)
    side *= (width / np.maximum(np.linalg.norm(side, axis=1), 1e-10))[:, None]
    edges = np.stack([points - side, points + side], axis=1)
    indices = np.arange(len(points) - 1)[:, None] * 2 + np.array([0, 1, 2, 2, 1, 3])
    xyz = edges.reshape(-1, 3)[indices.ravel()]
    if texture is None:
        return xyz
    # Stroke U is affine in arc length, V spans the two ribbon edges.
    scale, translation = texture
    u = np.zeros(len(points), np.float32)
    u[1:] = np.linalg.norm(np.diff(points, axis=0), axis=1).cumsum()
    uv = np.empty((len(points), 2, 2), np.float32)
    uv[:, :, 0] = (scale * u + translation)[:, None]
    uv[:, :, 1] = (0, 1)
    return np.column_stack([xyz, uv.reshape(-1, 2)[indices.ravel()]])


def order_layers(result, obj, camera):
    # Blender's 2D order is independent of depth within a drawing. Project
    # onto one plane per object along the camera rays to keep the silhouette.
    world = np.asarray(camera.matrix_world.inverted_safe() @ obj.matrix_world)
    inv = np.linalg.pinv(world)
    pieces = [p for group in result.values() for p in group]
    depth = np.concatenate([p[:, :3] @ world[2, :3] + world[2, 3] for p in pieces])
    if np.any(depth >= 0):
        return
    z = np.median(depth)
    gap = abs(z) * 2.0e-6
    for p in pieces:
        pts = p[:, :3] @ world[:3, :3].T + world[:3, 3]
        target = z + gap * p[:, -1]
        if camera.data.type == "PERSP":
            pts[:, :2] *= (target / pts[:, 2])[:, None]
        pts[:, 2] = target
        p[:, :3] = pts @ inv[:3, :3].T + inv[:3, 3]


def lighting(obj, camera, points, graph):
    """Evaluate Grease Pencil plane lighting, in linear space before projection."""
    world = np.asarray(obj.matrix_world)
    bounds = np.asarray(obj.bound_box)
    center = world[:3, :3] @ bounds.mean(axis=0) + world[:3, 3]
    ray = np.asarray(camera.matrix_world.col[2].xyz)
    if camera.data.type == "PERSP":
        ray = np.asarray(camera.matrix_world.translation) - center
    box = world[:3, :3] * (np.ptp(bounds, axis=0) * 0.5 + 1e-8)
    inv = np.linalg.pinv(box)
    normal = inv.T @ (inv @ ray)
    normal /= max(np.linalg.norm(normal), 1e-20)
    points = points @ world[:3, :3].T + world[:3, 3]
    colors = np.zeros((len(points), 4), np.float32)
    colors[:, 3] = 1
    rgb = colors[:, :3]
    if graph.scene_eval.world:
        rgb[:] = graph.scene_eval.world.color
    for item in graph.object_instances:
        if not item.show_self or item.object.type != "LIGHT" or item.object.hide_render:
            continue
        light = item.object.data
        transform = np.asarray(item.matrix_world)
        power = np.asarray(light.color) * (light.energy / np.pi)
        if light.type == "SUN":
            direction = transform[:3, 2]
            rgb += power * max(normal @ direction, 0) / max(np.linalg.norm(direction), 1e-10)
            continue
        delta = transform[:3, 3] - points
        dist = np.maximum(np.linalg.norm(delta, axis=1), 1e-8)
        weight = np.maximum(delta @ normal, 0) / (dist**3)
        if light.type in ("AREA", "SPOT"):
            if light.type == "AREA":
                axis = transform[:3, 2]
                angle = (delta @ axis) / (dist * max(np.linalg.norm(axis), 1e-10))
            else:
                local = delta @ np.linalg.pinv(transform[:3, :3]).T
                cosine = local[:, 2] / np.maximum(np.linalg.norm(local, axis=1), 1e-8)
                edge = np.cos(0.5 * light.spot_size)
                angle = (cosine - edge) / max(1e-8, (1 - edge) * light.spot_blend)
            w = np.clip(angle, 0, 1)
            weight *= w * w * (3 - 2 * w)
        if light.type != "AREA":
            power /= np.pi
        rgb += (weight * 0.25)[:, None] * power
    return colors


def drawing_triangles(obj, camera, notes):
    result = defaultdict(list)
    view = np.array(
        obj.matrix_world.to_3x3().inverted_safe() @ camera.matrix_world.col[2].xyz, dtype=np.float32
    )
    view /= max(np.linalg.norm(view), 1e-9)
    ordered = obj.data.stroke_depth_order == "2D" and len(obj.data.layers) > 1
    for order, layer in enumerate(obj.data.layers):
        if layer.hide or layer.opacity <= 0:
            continue
        if layer.use_masks and layer.blend_mode != "REGULAR" and len(layer.mask_layers):
            # A multiply/subtract overlay is authored outside the silhouette.
            # A solid fill would obscure unrelated geometry beyond the mask.
            notes.add(
                f"{obj.name_full} / Grease Pencil / {layer.name}: masked {layer.blend_mode} overlay omitted"
            )
            continue
        lit = layer.use_lights and getattr(obj, "use_grease_pencil_lights", True)
        frame = layer.current_frame()
        if not frame or not frame.drawing.strokes:
            continue
        drawing = frame.drawing
        n = len(drawing.strokes)
        offsets = np.empty(n + 1, dtype=np.int32)
        drawing.curve_offsets.foreach_get("value", offsets)
        count = int(offsets[-1])
        if count > 1_000_000:
            raise ValueError(f"{layer.name}: stroke budget")
        positions = np.empty((count, 3), dtype=np.float32)
        drawing.attributes["position"].data.foreach_get("vector", positions.ravel())
        transform = np.array(layer.matrix_local, np.float32)
        positions = positions @ transform[:3, :3].T + transform[:3, 3] + (order * 2e-5) * view
        radius = field(drawing, "radius", count, 0.01)
        opacity = field(drawing, "opacity", count, 1.0)
        material = field(drawing, "material_index", n, 0)
        u_scale = field(drawing, "u_scale", n, 1.0)
        u_offset = field(drawing, "u_translation", n, 0.0)
        closed = field(drawing, "cyclic", n, False)
        fill = drawing.attributes.get("fill_color")
        tints = np.zeros((n, 4), np.float32)
        if fill and len(fill.data) == n:
            fill.data.foreach_get("color", tints.ravel())
        for i in range(n):
            start, end = offsets[i : i + 2]
            slot = int(material[i])
            if end - start < 2 or not 0 <= slot < len(obj.material_slots):
                continue
            ink = getattr(obj.material_slots[slot].material, "grease_pencil", None)
            if not ink or ink.hide:
                continue
            p = positions[start:end]
            if ink.show_fill and ink.fill_color[3] > 0 and end - start >= 3:
                alpha = float(tints[i, 3])
                rgb = (1 - alpha) * np.array(ink.fill_color[:3]) + alpha * tints[i, :3]
                color = (*np.round(rgb, 3).tolist(), layer.opacity * ink.fill_color[3], None, 0, lit)
                tris = tessellate_polygon([[Vector(v) for v in p]])
                if tris:
                    piece = p[np.asarray(tris).ravel()]
                    if ordered:
                        piece = np.column_stack([piece, np.full(len(piece), order)])
                    result[color].append(piece)
            if ink.show_stroke and ink.color[3] > 0:
                alpha = ink.color[3] * layer.opacity * float(np.mean(opacity[start:end]))
                # Limit distinct surface programs for pressure-varying strokes.
                alpha = round(alpha * 16) / 16
                if alpha > 0:
                    color = (*ink.color[:3], alpha, None, 0, lit)
                    texture = None
                    if ink.stroke_style == "TEXTURE":
                        if ink.stroke_image and ink.mode == "LINE":
                            color = (*color[:4], ink.stroke_image, 1 - ink.mix_stroke_factor, lit)
                            factor = 500.0 / max(ink.pixel_size, 1e-6)
                            texture = (factor * u_scale[i], factor * u_offset[i])
                        else:
                            notes.add(
                                f"{obj.name_full} / {layer.name} / {ink.id_data.name}: "
                                "unavailable brush or non-line texture, using solid ink"
                            )
                    piece = strip(p + 1e-5 * view, radius[start:end], view, closed[i], texture)
                    if ordered:
                        piece = np.column_stack([piece, np.full(len(piece), order + 0.5)])
                    result[color].append(piece)
    if ordered and result:
        order_layers(result, obj, camera)
    return result


def prepare(scene, layer, notes):
    objects = [obj for obj in layer.objects if obj.type == "GREASEPENCIL" and not obj.hide_render]
    if not objects:
        return False
    if bpy.context.view_layer != layer:
        bpy.context.window.view_layer = layer
    graph = bpy.context.evaluated_depsgraph_get()
    pending = []
    for obj in objects:
        label = f"{obj.name_full} / Grease Pencil"
        try:
            triangles = drawing_triangles(obj.evaluated_get(graph), scene.camera, notes)
            if triangles:
                pending.append((obj, triangles))
                notes.add(
                    f"{label}: using evaluated ribbons and flat fills, lighting, masks and layer blending may differ"
                )
            else:
                notes.add(f"{label}: no convertible strokes, object omitted")
        except (RuntimeError, KeyError, IndexError, AttributeError, ValueError, TypeError) as error:
            notes.add(f"{label}: {error}, object omitted")
    materials = {}
    for obj, batches in pending:
        mesh = bpy.data.meshes.new(obj.name + " strokes")
        indices = []
        vertices = []
        uv = [] if any(k[4] for k in batches) else None
        for color, pieces in batches.items():
            block = np.concatenate(pieces)
            indices.extend([len(mesh.materials)] * (len(block) // 3))
            mesh.materials.append(flat(color, materials))
            vertices.append(block[:, :3])
            if uv is not None:
                uv.append(block[:, 3:5] if color[4] else np.zeros((len(block), 2)))
        points = np.concatenate(vertices)
        mesh.from_pydata(points.tolist(), [], np.arange(len(points)).reshape(-1, 3).tolist())
        if uv is not None:
            layer_uv = mesh.uv_layers.new(name="Stroke")
            layer_uv.data.foreach_set("uv", np.concatenate(uv).astype(np.float32).ravel())
        if any(k[-1] for k in batches):
            colors = lighting(obj.evaluated_get(graph), scene.camera, points, graph)
            attr = mesh.color_attributes.new(name="PencilLight", type="FLOAT_COLOR", domain="POINT")
            attr.data.foreach_set("color", colors.ravel())
        mesh.polygons.foreach_set("material_index", np.asarray(indices, dtype=np.int32))
        mesh.update()
        replacement = bpy.data.objects.new(obj.name + " strokes", mesh)
        scene.collection.objects.link(replacement)
        replacement.matrix_world = obj.matrix_world.copy()
        replacement.visible_shadow = False
    for obj in objects:
        if obj.is_editable:
            obj.hide_render = True
    return True
