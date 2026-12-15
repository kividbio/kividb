# Core string benchmark: KiviDB 1.3.0 against 1.2.2, Redis, Redis Cluster, Valkey, Dragonfly and Garnet

GET and SET at 100 B, 1 KB and 2 KB, with and without pipelining, plus MGET and MSET of 10 keys,
GET throughput by pipeline depth, and server CPU per request split into user and kernel time.
Eight engine configurations ran one at a time on the same 32-vCPU arm64 server, measured from
two load generators at once. Every row has three rounds (two rows of Redis Cluster have one, see
[Redis Cluster](#redis-cluster)), with p50 / p99 / p99.9 and the CPU of the server and both load
generators. Run on 2026-12-14 on KiviDB 1.3.0, commit `957b0f11`, with the published arm64 binary.

This is the 1.2.0 method ([benchmarks/1.2.0/core](../../../1.2.0/core/README.md)) on new machines,
with one difference that matters for how to read the numbers: **the three VMs reach each other over
public addresses, not a private network in one placement group** (see [What differs from the 1.2.0
run](#what-differs-from-the-120-run)). The round trip is longer, so the 300-connection pipelined rows
stop at what 300 connections can keep in flight, not at what the server can do. Those rows are marked
`net`. Do not compare this run's absolute numbers with the 1.2.0 README's; compare engines with each
other and KiviDB 1.3.0 with 1.2.2, which ran in the same session.

## Run again on `cb78c223`

1.3.0 against 1.2.2 on the final build, commit `cb78c223` (the published arm64 binary, SHA-256 `e5347e6165919b09dc9ac8fecc59de7760b5d6650677ed8135682e8245f7d88a`), with the v1.2.2 release binary, on 2026-12-15. The harness is the one of the recorded run, unchanged: three rounds, one KiviDB variant after the other, `--threads 32` for both builds and the default worker count (30) for 1.3.0. Server `Standard_D32ps_v5`, two `Standard_D16ps_v5` load generators, Ubuntu 24.04.5 (kernel 7.0.0-1017-azure), memtier_benchmark 2.5.2, as in the recorded run. Only the three KiviDB variants ran: Redis, Redis Cluster, Valkey, Dragonfly and Garnet were not run again, so **no number of this section is to be put next to their columns of the recorded run below.**

**This session ran in swedencentral, the recorded run in centralindia** (centralindia had 94 of its 100 regional vCPUs in use by other groups at the start). The absolute numbers are higher here because the network path between the VMs is faster: the 1.2.2 binary itself reads 10.71M `GET` per second at pipeline 16 (100 B) against 6.05M in the recorded run, and 8.57M `SET` against 5.71M. The rows that the recorded run marks `net` are therefore not at the same limit. The recorded tables below stay as they are (commit `957b0f11`, with the other engines in the same session); compare 1.3.0 with 1.2.2 inside each session.

### 1.3.0 against 1.2.2 on `cb78c223`, `--threads 32`

Median of three rounds with [min - max]; both builds in the same session. *Beyond spread* = every round of 1.3.0 is above every round of 1.2.2 (`faster`) or below it (`below 1.2.2`); rows at the server's network interface are marked (NIC).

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

### The same, 1.3.0 with its default worker count (30)

| Row | 1.2.2 | 1.3.0 | Change | Beyond spread? | spread 1.3.0 / 1.2.2 | p99 ms, 1.2.2 -> 1.3.0 | server us/req, 1.2.2 -> 1.3.0 | limit (1.3.0) |
|---|---:|---:|---:|---|---:|---:|---:|---|
| 100 B GET p1 | 1.60M [1.58M - 1.67M] | 1.68M [1.67M - 1.70M] | +4.6% | no | 2.0% / 6.0% | 1.16 -> 1.08 | 19.66 -> 17.85 | client |
| 100 B GET p16 | 10.71M [10.70M - 10.80M] | 11.20M [11.10M - 11.27M] | +4.6% | faster | 1.5% / 0.9% | 0.86 -> 0.69 | 2.87 -> 2.64 | client |
| 100 B SET p1 | 1.64M [1.59M - 1.65M] | 1.67M [1.57M - 1.67M] | +1.3% | no | 6.0% / 3.5% | 1.13 -> 1.08 | 19.29 -> 18.06 | client |
| 100 B SET p16 | 8.57M [8.55M - 8.63M] | 8.73M [8.72M - 8.82M] | +1.9% | faster | 1.2% / 1.0% | 1.14 -> 0.97 | 3.43 -> 3.24 | - |
| 1 KB GET p1 | 1.57M [1.55M - 1.61M] | 1.61M [1.54M - 1.64M] | +2.8% | no (NIC) | 5.9% / 4.0% | 1.14 -> 1.11 | 20.32 -> 18.63 | client+nic |
| 1 KB GET p16 | 1.88M [1.87M - 1.88M] | 1.87M [1.87M - 1.87M] | -0.4% | below 1.2.2 | 0.1% / 0.5% | 7.36 -> 7.36 | 8.00 -> 7.73 | nic |
| 1 KB SET p1 | 1.55M [1.48M - 1.55M] | 1.56M [1.56M - 1.58M] | +0.8% | faster | 1.4% / 4.5% | 1.18 -> 1.14 | 20.45 -> 19.25 | client+nic |
| 1 KB SET p16 | 2.80M [2.79M - 2.80M] | 2.80M [2.79M - 2.82M] | -0.0% | no (NIC) | 0.9% / 0.2% | 7.07 -> 7.13 | 6.06 -> 6.19 | nic |
| 2 KB GET p1 | 922K [920K - 924K] | 922K [919K - 923K] | -0.1% | no (NIC) | 0.4% / 0.5% | 2.78 -> 2.73 | 28.11 -> 27.21 | nic |
| 2 KB GET p16 | 949K [944K - 956K] | 951K [941K - 980K] | +0.2% | no (NIC) | 4.1% / 1.3% | 9.21 -> 9.15 | 14.16 -> 13.83 | nic |
| 2 KB SET p1 | 1.26M [1.23M - 1.27M] | 1.27M [1.26M - 1.31M] | +1.6% | no (NIC) | 3.8% / 3.0% | 1.55 -> 1.50 | 25.14 -> 23.74 | client+nic |
| 2 KB SET p16 | 1.43M [1.43M - 1.43M] | 1.43M [1.43M - 1.43M] | +0.0% | no (NIC) | 0.0% / 0.0% | 9.15 -> 9.15 | 9.06 -> 9.13 | nic |
| 100 B MGET10 p1 | 1.20M [1.16M - 1.20M] | 1.19M [1.17M - 1.19M] | -0.6% | no | 1.9% / 3.7% | 1.42 -> 1.45 | 26.67 -> 25.43 | client |
| 100 B MSET10 p1 | 591K [584K - 597K] | 600K [594K - 604K] | +1.6% | no | 1.6% / 2.2% | 2.99 -> 2.73 | 53.57 -> 49.97 | - |
| GET p1 (300 conn) 100 B | 1.18M [1.17M - 1.19M] | 1.21M [1.21M - 1.22M] | +2.5% | faster | 1.0% / 1.4% | 0.51 -> 0.46 | 24.00 -> 22.79 | - |
| GET p4 (300 conn) 100 B | 4.17M [4.13M - 4.23M] | 4.34M [4.33M - 4.35M] | +4.3% | faster | 0.6% / 2.4% | 0.60 -> 0.51 | 7.13 -> 6.58 | - |
| GET p64 (300 conn) 100 B | 17.45M [17.38M - 17.46M] | 17.16M [16.91M - 17.32M] | -1.6% | below 1.2.2 | 2.4% / 0.5% | 1.61 -> 1.61 | 1.83 -> 1.76 | client+nic |

### What the re-run shows

- **`--threads 32`**: no row is below 1.2.2 beyond the round-to-round spread. Six rows are faster beyond it: 100 B `GET` at pipeline 16 (+4.7%, 11.21M against 10.71M), 100 B `SET` at pipeline 16 (+2.5%), 2 KB `SET` at pipeline 1 (+2.2%), `MSET` of 10 keys (+4.1%), and `GET` at depth 1 and 4 with 300 connections (+2.3%, +3.9%). `GET` at depth 64 reads 17.46M against 17.45M. Server CPU per request is lower or equal on every row.
- **Default worker count**: two rows are below 1.2.2 beyond the spread: 1 KB `GET` at pipeline 16 (1.87M against 1.88M, -0.4%, at the network interface) and `GET` at depth 64 (17.16M against 17.45M, -1.6%; the three rounds read 16.91M to 17.32M; the limit is the load generators and the NIC). The other rows are level or ahead (100 B `GET` at pipeline 16 +4.6%).
- **Against the recorded 1.3.0 values** (`compare.md`): the rows that sit at the network interface in both sessions (1 KB and 2 KB pipelined, 2 KB `GET` at pipeline 1) read 0.3-1.8% below the recorded numbers; the other rows read higher in this session for 1.2.2 as well (1.2.2 itself reads 15-21% above its recorded values on the pipeline-1 rows: 100 B and 1 KB values, 2 KB `SET`, `MGET`).

Files: [results-cb78c223/](results-cb78c223/): `tables.md` (the layout of the recorded tables; the rows of the engines that did not run are empty), `compare.md` and `compare.csv` (each row against the recorded 1.3.0 and 1.2.2 values), `summary.csv`, `runs.csv`, `env.txt`, `launch.log`, `charts/`, and `raw.tar.gz` (every raw file of the three rounds).

## Summary

- **1.3.0 against 1.2.2** (three alternating rounds each, same machines, same session, both with
  `--threads 32`): no row is slower beyond the run-to-run spread.
  - 100 B: GET p1 +2.9%, GET p16 +0.9%, SET p1 +4.0%, SET p16 +2.5%.
  - 1 KB: GET p1 +4.0%, SET p1 +3.8%. 2 KB SET p1 +12.6%. The pipelined 1 KB and 2 KB rows are at the NIC for both.
  - MGET of 10 keys +12.4% (1.11M against 988K commands/s), MSET of 10 keys +3.9% (591K against 569K).
  - GET at pipeline depth 64: 16.3M against 16.0M (+1.9%). Server CPU per GET at pipeline 1 is 20.9 µs against 22.0 µs, the difference all in kernel time (16.6 against 18.0 µs).
- **Default worker count against `--threads 32`**: the same within the spread on every row. The default (30 workers on this server) is not a handicap on 32 cores here.
- **Without pipelining** at 100 B, KiviDB (1.43M GET, 1.42M SET) uses up the two load generators (90% CPU), so those rows are a floor. Dragonfly does 1.30M and 1.29M, Garnet 1.02M and 1.00M, Redis 686K and 642K, Valkey 595K and 420K.
- **Pipelined 100 B at 300 connections** (depth 16): KiviDB 6.10M GET and 5.86M SET, Garnet 6.04M and 6.22M, Redis Cluster 5.58M GET (client-bound), Dragonfly 4.62M and 4.28M, Redis 1.27M and 1.13M, Valkey 1.20M and 716K. KiviDB and Garnet are both limited by the network path here (`net`): at depth 64 the same 300 connections carry 16.3M (KiviDB) and 17.5M (Garnet) GETs/s, both limited by the load generators and the NIC. KiviDB's p99 at depth 16 is 1.03 ms (GET) against Garnet's 1.35 ms.
- **1 KB and 2 KB values with pipelining**: every fast engine stops at the server's 16 Gbps NIC (about 1.89M GET/s at 1 KB, 0.96M at 2 KB). Those rows compare latency and CPU, not throughput.
- **MGET of 10 keys**: KiviDB 1.11M commands/s (client-bound), Garnet 762K, Dragonfly 571K. **MSET of 10 keys**: Garnet 711K, KiviDB 591K, Dragonfly 543K. KiviDB's MSET p99 is 3.29 ms against Garnet's 5.70 ms; Garnet's p50 is lower (1.28 against 2.01 ms).
- **Where the CPU goes** ([I/O batching or command execution?](#io-batching-or-command-execution)): at pipeline 1 about four fifths of KiviDB's server CPU per request is kernel time (16.6 of 20.9 µs); at depth 64 it is 0.79 of 1.94 µs.

![100 B throughput](charts/throughput-100.png)

## Hardware and setup

| | |
|---|---|
| Cloud | Azure, centralindia. Three VMs from the VM helper, no proximity placement group. |
| Server | `Standard_D32ps_v5`: 32 vCPU Ampere Altra (Neoverse-N1), 128 GB, 16 Gbps network |
| Load generators | 2 × `Standard_D16ps_v5`: 16 vCPU, 64 GB, 12.5 Gbps each |
| OS | Ubuntu 24.04.5 LTS arm64, kernel 7.0.0-1017-azure (the same as the 1.2.0 run) |
| Load tool | memtier_benchmark 2.5.2 (built from its tag by `setup-client.sh`) |
| Network path | public addresses of the VMs, inside the one region; each VM's security group admits only the other two VMs |

## What differs from the 1.2.0 run

- **Region**: centralindia, not eastasia. The VM image that the VM helper uses exists only in centralindia and swedencentral, and the data-types run held swedencentral's quota.
- **Network path**: the helper creates one resource group, virtual network and security group per VM, so the VMs have no private link and no placement group. The load generators connect to the server's public address, and the server accepts connections only from the two load generators' addresses (each VM's security group names the others). The addresses are not recorded in this tree.
  - Round trip: `ping` between a load generator and the server shows 1.0 to 1.7 ms. Memtier's own latency for a one-request round trip is 0.8 ms at the median at 1,200 connections, against 0.68 ms in the 1.2.0 run.
  - **Rows with 300 connections and a pipeline cannot show the server's limit**: 300 connections × depth 16 keep at most 4,800 requests in flight, which at this latency is about 6M requests/s whatever the server can do. Those rows (and the depth-4 row) are marked `net` when the server was below 85% busy, the clients below 90%, and the engine served more than 1.2 times as many GETs at depth 64 as at depth 16. The depth-64 row shows what the engine does when the requests in flight are not the limit.
  - The segments retransmitted over the whole run were 0.13% on the server (11.1M of 8.5G) and 0.18% on a load generator (8.7M of 4.8G). SYN retransmissions were seen while memtier opened Redis Cluster's thousands of connections (below).
- **Accelerated networking**: the VM helper's network interfaces report accelerated networking as off, while the guest shows the virtual function. The 1.2.0 run created its interfaces with it on.
- **Image**: the VMs come from a prepared Ubuntu 24.04.5 image (kernel 7.0.0-1017-azure) with the harness's engines installed on top. The image's per-user open-file limit (65,535) was raised to 1,000,000 as `setup-server.sh` of 1.2.0 did.
- **KiviDB**: both builds are the published default-variant arm64 binaries, not built on the VM. 1.3.0 is the release artifact of commit `957b0f11` (SHA-256 `3652a95b0bbaa049986bf52e8a65983b5e93b1c2fc32376c13363a4f54599855`); 1.2.2 is the v1.2.2 release asset, checked against its `SHA256SUMS.txt`. Both run with `--threads 32`, the server's vCPU count; 1.3.0 also runs with its default worker count as a separate row.
- **io-threads**: Redis and Valkey use 24, as in 1.2.0; the sweep was not repeated (same VM size, CPU and kernel).
- **Rounds**: three, not interleaved in one pass. The first attempt at round 1 was stopped when Redis Cluster would not finish (see below), after the three KiviDB builds and Redis had completed round 1; round 1 of Redis Cluster, Valkey, Dragonfly and Garnet was run next, then rounds 2 and 3 with all eight in turn. [results/raw.tar.gz](results/raw.tar.gz) holds both suite logs.

## Engines and flags

Every engine runs alone on the server, on all 32 vCPUs, with persistence off and no memory limit. The exact command lines and versions are in `results/launch.log` inside [results/raw.tar.gz](results/raw.tar.gz).

| Engine | Version | Command (beyond `--port 6379 --bind 0.0.0.0`) | Threads |
|---|---|---|---|
| KiviDB 1.3.0 | commit `957b0f11`, default variant | `--threads 32` | 32 workers (every vCPU), io_uring |
| KiviDB 1.3.0, default workers | same binary | none | 30 workers (vCPUs − 2), io_uring |
| KiviDB 1.2.2 | release binary `kividb-linux-aarch64` | `--threads 32` | 32 workers, io_uring |
| Redis | 8.10.3, from its release tag, plain `make` | `--save "" --appendonly no --protected-mode no --io-threads 24` | 1 command thread + I/O threads |
| Redis Cluster | 8.10.3 | 32 primaries on ports 7000-7031, no replicas, `--cluster-enabled yes`, same persistence flags | 32 single-threaded shards |
| Valkey | 9.1.3 (project's noble arm64 package) | `--save "" --appendonly no --protected-mode no --io-threads 24` | 1 command thread + I/O threads |
| Dragonfly | 2.0.2 release binary | `--dbfilename "" --logtostderr` | defaults: one proactor thread per vCPU |
| Garnet | 2.2.5 release package on .NET 10.0.16 | `--index 1g --memory 64g` | defaults (.NET thread pool) |

Garnet's default log memory (16 GB) cannot hold 10M × 2 KB without its disk tier, so it is raised to 64 GB; the hash index is sized for 10M keys. KiviDB has no scheduled snapshots and the AOF is off by default.

## Method

As in 1.2.0. Each engine loads 10M keys of the value size (both generators write half each), runs a 5 s warm-up, then each scenario for 20 s from both load generators at once: pipeline 1 with 2 × 15 threads × 40 connections (1,200), pipeline 16 with 2 × 15 × 10 (300). Keys are drawn at random over the whole 10M with a distinct seed per generator. Throughput is the sum of the two generators; p50, p99 and p99.9 come from the two generators' latency histograms merged (HdrHistogram, exact). *Server CPU* is the share of all 32 vCPUs busy in the middle 12 s of the run, split into user and kernel (system plus softirq) time; *Client CPU* is the busier of the two load generators. *Limit*: `client` = a load generator was at 90% CPU or more, so the number is a floor; `nic` = the server's network interface carried 85% or more of its 2,000 MB/s; `net` = the network path, as defined above. Tables show the median of three rounds with min-max.

## Redis Cluster

Redis Cluster 8.10.3 (32 primaries) ran with memtier's cluster mode, which opens one socket per shard per connection (4,800 sockets per load generator at 300 connections, 19,200 at 1,200). Over the public path between the VMs, runs of that size often did not finish: memtier waited for a few connections that never answered. What was done:

- The load, each measured run and its retry: a load that leaves fewer than 99.9% of the keys, or a run in which either generator printed no totals, is run again, up to three times (`run-suite.sh`). The nodes announce the server's public address as their hostname so that the load generators can follow redirects.
- **The pipeline-1 scenarios (1,200 connections, 38,400 sockets in all) were not run for Redis Cluster**; it has no rows for them in the tables. Its depth-1 value in the by-depth tables is the 300-connection sweep row, which did finish.
- Two rows have one round instead of three because the other two rounds did not finish after three attempts: 1 KB and 2 KB SET at pipeline 16. The 100 B SET at pipeline 16 finished in no round and has no row.
- Redis Cluster's numbers in this run are otherwise comparable with the 1.2.0 run (5.58M GET at depth 16 against 5.70M, client-bound in both).

## Results

Median of three rounds from two load generators at once. Latency is p50 / p99 / p99.9 in ms from the two generators' histograms merged. *Server CPU* is the share of the server's cores busy; *Client CPU* is the busier load generator. *Limit* is defined under [Method](#method). Rows without a limit were limited by the server (or by an engine's own threads).

### 100 B values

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


### 1 KB values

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


### 2 KB values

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


### MGET and MSET of 10 keys, 100 B, pipeline 1 (commands/s; keys/s is ten times that)

| Engine | MGET10 | p50 / p99 / p99.9 ms | MSET10 | p50 / p99 / p99.9 ms | Client CPU (MGET / MSET) | Limit (MGET / MSET) |
|---|---:|---:|---:|---:|---:|---|
| KiviDB 1.3.0, --threads 32 | 1.11M | 1.05 / 1.74 / 4.05 | 591K | 2.01 / 3.29 / 5.89 | 91% / 65% | client / - |
| KiviDB 1.3.0, default workers (30) | 1.07M | 1.09 / 1.80 / 3.95 | 583K | 2.05 / 3.09 / 5.54 | 90% / 64% | client / - |
| KiviDB 1.2.2, --threads 32 | 988K | 1.19 / 1.92 / 4.38 | 569K | 2.10 / 3.41 / 5.89 | 87% / 64% | - / - |
| Garnet 2.2.5 | 762K | 1.25 / 5.63 / 9.54 | 711K | 1.28 / 5.70 / 8.64 | 77% / 76% | - / - |
| Dragonfly 2.0.2 | 571K | 2.05 / 3.55 / 9.92 | 543K | 2.14 / 4.22 / 6.66 | 64% / 63% | - / - |
| Redis 8.10.3, io-threads 24 | 131K | 9.21 / 12.03 / 18.43 | 144K | 8.32 / 11.13 / 16.64 | 20% / 22% | - / - |
| Valkey 9.1.3, io-threads 24 | 146K | 8.26 / 9.34 / 9.73 | 94K | 12.93 / 15.49 / 17.66 | 22% / 14% | - / - |


## I/O batching or command execution?

The same GET at 100 B, 300 connections, at four pipeline depths, with the server's CPU per request split into user and kernel time (CPU time of all 32 vCPUs divided by requests served). A request costs about 39 µs of server CPU at depth 1 for KiviDB, almost all of it kernel time spent on the network (31 µs); at depth 64 it costs 1.9 µs, of which 1.15 µs is user time. So the engines differ at depth 1 in how much kernel work each request causes, and at depth 64 in how much command work it takes. `net`, `client` and `nic` are defined under [Method](#method) and [What differs](#what-differs-from-the-120-run).

### GET throughput by pipeline depth, 100 B, 300 connections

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


### Server CPU per request, GET 100 B, 300 connections (µs, total (user / kernel))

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


![GET throughput by pipeline depth](charts/pipeline-depth.png)

### Server CPU per request, 100 B (µs, total (user / kernel))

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


## 1.3.0 against 1.2.2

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

## Charts

- [throughput-100.svg](charts/throughput-100.svg), [throughput-1024.svg](svg.tar.gz), [throughput-2048.svg](svg.tar.gz): GET and SET, pipeline 1 and 16, median with min-max whiskers; hatched bars are rows with a limit.
- [multikey.svg](svg.tar.gz): MGET and MSET of 10 keys.
- [latency-100.svg](svg.tar.gz), [latency-1024.svg](svg.tar.gz), [latency-2048.svg](svg.tar.gz): p50, p99 and p99.9 per engine.
- [pipeline-depth.svg](charts/pipeline-depth.svg): GET throughput by pipeline depth.
- [against-1.2.2.svg](charts/against-1.2.2.svg): every round of 1.3.0 and 1.2.2 as a share of 1.2.2's median.

![1.3.0 against 1.2.2](charts/against-1.2.2.png)

## Caveats

- The 300-connection pipelined 100 B rows (`net`) are bounded by requests in flight over this network path; see [What differs](#what-differs-from-the-120-run). Use the depth-64 row for what an engine does when that is not the limit, and expect a private network in one placement group to give higher numbers for every engine that is not limited by its own threads.
- At 1 KB and 2 KB with pipelining every fast engine is at the server's 16 Gbps NIC, so throughput is equal and the rows compare latency and CPU.
- Pipeline-1 rows of KiviDB, Dragonfly and Redis Cluster are at or near 90% load-generator CPU (`client`): a floor, not a ceiling.
- Redis Cluster has no pipeline-1 rows and two single-round rows (see [Redis Cluster](#redis-cluster)).
- Three rounds per row; min-max is shown, so a difference smaller than the spread is not a result.

## Reproduce

The harness is in [harness/](harness/README.md): `create-vms.sh`, `setup-server.sh`, `setup-client.sh`, `fetch-kividb.sh`, `engine.sh`, `sample.sh`, `run-suite.sh`, `run-all.sh`, and `summarize.py`, `tables.py`, `charts.py`. All raw output (memtier JSON and histograms, CPU samples, suite logs, launch log) and the summary (`runs.csv`, `summary.csv`, `summary.json`) are in [results/raw.tar.gz](results/raw.tar.gz).

The charts and flamegraphs linked on this page that are not shown inline are packed, under their own file names, in [core/svg.tar.gz](svg.tar.gz).

The charts shown on this page are PNG files; their SVG sources are in `svg.tar.gz` of this folder.
