# KiviDB 1.3.0: the complete benchmark report

Every number from the 1.3.0 benchmarks and release checks in one file, against 1.2.2 and, where a check ran them, against Redis, Dragonfly, Valkey and Garnet. It was measured on Azure VMs, AKS and AWS bare metal from 2026-12-11 to 2026-12-15.

Each check's README has the harness, the exact flags, the raw data and how to run it again; this report links to them. The index of the checks is [release-checks/README.md](release-checks/README.md). Sections for which 1.3.0 has no measurement yet say so in one line.

**What was measured.**
- **The build.** 1.3.0 is commit `cb78c223`. The bare-metal run and the arm64 core run (section 1), the profiling run (section 3), the vector check (section 5), the release gate (section 7), the functional and operator checks (section 8), the memory check (section 4) and a second Azure D32s_v5 run with 1.3.0 and 1.2.2 only (section 1) ran on its binaries on 2026-12-15. The first bare-metal, core, profiling and vector runs (2026-12-12 to 2026-12-14) ran on `957b0f11`; their tables stay in this report and the folders' READMEs, next to the new ones.
- **The earlier commit.** The other checks (the first Azure D32s_v5 throughput and memory runs, the other 51 gate suites, and the first functional and operator runs) ran on commit `d013eed5`. The only source change between `d013eed5` and `957b0f11` is one search filter-set commit (`3e3a0c40`: `src/vector/postings.rs` and `src/commands/search.rs`) plus the version line.
- **The baseline.** 1.2.2, the published release, on the same machines in the same session.

**Names used in the tables.**
- *KiviDB 1.3.0*: the release code. *KiviDB 1.2.2*: the previous release.
- *Redis*: 8.10.3 in the D32s_v5 throughput run, 8.10.2 in the release gate. *Valkey*: 9.1.3. *Dragonfly*: 2.0.2. *Garnet*: 2.2.5.
- Worker threads: the default is the available CPUs minus 2 (30 on 32 vCPUs). Where a table says `--threads 32`, every vCPU is a worker.

## Contents

- [Head to head, same session](#head-to-head-same-session): KiviDB 1.3.0 against Garnet, Dragonfly, Redis, Redis Cluster and Valkey on bare metal, 2026-12-16 (throughput, latency at equal load, Lua, memory, vector, compatibility)

1. [Core strings](#1-core-strings-get-set-mget-mset): `GET`, `SET` on an Azure D32s_v5 VM; bare-metal headline throughput
2. [Data types](#2-data-types-lists-hashes-sets-sorted-sets-counters): throughput and memory of lists, hashes, sets, sorted sets and counters on Azure arm64; memory by type from the release gate
3. [Profiling](#3-profiling-where-the-cpu-goes): instructions per command
4. [Memory](#4-memory): bytes per key, growth, snapshots, eviction, active defrag, snapshot load
5. [Vector search](#5-vector-search)
6. [KiviDB as a cache (#202)](#6-kividb-as-a-cache-issue-202)
7. [The release gate](#7-the-release-gate)
8. [Release tests](#8-release-tests-smoke-soak-failover-operator): smoke, soak, failover, operator
9. [Where KiviDB is behind](#9-where-kividb-is-behind)
10. [What is not covered](#10-what-is-not-covered)

## Summary

| | KiviDB 1.3.0 | KiviDB 1.2.2 | Best other | Redis |
|---|---|---|---|---|
| `GET` 100 B, pipeline 16, AWS c7gn.metal, 32 cores | 21.51M ops/s (median of 12 rounds) | 21.72M (12 rounds) | Garnet 20.51M | 2.39M |
| `SET` 100 B, pipeline 16, AWS c7gn.metal, 32 cores | 18.69M ops/s (median of 12 rounds) | 19.01M (12 rounds) | Garnet 20.05M | 1.97M |
| `GET` 100 B, pipeline 16, Azure D32s_v5 (network-capped) | 5.70M ops/s | 5.66M | Redis Cluster 6.01M | 1.47M |
| `SET` 100 B, pipeline 16, Azure D32s_v5 (network-capped) | 5.46M ops/s | 5.49M | Redis Cluster 5.94M | 1.14M |
| `GET` 100 B, no pipelining, Azure D32s_v5 | 1.37M ops/s | 1.33M | Garnet 1.37M | 0.89M |
| `SET` 100 B, no pipelining, Azure D32s_v5 | 1.36M ops/s | 1.32M | Redis Cluster 1.86M | 0.78M |
| `LPUSH` 2 KB, pipeline 16, Azure D32ps_v5 (network-capped) | 1.78M ops/s | 1.81M | Dragonfly 1.74M | 355k |
| `ZADD` 100 B, pipeline 16, Azure D32ps_v5 | 4.09M ops/s | 3.75M | Dragonfly 3.08M | 185k |
| Memory, 100k sorted sets of 10 members of 100 B | 193 MiB | 217 MiB | Dragonfly 160 MiB | 250 MiB |
| Bytes per key, 10M keys of 100 B, Azure D32s_v5 | 143.5 | 143.5 | Dragonfly 133.8 | 178.0 |
| RSS bytes per key at 50M keys of 100 B | 140.4 | 140.7 | | |
| Memory added by `BGSAVE`, 30M keys of 1 KB under 100k SET/s | 1.51 GiB | 1.53 GiB | | |
| Load of a 30M x 1 KB snapshot | 85.6 s | 90.5 s | | |
| Filtered vector search (h-and-m), 100 clients, ef 128 | 4,499 q/s | 4,388 q/s | | |
| glove-25, 100 clients, ef 128 | 50,698 q/s | 33,825 q/s | | |
| dbpedia-1M ingest (upload + index), median of 3 loads | 163.7 s | 232.2 s | | |
| Same session 2026-12-16, `c7gn.metal`: `GET` 100 B, pipeline 16 | 20.70M ops/s, p99 0.383 ms | | Garnet 19.87M, p99 0.999 ms | 2.38M |
| Same session: `GET` 100 B, no pipelining | 3.24M ops/s, p99 0.639 ms | | Dragonfly 2.75M, Garnet 2.49M (p99 3.743 ms) | 1.29M |
| Same session: `SET` 100 B, pipeline 64 | 22.42M ops/s | | Garnet 21.68M | 1.39M |
| Same session: p99 at an equal 1M `GET`/s, no pipelining | 0.511 ms | | Dragonfly 0.771, Garnet 1.911 | 1.707 |
| Same session: `MGET` of 10 keys | 2.13M commands/s | | Garnet 1.66M | 221K |
| Same session: Lua `EVALSHA`, 512 connections | 2.12M ops/s (full build) | | Garnet 1.82M | 457K |
| Same session: glove-25 vector search, 100 clients, ef 128 | 83,401 q/s | | Dragonfly 39,400 (Garnet: no search index) | 39,116 |
| Same session: filtered vector search (h-and-m), 100 clients | 6,935 q/s | | Dragonfly 1,088 | 2,795 |
| Vector sets `VSIM`, 1M vectors, 100 clients (x86-64) | 104,566 q/s @ recall 0.825 | | Garnet 51,578 @ 0.686 | 15,833 @ 0.799 |
| Release gate, 64 suites | 64 pass on `cb78c223` (1,898 metrics, 0 outside their gate, no row run twice) | | | |
| Redis Tcl suite, per unit (`io_uring` / `tokio`) | 2694/8, 2696/6 | 2698/5, 2700/3 | | |
| Operator on AKS, 28 scenarios | 0 acknowledged writes not found in 4,439,229 read back | | | |

The D32s_v5 rows are a cloud VM whose network path caps the result. They are the recorded run (westus2, one virtual network, private addresses); the run on `cb78c223` (centralindia, two resource groups, public addresses, 1.3.0 and 1.2.2 only) is in section 1 and is not comparable with these rows. The c7gn.metal rows are the bare-metal headline numbers (section 1): the KiviDB columns are the medians of 12 rounds of two sessions on `cb78c223` (2026-12-15; the first run on `957b0f11` read 21.88M and 18.71M against 21.46M and 19.01M), both builds with 32 workers; their Garnet and Redis columns are the 2026-11-10 session.

## Hardware

Each check ran on its own machines, with the server and the load generator on separate machines. Apart from the bare-metal check (two AWS `c7gn.metal`), these are cloud VMs, so their absolute numbers are lower than bare-metal numbers. Engines are compared on the same machines in the same session.

| Check | Server | Load generator | Region |
|---|---|---|---|
| Bare metal ([baremetal](release-checks/baremetal/README.md)) | AWS `c7gn.metal`, 64 vCPU Graviton3, Ubuntu 22.04, kernel 6.8 (aws); the engine confined to cores 0-31 | AWS `c7gn.metal`, memtier_benchmark 2.5.2, 60 threads | us-east-1f, cluster placement group |
| Throughput ([azure-d32](release-checks/azure-d32/README.md)) | `Standard_D32s_v5`, 32 vCPU, Ubuntu 24.04, kernel 7.0 (azure) | `Standard_D32s_v5`, memtier_benchmark 2.5.2, 60 threads | westus2 (recorded run), centralindia (run on `cb78c223`, public addresses) |
| Arm64 core ([core](release-checks/core/README.md)) | `Standard_D32ps_v5`, 32 vCPU Ampere Altra, 128 GB, Ubuntu 24.04, kernel 7.0 (azure) | 2 x `Standard_D16ps_v5`, memtier_benchmark 2.5.2 | centralindia (recorded run), swedencentral (run on `cb78c223`) |
| Profiling ([profiling](release-checks/profiling/README.md)) | `Standard_D16ps_v5`, 16 vCPU Ampere Altra, 64 GB, Ubuntu 24.04 | `Standard_D16ps_v5`, memtier_benchmark 2.6.1 | centralindia |
| Memory and snapshots ([memory](release-checks/memory/README.md)) | `Standard_E32ds_v5`, 32 vCPU, 251 GiB, Xeon Platinum 8370C (recorded run; 8573C in the run on `cb78c223`), 1.2 TB local disk | `Standard_D32ls_v5`, memtier_benchmark 2.5.1 | swedencentral |
| Vector ([vector](release-checks/vector/README.md)) | `Standard_D32ps_v5`, 32 vCPU Ampere Altra (arm64), 128 GB | `Standard_D16ps_v5` | swedencentral |
| Release gate ([regressions](release-checks/regressions/README.md)) | `Standard_D4s_v5` and `Standard_D8s_v5` | on the same VM | |
| Functional ([functional](release-checks/functional/README.md)) | `Standard_D4s_v5` (Tcl suite, persistence, power loss, expiry, snapshot compatibility), `Standard_D16s_v5` (replication, cluster) | | |
| Operator ([operator-aks](release-checks/operator-aks/README.md)) | AKS 1.36.6, 4 x `Standard_D4s_v5`, Azure CNI overlay, free tier | in-cluster loaders | centralindia |

## Head to head, same session

On 2026-12-16 every engine ran on the same two AWS `c7gn.metal` machines in one session: 3 rounds in alternating order, the server confined to cores 0-31, and memtier_benchmark 2.5.2. The engines were:
- KiviDB 1.3.0 (`--threads 32`, plus the default)
- Garnet 2.2.15
- Dragonfly 2.2.0 (32 threads)
- Redis 8.12.2 with io-threads 8, and Redis Cluster with 32 primaries
- Valkey 9.2.2 with io-threads 8

Each engine was tuned first. The harness, raw data, every round and the caveats are in [release-checks/competitive](release-checks/competitive/README.md). This section supersedes the other-engine columns of the older sessions elsewhere in this report.

**Throughput, median of 3 rounds, ops/s** (300 connections at pipeline 16 and 64, 1,200 without pipelining)

| scenario | KiviDB 1.3.0 | Garnet 2.2.15 | Dragonfly 2.2.0 | Valkey 9.2.2 | Redis 8.12.2 | Redis Cluster (32) |
|---|---:|---:|---:|---:|---:|---:|
| `GET`, no pipelining | **3.24M** | 2.49M | 2.75M | 1.03M | 1.29M | 1.42M |
| `SET`, no pipelining | **3.40M** | 2.67M | 2.78M | 834K | 1.32M | 1.49M |
| `GET`, pipeline 16 | **20.70M** | 19.87M | 8.66M | 1.63M | 2.38M | 4.78M |
| `SET`, pipeline 16 | 17.36M | **19.97M** | 8.14M | 980K | 1.84M | 4.83M |
| `GET`, pipeline 64 | 22.10M | **22.22M** | 12.18M | 2.16M | 1.83M | 5.64M |
| `SET`, pipeline 64 | **22.42M** | 21.68M | 11.45M | 977K | 1.39M | 5.58M |
| `GET` 1 KB, no pipelining | **3.51M** | 2.46M | 2.47M | 940K | 1.22M | 1.43M |
| `SET` 1 KB, no pipelining | **3.00M** | 2.48M | 2.43M | 994K | 1.11M | 1.39M |
| `GET` 1 KB, pipeline 16 | **9.71M** | 9.28M | 5.23M | 1.44M | 2.10M | 3.76M |
| `SET` 1 KB, pipeline 16 | 10.81M | **11.09M** | 5.48M | 1.35M | 1.63M | 4.42M |
| `MGET` 10 keys (commands/s) | **2.13M** | 1.66M | 1.08M | 206K | 221K | |
| `MSET` 10 keys (commands/s) | 893K | **1.64M** | 832K | 136K | 206K | |

**p99 in the same runs, ms.**

| Scenario | KiviDB | Garnet | Dragonfly | Redis |
|---|---:|---:|---:|---:|
| `GET`, pipeline 16 | **0.383** | 0.999 | 0.935 | 2.255 |
| `SET`, pipeline 16 | **0.479** | 1.015 | 1.095 | 2.847 |
| `GET`, no pipelining | **0.639** (p99.9 0.743) | 3.743 (p99.9 10.239) | 0.775 | 1.663 |
| `MGET` | **0.839** | 5.663 | — | — |

**Latency at the same offered load, p99 ms**

| offered load | KiviDB 1.3.0 | Garnet | Dragonfly | Valkey | Redis |
|---|---|---|---|---|---|
| `GET` 1M/s, no pipelining | **0.511** | 1.911 | 0.771 | 1.427 | 1.707 |
| `SET` 1M/s, no pipelining | **0.451** | 1.711 | 0.731 | reached 748K | 1.403 |
| `GET` 5M/s, pipeline 16 | **0.339** | 0.491 | 0.903 | reached 1.66M | reached 2.30M |
| `SET` 5M/s, pipeline 16 | **0.415** | 0.511 | 1.027 | reached 994K | reached 1.78M |

**Lua `EVALSHA` (one-key rate limiter), 512 connections**

| Engine | ops/s | p99 |
|---|---:|---:|
| KiviDB 1.3.0, full build | **2.12M** | 0.49 ms |
| Garnet | 1.82M | 2.29 ms |
| Dragonfly | 1.81M | |
| Redis | 457K | |
| Valkey | 391K | |

At 64 connections, KiviDB and Garnet are level (1.04M against 1.06M).

**Memory**

| Engine | Bytes per key, 10M × 100 B | Bytes per key, 10M × 1 KB | Memory a snapshot adds (10M × 1 KB, 100k SET/s) |
|---|---:|---:|---:|
| KiviDB | 144.5 | 1,075 | 0.54 GiB |
| Garnet | 253.2 | 1,175 | 1.14 GiB |
| Dragonfly | **133.5** | **962** | **0.05 GiB** |
| Valkey | 169.3 | 1,347 | 4.89 GiB |
| Redis | 179.1 | 1,357 | 4.95 GiB |

**Vector search** (vector-db-benchmark, best of 3)

| dataset, clients | KiviDB 1.3.0 | Redis 8.12.2 | Valkey 9.2.2 bundle | Dragonfly 2.2.0 | Garnet 2.2.15 |
|---|---|---|---|---|---|
| glove-25, 100, ef 128 | **83,401 q/s** @ recall 0.965 | 39,116 @ 0.937 | 1,749 @ 0.937 | 39,400 @ 0.937 | **not supported** (`FT.CREATE`: unknown command) |
| glove-25, 100, ef 512 | **39,997 q/s** @ 0.998 | 15,504 @ 0.995 | 1,732 @ 0.995 | 22,794 @ 0.995 | not supported |
| dbpedia-100K, 100, ef 128 | **15,333 q/s** | 12,855 | 14,464 | 13,945 | not supported |
| dbpedia-100K, 16, ef 128 | 10,378 | **11,922** | 10,709 | 7,013 | not supported |
| h-and-m (filtered), 100, ef 128 | **6,935 q/s** | 2,795 | 701 | 1,088 | not supported |

Two caveats:
- The Valkey glove rows have a fixed cost of about 55 ms per query whose cause was not found.
- The Valkey h-and-m runs are a single repetition. See the check's README.

> 💡 **Garnet has no search index.** `FT.CREATE`, `FT.SEARCH` and `FT.AGGREGATE` return `ERR unknown command` in Garnet 2.2.15, even with every optional flag on. Its only vector similarity is the vector-set preview (`--enable-vector-set-preview`). On arm64 that preview fails: `VADD` closes the connection, because the linux-arm64 release ships no `libdiskann_garnet.so` (`System.DllNotFoundException`). It is compared on x86-64 below.

**Vector sets (`VADD` / `VSIM`)**

Setup: glove-100, Q8, 100 clients, on a pair of `c7i.8xlarge` (x86-64). Two passes, which agree within 2%.

| vectors | engine | Load (VADD/s) | default EF | EF 400 | Peak RSS |
|---|---|---:|---|---|---:|
| 1M | KiviDB 1.3.0 | **45,713** | **104,566 q/s** @ recall 0.825 | **33,244** @ 0.915 | **0.69 GiB** |
| 1M | Redis 8.12.2 | 1,107 | 15,833 @ 0.799 | 7,176 @ 0.901 | 0.88 GiB |
| 1M | Garnet 2.2.15 | 12,625 | 51,578 @ 0.686 | 17,907 @ 0.820 | 1.86 GiB |
| 100k | KiviDB 1.3.0 | **56,390** | **133,428 q/s** @ 0.894 | **46,993** @ 0.964 | |
| 100k | Redis 8.12.2 | 2,284 | 20,399 @ 0.872 | 11,735 @ 0.957 | |
| 100k | Garnet 2.2.15 | 14,748 | 74,102 @ 0.786 | 25,331 @ 0.900 | |

Dragonfly and Valkey have no vector sets.

> 💡 **Commands answered (23 families probed).**
> - KiviDB full build: 23. KiviDB default build: 21 (no Lua and no functions).
> - Redis with modules: 22.
> - Dragonfly: 18.
> - Valkey bundle: 16. Plain Valkey: 11.
> - Garnet: 5 (6 with every flag on).
>
> Garnet returns "unknown command" for:
> - streams
> - JSON
> - search
> - time series
> - Bloom, cuckoo, count-min sketch, top-k and t-digest
> - `FUNCTION`
> - `WAIT`
>
> Garnet also does not support `CLIENT TRACKING`.

**Where KiviDB is behind in this session**
- Garnet:
  - `SET` at pipeline 16: -13% (17.36M against 19.97M).
    With 600 connections (the tuning pass, [tuning.md](release-checks/competitive/results/tuning.md)), KiviDB `--threads 32` reached 18.47M (p99 0.751 ms) against Garnet's 21.05M, with Garnet's p99 at 2.943 ms and p99.9 at 11.519 ms.
  - `MSET` of 10 keys: 893K against 1.64M.
  - `SET` 1 KB at pipeline 16: -2.5%.
  - `GET` at pipeline 64: -0.5%, inside the spread.
- Redis: dbpedia vector search at 1 and 16 clients (-17% and -13%).
- Dragonfly: bytes per key, and the memory a snapshot adds.

## 1. Core strings: GET, SET, MGET, MSET

From [azure-d32](release-checks/azure-d32/README.md), commit `d013eed5`, with 1.2.2 on the same machines in the same rounds.

### Bare-metal headline throughput against Dragonfly, Redis and Garnet

From [baremetal](release-checks/baremetal/README.md), commit `cb78c223` (the published binary, run again on 2026-12-15 in two sessions): two AWS `c7gn.metal` (64 vCPU Graviton3) in one cluster placement group, the server confined to 32 cores, memtier_benchmark 2.5.2 with 60 threads, 10M keys of 100 B, 30 s a scenario. KiviDB 1.3.0 and 1.2.2 (both with `--threads 32`): median of 12 rounds, 4 of session 1 and 8 of session 2, where session 2 alternates which build runs first. The default-worker column is session 1 (4 rounds). Garnet, Dragonfly and Redis were not run again: their columns are the 2026-11-10 session on the same instance type, placement, memtier build and launch commands ([benchmarks/1.2.1](../1.2.1/release-checks/baremetal/README.md)).

| | KiviDB 1.3.0, `--threads 32` | KiviDB 1.3.0, default (30 workers; session 1) | KiviDB 1.2.2, `--threads 32` | Garnet 2.2.5 | Dragonfly 2.0.2 | Redis 8.10.3 |
|---|---:|---:|---:|---:|---:|---:|
| `GET`, pipeline 16 | 21.51M | 21.04M | **21.72M** | 20.51M | 9.01M | 2.39M |
| `SET`, pipeline 16 | 18.69M | 17.75M | 19.01M | **20.05M** | 8.28M | 1.97M |
| `GET`, no pipelining | **3.23M** | 3.13M | **3.23M** | 2.78M | 3.16M | 1.27M |
| `SET`, no pipelining | 3.37M | **3.41M** | 3.33M | 2.89M | 3.20M | 1.24M |
| p99 `GET` / `SET`, pipeline 16 | 0.36 / 0.45 ms | 0.36 / 0.46 | **0.36 / 0.42** | 0.91 / 1.02 | 0.90 / 1.10 | 2.25 / 2.69 |

- `GET` at pipeline 16 is 1.0% below 1.2.2 over the 12 rounds (21.51M against 21.72M; session 1 20.95M against 21.76M, session 2 21.73M against 21.72M). The rounds of both builds lie between 20.9M and 22.4M (spread 5.6% and 6.8%), and 1.3.0 is ahead in 4 of the 8 alternating rounds. The first run on `957b0f11` read 21.88M against 21.46M (+2.0%, 4 rounds).
- `SET` at pipeline 16 is 1.7% below 1.2.2 (18.69M against 19.01M); 1.3.0 is ahead in 1 of the 8 alternating rounds (by 0.1%) and in none of the 4 rounds of session 1. The first run read -1.6% (18.71M against 19.01M).
- The rows without pipelining vary by 15 to 16% from round to round in each build; 1.3.0 and 1.2.2 are level there.
- p99 at pipeline 16 over the 12 rounds is 0.363 ms against 0.355 ms (`GET`) and 0.447 against 0.423 (`SET`); in session 1 it is 0.375 against 0.355 and 0.451 against 0.427.
- With no `--threads`, 1.3.0 starts 30 workers on the 32 cores (the available CPUs minus 2). In session 1 that is 100.4% of the 32-worker `GET` throughput at pipeline 16 and 94.7% of the `SET` throughput (the first run: 97.1% and 95.1%).
- Bytes per key after the load: 143.5 for both builds.

### Azure D32s_v5 (cloud VM, network-capped; not a bare-metal or headline number)

One `Standard_D32s_v5` server and one `Standard_D32s_v5` load-generator VM in the same region and virtual network. Every engine gets every core: the server process is pinned to the 32 vCPUs (`taskset -c 0-31`) and each engine with a thread setting runs with threads equal to the core count. KiviDB runs twice, with its default worker count (30) and with `--threads 32`. Load: memtier_benchmark 2.5.2, 60 threads, 10 million keys of 100 bytes, 30 s per scenario, pipeline 16 (300 connections) and pipeline 1 (1,200 connections), 3 rounds, every engine once per round, order reversed in the middle round. The tables show the median of the rounds with the range.

At pipeline 16 the engines at the top (KiviDB, Garnet, Redis Cluster) land within 10% of each other at 5.5-6.0M ops/s while neither the KiviDB server (about 63% busy) nor the load generator (about 69% busy) is saturated, which points to a per-VM network limit (not measured separately). The top of this table says that these engines can fill the virtual network path of a D32s_v5, not how they rank on cores.

Median ops/s (range of the 3 rounds):

| engine | GET, pipeline 16 | SET, pipeline 16 | GET, no pipelining | SET, no pipelining |
|---|---:|---:|---:|---:|
| KiviDB 1.3.0, `--threads 32` | 5.70M (5.70M-5.71M) | 5.46M (5.46M-5.48M) | 1.37M (1.36M-1.37M) | 1.36M (1.36M-1.36M) |
| KiviDB 1.3.0, default workers (30) | 5.70M (5.69M-5.71M) | 5.47M (5.47M-5.47M) | 1.36M (1.36M-1.36M) | 1.36M (1.35M-1.36M) |
| KiviDB 1.2.2, `--threads 32` | 5.66M (5.65M-5.67M) | 5.49M (5.44M-5.49M) | 1.33M (1.33M-1.34M) | 1.32M (1.32M-1.32M) |
| KiviDB 1.2.2, default workers (30) | 5.64M (5.62M-5.67M) | 5.46M (5.44M-5.46M) | 1.32M (1.31M-1.32M) | 1.30M (1.30M-1.30M) |
| Dragonfly 2.0.2, 32 proactor threads | 4.80M (4.80M-4.81M) | 4.55M (4.52M-4.55M) | 1.28M (1.27M-1.28M) | 1.28M (1.28M-1.28M) |
| Redis 8.10.3, 32 io-threads | 1.47M (1.23M-1.49M) | 1.14M (1.11M-1.18M) | 0.89M (0.88M-0.91M) | 0.78M (0.78M-0.83M) |
| Redis 8.10.3 Cluster, 32 primaries | 6.01M (5.90M-6.16M) | 5.94M (5.81M-5.96M) | 1.13M (1.04M-1.15M) | 1.86M (1.72M-2.06M) |
| Valkey 9.1.3, 32 io-threads | 1.00M (0.91M-1.01M) | 0.62M (0.58M-0.67M) | 0.74M (0.50M-0.76M) | 0.64M (0.36M-0.64M) |
| Garnet 2.2.5, own thread pool | 5.85M (5.83M-5.85M) | 5.61M (5.60M-5.64M) | 1.37M (1.36M-1.38M) | 1.37M (1.35M-1.37M) |

Median p99 latency, ms:

| engine | GET, pipeline 16 | SET, pipeline 16 | GET, no pipelining | SET, no pipelining |
|---|---:|---:|---:|---:|
| KiviDB 1.3.0, `--threads 32` | 1.023 | 1.103 | 1.119 | 1.151 |
| KiviDB 1.3.0, default workers (30) | 1.023 | 1.095 | 1.127 | 1.143 |
| KiviDB 1.2.2, `--threads 32` | 1.039 | 1.103 | 1.255 | 1.255 |
| KiviDB 1.2.2, default workers (30) | 1.047 | 1.111 | 1.247 | 1.335 |
| Dragonfly 2.0.2 | 1.359 | 1.479 | 1.271 | 1.263 |
| Redis 8.10.3 | 3.951 | 5.311 | 2.143 | 2.911 |
| Redis 8.10.3 Cluster | 39.679 | 39.167 | 37.375 | 22.783 |
| Valkey 9.1.3 | 9.663 | 23.167 | 2.527 | 2.895 |
| Garnet 2.2.5 | 0.983 | 1.047 | 1.575 | 1.583 |

1.2.2 to 1.3.0 on the same machines:

| scenario | 1.2.2 `--threads 32` | 1.3.0 `--threads 32` | change | 1.2.2 default | 1.3.0 default | change |
|---|---:|---:|---:|---:|---:|---:|
| GET, pipeline 16 | 5.66M | 5.70M | +0.8% | 5.64M | 5.70M | +1.2% |
| SET, pipeline 16 | 5.49M | 5.46M | -0.5% | 5.46M | 5.47M | +0.2% |
| GET, no pipelining | 1.33M | 1.37M | +2.9% | 1.32M | 1.36M | +3.3% |
| SET, no pipelining | 1.32M | 1.36M | +2.9% | 1.30M | 1.36M | +4.1% |

Default workers (30) and `--threads 32` give the same throughput on this machine in both builds (within 1%).

Bytes per key after the load (10M keys of 100 B): KiviDB 143.5 (both builds), Dragonfly 133.8, Redis 178.0, Redis Cluster 183.3, Valkey 167.0; Garnet does not report it. CPU busy over the measurement windows (client mean / server mean): KiviDB 1.3.0 `--threads 32` 69% / 63%, 1.2.2 69% / 65%, Dragonfly 66% / 100%, Redis Cluster 93% / 63%. Where the network is not the limit, Dragonfly is CPU-bound (server 100% busy) and runs at 4.8M ops/s, and Redis (single command thread with 32 I/O threads) and Valkey are limited by their command thread. Redis Cluster at pipeline 16 shows 18 ms p50: 32 primaries on one host share the same 32 cores with the load.

#### Run again on `cb78c223` (2026-12-15)

1.3.0 against 1.2.2 on commit `cb78c223`: the published default binaries, `--threads 32` and the default worker count (30), memtier_benchmark 2.5.2, 60 threads, 10M keys of 100 B, 3 rounds. **Only KiviDB 1.3.0 and 1.2.2 ran, in a different layout from the table above:** centralindia instead of westus2, two `Standard_D32s_v5` in two resource groups reaching each other over public addresses instead of one virtual network with private addresses. 1.2.2 reads 8-26% above its recorded values in this session (`GET` at pipeline 16 7.14M against 5.66M), so this run is not comparable with the recorded rows or with the other engines' recorded columns. Tables and raw files: [results-cb78c223](release-checks/azure-d32/results-cb78c223/tables.md). The recorded run above stays as it is.

Median ops/s, same session:

| scenario | 1.2.2 `--threads 32` | 1.3.0 `--threads 32` | change | 1.2.2 default (30) | 1.3.0 default (30) | change | spread |
|---|---:|---:|---:|---:|---:|---:|---:|
| GET, pipeline 16 | 7.14M | 7.11M | -0.4% | 7.10M | 7.19M | +1.2% | 2.9% / 3.0% |
| SET, pipeline 16 | 6.57M | 6.69M | +1.9% | 6.52M | 6.64M | +1.9% | 3.3% / 3.6% |
| GET, no pipelining | 1.47M | 1.54M | +5.1% | 1.44M | 1.52M | +5.0% | 1.1% / 1.1% |
| SET, no pipelining | 1.45M | 1.52M | +4.9% | 1.41M | 1.49M | +6.0% | 0.6% / 1.0% |

`GET` at pipeline 16 with `--threads 32` is the one row where 1.3.0 reads below 1.2.2 (-0.4%, inside the 2.9% spread; round 1 7.06M against 7.14M, rounds 2 and 3 above). Without pipelining every round of 1.3.0 is above every round of 1.2.2. p99 in ms, 1.3.0 `--threads 32`: 1.031, 1.095, 1.367, 1.383 (1.2.2: 1.039, 1.135, 1.495, 1.535). Bytes per key after the load: 143.5 in all four configurations. Server CPU busy 69.7% (1.3.0 `--threads 32`) against 71.7% (1.2.2).

### 1 KB and 2 KB values, `MGET` and `MSET` of 10 keys, GET throughput by pipeline depth, server CPU per request

Arm64 cloud VMs in Central India (2026-12-14, commit `957b0f11`, the other engines in the same session): one `Standard_D32ps_v5` server and two `Standard_D16ps_v5` load generators, 10M keys, memtier_benchmark, three rounds, the median with the range. 1.3.0 and 1.2.2 run with `--threads 32`; 1.3.0 also runs with its default 30 workers. Directory: [release-checks/core](release-checks/core/README.md).

How to read it:

- The VMs reach each other over public addresses with no placement group, so absolute numbers are not comparable with the 1.2.0 report or with the D32s_v5 table above. Engine against engine, and 1.3.0 against 1.2.2, are.
- *Limit* says what bounds a row: `client` = the load generators are at 90% CPU or more (the row is a floor), `nic` = the server's 16 Gbps interface, `net` = the network path between the VMs (300-connection pipelined rows stop near 6M ops/s while server and clients have CPU to spare; at depth 64 the same connections carry 16M).
- Redis Cluster has no pipeline 1 rows and no 100 B `SET` row at pipeline 16, and its 1 KB and 2 KB `SET` rows at pipeline 16 have one round: memtier's cluster mode did not finish those runs over this path.

1.3.0 against 1.2.2 (*beyond spread* = every round of one build is above every round of the other; no row is slower beyond the spread):


| Scenario | 1.2.2 | 1.3.0 | Change | Beyond spread? | p99 ms, old → new | server µs/req, old → new |
|---|---:|---:|---:|---|---:|---:|
| 100 B GET p1 | 1.39M [1.38M - 1.39M] (3) | 1.43M [1.43M - 1.45M] (3) | +2.9% | faster | 1.44 → 1.35 | 22.04 → 20.92 |
| 100 B GET p16 | 6.05M [6.04M - 6.06M] (3) | 6.10M [6.07M - 6.13M] (3) | +0.9% | faster | 1.06 → 1.03 | 3.75 → 3.68 |
| 100 B SET p1 | 1.36M [1.36M - 1.37M] (3) | 1.42M [1.41M - 1.43M] (3) | +4.0% | faster | 1.49 → 1.38 | 22.61 → 21.32 |
| 100 B SET p16 | 5.71M [5.67M - 5.72M] (3) | 5.86M [5.83M - 5.90M] (3) | +2.5% | faster | 1.25 → 1.18 | 4.28 → 4.19 |
| 1 KB GET p1 | 1.34M [1.33M - 1.34M] (3) | 1.39M [1.39M - 1.40M] (3) | +4.0% | faster | 1.49 → 1.43 | 23.29 → 21.89 |
| 1 KB GET p16 | 1.90M [1.88M - 1.91M] (3) | 1.89M [1.89M - 1.89M] (3) | -0.4% | no (NIC) | 6.88 → 6.94 | 8.43 → 8.38 |
| 1 KB SET p1 | 1.32M [1.31M - 1.33M] (3) | 1.37M [1.36M - 1.39M] (3) | +3.8% | faster | 1.54 → 1.47 | 23.57 → 22.31 |
| 1 KB SET p16 | 2.83M [2.82M - 2.83M] (3) | 2.82M [2.80M - 2.82M] (3) | -0.3% | no (NIC) | 6.14 → 5.82 | 8.14 → 7.53 |
| 2 KB GET p1 | 921K [921K - 921K] (3) | 925K [920K - 927K] (3) | +0.4% | no (NIC) | 2.80 → 2.80 | 28.44 → 27.61 |
| 2 KB GET p16 | 968K [951K - 977K] (3) | 959K [942K - 962K] (3) | -0.9% | no (NIC) | 9.09 → 9.09 | 13.90 → 13.90 |
| 2 KB SET p1 | 1.06M [1.06M - 1.08M] (3) | 1.19M [1.19M - 1.21M] (3) | +12.6% | faster | 2.03 → 1.77 | 28.64 → 26.10 |
| 2 KB SET p16 | 1.44M [1.43M - 1.44M] (3) | 1.45M [1.43M - 1.46M] (3) | +1.1% | no (NIC) | 8.64 → 8.70 | 10.93 → 10.38 |
| 100 B MGET10 p1 | 988K [979K - 998K] (3) | 1.11M [1.11M - 1.13M] (3) | +12.4% | faster | 1.92 → 1.74 | 32.31 → 28.71 |
| 100 B MSET10 p1 | 569K [562K - 570K] (3) | 591K [588K - 594K] (3) | +3.9% | faster | 3.41 → 3.29 | 55.47 → 53.27 |
| 100 B GET p1 | 453K [453K - 454K] (3) | 453K [450K - 456K] (3) | -0.1% | no | 0.85 → 0.85 | 38.89 → 39.16 |
| 100 B GET p4 | 1.77M [1.76M - 1.78M] (3) | 1.78M [1.78M - 1.79M] (3) | +0.6% | faster | 0.87 → 0.86 | 10.69 → 10.64 |
| 100 B GET p64 | 16.01M [15.92M - 16.08M] (3) | 16.32M [16.26M - 16.39M] (3) | +1.9% | faster | 1.82 → 1.82 | 1.99 → 1.94 |

*(NIC)*: the row is at the server's network interface, so a change below the spread is not a result. *Beyond spread* means every round of one build is above every round of the other. No row is slower beyond the spread.

#### 1.3.0 against 1.2.2 on `cb78c223` (Sweden Central, 2026-12-15)

The final build, with 1.2.2 in the same session, the same harness and VM sizes, three rounds. It ran in swedencentral, not centralindia, and the network path between the VMs there is faster: 1.2.2 itself reads 10.71M `GET` per second at pipeline 16 (100 B) against 6.05M in the recorded session. Its absolute numbers are higher than the recorded tables above and must not be put next to the Redis, Redis Cluster, Valkey, Dragonfly and Garnet rows, which were not run in this session; compare the two KiviDB builds with each other. Both builds with `--threads 32`; *Beyond spread* is as above.

| Row | 1.2.2 | 1.3.0 | Change | Beyond spread? | spread 1.3.0 / 1.2.2 | p99 ms, 1.2.2 -> 1.3.0 | server us/req, 1.2.2 -> 1.3.0 | limit (1.3.0) |
|---|---:|---:|---:|---|---:|---:|---:|---|
| 100 B GET p1 | 1.60M [1.58M - 1.67M] | 1.60M [1.58M - 1.72M] | -0.2% | no | 8.5% / 6.0% | 1.16 -> 1.20 | 19.66 -> 19.25 | client |
| 100 B GET p16 | 10.71M [10.70M - 10.80M] | 11.21M [11.17M - 11.25M] | +4.7% | faster | 0.7% / 0.9% | 0.86 -> 0.81 | 2.87 -> 2.71 | client |
| 100 B SET p1 | 1.64M [1.59M - 1.65M] | 1.61M [1.60M - 1.62M] | -2.0% | no | 1.3% / 3.5% | 1.13 -> 1.19 | 19.29 -> 19.17 | client |
| 100 B SET p16 | 8.57M [8.55M - 8.63M] | 8.78M [8.74M - 8.86M] | +2.5% | faster | 1.4% / 1.0% | 1.14 -> 1.16 | 3.43 -> 3.32 | - |
| 1 KB GET p1 | 1.57M [1.55M - 1.61M] | 1.53M [1.53M - 1.62M] | -2.1% | no | 5.9% / 4.0% | 1.14 -> 1.27 | 20.32 -> 20.21 | client |
| 1 KB GET p16 | 1.88M [1.87M - 1.88M] | 1.88M [1.87M - 1.88M] | -0.2% | no (NIC) | 0.3% / 0.5% | 7.36 -> 7.39 | 8.00 -> 7.93 | nic |
| 1 KB SET p1 | 1.55M [1.48M - 1.55M] | 1.56M [1.55M - 1.57M] | +0.6% | no (NIC) | 1.6% / 4.5% | 1.18 -> 1.22 | 20.45 -> 19.98 | client+nic |
| 1 KB SET p16 | 2.80M [2.79M - 2.80M] | 2.80M [2.80M - 2.81M] | +0.0% | no (NIC) | 0.5% / 0.2% | 7.07 -> 7.01 | 6.06 -> 5.66 | nic |
| 2 KB GET p1 | 922K [920K - 924K] | 922K [920K - 923K] | -0.0% | no (NIC) | 0.3% / 0.5% | 2.78 -> 2.81 | 28.11 -> 27.59 | nic |
| 2 KB GET p16 | 949K [944K - 956K] | 942K [941K - 950K] | -0.8% | no (NIC) | 1.0% / 1.3% | 9.21 -> 9.21 | 14.16 -> 14.17 | nic |
| 2 KB SET p1 | 1.26M [1.23M - 1.27M] | 1.28M [1.28M - 1.30M] | +2.2% | faster | 1.6% / 3.0% | 1.55 -> 1.53 | 25.14 -> 24.53 | client+nic |
| 2 KB SET p16 | 1.43M [1.43M - 1.43M] | 1.43M [1.43M - 1.46M] | +0.1% | no (NIC) | 2.1% / 0.0% | 9.15 -> 9.15 | 9.06 -> 7.85 | nic |
| 100 B MGET10 p1 | 1.20M [1.16M - 1.20M] | 1.21M [1.18M - 1.21M] | +1.4% | no | 2.4% / 3.7% | 1.42 -> 1.39 | 26.67 -> 26.31 | client |
| 100 B MSET10 p1 | 591K [584K - 597K] | 615K [613K - 617K] | +4.1% | faster | 0.6% / 2.2% | 2.99 -> 2.86 | 53.57 -> 51.46 | - |
| GET p1 (300 conn) 100 B | 1.18M [1.17M - 1.19M] | 1.21M [1.20M - 1.23M] | +2.3% | faster | 2.0% / 1.4% | 0.51 -> 0.50 | 24.00 -> 23.31 | - |
| GET p4 (300 conn) 100 B | 4.17M [4.13M - 4.23M] | 4.33M [4.31M - 4.37M] | +3.9% | faster | 1.4% / 2.4% | 0.60 -> 0.57 | 7.13 -> 6.74 | - |
| GET p64 (300 conn) 100 B | 17.45M [17.38M - 17.46M] | 17.46M [17.33M - 17.53M] | +0.1% | no (NIC) | 1.1% / 0.5% | 1.61 -> 1.66 | 1.83 -> 1.83 | client+nic |
With 1.3.0's default worker count (30), two rows are below 1.2.2 beyond the spread: `GET` at depth 64 reads 17.16M against 17.45M (-1.6%; three rounds 16.91M to 17.32M) and 1 KB `GET` at pipeline 16 reads 1.87M against 1.88M (-0.4%, at the network interface). The other default-worker rows are level or ahead (100 B `GET` at pipeline 16 11.20M, +4.6%). Every row: [results-cb78c223/compare.md](release-checks/core/results-cb78c223/compare.md).

#### 100 B values

| Engine | Workload | ops/s | min-max | p50 / p99 / p99.9 ms | Server CPU | Client CPU | Limit |
|---|---|---:|---:|---:|---:|---:|---|
| KiviDB 1.3.0, --threads 32 | GET, pipeline 1 | 1.43M | 1.43M-1.45M | 0.82 / 1.35 / 2.48 | 93% | 90% | client |
| KiviDB 1.3.0, default workers (30) | GET, pipeline 1 | 1.43M | 1.43M-1.44M | 0.82 / 1.26 / 2.45 | 91% | 90% |  |
| KiviDB 1.2.2, --threads 32 | GET, pipeline 1 | 1.39M | 1.38M-1.39M | 0.84 / 1.44 / 2.67 | 96% | 89% |  |
| Garnet 2.2.5 | GET, pipeline 1 | 1.02M | 1.01M-1.03M | 1.00 / 3.23 / 4.99 | 94% | 78% |  |
| Dragonfly 2.0.2 | GET, pipeline 1 | 1.30M | 1.30M-1.31M | 0.90 / 1.42 / 2.73 | 98% | 86% |  |
| Redis 8.10.3, io-threads 24 | GET, pipeline 1 | 686K | 667K-690K | 1.74 / 2.88 / 4.16 | 52% | 62% |  |
| Valkey 9.1.3, io-threads 24 | GET, pipeline 1 | 595K | 565K-602K | 2.00 / 2.88 / 4.05 | 38% | 53% |  |
| KiviDB 1.3.0, --threads 32 | GET, pipeline 16 | 6.10M | 6.07M-6.13M | 0.77 / 1.03 / 1.26 | 70% | 63% | net |
| KiviDB 1.3.0, default workers (30) | GET, pipeline 16 | 6.09M | 6.04M-6.09M | 0.77 / 1.05 / 1.25 | 69% | 63% | net |
| KiviDB 1.2.2, --threads 32 | GET, pipeline 16 | 6.05M | 6.04M-6.06M | 0.78 / 1.06 / 1.30 | 71% | 63% | net |
| Garnet 2.2.5 | GET, pipeline 16 | 6.04M | 6.02M-6.13M | 0.75 / 1.35 / 1.92 | 72% | 63% | net |
| Dragonfly 2.0.2 | GET, pipeline 16 | 4.62M | 4.59M-4.69M | 1.00 / 1.57 / 4.61 | 93% | 50% |  |
| Redis Cluster 8.10.3 (32 shards) | GET, pipeline 16 | 5.58M | 5.56M-5.64M | 18.94 / 27.01 / 33.28 | 79% | 95% | client |
| Redis 8.10.3, io-threads 24 | GET, pipeline 16 | 1.27M | 1.26M-1.28M | 4.13 / 5.63 / 6.88 | 64% | 21% |  |
| Valkey 9.1.3, io-threads 24 | GET, pipeline 16 | 1.20M | 1.20M-1.27M | 4.13 / 7.39 / 8.83 | 69% | 16% | net |
| KiviDB 1.3.0, --threads 32 | SET, pipeline 1 | 1.42M | 1.41M-1.43M | 0.82 / 1.38 / 2.58 | 94% | 90% |  |
| KiviDB 1.3.0, default workers (30) | SET, pipeline 1 | 1.42M | 1.41M-1.43M | 0.83 / 1.29 / 2.45 | 92% | 90% |  |
| KiviDB 1.2.2, --threads 32 | SET, pipeline 1 | 1.36M | 1.36M-1.37M | 0.85 / 1.49 / 2.61 | 96% | 89% |  |
| Garnet 2.2.5 | SET, pipeline 1 | 1.00M | 995K-1.02M | 1.01 / 3.36 / 4.96 | 95% | 78% |  |
| Dragonfly 2.0.2 | SET, pipeline 1 | 1.29M | 1.29M-1.29M | 0.91 / 1.45 / 2.78 | 99% | 86% |  |
| Redis 8.10.3, io-threads 24 | SET, pipeline 1 | 642K | 625K-654K | 1.85 / 2.93 / 4.19 | 48% | 60% |  |
| Valkey 9.1.3, io-threads 24 | SET, pipeline 1 | 420K | 418K-423K | 2.85 / 3.98 / 5.15 | 31% | 42% |  |
| KiviDB 1.3.0, --threads 32 | SET, pipeline 16 | 5.86M | 5.83M-5.90M | 0.80 / 1.18 / 1.56 | 76% | 57% | net |
| KiviDB 1.3.0, default workers (30) | SET, pipeline 16 | 5.83M | 5.83M-5.86M | 0.81 / 1.14 / 1.46 | 75% | 59% | net |
| KiviDB 1.2.2, --threads 32 | SET, pipeline 16 | 5.71M | 5.67M-5.72M | 0.81 / 1.25 / 1.66 | 76% | 57% | net |
| Garnet 2.2.5 | SET, pipeline 16 | 6.22M | 6.21M-6.24M | 0.75 / 1.14 / 1.58 | 78% | 61% | net |
| Dragonfly 2.0.2 | SET, pipeline 16 | 4.28M | 4.28M-4.31M | 1.10 / 1.60 / 2.35 | 94% | 45% |  |
| Redis 8.10.3, io-threads 24 | SET, pipeline 16 | 1.13M | 1.12M-1.16M | 4.51 / 6.17 / 7.74 | 65% | 21% |  |
| Valkey 9.1.3, io-threads 24 | SET, pipeline 16 | 716K | 705K-734K | 5.76 / 17.66 / 18.94 | 53% | 9% | net |


#### 1 KB values

| Engine | Workload | ops/s | min-max | p50 / p99 / p99.9 ms | Server CPU | Client CPU | Limit |
|---|---|---:|---:|---:|---:|---:|---|
| KiviDB 1.3.0, --threads 32 | GET, pipeline 1 | 1.39M | 1.39M-1.40M | 0.83 / 1.43 / 2.59 | 95% | 90% | client |
| KiviDB 1.3.0, default workers (30) | GET, pipeline 1 | 1.40M | 1.39M-1.40M | 0.84 / 1.31 / 2.54 | 92% | 91% | client |
| KiviDB 1.2.2, --threads 32 | GET, pipeline 1 | 1.34M | 1.33M-1.34M | 0.87 / 1.49 / 2.61 | 97% | 89% |  |
| Garnet 2.2.5 | GET, pipeline 1 | 895K | 893K-916K | 1.09 / 4.03 / 6.30 | 88% | 75% |  |
| Dragonfly 2.0.2 | GET, pipeline 1 | 1.23M | 1.23M-1.23M | 0.95 / 1.53 / 3.57 | 99% | 86% |  |
| Redis 8.10.3, io-threads 24 | GET, pipeline 1 | 691K | 680K-825K | 1.72 / 2.80 / 3.97 | 53% | 65% |  |
| Valkey 9.1.3, io-threads 24 | GET, pipeline 1 | 557K | 553K-579K | 2.14 / 3.07 / 4.13 | 40% | 50% |  |
| KiviDB 1.3.0, --threads 32 | GET, pipeline 16 | 1.89M | 1.89M-1.89M | 1.33 / 6.94 / 7.78 | 49% | 48% | nic |
| KiviDB 1.3.0, default workers (30) | GET, pipeline 16 | 1.89M | 1.89M-1.89M | 1.35 / 6.88 / 7.52 | 49% | 49% | nic |
| KiviDB 1.2.2, --threads 32 | GET, pipeline 16 | 1.90M | 1.88M-1.91M | 1.35 / 6.88 / 7.71 | 50% | 49% | nic |
| Garnet 2.2.5 | GET, pipeline 16 | 1.89M | 1.87M-1.91M | 1.37 / 7.33 / 8.96 | 51% | 48% | nic |
| Dragonfly 2.0.2 | GET, pipeline 16 | 1.91M | 1.87M-1.94M | 1.98 / 5.66 / 7.10 | 74% | 62% | nic |
| Redis Cluster 8.10.3 (32 shards) | GET, pipeline 16 | 1.83M | 1.83M-1.84M | 12.99 / 235.52 / 509.95 | 83% | 93% | client+nic |
| Redis 8.10.3, io-threads 24 | GET, pipeline 16 | 1.16M | 1.13M-1.16M | 4.25 / 4.99 / 7.01 | 65% | 37% |  |
| Valkey 9.1.3, io-threads 24 | GET, pipeline 16 | 1.11M | 1.09M-1.17M | 4.22 / 9.73 / 11.13 | 75% | 31% | net |
| KiviDB 1.3.0, --threads 32 | SET, pipeline 1 | 1.37M | 1.36M-1.39M | 0.85 / 1.47 / 2.78 | 95% | 93% | client |
| KiviDB 1.3.0, default workers (30) | SET, pipeline 1 | 1.38M | 1.37M-1.39M | 0.85 / 1.33 / 2.58 | 92% | 91% | client |
| KiviDB 1.2.2, --threads 32 | SET, pipeline 1 | 1.32M | 1.31M-1.33M | 0.89 / 1.54 / 2.86 | 97% | 90% | client |
| Garnet 2.2.5 | SET, pipeline 1 | 877K | 876K-897K | 1.11 / 4.22 / 6.50 | 88% | 76% |  |
| Dragonfly 2.0.2 | SET, pipeline 1 | 1.21M | 1.21M-1.21M | 0.97 / 1.56 / 2.86 | 99% | 86% |  |
| Redis 8.10.3, io-threads 24 | SET, pipeline 1 | 667K | 637K-679K | 1.78 / 2.56 / 4.01 | 50% | 63% |  |
| Valkey 9.1.3, io-threads 24 | SET, pipeline 1 | 584K | 579K-602K | 2.03 / 2.99 / 4.03 | 47% | 54% |  |
| KiviDB 1.3.0, --threads 32 | SET, pipeline 16 | 2.82M | 2.80M-2.82M | 1.01 / 5.82 / 6.40 | 66% | 46% | nic |
| KiviDB 1.3.0, default workers (30) | SET, pipeline 16 | 2.82M | 2.81M-2.88M | 0.98 / 5.98 / 6.37 | 69% | 46% | nic |
| KiviDB 1.2.2, --threads 32 | SET, pipeline 16 | 2.83M | 2.82M-2.83M | 0.93 / 6.14 / 6.50 | 72% | 46% | nic |
| Garnet 2.2.5 | SET, pipeline 16 | 2.81M | 2.80M-2.83M | 0.86 / 6.37 / 6.97 | 68% | 40% | nic |
| Dragonfly 2.0.2 | SET, pipeline 16 | 2.81M | 2.80M-2.82M | 1.67 / 3.17 / 6.08 | 93% | 42% | nic |
| Redis Cluster 8.10.3 (32 shards) | SET, pipeline 16 | 2.49M | 2.49M-2.49M | 24.45 / 86.02 / 182.27 | 89% | 94% | client+nic |
| Redis 8.10.3, io-threads 24 | SET, pipeline 16 | 981K | 974K-1.02M | 4.99 / 6.11 / 8.06 | 69% | 21% |  |
| Valkey 9.1.3, io-threads 24 | SET, pipeline 16 | 999K | 994K-1.03M | 4.05 / 11.78 / 13.05 | 76% | 16% | net |


#### 2 KB values

| Engine | Workload | ops/s | min-max | p50 / p99 / p99.9 ms | Server CPU | Client CPU | Limit |
|---|---|---:|---:|---:|---:|---:|---|
| KiviDB 1.3.0, --threads 32 | GET, pipeline 1 | 925K | 920K-927K | 1.14 / 2.80 / 4.16 | 79% | 83% | nic |
| KiviDB 1.3.0, default workers (30) | GET, pipeline 1 | 922K | 920K-926K | 1.13 / 2.85 / 4.13 | 78% | 82% | nic |
| KiviDB 1.2.2, --threads 32 | GET, pipeline 1 | 921K | 921K-921K | 1.14 / 2.80 / 4.19 | 82% | 82% | nic |
| Garnet 2.2.5 | GET, pipeline 1 | 824K | 788K-834K | 1.22 / 4.25 / 6.08 | 89% | 82% | nic |
| Dragonfly 2.0.2 | GET, pipeline 1 | 921K | 920K-921K | 1.18 / 2.54 / 4.00 | 91% | 84% | nic |
| Redis 8.10.3, io-threads 24 | GET, pipeline 1 | 642K | 639K-648K | 1.82 / 3.29 / 4.64 | 54% | 72% |  |
| Valkey 9.1.3, io-threads 24 | GET, pipeline 1 | 573K | 568K-573K | 2.08 / 3.02 / 4.42 | 46% | 62% |  |
| KiviDB 1.3.0, --threads 32 | GET, pipeline 16 | 959K | 942K-962K | 2.78 / 9.09 / 9.92 | 41% | 41% | nic |
| KiviDB 1.3.0, default workers (30) | GET, pipeline 16 | 963K | 962K-969K | 2.73 / 9.02 / 9.73 | 40% | 41% | nic |
| KiviDB 1.2.2, --threads 32 | GET, pipeline 16 | 968K | 951K-977K | 2.75 / 9.09 / 10.05 | 42% | 41% | nic |
| Garnet 2.2.5 | GET, pipeline 16 | 973K | 964K-976K | 2.62 / 9.66 / 10.43 | 42% | 41% | nic |
| Dragonfly 2.0.2 | GET, pipeline 16 | 962K | 942K-981K | 3.07 / 9.73 / 11.39 | 54% | 44% | nic |
| Redis Cluster 8.10.3 (32 shards) | GET, pipeline 16 | 929K | 929K-931K | 9.73 / 485.38 / 1089.54 | 70% | 75% | nic |
| Redis 8.10.3, io-threads 24 | GET, pipeline 16 | 964K | 963K-966K | 4.74 / 9.34 / 9.98 | 53% | 43% | nic |
| Valkey 9.1.3, io-threads 24 | GET, pipeline 16 | 963K | 945K-964K | 4.70 / 9.92 / 11.26 | 69% | 40% | nic |
| KiviDB 1.3.0, --threads 32 | SET, pipeline 1 | 1.19M | 1.19M-1.21M | 0.97 / 1.77 / 3.10 | 97% | 91% | client+nic |
| KiviDB 1.3.0, default workers (30) | SET, pipeline 1 | 1.19M | 1.18M-1.20M | 0.98 / 1.61 / 2.94 | 94% | 90% | nic |
| KiviDB 1.2.2, --threads 32 | SET, pipeline 1 | 1.06M | 1.06M-1.08M | 1.10 / 2.03 / 3.33 | 95% | 84% | nic |
| Garnet 2.2.5 | SET, pipeline 1 | 724K | 710K-748K | 1.25 / 5.70 / 8.77 | 91% | 72% |  |
| Dragonfly 2.0.2 | SET, pipeline 1 | 1.01M | 1.01M-1.01M | 1.17 / 1.83 / 3.28 | 100% | 83% | nic |
| Redis 8.10.3, io-threads 24 | SET, pipeline 1 | 558K | 558K-574K | 2.14 / 3.25 / 4.61 | 56% | 60% |  |
| Valkey 9.1.3, io-threads 24 | SET, pipeline 1 | 556K | 531K-571K | 2.13 / 3.34 / 4.54 | 65% | 52% |  |
| KiviDB 1.3.0, --threads 32 | SET, pipeline 16 | 1.45M | 1.43M-1.46M | 1.21 / 8.70 / 9.21 | 47% | 29% | nic |
| KiviDB 1.3.0, default workers (30) | SET, pipeline 16 | 1.43M | 1.43M-1.43M | 1.21 / 8.64 / 9.02 | 48% | 29% | nic |
| KiviDB 1.2.2, --threads 32 | SET, pipeline 16 | 1.44M | 1.43M-1.44M | 1.22 / 8.64 / 9.02 | 49% | 28% | nic |
| Garnet 2.2.5 | SET, pipeline 16 | 1.45M | 1.43M-1.46M | 1.06 / 8.77 / 9.15 | 45% | 25% | nic |
| Dragonfly 2.0.2 | SET, pipeline 16 | 1.45M | 1.45M-1.46M | 1.71 / 8.26 / 8.64 | 68% | 26% | nic |
| Redis Cluster 8.10.3 (32 shards) | SET, pipeline 16 | 1.40M | 1.40M-1.40M | 16.32 / 194.56 / 520.19 | 84% | 87% | nic |
| Redis 8.10.3, io-threads 24 | SET, pipeline 16 | 934K | 932K-938K | 5.28 / 6.30 / 8.51 | 72% | 24% | nic |
| Valkey 9.1.3, io-threads 24 | SET, pipeline 16 | 849K | 810K-857K | 6.69 / 8.00 / 9.98 | 76% | 18% | net |


#### MGET and MSET of 10 keys, 100 B, pipeline 1 (commands/s; keys/s is ten times that)

| Engine | MGET10 | p50 / p99 / p99.9 ms | MSET10 | p50 / p99 / p99.9 ms | Client CPU (MGET / MSET) | Limit (MGET / MSET) |
|---|---:|---:|---:|---:|---:|---|
| KiviDB 1.3.0, --threads 32 | 1.11M | 1.05 / 1.74 / 4.05 | 591K | 2.01 / 3.29 / 5.89 | 91% / 65% | client / - |
| KiviDB 1.3.0, default workers (30) | 1.07M | 1.09 / 1.80 / 3.95 | 583K | 2.05 / 3.09 / 5.54 | 90% / 64% | client / - |
| KiviDB 1.2.2, --threads 32 | 988K | 1.19 / 1.92 / 4.38 | 569K | 2.10 / 3.41 / 5.89 | 87% / 64% | - / - |
| Garnet 2.2.5 | 762K | 1.25 / 5.63 / 9.54 | 711K | 1.28 / 5.70 / 8.64 | 77% / 76% | - / - |
| Dragonfly 2.0.2 | 571K | 2.05 / 3.55 / 9.92 | 543K | 2.14 / 4.22 / 6.66 | 64% / 63% | - / - |
| Redis 8.10.3, io-threads 24 | 131K | 9.21 / 12.03 / 18.43 | 144K | 8.32 / 11.13 / 16.64 | 20% / 22% | - / - |
| Valkey 9.1.3, io-threads 24 | 146K | 8.26 / 9.34 / 9.73 | 94K | 12.93 / 15.49 / 17.66 | 22% / 14% | - / - |

#### GET throughput by pipeline depth, 100 B, 300 connections

| Engine | depth 1 | depth 4 | depth 16 | depth 64 |
|---|---:|---:|---:|---:|
| KiviDB 1.3.0, --threads 32 | 453K | 1.78M (net) | 6.10M (net) | 16.32M (client+nic) |
| KiviDB 1.3.0, default workers (30) | 454K | 1.78M (net) | 6.09M (net) | 15.89M (client+nic) |
| KiviDB 1.2.2, --threads 32 | 453K | 1.77M (net) | 6.05M (net) | 16.01M (client+nic) |
| Garnet 2.2.5 | 459K | 1.80M (net) | 6.04M (net) | 17.49M (client+nic) |
| Dragonfly 2.0.2 | 436K | 1.59M (net) | 4.62M | 7.71M |
| Redis Cluster 8.10.3 (32 shards) | 1.15M (client) | 2.39M (client) | 5.58M (client) | 8.57M (client) |
| Redis 8.10.3, io-threads 24 | 380K | 979K | 1.27M | 1.22M |
| Valkey 9.1.3, io-threads 24 | 433K | 947K (net) | 1.20M (net) | 1.52M |


#### Server CPU per request, GET 100 B, 300 connections (µs, total (user / kernel))

| Engine | depth 1 | depth 4 | depth 16 | depth 64 |
|---|---:|---:|---:|---:|
| KiviDB 1.3.0, --threads 32 | 39.16 (7.92 / 31.13) | 10.64 (2.80 / 7.83) | 3.68 (1.53 / 2.15) | 1.94 (1.15 / 0.79) |
| KiviDB 1.3.0, default workers (30) | 38.12 (7.81 / 30.30) | 10.49 (2.77 / 7.71) | 3.62 (1.50 / 2.12) | 1.89 (1.14 / 0.76) |
| KiviDB 1.2.2, --threads 32 | 38.89 (7.61 / 31.28) | 10.69 (2.75 / 7.95) | 3.75 (1.52 / 2.22) | 1.99 (1.15 / 0.85) |
| Garnet 2.2.5 | 47.05 (14.18 / 32.90) | 12.50 (4.23 / 8.35) | 3.78 (1.44 / 2.34) | 1.80 (0.87 / 0.94) |
| Dragonfly 2.0.2 | 48.92 (15.18 / 33.66) | 16.30 (7.52 / 8.88) | 6.45 (3.90 / 2.55) | 4.11 (2.89 / 1.23) |
| Redis Cluster 8.10.3 (32 shards) | 24.32 (4.87 / 19.42) | 11.52 (2.80 / 8.72) | 4.52 (1.55 / 2.97) | 2.76 (1.26 / 1.51) |
| Redis 8.10.3, io-threads 24 | 32.32 (5.09 / 27.27) | 8.72 (2.09 / 6.63) | 16.18 (6.41 / 9.73) | 19.45 (8.86 / 10.55) |
| Valkey 9.1.3, io-threads 24 | 34.26 (16.91 / 17.42) | 17.39 (12.60 / 4.80) | 18.44 (16.55 / 1.89) | 2.70 (2.06 / 0.65) |


![GET throughput by pipeline depth](release-checks/core/charts/pipeline-depth.png)

#### Server CPU per request, 100 B (µs, total (user / kernel))

| Engine | GET p1 | GET p16 | SET p1 | SET p16 |
|---|---:|---:|---:|---:|
| KiviDB 1.3.0, --threads 32 | 20.92 (4.30 / 16.61) | 3.68 (1.53 / 2.15) | 21.32 (4.61 / 16.73) | 4.19 (1.74 / 2.45) |
| KiviDB 1.3.0, default workers (30) | 20.31 (4.13 / 16.18) | 3.62 (1.50 / 2.12) | 20.72 (4.45 / 16.27) | 4.10 (1.69 / 2.41) |
| KiviDB 1.2.2, --threads 32 | 22.04 (4.04 / 18.03) | 3.75 (1.52 / 2.22) | 22.61 (4.40 / 18.19) | 4.28 (1.72 / 2.58) |
| Garnet 2.2.5 | 29.60 (7.07 / 22.53) | 3.78 (1.44 / 2.34) | 30.48 (7.33 / 23.13) | 4.03 (1.47 / 2.57) |
| Dragonfly 2.0.2 | 24.25 (7.31 / 16.95) | 6.45 (3.90 / 2.55) | 24.44 (7.73 / 16.78) | 7.01 (4.32 / 2.70) |
| Redis Cluster 8.10.3 (32 shards) | - | 4.52 (1.55 / 2.97) | - | - |
| Redis 8.10.3, io-threads 24 | 24.36 (4.36 / 19.96) | 16.18 (6.41 / 9.73) | 23.80 (4.15 / 19.70) | 18.33 (7.60 / 10.70) |
| Valkey 9.1.3, io-threads 24 | 21.32 (7.42 / 13.87) | 18.44 (16.55 / 1.89) | 23.41 (9.45 / 13.95) | 24.25 (22.29 / 2.05) |

## 2. Data types: lists, hashes, sets, sorted sets, counters

Eleven commands on five data types, 100 B and 2 KB values, pipeline 1 and 16, on Azure arm64: one Standard_D32ps_v5 server (32 vCPU, `--threads 32`) and two Standard_D16ps_v5 load generators (memtier_benchmark 2.5.2, 512 connections at pipeline 1, 2,048 requests in flight at pipeline 16), swedencentral. Median of 9 runs (3 alternating rounds of 3) for KiviDB 1.3.0 and 1.2.2, of 3 for the others; the spread is (max-min)/median. The lists and sorted sets were measured again on the final 1.3.0 build (`cb78c223`) with 1.2.2 on the same machines (2026-12-15); the other rows are from the first session on build `957b0f11` (2026-12-14), which does not differ in the code those rows use, and eight control rows measured in both sessions agree within the spreads (-4.7% to +5.2%). Redis 8.10.3 (io-threads 8), Valkey 9.1.3 (io-threads 6) and Dragonfly 2.0.2 are the first session's. Full tables with p50, p99 and p99.9, Redis Cluster, kvrocks, charts and raw data: [datatypes](release-checks/datatypes/README.md).

- **100 B, pipeline 16:** KiviDB 1.3.0 runs LPUSH 5.75M, LPOP 6.57M, HSET 6.63M, HGET 6.96M, SADD 6.18M, SISMEMBER 7.01M, ZADD 4.09M and INCR 8.42M ops/s with p99 of 0.48-0.86 ms: 2.0-22x Redis and 1.8-20x Valkey on every command, and ahead of Dragonfly by 1.3-1.7x on eight commands; level on HGETALL, LRANGE_100 and ZRANGE, which the network caps at 1.8M and 205k.
- **2 KB, pipeline 16:** the network decides; KiviDB is within 5% of Dragonfly on every command and 1.0-14x Redis and Valkey. LPUSH 1.78M (Dragonfly 1.74M, 1.2.2 1.81M); ZADD 1.71M.
- **Pipeline 1:** p50 0.32-0.38 ms and 1.30-1.64M ops/s on every 100 B command except LRANGE_100 (273k); the load generators are 80-92% busy, so these rows are lower bounds.
- **1.3.0 against 1.2.2:** 39 of 42 rows are within the spread, 3 are ahead (INCR pipeline 1 +13%, SADD 100 B pipeline 16 +18%, HSET 2 KB pipeline 1 +21%), none is behind. ZADD at 2 KB, pipeline 16 is level: 1.3.0 is 1.71M, level with the first session's 1.79M, and 1.2.2's runs in this session range 0.72-1.39M (SADD at 2 KB, pipeline 16 has the same wide range for 1.2.2, 782k with a spread of 195%). The lowest row against 1.2.2 is 100 B pipeline-16 LPUSH: 5.75M against 6.18M (-7%, in each round, inside the 7% and 16% spreads).

### Throughput, 1.3.0 against 1.2.2, Redis, Valkey and Dragonfly

#### 100 B values, pipeline 16 (ops/s, spread)

| command | KiviDB 1.3.0 | KiviDB 1.2.2 | Redis 8.10.3 | Valkey 9.1.3 | Dragonfly 2.0.2 |
|---|---:|---:|---:|---:|---:|
| LPUSH | 5.75M (7.1%) | 6.18M (15.7%) | 623k (5.4%) | 613k (3.9%) | 3.88M (2.6%) |
| LPOP | 6.57M (9.1%) | 5.85M (22.8%) | 552k (5.2%) | 588k (2.1%) | 3.95M (5.6%) |
| LRANGE_100 | 205k (16.8%) | 210k (9.9%) | 101k (3.0%) | 114k (1.4%) | 205k (3.6%) |
| HSET | 6.63M (9.3%) | 6.34M (7.0%) | 876k (3.3%) | 829k (1.2%) | 4.26M (7.6%) |
| HGET | 6.96M (6.1%) | 7.07M (8.9%) | 967k (2.6%) | 1.00M (4.5%) | 4.18M (3.2%) |
| HGETALL | 1.78M (8.0%) | 1.78M (13.8%) | 482k (4.3%) | 331k (2.2%) | 1.81M (3.0%) |
| SADD | 6.18M (11.2%) | 5.25M (15.3%) | 538k (23.9%) | 734k (49.9%) | 3.87M (24.5%) |
| SISMEMBER | 7.01M (7.3%) | 6.90M (8.6%) | 928k (8.3%) | 1.00M (0.7%) | 4.44M (3.4%) |
| ZADD | 4.09M (13.4%) | 3.75M (26.1%) | 185k (11.6%) | 207k (17.2%) | 3.08M (7.8%) |
| ZRANGE | 1.76M (13.5%) | 1.73M (9.4%) | 428k (11.5%) | 500k (6.8%) | 1.76M (1.9%) |
| INCR | 8.42M (6.0%) | 8.04M (6.6%) | 1.70M (5.5%) | 1.62M (4.9%) | 5.14M (8.9%) |

#### 100 B values, pipeline 1 (ops/s, spread)

| command | KiviDB 1.3.0 | KiviDB 1.2.2 | Redis 8.10.3 | Valkey 9.1.3 | Dragonfly 2.0.2 |
|---|---:|---:|---:|---:|---:|
| LPUSH | 1.50M (4.4%) | 1.44M (10.5%) | 378k (4.4%) | 382k (6.2%) | 1.08M (1.5%) |
| LPOP | 1.54M (8.8%) | 1.43M (8.8%) | 354k (5.0%) | 384k (9.8%) | 1.08M (6.3%) |
| LRANGE_100 | 273k (45.2%) | 259k (39.9%) | 120k (5.4%) | 155k (10.1%) | 246k (8.5%) |
| HSET | 1.53M (8.0%) | 1.42M (7.8%) | 538k (1.1%) | 365k (0.6%) | 1.11M (4.9%) |
| HGET | 1.54M (9.1%) | 1.46M (6.1%) | 565k (7.5%) | 370k (3.3%) | 1.14M (5.6%) |
| HGETALL | 1.38M (25.9%) | 1.37M (17.4%) | 372k (2.6%) | 238k (5.1%) | 946k (14.2%) |
| SADD | 1.45M (7.1%) | 1.35M (7.6%) | 395k (14.4%) | 366k (6.2%) | 1.14M (3.4%) |
| SISMEMBER | 1.55M (9.7%) | 1.46M (3.5%) | 591k (2.6%) | 367k (2.5%) | 1.19M (3.8%) |
| ZADD | 1.30M (10.2%) | 1.25M (11.6%) | 180k (17.7%) | 217k (14.3%) | 1.04M (3.5%) |
| ZRANGE | 1.36M (14.2%) | 1.33M (10.1%) | 306k (6.5%) | 338k (7.7%) | 884k (9.3%) |
| INCR | 1.64M (6.8%) | 1.45M (9.0%) | 615k (4.8%) | 404k (2.3%) | 1.15M (4.7%) |

#### 2 KB values, pipeline 16 (ops/s, spread)

| command | KiviDB 1.3.0 | KiviDB 1.2.2 | Redis 8.10.3 | Valkey 9.1.3 | Dragonfly 2.0.2 |
|---|---:|---:|---:|---:|---:|
| LPUSH | 1.78M (5.2%) | 1.81M (9.4%) | 355k (6.1%) | 351k (10.6%) | 1.74M (10.8%) |
| LPOP | 1.10M (50.3%) | 1.09M (32.8%) | 371k (6.6%) | 371k (3.1%) | 1.11M (9.2%) |
| LRANGE_100 | 12k (50.7%) | 13k (33.5%) | 11k (11.9%) | 10k (2.9%) | 12k (14.2%) |
| HSET | 1.60M (13.6%) | 1.61M (16.9%) | 534k (10.0%) | 489k (3.9%) | 1.64M (2.5%) |
| HGET | 999k (14.9%) | 995k (23.1%) | 482k (13.9%) | 572k (2.2%) | 996k (11.4%) |
| HGETALL | 109k (26.6%) | 110k (19.8%) | 105k (2.1%) | 99k (3.0%) | 112k (7.6%) |
| SADD | 1.74M (15.9%) | 782k (194.6%) | 216k (11.7%) | 240k (51.3%) | 1.78M (1.5%) |
| SISMEMBER | 1.58M (6.5%) | 1.59M (4.9%) | 447k (2.6%) | 451k (7.3%) | 1.59M (3.8%) |
| ZADD | 1.71M (11.6%) | 804k (83.9%) | 129k (3.6%) | 126k (19.0%) | 1.71M (18.9%) |
| ZRANGE | 110k (20.5%) | 109k (12.7%) | 103k (2.8%) | 103k (4.5%) | 105k (4.2%) |

#### 2 KB values, pipeline 1 (ops/s, spread)

| command | KiviDB 1.3.0 | KiviDB 1.2.2 | Redis 8.10.3 | Valkey 9.1.3 | Dragonfly 2.0.2 |
|---|---:|---:|---:|---:|---:|
| LPUSH | 1.17M (24.4%) | 1.19M (20.3%) | 234k (29.8%) | 269k (11.7%) | 853k (4.8%) |
| LPOP | 1.32M (26.1%) | 1.28M (31.9%) | 273k (13.1%) | 289k (3.9%) | 787k (1.0%) |
| LRANGE_100 | 11k (14.3%) | 11k (21.1%) | 11k (2.3%) | 11k (1.3%) | 11k (3.8%) |
| HSET | 1.26M (7.3%) | 1.04M (10.7%) | 361k (3.9%) | 298k (6.4%) | 888k (2.2%) |
| HGET | 1.05M (16.4%) | 1.05M (14.9%) | 361k (3.6%) | 361k (5.8%) | 941k (11.4%) |
| HGETALL | 126k (22.7%) | 105k (13.9%) | 110k (1.4%) | 101k (27.9%) | 115k (11.3%) |
| SADD | 1.12M (81.4%) | 1.05M (24.3%) | 177k (9.1%) | 170k (7.3%) | 870k (11.0%) |
| SISMEMBER | 1.29M (14.0%) | 1.16M (6.0%) | 311k (7.8%) | 290k (1.8%) | 935k (3.4%) |
| ZADD | 934k (69.4%) | 962k (15.6%) | 107k (14.2%) | 116k (13.5%) | 816k (12.9%) |
| ZRANGE | 119k (16.8%) | 114k (20.6%) | 104k (9.2%) | 112k (24.5%) | 118k (4.6%) |

### Memory after loading 100k keys of 10 members (MiB, RSS minus the empty server)

| | hashes 100 B | sets 100 B | zsets 100 B | lists 100 B | hashes 2 KB | sets 2 KB | zsets 2 KB | lists 2 KB |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| raw values | 95 | 95 | 95 | 95 | 1953 | 1953 | 1953 | 1953 |
| KiviDB 1.3.0 | 169 | 171 | 193 | 110 | 2080 | 2082 | 2105 | 1984 |
| KiviDB 1.2.2 | 252 | 174 | 217 | 151 | 2113 | 2035 | 2069 | 2012 |
| Redis 8.10.3 | 142 | 146 | 250 | 128 | 2514 | 2500 | 2555 | 2335 |
| Valkey 9.1.3 | 140 | 138 | 243 | 127 | 2492 | 2481 | 2539 | 2325 |
| Dragonfly 2.0.2 | 142 | 129 | 160 | 126 | 2593 | 2582 | 2615 | 2531 |

Hashes take 33% less than 1.2.2 at 100 B, sorted sets 11% less (193 against 217; Redis 250, Dragonfly 160) and lists 27% less (110 against 151). With 2 KB values the sorted set takes 2105 MiB against 2069 in 1.2.2, which is 2% more, and 2555 in Redis; hashes, sets and lists take 15-22% less than Redis, Valkey and Dragonfly.

### Memory by type (release gate)

From the gate suites of [section 7](#7-the-release-gate), one headline row per suite as the gate records it (1.2.2, 1.3.0 and Redis 8.10.2 in the same session; commit `d013eed5`).

| suite | machine | row | 1.2.2 | 1.3.0 | Redis 8.10.2 |
|---|---|---|---:|---:|---:|
| 17-set-memory | D4s_v5 | ints/bytes_per_member_100 (B) | 47.4 | 3.51 | 2.81 |
| 19-hash-memory | D8s_v5 | plain/bytes_per_field_1000 (B) | 167 | 66 | 69.8 |
| 21-list-memory | D4s_v5 | queue/sawtooth_low_1000000_bytes_per_element (B) | 192 | 9.09 | 5.06 |
| 31-zset-memory | D8s_v5 | int/bytes_per_member_128 (B) | 132 | 19 | 20.4 |
| 52-small-lists-memory | D4s_v5 | timeline/rss_per_element (B) | 96.6 | 16.7 | 14.3 |
| 05-stream-memory | D4s_v5 | shapes/shared5_bytes_per_entry (B) | 478 | 14.9 | 26.2 |

## 3. Profiling: where the CPU goes

### Instructions per command (callgrind, whole server path)

From suite 60 of the release gate (`Standard_D4s_v5`, 124 rows, the shipped binary, counts repeat to within 0.1% between runs). Gate: 1% over the recorded value.

| row | 1.2.2 | 1.3.0 |
|---|---:|---:|
| `stream/ir_SET_100_REPLICA` (instructions) | 8,322 | 5,070 |

The ten search rows of the suite, on `957b0f11` (four filter rows read above the recorded value on `d013eed5` and pass on `957b0f11`):

| row | recorded | 957b0f11 | limit |
|---|---:|---:|---:|
| `search/ir_search_tag_ttl1` | 4,517,048 | 4,440,424 | 4,562,218 |
| `search/ir_search_filter_knn_ttl1` | 4,712,555 | 4,653,121 | 4,759,681 |
| `search/ir_aggregate_filter_knn_ttl0` | 6,239,214 | 6,273,027 | 6,301,606 |
| `search/ir_aggregate_filter_knn_ttl1` | 10,842,915 | 10,872,635 | 10,951,344 |
| `search/ir_aggregate_knn_ttl0` | 18,226,077 | 18,252,986 | 18,408,338 |
| `search/ir_aggregate_knn_ttl1` | 21,699,569 | 21,742,422 | 21,916,565 |
| `search/ir_search_filter_knn_ttl0` | 354,857 | 298,221 | 358,406 |
| `search/ir_search_knn_ttl0` | 561,935 | 505,661 | 567,554 |
| `search/ir_search_knn_ttl1` | 566,432 | 506,750 | 572,096 |
| `search/ir_search_tag_ttl0` | 182,344 | 104,086 | 184,167 |

### Server CPU per request, split by where it goes

From [profiling](release-checks/profiling/README.md), commit `957b0f11` (the release binary, profiled as it is) against the 1.2.2 release binary and Redis 8.10.3. Median of 3 rounds, `Standard_D16ps_v5` server (16 vCPU arm64) and a `Standard_D16ps_v5` load generator, 1M keys of 100 B, `perf record -F 499`. KiviDB rows with `--threads 16` use every core; Redis runs with io-threads 8. At pipeline 1 the load generator is 98-99% busy, so read CPU per request there, not ops/s. The machines differ from the 1.2.0 run (x64), so the microseconds are not comparable with the 1.2.0 report.

µs of server CPU per request, all threads, user / kernel in brackets:

| Engine | GET p1 | GET p16 | SET p1 | SET p16 |
|---|---:|---:|---:|---:|
| KiviDB 1.3.0, `--threads 16` | 18.57 (3.92 / 14.67) | 2.89 (1.30 / 1.56) | 18.99 (4.40 / 14.70) | 3.32 (1.55 / 1.77) |
| KiviDB 1.3.0, default workers (14) | 16.76 (3.43 / 13.33) | 2.71 (1.26 / 1.47) | 17.53 (3.86 / 13.65) | 3.13 (1.50 / 1.63) |
| KiviDB 1.2.2, `--threads 16` | 19.87 (3.65 / 16.22) | 3.00 (1.30 / 1.69) | 19.92 (3.84 / 16.03) | 3.52 (1.55 / 1.95) |
| KiviDB 1.2.2, default workers (14) | 17.53 (3.15 / 14.38) | 2.87 (1.25 / 1.62) | 17.97 (3.43 / 14.53) | 3.29 (1.50 / 1.76) |
| Redis 8.10.3, io-threads 8 | 15.13 (3.49 / 11.64) | 3.10 (1.48 / 1.62) | 14.44 (3.31 / 11.08) | 2.73 (1.55 / 1.17) |

1.3.0 uses 2-7% less server CPU per request than 1.2.2 at pipeline 1 and 4-6% less at pipeline 16; the ranges of the three rounds do not overlap on any of the 8 workloads.

**KiviDB 1.3.0, `--threads 16`**

| Where | GET p1 | GET p16 | SET p1 | SET p16 |
|---|---:|---:|---:|---:|
| kernel: network I/O (syscalls, io_uring, TCP, softirq) | 14.08 | 1.50 | 14.17 | 1.61 |
| kernel: thread sleep/wake (futex, scheduler) | 0.55 | 0.08 | 0.56 | 0.15 |
| memory allocation | 0.06 | 0.03 | 0.06 | 0.03 |
| locks and atomics | 0.16 | 0.13 | 0.02 | 0.02 |
| parsing requests | 0.08 | 0.06 | 0.10 | 0.08 |
| building replies | 0.05 | 0.03 | 0.01 | 0.01 |
| command execution (lookup, read/write the value) | 1.27 | 0.74 | 1.86 | 1.13 |
| event loop and connection handling (user space) | 2.28 | 0.32 | 2.25 | 0.29 |
| **total** | 18.57 | 2.89 | 18.99 | 3.32 |

**KiviDB 1.2.2, `--threads 16`**

| Where | GET p1 | GET p16 | SET p1 | SET p16 |
|---|---:|---:|---:|---:|
| kernel: network I/O (syscalls, io_uring, TCP, softirq) | 15.43 | 1.58 | 15.37 | 1.71 |
| kernel: thread sleep/wake (futex, scheduler) | 0.55 | 0.09 | 0.52 | 0.18 |
| memory allocation | 0.05 | 0.03 | 0.05 | 0.03 |
| locks and atomics | 0.17 | 0.13 | 0.04 | 0.03 |
| parsing requests | 0.12 | 0.06 | 0.12 | 0.08 |
| building replies | 0.04 | 0.02 | 0.01 | 0.01 |
| command execution (lookup, read/write the value) | 1.34 | 0.79 | 1.88 | 1.20 |
| event loop and connection handling (user space) | 2.17 | 0.30 | 1.95 | 0.28 |
| **total** | 19.87 | 3.00 | 19.92 | 3.52 |

**Redis 8.10.3, io-threads 8**

| Where | GET p1 | GET p16 | SET p1 | SET p16 |
|---|---:|---:|---:|---:|
| kernel: network I/O (syscalls, epoll, TCP, softirq) | 10.43 | 1.31 | 9.84 | 1.02 |
| kernel: thread sleep/wake (futex, scheduler) | 1.08 | 0.23 | 1.12 | 0.09 |
| memory allocation | 0.11 | 0.09 | 0.16 | 0.14 |
| locks and atomics | 0.04 | 0.02 | 0.03 | 0.01 |
| parsing requests | 0.16 | 0.11 | 0.20 | 0.15 |
| building replies | 0.09 | 0.06 | 0.01 | 0.01 |
| command execution (lookup, read/write the value) | 0.70 | 0.47 | 1.14 | 0.87 |
| event loop and connection handling (user space) | 2.47 | 0.78 | 1.91 | 0.41 |
| **total** | 15.13 | 3.10 | 14.44 | 2.73 |

At pipeline 1 about three quarters of KiviDB's CPU is kernel network I/O; at pipeline 16 it is half, with command execution a quarter to a third. Flamegraphs of each workload are in [profiling/flamegraphs](release-checks/profiling/flamegraphs).

Instructions per command on the same machine type (callgrind, one worker thread, whole server path, aarch64, release binaries, mean of two passes):

| Workload | KiviDB 1.2.2 | KiviDB 1.3.0 | 1.3.0 vs 1.2.2 | Redis 8.10.3 | 1.3.0 vs Redis |
|---|---:|---:|---:|---:|---:|
| GET-100 | 3,180 | 3,156 | -0.8% | 4,150 | -24% |
| SET-100 | 3,852 | 3,812 | -1.0% | 5,510 | -31% |
| GET-1K | 3,768 | 3,658 | -2.9% | 4,279 | -15% |
| SET-1K | 3,994 | 3,960 | -0.8% | 5,666 | -30% |
| MIX-100 | 7,050 | 6,982 | -1.0% | 9,717 | -28% |
| INCR | 4,409 | 4,380 | -0.6% | 4,550 | -4% |
| DEL | 4,296 | 4,241 | -1.3% | 4,546 | -7% |
| GET-100-TTL | 3,236 | 3,225 | -0.3% | 4,184 | -23% |

### Run again on `cb78c223` (2026-12-15)

The profiling run on the final build, same machines and harness, with 1.2.2 and Redis 8.10.3 in the same session (three rounds; instructions per command in two passes). Directory: [results-cb78c223](release-checks/profiling/results-cb78c223/). Instructions per command, aarch64, release binaries:

| workload | 1.3.0 `957b0f11` (recorded) | 1.3.0 `cb78c223` | difference | 1.2.2 (same session) | 1.2.2 (recorded) | Redis 8.10.3 (same session) |
|---|---:|---:|---:|---:|---:|---:|
| GET-100 | 3,156 | 3,140 | -0.5% | 3,168 | 3,180 | 4,156 |
| SET-100 | 3,812 | 3,780 | -0.9% | 3,862 | 3,852 | 5,511 |
| GET-1K | 3,658 | 3,710 | +1.4% | 3,678 | 3,768 | 4,287 |
| SET-1K | 3,960 | 3,962 | +0.1% | 4,002 | 3,994 | 5,664 |
| MIX-100 | 6,982 | 6,950 | -0.5% | 7,041 | 7,050 | 9,720 |
| INCR | 4,380 | 4,389 | +0.2% | 4,413 | 4,409 | 4,555 |
| DEL | 4,241 | 4,210 | -0.7% | 4,278 | 4,296 | 4,540 |
| GET-100-TTL | 3,225 | 3,216 | -0.3% | 3,240 | 3,236 | 4,189 |
The eight rows are within 0.1-1.4% of the recorded 1.3.0 counts; 1.3.0 is below 1.2.2 on seven rows and above it on `GET-1K` (3,710 against 3,678).

Server CPU per request (µs, median of 3 rounds), `cb78c223` next to the recorded 1.3.0 value (`957b0f11`) and the 1.2.2 binary of the same session:

| Engine | GET p1 | GET p16 | SET p1 | SET p16 |
|---|---:|---:|---:|---:|
| KiviDB 1.3.0, `--threads 16`, `cb78c223` | 19.50 | 2.88 | 19.40 | 3.33 |
| KiviDB 1.3.0, `--threads 16`, recorded (`957b0f11`) | 18.57 | 2.89 | 18.99 | 3.32 |
| KiviDB 1.2.2, `--threads 16`, same session as `cb78c223` | 20.02 | 3.02 | 20.61 | 3.52 |
| KiviDB 1.3.0, default workers (14), `cb78c223` | 17.98 | 2.73 | 17.68 | 3.15 |
| KiviDB 1.3.0, default workers (14), recorded (`957b0f11`) | 16.76 | 2.71 | 17.53 | 3.13 |
| KiviDB 1.2.2, default workers (14), same session as `cb78c223` | 18.85 | 2.86 | 18.36 | 3.32 |

- At pipeline 16 and for `SET`, `cb78c223` uses 4.5-5.8% less CPU per request than 1.2.2 of the same session (the exception is `SET` at pipeline 1 with the default workers, -3.7%, within the spread), and it is within -0.5% to +2.2% of the recorded 1.3.0 values.
- `GET` without pipelining with `--threads 16`: 19.50 µs (19.45-20.14) against 18.57 recorded (+5.0%); the 1.2.2 control of the session reads 20.02 against 19.87 recorded (+0.7%). The server makes 0.95 system calls per request against 0.55 for 1.2.2 in that session (recorded 1.3.0: 0.65). With the default workers: 17.98 against 16.76 recorded (+7.3%), the 1.2.2 control 18.85 against 17.53 (+7.6%), at 0.69 system calls per request against 0.48 for 1.2.2.
- A follow-up on the published binaries of 1.2.2, `957b0f11` and `cb78c223` (`--threads 16`, 2 rounds per build, [syscalls.md](release-checks/profiling/results-cb78c223/syscalls.md)) reads, in system calls per request, 5.825 / 5.665 / 5.666 at 1 connection, 2.844 / 2.883 / 2.850 at 64 connections and 0.108 / 0.115 / 0.117 at pipeline 16 with 128 connections. At 512 connections with the load generator fully busy (99.7-99.9%) it reads 0.667 / 0.867 / 0.985, at 811K / 824K / 771K requests per second. `957b0f11` and `cb78c223` read within 1.2% of each other at 1 and 64 connections and at pipeline 16.
- The Redis control reads 5.20 µs for `GET` at pipeline 16 against 3.10 recorded, at the same 1.49M ops/s; its other rows read 6-8% above the recorded values.

## 4. Memory

From [memory](release-checks/memory/README.md), commit `d013eed5` against the 1.2.2 release binary, 2026-12-11. Both builds ran in the same session on the same VM pair, alternating, 3 rounds of everything (4 rounds of snapshot and 100 B growth), the 30M-key snapshot load 3 times in every reader/writer combination. Both builds start 30 worker threads. Every table with per-round values is in [results/tables.md](release-checks/memory/results/tables.md).

### Headlines

| | 1.3.0 | 1.2.2 |
|---|---:|---:|
| warefeats 1M x 100 B, 1st million RSS B/key, ASCII / random values | 157.6 / 157.6 | 149.0 / 148.9 |
| growth to 50M keys, RSS B/key, 100 B / 1 KB (random) | 140.4 / 1070.3 | 140.7 / 1071.6 |
| `BGSAVE` of 30M x 1 KB at 100k SET/s: memory added / worst write | 1.51 GiB / 335 ms | 1.53 GiB / 308 ms |
| `BGREWRITEAOF`: memory added / worst write | 1.10 GiB / 357 ms | 1.12 GiB / 338 ms |
| #284: keys evicted during a `BGSAVE` at `maxmemory` (3 rounds) | 0 | 0 |
| load of a 30M x 1 KB snapshot (its own dump): time / peak RSS | 85.6 s / 37.98 GiB | 90.5 s / 37.05 GiB |

### Bytes per key as the dataset grows (random values), RSS B/key, median of the rounds

| values | keys | 1.3.0 | 1.2.2 |
|---|---|---:|---:|
| 100 B | 1M | 160.6 | 153.5 |
| 100 B | 5M | 145.4 | 146.3 |
| 100 B | 10M | 144.3 | 144.9 |
| 100 B | 25M | 140.6 | 141.0 |
| 100 B | 50M | 140.4 | 140.7 |
| 1024 B | 1M | 1090.1 | 1085.1 |
| 1024 B | 5M | 1075.1 | 1077.5 |
| 1024 B | 10M | 1074.1 | 1076.0 |
| 1024 B | 25M | 1070.5 | 1072.0 |
| 1024 B | 50M | 1070.3 | 1071.6 |

`used_memory` is the same on both builds at 1M keys (146.9 B/key), so the 1M-key RSS difference is memory the allocator holds, 7.1 B/key at 1M keys. The second million of the warefeats cell (loaded on the same engine) is 140.7 B/key on 1.3.0 against 147.2 on 1.2.2. Loading 50M keys takes 19.5 s on 1.3.0 against 20.4 s on 1.2.2 (100 B) and 34.4 s against 36.5 s (1 KB).

### Snapshots under a steady 100k SET/s (30M keys x 1 KB, random values)

| metric | 1.3.0 | 1.2.2 |
|---|---:|---:|
| `BGSAVE` memory added (GiB) | 1.51 | 1.53 |
| `BGSAVE` duration (s) | 34.2 | 34.5 |
| `BGSAVE` worst write (ms) | 335 | 308 |
| `BGSAVE` write p99.9 (ms) | 2.46 | 2.46 |
| `BGREWRITEAOF` memory added (GiB) | 1.10 | 1.12 |
| `BGREWRITEAOF` duration (s) | 37.1 | 37.6 |
| `BGREWRITEAOF` worst write (ms) | 357 | 338 |

`BGSAVE` does not call `fork` in either build: it creates 24 writer threads, spread over 345 and 348 ms on 1.3.0 and 318 and 322 ms on 1.2.2 (strace, 30M x 1 KB, no client traffic).

### maxmemory + BGSAVE (issue #284): 10M keys x 1 KB, maxmemory = used + 10%, allkeys-lru, `BGSAVE` under 100k same-size overwrites/s

0 keys evicted during a `BGSAVE`, in all 6 runs (3 per build).

### Active defrag after deleting a random half: 5M keys x 100 B, probe load 80k GET/s + 20k SET/s

| metric | 1.3.0 | 1.2.2 |
|---|---:|---:|
| RSS final (MB) | 384 | 389 |
| RSS returned (MB) | 343 | 335 |
| give-back (s) | 12.3 | 18.6 |
| compaction (s) | 6 | 20 |
| slab final (MB) | 319 | 321 |
| GET p99 during compaction (ms) | 0.47 | 0.64 |
| SET p99 during compaction (ms) | 0.47 | 0.64 |

### Snapshot load: 30M keys x 1 KB, cold start, page cache dropped, median of 3

| dump written by | loaded by | load s | peak RSS during load GiB | RSS after load GiB | used_memory GiB | keys |
|---|---|---|---:|---:|---:|---:|
| 1.3.0 | 1.3.0 | 85.6 (85.1-87.0) | 37.98 | 34.28 | 30.08 | 30,000,000 |
| 1.2.2 | 1.3.0 | 85.2 (84.8-85.5) | 38.37 | 34.29 | 30.08 | 30,000,000 |
| 1.3.0 | 1.2.2 | 92.5 (91.8-92.5) | 37.06 | 34.29 | 30.07 | 30,000,000 |
| 1.2.2 | 1.2.2 | 90.5 (90.4-91.1) | 37.05 | 34.29 | 30.07 | 30,000,000 |

A dump written by either build loads on the other with 30,000,000 keys and the same `used_memory` (12 of 12 loads). Memory is measured for string keys only: this suite has no per-key figure for hashes, sets or sorted sets.

### Run again on `cb78c223` (2026-12-15)

The memory check on commit `cb78c223`, with the published 1.2.2 binary in the same session, on the same machine types and region as the run above (`Standard_E32ds_v5` server and `Standard_D32ls_v5` client, swedencentral, the CPUs read Xeon Platinum 8573C); 3 rounds alternating, the snapshot load 3 times in every reader/writer combination, both builds with 30 workers. Tables and raw files: [results-cb78c223](release-checks/memory/results-cb78c223/tables.md). The recorded run above stays as it is.

Rows where 1.3.0 is behind 1.2.2 of the same session (median of 3; the last column is recorded 1.3.0 / 1.2.2):

| row | 1.3.0 | 1.2.2 | change | spread | recorded |
|---|---:|---:|---:|---:|---|
| warefeats ASCII, 1st million RSS B/key | 157.7 | 148.9 | +5.9% | 0.3% | 157.6 / 149.0 |
| warefeats random, 1st million RSS B/key | 157.5 | 148.9 | +5.8% | 0.1% | 157.6 / 148.9 |
| growth 100 B, RSS B/key at 1M keys | 158.8 | 152.9 | +3.8% | 0.5% | 160.6 / 153.5 |
| `BGREWRITEAOF` worst write (ms) | 272 | 225 | +20.8% | 5.0% | 357 / 338 |
| active defrag, GET p99 during compaction (ms) | 0.29 | 0.24 | +18.1% | 12.5% | 0.47 / 0.64 |

Higher than 1.2.2 but inside the spread: `BGSAVE` worst write 250 ms (248-289) against 216 (205-232), +15.6%, spread 16.2% (recorded 335 / 308); SET p99 and p99.9 during compaction 0.19 and 0.25 ms against 0.14 and 0.17 (+30.8% and +41.1%, spreads 42% and 64%); peak RSS while loading a 30M x 1 KB dump 38.43 GiB against 37.05 (+3.7%; recorded 37.98 / 37.05).

| metric | 1.3.0 | 1.2.2 |
|---|---:|---:|
| `used_memory`, B/key at 1M keys of 100 B | 146.8-147.0 | 146.9 |
| growth 100 B, RSS B/key at 5M / 10M / 25M / 50M | 144.8 / 144.0 / 140.5 / 140.4 | 146.0 / 144.8 / 140.9 / 140.6 |
| growth 1 KB, RSS B/key at 1M / 50M | 1089.7 / 1070.3 | 1085.2 / 1071.6 |
| `BGSAVE` memory added (GiB) / duration (s) | 1.27 / 29.5 | 1.37 / 31.5 |
| `BGREWRITEAOF` memory added (GiB) / duration (s) | 0.98 / 32.6 | 1.03 / 34.1 |
| #284: keys evicted during a `BGSAVE` at `maxmemory` (3 rounds) | 0 | 0 |
| active defrag: RSS returned (MB) / give-back (s) / compaction (s) | 342 / 11.0 / 5 | 334 / 16.9 / 17 |
| load of a 30M x 1 KB snapshot (its own dump): time (s) / peak RSS (GiB) | 80.8 / 38.43 | 82.9 / 37.05 |

Each build's dump loads on each build with 30,000,000 keys and the same `used_memory` (12 of 12 loads). Not run: round 4 of the snapshot and 100 B growth rows, the `--threads 32` repeat, and the three re-measurements.

## 5. Vector search

From [vector](release-checks/vector/README.md), with [redis/vector-db-benchmark](https://github.com/redis/vector-db-benchmark), commit `957b0f11`, 2026-12-12. Server `Standard_D32ps_v5` (32 vCPU arm64), client `Standard_D16ps_v5`, both in swedencentral. q/s is the median of 3 passes. 1.3.0 ran with its default (30 workers) and with `--threads 32`; 1.2.2 with its default (30 workers). Redis and Dragonfly were not run; the release gate (section 7) compares the vector suites with Redis 8.10.2.

| dataset | ef | clients | 1.3.0 default q/s | 1.3.0 `--threads 32` | 1.2.2 | 1.3.0 default / 1.2.2 | recall (1.3.0 default, p1/p2/p3) | p99 ms (1.3.0 default / 1.2.2, median of 3) |
|---|---:|---:|---:|---:|---:|---:|---|---|
| h-and-m (filtered, 2048-d) | 128 | 100 | 4,499 | 4,595 | 4,388 | 1.025 | 0.9984/0.9985/0.9984 | 84.57 / 85.92 |
| h-and-m | 128 | 1 | 244 | 240 | 234 | 1.044 | 0.9984/0.9985/0.9984 | 17.30 / 18.05 |
| dbpedia-100K | 128 | 100 | 10,411 | 10,613 | 9,980 | 1.043 | 0.9856/0.9857/0.9850 | 13.40 / 13.92 |
| dbpedia-100K | 128 | 1 | 618 | 617 | 571 | 1.082 | 0.9856/0.9857/0.9850 | 2.23 / 2.43 |
| glove-25 | 64 | 100 | 53,638 | 55,193 | 37,684 | 1.423 | 0.9478/0.9479/0.9479 | 2.99 / 3.65 |
| glove-25 | 128 | 100 | 50,698 | 52,718 | 33,825 | 1.499 | 0.9647/0.9647/0.9647 | 2.88 / 3.90 |
| glove-25 | 256 | 100 | 38,332 | 40,878 | 23,117 | 1.658 | 0.9908/0.9908/0.9908 | 3.46 / 5.89 |
| glove-25 | 512 | 100 | 26,372 | 27,815 | 14,820 | 1.779 | 0.9983/0.9983/0.9983 | 5.12 / 9.32 |
| dbpedia-1M | 128 | 100 | 6,582 | 6,732 | 6,219 | 1.058 | 0.9613/0.9613/0.9600 | 20.88 / 21.82 |
| dbpedia-1M | 128 | 1 | 388 | 388 | 332 | 1.170 | 0.9613/0.9613/0.9600 | 3.34 / 3.97 |

Every row of the suite (ef 64 and 256 at 1 client, 16 clients, the three passes and the spread) is in the README and in `results/tables.md`.

Ingest (upload plus index wait), seconds:

| dataset | 1.3.0 default (p1/p2/p3) | 1.3.0 `--threads 32` | 1.2.2 | ratio | RSS B/vec 1.3.0 | RSS B/vec 1.2.2 | peak RSS GiB 1.3.0 / 1.2.2 | RSS 45 s after delete GiB 1.3.0 / 1.2.2 |
|---|---|---|---|---:|---|---|---|---|
| h-and-m | 10.9 / 11.5 / 11.0 | 10.9 / 11.0 / 10.8 | 15.4 / 15.4 / 15.5 | 0.711 | 20,264 / 20,238 / 20,244 | 22,099 | 2.00 / 2.19 | 0.10 / 1.28 |
| dbpedia-100K | 8.9 / 8.7 / 9.0 | 8.7 / 9.1 / 9.0 | 12.2 / 12.5 / 12.1 | 0.733 | 13,398 / 13,399 / 13,395 | 13,426 | 1.25 / 1.25 | 0.07 / 0.65 |
| glove-25 | 23.5 / 22.9 / 22.9 | 23.4 / 22.7 / 23.3 | 32.2 / 32.4 / 32.4 | 0.708 | 995 / 994 / 995 | 1,140 | 1.10 / 1.26 | 0.10 / 1.04 |
| dbpedia-1M | 163.8 / 163.1 / 163.7 | 163.5 / 164.4 / 163.8 | 231.8 / 232.2 / 232.7 | 0.705 | 13,100 / 13,100 / 13,101 | 13,219 | 12.20 / 12.31 | 0.18 / 10.61 |

Memory after deleting everything (dbpedia-1M, `MEMORY PURGE` sent 60 s after the delete):

| | peak RSS GiB | RSS 5 s after delete | 30 s | 45 s | 60 s | after `MEMORY PURGE` |
|---|---:|---:|---:|---:|---:|---:|
| 1.3.0 | 12.19 | 3.24 | 0.13 | 0.13 | 0.13 | 0.13 |
| 1.2.2 | 12.30 | 10.64 | 10.59 | 10.59 | 10.59 | 0.06 |

Recall: the largest gap between 3-pass medians of 1.3.0 (default) and 1.2.2 is 0.0012 (dbpedia-100K ef 64, 1 client).

Run again on `cb78c223` (2026-12-15, same VM sizes and region, the published arm64 binary; 3 passes of the default configuration, 1 pass of `--threads 32`; 1.2.2 not run again): the 19 rows of the default configuration read -0.8 % to +5.5 % of the q/s above, recall is within 0.0006 on every row and p99 is -5.8 % to +2.9 %. `--threads 32` reads -5.9 % (dbpedia-1M, ef 128, 16 clients) and -5.2 % (dbpedia-1M, ef 128, 100 clients) at the low end and +8.3 % at the high end, in its single pass; the three default passes on dbpedia-1M spread by 1.2 to 4 %. Ingest reads -2.5 % to +5.1 % (h-and-m 11.5 s against 11.0 s), RSS per vector and peak RSS are equal (glove-25 995 B per vector, dbpedia-1M 13,101 B per vector, peak 12.20 GiB), RSS 45 s after the delete is 0.07 to 0.16 GiB. Every row: [results-cb78c223/tables.md](release-checks/vector/results-cb78c223/tables.md).

## 6. KiviDB as a cache (issue #202)

Not measured yet for 1.3.0.

## 7. The release gate

From [regressions](release-checks/regressions/README.md) (suites 01-64 of `benchmarks/1.3.0/regressions/`, results in [regressions/results](regressions/results)). The published 1.3.0 release binaries (default build, and the `lua,tls` build for the suites that need scripts), 1.2.2's release tarball and Redis 8.10.2 with the modules of the `redis:8.10.2` image, in the same session. No gate and no baseline value was edited.

| machine | commit | suites | metrics | result directory |
|---|---|---|---:|---|
| `Standard_D4s_v5` | `cb78c223` | every suite whose `min_cpus` is at most 4 (42 suites) | 1,013 | `release-1.3.0-cb78c223-d4s_v5` |
| `Standard_D8s_v5` | `cb78c223` | 04, 18, 19, 20, 31, 36, 38, 39, 40, 41, 44, 49, 50, 51, 54, 56, 63, 64 | 580 | `release-1.3.0-cb78c223-d8s_v5` |
| `Standard_D8s_v5` | `cb78c223` | 34, 42, 43, 46 | 305 | `release-1.3.0-cb78c223-d8s_v5-b` |

All 64 suites pass on `cb78c223` (2026-12-15): the three runs read `ok`, 0 of 1,898 metrics is outside its gate and no suite was run twice. The suites that declare `min_cpus=8` ran on the D8s_v5; 29, 35 and 47 declare 4 and ran on the D4s_v5. The four search rows of suite 60 (instruction counts) are inside their 1 % limit. The runs on the earlier commits `d013eed5` and `957b0f11` are in the README.

Headline rows (the gated row of each suite with the largest gain over 1.2.2), `cb78c223`:

| suite | machine | verdict | headline row | 1.2.2 | 1.3.0 | Redis 8.10.2 |
|---|---|---|---|---:|---:|---:|
| 01-scan-match | D4s_v5 | pass | default/zscan_match_c1000_ms (ms) | 667 | 14.2 | 46.1 |
| 03-give-back | D4s_v5 | pass | hashdel/rss_after_15s_mib (MiB) | 196 | 15.6 | 25.0 |
| 04-long-commands | D8s_v5 | pass | tokio/scan_worst_ping_ms (ms) | 262 | 0.096 | 448 |
| 07-save-ping | D4s_v5 | pass | tokio1/ping_during_save_ms (ms) | 355 | 1.14 | 539 |
| 09-vector-sets | D4s_v5 | pass | q8_768_10k/vsim_qps (q/s) | 682 | 11,390 | 7,142 |
| 13-cluster-reshard | D4s_v5 | pass | reshard1000/reshard_gate_s (s) | 412 | 31.6 | 7.69 |
| 20-envoy-ratelimit | D8s_v5 | pass | default/ops_c500 (ops/s) | 552,100 | 590,600 | 297,600 |
| 24-snapshot-size | D4s_v5 | pass | issue-yes/snapshot_mb (MB) | 1,007 | 49.5 | 214 |
| 26-vector-sets-ann | D4s_v5 | pass | laion768_100k/vsim_qps_c100 (q/s) | 65.6 | 9,761 | 4,810 |
| 34-kong-ratelimit | D8s_v5 | pass | serial/evalsha_tag_ops_c500 (ops/s) | 150,900 | 214,600 | 107,400 |
| 36-litellm-ratelimit | D8s_v5 | pass | default/parallel_key_team_ops_c500 (ops/s) | 33,630 | 117,700 | 50,470 |
| 41-ft-hnsw-vs-redis | D8s_v5 | pass | d64/build_docs_per_s (docs/s) | 2,538 | 16,080 | 15,880 |
| 44-vector-sets-hnsw | D8s_v5 | pass | sift128_1m/vsim_qps_c50 (q/s) | 25.9 | 15,070 | 7,499 |
| 49-request-response | D8s_v5 | pass | uring4/c500_ops_per_s (ops/s) | 130,600 | 133,700 | 136,500 |
| 63-scripts-one-key | D8s_v5 | pass | uring4/keys_ops (calls/s) | 151,700 | 233,000 | 185,900 |
| 64-ft-and-small-large | D8s_v5 | pass | gorse-1m/i2i_absent_subset_server_us (us) | 1,869 | 5.35 | 32.3 |

Suite 64 against 1.2.2 and Redis 8.10.2 (`cb78c223`, `Standard_D8s_v5`, server time per call, us):

| row | v1.2.2 | 1.3.0 | Redis 8.10.2 |
|---|---:|---:|---:|
| `gorse-1m/i2i_absent_subset_server_us` | 1,869 | 5.35 | 32.3 |
| `gorse-1m/i2i_disjoint_category_server_us` | 1,919 | 10.9 | 34.8 |
| `gorse-1m/i2i_disjoint_subset_server_us` | 1,916 | 10.4 | 34.1 |
| `gorse-1m/rec_sort_server_us` | 880 | 497 | 635 |
| `gorse-1m/rec_hidden_sort_server_us` | 2,835 | 499 | 583 |
| `gorse-1m/rec_hidden_nosort_server_us` | 2,725 | 472 | 523 |
| `gorse-1m/u2u_match_server_us` | 3,009 | 523 | 543 |
| `gorse-1m/subset_sort_server_us` | 1,694 | 1,057 | 1,204 |
| `gorse-1m/subset_hidden_sort_server_us` | 3,750 | 1,076 | 1,248 |
| `gorse-1m/hidden_subset_sort_server_us` | 3,805 | 1,050 | 1,251 |

Every row returns the same number of hits on the three engines. Rows close to their gate (pass): `46-values-near-slab-limits` `near-2k/worst_overhead_pct` 2.83 and `near-4k/worst_overhead_pct` 2.76 against a limit of 3, and `near-4k/step_4064_4072` 0.975 against a floor of 0.97; the `34-kong-ratelimit/default` `eval_tag` and `evalsha_tag` rows about 3 % above their floors (269.8k against 261.4k, 280.6k against 272.3k); the `38-centrifuge-history/default` rows 6 to 9 % under their recorded values with the default worker count on 8 CPUs (`list_add_many_per_s` 58,460 against a floor of 57,770).

### Recorded gains on the release binaries

From [gains](release-checks/gains/README.md): the `run.sh` of the four benchmark folders that record a gain, on the `cb78c223` release binaries next to the 1.2.2 release tarball (`Standard_D8s_v5`, 2026-12-15).

| gain | 1.2.2 | 1.3.0 | recorded in the folder |
|---|---:|---:|---:|
| Slot migration, longest hold of client writes, 1 GB of hashes (ms) | 67-69 | 4 | 4 |
| the same, sets / sorted sets / packed lists / plain lists (ms) | 26 / 53-57 / 48-51 / 29-30 | 4 / 4 / 4 / 4 | 4 / 4 / 4 / 4 |
| the same, 524,288 strings (ms) | 586-600 | 105-109 | 115-119 |
| Source RSS peak during the migration of hashes (MB) | 2,220 | 1,112 | |
| Sorted sets, `used_memory` per key, 10 x 100 B (bytes) | 2,068 | 1,957 | 1,957 |
| Sorted sets, `used_memory` per key, 32 x 100 B (bytes) | 7,124 | 5,285 | 5,285 |
| `LPUSH` 2 KB, pipeline 16 (ops/s, one round) | 711k | 1,017k | +36.6 % |
| KNN recall, 90 % of 100,000 documents expired | not run | 0.979 | 0.979 |

Rows of those folders that read under 1.2.2, as recorded: `ZADD` at pipeline 16 is 0.83x (100 B members) and 0.945x (2 KB) of 1.2.2 on 8 vCPUs (recorded 0.867x and 0.952x), `LRANGE` 2 KB at pipeline 16 is -15 % in its one round (recorded -20.7 % and -9 %), `RPUSH` 100 B at pipeline 16 is -6.8 % (recorded -15.8 % and -5.9 %).

## 8. Release tests: smoke, soak, failover, operator

### Smoke: every published artifact

| Build | Result |
|---|---|
| 1.3.0 images, tarballs and packages (`cb78c223`) | every artifact passes every check, on amd64 and arm64: 28 of 28 artifact runs (1,738 checks, 0 failed) across the 4 image variants (multi-arch and per-arch tags), 4 tarballs, `.deb` and `.rpm`. Per-artifact check counts equal the 1.2.0 run (59 / 63 / 62 / 66, `.deb` 59, `.rpm` 60). The `.rpm` installs on a clean `amazonlinux:2023` and on `ubi9-minimal`. Extra checks 107 of 107 and lock/defaults checks 93 of 93 per architecture |
| 1.3.0 repo checks | `verify-published.sh` 16 of 16 and `replication_blackbox.sh` 19 of 19 on both architectures; `tests/e2e` against the published default image, RESP2 and RESP3: 1,175 passed, 65 skipped, 0 failed, on both architectures |
| 1.3.0 tarballs alone ([gains](release-checks/gains/README.md)) | 59 / 63 / 62 / 66 on both architectures, plus a replica attach, a 3-master cluster and a move of 100 slots: 11 of 11 per variant and architecture |
| 1.3.0 checksums | `SHA256SUMS.txt` matches all 16 files on both VMs; signed build provenance was not verified in this run |

Hardware: `Standard_D4s_v5` (x64) and `Standard_D4ps_v5` (arm64), Ubuntu 24.04, 2026-12-15. On arm64 the lock/defaults check ran three times: its first run reads 3 of 93 checks failed (a server answers on the package's port after `dpkg --purge`, and the `.rpm` unit that follows does not come up), the next two runs, after a reboot, read 93 of 93, and ten further install and purge rounds on a fresh arm64 VM end with no server each time. The other checks of that first arm64 pass ran against that leftover server and were run again. Not covered by this run (the release's publish step adds them): Docker Hub images and digests, the apt and dnf repositories, GitHub Release assets and floating tags, crates.io, the Homebrew tap, the `1.3.0-src` tag, macOS. The e2e step starts the image with `enable-debug-command yes`, as the release workflow does.

### Soak: hours of load with AOF, replicas, failovers and reshards

Not measured yet for 1.3.0.

### Failover and durability

From [functional](release-checks/functional/README.md), commit `d013eed5`: the published Linux x86_64 release artifacts (default, `lua`, `tls` and `full` variants) against the 1.2.2 default and full binaries, `SHA256SUMS.txt` checked on every VM; every run reads `kividb_version` from `INFO server` and stops on a mismatch. Each I/O model (`io_uring`, `tokio`) was forced. Every area passes.

| area | 1.3.0 | 1.2.2 |
|---|---|---|
| Tcl suite, per unit (passed/failed): `io_uring` / `tokio` | 2694/8, 2696/6 | 2698/5, 2700/3 |
| Persistence, 47 checks per run | 47/47 in 8 runs | 47/47 in 4 runs |
| Power loss, `appendfsync always`: acknowledged writes not found | 0 of 110,612 (7 rounds) | 0 of 94,241 (7 rounds) |
| Snapshot, AOF, full sync across versions | 13 of 13 equal | 13 of 13 (control) |
| WAIT-acknowledged writes not found after `kill -9` of the master | 0 | 0 |
| Master/replica differences (every scenario) | 0 | 0 |
| Cluster `kill -9` of a master: replica promoted after | 5.64, 5.75, 5.75, 5.65 s | 5.54-5.75 s |
| Cluster reshard of 1,200 slots | 27.2-28.9 s (12 runs) | 37.5-42.3 s (12 runs) |
| Idle CPU, 11M keys with TTLs, `io_uring` (% of one core) | 1.43-1.47 | 1.30-1.35 |

The Tcl suite reports "No failures outside scripts/redis_compat_known_failures.txt" on 1.3.0. The failing tests are the entries of that file: `unit/type/hash` 85/2 on 1.3.0 (87/0 on 1.2.2), `unit/latency-monitor` 10/1 (12/0), `unit/querybuf` 1/2 on `io_uring` (3/0 on `tokio`), `unit/type/hyperloglog` 20/1, `unit/introspection-2` 47/1, `unit/scripting` 218/1.

Replication (two builds in alternation on one `Standard_D16s_v5` VM, 3 servers in network namespaces, 16 writers, `kill -9` of the master at t = 20 s):

| scenario | runs per build | WAIT-acknowledged writes not found | master/replica differences | recovery |
|---|---|---|---|---|
| `kill -9`, plain SET | 9 | n/a | 0 | 1.09-1.10 s |
| `kill -9`, WAIT after every write | 3 | 0 | 0 | about 6.3 s |
| `kill -9`, `min-replicas-to-write 1` | 3 | n/a | 0 | about 6.5 s |
| Sentinel `kill -9` | 6 | n/a | 0 | 6.3-6.4 s |
| rolling upgrade 1.2.2 to 1.3.0 under load | 3 | 0 | 0 | 14.9-22.8 s |

Cluster, 3 masters + 3 replicas, 4 passes per build in alternation: a manual `CLUSTER FAILOVER` promotes after 0.01 s (4 of 4) on 1.3.0 and 0.01-0.11 s on 1.2.2; the old master rejoins after 0.8-1.01 s on both; the end state of every pass is `redis-cli --cluster check` OK with 216,375 keys and 0 `bigcheck` differences.

Expiry (`Standard_D4s_v5`, 11M keys of which 10M carry a TTL): in every idle, clock-step and oracle run 0 keys expire before their deadline, 0 deadlines change and every key due at the stepped clock is gone. Idle CPU over a 60 s window is 1.45, 1.467, 1.433 % of one core on 1.3.0 against 1.30, 1.317, 1.35 on 1.2.2 (`io_uring`); `tokio` 1.583, 1.583 against 1.45, 1.483. The oracle load with a replica completes 3,304,570 / 3,278,659 operations on 1.3.0 against 3,209,823 / 3,187,356 on 1.2.2 (`io_uring`) and 2,952,545 / 2,960,977 against 2,899,169 / 2,922,571 (`tokio`); every run ends with 0 errors and 0 final mismatches, and the replica compare after quiet is identical (about 345,000 keys).

#### Run again on `cb78c223` (2026-12-15)

The same areas on commit `cb78c223`, with the 1.2.2 default binary of the same session (and 1.2.1 as a source of files and of one replication master). Machines: `Standard_D4s_v5` (Tcl, persistence, power cut with a second D4s_v5 as client, expiry, snapshot and mixed-version checks) and one `Standard_D16s_v5` for replication and, after it, the cluster checks (the VM planned for the cluster could not be created: regional core quota). Tables and raw files: [results-cb78c223](release-checks/functional/results-cb78c223/tables.md). The recorded run above stays as it is.

| area | 1.3.0 `cb78c223` | 1.2.2, same session | recorded 1.3.0 |
|---|---|---|---|
| Tcl suite, passed/failed: `io_uring` / `tokio` | 2694/8, 2696/6 | 2698/5, 2700/3 | 2694/8, 2696/6 |
| Persistence, 47 checks per run | 47/47 in 8 runs | 47/47 in 4 runs | 47/47 in 8 runs |
| Power cut, `appendfsync always`: acknowledged writes not read back | 0 of 93,102 (7 rounds) | 0 of 105,578 (7 rounds) | 0 of 110,612 |
| Snapshot, AOF, full sync: files from 1.2.2, files from 1.2.1 | 13/13 in each of 3 combinations, for both sources | 13/13 (control) | 13/13 |
| WAIT-acknowledged writes not read back after `kill -9` | 0 (3 runs, about 319,000 each) | 0 | 0 |
| Master/replica comparison | 0 differences; `DIGEST` and `DIGEST-VALUE` equal in 9 of 9 | 0 differences | 0 differences |
| Failover recovery: plain SET / WAIT / `min-replicas-to-write` / Sentinel | 1.09-1.10 s / 6.29-6.30 s / 6.49-6.50 s / 6.29-6.40 s | the same ranges | 1.09-1.10 s / about 6.3 s / about 6.5 s / 6.3-6.4 s |
| Rolling upgrade 1.2.2 to 1.3.0 under load (3 runs) | 0 not read back, 14.8-22.8 s | control: same | 14.9-22.8 s |
| Cluster rolling upgrade, 3 + 3 | 249,089 acknowledged, 0 not read back, 16384 slots | n/a | n/a |
| Cluster `kill -9` of a master: promoted after | 5.45-5.85 s (4 runs) | 5.64-6.25 s | 5.64-5.75 s |
| Cluster reshard of 1,200 slots (12 runs per build) | 28.6-35.8 s, three above 33 s | 35.0-40.9 s | 27.2-28.9 s |
| Idle CPU, `io_uring` / `tokio` (% of one core) | 1.45-1.50 / 1.53-1.57 | 1.32-1.37 / 1.43-1.45 | 1.43-1.47 / 1.58 |
| Expiry | no key gone before its deadline, no deadline changed, 1M keys without a TTL kept | the same | the same |

Mixed versions: 1.2.2 master with a 1.3.0 replica, 1.3.0 master with a 1.2.2 replica and 1.2.1 master with a 1.3.0 replica: 6 of 6 steps equal in each; slot migration in both directions between 1.3.0 and 1.2.2 completes with 0 acknowledged writes not read back. Not equal to the recorded run: three of the 12 reshards on 1.3.0 take 33.8-35.8 s against 28.6-30.1 s for the other nine; idle CPU on 1.3.0 is 0.1-0.2 percentage points above 1.2.2. The asynchronous replication tail, writes a master acknowledged without WAIT and had not yet sent when it was killed, is 0-2 per run in plain-SET failover on both builds (1.3.0: 5 writes in 4 of 9 runs; 1.2.2: 2 writes in 2 of 9 runs); the other kill scenarios add 3 writes on each build, and in the cluster one list push in one of four `kill -9` runs on 1.3.0 (none in four on 1.2.2). WAIT-acknowledged writes: 0 in all runs. First runs that are not part of the numbers: the Tcl `io_uring` run of 1.2.2 ended 3 units early and was run again; the snapshot and mixed-version checks first ran at the same time on one machine, and were run again one after the other. Not run: `p6`, `drive35` and `repro_orphan.py`.

### Kubernetes operator on AKS (operator master `5f6ab4f`)

From [operator-aks](release-checks/operator-aks/README.md), the published 1.3.0 engine images (commit `d013eed5`, distroless Debian 13 base: no shell, health checks are exec-form `kividb` subcommands, the operator's probes are HTTP on the engine's health port), 2026-12-11. Both clusters start on the published 1.2.2 image and are upgraded to 1.3.0 under load; `rep` is 1 master + 2 replicas, `shd` is 3 shards x (1 master + 1 replica), each with an acknowledged-write loader at 800 SET/s.

| Metric | This run |
|---|---|
| Acknowledged writes not found (28 scenarios) | 0 of 4,439,229 read back (`rep` 2,227,274, `shd` 2,211,955; 0 with a differing value) |
| Replicated switchover, writes held | 35-44 ms (one 82 ms in the C1 roll) |
| Sharded upgrade 1.2.2 -> 1.3.0, errors | 0 |
| Replicated upgrade 1.2.2 -> 1.3.0, errors | 0 |
| Reshard 3 -> 4 -> 3, errors (two cycles) | 0 |
| GUI promote of a shard replica under load | 202, 0 errors, 0 not found |
| Bulk load, 2.5 M SETs of 1 KB with AOF on | 355.9k SET/s |
| Backup and restore | replicated: 11.6 MB in 4.1 s, restored pod Running in 51 s, 1,730,898 keys equal; sharded: 56.8 MB in 13.0 s, shard 2 archive loads 1,485,843 keys |
| Data-dir hold, real cluster | 6 checks pass, check 3 passes with one sub-check that differs from the documentation, check 7 partly run |

Scenarios with errors (SETs that failed or timed out without an acknowledgement): forced delete of the replicated master 9,731 over 13 s; in-place SIGKILL of the replicated master's engine 7,282 over 9 s; SIGSTOP of the replicated master 39,455 over 49 s (operator promotion at 48 s); forced delete of a shard master 1,892 over 11 s; SIGSTOP of a shard master 3,369 over 12 s. Every other scenario has 0 errors. The `-lua` and `-full` images start under the operator, replicate and run `EVAL`; the `-tls` image was not run.

#### Run again on `cb78c223` (2026-12-15)

The same scenario list on commit `cb78c223`, on AKS 1.36.6 (4 x `Standard_D4s_v5`, centralindia), in two passes on fresh clusters: operator 0.7.1 (11:57-13:07 UTC), then operator master `5f6ab4f` (13:10-14:16 UTC). Both clusters start on 1.2.2 and are upgraded to 1.3.0 under the 800 SET/s loader. Tables and raw files: [results-cb78c223](release-checks/operator-aks/results-cb78c223/tables.md). The recorded run above stays as it is.

| item | operator 0.7.1 | operator master | recorded run |
|---|---|---|---|
| Final read-back, `rep` / `shd` | 3,066,671 / 3,149,249 keys, 0 not found | 2,628,393 / 2,915,193 keys, 0 not found | 0 not found |
| Switchover, writes held | 33-60 ms (58 events) | 33-61 ms (90 events) | 35-44 ms |
| Operator upgrade 0.7.1 to master, clusters running | 0 loader errors, 13 pods recreated between 12:55:52 and 12:58:49, writes held 33-40 ms | n/a | not run |
| Image variants | 57 checks pass | 57 checks pass | pass |
| Data-dir checks 1, 2, 4, 5, 6, 7 (in-place kill only), 8 | n/a | 19/19, 18/18, 8/8, 18/18, 10/10, 2/2; failover 6.6 s with the agents answering and with all agents stopped | recorded |

Scenarios with errors (SETs that failed or timed out without an acknowledgement), 0.7.1 / master: A8 in-place SIGKILL of the replicated master 4,968 / 5,618; A6 SIGSTOP of the replicated master 44,131 / 36,928; B2a SIGSTOP of a shard master 2,819 / 3,142; B2 forced delete of a shard master 3,404 / 53; A2b forced delete of the replicated master 8,080 / 0; B2k in-place SIGKILL of a shard master 1,399 / 0; U2 sharded upgrade 103 / 0; A2a graceful delete of the replicated master 35 / 0. Every other scenario has 0 errors, and every read-back finds every acknowledged key with its acknowledged value. The first reshard 3 -> 4 of the master pass takes 175 s (60 s in the 0.7.1 pass and in the recorded run). The `rep` restore of the master pass is Running after 305 s (56 s under 0.7.1) because the nodes' volume slots were full. New rows: SIGSTOP of a replica (the engine container restarts after 149-153 s; a 45 s freeze restarts nothing). First runs that are not part of the numbers: data-dir checks 1 and 2 with a 3 s settle (4 of 19 and 2 of 18 checks did not pass; run again 19/19 and 18/18) and the first TLS runs of the 0.7.1 pass (an incorrect test certificate in the harness). Not run: upgrade of the operator from 1.2.1, data-dir check 2 with a leftover `/data/sub`, check 7 with a delay of the Secret mount.

## 9. Where KiviDB is behind

Each check's README says why.
- **Bare metal** (`cb78c223`, 12 rounds in two sessions). `SET` at pipeline 16 is 18.69M against 19.01M for 1.2.2 (-1.7%; 1.3.0 is ahead in 1 of the 8 alternating rounds and in none of the 4 of session 1) and against Garnet's 20.05M; with the default 30 workers it is 17.75M (session 1). `GET` at pipeline 16 is 21.51M against 21.72M (-1.0%, inside the 5-7% round spread; ahead in 4 of 8 alternating rounds). p99 at pipeline 16 is 0.375 ms against 0.355 ms (`GET`) and 0.451 against 0.427 (`SET`) in session 1, and 0.363 against 0.355 and 0.447 against 0.423 over the 12 rounds.
- **Azure D32s_v5 throughput.** Redis Cluster (32 primaries) is ahead at pipeline 16 (`GET` 6.01M, `SET` 5.94M against 5.70M and 5.46M) and on `SET` without pipelining (1.86M against 1.36M); Garnet is ahead on `GET` and `SET` at pipeline 16 (5.85M and 5.61M). Dragonfly stores 10M keys of 100 B in 133.8 bytes per key against 143.5.
- **Azure D32s_v5, run again on `cb78c223`** (1.3.0 and 1.2.2 only, centralindia, public addresses; not comparable with the recorded rows). `GET` at pipeline 16 with `--threads 32` is 7.11M against 7.14M for 1.2.2 (-0.4%, inside the 2.9% spread); the other seven rows are +1.2% to +6.0%.
- **Arm64 core run.** Garnet is ahead on `SET` at pipeline 16 (6.22M against 5.86M, both bounded by the network path), on `MSET` of 10 keys (711K against 591K commands/s) and on `GET` at depth 64 (17.49M against 16.32M). No row of 1.3.0 with `--threads 32` is below 1.2.2 beyond the spread. On `cb78c223` in swedencentral, with 1.3.0's default worker count, `GET` at depth 64 reads 17.16M against 17.45M for 1.2.2 (-1.6%) and 1 KB `GET` at pipeline 16 reads 1.87M against 1.88M (-0.4%, at the network interface).
- **Memory, 1.3.0 against 1.2.2.** RSS per key at 1M keys of 100 B is 4.6% higher (160.6 against 153.5) and 5.8% higher in the first million of the warefeats cell (157.6 against 149.0); from 5M keys on it is lower. The worst write during `BGSAVE` is 335 ms against 308 ms (+8.7%). The peak RSS while loading a 30M x 1 KB snapshot is 37.98 GiB against 37.05 GiB (+2.5%).
- **Memory, run again on `cb78c223`.** Against 1.2.2 of the same session RSS per key is higher at 1M keys of 100 B (158.8 against 152.9, +3.8%, spread 0.5%) and in the first million of the warefeats cell (157.7 against 148.9, +5.9%, spread 0.3%; random values +5.8%); the worst write during `BGREWRITEAOF` is 272 ms against 225 (+20.8%, spread 5.0%); the GET p99 during active-defrag compaction is 0.29 ms against 0.24 (+18.1%, spread 12.5%). Inside the spread: the worst write during `BGSAVE` (250 ms against 216, +15.6%), SET p99 and p99.9 during compaction (+30.8%, +41.1%) and the peak RSS while loading a snapshot (38.43 against 37.05 GiB, +3.7%). From 5M keys on RSS per key is 0.2-0.8% lower.
- **CPU per request.** Redis with io-threads 8 uses less server CPU per request than KiviDB at pipeline 1 (15.13 against 18.57 µs for `GET`, 14.44 against 18.99 for `SET`) and for `SET` at pipeline 16 (2.73 against 3.32). Against 1.2.2, 1.3.0's user-space CPU at pipeline 1 is higher (`SET` 4.40 against 3.84 µs) and its kernel CPU lower; the total is lower.
- **System calls, `GET` without pipelining** (profiling on `cb78c223`). At `--threads 16` the server makes 0.95 system calls per request against 0.55 for 1.2.2 in the same session (recorded 1.3.0: 0.65) and uses 19.50 µs of CPU per request against 18.57 recorded (+5.0%; the 1.2.2 control reads +0.7%). A follow-up on the published binaries (2 rounds per build) reads within 1.2% for `957b0f11` and `cb78c223` at 1 connection (5.67 and 5.67), 64 connections (2.88 and 2.85) and pipeline 16 (0.115 and 0.117); at 512 connections with the load generator fully busy it reads 0.99 for `cb78c223`, 0.87 for `957b0f11` and 0.67 for 1.2.2.
- **Idle CPU.** With 11M keys with TTLs 1.3.0 uses 8-10% more idle CPU than 1.2.2 (about 0.13 percentage points of one core).
- **Data types (section 2).** `LPUSH` at 100 B and pipeline 16 is 5.75M against 6.18M for 1.2.2 (-7%, below it in each of the three rounds, inside the 7% and 16% spreads). A sorted set of 10 members of 2 KB takes 2105 MiB against 2069 for 1.2.2 (+2%). Dragonfly stores 100 B sorted-set members in 160 MiB per 100k sets against 193; Redis and Valkey are ahead of KiviDB on 100 B hashes (142 and 140 MiB against 169).
- **Functional, run again on `cb78c223`.** Three of 12 reshards of 1,200 slots take 33.8-35.8 s against 28.6-30.1 s for the other nine (recorded 27.2-28.9 s; 1.2.2 takes 35.0-40.9 s). Idle CPU on 1.3.0 is 1.45-1.50 (`io_uring`) and 1.53-1.57 (`tokio`) against 1.32-1.37 and 1.43-1.45 for 1.2.2. Writes acknowledged without WAIT can be absent on the promoted node after a `kill -9` (0-2 per plain-SET run on both builds; one list push in one of four cluster runs on 1.3.0).
- **Operator, run again on `cb78c223`.** The first reshard 3 -> 4 of the master pass takes 175 s against 60 s. Under operator master, A8 (5,618 errors) and B2a (3,142) have more errors than under 0.7.1 (4,968 and 2,819). Under 0.7.1, U2, A2a, A2b and B2k have errors (103, 35, 8,080, 1,399) where master has none.
- **Vector.** No row of 1.3.0 is below 1.2.2 by more than the pass spread. In the same-session run Redis is ahead on dbpedia at 1 and 16 clients (995 and 11,922 q/s against 829 and 10,378).
- **Same session, 2026-12-16.** Garnet is ahead on `SET` at pipeline 16 (19.97M against 17.36M, -13%), on `MSET` of 10 keys (1.64M against 893K) and on `SET` 1 KB at pipeline 16 (11.09M against 10.81M); `GET` at pipeline 64 is level (22.10M against 22.22M). Dragonfly stores 100 B keys in 133.5 bytes against 144.5 and adds 0.05 GiB during a snapshot against 0.54 GiB.
- **Redis Tcl suite.** 8 failing tests on `io_uring` and 6 on `tokio`, all entries of the known-failures list; 1.2.2 has 5 and 3.
- **Release gate.** `38-centrifuge-history/default` reads 9 to 10% under its recorded values; the rows pass.

## 10. What is not covered

- **Garnet, Dragonfly and Redis on bare metal** were run again for 1.3.0 in the same-session check ([Head to head, same session](#head-to-head-same-session)); section 1's tables still show their 2026-11-10 numbers.
- **Data type throughput** (section 2) is measured for the eleven commands of the suite on Azure arm64 only; the bare-metal machines did not run it, Redis Cluster has no pipeline 1 rows for the write commands (LPUSH, LPOP, HSET, SADD, ZADD, INCR), Garnet was not run, and Redis, Valkey and Dragonfly rows are the first session's. ZINCRBY, ZRANK and ZSCORE are not rows of the suite.
- **The arm64 core run** (section 1) has no private network or placement group, no pipeline 1 rows for Redis Cluster, and no 1.1.3 column. The run on `cb78c223` ran 1.3.0 and 1.2.2 only, in swedencentral, so it has no column of another engine and its absolute numbers stand apart from the recorded tables.
- **The system-call follow-up** (section 3) has two rounds per build, and 1.2.2 and 1.3.0 only; the cause of the difference at 512 connections is not examined.
- **The cache test (#202)** and **soak**: not measured yet for 1.3.0.
- **Redis, Dragonfly, Valkey and Garnet** are in the memory and vector rows of the same-session check only; the memory and vector checks (sections 4 and 5) ran KiviDB alone.
- **The D32s_v5 throughput run** is a cloud VM whose network path caps the result; it does not rank the engines on cores.
- **Memory** is measured for string keys only; the memory check has no per-key figure for hashes, sets or sorted sets (the release gate and the data-type run have per-type rows, section 2).
- **Functional checks:** cargo test suites, container images, the `.deb`/`.rpm` packages and AArch64 builds were not run (the functional check ran on the release tarballs). The vector check ran on AArch64.
- **Operator:** the `-tls` image, TLS-enabled clusters, the AOF-off sharded cluster, an operator 0.6.1 upgrade and SIGSTOP of a replica were not run; data-dir check 2 with a leftover `/data/sub` and check 7 with a real kubelet Secret delay were not run.
- **Functional and operator, run again on `cb78c223`:** not run were `p6`, `drive35` and `repro_orphan.py` (functional), and the upgrade of the operator from 1.2.1, data-dir check 2 with a leftover `/data/sub` and check 7 with a delay of the Secret mount (operator).
- **Memory and Azure D32s_v5, run again on `cb78c223`:** the D32s_v5 run has no other engine and a different layout (see section 1); the memory run has 3 rounds of everything and no round 4, no `--threads 32` repeat and none of the three re-measurements.
- **Garnet** is not gated in the release gate (`GARNET_SERVER=none`).
