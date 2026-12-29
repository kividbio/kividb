"""KNN throughput, p99 and recall on an HNSW index some of whose documents
have left it.

usage: python3 knn.py PORT MODE FRACTION [N] [DIM]
  MODE none   : no document leaves
       del    : FRACTION of the documents, chosen at random, are DELeted
       expire : FRACTION of them are given a 1 s time to live and left to
                active expiry

Loads N (100,000) random DIM-d (32) FLOAT32 vectors, each with a TAG `t`
of ten values, waits for the graph to link them, takes the documents out,
waits for any compaction to finish, then:
  - recall@10 of 200 unfiltered and 200 filtered (`@t:{t3}`, a tenth of the
    documents) KNN queries at the default EF_RUNTIME, against every live
    vector measured with numpy;
  - redis-benchmark (16 connections, 2 threads, 40,000 requests a query) of
    4 unfiltered and 4 filtered queries: requests a second and p99 (ms).
Prints one JSON line (prefix RESULT) and a readable summary.
"""
import json
import random
import re
import struct
import subprocess
import sys
import time

import numpy as np
import redis

PORT = int(sys.argv[1])
MODE = sys.argv[2]
FRAC = float(sys.argv[3])
N = int(sys.argv[4]) if len(sys.argv) > 4 else 100000
DIM = int(sys.argv[5]) if len(sys.argv) > 5 else 32
TAGS = 10
r = redis.Redis(port=PORT)
rng = random.Random(7)
np_rng = np.random.default_rng(7)


def info():
    raw = r.execute_command("FT.INFO", "b")
    if isinstance(raw, dict):
        raw = [y for kv in raw.items() for y in kv]
    flat = [x.decode(errors="replace") if isinstance(x, bytes) else x for x in raw]
    out = {}
    for k in ("num_docs", "hnsw_live_count", "hnsw_tombstone_count", "hnsw_backlog",
              "hnsw_compaction_in_progress"):
        if k in flat:
            out[k] = flat[flat.index(k) + 1]
    return out


def wait_quiet(limit=900):
    for _ in range(limit):
        i = info()
        if str(i.get("hnsw_backlog", "0")) == "0" and str(i.get("hnsw_compaction_in_progress", "0")) in ("0", "false"):
            return i
        time.sleep(1)
    return info()


def blob(v):
    return struct.pack("%df" % DIM, *v)


r.flushall()
r.execute_command("FT.CREATE", "b", "ON", "HASH", "PREFIX", "1", "b:", "SCHEMA",
                  "v", "VECTOR", "HNSW", "6", "TYPE", "FLOAT32", "DIM", str(DIM),
                  "DISTANCE_METRIC", "L2", "t", "TAG")
vecs = np_rng.random((N, DIM), dtype=np.float32)
tags = np.arange(N) % TAGS
t0 = time.time()
p = r.pipeline(transaction=False)
for i in range(N):
    p.hset("b:%d" % i, mapping={"v": vecs[i].tobytes(), "t": "t%d" % tags[i]})
    if i % 2000 == 1999:
        p.execute()
p.execute()
wait_quiet()
load_s = time.time() - t0

dels = int(N * FRAC)
gone = np.zeros(N, dtype=bool)
if dels:
    # A random choice: an even spacing would take whole tags out.
    idx = sorted(np.random.default_rng(3).choice(N, size=dels, replace=False).tolist())
    gone[idx] = True
    keys = ["b:%d" % i for i in idx]
    if MODE == "del":
        for i in range(0, len(keys), 1000):
            r.delete(*keys[i:i + 1000])
    elif MODE == "expire":
        p = r.pipeline(transaction=False)
        for n, k in enumerate(keys):
            p.pexpire(k, 1000)
            if n % 2000 == 1999:
                p.execute()
        p.execute()
        want = N - len(keys)
        for _ in range(600):
            if r.dbsize() <= want:
                break
            time.sleep(0.5)
    time.sleep(2)
state = wait_quiet()
time.sleep(1)
state = wait_quiet()

live = np.nonzero(~gone)[0]


def knn_ids(q, filt):
    head = "@t:{t3}" if filt else "*"
    res = r.execute_command("FT.SEARCH", "b", head + "=>[KNN 10 @v $q]", "PARAMS", "2",
                            "q", q.tobytes(), "NOCONTENT", "LIMIT", "0", "10", "DIALECT", "2")
    if isinstance(res, dict):  # a client that parses FT.SEARCH itself
        ids = [x.get(b"id", x.get("id")) if isinstance(x, dict) else x
               for x in res.get(b"results", res.get("results", []))]
    else:
        ids = res[1:]
    return {int((x.decode() if isinstance(x, bytes) else x)[2:]) for x in ids}


def recall(filt, count=200):
    pool = live[tags[live] == 3] if filt else live
    sub = vecs[pool]
    hit = 0
    for _ in range(count):
        q = np_rng.random(DIM, dtype=np.float32)
        d = ((sub - q) ** 2).sum(axis=1)
        truth = set(pool[np.argsort(d)[:10]].tolist())
        hit += len(truth & knn_ids(q, filt))
    return hit / (10.0 * count)


rec_u = recall(False)
rec_f = recall(True)


def bench(filt):
    rows = []
    for _ in range(4):
        while True:
            b = blob([rng.random() for _ in range(DIM)])
            if b"\x00" not in b:
                break
        head = "@t:{t3}" if filt else "*"
        cmd = ["redis-benchmark", "-p", str(PORT), "-n", "40000", "-c", "16", "--threads", "2",
               "--csv", "FT.SEARCH", "b", head + "=>[KNN 10 @v $q]", "PARAMS", "2", "q", b,
               "NOCONTENT", "DIALECT", "2"]
        out = subprocess.run(cmd, capture_output=True).stdout.decode(errors="replace")
        # The test's name holds the query's bytes: the numbers are read off
        # the end. rps, avg, min, p50, p95, p99, max.
        m = re.search(r'","([\d.]+)","([\d.]+)","([\d.]+)","([\d.]+)","([\d.]+)","([\d.]+)","([\d.]+)"\s*$', out)
        rows.append((float(m.group(1)), float(m.group(6))) if m else (0.0, 0.0))
    return rows


u = bench(False)
f = bench(True)
res = {
    "mode": MODE, "fraction": FRAC, "n": N, "dim": DIM, "load_s": round(load_s, 1),
    "state": state, "recall_unfiltered": round(rec_u, 4), "recall_filtered": round(rec_f, 4),
    "rps_unfiltered": [x[0] for x in u], "p99_unfiltered": [x[1] for x in u],
    "rps_filtered": [x[0] for x in f], "p99_filtered": [x[1] for x in f],
}
print("RESULT " + json.dumps(res), flush=True)
mean = lambda xs: sum(xs) / len(xs)
print("%s %.2f: tombstones %s live %s | unfiltered %.0f rps p99 %.2f ms recall %.3f | "
      "filtered %.0f rps p99 %.2f ms recall %.3f"
      % (MODE, FRAC, state.get("hnsw_tombstone_count"), state.get("hnsw_live_count"),
         mean(res["rps_unfiltered"]), mean(res["p99_unfiltered"]), rec_u,
         mean(res["rps_filtered"]), mean(res["p99_filtered"]), rec_f), flush=True)
