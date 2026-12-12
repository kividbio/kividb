# 1.3.0 throughput on Azure D32s_v5 (not bare metal)

**This is a cloud VM run, not the bare-metal benchmark, and not a headline number.** It runs one Azure `Standard_D32s_v5` server and
one `Standard_D32s_v5` load-generator VM in the same region and virtual network. The result is capped by the virtual machine's
network path (see "What the table measures"), so it does not rank the engines on cores and is not comparable with a bare-metal run.

Every engine gets every core: the server process is pinned to the 32 vCPUs (`taskset -c 0-31`) and each engine that has a thread
setting runs with threads equal to the core count. KiviDB runs twice, with its default worker count (30 on 32 vCPUs: the
available CPUs minus two) and with `--threads 32`. Both builds, 1.3.0 and 1.2.2, run on the same machines in the same rounds.

| engine | version | thread setting |
|---|---|---|
| KiviDB 1.3.0 | published Linux x86_64 default build | `--threads 32`, and the default (30) |
| KiviDB 1.2.2 | published Linux x86_64 default build | `--threads 32`, and the default (30) |
| Dragonfly | 2.0.2 | 32 proactor threads |
| Redis | 8.10.3 (built from source) | `io-threads 32` |
| Redis Cluster | 8.10.3 | 32 primaries on one host, one per core |
| Valkey | 9.1.3 | `io-threads 32` |
| Garnet | 2.2.5 | its own thread pool |

## Method

- Server and client: `Standard_D32s_v5`, Ubuntu 24.04, kernel 7.0 (azure), westus2, same virtual network, private addresses.
- Load: memtier_benchmark 2.5.2, 60 threads, 10 million keys of 100 bytes, 30 s per scenario, pipeline 16 (300 connections)
  and pipeline 1 (1,200 connections), `GET` and `SET`.
- 3 rounds, every engine once per round, order reversed in the middle round. Tables show the median of the rounds with the range.
- `harness/` holds the setup scripts, the matrix driver (`run-session.sh`), the aggregator and the chart script.

## Results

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

Bytes per key after the load (10M keys of 100 B): KiviDB 143.5 (both builds), Dragonfly 133.8, Redis 178.0, Redis Cluster 183.3,
Valkey 167.0; Garnet does not report it. CPU busy over the measurement windows (client mean / server mean): KiviDB 1.3.0
`--threads 32` 69% / 63%, 1.2.2 69% / 65%, Dragonfly 66% / 100%, Redis Cluster 93% / 63%. All rows, the per-round values, p50 and
p99.9: `results/tables.md`, `all.csv`, `cpu.csv`, `summary.json`; chart: `results/ops.svg`.

## What the table measures

At pipeline 16 the engines at the top (KiviDB, Garnet, Redis Cluster) land within 10% of each other at 5.5-6.0M ops/s while neither
the KiviDB server (about 63% busy) nor the load generator (about 69% busy) is saturated, which points to a per-VM
network limit (not measured separately here). The top of this table therefore says that these engines can fill the virtual network path of a D32s_v5, not how
they rank on cores; a bare-metal run is the one that separates them. Where the network is not the limit,
Dragonfly is CPU-bound (server 100% busy) and runs at 4.8M ops/s, and Redis (single command thread with 32 I/O threads) and
Valkey are limited by their command thread. Redis Cluster at pipeline 16 shows 18 ms p50: 32 primaries on one host share the
same 32 cores with the load.

## One measurement against 1.2.2

Run on D4s_v5 VMs with the functional checks (`../functional/`, section "Expiry"), `io_uring`, same VM for both builds:

| measurement | 1.3.0 | 1.2.2 | difference |
|---|---:|---:|---:|
| idle CPU, 11M keys with TTLs, % of one core (mean of 3) | 1.45 | 1.32 | +9% |

`tokio` model: idle CPU 1.583 against 1.467 (+8%).

## Files

- `harness/` setup, run and aggregation scripts; `run-session.sh` drives the three rounds from a workstation over SSH.
- `results/tables.md`, `results/ops.svg`, `results/ops.png`, `all.csv`, `cpu.csv`, `summary.json`.
- `results/raw.tar.gz` the memtier result files, the server-side `vmstat`, the run logs.

## Teardown

Both virtual machines of this run were in one resource group, deleted after the run; `az group exists` returns false for it.
