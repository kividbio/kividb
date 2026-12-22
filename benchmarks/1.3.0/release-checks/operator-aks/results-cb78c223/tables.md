# Operator on AKS with 1.3.0, commit `cb78c223`: tables

Run on 2026-12-15 on AKS 1.36.6 (4 x `Standard_D4s_v5`, centralindia, Ubuntu 24.04.5, kernel 6.8.0-1074-azure, containerd 2.3.7). Two passes of the same scenario list, one after the other on fresh clusters: first with the released operator 0.7.1 (11:57-13:07 UTC), then with operator master `5f6ab4f` (13:10-14:16 UTC). Both clusters of each pass (`rep`: 1 master + 2 replicas; `shd`: 3 shards x (1 master + 1 replica)) start on the published 1.2.2 image and are upgraded to the published 1.3.0 image (`ghcr.io/kividbio/kividb@sha256:97c1fb2faca25f23ba2b3b40004dce66141411c13f7fe8acf8d33d1084f7624c`, as running in the data-dir clusters; `v1.3.0`, `v1.3.0-lua`, `v1.3.0-tls`, `v1.3.0-full` tags) under an 800 SET/s acknowledged-write loader on each cluster. The loader checks only keys it was acknowledged for; `/verify` reads every acknowledged key back.

"Errors" are SETs that failed or timed out without an acknowledgement. "Not found" is acknowledged keys the read-back did not find; "different value" is keys read back with a value other than the acknowledged one.

## Scenarios with the acknowledged-write loader

The recorded column is the recorded run of this folder (operator master `5f6ab4f`, engine `d013eed5`). Both columns of this run read back every acknowledged key since the start of the pass: 0 not found and 0 with a different value in every row.

| Scenario | Recorded run: errors | 0.7.1: errors | 0.7.1: not found / different value | master: errors | master: not found / different value |
|---|---|---|---|---|---|
| A1 rep upgrade 1.2.2 -> 1.3.0 under load | 0 | 0 | 0/0 | 0 | 0/0 |
| U2 shd upgrade 1.2.2 -> 1.3.0 under load | 0 | 103 | 0/0 | 0 | 0/0 |
| A2a graceful delete of the replicated master | 0 | 35 | 0/0 | 0 | 0/0 |
| B-del graceful delete of a shard master | 0 | 0 | 0/0 | 0 | 0/0 |
| A3 DbOps restart x3 (replicated) | 0 / 0 / 0 | 0 / 0 / 0 | 0/0 | 0 / 0 / 0 | 0/0 |
| A4a password change | 0 | 0 | 0/0 | 0 | 0/0 |
| A4b password removed | 1 | 0 | 0/0 | 0 | 0/0 |
| A4c password set again | 0 | 0 | 0/0 | 0 | 0/0 |
| C1 KividbConfig with unknown directive, then fixed | 0 | 0 | 0/0 | 0 | 0/0 |
| A2b forced delete of the replicated master | 9,731 (13 s) | 8,080 | 0/0 | 0 | 0/0 |
| A8 in-place SIGKILL of the replicated master | 7,282 (9 s) | 4,968 | 0/0 | 5,618 | 0/0 |
| A6 SIGSTOP of the replicated master | 39,455 (49 s) | 44,131 | 0/0 | 36,928 | 0/0 |
| A2 drain of the master's node (rep loader / shd loader) | 0 / 0 | 0 / 0 | 0/0 | 0 / 0 | 0/0 |
| B2 forced delete of a shard master | 1,892 (11 s) | 3,404 | 0/0 | 53 | 0/0 |
| B2k in-place SIGKILL of a shard master | 0 | 1,399 | 0/0 | 0 | 0/0 |
| B2a SIGSTOP of a shard master | 3,369 (12 s) | 2,819 | 0/0 | 3,142 | 0/0 |
| B3 rolling restart by spec change (sharded) | 0 | 0 | 0/0 | 0 | 0/0 |
| B4 DbOps restart (sharded) | 0 | 0 | 0/0 | 0 | 0/0 |
| B-pw sharded password change | 0 | 0 | 0/0 | 0 | 0/0 |
| B5 reshard 3 -> 4, then 4 -> 3 (after 2.5 M-key bulk load) | 0 / 0 | 0 / 0 | 0/0 | 0 / 0 | 0/0 |
| B7 replicaValidityFactor 10 -> 0 (full roll) | 0 | 0 | 0/0 | 0 | 0/0 |
| B5b second reshard cycle 3 -> 4 -> 3 | 0 / 0 | 0 / 0 | 0/0 | 0 / 0 | 0/0 |
| B8 GUI promote of a shard replica under load | 0 | 0 | 0/0 | 0 | 0/0 |
| A6r SIGSTOP of a replica (replicated; not in the recorded run) | not run | 0 | 0/0 | 0 | 0/0 |
| A6c SIGSTOP 45 s then CONT of a replica (not in the recorded run) | not run | 0 | 0/0 | 0 | 0/0 |
| B2r SIGSTOP of a shard replica (not in the recorded run) | not run | 0 | 0/0 | 0 | 0/0 |
| OP-upgrade operator 0.7.1 -> master, clusters running (rep / shd) | not run | 0 / 0 | 0/0 | - | - |

Rows where 1.3.0 under operator master has more errors than under 0.7.1: A8 (5,618 against 4,968) and B2a (3,142 against 2,819). Rows where 0.7.1 has errors and master has none: U2 (103), A2a (35), A2b (8,080), B2k (1,399); B2 has 3,404 under 0.7.1 and 53 under master. Master against the recorded run: A8 5,618 (recorded 7,282), A6 36,928 (39,455), B2a 3,142 (3,369), A2b 0 (9,731), B2 53 (1,892).

## Final read-back

| pass | check | acknowledged keys read back | not found | different value |
|---|---|---:|---:|---:|
| operator master | `FINAL-rep` | 2,628,393 | 0 | 0 |
| operator master | `FINAL-shd` | 2,915,193 | 0 | 0 |
| operator 0.7.1 (after the operator upgrade) | `OP-upgrade` (`rep`) | 3,066,671 | 0 | 0 |
| operator 0.7.1 (after the operator upgrade) | `OP-upgrade-shd` | 3,149,249 | 0 | 0 |

## Switchover hold and operator upgrade

- Writes held during a replicated switchover (the `Switchover` events, "writes were held on <pod> for N ms"): 33-60 ms over 58 events in the 0.7.1 pass (34-60 ms over the 52 before the operator upgrade) and 33-61 ms over 90 events in the master pass.
- Operator upgrade 0.7.1 to master with both clusters running (12:55:04-13:06:52 UTC; CRDs applied, then `helm upgrade`): 13 pods, 13 recreated, 0 restarted in place; every pod was recreated between 12:55:52 and 12:58:49. Both loaders: 0 errors (`rep` slowest SET 1,371 ms, `shd` 379 ms), writes held 33-40 ms in the six switchovers of the window; read-back 3,066,671 and 3,149,249 keys, 0 not found.

## Reshard, bulk load and replica freeze

| step | 0.7.1 | operator master |
|---|---|---|
| bulk load, 2.5 M SETs of 1 KB with AOF on | 7 s | 6 s |
| B5 reshard 3 -> 4 shards, `RebalanceCompleted` after | 60 s | 175 s |
| B5 reshard 4 -> 3 | 35 s | 35 s |
| B5b reshard 3 -> 4 | 70 s | 70 s |
| B5b reshard 4 -> 3 | 35 s | 35 s |
| A6r SIGSTOP of a replica: container restarted after, Ready after | 151 s, 171 s | 151 s, 156 s |
| A6c SIGSTOP 45 s then SIGCONT of a replica: restarts, link | 0, up | 0, up |
| B2r SIGSTOP of a shard replica: container restarted after, Ready after | 149 s, 164 s | 153 s, 183 s |

All reshards: 0 loader errors and 0 not found. The first reshard of the master pass takes 175 s against 60 s in the 0.7.1 pass and 60 s in the recorded run.

## Backup and restore

| step | 0.7.1 pass | master pass |
|---|---|---|
| `rep` backup (A5) | 11.0 MB (10,964,803 B) in 4.6 s | 13.2 MB (13,209,411 B) in 5.3 s |
| `rep-restored` Running after | 56 s | 305 s |
| keys: source / restored pods | 1,638,359 / 1,638,359 on both restored pods | 1,963,377 / 1,963,377 on the first restored pod; the second pod read 0 keys when counted |
| sorted key lists, 300 sampled values | identical, 0 mismatches | identical (source and first restored pod), 0 mismatches |
| `shd` backup (B6, 3 shards) | 55.9 MB (55,914,263 B) in 12.0 s | 60.5 MB (60,544,009 B) in 12.1 s |
| shard 2 archive restored with `--aof` | 1,423,463 keys (live master 1,423,463), 300 values equal | 1,538,597 keys (live master 1,538,597), 300 values equal |

The 305 s of the master pass is restore timing with the nodes' volume slots full: the restored cluster waited for a free slot. The restored cluster is compared on its first pod.

## Image variants (standalone clusters, 1 master + 1 replica)

| variant | 0.7.1 pass | master pass |
|---|---|---|
| default, `-lua`, `-full` (version line, roles, SET on master and GET on replica, link, `EVAL` as the build allows, `KividbDbOps` restart, key after restart) | 10 + 12 + 12 checks pass | 10 + 12 + 12 checks pass |
| `-tls` (CA-verified ping, plain client refused on the TLS port, client without the CA refused, TLS SET and replica read, restart with 0 of the acknowledged TLS writes not found, mTLS with and without a client certificate) | 16 of 16 on the run that counts (the first two runs, 8 of 13 and 14 of 16, had a mistake in the test certificate of the harness) | 16 of 16 |
| sharded `-tls` cluster (4 nodes, `cluster_state` ok, 20 TLS SETs accepted by the owning master, restart, keys after) | 7 of 7 on the run that counts (first run 3 of 7, same mistake in the certificate) | 7 of 7 |
| total | 57 pass | 57 pass |

The default image answers `EVAL` with the message that this build has no Lua, as designed; the `-lua` and `-full` images run it and replicate the result.

## Data-dir hold: the real-cluster checks (operator master, engine 1.3.0, small clusters `dh1`-`dh8`)

| # | check | result |
|---|---|---|
| 1 | `replicas: 0`, `dir: sub`, 5,000 keys; `dir` removed; evict, delete, `KividbDbOps` restart, in-place kill | 19/19 on the re-run (the first run settled 3 s after each disturbance: 4 of its 19 checks did not pass; discarded) |
| 2 | `dir` added to a cluster without one (5,000 keys); the same four disturbances | 18/18 on the re-run (first run, same 3 s settle: 2 of its 18 checks did not pass; discarded) |
| 3 | pods made by 0.7.1 in a hand-made `/data/sub`: replicated (`dh3`), sharded 2 x (1+1) (`dh3s`), replicated with a pod not recreated and `CONFIG` denied (`dh3c`) | `dh3`, `dh3s` and `dh3c` behave as in the recorded run (see the recorded table) |
| 4 | `replicas: 0`, `dir` removed (held), then `spec.replicas: 1` | 8/8 |
| 5 | 3 shards x (1+1), `dir` removed (held); eviction of each shard master, delete of each shard replica | 18/18 |
| 6 | held cluster: `kubectl delete sts --cascade=orphan`, `kubectl scale sts --replicas=0` | 10/10 |
| 7 | restart right after the hold releases (the kubelet Secret delay was not induced) | in-place kill only: 2/2 |
| 8 | failover with every agent stopped while a hold asks the engines (0.7.1-made 3 x (1+1) cluster, held) | SIGSTOP of a shard master: replica holds the master role after 6.6 s with the agents answering and 6.6 s with all 6 agents stopped |

## Discarded or repeated runs

- Data-dir checks 1 and 2: first run with a 3 s settle after each disturbance; re-run with a longer settle, 19/19 and 18/18. Both are in the archive (`evidence/dirhold`, `evidence/dirhold-rerun`).
- First TLS run of the 0.7.1 pass: a mistake in the test certificate of the harness, fixed and run again (`vtls3`, `vtlssh2`); the first runs (`vtls`, `vtls2`, `vtlssh`) stay in `evidence/variants/var.log`.
- Restore timing with the volume slots full (master pass), see Backup and restore.

## Not run

- Upgrade of the operator from 1.2.1; check 2 with a leftover `/data/sub` folder; check 7 with a delay of the Secret mount.
