# 1.3.0 release checks

Index of the release checks of KiviDB 1.3.0. The release build is commit `cb78c223`. Checks that ran on earlier commits say so: `957b0f11`, and `d013eed5`, whose only source change to `957b0f11` is one search filter-set commit (`3e3a0c40`: `src/vector/postings.rs` and `src/commands/search.rs`) plus the version line. Every check compares 1.3.0 with the published 1.2.2 on the same machines. The full report is [../REPORT.md](../REPORT.md).

| check | verdict | commit | machines | directory |
|---|---|---|---|---|
| Release gate (64 suites) | pass, all 64 | `cb78c223` (earlier runs: `d013eed5`, `957b0f11`) | D4s_v5, D8s_v5 | [regressions](regressions/README.md), results in [../regressions/results](../regressions/results) (`release-1.3.0-cb78c223-*`) |
| Recorded gains and binary smoke | every recorded gain reads the same | `cb78c223` | D8s_v5, D4s_v5, D4ps_v5 | [gains](gains/README.md) |
| AWS bare metal (headline throughput) | 100 B `GET` and `SET` at pipeline 16: -1.0% and -1.7% against 1.2.2 over 12 rounds; level without pipelining | `cb78c223` (first run: `957b0f11`) | 2 x c7gn.metal | [baremetal](baremetal/README.md), [results-cb78c223](baremetal/results-cb78c223/session1-tables.md) |
| Core strings on arm64 | `--threads 32`: no row below 1.2.2 beyond the spread; default workers: 2 rows below (-0.4%, -1.6%) | `957b0f11` (with the other engines); `cb78c223` (1.3.0 and 1.2.2 only, swedencentral) | D32ps_v5 + 2 x D16ps_v5 (arm64) | [core](core/README.md), [results-cb78c223](core/results-cb78c223/compare.md) |
| Profiling | instructions per command within 0.1-1.4% of the recorded values; CPU per request 4.5-5.8% below 1.2.2 at pipeline 16 and for `SET`; `GET` without pipelining +5.0% against the recorded value | `957b0f11`, `cb78c223` | D16ps_v5 + D16ps_v5 (arm64) | [profiling](profiling/README.md), [results-cb78c223](profiling/results-cb78c223/compare.md) |
| Functional | pass | `d013eed5`; run again on `cb78c223` (reshard 28.6-35.8 s, three above 33 s) | D4s_v5, D16s_v5 | [functional](functional/README.md) |
| Operator on AKS | pass | `d013eed5` (engine), operator master `5f6ab4f`; run again on `cb78c223` with operator 0.7.1 and master (0 not found) | AKS, 4 x D4s_v5 | [operator-aks](operator-aks/README.md) |
| Memory and snapshots | pass | `d013eed5` | E32ds_v5 + D32ls_v5 | [memory](memory/README.md) |
| Vector search | pass | `957b0f11`; run again on `cb78c223` (default rows -0.8 % to +5.5 %, recall equal) | D32ps_v5 + D16ps_v5 (arm64) | [vector](vector/README.md), [results-cb78c223/tables.md](vector/results-cb78c223/tables.md) |
| Data types (lists, hashes, sets, sorted sets, counters) | measured; none behind 1.2.2 beyond the spread | `957b0f11`, lists and sorted sets `cb78c223` | D32ps_v5 + 2 x D16ps_v5 (arm64) | [datatypes](datatypes/README.md) |
| Azure D32s_v5 throughput | cloud VM, network-capped; not a headline number | `d013eed5` | D32s_v5 + D32s_v5 | [azure-d32](azure-d32/README.md) |

## Release gate

On `cb78c223` (2026-12-15) all 64 suites pass in three runs, with no suite run twice: `Standard_D4s_v5` (42 suites, 1,013 metrics), `Standard_D8s_v5` (18 suites, 580 metrics) and `Standard_D8s_v5` (suites 34, 42, 43, 46; 305 metrics). The paragraphs below describe the earlier runs.

64 suites, run on the published 1.3.0 binaries against 1.2.2's release tarball and Redis 8.10.2 in the same session. 63 of 64 suites pass on `d013eed5`; suite 60 (instruction counts) reads four search rows 3.5 to 4.3% above its recorded value. On `957b0f11` the 13 suites whose workload uses `FT.*`, `VADD` or `VSIM` (08, 09, 10, 12, 26, 28, 33, 41, 44, 45, 51, 60, 64) all pass, including those four rows. Machines: `Standard_D4s_v5` (1,013 metrics) and `Standard_D8s_v5` (991 metrics) for the first run; 110, 124 and 187 metrics on three VMs for the second. Suites 22, 30 and 43 pass on their re-run. Directory: [regressions](regressions/README.md).

## Functional

Every area passes: Redis Tcl suite 2694/8 (`io_uring`) and 2696/6 (`tokio`) against 2698/5 and 2700/3 on 1.2.2, all failures listed in the known-failures file; persistence 47 of 47 in 12 runs; power loss with `appendfsync always` 0 of 110,612 acknowledged writes not found (7 rounds); snapshot, AOF and full sync across versions 13 of 13 equal; 0 master/replica differences in every replication scenario; cluster reshard of 1,200 slots 27.2-28.9 s against 37.5-42.3 s on 1.2.2. Machines: `Standard_D4s_v5` (Tcl, persistence, power loss, expiry, snapshot), `Standard_D16s_v5` (replication, cluster). On `cb78c223` (2026-12-15) the same areas ran again next to 1.2.2: Tcl 2694/8 and 2696/6, persistence 47 of 47 in 8 runs, power cut 0 of 93,102, 13 of 13 snapshot, AOF and full-sync checks from 1.2.2 and from 1.2.1, 0 master/replica differences, cluster reshard 28.6-35.8 s (three of 12 above 33 s), idle CPU 1.45-1.50 and 1.53-1.57; writes acknowledged without WAIT can be absent on the promoted node after a `kill -9` (0-2 per plain-SET run). Tables: [results-cb78c223](functional/results-cb78c223/tables.md). Directory: [functional](functional/README.md).

## Operator on AKS

The published 1.3.0 engine images, upgraded from 1.2.2 under load, then switchovers, forced deletes, kills, a frozen master, drains, password changes, a bad config, reshards 3 -> 4 -> 3 (twice), backup and restore: 28 scenarios, 0 acknowledged writes not found of 4,439,229 read back; replicated switchover holds writes 35-44 ms; every upgrade, rollout and reshard finishes with 0 errors. The data-dir hold: 6 checks pass, check 3 passes with one sub-check that differs from the documentation, check 7 is partly run. Cluster: AKS 1.36.6, 4 x `Standard_D4s_v5`, centralindia. On `cb78c223` (2026-12-15) the list ran again with operator 0.7.1 and with operator master `5f6ab4f`: 0 acknowledged writes not found in both passes (final read-back 3,066,671 / 3,149,249 and 2,628,393 / 2,915,193 keys), 57 image-variant checks pass in each, the first reshard of the master pass takes 175 s against 60 s. Tables: [results-cb78c223](operator-aks/results-cb78c223/tables.md). Directory: [operator-aks](operator-aks/README.md).

## Memory and snapshots

1.3.0 and 1.2.2 have the same `used_memory` (146.9 B/key at 1M keys of 100 B); RSS per key at 50M keys is 140.4 against 140.7 bytes; `BGSAVE` of 30M x 1 KB adds 1.51 GiB against 1.53 GiB with a worst write of 335 ms against 308 ms; a 30M x 1 KB snapshot loads in 85.6 s against 90.5 s; 0 keys are evicted during a `BGSAVE` at `maxmemory` (issue #284). RSS per key at 1M keys is 4.6% higher on 1.3.0 (160.6 against 153.5). Machines: `Standard_E32ds_v5` (251 GiB) server and `Standard_D32ls_v5` client, swedencentral. Directory: [memory](memory/README.md).

## Vector search

No row of 1.3.0 is below 1.2.2 by more than the pass spread. At 100 clients, ef 128: h-and-m 4,499 q/s against 4,388, dbpedia-100K 10,411 against 9,980, glove-25 50,698 against 33,825, dbpedia-1M 6,582 against 6,219. dbpedia-1M ingest takes 163.7 s against 232.2 s; RSS 45 s after deleting every vector is 0.18 GiB against 10.61 GiB. Recall differs by at most 0.0012 between the builds. Redis and Dragonfly were not run. Machines: `Standard_D32ps_v5` (32 vCPU arm64) server, `Standard_D16ps_v5` client, swedencentral. Directory: [vector](vector/README.md).

## Data types

[datatypes](datatypes/README.md): eleven commands on lists, hashes, sets, sorted sets and counters, 100 B and 2 KB values, pipeline 1 and 16, against 1.2.2, Redis 8.10.3, Valkey 9.1.3, Dragonfly 2.0.2, Redis Cluster and kvrocks, on arm64 VMs of the same sizes as the core run. 39 of 42 rows against 1.2.2 are within the spread and 3 are ahead; none is behind. LPUSH with 2 KB values is 1.78M ops/s at pipeline 16 against 1.81M for 1.2.2; ZADD at 100 B and pipeline 16 is 4.09M against 3.75M. Memory of 100k keys of 10 members: sorted sets of 100 B members take 193 MiB against 217 for 1.2.2 (Redis 250), lists 110 against 151, and sorted sets of 2 KB members take 2105 MiB against 2069. The lists and sorted sets are measured on the final 1.3.0 build, the other rows on `957b0f11`, with eight control rows measured on both within the spreads.

## AWS bare metal

[baremetal](baremetal/README.md): two `c7gn.metal`, the server confined to 32 cores, 10M keys of 100 B. On `cb78c223` (2026-12-15, two sessions, 12 rounds per build, `--threads 32`): `GET` at pipeline 16 21.51M ops/s against 21.72M for 1.2.2 (-1.0%), `SET` at pipeline 16 18.69M against 19.01M (-1.7%, 1.3.0 ahead in 1 of 8 alternating rounds); without pipelining 3.23M and 3.37M against 3.23M and 3.33M; p99 at pipeline 16 0.363 ms and 0.447 ms against 0.355 ms and 0.423 ms. With the default 30 workers (session 1): 21.04M and 17.75M. The first run on `957b0f11` (4 rounds, 2026-12-14) read 21.88M against 21.46M (+2.0%) and 18.71M against 19.01M (-1.6%).

## Profiling

[profiling](profiling/README.md): where the server CPU goes at pipeline 1 and 16, `GET` and `SET`, with `perf` and callgrind, 1.3.0 against 1.2.2 and Redis 8.10.3 on `Standard_D16ps_v5` (arm64). On `cb78c223` (2026-12-15) the instruction counts are within 0.1-1.4% of the recorded `957b0f11` values (`GET-100` 3,140 against 3,156), CPU per request at pipeline 16 and for `SET` is 4.5-5.8% below 1.2.2 of the same session, and `GET` without pipelining with `--threads 16` is 19.50 µs against 18.57 recorded (+5.0%) with 0.95 system calls per request against 0.55 for 1.2.2 (a follow-up with 2 rounds per build is in the README).

## Azure D32s_v5 throughput

[core](core/README.md): arm64 cloud VMs (one `Standard_D32ps_v5` server, two `Standard_D16ps_v5` load generators, public addresses), 100 B, 1 KB and 2 KB values, `MGET` and `MSET` of 10 keys, pipeline depth 1 to 64 and server CPU per request, 3 rounds, against 1.2.2, Garnet, Dragonfly, Redis, Redis Cluster and Valkey. 1.3.0 against 1.2.2: `GET` +2.9% and `SET` +4.0% at pipeline 1 (100 B), `MGET` +12.4%, `MSET` +3.9%, 2 KB `SET` at pipeline 1 +12.6%; no row below 1.2.2 beyond the spread. Run again on `cb78c223` with 1.2.2 in swedencentral (2026-12-15; faster network path, so its absolute numbers stand apart from the recorded tables): no row below 1.2.2 beyond the spread with `--threads 32`; with the default 30 workers `GET` at depth 64 is 17.16M against 17.45M (-1.6%) and 1 KB `GET` at pipeline 16 1.87M against 1.88M (-0.4%).

A cloud VM run: one `Standard_D32s_v5` server and one `Standard_D32s_v5` load generator in westus2, 10M keys of 100 B, memtier_benchmark 60 threads, 3 rounds. The network path of the VM caps the result, so it does not rank the engines on cores and is not a bare-metal or headline number. `GET` at pipeline 16: 5.70M ops/s on 1.3.0 (`--threads 32`), 5.66M on 1.2.2, 6.01M on Redis Cluster, 5.85M on Garnet, 4.80M on Dragonfly, 1.47M on Redis. `SET` at pipeline 16: 5.46M, 5.49M, 5.94M, 5.61M, 4.55M, 1.14M. Directory: [azure-d32](azure-d32/README.md).
