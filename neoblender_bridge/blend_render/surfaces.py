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
            result = self.compile(source.links[0].from_node, mat)
            if volume.is_linked:
                self._check_medium(output)
            return result
        result = self.compile(surface.links[0].from_node, output_view(mat, output, 0))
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
        if node.type == "TEX_WHITE_NOISE" and node.noise_dimensions == "2D" and not node.mute:
            vector = node.inputs["Vector"]
            uv = self.input(vector, shift) if vector.is_linked else self.coord("Generated", shift)
            return self.emit("white", [uv], 4 + int(out.name == "Color"))
        return self._visit(node, super().output, out, shift)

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
        if n.type in ("BSDF_GLASS", "BSDF_REFRACTION") and n.distribution == "BECKMANN":
            roughness = n.inputs["Roughness"]
            if roughness.is_linked or roughness.default_value:
                self.issues.append("rough Beckmann transmission uses GGX at the same roughness and IOR")
            # At zero roughness both distributions are delta lobes.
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
