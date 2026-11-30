#!/usr/bin/env python3
"""#1111: ZREMRANGEBYLEX on a sorted set whose members share one score finds
its range through the index.

A sorted set past `zset-max-listpack-entries` keeps its order in a counted
B+tree (`src/counted_btree.rs`). When every member is at one score, the
order is the members' own, so a lex range is two ranks, each found by a walk
down the tree, and `ZREMRANGEBYLEX` takes out the members between them: its
cost is the walks and the members removed, whatever the set holds (`ZRANGEBYLEX`
and `ZLEXCOUNT` read such a range the same way, #875 and #1014). A set of
mixed scores is compared member by member, as before.

Dataset, one server per configuration (`--threads 2`): a sorted set `z` of N
members (`membr:<8 digits>`, all at score 0, loaded by ZADDs of 1,000),
N = 10,000, 100,000 and 1,000,000.

Cases, each over one connection, one call at a time (3 rounds, the median of
the rounds; after a warm-up), a member picked from the middle half, the
same ones on every engine:

  empty     ZREMRANGEBYLEX z (<member i> (<member i+1>: a range between
            two neighbours, nothing removed (reply 0)
  remove10  ZREMRANGEBYLEX z [<member i> [<member i+9>: ten members removed
            (reply 10), then put back by one ZADD, which is not timed

Each emits `<case>_us`, the client's wall time of a ZREMRANGEBYLEX call
(round trip included), and `<case>_srv_us`, the server's own microseconds a
call (INFO commandstats `cmdstat_zremrangebylex`, reset before each round).
`bad_replies` counts ZREMRANGEBYLEX replies other than 0 / 10; `zcard` and
`zcard_after` are the set's size after the load and after the cases.

Gates: `bad_replies` exactly 0 and `zcard` / `zcard_after` exact. At 100,000
and 1,000,000 members, `empty_us` and `remove10_us` (the client's wall time)
against v1.2.2's in the same session, with a fixed floor of how many times
faster the candidate must be (no recorded value is involved), and at most 2x
Redis's: a call's wall time carries about 45 us of round trip and client,
which bounds the gain that can be seen; each floor is a third of the
smallest gain seen in three runs on a D4s_v5, rounded down. Shown, not
gated: the server-time rows (the candidate's calls take a few microseconds
against a server clock in whole microseconds) and every row at 10,000.
"""
import os
import random
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "lib"))
from suite import (Suite, Config, EXACT, info, vs_redis, vs_v1_2_2, median, scaled)  # noqa: E402

S = Suite("59-zremrangebylex", [
    Config("n10k", threads=2),
    Config("n100k", threads=2),
    Config("n1m", threads=2),
])
SIZES = {"n10k": 10_000, "n100k": 100_000, "n1m": 1_000_000}
# Calls a round: v1.2.2's calls at a million members cost milliseconds.
CALLS = {"n10k": 1000, "n100k": 300, "n1m": 100}
ROUNDS = 3
CASES = ["empty", "remove10"]

# Wall-time floors: the candidate's call at least this many times faster than
# v1.2.2's in the same session (see the notes above).
FLOORS = {
    "n100k": {"empty": 4, "remove10": 4},
    "n1m": {"empty": 40, "remove10": 40},
}


def member(i):
    return "membr:%08d" % i


def load(c, n):
    for lo in range(0, n, 1000):
        hi = min(lo + 1000, n)
        c.zadd("z", {member(i): 0 for i in range(lo, hi)})


def server_usec(c):
    s = c.info("commandstats").get("cmdstat_zremrangebylex", {})
    return s.get("calls", 0), s.get("usec", 0)


def gates_for(cfg, case):
    floor = FLOORS.get(cfg, {}).get(case)
    if floor is None:
        return info()
    return [vs_v1_2_2(1.0 / floor), vs_redis(2)]


def one_round(c, case, picks):
    """One round of `case`: the wall microseconds of each ZREMRANGEBYLEX, and
    how many replies were not the expected count."""
    walls, bad = [], 0
    for i in picks:
        if case == "empty":
            args = ["ZREMRANGEBYLEX", "z", "(" + member(i), "(" + member(i + 1)]
            want = 0
        else:
            args = ["ZREMRANGEBYLEX", "z", "[" + member(i), "[" + member(i + 9)]
            want = 10
        t = time.perf_counter()
        got = c.execute_command(*args)
        walls.append((time.perf_counter() - t) * 1e6)
        bad += got != want
        if case == "remove10":
            c.zadd("z", {member(k): 0 for k in range(i, i + 10)})
    return walls, bad


@S.run
def run(ctx):
    c = ctx.client()
    c.flushall()
    cfg = ctx.config.name
    n = scaled(SIZES[cfg], step=100)
    t0 = time.perf_counter()
    load(c, n)
    ctx.raw["load_s"] = round(time.perf_counter() - t0, 1)
    encoding = c.object("encoding", "z")
    ctx.raw["encoding"] = encoding.decode() if isinstance(encoding, bytes) else encoding
    ctx.emit("zcard", c.zcard("z"), "members", "higher", gate=EXACT)
    calls = CALLS[cfg] if n == SIZES[cfg] else 100
    rng = random.Random(1111)
    # Members in the middle half, the same ones on every engine.
    picks = [n // 4 + rng.randrange(max(n // 2 - 10, 1)) for _ in range(calls)]
    bad = 0
    ctx.raw["cases"] = {}
    for case in CASES:
        _, wrong = one_round(c, case, picks[:min(len(picks), 20)])
        bad += wrong
        rounds, server = [], []
        for _ in range(ROUNDS):
            c.config_resetstat()
            walls, wrong = one_round(c, case, picks)
            bad += wrong
            rounds.append(sum(walls) / len(walls))
            done, usec = server_usec(c)
            server.append(usec / done if done else 0.0)
        ctx.raw["cases"][case] = {"wall_us": rounds, "server_us": server}
        ctx.emit(case + "_us", median(rounds), "us", "lower", gate=gates_for(cfg, case),
                 samples=rounds)
        ctx.emit(case + "_srv_us", median(server), "us", "lower", gate=info(), samples=server)
    ctx.emit("zcard_after", c.zcard("z"), "members", "higher", gate=EXACT)
    ctx.emit("bad_replies", bad, "replies", "lower", gate=EXACT)


if __name__ == "__main__":
    sys.exit(S.main())
