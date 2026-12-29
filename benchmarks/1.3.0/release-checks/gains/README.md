# 1.3.0 gains, run again on the release binaries

Four benchmark folders of `benchmarks/1.3.0/` record a gain together with the script that measures it:
`migration-write-pause`, `zset-memory`, `list-large-values` and `knn-after-removal`. This run starts each
folder's `run.sh` on the 1.3.0 release binaries (commit `cb78c223`, x86_64 default build) next to the 1.2.2
release tarball, in one session, and compares the result with the numbers recorded in the folder.
`Standard_D8s_v5` (8 vCPU, Intel Xeon Platinum 8370C), Ubuntu 24.04, 2026-12-15. The binary smoke of the
same build is at the end. Raw output of everything here: [results/raw.tar.gz](results/raw.tar.gz).

Every recorded gain reads the same on the release binaries.

## Slot migration: how long client writes are held

`migration-write-pause/run.sh`, two nodes on the VM, about 1 GB in one slot, 3 runs per data type.
`capture_pause_ms` is the longest single hold of client writes during the migration.

| data in the slot | 1.2.2 | 1.3.0 | recorded for 1.3.0 | slowest SET on 1.3.0 (ms) | source RSS peak, 1.2.2 / 1.3.0 (MB) |
|---|---:|---:|---:|---:|---:|
| hashes | 67-69 | 4 | 4 | 6.8-7.3 | 2,220 / 1,112 |
| sets | 26 | 4 | 4 | 6.2-7.4 | 2,136 / 1,110 |
| sorted sets | 53-57 | 4 | 4 | 6.0-6.4 | 2,211 / 1,125 |
| packed lists | 48-51 | 4 | 4 | 6.2-7.3 | 2,152 / 1,129 |
| plain lists, 2 KB elements | 29-30 | 4 | 4 | 5.7-6.7 | 2,130 / 1,074 |
| strings, 524,288 keys | 586-600 | 105-109 | 115-119 | 105.6-109.5 | 3,317 / 1,156 |

The migration itself takes 7.0 to 8.5 s on 1.3.0 for the collection types (6.8 to 7.3 s on 1.2.2) and
10.1 to 10.4 s for strings (10.6 to 10.8 s on 1.2.2). The consistency check (writes during the migration, then both nodes compared key by
key) passes on 5 of 5 seeds with 0 differences; the recorded run uses 20 seeds. The many-writers run of the
folder (`storm` mode) is not part of this run.

## Sorted sets: memory

`zset-memory/run.sh`, `used_memory` per key in bytes.

| shape (members x member size) | 1.2.2 | 1.3.0 | recorded for 1.3.0 |
|---|---:|---:|---:|
| 1 x 100 B | 688 | 484 | 484 |
| 10 x 16 B | 1,188 | 316 | 316 |
| 10 x 64 B | 1,668 | 796 | 796 |
| 10 x 100 B | 2,068 | 1,957 | 1,957 |
| 10 x 2,048 B | 21,508 | 21,957 | 21,957 |
| 32 x 100 B | 7,124 | 5,285 | 5,285 |
| 33 x 100 B | 7,524 | 5,405 | 5,406 |
| 100 x 100 B | 20,439 | 17,198 | 17,197 |
| 1,000 x 16 B | 132,456 | 72,682 | 72,682 |

RSS at 10 x 100 B is 193.6 MiB (recorded 193.7). `MEMORY USAGE` of the one sampled key reads 2,099 at
10 x 100 B and 5,507 at 33 x 100 B, where the folder records 1,939 and 5,347; the other shapes read the
recorded value. It is the estimate for a single key; the per-key average over all keys is the table above.

Throughput, one round of 8 s per row (the folder records three), 1.3.0 as a multiple of 1.2.2:
ZRANGE, ZSCORE, ZRANK and ZINCRBY read 1.00x to 1.27x at both member sizes and both pipeline depths, ZADD
without pipelining 1.04x (100 B) and 0.99x (2 KB), ZADD at pipeline 16 0.83x (100 B) and 0.945x (2 KB);
the folder records 0.867x and 0.952x for those two rows on this VM size.

## Lists with large values

`list-large-values/run.sh`, one round per row (the folder records three), 1.3.0 against 1.2.2.

| row | 1.2.2 | 1.3.0 | difference | recorded |
|---|---:|---:|---:|---:|
| LPUSH 2 KB, pipeline 16 | 711k | 1,017k | +43 % | +36.6 % |
| RPUSH 2 KB, pipeline 16 | 722k | 968k | +34 % | |
| LPOP 2 KB, pipeline 16 | 756k | 990k | +31 % | |
| LPUSH 2 KB, pipeline 16, after SADD and FLUSHALL | 920k | 1,005k | +9 % | +12.7 % |
| RPUSH 100 B, pipeline 16 | 1,647k | 1,536k | -6.8 % | -15.8 % and -5.9 % (two runs) |
| LRANGE 2 KB, pipeline 16 | 21k | 18k | -15 % | -20.7 % and -9 % (two runs) |

The other 17 rows read between -1.2 % and +18.8 %. `used_memory` per list of 10 elements: 1,139 B at 100 B
(1.2.2: 1,475) and 20,755 B at 2 KB (1.2.2: 20,915), the recorded values.

## KNN after documents leave the index

`knn-after-removal/run.sh`, 100,000 vectors of 32 dimensions, 1.3.0 only: `run.sh` passes options the 1.2.2
binary does not accept, so this run has no 1.2.2 column. Recorded values in brackets.

| documents removed | unfiltered q/s | recall | filtered q/s | recall |
|---|---:|---:|---:|---:|
| none | 18,867 (19,428) | 0.873 | 1,286 (1,307) | 0.999 |
| 15 % deleted | 17,318 (17,758) | 0.891 | 1,344 (1,359) | 1.000 |
| 90 % expired | 22,122 (23,155) | 0.979 | 10,833 (11,411) | 1.000 |

Recall equals the recorded values; throughput is 2 to 5 % under them on this host. During `BGSAVE` with 38,000
of 200,000 documents deleted, the longest `DEL` is 201 to 207 ms (recorded 202 to 209) and the save takes
1.41, 1.72 and 2.38 s (recorded 1.34 to 1.69 s). The reach tests find the own document 30 of 30 times in each
of the 20 summaries, with and without `SAVE` and a restart.

## Binary smoke

`smoke_artifact.sh bin` on each of the 4 Linux tarballs per architecture (`Standard_D4s_v5` and
`Standard_D4ps_v5`), plus a second script that attaches a replica (1,000 keys), forms a 3-master cluster and
moves 100 slots (ends with `redis-cli --cluster check` OK and 300 keys read back).

| variant | amd64 | arm64 | replica and cluster checks, each architecture |
|---|---:|---:|---:|
| default | 59 of 59 | 59 of 59 | 11 of 11 |
| lua | 63 of 63 | 63 of 63 | 11 of 11 |
| tls | 62 of 62 | 62 of 62 | 11 of 11 |
| full | 66 of 66 | 66 of 66 | 11 of 11 |

Each smoke run checks the reported version, the command set, an AOF replay after `kill -9` and a restart from
a snapshot. Images and packages are not part of this run.
