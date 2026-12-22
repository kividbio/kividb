# memory suite: generated tables

## warefeats/kv-stores harness (a324d29)

1.3.0 and 1.2.2: median (min-max) over their rounds; one run for the others.

### memory-load: 1M keys x 100 B, then a second million on the same engine

| engine | runs | 1st M RSS B/key | 1st M used B/key | 2nd M RSS B/key | 2nd M used B/key |
|---|---|---|---|---|---|
| KiviDB 1.3.0 | 3 | 157.6 (157.6-157.6) | 146.9 (146.9-146.9) | 140.7 (139.5-140.7) | 146.9 (146.9-146.9) |
| KiviDB 1.2.2 | 3 | 149.0 (148.9-149.0) | 146.9 (146.9-146.9) | 147.2 (147.2-147.3) | 146.9 (146.9-146.9) |

### memory-load-random: 1M keys x 100 B, then a second million on the same engine

| engine | runs | 1st M RSS B/key | 1st M used B/key | 2nd M RSS B/key | 2nd M used B/key |
|---|---|---|---|---|---|
| KiviDB 1.3.0 | 3 | 157.6 (157.5-157.7) | 146.9 (146.9-146.9) | 140.8 (138.0-142.4) | 146.9 (146.9-146.9) |
| KiviDB 1.2.2 | 3 | 148.9 (148.8-149.0) | 146.9 (146.9-146.9) | 147.2 (146.9-149.4) | 146.9 (146.9-146.9) |

## Memory as the dataset grows (random values)

RSS bytes per key (used_memory bytes per key). 1.3.0 and 1.2.2: median over rounds.

### 100 B values (random)

| engine | runs | 1M keys | 5M keys | 10M keys | 25M keys | 50M keys | RSS at largest | load s (all stages) |
|---|---|---|---|---|---|---|---|---|
| KiviDB 1.3.0 | 4 | 160.6 (147.0) | 145.4 (143.1) | 144.3 (143.1) | 140.6 (140.1) | 140.4 (140.1) | 6.56 GiB | 19.5 (19.4-20.3) |
| KiviDB 1.2.2 | 4 | 153.5 (146.9) | 146.3 (143.1) | 144.9 (143.1) | 141.0 (140.1) | 140.7 (140.1) | 6.57 GiB | 20.4 (20.3-26.8) |

### 1024 B values (random)

| engine | runs | 1M keys | 5M keys | 10M keys | 25M keys | 50M keys | RSS at largest | load s (all stages) |
|---|---|---|---|---|---|---|---|---|
| KiviDB 1.3.0 | 3 | 1090.1 (1075.0) | 1075.1 (1071.1) | 1074.1 (1071.1) | 1070.5 (1068.1) | 1070.3 (1068.1) | 49.86 GiB | 34.4 (33.4-38.9) |
| KiviDB 1.2.2 | 3 | 1085.1 (1074.9) | 1077.5 (1071.1) | 1076.0 (1071.1) | 1072.0 (1068.1) | 1071.6 (1068.1) | 49.92 GiB | 36.5 (34.3-42.0) |

## Snapshot under a steady 100k SET/s (uniform random keys): 30M keys x 1 KB, random values

| engine | round | event | memory before GiB | peak during GiB | added GiB | added % | duration s | worst write ms | worst 1-s p99 ms | write p99.9 over window ms | p99 before ms | memory 60 s after GiB | used after GiB |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| KiviDB 1.3.0 | r1 | BGSAVE | 30.46 | 32.01 | 1.55 | 5% | 35.7 | 344 | 1.79 | 2.46 | 1.07 | 31.98 | 30.07 |
| KiviDB 1.3.0 | r1 | BGREWRITEAOF | 31.67 | 32.80 | 1.13 | 4% | 37.1 | 366 | 2.62 | 2.42 | 1.23 | 32.61 | 30.07 |
| KiviDB 1.3.0 | r2 | BGSAVE | 30.38 | 31.87 | 1.49 | 5% | 33.9 | 335 | 1.00 | 2.40 | 0.91 | 31.84 | 30.07 |
| KiviDB 1.3.0 | r2 | BGREWRITEAOF | 31.84 | 32.93 | 1.08 | 3% | 37.1 | 357 | 1.70 | 2.56 | 1.01 | 32.81 | 30.07 |
| KiviDB 1.3.0 | r3 | BGSAVE | 30.33 | 31.85 | 1.52 | 5% | 34.4 | 333 | 2.30 | 2.46 | 1.08 | 31.82 | 30.07 |
| KiviDB 1.3.0 | r3 | BGREWRITEAOF | 31.82 | 32.93 | 1.11 | 3% | 37.6 | 353 | 0.87 | 2.40 | 0.73 | 32.78 | 30.07 |
| KiviDB 1.3.0 | r4 | BGSAVE | 30.30 | 31.79 | 1.49 | 5% | 33.9 | 336 | 3.28 | 2.51 | 0.88 | 31.76 | 30.07 |
| KiviDB 1.3.0 | r4 | BGREWRITEAOF | 31.76 | 32.86 | 1.09 | 3% | 37.1 | 357 | 1.61 | 2.42 | 0.99 | 32.71 | 30.07 |
| KiviDB 1.2.2 | r1 | BGSAVE | 30.30 | 31.84 | 1.54 | 5% | 34.5 | 306 | 1.41 | 2.32 | 1.01 | 31.81 | 30.09 |
| KiviDB 1.2.2 | r1 | BGREWRITEAOF | 31.81 | 32.93 | 1.12 | 4% | 37.6 | 332 | 2.96 | 2.40 | 1.05 | 32.75 | 30.09 |
| KiviDB 1.2.2 | r2 | BGSAVE | 30.31 | 31.84 | 1.53 | 5% | 34.5 | 304 | 1.12 | 2.42 | 0.77 | 31.80 | 30.09 |
| KiviDB 1.2.2 | r2 | BGREWRITEAOF | 31.80 | 32.90 | 1.10 | 3% | 37.0 | 344 | 1.83 | 2.14 | 0.99 | 32.83 | 30.09 |
| KiviDB 1.2.2 | r3 | BGSAVE | 30.29 | 31.85 | 1.55 | 5% | 34.5 | 314 | 1.06 | 2.50 | 0.78 | 31.81 | 30.09 |
| KiviDB 1.2.2 | r3 | BGREWRITEAOF | 31.81 | 32.94 | 1.12 | 4% | 37.6 | 326 | 1.53 | 2.45 | 1.00 | 32.85 | 30.09 |
| KiviDB 1.2.2 | r4 | BGSAVE | 30.32 | 31.84 | 1.52 | 5% | 34.5 | 310 | 1.89 | 2.54 | 0.98 | 31.81 | 30.09 |
| KiviDB 1.2.2 | r4 | BGREWRITEAOF | 31.81 | 32.93 | 1.12 | 4% | 37.5 | 527 | 1.67 | 2.59 | 1.00 | 32.80 | 30.09 |

### Snapshot, per engine: median over rounds

| engine | runs | event | added GiB | added % | duration s | worst write ms | write p99.9 ms | p99 before ms | memory 60 s after GiB |
|---|---|---|---|---|---|---|---|---|---|
| KiviDB 1.3.0 | 4 | BGSAVE | 1.51 (1.49-1.55) | 5 (5-5) | 34.2 (33.9-35.7) | 335 (333-344) | 2.46 (2.40-2.51) | 0.99 (0.88-1.08) | 31.83 (31.76-31.98) |
| KiviDB 1.3.0 | 4 | BGREWRITEAOF | 1.10 (1.08-1.13) | 3 (3-4) | 37.1 (37.1-37.6) | 357 (353-366) | 2.42 (2.40-2.56) | 1.00 (0.73-1.23) | 32.74 (32.61-32.81) |
| KiviDB 1.2.2 | 4 | BGSAVE | 1.53 (1.52-1.55) | 5 (5-5) | 34.5 (34.5-34.5) | 308 (304-314) | 2.46 (2.32-2.54) | 0.88 (0.77-1.01) | 31.81 (31.80-31.81) |
| KiviDB 1.2.2 | 4 | BGREWRITEAOF | 1.12 (1.10-1.12) | 4 (3-4) | 37.6 (37.0-37.6) | 338 (326-527) | 2.42 (2.14-2.59) | 1.00 (0.99-1.05) | 32.82 (32.75-32.85) |

## maxmemory + BGSAVE (issue #284): 10M keys x 1 KB, maxmemory = used + 10%, allkeys-lru, 100k same-size overwrites/s (uniform)

| engine | round | keys before | keys after | evicted keys | maxmemory | lowest key count during run | SET p99 / p99.9 ms |
|---|---|---|---|---|---|---|---|
| KiviDB 1.3.0 | r1 | 10,000,000 | 10,000,000 | 0 | 10.98 GiB | 10.00M | 0.69 / 2.02 |
| KiviDB 1.3.0 | r2 | 10,000,000 | 10,000,000 | 0 | 10.98 GiB | 10.00M | 0.74 / 2.04 |
| KiviDB 1.3.0 | r3 | 10,000,000 | 10,000,000 | 0 | 10.98 GiB | 10.00M | 0.74 / 2.08 |
| KiviDB 1.2.2 | r1 | 10,000,000 | 10,000,000 | 0 | 10.98 GiB | 10.00M | 0.85 / 2.02 |
| KiviDB 1.2.2 | r2 | 10,000,000 | 10,000,000 | 0 | 10.98 GiB | 10.00M | 0.65 / 1.85 |
| KiviDB 1.2.2 | r3 | 10,000,000 | 10,000,000 | 0 | 10.98 GiB | 10.00M | 0.68 / 2.02 |

## Active defrag after deleting a random half: 5M keys x 100 B, probe load 80k GET/s + 20k SET/s (pair B)

Slab = INFO value_slab_bytes (live = value_slab_live_bytes). *Give-back time*: from the end of the delete until RSS has made 90% of its final drop. *Compaction*: seconds with active_defrag_running = 1. Latency: per-second p99 / p99.9 from memtier, median over the seconds of the window (worst second in brackets); *before* = the 50 s before the delete, *during* = while compaction runs.

| build | round | RSS after load MB | slab / live after delete MB | RSS after delete MB | RSS final MB | slab / live final MB | RSS returned MB | give-back s | compaction s | hits | GET p99 before / during ms | GET p99.9 before / during ms | SET p99 before / during ms | SET p99.9 before / during ms | max ms during |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| KiviDB 1.3.0 | r1 | 727 | 624 / 319 | 727 | 384 | 319 / 319 | 343 | 12.3 | 6 | 1,245,271 | 0.49 / 0.50 (0.50) | 0.90 / 0.78 (0.90) | 0.48 / 0.47 (0.49) | 0.59 / 0.57 (0.87) | 208.9 |
| KiviDB 1.3.0 | r2 | 728 | 624 / 319 | 729 | 384 | 319 / 319 | 344 | 12.5 | 6 | 1,244,826 | 0.46 / 0.47 (0.51) | 0.94 / 0.91 (1.42) | 0.73 / 0.74 (0.79) | 1.52 / 1.33 (3.87) | 201.5 |
| KiviDB 1.3.0 | r3 | 728 | 624 / 319 | 728 | 384 | 319 / 319 | 343 | 11.8 | 6 | 1,245,124 | 0.45 / 0.45 (0.53) | 0.64 / 0.69 (0.78) | 0.40 / 0.41 (0.50) | 0.46 / 1.61 (2.10) | 210.0 |
| KiviDB 1.2.2 | r1 | 724 | 624 / 319 | 724 | 389 | 321 / 319 | 336 | 18.5 | 20 | 1,392,209 | 0.90 / 0.85 (1.10) | 1.77 / 1.61 (21.38) | 0.44 / 0.45 (1.02) | 0.62 / 1.09 (6.78) | 209.2 |
| KiviDB 1.2.2 | r2 | 723 | 624 / 319 | 723 | 389 | 321 / 319 | 335 | 18.6 | 20 | 1,381,176 | 0.36 / 0.35 (0.89) | 0.76 / 0.78 (4.01) | 0.71 / 0.64 (1.12) | 1.69 / 1.49 (13.82) | 209.8 |
| KiviDB 1.2.2 | r3 | 723 | 624 / 319 | 724 | 389 | 321 / 319 | 335 | 18.7 | 20 | 1,382,285 | 0.68 / 0.64 (0.90) | 1.39 / 1.22 (3.18) | 0.86 / 1.01 (1.94) | 2.02 / 3.00 (5.86) | 210.3 |

## 1.3.0 against 1.2.2

Median (min-max) over rounds. *Change* is the 1.3.0 median vs the 1.2.2 median; *spread* is the larger of the two builds' (max-min)/median. A row is flagged when 1.3.0 is worse by more than the spread and by at least 1% (memory counts repeat to a few tenths of a percent, so a spread near zero would otherwise flag a 0.2% difference).

| section | metric | 1.3.0 | 1.2.2 | change | spread | verdict |
|---|---|---|---|---|---|---|
| warefeats ASCII | 1st M RSS B/key | 157.6 (157.6-157.6) | 149.0 (148.9-149.0) | 5.8% | 0.1% | **worse beyond spread** |
| warefeats ASCII | 1st M used B/key | 146.9 (146.9-146.9) | 146.9 (146.9-146.9) | 0.0% | 0.0% | level |
| warefeats ASCII | 2nd M RSS B/key | 140.7 (139.5-140.7) | 147.2 (147.2-147.3) | -4.4% | 0.9% | better |
| warefeats random | 1st M RSS B/key | 157.6 (157.5-157.7) | 148.9 (148.8-149.0) | 5.8% | 0.1% | **worse beyond spread** |
| warefeats random | 1st M used B/key | 146.9 (146.9-146.9) | 146.9 (146.9-146.9) | 0.0% | 0.0% | level |
| warefeats random | 2nd M RSS B/key | 140.8 (138.0-142.4) | 147.2 (146.9-149.4) | -4.3% | 3.1% | better |
| growth 100 B | RSS B/key at 1M | 160.6 (160.2-161.2) | 153.5 (152.9-153.8) | 4.6% | 0.6% | **worse beyond spread** |
| growth 100 B | RSS B/key at 5M | 145.4 (145.3-145.5) | 146.3 (146.1-146.4) | -0.6% | 0.2% | better |
| growth 100 B | RSS B/key at 10M | 144.3 (144.3-144.4) | 144.9 (144.9-145.1) | -0.4% | 0.2% | better |
| growth 100 B | RSS B/key at 25M | 140.6 (140.6-140.7) | 141.0 (140.9-141.1) | -0.2% | 0.1% | better |
| growth 100 B | RSS B/key at 50M | 140.4 (140.4-140.4) | 140.7 (140.6-140.7) | -0.2% | 0.0% | better |
| growth 100 B | load seconds, 50M keys | 19.5 (19.4-20.3) | 20.4 (20.3-26.8) | -4.4% | 31.5% | level |
| growth 1024 B | RSS B/key at 1M | 1090.1 (1089.7-1090.2) | 1085.1 (1085.1-1085.5) | 0.5% | 0.0% | level (beyond spread, under 1%) |
| growth 1024 B | RSS B/key at 5M | 1075.1 (1075.0-1075.1) | 1077.5 (1077.3-1077.6) | -0.2% | 0.0% | better |
| growth 1024 B | RSS B/key at 10M | 1074.1 (1074.1-1074.2) | 1076.0 (1075.8-1076.0) | -0.2% | 0.0% | better |
| growth 1024 B | RSS B/key at 25M | 1070.5 (1070.5-1070.5) | 1072.0 (1071.9-1072.0) | -0.1% | 0.0% | better |
| growth 1024 B | RSS B/key at 50M | 1070.3 (1070.3-1070.3) | 1071.6 (1071.6-1071.7) | -0.1% | 0.0% | better |
| growth 1024 B | load seconds, 50M keys | 34.4 (33.4-38.9) | 36.5 (34.3-42.0) | -5.7% | 20.9% | level |
| snapshot BGSAVE | memory added GiB | 1.51 (1.49-1.55) | 1.53 (1.52-1.55) | -1.6% | 4.2% | level |
| snapshot BGSAVE | duration s | 34.2 (33.9-35.7) | 34.5 (34.5-34.5) | -0.9% | 5.3% | level |
| snapshot BGSAVE | worst write ms | 335 (333-344) | 308 (304-314) | 8.7% | 3.4% | **worse beyond spread** |
| snapshot BGSAVE | write p99.9 ms | 2.46 (2.40-2.51) | 2.46 (2.32-2.54) | 0.3% | 9.1% | level |
| snapshot BGSAVE | write p99 before ms | 0.99 (0.88-1.08) | 0.88 (0.77-1.01) | 13.0% | 28.2% | level |
| snapshot BGSAVE | memory 60 s after GiB | 31.83 (31.76-31.98) | 31.81 (31.80-31.81) | 0.1% | 0.7% | level |
| snapshot BGREWRITEAOF | memory added GiB | 1.10 (1.08-1.13) | 1.12 (1.10-1.12) | -1.4% | 4.2% | level |
| snapshot BGREWRITEAOF | duration s | 37.1 (37.1-37.6) | 37.6 (37.0-37.6) | -1.3% | 1.6% | level |
| snapshot BGREWRITEAOF | worst write ms | 357 (353-366) | 338 (326-527) | 5.7% | 59.7% | level |
| snapshot BGREWRITEAOF | write p99.9 ms | 2.42 (2.40-2.56) | 2.42 (2.14-2.59) | -0.3% | 18.5% | level |
| snapshot BGREWRITEAOF | write p99 before ms | 1.00 (0.73-1.23) | 1.00 (0.99-1.05) | -0.0% | 50.5% | level |
| snapshot BGREWRITEAOF | memory 60 s after GiB | 32.74 (32.61-32.81) | 32.82 (32.75-32.85) | -0.2% | 0.6% | level |
| #284 eviction | keys evicted | 0 (0-0) | 0 (0-0) | -% | 0.0% | - |
| active defrag | RSS final MB | 384 (384-384) | 389 (389-389) | -1.2% | 0.2% | better |
| active defrag | RSS returned MB | 343 (343-344) | 335 (335-336) | 2.6% | 0.3% | better |
| active defrag | give-back s | 12.3 (11.8-12.5) | 18.6 (18.5-18.7) | -33.7% | 5.7% | better |
| active defrag | compaction s | 6 (6-6) | 20 (20-20) | -70.0% | 0.0% | better |
| active defrag | slab final MB | 319 (319-319) | 321 (321-321) | -0.7% | 0.1% | better |
| active defrag | GET p99 during compaction ms | 0.47 (0.45-0.50) | 0.64 (0.35-0.85) | -25.8% | 78.7% | level |
| active defrag | GET p99.9 during compaction ms | 0.78 (0.69-0.91) | 1.22 (0.78-1.61) | -35.8% | 68.6% | level |
| active defrag | SET p99 during compaction ms | 0.47 (0.41-0.74) | 0.64 (0.45-1.01) | -26.9% | 87.0% | level |
| active defrag | SET p99.9 during compaction ms | 1.33 (0.57-1.61) | 1.49 (1.09-3.00) | -10.2% | 128.0% | level |
| active defrag | GET p99 during / before (same run) | 1.01 (0.99-1.02) | 0.96 (0.93-0.99) | 5.5% | 6.2% | level |
| active defrag | GET p99.9 during / before (same run) | 0.97 (0.87-1.09) | 0.91 (0.88-1.03) | 6.6% | 22.8% | level |
| active defrag | SET p99 during / before (same run) | 1.02 (0.97-1.03) | 1.03 (0.89-1.17) | -0.5% | 26.6% | level |
| active defrag | SET p99.9 during / before (same run) | 0.98 (0.88-3.53) | 1.48 (0.88-1.76) | -33.9% | 270.8% | level |

Flagged: warefeats ASCII 1st M RSS B/key (+5.8%, spread 0.1%); warefeats random 1st M RSS B/key (+5.8%, spread 0.1%); growth 100 B RSS B/key at 1M (+4.6%, spread 0.6%); snapshot BGSAVE worst write ms (+8.7%, spread 3.4%)

## Snapshot load: 30M keys x 1 KB, dump written by each build and loaded by each build

Medians of the repetitions; the load time also gives the range. *Load s* runs from the engine's "Found dump.kdb" log line to its "Loaded N keys" line; *start to first PONG* from `docker run` to the first answer; *peak RSS* is the process's VmHWM over the whole load; *RSS after* is 10 s after the first answer.

| dump written by | loaded by | runs | load s (engine log) | start to first PONG s | peak RSS during load GiB | RSS after load GiB | used_memory GiB | keys |
|---|---|---:|---|---:|---:|---:|---:|---:|
| 1.3.0 | 1.3.0 | 3 | 85.6 (85.1-87.0) | 92.1 | 37.98 | 34.28 | 30.08 | 30,000,000 |
| 1.2.2 | 1.3.0 | 3 | 85.2 (84.8-85.5) | 91.6 | 38.37 | 34.29 | 30.08 | 30,000,000 |
| 1.3.0 | 1.2.2 | 3 | 92.5 (91.8-92.5) | 99.0 | 37.06 | 34.29 | 30.07 | 30,000,000 |
| 1.2.2 | 1.2.2 | 3 | 90.5 (90.4-91.1) | 97.0 | 37.05 | 34.29 | 30.07 | 30,000,000 |
