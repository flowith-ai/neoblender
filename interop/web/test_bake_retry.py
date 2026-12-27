"""Exercise the converter's actual retry paths without a Blender install or a real GPU failure."""
import ast
import os
from pathlib import Path
import tempfile
from types import SimpleNamespace as NS
import unittest

import numpy as np

from bake_checks import GpuErrors, Passes


tree = ast.parse(Path(__file__).with_name("blend_to_web.py").read_text())
body = [n for n in tree.body if getattr(n, "name", "") in ("bake_lightmap", "bake_page")]
code = compile(ast.Module(body, []), "bakes", "exec")


class Retries(unittest.TestCase):
    def setUp(self):
        self.calls, self.images, self.failures = [], [], {}
        self.cycles = NS(device="GPU", seed=0)
        self.g = dict(math=NS(ceil=lambda x: 1), np=np, Passes=Passes, ATLAS=64, LM_SAMPLES=256, LM_SEED=10,
                      BAKE_DEVICE=None, LM_DENOISE=False, sc=NS(cycles=self.cycles), unkey=lambda p: None,
                      note=lambda t: None, new_image=self.new_image, bake=self.bake, pixels=lambda img: img,
                      fill_gaps=lambda a, c: a, bpy=NS(data=NS(images=NS(remove=lambda i: self.images.remove(id(i))))))
        exec(code, self.g)

    def new_image(self, name, floats, fill=None):
        img = np.zeros((64, 64, 4), np.float32)
        self.images.append(id(img))
        return img

    def bake(self, kind, img, objs, samples, pass_filter=None, **kw):
        state = self.failures.get(len(self.calls), 0.5)
        self.calls.append((self.cycles.device, samples, self.cycles.seed, kind, pass_filter))
        if state == "raise":
            raise RuntimeError("bake failed")
        if state != "empty":
            img[..., 3] = 1
            img[..., :3] = 0.2 if state == "lost" else state
        return state == "lost"  # reported by Metal despite returning nonzero pixels

    def light(self, samples, **kw):
        irr, _, _ = self.g["bake_lightmap"](None, "_0", False, samples=samples, **kw)
        self.assertEqual(self.images, [])
        return irr

    def page(self, **kw):
        return self.g["bake_page"]("EMIT", "nb_emission", None, 4, **kw)

    def test_four_passes_with_a_partial_failure(self):
        self.g["math"] = NS(ceil=lambda x: 4)
        self.failures = {1: "lost", 3: "empty"}
        np.testing.assert_allclose(self.light(44), 0.5)
        self.assertEqual([c[1] for c in self.calls], [11, 11, 3, 3, 3, 3, 2, 11, 11])
        self.assertEqual(len({c[2] for c in self.calls}), 8)
        self.assertTrue(all(c[0] == "GPU" for c in self.calls))

    def test_short_pass_uses_exact_samples_and_correct_weights(self):
        self.failures = {0: "empty", 1: 1.0, 2: 0.0, 3: 0.0, 4: 0.0}
        np.testing.assert_allclose(self.light(5), 0.4)
        self.assertEqual([c[1] for c in self.calls], [5, 2, 1, 1, 1])

    def test_one_sample_and_direct_only(self):
        self.failures = {0: "empty"}
        self.g["LM_DENOISE"] = True
        np.testing.assert_allclose(self.light(1, light=("DIRECT",)), 0.5)
        self.assertEqual([c[1] for c in self.calls], [1, 1, 32])
        self.assertEqual(self.calls[1][4], {"DIRECT"})
        self.assertEqual(self.calls[-1][3], "NORMAL")

    def test_light_cpu_fallback_and_restore(self):
        self.failures = {0: "empty", 1: "lost", 2: "lost"}
        np.testing.assert_allclose(self.light(8), 0.5)
        self.assertEqual([c[:2] for c in self.calls], [("GPU", 8), ("GPU", 2), ("GPU", 2), ("CPU", 8)])
        self.assertEqual(self.cycles.device, "GPU")

    def test_covered_black_pages_are_valid(self):
        self.failures = {0: 0.0, 1: 0.0}
        self.assertFalse(self.page()[..., :3].any())
        self.assertFalse(self.light(3).any())
        self.assertEqual(len(self.calls), 2)

    def test_missing_material_page(self):
        self.failures = {0: "lost", 1: "empty"}
        np.testing.assert_allclose(self.page()[..., :3], 0.5)
        self.assertEqual([c[0] for c in self.calls], ["GPU", "GPU", "CPU"])
        self.assertEqual(self.cycles.device, "GPU")
        self.assertEqual(self.images, [])

    def test_occlusion_keeps_the_recovered_image(self):
        self.failures = {0: "lost"}
        result = self.page(keep=True)
        self.assertEqual(self.images, [id(result)])
        self.assertEqual(len(self.calls), 2)

    def test_failed_cpu_bake_restores_device_and_removes_image(self):
        self.failures = {0: "lost", 1: "empty", 2: "raise"}
        with self.assertRaises(RuntimeError):
            self.page()
        self.assertEqual(self.cycles.device, "GPU")
        self.assertEqual(self.images, [])

    def test_cpu_does_not_retry_even_with_an_empty_page(self):
        self.cycles.device = "CPU"
        self.failures = {0: "empty", 1: "empty"}
        self.page()
        self.light(2)
        self.assertEqual([c[0] for c in self.calls], ["CPU", "CPU"])
        self.assertEqual(self.cycles.device, "CPU")

    def test_native_logs_are_preserved_on_both_streams(self):
        for fd in (1, 2):
            with tempfile.TemporaryFile() as log:
                saved = os.dup(fd)
                try:
                    os.dup2(log.fileno(), fd)
                    with GpuErrors() as quiet:
                        os.write(fd, b"Info: Baking map saved\n")
                    with GpuErrors() as gpu:
                        os.write(fd, b"cycles | ERROR Command buffer not completed. status = 5.\n")
                    with self.assertRaises(RuntimeError):
                        with GpuErrors():
                            raise RuntimeError()
                    os.write(fd, b"restored\n")
                finally:
                    os.dup2(saved, fd)
                    os.close(saved)
                self.assertFalse(quiet.lost)
                self.assertTrue(gpu.lost)
                log.seek(0)
                self.assertEqual(log.read(), b"Info: Baking map saved\ncycles | ERROR Command buffer not completed. "
                                             b"status = 5.\nrestored\n")


if __name__ == "__main__":
    unittest.main()
