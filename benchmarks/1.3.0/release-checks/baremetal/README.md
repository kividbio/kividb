# 1.3.0 on AWS bare metal: the README headline benchmark, against 1.2.2

The method is the 1.2.1 bare-metal check (`benchmarks/1.2.1/release-checks/baremetal/`) with the two builds being the 1.3.0 `linux-aarch64` binary (commit `957b0f11`) and the published 1.2.2 `linux-aarch64` release binary. Same instance type, region, placement, memtier build, scenario matrix and launch command (`taskset -c 0-31 kividb --port 6379 --bind 0.0.0.0 --threads 32`). Four rounds per build, order reversed on the middle rounds.

## Headlines

Median of 4 rounds, 10 million keys of 100 bytes, both builds with 32 workers on 32 cores.

| metric | 1.3.0 (32 workers) | 1.2.2 (32 workers) | difference |
|---|---:|---:|---:|
| `GET`, pipeline 16, ops/s | 21.88M | 21.46M | +2.0% |
| `SET`, pipeline 16, ops/s | 18.71M | 19.01M | -1.6% |
| `GET`, pipeline 16, p99 | 0.359 ms | 0.359 ms | 0.0% |
| `SET`, pipeline 16, p99 | 0.439 ms | 0.427 ms | +2.8% |
| `GET`, no pipelining, ops/s | 3.06M | 3.26M | -6.1% |
| `SET`, no pipelining, ops/s | 3.36M | 3.24M | +3.7% |

Worker counts: 1.2.2 started 32 workers (`--threads 32`). 1.3.0 started 32 workers in the headline rows (`--threads 32`). With no `--threads`, 1.3.0 picks the available CPUs minus 2, and on the 32 cores of this method that is 30 workers. Startup line: `Worker threads : 30 (auto: the available CPUs minus 2, all of them below 4)`. 1.2.2's own default is also CPUs minus 2 (per the start script); it was not started without `--threads` here, because the method always passes the count. The default row is reported next to the headline:

| metric | 1.3.0, default (30 workers) | 1.3.0, 32 workers | 1.2.2, 32 workers |
|---|---:|---:|---:|
| `GET`, pipeline 16, ops/s | 21.25M | 21.88M | 21.46M |
| `SET`, pipeline 16, ops/s | 17.79M | 18.71M | 19.01M |
| `GET`, pipeline 16, p99 | 0.363 ms | 0.359 ms | 0.359 ms |
| `SET`, pipeline 16, p99 | 0.459 ms | 0.439 ms | 0.427 ms |
| `GET`, no pipelining, ops/s | 3.28M | 3.06M | 3.26M |
| `SET`, no pipelining, ops/s | 3.21M | 3.36M | 3.24M |

30 workers on this machine give 97.1% of the 32-worker `GET` throughput at pipeline 16 and 95.1% of the `SET` throughput.

## Where 1.3.0 is behind

Rows where 1.3.0 (32 workers) is slower than 1.2.2 by more than the spread of its own four rounds:

- `SET`, pipeline 16: 18.71M against 19.01M (-1.6%). 1.3.0 ran 18.55-18.83M (spread 1.4%), 1.2.2 ran 18.87-19.11M (spread 1.3%). All four 1.3.0 rounds are below the lowest 1.2.2 round. p99 0.439 ms against 0.427 ms (+2.8%); p99.9 0.535 ms against 0.511 ms (+4.7%); p50 0.251 ms against 0.243 ms (+3.3%).

Rows inside the spread of both builds, listed for completeness: `GET` with no pipelining -6.1% (1.3.0 spread 13.1%, 1.2.2 spread 8.2%). `GET` and `SET` at pipeline 16 and `SET` with no pipelining are at or above 1.2.2.

With the default worker count (30), 1.3.0 is below 1.2.2 at 32 workers on one row by more than its spread: `SET` at pipeline 16, 17.79M against 19.01M (-6.4%; 1.3.0 default spread 2.0%), which is the effect of two fewer workers, as in the 32-worker row. The other default rows are within 1% (`GET` pipeline 16 -0.9%, `GET` no pipelining +0.6%, `SET` no pipelining -1.1%).

## What ran

| | |
|---|---|
| Server | AWS c7gn.metal (64 vCPU Graviton3), us-east-1f, Ubuntu 22.04 (kernel 6.8.0-1069-aws). The engine is confined to cores 0-31 with `taskset`. |
| Load generator | A second c7gn.metal in the same cluster placement group. memtier_benchmark 2.5.2, 60 threads, through `harness/run-matrix.sh`. |
| Connections | 300 with pipeline 16 (5 a thread), 1,200 without pipelining (20 a thread). |
| Data | 10 million keys of 100 bytes, loaded before measuring and read uniformly at random. Each round loads the data afresh. |
| Duration | 30 s a scenario: `GET` and `SET`, pipeline 16 and 1. |
| Persistence | Off. I/O model: io_uring on both builds (startup log). |
| Session | 2026-12-14, 08:32-08:58 UTC. |
| Order | 1.2.2 r1, 1.3.0 r1, 1.3.0-default r1, then 1.3.0-default r2-3, 1.3.0 r2-3, 1.2.2 r2-3, then 1.2.2 r4, 1.3.0 r4, 1.3.0-default r4. |

## Builds

Default variant (no Lua, no TLS), arm64, release tarballs as published.

| build | commit | tarball SHA-256 | binary SHA-256 |
|---|---|---|---|
| **1.3.0** | `957b0f1196ccd5a680b7548a94d838b7375454ed` | `3652a95b0bbaa049986bf52e8a65983b5e93b1c2fc32376c13363a4f54599855` | `7e0dba28b0ff4ffd1ba14dfdc0b69d12bb36b0dfa426a53fdc80729522c34541` |
| **1.2.2** | release asset | `03ad857dae7ea37fc220f699be862b4a292ad31b5b6391ee29df538fdf023fdd` (matches `SHA256SUMS.txt` of the release) | `3fe28780398fc7c0fd4af262779de7101677038b14ab69aeccf1eca20cb776c8` |

`kividb --version` prints `kividb 1.3.0 (default build: no Lua, no TLS)` and `kividb 1.2.2`.

## Results: every round (ops/s)

| scenario | build | r1 | r2 | r3 | r4 |
|---|---|---:|---:|---:|---:|
| `GET`, pipeline 16 | 1.3.0, 32 workers | 21.90M | 21.25M | 21.90M | 21.86M |
| `GET`, pipeline 16 | 1.2.2, 32 workers | 20.94M | 21.81M | 21.30M | 21.61M |
| `GET`, pipeline 16 | 1.3.0, default | 21.10M | 21.28M | 21.23M | 21.27M |
| `SET`, pipeline 16 | 1.3.0, 32 workers | 18.64M | 18.83M | 18.78M | 18.55M |
| `SET`, pipeline 16 | 1.2.2, 32 workers | 18.98M | 19.11M | 19.04M | 18.87M |
| `SET`, pipeline 16 | 1.3.0, default | 17.87M | 17.70M | 17.63M | 17.99M |
| `GET`, no pipelining | 1.3.0, 32 workers | 2.92M | 3.14M | 2.99M | 3.32M |
| `GET`, no pipelining | 1.2.2, 32 workers | 3.42M | 3.34M | 3.16M | 3.19M |
| `GET`, no pipelining | 1.3.0, default | 3.46M | 3.31M | 3.16M | 3.26M |
| `SET`, no pipelining | 1.3.0, 32 workers | 3.49M | 3.42M | 3.31M | 3.13M |
| `SET`, no pipelining | 1.2.2, 32 workers | 3.04M | 3.42M | 3.39M | 3.10M |
| `SET`, no pipelining | 1.3.0, default | 3.15M | 3.25M | 3.17M | 3.42M |

## Median, range and spread (spread = (max - min) / median)

| scenario | 1.3.0, 32 workers | 1.2.2, 32 workers | 1.3.0, default | 1.3.0 vs 1.2.2 |
|---|---:|---:|---:|---:|
| `GET`, pipeline 16 | 21.88M (21.25-21.90M, 3.0%) | 21.46M (20.94-21.81M, 4.0%) | 21.25M (21.10-21.28M, 0.9%) | +2.0% |
| `SET`, pipeline 16 | 18.71M (18.55-18.83M, 1.4%) | 19.01M (18.87-19.11M, 1.3%) | 17.79M (17.63-17.99M, 2.0%) | -1.6% |
| `GET`, no pipelining | 3.06M (2.92-3.32M, 13.1%) | 3.26M (3.16-3.42M, 8.2%) | 3.28M (3.16-3.46M, 9.0%) | -6.1% |
| `SET`, no pipelining | 3.36M (3.13-3.49M, 10.7%) | 3.24M (3.04-3.42M, 11.7%) | 3.21M (3.15-3.42M, 8.3%) | +3.7% |

## Latency (ms, median of 4 rounds)

| scenario | | 1.3.0, 32 workers | 1.2.2, 32 workers | 1.3.0, default |
|---|---|---:|---:|---:|
| `GET`, pipeline 16 | p50 / p99 / p99.9 | 0.199 / 0.359 / 0.439 | 0.199 / 0.359 / 0.443 | 0.207 / 0.363 / 0.439 |
| `SET`, pipeline 16 | p50 / p99 / p99.9 | 0.251 / 0.439 / 0.535 | 0.243 / 0.427 / 0.511 | 0.271 / 0.459 / 0.539 |
| `GET`, no pipelining | p50 / p99 / p99.9 | 0.371 / 0.651 / 0.735 | 0.343 / 0.615 / 0.695 | 0.339 / 0.619 / 0.703 |
| `SET`, no pipelining | p50 / p99 / p99.9 | 0.331 / 0.607 / 0.691 | 0.347 / 0.631 / 0.711 | 0.351 / 0.631 / 0.715 |

Bytes a key after the load: 143.5 for all three variants.

## CPU: server or load generator

Mean CPU busy over the measurement windows (`vmstat 5` on each machine; samples above half of the machine's peak), on 64-vCPU machines:

| build | load generator mean / peak | server mean / peak |
|---|---:|---:|
| 1.3.0, 32 workers | 77.3% / 94.8% | 47.9% / 51.0% |
| 1.2.2, 32 workers | 79.6% / 95.0% | 47.6% / 50.2% |
| 1.3.0, default (30 workers) | 76.1% / 95.0% | 46.1% / 48.5% |

The server is confined to 32 of 64 vCPUs, so 50% on the machine is every server core busy. With 32 workers (both builds) the server cores are saturated (48-51%), and the load generator peaks at about 95% of its 64 vCPUs in the pipelined scenarios, so at pipeline 16 the load generator is close to its own limit too: the pipelined numbers of the builds are bounded by the same pair of machines, and differences of 1-3% are near what this setup resolves. With 30 workers the server peaks at 48.5% (30 of 32 cores busy).

## Caveats

- Server and load generator were both near saturation at pipeline 16 (see CPU). Round-to-round spread there is 1-4%.
- The unpipelined rows vary 8-13% from round to round within a build; none of their differences exceed that spread.
- `SET` at pipeline 16 is 1.6% lower on 1.3.0 in this session, over four rounds (all four 1.3.0 rounds are below 1.2.2's lowest). Sessions differ in absolute terms (the earlier 1.3.0 session in this directory's history ran 18.34M for the same row), so only the within-session comparison is meaningful.
- Both builds log `I/O model : io_uring` at start.
- Garnet, Dragonfly and Redis were not measured.

## Files

- `results/tables.md`: every table as `harness/aggregate.py` printed it.
- `all.csv`: one row per scenario per round per build. `summary.json`: medians, ranges and differences. `cpu.csv`: CPU per round and machine.
- `results/raw.tar.gz`: memtier text and JSON output and `summary.csv` per round (`raw/client-results/`), `vmstat` of each machine per round (`raw/server-vmstat/srvvm/`, and `*.vmstat` next to the client results), `launch.log` (start command, version and worker count of every server start), `run.log`.
- `harness/`: `run-session.sh` (driver), `start-server.sh` (`DEFAULT_THREADS=1` leaves `--threads` off, and the script records the worker count started), `run-matrix.sh`, `stop-server.sh`, `summarize.py` (the kivi-benchmark scripts, not modified), `aggregate.py`, `user_data-server.sh`, `user_data-client.sh`.
