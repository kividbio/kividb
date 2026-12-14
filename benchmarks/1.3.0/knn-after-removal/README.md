# HNSW KNN after documents leave the index (#1186)

A document that leaves an HNSW graph (deleted, expired, written with
another vector) keeps its node, with its vector and links, until its slot
is filled again or a compaction rebuilds the graph: a search walks through
it and never returns it. What this costs, and what bounds it:

- an unfiltered search walks through at most max(4 x ef, 256) deleted
  nodes, a filtered one max(ef, 64);
- the compaction worker looks at the graphs every 500 ms, so a graph that
  documents leave by expiry is compacted at the thresholds a `DEL` asks at
  (64 deleted nodes and a fifth of the graph);
- a snapshot finds the stand-ins of each deleted node once per graph
  written.

## Method

Azure D4s_v5 (4 vCPU), Ubuntu 24.04, every binary built on it with one
toolchain. The server runs on cpus 0-1 (`--threads 2`, persistence off),
the load on cpus 2-3. Binaries: `master` (2c70af04), `pr0` (39059de2, the
change before these bounds), `knnfix` (this change).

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
  for by a KNN 10, at EF_RUNTIME 4000 and 10. 5 trials each.
- `tune.sh` with a build of a tree `tune_patch.py` patched (budgets read
  from the environment): the runs that chose the budgets.

Run: `run.sh out 1 ~/bins/kividb-master ~/bins/kividb-pr0 ~/bins/kividb-knnfix`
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

## Results (2026-12-14, run.sh, one repetition)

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

- `reach.py`: 30 of 30 in every row above;
- `knn.py del 0.15`: filtered rps within 5% of master's, unfiltered recall
  at least master's;
- `knn.py expire 0.90`: the graph compacted (`hnsw_tombstone_count` below a
  fifth of the slots once the keys are gone) and unfiltered rps at least
  master's;
- `bgsave.py`: wall time within 25% of master's, and the longest DEL during
  a save under a second.

Raw rows (`RESULT` JSON lines) are in `results/`: `knn.txt`, `reach.txt`,
`bgsave-master.txt`, `bgsave-pr0-knnfix.txt` (its master rows stop at an
error of the first `bgsave.py`, which read a save as done before it began;
master was run again with the fixed script), `tune-1.txt` and `tune-2.txt`
(the tuning runs, `kividb-exp` being the patched build).
The scripts write `.log` files; the copies kept here are renamed `.txt`.
