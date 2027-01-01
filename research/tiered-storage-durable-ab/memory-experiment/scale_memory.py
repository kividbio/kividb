#!/usr/bin/env python3
"""Memory per key at scale, in Docker, with entries sized like a cold key's.

Usage: scale_memory.py OUT.jsonl VALUE_BYTES CHECKPOINTS_IN_MILLIONS [IMAGE]
  VALUE_BYTES 12: 40-byte entries, the size of the design's cold form (48-byte slab block)
  VALUE_BYTES 4:  32-byte entries, the size of the compact form (32-byte slab block)
  e.g. scale_memory.py current-40b.jsonl 12 1,10,25,50,55,60

Starts KiviDB on CPUs 0-3 (32 shards) in a 7 GiB container, loads 16-byte keys from a second
container on CPUs 4-11 up to each checkpoint, waits until used_memory holds still, and appends one
JSON line per sample to OUT. Needs Docker with 12 CPUs and 8 GiB, and the cgroup layout of Docker
Desktop (/sys/fs/cgroup/docker/<id>). IMAGE defaults to kividb-measure:b21d886, built from the
Dockerfile in this directory.
"""
import json
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
GEN = os.path.join(HERE, "gen_range.py")
OUT, VB = sys.argv[1], int(sys.argv[2])
CHECKPOINTS = [int(float(x) * 1e6) for x in sys.argv[3].split(",")]
IMG = sys.argv[4] if len(sys.argv) > 4 else "kividb-measure:b21d886"
SRV, LOADER, HELPER = "kividb-mem-srv", "kividb-mem-load", "kividb-mem-cg"
KB = 16


def run(*args, check=True):
    return subprocess.run(args, capture_output=True, text=True, check=check)


def cli(*args):
    return run("docker", "exec", SRV, "redis-cli", "-p", "6379", *args).stdout.strip()


def info(section):
    return dict(line.strip().split(":", 1) for line in cli("INFO", section).splitlines() if ":" in line)


def proc():
    text = run("docker", "exec", SRV, "sh", "-c", "cat /proc/$(pidof kividb)/status").stdout
    keep = ("VmRSS", "VmHWM", "RssAnon", "VmPTE", "Threads")
    return {k: int(v.split()[0]) * (1 if k == "Threads" else 1024) for k, _, v in (l.partition(":") for l in text.splitlines()) if k in keep}


def cgroup(cid):
    script = f"d=/cg/docker/{cid}; echo current $(cat $d/memory.current); echo peak $(cat $d/memory.peak); grep -E '^(anon|file|kernel|slab|pagetables) ' $d/memory.stat"
    text = run("docker", "run", "--rm", "--name", HELPER, "-v", "/sys/fs/cgroup:/cg:ro", IMG, "sh", "-c", script).stdout
    return {k: int(v) for k, v in (l.split() for l in text.splitlines())}


def sample(cid, n):
    m = info("memory")
    keep = ("used_memory", "used_memory_rss", "used_memory_startup", "used_memory_peak", "value_slab_bytes",
            "value_slab_live_bytes", "value_slab_full_free_bytes", "value_slab_pool_bytes", "mem_not_counted_for_evict")
    return {"n": n, "dbsize": int(cli("DBSIZE")), "info": {k: m.get(k) for k in keep}, "proc": proc(), "cg": cgroup(cid), "t": time.time()}


run("docker", "rm", "-f", SRV, check=False)
cid = run("docker", "run", "-d", "--name", SRV, "--cpuset-cpus", "0-3", "--memory", "7g", "--memory-swap", "7g", IMG,
          "kividb", "--dir", "/tmp", "--save", "", "--appendonly", "no", "--port", "6379").stdout.strip()
for _ in range(200):
    if "PONG" in run("docker", "exec", SRV, "redis-cli", "PING", check=False).stdout:
        break
    time.sleep(0.1)
time.sleep(2)
recs = [dict(sample(cid, 0), label="baseline", value_bytes=VB, key_bytes=KB)]
log = run("docker", "logs", SRV)
recs[0]["server_log"] = [l for l in (log.stdout + log.stderr).splitlines() if any(s in l.lower() for s in ("worker", "shard", "thread", "cpu"))][:6]
done = 0
for n in CHECKPOINTS:
    t0 = time.monotonic()
    r = run("docker", "run", "--rm", "--name", LOADER, f"--network=container:{SRV}", "--cpuset-cpus", "4-11",
            "-v", f"{GEN}:/gen.py:ro", IMG, "sh", "-c", f"python3 /gen.py {done} {n} {KB} {VB} | redis-cli -p 6379 --pipe")
    load_s = time.monotonic() - t0
    done = n
    # Steady once used_memory holds still for 5 s: a growth's old tables are gone.
    s = sample(cid, n)
    for _ in range(36):
        time.sleep(5)
        s2 = sample(cid, n)
        if s2["info"]["used_memory"] == s["info"]["used_memory"]:
            break
        s = s2
    s2["settle_s"] = round(time.monotonic() - t0 - load_s, 1)
    s2.update(label=f"{n}", value_bytes=VB, key_bytes=KB, load_s=round(load_s, 1), pipe=r.stdout.strip().splitlines()[-1:],
              drift_used=int(s2["info"]["used_memory"]) - int(s["info"]["used_memory"]))
    recs.append(s2)
    b = recs[0]
    used = (int(s2["info"]["used_memory"]) - int(b["info"]["used_memory"])) / n
    rss = (s2["proc"]["VmRSS"] - b["proc"]["VmRSS"]) / n
    print(f"{n / 1e6:.0f}M keys: used_memory {used:.2f} B/key, RSS {rss:.2f} B/key, peak RSS {s2['proc']['VmHWM'] / 2**30:.2f} GiB, load {load_s:.0f} s", flush=True)
with open(OUT, "a") as f:
    for r in recs:
        f.write(json.dumps(r) + "\n")
run("docker", "rm", "-f", SRV, check=False)
