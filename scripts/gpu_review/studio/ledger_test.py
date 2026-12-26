"""Verify an untimed control cannot be replaced with an unproven or stale image."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import ledger


class CaptureTable(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(dir=Path.cwd())
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.capture = self.root / 'spring/capture'
        path = self.capture / 'round-1/cycles/frame.png'
        path.parent.mkdir(parents=True)
        path.write_bytes(b'original')
        self.control = dict(status='captured', png_sha256=hashlib.sha256(path.read_bytes()).hexdigest())
        self.record = dict(scene='spring', visual_audit=True, timing_valid=False, revision='a'*40,
                           status='stopped', control_origin=dict(revision='b'*40, summary_sha256='c'*64),
                           rounds=[dict(arms=dict(cycles=self.control))])
        self.summary = self.capture / 'summary.json'
        self.summary.write_text(json.dumps(self.record))

    def test_stopped_image_and_occupied_count(self):
        stale = self.capture / 'round-1/candidate/frame.png'
        stale.parent.mkdir()
        stale.write_bytes(b'stale')
        stops = [dict(i=i, load_class=c) for i,c in enumerate(
            ('被占用', '安静时超线', '被占用', '未能归因'))]
        with patch.object(ledger, 'audit', return_value=dict(slow=stops, stop=stops[-1])):
            result = ledger.scene(self.root, 'spring')
        self.assertFalse(result['candidate']['ok'])
        self.assertTrue(result['cycles']['ok'])
        self.assertEqual(result['pressure'], dict(total=4,busy=2,quiet=1,unknown=1,stop=stops[-1]))

    def test_ticket_expiry_never_blames_the_last_logged_command(self):
        self.summary.write_text(json.dumps(dict(self.record, stop=dict(kind="watchdog"))))
        event = dict(i=99, ms=15, label='order')
        with patch.object(ledger, 'audit', return_value=dict(
                ticket_s=564, stop="watchdog", recorded=[event])):
            result = ledger.scene(self.root, 'spring')
        self.assertIsNone(result["pressure"]["stop"])
        self.assertEqual(result["expiry"], dict(held=564,last=event))

    def test_reject_inconsistent_controls(self):
        for update in [dict(timing_valid=True),dict(scene='monster'),dict(control_origin={}),
                       dict(rounds=[dict(arms=dict(cycles=dict(self.control,png_sha256='0'*64)))])]:
            self.summary.write_text(json.dumps(dict(self.record,**update)))
            with self.assertRaises((KeyError,ValueError)):
                ledger.scene(self.root,'spring')

    def test_only_requested_five_and_consistent_revision(self):
        keyset = dict.fromkeys(ledger.PRIORITY,'work-aaaaaaaa')
        (self.root/'captures.json').write_text(json.dumps(keyset))
        with patch.object(ledger,'scene',return_value=dict(revision='bbbbbbbb')):
            with self.assertRaisesRegex(ValueError,'wrong candidate'):
                ledger.write(self.root)


if __name__ == '__main__':
    unittest.main()
