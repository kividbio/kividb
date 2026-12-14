"""KNN completeness after a dense group of documents leaves an HNSW graph.

usage: python3 reach.py PORT MODE TRIALS [EF]
MODE: expire | expiretouch | expireactive | del | unlink | overwrite | delreuse | compact
EF: the EF_RUNTIME of the six queries (4000)
Env: RESTART_CMD, a shell command that restarts the server on its data
directory: when set, each trial SAVEs once the group has left, runs it and
waits for the server, so the six are looked for in the graph a snapshot
kept.

1,200 random 4-d documents, 150 within 0.001 of one point, six more at that
point (linked mostly through the 150); the 150 leave as MODE says; each of
the six is looked for by an unfiltered KNN 10, and six[0] by a filtered one.
"""
import os
import random
import struct
import subprocess
import sys
import time

import redis

PORT = int(sys.argv[1])
MODE = sys.argv[2]
TRIALS = int(sys.argv[3]) if len(sys.argv) > 3 else 5
EF = int(sys.argv[4]) if len(sys.argv) > 4 else 4000
RESTART_CMD = os.environ.get("RESTART_CMD")

r = redis.Redis(port=PORT)


def blob(v):
    return struct.pack("4f", *v)


def info(idx):
    raw = r.execute_command("FT.INFO", idx)
    out = {}
    def walk(x):
        if isinstance(x, dict):
            x = [y for kv in x.items() for y in kv]
        if isinstance(x, list):
            for i in range(0, len(x) - 1):
                k = x[i]
                if isinstance(k, bytes):
                    k = k.decode(errors="replace")
                    if k in ("hnsw_tombstone_count", "num_docs"):
                        v = x[i + 1]
                        if isinstance(v, bytes):
                            v = v.decode()
                        out.setdefault(k, v)
            for y in x:
                walk(y)
    walk(raw)
    return out


def knn(idx, v, k, ef, filt=None, content=False):
    q = "*" if filt is None else filt
    q = q + "=>[KNN %d @v $q EF_RUNTIME %d]" % (k, ef)
    res = r.execute_command("FT.SEARCH", idx, q, "PARAMS", "2", "q", blob(v),
                            *(([] if content else ["NOCONTENT"]) + ["LIMIT", "0", str(k), "DIALECT", "2"]))
    if isinstance(res, dict):
        out = []
        for x in res.get("results", res.get(b"results", [])):
            i = x.get("id", x.get(b"id")) if isinstance(x, dict) else x
            out.append(i.decode() if isinstance(i, bytes) else str(i))
        return out
    return [x.decode() for x in res[1:]]


def trial(seed):
    rng = random.Random(seed)
    idx = "i%d" % seed
    r.flushall()
    r.execute_command("FT.CREATE", idx, "ON", "HASH", "PREFIX", "1", "d:", "SCHEMA",
                      "v", "VECTOR", "HNSW", "6", "TYPE", "FLOAT32", "DIM", "4",
                      "DISTANCE_METRIC", "L2", "t", "TAG")
    p = r.pipeline(transaction=False)
    for i in range(1200):
        v = [rng.random() for _ in range(4)]
        p.hset("d:r%d" % i, mapping={"v": blob(v), "t": "r"})
    p.execute()
    P = [rng.random() for _ in range(4)]
    p = r.pipeline(transaction=False)
    for i in range(150):
        v = [c + rng.uniform(-0.001, 0.001) for c in P]
        p.hset("d:c%d" % i, mapping={"v": blob(v), "t": "c"})
        if MODE.startswith("expire"):
            p.pexpire("d:c%d" % i, 300)
    p.execute()
    six = []
    p = r.pipeline(transaction=False)
    for i in range(6):
        v = [c + 0.0001 * (i + 1) for c in P]
        six.append(v)
        p.hset("d:s%d" % i, mapping={"v": blob(v), "t": "s"})
    p.execute()
    time.sleep(0.5)  # past the cluster's time; let any backlog link
    before = info(idx)
    if MODE == "expire":
        knn(idx, P, 200, 4000, None, True)  # reads the expired documents: they leave
    elif MODE == "expiretouch":
        for i in range(150):
            r.exists("d:c%d" % i)
    elif MODE == "expireactive":
        r.execute_command("DEBUG", "SET-ACTIVE-EXPIRE", "1")
        for _ in range(50):
            time.sleep(0.2)
            if r.exists(*["d:c%d" % i for i in range(150)]) == 0:
                break
        r.execute_command("DEBUG", "SET-ACTIVE-EXPIRE", "0")
    elif MODE in ("del", "compact", "delreuse"):
        r.delete(*["d:c%d" % i for i in range(150)])
    elif MODE == "unlink":
        r.unlink(*["d:c%d" % i for i in range(150)])
    elif MODE == "overwrite":
        p = r.pipeline(transaction=False)
        for i in range(150):
            v = [rng.random() for _ in range(4)]
            p.hset("d:c%d" % i, mapping={"v": blob(v)})
        p.execute()
    if MODE == "delreuse":
        p = r.pipeline(transaction=False)
        for i in range(150):
            v = [rng.random() for _ in range(4)]
            p.hset("d:n%d" % i, mapping={"v": blob(v), "t": "r"})
        p.execute()
    time.sleep(0.3)
    after = info(idx)
    if MODE == "compact":
        # push the tombstone ratio over the threshold with far documents
        for i in range(0, 300):
            r.delete("d:r%d" % i)
        time.sleep(3)
    if RESTART_CMD:
        r.execute_command("SAVE")
        subprocess.run(RESTART_CMD, shell=True, check=True)
        for _ in range(300):
            try:
                if r.ping():
                    break
            except redis.exceptions.RedisError:
                pass
            time.sleep(0.1)
    final = info(idx)
    found = 0
    own = 0
    for i, v in enumerate(six):
        keys = knn(idx, v, 10, EF)
        got = sum(1 for k in keys if k.startswith("d:s"))
        found += got
        own += 1 if ("d:s%d" % i) in keys else 0
    c_left = sum(1 for k in knn(idx, six[0], 10, EF) if k.startswith("d:c"))
    found = found + 0 * c_left
    fkeys = knn(idx, six[0], 10, EF, "@t:{s}")
    ffound = sum(1 for k in fkeys if k.startswith("d:s"))
    print("seed=%d mode=%s restart=%s before=%s after=%s final=%s unfiltered_own=%d/6 "
          "unfiltered_six_in_top10(avg)=%.1f filtered=%d/6 cluster_in_top10=%d"
          % (seed, MODE, "yes" if RESTART_CMD else "no", before, after, final, own,
             found / 6.0, ffound, c_left), flush=True)
    return own


tot = 0
for s in range(TRIALS):
    tot += trial(s + 1)
print("SUMMARY mode=%s ef=%d restart=%s trials=%d own_found=%d/%d"
      % (MODE, EF, "yes" if RESTART_CMD else "no", TRIALS, tot, 6 * TRIALS), flush=True)
