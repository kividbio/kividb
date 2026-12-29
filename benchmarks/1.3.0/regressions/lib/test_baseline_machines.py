#!/usr/bin/env python3
"""The machine a suite's baseline was recorded on and the machine its run is
routed to agree.

`compare.py` marks a run INVALID when a metric was recorded on another VM size
than the run's. run-all.sh runs a suite that declares `min_cpus` only with
`--min-cpus-only` on the big machine, and every other suite on the small one,
so a suite recorded on a Standard_D8s_v5 must declare `min_cpus=8` (else the
D4s_v5 run of the release gate is INVALID), and one that declares it must be
recorded there. Every suite must also have recorded rows, unless all its gates
are judged in the session (suite 29, see the README).
"""
import glob
import json
import os
import re
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.join(HERE, "..")
D4, D8 = "Standard_D4s_v5", "Standard_D8s_v5"
# Judged only against v1.2.2 in the same session on purpose (README: "Recorded run, suite 29").
SESSION_ONLY = {"29-unpipelined-commands"}


def declared_min_cpus(path):
    text = open(path, encoding="utf-8").read()
    m = re.search(r"^\s*(?:S\s*=\s*)?Suite\(.*?min_cpus\s*=\s*(\d+)", text, re.S | re.M)
    return int(m.group(1)) if m else 0


class BaselineMachines(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.baseline = json.load(open(os.path.join(ROOT, "baseline.json")))
        cls.suites = sorted(glob.glob(os.path.join(ROOT, "suites", "[0-9][0-9]-*.py")))
        cls.vms = {}
        for m in cls.baseline["metrics"].values():
            cls.vms.setdefault(m["suite"], set()).add(m["recorded"].get("vm"))

    def test_every_suite_is_recorded_on_the_machine_it_runs_on(self):
        mismatched = []
        for path in self.suites:
            name = os.path.basename(path)[:-3]
            vms = self.vms.get(name)
            if not vms:
                continue
            need = declared_min_cpus(path)
            want = D8 if need >= 8 else D4
            if vms != {want}:
                mismatched.append("%s declares min_cpus=%d (runs on a %s) but was recorded on %s"
                             % (name, need, want, sorted(str(v) for v in vms)))
        self.assertEqual(mismatched, [])

    def test_every_suite_has_recorded_values_or_is_session_only(self):
        unrecorded = [os.path.basename(p)[:-3] for p in self.suites
                   if os.path.basename(p)[:-3] not in self.vms and os.path.basename(p)[:-3] not in SESSION_ONLY]
        self.assertEqual(unrecorded, [])


if __name__ == "__main__":
    unittest.main()
