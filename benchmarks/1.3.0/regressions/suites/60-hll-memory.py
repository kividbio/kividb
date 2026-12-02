#!/usr/bin/env python3
"""#1120: memory of small HyperLogLogs, kept sparse as Redis keeps them.

KEYS HLLs (10,000) of N elements each, N = 1, 10 and 100, one PFADD of N
elements a key, pipelined, on a fresh server for each N (a configuration
each): after a FLUSHALL the key index keeps its size, and the next N would
measure less. Keys are `hll:<8 digits>`, elements `u:<n>`. The
candidate runs `hll-write-format redis-sparse` (CONFIG SET), v1.2.2 `redis`
(it writes every HLL dense, 12,304 bytes), Redis its defaults
(`hll-sparse-max-bytes 3000`).

  bytes_per_hll_<n>  growth of used_memory over the load / keys
  rss_per_hll_<n>    growth of VmRSS (settled 3 s) / keys
  usage_<n>          MEMORY USAGE of the first key
  strlen_<n>         STRLEN of the first key: the encoded HLL
  encoding_<n>       PFDEBUG ENCODING of the first key: 1 sparse, 2 dense
  count_<n>          PFCOUNT of the first key

Gates (the candidate): `bytes_per_hll` within 5 % (or 1 B) of recorded, at
most Redis's (0.66-0.68x in a preview run) and 0.1x v1.2.2's in the same
session; `strlen` as recorded and at most Redis's (the same bytes);
`encoding` sparse at every size; `count` as recorded. RSS and MEMORY USAGE
are shown.
"""
import os
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "lib"))
from suite import Suite, Config, EXACT, bound, info, rel, scaled, vs_redis, vs_v1_2_2  # noqa: E402
from rss import vmrss_mib, MIB  # noqa: E402

S = Suite("60-hll-memory", [Config("n1", threads=2), Config("n10", threads=2), Config("n100", threads=2)])
SIZES = {"n1": 1, "n10": 10, "n100": 100}
KEYS = 10_000
FORMATS = {"candidate": "redis-sparse", "v1_2_2": "redis"}
ENCODINGS = {"sparse": 1, "dense": 2}


def load(c, keys, n):
    p = c.pipeline(transaction=False)
    for k in range(keys):
        p.execute_command("PFADD", "hll:%08d" % k, *["u:%d" % (k * 1000 + j) for j in range(n)])
        if k % 500 == 499:
            p.execute()
    p.execute()


@S.run
def run(ctx):
    c = ctx.client()
    if ctx.engine in FORMATS:
        c.config_set("hll-write-format", FORMATS[ctx.engine])
    n = SIZES[ctx.config.name]
    keys = scaled(KEYS, step=100)
    u0 = c.info("memory")["used_memory"]
    r0 = vmrss_mib(ctx.pid) * MIB
    t = time.perf_counter()
    load(c, keys, n)
    secs = time.perf_counter() - t
    time.sleep(3)
    u1 = c.info("memory")["used_memory"]
    r1 = vmrss_mib(ctx.pid) * MIB
    assert c.dbsize() == keys, (c.dbsize(), keys)
    first = "hll:%08d" % 0
    enc = c.execute_command("PFDEBUG", "ENCODING", first)
    enc = enc.decode() if isinstance(enc, bytes) else enc
    ctx.emit("bytes_per_hll_%d" % n, (u1 - u0) / float(keys), "B", "lower",
             gate=[rel(5, abs=1), vs_redis(1), vs_v1_2_2(0.1)])
    ctx.emit("rss_per_hll_%d" % n, (r1 - r0) / float(keys), "B", "lower", gate=info())
    ctx.emit("usage_%d" % n, int(c.execute_command("MEMORY", "USAGE", first)), "B", "lower", gate=info())
    ctx.emit("strlen_%d" % n, c.strlen(first), "B", "lower", gate=[EXACT, vs_redis(1)])
    ctx.emit("encoding_%d" % n, ENCODINGS.get(enc, 0), "code", "lower", gate=bound(eq=1))
    ctx.emit("count_%d" % n, c.pfcount(first), "elements", "higher", gate=EXACT)
    ctx.emit("load_%d_s" % n, secs, "s", "lower", gate=info())


if __name__ == "__main__":
    sys.exit(S.main())
