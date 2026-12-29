#!/usr/bin/env python3
"""The probabilistic types on one key (docs/PERFORMANCE.md, "Probabilistic
types on one key"): commands a second of `CMS`, `TOPK`, `CF` and `TDIGEST`
commands against Redis 8.10.2's `redisbloom.so`.

One key of each type (`CMS.INITBYDIM cms 2000 5`, `TOPK.RESERVE tk 100`,
`CF.RESERVE cf 100000000`, `TDIGEST.CREATE td`), then `redis-benchmark -P 16
-c 50` of one command at a time for SECONDS, the rate of the last progress
line, the median of ROUNDS rounds (a fixed time, not a count: a count of 10^6
is under a second here):

  CMS.INCRBY cms item 1        CMS.QUERY cms item
  TOPK.ADD tk item             TOPK.QUERY tk item
  CF.ADD cf item:<random>      CF.EXISTS cf item
  TDIGEST.ADD td 1.5           TDIGEST.QUANTILE td 0.5

`CF.ADD` is of a random item (`-r 100000000`), not of one item: a cuckoo
filter takes one item 125 times before it answers `Maximum expansions
reached` (Redis's `redisbloom.so` and KiviDB alike), and `redis-benchmark`
stops at the first error reply.

The candidate runs `--threads 2` (the default worker count on a
`Standard_D4s_v5`, half of its CPUs); Redis runs one thread and loads the
module named by REGRESS_REDISBLOOM_SO (`redisbloom.so` of the `redis:8.10.2`
image, as the `rejson.so` and `redisearch.so` of suites 28, 41 and 45); without
it Redis's rows are left out and the rows against Redis are not judged.
v1.2.2 has no such commands and does not run. The load generator, `redis-benchmark`
7.0.x of Ubuntu's `redis-tools` or the Redis build's, shares the VM (4 vCPUs).

Gates: a rate within 10 % of recorded (on a host of the same VM size, the recorded
rate is scaled by the host speed the other suites of a run measure) and, against
Redis in the same session, at most the factor of MAX_X (what the recorded run
measured, with 5 to 15 % to spare): `TOPK.ADD` at most 1.5 times slower, the
others within 20 % of Redis's rate or better. The table in docs/PERFORMANCE.md is of
2026-11-19 and its figures differ from this suite's recorded run, which is on this
suite's method (a fixed time, 3 rounds, `CF.ADD` of random items): the candidate
`CMS.INCRBY` is level with Redis here (the table says +15 %), `TOPK.ADD` 25 % behind
(the table says 37 %), and `CF.ADD` level (the table says 48 % behind, of one item).
"""
import os
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "lib"))
from suite import Suite, Config, THROUGHPUT, vs_redis, median, scaled  # noqa: E402
from nodes import Nodes, redis_benchmark_for  # noqa: E402

S = Suite("62-probabilistic-types", [
    Config("one-key", threads=2, engines=("candidate", "redis"), self_hosted=True),
])
SECONDS = 8
ROUNDS = 3
BLOOM = os.environ.get("REGRESS_REDISBLOOM_SO", "")

# row -> (setup command, redis-benchmark arguments after -P 16 -c 50, max x of Redis)
ROWS = [
    ("cms_incrby", ["CMS.INITBYDIM", "cms", "2000", "5"], ["CMS.INCRBY", "cms", "item", "1"]),
    ("cms_query", None, ["CMS.QUERY", "cms", "item"]),
    ("topk_add", ["TOPK.RESERVE", "tk", "100"], ["TOPK.ADD", "tk", "item"]),
    ("topk_query", None, ["TOPK.QUERY", "tk", "item"]),
    ("cf_add", ["CF.RESERVE", "cf", "100000000"], ["-r", "100000000", "CF.ADD", "cf", "item:__rand_int__"]),
    ("cf_exists", ["CF.ADD", "cf", "item"], ["CF.EXISTS", "cf", "item"]),
    ("tdigest_add", ["TDIGEST.CREATE", "td"], ["TDIGEST.ADD", "td", "1.5"]),
    ("tdigest_quantile", None, ["TDIGEST.QUANTILE", "td", "0.5"]),
]
# The factor against Redis (Redis's rate over the candidate's) each row may be at most: what
# the recorded run measured (0.97, 0.99, 1.33, 1.07, 1.01, 0.91, 1.04, 0.97) with 5-15 % to spare.
MAX_X = {"cms_incrby": 1.1, "cms_query": 1.15, "topk_add": 1.5, "topk_query": 1.2, "cf_add": 1.15,
         "cf_exists": 1.05, "tdigest_add": 1.2, "tdigest_quantile": 1.1}


@S.run
def run(ctx):
    if ctx.engine == "redis" and not BLOOM:
        ctx.log("REGRESS_REDISBLOOM_SO is not set: Redis's rows are left out")
        return
    secs = SECONDS if float(os.environ.get("SCALE", "1") or 1) == 1 else 2
    args = ["--loadmodule", BLOOM] if ctx.engine == "redis" else []
    with Nodes(ctx) as ns:
        node = ns.start(args=args, threads=2 if ctx.engine == "candidate" else 0)
        c = node.client()
        for name, setup, bench in ROWS:
            if setup:
                c.execute_command(*setup)
            rates = []
            for _ in range(ROUNDS):
                rates.append(redis_benchmark_for(node.port, secs, ["-P", "16", "-c", "50"] + bench))
            rate = median(rates)
            if not rate:
                raise RuntimeError("%s: redis-benchmark printed no rate (%s)" % (name, bench))
            gate = [THROUGHPUT]
            if name in MAX_X:
                gate.append(vs_redis(MAX_X[name]))
            ctx.emit("%s_per_s" % name, rate, "cmds/s", "higher", gate=gate, samples=rates)


if __name__ == "__main__":
    sys.exit(S.main())
