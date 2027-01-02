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
    values = np.empty(
        length, dtype={"INT": np.int32, "BOOLEAN": np.bool_}.get(attribute.data_type, np.float32)
    )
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
    emit.inputs[0].default_value = key
    shader = emit.outputs[0]
    if key[3] < 1:
        mix = tree.nodes.new("ShaderNodeMixShader")
        mix.inputs[0].default_value = key[3]
        tree.links.new(tree.nodes.new("ShaderNodeBsdfTransparent").outputs[0], mix.inputs[1])
        tree.links.new(shader, mix.inputs[2])
        shader = mix.outputs[0]
    tree.links.new(shader, tree.get_output_node("CYCLES").inputs["Surface"])
    mat.cycles.emission_sampling = "NONE"
    materials[key] = mat
    return mat


def strip(points, width, view, cyclic):
    if cyclic:
        points = np.vstack([points, points[0]])
        width = np.append(width, width[0])
    tangent = np.gradient(points, axis=0)
    side = np.cross(tangent, view)
    side *= (width / np.maximum(np.linalg.norm(side, axis=1), 1e-10))[:, None]
    edges = np.stack([points - side, points + side], axis=1)
    indices = np.arange(len(points) - 1)[:, None] * 2 + np.array([0, 1, 2, 2, 1, 3])
    return edges.reshape(-1, 3)[indices.ravel()]


def drawing_triangles(obj, camera, notes):
    result = defaultdict(list)
    view = np.array(
        obj.matrix_world.to_3x3().inverted_safe() @ camera.matrix_world.col[2].xyz, dtype=np.float32
    )
    view /= max(np.linalg.norm(view), 1e-9)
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
                color = (*np.round(rgb, 3).tolist(), layer.opacity * ink.fill_color[3])
                tris = tessellate_polygon([[Vector(v) for v in p]])
                if tris:
                    result[color].append(p[np.asarray(tris).ravel()])
            if ink.show_stroke and ink.color[3] > 0:
                alpha = ink.color[3] * layer.opacity * float(np.mean(opacity[start:end]))
                # Limit distinct surface programs for pressure-varying strokes.
                alpha = round(alpha * 16) / 16
                if alpha > 0:
                    color = (*ink.color[:3], alpha)
                    result[color].append(strip(p + 1e-5 * view, radius[start:end], view, closed[i]))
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
        for color, pieces in batches.items():
            block = np.concatenate(pieces)
            indices.extend([len(mesh.materials)] * (len(block) // 3))
            mesh.materials.append(flat(color, materials))
            vertices.append(block)
        points = np.concatenate(vertices)
        mesh.from_pydata(points.tolist(), [], np.arange(len(points)).reshape(-1, 3).tolist())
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
