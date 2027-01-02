"""Dependency discovery without requiring a running Blender."""

import os
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace as NS
from unittest.mock import patch

from export_dependencies import inputs, observe, tile_paths


class ExportDependencies(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = Path(tmp.name).resolve()
        main = self.dir / "main.blend"
        main.touch()
        self.data = NS(filepath=str(main), is_saved=True, volumes=[], cache_files=[], movieclips=[],
                       images=[], node_groups=[], objects=[], scenes=[], libraries=[])
        self.paths = []
        self.api = NS(data=self.data, app=NS(binary_path="blender", version=(5, 3, 0), build_hash=b"build"),
                      path=NS(abspath=lambda name, library: str(self.dir / name)),
                      utils=NS(blend_paths=lambda **kwargs: self.paths))

    def test_absent_library_image_and_cache_directory_are_watched(self):
        self.data.libraries = [NS(filepath="link.blend", parent=None, packed_file=None)]
        self.data.images = [NS(filepath="map.png", source="FILE", library=None, packed_file=None)]
        cache = self.dir / "blendcache"
        self.paths.append(str(cache) + os.sep)
        first = inputs(self.api)
        self.assertEqual(len(first["missing"]), 3)
        self.assertEqual(inputs(self.api), first)
        (self.dir / "map.png").write_bytes(b"arrived")
        now = inputs(self.api)
        self.assertIn(str(self.dir / "map.png"), now["files"])
        self.assertNotEqual(now, first)
        cache.mkdir()
        self.assertIn("reason", observe(self.api))

    def test_udim_and_uvtile_use_actual_tile_numbers(self):
        image = NS(source="TILED", filepath="map.<UDIM>.exr", library=None,
                   tiles=[NS(number=1001), NS(number=1014)], packed_files=[])
        self.data.images = [image]
        self.paths.append(str(self.dir / image.filepath))
        (self.dir / "map.1001.exr").touch()
        state = inputs(self.api)
        self.assertIn(str(self.dir / "map.1001.exr"), state["files"])
        self.assertEqual(state["missing"], [str(self.dir / "map.1014.exr")])
        self.assertEqual(tile_paths("<UVTILE>.exr", image), {"u1_v1.exr", "u4_v2.exr"})
        image.packed_files = [object()]
        self.assertIn("reason", observe(self.api))
        image.packed_files.append(object())
        self.assertEqual(inputs(self.api)["missing"], [])

    def test_uncertain_dependencies_bypass(self):
        with patch("export_dependencies.os.stat", side_effect=PermissionError):
            self.assertIn("reason", observe(self.api))
        self.paths.append(str(self.dir / "frame-####.exr"))
        self.assertIn("reason", observe(self.api))
        self.paths.clear()
        self.data.images = [NS(source="SEQUENCE")]
        self.assertIn("reason", observe(self.api))


if __name__ == "__main__":
    unittest.main()
