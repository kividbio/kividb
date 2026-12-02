#!/usr/bin/env python3
"""Sparse HLL workloads for measure.sh's WORKLOADS=hll, in RESP.

  hll_sparse_gen.py <dir>

Writes into <dir>. Each -warm file loads the HLLs with PFADD; the measured
file sends:

  SP-ADD1-<n>      PFADD of one element that raises a register, over HLLs
                   of n elements (10, 100, 1000)
  SP-NOOP          PFADD of an element already there, over HLLs of 100
  SP-B<n>          PFADD of n new elements (10, 100, 1000) to HLLs of 100
  SP-PROMOTE       PFADD of 1,000 new elements to each of 1,000 HLLs of 1,000
  SP-COUNT-STALE   PFCOUNT of 5,000 HLLs of 100, none of them counted yet
  SP-COUNT-CACHED  PFCOUNT of one HLL of 100, its count cached
  SP-MERGE         PFMERGE of two HLLs of 100 into a new key
  SP-MERGE-MIXED   the same with one source a dense HLL of 100,000

Elements are chosen in Redis's hash space. The server writes `redis` on a
build without `redis-sparse`, so the same stream measures dense there.
"""
import itertools
import random
import sys

P = 14
REGISTERS = 1 << P
MASK = (1 << 64) - 1
M = 0xC6A4A7935BD1E995


def position(e):
    h = (0xADC83B19 ^ (len(e) * M)) & MASK
    end = len(e) - len(e) % 8
    for i in range(0, end, 8):
        k = int.from_bytes(e[i : i + 8], "little") * M & MASK
        k ^= k >> 47
        h ^= k * M & MASK
        h = h * M & MASK
    if end < len(e):
        h ^= int.from_bytes(e[end:], "little")
        h = h * M & MASK
    h ^= h >> 47
    h = h * M & MASK
    h ^= h >> 47
    v = (h >> P) | (1 << (64 - P))
    return h & (REGISTERS - 1), (v & -v).bit_length()


def resp(*args):
    out = [b"*%d\r\n" % len(args)]
    for a in args:
        out.append(b"$%d\r\n%s\r\n" % (len(a), a))
    return b"".join(out)


def elements(key, size):
    return [b"%s:%d" % (key, i) for i in range(size)]


def load(keys, size):
    return b"".join(resp(b"PFADD", k, *elements(k, size)) for k in keys)


def changing(key, size, need):
    regs = {}
    for e in elements(key, size):
        i, r = position(e)
        regs[i] = max(regs.get(i, 0), r)
    found = []
    for j in itertools.count():
        e = b"%s:c%d" % (key, j)
        i, r = position(e)
        if r > regs.get(i, 0):
            regs[i] = r
            found.append(e)
            if len(found) == need:
                return found


def write(out, op, warm, measured):
    with open("%s/%s-warm" % (out, op), "wb") as f:
        f.write(warm)
    with open("%s/%s" % (out, op), "wb") as f:
        f.write(measured)


def main():
    out = sys.argv[1]
    for size, nkeys, n in ((10, 10000, 20000), (100, 2000, 20000), (1000, 200, 4000)):
        keys = [b"k%d:%d" % (size, i) for i in range(nkeys)]
        per = n // nkeys
        adds = {k: changing(k, size, per) for k in keys}
        measured = b"".join(resp(b"PFADD", keys[i % nkeys], adds[keys[i % nkeys]][i // nkeys]) for i in range(n))
        write(out, "SP-ADD1-%d" % size, load(keys, size), measured)

    keys = [b"k:%d" % i for i in range(2000)]
    rng = random.Random(1)
    noop = b"".join(resp(b"PFADD", keys[i % 2000], b"%s:%d" % (keys[i % 2000], rng.randrange(100))) for i in range(20000))
    write(out, "SP-NOOP", load(keys, 100), noop)

    for batch, n in ((10, 20000), (100, 2000), (1000, 1000)):
        nkeys = min(2000, n)
        keys = [b"b%d:%d" % (batch, i) for i in range(nkeys)]
        fresh = itertools.count()
        measured = b"".join(
            resp(b"PFADD", keys[i % nkeys], *(b"n:%d" % next(fresh) for _ in range(batch))) for i in range(n)
        )
        write(out, "SP-B%d" % batch, load(keys, 100), measured)

    keys = [b"p:%d" % i for i in range(1000)]
    fresh = itertools.count()
    measured = b"".join(resp(b"PFADD", k, *(b"q:%d" % next(fresh) for _ in range(1000))) for k in keys)
    write(out, "SP-PROMOTE", load(keys, 1000), measured)

    keys = [b"s:%d" % i for i in range(5000)]
    write(out, "SP-COUNT-STALE", load(keys, 100), b"".join(resp(b"PFCOUNT", k) for k in keys))
    write(out, "SP-COUNT-CACHED", load([b"c"], 100) + resp(b"PFCOUNT", b"c"), resp(b"PFCOUNT", b"c") * 20000)

    sources = load([b"s1", b"s2"], 100)
    dense = b"".join(resp(b"PFADD", b"h", *(b"h:%d" % j for j in range(i, i + 1000))) for i in range(0, 100000, 1000))
    write(out, "SP-MERGE", sources, b"".join(resp(b"PFMERGE", b"m:%d" % i, b"s1", b"s2") for i in range(5000)))
    write(out, "SP-MERGE-MIXED", sources + dense, b"".join(resp(b"PFMERGE", b"m:%d" % i, b"s1", b"h") for i in range(5000)))


main()
