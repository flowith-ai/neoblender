"""Bound both instruction count and simultaneous storage in the project VM."""

import sys
import unittest
from types import SimpleNamespace
from pathlib import Path
from unittest.mock import patch

bench = Path(__file__).resolve().parents[2] / "bench"
paths = [bench / "huge", bench / "huge/bridge", bench / "integrated/compat"]
with patch.object(sys, "path", [*map(str, paths), *sys.path]):
    from atlas_surface import Surface
    from node_graph import Unsupported
    from displacement import displacement_source
    from surfaces import ProjectSurface, disconnect_muted
    import tiled_images


class Graph(unittest.TestCase):
    def test_reroutes_reach_the_same_displacement_driver_and_reject_cycles(self):
        class Node:
            type = "REROUTE"
            name = "Wire"

        driver = SimpleNamespace(type="DISPLACEMENT")
        link = SimpleNamespace(from_node=driver)
        socket = SimpleNamespace(is_linked=True, links=[link])
        wire = Node()
        wire.inputs = [socket]
        outer = SimpleNamespace(is_linked=True, links=[SimpleNamespace(from_node=wire)])
        self.assertIs(displacement_source(outer), driver)
        link.from_node = wire
        with self.assertRaisesRegex(Unsupported, "Wire"):
            displacement_source(outer)

    def test_udim_sampling_distinguishes_rows_and_keeps_valid_tiles(self):
        self.assertEqual(tiled_images.coordinates(1014), (3, 1))
        c = ProjectSurface(bench, {}, None, {}, None)
        tex = SimpleNamespace(name="Surface", image=SimpleNamespace(name_full="Tiles"),
                              projection="FLAT", projection_blend=0, extension="REPEAT",
                              interpolation="Linear", outputs=[])
        table = [(0, 0, "first"), (1, 0, None), (3, 1, "last")]
        called = []
        def image(node, uv, alpha):
            called.append(node.image)
            return c.one
        with patch.object(tiled_images, "resolved", {"Tiles": table}):
            result = tiled_images.sample(c, tex, c.coord("Generated"), False, image)
        self.assertEqual(called, ["first", "last"])
        self.assertEqual(c.ops[result][0], "mix")
        self.assertIn("Surface / Tiles: missing image tile 1002", c.issues)
        with self.assertRaisesRegex(Unsupported, "Surface / Tiles"):
            tiled_images.sample(c, tex, c.zero, True, image)

    def test_muted_shader_uses_blender_passthrough(self):
        c = ProjectSurface(bench, {}, None, {}, None)
        source = SimpleNamespace(is_linked=True)
        node = SimpleNamespace(name="Mix", mute=True)
        out = SimpleNamespace(type="SHADER", node=node)
        node.internal_links = [SimpleNamespace(from_socket=source, to_socket=out)]
        socket = SimpleNamespace(is_linked=True)
        target = SimpleNamespace(type="SHADER", node=SimpleNamespace(mute=False))
        def link(s):
            return SimpleNamespace(from_socket=out if s is socket else target)
        with patch.object(c, "input_link", side_effect=link), patch.object(Surface, "shader_link") as resolve:
            c.shader_link(socket, 7, 2)
            resolve.assert_called_once_with(source, 7, 3)

    def test_portals_keep_two_destinations_and_use_hit_position_by_default(self):
        c = ProjectSurface(bench, {}, None, {}, None)
        color = SimpleNamespace(is_linked=False, default_value=(1, 0.5, 0, 1))
        pos = SimpleNamespace(is_linked=False, default_value=(3, 0, 1))
        direction = SimpleNamespace(is_linked=False, default_value=(0, 0, 0))
        n = SimpleNamespace(type="BSDF_RAY_PORTAL", mute=False,
                            inputs={"Color": color, "Position": pos, "Direction": direction})
        with patch.object(sys, "platform", "darwin"), patch.object(
            c, "input", side_effect=lambda s: c.literal(s.default_value)
        ):
            c._shader(n, c.one, 1)
            pos.is_linked = True
            c._shader(n, c.literal(0.25), 1)
        self.assertTrue(c.meta["node_transparent"])
        self.assertEqual([leaf[0] for leaf in c.leaves], [16, 16])
        self.assertEqual(c.leaves[0][2][2], c.coord("Position"))
        self.assertEqual(c.leaves[1][2][2], c.literal((3, 0, 1)))

    def test_radial_outputs_preserve_normalization_and_linked_inputs(self):
        c = ProjectSurface(bench, {}, None, {}, None)
        n = SimpleNamespace(type="ShaderNodeRadialTiling", mute=False, normalize=True,
                            inputs={"Vector": SimpleNamespace(is_linked=False),
                                    "Sides": c.literal(5.25), "Roundness": c.literal(0.25)})
        with patch.object(c, "input", side_effect=lambda value, _: value):
            for index, name in enumerate(("Segment Coordinates", "Segment ID", "Segment Width", "Segment Rotation")):
                out = SimpleNamespace(node=n, identifier=name)
                reg = c.output(out, 0)
                self.assertEqual(c.ops[reg][:3], ["radial_tiling", 4 + index,
                                                 [c.coord("Generated"), c.literal(5.25), c.literal(0.25)]])

    def test_film_only_excludes_camera_sensitive_and_animated_compositors(self):
        from compositor import image_only

        graph = SimpleNamespace(animation_data=None, nodes=[SimpleNamespace(type="R_LAYERS")])
        scene = SimpleNamespace(compositing_node_group=graph)
        plan = {"Layer": {"passes": ["Image"]}}
        with patch("compositor.trees", side_effect=lambda root: [root]):
            self.assertTrue(image_only(scene, plan))
            self.assertFalse(image_only(scene, {"Layer": {"passes": ["Depth", "Image"]}}))
            graph.animation_data = object()
            self.assertFalse(image_only(scene, plan))
            graph.animation_data = None
            graph.nodes.append(SimpleNamespace(type="DEFOCUS"))
            self.assertFalse(image_only(scene, plan))

    def test_muted_wires_are_absent_before_building_the_link_index(self):
        shader = SimpleNamespace(type="BSDF_PRINCIPLED")
        output = SimpleNamespace(type="OUTPUT_MATERIAL", inputs=[SimpleNamespace(is_linked=True)])
        live = SimpleNamespace(is_muted=False, to_node=output)
        tree = SimpleNamespace(links=[
            SimpleNamespace(is_muted=True, to_node=shader),
            SimpleNamespace(is_muted=True, to_node=output),
            live,
        ])
        disconnect_muted(tree)
        self.assertEqual(tree.links, [live])

    def test_transform_vector_ignores_hidden_light_index(self):
        c = ProjectSurface(bench, {}, None, {}, None)
        pin = SimpleNamespace(is_linked=False, default_value=(0.0, 1.0, 0.0))
        light = SimpleNamespace(is_linked=False, default_value=0)
        n = SimpleNamespace(
            type="VECT_TRANSFORM", mute=False, convert_from="OBJECT", convert_to="WORLD",
            vector_type="NORMAL", inputs={0: light, "Vector": pin},
        )
        op = c.ops[c.output(SimpleNamespace(node=n), 0)]
        self.assertEqual(op[:3], ["object_transform", 2, [c.literal(pin.default_value)]])

    def test_float_curve_keeps_domain_and_extrapolation(self):
        c = ProjectSurface(bench, {}, None, {}, None)
        points = [SimpleNamespace(location=SimpleNamespace(x=x)) for x in (2, 6)]
        mapping = SimpleNamespace(
            initialize=lambda: None,
            curves=[SimpleNamespace(points=points)],
            evaluate=lambda _, x: x * x + x,
            extend="EXTRAPOLATED",
        )
        node = SimpleNamespace(mapping=mapping, inputs=[c.one, c.literal(4)])
        with patch.object(c, "input", side_effect=lambda index, _: index):
            c._float_curve(node, None)
        (lookup,) = [op for op in c.ops if op[0] == "curves"]
        self.assertEqual([v[0] for v in lookup[3][::128]], [6, 20, 42])
        self.assertEqual(c.ops[lookup[2][1]][3][0][0], 0.5)
        self.assertEqual([op[1] for op in c.ops if op[1] in (11, 12)], [11, 12])

    def test_link_index_is_local_to_each_material_compiler(self):
        tree = SimpleNamespace(as_pointer=lambda: 1)
        sock = SimpleNamespace(id_data=tree, as_pointer=lambda: 3, is_multi_input=False)
        first = SimpleNamespace(to_socket=sock, multi_input_sort_id=1)
        primary = SimpleNamespace(to_socket=sock, multi_input_sort_id=4)
        tree.links = [first, primary]
        compiler = ProjectSurface(bench, {}, None, {}, None)
        self.assertIs(compiler.input_link(sock), primary)
        tree.links = [first]
        self.assertIs(compiler.input_link(sock), primary)
        self.assertIs(ProjectSurface(bench, {}, None, {}, None).input_link(sock), first)
        sock.is_multi_input = True
        sock.links = [first]
        self.assertIs(compiler.input_link(sock), first)

    def test_long_chain_reuses_registers(self):
        c = ProjectSurface(bench, {}, None, {}, None)
        tail = c.one
        for _ in range(4094):
            tail = c.emit("scalar", [tail])
        c.leaves = [[1, 0, [tail] * 28]]
        with patch.object(Surface, "compile", return_value={"node_graph": {}}):
            c.compile(None, None)
        with self.assertRaisesRegex(Unsupported, "4096"):
            c.emit("scalar", [tail])

    def test_wide_graph_rejected_before_gpu_upload(self):
        c = ProjectSurface(bench, {}, None, {}, None)
        values = [c.literal(i) for i in range(2, 386)]
        tail = c.one
        for v in values:
            tail = c.emit("math", [tail, v, c.zero], 5)
        with patch.object(Surface, "compile", return_value={"node_graph": {}}):
            with self.assertRaisesRegex(Unsupported, "live registers"):
                c.compile(None, None)
