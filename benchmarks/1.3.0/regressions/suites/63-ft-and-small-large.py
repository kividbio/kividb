#!/usr/bin/env python3
"""#1162: FT.SEARCH on Gorse's index, an AND of a TAG few documents hold with
a TAG or NUMERIC clause nearly every document matches, and queries that match
nothing, against Redis's query engine in the same session.

The index is Gorse 0.5.11's own (`FT.CREATE documents ON HASH PREFIX 1
documents: SCHEMA collection TAG subset TAG id TAG score NUMERIC is_hidden
NUMERIC categories TAG SEPARATOR ";" timestamp NUMERIC`), with 1,000,000
documents (`scaled`) written as Gorse's `AddScores` writes them, by one client
in HSET pipelines of 2,000 (random seed 1162): `collection` recommend (60 %),
collaborative-filtering (20 %), item-to-item and user-to-user (10 % each);
`subset` u<k> for the first two and neighbors/i<k>, neighbors/u<k> for the
others, 99 to 198 documents a subset; `is_hidden` 0 on every document;
`score` random; `categories` 0 to 2 of 20, base64 as Gorse writes them, `c19`
only ever on a recommend document. The clock runs until FT.INFO says every
document is indexed.

Queries, as Gorse's `SearchScores` writes them (`SORTBY score DESC LIMIT 0
10000 DIALECT 2`, the whole documents returned), one client, a random user,
item or subset each call, p50 over 300 calls after 20 to warm up:

- `rec_hidden_sort`: `@collection:{ recommend } @is_hidden:[0 0] @subset:{ u<k> }`
- `rec_sort`: the same without `@is_hidden:[0 0]`
- `rec_hidden_nosort`: the first without SORTBY
- `hidden_subset_sort`, `subset_hidden_sort`: `@is_hidden:[0 0] @subset:{ u<k> }`, both orders
- `i2i_absent_subset`: item-to-item with a subset no document holds
- `i2i_disjoint_subset`: item-to-item with a recommend subset (both tags held, by no common document)
- `i2i_disjoint_category`: an item-to-item subset and a category only recommend documents hold
- `u2u_match`: user-to-user with a subset that exists
- `subset_sort`: `@subset:{ u<k> }` alone

The server runs on CPUs 0 and 1 (`taskset -a`; the candidate `--threads 2`),
the client on the others. Redis 8.10.2 runs with its query engine module
(`REGRESS_REDISEARCH_SO`, as for suite 28); without it the suite runs v1.2.2
and the candidate only, and the gates against Redis are skipped.

Gates: each row at most `VS_REDIS[row]` times Redis's p50 in the same session
(what the candidate measured with room for noise); the rows with
`@is_hidden:[0 0]` or a tag no document holds at most `WIDE[row]` times
v1.2.2's (it read every document's `is_hidden`): a third for the rows that
match nothing, 0.75-0.8 for the rest, whose p50 is mostly the client reading
whole documents; each row within 30 % (+0.05 ms) of
recorded; the hits of each row's first query as recorded (the data is the
same every run). Index memory a document (`used_memory` before and after
`FT.DROPINDEX`) is shown.
"""
import os
import subprocess
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "lib"))
from suite import Suite, Config, rel, vs_redis, vs_v1_2_2, bound, info, scaled  # noqa: E402
from nodes import Nodes  # noqa: E402

MODULE = os.environ.get("REGRESS_REDISEARCH_SO", "")
ENGINES = ("v1_2_2", "candidate") + (("redis",) if MODULE else ())
S = Suite("63-ft-and-small-large", [Config("gorse-1m", threads=2, engines=ENGINES, self_hosted=True)])
DOCS, BATCH, CALLS, WARM, SETTLE_S = 1_000_000, 2000, 300, 20, 20
SERVER_CPUS, CATS = "0,1", ["c%d" % i for i in range(20)]
# At most this many times Redis's p50 in the same session.
VS_REDIS = {
    "rec_hidden_sort": 1.5, "rec_sort": 1.5, "rec_hidden_nosort": 1.5,
    "hidden_subset_sort": 1.5, "subset_hidden_sort": 1.5,
    "i2i_absent_subset": 1.5, "i2i_disjoint_subset": 1.5, "i2i_disjoint_category": 1.5,
    "u2u_match": 1.5, "subset_sort": 1.5,
}
# Rows v1.2.2 answered by reading every document's `is_hidden`: at most this
# many times v1.2.2's p50. The rows that match nothing are all server time; in
# the others the client reads 100 to 300 whole documents, about 2 ms of the p50
# whatever the server, so they keep a looser bound.
WIDE = {
    "rec_hidden_sort": 0.75, "rec_hidden_nosort": 0.75, "hidden_subset_sort": 0.8,
    "subset_hidden_sort": 0.8, "u2u_match": 0.75,
    "i2i_absent_subset": 1 / 3, "i2i_disjoint_subset": 1 / 3, "i2i_disjoint_category": 1 / 3,
}


def enc(cat):
    import base64
    return base64.b64encode(("_" + cat).encode()).decode().rstrip("=")


def esc(s):
    return s.replace("-", "\\-").replace("/", "\\/")


def load(c, n):
    """Gorse's documents; the number of subsets of each collection."""
    import random
    groups = [("recommend", "u", 0.6), ("collaborative-filtering", "u", 0.2),
              ("item-to-item", "neighbors/i", 0.1), ("user-to-user", "neighbors/u", 0.1)]
    rng = random.Random(1162)
    done, subsets = 0, {}
    p = c.pipeline(transaction=False)
    for coll, pre, share in groups:
        quota = int(n * share) if coll != "user-to-user" else n - done
        k = 0
        while quota > 0:
            size = min(quota, 99 + (k * 37) % 100)
            sub = "%s%d" % (pre, k)
            for j in range(size):
                ident = "i%d" % ((k * 7919 + j * 104729) % 1_000_003)
                cats = rng.sample(CATS if coll == "recommend" else CATS[:19], rng.randint(0, 2))
                p.hset("documents:%s:%s:%s" % (coll, sub, ident), mapping={
                    "collection": coll, "subset": sub, "id": ident, "score": repr(rng.random()),
                    "is_hidden": 0, "categories": ";".join(enc(x) for x in cats),
                    "timestamp": 1_700_000_000_000_000 + done})
                done += 1
                if done % BATCH == 0:
                    p.execute()
            quota -= size
            k += 1
        subsets[coll] = k
    p.execute()
    return subsets


def ftinfo(c):
    r = c.execute_command("FT.INFO", "documents")
    out = {}
    for i in range(0, len(r) - 1, 2):
        k = r[i].decode() if isinstance(r[i], bytes) else str(r[i])
        v = r[i + 1]
        out[k] = v.decode("utf-8", "replace") if isinstance(v, bytes) else v
    return out


@S.run
def run(ctx):
    import random
    n = scaled(DOCS)
    args = ("--loadmodule", MODULE) if ctx.kind == "redis" else ()
    with Nodes(ctx) as ns:
        node = ns.start(args=args)
        subprocess.run(["taskset", "-a", "-cp", SERVER_CPUS, str(node.pid)], check=True,
                       stdout=subprocess.DEVNULL)
        cpus = set(range(os.cpu_count() or 4)) - {int(x) for x in SERVER_CPUS.split(",")}
        os.sched_setaffinity(0, cpus or {0})
        c = node.client(protocol=2)
        c.execute_command("FT.CREATE", "documents", "ON", "HASH", "PREFIX", "1", "documents:", "SCHEMA",
                          "collection", "TAG", "subset", "TAG", "id", "TAG", "score", "NUMERIC",
                          "is_hidden", "NUMERIC", "categories", "TAG", "SEPARATOR", ";",
                          "timestamp", "NUMERIC")
        t0 = time.perf_counter()
        subsets = load(c, n)
        deadline = time.time() + 1800
        while True:
            fi = ftinfo(c)
            if int(fi.get("num_docs", 0)) >= n and str(fi.get("indexing", "0")) == "0" \
                    and float(fi.get("percent_indexed", 1)) >= 1:
                break
            if time.time() > deadline:
                raise RuntimeError("the index was not built in 1800 s")
            time.sleep(0.5)
        ctx.emit("load_docs_per_s", n / (time.perf_counter() - t0), "docs/s", "higher", gate=info())
        # What the load leaves to tidy (KiviDB merges each NUMERIC field's
        # recent values into its sorted list) is done before the clock runs.
        time.sleep(SETTLE_S)
        users, items = subsets["collaborative-filtering"], subsets["item-to-item"]
        u2u = subsets["user-to-user"]
        sort = ["SORTBY", "score", "DESC"]
        shapes = {
            "rec_hidden_sort": (lambda k: "@collection:{ recommend } @is_hidden:[0 0] @subset:{ u%d }" % k, sort),
            "rec_sort": (lambda k: "@collection:{ recommend } @subset:{ u%d }" % k, sort),
            "rec_hidden_nosort": (lambda k: "@collection:{ recommend } @is_hidden:[0 0] @subset:{ u%d }" % k, []),
            "hidden_subset_sort": (lambda k: "@is_hidden:[0 0] @subset:{ u%d }" % k, sort),
            "subset_hidden_sort": (lambda k: "@subset:{ u%d } @is_hidden:[0 0]" % k, sort),
            "i2i_absent_subset": (lambda k: "@collection:{ %s } @is_hidden:[0 0] @subset:{ %s }"
                                  % (esc("item-to-item"), esc("neighbors/i%d" % (items + 1000 + k))), sort),
            "i2i_disjoint_subset": (lambda k: "@collection:{ %s } @is_hidden:[0 0] @subset:{ u%d }"
                                    % (esc("item-to-item"), k), sort),
            "i2i_disjoint_category": (lambda k: "@collection:{ %s } @is_hidden:[0 0] @subset:{ %s } "
                                      "@categories:{ %s }" % (esc("item-to-item"),
                                                              esc("neighbors/i%d" % (k % items)), enc("c19")),
                                      sort),
            "u2u_match": (lambda k: "@collection:{ %s } @is_hidden:[0 0] @subset:{ %s }"
                          % (esc("user-to-user"), esc("neighbors/u%d" % (k % u2u))), sort),
            "subset_sort": (lambda k: "@subset:{ u%d }" % k, sort),
        }
        tail = ["LIMIT", "0", "10000", "DIALECT", "2"]
        pick = random.Random(7)
        answers = {}
        for name, (query, order) in shapes.items():
            ks = [pick.randrange(users) for _ in range(CALLS + WARM)]
            first = c.execute_command("FT.SEARCH", "documents", query(ks[0]), *order, "NOCONTENT", *tail)
            answers[name] = [first[0]] + [x.decode() for x in first[1:]]
            lat = []
            for i, k in enumerate(ks):
                t = time.perf_counter()
                c.execute_command("FT.SEARCH", "documents", query(k), *order, *tail)
                if i >= WARM:
                    lat.append((time.perf_counter() - t) * 1000)
            lat.sort()
            gates = [rel(30, abs=0.05), vs_redis(VS_REDIS[name])]
            if name in WIDE:
                gates.append(vs_v1_2_2(WIDE[name]))
            ctx.emit("%s_p50_ms" % name, lat[len(lat) // 2], "ms", "lower", gate=gates)
            ctx.emit("%s_hits" % name, first[0], "docs", "higher", gate=bound(eq="recorded"))
        ctx.raw["answers"] = answers
        ctx.raw["subsets"] = subsets
        with_index = c.info("memory")["used_memory"]
        ctx.raw["ftinfo"] = {k: v for k, v in ftinfo(c).items() if isinstance(v, (str, int, float))}
        c.execute_command("FT.DROPINDEX", "documents")
        time.sleep(5)
        without = c.info("memory")["used_memory"]
        ctx.emit("index_bytes_per_doc", (with_index - without) / n, "B", "lower", gate=info())


if __name__ == "__main__":
    sys.exit(S.main())
