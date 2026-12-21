"""prof_flames.py RESULTS_DIR OUT_DIR FLAMEGRAPH_DIR [MINWIDTH]

Draws the flamegraph SVGs of round 1 from the folded stacks that profile.sh saved
(<engine>-r1/<workload>.folded.gz) with flamegraph.pl, at a wider --minwidth than the
profile.sh drawing (default 1.0) to keep the files small. Needs perl."""
import csv
import gzip
import os
import subprocess
import sys

RES, OUT, FG = sys.argv[1], sys.argv[2], sys.argv[3]
MINW = sys.argv[4] if len(sys.argv) > 4 else "1.0"
os.makedirs(OUT, exist_ok=True)
ENG = [("kividb-1.3.0-t16", "kividb-1.3.0", "KiviDB 1.3.0 (--threads 16)"),
       ("kividb-1.2.2-t16", "kividb-1.2.2", "KiviDB 1.2.2 (--threads 16)"),
       ("redis", "redis", "Redis 8.10.3 (io-threads 8)")]
for d, short, label in ENG:
    ops = {}
    for r in csv.DictReader(open(os.path.join(RES, d + "-r1", "cpu.csv"))):
        ops[f"{r['workload']}-p{r['pipeline']}"] = float(r["ops_per_sec"])
    for tag, o in sorted(ops.items()):
        wl, p = tag.split("-p")
        folded = gzip.open(os.path.join(RES, d + "-r1", tag + ".folded.gz")).read()
        svg = subprocess.run(
            ["perl", os.path.join(FG, "flamegraph.pl"), "--minwidth", MINW, "--width", "1600", "--colors", "hot",
             "--title", f"{label}, {wl.upper()} 100 B, pipeline {p} ({o / 1e6:.2f}M ops/s)",
             "--subtitle", "perf record -F 499 --call-graph fp, 10 s, all server threads; width = CPU time; kernel frames end in _[k]"],
            input=folded, capture_output=True, check=True).stdout
        with open(os.path.join(OUT, f"{short}-{wl}-p{p}.svg"), "wb") as f:
            f.write(svg)
        print(short, tag, len(svg))
