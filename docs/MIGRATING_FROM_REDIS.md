# Moving from Redis to KiviDB

KiviDB speaks the Redis protocol (RESP2 and RESP3), so a Redis client
connects to it unchanged. This page covers what does change when you move an
application or a dataset across, in the order you'll meet it. What differs
command by command is in [COMPATIBILITY.md](COMPATIBILITY.md).

## 1. Pick the build

KiviDB comes in four variants. Pick it first, because the default has no Lua:

| You use | Variant | Docker tag | Release file |
|---|---|---|---|
| Plain commands, Pub/Sub, transactions, search, JSON | `default` | `latest`, `v1.3.1` | `kividb-linux-x86_64.tar.gz`, `.deb`, `.rpm` |
| `EVAL`, `FUNCTION`, `FCALL`: BullMQ, Sidekiq, rate limiters and most job queues | `lua` | `v1.3.1-lua` | `kividb-lua-linux-x86_64.tar.gz` |
| TLS to clients, replicas or cluster nodes | `tls` | `v1.3.1-tls` | `kividb-tls-…` |
| Both | `full` | `v1.3.1-full` | `kividb-full-…`, and the `kividb-full` apt and dnf packages |

In a build without Lua, the scripting commands return an error. They don't
quietly do nothing. A build without TLS refuses to start if `--tls-port` is
set. It won't serve plaintext instead.

If you aren't sure whether your application runs scripts, run
`INFO commandstats` on your Redis and look for `cmdstat_eval`,
`cmdstat_evalsha` and `cmdstat_fcall`.

Scripts and function libraries run on Lua 5.4, where Redis runs Lua 5.1.
Most move over unchanged, and `string.format('%d', x)` takes an `x` with a
fraction as on Redis. One thing to look for: a number divided with `/` is a
float, written `5.0` and not `5`, so a key or a value built with `..` or
`tostring` from a division differs. Wrap the division in `math.floor(...)`
or format it with `string.format('%d', ...)`. The other differences, with
workarounds, are in [SCRIPTS.md](SCRIPTS.md#lua-54-and-how-it-differs-from-rediss-lua-51).

## 2. Port and network

- **KiviDB listens on 6380, not 6379**, so the two can run side by side
  while you move. Pass `--port 6379` (or `port 6379` in the config file) to
  take Redis's place.
- **KiviDB listens on IPv4 and IPv6 by default**, as Redis does: `bind`
  is `* -::*` unless it is set, and takes the same lists as Redis's
  (`bind 127.0.0.1 -::1`, with `-` for an address the host may not have).
- **Protected mode is on by default.** With no password and no explicit
  `--bind`, only loopback clients (`127.0.0.1`, `::1`) are accepted, as in
  Redis. Set
  `--requirepass` or an ACL file before you open it to the network. The
  Docker image starts with `--protected-mode no`, and any arguments you pass
  replace that default (see the README's Docker section).

## 3. Configuration

KiviDB reads a Redis-style config file: one directive per line, from
`/etc/kividb/kividb.conf` or `--configfile <path>`. Most of the directives
you already use carry over, under the same names.

**Don't copy a whole `redis.conf` across.** The file is read strictly: a
directive KiviDB doesn't know stops the server, with an error naming it.
Start from KiviDB's own file and carry over the settings you changed.
Directives for machinery KiviDB doesn't have (`io-threads`, `hz`,
`tcp-backlog`, `lazyfree-lazy-eviction` and similar)
are accepted with a warning and do nothing. `timeout`, `tcp-keepalive` and
`replica-serve-stale-data` are in effect, as in Redis (see
[CONFIGURATION.md](CONFIGURATION.md#idle-clients-keepalive-and-stale-replicas)).
`lazyfree-lazy-expire` and
`lazyfree-lazy-user-del` are in effect: `lazyfree-lazy-user-del yes` makes
`DEL` free a large value in the background, as `UNLINK` does.
`rdbcompression` is in effect too: `yes` writes `dump.kdb` compressed
(the default is `no`, which 1.2 reads) (see [PERSISTENCE.md](PERSISTENCE.md#compressed-snapshots)).

The ones that behave differently:

| Directive | In KiviDB |
|---|---|
| `io-threads` | Accepted, no effect: commands run on every core. `--threads` sets the worker count (default: the CPUs available to the process minus 2, all of them below 4; half the CPUs suits a machine shared with the application at moderate load). |
| `daemonize` | `no` is accepted quietly; `yes` is accepted with a warning and has no effect. KiviDB always runs in the foreground — use systemd, Docker, or a process supervisor to run it in the background. |
| `save <points>` | Accepted with a warning, no effect. KiviDB doesn't snapshot on a schedule. Use `appendonly yes`, or `BGSAVE`. |
| `appendfsync` | `always` and `everysec` as in Redis. `no` is taken as `everysec`, with a warning. |
| `dbfilename`, `appendfilename` | Fixed: `dump.kdb` and `appendonly.aof`. KiviDB reads a Redis `dump.rdb` if there is no `dump.kdb`. `CONFIG GET dbfilename` answers `dump.kdb`, with `CONFIG GET dir` the place to find it after a `SAVE`. |
| `client-output-buffer-limit` | As in Redis, but a replica has no soft limit by default. A replica's hard limit is the same setting as `repl-replica-max-backlog-bytes`, and the last line that sets it wins; during a full sync a replica is held to `repl-replica-sync-max-backlog-bytes` instead. A carried-over `client-output-buffer-limit replica 256mb 64mb 60` takes effect: it turns the 64 MB soft limit on and puts the hard limit at 256 MB. Leave it out to keep KiviDB's defaults. |
| `loadmodule` | Not supported: remove it. Search (`FT.*`), JSON, time series (`TS.*`), vector sets, Bloom filters (`BF.*`), Cuckoo filters (`CF.*`), Count-min sketches (`CMS.*`), Top-K (`TOPK.*`) and t-digests (`TDIGEST.*`) are built in. |
| Sentinel | Keep your Redis Sentinels: they manage KiviDB nodes. Start each node from a config file (`--configfile`), so the role Sentinel gives it survives a restart ([SENTINEL.md](SENTINEL.md)). Or use cluster mode (`--cluster-enabled yes`), which fails over by itself. |

Run `kividb --help` for the command-line flags.

## 4. Move the data

There are three ways, from simplest to least downtime.

**Copy the snapshot.** Stop writes to Redis, run `SAVE` or `BGSAVE`, and put
its `dump.rdb` in KiviDB's `--dir`. KiviDB loads it at startup if there is no
`dump.kdb` there. It writes its own `dump.kdb` from then on.

**Redis 7 and later, and Valkey, keep the append-only file in a folder.**
`appendonlydir/` sits in Redis's `dir` beside `dump.rdb`. KiviDB reads
`dump.rdb` and does not read that folder, so a Redis run with `appendonly yes`
and `save ""` leaves no snapshot to read, and one killed between two saves
leaves a snapshot older than the folder. A KiviDB started on such a directory
with no `dump.kdb` refuses to start (exit status 1), names the folder and
changes nothing, unless the folder holds no data or `dump.rdb` holds all of
it: the time Redis began the save (the `ctime` inside `dump.rdb`, which a copy
keeps) is later than the last write to every file in the folder. Then it loads
`dump.rdb`, and says the folder is not read. The same goes for the file name
`appenddirname` gives in the configuration file, and for the `appendonly.aof`
of Redis 6 and earlier when it begins with an RDB preamble. To go on:

(a) In Redis, run `SAVE`, stop it cleanly (`SHUTDOWN`), move `appendonlydir`
out of the data directory and start KiviDB again: it loads `dump.rdb`, and
`dump.kdb` from its first save on. (b) Start KiviDB on an empty directory with
`REPLICAOF` to the running Redis (below). (c) To start without that data,
move the folder away: nothing else turns the check off.

If you copied the directory without keeping the files' times (`cp -r`
without `-p`), KiviDB cannot tell that `dump.rdb` is current and refuses;
copy with `cp -a` or `rsync -a`, or take (a) or (c). A directory with a
`dump.kdb` is KiviDB's own and is not checked, and neither is a start with
`--preload-file`. A node started with `replicaof` logs a warning instead of
refusing: it takes its data from its master. A log of Redis 6 or earlier with
no preamble is a stream of commands: with `--aof` KiviDB replays it, and
without, it says the file is not read.

**Load a backup at startup.** `kividb --preload-file rdb:/path/to/dump.rdb`
loads that file *instead of* what's in `--dir`. If the file is missing or
can't be read, the server doesn't start, so you never get an empty server by
mistake.

**Replicate from Redis.** Start KiviDB with `--replicaof <redis-host>
<redis-port>` (and `masterauth` if your Redis needs a password). A Valkey
primary works the same way. It takes a
full sync from the Redis primary, then follows its writes. The primary makes
a snapshot first, and KiviDB waits for it however long that takes: Redis and
Valkey send a sign of life every second meanwhile, and `repl-timeout` counts
from the last one. When it has caught up, point the application at KiviDB and
run `REPLICAOF NO ONE` on it.
This is the way to move with only a moment of downtime. Before you switch
over, compare `DBSIZE` on both sides and spot-check a few keys of each type.

What the RDB reader takes from Redis:

- **Every core type:** strings, lists, sets, sorted sets, hashes (including
  hash fields with their own TTLs, Redis 7.4+, and set members with their
  own TTLs, Redis 8.12), and streams (Redis 7.0 to 8.12 encodings). Key expiry times come across too. Files, full syncs and
  `DUMP` payloads (`RESTORE`, `MIGRATE`) are read up to Redis 8.12's (RDB
  17).
- **Redis 8.12's new types:** a roaring bitmap (`TYPE` `bitmap`, written
  while `bitmap-default-roaring` is `yes`) comes across as a string with the
  same bits, so its `TYPE` is `string` on KiviDB; one longer than 512 MiB,
  the longest KiviDB string, is refused, naming the key. Template hashes
  (`HIMPORT`) come across as plain hashes, arrays as arrays, and keys
  blessed `NO-EVICT` with their mark, which eviction passes over.
  Size the KiviDB side for two of these: a roaring bitmap takes its whole
  length here (a sparse one of a few KB in Redis can be hundreds of MB),
  and a template hash stores the template's field names in each hash, not
  once. A file or full sync whose bitmaps and template hashes come to more
  than `maxmemory` (or, without it, the machine's memory) is refused,
  naming the key; `MEMORY USAGE` on the Redis side does not show this.
- **Not from Redis 8.12:** a Count-min sketch made with a `CELL_SIZE` other
  than 4, the default, is refused.
- **Valkey's files, full syncs and `DUMP` payloads**, Valkey 7.2 to 9.1,
  including Valkey 9's format (a `VALKEY080` header) and its hashes with
  field TTLs. Valkey 9.2's format (RDB 81) is refused. So is a file a
  Valkey cluster node saved during a slot migration into it: finish or
  cancel the migration and save again. valkey-json documents load as JSON.
- **RedisJSON documents**, and Lua function libraries (`FUNCTION LOAD`).
- **Count-min sketches** load, and count as they did on Redis (an RDB
  file, a full sync, `RESTORE` and `MIGRATE`). One of more than 134,217,728
  counters or 65,536 rows is refused.
- **Top-K sketches** load, and answer as they did on Redis (an RDB file, a
  full sync, `RESTORE` and `MIGRATE`). One with k over 65,536, more than
  67,108,864 buckets or 65,536 rows is refused.
- **Cuckoo filters** load, and answer as they did on Redis (an RDB file, a
  full sync, `RESTORE`, `MIGRATE` and `CF.SCANDUMP` chunks); the `cf-*`
  settings carry over in the config file. One over 1 GiB is refused.
- **t-digests are not loaded** from Redis (an RDB file, a full sync or
  `RESTORE` with one is refused, naming it). Add the values again, or move
  each digest's quantiles over.
- **Search index definitions and dictionaries are not loaded.** KiviDB keeps
  its own indexes. Run `FT.CREATE` (and `FT.DICTADD`) again after the move;
  `FT.CREATE` indexes the keys that are already there.
- **Bloom filters** load, and answer as they did on Redis: those of
  RedisBloom 2.4 and later (tested with RDB files of Redis Stack 6.2, 7.2
  and 7.4, and Redis 8.10). So do `RESTORE` and `MIGRATE` of them,
  and `BF.SCANDUMP` chunks taken on Redis can be loaded with `BF.LOADCHUNK`.
  The `bf-*` settings carry over in the config file. Loading is not held
  to `bloom-max-filter-bytes`; `BF.LOADCHUNK` of a filter over 512 MiB
  needs it raised first (Redis has no such limit). A filter Redis grew past
  KiviDB's size limits for clients (65,536 hashes in all its layers, as a
  filter with `EXPANSION 1` and a small capacity can reach) loads from an
  RDB file, a full sync or `RESTORE`, and answers; KiviDB's commands add
  to its layers but do not grow it further.
- **Other module data** (time series, vector sets, t-digests) is refused, and so is the whole
  file: KiviDB won't load part of a snapshot. Move those keys with `MIGRATE`
  instead, or recreate them.
- **Dragonfly and KeyDB.** Their RDB files (Dragonfly: `SAVE RDB`) and
  `DUMP` payloads load, including hash field TTLs (Dragonfly's `HSETEX` and
  `FIELDEXPIRE`, KeyDB's `EXPIREMEMBER` on a hash), set member TTLs
  (Dragonfly's `SADDEX`, KeyDB's `EXPIREMEMBER` on a set) and Dragonfly's
  JSON documents. KiviDB can replicate from a KeyDB primary, but not from one
  in active replication (`active-replica yes`): the link ends at its first
  `RREPLAY`, saying so; move that data by RDB file or with `MIGRATE`.
  Sorted-set members with their own TTLs (KeyDB's `EXPIREMEMBER` on a
  sorted set) are not read, so the file, or the replication link, is
  refused with the key named. Save Dragonfly's file with `--compression_mode=0`: its
  compressed blocks aren't read. Dragonfly's own `.dfs` snapshot format
  isn't read. KeyDB's `DUMP` leaves member TTLs out, so `RESTORE` and
  `MIGRATE` from KeyDB can't carry them: move hashes with field TTLs by
  file or by replication.
- **HyperLogLogs** load and count as they did on Redis. Set
  `hll-write-format redis-sparse` (or `redis`, which writes every one
  dense) on KiviDB before you switch over: by default it
  writes new HyperLogLogs in its own format, and `PFMERGE` or a multi-key
  `PFCOUNT` refuses to combine those with the ones copied from Redis
  ([PERSISTENCE.md](PERSISTENCE.md)).
- **Keys of any bytes** move over and work as on Redis (#437, #446). An
  ACL rule whose key pattern is not UTF-8 is not taken yet: list such rules
  on the source before you move.

## 5. Persistence and durability

- Turn on the append-only file (`--aof` or `appendonly yes`) if you need
  writes to survive a restart. Without it, data is only on disk after a
  `BGSAVE`, or at a clean shutdown.
- **With the AOF on, a write is answered once its record is in the file**,
  as in Redis: a `kill -9` or an OOM kill loses no acknowledged write while
  the disk keeps up, and a power failure loses up to a second, as with
  Redis's `appendfsync everysec` (none with `appendfsync always`, which
  syncs each write before its reply). Under `everysec`, a reply waits at most 5 s for its record;
  if the disk falls further behind than that, replies go out without their
  writes and `aof_acks_before_write` counts them, so size the AOF's disk for
  the write load. Before 1.2 a write was answered once its record was queued,
  and a hard kill could lose the last few; `aof-ack-after-write no` still
  does that, for more writes a second (see [PERSISTENCE.md](PERSISTENCE.md)).
- [PERSISTENCE.md](PERSISTENCE.md) covers snapshots, checkpoints, backups
  and what recovery guarantees.

## 6. Replication and cluster

- Replication uses `REPLICAOF` / `--replicaof`, with partial resync, also
  after a failover: a promoted replica keeps the old master's stream as
  its second replication id (`master_replid2`), so the old master's other
  replicas continue from it rather than resync in full. A
  KiviDB replica of a KiviDB master is the usual setup. A replica of a Redis
  master is the migration path above.
- Cluster mode (`--cluster-enabled yes`) uses Redis's cluster protocol: hash
  slots, `CLUSTER` commands, a cluster bus on `<port> + 10000`, gossip,
  failure detection and failover. Cluster-aware clients work unchanged.
  KiviDB nodes only cluster with KiviDB nodes; a mixed Redis/KiviDB cluster
  isn't supported.
- On Kubernetes, [kividb-operator](https://github.com/kividbio/kividb-operator)
  runs replicated KiviDB with failover and backups.

## 7. Check your application

1. Try a client first: [examples/clients/](../examples/clients/) has tested
   examples for redis-py, ioredis, BullMQ, go-redis and Jedis.
2. Run your test suite against KiviDB. A command KiviDB lacks returns
   `ERR unknown command`; [ERRORS.md](ERRORS.md) explains every error KiviDB
   adds.
3. Check [COMPATIBILITY.md](COMPATIBILITY.md) for the commands you rely on.
4. Measure with your own workload. The published benchmarks are one
   controlled setup, not a promise.

Something on this page wrong or missing for your setup?
[Open an issue](https://github.com/kividbio/kividb/issues/new/choose).
