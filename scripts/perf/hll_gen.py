#!/usr/bin/env python3
"""Commands for measure.sh's WORKLOADS=hll, in RESP, for `redis-cli --pipe`.

  hll_gen.py <dir> <n> <nbig> <redis|legacy>

Writes into <dir>. Each -warm file loads two HLLs, h and h2, of 100,000
elements each (dense in either format and under any sparse limit), then sends
some of the commands measured:

  PFADD-CHANGE    PFADD h <a new element>, each one raising a register of h:
                  found with the server's hash for the format, so every
                  command writes the value
  PFADD-NOOP      PFADD h <an element h holds>
  PFADD-10        PFADD h <10 new elements>
  PFADD-100       PFADD h <100 new elements>
  PFCOUNT-CACHED  PFCOUNT h, its cached count valid
  PFADD-PFCOUNT   nbig pairs: PFADD h as in PFADD-CHANGE, then PFCOUNT h,
                  which counts again
  PFMERGE         nbig of PFMERGE h h2
"""
import itertools
import random
import sys

LOAD = 100000
P = 14
REGISTERS = 1 << P
MASK = (1 << 64) - 1
M = 0xC6A4A7935BD1E995


def redis_position(e):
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


def legacy_position(e):
    h = 0xCBF29CE484222325
    for b in e:
        h = (h ^ b) * 0x100000001B3 & MASK
    h ^= h >> 33
    h = h * 0xFF51AFD7ED558CCD & MASK
    h ^= h >> 33
    h = h * 0xC4CEB9FE1A85EC53 & MASK
    h ^= h >> 33
    rest = h << P & MASK
    return h >> (64 - P), min(65 - rest.bit_length(), 63)


def resp(*args):
    out = [b"*%d\r\n" % len(args)]
    for a in args:
        out.append(b"$%d\r\n%s\r\n" % (len(a), a))
    return b"".join(out)


def main():
    out, n, nbig, fmt = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), sys.argv[4]
    position = redis_position if fmt == "redis" else legacy_position

    held = [b"e:%d" % i for i in range(LOAD)]
    load = []
    for key, prefix in ((b"h", b"e"), (b"h2", b"f")):
        for i in range(0, LOAD, 1000):
            load.append(resp(b"PFADD", key, *(b"%s:%d" % (prefix, j) for j in range(i, i + 1000))))
    load = b"".join(load)
    registers = bytearray(REGISTERS)
    for e in held:
        i, r = position(e)
        registers[i] = max(registers[i], r)

    def changing():
        regs = bytearray(registers)
        for i in itertools.count():
            e = b"c:%d" % i
            j, r = position(e)
            if r > regs[j]:
                regs[j] = r
                yield e

    def write(op, warm, measured):
        with open("%s/%s-warm" % (out, op), "wb") as f:
            f.write(load)
            f.writelines(warm)
        with open("%s/%s" % (out, op), "wb") as f:
            f.writelines(measured)

    def times(k, make):
        return (make() for _ in range(k))

    c = changing()
    pfadd = lambda: resp(b"PFADD", b"h", next(c))
    write("PFADD-CHANGE", times(2000, pfadd), times(n, pfadd))

    rng = random.Random(1)
    noop = lambda: resp(b"PFADD", b"h", held[rng.randrange(LOAD)])
    write("PFADD-NOOP", times(2000, noop), times(n, noop))

    for k in (10, 100):
        fresh = itertools.count()
        many = lambda: resp(b"PFADD", b"h", *(b"n:%d" % next(fresh) for _ in range(k)))
        write("PFADD-%d" % k, times(2000, many), times(n, many))

    count = lambda: resp(b"PFCOUNT", b"h")
    write("PFCOUNT-CACHED", times(2000, count), times(n, count))

    c = changing()
    pair = lambda: resp(b"PFADD", b"h", next(c)) + resp(b"PFCOUNT", b"h")
    write("PFADD-PFCOUNT", times(20, pair), times(nbig, pair))

    merge = lambda: resp(b"PFMERGE", b"h", b"h2")
    write("PFMERGE", times(20, merge), times(nbig, merge))


main()
