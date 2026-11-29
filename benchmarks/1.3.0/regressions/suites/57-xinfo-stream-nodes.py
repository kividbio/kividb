#!/usr/bin/env python3
"""XINFO STREAM counts a stream's nodes with binary searches over the recorded node starts.

`XINFO STREAM` reports `radix-tree-keys` and `radix-tree-nodes` from the
nodes `MAXLEN ~` trims by. The count is two binary searches over the
recorded node starts, taken once a call, so a call costs the same however
many nodes the stream holds and an `XADD` to the stream does not wait for it.

Dataset, one server (`--threads 4`, as the issue measured it): a fresh
stream `s`, loaded in pipelines of 1,000. Fresh, not loaded from a snapshot:
a loaded stream has no recorded starts until it is written to.

Configurations:

  s1m       1,000,000 entries `f v` (about 10,000 nodes of 100 entries); all
            three engines
  per-node  100,000 entries `f <2 KiB>`: with the default
            `stream-node-max-bytes 4096` every entry is a node of its own;
            the candidate only

Each runs:

  xinfo        XINFO STREAM s from one connection, one call at a time: 20
               warm-up calls, then 200; the client's mean and p99 ms a call,
               and the server's microseconds a call (INFO commandstats)
  xadd_alone   redis-benchmark -c 1 -n 2000 XADD s * f <value>: the mean,
               p99 and longest XADD, in ms
  xadd_beside  the same while another connection sends XINFO STREAM s back
               to back; the XINFO calls it made and their mean ms are shown

`radix_tree_keys` is `XINFO STREAM s`'s count after the load.

Gates, in the same session where an engine is named, with margins set here: for
`s1m`, `xinfo_srv_us` at most 0.05x v1.2.2's, `xinfo_avg_ms` at most 0.1x
v1.2.2's (the round trip from Python bounds what can be seen) and at most 3x
Redis's, `xadd_beside_p99_ms` at most 0.2x v1.2.2's. For both, `xinfo_srv_us`
at most twice the recorded value or 20 us more (it varies by a factor of two
between runs; a count over every node takes hundreds of microseconds),
`xinfo_beside_calls` at least 5 (the poller ran) and `radix_tree_keys`
exactly as recorded. The `xadd_alone` rows
and the rest are shown: an `XADD` on its own does not count nodes.
"""
import os
import re
import subprocess
import sys
import threading
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "lib"))
from suite import Suite, Config, EXACT, bound, info, rel, scaled, vs_redis, vs_v1_2_2  # noqa: E402
from nodes import redis_tool  # noqa: E402
from probe import percentile  # noqa: E402

S = Suite("57-xinfo-stream-nodes", [
    Config("s1m", threads=4),
    Config("per-node", threads=4, engines=("candidate",)),
])
WARM = 20
CALLS = 200
XADDS = 2000
# The server's microseconds a call vary by a factor of two between runs (3 to 6 us
# at 10,000 nodes, 4 to 8 us at 100,000), so the gate is twice the recorded value,
# or 20 us more: a count that visits every node takes hundreds of microseconds.
XINFO_US = rel(100, abs=20)
ENTRIES = {"s1m": 1_000_000, "per-node": 100_000}
VALUES = {"s1m": b"v", "per-node": b"x" * 2048}


def xinfo_server_us(c):
    stats = c.info("commandstats")
    s = stats.get("cmdstat_xinfo|stream") or stats.get("cmdstat_xinfo")
    if s is None:
        raise RuntimeError("INFO commandstats has neither cmdstat_xinfo|stream nor cmdstat_xinfo: %r"
                           % sorted(stats))
    return s["usec_per_call"]


def xadds(port, n, value, poll=False):
    """redis-benchmark's XADD latencies, with XINFO STREAM polled back to back if `poll`."""
    import redis
    stop = threading.Event()
    polls, errors = [], []

    def poller():
        try:
            c = redis.Redis(port=port)
            c.response_callbacks.clear()
            while not stop.is_set():
                t = time.perf_counter()
                c.execute_command("XINFO", "STREAM", "s")
                polls.append((time.perf_counter() - t) * 1000)
        except BaseException as e:  # a dead poller would leave the XADDs unpolled
            errors.append(e)

    th = threading.Thread(target=poller, daemon=True)
    if poll:
        th.start()
        time.sleep(0.2)
    out = subprocess.run([redis_tool("redis-benchmark"), "-p", str(port), "-c", "1", "-n", str(n),
                          "XADD", "s", "*", "f", value], capture_output=True, text=True,
                         timeout=1200).stdout
    stop.set()
    if poll:
        th.join()
    if errors:
        raise RuntimeError("the XINFO STREAM poller died after %d calls: %r" % (len(polls), errors[0]))
    lat = re.search(r"latency summary \(msec\):\s*\n\s*avg\s+min\s+p50\s+p95\s+p99\s+max\s*\n\s*([\d.\s]+)",
                    out.replace("\r", "\n"))
    avg, _, _, _, p99, mx = (float(x) for x in lat.group(1).split()[:6])
    return {"avg": avg, "p99": p99, "max": mx, "polls": len(polls),
            "poll_avg_ms": sum(polls) / len(polls) if polls else None}


@S.run
def run(ctx):
    shape = ctx.config.name
    value = VALUES[shape]
    c = ctx.client()
    c.flushall()
    n = scaled(ENTRIES[shape])
    p = c.pipeline(transaction=False)
    for i in range(n):
        p.execute_command("XADD", "s", "*", "f", value)
        if i % 1000 == 999:
            p.execute()
    p.execute()
    assert c.xlen("s") == n, c.xlen("s")
    ctx.emit("radix_tree_keys", c.xinfo_stream("s")["radix-tree-keys"], "keys", "higher", gate=EXACT)

    raw = ctx.client()
    raw.response_callbacks.clear()  # time the command, not redis-py's parsing of the reply
    for _ in range(WARM):
        raw.execute_command("XINFO", "STREAM", "s")
    c.config_resetstat()
    xs = []
    for _ in range(CALLS):
        t = time.perf_counter()
        raw.execute_command("XINFO", "STREAM", "s")
        xs.append((time.perf_counter() - t) * 1000)
    big = shape == "s1m"
    ctx.emit("xinfo_srv_us", xinfo_server_us(c), "us", "lower",
             gate=[vs_v1_2_2(0.05), XINFO_US] if big else XINFO_US)
    ctx.emit("xinfo_avg_ms", sum(xs) / len(xs), "ms", "lower",
             gate=[vs_v1_2_2(0.1), vs_redis(3)] if big else info())
    ctx.emit("xinfo_p99_ms", percentile(xs, 0.99), "ms", "lower", gate=info())

    m = scaled(XADDS, step=100)
    for name, poll in (("xadd_alone", False), ("xadd_beside", True)):
        r = xadds(ctx.port, m, value.decode(), poll)
        ctx.raw[name] = r
        ctx.emit(name + "_avg_ms", r["avg"], "ms", "lower", gate=info())
        ctx.emit(name + "_p99_ms", r["p99"], "ms", "lower", gate=vs_v1_2_2(0.2) if poll and big else info())
        ctx.emit(name + "_max_ms", r["max"], "ms", "lower", gate=info())
    ctx.emit("xinfo_beside_calls", r["polls"], "calls", "higher", gate=bound(min=5))
    ctx.emit("xinfo_beside_avg_ms", r["poll_avg_ms"], "ms", "lower", gate=info())


if __name__ == "__main__":
    sys.exit(S.main())
