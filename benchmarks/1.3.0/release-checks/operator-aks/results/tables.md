| Scenario | Acked | Not found | Differing | Errors | Error window (UTC) | Slowest SET recorded (ms) | Handover / hold | Result | Previous run errors | Previous run slowest (ms) |
|---|--:|--:|--:|--:|---|--:|---|---|--:|--:|
| A1 | 160,143 | 0 | 0 | 0 | - | 711 | 40 ms | pass | 0 | 519 |
| U2 | 186,319 | 0 | 0 | 0 | - | 267 | CLUSTER FAILOVER per shard | pass | 0 | 217 |
| A2a | 202,207 | 0 | 0 | 0 | - | 1737 | 39 ms | pass | 0 | 1736 |
| B-del | 233,775 | 0 | 0 | 0 | - | 287 | CLUSTER FAILOVER | pass | 0 | 172 |
| A3-1 | 291,551 | 0 | 0 | 0 | - | 1476 | 38 ms | pass | 0 | 888 |
| A3-2 | 376,719 | 0 | 0 | 0 | - | 1299 | 36 ms | pass | 0 | 1318 |
| A3-3 | 473,999 | 0 | 0 | 0 | - | 509 | 35 ms | pass | 0 | 386 |
| A4a | 552,359 | 0 | 0 | 0 | - | 824 | 42 ms | pass | 0 | 1064 |
| A4b | 626,230 | 0 | 0 | 1 | 12:43:43-12:43:43:1 | 4369 | 44 ms | pass | 0 | 485 |
| A4c | 708,654 | 0 | 0 | 0 | - | 394 | 41 ms | pass | 0 | 444 |
| C1 | 880,214 | 0 | 0 | 0 | - | 1319 | - | pass | 0 | 430 |
| A2b | 904,051 | 0 | 0 | 9,731 | 12:50:44-12:50:57:9731 | 5002 | none (no promotion) | pass | 8910 | 5001 |
| A8 | 930,793 | 0 | 0 | 7,282 | 12:51:47-12:51:56:7282 | 5130 | none | pass | 7714 | 728 |
| A6 | 1,058,602 | 0 | 0 | 39,455 | 12:52:55-12:53:44:39455 | 6272 | none (promotion at 48 s) | pass | 40126 | 8001 |
| A2 rep | 1,199,266 | 0 | 0 | 0 | - | 1936 | 38 ms | pass | 0 | 2112 |
| A2 shd | 1,301,931 | 0 | 0 | 0 | - | 168 | CLUSTER FAILOVER | pass | 0 | 785 |
| B2 | 266,507 | 0 | 0 | 1,892 | 12:35:52-12:36:03:1892 | 9471 | - | pass | 115 | 5001 |
| B2k | 301,579 | 0 | 0 | 0 | - | 1173 | - | pass | 0 | 2056 |
| B2a | 466,483 | 0 | 0 | 3,369 | 12:37:37-12:37:49:3369 | 7986 | ShardFailover at 12 s | pass | 3198 | 8000 |
| B3 | 595,043 | 0 | 0 | 0 | - | 254 | CLUSTER FAILOVER per shard | pass | 0 | 0 |
| B4 | 717,467 | 0 | 0 | 0 | - | 313 | - | pass | 0 | 0 |
| B-pw | 846,115 | 0 | 0 | 0 | - | 254 | - | pass | 0 | 314 |
| B5 up | 1,407,571 | 0 | 0 | 0 | - | 302 | - | pass | 0 | 1534 |
| B5 down | 1,461,963 | 0 | 0 | 0 | - | 210 | - | pass | 0 | 184 |
| B7 | 1,664,907 | 0 | 0 | 0 | - | 386 | - | pass | 0 | 329 |
| B8 | 2,166,035 | 0 | 0 | 0 | - | 220 | promote from the GUI (202), CLUSTER FAILOVER | pass | 0 | 0 |
| B5b up | 2,035,435 | 0 | 0 | 0 | - | 328 | - | pass | 0 | 430 |
| B5b down | 2,089,595 | 0 | 0 | 0 | - | 258 | - | pass | 0 | 304 |

Errors are SETs without an acknowledgement. Error window is start-end:count (UTC, 2026-12-11). Slowest SET is the slowest recorded by the loader (it keeps up to 400 slow entries). Previous run columns are the 2026-12-09 run of the same harness.

## Data-dir hold checks

| Check | Result | Detail |
|---|---|---|
| 1 | pass | 19/19 steps: pod back in /data/sub with 5,000 keys after evict, delete, DbOps restart, in-place kill; hold stayed |
| 2 | pass (leftover-directory variant not run) | 18/18: pod stays in /data, 5,000 keys, hold stays |
| 3 | pass; one sub-check differs from the documentation | released 0.7.1 made pods in a hand-made /data/sub (replicated, CONFIG denied, sharded 2 x (1+1)); the operator under test holds with the engine asked and names /data/sub; delete, kill, evict of held pods 24/24 (5,000 keys); dir set back rolls onto the data-dir init container (replicated 5,000 keys; sharded 4 pods, cluster_state ok, 6,000 keys, no new node, one CLUSTER FAILOVER per shard). A fresh 0.7.1-made pod with CONFIG denied to default: dir set back does not end the hold ('from where is not known'); allowing +config|get ends it. A held pod that was recreated first is known afterwards: set back ended the hold at once |
| 4 | pass | 8/8: replica made in /data/sub, hold ended when in sync, switchover, both pods in /data with 5,000 keys |
| 5 | pass | 18/18: 6 nodes after every step, /data/sub, cluster_state ok, 6,000 keys, hold stayed |
| 6 | pass | 10/10: StatefulSet not recreated while held, pod kept running in /data/sub; scale to 0 restored; 5,000 keys |
| 7 | not run (kubelet Secret delay not induced) | 2/2 of what ran: in-place kill of the master right after the hold released: /data, 5,000 keys |
| 8 | pass | 3 x (1+1) held cluster made by 0.7.1: SIGSTOP of a shard master, replica master after 6.6 s with agents answering, 6.4 s with all 6 agents stopped |
