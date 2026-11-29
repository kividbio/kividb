#!/usr/bin/env python3
"""XINFO STREAM counts a stream's nodes without walking them.

`XINFO STREAM` reports `radix-tree-keys` and `radix-tree-nodes` from the
nodes `MAXLEN ~` trims by. v1.2.2 counted them node by node, and at every
node searched the recorded node starts from the front: on a stream of
1,000,000 entries (10,000 nodes) about 50 million steps a call, done twice,
under the stream's read lock, so an `XADD` to it waited. The count is now
two binary searches over the starts.

Dataset, one server (`--threads 4`, as the issue measured it): a fresh
stream `s` of 1,000,000 entries `f v`, loaded in pipelines of 1,000. Fresh,
not loaded from a snapshot: a loaded stream has no recorded starts until it
is written to, and its count was cheap already.

  xinfo        XINFO STREAM s from one connection, one call at a time: 20
               warm-up calls, then 200; the client's mean and p99 ms a call,
               and the server's microseconds a call (INFO commandstats)
  xadd_alone   redis-benchmark -c 1 -n 2000 XADD s * f v: the mean, p99
               and longest XADD, in ms
  xadd_beside  the same while another connection sends XINFO STREAM s back
               to back; the XINFO calls it made and their mean ms are shown

`radix_tree_keys` is `XINFO STREAM s`'s count after the load.

Gates, in the same session with fixed margins: `xinfo_srv_us` at most 0.05x
v1.2.2's, `xinfo_avg_ms` at most 0.1x v1.2.2's (the round trip from Python
bounds what can be seen) and at most 3x Redis's, `xadd_beside_p99_ms` at
most 0.2x v1.2.2's; `xinfo_beside_calls` at least 5 (the poller ran) and
`radix_tree_keys` exactly as recorded. The `xadd_alone` rows and the rest
are shown: an `XADD` on its own does not count nodes.
"""
import os
import re
import subprocess
import sys
import threading
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "lib"))
from suite import Suite, Config, EXACT, bound, info, scaled, vs_redis, vs_v1_2_2  # noqa: E402
from nodes import redis_tool  # noqa: E402
from probe import percentile  # noqa: E402

S = Suite("57-xinfo-stream-nodes", [Config("s1m", threads=4)])
WARM = 20
CALLS = 200
XADDS = 2000


def xinfo_server_us(c):
    stats = c.info("commandstats")
    s = stats.get("cmdstat_xinfo|stream") or stats.get("cmdstat_xinfo") or {}
    return s.get("usec_per_call", 0.0)


def xadds(port, n, poll=False):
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
                          "XADD", "s", "*", "f", "v"], capture_output=True, text=True, timeout=1200).stdout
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
    c = ctx.client()
    c.flushall()
    n = scaled(1_000_000)
    p = c.pipeline(transaction=False)
    for i in range(n):
        p.execute_command("XADD", "s", "*", "f", "v")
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
    ctx.emit("xinfo_srv_us", xinfo_server_us(c), "us", "lower", gate=vs_v1_2_2(0.05))
    ctx.emit("xinfo_avg_ms", sum(xs) / len(xs), "ms", "lower", gate=[vs_v1_2_2(0.1), vs_redis(3)])
    ctx.emit("xinfo_p99_ms", percentile(xs, 0.99), "ms", "lower", gate=info())

    m = scaled(XADDS, step=100)
    for name, poll in (("xadd_alone", False), ("xadd_beside", True)):
        r = xadds(ctx.port, m, poll)
        ctx.raw[name] = r
        ctx.emit(name + "_avg_ms", r["avg"], "ms", "lower", gate=info())
        ctx.emit(name + "_p99_ms", r["p99"], "ms", "lower", gate=vs_v1_2_2(0.2) if poll else info())
        ctx.emit(name + "_max_ms", r["max"], "ms", "lower", gate=info())
    ctx.emit("xinfo_beside_calls", r["polls"], "calls", "higher", gate=bound(min=5))
    ctx.emit("xinfo_beside_avg_ms", r["poll_avg_ms"], "ms", "lower", gate=info())


if __name__ == "__main__":
    sys.exit(S.main())
