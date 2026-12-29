"""Compare every key of a Redis 8.12 server with the same key on KiviDB.

usage: compare.py REDIS_PORT KIVIDB_PORT
DEBUG DIGEST-VALUE differs between the two by design, so each value is read
back by type: bitmaps (Redis TYPE bitmap) by their bytes (DEBUG BITMAP-RAW on
Redis, GET on KiviDB), strings GET, lists LRANGE, hashes HGETALL with each
field's HPEXPIRETIME, sets SMEMBERS with each member's SPEXPIRETIME, sorted
sets ZRANGE WITHSCORES, streams XRANGE, XINFO STREAM counters, groups and
their pending entries. Expiry times by PEXPIRETIME.
"""
import sys

import redis

r = redis.Redis(port=int(sys.argv[1]))
k = redis.Redis(port=int(sys.argv[2]))


def read(c, key, rtype, side):
    if rtype == "bitmap":
        if side == "redis":
            return c.execute_command("DEBUG", "BITMAP-RAW", key)
        return c.get(key)
    if rtype == "string":
        return c.get(key)
    if rtype == "list":
        return c.lrange(key, 0, -1)
    if rtype == "hash":
        h = c.hgetall(key)
        fields = sorted(h)
        ttl = c.execute_command("HPEXPIRETIME", key, "FIELDS", len(fields), *fields)
        return sorted(h.items()), list(zip(fields, ttl))
    if rtype == "set":
        m = sorted(c.smembers(key))
        ttl = c.execute_command("SPEXPIRETIME", key, "MEMBERS", len(m), *m)
        return m, list(zip(m, ttl))
    if rtype == "zset":
        return c.zrange(key, 0, -1, withscores=True)
    if rtype == "stream":
        info = c.xinfo_stream(key)
        counters = {n: info.get(n) for n in ("length", "last-generated-id",
                                             "max-deleted-entry-id", "entries-added")}
        groups = []
        for g in c.xinfo_groups(key):
            pend = c.xpending_range(key, g["name"], "-", "+", 1000)
            pend = [(p["message_id"], p["consumer"], p["times_delivered"]) for p in pend]
            cons = sorted(x["name"] for x in c.xinfo_consumers(key, g["name"]))
            groups.append((g["name"], g["last-delivered-id"], g.get("entries-read"),
                           g["pending"], pend, cons))
        return c.xrange(key), counters, sorted(groups)
    if rtype == "array":
        return (c.execute_command("ARSCAN", key, 0, 2**63 - 1),
                c.execute_command("ARNEXT", key))
    return ("unknown type", rtype)


bad = 0
keys = sorted(r.keys("*"))
for key in keys:
    name = key.decode(errors="replace")
    rtype = r.type(key).decode()
    try:
        ktype = k.type(key).decode()
    except redis.ResponseError as e:
        ktype = f"ERR {e}"
    want = read(r, key, rtype, "redis")
    try:
        got = read(k, key, rtype, "kividb")
    except redis.ResponseError as e:
        got = f"ERR {e}"
    same = want == got
    rexp = r.pexpiretime(key)
    kexp = k.pexpiretime(key)
    ok = same and rexp == kexp
    bad += not ok
    line = f"{'OK  ' if ok else 'DIFF'} {name} redis={rtype} kividb={ktype}"
    if not same:
        line += f" (value differs: redis {str(want)[:200]} kividb {str(got)[:200]})"
    if rexp != kexp:
        line += f" (expiry {rexp} vs {kexp})"
    print(line)
extra = set(k.keys("*")) - set(keys)
for key in sorted(extra):
    bad += 1
    print(f"EXTRA {key!r} on KiviDB only")
print(f"{len(keys)} keys, {bad} differ")
