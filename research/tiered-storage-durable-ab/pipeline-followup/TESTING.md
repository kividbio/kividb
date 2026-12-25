# How the follow-up was tested

All of this was correctness testing. None of it measures performance, and no number in it is evidence of native performance.

**Environment:**
- Docker Desktop 28.1.1: Linux VM 6.10.14-linuxkit, aarch64, 12 CPUs, on an Apple M3 Pro.
- The Docker Desktop VM identifier has been redacted from the environment records. Benchmark measurements and other environment details are unchanged.
- **Builds** used the local image `kividb-ci:latest`: Debian 13, rustc 1.100.0 (0ef1bc386 2026-11-09), the compiler the published runs recorded, with `cargo build --release --offline --bin bench`. The same image ran the two checks that build through `run.sh`.
- **The loop-device and crash tests** ran in `abfaults:local`, the published crash-test image (Debian 12 with `python3 nbd-client xfsprogs e2fsprogs util-linux procps`). Binaries built on Debian 13 run there unchanged.
- **Containers** were privileged, with no CPU or memory limits. One benchmark process ran at a time.
- **Testing time:** about 44 minutes of container runs in all. That includes the end-to-end checks of the final binaries, run twice: about 7 minutes, then 7.5 with the final analysis.

## Which sources the results come from

- **Binaries:** every result comes from the final binaries. `src/bench.rs` did not change after its first build. `adaptive/bench.rs` last changed with the fixes listed under [Review of the adaptive change](#review-of-the-adaptive-change), and every adaptive check below ran after that.
- **The functional and crash results still apply.** The last changes touched only the analysis, its tests and the two end-to-end scripts, which now keep their results. The binaries, runner, profiles and `device.sh` did not change, so the functional and crash tests were not repeated.
- **The two end-to-end checks ran last,** with the final analysis. Each recorded the hashes of the 10 code files it ran (`validation/provenance-code.sha256`, `smoke-adaptive-code.sha256`), and all 10 match the package's files and `SHA256SUMS`.
- **Their results directories are kept** (`validation/provenance-results/`, `smoke-adaptive-results/`): config, runs, summary and the side records. That way the analysis can be run again on real results without running the benchmark.
- **Two scripts changed after their runs, without changing what was run:**
  - `tests/functional-reuse.sh` now calls its checker from a separate file, `tests/check-reuse.py`. The runs used the same parameters as today.
  - `tests/check-reuse.py` was reworded to call the flagged runs invalid. It was applied again to the kept output, with no new run.
- **Binary hashes:** the benchmark binary's hash depends on its build path, because the harness keeps debug information. Two builds of the `reuse` sources in different temporary directories gave `a9c95b28…` and `aa7dea75…`. That is why `.provenance` records the binary built for each results directory.

## The reuse benchmark against the published functional suite

`../pipeline-experiment/tests/functional.sh` (published, unchanged) with the `reuse` binary, on loop-mounted ext4 and XFS. Result: 31 of 32 as expected (`validation/functional-published-suite.txt`, `.jsonl`).

**The failure is kept as found.** It was `fe4-ab`: A+B's flush fell behind on the loop device, with 1.9 GB unsynced, no flush finished in the window, and 1,071,520 records never durable.

**Comparison afterwards** (`validation/ab-flush-alternation.txt`): the same case, alternating the published binary and this one, twice each. All four runs were clean.

| Run | Never durable | Unsynced max MiB | Flushes | Appends/s |
|---|---:|---:|---:|---:|
| published 1 | 0 | 108 | 14 | 248,064 |
| follow-up 1 | 0 | 171 | 15 | 292,795 |
| published 2 | 0 | 83 | 7 | 142,779 |
| follow-up 2 | 0 | 95 | 10 | 190,800 |

The loop device's throughput varied threefold across these runs and the failed one (142,779 to 423,957 appends/s). The failure came from the device's flush lag, not from the counters. It is still a failed run, not a valid one.

## The reuse profile's rows: `tests/functional-reuse.sh`

The 18 rows of `reuse.tsv` on loop-mounted ext4 and XFS, with 8 MiB segments, 2-second runs and `--diskstat` on the loop device. A+B's flush trigger is one segment here (8 MiB); in the profile it is 64 MiB with 64 MiB segments.

**First attempt:** 33 of 36, kept in `validation/functional-reuse-first-attempt.txt`, copied from the console. Its raw output was not kept.
- **The sync-call check was wrong.** It allowed a difference of only two calls between segment syncs and sync calls. The counters are read just after the window's nominal edges, so a few syncs fall outside; the check now asks for 95 %.
- **A+B at 4 KiB 16 × 8 ran out of pool** on both filesystems. With the 64 MiB trigger on 8 MiB segments, its flush fell behind, with 674 and 342 MiB unsynced.

**Second run,** with the trigger at one segment. The final checker reports (`validation/functional-reuse.txt`, `.jsonl`):
- **34 of 36 clean:** every B acknowledgement covered by a sync over a non-zero count of checked batches, segments reused, sync calls and device flushes counted.
- **2 invalid as measurements:** A+B at 4 KiB 16 × 8, on both filesystems. Their pool ran dry while the flush lagged (30 and 31 segments not reused). In a native run `check-results` lists such a run as `RERUN`, and the analysis excludes it.
- **0 failed.**

## The runner and the analysis: `tests/provenance.sh`

On a temporary copy of the research tree, with a 72 GiB ext4 loop image, from the final sources and the final analysis. Result: 17 of 17 checks passed (`validation/provenance.out`).

**`run-followup.sh` refused to start:**
- with an unknown profile, or without `--target`;
- with a file changed against this package's `SHA256SUMS`;
- with a file changed in `../pipeline-experiment`;
- with a shared benchmark source changed against `e7b09f6d`;
- afterwards, with a changed file in an existing `work/<profile>/`.

**It ran the whole `reuse` profile once,** at 1 repeat of 2 s:
- 18 runs, all on reused segments, each with sync calls and device flushes;
- the expected source hash, a build record and `check-results`;
- device records with the write-cache state and the flush counter, naming the device whose counters the runs read.

**The analysis:**
- gave that run no reading and said why (`validation/smoke-reuse-analysis.md`);
- refused the results once the build record, or the device record, was moved away.
- **On the kept results it reported exactly the smoke run's missing repeats:** 72 runs (18 rows × repeats 2-5), with nothing unexpected or repeated. That checks its exact-matrix rule against real `run.sh` output.

On the loop device each segment sync reached the device as about one flush request. `bgroup` at 1 KiB 16 × 1 made 3,302 segment syncs, 3,304 sync calls and 3,306 device flushes a second (`validation/smoke-reuse-analysis.md`). NVMe with FUA, journal commits or flush merging can give other ratios. That is what the native runs measure.

## Adaptive group sync: `tests/functional-adaptive.sh`

`badapt` on loop-mounted ext4 and XFS, 3-second runs, each under a 60-second time limit, with the final adaptive binary. Result: 26 of 26 as expected (`validation/functional-adaptive.txt`, `.jsonl`). The run before the fixes was also 26 of 26; it is kept in `functional-adaptive-before-review.*`.

| Case | Expected | Result |
|---|---|---|
| The six cells, reused segments | clean, 0 uncovered acknowledgements, segments reused | as expected on both |
| Changing load, 16 × (1/8) | clean; both modes used, switching | as expected on both |
| Extending files (`--prealloc no`) | clean | as expected on both |
| 16 × 512 with `--pipe-max-mib 1` | unsynced at most twice the bound | as expected on both |
| `acknosync`, `ackearly`, `skipfile`, `nosync` | flagged by the event checker | flagged on both |
| Any run | finishes within 60 s (no hang at shutdown) | all did |

**How the mode behaved,** 1 KiB on ext4 (loop device, not NVMe):
- **At 16 × 1:** most batches waited, 7,773 plain against 978 pipelined, at 14.3 records per write. It was 7.5 before the fix, and that difference is how the wait problem showed up in the data.
- **At 16 × 8:** the modes alternated, with 4,679 plain, 4,681 pipelined and 9,357 switches in 3 seconds, in full 64-record batches.

## The published crash tests, with `badapt`

`../pipeline-experiment/tests/crash-run.sh` (published, unchanged) on the simulated volatile-cache NBD device. The benchmark it ran was `tests/badapt-as-bpipe.sh`, which runs the adaptive binary with `--contract badapt` wherever `crash.py` asks for `bpipe`. Cases: `bpipe`, `bpipe-recycle`, `bpipe-acknosync`, `bpipe-flushfail-lose` and `bpipe-writefail`, 2 repeats, ext4 then XFS.

Result with the final adaptive binary (`validation/crash-adaptive-summary.txt`, `crash-adaptive-*.log`):
- **12 of 12 protocol and fault cases as expected:**
  - intact after power cuts on preallocated and reused segments;
  - a failed flush that drops the cache, and a failed write, each stopped with exit 4 and its cause.
- **3 of 4 negative-control runs** (`acknosync`) lost acknowledged data. On XFS that was 1 of 2, which meets the published rule of at least one loss per filesystem.

Before the fix: 12 of 12, and 4 of 4 (`crash-adaptive-before-review-summary.txt`). `ackearly` was left out here, because its loss on XFS depends on timing. The event checker flags it in every run (above).

## The adaptive profile end to end: `tests/smoke-adaptive.sh`

Once through `run-followup.sh`, `run.sh`, the patched `summarize.py`, `check-results.py` and the analysis, at 1 repeat of 2 s, from the final sources. Result: 11 of 11 checks (`validation/smoke-adaptive.out`):
- **28 runs:** 7 with `badapt` and 4 with the changing load.
- **Provenance:** `config.txt` records the adaptive profile's expected source hash, `832e0d73…`. Every run used the binary built from it (`6f81b53d…` in that build), and `.provenance` records the same.
- **Device:** the device record names the device whose counters the runs read.
- **The changing-load rows** run 16 producers at 1 and 8 outstanding, with a queue of 128. Only `badapt` records decisions.
- **Outputs:** `summary.md` keeps the adaptive and changing-load rows apart. The analysis has the adaptive table and gives the run no reading (`smoke-adaptive-analysis.md`, `smoke-adaptive-summary.md`).
- **The exact-matrix rule:** on the kept results the analysis reported 112 missing runs (28 rows × repeats 2-5), with nothing unexpected or repeated. So the changing load, A+B's flush settings and the queue sizes map onto the profile's rows.

Earlier runs of this check, before the adaptive fixes and then with the previous analysis, also passed. This run replaces them.

## Review of the adaptive change

The adaptive change was reviewed against the hazards listed in the README. The review found nothing that breaks durability, failure handling or shutdown, and four issues, all fixed before the adaptive runs above:
1. **The wait ended on any finished round,** not on the round covering its own batch. While the syncer was busy, the appender stayed a batch ahead and recorded the decision as plain. It now waits until the durable LSN reaches its batch's LSN, which under `badapt` only the syncer advances.
2. **The wait ignored the stop flag,** so a syncer that died could have hung shutdown. The wait now also ends on stop.
3. **The syncer signalled the appender after every round,** under `bpipe` too. It now signals under `badapt` only, so the adaptive profile's `bpipe` rows run the same code as `reuse`'s.
4. **The wait's measurement was recorded while holding the lock,** into an unreserved vector. It is now recorded after the lock is released, with capacity reserved.

Two smaller points:
- A depth of 0 in a schedule made a producer spin; it is now refused.
- It also noted an issue that `badapt` shares with the published `bpipe` and `bgroup`, left as published. If another thread poisons the run between the syncer's poison check and its acknowledgements, those acknowledgements fall after the failure time, and the event checker counts them as uncovered. It needs a failure, so it affects only runs that are already invalid. It can only add uncovered counts, never hide them.

## The analysis: `test_analyze_followup.py`

29 tests, run with `python3 -I -B test_analyze_followup.py`. They cover:
- **The exact matrix:**
  - the profile's configurations and repeats;
  - a missing run, an unexpected run, a substituted one (depth 8 replaced by 999 with the counts unchanged), and a duplicate;
  - a changed profile file;
  - 50 records of real benchmark output from the functional runs, mapped onto profile rows.
- **Attempts and devices:**
  - two attempts on one device that reach opposite conclusions: both kept, no recommendation;
  - a missing cell, and a missing filesystem: no recommendation;
  - complete, consistent results: a method;
  - two devices with the same cache facts: kept apart, choice differing by device;
  - fixed methods that split, without adaptive group sync (the better worst cell) and with it (adopted);
  - adaptive group sync not adopted after an event-checker failure.
- **The device:**
  - the four cache facts reported apart;
  - NVMe facts unverified without a root record;
  - contradictions (flushes counted under write through; an enabled cache that the kernel sends no flushes to);
  - write through alone not taken to mean the drive has no cache;
  - a root record for another device ignored;
  - missing or mismatched device records.
- **The tables:**
  - flushes per sync call and flush time, and `n/a` (never zero) without flush counters;
  - provenance mismatches;
  - runs excluded for uncovered acknowledgements or reuse misses;
  - the verdict rule;
  - the adaptive profile's pairing and changing load;
  - a changed published analysis, refused.

## Limits

- **The environment:** loop devices and an NBD device on one arm64 kernel (6.10). No NVMe, no x86-64, no real power loss.
- **Flush counts** on the loop device say nothing about how an NVMe device and its filesystem turn syncs into flushes.
- **Not run here:** the adaptive mode's speed, its cost at 16 × 8 and whether it needs hysteresis. That is what the native runs answer.
- **Memory:** at the run limit, the decision log's entries take 403 MB. The memory allocated for them can be more, because of capacity doubling, the moment of reallocation and the summary's temporary copies (README, "Instrumentation and fairness"). None of this was measured.
- **Scope:** this tests the harness, not KiviDB's disk module.
