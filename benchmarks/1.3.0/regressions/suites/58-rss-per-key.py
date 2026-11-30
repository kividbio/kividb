#!/usr/bin/env python3
"""Resident memory against used_memory for string datasets (#1102).

#1102's datasets: values of 4 KB (and of 1.5 to 12 KB) under keys `k:<n>`,
beside as many 16-byte values under keys `e:<n>` (an etag a value), as a
flags cache keeps them. What is measured is what the process holds (VmRSS)
for what it has allocated (INFO `used_memory`), after the load, on a fresh
server.

Transparent huge pages are off for the process by default (`disable-thp
yes`, as in Redis), and mimalloc, the allocator of the builds with Lua, asks
for none: a huge page partly in use is resident whole. The host here has
`transparent_hugepage/enabled` = `madvise`; the suite does not change it.
Values of 2 KiB to 26 KB are in KiviDB's slabs, at most 2.5 % over their
size, in both builds.

Configurations (each a fresh server, `--threads 4`; the `full-*` ones the
`lua,tls` builds, mimalloc; the others the default build, glibc):

  idle          nothing loaded
  10k-4k        10,000 values of 4,096 bytes and 10,000 of 16
  10k-mixed     10,000 values of 1,536 to 12,288 bytes (seeded, uniform)
                and 10,000 of 16
  50k-4k        50,000 of 4,096 and 50,000 of 16
  200k-4k       200,000 of 4,096 and 200,000 of 16
  10k-mixed-conns  10k-mixed, then 3 rounds of 500 connections opened at
                once, 20 `GET`s of random `k:` keys sent on each, every
                reply read, and all of them closed: the server's buffers for
                them are freed, and what the allocator gives back of them is
                what the reading 3 s later shows
  full-...      the same six on the `lua,tls` builds

The values are written with `SET`, 500 a pipeline, from one connection;
VmRSS is read 3 s after the last reply (after the connections close, for
`10k-mixed-conns`).

  rss_mb         VmRSS, MiB
  used_mb        INFO used_memory, MiB
  rss_over_used  VmRSS / used_memory (not for idle)

Gates (the candidate). The data configurations: `rss_over_used` within 5 %
of recorded, and for the `full-*` ones keeping at least 60 % of the recorded
gain over v1.2.2, measured in the same session; `rss_mb` at most 1.1x
Redis's in the same session. The 10 % is the idle difference: KiviDB's
binary keeps about 4 to 6 MiB more of its own pages resident than Redis's,
which at 10,000 keys of 1.5 to 12 KB is all that separates them
(`full-10k-mixed`: 87.1 against 86.9 MiB when recorded). `*-conns`: `rss_mb`
within 10 % (or 4 MiB) of recorded instead, Redis's shown: the `lua,tls`
build keeps the pages mimalloc has not purged yet (it purges a range a
second after it is freed, when it is next called into). idle: `rss_mb`
within 10 % (or 2 MiB) of recorded; it is mostly the binary's own pages,
which `used_memory` does not count, and Redis's is shown. `used_mb` is
shown. Recorded on a Standard_D4s_v5 (Ubuntu 24.04,
`transparent_hugepage/enabled` = `madvise`).
"""
import os
import random
import socket
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "lib"))
from suite import Suite, Config, rel, info, vs_redis, scaled, KEEP_IMPROVEMENT  # noqa: E402
from rss import vmrss_mib, smaps_mib, MIB  # noqa: E402

DATASETS = {
    "idle": None,
    "10k-4k": (10_000, (4096, 4096)),
    "10k-mixed": (10_000, (1536, 12288)),
    "50k-4k": (50_000, (4096, 4096)),
    "200k-4k": (200_000, (4096, 4096)),
    "10k-mixed-conns": (10_000, (1536, 12288)),
}
CONNS, CONN_GETS, CONN_ROUNDS = 500, 20, 3
CRLF = b"\r\n"
S = Suite("58-rss-per-key",
          [Config(name, threads=4) for name in DATASETS]
          + [Config("full-" + name, threads=4, lua=True) for name in DATASETS])
PIPELINE = 500


def load(c, n, sizes, prefix, seed):
    rng = random.Random(seed)
    lo, hi = sizes
    pipe = c.pipeline(transaction=False)
    for i in range(1, n + 1):
        size = lo if lo == hi else rng.randint(lo, hi)
        pipe.set(b"%s%d" % (prefix, i), b"x" * size)
        if i % PIPELINE == 0:
            pipe.execute()
    pipe.execute()


def recv_bulks(s, count):
    """Read `count` bulk-string replies, every one of them whole."""
    buf = b""
    got = 0
    while got < count:
        nl = buf.find(CRLF)
        if nl < 0:
            more = s.recv(1 << 16)
            if not more:
                raise RuntimeError("connection closed")
            buf += more
            continue
        assert buf[:1] == b"$", buf[:20]
        need = nl + 2 + int(buf[1:nl]) + 2
        while len(buf) < need:
            more = s.recv(1 << 16)
            if not more:
                raise RuntimeError("connection closed")
            buf += more
        buf = buf[need:]
        got += 1


def connections(port, n, seed):
    rng = random.Random(seed)
    for _ in range(CONN_ROUNDS):
        socks = [socket.create_connection(("127.0.0.1", port), timeout=60) for _ in range(CONNS)]
        for s in socks:
            req = b"".join(b"*2" + CRLF + b"$3" + CRLF + b"GET" + CRLF + b"$%d" % len(k) + CRLF + k + CRLF
                           for k in (b"k:%d" % rng.randint(1, n) for _ in range(CONN_GETS)))
            s.sendall(req)
        for s in socks:
            recv_bulks(s, CONN_GETS)
        for s in socks:
            s.close()


@S.run
def run(ctx):
    name = ctx.config.name
    full = name.startswith("full-")
    ds = name[len("full-"):] if full else name
    c = ctx.client()
    c.ping()
    t0 = time.time()
    if DATASETS[ds]:
        n, sizes = DATASETS[ds]
        n = scaled(n, step=1000)
        load(c, n, sizes, b"k:", 1102)
        load(c, n, (16, 16), b"e:", 1103)
        ctx.raw["shape"] = {"keys": c.dbsize(), "load_s": round(time.time() - t0, 1)}
        if ds.endswith("-conns"):
            connections(ctx.port, n, 1104)
    time.sleep(3)
    used = int(c.info("memory")["used_memory"])
    rss = vmrss_mib(ctx.pid)
    ctx.raw["smaps"] = smaps_mib(ctx.pid)
    ctx.raw["info_memory"] = {k: v for k, v in c.info("memory").items()
                              if k.startswith(("used_memory", "value_slab", "mem_frag"))}
    ctx.emit("used_mb", used / MIB, "MiB", "lower", gate=info())
    if DATASETS[ds] is None:
        ctx.emit("rss_mb", rss, "MiB", "lower", gate=rel(10, abs=2))
        return
    conns = ds.endswith("-conns")
    # After the connections, the full builds keep what mimalloc has not
    # purged yet (it purges when next called into): shown against Redis,
    # gated against the recording.
    ctx.emit("rss_mb", rss, "MiB", "lower", gate=rel(10, abs=4) if conns else vs_redis(1.1))
    gates = [rel(5)]
    if full:
        gates.append(KEEP_IMPROVEMENT)
    ctx.emit("rss_over_used", rss * MIB / used, "x", "lower", gate=gates)


if __name__ == "__main__":
    sys.exit(S.main())
