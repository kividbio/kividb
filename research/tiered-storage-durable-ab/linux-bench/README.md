# Append-contract benchmark (X06)

One question: **what does each append contract cost on this machine's storage?** Four configurations share one record format, one appender, one root thread and one storage path:

| Configuration | An append completes when | Durable when |
|---|---|---|
| `bsync1`: B only, sync per append | its record is written and `fdatasync`ed, one record per write | at completion |
| `bgroup`: B only, group sync | its group (up to `group` records waiting in the queue, no added wait) is written and `fdatasync`ed | at completion |
| `ab`: A+B, root sync | its group is written | when the next root publication (every `root_ms`) syncs it |
| `ab` with `bg_flush_mib` > 0: A+B, background flush | its group is written | when a root, or a flush triggered by `bg_flush_mib` of unsynced data, syncs it |

Common to all four:
- **Root publication.** Every configuration publishes a root every `root_ms`: a 4 KiB checkpoint file written, synced, renamed, and its directory synced. Only under `ab` does that also sync segments.
- **Record format.** Records are packed inside a write; the write is padded to 4 KiB.
- **Acknowledgement.** B configurations never acknowledge before a successful sync (the run aborts on a sync error).

It isn't KiviDB, and it isn't the production disk module. It writes synthetic records only. Garnet's cold-SET figure is a reference point, not an equivalent workload or a pass mark.

## Requirements

- **Linux.** Direct I/O is implemented for x86-64 and aarch64; buffered I/O works anywhere.
- **Rust** (`cargo`; https://rustup.rs). The crate has no dependencies, so the build needs no network.
- **python3** for the summary (optional; summarize on another machine otherwise).
- Optional: `nvme-cli` and `xfsprogs`, for device details.
- A **dedicated, idle** machine with a local NVMe filesystem mounted for testing. Run ext4 and XFS as separate runs.
- Free space of at least `--max-gib` (default 16) + 2 GiB.

## Run it in three steps

```sh
cd linux-bench          # or ab-bench/ from the release tarball (check it first: sha256sum -c PACKAGE.sha256.files)

# 1. About 1 minute. Checks that the build, the probe, both I/O modes and the cleanup work on this machine.
./run.sh --target /mnt/nvme0/ab-bench --profile smoke --io both --repeats 1

# 2. About 30 minutes (12 configurations × 3 repeats × 2 I/O modes, 10 s each). The four configurations at
#    1 KiB and 4 KiB at saturation, and at one equal offered load.
./run.sh --target /mnt/nvme0/ab-bench --profile short --io both

# 3. About 3 hours (55 configurations × 3 × 2, 20 s each). Value size, concurrency, group size, root
#    interval, background flush, backpressure, two offered loads.
./run.sh --target /mnt/nvme0/ab-bench --profile standard --io both
```

Look at step 2's `summary.md` before paying for step 3.

### Targeted comparison (direct I/O, ext4 and XFS)

`profiles/targeted.tsv` is a small, separate session that tests whether group sync closes the gap to A+B once its batches can fill. 25 configurations, direct I/O only:

| Group | Rows | Question |
|---|---|---|
| A | group sync and A+B (64 MiB flush) at 16×1, 64×1 and 16×8, 1 KiB and 4 KiB, closed loop | Does group sync close the gap when 64 or 128 appends are outstanding? |
| B | the 64×1 rows with preallocated segments (`prealloc` column `yes`) | Is the per-sync filesystem journal commit caused by the growing file? |
| C | group sync, A+B, and A+B with size+age flush at 20,000 and 50,000 appends/s (64×8, open loop) | Latency and durability at equal offered load, near group sync's knee |
| D | A+B with size+age flush (10 ms) at saturation and at 1,000/s | The cost and benefit of an age trigger, a separate policy |

Run the same profile once on each filesystem, each in its own session. The script never formats anything; prepare and mount the filesystems yourself.

```sh
# ext4, about 35 minutes
./run.sh --target /mnt/nvme0/ab-bench --profile targeted --io direct --repeats 3 --max-gib 64
# XFS (same device, reformatted by you, or another device of the same model), about 35 minutes
./run.sh --target /mnt/nvme0/ab-bench --profile targeted --io direct --repeats 3 --max-gib 64
```

`--profile targeted` refuses any `--io` other than `direct`. Before every recorded run, the script waits until the device has written under 1 MiB, with nothing in flight, for three samples 0.5 s apart (`--quiesce-s`, default 60 s), and logs the wait in `order.tsv`. Each repeat begins with one unrecorded warm-up run (`--block-warmup N`, default 1), written to `warmup.jsonl`.

### Safety

- `--target` must be a **new** directory, at least two levels deep, on the filesystem to test. The script creates it, writes only there, deletes only the files the benchmark created, and removes the directory at the end.
- It refuses:
  - system and home directories, relative paths, and existing directories it didn't create (or that aren't empty);
  - `tmpfs`, `overlay`, network and FUSE filesystems (`--allow-fs-type T` overrides);
  - the root filesystem (`--allow-root-fs` overrides);
  - too little free space;
  - a load average above 1.0 (`--force-busy` overrides, and the run says so in `config.txt`);
  - direct I/O when the probe fails.
- It never drops caches, changes CPU governors, or touches anything outside `--target`. One run at a time per package (a lock file).

### Options

| Option | Values |
|---|---|
| `--profile` | `smoke`, `short`, `standard`, `targeted` (direct only) |
| `--io` | `buffered`, `direct`, `both` |
| `--block-warmup N` | unrecorded warm-up runs at the start of each repeat and I/O mode; default 1 |
| `--quiesce-s S` | longest wait for the device to go idle before each run; default 60 |
| `--repeats N` | default 3 |
| `--duration S`, `--warmup S` | default 10/3 for short, 20/5 for standard |
| `--max-gib G` | caps the bytes one run writes; a run that hits it is marked `truncated` |
| `--prealloc yes` | `fallocate` each 64 MiB segment up front; a profile row's `prealloc` column overrides it |

Configurations run in a fresh random order each repeat.

Profile rows are `contract value producers depth group root_ms bg_flush_mib queue [rate [prealloc [bg_flush_ms]]]`. `bg_flush_ms` adds an age trigger to A+B's background flush: it also syncs once the oldest unsynced append is that many milliseconds old. Run labels include `-t<bg_flush_ms>` and `-a<prealloc>`.

## What is measured

**Two load models:**
- **Closed loop** (`offered` = `closed`): each producer keeps `depth` appends outstanding and submits the next as soon as one completes. This measures capacity. Latency runs from submission and includes queueing and backpressure, but at saturation it is a service time.
- **Open loop** (`offered` = a rate): appends fall due on a fixed schedule. Latency runs from the **due** time, so waiting for a free slot or a full queue counts. This is the fair latency comparison: the same offered load for every configuration.
  - Appends that fall due in the window but are never sent (`unsent_in_window`) count in the latency distribution as completing at the end of the run. That is a lower bound.
  - So do appends submitted in the window but never completed (`unfinished_at_end`). This only happens if the appender aborts. A run stopped by `--max-gib` still completes everything it accepted.
  - A run whose completions fall below 95% of the offered rate is marked `overloaded`. Its latency describes a growing backlog, not a steady state.

**Throughput** counts completions inside the measurement window, by completion time. Latency samples are the appends due (open loop) or submitted (closed loop) inside the window. Under overload the two sets differ: completions in the window are mostly appends that fell due earlier.

A run marked `truncated` stopped early at `--max-gib`. Its throughput and latency are not valid. Rerun it with a larger budget.

**Direct I/O is verified, not assumed.** Before any direct run, `bench probe` writes 8 MiB with O_DIRECT on the target filesystem and checks two things:
- `statx(STATX_DIOALIGN)`: the alignment must be at most 4096 bytes when the kernel reports it;
- `mincore`: how many of the file's pages stayed in the page cache.

It prints `direct_io_verdict: confirmed` only if the writes left at most 1% of pages cached and the alignment fits. `run.sh` refuses `--io direct` otherwise. Example: tmpfs on Linux 6.10 accepts O_DIRECT but keeps every page cached, so it is reported `NOT_CONFIRMED`. After every run, `segment_pages_resident_fraction` records the same measure for the segment files still on disk (about 0 for direct, about 1 for buffered). `summary.md` lists any direct run above 1% as not direct I/O.

**Write amplification** is split:
- segment-file bytes / payload = 1 + record overhead (header and CRC) + batch padding (alignment to 4 KiB);
- segment headers and checkpoint files, counted separately;
- device bytes / payload, from `/sys/class/block/<dev>/stat`. This adds filesystem metadata and journal, and anything else writing to that device during the window.

Fields per run (`runs.jsonl`, one JSON object per line):

| Group | Fields |
|---|---|
| Load | offered and achieved appends/s, `overloaded`, `unsent_in_window`, `unfinished_at_end`, `truncated`, schedule lag |
| Latency | append and durable latency (p50/p95/p99/p99.9/max); append p99 during root publication against outside it |
| Sync and roots | syncs/s, sync duration, bytes per sync; roots and flushes with their duration and bytes |
| Exposure | unsynced bytes max and mean (sampled every 2 ms; includes padding); queued appends and queued bytes |
| Cost | producer time blocked on a full queue; CPU µs per append and cores used; max RSS |
| Bytes | write amplification and its parts; records per write; `batch_records` (records per segment write, p50 to max) |
| Durability check | `acks_before_durable`: group-sync acknowledgements sent before a sync covered the record. It must be 0; `summary.md` marks any run where it isn't as invalid |
| Flush policy | `bg_flush_mib`, `bg_flush_ms`, `flushes`, `age_flushes` |
| I/O mode | `io`, `segment_pages_resident_fraction`, `segment_pages_checked` |

Raw files per run go in `raw/<run>/`:
- `appends.csv`: submit or due time, completion time, LSN; up to 200k sampled rows;
- `roots.csv`;
- `syncs.csv`;
- `series.csv`: unsynced bytes and queue depth every 2 ms.

**Output.** Results go to `results/<host>-<UTC time>/`:
- `env.txt`: kernel, CPU, memory, governor, mount, block-device queue settings, NVMe model, firmware and volatile write cache;
- `config.txt`: options, target and device, and the exact source: `git_commit`, branch and dirty-file count when run from a checkout, `package_sha256` when run from the tarball, `source_sha256` (a hash of every source file, the same for a checkout and the tarball of one version), `bench_binary_sha256`, `rustc`, and the command line;
- `direct-io-probe.txt`;
- `runs.jsonl`;
- `raw/`;
- `summary.md`;
- `errors.txt`;
- `order.tsv`: execution order, start and end time, and the quiet-device wait before each run;
- `warmup.jsonl` and `warmup-raw/`: the unrecorded warm-up runs;
- `<host>-<UTC time>.tar.gz` and `.sha256` beside the directory: everything above in one archive.

**Check before analysing:** `python3 -I check-results.py results/<host>-<UTC time>`. It reports:
- `ERROR` for an incomplete result set, or a group-sync run that acknowledged before its sync (exit 1);
- `RERUN` for runs that aren't valid measurements: truncated, or direct I/O not confirmed (exit 2);
- `FLAG` for things to investigate: cv above 10%, overload, a device that didn't go quiet, an age trigger that never fired.

Flags never mean "discard": look at `order.tsv` and the run's `raw/series.csv` first.

**Please send back** the whole directory, plus the instance type and the disk you used.

## Limitations

- **Direct I/O.** O_DIRECT with 4096-byte buffers and offsets, on Linux x86-64 and aarch64 only.
  - A filesystem that needs more than 4096 is refused, not handled.
  - Where the kernel doesn't report `STATX_DIOALIGN` (before Linux 6.1, or some filesystems), only the 4096-byte probe write and the page-cache check stand behind "confirmed".
  - The alignment isn't checked against the device's physical block size, which `env.txt` records. Writes smaller than a physical block would make the drive read-modify-write.
- **Buffered I/O** goes through the page cache. Its append latency for `ab` is a memory copy.
- **`fdatasync` is the only barrier.** There is no `RWF_DSYNC`/FUA path and no io_uring. Segments grow by writing unless `--prealloc yes`.
- **One appender thread and one store.** No reads, no compaction, no checkpoint capture work beyond the 4 KiB file. The real module's costs would add to these.
- **CPU and RSS are for the whole process**, producers included.
- **Device counters include other activity** on that device during the window.
- **Not checked:**
  - x86-64 (neither built nor run);
  - any NVMe drive;
  - XFS;
  - `--prealloc yes`;
  - the `short` and `standard` profiles end to end.

  Only aarch64 Linux in Docker on ext4 has run the smoke profile.

## Reading the summary

- Compare `ab` against `bgroup`, not only against `bsync1`. Group sync is the fair B-only baseline.
- An `ab` row only means something together with its durable latency and its unsynced-bytes maximum. That is what it trades for its append latency.
- Rows marked `overloaded`, `truncated` or `not_durable_at_end`, runs with unsent or unfinished appends, direct runs that weren't direct, and configurations whose append rate varies by more than 10% between repeats, are flagged.
- For latency at equal load, use the open-loop rows (`offered` a number). For capacity, use the closed-loop rows' appends/s.
- For anything about device bytes, prefer a quiet machine. The device counter sees every writer.
