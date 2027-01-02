"""Compile only the parts of the active Cycles surface and volume that reach the output."""

from types import SimpleNamespace

import fragments
from atlas_surface import Surface
from compat_math import pair_coefficients
from node_graph import Unsupported, enum, require


def disconnect_muted(tree):
    # RNA reports is_linked even for a disabled wire. Normalize the disposable
    # tree before the compiler builds its link index or a fragment gets baked.
    muted = [link for link in tree.links if link.is_muted]
    if not muted:
        return
    outputs = [link.to_node for link in muted if link.to_node.type == "OUTPUT_MATERIAL"]
    for link in muted:
        tree.links.remove(link)
    for output in outputs:
        if any(socket.is_linked for socket in output.inputs[:2]):
            continue
        # A disabled last closure still covers the surface. Avoid the
        # missing-material fallback, which would give it a gray diffuse BSDF.
        black = tree.nodes.new("ShaderNodeEmission")
        black.inputs["Strength"].default_value = 0.0
        tree.links.new(black.outputs[0], output.inputs[0])


def output_view(mat, output, part):
    # Both evaluators reference the original node links and values. This
    # read-only view presents one output domain to the single-domain compiler.
    class Inputs:
        def __getitem__(self, key):
            if isinstance(key, slice):
                return [self[0], self[1]][key]
            if key == 1 - part or (part == 1 and key == "Displacement"):
                return SimpleNamespace(is_linked=False)
            return output.inputs[key]

    class Material:
        node_tree = SimpleNamespace(
            nodes=[
                SimpleNamespace(
                    type=output.type,
                    target=output.target,
                    is_active_output=True,
                    inputs=Inputs(),
                )
            ]
        )

        def __getattr__(self, key):
            return getattr(mat, key)

    return Material()


class ProjectSurface(Surface):
    """Use only opcodes that the native instanced backend implements."""

    project = True

    def compile(self, n, mat):
        result = super().compile(n, mat)
        graph = result["node_graph"]
        if len(self.ops) > 384:
            # The backend reuses a destination only *after* the previous
            # value's last read. Check before handing off so that an unusually
            # wide graph can fall back within this slot, not the whole film.
            live = {0, graph.get("bump_reference", 0)}
            for _, _, args in self.leaves:
                live.update(args)
            for i in reversed(range(len(self.ops))):
                live.add(i)
                live.update(self.ops[i][2])
                require(len(live) <= 384, "node instructions exceed 384 live registers")
                live.remove(i)
        return result

    def material(self, mat):
        self.sources = {}
        self.material_name = mat.name_full
        try:
            result = self._material(mat)
        except Unsupported as error:
            if fragments.strict or "node instructions" not in str(error):
                raise
            # Duplicating the entire height graph at two shifted points can
            # overflow even after register reuse. Retry this material only,
            # preserving its base color, transparency and other closures.
            super().__init__(self.out, self.images, self.atlas, self.bindings, self.previous)
            self.sources = {}
            self.material_name = mat.name_full
            self.omit_bump = True
            self.issues.append(f"{error}: skipping bump derivatives to preserve surface color")
            result = self._material(mat)
        if hasattr(self, "instance_sources"):
            used = []
            for i, op in enumerate(result["node_graph"]["ops"]):
                if op[0] == "instance_value":
                    name, node = self.instance_sources[op[1] // 8]
                    op[1] %= 8
                    used.append((i, name, node))
            result["instance_fields"] = used
        result["input_nodes"] = self.sources
        output = mat.node_tree.get_output_node("CYCLES")
        surface = output.inputs[0]
        result["surface_node"] = surface.links[0].from_node.name if surface.is_linked else output.name
        return result

    def _material(self, mat):
        output = mat.node_tree.get_output_node("CYCLES")
        require(output, "Material Output: no active Cycles output")
        surface, volume = output.inputs[:2]
        require(
            surface.is_linked or volume.is_linked,
            f"{output.name}: empty Material Output",
        )
        # Two programs on one geometric boundary. Duplicating the mesh here
        # would change intersections on thin, nested or open surfaces.
        if not surface.is_linked or not volume.is_linked:
            source = surface if surface.is_linked else volume
            # CYCLES may select a different output than the active engine
            # in the UI. Always compile the node returned for that target.
            part = 0 if surface.is_linked else 1
            result = self.compile(source.links[0].from_node, output_view(mat, output, part))
            if volume.is_linked:
                self._check_medium(output)
            return result
        result = self.compile(surface.links[0].from_node, output_view(mat, output, 0))
        volume_root = volume.links[0].from_node
        if volume_root.type.startswith("BSDF_") and not volume_root.mute:
            # A surface BSDF connected directly to Volume adds no medium.
            result["node_graph"]["limits"].append(
                f"{output.name}.Volume / {volume_root.name} ({volume_root.type}): surface BSDF has no volume"
            )
            return result
        inside = ProjectSurface(self.out, self.images, self.atlas, self.bindings)
        inside.sources = {}
        inside.material_name = mat.name_full
        medium = inside.compile(volume.links[0].from_node, output_view(mat, output, 1))
        inside._check_medium(output)
        medium.update(channels=[], name=mat.name_full + " (volume)")
        result["boundary"] = medium
        return result

    def _check_medium(self, output):
        if self.channels or self.attribute:
            sources = ", ".join(sorted(set(self.sources.values())))
            raise Unsupported(
                f"{output.name}.Volume / {sources or 'Attribute'}: cannot interpolate surface attributes"
            )

    def _visit(self, node, fn, *args):
        label = f"{node.name} ({node.type})"
        first = len(self.issues)
        try:
            result = fn(*args)
        except (ValueError, KeyError, IndexError, TypeError, AttributeError) as error:
            raise Unsupported(f"{label} > {error}") from error
        for i in range(first, len(self.issues)):
            if " > " not in self.issues[i]:
                self.issues[i] = f"{label} > {self.issues[i]}"
        return result

    def input(self, socket, shift=0):
        if socket.is_linked and self.input_link(socket).from_node.type == "SHADERTORGB":
            # The EEVEE-only source is absent in Cycles. Different consumers
            # of one output can have different defaults, even two ramps.
            node = self.input_link(socket).from_node
            require(
                hasattr(socket, "default_value"),
                f"{node.name}: missing Cycles input default",
            )
            self.issues.append(
                f"{node.name} (Shader to RGB): EEVEE only, using {socket.node.name}.{socket.name} default as in Cycles"
            )
            return self.literal(socket.default_value)
        try:
            return super().input(socket, shift)
        except Unsupported as error:
            if (
                fragments.strict
                or not socket.is_linked
                or not hasattr(socket, "default_value")
                or socket.type not in {"RGBA", "VECTOR", "VALUE"}
                or "node instructions" in str(error)
            ):
                raise
            return fragments.substitute(self, socket, shift, error)

    def _repeat(self, out, shift):
        # Unroll a bounded, statically sized zone into the ordinary
        # forward-only VM. Each iteration reads the whole previous tuple.
        # The VM has no jump instruction or runtime loop counter.
        end = out.node
        # Complex charts reused by bump offsets can overflow the register
        # budget. A UV-only field can take the isolated chart bake instead.
        if not fragments.strict and not self.groups and fragments.uv_field(out):
            raise Unsupported("UV repeat field")
        start = next((n for n in end.id_data.nodes if getattr(n, "paired_output", None) == end), None)
        require(start is not None, "missing Repeat Input")
        count = self.ops[self.input(start.inputs["Iterations"], shift)]
        require(count[0] == "constant", "varying repeat count")
        n = int(count[3][0][0])
        budget = getattr(self, "repeat_budget", 256)
        require(0 <= n <= min(64, budget), "repeat count outside unroll budget")
        fields = {s.identifier: s for s in end.inputs if s.identifier.startswith("Item_")}
        inputs = {s.identifier: s for s in start.inputs}
        require(
            fields and all(k in inputs and s.type in {"VALUE", "RGBA", "VECTOR"} for k, s in fields.items()),
            "unsupported repeat state",
        )
        if not hasattr(self, "repeat_stack"):
            self.repeat_stack = {}
        require(start not in self.repeat_stack and len(self.repeat_stack) < 4, "nested repeat depth")
        outer = self.seen
        state = {k: self.input(inputs[k], shift) for k in fields}
        try:
            for iteration in range(n):
                self.repeat_budget = getattr(self, "repeat_budget", 256) - 1
                require(self.repeat_budget >= 0, "nested repeat budget")
                self.seen = {}
                self.repeat_stack[start] = dict(state, Iteration=self.literal(iteration))
                state = {k: self.input(s, shift) for k, s in fields.items()}
        finally:
            self.seen = outer
            self.repeat_stack.pop(start, None)
        for pin in end.outputs:
            if pin.identifier in state:
                key = (
                    pin.as_pointer(),
                    shift,
                    self.bump_width if shift else None,
                    tuple(g.as_pointer() for g in self.groups),
                )
                outer[key] = state[pin.identifier]
        return state[out.identifier]

    def output(self, out, shift):
        node = out.node
        if not node.mute and node.type == "BUMP" and getattr(self, "omit_bump", False):
            self.issues.append(f"{node.name}: skipping bump derivatives")
            normal = node.inputs["Normal"]
            return self.input(normal, shift) if normal.is_linked else self.coord("Normal", shift)
        if not node.mute and node.type == "ShaderNodeRadialTiling":
            field = ("Segment Coordinates", "Segment ID", "Segment Width", "Segment Rotation").index(out.identifier)
            vector = node.inputs["Vector"]
            position = self.input(vector, shift) if vector.is_linked else self.coord("Generated", shift)
            return self.emit(
                "radial_tiling",
                [position, self.input(node.inputs["Sides"], shift), self.input(node.inputs["Roundness"], shift)],
                field + 4 * int(node.normalize),
            )
        if not node.mute and node.type == "CURVE_FLOAT":
            return self._visit(node, self._float_curve, node, shift)
        if not node.mute and node.type == "INPUT_SCENE_TIME":
            import bpy

            scene = bpy.context.scene
            t = scene.frame_current_final
            if out.name == "Seconds":
                t *= scene.render.fps_base / scene.render.fps
            return self.literal(t)
        if not node.mute and node.type == "REPEAT_INPUT" and node in getattr(self, "repeat_stack", {}):
            return self.repeat_stack[node][out.identifier]
        if not node.mute and node.type == "REPEAT_OUTPUT":
            return self._visit(node, self._repeat, out, shift)
        if not node.mute:
            name = ""
            if node.type in {"NORMAL_MAP", "TANGENT", "UVMAP"}:
                name = node.uv_map
            elif node.type == "ATTRIBUTE":
                name = node.attribute_name
            elif node.type == "VERTEX_COLOR":
                name = node.layer_name or "__ACTIVE_COLOR__"
            if name:
                self.sources[name] = f"{node.name} ({node.type})"
        if not node.mute and node.type == "UVMAP" and node.uv_map and shift:
            require(not node.from_instancer, "instancer UV")
            return self._shifted_channel("uv", node.uv_map, shift)
        if not node.mute and node.type == "ATTRIBUTE" and node.attribute_type == "GEOMETRY" and shift:
            # A named attribute may carry procedural coordinates. Offset
            # the interpolation weights before evaluating the height graph.
            if out.name in {"Color", "Vector", "Fac", "Factor"}:
                value = self._shifted_channel("attr", node.attribute_name, shift)
                if out.name in {"Fac", "Factor"}:
                    third = self.literal(1.0 / 3)
                    return self.emit("vector", [value, third, self.zero, self.zero], 8)
                return value
        if not node.mute and node.type == "ATTRIBUTE" and node.attribute_type == "INSTANCER":
            require(bool(node.attribute_name), "empty instancer attribute")
            if not hasattr(self, "instance_sources"):
                self.instance_sources = []
            pair = (node.attribute_name, node.name)
            if pair not in self.instance_sources:
                self.instance_sources.append(pair)
            mode = enum(out.name, "Color Vector Fac Alpha Factor")
            return self.emit("instance_value", mode=8 * self.instance_sources.index(pair) + mode)
        if not node.mute and node.type == "ATTRIBUTE" and node.attribute_type == "OBJECT":
            return self.channel(
                "object",
                node.attribute_name,
                enum(out.name, "Color Vector Fac Alpha Factor"),
            )
        if not node.mute and node.type == "TEX_COORD" and out.name == "Camera":
            return self._camera_transform(self.coord("Position", shift), "WORLD", "CAMERA", "POINT")
        if not node.mute and node.type == "TEX_COORD" and node.object and out.name == "Object":
            return self._visit(node, self._object_coordinates, node, shift)
        if (
            not node.mute
            and node.type == "VECT_TRANSFORM"
            and "CAMERA" in {node.convert_from, node.convert_to}
            and node.convert_from != node.convert_to
        ):
            return self._visit(node, self._camera_space, node, shift)
        if (
            not node.mute
            and node.type == "VECT_TRANSFORM"
            and {node.convert_from, node.convert_to} == {"OBJECT", "WORLD"}
        ):
            # Instances and shutter samples can each use a different basis.
            mode = enum(node.vector_type, "POINT VECTOR NORMAL") + 3 * int(node.convert_from == "WORLD")
            return self.emit("object_transform", [self.input(node.inputs["Vector"], shift)], mode)
        if not node.mute and node.type == "VECTOR_ROTATE":
            return self._visit(node, self._rotation, node, shift)
        if node.type == "TEX_WHITE_NOISE" and node.noise_dimensions == "2D" and not node.mute:
            vector = node.inputs["Vector"]
            uv = self.input(vector, shift) if vector.is_linked else self.coord("Generated", shift)
            return self.emit("white", [uv], 4 + int(out.name == "Color"))
        result = self._visit(node, super().output, out, shift)
        if node.type == "BUMP" and not node.mute:
            op, _, inputs, _ = self.ops[result]
            if op == "bump" and len(set(inputs[:3])) == 1 and self.ops[inputs[0]][0] != "constant":
                warning = f"{node.name}: Height has no spatial derivatives, bump detail may be flat"
                if warning not in self.issues:
                    self.issues.append(warning)
        return result

    def image(self, n, uv, alpha):
        if n.image and n.image.source == "TILED":
            raise Unsupported(f"{n.name} / {n.image.name_full}: UDIM texture unavailable, color and masks may differ")
        return super().image(n, uv, alpha)

    def _shifted_channel(self, kind, name, shift):
        # Use the named channel's barycentric interpolation. Nested bumps
        # translate in both directions before evaluating the texture.
        center = self.channel(kind, name, 1)
        base = self.ops[center][1] - 1
        if isinstance(shift, tuple):
            dx, dy = shift
        else:
            dx, dy = (self.bump_width, 0) if shift == 1 else (0, self.bump_width)
        result = center
        for field, width in ((5, dx), (6, dy)):
            if width:
                sample = self.emit("channel_data", mode=base + field, rows=[(width, 0, 0, 0)])
                if result == center:
                    result = sample
                else:
                    delta = self.emit("vector", [sample, center, self.zero, self.zero], 1)
                    result = self.emit("vector", [result, delta, self.zero, self.zero], 0)
        return result

    def _float_curve(self, node, shift):
        # The same 257-entry linear interpolation as RGB Curves, but
        # retain the mapping's input range and endpoint extension.
        mapping = node.mapping
        mapping.initialize()
        curve = mapping.curves[0]
        lo, hi = curve.points[0].location.x, curve.points[-1].location.x
        require(hi > lo, "empty Float Curve range")
        rows = [
            (mapping.evaluate(curve, lo + (hi - lo) * j / 256),) * 4
            for j in range(257)
        ]
        value = self.input(node.inputs[1], shift)
        fac = self.input(node.inputs[0], shift)

        def op(code, x, y):
            return self.emit("math", [x, y, self.zero], code)

        x = value if lo == 0 else op(1, value, self.literal(lo))
        if hi - lo != 1:
            x = op(3, x, self.literal(hi - lo))
        mapped = self.emit("curves", [self.one, x], rows=rows)
        if mapping.extend == "EXTRAPOLATED":
            for side, end, bound in ((-1, lo, 11), (1, hi, 12)):
                delta = side * (hi - lo)
                slope = (mapping.evaluate(curve, end + delta) - mapping.evaluate(curve, end)) / delta
                if slope:
                    distance = op(bound, op(1, value, self.literal(end)), self.zero)
                    mapped = op(0, mapped, op(2, self.literal(slope), distance))
        if fac == self.one:
            return mapped
        return op(0, value, op(2, fac, op(1, mapped, value)))

    def _object_coordinates(self, node, shift):
        require(not node.from_instancer, "external instancer texture space")
        # Apply the other object's full inverse (including shear) to the
        # actual shading position, including the two sampled bump offsets.
        inv = node.object.matrix_world.inverted()
        pos = self.coord("Position", shift)
        axes = [self.emit("vector", [pos, self.literal(row[:3]), self.zero, self.zero], 8) for row in inv[:3]]
        local = self.emit("combine", axes)
        return self.emit("vector", [local, self.literal(inv.translation), self.zero, self.zero], 0)

    def _camera_space(self, node, shift):
        return self._camera_transform(
            self.input(node.inputs["Vector"], shift), node.convert_from, node.convert_to, node.vector_type
        )

    def _camera_transform(self, src, origin, dest, kind):
        from mathutils import Matrix
        from project_capture import render_camera

        # Blender camera space has +Z pointing into the scene.
        matrix = render_camera.matrix_world.normalized() @ Matrix.Diagonal((1, 1, -1, 1))
        mode = enum(kind, "POINT VECTOR NORMAL")
        if origin == "OBJECT":
            src = self.emit("object_transform", [src], mode)
        if dest == "CAMERA":
            matrix = matrix.inverted_safe()
        normal = kind == "NORMAL"
        if normal:
            matrix = matrix.to_3x3().inverted_safe().transposed()
        result = self.emit(
            "combine",
            [
                self.emit("vector", [src, self.literal(row[:3]), self.zero, self.zero], 8)
                for row in matrix[:3]
            ],
        )
        if normal:
            result = self.emit("vector", [result, self.zero, self.zero, self.zero], 12)
        if kind == "POINT":
            result = self.emit("vector", [result, self.literal(matrix.translation), self.zero, self.zero], 0)
        return self.emit("object_transform", [result], mode + 3) if dest == "OBJECT" else result

    def _rotation(self, node, shift):
        def get(key):
            return self.input(node.inputs[key], shift)

        source, center = get("Vector"), get("Center")
        axis = node.rotation_type
        if axis == "EULER_XYZ":
            return self.emit(
                "rotate",
                [source, center, get("Rotation"), self.zero],
                2 + int(node.invert),
            )
        if axis == "AXIS_ANGLE":
            vector = get("Axis")
        else:
            vector = self.literal([float(axis == f"{name}_AXIS") for name in "XYZ"])
        return self.emit("rotate", [source, center, vector, get("Angle")], int(node.invert))

    def shader_link(self, socket, weight, depth):
        # Blender supplies a specific passthrough socket for each muted
        # output. Follow that wire even when the output is a closure.
        if socket.is_linked:
            out = self.input_link(socket).from_socket
            if out.node.mute and out.type == "SHADER":
                link = next((e for e in out.node.internal_links if e.to_socket == out), None)
                if link and link.from_socket.is_linked:
                    require(depth < 24, f"{out.node.name}: recursive shader passthrough")
                    return self.shader_link(link.from_socket, weight, depth + 1)
        # Blender implicitly converts a color connected to a shader input
        # into unit-strength emission, including inside Add/Mix Shader.
        if socket.is_linked and self.input_link(socket).from_socket.type in {"RGBA", "VECTOR", "VALUE"}:
            require(depth < 24 and len(self.leaves) < 8, "excess emission branches")
            args = [self.zero] * 28
            args[0], args[1] = weight, self.input(socket)
            args[7] = args[24] = self.one
            self.meta.update(emission=[1.0] * 3, emission_strength=1.0)
            self.leaves.append([7, 0, args])
            return
        return super().shader_link(socket, weight, depth)

    def shader(self, node, weight, depth=0):
        before = len(self.leaves)
        try:
            return self._visit(node, self._shader, node, weight, depth)
        except Unsupported as error:
            if (
                fragments.strict
                or len(self.leaves) != before
                or before >= 8
                or "node instructions" in str(error)
                or node.type.startswith("VOLUME_")
            ):
                raise
            # Keep the mix weight and any color texture. An EEVEE lighting
            # shader has coverage but no Cycles closure.
            color = node.inputs.get("Base Color") or node.inputs.get("Color")
            args = [self.zero] * 28
            args[0] = weight
            args[4], args[7] = self.literal(1.5), self.one
            if node.type == "LIGHT_ACCUMULATION":
                message = "EEVEE lighting, no Cycles closure"
            else:
                args[1] = self.input(color) if color else self.literal(0.8)
                message = "approximating shader by diffuse, reflections may differ"
            self.leaves.append([1, 0, args])
            self.lobes += 1
            self.issues.append(f"{error}: {message}")

    def _shader(self, n, weight, depth):
        if n.type == "BSDF_RAY_PORTAL" and not n.mute:
            import sys

            require(sys.platform == "darwin", "Ray Portal needs the Metal integrator")
            require(len(self.leaves) < 8, "excess portal branches")
            args = [self.zero] * 28
            position = n.inputs["Position"]
            args[0] = weight
            args[1] = self.input(n.inputs["Color"])
            args[2] = self.input(position) if position.is_linked else self.coord("Position")
            args[3] = self.input(n.inputs["Direction"])
            args[7] = self.one
            self.leaves.append([16, 0, args])
            self.meta["node_transparent"] = True
            return
        # Preserve the active branch of a partially connected mix. No
        # surface is added for an unconnected shader input.
        if n.type in ("ADD_SHADER", "MIX_SHADER") and not n.mute:
            sockets = list(n.inputs)[-2:]
            if sum(s.is_linked for s in sockets) == 1:
                k = int(sockets[1].is_linked)
                if n.type == "MIX_SHADER":
                    weight = self.emit("weight", [weight, self.input(n.inputs[0])], k)
                return self.shader_link(sockets[k], weight, depth + 1)
            if n.type == "MIX_SHADER" and not depth and all(s.is_linked for s in sockets):
                first, second = (s.links[0].from_node for s in sockets)
                if {first.type, second.type} == {
                    "PRINCIPLED_VOLUME",
                    "VOLUME_ABSORPTION",
                }:
                    return self._mix_medium(n, first, second, weight)
            if n.type == "ADD_SHADER" and not depth and all(s.is_linked for s in sockets):
                parts = {s.links[0].from_node.type: s.links[0].from_node for s in sockets}
                if set(parts) == {"VOLUME_SCATTER", "VOLUME_ABSORPTION"}:
                    return self._medium(parts["VOLUME_SCATTER"], parts["VOLUME_ABSORPTION"], weight)
                if set(parts) == {"ADD_SHADER", "EMISSION"} and not parts["ADD_SHADER"].mute:
                    pair = {
                        s.links[0].from_node.type: s.links[0].from_node
                        for s in parts["ADD_SHADER"].inputs
                        if s.is_linked
                    }
                    if set(pair) == {"VOLUME_SCATTER", "VOLUME_ABSORPTION"}:
                        self._medium(pair["VOLUME_SCATTER"], pair["VOLUME_ABSORPTION"], weight)
                        emitter = parts["EMISSION"]
                        require(not emitter.mute, f"{emitter.name}: muted volume emission")
                        self.leaves[-1][2][23:25] = [self.input(emitter.inputs[i]) for i in (0, 1)]
                        self.meta["integrate_emission"] = True
                        return
        if n.type == "SUBSURFACE_SCATTERING" and not n.mute and n.falloff.startswith("RANDOM_WALK"):
            require(len(self.leaves) < 8 and self.lobes < 8, "excess scattering lobes")
            args = [self.zero] * 28
            args[0], args[1], args[7] = weight, self.input(n.inputs["Color"]), self.one
            if n.inputs["Normal"].is_linked:
                args[2] = self.input(n.inputs["Normal"])
            args[4] = self.input(n.inputs["IOR"])
            mode = 1 if n.falloff == "RANDOM_WALK_LEGACY" else 2
            args[26] = self.emit(
                "scatter",
                [
                    self.input(n.inputs["Radius"]),
                    self.input(n.inputs["Scale"]),
                    self.one,
                ],
            )
            args[27] = self.emit(
                "combine",
                [self.literal(mode), self.input(n.inputs["Anisotropy"]), args[4]],
            )
            self.leaves.append([1, 0, args])
            self.lobes += 1
            self.meta.update(subsurface_weight=1.0, refract_entry=True)
            self.issues.append("standalone random walk uses the native diffusion entry model")
            return
        if n.type == "BSDF_HAIR" and not n.mute:
            self.issues.append(
                "legacy Hair BSDF on curves: reflection/transmission can leave backlit strands too dark"
            )
        if n.type == "BSDF_PRINCIPLED" and not n.mute:
            sss = n.inputs["Subsurface Weight"]
            if depth and (sss.is_linked or sss.default_value > 0):
                self.issues.append(
                    "mixed subsurface profiles share a sampled continuation, "
                    "scattering near overlapping surfaces can differ"
                )
            transmission = n.inputs["Transmission Weight"]
            normal = n.inputs["Normal"]
            if normal.is_linked:
                source = normal.links[0].from_node
                if source.type == "BUMP" and not source.mute:
                    metallic = n.inputs["Metallic"]
                    if transmission.is_linked or transmission.default_value > 0:
                        self.issues.append(
                            f"{source.name} (BUMP) on transmissive surface: projected pixel footprint, "
                            "reflected highlights and refracted detail can differ"
                        )
                    elif metallic.is_linked or metallic.default_value > 0:
                        self.issues.append(
                            f"{source.name} (BUMP) on reflective surface: projected pixel footprint, "
                            "fine ripples may produce sharper reflections"
                        )
                    if sss.is_linked or sss.default_value > 0:
                        self.issues.append(
                            f"{source.name} (BUMP) with subsurface scattering: the native walk "
                            "can change the tint and contrast of fine surface detail"
                        )
        if n.type in ("BSDF_GLASS", "BSDF_REFRACTION") and n.distribution == "BECKMANN":
            roughness = n.inputs["Roughness"]
            if roughness.is_linked or roughness.default_value:
                self.issues.append("rough Beckmann transmission uses GGX at the same roughness and IOR")
            else:
                # Primary rays see a delta distribution. Filter Glossy may
                # still broaden this interface on an indirect path.
                self.issues.append(
                    "sharp Beckmann glass: paths broadened by Filter Glossy use GGX, indirect light can differ"
                )
            n = SimpleNamespace(type=n.type, inputs=n.inputs, distribution="GGX", mute=n.mute)
        return super().shader(n, weight, depth)

    def _mix_medium(self, mix, first, second, weight):
        # One phase function plus an absorbing component. Combine their
        # physical coefficients, not the displayed colors.
        require(not first.mute and not second.mute, "muted volume branch")
        absorb, volume = (first, second) if first.type == "VOLUME_ABSORPTION" else (second, first)
        factor = self.input(mix.inputs[0])
        a = self.emit("weight", [weight, factor], int(absorb == second))
        v = self.emit("weight", [weight, factor], int(volume == second))
        super().shader(volume, self.one, 0)
        args = self.leaves[-1][2]

        def op(code, x, y):
            return self.emit("vector", [x, y, self.zero, self.zero], code)

        require(
            args[5] == self.zero
            or (
                not volume.inputs["Absorption Color"].is_linked
                and not any(volume.inputs["Absorption Color"].default_value[:3])
            ),
            f"{volume.name}: colored absorption inside mixed Principled Volume",
        )
        da = op(2, a, self.input(absorb.inputs["Density"]))
        dv = op(2, v, args[3])
        scattering = op(2, args[1], dv)
        absorption = op(2, op(1, self.one, self.input(absorb.inputs["Color"])), da)
        absorption = op(0, absorption, op(1, dv, scattering))
        density = op(0, da, dv)
        args[1] = op(3, scattering, density)
        args[3] = density
        root = op(
            15,
            self.zero,
            op(1, self.one, op(3, absorption, op(1, density, scattering))),
        )
        args[5] = op(2, root, root)
        args[24] = op(2, v, args[24])

    def _medium(self, scatter, absorb, weight):
        # Reuse the coefficient conversion from the integrated adapter.
        require(not scatter.mute and not absorb.mute, "muted volume branch")

        def pair(node):
            return self.input(node.inputs["Color"]), self.input(node.inputs["Density"])

        def op(code, a, b):
            return self.emit("vector", [a, b, self.zero, self.zero], code)

        args = [self.zero] * 28
        args[0] = weight
        args[1], args[3], args[5] = pair_coefficients(op, self.zero, self.one, pair(absorb), pair(scatter))
        args[4] = self.input(scatter.inputs["Anisotropy"])
        args[7] = self.one
        self.meta["node_transparent"] = True
        self.leaves.append([13, 0, args])
