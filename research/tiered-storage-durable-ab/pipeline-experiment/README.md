# Group commit, three ways: plain, pipelined, and A+B

This package runs the append-contract benchmark from [`../linux-bench`](../linux-bench/README.md) natively, to compare three ways a demotion's record can be made durable before its entry is swapped:

- **`bgroup`, plain group sync:** write a batch, `fdatasync`, acknowledge.
- **`bpipe`, pipelined group sync:** one thread writes batches; a second syncs whatever has been written and acknowledges it. The next batch is written while the previous one syncs.
- **`ab`, A+B:** acknowledge once written; a background flush every 64 MiB and the checkpoint make records durable.

Like the rest of this directory it is research, marked "Not a Contribution" (see [`../README.md`](../README.md) and [`../NOTICE`](../NOTICE)).

## Why

The earlier native runs measured plain group sync at 0.53–0.68 of A+B's throughput, with 64-record batches at 16 × 8 outstanding. In those runs a sync covered one batch and ran after its write, in the same thread. The figures below are derived from the native run of the `targeted` profile on Azure L8s_v3 that [`../batch-experiment`](../batch-experiment/README.md) cites.

In that run's raw data (22 December), the plain cycle is write + sync within 3–7%. Mean sync time is shorter than A+B's whole cycle per batch in every 16 × 8 cell.

**What that predicts for a pipelined commit** (an estimate, not a result):
- about 1.0 of A+B's throughput with many appends outstanding;
- at 16 × 8, about 0.94–0.96 on ext4 and 0.74–0.76 on XFS, before any interference between writes and syncs.

**What this session measures:** the real figure, on NVMe, beside plain group sync and A+B, in one session.

## The two profiles

**`matrix.tsv`, the three-way comparison (18 rows).**
- Cells: 1 KiB and 4 KiB values; 16 × 1, 64 × 1 and 16 × 8 outstanding; batches of at most 64 records; closed loop.
- Each cell has three rows: `bgroup`, `bpipe` and `ab`.
- These are the cells of the published `targeted` profile's group A, so `bgroup` and `ab` can be compared with the 22 December runs too.
- It reports throughput, append p99 and device bytes per payload byte for every contract and cell.
- A `bpipe` sync covers everything written since the previous one began, so with more than two batches outstanding it can cover more than the 64-record cap. The analysis reports records per sync for every contract, and `factors.tsv` separates the two effects at 16 × 8.

**`factors.tsv`, separate factors (27 rows, optional).** Batch size and segment reuse, kept apart from the matrix:
- **F:** contract × cap (64 and 1,024, and `bgroup` at 4,096) × space, at 16 × 256 outstanding. Space is either:
  - `grow`: fresh preallocated segments, never reclaimed (a growing dataset);
  - `recycle`: reused, already-written segments from a pre-filled pool (steady state);
  - `no` at cap 64, the matrix's own mode, so only depth changes from G to F.
- **G:** 16 × 8 anchors, plus `bgroup` at cap 128: the largest sync group a `bpipe` round reaches at that depth.
- **H:** 4 KiB.
- **I:** acknowledgement latency at an equal load of 200,000/s.

## What the benchmark revision adds

`src/` holds the three revised files of the benchmark. `src/bench-revision.patch` is the same change as a diff against `e7b09f6d`.

| File | Change |
|---|---|
| `harness/src/bin/bench.rs` | the `bpipe` contract; segment reuse (`--prealloc recycle`) and growth (`--prealloc grow`); an event checker; failure handling; negative controls; an ack log and `bench verify` for crash tests |
| `linux-bench/summarize.py` | groups runs by reuse and growth too |
| `linux-bench/check-results.py` | also requires a clean run (`failure` empty), a non-zero count of checked batches, a pre-filled pool, and no reuse misses; lists an A+B run whose flush fell behind as `RERUN`, as the analysis does |

**The event checker** counts every acknowledged record without a sync of its own segment that began after its write ended and ended before its acknowledgement. Nothing acknowledged after a failed sync counts as covered.

**Failure handling:** a failed write or sync stops the run. Nothing is acknowledged after it, the cause is recorded, and the run exits 4.

**Negative controls:** `ackearly`, `skipfile`, `acknosync`, `retrysync`, `nosync` and `reusepinned`, refused without a `neg-` label.

**Choices that affect the numbers:**
- **`bpipe`'s appender writes as soon as anything has arrived;** it doesn't wait to fill a batch. At low depth that means more, smaller writes, each padded to the 4 KiB direct-I/O block, so more device bytes per payload byte than `bgroup`. A pipelined design that waits would trade latency for fewer writes.
- **Only B contracts record the event checker's log,** a lock and a push per batch, reserved up front. It costs them a little; A+B pays nothing.
- **`recycle` rows write their pool** (`keep` + 24 segments, 1.8 GiB) just before the 3 s warm-up, so they start on a device that has just absorbed that burst.
- **Device bytes per payload byte** is the whole device's write counter over the window, divided by acknowledged payload bytes. Metadata written back after the window isn't counted.

The published benchmark and the large-batch package are unchanged. `run-pipeline.sh` builds its own copy in `work/<profile>/`.

## Running it

[`NATIVE-SESSION.md`](NATIVE-SESSION.md) runs this package and the large-batch package in one session, with the memory measurement as an option, and gives the time each part takes.

**Requirements:** the same as the large-batch package.
- Linux on x86-64 or aarch64, idle, with a dedicated NVMe device.
- Rust 1.80 or newer on aarch64 (1.78 or newer on x86-64), with `cargo`, and `python3`.
- Each filesystem freshly made and mounted `noatime`, with at least 66 GiB free.
- About 2 GB free in the checkout for results. Keep the checkout off the device under test.

```sh
git clone --depth 1 -b research/tiered-storage-durable-ab https://github.com/Parikalp-Bhardwaj/kividb.git ab-pipe
cd ab-pipe/research/tiered-storage-durable-ab/pipeline-experiment

./run-pipeline.sh --profile matrix --target /mnt/nvme0/ab-pipe-ext4       # ext4, about 30 minutes
./run-pipeline.sh --profile factors --target /mnt/nvme0/ab-factors-ext4   # optional, about 50 minutes
# reformat as XFS and mount, wait for the load average to drop below 1.0, then:
./run-pipeline.sh --profile matrix --target /mnt/nvme0/ab-pipe-xfs
./run-pipeline.sh --profile factors --target /mnt/nvme0/ab-factors-xfs    # optional

python3 -I analyze-pipeline.py work/matrix/linux-bench/results/*/ > work/matrix-analysis.md
python3 -I analyze-pipeline.py work/factors/linux-bench/results/*/ > work/factors-analysis.md
```

**What `run-pipeline.sh` checks:**
1. this directory against `SHA256SUMS`;
2. `../harness` and the `../linux-bench` scripts against `e7b09f6d`;
3. the assembled `work/<profile>/` against its expected source hash.

Then it removes any earlier build, so the benchmark is always compiled from the checked sources, and runs `run.sh --profile targeted --io direct --repeats 5 --max-gib 64`. Other `run.sh` options are passed on, but any of them means the results get no reading.

**After the run** it checks that the results record this package's source hash and the binary it just built.
- If either differs, it writes `<results>.PROVENANCE-MISMATCH` and stops.
- Otherwise it writes `<results>.provenance`, the record of that build, which the analysis requires. Results from `run.sh` called directly have no such record, so they get no reading.

**Time:**
- the matrix: 18 rows × 5 repeats plus warm-ups, about 30 minutes per filesystem;
- the factors: 27 rows, about 50 minutes per filesystem, with the reuse pools.

**Please send back, for each run:**
- the `.tar.gz`, its `.sha256`, the `.provenance` and the `.check.txt`;
- the instance type, the `mkfs` command and the mount options.

## Reading the results

`analyze-pipeline.py` counts a run only if:
- it stopped on no failure and wasn't truncated;
- it used direct I/O;
- for B contracts, the event checker found no uncovered acknowledgement in a non-zero number of checked batches;
- for A+B, its flush kept up: `not_durable_at_end` 0, unsynced at most twice the flush trigger, at least one root and one flush.

**Ratios** (`bpipe`/`ab`, `bgroup`/`ab`, `bpipe`/`bgroup`) are paired within each repeat and printed with their range and the number of valid pairs. A cell needs at least 3 valid pairs of 5. Open-loop cells (group I) are for latency only.

**Readings** are given only for a directory that matches this package and is complete:
- its source hash;
- 5 repeats, the default durations and settings, and no other `run.sh` option;
- ext4 or XFS;
- every row's 5 runs present, once each;
- a `.provenance` record from `run-pipeline.sh` next to it, naming the same source hash and binary.

No threshold is built in: what ratio is enough is the reader's decision.

## How it was checked before publication

Correctness only, in Docker on an Apple M3 Pro; not performance. Details in [`TESTING.md`](TESTING.md); the commands as run and every parameter in [`../RUNS.md`](../RUNS.md).
- **Functional checks** (`tests/functional.sh`): every correct variant clean and every negative control flagged, on ext4 and XFS.
- **Crash and fault tests** (`tests/crash-run.sh`) on a simulated volatile-cache device:
  - no acknowledged batch lost under power cuts, failed flushes and failed writes, in any run;
  - every negative control lost acknowledged data on each filesystem. On XFS, `ackearly` did so in only 4 of 15 runs, so it now runs 12 times.
- **Provenance tests** (`tests/provenance.sh`) checked three cases:
  - a stale build left in `work/` is replaced;
  - a stale binary run through `run.sh` directly gets no reading;
  - a source changed during a run ends in `PROVENANCE-MISMATCH`.
- **Both profiles** ran once through `run-pipeline.sh`, `run.sh`, `summarize.py`, `check-results.py` and the analysis, on ext4 only: a loop device, 1 repeat of 2 s each, so the analysis refused a reading as it should.
- **`analyze-pipeline.py`'s tests,** 9 of them: `python3 -I -B test_analyze_pipeline.py`.

## Files

| File | What it is |
|---|---|
| `matrix.tsv`, `factors.tsv` | the two profiles |
| `run-pipeline.sh` | verifies, assembles `work/<profile>/`, runs one filesystem, refuses mismatched results |
| `analyze-pipeline.py`, `test_analyze_pipeline.py` | the analysis and its tests |
| `src/` | the revised `bench.rs`, `summarize.py` and `check-results.py`, and `bench-revision.patch`, the diff against `e7b09f6d` |
| `tests/` | the functional, crash and provenance tests, and the simulated device the crash tests use (`faultnbd.py`) |
| `TESTING.md` | what the tests cover and what they found |
| `validation/` | the functional and crash results behind `TESTING.md`, and the analysis of the two smoke runs |
| `NATIVE-SESSION.md` | one native session for this package and `../batch-experiment`, with the memory measurement as an option |
| `SHA256SUMS` | checksums of every file above |
