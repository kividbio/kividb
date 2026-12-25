"""Tests for analyze-followup.py on synthetic results directories, and on real benchmark output.

Usage: python3 -I -B test_analyze_followup.py
"""
import contextlib
import importlib.util
import io
import json
import os
import shutil
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("analyze_followup", os.path.join(HERE, "analyze-followup.py"))
af = importlib.util.module_from_spec(spec)
spec.loader.exec_module(af)

REUSE = next(h for h, p in af.SOURCE_SHA256.items() if p == "reuse")
ADAPTIVE = next(h for h, p in af.SOURCE_SHA256.items() if p == "adaptive")
COMMAND = "/x/work/reuse/linux-bench/run.sh --profile targeted --io direct --repeats 5 --max-gib 64 --target /mnt/nvme0/t"
BINARY = "b" * 64
CELLS = [(v, p, d) for v in (1024, 4096) for p, d in ((16, 1), (64, 1), (16, 8))]
RATE = {"bgroup": 300_000, "bpipe": 450_000, "badapt": 440_000, "ab": 500_000}
DEVICE = "time=x\nkernel=6.8.0\ndevice=nvme0n1\nmodel=Disk A\nfirmware=1.0\nqueue_write_cache=write back\nqueue_fua=1\n\n## findmnt\n"
ROOT_RECORD = "device=nvme0n1\nnvme_mn=Disk A\nnvme_fr=1.0\nnvme_vwc=0x1\nnvme_vwc_feature=0x00000001\n"


def run(contract, value, p, d, rep, sched="", rates=RATE, **over):
    lat = {"n": 1000, "p50": 1e5, "p95": 2e5, "p99": 3e5, "p999": 4e5, "max": 5e5}
    bg = 64 if contract == "ab" else 0
    r = {
        "contract": contract, "value": value, "producers": p, "depth": d, "group": 64, "root_ms": 1000, "bg_flush_mib": bg,
        "bg_flush_ms": 0, "queue": p * d, "duration_s": 10, "offered_appends_per_s": "closed",
        "label": f"direct-{contract}-v{value}-p{p}-d{sched or d}-g64-r1000-f{bg}-t0-q0-o0-arecycle-rep{rep}",
        "appends_per_s": rates[contract], "appends": rates[contract] * 10, "syncs": 100_000, "truncated": False,
        "unfinished_at_end": 0, "failure": "", "io": "direct", "segment_pages_resident_fraction": 0.0,
        "not_durable_at_end": 0, "unsynced_bytes_max": 64 << 20, "roots": 10, "flushes": 5,
        "acks_before_durable": None if contract == "ab" else 0, "acks_checked_batches": 0 if contract == "ab" else 5000,
        "recycle_misses": 0, "prealloc": False, "recycle": True, "grow": False, "ack_ns": lat, "durable_ns": lat,
        "device_bytes_per_payload_byte": 1.1, "cpu_us_per_append": 3.0, "syncs_per_s": 10_000, "sync_ns": lat,
        "records_per_write": 16.0, "queued_max": p * d, "sync_calls_in_window": 100_020, "device_write_ios_in_window": 120_000,
        "device_flushes_in_window": 90_000, "device_flush_ms_in_window": 9_000,
    }
    if sched:
        r["depth_schedule"] = sched
    if contract == "badapt":
        r.update(adaptive_plain_batches=600, adaptive_pipelined_batches=400, adaptive_switches=50, adaptive_wait_ns=lat)
    r.update(over)
    return r


def rows(profile):
    out = [(c, v, p, d, "") for v, p, d in CELLS for c in ("bgroup", "bpipe", "ab")]
    if profile == "adaptive":
        out += [("badapt", v, p, d, "") for v, p, d in CELLS]
        out += [(c, 1024, 16, 8, "1:8") for c in ("bgroup", "bpipe", "badapt", "ab")]
    return out


def runs_for(profile="reuse", rates=RATE, reps=range(1, 6)):
    return [run(c, v, p, d, rep, s, rates) for rep in reps for c, v, p, d, s in rows(profile)]


def make(root, profile="reuse", runs=None, device=DEVICE, root_record=None, provenance=True, name="host-20270101T000000Z",
         rates=RATE, **cfg_over):
    d = os.path.join(root, name)
    os.makedirs(d)
    src = REUSE if profile == "reuse" else ADAPTIVE
    cfg = dict(af.ap.EXPECTED, fstype="ext4", device="nvme0n1", source_sha256=src, bench_binary_sha256=BINARY, command=COMMAND)
    cfg.update(cfg_over)
    with open(os.path.join(d, "config.txt"), "w") as f:
        f.write("".join(f"{k}={v}\n" for k, v in cfg.items()))
    with open(os.path.join(d, "runs.jsonl"), "w") as f:
        f.write("".join(json.dumps(r) + "\n" for r in (runs_for(profile, rates) if runs is None else runs)))
    if provenance:
        with open(d + ".provenance", "w") as f:
            f.write(f"source_sha256={src}\nbench_binary_sha256={BINARY}\nbuilt_from_scratch=yes\n")
    if device is not None:
        with open(d + ".device-before.txt", "w") as f:
            f.write(device)
    if root_record is not None:
        with open(d + ".device-root.txt", "w") as f:
            f.write(root_record)
    return d


def analyse(*dirs):
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        for d in dirs:
            af.analyse(d)
    return out.getvalue()


def main_output(*dirs):
    out = io.StringIO()
    old = af.sys.argv
    af.sys.argv = ["analyze-followup.py", *dirs]
    try:
        with contextlib.redirect_stdout(out):
            af.main()
    finally:
        af.sys.argv = old
    return out.getvalue()


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp()

    def tearDown(self):
        shutil.rmtree(self.tmp)

    def sub(self):
        return tempfile.mkdtemp(dir=self.tmp)


class Matrix(Base):
    def test_the_exact_profile_passes(self):
        self.assertIn("Provenance: matches this package", analyse(make(self.tmp)))

    def test_a_missing_run_gives_no_reading(self):
        out = main_output(make(self.tmp, runs=runs_for()[1:]))
        self.assertIn("1 runs of the profile missing", out)
        self.assertIn("no reading", out)

    def test_an_unexpected_run_gives_no_reading(self):
        out = main_output(make(self.tmp, runs=runs_for() + [run("bpipe", 1024, 16, 999, 1)]))
        self.assertIn("1 runs not in the profile, such as bpipe 1024 B 16x999", out)
        self.assertIn("no reading", out)

    def test_a_substituted_configuration_gives_no_reading_though_the_counts_match(self):
        runs = runs_for()
        i = next(i for i, r in enumerate(runs) if r["depth"] == 8 and r["contract"] == "bpipe")
        runs[i] = dict(runs[i], depth=999, queue=16 * 999)
        out = main_output(make(self.tmp, runs=runs))
        self.assertIn("1 runs of the profile missing, such as bpipe 1024 B 16x8", out)
        self.assertIn("1 runs not in the profile, such as bpipe 1024 B 16x999", out)
        self.assertIn("no reading", out)

    def test_a_duplicated_run_gives_no_reading(self):
        runs = runs_for()
        runs[1] = dict(runs[0])
        out = main_output(make(self.tmp, runs=runs))
        self.assertIn("1 configurations run more than once", out)
        self.assertIn("1 runs of the profile missing", out)

    def test_a_changed_profile_file_gives_no_reading(self):
        old = af.PROFILE_SHA256["reuse"]
        af.PROFILE_SHA256["reuse"] = "0" * 64
        try:
            self.assertIn("reuse.tsv differs from the profile its source hash was built from", analyse(make(self.tmp)))
        finally:
            af.PROFILE_SHA256["reuse"] = old

    def test_real_benchmark_output_maps_onto_profile_rows(self):
        # Records from the final binaries (validation/), run with known settings: their keys must equal the rows'.
        seen = 0
        for name, contracts in (("functional-reuse.jsonl", None), ("functional-adaptive.jsonl", ("badapt",))):
            for line in open(os.path.join(HERE, "validation", name)):
                r = json.loads(line)
                if "contract" not in r or r["label"].split("-", 1)[1].startswith(("neg-", "bound", "extend")):
                    continue
                depth = r.get("depth_schedule") or str(r["depth"])
                bg = "8" if r["contract"] == "ab" else "0"
                row = [r["contract"], str(r["value"]), str(r["producers"]), depth, "64", "1000", bg, "0", "0", "recycle", "0"]
                self.assertEqual(af.run_key(r), af.row_key(row), r["label"])
                seen += 1
        self.assertEqual(seen, 36 + 14)


class Attempts(Base):
    def test_two_attempts_with_opposite_conclusions_are_both_kept_and_decide_nothing(self):
        flipped = dict(RATE, bgroup=600_000)
        dirs = [make(self.sub(), name="host-20270101T000000Z", fstype=fs) for fs in ("ext4", "xfs")]
        dirs.append(make(self.sub(), name="host-20270102T000000Z", rates=flipped))
        out = main_output(*dirs)
        self.assertIn("host-20270101T000000Z | ext4, host:nvme0n1 (Disk A, firmware 1.0), host-20270102T000000Z", out)
        self.assertIn("attempts disagree on bpipe/bgroup", out)
        self.assertIn("Overall: no recommendation", out)

    def test_a_missing_cell_decides_nothing(self):
        runs = [r for r in runs_for() if not (r["contract"] == "bpipe" and r["depth"] == 8 and r["value"] == 4096 and r["label"].endswith(("rep1", "rep2", "rep3")))]
        runs += [run("bpipe", 4096, 16, 8, rep, acks_before_durable=7) for rep in (1, 2, 3)]
        out = main_output(make(self.sub(), runs=runs), make(self.sub(), fstype="xfs"))
        self.assertIn("no recommendation: ext4, no bpipe/bgroup verdict for 4 KiB, 16x8", out)

    def test_a_missing_filesystem_decides_nothing(self):
        out = main_output(make(self.tmp))
        self.assertIn("no recommendation: no valid xfs results", out)
        self.assertIn("Overall: no recommendation", out)

    def test_complete_consistent_results_choose_a_method(self):
        out = main_output(make(self.sub()), make(self.sub(), fstype="xfs"))
        self.assertIn("**host:nvme0n1 (Disk A, firmware 1.0):** bpipe (rule 2: bpipe is never below bgroup in every pair).", out)
        self.assertIn("Overall: bpipe", out)

    def test_devices_with_the_same_cache_class_are_kept_apart(self):
        other = DEVICE.replace("model=Disk A", "model=Disk B")
        flipped = dict(RATE, bgroup=600_000)
        dirs = [make(self.sub(), fstype=fs) for fs in ("ext4", "xfs")]
        dirs += [make(self.sub(), device=other, rates=flipped, fstype=fs) for fs in ("ext4", "xfs")]
        out = main_output(*dirs)
        self.assertIn("**host:nvme0n1 (Disk A, firmware 1.0):** bpipe (", out)
        self.assertIn("**host:nvme0n1 (Disk B, firmware 1.0):** bgroup (", out)
        self.assertIn("Overall: the choice differs by device", out)

    def split_rates(self, profile):
        """bpipe above bgroup at 16x8, below elsewhere."""
        runs = []
        for r in runs_for(profile):
            if r["contract"] == "bgroup":
                r["appends_per_s"] = 400_000 if r["depth"] == 8 and not r.get("depth_schedule") else 500_000
            runs.append(r)
        return runs

    def test_split_fixed_methods_without_adaptive_fall_back_to_the_better_worst_cell(self):
        out = main_output(make(self.sub(), runs=self.split_rates("reuse")), make(self.sub(), runs=self.split_rates("reuse"), fstype="xfs"))
        # bpipe's worst cell is 0.90 of bgroup; bgroup's is 1 / 1.125 = 0.89 of bpipe.
        self.assertIn(":** bpipe (rule 3: the fixed methods split and adaptive group sync was not run (reuse profile only), so the method whose worst cell is better).", out)

    def test_split_fixed_methods_adopt_adaptive_when_every_condition_holds(self):
        runs = self.split_rates("adaptive")
        for r in runs:
            if r["contract"] == "badapt":
                r["appends_per_s"] = 520_000
        out = main_output(make(self.sub(), "adaptive", runs=runs), make(self.sub(), "adaptive", runs=runs, fstype="xfs"))
        self.assertIn(":** badapt (rule 3", out)

    def test_adaptive_is_not_adopted_after_an_event_checker_failure(self):
        runs = self.split_rates("adaptive")
        for r in runs:
            if r["contract"] == "badapt":
                r["appends_per_s"] = 520_000
        bad = [dict(r) for r in runs]
        bad[next(i for i, r in enumerate(bad) if r["contract"] == "badapt" and r["depth"] == 1)]["acks_before_durable"] = 2
        out = main_output(make(self.sub(), "adaptive", runs=bad), make(self.sub(), "adaptive", runs=runs, fstype="xfs"))
        self.assertIn("had a run that failed the event checker", out)
        self.assertNotIn(":** badapt (", out)


class Device(Base):
    def test_four_facts_are_reported_apart(self):
        out = analyse(make(self.tmp, root_record=ROOT_RECORD))
        self.assertIn("block layer (`queue/write_cache`): `write back`", out)
        self.assertIn("NVMe volatile write cache (`vwc` bit 0): present", out)
        self.assertIn("its current state (feature 0x06): enabled", out)
        self.assertIn("device flush requests counted: 9,000 a second", out)
        self.assertIn("together: consistent", out)

    def test_without_a_root_record_the_nvme_cache_is_unverified(self):
        out = analyse(make(self.tmp))
        self.assertIn("NVMe volatile write cache (`vwc` bit 0): unverified (no root record)", out)
        self.assertIn("together: unverified", out)

    def test_write_through_with_counted_flushes_is_contradictory(self):
        out = analyse(make(self.tmp, device=DEVICE.replace("write back", "write through"), root_record=ROOT_RECORD))
        self.assertIn("the block layer reports write through, yet flush requests were counted", out)
        self.assertIn("the drive reports an enabled volatile write cache, but the block layer sends it no flushes", out)

    def test_write_through_alone_is_not_called_a_drive_without_a_cache(self):
        runs = [run(c, v, p, d, rep, s, device_flushes_in_window=0) for rep in range(1, 6) for c, v, p, d, s in rows("reuse")]
        out = analyse(make(self.tmp, runs=runs, device=DEVICE.replace("write back", "write through")))
        self.assertIn("`write through`: the kernel sends no flush or FUA requests", out)
        self.assertIn("NVMe volatile write cache (`vwc` bit 0): unverified (no root record)", out)
        self.assertNotIn("no volatile write cache", out)

    def test_a_root_record_for_another_device_is_ignored(self):
        out = analyse(make(self.tmp, root_record=ROOT_RECORD.replace("device=nvme0n1", "device=nvme1n1")))
        self.assertIn("the root record names nvme1n1, not nvme0n1: ignored", out)

    def test_a_missing_or_mismatched_device_record_gives_no_reading(self):
        self.assertIn("no .device-before.txt record", main_output(make(self.sub(), device=None)))
        self.assertIn("no write-cache state", main_output(make(self.sub(), device="device=nvme0n1\nqueue_write_cache=n/a\n")))
        out = main_output(make(self.sub(), device=DEVICE.replace("device=nvme0n1", "device=nvme1n1")))
        self.assertIn("the device record names nvme1n1, but the runs read the counters of nvme0n1", out)


class Tables(Base):
    def test_flushes_per_sync_call_and_flush_time_are_reported(self):
        self.assertIn("| 0.90 | 0.100 |", analyse(make(self.tmp)))

    def test_kernels_without_flush_counters_show_na_not_zero(self):
        runs = [run(c, v, p, d, rep, s, device_flushes_in_window=None, device_flush_ms_in_window=None)
                for rep in range(1, 6) for c, v, p, d, s in rows("reuse")]
        out = analyse(make(self.tmp, runs=runs))
        self.assertIn("| n/a | n/a |", out)
        self.assertIn("device flush requests counted: not reported", out)

    def test_another_source_hash_settings_option_or_build_record_give_no_reading(self):
        for over in ({"source_sha256": "c" * 64}, {"duration": "2"}, {"command": COMMAND + " --force-busy"}):
            with self.subTest(over=over):
                self.assertIn("no reading", main_output(make(self.sub(), **over)))
        self.assertIn("no matching .provenance record", main_output(make(self.sub(), provenance=False)))

    def test_invalid_runs_are_excluded_from_the_pairs(self):
        runs = [run(c, v, p, d, rep, s, **({"acks_before_durable": 3} if c == "bpipe" and rep <= 3 else {}))
                for rep in range(1, 6) for c, v, p, d, s in rows("reuse")]
        out = main_output(make(self.tmp, runs=runs))
        self.assertIn("acknowledgements not covered by a sync: 3", out)
        self.assertIn("too few pairs", out)

    def test_reuse_misses_make_a_run_invalid(self):
        runs = [run(c, v, p, d, rep, s, **({"recycle_misses": 1} if c == "bgroup" and rep == 1 else {}))
                for rep in range(1, 6) for c, v, p, d, s in rows("reuse")]
        self.assertIn("segments not reused", analyse(make(self.tmp, runs=runs)))

    def test_the_verdict_needs_every_pair_on_one_side(self):
        self.assertEqual(af.verdict({"median": 1.2, "min": 1.01, "max": 1.3, "n": 5}), "higher in every pair")
        self.assertEqual(af.verdict({"median": 0.9, "min": 0.8, "max": 0.99, "n": 5}), "lower in every pair")
        self.assertEqual(af.verdict({"median": 1.1, "min": 0.98, "max": 1.3, "n": 5}), "no clear difference")
        self.assertEqual(af.verdict(None), "too few pairs")

    def test_adaptive_profile_pairs_against_the_faster_fixed_method_and_keeps_changing_load_apart(self):
        out = main_output(make(self.tmp, profile="adaptive"))
        self.assertIn("Provenance: matches this package", out)
        self.assertIn("badapt / best = 0.98 (0.98-0.98, 5 of 5), lower in every pair", out)
        self.assertIn("16x(1/8 changing)", out)
        self.assertIn("### Adaptive group sync", out)

    def test_a_changed_published_analysis_is_refused(self):
        copy = os.path.join(self.tmp, "analyze-pipeline.py")
        shutil.copy(af.PUBLISHED, copy)
        with open(copy, "a") as f:
            f.write("\n# changed\n")
        old = af.PUBLISHED
        af.PUBLISHED = copy
        try:
            with self.assertRaises(SystemExit):
                af.published()
        finally:
            af.PUBLISHED = old


if __name__ == "__main__":
    unittest.main()
