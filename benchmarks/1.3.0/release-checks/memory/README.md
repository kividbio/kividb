# Memory and snapshots: 1.3.0 against 1.2.2

The memory suite of `benchmarks/1.2.1/release-checks/memory/`, run on the **1.3.0 release binary (commit `d013eed544ad7867da16d68b3c1342aa794197fe`)** and the **1.2.2 release binary**, on 2026-12-11 (UTC). Both builds ran in the same session on the same VM pair, alternating, 3 rounds of everything (4 rounds of snapshot and 100 B growth, see below), the 30M-key snapshot load test 3 times in every reader/writer combination. The hardware is the pair of the earlier 1.3.0 session of this suite (Azure v5 sizes, swedencentral); the 1.2.1 session used v7 sizes, so absolute numbers are not comparable with that session; the 1.3.0-against-1.2.2 comparison is.

## Run again on `cb78c223`

The memory suite on the final build, commit `cb78c223`, on 2026-12-15: the published Linux x86_64 default tarball (SHA-256 `8be1b34d76ac1bc7ec91b975397b961c6fde3139bca4d1e11c7f145a62a68d0a`, binary `e0aaa652c148519e3ac86ed45e13b9cbe092e40303632c785286a1adb673e0b0`) against the published 1.2.2 binary (`38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e`), in the same session on the same VM pair, alternating, 3 rounds of everything and the 30M-key snapshot load test 3 times in every reader/writer combination. Machines as in the recorded run: `Standard_E32ds_v5` server and `Standard_D32ls_v5` client, swedencentral, the client reaching the server over its public address, memtier_benchmark 2.5.1; the CPUs read Xeon Platinum 8573C in this session (8370C in the recorded one). Both builds start 30 worker threads. **The recorded run below stays as it is.**

**Rows where 1.3.0 is behind 1.2.2 of the same session** (median of 3 with the range, *spread* = the larger of the two builds' (max-min)/median):

| row | 1.3.0 | 1.2.2 | change | spread | recorded 1.3.0 / 1.2.2 |
|---|---:|---:|---:|---:|---|
| warefeats ASCII, 1st million RSS B/key | 157.7 (157.4-157.8) | 148.9 (148.9-148.9) | +5.9% | 0.3% | 157.6 / 149.0 |
| warefeats random, 1st million RSS B/key | 157.5 (157.5-157.6) | 148.9 (148.9-148.9) | +5.8% | 0.1% | 157.6 / 148.9 |
| growth 100 B, RSS B/key at 1M keys | 158.8 (158.5-159.1) | 152.9 (152.6-153.3) | +3.8% | 0.5% | 160.6 / 153.5 |
| `BGREWRITEAOF`, worst write ms | 272 (263-276) | 225 (224-226) | +20.8% | 5.0% | 357 / 338 |
| active defrag, GET p99 during compaction ms | 0.29 (0.26-0.30) | 0.24 (0.24-0.27) | +18.1% | 12.5% | 0.47 / 0.64 |

Higher than 1.2.2 but inside the spread: `BGSAVE` worst write 250 ms (248-289) against 216 (205-232), +15.6%, spread 16.2% (recorded 335 / 308); during active defrag the SET p99 is 0.19 ms against 0.14 (+30.8%, spread 42%) and the SET p99.9 0.25 against 0.17 (+41.1%, spread 64%), absolute values of a fifth to a quarter of a millisecond; the peak RSS while loading a 30M x 1 KB dump is 38.43 GiB against 37.05 (+3.7%; recorded 37.98 / 37.05).

All other rows, 1.3.0 against 1.2.2 (full tables in `results-cb78c223/tables.md`, each row next to the recorded values in `compare.md`):

| section | metric | 1.3.0 | 1.2.2 | change |
|---|---|---:|---:|---:|
| `used_memory` | B/key at 1M keys of 100 B | 146.8-147.0 | 146.9 | same |
| growth 100 B | RSS B/key at 5M / 10M / 25M / 50M | 144.8 / 144.0 / 140.5 / 140.4 | 146.0 / 144.8 / 140.9 / 140.6 | -0.8% / -0.6% / -0.3% / -0.2% |
| growth 1 KB | RSS B/key at 1M / 50M | 1089.7 / 1070.3 | 1085.2 / 1071.6 | +0.4% / -0.1% |
| warefeats | 2nd million RSS B/key, ASCII / random | 138.0 / 140.7 | 147.3 / 147.3 | -6.3% / -4.5% |
| `BGSAVE` | memory added GiB / duration s | 1.27 (1.26-1.29) / 29.5 | 1.37 (1.32-1.40) / 31.5 | -7.2% / -6.2% |
| `BGREWRITEAOF` | memory added GiB / duration s | 0.98 (0.96-1.01) / 32.6 | 1.03 (0.97-1.03) / 34.1 | -4.8% / -4.4% |
| #284 | keys evicted during a `BGSAVE` at `maxmemory`, 3 rounds | 0 | 0 | same |
| active defrag | RSS returned MB / give-back s / compaction s | 342 / 11.0 / 5 | 334 / 16.9 / 17 | +2.4% / -35% / -71% |
| snapshot load, own dump | load s / peak RSS GiB | 80.8 (80.4-81.6) / 38.43 | 82.9 (82.5-87.1) / 37.05 | -2.5% / +3.7% |

- Loading each build's dump with each build: 12 of 12 loads end with 30,000,000 keys and the same `used_memory` (30.08 GiB on 1.3.0, 30.07 on 1.2.2) and 34.29 GiB RSS after the load. 1.3.0 reads the 1.2.2 dump in 79.7 s (peak 38.33 GiB), 1.2.2 reads the 1.3.0 dump in 82.7 s (peak 37.05 GiB).
- No memtier client reported an error in any snapshot, eviction or defrag run.
- Not run: round 4 of the snapshot and 100 B growth rows, the `--threads 32` repeat of those rows, the three re-measurements (`harness/obs_*.sh`), and the warefeats throughput cells (not run in the recorded run either).

Files of the re-run, in `results-cb78c223/`: `tables.md`, `compare.md`, `charts/` (two SVGs: bytes per key of the warefeats cell, worst write during the snapshot) and `raw.tar.gz` (432 files, 1.4 MB: `raw/pair-a` client data, `raw/warefeats`, `raw/engine`, all ten charts of the suite in `charts/`, `summary.json`). As in the recorded run, the 54 MB file of seeded deletes of the defrag test (`dels-5000000.resp`) is not in the archive. The harness is the one of the recorded run (`harness/`).

The sections below are the recorded run.

**Verdicts**
- **Strings, bytes per key:** `used_memory` is identical (146.9 B/key at 1M keys of 100 B, 140.4 RSS at 50M; 1070.3 B/key RSS at 50M x 1 KB). RSS per key at 5M keys and above is 0.2% to 0.6% lower on 1.3.0. At 1M keys it is 4.6% higher on 1.3.0 (160.6 against 153.5 B/key in the growth test, 157.6 against 149.0 in the warefeats cell).
- **Snapshots:** `BGSAVE` adds 1.51 GiB on 1.3.0 against 1.53 on 1.2.2, `BGREWRITEAOF` 1.10 against 1.12. The worst write during `BGSAVE` is **335 ms on 1.3.0 against 308 ms on 1.2.2 (+8.7%)**, outside the spread (3.4%).
- **#284 holds:** 0 keys evicted during a `BGSAVE` at `maxmemory`, in all 6 runs (3 per build).
- **Snapshot load:** a 30M x 1 KB dump loads in **85.6 s on 1.3.0 against 90.5 s on 1.2.2 (-5%)**, and the peak RSS during the load is **37.98 GiB on 1.3.0 against 37.05 GiB on 1.2.2 (+2.5%)**. RSS after the load and `used_memory` after the load are the same (34.28 GiB, 30.08 GiB). Each build loads the other's dump: 30,000,000 keys every time (12 of 12 loads), identical `used_memory`.
- **Active defrag** gives back 343 MB in 12.3 s on 1.3.0 against 335 MB in 18.6 s on 1.2.2.
- The suite has no hash, set or sorted-set measurement; it writes string keys only (see the caveats).

## Headlines

| | 1.3.0 | 1.2.2 |
|---|---:|---:|
| warefeats 1M x 100 B, 1st million RSS B/key, ASCII / random values | 157.6 / 157.6 | 149.0 / 148.9 |
| growth to 50M keys, RSS B/key, 100 B / 1 KB (random) | 140.4 / 1070.3 | 140.7 / 1071.6 |
| `BGSAVE` of 30M x 1 KB at 100k SET/s: memory added / worst write | 1.51 GiB / 335 ms | 1.53 GiB / 308 ms |
| `BGREWRITEAOF`: memory added / worst write | 1.10 GiB / 357 ms | 1.12 GiB / 338 ms |
| #284: keys evicted during a `BGSAVE` at `maxmemory` (3 rounds) | 0 | 0 |
| load of a 30M x 1 KB snapshot (its own dump): time / peak RSS | 85.6 s / 37.98 GiB | 90.5 s / 37.05 GiB |

## Where 1.3.0 is behind

Rows where 1.3.0 is worse than 1.2.2 by more than the spread of the two builds. All values are per round.

| row | 1.3.0 | 1.2.2 | change | spread |
|---|---|---|---:|---:|
| warefeats, 1st million RSS B/key, ASCII values | 157.6, 157.6, 157.6 (3 rounds) | 149.0, 149.0, 148.9 (3 rounds) | 5.8% | 0.1% |
| warefeats, 1st million RSS B/key, random values | 157.5, 157.7, 157.6 (3 rounds) | 148.8, 148.9, 149.0 (3 rounds) | 5.8% | 0.1% |
| growth, 100 B, RSS B/key at 1M keys | 160.5, 160.6, 161.2, 160.2 (4 rounds) | 153.4, 152.9, 153.8, 153.5 (4 rounds) | 4.6% | 0.6% |
| `BGSAVE`, worst write ms | 344, 335, 333, 336 (4 rounds) | 306, 304, 314, 310 (4 rounds) | 8.7% | 3.4% |

Notes on these rows:
- `used_memory` is the same on both builds at 1M keys (146.9 B/key), so the 1M-key RSS difference is memory the allocator holds, 7.1 B/key at 1M keys (about 7.1 MB in total). It is gone at 5M keys: from 5M keys on, 1.3.0 RSS per key is lower. The second million of the warefeats cell (loaded on the same engine) is 140.7 B/key on 1.3.0 against 147.2 on 1.2.2.
- Both builds start 30 worker threads on this 32-vCPU server (auto: the CPUs minus 2); One repeat of these rows with `--threads 32` on 1.3.0 (`raw/pair-a-threads32`, 32 workers) gives the same picture: RSS 161.9 B/key at 1M keys, 145.8 at 5M, 144.5 at 10M, 140.7 at 25M, 140.5 at 50M (100 B values), and a worst write of 336 ms in the second in which `BGSAVE` is issued (the window also has one 416 ms second 50 s later). The worker count does not account for the 1M-key row or for the `BGSAVE` row.

## 1.3.0 against 1.2.2

Median (min-max) over the rounds. *Spread* is the larger of the two builds' (max-min)/median. Every table with per-round values is in [results/tables.md](results/tables.md), machine-readable in `results/summary.json`.

| section | metric | 1.3.0 | 1.2.2 | change | spread |
|---|---|---:|---:|---:|---:|
| warefeats ASCII | 1st M RSS B/key | 157.6 (157.6-157.6) | 149.0 (148.9-149.0) | 5.8% | 0.1% |
| warefeats ASCII | 1st M used B/key | 146.9 (146.9-146.9) | 146.9 (146.9-146.9) | 0.0% | 0.0% |
| warefeats ASCII | 2nd M RSS B/key | 140.7 (139.5-140.7) | 147.2 (147.2-147.3) | -4.4% | 0.9% |
| warefeats random | 1st M RSS B/key | 157.6 (157.5-157.7) | 148.9 (148.8-149.0) | 5.8% | 0.1% |
| warefeats random | 1st M used B/key | 146.9 (146.9-146.9) | 146.9 (146.9-146.9) | 0.0% | 0.0% |
| warefeats random | 2nd M RSS B/key | 140.8 (138.0-142.4) | 147.2 (146.9-149.4) | -4.3% | 3.1% |
| growth 100 B | RSS B/key at 1M | 160.6 (160.2-161.2) | 153.5 (152.9-153.8) | 4.6% | 0.6% |
| growth 100 B | RSS B/key at 5M | 145.4 (145.3-145.5) | 146.3 (146.1-146.4) | -0.6% | 0.2% |
| growth 100 B | RSS B/key at 10M | 144.3 (144.3-144.4) | 144.9 (144.9-145.1) | -0.4% | 0.2% |
| growth 100 B | RSS B/key at 25M | 140.6 (140.6-140.7) | 141.0 (140.9-141.1) | -0.2% | 0.1% |
| growth 100 B | RSS B/key at 50M | 140.4 (140.4-140.4) | 140.7 (140.6-140.7) | -0.2% | 0.0% |
| growth 100 B | load seconds, 50M keys | 19.5 (19.4-20.3) | 20.4 (20.3-26.8) | -4.4% | 31.5% |
| growth 1024 B | RSS B/key at 1M | 1090.1 (1089.7-1090.2) | 1085.1 (1085.1-1085.5) | 0.5% | 0.0% |
| growth 1024 B | RSS B/key at 5M | 1075.1 (1075.0-1075.1) | 1077.5 (1077.3-1077.6) | -0.2% | 0.0% |
| growth 1024 B | RSS B/key at 10M | 1074.1 (1074.1-1074.2) | 1076.0 (1075.8-1076.0) | -0.2% | 0.0% |
| growth 1024 B | RSS B/key at 25M | 1070.5 (1070.5-1070.5) | 1072.0 (1071.9-1072.0) | -0.1% | 0.0% |
| growth 1024 B | RSS B/key at 50M | 1070.3 (1070.3-1070.3) | 1071.6 (1071.6-1071.7) | -0.1% | 0.0% |
| growth 1024 B | load seconds, 50M keys | 34.4 (33.4-38.9) | 36.5 (34.3-42.0) | -5.7% | 20.9% |
| snapshot BGSAVE | memory added GiB | 1.51 (1.49-1.55) | 1.53 (1.52-1.55) | -1.6% | 4.2% |
| snapshot BGSAVE | duration s | 34.2 (33.9-35.7) | 34.5 (34.5-34.5) | -0.9% | 5.3% |
| snapshot BGSAVE | worst write ms | 335 (333-344) | 308 (304-314) | 8.7% | 3.4% |
| snapshot BGSAVE | write p99.9 ms | 2.46 (2.40-2.51) | 2.46 (2.32-2.54) | 0.3% | 9.1% |
| snapshot BGSAVE | write p99 before ms | 0.99 (0.88-1.08) | 0.88 (0.77-1.01) | 13.0% | 28.2% |
| snapshot BGSAVE | memory 60 s after GiB | 31.83 (31.76-31.98) | 31.81 (31.80-31.81) | 0.1% | 0.7% |
| snapshot BGREWRITEAOF | memory added GiB | 1.10 (1.08-1.13) | 1.12 (1.10-1.12) | -1.4% | 4.2% |
| snapshot BGREWRITEAOF | duration s | 37.1 (37.1-37.6) | 37.6 (37.0-37.6) | -1.3% | 1.6% |
| snapshot BGREWRITEAOF | worst write ms | 357 (353-366) | 338 (326-527) | 5.7% | 59.7% |
| snapshot BGREWRITEAOF | write p99.9 ms | 2.42 (2.40-2.56) | 2.42 (2.14-2.59) | -0.3% | 18.5% |
| snapshot BGREWRITEAOF | write p99 before ms | 1.00 (0.73-1.23) | 1.00 (0.99-1.05) | -0.0% | 50.5% |
| snapshot BGREWRITEAOF | memory 60 s after GiB | 32.74 (32.61-32.81) | 32.82 (32.75-32.85) | -0.2% | 0.6% |
| #284 eviction | keys evicted | 0 (0-0) | 0 (0-0) | -% | 0.0% |
| active defrag | RSS final MB | 384 (384-384) | 389 (389-389) | -1.2% | 0.2% |
| active defrag | RSS returned MB | 343 (343-344) | 335 (335-336) | 2.6% | 0.3% |
| active defrag | give-back s | 12.3 (11.8-12.5) | 18.6 (18.5-18.7) | -33.7% | 5.7% |
| active defrag | compaction s | 6 (6-6) | 20 (20-20) | -70.0% | 0.0% |
| active defrag | slab final MB | 319 (319-319) | 321 (321-321) | -0.7% | 0.1% |
| active defrag | GET p99 during compaction ms | 0.47 (0.45-0.50) | 0.64 (0.35-0.85) | -25.8% | 78.7% |
| active defrag | GET p99.9 during compaction ms | 0.78 (0.69-0.91) | 1.22 (0.78-1.61) | -35.8% | 68.6% |
| active defrag | SET p99 during compaction ms | 0.47 (0.41-0.74) | 0.64 (0.45-1.01) | -26.9% | 87.0% |
| active defrag | SET p99.9 during compaction ms | 1.33 (0.57-1.61) | 1.49 (1.09-3.00) | -10.2% | 128.0% |
| active defrag | GET p99 during / before (same run) | 1.01 (0.99-1.02) | 0.96 (0.93-0.99) | 5.5% | 6.2% |
| active defrag | GET p99.9 during / before (same run) | 0.97 (0.87-1.09) | 0.91 (0.88-1.03) | 6.6% | 22.8% |
| active defrag | SET p99 during / before (same run) | 1.02 (0.97-1.03) | 1.03 (0.89-1.17) | -0.5% | 26.6% |
| active defrag | SET p99.9 during / before (same run) | 0.98 (0.88-3.53) | 1.48 (0.88-1.76) | -33.9% | 270.8% |
| snapshot load, own dump | load s / peak RSS GiB | 85.6 (85.1-87.0) / 37.98 | 90.5 (90.4-91.1) / 37.05 | -5.4% / +2.5% | 1.6% (peak RSS) |

Throughput cells of the warefeats matrix (SET:GET at pipeline 1 and 30) were not run in this session.

## Snapshot load time and memory at load

30M keys x 1 KB of random bytes (memtier, as in the snapshot test), saved with `BGSAVE` by each build. Each build then cold-starts on each dump three times, in alternating order, page cache dropped before each start. *Load s* runs from the engine's "Found dump.kdb" log line to its "Loaded N keys" line. *Peak RSS* is the process's VmHWM over the whole load. Medians of 3 with the range of the load time.

| dump written by | loaded by | load s (engine log) | start to first PONG s | peak RSS during load GiB | RSS after load GiB | used_memory GiB | keys |
|---|---|---|---:|---:|---:|---:|---:|
| 1.3.0 | 1.3.0 | 85.6 (85.1-87.0) | 92.1 | 37.98 | 34.28 | 30.08 | 30,000,000 |
| 1.2.2 | 1.3.0 | 85.2 (84.8-85.5) | 91.6 | 38.37 | 34.29 | 30.08 | 30,000,000 |
| 1.3.0 | 1.2.2 | 92.5 (91.8-92.5) | 99.0 | 37.06 | 34.29 | 30.07 | 30,000,000 |
| 1.2.2 | 1.2.2 | 90.5 (90.4-91.1) | 97.0 | 37.05 | 34.29 | 30.07 | 30,000,000 |

- What matters is which build reads the dump, not which wrote it: 1.3.0 loads either dump in about 86 s, 1.2.2 in about 90 s.
- A dump written by 1.2.2 loads on 1.3.0 with 30,000,000 keys and the same `used_memory`; a dump written by 1.3.0 loads on 1.2.2 the same way. Peak RSS per start (GiB): 1.3.0 reading its own dump 37.98, 37.82, 38.41, 1.2.2 reading its own dump 37.05, 37.05, 37.05.
- No memtier client reported an error in any snapshot, eviction or defrag run, and every `BGSAVE` and `BGREWRITEAOF` finished with status ok.

## Three rows measured again: where the difference comes from

Three rows of the comparison that are worse on 1.3.0 than on 1.2.2 were measured again on the same engine VM, after the queue, with the scripts `harness/obs_rss1m.sh`, `harness/obs_loadtrace.sh` and `harness/obs_fork.sh`
(raw data in `raw/observations` of `results/raw.tar.gz`). Nothing in the engine was changed; this section reports what the data shows.

### Worst write during `BGSAVE` (1.3.0 335 ms against 1.2.2 308 ms in the suite)

- The suite value repeats: 335 ms (333-344, 4 rounds) against 308 ms (304-314, 4 rounds). In 7 of the 8 `BGSAVE` windows the worst second of the window is within 2 s of the second in which `BGSAVE` is issued, on both builds
  (the eighth, 1.3.0 round 4, has a 415 ms second 176 s later and 336 ms at the issue second). Other seconds of the windows reach 210 ms on both builds: that is a TCP retransmission timeout on the public client path, not the engine.
- `BGSAVE` does not call `fork` in either build. With `strace` attached to the engine (30M x 1 KB, no client traffic), `BGSAVE` creates 24 writer threads with `clone3` (each call under 0.2 ms) and no process. The creation of the 24 threads is
  spread over **318 and 322 ms on 1.2.2 and 345 and 348 ms on 1.3.0 (+8%)**, the same difference as the worst write; the first writer finishes 292-298 ms (1.2.2) and 324 ms (1.3.0) after the first `clone3`.
  So the pause belongs to the start phase of the snapshot, which takes about 26 ms longer on 1.3.0 with this dataset. What that phase does between the thread creations is not visible from the system calls.
- Not the cause: memory size (RSS 30.15 GiB on 1.3.0 and 30.18 GiB on 1.2.2 before the `BGSAVE`; page tables 62,520 kB and 64,372 kB), huge pages (none on either build), worker count (30 on both).
  The number of memory mappings differs a lot (445 on 1.3.0 against 15,984 on 1.2.2), and the build with fewer mappings is the slower one here.

### Peak RSS while loading a snapshot (1.3.0 37.98 GiB against 1.2.2 37.05 GiB in the suite)

- The suite value repeats: 37.98 GiB (3 starts) against 37.05 GiB (3 starts), +2.5%. The trace of the process every 0.1 s (2 starts per build, own dump) shows the same shape on both builds: RSS grows steadily to 36.7-36.8 GiB and
  the engine ends the load by trimming the allocator, after which both builds sit at 34.29 GiB.
- The difference is in the last 10-20 s before the trim. 1.2.2 rises from 36.7 to 37.04 GiB in the last 30 s. 1.3.0 rises from 36.8 GiB (72 s) to 37.4 GiB (92 s) and then to **38.40 and 38.59 GiB** about 5 s before the end of the load
  (+1.6 to +1.8 GiB over the plateau against +0.3 GiB on 1.2.2). The load itself is 15-20 s shorter on 1.3.0 (about 104-105 s against 123-125 s from `docker run` to the first answer in the trace).
- At the first PONG 1.3.0 reports `used_memory` 30.36 GiB against 30.07 GiB, with `value_slab_full_free_bytes` of 1.67 GB (a counter 1.2.2 does not have); the allocator trim count is 2. The extra peak is memory the allocator holds
  for the end-of-load phase before it is returned, about 1.5 GiB more than on 1.2.2; steady state after the load is identical.

### RSS after the first million keys (1.3.0 160.6 B/key against 1.2.2 153.5 B/key in the suite)

- The suite value repeats (+4.6%). Writing 100 B values in steps of 100k keys (2 runs per build) shows where the difference is: RSS minus `used_memory` (memory the process holds beyond what the engine counts) is 25.6 MB on 1.3.0 and 23.8-24.0 MB
  on 1.2.2 at 900k keys, and then **34.4-34.5 MB on 1.3.0 against 26.1-27.4 MB on 1.2.2 at 1M keys**. Between 900k and 1M keys `used_memory` grows by 22 MB on both builds (a table or segment growth step), and the gap grows by 8.8 MB on 1.3.0 against 2.3-3.4 MB on 1.2.2.
- 1.2.2 has its own step later, between 1.5M and 2M keys (gap 26.5-27.7 MB to 33.7-33.9 MB), where 1.3.0 has already come back down (30.4 MB at 2M keys). From 2M keys on the gap is 30.4-31.4 MB on 1.3.0 and 31.0-33.9 MB on 1.2.2, which is
  why RSS per key is lower on 1.3.0 from 5M keys. The 1M checkpoint of the suite sits right after 1.3.0's step and before 1.2.2's, so the +4.6% is the position of the step, about 7-8 MB at that one point, not a per-key cost.
- Not the cause: huge pages (none), worker count (30 on both), mappings (395 against 785 at 6M keys). `used_memory` per key is identical (146.9 B).

## What ran

| | VM | region | used for |
|---|---|---|---|
| engine | Standard_E32ds_v5 (32 vCPU, 251 GiB, Xeon Platinum 8370C, 1.2 TB local disk), Ubuntu 24.04, kernel 7.0.0-1017-azure | swedencentral | every engine, one at a time |
| client | Standard_D32ls_v5 (32 vCPU, 62 GiB), same image | swedencentral | memtier_benchmark 2.5.1 and the drivers |

Engines in Docker with host networking and seccomp unconfined (io_uring allowed), data directory on the engine VM's local disk. Engine and client are in separate resource groups, so the client reaches the engine over its public address inside the region (memtier reports about 0.65 ms per request at pipeline 1).

| build | what | binary SHA-256 |
|---|---|---|
| 1.3.0 | commit `d013eed544ad7867da16d68b3c1342aa794197fe`, release tarball `kividb-linux-x86_64.tar.gz` (default variant) `77bd9288d71105b98671949fa36eed6246b01d859516c33ba7a1fb7ac570409b` | `dd35dcacc0e048e33021f8d23642ef51985a86c0a3a6f762fa71817fd45e610d` |
| 1.2.2 | v1.2.2 release tarball `3af9821b71801006835b7fc208a16a890fb0c8fa709ffabf2ad115641da9c51d`, `SHA256SUMS.txt` check OK | `38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e` |

Worker threads at start (recorded in `results/raw.tar.gz`, `engine.txt` of each run): **both builds start 30** (auto: the CPUs minus 2). Defaults were used.

**Method.** The 1.2.1 drivers, with the changes in [NOTES.md](NOTES.md): growth (1M, 5M, 10M, 25M, 50M keys of 100 B and 1 KB), the snapshot test (30M x 1 KB, 100k uniformly random SET/s, `BGSAVE` then `BGREWRITEAOF`, 420 s windows), #284 (10M x 1 KB, `maxmemory` = used + 10%, `allkeys-lru`, `BGSAVE` under 100k same-size overwrites/s), active defrag (5M x 100 B, delete a seeded random half under 80k GET/s + 20k SET/s, `PROBE=300`), the warefeats memory cells (a324d29, `memory-load` and `memory-load-random`), and the snapshot load test. Rounds alternate which build goes first (round 1: 1.3.0 first).

## Caveats

- Active defrag ran on this same pair, not on a separate pair B.
- The warefeats memory cells ran with memtier on the engine VM itself (private address): they take 1 connection at pipeline 1, which is slow over the public path. They measure bytes per key, which does not depend on the path. The other drivers ran from the client VM.
- The warefeats throughput cells were not run.
- Memory is measured for string keys only. The suite has no per-key figure for hashes, sets or sorted sets, so the packed small-collection encoding of 1.3.0 is not measured here.
- 3 rounds per build, 4 for snapshot and for 100 B growth (the 4th as the rerun of the flagged rows). One run each of the `--threads 32` repeat of those rows (in `raw/pair-a-threads32`). Defrag: 3 rounds. The active-defrag-off control of 1.2.1 was not run.

### Files

- `results/tables.md`: every table, per round; `results/summary.json`: the same rows as JSON.
- `results/raw.tar.gz`: `tar xzf results/raw.tar.gz` unpacks to `raw/pair-a` (client data, including `loadtime.csv`), `raw/pair-a-threads32`, `raw/warefeats`, `raw/engine` (versions, SHAs, lscpu, VM creation logs), `raw/observations` (the three re-measurements).
- `charts/`: as in the 1.2.1 suite, with labels 1.3.0 and 1.2.2.
- `harness/`: the drivers; `harness/queue-a.txt` is the job list; `harness/make_readme.py` writes this file; `harness/obs_*.sh` are the re-measurements.

The JSON summaries are packed with the raw data: `results/summary.json` is `summary/summary.json` in `results/raw.tar.gz`.
