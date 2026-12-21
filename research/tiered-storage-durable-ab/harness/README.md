# Durability-contract harness and append benchmark

A Rust crate with no dependencies and two binaries:
- `ab`: crash-consistency experiments for two durability contracts of the tiered-storage disk module;
- `bench`: their append cost on real files.

Tested with rustc 1.97.1 (macOS aarch64) and 1.100.0 (Linux aarch64).

| Contract | Append completes when | A root (checkpoint) needs |
|---|---|---|
| B only (`bonly`) | the record is written and `fdatasync`ed; a new segment's directory entry is synced first | nothing more: what it names is already durable |
| A+B (`ab`) | the record is written | `fdatasync` of every named segment past its last good sync, and a sync of the store directory if a named segment's entry isn't durable yet |

The contracts share everything else: the segment and record format, the checkpoint locators (segment, nonce, offset, length, CRC), the workload, the engine simulator, recovery and the checker.

## Layout

| File | What |
|---|---|
| `src/model.rs` | `ModelDisk`: a deterministic in-memory filesystem that logs every operation, with fault injection and crash-state enumeration |
| `src/disk.rs` | The `Disk` seam; `RealDisk` (real files) for process-exit runs |
| `src/store.rs` | Segments, extent table, both contracts, batched appends, roots, retirement, copy-out compaction, degraded state |
| `src/engine.rs` | Engine simulator: the order of KiviDB's checkpoint, AOF turn-over and recovery (see `../NOTICE`); AOF `always`, `everysec` (sync every 3 writes) and off; MISCONF after a failed AOF sync; the random workload |
| `src/check.rs` | The promise markers and the checker: recovery must equal an allowed prefix of the write history |
| `src/canary.rs` | Small programs with known crash bugs, used to check the crash layers themselves |
| `src/crc.rs` | CRC32C (hardware on x86-64 SSE4.2 and aarch64 CRC, table otherwise; tested against a bitwise reference) |
| `src/bin/ab.rs` | Crash experiments |
| `src/bin/bench.rs` | Append benchmark |

## The crash model, in short

- Synced data and synced directory entries survive a crash.
- Each unsynced 512-byte piece of a write may or may not survive.
- Unsynced directory operations survive per `--order`:
  - `ordered`: within each directory, a prefix, in issue order; the engine directory and `store/` are independent;
  - `weak`: any subset.
- A failed `fdatasync` leaves its writes in limbo: they may or may not survive, and later syncs don't cover them. With `synclost` the device also dropped them. A failed directory sync leaves its operations in limbo the same way.
- Faults (`--faults`):

  | Fault | What it does |
  |---|---|
  | `partial` | 8% of segment writes are short, EIO after part of the data, or ENOSPC |
  | `sync` | 6% of segment syncs fail |
  | `synclost` | the same, with the bytes lost |
  | `dirsync` | 15% of store-directory syncs fail |

- Crash states are enumerated exhaustively when there are at most `--budget` of them at a crash point. Otherwise the run samples `--budget` states with a fixed seed, made of:
  - "everything survived" and "nothing unsynced survived";
  - single-piece deviations from those two;
  - random subsets.

  Each matrix row reports the share of crash points that were enumerated exhaustively.

**The model is not ext4 or XFS, and no result from it is evidence of power-loss durability.**

## Crash experiments (`ab`)

```sh
cargo build --release
B=./target/release/ab
$B canaries                                   # check the crash layers against known-buggy programs
$B l1-canaries --dir /tmp/ab-l1               # the same with real files and process exit (can't see durability bugs)
$B matrix --seeds 30 --steps 120 --budget 24  # both contracts, every AOF mode and fault kind, then the negative controls
AB_TURNOVER_DIRSYNC=1 $B matrix --seeds 30 --steps 120 --budget 24   # with a directory sync inside the AOF turn-over
$B crash --mode ab --aof always --faults sync --headroom 0 --seeds 30   # one configuration
$B recovery-crash --mode ab --aof always --faults sync --seeds 10 --budget 16
$B progress                                   # checkpoint progress after one failed sync
$B rebuild                                    # the same with a live rebuild from the retained checkpoint and AOF
$B l1 --dir /tmp/ab-l1 --mode ab --aof always --seed 4 --steps 120     # process-exit layer on real files
```

- `--headroom N` is how many affected keys the degraded state may bring back into memory. With 0, roots actually have to deal with affected extents.
- Every violation names a seed and a crash point, and `crash --seed S --seeds 1 ...` reruns it.

Negative controls (`--mutant`), each a deliberately broken variant:
- `skip_append_sync`, `skip_root_data_sync`, `skip_root_dir_sync`;
- `ignore_failed_segment`, `retry_sync_as_proof`, `extent_rule_too_permissive`;
- `short_write_installs`;
- `reclaim_ignores_roots`, `retire_before_install_sync`;
- `root_failure_drops_prev`.

## Append benchmark (`bench`)

`bench run` refuses any directory that doesn't contain a `.ab-bench-run` marker and nothing else; `../linux-bench/run.sh` prepares one. Use that script rather than calling `bench` directly. Its README lists every option and metric.
