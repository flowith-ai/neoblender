"""Evaluate spatial displacement math as a Blender mesh corner field.

Only disposable, editable objects receive a modifier. Geometry, UVs and
normals remain intact. The native exporter applies the resulting offsets
using its existing seam averaging and smooth-normal rules.
"""

from displacement import displacement_source
from node_graph import require

# Geometry Nodes and shader graphs share these field implementations.
SHARED = {
    "MATH", "VECT_MATH", "MAP_RANGE", "MIX", "MIX_RGB", "COMBXYZ", "SEPXYZ",
    "SEPARATE_COLOR", "COMBINE_COLOR", "CURVE_RGB", "TEX_WHITE_NOISE",
    "TEX_NOISE", "VECTOR_ROTATE", "RGBTOBW", "VALUE", "RGB",
}


def curves(src, dst):
    src.initialize()
    dst.initialize()
    for key in ("use_clip", "clip_min_x", "clip_min_y", "clip_max_x", "clip_max_y",
                "tone", "extend", "black_level", "white_level"):
        setattr(dst, key, getattr(src, key))
    for a, b in zip(src.curves, dst.curves):
        for point in list(a.points)[1:-1]:
            b.points.new(*point.location)
        dst.update()
        require(len(a.points) == len(b.points), "displacement curve size")
        for old, new in zip(a.points, b.points):
            new.location = old.location
            new.handle_type = old.handle_type
    dst.update()


class Field:
    def __init__(self, tree, mesh):
        self.tree = tree
        self.mesh = mesh
        self.memo = {}
        self.attempted = set()
        self.extended = False

    def link(self, src, dst):
        link = self.tree.links.new(src, dst)
        require(link and link.is_valid, f"invalid field link to {dst.node.name}.{dst.name}")

    def input(self, socket, stack, depth=0):
        require(depth < 96, "recursive displacement field")
        if socket.is_linked:
            return self.output(socket.links[0].from_socket, stack, depth + 1)
        return socket

    def feed(self, src, dst, stack, depth):
        value = self.input(src, stack, depth)
        if value.is_output:
            self.link(value, dst)
        else:
            dst.default_value = value.default_value

    def output(self, socket, stack, depth):
        key = (socket, stack)
        if key in self.memo:
            return self.memo[key]
        require(key not in self.attempted and len(self.attempted) < 512, "recursive or oversized displacement")
        self.attempted.add(key)
        result = self.convert(socket, stack, depth)
        self.memo[key] = result
        return result

    def convert(self, socket, stack, depth):
        src = socket.node
        if src.mute:
            wire = next((e for e in src.internal_links if e.to_socket == socket), None)
            require(wire, f"{src.name}: muted field without passthrough")
            return self.input(wire.from_socket, stack, depth)
        if src.type == "REROUTE":
            return self.input(src.inputs[0], stack, depth)
        if src.type == "GROUP":
            out = next(n for n in src.node_tree.nodes if n.type == "GROUP_OUTPUT" and n.is_active_output)
            return self.input(out.inputs[list(src.outputs).index(socket)], stack + (src,), depth)
        if src.type == "GROUP_INPUT" and stack:
            return self.input(stack[-1].inputs[list(src.outputs).index(socket)], stack[:-1], depth)
        add = self.tree.nodes.new
        if src.type == "TEX_COORD" and socket.name == "Object" and not src.object:
            return add("GeometryNodeInputPosition").outputs[0]
        if src.type in ("UVMAP", "ATTRIBUTE"):
            if src.type == "UVMAP":
                require(not src.from_instancer, "instancer UV field")
                name = src.uv_map or next(a.name for a in self.mesh.uv_layers if a.active_render)
                require(self.mesh.uv_layers.get(name), f"{src.name}: missing UV map {name}")
                kind = "FLOAT_VECTOR"
            else:
                name = src.attribute_name
                layer = self.mesh.attributes.get(name)
                require(src.attribute_type == "GEOMETRY" and layer, f"{src.name}: missing {name}")
                require(layer.data_type in {"FLOAT", "FLOAT_VECTOR", "FLOAT_COLOR", "BYTE_COLOR"}
                        and socket.name != "Alpha", f"{src.name}: unsupported attribute conversion")
                kind = "FLOAT" if layer.data_type == "FLOAT" else "FLOAT_VECTOR"
            node = add("GeometryNodeInputNamedAttribute")
            node.data_type = kind
            node.inputs["Name"].default_value = name
            if kind == "FLOAT_VECTOR" and socket.name in {"Fac", "Factor"}:
                avg = add("ShaderNodeVectorMath")
                avg.operation = "DOT_PRODUCT"
                self.link(node.outputs["Attribute"], avg.inputs[0])
                avg.inputs[1].default_value = (1/3, 1/3, 1/3)
                return avg.outputs["Value"]
            return node.outputs["Attribute"]
        require(src.type in SHARED, f"{src.name}: unsupported field {src.type}")
        if src.type in {"VECTOR_ROTATE", "TEX_WHITE_NOISE"} or (
            src.type == "MATH" and src.operation in {"SNAP", "PINGPONG", "SMOOTH_MAX", "SMOOTH_MIN"}
        ):
            self.extended = True
        types = {"SEPARATE_COLOR": "FunctionNodeSeparateColor", "COMBINE_COLOR": "FunctionNodeCombineColor"}
        node = add(types.get(src.type, src.bl_idname))
        for attr in ("data_type", "operation", "mode", "blend_type", "factor_mode", "use_clamp",
                     "clamp_factor", "clamp_result", "interpolation_type", "clamp", "noise_dimensions",
                     "noise_type", "normalize", "rotation_type", "invert"):
            if hasattr(src, attr):
                setattr(node, attr, getattr(src, attr))
        if src.type == "CURVE_RGB":
            curves(src.mapping, node.mapping)
        if src.type in ("VALUE", "RGB"):
            node.outputs[0].default_value = src.outputs[0].default_value
        for i, pin in enumerate(src.inputs):
            if not pin.enabled:
                continue
            if src.type.startswith("TEX_") and pin.name == "Vector":
                require(pin.is_linked, f"{src.name}: implicit generated coordinates")
            self.feed(pin, node.inputs[i], stack, depth)
        return node.outputs[list(src.outputs).index(socket)]

    def build(self, driver, name):
        tree = self.tree
        for direction in ("INPUT", "OUTPUT"):
            tree.interface.new_socket(name="Geometry", in_out=direction, socket_type="NodeSocketGeometry")
        add = tree.nodes.new
        src = add("NodeGroupInput")
        end = add("NodeGroupOutput")
        store = add("GeometryNodeStoreNamedAttribute")
        store.domain = "CORNER"
        store.data_type = "FLOAT"
        store.inputs["Name"].default_value = name
        self.link(src.outputs[0], store.inputs["Geometry"])
        delta = add("ShaderNodeMath")
        delta.operation = "SUBTRACT"
        scale = add("ShaderNodeMath")
        scale.operation = "MULTIPLY"
        self.feed(driver.inputs["Height"], delta.inputs[0], (), 0)
        self.feed(driver.inputs["Midlevel"], delta.inputs[1], (), 0)
        self.feed(driver.inputs["Scale"], scale.inputs[1], (), 0)
        self.link(delta.outputs[0], scale.inputs[0])
        self.link(scale.outputs[0], store.inputs["Value"])
        self.link(store.outputs["Geometry"], end.inputs[0])


def prepare(scene, override):
    import bpy

    fields = {}
    if override:
        return fields
    for obj in scene.objects:
        if obj.type != "MESH" or obj.hide_render or obj.library or len(obj.material_slots) != 1:
            continue
        material = obj.material_slots[0].material
        if not material or material.displacement_method == "BUMP" or not material.node_tree:
            continue
        out = material.node_tree.get_output_node("CYCLES")
        if not out or not out.inputs["Displacement"].is_linked:
            continue
        tree = None
        try:
            node = displacement_source(out.inputs["Displacement"])
            if node.type != "DISPLACEMENT" or node.space != "OBJECT" or node.inputs["Normal"].is_linked:
                continue
            key = "_nb_displacement"
            if obj.data.attributes.get(key):
                continue
            tree = bpy.data.node_groups.new("Displacement samples", "GeometryNodeTree")
            graph = Field(tree, obj.data)
            graph.build(node, key)
            if not graph.extended:
                continue
            mod = obj.modifiers.new("Displacement samples", "NODES")
            mod.node_group = tree
            fields[obj.name_full] = key
            tree = None
        except (AttributeError, IndexError, KeyError, RuntimeError, StopIteration, TypeError, ValueError):
            # The regular evaluator either handles the graph or supplies
            # its precise object/material/node failure to the caller.
            pass
        finally:
            if tree:
                bpy.data.node_groups.remove(tree)
    return fields
