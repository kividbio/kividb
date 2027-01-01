# Group-commit follow-up results

## ext4, block layer write back, reuse: f5858dbb1a89-20261225T120433Z

- Device f5858dbb1a89:loop0 (n/a, firmware n/a), kernel `6.10.14-linuxkit`, mount options `rw,noatime`, 18 runs
- Write cache, each fact from its own source:
  - block layer (`queue/write_cache`): `write back`: the kernel sends flush and FUA requests
  - NVMe volatile write cache (`vwc` bit 0): not an NVMe device
  - its current state (feature 0x06): not an NVMe device
  - device flush requests counted: 1,778 a second (median of valid B runs)
  - together: consistent
- Built by `rustc 1.100.0 (0ef1bc386 2026-11-09)`, bench binary sha256 `d91a6c0ef5b85c474d963a7797e8f3792c93525b64ce098c04347a2985b30f32`
- Provenance: repeats=1, expected 5; duration=2, expected 10; warmup=0.5, expected 3; quiesce_s=5, expected 60; force_busy=yes, expected no; run.sh ran with extra options: --duration --force-busy --quiesce-s --warmup; 72 runs of the profile missing, such as ab 1024 B 16x1 cap 64 root 1000 ms flush 64 MiB/0 ms queue 16 recycle closed rep 2
- Invalid runs: 2 of 18
  - `direct-ab-v4096-p16-d8-g64-r1000-f64-t0-q0-o0-arecycle-rep1`: A+B flush fell behind (unsynced max 2,906 MiB, never synced 343,872); 23 segments not reused
  - `direct-ab-v4096-p64-d1-g64-r1000-f64-t0-q0-o0-arecycle-rep1`: A+B flush fell behind (unsynced max 138 MiB, never synced 0)

### Throughput and latency (medians of valid runs)

| Cell | Contract | Valid | Appends/s (min-max) | CV % | Append p99 ms | Append p99.9 ms | Durable p99 ms | CPU us per append | Device B per payload B |
|---|---|---|---|---|---|---|---|---|---|
| 1 KiB, 16x1, cap 64, recycle, closed | bgroup | 1 of 1 | 42,705 (42,705-42,705) | 0 | 2.909 | 8.734 | 2.909 | 8.69 | 1.24 |
| 1 KiB, 16x1, cap 64, recycle, closed | bpipe | 1 of 1 | 29,056 (29,056-29,056) | 0 | 2.755 | 4.310 | 2.755 | 15.20 | 1.66 |
| 1 KiB, 16x1, cap 64, recycle, closed | ab | 1 of 1 | 167,612 (167,612-167,612) | 0 | 0.151 | 0.427 | 339.511 | 10.03 | 1.25 |
| 1 KiB, 64x1, cap 64, recycle, closed | bgroup | 1 of 1 | 92,976 (92,976-92,976) | 0 | 2.956 | 3.781 | 2.956 | 8.51 | 1.04 |
| 1 KiB, 64x1, cap 64, recycle, closed | bpipe | 1 of 1 | 90,772 (90,772-90,772) | 0 | 2.445 | 3.576 | 2.445 | 11.83 | 1.33 |
| 1 KiB, 64x1, cap 64, recycle, closed | ab | 1 of 1 | 240,708 (240,708-240,708) | 0 | 0.495 | 4.675 | 374.527 | 9.64 | 1.04 |
| 1 KiB, 16x8, cap 64, recycle, closed | bgroup | 1 of 1 | 168,224 (168,224-168,224) | 0 | 3.162 | 5.940 | 3.162 | 1.73 | 1.06 |
| 1 KiB, 16x8, cap 64, recycle, closed | bpipe | 1 of 1 | 124,824 (124,824-124,824) | 0 | 4.105 | 6.316 | 4.105 | 4.17 | 1.12 |
| 1 KiB, 16x8, cap 64, recycle, closed | ab | 1 of 1 | 682,026 (682,026-682,026) | 0 | 1.011 | 6.875 | 171.094 | 2.19 | 1.06 |
| 4 KiB, 16x1, cap 64, recycle, closed | bgroup | 1 of 1 | 8,787 (8,787-8,787) | 0 | 9.460 | 21.570 | 9.460 | 13.15 | 1.08 |
| 4 KiB, 16x1, cap 64, recycle, closed | bpipe | 1 of 1 | 24,064 (24,064-24,064) | 0 | 5.236 | 7.371 | 5.236 | 14.35 | 1.24 |
| 4 KiB, 16x1, cap 64, recycle, closed | ab | 1 of 1 | 133,099 (133,099-133,099) | 0 | 0.249 | 6.729 | 225.105 | 10.90 | 1.08 |
| 4 KiB, 64x1, cap 64, recycle, closed | bgroup | 1 of 1 | 84,918 (84,918-84,918) | 0 | 2.870 | 7.256 | 2.870 | 9.27 | 1.02 |
| 4 KiB, 64x1, cap 64, recycle, closed | bpipe | 1 of 1 | 72,220 (72,220-72,220) | 0 | 3.453 | 14.039 | 3.453 | 12.62 | 1.12 |
| 4 KiB, 64x1, cap 64, recycle, closed | ab | 0 of 1 | n/a (n/a-n/a) | 0 | n/a | n/a | n/a | n/a | n/a |
| 4 KiB, 16x8, cap 64, recycle, closed | bgroup | 1 of 1 | 112,736 (112,736-112,736) | 0 | 4.086 | 5.669 | 4.086 | 2.50 | 1.02 |
| 4 KiB, 16x8, cap 64, recycle, closed | bpipe | 1 of 1 | 116,741 (116,741-116,741) | 0 | 4.192 | 7.087 | 4.192 | 4.58 | 1.04 |
| 4 KiB, 16x8, cap 64, recycle, closed | ab | 0 of 1 | n/a (n/a-n/a) | 0 | n/a | n/a | n/a | n/a | n/a |

### Syncs, batches and device flushes (medians of valid runs)

Segment syncs are the contract's own fdatasync calls; sync calls are every fsync and fdatasync the bench made (directories and checkpoints too); device flushes are flush requests the block layer counted for the whole device, from any process. n/a means not reported (no device counter, or a kernel without flush counters), never zero.

| Cell | Contract | Segment syncs/s | Sync p50 / p99 us | Records per write | Records per sync | Queued max | Unsynced max KiB | Sync calls/s | Device flushes/s | Flushes per sync call | Flush ms |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 KiB, 16x1, cap 64, recycle, closed | bgroup | 3,302 | 95 / 2,015 | 12.9 | 12.9 | 16 | 16 | 3,304 | 3,306 | 1.00 | 0.235 |
| 1 KiB, 16x1, cap 64, recycle, closed | bpipe | 3,614 | 108 / 1,779 | 4.2 | 8.0 | 16 | 32 | 3,622 | 3,623 | 1.00 | 0.237 |
| 1 KiB, 16x1, cap 64, recycle, closed | ab | 7 | 7,261 / 25,509 | 12.1 | 23932.9 | 16 | 72,440 | 12 | 17 | 1.42 | 5.618 |
| 1 KiB, 64x1, cap 64, recycle, closed | bgroup | 1,512 | 344 / 2,150 | 61.7 | 61.6 | 64 | 68 | 1,514 | 1,516 | 1.00 | 0.431 |
| 1 KiB, 64x1, cap 64, recycle, closed | bpipe | 1,987 | 133 / 1,863 | 7.8 | 45.7 | 64 | 96 | 1,993 | 1,995 | 1.00 | 0.307 |
| 1 KiB, 64x1, cap 64, recycle, closed | ab | 8 | 11,285 / 24,131 | 61.2 | 29989.4 | 64 | 75,748 | 14 | 20 | 1.43 | 6.000 |
| 1 KiB, 16x8, cap 64, recycle, closed | bgroup | 2,627 | 211 / 1,810 | 64.0 | 64.0 | 128 | 68 | 2,636 | 2,640 | 1.00 | 0.310 |
| 1 KiB, 16x8, cap 64, recycle, closed | bpipe | 1,760 | 300 / 2,644 | 21.4 | 70.9 | 128 | 156 | 1,768 | 1,770 | 1.00 | 0.470 |
| 1 KiB, 16x8, cap 64, recycle, closed | ab | 24 | 11,559 / 27,059 | 63.9 | 29052.4 | 128 | 120,700 | 37 | 51 | 1.38 | 9.725 |
| 4 KiB, 16x1, cap 64, recycle, closed | bgroup | 694 | 228 / 7,118 | 12.7 | 12.6 | 16 | 68 | 698 | 698 | 1.00 | 1.339 |
| 4 KiB, 16x1, cap 64, recycle, closed | bpipe | 2,998 | 114 / 2,040 | 4.2 | 8.0 | 16 | 84 | 3,005 | 3,006 | 1.00 | 0.295 |
| 4 KiB, 16x1, cap 64, recycle, closed | ab | 19 | 10,987 / 36,857 | 12.0 | 7012.2 | 16 | 127,724 | 30 | 42 | 1.39 | 10.671 |
| 4 KiB, 64x1, cap 64, recycle, closed | bgroup | 1,382 | 283 / 2,291 | 61.6 | 61.5 | 64 | 260 | 1,394 | 1,400 | 1.00 | 0.465 |
| 4 KiB, 64x1, cap 64, recycle, closed | bpipe | 1,696 | 257 / 2,137 | 8.6 | 42.6 | 64 | 296 | 1,707 | 1,711 | 1.00 | 0.406 |
| 4 KiB, 64x1, cap 64, recycle, closed | ab | n/a | n/a / n/a | n/a | n/a | n/a | n/a | n/a | n/a | n/a | n/a |
| 4 KiB, 16x8, cap 64, recycle, closed | bgroup | 1,761 | 267 / 2,296 | 64.0 | 64.0 | 128 | 260 | 1,778 | 1,785 | 1.00 | 0.468 |
| 4 KiB, 16x8, cap 64, recycle, closed | bpipe | 1,736 | 290 / 2,275 | 22.9 | 67.2 | 128 | 548 | 1,754 | 1,762 | 1.00 | 0.482 |
| 4 KiB, 16x8, cap 64, recycle, closed | ab | n/a | n/a / n/a | n/a | n/a | n/a | n/a | n/a | n/a | n/a | n/a |

### Ratios of appends/s, paired within each repeat

Median of valid pairs (min-max, pairs); at least 3 of 5 pairs. "best" is the faster of bgroup and bpipe in the same repeat.

| Cell | bpipe / ab | bgroup / ab | bpipe / bgroup |
|---|---|---|---|

## Readings

- **ext4, f5858dbb1a89:loop0 (n/a, firmware n/a), f5858dbb1a89-20261225T120433Z (reuse): no reading.** repeats=1, expected 5; duration=2, expected 10; warmup=0.5, expected 3; quiesce_s=5, expected 60; force_busy=yes, expected no; run.sh ran with extra options: --duration --force-busy --quiesce-s --warmup; 72 runs of the profile missing, such as ab 1024 B 16x1 cap 64 root 1000 ms flush 64 MiB/0 ms queue 16 recycle closed rep 2. Its tables are diagnostics only.

## Choice of a method

No recommendation: no directory has a reading.
