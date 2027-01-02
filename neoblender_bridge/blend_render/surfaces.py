"""Compile only the parts of the active Cycles surface and volume that reach the output."""

from types import SimpleNamespace

from atlas_surface import Surface
from compat_math import pair_coefficients
from node_graph import Unsupported, require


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
                    type=output.type, target=output.target, is_active_output=True, inputs=Inputs()
                )
            ]
        )

        def __getattr__(self, key):
            return getattr(mat, key)

    return Material()


class ProjectSurface(Surface):
    """Use only opcodes that the native instanced backend implements."""

    project = True

    def material(self, mat):
        self.sources = {}
        result = self._material(mat)
        result["input_nodes"] = self.sources
        output = mat.node_tree.get_output_node("CYCLES")
        surface = output.inputs[0]
        result["surface_node"] = surface.links[0].from_node.name if surface.is_linked else output.name
        return result

    def _material(self, mat):
        output = mat.node_tree.get_output_node("CYCLES")
        require(output, "Material Output: no active Cycles output")
        surface, volume = output.inputs[:2]
        require(surface.is_linked or volume.is_linked, f"{output.name}: empty Material Output")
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

    def output(self, out, shift):
        node = out.node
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
        if not node.mute and node.type == "TEX_COORD" and node.object and out.name == "Object":
            return self._visit(node, self._object_coordinates, node, shift)
        if not node.mute and node.type == "VECTOR_ROTATE":
            return self._visit(node, self._rotation, node, shift)
        if node.type == "TEX_WHITE_NOISE" and node.noise_dimensions == "2D" and not node.mute:
            vector = node.inputs["Vector"]
            uv = self.input(vector, shift) if vector.is_linked else self.coord("Generated", shift)
            return self.emit("white", [uv], 4 + int(out.name == "Color"))
        return self._visit(node, super().output, out, shift)

    def _object_coordinates(self, node, shift):
        require(not node.from_instancer, "external instancer texture space")
        # Apply the other object's full inverse (including shear) to the
        # actual shading position, including the two sampled bump offsets.
        inv = node.object.matrix_world.inverted()
        pos = self.coord("Position", shift)
        axes = [self.emit("vector", [pos, self.literal(row[:3]), self.zero, self.zero], 8) for row in inv[:3]]
        local = self.emit("combine", axes)
        return self.emit("vector", [local, self.literal(inv.translation), self.zero, self.zero], 0)

    def _rotation(self, node, shift):
        def get(key):
            return self.input(node.inputs[key], shift)

        source, center = get("Vector"), get("Center")
        axis = node.rotation_type
        if axis == "EULER_XYZ":
            return self.emit("rotate", [source, center, get("Rotation"), self.zero], 2 + int(node.invert))
        if axis == "AXIS_ANGLE":
            vector = get("Axis")
        else:
            vector = self.literal([float(axis == f"{name}_AXIS") for name in "XYZ"])
        return self.emit("rotate", [source, center, vector, get("Angle")], int(node.invert))

    def shader_link(self, socket, weight, depth):
        # Blender implicitly converts a color connected to a shader input
        # into unit-strength emission, including inside Add/Mix Shader.
        if socket.is_linked and socket.links[0].from_socket.type == "RGBA":
            require(depth < 24 and len(self.leaves) < 8, "excess emission branches")
            args = [self.zero] * 28
            args[0], args[1] = weight, self.input(socket)
            args[7] = args[24] = self.one
            self.meta.update(emission=[1.0] * 3, emission_strength=1.0)
            self.leaves.append([7, 0, args])
            return
        return super().shader_link(socket, weight, depth)

    def shader(self, node, weight, depth=0):
        return self._visit(node, self._shader, node, weight, depth)

    def _shader(self, n, weight, depth):
        # Preserve the active branch of a partially connected mix. No
        # surface is added for an unconnected shader input.
        if n.type in ("ADD_SHADER", "MIX_SHADER") and not n.mute:
            sockets = list(n.inputs)[-2:]
            if sum(s.is_linked for s in sockets) == 1:
                k = int(sockets[1].is_linked)
                if n.type == "MIX_SHADER":
                    weight = self.emit("weight", [weight, self.input(n.inputs[0])], k)
                return self.shader_link(sockets[k], weight, depth + 1)
            if n.type == "ADD_SHADER" and not depth and all(s.is_linked for s in sockets):
                parts = {s.links[0].from_node.type: s.links[0].from_node for s in sockets}
                if set(parts) == {"VOLUME_SCATTER", "VOLUME_ABSORPTION"}:
                    return self._medium(parts["VOLUME_SCATTER"], parts["VOLUME_ABSORPTION"], weight)
        if n.type == "BSDF_HAIR" and not n.mute:
            self.issues.append(
                "legacy Hair BSDF on curves: reflection/transmission can leave backlit strands too dark"
            )
        if n.type == "BSDF_PRINCIPLED" and not n.mute:
            transmission = n.inputs["Transmission Weight"]
            normal = n.inputs["Normal"]
            if normal.is_linked and (transmission.is_linked or transmission.default_value > 0):
                source = normal.links[0].from_node
                if source.type == "BUMP" and not source.mute:
                    self.issues.append(
                        f"{source.name} (BUMP) on transmissive surface: projected pixel footprint, "
                        "reflected highlights and refracted detail can differ"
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
