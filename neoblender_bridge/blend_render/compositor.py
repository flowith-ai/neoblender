"""Select a Combined-only compositor and supply its input from a native film."""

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
            elif node.type == "GROUP" and node.node_tree:
                for end in node.node_tree.nodes:
                    if end.type == "GROUP_OUTPUT" and end.is_active_output:
                        pending.extend(
                            (s, (*groups, node)) for s in end.inputs if s.identifier == out.identifier
                        )
            elif node.type == "GROUP_INPUT" and groups:
                pending.extend((s, groups[:-1]) for s in groups[-1].inputs if s.identifier == out.identifier)
            else:
                pending.extend((i, groups) for i in node.inputs if i.is_linked and i.enabled)


def usable(scene, layer, notes):
    tree = scene.compositing_node_group
    if not scene.render.use_compositing or not tree:
        return False
    used = list(sources(tree))
    prefix = f"{scene.name} / {tree.name}"
    problems = set()
    if not used:
        problems.add("no reachable Render Layers image")
    for node, socket in used:
        if node.scene and node.scene != scene:
            problems.add(f"{node.name} uses scene {node.scene.name}")
        if node.layer != layer.name:
            problems.add(f"{node.name} uses layer {node.layer}")
        if socket.name != "Image":
            problems.add(f"{node.name}.{socket.name}")
    if problems:
        notes.add(f"{prefix}: skipping compositor, Combined only; " + ", ".join(sorted(problems)))
        return False
    for group in trees(tree):
        for node in group.nodes:
            if node.type == "OUTPUT_FILE":
                notes.add(f"{prefix} / {group.name} / {node.name}: external File Output disabled")
    return True


def compose(scene, layer, image, width, height, path: Path):
    import bpy

    # Only change this disposable process's copy. Removing every Render
    # Layers node also prevents an unused scene from starting a second render.
    tree = scene.compositing_node_group
    nodes = {n for n, _ in sources(tree)}
    if not nodes or not usable(scene, layer, set()):
        raise ValueError(f"{scene.name} / {tree.name}: changed compositor inputs")
    for group in trees(tree):
        for node in list(group.nodes):
            if node.type == "OUTPUT_FILE":
                group.nodes.remove(node)
            elif node.type == "R_LAYERS":
                if node in nodes:
                    replacement = group.nodes.new("CompositorNodeImage")
                    replacement.image = image
                    for link in list(node.outputs["Image"].links):
                        group.links.new(replacement.outputs["Image"], link.to_socket)
                group.nodes.remove(node)

    class Film(bpy.types.RenderEngine):
        bl_idname = "NEOBLENDER_COMBINED"
        bl_label = "NeoBlender Combined input"
        bl_use_postprocess = True

        def render(self, depsgraph):
            self.end_result(self.begin_result(0, 0, width, height))

    bpy.utils.register_class(Film)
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
    image.update()
    tree.update_tag()
    scene.update_tag()
    if bpy.ops.render.render() != {"FINISHED"}:
        raise ValueError(f"{scene.name} / {tree.name}: compositor did not complete")
    bpy.data.images["Render Result"].save_render(str(path), scene=scene)
