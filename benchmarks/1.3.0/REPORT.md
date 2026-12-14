# KiviDB 1.3.0: the complete benchmark report

Every number from the 1.3.0 benchmarks and release checks in one file, against 1.2.2 and, where a check ran them, against Redis, Dragonfly, Valkey and Garnet. It was measured on Azure VMs and AKS on 2026-12-11 and 2026-12-12.

Each check's README has the harness, the exact flags, the raw data and how to run it again; this report links to them. The index of the checks is [release-checks/README.md](release-checks/README.md). Sections for which 1.3.0 has no measurement yet say so in one line.

**What was measured.**
- **The build.** 1.3.0 is commit `957b0f11`. The bare-metal run (section 1), the vector check (section 5) and 13 search and vector suites of the release gate (section 7) ran on the published binaries of that commit.
- **The earlier commit.** The other checks (the Azure D32s_v5 throughput run, memory and snapshots, the other 51 gate suites, the functional checks and the operator run on AKS) ran on commit `d013eed5`. The only source change between `d013eed5` and `957b0f11` is one search filter-set commit (`3e3a0c40`: `src/vector/postings.rs` and `src/commands/search.rs`) plus the version line.
- **The baseline.** 1.2.2, the published release, on the same machines in the same session.

**Names used in the tables.**
- *KiviDB 1.3.0*: the release code. *KiviDB 1.2.2*: the previous release.
- *Redis*: 8.10.3 in the D32s_v5 throughput run, 8.10.2 in the release gate. *Valkey*: 9.1.3. *Dragonfly*: 2.0.2. *Garnet*: 2.2.5.
- Worker threads: the default is the available CPUs minus 2 (30 on 32 vCPUs). Where a table says `--threads 32`, every vCPU is a worker.

## Contents

1. [Core strings](#1-core-strings-get-set-mget-mset): `GET`, `SET` on an Azure D32s_v5 VM; bare-metal headline throughput
2. [Data types](#2-data-types-lists-hashes-sets-sorted-sets-counters): memory by type from the release gate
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
| `GET` 100 B, pipeline 16, AWS c7gn.metal, 32 cores | 21.88M ops/s | 21.46M | Garnet 20.51M | 2.39M |
| `SET` 100 B, pipeline 16, AWS c7gn.metal, 32 cores | 18.71M ops/s | 19.01M | Garnet 20.05M | 1.97M |
| `GET` 100 B, pipeline 16, Azure D32s_v5 (network-capped) | 5.70M ops/s | 5.66M | Redis Cluster 6.01M | 1.47M |
| `SET` 100 B, pipeline 16, Azure D32s_v5 (network-capped) | 5.46M ops/s | 5.49M | Redis Cluster 5.94M | 1.14M |
| `GET` 100 B, no pipelining, Azure D32s_v5 | 1.37M ops/s | 1.33M | Garnet 1.37M | 0.89M |
| `SET` 100 B, no pipelining, Azure D32s_v5 | 1.36M ops/s | 1.32M | Redis Cluster 1.86M | 0.78M |
| Bytes per key, 10M keys of 100 B, Azure D32s_v5 | 143.5 | 143.5 | Dragonfly 133.8 | 178.0 |
| RSS bytes per key at 50M keys of 100 B | 140.4 | 140.7 | | |
| Memory added by `BGSAVE`, 30M keys of 1 KB under 100k SET/s | 1.51 GiB | 1.53 GiB | | |
| Load of a 30M x 1 KB snapshot | 85.6 s | 90.5 s | | |
| Filtered vector search (h-and-m), 100 clients, ef 128 | 4,499 q/s | 4,388 q/s | | |
| glove-25, 100 clients, ef 128 | 50,698 q/s | 33,825 q/s | | |
| dbpedia-1M ingest (upload + index), median of 3 loads | 163.7 s | 232.2 s | | |
| Release gate, 64 suites | 63 pass on `d013eed5`; the 4 rows of suite 60 pass on `957b0f11`; all 13 search and vector suites pass on `957b0f11` | | | |
| Redis Tcl suite, per unit (`io_uring` / `tokio`) | 2694/8, 2696/6 | 2698/5, 2700/3 | | |
| Operator on AKS, 28 scenarios | 0 acknowledged writes not found in 4,439,229 read back | | | |

The D32s_v5 rows are a cloud VM whose network path caps the result. The c7gn.metal rows are the bare-metal headline numbers (section 1); their Garnet and Redis columns are the 2026-11-10 session.

## Hardware

Each check ran on its own VMs, with the server and the load generator on separate machines. These are cloud VMs, not bare-metal machines, so absolute numbers are lower than bare-metal numbers. Engines are compared on the same machines in the same session.

| Check | Server | Load generator | Region |
|---|---|---|---|
| Throughput ([azure-d32](release-checks/azure-d32/README.md)) | `Standard_D32s_v5`, 32 vCPU, Ubuntu 24.04, kernel 7.0 (azure) | `Standard_D32s_v5`, memtier_benchmark 2.5.2, 60 threads | westus2 |
| Memory and snapshots ([memory](release-checks/memory/README.md)) | `Standard_E32ds_v5`, 32 vCPU, 251 GiB, Xeon Platinum 8370C, 1.2 TB local disk | `Standard_D32ls_v5`, memtier_benchmark 2.5.1 | swedencentral |
| Vector ([vector](release-checks/vector/README.md)) | `Standard_D32ps_v5`, 32 vCPU Ampere Altra (arm64), 128 GB | `Standard_D16ps_v5` | swedencentral |
| Release gate ([regressions](release-checks/regressions/README.md)) | `Standard_D4s_v5` and `Standard_D8s_v5` | on the same VM | |
| Functional ([functional](release-checks/functional/README.md)) | `Standard_D4s_v5` (Tcl suite, persistence, power loss, expiry, snapshot compatibility), `Standard_D16s_v5` (replication, cluster) | | |
| Operator ([operator-aks](release-checks/operator-aks/README.md)) | AKS 1.36.6, 4 x `Standard_D4s_v5`, Azure CNI overlay, free tier | in-cluster loaders | centralindia |

## 1. Core strings: GET, SET, MGET, MSET

From [azure-d32](release-checks/azure-d32/README.md), commit `d013eed5`, with 1.2.2 on the same machines in the same rounds.

### Bare-metal headline throughput against Dragonfly, Redis and Garnet

From [baremetal](release-checks/baremetal/README.md), commit `957b0f11`: two AWS `c7gn.metal` (64 vCPU Graviton3) in one cluster placement group, the server confined to 32 cores, memtier_benchmark 2.5.2 with 60 threads, 10M keys of 100 B, 30 s a scenario, median of 4 rounds. KiviDB 1.2.2 ran in the same session. Garnet, Dragonfly and Redis were not run again: their columns are the 2026-11-10 session on the same instance type, placement, memtier build and launch commands ([benchmarks/1.2.1](../1.2.1/release-checks/baremetal/README.md)).

| | KiviDB 1.3.0, `--threads 32` | KiviDB 1.3.0, default (30 workers) | KiviDB 1.2.2, `--threads 32` | Garnet 2.2.5 | Dragonfly 2.0.2 | Redis 8.10.3 |
|---|---:|---:|---:|---:|---:|---:|
| `GET`, pipeline 16 | **21.88M** | 21.25M | 21.46M | 20.51M | 9.01M | 2.39M |
| `SET`, pipeline 16 | 18.71M | 17.79M | 19.01M | **20.05M** | 8.28M | 1.97M |
| `GET`, no pipelining | 3.06M | **3.28M** | 3.26M | 2.78M | 3.16M | 1.27M |
| `SET`, no pipelining | **3.36M** | 3.21M | 3.24M | 2.89M | 3.20M | 1.24M |
| p99 `GET` / `SET`, pipeline 16 | **0.36 / 0.44 ms** | 0.36 / 0.46 | 0.36 / 0.43 | 0.91 / 1.02 | 0.90 / 1.10 | 2.25 / 2.69 |

- `GET` at pipeline 16 is 2.0% above 1.2.2 and `SET` at pipeline 16 is 1.6% below it; the four `SET` rounds of 1.3.0 (18.55-18.83M) are all under the lowest round of 1.2.2 (18.87M).
- The rows without pipelining vary by 8 to 13% from round to round in each build, so their differences are inside the spread.
- With no `--threads`, 1.3.0 starts 30 workers on the 32 cores (the available CPUs minus 2): 97.1% of the 32-worker `GET` throughput at pipeline 16 and 95.1% of the `SET` throughput.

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

### 1 KB and 2 KB values, `MGET` and `MSET` of 10 keys, GET throughput by pipeline depth, server CPU per request

Not measured yet for 1.3.0.

## 2. Data types: lists, hashes, sets, sorted sets, counters

Throughput by type: Not measured yet for 1.3.0.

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

## 6. KiviDB as a cache (issue #202)

Not measured yet for 1.3.0.

## 7. The release gate

From [regressions](release-checks/regressions/README.md) (suites 01-64 of `benchmarks/1.3.0/regressions/`, results in [regressions/results](regressions/results)). The published 1.3.0 release binaries (default build, and the `lua,tls` build for the suites that need scripts), 1.2.2's release tarball and Redis 8.10.2 with the modules of the `redis:8.10.2` image, in the same session. No gate and no baseline value was edited.

| run | machine | commit | suites | result directory |
|---|---|---|---|---|
| first | `Standard_D4s_v5` (1,013 metrics) | `d013eed5` | every suite whose `min_cpus` is at most 4 | `release-1.3.0-d4s_v5` |
| first | `Standard_D8s_v5` (991 metrics) | `d013eed5` | the same with `--min-cpus-only` | `release-1.3.0-d8s_v5` |
| second | `Standard_D4s_v5` (110 metrics) | `957b0f11` | 08, 09, 10, 12, 26, 28, 33, 45 | `release-1.3.0-957b0f11-d4s_v5` |
| second | `Standard_D4s_v5` (124 metrics) | `957b0f11` | 60 | `release-1.3.0-957b0f11-d4s_v5-60` |
| second | `Standard_D8s_v5` (187 metrics) | `957b0f11` | 41, 44, 51, 64 | `release-1.3.0-957b0f11-d8s_v5` |

On `d013eed5` 63 of 64 suites pass; suite 60 (instruction counts) reads four search rows 3.5 to 4.3% above the value recorded on 2026-12-02. Suites 22, 30 and 43 read one row over their gate in the first run and pass on its re-run. On `957b0f11` the 13 suites whose workload uses `FT.*`, `VADD` or `VSIM` all pass with no re-run, including the four suite 60 rows; the other 51 suites do not reach the filter-set commit and keep their `d013eed5` rows. The D8s_v5 run's own verdict reads `INVALID` only because suites 35 and 47 declare `min_cpus=4`, were recorded on a D4s_v5, and `--min-cpus-only` runs them on the D8s_v5 as well; every row is judged and 35 and 47 pass in the D4s_v5 run.

Headline rows (the gated row of each suite with the largest gain over 1.2.2; machine and commit as in the README's table):

| suite | machine | verdict | headline row | 1.2.2 | 1.3.0 | Redis 8.10.2 |
|---|---|---|---|---:|---:|---:|
| 01-scan-match | D4s_v5 | pass | default/zscan_match_c1000_ms (ms) | 636 | 13.9 | 31.2 |
| 03-give-back | D4s_v5 | pass | hashdel/rss_after_15s_mib (MiB) | 196 | 15.5 | 28.2 |
| 04-long-commands | D8s_v5 | pass | tokio/scan_worst_ping_ms (ms) | 269 | 0.117 | 468 |
| 07-save-ping | D4s_v5 | pass | tokio1/ping_during_save_ms (ms) | 343 | 2.51 | 550 |
| 09-vector-sets | D4s_v5 | pass (957b0f11) | q8_768_10k/vsim_qps (q/s) | 773 | 11,961 | 7,431 |
| 13-cluster-reshard | D4s_v5 | pass | reshard1000/reshard_gate_s (s) | 369 | 29.6 | 9.35 |
| 20-envoy-ratelimit | D8s_v5 | pass | default/ops_c500 (ops/s) | 536,943 | 590,841 | 262,696 |
| 24-snapshot-size | D4s_v5 | pass | issue-yes/snapshot_mb (MB) | 1,007 | 49.5 | 214 |
| 26-vector-sets-ann | D4s_v5 | pass (957b0f11) | laion768_100k/vsim_qps_c100 (q/s) | 68.3 | 9,747 | 4,873 |
| 34-kong-ratelimit | D8s_v5 | pass | serial/evalsha_tag_ops_c500 (ops/s) | 151,307 | 221,169 | 113,971 |
| 36-litellm-ratelimit | D8s_v5 | pass | default/parallel_key_team_ops_c500 (ops/s) | 31,796 | 114,749 | 49,008 |
| 41-ft-hnsw-vs-redis | D8s_v5 | pass (957b0f11) | d64/build_docs_per_s (docs/s) | 2,494 | 15,721 | 15,236 |
| 44-vector-sets-hnsw | D8s_v5 | pass (957b0f11) | sift128_1m/vsim_qps_c50 (q/s) | 26.2 | 14,641 | 7,349 |
| 49-request-response | D8s_v5 | pass | uring4/c500_ops_per_s (ops/s) | 132,188 | 135,781 | 139,375 |
| 63-scripts-one-key | D8s_v5 | pass | uring4/keys_ops (calls/s) | 151,097 | 227,357 | 182,855 |
| 64-ft-and-small-large | D8s_v5 | pass (957b0f11) | gorse-1m/i2i_absent_subset_server_us (us) | 2,012 | 5.23 | 32.8 |

Suite 64 against 1.2.2 and Redis 8.10.2 (`957b0f11`, `Standard_D8s_v5`, server time per call, us):

| row | v1.2.2 | 1.3.0 | Redis 8.10.2 |
|---|---:|---:|---:|
| `gorse-1m/i2i_absent_subset_server_us` | 2,012 | 5.23 | 32.8 |
| `gorse-1m/i2i_disjoint_category_server_us` | 1,994 | 11.2 | 34.7 |
| `gorse-1m/i2i_disjoint_subset_server_us` | 1,955 | 13.1 | 34.7 |
| `gorse-1m/rec_sort_server_us` | 952 | 512 | 597 |
| `gorse-1m/rec_hidden_sort_server_us` | 3,139 | 511 | 595 |
| `gorse-1m/rec_hidden_nosort_server_us` | 3,138 | 466 | 539 |
| `gorse-1m/u2u_match_server_us` | 3,250 | 551 | 575 |
| `gorse-1m/subset_sort_server_us` | 1,750 | 1,132 | 1,225 |
| `gorse-1m/subset_hidden_sort_server_us` | 4,190 | 1,130 | 1,236 |
| `gorse-1m/hidden_subset_sort_server_us` | 4,101 | 1,090 | 1,234 |

Every row returns the same number of hits on the three engines. Rows within 2% of their gate (pass) are listed in the README; they include `51-filtered-flat-knn/flat1536/big_c64_lookups_per_s` 792.3 against a floor of 788.6 and the `38-centrifuge-history/default` rows, which read 9 to 10% under their recorded values with the default worker count on 8 CPUs.

## 8. Release tests: smoke, soak, failover, operator

### Smoke: every published artifact

| Build | Result |
|---|---|
| [1.3.0](release-checks/smoke/README.md) | every artifact passes every check, on amd64 and arm64: 28 of 28 artifact runs (1,738 checks, 0 failed) across the 4 image variants (multi-arch and per-arch tags), 4 tarballs, `.deb` and `.rpm`. Per-artifact check counts equal the 1.2.0 run (59 / 63 / 62 / 66, `.deb` 59, `.rpm` 60). The `.rpm` installs on a clean `amazonlinux:2023` and on 5 other clean images. Extra checks 107 of 107 and lock/defaults checks 93 of 93 per architecture |
| 1.3.0 repo checks | `verify-published.sh` 16 of 16 and `replication_blackbox.sh` 19 of 19 on both architectures; `tests/e2e` against the published default image, RESP2 and RESP3: 1,175 passed, 65 skipped, 0 failed, on both architectures |
| 1.3.0 provenance | `SHA256SUMS.txt` matches all 16 files; signed build provenance verified for all 16 files and the 4 multi-arch images (20 of 20), commit `957b0f11` |

Hardware: `Standard_D4s_v5` (x64) and `Standard_D4ps_v5` (arm64), Central India, Ubuntu 24.04, Docker 29.1.3. Not covered by this run (the release's publish step adds them): Docker Hub images and digests, the apt and dnf repositories, GitHub Release assets and floating tags, crates.io, the Homebrew tap, the `1.3.0-src` tag, macOS. The e2e step starts the image with `enable-debug-command yes`, as the release workflow does.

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

## 9. Where KiviDB is behind

Each check's README says why.
- **Bare metal.** `SET` at pipeline 16 is 18.71M against 19.01M for 1.2.2 (-1.6%, every round of 1.3.0 under the lowest of 1.2.2) and against Garnet's 20.05M; with the default 30 workers it is 17.79M.
- **Azure D32s_v5 throughput.** Redis Cluster (32 primaries) is ahead at pipeline 16 (`GET` 6.01M, `SET` 5.94M against 5.70M and 5.46M) and on `SET` without pipelining (1.86M against 1.36M); Garnet is ahead on `GET` and `SET` at pipeline 16 (5.85M and 5.61M). Dragonfly stores 10M keys of 100 B in 133.8 bytes per key against 143.5.
- **Memory, 1.3.0 against 1.2.2.** RSS per key at 1M keys of 100 B is 4.6% higher (160.6 against 153.5) and 5.8% higher in the first million of the warefeats cell (157.6 against 149.0); from 5M keys on it is lower. The worst write during `BGSAVE` is 335 ms against 308 ms (+8.7%). The peak RSS while loading a 30M x 1 KB snapshot is 37.98 GiB against 37.05 GiB (+2.5%).
- **CPU per request.** Redis with io-threads 8 uses less server CPU per request than KiviDB at pipeline 1 (15.13 against 18.57 µs for `GET`, 14.44 against 18.99 for `SET`) and for `SET` at pipeline 16 (2.73 against 3.32). Against 1.2.2, 1.3.0's user-space CPU at pipeline 1 is higher (`SET` 4.40 against 3.84 µs) and its kernel CPU lower; the total is lower.
- **Idle CPU.** With 11M keys with TTLs 1.3.0 uses 8-10% more idle CPU than 1.2.2 (about 0.13 percentage points of one core).
- **Vector.** No row of 1.3.0 is below 1.2.2 by more than the pass spread. Redis and Dragonfly were not run.
- **Redis Tcl suite.** 8 failing tests on `io_uring` and 6 on `tokio`, all entries of the known-failures list; 1.2.2 has 5 and 3.
- **Release gate.** `38-centrifuge-history/default` reads 9 to 10% under its recorded values; the rows pass.

## 10. What is not covered

- **Garnet, Dragonfly and Redis on bare metal** were not run again for 1.3.0 (section 1 uses their 2026-11-10 numbers).
- **1 KB and 2 KB values, `MGET` and `MSET`, and data type throughput**: not measured yet for 1.3.0 (sections 1 and 2).
- **The cache test (#202)** and **soak**: not measured yet for 1.3.0.
- **Redis, Dragonfly and Valkey** did not run in the memory and vector checks; Valkey and Garnet appear only in the D32s_v5 throughput run.
- **The D32s_v5 throughput run** is a cloud VM whose network path caps the result; it does not rank the engines on cores.
- **Memory** is measured for string keys only; the memory check has no per-key figure for hashes, sets or sorted sets (the release gate has per-type rows, section 2).
- **Functional checks:** cargo test suites, container images, the `.deb`/`.rpm` packages and AArch64 builds were not run (the functional check ran on the release tarballs). The vector check ran on AArch64.
- **Operator:** the `-tls` image, TLS-enabled clusters, the AOF-off sharded cluster, an operator 0.6.1 upgrade and SIGSTOP of a replica were not run; data-dir check 2 with a leftover `/data/sub` and check 7 with a real kubelet Secret delay were not run.
- **Garnet** is not gated in the release gate (`GARNET_SERVER=none`).
