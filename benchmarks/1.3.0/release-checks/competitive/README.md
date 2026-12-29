# Head to head, same session: KiviDB 1.3.0 against Garnet, Dragonfly, Redis and Valkey

Every engine was run on the same two machines in one session on 2026-12-16, in alternating order, with the same load generator and the same flags. Earlier comparisons in [REPORT.md](../../REPORT.md) reused other engines' numbers from older sessions and had no Garnet row for several workloads; this check replaces them.

- **Tables:** [results/tables.md](results/tables.md) (core, latency at equal load, Lua, memory, snapshots, compatibility), [results/vector-suite.md](results/vector-suite.md), [results/vsim-x86.md](results/vsim-x86.md), [results/tuning.md](results/tuning.md), and [results/summary.json](results/summary.json).
- **Raw data:** [raw/client-results.tgz](raw/client-results.tgz) holds everything the load generator wrote: every memtier JSON and log, the tuning runs, the vector tool's result files and the session log. Unpack it to get `results/`. In the tarball, the shortened Valkey h-and-m run is in `results/vector/valkey/h-and-m-short/`. Kept unpacked: the compatibility evidence ([raw/results/compat/](raw/results/compat/)), the session log, and the vector tool's logs ([raw/results/vector-tool-logs/](raw/results/vector-tool-logs/)). [raw/vset-x86/](raw/vset-x86/) holds the vector-set runs. [raw/server-logs.tgz](raw/server-logs.tgz) holds the server launch log and the environment snapshots.
- **Harness:** [harness/](harness/). `session.sh` runs the phases, `chain.sh` runs what followed them, and `aggregate.py`, `vecsum.py` and `vsetsum.py` build the tables from the raw data.

## Machines

| | |
|---|---|
| Server | AWS `c7gn.metal`: 64 Graviton3 cores, 128 GiB, Ubuntu 22.04, kernel 6.8 (aws). Every engine is confined to cores 0-31 (`taskset` / `--cpuset-cpus 0-31`). `vm.overcommit_memory=1`. |
| Load generator | AWS `c7gn.metal`, memtier_benchmark 2.5.2, 60 threads |
| Network | us-east-1f, one cluster placement group, private addresses (200 Gbit/s ENA) |
| Vector sets (Garnet only ships its vector-set library for x86-64) | two AWS `c7i.8xlarge` (32 vCPU Sapphire Rapids), the same placement and the same rules, server confined to cores 0-31 |

## Engines

| Engine | Version | How it was installed | Flags |
|---|---|---|---|
| KiviDB | 1.3.0 | release tarball `kividb-1.3.0-linux-aarch64` (sha256 `262dad78…eaee`); the `-full` tarball (`73f74a4f…77d5`) for Lua and functions | `--threads 32` (all 32 cores), and the default (30 workers) as a second column. `io_uring`. |
| Garnet | 2.2.15 | release tarball for linux-arm64 (linux-x64 for vector sets), .NET 10.0.16 | `--memory 64g --index 1g`, 32 threads; `--lua` for the Lua row; `--enable-vector-set-preview` for vector sets |
| Dragonfly | 2.2.0 | release binary for aarch64 | `--proactor_threads 32` |
| Redis | 8.12.2 | the `.deb` packages from packages.redis.io, checked against the repository's `Packages` index (sha256), with the query engine, JSON, time series and probabilistic modules | `--io-threads 8`, no persistence; `search-workers 16` (the maximum) for vector search |
| Redis Cluster | 8.12.2 | the same packages | 32 primaries on cores 0-31, one core each, `--cluster-bus-port-protected-mode no`; memtier `--cluster-mode` |
| Valkey | 9.2.2 | release tarball (jammy arm64) | `--io-threads 8` |
| Valkey bundle | 9.2.2 | `valkey/valkey-bundle:9.2.2-trixie` (Docker, `--network host --cpuset-cpus 0-31`), with valkey-search, valkey-json and valkey-bloom | `--io-threads 8 --search.reader-threads 32 --search.writer-threads 32`; used for vector search and the compatibility probe |

Persistence was off for the throughput rows. Every engine was restarted between scenarios with an empty data set, then loaded with 10M keys.

### Tuning (before the measured rounds)

Each engine got the configuration that does best on this hardware. The tuning runs are in [results/tuning.md](results/tuning.md). In the labels, `c5` means 300 connections and `c10` means 600 connections, both at pipeline 16; `p1` means 1,200 connections without pipelining.

- **KiviDB.** 32 workers is the best overall. 31 workers and `--worker-cpu-affinity auto` land within the round spread. The `tokio` back end is 5-23% lower. 600 connections give the best result for every engine at pipeline 16: KiviDB `SET` reaches 18.47M there. Garnet reaches 21.05M at 600 connections, but its p99 rises to 2.9 ms and its p99.9 to 11.5 ms.
- **Redis and Valkey.** io-threads 4, 8 and 16 were tried; 8 is chosen. io-threads 4 cuts unpipelined throughput to 0.59M (Redis) and 0.56M (Valkey). io-threads 16 gives Redis 1.50M on unpipelined `GET` against 1.26M with 8, but loses on `SET`.
- **The measured rounds.** They use 300 connections at pipeline 16 and 64 (`c5`), because that is where every engine's p99 stays below 1 ms. Unpipelined rows use 1,200 connections.

## Method

- **Rounds.** 3 rounds, engine order alternated each round, 15 s per scenario after a load of 10M keys. Tables show the median; every round is listed in [results/tables.md](results/tables.md). Redis Cluster has rounds 2 and 3 only (see Caveats).
- **Scenarios.** `GET` and `SET` at 100 B with pipeline 1, 16 and 64. `GET` and `SET` at 1 KB with pipeline 1 and 16. `MGET` and `MSET` of 10 keys, counted as commands per second.
- **Latency at equal load.** memtier `--rate-limiting` offers the same load to every engine, over 2 rounds. Each cell gives the achieved rate and p50 / p99 / p99.9 / max.
- **Lua.** `EVALSHA` of a one-key rate limiter (`INCR` + `PEXPIRE` on `KEYS[1]`) over 100,000 keys, at 64 and 512 connections, 2 rounds.
- **Memory per key.** The growth of the server's RSS over the load, divided by the key count, plus `used_memory` / keys where the engine reports it.
- **Snapshot under writes.** 10M x 1 KB keys, 100k `SET`/s offered, then `BGSAVE` (Garnet: `SAVE` through its checkpoint; Dragonfly: `BGSAVE`). The memory column is the peak PSS of the engine and every child process, sampled 5 times a second, minus the PSS before the snapshot.
- **Vector search.** [redis/vector-db-benchmark](https://github.com/redis/vector-db-benchmark), the Rust tool, on glove-25 (ef 64-512), dbpedia-openai-100K (1536 dimensions) and h-and-m (2048 dimensions with filters). HNSW M 16 and EF_CONSTRUCTION 128 for every engine, best of 3 repetitions. Each engine runs through its own adapter in the tool: kividb, redis, valkey and dragonfly.
- **Vector sets (`VADD` / `VSIM`).** [harness/vset_bench.py](harness/vset_bench.py) on glove-100 (100k and 1M vectors), Q8 cosine, at 1, 16 and 100 clients and EF default / 200 / 400. Recall@10 is measured against the exact neighbours in the dataset. Two passes were run; they agree within 2%.
- **Compatibility probe.** [harness/compat.py](harness/compat.py) sends one representative command per family (23 families) and records each reply or error as evidence in `raw/results/compat/*.json`.

## Results

### Throughput, median of 3 rounds, ops/s

| scenario | KiviDB 1.3.0 (32 workers) | KiviDB 1.3.0 (default) | Garnet 2.2.15 | Dragonfly 2.2.0 | Valkey 9.2.2 | Redis 8.12.2 | Redis Cluster (32) |
|---|---:|---:|---:|---:|---:|---:|---:|
| `GET`, no pipelining | **3.24M** | 3.12M | 2.49M | 2.75M | 1.03M | 1.29M | 1.42M |
| `SET`, no pipelining | **3.40M** | 3.29M | 2.67M | 2.78M | 834K | 1.32M | 1.49M |
| `GET`, pipeline 16 | **20.70M** | 19.92M | 19.87M | 8.66M | 1.63M | 2.38M | 4.78M |
| `SET`, pipeline 16 | 17.36M | 16.72M | **19.97M** | 8.14M | 980K | 1.84M | 4.83M |
| `GET`, pipeline 64 | 22.10M | 21.09M | **22.22M** | 12.18M | 2.16M | 1.83M | 5.64M |
| `SET`, pipeline 64 | **22.42M** | 21.75M | 21.68M | 11.45M | 977K | 1.39M | 5.58M |
| `GET` 1 KB, no pipelining | **3.51M** | 3.22M | 2.46M | 2.47M | 940K | 1.22M | 1.43M |
| `SET` 1 KB, no pipelining | 3.00M | **3.03M** | 2.48M | 2.43M | 994K | 1.11M | 1.39M |
| `GET` 1 KB, pipeline 16 | 9.71M | **9.74M** | 9.28M | 5.23M | 1.44M | 2.10M | 3.76M |
| `SET` 1 KB, pipeline 16 | 10.81M | 10.39M | **11.09M** | 5.48M | 1.35M | 1.63M | 4.42M |
| `MGET` 10 keys (commands/s) | **2.13M** | 2.05M | 1.66M | 1.08M | 206K | 221K | - |
| `MSET` 10 keys (commands/s) | 893K | 877K | **1.64M** | 832K | 136K | 206K | - |

### p99 latency in the same runs, ms

| scenario | KiviDB 1.3.0 | Garnet | Dragonfly | Valkey | Redis |
|---|---:|---:|---:|---:|---:|
| `GET`, no pipelining | **0.639** (p99.9 0.743) | 3.743 (p99.9 10.239) | 0.775 | 1.367 | 1.663 |
| `SET`, no pipelining | **0.623** | 3.439 (p99.9 14.719) | 0.767 | 1.719 | 1.407 |
| `GET`, pipeline 16 | **0.383** | 0.999 | 0.935 | 3.231 | 2.255 |
| `SET`, pipeline 16 | **0.479** | 1.015 | 1.095 | 5.215 | 2.847 |
| `GET`, pipeline 64 | 1.223 | **1.215** | 2.991 | 9.151 | 19.455 |
| `SET`, pipeline 64 | **1.263** | 1.503 | 3.279 | 20.095 | 23.551 |
| `MGET` 10 keys | **0.839** | 5.663 | 1.983 | 6.207 | 5.791 |
| `MSET` 10 keys | **1.855** | 7.903 | 2.703 | 9.215 | 10.431 |

### Latency at the same offered load, p99 ms (achieved rate where an engine falls short)

| offered load | KiviDB 1.3.0 | Garnet | Dragonfly | Valkey | Redis |
|---|---|---|---|---|---|
| `GET` 1M/s, no pipelining | **0.511** (p99.9 0.903) | 1.911 (p99.9 3.127) | 0.771 | 1.427 (992K) | 1.707 |
| `SET` 1M/s, no pipelining | **0.451** | 1.711 | 0.731 | reached 748K | 1.403 |
| `GET` 2M/s, pipeline 16 | **0.291** (max 0.655) | 0.299 (max 23.9) | 0.687 | reached 1.66M | 2.319 |
| `GET` 5M/s, pipeline 16 | **0.339** (p99.9 0.423) | 0.491 (p99.9 0.871) | 0.903 | reached 1.66M | reached 2.30M |
| `SET` 5M/s, pipeline 16 | **0.415** | 0.511 | 1.027 | reached 994K | reached 1.78M |

The full p50 / p99 / p99.9 / max rows, including 0.5M/s, are in [results/tables.md](results/tables.md).

### Lua: `EVALSHA`, one-key rate limiter

| engine | 64 connections | p99 ms | 512 connections | p99 ms |
|---|---:|---:|---:|---:|
| KiviDB 1.3.0 (full build, 32 workers) | 1.04M | 0.143 | **2.12M** | **0.487** |
| Garnet 2.2.15 (`--lua`) | **1.06M** | 0.147 | 1.82M | 2.287 |
| Dragonfly 2.2.0 | 949K | 0.199 | 1.81M | 0.559 |
| Valkey 9.2.2 | 376K | 0.295 | 391K | 1.563 |
| Redis 8.12.2 | 424K | 0.279 | 457K | 1.291 |

### Memory

| engine | bytes/key, 10M x 100 B (RSS) | bytes/key, 10M x 1 KB (RSS) | snapshot of 10M x 1 KB under 100k SET/s: memory added | write p99 / max during the snapshot, ms |
|---|---:|---:|---:|---|
| KiviDB 1.3.0 | 144.5 | 1,075 | 0.54 GiB | 0.275 / 76.5 |
| Garnet 2.2.15 | 253.2 | 1,175 | 1.14 GiB | 0.275 / 42.4 |
| Dragonfly 2.2.0 | **133.5** | **962** | **0.05 GiB** | 0.319 / 4.2 |
| Valkey 9.2.2 | 169.3 | 1,347 | 4.89 GiB | 0.439 / 114.4 |
| Redis 8.12.2 | 179.1 | 1,357 | 4.95 GiB | 0.279 / 113.7 |

### Vector search (vector-db-benchmark), best of 3, `c7gn.metal`

| dataset, clients, ef | KiviDB 1.3.0 | Redis 8.12.2 | Valkey 9.2.2 bundle | Dragonfly 2.2.0 | Garnet 2.2.15 |
|---|---|---|---|---|---|
| glove-25, 100, ef 64 | **91,528 q/s** @ 0.948 | 44,783 @ 0.912 | 1,829 @ 0.912 | 41,463 @ 0.912 | not supported |
| glove-25, 100, ef 128 | **83,401 q/s** @ 0.965, p99 1.61 ms | 39,116 @ 0.937 | 1,749 @ 0.937 | 39,400 @ 0.937 | not supported |
| glove-25, 100, ef 256 | **59,976 q/s** @ 0.991 | 25,603 @ 0.979 | 1,718 @ 0.979 | 33,518 @ 0.979 | not supported |
| glove-25, 100, ef 512 | **39,997 q/s** @ 0.998 | 15,504 @ 0.995 | 1,732 @ 0.995 | 22,794 @ 0.995 | not supported |
| dbpedia-100K, 1, ef 128 | 829 @ 0.985 | **995** @ 0.980 | 942 @ 0.980 | 691 @ 0.981 | not supported |
| dbpedia-100K, 16, ef 128 | 10,378 @ 0.985 | **11,922** @ 0.980 | 10,709 @ 0.980 | 7,013 @ 0.981 | not supported |
| dbpedia-100K, 100, ef 128 | **15,333 q/s** @ 0.985 | 12,855 @ 0.980 | 14,464 @ 0.980 | 13,945 @ 0.981 | not supported |
| h-and-m (filtered), 1, ef 128 | **401 q/s** @ 0.998 | 221 @ 0.999 | 34 @ 0.997 | 255 @ 0.998 | not supported |
| h-and-m (filtered), 16, ef 128 | **4,676 q/s** | 2,743 | not run | 549 | not supported |
| h-and-m (filtered), 100, ef 128 | **6,935 q/s** @ 0.998 | 2,795 | 701 | 1,088 | not supported |
| glove-25 ingest (upload + index) | **17.6 s** | 38.8 s | 27.0 s | 19.8 s | not supported |

**Garnet does not support search indexes.** `FT.CREATE` returns `ERR unknown command` (evidence: `raw/results/compat/garnet.json` and `garnetall.json`, the latter with every optional feature flag on). Garnet's vector similarity is its vector-set preview (`VADD` / `VSIM`), compared below.

### Vector sets (`VADD` / `VSIM`), glove-100, Q8, 100 clients, `c7i.8xlarge`, 2 passes

| engine | vectors | load (VADD/s) | EF default | EF 200 | EF 400 | peak RSS |
|---|---:|---:|---|---|---|---:|
| KiviDB 1.3.0 | 100k | **56,390** | **133,428 q/s** @ 0.894 | **81,207** @ 0.937 | **46,993** @ 0.964 | |
| Redis 8.12.2 | 100k | 2,284 | 20,399 @ 0.872 | 17,979 @ 0.925 | 11,735 @ 0.957 | |
| Garnet 2.2.15 (preview) | 100k | 14,748 | 74,102 @ 0.786 | 44,026 @ 0.852 | 25,331 @ 0.900 | |
| KiviDB 1.3.0 | 1M | **45,713** | **104,566 q/s** @ 0.825 | **60,459** @ 0.878 | **33,244** @ 0.915 | **0.69 GiB** |
| Redis 8.12.2 | 1M | 1,107 | 15,833 @ 0.799 | 10,910 @ 0.860 | 7,176 @ 0.901 | 0.88 GiB |
| Garnet 2.2.15 (preview) | 1M | 12,625 | 51,578 @ 0.686 | 31,879 @ 0.758 | 17,907 @ 0.820 | 1.86 GiB |

Every row, including 1 and 16 clients and both passes, is in [results/vsim-x86.md](results/vsim-x86.md). Dragonfly and Valkey have no vector sets: `VADD` returns `ERR unknown command` (see the compatibility evidence).

**Garnet vector sets do not run on arm64.** On the `c7gn.metal` server, `VADD` with `--enable-vector-set-preview` closes the connection. Garnet's log shows `System.DllNotFoundException: Unable to load shared library 'diskann_garnet'`: the linux-arm64 release and NuGet package ship no `libdiskann_garnet.so`, only linux-x64 does. The excerpt is in [raw/garnet-arm64-vadd-error.txt](raw/garnet-arm64-vadd-error.txt). That is why the vector-set rows ran on a separate x86-64 pair.

### Command families answered (of 23)

| KiviDB 1.3.0 full | KiviDB 1.3.0 default | Redis 8.12.2 with modules | Dragonfly 2.2.0 | Valkey 9.2.2 bundle | Valkey 9.2.2 | Garnet 2.2.15 (all flags) | Garnet 2.2.15 |
|---:|---:|---:|---:|---:|---:|---:|---:|
| **23** | 21 | 22 | 18 | 16 | 11 | 6 | 5 |

Garnet answers strings, hash field expiry, pub/sub, geo and HyperLogLog. The following return `ERR unknown command` on Garnet:
- streams (`XADD`)
- `FUNCTION`
- `JSON.*`, `FT.*` and `TS.*`
- `BF`, `CF`, `CMS`, `TOPK` and `TDIGEST`
- `WAIT`

`CLIENT TRACKING` returns an unknown-subcommand error. ACL and cluster mode are behind start-up flags; Lua needs `--lua`. KiviDB's default build has no Lua and no functions; the full build has both. The table per family is in [results/tables.md](results/tables.md), and every reply is in `raw/results/compat/`.

## Caveats

- **Redis Cluster has 2 rounds, not 3.** Redis 8.12 refuses to start a cluster with TLS off unless `--cluster-bus-port-protected-mode no` is set. Round 1 failed to start; rounds 2 and 3 ran with the flag. memtier in cluster mode also needs more client CPU per request, so its rows are a lower bound on what the cluster can do.
- **Snapshot times are not compared.** memtier's default values compress very well: Dragonfly's dump of 10 GiB is 178 MB and takes 0.8 s. Memory added during the snapshot does not depend on this, and the memory table reports that.
- **The Valkey vector rows are anomalous.** On glove-25 Valkey reads 1.7-1.8k q/s at every ef from 64 to 512, with about 55-60 ms per query. The load generator was 99% idle and the server mostly idle, and `INFO search` reports a 0.86 ms p50 inside the index. The cost is fixed per query, outside the index search, and its cause was not found. The tool's `redis` adapter against Valkey fails differently (0 results on glove; `FT.INFO` errors on the others); those runs are kept in `results/vector-valkey-redis-engine/` inside the tarball and not used.
- **The Valkey h-and-m runs are shortened.** The full sweep at 1 client ran at 46 q/s and would have taken hours, so it was stopped (its log is `killed-full-run.log`). It was replaced by one repetition each at 100 clients and at 1 client, ef 128.
- **Vector-set rows at 1 client** are bound by the Python client in every engine (about 1k q/s); compare the 16 and 100 client rows.
- **The Garnet vector-set rows ran on x86-64**, on different machines from the arm64 rows. Compare them only with the KiviDB and Redis rows of the same table.
- **Where KiviDB is behind** in this session:
  - Garnet: `SET` at pipeline 16 (17.36M against 19.97M, -13%; 18.47M against 21.05M at 600 connections), `MSET` of 10 keys (893K against 1.64M), `SET` 1 KB at pipeline 16 (-2.5%), `GET` at pipeline 64 (-0.5%, inside the spread) and Lua at 64 connections (-2%).
  - Redis: dbpedia vector search at 1 and 16 clients (-17% and -13%).
  - Dragonfly: bytes per key (133.5 against 144.5 at 100 B), and memory and write max during a snapshot.

## Running it again

1. Launch the two instances with the user-data scripts in `harness/`, then run `install-engines.sh` on the server.
2. On the client, run `session.sh <phase>` for tune, core, latency, lua, memory and compat.
3. For the vector rows, run `vector.sh suite` and `vector.sh vset` (`vset-x86.sh` on the x86 pair).
4. Build the tables from the unpacked tarball with `python3 harness/aggregate.py results out`, `python3 harness/vecsum.py results` and `python3 harness/vsetsum.py raw/vset-x86/pass1 raw/vset-x86/pass2`.
