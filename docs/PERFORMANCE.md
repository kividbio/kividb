# Performance

<a href="../assets/benchmarks/1.3.0/kividb-1.3.0-benchmarks.mp4">
  <img src="../assets/benchmarks/1.3.0/kividb-1.3.0-benchmarks.webp" alt="KiviDB 1.3.0 against Garnet, Dragonfly, Redis and Valkey, and against 1.2.2: throughput and latency on bare metal, data types, memory, vector search and ingest, and slot migration" width="720">
</a>

*KiviDB 1.3.0 against Garnet, Dragonfly, Redis and Valkey, and against 1.2.2. Click for the full-resolution video.*

- [Bare metal](#bare-metal)
- [1.3.0 on Azure VMs](#130-on-azure-vms)
- [What 1.3.0 changed](#what-130-changed)
- [The 1.2.0 suite, on Azure VMs](#the-120-suite-on-azure-vms)
- [Memory of small sets](#memory-of-small-sets)
- [Memory of small hashes](#memory-of-small-hashes)
- [Memory of JSON documents](#memory-of-json-documents)
- [Memory of small HyperLogLogs](#memory-of-small-hyperloglogs)
- [Worker threads](#worker-threads)
- [Worker CPU affinity](#worker-cpu-affinity)
- [Earlier runs](#earlier-runs)
- [Independent reviews](#independent-reviews)

## Bare metal

AWS Graviton3: the server on a `c7gn.metal` confined to 32 cores, the load generator on a
second `c7gn.metal` in the same placement group, one engine at a time, persistence off.
memtier_benchmark, 10 million keys of 100 bytes, 30 s a run; 300 connections pipelined,
1,200 without. KiviDB 1.3.0 and 1.2.2 (`--threads 32`) are the median of 12 rounds in
December 2026; Garnet, Dragonfly and Redis are the November 2026 session on the same
instance type, placement and commands.

| | KiviDB 1.3.0 | KiviDB 1.2.2 | Garnet 2.2.5 | Dragonfly 2.0.2 | Redis 8.10.3 |
|---|---:|---:|---:|---:|---:|
| `GET`, pipeline 16 | 21.51M | **21.72M** | 20.51M | 9.01M | 2.39M |
| `SET`, pipeline 16 | 18.69M | 19.01M | **20.05M** | 8.28M | 1.97M |
| `GET`, no pipelining | **3.23M** | **3.23M** | 2.78M | 3.16M | 1.27M |
| `SET`, no pipelining | **3.37M** | 3.33M | 2.89M | 3.20M | 1.24M |
| p99, `GET` / `SET` at pipeline 16 | 0.36 / 0.45 ms | **0.36 / 0.42 ms** | 0.91 / 1.02 ms | 0.90 / 1.10 ms | 2.25 / 2.69 ms |

Pipelined, KiviDB 1.3.0 serves 9.0× Redis's GETs and 9.5× its SETs, and 2.4× and 2.3×
Dragonfly's. Garnet is a close second on `GET` and ahead on pipelined `SET`. Without
pipelining KiviDB and Dragonfly are level (those rows vary by 15% from round to round) and
ahead of Garnet. 1.3.0 and 1.2.2 are level: 1.3.0 reads 1.0% under 1.2.2 on pipelined `GET`
and 1.7% under on pipelined `SET`, where the rounds of each build spread over 5 to 7%.
With its default worker count (30 on 32 cores) 1.3.0 serves 21.04M GETs and 17.75M SETs a
second at pipeline 16. The harness, every round and the raw results:
[benchmarks/1.3.0/release-checks/baremetal](../benchmarks/1.3.0/release-checks/baremetal/README.md).

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/benchmarks/1.3.0/throughput-pipelined-dark.png">
  <img src="../assets/benchmarks/1.3.0/throughput-pipelined-light.png" alt="Throughput on bare metal at pipeline 16, GET and SET" width="720">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/benchmarks/1.3.0/latency-p99-pipelined-dark.png">
  <img src="../assets/benchmarks/1.3.0/latency-p99-pipelined-light.png" alt="p99 latency on bare metal at pipeline 16" width="720">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/benchmarks/1.3.0/throughput-unpipelined-dark.png">
  <img src="../assets/benchmarks/1.3.0/throughput-unpipelined-light.png" alt="Throughput on bare metal without pipelining, GET and SET" width="720">
</picture>

## 1.3.0 on Azure VMs

KiviDB 1.3.0 was measured in December 2026 against 1.2.2 on the same machines in the same
session, and against Redis 8.10, Valkey 9.1, Dragonfly 2.0 and Garnet 2.2 where a check ran
them. [benchmarks/1.3.0/REPORT.md](../benchmarks/1.3.0/REPORT.md) has every number and
comparison; [benchmarks/1.3.0/release-checks](../benchmarks/1.3.0/release-checks/README.md)
has the harnesses and raw results.

| | KiviDB 1.3.0 | KiviDB 1.2.2 | Best other | Redis |
|---|---|---|---|---|
| `GET` 100 B, pipeline 16, D32s_v5 (the network path is the limit) | 5.70M ops/s | 5.66M | Redis Cluster 6.01M | 1.47M |
| `SET` 100 B, pipeline 16, D32s_v5 (the network path is the limit) | 5.46M ops/s | 5.49M | Redis Cluster 5.94M | 1.14M |
| `GET` 100 B, no pipelining, D32s_v5 | 1.37M ops/s | 1.33M | Garnet 1.37M | 0.89M |
| `ZADD` 100 B, pipeline 16, D32ps_v5 | 4.09M ops/s | 3.75M | Dragonfly 3.08M | 185k |
| `HSET` 100 B, pipeline 16, D32ps_v5 | 6.63M ops/s | 6.34M | Dragonfly 4.26M | 876k |
| `INCR`, pipeline 16, D32ps_v5 | 8.42M ops/s | 8.04M | Dragonfly 5.14M | 1.70M |
| Memory, 100k sorted sets of 10 members of 100 B | 193 MiB | 217 MiB | Dragonfly 160 MiB | 250 MiB |
| Memory, 100k hashes of 10 fields of 2 KB | 2,080 MiB | 2,113 MiB | Valkey 2,492 MiB | 2,514 MiB |
| Bytes per key, 10M keys of 100 B | 143.5 | 143.5 | Dragonfly 133.8 | 178.0 |
| Load of a 30M x 1 KB snapshot | 85.6 s | 90.5 s | | |
| Filtered vector search (h-and-m), 100 clients, ef 128 | 4,499 q/s | 4,388 q/s | | |
| Vector search, glove-25, 100 clients, ef 128 | 50,698 q/s | 33,825 q/s | | |
| Vector ingest, dbpedia-1M (upload and index) | 163.7 s | 232.2 s | | |
| Memory held 45 s after deleting dbpedia-1M | 0.18 GiB | 10.61 GiB | | |
| Slot migration, longest hold of client writes, 1 GB of hashes | 4 ms | 67-69 ms | | |

Where KiviDB is behind: on the D32s_v5 VMs Redis Cluster (32 primaries) and Garnet serve more
at pipeline 16; Garnet is ahead on `MSET` of 10 keys; Dragonfly stores 100-byte string keys
and 100-byte sorted-set members in less memory, and Redis and Valkey store 100-byte hashes
in less; against 1.2.2, RSS per key is 4 to 6% higher in the first million keys and the
slowest write during `BGREWRITEAOF` is longer (272 ms against 225 ms).
[Section 9 of the report](../benchmarks/1.3.0/REPORT.md#9-where-kividb-is-behind) lists every
such row. These are cloud VMs, so absolute numbers are lower than on the
[bare metal](#bare-metal) above.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/benchmarks/1.3.0/data-types-dark.png">
  <img src="../assets/benchmarks/1.3.0/data-types-light.png" alt="HSET, ZADD and INCR at pipeline 16 against Dragonfly, Valkey and Redis" width="720">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/benchmarks/1.3.0/collection-memory-dark.png">
  <img src="../assets/benchmarks/1.3.0/collection-memory-light.png" alt="Memory of 100,000 collections of ten 2 KB members" width="720">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/benchmarks/1.3.0/small-sorted-sets-dark.png">
  <img src="../assets/benchmarks/1.3.0/small-sorted-sets-light.png" alt="Bytes a member in sorted sets of 100 members" width="720">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/benchmarks/1.3.0/vector-qps-recall-dark.png">
  <img src="../assets/benchmarks/1.3.0/vector-qps-recall-light.png" alt="Vector search: queries per second against recall, 1.3.0 and 1.2.2" width="720">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/benchmarks/1.3.0/vector-ingest-dark.png">
  <img src="../assets/benchmarks/1.3.0/vector-ingest-light.png" alt="Vector ingest and index build, 1.3.0 and 1.2.2" width="720">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/benchmarks/1.3.0/vector-memory-returned-dark.png">
  <img src="../assets/benchmarks/1.3.0/vector-memory-returned-light.png" alt="Memory held after deleting one million vectors" width="720">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/benchmarks/1.3.0/migration-write-hold-dark.png">
  <img src="../assets/benchmarks/1.3.0/migration-write-hold-light.png" alt="Slot migration: longest hold of client writes" width="720">
</picture>

## What 1.3.0 changed

Every gain in 1.3.0 that has a regression suite, with the values the suite recorded:
[benchmarks/1.3.0/regressions/](../benchmarks/1.3.0/regressions/README.md) runs the 1.2.2
release binary, the build under test and Redis 8.10.2 on the same VM, one server at a time,
and `baseline.json` there holds every value below with its date, VM size and commit. The
"suite" column is the folder that measures the row again (`run-all.sh`, in that README). All
rows are from an Azure D4s_v5, except the three of `04-long-commands`, from a D8s_v5.

| What was measured | 1.2.2 | 1.3.0 | Redis 8.10.2 | Suite |
|---|---:|---:|---:|---|
| `redis-cli` 7.0.15 `--cluster reshard` of 1,000 slots (183,100 keys; 3 masters, 3M keys) | 381.8 s | 25.3 s | 7.1 s | `13-cluster-reshard` (#294) |
| Connections each other master received for 2,000 `FT.SEARCH` calls (3-master cluster) | 2,000 | 1 | n/a | `12-search-fanout` (#723) |
| Connections the target received for 2,000 `MIGRATE`s | 2,000 | 1 | 1 | `11-migrate-conns` (#726) |
| Stream memory, one field, 1M entries (`used_memory` an entry) | 158.4 B | 6.2 B | 13.1 B | `05-stream-memory` (#683) |
| Stream memory, five fields with shared names, 200,000 entries | 478.4 B | 14.7 B | 26.2 B | `05-stream-memory` |
| Stream memory, five fields with unique names | 478.4 B | 54.0 B | 75.4 B | `05-stream-memory` |
| Stream memory, one field with a 200-byte value | 350.9 B | 216.5 B | 216.3 B | `05-stream-memory` |
| Process RSS, 1M one-field stream entries | 195.8 MiB | 20.7 MiB | 25.4 MiB | `05-stream-memory` |
| `XINFO CONSUMERS`, 200,000 pending over 50 consumers | 65.2 ms | 0.40 ms | 0.36 ms | `06-stream-consumers` (#637) |
| `XADD` to a stream whose `XINFO CONSUMERS` is polled every 50 ms | 42,800/s | 117,400/s | 144,100/s | `06-stream-consumers` |
| Full `SCAN 0 MATCH schedule:* COUNT 1000`, 2,002,000 keys | 1,672 ms | 406 ms | 571 ms | `01-scan-match` (#751) |
| Full `SCAN 0 COUNT 1000`, same keys | 3,616 ms | 2,180 ms | 2,213 ms | `01-scan-match` |
| Longest `PING` on another connection while 8M keys are loaded (Tokio) | 112.1 ms | 9.7 ms | 8.2 ms | `02-growth-ping` (#752) |
| Longest `PING` while 17.5M keys with `EX` are loaded | 160.5 ms | 17.0 ms | 12.2 ms | `02-growth-ping`, `FULL=1` |
| Longest `PING` on another connection during `KEYS` over 2M keys (Tokio) | 129.3 ms | 0.4 ms | 210.6 ms | `04-long-commands` (#754) |
| Longest `PING` during `SCAN … COUNT 2000000` (Tokio) | 269.9 ms | 0.5 ms | 468.6 ms | `04-long-commands` |
| Longest `PING` during `DEL` of a 3M-field hash (Tokio) | 130.6 ms | 0.8 ms | 340.4 ms | `04-long-commands` |
| Another client's `PING` during a `SAVE` of 1.5M keys (Tokio, `--threads 1`) | 333.3 ms | 1.5 ms | 501.4 ms | `07-save-ping` (#605) |
| RSS 1.5 s after `DEL` of a 3M-field hash | 196.4 MiB | 13.6 MiB | 75.8 MiB (19.5 after 15 s) | `03-give-back` (#753) |
| RSS 1.5 s after `HDEL` of 1M fields | 74.1 MiB | 13.6 MiB | 39.3 MiB (13.6 after 15 s) | `03-give-back` |
| `FT.INFO` of a 1,000-document index beside 5.4M other keys | 116.3 ms | 0.12 ms | not measured | `08-ft-info` (#590) |
| `SET`s a second beside 4 clients polling `FT.INFO` | 113 | 47,430 | not measured | `08-ft-info` |
| Vector set memory, 768 dimensions, 50,000 vectors, `Q8` (bytes a vector, with the HNSW graph) | 3,168 (stored f32) | 1,255 | 1,526 | `09-vector-sets` (#697, #710) |
| The same, `BIN` | 3,168 (stored f32) | 551.9 | 854.2 | `09-vector-sets` |
| `VSIM` queries a second, 768 dimensions, 10,000 vectors, `Q8` | 921 | 11,880 | 7,461 | `09-vector-sets` |
| RedisVL 0.32.0 checks passed | 59 of 67 | 67 of 67 | 67 of 67 (8.10.3, [REPORT.md](../benchmarks/redisvl-compat/REPORT.md)) | `10-redisvl` (#767) |

"n/a": Redis has no cluster-wide search to compare with. "Not measured": the suite does not
run Redis for that row.

What these gains cost, as the same suites and the pull requests recorded it:

| Cost | 1.2.2 | 1.3.0 | Where |
|---|---:|---:|---|
| `XRANGE … COUNT 10` over five-field entries, requests a second | 89,960 | 86,380 | `05-stream-memory`, D4s_v5 |
| `XRANGE` of one ID, requests a second | 485,400 | 443,300 | `05-stream-memory`, D4s_v5 |
| Stream reads, instructions a command (callgrind): `XDEL`, `XRANGE … COUNT 1`, `XRANGE … COUNT 10` with one and five fields, `XREAD COUNT 10` | | +3.7%, +3.4%, +5.7%, +7.4%, +5.8% | [#683](https://github.com/kividbio/kividb/pull/683), Linux aarch64 |
| Load of 3.2 million out-of-order stream entries (a crafted payload) | 0.82 s | 2.0 s | #683, Apple Silicon laptop |
| `used_memory` per pending stream entry | 115.9 B | 122.3 B | `06-stream-consumers`, D4s_v5 |
| Instructions per `string.format` call in a script | | +201 to +368 | [#768](https://github.com/kividbio/kividb/pull/768), D4s_v5 |
| `EVALSHA` of a script of 20 `string.format` calls (`redis-benchmark -c 50`) | 60.0k/s | 57.4k/s | #768, D4s_v5 |
| Bytes per document of an index of vectors alone | 474.5 | 494.1 | `08-ft-info`, D4s_v5 |
| `HSET` of a new document into an index of vectors alone, requests a second | 110,900 | 107,800 | `08-ft-info`, D4s_v5 |
| `GET`/`SET` instructions a command on a standalone server (callgrind) | | within 0.1% | [#724](https://github.com/kividbio/kividb/pull/724), D4s_v5 |

## The 1.2.0 suite, on Azure VMs

KiviDB 1.2.0 was measured in November 2026 on Azure VMs against Redis 8.10, Redis Cluster,
Valkey 9.1, Dragonfly 2.0, Garnet 2.2 and kvrocks 2.17, each on the same machines in the same
hour, with p50/p99/p99.9 latency from two load generators.
[benchmarks/1.2.0/REPORT.md](../benchmarks/1.2.0/REPORT.md) has every number and comparison;
[benchmarks/1.2.0](../benchmarks/1.2.0/README.md) has the harnesses, raw results and charts.

| | KiviDB 1.2.0 | Best other | Redis 8.10 |
|---|---|---|---|
| `GET` 100 B, pipeline 16 | 10.45M ops/s | Garnet 10.69M | 1.41M |
| `SET` 100 B, pipeline 16 | 7.94M ops/s | Garnet 9.83M | 1.25M |
| `MSET` of 10 keys | 569K commands/s | Garnet 800K | 144K |
| Lists, hashes, sets, sorted sets, counters, pipeline 16 | 4.2-6.6M ops/s | Redis Cluster (16 shards): level, ahead on `HSET` and `INCR` | 3.7-6.0x less |
| Bytes per key, 100 B values, 50M keys | 140.7 | Dragonfly 141.5 | 174.4 |
| Memory added by `BGSAVE`, 30M keys of 1 KB under writes | +10% | Dragonfly +0.4% | +89% |
| Filtered vector search, 100 clients | 4,478 q/s | Dragonfly 811 | 1,802 |
| Cache hit rate ([#202](https://github.com/kividbio/kividb/issues/202)) | 60.96% | | 60.78% |

Where KiviDB loses: Garnet is faster on `SET` at pipeline 16 and on `MSET`; Redis Cluster on
`HSET` and `INCR`; Dragonfly uses less memory per vector, during a snapshot, and for ASCII
values; Redis ingests vectors faster and serves 3-9% more cache reads a second. These are
cloud VMs, so absolute numbers are lower than on the [bare metal](#bare-metal) above.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/benchmarks/1.2.0/throughput-pipelined-dark.png">
  <img src="../assets/benchmarks/1.2.0/throughput-pipelined-light.png" alt="Throughput at pipeline 16, GET and SET, 100-byte values" width="720">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/benchmarks/1.2.0/throughput-unpipelined-dark.png">
  <img src="../assets/benchmarks/1.2.0/throughput-unpipelined-light.png" alt="Throughput without pipelining, GET and SET" width="720">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/benchmarks/1.2.0/latency-p99-pipelined-dark.png">
  <img src="../assets/benchmarks/1.2.0/latency-p99-pipelined-light.png" alt="p99 latency at pipeline 16" width="720">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/benchmarks/1.2.0/mset-dark.png">
  <img src="../assets/benchmarks/1.2.0/mset-light.png" alt="MSET of 10 keys" width="720">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/benchmarks/1.2.0/memory-per-key-dark.png">
  <img src="../assets/benchmarks/1.2.0/memory-per-key-light.png" alt="Memory per key, 50M keys of 100 bytes" width="720">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/benchmarks/1.2.0/snapshot-memory-dark.png">
  <img src="../assets/benchmarks/1.2.0/snapshot-memory-light.png" alt="Memory added by BGSAVE under writes" width="720">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/benchmarks/1.2.0/vector-qps-recall-dark.png">
  <img src="../assets/benchmarks/1.2.0/vector-qps-recall-light.png" alt="Vector search: queries per second against recall" width="720">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/benchmarks/1.2.0/vector-filtered-dark.png">
  <img src="../assets/benchmarks/1.2.0/vector-filtered-light.png" alt="Filtered vector search, 100 clients" width="720">
</picture>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../assets/benchmarks/1.2.0/vector-ingest-dark.png">
  <img src="../assets/benchmarks/1.2.0/vector-ingest-light.png" alt="Vector ingest and index build" width="720">
</picture>

## Memory of small sets

Since 1.3.0 a small set is kept in one block (`listpack` in `OBJECT ENCODING`:
up to 128 members of up to 64 bytes) or, when its members are integers, as a
sorted array (`intset`: up to 512), where 1.2 kept every set as a hash table
with an allocation per member (#297). Bytes of `used_memory` a member, 3M
members in sets of each size, 14-byte members (`membr:00000001`) or the
integers 0 to n-1, on an Azure `Standard_D4s_v5`:

| members a set | 1.2.2 strings | 1.3.0 strings | Redis 8.10.2 strings | 1.2.2 integers | 1.3.0 integers | Redis 8.10.2 integers |
|---:|---:|---:|---:|---:|---:|---:|
| 10 | 76.0 | 34.6 | 25.8 | 68.0 | 17.6 | 9.8 |
| 100 | 55.5 | 20.4 | 18.5 | 47.5 | 3.8 | 2.8 |
| 1,000 | 67.0 | 67.0 | 30.0 | 59.0 | 59.0 | 22.3 |
| 100,000 | 54.3 | 54.3 | 36.8 | 46.3 | 46.3 | 28.8 |

What is left over Redis at 10 members is mostly the key's own: an entry and
the set's header, about 150 bytes a key. Sets of more
than 128 members (512 integers) are tables as before; making those smaller is
the next step of #297. Suite `17-set-memory` of
[the regression suite](../benchmarks/1.3.0/regressions/README.md) measures
this table again and fails a build that loses it.

## Memory of small hashes

Since 1.3.0 a small hash is kept in one block, its fields and values end to
end (`listpack` in `OBJECT ENCODING`, `listpackex` once a field has a TTL: up
to 512 fields, no field or value longer than 64 bytes), where 1.2 kept every
hash as a table with two allocations per field. Bytes of `used_memory` a
field, 3M fields in hashes of each size, 14-byte fields (`field:00000001`)
with 32-byte values, on an Azure `Standard_D4s_v5`:

| fields a hash | 1.2.2 | 1.3.0 | Redis 8.10.2 |
|---:|---:|---:|---:|
| 10 | 162.8 | 71.8 | 57.8 |
| 100 | 129.2 | 55.8 | 51.7 |
| 1,000 | 166.6 | 166.6 | 70.1 |
| 100,000 | 128.8 | 128.8 | 76.8 |
| 3,000,000 | 133.3 | 133.3 | 77.9 |

As for sets, what is left over Redis at 10 fields is mostly the key's own
entry and the hash's header. Hashes past the block's limits are tables as
before. Suite `19-hash-memory` of
[the regression suite](../benchmarks/1.3.0/regressions/README.md) measures
this again (with and without field TTLs) and fails a build that loses it.

## Memory of lists

Since 1.3.0 a list's elements lie end to end in chunks of up to 64, each
element between two copies of its length (one byte each for an element
shorter than 128 bytes, two otherwise), where 1.2 kept a slot, a shared
header and an allocation of its own for every element. Bytes of
`used_memory` an element, 1M elements of 32 bytes in lists of each size (3M
in one list), on an Azure `Standard_D4s_v5`:

| elements a list | 1.2.2 | 1.3.0 | Redis 8.10.2 |
|---:|---:|---:|---:|
| 10 | 75.6 | 46.4 | 44.0 |
| 100 | 65.2 | 36.4 | 36.4 |
| 1,000 | 64.1 | 34.7 | 34.6 |
| 100,000 | 68.5 | 34.7 | 34.3 |
| 3,000,000 | 69.8 | 34.7 | 34.3 |

Short elements, which queues hold (job ids), gain most: six-byte ids take
8.7 bytes an element in lists of 100,000 (1.2.2: 44.5; Redis 8.10.2, which
keeps such numbers as integers: 5.0), and BullMQ's wait list of 200,000 ids
8.1 (1.2.2: 45.0; Redis: 5.0). A queue's churn (ten full rotations) leaves
it as compact as a bulk load, and a list drained to a tenth gives back the
room it kept for the rest (9.3 bytes an element left, where 1.2.2 kept 192).

A timeline keeps short lists the way Misskey's does (#1022): one list a user,
300 ten-byte ids, `LPUSH` and `LTRIM key 0 299`. 10,000 such lists, bytes of
`used_memory` and of RSS an element, on an Azure `Standard_D4s_v5`, the
default build (glibc) and Redis 8.10.2, one run through the regression suite:

| | 1.2.2 | 1.3.0 | Redis 8.10.2 |
|---|---:|---:|---:|
| loaded by `RPUSH`, one element a command | 59.7 / 76.1 | 13.8 / 14.1 | 13.9 / 14.3 |
| loaded by one `RPUSH` of 300 a list | 48.4 / 64.5 | 13.3 / 13.5 | 13.9 / 14.4 |
| after 3,000 `LPUSH` + `LTRIM` each | 64.4 / 96.6 | 13.8 / 16.7 | 13.9 / 14.4 |
| 32-byte elements, one `RPUSH` of 300 a list | 64.4 / 80.5 | 35.2 / 35.6 | 34.8 / 35.6 |
| 64-byte elements, one `RPUSH` of 300 a list | 96.4 / 112.5 | 67.3 / 69.6 | 69.0 / 70.6 |
| lists of 30 ten-byte elements | 53.0 / 71.3 | 17.3 / 18.2 | 14.8 / 15.1 |

A list's chunks are blocks of slabs of their own size classes (the entry
pool's sizes up to 4 KiB, then 128 bytes apart up to 8 KiB; a full chunk of
elements of 127 bytes or more is the system allocator's). A slab takes back
a block freed on any thread, is handed to any thread once it has room, and
goes back to the system once it is empty. That is what a timeline needs:
it gives up a chunk at its tail and opens one at its head every 64 pushes,
and with the chunks in the system allocator the new chunk came from the
arena of the thread that ran the push while the old one went back to the
arena of the thread that loaded the list, between the list's other blocks:
glibc kept 27.0 bytes an element resident there after the timeline above
(1.9x Redis; its loading arena held 41 MB with 37 MB of it free in 19,915
pieces, and `malloc_trim` gave none of it back), mimalloc 18.4 to 19.7. In slabs the
timeline holds 16.7 bytes an element on the default build and 16.9 on the
`lua,tls` builds, against Redis 8.12's 14.5, in `used_memory` 13.8 (14.2
before, Redis 13.9). 64-byte elements loaded one a command: 68.6 / 71.2
(default build) and 68.6 / 71.4 (`lua,tls`), where they were 71.5 / 72.0 and
71.5 / 90.4, against Redis's 69.0 / 70.7. The same timeline with 64-byte
elements: 70.6 / 88.1 (it was 70.7 / 98.4 to 106.1; Redis 69.0 / 77.8 to
88.9, two runs).

A chunk opened at either end gets room for a quarter of the full chunk
beside it and grows by a quarter: through several sizes, each a slab class
whose blocks other chunks growing take again. Each thread keeps one partly
used 64 KiB slab for each chunk size it has used, whose free blocks go to
its next chunks of that size. A list of 200 ten-byte
elements (100,000 of them, one `RPUSH` each) takes 2,660 bytes of
`used_memory`, and 2,948 after one `LPUSH` (2,700 and 3,596 when the chunk
opened at the front held a whole chunk's room). Suite
`52-small-lists-memory` of the regression suite measures this again, and
fails a build whose timeline holds more than 1.4x Redis's RSS.

At 10 elements most of what is left over Redis is the key's own: its entry
and the list's header. A list that has had an element longer than 1,024
bytes keeps its elements apart, as 1.2 did, and takes what 1.2 took. Suite
`21-list-memory` of
[the regression suite](../benchmarks/1.3.0/regressions/README.md) measures
this table again (1M elements, 10 to 100,000 a list) and fails a build that
loses it.

## Memory of small sorted sets

Since 1.3.0 a sorted set of up to 128 members of up to 64 bytes is kept in
one block, its entries in order by score and then by member, each score as
its integer in one to eight bytes where it is one (`listpack` in
`OBJECT ENCODING`), where 1.2 kept every sorted set as a hash table and a
tree holding a shared copy of each member. Bytes of `used_memory` a member,
1M members in sets of each size, 14-byte members (`membr:00000001`), on an
Azure `Standard_D4s_v5`:

| members a set | 1.2.2 whole scores | 1.3.0 whole scores | Redis 8.10.2 whole scores | 1.2.2 fractions | 1.3.0 fractions | Redis 8.10.2 fractions |
|---:|---:|---:|---:|---:|---:|---:|
| 10 | 118.8 | 29.6 | 24.8 | 118.8 | 37.6 | 28.0 |
| 100 | 116.4 | 19.3 | 21.0 | 116.4 | 27.3 | 26.2 |
| 128 | 131.7 | 19.0 | 20.4 | 131.7 | 27.0 | 24.4 |
| 129 | 130.9 | 79.1 | 79.1 | 130.9 | 79.1 | 78.8 |
| 1,000 | 132.5 | 76.4 | 68.0 | 132.5 | 76.4 | 68.0 |
| 100,000 | 113.7 | 72.1 | 74.2 | 113.7 | 72.1 | 74.2 |
| 3,000,000 | 115.9 | 71.9 | 75.2 | 115.9 | 71.9 | 75.2 |

Measured a key at a time as #297 measured it (100,000 sets of 10 members of
8 bytes, scores 0 to 9): 274 bytes of RSS a key (1.2.2: 1,249; Redis: 186),
236 of `used_memory` (1,108; 176). What is left over Redis is mostly the
key's own entry and the set's header. The rows from 129 members on are
from an Azure `Standard_D8s_v5` (suite 31's recorded run, one set each of
100,000 and 3,000,000): past 128 members a sorted set is a table of
members, each member and its score in one block of the collections' pool,
and an index of their order (a B+tree of up to 32 members a leaf that
counts the members under each node, so a rank is one walk down) that holds
each member as the address of its block. Of the bytes a member at
3,000,000 (16-byte members), the table takes 45.7; the index, its nodes as
allocated (measured at 100,000 members; the bytes a member do not depend
on the member's length), takes 20.3 when members come in order one `ZADD`
at a time, 25.8 at random and 17.6 for a set built whole (a load,
`RESTORE`), and 32.7 / 30.1 / 35.2 once every other member of those is
removed; see `benchmarks/1.3.0/large-zsets`. Suite
`31-zset-memory` of
[the regression suite](../benchmarks/1.3.0/regressions/README.md) measures
the table again and fails a build that loses it.

## Memory of JSON documents

Since 1.3.0 a JSON document is a tree of 32-byte nodes (72 in 1.2, whose
every number and string took the size of an object's member table), and an
array of 8 or more numbers, all integers or all floats, is one buffer of
them: 8 bytes an element, 4 for floats that are exactly `float32` values,
which is what an embedding written as doubles is. Replies, snapshots and
replication are the same as before
([#1001](https://github.com/kividbio/kividb/issues/1001)). 5,000
documents of langgraph-redis's and spring-ai's shape (a 1,536-float
embedding, about 30 KB of text, and five short fields), bytes a document,
on an Azure `Standard_D4s_v5`:

| | 1.2.2 | 1.3.0 | Redis 8.10.2 |
|---|---:|---:|---:|
| `used_memory`, no index | 111,651 | **6,993** | 19,779 |
| `used_memory`, FLAT vector index `ON JSON` | 118,385 | **13,539** | 27,651 |
| `used_memory`, HNSW vector index `ON JSON` | 118,798 | **13,954** | 27,967 |
| RSS, no index | 112,085 | **7,414** | 16,550 |
| `MEMORY USAGE` of a document | 30,627 | 6,992 | 16,352 |

`MEMORY USAGE` of a JSON key counts the tree it holds (1.2 counted the
length of its text). The index's own copy of each vector (6 KB of
`float32`s) is the difference between the rows with an index and the one
without. Commands on documents cost fewer instructions: `JSON.SET` of such
a document 18 % fewer, `JSON.GET` 13 %, into a FLAT index 17 %; of a small
document of seven members `JSON.SET` 28 % and `JSON.GET` 54 % fewer
(`scripts/perf/run.sh` with `WORKLOADS=json`). Suite
`45-json-embedding-memory` of
[the regression suite](../benchmarks/1.3.0/regressions/README.md) measures
it again and fails a build that loses it, or prints a number otherwise.

## Memory of small HyperLogLogs

Under `hll-write-format redis-sparse` a small HyperLogLog is kept in Redis's
sparse encoding, as Redis keeps it, where `legacy` and `redis` write every
one dense, 12,304 bytes
([PERSISTENCE.md](PERSISTENCE.md#hyperloglogs-and-hll-write-format)). Bytes
of `used_memory` a key, 10,000 HyperLogLogs of each size made by one `PFADD`
each, a fresh server for every run, medians of three runs (KiviDB's differed
by at most 0.01 byte, Redis's by at most 11). Measured in Linux containers on
an Apple M3 Pro (arm64), not on the reference VM: KiviDB with glibc's
allocator, Redis 8.10.3 built with jemalloc (its default) and with libc.

| elements an HLL | encoding | `STRLEN` | `legacy` | `redis-sparse` | Redis, jemalloc | Redis, libc |
|---:|---|---:|---:|---:|---:|---:|
| 1 | sparse | 21 | 12,547 | **67** | 102 | 121 |
| 10 | sparse | 48 | 12,546 | **98** | 154 | 121 |
| 100 | sparse | 283 | 12,546 | **334** | 512 | 569 |
| 300 | sparse | 695 | 12,546 | **754** | 865 | 876 |
| 1,000 | sparse | 1,899 | 12,546 | **1,957** | 2,597 | 2,114 |
| 1,500 | sparse | 2,721 | 12,546 | **2,792** | 3,126 | 3,019 |
| 5,000 | dense | 12,304 | 12,543 | 12,543 | 14,390 | 12,378 |

`STRLEN` is the average value, the bytes Redis writes, and Redis keeps the
same encoding at each size. KiviDB counts its own `used_memory`, so it is the
same with mimalloc (the `lua,tls` build); Redis's comes from its allocator.
RSS depends on the allocator, so here it is apart, bytes a key:

| elements an HLL | `legacy` | `redis-sparse`, glibc | `redis-sparse`, mimalloc | Redis, jemalloc | Redis, libc |
|---:|---:|---:|---:|---:|---:|
| 1 | 12,769 | 144 | 122 | 66 | 131 |
| 10 | 12,776 | 170 | 148 | 79 | 131 |
| 100 | 12,769 | 414 | 401 | 446 | 603 |
| 1,000 | 12,769 | 2,054 | 2,066 | 2,543 | 2,556 |
| 5,000 | 12,795 | 12,654 | 12,669 | 14,405 | 13,998 |

Suite `65-hll-memory` of
[the regression suite](../benchmarks/1.3.0/regressions/README.md) measures
the 1, 10 and 100-element rows again and fails a build that loses them.
Recorded on a `Standard_D4s_v5` (x86-64), bytes of `used_memory` a key, each
key made by one `PFADD`:

| elements an HLL | `STRLEN` | `redis-sparse` | Redis 8.10.2 | KiviDB 1.2.2, dense |
|---:|---:|---:|---:|---:|
| 1 | 21 | **66** | 98 | 12,375 |
| 10 | 48 | **98** | 150 | 12,375 |
| 100 | 289 | **334** | 509 | 12,375 |

A sparse value costs more to write. It is edited opcode by opcode, as in
Redis, and each element finds its register from the start of the value, so
a `PFADD` of many elements to a large sparse value costs much more than one
to a dense value. Instructions a command (the `-S` rows of
`WORKLOADS=hll scripts/perf/run.sh`, fat LTO, `EXEC=1`: what
`execute_command` costs):
`redis-sparse` against the same commands on a build without it, which writes
`redis`:

| command | `redis` | `redis-sparse` |
|---|---:|---:|
| `PFADD` of 1 new element, 10-element HLL | 8,065 | 7,569 |
| `PFADD` of 1 new element, 1,000-element HLL | 8,037 | 63,820 |
| `PFADD` of 1 element already there, 100-element HLL | 5,439 | 10,861 |
| `PFADD` of 100 elements, 100-element HLL | 25,396 | 339,623 |
| `PFADD` of 1,000 elements, 100-element HLL | 142,131 | 10,360,057 |
| the `PFADD` that turns the value dense | 142,029 | 14,602,896 |
| `PFCOUNT`, count not cached, 100 elements | 286,202 | 14,350 |
| `PFCOUNT`, count cached | 4,363 | 7,620 |
| `PFMERGE` of two 100-element HLLs | 799,100 | 1,970,607 |
| `PFMERGE` of a 100-element HLL and a dense one | 945,108 | 955,404 |

A cached count costs more on a sparse value because the value is checked
opcode by opcode before its count is read, so that a corrupt one is
refused rather than counted.

`PFMERGE` and `PFCOUNT` of several keys are slower than Redis's, whichever
way the values are kept. On the same VM, one server thread, two source keys
of each size, commands a second:

| elements a source | `PFMERGE`, `redis-sparse` | `PFMERGE`, dense | `PFMERGE`, Redis 8.10.2 |
|---:|---:|---:|---:|
| 10 | 8,500 | 12,000 | 105,000 |
| 100 | 8,300 | 11,800 | 20,000 |
| 1,000 | 9,300 | 10,900 | 93,000 |
| 100,000 | 9,800 | 9,700 | 160,000 |

`PFCOUNT` of two keys runs at 7,000 to 11,000 a second against Redis's
65,000 to 98,000.

Redis does the same work for sparse values, on its one thread. In
wall-clock runs on one machine (macOS, so indicative only; medians of
three), `PFADD`s of 100 and 1,000 elements to 10,000 sparse values of 100
ran at these rates:

| | 4 clients, no pipelining | 50 clients, 16 commands a pipeline |
|---|---|---|
| against Redis's | 1.7 and 2.6 times | 2.7 and 2.8 times |
| against the same writes to dense values | 0.70 and 0.15 times | 0.33 and 0.26 times |

`PFMERGE` of two sparse values was 26 % and 40 % slower than Redis's in the
two modes. With a dense source the result is dense, and the merge runs at
the rate KiviDB already had, which is 4 and 17 times slower than Redis's.

`PFADD` computes the new value outside the shard's lock and puts it in if
the key has not changed meanwhile; if it has, it computes again under the
lock. With the default limit a busy key soon turns dense, and from then on
the recompute is rare (at most 0.5 % of writes, 16 clients on one key) and
short. A high limit keeps large values sparse: with
`hll-sparse-max-bytes 16000` and the same 16 clients adding 100 or 1,000
elements a write, 67 % and 73 % of writes computed again under the lock,
holding it 0.4 and 4 ms on average (10.9 ms at most), and a `GET` of another
key in the same shard waited for it (p99 5.5 and 51 ms, against 1.2 and
10 ms in another shard). Redis, at the same limit, makes every client wait
for that work (`GET` p99 6.9 and 55 ms).

## Snapshot size

Since 1.3.0 a snapshot can be written compressed (`rdbcompression yes`,
off by default in 1.3 so that a rollback to 1.2 works; see
[PERSISTENCE.md](PERSISTENCE.md#compressed-snapshots)): the
same image, in blocks of 256 KiB compressed with zstd level 1 off the
serving threads. On an Azure `Standard_D4s_v5`, the server on 2 CPUs, the file
on tmpfs (the save on the VM's disk in its own row):

| dataset | 1.2.2 (and 1.3.0 by default) | 1.3.0, `rdbcompression yes` | Redis 8.10.2 |
|---|---:|---:|---:|
| 6M strings of 150 B ([#879](https://github.com/kividbio/kividb/issues/879)), file | 1,007 MB | 32.7 MB | 142.9 MB |
| the same, `SAVE` to the VM's disk | 6.2 s | 2.0 s | 6.4 s |
| the same, master memory during a full sync | +1,055 MB | +99 MB | |
| 6M text strings of 16-64 B, file | 359 MB | 131 MB | 308 MB |
| 6M random strings of 16-64 B, file | 359 MB | 305 MB | 323 MB |
| 1M hashes and 600k sets, sorted sets and lists, file | 490 MB | 206 MB | 392 MB |

Compressing costs CPU on the saving threads: a save to tmpfs of the text
strings takes 2.0 s instead of 1.2 s, and loading takes up to 1.1 s more.
`rdbcompression no`, the default, writes the plain image, as 1.2 did. Suite
`24-snapshot-size` of
[the regression suite](../benchmarks/1.3.0/regressions/README.md) measures
the first and last datasets again (snapshot size, save and load time against
1.2.2 and Redis, with the default and with `yes`) and fails a build that
loses it.

## Script call cost

What one short script call costs the server ([#901](https://github.com/kividbio/kividb/issues/901)),
measured in November 2026 on one Azure `Standard_D8s_v5`: the server on 2 CPUs
(`taskset`), the `lua,tls` build of each tree made by rustc 1.100.0 with the release
profile (fat LTO, one codegen unit), Redis 8.10.2 with its defaults, and a Go client (64
connections, one command at a time, go-redis) on the other 6 CPUs, 10 s after 3 s of
warm-up. CPU per call is the server's user + system time over the calls it counted. The
scripts:

- **Tyk**: Tyk 5.16's sliding-log rate limiter: `ZREMRANGEBYSCORE`, `ZCARD`, `ZADD`,
  `EXPIRE` on one of 5,000 keys of about 144 members, a 3-element reply.
- **lock**: `SET lock token PX 30000`, then the compare-and-delete release of
  [#880](https://github.com/kividbio/kividb/issues/880); both commands are in the row.
- **return 1**: `return 1`, no keys.
- **centrifuge history / add**: centrifuge v0.40.1's `broker_history_list.lua` (2 keys) and
  `broker_history_add_list.lua` (3 keys, a `PUBLISH`), on one channel, as suite 25 runs them.
- **BullMQ add / move**: bullmq 5.81.5 from Node 22: `queue.add` of 1.8 KB jobs, 50 at a time
  (`addStandardJob`), then a worker of concurrency 50 (`moveToFinished`, fetching the next
  job), 100,000 jobs. The Node client, not the server, is the limit here, so CPU per job is
  shown.

One worker (`--threads 1`, Redis being single-threaded anyway), CPU per call:

| script | 1.2.2 | master before | 1.3.0 | Redis 8.10.2 |
|---|---:|---:|---:|---:|
| Tyk | 15.6 µs | 16.1 µs | **13.4 µs** | 13.8 µs |
| lock (`SET` + script) | 15.3 µs | 16.2 µs | 15.3 µs | 13.7 µs |
| return 1 | 7.5 µs | 7.9 µs | 7.3 µs | 6.2 µs |
| centrifuge history | 14.2 µs | 14.3 µs | **10.1 µs** | 11.1 µs |
| centrifuge add | 14.9 µs | 15.5 µs | **12.4 µs** | 13.0 µs |

Two workers (`--threads 2`), calls a second (both CPUs are busy, so CPU per call would be
two CPUs over the rate, and is not shown; untagged scripts run one at a time,
[#880](https://github.com/kividbio/kividb/issues/880)):

| script | 1.2.2 | master before | 1.3.0 | Redis 8.10.2 |
|---|---:|---:|---:|---:|
| Tyk | 62.3k | 60.7k | **92.3k** | 72.6k |
| Tyk, key under a hash tag | 83.3k | 78.0k | **101.7k** | 69.5k |
| lock | 59.4k | 71.4k | **85.4k** | 72.8k |
| return 1 | 155.8k | 159.7k | **187.4k** | 161.3k |
| centrifuge history | 72.7k | 74.3k | **111.7k** | 89.5k |
| centrifuge add | 59.8k | 58.6k | **90.5k** | 77.1k |
| BullMQ add, CPU per job | 25.9 µs | 24.8 µs | **22.4 µs** | 24.0 µs |
| BullMQ move, CPU per job | 50.6 µs | 47.9 µs | **37.3 µs** | 42.0 µs |

Instructions per call, the whole server under callgrind (`--threads 1`, 20,000 calls
pipelined, `CMP=plain`; Redis measured as the difference of two whole runs):

| script | 1.2.2 | master before | 1.3.0 | Redis 8.10.2 |
|---|---:|---:|---:|---:|
| Tyk | 63,200 | 64,044 | **44,849** | 55,560 |
| Tyk, hash tag | 66,735 | 67,184 | **48,057** | 56,342 |
| lock (`SET` + script) | 31,928 | 31,864 | **25,286** | 35,723 |
| return 1 | 13,446 | 13,586 | **9,595** | 11,579 |
| return 1, hash tag | 15,729 | 15,660 | **11,598** | 13,840 |
| centrifuge history | 60,555 | 59,935 | **35,316** | 59,949 |
| centrifuge add | 75,064 | 75,268 | **53,947** | 77,539 |

What changed: a script's reply is written as RESP from Lua's stack into one buffer (it was
built value by value through mlua, with seven field lookups for every table), and a short
array is told from `{ok=...}`, `{err=...}` and the RESP3 shapes by walking it; a global
such as `redis` is found by a table lookup rather than a Lua call; `EVAL`, `EVALSHA` and
`FCALL` go straight to the script handler instead of past every command module; each
command a script calls is classified as a write once instead of five times, and its
replication feed is built only when an AOF, a replica, the backlog or a tap reads it;
`KEYS` and `ARGV` of at most 4 KB and at most 64 arguments in all are left for the next
script to replace instead of being swapped out after every call; one argument list for each `EVAL` and each `redis.call`; the
digest lookups use ahash; and a script handed to the script-runner thread takes its
connection's environment by reference count instead of copying it. Replies, errors,
replication and the AOF are as before.

Left: `return 1` and the lock row still cost 18 % and 11 % more than Redis on one worker, in the
path around the call (the connection loop and the script command's way to the VM) rather
than in the script: the call's own time (`usec_per_call`) is 0.42 µs against Redis's 0.67 for
`return 1`, and 6.4 against 7.4 µs for Tyk's. The count hook
behind `SCRIPT KILL` and `lua-time-limit` makes Lua 5.4 trace every instruction, 3-4 % of a
call. And an untagged script that meets another one running is queued, and run after it by
the thread running that one (see "Scripts that run alone, beside plain commands" below).

All of it was measured with a Go client (the scripts above, one command at a time per
connection), `/proc` for the server's CPU, `INFO commandstats` for the calls, and callgrind
for the instructions, each tree and 1.2.2 built by the same rustc.

## Scripts that run alone, beside plain commands

A script whose key has no hash tag runs alone: no other command runs while it does
([SCRIPTS.md](SCRIPTS.md)). A quick one that comes while another is running is run right after
it, by the thread running that one, in a run ([#880](https://github.com/kividbio/kividb/issues/880)):
the first script of the run holds the other commands back where it would on its own, after its
checks, and they stay held back for the scripts after it until 200 µs have passed since they were
held back and the script then running has finished. They are held back once for the run, not
once for each script. A script that has to wait (a slot handoff, a `MIGRATE` of its key) lets
them in while it waits. `INFO stats` counts the runs (`scripts_alone_runs`) and the scripts' takes of
the gate in them (`scripts_in_alone_runs`).

Azure `Standard_D8s_v5`, server on CPUs 0-3 (`--threads 4`, io_uring), memtier_benchmark 2.6.1 on
CPUs 4-7, 4 threads, one call at a time per connection, `--randomize --distinct-client-seed`,
100,000 keys written again before each run; the build before #880 (master `6bcf8afa`) and the
build with it, both `--features lua,tls` by rustc 1.100.0, run interleaved, 3 rounds of 20 s,
medians; ops/s, p99 and p99.9 in ms:

| workload, connections | before #880 | with #880 |
|---|---:|---:|
| Nextcloud's mix, 500 | 289k, 8.45, 17.5 | 321k, 2.45, 6.1 |
| Nextcloud's mix, 200 | 284k, 4.38, 9.2 | 326k, 0.90, 2.4 |
| the same mix with no script, 500 | 297k, 2.53, 5.1 | 298k, 2.53, 5.3 |
| the same mix with no script, 200 | 307k, 0.96, 1.6 | 308k, 0.96, 1.6 |
| Superset's mix, 500 | 97.0k, 12.0, 30.0 | 97.2k, 8.5, 12.5 |
| compare-and-delete alone, untagged, 500 | 259k, 3.25 | 261k, 3.17 |
| Appwrite's abuse limiter (`EVAL`), untagged, 500 | 135k, 4.13 | 133k, 4.16 |
| compare-and-delete alone, tagged key, 500 | 326k, 1.83 | 324k, 1.82 |
| Appwrite's limiter, tagged key, 500 | 250k, 2.27 | 249k, 2.37 |

Nextcloud's mix is `GET` 40, `TTL` 15, `INCRBY` 15, `EXPIRE` 15, `EVALSHA` of its
compare-and-delete 12 and `SETEX` 3; Superset's is `GET` 85 of 50 KB values, `SETEX` 10,
`SET NX EX` 3 and its unlock 2. With the script, the mix's p99 is the no-script mix's (2.45
against 2.53 ms at 500 connections, 0.90 against 0.96 at 200). A script alone runs at the rate
it did: one thread runs such scripts one after another. A script on a tagged key runs beside
others and is not affected. For comparison, on the same machine type in another session: Valkey
8.1 with `--io-threads 4` ran the mix at 333k ops/s with a p99 of 2.06 ms at 500 connections
(0.72 ms at 200) and the compare-and-delete alone at 302k/s; Redis 8.10.2 ran the mix at 142k
(p99 6.53 ms). With the Tokio I/O loop (`--io-model tokio`, the same interleaved runs) the mix's p99 at 500
connections goes from 8.96 to 4.67 ms, against 2.21 ms with no script, and from 3.76 to 1.52 ms
at 200: less of a gain than on io_uring. Regression suite 42 (`benchmarks/1.3.0/regressions`) keeps these rows.

### Centrifuge's history scripts

Centrifuge (the engine of Centrifugo) reads and appends a channel's history with Lua scripts whose 2-3
keys have no hash tag, so each runs alone, and its client (rueidis) sends them over 4 pipelined
connections ([#900](https://github.com/kividbio/kividb/issues/900)). With those connections on
different workers, nearly every script meets another one running and is queued for the thread
running that one. A connection has one script in flight at a time: until its reply is back, the
server reads nothing more from it. Waiting with a waker, its worker, with nothing else to do, sleeps,
and the thread running the scripts wakes it for each reply (a write to its eventfd, then a task
switch). The scripts themselves cost less than Redis's: under callgrind (one pipelined connection, so
nothing is queued) the whole server spends 41,925 instructions a `broker_history_list.lua` call
(Redis 8.10.2: 64,970), 60,764 a `broker_history_add_list.lua` call (83,294) and 64,987 a stream
publish (139,581); and with one worker every history row runs faster than Redis.

A connection whose script was queued looks for the reply between turns of its thread's loop, for up
to 400 µs, and waits to be woken only after that. Its thread goes on serving its other connections
and does not sleep, so the reply is sent to nobody's waker and found at the next look. On io_uring
the thread hands its other connections' reads and writes to the kernel only when it is about to
sleep, which a look does not make it do: once every 20 µs on a thread, however many of its
connections look, the look is a no-op on the ring, which does. A connection that looks and finds
nobody running scripts and some queued takes the turn and runs them, as the thread that ran its own
script does after it; nothing is run so while a slot handoff or a `MIGRATE` is under way. Each
script still runs alone, in the order of the queue, and replicas and the AOF get them in the order
they ran.

A look keeps its thread busy, so connections look only where the CPUs the process may use (its CPU
mask and its CPU quota) leave one beyond the workers and the script-runner thread: with 4 workers
that is 6 CPUs or more. The default worker count, the CPUs minus 2, leaves them on 4 CPUs or more; `--threads 4` on
4 CPUs does not, and there a queued script's connection waits as before. A thread whose connections
have looked 8 times in a row without their reply coming within 400 µs stops looking for 1 ms, then
2, 4, ... up to 100 ms, until a look finds its reply.

Azure `Standard_D8s_v5`, the server on CPUs 0-3 with `--threads 2` (so the workers leave CPUs to
spare, and connections look), io_uring, centrifuge v0.40.1's `BenchmarkRedis*/rd_single` benchmarks
(`-test.benchtime 5s`) on CPUs 4-7, master `b4889a5e` and the change, both `lua,tls` by rustc
1.100.0, Redis 8.10.2, a fresh server for each run, 3 interleaved rounds, medians in ns/op
(lowest-highest), and the ratio to Redis:

| benchmark, PARALLELISM | Redis 8.10.2 | master | with the change | master / Redis | change / Redis |
|---|---:|---:|---:|---:|---:|
| History_1Ch list, 16 | 8,317 (8,306-8,425) | 10,888 (10,874-11,077) | 7,561 (7,538-7,709) | 1.31x | 0.91x |
| History_1Ch list, 128 | 7,204 (7,180-7,261) | 9,534 (9,469-11,030) | 6,991 (6,862-7,016) | 1.32x | 0.97x |
| History_1Ch stream, 16 | 16,424 (16,367-16,537) | 14,891 (13,931-14,953) | 10,771 (10,717-11,052) | 0.91x | 0.66x |
| History_1Ch stream, 128 | 15,298 (15,214-15,605) | 13,447 (13,256-13,815) | 10,153 (10,148-10,265) | 0.88x | 0.66x |
| Pub_History_ManyCh list, 16 | 11,743 (11,696-11,804) | 15,693 (14,567-16,372) | 11,187 (10,983-11,258) | 1.34x | 0.95x |
| Pub_History_ManyCh list, 128 | 10,654 (10,570-10,693) | 15,278 (14,293-15,903) | 10,972 (10,579-11,061) | 1.43x | 1.03x |
| Pub_History_ManyCh stream, 16 | 14,477 (14,474-14,631) | 16,748 (16,368-17,170) | 11,717 (11,540-12,043) | 1.16x | 0.81x |
| Pub_History_ManyCh stream, 128 | 13,390 (13,340-13,412) | 16,201 (14,595-16,533) | 11,374 (11,372-11,961) | 1.21x | 0.85x |
| Publish_History_1Ch list, 16 | 10,942 (10,934-10,979) | 13,912 (13,567-14,725) | 10,618 (10,393-10,644) | 1.27x | 0.97x |
| Publish_History_1Ch list, 128 | 9,798 (9,600-9,871) | 14,560 (13,257-15,309) | 10,116 (9,988-10,119) | 1.49x | 1.03x |
| Publish_History_1Ch stream, 16 | 14,523 (14,481-14,595) | 16,369 (15,543-16,629) | 10,931 (10,890-11,294) | 1.13x | 0.75x |
| Publish_History_1Ch stream, 128 | 13,564 (13,442-13,579) | 15,240 (15,009-16,476) | 10,681 (10,579-11,110) | 1.12x | 0.79x |

The server's task switches over those runs went from 1.8-2.0 million to 45k-75k (Redis: 1.5k-14k).
With `--threads 4` on the same 4 CPUs the change does not look, and the rows are master's
(`History_1Ch` list 12,774 against 12,947 ns/op at 16). Made to look there anyway, it ran the rows
at 0.67-1.36x Redis, but at saturation it spent 38.6 µs of server CPU a call against master's 18.8
(memtier, below): the looking threads take the CPUs the scripts need, which is why it does not.

Server CPU a call, centrifuge's history read by `EVALSHA` from memtier_benchmark (4 connections,
pipeline 16), 15 s, the same placement:

| | at saturation, calls/s | CPU a call | at 35,000 calls/s, CPU a call |
|---|---:|---:|---:|
| Redis 8.10.2 | 140,080-141,284 | 7.07-7.12 µs | 7.96-8.02 µs |
| master, `--threads 2` | 103,072-107,759 | 12.81-13.46 µs | 7.63 µs |
| the change, `--threads 2` | 149,418-149,758 | 13.06-13.12 µs | 7.87 µs |
| master, `--threads 4` | 81,335-81,511 | 18.82-18.91 µs | 7.92 µs |
| the change, `--threads 4` (does not look) | 82,616-84,312 | 18.24-18.52 µs | 8.00 µs |

At a quarter of Redis's rate nothing is queued for long and every server spends the same. Under a
CPU quota of 2 CPUs (cgroup `cpu.max`) with `--threads 4`, the change does not look either:
`History_1Ch` list 12,571 against master's 12,430 ns/op, `Publish_History_1Ch` list 16,850 against
15,729 (3 runs each; master's spread 15,304-16,680). On the Tokio loop (`--io-model tokio`,
`--threads 2`): `History_1Ch` list 7,231 against master's 10,506 ns/op, `Publish_History_1Ch` list
10,976 against 15,145, with 39k task switches against 741k and 28 % more server CPU for about 40 %
more calls.

Plain commands beside them, suite 42's Nextcloud mix (12 % untagged compare-and-delete scripts)
from memtier at 200 / 500 connections, 3 runs of 15 s, p99 in ms: with `--threads 2`, where
connections look, 0.975-1.007 / 2.447-2.735 against master's 1.007-1.055 / 2.495-2.575.

Left: with as many workers as CPUs, or fewer CPUs, nothing changes here. Getting the rows ahead of
Redis there takes running the scripts that run alone on one thread together with the connections
that send them. Regression suite 38 (`benchmarks/1.3.0/regressions`) runs centrifuge's scripts.

## Scripts on one key

Scripts that run beside others on one key or one hash tag run one at a time. One that finds
another running on its key is queued for the key, and the thread running that script runs the
queued ones after it, in the order they were queued, and sends each its reply, for up to 200 µs
([#1167](https://github.com/kividbio/kividb/issues/1167); "Scripts on one key" in
[SCRIPTS.md](SCRIPTS.md)): no thread is woken between two scripts on the key.

Azure `Standard_D8s_v5`, the server on CPUs 0-3, Redis 8.10.2 with `--io-threads` of the same
number, the load on CPUs 4-7; 32 connections on the key `lock:hot`, the compare-and-delete
release, calls a second by the server's own count, `redis-benchmark --threads 3`; median of 3
rounds, the servers in turn, 2026-12-10:

| one key, calls a second | master before #1167 | with #1167 | Redis 8.10.2 |
|---|---:|---:|---:|
| `EVAL`, `--threads 4` | 162.6k | 187.9k | 212.3k |
| `EVALSHA`, `--threads 4` | 166.7k | 193.6k | 222.6k |
| `EVAL`, `--threads 2` | 188.2k | 204.9k | 129.4k |
| `EVALSHA`, `--threads 2` | 192.1k | 212.5k | 137.1k |

Scripts on a key each are where they were (230.5k against 231.3k a second with `--threads 4`;
Redis 185.4k). With 4 threads on these 4 vCPUs the server uses all the CPU it has, and a call
on one key costs it more CPU than one costs Redis, so Redis stays ahead there; with 2 threads
KiviDB is ahead. Suite 63 of `benchmarks/1.3.0` keeps these rows; the
full table, with an asynq-like enqueue on one tag, is in SCRIPTS.md.

## Vector index builds

Since 1.3.0 helper threads link the vectors written to an HNSW index into
its graph ([#760](https://github.com/kividbio/kividb/issues/760); see
[SEARCH.md](SEARCH.md#index-builds-and-ef_runtime)). Up to 1.2 each vector
was linked inside its write, on the thread of the connection that wrote it,
so one client loading documents built the graph on one CPU. KiviDB spent
less CPU per document than Redis 8.10's query engine; Redis links on eight
threads.

Measured on an Azure `Standard_D8s_v5` (4 cores, 8 threads), the client on
the same machine, one server at a time, rustc 1.100.0 builds of 1.2.2 (from
its tag), master and this change, Redis 8.10.2 from the `redis:8.10.2` image
(`--save "" --appendonly no`), medians of 3. `FT.CREATE ... VECTOR HNSW ...
COSINE M 16 EF_CONSTRUCTION 200`, random vectors in [0, 1), one client
writing `HSET` pipelines of 1,000; the clock stops when every document is in
the graph:

| | 1.2.2 | 1.3.0 before | 1.3.0 | Redis 8.10.2 |
|---|---:|---:|---:|---:|
| 50,000 × 384-d, documents a second | 1,615 | 1,584 | 6,495 | 7,783 |
| the same, CPU seconds | 30.6 | 31.2 | 35.9 | 47.0 |
| the same, peak RSS | 215 MiB | 217 MiB | 218 MiB | 248 MiB |
| 200,000 × 64-d, documents a second | 2,556 | 2,548 | 9,970 | 16,081 |
| `FT.CREATE` over the 50,000 already written | 1,666 | 1,648 | 2,746 | 7,442 |
| 2 rounds of writing over half and deleting a tenth | 40.0 s | 40.5 s | 13.2 s | 12.1 s |

KNN q/s of one client (`KNN 10`, `NOCONTENT`) and recall@10 against exact,
384-d, at the same `EF_RUNTIME` and at the same recall:

| `EF_RUNTIME` | 1.3.0 recall / q/s | Redis recall / q/s |
|---|---|---|
| 10 (the default) | 0.381 / 2,844 (searches with 50: see SEARCH.md) | 0.114 / 4,276 |
| 40 | 0.381 / 2,942 | 0.288 / 2,942 |
| 80 | 0.473 / 2,309 | 0.424 / 2,006 |
| 160 | 0.626 / 1,505 | 0.586 / 1,317 |

So Redis's default answers twice as many queries with a third of the recall;
at the same recall KiviDB answers 15-30 % more. The issue's "2.3x slower
unfiltered KNN" is that comparison. On dbpedia-openai-100K-1536 (the
`vector-benchmark.yml` settings: M 16, EF_CONSTRUCTION 128, 16 upload
clients, the tool's client on the same machine, medians of 3):

| | 1.2.2 | 1.3.0 | Redis 8.10.2 |
|---|---:|---:|---:|
| upload until indexed | 23.9 s | 22.5 s | 17.5 s |
| ef 64, 1 client: recall / q/s | 0.967 / 1,308 | 0.969 / 1,334 | 0.955 / 1,294 |
| ef 128, 1 client: recall / q/s | 0.986 / 821 | 0.986 / 807 | 0.980 / 835 |
| ef 128, 16 clients: q/s | 3,562 | 3,825 | 4,116 |

There 16 clients upload at once, so 1.2.2's workers already linked on
several threads; the helpers add nothing. KiviDB's recall is the higher at
each ef, and at the same recall it answers more on one client; on 16
clients sharing the machine with the server Redis answers 7 % more at a
recall 0.006 lower.

Recall after the update rounds is that of 1.2.2 (0.365 / 0.463 / 0.619 at
`EF_RUNTIME` 40 / 80 / 160, against 0.363 / 0.460 / 0.622). Queries beside
500 `HSET` a second of 200,000 64-d documents: p99 0.35 ms (1.2.2 0.34,
Redis 0.40).

What the helpers cost the rest of the server: GET/SET from memtier (40
connections, the server on 6 vCPUs) while one client loads 150,000 384-d
vectors: master before this change 137k a second at a p99 of 0.39 ms and a p99.9 of 25 ms
(the writing connection's worker links each vector); 1.3.0 144k, p99 1.08
ms, p99.9 11.6 ms, the index built in 41 s instead of 130. One helper per
CPU built it in 36 s but cut GET/SET to 112k at a p99 of 3.7 ms; hence half
the CPUs, as `SCHED_IDLE`. A 1,536-d KNN beside the same kind of load takes
1.7 ms at the median against 0.8 ms (the helpers share the cores); Redis
8.10.2 takes 10.4 ms beside its own load, against 0.9 idle.

With every CPU of the server busy (the server on 4 vCPUs with `--threads 4`,
memtier GET/SET 1:1 from 50 connections on 2 others, one client loading
384-d vectors, a KNN probe at `EF_RUNTIME 100` and one `HSET` into the index
every 2 ms, 40 s, 3 runs) the backlog stays at its limit and the writes link
their vectors themselves, as in 1.2; the helpers still take some of the CPU
time. GET/SET p99 was 3.2 ms and the `HSET` probe's p99 6.5 ms, against
0.8-1.5 and 2.0 ms with every vector linked in its write; the KNN probe's
median 0.9 ms against 0.7-0.8. The helpers as `SCHED_BATCH` at nice 19 gave
3.8-4.8 and 7.0 ms, at nice 19 alone 4.0-4.8 and 7.9 ms, and the build
alone was no faster for it (3,960-4,030 documents a second on those 4 vCPUs
each way, 1,710 linked in the writes); hence `SCHED_IDLE`. In about one run
in three of every build (1.2's way included) the probe's median was near
30 ms instead, the same with every build: by all signs its connection was
on the loading client's worker, behind that client's pipelines. Those runs
are left out above.

How many helpers `search-index-threads auto` starts was set from the same
load on 4 vCPUs (the server on 4, `--threads 4`; memtier GET/SET from 50
connections, one client loading 384-d vectors, a KNN probe over 8
connections reported by its fastest, and one `HSET` every 2 ms, on the
other 4; 40 s, 3 runs each, medians):

| helpers | GET/SET p99 | KNN p50 | `HSET` p99 | build alone |
|---|---:|---:|---:|---:|
| master (links in the writes) | 1.61 ms | 0.87 ms | 2.25 ms | 1,550 docs/s |
| 0 (`auto` below 8 CPUs) | 1.64 ms | 0.89 ms | 2.32 ms | 1,540 docs/s |
| 1 | 2.10 ms | 1.08 ms | 4.4-34 ms | 3,190 docs/s |
| 2 | 2.62 ms | 1.13 ms | 5.5 ms | 3,620 docs/s |

One helper moved GET/SET p99 by 1.3x, two by 1.6x. The `HSET` column is one
writer connection: with one helper it shared the bulk loader's worker in two
runs of three and waited behind its pipelines (median 25 ms). Measured again
over 8 writer connections (3 runs each, the same load):

| helpers | connections behind the loader | their median | `HSET` p99, other connections | GET/SET p99 |
|---|---:|---:|---:|---:|
| master | 2-3 of 8 | 19.6-23.9 ms | 2.3-2.4 ms | 1.05-1.60 ms |
| 0 | 1-3 of 8 | 15.3-24.6 ms | 2.3-2.7 ms | 1.05-1.63 ms |
| 1 | 1-3 of 8 | 12.5-15.5 ms | 4.5-4.7 ms | 2.18-2.61 ms |

So a writer on the loader's worker waits in every build; what one helper
costs is the other connections' latency. A small server that serves while it
loads is better off without helpers, so
`auto` starts none below 8 CPUs (on 8, three link while it serves, seven on 16:
see below), and builds there
run at 1.2's speed unless `search-index-threads` is given a number.

Under a CPU quota there are no helpers. In a container with `--cpus 2` on
the same 8-vCPU VM, memtier GET/SET from the host while one client loaded
384-d vectors (30 s, 3 runs), one helper took GET/SET from 141-142k a
second at a p99 of 0.35-0.38 ms to 93-96k at 8.0-9.3 ms, the container
throttled in every period: `SCHED_IDLE` keeps a thread off busy CPUs, not
off the quota, and with idle CPUs beside it the helper ran until the quota
was spent. With `--cpus 4`, two helpers: 147-150k at 0.32-0.35 ms against
119-121k at 0.95-0.98 ms, the load 1,500-1,550 documents a second against
2,390-2,410. Without helpers under the quota 1.3.0 measures as 1.2 does
there (140-143k at 0.35 ms with `--cpus 2`, 148-150k at 0.33 ms with 4).

### More helpers while the server only loads

On 8 CPUs `auto` starts seven helpers. Three link while the server serves clients.
All seven link while it does nothing but take the writes that fill the backlogs.
[CONFIGURATION.md](CONFIGURATION.md#search-index-threads) says how it tells the two
apart.

Measured on an Azure D8s_v5 (an Ice Lake Xeon 8370C), one client loading in `HSET`
pipelines of 1,000, the clock running until nothing waits. The table is regression
suite 41, one session, Redis 8.10.2 with its query engine:

| documents | with three helpers | with all seven | Redis 8.10.2 |
|---|---:|---:|---:|
| 50,000 × 384 | 6,565 a second (1.24x Redis's time) | 7,479 (1.03x) | 7,699 |
| 200,000 × 64 | 9,638 (1.67x) | 12,216 (1.34x) | 16,416 |

Each insert has cost less CPU since; [What one insert costs](#what-one-insert-costs)
has the builds as they are now.

Several loading connections are not taken for clients: the commands that wrote vectors,
and an estimate of the CPU time each takes on its worker, are left out of what counts as
serving. On a D8s_v5 with a Xeon 8573C, the documents sent over 1, 4 and 8 connections
in `HSET` pipelines of 1,000 (2 runs each), all seven helpers linked for the whole load:
200,000 × 64-d at 12,400-13,100, 13,500-13,600 and 13,700-13,800 documents a second,
50,000 × 384-d at 8,000-8,200, 8,700 and 8,800.

`FT.CREATE` over 100,000 64-d documents already written, and a replica's full sync of
them, link on all seven too, but take as long as before (14.5 and 19.6 s against 14.2
and 19.6). The walk over the keys is their limit, not the linking.

At the same `EF_RUNTIME`, one client's KNN q/s and recall off a graph built by seven
helpers are those off one built by three, within the ±10 % run-to-run spread of that
client.

### What one insert costs

An insert does about as many distances as Redis's. Counted over 50,000 64-d inserts
on one thread: 6,361 an insert (4,462 in the search, 872 choosing the neighbours,
1,027 pruning the neighbours' lists); Redis 8.10.2's kernel was called 6,779 times an
insert (a `bpftrace` uprobe on `FP32_InnerProductSIMD16_AVX512`). What an insert costs
is then each distance's: the memory it waits for and what is done around it.

One client loading 200,000 64-d documents in `HSET` pipelines of 1,000 on a D8s_v5
(Xeon 8370C), the clock running until nothing waits; three runs, each interleaved
with Redis 8.10.2 on the same machine:

| | build | CPU seconds | Redis's build, the same runs |
|---|---:|---:|---:|
| 200,000 × 64, `auto` (seven helpers) | 12.8-12.9 s (0.97-0.98x) | 92 | 13.0-13.2 s, 90-92 CPU s |
| 50,000 × 384, `auto` | 6.2 s (0.89x) | 44 | 6.9-7.0 s, 50-51 CPU s |

What each part of an insert does, and what it took off the 64-d build with seven
helpers (3 interleaved runs each):
- **Huge pages** for the slots (vectors, layer-0 links and live flags): 4-5 %. In 4 KiB
  pages a quarter of the search's time went to its prefetches of the neighbours'
  vectors, most of which cost a page walk. Up to 464 dimensions (at `M` 16), blocks of
  1,024 slots are cut from chunks of whole 2 MiB pages, mapped with huge pages off
  (`MADV_NOHUGEPAGE`). Once the blocks over one of those pages are all in use, a thread
  of its own makes it a huge page (`MADV_HUGEPAGE`, then `MADV_COLLAPSE`, Linux 6.1 and
  later): no command, and no insert holding its graph, waits for it. A collapse took
  0.5-2 ms (at most 4.8 ms) during a 200,000 × 64-d build, about 40 of them a build,
  with free memory fragmented too. During such a build, one client's KNN p99 and
  p99.9 were 0.96-1.0 ms and 1.36-1.43 ms with the collapse done in the insert, and
  0.98-1.0 ms and 1.38-1.40 ms on the thread; `VSIM` beside a `VADD` load, p99.9
  4.3-5.3 ms and 4.2-4.7 ms.
- **Memory:** with transparent huge pages set to `always`, `madvise` or `never`,
  indexes of 1,500 to 5,000 vectors of 64 and 384 dimensions take the same
  `used_memory` as before (within 1 %) and at most the same RSS:

  | per index, before → after | `always` RSS | `madvise` RSS | `never` RSS | `used_memory` |
  |---|---:|---:|---:|---:|
  | 20 × 1,500 × 64 | 2,735 → 2,495 KiB | 2,670 → 2,461 | 2,672 → 2,448 | 2,402 → 2,400 KiB |
  | 10 × 5,000 × 64 | 8,237 → 8,120 | 8,171 → 8,026 | 8,130 → 8,020 | 7,445 → 7,446 |
  | 20 × 1,500 × 384 | 7,359 → 6,460 | 7,218 → 6,320 | 7,223 → 6,315 | 6,843 → 6,852 |
  | 5 × 5,000 × 384 | 22,010 → 21,736 | 21,402 → 21,242 | 21,398 → 21,165 | 20,091 → 20,096 |

  Where they are set to `never`, no huge page is made, and the 64-d build takes 13.9 s
  (16.6 s before).
  A chunk is one mapping (two while only part of it is huge pages), against the
  process's `vm.max_map_count` (65,530 by default): past 16,384 chunks in the
  process, new blocks are allocated on their own. 300 vector sets of 5,000 64-d
  vectors, a graph each, took the same `used_memory` once every graph was built
  (1,225 MB) and less RSS (1.36 against 1.41 GB), in 419 more mappings against 66; 2,000
  such sets added 284-291 mappings (adjacent chunks share one) against 148.
- **The live flag read last:** 4 %. The search measures a neighbour, and reads its live
  flag (a byte on a line of its own) only if it would keep it.
- **The kernel looked up once** a search, selection or pruning, called through one
  function pointer, with the counters written on every link each on a cache line of
  its own, apart from the kernels' level: 8-10 %.
- **Integer heap keys** (the distances as `OrderedFloat` orders them): 3 %.
- **The entry point** looked at under its read lock, and one list for the pruning's
  scores: 5 %.

Prefetching fewer or more lines of each neighbour up front, a larger backlog, 5 to 10
helpers, and prefetching the links of each node kept for later made no difference
beyond the ±3 % run-to-run spread.

Clients served during the load see the three helpers. Measured during a 200,000 ×
64-d load on a D8s_v5 with a Xeon 8573C, with three helpers (`search-index-threads 3`)
→ with `auto`, medians:

| beside the load | p50 | p99 | p99.9 | build |
|---|---:|---:|---:|---:|
| one KNN client, plus 500 `HSET`s a second (6 runs) | 0.39 → 0.38 ms | 1.00 → 1.10 ms | 1.41 → 1.57 ms | 26.2 → 25.4 s |
| those `HSET`s, on the connections not on the loader's worker | 0.57 → 0.57 ms | 1.58 → 1.48 ms | 2.10 → 2.05 ms | |
| memtier GET/SET, 4 threads × 10 connections, 14,000 a second for 15 s (3 runs) | 0.055 → 0.055 ms | 12.9 → 12.9 ms | 14.5 → 14.4 ms | 22.6 → 20.9 s |
| memtier GET/SET at 200 a second (3 runs) | 0.26 → 0.57 ms | 11.0 → 8.5 ms | 35 → 20 ms | 21.0 → 17.0 s |

- In the first rows the helpers stayed at three while the clients ran: `FT.INFO`
  sampled every 0.1 s showed 3 in every sample of the KNN runs, and in 95 % of those
  of the memtier runs, the rest in the last 0.8 s as memtier closed its connections;
  then 7.
- The KNN rows are within that client's run-to-run spread either way (p99 0.80-1.25
  ms with three helpers, 0.92-1.22 with `auto`).
- A connection that shares the loading client's worker waits behind its pipelines,
  with either number of helpers: the `HSET` writer did in 1 of 6 runs with three
  helpers and 2 of 6 with `auto` (p50 12 ms), and memtier's ~13 ms p99 is those of
  its connections that do.
- 200 commands a second is below what counts as serving, so those clients see all
  seven helpers: their median doubles, while their p99 falls with the shorter build.

Suite `28-ft-hnsw` of
[the regression suite](../benchmarks/1.3.0/regressions/README.md) measures
the 50,000 × 384-d build and KNN against 1.2.2 (and Redis, given its query
engine module) and fails a build that loses it.

## Vectors written beside KNN searches

Connections write vectors, each write after the reply to the one before it, while others
search one KNN after another and fill the workers. Where a search takes 0.3 ms or more on
average, the searches and the links of the written vectors run on threads of their own
beside vector writes ([SEARCH.md](SEARCH.md#index-builds-and-ef_runtime) has the rule), so
a write waits for no search. While searches wait, links have a third of those threads'
time, however many writes are asked for. Where searches are shorter, both stay on the
workers. So do searches while the only vectors written go to a FLAT index in transactions:
each transaction would stop them all, and has no links to make.

`scripts/perf/knn-writes.sh` measures it (`DIM`, `DOCS` and `ROWS` in the environment).
Azure D8s_v5, the server on 4 vCPUs (`--threads 4`; Redis 8.12 `--io-threads 4
--search-workers 4`), the load on the other 4; 50,000 HASH documents (100,000 with 128
dimensions), HNSW FLOAT32 COSINE, M 16, EF_CONSTRUCTION 200, KNN 10, writes over documents
that are there. Medians of 3 runs of 4 s, the builds taking turns; of 5 runs of 5 s,
measured after them, for `*` beside 8 writers and 8 searchers with 768 and 1,536 dimensions.
Redis: one run. The filter lets in all documents (`*`), a tenth of them (`kb`) or 100
(`file`). "Before" is the tree without the change.

**Writers with no pace of their own**, each writing again as soon as it is answered:
searches a second / writes a second, before → now.

| dimensions | filter | 1 writer, 8 searchers | 1, 32 | 4, 8 | 4, 32 | 8, 8 | 8, 32 |
|---:|---|---:|---:|---:|---:|---:|---:|
| 128 | `*` | 22,464 / 1,521 → 22,542 / 1,549 | 26,916 / 734 → 27,079 / 748 | 11,209 / 4,318 → 11,319 / 4,372 | 20,716 / 2,074 → 20,165 / 2,276 | 6,273 / 5,644 → 5,994 / 5,992 | 14,237 / 3,343 → 15,486 / 3,339 |
| 128 | `kb` | 7,076 / 724 → 3,838 / 3,206 | 7,708 / 256 → 3,776 / 3,166 | 4,895 / 2,716 → 3,784 / 3,113 | 7,100 / 914 → 3,722 / 3,044 | 3,666 / 3,897 → 3,770 / 3,056 | 6,205 / 1,606 → 3,707 / 3,023 |
| 128 | `file` | 31,630 / 1,644 → 31,085 / 1,978 | 37,805 / 803 → 36,896 / 884 | 14,887 / 4,616 → 10,319 / 5,149 | 26,013 / 2,680 → 26,987 / 2,579 | 6,287 / 6,152 → 6,424 / 6,173 | 16,991 / 3,938 → 16,964 / 4,011 |
| 384 | `*` | 13,915 / 1,116 → 13,706 / 1,142 | 17,284 / 480 → 17,230 / 472 | 6,707 / 3,113 → 7,928 / 2,961 | 14,546 / 1,641 → 14,796 / 1,688 | 4,918 / 4,408 → 5,178 / 4,432 | 12,237 / 2,624 → 12,105 / 2,587 |
| 384 | `kb` | 1,330 / 258 → 772 / 2,060 | 1,366 / 48 → 765 / 2,068 | 1,132 / 756 → 768 / 2,080 | 1,272 / 167 → 761 / 2,046 | 1,045 / 1,247 → 774 / 2,039 | 1,223 / 346 → 774 / 2,078 |
| 384 | `file` | 28,806 / 1,473 → 29,148 / 1,400 | 34,784 / 801 → 34,176 / 698 | 9,094 / 4,506 → 13,658 / 4,000 | 22,830 / 2,365 → 23,102 / 2,300 | 5,160 / 5,158 → 6,087 / 5,197 | 16,195 / 3,403 → 15,283 / 3,498 |
| 768 | `*` | 8,379 / 631 → 6,236 / 1,022 | 10,040 / 264 → 6,278 / 1,060 | 5,592 / 1,434 → 6,542 / 1,106 | 8,168 / 920 → 6,641 / 1,152 | 2,768 / 2,444 → 6,138 / 1,005 | 6,714 / 1,574 → 6,838 / 1,264 |
| 768 | `kb` | 922 / 114 → 584 / 1,210 | 984 / 34 → 584 / 1,247 | 828 / 546 → 591 / 1,284 | 926 / 123 → 579 / 1,289 | 735 / 836 → 578 / 1,324 | 894 / 255 → 574 / 1,334 |
| 768 | `file` | 22,406 / 1,092 → 22,326 / 1,140 | 27,168 / 521 → 27,534 / 564 | 10,109 / 2,638 → 10,575 / 2,723 | 17,804 / 1,756 → 19,906 / 1,572 | 3,562 / 3,539 → 3,535 / 3,488 | 11,082 / 2,532 → 11,877 / 2,437 |
| 1536 | `*` | 4,926 / 285 → 3,672 / 567 | 5,591 / 142 → 3,708 / 604 | 2,676 / 920 → 3,824 / 627 | 4,481 / 496 → 3,935 / 650 | 1,540 / 1,358 → 3,628 / 555 | 3,868 / 804 → 4,148 / 691 |
| 1536 | `kb` | 607 / 70 → 390 / 659 | 616 / 22 → 384 / 660 | 509 / 319 → 392 / 689 | 596 / 80 → 390 / 695 | 439 / 503 → 393 / 720 | 563 / 154 → 379 / 725 |
| 1536 | `file` | 15,690 / 559 → 16,210 / 622 | 19,102 / 352 → 19,243 / 378 | 6,887 / 1,505 → 7,294 / 1,654 | 11,692 / 1,063 → 11,992 / 1,114 | 2,534 / 2,057 → 2,696 / 2,151 | 7,022 / 1,660 → 7,441 / 1,586 |

What to expect of it:

- **One writer** beside searches of 0.3 ms or more writes 1.6 to 43 times as much, for
  25 to 51% fewer searches: before, its writes waited behind the searches. With 1,536
  dimensions and 32 searchers the searches come to 0.8 times Redis's, for 1.9 to 14 times
  its writes.
- **Many writers beside few searchers lose writes.** Each writer's links had a CPU of its
  own as often as the searches had; now all links together have a third of the time. With 8
  writers and 8 unfiltered searchers, 41% of the writes are left (1,536 dimensions: 555 a
  second for 1,358; 768: 1,005 for 2,444), and the searches are 2.2 to 2.4 times as many.
  With 4 writers and 8 searchers 68 to 77% of the writes are left, for 1.2 to 1.4 times the
  searches.
- **With 8 writers and 32 unfiltered searchers** (768 and 1,536 dimensions), and with 8 and
  8 on `kb` with 128, 78 to 86% of the writes are left for about as many searches
  (1.02 to 1.07 times).
- **Short searches are as they were**: `*` with 128 and 384 dimensions and `file` with any.
  What the table shows there is the spread between runs. `file` with 1,536 dimensions, 0.16
  ms a search, is among them: one writer makes about 340 to 560 writes a second beside it,
  each waiting its turn on the worker.

With 1,536 dimensions, beside Redis, searches a second (p99 ms) and writes a second:

| filter | writers | searchers | searches/s: before | now | Redis 8.12 | writes/s: before | now | Redis 8.12 |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `*` | 1 | 8 | 4,926 (3.8) | 3,672 (3.89) | 2,398 (7.95) | 285 | 567 | 568 |
| `kb` | 1 | 8 | 607 (15.5) | 390 (23.9) | 384 (37.4) | 70 | 659 | 122 |
| `file` | 1 | 8 | 15,690 (1.79) | 16,210 (1.78) | 2,971 (7.48) | 559 | 622 | 711 |
| `*` | 1 | 32 | 5,591 (8.32) | 3,708 (10.5) | 4,544 (13.7) | 142 | 604 | 317 |
| `kb` | 1 | 32 | 616 (58.6) | 384 (87.1) | 492 (108) | 22 | 660 | 48 |
| `file` | 1 | 32 | 19,102 (3.16) | 19,243 (3.03) | 5,877 (10.9) | 352 | 378 | 446 |
| `*` | 4 | 8 | 2,676 (6.27) | 3,824 (3.66) | 918 (19.9) | 920 | 627 | 1,101 |
| `kb` | 4 | 8 | 509 (20.6) | 392 (23.8) | 266 (53.4) | 319 | 689 | 312 |
| `file` | 4 | 8 | 6,887 (3.79) | 7,294 (3.5) | 1,068 (15.8) | 1,505 | 1,654 | 1,274 |
| `*` | 4 | 32 | 4,481 (10.6) | 3,935 (9.99) | 2,580 (21.6) | 496 | 650 | 747 |
| `kb` | 4 | 32 | 596 (60) | 390 (85.8) | 400 (115) | 80 | 695 | 131 |
| `file` | 4 | 32 | 11,692 (5.63) | 11,992 (5.25) | 2,970 (19) | 1,063 | 1,114 | 856 |
| `*` | 8 | 8 | 1,540 (8.72) | 3,628 (3.99) | 586 (32.5) | 1,358 | 555 | 1,334 |
| `kb` | 8 | 8 | 439 (23.4) | 393 (23.9) | 202 (133) | 503 | 720 | 497 |
| `file` | 8 | 8 | 2,534 (6.39) | 2,696 (6.26) | 616 (31.6) | 2,057 | 2,151 | 1,476 |
| `*` | 8 | 32 | 3,868 (13.6) | 4,148 (9.45) | 1,779 (31.9) | 804 | 691 | 1,026 |
| `kb` | 8 | 32 | 563 (67.2) | 379 (87) | 342 (125) | 154 | 725 | 222 |
| `file` | 8 | 32 | 7,022 (6.96) | 7,441 (7.81) | 2,029 (27) | 1,660 | 1,586 | 1,147 |

**One writer at 500 writes a second**, 32 searchers:

| dimensions | filter | writes/s (p99 ms): before | now | Redis 8.12 | searches/s: before | now | Redis 8.12 |
|---:|---|---:|---:|---:|---:|---:|---:|
| 128 | `*` | 500 (1.56) | 500 (1.68) | 494 (4.61) | 28,860 | 28,165 | 12,584 |
| 128 | `kb` | 228 (5.23) | 500 (3.11) | 244 (12.3) | 7,664 | 7,034 | 3,182 |
| 128 | `file` | 500 (1.31) | 500 (1.44) | 489 (5.18) | 41,327 | 39,314 | 12,010 |
| 384 | `*` | 410 (3.12) | 452 (2.82) | 489 (5.2) | 16,768 | 17,138 | 10,056 |
| 384 | `kb` | 48 (22.7) | 500 (2.98) | 82 (27.9) | 1,379 | 1,211 | 961 |
| 384 | `file` | 500 (1.52) | 500 (1.61) | 485 (5.23) | 36,534 | 36,120 | 10,765 |
| 768 | `*` | 263 (4.96) | 500 (3.3) | 452 (6.04) | 9,898 | 8,178 | 6,736 |
| 768 | `kb` | 32 (32.4) | 500 (3.49) | 66 (36.1) | 976 | 791 | 704 |
| 768 | `file` | 500 (2.52) | 500 (2.03) | 472 (6.16) | 28,126 | 27,808 | 8,812 |
| 1536 | `*` | 141 (9.12) | 500 (2.62) | 318 (7.82) | 5,503 | 3,916 | 4,186 |
| 1536 | `kb` | 20 (53.4) | 500 (3.36) | 46 (56.1) | 623 | 435 | 495 |
| 1536 | `file` | 337 (4.58) | 366 (3.6) | 420 (6.48) | 19,300 | 18,927 | 5,801 |

With no writes the searches run where they ran.

Inside `MULTI`/`EXEC` a write waits for the searches that have begun, since a transaction
runs alone. If the backlog is full, the transaction's own thread links the vector once
the transaction has ended.

## Filtered KNN on a FLAT index

Since 1.3.0 a FLAT index keeps its vectors in fixed blocks of slots, each
vector on a cache line, in huge pages where the kernel gives them, and a KNN
whose filter the postings answer goes from each matching document id to its
slot ([#1020](https://github.com/kividbio/kividb/issues/1020)). In 1.2 each
vector was an allocation of its own, found by the document's key: with
10,000 matching documents of 1536 dimensions, a query read 60 MB scattered
in 6 KB pieces, and the four worker threads waited on memory (78 % of the
time in the distance kernel, 15 % in the lookups). The scan now reads the
blocks one after the other, as far as the documents' slots follow each
other; the processor fetches the next lines on its own (asking for each next
vector ahead made it slower, by 3-9 % here and 30 % without a filter).

An Azure `Standard_D8s_v5` (Xeon Platinum 8370C), the server on vCPUs 0-3
(`--threads 4`; Redis 8.12 `--io-threads 4 --search-workers 4`), a compiled
closed-loop client on 4-7; 100,000 HASH documents, FLAT FLOAT32 COSINE 1536,
`FT.SEARCH idx "(@user_id:{user\-<u>|__shared__})=>[KNN 5 @embedding $vector
AS vector_distance]" ... RETURN 1 vector_distance DIALECT 2` (#1020's query;
about 10,090 documents match, the last 10,000 written one after the other),
lookups a second (p99 ms):

| layout | connections | 1.2.2 | master before | 1.3.0 | Redis 8.12 |
|---|---:|---:|---:|---:|---:|
| ~10,090 matches | 8 | 486 (17.8) | 502 (17.4) | **798** (11.5) | 488 (28.7) |
| ~10,090 matches | 64 | 482 (140) | 510 (138) | **806** (90) | 500 (232) |
| 100 matches (median of 5) | 8 | 25,076 | 24,893 | **27,480** | 12,168 |
| 100 matches (median of 5) | 64 | 27,003 | 26,384 | **30,555** | 14,556 |
| no filter | 8 | 57 | 58 | **77** | 46 |
| no filter | 64 | 58 | 50 | 76 | 124 |

Every engine returned the exact top 5 (numpy) on 20 of 20 sampled queries of
each layout. Without a filter Redis answers more queries at 64 connections
than at 8 (124 against 46); KiviDB measures all of a query's vectors on the
thread that took it, at 8 connections as at 64.

Writes: `HSET`s of a vector into the index (`redis-benchmark`,
16 connections, pipeline 16, over 100,000 documents) 389,900 a second
against master's 380,600, the vector decoded into its slot with no
allocation; the index built again at load from 100,000 documents in 0.97 s
(master 0.95 s; median of 6 starts, which spread over 6 %).

What the index holds, `used_memory` a vector (the document's own hash
not counted):

| index | master before | 1.3.0 |
|---|---:|---:|
| 100,000 × 1536, with a TAG field | 6,325 | 6,321 |
| 100,000 × 1536, no other field | 6,237 | 6,228 |
| 1,000 × 64, with a TAG field | 443 | 384 |
| 100 × 64, with a TAG field | 425 | 466 |

Blocks start at 8 slots and double up to 1,024, so a small index holds
little more than its vectors; at 100 × 64 the last block (64 of the 120
slots made) is a third empty. A delete gives the slot to the next
document; the blocks are given back with the index (`FT.DROPINDEX`,
`FLUSHALL`), so after many deletes the index holds what it held at its
peak until then. Suite `51-filtered-flat-knn` of
[`benchmarks/1.3.0/regressions`](../benchmarks/1.3.0/regressions/README.md)
measures the two layouts against 1.2.2 and Redis (given its query engine module) and
fails a build that loses the gain.

## AND of a large and a small set in FT.SEARCH

Gorse 0.5.11 asks for recommendations with `@collection:{ X } @is_hidden:[0 0]
@subset:{ Y }`, `SORTBY score DESC LIMIT 0 10000`: `@is_hidden:[0 0]` takes in
nearly every document, `@subset` a few hundred
([#1162](https://github.com/kividbio/kividb/issues/1162)). Since 1.3.0 an AND
of TAG and NUMERIC clauses asks each clause how many documents it may take in
(two binary searches for a range, the sum of the tag lists for a TAG), reads
the smallest one's set, and tries the documents left against each larger
clause one at a time (the document's tags, its value of the field) while they
are at most an eighth of what that clause may take in; a larger set is read
whole and intersected. The AND stops at the first empty clause, so
a tag no document holds answers at once. A set of at most 4,096 documents is
a sorted list of ids rather than one bit for each document of the index
(500 KB at 4,000,000), so the steps after it (dropping deleted documents, the
SORTBY page, the NaN check) cost what the hits cost. `FT.SEARCH` without
`WITHSCORES` does not score the documents it returns. The documents, their
order and the counts are the same as reading every clause whole: a test runs
random AND chains (TAG, NUMERIC, `-`, `|`, `~`, empty clauses) both ways in
dialects 1 to 3 while documents are rewritten and deleted.

An Azure `Standard_D8s_v5` (Xeon Platinum 8370C), the server on vCPUs 0-1
(`--threads 2`; Redis 8.10.2 with `redisearch.so`), one client on 2-3 (hiredis);
4,000,000 documents written as Gorse writes them, p50 ms of the client and, in
brackets, the server's µs a call (`INFO commandstats`); `3fc89dac` is master
before this change:

| query | hits | `3fc89dac` | 1.3.0 | Redis 8.10.2 |
|---|---:|---:|---:|---:|
| collection + `is_hidden` + subset, SORTBY | 123 | 3.20 (3,067) | **0.83** (689) | 0.83 (678) |
| collection + subset, SORTBY | 160 | 1.38 (1,244) | **0.85** (670) | 0.84 (667) |
| collection + `is_hidden` + subset | 160 | 3.03 (2,910) | **0.79** (625) | 0.76 (592) |
| `is_hidden` + subset + categories, SORTBY | 320 | 4.93 (4,571) | **1.72** (1,399) | 1.71 (1,422) |
| subset + `is_hidden` + categories, SORTBY | 328 | 5.02 (4,791) | **1.66** (1,383) | 1.68 (1,416) |
| subset no document holds | 0 | 1.61 (1,552) | **0.063** (5) | 0.099 (31) |
| two tags no document holds together | 0 | 1.74 (1,675) | **0.066** (10) | 0.110 (33) |
| category only other documents hold | 0 | 1.83 (1,862) | **0.073** (14) | 0.113 (34) |
| user-to-user, `is_hidden`, SORTBY | 106 | 3.64 (3,530) | **0.84** (682) | 0.72 (567) |
| subset alone, SORTBY | 308 | 2.50 (2,232) | **1.71** (1,392) | 1.59 (1,336) |

The queries that match nothing take a sixth to two fifths of Redis's server
time; the others 0.98x to 1.2x Redis's, most of it each hit's document read
and written out. The index takes 1.30 GB of `used_memory` against Redis's
0.97 GB (1.33x; the whole server 2.56 GB against 1.93): about 103 B a document
of ids (each key, its id and the order the values are written in), 140 B of
TAG postings (each document's tags for four TAG fields, and about a million
`id` values of one document each) and 74 B of NUMERIC postings (three fields,
each with an 8 B value and a 16 B sorted entry a document). An indexed
`HSET` (two TAG and two NUMERIC fields, pipelined) costs 16,328 and 16,330
instructions in two runs against `3fc89dac`'s 16,333 and 16,322 (callgrind, the
whole server); `GET` and `SET` of 100 B are within 2 of its counts. Suite
`64-ft-and-small-large` of
[`benchmarks/1.3.0/regressions`](../benchmarks/1.3.0/regressions/README.md)
runs these queries over 1,000,000 documents against 1.2.2 and Redis in the
same session and fails a build that loses the gain.

## Worker threads

How many workers to start on a CPU allowance ([#873](https://github.com/kividbio/kividb/issues/873)),
measured on master `b2203cce` in November 2026 on one Azure `Standard_D8s_v5` (8 vCPUs, 4
cores with two hyper-threads each): the server confined with `taskset`, memtier_benchmark
2.6.1 with 4 threads on the other CPUs, 1M keys of 100 B and 500k of 2 KB, `GET`:`SET`
9:1, three runs of 8 s, the median. "4 vCPUs" is the server on the two hyper-threads of 2
cores, "4 cores" on one hyper-thread of each of the 4 cores with memtier on the siblings.
Auto started 2 workers on 4 vCPUs and 2 on 2 at the time of this study, and does so now; the default for more CPUs is described [below](#the-cpus-minus-2-is-the-default).

Unpipelined, 500 connections, ops/s and p99:

| Server on | I/O model | 1 worker | 2 workers | 3 workers | 4 workers | 5 workers |
|---|---|---:|---:|---:|---:|---:|
| 2 vCPUs | io_uring | 131k, 4.32 ms | **222k, 2.43 ms** | 215k, 5.95 ms | | |
| 4 vCPUs | io_uring | | 302k, 1.81 ms | 344k, 2.06 ms | 326k, 2.29 ms | 345k, 2.50 ms |
| 4 cores | io_uring | | 239k, 2.51 ms | 336k, 1.83 ms | 326k, 2.30 ms | 360k, 2.58 ms |
| 4 cores | tokio | | 210k, 12.93 ms | 344k, 3.71 ms | **376k, 1.96 ms** | 353k, 3.92 ms |

- On 2 vCPUs the server is the limit: one worker served 24-41% less than two in every
  workload (100 B and 2 KB, 48 and 500 connections, pipeline 1 and 16, a Rails cache mix of
  `GET`, `MGET` of 10 and `SET PX`, with AOF, with a replica, during `BGSAVE`). A third
  worker served 0-10% less (22% more during `BGSAVE`) and multiplied the p99 by 2 to 12
  (by 1.1 during `BGSAVE`).
- On 4 vCPUs the load generator, at about 340k unpipelined and 2.4M pipelined, is the
  limit from 3 workers up, so 3, 4 and 5 workers are within about 10% of each other. 2 workers
  served 2-22% less than 4 on io_uring, and 20-33% less on 4 cores; on tokio 23% less on 4 vCPUs and 37-46% less on 4 cores,
  at 3.5 to 6.6 times the p99.
- During back-to-back `BGSAVE`s of 4 GB, on 4 vCPUs, 3 workers had a lower p99 than 4
  (3.0 against 5.5 ms on io_uring, at the same throughput), and with a replica 2.3 against
  3.0 ms; on tokio with AOF it was the other way round (4.0 against 2.1 ms on 4 cores).
  Neither is consistent enough to start a worker fewer when persistence is on.
- With the server and memtier sharing all 8 vCPUs, 4 to 9 workers were within 9% of each
  other.
- A fractional quota: in a container with `--cpus 1.5`, two workers served 202k with a
  p99 of 27.5 ms, one 119k at 4.7 ms; with `--cpus 2.5`, three workers 282k at 18.2 ms,
  two 273k at 2.1 ms; and with `--cpus 2`, three workers 223k at 35.6 ms, two 270k at
  2.0 ms. Auto rounds the quota down.

### The CPUs minus 2 is the default

`--threads 0` starts the available CPUs minus 2, and all of them where there are fewer than 4
(1 on 1, 2 on 2, 3 on 3, 2 on 4, 4 on 6, 6 on 8, 14 on 16, 30 on 32). The count was measured
on two kinds of machine.

On a `c7gn.metal` confined to 32 cores (memtier_benchmark from a second `c7gn.metal` in the
same placement group, 300 connections at pipeline 16, 10 million keys of 100 bytes, io_uring,
persistence off) the release checks measured 16 workers (half the CPUs) against `--threads 32`.
Pipelined `GET` (16 deep) served 13.16M operations a second with 16 workers and 21.45M with 32
(p99 0.531 ms and 0.363 ms); pipelined `SET` 10.91M and 18.34M (0.627 ms and 0.451 ms); with no
pipelining (1,200 connections) `GET` 2.76M and 3.17M, `SET` 2.85M and 3.30M. On the
`Standard_D32ps_v5` below, 100 connections searching vectors got 0.71-0.80x of 1.2.2's queries a second (30 workers there) with 16
workers, and 1.02-1.48x of them with `--threads 32`. A query of that kind keeps its CPU for its
whole run and is answered by the worker of its connection, so with more connections searching
than workers the count of workers is the ceiling. On a `Standard_D32ps_v5` the server has to
itself (client on a `Standard_D16ps_v5`, KNN search over an HNSW index, 100 connections,
queries per second), what 16 workers cost against 32:

| Dataset | 16 workers (half the CPUs) | 32 workers (`--threads 32`) |
|---|---:|---:|
| h-and-m, ef 128 | 3,097 | 4,553 |
| dbpedia-100K, ef 128 | 7,529 | 10,239 |
| glove-25, ef 64 | 28,702 | 51,579 |
| glove-25, ef 128 | 27,007 | 49,579 |

With 16 connections the two counts answer the same number of queries (within 3%), and the
time to load the vectors is the same with either.

On a machine the server shares with its load generator and its application the picture is
different. A matrix of worker counts on one Azure `Standard_D8s_v5`
(8 vCPUs, 4 cores with two hyper-threads each): master `006f8d10` built by rustc 1.100.0, the
v1.2.2 release binary and Redis 8.10.2, three runs, the median. The server was either unpinned
on all 8 vCPUs beside its load generator (alone, or with an application-like neighbour of 4
threads busy 3 ms of every 6), or confined to CPUs 0-3 (4 vCPUs, on 2 cores) or 0-5 (6 vCPUs,
on 3 cores) with the load generator on the others. Over the 14 cells that saturate the server
(`GET`:`SET` at 100 B and 2 KB, `SET` pipelined 16 and 100, `XADD`, pub/sub), the throughput
below the best count measured in the same cell:

| policy | worst loss | average loss | cells within 3% of the best |
|---|---:|---:|---:|
| one per CPU | 37.9% | 8.2% | 9 of 14 |
| CPUs minus 2 (all below 4), the default | 26.2% | 4.8% | 10 of 14 |
| half the CPUs, rounded up | 6.3% | 1.3% | 13 of 14 |

One worker per CPU also raised the p99 of a server that shared its machine with other busy
threads: by up to 1011% in the paced cells (`GET`, `SET` and `EXPIRE` over 200 connections at a fixed 100,000 requests a
second and at 2,000) against up to 20% for half the CPUs, and by up to 229% in the saturating cells against up to 4%.
The worst throughput cell of one per
CPU was `XADD` on io_uring with the server on 4 vCPUs of 2 cores (37.9% below the best count).

So the default is the count that serves a machine of its own, and a server that shares a small machine
with its load generator or its application at moderate load does better with `--threads` set
to half its CPUs (`--threads 2` on 4 CPUs, `--threads 4` on 8): fewer workers leave CPUs to the
others and a lower p99. On 2 dedicated CPUs (a Standard_D4s_v5 run with the server on 2 CPUs) one worker served 78-85% of the best count's throughput on `GET` (50 connections) and 84% on `SET` pipelined 16, and had a p99 of 64.5 ms against 3.2 ms with two workers on tokio (500 connections) and of 4.5 ms against 0.66 ms on a near-idle load, which is why the count is 2 on 2 CPUs.
`worker-cpu-affinity auto` binds the workers only when they are as many as the CPUs: with the
default count on 1, 2 and 3 CPUs, otherwise with `--threads` set to the CPUs. The suite
`32-default-threads` records the default against the best explicit count on a
`Standard_D4s_v5`, with the load generators on the same CPUs.

## Worker CPU affinity

`worker-cpu-affinity auto` against `off`
([#894](https://github.com/kividbio/kividb/issues/894); see
[CONFIGURATION.md](CONFIGURATION.md#worker-cpu-affinity)), measured in November 2026 on one
Azure `Standard_D8s_v5` (8 vCPUs, 4 cores of two hyper-threads), every binary built with
rustc 1.100.0 (as releases are), medians of three runs.

**A rate limiter beside other replicas' load.** envoyproxy/ratelimit's checks (`INCRBY` +
`EXPIRE` on two keys, the four in one write; 65 connections, each a closed loop with 2 ms
of the limiter's own time after each check) beside 100 connections of pipelined `INCRBY` +
`EXPIRE` pairs at a fixed rate; the server on vCPUs 0 and 2 (one hyper-thread of two
cores, `--threads 2`, io_uring), the checks on 4-5 and the load on 6-7; the server started
from a snapshot of 100,000 keys, so that it keeps a replication backlog with no replica.
Checks a second and their p99, on master before #919 (ea84fc08):

| background | off | auto | Redis 8.10.2 |
|---|---|---|---|
| 0 | 31.6k, 0.16 ms | 31.7k, 0.10 ms | 31.6k, 0.12 ms |
| 100,000 | 30.1k, 0.68 ms | 31.4k, 0.26 ms | 32.0k, 0.05 ms |
| 150,000 | 25.2k, 3.9 ms | 30.9k, 2.7 ms | 32.0k, 0.06 ms |
| 200,000 | 21.5k, 5.2 ms | 28.9k, 3.5 ms | 31.9k, 0.10 ms |
| 300,000 | 23.7k, 6.9 ms | 24.2k, 8.3 ms | 22.6k, 1.4 ms |

On its own `auto` helps up to 200,000 a second but does not fix the rate limiter's p99:
the replication thread still wakes for every write and takes turns with the workers on
their CPUs, and at 300,000 `auto` is worse than `off` (8.3 against 6.9 ms). Redis, on one
core, is saturated at 300,000. On the tokio I/O model `auto` binds nothing: its workers take
each other's connections (31.5-32.0k at 0.06-0.16 ms at every rate, both settings).

What fixes the p99 is [#919](https://github.com/kividbio/kividb/pull/919), now on master (a
backlog with no replica wakes that thread once a millisecond, not for each write): with it
merged in, `off` gives 31.8k / 0.11, 31.4k / 0.50, 31.1k / 1.8 and 30.9k / 0.27 ms at 100,000 to
300,000, and `auto` 31.8k / 0.10, 31.7k / 0.14, 31.6k / 0.17 and 30.9k / 0.26 ms; `auto` then
differs from `off` only at 150,000-200,000.

**`SAVE` holds writes a little longer.** 948,000 keys of 100 B, the server on vCPUs 0 and 2
(`--threads 2`), a `SET` every millisecond from another connection: `SAVE` took 0.77-0.88 s
with `off` and 0.72-0.82 s with `auto`, and the longest `SET` during it was 22.5-22.8 ms
with `off` and 25.7-29.2 ms with `auto` (three runs each).

**Throughput is unchanged.** An empty server, `redis-benchmark -c 50 -r 100000 -d 100` on
vCPUs 4-7, `SET` / `GET` a second, off and auto:

| | pipeline 1 | 16 | 100 |
|---|---|---|---|
| io_uring, off | 123k / 120k | 1.55M / 1.56M | 2.88M / 3.78M |
| io_uring, auto | 123k / 120k | 1.56M / 1.57M | 2.94M / 3.82M |

A `--threads 4` server on vCPUs 0-3 (each worker on one of them with `auto`), memtier with 4
threads and 50 connections each on 4-7, `SET`:`GET` 1:1, 100 B: 311k ops/s at a p99 of
0.94 ms, off and auto alike.

**When the server shares its CPUs, leave it off.** With `stress-ng --cpu 2` busy on the
server's two vCPUs, a bound worker cannot move to the other CPU when its own is busy:
unpipelined `GET` from 50 connections fell by a third, from 91k a second (off) to 61k
(auto), and the
rate limiter's p99 at rest went from 1.3 to 3.0 ms (at 100,000 background, 24.5k checks a
second at 5.9 ms against 19.6k at 6.9 ms).

## Request-response from many connections

A client that waits for every reply before it sends the next command
([#1015](https://github.com/kividbio/kividb/issues/1015)): @keyv/redis's own benchmark
shape (jaredwray/keyv `storage/redis/benchmark`): 200,000 keys of 1 KB with a TTL, each
connection one `SET ... PX` then nine `GET`s of its own share of the keys, every reply
awaited and checked, from 4 Node 24 worker threads (`@keyv/redis` 6.1.0). Measured in
November 2026 on one Azure `Standard_D8s_v5` (8 vCPUs, 4 cores of two hyper-threads):
the server on vCPUs 0-3 (`--threads 4`, io_uring; Redis 8.10.2 and Valkey 9.1.3 with
`--io-threads 4`), the client on 4-7, every KiviDB built with rustc 1.100.0 as releases
are; operations a second, median of 5 runs of 10 s (range), and the p50 / p99 of one
operation in microseconds:

| connections | Redis 8.10.2 | Valkey 9.1.3 | v1.2.2 | master (43157786) | with this change |
|---:|---:|---:|---:|---:|---:|
| 1 | 14.1k, 66 / 100 | 21.1k, 43 / 70 | 21.2k, 43 / 70 | 21.5k, 42 / 70 | 21.2k, 43 / 70 |
| 4 | 47.4k, 77 / 146 | 63.9k, 55 / 116 | 60.1k, 60 / 117 | 60.0k, 60 / 116 | 59.5k, 61 / 116 |
| 16 | 133.1k, 107 / 242 | 142.4k, 103 / 221 | 131.8k, 109 / 255 | 132.2k, 109 / 253 | **137.6k**, 104 / 248 |
| 48 | 136.3k (134.5-137.5k), 362 / 988 | 143.6k, 273 / 1,057 | 128.6k (125.5-129.8k), 311 / 994 | 129.5k (125.3-130.1k), 308 / 990 | **135.3k** (133.0-135.6k), 293 / 970 |
| 500 | 117.4k, 3,741 / 13,101 | 122.8k, 3,666 / 11,250 | 108.3k, 4,100 / 12,558 | 111.1k, 4,089 / 13,070 | 114.5k, 3,771 / 11,888 |

At 500 connections every engine's runs spread by 10-30 %. The client is the limit
throughout: its four CPUs are 99.5 % busy with every server, and the server is half idle
(2.2 of its 4 CPUs at 48 connections, KiviDB and Redis alike; Valkey's I/O threads spin and
use 3.5). So what the server costs the *client's* CPUs a request decides the rate. Counted
over 6 s at 48 connections (`perf stat`, `/proc/interrupts`, `/proc/stat`):

| per command | Redis | master | with this change | tokio loop (master) |
|---|---:|---:|---:|---:|
| client CPUs: user / system / irq + softirq, µs | 17.9 / 6.6 / 3.8 | 18.0 / 6.6 / **5.4** | 17.3 / 6.5 / **4.3** | 17.9 / 6.4 / 3.2 |
| rescheduling interrupts on the server's CPUs | 0 | **0.46** | 0 | 0 |
| server: `epoll_wait` + `io_uring_enter` | 0.90 + 0 | 1.38 + 1.38 | 1.29 + 1.29 | 0.35 + 0 |

An io_uring read that finds no request waits in the kernel; when the request arrives, the
kernel finishes it on the worker's own thread, and by default interrupts that thread at
once if it is running (an inter-processor interrupt, about 0.46 a command here, sent from
the CPU that took the request in: the client's, on loopback). On a VM an interrupt costs
the sender several microseconds. KiviDB's workers now make their rings with
`IORING_SETUP_COOP_TASKRUN` (Linux 5.19 and later): the read finishes at the worker's next
system call, which it makes on every turn of its loop, and a sleeping worker is still
woken. On an older kernel the ring is made without it.

The tokio loop is unchanged; it is also what KiviDB runs under Docker's default seccomp
profile, which refuses io_uring (the issue's own run was in Docker), and there it measured
137.6-138.2k at 48 connections against Redis's 133.3-133.6k, each in a container on one
bridge network.

**Pipelined and memtier load.** memtier_benchmark (4 threads, or 2 at 50 connections, on
vCPUs 4-7), `SET`:`GET` 1:9 of 1 KB over 200,000 keys, operations a second from the
server's `total_commands_processed`, median of 5 runs of 10 s:

| | master | with this change |
|---|---:|---:|
| pipeline 1, 50 connections | 221.7k | 241.5k |
| pipeline 1, 500 connections | 246.3k | 270.6k |
| pipeline 16, 50 connections | 1.45M | 1.64M |
| pipeline 16, 500 connections | 1.41M | 1.48M |

**CPU.** At rest the server uses 0.003 CPU with or without the change (30 s, no client);
at 48 connections above, 1.87 CPUs (master) and 1.86 (with it). Nothing spins.

A server that spins, as Valkey's I/O threads do, is answered faster still (143.6k at 48
connections) because the client never has to wake it, at 3.5 CPUs for the same load.
KiviDB does not spin by default.

Suite `49-request-response` of `benchmarks/1.3.0/regressions` measures the same shape with a Python client of
its own (see its [recorded run](../benchmarks/1.3.0/regressions/README.md#recorded-run-suite-49)).

### Hundreds of busy connections on the Tokio loop

The Tokio loop is what runs where io_uring is not allowed, as under Docker's default
seccomp profile. In 1.3.0 a worker with more than 256 ready connections served part of them
again and again while the rest waited. Each ready connection now has its turn in every
round. One worker on one CPU of a Standard_D8s_v5, memtier_benchmark on the others, 100,000
keys of 100 B, snapshots off, the servers up side by side and measured in turn, medians of 5
runs of 2 s in December 2026; thousands of ops/s, p99 in ms:

| connections, pipeline | command | 1.3.0 | 1.3.1 | Redis 8.12.2 |
|---|---|---:|---:|---:|
| 50, 1 | `GET` | 142, 0.44 | **148**, 0.46 | 141, 0.71 |
| 50, 1 | `SET` | 139, 0.45 | **145**, 0.47 | 137, 0.73 |
| 50, 16 | `GET` | 1,018, 0.97 | **1,206**, 0.98 | 1,094, 1.13 |
| 50, 16 | `SET` | 873, 1.11 | **1,025**, 1.27 | 923, 1.29 |
| 500, 1 | `GET` | 134, 67 | **144**, 4.0 | 142, 6.3 |
| 500, 1 | `SET` | 131, 68 | 139, 4.1 | **142**, 5.0 |
| 500, 16 | `GET` | 962, 72 | **1,206**, 8.1 | 1,069, 11.8 |
| 500, 16 | `SET` | 827, 75 | **992**, 9.5 | 895, 13.6 |
| 1,000, 1 | `GET` | **134**, 166 | 130, 9.2 | 132, 10.2 |
| 1,000, 1 | `SET` | 131, 166 | 128, 9.3 | **132**, 12.4 |
| 1,000, 16 | `GET` | 959, 172 | **1,100**, 16.6 | 1,005, 26.4 |
| 1,000, 16 | `SET` | 839, 156 | **936**, 18.8 | 855, 29.3 |

Runs differ by up to about 10 %: at pipeline 1 with 500 connections or more 1.3.1 and Redis
are level. Two loads pay for the turns:

- **Two workers and 2,000 connections at pipeline 1:** `GET` is 4 to 10 % slower than on
  1.3.0 and `SET` 5 to 8 %. The p99 is four to five times lower (47 to 11 ms for `GET`). A
  worker that serves 1,000 connections in turn finds less of each in its CPU's cache than
  one that serves 200 of them over and over.
- **One worker that 1,000 connections keep busy with pipelines:** the request of another
  client waits for a round of theirs. The median of its `PING` rises from 3.1 to 16.7 ms,
  and its p99 falls from 174 to 18 ms.

## Probabilistic types on one key

A type's commands on one key, `redis-benchmark -P 16 -c 50`, the median of 3 rounds
of 8 s each, on one D4s_v5 VM (4 vCPUs): KiviDB 1.3 (unreleased) with `--threads 2`
against Redis 8.10.2 (one thread) with `redisbloom.so` from the `redis:8.10.2` image,
commands a second (suite 62, recorded 2026-12-02). Writes to one key take its lock in
turn, so one key's writes do not spread over the threads; many keys do. `CMS.INCRBY` runs
beside others on its key (its additions commute); `TOPK.*`'s do not (their draws
depend on their order).

| Command | KiviDB | Redis 8.10.2 | |
|---|---:|---:|---:|
| `CMS.INCRBY` of one item | 1.03M | 1.01M | +2% |
| `CMS.QUERY` of one item | 1.09M | 1.12M | -3% |
| `TOPK.ADD` of one item | 0.85M | 1.11M | -23% |
| `TOPK.QUERY` of one item | 1.12M | 1.16M | -3% |
| `CF.ADD` of random items | 0.83M | 0.85M | -2% |
| `CF.EXISTS` of one item | 1.21M | 1.14M | +6% |
| `TDIGEST.ADD` of one value | 1.03M | 1.01M | +2% |
| `TDIGEST.QUANTILE` of one quantile | 1.03M | 0.97M | +7% |

Every row is between 0.83M and 1.21M a second. KiviDB is ahead of Redis on `CMS.INCRBY`,
`CF.EXISTS`, `TDIGEST.ADD` and `TDIGEST.QUANTILE`, 2 to 7% behind on `CMS.QUERY`, `TOPK.QUERY`
and `CF.ADD`, and 23% behind on `TOPK.ADD`; the `TOPK.ADD` gap is not closed. `CF.ADD` is
of random items: `redis-benchmark` stops at the first error reply, and both engines'
cuckoo filters answer `Maximum expansions reached` after 125 copies of one item.

Suite `62-probabilistic-types` of `benchmarks/1.3.0/regressions` measures these commands, and
gates them: a rate within 10% of the recorded one and, against Redis in the same session, a
ratio of at most the factor it records. Its recorded run is in its
[README](../benchmarks/1.3.0/regressions/README.md#recorded-run-suites-38-60-61-and-62).

## XINFO STREAM on a long stream

`XINFO STREAM` counts the nodes behind `radix-tree-keys` and `radix-tree-nodes`
with two binary searches over the recorded node starts, once a call, so a call
costs the same on a stream of 10,000 nodes as on one of 100,000, and an `XADD`
to the stream does not wait for it. One D4s_v5 VM, `--threads 4`, a fresh
stream of 1,000,000 entries `f v` (2026-11-29): the server spends 6.2 us a call
(Redis 8.10.2 2.7 us), the client sees 0.107 ms a call (Redis 0.082 ms), and
an `XADD` sent while another connection calls `XINFO STREAM` back to back has
a p99 of 0.063 ms (Redis 0.063 ms). A stream of 100,000 entries of 2 KiB, one
node each, takes 7.1 us a call. Suite `57-xinfo-stream-nodes` of
[the regression suite](../benchmarks/1.3.0/regressions/README.md) measures it
again and fails a build whose call time grows with the number of nodes.

## Lex ranges of a sorted set of one score

A sorted set past 128 members keeps its order in a B+tree that counts the
members under each node. When every member has one score the order is the
members' own, so a lex range is two ranks, each found by a walk down the
tree: `ZRANGEBYLEX`, `ZREVRANGEBYLEX`, `ZRANGE ... BYLEX` and `ZLEXCOUNT`
read only the members of the range (#875, #1014), and `ZREMRANGEBYLEX`
visits and removes only them (#1111). A set in one block (up to 128
members) finds the two ends by binary searches. On a set with several
scores each member is compared with the bounds, in the set's order. One
D4s_v5 VM, `--threads 2`, one set of `membr:<8 digits>` members at score 0
(2026-11-30), the server's own microseconds a `ZREMRANGEBYLEX` call:

| members | range with nothing in it | ten members removed |
|---:|---:|---:|
| 10,000 | 3.0 (Redis 8.10.2 0.7) | 8.3 (Redis 2.8) |
| 100,000 | 1.5 (Redis 1.1) | 7.3 (Redis 3.9) |
| 1,000,000 | 4.1 (Redis 1.4) | 9.3 (Redis 3.1) |

The client sees 50-80 us a call at every size (Redis 48-70 us). Suite
`59-zremrangebylex` of
[the regression suite](../benchmarks/1.3.0/regressions/README.md) measures it
again and fails a build whose call time grows with the set.

## Earlier runs

KiviDB 1.1 was also measured on AWS Graviton3 bare metal in October 2026, against
Dragonfly, Redis and Redis Cluster: [benchmarks/1.1-bare-metal.md](../benchmarks/1.1-bare-metal.md).

## Independent reviews

Written by others, not by the KiviDB project:

- [Redis vs Valkey vs Dragonfly vs KiviDB](https://warefeats.com/posts/2026-11-05-kv-stores-redis-vs-valkey-vs-dragonfly-vs-kividb/)
  (warefeats, 5 November 2026): KiviDB 1.2.0 measured on AWS Graviton3 against Redis 8.10,
  Valkey 9.1 and Dragonfly 2.1: throughput, pipelining, latency and memory per key.
- [KiviDB Review: Rust Redis Alternative With Vector Search](https://andrew.ooo/posts/kividb-review-rust-redis-alternative-vector-search/)
  (andrew.ooo, 10 November 2026): a review of KiviDB's design, published benchmarks,
  durability record and where it fits.
