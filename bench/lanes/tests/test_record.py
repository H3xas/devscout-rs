import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from lanes import record


def sample(**over):
    r = record.build(
        lane="G1-index-3", ticket="G1", arm="index", run=3, base="a" * 40, state="completed",
        stop_reason="end_turn",
        attempts=[{"n": 1, "started_at": "2026-09-28T10:00:00Z", "ended_at": "2026-09-28T10:30:00Z",
                   "outcome": "completed", "detail": ""}],
        init={"model": "m", "tools": ["Read"], "mcp_servers": [], "cli_version": "1", "permission_mode": "dontAsk"},
        summary={"turns": [{"id": "x", "input": 1, "cache_read": 2, "cache_creation": 3, "context": 6, "output": 4}],
                 "context_total": 6, "output_total": 4, "tool_uses": {"Read": 1}},
        index_build_ms=12.5, touched_files=["src/A.cs"], hunks={"src/A.cs": [[3, 1]]},
        diff_sha256="d" * 64, stream_sha256="e" * 64, outside_paths=0)
    r.update(over)
    return r


class RecordTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def test_build_is_valid(self):
        r = sample()
        self.assertEqual(record.validate(r), [])
        self.assertEqual(r["schema"], "lane-record/1")
        self.assertEqual(r["turns"], 1)
        self.assertEqual(r["started_at"], "2026-09-28T10:00:00Z")

    def test_missing_field_and_bad_state_rejected(self):
        r = sample()
        del r["usage"]
        self.assertTrue(any("usage" in p for p in record.validate(r)))
        self.assertTrue(record.validate(sample(state="weird")))

    def test_absolute_path_rejected(self):
        self.assertTrue(any("absolute" in p for p in record.validate(sample(touched_files=["/Users/x/A.cs"]))))

    def test_void_record_needs_answer(self):
        r = sample(arm="void", lane="G1-void", run=0)
        self.assertTrue(any("void_answer" in p for p in record.validate(r)))
        r["void_answer"] = ["src/A.cs"]
        self.assertEqual(record.validate(r), [])

    def test_atomic_write_and_load(self):
        record.write(self.dir, sample())
        loaded = record.load_round(self.dir)
        self.assertEqual(list(loaded), ["G1-index-3"])
        self.assertEqual(record.classify(loaded.get("G1-index-3")), "completed")
        self.assertEqual(record.classify(None), "missing")

    def test_crash_between_temp_write_and_replace_leaves_no_record(self):
        with mock.patch("lanes.record.os.replace", side_effect=OSError("disk full")):
            with self.assertRaises(OSError):
                record.write(self.dir, sample())
        self.assertEqual(record.load_round(self.dir), {})
        self.assertEqual([p.name for p in self.dir.iterdir() if not p.name.startswith(".")], [])

    def test_crash_keeps_previous_record_intact(self):
        record.write(self.dir, sample(state="stopped", stop_reason="cap:turns"))
        with mock.patch("lanes.record.os.replace", side_effect=OSError("disk full")):
            with self.assertRaises(OSError):
                record.write(self.dir, sample())
        self.assertEqual(record.load_round(self.dir)["G1-index-3"]["state"], "stopped")

    def test_invalid_record_is_never_written(self):
        with self.assertRaises(ValueError):
            record.write(self.dir, sample(state="weird"))
        self.assertFalse(any(self.dir.iterdir()))

    def test_unreadable_record_is_reported_not_skipped(self):
        (self.dir / "G1-none-1.json").write_text("{broken")
        with self.assertRaises(ValueError):
            record.load_round(self.dir)

    def test_record_bytes_are_deterministic(self):
        record.write(self.dir, sample())
        a = (self.dir / "G1-index-3.json").read_bytes()
        record.write(self.dir, sample())
        self.assertEqual(a, (self.dir / "G1-index-3.json").read_bytes())
        self.assertEqual(json.loads(a)["lane"], "G1-index-3")


if __name__ == "__main__":
    unittest.main()
