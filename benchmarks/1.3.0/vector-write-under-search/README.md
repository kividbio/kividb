# Vector index: upserts beside KNN searches (#1183)

octelium's own vector backend code (`cluster/rscserver/rscserver`,
octelium/octelium commit 2cf56e84, go-redis) drives the server:

- search: `srvVector.SearchVectors`: `FT.SEARCH` with a partition TAG filter,
  KNN 4 and SORTBY, then `MGET`;
- write: `vectorBackendSearch.upsert`: `FT._LIST`, `MULTI` { `HSET`, `SET`,
  `PEXPIRE` } `EXEC`, then a count `FT.SEARCH ... LIMIT 0 0`.

100,000 vectors of 384 dimensions in 125 partitions are loaded first. Then 64
searchers run for 15 seconds beside one paced writer that starts an upsert
every 1/rate seconds (at most 64 in flight), at 0, 500 and 2,000 upserts a
second. The server is held to cpus 0-1 (`--threads 2`, persistence off), the
load to cpus 2-7. Servers take turns within one run.

## Run it

On an 8-vCPU Linux machine with Go, Docker (for `redis:8.12`), `redis-cli`
and `python3`:

    git clone https://github.com/octelium/octelium && cd octelium
    git checkout 2cf56e84
    cp /path/to/kividb/benchmarks/1.3.0/vector-write-under-search/zz_bench1183_test.go cluster/rscserver/rscserver/
    go test -c -o ~/i1183/kvbench ./cluster/rscserver/rscserver
    cd /path/to/kividb
    benchmarks/1.3.0/vector-write-under-search/run.sh out 3 /path/kividb-before /path/kividb-after redis
    ALGO=FLAT benchmarks/1.3.0/vector-write-under-search/run.sh out-flat 2 /path/kividb-before /path/kividb-after redis
    python3 benchmarks/1.3.0/vector-write-under-search/summ.py out/results.txt

`VARIANTS` switches parts of the upsert off to see what each costs: `full`
(the real upsert), `noevict`, `nolist`, `nomulti`, `hsetonly`, `countonly`,
`setonly`.

Build both KiviDB binaries with one toolchain on the machine that runs them.

## Result (2026-12-14, Azure D8s_v5, both binaries built on it)

Searches a second and upserts a second completed, lowest to highest of the
repetitions. `before` is master at 957b0f11, `after` is this change.

HNSW (3 repetitions):

| 64 searchers | before | after | Redis 8.12 |
|---|---|---|---|
| no writes | 3,183-3,186 | 2,956-3,047 | 4,801-4,817 |
| 500 upserts/s offered | 439-443, 279-281 w/s | 1,017-1,052, 496-497 w/s | 1,666-1,679, 498-499 w/s |
| 2,000 upserts/s offered | 424-434, 275-276 w/s | 805-817, 526-533 w/s | 720-738, 656-659 w/s |

Search p99 at 500 upserts/s: before 174-176 ms, after 74-80 ms, Redis
74-76 ms.

FLAT, the index type octelium creates (2 repetitions):

| 64 searchers | before | after | Redis 8.12 |
|---|---|---|---|
| no writes | 7,060-7,063 | 7,033-7,110 | 5,467-5,496 |
| 500 upserts/s offered | 1,166-1,227, 497 w/s | 6,230-6,297, 499 w/s | 4,497-4,568, 499 w/s |
| 2,000 upserts/s offered | 750-770, 491-500 w/s | 4,001-4,032, 1,831 w/s | 2,616-2,644, 1,486 w/s |

The HNSW "no writes" row depends on how the 16-connection load lays the graph
out, not on the search path: loaded from one connection the same two binaries
give 3,359-3,360 (before) and 3,513-3,540 (after), in `results/serial.log`.

Where KiviDB is behind: HNSW with no writes (Redis 1.5x) and HNSW at 500
upserts a second (Redis 1.6x the searches). What is left there is the cost of
the inserts and of filtered KNN themselves on two CPUs, not waiting.

A later change keeps these gains if, on one machine, `after` rows at 500 and
2,000 upserts a second stay at least twice the searches of a build of
957b0f11 on HNSW and three times on FLAT, with the offered 500 upserts a
second completed.

Raw rows are in `results/` (`main1` HNSW, `flat1` FLAT, `brk1` and `brkB` the
variants). There `kividb-master` is `before`, `kividb-fixB` is `after`, and
`kividb-fixA` is the count change alone.
