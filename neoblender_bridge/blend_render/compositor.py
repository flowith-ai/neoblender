"""Resolve reachable inputs and evaluate the saved compositor on native films."""

import csv
from pathlib import Path


def trees(root):
    seen = set()
    stack = [root]
    while stack:
        tree = stack.pop()
        if tree not in seen:
            seen.add(tree)
            yield tree
            stack.extend(n.node_tree for n in tree.nodes if n.type == "GROUP" and n.node_tree)


def sources(tree):
    """Walk backwards from the active output, across group socket boundaries."""
    outputs = [n for n in tree.nodes if n.type == "GROUP_OUTPUT" and n.is_active_output]
    pending = [(socket, ()) for node in outputs for socket in node.inputs if socket.is_linked]
    visited = set()
    while pending:
        socket, groups = pending.pop()
        if (socket, groups) in visited:
            continue
        visited.add((socket, groups))
        for link in socket.links:
            if link.is_muted:
                continue
            node, out = link.from_node, link.from_socket
            if node.mute:
                pending.extend((b.from_socket, groups) for b in node.internal_links if b.to_socket == out)
            elif node.type == "R_LAYERS":
                yield node, out
            elif node.type in {"CRYPTOMATTE", "CRYPTOMATTE_V2"}:
                # The selector reads the render layer by name. There is no
                # wire to a Crypto* output on the Render Layers node.
                yield node, out
                if out.name == "Image":
                    pending.append((node.inputs["Image"], groups))
            elif node.type == "GROUP" and node.node_tree:
                for end in node.node_tree.nodes:
                    if end.type == "GROUP_OUTPUT" and end.is_active_output:
                        pending.extend(
                            (s, (*groups, node)) for s in end.inputs if s.identifier == out.identifier
                        )
            elif node.type == "GROUP_INPUT" and not groups:
                # Newer saved compositors may take Combined through the
                # top-level interface instead of a Render Layers node.
                yield node, out
            elif node.type == "GROUP_INPUT" and groups:
                pending.extend((s, groups[:-1]) for s in groups[-1].inputs if s.identifier == out.identifier)
            else:
                pending.extend((i, groups) for i in node.inputs if i.is_linked and i.enabled)


SUPPORTED = {
    "Image",
    "Alpha",
    "Noisy Image",
    "Depth",
    "Mist",
    "Ambient Occlusion",
    "Normal",
    "Denoising Normal",
    "Denoising Albedo",
    "Environment",
    "Emission",
}
TYPES = {"CryptoObject", "CryptoMaterial", "CryptoAsset"}


def matte_key(node):
    return node.id_data.name_full, node.name


def layer_input(scene, node):
    if node.type == "R_LAYERS" and node.layer:
        return node.layer
    return next((v.name for v in scene.view_layers if v.use), scene.view_layers[0].name)


def plan(scene, notes, strict=False):
    tree = scene.compositing_node_group
    r = scene.render
    if not r.use_compositing or not tree:
        return {}
    enabled = {layer.name for layer in scene.view_layers if layer.use}
    prefix = f"{scene.name} / {tree.name}"
    problems = set()
    layers = {}
    mattes = {}
    for node, socket in sources(tree):
        other = getattr(node, "scene", None)
        if other and other != scene:
            problems.add(f"{node.name} uses scene {other.name}")
        if node.type in {"R_LAYERS", "GROUP_INPUT"}:
            name = layer_input(scene, node)
            if node.type == "R_LAYERS" and not node.layer:
                message = (
                    f"{prefix} / {node.name}: missing layer binding, Blender supplies transparent black. "
                    "Use --no-compositor to see the camera film"
                )
                if strict:
                    raise ValueError(message)
                notes.add(message)
            if socket.name not in SUPPORTED:
                problems.add(f"{node.name}.{socket.name}")
            layers.setdefault(name, set()).add(socket.name)
        else:
            name, _, kind = getattr(node, "layer_name", "").rpartition(".")
            if (
                node.type != "CRYPTOMATTE_V2"
                or node.source != "RENDER"
                or kind not in TYPES
                or socket.name not in {"Matte", "Image"}
            ):
                problems.add(f"{node.name}.{socket.name} (Cryptomatte source or output)")
                continue
            names = next(csv.reader([node.matte_id], escapechar="\\", skipinitialspace=True), [])
            if any(s.startswith("<") and s.endswith(">") for s in names):
                problems.add(f"{node.name} (unresolved numeric Cryptomatte ID)")
            layers.setdefault(name, set())
            selectors = mattes.setdefault(name, {})
            selectors[matte_key(node)] = {"key": matte_key(node), "kind": kind, "names": names}
            if len(selectors) > 16:
                problems.add(f"{node.name} (more than 16 Cryptomatte selections)")
        if name not in enabled:
            problems.add(f"{node.name} uses disabled or missing layer {name}")
    if not layers:
        problems.add("no reachable Render Layers image")
    if problems:
        message = f"{prefix}: skipping compositor, unsupported inputs " + ", ".join(sorted(problems))
        if strict:
            raise ValueError(message)
        notes.add(message)
        return {}
    for group in trees(tree):
        for node in group.nodes:
            if node.type == "OUTPUT_FILE":
                notes.add(f"{prefix} / {group.name} / {node.name}: external File Output disabled")
    return {
        name: {"passes": sorted(pins), "mattes": list(mattes.get(name, {}).values())}
        for name, pins in layers.items()
    }


def matte_mask(obj, material, selectors):
    if not selectors:
        return 0
    parent = obj
    while parent.parent:
        parent = parent.parent
    labels = {"CryptoObject": obj.name, "CryptoMaterial": material.name, "CryptoAsset": parent.name}
    return sum(1 << i for i, sel in enumerate(selectors) if labels[sel["kind"]] in sel["names"])


def image_only(scene, plan):
    """True only when all scene-dependent inputs can be replaced by one film."""
    if len(plan) != 1:
        return False
    pins = next(iter(plan.values()))
    if pins.get("mattes") or pins.get("passes") != ["Image"]:
        return False
    # Conservatively leave cameras, masks, tracking, referenced images,
    # drivers and unfamiliar operations on the original dependency graph.
    permitted = {
        "R_LAYERS", "GROUP", "GROUP_INPUT", "GROUP_OUTPUT", "REROUTE", "FRAME",
        "CURVE_RGB", "LENSDIST", "MIX", "SEPARATE_COLOR", "COMBINE_COLOR",
        "SETALPHA", "MATH", "BLUR", "GLARE", "COLORBALANCE", "EXPOSURE",
        "RGB", "VALUE", "HUE_SAT", "BRIGHTCONTRAST", "VIEWER", "ALPHAOVER",
    }
    return all(
        not group.animation_data and all(node.type in permitted for node in group.nodes)
        for group in trees(scene.compositing_node_group)
    )


def compose(scene, layer, images, width, height, path: Path, *, film_only=False):
    import bpy

    tree = scene.compositing_node_group
    links = {}
    for node, out in sources(tree):
        links.setdefault(node, set()).add(out.name)

    def source(group, image):
        replacement = group.nodes.new("CompositorNodeImage")
        replacement.image = image
        return replacement.outputs["Image"]

    def replace(group, socket, replacement):
        for link in list(socket.links):
            group.links.new(replacement, link.to_socket)

    # Work on the disposable copy only. Substituting the masks first
    # preserves upstream links when the selector's Image output is used.
    for group in list(trees(tree)):
        for node in list(group.nodes):
            if node.type == "OUTPUT_FILE":
                group.nodes.remove(node)
            elif node.type in {"CRYPTOMATTE", "CRYPTOMATTE_V2"} and node in links:
                mask = source(group, images[matte_key(node)])
                if "Matte" in links[node]:
                    replace(group, node.outputs["Matte"], mask)
                if "Image" in links[node]:
                    alpha = group.nodes.new("CompositorNodeSetAlpha")
                    alpha.inputs["Type"].default_value = "Apply Mask"
                    if node.inputs["Image"].is_linked:
                        group.links.new(node.inputs["Image"].links[0].from_socket, alpha.inputs["Image"])
                    else:
                        alpha.inputs["Image"].default_value = node.inputs["Image"].default_value
                    group.links.new(mask, alpha.inputs["Alpha"])
                    replace(group, node.outputs["Image"], alpha.outputs[0])
                group.nodes.remove(node)
    for group in list(trees(tree)):
        for node in list(group.nodes):
            if node.type in {"R_LAYERS", "GROUP_INPUT"}:
                for pin in links.get(node, ()):
                    if node.type == "R_LAYERS" and not node.layer:
                        import numpy as np

                        film = bpy.data.images.new(
                            "Unbound layer", width=width, height=height, alpha=True, float_buffer=True
                        )
                        film.pixels.foreach_set(np.zeros(width * height * 4, dtype=np.float32))
                        film.update()
                    else:
                        film = images[layer_input(scene, node), pin]
                    replace(group, node.outputs[pin], source(group, film))
                if node.type == "R_LAYERS":
                    group.nodes.remove(node)

    class Film(bpy.types.RenderEngine):
        bl_idname = "NEOBLENDER_COMBINED"
        bl_label = "NeoBlender Combined input"
        bl_use_postprocess = True

        def render(self, depsgraph):
            self.end_result(self.begin_result(0, 0, width, height))

    bpy.utils.register_class(Film)
    if film_only:
        # The saved camera and view transform stay on this scene. All render
        # inputs have been rewired above. Do not evaluate their geometry
        # a second time in the compositor's empty RenderEngine callback.
        for child in layer.layer_collection.children:
            child.exclude = True
    r = scene.render
    r.engine = Film.bl_idname
    r.resolution_x, r.resolution_y, r.resolution_percentage = width, height, 100
    r.use_sequencer = r.use_border = r.use_multiview = False
    r.compositor_device = "CPU"
    r.compositor_precision = "FULL"
    r.threads_mode = "FIXED"
    r.threads = 3
    r.filepath = str(path)
    bpy.context.window.view_layer = layer
    layer.use = True
    tree.update_tag()
    scene.update_tag()
    try:
        if bpy.ops.render.render() != {"FINISHED"}:
            raise ValueError(f"{scene.name} / {tree.name}: compositor did not complete")
        bpy.data.images["Render Result"].save_render(str(path), scene=scene)
    finally:
        bpy.utils.unregister_class(Film)
