# HNSW KNN after documents leave the index (#1186)

A document that leaves an HNSW graph (deleted, expired, written with
another vector) keeps its node, with its vector and links, until its slot
is filled again or a compaction rebuilds the graph: a search walks through
it and never returns it. What this costs, and what bounds it:

- an unfiltered search walks through at most max(4 x ef, 256) deleted
  nodes, a filtered one max(ef, 64); a filtered one that reaches its bound
  and holds fewer than K documents leaves the query to the scan of the
  documents its filter lets in;
- the compaction worker looks at the graphs every 500 ms, so a graph that
  documents leave by expiry is compacted at the thresholds a `DEL` asks at
  (64 deleted nodes and a fifth of the graph);
- a snapshot finds the stand-ins of each deleted node once per layer of
  each graph written: the first eight live nodes met from it, its own live
  links in the order it keeps them first. It reads links only (no vector),
  takes which nodes are live from a bitmap read once a graph, and writes
  each vector and each list of links in one write.

## Method

Azure D4s_v5 (4 vCPU), Ubuntu 24.04, every binary built on it with one
toolchain. The server runs on cpus 0-1 (`--threads 2`, persistence off),
the load on cpus 2-3. Binaries: `master` (2c70af04), `pr0` (39059de2, the
change before these bounds), `knnfix` (17bb65f5, these bounds), `final`
(this change: the snapshot's stand-ins without distances, the filtered
walk's scan when its bound runs out short of K).

- `knn.py`: 100,000 random 32-d FLOAT32 vectors (L2, default M and
  EF_RUNTIME), each with a TAG of ten values. Then none, 15% (DEL) or 90%
  (a 1 s time to live, active expiry) of them, chosen at random, leave; the
  script waits for any compaction. recall@10 of 200 queries against numpy,
  and redis-benchmark (16 connections, 2 threads, 40,000 requests) of 4
  unfiltered and 4 filtered (`@t:{t3}`, a tenth of the documents) KNN 10
  queries: requests a second and p99, averaged over the 4.
- `bgsave.py`: 200,000 random 128-d vectors, 19% DELeted (below the
  compaction threshold), then 3 BGSAVEs, each with one DEL of another
  indexed document every 5 ms from a second connection until the save
  ends: the save's wall time and the longest DEL.
- `reach.py`: 1,200 random 4-d documents, 150 within 0.001 of one point and
  six more at that point; the 150 leave (DEL, active expiry, overwrite,
  DEL then new documents, DEL then a compaction); each of the six is looked
  for by a KNN 10, at EF_RUNTIME 4000 and 10. 5 trials each. The suite
  `reachsave` runs it with `RESTART_CMD` set: once the 150 have left, a
  `SAVE` and a restart, so the six are looked for in the graph the
  snapshot kept (`hnsw_tombstone_count` after the restart shows the graph
  was read back, not built again).
- `tune.sh` with a build of a tree `tune_patch.py` patched (budgets read
  from the environment): the runs that chose the budgets.

Run: `run.sh out 1 ~/bins/kividb-master ~/bins/kividb-pr0 ~/bins/kividb-knnfix`
(the final change: `SUITES=bgsave run.sh out 3 master knnfix final`, then
`SUITES="reachsave reach" run.sh out 1 final` and `SUITES=knn run.sh out 1
knnfix final`, each binary given by its path)
(needs `redis-cli`, `redis-benchmark`, python3 with `redis` and `numpy`).

## Choosing the budgets (tune.sh)

Unfiltered, 90% of the documents expired and no compaction (the sweep
turned off), deleted nodes walked through per search:

| budget | rps | p99 ms | recall@10 |
|---|---|---|---|
| master (deleted nodes not walked) | 16,510 | 0.99 | 0.266 |
| max(ef, 64) | 13,055 | 1.25 | 0.443 |
| max(4 ef, 256) (chosen) | 8,385 | 1.93 | 0.734 |
| max(8 ef, 512) | 6,473 | 2.56 | 0.869 |
| max(16 ef, 1024) | 3,724 | 4.47 | 0.979 |
| no bound (pr0) | 2,921 | 5.56 | 0.997 |

With no bound every search walks most of the graph; 4 x ef keeps a search
under twice master's cost there while it finds nearly three times what
master finds. Such a graph lasts only until the compaction the sweep
starts.

Filtered, 15% DELeted:

| | filtered rps | p99 ms | unfiltered recall |
|---|---|---|---|
| master | 1,340-1,348 | 21.1-21.8 | 0.835-0.843 |
| pr0 (deleted nodes charged to the budget, no bound) | 869 | 25.4 | 0.889 |
| deleted nodes charged, no bound (tuning build) | 844 | 25.2 | 0.890 |
| deleted nodes not charged, 256 at most | 812 | 27.1 | 0.890 |
| deleted nodes not charged, 64 at most | 1,334 | 20.3 | 0.888 |
| no deleted node walked | 1,322 | 21.5 | 0.840 |

Charging made no difference; the deleted nodes walked did. A filtered walk
goes on until it holds ef documents let in, so it meets many more deleted
nodes than an unfiltered one: it walks through max(ef, 64), not charged.

## Results of the final change (2026-12-14, a second D4s_v5)

`master`, `knnfix` and `final` built on this VM with one toolchain.

BGSAVE, 200,000 x 128-d, 19% deleted, `run.sh` with 3 repetitions of 3
rounds each (`results/bgsave-final.txt`):

| binary | wall time s | longest DEL during it, ms | longest DEL with no save, ms |
|---|---|---|---|
| master | 1.34-2.25 | 169-179 | 1.0 |
| knnfix | 1.68-2.34 | 452-507 | 1.0 |
| final | 1.34-1.69 | 202-209 | 0.9 |

The wall time is within master's spread; the longest DEL is some 30 ms
(18%) above master's. A DEL of an indexed document waits while its graph
is written, and the 1,000,000 or so links to deleted nodes each take a
look-up of their stand-ins that master does not make (it drops them).

How the snapshot's stand-ins came to this, one repetition of 3 rounds each
(`results/bgsave-variant-c.txt`, `results/bgsave-variants.txt`), longest
DEL in ms:

| variant | longest DEL | |
|---|---|---|
| master | 168-174 | |
| knnfix: the live links of each deleted node measured, nearest first | 443-458 | |
| c: its live links in stored order, no distance | 377-384 | |
| c2: and a stand-in table by id at layer 0, no set for the first node | 276-283 | |
| c3: and a bitmap of live nodes, one write per vector and link list | 226-232 | |
| c4: and the table entries asked for ahead within a node | 208-210 | kept |
| c5: c4 with the first two stand-ins inside the entry | 210-215 | |
| c6: c5 with the next node's entries asked for ahead | 230-240 | |
| c7: c4 with master's write of a float at a time | 237-244 | |
| c8 (final): c4 writing vectors and links from where they are | 202-205 | kept |

Most of what c took off master's time was in the walk from each deleted
node (`perf`: a hash set cleared at its whole size each time, and the
slots' live flags read a link at a time), not in distances. Measuring
only the first eight live nodes, or finding the stand-ins before the write
under a lock let go node by node, leaves both as they are, so neither was
built.

Read-only KNN, 100,000 x 32-d, mean of 4 queries (`results/knn-final.txt`):

| deleted | binary | unfiltered rps | p99 ms | recall | filtered rps | p99 ms | recall |
|---|---|---|---|---|---|---|---|
| 0% | knnfix | 19,419 | 0.82 | 0.875 | 1,357 | 18.3 | 0.999 |
| 0% | final | 19,428 | 0.85 | 0.882 | 1,307 | 21.3 | 0.999 |
| 15% (DEL) | knnfix | 17,760 | 0.89 | 0.890 | 1,357 | 15.9 | 1.000 |
| 15% (DEL) | final | 17,758 | 0.96 | 0.884 | 1,359 | 15.5 | 1.000 |
| 90% (expiry) | knnfix | 22,831 | 0.70 | 0.979 | 11,221 | 1.43 | 1.000 |
| 90% (expiry) | final | 23,155 | 0.68 | 0.979 | 11,411 | 1.52 | 1.000 |

The group of 150: `final` finds its own document among the ten nearest 30
of 30 times in every row of the table below, with and without a `SAVE`
and a restart (`results/reach-final.txt`, `results/reachsave-final.txt`),
and the filtered query finds all six in every trial. After the restart
`hnsw_tombstone_count` is what it was before it: the graph is the one the
snapshot kept.

## Results of knnfix (2026-12-14, run.sh, one repetition)

Read-only KNN, 100,000 x 32-d, mean of 4 queries (`results/knn.txt`):

| deleted | binary | unfiltered rps | p99 ms | recall | filtered rps | p99 ms | recall |
|---|---|---|---|---|---|---|---|
| 0% | master | 18,682 | 0.86 | 0.876 | 1,291 | 26.2 | 0.999 |
| 0% | pr0 | 19,426 | 0.83 | 0.876 | 1,317 | 24.5 | 0.999 |
| 0% | knnfix | 18,869 | 0.82 | 0.876 | 1,288 | 24.1 | 0.999 |
| 15% (DEL) | master | 18,318 | 0.92 | 0.838 | 1,355 | 19.8 | 0.999 |
| 15% (DEL) | pr0 | 17,993 | 0.90 | 0.889 | 888 | 23.5 | 1.000 |
| 15% (DEL) | knnfix | 17,307 | 0.97 | 0.887 | 1,318 | 19.6 | 1.000 |
| 90% (expiry) | master | 16,139 | 1.00 | 0.260 | 9,839 | 1.64 | 1.000 |
| 90% (expiry) | pr0 | 3,000 | 5.53 | 0.997 | 9,982 | 1.67 | 1.000 |
| 90% (expiry) | knnfix | 22,118 | 0.72 | 0.978 | 11,027 | 1.51 | 1.000 |

At 90% master and pr0 keep 90,000 deleted nodes (no `DEL`, so no
compaction); this change compacts the graph to its 10,000 live nodes. The
filtered query lets in about 1,000 documents there, which are measured one
by one in every build.

Earlier runs of the same shape on the same VM type, for reference: no
deleted nodes 18.8-19.6k rps master against 19.6-20.0k pr0; 15% deleted
18.0-18.8k against 17.8k.

BGSAVE, 200,000 x 128-d, 19% deleted, 3 rounds (`results/bgsave-*.txt`):

| binary | wall time s | longest DEL during it, ms | longest DEL with no save, ms |
|---|---|---|---|
| master | 1.36-1.66 | 172-176 | 1.1 |
| pr0 | 4.50-4.69 | 3,341-3,394 | 1.0 |
| knnfix | 1.61-1.74 | 471-482 | 1.0 |

A DEL of an indexed document waits while its graph is written; pr0 walked
from each deleted node again for every link to it.

The group of 150 (`reach.py`, `results/reach.txt`), own document among
the ten nearest, of 30:

| leave by | EF | master | pr0 | knnfix |
|---|---|---|---|---|
| DEL | 4000 | 12 | 30 | 30 |
| active expiry | 4000 | 18 | 30 | 30 |
| overwrite | 4000 | 18 | 30 | 30 |
| DEL, slots filled again | 4000 | 12 | 30 | 30 |
| DEL, compaction | 4000 | 30 | 30 | 30 |
| DEL | 10 | 24 | 30 | 30 |
| active expiry | 10 | 6 | 30 | 30 |
| overwrite | 10 | 18 | 30 | 30 |
| DEL, slots filled again | 10 | 12 | 30 | 30 |
| DEL, compaction | 10 | 30 | 30 | 30 |

The filtered query of the group (`@t:{s}`) finds all six in every build.

## What a later change must keep

On one machine, against a build of master of the same toolchain:

- `reach.py`: 30 of 30 in every row above, in `reach` and `reachsave`;
- `knn.py del 0.15`: filtered rps within 5% of master's, unfiltered recall
  at least master's;
- `knn.py expire 0.90`: the graph compacted (`hnsw_tombstone_count` below a
  fifth of the slots once the keys are gone) and unfiltered rps at least
  master's;
- `bgsave.py`: wall time within 25% of master's, and the longest DEL during
  a save within 25% of master's.

Raw rows (`RESULT` JSON lines) are in `results/`: `knn.txt`, `reach.txt`,
`bgsave-master.txt`, `bgsave-pr0-knnfix.txt` (its master rows stop at an
error of the first `bgsave.py`, which read a save as done before it began;
master was run again with the fixed script), `tune-1.txt` and `tune-2.txt`
(the tuning runs, `kividb-exp` being the patched build); for the final
change `bgsave-final.txt`, `bgsave-variant-c.txt` (its last master rows
stop where the run was ended, once c was known to fall short),
`bgsave-variants.txt`, `knn-final.txt`, `reach-final.txt` and
`reachsave-final.txt` (`kividb-final` is `kividb-c8`).
The scripts write `.log` files; the copies kept here are renamed `.txt`.
