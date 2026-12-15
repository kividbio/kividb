# Client write pause of an atomic slot migration

How long a client write waits on the source while `CLUSTER MIGRATION IMPORT`
moves a slot of about 1 GB, per data type.

    bash run.sh v1.2.2=/path/v1.2.2/kividb master=/path/master/kividb \
        branch=target/release/kividb
    CHECK=branch bash run.sh branch=target/release/kividb   # with TYPES="" to skip the pauses

Needs Python 3 with redis-py (`PYTHON`). `harness.py` starts two cluster
nodes on this host (ports 7101 and 7102, persistence off, default worker
count), gives every slot to the first, loads one slot through the hash tag
`{mig}`, and has the second import it while one client sends `SET`s to a key
of another slot on the first and records the slowest. Each run prints one
line: `capture_pause_ms` and `write_pause_ms` from `CLUSTER MIGRATION STATUS`
on the source, `worst_set_ms` (the slowest `SET`, as the client saw it),
`migration_s` (from `IMPORT` until the destination reports the task
completed), and the source's RSS before and at its peak during the move.

Data (about 1 GB in each case):

| type | keys | each |
|---|---:|---|
| hash | 5,242 | 100 fields, 2 KB values |
| set | 5,242 | 100 members of 2 KB |
| zset | 5,242 | 100 members of 2 KB |
| plist (packed list) | 5,242 | 200 elements of 1,000 bytes |
| list (plain list) | 5,242 | 100 elements of 2 KB |
| string | 524,288 | 2 KB |

`check` (with `CHECK=`) loads 3,000 keys (strings, hashes of 40 fields and
lists of 40 elements, values of 16 to 4,000 bytes) into the slot, and four
clients write to keys of it from before the import to after it: `SET`,
`HSET` on existing hashes, `DEL`, `EXPIRE`, `LPUSH`, `LPOP`, and `RENAME`
between two of its keys, following `MOVED` to the destination. Each client
keeps a model of its acknowledged writes; afterwards every key on the
destination is compared with it (`GET`, `HGETALL`, `LRANGE`, and the key
count of the slot). Neither node is killed.

## What the change does

On master and in 1.2.2, the source copies every value of the slots while
client writes are held (one cut through the write stream). A value whose elements live in the
value slabs (hashes, sets, sorted sets, packed lists, and plain lists of
large elements) is copied byte by byte, so on master the hold grows with
the data: half a second and more for 1 GB.

With this change the first cut only attaches the stream tap and lists the keys' names.
The values are then copied a round at a time, each round in a cut of its
own: at most 1,024 keys, or 4 ms of copying past the first key. A write of
a key not copied yet is left out of what is sent on (its round's copy has
it); a write naming several keys, some not copied yet, is left out and the
keys it names are copied again in a later round (likewise a `SORT` with a
`BY` or `GET` pattern); a time series is copied in one round with the
series its compaction rules link it to. See `Capture` in
`src/cluster/migration.rs`.

`capture_pause_ms` is now the longest single hold of the capture (what a
client waits at most); `write_pause_ms` adds up every hold, the handoff's
included.

What the holds are made of:

- The first hold lists the slots' key names, so it grows with the number of
  keys: 115-119 ms for 524,288 keys here.
- One large key is copied in one hold, and so is a time series with the
  series its compaction rules link it to: such a hold grows with that key or
  chain.
- Each round's cut waits for the writes in flight, as any cut does: a long
  script or `MULTI`/`EXEC` running at the time lengthens that hold.

Every round copies keys not copied yet first, then keys not copied yet and
keys to be copied again in turn, so the keys not copied yet run out however
many keys writes set to be copied again. Once the count of keys left has not
reached a new low for 8 rounds, or the keys copied again outlast the others
by 64 rounds, one last hold copies every key left (as master does in its one
cut), and `capture_pause_ms` reports it. Under the loads below the capture
needs 10 to 12 rounds and reaches a new low every round, so neither limit
comes near; they bound the capture when writes name keys copied already and
keys not copied yet faster than rounds take them.

## Results (2026-12-15, Azure Standard_D4s_v5, rustc 1.99.1, release builds)

Both nodes on one VM (4 vCPUs). v1.2.2 is the tag; master is `3718facc`
(with #1188, plain lists in slab blocks); the branch is this change on that
master. Three runs each; the ranges are the lowest and highest. The raw
lines are in `results/` (`pause-master-e82fb705.txt` is the master before
#1188, measured the same day).

Longest hold of client writes on the source (`capture_pause_ms`, ms), and
the slowest `SET` the client saw:

| data | v1.2.2 | master | **branch** | slowest SET: v1.2.2 / master / branch |
|---|---:|---:|---:|---|
| hashes | 66-68 | 562-575 | **4** | 68 / 576 / 8.8 ms |
| sets | 23 | 693-698 | **4** | 24 / 699 / 10.9 ms |
| sorted sets | 52 | 862-867 | **4** | 52 / 867 / 8.7 ms |
| packed lists | 36 | 585-590 | **4** | 36 / 591 / 9.3 ms |
| plain lists | 20-21 | 513-521 (20 before #1188) | **4** | 21 / 521 / 11.8 ms |
| strings | 646-662 | 652-661 | **115-119** | 663 / 665 / 120 ms |

All holds told (`write_pause_ms`, ms), whole migration time (s), and the
source's RSS at its peak (MB, with about 1,090 before the move):

| data | v1.2.2 | master | branch |
|---|---|---|---|
| hashes | 70-72 / 8.3 s / 2,222 | 572-584 / 8.9 s / 2,166 | 514-515 / 8.8 s / **1,111** |
| sets | 27-29 / 8.4 s / 2,135 | 703-705 / 9.0 s / 2,165 | 649-660 / 9.0-9.3 s / **1,109** |
| sorted sets | 56-58 / 8.6 s / 2,210 | 867-875 / 9.5 s / 2,201 | 802-813 / 9.6 s / **1,124** |
| packed lists | 40-41 / 8.2 s / 2,152 | 590-593 / 8.2 s / 2,369 | 276-303 / 8.1 s / **1,128** |
| plain lists | 24-26 / 8.2 s / 2,131 | 517-521 / 8.7 s / 2,121 | 481-497 / 8.8 s / **1,073** |
| strings | 651-667 / 12.8 s / 3,318 | 657-665 / 12.8 s / 3,310 | 1,117-1,129 / 11.8 s / **1,156** |

The copying the source does is the same as on master; it is spread over
rounds of a few milliseconds, with client writes served between them. For
strings, the first cut lists 524,288 names (115-119 ms), and 512 rounds of
1,024 keys add up to about a second of short holds. The source holds one
round's copies and their serialised form at a time, not the whole slot's:
its peak RSS stays within 80 MB of where it started.

Consistency check on the branch, 20 seeds (`results/check-branch.txt`):
every key on the destination equal to the model in all 20, 13,000 to
14,000 acknowledged writes a run. The capture took 10 to 12 rounds, and
77 to 119 keys were copied again in each (`results/check-branch-capture-log.txt`,
the source's log line for each run).

## Writes naming keys copied and keys not copied yet (`storm`)

    TYPES="" STORM="76af1fc2 final" bash run.sh 76af1fc2=/path/76af1fc2/kividb final=target/release/kividb

`storm` loads 256 lists of 1,000 elements of 1 KB (1 MB each, a few per
round) and has four client processes `LMOVE` elements between random lists
of the slot, in pipelines of 50, at `RATE` moves a second for `STORM_S`
seconds, from a second before the import on. Nearly every move names a
list copied already and one not copied yet, so it sets a list to be copied
again. Elements are unique: afterwards the destination must hold every one
of them exactly once (`mismatches` counts the absent and the doubled).

`76af1fc2` is this change before the rounds took listed keys in turn and
had a last hold (keys to be copied again were always taken first); `final`
is with both (8 rounds without a new low, 64 late rounds). Three runs each
at 10,000 moves a second for 60 s
(`results/storm-76af1fc2.txt`, `results/storm-final.txt`):

| build | rounds | keys copied again | migration | ends while clients write | longest hold | all holds | mismatches |
|---|---:|---:|---:|---|---:|---:|---:|
| 76af1fc2 | 449-493 | 9,153-9,371 | 60.8-60.9 s | no: when they stop | 4 ms | 1,928-2,117 ms | 0 |
| final | 15-30 | 306-679 | 3.9-6.1 s | yes | 116-125 ms (the last 256 keys in one hold) | 186-239 ms | 0 |

At 1,000 and 3,000 moves a second the final build also ends with a last
hold (20 and 15 rounds, 116 and 121 ms, 4.2 and 3.8 s); at 100 moves a
second the rounds take every list without it (16 rounds, 4 ms at most,
2.3 s). The last hold copies what master copies in its one cut, here 256 MB:
with lists of 1 MB, a round lasts long enough for these writes to reach most
lists before the next one.

The final build, measured again (`results/pause-final.txt`,
`results/check-final.txt`, `results/check-final-capture-log.txt`): longest
hold 4 ms for hashes (slowest `SET` 6.0-6.7 ms) and 104-118 ms for strings,
as in the tables above; 20 of 20 check seeds with every key equal to the
model, 13,000 to 14,000 writes a run, 10 or 11 rounds and 69 to 103 keys
copied again, with no last hold.
