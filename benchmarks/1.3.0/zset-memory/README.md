# Small sorted sets of long members: one array for the order of up to 64 members

A sorted set whose members are longer than `zset-max-listpack-value` (64
bytes), or that has more than `zset-max-listpack-entries` (128) members, is
kept in the large form (`OBJECT ENCODING` `skiplist`): a `CollectionTable`
of entries (`[score][length][member]`, one pool block a member) and an
index of the members' order that holds each one as the address of its
entry (`src/zset_table.rs`).

The index (`CountedOrder`) is now one of two forms:

- **up to 64 members** (`FLAT_MAX`): one array of `(score, entry)` pairs in
  order, 16 bytes a member, sized to the members (it grows by half again,
  at least 4, and gives room back when a quarter of it is in use). A rank is
  a position, a lookup a binary search that reads a member's bytes only
  where two scores are equal, an insert or a removal a move of the pairs
  after it (at most 1 KiB), a score change one rotation of the pairs between
  the old place and the new.
- **past 64**: the counted B+tree (`src/counted_btree.rs`). Its
  smallest form is an internal node and a leaf, 1,304 + 520 = 1,824 bytes,
  whatever the set holds: that is what a set of 1 to 32 members of more
  than 64 bytes carried. A tree that removals bring down to 32 members
  (`FLAT_AGAIN`) is laid out as an array again, so a set that grows and
  shrinks by one member at the edge does not turn back and forth.

Replies, snapshots, the AOF, replication, `DUMP`/`RESTORE` and digests are
the same: only the in-memory index changes.

## Method

`run.sh` runs each build on one machine, a fresh server per shape, one
server at a time:

```sh
benchmarks/1.3.0/zset-memory/run.sh mem results/mem \
    v1.2.2=/path/to/kividb-1.2.2 master=/path/to/kividb-master fix=target/release/kividb
SECS=12 benchmarks/1.3.0/zset-memory/run.sh tput results/tput \
    v1.2.2=/path/to/kividb-1.2.2 master=/path/to/kividb-master fix=target/release/kividb
python3 benchmarks/1.3.0/zset-memory/tables.py mem results/mem/memory.csv
python3 benchmarks/1.3.0/zset-memory/tables.py tput results/tput/throughput.csv
```

- Machine: Azure `Standard_D4s_v5` (4 vCPUs, Intel Xeon Platinum 8370C, 16
  GB), Ubuntu 24.04, centralindia. All three builds built there by rustc
  1.99.1 (`cargo build --release`): `v1.2.2` from the `v1.2.2` tag, `master`
  from `2c70af04`, `fix` from `2c70af04` with this change.
- Server: `--threads 2`, clients over loopback, pinned to CPUs 0-1 with `taskset`, `save ""`,
  `appendonly no`. memtier_benchmark 2.6.1 pinned to CPUs 2-3.
- **Memory** (`mem`): a fresh server per shape and build. Keys `z:1..N`,
  each loaded once by one `ZADD` of all its members (memtier, key pattern
  `P`, pipeline 32, `-R`: random member bytes, which memtier changes between
  the placeholders of one command, so every member differs; `ZCARD` of five
  keys is checked). RSS (`VmRSS`) and `used_memory` 3 s after the load,
  minus the empty server's. `10x100B` and `10x2048B` are the release data-type
  benchmark's sorted-set load (`ZADD` of 10 random members, 100,000 keys).
- **Throughput** (`tput`): per build and member size, 100,000 keys of one
  fixed member (memtier's unrandomized data, so `ZSCORE` and `ZRANK` hit)
  and 9 random ones; then `ZRANGE k 0 9 WITHSCORES`, `ZSCORE`, `ZRANK` and
  `ZINCRBY k 1 <fixed member>` for 12 s each at pipeline 1 (2 threads x 25
  connections) and pipeline 16 (2 x 8), and last `ZADD k 1 <new random
  member>`, 1,000,000 requests at each pipeline depth (the sets grow from 10
  to about 30 members on the way). Keys drawn at random. Three rounds,
  the builds alternating; the median of the three, and the spread
  (max - min) / median.

## Memory

RSS over the empty server, `used_memory` over the empty server a key, and
`MEMORY USAGE` of one key; v1.2.2 / master / fix (one run). `N x B` is N
members of B bytes a key.

| shape | keys | encoding | RSS MiB (v1.2.2 / master / fix) | used_memory B a key (v1.2.2 / master / fix) | MEMORY USAGE of one key (v1.2.2 / master / fix) |
|---|---:|---|---|---|---|
| 10x100B | 100,000 | skiplist | 218.3 / 347.4 / 193.7 | 2,068 / 3,582 / 1,957 | 2067 / 3563 / 1939 |
| 10x2048B | 100,000 | skiplist | 2070.8 / 2258.4 / 2105.0 | 21,508 / 23,581 / 21,957 | 21507 / 23563 / 21939 |
| 10x16B | 100,000 | listpack | 137.4 / 32.3 / 32.3 | 1,188 / 316 / 316 | 1187 / 315 / 315 |
| 10x64B | 100,000 | listpack | 181.8 / 78.0 / 78.0 | 1,668 / 796 / 796 | 1667 / 795 / 795 |
| 100x100B | 10,000 | skiplist | 207.0 / 166.7 / 166.9 | 20,439 / 17,190 / 17,197 | 19764 / 17286 / 17134 |
| 1000x16B | 1,000 | skiplist | 143.6 / 71.1 / 71.2 | 132,456 / 72,669 / 72,685 | 126752 / 72689 / 72697 |
| 1x100B | 100,000 | skiplist | 70.3 / 216.8 / 50.5 | 688 / 2,236 / 484 | 687 / 2235 / 483 |
| 32x100B | 100,000 | skiplist | 721.9 / 624.4 / 514.0 | 7,124 / 6,461 / 5,285 | 7195 / 6571 / 5235 |
| 33x100B | 50,000 | skiplist | 387.2 / 344.3 / 263.3 | 7,524 / 7,102 / 5,406 | 7351 / 7203 / 5347 |

- **10 x 100 B** (the release benchmark's shape): 1.2.2 218 MiB, master
  347, now **194** (-11 % against 1.2.2, -44 % against master).
- **1 x 100 B**: master took 3.2 times 1.2.2's memory (217 against 70 MiB); now
  51 MiB.
- **32 and 33 x 100 B**: 514 and 263 MiB, against 722 and 387 on 1.2.2 and
  624 and 344 on master.
- **100 x 100 B** and **1,000 x 16 B** are trees on master and now alike
  (167 and 71 MiB; 1.2.2 207 and 144). Sets of up to 128 members of up to 64
  bytes are one block (`listpack`), which this change does not touch.
- **10 x 2,048 B: 2,105 MiB against 1.2.2's 2,071 (+1.7 %; `used_memory`
  +2.1 %).** What is left is the members' entries, not the index. An entry of a 2,048-byte member is 2,061 bytes
  (`[score 8][length 1 + 4][member]`), and the entry pool's classes between
  2 and 4 KiB are 64 bytes apart, so it takes a 2,112-byte block (51 bytes a
  member over its size); 1.2.2 kept the member in an `Arc<[u8]>` from the
  system allocator, a 2,080-byte chunk. Master before this change: 2,258 MiB.

### Where the bytes go, 10 x 100 B, `used_memory` a key

| | master | now |
|---|---:|---:|
| all | 3,582 | 1,957 |
| members' entries: 10 x 109 bytes in 112-byte pool blocks | 1,120 | 1,120 |
| the order: counted tree (internal node 1,304 + leaf 520) / array of 12 pairs | 1,824 | 192 |
| the rest: key, the value's handle, the large form's box, the table's header and group array | 638 | 645 |

1.2.2 kept each member once, in an `Arc<[u8]>` (116 bytes, a 128-byte
chunk), shared by an `AHashMap` from member to score and a `BTreeMap` of
`(score, member)`: 2,068 bytes a key in all.

On master the tree's two nodes are more than half of a 10-member set's
memory, and all of a 1-member set's growth over 1.2.2 (2,236 bytes a key,
of which 1,824 the tree; 484 now).

## Throughput

| bytes | command | pipeline | v1.2.2 | master | fix | master / v1.2.2 | fix / v1.2.2 |
|---:|---|---:|---:|---:|---:|---:|---:|
| 100 | ZADD | 1 | 167k (3%) | 174k (5%) | 176k (2%) | 1.041 | 1.054 |
| 100 | ZADD | 16 | 586k (1%) | 491k (2%) | 508k (2%) | 0.838 | 0.867 |
| 100 | ZINCRBY | 1 | 155k (2%) | 175k (3%) | 174k (2%) | 1.127 | 1.122 |
| 100 | ZINCRBY | 16 | 636k (3%) | 696k (2%) | 701k (1%) | 1.094 | 1.103 |
| 100 | ZRANGE | 1 | 120k (1%) | 131k (1%) | 129k (1%) | 1.088 | 1.074 |
| 100 | ZRANGE | 16 | 289k (1%) | 296k (2%) | 295k (1%) | 1.024 | 1.021 |
| 100 | ZRANK | 1 | 156k (1%) | 170k (3%) | 171k (0%) | 1.093 | 1.094 |
| 100 | ZRANK | 16 | 802k (4%) | 854k (1%) | 835k (1%) | 1.064 | 1.041 |
| 100 | ZSCORE | 1 | 156k (2%) | 173k (2%) | 172k (4%) | 1.109 | 1.107 |
| 100 | ZSCORE | 16 | 834k (7%) | 821k (1%) | 823k (2%) | 0.985 | 0.987 |
| 2048 | ZADD | 1 | 136k (3%) | 137k (4%) | 136k (2%) | 1.008 | 1.005 |
| 2048 | ZADD | 16 | 292k (2%) | 277k (2%) | 278k (2%) | 0.948 | 0.952 |
| 2048 | ZINCRBY | 1 | 158k (40%) | 167k (2%) | 165k (1%) | 1.053 | 1.042 |
| 2048 | ZINCRBY | 16 | 355k (0%) | 459k (3%) | 465k (0%) | 1.294 | 1.309 |
| 2048 | ZRANGE | 1 | 84k (10%) | 87k (7%) | 85k (9%) | 1.031 | 1.011 |
| 2048 | ZRANGE | 16 | 90k (1%) | 96k (1%) | 95k (2%) | 1.069 | 1.060 |
| 2048 | ZRANK | 1 | 146k (2%) | 163k (1%) | 162k (2%) | 1.116 | 1.112 |
| 2048 | ZRANK | 16 | 495k (1%) | 508k (2%) | 529k (0%) | 1.025 | 1.069 |
| 2048 | ZSCORE | 1 | 147k (2%) | 162k (3%) | 159k (2%) | 1.102 | 1.084 |
| 2048 | ZSCORE | 16 | 536k (1%) | 530k (1%) | 526k (2%) | 0.989 | 0.982 |

ops/s, median of three rounds (spread), 2 server threads. Against master,
the change is 0.98x to 1.04x on every row: `ZRANK` (a rank from the index)
1.00x at pipeline 1, 0.98x at 100 B and 1.04x at 2 KB at pipeline 16;
`ZADD` of a new member 1.00-1.03x; `ZINCRBY` (a score change) 0.99-1.01x;
`ZRANGE` 0.98-1.00x; `ZSCORE`, which does not read the index, 0.98-1.00x,
which is the variation between two builds of the same code path here.

`ZADD` of a new member at pipeline 16 is below 1.2.2 on master and with this
change alike (0.84x and 0.87x at 100 B, 0.95x at 2 KB); this change does not
alter that.

## Walks of a large set

Past 64 members the index is the counted tree, as on master, but its
iterator (`OrderIter`) is an enum of the two forms, so every walk of a
large set goes through it. Instructions per command, from
`scripts/perf/run.sh` (callgrind; fat LTO, `CMP=plain`, `WORKLOADS=zsets
SIZES="10000 1000000"`), master `2c70af04` against this change, both built
on the same machine:

```sh
LTO=fat CMP=plain WORKLOADS=zsets SIZES="10000 1000000" \
ONLY='^(ZRANK|ZRANGE-0-9|ZRANGE-DEEP|ZRANGE-DEEP-100|ZREVRANGE-DEEP|ZRANGEBYSCORE|ZRANGEBYSCORE-100|GEOSEARCH)-Z' \
REV=2c70af04 scripts/perf/run.sh master
LTO=fat CMP=plain WORKLOADS=zsets SIZES="10000 1000000" ONLY='...' scripts/perf/run.sh change
```

| workload | 10,000 members: master / change | 1,000,000 members: master / change |
|---|---|---|
| `ZRANK` of a random member | 4,737 / 4,741 (+0.1 %) | 5,187 / 5,161 (-0.5 %) |
| `ZRANGE z 0 9` | 8,079 / 8,081 (+0.0 %) | 8,115 / 8,114 (-0.0 %) |
| `ZRANGE` 10 from a random rank | 8,581 / 8,582 (+0.0 %) | 9,420 / 9,342 (-0.8 %) |
| `ZRANGE` 100 from a random rank | 29,831 / 29,653 (-0.6 %) | 30,926 / 30,806 (-0.4 %) |
| `ZREVRANGE` 10 from a random rank | 7,355 / 7,353 (-0.0 %) | 8,172 / 8,129 (-0.5 %) |
| `ZRANGEBYSCORE` 10 from a random score | 8,700 / 8,699 (-0.0 %) | 9,451 / 9,451 (+0.0 %) |
| `ZRANGEBYSCORE` 100 from a random score | 29,737 / 29,604 (-0.4 %) | 32,015 / 31,812 (-0.6 %) |
| `GEOSEARCH` | 161,093 / 164,520 (+2.1 %) | 181,043 / 185,247 (+2.3 %) |

Every walk is within 1 % of master but `GEOSEARCH`, at about 2 % more.
Its loop calls the distance arithmetic (`sin`, `cos`, `asin`) between two
steps of the walk, and the enum's step costs about 12 instructions more a
member there; the arithmetic itself is the same. Three other shapes were
measured and are slower: a walk split by form in `SortedSetInner` (+2.9 %),
a callback walk that tests the form once (+25 %, +5.6 % with the centre's
terms worked out once), and collecting a cell's members before measuring
them (+10 %).

Wall clock, the same commands at pipeline 16 (`walks.sh`: redis-benchmark,
50 connections, 2,000,000 requests, server on 2 CPUs, client on the other
2; median of three rounds, spread in brackets; one set `z` of members
`m:<i>` at score i, one geo set `g` of as many points in a square of
`sqrt(N)/100` degrees, a 5 km radius around a random member, 10 nearest):

| command | size | master | change | change / master |
|---|---:|---:|---:|---:|
| `ZRANK` | 10,000 | 1,405k (1%) | 1,423k (1%) | 1.013 |
| `ZRANGEBYSCORE ... LIMIT 0 10` | 10,000 | 888k (1%) | 892k (6%) | 1.004 |
| `ZRANGEBYSCORE ... LIMIT 0 100` | 10,000 | 204k (3%) | 204k (4%) | 0.997 |
| `ZREVRANGEBYSCORE ... LIMIT 0 10` | 10,000 | 911k (1%) | 927k (1%) | 1.018 |
| `ZRANGE ... BYSCORE LIMIT 0 10` | 10,000 | 736k (1%) | 744k (1%) | 1.010 |
| `GEOSEARCH` | 10,000 | 68k (0%) | 67k (1%) | 0.985 |
| `ZRANK` | 1,000,000 | 861k (2%) | 865k (2%) | 1.005 |
| `ZRANGEBYSCORE ... LIMIT 0 10` | 1,000,000 | 649k (3%) | 647k (2%) | 0.996 |
| `ZRANGEBYSCORE ... LIMIT 0 100` | 1,000,000 | 193k (8%) | 191k (4%) | 0.988 |
| `ZREVRANGEBYSCORE ... LIMIT 0 10` | 1,000,000 | 649k (3%) | 660k (2%) | 1.017 |
| `ZRANGE ... BYSCORE LIMIT 0 10` | 1,000,000 | 570k (4%) | 569k (3%) | 0.997 |
| `GEOSEARCH` | 1,000,000 | 24k (7%) | 26k (2%) | 1.078 |

ops/s. Against master 0.98x to 1.02x on every row but `GEOSEARCH` on the
1,000,000-point set (1.08x, within master's 7 % spread).

## Files

- `run.sh`: the harness (`mem`, `tput`).
- `walks.sh`: the wall-clock walks above.
- `tables.py`: the tables above from the CSVs.
- `results/memory.csv`, `results/throughput.csv`: the numbers above, as
  `run.sh` wrote them; `results/memory.txt`, `results/throughput.txt`: the
  tables `tables.py` makes of them.
- `results/walks-instructions.csv`: instructions per command, master and
  this change; `results/walks.csv`: the wall-clock walks, as `walks.sh`
  wrote them.
