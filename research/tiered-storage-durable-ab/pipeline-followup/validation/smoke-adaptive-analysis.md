# Group-commit follow-up results

## ext4, block layer write back, adaptive: f5858dbb1a89-20261225T120012Z

- Device f5858dbb1a89:loop0 (n/a, firmware n/a), kernel `6.10.14-linuxkit`, mount options `rw,noatime`, 28 runs
- Write cache, each fact from its own source:
  - block layer (`queue/write_cache`): `write back`: the kernel sends flush and FUA requests
  - NVMe volatile write cache (`vwc` bit 0): not an NVMe device
  - its current state (feature 0x06): not an NVMe device
  - device flush requests counted: 2,450 a second (median of valid B runs)
  - together: consistent
- Built by `rustc 1.100.0 (0ef1bc386 2026-11-09)`, bench binary sha256 `6f81b53d5796f27a0b5cf2c0aa6ab5c7cbaf52edf2933b91143f129698b68fca`
- Provenance: repeats=1, expected 5; duration=2, expected 10; warmup=0.5, expected 3; quiesce_s=5, expected 60; force_busy=yes, expected no; run.sh ran with extra options: --duration --force-busy --quiesce-s --warmup; 112 runs of the profile missing, such as ab 1024 B 16x1 cap 64 root 1000 ms flush 64 MiB/0 ms queue 16 recycle closed rep 2
- Invalid runs: 1 of 28
  - `direct-ab-v4096-p16-d8-g64-r1000-f64-t0-q0-o0-arecycle-rep1`: A+B flush fell behind (unsynced max 1,245 MiB, never synced 0); 17 segments not reused

### Throughput and latency (medians of valid runs)

| Cell | Contract | Valid | Appends/s (min-max) | CV % | Append p99 ms | Append p99.9 ms | Durable p99 ms | CPU us per append | Device B per payload B |
|---|---|---|---|---|---|---|---|---|---|
| 1 KiB, 16x1, cap 64, recycle, closed | bgroup | 1 of 1 | 47,330 (47,330-47,330) | 0 | 1.957 | 5.160 | 1.957 | 8.84 | 1.24 |
| 1 KiB, 16x1, cap 64, recycle, closed | bpipe | 1 of 1 | 25,636 (25,636-25,636) | 0 | 3.372 | 3.946 | 3.372 | 14.44 | 1.67 |
| 1 KiB, 16x1, cap 64, recycle, closed | badapt | 1 of 1 | 37,996 (37,996-37,996) | 0 | 2.265 | 8.315 | 2.265 | 10.84 | 1.25 |
| 1 KiB, 16x1, cap 64, recycle, closed | ab | 1 of 1 | 167,796 (167,796-167,796) | 0 | 0.157 | 0.772 | 365.612 | 9.67 | 1.24 |
| 1 KiB, 64x1, cap 64, recycle, closed | bgroup | 1 of 1 | 93,438 (93,438-93,438) | 0 | 2.403 | 9.027 | 2.403 | 10.49 | 1.04 |
| 1 KiB, 64x1, cap 64, recycle, closed | bpipe | 1 of 1 | 89,126 (89,126-89,126) | 0 | 2.474 | 4.314 | 2.474 | 11.75 | 1.33 |
| 1 KiB, 64x1, cap 64, recycle, closed | badapt | 1 of 1 | 100,136 (100,136-100,136) | 0 | 2.432 | 5.710 | 2.432 | 8.81 | 1.07 |
| 1 KiB, 64x1, cap 64, recycle, closed | ab | 1 of 1 | 246,432 (246,432-246,432) | 0 | 0.561 | 3.463 | 301.252 | 9.41 | 1.04 |
| 1 KiB, 16x8, cap 64, recycle, closed | bgroup | 1 of 1 | 170,624 (170,624-170,624) | 0 | 3.227 | 7.484 | 3.227 | 1.88 | 1.06 |
| 1 KiB, 16x8, cap 64, recycle, closed | bpipe | 1 of 1 | 187,412 (187,412-187,412) | 0 | 2.559 | 4.007 | 2.559 | 4.09 | 1.12 |
| 1 KiB, 16x8, cap 64, recycle, closed | badapt | 1 of 1 | 168,088 (168,088-168,088) | 0 | 3.435 | 6.345 | 3.435 | 1.89 | 1.06 |
| 1 KiB, 16x8, cap 64, recycle, closed | ab | 1 of 1 | 890,976 (890,976-890,976) | 0 | 0.304 | 1.645 | 109.210 | 2.03 | 1.06 |
| 4 KiB, 16x1, cap 64, recycle, closed | bgroup | 1 of 1 | 7,706 (7,706-7,706) | 0 | 9.067 | 24.176 | 9.067 | 12.18 | 1.08 |
| 4 KiB, 16x1, cap 64, recycle, closed | bpipe | 1 of 1 | 22,300 (22,300-22,300) | 0 | 3.523 | 15.848 | 3.523 | 15.39 | 1.24 |
| 4 KiB, 16x1, cap 64, recycle, closed | badapt | 1 of 1 | 39,687 (39,687-39,687) | 0 | 1.901 | 2.279 | 1.901 | 9.90 | 1.07 |
| 4 KiB, 16x1, cap 64, recycle, closed | ab | 1 of 1 | 150,110 (150,110-150,110) | 0 | 0.182 | 4.313 | 167.740 | 10.32 | 1.08 |
| 4 KiB, 64x1, cap 64, recycle, closed | bgroup | 1 of 1 | 79,777 (79,777-79,777) | 0 | 3.283 | 18.315 | 3.283 | 9.28 | 1.02 |
| 4 KiB, 64x1, cap 64, recycle, closed | bpipe | 1 of 1 | 73,626 (73,626-73,626) | 0 | 3.366 | 6.073 | 3.366 | 11.78 | 1.12 |
| 4 KiB, 64x1, cap 64, recycle, closed | badapt | 1 of 1 | 70,233 (70,233-70,233) | 0 | 3.635 | 5.181 | 3.635 | 9.11 | 1.02 |
| 4 KiB, 64x1, cap 64, recycle, closed | ab | 1 of 1 | 207,964 (207,964-207,964) | 0 | 1.340 | 3.947 | 176.677 | 10.67 | 1.02 |
| 4 KiB, 16x8, cap 64, recycle, closed | bgroup | 1 of 1 | 108,128 (108,128-108,128) | 0 | 4.108 | 7.502 | 4.108 | 2.50 | 1.02 |
| 4 KiB, 16x8, cap 64, recycle, closed | bpipe | 1 of 1 | 129,586 (129,586-129,586) | 0 | 4.061 | 8.726 | 4.061 | 4.46 | 1.04 |
| 4 KiB, 16x8, cap 64, recycle, closed | badapt | 1 of 1 | 143,104 (143,104-143,104) | 0 | 2.768 | 4.814 | 2.768 | 2.55 | 1.02 |
| 4 KiB, 16x8, cap 64, recycle, closed | ab | 0 of 1 | n/a (n/a-n/a) | 0 | n/a | n/a | n/a | n/a | n/a |
| 1 KiB, 16x(1/8 changing), cap 64, recycle, closed | bgroup | 1 of 1 | 94,358 (94,358-94,358) | 0 | 3.546 | 18.948 | 3.546 | 3.32 | 1.09 |
| 1 KiB, 16x(1/8 changing), cap 64, recycle, closed | bpipe | 1 of 1 | 110,914 (110,914-110,914) | 0 | 2.501 | 5.073 | 2.501 | 5.20 | 1.19 |
| 1 KiB, 16x(1/8 changing), cap 64, recycle, closed | badapt | 1 of 1 | 104,550 (104,550-104,550) | 0 | 3.190 | 10.351 | 3.190 | 3.35 | 1.09 |
| 1 KiB, 16x(1/8 changing), cap 64, recycle, closed | ab | 1 of 1 | 512,925 (512,925-512,925) | 0 | 0.294 | 2.542 | 307.838 | 3.42 | 1.09 |

### Syncs, batches and device flushes (medians of valid runs)

Segment syncs are the contract's own fdatasync calls; sync calls are every fsync and fdatasync the bench made (directories and checkpoints too); device flushes are flush requests the block layer counted for the whole device, from any process. n/a means not reported (no device counter, or a kernel without flush counters), never zero.

| Cell | Contract | Segment syncs/s | Sync p50 / p99 us | Records per write | Records per sync | Queued max | Unsynced max KiB | Sync calls/s | Device flushes/s | Flushes per sync call | Flush ms |
|---|---|---|---|---|---|---|---|---|---|---|---|
| 1 KiB, 16x1, cap 64, recycle, closed | bgroup | 3,678 | 96 / 1,687 | 12.9 | 12.9 | 16 | 16 | 3,682 | 3,684 | 1.00 | 0.203 |
| 1 KiB, 16x1, cap 64, recycle, closed | bpipe | 3,192 | 111 / 1,855 | 4.2 | 8.0 | 16 | 32 | 3,198 | 3,198 | 1.00 | 0.275 |
| 1 KiB, 16x1, cap 64, recycle, closed | badapt | 2,910 | 98 / 1,867 | 14.3 | 13.0 | 16 | 24 | 2,915 | 2,916 | 1.00 | 0.250 |
| 1 KiB, 16x1, cap 64, recycle, closed | ab | 7 | 11,020 / 26,285 | 11.9 | 23959.6 | 16 | 73,644 | 12 | 17 | 1.42 | 6.735 |
| 1 KiB, 64x1, cap 64, recycle, closed | bgroup | 1,511 | 233 / 2,080 | 61.8 | 61.8 | 64 | 68 | 1,518 | 1,520 | 1.00 | 0.390 |
| 1 KiB, 64x1, cap 64, recycle, closed | bpipe | 1,945 | 211 / 1,840 | 7.8 | 45.8 | 64 | 96 | 1,950 | 1,952 | 1.00 | 0.321 |
| 1 KiB, 64x1, cap 64, recycle, closed | badapt | 1,766 | 224 / 1,974 | 54.2 | 56.7 | 64 | 80 | 1,773 | 1,776 | 1.00 | 0.331 |
| 1 KiB, 64x1, cap 64, recycle, closed | ab | 8 | 13,323 / 25,050 | 61.0 | 28744.3 | 64 | 75,168 | 15 | 22 | 1.43 | 6.395 |
| 1 KiB, 16x8, cap 64, recycle, closed | bgroup | 2,664 | 125 / 1,767 | 64.0 | 64.0 | 128 | 68 | 2,674 | 2,678 | 1.00 | 0.304 |
| 1 KiB, 16x8, cap 64, recycle, closed | bpipe | 2,600 | 132 / 1,757 | 20.7 | 72.0 | 128 | 152 | 2,610 | 2,614 | 1.00 | 0.288 |
| 1 KiB, 16x8, cap 64, recycle, closed | badapt | 2,624 | 223 / 1,987 | 64.0 | 64.0 | 128 | 136 | 2,634 | 2,638 | 1.00 | 0.316 |
| 1 KiB, 16x8, cap 64, recycle, closed | ab | 30 | 7,599 / 18,262 | 64.0 | 29674.1 | 128 | 110,536 | 46 | 62 | 1.34 | 6.821 |
| 4 KiB, 16x1, cap 64, recycle, closed | bgroup | 616 | 1,592 / 6,858 | 12.7 | 12.5 | 16 | 68 | 619 | 620 | 1.00 | 1.534 |
| 4 KiB, 16x1, cap 64, recycle, closed | bpipe | 2,784 | 217 / 1,881 | 4.2 | 8.0 | 16 | 88 | 2,787 | 2,788 | 1.00 | 0.318 |
| 4 KiB, 16x1, cap 64, recycle, closed | badapt | 2,695 | 115 / 1,773 | 14.7 | 14.7 | 16 | 72 | 2,700 | 2,702 | 1.00 | 0.275 |
| 4 KiB, 16x1, cap 64, recycle, closed | ab | 20 | 10,596 / 26,751 | 12.1 | 7314.3 | 16 | 112,644 | 32 | 44 | 1.37 | 8.090 |
| 4 KiB, 64x1, cap 64, recycle, closed | bgroup | 1,300 | 322 / 2,820 | 61.3 | 61.3 | 64 | 260 | 1,313 | 1,318 | 1.00 | 0.512 |
| 4 KiB, 64x1, cap 64, recycle, closed | bpipe | 1,690 | 268 / 2,026 | 8.4 | 43.6 | 64 | 296 | 1,702 | 1,707 | 1.00 | 0.409 |
| 4 KiB, 64x1, cap 64, recycle, closed | badapt | 1,282 | 391 / 3,003 | 49.0 | 54.7 | 64 | 288 | 1,294 | 1,299 | 1.00 | 0.526 |
| 4 KiB, 64x1, cap 64, recycle, closed | ab | 26 | 7,825 / 23,350 | 59.3 | 7847.9 | 64 | 104,616 | 42 | 56 | 1.36 | 6.779 |
| 4 KiB, 16x8, cap 64, recycle, closed | bgroup | 1,690 | 274 / 2,279 | 64.0 | 64.0 | 128 | 260 | 1,704 | 1,712 | 1.00 | 0.494 |
| 4 KiB, 16x8, cap 64, recycle, closed | bpipe | 1,928 | 197 / 2,302 | 22.7 | 67.2 | 128 | 548 | 1,947 | 1,955 | 1.00 | 0.429 |
| 4 KiB, 16x8, cap 64, recycle, closed | badapt | 2,236 | 162 / 2,049 | 64.0 | 64.0 | 128 | 520 | 2,256 | 2,265 | 1.00 | 0.364 |
| 4 KiB, 16x8, cap 64, recycle, closed | ab | n/a | n/a / n/a | n/a | n/a | n/a | n/a | n/a | n/a | n/a | n/a |
| 1 KiB, 16x(1/8 changing), cap 64, recycle, closed | bgroup | 2,442 | 112 / 2,094 | 33.6 | 38.6 | 128 | 68 | 2,448 | 2,450 | 1.00 | 0.329 |
| 1 KiB, 16x(1/8 changing), cap 64, recycle, closed | bpipe | 3,116 | 124 / 1,770 | 12.7 | 35.6 | 128 | 152 | 3,120 | 3,122 | 1.00 | 0.261 |
| 1 KiB, 16x(1/8 changing), cap 64, recycle, closed | badapt | 2,464 | 231 / 1,917 | 37.5 | 42.4 | 128 | 136 | 2,471 | 2,473 | 1.00 | 0.325 |
| 1 KiB, 16x(1/8 changing), cap 64, recycle, closed | ab | 18 | 7,293 / 21,878 | 34.8 | 29274.0 | 128 | 108,588 | 28 | 38 | 1.38 | 6.169 |

### Adaptive group sync: how it ran (medians of valid runs)

| Cell | Plain batches % | Switches/s | Plain wait p99 us |
|---|---|---|---|
| 1 KiB, 16x1, cap 64, recycle, closed | 81.2 | 1,077.0 | 2,095 |
| 1 KiB, 64x1, cap 64, recycle, closed | 84.0 | 404.0 | 2,188 |
| 1 KiB, 16x8, cap 64, recycle, closed | 49.9 | 2,620.5 | 3,128 |
| 4 KiB, 16x1, cap 64, recycle, closed | 91.9 | 425.0 | 1,845 |
| 4 KiB, 64x1, cap 64, recycle, closed | 77.1 | 373.0 | 3,302 |
| 4 KiB, 16x8, cap 64, recycle, closed | 50.0 | 2,235.5 | 2,375 |
| 1 KiB, 16x(1/8 changing), cap 64, recycle, closed | 66.1 | 1,655.5 | 2,311 |

### Ratios of appends/s, paired within each repeat

Median of valid pairs (min-max, pairs); at least 3 of 5 pairs. "best" is the faster of bgroup and bpipe in the same repeat.

| Cell | bpipe / ab | bgroup / ab | bpipe / bgroup | badapt / ab | badapt / bgroup | badapt / bpipe | badapt / best |
|---|---|---|---|---|---|---|---|

## Readings

- **ext4, f5858dbb1a89:loop0 (n/a, firmware n/a), f5858dbb1a89-20261225T120012Z (adaptive): no reading.** repeats=1, expected 5; duration=2, expected 10; warmup=0.5, expected 3; quiesce_s=5, expected 60; force_busy=yes, expected no; run.sh ran with extra options: --duration --force-busy --quiesce-s --warmup; 112 runs of the profile missing, such as ab 1024 B 16x1 cap 64 root 1000 ms flush 64 MiB/0 ms queue 16 recycle closed rep 2. Its tables are diagnostics only.

## Choice of a method

No recommendation: no directory has a reading.
