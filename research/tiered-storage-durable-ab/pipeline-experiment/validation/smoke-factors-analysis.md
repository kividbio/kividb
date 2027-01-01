# Group-commit results

## ext4, factors: ccb3ce53be68-20261224T124610Z

- Device `loop0`, mount options `rw,noatime`, 27 runs
- Built by `rustc 1.100.0 (0ef1bc386 2026-11-09)`, bench binary sha256 `dcf2a7bc788838d6a96c6ddca3f9bf0f624312ff2d0f4ef52a05497daae5bc2d`
- Provenance: repeats=1, expected 5; duration=2, expected 10; warmup=0.5, expected 3; quiesce_s=5, expected 60; force_busy=yes, expected no; run.sh ran with extra options: --duration --force-busy --quiesce-s --warmup; 27 runs (27 distinct), expected 135: incomplete
- Invalid runs: 4 of 27
  - `direct-ab-v1024-p16-d8-g64-r1000-f64-t0-q0-o0-ano-rep1`: A+B flush fell behind (unsynced max 140 MiB, never synced 0)
  - `direct-ab-v1024-p16-d256-g1024-r1000-f64-t0-q0-o0-agrow-rep1`: A+B flush fell behind (unsynced max 132 MiB, never synced 0)
  - `direct-ab-v1024-p16-d256-g1024-r1000-f64-t0-q0-o0-arecycle-rep1`: A+B flush fell behind (unsynced max 277 MiB, never synced 0)
  - `direct-ab-v4096-p16-d256-g256-r1000-f64-t0-q0-o0-agrow-rep1`: A+B flush fell behind (unsynced max 409 MiB, never synced 0)

### Per cell and contract (medians of valid runs)

| Cell | Contract | Valid | Appends/s (min-max) | CV % | Append p99 ms | Durable p99 ms | Device B per payload B | Records per sync |
|---|---|---|---|---|---|---|---|---|
| 1 KiB, 16x8, cap 64, no, closed | bgroup | 1 of 1 | 58,592 (58,592-58,592) | 0 | 5.242 | 5.242 | 1.45 | 64 |
| 1 KiB, 16x8, cap 64, no, closed | bpipe | 1 of 1 | 7,696 (7,696-7,696) | 0 | 27.354 | 27.354 | 1.47 | 64 |
| 1 KiB, 16x8, cap 64, no, closed | ab | 0 of 1 | n/a (n/a-n/a) | 0 | n/a | n/a | n/a | n/a |
| 1 KiB, 16x8, cap 128, no, closed | bgroup | 1 of 1 | 81,789 (81,789-81,789) | 0 | 5.628 | 5.628 | 1.28 | 110 |
| 1 KiB, 16x256, cap 64, grow, closed | bgroup | 1 of 1 | 57,952 (57,952-57,952) | 0 | 127.515 | 127.515 | 1.25 | 64 |
| 1 KiB, 16x256, cap 64, grow, closed | bpipe | 1 of 1 | 498,772 (498,772-498,772) | 0 | 18.434 | 18.434 | 1.07 | 1,696 |
| 1 KiB, 16x256, cap 64, grow, closed | ab | 1 of 1 | 578,720 (578,720-578,720) | 0 | 16.598 | 193.006 | 1.06 | 29,685 |
| 1 KiB, 16x256, cap 64, no, closed | bgroup | 1 of 1 | 29,632 (29,632-29,632) | 0 | 302.534 | 302.534 | 1.44 | 64 |
| 1 KiB, 16x256, cap 64, no, closed | bpipe | 1 of 1 | 443,290 (443,290-443,290) | 0 | 23.184 | 23.184 | 1.08 | 1,723 |
| 1 KiB, 16x256, cap 64, no, closed | ab | 1 of 1 | 442,336 (442,336-442,336) | 0 | 30.843 | 289.069 | 1.06 | 28,472 |
| 1 KiB, 16x256, cap 64, recycle, closed | bgroup | 1 of 1 | 144,064 (144,064-144,064) | 0 | 44.477 | 44.477 | 1.06 | 64 |
| 1 KiB, 16x256, cap 64, recycle, closed | bpipe | 1 of 1 | 880,668 (880,668-880,668) | 0 | 10.726 | 10.726 | 1.06 | 1,767 |
| 1 KiB, 16x256, cap 64, recycle, closed | ab | 1 of 1 | 641,696 (641,696-641,696) | 0 | 23.307 | 155.753 | 1.06 | 29,088 |
| 1 KiB, 16x256, cap 1024, grow, closed | bgroup | 1 of 1 | 307,200 (307,200-307,200) | 0 | 62.043 | 62.043 | 1.03 | 1,024 |
| 1 KiB, 16x256, cap 1024, grow, closed | bpipe | 1 of 1 | 489,396 (489,396-489,396) | 0 | 21.736 | 21.736 | 1.03 | 1,882 |
| 1 KiB, 16x256, cap 1024, grow, closed | ab | 0 of 1 | n/a (n/a-n/a) | 0 | n/a | n/a | n/a | n/a |
| 1 KiB, 16x256, cap 1024, recycle, closed | bgroup | 1 of 1 | 616,742 (616,742-616,742) | 0 | 10.329 | 10.329 | 1.02 | 1,024 |
| 1 KiB, 16x256, cap 1024, recycle, closed | bpipe | 1 of 1 | 976,223 (976,223-976,223) | 0 | 8.654 | 8.654 | 1.02 | 1,975 |
| 1 KiB, 16x256, cap 1024, recycle, closed | ab | 0 of 1 | n/a (n/a-n/a) | 0 | n/a | n/a | n/a | n/a |
| 1 KiB, 16x256, cap 4096, grow, closed | bgroup | 1 of 1 | 483,281 (483,281-483,281) | 0 | 15.941 | 15.941 | 1.02 | 4,096 |
| 1 KiB, 16x256, cap 4096, recycle, closed | bgroup | 1 of 1 | 840,906 (840,906-840,906) | 0 | 22.008 | 22.008 | 1.02 | 4,092 |
| 4 KiB, 16x256, cap 256, grow, closed | bgroup | 1 of 1 | 89,564 (89,564-89,564) | 0 | 54.415 | 54.415 | 1.02 | 256 |
| 4 KiB, 16x256, cap 256, grow, closed | bpipe | 1 of 1 | 106,386 (106,386-106,386) | 0 | 186.000 | 186.000 | 1.01 | 762 |
| 4 KiB, 16x256, cap 256, grow, closed | ab | 0 of 1 | n/a (n/a-n/a) | 0 | n/a | n/a | n/a | n/a |
| 1 KiB, 16x256, cap 1024, grow, 200,000/s | bgroup | 1 of 1 | 199,887 (199,887-199,887) | 0 | 15.682 | 15.682 | 1.06 | 397 |
| 1 KiB, 16x256, cap 1024, grow, 200,000/s | bpipe | 1 of 1 | 200,254 (200,254-200,254) | 0 | 8.673 | 8.673 | 1.10 | 413 |
| 1 KiB, 16x256, cap 1024, grow, 200,000/s | ab | 1 of 1 | 200,098 (200,098-200,098) | 0 | 2.336 | 326.867 | 1.13 | 28,571 |

### Ratios of appends/s, paired within each repeat

Median of valid pairs (min-max, pairs); at least 3 of 5 pairs. Open-loop cells are for latency only.

| Cell | bpipe / ab | bgroup / ab | bpipe / bgroup |
|---|---|---|---|

## Readings

- **ext4 (factors): no reading.** repeats=1, expected 5; duration=2, expected 10; warmup=0.5, expected 3; quiesce_s=5, expected 60; force_busy=yes, expected no; run.sh ran with extra options: --duration --force-busy --quiesce-s --warmup; 27 runs (27 distinct), expected 135: incomplete. Its tables are diagnostics only.
