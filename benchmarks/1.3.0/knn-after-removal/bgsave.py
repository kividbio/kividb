"""BGSAVE of an HNSW index with deleted nodes: wall time, and the longest
DEL of an indexed document while it runs.

usage: python3 bgsave.py PORT [N] [DIM] [FRACTION] [ROUNDS]

Loads N (200,000) random DIM-d (128) FLOAT32 vectors, waits for the graph
to link them, DELetes FRACTION (0.19, below the compaction threshold of a
fifth) of them spread over the index, then ROUNDS (3) times: BGSAVE, and
from a second connection one DEL of another indexed document every 5 ms
until the save is done, each DEL timed. Also times 200 such DELs with no
save running. Prints one JSON line (prefix RESULT) and a summary.
"""
import json
import sys
import threading
import time

import numpy as np
import redis

PORT = int(sys.argv[1])
N = int(sys.argv[2]) if len(sys.argv) > 2 else 200000
DIM = int(sys.argv[3]) if len(sys.argv) > 3 else 128
FRAC = float(sys.argv[4]) if len(sys.argv) > 4 else 0.19
ROUNDS = int(sys.argv[5]) if len(sys.argv) > 5 else 3
r = redis.Redis(port=PORT)
rng = np.random.default_rng(11)


def ft_info():
    raw = r.execute_command("FT.INFO", "g")
    if isinstance(raw, dict):
        raw = [y for kv in raw.items() for y in kv]
    flat = [x.decode(errors="replace") if isinstance(x, bytes) else x for x in raw]
    return {k: flat[flat.index(k) + 1] for k in ("hnsw_live_count", "hnsw_tombstone_count",
                                                  "hnsw_backlog") if k in flat}


def persistence():
    text = r.execute_command("INFO", "persistence")
    if isinstance(text, dict):
        return {k: str(v) for k, v in text.items()}
    if isinstance(text, bytes):
        text = text.decode()
    return dict(line.split(":", 1) for line in text.splitlines() if ":" in line)


def saved_since(before):
    """Whether a save ended after `before` (a `persistence()`): the flag
    that a save runs may be set only after BGSAVE answers."""
    now = persistence()
    if now.get("rdb_bgsave_in_progress", "0").strip() == "1":
        return False
    return (now.get("rdb_saves") != before.get("rdb_saves")
            or now.get("rdb_last_save_time") != before.get("rdb_last_save_time"))


r.flushall()
r.execute_command("FT.CREATE", "g", "ON", "HASH", "PREFIX", "1", "g:", "SCHEMA",
                  "v", "VECTOR", "HNSW", "6", "TYPE", "FLOAT32", "DIM", str(DIM),
                  "DISTANCE_METRIC", "L2")
p = r.pipeline(transaction=False)
for i in range(N):
    p.hset("g:%d" % i, "v", rng.random(DIM, dtype=np.float32).tobytes())
    if i % 1000 == 999:
        p.execute()
p.execute()
for _ in range(1800):
    if str(ft_info().get("hnsw_backlog", "0")) == "0":
        break
    time.sleep(1)

dels = int(N * FRAC)
step = N / dels
gone = sorted({int(j * step) for j in range(dels)})
for i in range(0, len(gone), 1000):
    r.delete(*["g:%d" % k for k in gone[i:i + 1000]])
gone_set = set(gone)
# Documents to DEL while a save runs: at most 0.75% more of the index, so
# the share deleted stays below a fifth.
spare = [k for k in range(N - 1, -1, -1) if k not in gone_set][: int(N * 0.0075)]
time.sleep(2)
state = ft_info()


def timed_dels(keys, stop, out):
    c = redis.Redis(port=PORT)
    for k in keys:
        if stop.is_set():
            break
        t = time.perf_counter()
        c.delete("g:%d" % k)
        out.append((time.perf_counter() - t) * 1000.0)
        time.sleep(0.005)


idle = []
timed_dels(spare[:200], threading.Event(), idle)
spare = spare[200:]
rounds = []
for _ in range(ROUNDS):
    per = len(spare) // ROUNDS
    mine, spare = spare[:per], spare[per:]
    lat = []
    stop = threading.Event()
    before = persistence()
    time.sleep(1.1)  # rdb_last_save_time counts seconds
    t0 = time.perf_counter()
    r.execute_command("BGSAVE")
    th = threading.Thread(target=timed_dels, args=(mine, stop, lat))
    th.start()
    while not saved_since(before) and time.perf_counter() - t0 < 600:
        time.sleep(0.005)
    wall = time.perf_counter() - t0
    stop.set()
    th.join()
    rounds.append({"wall_s": round(wall, 3), "dels": len(lat),
                   "max_del_ms": round(max(lat), 2) if lat else None,
                   "p99_del_ms": round(sorted(lat)[int(len(lat) * 0.99)], 2) if lat else None})
    time.sleep(1)

res = {"n": N, "dim": DIM, "fraction": FRAC, "state": state,
       "idle_max_del_ms": round(max(idle), 2), "rounds": rounds}
print("RESULT " + json.dumps(res), flush=True)
for x in rounds:
    print("bgsave %.3f s, %d DELs during it, longest %.2f ms (idle longest %.2f ms)"
          % (x["wall_s"], x["dels"], x["max_del_ms"] or 0, res["idle_max_del_ms"]), flush=True)
