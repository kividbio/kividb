# Runs, commands and raw results

Every run behind this directory: the command as it was run, its parameters, and where its raw output is. Three kinds are kept apart:
- **measurements made for this directory** (Docker on arm64);
- **correctness tests** (not measurements);
- **runs made elsewhere or still planned.**

Commands are copied from the session that ran them, with three changes:
- local path prefixes are replaced: `$PKG` is this directory, `$TMP` a scratch directory;
- container names are left out;
- filters on what the terminal showed are left out.

A parameter that doesn't apply to a run is marked N/A.

## Environment of the local runs

| | |
|---|---|
| Host | Apple M3 Pro (12 cores), 18 GiB, macOS 26.5 |
| Docker | Docker Desktop, engine 28.1.1. Linux VM 6.10.14-linuxkit, aarch64, 12 CPUs, 7.65 GiB (`docker info`, read after the runs) |
| KiviDB, for the memory runs | Image `kividb-membase:b21d886` (`sha256:3879c129…`), built on 22 December from `b21d8866`.<br>KiviDB 1.3.0, default features (no Lua, no TLS), rustc 1.89.0 (29483883e 2025-08-04), `RUSTFLAGS="-C target-feature=+lse"`, KiviDB's release profile.<br>Binary SHA-256 `d21ea3bef729a642c652ff6ecada48b5ed0caadc2441084acb4ba050c1ef3dbb`. |
| Benchmark and extent-table builds | `rust:1-slim-bookworm` (image `7c7d4eb4d05b`, created 13 November 2026): rustc 1.100.0 (0ef1bc386 2026-11-09), `cargo build --release --offline`. The harness's release profile adds `debug = 1`. The benchmark binaries the tests used embed that rustc version |
| Crash-test image | `abfaults:local`: Debian bookworm (arm64) with `python3 nbd-client xfsprogs e2fsprogs util-linux procps` installed, nothing else |
| Python | 3.10 on the host, for `scale_memory.py` and the model tests |

**Rebuilding the KiviDB image.** [`memory-experiment/Dockerfile`](memory-experiment/Dockerfile), built from a checkout of `b21d8866`, gives a byte-identical binary (checked: same SHA-256, 22,079,472 bytes). It copies only the build inputs, as the measured build did: KiviDB's `rust-toolchain.toml` asks for the current stable Rust, which would replace the image's 1.89.

## Measurements made for this directory

### Memory per cold key (`memory-experiment/scale_memory.py`)

| Parameter | Value |
|---|---|
| Server | `kividb --dir /tmp --save "" --appendonly no --port 6379` in its own container: 4 CPUs (cpuset 0-3), 7 GiB of memory, no swap |
| Threads | 2 worker threads, 32 shards, io_uring I/O model (from the server's log, recorded in each run's first sample) |
| Connections | one loader connection: `gen_range.py … \| redis-cli -p 6379 --pipe`, from a second container on CPUs 4-11, no memory limit |
| Pipeline depth, outstanding requests | no fixed depth: `redis-cli --pipe` streams every command and reads replies as they come |
| Queue depth, batch size | N/A (the generator writes 20,000 commands per write call) |
| Key count | checkpoints at 1M, 10M, 25M, 50M, 55M and 60M keys, one server per run. The 60M reruns load a fresh server straight to 60M |
| Key length | 16 B: `k` and a 15-digit index |
| Value size | 12 B (40 B entry, the design's cold form) or 4 B (32 B entry, the compact form). Strings, no TTL |
| Filesystem, durability | N/A: no persistence |
| Duration | the load (`load_s` in each sample), then the settle wait |
| Repetitions | one run per form, plus one 60M rerun per form |
| Seeds | N/A: keys and values are deterministic |
| Measured | `INFO memory` (`used_memory`, the slab counters), the process's `VmRSS` and `VmHWM`, and the container's cgroup `memory.current` and `memory.peak`. Per-key figures are increments over the empty server |

| Raw file | Command as run (24 December, +04) | Script as it was then |
|---|---|---|
| `memory-experiment/raw/current-40b.jsonl` | `python3 -I scale_memory.py scale-v12.jsonl 12 1,10,25,50,55,60` (11:35) | settled by two samples 4 s apart after a 6 s pause |
| `memory-experiment/raw/compact-32b.jsonl` | `python3 -I scale_memory.py scale-v4.jsonl 4 1,10,25,50,55,60` (straight after) | the same |
| `memory-experiment/raw/current-40b-60m-rerun.jsonl` | `python3 -I scale_memory.py scale-v12-60m-settled.jsonl 12 60` (11:42) | waits until `used_memory` holds still; its `settle_s` field used the wall clock and is wrong, the memory figures are not |
| `memory-experiment/raw/compact-32b-60m-rerun.jsonl` | `python3 -I scale_memory.py scale-v4-60m-settled.jsonl 4 60` (12:12) | as published |

- The raw files were renamed for publication; their contents are byte-identical to what the runs wrote.
- The script's default image was then called `kividb-membase:b21d886`. The published script expects `kividb-measure:b21d886`, which the published Dockerfile builds byte-identically.
- **Reproduction:** the commands in [`memory-experiment/README.md`](memory-experiment/README.md#reproducing-it).

### Extent-table stand-in (`memory-experiment/run-extent.sh`)

| Parameter | Value |
|---|---|
| Build | `rust:1-slim-bookworm`, rustc 1.100.0. The binary was not kept |
| Extents | 1M, 10M, 25M, 50M and 60M |
| Slot size | 8 B and 12 B |
| Layouts | `chunked` (64 Ki slots a chunk) and `vec` (one vector that doubles) |
| Threads | 1 |
| Limits | none: the whole VM |
| Repetitions | 1 |
| Measured | `VmRSS` before and after filling, and `VmHWM` |
| Keys, values, connections, pipeline, queue, batch, filesystem, durability, seeds | N/A |

- **Command as run** (24 December, 11:45): `docker run --rm -v "$TMP/extent:/src:ro" -v "$TMP/extent-run.sh:/run.sh:ro" rust:1-slim-bookworm bash /run.sh > extent.jsonl 2> extent.err`.
  - `extent-run.sh` built the crate (`cargo build --release --offline -q`) and ran `extent-table <layout> <slot bytes> <extents>` for every combination above.
  - `run-extent.sh` here is the same loop.
- **Raw:** `memory-experiment/raw/extent-table.jsonl`.

## Correctness tests (not measurements)

Common to the pipeline tests:
- **Containers:** privileged, on the same Docker VM, with no CPU or memory limits.
- **Benchmark binary:** assembled and built by `run-pipeline.sh` from this package (`work/factors/linux-bench/build/release/bench`), then copied out for the functional and crash tests.

### Functional checks (`pipeline-experiment/tests/functional.sh`)

| Parameter | Value |
|---|---|
| Contracts | `bgroup`, `bpipe`, `ab`, and the negative controls |
| Value size | 1,024 B |
| Producers × outstanding (bench `queue`) | 16 × 64 = 1,024. `bound-1mib`: 16 × 512 = 8,192 |
| Batch cap | 16 records |
| Sync | `bgroup`: `fdatasync` per batch. `bpipe`: `fdatasync` per round, on its own thread, written-but-unsynced bytes bounded by 64 MiB (1 MiB in `bound-1mib`). `ab`: background flush every 64 MiB and a root every 1,000 ms |
| Segments | 4 MiB, 2 kept, at most 4 GiB |
| I/O | direct |
| Duration | 0.5 s warm-up, 3 s |
| Filesystems | ext4 and XFS on 16 GiB sparse loop images, `noatime` |
| Repetitions | 1 per case, 32 cases |
| Seeds | N/A |

- **Command as run** (24 December, 12:43): `docker run --rm --privileged -v "$TMP/tree:/src:ro" -v "$TMP/out:/out" -v "$TMP/validate.sh:/v.sh:ro" rust:1-slim-bookworm bash /v.sh`. Its functional step was `./tests/functional.sh /out/bench-from-package /out/functional`.
- **Raw:** `pipeline-experiment/validation/functional.jsonl`, that run's `func.jsonl`.

### Smoke runs of both profiles

| Parameter | Value |
|---|---|
| Profiles | `matrix` (18 rows) and `factors` (27 rows), as listed under the native session below |
| Settings | `--repeats 1 --duration 2 --warmup 0.5 --quiesce-s 5 --force-busy` |
| Filesystem | ext4 on a 72 GiB sparse loop image |

- **Commands as run:** the same container as the functional checks (24 December, 12:43):
  - `./run-pipeline.sh --profile <profile> --target /mnt/e4/t/<profile> --repeats 1 --duration 2 --warmup 0.5 --quiesce-s 5 --force-busy`
  - then `python3 -I analyze-pipeline.py work/<profile>/linux-bench/results/*/`.
- **Raw:** `pipeline-experiment/validation/smoke-matrix-analysis.md` and `smoke-factors-analysis.md`.
- **Package version:** these ran before `run-pipeline.sh` wrote a `.provenance` record, so the analysis lists every other reason it gave no reading. The benchmark sources had the hashes the package expects.

### Crash and fault tests (`pipeline-experiment/tests/crash-run.sh`)

| Parameter | Value |
|---|---|
| Value size | 1,024 B |
| Producers × outstanding | 8 × 32 |
| Batch cap | 16 records |
| Root interval | 1,000 ms; 60,000 ms in the fault cases, so no checkpoint lands in their window |
| Segments | 4 MiB, 2 kept, at most 1 GiB |
| I/O | direct |
| Duration | 0.2 s warm-up, then a power cut at a random 1-3 s (correct protocols). A negative control stops itself at its first wrong acknowledgement (`--fault-stop`); a fault case runs until its fault stops it |
| Device | `tests/faultnbd.py`: a 1,024 MiB NBD device, 512-byte blocks, a volatile write cache, FLUSH and FUA honoured |
| Filesystems | ext4 and XFS, made fresh for every run |
| Repetitions | 3 per case. `ackearly`: 3 in the full run, then 12 in its own run |
| Seeds | power-cut times from `random.Random("<filesystem>-crash")` |

- **Full run, as run** (24 December, 13:11): `docker run --rm --privileged -v "$PKG/pipeline-experiment/tests:/tests:ro" -v "$TMP/bench-from-package:/bench:ro" -v "$TMP/crash:/out" abfaults:local sh /tests/crash-run.sh /bench /out 3 > crash-summary.txt 2>&1`.
  - **Raw:** `validation/crash-ext4.jsonl`, `crash-xfs.jsonl` (the JSON lines of each filesystem's `crash.log`) and `crash-summary.out` (that `crash-summary.txt`).
  - **`crash.py` then:** it ran `ackearly` 3 times, like every other case.
- **`ackearly` run** (13:24): the same command with `-e CASES=bpipe-ackearly`, writing `crash-ackearly-summary.txt`, after `crash.py` gained its 12-run rule.
  - **Raw:** `validation/crash-ackearly-ext4.jsonl`, `crash-ackearly-xfs.jsonl` and `crash-ackearly-summary.out`.

### Provenance tests (`pipeline-experiment/tests/provenance.sh`)

| Parameter | Value |
|---|---|
| Profile | `matrix`, at `--repeats 1 --duration 2 --warmup 0.5 --quiesce-s 5 --force-busy`, three runs |
| Filesystem | ext4 on a 72 GiB sparse loop image |

- **Command as run** (24 December, 14:03): `docker run --rm --privileged -v "$TMP/proposed:/src:ro" rust:1-slim-bookworm bash -c 'apt-get update -qq >/dev/null 2>&1 && apt-get install -y -qq python3 >/dev/null 2>&1; cp -R /src /tmp/tree && /tmp/tree/research/tiered-storage-durable-ab/pipeline-experiment/tests/provenance.sh; echo "exit $?"' > provenance.txt 2>&1`.
  - `$TMP/proposed` was the published branch with this package added.
- **Raw:** `pipeline-experiment/validation/provenance.out`, that `provenance.txt` without its final `exit` line.

### Extent-id model (`memory-experiment/extent-ids/test_model.py`)

| Parameter | Value |
|---|---|
| Id width | 3 bits (7 usable ids) |
| Generation width | 1 or 2 bits |
| Tests | 24: scripted cases for each rule and its broken variant, plus 300 random seeds × 400 steps against a reference map |
| Run | `python3 -I -B memory-experiment/extent-ids/test_model.py`, Python 3.10 on the host, under a second |

The results are in [`memory-experiment/README.md`](memory-experiment/README.md#extent-ids-capacity-exhaustion-and-reuse).

## Made elsewhere: earlier native results

**The run.** The `targeted` profile run on an Azure L8s_v3 (x86-64, local NVMe, ext4) by murtazayusuf, published at https://gist.github.com/murtazayusuf/3da25377637855d4a572ff9f6bb03651 (revision `c939429d`).
- [`batch-experiment/README.md`](batch-experiment/README.md) gives its parameters and the figures derived from it.
- [`pipeline-experiment/README.md`](pipeline-experiment/README.md) derives its estimate from it.

Those results remain theirs, are not included here, and nothing here was rerun on that machine.

## Planned, not run: the native session

[`pipeline-experiment/NATIVE-SESSION.md`](pipeline-experiment/NATIVE-SESSION.md) runs these on one machine. Each row's exact values are in the profile files, and the settings are enforced by `run-pipeline.sh`.

| Run | Parameters |
|---|---|
| `matrix.tsv`, 18 rows | `bgroup`, `bpipe`, `ab` × 1 KiB and 4 KiB values × producers × outstanding of 16 × 1, 64 × 1 and 16 × 8. Batch cap 64 records; closed loop; `ab` flushes every 64 MiB; roots every 1,000 ms; direct I/O; 3 s warm-up, 10 s, 5 repeats, 60 s quiesce; at most 64 GiB of segments; ext4 and XFS |
| `factors.tsv`, 27 rows | Batch cap (64, 1,024, and 4,096 for `bgroup`) × space mode (`no`, `grow`, `recycle`) at 16 × 256 outstanding; 16 × 8 anchors with `bgroup` at cap 128; 4 KiB at cap 256; acknowledgement latency at 200,000 appends/s offered. Same settings as the matrix |
| `batch-experiment` | its README |
| Memory, natively | `memory-experiment/native-memory.sh` with 12 B and 4 B values, checkpoints up to 400M keys |
