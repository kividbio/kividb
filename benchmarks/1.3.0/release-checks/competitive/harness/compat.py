#!/usr/bin/env python3
"""Which command families an engine answers, with the reply as evidence.

    compat.py --host H --port P --label L --out L.json

Each family is a short sequence of commands; the family passes when every
command in it returns a reply that is not an error and the check on the
last reply holds. The first error (its text) is kept as the evidence.
"""
import argparse, json, struct, sys, time
import redis

def blob(v):
    return struct.pack("<%df" % len(v), *v)

FAMILIES = [
    ("strings", [["SET", "c:s", "v"], ["GET", "c:s"]], lambda r: r == b"v"),
    ("hash field expiry (HEXPIRE)", [["HSET", "c:h", "f", "v"], ["HEXPIRE", "c:h", "100", "FIELDS", "1", "f"]], lambda r: r == [1]),
    ("streams + consumer groups", [["XADD", "c:x", "*", "a", "1"], ["XGROUP", "CREATE", "c:x", "g", "0"],
                                   ["XREADGROUP", "GROUP", "g", "c", "COUNT", "1", "STREAMS", "c:x", ">"]], lambda r: bool(r)),
    ("Lua scripting (EVAL)", [["EVAL", "return redis.call('SET', KEYS[1], ARGV[1])", "1", "c:l", "x"]], lambda r: r == b"OK"),
    ("functions (FUNCTION LOAD / FCALL)", [["FUNCTION", "LOAD", "REPLACE", "#!lua name=clib\nredis.register_function('cf', function(keys, args) return 1 end)"],
                                           ["FCALL", "cf", "0"]], lambda r: r == 1),
    ("pub/sub (PUBLISH)", [["PUBLISH", "c:ch", "x"]], lambda r: isinstance(r, int)),
    ("client-side caching (CLIENT TRACKING, RESP3)", "tracking", None),
    ("JSON (JSON.SET / JSON.GET)", [["JSON.SET", "c:j", "$", '{"a":1,"b":[1,2]}'], ["JSON.GET", "c:j", "$.a"]], lambda r: b"1" in r),
    ("search: text index (FT.CREATE / FT.SEARCH)", [["FT.CREATE", "cidx", "ON", "HASH", "PREFIX", "1", "cdoc:", "SCHEMA", "t", "TEXT", "n", "NUMERIC", "g", "TAG"],
                                                   ["HSET", "cdoc:1", "t", "hello world", "n", "5", "g", "red"],
                                                   ["FT.SEARCH", "cidx", "@t:hello @g:{red}"]], "search"),
    ("search: vector index (FT.SEARCH KNN)", [["FT.CREATE", "cvidx", "ON", "HASH", "PREFIX", "1", "cvec:", "SCHEMA", "v", "VECTOR", "HNSW", "6", "TYPE", "FLOAT32", "DIM", "2", "DISTANCE_METRIC", "COSINE"],
                                             ["HSET", "cvec:1", "v", blob([0.1, 0.2])],
                                             ["FT.SEARCH", "cvidx", "*=>[KNN 1 @v $q]", "PARAMS", "2", "q", blob([0.1, 0.2]), "DIALECT", "2"]], "search"),
    ("search: aggregation (FT.AGGREGATE)", [["FT.AGGREGATE", "cidx", "*", "GROUPBY", "1", "@g", "REDUCE", "COUNT", "0", "AS", "n"]], lambda r: bool(r)),
    ("vector sets (VADD / VSIM)", [["VADD", "c:vs", "VALUES", "2", "0.1", "0.2", "e1"], ["VSIM", "c:vs", "VALUES", "2", "0.1", "0.2"]], lambda r: r and r[0] == b"e1"),
    ("time series (TS.CREATE / TS.RANGE)", [["TS.CREATE", "c:ts"], ["TS.ADD", "c:ts", "1000", "1"], ["TS.RANGE", "c:ts", "-", "+"]], lambda r: bool(r)),
    ("Bloom filter (BF.ADD)", [["BF.ADD", "c:bf", "x"], ["BF.EXISTS", "c:bf", "x"]], lambda r: r == 1),
    ("cuckoo filter (CF.ADD)", [["CF.ADD", "c:cf", "x"], ["CF.EXISTS", "c:cf", "x"]], lambda r: r == 1),
    ("count-min sketch (CMS)", [["CMS.INITBYDIM", "c:cms", "100", "5"], ["CMS.INCRBY", "c:cms", "x", "1"]], lambda r: bool(r)),
    ("top-k (TOPK)", [["TOPK.RESERVE", "c:tk", "5"], ["TOPK.ADD", "c:tk", "x"]], lambda r: isinstance(r, list)),
    ("t-digest (TDIGEST)", [["TDIGEST.CREATE", "c:td"], ["TDIGEST.ADD", "c:td", "1", "2"]], lambda r: r == b"OK"),
    ("geo (GEOADD / GEOSEARCH)", [["GEOADD", "c:geo", "13.36", "38.11", "p"], ["GEOSEARCH", "c:geo", "FROMLONLAT", "13.36", "38.11", "BYRADIUS", "10", "km"]], lambda r: r == [b"p"]),
    ("HyperLogLog", [["PFADD", "c:hll", "a"], ["PFCOUNT", "c:hll"]], lambda r: r == 1),
    ("WAIT / replication command", [["WAIT", "0", "10"]], lambda r: isinstance(r, int)),
    ("ACL", [["ACL", "WHOAMI"]], lambda r: bool(r)),
    ("cluster mode (CLUSTER INFO)", [["CLUSTER", "INFO"]], lambda r: b"cluster_state" in r),
]

def run_family(r, seq, check):
    last = None
    for cmd in seq:
        try:
            last = r.execute_command(*cmd)
        except redis.ResponseError as e:
            return False, f"{cmd[0]} -> ERR {str(e)[:160]}"
        except Exception as e:
            return False, f"{cmd[0]} -> {type(e).__name__} {str(e)[:160]}"
    ok = True
    try:
        if check == "search":
            ok = isinstance(last, list) and last and last[0] >= 1
        elif check:
            ok = bool(check(last))
    except Exception:
        ok = False
    return ok, repr(last)[:200]

def tracking(host, port):
    try:
        r3 = redis.Redis(host=host, port=port, protocol=3)
        out = r3.execute_command("CLIENT", "TRACKING", "ON")
        return out in (b"OK", "OK", True), repr(out)
    except Exception as e:
        return False, f"{type(e).__name__} {str(e)[:160]}"

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--host"); ap.add_argument("--port", type=int); ap.add_argument("--label"); ap.add_argument("--out")
    a = ap.parse_args()
    r = redis.Redis(host=a.host, port=a.port, socket_timeout=10)
    info = {}
    try:
        info = {k: v for k, v in r.info("server").items() if "version" in k}
    except Exception as e:
        info = {"error": str(e)}
    try:
        modules = [m.get(b"name", m.get("name")) for m in r.execute_command("MODULE", "LIST")]
        modules = [m.decode() if isinstance(m, bytes) else m for m in modules]
    except Exception as e:
        modules = f"ERR {str(e)[:120]}"
    res = []
    for name, seq, check in FAMILIES:
        if seq == "tracking":
            ok, ev = tracking(a.host, a.port)
        else:
            ok, ev = run_family(r, seq, check)
        res.append({"family": name, "ok": ok, "evidence": ev})
        time.sleep(0.05)
    try:
        r.flushall()
    except Exception:
        pass
    out = {"label": a.label, "server": info, "modules": modules, "families": res,
           "passed": sum(x["ok"] for x in res), "of": len(res)}
    json.dump(out, open(a.out, "w"), indent=1, default=str)
    print(f"{a.label}: {out['passed']}/{out['of']}  " + " ".join(("+" if x["ok"] else "-") for x in res))

if __name__ == "__main__":
    sys.exit(main())
