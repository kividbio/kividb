# Large-batch comparison: does group sync close the gap once batches can grow?

A follow-up session for the append-contract benchmark in [`../linux-bench`](../linux-bench/README.md). The benchmark is used unchanged; this directory adds a profile, a script that runs it, and an analyzer. Like the rest of this directory it is research, marked "Not a Contribution" (see [`../README.md`](../README.md) and [`../NOTICE`](../NOTICE)).

## The question

Every native run so far capped a batch at 64 records for both contracts: every row of the `short` and `targeted` profiles has `group` = 64. At that cap, group sync (B only: write a batch, `fdatasync`, then acknowledge) reached about 0.53–0.68 of the throughput of A+B (acknowledge once written, sync at a root or background flush). That was at 16 producers × 8 outstanding, 1 KiB and 4 KiB, on ext4 and XFS.

These ratios and the other native figures below are derived from murtazayusuf's native run of the `targeted` profile on Azure L8s_v3 (22 December 2026, this benchmark at `e7b09f6d`), published at https://gist.github.com/murtazayusuf/3da25377637855d4a572ff9f6bb03651 (revision `c939429d`). The results are theirs and aren't copied here.

A sync's cost grows much more slowly than its batch, so a larger cap could shrink group sync's overhead. This session measures R = group sync ÷ A+B appends/s at caps 64, 256 and 1,024. Both contracts get the same cap, the same workload, and enough outstanding appends (16 × 128 = 2,048) to fill a batch of 1,024.

Estimate made before the run, not a result: a linear fit of native mean sync time against bytes puts R at cap 1,024 near 0.62 on XFS and 0.76 on ext4 (1 KiB). Using p50 sync time instead gives about 0.85 on XFS. Both are close to the thresholds below, so the session uses five repeats.

## Local validation in Docker (not a performance result)

The profile was run with 3 repeats in Docker Desktop on an Apple M3 Pro, on loop-mounted ext4 and XFS images, with this benchmark at `e7b09f6d`. The two 500,000/s rows were added afterwards and ran only in the script's smoke test.

It showed that the profile does what it should:
- In closed loop, batch occupancy p50 and p99 equal the cap (64, 256, 1,024) for both contracts on both filesystems.
- No run was truncated, no group-sync run acknowledged before its sync, and `check-results.py` passed both filesystems.
- The load generator wasn't the limit: `queued_mean` was 1,914–2,047 of 2,048, and `records_per_write` at least 1,023 at cap 1,024.
- Group sync's throughput rose with the cap: at 1 KiB, ext4 went 32.6k → 131k → 283k appends/s and XFS 59.9k → 183k → 383k. At 1 KiB, paired R rose with the cap in every repeat on both filesystems. Device bytes per payload byte fell, and at cap 64 matched native within 2%.

Its ratios say nothing about NVMe:
- A sync in the Docker VM costs about 1 ms plus about 1 ms per MiB, against 75–130 µs natively for a 64 KiB batch. That exaggerates the gain from batching.
- A+B's background flush fell behind. Unsynced data reached 0.1–10 GiB, against 64–65 MiB in every native run, and some runs ended with appends never synced. Only 5 of 48 A+B runs pass the validity rule below, so A+B's Docker throughput counts writes that never became durable.
- Run-to-run CV was 5–72%, and ext4 drifted between repeats.

It checked the mechanics and the analysis rules; only a native run can answer the question.

## Running it

You need:
- The same kind of machine as the earlier native runs: Linux on x86-64 or aarch64, idle, with a dedicated NVMe device.
- Rust 1.80 or newer on aarch64, 1.78 or newer on x86-64 (https://rustup.rs; with rustup, the repository's `rust-toolchain.toml` picks the current stable), with `cargo`, and `python3`. The crate has no dependencies, so nothing is downloaded after the clone.
- Each filesystem freshly made on the same device (or the same model), mounted `noatime`, with at least 66 GiB free (`--max-gib 64` + 2 GiB).
- About 2 GB free in the checkout for results. Keep the checkout off the device under test: the ext4 results stay in `work/` until you copy them, and reformatting for XFS would erase them. If it has to be on that device, copy the ext4 archive off first.

```sh
git clone --depth 1 -b research/tiered-storage-durable-ab https://github.com/Parikalp-Bhardwaj/kividb.git ab-batch
cd ab-batch/research/tiered-storage-durable-ab/batch-experiment

./run-batch.sh --target /mnt/nvme0/ab-batch-ext4     # ext4, about 30 minutes
# reformat as XFS and mount, wait for the load average to drop below 1.0, then:
./run-batch.sh --target /mnt/nvme0/ab-batch-xfs      # XFS, about 30 minutes

python3 -I analyze-batch.py work/linux-bench/results/<ext4 run> work/linux-bench/results/<xfs run> > work/analysis.md
```

`run-batch.sh` checks this directory against `SHA256SUMS` and checks that `../harness` and the `../linux-bench` scripts match `e7b09f6d`, the revision the earlier native runs used. It then copies them into `work/` (ignored by git) with `batch.tsv` as the `targeted` profile, so neither the benchmark nor `run.sh`'s profile list changes. It runs `run.sh --profile targeted --io direct --repeats 5 --max-gib 64` with your `--target`, then warns if the recorded `source_sha256` differs and runs `check-results.py`.

Everything `run.sh` refuses still applies: a `--target` that isn't a new directory, a root, tmpfs or network filesystem, a load average above 1.0, and unconfirmed direct I/O. Other `run.sh` options can go after `--target`, but any change to the profile, I/O mode, repeats, durations, `--max-gib`, preallocation, warm-ups or quiet-device wait, or `--force-busy`, means the results get no reading (rule 8).

Each filesystem runs 18 rows × 5 repeats = 90 recorded runs plus 5 unrecorded warm-ups, each with a 10 s window and 3 s warm-up: about 30 minutes. The earlier native session ran 78 runs in 22.5 minutes.

Please send back, for each filesystem:
- `work/linux-bench/results/<host>-<UTC time>.tar.gz` and its `.sha256` (about 200–250 MB). It holds everything `run.sh` wrote: `config.txt`, `env.txt`, `runs.jsonl`, `order.tsv`, `warmup.jsonl`, `summary.md` and `raw/*/{syncs,roots,series,appends}.csv`. The analysis needs `syncs.csv` for the mean sync time.
- `<host>-<UTC time>.check.txt`.
- The instance type, and the `mkfs` command and mount options used.

## How the results are read

These rules were fixed before the run. `analyze-batch.py` applies them.

1. **A+B validity.** The harness's flush trigger is soft, with no hard bound on unsynced data. An A+B run counts only if `not_durable_at_end` is 0, `unsynced_bytes_max` is at most twice `bg_flush_mib` (128 MiB), `roots` is at least 1 and `flushes` is above 0. Otherwise its throughput includes writes its flush never caught up with. `check-results.py` doesn't apply this rule. Runs that were truncated, unfinished, not direct I/O, or acknowledged before a sync are invalid too. Every figure uses valid runs only, except the load-generator check.
2. **R is paired within each repeat**, and the reading is the median of the valid pairs. A cell needs at least 3 valid pairs of 5. Run order is seeded by the repeat number, so it is the same on both filesystems.
3. **Write time per batch.** For group sync, 1 / syncs_per_s minus the mean sync time from `raw/*/syncs.csv` within the measurement window (p50 would hide the sync tail). For A+B, records_per_write / appends_per_s.
4. **Device-bound check.** If A+B's MB/s at a cap is within 10% between 1 KiB and 4 KiB, the device is the limit there, and an R near 1 says nothing about sync overhead.
5. **Per-record cost.** A least-squares fit of `t_write = a + n·c_rec + bytes·c_byte` over A+B's six closed-loop 16 × 128 cells. A cost per record rather than per batch raises R at large caps. A negative coefficient means the fit isn't usable.
6. **Load generator.** In closed loop, `records_per_write` should be at least 0.99 × the cap; otherwise the producers set the throughput, not the contract.
7. **Open loop.** The 750,000/s rows (C) are a capacity probe: a contract marked `overloaded` can't sustain that rate, and its latency is a lower bound, not a comparison. The 500,000/s rows (D) compare latency at a rate group sync may be able to hold.
8. **Provenance.** A results directory gets a reading only if its `config.txt` shows this package's `source_sha256`, the `targeted` profile with direct I/O, 5 repeats, the default durations, warm-ups, quiet-device wait and `--max-gib 64`, no preallocation, and no `--force-busy`. A missing `config.txt` or key counts as a mismatch. A blocked directory still gets its tables, as diagnostics, but no reading and no place in the comparison between filesystems; `analysis.md` says why it was blocked.

| Median paired R at cap 1,024 | Reading |
|---|---|
| ≥ 0.85 | Throughput no longer separates the contracts. Decide on simplicity, durable latency and device bytes |
| 0.7–0.85 | A+B keeps a modest lead. Weigh it against the machinery A+B needs |
| < 0.7 | The cap-64 reading stands |
| ext4 and XFS in different bands | Report both. The deployment filesystem decides |

A+B's figure is an upper bound, because it has no backpressure. Group sync's is a lower bound, because it doesn't overlap the next batch's write with the current sync.

Not tested here: a pipelined group commit, the engine's own per-key demotion cost, buffered I/O, preallocation and the age trigger (the `targeted` profile covers those three), and real power loss.

## Files

- `batch.tsv`: the profile, in the column format of `../linux-bench/profiles`. 18 rows in 9 pairs, each of group sync (`bgroup`) and A+B with a 64 MiB background flush, all with 1 s roots:
  - A: 1 KiB, closed loop, 16 × 8 at cap 64 (repeating the earlier native rows), then 16 × 128 at caps 64, 256 and 1,024;
  - B: 4 KiB, closed loop, 16 × 128 at caps 64, 256 and 1,024;
  - C: 1 KiB, cap 1,024, open loop at 750,000 appends/s;
  - D: 1 KiB, cap 1,024, open loop at 500,000 appends/s.
- `run-batch.sh`: verifies the sources, sets up `work/` and runs one filesystem.
- `analyze-batch.py`: applies the rules above to one or more results directories. Standard library only.
- `test_analyze_batch.py`: tests for the provenance rule, on a synthetic results directory: `python3 -I -B test_analyze_batch.py`.
- `SHA256SUMS`: checksums of the other files.
