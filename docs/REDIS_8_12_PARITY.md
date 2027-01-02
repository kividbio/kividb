# Redis 8.12: what KiviDB implements

An account of the Redis 8.12 additions against KiviDB: what is implemented,
how each one behaves here, and where KiviDB differs from Redis 8.12.2. The
Redis 8.4 to 8.10 additions are in
[REDIS_8_4_TO_8_10_PARITY.md](REDIS_8_4_TO_8_10_PARITY.md); the syntax of every
command is in [COMMANDS.md](../COMMANDS.md).

Every addition below is implemented. Each section names its status and the
pull request that added it.

## Set member expiration

**Status: implemented (#1213).**

`SEXPIRE`, `SPEXPIRE`, `SEXPIREAT`, `SPEXPIREAT`, `STTL`, `SPTTL`,
`SEXPIRETIME`, `SPEXPIRETIME`, `SPERSIST` and `SADDEX` give each set member its
own time to live, with Redis 8.12's replies, errors, conditions (`NX`, `XX`,
`GT`, `LT`; `MNX`, `MXX` and `KEEPTTL` for `SADDEX`), keyspace events
(`sexpire`, `spersist`, `sexpired`, and `del` when the last member goes) and
`listpackex` encoding for a small set with member TTLs.

* A member past its time is gone for every read. A master removes it, either
  in the background sweep or on the next read, and sends it on as an `SREM`.
* Each member TTL that is set reaches replicas and the AOF as an absolute time.
* `SUNIONSTORE` keeps the latest TTL of a member, `SINTERSTORE` the earliest,
  `SDIFFSTORE` the first set's, and `SMOVE` carries the member's TTL along,
  as Redis 8.12 does.
* A set without member TTLs keeps the plain set format, so it takes no more
  memory.

## Sorted-set moves

**Status: implemented (#1212).**

`ZMOVE`, `BZMOVE` and `ZMOVEMEMBER` move members from one sorted set to
another in one step. `ZMOVE source destination MIN|MAX|BYSCORE ...` moves the
lowest or highest members, or those in a score range; `ZMOVEMEMBER` moves named
members, with `NX` and `XX` looking at the destination; `BZMOVE` waits for a
member when the source is empty.

* Replies, errors, keyspace events (`zpopmin`, `zpopmax` and `zrem` on the
  source, `del` when it is emptied, `zadd` on the destination), `WATCH`,
  `MULTI`, and blocking order (first blocked, first served, across
  `BZPOPMIN` and `BZMOVE`) are those of Redis 8.12.
* A member is added to the destination before it leaves the source, and a
  destination of another type fails the command before anything moves.
* A replica and the AOF receive `ZMOVE` and `ZMOVEMEMBER` as sent, and
  `BZMOVE` as the `ZMOVE` that served it, without the timeout. A command that
  moved nothing is not sent.
* ACL checks the source for read and write and the destination for write, by
  key and not by command name.
* In cluster mode both keys must hash to one slot.

## BLESS: keys kept out of eviction

**Status: implemented (#1223).**

`BLESS SET key NO-EVICT` marks a key that no `maxmemory-policy` evicts.
`BLESS CLEAR key NO-EVICT` removes the mark, `BLESS GET key` shows it, and
`BLESS SCAN cursor NO-EVICT [COUNT n]` lists the marked keys of the current
database, as `SCAN` pages through keys.

* Replies, errors, ACL categories (`SET` and `CLEAR` are `@write @fast
  @dangerous`), keyspace events (`bless`, `unbless`) and `INFO stats`
  `blessed_keys` are those of Redis 8.12.2.
* The mark stays with the key when it is written over, renamed, copied, moved
  or swapped. `COPY` gives the copy the source's mark. `DUMP` does not carry
  it.
* When only marked keys are left to evict, writes go on until memory use is a
  quarter over `maxmemory`, then are refused with `OOM`. `BLESS SET` is refused
  over the limit as other writes are, and `BLESS CLEAR` runs.
* Replicas and the AOF receive `BLESS SET` and `BLESS CLEAR` when a mark is set
  or cleared. The snapshot keeps the marks under type tag 19.
* In cluster mode `BLESS SCAN` returns the keys of the slots the node serves,
  and a slot migration sends a key's mark after the key.

## BITRANGEINTARRAY

**Status: implemented (#1116).**

`BITRANGEINTARRAY key start end [BYTE|BIT] [LIMIT count] [ZEROS]` returns the
offsets of the set bits in a range of a string, or of the clear bits with
`ZEROS`. The range is read as `BITPOS` reads one with an explicit end, and cut
to the string: an empty string, or a range past its end, gives no offsets, even
with `ZEROS`. `LIMIT` stops after that many offsets, and `LIMIT 0` gives none.
The replies and errors were checked against `redis:8.12.0`.

## Reading Redis 8.12 data

**Status: implemented (#1222).**

Redis 8.12's RDB files, full syncs and `RESTORE` and `MIGRATE` payloads are
read up to RDB version 17, in each encoding 8.12 writes. The new types come
across as follows.

* **Set member TTLs** (RDB types 34 and 35): read with each member's TTL.
* **Roaring bitmap** (`TYPE` `bitmap`, written while `bitmap-default-roaring`
  is `yes`): loaded as a string holding the same bits. `GETBIT`, `BITCOUNT`,
  `BITPOS` and `BITRANGEINTARRAY` answer on it as Redis 8.12 answers. A bitmap
  longer than 512 MiB, the longest string KiviDB holds, is refused, naming the
  key, before anything is allocated.
* **Template hash** (`HIMPORT`, or `hash-min-template-entries`): loaded as a
  plain hash.
* **Array** (`ARSET`): loaded as an array with its next insert position.
* **Count-min sketch** made with `CELL_SIZE`: read with counters of any size.
* **Keys kept out of eviction** (`BLESS`): loaded with their mark.

A roaring bitmap takes its whole length here, and a template hash keeps its own
copy of the field names. A `RESTORE` of a roaring bitmap is held to `maxmemory`
by its length before it is made. A file or full sync whose bitmaps and template
hashes come to more than `maxmemory` (without `maxmemory`, more than the
machine's memory) is refused, naming the key where it went past.

A replica of a Redis 8.12 master applies the internal commands its bitmap
writes reach it as (`BITCONVERT` and `BITROAROP`). Clients cannot call them,
as in Redis.

A file, full sync or payload from a newer Redis is refused, as Redis refuses
one newer than its own.

## Continuous integration

**Status: implemented (#1230).**

The compatibility, client smoke and Sentinel workflows compare KiviDB with
`redis:8.12.2`, pinned by digest. The nine client libraries get the same
replies from both servers, and Sentinel fails KiviDB nodes over. Redis's own
test suite in `ci.yml` stays at Redis 8.10.2 (see
[REDIS_TEST_SUITE.md](REDIS_TEST_SUITE.md)).

## Differences from Redis 8.12

* `ACL CAT slow` on Redis lists the `BLESS` container. KiviDB's `COMMAND INFO`
  and `COMMAND LIST` do not list the container subcommands of `BLESS`.
* A bitmap loaded from an 8.12 file (roaring encoding) has `TYPE` `string`, as
  every bitmap KiviDB holds does. One longer than 512 MiB is refused.
* The GCRA type of an 8.12 file (RDB type 36) is refused by name.
* An array's ring size from an 8.12 file is not carried.
* `BGREWRITEAOF` is an error while the AOF is off; Redis writes one.
* A time series made without `DUPLICATE_POLICY` takes `last`, unless
  `ts-duplicate-policy` says otherwise; Redis's default is `block`. `TS.INFO`
  reports the policy the series has. A filter with no matcher (`TS.MGET FILTER
  a!=1`) is taken, and a compaction writes a bucket whose samples are all NaN.
* `FT.HYBRID` and `FT.SEARCH` refuse `EXPLAINSCORE`. `FT.HYBRID` orders by a
  `SORTABLE` field as by any other, and shows it.
* `FT.AGGREGATE` takes a step that names a field not loaded, and a property of
  `GROUPBY` without its `@`; Redis refuses both. In dialect 3, a text field of a
  JSON document compares with a text as in dialect 2 (`FILTER "@name=='x'"`);
  Redis finds no row. `COLLECT ... FIELDS *` over JSON gives every field of the
  schema, and Redis those loaded.
* A group by a JSON field with several values (`$.tags[*]`) goes by the first of
  them, as in Redis, and in dialect 3 shows the array of its first document.
* In a cluster with 1.3 and 1.4 nodes, each node reads its own documents. A 1.3
  node leaves out a value that is not text, gives a JSON boolean as `true`, joins
  several values with commas, and does not read a path the schema lacks. Rows
  from both versions in one reply show JSON values plain in every dialect.
* Scripts run on Lua 5.4: whole numbers are 64-bit integers, which wrap where
  Redis's doubles round (see [SCRIPTS.md](SCRIPTS.md)).
* Every KiviDB node behind a Redis 8.12 master needs a release with this
  support, because a sub-replica receives the master's bytes as they came.

## Commands not implemented

The commands Redis 8.12.2 has that KiviDB answers as unknown are listed in
[COMPATIBILITY.md](COMPATIBILITY.md#commands-not-implemented).
