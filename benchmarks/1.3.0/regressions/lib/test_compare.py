#!/usr/bin/env python3
"""Self-test of compare.py's host-speed logic; runs anywhere: python lib/test_compare.py

Synthetic baseline: suite s/c with three speed metrics that 1.2.2 also measures
(a rate and two times), a rate 1.2.2 lacks (new_rate), and a memory metric.
A host that is `speed` times as fast makes rates x speed and times / speed.
"""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import compare  # noqa: E402

REL = [{"kind": "rel", "pct": 10}]
SPEC = [  # metric, unit, better, v1.2.2, candidate
    ("qps", "q/s", "higher", 1000.0, 1500.0),
    ("t1_ms", "ms", "lower", 10.0, 8.0),
    ("t2_s", "s", "lower", 100.0, 40.0),
    ("new_rate", "req/s", "higher", None, 500.0),
    ("mem_mib", "MiB", "lower", 100.0, 90.0),
]


def baseline():
    ms = {}
    for name, unit, better, v, c in SPEC:
        ms["s/c/" + name] = {"suite": "s", "config": "c", "metric": name, "unit": unit, "better": better,
                             "recorded": {"v1_2_2": v, "candidate": c, "redis": None, "vm": "X"}, "gate": REL}
    return {"metrics": ms}


def run(speed, cand_factor=None, mem=None):
    """Results of a host `speed` times as fast; cand_factor[name] multiplies a
    candidate's value on top (a real change)."""
    cand_factor = cand_factor or {}
    res = {}
    for name, unit, better, v, c in SPEC:
        k = 1.0 if unit == "MiB" else speed if better == "higher" else 1.0 / speed
        vals = {"candidate": c * k * cand_factor.get(name, 1.0)}
        if v is not None:
            vals["v1_2_2"] = v * k
        if name == "mem_mib" and mem is not None:
            vals["candidate"] = mem
        res["s/c/" + name] = {"suite": "s", "config": "c", "metric": name, "unit": unit, "better": better,
                              "gate": REL, "values": vals, "samples": {}}
    return res


def verdict(results):
    rows, _, hf = compare.evaluate(results, baseline())
    return {r["metric"]: r["status"] for r in rows}, hf


class HostSpeed(unittest.TestCase):
    def test_same_host_passes(self):
        st, hf = verdict(run(1.0))
        self.assertTrue(all(s == "pass" for s in st.values()), st)
        self.assertAlmostEqual(hf["global"], 1.0)

    def test_uniformly_slower_host_passes(self):
        st, hf = verdict(run(0.6))
        self.assertTrue(all(s == "pass" for s in st.values()), st)
        self.assertAlmostEqual(hf["global"], 0.6)
        self.assertEqual(compare.host_warnings(hf)[0][:5], "WARN:")

    def test_faster_host_cannot_hide_a_regression(self):
        st, _ = verdict(run(1.5, {"qps": 0.6}))  # candidate 40 % down on a host 1.5x as fast
        self.assertEqual(st["qps"], "FAIL")

    def test_slower_host_and_candidate_lost_30_percent(self):
        st, _ = verdict(run(0.6, {"qps": 0.7}))
        self.assertEqual(st["qps"], "FAIL")
        self.assertEqual(st["t1_ms"], "pass")
        st, _ = verdict(run(0.6, {"t1_ms": 1.3}))
        self.assertEqual(st["t1_ms"], "FAIL")

    def test_metric_without_v122_uses_the_host_factor(self):
        st, _ = verdict(run(0.6))
        self.assertEqual(st["new_rate"], "pass")  # absolute 500 * 0.6 would fail the recorded value
        st, _ = verdict(run(0.6, {"new_rate": 0.7}))
        self.assertEqual(st["new_rate"], "FAIL")
        # without the factor the unscaled recorded 500 would have been the limit
        rows, _, _ = compare.evaluate(run(0.6), baseline())
        row = [r for r in rows if r["metric"] == "new_rate"][0]
        self.assertEqual(row["host"]["mode"], "group")

    def test_memory_is_never_scaled(self):
        st, _ = verdict(run(0.6, mem=105.0))  # 90 recorded, 10 % -> 99: must fail on a slow host
        self.assertEqual(st["mem_mib"], "FAIL")
        st, _ = verdict(run(1.6, mem=105.0))
        self.assertEqual(st["mem_mib"], "FAIL")
        rows, _, _ = compare.evaluate(run(0.6), baseline())
        self.assertIsNone([r for r in rows if r["metric"] == "mem_mib"][0]["host"])

    def test_global_fallback_when_suite_has_no_v122_speed_metric(self):
        b = baseline()
        res = run(0.6)
        for name in ("qps", "t1_ms", "t2_s"):
            b["metrics"]["s/c/" + name]["recorded"]["v1_2_2"] = None
        for name in ("new_rate",):
            pass
        # another suite supplies the global factor
        for i in range(3):
            k = "o/c/t%d_ms" % i
            b["metrics"][k] = {"suite": "o", "config": "c", "metric": "t%d_ms" % i, "unit": "ms",
                               "better": "lower", "recorded": {"v1_2_2": 10.0, "candidate": 5.0}, "gate": REL}
            res[k] = {"suite": "o", "config": "c", "metric": "t%d_ms" % i, "unit": "ms", "better": "lower",
                      "gate": REL, "values": {"v1_2_2": 10 / 0.6, "candidate": 5 / 0.6}, "samples": {}}
        rows, _, hf = compare.evaluate(res, b)
        row = [r for r in rows if r["metric"] == "qps"][0]
        self.assertEqual(row["host"]["mode"], "global")
        self.assertEqual(row["status"], "pass")
        self.assertAlmostEqual(hf["global"], 0.6)

    def test_bound_gates_stay_absolute(self):
        m = {"suite": "s", "config": "c", "metric": "p_ms", "unit": "ms", "better": "lower",
             "values": {"candidate": 25.0}}
        self.assertEqual(compare.check_gate({"kind": "bound", "max": 20}, m, {})[0], "FAIL")

    def test_speed_override_and_units(self):
        self.assertTrue(compare.is_speed_metric("ms"))
        self.assertTrue(compare.is_speed_metric("VADD/s"))
        self.assertFalse(compare.is_speed_metric("B"))
        self.assertFalse(compare.is_speed_metric("ratio"))
        self.assertFalse(compare.is_speed_metric("ms", {"kind": "rel", "speed": False}))
        self.assertTrue(compare.is_speed_metric("ratio", {"kind": "rel", "speed": True}))

class RealSlowHost(unittest.TestCase):
    """PR #799's runs (simd-9501caa6-d4s_v5-09): a D4s_v5 whose VSIM was ~40 %
    slower than the recorded one, while its VADD was not."""

    def test_f32_vsim_on_the_slow_host(self):
        rows = [  # metric, unit, better, rec v1.2.2, rec candidate, now v1.2.2, now candidate
            ("vadd_per_s", "VADD/s", "higher", 66395.4, 62037.9, 65358.5, 59838.8),
            ("vsim_qps", "q/s", "higher", 1123.9, 1115.5, 639.1, 616.2),
            ("vsim_p50_ms", "ms", "lower", 1.853, 1.908, 3.2, 3.3)]
        b, res = {"metrics": {}}, {}
        for n, u, bt, rv, rc, nv, nc in rows:
            k = "09/f32/" + n
            g = [{"kind": "rel", "pct": 25}]
            b["metrics"][k] = {"suite": "09", "config": "f32", "metric": n, "unit": u, "better": bt,
                               "recorded": {"v1_2_2": rv, "candidate": rc}, "gate": g}
            res[k] = {"suite": "09", "config": "f32", "metric": n, "unit": u, "better": bt, "gate": g,
                      "values": {"v1_2_2": nv, "candidate": nc}, "samples": {}}
        r, _, hf = compare.evaluate(res, b)
        self.assertTrue(all(x["status"] == "pass" for x in r), [x["status"] for x in r])
        self.assertAlmostEqual(hf["groups"]["09/f32"], 0.579, places=2)
        res["09/f32/vsim_qps"]["values"]["candidate"] = 616.2 * 0.7  # a real loss on top
        r, _, _ = compare.evaluate(res, b)
        self.assertEqual([x["status"] for x in r if x["metric"] == "vsim_qps"], ["FAIL"])


def build(specs):
    """specs: (suite/config, name, unit, better, rec v1.2.2, rec cand, now v1.2.2, now cand[, gates])."""
    b, res = {"metrics": {}}, {}
    for sp in specs:
        sc, n, u, bt, rv, rc, nv, nc = sp[:8]
        g = sp[8] if len(sp) > 8 else REL
        suite, config = sc.split("/")
        k = "%s/%s" % (sc, n)
        b["metrics"][k] = {"suite": suite, "config": config, "metric": n, "unit": u, "better": bt,
                           "recorded": {"v1_2_2": rv, "candidate": rc}, "gate": g}
        res[k] = {"suite": suite, "config": config, "metric": n, "unit": u, "better": bt, "gate": g,
                  "values": {"v1_2_2": nv, "candidate": nc}, "samples": {}}
    return b, res


def status(specs):
    b, res = build(specs)
    rows, _, hf = compare.evaluate(res, b)
    return {r["metric"]: r["status"] for r in rows}, rows, hf


def steady(sc, n=3, speed=1.0):
    """n healthy time metrics of a suite/config on a host `speed` times as fast."""
    return [(sc, "t%d_ms" % i, "ms", "lower", 10.0, 8.0, 10.0 / speed, 8.0 / speed) for i in range(n)]


class Rules(unittest.TestCase):
    def test_uniform_candidate_regression_on_same_speed_host_fails(self):
        # a factor computed from candidate values would absorb this; v1.2.2 is flat
        specs = [("s/c", "r%d" % i, "q/s", "higher", 100.0, 150.0, 100.0, 150.0 * 0.6) for i in range(3)]
        specs += [("s/c", "t%d" % i, "ms", "lower", 10.0, 8.0, 10.0, 8.0 / 0.6) for i in range(3)]
        st, _, hf = status(specs)
        self.assertTrue(all(v == "FAIL" for v in st.values()), st)
        self.assertAlmostEqual(hf["global"], 1.0)

    def test_bimodal_host_vadd_collapse_fails_healthy_passes(self):
        def rows(vadd):
            return [("09/f32", "vadd_per_s", "VADD/s", "higher", 66395.4, 62037.9, 65358.5, vadd),
                    ("09/f32", "vsim_qps", "q/s", "higher", 1123.9, 1115.5, 639.1, 616.2),
                    ("09/f32", "vsim_p50_ms", "ms", "lower", 1.853, 1.908, 3.2, 3.3)]
        st, r, _ = status(rows(59838.8))
        self.assertEqual(st["vadd_per_s"], "pass")
        self.assertEqual([x["host"]["mode"] for x in r if x["metric"] == "vadd_per_s"], ["own-capped"])
        st, _, _ = status(rows(27000.0))
        self.assertEqual(st["vadd_per_s"], "FAIL")
        self.assertEqual(st["vsim_qps"], "pass")

    def test_load_time_healthy_on_slower_cpu_with_flat_pings(self):
        jit = [{"kind": "rel", "pct": 50, "redis_plus": 10, "speed": False}]
        specs = steady("02/c", 2)  # two metrics that did not slow
        specs.append(("02/c", "load_s", "s", "lower", 100.0, 40.0, 100.0 / 0.6, 40.0 / 0.6))
        specs += [("02/c", "ping_p99_ms", "ms", "lower", 5.0, 3.0, 5.0, 3.0, jit),
                  ("02/c", "ping_max_ms", "ms", "lower", 9.0, 6.0, 9.0, 6.0, jit)]
        st, rows, hf = status(specs)
        self.assertEqual(st["load_s"], "pass")
        self.assertEqual([r["host"]["mode"] for r in rows if r["metric"] == "load_s"], ["own-slower"])
        self.assertEqual(hf["counts"]["02/c"], 3)  # jitter rows do not count
        self.assertIsNone([r for r in rows if r["metric"] == "ping_p99_ms"][0]["host"])
        self.assertTrue(any(d["key"] == "02/c/load_s" for d in hf["differ"]))
        # and it still fails when load_s really regressed
        specs[2] = specs[2][:7] + (40.0 / 0.6 * 1.3,)
        self.assertEqual(status(specs)[0]["load_s"], "FAIL")

    def test_noisy_own_factor_does_not_tighten(self):
        # reshard: v1.2.2 a different code path, own 1.43 against a group at 1.0
        specs = steady("13/c", 3) + [("13/c", "reshard_s", "s", "lower", 381.0, 25.3, 381.0 / 1.43, 27.02,
                                      [{"kind": "rel", "pct": 15}])]
        st, rows, _ = status(specs)
        self.assertEqual(st["reshard_s"], "pass")
        row = [r for r in rows if r["metric"] == "reshard_s"][0]
        self.assertEqual((row["host"]["mode"], row["host"]["speed"]), ("own-capped", 1.0))

    def test_anchor_flags(self):
        base = steady("s/c", 3)
        odd = ("s/c", "x_s", "s", "lower", 100.0, 40.0, 100.0 / 1.5, 40.0 / 1.5)
        for flag, mode in ((True, "anchor"), (False, "group")):
            _, rows, _ = status(base + [odd + ([{"kind": "rel", "pct": 10, "anchor": flag}],)])
            self.assertEqual([r["host"]["mode"] for r in rows if r["metric"] == "x_s"], [mode])

    def test_starved_v122_is_invalid(self):
        specs = [("s/c", "r%d" % i, "q/s", "higher", 100.0, 150.0, 5.0, 150.0) for i in range(3)]
        _, _, hf = status(specs)
        self.assertTrue(hf["problems"] and "not trustworthy" in hf["problems"][0], hf["problems"])
        # end to end: exit status 1
        import json
        import tempfile
        b, res = build(specs)
        with tempfile.TemporaryDirectory() as d:
            with open(os.path.join(d, "results.jsonl"), "w") as f:
                for k, m in res.items():
                    for e, v in m["values"].items():
                        f.write(json.dumps({"suite": m["suite"], "config": m["config"], "metric": m["metric"],
                                            "unit": m["unit"], "better": m["better"], "gate": m["gate"],
                                            "engine": e, "value": v}) + "\n")
            with open(os.path.join(d, "env.json"), "w") as f:
                json.dump({"vm": "X", "scale": "1", "engines_selected": ["v1_2_2", "candidate"],
                           "expected": []}, f)
            with open(os.path.join(d, "baseline.json"), "w") as f:
                json.dump(b, f)
            old = sys.argv
            sys.argv = ["compare.py", d, "--baseline", os.path.join(d, "baseline.json")]
            try:
                self.assertEqual(compare.main(), 1)
            finally:
                sys.argv = old
            self.assertEqual(json.load(open(os.path.join(d, "summary.json")))["verdict"], "INVALID")

    def test_unusable_v122_values(self):
        for bad in (float("nan"), 0.0, None, -3.0, float("inf")):
            specs = steady("s/c", 3) + [("s/c", "x_ms", "ms", "lower", bad, 8.0, bad, 8.0)]
            st, rows, hf = status(specs)
            self.assertEqual(st["x_ms"], "pass", bad)
            self.assertEqual(hf["counts"]["s/c"], 3, bad)
            self.assertEqual([r["host"]["mode"] for r in rows if r["metric"] == "x_ms"], ["group"])

    def test_no_v122_at_all_is_unscaled_and_said_so(self):
        specs = [("s/c", "x_ms", "ms", "lower", None, 8.0, None, 8.0)]
        st, rows, hf = status(specs)
        self.assertEqual(rows[0]["host"]["mode"], "none")
        self.assertEqual(hf["unscaled"], ["s/c/x_ms"])

    def test_group_needs_three_metrics(self):
        # A has 2 metrics on a host 0.6x as fast, B 3 on a same-speed host: a metric of A without
        # v1.2.2 must use the global factor (1.0), so its slow value fails; with a group
        # rule of 2 it would use 0.6 and pass.
        specs = steady("a/c", 2, 0.6) + steady("b/c", 3, 1.0)
        specs.append(("a/c", "new_rate", "req/s", "higher", None, 500.0, None, 300.0))
        st, rows, hf = status(specs)
        self.assertEqual(compare.MIN_GROUP, 3)
        self.assertEqual([r["host"]["mode"] for r in rows if r["metric"] == "new_rate"], ["global"])
        self.assertEqual(st["new_rate"], "FAIL")

    def test_abs_slack_lower_is_better(self):
        gate = [{"kind": "rel", "pct": 10, "abs": 5}]
        ok = status([("s/c", "x_ms", "ms", "lower", 10.0, 8.0, 10.0, 12.9, gate)])[0]
        bad = status([("s/c", "x_ms", "ms", "lower", 10.0, 8.0, 10.0, 13.5, gate)])[0]
        self.assertEqual((ok["x_ms"], bad["x_ms"]), ("pass", "FAIL"))  # limit max(8.8, 8 + 5) = 13

    def test_higher_abs_larger_than_recorded_is_invalid(self):
        gate = [{"kind": "rel", "pct": 10, "abs": 50}]
        st, _, hf = status([("s/c", "x_rps", "req/s", "higher", None, 40.0, None, 40.0, gate)])
        self.assertEqual(st["x_rps"], "INVALID")
        self.assertTrue(hf["problems"])

    def test_classification_agrees(self):
        # host_factors and host_for must both honour a gate's speed override
        gate = [{"kind": "rel", "pct": 10, "speed": False}]
        _, rows, hf = status(steady("s/c", 3) + [("s/c", "x_ms", "ms", "lower", 10.0, 8.0, 20.0, 8.0, gate)])
        self.assertEqual(hf["counts"]["s/c"], 3)
        self.assertIsNone([r for r in rows if r["metric"] == "x_ms"][0]["host"])
        gate = [{"kind": "rel", "pct": 10, "speed": True}]
        _, rows, hf = status(steady("s/c", 3) + [("s/c", "x_pct", "pct", "lower", 10.0, 8.0, 10.0, 8.0, gate)])
        self.assertEqual(hf["counts"]["s/c"], 4)
        self.assertIsNotNone([r for r in rows if r["metric"] == "x_pct"][0]["host"])



def rustc_env(cand, cand_full="1.100.0", ref="1.100.0", **extra):
    env = {"engines": {"v1_2_2": {"rustc": ref}, "candidate": {"rustc": cand},
                       "v1_2_2_full": {"rustc": ref}, "candidate_full": {"rustc": cand_full},
                       "redis": {"rustc": None}},
           "engines_selected": ["v1_2_2", "candidate", "redis"]}
    env.update(extra)
    return env


class Rustc(unittest.TestCase):
    """#900: a candidate built by another rustc than v1.2.2's."""

    def setUp(self):
        self._saved = os.environ.pop(compare.RUSTC_OVERRIDE, None)

    def tearDown(self):
        os.environ.pop(compare.RUSTC_OVERRIDE, None)
        if self._saved is not None:
            os.environ[compare.RUSTC_OVERRIDE] = self._saved

    def problems(self, env):
        return compare.validity_problems(env, {"metrics": {}}, {"x": {}}, False, False)

    def test_same_rustc_is_silent(self):
        probs, warns = compare.rustc_check(rustc_env("1.100.0"))
        self.assertEqual((probs, warns), ([], []))
        self.assertFalse(any("rustc" in p for p in self.problems(rustc_env("1.100.0"))))

    def test_an_older_rustc_is_invalid(self):
        probs, _ = compare.rustc_check(rustc_env("1.99.1"))
        self.assertEqual(len(probs), 1)
        self.assertIn("candidate was built by rustc 1.99.1, older than v1_2_2's 1.100.0", probs[0])
        self.assertTrue(any("older than" in p for p in self.problems(rustc_env("1.99.1"))))
        # The full pair is judged the same way.
        probs, _ = compare.rustc_check(rustc_env("1.100.0", cand_full="1.99.1"))
        self.assertIn("candidate_full", probs[0])

    def test_an_unknown_rustc_is_invalid(self):
        probs, _ = compare.rustc_check(rustc_env(None))
        self.assertEqual(len(probs), 1)
        self.assertIn("candidate was built by rustc unknown", probs[0])
        probs, _ = compare.rustc_check(rustc_env("garbage"))
        self.assertEqual(len(probs), 1)

    def test_a_newer_rustc_only_warns(self):
        probs, warns = compare.rustc_check(rustc_env("1.101.0"))
        self.assertEqual(probs, [])
        self.assertEqual(len(warns), 1)
        self.assertIn("newer compiler", warns[0])
        # Compared as numbers, not strings: 1.100 is newer than 1.99.
        self.assertEqual(compare.rustc_check(rustc_env("1.100.0", ref="1.99.1"))[0], [])

    def test_the_override_turns_invalid_into_a_warning(self):
        os.environ[compare.RUSTC_OVERRIDE] = "1"
        probs, warns = compare.rustc_check(rustc_env("1.99.1"))
        self.assertEqual(probs, [])
        self.assertTrue(warns and warns[0].startswith("WARN:"))
        del os.environ[compare.RUSTC_OVERRIDE]
        # Or recorded in env.json by run-all.sh.
        probs, warns = compare.rustc_check(rustc_env(None, rustc_override=True))
        self.assertEqual(probs, [])
        self.assertEqual(len(warns), 1)

    def test_no_candidate_or_no_full_pair_is_not_judged(self):
        env = rustc_env("1.99.1", engines_selected=["v1_2_2", "redis"])
        self.assertEqual(compare.rustc_check(env), ([], []))
        env = rustc_env("1.100.0")
        del env["engines"]["candidate_full"]  # --candidate-full not given
        self.assertEqual(compare.rustc_check(env), ([], []))

    def test_the_rustc_is_recorded(self):
        b, res = build([("s/c", "x_rps", "req/s", "higher", 1.0, 1.0, 1.0, 1.0)])
        env = rustc_env("1.100.0", cand_full="1.101.0")
        compare.record(b, res, env, "lbl", False)
        rec = b["metrics"]["s/c/x_rps"]["recorded"]
        self.assertEqual((rec["rustc"], rec["rustc_full"]), ("1.100.0", "1.101.0"))
        self.assertEqual(b["pins"].get("v1_2_2_full_sha256"), None)  # no sha in this env


class SkippedAndNotRun(unittest.TestCase):
    """A configuration skipped for want of --candidate-full, and recorded
    metrics that did not run."""

    def test_not_run_lists_recorded_metrics_without_results(self):
        b, res = build([("s/a", "x_ms", "ms", "lower", 1.0, 1.0, 1.0, 1.0),
                        ("s/lua", "y_rps", "req/s", "higher", 1.0, 1.0, 1.0, 1.0)])
        del res["s/lua/y_rps"]
        rows, not_run, _ = compare.evaluate(res, b)
        self.assertEqual(not_run, ["s/lua/y_rps"])
        self.assertEqual([r["key"] for r in rows], ["s/a/x_ms"])

    def test_a_skipped_configuration_is_not_expected_and_is_shown(self):
        import tempfile
        b, res = build([("s/a", "x_ms", "ms", "lower", 1.0, 1.0, 1.0, 1.0),
                        ("s/lua", "y_rps", "req/s", "higher", 1.0, 1.0, 1.0, 1.0)])
        del res["s/lua/y_rps"]
        env = {"expected": [{"suite": "s", "config": "a", "engines": ["v1_2_2", "candidate"]}],
               "engines_selected": ["v1_2_2", "candidate"], "skipped_configs": ["s/lua"]}
        # Not expected: missing values of the skipped configuration are not INVALID ...
        self.assertEqual(compare.validity_problems(env, b, res, False, False), [])
        rows, not_run, hf = compare.evaluate(res, b)
        with tempfile.TemporaryDirectory() as d:
            summ = compare.write_summary(d, rows, not_run, env, "lbl", [], False, hf, b)
            md = open(os.path.join(d, "summary.md")).read()
        # ... but it is named, and its metrics are "not run" (which the release gate refuses).
        self.assertIn("skipped (need --candidate-full): s/lua", md)
        self.assertEqual(summ["not_run"], ["s/lua/y_rps"])
        self.assertEqual(summ["verdict"], "ok")


# The release gate (scripts/release/regression_gate.py), without git.
_GATE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "..", "scripts", "release")
sys.path.insert(0, os.path.abspath(_GATE))
import regression_gate  # noqa: E402

SUITES = ["01-small", "18-big"]


def small_env(**kw):
    env = {"vm": "Standard_D4s_v5", "nproc": 4, "scale": "1", "only": "", "full": "1",
           "engines_selected": ["v1_2_2", "candidate", "redis"],
           "suite_seconds": {"01-small": 10}, "needs_more_cpus": {"18-big": 8},
           "suite_min_cpus": {"18-big": 8}, "min_cpus_only": False, "skipped_configs": []}
    env.update(kw)
    return env


def big_env(**kw):
    env = small_env(vm="Standard_D8s_v5", nproc=8, suite_seconds={"18-big": 10}, needs_more_cpus={},
                    min_cpus_only=True)
    env.update(kw)
    return env


OK_SUMMARY = {"verdict": "ok", "failed": [], "problems": []}


class MinCpus(unittest.TestCase):
    """Suites that declare Suite(..., min_cpus=N)."""

    def baseline(self):
        b, _ = build([("01-small/c", "x_rps", "req/s", "higher", 1.0, 1.0, 1.0, 1.0),
                      ("18-big/c", "y_rps", "req/s", "higher", 1.0, 1.0, 1.0, 1.0)])
        b["metrics"]["01-small/c/x_rps"]["recorded"]["vm"] = "Standard_D4s_v5"
        b["metrics"]["18-big/c/y_rps"]["recorded"]["vm"] = "Standard_D8s_v5"
        return b

    def results(self, *keys):
        _, res = build([("01-small/c", "x_rps", "req/s", "higher", 1.0, 1.0, 1.0, 1.0),
                        ("18-big/c", "y_rps", "req/s", "higher", 1.0, 1.0, 1.0, 1.0)])
        return {k: v for k, v in res.items() if k in keys}

    def test_a_suite_needing_more_cpus_on_a_small_machine_is_not_run_not_invalid(self):
        b, res = self.baseline(), self.results("01-small/c/x_rps")
        env = small_env(expected=[{"suite": "01-small", "config": "c", "engines": ["v1_2_2", "candidate"]}])
        self.assertEqual(compare.validity_problems(env, b, res, False, False), [])
        _, not_run, _ = compare.evaluate(res, b)
        self.assertEqual(not_run, ["18-big/c/y_rps"])

    def test_each_suite_is_judged_on_the_machine_it_was_recorded_on(self):
        b = self.baseline()
        env = big_env(expected=[{"suite": "18-big", "config": "c", "engines": ["v1_2_2", "candidate"]}])
        self.assertEqual(compare.validity_problems(env, b, self.results("18-big/c/y_rps"), False, False), [])
        # A suite recorded on the D4s_v5 run on the D8s_v5 is not comparable.
        probs = compare.validity_problems(env, b, self.results("01-small/c/x_rps"), False, False)
        self.assertTrue(any("Standard_D4s_v5 that 01-small was recorded on" in p for p in probs), probs)

    def test_run_below_min_cpus_via_only_is_invalid_and_refused_by_the_gate(self):
        b, res = self.baseline(), self.results("18-big/c/y_rps")
        env = small_env(only="18", suite_seconds={"18-big": 10}, needs_more_cpus={},
                        ran_below_min_cpus={"18-big": 8})
        probs = compare.validity_problems(env, b, res, False, False)
        self.assertTrue(any("18-big needs 8 CPUs and ran on 4: not valid for the gate" in p for p in probs), probs)
        why, covers = regression_gate.judge(env, OK_SUMMARY, SUITES)
        self.assertTrue(any("fewer CPUs than they declare" in w for w in why), why)
        self.assertEqual(covers, set())

    def test_the_release_gate_needs_both_runs(self):
        small = regression_gate.judge(small_env(), dict(OK_SUMMARY, not_run=["18-big/c/y_rps"]), SUITES)
        self.assertEqual(small, ([], {"01-small"}))
        # Only the small run: refused, naming the suite.
        used, uncovered = regression_gate.coverage(SUITES, {"d4": small})
        self.assertEqual(uncovered, ["18-big"])
        # With the D8s_v5 --min-cpus-only run: every suite is covered.
        big = regression_gate.judge(big_env(), dict(OK_SUMMARY, not_run=["01-small/c/x_rps"]), SUITES)
        self.assertEqual(big, ([], {"18-big"}))
        used, uncovered = regression_gate.coverage(SUITES, {"d4": small, "d8": big})
        self.assertEqual((used, uncovered), (["d4", "d8"], []))
        self.assertEqual(regression_gate.needs([small_env()]), {"18-big": 8})

    def test_a_min_cpus_run_on_a_machine_too_small_covers_nothing(self):
        why, covers = regression_gate.judge(big_env(nproc=4), OK_SUMMARY, SUITES)
        self.assertEqual((why, covers), ([], set()))

    def test_the_gate_refuses_other_partial_runs(self):
        # A metric not run for another reason than needs_more_cpus.
        why, _ = regression_gate.judge(small_env(needs_more_cpus={}), dict(OK_SUMMARY, not_run=["18-big/c/y_rps"]),
                                       SUITES)
        self.assertTrue(any("not run" in w for w in why), why)
        why, _ = regression_gate.judge(small_env(skipped_configs=["01-small/lua"]), OK_SUMMARY, SUITES)
        self.assertTrue(any("--candidate-full" in w for w in why), why)
        why, _ = regression_gate.judge(small_env(only="01"), OK_SUMMARY, SUITES)
        self.assertTrue(any("partial run" in w for w in why), why)
        why, _ = regression_gate.judge(big_env(full="0"), OK_SUMMARY, SUITES)
        self.assertTrue(any("FULL=0" in w for w in why), why)
        why, _ = regression_gate.judge(small_env(), dict(OK_SUMMARY, verdict="INVALID"), SUITES)
        self.assertTrue(why)

    def test_a_small_group_is_scaled_by_its_own_recording_hosts_factor(self):
        # Five suites recorded on an older CPU, now 1.2x faster; one suite of
        # two metrics recorded on THIS host: it must be judged at its host's
        # 1.0, not the global 1.2 (which would fail it).
        specs = [("old%d/c" % i, "t_ms", "ms", "lower", 12.0, 10.0, 10.0, 10.0 / 1.2 * 1.05) for i in range(5)]
        specs += [("new/c", "a_rps", "req/s", "higher", 100.0, 100.0, 100.0, 95.0),
                  ("new/c", "b_rps", "req/s", "higher", 100.0, 100.0, 100.0, 95.0)]
        b, res = build(specs)
        for k, m in b["metrics"].items():
            m["recorded"].update({"vm": "D4", "cpu": "new" if k.startswith("new/") else "old"})
        # The new host's own metrics are too few for a host factor: add a third.
        specs.append(("new2/c", "c_rps", "req/s", "higher", 100.0, 100.0, 100.0, 100.0))
        b2, res2 = build(specs)
        for k, m in b2["metrics"].items():
            m["recorded"].update({"vm": "D4", "cpu": "new" if k.startswith("new") else "old"})
        rows, _, hf = compare.evaluate(res2, b2)
        st = {r["key"]: r for r in rows}
        self.assertAlmostEqual(hf["global"], 1.2, places=1)
        self.assertEqual(st["new/c/a_rps"]["host"]["mode"], "host")
        self.assertAlmostEqual(st["new/c/a_rps"]["host"]["speed"], 1.0)
        self.assertEqual(st["new/c/a_rps"]["status"], "pass")

    def test_the_gate_uses_the_code_check(self):
        why, covers = regression_gate.judge(small_env(), OK_SUMMARY, SUITES, lambda env: ["code changed"])
        self.assertEqual((why, covers), (["code changed"], set()))


class GateStrict(unittest.TestCase):
    """What the release gate must not let through (second review of #921)."""

    def baseline(self):
        b, _ = build([("01-small/c", "x_rps", "req/s", "higher", 1.0, 100.0, 1.0, 100.0)])
        b["metrics"]["01-small/c/x_rps"]["recorded"]["vm"] = "Standard_D4s_v5"
        return b

    def env(self, **kw):
        e = small_env(needs_more_cpus={}, suite_min_cpus={}, suite_seconds={"01-small": 1},
                      expected=[{"suite": "01-small", "config": "c", "engines": ["v1_2_2", "candidate"]}],
                      engines_selected=["v1_2_2", "candidate", "redis"])
        e.update(kw)
        return e

    def test_an_unrecorded_suite_is_refused(self):
        self.assertEqual(regression_gate.unrecorded(["01-small", "26-new"], self.baseline()), ["26-new"])
        self.assertEqual(regression_gate.unrecorded(["01-small"], self.baseline()), [])

    @staticmethod
    def row(key, *kinds):
        return {"key": key, "gates": [{"gate": {"kind": k}, "status": "pass"} for k in kinds]}

    def test_a_suite_of_session_gates_needs_no_recorded_rows(self):
        rows = [self.row("29-session/c/get_per_s", "vs_v1_2_2"), self.row("29-session/c/get_cpus", "info"),
                self.row("29-session/d/set_per_s", "vs_redis")]
        session = regression_gate.session_only(rows)
        self.assertEqual(session, {"29-session"})
        self.assertEqual(regression_gate.unrecorded(["01-small", "29-session"], self.baseline(), session), [])

    def test_a_suite_mixing_recorded_and_session_gates_needs_its_rows(self):
        rows = [self.row("30-mixed/c/get_per_s", "vs_v1_2_2"), self.row("30-mixed/c/set_per_s", "rel", "vs_v1_2_2")]
        session = regression_gate.session_only(rows)
        self.assertEqual(session, set())
        self.assertEqual(regression_gate.unrecorded(["01-small", "30-mixed"], self.baseline(), session),
                         ["30-mixed"])

    def test_a_suite_not_run_is_not_taken_for_session_only(self):
        session = regression_gate.session_only([self.row("29-session/c/get_per_s", "vs_v1_2_2")])
        self.assertEqual(regression_gate.unrecorded(["26-new", "29-session"], self.baseline(), session),
                         ["26-new"])

    def test_a_session_suite_of_info_rows_only_is_refused(self):
        rows = [self.row("29-session/c/skipped_cpus", "info"), self.row("29-session/d/get_per_s", "info")]
        self.assertEqual(regression_gate.session_only(rows), {"29-session"})
        exempt, unjudged = regression_gate.session_exempt({"run-a": rows})
        self.assertEqual(exempt, set())
        self.assertIn("every row was info", unjudged["run-a"]["29-session"])
        self.assertEqual(regression_gate.unrecorded(["01-small", "29-session"], self.baseline(), exempt),
                         ["29-session"])

    def test_a_session_suite_with_a_vs_gate_skipped_is_refused(self):
        rows = [self.row("29-session/c/get_per_s", "vs_v1_2_2"),
                {"key": "29-session/c/set_per_s", "gates": [{"gate": {"kind": "vs_redis"}, "status": "skip"}]}]
        exempt, unjudged = regression_gate.session_exempt({"run-a": rows})
        self.assertEqual(exempt, set())
        self.assertIn("skipped", unjudged["run-a"]["29-session"])
        self.assertEqual(regression_gate.unrecorded(["01-small", "29-session"], self.baseline(), exempt),
                         ["29-session"])
        # Another run that judged it does exempt it; the first still covers nothing of it.
        exempt, unjudged = regression_gate.session_exempt(
            {"run-a": rows, "run-b": [self.row("29-session/c/get_per_s", "vs_v1_2_2")]})
        self.assertEqual(exempt, {"29-session"})
        self.assertEqual(set(unjudged), {"run-a"})

    def test_rows_that_are_new_are_refused(self):
        summ = dict(OK_SUMMARY, rows=[{"key": "01-small/c/x_rps", "status": "new"}])
        why, covers = regression_gate.judge(self.env(), summ, ["01-small"])
        self.assertTrue(any("no recorded value" in w and "01-small/c/x_rps" in w for w in why), why)
        self.assertEqual(covers, set())

    def test_each_override_is_refused(self):
        for key, text in (("rustc_override", "REGRESS_ALLOW_RUSTC"), ("allow_vm_change", "ALLOW_VM_CHANGE")):
            why, covers = regression_gate.judge(self.env(**{key: True}), OK_SUMMARY, ["01-small"])
            self.assertTrue(any(text in w for w in why), (key, why))
            self.assertEqual(covers, set())

    def test_a_run_on_another_machine_size_is_refused(self):
        why, _ = regression_gate.judge(self.env(vm="Standard_D8s_v5"), OK_SUMMARY, ["01-small"], baseline=self.baseline())
        self.assertTrue(any("recorded on another machine size: 01-small (Standard_D4s_v5)" in w for w in why), why)
        why, covers = regression_gate.judge(self.env(), OK_SUMMARY, ["01-small"], baseline=self.baseline())
        self.assertEqual((why, covers), ([], {"01-small"}))

    def test_the_run_is_judged_again_not_trusted(self):
        # A committed summary.json may say ok; the raw results decide.
        b = self.baseline()
        _, res = build([("01-small/c", "x_rps", "req/s", "higher", 1.0, 100.0, 1.0, 50.0)])
        summ = regression_gate.rejudge(compare, self.env(), res, b)
        self.assertEqual((summ["verdict"], summ["failed"]), ("REGRESSED", ["01-small/c/x_rps"]))
        why, covers = regression_gate.judge(self.env(), summ, ["01-small"], baseline=b)
        self.assertTrue(why)
        self.assertEqual(covers, set())
        _, res = build([("01-small/c", "x_rps", "req/s", "higher", 1.0, 100.0, 1.0, 100.0)])
        self.assertEqual(regression_gate.rejudge(compare, self.env(), res, b)["verdict"], "ok")

    def test_rejudging_ignores_the_rustc_override(self):
        _, res = build([("01-small/c", "x_rps", "req/s", "higher", 1.0, 100.0, 1.0, 100.0)])
        env = self.env(rustc_override=True, engines={"v1_2_2": {"rustc": "1.100.0"}, "candidate": {"rustc": "1.99.1"}})
        summ = regression_gate.rejudge(compare, env, res, self.baseline())
        self.assertEqual(summ["verdict"], "INVALID")
        self.assertTrue(any("older than" in p for p in summ["problems"]), summ["problems"])

    def test_a_redis_built_from_the_pinned_tarball_is_accepted(self):
        b = self.baseline()
        b["pins"] = {"redis_sha256": "image", "redis_source_sha256": "tarball"}
        env = self.env(engines={"redis": {"sha256": "built-here"}})
        probs = compare.validity_problems(dict(env, redis_source_sha256="tarball"), b, {"x": {}}, False, False)
        self.assertFalse(any("redis-server" in p for p in probs), probs)
        probs = compare.validity_problems(dict(env, redis_source_sha256="other"), b, {"x": {}}, False, False)
        self.assertTrue(any("redis-server" in p for p in probs), probs)


class Paired(unittest.TestCase):
    """The second judgement, beside the previous release (run-all.sh
    --previous): suite s/c of this file, qps recorded at 1,500."""

    ROUNDS = compare.PAIR_ROUNDS

    def env(self, **kw):
        eng = {"candidate": {"rustc": "1.100.1"}}
        info = {"previous_tag": "v1.2.2", "previous_commit": "abc", "previous_build": "its release tarball",
                "seconds": 60, "engines": {"previous": {"rustc": "1.100.1"}}, "stopped": []}
        info.update(kw)
        return {"engines": eng, "paired": info, "expected": [{"suite": "s", "config": "c", "engines": []}]}

    @staticmethod
    def pairs(key, previous, candidate):
        return {key: {"previous": dict(enumerate(previous, 1)), "candidate": dict(enumerate(candidate, 1))}}

    def judge(self, factors, paired, env=None, always=None, gates=None):
        """The rows of a run whose candidate is `factors` of the recorded one,
        judged both times. always: PAIR_ALWAYS for this test (none)."""
        res = run(1.0, factors)
        for name, g in (gates or {}).items():
            res["s/c/" + name]["gate"] = g
        b = baseline()
        for name, g in (gates or {}).items():
            b["metrics"]["s/c/" + name]["gate"] = g
        rows, _, _ = compare.evaluate(res, b)
        saved, compare.PAIR_ALWAYS = compare.PAIR_ALWAYS, always or {}
        try:
            problems = compare.apply_paired(rows, paired, env or self.env())
        finally:
            compare.PAIR_ALWAYS = saved
        return {r["metric"]: r for r in rows}, problems

    # qps failed at first (20 % under the recorded value) in each of these.
    SLOW = {"qps": 0.8}

    def test_a_failed_row_is_cleared_beside_the_previous_release(self):
        rows, problems = self.judge(self.SLOW, self.pairs(
            "s/c/qps", [1200, 1210, 1190, 1205, 1195], [1198, 1212, 1188, 1201, 1190]))
        self.assertEqual(problems, [])
        self.assertEqual((rows["qps"]["first"], rows["qps"]["status"]), ("FAIL", "cleared"))
        self.assertEqual([g["status"] for g in rows["qps"]["gates"]], ["cleared"])

    def test_a_row_past_its_own_limit_stays_failed(self):
        # 15 % under the previous release's median, the ranges overlapping.
        rows, _ = self.judge(self.SLOW, self.pairs(
            "s/c/qps", [1000, 1200, 1210, 1190, 1205], [1020, 1020, 1015, 1030, 1025]))
        self.assertEqual(rows["qps"]["status"], "FAIL")
        self.assertFalse(rows["qps"]["pair"]["within"])
        self.assertFalse(rows["qps"]["pair"]["loss"])

    def test_a_row_that_had_passed_fails_past_its_own_limit(self):
        # 12 % worse by the median; one slow round of the previous release
        # makes the ranges overlap, and does not save the row.
        paired = self.pairs("s/c/qps", [1000, 1200, 1210, 1190, 1205], [1056, 1050, 1060, 1055, 1058])
        rows, problems = self.judge({}, paired, always={"s/c": ("qps",)})
        self.assertEqual((rows["qps"]["first"], rows["qps"]["status"], problems), ("pass", "FAIL", []))
        self.assertFalse(rows["qps"]["pair"]["loss"])
        # A jitter row likewise, by its own limit.
        gates = {"t1_ms": [{"kind": "rel", "pct": 50, "speed": False}]}
        for slow, status in ((14.0, "pass"), (16.0, "FAIL")):
            paired = self.pairs("s/c/t1_ms", [10.0] * 5, [slow] * 5)
            rows, _ = self.judge({}, paired, always={"s/c": ("t1_ms",)}, gates=gates)
            self.assertEqual((rows["t1_ms"]["first"], rows["t1_ms"]["status"]), ("pass", status))

    def test_exactly_at_a_limit(self):
        # 10.2 is 2 % over 10.0, and (10.2 - 10.0) / 10.0 is a little under 0.02.
        rows, _ = self.judge({"t1_ms": 1.3}, self.pairs("s/c/t1_ms", [10.0] * 5, [10.2] * 5))
        self.assertEqual(rows["t1_ms"]["status"], "FAIL")
        # 10 % over 0.7, the row's own limit, is within it: 0.77 - 0.7 is a little over 0.07.
        gates = {"t1_ms": [{"kind": "rel", "pct": 10, "speed": False}]}
        rows, _ = self.judge({"t1_ms": 1.3}, self.pairs("s/c/t1_ms", [0.7] * 5, [0.77] * 5), gates=gates)
        self.assertEqual(rows["t1_ms"]["status"], "cleared")

    def test_a_configuration_with_a_round_absent_clears_none_of_its_rows(self):
        paired = self.pairs("s/c/qps", [1200] * 5, [1200] * 5)
        paired.update(self.pairs("s/c/t1_ms", [10.0] * 5, [10.0] * 4))
        rows, problems = self.judge({"qps": 0.8, "t1_ms": 1.3}, paired)
        self.assertEqual((rows["qps"]["status"], rows["t1_ms"]["status"]), ("FAIL", "FAIL"))
        self.assertNotIn("pair", rows["qps"])
        self.assertEqual(len(problems), 1)
        self.assertTrue(problems[0].endswith(": t1_ms"), problems)

    def test_three_percent_with_the_ranges_apart_fails(self):
        # Within the row's 10 %, but the ranges do not meet.
        slow = self.pairs("s/c/qps", [1200, 1205, 1195, 1202, 1198], [1164, 1168, 1160, 1166, 1162])
        rows, _ = self.judge(self.SLOW, slow)
        self.assertEqual(rows["qps"]["status"], "FAIL")
        self.assertTrue(rows["qps"]["pair"]["within"] and rows["qps"]["pair"]["loss"])
        # And a row that passed at first, in a configuration that always runs again.
        rows, _ = self.judge({}, slow, always={"s/c": ("qps",)})
        self.assertEqual((rows["qps"]["first"], rows["qps"]["status"]), ("pass", "FAIL"))

    def test_three_percent_with_the_ranges_overlapping_passes(self):
        rows, _ = self.judge(self.SLOW, self.pairs(
            "s/c/qps", [1200, 1230, 1165, 1202, 1198], [1164, 1180, 1140, 1166, 1162]))
        self.assertEqual(rows["qps"]["status"], "cleared")

    def test_a_loss_under_two_percent_passes_however_steady(self):
        rows, _ = self.judge(self.SLOW, self.pairs(
            "s/c/qps", [1200, 1201, 1202, 1203, 1204], [1184, 1185, 1186, 1187, 1188]))
        self.assertEqual(rows["qps"]["status"], "cleared")

    def test_lower_is_better_is_judged_the_other_way_round(self):
        up = self.pairs("s/c/t1_ms", [10.0, 10.1, 9.9, 10.0, 10.0], [10.4, 10.5, 10.3, 10.4, 10.4])
        rows, _ = self.judge({"t1_ms": 1.3}, up)
        self.assertEqual(rows["t1_ms"]["status"], "FAIL")
        down = self.pairs("s/c/t1_ms", [10.4, 10.5, 10.3, 10.4, 10.4], [10.0, 10.1, 9.9, 10.0, 10.0])
        rows, _ = self.judge({"t1_ms": 1.3}, down)
        self.assertEqual(rows["t1_ms"]["status"], "cleared")

    def test_an_absent_round_clears_nothing_and_is_invalid(self):
        for paired in ({}, self.pairs("s/c/qps", [1200] * 5, [1200] * 4),
                       self.pairs("s/c/qps", [1200] * 5, [1200, 1200, None, 1200, 1200])):
            rows, problems = self.judge(self.SLOW, paired)
            self.assertEqual(rows["qps"]["status"], "FAIL")
            self.assertEqual(len(problems), 1, problems)
            self.assertIn("not all %d rounds" % self.ROUNDS, problems[0])

    def test_time_running_out_is_invalid_and_says_so(self):
        env = self.env(stopped=[{"config": "s/c", "why": "time ran out in round 3 of 5"}])
        rows, problems = self.judge(self.SLOW, self.pairs("s/c/qps", [1200] * 2, [1200] * 2), env)
        self.assertEqual(rows["qps"]["status"], "FAIL")
        self.assertIn("time ran out in round 3 of 5", problems[0])
        # The same for one that always runs, though none of its rows had failed.
        rows, problems = self.judge({}, {}, env, always={"s/c": None})
        self.assertEqual(rows["qps"]["status"], "pass")
        self.assertIn("time ran out in round 3 of 5", problems[0])

    def test_what_has_to_run_again_is_not_taken_from_env_json(self):
        # A run that says nothing was stopped, and has no pair for its failed row.
        _, problems = self.judge(self.SLOW, {}, self.env(stopped=[]))
        self.assertIn("no reason recorded", problems[0])

    def test_two_compilers_are_no_pair(self):
        same = self.pairs("s/c/qps", [1200] * 5, [1200] * 5)
        for rustc in ("1.100.0", None):
            _, problems = self.judge(self.SLOW, same, self.env(engines={"previous": {"rustc": rustc}}))
            self.assertIn("not a pair", problems[0])
        # A configuration of the lua,tls builds goes by those.
        env = self.env(engines={"previous": {"rustc": "1.100.1"}, "previous_full": {"rustc": "1.100.0"}})
        env["engines"]["candidate_full"] = {"rustc": "1.100.1"}
        env["expected"][0]["lua"] = True
        self.assertIn("1.100.0", self.judge(self.SLOW, same, env)[1][0])

    def test_a_jitter_row_has_its_own_limit_only(self):
        gates = {"t1_ms": [{"kind": "rel", "pct": 50, "speed": False}]}
        apart = self.pairs("s/c/t1_ms", [10.0, 10.1, 9.9, 10.0, 10.0], [13.0, 13.1, 12.9, 13.0, 13.0])
        rows, _ = self.judge({"t1_ms": 1.6}, apart, gates=gates)
        self.assertEqual((rows["t1_ms"]["first"], rows["t1_ms"]["status"]), ("FAIL", "cleared"))

    def test_an_absolute_limit_is_never_cleared(self):
        gates = {"t1_ms": [{"kind": "bound", "max": 5}]}
        same = self.pairs("s/c/t1_ms", [8.0] * 5, [8.0] * 5)
        rows, problems = self.judge({}, same, gates=gates)
        self.assertEqual((rows["t1_ms"]["status"], problems), ("FAIL", []))
        res = run(1.0)
        res["s/c/t1_ms"]["gate"] = gates["t1_ms"]
        judged, _, _ = compare.evaluate(res, {"metrics": {}})
        self.assertEqual(compare.plan_pairs(judged), [])  # so it is not run again either

    def test_a_row_without_a_limit_of_its_own_has_ten_percent(self):
        self.assertEqual(compare.pair_limit([{"kind": "vs_v1_2_2", "max_x": 0.1}]), (10, None))
        self.assertEqual(compare.pair_limit([{"kind": "ratio", "keep": 0.6}, {"kind": "rel", "pct": 5, "abs": 2}]), (5, 2))

    def test_the_plan(self):
        res = run(1.0, {"qps": 0.8, "t1_ms": 1.3})
        rows, _, _ = compare.evaluate(res, baseline())
        self.assertEqual(compare.plan_pairs(rows), [{"config": "s/c", "rows": ["qps", "t1_ms"], "why": "failed"}])
        saved, compare.PAIR_ALWAYS = compare.PAIR_ALWAYS, {"s/c": ("t2_s",), "o/c": None}
        try:
            self.assertEqual(compare.plan_pairs(rows),
                             [{"config": "s/c", "rows": ["t2_s", "qps", "t1_ms"], "why": "always"}])
        finally:
            compare.PAIR_ALWAYS = saved

    def test_the_configurations_that_always_run_exist(self):
        import glob
        import json
        import subprocess
        here = os.path.dirname(os.path.abspath(__file__))
        with open(os.path.join(here, "..", "baseline.json")) as f:
            metrics = json.load(f)["metrics"]
        for config, rows in compare.PAIR_ALWAYS.items():
            suite, name = config.split("/")
            files = glob.glob(os.path.join(here, "..", "suites", suite + ".py"))
            self.assertEqual(len(files), 1, config)
            out = subprocess.run([sys.executable, files[0], "--configs"], capture_output=True, text=True, check=True)
            self.assertIn(name, [json.loads(line)["name"] for line in out.stdout.splitlines()])
            for r in rows or ():
                self.assertIn("%s/%s" % (config, r), metrics)

    def test_the_summary_shows_both_judgements(self):
        rows, _ = self.judge(self.SLOW, self.pairs("s/c/qps", [1200] * 5, [1190] * 5))
        text = "\n".join(compare.pair_summary(list(rows.values()), self.env()))
        line = [x for x in text.split("\n") if x.startswith("| s/c/qps")][0]
        self.assertIn("FAIL: >= ", line)
        self.assertIn("within its limit of 10%", line)
        self.assertTrue(line.endswith("| cleared |"), line)


class PairedGate(unittest.TestCase):
    """What scripts/release/regression_gate.py makes of such a run."""

    ALWAYS = {"s/c": None}
    PREVIOUS = ("v1.2.2", "abc")

    def test_the_release_before(self):
        tags = ["v1.2.1", "v1.2.2", "v1.3.0-rc1", "v1.3.0", "v1.4.0", "v1.4.1-rc1", "1.4.9-src", "v1.10.0", "junk"]
        for version, want in (("1.3.0", "v1.2.2"), ("v1.4.1-rc1", "v1.4.0"), ("1.4.0", "v1.3.0"),
                              ("1.2.1", None), ("2.0.0", "v1.10.0"), ("nonsense", None)):
            self.assertEqual(regression_gate.previous_release(version, tags), want, version)

    def reasons(self, info, rows=({"suite": "s", "config": "c"},), previous=PREVIOUS):
        return regression_gate.pair_reasons({"paired": info} if info else {}, rows, self.ALWAYS, previous)

    def test_a_run_never_put_beside_the_previous_release_is_refused(self):
        self.assertIn("not run beside", self.reasons(None)[0])
        self.assertEqual(self.reasons(None, rows=[{"suite": "other", "config": "c"}]), [])

    def test_only_the_release_before_counts(self):
        ok = {"previous_tag": "v1.2.2", "previous_commit": "abc"}
        self.assertEqual(self.reasons(ok), [])
        self.assertIn("the release before this one is", self.reasons(dict(ok, previous_tag="v1.2.1"))[0])
        self.assertIn("commit", self.reasons(dict(ok, previous_commit="def"))[0])
        self.assertIn("commit", self.reasons(dict(ok, previous_commit=None), previous=("v1.2.2", ""))[0])
        self.assertIn("no stable release", self.reasons(ok, previous=(None, None))[0])

    def test_the_second_judgement_is_made_again_from_the_raw_data(self):
        res = run(1.0, {"qps": 0.8})
        env = {"vm": "X", "engines_selected": ["candidate"], "engines": {"candidate": {"rustc": "1.100.1"}},
               "expected": [{"suite": "s", "config": "c", "engines": ["candidate"]}],
               "paired": {"previous_tag": "v1.2.2", "previous_commit": "abc", "engines": {"previous": {"rustc": "1.100.1"}}}}
        for candidate, verdict, failed in (([1200] * 5, "ok", []), ([1150] * 5, "REGRESSED", ["s/c/qps"]),
                                           ([1200] * 4, "INVALID", ["s/c/qps"])):
            summ = regression_gate.rejudge(compare, env, res, baseline(), Paired.pairs("s/c/qps", [1201, 1202, 1200, 1203, 1199], candidate))
            self.assertEqual((summ["verdict"], summ["failed"]), (verdict, failed))
        # Without the pairs in the raw data, env.json's word for them is worth nothing.
        self.assertEqual(regression_gate.rejudge(compare, env, res, baseline())["verdict"], "INVALID")

    def test_a_cleared_session_gate_covers_its_suite(self):
        rows = [{"key": "s/c/x", "gates": [{"gate": {"kind": "vs_v1_2_2"}, "status": "cleared"}]}]
        self.assertEqual(regression_gate.session_unjudged(rows, {"s"}), {})


if __name__ == "__main__":
    unittest.main()
