"""Offline tests. All leases, GPU workers, and client snapshots are fixtures."""
from contextlib import contextmanager, nullcontext
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import scene_capture as sc
from monster_pair_test import LOG
from plan import digest, write
from scene_profile import flag
import verify_ci


class Controls(unittest.TestCase):
    def test_caps_preserve_settings_no_preview_score(self):
        for scene, dims, name in (("spring", [2164, 1080], "View Layer"),
                                  ("junk-shop", [2160, 1080], "Completo"),
                                  ("classroom", [1920, 1080], "interior")):
            saved = sc.p.TARGETS[scene]
            t = dict(saved, layers=[[name, True, 0]], use_denoising=True, use_adaptive_sampling=True,
                     adaptive_threshold=.01, adaptive_min_samples=0)
            for cap in (16, 96):
                settings = sc.plan(scene, t, cap)
                self.assertEqual(settings["transport"], dict(t, samples=cap))
                self.assertEqual(settings["transport"]["res"], dims)
                self.assertEqual(settings["can_stop_early"], cap == 96)
                self.assertEqual(settings["pilot"], min(cap, 80))
            for mutation in (dict(res=[1280, 720]), dict(camera="other"), dict(view="Raw"),
                             dict(use_denoising=False), dict(use_adaptive_sampling=False),
                             dict(layers=[[name, True, 12]]), dict(compositor=not saved["compositor"])):
                with self.assertRaises(ValueError):
                    sc.plan(scene, dict(t, **mutation), 16)
        self.assertFalse(sc.scored(16, 96, False))
        self.assertFalse(sc.scored(96, 256, False))
        self.assertFalse(sc.scored(96, 96, True))
        self.assertTrue(sc.scored(96, 96, False))

    def test_phone_cap_only_changes_sampling_ceiling(self):
        camera = dict(use_adaptive_sampling=True, use_denoising=True, adaptive_threshold=.01,
                      adaptive_min_samples=0, film_exposure=1., samples=256)
        for cap in (16, 96):
            ctx = SimpleNamespace(job={"cycles": 256}, cfg={"cycles": 256}, sampling=camera,
                                  w=1280, h=720, view=dict(frame=0, camera="shot", view="AgX"))
            result = sc.phone_plan(ctx, cap)
            self.assertEqual(ctx.job["cycles"], cap)
            self.assertEqual(ctx.sampling, dict(camera, samples=cap))
            self.assertEqual(result["pilot"], min(80, cap))
            self.assertEqual(camera["samples"], 256)
        ctx.w = 720
        with self.assertRaises(ValueError):
            sc.phone_plan(ctx, 16)

    def test_phone_receipt_has_the_correct_cap_transport_and_guide_policy(self):
        saved = sc.data(sc.prod.HERE / "controls.json")["phone_dark"]
        ctx = SimpleNamespace(cfg=dict(saved=saved), source=Path("phone.nb"), job=dict(cycles=16), w=1280, h=720,
                              sampling=dict(samples=16, use_adaptive_sampling=True, adaptive_threshold=.01,
                                            adaptive_min_samples=0, film_exposure=1.))
        film = Path("phone_16spp.f32")
        log = "\n".join([
            "NB_SCENE_EFFECTIVE " + flag(saved),
            'BENCH_HOT {"cap":16,"seed":365,"ms":[]}',
            json.dumps(dict(first_ms=2, frame=0, mode="still", glass_samples=0, w=1280, h=720, spp=16,
                            denoiser="oidn-quality-metal", denoise=True, device="metal", scene="phone",
                            png=str(film.with_suffix(".png")))),
            "nb: trace tiles=5 path_cap=65536 final_cap=2048 max_paths=8192 max_ms=303.0000 floor=1",
            sc.s.still_parity.OIDN, sc.s.still_parity.NATIVE_NORMAL,
            "CAMERA_RECEIPT " + json.dumps(dict(histogram=[0]*16+[1280*720], cap=16, estimator="cycles_half",
                                             minimum=64, pilot=16, target=.01, exposure=1., step=16)),
            'NB_METAL_COMMANDS {"count": 5, "max_ms": 303.0, "valid": true}',
        ])
        check = lambda text: sc.phone_result(ctx, text, 365, film, dict(peak_ms=303))
        self.assertEqual(check(log)["actual_mean_spp"], 16)
        for key, alt in [('365', '366'), ('spp": 16', 'spp": 96'), ('NB_SCENE_EFFECTIVE', 'bad'),
                         ('camera_forward_z', 'other'), ('1280', '1279'), ('303.0000', '310.0000')]:
            with self.assertRaises(ValueError):
                check(log.replace(key, alt))

    def test_spring_requires_the_original_active_layer_and_compositor(self):
        t = dict(sc.p.TARGETS["spring"], samples=16)
        trace = dict(device=sc.GPU, metal_commands=dict(valid=True, max_ms=45, count=7))
        control = dict(configured=["CPU", "AUTO"], project_device=["CPU", "AUTO"], version="test")
        ctx = SimpleNamespace(layers={"View Layer": "layer0"}, summary=dict(saved_camera={"lens": 50}), control=control)
        post = dict(control, **t, rows=[{}], passes=[0], requested="project", layer_samples={"View Layer":16},
                    layer_traces={"View Layer": trace}, trace=trace, layer_passes={"View Layer": [0]})
        def validate(record):
            return sc.project_result(ctx, record, 'REVIEW_CAMERA {"lens": 50}', 17431,
                                     dict(cap=16, transport=t, pilot=16), dict(peak_ms=45))
        with patch.object(sc.s, "sampling", return_value=dict(pilot=16, means=[16])):
            self.assertEqual(validate(post)["actual_mean_spp"], 16)
            for change in (dict(frame=1), dict(camera="different"), dict(layer_samples={"View Layer": 96}),
                           dict(layer_passes={}), dict(configured=["GPU", "FULL"]), dict(requested="gpu")):
                with self.assertRaises(ValueError):
                    validate(dict(post, **change))


def fixture_package(root):
    root.mkdir()
    side = root / "candidate"
    (side / "shaders").mkdir(parents=True)
    observer = Path(sc.__file__).with_name("observe.m")
    header = bytes.fromhex("cffaedfe0c000001")
    for name in verify_ci.BINS + ("libnbmesh.dylib", "libnbplanes.dylib"):
        (side / name).write_bytes(header + observer.read_bytes() + b"BENCH_HOT CAMERA_RECEIPT")
        (side / name).chmod(0o700)
    for name in ("metal_pt", "metal_post", "still_base", "still_packed", "still_simple"):
        (side / "shaders" / (name+".metallib")).write_bytes(b"MTLB")
    (side / "shaders/still.defines").write_bytes(
        (verify_ci.ROOT / "crates/neoblender-render/src/metal_pt/still.defines").read_bytes())
    (root / "toolchain.txt").write_text("fixture aarch64-apple-darwin --release --locked\n"
                                          + digest(observer) + "  .github/scripts/review-metal.m\n")
    (side / "revision").write_text("a" * 40)
    (side / "no-retry.patch").write_text('+var_os("NB_BENCH_STOP_ON_RESET").is_none()')
    (root / "SHA256SUMS").write_text("".join(digest(file)+"  "+str(file.relative_to(root))+"\n"
                                            for file in root.rglob("*") if file.is_file()))
    return SimpleNamespace(artifacts=root, run="fixture", candidate="a"*40)


class Package(unittest.TestCase):
    def test_observer_package_is_opt_in_and_fully_hashed(self):
        with TemporaryDirectory(dir=Path.cwd()) as temp, patch.object(verify_ci.subprocess, "run") as sign:
            opts = fixture_package(Path(temp) / "metal-pair")
            verify_ci.verify_package(opts, candidate_only=True, observer_only=True)
            self.assertEqual(sign.call_count, 6)
            with self.assertRaises(ValueError):
                verify_ci.verify_package(opts, candidate_only=True)
            (opts.artifacts / "candidate/instanced").write_bytes(b"changed")
            with self.assertRaises(ValueError):
                verify_ci.verify_package(opts, candidate_only=True, observer_only=True)


class Tickets(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory(dir=Path.cwd())
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.label = "spring-000-1-candidate"
        self.path = self.root / "tickets" / self.label
        self.path.mkdir(parents=True)
        self.meta = dict(limit_s=570, held=21, take=1, end=22, valid=True, device=False, device_streak=0,
                         ticket=self.label, events=[], commands=[], competitors=[], observed_command_ms=303)
        self.cmd = dict(log="post.log", flags=sc.s.FLAGS, start=2, end=21, rc=0)

    def test_lease_never_waives_real_error(self):
        meta = dict(self.meta, commands=[self.cmd])
        sc.receipt(meta, self.label, "post", False, 303)
        for bad in (dict(device=True), dict(events=["GPU error"]), dict(device_streak=1),
                    dict(held=570), dict(limit_s=571), dict(watchdog=True), dict(interrupted=True),
                    dict(diagnostic_error="bad audit"), dict(observed_command_ms=304),
                    dict(commands=[dict(self.cmd, rc=1)]), dict(commands=[dict(self.cmd, flags={})]),
                    dict(competitors=[[5, "blender"]])):
            with self.assertRaises(ValueError):
                sc.receipt(dict(meta, **bad), self.label, "post", False, 303)

    def test_only_display_can_lack_a_metal_peak(self):
        meta = dict(self.meta, commands=[dict(self.cmd, log="display.log")], observed_command_ms=None)
        sc.receipt(meta, self.label, "display", False, None)
        with self.assertRaises(ValueError):
            sc.receipt(dict(meta, commands=[self.cmd]), self.label, "post", False, 303)

    def test_successful_contested_frame_keeps_invalid_lease(self):
        log = self.path / "post.log"
        log.write_text(LOG)
        track = self.root / (self.label + ".jsonl")
        track.write_text('{"kind":"sample","registry":42}\n')

        def call(*_):
            self.meta.update(commands=[self.cmd], competitors=[[2, "Blender"], [3, "ffmpeg"]])
            raise ValueError(sc.s.CONTEST)

        @contextmanager
        def fake(label):
            self.assertEqual(label, self.label)
            yield SimpleNamespace(path=self.path, meta=self.meta, call=call)
            self.meta.update(valid=False, error="empty or contested ticket", files={log.name: digest(log)})
            write(self.path / "lease.json", self.meta)
            raise ValueError(self.meta["error"])

        state = dict(scene="spring", tickets={}, phase="capture", timing_valid=False)
        with patch.object(sc.p, "studio_fifo"), patch.object(sc.p.CheckedQueue, "take", side_effect=fake) as lease, \
                patch.object(sc.s, "Monitor", return_value=nullcontext()) as watch, \
                patch.object(sc.s, "load_percent", side_effect=AssertionError):
            q = sc.CaptureQueue(sc.CONTEXT, self.root)
            q.report = state
            with q.take(self.label) as w:
                self.assertEqual(w.call("post", [], {}), LOG)
                with self.assertRaises(ValueError):
                    w.call("post", [], {})
            proof = state["tickets"][self.label]
            self.assertTrue(proof["contested"])
            self.assertFalse(proof["valid"])
            self.assertEqual(proof["guard"]["peak_ms"], 303)
            for label in (self.label, self.label + "-display", self.label.replace("candidate", "cycles")):
                with self.assertRaises(ValueError), q.take(label):
                    self.fail()
            lease.assert_called_once_with(self.label)
            watch.assert_called_once_with(track, interval=.15)

    def test_contested_error_still_stops(self):
        def call(*_):
            self.meta.update(commands=[self.cmd], competitors=[[8, "Blender"]])
            raise ValueError(sc.s.CONTEST)

        (self.path / "post.log").write_text(LOG + "NB_REVIEW_LIMIT")
        worker = sc.OneShot(SimpleNamespace(path=self.path, meta=self.meta, call=call), "post")
        with self.assertRaises(ValueError):
            worker.call("post", [], {})


if __name__ == "__main__":
    unittest.main()
