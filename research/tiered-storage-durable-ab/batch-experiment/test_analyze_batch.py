"""Tests for analyze-batch.py's provenance check, on a small synthetic results directory.

Usage: python3 -I test_analyze_batch.py
"""
import contextlib
import importlib.util
import io
import json
import os
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("analyze_batch", os.path.join(HERE, "analyze-batch.py"))
ab = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ab)

VALID_CONFIG = {
    "profile": "targeted", "io": "direct", "repeats": "5", "duration": "10", "warmup": "3", "max_gib": "64",
    "prealloc": "no", "fstype": "ext4", "force_busy": "no", "load_at_start": "0.10",
    "source_sha256": ab.WORK_SOURCE_SHA256, "block_warmup": "1", "quiesce_s": "60",
}


def run(contract, value, group, rep, aps):
    lat = {"p50": 1e6, "p95": 2e6, "p99": 3e6}
    return {
        "contract": contract, "value": value, "producers": 16, "depth": 128, "group": group,
        "offered_appends_per_s": "closed", "label": f"direct-{contract}-v{value}-g{group}-rep{rep}",
        "appends_per_s": aps, "truncated": False, "acks_before_durable": 0, "unfinished_at_end": 0,
        "not_durable_at_end": 0, "unsynced_bytes_max": 64 << 20, "bg_flush_mib": 64 if contract == "ab" else 0,
        "roots": 10, "flushes": 5, "io": "direct", "segment_pages_resident_fraction": 0.0,
        "batch_records": {"p50": group, "p99": group}, "records_per_write": group, "queued_mean": 2000,
        "ack_ns": lat, "durable_ns": lat, "syncs_per_s": 100, "payload_mb_per_s": aps * value / 1e6,
        "device_bytes_per_payload_byte": 1.02, "cpu_cores": 0.5, "maxrss": 102400, "overloaded": False,
        "warmup_s": 3, "duration_s": 10,
    }


def results_dir(root, config, group_sync_aps=400_000):
    os.makedirs(root)
    if config is not None:
        with open(os.path.join(root, "config.txt"), "w") as f:
            f.writelines(f"{k}={v}\n" for k, v in config.items())
    with open(os.path.join(root, "runs.jsonl"), "w") as f:
        for rep in range(1, 6):
            for value in ab.VALUES:
                for group in ab.CAPS:
                    f.write(json.dumps(run("ab", value, group, rep, 500_000)) + "\n")
                    f.write(json.dumps(run("bgroup", value, group, rep, group_sync_aps)) + "\n")
    return root


def analyse_output(*configs):
    with tempfile.TemporaryDirectory() as tmp:
        dirs = [results_dir(os.path.join(tmp, f"run{i}"), c, 400_000 + 50_000 * i) for i, c in enumerate(configs)]
        out = io.StringIO()
        argv = sys.argv
        sys.argv = ["analyze-batch.py"] + dirs
        try:
            with contextlib.redirect_stdout(out):
                ab.main()
        finally:
            sys.argv = argv
        return out.getvalue()


class Provenance(unittest.TestCase):
    def assert_blocked(self, out, reason):
        self.assertIn("no reading: provenance doesn't match this package", out)
        self.assertIn(reason, out.split("## Readings")[1])
        self.assertNotIn("A+B keeps a modest lead", out)
        self.assertIn("### Closed loop", out)

    def test_valid(self):
        self.assertEqual(ab.provenance_problems(VALID_CONFIG), [])
        out = analyse_output(VALID_CONFIG)
        self.assertIn("Provenance: matches this package", out)
        self.assertIn("| ext4 | 0.80 | A+B keeps a modest lead | 0.80 | A+B keeps a modest lead |", out)
        self.assertNotIn("blocked", out)

    def test_source_hash_mismatch(self):
        out = analyse_output(dict(VALID_CONFIG, source_sha256="0" * 64))
        self.assert_blocked(out, "source_sha256 is " + "0" * 64)

    def test_wrong_settings(self):
        out = analyse_output(dict(VALID_CONFIG, duration="2", repeats="3"))
        self.assert_blocked(out, "duration=2, expected 10")
        self.assertIn("repeats=3, expected 5", out)

    def test_missing_key(self):
        config = dict(VALID_CONFIG)
        del config["source_sha256"]
        self.assert_blocked(analyse_output(config), "source_sha256 is None")

    def test_missing_config(self):
        self.assert_blocked(analyse_output(None), "source_sha256 is None")

    def test_force_busy(self):
        out = analyse_output(dict(VALID_CONFIG, force_busy="yes", load_at_start="3.04"))
        self.assert_blocked(out, "force_busy=yes (load at start 3.04), expected no")

    def test_blocked_filesystem_not_compared(self):
        xfs = dict(VALID_CONFIG, fstype="xfs")
        self.assertIn("different bands", analyse_output(VALID_CONFIG, xfs))
        out = analyse_output(VALID_CONFIG, dict(xfs, force_busy="yes"))
        self.assertIn("| ext4 | 0.80 | A+B keeps a modest lead |", out)
        self.assertIn("xfs blocked: force_busy=yes", out)
        self.assertNotIn("different bands", out)


if __name__ == "__main__":
    unittest.main()
