"""Resolve unsupported input fields without replacing the surrounding shader.

The first capture collects only reachable links. On a second capture, before
entering Blender's render callback, evaluate UV-only fields on a temporary
plane. This is an emission *bake* of the requested socket, never a camera
render. No geometry, lights or images in the user's scene are edited.
"""

from types import SimpleNamespace

strict = False
pending = set()
textures = {}
attempted = False
MAX_FIELDS = 8
# No view-, object-, instance- or lighting-dependent input can be reproduced
# by a single UV chart. Reject unknown inputs instead of baking the plane's.
PURE = {
    "REROUTE",
    "VALUE",
    "RGB",
    "MATH",
    "VECT_MATH",
    "CLAMP",
    "MAP_RANGE",
    "VECTOR_ROTATE",
    "SEPXYZ",
    "COMBXYZ",
    "SEPARATE_COLOR",
    "COMBINE_COLOR",
    "RGBTOBW",
    "MIX",
    "MIX_RGB",
    "MAPPING",
    "INVERT",
    "VALTORGB",
    "CURVE_RGB",
    "CURVE_VEC",
    "HUE_SAT",
    "BRIGHTCONTRAST",
    "GAMMA",
    "BLACKBODY",
    "WAVELENGTH",
    "TEX_NOISE",
    "TEX_VORONOI",
    "TEX_GABOR",
    "TEX_WHITE_NOISE",
    "TEX_BRICK",
    "TEX_CHECKER",
    "TEX_WAVE",
    "TEX_MAGIC",
    "TEX_GRADIENT",
    "TEX_IMAGE",
    "REPEAT_INPUT",
    "REPEAT_OUTPUT",
}


def uv_field(socket):
    stack = [socket]
    seen = set()
    has_uv = False
    while stack:
        out = stack.pop()
        if out in seen:
            continue
        seen.add(out)
        node = out.node
        if node.type == "TEX_COORD" and out.name == "UV":
            has_uv = True
            continue
        if node.type not in PURE or len(seen) > 128:
            return False
        if node.type.startswith("TEX_"):
            vector = node.inputs.get("Vector")
            if vector and vector.enabled and not vector.is_linked:
                if node.type != "TEX_IMAGE":
                    return False
                has_uv = True
        if node.type == "REPEAT_OUTPUT":
            start = next(
                (n for n in node.id_data.nodes if getattr(n, "paired_output", None) == node),
                None,
            )
            if start is None:
                return False
            steps = start.inputs["Iterations"]
            if steps.is_linked:
                value = steps.links[0].from_socket
                if value.node.type != "VALUE":
                    return False
                count = value.default_value
            else:
                count = steps.default_value
            if not 0 <= count <= 128:
                return False
        stack.extend(
            link.from_socket for i in node.inputs if i.enabled for link in i.links if not link.is_muted
        )
    return has_uv


def substitute(compiler, socket, shift, error):
    source = socket.links[0].from_socket
    key = compiler.material_name, source.node.name, source.identifier
    if not compiler.groups and key in textures:
        image, chart = textures[key]
        proxy = SimpleNamespace(
            image=image,
            extension="EXTEND",
            interpolation="Linear",
            projection="FLAT",
            projection_blend=0.0,
            outputs={"Alpha": SimpleNamespace(is_linked=False)},
        )
        coord = compiler.coord("UV", shift)
        if chart:
            origin, scale = chart
            coord = compiler.emit(
                "vector", [coord, compiler.literal(origin), compiler.zero, compiler.zero], 1
            )
            coord = compiler.emit("vector", [coord, compiler.literal(scale), compiler.zero, compiler.zero], 3)
        label = "camera footprint" if chart else "unit UV chart"
        compiler.issues.append(
            f"{error}: UV field baked to {image.size[0]}px, details outside the {label} may differ"
        )
        reg = compiler.image(proxy, coord, False)
        if socket.type == "VALUE" and source.type != "VALUE":
            reg = compiler.emit("scalar", [reg], int(source.type == "RGBA"))
        return reg
    if not attempted and not compiler.groups and len(pending) < MAX_FIELDS and uv_field(source):
        pending.add(key)
    # Blender's unconnected receiving socket is a useful local substitute.
    # Preserve all other shader branches, including bump and transparency.
    value = socket.default_value
    compiler.issues.append(f"{error}: approximating {socket.node.name}.{socket.name} with its unlinked value")
    return compiler.literal(value)


def footprint(scene, material):
    """Find close-ups on a single affine quad without relocating the texture.

    A camera can cover less than a texel in the unit square. Bound all four
    corner rays on the plane, and leave a border for filtering. For arbitrary
    meshes, instancing, or implicit UV inputs keep the full chart.
    """
    from mathutils import Vector
    from mathutils.geometry import barycentric_transform, intersect_line_plane

    users = [
        o for o in scene.objects if o.type == "MESH" and any(s.material == material for s in o.material_slots)
    ]
    cam = scene.camera
    if len(users) != 1 or not cam or cam.data.type != "PERSP":
        return None
    obj = users[0]
    mesh = obj.data
    if obj.modifiers or len(mesh.polygons) != 1 or len(mesh.loops) != 4 or not mesh.uv_layers:
        return None
    if any(n.type == "TEX_IMAGE" and not n.inputs["Vector"].is_linked for n in material.node_tree.nodes):
        return None
    points = [mesh.vertices[l.vertex_index].co for l in mesh.loops]
    uv = next((l for l in mesh.uv_layers if l.active_render), mesh.uv_layers.active)
    tex = [v.uv.to_3d() for v in uv.data]
    normal = mesh.polygons[0].normal
    if abs((points[3] - points[0]).dot(normal)) > 1e-5:
        return None

    def project(p):
        return barycentric_transform(p, *points[:3], *tex[:3])

    if (project(points[3]) - tex[3]).length > 1e-5:
        return None
    transform = obj.matrix_world.inverted_safe() @ cam.matrix_world.normalized()
    start = transform.translation
    corners = []
    for ray in cam.data.view_frame(scene=scene):
        end = transform @ ray
        hit = intersect_line_plane(start, end, points[0], normal)
        if hit is None or (hit - start).dot(end - start) <= 0:
            return None
        corners.append(project(hit))
    lo = Vector([min(c[i] for c in corners) for i in range(2)] + [0])
    hi = Vector([max(c[i] for c in corners) for i in range(2)] + [0])
    span = hi - lo
    if min(span.x, span.y) < 1e-7 or max(span.x, span.y) > 0.25:
        return None
    return tuple(lo - 0.125 * span), (1.25 * span.x, 1.25 * span.y, 1.0)


def bake(material, name, identifier, size, chart):
    import bpy

    scene = bpy.context.scene
    isolated = bpy.data.scenes.new("UV field")
    mesh = bpy.data.meshes.new("UV square")
    obj = bpy.data.objects.new("UV square", mesh)
    copy = material.copy()
    try:
        # A fresh scene starts at frame one. Keep animated node sockets
        # (including Repeat iteration counts) at this exact shutter time.
        isolated.frame_set(scene.frame_current, subframe=scene.frame_subframe)
        isolated.collection.objects.link(obj)
        mesh.from_pydata([(0, 0, 0), (1, 0, 0), (1, 1, 0), (0, 1, 0)], [], [(0, 1, 2, 3)])
        mesh.uv_layers.new().uv.foreach_set("vector", [0, 0, 1, 0, 1, 1, 0, 1])
        mesh.materials.append(copy)
        tree = copy.node_tree
        source = next(o for o in tree.nodes[name].outputs if o.identifier == identifier)
        if not uv_field(source):
            raise ValueError("input is no longer UV-local")
        if chart:
            origin, scale = chart
            for node in list(tree.nodes):
                if node.type != "TEX_COORD":
                    continue
                uv = node.outputs["UV"]
                outputs = [link.to_socket for link in uv.links]
                remap = tree.nodes.new("ShaderNodeVectorMath")
                remap.operation = "MULTIPLY_ADD"
                remap.inputs[1].default_value = scale
                remap.inputs[2].default_value = origin
                tree.links.new(uv, remap.inputs[0])
                for socket in outputs:
                    tree.links.new(remap.outputs[0], socket)
        # Only the field flows into the bake. Disconnect any displacement
        # and volume by creating a new output in the disposable copy.
        emission = tree.nodes.new("ShaderNodeEmission")
        tree.links.new(source, emission.inputs["Color"])
        for n in list(tree.nodes):
            if n.type == "OUTPUT_MATERIAL":
                tree.nodes.remove(n)
        output = tree.nodes.new("ShaderNodeOutputMaterial")
        tree.links.new(emission.outputs[0], output.inputs["Surface"])
        target = tree.nodes.new("ShaderNodeTexImage")
        image = bpy.data.images.new("Baked field", width=size, height=size, float_buffer=True)
        image.colorspace_settings.name = "Non-Color"
        target.image = image
        tree.nodes.active = target
        isolated.render.engine = "CYCLES"
        isolated.render.threads_mode = "FIXED"
        isolated.render.threads = 3
        isolated.cycles.device = "CPU"
        isolated.cycles.samples = 1
        isolated.cycles.use_denoising = False
        layer = isolated.view_layers[0]
        layer.objects.active = obj
        obj.select_set(True, view_layer=layer)
        with bpy.context.temp_override(
            scene=isolated,
            view_layer=layer,
            object=obj,
            active_object=obj,
            selected_objects=[obj],
            selected_editable_objects=[obj],
        ):
            if bpy.ops.object.bake(type="EMIT", margin=0, save_mode="INTERNAL") != {"FINISHED"}:
                raise ValueError("field bake did not complete")
        if not image.is_dirty:
            raise ValueError("field bake did not write any pixels")
        return image, chart
    finally:
        bpy.data.scenes.remove(isolated)
        bpy.data.objects.remove(obj, do_unlink=True)
        bpy.data.meshes.remove(mesh)
        bpy.data.materials.remove(copy)


def prepare(req, scene, notes):
    global strict, attempted
    strict = req.get("strict", False)
    pending.clear()
    textures.clear()
    attempted = "bake_fields" in req
    if not attempted or strict:
        return
    import bpy

    by_name = {m.name_full: m for m in bpy.data.materials}
    resolution = req.get("height") or scene.render.resolution_y
    for key in req["bake_fields"][:MAX_FIELDS]:
        mat, node, pin = key
        try:
            material = by_name[mat]
            chart = footprint(scene, material)
            size = min(2048 if chart else 1024, max(512, resolution * (6 if chart else 2)))
            textures[tuple(key)] = bake(material, node, pin, size, chart)
        except (
            ValueError,
            KeyError,
            RuntimeError,
            TypeError,
            StopIteration,
            AttributeError,
        ) as error:
            notes.add(f"{mat} / {node}.{pin}: UV field bake unavailable ({error})")
