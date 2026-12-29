# Functional checks on 1.3.0, commit `cb78c223`: tables

Run on 2026-12-15 with the published Linux x86_64 binaries (default, `lua`, `tls`, `full`), next to the released 1.2.2 (and 1.2.1 as a source of files and of a replication master) on the same machines. Every column below is taken from the files in `raw.tar.gz` (`summaries/` has the per-area summary lines).

"Acknowledged writes not read back" counts writes the client was told succeeded and that the check did not find afterwards. The three counters of the harness in the raw files are reported here as: acknowledged writes not read back, older value read, different value read.

## Redis Tcl suite (D4s_v5)

| run | passed | failed | units ended early |
|---|---:|---:|---:|
| 1.3.0 `io_uring` | 2694 | 8 | 0 |
| 1.3.0 `tokio` | 2696 | 6 | 0 |
| 1.2.2 `io_uring` (first run) | 2375 | 3 | 3 |
| 1.2.2 `io_uring` (run again) | 2698 | 5 | 0 |
| 1.2.2 `tokio` | 2700 | 3 | 0 |

No failure outside `scripts/redis_compat_known_failures.txt` (the script prints "No failures outside ..." for both 1.3.0 runs). Failing units on 1.3.0 `io_uring`: `unit/hyperloglog` 20/1, `unit/introspection-2` 47/1, `unit/latency-monitor` 10/1, `unit/querybuf` 1/2, `unit/scripting` 218/1, `unit/type/hash` 85/2; on `tokio` the same without `unit/querybuf`. The first 1.2.2 `io_uring` run had three units that ended early (`unit/geo`, `unit/querybuf`, `unit/type/list`, 0 tests run in each); it was run again from the start and the second run is the one in the table. Both are in the archive (`tcl/res/122-uring`, `tcl/res/122-uring-rerun`).

## Persistence (47 checks per run)

| build | runs | result | acknowledged writes in the runs | not read back |
|---|---|---|---:|---:|
| 1.3.0 | default, `lua`, `tls`, `full` x `io_uring`, `tokio` (8) | 47/47 in every run | 1,337,023 | 0 |
| 1.2.2 | default, `full` x `io_uring`, `tokio` (4) | 47/47 in every run | 647,530 | 0 |

Acknowledged writes in the `always16`, `everysec16`, rewrite and `BGSAVE` sections per run, 1.3.0: 155,533 (default `io_uring`), 163,940 (default `tokio`), 171,557 (`lua` `io_uring`), 151,499 (`lua` `tokio`), 182,769 (`tls` `io_uring`), 173,109 (`tls` `tokio`), 159,929 (`full` `io_uring`), 178,687 (`full` `tokio`): 1,337,023 in total, 0 not read back. 1.2.2: 150,430, 158,567, 175,590, 162,943: 647,530.

Syncs per write, default build, `appendfsync always`: 5,000 `fdatasync` calls for 5,000 SETs from one client and 5,005 (`io_uring`) or 5,028 (`tokio`) for 40,000 SETs from 16 clients; with `everysec` 2-4 per run. Hash field TTLs: 0 of 200 hashes differ after AOF replay, backup restore and on a replica (default and `full`); the digests of 6 hashes with field TTLs are equal before and after `SAVE` and restart.

## Power cut with `appendfsync always` (`sysrq-b`, premium SSD, host caching None)

| build | rounds | acknowledged writes | not read back |
|---|---:|---:|---:|
| 1.3.0 (`cb78c223`) | 7 | 93,102 | 0 |
| 1.2.2 (same session) | 7 | 105,578 | 0 |
| 1.3.0 recorded run | 7 | 110,612 | 0 |

The 7 rounds per build: default `io_uring` x3, default `tokio` x2, `full` `io_uring` x1, `full` `tokio` x1. A second D4s_v5 VM held the writing client; the server VM was reset with `echo b > /proc/sysrq-trigger`, started again and compared with the client's list. Per-round logs: `power-loss/pl-logs/`.

## Expiry and idle CPU (one D4s_v5; 11M keys, 10M with a TTL, 1M without)

| item | 1.3.0 | 1.2.2 | recorded 1.3.0 |
|---|---|---|---|
| keys gone before their deadline / deadlines changed | 0 / 0 in all 5 idle runs | 0 / 0 | 0 / 0 |
| keys without a TTL kept after the forward clock step | 1,000,000 in every run | 1,000,000 | 1,000,000 |
| idle CPU, 60 s, `io_uring` (% of one core) | 1.45, 1.467, 1.50 | 1.317, 1.333, 1.367 | 1.43-1.47 |
| idle CPU, 60 s, `tokio` | 1.533, 1.567 | 1.433, 1.45 | 1.58 |
| clock step back, CPU % (`io_uring`) | 1.033-1.117 | 0.917-0.933 | 1.07-1.10 |
| clock step forward, CPU % (`io_uring`) | 6.35-6.675 | 6.625-6.825 | 6.5-6.8 |
| keys expired by the forward step | 9.445-9.448M | 9.443-9.449M | about 9.54M |

Idle CPU on 1.3.0 is 0.1 to 0.2 percentage points of one core above 1.2.2 on this key set (about 8-10%). The forward step expires 9.44-9.45M keys in this run; the recorded run counted about 9.54M.

Oracle load with a replica (300 s; a model checker applies a random command mix and compares every key with its model): 8 runs, 0 errors, 0 final mismatches, 0 ambiguous results, replica link up. After the load stops, master and replica hold the same keys in every run (343,780 to 346,317) with 0 value or TTL differences.

| mode | 1.3.0 (2 runs) | 1.2.2 (2 runs) |
|---|---|---|
| `io_uring` | 3,130,153 / 3,137,933 | 3,112,451 / 3,035,716 |
| `tokio` | 2,740,604 / 2,838,337 | 2,783,304 / 2,831,919 |

## Snapshot, AOF and full sync across versions (6 scenarios, 13 comparisons per pair)

| files written by | read by | result |
|---|---|---|
| 1.2.2 default | 1.3.0 default | 13/13 equal |
| 1.2.2 default | 1.3.0 `full` | 13/13 equal |
| 1.2.2 `full` | 1.3.0 `full` | 13/13 equal |
| 1.2.2 default | 1.2.2 (control) | 13/13 equal |
| 1.2.1 default | 1.3.0 default | 13/13 equal |
| 1.2.1 default | 1.3.0 `full` | 13/13 equal |
| 1.2.1 `full` | 1.3.0 `full` | 13/13 equal |

The comparator reports two representation classes besides real differences (`ts_label_order`, the order of time-series labels; `vemb_text`, the text form of vector components). Real differences are 0 in every comparison.

## Replication (one D16s_v5 VM, servers in network namespaces; both builds in alternation)

| scenario | runs per build | recovery, 1.3.0 | recovery, 1.2.2 | WAIT-acknowledged writes not read back |
|---|---:|---|---|---:|
| `kill -9` of the master, plain SET | 9 | 1.09-1.10 s | 1.09-1.10 s | n/a |
| `kill -9`, WAIT after every write | 3 | 6.29-6.30 s | 6.29-6.30 s | 0 of 319,797 / 319,899 / 318,920 (1.3.0); 0 of 319,314 / 319,547 / 319,462 (1.2.2) |
| `kill -9`, `min-replicas-to-write 1` | 3 | 6.49-6.50 s | 6.49-6.50 s | n/a |
| Sentinel `kill -9` | 6 | 6.3-6.4 s | 6.3-6.4 s | n/a |
| Sentinel, `replica-priority 0` | 2 | 6.29-6.30 s | 6.3-6.4 s | n/a |
| rolling upgrade 1.2.2 to 1.3.0 under load | 3 | 14.8-22.8 s | 1.2.2 to 1.2.2 control: same range | 0 acknowledged writes not read back |

Master/replica comparison after every scenario: 0 real differences; `DIGEST` and `DIGEST-VALUE` equal in 9 of 9 comparisons on 1.3.0 (equality scenario, 3 repetitions: streamed replica, full-synced replica, restarted replica). Hash-field-TTL scenarios (`race` x3, `lag_stop` x3, `lag_netem` x3, `fullsync` x3, `chain`, `promote`, 1.2.2 controls): 0 keys differ, 0 field-TTL differences; in `chain` the sub-replica holds no data because KiviDB refuses chained replicas. Pair check (`HPEXPIRE`/`HGETEX` race, 300 tries per run): the replica lacks the field in 0 tries on 3 runs of 1.3.0 and 1 run of 1.2.2. `mixed.sh`: 29 expectation lines per build, 16 match and 13 differ on both builds, identical to the recorded run.

### Asynchronous replication tail

With plain SET (no WAIT) a master that is killed has some writes it acknowledged that had not yet been sent to a replica; they are not on the promoted node. The counts per build, summed over the runs of each scenario (every run shows 0 older values and 0 different values read; WAIT-acknowledged writes: 0 in all runs):

| scenario | runs per build | 1.3.0: writes not on the promoted node | 1.2.2 |
|---|---:|---|---|
| `kill -9`, plain SET | 9 | 5 (four runs, with 1, 1, 2 and 1) | 2 (two runs, with 1 each) |
| `kill -9`, `min-replicas-to-write 1` | 3 | 1 | 0 |
| `kill -9`, WAIT after every write (writes made without WAIT only) | 3 | 1 | 0 |
| Sentinel `kill -9` | 6 | 1 | 2 |
| Sentinel, `replica-priority 0` | 2 | 0 | 1 |

Per run the range is 0-2 on both builds. 1.3.0 shows more runs with a non-zero count than 1.2.2 in plain-SET failover (4 runs of 9 against 2 of 9, 5 writes against 2); with the sentinel runs the totals are 1 against 3. The per-run numbers are in `summaries/failover-sentinel.txt` (the column for writes not read back).

## Cluster (3 masters + 3 replicas, 6 nodes on the D16s_v5 VM; 4 passes per build in alternation)

| item | 1.3.0 | 1.2.2 | recorded 1.3.0 / 1.2.2 |
|---|---|---|---|
| `kill -9` of a master under 16 writers: replica promoted after | 5.55, 5.45, 5.75, 5.85 s | 5.64-6.25 s | 5.64-5.75 s / 5.54-5.75 s |
| manual `CLUSTER FAILOVER`: promoted after | 0.01 s (4 of 4) | 0.01 s (3), 0.11 s (1) | 0.01 s / 0.01-0.11 s |
| reshard of 1,200 slots under load (12 runs per build, `redis-cli --cluster reshard`, exit code 0) | 28.6-35.8 s (29.6, 29.8, 30.0, 29.3, 29.4, 29.5, 29.9, 30.1, 33.8, 35.1, 35.8, 28.6) | 35.0-40.9 s | 27.2-28.9 s / 37.5-42.3 s |
| acknowledged writes not read back / older value read / different value read, all 16 failover runs | 0 / 0 / 0 | 0 / 0 / 0 | 0 / 0 / 0 |
| end state: `redis-cli --cluster check`, slots, differences found by `bigcheck` | OK, 16384, 0 | OK, 16384, 0 | OK, 16384, 0 |

Three of the 12 reshards on 1.3.0 take more than 33 s (33.8, 35.1, 35.8); the other nine take 28.6-30.1 s. The recorded 1.3.0 runs took 27.2-28.9 s; 1.2.2 took 35.0-40.9 s here and 37.5-42.3 s in the recorded run.

One `kill -9` run of 1.3.0 (cycle 1, kill at 20 s) has one list push that the master acknowledged and that is not on the promoted node (the asynchronous tail described above); the 7 other kill runs (3 more on 1.3.0, 4 on 1.2.2) have none. Strings: 0 in all 8.

| item | result |
|---|---|
| rolling upgrade 1.2.2 to 1.3.0 under load, 3 masters + 3 replicas (replicas first, then one `CLUSTER FAILOVER` per shard, 0.01 s each, replica link up 1.01 s after each restart) | 249,089 acknowledged writes, 0 not read back; `--cluster check` OK, 16384 slots |
| slot migration between 1.3.0 and 1.2.2 nodes in both directions (1,000 slots by `IMPORT`, then 1,200 slots by reshard under load) | all complete; 0 acknowledged writes not read back, 0 `bigcheck` differences; reshards 22.4 s and 40.8 s |

## Mixed-version replication (comparator: 6 steps per pair)

Steps: streamed load, full sync, streamed mutations after the full sync, link cut then writes, replica restart with writes meanwhile, master restart.

| master | replica | steps equal | sync used after the link cut / replica restart |
|---|---|---|---|
| 1.2.2 | 1.3.0 | 6/6 | partial resync, partial resync |
| 1.2.2 `full` | 1.3.0 `full` | 6/6 | partial resync, partial resync |
| 1.3.0 | 1.2.2 | 6/6 | full sync, full sync (as 1.2.2 with 1.2.2) |
| 1.3.0 `full` | 1.2.2 `full` | 6/6 | full sync, full sync |
| 1.2.1 | 1.3.0 | 6/6 | partial resync, partial resync |
| 1.3.0 | 1.3.0 (control) | 6/6 | partial resync, partial resync |
| 1.2.2 | 1.2.2 (control) | 6/6 | full sync, full sync |

## Not run

- `p6`/`drive35` (the cluster import-with-failover timing rows of the recorded run) and `repro_orphan.py`.
- Cargo test suites, container images, `.deb`/`.rpm` packages, AArch64 builds: the checks ran on the release tarballs, as in the recorded run.
