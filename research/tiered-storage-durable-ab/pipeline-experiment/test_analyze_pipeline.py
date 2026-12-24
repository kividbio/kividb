"""Tests for analyze-pipeline.py on a synthetic matrix results directory.

Usage: python3 -I -B test_analyze_pipeline.py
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
spec = importlib.util.spec_from_file_location("analyze_pipeline", os.path.join(HERE, "analyze-pipeline.py"))
ap = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ap)

MATRIX = next(h for h, p in ap.SOURCE_SHA256.items() if p == "matrix")
COMMAND = "/x/work/matrix/linux-bench/run.sh --profile targeted --io direct --repeats 5 --max-gib 64 --target /mnt/nvme0/t"
BINARY = "b" * 64
VALID = dict(ap.EXPECTED, fstype="ext4", source_sha256=MATRIX, bench_binary_sha256=BINARY, load_at_start="0.10", command=COMMAND)
BUILT = {"source_sha256": MATRIX, "bench_binary_sha256": BINARY, "built_from_scratch": "yes"}
RATE = {"bgroup": 300_000, "bpipe": 450_000, "ab": 500_000}


def run(contract, value, p, d, rep, **over):
    lat = {"p50": 1e5, "p95": 2e5, "p99": 3e5}
    r = {
        "contract": contract, "value": value, "producers": p, "depth": d, "group": 64,
        "offered_appends_per_s": "closed", "label": f"direct-{contract}-v{value}-p{p}-d{d}-rep{rep}",
        "appends_per_s": RATE[contract], "appends": RATE[contract] * 10, "syncs": 100_000, "truncated": False,
        "unfinished_at_end": 0, "failure": "", "io": "direct", "segment_pages_resident_fraction": 0.0,
        "not_durable_at_end": 0, "unsynced_bytes_max": 64 << 20, "bg_flush_mib": 64 if contract == "ab" else 0,
        "roots": 10, "flushes": 5, "acks_before_durable": None if contract == "ab" else 0,
        "acks_checked_batches": 0 if contract == "ab" else 5000, "recycle_misses": 0, "prealloc": False,
        "recycle": False, "grow": False, "ack_ns": lat, "durable_ns": lat, "device_bytes_per_payload_byte": 1.1,
    }
    r.update(over)
    return r


def results_dir(root, config, broken=None, repeats=5, first_line=None, built=BUILT):
    os.makedirs(root)
    if built is not None:
        with open(root + ".provenance", "w") as f:
            f.writelines(f"{k}={v}\n" for k, v in built.items())
    if config is not None:
        with open(os.path.join(root, "config.txt"), "w") as f:
            if first_line:
                f.write(first_line + "\n")
            f.writelines(f"{k}={v}\n" for k, v in config.items())
    with open(os.path.join(root, "runs.jsonl"), "w") as f:
        for rep in range(1, repeats + 1):
            for value in (1024, 4096):
                for p, d in ((16, 1), (64, 1), (16, 8)):
                    for contract in ("bgroup", "bpipe", "ab"):
                        over = broken(contract, rep) if broken else {}
                        f.write(json.dumps(run(contract, value, p, d, rep, **over)) + "\n")
    return root


def output(config, **kw):
    with tempfile.TemporaryDirectory() as tmp:
        d = results_dir(os.path.join(tmp, "run"), config, **kw)
        out = io.StringIO()
        argv, sys.argv = sys.argv, ["analyze-pipeline.py", d]
        try:
            with contextlib.redirect_stdout(out):
                ap.main()
        finally:
            sys.argv = argv
        return out.getvalue()


class Analyzer(unittest.TestCase):
    def test_valid_matrix(self):
        out = output(VALID)
        self.assertIn("Provenance: matches this package", out)
        self.assertEqual(out.count("pipelined group sync / A+B = 0.90 (0.90-0.90, 5 of 5)"), 6)
        self.assertIn("| 1 KiB, 16x8, cap 64, no, closed | 0.90 (0.90-0.90, 5 of 5) | 0.60 (0.60-0.60, 5 of 5) | 1.50 (1.50-1.50, 5 of 5) |", out)

    def test_hash_mismatch_blocks_readings(self):
        out = output(dict(VALID, source_sha256="0" * 64))
        self.assertIn("no reading.", out)
        self.assertNotIn("pipelined group sync /", out)
        self.assertIn("### Per cell and contract", out)

    def test_settings_and_missing_config_block_readings(self):
        self.assertIn("repeats=3, expected 5", output(dict(VALID, repeats="3")))
        self.assertIn("force_busy=yes, expected no", output(dict(VALID, force_busy="yes")))
        self.assertIn("source_sha256 is None", output(None))

    def test_incomplete_directory_blocks_readings(self):
        out = output(VALID, repeats=4)
        self.assertIn("72 runs (72 distinct), expected 90: incomplete", out)
        self.assertNotIn("pipelined group sync /", out)

    def test_filesystem_options_and_repeated_keys_block_readings(self):
        self.assertIn("fstype=btrfs, expected ext4 or xfs", output(dict(VALID, fstype="btrfs")))
        self.assertIn("extra options: --allow-root-fs", output(dict(VALID, command=COMMAND + " --allow-root-fs")))
        out = output(VALID, first_line=f"target=/mnt/x source_sha256={MATRIX}")
        self.assertIn("config.txt records source_sha256 more than once", out)
        self.assertNotIn("pipelined group sync /", out)

    def test_missing_or_stale_build_record_blocks_readings(self):
        for built in (None, dict(BUILT, bench_binary_sha256="c" * 64), dict(BUILT, built_from_scratch="no")):
            out = output(VALID, built=built)
            self.assertIn("no matching .provenance record", out)
            self.assertNotIn("pipelined group sync /", out)

    def test_uncovered_acks_exclude_the_run(self):
        out = output(VALID, broken=lambda c, rep: {"acks_before_durable": 7} if c == "bpipe" else {})
        self.assertIn("acknowledgements not covered by a sync: 7", out)
        self.assertIn("6 of 6 cells have fewer than 3 valid pairs", out)

    def test_ab_flush_behind_excludes_the_run(self):
        out = output(VALID, broken=lambda c, rep: {"unsynced_bytes_max": 1 << 30} if c == "ab" and rep <= 3 else {})
        self.assertIn("A+B flush fell behind", out)
        self.assertIn("6 of 6 cells have fewer than 3 valid pairs", out)

    def test_unmeasured_residency_is_not_direct_io(self):
        out = output(VALID, broken=lambda c, rep: {"segment_pages_resident_fraction": None} if c == "bgroup" else {})
        self.assertIn("not direct I/O", out)
        self.assertIn("Invalid runs: 30 of 90", out)


if __name__ == "__main__":
    unittest.main()
