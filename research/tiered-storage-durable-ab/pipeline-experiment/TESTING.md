# How the benchmark revision was tested

All of this was correctness testing. It ran in Docker on an Apple M3 Pro (Linux 6.10, arm64), and none of it is a performance measurement. The commands as run, every parameter and the build environment are in [`../RUNS.md`](../RUNS.md).

## Functional checks: `tests/functional.sh BENCH OUT`

These run on loop-mounted ext4 and XFS, 3-second runs, 1 KiB values, 16 producers × 64 outstanding, 4 MiB segments.

**The script requires of every correct variant:**
- 0 records acknowledged without a covering sync, over a non-zero number of checked batches (B contracts);
- nothing left unsynced or unfinished;
- no failure;
- no reuse misses, except in `pins`, where pinned files leave the pool by design.

| Case | What it checks | Expected |
|---|---|---|
| `bgroup`, `bpipe`; preallocated (`yes`), extending (`no`, the matrix's mode) and reused (`recycle`) segments; `bpipe` on growing (`grow`) segments | the protocols | clean |
| `ab` | A+B, for comparison | clean (the event checker doesn't apply) |
| `bound-1mib` (`--pipe-max-mib 1`, 8,192 outstanding) | the appender can't run further ahead of the syncer than the bound | unsynced at most twice the bound. It only binds where the device is fast enough to reach it |
| `pins` (`--pin-every 2`) | a segment a snapshot hard-links is never reused | at least one link checked, every linked file byte-identical |
| `neg-…-acknosync`, `neg-bpipe-ackearly`, `neg-bpipe-skipfile`, `neg-bpipe-nosync` | negative controls: acknowledging without a sync, before one, or after syncing the wrong file | flagged by the event checker |
| `neg-reusepinned` | negative control: reuse ignoring the link count | links checked, and linked files changed |

**Result:** 32 of 32 as expected, run with this package's own build (`validation/functional.jsonl`). On XFS the appender never reached the 1 MiB bound (unsynced at most 40 KB), so that case shows the bound only on ext4.

## Crash and fault tests: `tests/crash-run.sh BENCH OUT [REPEATS]`

**The device.** `tests/faultnbd.py` serves an NBD device with a volatile write cache. Writes become durable only on FLUSH or FUA; a simulated power cut keeps only what was made durable. It can also fail a flush (optionally dropping the cache) or a write.

**The check:**
- Each run logs every acknowledged batch, with a 64-bit hash of its bytes, before acknowledging it.
- After the cut the image is mounted (journal replay), and `bench verify` reads back every logged batch in a segment the run hadn't reclaimed.
- A different hash or a missing file is a lost acknowledged batch. A run that checks nothing is inconclusive, not a pass.

**The negative controls** stop themselves right after their first wrong acknowledgement (`--fault-stop`), so the cut lands where the fault matters.

**The pass rule:**
- every correct protocol is intact in every run;
- every fault case stops with exit 4 and its cause;
- the checker flags the retry;
- every negative control loses acknowledged data at least once on each filesystem.

The per-run counts are printed. `ackearly` gets 12 repeats instead of 3, because its loss depends on timing (below).

| Case (×3 repeats, ext4 and XFS) | Expected | Result |
|---|---|---|
| `bgroup`, `bpipe`, each preallocated, extending and reused; `bpipe` growing; random cut | intact | intact in all 42 runs |
| `acknosync`, `skipfile`, `nosync`, and `nosync`/`acknosync` on reused files | lose acknowledged data | lost in all 42 runs |
| `ackearly` (12 repeats) | lose acknowledged data | lost in 12 of 12 runs on ext4 and 4 of 12 on XFS |
| flush fails, with and without the cache dropped (`bpipe`, `bgroup`) | intact; the run must stop with exit 4 and cause "sync" | as expected in all 6 runs |
| a device write fails | intact; the run must stop with exit 4 and cause "write" | as expected in both runs |
| `retrysync`: retry a failed sync, acknowledge if the retry succeeds | lose acknowledged data | lost (the failing flush is held 0.3 s while writes continue) |
| `retrysync` run to the end | flagged by the event checker | flagged (about 710,000 records) |

**Result,** with this package's own build:
- **Last full run** (`validation/crash-ext4.jsonl`, `crash-xfs.jsonl`, `crash-summary.out`): 52 of 52 protocol, fault and checker cases as expected. It ran every case 3 times, so the negative controls lost data in 47 of 50 runs; the 3 misses were XFS `ackearly`, which this run reports as undetected.
- **`ackearly` was then raised to 12 repeats and run on its own** (`validation/crash-ackearly-*.jsonl`, `crash-ackearly-summary.out`), with the results in the table.
- **The device** reported `write_cache=write back`, `fua=1`.

## What the tests taught

- **A crash test alone gives false confidence.** In earlier rounds without `--fault-stop`, the negative controls often lost nothing. On ext4 and XFS any later sync usually covers a skipped one, because it acts as a device-wide flush and journal commit. The event checker catches every violation deterministically.
- **A CRC32C over records that each end in their own CRC32C is the same for every batch,** so an early verifier passed everything. The ack log now uses FNV-1a over the batch bytes, which also catches a lost batch that reads back as the previous record in a reused file.
- **A successful retry after a failed sync proves nothing.** The loss shows once writes land while the failing flush is pending.
- **On XFS, acknowledging what was written during a sync is usually, but not always, harmless.**
  - In the shipped runs, `ackearly` lost data in 4 of 15 XFS runs and 15 of 15 ext4 runs. The likely cause, not verified, is that the sync's own log force often covers writes that finished while it ran.
  - A protocol can't rely on that. The event checker flags the fault on every run.

## Provenance and analysis checks

These ran in Docker on ext4 loop devices, from a copy of the published branch with this directory added.

**`run-pipeline.sh` refused to start:**
- without `--profile` and `--target`, or with an unknown profile;
- with a file changed against `SHA256SUMS`;
- with `../harness` or a `../linux-bench` script changed against `e7b09f6d`;
- with a changed file in an existing `work/<profile>/`.

**It ran both profiles** through `run.sh`, `summarize.py`, `check-results.py` and the analysis, at 1 repeat of 2 s.
- **The analysis gave no reading for either profile,** as it should, and listed every reason: repeats, durations, the extra options and the incomplete run count (`validation/smoke-*-analysis.md`).
- **On the loop device, A+B's flush fell behind in 4 factors rows.** `check-results.py` listed those runs as `RERUN`, and the analysis excluded them.
- **These are not measurements.**

**From an unchanged copy, each profile assembled** `work/<profile>/` to its expected source hash and got as far as `run.sh`'s own refusal of an unsuitable target.

**`test_analyze_pipeline.py`'s 9 tests** cover:
- a valid matrix;
- a changed source hash, changed settings, a missing `config.txt`;
- an incomplete directory, an unknown filesystem, an extra `run.sh` option, a repeated `config.txt` key;
- a missing, mismatched or not-from-scratch build record;
- runs excluded for uncovered acknowledgements, a lagging A+B flush, or unmeasured page residency.

**`tests/provenance.sh`** ran 19 checks, all passed (`validation/provenance.out`). It works on a temporary copy, with three 2-second smoke runs of the matrix profile:
- **The three start-up refusals above.**
- **A stale build:** a binary built from a changed `bench.rs`, with the original source then restored under its old mtime.
  - Cargo keeps that binary, and the work tree still has the expected source hash.
  - `run-pipeline.sh` removed it and rebuilt, so no run used it, and `.provenance` records the binary `run.sh` ran.
- **The same stale binary through `run.sh` directly.** Every run used it, and the results still record the expected source hash. The analysis refuses them: there is no build record.
- **A source changed while `run.sh` was building.** `run-pipeline.sh` exits 2 and writes `PROVENANCE-MISMATCH`, with no `.provenance` or `.check.txt`, and the analysis gives no reading.

## Limits

- **A simulated device** on one arm64 kernel (6.10). No real power loss, no x86-64, no NVMe.
- **The harness, not KiviDB's disk module,** which needs its own crash and fault tests.
- **Loop devices and NBD** say nothing about performance; that is what the native session measures.
