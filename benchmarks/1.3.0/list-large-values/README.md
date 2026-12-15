# Lists of large elements: blocks from the value slabs

A list whose elements do not all fit its chunks (an element over 1,024
bytes) keeps each element in a block of its own. That block now comes from
the value slabs' nonmoving chunk classes (`value_slab::chunk_class_of`, up
to 8 KiB), with the element's length beside the pointer in the list rather
than in the block; only an element over 8 KiB comes from the system
allocator. See `element::Block`.

## Why

In the release check (32-vCPU arm64, `--threads 32`, memtier) `LPUSH` of
2 KB elements ran at 634k (p16) and 436k (p1) ops/s on 1.3.0 against 1.78M
and 1.09M on 1.2.2, the server using about 20 cores for 0.6M/s where 1.2.2
used about 12 for 1.78M/s. `LPOP` of 2 KB, `LPUSH` of 100 B, and `HSET`,
`SADD` and `ZADD` of 2 KB were within spread.

Run on a fresh server, `LPUSH` of 2 KB costs 1.2.2 and master the same: in
both an element was an `Arc<[u8]>` from glibc, about one `mprotect` call for
every two `LPUSH`es (the worker threads' glibc arenas grow their heap a page
at a time, and each step is an `mprotect` under the process's address-space
lock), and one page fault for every two.

What differs is what ran before it. The release check fills hashes, sets
and sorted sets of 2 KB members first, then `FLUSHALL`, then lists. In 1.2.2
those members were glibc blocks too: freed by `FLUSHALL`, they leave the
arenas' heaps grown, and `LPUSH` reuses that memory with no `mprotect` at
all. In 1.3.0 hashes, sets and sorted sets keep their members in the value
slabs (the collection tables and packed forms of #764, #872, #875, #886),
so the arenas' heaps are small when the lists start and every list element
grows them again. With 32 threads taking the address-space lock for every
other command, that lock is where the cores went. The same effect is in
1.2.2's own numbers: its `SADD` of 2 KB at p16 measured 2.2M in the first
round of the release check and 780k in the next, once the earlier rounds'
memory was reused.

On the 8-vCPU host below (`HIST` rows: 6M `SADD` of 2 KB, `FLUSHALL`, then
`LPUSH` of 2 KB, `perf stat` of the server):

| | `LPUSH` 2 KB p16 | `mprotect` calls in 1.5M `LPUSH` |
|---|---|---|
| 1.2.2 | 852-877k | 0 |
| master | 666-740k | about 760,000 |

and on a fresh server, 1M `LPUSH` at p1 then 1.5M at p16 (2 runs each):

| | `mprotect` p1 / p16 | page faults p1 / p16 | futex p1 / p16 |
|---|---|---|---|
| master | 516,080-516,096 / 293,394-371,739 | 517k / 780k | 48.5-49.7k / 108.6-113.8k |
| branch | 6,234-6,248 / 5,489-5,493 | 507k / 761k | 6.0-6.4k / 11.6-11.8k |

The slabs take address space 16 MiB at a time and hand out 64 KiB slabs;
blocks are carved from a slab with no system call.

## Method

`run.sh ROUNDS NAME=BINARY...` runs every row for each build, the builds
alternating within each round, each set of rows on a fresh server
(`session.sh`). The server runs on CPUs 0-3 with `--threads 4` and
`save ""`; memtier_benchmark on CPUs 4-7 with 4 threads, 16 connections a
thread at pipeline 1 and 4 at pipeline 16, keys at random. `LPUSH`/`RPUSH`
go to 10,000 lists `q:` that start empty; `LPOP` drains them; `LRANGE k 0
99` and `LINDEX k 50` read 10,000 lists `l:` of 100 elements. Memory is
`used_memory` before and after 100,000 lists of 10 elements, a key.
`summarize.py` prints the median of the rounds, lowest and highest in
brackets, and the server's CPU microseconds an operation.

    benchmarks/1.3.0/list-large-values/run.sh 3 1.2.2=/path/1.2.2/kividb \
        master=/path/master/kividb branch=target/release/kividb
    python benchmarks/1.3.0/list-large-values/summarize.py \
        results/1.2.2.txt results/master.txt results/branch.txt

`PERF=stat` in the environment adds `perf stat` of the server for each
row; `PERF=record` a `perf record -g`.

## Results (2026-12-14, Azure Standard_D8s_v5, Xeon Platinum 8370C, kernel 7.0, rustc 1.99.1)

All three built on the host from source (`cargo build --release`): 1.2.2
from its tag, master at `2c70af04`, the branch on that master. 3 rounds.
1.2.2's rows are from an earlier run of the same rows on the same host
(its memory rows from a separate run of that set, the first run having
measured the 2 KB lists on top of the 100 B ones).

| row | 1.2.2 | master | branch | branch / 1.2.2 | branch / master |
|---|---|---|---|---|---|
| LRANGE 100 B p16 | 132k (131-133), 16.25 us | 134k (133-135), 13.10 us | 135k (135-136), 12.45 us | +2.4 % | +0.5 % |
| LRANGE 100 B p1 | 119k (119-120), 22.50 us | 122k (121-124), 20.00 us | 123k (122-123), 20.30 us | +2.7 % | +0.4 % |
| LINDEX 100 B p16 | 1,707k (1,394-1,744), 2.10 us | 1,710k (1,442-1,750), 2.33 us | 1,673k (1,413-1,698), 2.38 us | -2.0 % | -2.1 % |
| LINDEX 100 B p1 | 307k (306-308), 11.80 us | 340k (336-342), 11.53 us | 341k (340-344), 11.50 us | +11.1 % | +0.2 % |
| LPUSH 100 B p16 | 1,536k (1,527-1,543), 2.38 us | 1,535k (1,517-1,550), 2.50 us | 1,522k (1,513-1,563), 2.56 us | -0.9 % | -0.8 % |
| LPUSH 100 B p1 | 307k (305-310), 12.13 us | 337k (335-338), 11.40 us | 336k (330-340), 11.57 us | +9.6 % | -0.2 % |
| RPUSH 100 B p16 | 1,630k (1,603-1,636), 2.42 us | 1,464k (1,343-1,474), 2.69 us | 1,372k (1,370-1,446), 2.86 us | -15.8 % | -6.3 % |
| RPUSH 100 B p1 | 305k (304-306), 12.33 us | 338k (336-342), 11.55 us | 336k (335-336), 11.75 us | +10.1 % | -0.7 % |
| LPOP 100 B p16 | 1,625k (1,624-1,639), 2.20 us | 1,796k (1,744-1,801), 2.12 us | 1,778k (1,752-1,808), 2.23 us | +9.5 % | -1.0 % |
| LPOP 100 B p1 | 303k (295-306), 12.07 us | 340k (336-344), 11.15 us | 337k (335-339), 11.45 us | +10.9 % | -1.0 % |
| LRANGE 2048 B p16 | 21k (19-21), 187.50 us | 19k (18-19), 214.75 us | 17k (17-19), 238.00 us | -20.7 % | -9.8 % |
| LRANGE 2048 B p1 | 27k (25-28), 146.90 us | 31k (28-32), 128.21 us | 30k (29-32), 134.88 us | +8.2 % | -5.2 % |
| LINDEX 2048 B p16 | 1,190k (1,178-1,201), 3.37 us | 1,166k (1,097-1,199), 3.43 us | 1,135k (1,130-1,181), 3.53 us | -4.6 % | -2.6 % |
| LINDEX 2048 B p1 | 297k (295-298), 12.80 us | 329k (323-331), 11.87 us | 332k (324-334), 11.83 us | +12.0 % | +1.0 % |
| LPUSH 2048 B p16 | 689k (680-701), 5.47 us | 690k (650-694), 5.45 us | 941k (925-977), 4.22 us | +36.6 % | +36.3 % |
| LPUSH 2048 B p1 | 316k (312-325), 12.70 us | 329k (317-331), 12.12 us | 322k (311-325), 12.34 us | +1.8 % | -2.1 % |
| RPUSH 2048 B p16 | 695k (686-719), 5.67 us | 705k (681-714), 5.55 us | 918k (894-922), 4.33 us | +32.2 % | +30.2 % |
| RPUSH 2048 B p1 | 313k (307-313), 12.80 us | 319k (298-326), 12.47 us | 319k (318-320), 12.54 us | +2.0 % | -0.1 % |
| LPOP 2048 B p16 | 748k (737-757), 5.00 us | 746k (685-752), 4.99 us | 973k (940-974), 4.11 us | +30.2 % | +30.5 % |
| LPOP 2048 B p1 | 314k (308-315), 12.40 us | 315k (303-317), 12.35 us | 335k (335-341), 11.96 us | +6.5 % | +6.3 % |
| SADD 2048 B p16 after SADD + FLUSHALL | 576k (567-579), 6.87 us | 632k (611-635), 6.40 us | 629k (609-633), 6.41 us | +9.3 % | -0.4 % |
| LPUSH 2048 B p16 after SADD + FLUSHALL | 874k (868-877), 4.40 us | 680k (647-680), 5.50 us | 985k (941-992), 4.04 us | +12.7 % | +44.8 % |
| LPUSH 2048 B p1 after SADD + FLUSHALL | 292k (291-293), 13.60 us | 325k (313-328), 12.29 us | 316k (315-322), 12.50 us | +8.3 % | -2.7 % |

(The `SADD` row is the 6M `SADD` that fills the server before the two rows
under it.)

The rows `run.sh` runs short spread most (`LRANGE` of 2 KB is 40,000
commands, about two seconds). `results/long-runs.txt` runs them longer,
3 rounds, the three builds alternating (200,000 `LRANGE` at p16, 6M pushes
of 100 B):

| row | 1.2.2 | master | branch | branch / 1.2.2 | branch / master |
|---|---|---|---|---|---|
| LPUSH 100 B p16 | 1,562k (1,552-1,565), 2.34 us | 1,604k (1,590-1,620), 2.37 us | 1,586k (1,563-1,587), 2.40 us | +1.5 % | -1.1 % |
| RPUSH 100 B p16 | 1,586k (1,553-1,593), 2.44 us | 1,517k (1,503-1,529), 2.59 us | 1,492k (1,491-1,500), 2.63 us | -5.9 % | -1.6 % |
| LRANGE 2048 B p16 | 19k (19-22), 206.45 us | 18k (18-19), 221.10 us | 18k (18-19), 226.80 us | -9.0 % | -2.5 % |
| LRANGE 2048 B p1 | 27k (27-28), 146.25 us | 33k (33-33), 122.14 us | 33k (33-33), 122.14 us | +19.7 % | +0.0 % |
| LINDEX 2048 B p16 | 1,185k (1,156-1,201), 3.38 us | 1,188k (1,184-1,201), 3.37 us | 1,197k (1,195-1,203), 3.35 us | +1.1 % | +0.8 % |
| LPUSH 2048 B p1 | 311k (309-318), 12.74 us | 324k (323-325), 12.25 us | 318k (316-319), 12.45 us | +2.3 % | -1.6 % |

`LRANGE` of 2 KB at p16 is network-bound: three quarters of the server's
CPU is in the kernel, sending 200 KB a reply.

Memory, `used_memory` per key of 100,000 lists of 10 elements:

| | 1.2.2 | master | branch |
|---|---|---|---|
| 10 x 100 B | 1,475 | 1,139 | 1,139 |
| 10 x 2048 B | 20,915 | 20,915 | 20,755 |

Lists of 100 B elements stay in their chunks and are not touched by this
change. A 2 KB element takes a 2,048-byte block and 16 bytes in the list
(pointer and length); it took a 2,064-byte allocation (the `Arc` counts and
the bytes) and 16 bytes in the list.
