# Vector search (Redis Stack–style `FT.*`)

KiviDB implements **Redis Stack–compatible** search and vector commands, so existing clients
and tutorials largely work unchanged. Use them for **full-text (BM25)**, **tags / numerics**,
and **vector ANN** (FLAT or **HNSW**) on hash fields and JSON documents.

## Quick start

1. **Create an index** on keys with a prefix, declaring at least one `VECTOR` field (HNSW or FLAT) and optional `TEXT` / `TAG` / `NUMERIC` fields:

```bash
redis-cli -p 6380 FT.CREATE idx ON HASH PREFIX 1 doc: SCHEMA \
  vec VECTOR HNSW 10 TYPE FLOAT32 DIM 128 DISTANCE_METRIC COSINE M 16 EF_CONSTRUCTION 128
```

2. **Store vectors** as raw **FLOAT32** little-endian bytes in a hash field (**`DIM × 4` bytes**), the same convention as Redis Stack and `redis-py` / `numpy` blobs. Use your client's binary-safe `HSET` (the integration tests under `tests/e2e/` have examples).

3. **Query with KNN** (Dialect 2), passing the query vector as a named binary parameter
   (`<blob>` stands for the query vector's raw bytes, which a shell cannot type: send this
   from a client library, as in step 2):

```bash
redis-cli -p 6380 FT.SEARCH idx '*=>[KNN 10 @vec $q]' PARAMS 2 q <blob> DIALECT 2
```

The full command surface, filters, hybrid search and edge cases are in **[COMMANDS.md](../COMMANDS.md)** (search for `FT.CREATE`, `FT.SEARCH`, `FT.HYBRID`, and so on).

## Query dialect

A query that names no `DIALECT` is read in the default dialect, as in Redis:
**1**. `search-default-dialect` (`CONFIG SET`, the configuration file) or
`FT.CONFIG SET DEFAULT_DIALECT` changes it. The dialects read `-` and `~`
differently: in dialect 1 they take the rest of the query as their operand
(up to a `)`), so `-red apple` is not (`red apple`) and `~red apple` is an
optional `red apple`; from dialect 2 on, `-red apple` is `apple` without
`red`. The shape clauses of `GEOSHAPE` fields need `DIALECT 2` or later.
Clients that send `DIALECT 2` (RedisVL, LangChain) read their queries the
same whatever the default. In a cluster, the node that is asked tells the
others which dialect it read the query in.

## Index options

- **`FILTER <expr>`** in `FT.CREATE` (`ON HASH` and `ON JSON`) restricts the
  index to the documents the expression accepts. It is held through the first
  scan, live writes (`HSET`, `JSON.SET`), `FT.ALTER`, `RENAME`, `COPY`,
  `RESTORE`, expiry, snapshots and AOF rewrites. `FT.INFO` shows it as
  `filter` under `index_definition`. The expression is the one `FT.AGGREGATE`
  takes in `FILTER` and `APPLY`.
- **`NOFREQS`** counts a word once in a document however often it is in it,
  for every scorer; the document's length and the TFIDF norm are the real
  ones. `FT.INFO` lists it under `index_options`, and snapshots keep it. An
  index made before 1.3.0 with `NOFREQS` keeps counting frequencies when it
  is loaded from a snapshot until it is made again.
- **`PHONETIC dm:en`, `dm:fr`, `dm:pt` and `dm:es`** on a TEXT field also index
  each word of `MIN_PHONETIC_TERM_LEN` bytes (3) or more under its Double
  Metaphone code, as Redis does. A query word on such a field is looked for
  as the word, as its code and as its stem, so `jon` finds `John`.
  `$phonetic: false` in a clause turns it off for that clause. Any other
  value of `PHONETIC` is refused, as in Redis.
- **`SKIPINITIALSCAN`** makes the index without the documents already there: no
  query finds one, and `FT.INFO` does not count it, until it is next written.
  That write, of any of its fields, indexes the whole document. So does an
  `FT.ALTER`, for every document, unless it is given `SKIPINITIALSCAN` too. The
  index after a restart, or on a replica that has synced in full, has them all.

## `TAG` clauses

`@country:{US | BG}` finds the documents with one of the tags named. In the
braces `|` separates the tags, spaces at the ends of a tag are trimmed, a `*`
at the end of a tag makes it a prefix (`{US*}`) and a `$` at its start names a
parameter (`{$country}`, with `PARAMS`).

An escaped or quoted character is a character of the tag, as in Redis:

| Clause | Finds |
|---|---|
| `{US*}`, `{"US"*}` | the tags that start with `US` |
| `{US\*}`, `{"US*"}` | the tag `US*` |
| `{US\**}` | the tags that start with `US*` |
| `{\$US}`, `{"$US"}` | the tag `$US` |
| `{US\\|BG}`, `{"US\|BG"}` | the tag `US\|BG` |

A client that puts text from elsewhere in a clause escapes every character
that is not a letter, a digit or `_`, or gives the tag as a parameter: a
parameter's value is one tag, and a `*`, a `$`, a `|` or a `}` in it is a
character of that tag. In a parameter's value and in quotes, a backslash
before punctuation or a space is an escape (`US\*` is the tag `US*`), and
before anything else it is a character (`a\b`).

## Expressions

`FILTER` and `APPLY` of `FT.AGGREGATE` and `FT.HYBRID`, and `FILTER` of
`FT.CREATE`, take an expression over a row's fields:
`@status == "open" && @price * 1.2 < 100`.

A string is in double or in single quotes, and ends at the first quote of its
own kind that is not escaped. The other kind is a character of it. A backslash
before punctuation or a space is an escape, and before anything else a
character, as in Redis:

| String | Text |
|---|---|
| `"it's"`, `'it\'s'` | `it's` |
| `"say \"hi\""`, `'say "hi"'` | `say "hi"` |
| `"a\\b"`, `"a\b"` | `a\b` |
| `"$US"`, `'US*'` | `$US`, `US*` |

`$name` is not a parameter in an expression, in a string or outside one, in
Redis as here. Text from elsewhere is best matched in the query, where
`PARAMS` gives it as it is (`@country:{$c}`, see [`TAG` clauses](#tag-clauses)
for the backslashes in it). In an expression, put a backslash before each
backslash and each quote of the text (`\` to `\\`, then `"` to `\"`) and the
whole in quotes.

An expression is read whole. A string that is not closed, a character that is
no part of an expression, something after its end, or a function that does not
exist is an error, before any row is read. `@a\.b` names the field `a.b`.
An expression has at most 1024 parts and nests at most 64 deep. The texts that
`+` and `format` make in one query, over what its rows hold, come to 256 MB at
most; past that the query is an error.

`==`, `!=`, `<`, `<=`, `>` and `>=` compare two texts byte by byte, and two
values of which one is a number as numbers. A NUMERIC field, a number written
without quotes, and what a function, a reducer or an `APPLY` computed are
numbers. Any other field is a text, also when it holds digits: with `100` and
`1e2` in a TAG field, `@code == "100"` is true of the first and `@code == 100`
of both, and `@code < "9"` is true of both. A text that is no number is
neither below, above nor equal to one. In an index's `FILTER`, a comparison
with a field the document does not have is false.

The `FILTER` of an index made by 1.3.0 or earlier keeps the meaning it had
there: strings have no escapes, and two texts that read as numbers compare as
numbers. Drop the index and create it again to have it read as above.

`FILTER` and `APPLY` take one argument. A word that is no clause or option of
`FT.AGGREGATE` is an error.

## `GEO` fields

`FT.CREATE ... SCHEMA loc GEO` indexes points. A hash field holds
`"lon,lat"`; a JSON field holds a string of that form or an array of them. A
query is `@loc:[lon lat radius unit]` (`m`, `km`, `mi` or `ft`), or
`GEOFILTER loc lon lat radius unit` on `FT.SEARCH`, several of which narrow
the query together. A point is found as `GEOSEARCH ... BYRADIUS` finds a
member of a geo key. A document whose `GEO` field holds no point is left out
of the index (every field of it), and each such write is counted in
`FT.INFO`'s `hash_indexing_failures`, with the last error and key under
`Index Errors`. `SORTBY` on a `GEO` field is refused.

## `INFIELDS`

`FT.SEARCH ... INFIELDS n field ...` makes the query's text clauses look only
in the fields named (by the name `AS` gave them). A clause's own fields are
narrowed too (`@title:x` with `INFIELDS 1 body` matches nothing), a name that
is not a TEXT field of the index is no field to look in rather than an error,
`INFIELDS 0` is every field, and the last `INFIELDS` given counts. Tag,
numeric and vector clauses are not affected.

## FLAT indexes: the int8 first pass

`CONFIG SET search-flat-int8 yes` (off by default) gives a `FLAT` vector field
of 256 dimensions or more an int8 copy of its vectors (rotated, one scale a
vector, made off the write path by one thread). A scan of 1,024 candidates or
more then measures a candidate exactly only when its bound could beat the
k-th held, so the reply is the exact scan's. The copy adds about a quarter of
the `FLOAT32` vectors' memory. `FT.INFO` shows it under `flat_int8_indexes`.
x86_64 only.

## Replies

- `FT.AGGREGATE` and `FT.HYBRID` write numbers as Redis does: an integer when
  the number is one, else 12 significant digits (`2.5`, not `2.500000`); a
  reducer with nothing to work on gives `nan`, and `QUANTILE` is the value at
  rank `ceil(q * n)`.
- `FT.AGGREGATE` with a `SORTBY` and no `GROUPBY` reports as `total_results`
  the rows that reached the sort, so a client that pages reads the page count
  from the first reply. A `FILTER` after the sort takes off the rows it drops.
  Under `WITHCURSOR` each chunk reports its own rows, where Redis reports the
  sorted rows with the first chunk and 0 with the rest.
- A distance is yielded by the `KNN` clause (`AS name`) and by each
  `VECTOR_RANGE` clause with a `$YIELD_DISTANCE_AS`, to the documents that
  clause matched, under a `|` or a `~` too. `FT.SEARCH` and `FT.AGGREGATE`
  write it alike, with 12 significant digits. A name is given to one distance
  only, and goes before a field loaded or returned under the same name
  (`LOAD 3 @title AS dist`).
- `FT.HYBRID` answers `total_results`, `results`, `warnings` and
  `execution_time` (a map under RESP3), as Redis 8.10 does, which redis-py and
  RedisVL read. In a cluster of more than one master it is refused.
- Over RESP3 the search commands answer as Redis 8 does, a map, unless
  `search-resp3-reply` or a valkey-glide client asks for valkey-search's shape
  ([CONFIGURATION.md](CONFIGURATION.md#search-reply-shape-over-resp3)).
- A hash field past its deadline is left out of a search, as `HGET` leaves it
  out, before it is removed: on a replica too, which removes it when its
  master sends the `HDEL`.

## Index builds and `EF_RUNTIME`

**A small `M` leaves some documents out of reach.** An HNSW search follows links from
vector to vector, and a vector to which no other keeps a link is found by no unfiltered
search, whatever its `EF_RUNTIME`. That is so for any HNSW graph; the rarer, the more
links there are. In one test set: about 4 % of 10,000 with `M 4
EF_CONSTRUCTION 16`, 37 of 25,000 with `M 8 EF_CONSTRUCTION 64`, 1 of 25,000 with
`M 16 EF_CONSTRUCTION 200`. Keep `M` at 16 or more where each document has to be found,
or use a `FLAT` index, which measures them all.

- **Vectors are linked into an HNSW graph by helper threads**, as many as
  `search-index-threads` says (`--search-index-threads`, or in the configuration file;
  read at startup, `CONFIG GET` shows it): a number, 0 meaning each write links its own
  vector as 1.2 did, or `auto`, the default. `auto` starts none under a CPU quota (a
  container's `--cpus`, a Kubernetes CPU limit) or on fewer than 8 CPUs. Otherwise it
  starts one fewer than the CPUs (seven on 8, fifteen on 16), and how many of them link
  depends on what the server is doing:
  - while it serves clients, (CPUs - 2) / 2 of them: three on 8, seven on 16;
  - while it does nothing but take the writes that fill the backlogs (a bulk load,
    `FT.CREATE` over existing keys, a replica's full sync), all of them.

  The server counts as serving when, besides the commands that wrote vectors, it served
  500 commands a second, or its threads used a CPU's worth of time besides the links and
  the commands that wrote vectors.
  The helpers look every 50 ms. They go back to the serving count at the first look that
  finds clients. They take the others in again after 200 ms without any. A number starts
  exactly that many, all of which always link. They start on the first write that needs
  them and run as `SCHED_IDLE` on Linux, taking CPU time the workers leave; the log says
  how many there are, and `FT.INFO` shows `hnsw_index_threads` (started) and
  `hnsw_index_threads_active` (linking now).
  - **On a server of fewer than 8 CPUs, builds run at 1.2's speed by default.**
    `search-index-threads 1` (or more) trades serving latency for build speed there.
    Measured with every CPU of a 4-vCPU server busy (memtier GET/SET, one client loading
    384-d vectors in pipelines, one `HSET` every 2 ms from another client): GET/SET p99
    1.6 ms with none, 2.1 ms with one helper, 2.6 ms with two; the build alone 1,540, 3,190
    and 3,620 documents a second. A writer whose connection shares the bulk loader's
    worker waits behind the loader's pipelines with or without helpers (its median 15-25
    ms with none, 12-16 ms with one); on the other connections one helper raised the
    `HSET` p99 from 2.3-2.7 ms to 4.5-4.7 ms.
  - Under a CPU limit the helpers would spend the quota the workers need and the whole
    server would be throttled (GET/SET p99 8-9 ms against 0.35 ms beside a load with
    `--cpus 2` and one helper), so there builds run at 1.2's speed unless
    `search-index-threads` is given a number.
  - On a server whose CPUs the workers keep busy the backlog stays full and each write
    links its own vector too (measured with every server CPU busy: the backlog held its
    limit the whole time).
- A write puts its vector in the graph's backlog and returns; a search measures every
  vector of the backlog exactly, beside what it finds in the graph, so a document is found
  from the moment its `HSET` is answered. A write links its own vector when it
  finds 1,024 vectors in the backlog, or 128 Ki floats (85 vectors of 1,536 dimensions,
  341 of 384; never fewer than 64). Two kinds of writes go past that beside searches that
  keep the server busy (below): writes that wait for room, to twice as many at most, and
  those of a transaction, whose vectors are linked once it has ended: an `EXEC` of 4,000
  `HSET`s may leave 4,000 waiting until then, and every search measures them. The walk that indexes the
  documents already there (`FT.CREATE` on existing keys, a restart, a replica's full sync)
  hands its vectors over the same way. A graph of fewer than 1,000 nodes links each vector
  in the write.
- **Vectors written while KNN searches keep the server busy do not wait behind them.** A worker runs
  its connections' commands one after another. While vectors are being written (one
  in the last second) and KNN `FT.SEARCH`es, with the links made in the writes, take half the
  workers' time or more (the searches a tenth at least), the searches (from 0.3 ms each on average)
  and the links of the written vectors run on threads of their own, as many as `--threads`; the
  connection that sent a search waits for it there. While searches wait, the links have a third of
  those threads' time, whatever a link takes, and all of it while none does. A written vector is in
  the backlog when its write is answered. A write (`HSET`, `HMSET`) that finds as many vectors there
  as there are threads (4 at least) is answered once a link has ended for it, its worker serving
  others meanwhile: so a client that writes as fast as it is answered writes at the pace of the
  links and leaves the searches two thirds of the time. Where a write cannot wait (in `EXEC` or a
  script, `JSON.SET`, a replica's stream), one that finds the backlog full links its own vector, and
  that comes off the links' third. The time the slow log has for such a search or write includes
  what it waited for a thread or for room. With `search-index-threads 0` each write links its own
  vector all the same. With no vector written, or with searches shorter than that, all of it stays
  on the workers, and so it does where the only vectors written go to a FLAT index in `MULTI`/`EXEC` or in a script that runs alone. In
  a cluster, a search that asks other masters stays on its worker. The searches get what CPU time
  the links leave: the numbers are in
  [PERFORMANCE.md](PERFORMANCE.md#vectors-written-beside-knn-searches).
- `FT.INFO` shows the backlog as `hnsw_backlog` (and `backlog` per field under
  `hnsw_indexes`), and as `hnsw_backlog_bytes` the memory it holds, the helpers' queued
  jobs included: at most one a waiting key, so writes over the same keys do not grow it.
  A graph dropped (`FT.DROPINDEX`, `FLUSHALL`) or replaced by a compaction is freed at
  once, whatever its jobs. `hnsw_live_count` counts the graph's nodes, so it trails the documents
  while the backlog is not empty; `num_docs` does not.
- **A KNN search looks at no fewer than 50 candidates**, whatever `EF_RUNTIME` says (the
  default is 10, as in Redis). So the default answers with the recall Redis gives at about
  `EF_RUNTIME 50`, and costs about what that costs; compare the two at the same recall, not
  the same `EF_RUNTIME`.
- **A KNN walks through the graph nodes of documents that left the index** (deleted,
  expired, or written with another vector) and never returns them; an unfiltered
  search walks through at most four times its `EF_RUNTIME` (at least 256) of them, a
  filtered one at most its `EF_RUNTIME` (at least 64). A graph is compacted whatever
  way its documents leave it: the compaction worker looks every 500 ms and compacts
  a graph past 64 removed nodes and a fifth of its size.
- Measured numbers are in [PERFORMANCE.md](PERFORMANCE.md#vector-index-builds).

## `GEOSHAPE` fields

A `GEOSHAPE` field holds a shape in WKT, as in Redis 8.10: `POINT(x y)` or
`POLYGON((x y, …), (hole), …)`, nothing else (`LINESTRING`, `MULTI…` and the
rest are refused). Its coordinate system follows the type:
`GEOSHAPE FLAT` (the plane) or `GEOSHAPE SPHERICAL` (the default: `lon lat` in
degrees). It takes `SORTABLE`, `NOINDEX` and `INDEXMISSING`.

On a `FLAT` field a coordinate is 0 or between 1e-100 and 1e100 in magnitude,
so that no product the checks and predicates form can overflow or underflow.
A stored value outside that leaves its document in the index without a shape,
counted in `hash_indexing_failures`; a query's shape outside it is refused.
`SPHERICAL` coordinates are angles and have no such limit.

```
FT.CREATE shapes ON HASH PREFIX 1 shape: SCHEMA geom GEOSHAPE FLAT
HSET shape:1 geom "POLYGON((0 0, 10 0, 10 10, 0 10, 0 0))"
FT.SEARCH shapes "@geom:[WITHIN $area]" PARAMS 2 area "POLYGON((-1 -1, 11 -1, 11 11, -1 11, -1 -1))" DIALECT 2
```

- **Queries:** `@field:[WITHIN $p]`, `[CONTAINS $p]`, `[INTERSECTS $p]` and
  `[DISJOINT $p]`, the shape always a parameter, from `DIALECT 2` on. In
  dialect 1 (the default, `search-default-dialect`) and with the WKT written
  in the query, the clause is a syntax error, as in Redis. `WITHIN` and
  `CONTAINS` do not count a point on an edge or a corner: such a point
  intersects the shape but is not within it. A point is never within, nor
  contains, another point. A shape clause scores 0.
- **Values that are no shape:** a HASH value that is not WKT, a polygon that
  crosses itself, has a spike, has no area, or has a hole outside it or
  inside another hole, leaves its document in the index without a shape in
  that field, and counts as a failure in `FT.INFO`'s
  `hash_indexing_failures`, with Redis's error. `POINT EMPTY` is refused too
  (Redis keeps it, with coordinates of no use). On JSON the field takes a
  string; a number, boolean, object or array (even of strings) leaves the
  whole document out of the index, as in Redis.
- **Edges and rounding:** a point a rounding step from an edge is on it; the
  step grows with the coordinates, so near 1e9 a point 1e-7 inside an edge
  is on it, as in Redis.
- **SPHERICAL:** an edge is the shorter great-circle arc between its points,
  so a polygon with an edge across the antimeridian is the narrow one there.
  Coordinates are not range checked, as in Redis. Redis measures edges on
  the WGS84 ellipsoid with an approximation; the two can decide a point
  within about 0.01 degree of a long edge differently (north of the edge
  from `0 60` to `90 60`, Redis puts it near latitude 67.8 at longitude 45,
  the great circle at 67.79). A SPHERICAL polygon, stored or queried, must
  fit within 44.5 degrees of the middle of its points (about 4,900 km):
  a larger stored one is a failure when it is written (the document stays,
  without a shape), and a larger query shape is an error. Redis takes
  larger ones; this keeps any two shapes that may meet comparable in one
  projection.
- **Limits:** a shape has at most 32,768 points. Checking a polygon takes at
  most 16,777,216 steps (pairs of its segments, and the points its holes
  are located by). A query has at most 16 shape clauses. Its shape clauses
  together take at most 134,217,728 steps (shapes looked at, segment pairs,
  point tests) over the documents they measure, `TIMEOUT 0` too, and the
  query answers an error past that. That is about a second of one worker
  for the costliest shapes (a release build on a 4-CPU Azure D4s_v5), and
  `search-geoshape-max-steps` (`CONFIG SET`, the configuration file) sets
  it; a `TIMEOUT` ends them sooner, with
  `Timeout limit was reached`. In `MULTI`/`EXEC` and in a script run alone,
  where every other command waits for it, the steps are a sixteenth of
  that. `FT.HYBRID` gives each of its two queries half. What the clauses
  keep of their answers (a bit and 16 bytes a matching document) is at
  most 64 MiB a query, an error past that. Bounding boxes come first: a
  document whose box rules it out costs no segment loop. `DISJOINT` finds
  only documents that hold a shape, as in Redis.
- **Storage:** each document's shape is parsed once, when it is written, and
  kept with the document's other postings; a query reads no WKT of the
  documents it measures. The shapes are counted in the index's memory
  (`used_memory`, `maxmemory`) and in `FT.INFO`'s `postings_shape_bytes`
  and `geoshapes_sz_mb`. `FT.INFO` lists the field as `type GEOSHAPE
  coord_system FLAT`; `FT.EXPLAIN` writes the clause `GEOSHAPE{2 <wkt>}`,
  the number being the predicate (1 `CONTAINS`, 2 `WITHIN`, 3 `DISJOINT`,
  4 `INTERSECTS`).

## Persistence and restarts

- Native snapshots (**`dump.kdb`**) store the **keys**, the **index schemas**, and, when you **`SAVE` / `BGSAVE`** with indexes populated, the **HNSW graph** of each vector field, so search quality after a restart matches the graph you had before shutdown.
- While search indexes are being rebuilt at startup, most commands return **`LOADING`** until the rebuild finishes; **`PING`**, **`INFO`** and a few other commands still work.
- Documents that a query finds level (equal `SORTBY` values, the same score, vectors as near) come in the order they were written, as in Redis: `SORTBY … ASC` first written first, `DESC` the reverse. A write that names a field of the index makes its document the last written. Snapshots keep that order (their document order section), the AOF replays it, and a replica has its master's.
- Limits of that order: `HEXPIRE` of an indexed field leaves the document where it is; with KNN and `k` below the number of vectors at the same distance, which of those are returned is not decided by the order they were written in; with `aof-preamble no`, the order after an AOF rewrite is that of the rewritten file; `FT.HYBRID` does not use it; a replica fed from its master's stream can order level documents written at the same time from different connections otherwise than its master, so a `LIMIT` page that ends among them can differ; an index of vector fields only keeps the order of the keys; the documents written after an `FT.CREATE` while its first walk is still filling the index, saved in that window, load in the order of their keys. A `RENAME` keeps the document's place, as in Redis. `FT.AGGREGATE` gives groups in the order of their first documents written.
- After a large ingest, run **`SAVE`** (or schedule **`BGSAVE`**) so the next start reloads the graph from disk instead of rebuilding it from the hashes.
