# Operator end-to-end on AKS: KiviDB 1.3.0 on its new image base, kividb-operator master `5f6ab4f`

The operator end-to-end plan, run on the published 1.3.0 engine images (distroless Debian 13 base: no shell, health checks are exec-form `kividb` subcommands, the operator's probes are HTTP on the engine's health port). Both clusters start on the published 1.2.2 image and are upgraded to 1.3.0 under load. Then planned handovers, forced deletes, kills, a frozen master, drains, password changes, a bad config, reshards 3 -> 4 -> 3 (twice), backup and restore run against them, with an acknowledged-write loader on each cluster. The operator's data-dir hold (KividbConfig `dir` change) is checked on small clusters beside it and after it.

**Result: 0 acknowledged writes not found in 28 checked scenarios** (4,439,229 acknowledged writes read back at the last check: the `rep` loader 2,227,274 and the `shd` loader 2,211,955, each reading every key it was acknowledged since the start; 0 not found, 0 with a differing value). Every pod came back. Every upgrade, rollout and reshard finished. The engine logs of the two main clusters hold two warnings, both connection refusals while a peer pod was down.

## Headlines

| Metric | This run | Previous run (2026-12-09) |
|---|---|---|
| Acknowledged writes not found (28 scenarios) | 0 of 4,439,229 read back | 0 of 3,315,230 |
| Replicated switchover, writes held | 35-44 ms (one 82 ms in the C1 roll) | 50-77 ms |
| Sharded upgrade 1.2.2 -> 1.3.0, errors | 0 | 0 |
| Replicated upgrade 1.2.2 -> 1.3.0, errors | 0 | 0 |
| Reshard 3 -> 4 -> 3, errors (two cycles) | 0 | 0 |
| GUI promote of a shard replica under load | 202, 0 errors, 0 not found | not exercised |
| Data-dir hold checks, real cluster | 6 pass, 1 pass with one sub-check differing from the documentation, check 7 partly run | same |
| Bulk load, 2.5 M SETs of 1 KB with AOF on | 355.9k SET/s | 361.6k |

## What differs from the previous run

- Check 3 with CONFIG denied: a held pod made by 0.7.1 that was never recreated keeps the hold after `dir` is set back to the directory in use (message: "from where is not known"), as in the previous run; allowing `+config|get` ends it. New: a held 0.7.1-made pod that was deleted, killed or evicted first is known to the operator afterwards (it carries the `data-dir` init container), and setting `dir` back ends the hold at once.
- B2, forced delete of a shard master: 1,892 errors over 11 s (previous run 115 over 5 s). The container was running 1 s after the delete and the engine Ready 11 s after that.
- B2a, SIGSTOP of a shard master: ShardFailover 17 s after the STOP (previous run 11 s); 3,369 errors over 12 s (3,198 over 12 s).
- A4b (password removed): one SET errored with a cluster DNS lookup timeout in the loader pod (`lookup rep-master.e2e.svc: i/o timeout`), 4.4 s slowest SET; no other error. The previous run had none.
- A2b, A8, A6: error counts within 10% of the previous run (A2b 9,731 over 13 s, A8 7,282 over 9 s, A6 39,455 over 49 s with the promotion at 48 s).
- Backups are faster: shard backup 56.8 MB in 13.0 s (previous run 55.9 MB in 35.8 s); replicated restore Running after 51 s (45 s).
- The GUI promote under load ran (the chart is in the runner pod this time): 202, shard 1 master moved within 3 s, 0 errors.
- Standalone variants: the `-lua` and `-full` images start under the operator, replicate and run `EVAL`; the `-tls` image was not run (the harness has no certificate setup).

## What ran

| | |
|---|---|
| Cluster | AKS 1.36.6, 4 x Standard_D4s_v5, Azure CNI overlay, centralindia, free tier, StandardSSD disks; the same size as the previous run. One node labelled `e2e-infra` hosts the loaders, the `cli`/`curl` pods, the in-cluster S3 (gofakes3) and the runner pod. |
| Engine | 1.3.0, the published default image `sha256:166afb1ab9a30736f83b0e92dc41a066558136a062f48a264c54ff6a556c8beb` (version string and commit in `ENGINE.txt` in the raw archive). Starting image: the published 1.2.2 (`sha256:8853c7b1e73e604502fd584533440cb1205ae311fe805d520543b4e85a4b71e9`). Variants `-lua` and `-full` ran as standalone clusters. |
| Operator | kividb-operator master `5f6ab4f`, the same commit as the previous run (the data-dir hold is not in 0.7.1, and 0.7.1 has no released successor): manager, agent and GUI built with `az acr build`, chart from the same commit. For checks 3 and 8 the released 0.7.1 images (`ghcr.io/kividbio/kividb-operator`, `-agent`, `-gui`, tag `0.7.1`) ran first. |
| Clusters | `rep`: 1 master + 2 replicas, password, 5 Gi. `shd`: 3 shards x (1 master + 1 replica), password, 20 Gi. AOF on (operator default, `appendfsync everysec`). |
| Load | `harness/loader` (go-redis v9), 800 SET/s on each cluster, 4 workers, open loop, 5 s deadline per SET. Every acknowledgement is recorded; `/verify` reads every acknowledged key back. |
| Driver | the harness in `harness/`, run from an in-cluster runner pod (ServiceAccount bound to cluster-admin inside the cluster). The replicated track (`run-c3-rep.sh`) and the sharded track (`run-c3-shd.sh`) ran side by side with data-dir checks 1, 2, 4, 5, 6, 12:32-12:57 UTC; then `run-c3-seq.sh` (drain, bulk load, reshards, GUI, backups, second reshard cycle), 12:57-13:20 UTC; then the GUI check again with the chart available, the final read-back of both loaders, and data-dir checks 3 and 8 (`dh071c.sh`), 13:20-14:00 UTC. 2026-12-11. |

## Image-dependent items

| Item | Result |
|---|---|
| Engine probes (`/livez`, `/readyz` over HTTP on the health port) on the new image base | pass: every pod of every cluster became Ready after every step |
| Agent sidecar (operator-agent image) next to the shell-less engine | pass: switchovers, step-downs, backups, `CONFIG GET dir` asks and password reloads all went through the agent |
| Upgrade from the 1.2.2 image (has a shell) to the 1.3.0 image under load | pass: A1 and U2, 0 errors, 0 not found |
| Backup and restore from the new image | pass: A5 and B6 below. The restore pod runs the engine image with `args` only (no shell), data fetched by a `curl` init container |
| `kubectl exec` into the engine container | fails as intended (no shell); the harness never execs into it: it asks from the `cli` pod |
| `-lua` and `-full` images | pass as standalone clusters (see above) |

## Results: scenarios with the acknowledged-write loader

"Errors" are SETs that failed or timed out without an acknowledgement. The loader only checks keys it was acknowledged for. "Slowest SET" is the slowest SET the loader recorded (it keeps up to 400 slow entries). The table is also in `results/tables.md` and `results/summary.json`.

| # | Scenario | Not found | Errors | Slowest SET | Handover / notes |
|---|---|---:|---:|---:|---|
| A1 | `rep` upgrade 1.2.2 -> 1.3.0 under load | 0 | 0 | 711 ms | switchover rep-2 -> rep-0, writes held 40 ms |
| U2 | `shd` upgrade 1.2.2 -> 1.3.0 under load | 0 | 0 | 267 ms | replicas first, then one CLUSTER FAILOVER per shard |
| A2a | graceful delete of the replicated master | 0 | 0 | 1,737 ms | switchover in preStop, writes held 39 ms |
| B-del | graceful delete of a shard master | 0 | 0 | 287 ms | CLUSTER FAILOVER in preStop |
| A3 | `KividbDbOps` restart x3 (replicated) | 0 | 0 / 0 / 0 | 1,476 / 1,299 / 509 ms | step-down each, writes held 38 / 36 / 35 ms |
| A4a | password change, loader on the new password at once | 0 | 0 | 824 ms | PasswordChanged; writes held 42 ms |
| A4b | password removed | 0 | 1 | 4,369 ms | PasswordChanged; 44 ms; the one error is a DNS lookup timeout inside the loader pod |
| A4c | password set again | 0 | 0 | 394 ms | PasswordChanged; 41 ms |
| C1 | KividbConfig with an unknown directive, then fixed | 0 | 0 | 1,319 ms | one replica rolled and failed to start; master and other replica untouched; after the fix the roll finished (writes held 82 ms) and `maxmemory-policy allkeys-lru` was on all pods |
| A2b | forced delete (`--grace-period=0 --force`) of the replicated master | 0 | 9,731 (13 s) | 5,002 ms | the operator waited 15 s for the master to come back on its volume (event FailoverWait); it came back after 12 s and was compared with its replicas; no promotion |
| A8 | in-place SIGKILL of the replicated master's engine | 0 | 7,282 (9 s) | 5,130 ms | container restarted in place, back as master from its AOF |
| A6 | SIGSTOP of the replicated master's engine | 0 | 39,455 (49 s) | 6,272 ms | operator promoted rep-0 48 s after the STOP (Warning Failover "master rep-2 is unavailable; promoted rep-0"); the stopped container was restarted by liveness and rejoined as a replica |
| A2 | drain of the node of the replicated master (and of `shd` pods on it) | 0 / 0 | 0 / 0 | 1,936 ms (rep) / 168 ms (shd) | switchover writes held 38 ms + CLUSTER FAILOVER |
| B2 | forced delete of a shard master | 0 | 1,892 (11 s) | 9,471 ms | came back with its AOF data, same node ID; the engine was Ready 11 s after its container started |
| B2k | in-place SIGKILL of a shard master | 0 | 0 | 1,173 ms | container restarted in place |
| B2a | SIGSTOP of a shard master | 0 | 3,369 (12 s) | 7,986 ms | Warning ShardFailover 17 s after the STOP; the stopped container was restarted by liveness and rejoined as a replica |
| B3 | rolling restart by spec change (`podAnnotations`) | 0 | 0 | 254 ms | 6/6 pods replaced, one CLUSTER FAILOVER per shard |
| B4 | `KividbDbOps` restart (sharded) | 0 | 0 | 313 ms | |
| B-pw | sharded password change | 0 | 0 | 254 ms | PasswordChanged |
| B5 | bulk load (2.5 M SETs of 1 KB, 355.9k SET/s with AOF on) then reshard 3 -> 4 -> 3 under load | 0 | 0 | 302 ms / 210 ms | 3->4: RebalanceCompleted 60 s after the change, 8 pods; 4->3: 30 s, 6 pods; the removed nodes stayed in every node's CLUSTER NODES as failed for about 2 min, then the operator logged "a node that is none of the pods is still known; forgetting it" (13:04:57) |
| B7 | `spec.cluster.replicaValidityFactor` 10 -> 0 (full rolling restart) | 0 | 0 | 386 ms | 3.6 min with ~4.2 M keys; value 0 on all 6 nodes |
| B5b | second reshard cycle 3 -> 4 -> 3 (~4.7 M keys) | 0 | 0 | 328 ms / 258 ms | same; the first step waited on a completed backup Job pod that the reshard script counts, see NOTES.md |
| B8 | GUI promote of a shard replica under load | 0 | 0 | 220 ms | GUI session 303, promote 202, shard 1 master moved to the replica within 3 s |

Totals: `rep` loader, 2,227,274 acknowledged keys read back, 0 not found, 0 differing. `shd` loader, 2,211,955 read back, 0 not found, 0 differing. The checks are cumulative: each verify reads every key acknowledged since the start.

### Backup and restore

| # | Scenario | Result |
|---|---|---|
| A5 | replicated backup + restore (`bootstrapFromSnapshot`) | backup 11.6 MB in 4.1 s; `rep-restored` Running in 51 s; 1,730,898 keys on the source and on the restored pod; sorted key lists identical; 300 sampled values equal |
| B6 | per-shard backup of `shd` (one run, 3 shards) + manual restore of shard 2's archive with `--aof` | 56.8 MB in 13.0 s; shard 2's archive loaded 1,485,843 keys (= the live master's 1,485,843); 300 sampled values equal |


## Data-dir hold: the eight real-cluster checks

KividbConfig `dir` change, operator master `5f6ab4f`, engine 1.3.0, 1 Gi volumes, small clusters `dh1`-`dh8` in the same AKS cluster (checks 1, 2, 4, 5, 6 ran beside the main tracks; their disturbances act on one pod each). A "disturbance" is an eviction through the Eviction API, `kubectl delete pod`, a `KividbDbOps` restart, or SIGKILL of the engine by host PID. Every step checks `CONFIG GET dir`, DBSIZE, 6 sampled values and that the RolloutProgressing condition is still `False/WouldLoseData`. Lines are in `evidence/dirhold/chk.log` and `evidence/dh071/chk.log` in the raw archive. All eight ran, check 7 only in part (the Secret delay was not induced).

| # | Check | Result | Numbers |
|---|---|---|---|
| 1 | `replicas: 0`, `dir: sub`, 5,000 keys; `dir` removed; evict, delete, DbOps restart, in-place kill | pass | 19/19 steps: pod back in `/data/sub` with 5,000 keys each time, hold stayed |
| 2 | `dir` added to a cluster without one (5,000 keys); same four disturbances | pass | 18/18: pod stays in `/data`, 5,000 keys, hold stays. The variant with a leftover `/data/sub` was not run |
| 3 | 0.7.1-made pods in a hand-made `/data/sub` (replicated; replicated with CONFIG denied; sharded 2 x (1+1)), the operator under test takes over | pass, one sub-check differs from the documentation | held with the engine asked: the message names `/data/sub`. Delete, kill and eviction of the held 0.7.1-made pod, CONFIG allowed and denied: 24/24, 5,000 keys. `dir` set back: replicated pod rolled onto the `data-dir` init container, 5,000 keys; sharded: 4 pods with the init container, cluster_state ok, 6,000 keys, no new node (the fifth entry in CLUSTER NODES is the old node ID the 0.7.1 roll left, failed, before the operator under test took over), one CLUSTER FAILOVER per shard, 82 s. With CONFIG denied to `default`, a 0.7.1-made pod not recreated (`dh3c`): the message says "could not ask ... CONFIG GET dir is denied to the agent's user"; setting `dir` back to the directory in use did **not** end the hold (still `WouldLoseData`, "from where is not known"; the documentation says it does); allowing `+config|get` ended it within 100 s and the pod rolled with 5,000 keys. A denied-CONFIG pod that had been deleted, killed and evicted first (`dh3b`) ended the hold at once when `dir` was set back. |
| 4 | replicas 0, `dir` removed (held); `spec.replicas: 1` | pass | 8/8: replica made in `/data/sub`, hold ended when it was in sync, switchover, both pods in `/data`, 5,000 keys each, 6 sampled values equal |
| 5 | 3 shards x (1+1), `dir` removed: held; eviction of each shard's master, delete of each shard's replica | pass | 18/18: 6 nodes in CLUSTER NODES after every step (no new node), `/data/sub`, cluster_state ok, 6,000 keys on the masters, hold stayed |
| 6 | held cluster: `kubectl delete sts --cascade=orphan`; `kubectl scale sts --replicas=0` | pass | 10/10: StatefulSet not recreated for 45 s, pod kept running in `/data/sub` with 5,000 keys; `dir` set back, StatefulSet recreated, pod adopted, 5,000 keys; held again; scale to 0: replicas restored to 1 within 60 s, pod back in `/data/sub`, 5,000 keys |
| 7 | kubelet delay updating the mounted Secret, restart right after the hold releases | not run (delay not induced) | what ran: after the hold released in check 4, in-place kill of the master's engine: `/data`, 5,000 keys (2/2) |
| 8 | failover with every agent stopped while a hold asks the engines (0.7.1-made 3 x (1+1) cluster, held) | pass | SIGSTOP of a shard master: the replica holds the master role after 6.6 s with agents answering, 6.4 s with all 6 agents stopped (agents continued right after) |

Also on held clusters: the node drain during A2 evicted `dh1-0` (replicas 0) and `dh5` pods: all came back in `/data/sub`; `dh1` 5,000 keys, `dh5` 6 nodes, cluster_state ok, shard sizes 2028 + 1968 + 2004 = 6,000 keys, hold stayed (`evidence/dirhold/postdrain.txt`).

Six lines in `evidence/dh071/chk.log` read FAIL; one is the check 3 difference, the others come from the check strings: `dh3s nodes before` and `dh3s set back: nodes` expect 4 and read 5 (the failed old node ID described under check 3, the same before and after); `dh8 nodes before` was read while the cluster was still rolling (6 nodes and 6,000 keys minutes later); `dh3 set back: hold ended` and `dh3b set back` compare against an empty condition, which is the condition cleared, i.e. the hold ended; `dh3c fresh 0.7.1 pod, CONFIG denied, set back` is the check 3 difference above.

## Files

- `harness/`: the harness of the previous run with this run's changes: `env.sh` (images, operator commit), `dh071c.sh` (checks 3 and 8 end to end: `clean`, `old`, `make`, `new`, `holdstep`, `dist`, `back3`, `deny`, `c3c`, `check8`; the operator swap uses the released 0.7.1 images), `run-c3-rep.sh`, `run-c3-shd.sh`, `run-c3-seq.sh`, `dirhold.sh`, `dh071.sh`, `dh071b.sh`, `build.sh`, `runner*.sh`. Registry names are replaced with `<acr>`.
- `results/raw.tar.gz`: the runner's work dir (`marks.log`, `events.log`, `operator.log`, `operator-final.log`, `pods-watch.log`, `pingall-shd.log`, track logs, `dh071-*.log`, `res/<scenario>-{stats,verify,timeline}.json`, `evidence/`), engine logs of the pods that were up at the end of each phase (`enginelogs/`, `enginelogs-dh/`), `summary.json`, `ENGINE.txt`. Unpack with `tar -xzf results/raw.tar.gz`.
- `results/summary.json`, `results/tables.md`: the tables above.
