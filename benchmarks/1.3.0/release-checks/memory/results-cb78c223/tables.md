# memory suite: generated tables

## warefeats/kv-stores harness (a324d29)

1.3.0 and 1.2.2: median (min-max) over their rounds; one run for the others.

### memory-load: 1M keys x 100 B, then a second million on the same engine

| engine | runs | 1st M RSS B/key | 1st M used B/key | 2nd M RSS B/key | 2nd M used B/key |
|---|---|---|---|---|---|
| KiviDB 1.3.0 | 3 | 157.7 (157.4-157.8) | 146.8 (146.8-146.9) | 138.0 (138.0-142.4) | 146.9 (146.9-146.9) |
| KiviDB 1.2.2 | 3 | 148.9 (148.9-148.9) | 146.9 (146.8-146.9) | 147.3 (147.3-148.4) | 146.9 (146.9-146.9) |

### memory-load-random: 1M keys x 100 B, then a second million on the same engine

| engine | runs | 1st M RSS B/key | 1st M used B/key | 2nd M RSS B/key | 2nd M used B/key |
|---|---|---|---|---|---|
| KiviDB 1.3.0 | 3 | 157.5 (157.5-157.6) | 146.9 (146.9-146.9) | 140.7 (138.1-140.8) | 146.9 (146.9-146.9) |
| KiviDB 1.2.2 | 3 | 148.9 (148.9-148.9) | 146.9 (146.9-146.9) | 147.3 (147.1-147.3) | 146.9 (146.9-146.9) |

## Memory as the dataset grows (random values)

RSS bytes per key (used_memory bytes per key). 1.3.0 and 1.2.2: median over rounds.

### 100 B values (random)

| engine | runs | 1M keys | 5M keys | 10M keys | 25M keys | 50M keys | RSS at largest | load s (all stages) |
|---|---|---|---|---|---|---|---|---|
| KiviDB 1.3.0 | 3 | 158.8 (147.0) | 144.8 (143.1) | 144.0 (143.1) | 140.5 (140.1) | 140.4 (140.1) | 6.56 GiB | 13.2 (12.7-15.0) |
| KiviDB 1.2.2 | 3 | 152.9 (146.9) | 146.0 (143.1) | 144.8 (143.1) | 140.9 (140.1) | 140.6 (140.1) | 6.57 GiB | 13.6 (12.9-14.2) |

### 1024 B values (random)

| engine | runs | 1M keys | 5M keys | 10M keys | 25M keys | 50M keys | RSS at largest | load s (all stages) |
|---|---|---|---|---|---|---|---|---|
| KiviDB 1.3.0 | 3 | 1089.7 (1075.0) | 1075.1 (1071.1) | 1074.1 (1071.1) | 1070.5 (1068.1) | 1070.3 (1068.1) | 49.86 GiB | 32.9 (31.8-50.2) |
| KiviDB 1.2.2 | 3 | 1085.2 (1074.9) | 1077.5 (1071.1) | 1075.9 (1071.1) | 1072.0 (1068.1) | 1071.6 (1068.1) | 49.92 GiB | 32.8 (32.8-33.0) |

## Snapshot under a steady 100k SET/s (uniform random keys): 30M keys x 1 KB, random values

| engine | round | event | memory before GiB | peak during GiB | added GiB | added % | duration s | worst write ms | worst 1-s p99 ms | write p99.9 over window ms | p99 before ms | memory 60 s after GiB | used after GiB |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| KiviDB 1.3.0 | r1 | BGSAVE | 30.28 | 31.57 | 1.29 | 4% | 30.2 | 289 | 1.21 | 1.54 | 1.05 | 31.54 | 30.07 |
| KiviDB 1.3.0 | r1 | BGREWRITEAOF | 31.54 | 32.52 | 0.98 | 3% | 33.1 | 276 | 1.11 | 1.42 | 1.01 | 32.46 | 30.07 |
| KiviDB 1.3.0 | r2 | BGSAVE | 30.31 | 31.57 | 1.26 | 4% | 29.5 | 250 | 1.07 | 1.31 | 0.92 | 31.54 | 30.07 |
| KiviDB 1.3.0 | r2 | BGREWRITEAOF | 31.54 | 32.50 | 0.96 | 3% | 32.0 | 272 | 1.16 | 1.47 | 0.99 | 32.29 | 30.07 |
| KiviDB 1.3.0 | r3 | BGSAVE | 30.50 | 31.77 | 1.27 | 4% | 29.4 | 248 | 1.07 | 1.29 | 0.91 | 31.73 | 30.07 |
| KiviDB 1.3.0 | r3 | BGREWRITEAOF | 31.73 | 32.74 | 1.01 | 3% | 32.6 | 263 | 1.33 | 1.37 | 0.97 | 32.50 | 30.07 |
| KiviDB 1.2.2 | r1 | BGSAVE | 30.31 | 31.68 | 1.37 | 5% | 31.9 | 216 | 1.27 | 1.51 | 1.07 | 31.65 | 30.09 |
| KiviDB 1.2.2 | r1 | BGREWRITEAOF | 31.65 | 32.67 | 1.03 | 3% | 35.1 | 224 | 1.14 | 1.53 | 0.97 | 32.46 | 30.09 |
| KiviDB 1.2.2 | r2 | BGSAVE | 30.29 | 31.61 | 1.32 | 4% | 30.4 | 232 | 1.14 | 1.44 | 1.01 | 31.58 | 30.09 |
| KiviDB 1.2.2 | r2 | BGREWRITEAOF | 31.58 | 32.54 | 0.97 | 3% | 33.0 | 225 | 1.13 | 1.39 | 0.84 | 32.42 | 30.09 |
| KiviDB 1.2.2 | r3 | BGSAVE | 30.31 | 31.71 | 1.40 | 5% | 31.5 | 205 | 1.04 | 1.40 | 0.90 | 31.68 | 30.09 |
| KiviDB 1.2.2 | r3 | BGREWRITEAOF | 31.68 | 32.71 | 1.03 | 3% | 34.1 | 226 | 1.14 | 1.43 | 0.98 | 32.66 | 30.09 |

### Snapshot, per engine: median over rounds

| engine | runs | event | added GiB | added % | duration s | worst write ms | write p99.9 ms | p99 before ms | memory 60 s after GiB |
|---|---|---|---|---|---|---|---|---|---|
| KiviDB 1.3.0 | 3 | BGSAVE | 1.27 (1.26-1.29) | 4 (4-4) | 29.5 (29.4-30.2) | 250 (248-289) | 1.31 (1.29-1.54) | 0.92 (0.91-1.05) | 31.54 (31.54-31.73) |
| KiviDB 1.3.0 | 3 | BGREWRITEAOF | 0.98 (0.96-1.01) | 3 (3-3) | 32.6 (32.0-33.1) | 272 (263-276) | 1.42 (1.37-1.47) | 0.99 (0.97-1.01) | 32.46 (32.29-32.50) |
| KiviDB 1.2.2 | 3 | BGSAVE | 1.37 (1.32-1.40) | 5 (4-5) | 31.5 (30.4-31.9) | 216 (205-232) | 1.44 (1.40-1.51) | 1.01 (0.90-1.07) | 31.65 (31.58-31.68) |
| KiviDB 1.2.2 | 3 | BGREWRITEAOF | 1.03 (0.97-1.03) | 3 (3-3) | 34.1 (33.0-35.1) | 225 (224-226) | 1.43 (1.39-1.53) | 0.97 (0.84-0.98) | 32.46 (32.42-32.66) |

## maxmemory + BGSAVE (issue #284): 10M keys x 1 KB, maxmemory = used + 10%, allkeys-lru, 100k same-size overwrites/s (uniform)

| engine | round | keys before | keys after | evicted keys | maxmemory | lowest key count during run | SET p99 / p99.9 ms |
|---|---|---|---|---|---|---|---|
| KiviDB 1.3.0 | r1 | 10,000,000 | 10,000,000 | 0 | 10.98 GiB | 10.00M | 0.43 / 0.97 |
| KiviDB 1.3.0 | r2 | 10,000,000 | 10,000,000 | 0 | 10.98 GiB | 10.00M | 0.53 / 0.91 |
| KiviDB 1.3.0 | r3 | 10,000,000 | 10,000,000 | 0 | 10.98 GiB | 10.00M | 0.43 / 0.89 |
| KiviDB 1.2.2 | r1 | 10,000,000 | 10,000,000 | 0 | 10.98 GiB | 10.00M | 0.54 / 1.08 |
| KiviDB 1.2.2 | r2 | 10,000,000 | 10,000,000 | 0 | 10.98 GiB | 10.00M | 0.53 / 0.89 |
| KiviDB 1.2.2 | r3 | 10,000,000 | 10,000,000 | 0 | 10.98 GiB | 10.00M | 0.59 / 1.09 |

## Active defrag after deleting a random half: 5M keys x 100 B, probe load 80k GET/s + 20k SET/s (pair B)

Slab = INFO value_slab_bytes (live = value_slab_live_bytes). *Give-back time*: from the end of the delete until RSS has made 90% of its final drop. *Compaction*: seconds with active_defrag_running = 1. Latency: per-second p99 / p99.9 from memtier, median over the seconds of the window (worst second in brackets); *before* = the 50 s before the delete, *during* = while compaction runs.

| build | round | RSS after load MB | slab / live after delete MB | RSS after delete MB | RSS final MB | slab / live final MB | RSS returned MB | give-back s | compaction s | hits | GET p99 before / during ms | GET p99.9 before / during ms | SET p99 before / during ms | SET p99.9 before / during ms | max ms during |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| KiviDB 1.3.0 | r1 | 724 | 624 / 319 | 724 | 382 | 319 / 319 | 342 | 11.0 | 5 | 1,244,770 | 0.32 / 0.29 (0.30) | 0.59 / 0.42 (0.98) | 0.18 / 0.18 (0.20) | 0.21 / 0.22 (0.24) | 9.6 |
| KiviDB 1.3.0 | r2 | 724 | 624 / 319 | 724 | 383 | 319 / 319 | 342 | 10.8 | 5 | 1,244,690 | 0.26 / 0.26 (0.28) | 0.57 / 0.60 (0.62) | 0.19 / 0.20 (0.21) | 0.24 / 0.25 (0.40) | 6.7 |
| KiviDB 1.3.0 | r3 | 724 | 624 / 319 | 724 | 383 | 319 / 319 | 342 | 11.1 | 6 | 1,244,586 | 0.29 / 0.30 (0.38) | 0.59 / 0.54 (1.09) | 0.24 / 0.19 (0.27) | 0.39 / 0.35 (0.95) | 7.8 |
| KiviDB 1.2.2 | r1 | 724 | 624 / 319 | 724 | 390 | 321 / 319 | 334 | 16.9 | 18 | 1,385,011 | 0.29 / 0.27 (0.89) | 0.47 / 0.42 (1.21) | 0.19 / 0.19 (0.99) | 0.26 / 0.26 (1.03) | 5.4 |
| KiviDB 1.2.2 | r2 | 722 | 624 / 319 | 723 | 389 | 320 / 319 | 334 | 17.2 | 17 | 1,385,471 | 0.29 / 0.24 (0.30) | 0.74 / 0.69 (0.80) | 0.14 / 0.14 (0.15) | 0.17 / 0.17 (0.56) | 10.1 |
| KiviDB 1.2.2 | r3 | 723 | 624 / 319 | 724 | 412 | 342 / 319 | 312 | 15.2 | 16 | 1,113,828 | 0.25 / 0.24 (0.29) | 0.59 / 0.66 (0.77) | 0.13 / 0.13 (0.14) | 0.14 / 0.14 (0.16) | 9.4 |

## 1.3.0 against 1.2.2

Median (min-max) over rounds. *Change* is the 1.3.0 median vs the 1.2.2 median; *spread* is the larger of the two builds' (max-min)/median. A row is flagged when 1.3.0 is worse by more than the spread and by at least 1% (memory counts repeat to a few tenths of a percent, so a spread near zero would otherwise flag a 0.2% difference).

| section | metric | 1.3.0 | 1.2.2 | change | spread | verdict |
|---|---|---|---|---|---|---|
| warefeats ASCII | 1st M RSS B/key | 157.7 (157.4-157.8) | 148.9 (148.9-148.9) | 5.9% | 0.3% | **worse beyond spread** |
| warefeats ASCII | 1st M used B/key | 146.8 (146.8-146.9) | 146.9 (146.8-146.9) | -0.1% | 0.1% | level |
| warefeats ASCII | 2nd M RSS B/key | 138.0 (138.0-142.4) | 147.3 (147.3-148.4) | -6.3% | 3.2% | better |
| warefeats random | 1st M RSS B/key | 157.5 (157.5-157.6) | 148.9 (148.9-148.9) | 5.8% | 0.1% | **worse beyond spread** |
| warefeats random | 1st M used B/key | 146.9 (146.9-146.9) | 146.9 (146.9-146.9) | 0.0% | 0.0% | level |
| warefeats random | 2nd M RSS B/key | 140.7 (138.1-140.8) | 147.3 (147.1-147.3) | -4.5% | 1.9% | better |
| growth 100 B | RSS B/key at 1M | 158.8 (158.5-159.1) | 152.9 (152.6-153.3) | 3.8% | 0.5% | **worse beyond spread** |
| growth 100 B | RSS B/key at 5M | 144.8 (144.8-144.8) | 146.0 (145.9-146.2) | -0.8% | 0.2% | better |
| growth 100 B | RSS B/key at 10M | 144.0 (144.0-144.0) | 144.8 (144.6-144.9) | -0.6% | 0.2% | better |
| growth 100 B | RSS B/key at 25M | 140.5 (140.5-140.5) | 140.9 (140.8-141.0) | -0.3% | 0.1% | better |
| growth 100 B | RSS B/key at 50M | 140.4 (140.4-140.4) | 140.6 (140.6-140.7) | -0.2% | 0.0% | better |
| growth 100 B | load seconds, 50M keys | 13.2 (12.7-15.0) | 13.6 (12.9-14.2) | -2.8% | 16.9% | level |
| growth 1024 B | RSS B/key at 1M | 1089.7 (1089.5-1089.9) | 1085.2 (1085.2-1085.6) | 0.4% | 0.0% | level (beyond spread, under 1%) |
| growth 1024 B | RSS B/key at 5M | 1075.1 (1075.1-1075.2) | 1077.5 (1077.4-1077.6) | -0.2% | 0.0% | better |
| growth 1024 B | RSS B/key at 10M | 1074.1 (1074.1-1074.2) | 1075.9 (1075.9-1076.0) | -0.2% | 0.0% | better |
| growth 1024 B | RSS B/key at 25M | 1070.5 (1070.5-1070.6) | 1072.0 (1071.9-1072.0) | -0.1% | 0.0% | better |
| growth 1024 B | RSS B/key at 50M | 1070.3 (1070.3-1070.4) | 1071.6 (1071.6-1071.6) | -0.1% | 0.0% | better |
| growth 1024 B | load seconds, 50M keys | 32.9 (31.8-50.2) | 32.8 (32.8-33.0) | 0.1% | 55.8% | level |
| snapshot BGSAVE | memory added GiB | 1.27 (1.26-1.29) | 1.37 (1.32-1.40) | -7.2% | 6.0% | better |
| snapshot BGSAVE | duration s | 29.5 (29.4-30.2) | 31.5 (30.4-31.9) | -6.2% | 4.9% | better |
| snapshot BGSAVE | worst write ms | 250 (248-289) | 216 (205-232) | 15.6% | 16.2% | level |
| snapshot BGSAVE | write p99.9 ms | 1.31 (1.29-1.54) | 1.44 (1.40-1.51) | -8.9% | 19.5% | level |
| snapshot BGSAVE | write p99 before ms | 0.92 (0.91-1.05) | 1.01 (0.90-1.07) | -8.7% | 16.7% | level |
| snapshot BGSAVE | memory 60 s after GiB | 31.54 (31.54-31.73) | 31.65 (31.58-31.68) | -0.3% | 0.6% | level |
| snapshot BGREWRITEAOF | memory added GiB | 0.98 (0.96-1.01) | 1.03 (0.97-1.03) | -4.8% | 6.3% | level |
| snapshot BGREWRITEAOF | duration s | 32.6 (32.0-33.1) | 34.1 (33.0-35.1) | -4.4% | 6.0% | level |
| snapshot BGREWRITEAOF | worst write ms | 272 (263-276) | 225 (224-226) | 20.8% | 5.0% | **worse beyond spread** |
| snapshot BGREWRITEAOF | write p99.9 ms | 1.42 (1.37-1.47) | 1.43 (1.39-1.53) | -1.1% | 9.5% | level |
| snapshot BGREWRITEAOF | write p99 before ms | 0.99 (0.97-1.01) | 0.97 (0.84-0.98) | 1.6% | 14.8% | level |
| snapshot BGREWRITEAOF | memory 60 s after GiB | 32.46 (32.29-32.50) | 32.46 (32.42-32.66) | 0.0% | 0.7% | level |
| #284 eviction | keys evicted | 0 (0-0) | 0 (0-0) | -% | 0.0% | - |
| active defrag | RSS final MB | 383 (382-383) | 390 (389-412) | -2.0% | 5.8% | level |
| active defrag | RSS returned MB | 342 (342-342) | 334 (312-334) | 2.4% | 6.6% | level |
| active defrag | give-back s | 11.0 (10.8-11.1) | 16.9 (15.2-17.2) | -35.1% | 11.9% | better |
| active defrag | compaction s | 5 (5-6) | 17 (16-18) | -70.6% | 20.0% | better |
| active defrag | slab final MB | 319 (319-319) | 321 (320-342) | -0.7% | 6.7% | level |
| active defrag | GET p99 during compaction ms | 0.29 (0.26-0.30) | 0.24 (0.24-0.27) | 18.1% | 12.5% | **worse beyond spread** |
| active defrag | GET p99.9 during compaction ms | 0.54 (0.42-0.60) | 0.66 (0.42-0.69) | -19.3% | 41.0% | level |
| active defrag | SET p99 during compaction ms | 0.19 (0.18-0.20) | 0.14 (0.13-0.19) | 30.8% | 42.0% | level |
| active defrag | SET p99.9 during compaction ms | 0.25 (0.22-0.35) | 0.17 (0.14-0.26) | 41.1% | 64.0% | level |
| active defrag | GET p99 during / before (same run) | 1.00 (0.89-1.04) | 0.93 (0.81-0.97) | 7.5% | 17.0% | level |
| active defrag | GET p99.9 during / before (same run) | 0.91 (0.72-1.05) | 0.94 (0.91-1.13) | -3.1% | 36.6% | level |
| active defrag | SET p99 during / before (same run) | 1.00 (0.78-1.04) | 1.03 (1.00-1.06) | -3.1% | 25.9% | level |
| active defrag | SET p99.9 during / before (same run) | 1.03 (0.89-1.04) | 1.00 (0.98-1.02) | 3.3% | 14.5% | level |

Flagged: warefeats ASCII 1st M RSS B/key (+5.9%, spread 0.3%); warefeats random 1st M RSS B/key (+5.8%, spread 0.1%); growth 100 B RSS B/key at 1M (+3.8%, spread 0.5%); snapshot BGREWRITEAOF worst write ms (+20.8%, spread 5.0%); active defrag GET p99 during compaction ms (+18.1%, spread 12.5%)

## Snapshot load: 30M keys x 1 KB, dump written by each build and loaded by each build

Medians of the repetitions; the load time also gives the range. *Load s* runs from the engine's "Found dump.kdb" log line to its "Loaded N keys" line; *start to first PONG* from `docker run` to the first answer; *peak RSS* is the process's VmHWM over the whole load; *RSS after* is 10 s after the first answer.

| dump written by | loaded by | runs | load s (engine log) | start to first PONG s | peak RSS during load GiB | RSS after load GiB | used_memory GiB | keys |
|---|---|---:|---|---:|---:|---:|---:|---:|
| 1.3.0 | 1.3.0 | 3 | 80.8 (80.4-81.6) | 86.0 | 38.43 | 34.29 | 30.08 | 30,000,000 |
| 1.2.2 | 1.3.0 | 3 | 79.7 (79.1-79.9) | 85.2 | 38.33 | 34.29 | 30.08 | 30,000,000 |
| 1.3.0 | 1.2.2 | 3 | 82.7 (82.6-83.7) | 89.3 | 37.05 | 34.29 | 30.07 | 30,000,000 |
| 1.2.2 | 1.2.2 | 3 | 82.9 (82.5-87.1) | 89.5 | 37.05 | 34.29 | 30.07 | 30,000,000 |
