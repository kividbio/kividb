"""Make tests/fixtures/redis-8.12.2.rdb and what a test expects of it.

usage: make_fixture.py PORT OUTDIR   (PORT: a redis:8.12.2 started with
--enable-debug-command yes)
Writes OUTDIR/redis-8.12.2.json; the server's own dump.rdb, saved at the
end, is redis-8.12.2.rdb.
"""
import json
import random
import sys

import redis

port, out = int(sys.argv[1]), sys.argv[2]
r = redis.Redis(port=port)
r.flushall()
FAR = 4102444800000
random.seed(1108)

r.set("plain", "a string")
r.config_set("bitmap-default-roaring", "yes")
r.setbit("bm:sparse", 7, 1)
r.setbit("bm:sparse", 100, 1)
pipe = r.pipeline()
for base in range(0, 500_000, 100_000):
    for i in range(base, base + 5000):
        pipe.setbit("bm:runs", i, 1)
for i in range(10, 2001):
    pipe.setbit("bm:run1", i, 1)
for i in range(0, 65536, 3):
    pipe.setbit("bm:bitset", i, 1)
for _ in range(300):
    pipe.setbit("bm:array", random.randrange(0, 5_000_000), 1)
pipe.execute()
r.setbit("bm:empty", 5, 1)
r.setbit("bm:empty", 5, 0)
r.setbit("bm:zero", 1000, 0)
r.setbit("bm:far", 100_000_000, 1)
r.setbit("bm:far", 0, 1)
r.config_set("bitmap-default-roaring", "no")
r.set("bm:conv", b"\xffhello\x00\x01")
r.config_set("bitmap-default-roaring", "yes")
r.setbit("bm:conv", 3, 0)
r.execute_command("BITFIELD", "bm:field", "SET", "u16", 40, 0xABCD)
r.bitop("OR", "bm:op", "bm:sparse", "bm:array")
r.bitop("NOT", "bm:not", "bm:sparse")
r.setbit("bm:ttl", 9, 1)
r.pexpireat("bm:ttl", FAR)
r.config_set("bitmap-default-roaring", "no")

# Hashes in template form: HIMPORT (default settings), and by the
# template thresholds, small (listpack) and large (array).
r.execute_command("HIMPORT", "PREPARE", "user", "name", "age", "city")
r.execute_command("HIMPORT", "SET", "tmpl:alice", "user", "alice", 30, "paris")
r.execute_command("HIMPORT", "SET", "tmpl:bob", "user", "bob", 41, "oslo")
r.config_set("hash-min-template-entries", "2")
r.config_set("hash-max-template-entries", "1000")
r.hset("tmpl:big", mapping={f"field{i}": "v" * 70 + str(i) for i in range(20)})
r.config_set("hash-min-template-entries", "0")
r.hset("hash:plain", mapping={"a": 1})

# Arrays.
r.execute_command("ARSET", "arr:mixed", 0, "zero")
r.execute_command("ARSET", "arr:mixed", 1, 3.5)
r.execute_command("ARSET", "arr:mixed", 2, -12)
r.execute_command("ARSET", "arr:mixed", 3, "5.0")
r.execute_command("ARSET", "arr:mixed", 4, "-0.0")
r.execute_command("ARSET", "arr:mixed", 5, "1e10")
r.execute_command("ARSET", "arr:mixed", 6, "a longer string value")
r.execute_command("ARSET", "arr:mixed", 1_000_000_000_000, "far")
r.execute_command("ARINSERT", "arr:inserted", "x")
r.execute_command("ARINSERT", "arr:inserted", "y")
for v in "abcd":
    r.execute_command("ARRING", "arr:ring", 3, v)

# A key kept from eviction.
r.set("blessed", "v")
r.execute_command("BLESS", "SET", "blessed", "NO-EVICT")

# Some containers become runs only when loaded: reload, then save.
r.execute_command("DEBUG", "RELOAD")
r.save()

exp = {"bitmaps": {}, "hashes": {}, "arrays": {}, "commands": [], "dumps": {}}
for key in sorted(k.decode() for k in r.keys("bm:*")):
    raw = r.execute_command("DEBUG", "BITMAP-RAW", key)
    runs, start = [], None
    for i, b in enumerate(raw):
        if b == 0 and start is None:
            continue
        if b == 0xFF and start is not None:
            continue
        for k in range(8):
            n = i * 8 + k
            on = b & (0x80 >> k)
            if on and start is None:
                start = n
            if not on and start is not None:
                runs.append([start, n - 1])
                start = None
    if start is not None:
        runs.append([start, len(raw) * 8 - 1])
    fnv = 0xcbf29ce484222325
    for b in raw:
        fnv = ((fnv ^ b) * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
    exp["bitmaps"][key] = {"len": len(raw), "count": sum(e - s + 1 for s, e in runs),
                           "fnv1a64": f"{fnv:016x}", "runs": runs[:8],
                           "pexpiretime": r.pexpiretime(key)}
for key in sorted(k.decode() for k in r.keys("tmpl:*")):
    exp["hashes"][key] = {f.decode(): v.decode() for f, v in r.hgetall(key).items()}
for key in sorted(k.decode() for k in r.keys("arr:*")):
    items = r.execute_command("ARSCAN", key, 0, 2**63 - 1)
    exp["arrays"][key] = {
        "items": [[int(i), v.decode()] for i, v in
                  (items if items and isinstance(items[0], list) else zip(items[::2], items[1::2]))],
        "next": r.execute_command("ARNEXT", key),
    }

cmds = []
for key in exp["bitmaps"]:
    for off in (0, 3, 7, 9, 100, 101, 4999, 65535, 100_000_000):
        cmds.append(["GETBIT", key, off])
    cmds += [
        ["BITCOUNT", key],
        ["BITCOUNT", key, 1, 3],
        ["BITCOUNT", key, 5, 200, "BIT"],
        ["BITPOS", key, 1],
        ["BITPOS", key, 0],
        ["BITPOS", key, 1, 2, -1],
        ["BITPOS", key, 0, 0, 100, "BIT"],
        ["BITRANGEINTARRAY", key, 0, -1, "LIMIT", 20],
        ["BITRANGEINTARRAY", key, 0, 300, "BIT"],
        ["BITRANGEINTARRAY", key, 0, 40, "BIT", "ZEROS", "LIMIT", 5],
    ]
for c in cmds:
    try:
        reply = r.execute_command(*c)
    except redis.ResponseError as e:
        reply = {"error": str(e)}
    exp["commands"].append([[str(a) for a in c], reply])

for key in ("bm:sparse", "bm:runs", "bm:bitset", "bm:empty", "tmpl:alice", "tmpl:big",
            "arr:mixed", "arr:inserted"):
    exp["dumps"][key] = r.dump(key).hex()

open(f"{out}/redis-8.12.2.json", "w").write(json.dumps(exp, separators=(",", ":")))
for key in sorted(r.keys("*")):
    enc = r.object("encoding", key)
    print(key.decode(), r.type(key).decode(), enc.decode() if isinstance(enc, bytes) else enc)
