"""Fill a Redis 8.12.2 server with every type and encoding it writes, SAVE.

usage: dataset.py PORT
Prints one line per key: name, TYPE, OBJECT ENCODING.
"""
import random
import sys

import redis

port = int(sys.argv[1])
r = redis.Redis(port=port)
r.flushall()
FAR = 4102444800000
random.seed(812)

# Plain strings.
r.set("str:raw", "x" * 100)
r.set("str:emb", "hello")
r.set("str:int", 12345)
r.set("str:empty", "")
r.set("str:bin", bytes(range(256)))

# Plain string bitmaps (roaring off).
r.config_set("bitmap-default-roaring", "no")
r.setbit("sbit:sparse", 7, 1)
r.setbit("sbit:sparse", 100, 1)

# Roaring bitmaps.
r.config_set("bitmap-default-roaring", "yes")
r.setbit("bm:sparse", 7, 1)
r.setbit("bm:sparse", 100, 1)
# dense: one long run (run container), then a full 2^16 block
r.execute_command("BITFIELD", "bm:dense", "SET", "i64", 0, -1)
pipe = r.pipeline()
for i in range(0, 200000):
    pipe.setbit("bm:dense", i, 1)
pipe.execute()
# bitset container: > 4096 scattered bits in one 2^16 chunk
pipe = r.pipeline()
for i in range(0, 65536, 3):
    pipe.setbit("bm:bitset", i, 1)
pipe.execute()
# array containers spread over many chunks
pipe = r.pipeline()
for _ in range(3000):
    pipe.setbit("bm:array", random.randrange(0, 50_000_000), 1)
pipe.execute()
# runs mixed with gaps
pipe = r.pipeline()
for base in range(0, 1_000_000, 100_000):
    for i in range(base, base + 5000):
        pipe.setbit("bm:runs", i, 1)
pipe.execute()
# empty: a bit set then cleared (logical length kept)
r.setbit("bm:empty", 5, 1)
r.setbit("bm:empty", 5, 0)
# cleared only: SETBIT of 0 on a new key
r.setbit("bm:zero", 1000, 0)
# very large offset: the last bit a 512 MiB string holds
r.setbit("bm:far", 4294967295, 1)
r.setbit("bm:far", 0, 1)
# a string converted to roaring by SETBIT (BITCONVERT path)
r.config_set("bitmap-default-roaring", "no")
r.set("bm:conv", b"\xffhello\x00\x01")
r.config_set("bitmap-default-roaring", "yes")
r.setbit("bm:conv", 3, 0)
# BITFIELD on a new key
r.execute_command("BITFIELD", "bm:field", "SET", "u16", 40, 0xABCD)
# BITOP into a roaring destination
r.bitop("OR", "bm:op", "bm:sparse", "bm:array")
r.bitop("NOT", "bm:not", "bm:sparse")
# TTL on a bitmap
r.setbit("bm:ttl", 9, 1)
r.pexpireat("bm:ttl", FAR)
r.config_set("bitmap-default-roaring", "no")

# Lists.
r.rpush("list:small", "a", "b", 1, 2)
r.rpush("list:big", *[f"v{i}" * 10 for i in range(400)])
# Hashes.
r.hset("hash:small", mapping={"a": 1, "b": "two"})
r.hset("hash:big", mapping={f"f{i}": f"v{i}" for i in range(600)})
r.hset("hashttl:small", mapping={"ttl1": 1, "plain": 2})
r.hpexpireat("hashttl:small", FAR, "ttl1")
r.hset("hashttl:big", mapping={f"f{i}": i for i in range(600)})
r.hpexpireat("hashttl:big", FAR, "f7", "f99")
# Sets.
r.sadd("set:ints", 1, 2, 3)
r.sadd("set:small", "a", "b")
r.sadd("set:big", *[f"m{i}" for i in range(300)])
r.sadd("setttl:small", "a", "b", "c")
r.execute_command("SPEXPIREAT", "setttl:small", FAR, "MEMBERS", 1, "a")
r.sadd("setttl:big", *[f"m{i}" for i in range(300)])
r.execute_command("SPEXPIREAT", "setttl:big", FAR, "MEMBERS", 2, "m1", "m2")
# Sorted sets.
r.zadd("zset:small", {"a": 1, "b": 2.5})
r.zadd("zset:big", {f"z{i}": i / 2 for i in range(300)})
r.zadd("zset:inf", {"lo": float("-inf"), "hi": float("inf")})
# Streams.
for i in range(1, 5):
    r.xadd("stream:small", {"f": i}, id=f"{i}-1")
r.xgroup_create("stream:small", "g1", id="0")
r.xreadgroup("g1", "alice", {"stream:small": ">"}, count=1)
r.xreadgroup("g1", "bob", {"stream:small": ">"}, count=3)
r.xgroup_create("stream:small", "g2", id="$")
r.xadd("stream:big", {"a": 1}, id="1-1")
for i in range(300):
    r.xadd("stream:big", {"a": i})
# TTLs.
r.set("ttl:far", "x")
r.pexpireat("ttl:far", FAR)

# Hash templates (off by default).
r.config_set("hash-min-template-entries", "2")
r.config_set("hash-max-template-entries", "1000")
r.hset("tmpl:a", mapping={"name": "x", "age": 1, "city": "c"})
r.hset("tmpl:b", mapping={"name": "y", "age": 2, "city": "d"})
r.hset("tmpl:big", mapping={f"k{i}": i for i in range(600)})
r.config_set("hash-min-template-entries", "0")
# Arrays.
try:
    r.execute_command("ARSET", "arr:a", 0, "zero")
    r.execute_command("ARSET", "arr:a", 5, "five")
except redis.ResponseError as e:
    print("ARSET:", e)
# No-evict blessing.
try:
    r.set("bless:k", "v")
    print(r.execute_command("BLESS", "SET", "bless:k", "NO-EVICT"))
except redis.ResponseError as e:
    print("BLESS:", e)

import fnmatch
if len(sys.argv) > 2:
    for key in r.keys("*"):
        if not fnmatch.fnmatchcase(key.decode(), sys.argv[2]):
            r.delete(key)
for key in sorted(r.keys("*")):
    k = key.decode()
    t = r.type(key).decode()
    try:
        enc = r.object("encoding", key)
        enc = enc.decode() if isinstance(enc, bytes) else enc
    except redis.ResponseError as e:
        enc = f"ERR {e}"
    print(k, t, enc)
r.save()
