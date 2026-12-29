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

## Run again on `cb78c223`

1.3.0 against 1.2.2 on the final build, commit `cb78c223`, on 2026-12-15 (17:22-17:49 UTC): the published Linux x86_64 default binary and the published 1.2.2 binary, each with `--threads 32` and with its default worker count (30), `io_uring`, memtier_benchmark 2.5.2, 60 threads, 10 million keys of 100 B, 30 s per scenario, 3 rounds in the order of the recorded run. **Only KiviDB 1.3.0 and 1.2.2 ran. Dragonfly, Redis, Redis Cluster, Valkey and Garnet were not run again, and no number of this section is to be put next to their columns or next to the recorded KiviDB columns below.**

**This run has a different layout from the recorded one.** The recorded run is westus2, both VMs in one virtual network, private addresses. This run is centralindia, two `Standard_D32s_v5` in two resource groups reaching each other over public addresses (Xeon Platinum 8573C, Ubuntu 24.04, kernel 7.0.0-1017-azure). 1.2.2 itself reads 8-26% above its recorded values in this session (`GET` at pipeline 16 7.14M against 5.66M), so the recorded columns, and the other engines, are not comparable with this run. Compare 1.3.0 with 1.2.2 inside each session. The recorded run below stays as it is.

Median ops/s (range of the 3 rounds), both builds in the same session:

| scenario | 1.2.2 `--threads 32` | 1.3.0 `--threads 32` | change | 1.2.2 default (30) | 1.3.0 default (30) | change | spread |
|---|---:|---:|---:|---:|---:|---:|---:|
| GET, pipeline 16 | 7.14M (6.96M-7.17M) | 7.11M (7.06M-7.20M) | -0.4% | 7.10M (7.01M-7.11M) | 7.19M (6.98M-7.19M) | +1.2% | 2.9% / 3.0% |
| SET, pipeline 16 | 6.57M (6.47M-6.67M) | 6.69M (6.60M-6.82M) | +1.9% | 6.52M (6.44M-6.68M) | 6.64M (6.64M-6.73M) | +1.9% | 3.3% / 3.6% |
| GET, no pipelining | 1.47M (1.46M-1.47M) | 1.54M (1.53M-1.54M) | +5.1% | 1.44M (1.43M-1.44M) | 1.52M (1.51M-1.52M) | +5.0% | 1.1% / 1.1% |
| SET, no pipelining | 1.45M (1.44M-1.45M) | 1.52M (1.51M-1.52M) | +4.9% | 1.41M (1.41M-1.42M) | 1.49M (1.49M-1.50M) | +6.0% | 0.6% / 1.0% |

- The one row where 1.3.0 reads below 1.2.2 is `GET` at pipeline 16 with `--threads 32`: 7.11M against 7.14M (-0.4%, spread 2.9%). 1.3.0 is below 1.2.2 in round 1 (7.06M against 7.14M) and above it in rounds 2 and 3. No row is below 1.2.2 beyond the spread.
- Without pipelining every round of 1.3.0 is above every round of 1.2.2 (+4.9% to +6.0%). At pipeline 16 the differences are inside the spread.
- p99 latency in ms, 1.3.0 `--threads 32`: `GET` pipeline 16 1.031, `SET` pipeline 16 1.095, `GET` no pipelining 1.367, `SET` no pipelining 1.383; default workers 1.023, 1.111, 1.359, 1.431. 1.2.2 `--threads 32`: 1.039, 1.135, 1.495, 1.535; default workers 1.047, 1.143, 1.551, 1.543.
- Bytes per key after the load: 143.5 for all four configurations.
- CPU busy over the measurement windows (mean / max, server): 1.3.0 `--threads 32` 69.7 / 81.3 %, 1.3.0 default 69.1 / 80.7 %, 1.2.2 `--threads 32` 71.7 / 83.7 %, 1.2.2 default 71.3 / 83.3 %; load generator mean 71.2-72.6 %.
- Not run: the other engines, and the westus2 one-network layout of the recorded run.

Files, in `results-cb78c223/`: `tables.md` (with the per-round values and p50 / p99 / p99.9), `compare.md` (each row next to the recorded values), `all.csv`, `cpu.csv`, `env.txt` and `raw.tar.gz` (173 files, 0.7 MB: the memtier result files of the 12 runs in `raw/cr/results/`, the server `vmstat` in `raw/vm/`, the session and launch logs, `summary.json`; `kividb-1.3.0-default-r1` is 1.3.0 with the default worker count, round 1).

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

The JSON summaries are packed with the raw data: `summary.json` is `summary/summary.json` in `results/raw.tar.gz`.
