#!/usr/bin/env python3
"""XINFO STREAM of a large stream, and the XADDs to the same key beside it.

`XINFO STREAM` reads the stream under the lock that writers to the key take,
so how long it takes is how long an `XADD` to that key waits. It reports
`radix-tree-keys` and `radix-tree-nodes`, the nodes Redis's tree would hold
(see `stream_extra::node_count`); counting them takes one pass over the
stream's recorded node starts, and one binary search for each node's length
in `~` trimming.

One stream of 1,000,000 entries (`XADD s <i>-0 f v`, ids in order, loaded in
pipelines of 5,000), one configuration (`--threads 2`). Then:

  xinfo_ms       `XINFO STREAM s` alone, the median of 9 calls, from one
                 connection
  xinfo_full_ms  `XINFO STREAM s FULL COUNT 1`, the median of 5
  xadd_idle_*    one connection doing `XADD s * f v`, one at a time, for 3 s
                 (p50, p99 and the slowest, in microseconds), nothing else
                 running
  xadd_busy_*    the same, while a second connection runs `XINFO STREAM s`
                 back to back for 3 s (the XADDs are counted from the first
                 XINFO's start to the last one's end)
  xinfo_busy_ms  the median `XINFO STREAM s` of those runs
  keys, nodes    the reply's radix-tree-keys and radix-tree-nodes

Gates (the candidate): `xinfo_ms` within 50 % of recorded (or 2 ms) and at
most 0.1x v1.2.2's in the same session; `xadd_busy_max_us` within 5 ms of
recorded; `keys` and `nodes` as recorded. v1.2.2 and Redis are shown (Redis's
`radix-tree-keys` is the same count; its `radix-tree-nodes` is its tree's own).
"""
import os
import sys
import threading
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "lib"))
from suite import Suite, Config, rel, vs_v1_2_2, info, bound, jitter, scaled, median  # noqa: E402

S = Suite("57-xinfo-stream", [
    Config("tokio", io="tokio", threads=2),
])
ENTRIES = 1000000
LOAD_BATCH = 5000
WINDOW_S = 3.0
KEY = "s"


def info_dict(reply):
    """The flat reply of XINFO STREAM as a dict."""
    if isinstance(reply, dict):
        return {(k.decode() if isinstance(k, bytes) else k): v for k, v in reply.items()}
    return {(reply[i].decode() if isinstance(reply[i], bytes) else reply[i]): reply[i + 1]
            for i in range(0, len(reply), 2)}


def pct(sorted_us, q):
    return sorted_us[min(len(sorted_us) - 1, int(len(sorted_us) * q))]


@S.run
def run(ctx):
    entries = scaled(ENTRIES, step=LOAD_BATCH)
    c = ctx.client()
    c.flushall()
    for lo in range(0, entries, LOAD_BATCH):
        p = c.pipeline(transaction=False)
        for i in range(lo, min(entries, lo + LOAD_BATCH)):
            p.execute_command("XADD", KEY, "%d-0" % (i + 1), "f", "v")
        p.execute()
    assert c.xlen(KEY) == entries

    def xinfo():
        t = time.perf_counter()
        r = c.execute_command("XINFO", "STREAM", KEY)
        return (time.perf_counter() - t) * 1000.0, r

    xinfo()  # warm up
    times, reply = [], None
    for _ in range(9):
        ms, reply = xinfo()
        times.append(ms)
    d = info_dict(reply)
    keys, nodes = int(d["radix-tree-keys"]), int(d["radix-tree-nodes"])
    assert int(d["length"]) == entries
    full = []
    for _ in range(5):
        t = time.perf_counter()
        c.execute_command("XINFO", "STREAM", KEY, "FULL", "COUNT", "1")
        full.append((time.perf_counter() - t) * 1000.0)

    def adder(stop, out, port):
        w = ctx.client(port=port)
        while not stop.is_set():
            t = time.perf_counter()
            w.execute_command("XADD", KEY, "*", "f", "v")
            out.append((time.perf_counter() - t) * 1e6)

    # XADDs with nothing else running.
    stop, idle = threading.Event(), []
    th = threading.Thread(target=adder, args=(stop, idle, ctx.port))
    th.start()
    time.sleep(WINDOW_S)
    stop.set()
    th.join()

    # XADDs while XINFO STREAM runs back to back.
    stop, busy, busy_xinfo = threading.Event(), [], []
    th = threading.Thread(target=adder, args=(stop, busy, ctx.port))
    th.start()
    time.sleep(0.2)
    del busy[:]
    end = time.time() + WINDOW_S
    while time.time() < end:
        ms, _ = xinfo()
        busy_xinfo.append(ms)
    stop.set()
    th.join()

    idle.sort()
    busy.sort()
    ctx.raw["shape"] = {"entries": entries, "window_s": WINDOW_S, "xinfo_ms": times,
                        "xinfo_full_ms": full,
                        "busy_xinfo": {"count": len(busy_xinfo), "median_ms": median(busy_xinfo),
                                       "max_ms": max(busy_xinfo)},
                        "idle_xadds": len(idle), "busy_xadds": len(busy)}
    ctx.emit("xinfo_ms", median(times), "ms", "lower",
             gate=[rel(50, abs=2), vs_v1_2_2(0.1)], samples=times)
    ctx.emit("xinfo_full_ms", median(full), "ms", "lower", gate=info(), samples=full)
    ctx.emit("xinfo_busy_ms", median(busy_xinfo), "ms", "lower", gate=info())
    ctx.emit("xadd_idle_p50_us", pct(idle, 0.5), "us", "lower", gate=info())
    ctx.emit("xadd_idle_p99_us", pct(idle, 0.99), "us", "lower", gate=info())
    ctx.emit("xadd_idle_max_us", idle[-1], "us", "lower", gate=info())
    ctx.emit("xadd_busy_p50_us", pct(busy, 0.5), "us", "lower", gate=info())
    ctx.emit("xadd_busy_p99_us", pct(busy, 0.99), "us", "lower", gate=info())
    ctx.emit("xadd_busy_max_us", busy[-1], "us", "lower",
             gate=jitter(rel(100, abs=5000)))
    ctx.emit("keys", keys, "nodes", "lower", gate=bound(eq="recorded"))
    ctx.emit("nodes", nodes, "nodes", "lower", gate=bound(eq="recorded"))


if __name__ == "__main__":
    sys.exit(S.main())
