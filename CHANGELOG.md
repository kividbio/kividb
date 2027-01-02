# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this
project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- **`hll-write-format redis-sparse` keeps small HyperLogLogs sparse, as
  Redis does.** A new value, or a Redis sparse one, stays in Redis's sparse
  encoding until a write would take it past `hll-sparse-max-bytes` (default
  3000) or a register past 32, then turns dense for good: for the same
  commands, the bytes Redis 8.10 writes. `PFMERGE` of sparse values into a
  sparse or missing destination keeps it sparse the same way; any dense
  input gives a dense result. A single-key `PFCOUNT` counts a sparse value
  without expanding it and stores the count in it, on that node only, as
  for a dense value. A HyperLogLog of 100 elements takes 334 bytes of
  `used_memory` rather than 12,546 (Redis 8.10.3: 512); writes to sparse
  values cost more, most for large batches to large values (see
  [PERFORMANCE.md](docs/PERFORMANCE.md#memory-of-small-hyperloglogs)).
  The default stays `legacy`, and `legacy` and `redis` write what they
  wrote: on those, a sparse value from elsewhere keeps its bytes until a
  `PFADD` changes a register or a `PFMERGE` writes to it, and is then
  written dense. `hll-sparse-max-bytes`
  is set per server, in the file, on the command line or with
  `CONFIG SET`, and written by `CONFIG REWRITE`. The sparse encoding follows
  Valkey's `hyperloglog.c` (BSD-3-Clause, see NOTICE).
- **A master without the AOF keeps its replicas on `+CONTINUE` across a
  clean `SHUTDOWN SAVE` (part of #1004).** On a clean `SHUTDOWN SAVE`
  without the AOF, a master records its replication ID and offset beside
  `dump.kdb` (`kividb-resync 2`), and on restart resumes under a fresh
  replication ID with the saved ID kept as `master_replid2` up to the saved
  offset while removing the resync file durably before opening the listener.
  After an unclean restart, with a `dump.kdb` that is not the one the point
  was saved for to the last byte, or with `replicaof` set, there is no such
  point to go on from, and a replica ahead of the saved offset is sent the
  dataset; a replica that proves by its digest that it holds the same dataset
  is continued all the same.
- **Configurable Pub/Sub subscriber backpressure (`pubsub-backpressure disconnect|drop`, #1118).**
  `disconnect` (the default) preserves Redis's behavior of closing a slow subscriber once its
  queue hits `client-output-buffer-limit pubsub` (hard limit or soft limit past
  `soft_seconds`). `drop` keeps the subscriber connected and discards whole published messages
  (`message`, `pmessage`, `smessage`) at the same limits instead, while still delivering
  subscription replies, `PING`, and RESP3 tracking invalidations. Dropped messages are
  excluded from `PUBLISH`'s delivery count and exposed in `INFO stats`
  (`pubsub_dropped_messages`, cleared by `CONFIG RESETSTAT`) and `CLIENT LIST` / `CLIENT INFO`
  (`pubsub-dropped`). Changeable at runtime with `CONFIG SET`.
- **A GitHub Action, in this repository.** `uses: kividbio/kividb@<ref>` starts
  KiviDB in a Docker container on a Linux runner and waits until it answers, for
  testing against KiviDB in CI (port 6379 by default). At a release tag it starts that
  release; from a branch, the latest release. The inputs (`version`, `variant`, `port`,
  `args`) are in `action.yml`.
- **Redis 8.12's RDB files, full syncs and `DUMP` payloads are read whole.**
  A roaring bitmap (`TYPE` `bitmap`, made while `bitmap-default-roaring`
  is `yes`) loads as a string holding the same bits, so `GETBIT`,
  `BITCOUNT`, `BITPOS` and `BITRANGEINTARRAY` answer on it as Redis 8.12
  answers; `TYPE` says `string`, as KiviDB keeps every bitmap as a string.
  One longer than 512 MiB, the longest string KiviDB holds, is refused,
  naming the key, before anything is allocated. A hash made from a
  template (`HIMPORT`, `hash-min-template-entries`) loads as a plain hash,
  an array (`ARSET`) as an array with its next insert position, and a key
  blessed `NO-EVICT` with its mark (`BLESS`). A roaring bitmap takes its whole length here, and a
  template hash its own copy of the field names: a `RESTORE` of a bitmap is
  held to `maxmemory` by its length, and a file or full sync whose bitmaps
  and template hashes come to more than `maxmemory` (without it, the
  machine's memory) is refused, naming the key. A replica of a Redis 8.12
  master applies `BITCONVERT` and `BITROAROP`, the internal commands Redis
  8.12 sends for bitmap writes. Data of an RDB version before Redis 8.12's
  types is refused when it holds one. A cut or altered bitmap, template or
  array is refused with an error and no key made. Part of
  [#1108](https://github.com/kividbio/kividb/issues/1108).
- **Sorted sets: `ZMOVE`, `BZMOVE` and `ZMOVEMEMBER` (Redis 8.12).**
  `ZMOVE source destination MIN|MAX|BYSCORE ...` moves the lowest or
  highest members, or those in a score range, from one sorted set to
  another in one step; `ZMOVEMEMBER` moves named members, with `NX` and
  `XX` looking at the destination; `BZMOVE` waits for a member. Replies,
  errors, keyspace events (`zpopmin`/`zpopmax`/`zrem` on the source, `del`
  when it is emptied, `zadd` on the destination), `WATCH`, `MULTI` and
  blocking order (first blocked, first served, across `BZPOPMIN` and
  `BZMOVE`) are those of Redis 8.12. A member is added to the destination
  before it leaves the source, and a destination of another type fails the
  command before anything moves. A replica and the AOF get `ZMOVE` and
  `ZMOVEMEMBER` as sent, and `BZMOVE` as the `ZMOVE` that served it,
  without the timeout; a command that moved nothing is not sent. ACL checks
  the source for read and write and the destination for write, by key and
  not by command name. Both keys must hash to one slot in cluster mode.
  Part of [#1108](https://github.com/kividbio/kividb/issues/1108).
- **`BLESS`: keys kept out of eviction (Redis 8.12).** `BLESS SET key
  NO-EVICT` marks a key that no `maxmemory-policy` evicts, `BLESS CLEAR`
  removes the mark, `BLESS GET` shows it and `BLESS SCAN cursor NO-EVICT
  [COUNT n]` lists the marked keys of a database. Replies, errors, ACL
  categories (`SET` and `CLEAR` are `@write @fast @dangerous`), keyspace
  events (`bless`, `unbless`), `INFO stats` `blessed_keys` and the way the
  mark goes with a key (kept when it is written over, renamed, copied,
  moved or swapped; not carried by `DUMP`) are those of Redis 8.12.2. When
  only marked keys are left to evict, writes go on until memory use is a
  quarter over `maxmemory` and are then refused with `OOM`; `BLESS SET` is
  refused over the limit as other writes are, and `BLESS CLEAR` runs.
  Eviction removes a key only if it is still the entry it chose, unmarked,
  and under a volatile policy still has a TTL. Replicas and the AOF get
  `BLESS SET` and `BLESS CLEAR` when they change a mark; the snapshot keeps
  the marks (type tag 19), and a Redis 8.12 RDB file or full sync gives its
  marks. In cluster mode `BLESS SCAN` returns the keys of the slots the node
  serves, and a slot migration sends a key's mark after it, and nothing of
  `BLESS` when no key of the slots is marked. Upgrade replicas and slot
  migration destinations before using `BLESS`: an older node refuses a
  snapshot with tag 19 and does not know the command.
  `scripts/checks/bless/compare.py` compares the replies with a Redis 8.12
  server. Part of [#1108](https://github.com/kividbio/kividb/issues/1108).
- **AOF checkpoint timings in `INFO persistence` (#1216).** The
  `aof_last_rewrite_*` fields show how long the last successful rewrite
  holds writes, captures the dataset and switches logs. They also report
  the number of capture workers and their median and longest capture
  times. `scripts/bench_rewrite_probe.py` measures write latency before,
  during and after a rewrite with the same hash fields or sorted set
  members in one key or spread across many keys.
- **`BITRANGEINTARRAY`, from Redis 8.12 (#1108).** `BITRANGEINTARRAY key
  start end [BYTE|BIT] [LIMIT count] [ZEROS]` returns the offsets of the set
  bits in a range of a string, or of the clear bits with `ZEROS`. The range is
  read as `BITPOS` reads one with an explicit end, and cut to the string: an
  empty string or a range past its end gives no offsets, even with `ZEROS`.
  `LIMIT` stops after that many offsets, in `BYTE` units once it has finished
  the byte, and `LIMIT 0` gives none. The replies and errors are Redis 8.12's,
  checked against `redis:8.12.0`.
- **Set member TTLs (Redis 8.12, part of #1108).** `SEXPIRE`, `SPEXPIRE`,
  `SEXPIREAT`, `SPEXPIREAT`, `STTL`, `SPTTL`, `SEXPIRETIME`,
  `SPEXPIRETIME`, `SPERSIST` and `SADDEX`, with Redis 8.12's replies,
  errors, conditions (`NX`, `XX`, `GT`, `LT`; `MNX`, `MXX`, `KEEPTTL` for
  `SADDEX`), keyspace events and `listpackex` encoding. A member past its
  time is removed by the sweep, or by the next read on a master, and sent
  on as an `SREM` (the set's `DEL` if it was the last); TTL changes reach
  replicas and the AOF as absolute times. `SUNIONSTORE`, `SINTERSTORE`,
  `SDIFFSTORE` and `SMOVE` carry member TTLs as Redis 8.12 does. Snapshots
  and `DUMP` payloads keep each member's TTL under a new type tag, which
  earlier versions refuse; a set without member TTLs keeps the plain set format.
  Redis 8.12 files, full syncs and `DUMP` payloads with such sets (RDB types
  34 and 35) are read, TTLs included, and so are Dragonfly's `SADDEX` sets
  and KeyDB's `EXPIREMEMBER` on a set member, in a file or a replication
  stream. Plain sets take no more memory.
- **Events of sets name the members they are about.** With the flags `S`, `T`,
  `I` and `V` of `notify-keyspace-events`, `SADDEX`, `SEXPIRE` and its
  siblings, `SPERSIST` and the expiry of members publish on the channels hash fields have, as Redis 8.12 does.
- **`CELL_SIZE` and negative increments for Count-min sketches**, as in Redis
  8.12: `CMS.INITBYDIM` and `CMS.INITBYPROB` take `CELL_SIZE 1|2|4|8`, the bytes
  of a counter, `CMS.INFO` says it, and `CMS.INCRBY` takes an item away with a
  number below 0. Sketches with any size of counter are read from Redis 8.12's
  files, full syncs and `DUMP` payloads. 1.3.x reads neither a sketch whose
  counters are not of 4 bytes, in a snapshot or a stream, nor a negative
  increment in a stream or a log: use them once every node runs this release.
  The items a `CMS.INCRBY` adds go to replicas apart from those it takes away,
  in one step, so a 1.3.x replica applies the additions.
- **`TS.INFO` says what Redis's says**: `chunkCount`, `chunkType`, and with `DEBUG`
  `keySelfName` and `Chunks`. Numbers are integers, and RESP3 gets maps. The
  `ENCODING` a series is made with is kept in snapshots, in a bit of the chunk
  size: 1.3.x reads the series whole, and its `TS.INFO` says a `chunkSize` one
  higher.
- **`COMMAND INFO` says where a command's keys are**: the key specs, in Redis's
  form, and the flags `denyoom` and `module`; in RESP3, sets and maps.
- **`MEMORY STATS` has Redis's fields**, `keys.count` and `peak.allocated` among
  them, with numbers as integers and a map in RESP3; KiviDB's own follow them.
  `INFO` has `pubsub_channels`, `pubsub_patterns`, `pubsubshard_channels`,
  `number_of_functions`, `number_of_libraries`, `total_system_memory`,
  `server_time_usec`, `lru_clock`, `allocator_frag_ratio` and others.

### Fixed

- **`HSCAN`, `SSCAN` and `ZSCAN` return every member to a client that deletes
  each page before it asks for the next.** A table that shrinks during the scan
  keeps its members in the order the cursor follows.
- **Scripts: `struct.unpack` with `c0` returns the string and not its length
  before it**, as Redis does: `struct.unpack('Bc0', v)` gives the string and the
  next position. `math.min` and `math.max` take a string that reads as a number
  for that number.
- **`SORT` with `BY` and `ALPHA` orders by the bytes of what the pattern finds.**
  Without `ALPHA`, equal weights are ordered by the elements, and a weight that
  is no number is an error, as in Redis. A `BY` pattern without a `*` leaves the
  order as it is, and `DESC` turns that of a list or a sorted set round; a set
  that is stored, or sorted by a script, is ordered by its members' bytes.
  Numbers are read as scores are, in hexadecimal too. A `SORT ... STORE` in a log
  that 1.3.0 or earlier wrote stores what it stored there.
- **`CLIENT REPLY` in a transaction is queued, and works from where `EXEC` runs
  it.** `CLIENT REPLY SKIP` straight after another skips the reply of the
  command after the second.
  One that is refused changes nothing, and `RESET` turns replies on.
- **32-bit builds** (i386 and other 32-bit targets) compile (#1280). CI builds one.

- **A replica waits for a full sync that takes long to make.** The master sends it
  an empty line every second until the copy is ready, as Redis does, so
  `repl-timeout` need not cover the making of it. A replica says that it takes
  them (`REPLCONF capa empty-lines`); others are sent none.
- **A full sync ends as soon as its replica has left.** A replica that closes its
  connection while its copy of the dataset is being made is let go of then, and
  the copy with it, rather than once it is complete.
- **`CLUSTER FORGET` is not undone by a heartbeat taken in at the same moment.**
  The node's own heartbeat, or another node's gossip about it, could put it back
  in the table just after it was removed, and it stayed there.
- **`SHUTDOWN NOW` ends a busy server with the Tokio I/O model** as soon as it has
  saved, with every worker thread serving clients.
- **A search index holds the last value of a field that one command names more
  than once.** After `HSET k n 77 n 52` the hash has `52`, and so do its indexes, for
  every field type (`HMSET` alike). An index made by an earlier release takes the
  hash's values when it is built again, which a restart does.
- **A value that is no vector takes the document out of the vector field's index**
  (`HSET k v x` over a vector): a KNN search finds a document by the vector its hash
  holds, and by none if the value has another length than the field's.
- **`BITOP` replaces its destination as Redis does.** An empty result deletes the
  destination, and any other is stored without the time to live it had.
- **A time series compaction gets every sample of its buckets, whatever the
  series' `RETENTION`.** A bucket is aggregated before the series is trimmed,
  and a series with compaction rules holds each bucket that reaches into its
  retention whole, so a bucket's value is the same as without a retention:
  with one shorter than the bucket, in a series quiet for longer than its
  retention, and after a late sample. Readers see only what the retention
  keeps. It takes the memory of at most one bucket more than the retention for
  each series with rules: little when the retention is many buckets, and most
  of it when it is shorter than one.
  A sample a second kept for an hour and compacted by the day takes 1.4 MB
  instead of 58 KB. Buckets closed by an earlier version keep the value they
  have, so in a rolling upgrade a master and a replica of different versions
  can hold different values.
- **`WATCH` and client tracking see a compaction change** when a write to its
  source changes it.
- **`TS.DEL` brings a series' compactions up to date.** A closed bucket
  that samples are deleted from is aggregated again from those it has left,
  and removed when it has none. When the newest samples are deleted, the
  bucket that is open again leaves the compaction until it closes. This is
  as in Redis 8.12. A command that needs samples the series' retention has
  trimmed, to aggregate a bucket again, is refused. A range that ends before
  it starts deletes nothing, and the reply is 0
  ([#1249](https://github.com/kividbio/kividb/issues/1249)).
- **Vector sets: `VSIM`'s scores and attributes in full.** Over RESP2,
  `WITHSCORES` gives each score in full (`0.8535534143447876`, `1`) rather than
  with six decimals, and `WITHATTRIBS` a null for an element without attributes
  rather than `{}`.
- **Search: `PHONETIC` and yielded distances.** `PHONETIC` takes `dm:en`,
  `dm:fr`, `dm:pt` and `dm:es` only. One name for two distances of
  `$YIELD_DISTANCE_AS` is refused, and `FT.SEARCH` writes a distance with 12
  significant digits, as `FT.AGGREGATE` does. Part of #1139.
- **ACL: `ACL DRYRUN` answers the number of arguments first.**
- **Replies of other commands, as in Redis.** `BF.RESERVE` over a key of
  another probabilistic type answers `WRONGTYPE`, and `SLOWLOG GET` refuses a
  second argument. Part of #1200.
- **A `for` loop in a script that starts at a string counts in integers**, as in
  Redis: `for c = redis.call('HGET', k, f), 1, -1 do` builds `'lock:' .. c` as
  `lock:1`. Scripts that keep one key for each hold of a shared lock find those
  keys.
- **`SADDEX` with the TTL a member has answers 0**, and sends nothing to
  replicas and the AOF. Only the members it changes are sent and announced.
- **An empty `SINTERSTORE`, `SUNIONSTORE` or `SDIFFSTORE` announces `del` alone**,
  and nothing where there was no destination. `SORT ... STORE` announces
  `sortstore`, or `del`.
- **A command that changes nothing leaves a `WATCH` on its key alone**, for
  `SADDEX`, `SEXPIRE`, `SPERSIST`, `HEXPIRE`, `HPERSIST` and their siblings,
  `HSETEX` and an empty `SORT ... STORE`.
- **`CMS.INCRBY` of an item that does not fit changes nothing**, and the
  highest count is 2^32 − 1 itself, as in Redis 8.12. Only the items that were
  added go to replicas and the AOF. `CMS.MERGE` answers an overflow where a
  weighted count, or a sum on the way, passes a signed 64-bit number.
- **`TS.MGET` lists the series by key, and a selected label a series does not
  have as null**; in RESP3 it answers a map. `SELECTED_LABELS` with no label,
  both label options, and a filter that cannot be read are errors.
- **An aggregation without `EMPTY` leaves out a bucket with nothing to count**:
  one that has only NaN samples, or none for `countNaN`. With `EMPTY`, `last`
  over such a bucket is the value before it.
- **Scripts: `tonumber` of a string at the end of the 64-bit range is the double
  Redis has**, so `9223372036854775807` compares as the score a sorted set
  keeps for it.
- **`VADD`, `VREM`, `VSETATTR` and `VISMEMBER` answer a boolean in RESP3**, as in
  Redis, and `VINFO` of no key a null array in RESP2.
- **`FUNCTION LIST` gives the flags as simple strings in RESP2 too.**
- **A message a script publishes on a master reaches the subscribers of its
  replicas**, as one from a client or a transaction does, and as in Redis. The
  stream carries the `PUBLISH`, which every version applies.
- **`FT.AGGREGATE` and `FT.HYBRID` give values of any bytes as they are**, and
  group, sort and measure by them, text or not. `FT.SEARCH` sorts by them too.
- **`FT.AGGREGATE` and `FT.HYBRID` over JSON load what the path finds**, as
  `FT.SEARCH` returns it: an array as JSON, and the first of several values.
  `LOAD` takes a path the schema does not have, and `LOAD *` gives the document
  under `$`. A group by a field with several values goes by the first of them;
  1.3.x grouped by all of them, joined by commas.
- **The steps of `FT.AGGREGATE` and `FT.HYBRID` read a field by the name `LOAD
  ... AS` gives it**, as in Redis: `LOAD 3 $.price AS pp APPLY "@pp*2" AS d`.
- **`DIALECT 3` and 4 give every value a path finds, as a JSON array**, in
  `RETURN`, `LOAD` and the document under `$`; a `SORTABLE` field stays the value
  it is sorted by. A JSON boolean is `1` or `0` in the other dialects. The steps
  of an aggregation compute with the first value in every dialect, as in Redis:
  `@price * 2` is `20` where `price` shows as `[10]`. `FT.HYBRID` gives the
  values of dialect 2 whatever `search-default-dialect` says.
- **Expressions pass over a `:` between tokens**, as in Redis: `@score: > 3` is
  `@score > 3`.
- **A node's part of a clustered search is counted in `INFO commandstats` as
  `_ft.search` or `_ft.aggregate`**, apart from the searches clients sent to it.

### Changed

- **`hll-sparse-max-bytes` is checked as Redis checks it.** A value Redis refuses
  (`-1`, `abc`, `1.5`, more than 9223372036854775807) in the config file or
  on the command line now stops the server at startup, naming the line, and
  `CONFIG SET` refuses it. Check the value before upgrading.

- **Switch to `hll-write-format redis-sparse` only once every node runs
  this release.** Releases from 1.2.0 read sparse HyperLogLogs but write one
  dense when a write changes it, 1.1 cannot read them, and 1.2 and 1.3
  refuse `redis-sparse`. Upgrade with the setting as it is, replicas first,
  then switch every node in the order
  [PERSISTENCE.md](docs/PERSISTENCE.md#hyperloglogs-and-hll-write-format)
  gives, which keeps a crash in the middle from replaying earlier writes
  under the new setting. To go back to 1.2 or 1.3, switch every node to
  `redis` the same way first.
- **A search across a cluster covers a handover.** A search that runs while a
  master hands its slots to its replica is run again, and counts the documents of
  those slots once. A replica answers searches after a full sync once its indexes
  are filled, also when its link to the master ends meanwhile.
- **With `maxmemory` set, throughput on many cores is that of a server without a limit.** The check
  every command makes against the limit adds up the threads' counters only when memory has moved by
  enough, or once a millisecond. On 48 cores of a c7i.metal-24xl, 100-byte values at pipeline 16
  with ten reads for each write: 39.4M operations a second against 35.1M in 1.3.1, and 25.5M
  against 21.9M on 24 cores. 1.3.1 without a limit serves 39.3M and 25.5M there.
- **The events that name hash fields need the class `h` in
  `notify-keyspace-events`**, as in Redis: `hT` or `AT`, where `T` alone
  publishes nothing. `K` and `E` need not be there. Add `h` to a setting that has
  only `S`, `T`, `I` or `V` before upgrading.
- **Errors of `TS.*` start with `ERR TSDB:`**, as in Redis 8.12, `TS.GET` of a
  key that is not there is one, and `TS.QUERYINDEX` answers a set in RESP3.
- **`FT.AGGREGATE ... GROUPBY 1 @number REDUCE COUNT 0` counts from the
  index (part of #1227).** Grouped by one NUMERIC field of an index on
  hashes, with no reducer but `COUNT`, the documents a query matches are
  counted from the numbers the index holds, where each one's hash was read.
  Over #1227's 2,000,000 hashes it takes 13 ms, from 945, and 7 ms, from
  363, over `@age:[20 40]` (Apple M3 Pro, `--threads 4`); the other clients
  of its thread wait that much less. Only documents without a number in
  the field are read. The reply is the same, and so are the other
  reducers, whose documents are read as before, as they are while a hash
  of the index has fields with a time to live.

## [1.3.3] - 2027-01-01

See [docs/releases/v1.3.3.md](docs/releases/v1.3.3.md) for who should upgrade.

### Added

- **`GEOSEARCH` and `GEOSEARCHSTORE` take `BYPOLYGON`**, as Valkey 9 does:
  the members inside a polygon of three corners or more, with distances in
  metres from the middle of its corners.

### Fixed

- **The `CONFIG SET` that turns the slow log on is logged**, as in Redis, when its time
  reaches the new `slowlog-log-slower-than`.
- **`CLIENT TRACKING ... REDIRECT` takes the client's own id**, as in Redis: a RESP2
  connection tracks, redirects to itself and subscribes to `__redis__:invalidate`,
  as the client-side cache of cashews does.
- **`CLIENT KILL` of a client answers once its connection has ended**, on Linux. Whoever
  reads the answer finds it closed at once, as with Redis: clients that look at their
  socket before they use it, as phpredis does, connect again or report it there. A
  replica's link, and the client's own connection, end after the answer.
- **A connection of a restricted ACL user that ends with a reset is counted no more.**
  While such users are connected, every command asks the ACL more.
- **ACL: a key or channel pattern may be empty.** `~`, `%R~`, `%W~` and `&` match
  the empty name only, as in Redis, and `ACL CAT <category>` names commands in lower
  case.
- **`SLOWLOG GET` entries have eight elements**, as in Redis 8.10. The eighth, the CPU
  time, is 0: not measured.
- **`VADD` of an element the set holds keeps its attributes**, as in Redis, unless
  `SETATTR` gives others; `SETATTR ""` takes them away.
- **`GEOPOS` answers a null array for a member that is not there** over RESP2 (`*-1`),
  as Redis does.
- **`INFO all` and `INFO everything` count `keysizes` each time** where the keyspace is
  small (up to 32,768 buckets, about as many keys). A larger one gives a count up to 10
  seconds old.

## [1.3.2] - 2026-12-30

See [docs/releases/v1.3.2.md](docs/releases/v1.3.2.md) for what to do when upgrading.

### Fixed

- **A server that starts again after a crash has everything its append-only file
  holds.** A `FLUSHDB` in the log empties its own database only: data that
  `SWAPDB`, `MOVE`, `COPY ... DB`, a script or a transaction took to another database
  before it is replayed there, and function libraries are replayed whatever is flushed
  after them. The replay goes past what a flush deletes only where nothing before that
  flush can have left its database.
- **A replica goes on from the point its master saved only with the very dataset it was
  saved for.** Writing a new `dump.kdb`, as a rewrite of the append-only file does,
  removes the point beside the one before it, and a start compares every byte of the
  dump. A point saved by an earlier release is read as before.
- **With the Tokio I/O model, a master that starts deletes keys, hash fields and set
  members whose time ran out while it was down once its replicas are told of it**, as
  with io_uring.
- **Time series are found by their labels after a restart, whenever they were made.**
  `TS.QUERYINDEX`, `TS.MGET`, `TS.MRANGE`, `TS.MREVRANGE` and `TS.QUERYLABELS` find
  the series of the snapshot beside those made since.

## [1.3.1] - 2026-12-27

See [docs/releases/v1.3.1.md](docs/releases/v1.3.1.md) for what to check before upgrading.

### Upgrading

- **A script that assigns to a library table or to a global gets an error,
  as on Redis 7 and later.** `string.format = ...`, `table.insert = nil`,
  `tostring = ...`, `redis.call = ...`, `KEYS = ...`, `rawset(_G, ...)`,
  `setmetatable(string, ...)` and the like are answered `Attempt to modify
  a readonly table` (`KEYS[1] = ...` changes the script's own table, and
  works). A script that wants its own version of a library
  function keeps it in a local (`local format = function ...`) or in a
  table of its own. Reading the libraries, and keeping their functions in
  locals (`local insert = table.insert`), works on every version. Details:
  [docs/SCRIPTS.md](docs/SCRIPTS.md#what-a-script-may-do).

- **Search: expressions compare two texts as texts, as Redis does.** In `FILTER` and
  `APPLY` of `FT.AGGREGATE` and `FT.HYBRID`, `==`, `!=`, `<`, `<=`, `>` and `>=` compare
  two texts byte by byte, and compare as numbers when one side is a number: a NUMERIC
  field, a number written in the expression, or one a function, a reducer or `APPLY`
  computed. Fields of any other type, and fields that are not in the schema, are texts.
  `@code == "100"` finds `100` and not `1e2` or `0100`; `@name >= "V"` finds the names
  from `V` on; `@code < "9"` finds `10`. Write a number without quotes to compare a text
  as a number (`@code == 100`, `@code < 9`); a text that is no number is then on no side
  of it. Two TEXT fields that hold numbers are two texts: `@qty * 1 < @max * 1` compares
  them as numbers. A `FILTER` given to `FT.CREATE` compares this way too. An index made by an
  earlier release keeps its documents and the meaning its `FILTER` had there: to have
  it read as it is read now, drop the index and create it again.
- **Search: `FT.AGGREGATE` refuses a word it does not know, as Redis does.** An
  expression is one argument (`FILTER '@t == "US"'`): sent as several, it is answered
  `Unknown argument`, and so is a clause that is misspelt. `INKEYS` and `INFIELDS`,
  which `FT.AGGREGATE` does not have here, are refused.
- **Search: a snapshot, a log and a stream can hold an index `FILTER` that 1.3.0 does
  not read.** 1.3.0 refuses a snapshot with one (single quotes, `^`, or a comparison or
  an escape it reads otherwise). A replica that runs 1.3.0 and gets the `FT.CREATE` of
  one in the stream logs a warning and goes on without that index. Upgrade replicas
  before their master, and keep a copy of the snapshot from before the upgrade if you
  may go back.

### Added

- **Scripts: `server`, Valkey's name for `redis`.** A script, or a library's code, can
  say `server.call(...)`, `server.pcall(...)`, `server.sha1hex(...)`,
  `server.error_reply(...)`, `server.log(...)` and the rest, as Valkey's scripts do: it is
  the same table as `redis`, in every VM (`EVAL`'s, the functions', each thread's own,
  and the ones made after `SCRIPT FLUSH` and `FUNCTION FLUSH`), and read-only as it is.
  A script that has a `server` of its own (`local server = ...`) keeps it. A script that
  calls through `server` is read for the keys it touches as one that calls through `redis`.
  The version constants are Redis's: there is no `server.SERVER_NAME` or
  `server.VALKEY_VERSION`. See [docs/SCRIPTS.md](docs/SCRIPTS.md#what-a-script-may-do).

### Changed

- **`GET` of a value of 64 KB or more is written from the value itself.** The reply is not
  built in memory first, and the value's shard is not locked while it is copied: in LMCache's
  own benchmark (8 connections, loopback, a c7i.8xlarge) 32 MB `GET`s from a server on one
  core go from 0.84 to 5.5 GB/s, on four cores from 3.0 to 18. The client is sent the value
  as it was when the command ran, whatever is done to the key meanwhile. A connection writes
  such a reply before it runs its next command, so a pipeline of them holds one value at a
  time; other clients of the thread are served between two writes of at most 1 MB (4 MB on
  a server with one worker). The reply is built in memory in a script or in `MULTI`, for the
  other commands that reply with values, and where `client-output-buffer-limit` sets a limit
  for the client's class (`normal` has none by default).
- **`SET` of a value of 1 MB or more (128 KB on the Tokio I/O model) is read into the memory
  the key keeps.** The value goes from the socket to its place, without the connection's
  buffer and a second copy between: in the same benchmark 32 MB `SET`s to a server on one
  core go from 1.0 to 2.2 GB/s, on four cores from 3.5 to 8.5. A length that is only
  declared reserves 32 MB at most, and takes none of it before the bytes come. In `MULTI`,
  and for other commands, a large argument is read into the connection's buffer.
- **Hundreds of busy connections to a worker thread are served in turn, and faster, on the
  Tokio loop**, which is what runs where io_uring is not allowed, as under Docker's
  default seccomp profile. Each connection that is ready has its turn in every round,
  however many there are: with one worker and 500 connections at full load the p99 of
  `GET` is 4 ms, against 67 ms in 1.3.0. A busy worker that is the only one (`--threads 1`)
  writes the replies of the requests that were ready one after another once they have run,
  as Redis does, and what is pushed to a client meanwhile (a key it tracks has changed)
  still follows its reply. What it costs: with two workers and 2,000 unpipelined
  connections at full load `GET` is 4 to 10 % slower and `SET` 5 to 8 %, at a p99 four to
  five times lower; and where 1,000 connections keep one worker busy with pipelines,
  another client's request waits as long as theirs do: a `PING`'s median rises from 3.1 to
  16.7 ms and its p99 falls from 174 to 18 ms. The numbers are in
  [docs/PERFORMANCE.md](docs/PERFORMANCE.md#hundreds-of-busy-connections-on-the-tokio-loop).
- **Pipelines: the keys of the next 16 requests are looked for ahead**, on both I/O loops,
  so that a pipeline over a large keyspace does not wait for memory at each key.

- **Scripts: library tables and globals are read-only, as in Redis.** The
  globals, every library table (`string`, `table`, `math`, `os`, `redis`,
  `cjson`, `cmsgpack`, `bit`, `struct`) and the metatables behind them
  cannot be changed by a script or a function: not by assignment, `rawset`,
  `setmetatable`, the `table` functions, `load`, nor through
  `getmetatable`. The answer is Redis's, `Attempt to modify a readonly
  table`. It holds in every VM: `EVAL`'s, the functions' (while a library
  loads and when a function is called), each thread's own with
  `lua-parallel-scripts`, and the ones made after `SCRIPT FLUSH` and
  `FUNCTION FLUSH`. `getmetatable` of a script's own table gives that
  metatable itself, and `getmetatable` of a library gives nil, as in Redis.
  A script that assigns `_ENV` has that environment for that run only. See
  Upgrading.
- **What a script changes with `collectgarbage` ends with the script.** A
  collector it stops, tunes or switches to another mode is as a new VM has it
  once the script ends, however it ends. The options and what they return are
  Lua 5.4's.
- **A `SCRIPT FLUSH` that arrives while a script holds the VM replaces the
  VM when that script ends.**
- **The connections of a busy BullMQ queue are served by one worker thread, and busy
  queues are spread over the threads (`lua-connection-affinity`, on by default).** Scripts
  on one hash tag run one at a time; from one thread no reply is handed to another and the
  tag's values stay in one CPU's cache. On io_uring, in builds with Lua, a connection that
  does little else than send scripts of 8 µs or more on one tag, several together, moves to
  the tag's thread between two requests, once in ten seconds at most, and goes back when it
  sends them one at a time or when that thread has no time left and the tag is better served
  by several. BullMQ's workers and producers send theirs so. A thread with little time left
  gives one of its busy tags to a thread that has more, also when a tag has one connection
  only, as with one BullMQ worker process for each queue. A connection that sends one
  script at a time stays where it is, and so does one that runs no scripts, is in a
  transaction, watches keys, is subscribed or in `MONITOR`, tracks keys or has replies off.
  `INFO stats` counts the moves (`scripts_connections_moved`).
  `lua-connection-affinity no`, also with `CONFIG SET`, turns it off, and connections go
  back as they run their next script. See
  [SCRIPTS.md](docs/SCRIPTS.md#connections-of-a-busy-tag).

- **`cjson.encode` and `cmsgpack.unpack` in scripts take a fraction of the time.** They
  read and make Lua's values where they are, on its stack. The text, the values and the
  errors are the same; a value of an unusual kind (a table with a metatable or with mixed
  keys, a fraction, nesting deeper than 32) is encoded or decoded as it was. BullMQ, which
  calls them for every job it adds, adds about a quarter more jobs a second to one queue.

- **Scripts on different hash tags wait for each other less often.** A script that runs
  beside others holds the write order of every key it declares until it ends. The order
  is kept by a table of locks that keys are hashed to; in a build with Lua, the keys of a
  hash tag have 16 places of their own there, so scripts on two tags (two BullMQ queues of
  a dozen keys each, say) meet on none of them, unless the two tags share one of the 1,024
  locks of tags. The table is 128 KiB, and 32 KiB in the default build.

- **Time series: compaction rules kept as 1.1 kept them are linked on a
  master.** A node that starts as a master on a `dump.kdb` or AOF base in
  which rules sit on their source alone and no series names its source
  gives each such compaction its source, as `TS.CREATERULE` gives it, with
  writes held, and sends each link to its replicas and its AOF as
  `TS.CREATERULE`. A node that starts as a replica links nothing on its own
  and takes the links from its master; it links them itself when it is
  promoted (`REPLICAOF NO ONE`, Sentinel, cluster failover). Data saved by
  1.2 and 1.3 is read as it is.
- **Time series: a promotion inside a transaction always ends.** A replica
  holding compaction rules as 1.1 kept them, promoted inside `MULTI`/`EXEC`
  (as Sentinel promotes), refuses writes until a thread of its own has
  linked the rules with writes held. If that thread stops before it gets
  there, the promotion ends all the same: the node takes writes as a
  master, says so in the log, and links the rules at its next start as a
  master. A `REPLICAOF host port` that arrives first makes the node a
  replica, demoted as a master (it keeps where its own stream stands), and
  the thread then neither links nor makes it a master; it ends only the
  promotion it was started for.
- **Time series: compaction links a stopped thread leaves are made while
  the node runs.** On a master whose thread making the compaction links
  (rules kept as 1.1 kept them) stops before it is done, the replication
  hub's once-a-second clock starts another: at the next second, then 2, 4
  and up to 64 seconds after the one before while each stops again, never
  while a linking thread runs, with one line in the log. The thread a
  master starts at its first write after a saved resync point compares,
  once it holds writes, the dataset it read the rules from with the one the
  node has: when a full sync and a promotion came in between, it reads the
  rules again and links those. A rule whose source a client renamed, moved
  to another database or swapped with `SWAPDB` after the rules were read is
  linked on its source as it is then: with writes still held, the rules are
  read again and those not read before are linked.
- **Replication: role changes inside `MULTI`/`EXEC` while a full sync or
  a save runs on the node.** `EXEC` answers at once.
  - `REPLICAOF NO ONE` (as Sentinel promotes) and `CLUSTER RESET` answer
    `OK`. Until the full sync or the save is done, the node reports itself
    a master (`ROLE`, `INFO`), applies nothing more from its old master,
    and refuses writes (`READONLY`) and `WAIT`; a replica that connects
    meanwhile is refused and tries again. Then the promotion completes. A
    `CONFIG REWRITE` in that time keeps the `replicaof` line, and the file
    is written again without it once the promotion completes, so a node
    restarted before then starts as the replica it still is. If the full
    sync dropped the dataset and could not load the master's, the
    promotion is not completed: the node stays a replica and refuses
    writes. A `REPLICAOF host port` in that time supersedes the promotion.
  - `REPLICAOF host port` and `CLUSTER REPLICATE` answer an error while a
    full sync is putting a dataset in place, and `CLUSTER FAILOVER
    TAKEOVER` while a full sync or a save is under way, with the node left
    as it was (no epoch is claimed): send them again outside the
    transaction, or later.
  - Outside a transaction each of these waits for the full sync or the
    save, as it does today. `CLUSTER REPLICATE` and the cluster bus do not
    each start a session for the same change of master.
- **Replication: `repl-timeout` also covers a replica receiving a full
  sync.** The master writes the payload in writes of at most 4 MB and notes
  each time the replica takes part of it; a replica that takes no part of it
  for `repl-timeout` is disconnected, with a line in the log, and the
  payload and the writes queued for it are freed then. A replica that takes
  the payload slowly but steadily is kept, however long the whole transfer
  lasts. A replica that closes its connection during the transfer is
  disconnected at once. Both I/O models.
- **Cluster: the claim a master keeps for its replicas' full syncs follows
  its latest config epoch.** When a master's config epoch moves twice in a
  moment (two epoch collisions handled at once on two bus connections, as
  a cluster formed with `CLUSTER MEET` alone can see), its claims reach the
  replication hub in the order their epochs were read. The claim the hub
  keeps and sends ahead of each full sync's dataset is then at the epoch
  the master's heartbeats claim, and a replica that syncs in full later
  claims its master's slots at that epoch when it stands for election. The
  other masters, which heard the slots at that epoch, grant it their votes.
- **The builds with Lua: memory freed right after an idle hand-back goes
  back at the next one.** Two quiet seconds after a busy period the
  workers hand their free pages back, and the gap that is left between
  RSS and what is allocated is held as what a hand-back cannot return.
  That gap is measured a quarter of a second later, and only if the
  server stayed quiet meanwhile: when a burst of connections arrives in
  that moment, what it frees is counted for the hand-back that follows
  the burst, and RSS comes down without a `MEMORY PURGE`.
- **Slow log: a command that waited has its own time.** A command whose
  connection waits for work on another thread, or that blocks, is logged with
  the time it took and waited, whatever other commands ran on its
  connection's thread meanwhile.
- **`FT.DROPINDEX ... DD` is not raced by a compaction of the index it drops.**
  An HNSW graph is not compacted while the documents of its index are deleted
  with it: the new graph would never be searched, and building it takes a CPU
  from the searches and the deletes, each of which is then made twice.
- **Vector index: a vector written while KNN searches keep the server busy is
  written without waiting behind them.** While vectors are being written and KNN
  `FT.SEARCH`es of 0.3 ms or more on average keep the workers busy, the searches
  and the links of the written vectors run on threads of their own, as many as
  `--threads`; every search measures a written vector from the moment its write
  is answered. While searches wait, links have a third of those threads' time,
  and a client that writes as fast as it is answered is held to their pace. With
  1,536 dimensions and 4 workers, unfiltered or with a filter that lets in a
  tenth: one writer at 500 writes a second beside 32 searchers completes them
  where it completed 141 and 20 (Redis 8.12: 318 and 46), with 29 and 30% fewer
  searches; one writer with no pace makes 567 to 660 writes a second (before: 22
  to 285), with 25 to 38% fewer searches. Many writers beside few searchers lose
  writes and the searches gain: 8 writers beside 8 unfiltered searchers make 555
  writes a second for 1,358, and the searches go from 1,540 a second to 3,628.
  Shorter searches (128 and 384 dimensions unfiltered, a filter that lets in 100
  documents) and the links beside them stay on the workers, and with no vector
  written, or with vectors written to FLAT indexes in transactions only, nothing
  changes. The slow log's time for such a search or write includes what it
  waited. `scripts/perf/knn-writes.sh` measures it.
  Fixes [#1209](https://github.com/kividbio/kividb/issues/1209).

- **A checkpoint's turn-over moves the log aside, and syncs the directory, before
  the new log takes its name.** The checkpoint writes and syncs the new log, moves
  `appendonly.aof` to `appendonly.aof.prev` and syncs the directory before writes are
  held; the writer goes on appending to the same file. At the turn-over the new log
  takes the name `appendonly.aof` (one rename with the log locked, in place of
  two), and the directory is synced before any of its writes is reported synced. A
  power failure at any step leaves every log the dataset on disk goes on from under
  `appendonly.aof`, `appendonly.aof.prev` or `appendonly.aof.rewrite.tmp`. A
  checkpoint that fails before its turn-over gives the log its name back; if it
  cannot, writes go on to `appendonly.aof.prev`, `aof_current_size` reads it, and the
  next checkpoint turns the log over from there. From the move to the turn-over the
  log is `appendonly.aof.prev` only: a copy of the data directory made then must take
  it with `dump.kdb`. One more directory sync per checkpoint, made with nothing held;
  the write path is unchanged. The files are those 1.3.0 writes and reads.
- **A start with the AOF on stops on a checkpoint's new log without its old log.**
  `appendonly.aof` on a later save number than the one on disk, with no
  `appendonly.aof.prev` beside it, stops the start also when there is neither a save
  number (`dump.kdb.gen`) nor a dump on disk, as at the first checkpoint in a data
  directory, as it does after one has finished. A dump and a log without
  `dump.kdb.gen`, as a restore leaves them, load as they are.
  The message names the files found, the length the new log records for the old log,
  and the two ways on: put `appendonly.aof.prev` back and start again, or move
  `appendonly.aof` out of the data directory and start from `dump.kdb`. The files are
  left as they are.
- **The compatibility, client smoke and Sentinel workflows compare with Redis 8.12.2.**
  The three workflows pin `redis:8.12.2` by digest in place of 8.10.3. The nine client
  libraries get the same replies from both servers, Sentinel fails KiviDB nodes over,
  and no check of the compatibility harnesses passes on Redis 8.12.2 and fails on
  KiviDB, so the lists of allowed differences stay as they are. Redis's own test
  suite in `ci.yml` stays at 8.10.2.
- **Disk snapshots can capture one large hash in parallel.** Hashes with
  at least 65,536 fields share the capture workers and spill files with
  large sorted sets. Workers can start on whole collections while others
  still walk their shards. With two shard workers the first to finish
  can take part of the other worker's remaining shards. Empty databases
  need no capture thread under the write gate. The snapshot format stays
  the same.
- **Disk snapshots can capture a large packed list in parallel.** With
  at least four capture workers, a packed list of 131,072 or more
  elements can use multiple workers. Workers divide the elements as
  evenly as whole chunks allow, including after removals. List order
  and the snapshot format stay the same. With at least four slots all
  scanning shards, each worker can hold the first four 1 MiB buffers
  of ordinary packed lists while filling a fifth, within the existing
  spill budget.
- **Disk snapshots can capture one large sorted set in parallel.** With
  at least two capture workers, a sorted set of 131,072 or more members
  can use more than one worker. Ranges are written in rank order, including
  ties, so the snapshot format stays the same. `aof_last_rewrite_workers`
  can now exceed one even for a database with a single key.

### Fixed

- **A start on a Redis data directory refuses when it would not read the data.** Redis 7
  and later, and Valkey, keep the append-only file in a folder, `appendonlydir/`, which
  KiviDB does not read: a start with no `dump.kdb` there would give no keys, or the keys of
  an older `dump.rdb`, and the server would answer as if that were the dataset. It exits
  with status 1, changes nothing, and names the folder and three ways to go on: `SAVE` in Redis, a clean
  stop and the folder moved away; an empty directory with `REPLICAOF` to the running
  Redis; or the folder moved away to start without its data. It starts when `dump.rdb`
  was saved after the last write to every file in the folder (the `ctime` inside the
  file, which a copy keeps, against the files' times), or the folder holds no data. The
  same holds for `appenddirname` in the configuration file and for an `appendonly.aof`
  of Redis 6 or earlier that begins with an RDB preamble. A directory with a `dump.kdb` is
  KiviDB's and is not checked; a node with `replicaof` logs a warning instead. See
  [docs/MIGRATING_FROM_REDIS.md](docs/MIGRATING_FROM_REDIS.md) and
  [docs/PERSISTENCE.md](docs/PERSISTENCE.md#a-directory-redis-wrote).
- **Search: the strings of `FILTER` and `APPLY` are read as Redis reads them, and an
  expression is read whole or refused.** In `FT.AGGREGATE`, `FT.HYBRID` and `FT.CREATE
  ... FILTER`, a string is in double or in single quotes and ends at the first quote of
  its own kind that is not escaped: `@t == "a\"b"`, `@t == 'a"b'`. `\\`, `\$`, `\*` and a
  backslash before other punctuation are escapes, and `\n` or `\x` are two characters.
  A string that is not closed, a character that is no part of an expression, something
  after its end, a function that does not exist or one with too few or too many
  arguments is an error, such as `Syntax error at offset 6 near '$p'`, given before any
  row is read; so is `AS` with no name. A field's name takes escapes (`@a\.b`) and
  letters that are not ASCII, `^` is a power, and `case` is `if`. See
  [docs/SEARCH.md](docs/SEARCH.md#expressions).

- **Search: an index's `FILTER` means what it meant where it was made.** One made by
  1.3.0 or earlier is read as those releases read it, from a snapshot, the log, a master
  or another node of a cluster: a string has no escapes (`"a\-b"` is `a\-b`), a field's
  name can end in `-`, `case(...)` gives nothing, and two texts that read as numbers
  compare as numbers. One made by this release is read by its rules everywhere. An index
  whose `FILTER` cannot be read does not stop a start: the log names it, it holds no
  document, and the rest is loaded.

- **Search: an expression costs what its parts cost.** Each part is evaluated once for a
  row, however deep it is (`exists(exists(...))`). The texts that `+` and `format` make in
  one query, over what its rows hold, come to 256 MB at most, and past that the query is
  an error. `TIMEOUT` holds within a row whose texts are large, and an expression of more
  than 1024 parts is refused once that many are read.

- **Search: `COUNT` and `COUNT_DISTINCT` give numbers to the steps after them, and the
  NUMERIC fields and scores of `FT.HYBRID` are numbers in its steps**, written as
  `FT.AGGREGATE` writes them (`5.5` for a field that holds `05.50`), as in Redis. A text
  that begins with a control byte is the same text after an `APPLY`.

- **Search: a `$name` in a quoted phrase of a text query is text, not a parameter.** A
  parameter is named outside quotes, as in Redis: `$p`, `@title:$p`.
- **Over TLS a reply is sent whole at once, also to a client that reads slowly.** The same
  holds for messages, a replica's stream and what cluster nodes send each other: what is
  written is handed to the socket whole, however full that is.

- **Search: in a TAG filter an escaped or quoted character is a character of the
  tag, as in Redis.** `@country:{US\*}` and `@country:{"US*"}` find the tag `US*`,
  and `{US*}` and `{"US"*}` the tags that start with `US`. `{\$US}` and `{"$US"}`
  are the tag `$US`, and `{$US}` a parameter. `{\*}` is the tag `*`. An escaped
  space at an end of a tag is kept (`{US\ }`). In quotes, and in a tag given as a
  parameter, a backslash before punctuation or a space is an escape, and before
  anything else a character: with `PARAMS 2 c "US\*"`, `{$c}` finds the tag `US*`,
  and `{"a\b"}` finds `a\b`. The same in `FT.SEARCH`, `FT.AGGREGATE`, `FT.HYBRID`,
  `FT.PROFILE` and `FT.EXPLAIN`, on `HASH` and `JSON` and in every dialect. See
  [docs/SEARCH.md](docs/SEARCH.md#tag-clauses).
- **A node that starts from a checkpoint's old log indexes the documents of
  every index the log creates.** A checkpoint moves the log to
  `appendonly.aof.prev` and starts a new one; killed before its snapshot is
  in place, the node replays the old log at its next start, and then the new
  one. Every index there is after that is filled from the documents, also
  when nothing was written to the new log: `FT.SEARCH` finds each document
  once, and `FT.INFO` counts it, from that start on.

- **Cluster: a master that starts serves its slots once it knows that they are
  still its own.** A master down for longer than the node timeout may have been
  replaced by a replica, and hears so from the other nodes. Until enough of
  them have answered it, it answers commands on its keys and searches with
  `CLUSTERDOWN The cluster is down`, as Redis does after a start, and
  `cluster_state` is `fail`; so it acknowledges no write that would go when it
  follows the new owner, and answers no read from before that owner's writes.
  Nor does it send its dataset to a replica, hand slots over or take any. It
  asks every node it knows as its cluster bus starts, and a node of this version
  answers whether the slots are still its own: once all have said so, a few
  milliseconds after a start with every node up, it serves them. It does not
  wait for a node that the others hold failed. With a node that does not answer,
  or one of an earlier version, it waits two seconds from when enough masters
  have answered, as Redis does after every start; it waits for those masters as
  long as it takes, or two node timeouts with `cluster-require-full-coverage no`.
  `FLUSHALL` and the other writes that name no key are refused meanwhile too. A
  cluster of one node does not wait. See
  [docs/COMPATIBILITY.md](docs/COMPATIBILITY.md#differences-you-may-notice).
- **Cluster: a takeover at its master's own epoch keeps the slots, whatever
  order the master's heartbeats come in.** A replica that takes its master's
  slots over at a config epoch the master had taken unannounced keeps them,
  and the master, once back, follows it. A heartbeat the master sent before
  it did so, and that comes after the one that says it is a replica, is
  taken by no node as a takeover of its own: the replica stays the shard's
  master, and the other nodes keep it as the owner of the slots.
- **A full sync from Redis waits for as long as the snapshot takes.** While
  Redis makes the snapshot it sends the waiting replica an empty line every
  second, before the reply to `PSYNC` and before the payload. A KiviDB
  replica takes each one as a sign of life that starts `repl-timeout` again,
  as Redis's own replicas do, so a dataset whose snapshot takes more than a
  second syncs on the first attempt. A master that sends nothing for
  `repl-timeout` is still given up, and any other unexpected line ends the
  sync. The same holds for Valkey.
- **A search across a cluster counts each document once while slots move.**
  Each master's part of `FT.SEARCH` (KNN too), `FT.AGGREGATE` (cursors too),
  `FT.TAGVALS` and `FT.INFO` comes with the slots that master served while the
  part was read. When slots move from one master to another meanwhile
  (`CLUSTER MIGRATION`, a failover), and two masters or none answered for one,
  the node that merges the parts waits, asleep, until both know who has it, and
  runs the search again, so that totals, pages and groups hold each document
  once. It does so twice at most, and for at most 3 seconds or the query's
  `TIMEOUT`; after that it answers with what it has, and logs a warning. For up to
  5 seconds after a search that was run twice more, that node runs none again. A
  search that no moving slot touches is run once. In a reshard that moves a
  slot key by key (`MIGRATE`), a key that has gone ahead of its slot is found
  again once `CLUSTER SETSLOT NODE` has given the slot to its new owner. Beside masters of an earlier release, or
  where `masteruser` may not run `CLUSTER`, the parts are merged as they come.
- **Masters that search a cluster at the same time do not wait for each other.**
  The master that is sent a `FT.SEARCH`, `FT.AGGREGATE`, `FT.TAGVALS` or
  `FT.INFO` asks the others first, on threads kept for that, while the client's
  command waits asleep and holds no thread that serves clients and none of the
  locks that transactions, scripts and writes of several keys take. It reads its
  own part once theirs are in. So searches sent to several masters at once
  complete in milliseconds on both I/O models, beside `EXEC`, scripts, `MSET` and
  `DEL`, with any number of `--threads`. Each master is asked at most 16 things at
  a time by another (`--threads`, if that is more); further searches wait in
  order, and one whose `TIMEOUT` runs out before its turn, or that waited ten
  seconds for a master that answers nobody, gets an error that says so. So does
  one whose client has shut its side of the connection for writing, once it has
  waited a second for its turn: such a client cannot be told from one that has
  left. The parts gathered for searches that still wait for another master take
  about 64 MB in all; further searches begin as those are read.
  `FT.CREATE`, `FT.ALTER`, `FT.DROPINDEX`, and the alias, synonym and dictionary
  commands are sent to each of the other masters in the order they ran, one at a
  time. A master that lacks an index is given the definition that the node asking
  it has at that moment. It does not take that of an index it has just dropped
  from a node the drop has not reached yet, for 20 seconds at most; one created
  again after the drop is taken at once. `INFO commandstats`, the slow log and
  `LATENCY` count a search once, with the time it waited; `LATENCY HISTOGRAM` has
  the time without it.
- **A search is not answered from a node that may hold a part of its documents.**
  A cluster master that starts without the dataset it had (no AOF, and no
  snapshot from a clean shutdown) answers `FT.SEARCH`, `FT.AGGREGATE`,
  `FT.HYBRID`, `FT.PROFILE`, `FT.TAGVALS` and `FT.INFO` with `CLUSTERDOWN`, as it
  answers its keys, until a replica has taken over or its replicas say that they
  hold nothing either; so does a master marked failed until it has made sure that
  it owns its slots, and a replica that has not received its master's data. A
  search sent to another master gets `CLUSTERDOWN` too while one of them answers
  so. A master that starts with its data, or has no replica, answers as soon as
  it serves its slots.
  One that starts with its data after a replica has replaced it, and a replica
  that the node asked does not know to be one yet, add no document twice.
- **Searches across a cluster are answered after a failover.** A master that is
  marked failed and owns no slot, its replica having taken them over, is not
  asked for a part, and one started afresh on another's address is asked once.
  `FT.TAGVALS` gives the tags of the documents in the slots each master serves.

- **`replica-announce-ip` takes effect.** The replica sends the address to
  its master when it connects (`REPLCONF ip-address`), and `INFO replication`
  and `ROLE` list the replica by it, so Sentinel reaches a replica behind NAT
  or port mapping (#1157). A `replica-announce-ip` already in a configuration
  file takes effect with this version. After a `CONFIG SET`, the new address
  is sent when the replica next connects. The master refuses an address of
  256 bytes or more, as Redis does, and one with a comma or a control
  character, which Redis takes; the replica then replicates all the same,
  listed by the address it connects from. `CLUSTER FAILOVER` finds the
  replica's link by its node id.
- **Vector sets: `VSIM`'s RESP3 reply is Redis's.** With `WITHSCORES` or
  `WITHATTRIBS` it is a map, the scores doubles and a null for an element
  without attributes, which is what client libraries read: redis-py 8.1 fails
  on the flat array 1.3.0 sends. Over RESP2 the reply is 1.3.0's.
- **Vector sets: `VADD` refuses an infinite component** (`ERR invalid vector
  specification`) into a plain set, as into a `Q8` or `BIN` one. No distance to
  such a vector is a number, and a set that holds one can answer `VSIM`
  with an empty array; `VREM` of the element puts that right. A replica, the
  AOF and a snapshot still take one that is there already.
- **Search: `SKIPINITIALSCAN` and yielded distances.** An index of TEXT fields
  made with `SKIPINITIALSCAN` does not return the documents that were there
  before it, nor does `FT.TAGVALS` give their tags; the first write to one,
  whichever fields it names, indexes the whole document, and so does an
  `FT.ALTER` without `SKIPINITIALSCAN`. Every `VECTOR_RANGE` clause with a
  `$YIELD_DISTANCE_AS` yields its distance, under a `|` or a `~`, beside
  another and beside a `KNN` clause. Part of #1139.
- **`FT.AGGREGATE`: `LIMIT` and `MAX` beside `SORTBY`.** A `LIMIT` just before
  a `SORTBY` pages the sorted rows, as one after it does; of a `LIMIT` and a
  `MAX` the last given counts; `MAX 0` is no limit; and a `FILTER` after the
  sort takes the rows it drops off the total. Part of #1135.
- **ACL: `%R~p` and `%W~p` of one pattern make `~p`.** A user given both may
  run a command that reads and writes a key (`LMOVE`, `SMOVE`, `INCR`), and
  `ACL LIST` and `ACL GETUSER` show `~p`, as in Redis. Two different patterns
  are still taken one at a time. `%R~*` and `%W~*` make every key, and more
  patterns may follow them; `ACL SAVE` and `CONFIG REWRITE` write the two
  rules, so that a file reads back to the same user, and 1.3.0 reads it.
- **Other commands, as in Redis.** `CLUSTER SLOT-STATS` is known on a
  standalone server, where it answers that cluster support is disabled;
  `CONFIG GET` lists `replica-ignore-maxmemory`; and `SMOVE` announces an
  emptied source (`del`) before the destination's `sadd`. `--aof-preamble`
  takes `yes` and `no` as well as `true` and `false`. Part of #1200.
- **A compressed value is decoded into memory as its data arrives.** The
  strings of an RDB file, a `RESTORE` payload or a full sync that are stored
  LZF-compressed, and those of the probabilistic types, are read by one
  decoder that makes room as the data decompresses, up to the length the
  string states. One that decompresses to another length is refused (`ERR
  Bad data format` from `RESTORE`), as Redis refuses it. A string longer
  than 512 MiB, saved by a Redis whose `proto-max-bulk-len` is raised, loads
  from an RDB file or a full sync; in a payload a client gives `RESTORE` or
  `FUNCTION RESTORE` it is refused, as a client cannot write one with `SET`
  either. A replica
  asks for the memory of a full sync's payload once, ends the sync with an
  error if it cannot be had, and fills it as the payload arrives.

- **A hash given its first field TTL keeps every field for the commands that read it.**
  `HEXPIRE`, `HPEXPIRE`, `HEXPIREAT`, `HPEXPIREAT`, `HSETEX`, and `HGETEX` with a TTL,
  on a hash without field TTLs, move its fields into the hash with field TTLs that
  takes its place, and copy them when another command holds the hash at that moment.
  While a hash gets its first field TTL, `DUMP` and `MIGRATE` (cluster slot migration
  included) serialize every field, `HGETDEL` returns and removes the fields it names,
  and `RENAMENX` gives the destination every field. A hash that no other command
  holds is moved, not copied.

- **`client-query-buffer-limit` holds every client, as in Redis 8.12.** What
  counts is the argument still arriving, with its line end, and the arguments
  a transaction (`MULTI`) has queued. A client past the limit is closed with
  no error reply, after the replies it is owed, and counted in
  `client_query_buffer_limit_disconnections`. `CONFIG SET` applies to the
  requests arriving at that moment. The arguments of one request that have
  arrived whole, and the commands of a pipeline, are not added together, so
  an `MSET` of many values, or a pipeline, can come to more than the limit;
  one request holds 1 GB in all, or the limit if it is higher. For a client
  that waits (a blocking command, a pause), all it has sent meanwhile
  counts. The stream from a master is not held to the limit, and the source
  of a slot import is held to 1 GB instead, or to the limit if it is higher.

- **Every write a promoted replica takes reaches the replicas it continues.** A
  replica that becomes a master (`REPLICAOF NO ONE`, a failover) sets its own stream
  up before it accepts the first write: each write it acknowledges is in the stream
  that the old master's other replicas are continued from with a partial resync.
- **A replica keeps its replication backlog for as long as it is a replica, as in
  Redis.** `repl-backlog-ttl` counts from the moment a node is a master without
  replicas, so a node promoted after following its master for longer than that
  continues the master's other replicas instead of sending them the dataset.

- **A master that frees its replication backlog takes a new replication ID, as Redis
  does.** After `repl-backlog-ttl` (an hour by default) without a replica, a master
  stops recording its writes for replicas. Its second replication ID is cleared too. A
  replica that was away for longer than that takes a full copy when it comes back,
  whether or not another replica has attached in the meantime, and a failover that
  compares offsets prefers one that has synced since.

- **`SORT ... STORE` reaches replicas and the AOF as the list it stored.** A
  `DEL` of the destination and one `RPUSH` of the elements, between `MULTI`
  and `EXEC`, or the `DEL` alone when nothing was stored. Keyspace events on
  a replica are those of the two commands. A `SORT` in the stream of an
  earlier version, or in its AOF, runs as it came, and earlier replicas
  apply the two commands. A very large result counts by its size towards the
  replica's output buffer limit and the replication backlog.

- **A replica serves its clients while it saves.** `BGSAVE` on a replica, and
  the save after a full sync with the AOF on, hold the stream from the master
  only for the capture of the dataset and of the stream position saved beside
  it. The stream goes on being applied while the snapshot is written to disk,
  so an `EXEC` or a script on the replica, and every client behind it, is
  answered during the save. The position in `dump.kdb.repl` is that of the
  dataset in `dump.kdb`.

## [1.3.0] - 2026-12-16

See [docs/releases/v1.3.0.md](docs/releases/v1.3.0.md) for what to check before upgrading.

### Upgrading

- **Update kividb-operator to 0.7.2 before upgrading masters to 1.3.0.** A
  master that resumes from its saved replication point takes a new
  replication ID (see Changed). Operator 0.7.2 reads the old ID in
  `master_replid2` as the same stream; earlier operators treat the restart
  as a new stream and fail over.
- **The default `bind` is `* -::*`: every IPv4 address, and every IPv6
  address where the host has IPv6 (#1085).** A server started without `bind`
  takes connections over IPv6 as well as IPv4. A firewall that covers only
  IPv4 leaves the IPv6 port open: cover both, or set `bind` to the addresses
  wanted (`bind 0.0.0.0` for IPv4 only). Protected mode applies over both:
  with no password and no `bind` set, only loopback clients (`127.0.0.1`,
  `::1`) are served. A host without IPv6 starts with the default, IPv4
  only, with one line in the log. An IPv6 address in `bind` listens on IPv6
  only (`IPV6_V6ONLY`, as in Redis): `bind ::` takes IPv6 clients only, and
  `bind * ::*` takes both.

- **A `GEO` field is known only from this release on (#1004).** Create one
  once every node runs this release, replicas first:
  - a snapshot (or a full sync) that holds an index with a `GEO` field is
    refused by an earlier version, whole, rather than loaded with the field
    read as TEXT;
  - an earlier replica refuses the `FT.CREATE … GEO` it is sent, and
    answers without that index while the master has it;
  - an earlier version replaying an AOF skips the refused `FT.CREATE`, as
    it skips any record it cannot apply: the data is all there, the index
    is not;
  - in a cluster with an earlier master, a query with a `GEO` clause or
    `GEOFILTER` is an error (that master refuses its part), not a partial
    reply.

- **A `GEOSHAPE` field is known only from this release on (#1096).** Create
  one once every node runs this release, replicas first: an earlier version
  refuses a snapshot (or a full sync) that holds an index with one, whole,
  rather than load the field as TEXT, and refuses the `FT.CREATE … GEOSHAPE`
  it is sent or replays. Snapshots without one load as before, and files of
  1.2.2 load as they are.

- **Cluster: masters vote on when the slots a replica claims came to its
  master.** Asked for its vote, a master refuses it to a replica that claims
  a slot of its master at an older epoch than the slot came to the master
  at; the replica stands again without that slot. Each master keeps
  `<cluster-config-file>.came-at` beside `nodes.conf`; one that starts
  without it takes each slot to have come at its owner's config epoch. `CLUSTER FAILOVER TAKEOVER` takes the master's
  slots without asking the other masters, whatever the replica holds of
  them: use `FORCE` where the vote should decide.

- **A query that names no `DIALECT` is read in dialect 1 (#247).** It is
  read in the default dialect, as in Redis: 1, which `search-default-dialect`
  (`CONFIG SET`, the configuration file) or `FT.CONFIG SET DEFAULT_DIALECT`
  changes. Until now such a query was read as in dialect 2, and the two read
  `-` and `~` differently: `-red apple` is `apple` without `red` in
  dialect 2, and not (`red apple`) in dialect 1. Nothing fails: a query
  answers with other documents or scores. Clients that send `DIALECT 2`
  (RedisVL, LangChain, ...) are not affected. To keep the old reading, set
  `search-default-dialect 2`. In a cluster, the node that is asked tells the
  others which dialect it read the query in.

- **`FT.AGGREGATE` and `FT.HYBRID` write numbers as Redis does (#247).** A
  number a reply computes, or loads from a NUMERIC field, is an integer when
  it is one, else has 12 significant digits (`2.500000` is now `2.5`,
  `0.1 + 0.2` is `0.3` and a NUMERIC `1.50` is `1.5`). A reducer with nothing
  to work on, a division by zero or the square root of a negative number
  gives `nan`, `inf` or `-inf` where `0`, an empty string or nothing was
  given; a `QUANTILE` is the value at rank `ceil(q * n)`, `AVG` is over the
  values that are numbers, and a group's columns come in the order its
  `GROUPBY` names them (they were sorted by name). A client that reads the
  values as numbers gets what they were to 12 digits; one that compares the
  text sees the change. A cluster of 1.2 nodes and 1.3 nodes keeps working
  (a coordinator asks for numbers as they are held, and an older one is
  sent their text).

- **Indexes made with `NOFREQS` and `PHONETIC` before this version (#247).**
  `NOFREQS` was accepted and ignored. A snapshot written by an earlier
  version does not say an index has it, so one loaded from such a snapshot
  keeps counting frequencies; one rebuilt from an AOF with no snapshot part
  (`FT.CREATE ... NOFREQS` replayed) does not. To have the option in force
  everywhere, make such an index again. `PHONETIC` was kept and did
  nothing: a field made with it now holds an extra term for each word of
  three bytes or more (indexed again as the data loads, so the first start
  of this version takes a little longer and the index a little more room),
  and queries on it find words that sound alike, with scores that change.
- **Compressed snapshots are opt-in (#879): nothing changes on upgrade.**
  `rdbcompression` defaults to `no`, and the snapshots 1.3 writes are the
  plain ones 1.2 reads, so a rollback to 1.2.x keeps working. Before
  turning on `rdbcompression yes`, know that KiviDB 1.2.2 and earlier
  cannot read what it writes: `dump.kdb`, the AOF's base and a backup's
  BASE start with `KIVIDBZ1`, which they refuse (`bad magic`) and do not
  start on, changing nothing on disk. The way back: `CONFIG SET
  rdbcompression no` and `SAVE` (or `BGREWRITEAOF` with the AOF on), or
  convert a file with `kividb kdb-decompress dump.kdb dump-plain.kdb` (a
  backup's BASE as well). Replication across versions keeps working either
  way: a 1.3 master sends a 1.2.x replica the plain image. The default is
  planned to become `yes` in a later release, once 1.3 is the oldest
  version one can roll back to.

- **Upgrade replicas before their master for time series `IGNORE`.** A 1.2
  replica passes `IGNORE` over, and cannot read a snapshot or `DUMP` holding
  a series that has it (tag 17).
- **Time series that came from 1.1: run `TS.CREATERULE` again for each
  compaction rule.** 1.1 keeps a rule on its source alone, and since
  1.2.1 a rule counts where its destination names its source (#593). A
  series written by 1.1 shows `rules []` in `TS.INFO`, and its destination
  gets new buckets once `TS.CREATERULE src dst AGGREGATION ...` is run
  again on the master; the command replicates. Buckets that close before
  that are not computed afterwards.
- **A script whose `KEYS` carry several hash tags is held to them (#871).**
  With `lua-parallel-scripts yes` (the default), such a script now runs
  beside other commands, and a key it touches that carries none of its
  tags is refused (`... outside the hash tags 'a', 'b' of its KEYS`), as a
  script of one tag's always was. Up to 1.2.2 it ran alone and could touch
  any key. The refusal comes at the call that touches the key, so writes
  the script made before it stay, as with any error in a script. Give such a key one of the script's tags, or declare a key
  without a tag so that the script runs alone; or set
  `lua-parallel-scripts no`.
- **Upgrade replicas before their master.** A master sends `BF.*` commands
  and, in a full sync, Bloom filters under a new snapshot record (tag 40);
  a replica of an earlier release cannot apply either.
- **No downgrade once a Bloom filter, Count-min sketch, Top-K sketch, Cuckoo
  filter or t-digest exists.** A snapshot or an AOF checkpoint with one in it
  cannot be read by an earlier release: 1.2.2 refuses it and does not start,
  changing nothing on disk. Delete them (or move them off with `DUMP`, which
  Redis restores, t-digests aside) before going back. Upgrade replicas
  before their master for `CMS.*`, `TOPK.*`, `CF.*` and `TDIGEST.*` too.
- **A sample time of `-0` is refused.** `TS.ADD`, `TS.MADD`, `TS.INCRBY`
  and `TS.DECRBY` answer an error for it, as RedisTimeSeries and 1.2.0 do.
- **A 1.2.x replica warns once for each idempotent duplicate.** A master
  now propagates an `XADD … IDMP` that was a duplicate (#655), and a
  replica of an earlier release refuses it ("equal or smaller than the
  target stream top item"), logs a warning and goes on: nothing is lost,
  only its `iids-duplicates` count stays behind. An earlier release
  replaying such an AOF skips those lines the same way.
- **`FT.HYBRID` answers in Redis 8.10's shape, not 1.2.x's (#767).** Code
  that reads the array 1.2.0 to 1.2.2 replied must change; redis-py and
  RedisVL read the new one, which Redis 8.4 and later send. What changes:
  - The reply is `total_results`, `results`, `warnings` and
    `execution_time`, a map under RESP3, not a count then keys and fields.
  - With `LOAD`, a row has only the fields loaded: no key, unless `LOAD
    @__key`.
  - Rows have no `text_score`, `vsim_score` or `hybrid_score` unless asked
    for: name them with `YIELD_SCORE_AS` in the `SEARCH`, `VSIM` or
    `COMBINE` clause.
  - `LINEAR` adds the raw text score and the vector similarity, weighted by
    `ALPHA` and `BETA`, with no min-max scaling, so fused scores and their
    order differ.
  - `total_results` counts the results before `LIMIT`.
  - `TIMEOUT` is taken (and `search-timeout` applies); `DIALECT` is
    refused.

  In a cluster of more than one master, `FT.HYBRID` is now refused, where
  1.2.x answered from the one node's slots without saying so.
- **The AOF's new log opens with a record of where the old log ended
  (#277).** A log written by 1.2.2 or earlier has none and loads as before.
  Going back to 1.2.x after a checkpoint of this version, 1.2.x replays the
  record as an unknown command and passes over it (it logs `[WARN]
  Replication: Replicated command error (non-fatal): -ERR unknown command
  'KIVIDB.AOF-OLD-LOG-END', with args beginning with: ...`), loading every
  write, but it counts a log holding only the record as written to: a node
  stopped cleanly then does
  not go on from its saved replication point (a replica asks for a full
  sync). A `SAVE` or `BGREWRITEAOF` under 1.2.x writes a log without it.
- **nodes.conf keeps each node's shard id (#563)**, after its address and
  hostname as Redis writes it: `ip:port@cport,<hostname>,shard-id=<id>`.
  An earlier release reading the file takes `<hostname>,shard-id=<id>` for
  the hostname, until each peer's next heartbeat says its own again; a
  cluster's shard ids converge on each master's as its nodes are upgraded.
  After a rollback with `cluster-preferred-endpoint-type hostname`, a peer
  that is down at that moment is handed out under that name in `MOVED` and
  `CLUSTER SLOTS` until it comes back.

### Added

- **Writes refused with OOM while the AOF and replication queues hold more
  than their cap are logged and counted as such.** The warning names what is
  on its way to the AOF and the replicas and the cap, in place of "nothing
  more can be evicted", and `INFO stats` counts these refusals in
  `oom_refused_queues_behind` (also counted in `errorstat_OOM`, and reset by
  `CONFIG RESETSTAT`).

- **`RESTORE` and `MIGRATE` take `DUMP` payloads written by Redis 8.12 (RDB
  17).** What comes across from Redis 8.10 comes across from 8.12, in each
  encoding 8.12 writes, a sorted set in its `btree` encoding included. Two
  8.12 types are refused, by a `RESTORE`, an RDB file or a full sync, with
  an error that names them and no key made: a roaring bitmap (`TYPE` `bitmap`), and a set
  in the encoding 8.12 keeps for members with their own TTLs (`SPEXPIRE`),
  as KiviDB keeps no TTLs for set members. A Count-min sketch made with
  8.12's `CELL_SIZE` is read when its counters are 4 bytes (the default)
  and refused with any other size. A file or full sync from a Redis newer
  than 8.12 is refused, naming its RDB version. `DUMP` writes the payloads
  it wrote before.

- **`timeout` closes idle clients, and `tcp-keepalive` turns on TCP
  keepalive on accepted connections (#1105).** `timeout <seconds>` (default
  0, off) closes a client that has sent nothing for longer, as `CLIENT KILL`
  closes it; replicas, a replica's link to its master, `MONITOR`, clients
  blocked in a command and subscribers are left alone, as in Redis 8.10.
  `tcp-keepalive <seconds>` (default 300, as in Redis 8.10; 0 off) has the
  kernel probe a silent client connection, so that one whose peer has gone
  is closed; a `CONFIG SET` applies to connections accepted after it. Both
  are set in the file, on the command line or with `CONFIG SET`. Thanks
  to @magic-peach for the report.

- **`replica-serve-stale-data no` answers `-MASTERDOWN` (#1106).** A replica
  whose link to its master is not up answers
  `-MASTERDOWN Link with MASTER is down and replica-serve-stale-data is set
  to 'no'.` instead of its data, except to the commands Redis answers then
  (`INFO`, `REPLICAOF`, `CONFIG`, `CLIENT`, pub/sub, ...), as in Redis 8.10.
  In `MULTI` the
  command is refused as it is queued, and an `EXEC` whose queue holds one
  is refused whole. `CONFIG SET` changes it at once. The default, `yes`,
  answers from the replica's data. `kividb --ping` takes a `-MASTERDOWN`
  for a server that is up: it exits 0, with a note on standard error, so a
  health check does not restart a replica while its master is away. Thanks
  to @magic-peach for the report.

- **`FT.CREATE … FILTER <expr>` index-time filter expressions (#1089).**
  Restricts an index (`ON HASH` and `ON JSON`) to documents matching the
  expression across initial backfill, live writes (`HSET`, `JSON.SET`),
  `FT.ALTER`, `RENAME`/`COPY`/`RESTORE`, expiry, KDB snapshots, and AOF
  rewrites; `FT.INFO` reports `filter` under `index_definition`.

- **`INFO` fields that redis_exporter reads: client buffers, ACL denials,
  saves and rewrites, replication traffic, and the background expiry.**
  `INFO clients` has `client_recent_max_input_buffer` and
  `client_recent_max_output_buffer` (the largest query buffer, and the most
  output waiting to be written, of one client among those connected).
  `INFO stats` has `client_query_buffer_limit_disconnections`,
  `evicted_clients` (0: `maxmemory-clients` is kept, not enforced),
  `acl_access_denied_auth`, `_cmd`, `_key` and `_channel`,
  `total_net_repl_input_bytes` and `total_net_repl_output_bytes`,
  `expire_cycle_cpu_milliseconds`, `expired_time_cap_reached_count`,
  `expired_stale_perc`, and `latest_fork_usec` (0: nothing is forked).
  `INFO persistence` has `rdb_current_bgsave_time_sec` and
  `aof_current_rewrite_time_sec` (-1 when none runs); `INFO memory` has
  `mem_total_replication_buffers`. Each is counted off the command path,
  and `CONFIG RESETSTAT` clears the counters.

- **`GEOSHAPE` fields in `FT.CREATE` and `FT.ALTER`, and `WITHIN`,
  `CONTAINS`, `INTERSECTS` and `DISJOINT` in `FT.SEARCH`, `FT.AGGREGATE`
  and filtered KNN (#1096).** As in Redis 8.10: WKT `POINT` and `POLYGON`
  (with holes), `GEOSHAPE FLAT` or `GEOSHAPE SPHERICAL` (the default), on
  HASH and JSON, queried as `@field:[WITHIN $shape]` from `DIALECT 2` on,
  with Redis's errors for values and queries, `coord_system` in `FT.INFO`
  and `GEOSHAPE{n wkt}` in `FT.EXPLAIN`. A value that is no shape leaves
  its document in the index without one, counted in
  `hash_indexing_failures`. Each document's shape is parsed once, when it is
  written, and kept with its postings, in the index's memory (`FT.INFO`
  `postings_shape_bytes`); a query measures the shapes its bounding boxes do
  not rule out, with no lock held, up to a work limit that applies at
  `TIMEOUT 0` too. SPHERICAL edges are great-circle arcs. A `FLAT` coordinate is 0 or between
  1e-100 and 1e100 in magnitude. See
  [SEARCH.md](docs/SEARCH.md#geoshape-fields).

- **`GEO` fields in `FT.CREATE`, `@field:[lon lat radius unit]` and
  `GEOFILTER` (part of #1004).** As in Redis 8.10: a HASH field holds
  `"lon,lat"`, a JSON one a string of that form or an array of them; the
  radius is in `m`, `km`, `mi` or `ft`, and several `GEOFILTER`s narrow the
  query together. A point is found as `GEOSEARCH … BYRADIUS` finds a member:
  the cells around the centre are read off postings kept as a NUMERIC
  field's are, with the geohash as the value, and each point is measured by
  the centre of its geohash's cell. A document whose `GEO` field holds no
  point is left out of the index, every field of it, and each such write is
  counted in FT.INFO's `hash_indexing_failures`, with the last error and key
  under `Index Errors`. `SORTBY` on a `GEO` field is still refused. `FT.INFO` shows `Index Errors` for every index, `N/A` where
  nothing was refused, as Redis does, and for an index with a `GEO` field,
  `refused_docs` and `refused_docs_bytes`.

- **`CONFIG REWRITE` writes the ACL users when no `aclfile` is set, as
  Redis does; the config file takes `user` lines.** A `user <name>
  <rule>...` line in the config file is read as a line of an ACL file is,
  and defines that user at startup; a `user default` line wins over
  `requirepass`, as in Redis. `CONFIG REWRITE` writes one `user` line for
  each user, `default` first, the passwords as `#<sha256>` hashes; the
  default user has a line only when it is not the user `requirepass`
  gives by itself. With an
  `aclfile`, the users stay in it (`ACL SAVE`), and a config file with
  `user` lines and `aclfile` both is refused at startup, as Redis refuses
  it. `CONFIG GET` lists no users.

- **Prometheus and Grafana: a check of redis_exporter, a dashboard, and
  `docs/MONITORING.md`.** The compat workflow runs redis_exporter v1.66.0
  (the KiviDB operator's metrics sidecar) against KiviDB and Redis 8.10.3
  on each release (`benchmarks/redis-exporter-compat`). It checks the
  scrape, 11 metrics against the workload's exact numbers and four more
  for a value, and which of Redis's metrics it also reports for KiviDB.
  The exporter reports 130 of the 164 metrics it reports for Redis 8.10.3.
  The other 34 have no `INFO` field in KiviDB yet and are listed in
  `known-gaps.txt`. The check fails once KiviDB reports one of them, or
  when a name there isn't one the exporter reports for Redis. `examples/monitoring` has a Grafana dashboard for
  these metrics and a Compose file that runs it with a master, a replica,
  the exporters and Prometheus. `compat_junit.py` writes a `SKIP` row as
  `<skipped>`.

- **Redis Sentinel, tested (`scripts/sentinel/run.sh`, the Sentinel
  workflow).** Three KiviDB nodes run under three Redis 8.10.3 Sentinels,
  each with a password. The master is killed (with each of redis-py,
  ioredis and Lettuce), failed over with `SENTINEL FAILOVER`, and paused
  until a replica is promoted. Each time a replica takes over, the client
  goes on writing to it, the old master comes back as its replica, and the
  config files name the new master. The workflow runs on each release and
  by hand, never on pull requests. `docs/SENTINEL.md` covers setting it up.

- **Cluster: a master refuses its vote for slots that came to the
  candidate's master after the claim the candidate read.** A replica claims
  its master's slots, when it stands for election (automatic, or `CLUSTER
  FAILOVER [FORCE]`), at the epoch of the newest claim of its master it read
  in its replication stream (`TAKEN`), or of an import whose data it read
  (`ARRIVED`) at a newer one; that epoch is written down with the slots it
  does not hold (`<cluster-config-file>.not-held`) and read back at
  start-up. Each master keeps, per slot, the epoch of the claim that gave
  the slot to its owner (`<cluster-config-file>.came-at`, with each slot's
  owner, written, synced, before each save puts `nodes.conf` in place, in two copies,
  each save over the older one in place; a slot it does
  not have with that owner is taken to have come at the owner's config
  epoch). Asked for its vote, a master refuses it to a replica that claims
  a slot of its master at an older epoch than the slot came to the master
  at, and says when each such slot came (`UPDATE`, with one field more, or
  two), and whether it knows that from a claim it took in or a slot it gave
  to its owner, or takes it from the owner's config epoch. The replica gives
  a slot up at a refusal of the first kind, and at refusals of the second
  kind once they leave too few masters, of those not marked failing, for a
  quorum; it then holds the slot only through a `TAKEN` at that epoch or
  later that lists it, or an `ARRIVED` at that very epoch, and asks again
  for the others. A master tells its replicas its slots at each config epoch
  it takes without taking slots: `CLUSTER BUMPEPOCH`, an epoch collision,
  and `CLUSTER SET-CONFIG-EPOCH` after `CLUSTER ADDSLOTS` (the order of
  `redis-cli --cluster create`: ADDSLOTS, SET-CONFIG-EPOCH, MEET), so that
  a replica of a cluster formed that way is elected, and its `CLUSTER
  FAILOVER` completes, with no slot moved before.

- **`search-flat-int8`: an int8 first pass for FLAT KNN over many candidates (#1033).**
  Off by default; `CONFIG SET search-flat-int8 yes` turns it on. A FLAT field of 256
  dimensions or more gets an int8 copy of its vectors (rotated, one scale a vector, made off
  the write path by one thread), and a scan of 1,024 candidates or more measures a candidate
  exactly only when its bound could beat the k-th held: the reply is the exact scan's. The
  copy adds about a quarter of the FLOAT32 vectors' memory. `FT.INFO` shows it under
  `flat_int8_indexes`. x86_64 only.

- **A smoke suite across nine client libraries (`scripts/client_smoke`,
  the Client smoke suite workflow).** redis-py, valkey-glide, ioredis,
  node-redis, Jedis, Lettuce, go-redis, StackExchange.Redis and redis-rs
  each send the 103 commands of `cases.json` through their own command API,
  over RESP2 and RESP3, to Redis 8.10.3 and to KiviDB. A client's replies
  from KiviDB are compared with its replies from Redis, kinds included (a
  map against an array, `true` against `1`), so a case needs no expected
  value. The cases a client reads from KiviDB only are listed in
  `reported.json`; any other difference fails. The job summary is a matrix
  of clients and protocols. The workflow runs by hand only.

- **`search-resp3-reply`: the shape of the search commands' RESP3 replies (#1021).**
  `auto` (the default) answers `FT.SEARCH`, `FT.AGGREGATE` (and its cursor), `FT.HYBRID`,
  `FT.INFO` and `FT._LIST` over RESP3 as Redis 8 does, a map, and a valkey-glide client
  (`CLIENT SETINFO LIB-NAME` begins with `Glide`) as valkey-search does: the RESP2 layout on a
  RESP3 connection for `FT.SEARCH`, `FT.AGGREGATE`, `FT.CURSOR READ`, `FT._LIST` and `FT.INFO`, and
  for `FT.HYBRID` the count, then each row as a flat array (no `warnings`, no `execution_time`).
  That is the reply GLIDE converts. The `ON_TIMEOUT` warning is not in it, and a KNN `WITHSCORES`
  gives the distance where valkey-search gives 0. `FT.PROFILE` has its own layout there (see
  #1039 below), and the other search commands keep the Redis shape in every mode. `redis` and
  `valkey` give every connection one or the other. It is set in the configuration file, on the
  command line, and with `CONFIG SET`, which acts on
  connections already open; it belongs to the node, so in a cluster set every node alike. RESP2
  replies, a script's, and what the masters of a cluster tell one another are the same in each.
  In the Redis shape the fixed names of the `FT.SEARCH` and `FT.AGGREGATE` replies (`attributes`,
  `format`, `results`, `id`, `score`, `payload`, `sortkey`, `extra_attributes`, `values`,
  `total_results`, `warning`), the value `STRING` and a warning's text are simple strings, as
  Redis writes them, and so are the names in the replies of `FT.HYBRID` and `FT.PROFILE` and of
  `FT.CONFIG GET`; field names and values, which come from the data, are bulk strings.
  Under `redis.setresp(3)` a script reads each of these names as a status reply (a table with
  `ok`), as from Redis.

- **`FT.SEARCH … INFIELDS n field …` (part of #1004).** The query's text
  clauses look only in the fields named (by the name `AS` gave them), as in
  Redis: a clause's own fields are narrowed too (`@title:x` with `INFIELDS 1
  body` matches nothing), a name that is not a TEXT field of the index is no
  field to look in rather than an error, `INFIELDS 0` is every field, and the
  last `INFIELDS` given is the one that counts. Tag, numeric and vector
  clauses are not affected. It was refused with an error.
- **`VSIM` searches an HNSW graph of the vector set (#710).** A set of 4,096
  elements or more gets a graph over its elements (the one `FT.SEARCH`'s
  vector fields use, one per set), and `VSIM` explores `EF` candidates in it
  (100 unless given, Redis's default); `TRUTH` scans every element, and a
  smaller set is always scanned (exact, and at that size as fast). A set's
  graph holds each vector as the set stores it (`Q8` or `BIN` bytes, or an
  f32 set's floats bit for bit), and the vector is kept once, in the graph;
  scores do not depend on how an element was found. With no helper threads
  (`search-index-threads` 0, or `auto` below 8 CPUs) a set's vectors are
  linked by threads of its own (half the CPUs, at most four). `EF`,
  `EPSILON`, `FILTER-EF` and `TRUTH` on `VSIM`, and `M` and `EF` on the
  `VADD` that makes a set, do what they do in Redis (another `M` than the
  set's is refused), and `VSIM`'s options are checked as Redis checks them.
  `VINFO` gives Redis's fields (`hnsw-m`, `size`, `max-level`,
  `attributes-count`, ...; simple-string names, a map in RESP3) and `VLINKS`
  the element's links per layer, top layer first. Two replies change as
  Redis has them: `VLINKS ... WITHSCORES` gives each score as a double
  (RESP3) or Redis's 17-digit string (RESP2), where it was a 6-decimal
  string, and refuses anything after `WITHSCORES`; `VSIM ... ELE` of an
  element the set does not hold is `ERR element not found in set` (it was
  `ERR element not found in vector set`). Writes change the graph in their own order, so an element a
  `VADD` was answered for is found by the next `VSIM`, and a removed one
  never is. The graph is not saved: it is made again from the vectors after
  a load, `RESTORE`, `COPY` or full sync, while `VSIM` scans, so snapshots
  stay readable by 1.2 (1,000,000 128-d vectors: loaded in 0.8 s, the graph
  made 89 s later; Redis loads its saved graph in 9.2 s). An AOF replay
  writes no graph either: 1,000,000 `VADD`s replay in 4.2 s (3.6 s with no
  graph at all) and the graph follows in the background.
  On a D8s_v5, `Q8`, `COUNT 10` at the defaults, against Redis 8.10.2 in the
  same session, queries a second at 1 / 8 / 50 connections and bytes a
  vector: 100,000 SIFT vectors (128-d) 3,256 / 13,921 / 16,506 and 612 B
  (exact scan before: 148 / 589 / 550 and 224 B; Redis 2,262 / 8,086 /
  8,842 and 885 B), recall@10 0.975 (Redis 0.973); 1,000,000 SIFT vectors
  2,362 / 9,921 / 11,748 and 754 B (before 9 / 35 / 35; Redis 1,697 / 6,532
  / 7,245 and 885 B), recall 0.959 (Redis 0.953); 100,000 glove-100 vectors
  2,906 / 13,015 / 14,290 and 548 B (Redis 1,772 / 6,908 / 7,671 and 869 B),
  recall 0.896 (Redis 0.874); 100,000 LAION vectors (768-d) 2,132 / 8,805 /
  9,956 and 1,254 B (Redis 1,597 / 6,015 / 6,626 and 1,525 B), recall 0.969
  (Redis 0.967); `NOQUANT` on both, 100,000 SIFT vectors 2,552 / 11,472 /
  12,606 and 997 B (Redis 2,080 / 7,519 / 8,235 and 1,269 B), 100,000 LAION
  vectors 1,306 / 5,017 / 5,439 and 3,564 B (Redis 1,160 / 4,505 / 4,848 and
  3,829 B). `VADD` links each element into the graph: 18,924 SIFT
  vectors a second from 4 loading connections (19,294 from one and 18,856
  from eight: the seven helper threads link them, all busy; before, with
  no graph, 248,544; Redis 4,263). Regression suite `44-vector-sets-hnsw`
  measures it. @Parikalp-Bhardwaj pointed this out in #697.

- **`cluster-announce-client-ipv4` and `cluster-announce-client-ipv6` (#847),
  as in Valkey 8.** The address a client is told to reach a node at, where it
  is not the one nodes use between themselves: a client connected over IPv6
  gets the node's `-ipv6`, any other its `-ipv4`, and the node's address when
  the one for its family is unset. Redirects (`MOVED`, `ASK`), `CLUSTER SLOTS`,
  `SHARDS` (`ip` and `endpoint`), `NODES` and `REPLICAS` use them; the bus
  keeps `cluster-announce-ip`. Set at start or with `CONFIG SET` (empty unsets;
  a bad value is `Invalid IPv4 address` / `Invalid IPv6 address`, at start
  too), they reach the other nodes in the node's next heartbeats as `cip4=`
  and `cip6=` tokens of its flags string, which a 1.2 node ignores. Only a
  node's own heartbeats carry them, never gossip, as in Valkey. They are not
  saved in `nodes.conf`: a node learns a peer's again from the peer's first
  heartbeat, as for `cluster-announce-client-port`. Tools that start cluster
  nodes for Valkey pass `--cluster-announce-client-ipv4` to every node, which
  KiviDB refused at start.

- **`worker-cpu-affinity auto`: each io_uring worker on a CPU of its own (#894).** Off by
  default. With `auto`, worker N is bound to the N-th CPU the process may use, when the
  workers are exactly as many as those CPUs (a cpuset or `taskset` of `--threads` CPUs, the
  Kubernetes static CPU manager), and never under a cgroup CPU quota. An io_uring worker
  serves its connections alone, and the scheduler at times puts two workers on one CPU
  when a third busy thread shares their CPUs; every connection of one then waits out the
  other's time slice. The server says after the I/O model line what it bound, or why not;
  the tokio I/O model and systems other than Linux bind nothing and say so. Threads a bound
  worker starts (a full sync's dump, scripts, backups, snapshot compression) are given all
  of the process's CPUs back first; every thread in the server is started through one
  wrapper that does this, and clippy refuses a direct `thread::spawn` or `spawn_blocking`.
  It is not a fix for the rate limiter's p99 on its own. Azure D8s_v5, a rate limiter
  (`INCRBY` + `EXPIRE`, 65 connections) beside 100 connections of pipelined load, the server
  on two vCPUs of separate cores started from a snapshot, checks a second and p99 before
  #919, off / auto / Redis 8.10.2: 25.2k at 3.9 ms / 30.9k at 2.7 ms / 32.0k at 0.06 ms at
  150,000 commands a second of load, 21.5k at 5.2 / 28.9k at 3.5 / 31.9k at 0.10 ms at
  200,000, and at 300,000 `auto` is worse: 23.7k at 6.9 ms / 24.2k at 8.3 ms / 22.6k at
  1.4 ms. The p99 is fixed by #919's backlog change; with it `auto` differs from `off` only
  at 150,000-200,000 (0.14-0.17 ms against 0.50-1.8 ms). Pipelined and unpipelined
  `GET`/`SET` and a 4-worker server under memtier are unchanged. Leave it off when the
  server shares its CPUs with other busy processes: with `stress-ng` on the same two CPUs,
  unpipelined `GET` fell by a third, from 91k to 61k a second. A `SAVE` of 948,000 keys
  holds writes for up to 26-29 ms with `auto` against 23 ms with `off`. See
  docs/CONFIGURATION.md and docs/PERFORMANCE.md (binaries built with rustc 1.100.0).

- **Compressed snapshots, opt-in: `rdbcompression yes` (#879).**
  `rdbcompression`, which was accepted and did nothing, is in effect; it
  defaults to `no` in 1.3 (see Upgrading). With `yes` (config file, command
  line or `CONFIG SET`), a snapshot is the same image as before cut into
  blocks of 256 KiB, each compressed with zstd (level 1) on up to two
  compression threads (the CPUs less one; started once, shared by every
  save), never the serving threads, or stored as it is
  when it does not shrink; each block carries a checksum, and the file an
  end marker. A file cut short or damaged anywhere is refused whole, naming
  the block, never loaded in part. It applies to `SAVE`, `BGSAVE`, the
  snapshot at shutdown, the AOF's base, a backup's base, and a full sync to
  a replica that says it reads it (`REPLCONF capa kdb-blocks`). `no` writes
  the plain image, as 1.2 did. `INFO persistence` gains
  `rdb_last_save_raw_size` and `rdb_last_save_stored_size`, and the save's
  log line gives the ratio. `kividb kdb-decompress <in> <out>` and `kividb
  kdb-compress <in> <out>` convert a file either way, with no shell needed;
  each first reads its input through as the server would load it and
  refuses (exit 1, no output) what the server would refuse, and replaces an
  existing output only with `--force`.
  Measured on one Standard_D4s_v5 (server on 2 CPUs, `--threads 2`; tmpfs):

  | dataset | | 1.2.2 | `no` | `yes` | Redis 8.10.2 |
  |---|---|---|---|---|---|
  | 6M strings of 150 B (#879) | file | 1,007 MB | 1,007 MB | **32.7 MB** | 142.9 MB |
  | | save, wall / CPU | 1.75 / 2.13 s | 1.84 / 2.13 s | 2.08 / 2.99 s | 6.1 / 6.1 s |
  | | save to the VM's disk | 6.2 s | 6.3 s | **2.0 s** | 6.4 s |
  | | load | 10.4 s | 10.5 s | 11.2 s | 6.0 s |
  | | full sync / master memory during it | 10.7 s / +1,055 MB | 10.5 s / +1,055 MB | 10.9 s / **+99 MB** | 11.8 s |
  | 6M text strings of 16-64 B | file | 359 MB | 359 MB | **131 MB** | 308 MB |
  | | save, wall / CPU | 1.15 / 1.44 s | 1.20 / 1.53 s | 2.00 / 3.92 s | 5.2 / 5.2 s |
  | | load | 8.8 s | 8.4 s | 8.7 s | 5.1 s |
  | | full sync / master memory | 8.7 s / +406 MB | 8.7 s / +407 MB | 10.0 s / +192 MB | 9.1 s |
  | 6M random strings of 16-64 B | file | 359 MB | 359 MB | 305 MB | 323 MB |
  | | save, wall / CPU | 1.14 / 1.43 s | 1.21 / 1.57 s | 2.22 / 4.23 s | 5.0 / 4.9 s |
  | | load | 8.5 s | 8.5 s | 9.0 s | 4.2 s |
  | 1M hashes, 200k sets, zsets, lists | file | 490 MB | 490 MB | **206 MB** | 392 MB |
  | | save, wall / CPU | 1.40 / 2.35 s | 1.31 / 2.23 s | 3.04 / 4.23 s | 3.2 / 3.1 s |
  | | load | 6.1 s | 6.0 s | 6.9 s | 2.6 s |
  | | full sync / master memory | 6.9 s / +980 MB | 6.4 s / +981 MB | 8.8 s / +712 MB | 5.0 s |

  The save's peak memory is what it was (+73 MB for the strings, +490 MB
  for the collections, the capture's), and so is the latency of writes
  during a save (50 % writes, p99 2.1 ms on the issue's dataset either way,
  within run-to-run noise). The full sync is timed on one machine, where the
  link costs nothing: it is 1.4-2.4 s slower on the collections and text
  there, and sends a third to a thirtieth of the bytes. Incompressible
  blocks are stored as they are: the file is at most 0.01 % larger than the
  plain image. Re-run with suite `24-snapshot-size` of
  `benchmarks/1.3.0/regressions`.

- **`TS.CREATE`, `TS.ALTER`, and `TS.ADD` support `IGNORE maxTimeDiff maxValDiff` (#841).**
  Suppresses duplicate or near-duplicate samples whose timestamp and value
  deltas are within the specified thresholds when the duplicate policy is `LAST`.
  Ignored samples are not stored, do not replicate or log to AOF, and reply with
  the series' last timestamp.
- **`INFO stats` says how scripts were run (#871).** With
  `lua-parallel-scripts yes`, a script runs beside other commands only when
  its `KEYS` share a hash tag and it has been seen to be quick; any other
  runs alone, and holds up every other command while it does. Nothing
  showed which: a benchmark could run every script alone without anyone
  seeing it but in `top -H`. `scripts_run_beside_others` and
  `scripts_run_alone_*` now count each script run by how it ran and why
  (parallel scripts off, inside a transaction, a function, no keys, a key
  without a tag, not yet seen to be quick), and
  `scripts_handed_to_runner` and `scripts_offloaded_to_pool` count where
  the ones run alone ran. They are counted only where a script's way of
  running is decided: nothing is added to other commands, and a build
  without Lua has none of them. `CONFIG RESETSTAT` resets them. See
  docs/SCRIPTS.md.

- **Redis-style command-line directives: `kividb --appendonly yes --save 900 1
  --maxmemory 256mb ...` (#390).** Every directive a config file or `CONFIG
  SET` takes is now taken on the command line, in the form `redis-server`
  takes it, with the same checks, so Compose files, Helm charts and platform
  templates written for Redis start KiviDB unchanged. Values may be several
  (`--save 900 1 --save 300 10`), empty (`--save ""`) or start with a dash;
  a config file may be named first, and `-` reads config text from standard
  input (so a `-` as the last argument is never a value). A flag KiviDB has wins over a directive, a directive wins over the
  config file, and one KiviDB accepts but ignores logs one warning. A name
  that is not known stops the server and names the closest one (a mistyped
  flag such as `--prot` too), where it used to print clap's usage and exit 2;
  it now exits 1. `--name=value` is taken too, with spaces in the value
  (`--dir=/my dir`), which Redis does not accept. `--bind a b` lists two
  addresses, both listened on, as the config file does.
  No message prints the value of a password. `kividb --ping` reads them too.
  Thanks to @mikak94 for the first implementation.
- **`kividb --ping`, a health check that needs no shell (#433).** The images
  are distroless, so Compose files and platform templates could not run
  `redis-cli ping` and had no health check. `["CMD", "kividb", "--ping"]`
  sends `PING` to the server and exits 0 on `PONG`, 1 otherwise, within about
  a second. It reads the port, TLS settings and `requirepass` from the command
  line and config file as the server does, takes the password from
  `KIVIDB_PASSWORD` first (and an ACL user from `KIVIDB_USER`), and starts no
  server and touches no data. `--ping-host` and `--ping-port` point it
  elsewhere; without `tls-ca-cert-file` it speaks TLS only to a server on
  this host (docs/CONFIGURATION.md, "Health checks"). Thanks to @vikash7485.
- **`kividb-full` packages, with Lua and TLS, in the apt and dnf
  repositories and the Homebrew tap (#732).** `sudo apt install
  kividb-full`, `sudo dnf install kividb-full` or `brew install
  kividbio/tap/kividb-full` installs the full build, which job queues such
  as BullMQ and Sidekiq need, with the same binary path, unit, config and
  data directory as `kividb`. One or the other is installed: `sudo apt
  install kividb-full` or `sudo dnf swap kividb kividb-full` switches, and
  the same back. The edited config is kept, the data stays, the service
  comes back as it was on the new binary, and upgrades stay on the package
  installed (docs/INSTALL.md, "Switching between kividb and kividb-full").
  `kividb --version` names the build (`1.3.0 (full build: Lua, TLS)`), and
  `INFO server` has `kividb_variant`. A build without Lua now keeps the
  function libraries of the data it loads and writes them into its own
  snapshots, so going from `kividb-full` to `kividb` and back keeps them;
  until now its first snapshot dropped them; `FUNCTION FLUSH` there drops
  them. The repositories keep the newest 16 releases of `kividb`, down
  from 20, and 8 of `kividb-full`, to stay within GitHub Pages' size limit.
  Swap only to a package of 1.3.0 or later: from `kividb` 1.2.x with apt,
  the unit is enabled and started whatever it was.

- **Bloom filters (`BF.*`), as Redis 8 has them built in (part of #453).**
  `BF.RESERVE`, `BF.ADD`, `BF.MADD`, `BF.INSERT`, `BF.EXISTS`,
  `BF.MEXISTS`, `BF.INFO`, `BF.CARD`, `BF.SCANDUMP`, `BF.LOADCHUNK` and
  `BF.DEBUG`, and the `bf-error-rate`, `bf-initial-size` and
  `bf-expansion-factor` settings. Replies and errors are Redis 8.10's, byte
  for byte, in RESP2 and RESP3, quirks included (`BF.EXISTS` answers 0 for
  a key of another type; `BF.MADD` and `BF.INSERT` stop at an item a full
  non-scaling filter cannot take, but answer an item a filter that cannot
  grow cannot take with an error and go on to the next, #731). A filter is
  laid out bit for bit as Redis lays it out, so filters moved from Redis
  answer as they did there: RDB files and full syncs from Redis 8 and
  Redis Stack 6.2 to 7.4, `RESTORE` and `MIGRATE` of Redis's `DUMP`
  payloads, and `BF.SCANDUMP` chunks. `DUMP` writes Redis's format,
  which every Redis since 6.0 restores. A command that made its filter with
  a setting of this node's (`BF.ADD` on a missing key, `BF.RESERVE`
  without `EXPANSION`) goes to replicas and the AOF naming what it took,
  so a replica or a replay with other settings makes the same filter.
  `maxmemory` holds back clients, not a master or the AOF: a client's
  command that would not fit evicts first under the policy, before it
  takes its key, as every command does, once nothing else refuses it
  (routing, `BUSY`, `NOREPLICAS`, `LOADING`, the ACL), and gets `OOM` only
  if that is not enough (or if what was made was taken by another command
  meanwhile). One command evicts what it needs a few megabytes at a time,
  letting go of the gates between, so that a full sync, a snapshot, a
  script or a transaction waits for no more than one step of it; it stops
  if writes are paused, the node becomes a replica or `maxmemory` is
  changed meanwhile, and a command that wants more than evicting every key
  could free is refused at once. A command
  a transaction runs is given room the same way, and one a script calls
  too unless the script runs beside others under its hash tags
  (`lua-parallel-scripts`), where it is refused with `OOM` if it does not
  fit. A `RESTORE` of a probabilistic value is given room for the size its
  payload declares (all of a Bloom filter's layers), before anything of it
  is allocated, unless it is refused `BUSYKEY`.
  `COPY` copies a filter (Redis refuses); a
  copy, a snapshot and a `DUMP` share the filter's bytes until it is next
  written. As in Redis 8.10, no `BF.*` command sends a keyspace event but
  `new` for a key it made. `MODULE LIST` reports Redis 8's `bf` module,
  and `ACL` has the `@bloom` category. Snapshots keep filters under a new
  record (tag 40), so a snapshot with a Bloom filter in it cannot be read
  by an earlier release (see Upgrading). Unlike Redis, a filter has size
  limits: `bloom-max-filter-bytes`, a new setting, is 512 MiB by default
  and holds a client's commands; raise it for larger filters. Replication,
  the AOF and loads (snapshots, full syncs, RDB files, `RESTORE`) are held
  only to fixed size limits, so a replica or a restart with a lower setting
  keeps every filter the master took, and a filter Redis grew past the
  size limits for clients still loads. `BF.MADD`, `BF.INSERT` and
  `BF.MEXISTS` have a per-command limit: a command that reaches it stops
  (send fewer items per command). `BF.MEXISTS`'s reply then ends with an
  error for the item it stopped at; `BF.MADD` and `BF.INSERT` answer that
  item and every one after it with the error, so their reply has an entry
  for each item. Replicas and the AOF get only the items a write took.

- **Count-min sketches (`CMS.*`), as Redis 8 has them built in (part of
  #453).** `CMS.INITBYDIM`, `CMS.INITBYPROB`, `CMS.INCRBY`, `CMS.QUERY`,
  `CMS.MERGE` (with `WEIGHTS`) and `CMS.INFO`. Replies and errors are Redis
  8.10's in RESP2 and RESP3, with the order in which Redis checks
  arguments, and counts are Redis's exactly: items are placed in the
  counters as Redis places them, so counters items share agree too
  (checked against Redis 8.10.2 on 30,000 replies of random sequences:
  `scripts/checks/sketch/cms/compare.py`). A counter stops at 2^32 − 1 as
  Redis's does. RDB files, full syncs and `DUMP` payloads from Redis load,
  and `DUMP` writes Redis's format. `TYPE` is `CMSk-TYPE`, the ACL category
  `@cms`. Unlike Redis, a sketch has size limits (134,217,728 counters,
  65,536 rows), `CMS.INCRBY`, `CMS.QUERY` and `CMS.MERGE` have per-command
  limits checked before they start (`CMS.MERGE`: 2^23 counters, 8,388,608,
  in all its sources together), and `COPY` copies a sketch. Snapshots
  keep sketches under tag 40, kind 2.

- **Top-K (`TOPK.*`), as Redis 8 has it built in (part of #453).**
  `TOPK.RESERVE`, `TOPK.ADD`, `TOPK.INCRBY`, `TOPK.QUERY`, `TOPK.COUNT`,
  `TOPK.LIST` (with `WITHCOUNT`) and `TOPK.INFO`. Replies and errors are
  Redis 8.10's in RESP2 and RESP3, quirks included (`TOPK.COUNT` answers 0
  for a kept item whose buckets count less than the least kept). The sketch
  is Redis's HeavyKeeper, bucket for bucket: with a decay of 1, where
  nothing is left to chance, every answer is Redis's (30,000 replies of
  random sequences compared: `scripts/checks/sketch/topk/compare.py`); with
  a decay below 1 the chances come from a generator each sketch keeps and
  saves, so a replica, an AOF replay and a restart end with the master's
  sketch exactly (a copy made from a `DUMP` payload, which has no place for
  the generator, starts it afresh), and the heavy hitters of Zipf streams are found as well as
  Redis finds them. RDB files, full syncs and `DUMP` payloads from Redis
  load, and `DUMP` writes Redis's format. `TYPE` is `TopK-TYPE`, the ACL
  category `@topk`. Unlike Redis, a sketch has size limits (k 65,536,
  67,108,864 buckets, 65,536 rows), the commands of many items a
  per-command limit checked before they start, items are binary-safe, and
  `COPY` copies a sketch. Snapshots keep sketches under tag 40, kind 3.

- **Cuckoo filters (`CF.*`), as Redis 8 has them built in (part of #453).**
  `CF.RESERVE`, `CF.ADD`, `CF.ADDNX`, `CF.INSERT`, `CF.INSERTNX`,
  `CF.EXISTS`, `CF.MEXISTS`, `CF.COUNT`, `CF.DEL`, `CF.COMPACT`,
  `CF.SCANDUMP`, `CF.LOADCHUNK`, `CF.INFO` and `CF.DEBUG`, and the
  `cf-bucket-size`, `cf-initial-size`, `cf-expansion-factor`,
  `cf-max-iterations` and `cf-max-expansions` settings. Filters are laid out
  byte for byte as Redis lays them out (placement, kicks, growth, the
  compaction deletes trigger), so replies are Redis 8.10's in RESP2 and RESP3,
  `CF.SCANDUMP` chunks included (24,000 replies of random sequences compared:
  `scripts/checks/sketch/cf/compare.py`); RDB files, full syncs, `DUMP`
  payloads and `CF.SCANDUMP` chunks from Redis load, and `DUMP` writes
  Redis's format. A filter made from this node's settings goes to replicas
  and the AOF as a `CF.RESERVE` naming them. `TYPE` is `MBbloomCF`, the ACL
  category `@cuckoo`. Unlike Redis, a filter has size limits (1 GiB, 99
  sub-filters), commands of many items a per-command limit checked before
  they start, a compaction stops at a limit of its own (so a large filter
  compacts in part), and `COPY` copies a filter. Under `maxmemory` a client's
  write is given room before it takes its key for what it may allocate: the
  filter it makes, a new sub-filter for an add only when no bucket of the
  item has a free slot, the growth a `CF.INSERT` of many items needs to hold
  them (an item that would grow the filter further when there is no room
  left is answered with `OOM` on its own), and a copy of the sub-filters a
  `COPY` or a snapshot shares and the write changes, `CF.DEL` and
  `CF.COMPACT` included (refused with `OOM` at the limit under
  `noeviction`; unshared, they free and always run). A write either succeeds
  or changes nothing: every check comes before a filter is made. Snapshots
  keep filters under tag 40, kind 4.

- **t-digests (`TDIGEST.*`), as Redis 8 has them built in (#453).**
  `TDIGEST.CREATE`, `TDIGEST.ADD`, `TDIGEST.MERGE` (with `COMPRESSION` and
  `OVERRIDE`), `TDIGEST.RESET`, `TDIGEST.QUANTILE`, `TDIGEST.CDF`,
  `TDIGEST.RANK`, `TDIGEST.REVRANK`, `TDIGEST.BYRANK`, `TDIGEST.BYREVRANK`,
  `TDIGEST.MIN`, `TDIGEST.MAX`, `TDIGEST.TRIMMED_MEAN` and `TDIGEST.INFO`.
  Replies and errors are Redis 8.10's in RESP2 and RESP3, with the order in
  which Redis checks arguments, `nan` and `inf` included (16,000 replies of
  random sequences compared: `scripts/checks/sketch/tdigest/compare.py`).
  The digest is the published merging digest, so answers are approximations
  within the same bounds as Redis's rather than bit for bit the same, and
  Redis's where nothing is approximated. A query never changes a digest, so a
  replica keeps the master's byte for byte. `TYPE` is `TDIS-TYPE`, the ACL
  category `@tdigest`. Unlike Redis, a compression of at most 100,000, a
  per-command limit on queries of many values and merges, `COPY` copies a
  digest, and `DUMP` gives KiviDB's own payload (Redis's is refused).
  Snapshots keep digests under tag 40, kind 5.

- **Vector sets store vectors quantized when `VADD` asks for it (#697).**
  `Q8` keeps each vector as int8 with its norm and range, and `BIN` as one
  bit per component, as Redis 8 does: about 3.6-3.8x and 15-22x less memory
  than f32 at 768-1536 dimensions for the vectors themselves (a set of 4,096
  elements or more also holds the HNSW graph of #710: 50,000 768-d vectors
  take 1,255 B each as `Q8` and 551.9 B as `BIN`, against 3,168 B as f32).
  Quantization, dequantization and scores
  follow Redis 8.10.3's formulas, and the Q8 distance is clamped to [0, 2]
  as in Redis. The norm is computed in f64, so a stored component, norm or
  range can differ from Redis's in the last bit (Redis's own bytes differ
  between builds with and without FMA); KiviDB's are the same on every CPU,
  and it keeps vectors whose f32 norm would overflow or underflow, which
  Redis returns as NaN or keeps unnormalized. Q8 recall equals Redis's exact
  search, and BIN recall is within 0.004 of it. Q8 and BIN refuse infinite
  components. `VEMB` now replies with doubles and `VEMB RAW` with Redis's
  array; `VSIM` refuses a query of the wrong dimension, and `VSIM` and
  `VLINKS` order equal scores by element name. `MEMORY USAGE` of a vector
  set counts the bytes it stores instead of estimating f32.

  Two differences from Redis, both lenient and as in 1.2: a set made
  without an option stays f32 (Redis's default is `Q8`) and accepts any
  option later, staying f32; and a `VADD` without an option into a set made
  with one is accepted, in the set's quantization (Redis refuses it unless
  the set is `Q8`).

  **Mixed versions.** 1.2 accepted `NOQUANT`, `Q8` and `BIN` and stored
  f32; 1.3 keeps each node storing what the writer's release stored:
  - *Snapshots.* `Q8` and `BIN` sets use a new type tag, which 1.2 refuses
    rather than misreads. Every f32 set, `NOQUANT` ones included, is saved
    as before, so 1.2 reads it. Saved that way, a `NOQUANT` set loses its
    choice in any snapshot round trip (a restart from a snapshot,
    `BGREWRITEAOF`, `RESTORE`, `MIGRATE`, a replica's full sync): it stays
    f32 but, like a set made without an option, then accepts a `Q8` or `BIN`
    `VADD` instead of refusing it. A vector
    whose length is not its set's dimension, as a corrupt 1.2 snapshot or
    `DUMP` payload can hold, is refused with the whole snapshot or payload:
    startup stops and names the element, `RESTORE` answers `ERR Bad data
    format` and changes nothing, `MIGRATE` reports the target's error and
    keeps the key, and a replica does not load such a full sync. A `Q8`
    vector whose norm or range is not finite, or a `BIN` one with bits set
    past its dimension, is refused the same way; no release writes either.
  - *`RESTORE` and `MIGRATE`.* `DUMP` payloads are in the snapshot format,
    so f32 and `NOQUANT` sets restore and migrate to 1.2, and `Q8` and `BIN`
    ones do not: 1.2 answers `ERR Bad data format` and stores nothing, and
    `MIGRATE` fails with `ERR Target instance replied with error: ERR Bad
    data format`, leaving the key on the source. `CLUSTER MIGRATION` sends
    each key as a `RESTORE` too, so it cannot move a slot holding such a set
    to a 1.2 node. Upgrade every node of a cluster before making such sets.
  - *AOF.* A `VADD` with `NOQUANT`, `Q8` or `BIN` is followed in the log,
    and in backup increments, by a 32-byte `KIVIDB.AOF-VSET-QUANT` record
    (about 1% of a 768-dimension `FP32` `VADD`). Replay applies an option
    only when that record follows its `VADD`; a `VADD` without one, as 1.2
    wrote it, is applied with the option dropped, as 1.2 applied it. So
    upgrading with `appendonly` on, or moving between 1.2 and 1.3 after
    crashes, needs no extra step. If a crash cuts off the record after the
    `VADD` that made a set, the set is f32, as if made without an option,
    and accepts later `VADD`s. 1.2 replays a 1.3 log and stores every set as
    f32; 1.2.2 logs an unknown-command warning for each record, one for each
    `VADD` with an option since the last rewrite. `BGREWRITEAOF` saves each
    set as stored, in the snapshot format above, so records do not pile up.
  - *Replication.* 1.3 replicas announce `REPLCONF capa vset-quant`; a 1.3
    master answers them with `vset-quant` after the offset of `+FULLRESYNC`
    or the ID of `+CONTINUE`. A replica applies the options only with that
    word or, from a master that sends none, if `INFO server` shows Redis, or
    KiviDB with `kividb_vset_quantization:1` (printed by a node that keeps
    the options). Otherwise, from 1.2 or from a master whose `INFO` it may
    not run, it logs why and drops the options before applying the stream,
    so its AOF holds what it applied. Redis's minimal replica ACL (`+psync
    +replconf +ping`) does not allow `INFO`: give the replication user
    `+info`, or a Redis master's `Q8` and `BIN` sets are f32 on 1.3
    replicas. KiviDB replicas do not chain. A replica's backlog keeps its
    master's bytes so offsets match; promoted, it syncs in full a replica
    that would continue from before the last option it dropped. A 1.3
    master holding a `Q8` or `BIN` set refuses a full sync to a KiviDB
    replica without `vset-quant`, which logs why, instead of sending
    snapshots 1.2 refuses. **Upgrade replicas before masters.**

- **A replica's `INFO replication` reports `master_replid`, as Redis's
  does (#402).** It is the id of the stream `slave_repl_offset` counts in:
  all zeros until a master has answered a `PSYNC`, the followed stream's
  id after — including the new id a restarted master announces when a
  dataset digest lets the replica continue without a full sync.

### Changed

- **Streams take 10 to 25 times less memory (#683).** An entry was a tree
  node of its own, with each field and value allocated apart; entries are
  now packed into blocks that share their field names, with delta-encoded
  IDs. `used_memory` per entry, before and after, on an Azure D32s_v5
  (Linux x86-64, one thread): one field `f`=`v`, a million entries in one
  stream, 158.4 to 6.1 bytes (RSS 192.0 to 6.6); one field with an 8-byte
  value, 158.4 to 13.2; one field over 1,000 streams of 1,000 entries,
  159.0 to 14.0; five fields with the same names, 200,000 entries, 478.5 to
  51.2; five fields under four sets of names in turn, 478.5 to 70.4; five
  fields with names of their own, 498.6 to 101.1; one field with a 200-byte
  value, 350.9 to 215.8. A million one-field entries take 22 MB of process
  RSS, down from 207 MB. (These were measured with an anchor every 16
  entries; the released layout has one every 8, which adds about 0.13 bytes
  an entry.) Reading costs more instructions, since entries are decoded as
  they are returned: under callgrind on Linux aarch64, `XDEL` +3.7%,
  `XRANGE … COUNT 1` +3.4%, `XRANGE … COUNT 10` +5.7% with one field and
  +7.4% with five, `XREAD COUNT 10` +5.8%, while a five-field `XADD` takes
  about 21% fewer. In throughput on an Apple Silicon laptop, commands moved
  between -5% (`XREADGROUP` of a consumer's history) and +15% (`XRANGE` of
  one ID). A payload whose entries are out of order (a crafted `RESTORE` or
  RDB file) is sorted once at the end of its load: 2.0 s for 3.2 million
  shuffled entries, where 1.2 took 0.82 s; entries in order load in 85 ms
  instead of 271 ms. Snapshots, `DUMP` payloads, replication and the AOF
  keep their formats, in both directions.

- **An atomic slot migration holds client writes on the source for a few
  milliseconds at a time while it captures the slots.** The first cut
  through the write stream attaches the tap and lists the keys' names: that
  hold grows with the number of keys (119 ms for 524,288 keys). The values
  are then copied in rounds of at most 1,024 keys or 4 ms, each with writes
  held, and sent between rounds. One large key, or a time series with the
  series its compaction rules link it to, is copied in one hold, and each
  round's cut waits for the writes in flight (a long script lengthens it).
  A write of a key not copied yet is in its copy; a write naming several
  keys, some not copied yet, is left out and the keys it names are copied
  again. Every round copies keys not copied yet, so they run out; once the
  keys left stop going down for 8 rounds, or the keys copied again outlast
  the others by 64 rounds, one last hold copies every key left.
  `capture_pause_ms` in `CLUSTER MIGRATION STATUS` is the longest single
  hold; `write_pause_ms` adds up every hold. 1 GB in one slot on an Azure
  `Standard_D4s_v5`, longest hold of client writes, 1.2.2 / now: hashes
  68 / 4 ms, sets 23 / 4, sorted sets 52 / 4, packed lists 36 / 4, plain
  lists 21 / 4, strings 662 / 119 ms;
  the source's peak RSS during the move stays within 80 MB of where it
  starts (1.2.2: about 1 GB more). Method and numbers in
  `benchmarks/1.3.0/migration-write-pause/`.

- **Lists of elements over 1 KB take their elements' blocks from the value
  slabs.** An element a list keeps in a block of its own (any element of a
  list that holds one over 1,024 bytes) takes a block of the slabs' list
  classes, up to 8 KiB, with its length kept in the list, where it was a
  system allocation of its own. The system allocator's per-thread heaps
  grow a page at a time, each step a system call under the process's
  address-space lock: one for every two `LPUSH`es of 2 KB, which on many
  threads is where the server's time went once hashes, sets and sorted sets
  keep their members in the slabs too. `LPUSH`, `RPUSH` and `LPOP` of 2 KB
  at pipeline 16 run 30-37 % faster than in 1.2.2 (8 vCPUs, 4 server
  threads, fresh server; 13 % after 2 KB set members were written and
  flushed, which 1.2.2's heaps reuse), and a list of ten 2 KB elements
  takes 160 bytes less. These blocks are counted in INFO
  `value_slab_pool_bytes`, with the lists' chunks. Loading a snapshot, a
  `RESTORE` payload or a full sync refuses a list element over 512 MB, the
  longest a command can push. `benchmarks/1.3.0/list-large-values`
  has the method, the script and the numbers against 1.2.2.

- **Writes to a vector index keep pace with KNN searches beside them
  (#1183).** Two changes. `FT.SEARCH` without a KNN clause counts and pages
  its matches from the postings when keys have a time to live: it looks for
  keys past their time only among those that may be due before the next
  horizon of the expiry lists, not every key with a time to live, so an
  index whose documents are set to live an hour counts `LIMIT 0 0` from the
  postings rather than reading, scoring and sorting every match. And with
  no helper thread (`search-index-threads 0`, or `auto` below 8 CPUs), a
  vector written by a command that holds the command gate alone (an `HSET`
  in `MULTI`/`EXEC`, in a script that runs alone, or a single command that
  takes the gate alone, as a replica applies some) waits in its graph's
  backlog, where every search measures it, and that command's thread links
  it into the graph once it has opened the gate again, before the command
  replies, so other threads serve commands while it links. In a run of
  scripts, where the gate stays closed between them, a vector is linked
  where it is written. The commands, their replies, the AOF and the
  replication stream are unchanged. octelium's
  vector backend (`UpsertVectors`: `FT._LIST`, `MULTI` `HSET` `SET`
  `PEXPIRE` `EXEC`, then a `LIMIT 0 0` count) on an Azure
  `Standard_D8s_v5`, the server on vCPUs 0-1 (`--threads 2`, persistence
  off), 100,000 384-d vectors in one HNSW index in 125 partitions, 64
  searchers (`SearchVectors`: KNN 4 with a TAG filter, then `MGET`) and
  upserts offered at 500 a second, 3 runs: 1,017-1,052 searches and 496-497
  upserts a second (before: 439-443 and 279-281; Redis 8.12 1,666-1,679 and
  498-499); at 2,000 offered, 805-817 and 526-533 (before: 424-434 and
  275-276; Redis 720-738 and 656-659). Searches alone are unchanged.

- **Replication: a replica with `appendfsync always` or
  `aof-ack-after-write yes` acknowledges an offset once its AOF holds the
  records up to it.** Its `REPLCONF ACK` (after each batch it applies, in
  answer to `REPLCONF GETACK`, once a second, and the first after a sync
  with its master) carries the offset of the stream its AOF holds: written
  to the file, and under `appendfsync always` synced to disk. `WAIT` on the
  master counts the replica by it. The replica goes on applying the stream
  while its AOF writer writes, one write (and under `always` one sync) at a
  time for everything applied up to then. With `aof-ack-after-write no` and
  `appendfsync everysec` or `no`, or with the AOF off, a replica
  acknowledges what it has applied. See "A replica's acknowledgement" in
  docs/PERSISTENCE.md.
- **Replication: `WAIT` and a shutdown's wait for replicas count a replica by
  the offset it has acknowledged itself.** A replica that comes back by a
  partial resync or a full sync counts for a write only once its own
  `REPLCONF ACK` reaches the write's offset; the offset it continues from,
  or the one its full sync announces, is not taken as acknowledged. A
  replica with the AOF off acknowledges as soon as it is back; one whose
  acknowledgements wait for its AOF, once its AOF holds the offset.
  `min-replicas-to-write` counts a replica by the time of its last
  acknowledgement.
- **Replication: each replica is counted once, by its newest link.** A
  replica says its run id when it connects (`REPLCONF run-id`); a link
  that registers with the run id and listening port of links already
  registered takes their place, and they are closed. `WAIT`, a shutdown's wait,
  `connected_slaves`, the `slaveN` lines of `INFO replication` and
  `min-replicas-to-write` count that replica once. A link whose replica
  closes it ends at once on both I/O models.
- **maxmemory: what is on its way to the AOF and the replication hub is not
  counted, as in Redis.** Records queued for the AOF writer, and the buffers
  writes are copied into for the replication hub, whether full or empty,
  are left out of what `maxmemory` is measured against, up to a cap of an
  eighth of `maxmemory` (64 MB at least, half of `maxmemory` under 128 MB).
  Besides the cap, the hub's own buffer room is left out, 4 MB at most
  while it keeps up (what it keeps empty for the writes to come is let go
  of after a second with no writes): keys are not evicted for it, under
  however small a limit. The `DEL` of an evicted key adds nothing to what
  is counted. Past the cap, writes that find memory over the limit are
  refused with OOM rather than keys evicted, until the AOF or replication
  catches up. `mem_aof_buffer` reports the AOF queue; both are part of
  `mem_not_counted_for_evict`.
- **maxmemory: the replication backlog is not counted.** What the backlog
  has allocated (bounded by `repl-backlog-size`, 64 MB by default) is left
  out of what `maxmemory` is measured against, with what is queued for
  replicas, and is part of `mem_not_counted_for_evict`; `used_memory`
  includes it. `mem_replication_backlog` reports what the backlog has
  allocated, as Redis's does. Redis counts its backlog, which is 1 MB by
  default.
- **Scripts and `MULTI`/`EXEC` look at memory once, when they start, as in
  Redis 8.10.** Room is made before a script or an `EXEC` runs, and nothing
  is evicted while it runs. A write inside a script is refused for memory
  only if memory was over the limit when the script started and the script
  has had no write let through yet; a script with a first line, or a
  function, needs `allow-oom` or `no-writes` to run then. An `EXEC` that
  can make no room, with a queued command that may add to memory (a write,
  `FUNCTION LOAD`, or a script or function whose flags do not allow it),
  is refused whole with `EXECABORT`, as in Redis. A command that sizes what
  it allocates from its arguments (`BF.RESERVE`, `CF.RESERVE`, `CMS.INITBYDIM`
  and the like) makes no room inside a script or an `EXEC`: it runs if what
  it allocates fits, and is refused with `OOM` if not.
- **Replicas ignore `maxmemory`, as Redis's do (`replica-ignore-maxmemory
  yes`).** A replica applies its master's deletes and evicts nothing
  itself, `CONFIG SET maxmemory` included; its `maxmemory` and policy apply
  once it is promoted, from its next command.
- **A master that resumes from its saved replication point takes a new
  replication ID**, with the saved one as `master_replid2` up to the saved
  offset: a replica stopped at that point continues, and one further along
  is sent the dataset. Without the AOF, the saved point is removed at
  startup.
- **`SRANDMEMBER`, `HRANDFIELD` and `ZRANDMEMBER` build repeated picks
  outside the key lock and respect the output limit.** With a negative
  count, up to as many picks as the key has elements are made under the
  shard's read lock; more picks than that are made from a copy of the
  elements once the lock is released, so writers to the shard wait for the
  copy only. The reply is checked as it grows against the hard
  `client-output-buffer-limit` of normal clients, or 512 MB when that
  limit is 0, and a reply that would pass it is answered with an error.
  Inside a script or `MULTI` the same ceiling applies to each command's
  reply. Replies within it are the same as Redis's.
- **`ZREMRANGEBYLEX` on a sorted set whose members all have one score finds
  its range through the set's index (#1111, reported by
  @Parikalp-Bhardwaj).** The range's two ends are ranks, each found by a walk
  down the index (in a block, two binary searches), and only the members
  between them are visited and removed, as `ZRANGEBYLEX` and `ZLEXCOUNT`
  read such a range. On a set with several scores each member is compared
  with the bounds, in the set's order: the replies are the same.
  Replication, the AOF and keyspace notifications are as before.
  `benchmarks/1.3.0/regressions` suite 59 measures it.
- **Cluster: a key `MIGRATE` is moving is held for scripts and
  transactions whatever its hash tag.** From before `MIGRATE` reads its keys
  until it has deleted them here, a client's write to one waits for the
  move, a script that declares one waits for it, and a transaction that
  names one is answered `TRYAGAIN`, for a key with a hash tag as for one
  without. A client's `MIGRATE` takes the locks of its keys' hash tags
  (`lua-parallel-scripts`) after it has marked its keys as moving, and holds
  them until the keys are deleted; a script that runs beside others under
  one of those tags is waited for first. `MIGRATE ... COPY` takes the tags'
  locks only.
- **Transparent huge pages are off by default for all of the process's
  memory but the blocks of vector indexes, which ask for them
  (`disable-thp yes`, #1102).** A huge page is resident whole however little
  of it is in use, and a host whose `transparent_hugepage/enabled` is
  `always` backs every mapping so. The value slabs ask for no huge pages, and
  mimalloc, the allocator of the builds with Lua, is built not to ask for
  them for its memory. On Linux 6.18 and later the server sets
  `PR_SET_THP_DISABLE` with `PR_THP_DISABLE_EXCEPT_ADVISED`; on an older
  kernel it sets nothing where the host gives huge pages only to memory that
  asks (`madvise` or `never`), and turns them off for the whole process,
  vector index blocks included, where the host gives them unasked (`always`)
  or its settings cannot be read. The server logs at startup which of these
  it took, and why. `disable-thp no` leaves the host's setting in effect; it is read at
  startup, and `CONFIG GET disable-thp` shows it.
  `benchmarks/1.3.0/regressions` suite 58 checks RSS against `used_memory`
  for #1102's datasets on both builds. Measured on a Standard_D8s_v5 (Xeon
  8573C, Linux 7.0) against the same code with huge pages off for the whole
  process: RSS over `used_memory` the same on hosts set to `madvise` and to
  `always` (200,000 4 KB values: 1.022 on the default build, 1.023-1.031 on
  the `lua,tls` build), and filtered FLAT KNN of 1536-dimension vectors
  (suite 51, `big` rows) 1,012-1,075 queries a second against 851-890.

- **On the builds with Lua, worker threads hand mimalloc's free pages back
  to the system after a busy period (`allocator-give-back`).** Once the rate
  of commands and new connections has fallen and stayed low for a moment,
  each worker thread calls `mi_collect` on its own heap once, when RSS is
  far enough above what is allocated and within a cap on what a worker
  returns without being asked, so that RSS falls after a burst of
  connections without another command; `MEMORY PURGE` has every worker do
  so at once, whatever the gap. Nothing is added to the path of a command.
  See "Resident memory" in docs/CONFIGURATION.md. Suite 58's
  `full-10k-mixed-conns` checks RSS after such a burst against Redis.

- **`XINFO STREAM` counts a stream's nodes with binary searches over the
  recorded node starts, once a call; `XSETID … ENTRIESADDED` moves those
  starts with the count, so `radix-tree-keys`, `radix-tree-nodes` and
  `XTRIM … ~` after it answer as Redis does (#1086).**

- **`FT._LIST` and `FT.TAGVALS` answer a set, and `FT.SYNDUMP` a map,
  over RESP3 (part of #1004).** As Redis 8.10.3 answers them: `FT._LIST`'s
  index names are simple strings, and `FT.SYNDUMP` maps each term to its
  synonym groups. `FT.TAGVALS` and `FT.SYNDUMP` answer so in every
  `search-resp3-reply`; in the valkey shape `FT._LIST` stays an array of
  simple strings. Over RESP2 `FT._LIST`'s names are simple strings too, as
  Redis sends them; the other RESP2 replies are as they were.

- **`bind` takes a list of addresses, as in Redis (#1085).** `bind
  127.0.0.1 -::1`, `--bind "* -::*"`: `*` is every IPv4 address, `::*`
  every IPv6 address, and an address written with a `-` in front is passed
  over where the host does not have it. Every address of the list is
  listened on, on both I/O models, for the plaintext port, the TLS port and
  the cluster bus; `CONFIG SET port` and `tls-port` move them together.
  An address without the `-` that cannot be listened on stops the server at
  start-up, with a message that says why. `CONFIG GET bind` answers the list.
  IPv6 clients are shown in brackets (`addr=[::1]:51234`), as Redis shows
  them; `INFO replication` writes a replica's IPv6 address bare, as Redis
  does. `REPLICAOF`, `MIGRATE` and `CLUSTER MEET` take an IPv6 address, and
  cluster nodes talk over IPv6, with or without TLS; `CLUSTER NODES` and a
  `MOVED` redirect write an IPv6 address bare (`::1:7000`), as Redis does. A
  cluster node's own address is the first of its `bind` addresses when that
  is not `*` or `::*`, unless `cluster-announce-ip` names one.
  `CONFIG REWRITE` writes `bind` when one was set.

- **An idle connection holds a few kilobytes.** A connection's read buffer
  starts at a small read's room (4 KiB) and its reply buffers start empty,
  on both I/O models. A read buffer grown for a burst goes back to that size
  once the connection's requests are small again, with its reply buffers,
  and on the Tokio loop also once the connection has been quiet for
  `query-buffer-idle-resize-after`. A pool of many idle connections counts
  that much less against `maxmemory`.

- **`daemonize yes` in a configuration file is accepted (#1075).** A file
  brought from Redis with `daemonize yes` starts the server, which reports
  that the line has no effect: KiviDB runs in the foreground, under systemd,
  Docker or a process supervisor. `daemonize no` is read quietly.

- **A script's error reply begins `ERR`, as in Redis (#1054).** Redis
  makes `ERR` and the message of whatever a script raises with `error`.
  `error('MYERR bad')` replied `-MYERR bad`, and now replies
  `-ERR user_script:1: MYERR bad script: <sha>, on @user_script:1.`;
  `error('MYERR bad', 0)` replies `-ERR MYERR bad script: …`, and a
  `redis.call` error caught and raised again with `error(e, 0)` replies
  `-ERR ERR value is not an integer or out of range script: …`. A client
  that reads such a reply's code reads `ERR` now. `redis.error_reply` and
  `error({err = ...})` keep the code they give.

- **A script's error counts in `errorstat_ERR` and `total_error_replies`,
  once, as in Redis (#1054).** A runtime error such as `attempt to perform
  arithmetic on a nil value` was not counted at all.

- **`error` reads a number as Lua 5.1 does (#1054).** Raised with a level,
  a number gets the place before it, as a string does, and is written
  `%.14g`, as Redis's Lua writes it: `error(42)` on line 2 is
  `user_script:2: 42`, and `error(10/2)` is `user_script:2: 5`, not `5.0`;
  `error(10/2, 0)` replies `ERR 5`. A number a table raises as its `err`
  is written so too: `error({err = -0.0})` replies `-0`, and
  `error({err = 1e15})` replies `1e+15`. What a script catches is what it
  would catch in Redis: `pcall(error, 42)` gives the string `"42"`, where
  it gave the number; `pcall(error, 42, 0)` still gives the number.

- **`error` of a value that is not a string replies it with no place of its
  own (#1054).** `error(nil)`, `error(true)`, `error(false)`, `error()` and
  `error(42, 0)` reply `ERR nil`, `ERR true`, `ERR false`, `ERR nil` and
  `ERR 42`, then `script: <sha>, on @user_script:N.` with the line they
  were raised on, as in Redis; they replied `ERR user_script:1: nil …`
  whatever the line. Inside `coroutine.wrap`, `N` is the line in the
  coroutine, where Redis names the line of the call: Lua 5.4's `wrap`
  places a string only and raises anything else as it is (Redis's, Lua
  5.1's, places a number too, so that `error(42, 0)` there replies
  `ERR user_script:4: 42 …`).

- **A nil index error reads `attempt to index a nil value` however it is
  raised (#1054).** Caught and raised again with `error(e, 0)`, it replied
  the whole of Lua 5.4's message (`attempt to index a nil value (local
  't')`); it is cut now as the one raised where it happened is. Only
  Lua's own note is cut: a message a script wrote itself, as
  `attempt to index a nil value: bad key x`, is replied whole.

- **A function library's lines are counted from its `#!lua` line, under
  Redis's name `user_function` (#1054).** A `FUNCTION LOAD` error says
  `user_function:4:` where it said `library:3:`.

- **Rows with equal `SORTBY` values come in the order their documents were
  written, as in Redis (#1043).** `SORTBY … ASC` gives documents with the
  same value first written first, and `DESC` the reverse; documents without
  the value come last, in the same order. A query without `SORTBY` gives the
  matches that score the same in the order they were written, and a KNN
  query the vectors it returns that are as near (in an index with TAG,
  NUMERIC or TEXT fields). `FT.AGGREGATE` rows come in that order (but for
  rows that go into a `GROUPBY` of `COUNT`, `MIN`, `MAX` or `COUNT_DISTINCT`
  only, which are read in any; groups come in the order of their first
  documents written), and rows
  level on every `SORTBY` key keep it, or its reverse where the last key is
  `DESC`. A write that names a field of the index (`HSET`,
  `HINCRBY`, `HDEL` of an indexed field, a field of it that expires), a JSON
  write, or a value put under the key whole makes the document the last
  written; a write of other fields of the hash leaves it where it is, and a
  `RENAME` keeps its place. The
  documents an `FT.CREATE` finds already written come before those written
  after it, by key. The order is kept in snapshots (a last section,
  `KIVIDO1`, which 1.2 passes over), replayed from the AOF, and sent to
  replicas; documents loaded from a snapshot without it go by key. In a
  cluster each master's order is kept, and level rows of different masters
  come by their place in their master's order, then by key. Each document
  of an index with TAG, NUMERIC or TEXT fields takes 8 bytes more.

- **`INFO server` has `valkey_version` (#1039).** It is `9.0.1`, after `redis_version`, which stays
  `8.10.0`. Clients that take a server for Valkey read it: Open WebUI's Valkey vector store asks for
  9.0.1 or later before it uses valkey-search's commands. It is the lowest release it accepts, not
  valkey-bundle 9.2.0's:
  the hash field commands of Valkey 9 and valkey-search 1.2's search commands are answered, not every
  command of 9.x (`COMMANDLOG`, `DELIFEQ`, `CLUSTER MIGRATESLOTS`). `HELLO` still says `server redis`,
  version `8.10.0`.

- **An index that does not exist is named in valkey-search's words for a valkey-glide client (#1039).**
  `FT.INFO`, `FT.SEARCH`, `FT.AGGREGATE`, `FT.HYBRID`, `FT.DROPINDEX`, `FT.CURSOR` and every other
  `FT.*` command that takes an index name answers `Index with name '<name>' not found in database <n>`
  to a connection that takes valkey-search's shape (`search-resp3-reply`: a client that named itself
  GLIDE under `auto`, or every client under `valkey`), on RESP2 and RESP3. Every other connection gets
  `SEARCH_INDEX_NOT_FOUND Index not found: <name>`, as Redis 8.10 does. valkey-glide's callers look for
  `not found in database` to know an index is not there (Open WebUI's Valkey vector store creates its
  index on that answer). `FT.HYBRID` on an index that does not exist says so whatever follows the name,
  as Redis 8.10 does. A node answering a coordinator of its cluster, and a script, always get
  Redis's words.

- **`FT.INFO` and `FT.PROFILE` in valkey-search's shape (#1039).** In the shape a valkey-glide client is
  answered in (`search-resp3-reply`), `FT.INFO` lists a vector field's dimensions, metric, data type and
  algorithm in an `index` list, as valkey-search does, where the Redis shape lists them one after
  another (Open WebUI reads the dimensions of an index from there). `FT.PROFILE` is an array of the
  search's reply in that shape and a flat list of names and numbers (`parse.time`, `total.time`,
  `all.count`), which is the layout valkey-glide converts; valkey-search 1.2 has no `FT.PROFILE`, so
  there is no reply of its own to match. The Redis shape of both is unchanged.

- **A FLAT vector index keeps its vectors in fixed blocks by slot, and a
  filtered KNN goes from each matching document id to its vector (#1020).**
  The vectors of a FLAT index are in blocks of slots that never move, each
  on a cache line, in huge pages where the kernel gives them (the blocks an
  HNSW graph keeps, without links), with the slot of each key and, in an
  index with TAG, NUMERIC or TEXT fields, the slot of each document id. A
  KNN of the whole index reads the blocks in order; one whose filter the
  postings answer goes from each id the filter matched to its slot and
  measures the vector there, and copies a key only for a vector among the
  nearest so far. Each vector was a separate allocation found by its key: a
  key, a hash and a jump to a 6 KB block (at 1536 dimensions) for each
  matching document. An `HSET` of an indexed document writes its vector over
  the one in its slot (decoded there, with no allocation), a delete gives
  the slot back to the next document, and a scan lets the index's lock go
  to a waiting writer every 256 vectors, as the filtered KNN let it go
  every 256 keys. A KNN finds the same hits at the same distances; of
  vectors at the same distance, a KNN of the whole index keeps and lists
  them in slot order. A hit of a filtered KNN is tried against the filter
  on its own document when the postings gave an id back while the query
  ran (an id given back is given to the next document). A FLAT index
  keeps its blocks while it lives: after many deletes its memory stays at
  its peak, the slots given back taken by the next documents, until the
  index is dropped. Nothing changes on disk or on the replication stream:
  the index is built from the documents at load, as before. On an Azure
  `Standard_D8s_v5` (Xeon 8370C), the server on vCPUs 0-3 (`--threads 4`;
  Redis 8.12 `--io-threads 4 --search-workers 4`), a closed-loop client on
  4-7, 100,000 HASH documents with a 1536-dimension FLOAT32 COSINE vector,
  `KNN 5` with #1020's TAG filter of about 10,090 documents: 798 lookups a
  second at 8 connections and 806 at 64 (p99 11.5 / 90 ms), against 502 /
  510 for master before it, 486 / 482 for v1.2.2 and 488 / 500 for Redis
  (p99 29 / 232 ms). A filter of 100 documents: 27,480 / 30,555 (median of
  5; master 24,893 / 26,384, v1.2.2 25,076 / 27,003, Redis 12,168 /
  14,556). No filter: 77 / 76 (master 58 / 50, v1.2.2 57 / 58, Redis 46 /
  124). `HSET`s of a vector into the index (`redis-benchmark`, 16
  connections, pipeline 16): 389,900 a second (master 380,600); the index
  built again at load from 100,000 documents in 0.97 s (master 0.95 s,
  median of 6 starts, which spread over 6 %). `used_memory` for the index,
  a vector: 6,321 bytes at 100,000 x 1536 with a TAG field (master 6,325),
  384 at 1,000 x 64 (443); a small index starts with blocks of 8 slots,
  doubling, and at 100 x 64 takes 466 (425). Suite `51-filtered-flat-knn`
  of `benchmarks/1.3.0/regressions` measures it; see docs/PERFORMANCE.md,
  "Filtered KNN on a FLAT index".
- **`KEYS` reads its entries ahead and lets writes in between parts of a
  shard (#1018).** `KEYS` goes through a shard's buckets in parts of 4,096
  and asks for the lines of each entry's header and key as it finds the
  entry, visiting the entries 16 at a time, as a `SCAN` page does (#884):
  the walk waited for memory at nearly every key. Between two parts it
  looks whether a write waits for the shard and, if one does, lets it in;
  with nobody waiting it keeps the lock. A key there, unchanged, for the
  whole `KEYS` is in the reply, no key is in it twice, and a key written or
  deleted meanwhile may be in it or not (a shard whose table is resized
  between two parts is gone through again). Plane invalidates its cache
  with `KEYS *<path>*`: over 500,000 keys of 2 KB with 5 that match, on an
  Azure `Standard_D8s_v5` with the server on vCPUs 0-3 (`--threads 4`,
  Redis 8.10.3 and Valkey 9.2.0 `--io-threads 4`) and the clients on 4-7,
  `KEYS` alone takes 17.7 ms (master before it 43-46 ms, v1.2.2 202 ms,
  Redis 183 ms, Valkey 128 ms), 35 ns a key. memtier_benchmark `GET`s from
  500 connections with a `KEYS` every 250 ms: p99.9 6.5 ms (master 6.0,
  v1.2.2 340, Redis 189, Valkey 158), 338k a second (master 339k, v1.2.2
  329k, Redis 85k, Valkey 112k; 341k with no `KEYS`). With `SET`:`GET` 1:4
  of 2 KB values beside the scans, the `SET` p99.9 is 5.3 ms against
  master's 10.3, and 335k commands a second against 300k. On v1.2.2 the
  `KEYS` runs on the io_uring worker that read it and only that worker's
  connections wait (24 of 64 probe connections saw 249-514 ms, the others
  under 2 ms); since #762 it runs on a thread of its own, and no probe
  connection saw more than 4.3 ms. Suite `50-keys-wildcard` of
  `benchmarks/1.3.0` measures it.
- **`keyspace_hits` and `keyspace_misses` count a key a read command looks
  up as Redis does (#1022).** A hit when the key is there, whatever its
  type and whether or not the member, field or index asked for is in it
  (`HGET`, `SISMEMBER`, `ZSCORE`, `LINDEX` of a key that is there are
  hits; `WRONGTYPE` replies count a hit), a miss when it is not there.
  `LRANGE`, `STRLEN`, `SCARD`, `EXISTS`, `TYPE`, `TTL`, `PTTL`,
  `EXPIRETIME`, `TOUCH`, `DUMP`, `OBJECT ENCODING`, `COPY`, `SET ... GET`,
  the sorted-set reads (`ZRANGE` and its relatives, `ZCARD`, `ZCOUNT`,
  `ZLEXCOUNT`, `ZMSCORE`, `ZREVRANK`, `ZRANDMEMBER`, `ZSCAN`), `HRANDFIELD`
  and the sources of the set and sorted-set algebra commands (each key
  named counts) are counted; `HMGET` and `MGET` count each key once;
  commands that write (`LPOP`, `LMPOP`, `BLPOP`, `LPUSHX`, `HDEL`,
  `HGETDEL`, `HGETEX`, `SREM`, `SPOP`, `SMOVE`) count nothing, as in Redis.
  `ZINTER`, `ZINTERSTORE`, `ZINTERCARD`, `ZDIFF` and `ZDIFFSTORE` look every
  key up, as Redis does, and stop only at a key of another type: `ZINTER 2
  nokey s` with `s` a string answers `WRONGTYPE` (it answered an empty array),
  and `ZDIFF` counts each key once.
  The other read commands count too, each where it looks its key up:
  `GETBIT`, `BITCOUNT`, `BITPOS`, `BITFIELD_RO` and `BITFIELD` with only
  `GET`s, `BITOP`'s sources, `PFCOUNT`, `PFMERGE` (its destination and each
  source, as Redis reads them), `LCS` (both keys, before either's type is
  refused), `HTTL`, `HPTTL`, `HEXPIRETIME`, `HPEXPIRETIME`, `XLEN`,
  `XRANGE`, `XREVRANGE`, `XINFO`, `XPENDING`, `XACK`, `XCLAIM`,
  `XAUTOCLAIM`, `XREAD` and `XREADGROUP` (each stream twice, as Redis looks
  it up once for the IDs and once for the entries; a `BLOCK` that times
  out adds nothing, one a write ends counts again, as in Redis), `GEOPOS`, `GEODIST`,
  `GEOHASH`, `GEOSEARCH`, `GEOSEARCHSTORE`, `GEORADIUS`,
  `GEORADIUSBYMEMBER` and their `_RO` forms, `OBJECT REFCOUNT`, `SORT` and
  `SORT_RO` (and each key a `BY` or `GET` pattern names: `SORT l BY w_* GET
  o_*` of three elements with no `w_` or `o_` keys is 1 hit and 6 misses),
  `DIGEST`, the JSON reads (`JSON.GET`, `JSON.MGET`, `JSON.TYPE`,
  `JSON.STRLEN`, `JSON.OBJLEN`, `JSON.ARRLEN`, `JSON.OBJKEYS`,
  `JSON.ARRINDEX`, `JSON.RESP`, `JSON.DEBUG MEMORY`), `TS.GET`, `TS.RANGE`,
  `TS.REVRANGE`, the vector-set reads (`VCARD`, `VDIM`, `VEMB`, `VSIM`,
  `VINFO`, `VISMEMBER`, `VRANDMEMBER`, `VLINKS`, `VGETATTR`, `VRANGE`), and
  the reads of Bloom and cuckoo filters, count-min sketches, top-k and
  t-digests (`BF.EXISTS`, `BF.MEXISTS`, `BF.INFO`, `BF.CARD`, `BF.SCANDUMP`,
  `BF.DEBUG`, `CF.EXISTS`, `CF.MEXISTS`, `CF.COUNT`, `CF.INFO`,
  `CF.SCANDUMP`, `CF.DEBUG`, `CMS.QUERY`, `CMS.INFO`, `TOPK.QUERY`,
  `TOPK.COUNT`, `TOPK.LIST`, `TOPK.INFO`, and `TDIGEST`'s `MIN`, `MAX`,
  `QUANTILE`, `CDF`, `RANK`, `REVRANK`, `BYRANK`, `BYREVRANK`,
  `TRIMMED_MEAN` and `INFO`). The plain `GET` and `SET` code is unchanged.
  `tests/stats_keyspace.rs` holds the counts Redis 8.12.0 gives for 159
  commands, including the set and sorted-set algebra and STORE forms, a script, a
  transaction, expired keys and a blocking pop served at once and later,
  and for 332 more on fresh keys of every type (a key that is there, one
  that is not, one of another type). A probe of 588 such rows against Redis
  8.12 differs in `TS.MGET` and `TS.MRANGE` only, which count 2 hits for
  each series a filter matches in Redis and nothing here. Redis also counts
  a key looked up before an argument is found not to be a number (`LINDEX l
  notanint`) or a `WEIGHTS`, `AGGREGATE` or `LIMIT` is found not to parse
  (`ZUNION`, `ZINTER`, `ZINTERCARD`); those commands read their arguments
  first and count nothing.

- **io_uring workers finish a waiting socket read without interrupting the
  worker (#1015).** Each worker's ring is made with
  `IORING_SETUP_COOP_TASKRUN` (Linux 5.19 and later; on an older kernel the
  ring is made without it): when the request for a read that waited
  arrives, the kernel finishes the read at the worker's next system call,
  which it makes on every turn of its loop, rather than interrupting a
  running worker (an inter-processor interrupt, sent by the CPU that took
  the request in, usually the client's); a sleeping worker is woken as
  before. With one request in flight a connection, master sends 0.46 such
  interrupts a command; with the flag, none. A client that waits for every reply, and is itself the limit,
  gets more done: on an Azure `Standard_D8s_v5`, the server on vCPUs 0-3
  (`--threads 4`; Redis 8.10.2 `--io-threads 4`), @keyv/redis's benchmark
  shape (200,000 keys of 1 KB with a TTL, one `SET ... PX` then nine
  `GET`s, each reply awaited) from 4 Node 24 threads on vCPUs 4-7, median of
  5: 135.3k operations a second at 48 connections (master before it 129.5k,
  v1.2.2 128.6k, Redis 136.3k), 137.6k at 16 (132.2k, 131.8k, Redis 133.1k);
  the client's CPUs spend 4.3 µs a command in interrupts against 5.4 µs.
  memtier_benchmark `SET`:`GET` 1:9 of 1 KB: 241.5k against 221.7k at
  pipeline 1 and 50 connections, 1.64M against 1.45M at pipeline 16; every
  pipelined row is level or ahead. The server's CPU at rest (0.003) and
  under that load is unchanged: nothing spins. The tokio loop, which is
  also what runs under Docker's default seccomp profile (it refuses
  io_uring), is unchanged. See docs/PERFORMANCE.md, "Request-response from
  many connections"; suite 49 of `benchmarks/1.3.0/regressions` measures it.
- **A `SETBIT` that leaves the bit as it is, and a `BITFIELD` or
  `BITFIELD_RO` that writes nothing, read a long string where it is kept
  (part of #1016).** `SETBIT` reads the bit where the string is kept and
  copies the string only when it writes. `BITFIELD` and `BITFIELD_RO` read
  a string of 4 KiB or more where it is kept and copy it only for a write
  that succeeds; a shorter one kept in its key's entry is copied once to
  be read. The time these commands take is the same whatever the string's
  length. Server time a call on a 64 MiB string: on an Azure
  `Standard_D4s_v5` (Xeon 8473C), a `SETBIT` that changes nothing 1.52 µs
  (master before this change: 63,313 µs), a `BITFIELD` with one `GET`
  0.24 µs (132,208 µs), a `BITFIELD` whose `OVERFLOW FAIL` write fails
  0.46 µs (132,012 µs); on an Apple M3 Pro (`--threads 4`, median of 3),
  0.41 µs (1,785 µs) and 0.17 µs (2,849 µs) for the first two. Four
  connections sending that `SETBIT` to one 64 MiB key: 141,627 calls/s
  (16), with another connection's `SET` every millisecond at a p99 of
  102 µs (267 ms).
- **A `SETBIT` that changes a bit writes it where the string is kept
  (part of #1016).** When nothing but its key holds the string, and the
  string, grown or not, still fits where it is kept, the bit and any zero
  bytes it grows by are written in place: the string is not copied. A
  string held elsewhere (shared with another key since a `COPY`, being
  read by a `DUMP`, or captured by a `BGSAVE`, an AOF rewrite or a
  replica's full sync) is copied once and the copy written; the holder
  keeps the bytes from before. Before this change every `SETBIT` that
  changed a bit copied the string twice. Replies, time to live, `WATCH`, keyspace
  events, the AOF and replication are as before. Counted in a test build,
  the most a `SETBIT` that changes a bit of a 64 MiB string allocates
  while it runs (not the memory the string itself takes) was 128 MiB, two
  copies of the string; it is now 24 bytes, or one copy when the string
  is held. Server time a call, from `INFO commandstats`, on that string on
  an Apple M3 Pro (release build, tokio, `--threads 4`, one connection,
  median of 3 runs; preliminary, from one machine): 0.64 µs (before this
  change: 2,643 µs), 1,348 µs (2,626 µs) when a `COPY` shares its bytes,
  and 1,286 µs (13,629 µs) when each call grows it by a byte. On an Azure
  `Standard_D4s_v5` (Xeon 8370C, Linux, release build, default threads, one
  connection, a bit set and cleared by turns, 2,000 calls), server time a
  call on a string of 64 KiB, 1 MiB and 64 MiB: 1.01, 1.13 and 1.01 µs
  (master before this change: 4.08, 131 and 70,684 µs; Redis 8.12.0, run by
  hand on the same machine: 0.33, 0.37 and 0.48 µs); the client's time a call, round trip included, 29.6,
  31.0 and 28.3 µs (33.2, 175 and 70,802 µs; Redis 28.2, 28.2 and 32.1 µs).
- **An `APPEND` writes where the string is kept, and a long string keeps
  room for the next appends (part of #1016).** When nothing but its key
  holds the string, `APPEND` writes the new bytes in place: in the key's
  entry or its slab block while the string keeps its block size, and in a
  string of more than 26,208 bytes (the system allocator's) into the room
  its block keeps. A block an `APPEND` makes or grows has room for a
  quarter of the string's length more, at most 16 MiB and none past
  512 MiB; one with no room left is grown with `realloc` by a quarter again,
  which the allocator can often do where the block is, or by remapping its
  pages, rather than by copying it.
  A run of appends then costs the same a call whatever the string's length.
  Before this change an `APPEND` onto a string not kept in its key's entry
  (about 4 KiB and longer) copied it whole. A string held elsewhere (shared
  with another key since a `COPY`, being read by a `GETEX` or `DUMP`, or
  captured by a `BGSAVE`, an AOF rewrite or a replica's full sync) is copied
  once, into a block with that room, and the holder keeps the bytes from
  before. The room is allocated memory: `used_memory`, `maxmemory` and
  `MEMORY USAGE` count it, at most a fifth of the block. Replies, `STRLEN`,
  `DUMP`, `DEBUG DIGEST-VALUE`, snapshots, the AOF and replication use the
  string's length, and a string loaded from a snapshot or a full sync has
  no room. A `COPY` shares the block, room included, with the new key; the
  next write to either key copies it, an `APPEND` into a block with room and
  any other write at the string's exact length. A string that stops being appended to keeps its room
  until a `SET` of another length writes it. Replies, time to live, `WATCH`,
  keyspace events, the dirty count, the AOF and replication are as before,
  an empty `APPEND` included (it counts as a write, as in Redis). Inline,
  slab and entry layouts and the string header are unchanged: a block of
  the system allocator's has a size word in front of its header. On an
  Azure `Standard_D4s_v5` (Xeon 8370C, Linux, release build, default
  threads, one connection; Redis 8.12.0 in this entry is a run made by hand
  on the same machine, beside the suite's pinned Redis 8.10.2), server time a call (`INFO commandstats`) of an
  `APPEND` of 3 bytes onto a string of 64 KiB, 1 MiB and 64 MiB: 0.88, 0.50
  and 0.33 µs (master before this change: 2.83, 70.1 and 37,767 µs; Redis
  8.12.0: 0.70, 0.34 and 0.50 µs); of 1 KiB: 1.00, 0.68 and 1.48 µs (86.0,
  84.2 and 37,669 µs; Redis 0.98, 2.18 and 0.83 µs). A loop appending
  100 bytes until the string is 256 MiB (2,684,355 calls): 0.16 µs a call,
  no call over 1 ms (the slowest 0.68 ms at the client), a peak RSS of
  275 MiB (Redis: 0.75 µs a call, the slowest 151 ms, a peak RSS of
  538 MiB); to 8 MiB, 0.10 µs a call (master: 457 µs, 42 s in all against
  2.4 s). After it the string holds 14.8 MB of room (5.5 % of its length;
  Redis 67 MB, 25 %); a 1 MiB string after one append of 100 bytes holds
  262,169 bytes (25 %). 10,000 strings each built by 100 appends of 100
  bytes take 10,143 bytes of `used_memory` and 13,611 of RSS each (master:
  10,143 and 13,897; Redis: 14,390 and 19,582). An `APPEND` onto a 64 MiB
  string a `COPY` shares copies it once (34.9 ms), and the next ones are in
  place (master: 37,467 µs every call). Suite 53 of
  `benchmarks/1.3.0/regressions` gates these and the `SETBIT` and
  `BITFIELD` rows at 64 MiB against v1.2.2 (38,110 µs an `APPEND` there).
- **`SETRANGE` and `BITFIELD` write where the string is kept (part of
  #1016).** Both go through the same in-place string edit as `SETBIT`:
  when nothing but its key holds the string and the result still fits
  where it is kept, the new bytes are written there and the string is not
  copied. Otherwise (a `SETRANGE` that outgrows the string's block, or a
  string shared with another key since a `COPY`, being read by a `DUMP`,
  or captured by a `BGSAVE`, an AOF rewrite or a replica's full sync) it
  is copied once, and a holder keeps the bytes from before. The time to
  live is kept. A `SETRANGE` with an empty value writes nothing, does not
  create a missing key, and is not a write: it is not logged, replicated
  or counted, and fails no `WATCH`, as in Redis.
  `BITFIELD` runs its operations in order on the stored bytes, with the
  key's shard locked from the first to the last, each reading and writing
  only its field's bytes. It grows a string as an `APPEND` does, in its
  block when there is room, else into a block with room for more,
  zero-filled to the field. An `OVERFLOW FAIL` write that is refused
  writes nothing and grows nothing. A `BITFIELD` is a write when an
  applied `SET` or `INCRBY` changes its field or grows the string, also
  when a later one puts the bits back, as in Redis 8; one that changes
  nothing is not logged, replicated or announced, and fails no `WATCH`.
  A write counts one change, as any write command does. A signed
  `INCRBY` that wraps past the field's largest value replies with the
  value it stores (`127 + 1` on an `i8` is `-128`), as Redis does.
- **A `SETRANGE` written from a string's end grows it as an `APPEND`
  does (part of #1016).** When the key holds a string and the value is
  written at or past its end, the string grows into the room its block
  keeps; a block with no room left is grown with `realloc`, which the
  allocator may do by moving it, and a string held elsewhere is copied
  once, each into a block with room for a quarter more, at most 16 MiB.
  Before this change such a `SETRANGE` copied a string of more than
  26,208 bytes whole on every call. A missing key is made at its
  length, and a value that starts inside the string is written as
  before. The room is allocated memory: `used_memory`, `maxmemory` and
  `MEMORY USAGE` count it. Replies, time to live, `WATCH`, keyspace
  events, the dirty count, the AOF and replication are unchanged.
- **A save keeps about 8 MiB of collections in memory a capture thread
  while the disk keeps up (#825).** A save lays out the values that are not strings when it
  captures the dataset, with writes held. For `dump.kdb` each capture thread
  lays them out in 1 MiB buffers and hands each one, once full, to a writer
  thread of its own, which writes it to a spill file in the data directory
  (one a capture thread, with no name: `O_TMPFILE`, or a file removed once
  open); the snapshot copies them into `dump.kdb` as it is written, checks
  each against the xxh3 its writer took, and gives the spill file's blocks
  back as it goes. A capture thread never waits for the disk: when its
  writer is behind, a full buffer stays in memory until there is room, so
  the disk's speed adds nothing to the time writes are held. Without
  `FALLOC_FL_PUNCH_HOLE` (other systems than Linux, or a filesystem
  that lacks it) a save needs room for the collections' part of the dump
  beside the dump. Measured on an Azure D4s_v5
  under a writer (regression suite 47, server on 2 CPUs): for 20,000 sorted
  sets of 800 members (a 480 MB dump), `Pss` grows by 12 MiB during the
  save (1.2.2: 461 MiB) and the slowest write meanwhile takes 358 ms (1.2.2:
  384 ms), on a Xeon Platinum 8370C; for 20,000 hashes of 800 fields (672
  MB), 2.5 MiB (1.2.2: 642 MiB) and the slowest write 511 ms (1.2.2: 498
  ms), on a Xeon Platinum 8473C (the same suite there gives the sorted sets
  413.5 ms, 1.2.2: 448.8 ms: the two CPU models are not the same speed). The capture walks a
  hash or set kept as a table asking for its entries a few groups ahead
  of the one it reads, and writes a field name of ASCII bytes as it is.
  On a disk that does not keep up the buffers wait in memory, and the
  save holds up to what 1.2.2 holds. The dump is the same, byte for byte.
  A save whose spill
  fails (a full disk, bytes read back otherwise than written) fails, writes
  go on, and the previous dump stays. A checkpoint whose capture fails
  removes the `appendonly.aof.rewrite.tmp` it prepared. A replica's full
  sync and an online backup make their image in memory.
- **A script that keeps to its keys runs beside others when they have no
  hash tag (#1049).** With `lua-parallel-scripts yes` (the default), a
  script whose `KEYS` all lack a hash tag runs beside other commands, under
  its keys' locks, when it is sent by `EVAL` or `EVALSHA` and its source
  shows that it touches no other key: every `redis.call`/`redis.pcall` names
  its command with a string literal, of a list of commands whose keys are
  known (`GET`, `SET`, `DEL`, `INCR`, `EXPIRE`, `HSET`, ...), and gives each
  key as `KEYS[n]`; `KEYS` and `redis` are only read, never assigned or
  passed on; and nothing that reaches the globals another way (`_G`, `_ENV`,
  `loadstring`, `setmetatable`, ...) is named. That is read from the text
  once per thread and script, before it runs, and only chooses where the
  script runs: while it runs, the server holds it to its keys. Any other
  script with a key without a tag runs alone, as before, and may touch what
  it likes (BullMQ's and Sidekiq's scripts are of that kind). From the first
  run of such a script, which is alone, a command on a key without a tag
  takes that key's lock, shared: it waits for a script on the key, not for
  other commands. Every key a command names is then locked, tagged or not,
  wherever it comes among them. Once no such script has run for a minute,
  or with `lua-parallel-scripts tags` or `no`, those locks are let go of
  again, at a moment the command gate can be held alone, tried for a few
  milliseconds at a time;
  `INFO stats` says whether they are taken (`untagged_key_locks`), how often
  that was switched (`untagged_key_locks_on`, `untagged_key_locks_off`) and
  how often the switch off waited for a later moment
  (`untagged_key_locks_off_later`). Eviction and active expiry leave a key
  whose lock a script running beside others holds until it is done;
  eviction never leaves a key because a client's command is at it. See
  "Scripts that keep to their keys" in
  [docs/SCRIPTS.md](docs/SCRIPTS.md); regression suite 54 records
  yii2-redis's `Mutex` cycle. A script that runs alone, and a function,
  waits asleep on its connection for the scripts running beside others, as
  an `EXEC` does. A script running beside others for longer than
  `lua-time-limit` makes other clients' commands `BUSY`, as a script
  running alone does, and so are the commands, scripts and `EXEC`s waiting
  for it; `SCRIPT KILL` stops it if it has not written, and answers
  `UNKILLABLE` when every running script has. With `--io-model uring` a
  worker running a long script reads its connections when the script ends;
  commands that take the gate alone, such as `FLUSHALL` and `DBSIZE`, wait
  on their thread for running scripts for at most `lua-time-limit`, and are
  then answered `BUSY`.
- **`lua-parallel-scripts` takes `yes`, `tags` or `no` (#1049).** `tags`
  runs beside others only scripts whose `KEYS` all carry a hash tag, as
  1.2.2 does, and never locks keys without a tag; `yes` (the default) adds
  the scripts that keep to keys without a tag; `no` runs every script
  alone. `true` and `false` are taken for `yes` and `no`, on the command
  line, in the config file and by `CONFIG SET`; `CONFIG REWRITE` writes the
  value set at run time. See [docs/CONFIGURATION.md](docs/CONFIGURATION.md).
- **In a build with Lua, a command takes the lock of each tagged key it
  names whatever `lua-parallel-scripts` says (#1049).** The setting decides
  whether scripts run beside others; a script that started under the other
  setting finds its tags locked all the same.
- **Plain commands are answered between scripts that run alone (#880).** A quick script that runs alone (its key has no hash tag, or
  `lua-parallel-scripts no`) and comes while another one is running is run
  right after it, by the thread running that one, in a run: the first
  script holds the other commands back where it would on its own, after its
  checks, and they stay held back for the scripts after it until 200 µs
  have passed and the script then running has finished. The other commands
  wait once for a run instead of once for each script; the script-runner
  thread takes only the scripts left over. A script that has to wait (a
  slot handoff, a `MIGRATE` of its key) lets the other commands in while it
  waits. Nextcloud's mix (`GET` 40, `TTL` 15, `INCRBY` 15, `EXPIRE` 15,
  `EVALSHA` of its compare-and-delete on a key with no tag 12, `SETEX` 3;
  500 connections, `--threads 4` on 4 CPUs of an Azure `Standard_D8s_v5`,
  io_uring): 321k ops/s with a p99 of 2.45 ms, against 289k at 8.45 ms for
  the build before (the same mix with no script: 2.53 ms); at 200
  connections the p99 is 0.90 ms, against 4.38. Each script is still alone:
  no other command runs beside it or between two of them, and replicas and
  the AOF get the scripts in the order they ran. `INFO stats` counts the
  runs and the scripts' takes of the gate in them (`scripts_alone_runs`,
  `scripts_in_alone_runs`; a script sent back to wait and run again takes
  it twice). A script with no hash tag still runs one at a
  time; see [docs/SCRIPTS.md](docs/SCRIPTS.md) and docs/PERFORMANCE.md.
- **Scripts on one key or one hash tag are run by the thread holding the
  key's turn (#1167).** A script running beside others that finds another
  one running on its key (or its tag) is queued for the key; the thread
  running that script runs the queued ones after it, in the order they
  were queued, for up to 200 µs, and sends each its reply. A command or a
  script of several keys waiting for the key goes before the queued
  scripts; a queued script handed back (a slot handoff, a key move, or
  parallel scripts switched off since it was queued) is dispatched again
  and queues again if it finds the turn held. No thread is woken
  between two scripts on the key. It hands the turn to the next queued
  script, which runs on its own connection's thread, when a command or a
  script of several keys waits for the key, a walk of the keyspace or an
  `EXEC` waits for the scripts beside others, or a slot handoff or a key
  move is under way. Queued scripts are answered `BUSY` once a script has
  run longer than `lua-time-limit`. Each script is atomic, and replicas and
  the AOF get the scripts in the order they ran. The compare-and-delete
  release from 32 connections on one key goes from 162.6k to 187.9k calls a
  second by `EVAL` with `--threads 4` (Redis 8.10.2: 212.3k), and from
  188.2k to 204.9k with `--threads 2` (Redis: 129.4k), on 4 vCPUs of an
  Azure `Standard_D8s_v5`. `INFO stats` counts the scripts run this way
  (`scripts_run_by_turn_holder`). See "Scripts on one key" in
  [docs/SCRIPTS.md](docs/SCRIPTS.md); suite 63 of `benchmarks/1.3.0` keeps the rows.

- **A queued script's connection looks for its reply instead of sleeping
  until woken (#900).** A quick script that runs alone and was queued
  behind another one is waited for by its connection between turns of its
  thread's loop, for up to 400 µs, and only then with a waker: the thread
  serves its other connections meanwhile, and the thread running the
  scripts does not wake it for each reply. On io_uring a thread hands its
  connections' reads and writes to the kernel once every 20 µs while any of
  them looks. A connection that looks and finds nobody running scripts and
  some queued runs them, as the thread that ran its own script does (not
  while a slot handoff or a `MIGRATE` is under way). Connections look only
  where the CPUs the process may use (its mask and its quota) leave one
  beyond the workers and the script-runner thread (the default worker
  count, the CPUs minus 2, does on 4 CPUs or more; `--threads 4` on 4 CPUs
  does not), and a thread whose looks keep missing (8 in a row) stops
  looking for 1 ms to 100 ms. A queued script's arguments are copied into
  one buffer. Each script still runs alone, in the queue's order, and
  replicas and the AOF get them in the order they ran. centrifuge v0.40.1's
  Redis broker benchmarks (`rd_single`, 4 pipelined connections, `--threads
  2` on 4 CPUs of an Azure `Standard_D8s_v5`, ns/op as a ratio to Redis
  8.10.2, PARALLELISM 16 / 128, medians of 3): `History_1Ch` list 1.31x /
  1.32x to 0.91x / 0.97x, stream 0.91x / 0.88x to 0.66x / 0.66x;
  `Publish_History_1Ch` list 1.27x / 1.49x to 0.97x / 1.03x, stream 1.13x /
  1.12x to 0.75x / 0.79x; `Pub_History_ManyCh` list 1.34x / 1.43x to 0.95x /
  1.03x, stream 1.16x / 1.21x to 0.81x / 0.85x. See docs/PERFORMANCE.md.

- **Hash field names are bytes in memory, and ACL key and channel patterns
  are bytes (#510).** Last of the four steps of #437:
  - A hash keeps a field as the bytes it was sent as, in a block and in a
    table alike. `HSCAN MATCH` matches those bytes,
    `hash-max-listpack-value` and `MEMORY USAGE` count them, and the field
    events of keyspace notifications (`hexpired`, `hdel`, `hexpire`,
    `hpersist`) carry them.
  - KDB snapshots, `DUMP` payloads (and so `MIGRATE` and slot migration),
    full syncs and `DEBUG DIGEST-VALUE` write a field name as 1.2 wrote it,
    so a snapshot, an AOF, a payload or a replication stream of either
    version reads the same on the other, byte for byte.
  - A Redis, Valkey or KeyDB RDB file's hash fields, with their TTLs, load
    as their bytes.
  - `HIMPORT PREPARE` keeps a fieldset's names as their bytes, and
    `HIMPORT SET` sends them on so.
  - `ACL SETUSER` takes key and channel patterns (`~`, `%R~`, `%W~`, `&`,
    in selectors too) and passwords of any bytes, and a pattern matches a
    key's or channel's bytes exactly. `ACL LIST`, `ACL GETUSER`, `ACL LOG`'s
    `object` and the ACL file give a pattern's own bytes, as Redis writes
    them.
  - The ACL file: a user name is read as written, whatever it begins with,
    and a file written by an earlier version loads to the same users and
    rules (a line is split at white space as before; a pattern read from
    the file may hold a NUL). A rule word that begins with a quote is read
    as Redis reads a quoted one (`"~app:\xff*"`), and a line that is not
    UTF-8 is split at ASCII white space.
  - `ACL SETUSER` refuses white space (any Unicode white space) and NUL in
    a key or channel pattern, and white space in a user name: what it takes
    is saved by `ACL SAVE` and reads back the same.
  - A `RESTORE` payload or a KDB file that names one hash field twice, in
    two spellings that stand for the same bytes, is refused.
  - Going back to 1.2.x: an ACL file saved with a pattern that is not UTF-8
    in it is refused by 1.2.x at startup and by its `ACL LOAD`; remove the
    pattern (or the user) before the rollback.
- **A script's command on a key it did not declare is routed while its
  slot is being moved (#340).** With the script's slot `MIGRATING` or
  `IMPORTING` on the node, such a command is routed as a client's would
  be, and one a client would be sent elsewhere for (`-ASK`, `-MOVED`) or
  asked to retry (`-TRYAGAIN`) fails in the script with `ERR Script
  attempted to access a non local key in a cluster node`, as in Redis. A
  write to an undeclared key that a `MIGRATE` is moving at that moment
  fails with `TRYAGAIN`. The keys a script declares in `KEYS` are not
  routed again, and a script may delete and make them again while their
  slot moves. A script that fails part way keeps the writes of the
  commands it ran before, as in Redis. `MIGRATE`'s `TRYAGAIN` reply names
  a key deleted at the source while it was being moved apart from one
  written there. A slot that is not being moved costs scripts nothing
  more. See [docs/SCRIPTS.md](docs/SCRIPTS.md).
- **Cluster votes tell a refused replica the newer owner, and check manual
  failovers too (#742).** A master that refuses a replica its vote because
  it knows a newer owner of slots the replica claims answers with that
  owner and the slots it last claimed in its own heartbeat to that master,
  at the epochs it gave (an `UPDATE`, as in Redis). The replica takes them
  in as if the owner had told it, and asks again for the slots its master
  still has: when the masters it asks have heard that owner directly since
  they last started, it is elected in its first election even when it
  cannot reach the new owner itself, and if its master has none left it
  follows the new owner. `CLUSTER FAILOVER` and `CLUSTER FAILOVER FORCE` now send
  the replica's claims too, to masters that say they read them (a
  `vote-claims` token in their heartbeats), and are refused and corrected
  the same way; a master of 1.2 is asked as before. A vote request whose
  claims are not valid claims is refused.
- **Cluster: a config epoch collision between a master and the replica that
  took it over (#743).** A `CLUSTER FAILOVER TAKEOVER` picks its epoch on
  its own, and can pick the one its master had just taken unannounced (the
  end of a slot import, `CLUSTER BUMPEPOCH`). When the master comes back,
  the replica's claim of its slots at that epoch is the one kept: the
  master, and every node that knew the replica as its replica, take it at
  the tie, and on the collision the replica is the one that moves to a new
  epoch, whatever the node ids. Claims in a heartbeat are now taken in
  before a collision is resolved, as in Redis. Which node took over from
  which is kept across restarts: nodes.conf's `vars` line gains
  `tookOverFrom <id>` and `yieldedTo <id>,...` while such a link holds (an
  earlier version skips them).
- **Cluster: a slot handover whose destination failed, or whose source
  restarted (#743).** A source whose destination was marked FAIL before it
  answered the takeover waits, while a replica of the destination is up and
  for as long as an election can take, for that failover: a replica elected
  with the slots keeps them (with the writes the destination took), and the
  source gives them up; otherwise the source claims them again as before. A
  handover under way is listed in `<cluster-config-file>.handovers`; a
  source that starts again with one listed holds writes until it knows where
  the slots went (the destination says it took them or not, a claim of them
  arrives, or the destination failed), instead of serving them at once.
  A node whose `<cluster-config-file>.handovers` cannot be read whole (cut
  short, a line that does not read, not text, a read error) does not start,
  with `cluster handovers file '...' is unreadable: ...`, and leaves the
  file as it is: check the slots it lists (`CLUSTER SHARDS` on another
  node), then remove it by hand to start the node.
  COMMANDS.md says what each kind of `CLUSTER FAILOVER` guarantees and how
  a config epoch collision is resolved.
- **`ZRANDMEMBER` costs the count asked for, not the size of the sorted
  set (#862).** A large sorted set (past `zset-max-listpack-entries`) found
  its random members by walking its member table up to the last position
  picked. The table is now asked for a bucket by its number: each member is
  a random bucket, tried again while it is empty, so every member is as
  likely as any other. A distinct sample of up to a third of the set is
  picked a bucket at a time (a bucket that comes up twice is picked again);
  a larger one walks the table once, which is then no longer than the
  answer; a table left less than an eighth full (a set that lost most of
  its members) is walked once a call, as before. A table of up to 65,536
  buckets is made smaller when a removal leaves it less than an eighth
  full, and any table after a `ZADD` or `GEOADD` that reserved it for
  members given more than once, or a bulk removal (`ZREMRANGEBY*`) of as
  many members as it held; a bigger table emptied one member at a time
  keeps its size, as before, since giving that memory back stalled the
  command (14 ms for a million-member set's table). Over a million members, server time a call (`INFO
  commandstats`), master before this change, now, and Redis 8.10.2:
  `ZRANDMEMBER z` 1,047 us, 1.0 us, 1.1 us; a count of 10 1,975 us,
  3.2 us, 8.2 us; 1000 2,454 us, 159 us, 711 us; -1000 2,444 us, 243 us,
  485 us. At 100,000 members a count of 10 went from 143 us to 1.3 us.
  Small sets (one block) are read by index as before. Replies are the
  same: a count of the set's size or more is the whole set from the
  highest score down, a positive count is distinct members in random
  order, a negative one may repeat.

- **A command reads the clock once (#632).** The first time a command
  needs the time, it reads the clock, and every later expiry check in the
  same command uses that reading, as Redis's `commandTimeSnapshot` does:
  the look a write on a master makes for the keys it names that are past
  their time, the command's own lookups, hash field deadlines, and the
  times to live it sets or reports. A key is either live or expired for
  the whole command, so `SUNIONSTORE`, `BITOP`, `PFMERGE`, `ZUNIONSTORE`,
  `SORT … STORE`, `GEOSEARCHSTORE`, `COPY`, `LMOVE`, `SMOVE` and the other
  commands that read one key and write another find their sources as that
  first look found them. A transaction keeps one reading for its whole
  `EXEC`, and a script one for its whole run; the script of an `EVAL` or
  `FCALL` uses the time its command had already read. The background
  expiry cycle and eviction go by the clock as before, and replicas still
  never expire keys by their own clock. A command that looks at no key
  with a time to live reads no clock at all.

- **A restart replays the new log of an unfinished checkpoint only when
  the old log matches that record (its length, and its last 4 KiB)
  (#277).** A turn-over's new `appendonly.aof` now opens with a record of
  where the old log (`appendonly.aof.prev`) ended. When a power failure
  leaves the old log short of that, the restart replays the old log up to
  its last whole record and does not replay the new log after it; it says
  so in a `[WARN]`, keeps the new log aside as
  `superseded.<ms>.<n>.appendonly.aof` with instructions, and starts the
  log again after the old one. None of the writes left out had been
  reported synced: a sync of the new log (under `appendfsync always`, or
  for `WAITAOF`) first syncs the old one. An old log that ends in a record
  cut short is cut after its last whole record at that restart, before a
  later checkpoint can add records to it. Under `everysec` and `no` the
  checkpoint also syncs the log just before it turns it over, so the old
  log's last sync has little left to write. See "The old log is complete
  before the new one is replayed" in docs/PERSISTENCE.md.
- **A write to the AOF that the disk takes only part of is taken back.**
  The log is cut to where it was before the write, and the write's
  records, with all queued after them, are written first once the disk
  takes them. Until then commands that would be logged are refused with
  `-MISCONF Errors writing to the AOF file: <error>`, as Redis refuses
  them (reads are served), the held writes' replies wait (at most 5
  seconds, as for a disk that is behind), `WAITAOF` counts no sync, and
  `aof_last_write_status` reads `err`; once the disk takes them, writes are
  accepted again. At most 256 MiB is held; past that the server stops. A
  shutdown with writes still held says how many bytes are in memory only:
  a `SHUTDOWN` keeps the server running, as when its final save fails, and
  `SHUTDOWN NOSAVE` exits with status 1. See "A write to the log that the
  disk takes only part of" in docs/PERSISTENCE.md.
- **Pipelined writes of kilobyte values are about twice as fast on the
  Tokio loop, and a long pipeline through a small receive buffer no longer
  stalls (#432).** The loop read a client 4 KiB at a time through a stack
  array and copied it into the query buffer; it now reads into the query
  buffer itself, 4 KiB at first and up to 32 KiB once a read fills its
  room, and gives the room back after a few small requests or once the
  client is quiet, also after a read that exactly filled it. On an Azure
  D4s_v5 with one worker (50 connections), `SET` of 1 KiB values at
  pipeline 16 went from 295k to 587k requests a second, and of 4 KiB values
  at pipeline 32 from 99k to 222k; the server's instructions a command fell
  by 17 % and 37 % there, and by 25-32 % for single 8 and 16 KiB `SET`s.
  Pipelined 100-byte commands cost what they did. An idle connection
  holds about 19 KB instead of 23 KB, and 10,000 connections that each
  sent one 32 KiB pipeline and then a `PING` every 100 ms hold 191 MB
  instead of 231 MB.
  The reads made while replies wait to be written, and the turns that run
  what they read, are 32 KiB too: at 4 KiB, a client with a 64 KiB receive
  buffer that sent a 19 MB pipeline of small `SET`s before reading a reply
  was answered a few hundred bytes at a time, its receive buffer filled
  with the overhead of those segments, and it and the server waited for
  each other for good; it now takes 0.13 s. This applies wherever the Tokio
  loop serves clients: on macOS and Windows, and on Linux with
  `--io-model tokio` or when the default `--io-model auto` finds io_uring
  unavailable (under Docker's default seccomp profile, for one). TLS
  connections use the Tokio loop under either model.
  `benchmarks/1.3.0/regressions/suites/35-tokio-pipelined-reads.py`
  re-measures the two rates against v1.2.2 and the pipeline. Thanks
  @Parikalp-Bhardwaj.

- **With `lua-parallel-scripts` on, `KEYS` and `SCAN` no longer stop
  every connection (#772).** So that a walk of
  the keyspace never finds a script running beside others part-way
  through, they took the command gate alone: a `KEYS` over a million keys
  held every connection for as long as it ran, and one that waited for a
  script held back every command behind it on every thread. They now keep
  out only the scripts running beside others, which keep them out in turn
  (a lock per thread a script runs on, which the script holds alone and a
  walk holds shared); they run beside every other command and each other,
  as with `lua-parallel-scripts no`. A reply of `KEYS`, or a page of
  `SCAN`, still finds each script's keys as they were before it or as they
  are after it, as in Redis. A script that finds a walk under way waits
  for it asleep, off its thread; one that finds walk after walk stops
  waiting after three and holds the walks after it back, so a loop of
  `SCAN`s cannot keep scripts out. A walk that finds a script running
  beside others waits for it on its thread; on the Tokio loop it hands that
  worker's other tasks to another thread first, including the one queued
  to run next, which no other worker takes, so new connections and the
  thread's other clients are not held with it. The other commands that read keys they
  do not name take the same locks, shared, as `KEYS` and `SCAN`: `INFO`
  (with no section, or `keyspace`, `default`, `all` or `everything`),
  `MEMORY STATS` and `MEMORY DOCTOR`, `FT.SEARCH`, `FT.AGGREGATE`,
  `FT.HYBRID`, `FT.CURSOR`, `FT.PROFILE`, `FT.INFO`, `FT.TAGVALS`,
  `FT.SPELLCHECK`, `SORT` and `SORT_RO` with a `BY` or `GET` pattern,
  `TS.MGET`, `TS.MRANGE`, `TS.MREVRANGE`, `TS.QUERYINDEX`,
  `TS.QUERYLABELS`, and `CLUSTER COUNTKEYSINSLOT`, `SLOT-STATS` and
  `GETKEYSINSLOT`. A node coordinating a search across a cluster holds them
  for its own part only, not while it waits for the other masters. A
  script that runs beside others may not call these commands; it gets the
  error a `KEYS` gets there. Commands that are neither scripts nor such
  readers do not touch these locks. `FT.DROPINDEX … DD` and `DEBUG
  POPULATE` run alone when scripts run beside other commands. `DBSIZE`, `RANDOMKEY`, the flushes,
  `SWAPDB`, transactions and scripts that run alone take the gate alone as
  before (`DBSIZE` and `RANDOMKEY` are quick, and the gate alone also makes
  them come after the whole of what is in flight, such as active expiry
  removing a large key, its `expired_keys` and `LATENCY` event included,
  which Redis's `unit/latency-monitor` asks for); a build without Lua is
  unchanged. Measured on 1,000,000 keys with a `KEYS *` loop, 16
  connections sending `GET` and 4 a tagged `EVALSHA`, `--threads 4`
  (Azure D8s_v5, server on 4 vCPUs, clients on the other 4), 15 s:

  | | `GET`s served | `GET` connections stalled over 50 ms | `GET`s over 50 ms | scripts over 50 ms |
  |---|---|---|---|---|
  | before, io_uring | 45,900 | 16 of 16 | 290 | 73 |
  | after, io_uring | 142,200 | 5 of 16 | 74 | 74 |
  | `lua-parallel-scripts no`, io_uring | 136,500 | 11 of 16 | 198 | 74 |
  | before, Tokio | 47,100 | 16 of 16 | 305 | 76 |
  | after, Tokio | 142,200 | 2 of 16 | 2 | 72 |

  The connections that still stall are those served by the thread running
  the `KEYS` (io_uring), as with the setting off; the scripts wait for each
  `KEYS`, which a script cannot run beside. A `SCAN` loop (`COUNT 1000`)
  stalled nothing over 20 ms before or after.

- **A write costs a master that keeps its replication backlog, or has a
  replica, a third less (#894).** Each write used to reach the replication
  thread as a message of its own, in an allocation of its own, after its
  arguments had been copied once more. Writes are now appended to a run of
  writes that the thread takes whole, encoded (once, from the client's own
  arguments for the common commands) outside the lock that keeps them in
  order. Instructions per pipelined `SET` of 100 bytes (callgrind, fat LTO,
  io_uring / tokio): with the backlog kept 7,020 → 4,597 / 7,065 → 4,566;
  with a replica attached 8,222 → 4,914 / 8,482 → 4,940; with no backlog
  unchanged (2,129 in `execute_command`, 2,130 before); with the AOF alone within 1.2 %, in
  glibc's `malloc`, not in the write path. On an Azure D8s_v5 (Xeon 8370C), SETs a
  second, server started from its own snapshot (backlog kept), `--threads
  2` on two cores, `redis-benchmark -c 100 --threads 4`: 263k → 275k at
  pipeline 1, 1.07M → 1.34M at 16, 1.23M → 1.70M at 100 (Redis 8.10.2:
  148k, 790k, 1.04M); with a replica attached 201k → 253k, 695k → 851k,
  765k → 911k (Redis 144k, 784k, 1.02M); a server with no backlog the same
  as before (2.71M at 100). With more workers the gain holds: `--threads 4`
  1.70M → 2.42M and `--threads 6` 2.05M → 2.60M at pipeline 100. The
  rate-limiter case of #894 (server on two CPUs, restarted from its
  snapshot, `worker-cpu-affinity auto`): 31.6-31.9k checks a second at a
  p99 of 0.07-0.12 ms at every background rate from 0 to 300,000 commands a
  second (Redis: 31.7-32.0k at 0.06-0.11 ms up to 150,000, 28.4k at 0.74 ms
  at 200,000, 24.3k at 0.91 ms at 300,000).
- **A cluster reshard takes as long as before `nodes.conf` saves were made
  durable, and they stay durable.** `redis-cli --cluster reshard` of 1,000
  slots (suite `13-cluster-reshard` of `benchmarks/1.3.0/regressions`, 3
  masters, 3,000,000 keys) took 38.3-40.2 s with every save synced and its
  directory synced, and takes 27.2-27.8 s (27.4-28.6 s before saves were
  synced), Azure `Standard_D4s_v5`, Xeon 8370C, three runs each on one VM. A
  save on Linux now writes over the file an earlier save put out of place
  (`nodes.conf.spare-<n>`, kept once the directory is synced, when it is no
  longer nodes.conf on disk either), synced as it is written, and exchanges
  it with nodes.conf (`renameat2` with `RENAME_EXCHANGE`, as atomic as a
  rename) before the directory is synced: a new temporary file cost a
  commit of the filesystem's journal of its own. nodes.conf is still
  replaced whole, never written in place. `CLUSTER SETSLOT ... IMPORTING`,
  `MIGRATING` and `STABLE`, which change nothing nodes.conf holds, are
  answered without waiting for a save; `SETSLOT ... NODE` and the other
  commands that change an owner or a node are answered once their save is
  synced, as before. The fingerprint that tells whether the topology changed
  hashes runs of slots, not all 16,384. A `SETSLOT ... NODE` takes 4.9 ms
  on that disk, where it took 9.7-11.1 ms (5.2-6.0 ms before saves were
  synced).
- **`DEBUG` is refused by default, as in Redis 7 and later (#949).**
  `enable-debug-command` was accepted and ignored, so `DEBUG` ran for any
  user whose ACL allowed it, whatever the setting said. It now takes Redis's
  three values: `no`, the default, refuses `DEBUG` to every client with
  Redis's error (`ERR DEBUG command not allowed. ...`); `yes` allows it;
  `local` allows it only to clients on loopback. It is set at startup, with
  `--enable-debug-command` or in the config file; `CONFIG GET` reports it
  and `CONFIG SET` refuses it, as Redis does. The ACL is checked first;
  inside `MULTI` the refusal discards the transaction, as in Redis (scripts
  could not run `DEBUG` already). Start the server with
  `--enable-debug-command yes` for tools and tests that use `DEBUG SLEEP`,
  `DEBUG POPULATE`, `DEBUG DIGEST-VALUE` and the rest.
  `enable-protected-configs` and `enable-module-command` are still accepted
  and change nothing.

- **`FT.AGGREGATE ... GROUPBY` over many documents is 3.8x faster, and a
  search index of many small documents takes 30 % less memory (part of
  #761).** On #761's 2,000,000 hashes (`name TEXT email TAG
  communityNumber NUMERIC age NUMERIC`), `GROUPBY 1 @communityNumber REDUCE
  COUNT 0` took 3,453 ms and now takes 916 (Redis 8.10.3: 1,907); with
  `REDUCE AVG 1 @age` and `SORTBY` 3,885 and 1,017 (Redis 2,428); over
  `@age:[20 40]` 1,308 and 351 (Redis 759). The server's peak RSS over the
  load and the queries fell from 3,722 MiB to 1,534 (Redis 2,158), its RSS
  once loaded from 2,171 MiB to 1,476 (Redis 1,509) and `used_memory` from
  1,755 MiB to 1,224 (Redis 1,454). Azure `Standard_D4s_v5`, server on 3
  CPUs, the client on the fourth, rustc 1.100.0, medians of 3 runs;
  suite `33-ft-aggregate-groupby` of `benchmarks/1.3.0/regressions` gates
  it. What changed: a query whose steps
  begin with a `GROUPBY` whose reducers keep a running value (`COUNT`,
  `SUM`, `AVG`, `MIN`, `MAX`, `COUNT_DISTINCT`, `COUNT_DISTINCTISH`) puts
  each hash into its group as it reads it, where it made a row of every
  document first (a map of all its fields, each name and value a string of
  its own, some 1.5 GB here) and grouped the rows. The groups, their order
  and their values are the same. JSON indexes, `ADDSCORES`, a KNN clause,
  a step before the `GROUPBY` other than `LOAD`, other reducers and a query
  across a cluster still group rows. In the index, a TEXT term or a TAG
  value that one document holds keeps that document in place rather than
  in a list of its own, a term found in one field keeps that field's
  documents in place, and the tables that find a tag's or a key's number
  hold the number alone, where they held a copy of the text too: FT.INFO's
  `text_postings_bytes` fell from 352 MB to 0.3 MB here, `postings_tag_bytes`
  from 296 to 208, `postings_ids_bytes` from 198 to 128 (`text_terms_bytes`
  rose from 132 to 165: a term is larger, holding its documents).

- **A short script call costs the server less, level with Redis for Tyk's
  rate limiter and centrifuge's history scripts (#901).** One call of Tyk's
  sliding-log limiter (four sorted-set commands) cost 16.1 µs of server CPU
  on one worker against Redis 8.10.2's 13.8; it now costs 13.4, and
  centrifuge's history scripts 10.1 and 12.4 µs against 11.1 and 13.0
  (1.2.2: 15.6, 14.2, 14.9). With two workers the server runs Tyk's script
  92.3k times a second (master 60.7k, Redis 72.6k), `return 1` 187k (160k,
  161k), and a BullMQ worker's `moveToFinished` costs 37.3 µs of server CPU
  a job (47.9, Redis 42.0); Azure `Standard_D8s_v5`, server on 2 CPUs, rustc
  1.100.0, the numbers in docs/PERFORMANCE.md. Instructions per call fell
  30 % for Tyk's script and for `return 1`. What changed: a script's reply is
  written as RESP from Lua's stack into one buffer instead of value by value
  through mlua, and a short array is told from `{ok=...}`, `{err=...}` and
  the RESP3 shapes by walking it; `redis` and the other library globals are
  found by a table lookup instead of a Lua call; `EVAL`, `EVALSHA` and
  `FCALL` go straight to the script handler; a command a script calls is
  classified as a write once instead of five times, and its replication feed
  is built only when an AOF, a replica, the backlog or a tap reads it;
  `KEYS` and `ARGV` of at most 4 KB and at most 64 arguments in all stay
  until the next script's are built;
  one argument list per call; ahash for the script cache; and the
  connection's environment is shared, not copied, when a script goes to the
  script-runner thread. Replies, errors and what is replicated are unchanged
  (a differential fuzz of 21,000 scripts against the tree before, RESP2 and
  RESP3). `return 1` and a lock's compare-and-delete still cost 18 % and
  11 % more than in Redis on one worker, around the call rather than in it.

- **An HNSW index is built 4x faster from one client (#760).** A vector
  written to an HNSW index is put in its graph's backlog and linked by
  helper threads (`search-index-threads`, startup only: a number, or
  `auto`, the default: none under a CPU quota such as a container's `--cpus`
  or a Kubernetes CPU limit, none below 8 CPUs, otherwise (CPUs - 2) / 2;
  `SCHED_IDLE` on Linux; under a CPU limit builds run at 1.2's speed unless
  the setting is given a number),
  where up to 1.2 the writing connection's thread linked it inside the
  write: one client loading documents built the graph on one CPU. A search
  measures every vector of the backlog exactly beside the graph's, so a
  document is found from the moment its `HSET` is answered, as before; the
  backlog holds at most 1,024 vectors and 128 Ki floats, and a writer that
  finds it full links its vector itself. `FT.CREATE` over existing
  documents, a restart and a replica's full sync hand their vectors over the
  same way. `FT.INFO` shows `hnsw_backlog` and `hnsw_backlog_bytes`; the
  snapshot format is unchanged (a vector still waiting at a save is put in
  the graph at load, as 1.2.2 also does). An Azure D8s_v5, one client,
  `M 16 EF_CONSTRUCTION 200`, medians of 3, 1.2.2 / 1.3.0 / Redis 8.10.2:
  50,000 384-d documents 1,615 / 6,495 / 7,783 a second; 200,000 64-d
  2,556 / 9,970 / 16,081; `FT.CREATE` over 50,000 written 1,666 / 2,746 /
  7,442; peak RSS 215 / 218 / 248 MiB. Recall at a given `EF_RUNTIME` is
  unchanged, fresh and after rounds of overwrites and deletes. GET/SET from
  other clients during such a load: 144k a second at a p99 of 1.08 ms
  (before: 137k, 0.39 ms, p99.9 25 against 11.6 ms). The build rates
  above were taken with four helpers on the 8 vCPUs and the GET/SET ones
  with three on 6 (`auto` now starts three on 8 CPUs, none on 6). On a server of fewer
  than 8 CPUs builds run at 1.2's speed by default, and
  `search-index-threads 1` (or more) trades serving latency for build
  speed: with every CPU of a 4-vCPU server busy, one helper gives a GET/SET
  p99 of 2.1 ms against 1.6 ms with none and builds 3,190 documents a
  second against 1,540, and the `HSET` p99 of writers not on the bulk
  loader's worker goes from 2.3-2.7 to 4.5-4.7 ms (a writer on that worker
  waits behind its pipelines either way); two give 2.6 ms and 3,620. A
  search takes
  the backlog's vectors before it walks the graph and does not hold the
  backlog meanwhile, so a long filtered search keeps no write waiting.
  Writes over a waiting key queue no more work for the helpers, and a
  dropped or compacted graph is freed at once. Unfiltered KNN was
  never slower than Redis at the same recall: a KNN looks at at least 50
  candidates, so the default `EF_RUNTIME 10` gives recall 0.38 at 2,844 q/s
  where Redis gives 0.11 at 4,276 and 0.42 at 2,006 (`EF_RUNTIME 80`); see
  docs/PERFORMANCE.md.

- **A NUMERIC range that takes in many documents is read off the values by
  document id (#760).** `@field:[lo hi]` is read off the field's sorted
  list entry by entry while it is narrow; once it may take in more than a
  quarter of the documents, every document's value is compared in id order
  instead, four at a time with AVX2, 64 documents to a word of the result.
  A filtered KNN reads its filter for every query, and `@score:[50 100]`
  over 200,000 documents set 100,000 bits one at a time, a quarter of the
  query's time over 64-d vectors. One client, KNN 10 over 200,000 64-d
  documents with that filter (an Azure D8s_v5, medians of 2): 1,917 →
  2,215 queries a second at the default `EF_RUNTIME`, 1,390 → 1,517 at 100
  (Redis 8.10.3: 2,015 and 1,304, at recall 0.25 and 0.58 against
  KiviDB's 0.62 and 0.78); over 50,000 384-d documents 1,896 → 1,965. The
  documents a range matches are the same either way: a test reads every
  range both ways. Regression suite `41-ft-hnsw-vs-redis` gates #760's
  cases against Redis in the same session.

- **An AND of TAG and NUMERIC clauses in `FT.SEARCH` starts from its
  smallest clause (#1162).** Each clause says how many documents it may take
  in; the smallest one's set is read, and the documents left are tried one at
  a time against each larger clause (their tags, their value) instead of
  reading that clause's whole set. The AND stops at the first empty clause.
  A set of up to 4,096 documents is kept as a list of ids rather than a
  bitmap of the whole index, and `FT.SEARCH` without `WITHSCORES` does not
  score the documents it returns. Gorse's queries (`@collection:{ X }
  @is_hidden:[0 0] @subset:{ Y }`, `SORTBY score DESC`) over 4,000,000
  documents, server time a call on an Azure D8s_v5: 3,067 → 689 µs (Redis
  8.10.2 with its query engine: 678); a subset no document holds 1,552 → 5 µs
  (Redis: 31); two tags no document holds together 1,675 → 10 µs (Redis:
  33). The documents, their order and the counts are the same: a test runs
  random AND chains both ways in dialects 1 to 3 while documents change.
  Suite `64-ft-and-small-large` of benchmarks/1.3.0/regressions gates them
  against 1.2.2 and Redis in the same session; see docs/PERFORMANCE.md.

- **`search-index-threads auto` links on more helpers while the server only
  loads (#760).** On 8 CPUs or more with no CPU quota, `auto` starts one
  helper fewer than the CPUs (seven on 8). While the server serves clients,
  (CPUs - 2) / 2 of them link, three on 8, as before. While it does nothing
  but take the writes that fill the backlogs (a bulk load, `FT.CREATE` over
  existing keys, a replica's full sync), all of them link.
  - Nothing is added to the workers' loop. Every 50 ms the helper that has
    just finished a job reads counters the server keeps anyway: commands
    served, the process's CPU time, and the helpers' and the writes' time
    spent linking. The vector code counts the commands that wrote vectors,
    once each, and times one in 64 of them.
  - The server counts as serving at 500 commands a second besides those
    that wrote vectors, or at a CPU's worth of time besides the links and
    those commands' own time, so several loading connections are not taken
    for clients. The helpers drop back at the first look that finds
    clients, and take the others in again after 200 ms without any.
  - A replica follows the same rule.
  - A number still starts exactly that many, all of which link.
  - `CONFIG SET` still refuses the setting.
  - `FT.INFO` shows `hnsw_index_threads` and `hnsw_index_threads_active`.

  An Azure D8s_v5, one client loading in `HSET` pipelines of 1,000,
  regression suite 41 in one session against Redis 8.10.2:
  - 50,000 384-d documents: 7,479 a second against Redis's 7,699, which is
    1.03x Redis's time (it was 6,565 against 8,152, or 1.24x).
  - 200,000 64-d documents: 12,216 against 16,416, which is 1.34x (it was
    9,638 against 16,096, or 1.67x). At 64-d each insert costs more once
    helpers share a core's two hyperthreads: 118 CPU seconds with seven
    against 77 with three.

  Recall is unchanged. Peak RSS moves by at most 5 MiB.

  Clients served during a 200,000 × 64-d load see the three helpers, as
  before; medians, with three helpers (`search-index-threads 3`) → `auto`:
  - One KNN client beside 500 `HSET`s a second (6 runs): KNN p50 0.39 →
    0.38 ms, p99 1.00 → 1.10 ms, within that client's run-to-run spread.
  - memtier GET/SET at about 14,000 a second from 40 connections (3 runs):
    p50 0.055 ms either way, p99 12.9 ms either way. The p99 comes from the
    connections that share the loading client's worker and wait behind its
    pipelines.
  - Clients that send fewer than 500 commands a second do not count as
    serving, so they see all the helpers. memtier at 200 GET/SET a second:
    p50 0.26 → 0.57 ms, p99 11.0 → 8.5 ms, build 21.0 → 17.0 s.
  - Loads over 4 or 8 connections link on all seven helpers too.

- **An HNSW insert costs as much CPU as Redis's (#760).** One client loading
  200,000 64-d documents in `HSET` pipelines of 1,000 on an Azure D8s_v5
  (three interleaved runs against Redis 8.10.2 on the same machine) took
  12.8-12.9 s, 0.97-0.98x Redis's time (before: 17.1-17.6 s, 1.29-1.32x),
  with 92 CPU seconds against Redis's 90-92 (before: 123-125). 50,000 384-d
  documents took 6.2 s, 0.89x Redis's time (before: 7.1-7.3 s, 1.02-1.05x).
  Recall and KNN rates are unchanged: the graph is the same.
  - **Huge pages.** Up to 464 dimensions (at `M` 16), a graph's blocks of
    1,024 slots are cut from chunks of whole 2 MiB pages, mapped with huge
    pages off. Once the blocks over one of those pages are all in use, a
    thread of its own makes it a huge page (`MADV_COLLAPSE`, Linux 6.1 and
    later), so that the neighbours an insert measures cost no page walks;
    no command waits for it (each took 0.5-2 ms, at most 4.8 ms, also on a
    VM whose free memory was fragmented). Nothing is made a huge page before
    it is used: with transparent huge pages set to `always`, `madvise` or
    `never`, indexes of 1,500 to 5,000 vectors of 64 and 384 dimensions
    take the same `used_memory` as before and at most the same RSS. Where
    they are set to `never`, none are made. A chunk is one mapping (two
    while part of it is huge pages); past 16,384 chunks in the process, new
    blocks are allocated on their own.
  - **The distance kernel is looked up once** per search, neighbour
    selection and pruning, not on every distance; the search reads a
    neighbour's live flag only if it would keep the neighbour; its heaps
    compare distances as integers; and an insert takes the entry point's
    lock for writing only to change it.
  - **The counters written on every link are each on a cache line of their
    own,** apart from what the searches read.

- **Writes on a master with a replication backlog and no replica no
  longer wake the replication thread one by one (#894).** A master that
  starts with data (its own snapshot, or any dataset) keeps the backlog for
  `repl-backlog-ttl` (an hour) so that a replica can be continued, and so
  does one whose replicas have gone. Every write was handed to the
  replication thread and woke it; on a server held to a few CPUs that
  thread took them from the connections. In #894 an envoy rate limiter
  (`INCRBY` + `EXPIRE` on two keys a check, 65 connections) beside other
  replicas' pipelined load ran 8 % slower than on Redis with 1.7x its p99.
  With no replica attached, the thread now takes what has come in, sleeps a
  millisecond and looks again, and waits to be woken only once it finds
  nothing; once a replica attaches, every write is handed on at once, as
  before. Azure D8s_v5, the server on two vCPUs of separate cores
  (`--threads 2`, io_uring), the checks and the background load on
  CPUs of their own, the server started from a snapshot of 100,000 keys,
  checks a second and p99 (medians of three; the 1.2.2 release binary,
  master and this change all built with rustc 1.100.0), Redis 8.10.2
  beside it:

  | background (cmds/s) | 1.2.2 | before | after | Redis |
  |---|---|---|---|---|
  | 0 | 31.5k, 0.17 ms | 31.4k, 0.22 ms | 31.5k, 0.14 ms | 31.7k, 0.11 ms |
  | 100,000 | 30.3k, 0.74 ms | 29.9k, 0.85 ms | 31.9k, 0.10 ms | 32.0k, 0.06 ms |
  | 150,000 | 26.6k, 3.7 ms | 25.1k, 4.0 ms | 31.8k, 0.13 ms | 32.1k, 0.05 ms |
  | 200,000 | 23.1k, 4.2 ms | 25.1k, 4.2 ms | 31.4k, 0.59 ms | 31.9k, 0.10 ms |
  | 300,000 | 25.1k, 3.9 ms | 22.8k, 5.1 ms | 31.2k, 0.23 ms | 22.5k, 1.2 ms |

  On the tokio loop, whose workers take each other's connections when one
  is held up, the same case after the change: 31.7-32.0k checks a second
  at a p99 of 0.06-0.11 ms at every rate. Pipelined `SET` on such a
  server (`redis-benchmark -c 50`) went from 0.94M to 1.16M a second at
  pipeline 16 and from 1.30M to 1.50M at 100; `GET` is unchanged.
  At 200,000 the two io_uring workers are still at times put on one CPU by
  the scheduler, and connections wait out the other's time slice (0.17,
  0.59 and 1.0 ms in three runs); the opt-in `worker-cpu-affinity auto`
  (#927) binds each to a CPU of its own. A server with no backlog (one started empty, as
  benchmarks start it) does none of this: 31.6-31.9k checks a second at a
  p99 of 0.06-0.10 ms at every rate. `WAIT` with no replica attached no
  longer waits for the replication thread (it has nothing to count): 62 us
  a call, 1.99 ms before this, 83 us on master; an idle server with the
  backlog kept uses 0.13 % of a CPU, as before. Suite
  `27-ratelimit-restarted` measures it.

- **Pub/sub fan-out delivers 18-29 % more messages a second, ahead of
  Redis (#851).** socket.io's Redis adapter publishes every broadcast with
  `PUBLISH socket.io#/#<room>#` to servers that each `PSUBSCRIBE
  socket.io#/#*`, a shape in which 1.2.2 was about 10 % slower than Redis
  8.10. Each subscriber framed every message again as it wrote it, and its
  writer allocated its batch and its output buffer afresh for every batch,
  growing them by reallocation; on glibc those reallocations took the
  allocator lock the publishing thread was allocating under, so the
  server's threads mostly waited on each other. A message is now framed
  once for each channel or pattern it goes through, and that frame is
  shared by all of their subscribers (a RESP3 subscriber's push differs
  only in its first byte), with a payload of 4 KB or more copied once,
  before the subscription table is locked, and shared by the frames;
  a subscriber keeps its buffers (at most 4 KB of frames and 32 messages)
  from one batch to the next while messages keep coming, counts them in its
  `tot-mem`, and gives them back once it has been idle for a second; and
  its writer lets the thread's other connections run once before it
  writes, so that what they publish meanwhile goes out in the same write,
  as Redis writes to a subscriber once a turn of its event loop. One Azure
  D4s_v5, the server on 2 vCPUs and the clients on the other 2, 16
  subscribers, 200-byte messages, medians of three, master before / after
  / Redis 8.10.2:
  - the issue's memtier run (48 publisher connections): 102,512 / 124,186
    / 108,666 publishes a second, 1.43M / 1.85M / 1.53M messages
    delivered;
  - 48 connections publishing as fast as they are answered, `PSUBSCRIBE`:
    1.47M / 1.79M / 1.28M delivered a second; plain `SUBSCRIBE` of one
    channel: 1.54M / 1.82M / 1.34M;
  - at a fixed 70,000 publishes a second (1.12M deliveries), p99 from
    publish to receipt 0.88 / 0.69 / 0.81 ms (`PSUBSCRIBE`), 0.79 / 0.70 /
    0.83 ms (`SUBSCRIBE`);
  - on the Tokio loop (no Redis column): the memtier run 1.10M / 2.01M
    delivered a second, 48 `PSUBSCRIBE` publishers 1.04M / 1.83M.

  1.2.2 in an earlier run of the same harness delivered 1.29M (memtier),
  1.26M (`PSUBSCRIBE`) and 1.34M (`SUBSCRIBE`) a second there.
  `benchmarks/1.3.0/regressions/suites/23-pubsub-pattern-fanout.py`
  re-measures it on a shared, unpinned VM with `--threads 2`: there the
  pattern row is ahead of 1.2.2 and Redis (1.47M against 1.31M and 1.37M a
  second) and the plain-channel row level with both (1.47M against 1.51M
  and 1.43M). What a subscriber is sent, in what order, and what counts
  against `client-output-buffer-limit pubsub` are unchanged.

- **`SSCAN`, `ZSCAN` and `HSCAN` of a large collection are faster, and a
  call no longer copies the collection (#624, #770 in part).** A page was
  found by collecting every element past the cursor into a vector as large
  as the collection; it now keeps only about twice `COUNT` elements, and
  the members of a set or sorted set are asked for from memory ahead of
  being read. A full `MATCH` iteration with `COUNT 1000` of a 200,000-member
  collection (one Azure D4s_v5, median of three rounds against 1.2.2's
  release binary): `SSCAN` 1,083 ms (1.2.2: 1,427), `ZSCAN` 643 ms (1,121),
  `HSCAN` 428 ms (480). Each call still reads the whole collection, so a
  full iteration still costs more the larger the collection (#770).

- **`SCAN` with a large `COUNT` takes 30-40 % less time, and holds up the
  connections beside it that much less (#884).** Argo CD sends `SCAN 0 MATCH
  revoked-token|* COUNT 10000` from every API server, over a keyspace
  where no key matches. Each page of a shard took two passes over the
  shard's table: the first counted the keys at each of the 4,096 positions
  a scan goes through, a count cleared and summed again for every page
  that cost more than the walk itself for shards of a few thousand keys.
  The second read the entries of the page one after the other, each a
  cache miss, with the shard locked for reading throughout. A page is now
  one pass over the table. A page that may take the rest of the shard
  asks for each entry's header and key as the walk finds it and reads
  them 16 at a time. A smaller page first gathers the slots of the
  positions that should hold `COUNT` keys and a margin (a key's position
  is a fragment of its hash, so keys spread evenly over them), without a
  branch on the position, then counts them and ends where `COUNT` is
  reached; when more keys are there than the shard's length says (each
  page deleted as soon as it is returned) it drops what is past `COUNT` as
  it goes, and when fewer (the keys before the cursor deleted) it reaches
  on to the end of the shard, a second pass. So a page holds what it held
  before: `COUNT` keys and those that share the last one's position, or
  the rest of the shard, and never comes back empty while keys are left
  in it. A key that does not match is still neither copied nor told its
  type or time to live, and values are never read: 50 KB values cost a
  scan nothing more than 32-byte ones. What `SCAN` promises is unchanged:
  a key there for the whole scan is returned, through growth and
  shrinking of the tables, with `TYPE`, `MATCH` and keys past their time as
  before. On an Azure D4s_v5, `--threads 4`, Valkey 8.1 with
  `--io-threads 4` and Redis 8.10.2 on the same VM:

  | | before | now | Valkey 8.1 | Redis 8.10.2 |
  |---|---|---|---|---|
  | 40,000 keys of 50 KB: instructions a key looked at | 141 | 97 | | |
  | server time a call (`INFO commandstats`) | 205 us | 125 us | 191 us | 649 us |
  | calls a second, 4 connections | 12.5k | 18.2k | 4.8k | 1.5k |
  | calls a second, 48 connections | 14.9k | 23.2k | 3.0k | 1.6k |
  | p99 of a `GET` stream on 16 other connections while 4 scan | 1.12 ms | 0.86 ms | 3.36 ms | 4.29 ms |
  | 1,000,000 keys of 32 bytes: instructions a key looked at | 223 | 212 | | |
  | server time a call | 505 us | 341 us | 356 us | 843 us |
  | calls a second, 4 connections | 6.0k | 8.4k | 2.7k | 1.2k |
  | p99 of the `GET` stream while 4 scan | 1.65 ms | 1.11 ms | 3.81 ms | 5.31 ms |
  | 1,000,000 keys deleted by `SCAN ... COUNT 1000` and `DEL` of each reply: largest reply | 2,321 | 2,290 | | |
  | the same: time to delete them all | 2.61 s | 2.29 s | | |

  (The `GET` stream is 16,000 a second, 0.14-0.19 ms at p99 with no scan;
  Valkey and Redis, which run commands on one thread, served 7,700-9,000
  and 4,600-4,900 a second of it while the scans ran. The largest replies
  of the `DEL` loop are `COUNT` and a shard's floor of a sixteenth of its
  keys, taken when a call starts in a shard it does not finish.) A
  connection served by the same thread as a running `SCAN` still waits for
  it, as with any command on the io_uring loop. With `lua-parallel-scripts yes`, a call
  of `SCAN` keeps the scripts running beside others out while it runs, and
  nothing else (#772, below): unlike Redis's, a call goes through the
  keyspace a shard at a time, and could otherwise find a script's keys
  halfway through what the script does. Regression suite
  `22-scan-large-count` measures it.

- **The startup banner says what limits the CPUs and how the worker count was chosen (#873).**
  `--threads 0` starts the CPUs minus 2, and all of them below 4, as 1.2.2
  does: 1 worker on
  1 CPU, 2 on 2, 3 on 3, 2 on 4, 4 on 6, 6 on 8, 14 on 16, 30 on 32. The CPUs
  counted are the ones the process may use: the CPUs online, cut down to the
  affinity mask (`taskset`, a cpuset, `docker --cpuset-cpus`) and the cgroup
  CPU quota (`docker --cpus`, a Kubernetes CPU limit, rounded down), at least
  one; `std`'s count is used where the cgroup v1 files are the limit. The
  startup banner says what limited the CPUs (`CPUs : 8 online, 4 available (a
  cgroup CPU quota of 4 CPUs)`) and how the worker count was chosen (`Worker
  threads : 2 (auto: the available CPUs minus 2, all of them below 4)`).
  The measurements behind the count: on a `c7gn.metal` confined to 32 cores,
  16 workers (half the CPUs) served pipelined `GET` at 13.16M operations a
  second against 21.45M with `--threads 32`, and pipelined `SET` at 10.91M
  against 18.34M; on a 32-vCPU `Standard_D32ps_v5`, 100 connections searching
  vectors got 0.71-0.80x of 1.2.2's queries a second (30 workers there) with
  16 workers (1.02-1.48x with `--threads 32`). On a `Standard_D8s_v5` with the server on 4, 6 and 8 vCPUs,
  across 14 workloads that saturate it, the CPUs minus 2 is 26.2% below the
  best count at worst and 4.8% on average (10 of the 14 within 3%), half the
  CPUs 6.3% and 1.3%, one per CPU 37.9% and 8.2%. A server that shares a small
  machine with its load at moderate load does better with `--threads` set to
  half its CPUs, as [CONFIGURATION.md](docs/CONFIGURATION.md#worker-threads)
  says. The CPUs left over are what the load generator, the application and
  the server's own other threads (the AOF writer, the replication hub, a
  background save) run on. `--threads N` starts exactly `N`;
  `worker-cpu-affinity auto` binds the workers only when they are as many as
  the CPUs, so with the default count it binds only on 1, 2 or 3 CPUs; on more
  it takes `--threads` set to the CPUs. The number of keyspace shards and the
  vector index helper threads (`search-index-threads auto`) follow the CPUs,
  not the workers, and do not change.
  [PERFORMANCE.md](docs/PERFORMANCE.md#worker-threads) has the measurements.

- **Every command costs a little less (#867).** The parts of the command
  path that a plain command on a standalone master never runs (cluster
  routing, replica, ACL and memory-limit refusals, the write pause checks,
  keyspace-event watches, `MONITOR`) are now out of line, so the code every
  command runs is smaller. Measured in instructions per command, pipelined:
  `GET` about 40 fewer and `SET` about 80 fewer (1-2% of the whole server's
  work for one), and about 100 fewer for each with Lua built in (3%); a
  `MULTI`/`EXEC` of two `SET`s about 90 fewer (160 with Lua). Nothing a
  command does or answers has changed.

- **With Lua built in, a command whose keys have no hash tag costs less
  (#889).** With `lua-parallel-scripts` on (the default in a build with
  Lua), every command from a client looks for the hash tags of its keys,
  to take their locks; most keys have none. The look now checks the keys
  for a `{` in place, eight bytes at a time, without building the general
  list of where a command's keys are (and, for a command of one argument,
  without asking which command it is). Measured in instructions per
  command, pipelined, `execute_command` and all it calls: `GET` about 150
  fewer (8%), `SET` about 86 fewer (3%), a 10-key `MGET` about 310 fewer
  (3%). A `GET` or `SET` of a key with a tag costs about 20 and 30 more
  (1%): it looks for the `{` before the tag is read. Scripts,
  transactions and the build without Lua are unchanged. Which locks a
  command takes is the same as before. `scripts/perf/measure.sh` has
  these workloads as `WORKLOADS=tags`.

  The look then took less again. It asks the arity table, which every
  command is looked up in anyway, how the command's keys are found, where
  it asked a second table; it checks a key for a `{` with two or four
  words looked at together; and a command of one tagged key takes its lock
  without walking a list of positions. Instructions per command, the same
  measure, on both I/O loops: `GET` 15 fewer, `SET` 57 fewer, a 10-key
  `MGET` about 140 fewer, a `GET` or `SET` of a key with a tag about 90 and
  98 fewer (5 % and 4 %); a tagged `EVALSHA` 0 to 27 fewer, `MULTI` with
  two `SET`s and `EXEC` 8 more. The build without Lua is unchanged.

- **JSON documents take an eighth to a sixteenth of the memory (#1001).** A
  document is a tree of 32-byte nodes, where it was 72 bytes a node: an
  object's member table is boxed instead of setting the size of every
  number and string. An array of 8 or more numbers that are all integers
  fitting an `i64`, or all floats, is one buffer of them, 8 bytes an
  element, and 4 for floats that are exactly `float32` values, as an
  embedding written as doubles is. 5,000 documents holding a 1,536-float
  embedding and five short fields (langgraph-redis's and spring-ai's
  shape), on an Azure `Standard_D4s_v5`: 6,993 bytes of `used_memory` a
  document with no index (1.2.2: 111,651; Redis 8.10.2: 19,779), 13,539 with
  a FLAT vector index `ON JSON` (118,385; 27,651) and 13,954 with an HNSW one
  (118,798; 27,967).
  - Replies are what they were, byte for byte: a packed array holds one
    kind of number, so integers stay integers and floats floats (`1.0`,
    `-0.0`), and a `float32` is widened to the very double it came from
    before it is printed. The text a document is saved, dumped, rewritten
    or synced as is the same too, so 1.2.2 reads what this release writes
    and the other way round.
  - An array is packed where it is set whole (`JSON.SET`, `JSON.MSET`,
    `JSON.MERGE`, a value given to `JSON.ARRAPPEND` or `JSON.ARRINSERT`,
    a snapshot or AOF load). An edit that keeps it numbers of its kind is
    made in the buffer: `JSON.SET`, `JSON.NUMINCRBY` or `JSON.NUMMULTBY`
    of an element, `JSON.ARRAPPEND`, `JSON.ARRINSERT`, `JSON.ARRPOP`,
    `JSON.ARRTRIM`, `JSON.DEL` of elements (a float that is not a
    `float32` value widens the buffer to doubles). Any other edit makes
    it an array of nodes, until the whole array is set again.
  - Commands cost fewer instructions: `JSON.SET` of the embedding
    document 18 % fewer, `JSON.GET` 13 %, `JSON.SET` into a FLAT index
    17 %; of a small document of seven members, `JSON.SET` 28 % and
    `JSON.GET` 54 %. `JSON.SET` keeps the value it parsed instead of a
    copy of it, and `JSON.GET` of a whole document prints it where it is.
    An `ON JSON` index reads a packed vector straight from its buffer.
  - `MEMORY USAGE` of a JSON key counts the tree it holds (6,992 bytes
    for the document above, where 1.2.2 reported 30,627, the length of
    its text), and `JSON.DEBUG MEMORY` reports the new sizes. The
    analysis of where the bytes went, and suite 45, are IIITManjeet's.

- **Small hashes and sets whose elements are too long to stay packed take
  less memory (#782).** A table that fits one group takes that group's
  64 bytes from a slab class, without the 56 bytes previously reserved to
  align it. A six-field hash with a JSON-encoded 1,800-byte payload and
  five small values takes 2,176 bytes, down from 2,232, including its shared
  allocation but not its key or keyspace table. Arrays above 8 KiB keep the padded
  allocation that lets the system allocator use `calloc`. The
  `small-table` case of regression suite `19-hash-memory` gates
  `used_memory` and RSS a key for this shape.

- **Small hashes take less than half the memory.** A hash of up to 512
  fields, no field or value longer than 64 bytes, is kept in one block, each
  field next to its value, where it was a table with two allocations for
  every field: 14-byte fields with 32-byte values take 71.8 bytes a field at
  10 fields (162.8 before; Redis 8.10.2 57.8) and 55.8 at 100 (129.2; Redis
  51.7). Larger hashes are tables as before, at the same size.
  - A field is found by scanning one byte a field (a fingerprint of it),
    sixteen at a time (sixty-four a step past 16 fields), and compared in
    full only where that byte matches; a random field is a random index.
  - A hash moves to a table when a write would pass 512 fields or set a
    field or a value longer than 64 bytes (or the block's 65,535 bytes), as
    Redis moves a listpack to a hash table; never back. Clients see the same
    fields, in the same order: the order they were first set in.
  - `OBJECT ENCODING` reports the form a hash is kept in: `listpack`,
    `listpackex` (a block with field TTLs) or `hashtable`, and `HSCAN`
    returns a block whole, in order, with cursor 0, whatever `COUNT` says,
    as Redis returns a listpack. A hash that became a table while small
    used to be reported as `listpack`.
  - `hash-max-listpack-entries` (default 512) and `hash-max-listpack-value`
    (64), and their `hash-max-ziplist-*` names, now take effect, from the
    configuration file or `CONFIG SET`; `0` entries turns blocks off. They
    go no higher than 512 and 64, and `CONFIG GET` reports the value kept.
    A lowered limit applies to a hash at its next write that sets a field
    (`HSET` and the like); `HDEL` and field expiry never move a hash, as in
    Redis.
  - Commands cost no more than on a table for a hash of 8 fields
    (`HGET`, `HEXISTS`, `HMGET` within 0.3 % of 1.2's instructions) and fewer
    for writes: `HSET` of a value again 3 % fewer, `HDEL` 9 %, `HINCRBY`
    5.5 %; building a hash a field at a time costs 0.5 % fewer, though the
    field that takes a block past 8 fields (its room doubles) costs 5 %
    more. At 100 fields a lookup scans more: `HGET` 1 % more, a miss 2 %;
    `HDEL` costs 24 % fewer. `HGETALL`, `HKEYS` and `HVALS` write each
    length without the formatting machinery: `HGETALL` of 8 fields costs
    29 % fewer instructions, of 100 fields 42 % and of a 1,000-field table
    40 %. Tables are within 1 % of before.
  - Snapshots, the AOF, replication, `DUMP`/`RESTORE` and `MIGRATE` still
    write fields and values as text, so their formats do not change: 1.2.2
    reads what this release writes and the other way round. `MEMORY USAGE`,
    eviction and lazy freeing count a block as the one allocation it is.

- **Scripts whose keys carry several hash tags run beside other commands
  (#871).** With `lua-parallel-scripts yes`, a script ran beside others only
  when all its `KEYS` shared one hash tag; one whose keys carried two, as
  LiteLLM's rate limiter does for a key and its team in one `EVALSHA`, ran
  alone, and every other command on the server waited for it. A script
  now runs beside others when every one of its `KEYS` carries a tag, one or
  several: it takes the lock of each of its tags, in one fixed order (the
  one a client's command naming several tags uses), holds them for its
  whole run, and may touch only keys of those tags (the error names them:
  `outside the hash tags 'a', 'b' of its KEYS`). A script of several tags
  that touched a key outside all of them used to work and now fails: give
  the key a tag of the script, or declare a key without a tag so that the
  script runs alone. Scripts with no keys or an untagged key, functions,
  scripts inside `MULTI` and `lua-parallel-scripts no` are as before.
  On one 8-vCPU VM, the server on 4 cores, LiteLLM's `BATCH_RATE_LIMITER`
  called for a key and its team went from 55k to 134k calls a second at 500
  connections (Redis 8.10.2: 64k), p99 11.4 to 5.0 ms; LiteLLM's whole
  per-request mix of scripts, spend counters and cache from 89k to 226k
  commands a second, p99 19.8 to 3.8 ms (Redis: 104k, 9.5 ms). Scripts of
  one tag and commands that are not scripts are unchanged. Suite
  `36-litellm-ratelimit` of the 1.3.0 regression suite measures this
  again, and fails if the candidate runs fewer than 90 % of LiteLLM's
  scripts beside others. On a Standard_D8s_v5, server on 4 CPUs, 200
  connections: `BATCH_RATE_LIMITER` for a key and its team 167k calls a
  second (Redis 8.10.2: 67k; 1.2.2: 61k), the per-request mix 232k (Redis:
  93k; 1.2.2: 75k).

- **Small sets take a half to a twelfth of the memory (#297).** A set of
  up to 128 members of up to 64 bytes is kept in one block, the members end
  to end, where it was a hash table with an allocation for every member: 14-byte
  members take 34.6 bytes a member at 10 members (76.0 before; Redis 8.10.2
  25.8) and 20.4 at 100 (55.5; Redis 18.5). A set whose members are all the
  canonical decimal text of an `i64` (no `+`, no leading zero, no `-0`), up to
  512 of them, is a sorted array of 16-, 32- or 64-bit integers: 17.6 bytes a
  member at 10 (68.0; Redis 9.8) and 3.8 at 100 (47.5; Redis 2.8). Larger
  sets are tables as before, at the same size. Thanks @Parikalp-Bhardwaj for
  the arrays (#309).
  - A set moves from the array to the block when a member that is not such
    an integer comes, and from either to the table
    when the block would pass 128 members or a member is longer than 64
    bytes, as Redis moves an intset to a listpack and either to a hash
    table; never back. Clients see the same members as before: `01`, `+1`
    and `-0` stay strings.
  - `OBJECT ENCODING` reports the form a set is kept in, `intset`,
    `listpack` or `hashtable`, and `SSCAN` returns an array or a block whole,
    with cursor 0, whatever `COUNT` says, as Redis returns an intset or a
    listpack. Both matched Redis 8.10.2 through every change of form in our
    comparison, but one: with `set-max-intset-entries` under 128, an array
    that passes it becomes a block (`listpack`) where Redis makes a
    `hashtable`.
  - `set-max-intset-entries` (default 512), `set-max-listpack-entries`
    (128) and `set-max-listpack-value` (64) now take effect, from the
    configuration file or `CONFIG SET`; `0` for an `entries` limit turns
    its form off. The two
    `listpack` limits go no higher than 128 and 64, and `CONFIG GET` reports
    the value kept. A changed limit applies to a set at its next new member.
  - `SMEMBERS`, `SINTER`, `SUNION`, `SDIFF`, `SPOP` and `SRANDMEMBER` write
    members into the reply without copying them first: `SMEMBERS` of a
    100-member set costs about 40 % fewer instructions, `SINTER` of two
    64-integer sets 42 % fewer and of two 64-member string sets 27 % fewer.
    `SISMEMBER`, `SADD` and `SREM` on a set of 8 cost no more than on a
    table, and up to 2 % more on a block of 100.
  - Snapshots, the AOF, replication, `DUMP`/`RESTORE` and `MIGRATE` still
    write members as text, so their formats do not change: 1.2.2 reads what
    this release writes and the other way round. `MEMORY USAGE`, eviction
    and lazy freeing count a block or an array as the one allocation it is.

- **Large sets take about half the memory, no write moves every member at
  once to grow, and `SSCAN` reads only its page (#764, #770).** A set past
  the block's and the
  array's limits (`OBJECT ENCODING` `hashtable`) is a table of its own,
  where each member is one block of a slab pool kept for collections (16
  bytes for a 14-byte member), or no block at all for a member of up to seven bytes (any
  integer of up to seven digits), which lives in the table's slot. Measured
  on an Azure D4s_v5 (`used_memory` a member; before, then now; Redis
  8.10.2 last): 14-byte members 67.0 / 34.0 / 30.0 at 1,000 members, 54.3 /
  29.8 / 36.8 at 100,000, 55.8 / 29.7 / 37.9 at 3,000,000; integers 59.0 /
  18.0 / 21.9, 46.3 / 13.8 / 28.8 and 47.8 / 13.7 / 35.2. Just after the
  table doubles (3,211,265 members) it is 37.2 and 21.2 bytes, its most.
  Every set key, small ones included, is also 24 bytes smaller (its header
  went from 64 to 40 bytes).
  - The table grows and shrinks a few members a write; a resize that the
    writes leave part-way is finished in the background, a step at a time
    under the set's own lock, and the old array is freed off the command
    path. Filling one set to 3,000,000 members one `SADD` at a time, the
    slowest `SADD` took 1.5 to 1.9 ms over four runs (119 and 142 ms
    before, at a doubling; Redis 8.10.2: 5.1 ms; two of four earlier runs
    of this change had one pause of about 9 ms), the 99th percentile
    0.055 ms as before.
  - `SSCAN` of such a set reads the table's own groups for its page, with
    `COUNT` a hint as in Redis (a page can be shorter, or empty, before the
    cursor comes back 0), where it read the whole set on every call: a full
    scan of 1,000,000 members takes 8.0 s at `COUNT 10`, 2.2 s at 100 and
    1.4 s at 1,000 from one client (33 s at each before), and 1.8 / 0.41 /
    0.17 s of server CPU (32 / 32 / 31 s before; Redis 8.10.2: 1.8 / 0.37 /
    0.23 s). Thanks to @magic-peach for
    the page builder (#955). A scan begun before an upgrade still ends, but
    may miss or repeat members.
  - Members are no longer shared between sets: `COPY` of a 1,000,000-member
    set takes 169 ms (42 ms before; Redis 181 ms) and `SUNIONSTORE` of it
    with a small set 136 ms (107 ms; Redis 235 ms), each copy taking 33.5
    bytes a member (35.7 before, when the members were shared and only the
    table copied).
  - `SDIFFSTORE` starts its result with room for the first set's members
    less those of the other sets, so a large result skips the growths to
    its size, and with no `maxmemory` set, `SDIFFSTORE`, `SINTERSTORE` and
    `SUNIONSTORE` free the value they replace as `UNLINK` does: a large one
    in the background, as Redis does with `lazyfree-lazy-server-del yes`.
    With a limit set they free it before the reply, so that it is never
    counted beside the new value while other writes are checked against
    the limit. On an Azure D4s_v5 the
    difference of a 20,000,000-member set and a 4,096-member one, stored
    over the previous result, takes 4.8 s (1.2.2: 5.9 s; Redis 8.10.2:
    about 8.1 s), and of a 5,000,000-member one 0.96 s (1.2.2: 1.26 s).
  - Instructions per command on a large set (callgrind, the shipped build):
    `SISMEMBER` 1-2 % more, `SADD` 3 %, `SREM` and `SPOP` 3-5 %, `SMEMBERS`
    of 100,000 members 31 % more (each member is read out of its slot or
    entry); sets of 512 members or fewer, and every other command, as
    before.
  - `MEMORY USAGE` of a set is exact and immediate whatever `SAMPLES` says.
    `SMEMBERS`, `SSCAN`, `SINTER`, `SUNION`, `SDIFF`, `SPOP` and
    `SRANDMEMBER` give a large set's members in a different order than
    1.2.x did (no order, as in Redis). Snapshots, the AOF, replication,
    `DUMP`/`RESTORE` and `MIGRATE` are unchanged in both directions with
    1.2.2.

- **Large hashes take a third to half the memory, no write
  moves every field at once to grow, and `HSCAN` reads only its page (#764,
  #770).** A hash past the block's limits (`OBJECT ENCODING` `hashtable`) is
  the same table as a large set: each field and its value side by side in
  one block of the collections' slab pool (a value too long for the pool's
  largest block in a block of its own), with no `String`, no `Arc` and no
  entries vector. #764's hash of 3,000,000 fields `f0`..`f2999999` of `v`
  takes 29.6 bytes a field, 84.8 MiB (102.9 bytes and 294.5 MiB before;
  Redis 8.10.2: 37.9 bytes, 108.5 MiB; Azure D8s_v5); just after the table doubles
  (3,211,265 fields) 37.2 bytes, its most (Redis 36.8). Suite 19's fields of
  14 bytes with 32-byte values (`used_memory` a field; before, then now;
  Redis last): 166.6 / 66.0 / 70.1 at 1,000 fields a hash, 128.8 / 61.8 /
  76.8 at 100,000, 133.3 / 61.7 / 77.9 at 3,000,000. Every hash key, small
  ones included, is also 56 bytes smaller (its header went from 88 to 32
  bytes): 65.8 bytes a field at 10 fields (71.4 before).
  - The table grows and shrinks a few fields a write; a resize that the
    writes leave part-way is finished in the background, a step at a time
    under the hash's own lock, and the old array is freed off the command
    path, as for sets. Filling one hash to 3,000,000 fields one `HSET` at a
    time, the slowest `HSET` took 6.9 ms (64.7 ms before, at a doubling;
    Redis 8.10.2: 6.7 ms), the 99th percentile 0.055 ms as before.
  - `HSCAN` of such a hash reads the table's own groups for its page, with
    `COUNT` a hint as in Redis, where it read the whole hash on every call:
    a full scan of 1,000,000 fields takes 2.36 / 0.51 / 0.36 s of server CPU
    at `COUNT` 10 / 100 / 1,000 (10.95 / 10.97 / 10.66 s before; Redis
    8.10.2: 1.93 / 0.50 / 0.34 s). Fields whose TTL is due are skipped in place
    where readers do not see them. Thanks to @magic-peach for the page
    builder (#955). A scan begun before an upgrade still ends, but may miss
    or repeat fields.
  - Fields are copied, not shared, by `COPY`: 200 ms for 1,000,000 fields
    (76 ms before; Redis 287 ms), the copy taking 65.5 bytes a field (121
    before). `DEL` of a 3,000,000-field hash takes 196 ms (147 ms before;
    Redis 373 ms); `UNLINK` is unchanged.
  - A table's array, and each 64 KiB chunk of its overflow groups, is a
    memory mapping of its own once it is 64 KiB or more, unmapped when it
    is freed, so the memory goes back to the system at once on both
    builds. The array reaches 64 KiB at a hash's, set's or sorted set's
    3,137th element and keeps it until the collection is below 896
    elements. Smaller blocks, and new ones while 16,384 are mapped, come
    from the allocator. A block the kernel refuses to unmap has its pages
    released with `MADV_DONTNEED` and is kept, empty (a warning the first
    time). `INFO memory` reports `mem_tables_mapped_blocks`,
    `mem_tables_mapped_bytes` and `mem_tables_mapped_kept`. Anonymous
    memory above an idle server's 1.5 s and 15 s after `HDEL` of every
    field of a 1,000,000-field hash, on a D4s_v5 (default build; build
    with Lua): 0.4 MiB (0.5); 10,000,000 fields 0.6 (0.6); `DEL` of a
    3,000,000-field hash 0.4 (0.6). Suite 03's `hdel` row (resident memory
    1.5 s after the `HDEL`s; limit 18.6 MiB), four runs: 15.7 to 16.7 MiB;
    `hashdel` (after the `DEL`) 16.7 to 16.8 MiB.
  - Field TTLs are kept beside the table as before, a second copy of each
    name with its deadline: a field with a TTL costs 83 bytes more, as
    before (Redis 25). Keeping the deadline in the field's entry is a later
    step.
  - `MEMORY USAGE` of a hash is exact and immediate whatever `SAMPLES` says,
    and eviction's estimate of what a hash frees is exact. `HGETALL`,
    `HKEYS`, `HVALS`, `HSCAN` and `HRANDFIELD` give a large hash's fields in
    a different order than 1.2.x did (no order, as in Redis), also a hash
    that is a `hashtable` only because of one long value, which kept the
    order its fields were set in. Snapshots, the AOF, replication,
    `DUMP`/`RESTORE` and `MIGRATE` are unchanged in both directions with
    1.2.2, and `DEBUG DIGEST-VALUE` gives the same digest.
  - Instructions per command on a large hash (callgrind, the shipped
    build): `HGET`, `HEXISTS`, `HSTRLEN` 1 % more, `HMGET` 1.4 %, an `HDEL`
    and `HSET` pair 2-3 %; `HSET` of a field that is there 2.5 % fewer and
    `HINCRBY` 6-8 % fewer; `HGETALL` 4 % fewer (a walk of the table that
    reads only each entry's two lengths). Hashes in a block: as before.

- **Large sorted sets take about a third less memory, no write moves every
  member at once to grow, and `ZSCAN` reads only its page (#875, #825,
  #770).** A sorted set past the block's limits (`OBJECT ENCODING`
  `skiplist`) keeps its members in the same table as a large set or hash:
  each member and its score in one block of the collections' slab pool
  (`[score][length][member]`, 32 bytes for a 16-byte member), found by name
  in one probe, its score rewritten in place when it changes. The order of
  the members is an index that holds each one as the address of its block
  (a block never moves: a resize moves only the table's 8-byte slots, and
  active defrag does not move the pool's blocks), so a member's bytes are
  kept once, where a hash table and a tree each held a 16-byte `Arc` of
  them. The index is the B-tree the large form had, of 16-byte keys now (24
  before), and a set built whole (a load, `RESTORE`, a full sync, a `*STORE`
  result) has it built in one go, its nodes full. Measured on an Azure
  D8s_v5, `used_memory` a member, before / now / Redis 8.10.2: one set of
  3,000,000 members of 16 bytes 115.9 / 80.0 / 85.2 added in order, 105.8 /
  72.8 / 85.2 at random, 115.9 / 63.8 / 79.1 once loaded (8-byte members
  107.9 / 72.0 / 75.2 in order, 32-byte 131.9 / 96.0 / 107.3); 1,000,000
  members in sets of 1,000, 16 bytes, 132.5 / 84.4 / 77.9 in order and
  122.7 / 77.4 / 77.9 at random; Mastodon's home feeds (#825: 20,000 sets of
  800 status ids) 121.1 / 87.9 / 79.5. Of what is left over Redis, the
  index is the part still to shrink: 34 bytes a member when members come in
  order one `ZADD` at a time (the B-tree's nodes half full), 27 at random,
  18 when built whole, beside 45.7 for the table and its entries (16-byte
  members, 3,000,000); a counted tree (#875) takes its place.
  - The table grows and shrinks a few members a write, as a large set's; a
    resize that the writes leave part-way is finished in the background, a
    step at a time under the set's own lock, and the old array is freed off
    the command path. Filling one set to 3,000,000 members one `ZADD` at a
    time, the slowest `ZADD` took 3.1 ms (126.4 ms before, at a doubling;
    Redis 8.10.2: 2.3 ms), the 99th percentile 0.055 ms as before.
  - A set taken from 3,000,000 members down to 1,000 by `ZREM` keeps 0.12
    MiB of `used_memory` (100 MiB before, its member table at its largest;
    Redis 36 MiB), and by one `ZREMRANGEBYRANK` 0.09 MiB (0.17 before;
    Redis 32 MiB). The pool's slabs that still hold one of the members left
    stay with the process (RSS 58-60 MiB here; 105 and 4 MiB before), as for
    large sets and hashes: active defrag does not move the pool's blocks.
  - `ZSCAN` of such a set reads the table's own groups for its page, with
    `COUNT` a hint as in Redis (a page can be shorter, or empty, before the
    cursor comes back 0), where it read the whole set on every call: a full
    scan of 1,000,000 members takes 1.79 / 0.44 / 0.28 s of server CPU at
    `COUNT` 10 / 100 / 1,000 (20.2 / 20.1 / 19.7 s before; Redis 8.10.2:
    2.24 / 0.95 / 0.68 s). The page builder is @magic-peach's (#955). A scan
    begun before an upgrade still ends, but may miss or repeat members.
  - `MEMORY USAGE` of a sorted set is immediate whatever `SAMPLES` says (the
    table exact, the index estimated from its length), and eviction's
    estimate of what a sorted set frees is an exact lower bound. Snapshots, the AOF,
    replication, `DUMP`/`RESTORE` and `MIGRATE` are unchanged in both
    directions with 1.2.2, and `DEBUG DIGEST-VALUE` of a set gives the
    digest it gave before this change.
  - Instructions per command (callgrind, the shipped build): `ZADD` of a
    member there and `ZINCRBY` 2-5 % fewer, `ZSCORE` 1.7 % more (one probe
    of the table), `ZREM` and `ZADD` of a new member, `ZPOPMIN` and
    `ZRANDMEMBER` within 1 % (with a count of 10 up to 5.6 % fewer), `ZRANK`
    level, `ZRANGE 0 9` 0.6 % more, a range from a random rank 1.7-2.6 %
    more, `ZREMRANGEBYRANK` 1.5-3.3 % fewer, `GEOSEARCH` 2-2.4 % more (20 %
    fewer on a block); `ZRANGEBYSCORE` 2.7-5 % more from 1,000 members on
    (its two bounds are found in the tree as keys of their own, and a bound
    at a member's own score reads the member's bytes through its entry).
    Sorted sets in a block, and `GET`/`SET`, as before.

- **A large sorted set's rank and range-by-rank commands walk one path of
  its index (#875).** The index of a sorted set past the block's limits,
  which holds each member as the address of its entry in the set's table
  (`CollectionTable`), is a B+tree of up to 32 members a leaf whose
  internal nodes keep the number of members under each child
  (`src/counted_btree.rs`, built on @Parikalp-Bhardwaj's #998). A
  member's rank (`ZRANK`, `ZREVRANK`), the members from a rank (`ZRANGE`
  by index, `ZREMRANGEBYRANK`) and the number of members between two
  scores (`ZCOUNT`) are found down one path of the tree. A score change
  that keeps the member's rank is written in place; one that moves it
  takes the entry out and puts it back, and if the new key is refused, or
  a member read panics, the entry is back at its own score, in order.
  Members that come in order, one `ZADD` at a time, leave every node but
  the last two of each level 28 of 32 full. `MEMORY USAGE` counts the
  index's nodes as allocated. Replies, snapshots, the AOF and replication
  are as before.
  - Instructions per command (callgrind, fat LTO, `CMP=plain`, whole
    server, pipeline 16), master before this change / now, at 1,000,000
    members: `ZRANK` of a member 1,318,622 / 4,399, `ZREVRANK` 2,985,870 /
    4,224, `ZRANGE` of 10 from a random rank 1,096,589 / 7,150, `ZCOUNT`
    over 10,000 scores 171,397 / 5,867, `ZRANGEBYSCORE -inf +inf LIMIT
    <offset> 10` 3,792,743 / 9,054; at 100,000 members 611,304 / 3,970,
    610,613 / 3,930, 574,912 / 6,700, 163,154 / 5,573 and 1,136,667 /
    8,921. A `LIMIT` offset (`ZRANGEBYSCORE`, `ZREVRANGEBYSCORE`, `ZRANGE
    ... BYSCORE`, `ZRANGESTORE`) is added to the rank of the range's first
    member, and only the members it leaves are read. `ZRANGEBYLEX`,
    `ZREVRANGEBYLEX`, `ZRANGE ... BYLEX` and `ZLEXCOUNT` on a set whose
    members all have one score find both bounds by a walk down the index
    (in a block, two binary searches): `ZRANGEBYLEX [<member> + LIMIT 0
    10` 9,100,706 / 11,245 and `ZLEXCOUNT` over 10,000 members 8,375,684 /
    9,527 at 1,000,000 members, 4,123,278 / 10,768 and 7,222,976 / 8,690
    at 100,000, 108,645 / 9,291 and 254,912 / 6,949 at 1,000. On a set
    with several scores each member is compared with the bounds, in the
    set's order, as before: the replies are the same. Writes at 1,000,000
    members, the instructions a command takes now against master before
    this change (lower is fewer): `ZADD` that moves a member 1.03x, `ZREM`
    0.99x, `ZINCRBY` 0.91x, a new member in order 0.92x, at random 1.01x,
    `ZREM` + `ZADD` with every score equal 0.89x; at 1,000 members `ZADD`
    that moves a member 1.06x and `ZINCRBY` 1.03x (the tree's walks; a set of up to 128
    members is a block and has no tree). `ZSCORE`, `ZRANDMEMBER`,
    `ZPOPMIN` within 1 %, `GEOSEARCH` 1.00-1.01x. `GET`/`SET` as before
    (within 4 instructions a command).
  - `used_memory` a member, one set of 1,000,000 14-byte members, v1.2.2 /
    master before this change / now: added in order 133.4 / 75.8 / 61.8,
    at random 123.3 / 68.6 / 67.5, built whole (`RESTORE`) 133.4 / 59.7 /
    59.1, and once every other member of the set added in order is
    removed 179.3 / 88.7 / 91.7 (a removal merges a node only once it is
    below half full). The index alone, its nodes as allocated: 20.3
    bytes a member added in order, 25.8 at random, 17.6 built whole.

- **A sorted set of up to 64 members in the large form keeps their order in
  one array.** A set whose members are longer than
  `zset-max-listpack-value` (64 bytes) is in the large form (`OBJECT
  ENCODING` `skiplist`) from its first such member; its index of the
  members' order is now one array of `(score, entry)` pairs, 16 bytes a
  member, up to 64 members, and the counted tree past that (a tree brought
  down to 32 members is an array again). The tree's smallest form is 1,824
  bytes whatever the set holds. Measured on an Azure D4s_v5, 100,000 keys,
  RSS after the load, 1.2.2 / now: 10 members of 100 bytes 218 / 194 MiB,
  one member of 100 bytes 70 / 51, 32 members 722 / 514, 10 members of
  2,048 bytes 2,071 / 2,105. `ZADD`, `ZINCRBY`, `ZRANGE`, `ZRANK` and
  `ZSCORE` at 100 bytes and 2 KB, pipeline 1 and 16, run at 0.98-1.04x of
  their rate with the tree alone.
  Replies, snapshots, the AOF and replication are unchanged. Method and
  numbers: `benchmarks/1.3.0/zset-memory/`.

- **Lists take about half the memory, short elements a fifth (#297).** A
  list's elements are kept end to end in chunks of up to 64, each element
  between two copies of its length (one byte each for an element shorter
  than 128 bytes), where every element had an allocation, a shared header
  and a slot of its own. Bytes of `used_memory` an element, 32-byte
  elements, 1M elements in lists of each size (3M in one list):

  | elements a list | 1.2.2 | now | Redis 8.10.2 |
  |---:|---:|---:|---:|
  | 10 | 75.6 | 46.4 | 44.0 |
  | 100 | 65.2 | 36.4 | 36.4 |
  | 1,000 | 64.1 | 34.7 | 34.6 |
  | 100,000 | 68.5 | 34.7 | 34.3 |
  | 3,000,000 | 69.8 | 34.7 | 34.3 |

  Six-byte job ids, 100,000 a list: 44.5 bytes an element in 1.2.2, 8.7
  now, 5.0 in Redis (which keeps such numbers as integers). A list drained
  to a tenth of its length gives back the room it kept for the rest.

  Suite `21-list-memory` of the 1.3.0 regression suite measures this again.

  Misskey's home timelines (#1022), 10,000 lists of 300 ten-byte ids on a
  `Standard_D4s_v5`, `--threads 4`, bytes of `used_memory` / of RSS an
  element, default build: loaded with `RPUSH` one element a command, 59.7 /
  76.1 in 1.2.2, 13.8 / 14.1 now, 13.9 / 14.3 in Redis 8.10.2; one `RPUSH`
  of 300 a list, 48.4 / 64.5, 13.3 / 13.5, 13.9 / 14.4. After every list
  has taken 3,000 `LPUSH` + `LTRIM key 0 299` pairs: 64.4 / 96.6 in 1.2.2,
  13.8 / 16.7 now, 13.9 / 14.4 in Redis (16.9 on the `lua,tls` builds;
  Redis 8.12: 13.9 / 14.5). 32-byte elements 35.2 / 35.6 (Redis 34.8 /
  35.6), 64-byte 67.3 / 69.6 (69.0 / 70.6), and loaded one element a
  command 68.6 / 71.2 (`lua,tls`: 71.4; Redis 8.12 69.0 / 70.7), lists of
  30 ten-byte elements 17.3 / 18.2 (14.8 / 15.1). Suite
  `52-small-lists-memory` measures these and fails a build that measures
  above these numbers, or whose timeline holds more than 1.4x Redis's RSS.
  - A chunk's bytes are a block of slabs of their own size classes
    (`value_slab::chunk_class_of`: the entry pool's sizes up to 4 KiB, then
    128 bytes apart up to 8 KiB; above that, a full chunk of elements of
    127 bytes or more, the system allocator's). A slab takes back a block
    freed on any thread, is handed to any thread once it has room and goes
    back to the system once it is empty, so the chunks a timeline gives up
    at its tail are what it takes at its head. In the system allocator the
    timeline above held 27.0 bytes an element resident on the default build
    (glibc: the arena of the thread that loaded the lists kept the chunks
    the timeline gave up, in 19,915 pieces between the lists' other blocks,
    and `malloc_trim` gave none of it back) and 18.4 to 19.7 on the `lua,tls`
    builds (mimalloc); 64-byte elements loaded one a command held 72.0 and
    90.4, the same timeline of 64-byte elements 98.4 to 106.1 (88.1 now;
    Redis 8.12 77.8 to 88.9). The slabs are counted in INFO
    `value_slab_pool_bytes`, and compaction leaves them alone, as the entry
    pool's.
  - A chunk opened at either end gets room for a quarter of the full chunk
    beside it: a list of 200 ten-byte elements takes 2,948 bytes after one
    `LPUSH` (3,596 with the whole chunk's room a chunk opened at the front
    got, for lists of 192 elements or more, before the chunks were in
    slabs). The worst room a list holds, its chunks' bytes over its frames'
    (the deque of chunks included), over a load one element a command, a
    load in one `RPUSH`, one `LPUSH`, and 192 `LPUSH` + `LTRIM` pairs, is
    at a point of the pairs for each of these (in brackets: before this
    change, the same measurement): 200 x 10 B 1,104 bytes, 31.5 % of the list's allocations
    (1,744, 42.1 %); 300 x 10 B 1,056, 22.7 % (1,312, 26.7 %); 300 x 64 B
    3,672, 15.6 % (3,686, 15.7 %); 300 x 100 B 5,480, 15.2 % (5,531,
    15.3 %).
  - A push or a pop at either end moves nothing in its chunk: each chunk
    has room at both ends. Element `i` is found by arithmetic while the
    chunks between the ends are full; an `LINSERT` or `LREM` in the middle
    leaves a run of chunks that may not be, and only the chunks in that run
    are counted (a Redis quicklist counts its nodes from the nearer end
    always). Two neighbours that fit in one chunk after a removal become
    one, and the run gives up full chunks at its edges.
  - `LMOVE`/`RPOPLPUSH` on one key (a rotation) move the element within the
    list; a chunk opened at an end next to a full one gets room for a
    quarter of it, so a queue does not regrow its end chunk at every push.
  - A list keeps its elements apart, as before, from the first time an
    element longer than 1,024 bytes is pushed, set or inserted; never back,
    until it is emptied and deleted.
  - `LTRIM` and `LREM` give back a chunk's buffer when its elements take
    less than a quarter of it; a dense `LREM` (every other element of a
    long list) closes the chunks up in one pass.
  - `OBJECT ENCODING` reports the form: `listpack` while a list is one
    chunk, `quicklist` otherwise (several chunks, or elements kept apart).
    Redis closes a node at `list-max-listpack-size` (8 kB) rather than at 64
    elements, so the two differ in two ways: Redis says `listpack` and
    KiviDB `quicklist` for lists of 65 to about 240 small elements and for
    short lists that hold, or held, an element of 1,025 to 8,192 bytes;
    Redis says `quicklist` and KiviDB `listpack` for up to 64 elements of
    more than 8 kB in all (a few dozen elements of 1 kB).
  - `list-max-listpack-size`, `list-max-ziplist-size` and
    `list-compress-depth` are accepted and reported, as before, and change
    nothing: a chunk holds 64 elements, and none is compressed.
  - Instructions a command (one thread, pipeline 16, io_uring and Tokio):
    `LRANGE` of 10 elements costs 19 % fewer and of 100 elements 45 %
    fewer (lengths are written as digits, not formatted); `LMOVE` 3 to 4 %
    fewer, `RPOPLPUSH` 3 %, `LPUSH` onto a list 2.5 to 3 %, `LPOP` and
    `RPOP` 2 to 3 %, `RPUSH` 1 to 4 %, a push that makes a list 1 to 3 %,
    `LREM` of one element 2 %; the capped list (`LPUSH` + `LTRIM`), `LPOS`,
    `BLPOP`, `GET` and `SET` are unchanged. `LINDEX` at an end costs up to
    2.6 % more; `LINDEX` and `LSET` in the middle of a chunk up to 8 % more
    (up to 32 lengths stepped over), also on a list of 100,000 after an
    `LINSERT` or an `LREM` in its middle; after removals spread over the
    whole list (ten `LREM`s or more) they cost about twice as much, the
    chunks between being counted. `LINSERT` costs 7 % more.
  - Nothing changes on disk or on the wire: snapshots, the AOF,
    replication, `DUMP`/`RESTORE` and `MIGRATE` still write a list's
    elements as text, in order, so 1.2.2 reads what this release writes and
    the other way round, and `DEBUG DIGEST-VALUE` of a list does not depend
    on how it is kept. A snapshot of one
    3,000,000-element list loads in 0.32 s (0.41 s before), of 300,000
    ten-element lists in 0.62 s (0.63 s), into half and two thirds of the
    memory. `MEMORY USAGE`
    counts the chunks as allocated; eviction's estimate of what freeing a
    list gives back is their bytes, and lazy freeing's effort their number.

- **Small sorted sets take a quarter to a sixth of the memory (#297, part
  of #825).** A sorted set of up to 128 members of up to 64 bytes is kept in
  one block, its entries in order by score and then by member, where it
  was a hash table and a tree that each held the member: 14-byte members
  with whole-number scores take 29.6 bytes a member at 10 members (118.8
  before; Redis 8.10.2 24.8) and 19.3 at 100 (116.4; Redis 21.0); with
  fractional scores 37.6 and 27.3 (Redis 28.0 and 26.2). Ten 8-byte
  members a key, as #297 measured it, take 274 bytes of RSS a key (1,249
  before; Redis 186). Sorted sets of more than 128 members (or with a
  member longer than 64 bytes) are the large form (see the entry on large
  sorted sets); #825's 800-member feeds among them.
  - A score that is an integer of up to 56 bits is kept in one to eight
    bytes (one up to 247), any other as the eight bytes of the float: read
    back, every score is the same float, bit for bit. A member is found by
    scanning one byte a member (a fingerprint), as in small sets and
    hashes; a rank is a position, and a range of scores a binary search.
  - A sorted set moves to the large form when a write adds a member
    past 128 or one longer than 64 bytes, or when one `ZADD` (or `GEOADD`)
    gives more than 128 pairs, as Redis moves a listpack to a skiplist;
    never back. A set built whole (a snapshot or AOF load, `RESTORE`,
    `MIGRATE`, `ZRANGESTORE`, `ZUNIONSTORE`, `ZINTERSTORE`, `ZDIFFSTORE`,
    `GEOSEARCHSTORE`) is one block if it fits, laid down once.
  - `OBJECT ENCODING` reports the form a sorted set is kept in, `listpack`
    or `skiplist`, and `ZSCAN` returns a block whole, in order, with cursor
    0, as Redis returns a listpack. A set that became large and was taken
    back under the limit used to be reported as `listpack`; it is a
    `skiplist`, as in Redis.
  - `zset-max-listpack-entries` (default 128) and `zset-max-listpack-value`
    (64), and their `zset-max-ziplist-*` names, now take effect, from the
    configuration file or `CONFIG SET`; `0` entries turns blocks off. They
    go no higher than 128 and 64, and `CONFIG GET` reports the value kept;
    a larger value logs a warning naming the maximum (also for the set and
    hash limits, which are clamped the same way). A lowered limit applies
    to a set at its next new member. A set's buffer gives its room back as
    members go (once more than half of it is spare), so one popped down
    from 128 long members does not keep their bytes.
  - Commands cost fewer instructions on a block than on the table and tree
    for most of what a small sorted set is used for (8 and 100 members,
    pipelined, io_uring): `ZRANGE 0 9` 16-17 % fewer, `ZRANGE 0 -1` of 100
    members 52 %, `ZRANK` 7-17 %, a changed score by `ZADD` or `ZINCRBY`
    7-12 %, `ZRANDMEMBER` of 100 members 11 %; `ZSCORE` the same. Adding a
    new member to a set of exactly 8 costs 5 % more (the block grows by
    one allocation), and at 100 members a `ZSCORE` miss 2 %, a new member
    2 %, `ZREM` then `ZADD` 2 % and `ZPOPMIN` 2.5 % more (the entries after
    it move). Large sets are within 1 % of before, and `GET`/`SET` unchanged.
  - Snapshots, the AOF, replication, `DUMP`/`RESTORE` and `MIGRATE` still
    write members and scores, so their formats do not change: 1.2.2 reads
    what this release writes and the other way round, and `DEBUG DIGEST-VALUE`
    does not depend on the form. `MEMORY USAGE`, eviction and lazy freeing
    count a block as the one allocation it is. A large sorted set keeps its
    table and tree behind one more pointer, so its handle in every key is
    the size of a block's.

- **Active defrag's pass ends about twice as fast, at the same CPU cap
  (#240, #291).** It slept after every batch of 128 buckets, and each sleep
  overshot; it now sleeps once a millisecond of work is owed its rest, at
  the same `active-defrag-cycle-max`, and between its holds hands a busy
  shard to a waiting client. On Azure (5M keys, half deleted) a pass took
  6 s instead of 13 s and gave memory back in 6 s instead of 12 s, with no
  measurable change in `GET`/`SET` p99.9 during the pass.
  Thanks @Parikalp-Bhardwaj.

- **Active defrag gets back the free room inside full slabs, and starts on
  slab waste (#240).** A slab is used for new blocks again once a quarter of
  it is free; the free blocks of the slabs fuller than that are what a light
  delete/refill churn, or the writes whose old values a snapshot held, leave
  behind. Active defrag now also empties the full slabs with at least
  `active-defrag-full-slab-free-percent` (12) of their blocks free, sparsest
  first, from a list of full slabs each size class keeps in the slabs'
  headers (changed only when a slab's state changes, under the class's
  lock), and it starts when the free blocks inside the slabs are more than
  `active-defrag-slab-waste-percent` (10) of them and more than
  `active-defrag-slab-waste-bytes` (16 MiB), besides
  `active-defrag-threshold-lower` and `active-defrag-ignore-bytes`. What it
  moves goes into the room of the class's partial slabs first; a round's new
  slabs are kept to a 128th of the slabs, or to what is left below the most
  the slabs have taken before (up to an eighth). No pass starts until the
  blocks in the slabs have changed by less than a 32nd of them each second
  for 5 seconds, and a round that sees such a change ends there; but after a
  delete that the writes have not filled again, a pass starts at the second
  look in a row (100 ms apart) that finds the server quiet (fewer than 10
  commands since the look before, no client pause, what is in the slabs no
  more than a 320th of them lower), once until the calm seconds are next
  met if it is cut short; and the defrag thread's own slabs count block by
  block, so that its moves look like neither a delete nor a refill. On a
  D4s_v5 (suite 03, 300,000 strings of 32 to 4,096 bytes, about half
  deleted), RSS 1.5 s after the last command is 379-382 MiB from 686 MiB
  loaded. The
  slab-waste trigger waits while a snapshot, an AOF rewrite or a backup is
  written, and after a pass that got little back or was cut short it stays
  off for 10 s, doubling up to a minute. The defrag thread now rests after
  every 100 us of work instead of every millisecond: with a millisecond,
  `GET`/`SET` p99.9 during a pass was 1.2-1.3 ms where 1.2.2 had 0.6.
  `active-defrag-cycle-max` applies to every pass, except that the pass
  started right after a delete on a quiet server runs without rests until a
  command arrives. New
  `INFO memory` fields: `value_slab_full_free_bytes`,
  `active_defrag_passes`, `active_defrag_slabs_emptied`,
  `active_defrag_last_pass_ms`. Measured on an Azure D8s_v5
  (`benchmarks/1.3.0/regressions/suites/43-slab-churn.py`), RSS 60 s after
  three cycles of deleting and rewriting a random part of the keys, against
  what was loaded: 1,000,000 keys of 1 KB, 10 % a cycle, 1.03x (1.2.2:
  1.15x; Redis 8.10.2 1.00x at 1.25x KiviDB's load); 20 %, 1.05x (1.10x),
  with the peak during the churn 1.14x where 1.2.2's own pass took it to
  1.28x; 100-byte values 1.03x and 1.05x (1.16x and 1.15x). The peak is
  1.2-2.1 % above the same churn with active defrag off. 2,000,000 keys of
  1 KB under 40,000 SETs a second, 30 s after `BGSAVE`, `BGREWRITEAOF` and
  the writes: 2,208 MiB (1.2.2: 2,367; Redis 2,584), the highest RSS through
  them 2,564 MiB (2,861). During a pass under reads and overwrites, `GET`
  and `SET` p99 stay at 0.49 ms, as in the seconds before it, and p99.9 is
  0.63 and 0.67 ms (1.2.2: 0.56 and 0.85, medians of three trials); a pass
  over 700,000 keys takes about 19 s at the default 10 % of a core (for
  values of 100 B to 16 KB, see the next entry). Design
  agreed with @Parikalp-Bhardwaj, whose measurement showed that the free
  room a `BGSAVE` leaves is in full slabs.

- **String values of 2 KiB to 26 KB are in slabs, at most 2.5 % over their
  size, and a SET over one writes it in place (#240).** Entries and string
  values whose block is over 2 KiB and up to 26,208 bytes are now in 1 MiB
  slabs whose block sizes are at most 2.5 % apart, each a slab's size over a
  count of blocks (a slab's end leaves less than 16 bytes a block unused);
  only larger values are the system allocator's. A 1 MiB slab is used for
  new blocks again once a sixteenth of it is free, and a thread takes such
  a slab before it writes to room of its own slab that no block has used
  yet, so that the writes after a delete take the blocks it freed. A SET
  over a string of its own (over 4,068 bytes with a 16-byte key) writes the
  string's block when nothing else holds it and the new length keeps the
  block's class, as one over an inline string writes the entry. Measured on
  an Azure D8s_v5 (`benchmarks/1.3.0/regressions/suites/46-values-near-slab-limits.py`:
  a server for each size, 8 clients overwriting random keys in pipelines of
  100, the server on 4 vCPUs): a SET of 4,100 bytes takes 3.49 us of the
  server's CPU (1.2.2: 3.70), one of 4,072 bytes, a string of its own,
  3.31 us where an inline one of 4,064 takes 3.19 (1.2.2: 3.58 and 3.15),
  and one of 26,208 bytes, the system allocator's, 15.01 us as one of
  26,192, a slab's, 15.03 (1.2.2: 16.04 and 16.15). RSS per key over 3,500
  to 4,500 bytes is the value plus 77 to 193 bytes (1.2.2: 77 to 300;
  Redis 8.10.2: 181 to 1,133); from 4,100 bytes up a value takes up to
  2.5 % more than the system allocator's block did, the class it is rounded
  up to (24,000 to 28,000 bytes: the value plus 174 to 764 bytes, 1.2.2: 164
  to 179), and `used_memory`, `maxmemory` and `MEMORY USAGE` count that
  block, not the value alone. Slabs come out of reservations of address
  space that grow to a GiB, two of the kernel's mappings each, so that
  tens of GiB of values stay far from `vm.max_map_count`. After suite 43's
  churn of 120,000 values of 100 B to 16 KB, RSS
  is 1.03x and 1.04x what it was after the load (a tenth and a fifth of the
  keys rewritten three times; 1.2.2: 1.03x and 1.06x). Active defrag empties
  the new slabs as it does the others; a hold of a shard's lock stops
  moving values once 128 KiB are moved (checked before each move: up to
  about 154 KiB, six of the largest blocks), and a round looks whether the clients
  started a delete or a refill every 10 ms, or 20 times as long as its last
  look took (a look reads every slab's header). The entries of large sets,
  hashes and sorted sets keep their classes and 64 KiB slabs, and the
  formats of snapshots, the AOF and replication do not change.

- **`key-access-tracking yes` costs about 2% of a pipelined `GET` instead
  of about 10% (#21).** The setting that keeps `OBJECT IDLETIME`, `OBJECT
  FREQ` and `RESTORE ... IDLETIME` working under `noeviction`, as Redis does,
  took about 320 instructions a command: 9.9% of a pipelined 100-byte `GET`,
  8.0% of a `SET`, 6 to 8% of `INCR`, `HGET`, `LPUSH` and `LPOP`. It takes
  about 70 to 120 now (callgrind, Azure D4s_v5, rustc 1.100.0, `LTO=fat`, `scripts/perf/run.sh`
  with `WORKLOADS=access`): a pipelined `GET` costs +2.16% (100 B) and +3.33% (1 KB)
  over the same binary with it off, a `SET` +1.82% and +1.76%; not pipelined it
  is +0.7% for each of the four. There is no
  memory cost per key. It is still off by default; with it off the
  per-command path is what it was minus one atomic load, by construction.
  Callgrind numbers differ by about 0.7% per command between runs. Raised by
  @Bhupendra3444 in #21 and #298.

- **A grouped `FT.AGGREGATE` reports how many groups there are (#761).** The
  first element of the reply (`total_results` under RESP3) was the number of
  rows on the page, so `GROUPBY 1 @f REDUCE COUNT 0 AS n LIMIT 0 10` over a
  thousand groups said 10. It now says 1000, as Redis 8.10 does, which is
  what clients such as redis-py's `AggregateResult.total` page by. It counts
  the groups the last `GROUPBY` made, before `LIMIT` or `SORTBY ... MAX` cut
  them down; with `WITHCURSOR` the first page carries it and `FT.CURSOR READ`
  answers 0 after. A `FILTER` after the `GROUPBY`, and aggregations without a
  `GROUPBY`, are left as they were.

- **Geo coordinates and distances are written as Redis 8.10 writes them
  (#701).** Under RESP2, `GEOPOS` and `WITHCOORD` give the fewest digits
  that read back as the same coordinate (`13.361389338970184`), not 17
  decimals (`13.36138933897018433`). Under RESP3, `GEODIST` and `WITHDIST`
  give a bulk string (`166274.1516`), as under RESP2, not a double. A client
  that parses the numbers gets the same values; one that compares the text,
  or reads a RESP3 distance as a double, sees the change.

- **Time series values under RESP2 are written as RedisTimeSeries writes
  them (#701).** `TS.GET`, `TS.RANGE`, `TS.MGET`, `TS.MRANGE` and their
  `REV` forms give a value below 1, from 2^56, or from 2^52 ending in a zero
  with an exponent (`1E-1`, `1E21`, `5.72150878466141E15`), and an infinite
  sum as `Infinity`, not `0.1`, `1000000000000000000000` and `inf`. RESP3
  replies are unchanged.

- **RedisJSON errors read as Redis 8.10 gives them (#701).** A JSON command
  on a key of another type answers `Existing key has wrong Redis type`, not
  `WRONGTYPE ...`. A JSON argument that does not parse answers with
  serde_json's text (`EOF while parsing a value at line 1 column 3`),
  after `ERR ` for `JSON.ARRINDEX`, `JSON.NUMINCRBY`, `JSON.NUMMULTBY` and
  `JSON.STRAPPEND`, not `ERR invalid JSON`; one that is not UTF-8 answers
  `Couldn't parse as UTF-8 string`. `JSON.NUMINCRBY` with a value that is
  not a number answers `bad input number`, and `JSON.STRAPPEND` with one
  that is not a string `WRONGTYPE wrong type of path value - expected
  string`.

- **`MEMORY USAGE` of a stream is what its entries take, and reads
  differently (#683).** Stream entries are now packed into blocks, and
  `MEMORY USAGE` counts those blocks exactly instead of estimating from a
  sample of entries. The old estimate counted only the bytes of fields and
  values, far below what the entries took. The new figure follows the
  memory the entries really use, so it changes for every stream: a stream
  of small entries (`f`=`v`) reports about three times what 1.2.1 reported,
  though the memory it uses falls by more than 90%. Anything that alerts on
  or graphs this number will see it move. `SAMPLES` no longer changes the
  figure for a stream, and a stream's consumer groups and their pending
  entries are still not counted.

- **`FT.INFO` and `FT.SPELLCHECK` no longer walk the database to count an
  index's documents (#590).** `num_docs`, and the count `FT.SPELLCHECK`
  divides a word's by, were counted by reading every key of the index's
  database, each shard locked in turn: as slow as the database is large,
  however small the index, with writes waiting behind it. The index now
  knows how many documents it holds. With 5.4 million other keys beside a
  1,000-document index, `FT.INFO` went from 53 ms to 0.06 ms, and `SET`
  beside 4 clients polling `FT.INFO` from 15,000-20,000 a second to
  50,000-65,000 (M2 laptop). An index with a TEXT, TAG or NUMERIC field
  counts the ids it already gave its documents. An index of vectors alone
  gave none, and now keeps 96 bits of each document key's hash to count
  them: about 31 bytes a document (measured with 1 million). On the same
  laptop `HSET` of a new document into such an index was about 5% slower,
  and of one already there 1% to 3%; `DEL` was within noise.
  An index made with `SKIPINITIALSCAN` now counts the documents written
  since, as RediSearch does, not every document under its prefixes (a
  restart or a full resync still indexes them all, as before, and they are
  counted from then).
  `FT.SPELLCHECK` sends `TERM` (RESP2) and `results` (RESP3) as simple
  strings, as RediSearch does; they were bulk strings.
- **`ARLASTITEMS` and the search and vector replies follow the protocol of
  the client or the script (#439).** `ARLASTITEMS` sent `$-1` for an empty
  slot to a RESP3 client; it is now `_`, as in Redis 8.10. `FT.SEARCH`,
  `FT.AGGREGATE`, `FT.CURSOR`, `FT.CONFIG GET`, `FT.SPELLCHECK`, `FT.INFO`,
  `FT.PROFILE`, `FT.HYBRID`, `VEMB` and `ARINFO` took the connection's
  protocol, so inside a script they ignored `redis.setresp`. They now follow
  it, as the other commands do: RESP2 shapes by default, RESP3 ones after
  `redis.setresp(3)`. A script can now read a RESP3 map or set whose key is
  a status reply, as `FT.SPELLCHECK`'s `results` is (#797): as in Redis, the
  key is the table `{ok='results'}`. It was an error ("map key must be
  string or integer").

- **A search query reads the clock once, and `FT.AGGREGATE` with a KNN
  clause reads each hash once (part of #670).** A query over hashes with
  field TTLs read the clock for every document it looked at, so one query
  could judge two documents at different moments: a field ending while the
  query ran was shown by half of it. It reads the clock once, when the first
  document needs it, and none at all over hashes with no field TTL. The KNN
  of an `FT.AGGREGATE` looked each row's hash up a second time to see
  whether its vector was past its deadline; it uses the first read. Results
  are the same. Instructions per query (callgrind, Azure D4s_v5, 2,000
  hashes with a TTL on a field of each, `benchmarks/1.3.0/search-clock`):
  `FT.AGGREGATE` with `*=>[KNN 10 @vec $q]` -3.5%, with a tag filter
  -2.8%; `FT.SEARCH` over a tag filter -1.2%, `KNN` with a filter -1.1%, an
  unfiltered `KNN` -0.5%; hashes with no field TTL within 0.2% either way.

- **An unfiltered KNN whose nearest vectors are past their deadline stops at
  the query's `TIMEOUT`, and no longer searches the whole index for more
  (#670).** `FT.SEARCH` with `*=>[KNN ...]` and `FT.HYBRID`'s `VSIM ... KNN`
  without a filter leave out a document whose vector field has passed its
  deadline and ask the index for more, at least twice as many each round.
  They went on until they had `k` or had asked for the whole index (an HNSW
  search with that many candidates), and did not look at the clock. Now an
  HNSW index is asked for at most one vector in 16 of what it holds, and a
  FLAT one (whose every search measures every vector) once; after that every
  vector is measured exactly, keeping the nearest few, four times as many
  each pass, until `k` are shown. The deadline is checked before every round
  and pass after the first search and every 1,024 documents a pass looks at;
  `ON_TIMEOUT return` gives the shown ones found so far, nearest first.
  Other KNN paths were already bounded: with a filter, `knn_planned` and the
  exact filtered scan, and `FT.AGGREGATE`, which measures the rows its
  filter left. On HNSW, 200,000 documents with 99% of the nearest hidden
  (D4s_v5): 798 ms a query before, 425 after; `TIMEOUT 50` stops at 57 ms
  (it was ignored); a writer's worst `HSET` during the query 813 ms before,
  70 after. With no field TTL or nothing hidden, instructions a query do not
  move (callgrind, 0.1%).
- **The Docker images are built on distroless Debian 13.** The runtime base is
  `gcr.io/distroless/base-nossl-debian13` (glibc 2.41, CA certificates and time
  zones; still no shell, no package manager and no OpenSSL), pinned by digest,
  where it was the Debian 12 image (glibc 2.36). `libgcc_s` comes from
  `debian:trixie-slim`, the binary is still linked on Debian 12 (it runs on any
  newer glibc), and the image's entry point, user, health check
  (`kividb --ping`) and variants are the same. Trivy at `--severity
  CRITICAL,HIGH --ignore-unfixed` reports nothing on the four variants
  (default, lua, tls, full), and 10 findings at all severities, all in glibc
  with no fix released (7 low, 3 unrated).

### Fixed

- **An HNSW KNN walks through the nodes of documents that left the index.**
  A document that is deleted, unlinked, expired or written with another
  vector leaves its node in the graph with its links, until the slot is
  filled again or a compaction rebuilds the graph: a search goes on through
  it and never returns it. When a slot is filled again, the nodes that
  linked to it link to its nearest neighbour instead; a snapshot keeps each
  link to such a node as a link to one of the live nodes it links to at
  that layer (or reaches through others of these nodes), so that a graph
  read back (at startup, or by a replica in a full sync) is walked the same
  way. Documents written beside a group that later leaves, and linked
  mostly through it, are found by a KNN, filtered or not. An unfiltered
  search walks through at most four times its `EF_RUNTIME` (and at least
  256) of these nodes, a filtered one at most its `EF_RUNTIME` (and at
  least 64), outside its budget against a scan; a filtered search that
  reaches that bound and holds fewer than K documents measures the
  documents its filter lets in instead. A search whose entry point left
  starts from it. A snapshot looks through each such node once a layer,
  however many links lead to it, and reads only links for it: with 200,000
  128-d vectors, 19% of them deleted, a `DEL` of an indexed document waits
  on a `BGSAVE` at most some 210 ms on two cores, against 170-180 ms for a
  graph written with these links dropped
  (`benchmarks/1.3.0/knn-after-removal`).

- **An HNSW graph is compacted whatever way its documents leave it.** The
  compaction worker looks at the graphs every 500 ms and compacts one past
  the thresholds a `DEL` asks for a compaction at (64 deleted nodes and a
  fifth of the graph): documents that expire, leave the index's filter or
  lose their vector field are counted as `DEL`ed ones are.

- **`FT.AGGREGATE` with a `SORTBY` and no `GROUPBY` reports the rows that
  reached the sort as `total_results` (#1130).** `LIMIT` and `SORTBY ...
  MAX` choose the page and leave the total alone, as in Redis 8.10, so a
  client that pages through a sorted aggregation reads how many pages there
  are from the first reply. A `FILTER` or `APPLY` before the `SORTBY`
  decides which rows reach it; a grouped aggregation still reports its
  number of groups; without a `SORTBY`, or with `WITHCURSOR`, the total
  is the rows of the page or chunk.

- **A full sync frees each piece of its laid-out dataset before counting
  it against `maxmemory` again.** A replica's full sync, and the base
  snapshot of `BACKUP START`, lay the dataset out from a capture whose
  copies are not counted against `maxmemory`. Each copy written out, and
  the base image once it is written, is freed first and counted again
  after, so the time the allocator takes to give back a large one (tens of
  milliseconds for hundreds of megabytes) does not count against the
  limit.

- **Eviction counts a collection's bytes as being freed before its key
  leaves the shard.** A write served by another thread finds either the key
  to evict or its bytes counted as on their way back, and is let through
  while the last key left, under `allkeys-lfu` often a large collection
  used most, is being freed. With nothing left to evict, what is being
  freed is read before memory use.

- **A script's error says where in the script it happened, as in Redis
  (#1054).** A runtime error keeps the `user_script:N:` Lua gives it, and
  its reply ends `script: <sha>, on @user_script:N.`, `N` being the line
  it left the script from (`=[C]:-1` when `error` was called by a C
  function, as with `string.gsub(s, p, error)`, as Redis has it). An
  `EVAL`'d script that does not compile is reported as `SCRIPT LOAD`
  reports it, `Error compiling script (new function): user_script:N: …`,
  where it said `user_script:1` whatever the line. `error(nil)`,
  `error(true)`, `error(false)`, `error()` and `error(42, 0)` name the line
  they were raised on.
  `FCALL` names `user_function` and the function, a table error too.

- **`CONFIG REWRITE` writes every setting the server runs with, and no
  `replicaof` after `REPLICAOF NO ONE`.** It writes each setting
  `CONFIG GET` lists, `dir`, `io-model`, `replica-announced-port`,
  `preload-file`, the TLS settings, `maxclients`, `hz`, `rdbcompression`
  and the search, stream and probabilistic settings among them, except the
  ones `config::NOT_REWRITTEN` gives a reason for (older names, and file
  names that cannot change); a setting KiviDB keeps without acting on only
  when it is not at its default; and the certificate and key lines only
  where they are set, so a build without TLS reads its own file back. A
  server restarted from the file opens the same data directory, serves
  TLS as it did and has the role it had: Redis Sentinel sends
  `CONFIG REWRITE` after every `REPLICAOF` it gives. It writes the current
  `requirepass`, `masterauth` and `masteruser`, quoted as Redis quotes
  them, and every value is written quoted where it needs it. The new file
  is synced before it replaces the old one, and the directory after; when
  the new file cannot be made, the old one is left as it is and the command
  replies with an error.

- **Vectors written at once into an empty HNSW index all link into its
  graph.** Inserts that find the graph empty take turns: the first is the
  entry point and the others link to it, whether they come from a vector
  set's linking threads or from several connections writing an index's
  first documents (#710).

- **Memory a heavy write load leaves in the allocator goes back to the
  system once the server is idle, even when nothing was deleted (#245).**
  The thread that gives freed memory back (#753) acted only on a large
  fall in what is allocated. Memory allocated and freed on the way, such
  as what a replica holds while it applies a fast stream (all of it on its
  one applier thread, so in one arena: 128 MiB, 118 MiB of it free, after
  2.5M writes of 256 B), shows no such fall and stayed in RSS until a
  `MEMORY PURGE`. Once a second, while the server is idle, the thread now
  also compares RSS with `used_memory`, and gives the free pages back when
  the gap has grown by 16 MiB and by a sixteenth of `used_memory` past
  what the last trim left. A gap a trim cannot close (slab blocks left
  empty) is not trimmed for again. After 2.5M `SET`s into 3 masters with a
  replica each, RSS ten minutes later was 1.16-1.25 times `used_memory` on
  the masters and up to 1.18 on a replica, against 1.09-1.12 once a
  `MEMORY PURGE` had run; it is now 1.09-1.13 on every node without one,
  and a `MEMORY PURGE` gives back at most 2 MiB more.
  Nothing on the path of a command changes.

- **A node lets go of its startup fingerprint when it becomes a replica.** A
  master started from its data without a saved stream position fingerprints
  the dataset, so that a replica holding the same data is continued from
  the start of its stream rather than sent everything. That holds only
  while the node stays a master: once it follows another master, it may be
  sent another dataset and the other master's stream. It now drops the
  fingerprint when it becomes a replica, and if it is promoted later, a
  replica that attaches to it holding the data it started with is sent the
  dataset it holds now. A continuation refused because it asks for the
  stream from before the node's last full sync is logged as that ("this
  node holds the stream only from offset N, where it was last synced in
  full"), and the `VADD` quantization reason only when that is the reason.

- **Search scores, `PHONETIC` and `FT.AGGREGATE` numbers agree with Redis
  8.10.2 for `NOFREQS`, `~` in dialect 1, phonetic fields and the way numbers
  are written (#247).** Checked against a live Redis 8.10.2 on the same
  indexes and documents, to the last digit (the few differences left are in
  [the compatibility notes](docs/COMPATIBILITY.md)):
  - `NOFREQS` is kept (it was accepted and ignored) and counts a word once
    in a document however often it is in it, for every scorer; the
    document's length and the TFIDF norm are the real ones. `FT.INFO` lists
    it under `index_options`, and it survives snapshots.
  - In dialect 1, `-` and `~` take the rest of the query as their operand
    (up to a `)`; a later `~` starts a clause of its own): `~red apple` is
    an optional `red apple`, and `-red apple` is not (`red apple`), as in
    Redis. Dialects 2 and later are as they were. An optional inside an
    optional scores as it does in Redis. A query that names no `DIALECT` is
    read in the default dialect, which `search-default-dialect` (`CONFIG
    SET`, `CONFIG GET`, the configuration file) or `FT.CONFIG SET
    DEFAULT_DIALECT` sets, 1 unless set.
  - `PHONETIC dm:en`, `dm:fr`, `dm:pt` and `dm:es` (they were accepted and
    changed nothing) index a term `<CODE`, the word's Double Metaphone,
    with each word of `MIN_PHONETIC_TERM_LEN` bytes (3) or more, and a
    query word on such a field is looked for as the word, as its code and
    as its stem: `jon` finds `John`. The codes are Redis's (124,000 words
    compared); a code is no word of the document and is not in its length,
    as in Redis. `$phonetic: false` turns it off for a clause, and `true`
    on a field that is not phonetic is an error.
  - `FT.AGGREGATE` writes the numbers it computes, and the values of NUMERIC
    fields it loads, as Redis does: an integer when the number is one (and
    fits 64 bits), else with 12 significant digits (`1.20376952202`,
    `3.33333333333e-08`, `1e+20`); `inf`, `-inf` and `nan` for the rest,
    under RESP2 and RESP3 alike. That is the reducers (`SUM`, `AVG`, `MIN`,
    `MAX`, `STDDEV`, `QUANTILE`, `FIRST_VALUE`, `TOLIST`), the results of
    `APPLY`, `ADDSCORES`'s `@__score` and a `KNN` distance. The steps of a
    pipeline still work on the double, not on its 12 digits (`APPLY "@x / 3"
    AS y APPLY "@y * 3" AS z` gives `@x` back). Also as in Redis: a division
    by zero is `inf` (or `nan`); `exp`, `to_str` and `to_number` are
    functions; a `QUANTILE` is the value at rank `ceil(q * n)`; `SUM`, `AVG`,
    `MIN` and `MAX` of values that are not numbers are `nan`, `nan`, `inf`
    and `-inf` (and `AVG` is over the values that are numbers); and a
    group's columns come in the order its `GROUPBY` names them. A
    `GROUPBY` by a NUMERIC field still runs as the documents are read
    (#761).
  - Each `FT.AGGREGATE` row holds the distance its document is from the
    query's vector under the name `$YIELD_DISTANCE_AS` gives a
    `VECTOR_RANGE` clause, as Redis does: a number the reducers, `APPLY`,
    `FILTER`, `SORTBY` and `GROUPBY` work on. RedisVL's `SemanticRouter`
    averages it by route. A document's row shows the distances its query
    yields (that name, and a `KNN` clause's `AS` name or its default
    `__<field>_score`) first, before `__score` and the fields `LOAD`
    names, with or without `LOAD`, as Redis does.
  - `SCORER BM25` of a word multiplies the IDF in before it divides, as
    Redis does: the last digit of its scores was one off.

- **A script running beside others under its hash tags is refused
  `MIGRATE` (#340).** A `MIGRATE` holds back writes to the keys it moves
  until they have left, and a script that runs beside others cannot take
  that hold, so it fails with an error, as `KEYS` does in such a script.
  A script that runs alone keeps `MIGRATE` and its hold.
- **A script that reaches its gates during a slot handoff no longer holds
  every other command back while it waits (#340).** A script that runs
  alone holds the command gate alone, and one that met a handoff (or a
  `MIGRATE` of its key) once in the gate waited it out still holding it:
  no other command ran on any thread until the handoff ended. It now
  leaves all its gates to wait, and is then dispatched again from the top,
  so everything checked before the gates (routing, ACL,
  `lua-parallel-scripts`) is checked again. A write waiting the same way
  leaves its share of the gate too, so a transaction or script is not held
  behind it. In a test with the
  destination's `TAKEOVER` held 3 s, a `GET` on another thread waited
  about 2.6 s; it now waits under 1 ms.
  Dispatched again, it is routed with the `ASKING` it came with, and a
  quick script on a hash tag runs beside other scripts, as it would have
  the first time.
- **A command that waits for a script on its hash tag no longer holds up
  its thread (#882).** With `lua-parallel-scripts` on, a client's command
  on a key whose tag a script running beside others held waited on the
  tag's lock on its connection's thread, and every other connection of
  that thread waited with it, whatever keys they used. The command now
  tries the locks of its tags without waiting for a script; when a script
  holds one, or is in line for it, the command takes none of them, and its
  connection waits for the tag's turn asleep, in line with the scripts and
  commands of the tag in the order they came, while the thread serves its
  other connections. What the client pipelined behind the command waits
  with it, and the replies before it are sent first; a command naming keys
  of several tags holds the lock of none of them while it waits, and waits
  in line only on the tags a script is on, so scripts on its other tags go
  on meanwhile (should one of those be busy once it is its turn, it waits
  for that tag too, holding nothing); a client that goes or
  is killed while it waits leaves nothing behind; a blocking command woken
  by the script keeps what it was woken for. The replica's applier and the
  AOF's replay wait in place, as before. An `EXEC`, which takes the
  command gate alone and so waits for every script running beside others,
  waits for them the same way: its connection waits asleep until none
  runs, the replies before it sent and what was pipelined behind it
  waiting behind it, and scripts that come meanwhile wait for it, so a
  stream of them cannot keep it out. It then takes the gate alone and runs
  whole; a `WATCH` is checked inside the gate, a `CLIENT PAUSE` or a slot
  handoff that came while it waited holds or refuses it whole, and a client
  that goes while it waits has nothing run. With a tagged script held for
  800 ms on a `--threads 4` server and one `MULTI`/`SET`/`EXEC` waiting for
  it, none of 16 connections served by the other threads waited for the
  script, on either I/O loop. Measured with a ~2 ms
  tagged script run back to back on one tag, 8 connections reading and
  writing that tag and 16 reading and writing untagged keys (Azure
  D8s_v5, server on 4 vCPUs, memtier on the other 4):

  | | untagged ops/s | untagged p50 / p99 | tagged ops/s | scripts/s |
  |---|---|---|---|---|
  | `--threads 1`, before / after | 10.4k / 9.9k | 2.16 / 2.16 ms, 4.45 / 4.48 ms | 5.8k / 5.4k | 453 / 453 |
  | `--threads 2`, before / after | 12.8k / 90.9k | 0.25 / 0.09 ms, 4.26 / 2.83 ms | 8.2k / 7.8k | 473 / 413 |
  | `--threads 4`, before / after | 16.2k / 110.3k | 0.17 / 0.11 ms, 4.29 / 2.99 ms | 11.7k / 9.6k | 456 / 307 |
  | `--threads 4`, Tokio loop, before / after | 13.9k / 129.8k | 0.26 / 0.11 ms, 4.19 / 0.30 ms | 10.3k / 10.1k | 467 / 334 |

  With one thread the script runs on the thread every connection is
  served by, as before. On io_uring a connection served by the thread
  running the script still waits for it, which is the p99 left. The script
  runs less often with several threads because the thread it runs on now
  serves its other connections between runs, where before they stood
  stalled: its p50 went from 2.1 to 3.2 ms at four threads, the time it
  waits for its thread. Letting the commands queued for a tag take its
  turn together rather than one by one gave the same 315 scripts a
  second, and gave up the order they came in, so they take it one by one.

- **`bind ::` and `bind ::1` start.** The address was joined to the port as
  `:::6379`, which is not one, and the server exited with "invalid socket
  address syntax" (the bus and TLS listeners too); only `[::]` worked. An IPv6
  address is put in brackets now. KiviDB still listens on one address.

- **A node met just before the whole cluster stops is still a member after
  it starts again (#808).** Both ends of a `CLUSTER MEET` save the other
  to `nodes.conf`, synced, before showing it as a member (the receiving
  end before it answers): once the node that ran `CLUSTER MEET` lists the
  new node without `handshake`, a cluster stopped whole, even killed,
  keeps it, and the nodes that had not heard of it yet learn it again by
  gossip. A node also saves its `nodes.conf` at the start of a shutdown
  (`SIGTERM`, `SHUTDOWN`), and waits for that save. A node cannot join by
  heartbeats alone: one no member has in its `nodes.conf` needs a new
  `CLUSTER MEET`, as in Redis. See
  [PERSISTENCE.md](docs/PERSISTENCE.md#the-clusters-nodesconf).

- **`nodes.conf` is synced before it replaces the old one, and a file cut
  short is refused (#808).** A save writes a temporary file beside it
  (`nodes.conf.tmp-<n>`), syncs it, renames it into place and syncs the
  directory, so a crash at any moment leaves the old file or the new one;
  temporary files a crash left are removed at startup. A `nodes.conf` that
  does not end with its `vars` line is refused at startup with the reason
  (`... is unreadable: nodes.conf is incomplete ...`) and left as it is.
  An empty one is refused as empty (`nodes.conf is empty`), unlike Redis,
  which takes it for a new node: delete the file to start a node afresh. A
  save that does not change the topology is skipped only when no other
  save is still on its way to the file. A filesystem that cannot sync a
  directory (`EINVAL`, `ENOTSUP`) is warned of once and does not fail the
  save. The format is unchanged: files 1.2 wrote load, and 1.2 loads the
  files this release writes.

- **A vote is sent once it is saved, and a node met is a member once it is
  saved (#808).** A node whose `nodes.conf` cannot be saved (a full or
  read-only disk) casts no vote in that epoch, makes no node met a member
  and does not answer its MEET; it logs the failure once, as an error,
  until a save works again. The end that sent the MEET tries again, for up
  to two minutes, and again when the other end calls on it within the hour
  after. Nodes met at the same time (`redis-cli --cluster create` has every
  node meet the first) are saved together, in one write. The vote is saved
  off the cluster bus's thread, and a candidate counts a vote for as long
  as its election lives: a voter on a slow disk answers once its vote is
  saved. A replica that wins an election saves its promotion before it
  announces it, waiting for the save up to a second; a promotion not
  saved by then is announced all the same and saved in the background. A
  save waits on two syncs (the file before its rename, the directory
  after); see [PERSISTENCE.md](docs/PERSISTENCE.md#the-clusters-nodesconf)
  for what failover needs of the disk.

- **A node that restarts before its promotion was saved completes it once a
  majority of the masters report it as the owner.** A node restarted before
  the save of its promotion was done completes the promotion from what the
  masters report. A master tells such a node, in its answer to the node's
  heartbeat, which slots it holds it as the owner of, at which config
  epoch, and how many masters own slots in its view (a field that 1.2 nodes
  do not send and do not read). Once a majority of the masters that own
  slots (of the greater of that count and the node's own) say it owns every
  slot of its old master, at a config epoch newer than any it knows for
  those slots, the node takes exactly those slots over at that epoch, saves
  that as a promotion is saved, and serves them with the dataset it has.
  Without the AOF (and no snapshot from a clean shutdown), it serves none of
  them until a replica that holds them has taken over or its replicas have
  answered that they hold nothing either, as a master back without its
  dataset does; with no replica, it serves what it has. A master that voted
  for another replica to replace the node gives no such answer while that
  election may still be won, and votes for no replacement of the node while
  the node may be completing its promotion on its answer: a master answers
  so for three node timeouts at most, and refuses such votes for six at
  most (90 s at the default node timeout). A node that starts
  as a replica begins its first sync once enough of the masters have
  answered that it is not to complete a promotion (with three masters, two
  of them), or one node timeout after it started, whichever is first, and
  not at all if it is to complete one; later syncs do not wait. A master
  that owns those slots at a newer epoch (another replica elected since, a
  `CLUSTER FAILOVER TAKEOVER`) is followed instead. With nodes of
  1.2 among the masters, the majority has to be made of masters of this
  release.

- **`MONITOR` no longer loses lines.** A monitor was fed through a ring of
  4,096 lines shared by all monitors, and one that fell that far behind
  lost what it had not read without a word: with four connections sending
  pipelined commands over four worker threads, a monitor of 1.2.2 missed
  between 43 % and 72 % of them (one connection was not affected). Each
  monitor now has its own queue, held to `client-output-buffer-limit
  normal` as in Redis (no limit by default): past it the monitor is
  disconnected and the server logs `Client id=… closed: it is in MONITOR
  and … bytes behind, over client-output-buffer-limit normal`. Every
  monitor sees one order, each connection's commands in the order it sent
  them, and time stamps in the order of the lines: they no longer go back
  between lines from different threads (only when the system clock is set
  back, as in Redis). What a monitor has not read yet shows in its `omem`
  in `CLIENT LIST`. Arguments are quoted as Redis quotes them: `\n`, `\r`, `\t`,
  `\a` and `\b` by name, not as `\x0a` and the like.

- **`CLIENT UNBLOCK` reaches a client that was woken and is parking
  again.** It could answer 1 for a client blocked in `BLPOP` (or another
  blocking pop) that had just been woken and was parking again, and the
  client then stayed blocked; or answer 0 for it when the pop ahead of it
  ended with nothing. And a blocking pop that ended with nothing (its
  timeout, or `CLIENT UNBLOCK`) woke the next client waiting on its key
  for no reason, which is what opened that window: Redis's unit/pause
  failed on it now and then.

- **Writes made during an HNSW compaction are kept in the rebuilt graph.**
  Writes made while a compaction rebuilds a graph now go to the new graph
  too, from before the copy, and the copy leaves a key a write touched as
  the write left it. Such a write goes through each graph's backlog, as
  any other does, instead of being linked into both graphs inside the
  write.

- **Sorted-set commands read integers as Redis does.** `ZREMRANGEBYRANK
  key x 5` took `x` as 0 and removed members; it now answers `ERR value is
  not an integer or out of range`, before it looks at the key, as Redis
  does. And `+1`, `01` and `-0`, which Redis refuses, were taken as numbers
  by the indexes of `ZRANGE`/`ZREVRANGE`/`ZRANGESTORE`, the counts of
  `ZPOPMIN`/`ZPOPMAX`/`ZRANDMEMBER`/`ZMPOP` (and `LMPOP`), `LIMIT` offsets
  and counts, `ZINTERCARD`'s `LIMIT` and `numkeys`: each now gets Redis's
  error.

- **Integer arguments are read as Redis reads them, across the remaining
  commands.** A count, an index, a time, a database number, a client id
  or a number of keys is read in Redis's strict integer form: `+5`, `007`,
  `-0`, a number with a space round it and `1.0` answer the integer error
  of that argument, and the command does nothing. This covers the expiry
  times of `SET`/`SETEX`/`PSETEX`/`GETEX`/`MSETEX` and of the `EXPIRE` and
  `HEXPIRE` families, `HGETEX`/`HSETEX`/`HGETDEL`/`HPERSIST` and their
  `numfields`, `LCS MINMATCHLEN`, the counts of `LPOP`/`RPOP`/`LREM`/`LPOS`/
  `LMOVEM`/`SPOP`/`SRANDMEMBER`/`SINTERCARD`/`SUNIONCARD`/`SDIFFCARD`/`GEO*`
  `COUNT`, `SELECT`/`MOVE`/`COPY ... DB`/`SWAPDB`, `RESTORE`'s time,
  `IDLETIME` and `FREQ`, `SORT`'s `LIMIT`, `MIGRATE`'s database and timeout,
  the streams commands (`XADD`/`XTRIM` thresholds and `LIMIT`, `COUNT` and
  `BLOCK`, `XCLAIM`/`XAUTOCLAIM`/`XPENDING` idle times and counts,
  `ENTRIESREAD`, `ENTRIESADDED`, `numids`), `WAIT`, `WAITAOF` (which reads
  and checks all three arguments), `CLIENT KILL`/`LIST`/`UNBLOCK`/`PAUSE`/
  `TRACKING`, `REPLICAOF`, `ACL GENPASS`, `LOLWUT`, `SLOWLOG GET`,
  `MEMORY USAGE SAMPLES`, `HOTKEYS START`, the sizes, counts and limits of
  `ARRING`/`ARLASTITEMS`/`ARSCAN`/`ARGREP`, the number of keys of
  `EVAL`/`EVALSHA`/`FCALL`, the
  slots of `CLUSTER ADDSLOTS`/`DELSLOTS`/`SETSLOT` and the port of `CLUSTER
  MEET`, and the settings `CONFIG SET` reads as integers, whose error is
  `argument couldn't be parsed into an integer`. A scan cursor is read as
  Redis's `string2ull` reads it: a non-negative integer in the strict form,
  or what `strtoull` takes (`+0`, `00`, `-0` and ` 0` are cursors, `-1` is
  not). From the AOF and from a master's stream the write commands among
  these (and `INCRBY`, `DECRBY`, `HINCRBY`, `SETBIT`, `BITFIELD`, `ZPOPMIN`/`ZPOPMAX`,
  `ZMPOP`/`LMPOP`, `ZREMRANGEBYRANK`, `ZRANGESTORE`, `ZUNIONSTORE`/`ZINTERSTORE`/
  `ZDIFFSTORE`) read `+5`, `007` and `-0` as
  numbers too, and an `XADD` threshold that is no number trims nothing, so
  that every record already written is applied.

- **Scripts have the Lua 5.1 library functions Redis keeps (#898).**
  `table.getn`, `table.setn`, `table.maxn`, `table.foreach`, `table.foreachi`,
  `math.mod`, `string.gfind` and the global `gcinfo` were missing (scripts run
  on Lua 5.4), so a script that used one failed with `attempt to call a nil
  value`. hibiken/asynq's scripts end with `return table.getn(ids)`: with it
  missing, its scheduled and retry tasks were never moved back to pending, and
  38 of its `internal/rdb` tests failed. They are there in `EVAL`, `EVALSHA`,
  `EVAL_RO` and function libraries, and do what Lua 5.1's do (`table.setn`
  raises `'setn' is obsolete`, as in Redis); they are made when a script
  first names one, so a VM and a script that do not use them cost nothing. A number
  one returns that has an integer value is an integer, so `'n=' ..
  table.maxn(t)` is `n=3`. See [SCRIPTS.md](docs/SCRIPTS.md).

- **`string.format` in scripts is the patched `str_format` itself, with
  no per-call scan (#771).** The 5.1-compatible integer conversions of
  #747 came from a Rust wrapper that read the whole format string on
  every call to decide whether Lua's own `string.format` could take it:
  a script holding twenty `format` calls ran about 6% slower under
  `EVALSHA`. `string.format` is now a copy of Lua 5.4.7's `str_format`
  patched where 5.1 differed — integer conversions take any number and
  convert it through explicit double-to-integer steps that give
  x86-64's answers on every architecture (a real cast of a double out
  of range is undefined behaviour), every conversion accepts the flag
  set 5.1's did and a sixth flag character is the error 5.1 raised —
  compiled by `build.rs` against the headers of the same vendored Lua
  the library builds with. A call costs what a C function call costs,
  and an error now names the argument at fault, which the wrapper
  could not always do.

- **`CLUSTER SLOTS`, `SHARDS` and `NODES` refuse on a standalone, as in
  Redis (#899).** They answered with empty tables, so a client that asks
  a standalone for its slots — rueidis, the Go client behind Centrifugo
  and others — took the empty answer for a cluster's and built a cluster
  client against it. They now reply `ERR This instance has cluster
  support disabled`, as the other cluster-only subcommands do; `CLUSTER
  INFO` still reports `cluster_enabled:0`, and `CLUSTER KEYSLOT` still
  answers.

- **A client seen as no longer blocked has had its blocking command counted (#896).**
  `INFO clients` could show `blocked_clients:0` before `INFO commandstats` had the
  call of a blocking command (`BLPOP`, `XREAD BLOCK`, ...) that had just been
  woken (seen on the io_uring loop under load, rarely on tokio). The client
  now counts as blocked until its call has been counted, still once. A client
  whose wait ended while a `CLIENT PAUSE` held it is counted once, not twice.
- **A shard keeps its id across a failover (#563).** `CLUSTER MYSHARDID`
  answered the master's node id, so a shard's id changed when a replica
  took over. Each node now has a shard id of its own, as in Redis: random
  when it is first known, its master's while it is a replica, kept when a
  replica is promoted, and new after `CLUSTER RESET HARD`. Nodes say their
  own in their heartbeats (a token older nodes skip), and nodes.conf keeps
  it, saved as soon as a node learns a new one. In `CLUSTER SHARDS` a
  failed master without slots is shown in the entry of its shard's master,
  the replica that took over from it; every master that owns slots still
  has an entry of its own.

- **A pipeline sent before its replies are read no longer hangs its
  connection (#865).** A client that sends a whole pipeline and only then
  reads the replies, as redis-py's pipeline does, was still sending when
  its first replies filled the socket; the server, waiting to write them,
  stopped reading it, and neither went on: from about 170,000 `SET`s on
  macOS, and 940,000 under io_uring with Linux's default socket buffers.
  Both I/O loops now read a client while its replies wait, and run what
  they read after them a read's worth at a time; TLS connections, which
  the tokio loop serves under either, are covered as well. What is read
  counts against `client-query-buffer-limit`, and, with the replies
  waiting, against the class's hard `client-output-buffer-limit`: a client
  that never reads is closed there, as Redis closes it once its replies
  reach that limit. The same goes for the replies a blocking command
  writes before it waits; if that write fails, the client is closed at
  once, and what it pipelined after the blocking command is not run.

- **A subscriber with messages unread that sends a pipeline no longer
  hangs its connection under io_uring (#938).** A subscriber's messages
  (and tracking's invalidations) are written by a task of their own, which
  holds the connection's write lock while it waits for the client to make
  room. The connection, with replies of its own to write, waited for that
  lock without reading, so a client that sends a pipeline before it reads
  anything (a subscriber with 6 MB of messages unread sending 1,000,000
  `PING`s) and the server each waited for the other for good, as in #865.
  The loop now reads the client while it waits for the lock too, under
  the same `client-query-buffer-limit` and hard output limit; the flush
  before a blocking command does the same. The tokio loop already read on
  while it waited. With this, the io_uring loop sends a batch of replies
  first without waiting in the kernel; only when the socket is full does it
  write the rest while it reads the client, as since #865, so the next
  request of a client that sends one command at a time is read on the next
  turn, already there, rather than parked in the kernel beforehand.

- **What a waiting client has read ahead and its unparsed buffer are held
  to `client-query-buffer-limit` together (#869).** What a client sent
  while it waited — in a blocking command, held by a pause, in `WAIT`,
  behind replies not yet written — was read ahead bounded by
  `client-query-buffer-limit` on the read-ahead alone; the unread bytes
  it already held in the parse buffer counted nowhere, so the two could
  each reach the limit — about twice it, held — without the client being
  closed. The bound is now the not-yet-run bytes the buffer holds plus
  the read-ahead's unmoved part, and the read-ahead gives its consumed
  prefix back — capacity with it — in steps as it is moved on, rather
  than at the end. What is moved out of the read-ahead is not reserved
  for again either: the buffer is not grown to a request's full length
  while the read-ahead still holds it. The io_uring loop holds the same
  bound.

- **What a waiting client read ahead is replayed out of the allocation it
  was read into.** The read-ahead was moved a read's worth a turn into the
  query buffer, which reserved and doubled its way up while the
  read-ahead's own allocation still held the same bytes — a client kept
  about twice what it held, and at a thousand waiting clients holding a
  megabyte each the difference was hundreds of megabytes of RSS. When the
  buffer has nothing left to run, the read-ahead's vector is now handed to
  it whole and offered on a read's worth a turn, so one allocation carries
  the bytes. The io_uring loop does the same.

- **`CLIENT NO-TOUCH` now keeps the client's reads from counting as a
  use of the keys they find (#566).** The command was accepted and
  answered `OK`, but the flag was never kept: a `NO-TOUCH` client's `GET`
  still marked its key as used, under `key-access-tracking` as under an
  LRU, LFU or LRM `maxmemory-policy`. The flag now lives in the
  connection, copied into each command's `Ctx` — a byte the dispatcher
  reads only while key use is being recorded — and that client's reads
  open no access scope and write nothing after, so nothing marks the keys
  they find. Its writes still count as uses, so a key it makes is born
  used rather than at the start of time, and `TOUCH` still touches, as
  in Redis; `CLIENT LIST` and `CLIENT INFO` show the `T` flag, and
  `RESET` puts the connection back.

- **A replica of 1.2.0 no longer writes a `TS.INCRBY` its own AOF replay
  refuses (#611).** A 1.2.0 master sends a time above `i64::MAX` as the
  negative number it replied, and the replica's re-log kept that tail next
  to the unsigned time of 1.2.1's mark — a record the replica's own replay
  then refused, losing the sample. A `TIMESTAMP` as 1.2.0 sent one is now
  read as the same 64 bits on replay, in an applied command as in a
  `TS.ADD` or `TS.MADD`, so the re-logged record — and any such record an
  earlier 1.2.1 already wrote — replays at the time 1.2.0 kept.

- **`TS.ADD` and `TS.INCRBY` send the time they replied with to replicas
  and the AOF.** `TS.ADD` sends the time of the sample it added as the
  number it replied, as `TS.MADD`, `TS.INCRBY` and `TS.DECRBY` do, in place
  of the time as the client wrote it (`+5`, `007`): the plain number every
  version reads. A time of `-0` is refused by every command that takes a
  sample's time, as RedisTimeSeries and 1.2.0 refuse it. And a
  `TS.INCRBY` or `TS.DECRBY` record written by 1.2.0, which a replica
  applies as 1.2.0 read it, is logged again as 1.2.0 wrote it: the
  replica's AOF, and a backup taken from it, read it as the replica did.

- **A replica continued by a dataset digest keeps the new stream's id as
  its resync point (#402).** A master killed and started again from its
  AOF begins a new stream; a replica that proved its dataset was that
  stream's start (`+DIGEST`, then `+CONTINUE`) was continued but kept the
  dead stream's id — and one that had asked `PSYNC ? -1` kept no resync
  point at all. Promoted, such a replica could not continue its
  siblings; restarted, it asked for a full resync it did not need. The
  point now
  takes the id `+CONTINUE` announces and the place the stream is continued
  from, under the lock a promotion reads it in, and is dropped when the
  node had stopped being a replica before the reply arrived.

- **`INFO` no longer reads over `maxmemory` for a moment while a snapshot is
  prepared (#848).** A snapshot encodes every value that is not a string
  into buffers as it captures the dataset, and counted them as not to be
  evicted for only when it was done, so for that long `used_memory -
  mem_not_counted_for_evict` read high by the size of the encoded
  collections (72 to 173 MB in one soak). Nothing was evicted or refused
  because of it, but monitoring and autoscalers that read `INFO` saw it. The
  buffers are now counted as they are made, and given back as the snapshot
  writes them out; the times to live of the strings it writes are counted
  too. The snapshot's content and its timing are the same.

- **`HRANDFIELD` and `ZRANDMEMBER` no longer copy the whole collection to
  pick a few members (#839).** `HRANDFIELD key count` built a vector of
  every field and one of every index, and `ZRANDMEMBER` collected every
  member, before choosing; one `ZRANDMEMBER` over a million members took
  5.6 ms where Redis 8.10.2 takes 0.05 ms. A hash is now read by position,
  so `HRANDFIELD` costs the count, not the size: with a million fields a
  count of 10 takes 63 us instead of 1,049 us (Redis: 80 us; each figure
  includes about 50 us of client round trip). A sorted set has no index by
  position, so `ZRANDMEMBER` still walks its member table up to the last
  member it picks, without copying anything: over a million members one
  member takes 1.1 ms instead of 5.6 ms and ten take 1.9 ms instead of
  6.4 ms, and the cost still grows with the set until its storage can be
  indexed by position. A count of the collection's size or more now returns
  the whole collection in its order (a hash as `HGETALL` has it, a sorted
  set from the highest score down), as Redis does, instead of in a random
  order; every other sample is in random order, each member as likely as
  any other.

- **`CONFIG GET appendfilename` answers `appendonly.aof`, and `CONFIG SET
  appendfilename appendonly.aof` is accepted (#855).** It answered an empty
  list, and the set was refused although the configuration file takes the
  same value. Any other name is still refused: the log has one name.

- **A master and its replica hold the same dataset digest while entries
  `XNACK` released are pending (#856).** Each node that applied the
  `XNACK` (a replica, an AOF replay) gave a released entry its own internal
  mark for the time it was delivered, and the digest held that mark, so
  `DEBUG DIGEST-VALUE` of the stream differed between a master and its
  replica, and a master killed and started from its AOF no longer matched
  the replica it had: the replica could not be continued and took a full
  sync it did not need. No reply differed (`XPENDING` and `XINFO` showed
  the same) and nothing was lost. The digest now holds the time as it is
  shown, 0 for a released entry. A 1.2.2 node and a new one compute a
  different digest for a dataset with released entries, so a replica of
  one kind of a master of the other that comes back after the master was
  killed takes a full sync (two 1.2.2 nodes already did; it costs a sync,
  not data); the stream, a clean restart and a full sync work as before.

- **`ASKING` before `MULTI` covers the whole transaction on a node
  importing the slot (#698).** It was used up by the first queued command,
  so the next one, or the `EXEC`, was answered `MOVED`, and a transaction
  on a key moving in a reshard could not run. As in Redis, it now lasts
  until `EXEC` or `DISCARD` ends the transaction, and covers every command
  `EXEC` runs. An `EXEC` that is refused (wrong arguments, or denied by
  ACL) ends the transaction too, so it clears it as well. `RESET` clears it,
  as in Redis.

- **A transaction on a slot being moved runs whole or is refused whole
  (#339).** `EXEC` routed its queue, then routed each command again as it
  ran, with the keys the commands before it had made or deleted, so a
  transaction could be left half applied: `DEL {t}b; RENAME {t}a {t}b` on
  the importing node ran the `DEL` and answered the `RENAME` `TRYAGAIN`, and
  `DEL {t}a; SET {t}a v` on the source ran the `DEL` and answered the `SET`
  `ASK`. As in Redis, `EXEC` now routes the queue once, as one command, with
  the keys as they are before any of it runs, and its commands are not
  routed again. A queue whose keys are only partly here is refused whole
  with `-TRYAGAIN`, and one none of whose keys is left on the source with
  `-ASK`, where each command could be routed apart before.

- **`CONFIG GET dbfilename` answers with the snapshot file's name (#846).**
  It answered nothing, so a tool that takes a snapshot over the protocol
  (`SAVE`, then `CONFIG GET dir` and `CONFIG GET dbfilename`) could not find
  the file. It now answers `dump.kdb`, the file the server writes and loads
  whatever `--dbfilename` or the configuration file said, and a pattern such
  as `d*` lists it. The name still cannot be changed: `CONFIG SET
  dbfilename` with another name is refused, as the same setting in the
  configuration file is.

- **Entries `XNACK` released are no longer the entries of a consumer named
  `""` (#833).** A released entry belongs to no consumer, but KiviDB kept
  it under the empty name, so a real consumer named `""` was reported
  as holding them: `XPENDING` with that consumer, `XINFO CONSUMERS`, the
  `XPENDING` summary and a history read of it counted them, and `XGROUP
  DELCONSUMER` deleted them. Released entries are now kept apart, as in
  Redis 8.10.2. A snapshot keeps the two apart (a snapshot from an
  earlier release still reads as it did, and tells them apart by the
  delivery time `XNACK` gives), and an earlier release reads a new
  snapshot as it read the old one. For that, `XCLAIM` for a consumer named
  `""` with a `TIME` before 2004 (or an `IDLE` reaching back that far)
  records that point in time instead.

- **Under an `allkeys-*` policy a write is no longer refused with OOM while
  eviction is working (#520).** Two things refused one. Eviction stopped
  once it had evicted about 1 MB of keys with memory use no lower (the
  guard against evicting keys a snapshot still holds, #284), and with many
  clients writing at once the other threads' writes kept memory use as high
  while every key evicted was freed: the guard now asks what the evicting
  thread itself gave back (what it freed, and what it counted as held by a
  snapshot), and stops only when that is under a quarter of what it
  evicted. And a write that found nothing left to evict while another
  thread was still freeing a large collection it had evicted was refused.
  Under an `allkeys-*` policy only, such a write is now let through when
  the collections being freed at that moment (reckoned low: 32 bytes an
  element) bring memory use under `maxmemory` by themselves; otherwise, and
  under every `volatile-*` policy, it is refused as before. That lets
  memory go over the limit by at most the bytes reckoned as being freed
  and one command per thread, until the next write evicts the keys let in;
  nothing waits. On a 4-vCPU VM (master and replica with
  AOF, memtier `SET`/`GET` pipelined and not, `HSET`/`HEXPIRE`, lists,
  sets and sorted sets, `maxmemory 512mb`, ~53M writes in ten minutes),
  master refused 2 writes under `allkeys-lfu` and 3 under `allkeys-lru`,
  the fix none; memory use was never over the limit by more than 0.23 MB
  for 100 ms or longer (master: 0.18 MB). Keys that only a snapshot holds are
  still not evicted for nothing. The soak is
  `benchmarks/1.3.0/eviction-soak/soak.sh`.

- **`SHUTDOWN` that goes ahead answers nothing, as Redis does, and one that
  fails answers an error and keeps the server running (#429).** It
  answered `+OK` and then closed the connection, so redis-py's
  `shutdown()`, which takes any reply for a failure, raised "SHUTDOWN seems
  to have failed" on every successful shutdown. The connection now stays
  silent until the process exits, after the final save, and replies that
  were owed before the `SHUTDOWN` (a pipelined `SET`) are sent first.
  If the final save cannot be written, `SHUTDOWN` answers `-ERR Errors
  trying to SHUTDOWN. Check logs.` and the server runs on: the shutdown's
  own pause is lifted, and a pause in force before it (`CLIENT PAUSE`, a
  failover's or a slot migration's hold of writes) stays. `SHUTDOWN FORCE`,
  and a signal, still end the process with status 1. `SHUTDOWN ABORT`
  cancels a shutdown that is waiting for lagging replicas, and answers
  `-ERR No shutdown in progress.` when there is none, where it answered
  `+OK`; a signal that came meanwhile still shuts the server down
  afterwards, with its final save. `SHUTDOWN NOSAVE` now waits for lagging
  replicas too, as in Redis, for at most `shutdown-timeout` (`NOW` skips
  the wait), and writes and syncs the AOF before the process exits. While a
  script has run past `lua-time-limit`, `SHUTDOWN NOSAVE` still ends the
  process without waiting for the script, and a `SHUTDOWN` that would save
  is answered `BUSY`, as in Redis, where it waited for the script for ever.
  An unknown or conflicting modifier is `-ERR syntax error`, as in Redis.
  Two differences from Redis remain: every client,
  readers included, is paused while the shutdown waits for the replicas,
  where Redis pauses writes only, and a SIGTERM whose final save fails
  ends the process with status 1, where Redis keeps running.

- **`ON_TIMEOUT return-strict` is accepted and `FT.SEARCH` / `FT.AGGREGATE`
  reply with what was found, as Redis does (#781).** Redis spells the
  policy `return-strict` (hyphen). This build only took `return_strict`
  (underscore) and treated it as `fail`: a query cut short was an error
  instead of a partial reply and a RESP3 warning. Both spellings are
  taken (`FT.CONFIG SET ON_TIMEOUT`, `CONFIG SET search-on-timeout`, the
  config file). `return-strict` and `return_strict` now match `return`
  for `FT.SEARCH` and `FT.AGGREGATE`; only `fail` is an error.
  `FT.HYBRID` is unchanged (#779): Redis already answers it under
  `return-strict` with what was found.

- **A vararg function in a script has Lua 5.1's implicit `arg` (#820).**
  Redis builds its Lua with `LUA_COMPAT_VARARG`, so `function f(...)
  for _, v in ipairs(arg) do ... end end` runs there; here it failed with
  "Script attempted to access nonexistent global variable 'arg'" (older
  scripts and sidekiq-unique-jobs' test fixtures use it). A vararg function
  whose text says `arg` now starts with the local Lua 5.1 makes: the table
  of its extra arguments with their count in `n`, or `nil` when its body
  uses `...` itself, as in Redis. It is added once, when the script or
  library is compiled, on the line of the function's parameters; a script
  that does not say `arg` in a vararg function is compiled unchanged, and
  no call does any more than it did.
- **`SSCAN`, `HSCAN` and `ZSCAN` on a key that is not there are an empty
  scan whatever follows the cursor, and read their options as Redis does
  (#820).** `ZSCAN key 0 MATCH * COUNT 0` on a missing key answered `ERR
  syntax error`, so sidekiq-unique-jobs, which sizes its `ZSCAN` by `ZCARD`,
  failed on an empty digest set. The commands now read the cursor, look the
  key up (missing: `0` and an empty list; another type: `WRONGTYPE`) and only
  then read the options, one after another, the first fault being the one
  reported. `COUNT` is read as Redis reads an integer, so `+3`, `03` and
  `-0` are "not an integer" now, not taken. `NOVALUES` in `SCAN`, `SSCAN`
  and `ZSCAN` answers `NOVALUES option can only be used in HSCAN`. On a key
  that is there, `COUNT 0` is still a syntax error in all four commands, as
  in Redis 8.10.2 and 8.10.3. Lua's implicit `arg` table in vararg functions
  is not part of this fix; it comes with the move to Lua 5.1 (#756) and is
  listed in docs/SCRIPTS.md.

- **A consumer's history read of a pending entry that is gone from the
  stream no longer makes its replicas and the AOF drop the entry (#737).**
  `XREADGROUP ... STREAMS key 0` reports an entry removed by `XDEL`, `XTRIM`
  or `MAXLEN` as `[id, nil]` and keeps it pending, but counted it as a
  delivery and sent that as an `XCLAIM`, which removes an entry that is gone.
  The primary kept it while its replicas and an AOF replay dropped it, so
  `XPENDING` changed after a failover or a restart. Such an entry is now
  left as it was: still pending, its delivery count and time unchanged, and
  nothing sent, as in Redis 8.10.2. `XCLAIM` and `XAUTOCLAIM` drop it, on
  every copy.

- **A script that writes nothing, a `SELECT` and `SCRIPT LOAD` no longer
  move the master's replication offset (#705).** A read-only script that
  ran `SELECT`, and every `SELECT` a client sent, added a `SELECT n` to the
  replication stream and the AOF (23 bytes each), and `SCRIPT LOAD` and
  `SCRIPT FLUSH` added the command itself; in Redis 8.10 `master_repl_offset`
  stays where it is for all of them. A write already carries the `SELECT`
  it needs, so nothing is lost: scripts that write in several databases,
  also in a transaction, reach the replica and the AOF in the same databases
  as before. One difference you can see: a script loaded on the master is
  no longer loaded on its replicas, as in Redis since 7.0, so a client that
  runs `EVALSHA` there gets `NOSCRIPT` and loads the script, which is what
  clients do for Redis. A script's writes always reached a replica as the
  commands it made, never as `EVALSHA`, so a replica did not need it.

- **A time series keeps its labels in the order they were given
  (#612).** They were held in a hash map, whose order differs from one
  process to the next, so `TS.INFO` and `WITHLABELS` showed the pairs in an
  order of the server's own choosing, and a replica after a full sync, a
  restart, a `DUMP` and `RESTORE`, or a slot migration showed them in
  another: `DEBUG DIGEST-VALUE` of the same series then differed between
  nodes. As in RedisTimeSeries, `TS.INFO`, `TS.MGET`, `TS.MRANGE` and
  `TS.MREVRANGE` give them as given (the last two sorted them by name).
  Nothing in a snapshot, a `DUMP` payload or the append-only file changes:
  they were written as a list of pairs, and are read in the order written,
  so files move between this release and 1.2.x either way.

- **A replica promoted after its master died part way through a slot
  import deletes what the import brought, and an import sent again no
  longer brings back keys the source deleted (#741).** The keys a
  `CLUSTER MIGRATION IMPORT` had already brought stayed on the promoted
  replica for good, in slots it does not own, and when the import was sent
  again they were kept beside what it brought, so a key the source had
  deleted in between was served again. A master now tells the replicas
  that ask for it which imports it has under way, and which of their
  slots it held keys of before each began (`REPLCONF capa slot-imports`,
  then `KIVIDB.IMPORTS`, which is not part of the stream: no offset,
  backlog, AOF or snapshot has it, and a replica of an earlier release is
  never sent it). Promoted, the replica deletes what the import brought,
  and keeps every key that was there before: only once the slot's owner,
  asked before each batch, says it owns the slot and is not moving it, and
  never on a replica. Meanwhile an import of those slots is refused, and
  `INFO cluster` reports `cluster_import_cleanup_slots`. A replica that
  did not see the import begin (attached or restarted part way) knows
  only which slots had keys before, and keeps all of theirs. A slot that
  comes to the promoted node meanwhile is left out of the cleanup for good,
  and `CLUSTER RESET` forgets the imports. A replica or master of an
  earlier release behaves as before: `CLUSTER ORPHANSLOTS` lists the keys.

- **`BRPOP` across many keys keeps up with many blocked clients (#758).**
  A client blocked on 270 queues raced 270 receivers, each with a task and
  a timer of its own, and every wait, wake-up and timeout walked a sorted
  line of every client on each of those keys; a client that timed out also
  woke the next client in every one of its lines, for nothing. Each client
  now waits on one receiver with one timer, a key's line is an ordered map,
  and a client that leaves passes its turn on only where it had one. On a
  D4s_v5 with 200 jobs pushed every 0.1 s, 1,000 workers x 270 queues get
  1,934 jobs/s (1.2.2: 380, Redis 8.10.2: 1,567) and 4,000 workers 1,924
  (1.2.2: 8, Redis: 950), with the same FIFO order per key; the suite is
  `benchmarks/1.3.0/regressions/suites/15-brpop-many-keys.py`.
  Also, a client unblocked with `CLIENT UNBLOCK … ERROR` just as an element
  arrived on its key no longer pops it and then answers `-UNBLOCKED` in its
  place, losing it: it takes nothing, as in Redis.
  And a blocking command inside `MULTI` or a script no longer stands in
  line while it looks: a push landing then could wake it instead of the
  client blocked behind it, which then stayed blocked with the element
  there.

- **`INFO commandstats` counts `WAIT` and `WAITAOF`, and times the commands
  the connection answers itself (#388).** `WATCH`, `UNWATCH`, `HELLO`,
  `DISCARD`, `RESET` and `AUTH` were counted with 0 microseconds; they, and
  now `WAIT` and `WAITAOF`, report the time they took. For the two, as in
  Redis, that is the work of the call and not the time the client was
  blocked, so `usec_per_call` stays in microseconds however long a `WAIT`
  waits. Inside `MULTI` they are counted once, when `EXEC` runs them.
  Thanks to @matheussilvano.

- **`HELLO` says `mode: cluster` on a node in cluster mode (#502).** It said
  `standalone` on every node, so a client that reads it to decide whether to
  route by slot took a cluster for a single node. On a replica `role` is now
  `replica`, as in Redis (`ROLE` and `INFO` still say `slave`), and the
  fallback `HELLO` in the command table has the `id` field and the
  connection's protocol too. Thanks to @matheussilvano.

- **What a client reads after a push that woke a blocked client includes
  that client's pop (#42).** The woken client was answered on its own
  task, so its `BLPOP` could land after the `LPUSH` that woke it had
  replied: `INFO` or `LLEN` sent right behind the push could see one change
  fewer and the element still there, which made Redis's `BLPOP/BLMOVE
  should increase dirty` and `Circular BRPOPLPUSH` fail now and then. Now
  a command that reads runs only once the clients woken by the commands
  before it on the same connection have looked at their keys, for a chain
  of them too (waiting at most 100 ms for a client that cannot look at
  once: paused, killed), so what a client reads after its own push is what
  Redis shows. Writes and replies are not held: a producer pipelining
  pushes to queues with blocked workers keeps its rate (holding replies
  until the workers had popped cost 30-40 % of the jobs per second in
  suite 15). What still differs from Redis, as it did before: a write
  pipelined right behind the push that woke a client acts on the list
  before that client's pop. A second push's reply may count the element
  the woken client has yet to take; `LPUSHX` or `LSET` find the list
  there; `LPOP`, `LMOVE`, `LTRIM`, `DEL` or `RENAME` may take the element
  first, and the client then waits on. Nothing is lost or delivered
  twice, and a replica applies the same order. In builds with Lua, a
  push made by a script is not waited for by the reads that follow it.
  Thanks to @willgitdata for the fix.

- **A tiny non-zero blocking timeout waits 1 ms and replies nil, as in Redis
  (#704).** `BLPOP key 1e-343` read the timeout as 0 and waited for ever,
  then, for a while, was refused. Like Redis, which reads a `long double`,
  every blocking list and sorted-set command now waits 1 ms on a positive
  decimal timeout that is too small for a double but not for a `long double`
  (down to about `1.8e-4951`); a decimal text no `long double` holds
  (`1e-5000`, `1e5000`) is "not a float or out of range", `inf` and `2e308`
  are "out of range", and `0` still waits for ever. Two deliberate
  differences: a negative timeout of any size is refused with "timeout is
  negative" (Redis 8.10.2 waits for ever on `-1e-343`), and a hexadecimal
  float too small or too large for a double is "not a float" (Redis: 1 ms,
  or "out of range"). Thanks to @francoXwrld for the fix.

- **`KEYS` with a pattern that matches few keys is no longer slower than in
  1.2.2 (#789).** `KEYS` matched each key in place through the general glob
  matcher, about 136 instructions a key for `user:99*`, and was 5-15 %
  slower than 1.2.2 although it no longer copies every key. It now makes
  the pattern ready once, as `SCAN` does, so `prefix:*`, `*suffix` and
  `*part*` are told by comparing bytes (most keys by their first or last
  byte alone), and writes the keys that match straight into the reply.
  Over 2,000,000 keys, `KEYS user:99*` went from 144 ms (1.2.2: 137 ms) to
  83 ms on both I/O models, and `KEYS *:1999` from 309 ms to 59 ms.
  `SCAN`, `HSCAN`, `SSCAN` and `ZSCAN` use the same comparison, now
  inlined.

- **`Q8` and `BIN` vector sets search and load at full speed on x86-64
  (#793).** The int8 dot product, the Hamming distance and quantizing
  compiled for the baseline x86-64 target, which has no SSE4.1 or POPCNT, so
  a `Q8` `VSIM` was slower than an f32 one there. They now pick AVX-512BW or
  AVX2 and POPCNT at run time, once, as the f32 kernels already did; release
  binaries still run on any x86-64, arm64 is unchanged, and stored vectors and
  scores are the same bits as before. Measured on x86-64 Azure D4s_v5 (768
  dimensions, 10,000 vectors, 8 clients): `Q8` `VSIM` 910 -> 2,621 q/s
  (f32: 699; v1.2.2: 686; Redis 8.10.2 Q8 with HNSW: 6,960), `BIN` 3,704 ->
  4,963 q/s, and `VADD ... Q8` 51.6k -> 61.4k a second, the f32 rate.

- **`DUMP`/`RESTORE`, `MIGRATE` and slot migration of vector sets and time
  series work between KiviDB nodes, and the docs no longer say they don't
  (#722).** Payloads are a one-entry snapshot image: Redis can't read
  them, and KiviDB doesn't read Redis's for these two types. A vector set
  moves whole, every quantization included, except that, as through a
  snapshot, a `NOQUANT` set's explicit choice isn't kept (so a 1.2 node
  still restores it during a rolling upgrade; the set then accepts a
  `VADD` with any quantization option). A time series moves with its
  samples, labels, retention, chunk size and duplicate policy, but not its
  compaction rules: an atomic slot migration (`CLUSTER MIGRATION`)
  recreates them on the new owner, while `DUMP`/`RESTORE`, `MIGRATE` and
  `MIGRATE`-based resharding (`redis-cli --cluster reshard`) drop them, so
  run `TS.CREATERULE` again afterwards.

- **An atomic slot migration and `CLUSTER SETSLOT` no longer take the same
  slot at once (#755).** `CLUSTER MIGRATION IMPORT` ran on a slot in
  `IMPORTING` or `MIGRATING` state, and `SETSLOT IMPORTING` was taken on a
  slot being imported: keys that `MIGRATE` or `ASKING` clients wrote
  meanwhile counted as the import's, and if it then failed it deleted them,
  maybe the only copy. Now, as in Redis, an atomic migration refuses a slot
  in a legacy migration on either side (`all slot states must be STABLE`),
  and every form of `SETSLOT` refuses a slot an atomic migration to or from
  this node is moving until it has ended (a canceled one once it has
  cleaned up).

- **`FT.HYBRID` takes `SCORER` and answers as Redis 8.10 does, so RedisVL's
  `HybridQuery` works (#767).** Every `HybridQuery` sends `SCORER BM25STD`
  in the `SEARCH` clause, and KiviDB refused it (`unknown FT.HYBRID token
  'SCORER'`); its reply, a count then keys and fields, was not Redis's
  either, so redis-py could not have read it. The scorer now ranks the text
  side as it does in `FT.SEARCH` (an unknown name, or one not in capitals:
  `No such scorer`), and the reply is Redis's: `total_results`, `results`
  (`__key` and `__score`, or the fields `LOAD`ed, with the
  `YIELD_SCORE_AS` names), `warnings` and `execution_time`, a map under
  RESP3. `FILTER` in the `VSIM` clause now limits the vector side, `RANGE`,
  `TIMEOUT` and `FORMAT` are taken, `LINEAR` fuses the scores themselves
  (defaults `ALPHA 0.3 BETA 0.7`) where it fused them min-max scaled, and
  errors carry Redis's codes. The RedisVL harness passes 67 of 67 checks.

- **`client-output-buffer-limit` is in effect, as in Redis (#774).**
  `CONFIG SET client-output-buffer-limit "pubsub 0 0 0"` was taken and read
  back, but subscribers were still dropped at 32 MB, so a 45 MB message
  never arrived. The `normal`, `pubsub` and `replica` (`slave`) classes now
  hold to their hard limit, and to their soft limit for more than its
  seconds, with Redis's syntax, units, error messages and `CONFIG REWRITE`
  lines; `CONFIG GET` always gives all three, the defaults until
  changed. `PUBLISH` counts a subscriber that its message takes over the
  limit, as Redis does, `CLIENT LIST` shows what waits for a client as
  `omem`, and `INFO` has `client_output_buffer_limit_disconnections`. A
  replica's hard limit is `repl-replica-max-backlog-bytes` under another
  name, which now takes 0 for no limit (that lifts
  `repl-replica-sync-max-backlog-bytes` too). Unlike Redis, a replica has
  no soft limit by default (`slave 268435456 0 0`, where Redis has 64 MB
  for 60 seconds), so that a burst a replica came through before does not
  become a full resync; one that is set holds only once the replica's queue
  has been under it after a full sync or partial resync. A redis.conf line
  `client-output-buffer-limit replica 256mb 64mb 60` now takes effect: it
  sets the hard limit back to 256 MB if `repl-replica-max-backlog-bytes`
  was raised earlier in the file (the last line wins), and turns that soft
  limit on. A client's replies are held to the limits after each reply,
  not once for all that one read brought (#893): a pipeline of large
  replies (`LRANGE`, `SMEMBERS`, `KEYS`, `GET` of a large value) is cut
  before the command after the reply that takes the client to its hard
  limit, as Redis closes it at the limit and one reply. What ran before is
  applied, in the AOF and on replicas; a transaction or a script is one
  command and runs whole; the soft limit still lets a pipeline run. The
  check is made only once a turn's replies have grown to room for the
  smallest limit, so a pipeline of small replies pays nothing for it. How
  much one read brings no longer matters to the limit.

- **`FT.AGGREGATE`, `FT.SEARCH` and `FT.HYBRID` check the counts in their
  clauses as Redis does.** A count of `LOAD`, `GROUPBY`, `REDUCE`, `SORTBY`,
  `PARAMS` or `SUMMARIZE FIELDS` larger than the arguments after it, or not a
  number Redis takes, is refused with Redis 8.10's error, and so are a
  `SORTBY ... MAX`, a `LIMIT` or a `WITHCURSOR COUNT`/`MAXIDLE` that is not
  one.

- **`string.format('%d', x)` in a script takes an `x` with a fraction, as
  Redis does (#747).** Scripts run on Lua 5.4, which failed with "number has
  no integer representation" where Redis's Lua 5.1 cuts the number toward
  zero: `string.format("%d%03d", t[1], t[2] / 1000)`, which
  affinidi-messaging-mediator uses to store every message, failed. All of
  `%d %i %o %u %x %X %c` now take such numbers in scripts and function
  libraries, with Redis's results for flags, widths and numbers out of
  range. Numbers also leave a script as on Redis: `1e20` is passed to a
  command as `1e+20`, a reply out of the integer range is
  `-9223372036854775808` (it was `9223372036854775807`), `cjson` writes floats
  with 14 significant digits and `10 / 2` as `5`, and `cmsgpack` packs `10 / 2` as
  an integer and `1.5` as a 32-bit float. The docs now say scripts run on
  Lua 5.4 and list what differs from Redis, with workarounds
  ([SCRIPTS.md](docs/SCRIPTS.md)). The check costs 201 to 368 more
  instructions per `string.format` call (callgrind, 200,000 calls in one
  `EVAL`): `EVALSHA` of a script of 20 `string.format` calls went from
  60.0k to 57.4k requests a second (-4.4%, `redis-benchmark -c 50`, Azure
  D4s_v5). A script with no `string.format` call measured 84k and 80k a
  second, within that VM's run-to-run noise.

- **Memory freed by a large delete goes back to the system once the server
  is idle (#753).** Deleting a hash of 3M fields left `used_memory` at
  1.4 MB but RSS at 200 MiB, and deleting 1M fields with `HDEL` left
  78 MiB: the free pages stayed in the system allocator until a `MEMORY
  PURGE`. A background thread now gives them back once what is allocated
  has fallen by 32 MiB and by an eighth, and the server has served fewer
  than 100 commands in the last second; RSS falls to 17 MiB in both cases.
  A busy server is not trimmed, since a trim can hold up its threads for
  tens of milliseconds: `MEMORY PURGE` gives the memory back on demand.
  `INFO memory` has `allocator_trims` and `allocator_trims_skipped_busy`;
  `allocator-give-back no` turns it off. Linux builds on glibc only.
  Measured on an Azure D4s_v5 (glibc 2.39), with the server idle after the
  delete: RSS is at 16.9 MiB 1.5 s after the 3M-field `DEL` and 16.8 MiB
  after the `HDEL`s. Redis 8.10.2 on the same VM went from 75.8 to
  62.7 MiB over about 10 s, and from 39.1 to 13.5 MiB over about 7 s.

- **A shard's table grows without holding up other clients (#752).** A
  full table grew in one step, every key hashed again with the shard
  locked: 18 ms for a shard of 230,000 keys, 37 ms for 460,000, and the
  shards, filling evenly, grew at about the same time. While 8 million keys
  were written, a `PING` on another connection waited up to 141 ms on the
  Tokio I/O model (Redis 8.10.2: 17 ms), and 160 ms at 17.5 million keys
  with a time to live. A large table now grows as Redis's do: a new table
  twice the size takes the new keys, each write to the shard moves 16 of
  the old one's over, and the expiry thread finishes a growth that writes
  have stopped moving on. The expiry thread's sweep of the keys with a time
  to live, every 20 s, now hands the shard to a waiting writer between its
  turns instead of taking it back first. The longest `PING` is now 21 ms
  at 8 million keys and 20-24 ms at 17.5 million (Redis: 17-18 ms).
  Measured on an Azure D4s_v5 with the issue's harness: pipelines of 2,000
  `SET`s of 16-byte values from redis-py, and a `PING` every millisecond on
  another connection. Loading takes the same time.

- **An atomic slot import that does not complete keeps the keys the node
  held of those slots before it (#745).** A canceled, failed or timed-out
  `CLUSTER MIGRATION IMPORT` deleted every key of its slots on the
  importing node, the orphans it held before the import with them (#517),
  which may be the only copy. The node now notes those keys before it asks
  the source for anything and deletes only the keys the import brought. A
  restart part way, or more than a million keys (or 64 MiB of names) held
  before, leaves every key of a slot it held keys of before, which
  `CLUSTER ORPHANSLOTS` lists and `CLUSTER DROPORPHANS` cleans up. If the
  slot is given to the node while that cleanup runs, the brought keys it
  has not reached stay, as live data of the slot.

- **A long `KEYS`, `SCAN` or `DEL` of a big value no longer holds up every
  other connection on the Tokio I/O model (#754).** The Tokio worker that
  got such a command was often the one waiting on the sockets for everyone,
  so a `PING` on another connection waited for the whole command: up to
  134 ms behind a `KEYS` over 2M keys, 256 ms behind a `SCAN … COUNT
  2000000` and 137 ms behind the `DEL` of a 3M-field hash, on an Azure
  D4s_v5. It now waits 0.1 ms; the commands take the same time. (Redis
  8.10.2, on one thread, held every connection for 202 to 471 ms in the same
  runs.) That work now runs with the worker's other
  connections handed to another thread, and `KEYS` and `SCAN` copy only the
  keys that match. `DEL` now follows `lazyfree-lazy-user-del`: with `yes` it
  frees a big value in the background as `UNLINK` does, and a config file
  setting it no longer warns that it has no effect; the default stays `no`.
  On io_uring, see the next entry (#762). In a build with Lua and
  `lua-parallel-scripts yes`, `KEYS` and `SCAN` still run alone, as before,
  so as not to see a script part-way through.

- **A long command no longer holds up the other connections of its io_uring
  thread (#762).** On io_uring each worker thread serves its own
  connections, and a long command used to stall every other connection of
  its thread for as long (with one worker thread, a `PING`, `GET` or `SET`
  waited 74 ms behind a `KEYS` over 2M keys, 126 ms behind a `DEL` of a
  3M-field hash). Now these commands, once they are long, stop before they
  have done anything and run again on a small pool of threads: `KEYS` when
  the database holds 65,536 keys or more, `SCAN` when its `COUNT` and the
  database are both that large, and `HGETALL`, `SMEMBERS`, `LRANGE` and
  `SORT` without `STORE` over 65,536 elements or more. The free of a big
  value after `DEL` (one key or several) runs there too, after the key is
  deleted and the deletion propagated; until it is freed, the value is not
  counted against `maxmemory`. The connection waits for that work before it
  writes the reply or reads its next command, so its replies stay in order,
  a client that has shut its side for writing still gets every reply, and
  its thread serves the others meanwhile: a `PING`, `GET` or `SET` on that
  thread waits at most about 1 ms behind those `KEYS`, `SCAN` and `DEL`. The
  locks stay with the work: a command run on the pool holds the command gate
  shared, and `HGETALL`, `SMEMBERS`, `LRANGE` and `SORT` hold their key's
  shard for reading while they build the reply. A write to a key of that
  shard waits for them, and so does its thread: behind an `HGETALL` of 1M
  fields, the worst `PING`, `GET` and `SET` on the thread was 6-10 ms on the
  pool, against 39 ms with the `HGETALL` run on the thread itself (suite
  04's one-thread configuration, a Standard_D8s_v5), what a `SET` that lands
  in that shard (one in 64 on 8 CPUs) waits and the thread's own handling of
  the 1M-field reply, which were not told apart. A command that takes the
  command gate alone (`EXEC`, a script run alone, a `DEL` of several keys)
  waits for a `KEYS` or `SCAN` run on the pool the same way. Inside
  `MULTI`/`EXEC`, a script, or a command that takes the command gate alone,
  the work runs where it is, as before; `HGETALL`, `SMEMBERS`, `LRANGE` and
  `SORT` also do in cluster mode. `INFO commandstats` and `LATENCY` time the
  run on the pool. A `DEL` whose free waits is timed for `LATENCY` by its
  own time, and counted in `INFO commandstats` with the free; the slow log
  has the whole wait. Invalidation messages produced while a command waits
  are delivered to that client before its reply. On Tokio, `HGETALL`,
  `SMEMBERS`, `LRANGE` and the sort of `SORT` over that many elements now
  run as other long work does (#754), and a `DEL` frees a big value after
  the command, out of its gates: a `DEL` of several keys no longer holds the
  command gate alone while it frees. A `SET` over a big value still frees it
  in place, on both I/O models.

- **`SINTER` of a big set with a small one costs the small set's size, not
  the big one's (#759).** `SINTER`, `SINTERSTORE`, `SINTERCARD`, `SDIFF`,
  `SDIFFSTORE` and `SUNION` copied every set they named out of the store
  before working on the copies. They now read the sets in place, an
  intersection walks the smallest set and looks its members up in the
  others, a difference walks only the first set, and `SINTERCARD` stops at
  its `LIMIT`. `SINTER` of a 20M-member set with a 4,096-member one went
  from 2,573 ms to 2.3 ms (Redis 8.10.2: 4.8 ms), and `SINTERCARD` of the
  two from 2,568 ms to 0.30 ms (Redis: 1.9 ms); at 1M members, 95.8 ms to
  2.3 ms (Redis: 2.6 ms). `SUNION` reads one set at a time, so an `SADD`
  to the small set no longer waits for a union with a big one (worst 0.5 ms
  against 363 ms during `SUNION` of 1M and 4,096 members). Replies are the
  same as before.

- **A full `SCAN … MATCH` over a large keyspace no longer trails Redis
  (#751).** Each call hashed every key of the shard it was in to find its
  page, visiting each key's entry, and matched each key byte by byte
  through the general glob matcher. A call now finds its page from the hash
  fragment each table slot already keeps, and reads only the entries of
  that page; patterns such as `prefix:*`, `*suffix` and `*part*` are
  matched by comparing bytes. A full `SCAN 0 MATCH schedule:* COUNT 1000`
  over 2,002,000 keys went from 1.33 s to 0.48 s (Redis 8.10.2:
  0.53 s), and one without `MATCH` from 3.09 s to 1.93 s (Redis: 2.04 s),
  on an Azure D4s_v5 with redis-py on the same VM, median of three full
  iterations.
  `HSCAN`, `SSCAN` and `ZSCAN` match patterns the same way. A `SCAN`
  cursor is now valid only on the server that gave it, until it restarts,
  as in Redis: one from before a restart, a failover or another replica
  ends the iteration or skips keys, rather than resuming it.

- **A master reports the keys it holds of slots it does not serve, and
  `CLUSTER DROPORPHANS` deletes them (#517).** A replica promoted after its
  master crashed right after a `CLUSTER MIGRATION IMPORT` handover kept the
  keys of the slots that had moved away for good: never served (`-MOVED`),
  but in memory, `DBSIZE`, `SCAN`, `INFO keyspace`, snapshots and full
  syncs. Such a node now logs a warning (at startup, after a promotion, and
  after the slots it serves change), reports them in `INFO cluster`
  (`cluster_orphan_slots`, `cluster_orphan_keys`), and lists them with
  their owners in `CLUSTER ORPHANSLOTS`. Nothing deletes them on its own:
  once their owner is known to hold the slots' data, `CLUSTER DROPORPHANS
  [SLOT slot ... | SLOTSRANGE start end ...]` deletes them in the
  background through the write path, so replicas and the AOF follow. It
  refuses on a replica, for a slot this node owns, imports or migrates,
  while a slot migration or handover of the slot is under way, and unless
  the slot's owner is another master this node sees as up. As this node's
  slot table can be out of date and a key here can be its only copy, it
  asks each owner directly whether it owns the slot and is not moving it,
  then, batch by batch, which of the keys it has, and deletes only those;
  the others are kept and reported (`CLUSTER DROPORPHANS STATUS`). A slot
  that comes to the node while it runs keeps every key it still has.
- **A master refuses its vote to a replica that claims slots it knows a
  newer owner of (#524).** A replica that had not heard that its master
  handed slots over in an atomic slot migration, or lost them in a
  failover, could be elected by the other masters without the source's or
  the destination's vote, with five or more masters. Promoted, it claimed
  the slots at the election's epoch, newer than their owner's, and the
  owner's acknowledged writes to them were lost. An automatic failover's
  vote request now carries the slots the candidate would take over, at its
  master's config epoch, and a master that knows a newer owner of one
  refuses, as Redis does for automatic failovers. The claims travel in the
  request's fifth field, which earlier versions accept and read past, so
  votes go on working through a rolling upgrade, and only upgraded masters
  refuse. Unlike Redis, a manual failover (`CLUSTER FAILOVER`, with or
  without `FORCE`) is not checked: its request carries no claims, so a
  manual failover of a replica that has not yet heard of a handover (about
  one heartbeat) can still take the moved slots. Run it once the replica
  shows the new owner in `CLUSTER NODES`. A request from an earlier version
  is decided as before.

- **Consumer-group commands about one consumer no longer walk the whole
  pending list (#637).** `XINFO CONSUMERS` counted each consumer's pending
  entries by reading every pending entry of the group, once per consumer,
  and the `XPENDING` summary, `XPENDING` for one consumer and `XREADGROUP`
  of a consumer's own history each read the whole list too: with 200,000
  entries pending across 50 consumers, `XINFO CONSUMERS` took 82 ms and
  stalled every other client on its thread meanwhile. A group now also keeps
  each consumer's pending IDs, so these answer from that consumer's entries
  alone, in well under a millisecond: `XINFO CONSUMERS` in 0.059 ms instead
  of 82 ms, and `XADD`s to a stream whose consumers were polled every
  50 ms went from 38,820 to 104,384 a second (Azure D4s_v5, the server on
  two cores). The index is rebuilt as a group is loaded, so the snapshot
  format is unchanged, and it adds 7 bytes of `used_memory` per pending
  entry (122 to 129) and 10 of RSS (144 to 154). `XPENDING` for a consumer whose name is not UTF-8 now lists
  only that consumer's entries; it used to list everyone's.

- **`redis-cli --cluster reshard` no longer walks every key of a node for
  each batch it moves (#294).** `CLUSTER GETKEYSINSLOT`, `COUNTKEYSINSLOT`
  and the empty-slot check of `CLUSTER SETSLOT` looked at every key of the
  node to find one slot's, so on a node of millions of keys each call took
  hundreds of milliseconds and resharding moved a few slots a minute. A
  cluster node now keeps each key in the store shard of its slot, and these
  commands look at that shard alone. With three masters of about 1M keys
  each on one Azure D4s_v5, `redis-cli` 7.0.15 `--cluster reshard` of 1,000
  slots (about 176,000 keys) took 272.2 s before and takes 23.6 s; what is
  left is mostly `MIGRATE` itself. (redis-cli 8.10 moves slots with
  `CLUSTER MIGRATION IMPORT` and does not use these commands.) Servers not
  in cluster mode place keys the same way; they pay one predicted branch per
  key lookup, within 0.1% of the instructions of a `GET` or `SET`. Eviction and `RANDOMKEY` now pick a
  shard in proportion to its keys, so the keys of one busy hash tag, all in
  one shard, are as likely to be evicted or returned as any others. Writes
  to the keys of one hash tag on a cluster node now share one shard lock,
  as all writes in Redis share one thread.

- **A write of several keys that share a store shard is no longer seen
  half done.** A `DEL` of several keys, `RENAME`, `SMOVE`, `COPY` and the
  other writes of more than one key work on their keys one at a time, and
  were made one step for other clients only when their keys were in
  different shards (#159). When all the keys fell in one shard, a client
  reading them at the same moment could find some deleted and others not,
  or a renamed key in neither place. Every write of more than one key is
  now one step.

- **`MIGRATE` no longer opens a new connection for every call (#726).**
  It dialled its target each time and closed the connection after the
  replies, so a resharding, which sends one `MIGRATE` per batch of keys,
  left a socket in TIME_WAIT on the source node for every batch. As in
  Redis, the connection is now kept for 10 seconds and reused by the next
  `MIGRATE` to the same target with the same `AUTH`/`AUTH2` and TLS setup,
  at most 16 kept in all; it is closed on any error or timeout, and nothing
  is ever sent on it twice. A kept connection stays with the address its
  host name had when it was opened: if DNS moves the target during a
  resharding, `MIGRATE`s keep going to the old address until the connection
  has been idle for 10 seconds, as in Redis. 2,000 `MIGRATE`s to one
  target opened 2,000 connections to it, and now open 1, as on Redis 8.10.2
  (Azure D4s_v5).

- **An index created since the last dump is whole after a restart that
  replays the AOF (#590).** The walk that indexes the documents once the
  replay is done went by the dump's indexes when the dump had any, so an
  index created after it was left with what its `FT.CREATE` found when
  replayed: a search of it found none of the documents written after it
  was made, until each was written again. An `FT.CREATE`, `FT.ALTER` or
  `SWAPDB` in the log also walked the documents of that moment, of which
  the replay left in those a later command deleted. The walks wait for the
  one after the replay, which is of every index.

- **Searches in a cluster no longer use up the coordinator's ports
  (#723).** `FT.SEARCH` and `FT.AGGREGATE` opened a new connection to every
  other master for each search and closed it after the reply, so under a
  steady load of searches the node that received them ran out of local
  ports (`Cannot assign requested address`). The connections are now kept
  open and reused, up to 16 idle ones per master or one per command
  thread if there are more, and are opened again when `masteruser`,
  `masterauth` or the TLS files change. When a master's own password
  changes, the connections kept to it stay logged in as before until they
  close, as any long-lived client does, and searches fail with the login
  error once they are replaced. 2,000 `FT.SEARCH` calls to one node of a
  three-master cluster opened 2,001 connections to each other master; they
  now open at most 20 (the test's bound), of which 1 to 16 are kept (Azure
  D4s_v5).

- **`DEBUG SLEEP` returns Redis's errors for non-numeric and wrong-arity arguments (#657).**
  A non-numeric argument (`DEBUG SLEEP abc`) was reported as a wrong number
  of arguments, and arity errors used KiviDB's own wording. A non-numeric
  argument now answers `ERR value is not a valid float`, and wrong argument
  counts answer `ERR unknown subcommand or wrong number of arguments for
  '<subcommand>'. Try DEBUG HELP.`, matching Redis and the other `DEBUG`
  subcommands.
- **A script that waits for `TIME` to move ends (#676).** `TIME` in a
  script returned the script's start for as long as it ran, so a loop
  waiting for it to change ran until `SCRIPT KILL`. As in Redis, `TIME`
  now moves once the script has run past `busy-reply-threshold`. Expiry
  still holds the script's start, and `EXEC` still holds one time.

- **A server that read `/etc/kividb/kividb.conf` only because it is the
  default config file refuses `CONFIG REWRITE` (#475).** On a host with the
  deb or rpm package installed, every server started without `--configfile`
  read the packaged file, and after Sentinel's `REPLICAOF` and `CONFIG
  REWRITE` any of them overwrote it with its own `port` and `replicaof`,
  which the packaged server then loaded on its next restart. Such a server
  now logs a warning at startup and replies to `CONFIG REWRITE` with an
  error saying to start it with `--configfile`; the packaged systemd unit
  now passes `--configfile /etc/kividb/kividb.conf`.

  **Upgrade note:** a server that relies on finding
  `/etc/kividb/kividb.conf` by default, without `--configfile`, can no
  longer `CONFIG REWRITE` it; add `--configfile /etc/kividb/kividb.conf` to
  its command line. The packaged unit already does. A future release will
  read a config file only when one is named, as Redis does.

- **`CONFIG SET` changes `cluster-announce-ip`, `cluster-announce-port`,
  `cluster-announce-bus-port` and `cluster-require-full-coverage` at
  runtime, as Redis does (#391).** They were refused as immutable, so a
  harness that learns a node's address only once it runs, as
  testcontainers-style tests do, could not set it. The node's own address
  follows the new settings and is saved in nodes.conf, peers take it from
  its next heartbeat, and `CONFIG GET` and `CONFIG REWRITE` give the value
  set. `cluster-node-timeout` stays fixed at startup, and `CONFIG SET` now
  says so.

- **JSON replies and doubles are written as Redis 8.10 writes them: `1e21`
  in JSON text, doubles in `JSON.RESP`, `JSON.TYPE` and legacy-path
  `JSON.NUMINCRBY` replies shaped for RESP3, and whole numbers up to 2^62
  with all their digits (#471, #472, #473).** JSON text had `1e+21` where
  RedisJSON writes `1e21`, `JSON.RESP` sent a float as the bulk string of
  its JSON text, and a RESP3 double was never written with an exponent, so
  `1e300` went out as 301 digits, and `-0` as `0`; a score of `100000000`
  was `1e+8`. Under RESP3, `JSON.TYPE` replies in an array of one, as
  RedisJSON does, and `JSON.NUMINCRBY`/`JSON.NUMMULTBY` through a legacy
  path reply with every match; through a legacy path they now change every
  number the path matches, as RedisJSON does, not only the first, and their
  errors for a key or a number that is not there are RedisJSON's.

  **Upgrade note:** a `JSON.NUMINCRBY` or `JSON.NUMMULTBY` through a legacy
  path (`.a`, `..x`) now changes every number it matches. The command is
  replicated and logged as sent, so where a legacy path matches more than
  one number, a replica on an older version changes only the first and
  ends up with a different document, and an AOF written by an older
  version, replayed after the upgrade, now changes every match where the
  older server changed only the first. Upgrade replicas before their
  master, as always, and run `BGREWRITEAOF` before upgrading if such
  commands are in the AOF.

- **`MIGRATE` with an empty key argument and no `KEYS` migrates the empty
  key (#458).** `MIGRATE host port "" db timeout` was a syntax error where
  Redis migrates the key named `""`, and the key tables named no key for
  that form, so ACL key checks did not see it. `KEYS` with nothing after
  it now answers `NOKEY`, as in Redis.

- **`INCRBYFLOAT` and `HINCRBYFLOAT` add as Redis does on x86-64, in
  `long double`: `0.1 + 0.2` is `0.3`, not `0.30000000000000004` (#387).**
  Redis reads both numbers with `strtold`, adds them in the 80-bit x87
  format and writes the sum with 17 places, the zeros at the end left out;
  KiviDB added in a double. The same arithmetic is now done exactly in
  software, so the sum, the stored value and what replicas and the AOF get
  are what Redis 8.10.2 gives, digit for digit, and numbers only a
  `long double` holds (`1e400`) and hexadecimal ones are read as Redis
  reads them.

- **`HINCRBYFLOAT` goes to replicas and the AOF as the value it left, as
  `HSETEX key KEEPTTL FIELDS 1 field value`, as Redis 8.10.2 sends it.**
  It was sent as typed, so a replica or an AOF replay ran the addition
  again: an AOF replayed over a snapshot that already had it added twice,
  and any change to how the sum is worked out would make versions differ.
  The field keeps its time to live on the replica and after a replay.

- **A cluster node refuses to start with keys outside database 0 (#484).**
  It loaded them from a snapshot, an RDB file or its AOF into databases no
  client can reach in cluster mode, where slot accounting and migration
  never saw them. As in Redis, it now exits with `can't have keys in a DB
  different than DB 0 when in Cluster mode`, and a cluster replica refuses
  such a full sync before it touches its own dataset. `MOVE`, `SWAPDB` and
  `COPY ... DB n` put keys there and are now refused in cluster mode, with
  Redis's errors. **Upgrade note:** a cluster node that already holds keys
  outside database 0 will not start after the upgrade; its data on disk is
  kept. Start it once without `cluster-enabled`, move those keys into
  database 0 (`SELECT n`, `MOVE key 0`) or `FLUSHDB` them, `SAVE` (or
  `BGREWRITEAOF` with the AOF on), and start it as a cluster node again.

- **`MEMORY USAGE` of a hash with field TTLs no longer counts heap bytes
  that a short key never took (#497).** The list of hashes whose fields
  expire keeps its own copy of each key, and since 1.2.1 a key of up to 23
  bytes is held inside that copy rather than on the heap. The estimate now adds the key's length only
  for a key that really is on the heap.

- **An `FT.SEARCH` right after a document left its index scores with the
  index as it is now, whichever path answers it (#421).** A document's
  removal is queued when a query holds the index's postings, and applied by
  the next query that reads them, which also takes the document's words out
  of the `TEXT` index. The scoring read the `TEXT` statistics (the number
  of documents, their average length, each word's document frequency)
  before applying it: a query answered by reading every match scored with
  the document still counted, while its own count, and a query answered
  from the postings' page, left it out. The queue is now applied first.

- **`CLIENT LIST` and `CLIENT INFO` show `x` for a client inside `MULTI`
  (#656).** Such a client showed `flags=N`, so a tool looking for clients
  left in a transaction found none. The flag comes after `P` and before
  `b`, as in Redis 8.10.

- **`SCRIPT LOAD` and `SCRIPT FLUSH` during a slot handoff or a manual
  failover are answered at once, instead of stalling every connection of
  their worker thread until the handoff ended (#528).** The pause does not
  hold them, as in Redis, and they then waited the handoff out inside the
  write gate in a blocking sleep loop. They change only the script cache
  and are kept out of the replication stream while writes are paused, so
  they now run straight away.

- **Sorted-set scores past the range of a double, and hexadecimal ones, are
  read as Redis 8.10 reads them, and `-0` is stored as 0 (#422).** `ZADD`,
  `ZINCRBY` and the weights of `ZUNIONSTORE`/`ZINTERSTORE` stored `1e-400`
  as 0 and refused `2e308`, where Redis refuses the first and takes the
  second as infinite; a hexadecimal score was rounded digit by digit, and
  one with a large exponent was refused or read as 0. A new member's
  `ZINCRBY` of `-0` now replies `-0`, and a score of `-0` is kept as 0, as
  in Redis's listpack.

- **`SELECT` and `SCRIPT LOAD` no longer count as writes where Redis does
  not count them, and a script on a cluster node cannot select another
  database (#424, #428, #527).** A read-only script may now `SELECT`, a
  script that has only selected a database can be killed, and a `SELECT`
  or `SCRIPT LOAD` no longer costs a node that was demoted its partial
  resync. A read-only replica runs `SCRIPT LOAD` and `SCRIPT FLUSH`, so
  clients can load their scripts there before `EVALSHA`. While writes are
  paused, nothing is evicted, as in Redis: eviction's deletes moved a
  paused master's replication offset. And `redis.call('SELECT', 3)` on a
  cluster node is refused as a client's `SELECT` is.

- **`DEBUG DIGEST-VALUE` of a hash with field TTLs, and of a stream, stays
  the same across a restart and an AOF replay (#519, #505).** Both were
  digested as laid out in a snapshot, which writes field deadlines, groups,
  consumers and producers in the order of tables whose order differs from
  process to process, and a stream's layout also holds its consumers' last
  seen times, which an AOF replay sets to its own clock. A hash's fields
  are now summed with their deadlines as a plain hash's are, and a stream
  is digested from its entries, groups, pending entries, consumer names and
  idempotent IDs, without its consumers' times or when each idempotent ID
  was recorded. The dataset fingerprint a restarted master
  compares with its replicas uses the same digest, so those replicas are no
  longer sent a full sync they did not need.

- **A replica's full sync breaks the `WATCH`es on its keys (#673).** When
  a full sync replaced a replica's dataset, the watches on its keys stayed,
  and an `EXEC` after it ran although the watched values could have changed
  under it. As in Redis, a watch on a key that is in the old dataset or the
  new one is now broken, and one on a key in neither holds.

- **A `CLIENT PAUSE` that fails no longer undoes another pause set while it
  waited (#634).** A pause that gives up waiting for a long write undoes
  what it set, and it took a second `CLIENT PAUSE` that ended no later than
  its own for its own, so that pause's caller held an OK for a pause that
  was gone. Every pause set or ended now moves a generation count, and a
  failed pause undoes itself only if the count has not moved.
- **A `MIGRATE` that was on its way when `CLIENT PAUSE` was set is held
  with the other writes (#640).** It took its gate without looking at the
  pause, and moved and deleted its keys after the pause had been answered:
  a write after the replication offset a switchover reads. It now goes back
  to its connection and is held there until the pause ends.

- **A replica of a Redis or Valkey primary no longer asks for a full sync
  every second when the primary holds data KiviDB can't load (#483).**
  Module values other than RedisJSON's, other modules' data, opcodes 0xF2,
  0xF3 and 0xF6, an unknown type byte and Valkey's refusals were taken for
  a broken link, so each retry was another full sync on the primary, with
  no reason given. They are now treated as KeyDB's and Dragonfly's
  refusals are: the reason is in `INFO replication`, an error is logged on
  each attempt, and the retries back off from a minute to ten. A payload
  whose checksum is wrong is still taken for damage on the way and retried
  after a second.

- **`cluster-port` sets the port the cluster bus listens on (#430).** A
  config file with it was refused and the server did not start, and the
  bus always listened on `port` + 10000. It is now read from the config
  file and the command line (`--cluster-port`), shown by `CONFIG GET`,
  written by `CONFIG REWRITE` and fixed at startup, as in Redis: 0, the
  default, is `port` + 10000. A cluster node also logs `Cluster state
  changed: ok` (or `fail`) when its state changes, as Redis does, for the
  tests and operators that wait for that line.

- **`SAVE` and a `CONFIG SET maxmemory` below what is in use no longer
  stall every other client on the tokio I/O model (#605).** Both ran their
  long work on a runtime worker without handing its place over, which
  could leave the sockets unpolled, so no client was accepted or read until
  they were done. They now run off the runtime, as `CONFIG SET appendonly
  yes` and `MIGRATE` do. `SAVE` still blocks its own client, as in Redis.
  With 1.5M keys and `--threads 1` on an Azure D16s_v5, another client's
  `PING` waited 532 ms of a 582 ms `SAVE`; it is now answered at once.

- **Three tests that failed now and then under load no longer do (#420,
  #515, #681).** The two tests of the allocation counter measure the whole
  process, and each moved it by more than the other allowed for when they
  ran at once: they now take turns. The test hold of the sync for replies
  under `appendfsync always` was also reached by the second's sync, which
  answers no reply, so a test could wait at a hold it never let go of: only
  the replies' sync reaches it now. And the `noeviction` test of writing
  over hash values left whatever room the limit happened to fall at, often
  less than the server uses besides the keys under load: it now leaves 64 KB.

- **A `WATCH` fails only when a watched key really changes: an expired key
  `GETEX`/`GETDEL` finds, and an empty `SINTERSTORE`, `SUNIONSTORE` or
  `SDIFFSTORE` into an absent destination, no longer abort the `EXEC` for
  nothing (#674).** Redis fails a watch only on a real modification, and
  only spares one whose key had already expired when it was watched
  (`touchWatchedKey`). `GETEX` or `GETDEL` of a key whose time was up
  answered nil having written and deleted nothing, yet failed a watch like
  that — one a `SWAPDB` had brought in already expired, for instance: the
  expiry now tells the watches as Redis's `deleteExpiredKeyAndPropagate`
  does, and the command no longer marks the key as changed on top of it. A
  watch set while the key was still alive is still failed when the key runs
  out of time, as in Redis. An `SINTERSTORE`, `SUNIONSTORE` or `SDIFFSTORE`
  whose result was empty, into a destination that was not there, wrote
  nothing and deleted nothing, yet failed a watch on the destination; all
  three now leave such a watch standing, as Redis's
  `sunionDiffGenericCommand` does, which signals the destination only when
  it writes it or `dbDelete` removes it. A destination that exists is still
  emptied and fails its watch, and a write to a watched key still fails it.
  `GETEX`/`GETDEL` read the key with the expiry that keeps a replica's key
  for its master's `DEL` untouched, as before.

- **A watch on a key that had already expired when it was watched holds
  when the key is then deleted, on a replica too (#666).** A replica keeps
  such a key until its master's `DEL` arrives, and that `DEL` made the
  watching client's `EXEC` fail. Redis runs it: the key had already run out
  of time, so its deletion is no change (`touchWatchedKey`). Neither is a
  write the master makes to such a key without a `DEL` before it, as one
  inside a transaction whose time still had the key alive does. A flush and a
  `SWAPDB` now take each watch as Redis's `touchAllWatchedKeysInDb` does. A
  key that was alive when watched and has expired since is still a change
  when a flush removes it, and the `EXEC` fails. Before, the flush took the
  expired key for absent and the `EXEC` ran. A `SWAPDB` that puts an expired
  key where the watched key was absent is no change, and the `EXEC` runs.
  Before, the `EXEC` found the key expired and failed. 1.2.1 and earlier are
  affected.

- **`XADD *` IDs and stream delivery and idle times use the command's
  time inside a transaction or a script, as in Redis (#667).** They read
  the clock for each command, so inside an `EXEC` (or a script), where
  `TIME` does not move, two `XADD *` got IDs from different milliseconds,
  and an entry's idle time grew between the transaction's commands. They
  now use the time the transaction or script began, as Redis's
  `commandTimeSnapshot()` does. `XADD *` IDs, the delivery times
  `XREADGROUP`, `XCLAIM` and `XAUTOCLAIM` record, and the idle times that
  `XPENDING`, `XCLAIM` and `XAUTOCLAIM` judge and report all do. An ID still
  never goes back: when that time is not past the stream's last ID, the
  next ID is the last one's next sequence number. Replicas receive explicit
  IDs, so they never differed from their master.

- **Search no longer finds a hash field past its deadline.** A field whose
  TTL had ended but that was not removed yet (between field-expiry sweeps,
  on a replica waiting for the master's `HDEL`, or with expiry paused) was
  hidden from `HGET` but still matched, returned and loaded by `FT.SEARCH`,
  `FT.AGGREGATE` and `FT.HYBRID`, and its vector still ranked in `KNN`
  queries. These commands now leave it out, as `HGET` does, and
  `FT.SEARCH` and `FT.AGGREGATE` leave out a hash whose fields are all
  past their deadline; removing it is still the master's, which sends the
  `HDEL`. Score statistics, `FT.INFO` counts and `FT.TAGVALS` still include
  it until it is removed.

- **A transaction runs at one time, as in Redis (#659).** `EXEC` read the
  clock again for each queued command, so a key or hash field whose
  deadline fell while the transaction ran was found by its first commands
  and not by its later ones: `EXISTS` said 1 and then 0, `HGETALL` showed a
  field that `HEXISTS` then said was gone, on a master and on a replica, and
  an `INCR` late in the transaction started the key again from nothing.
  `EXEC` now takes one time when it starts, as Redis's
  `commandTimeSnapshot` does, and every expiry decision in it uses that
  time: reads, deletion of what is due, `TTL`/`PTTL`/`EXPIRETIME` and the
  hash field equivalents, times to live given as `EX`/`PX`, and `TIME`
  (which, as in Redis 8.10, no longer moves inside a transaction). A
  script run by `EXEC` keeps the transaction's time, as scripts already
  kept their own. A watched key whose time runs out before `EXEC` starts
  makes the transaction fail, judged by that same time, now on a replica
  too.

- **A replica no longer deletes a key when its master's `PEXPIREAT`
  arrives after that moment has passed (#665).** It deleted the key, while
  the master still had it, and the master's next writes to the key made a
  different key on the replica that never went away: after `PEXPIRE k 100`,
  `INCR k` and `PERSIST k`, the master had `6` and the replica `1`. This
  happened whenever the replica lagged by more than the time to live, and
  whenever the master set it inside a script that ran longer than that.
  `EXPIRE`, `PEXPIRE` and `GETEX … PX` all reach a replica as `PEXPIREAT`,
  so all three were affected. The replica now keeps the key with its past
  deadline, hidden from reads, until the master's `DEL` or its next writes
  arrive, as Redis does (`checkAlreadyExpired` is false on a replica). 1.2.1
  and earlier are affected.
- **`INFO commandstats` no longer counts a rejected call in `calls` and
  `usec`, matching Redis (#664).**

- **A document that any command writes over or deletes leaves its search
  indexes (#619).** A hash or JSON document replaced by a string, a list, a
  set or a sorted set was taken out of its indexes only by the commands
  that said so themselves (`SET`, `DEL`, `RENAME`, ...). After `SETEX`,
  `PSETEX`, `MSET`, `MSETEX`, `BITOP`, `SORT ... STORE`, `SUNIONSTORE`,
  `SINTERSTORE`, `SDIFFSTORE`, `ZUNIONSTORE`, `ZINTERSTORE`, `ZDIFFSTORE`,
  `ZRANGESTORE`, `GEOSEARCHSTORE` or `GEORADIUS ... STORE` over a document,
  a KNN query went on returning the key, though it no longer held a
  document. The store now notes a document that leaves its key, whatever
  command took it, and the indexes drop it once the shard is unlocked. A
  write that replaces or removes no document pays one comparison for it.
  A plain KNN query (`*=>[KNN k ...]`) now looks at each key it found, as
  the other queries did, and leaves out one deleted or written over while
  it ran, taking the next nearest in its place.

- **`FUNCTION LIST` and `FUNCTION STATS` follow the client's protocol**
  (#476). To a RESP3 client each library, each function and the stats are
  maps, a function without a description and an idle `running_script` are
  `_`, and `flags` is a set of simple strings, as in Redis. They were RESP2
  arrays with `$-1`, which redis-py's RESP3 parser refused. RESP2 replies
  are unchanged.

- **The duplicates an idempotent `XADD … IDMP` dropped are counted again by
  an AOF replay and on replicas (#655).** `iids-duplicates` in `XINFO
  STREAM` started over after a restart that replayed the AOF, and a replica
  never counted any: a duplicate was propagated as nothing. As in Redis, it
  is now propagated, under the ID of the entry it duplicates, and a replica
  or a replay counts it and adds nothing.

- **A consumer created by an `XREADGROUP … BLOCK` that timed out is kept by
  the AOF and by replicas (#654).** The consumer was created when the read
  began to wait, but nothing was propagated for it: it was gone after a
  restart that replayed the AOF, and a replica never had it. It is now
  propagated as `XGROUP CREATECONSUMER` when the read starts waiting, as
  Redis does.

- **`FT.AGGREGATE` `timefmt` carries non-ASCII literal text in the format
  through unchanged (#978).** `timefmt(@ts, "%Y年%m月%d日")` answers
  `1970年01月01日` for `ts=0`, as Redis does.

- **The array commands' keyspace events name the key by its bytes.**
  `ARSET`, `ARMSET`, `ARINSERT`, `ARRING`, `ARSEEK`, `ARDEL` and
  `ARDELRANGE` publish their events for a key of any bytes, as every other
  command's events do.

## [1.2.3] - 2026-12-31

See the [release page](https://github.com/kividbio/kividb/releases/tag/v1.2.3) for what to do when upgrading.
KiviDB 1.3.2 has the same fixes.

### Fixed

- **A server that starts again after a crash has everything its append-only file
  holds.** A `FLUSHDB` in the log empties its own database only: data that
  `SWAPDB`, `MOVE`, `COPY ... DB`, a script or a transaction took to another database
  before it is replayed there, and function libraries are replayed whatever is flushed
  after them (GHSA-9jv2-m64j-247f).
- **A replica goes on from the point its master saved only with the very dataset it was
  saved for.** Writing a new `dump.kdb`, as a rewrite of the append-only file does,
  removes the point beside the one before it, and a start compares every byte of the
  dump. A point saved by an earlier release is read as before. With the Tokio I/O
  model, a master that starts deletes what expired while it was down once its replicas
  are told of it, as with io_uring (GHSA-hp8p-3mr8-7rhw).

### Changed

- The Docker images are built on distroless Debian 13 (glibc 2.41), as those of 1.3
  are, in place of Debian 12. User, paths and arguments are the same.

## [1.2.2] - 2026-11-13

See [docs/releases/v1.2.2.md](docs/releases/v1.2.2.md).

### Fixed

- A multi-key write over a key past its TTL (`MSET`, `MSETNX`,
  `JSON.MSET`, or a `MULTI`/`EXEC` of plain `SET`s after `WATCH`) could
  make the server stop answering, until a restart, when a search index
  existed and was being changed at the same time. The write now lets go
  of all of its keys before it deletes the expired ones. Servers without
  a search index were not affected, and neither was 1.1.

## [1.2.1] - 2026-11-12

See [docs/releases/v1.2.1.md](docs/releases/v1.2.1.md) for what to check before upgrading.

### Added

- **Data moves in from Valkey 9.** KiviDB reads Valkey 9.0's and 9.1's
  RDB format (RDB 80, a `VALKEY080` header): a `dump.rdb` loaded at
  startup or with `--preload-file`, a full sync as a replica of a Valkey 9
  primary, `RESTORE` of a Valkey 9 `DUMP` payload (so `MIGRATE` and the
  tools built on `DUMP`), and `FUNCTION RESTORE` of a Valkey 9 `FUNCTION
  DUMP`. A hash whose fields have TTLs (Valkey's RDB type 22) keeps them,
  to the millisecond. Valkey 9 refused to load with `bad magic`, and its
  payloads with `ERR DUMP payload version or checksum are wrong`. What
  KiviDB does not read is refused whole, by name, and nothing is skipped:
  a newer Valkey's format (Valkey 9.2 writes RDB 81), a type Valkey does not
  write, and a file a Valkey cluster node saved while a slot migration into
  it was under way (the keys of those slots are not all there). Checked
  against the valkey/valkey 9.0.7 and 9.1.3 images, key by key: every core
  type, streams with consumer groups and pending entries, key and field
  TTLs, several databases, function libraries and valkey-json documents
  (valkey-bundle 9.0), by file, by `RESTORE`, and as a replica through a
  full sync and a stream of writes (#449).

- **apt and dnf repositories.** `https://packages.kividb.io` serves signed
  apt (Debian, Ubuntu) and dnf (Fedora, RHEL and compatibles, Amazon Linux
  2023) repositories of the `.deb` and `.rpm` packages, for `amd64` and
  `arm64`, so `apt install kividb` and `dnf install kividb` work and
  upgrades come with the system's own. The apt metadata, the dnf metadata
  and every RPM are signed with one key. The newest 20 releases stay in
  them, so a version can be pinned or gone back to. The release workflow
  adds each stable release, from 1.2.1 on, once its GitHub Release is
  published. The arm64 packages need an ARMv8.1 CPU or newer (not a
  Raspberry Pi 4). See [docs/INSTALL.md](docs/INSTALL.md).
- **The packages say which glibc they need.** The `.deb` depends on
  `libc6 (>= 2.34)` and the `.rpm` on `glibc >= 2.34`, the version the
  binary is built against. On an older system (Debian 11, Ubuntu 20.04,
  RHEL 8, Amazon Linux 2) the package manager now refuses them, rather than
  installing a server that cannot start.

### Changed

- **`HELLO` reports the Redis release KiviDB follows: `server: redis`,
  `version: 8.10.0`.** It said `server: kividb` and KiviDB's own release
  (`version: 1.2.0`), and redis-py (8.1) and Jedis (5.2) turn on their
  built-in client-side caches only when `HELLO` says `redis` at 7.4 or
  later, so they refused to cache against KiviDB, though the server-side
  `CLIENT TRACKING` they use works. `HELLO` now says what `INFO`'s
  `redis_version` already said, and KiviDB's own release follows as
  `kividb_version`, as in `INFO` (Dragonfly does the same). A tool that
  told KiviDB apart by `HELLO`'s `server` should look for
  `kividb_version` instead (#451).

- **Keys are bytes, as in Redis (#437, #446).** Every command takes a key
  that is not UTF-8. They answered `ERR key must be valid UTF-8`, and some
  passed such a key over without a word: `EXISTS`, `TOUCH`, `PFCOUNT` and
  `PFMERGE` of several keys, `BITOP`'s source keys, `SUNIONCARD` and
  `SDIFFCARD`, `SORT ... STORE`, `BY` and `GET`, the `STORE` and
  `STOREDIST` options of the geo commands (which then answered as if they
  had not been given), `XREAD`'s keys, `VREM`, `DEBUG DIGEST-VALUE` and
  the keyspace events of streams and sorted sets. The replies are Redis
  8.10's, byte for byte, checked against redis:8 for every command family.
  - Stream consumer group and consumer names, and vector-set element names
    (`VADD`, `VREM`, `VSIM ELE`, `VRANGE` bounds and the rest), are any
    bytes too. `VADD` of such an element answered with an arity error.
  - `HIMPORT PREPARE` takes field names of any bytes, and keeps them as
    `HSET` does: it kept them as the text sent, so a name with a character
    of U+F780..U+F7FF in it read back as other bytes.
  - `SORT BY` and `GET` patterns are bytes: the first `*` is replaced by
    the element, as in Redis (it replaced every `*`), and `->field` reads a
    field with a time to live too. A `GET` of a key holding an empty string
    gives an empty string, not a nil.
  - `RESTORE`, and so `MIGRATE` and atomic slot migration, move such a key.
  - Error replies that name a key or a group (`NOGROUP`) carry its bytes,
    as Redis's do.
  - `DEL` and `UNLINK` take a key of any bytes. They are what a master
    sends its replicas and its AOF for a key it expires, evicts or migrates
    away; a replica used to skip them for such a key and keep it.
  - `KEYS` takes a pattern of any bytes, and `SCAN`, `HSCAN`, `SSCAN` and
    `ZSCAN` match `MATCH` against the bytes. Both sides went through a lossy
    conversion before, so `?` could not match one byte, and two different
    bytes could match each other.
  - `MIGRATE` moves such a key. It used to skip it and answer `OK`.
  - A Redis or Valkey RDB file (at startup, with `--preload-file`, or as a
    replica's full sync) loads keys as their bytes. Before, they went
    through a lossy conversion, and two keys could become one (#446).
  - ACL key and channel patterns are matched against the key's or channel's
    bytes, not against a lossy copy in which two keys could look the same.
    `SLOWLOG GET` gives the arguments back as they were sent. Keyspace and
    subkey notifications carry the key's bytes in their channels.
  - A snapshot keeps its times to live and function libraries ahead of its
    search-index sections. A reader that cannot read an index section
    (they are read best effort) no longer loses what came after it.
  - The snapshot format does not change: a file whose keys and names are
    all text is the file 1.2.0 writes, and hash fields keep the spelling
    1.2.0 gives them on disk.
  - **Going back to 1.2.0:** 1.2.0 refuses to start on a snapshot that
    holds a key, a consumer group or consumer name, or a vector-set element
    name that is not UTF-8, or the empty key (#441), and says so. A 1.2.0
    replica cannot full-sync from a master that has one, and drops (with a
    warning) a replicated write of such a key. A 1.2.0 node refuses such a
    key in `RESTORE`, so `MIGRATE` to it fails and the source keeps the key.
    Upgrade replicas before their master, as always.

- **Arities come from Valkey's BSD-licensed command data.**
  `src/commands/arity_table.rs`, which `COMMAND INFO` and the argument
  count check before every command read, is now generated by
  `scripts/gen_arity.py` from Valkey 9.1.3's `src/commands/*.json`, like
  the `COMMAND DOCS` and key spec tables, with KiviDB's own arities in
  `scripts/arity_kividb.json` for `XIDMPRECORD`, `CLUSTER REPLICATE` and
  `SCRIPT DEBUG`. Every command KiviDB serves keeps its arity. `SFLUSH`,
  which KiviDB never served, is now an unknown command for any number of
  arguments, and `SENTINEL FAILOVER` (no Sentinel here either) takes
  Valkey's arity, at least 3.

- **Source archives are small again.** The tarball GitHub makes of the
  1.2.0 tag is 70 MB, against 4.5 MB for 1.1.3: the raw results of the
  1.2.0 benchmarks under `benchmarks/1.2.0/` went into it (#319).
  `.gitattributes` now marks them `export-ignore`, so `git archive` and
  GitHub's tarballs and zips leave out the raw results, logs and charts
  under `benchmarks/<release>/`, and the README's benchmark images and
  video under `assets/benchmarks/`. The benchmark READMEs, harnesses and
  summary tables stay in. Nothing is removed from the repository, and
  nothing that builds or tests KiviDB is left out. An archive of the
  tree today is 3.7 MB. The 1.2.0 archive stays as it is.
- **Every release has a source tag, `X.Y.Z-src`.** Ports and packages
  that fetch GitHub's source tarball by tag can use it for every release.
  `1.1.0-src` to `1.2.0-src` are on each release's code plus the
  `.gitattributes` above, so their tarballs are 1.8 to 3.6 MB; they build
  the same server as the `v` tag. The release workflow now pushes
  `X.Y.Z-src` on the release's own commit. A `-src` tag is not a
  separate release.
- **Stable releases are published on crates.io.** The release workflow
  publishes each stable release as the crate `kividb` after its GitHub
  Release, so `cargo install --locked kividb` builds the server from
  source and `cargo binstall kividb` downloads the release's binary for
  Linux and macOS. The crate holds the sources, the lockfile and the
  licence files, about 1.6 MB. Its library is built from the same
  sources so the integration tests can use them; it is not a public API.

### Fixed

- **A save cut short no longer leaves its snapshot in the data directory
  for good (#545).** A `BGSAVE`, `BGREWRITEAOF` or other checkpoint stopped
  part way (a kill -9, the OOM killer, a Kubernetes liveness probe) left the
  file it was writing, `dump.kdb.<pid>.<n>.tmp`, as big as the dataset's
  snapshot. Nothing read it and nothing removed it, so each such crash
  added one until the volume was full. A start now removes them once it
  holds `kividb.lock`, before it saves anything, and logs a `[WARN]` naming
  each file and its size. It removes only files with that exact name: the
  AOF's own temporary files keep fixed names that the next write reuses,
  and recovery reads one of them (`appendonly.aof.rewrite.tmp`), so they
  are left alone.

- **`CLIENT PAUSE ... WRITE` no longer replies while a write is still on
  its way (#629).** A switchover (the kividb-operator's, and any that works
  the same way) pauses writes on the master, reads `master_repl_offset`,
  waits for the replica to reach it and promotes the replica. A write that
  had passed the pause check just before the pause was set, and was held up
  before it was applied (a thread descheduled on a CPU-limited pod, say),
  was applied and acknowledged after `CLIENT PAUSE` had replied OK and the
  offset had been read, and the promoted replica did not have it. Now
  `CLIENT PAUSE` (`WRITE` or `ALL`) waits for the writes already being
  applied to finish, which takes microseconds, and a write that reaches
  the store after the pause was set goes back and is held until the pause
  ends, as a write that arrives during the pause is. When OK is sent, every
  acknowledged write is in the offset. A write held up for longer, behind a
  script or a transaction, does not delay the reply. If a write being
  applied takes longer than 5 seconds (a `FLUSHALL`, a `DEL` of a huge key),
  or the pause ends first, `CLIENT PAUSE` answers `-ERR writes in progress
  did not finish before the pause could take hold` and pauses nothing.
  Writes are still held, not refused, and a transaction or a script that
  pauses clients does not wait for itself. And `CLIENT REPLY SKIP` before a
  blocking command that waited now skips that command's reply; the
  dispatch that parked it used the skip up.

- **A write to a key past its TTL no longer gives a replica a key the
  master does not have (#628).** A key whose TTL had ended but that the
  master had not deleted yet was taken as gone by a write, but the write
  was still sent on as it came, with no `UNLINK` ahead of it. A replica,
  which still had the key, applied it to the key: `PERSIST` answered 0 on
  the master and took the key's TTL away on the replica, and `SET ... XX`
  or `SET ... IFEQ` answered nil and gave the replica's key a new value
  with no TTL. Until the master's own `UNLINK` arrived the replica held a
  key the master did not, with no TTL, and a failover in that window
  brought back a key that had expired. Under load about 1 key in 500,000
  was caught so. Now, when the AOF or a replica follows the master, a
  write first deletes each key it names that is already past its TTL when
  it starts, and sends its `UNLINK` (or `DEL`) ahead of the write, as a
  read already did. `PERSIST`, `EXPIRE` and its family, and `GETEX` also
  delete a key whose TTL ends while they run. And a write whose reply says
  it changed nothing (`PERSIST` or `EXPIRE` answering 0, `SET` with `NX`,
  `XX` or `IFEQ` answering nil, `SADD`, `DEL`, `SMOVE`, `LPUSHX` and the
  like answering 0, `LINSERT` answering 0 or -1) is no longer sent on, nor
  counted in `rdb_changes_since_last_save`, as in Redis. `SET ... NX GET`
  that wrote a missing key and answered nil now counts as a change for
  `WATCH` and client-side caching; it was taken as one that changed
  nothing. Present since 1.2.0. Not covered yet: a key whose TTL ends in
  the moment between the start of a write and its own look at the key,
  in a write that reads one key and writes another (`SUNIONSTORE`,
  `ZUNIONSTORE`, `BITOP`, `PFMERGE`, `SORT ... STORE`, `GEOSEARCHSTORE`):
  the master can leave that key out where a replica still counts it.
  That window is older than this fix.

- **`INFO` no longer stalls writes on a server with many keys that have a
  TTL (#622).** To report `avg_ttl` in the keyspace section, `INFO` and
  `INFO keyspace` went over every key with a TTL, holding each shard's
  lock while it did. With 5 million such keys each call took about 55 ms,
  and while an exporter or the operator's agent polled `INFO`, writes
  waited for it: with `INFO` every 100 ms, a `SET` benchmark lost a fifth
  of its throughput and its slowest `SET` took 62 ms instead of under
  1 ms. Each shard now keeps the sum of its keys' expiry times as they
  are set, changed and removed, and `avg_ttl` is worked out from those
  sums. `INFO` now takes about 0.1 ms, and polling it no longer changes
  `SET` throughput or latency. `SET ... EX` costs no more than before.
  The value is the same as before, except for keys that are already past
  their time but that active expiry has not removed yet: they now pull
  the average down until it removes them, where before they were left
  out. `INFO all` and `INFO everything`, which some exporters ask for,
  include `INFO keysizes`, which counts every key. It was already counted
  at most once every 10 seconds; that count now runs on a thread of its
  own, and `INFO all` returns the last one without waiting for it (it
  waits only when there is none, or when the last is more than 20 seconds
  old). The count also holds a shard for 1,024 hash buckets at a time
  instead of for all of its keys, so under concurrent writes it is
  approximate, as `SCAN` is. `INFO keysizes` asked for by name still
  counts at once. `tracking_total_items` in the clients
  section is now a running count instead of a pass over the client-side
  caching table.
- **An idle server with many keys that have a long TTL no longer spends
  CPU on them (#618).** Every active-expiry cycle, ten times a second,
  looked at every key with a TTL in every shard, due or not. Each expiry
  thread spent its whole 25 ms budget on that, so with 5 million keys set
  with `EX 3600` and no traffic the server used about 40% of a core on
  8 vCPUs (57% on 12), and more the more such keys it held. The keys with a
  TTL are now kept in two lists per shard: those that may come due within
  the next 20 seconds, and those that cannot. A cycle looks only at the
  first. About every 20 seconds a sweep, a few thousand keys per lock of
  the shard, moves keys between the two as their time comes closer. A key
  given a TTL that ends sooner goes straight to the first list, so it is
  expired as promptly as before. Idle CPU with 5 million such keys is now
  0.5-0.75% of a core (0.3-0.35% at 1 million), and 1.2-1.35% with their
  TTLs spread over an hour, so that keys expire all the time (40% before).
  `SET ... EX` under load is
  about 16% faster: the passes no longer hold shard locks that writes wait
  for. 1 million keys set with a 10-second TTL still all expire within
  0.2 s of the last deadline.

- **A relative TTL reaches replicas and the AOF as the master's own
  deadline (#602).** `SET` with `EX` or `PX`, `SETEX`, `PSETEX`, `MSETEX`
  and `RESTORE` with a relative TTL are sent on with an absolute deadline
  (`PXAT`, or `ABSTTL`). That deadline was worked out again from the clock
  after the command ran, so a replica and an AOF replay could give the key
  a `PEXPIRETIME` 1 ms later than the master's when the clock ticked in
  between. Inside a Lua script, whose commands keep time by the clock as the
  script began, it was later by however long the script had run. The
  deadline sent is now the one stored on the master's key, as `EXPIRE`,
  `PEXPIRE` and `GETEX` already sent theirs.

- **A search index created while clients write the hashes it covers
  indexes each hash as it now is (#570).** With no index defined, two
  writes to the same hash (`HSET`, `HMSET`, `HSETNX`, `HINCRBY`,
  `HINCRBYFLOAT`) run side by side. If `FT.CREATE` ran at that moment, both
  writes could reach the new index, the earlier one last, and the index kept
  the earlier write's fields until the hash was written again: `FT.SEARCH`
  found the hash by values it no longer held, and missed it by the ones it
  held. The first index of a server is now added only after every write
  already under way has finished, and writes that start after that are
  ordered against the index's scan of the hashes. The same applies to
  indexes loaded from a snapshot or the AOF and rebuilt after a replica's
  full sync. A write of a hash when no index exists costs 8 instructions
  more (0.2%). A script that runs beside others (`lua-parallel-scripts`)
  can no longer create the first index of a server, which it cannot wait
  for the writes under way to finish: `FT.CREATE` there fails with an
  error, and works outside the script, or once an index exists.

- **A hash field's deadline is kept to the millisecond everywhere, and a
  replica holds the master's (#594, #489).** A field's deadline was kept as
  a monotonic clock reading and converted to and from Unix milliseconds by
  reading both clocks each time, so a round trip could land on the next
  millisecond: `HPEXPIRETIME` read back 1 ms off what `HPEXPIREAT` set, now
  and then, after `MIGRATE`, `DUMP` and `RESTORE`, a restart, an AOF replay
  or a full sync. A relative time to live (`HPEXPIRE`, `HEXPIRE`, `EX` and
  `PX` of `HSETEX` and `HGETEX`) was sent to replicas and the AOF worked out
  apart from the master's own deadline, up to 1 ms earlier. A deadline is
  now kept as Unix milliseconds by the wall clock, as Redis keeps it and as
  every file, payload and stream carries it: nothing is converted, the
  master sends the very number it keeps, and each of these reads back
  exactly. As in Redis and as for a key here, the deadline follows the wall
  clock (a clock set back or forward moves when fields go), and a field
  lives through the millisecond its deadline is in. A field with a time to
  live takes about 10 bytes less (52 where it took 62), and `HSETEX`,
  `HPEXPIRE`, `HGET` and `HPEXPIRETIME` on such hashes cost no more
  instructions than before (1 to 5% fewer).

- **A master that becomes a replica ends its blocked clients, as Redis
  does (#591).** On `REPLICAOF`, `CLUSTER REPLICATE`, or a cluster failover
  that demotes it, every client blocked in `BLPOP`, `BRPOP`, `BLMOVE`,
  `BRPOPLPUSH`, `BLMPOP`, `BZPOPMIN`, `BZPOPMAX`, `BZMPOP`, `XREAD ...
  BLOCK`, `XREADGROUP ... BLOCK`, `WAIT` or `WAITAOF` is answered `-UNBLOCKED force
  unblock from blocking operation, instance state changed (master ->
  replica?)` and its connection is closed, as Redis 8 does. They stayed
  blocked, and were woken only by what the new master wrote. A client
  paused by `CLIENT PAUSE` is not blocked and is left alone, as in Redis.

- **`CLIENT KILL` ends a replication link on the tokio I/O model, and the
  links are listed as Redis lists them (#595).** On `--io-model tokio`,
  `CLIENT KILL` of a replica's link answered 1 and the replica stayed
  connected. It now drops the link, as io_uring already did, and the
  replica reconnects and continues by partial resync. A replica's link
  shows `flags=S` in `CLIENT LIST` (it showed `N`), so `CLIENT LIST TYPE
  replica` and `CLIENT KILL TYPE replica` (or `slave`) find it. On a
  replica, the link to its master is listed with `flags=M`, so `CLIENT
  KILL TYPE master` ends it, and the replica connects again and continues
  where it stands. `connected_clients` no longer counts the replicas'
  links, as in Redis.

- **`CONFIG SET appendonly yes` no longer stops other clients being read
  with `--io-model tokio`.** The enable waits for the checkpoint's turn and
  then writes the whole dataset out before it answers, and it did so on a
  worker of the tokio runtime, keeping that worker's place. When the other
  workers were asleep, nothing polled the sockets until it was done: no
  client was accepted or read from, and no timer fired, for as long as the
  checkpoint took. It now runs off the runtime (`block_in_place`), as
  `MIGRATE` and the pauses of a handoff already did. The io_uring model,
  the default on Linux, was not affected. The test steps of a checkpoint
  wait the same way.

- **An expire time past the latest one Redis allows is refused, as by
  Redis (#561).** `SET` and `GETEX` with `EX`, `PX`, `EXAT` or `PXAT`,
  `SETEX`, `PSETEX`, `MSETEX`, `EXPIREAT`, `PEXPIREAT`, `INCREX`, and the
  hash field commands now answer `ERR invalid expire time in '<command>'
  command` for a deadline past `i64::MAX` milliseconds after the epoch, and
  `ERR value is not an integer or out of range` for a number too large for
  a 64-bit signed integer, as Redis 8.10 does. Before, some of them closed
  the client's connection with no reply (`SET k v EXAT
  18446744073709551615`, `SETEX k 18446744073709551615 v`, `GETEX k EXAT
  ...`, `MSETEX ... EX` or `EXAT`); the server kept running, and inside
  `MULTI` the commands queued before it had already run. Others took the
  time and set a deadline that read back negative: `PSETEX k
  9223372036854775807 v` then `PEXPIRETIME k` gave -9223370242591131402.
  `RESTORE` with a time to live that ends past the latest keeps the latest,
  and `PTTL`, `EXPIRETIME` and `PEXPIRETIME` no longer go negative for a far
  deadline. A negative `HEXPIREAT` or `HPEXPIREAT` time was already refused
  (#486).

  The same commands now read their options and their time in Redis's order.
  A time that is not an integer, or does not fit a 64-bit signed integer,
  is `ERR value is not an integer or out of range` before any bound is
  looked at; it was often `ERR invalid expire time` (`SETEX k abc v`,
  `SET k v EXAT abc`) or `ERR invalid EXAT timestamp` (`MSETEX`). `EXAT 0`
  and `PXAT 0` of `SET`, `GETEX` and `MSETEX` are refused as an invalid
  time; the key was set and gone at once. `SET` with `KEEPTTL` and a time,
  or with two of `EX`, `PX`, `EXAT` and `PXAT`, is `ERR syntax error`; the
  last one was taken, or `KEEPTTL EX 10` was an invalid time. The same unit
  given twice is still taken, the last one, as in Redis. `GETEX` reads all
  its options, where it read only the first and ignored the rest, and on a
  key that is not there answers nil whatever the time, as Redis does.
  `MSETEX` takes `NX NX` and `KEEPTTL KEEPTTL`, as Redis does.

  From a master's stream or an AOF being replayed, a time past the latest
  is taken as the latest, and a Unix time of 0 as one that has passed, as
  1.2.0 took them: 1.2.0 wrote `SET … PXAT` up to 18446744073709551615 for
  a large `SETEX`, and refusing it there would lose the key.
  `EXPIRETIME` of the latest deadline is 9223372036854776, as in Redis,
  where it was one less.

  What replicas and the AOF get is the time that took effect. `SET` and
  `MSETEX` are sent with only that one, as `PXAT`: with two, only the first
  was made a `PXAT` and both were sent, so `SET k v EX 10 EX 20` went out as
  `SET k v PXAT <t> EX 20`, and a restart started the 20 seconds over.
  A record 1.2.0 already wrote keeps doing it under 1.2.1: replaying
  a 1.2.0 AOF that holds `SET k v PXAT <t> EX 20` gives the key a
  deadline 20 seconds from the replay, as 1.2.0's own replay did. Run
  `BGREWRITEAOF` once after upgrading, and the rewritten log holds the
  deadline alone.
  `GETEX` is sent as the deadline it left (`PEXPIREAT`), `PERSIST`, or
  `DEL`. `GETEX` with an `EXAT` or `PXAT` that has already passed deletes
  the key at once and says `del`, as Redis does, and `GETEX k PERSIST` on a
  key with no time to live no longer says `persist`.

- **A replica that falls behind no longer makes its master evict its keys
  and refuse writes (#542).** Under an `allkeys-*` policy, a replica that
  full-synced or lagged under heavy writes made its master evict nearly
  every key and answer writes with `OOM`; the replica deleted the same
  keys. What is queued for a replica is not counted against `maxmemory`, as
  in Redis, but only the stream's bytes were taken off: each queued write
  also takes its allocation's header and padding and a slot in the queue,
  6-7% more for writes of 100-1000 bytes, which with a replica gigabytes
  behind came to over 100 MB. All of it is now left out. And a replica
  dropped for passing `repl-replica-max-backlog-bytes` had the rest of its
  queue sent to it before it was freed, at the replica's pace and counted
  in full: it is now freed at once, since the replica resyncs anyway, from
  the backlog or in full. `connected_slaves` also stopped going one lower
  at each such drop (it reached -53): a late `REPLCONF ACK` from the
  dropped replica brought back its row. A dropped replica that read
  nothing (a stopped process) kept its connection and its queue for good,
  since the master no longer timed it out, also when it stopped during its
  full sync with the payload half written: its connection now ends within
  a second of the drop, and its queue and the payload are freed however
  the connection ends. On the io_uring loop, a connection ended by `repl-timeout` or by
  the replica going away left its forwarder running, holding the socket
  and the queue: it now ends with the connection.
  On the issue's test (256 MB limit,
  ~1 M `SET`s a second, a replica attached at 30 s), the master went from
  27 M `OOM` replies and 17-18 M evictions down to no keys, to no `OOM`
  replies, keeping 113-139k keys. Once caught up, the replica had the same
  data. 1.2.0 has the same bug.

- **A time series sample's time above `i64::MAX` is refused, not lost
  on replicas (#592).** `TS.ADD`, `TS.MADD`, `TS.INCRBY` and `TS.DECRBY`
  took a time up to `u64::MAX`, replied one above `i64::MAX` as a negative
  number, and sent that to replicas and the AOF, which refused it: the
  master kept the sample, a replica and a restart lost it. As in
  RedisTimeSeries, a client's time is now `0` to `i64::MAX`. Times are sent
  to replicas and the AOF unsigned, and a log or master of 1.2.0 holding a
  larger one, or a `TS.INCRBY` time 1.2.0 logged as negative, is applied at
  the time 1.2.0 kept.
- **`DUMP` of a time series leaves out its compaction rules and source
  (#593).** `DUMP`, `RESTORE` and `MIGRATE` carried a series' rules and the
  series it is a compaction of, by key name, wherever it was restored: a
  copy fed the original's compaction, and a restored compaction kept a
  source that did not feed it. As in RedisTimeSeries, the payload now holds
  the samples, retention, chunk size, duplicate policy and labels, and no
  links to other keys; a restored series is found by its labels at once.
  `RESTORE` leaves them out of a payload that has them (one 1.2.0 made, or
  `MIGRATE` from a 1.2.0 node). An atomic slot migration (`CLUSTER
  MIGRATION`), which moves both ends of a rule together, keeps the rules.
  An atomic slot migration from a 1.2.0 node, as in a rolling upgrade,
  loses the moved series' rules: 1.2.0 sends them inside the `RESTORE`s,
  which leave them out, and sends no `TS.CREATERULE`. Make them again with
  `TS.CREATERULE` afterwards. And, as in RedisTimeSeries, a link left
  behind by `DEL`, `RESTORE … REPLACE`, `COPY … REPLACE` or `MIGRATE` of
  one of its series is dead: the source no longer feeds a destination that
  names another source, `TS.INFO` no longer shows it, `TS.DELETERULE`
  refuses it, and `TS.CREATERULE` gives the destination a new source,
  replacing a dead rule. `RENAME` and `RENAMENX` of a series now take its
  links and labels along, as in RedisTimeSeries: they stayed on the old
  name, so a series renamed was no longer found by `TS.QUERYINDEX`, and
  with this change its compaction would have stopped. `COPY` makes a series
  without links, found by its labels; the copy was not in the label index.
- **`TS.INCRBY` and `TS.DECRBY` make a series with the options given
  (#555).** `RETENTION`, `CHUNK_SIZE`, `DUPLICATE_POLICY` and `LABELS` were
  passed over, and a series either command created had the defaults and no
  labels. They now apply when the command creates the series, as in
  RedisTimeSeries, and the sample is added as `TS.ADD` adds one, so the
  series is trimmed to its retention; it never was.
- **The time series options take RedisTimeSeries's spellings, and a word
  that is not one no longer drops the options after it (#565).**
  `TS.CREATE`, `TS.ALTER`, `TS.ADD`, `TS.INCRBY` and `TS.DECRBY` took
  `CHUNK SIZE` but not `CHUNK_SIZE`, and a word they did not know ended the
  options with no error: `CHUNK_SIZE` and everything after it, `LABELS`
  too, was dropped. `CHUNK_SIZE` is read now, and a word that is no option
  is passed over and the options after it read, as RedisTimeSeries passes
  it over. A chunk size must be a multiple of 8 from 48 to 1048576, an
  `ENCODING` must be `COMPRESSED` or `UNCOMPRESSED`, and `IGNORE`, which
  KiviDB does not support, is refused. `CHUNK SIZE`, `ON DUPLICATE` and
  `DUPLICATE POLICY` are still accepted. `TS.ADD … ON_DUPLICATE policy`
  applies to that one sample, as in RedisTimeSeries, while KiviDB's older
  `ON DUPLICATE policy` still makes `policy` the series' own for good, as
  it did in 1.2.0. `TS.ALTER` sets what it is given: `RETENTION 0`,
  `CHUNK_SIZE 4096` and `LABELS` with no pairs were ignored. A `LABELS`
  list still ends at the next option's name, as in 1.2.0, where
  RedisTimeSeries takes every word after `LABELS` as a label: its
  `LABELS a b RETENTION 5` has a label `RETENTION=5` as well; `ON`,
  `CHUNK` and `DUPLICATE` end the list only when the word after them makes
  the option. A `TS.ADD` its duplicate policy refuses no longer changes the
  series' retention or policy, or trims it, on the master alone. A command
  replayed from an AOF, or sent by a master, is not refused for what 1.2.0
  accepted, so a log written by 1.2.0 replays whole; it replays under these
  rules, so after the first restart a series can differ from what 1.2.0
  held in memory: `TS.CREATE k FOO RETENTION 10` now has the retention, and
  trims, and `ON_DUPLICATE SUM` is now applied. A `TS.INCRBY` or
  `TS.DECRBY` record 1.2.0 wrote, or a 1.2.0 master sends, is read as 1.2.0
  read it: its time, no other option, no trim. 1.2.1 sends these commands
  with a lower-case `timestamp` and the time right after the value, which
  tells its records from 1.2.0's.
  - *Mixed versions:* a 1.2.0 replica of a 1.2.1 master applies the same
    commands the 1.2.0 way: a series its master made with `TS.INCRBY` or
    `TS.DECRBY` has the defaults and no labels on the replica, and
    `TS.ADD … ON_DUPLICATE policy LABELS …` on the master is a series
    with no labels there, so the replica keeps samples the master trims,
    and `TS.MGET`/`TS.MRANGE` by label miss it. Nothing is lost that
    1.2.0 itself would keep.
    Upgrade replicas before their master, as always, and this does not
    arise; a 1.2.1 replica of a 1.2.0 master reads its records as 1.2.0
    did.

- **Blocking commands in a script take what is there (#558).** Called from
  a script or a function, `BLPOP`, `BRPOP`, `BLMOVE`, `BRPOPLPUSH`,
  `BLMPOP`, `BZPOPMIN`, `BZPOPMAX` and `BZMPOP` answered nil without
  running, whatever the key held. They now run as their non-blocking form,
  as in Redis and as they already did inside `MULTI`: the element if there
  is one, their empty reply if not. A blocking pop now reaches replicas and
  the AOF as the pop it made (`BLPOP` as `LPOP` of the key it took from,
  `BZMPOP` as `ZPOPMIN key count`), as Redis sends it. A pop that takes
  nothing (a `BLPOP` that times out, an `LPOP` of a missing key), from a
  client or a script, is no longer sent, no longer counted as a change for
  `save`, and no longer fails a `WATCH` on its key, as in Redis.
- **`SWAPDB` fails only the watches on the swapped keys (#556).** It made
  every `EXEC` after a `WATCH` fail, in every database. As in Redis, it now
  fails a watch only on a key of the two databases it swaps that is in
  either of them, a key whose time is up counting as absent, and `SWAPDB`
  of a database with itself fails none.
- **A refused `FUNCTION FLUSH` keeps the libraries (#559).** It emptied the
  function store before it checked whether a script held the functions'
  VM. When one did, the reply was `BUSY` but the libraries were gone, on
  the master only. It now checks first, and a refused flush changes
  nothing.
- **`SPOP` with a count from a RESP3 client reaches replicas and the AOF.**
  Its reply is a set there, which was not read, so nothing was sent: the
  replicas, and a restart from the AOF, kept the members the master had
  popped. So too from a script after `redis.setresp(3)`. It is now sent as
  an `SREM` of the members popped, as from a RESP2 client.

- **`TTL`, `EXPIRETIME` and `HEXPIRETIME` round as Redis does (#557).**
  `TTL` rounded what was left up to the next second: `SET k v PX 1499` then
  `TTL k` gave 2 where Redis gives 1. It now rounds to the nearest second, a
  half up (`(ms + 500) / 1000`), and `EXPIRETIME` rounds the time of day to
  the nearest second too, where it cut it. A hash field's time rounds as
  Redis rounds it, which differs from a key's: `HTTL` up to the next second,
  as before, and now `HEXPIRETIME` up too, where it cut it (`HPEXPIREAT h
  4102444800001` reads back as 4102444801). Checked against Redis 8.4's
  `ttlGenericCommand` and `httlGenericCommand`.

- **A write that fails changes nothing, so replicas and the AOF stay in
  step (#551).** Only a write whose reply is not an error is sent to
  replicas and the append-only file. Three commands changed data and then
  failed, so the change stayed on the master alone. A replica, and a
  restart that replayed the AOF, never had it. `JSON.MSET` kept the
  triples before one that failed, for example on a new key with a path
  other than the root, or a key of another type. It now checks every
  triple, against what the triples before it leave, with every key it
  names locked, and writes only if all of them pass. As in RedisJSON, a
  key named twice sees what its earlier triple wrote. `XGROUP CREATE ...
  MKSTREAM` with an invalid ID kept the empty stream it had made. It now
  checks the ID first. `TS.ADD` of a sample that the BLOCK policy refuses
  kept the `RETENTION` and `DUPLICATE_POLICY` given with it, and the
  samples that retention trimmed. It now refuses the sample before
  changing anything.

- **Cluster admin commands answer as Redis does (#552, #553, #563).**
  - `CLUSTER FLUSHSLOTS` gives up only this node's own slots, and refuses
    with `ERR DB must be empty to perform CLUSTER FLUSHSLOTS.` while the node
    holds keys. It used to unassign every slot in the node's view, the other
    masters' too, and the node went to `cluster_state:fail`.
  - `CLUSTER ADDSLOTS` and `ADDSLOTSRANGE` check every slot first and
    claim none if one is busy or named twice. The slots before the busy one
    used to stay claimed, without being saved to `nodes.conf` or counted in
    `CLUSTER INFO`. `ADDSLOTSRANGE` with a start above its end now says
    `ERR start slot number N is greater than end slot number M`.
    A slot they claim is no longer `IMPORTING`, as in Redis.
  - `CLUSTER BUMPEPOCH` gives this node a config epoch above every other
    one, and replies `STILL <n>` when it has the highest already. It used to
    raise only the current epoch, and always said `BUMPED`.
  - `CLUSTER SET-CONFIG-EPOCH` is refused on a node that knows other nodes,
    and a negative epoch with `ERR Invalid config epoch specified`.
  - `CLUSTER COUNT-FAILURE-REPORTS` of a node this one does not know is
    `ERR Unknown node <id>`, not 0.
  - `CLUSTER GETKEYSINSLOT` with a count of 0 returns an empty array, not
    one key; a negative count is `ERR Invalid slot or number of keys`.
  - With `cluster-enabled no`, `CLUSTER MYID`, `COUNTKEYSINSLOT`,
    `GETKEYSINSLOT`, `READONLY`, `READWRITE` and `ASKING` reply
    `ERR This instance has cluster support disabled`.

- **`UNWATCH` inside `MULTI` is queued, and no longer lets `EXEC` run
  after a watched key changed (#550).** It ran at once and dropped the
  watches, so `WATCH k`, `MULTI`, ..., `UNWATCH`, then `EXEC` ran even
  though another client had written `k`, and that client's write was
  overwritten. `AUTH`, `HELLO`, `MONITOR`, `WAIT` and `WAITAOF` ran at once
  inside `MULTI` too (#499 for the last two). As in Redis 8, all six are now
  queued and run by `EXEC`. A queued `UNWATCH` answers `OK` and changes
  nothing. `AUTH` and `HELLO` change the user, the protocol and the name
  when `EXEC` runs them, and the commands after them in the transaction
  see the change. `MONITOR` is refused there with `ERR MONITOR isn't allowed
  for DENY BLOCKING client`. `WAIT` and `WAITAOF` answer at once, without
  waiting. `MULTI`, `EXEC`, `DISCARD`, `WATCH`, `UNWATCH` and `RESET` now
  check their number of arguments (`UNWATCH x` answered `OK`). Inside
  `MULTI` the wrong number also fails the transaction, and an `EXEC` with
  the wrong number discards it. Both I/O models.

- **More of MULTI as Redis does it.** `PSYNC` and `SYNC` inside `MULTI`
  handed the connection over as a replica. They are now refused with `ERR
  Command not allowed inside a transaction`, and the transaction with them.
  An `EXEC` the user's ACL rules refuse left the transaction open. It now
  discards it and its watches and answers `EXECABORT Transaction discarded
  because of: NOPERM ...`. A command with the wrong number of arguments, or
  one that does not exist, is refused for that before the ACL rules are
  checked, so the error says what is wrong. `HELLO 3 AUTH user wrong-password`
  answered `WRONGPASS` but switched the connection to RESP3 anyway. The
  protocol now changes only once the rest of `HELLO` is accepted. A command
  run by `EXEC` is written to the slow log under the client name it ran
  with. Before, the log used the name from before the transaction, even when
  a queued `CLIENT SETNAME` or `HELLO SETNAME` had changed it. Both I/O
  models.

- **A write fails only the watches on the keys it changed (#584).** A write
  failed the `WATCH` on every key it named, and told client-side caching
  of every one. As in Redis, it now does so for the keys it changed: of
  `BLPOP a b` (and the other pops from several keys) only the key it took
  from; of `SUNIONSTORE`, `ZUNIONSTORE`, `COPY`, `BITOP`, `PFMERGE`,
  `SORT … STORE`, `GEOSEARCHSTORE` and the like, the destination and not
  the sources; of `DEL`, the keys that were there. `MOVE`, and `COPY … DB`,
  now fail a watch on the key in the other database, which they did not.
  A write that changed nothing (`SET … NX` on a key that is there, a `COPY`
  that copied nothing) no longer tells caching clients either. As in Redis,
  `XREADGROUP`, `XACK`, `XCLAIM`, `XAUTOCLAIM`, `XSETID` and `XGROUP` (but
  a `CREATE … MKSTREAM`) no longer fail a watch on the stream or tell
  caching clients: they change its consumer groups, which Redis does not
  signal (#588).

- **`HELLO` and refused commands, as in Redis.** `HELLO` now takes its
  `AUTH` and `SETNAME` options in any order. It checks the name before it
  tries the password, writes a failed `AUTH` to the ACL log, and refuses
  every protocol version but 2 and 3 with `NOPROTO`. It used to take 0 and
  1 as 2. `HELLO 3 AUTH password`, without a user name, is now
  a syntax error, as in Redis. A command that does not exist is refused as
  unknown before the ACL rules are checked, and so is one inside `MULTI` that
  cannot be part of a transaction (`PSYNC`, `SYNC`). Neither goes to the ACL
  log. An `EXEC` refused before it runs is shown to `MONITOR`.
  `BGREWRITEAOF` and `FAILOVER` are queued inside `MULTI`, as in Redis,
  where they were refused. `AUTH` with more than a user and a password is a
  syntax error. A password is now any bytes, as in Redis: a `nopass` user
  takes one that is not UTF-8, and a user set by the hash of such bytes
  (`#<sha256>`) logs in with them. Before, such a password was read as an
  empty one. A user name that is not UTF-8 matches no user. Before, it was
  read as `default`. `ACL SETUSER` takes such a password too (`>` and
  `<`), where it answered `ERR invalid rule`.

- **The ACL log keeps what Redis's keeps.** A failed `AUTH` or `HELLO ...
  AUTH` is logged with the command as the object (`AUTH`, `HELLO`), not
  the user name. A refusal inside `MULTI` or `EXEC` has the context
  `multi`, and one inside a script has `lua`, where every entry said
  `toplevel`. A command refused for want of `AUTH` is no longer logged. An
  event like one of the ten newest entries (same reason, context, object
  and user, within 60 seconds) is counted in that entry, and moves its
  `timestamp-last-updated`, instead of adding another. `ACL LOG` answers
  as Redis does: the fields in Redis's order, `entry-id` (not `id`)
  counting from 0, `client-info` as `CLIENT INFO` describes the client,
  `age-seconds` as a double, and a map under RESP3. `acllog-max-len` is
  now a setting (default 128, 0 keeps nothing) in the configuration file,
  `CONFIG SET` and `CONFIG GET`, where it was accepted and ignored. A
  client that reads `ACL LOG` entries by position, or by the name `id`,
  needs to change. `ACL LOG` without a count gives the ten newest entries,
  as Redis does, where it gave them all. A negative count gives none, and
  more arguments are refused.

- **`HSET` is no longer slowed down by a lock every worker shared
  (#544).** Every `HSET`, `HMSET`, `HSETNX`, `HINCRBY` and
  `HINCRBYFLOAT` took the search indexes' lock twice to find out whether
  there was any index to update, even with no index defined. Taking that
  lock writes to it, so with many workers its cache line moved between
  cores on every write to a hash. How much this cost depended on where the
  allocator put the lock: after an unrelated change, `HSET` at pipeline 16
  on 16 vCPUs ran at 4.0M ops/s, against 4.46M in 1.2.0. Writes now check
  a flag that is changed only when an index is created or dropped, and
  take the lock only when an index exists. On the same machines `HSET`
  runs at about 4.9M ops/s, faster than in 1.2.0. Writes to indexed
  hashes behave as before.

- **Array indexes go up to 2^64 - 2 with every command, and are never
  reported negative (#554).** `ARSET` refused an index past `i64::MAX`
  while `ARMSET` took any up to 2^64 - 2, and `ARLEN` (and `ARINFO`'s
  `len`) of such an array came back negative, as did `ARSCAN`'s,
  `ARGREP`'s, `ARINSERT`'s and `ARNEXT`'s indexes past `i64::MAX`. As in
  Redis 8.10, `ARSET` now takes the same indexes as `ARMSET`, a run that
  would go past the last one fails with `ERR array index overflow` (it was
  `ERR index is out of range`), and an index or length past `i64::MAX` is
  sent as a big number in RESP3 and as its digits in a bulk string in
  RESP2. `ARINFO`'s `next-insert-index` is 0 once the insert cursor is
  used up, as in Redis.

- **JSON and search replies that differed from RedisJSON and RediSearch
  (#567).**
  - A JSON read through a legacy path (`.a`, not `$.a`) that matches
    nothing, or matches a value of the wrong type, answers as RedisJSON
    8.10 does; it was nil. `JSON.STRLEN`, `JSON.ARRLEN`, `JSON.ARRINDEX`,
    `JSON.RESP` and `JSON.DEBUG MEMORY` answer `ERR Path does not exist`
    for a path that matches nothing; `JSON.TYPE`, `JSON.OBJLEN` and
    `JSON.OBJKEYS` still answer nil. A value of the wrong type is
    `WRONGTYPE wrong type of path value - expected string` (`STRLEN`;
    `object` for `OBJLEN`, `array` for `ARRINDEX`, which said
    `ERR path is not an array`), or `ERR Path does not exist or not an
    array` (`ARRLEN`) and `... or not an object` (`OBJKEYS`). A JSONPath
    is unchanged.
  - `JSON.DEBUG MEMORY` reports the bytes the value takes in memory; it
    reported the length of its JSON text. Of a key that does not exist it
    answers 0 (legacy path) or an empty array (JSONPath); it was nil.
  - `FT.SPELLCHECK ... TERMS EXCLUDE dict`: a query word in the
    dictionary is spelled right and gets no entry, as in RediSearch. The
    dictionary's words were taken out of the index's words instead, so a
    word of both was reported misspelled.
  - `FT.CURSOR READ` and `DEL` find a cursor by an alias of its index, and
    by the index when the aggregation was run through an alias. They
    answered `Cursor not found`.
  - `FT.CONFIG HELP` describes each setting, in RediSearch's words; every
    description was empty.

- **More JSON and search replies as RedisJSON and RediSearch give them
  (#583).**
  - `JSON.ARRINDEX` of a key that does not exist answers `ERR Path does
    not exist`, by a legacy path or a JSONPath; it was nil.
  - `FT.SPELLCHECK` scores a suggestion by the share of the index's
    documents that hold it, as RediSearch does, written as Redis writes a
    double (`9.765625e-4` for one document of 1024); it scored the edit
    distance, with four decimals. A word that no document holds any more
    is no longer offered, nor counted as spelled right. In RESP3 the reply
    is RediSearch's map (`results`: each misspelled word to its
    suggestions, each a map of the word to its score as a double); it was
    the RESP2 arrays. A word of a `TERMS INCLUDE` dictionary
    is offered as a suggestion (scoring 0 when no document holds it), but
    a query word that is only in such a dictionary is still reported; it
    counted as spelled right. A dictionary named in `TERMS INCLUDE` or
    `EXCLUDE` that does not exist is the error `Dict does not exist:
    <name>`; it was passed over.
  - `FT.CONFIG HELP`'s descriptions are RediSearch's byte for byte,
    including three whose words its source runs together.

- **JSON keyspace events are announced as RedisJSON announces them
  (#575).** A JSON write that changed nothing announced its event anyway:
  `JSON.SET` whose `NX` or `XX` was not met, and a JSONPath that matched
  no value of the type the command works on (`JSON.TOGGLE`,
  `JSON.STRAPPEND`, `JSON.NUMINCRBY` and the array commands). It now
  announces nothing, as in RedisJSON. `JSON.FORGET` announces `json.del`,
  as RedisJSON's does; it was `json.forget`.

- **Small differences from Redis 8.10 in arguments, replies and errors
  (#561, #562, #564, #566, #576).** Checked against Redis 8.10.3.
  - `FLUSHALL` and `FLUSHDB` refuse anything but `ASYNC` or `SYNC` with
    `ERR syntax error`; an unknown word used to flush synchronously.
  - `WAIT` refuses a count or timeout that is not an integer, and a
    negative timeout (which used to wait for ever), inside `MULTI` too. On
    a replica it is refused, as in Redis; it waited for ever. Without
    replicas, `WAIT n timeout` with `n` above 0 now waits out its timeout
    and answers 0, as Redis does; it answered at once. A replica that
    connects while a `WAIT` waits is counted once it has caught up. Only
    replicas that are online and still connected are counted, a replica that
    reconnected is counted once, and one back by partial resync only once it
    has acknowledged the backlog it was sent. `WAIT 0` (and `WAIT` inside
    `MULTI`) answers the number of replicas that have what was written, not
    the number connected. A master that becomes a replica ends a waiting
    `WAIT` with Redis's `-UNBLOCKED` error and closes the connection. A
    client waiting in `WAIT` shows as blocked (`b` in `CLIENT LIST`,
    `blocked_clients`), and `CLIENT UNBLOCK` ends its wait. `CLIENT LIST`
    shows `b` for every blocked client.
  - `LOLWUT VERSION` takes an integer, as do the options of versions 5 and
    6.
  - `VSETATTR` answers 1, or 0 when there is no such key or element (it
    answered `OK`, or an error). `VRANDMEMBER` refuses a count that is not
    an integer and extra arguments; `VEMB` refuses any option but `RAW`.
  - `COMMAND INFO` gives RedisJSON's arity for the JSON commands (it gave
    -2 for most).
  - `XGROUP HELP`, `XINFO HELP` and `CLUSTER HELP` exist. An unknown
    subcommand of `XGROUP`, `XINFO`, `PUBSUB`, `SLOWLOG`, `MODULE`,
    `CLUSTER`, `FUNCTION`, `SCRIPT` and `LATENCY` gets Redis's
    `ERR unknown subcommand '<name>'. Try <COMMAND> HELP.`. `SLOWLOG HELP`
    lines are simple strings.
  - An `XGROUP` subcommand on a key that does not exist gets Redis's error;
    `XGROUP DESTROY` answered 0. `XGROUP CREATE` takes `MKSTREAM` and
    `ENTRIESREAD` only after the ID, so a key or group called `mkstream` no
    longer creates the stream, and refuses an ID that is not valid.
  - `SCRIPT KILL` and `FUNCTION KILL` with nothing running answer
    `NOTBUSY No scripts in execution right now.`; a command refused while a
    function runs names `FUNCTION KILL`.
  - `SCRIPT LOAD` compiles the script and refuses one that does not compile
    or has an unknown shebang flag, as Redis does; the error used to come
    at `EVALSHA`. `SCRIPT DEBUG` takes `YES`, `SYNC` or `NO` only.
  - `SSUBSCRIBE` and `SUNSUBSCRIBE` count shard channels only, and the
    other (un)subscribes count channels and patterns only; all three were
    added together.
  - The `XPENDING` summary lists consumers by name.
  - `CLIENT LIST` and `CLIENT INFO` show `e` for `CLIENT NO-EVICT on`, and
    `laddr` is the address the client connected to, not the bind address.
    `RESET` turns NO-EVICT off and forgets the connection's `HIMPORT`
    fieldsets.
  - `CONFIG RESETSTAT` no longer zeroes `rdb_changes_since_last_save`.
  - `LATENCY HISTORY` keeps 160 samples, one a second (the highest).
  - `RANDOMKEY` keeps looking past expired keys while there are live ones;
    it gave up after 64 and answered nil.
  - `HOTKEYS STOP` answers nil when nothing is collecting, including after
    `DURATION` has run out; it answered `OK` or an error.
  - **`GEORADIUS` and `GEORADIUSBYMEMBER` are now refused on a read-only
    replica** with `READONLY`, with or without `STORE`, as Redis refuses
    them; they used to run there when they did not store. An application
    that reads from replicas with them must switch to `GEORADIUS_RO` and
    `GEORADIUSBYMEMBER_RO` (or `GEOSEARCH`).
  - `ACL WHOAMI`, `ACL CAT`, `ACL GENPASS` and `ACL HELP` are no longer in
    `@admin` or `@dangerous`, so a user without `@admin` can run them.
  - Smaller texts: `BACKUP LIST x` names `backup|list`, and `MODULE LOAD`
    no longer points to a file that does not exist.

- **`JSON.NUMINCRBY` and `JSON.NUMMULTBY` refuse an integer overflow
  (#536).** Two integers whose result did not fit an `i64` gave a float,
  losing precision. They now fail with `ERR numeric overflow` and the
  document stays as it was, on every path, and an integer above `i64::MAX`
  counts as an integer. Redis 8.10.3 returns that error too, but it stores
  a `u64` for some array elements, gives a float for some integers above
  `i64::MAX`, and can leave a multi-match path half done. KiviDB does none
  of these. An append-only file written by 1.2.x may hold a command that
  overflowed into a float: on replay it is now refused, so the value stays
  the integer.

- **`JSON.NUMINCRBY` and `JSON.NUMMULTBY` keep a float result a float
  (#470).** A whole result was stored as an integer: `1.5 + 1.5` gave `3`
  where RedisJSON gives `3.0`, `JSON.TYPE` then said `integer`, and `-0.0`
  lost its sign. The result is now an integer only when both numbers are,
  so a client that reads such a result as an integer may need to change.
  An append-only file written by an earlier version replays to the new
  form, with the same numeric value. Checked against Redis 8.10.3.
- **`INFO commandstats` counts `WATCH`, `UNWATCH`, `HELLO`, `DISCARD`,
  `RESET` and `AUTH` (#388).** The connection answered them itself and left
  them out, so `cmdstat_watch`, `cmdstat_hello` and the others were missing,
  on both I/O models.

- **A failover of the source during an atomic slot migration no longer
  loses acknowledged writes (#516).** With `CLUSTER FAILOVER` sent to the
  source's replica while `CLUSTER MIGRATION IMPORT` ran, the replica took
  the source's slots over, the moving ones too, and served writes to them.
  The old master, a replica by then, went on with the migration and handed
  the slots over from its own dataset, and the destination took them at a
  newer epoch. The writes the new master had acknowledged to them were lost:
  those since its promotion, which the migration's stream never carried, and
  those it took until it heard of the destination's claim, deleted with the
  slots. A reproduction (six local nodes, the failover 0 to 100 ms after the
  import began) lost 650 to 8,000 acknowledged writes in each of 5 runs;
  1.2.0 has the same bug. Now a failover and a handover exclude each other.
  The source hands slots over only while it is still the master it was when
  the migration began, with the same dataset and config epoch, and no
  failover of it has begun in the time an election can take: otherwise it
  gives the attempt up, and the destination drops what it received and
  imports the slots again, from their owner then. The destination takes
  slots over only from their owner as it sees it, and not in that time
  after it voted for a replica of that owner; such a vote gives the imports
  from that owner up. What a given-up attempt's source still sends is
  refused, so nothing of it lands in the next attempt.

  One thing an operator sees: during a handover, and for 3 s after one
  (three heartbeats, for the replicas to hear which slots moved), `CLUSTER
  FAILOVER` on a replica of the source still replies `OK`, but the failover
  does not happen. The source logs why ("Manual failover requested by …
  refused"), and so does the replica. Ask again a few seconds later.
  `CLUSTER FAILOVER TAKEOVER`, which asks no one, is as before.

- **`appendfsync always` syncs each write to disk before it is
  acknowledged, as in Redis (#513).** It was accepted and did nothing: the
  configuration file warned that it had no effect, `CONFIG SET appendfsync
  always` replied `OK`, `--appendfsync always` was refused as an unknown
  option, and the append-only file was synced once a second whatever was
  asked. A power failure or a kernel crash could lose up to a second of
  writes their clients had been told were made (a `kill -9` lost none:
  replies already waited for the write to the file, #147). Under `always` a
  reply now waits until its write is synced. Connections waiting at the
  same time share one sync, as they share one write. It costs writes a
  second, as in Redis; `everysec` stays the default and is unchanged. Under
  `always`, `aof-ack-after-write no` has no effect, a reply waits for its
  sync however long the disk takes, and a failed write or sync stops the
  server rather than acknowledge a write that is not on disk, as Redis
  does. `appendfsync no` still syncs once a second.

- **A hash field past its TTL now goes the same way on the master, its
  replicas and the AOF (#415).** Each removed such a field by its own
  clock, and the master sent nothing of it: a replica that lagged, or the
  AOF replayed after a restart, applied the writes the master made while
  the field lived (`HINCRBY`, `HPERSIST`, `HSETNX`, `SORT … STORE` by it)
  after it was gone, and kept another hash or list than the master's. Now
  only the master removes a field for its time, and sends its removal on
  as an `HDEL` (a `DEL` of the hash if that empties it), ahead of the
  write that found the field due. A replica, and the AOF as it is
  replayed, keep the field until that `HDEL`; a replica hides it from its
  readers meanwhile. A master says it does this with
  `kividb_expired_fields_propagated:1` in `INFO`.
  - *Mixed versions:* a 1.2.0 node, master or replica, still removes
    fields by its own clock. A 1.2.0 master sends no `HDEL` for a field,
    so a 1.2.1 replica of it removes fields by its own clock too, and a
    1.2.0 replica of a 1.2.1 master removes a field at its time without
    waiting for the master's `HDEL`. The gap above stays while any node of
    the set is 1.2.0, and closes once the master, upgraded after its
    replicas, is 1.2.1 too.
  - *AOFs from 1.2.0* hold no `HDEL` for the fields that expired, so a
    replay of one need not give back what 1.2.0 held where a write came
    after a field's time. Run `BGREWRITEAOF` once after upgrading, so that
    the AOF holds the dataset as it now is. A divergence already made, by
    an earlier replay or a replica, is not undone by this.
  - *Loading:* a field past its time in a KiviDB or Redis RDB file, a
    Valkey, Dragonfly or KeyDB file, a full sync or a `RESTORE` payload is
    loaded with its deadline and expired afterwards, on a master with its
    `HDEL`, rather than dropped as it was read.
  - *`SORT` by a hash field:* a `SORT` or `SORT … STORE` whose `BY` or
    `GET` pattern reads a hash field (`h->f`) now runs alone, as a script
    does, so no other write can fall between its removal of a due field and
    the `HDEL` it sends. A script held to a hash tag under
    `lua-parallel-scripts` gets an error for a `SORT` or `SORT_RO` whose
    `BY` or `GET` pattern can name keys outside its tag, as it already did
    for `KEYS` and `SCAN`.
  - *Cost:* `HSETEX` no longer builds the form it is replicated in
    (`HSETEX key PXAT <ms> FIELDS …`, a copy of every field and value)
    when no replica, AOF or backup reads the write stream, and finds the
    fields due under the lookup it writes under rather than a lookup of
    its own (#543). `HSETEX` of a field with a TTL costs 22% fewer
    instructions a command than without this (14,392 against 18,600, one
    worker thread, pipeline 16), and as many in KiviDB's own code as in
    1.2.0; 7-9% fewer with an AOF or a replica. `HSET` and `HGET` are
    unchanged.

- **The `MEMORY USAGE` accuracy tests no longer fail now and then with
  `Connection reset by peer`.** They found a free port for each server with
  a socket that listened on it. A server another test of the same file was
  starting held a copy of that socket from its fork to its exec, took the
  connection meant for the test's own server, and reset it at the exec:
  6 runs in 240 of `tests/memory_usage_zset.rs` failed so, on any of its
  tests, at their first command. The server was not involved. The probe now
  binds and never listens, as every other test file's does: 0 in 480
  (#506).

- **`memory_usage_of_a_key_stays_put_when_other_keys_come_and_go` no
  longer times out on a slow run.** It deleted 200,000 keys, read
  `used_memory`, and waited for the background sweep that shrinks the
  shards' tables to bring it lower. On a slow or busy run, on x86_64 and
  arm64 alike, a sweep had already shrunk them during the deletions, and
  the wait ran out. The sweep is now held off (`DEBUG SET-ACTIVE-EXPIRE 0`)
  until the deletions have been read, and the test checks the same things:
  the tables do shrink afterwards, and the keys' `MEMORY USAGE` stays put
  throughout (#508).

- **A file that is not a whole snapshot no longer starts the server on
  part of the data, or none.** `--preload-file rdb:` of a Dragonfly
  snapshot in Dragonfly's own format logged `preload-file: 0 keys from the
  base snapshot` and started an empty server. That format is a summary
  file (`dump-<time>-summary.dfs`), with no keys, and a file for each
  shard (`dump-<time>-0000.dfs`, ...), and each is an RDB file: the summary
  loaded as an empty dataset, and a shard's file as that shard's keys
  alone. `--preload-file` now refuses a file whose name ends in `.dfs`,
  from any Dragonfly. A renamed file of Dragonfly 1.32 or later is refused
  by the fields Dragonfly writes only in these files, by `--preload-file`,
  by `dump.rdb` at startup and by a full sync. A renamed summary of an
  earlier Dragonfly is refused by `--preload-file` as a file Dragonfly
  wrote with no keys in it. A renamed shard file of an earlier Dragonfly
  holds nothing that tells it from an RDB file of those keys, and is
  loaded; its keys are only that shard's. The messages say to save an RDB
  file with Dragonfly's `SAVE RDB` and load that; RDB files from Dragonfly
  2.1 and 1.31 load. An RDB file's checksum is now checked, as Redis
  checks it, unless `rdbchecksum no` is set, and a file that ends before
  its checksum, has the wrong one, or has a version that is not a number
  is refused; one cut short anywhere else was already. A KiviDB snapshot
  cut short between two keys loaded the keys before the cut, or none when
  it ended after its header: it is now refused, as a replica already
  refused such a full sync. Where the server refuses a file at startup, it
  does not start and leaves the data directory as it was; a replica
  refuses such a full sync from a Redis master and keeps its dataset
  (#444).

- **A KiviDB snapshot cut short after its last database no longer loads
  without its TTLs, function libraries or indexes.** A `dump.kdb` cut
  inside its index, HNSW graph or index alias section loaded with a
  warning, and the server started without its search and vector indexes,
  and without the key TTLs and libraries stored after the cut. Such an
  image is now refused wherever one is read: `dump.kdb` and the AOF's
  preamble at startup, `--preload-file`, and a full sync, where the
  replica keeps its dataset. One that ends inside any section, or inside a
  section's eight-byte magic, is refused with a message that says which
  section it is cut short in. An index, HNSW or alias section that is all
  there but cannot be used (an index name that is not UTF-8) is now
  refused too. It was passed over with a warning, the indexes were lost,
  and so was everything stored after it, which in the images of 1.0 to
  1.2.0 is every TTL and function library; no KiviDB writes such a
  section. A section this release does not know still ends the reading
  there, so a whole image from a later release loads (#474).

- **Fix `MEMORY USAGE` estimates for sets, hashes, and sorted sets.**
  Estimates for sets, hashes, field-TTL hashes, and sorted sets now track
  `used_memory` more accurately. After mass deletions, approximately 3–4%
  of retained shard-table memory may remain unattributed to individual keys.
  `SAMPLES 0` on large sorted sets is slower due to more complete accounting.
  ([#311](https://github.com/kividbio/kividb/issues/311),
  by [@Parikalp-Bhardwaj](https://github.com/Parikalp-Bhardwaj)).

- Fixed `WAIT` and `WAITAOF` starving socket I/O under `--io-model uring`, which could make `WAIT` time out or hang with timeout 0 when the replica shared the waiting client's worker (#498).

- **A negative Unix time no longer deletes hash fields.** `HEXPIREAT` and
  `HPEXPIREAT` with a time below 0, and `HGETEX` and `HSETEX` with a
  negative `EXAT` or `PXAT`, took it as a time that had passed and deleted
  the fields. Redis keeps them and refuses the command with `ERR invalid
  expire time, must be >= 0`, and so does KiviDB now. A time of 0 is still
  taken, and the fields go, as in Redis (#486).

  **Upgrade note:** 1.2.0 logged and sent such a command as it came. An
  AOF it wrote, or the stream of a 1.2.0 master, is still applied as 1.2.0
  applied it, so the fields it deleted stay deleted.

- **A replica set to `replica-priority 0` is no longer promoted by
  Sentinel.** `CONFIG SET replica-priority` and the config file took the
  setting and `CONFIG GET` gave it back, but `INFO replication` always
  reported `slave_priority:100`, which is what Sentinel reads to choose the
  replica to promote, and it promoted one set to 0. `INFO` now reports the
  priority set, from `CONFIG SET` under either of its names
  (`replica-priority`, `slave-priority`), the config file or the new
  `--replica-priority` flag, and `CONFIG REWRITE` keeps it.
  `replica-announced` likewise now reaches `INFO replication` as
  `replica_announced`, which Sentinel reads to leave a replica out of
  `SENTINEL REPLICAS` (#443).

- **A hash field's expiry is kept to the millisecond when KiviDB saves and
  loads the hash.** After a restart from a snapshot or the AOF's preamble,
  a full sync from a KiviDB master, or a `RESTORE` or `MIGRATE` between
  KiviDB servers, `HPEXPIRETIME` of a field was often 1 ms off what it
  had been set to, later or earlier. A field's deadline is converted
  between the server's clock and Unix milliseconds when a hash is written
  out and read back in, and each conversion cut the time now to a whole
  millisecond first. It is now converted to the nanosecond both ways, and
  a field set with `HPEXPIREAT t` reads back as `t`. (Redis and Valkey
  files and `HSETEX ... PXAT` are the entry *Hash field TTLs read back to
  the millisecond*, below; they now use the same conversion.) (#448)

  A field's time to live is also checked as Redis checks it: a deadline
  past 2^46 - 1 ms after the epoch (the year 4199), given to `HEXPIRE`,
  `HPEXPIRE`, `HEXPIREAT`, `HPEXPIREAT`, `HGETEX` or `HSETEX` as a time to
  live or a Unix time, is refused with `ERR invalid expire time in
  '<command>' command`. KiviDB took any: `HEXPIRE h 18446744073709552
  FIELDS 1 f` was saved as a moment from then, so the field was gone after
  a restart, a full sync, `RESTORE` or `MIGRATE`, and `HEXPIRE h
  9223372036854775807 FIELDS 1 f` panicked and closed the client's
  connection, with no reply; the server kept running.

- **A search index is seen only from its own database.** `FT._LIST`
  listed the indexes of every database, and the commands that name an
  index found one of another database: from database 1, `FT.SEARCH`
  searched database 0's index, `FT.DROPINDEX` dropped it, and
  `FT.ALIASUPDATE` moved database 0's alias to database 1's index.
  `FT._LIST` now lists the selected database's indexes, and from another
  database an index, or an alias of one, is not there: `FT.INFO`,
  `FT.SEARCH`, `FT.AGGREGATE`, `FT.DROPINDEX`, `FT.ALTER`, `FT.ALIASADD`,
  `FT.DEBUG` and the other commands that name one reply `Index not found`,
  `FT.ALIASDEL` replies `Alias does not exist`, and `FT.ALIASUPDATE` of
  another database's alias replies `Alias already exists`. Index names
  are still one namespace for all databases: `FT.CREATE` of a name
  another database has is still refused with `Index already exists`
  (#447).

  **Upgrade note:** an AOF written by 1.2.0, or the stream of a 1.2.0
  master, may hold an `FT.ALTER`, `FT.ALIASADD`, `FT.ALIASDEL`,
  `FT.ALIASUPDATE` or `FT.SYNUPDATE` sent from one database for an index,
  or an alias, of another. 1.2.0 wrote these under the client's database.
  1.2.1 refuses them when it replays or applies them, as it refuses them
  from a client, and the index is left as it was: not altered, given or
  rid of the alias, or given the synonyms. A 1.2.1 replica of a 1.2.0
  master, or 1.2.1 started on a 1.2.0 AOF, can so be without a field, an
  alias or synonyms its master has, or keep an alias its master deleted.
  Upgrade replicas before their master, as always (a 1.2.0 replica cannot
  full-sync from a 1.2.1 master that holds a key that is not UTF-8 or the
  empty key). Once the master is upgraded too, where it matters, check
  such an index with `FT.INFO` from its own database and repeat what is
  missing there. `FT.DROPINDEX` is not affected: 1.2.0 wrote it under the
  index's own database, so 1.2.1 drops the index as 1.2.0 did.

- **RDB files from Redis Stack 6.2 load.** Redis Stack 6.2 writes
  RedisGraph's module data (`graphdata`) into every RDB file, with or
  without graphs, and KiviDB refused the whole file, so a `dump.rdb` of
  Redis Stack 6.2 could not be moved in at all. That module data is now
  read past, as the search module's is. A graph itself, a key of module
  type `graphdata`, is still refused, and so is the file that holds it.

- **A snapshot holding the empty key can be loaded.** Redis allows the
  key `""`, and so does KiviDB, but in a KiviDB snapshot a key length of 0
  marks the end of a database, and the empty key was written with that
  length. The next start failed (`dump.kdb cannot be loaded: failed to
  fill whole buffer`, or `bad key utf8`), as did a start from an AOF
  whose checkpoint or preamble held the key, and a replica's full sync
  (the replica kept its old data and never came up). When the key was in
  the last database (always, with `databases 1`), the start or the sync
  did not fail: it went on without the rest of that database, and
  without what a snapshot keeps after its databases: times to live,
  search index definitions and function libraries. Any client that could
  write could do this. The empty key is now written with a length no key
  can have, followed by no bytes, and read back as the empty key; images
  without an empty key are written as before. A snapshot that 1.2.0 wrote
  with the empty key, as `dump.kdb`, an AOF checkpoint or preamble, or a
  1.2.0 master's full sync, now loads: the key is looked for where 1.2.0
  put it. In the last database that is certain. Before it, an image that
  does not load as 1.2.1 writes it is read again, a bounded number of
  times, with the key in each place it could be. One that none of these
  readings loads is refused as before; so is one that more than one of
  them loads, or that could not be read every way it can be, with an
  error that says so and what to do: restore the data from another copy
  (an AOF, a replica or a backup), or for a full sync, upgrade the master
  to 1.2.1. An image that goes on past its databases with bytes that are
  not a section is refused, rather than loaded without them.
  Empty hash fields, set and sorted set members and list elements were
  never affected (#441).

  **Upgrade note:** a snapshot that 1.2.1 writes with the empty key needs
  1.2.1 or later to load. 1.2.0 takes the new length for that of a key of
  4 GiB and, all but certainly, refuses the file at startup and leaves it
  as it is; it may first read up to 4 GiB of it. A 1.2.0 replica refuses
  the full sync of a 1.2.1 master that holds the empty key, keeps its own
  data, and asks again every second, each time a full sync for the master
  to make: upgrade replicas before their master. A 1.2.1 replica of a
  1.2.0 master loads its full sync.

- **`CONFIG REWRITE` no longer writes a config file the server was not
  started from.** A server started without one, because its `--configfile`
  path (by default `/etc/kividb/kividb.conf`) did not exist, created the
  file on `CONFIG REWRITE`, with its `port`, `replicaof` and every other
  setting in it. The next server started with the same path, which for the
  default path is any server on the host started without a config file of
  its own, loaded it. Sentinel sends `REPLICAOF` and then `CONFIG REWRITE`
  to each replica it reconfigures, and this way turned unrelated servers
  into replicas whose data a full sync then replaced. As in Redis, a server
  that was not started from a config file now replies `ERR The server is
  running without a config file` and writes nothing, and `INFO server`
  shows its `config_file` as empty. A server started from a file, even an
  empty one, rewrites it as before; the packages install
  `/etc/kividb/kividb.conf`, and the Kubernetes operator starts every
  server from one. To use `CONFIG REWRITE` on a server started without a
  file (the Docker image, for one), start it with `--configfile` pointing
  at a file that exists. A host where an earlier version already created
  the file this way still has it: look for a `/etc/kividb/kividb.conf`
  that holds a `replicaof` line nobody wrote, and delete or fix it (#442).

- **JSON numbers keep every digit.** A number that needs 17 significant
  digits was often read as the double next to it: `JSON.SET k $
  13.326500000000001` then `JSON.GET k` gave `13.3265`, and 435 of 2,000
  random doubles changed. JSON text was read with a parser that is fast
  but not exact; it is now read exactly, so every finite double comes back
  as it was sent, written the shortest way that reads back the same, by
  `JSON.GET`, `JSON.MGET`, `JSON.NUMINCRBY`, `JSON.NUMMULTBY` and RESP3
  replies, and after `DUMP` and `RESTORE`, a restart from a snapshot or
  the AOF, and replication. A NUMERIC field of a JSON index holds the same
  double. Numbers already stored are read exactly from then on: a
  document saved by 1.2.0 comes back with the numbers 1.2.0 held, and the
  AOF's `JSON.SET`s, replayed, give the numbers that were sent (#445).

- **An RDB file's databases past 15 no longer merge into database 0.** The
  RDB reader put the keys of every database numbered 16 or more into
  database 0, beside that database's own keys, and where two had the same
  name one overwrote the other, without a word. A file saved by Redis,
  Valkey, KeyDB or Dragonfly with more than 16 databases now loads each key
  into its own database when the server has that many (`databases`), and
  is refused otherwise, with a message that names the database and the
  `databases` to start with. This holds for `--preload-file`, the base file
  of an `aof:` preload, `dump.rdb` at startup and a full sync from a Redis,
  Valkey, KeyDB or Dragonfly master; a replica refuses such a full sync
  and keeps its dataset (#477).

- **A KiviDB snapshot's databases past the server's are no longer dropped.**
  A `dump.kdb` saved by a server with more databases than this one had the
  databases past them dropped without a word, and the log's key count left
  them out: in `dump.kdb` at startup, the AOF's preamble, a `--preload-file`
  of a KiviDB snapshot or the base file of an `aof:` preload, and a full
  sync from a KiviDB master. The replica's check that a full sync is whole
  before it drops its old dataset counted the keys it was about to lose. As
  for an RDB file, such a snapshot now loads into the server's databases
  when there are enough, and is refused otherwise, naming the database and
  the `databases` to start with, as is one with a search index in such a
  database; a replica refuses such a full sync before it lets go of its
  dataset, and keeps it. A snapshot of KiviDB 1.2.0 with the empty key
  before its last database is still read again where 1.2.0 put it before
  it is refused. A database number of 65536 or more is called more likely
  a damaged file than given as advice, and `--databases 0` is refused on
  the command line as it was in a config file (#482).

- **A Lua script's `false` is a RESP3 null to a RESP3 client (#431).** A
  script's `false`, which is also what `redis.call` gives back for a nil
  reply (a `GET` of a missing key), was sent as RESP2's `$-1` to a client
  that had sent `HELLO 3`, at the top level and inside a table. Redis sends
  RESP3's `_`. redis-py 8, which speaks RESP3 by default, refused the reply
  with `Protocol Error: b'1'`, so every Celery 5.7 chord failed and never
  completed unless the result backend was put on RESP2 (`?protocol=2`).
  `EVAL`, `EVALSHA`, their `_RO` forms, `FCALL` and `FCALL_RO` now answer
  as Redis does: under the script's default RESP2, `false` and `nil` are
  the null of the client's protocol and `true` is `1`. Under
  `redis.setresp(3)`, a Lua boolean is `#t`/`#f` to a RESP3 client and
  `1`/`0` to a RESP2 one; `redis.call`'s null reply is a Lua `nil`, not
  `false`; and doubles, maps and sets (`{double=…}`, `{map=…}`,
  `{set=…}`) are shaped for the client's protocol, so a RESP2 client no
  longer gets RESP3 types. A status (`{ok=…}`) is sent with its bytes as
  they are and its line breaks as spaces, as in Redis, to RESP2 clients
  too: a line break in one split the reply in two. Apart from that, RESP2
  clients get the same bytes as before for scripts that do not call
  `redis.setresp(3)`.

- **Hash field TTLs read back to the millisecond.** A field TTL loaded from
  a Redis 7.4+ RDB file, full sync or `DUMP` payload, or set with `HSETEX
  ... EXAT` or `PXAT`, often read back with `HPEXPIRETIME` one millisecond
  later than it was set: the time left was worked out from the clock in
  whole milliseconds. Redis and Valkey send `HSETEX` with `PXAT` to their
  replicas, so a KiviDB replica of either drifted by that millisecond. It
  is now worked out to the nanosecond, as `HPEXPIREAT` does (#449).

- **A write in database 0 could reach replicas and the AOF in another
  database.** Until a client selects a database other than 0, writes go out
  with no `SELECT` of their own. The first client to select another
  database switches every write to carrying one, and was meant to wait out
  the writes already on their way first. It did not: a database-0 write
  running at that moment could be sent after that client's `SELECT`, and a
  replica, or a replay of the AOF after a restart, then applied it in the
  other database. The first `SELECT` of a database other than 0 now waits
  for those writes; nothing changes after it, or on a server that only uses
  database 0. The same could happen when a key in another database, put
  there with `MOVE`, `COPY ... DB`, `SWAPDB` or a loaded dataset, was
  evicted, or deleted by `FT.DROPINDEX ... DD`, before any client had left
  database 0: that deletion now goes out with a `SELECT` back to 0, as the
  deletion of an expired key does. A script running beside others
  (`lua-parallel-scripts`) can't make that first switch, and its `SELECT`
  of another database is refused until a client has selected one (#423).

- **`SELECT` is no longer refused or held as a write.** Past `maxmemory`
  under `noeviction` it was refused with `OOM`, a master without enough
  good replicas (`min-replicas-to-write`) refused it with `NOREPLICAS`, and
  `CLIENT PAUSE WRITE` held it until the pause ended, and with it a
  transaction that only selected a database and read. `SELECT` is sent to
  replicas and the AOF, so that they follow the switch of database, but it
  writes nothing: as in Redis, it now runs in all three cases. While writes
  are paused it is kept out of the replication stream and the AOF, which
  keeps the offset still for a failover; the next write in another database
  carries its own `SELECT` (#411).

- **A sorted set with a NaN score is refused when it is restored or
  loaded.** No command makes one, but `RESTORE` of a crafted payload took
  one, and so did loading a snapshot, the AOF's preamble, a full sync from a
  master or a Redis RDB file. Its order put the NaN above `+inf`, so
  `ZCOUNT -inf +inf` and the other unbounded score ranges counted a member
  the rest of the code assumes cannot exist. As in Redis, `RESTORE` now
  replies `ERR Bad data format`, and loading fails with `Zset with NAN score
  detected` (naming the key, for a KiviDB snapshot). Infinite scores load
  as before (#414).

  **Upgrade note:** a server that refuses such a key refuses to start
  rather than start without it, so a 1.2.0 server holding one (it can
  only have come from a crafted `RESTORE` or snapshot) won't start after
  the upgrade if the key is in its snapshot or AOF preamble. On 1.2.0,
  find such keys first (`ZRANGE key 0 -1 WITHSCORES` shows `nan`) and
  delete them before upgrading.

- **Score-range bounds are read as Redis reads them.** `ZCOUNT`,
  `ZRANGEBYSCORE`, `ZREVRANGEBYSCORE`, `ZREMRANGEBYSCORE`, and `ZRANGE` and
  `ZRANGESTORE` with `BYSCORE` refused an empty bound, `(` alone and a
  number too large for a double such as `1e400`, with `ERR min or max is
  not a float`. Redis takes an empty bound as 0, `(` as an open 0, and
  `1e400` and `-1e400` as `+inf` and `-inf`, and so does KiviDB now. It
  also skips space before a bound's number, as Redis does. A bound with
  bytes that are not UTF-8 is refused as one that is not a float (`ZCOUNT`
  said `ERR min must be UTF-8`). Scores given to `ZADD` and `ZINCRBY` are
  read as before (#413).

- **`@connection` holds what it holds in Redis (#392).** It had only
  `AUTH`, `CLIENT`, `ECHO`, `HELLO`, `PING`, `QUIT` and `RESET`. It now
  also has `COMMAND` and all its subcommands, `SELECT`, `READONLY`,
  `READWRITE`, `ASKING`, `WAIT` and `WAITAOF`, as in Redis 7.0 and later
  and Valkey. redis-py's cluster client runs `COMMAND` when it connects, so a
  user given `+@connection` and not `+command` (as OpenViking's gateway
  CI sets one up) could not open a cluster connection: `NoPermissionError:
  User ... has no permissions to run the 'command' command`. `WAIT` and
  `WAITAOF` are no longer in `@keyspace`, `@generic` and `@read`, nor
  `SELECT` in `@write`, where Redis does not have them (a user of
  `+@all -@write` may now `SELECT`, as in Redis). `COMMAND INFO` now
  reports only categories Redis has: `COMMAND` is `@slow @connection`,
  as in Redis, not `@server @slow`. KiviDB's own `@cluster` and `@server`
  keep the commands they had, for `ACL SETUSER` and `ACL CAT`.

  **Upgrade note:** ACL rules are checked when a command runs, so these
  changes apply to existing users as soon as the server is upgraded.
  - A user with `+@write` but not `+@connection` (or `+@all`) can no
    longer `SELECT`. Add `+select`.
  - A user with `+@read`, `+@keyspace` or `+@generic` but not
    `+@connection` can no longer run `WAIT` or `WAITAOF`. Add
    `+wait +waitaof`.
  - A user of `+@all -@write`, or of the `readonly` shorthand, may now
    `SELECT`, as in Redis.

- **`SCORE` and `SCORE_FIELD` now agree with Redis 8.10.2 for hash and JSON
  documents**, including f32 rounding, special values, negative scores and
  cluster `-inf` filtering. Both settings also survive snapshots.
  (#247, by [@Sourabh-ctrl](https://github.com/Sourabh-ctrl))

- **`ZREM` no longer scans the whole sorted set for each member it removes.**
  Removing a member is now O(log N) instead of O(N)
  ([#386](https://github.com/kividbio/kividb/issues/386),
  by [@Parikalp-Bhardwaj](https://github.com/Parikalp-Bhardwaj)).
  
- **A client that goes while it is blocked no longer takes the next
  element (#384).** On the io_uring I/O model (the default on Linux), a
  client blocked in `BLPOP`, `BRPOPLPUSH`, `BLMOVE`, `BZPOPMIN`,
  `XREADGROUP … BLOCK` or any other blocking command, that had sent more
  bytes behind it and then closed its connection, was not seen to go. It
  stayed in line until its timeout (for ever with timeout 0), kept its
  connection, and took the next element pushed to its key, which nobody
  received: lost with `BLPOP`, moved for a dead worker with `BRPOPLPUSH`,
  left pending for a gone consumer with `XREADGROUP`. Bull, which n8n's
  queue mode uses, does exactly this whenever a worker pauses or stops.
  The connection loop now watches a blocked client's socket for its end
  (`POLLRDHUP`) whatever it has sent, so it is let go and its connection
  closed as soon as the end arrives, as Redis does; the tokio I/O model
  already did. On both I/O models a client woken for an element checks
  first that it is still there, and a command whose client has gone leaves
  the line without taking anything. A client that closes while
  `CLIENT PAUSE` holds its command, or while it waits in `WAIT` or
  `WAITAOF`, is let go too, and the held command is not run after the
  pause: a blocking pop held by a pause used to run when it ended, and
  take an element for nobody. A command the pause does not hold still
  runs, as a fire-and-forget `LPUSH` sent as a pause ends does in Redis.
  A client woken for an element whose command is refused before it looks
  at the key (`OOM`, `READONLY` after a failover, a pause it then closes
  in) now passes its turn to the client behind it; it used to keep the
  turn, and the element waited in the list, with clients blocked on it,
  for the next write. On the tokio I/O model, a client that keeps sending
  while it waits is closed once what it sent passes
  `client-query-buffer-limit`, as Redis closes one; it used to be read
  into memory without end.
- **Follow-ups to the fix above (#384).** A blocked client woken as a
  pause ended, kept a moment at the pause gate while the clients the pause
  let go went on, and closing then, could still be given the element: its
  socket is now looked at again once the gate lets it through. A woken
  client whose command is refused (`OOM`, `READONLY`) passes its turn on
  as soon as the refusal is answered, not when the commands pipelined
  behind it are done: a `WAIT` behind it used to keep the element from the
  client next in line for as long as it waited. A blocking command that is
  answered at once no longer pays for the bookkeeping of one that waits.
- **A replica could stop for good while it saved (#373).** The replica
  entered the command gate while holding its own apply lock, which `SAVE`
  (and a promotion, `REPLICAOF NO ONE`) waits for while holding the gate.
  Two cases deadlocked. A write from the master that touches keys of several
  shards (`COPY`, `RENAME`, `SMOVE`, `LMOVE` and the like, across shards)
  takes the gate alone, and waited for the `SAVE`. And a read-only script
  run on the replica (`EVAL_RO`, `FCALL_RO`) takes the gate alone slot by
  slot: it waited for the `SAVE`'s slot, and the replica's next write waited
  behind the script. In both, the replica answered no command, applied
  nothing more and acknowledged nothing, its master dropped it, and it could
  not shut down. The replica now enters the gate before taking its lock,
  alone for a write that needs it, as it already did for a transaction, and
  so does the final save at shutdown. A write from the master now also waits
  for a script on the replica that has run past its time limit, as a
  transaction from the master did; it was refused with `BUSY`, logged, and
  not applied, and the replica's data went its own way.
- **A panic in active defrag no longer stops it silently (#358, #370).**
  Active defrag runs on a thread of its own, and release builds unwind on a
  panic. Had anything in a pass panicked, that thread alone would have
  ended: the server went on, `active_defrag_running` stayed 1, the slabs the
  pass was emptying were never used again for new values, and nothing was
  compacted until a restart. Each pass now runs inside `catch_unwind`. A
  panic is logged at `ERROR` with its message and the file and line it
  came from (in the log file too, not only on stderr), the slabs the pass
  was emptying are put back in use, and the next pass comes after 1
  second, then 2, 4 and 8. Should putting them back panic as well, the
  line says so, and those left are put back at the next tick, on or off.
  Every value stays where its key points: a value being copied keeps its
  old place, and the copy is freed (#356); the values moved before the
  panic are counted in `active_defrag_hits`. After 5 passes in a row
  panic, with none ending between them, active defrag turns itself off,
  with one `ERROR` line saying that `CONFIG SET activedefrag yes` turns it
  back on; `CONFIG GET activedefrag` then says `no`, and MEMORY DOCTOR
  says so when fragmentation is high. Only turning it on from off starts the count afresh: a
  `CONFIG SET activedefrag yes` sent while it is on, as a configuration
  loop does, changes nothing. Two new fields in `INFO memory`:
  `active_defrag_panics`, the passes that panicked, and
  `active_defrag_disabled_by_panics`, 1 while active defrag is off because
  of them. `CONFIG RESETSTAT` now resets `active_defrag_hits`,
  `active_defrag_misses` and `active_defrag_panics`, as Redis does.
  `CONFIG REWRITE` after active defrag turned itself off writes
  `activedefrag no`, as for any other setting: after a restart it stays off
  and `active_defrag_disabled_by_panics` is 0, which is kept only while the
  server runs. The `ERROR` line "active defrag turned itself off" in the
  log is then what says why. Nothing changes for a pass that does not
  panic. Release builds still unwind.
- **A restart with the AOF on after a save with it off applied writes
  twice (#354).** A save with the AOF off (`SAVE`, `BGSAVE`, the save at
  `SHUTDOWN`) wrote a new `dump.kdb` but left `dump.kdb.gen`, its save
  number, as it was. The log beside it still read as going on from the dump,
  and a start with `appendonly yes` replayed it over the newer data: an
  `INCR` made with the AOF on was applied a second time, and values changed
  or keys deleted with the AOF off came back. No crash was needed. A save
  with the AOF off now gives its dump a save number of its own, past every
  log's, and marks it as one no log goes with; it still leaves the AOF's
  files alone. Recovery replays a log only over the dump it goes on from, by
  the dump's fingerprint as well as the number. A data directory left this
  way by 1.2.0 is recognised: the old log is not replayed, the dump that was
  loaded is given a save number, and the log starts again on it. A log that
  is not replayed is never deleted: it is kept aside in `dir`, as
  `superseded.<time>.<n>.appendonly.aof` (or `.appendonly.aof.prev`), with a
  warning that says how to apply its writes, and every start lists the ones
  still there. The server never removes them. A new log made at a start
  with the AOF on now has a header, so its age is always known; a log with
  no header, made by 1.2.0, beside a dump saved by 1.2.0 with the AOF off
  cannot be told apart, and is replayed as before.
- **The AOF turned on at runtime starts a new log (#350).** `CONFIG SET
  appendonly yes` appended to whatever `appendonly.aof` was there: one left
  by an earlier run with the AOF on, or the one kept through `appendonly no`
  after the dataset had moved on without it (a save with the AOF off, or a
  replica's full sync). The checkpoint that follows kept all of it as
  `appendonly.aof.prev` until its snapshot was on disk, and a crash in
  between replayed those old writes on the next start: overwritten values,
  and keys deleted since, could come back. The log now starts empty,
  written in full under another name before it takes the log's. The old
  logs are kept aside first, never deleted, as above. A log kept open through
  `appendonly no` is still kept when nothing has moved on without it, so a
  crash during the enable does not lose what was written while the AOF was
  on. A `CONFIG SET appendonly no` that comes while the AOF is being turned
  on now makes the enable answer an error, not OK. Starting with
  `appendonly yes` still loads and appends to the existing log. After a
  replica's full sync with the AOF off, a crash before the enable's
  checkpoint has finished restarts from the `dump.kdb` saved before the
  sync, plus what was logged after the enable: the replica then syncs again
  from its master.
- **A stopped turn-over's old log was deleted after a save with the AOF
  off (#368).** A run with the AOF on killed while turning the log over
  leaves `appendonly.aof.prev`, with the writes since the last save, and
  the new log under a name of its own. A run with the AOF off then saved,
  and the save took the new log's save number, which it did not count.
  The next start with the AOF on put the new log in place, read the old
  log as that of a checkpoint that finished, and deleted it: those
  acknowledged writes were gone. The save number now counts the new log,
  so the old log reads as older than the dump and is kept aside. An old
  log removed as a finished checkpoint's beside a save with the AOF off is
  kept aside first, and a turn-over's new log is removed only if it holds
  nothing but its header. A log with records made after a save that had no
  log is replayed whatever its header's number, rather than left out as
  older. An old log that the snapshot holds and that cannot be removed is
  left in place with a warning that says what to do (checkpoints fail
  until it is gone); only one that has to be kept aside first, and cannot
  be, stops the server, saying what to do. A log already kept aside byte
  for byte is not kept a second time.
- **Follow-ups to the two fixes above (#359).** A save with the AOF off
  now also records how long `appendonly.aof` and `appendonly.aof.prev` were,
  with a hash of their first and last bytes. A log beside that dump that
  has been added to since, as 1.2.0 does when it is started on the
  directory with the AOF on, is no longer left out with the writes added to
  it: a log with no header is replayed, as 1.2.0 replayed it, and a delta
  with an older save number is replayed from where it was at the save. The
  save number in each log's header is recorded too: an
  `appendonly.aof.prev` that a 1.2.0 checkpoint added the log's records to
  is replayed only from after those records, which the dump holds, and a
  log added to beside an old log that was not is no longer left out with
  it. Nor is a log beside such an old log that, on its own, is replayed: a
  log with no header written to since the save, or one made after a save
  that had no log (#363). The warning for a log kept aside says whether its writes are already
  in the dataset, and then not to send them to the server, which would
  apply them twice. The
  directory is synced between putting the save number in place and the
  dump, so a power cut cannot keep the new dump with the old number, which
  left out the logs that go on from it. A copy of a log kept aside that
  fails part way is removed, rather than left under a kept log's name.
  `INFO persistence` has `aof_superseded_files` and `aof_superseded_bytes`,
  the logs kept aside in `dir` and their size; docs/PERSISTENCE.md says how
  to check and remove them, and docs/ERRORS.md lists the new messages.
- **`BACKUP START` refuses a `backupdirname` that is the data directory.**
  A backup's files share the `appendonly.aof.` prefix with the server's own,
  and `BACKUP CLEANUP` would have deleted `appendonly.aof.prev` with them.
- **With `appendonly no`, no `appendonly.aof` is made or needed (#47).**
  Every start created an empty `appendonly.aof` in `dir`, AOF on or off,
  and a server that could not create it (a read-only data directory, the
  wrong owner, a full disk) exited. With the AOF off, the log is no longer
  opened. `CONFIG SET appendonly yes` opens it; if it cannot be created,
  the reply is an error, as in Redis, the AOF stays off and the server
  goes on serving. Starting with `appendonly yes` is unchanged.
- **A reshard under load could lose acknowledged writes (#331).** A write
  was routed ("is the key here?") before it entered the write gate, and the
  key could move in between. This hit both ways of moving slots:
  - **Key by key (`MIGRATE`, `redis-cli --cluster reshard`).** If a whole
    `MIGRATE` of the key ran in between, the write ran on the source, on a
    key that had left, and made it again. The client got a wrong reply,
    later writes went to a copy no client was routed to, and the reshard
    stopped on `BUSYKEY`. Finishing it dropped the source's copy, or
    `MIGRATE ... REPLACE` overwrote the destination's value with it.
  - **Atomic slot migration (`CLUSTER MIGRATION IMPORT`, used by the
    Kubernetes operator).** If the whole handoff ran in between, the write
    ran on the source on a slot the destination now owned. It was deleted
    with the slot's keys, or left behind them.

  Either way, acknowledged writes were lost. A write now checks inside the
  gate whether keys have left the node, or a slot has changed state, since
  it was routed. If so, it is routed again there and sent on with `-ASK` or
  `-MOVED`. The same holds for `EXEC` and for scripts. Ordinary commands
  still pay one atomic load.

  The check covers every way a slot leaves a node, not only `MIGRATE`,
  `CLUSTER SETSLOT` and the end of an atomic slot migration (#337):
  - **A claim heard from another node.** If an atomic slot migration took
    every slot of the source, and the destination's claim reached the
    source before its answer to the handoff, the source became a replica
    of the destination and let the writes it was holding go. One of them
    ran on the source, was acknowledged, and was lost when the source
    resynced. The same happened to the old master of a manual failover,
    when it followed the promoted replica.
  - **`CLUSTER DELSLOTS`, `DELSLOTSRANGE`, `FLUSHSLOTS` and `RESET`**, and a
    node that stops serving its slots (marked failed, or cut off from most
    masters). A write routed just before ran on a slot the node no longer
    served. It is now refused.
  - **On aarch64**, a write could see the handoff's pause over without
    seeing that the routes had moved, and run. x86 was not affected.

  Two more ways an atomic slot migration could lose writes are closed:
  - The destination took the slots before it had saved them in its cluster
    config. If the save failed, it gave them back, and the writes it had
    served to them were lost. If its claim had reached the source by then,
    the source deleted its keys, and no node owned the slots. The slots are
    now taken only once they are saved, and a failed save changes nothing.
  - A manual failover that ended during a migration's handoff let writes go
    while the handoff still needed them held. Those writes were not sent to
    the destination. Writes are now let go only when the last hold on them
    ends.
- **A transaction could lose its writes during an atomic slot migration's
  handoff.** An `EXEC` that got past the write pause just before the
  handoff set it ran during the handoff. Its writes were not sent to the
  destination, and were deleted with the slots. Such an `EXEC`, or one
  that reaches its gates during a manual failover's handoff, is now
  refused with `TRYAGAIN` if it may write, as the pause would have held
  it. One that only reads, or whose scripts are declared `no-writes`,
  runs (#339).
- **A `GEORADIUS … STORE` in a transaction could lose its write during an
  atomic slot migration's handoff.** The write pause and the handoff
  judged a command by its name alone, and took `GEORADIUS` and
  `GEORADIUSBYMEMBER` with `STORE` or `STOREDIST` for reads. In a
  transaction that reached its gates during the handoff, such a command
  ran: what it stored was acknowledged and then deleted with the slot.
  `CLIENT PAUSE WRITE` did not hold it either, alone or in a transaction,
  where Redis does. A command that writes only with some of its arguments
  is now judged by them, as replication judges it: the transaction is
  refused with `TRYAGAIN`, and the pause holds the command. The pause now
  also holds `MIGRATE` and `FUNCTION LOAD`, `DELETE`, `FLUSH` and
  `RESTORE`, as Redis does (#407). It does not hold `SCRIPT LOAD` or
  `SCRIPT FLUSH`, which change the script cache and not the dataset, as
  in Redis: while writes are paused they run, and are kept out of the
  replication stream and the AOF, which keeps the offset still for a
  failover. A replica, or the AOF replayed, then goes without that
  script, and a client that runs it there gets `NOSCRIPT` and loads it
  again (#518).
- **`MIGRATE` no longer answers `TRYAGAIN` for an unchanged hash whose field
  is about to expire (#332).** The check that a moved hash was not written
  meanwhile compared the server's fields by the monotonic clock and the
  payload's fields by a time rounded down by up to 2 ms. In a field's last
  2 ms, an unchanged hash looked written, and `redis-cli --cluster reshard`
  stopped. No data was lost. Both sides are now compared by one clock and
  one rule: a field within 5 ms of its time may be missing on either side.
- **A drained node could delete the keys it had moved from its new copy of
  them (#348).** In an atomic slot migration that took every slot of the
  source, the destination's claim could reach the source before its answer
  to the handoff. The source then became a replica of the destination and
  resynced from it. When the answer came, it still deleted the keys of the
  slots it had handed over, from the dataset it had just been sent: in a
  drain, every key. Had the destination failed then, and the source been
  promoted, those keys were lost. The source now deletes only the keys of
  the slots it hands over itself, and only while it is still a master. So
  does a node that drops the keys of slots another master took, or of an
  import that did not complete. `MIGRATE` on a node that became a replica
  after the command was routed is refused with `READONLY`.
- **Keys written to a slot that came back while its old keys were being
  deleted could be deleted too (#353).** A node that loses a slot to
  another master deletes the keys it had of it, in batches, on its own. If
  the slot came back before that ended (imported with `CLUSTER SETSLOT
  IMPORTING` and `MIGRATE` or `ASKING` writes, imported with `CLUSTER
  MIGRATION IMPORT`, given back with `SETSLOT NODE` or `ADDSLOTS`, or taken
  over in a failover), the deletion went on, and deleted the keys written
  to the slot since: acknowledged writes. Now a slot that comes back waits
  for the batch under way, if any, and the deletion leaves the slot from
  then on: every write to it here is kept, whatever command makes it.
  `SETSLOT IMPORTING`, `SETSLOT NODE` (to the node itself), `ADDSLOTS`,
  `ADDSLOTSRANGE` and `CLUSTER MIGRATION IMPORT` first delete the old keys
  the node still has of the slot, as Redis has deleted them before it
  answers, so the slot comes back without them; inside a transaction those
  commands are refused with `TRYAGAIN` until the old keys are gone.
  `redis-cli --cluster fix`, which sends `DELSLOTS` and `ADDSLOTS` in a
  transaction, can be refused so while such a deletion runs; run it again
  once it has ended. A failover leaves none: a promoted replica holds its
  master's keys. A replica promoted in a failover that lost some of its new
  slots to another master straight away now drops their keys, which it used
  to keep, stale.
- **Writes could stay paused after an atomic slot migration's handoff
  (#349).** A node told during the handoff that it had been marked failed
  holds writes until it has made sure it still owns its slots. The handoff
  then left its write pause on for that hold to end, and the hold did not
  end it: writes waited until `CLIENT UNPAUSE` or a failover. The handoff
  now ends its pause, and the node still refuses writes until it knows its
  slots.
- **`SCRIPT HELP` lists the `SCRIPT` subcommands, as in Redis.** It was an
  unknown subcommand (#256).
- **A restarted cluster node gives its own address at once (#307).** With
  no `cluster-announce-ip` and a wildcard `bind`, a node started again from
  a `127.0.0.1` guess, whatever address its `nodes.conf` had for it. Until
  it next reached a peer, about a second, its `CLUSTER SLOTS`, `SHARDS` and
  `NODES` gave `127.0.0.1` for itself. It also saved that over the address
  it had learnt. It now starts from the address in `nodes.conf`, as Redis
  and Valkey do, and still takes the one it next reaches or is reached
  on. The `?` for a node's hostname right after its restart is as in Redis
  and Valkey:
  a node announces the `cluster-announce-hostname` of its configuration,
  so one set only with `CONFIG SET` is not announced again until it is set
  again.
- **`CONFIG SET latency-tracking-info-percentiles` refuses what Redis refuses
  (#255).** It took any value, `abc` included, and `INFO latencystats` then
  dropped the words it could not read. A word that is not a number, and a number
  outside 0 to 100, are now refused with Redis's messages, by `CONFIG SET` and by
  the configuration file; an empty list is still allowed. Hexadecimal (`0x10`)
  and exponent (`1e1`) forms are read as Redis reads them, and `CONFIG GET`
  gives the numbers back as Redis writes them (`0x10 1e1` reads back as `16 10`).
- **`FT.AGGREGATE` could count a document its filter no longer matched
  (#347).** A hash field with a time to live, dropped by a read once past
  its time (`HGETALL`), stays in the TAG and NUMERIC postings until the
  field-expiry sweep brings them up to date, and until then a query tries
  that document itself. A sweep that ran while a query was reading the
  postings queued its update behind the query, and stopped watching the
  hash before the query looked at which hashes were watched: the query took
  the postings' word for the document. `FT.AGGREGATE` counted it; a count
  of `FT.SEARCH` (`LIMIT 0 0`) could count it, and `FT.SEARCH`'s other
  answers, `FT.HYBRID` and a KNN query with a TAG or NUMERIC filter could
  return it. A query now reads which hashes are watched before it reads the
  postings.
- **The field-expiry sweep could leave a hash's postings stale, and stop
  watching it (#364).** Three ways, each leaving queries to trust TAG,
  NUMERIC or TEXT postings that no longer said what the hash held:
  - The sweep brought the postings up to date after letting go of the
    key's write order. An `HSET` that came between its reading the hash and
    its writing them lost its fields from the postings, until the next
    write to the key.
  - It dropped the hash from the hashes it watches after letting go of the
    order too. An `HPEXPIRE` that came in between was forgotten: that
    field was never swept, no `hexpired` was published, and a hash all of
    whose fields had expired stayed in the keyspace.
  - A TEXT query of an index with no TAG or NUMERIC field, or with its
    postings off (`FT.DEBUG POSTINGS … OFF`), took the TEXT index's word for
    a hash whose TEXT field a read had dropped (`HGETALL` past its time),
    until the sweep came, up to 100 ms later. `FT.SEARCH`, `FT.HYBRID` and
    a KNN query with a TEXT filter returned it.

  The sweep now does both under the key's write order, as a command does,
  and such a TEXT query tries the watched hashes it finds, as other queries
  do.
- **On a replica, the field-expiry sweep could still leave a hash's
  postings stale, and stop watching it (#371).** A write applied from the
  master's stream took no write order, so the two ways above remained
  there: an `HSET` from the master lost its fields from the replica's
  postings, and an `HPEXPIREAT` from the master was forgotten, its field
  never swept on the replica, nor after a failover on the replica promoted.
  A write applied from the stream now takes the order of its keys, as a
  command does.
- **`DEBUG` does what it says** (#236, by
  [@saikishore222](https://github.com/saikishore222)). `DEBUG
  SET-ACTIVE-EXPIRE 0` replied `OK` and the background expiry went on; it
  now stops, for keys and hash fields alike, until `SET-ACTIVE-EXPIRE 1`,
  and keys past their time still go when read. `DEBUG PAUSE-CRON 1` stops
  it too, as in Redis, where the expiry runs inside the cron. A subcommand
  KiviDB does not have (Redis's `RELOAD`, `LOADAOF`, `CHANGE-REPL-ID`,
  `QUICKLIST-PACKED-THRESHOLD`, …) replied `OK`, and so did one with the
  wrong number of arguments; both are now Redis's `ERR unknown subcommand
  or wrong number of arguments`, and `DEBUG HELP` lists what is there.
  `DEBUG OBJECT` gave the same line for every key, there or not; it now
  gives the key's encoding, serialized length and last use in Redis's order
  of fields, and `ERR no such key` for a key that is not there.
- **On a replica, `FLUSHDB`, `FLUSHALL` and `SWAPDB` from the master take
  the command gate alone, as they do on a master (#378).** They took it
  shared, so a query on the replica could find a database half flushed, its
  keys gone and its indexes not yet, or half swapped.
- **`BRPOPLPUSH` and `BLMOVE` time out with a null array (#385).** In
  RESP2 they replied `$-1` when their timeout ran out (or `CLIENT UNBLOCK
  … TIMEOUT` ended the wait), where Redis replies `*-1`, as it does for
  every blocking command that times out. They now reply `*-1`; RESP3 is
  `_` as before. Inside `MULTI` or a script, where they cannot wait, they
  still reply `$-1`, as Redis does, and so do `RPOPLPUSH` and `LMOVE` on
  an empty list.
- **`ZCOUNT` and `ZREMRANGEBYSCORE` no longer scan the whole sorted set.**
  Both now seek to the score range, costing O(log N + M) for M matching
  members instead of O(N). An empty range costs O(log N)
  ([#408](https://github.com/kividbio/kividb/issues/408),
  by [@Parikalp-Bhardwaj](https://github.com/Parikalp-Bhardwaj)).
- **Data from Dragonfly and KeyDB loads whole, or is refused by name.**
  - Dragonfly's hashes with field TTLs (`HSETEX`, `FIELDEXPIRE`, RDB type
    22, or 31 from older versions) refused the whole RDB file or `RESTORE`
    with `unsupported RDB type 22`. They now load with their field TTLs, and
    its JSON documents (type 30) load as JSON. A key Dragonfly kept from
    eviction (`STICK`) loads as any other, with a warning.
  - KeyDB's `EXPIREMEMBER` TTLs were dropped without a word, so fields and
    members KeyDB was going to delete were kept for ever. A hash field's
    TTL now loads as the field's TTL. KiviDB keeps no TTLs for set or
    sorted-set members, so a set or sorted set with one now refuses the
    file, naming the key, as does Dragonfly's `SADDEX`.
  - `RESTORE` of a KeyDB `DUMP` payload answered `Bad data format`, because
    of the version stamp (`mvcc-tstamp`) KeyDB puts after the value. It is
    now read past.
  - As a replica of a KeyDB primary in active replication, KiviDB took
    `RREPLAY`, the wrapper around every write, for an unknown command: after
    the full sync each write was refused while the link showed as up. The
    link now ends at the first `RREPLAY`, saying that KeyDB active
    replication is not supported: migrate from such a primary by its RDB
    file or with `MIGRATE`. `EXPIREMEMBER` in the stream of a plain KeyDB
    primary applies a hash field's TTL; on a set or sorted-set member it
    ends the link too, and the full sync that follows refuses the dataset,
    naming the key. Either way the reason is in the log and in `INFO
    replication` (`replica_last_sync_refusal`), and the replica asks again
    after a minute, then less often up to every ten minutes, since each try
    is a full sync of the same data on the primary. A full sync that is cut
    short or doesn't read is retried each second, as before.
  - Dragonfly's probabilistic types (Bloom, Cuckoo, count-min, top-k), a key
    with memcached flags, a KeyDB cron job, and Dragonfly's compressed blocks
    are refused by name. For compressed blocks, the error says to save with
    `--compression_mode=0`.

  Checked against the dragonflydb/dragonfly v2.1 and eqalpha/keydb 6.3.4
  images, key by key, by file and by `RESTORE`, and as a replica of a
  plain KeyDB primary through a full sync and a stream of writes (#452).

## [1.2.0] - 2026-11-03

See [docs/releases/v1.2.0.md](docs/releases/v1.2.0.md) for what to check before upgrading.

**Read before upgrading:** in scripts, `pcall` and `assert` now behave as in
Redis. A script that reads `e.err` from an error `pcall` caught no longer
finds it there: `e` is now the `err` itself. One that gives `assert` a table
for its message now fails with `bad argument #2 to 'assert'`. See *Changed*.

### Added

- **`COMMAND DOCS` returns documentation.** It used to answer with an empty
  array so redis-cli could still connect. It now replies, for each named
  command (or every top-level command, with subcommands nested, when none
  are named), with `summary`, `since`, `group`, `complexity`, `history`,
  `doc_flags` and `arguments`. The table is generated from Valkey 9.1.3's
  BSD-3-Clause command JSON, plus KiviDB's own entries for commands Valkey
  does not have. `since` is the Redis release that added a command, also
  for the hash field expiry commands, `HGETDEL` and `MSETEX`, which Valkey
  numbers by its own releases. Search, JSON, time series and vector set commands report
  `group: module` and a `module` name, as Redis does with those modules
  loaded. A name that is not a command is omitted, as Redis omits it. Arity
  and key positions stay on `COMMAND` / `COMMAND INFO`.

- **Stemming of TEXT fields, as in Redis.** A word is now found by its
  other forms: `@t:preferences` finds a document that says `I prefer
  email`, `run` finds `running`, and `dog` finds `dogs`. Before, only the
  very word matched, so mem0's keyword search, among others, found less
  than it does on Redis. It works as in RediSearch: each word of a TEXT
  field is indexed together with its stem, and each word of a query is
  looked for as itself, as its stem, and as the bare stem; `FT.EXPLAIN`
  shows the expansion as Redis does (`+prefer(expanded)`). The language is
  English unless `FT.CREATE … LANGUAGE <language>` names another, or a
  document names its own in the field `LANGUAGE_FIELD` gives; `FT.SEARCH`
  and `FT.AGGREGATE … LANGUAGE <language>` stem the query in another one.
  `VERBATIM` turns the expansion off for one query, and `NOSTEM` for one
  field. A word shorter than `MINSTEMLEN` bytes (`search-min-stem-len`, 4
  by default, at least 2) is not stemmed. The stemmers are Snowball's,
  from the `rust-stemmers` crate (MIT/BSD-3-Clause): Arabic, Danish, Dutch,
  English, Finnish, French, German, Greek, Hungarian, Italian, Norwegian,
  Portuguese, Romanian, Russian, Spanish, Swedish, Tamil and Turkish. The
  other languages Redis accepts are accepted, and their words are indexed
  and searched as they are. Nothing needs doing on upgrade: indexes are
  built again from their documents whenever the server starts, so an index
  made by an older release gets its stems the first time 1.2.0 loads it.
  An index's `LANGUAGE` and `LANGUAGE_FIELD` are kept in snapshots, in a
  section of its own that older releases skip. Stems are words of the
  TEXT index like any other, which now costs less than it did without them
  (see *Full-text search: the TEXT index holds numbers, not strings*).

- **Redis-compatible HyperLogLog values (#62).** Redis dense and sparse
  values are read and counted correctly, including the overlapping
  12,304-byte case, where a valid canonical sparse body is taken as sparse
  and anything else at that size stays legacy dense. `PFCOUNT` now uses
  Ertl's estimator for legacy keys too, so estimates can shift slightly.
  KiviDB always writes dense HLL values (encoding 0); `PFADD` on a Redis
  sparse HLL rewrites it as dense. `hll-write-format` selects the hash space
  for new values: `redis`, Redis's MurmurHash64A, or `legacy`, the default.
  It is a per-server setting, in the config file or with `CONFIG SET`
  (persisted by `CONFIG REWRITE`), and is in place before the AOF is
  replayed at startup. Existing keys keep the hash space they were written
  in and are not converted: `PFADD` preserves it, and `PFMERGE` gives a new
  destination the hash space of its sources (or the configured default when
  it has none). Legacy and Redis HLLs use different hash spaces, so
  `PFMERGE` and multi-key `PFCOUNT` refuse a mixture rather than
  approximating, and a corrupt sparse value is `INVALIDOBJ Corrupted HLL
  object detected`, not a `WRONGTYPE` error. A value that is neither format
  is still `WRONGTYPE`. `PFDEBUG GETREG` is read-only here, unlike Redis, so
  a diagnostic cannot change a sparse value; `TODENSE` and `RESET` replicate
  like any other write. Rolling upgrades: keep every node on `legacy` until
  all of them run this release, then set `hll-write-format redis` on the
  master and every replica. A master and its replicas must agree, since
  `PFADD` and `PFMERGE` replicate as commands and each node writes new
  values in its own setting: a KiviDB master whose replicas are older, or a
  replica with a different setting, is not a supported mixed-format
  deployment.

- **Signed build provenance for every release file and image.** The
  release workflow signs a GitHub artifact attestation (Sigstore, with the
  workflow's own identity) for every tarball, `.deb` and `.rpm` in a
  release, and for the multi-arch image of each variant on GHCR (the same
  images Docker Hub carries). `SHA256SUMS.txt` shows a download arrived
  whole; the attestation shows it was built by this repository's release
  workflow from the tagged commit. Check one with
  `gh attestation verify <file> --repo kividbio/kividb`, or
  `gh attestation verify oci://ghcr.io/kividbio/kividb:<tag> --repo kividbio/kividb`.

- **`FT.SEARCH` and `FT.AGGREGATE` honour `TIMEOUT`.** A query's
  `TIMEOUT` (milliseconds) cuts it short; one that names none runs to the
  end, as before, unless `search-timeout` (`FT.CONFIG TIMEOUT`) is set:
  it is `0`, no limit, by default, because a query here can look at every
  document (`FT.SEARCH idx * LIMIT 0 0` counts them one by one) and a limit
  nobody asked for would make a large index's counts silently short.
  `search-on-timeout` (`FT.CONFIG ON_TIMEOUT`) says what running out
  means: `return` (the default) replies with what was found, and
  `total_results` is that partial count; RESP3 puts `Timeout limit was
  reached` in `warning`, while over RESP2 the client gets no signal.
  `fail` and `return_strict` reply with that as an error. Both settings
  are taken by `CONFIG SET` and the config file, and are one value with
  their `FT.CONFIG` names. What is bounded: the scan, the sort of the
  matches and `SORTBY`, the nearest-neighbour step of a filtered `KNN`,
  and FT.AGGREGATE's `GROUPBY`, `APPLY`, `FILTER` and `SORTBY`; a query
  that finishes, however late, is not reported as timed out, and every
  `FT.CURSOR READ` page of a timed-out aggregation carries the warning.
  In a cluster each master reports whether its part timed out and the
  coordinator applies `ON_TIMEOUT`; that report is sent only to a
  coordinator that asks for it, so masters of the previous release and of
  this one can be mixed during a rolling upgrade. `FT.HYBRID` does not
  take `TIMEOUT`. `search-global-timeout` is still not implemented.

- **`ts-duplicate-policy` (#127):** the duplicate policy of a time series
  made without one, by `TS.CREATE` or `TS.ADD`. It stays `last`, so that an
  upgraded server, and an AOF it replays, keep doing what they did; set it to
  `block` for RedisTimeSeries's default, where a second sample at the same
  timestamp is an error. A series keeps the policy it was made with. Config
  file and `CONFIG SET`; set it alike on a master and its replicas.

- **Client certificates pinned by name: `tls-auth-clients-allowed-names`.**
  A list of names, separated by spaces or commas; when it is set, a client
  that presents a certificate is accepted only if the certificate's subject
  CN or one of its DNS names matches one of them, and otherwise fails the
  handshake, as a certificate from another CA does. A name is exact, or
  starts with `*.`, where `*` stands for exactly one label, as in a
  certificate: `*.db1.nodes.example` takes `node-0.db1.nodes.example`, not
  `a.b.db1.nodes.example`, `db1.nodes.example` or `x.db2.nodes.example`.
  Case does not matter. It is checked wherever a certificate is asked for:
  clients and replicas on `tls-port` (with `tls-ca-cert-file` and
  `tls-auth-clients yes` or `optional`), and nodes on a `tls-cluster` bus.
  Empty, the default, is off. Config file, command line and `CONFIG SET`,
  for connections from then on; `CONFIG GET` gives it back lower case, one
  space apart. A refused certificate is logged (at most every 10 seconds)
  with the names it carried. Redis has no such setting: with one CA for
  many databases, it keeps the certificates of one from being taken by
  another.

- **TLS certificates are loaded again with `CONFIG SET`, without a restart
  (#156).** As in Redis, `CONFIG SET` of `tls-cert-file`, `tls-key-file`,
  `tls-ca-cert-file`, `tls-auth-clients`, `tls-client-cert-file` or
  `tls-client-key-file` reads the files again, also when the path is the
  same (a certificate renewed in place by cert-manager or Let's Encrypt), and
  every handshake from then on uses them: clients', and between the nodes of
  a cluster or a replica and its master. Connections already open keep
  theirs. Several in one `CONFIG SET` are loaded together, so that a
  certificate and its key change as a pair. Files that cannot be loaded
  change nothing: `Unable to update TLS configuration. Check server logs.`
  These were answered `OK` and changed nothing.

- **TLS is turned on, moved and off without a restart: `tls-port`,
  `tls-replication`.** As in Redis, `CONFIG SET tls-port <port>` opens the
  TLS port, also on a server that started without TLS, moves it, or closes
  it with `0`; `CONFIG GET tls-port` and `INFO tls` show the port open now.
  Opening or moving it loads `tls-cert-file` and `tls-key-file` first, so a
  server is given TLS with `CONFIG SET tls-cert-file … tls-key-file …
  tls-port 6380` in one command, or one setting after another. Closing the
  port closes only the port: TLS connections already open stay open. A port
  that cannot be had (`Unable to listen on this port`), files that cannot be
  loaded (`Unable to update TLS configuration. Check server logs.`) or a
  port with no certificate and key is refused, and nothing changes. While
  the port is closed, a certificate and its key are loaded once both are
  set. `CONFIG SET tls-replication yes|no` decides whether a replica's next
  connection to its master is TLS (the link that is up stays as it is); it
  needs `tls-cert-file`, `tls-key-file` and `tls-ca-cert-file`. Until now
  `tls-port` and `tls-replication` were fixed at startup, and the TLS files
  could not be set at all on a server that started without TLS.
  `tls-cluster` still is, and so is `tls-port` on a node with `tls-cluster
  yes`, which announces that port to the rest of the cluster.

- **TLS only: `port 0` turns the plaintext port off, with a `tls-port`.**
  As in Redis, `port 0` (`--port 0`, the config file, or `CONFIG SET port
  0`) means no plaintext port. There is no Unix socket here, so it needs
  the TLS port: a server started with `port 0` and no `tls-port` stops with
  an error that says so, and `CONFIG SET port 0` with no TLS port open, or
  `tls-port 0` with no plaintext port, is refused. `CONFIG SET port 0`
  closes only the port: plaintext connections already open stay open, as in
  Redis (`CLIENT KILL` them if they must go); `CONFIG SET port <n>` opens it
  again. With no plaintext port, `CONFIG GET port` and INFO's `tcp_port`
  say `0`. A replica tells its master its TLS port to be reached on
  (`REPLCONF listening-port`) when it has no plaintext port, and now also
  with `tls-replication yes`, as Redis does, unless `replica-announce-port`
  says otherwise. A cluster node with `port 0` needs `tls-cluster yes`; it
  is known to the cluster and its clients by its TLS port, and its bus is
  10000 above that port, as in Redis. A replica of a TLS-only master
  connects with `tls-replication yes`.

- **Active defrag (#113): memory freed by deletes goes back to the system.**
  After a reshard or a big delete at random, nearly every page still held
  a key that stayed, and the process kept its memory: 10 million keys of
  100 bytes with a random half deleted used 845 MB and held 1569 MB, until
  a restart. String values of up to 504 bytes now live in slabs of
  KiviDB's own, and a background thread moves the values of half-empty
  slabs into fuller ones, so that the half-empty ones empty and go back to
  the kernel: in the same test, 1426 MB came down to 986 MB within 70
  seconds. The values move a batch at a time, on a thread of their own,
  held to a share of one core, and nothing waits for it: under 9 million
  requests a second, throughput and p99 / p99.9 latency were the same with
  it running as with it off. A value something besides its key holds (a
  snapshot being written, a command running) is left where it is. On by
  default; Redis's settings, in the config file, on the command line and
  with `CONFIG SET`: `activedefrag` (`yes`), `active-defrag-ignore-bytes`
  (`64mb`), `active-defrag-threshold-lower` (`20`, per cent) and
  `active-defrag-cycle-max` (`10`, per cent of one core). `INFO memory`
  reports `active_defrag_running`, `active_defrag_hits`,
  `active_defrag_misses`, `value_slab_bytes` and `value_slab_live_bytes`.

- **`cluster-announce-client-port` (#110):** the port clients are told to
  reach a node on, in redirects (`MOVED`, `ASK`) and in `CLUSTER SLOTS`,
  `SHARDS`, `NODES` and `REPLICAS`, where it is not the port the nodes use
  between themselves. A node reachable from outside on another port (a
  Kubernetes NodePort, a load balancer that maps ports) can now say so;
  `cluster-announce-port` could not be used for it, as peers replicate and
  migrate through that port. It travels to the other nodes in the flags
  string, as the hostname does (`cport=<port>`): nodes of an older version
  skip it. Config file, command line, and `CONFIG SET` at runtime.

### Changed

- **`repl-backlog-size` is 64 MB by default** (it was 1 MB, as in Redis).
  At 100k writes a second 1 MB lasts a fraction of a second, less than a
  replica takes to reconnect after its master restarts, so the replica was
  sent the whole dataset (three of three clean restarts in our
  tests). The backlog is kept only from a replica's first sync, or a
  promotion, until `repl-backlog-ttl` after the last replica has gone: a
  server that never has a replica keeps none of it. With replicas it counts
  in `used_memory` and against `maxmemory`, as it does in Redis, and a
  replica's queue may then grow to it before the replica is dropped: on a
  master with a `maxmemory` of tens of megabytes, set it back to `1mb`.

- **`SORT` and `SORT_RO`: a `BY` pattern with a `*` and a `GET` pattern
  other than `#` need read access to every key,** as in Redis. They read
  keys named by the sorted elements; a user whose ACL names some keys gets
  `ERR BY option of SORT denied due to insufficient ACL permissions.` (or
  `GET option ...`). `GET #` and a `BY` with no `*` read no other key and
  are allowed. `SORT ... STORE` needs only read access to the key it sorts
  and write access to the destination, so a `%R~*` user can sort.
- **`SLOWLOG` and `MONITOR` show credentials as `(redacted)`,** as in
  Redis: the rules of `ACL SETUSER`, what follows `AUTH`/`AUTH2` in
  `MIGRATE`, and the value of `requirepass`, `masterauth`, `primaryauth`,
  `cluster-bus-secret`, `tls-key-file-pass` and `tls-client-key-file-pass`
  in `CONFIG SET`. The server log's line for `CONFIG SET` hides the same
  settings.

- **Vector search: distances in SIMD, vectors laid out for the cache, a
  filtered KNN without copies.** Every vector distance (HNSW search and
  insert, FLAT, the KNN step of a filtered query) was a scalar sum the
  compiler could not vectorise. The dot product, squared L2 and cosine are
  now AVX-512, AVX2 with FMA or NEON kernels, picked at run time, with a
  portable eight-way sum elsewhere; no new dependency. A cosine query is
  scaled to unit length once per search. A filtered `KNN` measures each
  document as the filter accepts it and keeps the best `k`, instead of
  copying every accepted key into a set and looking each up again. Results
  are the same up to float rounding. A search of a 1536-dimension graph also
  spent most of its time waiting for vectors to come from memory: each
  node's vector was an allocation of its own, reached through the node, its
  links were locked for every node expanded, and nothing was fetched ahead.
  The vectors, the layer-0 links and a live flag now sit in blocks of
  fixed-size slots indexed by node id (on huge pages where the kernel
  allows), links are read without a lock, and each neighbour's vector is
  prefetched before it is measured. A full list of links may take a few more
  before it is pruned, instead of being pruned again for each one. A deleted
  vector's slot is now filled by the next insert; each graph takes some 390
  bytes less per vector. Recall is the same or a little higher at every ef,
  and the snapshot format is unchanged. On dbpedia-openai-100K-1536
  (redis/vector-db-benchmark, M 16, EF_CONSTRUCTION 128, an Azure D16s_v5
  with the server on 8 CPUs; Redis 8.10.3 in brackets), the SIMD kernels
  took ef 128 from 330 to 811 queries a second with one client (978) and
  from 1883 to 3894 with 16 (5005), at recall 0.985 (0.980), and the upload
  from 126 s to 29 s (14 s); h-and-m-2048 with filters uploads in 41 s
  instead of 156 s (20 s). The slot layout then made the search about 1.3
  times as fast again, and the upload about twice as fast: on an 8-CPU
  server, ef 128 went from 618 to 817 queries a second on one client and
  from 2,917 to 3,716 on sixteen, and the upload from 44.4 to 21.4 s
  (h-and-m-2048: 58.2 to 28.0 s).

- **Full-text search: the TEXT index holds numbers, not strings.** The
  inverted index kept, for every word of every TEXT field, a set of the keys
  of the documents holding it, each key a string of its own; the forward
  index kept every word of every document as a string again, and the
  vocabulary and document frequencies a third and fourth copy of each word.
  Now each word (or stem) is kept once and known by a number, and each
  document by the number its index gives it (the one TAG and NUMERIC
  postings use): a word's documents are a sorted list of numbers, or a
  bitmap when that is smaller, and a document's words one list of numbers,
  in order, which is where its positions come from. A query's word, stem,
  prefix, suffix or infix, and `AND`, `OR` and `NOT` of them, are now
  exactly the documents the index names, which are no longer read and
  checked one by one; a phrase still is, and a fuzzy word still reads every
  document. On an Azure D16s_v5, a million hashes of a short text (6 to 14
  words) and a tag, written by 8 clients: the dataset takes 827 bytes a
  document, stems included, instead of 1,944 without them in 1.1; indexing
  takes 18.7 to 20.7 microseconds of server CPU a document instead of 25,
  and the writes finish in 7 s instead of 22; a one-word query matching
  16,000 documents takes 20 ms instead of 34, a prefix 27 ms instead of 36,
  a word and a tag 0.3 ms instead of 4.2. With 100,000 texts of 60 to 200
  words: 3.8 KB a document instead of 13.7, 110 microseconds of CPU instead
  of 189, a one-word query 17 ms instead of 87. `FT.INFO` gives what the
  TEXT index holds in `text_terms_bytes`, `text_postings_bytes` and
  `text_docs_bytes`.

- **Search scores are Redis's.** `WITHSCORES`, `ADDSCORES`, and the order
  of results now come out as Redis 8.10 gives them for the same data and
  query. KiviDB's BM25 had the standard formula, but scored a different
  thing: a TAG value a query asks for (`@user_id:{alice}`) is a term Redis
  scores, and KiviDB did not, which is why mem0 saw KiviDB's keyword scores
  at about half of Redis's; a field's `WEIGHT` multiplied the score, where
  Redis counts each occurrence of a word that many times (and so does the
  document's length); the number of documents and their average length
  left out documents without a TEXT field; a word's count was taken in one
  field rather than the whole document; `*` and a TAG-only query scored 1,
  and `NOT` and NUMERIC clauses did not score 0. `SCORER` is now honoured,
  not ignored: `BM25STD` (the default, or `FT.CONFIG DEFAULT_SCORER`),
  `BM25STD.TANH`, `BM25`, `TFIDF`, `TFIDF.DOCNORM`, `DISMAX`, `DOCSCORE` and
  `HAMMING`; an unknown name is an error, as in Redis. A threshold an
  application set on the old scores needs checking.

- **Vector and full-text search: TAG and NUMERIC fields are indexed, and a
  query reads only the documents of its page.** A TAG or NUMERIC clause in a
  query (`FT.SEARCH`, `FT.AGGREGATE`, the filter of a `KNN`) used to be
  tried on every document, and every match was then read (fields copied, a
  score each) to sort them and return the ten of `LIMIT 0 10`. Each index
  now numbers its documents and keeps, for each tag, the documents that hold
  it (a sorted list, or a bitmap when that is smaller) and each NUMERIC
  field's values in order (a sorted list, with a small B-tree of the ones
  written since); `AND`, `OR`, `NOT`, `*` and `~` of such clauses become a
  set of documents without reading any. A TEXT clause narrows to its
  candidates and is checked; a clause they cannot answer falls back to the
  scan. The page is then picked from the postings, only the documents on it
  are read, and the count is the size of the set. The order is the one it
  was, so replies are the same: without `SORTBY`, by key (every match scores
  the same without a word to score), read off a list of each index's
  documents in key order; `SORTBY` a NUMERIC field, by its values in order.
  `FT.AGGREGATE` without `SORTBY` returns rows in the order of the
  documents' numbers. A query with words to score, a vector clause, `SORTBY`
  a TAG or TEXT field, `SORTBY` a NUMERIC field that holds NaN, or more keys
  with a time to live than matches, still reads every match. The postings
  and the key order are kept up to date by a thread of the index's own,
  started by writes when there is work, a few steps at a time under the
  index's lock: no query waits on a merge or a sort of the whole index. A
  write never waits for the lock: one that finds a query or the merging
  thread holding it is queued, and the next query applies the queue before
  it reads, so it sees every write that returned before it began. A filtered
  `KNN` then measures each matching document when there are few, up to
  `max(2000, sqrt(12 * ef * N))` of the `N` in the graph, and otherwise
  searches the graph keeping only matching nodes, with as many distances as
  measuring would cost and measuring when they run out (the constant is
  where the two cost the same on dbpedia-openai-100K-1536, from 5% to 80% of
  documents, ef 64 to 256; the graph search kept the recall of an unfiltered
  one). `HYBRID_POLICY ADHOC_BF` always measures; `BATCHES` is the filtered
  graph search with no limit (Redis reads the graph in batches; `BATCH_SIZE`
  is accepted). A FLAT index always measures. On an Azure D16s_v5, server on
  8 CPUs, M 16, EF_CONSTRUCTION 128 (redis/vector-db-benchmark; Redis 8.10.3
  in brackets), h-and-m-2048 with filters, with distances in SIMD both
  times, goes from 11.7 to 426 queries a second with one client at ef 128
  (167) and from 71 to 1944 with 16 (979), recall 0.998 (0.998); its upload
  takes 39 s as before (20 s). A 10% TAG filter over 100,000 1536-dimension
  vectors takes 2.8 ms instead of 62 (Redis 2.0 ms at recall 0.42; KiviDB's
  is exact). Without a vector, a TAG or NUMERIC filter matching 1% of
  200,000 hashes took 105 to 121 ms, reading every document (Redis 0.28 to
  0.67 ms). On an Azure D16ds_v5, server on 8 CPUs, 1 million hashes, one
  client (Redis 8.10.3 in brackets): a TAG filter matching half the
  documents takes 0.08 ms (50), a quarter 0.08 (30), 2% 0.10 (1.5); with
  `SORTBY` a NUMERIC field 0.11 (53); `LIMIT 10000 10` of half 0.13 (53). A
  NUMERIC range of half takes 1.0 ms (51), a quarter 0.51 (25), 2% 0.12
  (2.0). With 8 clients, half the documents: 57,000 queries a second (102).
  JSON documents are the same (half: 0.09 ms). The first query ordered by
  key after a load, an `FT.CREATE` or a restart takes 2.6 to 3.3 ms on 1
  million documents. Four writers adding documents to an index of 1 million,
  with two readers asking a page each, flat out or 200 times a second, write
  as fast as without postings: 98,000 to 101,000 writes a second (p99 0.06
  ms, p99.9 0.10 to 0.29 ms), and the pages take 0.3 to 2.5 ms (p99 7 ms).
  Up to 2.3 million documents, no write took more than 7 ms. This costs
  memory: about 100 bytes a document (its number, its place in key order,
  its cluster slot), and up to 37 for each TAG or NUMERIC field it has, plus
  24 bytes and the text of each distinct tag; h-and-m (13 TAG and 11 NUMERIC
  fields) takes 2.29 GB instead of 2.19. `FT.INFO` reports `doc_ids`,
  `tag_values` and the bytes of each kind of posting. `FT.DEBUG POSTINGS
  <index> ON|OFF` and `FT.DEBUG PAGE <index> ON|OFF` turn their use off, to
  compare. Along the way: a hash overwritten by `SET` now leaves the indexes
  (a KNN query used to still return it).

- **Key specs come from Valkey's command files, and from KiviDB's own.**
  The key specs that `COMMAND INFO` and `COMMAND DOCS` report, and that a
  cluster routes by, were generated from Redis 8.10's command files, which
  are not under a licence KiviDB can ship in every build. They are now
  generated from Valkey 9.1.3's (BSD 3-Clause, see `NOTICE`). The commands
  Valkey does not have (the `AR*` array commands, `DELEX`, `DIGEST`,
  `INCREX`, `LMOVEM`, `BLMOVEM`, `SDIFFCARD`, `SUNIONCARD`, `XACKDEL`,
  `XDELEX`, `XNACK`, `XCFGSET`, `XIDMPRECORD`, `HIMPORT SET`) and `HSETEX`,
  which KiviDB implements as Redis 8 does, have specs written for KiviDB
  (`scripts/key_specs_kividb.json`). Which arguments are keys is unchanged.
  Some flags differ from Redis's:
  - `ARCOUNT`, `ARLEN`, `ARINFO` and `ARNEXT` are `RO` without `access`;
  - `ARINSERT` and `ARRING` are `insert`, not `update`;
  - `DELEX` is `RM delete`, not `RW delete variable_flags`;
  - the `STORE` and `STOREDIST` keys of `GEORADIUS` and `GEORADIUSBYMEMBER`
    carry `variable_flags`.

- **`AUTH <password>` is refused when no password is set, as in Redis
  (#135).** With the `default` user open (no `requirepass`), `AUTH` with a
  password replied `OK`; it now replies `ERR AUTH <password> called without
  any password configured for the default user. Are you sure your
  configuration is correct?`, which is how a client learns that the
  password it was given is not in use. `AUTH default <password>` still logs
  in. A client configured with a password for a server that has none now
  gets this error when it connects.

- **`CONFIG SET` refuses what it cannot set, as Redis does (#143).** A name
  that is neither KiviDB's nor Redis's (`bogus-name`, a misspelling) gets
  `ERR Unknown option or number of arguments for CONFIG SET`; it was taken,
  kept, and did nothing. A setting read only at startup (`threads`,
  `io-model`, `aof`, `repl-replica-max-backlog-bytes`, `backupdirname`,
  `bind`, `dir`, ...) gets `can't set immutable config`, unless set to what
  it already is; it was answered `OK` and left as it was. Redis's settings
  that mean nothing here (`hz`, `timeout`, `tcp-keepalive`,
  the encodings, ...) are still taken, and `CONFIG GET` now gives back what
  was set for `hz`, `timeout`, `tcp-keepalive`, `activerehashing` and
  `lazyfree-lazy-eviction` too, and for `busy-reply-threshold` in a build
  without Lua. `CONFIG GET *` lists `latency-monitor-threshold`.

- **String values take less memory (#113).** A value's block no longer
  carries the system allocator's header and rounding: 10 million keys of
  100 bytes take 1753 MB instead of 1898 MB (184 bytes a key instead of
  199). `used_memory` now counts each value's block at the size of its
  slab's class, a multiple of 16 bytes, which is what it takes: about 4
  bytes a key more than before for values of 100 bytes, so a `maxmemory`
  is reached that much sooner.

- **The cluster bus keeps one connection per peer for heartbeats (#112).**
  Every node pinged every other one each second over a new TCP connection:
  N x (N - 1) connections a second across the cluster, 552 at 24 nodes.
  Each peer is now pinged over a connection kept open between heartbeats,
  replaced when it breaks (a peer that restarts is reached again on the
  next heartbeat), and dropped on a late reply so that no PONG is read as
  the answer to the next PING. `CLUSTER INFO` reports
  `cluster_stats_bus_connects`, the outbound bus connections opened.

- **`pcall` hands back the error's message, and `assert` takes only a
  string, as in Redis (#90).** A table raised with an `err` that is a string
  or a number (`error({err = ...})`, `error(redis.error_reply(...))`) comes
  back from `pcall` as that `err`. A failed `redis.call`
  (`ERR value is not an integer or out of range`), and any other error from
  the scripting API (`cjson.decode`, `redis.sha1hex`, ...), comes back as its
  message, where it was an object whose text began `runtime error:` and
  ended in a traceback.
  `xpcall`, and a table without such an `err`, are left as they are.
  `assert`'s message is a string or a number: `assert(false, nil)` says
  `assertion failed!`, and a table is refused with
  `bad argument #2 to 'assert' (string expected, got table)`.

### Fixed

- **`MIGRATE` no longer loses a write made while its keys travel (#274,
  #295).** `MIGRATE` without `COPY` dumped its keys, sent them, waited for
  the destination's reply and then deleted them here, holding no lock across
  the round trip (it can wait on the network for as long as its timeout). A
  write to a key in that time was acknowledged, then deleted with the key,
  and the destination had the value from before it. Now, from before
  `MIGRATE` reads a batch until the destination has confirmed it and the
  keys are deleted here, a write to one of those keys waits, as in Redis,
  where `MIGRATE` blocks the server for the round trip, and is then sent on
  with `-ASK`. Writes to other keys go on. Ordinary commands do no more than
  before: a write already looks at one flag inside the write gate, for
  handoffs, and `MIGRATE` raises the same flag; `EXEC` looks at it too. A
  transaction naming one of the keys is refused with `TRYAGAIN`, which
  clients retry, since its commands run alone and cannot wait. Checkpoints
  and full syncs wait for the round trip, each step of which is bounded by
  `MIGRATE`'s timeout. A key that changed all the same (a script wrote a key
  it did not declare, or the key is hash-tagged in a build with Lua and
  `lua-parallel-scripts` on, whose writes wait behind the tag's lock
  instead) is kept here, with its write, and `MIGRATE` answers `TRYAGAIN`
  naming it; the copies it sent are deleted at the destination before it
  answers, so the key is on one node only and can be moved again without
  `REPLACE`. A key is deleted here only if it still holds what was sent,
  value and time to live. The deletions, and their `DEL` to replicas and the
  AOF, are one write under the write gate and the keys' write order, never
  held across the network: a `SET` of a key right after its deletion used to
  reach replicas before the `DEL`, which then deleted the key they should
  have kept, and a deletion could fall inside a checkpoint's cut or after a
  failover handoff's. And the `DEL` names the keys deleted only: it named
  every key `MIGRATE` was given, so a key written meanwhile, or one the dump
  had not found and a write made meanwhile, was deleted on every replica and
  kept here. A hash field whose time ran out just as `MIGRATE` (or `DUMP`)
  read it no longer arrives without its expiry, to live on for good:
  `RESTORE` drops it, as loading `dump.kdb` does. `CLUSTER MIGRATION IMPORT`
  is unchanged.

- **A replica stopped in the middle of a full sync keeps its last good
  dump.** Its shutdown saved whatever it held, which in a full sync is part
  of the master's dataset or, with the default `repl-diskless-load`,
  nothing: a replica stopped while loading wrote a dump with 0 keys over its
  last good one, and its disk held no data until the next sync was done
  (seen in a Kubernetes test). While a full sync is replacing
  the dataset, the final save is now skipped, with a warning: `dump.kdb`
  and its resync point stay as they were, and the next start syncs again.

- **A master handed over by `CLUSTER FAILOVER` is continued by its
  successor.** After a manual failover (the Kubernetes operator's graceful
  handover), the old master became a replica of the promoted one and was
  sent the whole dataset. A master that became a replica kept no record of
  where its own stream stood, so it could only ask for everything; and the
  replica `PING` went on during the failover's write pause, taking the old
  master's offset past the point its replica was promoted at. A master that
  becomes a replica now keeps where its stream stands, read with no write
  half-way, as where its dataset stands, and the promoted replica, which
  carries that stream on, continues it from there (as Redis does with a
  demoted master's own stream). No replica `PING` is written while writes
  are paused, as in Redis; expiry already waited. A write the node makes
  of its own afterwards, or any difference in offset, still means a full
  sync. In 1.1.x too.

- **Automatic failover elects the replica with the most data, and only one
  in step with its master (#107).** When a master failed, each of its
  replicas waited a random half second and stood for election, however far
  behind it was: with two replicas, the one that had read less could win,
  and the writes only the other had were lost. A replica in the middle of a
  full sync, holding part of the dataset or, with the default
  `repl-diskless-load`, none of it, could take over too, and lose everything
  it did not have. Now each replica asks the others how far they have read
  (a new `OFFSET` bus message; a node of an older version does not answer,
  and is not counted) and waits an extra second for each one ahead of it, as
  Redis does. A replica stands only once it has loaded its last full sync
  and streamed since, and its data's age counts from the last moment it was
  streaming with all its master had sent applied: one whose data is older
  than `cluster-node-timeout × cluster-replica-validity-factor` plus
  `repl-ping-replica-period` does not stand, and one that has not been in
  step with its master since it started does not stand unless the factor is
  0, as in Redis. `cluster-replica-validity-factor` is new (default 10; `0`
  sets no limit on the data's age), in the config file and with `CONFIG
  SET`. The log says why a replica does not stand. A failed master's slots
  then stay down until it comes back, or an operator fails over. The
  election's waiting is also out of the failure detector's loop, which it
  held up for the length of the delay.

- **A full sync of a large dataset under heavy writes completes** (#305).
  A replica reads nothing of the write stream while it receives and loads
  the dataset, so the master queues everything written meanwhile, and it
  dropped the replica once that queue passed
  `repl-replica-max-backlog-bytes` (256 MB). With 3.4M keys under 100k
  writes a second, the queue passed it before every load was done, and the
  sync began again for as long as the writes lasted (13 syncs in our
  soak test, none finished). A full sync now has its own bound,
  `repl-replica-sync-max-backlog-bytes` (default 1 GB), from the cut until
  the replica has loaded the dataset and drained its queue to a quarter of
  `repl-replica-max-backlog-bytes`; the streaming limit holds from then
  on. Both can be changed with `CONFIG SET` (the streaming limit could
  not), and apply at once to the replicas attached. The master logs how far
  each replica's queue went during its sync, and `INFO replication` shows
  what is queued for each replica (`queued=` on its `slaveN` line). In
  1.1.x too.

- **A master stopped cleanly continues its replicas after the restart**
  (#306). A master saves where its write stream stands at the cut of its
  final save, and continues a replica after the restart only if the
  replica stopped at exactly that point. It did not wait for its replicas:
  writes and expired keys not yet delivered when the process exited left a
  replica behind, and a replica `PING` or the `DEL` of a key that expired
  after the cut left it ahead, so the restarted master sent it the whole
  dataset (12 of 18 restarts in our soak test). Once no command runs,
  the shutdown now ends the stream (no more `PING`s, no more expiry),
  waits until every streaming replica has acknowledged all of it, and only
  then saves. It waits at most `shutdown-timeout` seconds (Redis's name and
  default, 10, settable with `CONFIG SET`); `SHUTDOWN NOW` and `NOSAVE` do
  not wait. The log says which replicas have the whole stream and which do
  not. On io_uring, a worker that accepted a connection as the shutdown
  began no longer drops the connections it serves before the exit. In
  1.1.x too.

- **The `.rpm` package depends on `shadow-utils`.** Its pre-install script
  makes the `kividb` user and group with `groupadd` and `useradd`, but the
  package did not say it needed them, so on a minimal image without them
  (`amazonlinux:2023`, for one) the install failed in that script. `dnf`
  now installs `shadow-utils` with it.

- **Hashes loaded from `dump.kdb` are deleted when their fields expire**
  (#302, by [@ShryukGrandhi](https://github.com/ShryukGrandhi)). After a
  restart that loaded the dump, a hash whose fields all expired later stayed
  in the keyspace, empty: `EXISTS` 1, `HLEN` 0, counted by `DBSIZE` and
  returned by `SCAN`, where a replica that had not restarted had deleted it.
  The background sweep only looks at the hashes it knows to have field TTLs,
  and it made that list before the dump was loaded. It now makes it again
  once the data is loaded. A restart that replayed the AOF was not affected.
  In 1.1.x too.

- **A second engine in a data directory waits for the first to exit**
  (#303). Two engines in one directory read and write the same files. One
  started while the other was stopping, as a replacement pod can be on the
  same volume after a forced delete, loaded the dump the other was about to
  replace. It then compared the replication point saved beside the dump
  with the newer dump on disk, took it for the point of what it had loaded,
  and carried on the other one's stream with the older data: its replicas
  dropped theirs for it, and acknowledged writes were lost. An engine now
  holds an exclusive lock on `kividb.lock` in its data directory from
  before it reads anything there until it exits. Another one started there
  logs that the directory is in use and waits until it is free. And a saved
  replication point, or a clean-exit marker, is used only if it was written
  for the very bytes that were loaded.

- **`CLUSTER DELSLOTS` removes a slot whoever owns it, and `redis-cli
  --cluster fix` can close an interrupted reshard** (#295, with thanks to
  [@saikishore222](https://github.com/saikishore222)). `DELSLOTS` and
  `DELSLOTSRANGE` refused a slot another node owned (`ERR Slot 15 is owned
  by another node`). Redis removes it from the node's own view whoever owns
  it, and `redis-cli --cluster fix` relies on that: closing a slot left
  open by a `redis-cli --cluster reshard` that stopped part way, it deletes
  the slot on the node that was importing it, sets it importing from the
  owner it picked, and moves the keys back there. On KiviDB it stopped at
  the `DELSLOTS`, and the keys already moved stayed on a node no client was
  sent to for them: acknowledged writes read as missing until the slot was
  closed by hand. Now any assigned slot is removed, with its `IMPORTING`
  state; only one that is unassigned already is refused
  (`ERR Slot N is already unassigned`), and a command with one such slot
  changes nothing; for five seconds after, a peer's claim does not take
  the slot back, so the `ADDSLOTS` fix sends next in the same transaction
  finds it free. And `MIGRATE` runs on a node importing the slot too, as in Redis
  while a slot is open: fix moves the keys back with it, and was sent
  `MOVED` instead.

- **A slot moved by `redis-cli --cluster reshard` is no longer lost.** Now
  and then, after a reshard in one direction and then the other, a slot
  ended up served by no node, and the next reshard or `--cluster fix`
  stopped at `Not all 16384 slots are covered`. Reshard gives a slot to its
  target with `SETSLOT NODE`, then tells the source; a heartbeat the source
  sent just before still claimed the slot, at an epoch the target's could
  be below, and the target gave the slot up to it. A slot assigned with
  `SETSLOT NODE`, or removed with `DELSLOTS`, now keeps that assignment for
  five seconds whatever a peer claims.

- **`DEBUG DIGEST-VALUE` returns a digest of each value**, as Redis does:
  40 hex digits a key, the same for equal values on any node, and 40 zeros
  for a key that is not there. It answered `OK`, and `redis-cli --cluster
  fix`, which compares the two copies of a key it finds on two nodes with
  it, failed an assertion and stopped half-way.

- **`MSET` and `MSETNX` of keys in many shards no longer queue behind
  each other: more than 3x faster than 1.1.3 at 1,200 connections.** Each took the locks
  of its keys' shards one after another, waiting for each while it held
  those it already had, and the next `MSET` that wanted one of those waited
  behind it in turn: 150K-170K `MSET`s of 10 keys a second on 32 vCPUs, with the
  server 30% busy and the other clients of a waiting thread held up too. An
  `MSET` now never waits for a shard while it holds another: it lets go,
  waits for the busy one alone (spinning up to 50 µs first) and tries again.
  And while nothing reads the write stream, it holds its keys' write order
  shared, as `SET` does. 579K `MSET`s of 10 keys a second, p99 9.7 → 2.8 ms;
  `GET`s beside them 158K → 451K a second. Each `MSET` still writes all its
  keys at once, so nothing sees part of one. Single-key commands are
  unchanged.

- **`EXPIREAT` with a negative timestamp deletes the key,** as Redis does
  (by [@huong8373tt-beep](https://github.com/huong8373tt-beep)). It was
  refused with `ERR invalid expire time`; a time before the epoch is a time
  that has passed, and goes through the same condition check (`NX`, `XX`,
  `GT`, `LT`) and deletion as any other.

- **A key that expired while the server was down stays gone after AOF
  replay.** Replaying a time to live that had passed by then (`EXPIRE`,
  `PEXPIREAT` and the rest) deleted the key there and then, and a write to
  it later in the log made a new one, with no time to live and only the
  writes after it: `HSET h f0 v0`, `PEXPIRE h 2000`, `HSET h f1 v1`, a
  crash, and a restart three seconds later left `h` as `{f1}` for good. As
  in Redis, a deadline replayed after it has passed now sets the key's time,
  the writes after it go to that key, and it expires once loading is done.
  Field deadlines (`HPEXPIRE`, `HSETEX`, `HGETEX`) the same. In 1.1.x too.

- **`INFO stats` counts rejected connections** (#254, by
  [@de-ep](https://github.com/de-ep)). `rejected_connections` stayed at 0:
  a connection turned away at `maxclients` was refused and logged, but not
  counted.

- **KiviDB builds on FreeBSD again** (#288, reported by
  [@osokin](https://github.com/osokin), who maintains the FreeBSD port).
  Raising the open-file limit used `div_ceil` on `rlim_t`, which is
  unsigned on Linux and macOS but signed on FreeBSD, where `div_ceil` is
  not stable, so 1.1.3 did not compile there. Two more came out of the
  same difference: an open-file limit at or below what the server keeps
  for itself left room for every client instead of none, and
  `used_memory_rss` was 0 (`INFO memory`, `MEMORY STATS`). Checked on
  FreeBSD 14.4 with every feature set.

- **The ACL checks the keys `SORT`, `GEORADIUS` and `XREADGROUP` use.**
  `SORT` writes to the destination of its last `STORE`, and `GEORADIUS` and
  `GEORADIUSBYMEMBER` to that of their last `STORE` or `STOREDIST`; the
  first was the one checked. An `XREADGROUP` whose group or consumer was
  named `STREAMS` had the wrong arguments taken for its streams.

- **A `MIGRATE` no longer stops a `--io-model tokio` server's other
  clients while it waits.** One of tokio's worker threads at a time polls
  every socket; a `MIGRATE` that arrived on an idle connection ran on that
  worker, and while it waited for the destination nothing else was read,
  accepted or timed, on any connection. It now hands that worker's place
  to another thread first. io_uring, the default on Linux, was not affected.
  In 1.1.x too.

- **A server whose AOF ends in zeros after a power loss starts again.**
  A power loss can leave the log's last, unsynced, writes on disk as zeros:
  the file system recorded the file's new length before its data (ext4
  does). Recovery read the zeros as a damaged record and refused to start,
  where the cut-off tail of a record is loaded up to it. Zeros to the end
  of the file are now the same: the whole records before them are loaded
  and the file is cut where they start. Zeros with records after them are
  still damage, and the server still stops on them. In 1.1.x too.

- **Cluster nodes that move together find each other again.** A node
  took a peer's address from the peer itself, or from another node's
  gossip only when it had none. Two nodes restarted at once with new
  addresses, as pods rescheduled together are, each kept dialling the
  other's old one and never heard from the other directly: each saw the
  other as failed for ever. After a rolling restart of an operator-run
  sharded cluster, a shard answered `CLUSTERDOWN` for seven minutes, until
  a manual `CLUSTER MEET`. A node now takes the address another node
  gossips for a peer it cannot reach, or has not heard from since it
  started, when that node can reach it; two masters moved together find
  each other in 2 s, and a healthy one is no longer failed over when the
  restart grace ends. In 1.1.x too.

- **Writes during a snapshot no longer evict keys that fit under
  `maxmemory` (#284).** A snapshot (`BGSAVE`, `SAVE`, an AOF rewrite, a
  replica's full sync, a backup) captures the dataset at one instant and
  writes it out after, holding each string value until it has written it.
  A key written over, deleted or evicted meanwhile stayed allocated until
  then, and was counted against `maxmemory`: each write over the limit
  evicted a key, which gave nothing back, then the next, until the
  keyspace was nearly empty. 5,000 writes of 8 KB values over keys of a
  14,000-key dataset under a 128 MB limit, during a `BGSAVE`, left 3,324
  keys; during an AOF rewrite 3,744; during a full sync, which also lays
  the whole dataset out in memory for the replica, 1,121 and refused writes
  with `OOM`. The values a snapshot still holds, what it lays out in memory
  (its encoded collections, a full sync's or a backup's image) and what is
  queued for replicas are now not counted against `maxmemory`, as in Redis,
  where they are the forked child's memory or the replicas' output buffers;
  `INFO memory` reports them as `mem_not_counted_for_evict`, which was
  always 0. The same writes now evict nothing. Memory can exceed
  `maxmemory` by that much while the snapshot is written, as a Redis
  process and its child do together; the snapshot now lets each value go as
  soon as it has written it, rather than all of them at the end. Should
  evicting keys still give no memory back, eviction now stops once keys
  taking twice what memory was over the limit by, and a megabyte more, have
  gone with memory use no lower, and writes are refused with `OOM` until it
  comes down, rather than every key going. And with `--io-model tokio` a
  full sync's payload is no longer copied into the replica connection's
  buffer, which kept its size, and `used_memory` over `maxmemory`, for as
  long as the replica stayed connected. 1.1 has the same fault.
  (Reported and analysed by @Parikalp-Bhardwaj.)

- **A slot migration's handoff holds writes until the source knows where
  the slots are (#278).** At the end of a `CLUSTER MIGRATION`, the source
  paused writes for at most `cluster-slot-migration-write-pause-timeout`
  (10 s), and the pause ran out by itself. If sending the last writes and
  the destination's `TAKEOVER` took longer than that, or the `TAKEOVER`'s
  answer was lost, the source took writes for the moving slots again
  without sending them on; when the destination took the slots after all,
  the source deleted its keys, and the writes it had acknowledged since
  were lost. Now writes stay held until the source knows: the destination
  answers the `TAKEOVER`, its claim of the slots arrives, or, asked every
  200 ms over a connection of its own, it says it took the slots, or
  promises that the attempt will not take them (then the source gives the
  attempt up, takes writes again and the destination tries again; a
  `TAKEOVER` it gets later, of that attempt or an earlier one, is
  refused). The timeout is now how long the source waits for the answer
  before it asks. A destination that is down cannot answer: the source
  lets writes go without its answer only once the cluster has marked it
  FAIL and no claim of the slots has arrived, and then claims the slots
  again at an epoch above any the destination can have taken them at, so
  that the destination gives them up if it comes back with them. Why
  writes are still held is logged every 5 s, and `CLIENT UNPAUSE` lets
  them go, as it does a master's hold for a manual failover (#242). A
  handoff whose `TAKEOVER` is answered in time pauses writes as long as
  before.

- **A checkpoint no longer stalls writes on a slow disk (#243).** With the
  AOF on, the checkpoint after a bulk load held `SET`s back for seconds at a
  time on a slow cloud disk. Two things made every write wait for the disk.
  The snapshot went into the page cache at memory speed and was synced at
  the end: a gigabyte queued at the disk at once, with the file system's
  journal behind it, and every append to the AOF needs the journal now and
  then (its size and time). And the log was turned over, old log synced,
  new log synced, directory synced, by whichever thread reached the
  turn-over, holding the log's lock. The snapshot now
  goes to the disk 8 MB at a time, never more than two pieces queued, and
  leaves the page cache once it is there; the new log is written before the
  turn-over, and the old log and the directory are synced after it, by the
  checkpoint, with the lock let go (the new log is not synced before the old
  one is, so that a power failure cannot keep newer writes and lose older
  ones). On a 150 MB/s Azure Standard SSD, during a checkpoint of 5 million
  keys under a steady `SET` load, the longest `SET` went from 2.5 s to under
  0.4 s. On a 100 MB/s Standard HDD, after a bulk load of 2.5 million `SET`s,
  it went from 5 s to under 1 s. On a slow disk under load a checkpoint now takes longer (it
  leaves the AOF its share of the disk); on a fast disk `SET`s and `GET`s a
  second are unchanged.

- **Concurrent writes to one key no longer lose updates when nothing
  observes the write stream** (#271; reported and analysed by
  @Parikalp-Bhardwaj). With
  the AOF off and no replica, nothing ordered two writes to the same key,
  and a command that reads a key and writes it back under separate holds of
  its shard's lock could lose another's write: 50 clients adding 100,000
  distinct elements with `PFADD` ended with a different count every run.
  The same held for `PFMERGE`, `HINCRBY`/`HINCRBYFLOAT` on a new hash,
  `BITFIELD`, `BITOP`, `GETEX`, `RESTORE`, `RENAME`/`RENAMENX`, `COPY`,
  `SMOVE`, the `*STORE` commands and `SORT ... STORE` with their keys in one
  shard, and `SADD`, `HSET`, `ZADD`, `GEOADD`, `VADD` and `LPUSHX` racing a
  command that emptied and removed the key. Every write from a client now
  holds the order of its keys, as it already did with the AOF on or a
  replica attached; so do the active and lazy expiry of keys, eviction and
  the expiry of hash fields. It still propagates nothing unless something
  is listening. `SET`, `INCR` and the like, `LPUSH`/`RPUSH`, `SADD`, `ZADD`,
  `ZINCRBY`, `PFADD` and (with no search index defined) `HSET`, `HMSET`,
  `HSETNX`, `HINCRBY` and `HINCRBYFLOAT` read and write their one key under
  one hold of its shard's lock, and take its order shared while nothing is
  listening, so one hot key still takes as many of them a second as before;
  `SADD`, `HSET`, `ZADD` and their kin now write the collection with its
  shard held, and make a new one with its members rather than empty, and
  `PFADD` writes its registers back only over the value it read them from.
- **A replica no longer keeps a key its master deleted at an `EXPIRE` or
  `PEXPIRE`.** `PEXPIRE k 1` read the clock twice, for the key's new time
  and to see whether that time had already come, and about once in 650
  calls a millisecond began in between. The master then deleted the key at
  once, answered `1`, and sent nothing to its replicas or its AOF: they kept
  the key for good (31 keys of 20,000 in a test; under load, a key written
  to again afterwards held a different value on the replica). As in Redis,
  only a negative time to live now deletes the key at once; a positive one
  that has already run out by then expires the key as any other, with its
  `DEL`. `EXPIRE` had the same race, over a whole second.
- **`EXPIRE`, `PEXPIRE`, `EXPIREAT` and `PEXPIREAT` check `NX`, `XX`, `GT`
  and `LT` before a time that deletes the key (#270).** A time to live of
  `0`, or a moment that had already come, deleted the key and answered `1`
  whatever the condition said: `EXPIRE k 0 NX` deleted a key that had a time
  to live. As in Redis 8.10, the condition is now weighed first (no time to
  live counting as an infinite one); if it fails, the command answers `0`,
  leaves the key and its time to live as they were, and sends nothing to
  replicas or the AOF. `EXPIREAT` and `PEXPIREAT` read only their first
  option, so `NX XX` or `GT LT` went through with the second one ignored,
  and an unknown option was refused only after the key had been deleted;
  they now read every option and refuse these with Redis's errors before
  doing anything. They are now sent, as `EXPIRE` is, as the `PEXPIREAT` or
  `DEL` they came to. (Reported by @Parikalp-Bhardwaj.)
- **`CONFIG GET threads` gives the `--threads` value.** It gave an empty
  reply. `CONFIG SET` with a name and no value to pair with it
  (`CONFIG SET replicaof <host> <port>`, say) now gets Redis 8.10's
  `ERR syntax error` instead of a wrong-number-of-arguments error (#257).

- **A replica no longer keeps a key its master moved, or found expired
  while moving.** A `MOVE` that found its key past its time answered `0`
  but was still sent to replicas and the AOF, and the replica, which never
  takes a key as expired while it applies its master's stream, moved the
  key. It then kept it for good, in the database it moved it to, and later
  kept a new key of the same name in the first. A `MOVE` or `COPY` that
  moved nothing is no longer propagated, as in Redis. And a key that
  expired in the database it was moved to could have its `DEL` sent before
  the `MOVE`: `MOVE` and `COPY ... DB` are now ordered against the key in
  both databases.

- **`expired` comes before the event of a write that makes the key
  again.** When the background sweep, or another client's read, deleted a
  key past its time, its `expired` notification was published after the
  key's shard was let go of. A write that came in between and made the key
  anew (`INCR` on a counter whose window ran out, say) could have its own
  event (`incrby`) published first, which Redis never does. `expired` is now
  published before the shard is let go of.

- **A key past its time is not counted as used.** Under an LRU or LFU
  policy, `MGET`, a `GET` on a replica, a command refused with an error,
  a key a command names twice, and a script's commands could bring the
  idle time or the count of a key already past its time up to date, as if
  it had been used: the lookup wrote the key's use before its deadline was
  looked at. Only a live key's use is written now, and `GET` looks at the
  time once.

- **`lazyfree-lazy-expire` in a config file is applied.** 1.1 accepted the
  directive and ignored it: `CONFIG GET` still said `yes` and expired keys
  still reached the AOF and replicas as `UNLINK` (#232). It is now applied,
  and the startup log does not call it, `latency-tracking` or
  `latency-tracking-info-percentiles` settings without effect.
  `lazyfree-lazy-expire`, the other `lazyfree-*` settings and
  `latency-tracking` take only `yes` or `no`, in a config file and in
  `CONFIG SET`, as in Redis; any value was taken.

- **A script may not run what Redis does not let a script run.** Redis
  refuses, from `EVAL` and `FCALL`, the commands its command table flags
  `noscript`, with "This Redis command is not allowed from script":
  `SAVE`, `BGSAVE`, `BGREWRITEAOF`, `SHUTDOWN`, `CONFIG GET` / `SET` /
  `REWRITE`, `ACL` and `CLIENT` subcommands, `MULTI`, `EXEC`, `WATCH`, the
  subscribe commands, `MONITOR`, `REPLICAOF`, `DEBUG`, `HELLO`, `EVAL`
  itself and others. KiviDB refused only `CLUSTER`, `HOTKEYS` and `BACKUP`,
  and ran the rest. A `SAVE` in a script on a replica could hang it: the
  script held a slot of the write gate and waited for the replication
  applier, which waited for a backup's or a full sync's cut, which waited
  for the gate. The list is now Redis 8.10's. Of `CLUSTER`, a script may
  run what only reads (`INFO`, `NODES`, `SLOTS`, `KEYSLOT`, ...), as in
  Redis, but not what changes the cluster, which Redis allows: a slot's
  handoff here waits for the writes in flight, the script among them.
  `HOTKEYS HELP`, `BACKUP LIST` and `BACKUP STATUS` run from a script, as in
  Redis.

- **A key a command leaves where it was keeps its LFU count.** `GETDEL` of
  a key of another type took the key out, saw its type, and put it back as
  a new key: its time to live was kept, but under an LFU policy its access
  count started again at 5 (#221). `MOVE` to a database that already has
  the key, and `RENAME` of a key to itself, did the same. Each now looks
  at the key and leaves it as it is, counting the lookup as a use, as
  Redis does. A key `MOVE` does move keeps its count and its idle time, as
  its object does in Redis; it used to start afresh.

- **HNSW vectors written after a checkpoint are found again after a crash.**
  A checkpoint (`BGREWRITEAOF`, the automatic AOF rewrite, or `SAVE` /
  `BGSAVE` with the AOF on) writes `dump.kdb` with the HNSW graphs, and
  starts the AOF over with the writes made after it. A server killed after
  that (`kill -9`, a crash, a lost machine) came back with the graphs as the
  snapshot had them: the vectors written since the checkpoint were in the
  hashes and counted in `num_docs`, but no KNN query found them (none of
  1,000 in a test), and a vector deleted or overwritten since was still
  found under its key. A clean shutdown, which writes a fresh snapshot, did
  not lose them. The graph from the snapshot is now brought up to date with
  the keys at startup: vectors it holds unchanged stay as they are, the
  others are inserted, and those of deleted keys or fields are taken out.
  FLAT, TEXT, TAG and NUMERIC fields were rebuilt from the keys already and
  were right. 1.1.2 and 1.1.3 have the bug; files they wrote load correctly.

- **`CLUSTER FAILOVER` under writes no longer waits for its master's pause
  to run out.** With the tokio I/O model (always, for cluster nodes), a
  write that arrived just as its master began the handover waited for it on
  its worker thread, and the task that thread would have run next waited
  with it: no other thread takes that one (tokio's LIFO slot). When it was
  the replication hub, which the handover waits on to know that everything
  has been sent to the replica, the master answered only when its pause on
  writes ran out: the failover took the whole pause, with writes held all
  that time, or, now that a replica has 5 s to take over, was given up. Seen
  as an intermittent CI failure of
  `manual_failover_swaps_roles_without_losing_acknowledged_writes`. Nothing
  was lost: writes went on at the master. The write now hands the thread's
  other tasks to another thread while it waits.
- **A replica of a KiviDB master older than 1.1.3 no longer keeps the keys
  that master expires.** Since 1.1.3 a replica does not expire keys by its
  own clock: it waits for the `DEL` (or `UNLINK`) its master sends for each
  key it expires, so that the two cannot come apart. A 1.1.2 or older master
  sends none, so a newer replica following it (as in the recommended
  upgrade order, replicas first) kept every key the master expired: unseen
  by reads, but in memory, and still there after the master was upgraded
  if the replica went on by a partial resync. Ten keys of `PX 1000` left a
  1.1.2 master at one key and its replica at eleven, for good. A replica now
  asks its master which release it is (it already did, for `FT.DROPINDEX
  DD`): under a master that sends no deletions (KiviDB 1.1.2 and before) it expires keys
  itself, deleting them locally and propagating nothing, as every replica
  did before 1.1.3. A master now says in `INFO server` that it sends them
  (`kividb_expired_keys_propagated:1`); 1.1.3 and later 1.1 releases are
  known by their version; a master that is not KiviDB (Redis, Valkey) sends
  them; and one whose `INFO` cannot be read (refused to the replication user
  by an ACL, say) is taken to send them, as 1.1.3 took every master: a
  replica that waits for deletions that never come keeps keys that read as
  gone, while one that also deletes keys under a master that sends them can
  come apart from it. And when a replica is continued by a master that
  sends deletions (a partial resync) while its dataset may hold keys left
  by one that did not (it has followed such a master, or loaded its dataset
  at startup), it first deletes the keys whose time ended before that
  master started, before applying anything of its stream; a key that
  expired later is that master's to delete. Only the replica's own clock is
  read, against the master's `uptime_in_seconds`. Under a master that sends
  deletions nothing changes: no key expires while a dataset is loaded or
  the master's stream applied, and the replica deletes none itself.
  Fixes #231.

- **`FT.DROPINDEX index DD` deletes the documents a batch at a time, and
  only documents of the index (#275).** The documents are deleted 256 at a
  time, each batch a write of its own sent to replicas and the AOF as one
  `DEL`, so an index of millions of documents does not hold up a replica's
  full sync, a checkpoint, or writes to other keys while it goes: about 3
  seconds a million documents. Each document leaves the index as it goes,
  and the index itself goes last, so a `DD` cut short can be run again; it
  went first. The documents were picked before any was deleted, and whatever
  a key held by then was deleted: a key written meanwhile as a string, or as
  a hash under an `ON JSON` index, went too, where run after that write `DD`
  would have kept it. `DD` now takes each document's write order, and
  deletes a key only if it is still a document of the index, deciding under
  its shard's lock. As in 1.1.3, replicas and the AOF get the `DEL`s and
  then the drop without `DD`, for HASH and JSON indexes and for an index in
  any database (its `DEL`s are sent in it); a replica writes the same to its
  own AOF. A `DD` sent by a master of 1.1.2 or older is run as that master
  ran it, keeping the documents (the replica asks its master which release
  it is), and so is a `DD` found in an AOF: nothing in the file says which
  release wrote it, and keeping loses no data. Redis sends a `DEL` per
  document and the drop as `_FT._DROPINDEXIFX … _FORCEKEEPDOCS`, all inside
  `MULTI`/`EXEC`; KiviDB sends `FT.DROPINDEX index`, which a replica of an
  older release also understands, and no `MULTI`, which for a large index
  would be one transaction of millions of commands.

- **`FT.AGGREGATE … ADDSCORES` shows the score in every row (#234).** As
  in Redis 8.10, each row now starts with `__score`, whatever else the
  command loads, sorts by or computes. It showed only where a `LOAD` or a
  `SORTBY` named `@__score`, and a plain `ADDSCORES` gave rows with no
  fields. A `GROUPBY`'s rows have no score of their own, as before.
  `FT.EXPLAIN` writes `NOT{`, `OPTIONAL{` and `<empty>` as Redis does
  (it wrote `NOT {`, `OPTIONAL {` and `<EMPTY>`), `FT.EXPLAINCLI` ends
  with Redis's empty last line, and `FT.DEBUG HELP` lists the subcommands
  instead of answering that it is not one. A query word shorter than
  `search-min-stem-len` is shown, and looked for, with its stems:
  the length decides which words of a document are indexed with a stem,
  not what a query looks for, in Redis as here.

- **`VADD` refuses what it does not know (#235).** A `DISTANCE` it did not
  know was taken as COSINE, and an option it did not know, or one missing
  its value, was skipped. Now, as Redis 8.10 answers: `ERR invalid option
  after element`; `ERR invalid M` for an `M` outside 4 to 4096 and `ERR
  invalid EF` for an `EF` outside 1 to 1,000,000 (they were not checked);
  and `ERR invalid vector specification` for a vector given wrong, which
  includes `VALUES 0` and a NaN, both of which used to make a set; a
  vector of another dimension than the set's is refused in Redis's words
  (`ERR Vector dimension mismatch - got 3 but set has 2`).
  `DISTANCE COSINE | L2 | IP`, before the vector or after the element, is
  KiviDB's own: Redis 8.10's vector sets are cosine only and refuse the
  word. An unknown value is `ERR invalid DISTANCE: use COSINE, L2 or IP`,
  and one other than an existing set's is `ERR asked distance mismatch
  with existing vector set`, as Redis refuses a quantization the set was
  not made with (it was ignored; leaving `DISTANCE` out still means the
  set's own).

- **An index's walks over its documents are ordered against writes to
  them (#275).** `FT.ALTER`'s backfill of the fields it adds (vector, TEXT,
  TAG and NUMERIC) read each document as it found it and indexed that, and
  a write to the document meanwhile, which had indexed what it wrote, could
  be overwritten in the index by the older copy: a search then found the
  document by its old vector, words or tags until its next write. A hash
  or JSON document is changed in place, under its own lock, which a walk
  holding its shard's lock does not keep out. `FT.CREATE` looked through
  the documents before it registered the index, so a document written in
  between was in no index until its next write. Now `FT.CREATE` registers
  the index first, and every walk takes each document's write order, reads
  it as it is then and indexes that: a write falls before the read or after
  the indexing, and indexes the document itself. (Every write now holds its
  keys' order: see #271.)

- **After a shutdown, the port no longer takes connections nobody answers.**
  On Linux with io_uring (the default), the server's port went on accepting
  connections for a moment after the process had exited, until the kernel
  had cleaned up after it. A client that connected then, such as one
  waiting for the server to come back after a restart, got a connection
  that never answered and was then reset, as if the server had come back
  and failed. A connection made while the final snapshot was being written
  was accepted and then dropped. The plaintext port now stops listening as
  soon as the shutdown begins (`SHUTDOWN`, SIGTERM or SIGINT), so those
  connections are refused at once; the connections already open are kept
  until the process ends, as before. No data was lost: the final snapshot
  was complete.

- **Eviction keeps the keys the policy wants kept.** Under `allkeys-lfu`,
  with 20,000 keys read again and again and 300,000 keys of 1 KB written
  once into 64 MB, 76% of the read keys were left at the end, where Redis
  8.10 keeps 96%; and of the read keys that went, four in five had been
  read more often than every key still there that never was. The keys
  looked at to choose one were a run of buckets from a random one, and the
  first key after a run of empty buckets came up far more often than any
  other: the same few places were looked at again and again, what the
  policy did not want went from them, and in time they held only keys it
  wanted, one of which then went. Each key looked at is now at a place
  picked at random, every key as likely as any other, and the four keys a
  thread wanted least after the one it deleted are looked at again at its
  next eviction, read as they are then. The same test now keeps 96%; with
  the writes spread over a minute under `allkeys-lru`, 26% of the read keys
  are kept (16% before, Redis 23%). An evicting write no longer asks every
  shard of every database whether it has keys, a load from each of 2,048
  lines on 16 cores for 16 databases: a thread keeps the answer for 10 ms.
  The stream of that test is written in 2.3 s, where it took 2.8 s (Redis
  2.4 s).

- **Search: a document whose key has expired no longer matches.** A key
  past its time to live that nothing had deleted yet (the expiry cycle runs
  every 100 ms) was still counted and returned by `FT.SEARCH` and
  `FT.AGGREGATE`. It is no document now, as a read of it finds.
- **On io_uring, `CONFIG SET port` opens the plaintext port.** On the
  io_uring I/O model, the default on Linux, `CONFIG SET port` was refused
  with `Unable to listen on this port: Address already in use` for any port,
  also one nothing had used: the check that the port is free was made again
  before each worker's socket, and the first of them made the port look
  taken. Now the port is opened with a socket for each worker, set as at
  startup, before the reply; a move shuts the old sockets down before the
  reply, so a connection that comes after it is refused, and one accepted
  just before is served. Connections already open stay up. The tokio I/O
  model was not affected, nor was `tls-port`. Moving the port on io_uring
  has failed this way since it came in 1.1.1. Reported by KiviDB Cloud.
- **A graceful shutdown no longer loses writes it acknowledged.** On SIGTERM
  or `SHUTDOWN`, the server stopped accepting connections but let the ones
  already open go on running commands while it wrote its final snapshot.
  The snapshot is cut at one moment, so a write made after that moment was
  acknowledged, then lost when the process exited. A test that wrote from
  six clients through a `SHUTDOWN` lost 2,000 to 3,700 acknowledged INCRs of
  about 23,000. Found by a Kubernetes test: deleting a master pod lost 92
  acknowledged writes. No command runs now from the start of the final
  snapshot to the exit, as in Redis; clients waiting on a reply see their
  connection close.
- **A cluster node no longer deadlocks when peers' slot claims arrive as an
  atomic slot migration finishes.** The cluster bus, taking in a peer's slot
  claims, took the migration table and then the slot table, and the end of a
  migration took them in the other order: the two could wait on each other
  for good. Both now take them in one order. A node whose bus has not run
  for 10 s now logs `The cluster bus has not run for N s`, and logs again
  when the bus runs again.

- **A manual failover no longer loses writes when its election is slow
  (#185, #242).** `CLUSTER FAILOVER` has the master hold writes while its
  replica catches up and wins an election. The master held them for 5 s, and
  the replica took over whenever it won, however late that was. Each voter
  syncs its vote to disk before it answers, and on a busy disk that can take
  seconds. If the election took longer than 5 s, the master started taking
  writes again, and the ones it acknowledged after the replica took over and
  before it heard about it were lost. That is the likely cause of the 63
  writes one CI run lost. Now the replica has 5 s from asking to catch up
  and win, as in Redis; if it hasn't won by then it gives the failover up
  (`Manual failover abandoned` in its log). The master holds writes until it
  hears that its replica took over (they are then redirected with `MOVED`)
  or, once 10 s are up, until a majority of the masters and every replica of
  it have answered a `PING` without holding it FAIL, each replica as its
  replica: no replica can be elected without such a majority. A failover
  given up costs that one round trip more. And under load, a master too slow
  to answer the cluster bus could be marked FAIL while it was up, and kept
  acknowledging writes after its replica was promoted, until it heard of the
  promotion; those were lost (107 `INCR`s in one run). Now a master that the
  cluster tells it has been marked FAIL, and that has a replica that could
  take over, serves none of its slots until it has made sure of them in the
  same way: commands on its keys are answered `-CLUSTERDOWN`, and `CLUSTER
  INFO` says `cluster_state:fail`. Its replicas are about to stand for
  election. With no failover, that lasts until the other nodes clear the
  verdict, at most twice the node timeout after they reached it. Redis 8.10
  answers `-CLUSTERDOWN` there too, by another route: its single thread
  answers the bus and clients alike, and a master whose messages do not get
  through sees the others as unreachable. A KiviDB master's bus runs beside
  its clients and can fall behind them, and it hears the others, so its own
  view of the cluster said nothing was wrong. Redis does take writes again
  the moment a manual failover runs out of time on its master, without
  asking whether it still owns its slots. `CLUSTER FAILOVER FORCE` and
  `TAKEOVER` are unchanged.

- **A transaction, and a script, reach replicas and the AOF as one step
  (#172).** On the master a transaction ran as one step, but its writes went
  to replicas one by one, and a replica applied them one by one: a client
  reading from a replica could see half of a transfer, the money gone from
  one account and not yet in the other. The same was true of a script that
  writes more than once. In the AOF, a transaction's records were written
  separately, so a process killed between two of them left half the
  transaction in the log, and the restart replayed that half. Now, as in
  Redis, the writes of a transaction or a script that writes more than once
  go to replicas and to the AOF between a `MULTI` and an `EXEC`. A replica
  applies them together, with no command of its own clients in between,
  and a restart drops a transaction whose `EXEC` never reached the file
  (`Revert incomplete MULTI/EXEC transaction in AOF file` in the log) and
  cuts it off the file. One that writes once is sent as that one write, as
  before. A KiviDB replica following a Redis master, which has always sent
  `MULTI` and `EXEC`, now applies those transactions as one step too.
  Rolling upgrades: upgrade replicas before their master, as usual. A 1.1.x
  replica of an upgraded master still applies every write, one by one as
  before, but logs `Replicated command error (non-fatal): ERR unknown
  command 'MULTI'` (and `'EXEC'`) for every transaction; a 1.1.x server
  started on an AOF this version wrote logs the same while it replays it.
- **`VSIM` and `VLINKS` `WITHSCORES` score cosine as Redis does (#171).**
  They gave the cosine itself, from -1 to 1. Redis gives `(1 + cosine) / 2`,
  from 0 to 1: identical vectors score 1 in both, but vectors at right
  angles scored 0 here and 0.5 in Redis, and opposite ones -1 and 0. The
  order of the results was always the same. A threshold an application
  sets on the score (`score > 0.8`) now means what it means on Redis.
  Sets made with KiviDB's own `DISTANCE IP` or `DISTANCE L2` keep their
  scores.

- **Three small ones (#173):**
  - `DEBUG POPULATE` replied `OK` and made nothing. It makes its keys now,
    as Redis: `DEBUG POPULATE count [prefix] [size]`, `key:0` onwards
    holding `value:0`…, cut or padded with zero bytes to `size`, leaving
    keys that are there alone.
  - An `LMOVE` (and `RPOPLPUSH`, `BLMOVE`, `LMOVEM`) that emptied its source
    published `del` first, and the pop before the push. It now publishes in
    Redis's order: the push, the pop, then the delete.
  - `MEMORY DOCTOR`, finding fragmentation, said to turn on `activedefrag`.
    With it on, as it now is by default, it says that it is working
    through it, and that `MEMORY PURGE` gives memory back at once.

- **`XREAD BLOCK` left its registration behind when it ended without data
  (#170).** A reader that timed out, was unblocked, disconnected or was
  woken by another of its streams stayed registered on every stream it
  had named until an `XADD` to that stream. A client polling idle streams
  with a short `BLOCK` grew the server's memory without limit. A reader is
  now taken out of every stream it waited on when its read ends, in
  constant time however many others wait on the same stream. (Found and
  fixed by @Parikalp-Bhardwaj in #175.)

- **With the AOF on, a write is acknowledged once its record is in the file
  (#147).** It was acknowledged as soon as its record was queued for the
  AOF's writer, so a process killed with no warning (`kill -9`, the OOM
  killer, a container stopped without a grace period) lost writes its
  clients had been told were made: one to four in our tests, more under a
  burst. As in Redis, the replies to a batch of commands that wrote now wait
  for their records to reach the file (the page cache: `appendfsync
  everysec` still syncs it within the second, so a crash of the machine
  can lose up to a second, as in Redis). Waiting connections are answered
  together by one write, a group commit; reads, and everything with the AOF
  off, wait for nothing. A connection writes its own records before it
  replies, with no thread to wake. It costs writes: on a 16-core server
  with the AOF on, 20-28% of `SET`s a second with 50 clients and
  pipelined, under 10% with one client, nothing for reads. The new setting
  `aof-ack-after-write no` (default `yes`, also `CONFIG SET`) gives 1.1's
  behaviour and speed back, for those who would rather lose the last few
  writes to a kill. A reply waits at most 5 s for its record: when the disk
  falls further behind than that, it is sent anyway, and a process killed
  then can lose that write. `INFO persistence` counts those replies in
  `aof_acks_before_write` (0 on a disk that keeps up).

- **Pub/Sub: channel names are binary-safe, and a subscriber over the soft
  limit is cut off on time (#161).** `PUBLISH` refused a channel name that
  was not UTF-8, and `SUBSCRIBE` changed one into another (`\xff` became
  `�`); names are now bytes, as in Redis, through `PUBSUB CHANNELS` and
  `NUMSUB` and across a cluster's nodes. A subscriber over the 8 MB soft
  limit for 60 seconds was disconnected only when another message was
  published to it; a check every second now does it.

- **More of `INFO` and `CLIENT LIST` is measured (#152, #158).**
  `mem_replication_backlog` is what the backlog holds, and
  `mem_clients_normal` and `mem_clients_slaves` what the clients' query
  buffers hold (they were 0); `CLIENT LIST`'s `multi` is the commands a
  client has queued in its transaction (-1 outside one), `watch` the keys it
  watches, and `tot-mem` its query buffer (they were -1, 0 and 0);
  `clients_in_timeout_table` counts the clients blocked with a timeout.
  `INFO all` and `everything` give a `keysizes` count up to 10 seconds old,
  so that an exporter scraping them pays for one pass over the keys per 10
  seconds rather than one each time (`INFO keysizes` counts now).
  `MEMORY MALLOC-STATS` says what Redis says when it is not built with
  jemalloc, as KiviDB is not: `Stats not supported for the current
  allocator`; it was a fixed piece of XML. The allocator's internals
  (`allocator_active`, its ratios) are not something KiviDB can read, and
  `fd`, `obl`, `oll`, `omem` and `argv-mem` have no counterpart in how it
  writes replies.

- **Scripts: the `struct` library (#154).** `struct.pack`, `struct.unpack`
  and `struct.size`, with Redis's formats (`>`, `<`, `!`, `x`, `b`/`B`,
  `h`/`H`, `l`/`L`, `T`, `i`/`I` with a size, `c` with a size or `c0`, `s`,
  `f`, `d`). A script that used it failed with `attempted to access
  nonexistent global variable 'struct'`.

- **Shard channels: `SPUBLISH` reaches a replica's subscribers, and
  `SSUBSCRIBE` is routed in a cluster (#161).** Standalone, `PUBLISH` went
  down the replication stream to subscribers on replicas, and `SPUBLISH` did
  not. In a cluster, `SSUBSCRIBE` succeeded on any node, which got the
  channel's messages only if it had the channel's slot; as in Redis, it is
  now answered `MOVED` by a node that does not have the slot (a replica of
  its master takes it), and `CROSSSLOT` for channels of more than one slot.

- **Search: synonym groups had no effect (#130).** `FT.SYNUPDATE` kept its
  groups, and `FT.SEARCH` for one term of a group did not find documents with
  another. As in RediSearch, a query term now matches every term of the
  groups it is in, in documents indexed before the group was made as well as
  after. A quoted phrase is matched as written.

- **Vector sets: `VSIM ... FILTER` filters; `REDUCE` is refused; `VINFO`
  says how vectors are kept (#132).** `FILTER` was taken and ignored, so an
  application that filtered by attribute got elements that did not match. It
  now takes Redis's expressions over the elements' JSON attributes
  (`.color == "red" and .size > 3`, `"a" in .tags`, `.year in [2024,
  2025]`, arithmetic, `not`, `**`, ...), and only the elements that pass are
  scored; the search being exact, `FILTER-EF` changes nothing. An element
  without the field asked for does not pass, as in Redis; an expression that
  is not one is `ERR syntax error in FILTER expression`. `VADD ... REDUCE`
  was taken and ignored, and the set kept the dimension given; it is now
  refused. `Q8` and `BIN` are still taken, with the vectors kept at full
  precision, and `VINFO` reports `quant-type` `f32`, Redis's name for that,
  where it said `NOQUANT`.

- **Keyspace notifications: Redis's event names, events from the commands
  that sent none, and `keymiss` (#160).**
  - Named as in Redis: `INCR`, `DECR` and `DECRBY` send `incrby` (they sent
    `incr`, `decr`, `decrby`); `GETDEL` `del`; `GETSET` and `SETNX` `set`;
    `GETEX` `expire` or `persist`; `LMOVE` `lpop` or `rpop` on the source and
    `lpush` or `rpush` on the destination (it sent `lmove` on both). A
    listener on `__keyevent@0__:incrby` or `:set` missed these.
  - Sent now: `setrange` (`SETRANGE`), `setbit` (`SETBIT`, a `BITFIELD` that
    writes), `set` or `del` (`BITOP`'s destination), `pfadd` (`PFADD`,
    `PFMERGE`), `zadd` (`GEOADD`), `move_from` and `move_to` (`MOVE`), and the
    JSON, time series and vector set commands' own (`json.set`, `ts.add`,
    `vadd`, ...), under a new `d` class, which `A` includes, as in Redis.
  - `m`: a read that looks for a key and does not find it sends `keymiss`.
    It never fired.
  - A `notify-keyspace-events` with a character that is not a flag is
    refused, by `CONFIG SET` and in the config file; `KEAQ!` was taken as
    `AKE`.

- **The script cache had no limit (#155).** Every distinct script sent with
  `EVAL` stayed cached until `SCRIPT FLUSH`, so a client that wrote its
  values into the script (rather than passing them as arguments) grew it for
  ever: 20,000 such `EVAL`s left 20,012 scripts and 4.6 MB. As in Redis 7.4,
  the cache keeps 500 scripts sent only with `EVAL`, letting the least
  recently used go (`EVAL` or `EVALSHA` of one counts as a use), and counts
  them in `evicted_scripts` in `INFO stats`. Scripts loaded with
  `SCRIPT LOAD` are not counted and stay.

- **Scripts: `redis.log` writes to the log; `redis.replicate_commands()` and
  `redis.set_repl()` exist (#154).** `redis.log` did nothing; it now writes
  its arguments, joined by spaces, at Redis's level for it (`LOG_WARNING`
  as a warning, `LOG_NOTICE` as info, ...). `redis.replicate_commands()`,
  how scripts asked before Redis 7 to be replicated as their effects (job
  queues, rate limiters), returns true, as in Redis 7: KiviDB always does
  so. Scripts that opened with it failed before doing anything.
  `redis.set_repl(redis.REPL_ALL)` is taken; keeping a script's writes from
  the AOF or the replicas is not supported, and is refused rather than
  ignored.

- **A compaction rule wrote its open bucket as samples arrived, and
  `LATEST` changed nothing (#128).** As in RedisTimeSeries, the destination
  now gets a bucket once it has closed (when the first sample of a later one
  arrives), and again if a sample is added to it later; the bucket still
  open is reported only with `LATEST`, on `TS.GET`, `TS.MGET`, `TS.RANGE`,
  `TS.REVRANGE`, `TS.MRANGE` and `TS.MREVRANGE`. Dashboards and downsampling
  jobs saw partial values as final. A compaction knows its source:
  `TS.INFO` reports `sourceKey`, and a destination takes one source only
  (`TSDB: the destination key already has a src rule`). A snapshot with a
  compaction in it is not readable by 1.1.2 and older.

- **Scripts that only read run on a replica (#145).** `EVAL`, `EVALSHA` and
  `FCALL` were refused with `READONLY` on a replica before the script ran,
  even when it only read, so read/write splitting and cluster clients with
  `READONLY` failed. As in Redis, a script now runs on a replica and a write
  it makes is refused there; a script whose shebang declares it may write
  (no `no-writes` flag), and a function registered without `no-writes`, are
  refused before they run.

- **`SCRIPT KILL` replied `OK` to a script that had written, which ran on
  (#129).** It looked for the script's writes on the thread of the client
  that sent it, where there were none, so it answered `OK`; the script,
  knowing it had written, carried on, and the server stayed `BUSY`. As in
  Redis, it now answers `UNKILLABLE Sorry the script already executed write
  commands against the dataset.`, and `SHUTDOWN NOSAVE` is the way out.
  `FUNCTION KILL` is the same.

- **`ACL GENPASS` with 1 to 4 bits returned an empty password (#140).** It
  gives a hex digit per 4 bits, as Redis does: one digit for 1 to 4 bits,
  three for 9 to 12. Whole bytes were taken, so under 8 bits gave none, and
  an empty password matches an empty `AUTH`.

- **`CLUSTER REPLICAS` and `CLUSTER SLAVES` reply with an array (#138).**
  They replied with one string, the replicas' lines joined by newlines; now,
  as in Redis, one bulk string per replica in the `CLUSTER NODES` line
  format, and an empty array for a master without replicas.

- **`CLUSTER SLOT-STATS ORDERBY` sorts descending by default (#139).** It
  sorted ascending, so `ORDERBY key-count LIMIT n` returned empty slots;
  as in Redis, it now returns the busiest first unless `ASC` is given.

- **`WAITAOF` said a write was on disk with the AOF off (#137).** It replied
  `[1, 0]`, one local fsync, when nothing is written to an AOF. With the AOF
  off, `WAITAOF` with `numlocal` above 0 is now refused, as in Redis
  (`ERR WAITAOF cannot be used when numlocal is set but appendonly is
  disabled.`), and `WAITAOF 0 ...` replies `[0, 0]`. With the AOF on, the
  first number is 1 once the write is fsynced, whatever `numlocal` asked
  for, as in Redis; it was 0 for `numlocal` 0.

- **`ACL HELP` answers; `COMMAND` with an unknown subcommand is an error
  (#134).** `ACL HELP` was an unknown subcommand, in an error that said to
  try `ACL HELP`; it now lists ACL's subcommands, as Redis does. `COMMAND
  NOPE` replied nil; it now replies `ERR unknown subcommand 'NOPE'. Try
  COMMAND HELP.`, as the other containers and Redis do.

- **`COMMAND` no longer lists `GEODELBYMEMBER` (#126).** It was in the
  command tables with nothing behind it, and answered `unknown command`;
  Redis has no such command either (`ZREM` removes a member of a geo set).

- **`INCR` at the largest integer wrapped to the smallest (#124).** `INCR` on
  `9223372036854775807` stored `-9223372036854775808` (and a debug build
  panicked); it now answers `ERR increment or decrement would overflow` and
  leaves the value, as `INCRBY` and Redis do.

- **Monitoring saw less than Redis shows (#158).** The latency monitor's
  `command` and `fast-command` events are recorded when a command takes at
  least `latency-monitor-threshold` (in the config file too), as in Redis;
  they were recorded by `slowlog-log-slower-than`, so with the defaults
  `CONFIG SET latency-monitor-threshold` recorded nothing, and
  `fast-command` was any command under a millisecond rather than a command
  Redis flags fast. `LATENCY LATEST` gives four fields, the maximum
  included, which redis_exporter reads; `LATENCY HELP` answers.
  `INFO latencystats` gives each command's percentiles
  (`latency-tracking-info-percentiles`), from the same histogram as
  `LATENCY HISTOGRAM`, so to its power of two. `instantaneous_input_kbps`
  and `instantaneous_output_kbps` are measured; `INFO server` gives
  `slowlog_log_slower_than:-1` when the slow log is off, the
  `multiplexing_api` in use (`io_uring`, `epoll`, ...), the `config_file`
  and the `executable`; `maxclients` is the one in effect.

- **`mem_fragmentation_ratio` was virtual size over RSS, so `MEMORY DOCTOR`
  always warned (#152).** It is now Redis's: RSS over `used_memory`, on
  every platform (it was a fixed `1.0` on macOS and Windows), with
  `mem_fragmentation_bytes` their difference. An empty Linux server
  reported `176.19`, and one with 100,000 keys `56.67`, where the ratio was
  about 1.8; dashboards and alerts above 1.5 always fired. `MEMORY DOCTOR`
  follows Redis's rules: nothing to say about an instance using under 5 MB,
  fragmentation above 1.4 only when it is over 10 MB, and a peak half as
  large again as now. `used_memory_peak` is the peak of `used_memory`,
  sampled every 100 ms, not the most RSS seen when `INFO` ran;
  `used_memory_startup` is measured at startup, not a fixed 1 MB. `CONFIG
  GET lazyfree-lazy-user-del` answers `no`, which is what `DEL` does.

- **`LASTSAVE` was 0 after a restart, and some persistence fields never
  changed (#149).** `LASTSAVE` and `rdb_last_save_time` now start at the
  server's start, as in Redis, and move with every save of the whole
  dataset: `SAVE`, `BGSAVE`, the save at shutdown, a replica's after a full
  sync, and a checkpoint of the AOF (`BGREWRITEAOF`, an automatic rewrite,
  `CONFIG SET appendonly yes`), which writes `dump.kdb` too; they moved only
  for `SAVE` and `BGSAVE`. `aof_last_rewrite_time_sec`,
  `aof_last_rewrite_time_ms` and `aof_last_bgrewrite_status` report the last
  rewrite (they were always `-1` and `ok`), and `rdb_last_bgsave_time_sec`
  how long the last `BGSAVE` took, not when it ended.

- **`INFO stats` reported no commands, hits or misses on a quiet server
  (#136).** `total_commands_processed`, `keyspace_hits` and
  `keyspace_misses` were counted in batches of 128 on each thread, and only
  the full batches reached `INFO`: after a few commands, all three were 0,
  and a hit-rate panel showed a server doing nothing. Each thread's count is
  now added up when `INFO` reads it, at the same cost on the hot path.
  `total_reads_processed` and `total_writes_processed`, always 0, now count
  reads from and writes to client connections.

- **A backup sealed before a restart could not be cleaned up, and stood in
  the way of the next one (#150).** A backup's state was only in memory:
  after a restart, `BACKUP CLEANUP` said there was no backup and
  `BACKUP START` that the directory was not empty, until its files were
  deleted by hand; its `backup-sealed-ttl` never ran out. At startup, a
  complete backup in `backupdirname` is now taken up again as sealed
  (`BACKUP LIST`, `BACKUP CLEANUP`, and the TTL, counted from the seal), and
  what a backup cut short by the restart left there as failed, cleared by
  `BACKUP CLEANUP` or the next `BACKUP START`.

- **Settings `CONFIG SET` takes stopped the server in the config file
  (#142).** `tracking-table-max-keys`, `array-slice-size`,
  `array-sparse-kmax`, `array-sparse-kmin`, `stream-node-max-entries`,
  `stream-node-max-bytes` and `busy-reply-threshold` (`lua-time-limit`)
  were unknown directives, and had no flag either: they could only be set
  after every start. They are now read from the file, checked as
  `CONFIG SET` checks them. Redis's settings KiviDB has no use for
  (`maxmemory-clients`, `client-query-buffer-limit`,
  `latency-tracking`, the encodings, and any other of Redis 8's) are
  accepted with a warning, as `hz` and `timeout` already were, so that a
  `redis.conf` carried over starts. A name that is neither KiviDB's nor
  Redis's still stops it.

- **Search: scores drifted, and KNN was ignored in `FT.AGGREGATE`
  (#162).**
  - BM25 counted every write of a TEXT field as a new document, and a
    delete took nothing away: after documents came and went, a word's
    rarity and the average length were wrong, and one document's score for
    a word fell a hundredfold after 200 others were added and deleted. A
    field written again also still matched the words it had held. What
    each document's TEXT fields contribute is now kept, and taken back out
    when a field is written again or the document goes; a delete no longer
    walks every posting list to find its words.
  - A KNN clause in `FT.AGGREGATE` (`*=>[KNN 10 @v $q AS d]`) keeps the
    nearest `k` of what the filter left, exactly, with the distance under
    its name for `LOAD`, `SORTBY` or `GROUPBY`, and in a cluster the
    nearest of every master's; it was dropped, and every document went on.

- **A JSON document from Redis 8 made a whole snapshot unreadable (#157).**
  RedisJSON 8 saves an array of numbers all of one kind as a CBOR typed
  array (RFC 8746): `[1, 2]` as 8-bit integers, `[1.5, 2.5]` as half
  floats. The reader took them for byte strings, `CBOR byte strings have
  no JSON form`, and refused the file: a `dump.rdb` copied from Redis 8.10,
  a `--preload-file`, or a replica's full sync from a Redis 8.10 master
  loaded nothing, and `MIGRATE` of such a document failed with
  `ERR Bad data format`. Typed arrays of every width and byte order are
  read.

- **`MEMORY USAGE key SAMPLES 0` panicked (#151).** On a hash, a set or a
  sorted set it divided by zero: the worker thread panicked and the
  client's connection closed. `SAMPLES 0` now looks at every element, as
  in Redis and as `MEMORY HELP` says; a count that is not a number is an
  error rather than a silent 5, a negative one or an option other than
  `SAMPLES` a syntax error.

- **An AOF turned on at runtime grew for ever (#146).** The thread that
  rewrites the append-only file once it passes `auto-aof-rewrite-min-size`
  and grows by `auto-aof-rewrite-percentage` was started only by a server
  that had the AOF on at startup; after `CONFIG SET appendonly yes`, the
  file was never rewritten until a restart or a `BGREWRITEAOF`. It is now
  started whatever the setting, and waits while the AOF is off.

- **A snapshot could hold half a transaction (#148).** With the AOF off,
  `BGSAVE` and the save at shutdown copied the dataset a shard at a time
  while writes went on, so a `MULTI`/`EXEC`, a script or an `MSET` whose
  keys were in two shards could be saved half applied; and with it on, a
  checkpoint, a backup or a full sync could cut between two commands of
  one `EXEC`. A snapshot is now the dataset at one moment with the AOF on
  or off: it is captured with writes held, strings by reference, and
  written while they go on, and `EXEC` is one write to every cut.

- **A write of several keys could be seen half done (#159).** Keys are
  spread over shards that threads work on at once, and only `MSET`,
  `MSETNX` and `MGET` locked all of theirs together: a reader could find
  a `DEL` of 200 keys with some gone and some not, a `RENAME` with neither
  key there, a `SUNIONSTORE`, `SORT ... STORE` or `LMOVE` part way. In
  Redis every command is one step. A write naming keys of more than one
  shard now runs alone, as `EXEC` does: other commands wait for it, which
  costs only those writes, not single-key ones or `MSET`.
  And three transaction fixes:
  - a command refused by ACL (`NOPERM`) inside `MULTI` aborts the
    transaction, as any other refused command does: `EXEC` ran the rest;
  - a write that changed nothing (`SET ... NX` on a key that exists, `SADD`
    of a member there already, `EXPIRE` of a missing key) no longer fails
    a `WATCH` on the key, as in Redis;
  - on a replica, the writes its master sends fail a `WATCH`, as a client's
    do; they did not.

- **A client using client-side caching could be left serving changed keys
  (#161).** Invalidations were queued for a connection with room for 512
  (256 under io_uring), and one that found the queue full was dropped
  without a trace: the client kept a value that had changed, and was never
  told. The queue now holds 65536, which costs nothing until it is used,
  and a client that falls further behind than that is closed, with a line
  in the log, so that it drops what it cached, as Redis closes a client
  past its output buffer limit. `SPUBLISH` with the wrong number of
  arguments named `publish` in its error.

- **A replica of a replica got one copy of the data and nothing after
  (#144).** A replica took `PSYNC` from a node of its own, sent it its
  dataset, and never passed on its master's writes, while the node
  following it reported its link up. KiviDB does not chain replicas: a
  replica now answers `PSYNC` and `SYNC` with `ERR this server is a replica,
  and KiviDB does not chain replicas: replicate from its master instead`,
  so the would-be replica's link stays down, and says why in its log. A
  master made a replica (`REPLICAOF host port`) lets go of the replicas it
  had, rather than keep them connected with nothing to send them.

- **A script on a cluster node could write a key another node owns (#153).**
  `redis.call` was not routed: a script given a key of its own node could
  `SET` one of another node's slots, and the key was stored here, where no
  client would look for it, and copied to this node's replicas and
  snapshot. As in Redis, a script now uses only keys this node serves
  (`ERR Script attempted to access a non local key in a cluster node`),
  and, unless it is flagged `allow-cross-slot-keys`, only keys in its own
  slot: that of its first key, or of the first key it uses
  (`ERR Script attempted to access keys that do not hash to the same
  slot`). The flag, on a script's first line or a function, was accepted
  and ignored; it now does what it does in Redis.

- **Memory of deleted keys' table slots was never given back (#113).** A
  shard's hash table, of values and of expiry times, grew as keys came and
  kept its size as they went: after a reshard moved half the keys away, or
  a big delete, every empty slot stayed in memory. Each shard's tables are
  now looked at about once a second, and one holding under 4/9 of what it
  has room for is shrunk to its keys and an eighth more, as Redis resizes
  its tables from its cron. A table just shrunk, or just grown, is never
  sparse enough to shrink, so a shard does not go back and forth.

- **After a failover, every other replica of the shard resynced in full
  (#109).** A promoted replica started a new replication stream with
  nothing of the old one, so the failed master's other replicas, asking to
  continue the old master's stream, were sent the whole dataset again,
  just as the shard had lost a node. Now, as Redis does with `replid2`:
  - a replica keeps a backlog of the stream it reads (`repl-backlog-size`),
    in its master's numbering;
  - when it is promoted (election, `CLUSTER FAILOVER`, `REPLICAOF NO ONE`),
    its new stream carries on from where it had read, and it keeps the
    old stream's id as its second, valid up to that point
    (`master_replid2`, `second_repl_offset` in `INFO replication`);
  - a `PSYNC` under that id is continued from the backlog, and `+CONTINUE`
    names the new id, which the replica follows from then on.
  A replica that had read further than the new master still resyncs in
  full: it has writes the new master never saw.

- **An import cut short by a restart of its destination left its keys behind
  (#108).** `CLUSTER MIGRATION IMPORT` copies keys to the destination before
  it takes the slots over; tasks are kept in memory, so if the destination
  went down first, nothing removed the partial copy when it came back. The
  keys stayed, unreachable (`MOVED`) but counted by `DBSIZE`, returned by
  `KEYS` and `SCAN`, saved in snapshots, and live again if the slots were
  later given to that node. The destination now keeps the ranges of the
  imports under way in `<cluster-config-file>.imports` and, at startup,
  deletes the keys it holds in those of them it does not own. Keys moved by
  `MIGRATE` are not touched (they are the only copy). Also: a takeover whose
  cluster config could not be saved is refused, and the slots stay with the
  source, where the save's failure used to be ignored.
- **`CONFIG SET` of a cluster setting said OK and changed nothing (#111).**
  `cluster-slot-migration-handoff-max-lag-bytes` and
  `cluster-slot-migration-write-pause-timeout` now take effect at runtime,
  from the next slot migration's handoff, and `CONFIG GET` shows them. A
  `cluster-*` setting KiviDB does not have (`cluster-allow-reads-when-down`,
  `cluster-migration-barrier`, ...) is refused with Redis's
  `Unknown option` error, where it was taken and ignored. Other settings of
  Redis's that mean nothing here are still taken, as before.

- **Script commands in a build without Lua** said "Lua scripting is not
  supported by KiviDB", which BullMQ and Sidekiq users read as KiviDB not
  running their queue. `EVAL`, `EVALSHA`, `SCRIPT`, `FUNCTION` and `FCALL`
  now say this build has no Lua and name the `lua` or `full` variant to
  use, with the Docker tag (#105).

- **32-bit builds** (i386 and other 32-bit targets) didn't compile (#99):
  the key hash used 64-bit constants in a `usize`, and a time series'
  `CHUNK_SIZE` was read from the snapshot as a `usize` from 8 bytes. Both
  are 64-bit on every target now, so a 32-bit server loads a 64-bit one's
  snapshot. Nothing changes on 64-bit: the same shard for every key, the
  same snapshot bytes.

## [1.1.3]

A patch release of 1.1.0.

**Upgrading replicas and clusters: upgrade the replicas first, then their
master.** A 1.1.3 master that restarts with no data tells its replicas not
to copy its empty dataset. A 1.1.2 replica does not understand that: once
the master stops waiting, after 30 seconds, it syncs and drops its data, as
1.1.2 did. With the replicas on 1.1.3 first, nothing is lost.

### Changed

- **The Docker image has no OpenSSL.** Its base is now distroless's
  `base-nossl` with `libgcc_s` copied in, rather than `cc`, which ships
  `libssl3`. KiviDB never loaded it (TLS is rustls, built into the binary),
  but image scanners reported its CVEs all the same.

- **`maxclients` is enforced.** `CONFIG SET` took it and `CONFIG GET` gave
  it back, but nothing checked it, and a config file that set it did not
  start (`unknown directive 'maxclients'`). Plaintext and TLS clients now
  count against it, TLS ones from the start of their handshake; one more is
  closed, a plaintext one after `ERR max number of clients reached`, as in
  Redis. It is read from the config file, `INFO clients` gives the one in
  effect, and lowering it leaves the clients already connected. The default
  is 10000, as in Redis, within the open-file limit: at startup KiviDB
  raises the soft limit (`ulimit -n`) to `maxclients` plus what the server
  keeps for itself (32 files, or on io_uring 40 and 8 a worker) if the hard
  limit allows, and lowers `maxclients` to fit if it does not, with a
  warning. It does not start if not even one client fits. `CONFIG SET
  maxclients` refuses a value the limit cannot hold, as Redis does.

### Fixed

- **A TLS client that does not finish its handshake no longer holds up the
  others.** Handshakes ran one at a time in the TLS listener, so a client
  that connected to `tls-port` and sent nothing kept every TLS client after
  it waiting. Each handshake now runs in its connection's own task, and a
  client that has not finished it within 10 seconds is disconnected, on both
  I/O models. A failing accept on `tls-port` (out of file descriptors, most
  often) is retried after 50 ms, rather than at once in a loop.

- **A master drops a replica that has gone silent, after `repl-timeout`,
  as Redis does.** A replica whose host went away without closing the
  connection (a terminated VM, a lost network path, a paused container)
  stayed in `INFO replication` as `state=online`, its lag growing, and was
  counted in `connected_slaves` until the master restarted. Now a replica
  that is online and sends no `REPLCONF ACK` for `repl-timeout` seconds (60
  by default) is disconnected, with `Replication: disconnecting timedout
  replica <ip>:<port>` in the log, on both I/O models and over plaintext
  and TLS alike. A replica still loading the dataset sends no ACK and is
  not timed out. `min-replicas-to-write` and `WAIT` were not misled: they
  already went by each replica's last acknowledgement.

- **After an AOF replay, each HNSW graph held one vector.** At startup from
  an append-only file with no snapshot in it, the pass that rebuilds the
  indexes skipped every vector after the first: it asked, for each
  document, whether the graph had come with a snapshot, and after the first
  insert the graph had vectors. An unfiltered KNN query then found one
  document, and `FT.INFO` gave `hnsw_live_count` 1. The question is now
  asked once per field, before the pass. The bug was there since 1.0.

- **A write in one database no longer touches the indexes of another.**
  An index belongs to the database it was created in, but a hash written or
  deleted under the same key in any other database was applied to it: an
  `HSET` there put its vector in the index in place of the index's own
  document's, and added its words, and a `DEL` there took the index's
  document out, so a KNN query no longer found it. Writes, deletions, expiry
  and eviction now go to the indexes of their own database only.

- **A key deleted on being found expired leaves the search indexes.** A
  key read after its TTL ran out is deleted by that read, but it stayed in
  the indexes that covered it, and a KNN query went on returning it until
  something else deleted the key. Only a key the background expiry cycle
  removed left them.

- **`RENAME` and `RENAMENX` keep the search indexes up to date.** A
  document renamed stayed in the indexes under its old name, and a KNN
  query went on returning that name, while the new name was in no index.
  Now the old name leaves the indexes and the new one is indexed whole, in
  place of whatever the indexes held for it before, so that a document
  renamed over another is found with its own vector and words.

- **A write to a key whose time to live has passed starts a new key.** A
  key past its time stays in memory until a read finds it or the
  background expiry cycle comes to it, and a write that came first acted on
  it as it was: `INCR` counted on from the old value, `RPUSH` pushed onto
  the old list, and the key kept its old time to live, so the write was
  deleted with the key moments after it had been acknowledged. A write now
  finds such a key gone, as in Redis: it is expired first (counted in
  `expired_keys`, announced as `expired`), and the write makes a new key,
  with no time to live. `SORT ... STORE` from such a key deletes the
  destination and returns 0, as from a missing key; it left the
  destination as it was.

- **Keys expire on replicas and in the AOF as they do on the master.** The
  master logged and propagated nothing when a key expired, so a replica,
  and the AOF replayed at a restart, expired keys by their own clocks: a
  replica deleted keys while its master's writes to them were still on the
  way, and diverged from it, and a restart after a key's time replayed a
  write made while it lived onto a missing key, which then came back with
  no time to live, for good. Now the master writes `UNLINK` (`DEL` with
  `lazyfree-lazy-expire no`) to its AOF and replication stream for every
  key it expires, whether a read, a write or the expiry cycle found it.
  Nothing expires while the AOF or a snapshot is loaded or a master's
  stream applied, and a replica deletes no expired key itself: its clients
  see the key as gone until the master's `DEL` arrives, as in Redis.
- **`FT.DROPINDEX index DD` deletes the documents, as in Redis.** `DD`
  was ignored, and the documents of the index stayed: an application that
  reset its search data this way (mem0's `Memory.reset()`, RedisVL's
  `SearchIndex.delete()`) found its old documents still there. The keys the
  index covered are now deleted, for HASH and JSON indexes alike, each with
  a `del` keyspace event. Replicas and the AOF get `DEL`s of the documents
  deleted and then the drop without `DD`, in Redis's order and as 1.2 sends
  them, so a replica that got only part of it still has the index to run
  `DD` again; a `DD` already in an AOF
  written by an earlier 1.1, or sent by such a master, still keeps the
  documents, as that server did. In a cluster every master deletes its own.
  Anything else after the index name is now refused with `Unknown argument`.

- **Search: a missing index is reported in Redis 8's words.** Every
  command that names an index that does not exist (`FT.INFO`, `FT.SEARCH`,
  `FT.AGGREGATE`, `FT.PROFILE`, `FT.EXPLAIN`, `FT.EXPLAINCLI`,
  `FT.DROPINDEX`, `FT.ALTER`, `FT.ALIASADD`, `FT.ALIASUPDATE`,
  `FT.ALIASLIST`, `FT.TAGVALS`, `FT.SPELLCHECK`, `FT.SYNUPDATE`,
  `FT.SYNDUMP`, `FT.CURSOR`, `FT.HYBRID`) now replies
  `SEARCH_INDEX_NOT_FOUND Index not found: <name>`, as Redis 8.10 does.
  `FT.INFO`, `FT.SEARCH` and a few others replied `<name>: no such index`,
  the rest `ERR no such index`. Clients that create the index when the
  error says "not found" failed on a new database: mem0's Valkey store
  could not start. This is a compatibility fix, but the text changes: a
  client that looked for `no such index` must look for `Index not found`.
  In a cluster, a node still giving the old words is understood.

- **A cluster master back without its data no longer wipes its replica.**
  With no AOF, a shard master killed outright (no final snapshot) and back
  inside `cluster-node-timeout` kept its node id and slots from nodes.conf
  and served them empty, so nobody failed it over. Its replica refused the
  empty dataset only until clients had written a key to the master, and
  then dropped every key it held and loaded those: in a test on 1.1.2, all
  2,000 keys written before the kill and about 230 acknowledged after it.
  Now a master that starts with neither an AOF nor a snapshot from a clean
  shutdown, and has replicas, serves none of its slots (`CLUSTERDOWN`;
  `cluster_state:fail`, and `master_lost_dataset:1` in `INFO replication`
  on that node) and answers its replica's `PSYNC` with `+LOSTDATA`. A
  replica holding the data takes over (an election, as `CLUSTER FAILOVER
  FORCE`) and the old master follows it; a replica holding nothing says so,
  and once every replica has, the master serves what it has (a whole
  cluster restarted with no persistence: no failovers). The master serves
  anyway once every replica has failed, or when none that knows `+LOSTDATA`
  (1.1.2 and earlier) has asked within `max(30 s, 6 node timeouts)`. And a
  replica no longer drops its dataset for the master it followed until a
  moment ago (within `repl-timeout`) when that master is back under a
  replication id that does not continue its stream and holds fewer than
  `replica-full-sync-guard-ratio` percent (50 by default) of its keys,
  whatever the guard's mode; it takes over instead. With the AOF on, or
  after a clean stop (`SHUTDOWN`, SIGTERM: a marker, `dump.kdb.clean`, is
  left beside the final snapshot), restarts go on as before.

- **Checkpoints run one at a time, and a crash during one loses nothing.**
  Overlapping checkpoints (`BGREWRITEAOF`, `SAVE`, `BGSAVE`, the automatic
  AOF rewrite, the snapshot at shutdown) and a crash while a checkpoint
  turned the AOF over could lose acknowledged writes or bring back deleted
  keys. Each `BGREWRITEAOF` started a checkpoint of its own beside any
  already running: they shared a save number, the last to finish put its
  snapshot in place even when it was the oldest (keys deleted by a
  `FLUSHALL` in between came back, and what was written after it was
  lost), and each removed `appendonly.aof.prev` while another still needed
  it. A `BGREWRITEAOF` sent every few milliseconds had hundreds of them, and
  threads, at once, holding writes back for seconds. And a crash after
  `appendonly.aof` was moved aside and before the new log took its name
  left no log, so the next start replayed nothing that was written since
  the last snapshot. Now a checkpoint has the persistence files to itself
  from the choice of its save number until it has removed the old log;
  `BGREWRITEAOF` asked for while one runs is served by exactly one more
  after it, on the same thread; `SAVE` from a script while a checkpoint
  runs answers that one is in progress rather than wait for it; the new log
  is written before the old one is moved aside; and a start that finds
  `appendonly.aof.prev` without a log beside it replays it.

## [1.1.2]

A patch release of 1.1.0. It replaces 1.1.1, which was withdrawn.

### Added

- **`INFO keysizes`** (Redis 8.10): for each database, how many strings,
  lists, sets, sorted sets and hashes have a length in each power-of-two
  bin (`db0_distrib_lists_items:1=2,4=1`). Redis keeps these as keys change
  and gives them in the default `INFO`; here they are counted when asked
  for (`INFO keysizes`, `all`, `everything`), a pass over the keys, so they
  are not in the default `INFO`, which monitoring asks for every few
  seconds, and cost writes nothing.

- **Redis 8.10 additions:** the keyspace event classes `o` (a key's value
  overwritten), `c` (its type changed) and `a` (array commands, part of
  `A`); `XIDMPRECORD`; per-client `tot-net-in`, `tot-net-out`, `tot-cmds`,
  `read-events` and pipeline-length counters, and `omem-shared` /
  `omem-unshared`, in `CLIENT LIST` and `CLIENT INFO`; `expired_keys_active`
  in `INFO stats`; the `expire-cycle` latency event; `nacked-count` in
  `XINFO STREAM FULL`. `CONFIG SET stream-idmp-duration` and
  `stream-idmp-maxsize` now take effect at run time (they were accepted and
  ignored).

- **VECTOR fields take `TYPE FLOAT64`, `FLOAT16` and `BFLOAT16`.** Only
  FLOAT32 was accepted. Hash blobs and query vectors are read in the field's
  type, as in Redis, and `FT.INFO` reports it as `data_type`. An unknown
  type gets Redis 8.2's reply, ``Bad arguments for vector similarity FLAT
  index `TYPE`: Unknown argument``. The index still holds `f32`, so the
  smaller types save no memory. A snapshot records the type in a new section
  after all the others. An older release that loads such a snapshot reads the
  field as FLOAT32: it refuses the field's query vectors and does not index
  new or rebuilt documents.

- **The `.deb` and `.rpm` packages run KiviDB as a service** (#44). They
  installed the binary and nothing else: no config and no unit, so the
  server could not be run as a service, and started from `/` it would have
  written its snapshot and AOF there. They now bring a systemd unit,
  `kividb.service`, that runs the server as an unprivileged `kividb` user
  with its data in `/var/lib/kividb`, and a config, `/etc/kividb/kividb.conf`
  (owned by `kividb`, mode `0640`, so `CONFIG REWRITE` works), that listens
  on `127.0.0.1:6380` with the update check off. Removing the package stops
  and disables the service; the `kividb` user and `/var/lib/kividb` are kept.

### Changed

- **`EVAL` scripts and functions have a Lua VM each**, as in Redis. The
  shared VM that runs scripts one at a time is reported as `used_memory_lua`
  (and Redis's newer name, `used_memory_vm_eval`), which was always 0, and
  no longer counts in `used_memory_vm_functions`; `used_memory_vm_total` is
  the two together, and `used_memory_scripts_eval` what the cached scripts'
  text takes. The VMs each thread keeps for parallel scripts are not in
  these figures. `SCRIPT FLUSH` lets go of the scripts' VMs, the threads'
  as well, as Redis lets go of its own (with `ASYNC`, more than 64 scripts
  are freed in the background); `FUNCTION FLUSH` leaves them, and `SCRIPT
  FLUSH` leaves the functions'. A flushed VM is made again when next
  wanted, and shows 0 until then. The two still share one lock: a script
  and a function never run at the same time, and `SCRIPT RESET` renews both
  under it at once.

- **A script's error ends as Redis's does**, naming the script and the
  place: `... script: <sha1>, on @user_script:1.` (the function's name for
  `FCALL`). `redis.error_reply` gives a message without a code the code
  `ERR` (`redis.error_reply('X')` is `-ERR X`), as Redis does. A new
  `SUBSCRIBE`, `PSUBSCRIBE` or `SSUBSCRIBE` past `maxmemory` under
  `noeviction` is refused with `OOM`, as Redis 8.10 refuses it.

- `HEXPIRE`, `HPEXPIRE` and the `EX`/`PX` of `HGETEX` and `HSETEX` take a
  time of 0 as now, as Redis 8.10 does: the fields go at once (`HEXPIRE`
  replies 2 for each). Only a negative time is refused, `invalid expire
  time, must be >= 0`. A time of 0 used to be an error.
- `RESTORE` tells its two errors apart as Redis does: `DUMP payload version
  or checksum are wrong` for the trailer, and `Bad data format` for a
  payload sealed right that holds no value it can read. A zero checksum is
  taken as none, as Redis writes with checksums off.
- `overwritten` and `type_changed` are announced before the command's own
  event for the commands that replace a value whole (SET, the `*STORE`s,
  SORT … STORE, BITOP …), and after it for RENAME, COPY and RESTORE, in
  Redis's order.

These follow Redis 8.10, the release KiviDB reports itself as; a client
written against an earlier KiviDB may notice them.

- `MSETEX` replies `1`, or `0` when an `NX`/`XX` condition stops it, instead
  of `OK` and nil.
- `ARSCAN` and `ARGREP … WITHVALUES` reply with `[index, value]` pairs
  instead of a flat list.
- `XINFO STREAM FULL` calls a group's and a consumer's pending entries
  `pending` (it was `pel`).
- `INCREX` is propagated as one `SET` of the result (`KEEPTTL`, `PXAT`, or
  plain for `PERSIST`), or `DEL`/`UNLINK` when the new TTL has already
  passed, and its keyspace event is `incrby` / `incrbyfloat`. SET, SETEX
  and PSETEX with a TTL announce `set` then `expire` (SETEX and PSETEX used
  to announce `setex` / `psetex`); RESTORE announces `restore`.
- `XADD … IDMPAUTO` hashes the fields as Redis does, in any order, so an
  entry's idempotent ID is the one Redis gives it. IDs recorded by an
  earlier release do not match new ones for the rest of their retention.
- Arguments that used to be ignored or read loosely are refused with
  Redis's errors: unknown `XREADGROUP` options and malformed IDs, a second
  `IDMP`/`IDMPAUTO` on `XADD`, `XCFGSET` without a parameter or with a
  value that is not an integer, a `DELEX` condition on a value that is not
  a string, a `SET`/`DELEX` digest that is not 16 characters, a negative
  `LIMIT` offset on `ZRANGEBYSCORE`/`ZRANGEBYLEX` (now an empty reply), and
  the hash field-expiry commands' `FIELDS` block. Many error messages are
  now Redis 8.10's wording (`INCREX`, `LMOVEM`, `SDIFFCARD`, `ARGET`,
  `ARGREP`, `XCFGSET`, the slowlog settings).

### Fixed

- **Expired keys no longer pile up under a steady stream of writes with a
  TTL** (#87). The background expiry took them twenty at a time, each time
  searching the shard from its start, so it slowed as the keyspace grew:
  under a steady load of `SET ... EX 20` at about 90,000 a second on 8
  vCPUs, the server held 17.6 million keys where 1.8 million were live, and
  its memory grew without end (6.5 GB after three minutes, against Redis's
  271 MB). Reads never returned an expired key, but the memory was not
  given back. Now expired keys are found and deleted 1,024 at a time, each
  batch under one lock, by a quarter of the cores (at least one thread),
  each going through its own shards; a thread whose cycle runs out of time
  while more than a tenth of the keys it looked at were expired starts the
  next straight away instead of 100 ms later, as in Redis. Under the same
  load the keyspace stays at the live 1.8 million keys and memory is flat;
  on 8 vCPUs expiry keeps up with about 200,000 keys coming due a second
  under load, and deletes about a million a second when idle. Faster than
  that it still falls behind: a pipelined `SET ... EX` load of about 600,000
  a second outgrew it. This was in 1.1.0 too.

- **Packages: the service is enabled and started whenever the package
  brings the unit.** An upgrade from the 1.1.0 `.deb`/`.rpm`, which had no
  unit, installed it but left it disabled and stopped (the upgrade branch
  only restarts a running service). On Debian, an install after
  `apt remove` (without purge) did the same. The package now looks before
  unpacking: if its unit is not on disk yet it is enabled and started;
  otherwise an upgrade restarts it, and a unit the administrator disabled
  stays disabled.

- **`error()` given a table is reported by its `err`.**
  `error({err = 'ERR ...'})` and `error(redis.error_reply(...))` replied
  `ERR user_script:1: table: 0x... script:`; they reply with the message,
  line breaks in it made spaces, and `error({})` with `ERR unknown error`.
  `redis.acl_check_cmd` refuses a command with the wrong number of
  arguments (`Wrong number of args for redis.acl_check_cmd()`) instead of
  answering for it. Loading many functions no longer lets the Lua heap run
  a third over what they hold: the collector is stepped as they load, as in
  Redis. An `HSETEX` with a time already past announces `hset` and then
  `hdel`; it announced only `hdel`. **The clients a `CLIENT PAUSE` held go
  on before anything else once `CLIENT UNPAUSE` ends it**, as in Redis: a
  `CLIENT UNBLOCK` sent straight after found the `BLPOP` the pause had held
  not yet blocked, and answered 0. They also go on at once; they looked
  again only every millisecond.
  **`XTRIM` and `XADD` trimming with `ACKED` pass over an entry a group
  still needs** and go on to the next, as Redis does; they stopped at it.
  With `~`, under `DELREF` or `ACKED`, a node that cannot go whole is gone
  through entry by entry, as in Redis. **`XDELEX … ACKED` deletes an entry
  of a stream with no consumer groups**, as Redis 8.10 does: nothing refers
  to it. It answered 2, so that once the last group was destroyed nothing
  could be deleted with `ACKED`.
  `XACKDEL` on a group that does not exist answers -1 for each ID, as for
  a key that does not exist, as Redis 8.10 does; it was a `NOGROUP` error.
  `XNACK` takes its options before the `IDS` block as well as after it,
  names an option it does not know, and answers `NOGROUP` for a key that
  does not exist (it answered 0), as Redis 8.10 does. `XGROUP CREATE` and
  `SETID` cap `ENTRIESREAD` at the entries the stream has had added.
  `XREAD` refuses `CLAIM`, which is `XREADGROUP`'s; `CLAIM`'s time is read
  as Redis reads an integer (`+10` is not one) and a negative one is
  refused. An entry `XCLAIM … FORCE` creates starts as one delivery, as
  in Redis (it started at none).
  Entries `XNACK` releases are claimed in the order they were released,
  and one released again goes to the back, as in Redis's NACK zone (they
  were claimed by ID). `CLAIM -0` is not an integer, as Redis reads one.
- `MEMORY USAGE` of a string is what Redis 8 reports for one: its object's
  header, key and value, rounded up to the allocator's size class. It was
  a share of the key table's entries plus the value, which for small
  strings came out above the most Redis's suite allows (64 bytes for a
  1-byte key and value; it said 73).
- `LATENCY GRAPH` draws Redis's graph: a header with the high and the low
  (`<event> - high N ms, low N ms (all time high N ms)`), a rule, and an
  ASCII sparkline of four rows labelled with how long ago each sample was.
  It was a line of Unicode block characters. (The all-time high is the
  highest of the samples kept.)
- **A `BCAST` tracking client is told only of the keys its user may read**,
  by the user it is authenticated as now, as Redis 8.10 does. It was told
  of every key its prefixes matched, keys its user had no access to
  included.
- `CLIENT INFO`/`CLIENT LIST`'s `tot-cmds` counts a command once it has
  run, as Redis does: a `CLIENT INFO` does not count itself, and a blocked
  `BLPOP` counts once, when it is answered (it counted when it began, and
  again when it was answered). The commands a script runs (`redis.call`)
  count as its client's.
- **`COMMAND GETKEYS` and `GETKEYSANDFLAGS` know the commands Redis 8.10
  added** (`DELEX`, `DIGEST`, `INCREX`, `LMOVEM`, `SDIFFCARD`, the array
  commands and the stream ones): the key specs are now made from Redis
  8.10.2's command descriptions, not 8.0.0's, by `scripts/gen_keyspecs.py`.
  `DELEX key` is `RM delete`, and with a condition `RW delete`, as in
  Redis. `GETKEYSANDFLAGS delex k1` was `Invalid arguments specified`.
- **`ARINFO FULL` reports an array's slices as Redis keeps them**: dense or
  sparse, by Redis's rules (a slice turns dense past `array-sparse-kmax`
  elements, and sparse again when a deletion leaves `array-sparse-kmin` or
  fewer), with Redis's fields `avg-dense-size`, `avg-dense-fill` and
  `avg-sparse-size` in place of `avg-slice-size` and `avg-fill-rate`. It
  had called a slice dense when it was half full. `array-slice-size`,
  `array-sparse-kmax` and `array-sparse-kmin` can be set as in Redis.
  `ARLASTITEMS` after `ARSEEK 0` gives the array's tail, and an insert past
  the last index is `insert index overflow`, as in Redis.
- **`ARRING` follows Redis 8.10**: the ring is the array itself. A size
  that shrinks it, or grows it after it has wrapped, rebuilds it from the
  newest item back as far as the first hole, oldest first from index 0,
  so a grown ring uses its new room. `ARSEEK` only moves the cursor, and
  `ARLASTITEMS` walks back from it, wrapping, with a nil for a hole.
  `ARINFO` no longer reports `ring-size`, which Redis does not have, and
  `OBJECT ENCODING` of an array is `sliced-array`.

- **`CONFIG SET` of a setting under both its names is a duplicate**
  (`busy-reply-threshold` and `lua-time-limit`, and the other
  `slave`/`replica` and `ziplist`/`listpack` pairs), and
  **`backup-sealed-ttl` takes effect at run time** (it was accepted and not
  applied). The `overwritten`/`type_changed` bookkeeping added in #66 no
  longer costs every command: it was 16 instructions a command with the
  events off, the default (measured with callgrind); now it is one branch on
  a write.

- **Function libraries are kept in `dump.kdb`** (#70). The snapshot had no
  place for them, so whatever wrote one dropped every library loaded with
  `FUNCTION LOAD`: `SAVE` and a restart, a normal stop with the AOF on
  (which rebases the log onto the final snapshot), `BGREWRITEAOF`, and a
  replica's full sync, which left the replica without them until the next
  `FUNCTION LOAD`. After any of these, `FCALL` returned `ERR Function not
  found`. Redis keeps them in its RDB file. They are now a last section of
  the snapshot, loaded at startup, from `--preload-file` and in a full sync,
  and they are in `BACKUP`'s base. An older release reads such a snapshot
  without them.
- **Redis 8.10 compatibility** (#66 and the work after it). CI now runs
  Redis 8.10.2's test suite (#64): it went from 2079 passed, 76 failed and
  7 units that hung or stopped early, to 2400 passed and 70 failed with 4,
  most of the failures left in units that now run to the end. Among the
  fixes: `INCREX` options, errors and float overflow; `XREADGROUP` option
  checks; `HSETEX` and `HGETEX` options after the `FIELDS` block; `GETRANGE`
  with both ends negative; `LMOVEM`'s option order; the slowlog INFO times
  to two places and the slowlog settings' minimums; `COMMAND
  GETKEYSANDFLAGS` for `MSETEX` and for `SET` with a condition; `XINFO`
  counting only idempotent IDs still within their retention, and `XCFGSET`
  keeping them when a value is set again unchanged.

- **`FUNCTION RESTORE` accepts payloads produced by Redis 7.4 and 8.10**
  (#45). It previously refused them with `ERR DUMP payload version or checksum
  are wrong`; Redis function-library payloads now restore atomically while
  KiviDB's own format continues to work.
- **A HyperLogLog keeps its cached count where Redis keeps it** (#28). The
  count was never cached: every `PFCOUNT` counted all 16,384 registers again,
  and bytes 8-15 of the value did not say what Redis's say. Now `PFCOUNT`
  writes the count into bytes 8-15 (little-endian) and the next `PFCOUNT`
  reads it from there; a `PFADD` that changes a register, a `PFMERGE` and
  `PFDEBUG RESET` mark it stale with the top bit of byte 15, as Redis does.
  A HyperLogLog saved by an earlier release is counted again the first time,
  then cached. The registers themselves are still not Redis's (another hash,
  no sparse encoding), so HyperLogLogs do not move between Redis and KiviDB.
- **An `XREADGROUP` that changes nothing is not counted as a change** (#27).
  Reading a consumer's own pending entries again (an ID other than `>`),
  and a `>` read that found nothing new, added one to
  `rdb_changes_since_last_save`, which Redis does not: only new entries
  delivered and a consumer created count. The delivery count and time of a
  re-read entry are still sent to replicas and the AOF.
- **`RESTORE` applies `IDLETIME` and `FREQ`, and `key-access-tracking yes`
  keeps `OBJECT IDLETIME` and `FREQ` under every policy** (#21). `RESTORE
  ... IDLETIME n` and `FREQ n` were read and ignored; now the restored key
  has that idle time (under an LRU policy) or that frequency (under LFU), as
  in Redis, and invalid values get Redis's errors. The idle time may be
  longer than the server has been up. A key's use is still recorded only
  while an LRU or LFU policy is selected, so under the default `noeviction`
  `OBJECT IDLETIME` is 0: recording it on every command costs about 500
  instructions a command (11-13% of a GET or SET) and 53 bytes a key. The
  new setting `key-access-tracking` (default `no`; config file, command line
  and `CONFIG SET`) records it whatever the policy, at that cost. `TTL`,
  `PTTL`, `TYPE`, `EXISTS` and `OBJECT` do not count as a use either way.

- **`CONFIG SET port` moves the listener, and `CONFIG SET` with several
  settings is refused whole for a bad value** (#24). `CONFIG SET port`
  replied `OK` and changed nothing: the server kept listening where it was.
  Now it binds the new port before it replies (every io_uring worker gets a
  socket of its own), then stops taking connections on the old one;
  connections already open stay open. A port that is taken is refused with
  Redis's `Unable to listen on this port`, and with it the whole `CONFIG
  SET`: the settings before it are put back. `CONFIG GET port` and `INFO`'s
  `tcp_port` report the port in use. Port 0 (no TCP at all, in Redis) is
  refused. `maxmemory-clients` and `client-query-buffer-limit` took any
  value; now they take what Redis takes (a size, or a percentage up to 100,
  and a size of at least 1 MB), so `CONFIG SET maxmemory 10000001
  maxmemory-clients 200%` fails and leaves `maxmemory` alone.

- **`UNLINK`, `FLUSHALL ASYNC`, `FLUSHDB ASYNC` and `FUNCTION FLUSH ASYNC`
  free in the background, and `INFO` counts it** (#19). Everything was freed
  in place, under the shard lock, and `INFO` reported nothing:
  `lazyfree_pending_objects` was always `0`, and `lazyfreed_objects` and
  `used_memory_vm_functions` were missing. Now a value `UNLINK` removes that
  takes more than 64 units of work to free (Redis's measure: a collection's
  elements, a stream's nodes and pending entries) is freed on a background
  thread, as are the keys of an `ASYNC` flush and the libraries and Lua VM of
  `FUNCTION FLUSH ASYNC`. `lazyfreed_objects` counts what was freed,
  `lazyfree_pending_objects` what is still waiting, and `CONFIG RESETSTAT`
  resets the first. As in Redis, a plain `FLUSHALL` or `FLUSHDB` counts its
  keys too, except in a transaction or a script. `DEL` still frees in place.
  `used_memory_vm_functions` is the size of the Lua VM the functions are
  loaded into; EVAL scripts that run alone share that VM. `MEMORY STATS`
  reports the same counts.

- **A message a subscribed connection publishes to itself comes after the
  reply** to the command that published it, as in Redis (#23). With RESP3, a
  `PUBLISH` to one of the connection's own channels, inside a Lua script or a
  `MULTI`/`EXEC` as on its own, could have its `message` push written before
  the reply, which confuses clients that match replies to requests in order.
  Such a push now waits until the reply is written. And `SUBSCRIBE`,
  `UNSUBSCRIBE` and their pattern and shard forms sent inside `MULTI` are
  queued like any other command, with their replies as elements of `EXEC`'s
  reply, as in Redis; they used to run at once, outside the transaction.

- **Data from Redis loads: `RESTORE` of a Redis payload, `MIGRATE` from a
  Redis server, a Redis `dump.rdb`, and a full sync from a Redis primary**
  (#39). `RESTORE` refused every payload Redis produces, whatever the type,
  with `ERR DUMP payload version or checksum are wrong`: KiviDB's CRC64 is
  not Redis's (its polynomial is written the wrong way round for the
  reflected loop), so no Redis checksum ever matched. And the RDB reader,
  which loads a `dump.rdb` at startup and a Redis primary's full sync, read
  most compact encodings under the wrong RDB type numbers, read a list
  node's container after its bytes instead of before, and misread listpack
  short strings (`"a"` came back as `353`), and read a 64-bit length as a
  32-bit one, so a file from Redis 6 or later holding lists, small hashes,
  small sets, small sorted sets or any stream did not load, or loaded wrong;
  it did not read streams, hashes with per-field TTLs or RedisJSON values at
  all. Now strings, lists, sets, sorted sets and hashes load from Redis 6.2
  to 8.10 in every encoding those versions write, and so do streams (every
  RDB stream type from Redis 6.2 to 8.10, with consumer groups, pending
  entries, entries released by `XNACK` and idempotent production), hashes
  whose fields have TTLs (Redis 7.4+; fields already past their time are
  dropped) and RedisJSON documents (from their CBOR form in Redis 8, and as
  JSON text before). All of it is checked against payloads and `dump.rdb`
  files captured from real servers; `MIGRATE` from Redis 8.10 moves them,
  TTLs included. KiviDB's own `DUMP` payloads keep their checksum, so
  payloads from earlier releases still restore. Values of other modules
  (time series, Bloom filters, vector sets) and Redis 8.10's newest types
  (arrays, template hashes, GCRA) are not read yet, and are refused.
- **A Redis `dump.rdb` saved under an LRU or LFU policy, or by a cluster
  node, loads** (#71). Under an LRU policy Redis writes each key's idle time
  (`IDLE`) in front of it, and under an LFU policy its access frequency
  (`FREQ`), after the key's expiry when it has one. A cluster node writes the
  slot of the keys that follow (`SLOT_INFO`). The RDB reader took these for
  a key's type, so such a file stopped KiviDB from starting with
  `unsupported RDB type 248` (or `249`, `244`, or `failed to fill whole
  buffer`), and a replica of such a Redis primary never synced.
  `allkeys-lru` is a common setting for a cache. They are now read past, at
  startup, from `--preload-file` and in a full sync. The idle time and
  frequency are not kept yet.
- **A Redis `dump.rdb` that holds the search module's index definitions or
  dictionaries loads, as does Redis Stack 7.4's** (#71). The search module
  saves its index definitions and dictionaries as data of its own
  (`MODULE_AUX`): Redis 8 once an index or a dictionary exists, and Redis
  Stack 7.4 always, even with neither. The reader took it for a key, so
  such a file stopped KiviDB from starting (`unexpected end of file`), or
  crashed it before #69. It is now read past, with a warning to run
  `FT.CREATE` and `FT.DICTADD` again when it held any. Another module's
  data, hash templates and module key metadata are refused by name, where
  they were read as a key.
- **A Redis `dump.rdb`'s function libraries are loaded** (#71), at startup,
  from `--preload-file` and in a full sync from a Redis primary. Redis keeps
  each library's code in the file (`FUNCTION2`), and the reader took it for
  a key's type, so such a file did not load. The libraries are now loaded
  as `FUNCTION RESTORE` loads a payload from Redis's `FUNCTION DUMP`, and
  kept in `dump.kdb` from then on (#70).
- **Nothing expires while writes are paused**, as in Redis (#22). During
  `CLIENT PAUSE` (`WRITE` or `ALL`), a slot handoff or a manual failover, a
  key whose time has passed stays where it is: a read takes it as gone, but
  it is deleted, counted in `expired_keys` and announced (`expired`) only
  once the pause is over. The background sweeps wait too, so hash fields'
  `hexpired` events and `expired_subkeys` also come after the pause. Before,
  reads and the sweeps deleted keys during the pause. Expiries are not replicated (every node expires keys on its own
  clock), so replication and failover were not affected. `RANDOMKEY` during a
  pause answers with an expired key, as Redis does, instead of nil.
- **`expired_keys` in `INFO` is exact.** It was counted per thread in batches
  of up to 128, so after a few expiries it could still read 0.

- **A backslash in a TEXT field escapes the next character, as in Redis.**
  `users\.u_1` is the one word `users.u_1`, in a document and in a query, so
  `@f:users\.u_1` no longer also matches `users\.u_1\.sub`, and
  `@f:users\.u_1*` is a prefix query instead of a syntax error. LangGraph's
  `RedisStore` depends on this to keep namespaces apart: before, `get` and
  `delete` on a namespace could reach an item in a namespace under it. TEXT
  indexes are rebuilt from the data when the server starts, so no reindex is
  needed after upgrading. Fuzzy terms (`%…%`) and `FT.SPELLCHECK` read words
  the same way, and a `$param` value is one word, not split at punctuation,
  as in Redis.
- **`MODULE LIST` names the built-in module families.** It lists `search`,
  `ReJSON`, `timeseries` and `vectorset` with the versions Redis 8.10
  reports and an empty path, as Redis lists its own built-in `vectorset`.
  `HELLO` reports the same list under `modules`, and
  `COMMAND LIST FILTERBY MODULE search` (or `ReJSON`, `timeseries`,
  `vectorset`) lists that family's commands.
  It was empty, and clients that check it before using FT.* refused to
  connect: redisvl 0.4, which LlamaIndex's Redis vector store requires,
  raised `RedisModuleVersionError` on `RedisVectorStore(redis_url=...)`.

- **`CLIENT LIST` and `CLIENT INFO` report `qbuf`, `qbuf-free` and `idle`
  truthfully** (#32, #60). `idle=` was always 0 and the query-buffer fields
  were placeholders. `idle=` is now the seconds since the connection last
  ran a command, on a monotonic clock, and listing clients does not reset
  it. A client's query buffer grows for a large argument and is shrunk back
  once it is no longer needed, as in Redis: under the Tokio server on
  Redis's two-second idle timer, under io_uring at the client's next read
  (an idle client's buffer is not shrunk until it sends something). The
  io_uring server now reads straight into the buffer it parses, saving a
  copy of every read.
- **A hash field whose time had passed came back from a snapshot as a field
  that never expires** (#48): the loader dropped its time and kept the
  field. It is now dropped when the snapshot loads, and a hash left with no
  fields is not loaded at all.

### Security

- **A `RESTORE` could crash the server.** A payload whose string claimed a
  length near 2^64 made the RDB reader allocate that much at once, and the
  process aborted. The payload's checksum did not stop it: anyone can compute
  one for their own payload. A crafted RDB from a primary in a full sync
  could do the same. Strings are now read as the bytes arrive, an LZF
  string's claimed size is bounded by what LZF can produce, and such a
  payload is refused with `ERR Bad data format`. Affects 1.1.0 and earlier.

- **The Docker image is distroless.** Its runtime base is
  `gcr.io/distroless/cc-debian12` (glibc, libgcc, CA certificates, time
  zones) instead of `debian:bookworm-slim`. Scanners reported 4 critical and
  62 high CVEs on the 1.1.0 image, all in Debian packages kividb does not use
  (perl, util-linux, zlib's minizip); the new image has none critical and
  one high, with no fix released. The server still runs as UID and GID 1000
  in `/home/kividb`, so existing volumes keep working. **The image no longer
  has a shell or `redis-cli`**: connect from another container
  (`docker run --rm -it --network container:<name> redis redis-cli -p 6380`)
  or with `kubectl debug`.
- rustls 0.23.45 (GHSA-2mjx-qc3c-rqvc: TLS 1.3 handshake messages accepted
  across encryption levels) and rand 0.8.6 (GHSA-cq8v-f236-94qc).
- Every release image is scanned with Trivy before it is published: a
  critical or high CVE that has a fix stops the release. The published images
  and `Cargo.lock` are scanned again every week, and the results go to the
  repository's code scanning alerts. Dependabot proposes new base images.
- **`CONFIG REWRITE` keeps the config file's mode** (#51). It wrote a new
  file with the default mode, so a config kept at `0600` or `0640` because
  it holds `requirepass` or ACL passwords became readable by every user. The
  rewritten file now has the old one's mode, and its owner when the server
  runs as root; a config written for the first time is `0600`. A file or
  symlink already at the temporary path is replaced, not written through.
  Redis resets the mode to `0644` less the umask on every rewrite, so this
  differs from it on purpose.

## [1.1.1] - 2026-10-23 [YANKED]

Withdrawn: under a high rate of writes with a TTL, background expiry fell
behind and memory grew without bound (#87). Its changes are all in 1.1.2,
with the fix; use 1.1.2.

## [1.1.0]

- **KiviDB is open source, under the GNU Affero General Public License,
  version 3 (AGPL-3.0-only).** The KiviDB End User License Agreement no
  longer applies to this or later releases, and the startup banner names the
  AGPLv3. Using KiviDB, unmodified, as the database of an application does
  not put the application under the AGPL. KiviDB is also available under a
  commercial license (see the README). The
  entitlement check that builds for cloud marketplaces made at startup is
  removed, with the marketplace machine images.

1.1.0 supersedes 1.0.6, which was published only as release candidates
(1.0.6-rc1 to 1.0.6-rc4) and never as a final release. Everything in those
candidates is in 1.1.0 and is listed below. The release notes, written for
people upgrading, are in
[`docs/releases/v1.1.0.md`](docs/releases/v1.1.0.md).

### Security

- **Lua scripts stay in the sandbox.** `package`, `require`, `loadfile`,
  `dofile`, `debug` and `string.dump` are gone, and `load` takes text only, not
  bytecode. Before this, a script could load native code and run commands on
  the host.
- **A command a script runs is checked against the user's ACL.** Before, a
  user allowed `EVAL` could run any command on any key through
  `redis.call`.
- **Protected mode** (`protected-mode yes`, the default, as in Redis): with no
  `bind` address given and no password on `default`, only clients on the same
  machine may connect; others get `-DENIED` and are disconnected. It used to
  be ignored. The Docker image turns it off (`CMD ["--protected-mode", "no"]`)
  unless you pass arguments of your own. **Upgrading:** a server reached over
  the network with a passwordless `default` needs a password, a `bind`
  address, or `protected-mode no`. Replicas and cluster nodes connect as
  clients too.
- **What a client sends cannot crash or stall the server.** Found by
  reading the code and by a test that sends each of these (`tests/hostile_input.rs`):
  - Counts that do not fit (`HSETEX … FIELDS`, `XACKDEL … IDS`, `MSETEX`,
    `TS.NRANGE`, `FT.SEARCH … PARAMS`, `FCALL` keys, `VADD … VALUES`) were
    added up past the largest number and then used: a crash, or in
    `FT.AGGREGATE`'s `LOAD`/`SORTBY` a loop without end.
  - `RESTORE` and `FUNCTION RESTORE` made room for as many elements as the
    payload said, and its checksum is no guard against a payload made to lie:
    one could make the server ask for terabytes and stop, or loop four
    thousand million times.
  - `BITFIELD` took any bit offset (SETBIT stops at 2^32), and grew the string
    to it. `DEBUG SLEEP` with a negative or infinite time crashed.
  - Without a limit on nesting, `cmsgpack.unpack`, an `FT.SEARCH` query, an
    `APPLY` expression or a JSONPath filter could run the thread out of stack,
    which takes the server down. Each now has one.
  - A client that has not authenticated is held to Redis's limits (a request
    of 10 arguments, each of 16 KB), and a request may come to 1 GB
    (`client-query-buffer-limit`). A request arriving in many reads was
    read again from its beginning after each one.
  - A replica's acknowledgements, and another cluster node's replies, are
    read with limits.
  - A panic in a command a script calls left the connection with a command
    pointing at freed memory; and a panic in a search coordinated across the
    cluster left the thread answering every later search as a shard.
- **A script that turns slow no longer stops a server on Tokio** (the I/O
  model on macOS and Windows, and on Linux where io_uring is blocked, as
  under Docker's default seccomp profile). A script that had run quickly
  before runs on the worker that read it; if it then ran long, and that
  worker had been the one listening on the sockets, no connection was
  answered or accepted until it ended — `SCRIPT KILL` and `FUNCTION KILL`
  could not reach it. Another worker now takes over while it runs. Found by
  Redis's own `scripting` and `functions` tests, which hung on Tokio.
- `BACKUP CLEANUP` removes only the backup's own files from `backupdirname`,
  not everything in it.

### Added

- **Logging.** Every line has a UTC timestamp, the pid and a level.
  `loglevel` takes Redis's levels (`debug`, `verbose`, `notice`, `warning`,
  `nothing`) and now actually filters; it used to be ignored. `logfile` (used
  to be ignored) and `log-format json` are new. New lines: `Ready to accept
  connections`, startup details, `CONFIG SET` changes, memory full, slow
  scripts, and, at `verbose`, client connections, failed authentication and
  protocol errors. Warnings and errors say what to do; repeating ones are
  throttled. `docs/LOGGING.md` and `docs/ERRORS.md` document the log and every
  error.
- **Startup update check.** At startup the server asks GitHub
  (`https://github.com/kividbio/kividb/releases/latest`) whether a newer
  release is out and, if one is, says so above the banner (waiting at most
  1.5 seconds). Nothing is sent but the request; only a version-shaped tag
  is read from the reply.
  Turn it off with `update-check no`, `--update-check no` or
  `KIVIDB_NO_UPDATE_CHECK=1`. See `docs/UPDATE_CHECK.md`.
- **Cluster: `min-replicas-to-write` and `min-replicas-max-lag`**, as in
  Redis (`min-slaves-*` too). A master with fewer replicas than that, online
  and heard from within the lag, refuses every write with `NOREPLICAS`, and
  `EXEC` refuses a transaction that writes. It used to apply only to writes
  made by scripts: a master cut off from its replicas went on acknowledging
  writes for the node timeout, and they were lost when it was failed over.
  `INFO replication` shows `min_slaves_good_slaves` while it is on.
- **Cluster: `INFO cluster`** (`cluster_enabled`), also in `INFO`, as in
  Redis; `redis-cli --cluster` refuses a node without it. A node's own line
  of `CLUSTER NODES` shows the slots it is migrating or importing
  (`[slot->-id]`, `[slot-<-id]`), which `redis-cli --cluster check` and
  `fix` read.
- **Cluster: `cluster-announce-hostname` and
  `cluster-preferred-endpoint-type`** (`ip`, `hostname`, `unknown-endpoint`),
  as in Redis 7. Every node learns every node's hostname; `CLUSTER NODES`,
  `SLOTS` and `SHARDS` show it, and with `hostname` preferred, `MOVED`, `ASK`
  and the endpoints in `CLUSTER SLOTS` and `SHARDS` give it instead of the
  address. Both can be changed with `CONFIG SET`.
- **Cluster: `cluster-bus-secret`.** With the same secret on every node, a
  node must prove it knows it (an HMAC-SHA256 answer to a random challenge;
  the secret is not sent) before anything it sends on the cluster bus is
  read. Anything that could reach the bus port could join the cluster
  before. `cluster-bus-port-protected-mode yes` now starts a node that has a
  secret and refuses one that has not.
- **Cluster: search index definitions reach every master.** `FT.CREATE`,
  `FT.ALTER`, `FT.DROPINDEX`, the `FT.ALIAS*` and `FT.DICT*` commands and
  `FT.SYNUPDATE`, once they succeed on a master, are run on every other
  master (as the `masteruser` / `masterauth` user), so each indexes the keys
  it holds. Running one again fills in a node that missed it; a master that
  did not take it is named in the error. A master added to the cluster
  later is given the definitions: by the master it imports slots from,
  before their keys, or by the first search that reaches it.
- **Cluster: searches answer from every master.** `FT.SEARCH`,
  `FT.AGGREGATE`, `FT.INFO` (`num_docs`) and `FT.TAGVALS` sent to any node
  are answered from the whole cluster: the node sends the query to every
  other master and merges what comes back. `FT.SEARCH` pages, sorts
  (`SORTBY`, relevance, or distance for KNN and vector ranges) and counts
  over all of them, and KNN gives the cluster's k nearest; `FT.AGGREGATE`
  runs its steps over every master's matching documents, so `GROUPBY` and
  every reducer are exact, and `WITHCURSOR` works. A node answers only for
  the slots it serves. If a master cannot answer, the search fails rather
  than answer from part of the data. Relevance scores are each master's own,
  as with RediSearch's coordinator.
- **Cluster: TLS between nodes, `tls-cluster` and `tls-replication`**, as in
  Redis. With `tls-cluster yes` the cluster bus is TLS and a node announces
  its TLS port, so that replication, slot migration, `MIGRATE` and index
  definitions between nodes are TLS too; `tls-replication yes` does the
  same for a replica of a standalone master. Nodes present `tls-cert-file`
  (or `tls-client-cert-file`) and check each other's against
  `tls-ca-cert-file`; as in Redis the chain is verified, not the name. A
  node without TLS cannot join. Builds with TLS (`-tls`, `-full`).
  Certificates must be X.509 version 3, as any certificate authority issues
  them; a version 1 certificate (`openssl x509 -req` with no extensions) is
  refused at startup.
- **A killed master continues a replica that holds the same data.** A
  master started from its AOF after `kill -9` or a crash fingerprints its
  dataset as it starts; a replica whose dataset has the same fingerprint is
  continued from there instead of being sent everything. A replica that
  holds anything different is sent everything, as before.
- **A master stopped cleanly carries on its replication stream.** With the
  AOF on, `SHUTDOWN` (and `SAVE`) records where the master's stream stood;
  started again on that data, it keeps its replication id and offset, and a
  replica stopped cleanly with it continues instead of receiving the whole
  dataset again. A planned restart of a whole cluster no longer full-syncs
  every replica.

### Changed

- **Vector ingest is about six times faster.** Each HNSW node has its own
  lock, so inserts no longer take the whole graph's: 1.18 million vectors
  (glove-25-angular, `M 16`, `EF_CONSTRUCTION 256`, 100 clients) took 197 s
  and take 31 s on a 64-core server (Redis 8.10: 38 s). A search no longer
  holds back the inserts beside it either.
- **Images are on Docker Hub as `kividb/kividb`**, as well as on GHCR as
  `ghcr.io/kividbio/kividb`, with the same tags. They are no longer
  published to Quay, and the release binaries are downloaded from GitHub
  Releases rather than `releases.kividb.io`.
- **Memory per key is lower.** A key of up to 24 bytes is kept inside its
  table entry, and a string value is one pointer with eight bytes in front
  of it: ten million keys of 16 bytes with 100-byte values take 177 bytes a
  key where they took 217, and a key with a time to live 57 fewer still.
- **Connections are spread evenly over the io_uring workers.** A worker
  that accepts a connection it has too many for passes it to the worker
  with the fewest. With few connections on many cores some workers used to
  sit idle while others were the limit.
- **The arm64 Linux binary, packages and image need an ARMv8.1 CPU**
  (Graviton2 and later, Ampere, and every other arm64 server): atomic
  operations are compiled as single instructions. A Raspberry Pi 4 and a
  first-generation Graviton can no longer run them.

- **Scripts on different hash tags run at the same time** (builds with Lua:
  `lua`, `full`). A script whose `KEYS` all carry one hash tag
  (`{orders}:waiting`) runs beside scripts on other tags, on other cores,
  where every script used to run alone. Such a script may no longer touch a
  key outside its tag: a `redis.call` on one fails with `ERR Script
  attempted to access the key ..., which is outside the hash tag ... of its
  KEYS (lua-parallel-scripts)`. Scripts with no keys, untagged keys or keys
  of two tags run alone as before, and to everybody else a script is still
  one step. `lua-parallel-scripts no` restores the old behaviour for every
  script. See `docs/SCRIPTS.md`.

- **`CONFIG REWRITE` writes the settings in effect**, `CONFIG SET` changes
  included. It wrote the configuration the server had started with.

- Log lines tagged `[AOF]`, `[REPL]` and `[CLUSTER]` are now levelled lines
  that begin `AOF:`, `Replication:` and `Cluster:`.
- `CONFIG GET loglevel` answers with Redis's level names (`notice` rather
  than `info`).
- The default and `-lua` builds now include a TLS client (rustls, with
  compiled-in root certificates), for the update check.
- **Scripts are several times faster.** A script is compiled once and kept
  (it was compiled on every call); a script that has shown itself quick runs
  without being handed to another thread; and quick scripts from several
  clients are run back to back by one thread rather than by several taking
  turns at a lock. `EVAL` of a short script with 50 clients: about 10,500 a
  second before, 36,000 to 42,000 after (Redis 8 on the same machine:
  141,000).

### Fixed

- **`REPLICAOF NO ONE` during a full sync lost the promoted node's data.**
  A replica promoted while a full-sync payload was still arriving read the
  rest of it, dropped its own dataset and loaded the old master's, and only
  then stopped replicating. The sync now stops at once and the node keeps
  its dataset; a promotion that arrives while the dataset is being replaced
  waits for that to finish, as on Redis. Found in a failover test of
  1.1.0-rc1.
- **A transaction or a script could wait for ever.** A thread that ran its
  first command while a transaction or script was starting did not queue
  behind it. A few such threads running command after command could keep it
  waiting indefinitely, and every transaction and script after it queued
  behind it. It now makes those threads wait too once it has waited 2 ms.
- **A manual failover could fail with every vote given.** A master saves
  its vote before it answers, and on a busy disk that took longer than the
  two seconds the replica waited: "timed out with 0 of 2 votes", about one
  time in ten in testing. The replica waits the node timeout.
- **A restored key was in no search index.** `RESTORE` (and so `MIGRATE`
  and slot migration) put a hash or JSON document under a key without
  indexing it: a key moved to another node of a cluster could not be found
  there, and a key a user restored was invisible to `FT.SEARCH`.
- **An AOF rewrite stopped every read and write for as long as it took.**
  An automatic rewrite, `BGREWRITEAOF`, and `SAVE`/`BGSAVE` with the AOF on
  held every shard while the whole dataset was copied, written to
  `dump.kdb` and the log swapped. Writes are now held only while the
  dataset is captured and a mark placed in the log's queue; the log is
  turned over and the snapshot written after, and the capture is spread
  over several threads without an allocation per key. With about 9
  million keys, writes are held for under 100 ms (1.5 seconds before the
  last change; 15 to 46 seconds on a cluster under load before any). A rewrite stopped part way is finished on the next start from both
  logs.
- **Slot migration held writes longer than it said.** Capturing the slots
  serialised every value but strings while writes waited (a list of a
  million and a half elements in full), and `write_pause_ms` counted only
  the final handover. Values are now copied at the capture and serialised
  after, and `write_pause_ms` counts both pauses (`capture_pause_ms` the
  first), on failure too. While writes are paused for the handover, the
  only thing waited for is the destination recording that it owns the
  slots (`nodes.conf`, written past the page cache): milliseconds
  normally, and on a disk whose journal is stalled, what that write takes,
  as in Redis. The log says where each pause went.
- **A node of a busy cluster could be failed over because its disk was
  slow.** The cluster bus wrote and synced `nodes.conf` itself whenever a
  heartbeat changed anything, and answered nobody until the disk had: with
  the disk busy with logs and snapshots, peers took the silence for a
  failure. It is written by a thread of its own now.
- **`redis-cli --cluster reshard` onto a new node left the cluster
  disagreeing**, and `rebalance` and `del-node` then refused to run. A node
  took new epochs by counting up from its own, so the slots it took over
  from a master on the same epoch stayed with that master in everyone
  else's view. New epochs start above every epoch the node has seen, and
  two masters on one epoch are separated, as in Redis.
- **A slot migration the destination retried stayed `in_progress` on the
  source for ever**, and `redis-cli --cluster reshard` waited on it until
  its one-hour timeout.
- **`auto-aof-rewrite-percentage` and `auto-aof-rewrite-min-size` took
  effect only at startup**; `CONFIG SET` answered OK and changed nothing.
- A hostname learnt from a peer was saved to `nodes.conf` only with some
  later change, and could be forgotten over a restart.
- **A cluster restarted as a whole failed nodes that were only starting.**
  A node judged its peers by times saved in `nodes.conf` before it stopped,
  found them all silent for longer than the node timeout, and suspected
  every one; started together, the nodes agreed, and a master's replica took
  over, dropped its data and resynced in full. Every peer now counts as
  heard from when the bus starts, as in Redis.

- **`SPOP` and `SRANDMEMBER` no longer walk the whole set.** Each call
  copied every member to pick one: on a set of a hundred thousand members
  `SPOP` answered a few thousand times a second. A random member is now
  found directly.
- **`ZRANGE` by index no longer copies the whole sorted set**, and
  `ZRANGEBYSCORE` / `ZREVRANGEBYSCORE` begin at the first score asked for
  instead of looking at every member.

- **A time to live was told a millisecond short and could end a millisecond
  early.** `PTTL` straight after `SET k v PX 250` said 249, and the key was
  gone up to a millisecond before its time. Expiry is set, told and ended
  by one clock in whole milliseconds, as in Redis. BullMQ's rate limiter,
  which waits for as long as it is told, came back early each time.
  `HTTL`/`HPTTL` straight after `HEXPIRE 10` said 9 for the same reason;
  what is left of a field's time is rounded up.
- **`MSET`, `MSETNX` and `MGET` are each one step.** They took their keys
  one at a time: a reader could see half an `MSET`, `MGET` read as many
  moments as it had keys, and two clients could both be told that their
  `MSETNX` had set a key. `MSET` and `MSETNX` also skipped a key that was
  not UTF-8 and wrote the rest; they refuse the command.
- `APPEND` could grow a string past 512 MB. It answers as Redis does.

- `CONFIG SET loglevel verbose` and `notice` were refused, though the error
  listed them as valid.
- A port in use on the io_uring path crashed the server with a panic.
- **`--tls-ca-cert-file` now verifies client certificates.** It was parsed
  and then ignored: the TLS listener never asked for a client certificate,
  so any client that trusted the server could connect. With a CA file set,
  clients must now present a certificate that CA signed, as on Redis.
  New `tls-auth-clients` (`yes` | `optional` | `no`, default `yes`, as on
  Redis) picks whether one is required, checked only when presented, or not
  asked for. **Upgrading:** a server with `tls-ca-cert-file` set whose
  clients send no certificate will refuse them; give the clients
  certificates, or set `tls-auth-clients no` (or `optional`) to keep the old
  behaviour. Without a CA file nothing changes.
- **Lua: every status reply is an `{ok = …}` table.** `redis.call` turned
  only `+OK` into `{ok = "OK"}`; other status replies (`TYPE`'s `+hash`,
  `PING`'s `+PONG`, …) came back as plain strings, so scripts reading
  `.ok` (BullMQ's among them) got `nil`.
- A failed background save was logged as a Rust debug dump.
- **A slot migration or a manual failover could lose an acknowledged
  write.** Both pause writes, wait out the ones in flight and hand over. A
  write that had passed the pause check, but not yet started, could run
  after the handover: applied on the old owner, acknowledged, and never sent
  to the new one. Such a write now waits for the handover and is answered by
  whoever owns the key then (`-MOVED`, or `READONLY`). The cluster test for
  it lost one `INCR` in about 1 run in 25, on 1.0.5 too; 0 in 100 now.
- **A second server started on a port in use took a share of the first
  one's clients** (Linux, the io_uring path: its workers share the port with
  `SO_REUSEPORT`). It refuses to start, with the same `[FATAL]` line as
  elsewhere.
- **A server killed mid-script could come back with half of the script.**
  Each write a script made was a record of its own in the AOF, and a kill
  could fall between two of them. A script's records are now written
  together. (2 of 40 kills left a script half applied before; 0 of 40 now.)
- **A hash gives its fields in the order they were set** (`HGETALL`,
  `HKEYS`, `HVALS`, `HSCAN`), as a Redis hash small enough for a listpack
  does. They came in hash-table order.
- **`SSCAN`, `HSCAN` and `ZSCAN` of a small collection return all of it at
  once**, with cursor 0, whatever `COUNT` says — as Redis does for a set,
  hash or sorted set small enough for its compact encodings (`OBJECT
  ENCODING` says `listpack` or `intset`: up to 128 members of up to 64
  bytes, 512 for a hash or a set of integers). They used to page it by
  `COUNT`. BullMQ's dependency pagination expects one page.
- **`XADD`/`XTRIM … MAXLEN ~` trimmed too little with large entries.** A
  node of a stream ends at `stream-node-max-bytes` (4096) as well as at
  `stream-node-max-entries`, as in Redis, so `~` trims about as close to the
  target as Redis does. With 200-byte entries, `MAXLEN ~ 20` kept 100
  entries; it now keeps 22 (Redis: 26). `stream-node-max-bytes` is a real setting
  now (it was accepted and ignored).

### Known limitations

- **A hard kill can lose the last acknowledged writes, with the AOF on.** A
  write is answered when its record is queued for the append-only file, not
  when it has been written to it. If the process is killed outright
  (`kill -9`, the OOM killer) the writes of the last fraction of a
  millisecond may not be in the file; in testing that was up to four
  writes, and one job in one of six kill-and-restart runs of a Sidekiq
  soak. A normal shutdown loses nothing, and a power failure can lose up to
  a second either way, as with `appendfsync everysec` in Redis. Redis
  itself loses nothing to a process kill. Closing this means every write
  waits for the file; it is left for a release after 1.1.0.
- **Many clients writing to one key are slower while anything follows the
  write stream** (a replica; the replication backlog, kept for an hour after
  a restart or after the last replica left; a backup in progress). Writes to
  a key are then put on the stream in the order they were made, one at a
  time, and each hands its record to the replication thread. Measured with
  50 clients, pipelining, one key, 8 CPUs: about 210,000 writes a second
  against 1.1 million with nothing following the stream. Writes spread over
  many keys are not affected. A fix that keeps the order without the
  hand-off is planned for a later release.
- **Cluster: `FT.SPELLCHECK`, `FT.PROFILE`, `FT.HYBRID` and `FT.SYNDUMP`
  answer from the node they are sent to.**
- **Cluster: without `tls-cluster`, what nodes send each other is in the
  clear**, as in Redis; `cluster-bus-secret` only keeps strangers off the
  bus.

## [1.0.5]

The release notes, written for people upgrading, are in
[`docs/releases/v1.0.5.md`](docs/releases/v1.0.5.md). 1.0.5-rc1 was the
release candidate; nothing in the engine changed after it.

Redis 8.4 – 8.10 parity, replication fixes found in failover testing, and a
pass over clustering. The full account, including what is *not* implemented,
is in [`docs/REDIS_8_4_TO_8_10_PARITY.md`](docs/REDIS_8_4_TO_8_10_PARITY.md).

Also eleven engine issues found by testing KiviDB under a Kubernetes
operator, and the eight found by running LiteLLM's semantic cache — both on
v1.0.4.

And a pass over Redis's own test suite, unit by unit: what it found, what
was fixed and what still fails is in
[`docs/REDIS_TEST_SUITE.md`](docs/REDIS_TEST_SUITE.md).

**Read before upgrading:** the ACL file and the config file are now read
strictly, a persistence file that cannot be read stops the server, key and
channel patterns are enforced, and `maxmemory` is measured differently. Each
is under *Changed* below.

**Geo data has to be re-added.** Positions are now stored in Redis's
encoding. A geo key written by 1.0.4 or earlier is read back at the wrong
coordinates: delete it and `GEOADD` its members again after upgrading. See
*Changed*.

### Added

- **Redis 8.4:** `DIGEST` / `DELEX` / `SET … IFEQ|IFNE|IFDEQ|IFDNE` with the
  XXH3 digest Redis uses; `XREADGROUP … CLAIM`; atomic slot migration
  (`CLUSTER MIGRATION IMPORT | STATUS | CANCEL`).
- **Redis 8.6:** idempotent `XADD` (`IDMP`, `IDMPAUTO`, `XCFGSET
  IDMP-DURATION / IDMP-MAXSIZE`); `HOTKEYS`; time-series `NaN` values with
  `COUNTNAN` and `COUNTALL`.
- **Redis 8.8:** `AGGREGATE COUNT` for sorted-set unions and intersections;
  `JSON.SET … FPHA`; several aggregators in one `TS.RANGE` / `TS.MRANGE`;
  `slowlog-entry-max-argc` and `slowlog-entry-max-string-len`; slowlog fields
  in `INFO commandstats`; hash subkey notifications.
- **Redis 8.10:** `LMOVEM` / `BLMOVEM`; `SUNIONCARD` / `SDIFFCARD`; `HIMPORT`;
  `BACKUP` with `backupdirname`, `backup-sealed-ttl` and `preload-file`;
  `MAXCOUNT` / `MAXSIZE` for `XREAD` and `XREADGROUP`; `FT.ALIASLIST`;
  `TS.NRANGE` / `TS.NREVRANGE`, `TS.READ`, `TS.QUERYLABELS`, `TS.MRANGE …
  EXCLUDEEMPTY`; the JSONPath extensions; the argument count in `SLOWLOG GET`.
- **A JSONPath engine.** Bracket notation, negative indexes, unions, slices,
  filters, the `~` operator, the 8.10 operators and functions, and projection
  expressions. Every JSON command answers for every value a `$` path matches.
- **Replication options:** `masterauth`, `masteruser`, `repl-timeout`,
  `repl-ping-replica-period`, `replica-full-sync-guard`,
  `replica-full-sync-guard-ratio`.
- **Cluster options:** `cluster-announce-ip` / `-port` / `-bus-port`,
  `cluster-config-file`, `cluster-require-full-coverage`,
  `cluster-bus-port-protected-mode`, and the two
  `cluster-slot-migration-*` settings.
- **ACL:** the categories `admin`, `dangerous`, `blocking`, `fast`, `slow`,
  `json`, `search`, `timeseries`, `vector` and `transaction`; rules for a
  single subcommand (`+config|get`, `-client|kill`).
- **Eviction.** `maxmemory-policy` with every Redis policy — `allkeys-lru`,
  `allkeys-lfu`, `allkeys-lrm`, `allkeys-random`, `volatile-lru`,
  `volatile-lfu`, `volatile-lrm`, `volatile-random`, `volatile-ttl` — and
  `maxmemory-samples`, `lfu-log-factor`, `lfu-decay-time`, `evicted_keys`,
  the `evicted` keyspace event, `OBJECT IDLETIME` and `OBJECT FREQ`.
- **Partial resynchronisation.** A replication backlog (`repl-backlog-size`,
  `repl-backlog-ttl`) and `PSYNC`: a replica that reconnects, or is restarted
  cleanly, continues from where it was instead of taking the whole dataset.
  `repl-diskless-load` chooses whether a full sync needs memory for one
  dataset (the default) or two.
- **Search.** Indexes `ON JSON`; `FT.AGGREGATE … WITHCURSOR` with `FT.CURSOR
  READ | DEL`; `REDUCE COLLECT` (Redis 8.8), `STDDEV`, `QUANTILE`,
  `RANDOM_SAMPLE`, `FIRST_VALUE … BY`, `SORTBY … MAX`, `ADDSCORES`; real
  `FT.EXPLAIN`, `FT.EXPLAINCLI`, `FT.PROFILE` and `FT.CONFIG`; per-field
  schema options, `STOPWORDS`, `VECTOR_RANGE`, `RETURN … AS`, `HIGHLIGHT`,
  `INKEYS`, `WITHSORTKEYS`; RESP3 map replies. Synonym groups and
  dictionaries are saved in snapshots.
- **`RESET`**; `calls`, `usec`, `rejected_calls` and `failed_calls` in `INFO
  commandstats`; active expiry of hash fields, with their notifications;
  `expired` keyspace events from the background expiry task; `sub=`, `psub=`
  and `ssub=` in `CLIENT LIST`.
- Options: `dir`, `maxmemory-policy`, `maxmemory-samples`, `lfu-log-factor`,
  `lfu-decay-time`, `repl-backlog-size`, `repl-backlog-ttl`,
  `repl-diskless-load`. The Redis spellings `appendonly`, `masterauth` and
  the rest are understood in the config file.

- **Client-side caching, whole.** `CLIENT TRACKING` with `BCAST` and
  `PREFIX`, `REDIRECT` (with `tracking-redir-broken` when the target goes),
  `OPTIN` / `OPTOUT` / `NOLOOP`; every key a command reads is tracked, not
  the first; keys written by a script, expired, evicted or flushed are
  invalidated; `tracking-table-max-keys`; the tracking fields of `INFO`.
- **`CLIENT`:** `LIST` and `KILL` with every filter (`ID`, `ADDR`, `LADDR`,
  `USER`, `TYPE`, `MAXAGE`, `SKIPME`), `LIST` in Redis's layout, `REPLY ON |
  OFF | SKIP`, `NO-EVICT`, `NO-TOUCH`, `HELP`.
- **`MONITOR` on an ordinary connection:** it goes on taking commands, and
  shows what scripts call (as `lua`) and transactions as they ran.
- `COMMAND` answers from Redis's own tables: arity, key specifications and
  flags (`COMMAND INFO`, `GETKEYS`, `GETKEYSANDFLAGS`, `LIST FILTERBY`,
  `COUNT`, `DOCS`), for subcommands too.
- `XINFO STREAM … FULL`, `XSETID` with `ENTRIESADDED` and `MAXDELETEDID`,
  consumer-group lag, `XAUTOCLAIM`'s deleted-entries reply, approximate
  trimming (`~`) by node with `stream-node-max-entries`.
- `SCAN … TYPE`, `HSCAN … NOVALUES`, `ZSCAN … NOSCORES`; `LATENCY HISTOGRAM`;
  `OBJECT ENCODING` and `OBJECT HELP`; `FUNCTION STATS` with the running
  function; `CONFIG GET` with several patterns and `CONFIG SET` with several
  pairs; `INFO` with several sections; the `new` keyspace event (`n`).
- `scripts/redis_compat.sh`, which runs Redis's test suite against a KiviDB
  binary one unit at a time. CI runs it and puts the table on the run's
  summary page.

### Changed

These follow Redis and may be visible to existing clients.

- **Geo positions are stored as Redis stores them** (52-bit interleaved
  geohash, latitude in the even bits), so scores, `GEOHASH` strings,
  distances and search results are Redis's to the last digit. **A geo key
  written by an earlier version decodes to the wrong position** — re-add its
  members.
- **A RESP2 connection that enables `CLIENT TRACKING` without `REDIRECT` is
  sent no invalidations.** It used to be written a pub/sub frame it had not
  subscribed to. Use `HELLO 3`, or `REDIRECT` to a connection subscribed to
  `__redis__:invalidate`.
- **A request that is not a request closes the connection** with `-ERR
  Protocol error: …` (a count or length that is not a number, an argument
  over 512 MB, a line over 64 KB, unbalanced quotes). Such a connection used
  to wait for ever.
- **`CLIENT PAUSE … ALL` pauses reads too** (it paused writes only), and
  `WRITE` holds everything that may write: `PFCOUNT`, `PUBLISH`, scripts not
  declared `no-writes`, and an `EXEC` containing any of them.
- **The wrong number of arguments is refused before anything else**, in
  Redis's words — `ERR wrong number of arguments for 'get' command` — and an
  unknown command is `ERR unknown command 'x', with args beginning with: …`.
  Inside `MULTI` either one aborts the transaction (`EXECABORT`).
- **`CONFIG SET` is strict.** An unknown parameter, a value out of range or
  a parameter that cannot change at run time is an error naming it, and none
  of the pairs given with it is applied.
- `EXPIRE … GT` on a key with no TTL does nothing: no TTL is for ever.
- Over `maxmemory`, room is made before any command runs, not only before a
  write; `CONFIG SET maxmemory` evicts at once.
- `SCAN`, `SSCAN`, `HSCAN` and `ZSCAN` cursors are positions in a stable
  order of hashes, not offsets: a cursor from an earlier version is not
  valid, and an element present throughout a scan is returned whatever is
  added or removed meanwhile.
- `OBJECT ENCODING` names the encoding Redis would use for the value
  (`listpack`, `intset`, `quicklist`, …), by its size and the
  `*-max-listpack-*` settings.
- `CLIENT KILL` with filters replies with the number killed; `CLIENT LIST`
  and `CLIENT INFO` use Redis's field names (`lib-name`, `lib-ver`);
  `CLIENT CACHING` is refused in the mode it does nothing in; `LATENCY
  RESET` replies with a count; `COMMAND GETKEYS` on a command without keys
  is an error; key flags are Redis's (`RW`, `access`, `update`, …).
- `XADD` with an ID not above the last is refused in Redis's words; `XSETID`
  does not create a stream; trimming does not move `max-deleted-entry-id`;
  `XGROUP` / `XINFO` on a missing key or group reply as Redis does.
- `ZADD` compares scores exactly (it used a tolerance); `RANDOMKEY` is
  random; `SORT … BY nosort` on a sorted set follows its order.
- Glob patterns (`KEYS`, `SCAN MATCH`, `PSUBSCRIBE`, ACL patterns, `CONFIG
  GET`) are matched by a port of Redis's matcher: character classes,
  ranges, negation and escapes behave as in Redis.
- **Library names are case-sensitive**, as in Redis: `mylib` and `MyLib`
  are two libraries. (Function names are not, as before.)
- **Functions are held to their flags.** `FCALL_RO` refuses a function not
  registered with `no-writes`; a function registered with it cannot write;
  at the memory limit a function runs only if it has `allow-oom` or
  `no-writes`. A library is loaded with `redis.register_function`,
  `redis.log` and the version constants in reach and nothing else — no
  `redis.call`, no `math` — and can neither read nor set globals;
  `redis.register_function` cannot be called from a script or a running
  function. `FUNCTION LOAD` is refused at the memory limit. `FUNCTION STATS`
  returns `engines` as a map; `FUNCTION LIST` shows each function's
  description and flags and refuses arguments it does not know.

- **JSON replies.** With a `$` path every command returns one entry per match
  (`JSON.ARRAPPEND`, `ARRINSERT`, `ARRTRIM`, `ARRINDEX`, `ARRPOP`, `STRAPPEND`,
  `DEBUG MEMORY`, `RESP` used to return a bare value); `JSON.GET` returns `[]`
  rather than nil for no match; `JSON.MGET` returns arrays; `JSON.NUMINCRBY` /
  `NUMMULTBY` return one JSON array in a bulk string; a command given no path
  uses the legacy root. Objects keep their members in insertion order.
  `JSON.SET` on a key of another type is `WRONGTYPE`.
- **A key that loses its last element is deleted** — lists, sets, sorted sets,
  hashes and vector sets. It used to stay behind as an empty key.
- **`-@dangerous` and `-@admin` now deny commands.** They were accepted and
  had no effect. Review users whose rules name them.
- `DIGEST` returns XXH3-64 instead of SHA-256.
- `HSETEX` takes its TTL as an option (`EX`, `PX`, `EXAT`, `PXAT`, `KEEPTTL`);
  the previous form is still accepted.
- Set algebra (`SUNION`, `SINTER`, `SDIFF`, `SINTERCARD` and the `STORE`
  forms) replies `WRONGTYPE` for a key that is not a set.
- Time-series commands reply with integer timestamps; the range filters are
  `FILTER_BY_TS` and `FILTER_BY_VALUE`.
- `XREADGROUP` on a missing group is a `NOGROUP` error.
- An index alias is no longer listed by `FT._LIST`.
- `SLOWLOG GET` entries have seven elements.
- `XDELEX` and `XACKDEL` take Redis's syntax and reply with Redis's codes:
  `XACKDEL key group [KEEPREF|DELREF|ACKED] IDS n id…`, and `2` (not `0`) for
  an entry kept because a group still references it. `ACKED` now also waits
  for groups that have not *read* the entry, so on a stream with no groups it
  deletes nothing. An acknowledged entry that is already gone is `1`, not `0`.
  The older spellings are still accepted.
- `CONFIG SET slowlog-log-slower-than` with a negative value turns the slow
  log off, and `CONFIG GET` reports `-1` for it.
- A replica loads its local dataset at startup, reports
  `master_link_status:down` unless it is synced and receiving, and by default
  refuses a full resync from an empty master while it holds data.
- `REPLICAOF` is refused in cluster mode. A build without the `tls` feature
  refuses to start with `--tls-port`.
- In cluster mode a `MULTI` is routed as its commands are queued and must
  address one slot; `SELECT` of a database other than 0 is refused.
- ACL changes apply to connections that are already open.
- `serde_json` is built with `preserve_order`; `xxhash-rust` is a new
  dependency.
- **The ACL file is read strictly, and replaces the users.** A rule that is
  not understood fails `ACL LOAD` (and startup) instead of being skipped;
  `ACL LOAD` leaves exactly the users in the file. A user keeps every key
  pattern it is given (only the last used to be kept), and key patterns —
  including `%R~` / `%W~` — and channel patterns (`&`) are enforced. A user
  with no channel pattern cannot publish or subscribe. `ACL SETUSER` and
  `ACL DELUSER` no longer write the ACL file; `ACL SAVE` does.
- **A password on `default` is enforced** however it is set — `requirepass`,
  the ACL file or `ACL SETUSER`. An unauthenticated `HELLO` is `NOAUTH`.
- **The config file is read strictly.** An unknown directive or a bad value
  stops the server with the line number, rather than being ignored. Command
  line flags take precedence over the file.
- **A persistence file that cannot be read stops the server** instead of
  being skipped and the server starting empty. An AOF cut short by a crash is
  trimmed to its last whole command and loaded.
- **`maxmemory` is measured against allocated memory** (`used_memory`), not
  the resident set size. Commands that free memory are no longer refused at
  the limit.
- **Search replies and errors follow Redis.** `FT.SEARCH` and `FT.AGGREGATE`
  return what was asked for (`RETURN`, `LOAD`) rather than every field;
  `NOCONTENT` and `RETURN 0` are honoured; unknown arguments and malformed
  queries are errors; a TAG field is queried with braces; `FT.TAGVALS` splits
  on the field's separator; `FT.INFO` has Redis's shape. `TS.MADD` on a
  missing key is an error for that sample.
- **`MULTI`/`EXEC` and scripts run alone.** Other clients' commands wait for
  a running script and are told `BUSY` only after `lua-time-limit`.
- **Pub/Sub.** A subscriber that falls too far behind is disconnected rather
  than silently skipping messages. A RESP2 connection that unsubscribes from
  everything stays open as an ordinary connection. The error for a command a
  RESP2 subscriber may not run is Redis's. `PUBSUB NUMPAT` counts distinct
  patterns; unsubscribing from nothing replies with a null name.
- `INFO` reports `redis_version:8.10.0`. `BGSAVE` replies `Background saving
  started`, runs one at a time, and `LASTSAVE` moves only when a save
  succeeds. A failed final snapshot exits with status 1.
- A replica drops its dataset before loading a full sync (it used to hold
  both); `repl-diskless-load swapdb` restores the old behaviour.
- Pipelined throughput is lower than v1.0.4's: 14–24% on CI's benchmark
  (memtier_benchmark, c7gn.12xlarge, `-c 5 --pipeline=10`) — the cost of
  isolating transactions and scripts, ordering writes for replication,
  counting allocations, checking arity before every command and keeping
  per-command statistics. Without pipelining it is not measurable.

### Fixed

- **`COPY` of a list, set, hash, sorted set or stream shared the value with
  its source**: a write to either changed both. It copies.
- **A request beginning `*3000000000` aborted the server** on the allocation.
  Counts and lengths are bounded as Redis bounds them.
- **`UNLINK` was not dispatched** and replied `unknown command`.
- **An error reply could contain a line break** — a Lua error from `FUNCTION
  LOAD`, with its traceback. The reply ended at the break and the client
  read the rest as the reply to its next command. Breaks in an error's text
  are now spaces, as in Redis.
- **A `FUNCTION LOAD … REPLACE` that failed half-way** left the functions
  the new library had registered so far in place of the old ones. A load is
  now all of a library or none of it. Two libraries could also register the
  same function name, the second silently taking it from the first; and a
  library whose code never returned held the server for ever (it is stopped
  after 500 ms).
- **A client blocked on several keys could take another client's element.**
  Blocked on `k2 k3` and woken because `k3` was pushed to, it looked at `k2`
  first; if `k2` held an element pushed for a client that had been waiting
  there longer, it took that — and the other client stayed blocked on an
  empty list while the element in `k3` went unclaimed (`BLPOP`, `BRPOP`,
  `BLMPOP`, `BZPOPMIN`, `BZPOPMAX`, `BZMPOP`). About one time in eight on
  the io_uring loop, where the two clients run on different threads.
- **A command that arrived as a script started waited for the script to
  end** — it had passed the check that answers `BUSY` — and a script may
  never end. If the command came from the client that was going to `SCRIPT
  KILL` it, nothing ever did. Such a command is now told `BUSY` once the
  script is past `lua-time-limit`, like any other.
- `FUNCTION LOAD` took time in proportion to the number of libraries
  already loaded.
- `aof_rewrite_in_progress` read 0 between `BGREWRITEAOF`'s reply and the
  moment the background task began, so a client waiting on it could go on
  before the rewrite had started.
- A blocked `XREADGROUP` was not woken when its stream or group was deleted,
  and readers were not served in the order they arrived.
- `rdb_changes_since_last_save` was kept in per-thread batches of two: a
  change was not counted until the same thread made another.
  `tracking_clients` did not go down when a tracking client's connection
  ended on an error or a `CLIENT KILL`. On the io_uring loop, `CLIENT KILL …
  SKIPME no` closed the caller's connection before its reply was written.
- `WATCH` did not see a key expire, a key removed by `FLUSHALL`, or a
  `SWAPDB`; and saw changes where a command changed nothing.
- A connection's input and output buffers, once grown for one large request
  or reply, were kept at that size for the life of the connection.
- `EXPIRE` and expiry did not tell clients tracking the key; evictions were
  announced after the reply of the command that caused them.
- A client killed or gone while blocked kept its place in line for an
  element.

- **A full resync that was cut off left the replica with no keys**, and a
  master restarting in a loop did that to every replica at once. A replica
  now gives up its dataset only for a payload it has received whole and read
  through to the end.
- **The final snapshot on `SIGTERM` was sometimes not written** on Linux: the
  process could exit while it was being saved, if connections were arriving.
- **Concurrent writes to one key could reach replicas and the AOF in a
  different order than the master applied them**, leaving them with different
  data. Writes to a key are now queued for replication in the order the
  store took them.
- **A replica reported `master_link_status:up` during its first full sync.**
- **Pub/Sub lost messages** for a subscriber more than 1024 messages behind
  on a channel, without a word.
- **Keys were expired late**: the background task visited one database in
  sixteen per cycle, so a key could outlive its TTL by 1.6 s.
- **An index `ON JSON` indexed nothing**, and a hash dropped out of its index
  when one of its fields was given a TTL.
- **Search**: `VECTOR_RANGE` matched nothing; negation in a pre-filter was
  ignored; `OR` across clauses matched nothing; a non-vector `FT.SEARCH`
  returned documents without fields; `FT.CREATE` refused field options.
- **`DEL`, `EXPIRE` and the other commands that free memory were refused at
  `maxmemory`**, leaving a full server no way to make room.
- **A command could be logged as having taken an impossibly long time**, or
  panic a debug build: the slow log timed commands with the wall clock, and
  went wrong whenever that was set back.
- **A server over `maxmemory` started empty with AOF on**: every write in its
  own append-only file was refused as it was replayed. What is on disk is
  loaded whatever the limit.
- **A RESP2 subscriber's connection was closed** when it unsubscribed from
  its last channel.
- **A replica reported its link up while it could not reach its master**, for
  as long as the kernel took to give up (about fifteen minutes). It now
  notices within `repl-timeout`.
- **A full resync from an empty master discarded the replica's dataset.**
- **Replication offsets read 0** on masters and replicas.
- **Blocked list and sorted-set pops could return the wrong element, and left
  replicas with different data.** A push handed its first element to a blocked
  client instead of adding it; `BRPOP` against `RPUSH k a b` got `a`, and the
  replica then popped a different element than the master had given away.
  Blocked clients are now woken in the order they blocked and pop for
  themselves.
- **Two `WATCH` transactions could both succeed on the same key.** `EXEC`
  checked the watched keys and then ran, and another `EXEC` could do both in
  between: ten buyers and a stock of five sold six, about once in twelve runs.
  Transactions that watch keys now run one at a time from the check to the
  last command. (`docs/EXEC_ATOMICITY.md` says what is still not covered.)
- **Writes could reach the wrong database on a replica, in the AOF, or in a
  backup** when clients wrote to several databases at once: a write could be
  queued behind another client's `SELECT`. Once any client has selected a
  database other than 0, every write travels with its own `SELECT`.
- **`CONFIG SET slowlog-log-slower-than` did not reach open connections** —
  not even the one that issued it — when the server had started with the slow
  log off.
- **Clients blocked on a key were not woken** when the list arrived by
  `RENAME`, `COPY`, `RESTORE`, `SORT … STORE` or a script.
- **Relative TTLs started over on AOF replay** and expired late on replicas;
  an `EXPIRE` that deleted the key was not propagated. TTLs are now recorded
  as the moment of expiry.
- **A transaction naming another node's slot ran in part** in cluster mode,
  and an all-`SET` transaction could write keys into slots the node did not
  own.
- **A cluster of six or more nodes did not finish forming** where the clock is
  coarse (Windows): gossip chose which nodes to mention from the clock's
  nanoseconds, and kept mentioning the same three. Election delays and
  `ZRANDMEMBER` drew on the same source; node and replication IDs were derived
  from the clock and the PID. All use a random number generator now.
- **`COMMAND` and `COMMAND INFO` returned nothing**, so a client that learns
  key positions from the server — redis-py's cluster client — could not route
  a single command. They now describe every command.
- **Cluster:** commands were routed by their first argument rather than their
  keys; `MIGRATE` moved only strings and dropped TTLs; a failed-over master
  that returned served its stale dataset beside its replacement; a replica
  could not restart; `CLUSTER FORGET` was undone by gossip; a failed `CLUSTER
  MEET` left a handshake entry; `PUBLISH` did not reach subscribers on other
  nodes; an unreadable `nodes.conf` was silently replaced; keys in a slot lost
  to another master were kept.
- **ACL changes did not reach connected clients**, and commands queued in a
  `MULTI` ran after the permission for them was revoked.
- `ZUNIONSTORE` / `ZINTERSTORE … WEIGHTS` applied weights to the wrong sets.
- `WATCH` was dirtied only by writes to a command's first key.
- `XREADGROUP`, `XCLAIM` and `XAUTOCLAIM` were replicated as commands, so a
  replica's pending lists (owner, delivery count, delivery time) differed from
  its master's.
- `JSON.DEBUG MEMORY` was routed and ACL-checked by the word `MEMORY`.

## [1.0.4-rc3]

### Added

- **Startup loads `dump.kdb` first, then the AOF as the delta.** A cloud volume
  snapshot captures the dump (most of the data) plus whatever was appended to
  the AOF while the volume was being copied. Recovery is no longer either/or:
  both files apply. `SAVE` / `BGSAVE` / `BGREWRITEAOF` / clean shutdown write
  the dump and reset the AOF to a `KIVIDLT1` delta so the log is only the
  writes since that checkpoint. Automatic rewrite (default 100% growth, 64 MB
  minimum) does the same fold, so a benchmark cannot leave an unbounded log
  for the next start. `SHUTDOWN NOW` skips the reset, as it already skips
  waiting for the AOF to flush.

### Fixed

- **AOF replay no longer rebuilds indexes one record at a time.** Every `HSET`
  in the log ran a full HNSW graph insertion, serially, before the listener was
  bound — 1.18M of them for a glove-25 dataset, which is a ~3 minute start
  against 2–3 seconds from a snapshot. Replay now suppresses per-write index
  maintenance and rebuilds in a single background pass with the port already
  open, the same way snapshot startup does. Applies to legacy logs too.

- **AOF replay skips records a later flush has already discarded.** A log ending
  in `FLUSHDB` rebuilt the entire dataset in order to throw it away. Everything
  before the last `FLUSHALL` — and before the last `FLUSHDB` for the database it
  targeted — is now recognised as dead and never applied, and a `FLUSHALL` in
  the log discards the preamble rather than loading it first.

- **A rewrite could restore keys into the wrong database.** `emit_dirty` emitted
  `SELECT` only when the target database was non-zero, so a key dirtied in db 0
  after one in db 3 was written with no `SELECT` in front of it and replayed
  into db 3. Reachable before, and reachable far more often with a preamble,
  where the tail is nothing but dirty keys.

Measured on 1.71M keys: a log with 4× write amplification recovering the same
dataset took 21.7s and peaked at 1.63 GB before, against 5.8s and 372 MB for the
equivalent snapshot. See [`docs/PERSISTENCE.md`](docs/PERSISTENCE.md).

- **`FLUSHDB` / `FLUSHALL` now actually release memory.** Both emptied each
  shard with `HashMap::clear()`, which drops the entries but keeps the bucket
  array at its high-water capacity. Flushing a 1.7M-key database left ~99 MB of
  empty hash tables resident that no `MEMORY PURGE` could reclaim, because the
  process still owned them. On top of that, the freed keys and values are small
  allocations that glibc parks in its arena free lists, and nothing asked for
  them back. Since `used_memory` is process RSS, the net effect was a flush that
  reported *zero* memory released. Flushes now drop the tables outright and trim
  the allocator; on the 1.7M-key case RSS falls from 269 MB to 8.8 MB against an
  8.1 MB empty-server baseline, where before it stayed pinned at 271 MB.

  That path still missed search indexes. `FT.CREATE` HNSW/FLAT graphs, inverted
  indexes, and FT dictionaries live in `index_store`, not the key HashMaps, so a
  vector benchmark followed by `FLUSHALL` showed `DBSIZE 0` with ~1.36 GB still
  resident. Flushes now drop those indexes (Redis Stack does the same) and trim
  again.

  Small tables keep the previous keep-capacity behaviour: freeing them returns
  nothing to the OS and would make the next fill pay to grow them back, which
  matters because the test suite flushes before every test.

  The same release path is now used by `CLUSTER RESET HARD`, and a replica trims
  after a full resync swaps the previous dataset out.

  Trade-off: a flush that reclaims memory costs more than one that does not.
  `FLUSHDB` over 1.26M keys goes from ~190 ms to ~370 ms, the extra time being
  the `malloc_trim` that hands ~180 MB back. Command throughput is unmoved —
  `SET`/`GET`/`INCR` measured within run-to-run noise of the previous release.

- **Idle `--aof` instances no longer `fsync` when the log is already durable.**
  The writer timer still drains, but if nothing is queued *and* `AOF_WRITTEN`
  already equals `AOF_FSYNCED`, it skips `sync_data` instead of hopping to
  tokio's blocking pool every second. Writes that landed on the recv arm are
  still fsynced on `WAITAOF` / the 1s timer, because those counters will
  differ. `INFO connected_clients` also stopped cloning every client just to
  count them.

- **`CONFIG SET appendonly yes` on io_uring now logs writes that follow it.**
  The uring connection loop froze `aof_enabled` at accept time, so a server
  started without `--aof` kept treating every command as unlogged after the
  toggle. Combined with an asynchronous checkpoint that returned `OK` before
  the dump+delta cut finished, the next write (`post:toggle` in the replica
  durability check) missed both files. Tokio already re-read the flag per
  command, which is why that leg passed. The checkpoint now finishes before
  `OK`, and uring re-reads `AOF_ENABLED` on every command. Waiting for the AOF
  writer uses a std channel: `oneshot::blocking_recv` panics inside a Tokio
  runtime and was closing the connection on both I/O models.

- **Stream consumer groups survive `SAVE` / `BGREWRITEAOF`.** The dump stored
  stream entries and `last_id` only. Groups, the pending-entry list, consumers,
  `entries_added`, `max_deleted_id` and `max_entries` lived solely as AOF
  commands. After checkpoints reset the log to a `KIVIDLT1` delta, a restart
  recovered the entries and dropped every group — `XINFO GROUPS` came back
  empty, including the Linux rewrite-durability check (`g1` / pending `2`).
  Dumps now use a `TAG_STREAM_V2` payload; older `TAG_STREAM` files still load.
- **`used_memory_peak` reports peak resident memory, not peak virtual address
  space.** It was sourced from Linux's `VmPeak`, which counts address-space
  reservations — tokio's thread stacks and io_uring's rings alone put an idle,
  empty server at `used_memory_peak:1.4G`, and made `used_memory_peak_perc`
  meaningless. It is now a high-water mark of observed RSS.

## [1.0.4]

### Added

- **Redis 8.8 array type** — all 18 `AR*` commands (`ARSET`, `ARMSET`, `ARGET`,
  `ARMGET`, `ARGETRANGE`, `ARDEL`, `ARDELRANGE`, `ARLEN`, `ARCOUNT`, `ARINSERT`,
  `ARRING`, `ARNEXT`, `ARSEEK`, `ARSCAN`, `ARGREP`, `AROP`, `ARLASTITEMS`,
  `ARINFO`). Sparse index-addressed values with an insert cursor and ring-buffer
  mode. Fully integrated with snapshots, AOF rewrite, DUMP/RESTORE, replication,
  `TYPE`, `MEMORY USAGE`, and a new `@array` ACL category.
- **`INCREX`** (Redis 8.8) — atomic increment with `LBOUND`/`UBOUND`/`SATURATE`
  bounds and `EX`/`PX`/`EXAT`/`PXAT`/`PERSIST`/`ENX` expiry control.
- **`XNACK`** (Redis 8.8) — release pending stream entries back to the group PEL
  for immediate re-delivery, with `SILENT`/`FAIL`/`FATAL` modes.

See [`docs/REDIS_8_8_COMMANDS.md`](docs/REDIS_8_8_COMMANDS.md) for the storage
model, two resolved spec ambiguities, and known deviations.

### Fixed

- **Replicas can now be re-pointed between masters.** `REPLICAOF` spawned a new
  replication task without cancelling the previous one, and the old task only
  exited when the role changed *away from* `"slave"` — which never happens when a
  replica is merely moved between masters. A replica whose master died could
  therefore never be re-pointed at the new one, breaking automatic failover.
  `ReplState` now carries a replication epoch that supersedes stale tasks,
  checked once per streaming-loop iteration so a task blocked on a dead master
  exits promptly.
- **`INFO replication` / `ROLE` report the live master.** Both read the
  boot-time `--replicaof` value, which `REPLICAOF` never updated, so a
  re-pointed replica reported the old `master_host` indefinitely. `ROLE` also
  hardcoded its link status to `connected`, hiding an unreachable master from
  anything driving failover off `ROLE`.
- **Repeated `REPLICAOF` to the current master is now a no-op**, matching Redis.
  Operators re-issue it every reconcile pass; without this it would force a full
  resync each time.
- **`AUTH` replies with the simple string `+OK`**, not a bulk string. Clients
  text-matching a leading `+OK` on control connections read the old reply as a
  failed AUTH.
- **`QUIT` is implemented** — replies `+OK` and closes the connection. It
  previously fell through to the generic fallback, returned
  `-ERR unknown command`, and left the socket open.

## Before 1.0.4

### Added

- Project documentation: README with benchmark context, BUSL-1.1 license, Contributor
  Covenant code of conduct, CI (fmt, clippy, test, build), and tag-based releases with
  Linux/macOS artifacts (tarballs, `.deb`, `.rpm`, and `SHA256SUMS.txt`).

---

For release-by-release highlights, see [GitHub Releases](https://github.com/kividbio/kividb/releases).
Each release includes automatically generated notes (merged pull requests and new
contributors) plus a short summary in the release description.
