# Data types at 100 B and 2 KB: lists, hashes, sets, sorted sets, counters (1.3.0)

This is the 1.2.0 data-type suite ([benchmarks/1.2.0/datatypes](../../../1.2.0/datatypes/README.md)) run again for
KiviDB 1.3.0 on one Azure arm64 server and two arm64 load generators. It measures eleven commands on five data types, with
100-byte and 2-KB values, at pipeline 1 and 16: KiviDB 1.3.0 with `--threads 32` (every core of the server, the headline
row), KiviDB 1.3.0 with its default worker count, KiviDB 1.2.2 with `--threads 32`, Redis 8.10.3 (io-threads), Redis 8.10.3
Cluster (32 shards), Valkey 9.1.3 (io-threads) and Dragonfly 2.0.2. Apache kvrocks 2.17.0 keeps its data in RocksDB on disk,
so it is a different class of store and has its own table. The same session ran KiviDB 1.2.2 alongside 1.3.0, so the two
builds are compared on the same hardware, in alternating rounds.

**Two sessions, two 1.3.0 builds.** The first session (2026-12-14) measured the whole matrix with the 1.3.0 build `957b0f11`.
Afterwards the storage of sorted sets (small sorted sets keep their order in one array) and of lists with large elements
(blocks from the value slabs) changed. The second session (2026-12-15, new VMs of the same sizes in the same region) measured
the affected rows again with the final 1.3.0 build, `cb78c223`, and 1.2.2 on the same machines, and the memory of 100k hashes, sets, sorted
sets and lists. The rows measured again are LPUSH and LPOP at both value sizes, LRANGE_100 at 2 KB, and ZADD and ZRANGE at both
value sizes, plus the four control rows described in "Two sessions" below. **Every KiviDB 1.3.0 and 1.2.2 number in the
LPUSH, LPOP, ZADD and ZRANGE rows, LRANGE_100 at 2 KB, and in the memory table is from the second session. All other KiviDB
numbers (hashes, sets, counters, LRANGE_100 at 100 B) are from the first session; the changes between the two builds do not
touch the code of those commands, and the control rows measured in both sessions confirm it (below).** The competitors' numbers
are from the first session (the changes do not affect them); only their list memory rows were measured in the second.

**Short version.**

- **100-byte values, pipeline 16:** KiviDB 1.3.0 runs eight of the commands (LPUSH, LPOP, HSET, HGET, SADD, SISMEMBER,
  ZADD, INCR) at 4.1-8.4M ops/s; HGETALL and ZRANGE (1.8M) and LRANGE_100 (205k) are capped by the network. That is
  2.0-22x Redis 8.10.3 (io-threads 8) and 1.8-20x Valkey 9.1.3 (io-threads 6) on every command. Against Dragonfly 2.0.2 it
  is ahead on eight of 11 commands (1.3-1.7x) and level on HGETALL, LRANGE_100 and ZRANGE (within 2%). Redis Cluster with 32
  shards is ahead on ZRANGE (+20%) and on LRANGE_100 (+4%, inside its 59% spread); KiviDB is ahead on the other nine
  (1.0-2.8x). p99 is 0.48-0.86 ms on every row the network does not cap.
- **2 KB values:** the network decides. At pipeline 16 KiviDB 1.3.0 is within 5% of Dragonfly on every command (LPUSH 1.78M
  against 1.74M) and 1.0-14x Redis and Valkey. The rows with 20-KB and 200-KB replies (HGETALL, ZRANGE, LRANGE_100) are the
  same for every engine.
- **Pipeline 1, 100 B:** KiviDB 1.3.0 answers fastest of every engine (p50 0.32-0.38 ms) and serves 1.30-1.64M ops/s on
  every command except LRANGE_100 (273k). These rows are client-limited: the two load generators are 80-92% busy on them,
  so they are lower bounds for KiviDB.
- **1.3.0 against 1.2.2:** within the run-to-run spread on 39 of 42 rows, ahead on 3, behind on none. LPUSH with 2-KB values
  runs at 1.78M ops/s at pipeline 16 (1.2.2: 1.81M) and 1.17M at pipeline 1 (1.19M). 1.3.0 is ahead on 100-B pipeline-1 INCR
  (+13%), 100-B pipeline-16 SADD (+18%) and 2-KB pipeline-1 HSET (+21%). 2-KB pipeline-16 ZADD is level: 1.3.0 is 1.71M, level
  with the first session's 1.79M, and 1.2.2's runs in this session range 0.72-1.39M. The one row below 1.2.2 by more than 5% is 100-B pipeline-16 LPUSH:
  5.75M against 6.18M (-7%, in each of the three rounds, inside the 7% and 16% spreads).
- **Memory:** 100-B hashes take 169 MiB in 1.3.0 against 252 in 1.2.2 (Redis 142); 100-B sorted sets take **193 MiB against
  217** (Redis 250, Dragonfly 160); 100-B lists 110 against 151 (Redis 128, Dragonfly 126); sets are the same. With 2-KB values
  the sorted set takes 2105 MiB against 2069 (+2%) and the list 1984 against 2012; hashes, sets and lists take 15-22% less
  than Redis, Valkey and Dragonfly.
- **kvrocks** (disk-backed) wrote at 0.3-7% of KiviDB's rate at pipeline 16, read from its cache at 0.2-0.5x KiviDB's rate
  on HGET and SISMEMBER, and is ahead of every in-memory engine on LRANGE_100 at 100 B (and on HGETALL and ZRANGE at
  2 KB, with spreads of 4-132%).

## Hardware and placement

| | server | clients (2 VMs) |
|---|---|---|
| VM | Azure `Standard_D32ps_v5` | 2 x Azure `Standard_D16ps_v5` |
| CPU | 32 vCPU, Ampere Altra (Neoverse-N1, arm64) | 16 vCPU each, same CPU |
| memory | 128 GB | 64 GB each |
| OS | Ubuntu 24.04.5, kernel 7.0.0-1017-azure | same |
| network | accelerated networking | accelerated networking |

Region swedencentral. Each VM is in its own resource group (created with `spotvm.sh`), so the groups do not share a
network: the clients reach the server on its public address, and the server starts the clients' memtier processes over
ssh. Network rules let the clients reach the server's ports 7001-7100, and the server reach itself on 7001-7100 and
17001-17100 (Redis Cluster's bus, announced with `--cluster-announce-ip`). One engine runs on the server at a time, alone,
on all 32 vCPUs; Docker is installed for the engines that ship as images (netfilter conntrack is active for every engine
alike). The 1.2.0 suite ran on x86 (`Standard_D16ds_v5` server, `Standard_D48s_v5` client, koreacentral); these are
different machines, so absolute numbers do not carry from one README to the other. KiviDB 1.2.2 is re-measured here on
the new hardware for that reason.

memtier_benchmark 2.5.2 (built from source on each client) reports its own CPU use: `client_cpu_pct_max` in
`results/summary.csv`. Where it is above 80% the row is limited by the clients, not by the server; for KiviDB 1.3.0 that
is 15 of the 21 pipeline-1 rows (81-92% busy; INCR, HGET, HGETALL, SISMEMBER, ZRANGE and LPOP at 100 B among them). Those
rows measure at least what is shown.

## Engines and flags

| engine | version | how it ran | flags |
|---|---|---|---|
| KiviDB | 1.3.0 (`957b0f11` in the first session, `cb78c223` in the second), default build | the release `linux-aarch64` tarball of each build | `--threads 32`, `--protected-mode no`, `save ""` |
| KiviDB | 1.3.0 | same | default worker count (30), otherwise the same |
| KiviDB | 1.2.2 | the v1.2.2 GitHub release `linux-aarch64` tarball (checked against its `SHA256SUMS.txt`) | `--threads 32`, otherwise the same |
| Redis | 8.10.3 | built from source (`make`, jemalloc) | `--io-threads 8 --save "" --appendonly no` |
| Redis Cluster | 8.10.3 | 32 primaries, one per vCPU, each pinned with `taskset`, no replicas | `--cluster-enabled yes --save "" --appendonly no --cluster-announce-ip <server>`, no io-threads |
| Valkey | 9.1.3 | `valkey/valkey:9.1.3`, host network | `--io-threads 6 --save "" --appendonly no` |
| Dragonfly | 2.0.2 | `docker.dragonflydb.io/dragonflydb/dragonfly:v2.0.2`, host network | `--proactor_threads 32 --maxmemory 48gb --dbfilename ""` |
| kvrocks | 2.17.0 | `apache/kvrocks:2.17.0`, host network, data on the VM's 128 GB OS disk (Premium SSD; this VM size has no local NVMe) | the image's `kvrocks.conf` plus `--workers 32` |

The io-threads settings are the ones the 1.2.0 suite chose on 16 vCPUs (Redis 8, Valkey 6); they were not swept again for
32 vCPUs. Garnet was not part of the 1.2.0 data-type suite and is not run here.

## Workload

The same as the 1.2.0 suite: the same keys, values and request counts for every engine; per value size and data type a
`FLUSHALL`, a load, and then per command and pipeline depth one warm-up run (a quarter of the requests, not recorded) and
three measured runs. Keys are drawn uniformly at random; every connection has its own random sequence.

| group | keys | loaded with | commands measured |
|---|---|---|---|
| hash | `h:1..100000` | 10 fields `f0..f9`, V bytes each | `HGET k f5`, `HGETALL k` (10 fields), `HSET k f0 <V bytes>` (overwrites a field) |
| set | `s:1..100000` | 1 known member + 9 random members, V bytes each | `SISMEMBER k <known member>` (always a hit), `SADD k <new random member>` |
| zset | `z:1..100000` | 10 random members, V bytes each | `ZRANGE k 0 9 WITHSCORES`, `ZADD k 1 <new random member>` |
| list | `l:1..10000` | at least 100 elements of V bytes | `LRANGE k 0 99` |
| | `q:1..10000` | empty | `LPUSH k <V bytes>`, then `LPOP k` (3/4 as many pops as pushes) |
| counter | `c:1..1000000` | created by the warm-up | `INCR k` (value size does not apply: run once) |

V is 100 or 2048 bytes. Request counts per measured run are those of the 1.2.0 README (6M/24M for the point reads and
writes at 100 B, 3M for 2 KB, and so on; kvrocks gets a quarter of each).

**Rounds.** The three KiviDB configurations ran the whole matrix three times each, alternating with each other and with
the competitors: 1.3.0 (`--threads 32`), 1.2.2, 1.3.0 (default), Redis, 1.2.2, 1.3.0, 1.3.0 (default), Valkey, Dragonfly,
1.3.0, 1.2.2, 1.3.0 (default), Redis Cluster, kvrocks (`harness/session.sh`,
`harness/session-cluster-kvrocks.sh`). The KiviDB medians are over 9 runs (3 rounds x 3 runs, each round loading afresh),
the others' over 3. Memory was measured in the first round.

The second session ran the cells it measures again in the same order and the same three rounds: KiviDB 1.3.0
(`--threads 32`), KiviDB 1.2.2, KiviDB 1.3.0 (default), three times (`harness/session-recheck.sh`; the cells are chosen with
`ONLY_CMDS` in `harness/datatypes.sh`), then the list memory test for Redis, Valkey and Dragonfly. `harness/merge_recheck.py`
puts its runs into the first session's folders in place of the first session's runs of the same cells.

Connections: 32 memtier threads with 16 connections each (512) at pipeline 1, and 32 x 4 (128, so 2,048 requests in
flight) at pipeline 16, as in 1.2.0, split evenly over the two clients (16 threads each); both clients run each run at the
same time. The throughput of a run is the sum of the two clients'; p50, p99 and p99.9 are the mean of the two clients'
percentiles (`harness/merge_clients.py`). In cluster mode memtier opens those per shard.

## What differs from the 1.2.0 run

- arm64 server and clients (above), swedencentral, two clients instead of one, and the clients reach the server over its
  public address instead of a private network. The latencies include that path (KiviDB's pipeline-1 p50 is 0.32-0.38 ms).
- memtier runs with `--randomize` (each client draws its own seed; with the fixed seed both clients would send the same
  keys).
- A memtier run that does not finish in 60 s (300 s for one kvrocks cell) is stopped and run again, up to four times (`retries.log` in each engine's raw folder: 198 for Redis Cluster, 20 for
  kvrocks, none for the other engines).
- **Redis Cluster at pipeline 1 has no result for LPUSH, LPOP, HSET, SADD, ZADD (100 B and 2 KB) and INCR.** memtier's
  cluster mode does not finish a write run at pipeline 1 over this network path: some connections stop receiving
  requests before the count is reached and the run never ends (four tries each, and again with timed runs, all
  stopped at the limit). The cluster's read rows at pipeline 1 and all of its pipeline-16 rows completed; its SISMEMBER 2 KB
  pipeline-1 cell has two runs. The tables show `n/a` for these cells.
- kvrocks: ZADD at 2 KB, pipeline 1 has one run (the others reached the 60-s limit under RocksDB's write throttling), and
  ZRANGE at 2 KB, pipeline 16 has six (the cell was run again with the 300-s limit).
- Redis Cluster's pipeline-16 rows have spreads of 8-184%, and its load generators were 78-89% busy on HGET, SISMEMBER and
  ZRANGE at 100 B (below 75% elsewhere): treat those three as lower bounds. A first Redis Cluster pass was stopped after its memory pass and its first tables (the runs there needed
  many repeats); it is kept in `results/raw.tar.gz` under `aborted-cluster-attempts` and is not in any table.

## Two sessions

The second session measured four rows from other data types as well, with the same method (9 runs each, three rounds), to
show that the rest of the suite is where it was in the first session: HGET at 100 B (the suite has no plain GET), HSET at 2 KB,
SADD at 100 B and INCR, each at pipeline 1 and 16. They are not part of the tables above; `results/controls.csv` has them.

| row | KiviDB 1.3.0, first session | KiviDB 1.3.0, second session | change | KiviDB 1.2.2, first session | KiviDB 1.2.2, second session | change |
|---|---|---|---|---|---|---|
| HGET 100 B, p1 | 1.54M (9.1%) | 1.56M (8.4%) | +1.7% | 1.46M (6.1%) | 1.45M (9.9%) | -1.1% |
| HGET 100 B, p16 | 6.96M (6.1%) | 6.76M (8.0%) | -2.9% | 7.07M (8.9%) | 6.81M (10.0%) | -3.6% |
| HSET 2 KB, p1 | 1.26M (7.3%) | 1.33M (11.5%) | +5.2% | 1.04M (10.7%) | 1.06M (11.7%) | +1.9% |
| HSET 2 KB, p16 | 1.60M (13.6%) | 1.60M (5.8%) | +0.3% | 1.61M (16.9%) | 1.62M (10.0%) | +1.0% |
| SADD 100 B, p1 | 1.45M (7.1%) | 1.46M (9.7%) | +1.0% | 1.35M (7.6%) | 1.33M (6.7%) | -1.1% |
| SADD 100 B, p16 | 6.18M (11.2%) | 6.00M (21.5%) | -2.8% | 5.25M (15.3%) | 5.27M (12.1%) | +0.5% |
| INCR, p1 | 1.64M (6.8%) | 1.56M (8.4%) | -4.7% | 1.45M (9.0%) | 1.47M (9.6%) | +1.4% |
| INCR, p16 | 8.42M (6.0%) | 8.12M (9.1%) | -3.5% | 8.04M (6.6%) | 7.96M (13.9%) | -1.0% |

Every control row is within the larger of its two spreads of the first session's median, for both builds (the 1.2.2 rows
differ by -3.6% to +1.9%, the 1.3.0 rows by -4.7% to +5.2%). The two sessions ran on different VMs of the same sizes, so this
is also the size of the difference between two sessions of the same build.

## Results

![100 B, pipeline 16](charts/throughput-100B-p16.png)

![100 B, pipeline 1](charts/throughput-100B-p1.png)

![2 KB, pipeline 16](charts/throughput-2048B-p16.png)

![2 KB, pipeline 1](charts/throughput-2048B-p1.png)

p99 latency: [100 B p16](svg.tar.gz), [100 B p1](svg.tar.gz),
[2 KB p16](svg.tar.gz), [2 KB p1](svg.tar.gz). kvrocks against KiviDB and Redis:
[100 B p16](svg.tar.gz), [100 B p1](svg.tar.gz),
[2 KB p16](svg.tar.gz), [2 KB p1](svg.tar.gz).

![Memory after loading each data type](charts/memory-by-type.svg)

### Tables

#### 100 B values, pipeline 1

ops/s: median of 9 runs (3 rounds) for the KiviDB rows, of 3 for the others (spread = (max-min)/median). Latency: p50 / p99 / p99.9 in ms. `*` = best ops/s in the row.

| command | KiviDB 1.3.0 (--threads 32) | KiviDB 1.3.0 (default workers) | KiviDB 1.2.2 (--threads 32) | Redis 8.10.3 | Redis Cluster x32 | Valkey 9.1.3 | Dragonfly 2.0.2 |
|---|---|---|---|---|---|---|---|
| LPUSH | 1.50M (4.4%)<br>0.33 / 0.75 / 1.62 | *1.50M* (3.3%)<br>0.34 / 0.70 / 1.43 | 1.44M (10.5%)<br>0.35 / 0.83 / 1.70 | 378k (4.4%)<br>1.36 / 1.93 / 2.53 | n/a | 382k (6.2%)<br>1.33 / 1.71 / 2.10 | 1.08M (1.5%)<br>0.46 / 0.89 / 1.40 |
| LPOP | 1.54M (8.8%)<br>0.32 / 0.71 / 1.55 | *1.55M* (8.2%)<br>0.33 / 0.64 / 1.43 | 1.43M (8.8%)<br>0.35 / 0.82 / 1.73 | 354k (5.0%)<br>1.44 / 1.99 / 2.68 | n/a | 384k (9.8%)<br>1.33 / 1.82 / 2.21 | 1.08M (6.3%)<br>0.47 / 0.88 / 1.38 |
| LRANGE_100 | *273k* (45.2%)<br>0.94 / 8.06 / 9.79 | 233k (62.2%)<br>0.98 / 8.03 / 9.98 | 259k (39.9%)<br>0.95 / 8.14 / 9.95 | 120k (5.4%)<br>4.58 / 4.99 / 9.09 | 182k (30.5%)<br>0.72 / 18.11 / 252.93 | 155k (10.1%)<br>3.78 / 4.22 / 4.99 | 246k (8.5%)<br>1.16 / 7.68 / 8.41 |
| HSET | 1.53M (8.0%)<br>0.33 / 0.63 / 1.46 | *1.53M* (6.6%)<br>0.33 / 0.61 / 1.33 | 1.42M (7.8%)<br>0.35 / 0.76 / 1.59 | 538k (1.1%)<br>0.95 / 1.51 / 1.94 | n/a | 365k (0.6%)<br>1.41 / 1.68 / 2.10 | 1.11M (4.9%)<br>0.44 / 0.87 / 1.37 |
| HGET | 1.54M (9.1%)<br>0.32 / 0.61 / 1.42 | *1.55M* (8.0%)<br>0.33 / 0.58 / 1.33 | 1.46M (6.1%)<br>0.34 / 0.71 / 1.57 | 565k (7.5%)<br>0.91 / 1.46 / 1.88 | 1.04M (48.9%)<br>1.60 / 8.21 / 17.54 | 370k (3.3%)<br>1.39 / 1.67 / 2.09 | 1.14M (5.6%)<br>0.43 / 0.84 / 1.26 |
| HGETALL | 1.38M (25.9%)<br>0.36 / 0.71 / 1.79 | *1.43M* (15.6%)<br>0.37 / 0.61 / 1.38 | 1.37M (17.4%)<br>0.39 / 0.73 / 1.70 | 372k (2.6%)<br>1.42 / 1.76 / 2.49 | 719k (41.2%)<br>0.50 / 10.18 / 21.31 | 238k (5.1%)<br>2.16 / 2.45 / 2.73 | 946k (14.2%)<br>0.53 / 1.00 / 1.51 |
| SADD | 1.45M (7.1%)<br>0.34 / 0.86 / 1.89 | *1.46M* (6.9%)<br>0.35 / 0.70 / 1.44 | 1.35M (7.6%)<br>0.37 / 0.84 / 1.64 | 395k (14.4%)<br>1.30 / 1.95 / 2.49 | n/a | 366k (6.2%)<br>1.40 / 1.70 / 2.06 | 1.14M (3.4%)<br>0.45 / 0.87 / 1.30 |
| SISMEMBER | 1.55M (9.7%)<br>0.32 / 0.63 / 1.48 | *1.55M* (10.7%)<br>0.33 / 0.58 / 1.29 | 1.46M (3.5%)<br>0.34 / 0.69 / 1.52 | 591k (2.6%)<br>0.86 / 1.35 / 1.75 | 941k (63.7%)<br>1.08 / 8.83 / 17.92 | 367k (2.5%)<br>1.39 / 1.67 / 2.04 | 1.19M (3.8%)<br>0.42 / 0.83 / 1.30 |
| ZADD | 1.30M (10.2%)<br>0.38 / 0.92 / 2.11 | *1.30M* (10.1%)<br>0.40 / 0.83 / 1.46 | 1.25M (11.6%)<br>0.40 / 0.86 / 1.72 | 180k (17.7%)<br>2.83 / 3.26 / 5.31 | n/a | 217k (14.3%)<br>2.37 / 2.74 / 2.94 | 1.04M (3.5%)<br>0.50 / 0.90 / 1.30 |
| ZRANGE | 1.36M (14.2%)<br>0.38 / 0.70 / 1.53 | *1.36M* (10.5%)<br>0.38 / 0.66 / 1.52 | 1.33M (10.1%)<br>0.40 / 0.78 / 1.75 | 306k (6.5%)<br>1.67 / 2.01 / 3.20 | 561k (21.9%)<br>0.49 / 10.27 / 18.56 | 338k (7.7%)<br>1.53 / 1.98 / 2.25 | 884k (9.3%)<br>0.57 / 1.03 / 1.51 |
| INCR | *1.64M* (6.8%)<br>0.32 / 0.62 / 1.48 | 1.59M (6.1%)<br>0.32 / 0.60 / 1.31 | 1.45M (9.0%)<br>0.34 / 0.77 / 1.66 | 615k (4.8%)<br>0.83 / 1.24 / 1.59 | n/a | 404k (2.3%)<br>1.27 / 1.54 / 2.02 | 1.15M (4.7%)<br>0.43 / 0.83 / 1.30 |

The KiviDB 1.3.0 and 1.2.2 numbers of the rows LPUSH, LPOP and LRANGE_100 at 2 KB, LPUSH and LPOP at 100 B, and ZADD and ZRANGE at both sizes are from the second session (final 1.3.0 build, `cb78c223`; see "Two sessions"); every other KiviDB number is from the first session (1.3.0 build `957b0f11`, which does not differ in the code those rows use).

#### 100 B values, pipeline 16

ops/s: median of 9 runs (3 rounds) for the KiviDB rows, of 3 for the others (spread = (max-min)/median). Latency: p50 / p99 / p99.9 in ms. `*` = best ops/s in the row.

| command | KiviDB 1.3.0 (--threads 32) | KiviDB 1.3.0 (default workers) | KiviDB 1.2.2 (--threads 32) | Redis 8.10.3 | Redis Cluster x32 | Valkey 9.1.3 | Dragonfly 2.0.2 |
|---|---|---|---|---|---|---|---|
| LPUSH | 5.75M (7.1%)<br>0.34 / 0.72 / 1.18 | 5.61M (9.2%)<br>0.34 / 0.68 / 1.04 | *6.18M* (15.7%)<br>0.31 / 0.69 / 1.09 | 623k (5.4%)<br>3.28 / 3.65 / 6.61 | 3.25M (15.0%)<br>2.86 / 7.57 / 15.87 | 613k (3.9%)<br>3.33 / 3.65 / 3.81 | 3.88M (2.6%)<br>0.51 / 0.97 / 1.46 |
| LPOP | *6.57M* (9.1%)<br>0.29 / 0.64 / 1.14 | 6.47M (17.6%)<br>0.29 / 0.58 / 1.00 | 5.85M (22.8%)<br>0.29 / 0.73 / 8.40 | 552k (5.2%)<br>3.66 / 7.46 / 8.08 | 2.39M (70.0%)<br>2.24 / 7.33 / 124.29 | 588k (2.1%)<br>3.46 / 3.95 / 4.83 | 3.95M (5.6%)<br>0.53 / 0.98 / 1.88 |
| LRANGE_100 | 205k (16.8%)<br>9.66 / 30.34 / 50.05 | 203k (11.3%)<br>9.70 / 30.14 / 45.05 | 210k (9.9%)<br>9.21 / 39.55 / 60.29 | 101k (3.0%)<br>20.48 / 31.55 / 36.73 | *213k* (59.4%)<br>19.01 / 399.36 / 792.58 | 114k (1.4%)<br>17.92 / 26.50 / 31.81 | 205k (3.6%)<br>9.82 / 29.31 / 40.32 |
| HSET | *6.63M* (9.3%)<br>0.29 / 0.60 / 1.05 | 6.62M (6.2%)<br>0.29 / 0.54 / 0.72 | 6.34M (7.0%)<br>0.30 / 0.62 / 1.10 | 876k (3.3%)<br>2.35 / 2.69 / 4.78 | 5.18M (42.7%)<br>2.01 / 7.21 / 16.32 | 829k (1.2%)<br>2.48 / 2.64 / 2.81 | 4.26M (7.6%)<br>0.47 / 0.87 / 1.34 |
| HGET | 6.96M (6.1%)<br>0.27 / 0.57 / 0.88 | *7.08M* (9.7%)<br>0.28 / 0.52 / 0.75 | 7.07M (8.9%)<br>0.28 / 0.57 / 0.88 | 967k (2.6%)<br>2.06 / 4.24 / 4.43 | 5.59M (16.9%)<br>3.24 / 7.84 / 16.89 | 1.00M (4.5%)<br>2.06 / 2.29 / 2.45 | 4.18M (3.2%)<br>0.46 / 0.79 / 0.98 |
| HGETALL | 1.78M (8.0%)<br>0.74 / 5.04 / 5.47 | 1.80M (7.7%)<br>0.73 / 5.09 / 5.50 | 1.78M (13.8%)<br>0.73 / 5.05 / 5.55 | 482k (4.3%)<br>4.94 / 6.01 / 6.33 | 1.75M (17.4%)<br>5.92 / 18.37 / 221.18 | 331k (2.2%)<br>6.30 / 6.70 / 7.10 | *1.81M* (3.0%)<br>1.04 / 2.68 / 3.38 |
| SADD | *6.18M* (11.2%)<br>0.32 / 0.72 / 1.43 | 5.60M (21.4%)<br>0.33 / 0.61 / 0.86 | 5.25M (15.3%)<br>0.37 / 0.80 / 1.57 | 538k (23.9%)<br>3.89 / 4.64 / 7.84 | 4.10M (67.5%)<br>2.60 / 7.42 / 21.28 | 734k (49.9%)<br>2.47 / 5.44 / 5.62 | 3.87M (24.5%)<br>0.48 / 1.06 / 1.59 |
| SISMEMBER | *7.01M* (7.3%)<br>0.28 / 0.59 / 0.94 | 6.86M (6.2%)<br>0.28 / 0.53 / 0.76 | 6.90M (8.6%)<br>0.28 / 0.59 / 0.91 | 928k (8.3%)<br>2.22 / 2.53 / 4.48 | 5.85M (35.5%)<br>3.11 / 8.61 / 19.04 | 1.00M (0.7%)<br>2.04 / 2.21 / 2.40 | 4.44M (3.4%)<br>0.44 / 0.80 / 1.00 |
| ZADD | *4.09M* (13.4%)<br>0.49 / 0.86 / 1.90 | 3.63M (13.4%)<br>0.53 / 0.85 / 1.22 | 3.75M (26.1%)<br>0.52 / 0.99 / 1.59 | 185k (11.6%)<br>11.13 / 12.41 / 22.40 | 2.76M (17.9%)<br>2.52 / 9.54 / 121.28 | 207k (17.2%)<br>9.92 / 10.62 / 10.88 | 3.08M (7.8%)<br>0.59 / 1.39 / 2.28 |
| ZRANGE | 1.76M (13.5%)<br>0.75 / 4.91 / 5.55 | 1.75M (10.8%)<br>0.77 / 4.78 / 5.26 | 1.73M (9.4%)<br>0.77 / 4.82 / 5.49 | 428k (11.5%)<br>4.62 / 7.13 / 7.46 | *2.11M* (8.1%)<br>8.25 / 24.90 / 135.04 | 500k (6.8%)<br>4.19 / 4.69 / 5.01 | 1.76M (1.9%)<br>1.08 / 2.45 / 3.02 |
| INCR | *8.42M* (6.0%)<br>0.23 / 0.48 / 0.81 | 8.21M (5.7%)<br>0.23 / 0.44 / 0.59 | 8.04M (6.6%)<br>0.23 / 0.49 / 0.81 | 1.70M (5.5%)<br>1.19 / 1.47 / 2.47 | 2.99M (183.5%)<br>2.11 / 5.93 / 25.73 | 1.62M (4.9%)<br>1.25 / 1.50 / 1.60 | 5.14M (8.9%)<br>0.38 / 0.66 / 0.94 |

The KiviDB 1.3.0 and 1.2.2 numbers of the rows LPUSH, LPOP and LRANGE_100 at 2 KB, LPUSH and LPOP at 100 B, and ZADD and ZRANGE at both sizes are from the second session (final 1.3.0 build, `cb78c223`; see "Two sessions"); every other KiviDB number is from the first session (1.3.0 build `957b0f11`, which does not differ in the code those rows use).

#### 2 KB values, pipeline 1

ops/s: median of 9 runs (3 rounds) for the KiviDB rows, of 3 for the others (spread = (max-min)/median). Latency: p50 / p99 / p99.9 in ms. `*` = best ops/s in the row.

| command | KiviDB 1.3.0 (--threads 32) | KiviDB 1.3.0 (default workers) | KiviDB 1.2.2 (--threads 32) | Redis 8.10.3 | Redis Cluster x32 | Valkey 9.1.3 | Dragonfly 2.0.2 |
|---|---|---|---|---|---|---|---|
| LPUSH | 1.17M (24.4%)<br>0.43 / 1.03 / 2.10 | 1.17M (24.1%)<br>0.43 / 0.92 / 1.62 | *1.19M* (20.3%)<br>0.46 / 1.06 / 2.10 | 234k (29.8%)<br>2.17 / 2.65 / 4.13 | n/a | 269k (11.7%)<br>1.98 / 2.33 / 2.73 | 853k (4.8%)<br>0.58 / 1.06 / 1.56 |
| LPOP | 1.32M (26.1%)<br>0.43 / 1.08 / 2.25 | *1.45M* (31.9%)<br>0.43 / 0.96 / 1.94 | 1.28M (31.9%)<br>0.44 / 1.09 / 2.17 | 273k (13.1%)<br>1.85 / 2.65 / 3.62 | n/a | 289k (3.9%)<br>1.74 / 2.69 / 3.24 | 787k (1.0%)<br>0.64 / 1.16 / 2.21 |
| LRANGE_100 | 11k (14.3%)<br>49.53 / 125.18 / 301.06 | 11k (22.2%)<br>49.79 / 120.57 / 300.03 | 11k (21.1%)<br>49.02 / 134.91 / 311.30 | 11k (2.3%)<br>30.34 / 175.10 / 306.69 | *15k* (230.9%)<br>57.73 / 1138.69 / 2359.30 | 11k (1.3%)<br>32.38 / 265.73 / 405.50 | 11k (3.8%)<br>50.43 / 86.02 / 233.98 |
| HSET | *1.26M* (7.3%)<br>0.40 / 0.79 / 1.75 | 1.23M (6.0%)<br>0.41 / 0.79 / 1.51 | 1.04M (10.7%)<br>0.47 / 1.09 / 2.02 | 361k (3.9%)<br>1.45 / 2.20 / 2.77 | n/a | 298k (6.4%)<br>1.74 / 1.97 / 2.46 | 888k (2.2%)<br>0.57 / 1.04 / 1.50 |
| HGET | 1.05M (16.4%)<br>0.44 / 1.90 / 2.62 | 1.01M (10.4%)<br>0.45 / 1.88 / 2.64 | *1.05M* (14.9%)<br>0.45 / 1.75 / 2.63 | 361k (3.6%)<br>1.40 / 2.16 / 2.76 | 703k (15.3%)<br>0.53 / 10.46 / 19.20 | 361k (5.8%)<br>1.42 / 1.81 / 2.25 | 941k (11.4%)<br>0.52 / 1.08 / 1.75 |
| HGETALL | 126k (22.7%)<br>2.84 / 10.34 / 11.97 | 119k (28.2%)<br>2.46 / 10.27 / 14.43 | 105k (13.9%)<br>1.33 / 10.11 / 11.68 | 110k (1.4%)<br>4.54 / 10.11 / 11.17 | *171k* (194.7%)<br>8.51 / 54.14 / 384.00 | 101k (27.9%)<br>5.09 / 9.60 / 10.53 | 115k (11.3%)<br>1.41 / 10.05 / 11.13 |
| SADD | *1.12M* (81.4%)<br>0.46 / 1.20 / 2.85 | 1.03M (75.0%)<br>0.48 / 0.97 / 1.70 | 1.05M (24.3%)<br>0.49 / 0.97 / 2.07 | 177k (9.1%)<br>2.91 / 3.40 / 5.55 | n/a | 170k (7.3%)<br>3.04 / 3.95 / 4.19 | 870k (11.0%)<br>0.57 / 1.07 / 1.59 |
| SISMEMBER | *1.29M* (14.0%)<br>0.40 / 0.81 / 1.77 | 1.25M (12.1%)<br>0.41 / 0.79 / 1.50 | 1.16M (6.0%)<br>0.43 / 0.86 / 1.67 | 311k (7.8%)<br>1.65 / 2.28 / 3.11 | 743k (31.4%)<br>0.52 / 11.41 / 20.32 | 290k (1.8%)<br>1.77 / 2.03 / 2.44 | 935k (3.4%)<br>0.54 / 1.02 / 1.57 |
| ZADD | 934k (69.4%)<br>0.53 / 1.53 / 3.25 | 922k (28.4%)<br>0.54 / 1.10 / 1.86 | *962k* (15.6%)<br>0.54 / 1.09 / 2.18 | 107k (14.2%)<br>4.86 / 5.38 / 9.21 | n/a | 116k (13.5%)<br>4.35 / 5.34 / 5.63 | 816k (12.9%)<br>0.62 / 1.10 / 1.55 |
| ZRANGE | 119k (16.8%)<br>1.44 / 10.02 / 11.07 | 108k (24.0%)<br>1.59 / 10.02 / 11.23 | 114k (20.6%)<br>1.53 / 10.05 / 11.26 | 104k (9.2%)<br>4.38 / 10.05 / 11.78 | *160k* (20.9%)<br>2.42 / 29.95 / 249.34 | 112k (24.5%)<br>3.83 / 9.89 / 16.83 | 118k (4.6%)<br>1.39 / 10.05 / 33.34 |

The KiviDB 1.3.0 and 1.2.2 numbers of the rows LPUSH, LPOP and LRANGE_100 at 2 KB, LPUSH and LPOP at 100 B, and ZADD and ZRANGE at both sizes are from the second session (final 1.3.0 build, `cb78c223`; see "Two sessions"); every other KiviDB number is from the first session (1.3.0 build `957b0f11`, which does not differ in the code those rows use).

#### 2 KB values, pipeline 16

ops/s: median of 9 runs (3 rounds) for the KiviDB rows, of 3 for the others (spread = (max-min)/median). Latency: p50 / p99 / p99.9 in ms. `*` = best ops/s in the row.

| command | KiviDB 1.3.0 (--threads 32) | KiviDB 1.3.0 (default workers) | KiviDB 1.2.2 (--threads 32) | Redis 8.10.3 | Redis Cluster x32 | Valkey 9.1.3 | Dragonfly 2.0.2 |
|---|---|---|---|---|---|---|---|
| LPUSH | 1.78M (5.2%)<br>0.46 / 7.63 / 8.00 | 1.74M (12.1%)<br>0.49 / 7.44 / 7.86 | *1.81M* (9.4%)<br>0.51 / 7.41 / 7.94 | 355k (6.1%)<br>6.37 / 6.85 / 8.45 | 280k (97.6%)<br>3.00 / 60.16 / 3391.49 | 351k (10.6%)<br>6.37 / 7.04 / 7.90 | 1.74M (10.8%)<br>0.82 / 5.36 / 5.97 |
| LPOP | 1.10M (50.3%)<br>0.86 / 7.42 / 9.31 | *1.12M* (56.5%)<br>0.87 / 7.36 / 8.32 | 1.09M (32.8%)<br>0.88 / 7.44 / 8.27 | 371k (6.6%)<br>4.77 / 10.27 / 11.29 | 191k (42.0%)<br>3.01 / 222.21 / 3530.75 | 371k (3.1%)<br>5.41 / 6.96 / 7.49 | 1.11M (9.2%)<br>1.26 / 6.17 / 8.13 |
| LRANGE_100 | 12k (50.7%)<br>156.16 / 441.34 / 534.53 | 13k (26.5%)<br>169.98 / 425.98 / 489.47 | *13k* (33.5%)<br>167.94 / 401.41 / 460.80 | 11k (11.9%)<br>165.38 / 532.48 / 712.70 | 11k (6.0%)<br>357.38 / 2301.95 / 2801.66 | 10k (2.9%)<br>160.77 / 757.76 / 1021.95 | 12k (14.2%)<br>180.22 / 374.78 / 397.31 |
| HSET | 1.60M (13.6%)<br>0.50 / 7.28 / 8.08 | 1.59M (6.3%)<br>0.43 / 7.68 / 8.02 | 1.61M (16.9%)<br>0.47 / 7.55 / 7.97 | 534k (10.0%)<br>4.19 / 4.53 / 5.34 | 479k (17.1%)<br>3.15 / 27.77 / 2215.93 | 489k (3.9%)<br>4.70 / 4.99 / 5.25 | *1.64M* (2.5%)<br>0.71 / 6.25 / 6.64 |
| HGET | 999k (14.9%)<br>0.86 / 7.41 / 8.54 | 988k (5.7%)<br>0.87 / 7.39 / 8.10 | 995k (23.1%)<br>0.86 / 7.41 / 9.02 | 482k (13.9%)<br>4.66 / 5.65 / 6.45 | *1.05M* (28.5%)<br>9.28 / 45.82 / 247.81 | 572k (2.2%)<br>3.58 / 4.13 / 4.50 | 996k (11.4%)<br>1.02 / 6.96 / 8.24 |
| HGETALL | 109k (26.6%)<br>19.65 / 40.70 / 50.30 | 105k (15.4%)<br>19.65 / 48.90 / 64.38 | 110k (19.8%)<br>19.65 / 40.32 / 49.66 | 105k (2.1%)<br>18.82 / 61.18 / 100.09 | 105k (19.9%)<br>51.20 / 890.88 / 1368.06 | 99k (3.0%)<br>19.97 / 49.79 / 86.02 | *112k* (7.6%)<br>19.71 / 40.32 / 51.07 |
| SADD | 1.74M (15.9%)<br>0.92 / 5.58 / 6.54 | 1.72M (8.4%)<br>0.95 / 5.12 / 5.84 | 782k (194.6%)<br>2.54 / 5.58 / 6.70 | 216k (11.7%)<br>10.37 / 11.29 / 12.73 | 379k (61.2%)<br>2.49 / 61.70 / 3391.49 | 240k (51.3%)<br>8.57 / 12.80 / 13.34 | *1.78M* (1.5%)<br>0.81 / 5.42 / 5.98 |
| SISMEMBER | 1.58M (6.5%)<br>0.46 / 7.60 / 8.14 | *1.59M* (5.9%)<br>0.47 / 7.50 / 7.92 | 1.59M (4.9%)<br>0.47 / 7.58 / 8.08 | 447k (2.6%)<br>5.05 / 5.39 / 6.58 | 1.34M (13.8%)<br>1.56 / 21.95 / 147.20 | 451k (7.3%)<br>5.15 / 5.47 / 6.16 | 1.59M (3.8%)<br>0.71 / 6.35 / 6.89 |
| ZADD | 1.71M (11.6%)<br>1.09 / 3.75 / 6.02 | 1.61M (32.8%)<br>1.11 / 2.85 / 3.66 | 804k (83.9%)<br>2.50 / 5.46 / 6.50 | 129k (3.6%)<br>17.54 / 18.94 / 23.23 | 227k (28.9%)<br>2.56 / 126.85 / 3391.49 | 126k (19.0%)<br>17.28 / 22.98 / 23.87 | *1.71M* (18.9%)<br>0.86 / 5.36 / 6.00 |
| ZRANGE | 110k (20.5%)<br>19.71 / 40.58 / 50.17 | *113k* (6.0%)<br>19.58 / 45.82 / 59.39 | 109k (12.7%)<br>19.77 / 40.32 / 50.17 | 103k (2.8%)<br>17.86 / 60.29 / 90.11 | 104k (6.9%)<br>54.66 / 923.65 / 1400.83 | 103k (4.5%)<br>19.97 / 60.29 / 105.47 | 105k (4.2%)<br>19.71 / 40.06 / 50.94 |

The KiviDB 1.3.0 and 1.2.2 numbers of the rows LPUSH, LPOP and LRANGE_100 at 2 KB, LPUSH and LPOP at 100 B, and ZADD and ZRANGE at both sizes are from the second session (final 1.3.0 build, `cb78c223`; see "Two sessions"); every other KiviDB number is from the first session (1.3.0 build `957b0f11`, which does not differ in the code those rows use).

### kvrocks, in its own table

#### kvrocks: 100 B values, pipeline 1

ops/s: median of 9 runs (3 rounds) for the KiviDB rows, of 3 for the others (spread = (max-min)/median). Latency: p50 / p99 / p99.9 in ms. `*` = best ops/s in the row.

| command | KiviDB 1.3.0 (--threads 32) | Redis 8.10.3 | kvrocks 2.17.0 |
|---|---|---|---|
| LPUSH | *1.50M* (4.4%)<br>0.33 / 0.75 / 1.62 | 378k (4.4%)<br>1.36 / 1.93 / 2.53 | 136k (4.4%)<br>3.84 / 6.80 / 11.26 |
| LPOP | *1.54M* (8.8%)<br>0.32 / 0.71 / 1.55 | 354k (5.0%)<br>1.44 / 1.99 / 2.68 | 133k (14.0%)<br>3.81 / 6.89 / 13.57 |
| LRANGE_100 | 273k (45.2%)<br>0.94 / 8.06 / 9.79 | 120k (5.4%)<br>4.58 / 4.99 / 9.09 | *391k* (42.7%)<br>1.91 / 5.29 / 9.21 |
| HSET | *1.53M* (8.0%)<br>0.33 / 0.63 / 1.46 | 538k (1.1%)<br>0.95 / 1.51 / 1.94 | 150k (8.7%)<br>3.54 / 6.17 / 7.55 |
| HGET | *1.54M* (9.1%)<br>0.32 / 0.61 / 1.42 | 565k (7.5%)<br>0.91 / 1.46 / 1.88 | 778k (10.9%)<br>0.68 / 1.20 / 1.98 |
| HGETALL | *1.38M* (25.9%)<br>0.36 / 0.71 / 1.79 | 372k (2.6%)<br>1.42 / 1.76 / 2.49 | 562k (8.9%)<br>0.90 / 1.49 / 3.60 |
| SADD | *1.45M* (7.1%)<br>0.34 / 0.86 / 1.89 | 395k (14.4%)<br>1.30 / 1.95 / 2.49 | 133k (1.6%)<br>3.80 / 7.15 / 9.25 |
| SISMEMBER | *1.55M* (9.7%)<br>0.32 / 0.63 / 1.48 | 591k (2.6%)<br>0.86 / 1.35 / 1.75 | 710k (5.6%)<br>0.72 / 1.21 / 1.71 |
| ZADD | *1.30M* (10.2%)<br>0.38 / 0.92 / 2.11 | 180k (17.7%)<br>2.83 / 3.26 / 5.31 | 115k (14.2%)<br>4.33 / 7.82 / 62.85 |
| ZRANGE | *1.36M* (14.2%)<br>0.38 / 0.70 / 1.53 | 306k (6.5%)<br>1.67 / 2.01 / 3.20 | 479k (20.6%)<br>1.30 / 1.96 / 3.42 |
| INCR | *1.64M* (6.8%)<br>0.32 / 0.62 / 1.48 | 615k (4.8%)<br>0.83 / 1.24 / 1.59 | 156k (14.0%)<br>3.25 / 6.30 / 6.66 |

#### kvrocks: 100 B values, pipeline 16

ops/s: median of 9 runs (3 rounds) for the KiviDB rows, of 3 for the others (spread = (max-min)/median). Latency: p50 / p99 / p99.9 in ms. `*` = best ops/s in the row.

| command | KiviDB 1.3.0 (--threads 32) | Redis 8.10.3 | kvrocks 2.17.0 |
|---|---|---|---|
| LPUSH | *5.75M* (7.1%)<br>0.34 / 0.72 / 1.18 | 623k (5.4%)<br>3.28 / 3.65 / 6.61 | 189k (86.0%)<br>8.70 / 32.51 / 346.11 |
| LPOP | *6.57M* (9.1%)<br>0.29 / 0.64 / 1.14 | 552k (5.2%)<br>3.66 / 7.46 / 8.08 | 268k (11.4%)<br>5.65 / 14.21 / 157.18 |
| LRANGE_100 | 205k (16.8%)<br>9.66 / 30.34 / 50.05 | 101k (3.0%)<br>20.48 / 31.55 / 36.73 | *247k* (11.3%)<br>7.74 / 15.97 / 19.07 |
| HSET | *6.63M* (9.3%)<br>0.29 / 0.60 / 1.05 | 876k (3.3%)<br>2.35 / 2.69 / 4.78 | 447k (9.0%)<br>4.43 / 10.21 / 41.22 |
| HGET | *6.96M* (6.1%)<br>0.27 / 0.57 / 0.88 | 967k (2.6%)<br>2.06 / 4.24 / 4.43 | 1.92M (23.9%)<br>1.25 / 2.46 / 3.00 |
| HGETALL | *1.78M* (8.0%)<br>0.74 / 5.04 / 5.47 | 482k (4.3%)<br>4.94 / 6.01 / 6.33 | 830k (5.7%)<br>2.33 / 4.02 / 6.80 |
| SADD | *6.18M* (11.2%)<br>0.32 / 0.72 / 1.43 | 538k (23.9%)<br>3.89 / 4.64 / 7.84 | 217k (35.4%)<br>6.06 / 33.47 / 351.23 |
| SISMEMBER | *7.01M* (7.3%)<br>0.28 / 0.59 / 0.94 | 928k (8.3%)<br>2.22 / 2.53 / 4.48 | 1.54M (10.6%)<br>1.35 / 2.59 / 3.24 |
| ZADD | *4.09M* (13.4%)<br>0.49 / 0.86 / 1.90 | 185k (11.6%)<br>11.13 / 12.41 / 22.40 | 107k (6.4%)<br>11.81 / 184.83 / 821.25 |
| ZRANGE | *1.76M* (13.5%)<br>0.75 / 4.91 / 5.55 | 428k (11.5%)<br>4.62 / 7.13 / 7.46 | 437k (24.2%)<br>3.76 / 7.55 / 8.08 |
| INCR | *8.42M* (6.0%)<br>0.23 / 0.48 / 0.81 | 1.70M (5.5%)<br>1.19 / 1.47 / 2.47 | 521k (24.5%)<br>3.52 / 7.33 / 12.54 |

#### kvrocks: 2 KB values, pipeline 1

ops/s: median of 9 runs (3 rounds) for the KiviDB rows, of 3 for the others (spread = (max-min)/median). Latency: p50 / p99 / p99.9 in ms. `*` = best ops/s in the row.

| command | KiviDB 1.3.0 (--threads 32) | Redis 8.10.3 | kvrocks 2.17.0 |
|---|---|---|---|
| LPUSH | *1.17M* (24.4%)<br>0.43 / 1.03 / 2.10 | 234k (29.8%)<br>2.17 / 2.65 / 4.13 | 16k (70.9%)<br>4.78 / 259.07 / 5668.86 |
| LPOP | *1.32M* (26.1%)<br>0.43 / 1.08 / 2.25 | 273k (13.1%)<br>1.85 / 2.65 / 3.62 | 54k (77.8%)<br>4.01 / 9.12 / 1204.22 |
| LRANGE_100 | 11k (14.3%)<br>49.53 / 125.18 / 301.06 | 11k (2.3%)<br>30.34 / 175.10 / 306.69 | *12k* (9.0%)<br>40.96 / 119.55 / 271.87 |
| HSET | *1.26M* (7.3%)<br>0.40 / 0.79 / 1.75 | 361k (3.9%)<br>1.45 / 2.20 / 2.77 | 41k (10.4%)<br>5.20 / 18.94 / 1048.58 |
| HGET | *1.05M* (16.4%)<br>0.44 / 1.90 / 2.62 | 361k (3.6%)<br>1.40 / 2.16 / 2.76 | 675k (33.2%)<br>0.81 / 1.53 / 2.11 |
| HGETALL | 126k (22.7%)<br>2.84 / 10.34 / 11.97 | 110k (1.4%)<br>4.54 / 10.11 / 11.17 | *187k* (53.6%)<br>2.21 / 9.82 / 11.49 |
| SADD | *1.12M* (81.4%)<br>0.46 / 1.20 / 2.85 | 177k (9.1%)<br>2.91 / 3.40 / 5.55 | 16k (42.5%)<br>5.54 / 460.80 / 5341.18 |
| SISMEMBER | *1.29M* (14.0%)<br>0.40 / 0.81 / 1.77 | 311k (7.8%)<br>1.65 / 2.28 / 3.11 | 535k (11.8%)<br>1.00 / 1.63 / 3.35 |
| ZADD | *934k* (69.4%)<br>0.53 / 1.53 / 3.25 | 107k (14.2%)<br>4.86 / 5.38 / 9.21 | 9k (0.0%)<br>6.46 / 1257.47 / 8519.68 |
| ZRANGE | 119k (16.8%)<br>1.44 / 10.02 / 11.07 | 104k (9.2%)<br>4.38 / 10.05 / 11.78 | *183k* (24.6%)<br>2.95 / 9.70 / 10.59 |

#### kvrocks: 2 KB values, pipeline 16

ops/s: median of 9 runs (3 rounds) for the KiviDB rows, of 3 for the others (spread = (max-min)/median). Latency: p50 / p99 / p99.9 in ms. `*` = best ops/s in the row.

| command | KiviDB 1.3.0 (--threads 32) | Redis 8.10.3 | kvrocks 2.17.0 |
|---|---|---|---|
| LPUSH | *1.78M* (5.2%)<br>0.46 / 7.63 / 8.00 | 355k (6.1%)<br>6.37 / 6.85 / 8.45 | 14k (34.6%)<br>17.92 / 4096.00 / 8028.16 |
| LPOP | *1.10M* (50.3%)<br>0.86 / 7.42 / 9.31 | 371k (6.6%)<br>4.77 / 10.27 / 11.29 | 204k (77.5%)<br>7.18 / 102.27 / 403.45 |
| LRANGE_100 | 12k (50.7%)<br>156.16 / 441.34 / 534.53 | 11k (11.9%)<br>165.38 / 532.48 / 712.70 | *18k* (43.5%)<br>107.78 / 360.45 / 436.22 |
| HSET | *1.60M* (13.6%)<br>0.50 / 7.28 / 8.08 | 534k (10.0%)<br>4.19 / 4.53 / 5.34 | 48k (9.0%)<br>18.81 / 995.33 / 1175.55 |
| HGET | 999k (14.9%)<br>0.86 / 7.41 / 8.54 | 482k (13.9%)<br>4.66 / 5.65 / 6.45 | *1.04M* (8.7%)<br>1.83 / 4.03 / 5.52 |
| HGETALL | 109k (26.6%)<br>19.65 / 40.70 / 50.30 | 105k (2.1%)<br>18.82 / 61.18 / 100.09 | *150k* (4.0%)<br>10.59 / 41.09 / 60.54 |
| SADD | *1.74M* (15.9%)<br>0.92 / 5.58 / 6.54 | 216k (11.7%)<br>10.37 / 11.29 / 12.73 | 12k (37.1%)<br>19.33 / 4849.66 / 11272.19 |
| SISMEMBER | *1.58M* (6.5%)<br>0.46 / 7.60 / 8.14 | 447k (2.6%)<br>5.05 / 5.39 / 6.58 | 641k (42.4%)<br>3.17 / 5.90 / 6.70 |
| ZADD | *1.71M* (11.6%)<br>1.09 / 3.75 / 6.02 | 129k (3.6%)<br>17.54 / 18.94 / 23.23 | 5k (130.1%)<br>23.04 / 11534.33 / 18087.94 |
| ZRANGE | 110k (20.5%)<br>19.71 / 40.58 / 50.17 | 103k (2.8%)<br>17.86 / 60.29 / 90.11 | *138k* (131.7%)<br>11.70 / 47.17 / 67.14 |

### KiviDB 1.3.0 against 1.2.2

Both builds with `--threads 32`, 9 runs each in 3 alternating rounds. The 1.2.2 numbers of the second-session rows are from that session's own runs (same machines as the 1.3.0 runs). Verdict: faster or slower when the median differs by more than the larger of the two spreads.

| values, pipeline | command | KiviDB 1.3.0 | KiviDB 1.2.2 | change | per round | p99 1.3.0 / 1.2.2 (ms) | p99.9 1.3.0 / 1.2.2 (ms) | verdict |
|---|---|---|---|---|---|---|---|---|
| 100 B, p1 | LPUSH | 1.50M (4.4%) | 1.44M (10.5%) | +3.9% | +8.2 +2.8 +3.6 | 0.75 / 0.83 | 1.62 / 1.70 | same |
| 100 B, p1 | LPOP | 1.54M (8.8%) | 1.43M (8.8%) | +7.7% | +10.6 +10.7 +3.7 | 0.71 / 0.82 | 1.55 / 1.73 | same |
| 100 B, p1 | LRANGE_100 | 273k (45.2%) | 259k (39.9%) | +5.5% | +2.9 +19.5 -5.5 | 8.06 / 8.14 | 9.79 / 9.95 | same |
| 100 B, p1 | HSET | 1.53M (8.0%) | 1.42M (7.8%) | +7.7% | +5.1 +8.2 +8.4 | 0.63 / 0.76 | 1.46 / 1.59 | same |
| 100 B, p1 | HGET | 1.54M (9.1%) | 1.46M (6.1%) | +5.0% | +4.8 +4.4 +10.0 | 0.61 / 0.71 | 1.42 / 1.57 | same |
| 100 B, p1 | HGETALL | 1.38M (25.9%) | 1.37M (17.4%) | +1.0% | -1.9 +10.4 +13.2 | 0.71 / 0.73 | 1.79 / 1.70 | same |
| 100 B, p1 | SADD | 1.45M (7.1%) | 1.35M (7.6%) | +7.3% | +8.0 +4.6 +8.6 | 0.86 / 0.84 | 1.89 / 1.64 | same |
| 100 B, p1 | SISMEMBER | 1.55M (9.7%) | 1.46M (3.5%) | +6.4% | +5.5 +3.6 +8.6 | 0.63 / 0.69 | 1.48 / 1.52 | same |
| 100 B, p1 | ZADD | 1.30M (10.2%) | 1.25M (11.6%) | +3.4% | +9.6 +1.5 +1.8 | 0.92 / 0.86 | 2.11 / 1.72 | same |
| 100 B, p1 | ZRANGE | 1.36M (14.2%) | 1.33M (10.1%) | +2.2% | +6.7 -1.8 +2.3 | 0.70 / 0.78 | 1.53 / 1.75 | same |
| 100 B, p1 | INCR | 1.64M (6.8%) | 1.45M (9.0%) | +12.7% | +11.6 +16.6 +11.7 | 0.62 / 0.77 | 1.48 / 1.66 | faster |
| 100 B, p16 | LPUSH | 5.75M (7.1%) | 6.18M (15.7%) | -7.0% | -5.0 -10.7 -5.9 | 0.72 / 0.69 | 1.18 / 1.09 | same |
| 100 B, p16 | LPOP | 6.57M (9.1%) | 5.85M (22.8%) | +12.1% | +9.9 +12.3 +15.9 | 0.64 / 0.73 | 1.14 / 8.40 | same |
| 100 B, p16 | LRANGE_100 | 205k (16.8%) | 210k (9.9%) | -2.4% | +0.5 -3.6 -4.3 | 30.34 / 39.55 | 50.05 / 60.29 | same |
| 100 B, p16 | HSET | 6.63M (9.3%) | 6.34M (7.0%) | +4.7% | +8.2 +4.3 +4.7 | 0.60 / 0.62 | 1.05 / 1.10 | same |
| 100 B, p16 | HGET | 6.96M (6.1%) | 7.07M (8.9%) | -1.5% | +4.9 -3.0 -4.8 | 0.57 / 0.57 | 0.88 / 0.88 | same |
| 100 B, p16 | HGETALL | 1.78M (8.0%) | 1.78M (13.8%) | +0.0% | -6.1 +1.2 +1.6 | 5.04 / 5.05 | 5.47 / 5.55 | same |
| 100 B, p16 | SADD | 6.18M (11.2%) | 5.25M (15.3%) | +17.6% | +15.3 +17.8 +17.6 | 0.72 / 0.80 | 1.43 / 1.57 | faster |
| 100 B, p16 | SISMEMBER | 7.01M (7.3%) | 6.90M (8.6%) | +1.7% | +2.0 +2.5 +1.7 | 0.59 / 0.59 | 0.94 / 0.91 | same |
| 100 B, p16 | ZADD | 4.09M (13.4%) | 3.75M (26.1%) | +8.9% | +11.2 +7.3 +12.1 | 0.86 / 0.99 | 1.90 / 1.59 | same |
| 100 B, p16 | ZRANGE | 1.76M (13.5%) | 1.73M (9.4%) | +2.0% | -2.5 +2.5 +2.3 | 4.91 / 4.82 | 5.55 / 5.49 | same |
| 100 B, p16 | INCR | 8.42M (6.0%) | 8.04M (6.6%) | +4.8% | -0.5 +5.4 +5.4 | 0.48 / 0.49 | 0.81 / 0.81 | same |
| 2 KB, p1 | LPUSH | 1.17M (24.4%) | 1.19M (20.3%) | -2.3% | -1.8 -7.7 -7.7 | 1.03 / 1.06 | 2.10 / 2.10 | same |
| 2 KB, p1 | LPOP | 1.32M (26.1%) | 1.28M (31.9%) | +3.4% | +3.4 +11.1 -4.5 | 1.08 / 1.09 | 2.25 / 2.17 | same |
| 2 KB, p1 | LRANGE_100 | 11k (14.3%) | 11k (21.1%) | -4.8% | -1.3 -6.1 -9.8 | 125.18 / 134.91 | 301.06 / 311.30 | same |
| 2 KB, p1 | HSET | 1.26M (7.3%) | 1.04M (10.7%) | +21.2% | +11.2 +23.1 +19.6 | 0.79 / 1.09 | 1.75 / 2.02 | faster |
| 2 KB, p1 | HGET | 1.05M (16.4%) | 1.05M (14.9%) | -0.1% | -4.5 +7.5 -4.7 | 1.90 / 1.75 | 2.62 / 2.63 | same |
| 2 KB, p1 | HGETALL | 126k (22.7%) | 105k (13.9%) | +20.3% | +22.2 +12.1 +12.1 | 10.34 / 10.11 | 11.97 / 11.68 | same |
| 2 KB, p1 | SADD | 1.12M (81.4%) | 1.05M (24.3%) | +6.6% | +16.9 +7.1 -7.2 | 1.20 / 0.97 | 2.85 / 2.07 | same |
| 2 KB, p1 | SISMEMBER | 1.29M (14.0%) | 1.16M (6.0%) | +11.1% | +9.5 +11.8 +9.6 | 0.81 / 0.86 | 1.77 / 1.67 | same |
| 2 KB, p1 | ZADD | 934k (69.4%) | 962k (15.6%) | -3.0% | -3.8 -3.3 -1.3 | 1.53 / 1.09 | 3.25 / 2.18 | same |
| 2 KB, p1 | ZRANGE | 119k (16.8%) | 114k (20.6%) | +4.3% | -3.1 +5.7 +6.7 | 10.02 / 10.05 | 11.07 / 11.26 | same |
| 2 KB, p16 | LPUSH | 1.78M (5.2%) | 1.81M (9.4%) | -1.5% | +0.6 -1.4 -4.4 | 7.63 / 7.41 | 8.00 / 7.94 | same |
| 2 KB, p16 | LPOP | 1.10M (50.3%) | 1.09M (32.8%) | +1.2% | +0.7 +9.3 -1.0 | 7.42 / 7.44 | 9.31 / 8.27 | same |
| 2 KB, p16 | LRANGE_100 | 12k (50.7%) | 13k (33.5%) | -4.7% | -17.2 -5.8 +6.8 | 441.34 / 401.41 | 534.53 / 460.80 | same |
| 2 KB, p16 | HSET | 1.60M (13.6%) | 1.61M (16.9%) | -0.4% | +0.3 -2.9 +2.4 | 7.28 / 7.55 | 8.08 / 7.97 | same |
| 2 KB, p16 | HGET | 999k (14.9%) | 995k (23.1%) | +0.5% | +2.7 +9.5 -0.5 | 7.41 / 7.41 | 8.54 / 9.02 | same |
| 2 KB, p16 | HGETALL | 109k (26.6%) | 110k (19.8%) | -0.9% | -10.7 +10.3 +3.7 | 40.70 / 40.32 | 50.30 / 49.66 | same |
| 2 KB, p16 | SADD | 1.74M (15.9%) | 782k (194.6%) | +122.9% | +122.0 +132.7 +126.2 | 5.58 / 5.58 | 6.54 / 6.70 | same |
| 2 KB, p16 | SISMEMBER | 1.58M (6.5%) | 1.59M (4.9%) | -0.3% | +0.8 -3.0 +2.8 | 7.60 / 7.58 | 8.14 / 8.08 | same |
| 2 KB, p16 | ZADD | 1.71M (11.6%) | 804k (83.9%) | +112.2% | +72.9 +110.7 +121.0 | 3.75 / 5.46 | 6.02 / 6.50 | same (1.2.2 runs 0.72-1.39M) |
| 2 KB, p16 | ZRANGE | 110k (20.5%) | 109k (12.7%) | +1.5% | +1.5 -1.5 +4.4 | 40.58 / 40.32 | 50.17 / 50.17 | same |

## Findings

**100-byte values, pipeline 16 (the server is the limit).** KiviDB 1.3.0 with `--threads 32` serves LPUSH 5.75M, LPOP
6.57M, HSET 6.63M, HGET 6.96M, SADD 6.18M, SISMEMBER 7.01M, ZADD 4.09M and INCR 8.42M ops/s, with p99 of 0.48-0.86 ms,
where Redis 8.10.3 is at 0.18-1.7M ops/s with p99 of 1.5-12 ms and Valkey 9.1.3 at 0.2-1.6M. Three rows are limited by the
network, not by an engine: HGETALL and `ZRANGE 0 9 WITHSCORES` return ten 100-byte values (about 1.3 KB), and at 1.7-1.8M
replies a second KiviDB, Dragonfly and Redis Cluster are all at the same ceiling (1.78M, 1.81M and 1.75M HGETALL); LRANGE_100
is the same at about 205k. KiviDB's p99 on those rows (5 ms) is higher than Dragonfly's (2.5-2.7 ms at the same rate).

**Redis Cluster with 32 shards** is the multi-core Redis. At pipeline 16 it is 3.25M LPUSH, 2.39M LPOP, 5.18M HSET, 5.59M HGET,
5.85M SISMEMBER and 2.99M INCR against KiviDB's 5.75M, 6.57M, 6.63M, 6.96M, 7.01M and 8.42M; it is ahead on ZRANGE (2.11M
against 1.76M) and LRANGE_100 (213k against 205k, inside its 59% spread). Its load generators were 78-89% busy on HGET,
SISMEMBER and ZRANGE (100 B) and under 75% on the other rows; its p99 on the point rows is 5.9-9.5 ms against KiviDB's 0.5-0.8 ms. At pipeline 1 its read rows
(HGET 1.04M, SISMEMBER 941k, ZRANGE 561k) are behind KiviDB's (1.54M, 1.55M, 1.36M); its write rows did not complete (see above).

**Pipeline 1.** With 512 connections each waiting for its reply, every engine is bounded by connections / latency: KiviDB
answers in 0.32-0.38 ms at the median and reaches 1.30-1.64M ops/s on every command except LRANGE_100, Dragonfly 0.88-1.19M at
0.42-0.57 ms, Redis 0.18-0.62M, Valkey 0.22-0.40M. The two load generators were 81-92% busy on most of KiviDB's pipeline-1 rows, so
KiviDB's numbers are lower bounds there; the 1.3.0 / 1.2.2 differences at pipeline 1 (+2% to +13% on 100-B rows) are also
bounded by the clients.

**2 KB values.** Replies of 2 KB or more cap at the server's network: HGET at about 1.0M ops/s for KiviDB and Dragonfly,
HGETALL and ZRANGE (20-KB replies) at 100-170k, LRANGE_100 (200-KB replies) at 11-15k for every engine. Requests of 2 KB
(writes, and SISMEMBER's 2-KB member) arrive on the server's ingress: KiviDB runs HSET, SADD, ZADD and SISMEMBER at
1.58-1.74M ops/s at pipeline 16, 3.0-14x Redis and Valkey, level with Dragonfly (within 3% on HSET and SADD, Dragonfly
1.78M against 1.74M on SADD and 1.64M against 1.60M on HSET). LPUSH at 2 KB runs at 1.78M ops/s at pipeline 16 (Dragonfly 1.74M, KiviDB 1.2.2 1.81M) and at 1.17M at pipeline 1.

**KiviDB 1.3.0 against 1.2.2** (both `--threads 32`, 9 runs each in 3 alternating rounds; `harness/vs_1.2.2.py`,
`results/vs-1.2.2.csv`): a row is slower when 1.3.0's median is below 1.2.2's by more than the larger of the two spreads.
The table above lists every row. 39 rows are within the spread and 3 are faster; none is slower. The rows of lists and sorted sets
are from the second session, on the final build, with 1.2.2 re-measured on the same machines: LPUSH at 2 KB is 1.17M against
1.19M ops/s at pipeline 1 and 1.78M against 1.81M at pipeline 16 (per round -1.8/-7.7/-7.7% and +0.6/-1.4/-4.4%); the 2-KB
LPOP, LRANGE_100, ZADD and ZRANGE rows are within the spreads too. ZADD at 2 KB, pipeline 16 is level: 1.3.0 is 1.71M, level with the first session's 1.79M, and the nine runs of 1.2.2 on that row
range from 0.72M to 1.39M in this session (the first session had 1.2.2 at about 1.8M). The harness's mechanical rule marks that row faster
(1.71M against 804k); it is counted as level here because the 1.2.2 runs of this session are far from the first session's, as are the 2-KB pipeline-16 SADD runs of 1.2.2 (782k, spread 195%). The row that is lowest against 1.2.2 is 100-B pipeline-16 LPUSH (5.75M against 6.18M, -7.0%;
-5.0/-10.7/-5.9% in the three rounds, 7.1% and 15.7% spread); the first session had -7.4% (-8.1/-5.4/-4.9%), so it is a small
gap that repeats, inside the spread. The 100-B LPOP row is +12% and ZADD +9%, both inside the spread. The other
rows (hashes, sets, counters) are from the first session; the controls above show them unchanged.

![1.3.0 against 1.2.2](charts/vs-1.2.2.png)

**Default worker count.** The default (30 workers on this 32-vCPU server) matches `--threads 32` on every row within the
spreads, with lower p99.9 on pipeline-16 rows (0.6-1.0 ms against 0.9-1.8 ms on most 100-B rows). The 2-KB pipeline-16
LPOP rows have spreads of 50-57% from one run each at 1.6-1.7M; the other eight runs of both settings are within 1.08-1.18M.

**Memory after loading** (RSS minus the empty server, a fresh server per data type; `results/memory.csv`; the lists are
100k keys of 10 elements each; the KiviDB and the list rows are from the second session, the other rows from the first):

| MiB | 100k hashes x 10 fields, 100 B | 100k sets x 10, 100 B | 100k zsets x 10, 100 B | 100k lists x 10, 100 B | hashes, 2 KB | sets, 2 KB | zsets, 2 KB | lists, 2 KB |
|---|---|---|---|---|---|---|---|---|
| raw values | 95 | 95 | 95 | 95 | 1953 | 1953 | 1953 | 1953 |
| KiviDB 1.3.0 (both worker settings) | 169 | 171 | **193** | **110** | 2080 | 2082 | 2105 | 1984 |
| KiviDB 1.2.2 | 252 | 174 | 217 | 151 | 2113 | 2035 | 2069 | 2012 |
| Redis 8.10.3 | 142 | 146 | 250 | 128 | 2514 | 2500 | 2555 | 2335 |
| Valkey 9.1.3 | 140 | 138 | 243 | 127 | 2492 | 2481 | 2539 | 2325 |
| Dragonfly 2.0.2 | 142 | 129 | 160 | 126 | 2593 | 2582 | 2615 | 2531 |
| Redis Cluster (32 shards, sum) | 142 | 145 | 249 | n/a | 2512 | 2500 | 2555 | n/a |
| kvrocks 2.17.0: RSS + data on disk | 121 + 277 | 113 + 255 | 164 + 460 | n/a | 304 + 2788 | 577 + 2919 | 759 + 6207 | n/a |

KiviDB 1.3.0 stores 100-byte hash fields in 169 MiB where 1.2.2 used 252 (-33%), close to Redis's 142. Sets are the same as
in 1.2.2. **Sorted sets take 193 MiB for 100-byte members against 217 in 1.2.2 (-11%; Redis 250, Valkey 243, Dragonfly 160)**
and 2105 MiB for 2-KB members against 2069 (+2%; Redis 2555). Lists of 10 elements take 110 MiB at 100 B (1.2.2: 151, Redis
128, Dragonfly 126) and 1984 MiB at 2 KB (1.2.2: 2012, Redis 2335, Dragonfly 2531). With 2-KB values the hash, the set and the list
take less than Redis, Valkey and Dragonfly (1984-2082 against 2325-2593 MiB). kvrocks keeps a small resident set and puts 1.4-4.8x
the raw bytes on disk right after loading; it was not measured on lists.

## Reproduce

`harness/` has the scripts: `infra/` (VM setup), `session.sh` and `session-cluster-kvrocks.sh` (the order engines ran in),
`datatypes.sh` (one engine, the whole matrix), `engines.sh` (how each engine starts), `merge_clients.py`, `summarize.py`,
`tables.py`, `charts.py`, `vs_1.2.2.py`; the second session adds `session-recheck.sh` and `merge_recheck.py`. `results/raw.tar.gz` holds every memtier output (merged and per client), the
server CPU and memory files, the logs and `summary/` (`summary.csv`, `runs.csv`, `memory.csv`, `vs-1.2.2.csv` and the
generated tables). `results/*.csv` are copies of those. `results/controls.csv` compares the control rows of the two sessions; the second session's control runs are in the archive under `raw/controls-recheck`. The VMs of both sessions were deleted when the data was copied off.

The charts and flamegraphs linked on this page that are not shown inline are packed, under their own file names, in [datatypes/svg.tar.gz](svg.tar.gz).

The charts shown on this page are PNG files; their SVG sources are in `svg.tar.gz` of this folder.
