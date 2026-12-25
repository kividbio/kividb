# Group commit with reused segments, and adaptive group sync

A follow-up to [`../pipeline-experiment`](../pipeline-experiment/README.md). The review of its 450 native runs asked for the matrix cells that use reused segments, with all three methods, and optionally for a mode that switches on queue depth. Like the rest of this directory it is research, marked "Not a Contribution" (see [`../README.md`](../README.md) and [`../NOTICE`](../NOTICE)).

There are two profiles. **Run one of them per filesystem and device, not both:** `adaptive` contains every row of `reuse`.

| Profile | Rows | What it covers |
|---|---|---|
| `reuse` (the requested cells; usable on its own) | 18 | 1 KiB and 4 KiB values; 16 × 1, 64 × 1 and 16 × 8 outstanding; plain group sync (`bgroup`), pipelined group sync (`bpipe`) and A+B (`ab`); every segment a reused, already-written file |
| `adaptive` (optional, instead of `reuse`) | 28 | `reuse`'s 18 rows; adaptive group sync (`badapt`) at the same six cells; a changing load for all four methods |

Whichever profile you choose runs on ext4 and XFS, 5 repeats each, on two drives: one with its volatile write cache enabled and one without a volatile cache. Nothing already published changes. The earlier profiles, their source hashes and their results stay as they were, and this package checks them before it runs.

## What stays as published

- **Batches** of at most 64 records.
- **Segments** of 64 MiB, with 28 of them pre-filled before each reuse run (`keep` + 24, as in the factors profile).
- **Alignment** of 4 KiB, with direct I/O.
- **Durability:** a B contract acknowledges a record only after an `fdatasync` that began after its write and covers its segment. A+B acknowledges once written, flushes every 64 MiB and checkpoints every second.
- **Method:** `linux-bench/run.sh --profile targeted --io direct --repeats 5 --max-gib 64`. That is a 10-second window after a 3-second warm-up, a wait for a quiet device, a random order and a warm-up run per block.
- **Checks:** the published event checker, failure handling and negative controls.
  - The published `check-results.py` and analysis rules apply unchanged.
  - The analysis imports `../pipeline-experiment/analyze-pipeline.py` after checking its hash.
- **Sources:** `../harness` and the `../linux-bench` scripts at `e7b09f6d`, and the pipeline revision's `check-results.py` (and its `summarize.py`, for `reuse`). All are checked against their published hashes before every run.

## What the benchmark adds

**For `reuse`** (`src/bench.rs`): counters read at the window's edges, nothing else. `src/bench-followup.patch` is the diff against the published revision (+46/−17 lines).

| Field | What it counts |
|---|---|
| `sync_calls_in_window` | Every `fsync` and `fdatasync` the bench made, from any thread: segments, new-segment headers, directories, checkpoints |
| `device_write_ios_in_window` | Write requests the block layer completed for the device |
| `device_flushes_in_window`, `device_flush_ms_in_window` | Flush requests the block layer completed for the device, and the milliseconds they took (fields 16 and 17 of `/sys/class/block/<dev>/stat`) |

**For `adaptive`** (`adaptive/bench.rs`; `adaptive/bench-adaptive.patch` is the diff against `src/bench.rs`, +86/−12 lines):
- the `badapt` contract;
- `--depth 1:8`: producers keep 1 and 8 appends outstanding in turn, 500 ms each;
- fields for how often `badapt` waited, wrote on, and switched.

`adaptive/summarize.py` (`summarize.patch`, +9/−5 lines) knows about `badapt` and reports the changing load separately.

## Adaptive group sync

**One durability path.** `badapt` is `bpipe` with one change in the appender. The syncer thread is still the only one that syncs segments or acknowledges them, as in `bpipe`. After handing a batch to the syncer, the appender checks the request queue:
- **An append is already waiting:** it takes that append as the first record of the next batch and keeps writing while the sync runs (pipelined).
- **Nothing is waiting:** it waits until the batch it just handed over is durable. The appends that arrive in the meantime then form one batch, as they do while `bgroup` syncs (plain).

**Why this rule.** `bpipe` falls behind at low depth because its appender writes whatever has arrived. That means more, smaller writes, each padded to 4 KiB, and smaller sync groups. It only happens when nothing else is waiting, which is when this rule waits. When appends are queued, the next write overlaps a sync, and that is where pipelining helps.
- **No tunable threshold.** The rule looks at the queue directly, so nothing was tuned to fit measurements.
- **No hysteresis.** A switch only changes whether the appender waits, so switching itself costs nothing. The native runs report switches per second, the share of batches that waited and the time spent waiting, next to throughput. If `badapt` trails the better fixed method where it switches often, a refined rule is the next thing to try, and that rule must be settled before it is measured.
- **The known weak spot is 16 × 8.** There the two modes alternate: a full batch is written while other appends wait, then the next batch is written and the appender waits until it is durable. That gives up the overlap for one batch in two. In Docker, 1 KiB at 16 × 8 made 4,679 plain and 4,681 pipelined decisions in 3 seconds (`validation/functional-adaptive.txt`).
- **An earlier version** ended the wait on any finished round. A review found that this kept the appender a batch ahead at low depth while it still recorded the decision as plain: 7.5 records per write at 16 × 1, against 14.3 now.

| Hazard | Why it can't happen |
|---|---|
| Premature acknowledgement | Only the syncer acknowledges, after its own successful `fdatasync`, in both modes. The event checker verifies every acknowledged batch |
| Two sync owners | The appender never syncs under `badapt`; only the syncer does |
| A lost batch | Every written batch goes to the syncer over the same bounded channel as in `bpipe`. The gate only delays the next write |
| A stale completion event | The wait releases only the next write, never an acknowledgement. It ends when the durable LSN reaches the batch's own LSN, and under `badapt` only the syncer advances that, after syncing the batch |
| An unbounded queue | The request and pipe channels stay bounded. At most one request is held aside |
| Wrong failure handling | A failed sync poisons the run and wakes the appender, which stops. Nothing is acknowledged after the failure, and the run exits 4. A failure in another thread ends the wait within 1 ms |
| A hang at shutdown | The wait ends when its batch is durable, the run is poisoned, or the run stops, rechecked at least every millisecond. A syncer that died leaves the run to end as `bpipe` would |

Tested in Docker with the adaptive functional checks, and with the published crash tests through `tests/badapt-as-bpipe.sh` (see [How it was checked](#how-it-was-checked)). A review against these hazards found the wait problem described above and three smaller issues. All four are fixed (see `TESTING.md`).

## Instrumentation and fairness

Within one binary, every contract pays for the same counters:
- **sync counter:** one relaxed atomic increment per `fsync` or `fdatasync` call;
- **device counters:** one read of `/sys/class/block/<dev>/stat` at each edge of the window, outside the measured work;
- **published logs:** the published bench already logs every batch for every contract, at 16 bytes a batch, and B contracts also keep 56 bytes per acknowledged batch, reserved up front for 2,097,152 batches.

**What only `badapt` adds:**

| What | Per batch | Other contracts |
|---|---|---|
| The decision | One non-blocking check of the request queue (`try_recv`) | none |
| Its record | One clock read and a 24-byte entry in the decision log; a plain decision adds one clock read after its wait | none |
| The wake-up | Per sync round, the syncer takes a mutex and wakes the appender (one futex wake) | none: the syncer signals under `badapt` only |
| Memory | Capacity for 1,048,576 entries (24 MiB) reserved at start. Pages are touched only as entries are written | none |

- **The rows shared with `reuse`.** In the adaptive binary, `bgroup`, `bpipe` and `ab` run the same code as in the reuse binary. The only additions are a check for an empty depth schedule in each producer's loop, and two unused fields.
- **Overhead.** A clock read and a non-blocking queue check typically take tens of nanoseconds. A batch costs a write and a sync of tens to hundreds of microseconds. Neither figure was measured here; the analysis reports CPU per append for every contract, so a difference would show there.
- **The decision log's entries are bounded.** There is one entry per batch, and every batch writes at least 4 KiB. A run stops at `--max-gib 64`, so there are at most 16.8M entries.
  - **403 MB is the size of those entries,** not a bound on the memory allocated for them.
  - **The allocation can be larger once the log outgrows its reserve.** Its capacity doubles each time it fills, starting from the reserve. Going past 16.8M entries at the limit takes it to 805 MB, and while it grows, the old and new buffers briefly exist together: 1.2 GB.
  - **The end-of-run summary makes temporary copies:** a list of the window's entries and a sorted list of the plain waits, both 8 bytes per entry.
  - **The reserve of 1,048,576 entries** holds a 15-second run (warm-up, window and cool-down) at up to about 70,000 batches a second. A faster run reallocates the log during the run, in the appender thread.
  - **The published per-batch logs** grow the same way, at 72 bytes a batch for B contracts.

## Device classes and device measurements

Run the profile on two kinds of drive: one with an enabled volatile write cache, and one without a volatile cache, such as a drive with power-loss protection that reports none. Don't change a device's cache setting.

**Four facts, each from its own source.** The analysis reports them separately, and says which ones are unverified or contradict each other.

| Fact | Source | Needs root |
|---|---|---|
| The drive has a volatile write cache | NVMe identify controller, `vwc` bit 0 | yes |
| That cache is enabled now | NVMe feature 0x06, current value | yes |
| The kernel's write-cache policy | the block layer's `queue/write_cache`: `write back` sends flush and FUA requests, `write through` sends none | no |
| Flush requests reached the device | the block layer's flush counter, field 16 of `/sys/class/block/<dev>/stat`, per run | no |

- **`write through` alone does not show that a drive has no volatile cache.** It shows only that the kernel sends no flushes. A drive that reports an enabled cache behind a `write through` policy is reported as contradictory.
- **Other contradictions reported:**
  - flush requests counted under `write through`;
  - none counted under `write back`, although B contracts synced;
  - `write back` towards a drive that reports no enabled cache.
- **Without a root record,** the NVMe facts are reported as unverified.

**Recording the device.**
- `run-followup.sh` records the device without root before and after each run (`<results>.device-before.txt`, `.device-after.txt`).
- After each run, record it once more as root, next to the results. Use the path the runner printed:

  ```sh
  sudo ./device.sh "$MNT" > <results>.device-root.txt
  ```

- The analysis uses a root record only if it names the same device.

**Which device.**
- `run.sh` takes the device under the filesystem: the parent disk of a partition, or the device itself for a whole-disk filesystem. It records it in `config.txt` (`device=`), and the bench reads that device's `/sys/class/block/<dev>/stat`.
- `device.sh` finds it the same way. The analysis refuses a directory whose device record names a different device from the one the runs read.
- **A device's identity** for the analysis is the host, device name, model and firmware.

**Which window.** The bench reads the device counters and its own sync counter at the same instants as the throughput window: after the 3-second warm-up and at the end of the 10 seconds, within microseconds of each other. Its sleeps overshoot slightly, so a few syncs at the edges fall on either side (on a loop device, 3,515 sync calls against 3,520 segment syncs).

**Sync calls versus flush requests.** Sync calls are what the bench asked for; device flushes are what the block layer sent to the device as flush requests.
- A sync call can reach the device as one flush, as none (nothing to flush), or as a FUA write instead.
- Concurrent flushes can be merged.
- Under `write through` the kernel sends none, so a 0 there is a real count, not a missing one.

**What the counters include.** The device counters cover the whole device, every process and every partition on it. `run.sh` refuses to start with a load average over 1.0, but any other I/O to the device in the window is counted.

**What is unavailable.** None of these is recorded as zero. The analysis prints `n/a` and leaves them out of medians.
- Flush counts need Linux 5.5 or later; without them the fields are `null`.
- If `run.sh` finds no device counter, every device field is `null` and `config.txt` says `device=unknown`.
- NVMe facts that can't be read are shown as unverified.

## Running it natively

**Requirements:**
- As for `../pipeline-experiment`: an idle Linux machine.
- A disposable NVMe namespace that holds nothing you need, used only for the benchmark.
- Each filesystem freshly made on it and mounted `noatime`, with at least 66 GiB free.
- Rust 1.80 or newer on aarch64 (1.78 on x86-64), `cargo`, `python3`, and `nvme-cli` for the root device records.

### 1. Choose and verify the benchmark device (read-only)

Nothing in this package formats a device. Choose the disposable namespace by its stable name, then check what it is before anything erases it:

```sh
ls -l /dev/disk/by-id/ | grep nvme
BENCH_DEV=/dev/disk/by-id/nvme-<model>_<serial>           # the disposable benchmark namespace, by id
readlink -f "$BENCH_DEV"
lsblk -o NAME,MODEL,SERIAL,SIZE,TYPE,FSTYPE,MOUNTPOINTS "$(readlink -f "$BENCH_DEV")"
findmnt -no SOURCE /                                     # the root filesystem: must not be on BENCH_DEV
sudo wipefs -n "$BENCH_DEV"                              # lists signatures, erases nothing
```

**Go on only if all of these hold:**
- the model, serial and size are those of the disposable drive;
- nothing on it is mounted, and it doesn't hold the root filesystem;
- `wipefs -n` shows nothing you need.

### 2. Make a filesystem on it (destructive, done by you)

These commands erase `BENCH_DEV`. Run them yourself, once per filesystem, only after step 1:

```sh
MNT=/mnt/bench
sudo mkfs.ext4 -F -E lazy_itable_init=0,lazy_journal_init=0 "$BENCH_DEV"     # or: sudo mkfs.xfs -f "$BENCH_DEV"
sudo mkdir -p "$MNT" && sudo mount -o noatime "$BENCH_DEV" "$MNT" && sudo chown "$USER" "$MNT"
```

For XFS, unmount, make the XFS filesystem in the same way, mount it, and wait until the load average is below 1.0.

### 3. Run the benchmark (no formatting, nothing outside its target directory)

```sh
git clone --depth 1 -b research/tiered-storage-durable-ab https://github.com/Parikalp-Bhardwaj/kividb.git ab-fu
cd ab-fu/research/tiered-storage-durable-ab/pipeline-followup
PROFILE=adaptive                  # or reuse, which is adaptive's first 18 rows alone

./run-followup.sh --profile $PROFILE --target "$MNT/fu-ext4"            # or fu-xfs on XFS
sudo ./device.sh "$MNT" > <results>.device-root.txt                    # <results>: the path the runner printed

python3 -I analyze-followup.py work/$PROFILE/linux-bench/results/*/ > work/$PROFILE-analysis.md
```

Do this on both filesystems, then on the other kind of drive. Run one profile per device and filesystem, never both: the adaptive profile already contains `reuse`'s rows, from one binary, so all its comparisons pair within each repeat.

**Before trusting a run, check:**
- `device-before.txt` names the device under test;
- its write-cache facts are those you meant to measure;
- `check-results` exited 0.

**Runs and time.** `run.sh` adds one unrecorded warm-up run per repeat. The times are estimates based on the published runs' durations, including pre-filling the pool of reused segments.

| Profile | Runs per filesystem | Per drive (ext4 and XFS) | Both kinds of drive | Time per filesystem | Total |
|---|---|---|---|---|---|
| `reuse` | 90 recorded + 5 warm-up | 190 | 380 | about 35-40 minutes | about 2.5 hours |
| `adaptive` | 140 recorded + 5 warm-up | 290 | 580 | about 55-60 minutes | about 4 hours |

**What `run-followup.sh` does:**
1. **Checks:** this directory against `SHA256SUMS`, `../pipeline-experiment` against its own, and `../harness` and the `../linux-bench` scripts against `e7b09f6d`.
2. **Builds:** assembles `work/<profile>/`, checks it against the profile's expected source hash, removes any earlier build, and builds from the checked sources.
3. **Runs:** records the device, runs `run.sh` (which writes only inside its new target directory), and records the device again.
4. **Checks the results:** that they record this package's source hash and the binary it just built. Otherwise it writes `<results>.PROVENANCE-MISMATCH` and stops. If they match, it writes `<results>.provenance` and runs `check-results.py`.
5. **Other options** are passed on to `run.sh`, but using any of them means the results get no reading.

**Provenance:**

| What | Hash |
|---|---|
| `../harness` and the `../linux-bench` scripts at `e7b09f6d` | `0a398b19c7c284f254ffe28a4a06c2a50104197a720abc5186e10072b32f840f` |
| `reuse`'s work tree (`source_sha256` in `config.txt`) | `e1df2c205fe4ee93db13616996e552053461a8c308828544f59a51687db26f6f` |
| `adaptive`'s work tree | `832e0d7328ee6074e8fbac937154820ecaf62135bd46bb485d3ae0d12a05621d` |
| `reuse.tsv`, `adaptive.tsv`, which the analysis checks runs against | `8a3cdbe2…`, `21222848…` |
| `../pipeline-experiment/analyze-pipeline.py`, which the analysis imports | `8fcaa313101dea41a3dc224f90d2fa08b7db365546921a83cb30eb979a55b205` |
| `../pipeline-experiment` | its own `SHA256SUMS` (27 files) |
| this package | `SHA256SUMS` |

The benchmark binary's hash depends on where it was built, because the harness keeps debug information. `.provenance` therefore records the binary built for each results directory, and the source hash ties that build to this package.

**Please send back, for each run:**
- the `.tar.gz` and its `.sha256`;
- the `.provenance` and the `.check.txt`;
- the `.device-before.txt`, `.device-after.txt` and `.device-root.txt`;
- the instance type or drive model, the `mkfs` command, the mount options and `uname -a`.

## Invalid runs and retries

**Validity.** The analysis uses the published rules, unchanged. A run counts only if:
- it stopped on no failure and wasn't truncated;
- it used direct I/O;
- for B contracts, the event checker found 0 uncovered acknowledgements over a non-zero number of checked batches;
- for A+B, its flush kept up;
- for these profiles, every segment it used was reused.

**Kept as found.** None of these counts as a measurement, and all are in `validation/`:
- the published functional suite's ext4 A+B failure in Docker (`functional-published-suite.*`), with the comparison that followed (`ab-flush-alternation.txt`);
- the two A+B reuse runs whose pool ran dry (`functional-reuse.*`, flagged as invalid);
- the first attempt of the reuse check (`functional-reuse-first-attempt.txt`).

**Retry policy for native runs.**
1. **Keep every results directory**, including any that fail `check-results`.
2. **A run that check-results lists as `RERUN` stays excluded.** That covers a reuse pool that ran dry, an A+B flush that fell behind, truncation, and direct I/O not confirmed. A cell with at least 3 valid pairs of 5 is read from those.
3. **If a cell has fewer than 3 valid pairs,** run the whole profile once more on that filesystem and drive, into a new results directory.
   - Keep and report both directories.
   - The analysis reads each one on its own and never mixes runs from two.
   - In the decision table it gives every attempt a column of its own.
4. **When attempts disagree.** A cell decides only if every attempt with a verdict on that device and filesystem gives the same one. A retry fills a cell only where the other attempts had too few pairs. If attempts disagree, that device gets no recommendation.
5. **If the same cell is short again,** report it as having no reading because of a persistent failure. Don't run a third time.
   - The analysis then gives that device no recommendation.
   - Pool exhaustion that persists means A+B's flush can't keep the pool supplied on that device, which is a result in itself.

**The inherited event-checker race** is also present in the published `bpipe` and `bgroup`, and was left as published. If another thread poisons the run between the syncer's poison check and its acknowledgements, those acknowledgements come after the failure time, and the checker counts them as uncovered.
- It needs a failure, so it can happen only in a run that already failed. Such a run is invalid anyway.
- It can only add uncovered counts, never hide one.
- The validity rule is unchanged: any uncovered acknowledgement makes a run invalid.

## Reading the results

`analyze-followup.py` reports, per cell and contract:
- appends/s and their spread;
- append p99 and p99.9, and durable p99;
- CPU per append and device bytes per payload byte;
- syncs per second, with p50 and p99;
- records per write and per sync;
- the largest queue and unsynced backlog;
- sync calls, device flushes, flushes per sync call and mean flush time;
- for `badapt`, the share of plain batches, switches per second and its wait.

**Ratios** are paired within each repeat and need at least 3 valid pairs of 5: `bpipe`/`ab`, `bgroup`/`ab` and `bpipe`/`bgroup`. With `adaptive`, they also include `badapt` against each method and against "best", the faster of `bgroup` and `bpipe` in the same repeat.

**A reading needs all of:**
- the profile's source hash;
- 5 repeats and the default settings, with no other `run.sh` option;
- ext4 or XFS;
- exactly the profile's configurations and repeats, each once: nothing missing, substituted, added or repeated;
- a `.provenance` record;
- a device record with its write-cache policy, naming the measured device.

**Every directory is an attempt on one device.** A device is identified by its host, name, model and firmware. Devices are never merged because their cache facts match, and retries never replace earlier attempts.

## Choosing a method

These rules were set before any of these runs. The analysis applies them per device, over both filesystems together, and prints the result under "Choice of a method".
- **It refuses** when a filesystem, a fixed cell's `bpipe`/`bgroup` verdict or a comparison that adaptive group sync needs is missing, or when attempts disagree, and it says which.
- **Overall:** it recommends a method only if every device measured gives the same one.

A paired ratio is:
- "higher in every pair" if every valid pair is above 1.0;
- "lower in every pair" if every valid pair is below 1.0;
- "no clear difference" otherwise.

1. **Validity first.** A cell with fewer than 3 valid pairs decides nothing ([retry policy](#invalid-runs-and-retries)).
2. **One fixed method if it holds everywhere.**
   - If `bpipe`/`bgroup` is never "lower in every pair" on any filesystem or device class, choose `bpipe`.
   - If it is never "higher in every pair", choose `bgroup`.
   - If both hold, choose `bgroup`: one thread, nothing to tune. Confirm with append p99.9, device bytes per payload byte and CPU per append.
3. **Adaptive only where the fixed methods split.** If each fixed method is clearly better somewhere, adopt `badapt` only if all of these hold:
   - `badapt`/best is never "lower in every pair" in a fixed cell;
   - in the changing load, `badapt` is not below either fixed method in every pair;
   - every `badapt` run passed the event checker;
   - in every fixed cell, its median append p99.9 is no higher than the higher of the two fixed methods' medians.

   Otherwise choose the fixed method whose worst cell is better, comparing the medians of `bpipe`/`bgroup` where each loses.
4. **A+B stays the reference.** Whether the chosen B method is close enough to A+B is the maintainer's decision, as before. The ratios to `ab` are printed for it.
5. **Devices.** If the choice differs between devices, report each with its cache facts. Choosing a method per device at run time would need those facts at startup, a design decision of its own.

## How it was checked

Correctness only, in Docker on an Apple M3 Pro (Linux 6.10, arm64). None of it is a performance measurement, and no number here is evidence of native performance. Every result below comes from the final sources: the binaries, scripts and analysis listed in `SHA256SUMS`. Details are in [`TESTING.md`](TESTING.md).

| Check | Result |
|---|---|
| The published functional suite with the `reuse` binary | 31 of 32. The miss was ext4 A+B: the loop device's flush fell behind. Alternated with the published binary afterwards, both binaries ran clean twice |
| The reuse profile's 18 rows on ext4 and XFS (`tests/functional-reuse.sh`) | 34 of 36 clean. The other 2, A+B at 4 KiB 16 × 8, are invalid as measurements: their pool ran dry while the flush lagged |
| `run-followup.sh` and the analysis, with the whole `reuse` profile once (`tests/provenance.sh`) | 17 of 17 checks, run again with the final analysis. On the kept results it reports only the smoke run's 72 missing repeats: nothing unexpected or repeated |
| Adaptive group sync on ext4 and XFS (`tests/functional-adaptive.sh`) | 26 of 26: six cells, changing load, extending files, the unsynced bound, four negative controls flagged, no hang |
| The published crash tests, running `badapt` (`tests/badapt-as-bpipe.sh`) | 12 of 12 protocol and fault cases. The `acknosync` control lost acknowledged data in 3 of 4 runs (1 of 2 on XFS) |
| The whole adaptive profile once (`tests/smoke-adaptive.sh`) | 11 of 11 checks, run again with the final analysis. On the kept results it reports only the 112 missing repeats |
| `test_analyze_followup.py` | 29 tests, including real benchmark output from the functional runs |

## Files

| File | What it is |
|---|---|
| `reuse.tsv`, `adaptive.tsv` | The two profiles |
| `run-followup.sh` | Checks, assembles `work/<profile>/`, records the device, runs one filesystem, refuses mismatched results |
| `device.sh` | Read-only record of the device and filesystem |
| `analyze-followup.py`, `test_analyze_followup.py` | The analysis and its tests |
| `src/bench.rs`, `src/bench-followup.patch` | The `reuse` benchmark: the published revision plus counters |
| `adaptive/bench.rs`, `adaptive/bench-adaptive.patch`, `adaptive/summarize.py`, `adaptive/summarize.patch` | The `adaptive` benchmark and summary |
| `tests/` | The functional, provenance and end-to-end checks, their checkers, and the crash-test wrapper |
| `TESTING.md`, `validation/` | What the checks found and their output, failures included, plus the results directories of the two end-to-end checks, for analysing again |
| `SHA256SUMS` | Checksums of every file above |
