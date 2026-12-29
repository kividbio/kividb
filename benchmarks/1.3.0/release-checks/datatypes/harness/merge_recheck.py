"""merge_recheck.py OLD_RAW NEW_RAW: put the second session's results into the first session's raw folder.

OLD_RAW and NEW_RAW are folders with one subfolder per engine run (kividb-1.3.0-tcpus, kividb-1.3.0-tcpus-r2, ...).
For the KiviDB engines the cells in CELLS (the list and sorted-set cells) are replaced by the second session's runs, in
the three rounds; the control cells (CONTROLS) are not merged: they are kept in OLD_RAW/controls-recheck/ next to the
first session's, and results/controls.csv compares them. The memory rows of the KiviDB engines are replaced, and the
list rows of Redis, Valkey and Dragonfly are added (memory.csv in each engine's folder).
"""
import csv
import os
import re
import shutil
import sys

OLD, NEW = sys.argv[1], sys.argv[2]
CELLS = ["lpush-100", "lpop-100", "lpush-2048", "lpop-2048", "lrange100-2048", "zadd-100", "zadd-2048", "zrange-100",
         "zrange-2048"]
CONTROLS = ["hget-100", "hset-2048", "sadd-100", "incr"]
KIVI = re.compile(r"^kividb-(1\.3\.0-(tcpus|def)|1\.2\.2-tcpus)(-r\d)?$")


def label_cell(fname):
    m = re.match(r"^(?:warm-)?(?P<c>.+?)(?:-p\d+)(?:-r\d+)?\.(json|txt)$", fname)
    return m["c"] if m else None


def merge_cpu(old_path, new_path, cells):
    keep = []
    if os.path.exists(old_path):
        for line in open(old_path).read().splitlines()[1:]:
            lab = line.split(",")[0]
            m = re.match(r"^(?:warm-)?(.+?)-p\d+(?:-r\d+)?$", lab)
            if not (m and m[1] in cells):
                keep.append(line)
    new = []
    for line in open(new_path).read().splitlines()[1:]:
        lab = line.split(",")[0]
        m = re.match(r"^(?:warm-)?(.+?)-p\d+(?:-r\d+)?$", lab)
        if m and m[1] in cells:
            new.append(line)
    with open(old_path, "w", newline="\n") as fh:
        fh.write("label,server_cpu_s,wall_s\n" + "\n".join(keep + new) + "\n")


replaced = 0
for folder in sorted(os.listdir(NEW)):
    nd = os.path.join(NEW, folder)
    if not os.path.isdir(nd):
        continue
    od = os.path.join(OLD, folder)
    if KIVI.match(folder):
        os.makedirs(od, exist_ok=True)
        # the measured cells: replace
        for sub in ["", "client1", "client2"]:
            d_old, d_new = os.path.join(od, sub), os.path.join(nd, sub)
            if not os.path.isdir(d_new):
                continue
            os.makedirs(d_old, exist_ok=True)
            for f in os.listdir(d_old):
                if label_cell(f) in CELLS:
                    os.remove(os.path.join(d_old, f))
            for f in os.listdir(d_new):
                c = label_cell(f)
                if c in CELLS:
                    shutil.copy2(os.path.join(d_new, f), os.path.join(d_old, f))
                    replaced += 1
                elif c in CONTROLS:
                    dst = os.path.join(OLD, "controls-recheck", folder, sub)
                    os.makedirs(dst, exist_ok=True)
                    shutil.copy2(os.path.join(d_new, f), os.path.join(dst, f))
        if os.path.exists(os.path.join(nd, "server-cpu.csv")):
            merge_cpu(os.path.join(od, "server-cpu.csv"), os.path.join(nd, "server-cpu.csv"), CELLS)
            dst = os.path.join(OLD, "controls-recheck", folder)
            os.makedirs(dst, exist_ok=True)
            merge_cpu(os.path.join(dst, "server-cpu.csv"), os.path.join(nd, "server-cpu.csv"), CONTROLS)
        # memory (first round only): replace
        if os.path.exists(os.path.join(nd, "memory.csv")):
            shutil.copy2(os.path.join(nd, "memory.csv"), os.path.join(od, "memory.csv"))
        for f in ("versions.txt", "retries.log"):
            if os.path.exists(os.path.join(nd, f)):
                shutil.copy2(os.path.join(nd, f), os.path.join(od, f))
    elif folder in ("redis", "valkey", "dragonfly"):
        rows = list(csv.DictReader(open(os.path.join(nd, "memory.csv"))))
        have = list(csv.DictReader(open(os.path.join(od, "memory.csv"))))
        have = [r for r in have if not r["label"].startswith("list10-")]
        have += [r for r in rows if r["label"].startswith("list10-")]
        with open(os.path.join(od, "memory.csv"), "w", newline="\n") as fh:
            w = csv.DictWriter(fh, fieldnames=["label", "rss_kb", "disk_kb"], lineterminator="\n")
            w.writeheader()
            w.writerows(have)
print("replaced", replaced, "files")
