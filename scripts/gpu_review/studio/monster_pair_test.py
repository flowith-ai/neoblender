"""Offline Monster checks. Do not run the queue, monitor or native worker."""
from contextlib import contextmanager, nullcontext
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import monster_pair as pair

LOG = """NB_REVIEW_DEVICE rt=1 limit_ms=100 name=Apple M5 Max registry=42
NB_REVIEW_POLICY audit_ms=100 hard_ms=none
NB_REVIEW_STAGE i=1 label=blas ms=303.000000
NB_REVIEW_CLOCK pid=23 i=1 start=2.000000000 end=2.303000000 completed_ns=2303200000
NB_REVIEW_SLOW i=1 ms=303.000000
NB_REVIEW_COMMANDS count=1 peak_ms=303.000000 submitted=1
NB_REVIEW_AUDIT slow=1
"""


class Audit(unittest.TestCase):
    def test_staging_never_takes_a_place_or_extends_a_lease(self):
        with patch.object(pair.p, "studio_fifo") as api, patch.object(pair.p, "check_space"), patch.object(pair.time, "sleep"):
            api.return_value.competitors.side_effect = [[(420, "Blender")], []]
            pair.wait_free(Path("."), 4)
            api.return_value.Queue.assert_not_called()
        with patch.object(pair.time, "time", return_value=100), patch.object(pair.time, "monotonic", return_value=20):
            t = SimpleNamespace(stop=584, meta={})
            pair.shorten(t, 2000)
            self.assertEqual(t.stop, 584)
            pair.shorten(t, 140)
            self.assertEqual(t.stop, 54)
            with self.assertRaises(ValueError):
                pair.shorten(t, 105)

    def test_observation_is_not_a_time_limit(self):
        result = pair.observe(LOG)
        self.assertEqual(result["peak_ms"], 303)
        self.assertEqual(result["slow"], 1)
        self.assertIsNone(result["hard_ms"])
        for bad in [LOG + "GPU failed", LOG + "NB_REVIEW_LIMIT", LOG + "NB_REVIEW_BUSY",
                    LOG.replace("submitted=1", "submitted=2"), LOG.replace("slow=1", "slow=0"),
                    LOG.replace("none", "250"), LOG.replace("rt=1", "rt=0"),
                    LOG.replace("303.0", "0.0"), LOG.replace("i=1 ms", "i=2 ms"),
                    LOG.replace("2.303", "2.304"), LOG.replace("STAGE", "unknown")]:
            with self.assertRaises(ValueError):
                pair.observe(bad)

    def test_lease_still_checks_deadline_and_device(self):
        meta = dict(ticket=pair.LABEL, limit_s=570, held=5, take=1, end=6, device=False, events=[],
                    commands=[dict(rc=0, log="post.log", start=2, end=5, flags=pair.s.FLAGS)],
                    valid=True, competitors=[], device_streak=0, observed_command_ms=303)
        pair.validate_lease(meta, False, 303)
        for change in [dict(device=True), dict(device_streak=1), dict(held=570), dict(watchdog=True),
                       dict(events=["reset"]), dict(valid=False), dict(observed_command_ms=304),
                       dict(commands=[dict(meta["commands"][0], rc=1)]), dict(competitors=[[1, "ffmpeg"]]),
                       dict(commands=[dict(meta["commands"][0], flags={})])]:
            with self.assertRaises(ValueError):
                pair.validate_lease(dict(meta, **change), False, 303)

    def test_only_a_verified_interruption_and_completed_pass_can_pair(self):
        log = LOG.replace("i=1 ", "i=2 ").replace("count=1", "count=2").replace("submitted=1", "submitted=2")
        log += "NB_REVIEW_INTERRUPTED i=1\n"
        with self.assertRaises(ValueError):
            pair.observe(log)
        log += "nb: resumed interrupted Metal pass 4\n"
        self.assertEqual(pair.observe(log)["recovered"], 1)
        for bad in [log.replace("INTERRUPTED i=1", "INTERRUPTED i=2"), log + "GPU Hang"]:
            with self.assertRaises(ValueError):
                pair.observe(bad)

    def test_only_a_complete_worker_can_supply_a_contested_image(self):
        meta = dict(ticket=pair.LABEL, limit_s=570, held=5, take=1, end=6, device=False, events=[],
                    commands=[dict(rc=0, log="post.log", start=2, end=5, flags=pair.s.FLAGS)],
                    valid=False, competitors=[[3, "Blender"]], device_streak=0, observed_command_ms=None,
                    error="failed worker or non-encoder contention")
        pair.validate_lease(meta, True, 303, imported=True)
        for change in [dict(valid=True), dict(events=["GPU hang"]), dict(held=570), dict(competitors=[]),
                       dict(commands=[dict(meta["commands"][0], rc=1)])]:
            with self.assertRaises(ValueError):
                pair.validate_lease(dict(meta, **change), True, 303, imported=True)

    def test_spp_does_not_change_sampling_policy(self):
        t = dict(res=[1080, 1080], use_adaptive_sampling=True, use_denoising=True, compositor=False,
                 adaptive_threshold=.01, adaptive_min_samples=0, layers=[["View Layer", True, 0]])
        low, high = [pair.sampling(t, n) for n in (16, 96)]
        self.assertEqual(low["pilot"], 16)
        self.assertFalse(low["can_stop_early"])
        self.assertEqual(high["pilot"], 80)
        self.assertTrue(high["can_stop_early"])
        self.assertEqual(low["transport"], dict(high["transport"], samples=16))
        with self.assertRaises(ValueError):
            pair.sampling(dict(t, use_adaptive_sampling=False), 16)


class Reservation(unittest.TestCase):
    def setUp(self):
        d = TemporaryDirectory(dir=Path.cwd())
        self.addCleanup(d.cleanup)
        self.base = Path(d.name)
        self.batch = self.base / "batch"

    def test_order_and_identity(self):
        opt = pair.options(["--batch", str(self.batch), "--side", "new"])
        pins = {"new": "b" * 64, "old": "a" * 64}
        settings = dict(spp=16)
        with self.assertRaises(ValueError):
            pair.previous(opt, pins, settings)
        opt.offline = True
        pair.previous(opt, pins, settings)
        opt.offline = False
        old = self.batch / "old"
        old.mkdir(parents=True)
        doc = dict(status="captured", side="old", settings=settings, binary=dict(sha256=pins["old"]),
                   png_sha256="a", rgb_sha256="b", timing_valid=False)
        with patch.object(pair, "check_result"):
            for changed in [dict(status="stopped"), dict(settings=dict(spp=96)), dict(binary=dict(sha256=pins["new"]))]:
                pair.write(old / "summary.json", dict(doc, **changed))
                with self.assertRaises(ValueError):
                    pair.previous(opt, pins, settings)
            pair.write(old / "summary.json", doc)
            pair.previous(opt, pins, settings)
            opt.side = "old"
            with self.assertRaises(ValueError):
                pair.previous(opt, pins, settings)

    def test_fixed_can_run_in_a_clean_standalone_batch(self):
        opt = pair.options(["--batch", str(self.batch), "--side", "fixed", "--spp", "96"])
        pair.previous(opt, {"new": "d" * 64}, dict(spp=96))

    def test_reject_swapped_revisions_or_edited_binary(self):
        file = self.base / "instanced"
        file.write_bytes(bytes.fromhex("cffaedfe0c000001") + Path(pair.__file__).with_name("observe.m").read_bytes())
        file.chmod(0o700)
        opts = pair.options(["--batch", str(self.batch), "--side", "old", "--old", str(file),
                             "--old-sha256", pair.digest(file), "--offline"])
        rev = self.base / "revision"
        rev.write_text(pair.REVISIONS["new"])
        with self.assertRaisesRegex(ValueError, "revision"):
            pair.binaries(opts)
        rev.write_text(pair.REVISIONS["old"])
        self.assertEqual(pair.binaries(opts)[1], "old")
        file.write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "executable"):
            pair.binaries(opts)

    def test_one_observed_worker_no_relaunch_after_failure(self):
        out = self.batch / "new"
        ticket = out / "tickets" / pair.LABEL
        ticket.mkdir(parents=True)
        scratch = self.base / "scratch"
        binary = scratch / "artifacts/candidate/instanced"
        binary.parent.mkdir(parents=True)
        binary.write_bytes(b"fixture")
        sha = pair.digest(binary)
        r = dict(binary=dict(sha256=sha), settings=dict(blender_sha256=sha, oidn_sha256=sha))
        ctx = SimpleNamespace(huge=scratch, env={})

        @contextmanager
        def take(label):
            self.assertEqual(label, pair.LABEL)
            yield SimpleNamespace(path=ticket, meta={})

        def fail(*args):
            (ticket / "post.log").write_text("NB_REVIEW_LIMIT")
            pair.write(ticket / "lease.json", dict(ticket=pair.LABEL, commands=[dict(log="post.log", rc=1)]))
            (scratch / "0.rgb").write_bytes(b"partial")
            raise ValueError("GPU failed")

        with patch.object(pair.p, "CheckedQueue") as queue, patch.object(pair.p, "BLENDER", binary), \
                patch.object(pair.s, "OIDN", binary), patch.object(pair, "blender", side_effect=fail) as worker, \
                patch.object(pair.s, "Monitor", return_value=nullcontext()) as observer:
            queue.return_value.take.side_effect = take
            with self.assertRaisesRegex(ValueError, "GPU failed"):
                pair.capture(ctx, out, dict(out=str(scratch)), r)
            self.assertEqual(pair.s.stopped(out, Exception())["kind"], "gpu_failure")
            self.assertEqual(r["rgb_sha256"], pair.digest(out / "frame.rgb"))
            self.assertEqual(r["lease_sha256"], pair.digest(ticket / "lease.json"))
            self.assertEqual(worker.call_count, 1)
            observer.assert_called_once_with(out / (pair.LABEL + ".jsonl"), interval=.15)
            queue.return_value.take.assert_called_once_with(pair.LABEL)

    def test_no_launch_in_preflight(self):
        args = pair.options(["--batch", str(self.batch), "--side", "old", "--offline"])
        with patch.object(pair, "prepare", return_value=(None, {}, None)), patch.object(pair, "capture") as render:
            pair.run(args)
            render.assert_not_called()
            self.assertFalse(self.batch.exists())


if __name__ == "__main__":
    unittest.main()
