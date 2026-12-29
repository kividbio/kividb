# Profiling: where the server CPU goes, KiviDB 1.3.0 against 1.2.2 and Redis 8.10.3

The method is [benchmarks/1.2.0/profiling](../../../1.2.0/profiling/README.md), run again on KiviDB 1.3.0
(commit `957b0f11`). The server's CPU time per request is measured with `/proc` and `perf stat` at
pipeline 1 and pipeline 16 under GET and SET, split by where it goes (kernel network I/O, thread
sleep and wake, event loop, parsing, command execution, replies, allocation, locks) from `perf record`
call chains, with a flamegraph for every workload and the instructions per command counted with callgrind.

**All KiviDB numbers are of the published release binaries** (default variant, linux aarch64: the
1.3.0 build of commit `957b0f11` and the v1.2.2 release), not of a build made for profiling. The
binaries keep their symbols and Rust's aarch64 code keeps frame pointers, so `perf --call-graph fp` walks
the stacks of the release binary itself (no samples without a call chain, see the last table), and the
function-group split needs no separate frame-pointer build.

## Run again on `cb78c223`

The same harness on the final build, commit `cb78c223` (the published arm64 binary, SHA-256 `e5347e6165919b09dc9ac8fecc59de7760b5d6650677ed8135682e8245f7d88a`), next to the v1.2.2 release binary and Redis 8.10.3 built on the server, on 2026-12-15 in centralindia: a `Standard_D16ps_v5` server and a `Standard_D16ps_v5` load generator, three rounds, the engine order changing each round. One edit was made to the VM copy of `profile.sh` (a message text with an apostrophe that bash 5.2 rejects); nothing else differs from the recorded run. The instructions per command ran in two passes (the first on the server VM, the second on the load generator VM, the same image). Everything is in [results-cb78c223/](results-cb78c223/), with the twelve flamegraphs of this run in `results-cb78c223/flamegraphs.tar.gz`; the recorded run below (commit `957b0f11`) is unchanged.

### Instructions per command (callgrind, one thread)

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

The eight rows are within 0.1-1.4% of the recorded 1.3.0 counts (`GET-100` 3,140 against 3,156, `SET-100` 3,780 against 3,812, `GET-1K` 3,710 against 3,658). Against the 1.2.2 binary of the same session, 1.3.0 is lower on seven rows and higher on `GET-1K` (3,710 against 3,678).

### CPU time per request

Microseconds of server CPU per request, median of three rounds (range), against the recorded values:

| build | workload | 1.3.0 `957b0f11` (recorded) | 1.3.0 `cb78c223` (range) | 1.2.2 (same session) | 1.2.2 (recorded) | `cb78c223` vs 1.2.2 | `cb78c223` vs recorded | 1.2.2 session vs recorded | system calls / request: `cb78c223` / 1.2.2 / recorded |
|---|---|---:|---:|---:|---:|---|---|---:|---|
| --threads 16 | get-p1 | 18.57 | 19.50 (19.45-20.14) | 20.02 (19.92-20.92) | 19.87 | -2.6% (within spread) | +5.0% (higher, beyond spread) | +0.7% | 0.95 / 0.55 / 0.65 |
| --threads 16 | get-p16 | 2.89 | 2.88 (2.87-2.90) | 3.02 (2.99-3.03) | 3.00 | -4.6% (lower, beyond spread) | -0.5% (within spread) | +0.5% | 0.11 / 0.11 / 0.11 |
| --threads 16 | set-p1 | 18.99 | 19.40 (19.39-20.30) | 20.61 (20.50-21.30) | 19.92 | -5.8% (lower, beyond spread) | +2.2% (within spread) | +3.5% | 0.78 / 0.48 / 0.63 |
| --threads 16 | set-p16 | 3.32 | 3.33 (3.33-3.35) | 3.52 (3.49-3.52) | 3.52 | -5.5% (lower, beyond spread) | +0.2% (within spread) | +0.1% | 0.13 / 0.14 / 0.13 |
| default workers | get-p1 | 16.76 | 17.98 (17.23-18.23) | 18.85 (18.83-19.01) | 17.53 | -4.6% (lower, beyond spread) | +7.3% (higher, beyond spread) | +7.6% | 0.69 / 0.48 / 0.45 |
| default workers | get-p16 | 2.71 | 2.73 (2.72-2.76) | 2.86 (2.85-2.87) | 2.87 | -4.5% (lower, beyond spread) | +0.4% (within spread) | -0.4% | 0.10 / 0.09 / 0.08 |
| default workers | set-p1 | 17.53 | 17.68 (17.57-18.37) | 18.36 (18.32-19.36) | 17.97 | -3.7% (within spread) | +0.8% (within spread) | +2.2% | 0.53 / 0.32 / 0.47 |
| default workers | set-p16 | 3.13 | 3.15 (3.14-3.17) | 3.32 (3.30-3.35) | 3.29 | -5.0% (lower, beyond spread) | +0.9% (within spread) | +1.0% | 0.11 / 0.11 / 0.10 |

- **Pipeline 16 and `SET`**: CPU per request is 4.5-5.8% below 1.2.2 of the same session on every row of those workloads except `SET` at pipeline 1 with the default worker count (-3.7%, within the spread), and within -0.5% to +2.2% of the recorded 1.3.0 values.
- **`GET` without pipelining, `--threads 16`**: 19.50 microseconds per request (19.45-20.14), against 18.57 recorded for 1.3.0 (+5.0%, above the recorded spread). The 1.2.2 control of the same session reads 20.02 against 19.87 recorded (+0.7%). The split is 4.46 user and 15.23 kernel microseconds (recorded: 3.92 and 14.67). The server makes 0.95 system calls per request, against 0.55 for 1.2.2 in this session and 0.65 for 1.3.0 in the recorded run. With the default worker count the same row reads 17.98 (recorded 16.76, +7.3%), and the 1.2.2 control 18.85 (recorded 17.53, +7.6%), at 0.69 system calls per request against 0.48 for 1.2.2.
- **Redis** (control): `GET` at pipeline 16 reads 5.20 microseconds per request against 3.10 recorded, at the same 1.49M ops/s; the other three Redis rows read 6-8% above the recorded values. The Redis rows are not used for the comparison of the builds.

### System calls per request, 1.2.2 against `957b0f11` and `cb78c223`

A follow-up on the published binaries of the three builds (`--threads 16`, 1,000,000 keys of 100 B, 2 rounds per build, 4 loads; `perf stat` on the server process for 10 s windows): [results-cb78c223/syscalls.md](results-cb78c223/syscalls.md). With two rounds a row is a reading, not a median of three. The driver is `harness/syscalls/srv_run.sh` and `harness/syscalls/analyze.py` makes the table; the raw counters are in `raw.tar.gz` under `raw/syscalls/`.

| load | 1.2.2 | `957b0f11` | `cb78c223` |
|---|---:|---:|---:|
| 1 connection, pipeline 1 | 5.825 | 5.665 | 5.666 |
| 64 connections, pipeline 1 | 2.844 | 2.883 | 2.850 |
| 128 connections, pipeline 16 | 0.108 | 0.115 | 0.117 |
| 512 connections, pipeline 1 (load generator 99.7-99.9% busy) | 0.667 | 0.867 | 0.985 |

At 1 and 64 connections the three builds read within 3% of each other, at pipeline 16 within 8%, and `957b0f11` and `cb78c223` read within 1.2% of each other on those three loads. At 512 connections the load generator is fully busy and the server makes 0.67, 0.87 and 0.99 system calls per request; the requests per second reached in those windows are 811K, 824K and 771K, with 20.08, 19.19 and 20.02 microseconds of server CPU per request. No change on the request path between `957b0f11` and `cb78c223` shows in the other three loads.

## The answer

- **1.3.0 spends 2-7% less CPU per request than 1.2.2 at pipeline 1 and 4-6% less at pipeline 16**, on
  every workload and both worker counts, outside the spread of the three rounds (tables below). The
  difference is the kernel's network I/O (1.4 microseconds less at pipeline 1 for a GET with 16 threads,
  0.1 less at pipeline 16). At pipeline 1 the event loop's user-space part is 0.1-0.3 microseconds higher
  than in 1.2.2 (it makes 0.2 more system calls per request) and the total is still lower; at pipeline 16
  user space is the same.
- **Where the CPU goes is the same as in 1.2.2.** At pipeline 1, three quarters of the CPU is the kernel's TCP and
  io_uring work (14.1 of 18.6 microseconds a GET); at pipeline 16 it is half (1.50 of 2.89), and command
  execution (hash lookup, reading or writing the value) is a quarter to a third. Parsing is 2% and building
  replies 1%.
- **Per request, KiviDB and Redis cost about the same CPU; KiviDB uses all the cores for it.** GET at pipeline
  16: 2.71 microseconds of CPU in KiviDB (default workers), 3.10 in Redis; SET 3.13 against 2.73. Redis
  serves 1.49M GETs a second, because every command runs on its main thread (1.04 cores busy), and KiviDB
  4.9-5.0M, with 14 to 16 workers each between 0.9 and 1.0 cores busy.
- **In instructions per command (one thread, callgrind), 1.3.0 is 24% below Redis for a GET and 31% for a
  SET**, and 0.3-2.9% below 1.2.2 on every workload.

## Setup

| | |
|---|---|
| Server | Azure `Standard_D16ps_v5` (16 vCPU Neoverse-N1, 64 GB), Ubuntu 24.04.5, kernel 7.0.0-1017-azure, centralindia |
| Load generator | Azure `Standard_D16ps_v5`, memtier_benchmark 2.6.1, the same region; the two VMs are in separate resource groups and talk over their public addresses inside the region |
| KiviDB 1.3.0 | release binary of commit `957b0f11`, default variant, `kividb-linux-aarch64.tar.gz` (sha256 `3652a95b0bbaa049986bf52e8a65983b5e93b1c2fc32376c13363a4f54599855`) |
| KiviDB 1.2.2 | the v1.2.2 release's `kividb-linux-aarch64.tar.gz` (sha256 `03ad857dae7ea37fc220f699be862b4a292ad31b5b6391ee29df538fdf023fdd`, matches the release's `SHA256SUMS.txt`) |
| Redis | 8.10.3 built from source with its default flags (`-O3 -fno-omit-frame-pointer`, jemalloc), `--io-threads 8`, no persistence |
| KiviDB flags | no persistence, `--threads 16` (every core of the server; the headline rows) and the default worker count (14 on 16 vCPUs; separate rows, "default workers") |
| Workloads | 1,000,000 keys of 100 bytes, GET and SET at random keys; pipeline 1 (32 threads x 16 connections = 512) and pipeline 16 (32 x 4 = 128 connections); 45 s of load, a 10 s window from second 12 for `/proc` and `perf stat`, the next 10 s for `perf record -F 499 --call-graph fp` |
| Rounds | 3, in a different order each round (every engine first, middle and last); every number is the median of the three, and the range is given |

Two differences from the 1.2.0 run: the machines are 16-vCPU arm64 servers (1.2.0: `Standard_D16ds_v5`
x64) and a 16-vCPU load generator (1.2.0: `Standard_D48s_v5`), so the absolute microseconds are not
comparable with the 1.2.0 tables (the arm64 kernel's per-packet cost is higher). The load generator is the
limit at pipeline 1: it is 98-99% busy while a KiviDB server is at 14-16 cores, so the ops/s of the
pipeline-1 rows is bounded by the load generator and its CPU per request is what counts. At pipeline 16
it is 82-90% busy for KiviDB and 34-37% for Redis.

## Results

### CPU time per request

| engine, workload | ops/s | CPU us / request (range over rounds) | user | kernel | system calls / request | busiest thread | threads busy (cores in all) | load generator busy |
|---|---|---|---|---|---|---|---|---|
| KiviDB 1.3.0, --threads 16, GET, pipeline 1 | 0.87M | 18.57 (18.43-18.60) | 3.92 | 14.67 | 0.65 | worker 1.01 cores | 16 (16.0) | 99% |
| KiviDB 1.3.0, --threads 16, GET, pipeline 16 | 4.94M | 2.89 (2.86-2.89) | 1.30 | 1.56 | 0.11 | worker 0.92 cores | 16 (14.2) | 90% |
| KiviDB 1.3.0, --threads 16, SET, pipeline 1 | 0.86M | 18.99 (18.98-19.62) | 4.40 | 14.70 | 0.63 | worker 1.03 cores | 16 (16.3) | 99% |
| KiviDB 1.3.0, --threads 16, SET, pipeline 16 | 4.49M | 3.32 (3.30-3.35) | 1.55 | 1.77 | 0.13 | worker 0.95 cores | 16 (14.9) | 85% |
| KiviDB 1.3.0, default workers, GET, pipeline 1 | 0.86M | 16.76 (16.60-16.87) | 3.43 | 13.33 | 0.45 | worker 1.04 cores | 14 (14.4) | 99% |
| KiviDB 1.3.0, default workers, GET, pipeline 16 | 5.02M | 2.71 (2.70-2.73) | 1.26 | 1.47 | 0.08 | worker 1.00 cores | 14 (13.6) | 90% |
| KiviDB 1.3.0, default workers, SET, pipeline 1 | 0.82M | 17.53 (17.21-17.70) | 3.86 | 13.65 | 0.47 | worker 1.04 cores | 14 (14.4) | 99% |
| KiviDB 1.3.0, default workers, SET, pipeline 16 | 4.30M | 3.13 (3.11-3.16) | 1.50 | 1.63 | 0.10 | worker 0.97 cores | 14 (13.4) | 83% |
| KiviDB 1.2.2, --threads 16, GET, pipeline 1 | 0.83M | 19.87 (19.42-20.21) | 3.65 | 16.22 | 0.50 | worker 1.04 cores | 16 (16.4) | 99% |
| KiviDB 1.2.2, --threads 16, GET, pipeline 16 | 4.91M | 3.00 (2.98-3.02) | 1.30 | 1.69 | 0.10 | worker 0.94 cores | 16 (14.7) | 90% |
| KiviDB 1.2.2, --threads 16, SET, pipeline 1 | 0.84M | 19.92 (19.79-19.96) | 3.84 | 16.03 | 0.39 | worker 1.04 cores | 16 (16.6) | 98% |
| KiviDB 1.2.2, --threads 16, SET, pipeline 16 | 4.28M | 3.52 (3.50-3.52) | 1.55 | 1.95 | 0.13 | worker 0.95 cores | 16 (14.9) | 84% |
| KiviDB 1.2.2, default workers, GET, pipeline 1 | 0.83M | 17.53 (17.36-17.68) | 3.15 | 14.38 | 0.25 | worker 1.05 cores | 14 (14.6) | 98% |
| KiviDB 1.2.2, default workers, GET, pipeline 16 | 4.74M | 2.87 (2.82-2.90) | 1.25 | 1.62 | 0.08 | worker 1.00 cores | 14 (13.6) | 88% |
| KiviDB 1.2.2, default workers, SET, pipeline 1 | 0.81M | 17.97 (17.93-18.09) | 3.43 | 14.53 | 0.25 | worker 1.04 cores | 14 (14.6) | 97% |
| KiviDB 1.2.2, default workers, SET, pipeline 16 | 4.09M | 3.29 (3.26-3.29) | 1.50 | 1.76 | 0.11 | worker 0.97 cores | 14 (13.4) | 82% |
| Redis 8.10.3, io-threads 8, GET, pipeline 1 | 0.54M | 15.13 (15.07-15.61) | 3.49 | 11.64 | 2.12 | io_thd_5 1.04 cores | 8 (8.1) | 86% |
| Redis 8.10.3, io-threads 8, GET, pipeline 16 | 1.49M | 3.10 (2.72-3.17) | 1.48 | 1.62 | 0.86 | redis-server 1.04 cores | 8 (4.8) | 37% |
| Redis 8.10.3, io-threads 8, SET, pipeline 1 | 0.57M | 14.44 (14.38-15.03) | 3.31 | 11.08 | 2.10 | io_thd_3 1.04 cores | 8 (8.2) | 88% |
| Redis 8.10.3, io-threads 8, SET, pipeline 16 | 1.31M | 2.73 (2.68-2.75) | 1.55 | 1.17 | 0.20 | redis-server 1.07 cores | 8 (3.6) | 34% |

`user` and `kernel` are the server's `/proc` utime and stime per request over the 10 s window. The
range is the lowest and highest of the three rounds. The busiest thread and the number of busy threads
(at least 0.05 cores) are from the round with the median total.

### Where the CPU goes

![CPU per request split by category](charts/cpu-per-request-split.png)

**KiviDB 1.3.0, --threads 16**

| Where | get-p1 | get-p16 | set-p1 | set-p16 |
|---|---:|---:|---:|---:|
| kernel: network I/O (syscalls, io_uring, TCP, softirq) | 14.08 (76%) | 1.50 (52%) | 14.17 (75%) | 1.61 (49%) |
| kernel: thread sleep/wake (futex, scheduler) | 0.55 (3%) | 0.08 (3%) | 0.56 (3%) | 0.15 (5%) |
| event loop and connection handling (user space) | 2.28 (12%) | 0.32 (11%) | 2.25 (12%) | 0.29 (9%) |
| parsing requests | 0.08 (0%) | 0.06 (2%) | 0.10 (1%) | 0.08 (2%) |
| command execution (lookup, read/write the value) | 1.27 (7%) | 0.74 (26%) | 1.86 (10%) | 1.13 (34%) |
| building replies | 0.05 (0%) | 0.03 (1%) | 0.01 (0%) | 0.01 (0%) |
| memory allocation | 0.06 (0%) | 0.03 (1%) | 0.06 (0%) | 0.03 (1%) |
| locks and atomics | 0.16 (1%) | 0.13 (4%) | 0.02 (0%) | 0.02 (1%) |
| other user space | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) |
| **total** | **18.57** | **2.89** | **18.99** | **3.32** |

**KiviDB 1.3.0, default workers**

| Where | get-p1 | get-p16 | set-p1 | set-p16 |
|---|---:|---:|---:|---:|
| kernel: network I/O (syscalls, io_uring, TCP, softirq) | 12.82 (76%) | 1.39 (51%) | 13.19 (75%) | 1.48 (47%) |
| kernel: thread sleep/wake (futex, scheduler) | 0.41 (2%) | 0.07 (2%) | 0.46 (3%) | 0.14 (4%) |
| event loop and connection handling (user space) | 1.93 (11%) | 0.29 (11%) | 1.98 (11%) | 0.26 (8%) |
| parsing requests | 0.07 (0%) | 0.05 (2%) | 0.09 (0%) | 0.07 (2%) |
| command execution (lookup, read/write the value) | 1.18 (7%) | 0.74 (27%) | 1.75 (10%) | 1.12 (36%) |
| building replies | 0.05 (0%) | 0.02 (1%) | 0.01 (0%) | 0.01 (0%) |
| memory allocation | 0.05 (0%) | 0.03 (1%) | 0.05 (0%) | 0.03 (1%) |
| locks and atomics | 0.16 (1%) | 0.12 (5%) | 0.02 (0%) | 0.02 (1%) |
| other user space | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) |
| **total** | **16.76** | **2.71** | **17.53** | **3.13** |

**KiviDB 1.2.2, --threads 16**

| Where | get-p1 | get-p16 | set-p1 | set-p16 |
|---|---:|---:|---:|---:|
| kernel: network I/O (syscalls, io_uring, TCP, softirq) | 15.43 (78%) | 1.58 (53%) | 15.37 (77%) | 1.71 (49%) |
| kernel: thread sleep/wake (futex, scheduler) | 0.55 (3%) | 0.09 (3%) | 0.52 (3%) | 0.18 (5%) |
| event loop and connection handling (user space) | 2.17 (11%) | 0.30 (10%) | 1.95 (10%) | 0.28 (8%) |
| parsing requests | 0.12 (1%) | 0.06 (2%) | 0.12 (1%) | 0.08 (2%) |
| command execution (lookup, read/write the value) | 1.34 (7%) | 0.79 (26%) | 1.88 (9%) | 1.20 (34%) |
| building replies | 0.04 (0%) | 0.02 (1%) | 0.01 (0%) | 0.01 (0%) |
| memory allocation | 0.05 (0%) | 0.03 (1%) | 0.05 (0%) | 0.03 (1%) |
| locks and atomics | 0.17 (1%) | 0.13 (4%) | 0.04 (0%) | 0.03 (1%) |
| other user space | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) |
| **total** | **19.87** | **3.00** | **19.92** | **3.52** |

**KiviDB 1.2.2, default workers**

| Where | get-p1 | get-p16 | set-p1 | set-p16 |
|---|---:|---:|---:|---:|
| kernel: network I/O (syscalls, io_uring, TCP, softirq) | 13.86 (79%) | 1.50 (52%) | 13.86 (77%) | 1.58 (48%) |
| kernel: thread sleep/wake (futex, scheduler) | 0.37 (2%) | 0.07 (3%) | 0.42 (2%) | 0.15 (5%) |
| event loop and connection handling (user space) | 1.74 (10%) | 0.28 (10%) | 1.75 (10%) | 0.26 (8%) |
| parsing requests | 0.10 (1%) | 0.06 (2%) | 0.11 (1%) | 0.07 (2%) |
| command execution (lookup, read/write the value) | 1.20 (7%) | 0.77 (27%) | 1.70 (9%) | 1.16 (35%) |
| building replies | 0.04 (0%) | 0.02 (1%) | 0.01 (0%) | 0.01 (0%) |
| memory allocation | 0.05 (0%) | 0.03 (1%) | 0.04 (0%) | 0.03 (1%) |
| locks and atomics | 0.16 (1%) | 0.12 (4%) | 0.03 (0%) | 0.03 (1%) |
| other user space | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) |
| **total** | **17.53** | **2.87** | **17.97** | **3.29** |

**Redis 8.10.3, io-threads 8**

| Where | get-p1 | get-p16 | set-p1 | set-p16 |
|---|---:|---:|---:|---:|
| kernel: network I/O (syscalls, io_uring, TCP, softirq) | 10.43 (69%) | 1.31 (42%) | 9.84 (68%) | 1.02 (37%) |
| kernel: thread sleep/wake (futex, scheduler) | 1.08 (7%) | 0.23 (7%) | 1.12 (8%) | 0.09 (3%) |
| event loop and connection handling (user space) | 2.47 (16%) | 0.78 (25%) | 1.91 (13%) | 0.41 (15%) |
| parsing requests | 0.16 (1%) | 0.11 (3%) | 0.20 (1%) | 0.15 (6%) |
| command execution (lookup, read/write the value) | 0.70 (5%) | 0.47 (15%) | 1.14 (8%) | 0.87 (32%) |
| building replies | 0.09 (1%) | 0.06 (2%) | 0.01 (0%) | 0.01 (1%) |
| memory allocation | 0.11 (1%) | 0.09 (3%) | 0.16 (1%) | 0.14 (5%) |
| locks and atomics | 0.04 (0%) | 0.02 (1%) | 0.03 (0%) | 0.01 (0%) |
| other user space | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) |
| **total** | **15.13** | **3.10** | **14.44** | **2.73** |

![Throughput during the windows](charts/ops-per-second.png)

| engine | get-p1 | get-p16 | set-p1 | set-p16 |
|---|---:|---:|---:|---:|
| KiviDB 1.3.0, --threads 16 | 0.0% | 0.0% | 0.0% | 0.0% |
| KiviDB 1.3.0, default workers | 0.0% | 0.0% | 0.0% | 0.0% |
| KiviDB 1.2.2, --threads 16 | 0.0% | 0.0% | 0.0% | 0.0% |
| KiviDB 1.2.2, default workers | 0.0% | 0.0% | 0.0% | 0.0% |
| Redis 8.10.3, io-threads 8 | 0.0% | 0.0% | 0.0% | 0.0% |

A sample counts toward the split by the kernel frames it holds or, for user space, by the first frame
from the leaf that names a category (`harness/categorize.py`, the script of the 1.2.0 run). A KiviDB
GET at pipeline 16 spends 16% of its samples in one function, the hash-table lookup of the key
(`hashbrown::RawTable<Slot>::find`, cache misses on 1,000,000 keys), 4% in the shard's read lock and
under 2% in parsing; the same functions lead in 1.2.2.

### Instructions per command (callgrind, one thread, whole server path)

The method of 1.2.0 and of `scripts/perf/measure.sh`: the server runs under `valgrind --tool=callgrind`
with one worker thread on the io_uring loop and instrumentation off, redis-benchmark (7.0.15) loads and warms
up (one connection, pipeline 16, 10,000 keys), and instrumentation is on for 60,000 pipelined commands. The
count over the commands is what the whole user-space path of a command costs: read, parse, execute,
reply, write. It does not see the kernel or cache misses. KiviDB runs the published binaries (with
`CMP=plain`, a `memcmp` whose cost does not depend on where its operands lie); Redis 8.10.3 runs with
`--io-threads 1` as in 1.2.0. Two passes of each; the table has their mean and the passes. These are
aarch64 counts, so they differ from the x86-64 counts of the 1.2.0 table, and 1.2.0's rows beyond these
(`-LRU`, `-LFU`, `-TTL` of every command) are not repeated here.

| workload | KiviDB 1.2.2 | KiviDB 1.3.0 | 1.3.0 vs 1.2.2 | Redis 8.10.3 | 1.3.0 vs Redis | passes (1.2.2 / 1.3.0 / Redis) |
|---|---:|---:|---:|---:|---:|---|
| GET-100 | 3,180 | 3,156 | -0.8% | 4,150 | -23.9% | 3192/3168 ; 3167/3145 ; 4150/4149 |
| SET-100 | 3,852 | 3,812 | -1.0% | 5,510 | -30.8% | 3858/3846 ; 3837/3788 ; 5515/5505 |
| GET-1K | 3,768 | 3,658 | -2.9% | 4,279 | -14.5% | 3748/3787 ; 3736/3579 ; 4281/4277 |
| SET-1K | 3,994 | 3,960 | -0.8% | 5,666 | -30.1% | 3980/4008 ; 3973/3948 ; 5666/5665 |
| MIX-100 | 7,050 | 6,982 | -1.0% | 9,717 | -28.2% | 7057/7044 ; 6988/6975 ; 9720/9714 |
| INCR | 4,409 | 4,380 | -0.6% | 4,550 | -3.7% | 4431/4387 ; 4403/4358 ; 4551/4549 |
| DEL | 4,296 | 4,241 | -1.3% | 4,546 | -6.7% | 4294/4297 ; 4237/4245 ; 4545/4546 |
| GET-100-TTL | 3,236 | 3,225 | -0.3% | 4,184 | -22.9% | 3230/3241 ; 3245/3205 ; 4183/4186 |

Between two passes of one binary a row moves by under 1% except GET-1K, where it moves 3-4% (how many bytes
each wake-up of the loop finds waiting). 1.3.0 is at or below 1.2.2 on all eight rows, by more than the pass-to-pass
movement on none, and below Redis by 24% (GET-100), 31% (SET-100), 28% (MIX-100) and 15% (GET-1K); for
INCR (-4%) and DEL (-7%) the two are close.

### Flamegraphs

Open the SVGs in a browser (they are interactive: click to zoom, Ctrl-F to search). Width is CPU time;
kernel frames end in `_[k]`. Frames narrower than 1% are dropped (`--minwidth 1.0`); the folded stacks of
round 1 are in `results/raw.tar.gz` (`kividb-1.3.0-t16-r1/*.folded.gz` and the other engines') and
`harness/prof_flames.py` redraws them at any width.

| | pipeline 1 | pipeline 16 |
|---|---|---|
| KiviDB 1.3.0 (--threads 16), GET | [get-p1](svg.tar.gz) | [get-p16](svg.tar.gz) |
| KiviDB 1.3.0 (--threads 16), SET | [set-p1](svg.tar.gz) | [set-p16](svg.tar.gz) |
| KiviDB 1.2.2 (--threads 16), GET | [get-p1](svg.tar.gz) | [get-p16](svg.tar.gz) |
| KiviDB 1.2.2 (--threads 16), SET | [set-p1](svg.tar.gz) | [set-p16](svg.tar.gz) |
| Redis 8.10.3, GET | [get-p1](svg.tar.gz) | [get-p16](svg.tar.gz) |
| Redis 8.10.3, SET | [set-p1](svg.tar.gz) | [set-p16](svg.tar.gz) |

The flamegraphs come from round 1. The default-worker runs have their folded stacks in the raw archive
too, no drawing.

## Reproduce

```sh
# server VM (arm64, 16 vCPU) with ~/bin/kividb-1.3.0, ~/bin/kividb-1.2.2 (the release binaries),
# ~/bin/redis-server (8.10.3), perf, FlameGraph in ~/FlameGraph; load generator VM with memtier_benchmark
export CLI=<load generator address> SRV=<server address>
bash harness/run_all.sh                       # 5 engines x 4 workloads x 3 rounds -> ~/out/profiling/<engine>-r<round>/
python3 harness/categorize.py ~/out/profiling cpu-split.csv
python3 harness/prof_summary.py ~/out/profiling charts      # tables.md, summary.json, charts
python3 harness/prof_flames.py ~/out/profiling flamegraphs ~/FlameGraph 1.0
# instructions per command (valgrind, redis-benchmark 7.0.x, one worker thread)
MODEL=uring N=60000 CMP=plain WORKLOADS=full ONLY='^(GET-100|SET-100|GET-1K|SET-1K|MIX-100|INCR|DEL|GET-100-TTL)$' \
  BINROOT=<dir with perf-<tag>/release/kividb> OUTDIR=<out> bash harness/measure.sh <tag>
RS=~/bin/redis-server N=60000 bash harness/callgrind-redis.sh
python3 harness/prof_ir.py <results dir>
```

`harness/engines.sh` starts each engine (`kividb-<version>` is the default worker count,
`kividb-<version>-t16` passes `--threads 16`); `harness/profile.sh` is the 1.2.0 script plus a sample of the
load generator's CPU in the same window.

## Files

- `flamegraphs/*.svg`: the flamegraphs (round 1).
- `charts/cpu-per-request-split.svg`, `charts/ops-per-second.svg`.
- `results/raw.tar.gz`: every raw file of the run and the summary: `summary.json` (every number of the tables), `tables.md`,
  `cpu-split.csv` and `cpu-split-threads.csv` (the split of every round), `<engine>-r<round>/` (`cpu.csv`, `client-cpu.csv`,
  `<workload>.threads.csv` the CPU of every server thread, `<workload>.stat.txt` perf stat, memtier's report of each
  45 s run, `<workload>.folded.gz` for round 1), `ir-kividb.txt`, `ir-redis.txt`, `ir.md`, `env-server.txt`, `env-client.txt`.
- `harness/`: the scripts (`profile.sh`, `engines.sh`, `run_all.sh`, `categorize.py`, `prof_summary.py`, `prof_flames.py`,
  `prof_ir.py`, `measure.sh`, `plaincmp.c`, `callgrind-redis.sh`).

The charts and flamegraphs linked on this page that are not shown inline are packed, under their own file names, in [profiling/svg.tar.gz](svg.tar.gz).

The charts shown on this page are PNG files; their SVG sources are in `svg.tar.gz` of this folder.

The JSON summaries are packed with the raw data: `results-cb78c223/summary.json` is `raw/summary.json` in `results-cb78c223/raw.tar.gz`.
