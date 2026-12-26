import hashlib
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from command_windows import audit, native_pressure, interval_seconds


class TestWindows(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory(dir=Path.cwd())
        self.addCleanup(tmp.cleanup)
        self.base = Path(tmp.name)
        ticket = self.base / "tickets/test-candidate"
        ticket.mkdir(parents=True)
        self.lease = ticket / "lease.json"
        self.log = ticket / "post.log"
        self.log.write_text(
            "NB_REVIEW_DEVICE rt=1 limit_ms=100 name=Test Device registry=42\n"
            "NB_REVIEW_STAGE i=10 label=instanced-blas-11 ms=125.000000\n"
            "NB_REVIEW_CLOCK pid=9 i=10 start=1.0 end=1.125 completed_ns=1125500000\n"
            "NB_REVIEW_LIMIT ms=125.000000 status=4\n")
        cmd = dict(pid=8, rc=1, log=self.log.name)
        self.lease.write_text(json.dumps(dict(ticket=ticket.name, valid=False, held=1, competitors=[],
            commands=[cmd], files={self.log.name: hashlib.sha256(self.log.read_bytes()).hexdigest()})))
        (self.base / "summary.json").write_text(json.dumps(dict(scene="scene", revision="test", status="stopped",
            stop=dict(ticket=ticket.name, sha256=hashlib.sha256(self.lease.read_bytes()).hexdigest()))))
        self.track = self.base / "test-candidate.jsonl"
        self.sample = dict(kind="sample", registry=42, utilization=92, begin=dict(uptime_ns=950000000),
                           end=dict(uptime_ns=1150000000),
                           clients=[dict(creator=name, pid=pid, lastSubmittedTime=stamp) for name,pid,stamp in (
                               ("Finder", 8, 1100000000), ("parent", 9, 1100000000), ("ffmpeg", 12, 1125000001),
                               ("Google Chrome Helper", 11, 1001000000), ("WindowServer", 3, 999999999))])
        self.track.write_text(json.dumps(self.sample))

    def test_only_observed_foreign_submissions(self):
        result = audit(self.base)
        self.assertEqual(result["stop"]["submissions_ms"], {"Chrome": [1.0]})
        self.assertEqual(result["stop"]["i"], 10)

    def test_rejects_changed_data(self):
        for path in (self.log, self.lease):
            original = path.read_bytes()
            path.write_bytes(original+b" ")
            with self.assertRaises(ValueError):
                audit(self.base)
            path.write_bytes(original)

    def test_device_and_clock_must_match(self):
        for change in (dict(registry=29), dict(end=dict(uptime_ns=1124999999))):
            self.track.write_text(json.dumps(dict(self.sample, **change)))
            with self.assertRaises(ValueError):
                audit(self.base)

    def test_completed_ticket_and_observer_cannot_change(self):
        summary = self.base / 'summary.json'
        proof = dict(sha256=hashlib.sha256(self.lease.read_bytes()).hexdigest(),
                     observations_sha256=hashlib.sha256(self.track.read_bytes()).hexdigest())
        meta = json.loads(summary.read_text())
        meta.pop('stop')
        summary.write_text(json.dumps(dict(meta,tickets={'test-candidate':proof})))
        self.assertEqual(audit(self.base)['observer_sha256'], proof['observations_sha256'])
        self.track.write_bytes(self.track.read_bytes() + b' ')
        with self.assertRaisesRegex(ValueError,'observations'):
            audit(self.base)
        self.lease.write_bytes(self.lease.read_bytes() + b' ')
        with self.assertRaisesRegex(ValueError,'successful lease'):
            audit(self.base)

    def test_native_pressure_only_classifies_a_closed_failure(self):
        ticket = dict(commands=[dict(rc=1,log="native.log")],events=[],valid=False)
        rows = [dict(i=i, ms=22., label='wf spp 8..9') for i in range(10,18)]
        log = ''.join(f'Metal command slow: 22.000000 ms, target 20 ms, streak {i+1}, yield {d} ms\n'
                      for i,d in enumerate([0,0,16,32,64,128,250]))
        log += ('GPU benchmark failed before CPU fallback (Metal still command 16: GPU is busy '
                '(8 consecutive slow Metal commands, last 22.000000 ms). '
                'Close other GPU-intensive apps and try again.)\n'
                'NB_REVIEW_COMMANDS count=17 peak_ms=22.000000 submitted=17\n')
        self.assertTrue(native_pressure(log, ticket, rows))
        for extra in ('device lost','CPU fallback','NB_REVIEW_LIMIT','retry','GPU error/recovery'):
            self.assertFalse(native_pressure(log+extra,ticket,rows))
        self.assertFalse(native_pressure(log,dict(ticket,events=['system']),rows))
        self.assertFalse(native_pressure(log.replace("submitted=17","submitted=18"),ticket,rows))
        self.assertFalse(native_pressure(log.replace("yield 16","yield 0"),ticket,rows))
        self.assertFalse(native_pressure(log,ticket,rows[1:]))

    def test_one_row_intervals_include_overlap_once(self):
        self.assertEqual(interval_seconds([(2,4),(6,10),(1,3),(1,2)]),7e-9)
        self.assertEqual(interval_seconds([]),0)
        self.log.write_text(self.log.read_text().replace("instanced-blas-11","instanced-order-f0-pass4-stage10-y343x1-segment0"))
        lease = json.loads(self.lease.read_text())
        lease['files'][self.log.name] = hashlib.sha256(self.log.read_bytes()).hexdigest()
        self.lease.write_text(json.dumps(lease))
        self.update_stop()
        self.assertEqual(audit(self.base)['one_row'], dict(count=1, seconds=.125, below_count=0, below_seconds=0))

    def update_stop(self):
        path = self.base / "summary.json"
        summary = json.loads(path.read_text())
        summary["stop"]["sha256"] = hashlib.sha256(self.lease.read_bytes()).hexdigest()
        path.write_text(json.dumps(summary))
