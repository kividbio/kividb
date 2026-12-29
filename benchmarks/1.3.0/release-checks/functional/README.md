# 1.3.0 functional release checks

**Build under test:** 1.3.0, the published Linux x86_64 release artifacts (default, `lua`, `tls` and `full` variants; nothing was
built on the test machines). **Baseline:** 1.2.2, the released default and full tarballs, checked against `SHA256SUMS.txt` on
every VM. Every run starts the server and reads `kividb_version` from `INFO server`; a run whose version differs from its label
stops. The harness is in `harness/<area>/`; the earlier round of the same checks for 1.2.1 is
`benchmarks/1.2.1/release-checks/functional/`.

| artifact | sha256 |
|---|---|
| 1.3.0 default, tarball | `77bd9288d71105b98671949fa36eed6246b01d859516c33ba7a1fb7ac570409b` |
| 1.3.0 lua, tarball | `082d18809381327c11d5ca7ca79c69278f141c28688972ecb0b608945728b03c` |
| 1.3.0 tls, tarball | `a7edc57ba626c255f1f16a91ba59a523067c1b9d3af555d4a5863fd3498cbbc0` |
| 1.3.0 full, tarball | `6211d4486d7398e7894bbbf0eb9aa089f604d9a27372120582d0b6151c88c968` |
| 1.2.2 default, binary | `38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e` |
| 1.2.2 full, binary | `ac5e05fe1274fd1167780e512bc03aa103340f42525a2cef4a2a762e47317ad5` |

Two 1.3.0 defaults change how the checks are driven: `enable-debug-command` is `no` (the harness starts 1.3.0 with
`--enable-debug-command yes` where it uses `DEBUG`; 1.2.2 has no such option) and the default worker count is the available CPUs
minus two. No worker setting was changed: each build ran its own default. Each I/O model (`io_uring`, `tokio`) was forced and the
start banner checked.

**Machines (Azure, Ubuntu 24.04, one resource group per VM role, all deleted at the end):**

| role | size | what ran |
|---|---|---|
| Tcl suite | D4s_v5 | Redis Tcl suite, both builds, both I/O models |
| persistence | D4s_v5 + P30 data disk (host caching None) | persistence, snapshot/AOF/full sync across versions |
| power loss | D4s_v5 + P30, separate client VM | `sysrq-b` power cut, 10 rounds per build |
| expiry | D4s_v5 | expiry, idle CPU, clock steps, oracle load with a replica |
| replication (two VMs, two runs) | D16s_v5 | 3 servers in network namespaces + client, both builds in alternation |
| cluster | D16s_v5 | 3 masters + 3 replicas in network namespaces + client |

## Run again on `cb78c223`

The same areas on the final build, commit `cb78c223`, on 2026-12-15: the Linux x86_64 binaries (default, `lua`, `tls`, `full`; SHA-256 of the extracted binaries in `results-cb78c223/env.txt`) against the released 1.2.2 (and 1.2.1 as a source of files and of one replication master) on the same machines in the same session. Machines (Azure, centralindia, Ubuntu 24.04): `Standard_D4s_v5` for the Tcl suite, for persistence and the power cut (server VM plus a second D4s_v5 VM as the client), for expiry, and for the snapshot and mixed-version checks; one `Standard_D16s_v5` for replication, with the cluster checks after them on the same VM (the VM planned for the cluster could not be created: regional core quota). **The recorded run below stays as it is.**

| area | 1.3.0 `cb78c223` | 1.2.2, same session | recorded 1.3.0 |
|---|---|---|---|
| Tcl suite, passed/failed: `io_uring` / `tokio` | 2694/8, 2696/6 | 2698/5, 2700/3 | 2694/8, 2696/6 |
| Persistence, 47 checks per run | 47/47 in 8 runs (default, `lua`, `tls`, `full` x `io_uring`, `tokio`) | 47/47 in 4 runs | 47/47 in 8 runs |
| Power cut, `appendfsync always`: acknowledged writes not read back | 0 of 93,102 (7 rounds) | 0 of 105,578 (7 rounds) | 0 of 110,612 |
| Snapshot, AOF and full sync across versions | files from 1.2.2: 13/13 equal in each of 3 combinations; files from 1.2.1: 13/13 in each of 3 | 1.2.2 to 1.2.2 control: 13/13 | 13/13 |
| WAIT-acknowledged writes not read back after `kill -9` | 0 (3 runs, about 319,000 each) | 0 (3 runs) | 0 |
| Master/replica comparison | 0 differences; `DIGEST` and `DIGEST-VALUE` equal in 9 of 9 | 0 differences | 0 differences |
| Failover recovery: plain SET / WAIT / `min-replicas-to-write` / Sentinel | 1.09-1.10 s / 6.29-6.30 s / 6.49-6.50 s / 6.29-6.40 s | the same ranges | 1.09-1.10 s / about 6.3 s / about 6.5 s / 6.3-6.4 s |
| Rolling upgrade 1.2.2 to 1.3.0 under load (3 runs) | 0 acknowledged writes not read back, 14.8-22.8 s | 1.2.2 to 1.2.2 control: same | 14.9-22.8 s |
| Cluster rolling upgrade, 3 masters + 3 replicas | 249,089 acknowledged, 0 not read back, `--cluster check` OK, 16384 slots | n/a | n/a |
| Cluster `kill -9` of a master: promoted after | 5.45-5.85 s (4 runs) | 5.64-6.25 s | 5.64-5.75 s |
| Manual `CLUSTER FAILOVER` | 0.01 s | 0.01 s (once 0.11 s) | 0.01 s |
| Reshard of 1,200 slots under load (12 runs per build) | 28.6-35.8 s (three above 33 s) | 35.0-40.9 s | 27.2-28.9 s |
| Idle CPU, `io_uring` / `tokio` (% of one core) | 1.45-1.50 / 1.53-1.57 | 1.32-1.37 / 1.43-1.45 | 1.43-1.47 / 1.58 |
| Expiry (idle, clock step, oracle load with a replica) | no key gone before its deadline, no deadline changed, the 1M keys without a TTL kept; 0 errors, 0 final mismatches in 4 oracle runs | the same | the same |
| Mixed versions | 1.2.2 master + 1.3.0 replica 6/6 steps equal, with partial resync; 1.3.0 master + 1.2.2 replica 6/6 equal (always a full sync, as 1.2.2 with 1.2.2); 1.2.1 master + 1.3.0 replica 6/6; slot migration in both directions between 1.3.0 and 1.2.2 completes with 0 acknowledged writes not read back (reshards 22.4 s and 40.8 s); hash-field TTL scenarios: 0 keys differ; `mixed.sh` 16 match and 13 differ | `mixed.sh` 16 and 13 | `mixed.sh` 16 and 13 |

Points that are not "equal":

- Three of the 12 reshards on 1.3.0 take 33.8, 35.1 and 35.8 s, above the nine that take 28.6-30.1 s and above the recorded 27.2-28.9 s; 1.2.2 takes 35.0-40.9 s in this session (recorded 37.5-42.3 s).
- Idle CPU on 1.3.0 is 0.1 to 0.2 percentage points of one core above 1.2.2 (about 8-10%), as in the recorded run.
- **Asynchronous replication tail.** Writes that a master acknowledged without WAIT and had not yet sent to a replica when it was killed are not on the promoted node. In plain-SET failover this is 0-2 writes per run on both builds (1.3.0: 5 writes in 4 of 9 runs; 1.2.2: 2 writes in 2 of 9 runs); the other kill scenarios add 3 writes on 1.3.0 (one each in `min-replicas-to-write`, in the WAIT run for writes made without WAIT, and in Sentinel) and 3 on 1.2.2 (all in Sentinel). In the cluster, one list push in one of four `kill -9` runs on 1.3.0 is not on the promoted node and none in four on 1.2.2; strings: 0 in all runs. WAIT-acknowledged writes: 0 in all runs. Different value read: 0 in every run.

First runs that are not part of the numbers above, and the runs that replace them:

- Tcl suite, 1.2.2 `io_uring`: the first run ended 3 units early (`unit/geo`, `unit/querybuf`, `unit/type/list`: 0 tests run in each; 2375 passed, 3 failed); it was run again from the start (2698/5), which is the row above. Both are in the archive.
- Snapshot, AOF and full sync and the mixed-version replication checks: a first run that shared its machine with the other check at the same time was discarded and both checks were run again one after the other (the first run's folders are not in the archive).

Not run: `p6` and `drive35` (the cluster import-with-failover rows of the recorded run) and `repro_orphan.py`.

Files, in [results-cb78c223/](results-cb78c223/): `tables.md` (all numbers of this section with their scenario rows), `env.txt` (build, binaries, machines) and `raw.tar.gz` (2,800 small files: the Tcl unit logs, per-run persistence results, the power-cut logs, the expiry and oracle result files, the snapshot comparison diffs, the replication and cluster scenario files `summary.json`, `verify.json`, `kvdiff.json`, `timeline.csv`, `events`, `check` outputs, and `summaries/` with the per-area summary lines). Left out of the archive: server data directories, snapshots and AOF files, server logs, the per-writer logs and timelines (60 KB and more each) and the first runs that were discarded. The per-run driver scripts of this run are not in the archive.

## Verdict

Every area passes. No WAIT-acked write and no write persisted with `appendfsync always` is absent afterwards, no master/replica
difference was found in any run, and no server crashed. The cluster first-IMPORT failover and the orphan check promote the replica,
and the reshard of 1,200 slots takes 27-29 s on 1.3.0 against 37-42 s on 1.2.2. Idle CPU with 11M keys with TTLs is 8-10% higher on 1.3.0.

| area | 1.3.0 | 1.2.2 |
|---|---|---|
| Tcl suite, per unit (passed/failed): `io_uring` / `tokio` | 2694/8, 2696/6 | 2698/5, 2700/3 |
| Persistence, 47 checks per run | 47/47 in 8 runs | 47/47 in 4 runs |
| Power loss, `appendfsync always`: acked writes not found | 0 of 110,612 (7 rounds) | 0 of 94,241 (7 rounds) |
| Snapshot, AOF, full sync across versions | 13 of 13 equal | 13 of 13 (control) |
| WAIT-acked writes not found after `kill -9` of the master | 0 | 0 |
| Master/replica differences (every scenario) | 0 | 0 |
| Cluster `kill -9` of a master: replica promoted after | 5.64, 5.75, 5.75, 5.65 s | 5.54-5.75 s |
| Cluster reshard of 1,200 slots | 27.2-28.9 s (12 runs) | 37.5-42.3 s (12 runs) |
| Idle CPU, 11M keys with TTLs, `io_uring` (% of one core) | 1.43-1.47 | 1.30-1.35 |

## 1. Expiry (`harness/expiry/`, D4s_v5)

11M keys, of which 10M carry a TTL (1M keys have none, plus hashes with field TTLs). In every idle, clock-step and oracle run: 0
keys expired before their deadline, 0 deadlines changed, every key due at the stepped clock is gone, the 1M keys without a TTL
are present.

Idle CPU, 60 s window, % of one core:

| I/O model | 1.3.0 | 1.2.2 |
|---|---|---|
| `io_uring` | 1.45, 1.467, 1.433 | 1.30, 1.317, 1.35 |
| `tokio` | 1.583, 1.583 | 1.45, 1.483 |

1.3.0 uses 8-10% more idle CPU than 1.2.2 on this key set (about 0.13 percentage points of one core).

Clock step (CPU % of one core while the step is processed): 1.3.0 `io_uring` 1.07-1.10 back, 6.5-6.8 forward; 1.2.2 `io_uring`
0.87-0.92 back, 6.8-7.1 forward. A forward step expires about 9.54M keys; all of them are gone and the 1M keys kept.

Oracle load (a model checker applies a random command mix and compares every key against its model; 300 s with a replica).
Every run: errors 0, final mismatch 0. The replica compare after quiet is identical in every replica run (about 345,000 keys,
0 value or TTL differences).

| mode | 1.3.0 (2 runs) | 1.2.2 (2 runs) | change of the mean |
|---|---|---|---|
| replica, `io_uring` | 3,304,570 / 3,278,659 | 3,209,823 / 3,187,356 | +2.9% |
| replica, `tokio` | 2,952,545 / 2,960,977 | 2,899,169 / 2,922,571 | +2.0% |

## 2. Redis Tcl suite (`harness/redis-suite/`, D4s_v5)

41 units of the suite shipped in each tree (`scripts/redis_compat.sh` of the 1.3.0 tree for 1.3.0, the 1.2.2 tree's script for
1.2.2), full build, I/O model forced.

| run | passed | failed |
|---|---|---|
| 1.3.0 `io_uring` | 2694 | 8 |
| 1.3.0 `tokio` | 2696 | 6 |
| 1.2.2 `io_uring` | 2698 | 5 |
| 1.2.2 `tokio` | 2700 | 3 |

The failing tests are the entries of `scripts/redis_compat_known_failures.txt`: `unit/type/hash` 85/2 on 1.3.0 (87/0 on
1.2.2), `unit/latency-monitor` 10/1 (12/0), `unit/querybuf` 1/2 on `io_uring` (3/0 on `tokio`), `unit/type/hyperloglog` 20/1,
`unit/introspection-2` 47/1, `unit/scripting` 218/1. 1.3.0 reports "No failures outside scripts/redis_compat_known_failures.txt".

## 3. Persistence (`harness/persistence/`, D4s_v5, P30 data disk)

`persist.py`, 47 checks per run: 1.3.0 default, `lua`, `tls` and `full` on both I/O models (8 runs), 1.2.2 default and full on
both (4 runs). 47 of 47 in all 12 runs; every `always16`, `everysec16`, rewrite and `BGSAVE` section reports 0 acknowledged
writes not found.

- Syncs per write (default, `io_uring`, `appendfsync always`): 5,000 `fdatasync` for 5,000 single-client SETs; 5,006 for 40,000
  SETs from 16 clients (group commit); with `everysec`: 3-4.
- `fieldttl_drift`: 0 of 200 hashes differ after AOF replay, backup restore and on a replica, on both builds.
- `hdigest_repro`: the digests of 6 hashes with field TTLs are identical before and after `SAVE` and restart on 1.3.0; 1.2.2
  changes 2 of 6 on the full build (1 on default).

## 4. Power loss (`harness/persistence/powerloss_rounds.sh`, D4s_v5 + P30, `sysrq-b`)

A client VM writes while the server runs on a separate machine; the server VM is reset with `echo b > /proc/sysrq-trigger`,
started again and compared with the client's list of acknowledged writes. 10 rounds per build.

| setting | 1.3.0 | 1.2.2 |
|---|---|---|
| `appendfsync always`, default and full, both I/O models | 0 of 110,612 acked (7 rounds) | 0 of 94,241 acked (7 rounds) |

Per-round logs: `power-loss/` in `results/raw.tar.gz`.

## 5. Replication (`harness/replication/`, D16s_v5, servers in network namespaces)

Both builds in alternation on one VM (`fo_run.sh`, `sen_run.sh`, `mixed.sh`, `eq.sh`), 16 writers, `kill -9` of the master at
t = 20 s, the replica promoted by the harness or Sentinel; recovery = time until writes are accepted on the new master.

| scenario | runs per build | WAIT-acked writes not found | master/replica differences | recovery |
|---|---|---|---|---|
| `kill -9`, plain SET | 9 | n/a | 0 | 1.09-1.10 s |
| `kill -9`, WAIT after every write | 3 | 0 | 0 | about 6.3 s |
| `kill -9`, `min-replicas-to-write 1` | 3 | n/a | 0 | about 6.5 s |
| Sentinel `kill -9` | 6 | n/a | 0 | 6.3-6.4 s |
| Sentinel, `replica-priority 0` | 2 | n/a | 0 | n/a |
| rolling upgrade 1.2.2 to 1.3.0 under load | 3 | 0 | 0 | 14.9-22.8 s |
| mixed versions (`mixed.sh`: 29 expectation lines per build) | 1 | n/a | 0 | n/a |

Per-run summaries are in `results/raw.tar.gz`.

- Mixed versions: 29 expectation lines per run, 16 match and 13 differ, identical to the 1.2.2-on-both-sides control;
  `mixed_fexp` (hash field TTLs across versions): 0 differences.
- Hash-field-TTL scenarios (`race` x3, `lag_stop` x3, `lag_netem` x3, `fullsync` x3, `chain`, `promote`, 1.2.2 controls): 0 keys
  differ, 0 field-TTL differences. In `chain` the sub-replica holds no data because KiviDB refuses to chain replicas.
- Pair reproduction (`HPEXPIRE`/`HGETEX` race, 3 x 300): the replica has the extension in every case.
- Equality (3 reps; streamed replica, full-synced replica, restarted replica; about 225,000 keys): 0 real differences, digest
  equal in 9 of 9.

## 6. Cluster 3 masters + 3 replicas (`harness/cluster/`, `harness/run3/`, D16s_v5)

`cl3_drive.sh`: 4 passes per build in alternation, each with `kill -9` of a master under 16 writers (f1), a manual `CLUSTER
FAILOVER` (f2) and 3 rounds of resharding 1,200 slots; the build is checked on every node.

| item | 1.3.0 | 1.2.2 |
|---|---|---|
| `kill -9`: replica promoted after | 5.64, 5.75, 5.75, 5.65 s | 5.54-5.75 s |
| `kill -9`: old master rejoined after | 0.8-1.01 s | 0.8-1.01 s |
| manual `CLUSTER FAILOVER`: promoted after | 0.01 s (4 of 4) | 0.01-0.11 s (4 of 4) |
| reshard of 1,200 slots (`redis-cli --cluster reshard`, all exit codes 0) | 27.19-28.92 s | 37.47-42.27 s |
| outdated values / incorrect values / `bigcheck` differences | 0 / 0 / 0 | 0 / 0 / 0 |

End state of every pass: `redis-cli --cluster check` OK, 216,375 keys, 0 `bigcheck` differences.

Import and failover (`p6b`, `p6c`, `drive35`, 2 rounds per build in alternation):

| check | 1.3.0 | 1.2.2 |
|---|---|---|
| first `IMPORT` with a failover 7 ms later | 1.34-1.47 s, 1 retry, replica promoted | 1.34-1.47 s, 1 retry, replica promoted |
| orphan check (`kill -9` after the import completes) | replica promoted, 8 of 8 | replica promoted |
| failover 0-0.3 s after the import starts | held until the import ends (import 1.35-1.84 s, 1 retry, promoted) | n/a |
| failover from 0.35 s on | import ends in 347-379 ms, failover refused | n/a |

## 7. Snapshot, AOF and full sync across versions (`harness/snapshot/`, D4s_v5)

Six scenarios (S1-S6), 13 comparisons: a file written by 1.2.2 read by 1.3.0 (default and full) and by 1.2.2 (control). 13 of 13
equal in all three; the only output that differs is the `vemb_text` class, as in the earlier round.

## Not run

- Cargo test suites: the artifacts are published builds, and the VM image's compiler differs from the release compiler.
- Container images and the `.deb`/`.rpm` packages: the checks ran on the release tarballs.
- AArch64 builds.

## Files

- `harness/` the drivers per area, `harness/run/install.sh` (installs the release tarballs), `harness/run/tcl_all.sh`,
  `harness/netns/` (the namespace layout), `harness/run3/` (the cluster driver).
- `results/raw.tar.gz` raw data of every area (logs, per-run `summary.json`, power-loss logs); `results/tables.md`; `results/summary.json`.
- `NOTES.md` how to re-run.

## Teardown

Every resource group of the run (one per VM role, tagged with a `purpose` tag) is deleted with `az group delete`
at the end; `az group exists` returns false for each.

The JSON summaries are packed with the raw data: `results/summary.json` is `summary/summary.json` in `results/raw.tar.gz`.
