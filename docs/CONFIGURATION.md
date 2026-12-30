# Running and configuring KiviDB

- [Running KiviDB](#running-kividb)
- [Listen addresses](#listen-addresses)
- [Protected mode](#protected-mode)
- [Configuration](#configuration)
- [TLS](#tls)
- [Health checks](#health-checks)
- [Logs and errors](#logs-and-errors)
- [Startup update check](#startup-update-check)

## Running KiviDB

```bash
./target/release/kividb                    # listens on port 6380, IPv4 and IPv6
redis-cli -p 6380 PING
```

Any Redis client works; point it at port **6380**. KiviDB listens on **6380**, not Redis's
6379, so the two can run side by side; point your client at that port, or pass
`--port 6379`. By default it listens at every IPv4 address and, where the host has IPv6,
every IPv6 address (`bind * -::*`, as in Redis), with [protected mode](#protected-mode) on.

## Listen addresses

`bind` (`--bind`, or `bind` in the config file) lists the addresses to listen on, separated by
spaces, as in Redis:

```text
bind * -::*              # the default: every IPv4 address, and every IPv6 address if the host has IPv6
bind 127.0.0.1 -::1      # loopback only, over IPv4 and IPv6
bind 10.0.0.5            # one address, IPv4 only
```

- `*` is every IPv4 address (`0.0.0.0`), `::*` every IPv6 address (`::`). An IPv6 address may
  be written in brackets (`[::1]`). At most 16 addresses.
- An address written with a `-` in front is passed over, with one line in the log, when the
  host does not have it or has no IPv6. Without the `-`, an address that cannot be listened on
  stops the server at start-up, with a message that says why.
- Each address has a socket of its own. An IPv6 socket takes IPv6 connections only
  (`IPV6_V6ONLY`), so IPv4 clients come in on the IPv4 address and are shown with their IPv4
  address (`addr=10.0.0.7:51234` in `CLIENT LIST`); IPv6 ones are shown in brackets
  (`addr=[::1]:51234`), as Redis shows them. `bind ::` therefore listens on IPv6 only; list
  `* ::*` for both.
- The plaintext port, the TLS port (`--tls-port`) and the cluster bus port listen at the same
  addresses. `CONFIG SET port` and `CONFIG SET tls-port` move every address together.
- `CONFIG GET bind` answers the list as it was given (`* -::*`). `bind` is set at start-up;
  `CONFIG SET bind` accepts only the value in effect. `CONFIG REWRITE` writes `bind` when one
  was set.
- `--bind a b` and `--bind "a b"` list two addresses, as `bind a b` does in the config file.

[INSTALL.md](INSTALL.md) covers the packages, images and binaries;
[BUILDING.md](BUILDING.md) covers building from source.

## Protected mode

Protected mode is **on by default**, as in Redis. While it is on, **no bind address has been
set** (`--bind` or `bind` in the config file; the default list `* -::*` applies) and the
**`default` user has no password**, only clients on the same machine (loopback: `127.0.0.0/8`
over IPv4, `::1` over IPv6) may connect. Any other client, over IPv4 or IPv6, a link-local
IPv6 address included, receives a `-DENIED` error that explains the options, and is
disconnected.

To accept clients from other machines, do one of these:

- set a password: `--requirepass <password>`, or `ACL SETUSER default ><password>`;
- set a bind address: `--bind <address>`;
- turn protected mode off: `--protected-mode no`, `protected-mode no` in the config file, or
  `CONFIG SET protected-mode no` from a local client.

If you turn it off or bind to a public address, make sure the server cannot be reached from
the internet without a password.

The Docker image runs with protected mode off by default; see
[Docker](INSTALL.md#docker).

## Configuration

KiviDB is configured with command-line flags, or with a Redis-style configuration file
(one directive per line, such as `port 6380` or `appendonly yes`). The file is read from
`/etc/kividb/kividb.conf` if it exists; `--configfile <path>` names another one. A server that
read the default file without `--configfile` naming it logs a warning and refuses
`CONFIG REWRITE`, since other servers on the host may read the same file; a future release will
read a config file only when one is named, as Redis does. The packaged systemd unit passes
`--configfile /etc/kividb/kividb.conf`. A flag given
on the command line wins over the same setting in the file. Run `kividb --help` for the full
list.

Any directive the config file or `CONFIG SET` takes is also taken on the command line in the
form `redis-server` uses, `--<directive> <value>`, so a Compose file, Helm chart or platform
template written for Redis starts KiviDB unchanged:

```bash
kividb --appendonly yes --requirepass s3cret --maxmemory 256mb --maxmemory-policy allkeys-lru
kividb /etc/redis.conf --save "" --loglevel warning     # a config file first, then overrides
```

A directive is read as a config line is, with the same checks: a value that is not valid, or a
name that is not known, stops the server at start-up with a message that names it (and the
closest known name, for a typo). A directive may have several values (`--save 900 1 --save 300
10`), an empty one (`--save ""`), or one that starts with a dash. The first argument, when it
does not start with `-`, is a config file, and `-` as the first or the last argument reads config
text from standard input (so `--dir -` as the last argument is an error, as in Redis). Names are
not case-sensitive, and `--name=value` is taken too, with spaces in the value (`--dir=/my dir`);
`redis-server` does not accept that form. `--bind a b` lists two addresses, as the config
file's `bind a b` does (see [Listen addresses](#listen-addresses)). A directive that KiviDB accepts but
does not act on (`--save 900 1`, `--hz`, `--io-threads`, ...) logs one warning.

The order of precedence, strongest first: a flag of the table below, a directive on the command
line, the config file, the default. A flag wins over the directive for the same setting
whatever their order (`--aof --appendonly no` turns the append-only file on), and no warning
is logged for the directive it overrides. A flag given twice counts once, the last.

| Flag | Default | Description |
|------|---------|-------------|
| `--port` | `6380` | Port to listen on; `0` for none (TLS only, with `--tls-port`) |
| `--bind` | `* -::*` | Addresses to listen on, separated by spaces: `*` every IPv4 address, `::*` every IPv6 address, a `-` in front for one the host may not have (see [Listen addresses](#listen-addresses)). Setting it explicitly turns off [protected mode](#protected-mode) |
| `--protected-mode <yes\|no>` | `yes` | See [Protected mode](#protected-mode) |
| `--enable-debug-command <no\|yes\|local>` | `no` | Who may run `DEBUG`: nobody, any client its ACL user allows, or only clients on loopback; startup only (see below the table) |
| `--threads` | `0` (auto) | Worker threads; auto is the CPUs the process may use minus 2, all of them below 4 (see [Worker threads](#worker-threads)) |
| `--worker-cpu-affinity <off\|auto>` | `off` | `auto` binds each io_uring worker to a CPU of its own when they are as many as the process's CPUs (see [Worker CPU affinity](#worker-cpu-affinity)) |
| `--search-index-threads <auto\|N>` | `auto` | Helper threads that link vectors written to HNSW indexes; startup only (see [Search index threads](#search-index-threads)) |
| `--search-resp3-reply <auto\|redis\|valkey>` | `auto` | The shape of the search commands' replies over RESP3 (see [Search reply shape over RESP3](#search-reply-shape-over-resp3)) |
| `--search-flat-int8 <no\|yes>` | `no` | An int8 first pass in FLAT KNN scans of many candidates, the reply still the exact scan's; `CONFIG SET` takes it (see [FLAT int8 first pass](#flat-int8-first-pass)) |
| `--databases` | `16` | Number of databases |
| `--dir <path>` | start directory | Where `dump.kdb`, `appendonly.aof` and `nodes.conf` live |
| `--aof` | off | Append-only file persistence |
| `--maxmemory <bytes>` | `0` (unlimited) | Memory limit, on what the process has allocated (`used_memory`) less `mem_not_counted_for_evict`. As in Redis, the replicas' output queues are not counted (they are bounded by `repl-replica-max-backlog-bytes`). Unlike Redis, the replication backlog is not counted either (it is bounded by `repl-backlog-size`, 64 MB by default where Redis's is 1 MB, and deleting keys gives none of it back): both are in `mem_not_counted_for_evict`, and in `used_memory`. Nor are writes on their way to the AOF (`mem_aof_buffer`), nor the buffers writes are copied into for the replication hub, whether full or empty: up to a cap of an eighth of `maxmemory`, 64 MB at least (half of `maxmemory` when it is under 128 MB), and besides the cap, for the hub only, the 4 MB of buffer room it has while it keeps up (what it keeps empty for the writes to come is let go of after a second with no writes); past the cap the rest is counted, and writes that find memory over the limit are refused with OOM rather than keys evicted, until the AOF or replication catches up. Those refusals are logged as such, with what is in flight and the cap, and counted in `oom_refused_queues_behind` (`INFO stats`, reset by `CONFIG RESETSTAT`) as well as in `errorstat_OOM`; keys may be left to evict meanwhile. A disk that does not keep up with the AOF while there is no limit can leave far more than the cap queued when a limit is first set: writes are refused until it drains. Scripts and `MULTI`/`EXEC` look at memory once, when they start, as in Redis: one that starts under the limit is not refused for memory part-way, and nothing is evicted while it runs. In all, memory in use can reach `maxmemory` plus the replication backlog (`repl-backlog-size`), plus what is queued for the AOF and replication up to its cap and the hub's 4 MB of buffer room, plus the replicas' queues and what a snapshot being written holds: size a container for that. A replica leaves eviction to its master, as Redis's replicas do (`replica-ignore-maxmemory yes`, which `CONFIG GET` answers; a `no` is kept and changes nothing) |
| `--maxmemory-policy` | `noeviction` | What happens at the limit: `noeviction`, or the `allkeys-*` / `volatile-*` eviction policies (`kividb --help` lists them) |
| `--key-access-tracking <yes\|no>` | `no` | `yes` keeps when each key was last used, and how often, under every `maxmemory-policy`, so that `OBJECT IDLETIME`, `OBJECT FREQ` and `RESTORE ... IDLETIME` work under `noeviction` as in Redis. It costs about 1.8 to 3.3% more instructions on a pipelined `GET` or `SET` (2.0% at the median), about 0.7% unpipelined, and no memory. `no` records only under an LRU, LFU or LRM policy. Changeable with `CONFIG SET` |
| `--disable-thp <yes\|no>` | `yes` | Transparent huge pages off for the process but for the blocks of vector indexes, which ask for them; startup only (see [Resident memory](#resident-memory)) |
| `--allocator-give-back <yes\|no>` | `yes` | Give free memory back to the system once the server is idle (see [Resident memory](#resident-memory)). Changeable with `CONFIG SET` |
| `--loglevel` | `info` | `debug`, `verbose`, `notice` (or `info`), `warning`, `nothing` |
| `--logfile <path>` | standard error | Write the log to a file |
| `--log-format <text\|json>` | `text` | Log line format |
| `--io-model` | `auto` | `auto`, `uring` or `tokio` (io_uring is Linux only) |
| `--requirepass <password>` | none | Password for the `default` user |
| `--aclfile <path>` | none | ACL file to load users from. Not together with `user` lines in the config file |
| `--replicaof <HOST> <PORT>` | none | Replicate from a primary |
| `--replica-announced-port <port>` | server port (the TLS port with `--tls-replication yes` or `--port 0`) | Port announced to the primary via `REPLCONF listening-port` |
| `--replica-announce-ip <addr>` | none | Address announced to the primary via `REPLCONF ip-address`: the primary lists the replica by it in `INFO replication` and `ROLE`. Unset, it lists the address the replica connects from. Changeable with `CONFIG SET` (empty unsets); the primary sees it when the replica next connects |
| `--replica-priority <n>` | `100` | Sentinel promotes the replica of lowest priority first, and never one of `0`. New in 1.2.1: 1.2.0 has no such flag, and ignores the setting in the file |
| `--replica-announced <yes\|no>` | `yes` | Whether Sentinel lists this replica. New in 1.2.1, as above |
| `--slowlog-log-slower-than <us>` | off | Slowlog threshold in microseconds (`0` logs every command) |
| `--slowlog-max-len <n>` | `128` | Slowlog entries kept |
| `--cluster-enabled <yes\|no>` | `no` | Cluster mode: a cluster bus on `<port> + 10000`, topology in `nodes.conf`, gossip, failure detection and failover |
| `--cluster-node-timeout <ms>` | `15000` | Time without a reply before a peer is suspected to have failed |
| `--cluster-announce-client-ipv4 <addr>`, `--cluster-announce-client-ipv6 <addr>` | none | The address clients connected over IPv4 / IPv6 are told to reach this node at, in redirects and `CLUSTER SLOTS`, `SHARDS`, `NODES` and `REPLICAS`, where it is not the one nodes use between themselves (Valkey 8). Unset, a client is told the node's address. Changeable with `CONFIG SET` (empty unsets); the other nodes learn it from this node's next heartbeat |
| `--tls-port <port>` | `0` (off) | TLS listener (TLS builds only); with `--port 0`, the only one |
| `--tls-cert-file`, `--tls-key-file` | none | Server certificate and key (PEM) |
| `--tls-ca-cert-file` | none | CA that client certificates are checked against |
| `--tls-auth-clients <yes\|optional\|no>` | `yes` | Whether clients must present a certificate (only with `--tls-ca-cert-file`) |
| `--tls-auth-clients-allowed-names <names>` | none | Names a client certificate's CN or DNS name must match; `*.` is one label |
| `--update-check <yes\|no>` | `yes` | The [startup update check](#startup-update-check) |
| `--pubsub-backpressure <disconnect\|drop>` | `disconnect` | What happens when a subscribed client hits `client-output-buffer-limit pubsub`; `CONFIG SET` takes it (see [Pub/Sub backpressure](#pubsub-backpressure)) |
| `--lua-connection-affinity <yes\|no>` | `yes` | In a build with Lua, on io_uring: `yes` serves the connections that keep one hash tag (or one key) busy with pipelined scripts, as BullMQ's do, from one worker thread, and spreads the busy tags over the threads. Other connections stay where they are. `CONFIG SET` changes it at any time; `no` leaves every connection on the thread that accepted it. It does nothing in a build without Lua, on Tokio or for connections over TLS. See [Scripts](SCRIPTS.md#connections-of-a-busy-tag). `no`: a connection stays on the thread it was given when it was accepted, and one that has moved goes back at its next script. Changeable with `CONFIG SET`, written by `CONFIG REWRITE` |
| `--lua-parallel-scripts <yes\|tags\|no>` | `yes` | Which scripts run beside other commands, in a build with Lua: `yes` a script whose `KEYS` all carry a hash tag, under its tags' locks, and a script that keeps to `KEYS` none of which has a tag, under those keys' locks; `tags` only the first kind, as 1.2.2 does, and keys without a tag stop being locked (at once, or, if such a script is running at the switch, at the next look of the thread that lets them go, within 15 s); `no` none, every script alone, as in Redis. In a build without Lua there are no scripts: the server starts at `no`, and `yes` or `tags` set at run time make commands take the locks of their keys' tags. `true` and `false` are taken for `yes` and `no`. Changeable with `CONFIG SET`, written by `CONFIG REWRITE`. See [Scripts](SCRIPTS.md) |

`DEBUG` is refused by default from 1.3.0, as in Redis 7 and later: `enable-debug-command`
is `no`, and every client gets Redis's `ERR DEBUG command not allowed ...`. Start the server
with `--enable-debug-command yes` (or `enable-debug-command yes` in the config file) to allow
it to any client whose ACL user may run `DEBUG`, or `local` to allow it only to clients on
loopback (`127.0.0.0/8`, `::1`). Behind a proxy every client has the proxy's address, so
`local` means local to the proxy. The ACL is checked first. Inside `MULTI` the refusal
discards the transaction (`EXEC` answers `EXECABORT`); a script cannot run `DEBUG` whatever
the setting. The setting is read at startup only: `CONFIG GET enable-debug-command` reports
it and `CONFIG SET` refuses it, whatever the value. Up to 1.2.2 it was accepted and ignored,
and `DEBUG` was open to any user whose ACL allowed it. `redis-cli --cluster fix` compares a
key both nodes hold with `DEBUG DIGEST-VALUE`, so it needs `DEBUG` allowed, as with Redis 7.

`maxclients` (default `10000`, in the file or with `CONFIG SET`) counts plaintext and TLS
clients, TLS ones from the start of their handshake. At startup KiviDB raises the soft
open-file limit to `maxclients` plus what it keeps for itself (32 files, or on io_uring 40 and
8 a worker thread) if the hard limit allows; if not, it lowers `maxclients` to fit and logs a
warning. Cluster bus links, a replica's link to its master and files written while saving
are not counted in that; leave room for them in a large cluster.

A connection's read buffer starts at 4 KiB and its reply buffers start empty, so a connection that
has sent nothing holds little more than that. A read buffer grown for a burst goes back to 4 KiB,
with the reply buffers, once sixteen reads in a row have not needed more than 4 KiB of it: a
client whose requests arrive in several small reads, or that sends pipelined bursts between a few
single commands, keeps the size it uses rather than growing it again for each. On the Tokio loop a
quiet connection also gives them back after `query-buffer-idle-resize-after`. On io_uring a read
buffer that has grown stays at its size while a read is pending on it. Suite
`55-idle-connection-memory` under `benchmarks/1.3.0/regressions/` measures what 10,000 idle
connections hold, beside Redis's figure.

Small collections are kept in one block of memory up to Redis's limits, which are set as in
Redis, in the file or with `CONFIG SET`, and reported by `CONFIG GET` and `OBJECT ENCODING`:
`set-max-intset-entries` (512), `set-max-listpack-entries` (128) and `set-max-listpack-value`
(64) for sets; `hash-max-listpack-entries` (512) and `hash-max-listpack-value` (64) for hashes;
`zset-max-listpack-entries` (128) and `zset-max-listpack-value` (64) for sorted sets (a sorted
set of up to that many members, none longer than that many bytes, is one block; past either it
is a table of members and an ordered index of them). The `*-max-ziplist-*` names of the hash and sorted-set
settings are the same settings. A limit goes no higher than what one block holds (128 members
of 64 bytes for sets and sorted sets, 512 fields for hashes): a larger value is taken as that
maximum, `CONFIG GET` reports what was kept, and a warning naming the maximum is logged. `0`
entries keeps new hashes and sorted sets out of blocks. A changed limit applies to a hash at
its next write that sets a field, to a set or a sorted set at its next new member (a changed
score never moves a sorted set); a collection never moves back to a block.
[COMPATIBILITY.md](COMPATIBILITY.md) has the details for each type.

A set past those limits (`OBJECT ENCODING` `hashtable`) is a table of its own: a member of up
to seven bytes (any integer of up to seven digits) lives in the table's slot, and any other is
one block of a pool of slabs kept for collections. A hash past its limits is the same kind of
table, each field and its value side by side in one block of that pool (a value too long for
the pool's largest block in a block of the system allocator). A sorted set past its limits
(`skiplist`) is the same kind of table, each member and its score in one block of that pool,
with an index of the members' order beside it. The table grows and shrinks a few members
at a time with each write, and a resize that the writes leave part-way is finished in the
background, so no write pays for moving every member at once. Active defrag does not move a
set's or a sorted set's members or a hash's fields: their slabs are not among those it empties, and each slab goes back to the
system as soon as its last member or field is removed. A list's chunks are blocks of slabs of the same kind, in size classes of
their own, and so is each element of up to 8 KiB of a list that keeps its elements apart. `INFO memory` reports those slabs (the sets', sorted sets',
hashes' and lists') as `value_slab_pool_bytes`, apart from `value_slab_bytes` (the keyspace's slabs, which defrag
compacts).

### More settings

These are taken in the configuration file and on the command line (`--<name> <value>`), and
most can also be changed at run time with `CONFIG SET`. The ones marked "Start-up only" are
read only at start-up.
[PERSISTENCE.md](PERSISTENCE.md), [SEARCH.md](SEARCH.md), [SCRIPTS.md](SCRIPTS.md) and
[COMPATIBILITY.md](COMPATIBILITY.md) say more about the ones they use.

| Setting | Default | Description |
|---------|---------|-------------|
| `appendfsync <always\|everysec\|no>` | `everysec` | When the append-only file is synced: `always` before the reply to each write, `everysec` once a second. `no` syncs once a second as well, and logs a warning |
| `aof-rewrite-percentage`, `aof-rewrite-min-size` | `100`, 64 MB | The AOF is rewritten once it has grown by that percentage past its size after the last rewrite, and is at least that size; `0` percent never rewrites on its own. `auto-aof-rewrite-percentage` and `auto-aof-rewrite-min-size` are the same settings |
| `aof-preamble <yes\|no>` | `yes` | A rewritten AOF starts with an image of the dataset, so that a restart loads it at snapshot speed and replays only what came after; `no` writes a plain command log. `true` and `false` are taken too, and `--aof-preamble` takes the same words. `aof-use-rdb-preamble` is the same setting. Start-up only |
| `backupdirname`, `backup-sealed-ttl`, `preload-file` | `backupdir`, `0`, none | Where `BACKUP START` writes, how many seconds a sealed backup is kept (`0` until `BACKUP CLEANUP`), and a file or backup to load at start-up instead of `dump.kdb` and `appendonly.aof` (`aof:<manifest>` or `rdb:<file>`). `backupdirname` and `preload-file` are start-up only; see [PERSISTENCE.md](PERSISTENCE.md) |
| `hll-write-format <legacy\|redis>` | `legacy` | The format new HyperLogLogs are written in: KiviDB's own, or Redis's, which Redis reads (see [COMPATIBILITY.md](COMPATIBILITY.md)) |
| `maxmemory-samples` | `5` | How many keys are looked at to choose the one to evict, from 1 to 64 |
| `lfu-log-factor`, `lfu-decay-time` | `10`, `1` | For the LFU policies: how slowly a key's use count grows, and the minutes for it to fall by one (`0`: it never falls) |
| `notify-keyspace-events` | empty (off) | The keyspace notification events to publish, as in Redis |
| `tracking-table-max-keys` | `1000000` | The most keys client-side caching tracks; `0` is no limit. `CONFIG SET` changes the limit of the table in use |
| `client-query-buffer-limit` | `1gb` | A client that holds more unread input than this is closed, with no error reply (logged, and counted in `client_query_buffer_limit_disconnections` of `INFO stats`); from 1 MB up. As in Redis, what counts is the argument still arriving and the arguments a `MULTI` has queued: a pipeline, or a request of many arguments, can come to more. For a client that waits, all it has sent meanwhile counts. The link from a master is not held to it, and the source of a slot import is held to 1 GB instead, or to the limit if it is higher |
| `busy-reply-threshold` | `5000` | Milliseconds a script may run before the server answers `BUSY` to other clients, in a build with Lua; `lua-time-limit` is the same setting. See [Scripts](SCRIPTS.md) |
| `latency-monitor-threshold` | `0` | Milliseconds above which an event is recorded by `LATENCY`; `0` is off |
| `latency-tracking-info-percentiles` | `50 99 99.9` | The percentiles `INFO latencystats` reports |
| `slowlog-entry-max-argc`, `slowlog-entry-max-string-len` | `32`, `128` | Arguments kept for a slowlog entry, and bytes kept of each |
| `client-output-buffer-limit <class> <hard> <soft> <seconds>` | `normal 0 0 0`, `pubsub 32mb 8mb 60`, `replica 256mb 0 0` | How much may wait to be written to a client before it is disconnected, by class (`normal`, `pubsub`, `replica` or `slave`): at once at the hard limit, or after the soft limit has been held for the seconds; `0` turns a limit off. The replica class's hard limit is `repl-replica-max-backlog-bytes`. See [COMPATIBILITY.md](COMPATIBILITY.md) |
| `acllog-max-len` | `128` | Entries `ACL LOG` keeps; `0` keeps none |
| `stream-idmp-duration`, `stream-idmp-maxsize` | `100`, `100` | The seconds an `XADD ... IDMP` producer and id are remembered, and the ids kept for each producer, for a stream that sets neither |
| `stream-node-max-entries`, `stream-node-max-bytes` | `100`, `4096` | What decides how many entries an approximate trim (`~`) keeps, as in Redis's stream nodes (`stream-node-max-bytes` `0`: no byte limit) |
| `ts-duplicate-policy` | `last` | The duplicate policy of a series made without one: `block`, `first`, `last`, `min`, `max` or `sum` |
| `bf-error-rate`, `bf-initial-size`, `bf-expansion-factor` | `0.01`, `100`, `2` | What `BF.RESERVE` and a `BF.ADD` that makes a filter use when the call names none |
| `bloom-max-filter-bytes` | 512 MiB | The most a Bloom filter may take, up to 1 TiB (see [COMPATIBILITY.md](COMPATIBILITY.md)) |
| `cf-bucket-size`, `cf-initial-size`, `cf-expansion-factor`, `cf-max-iterations`, `cf-max-expansions` | `2`, `1024`, `1`, `20`, `32` | What `CF.RESERVE` and a `CF.ADD` that makes a filter use when the call names none |
| `array-slice-size`, `array-sparse-kmax`, `array-sparse-kmin` | `4096`, `10`, `5` | The array type's slice size (a power of two from 256 to 65536) and the bounds for sparse slices (0 to 256; `array-sparse-kmax 0` turns sparse slices off) |
| `search-timeout`, `search-on-timeout`, `search-default-dialect`, `search-min-stem-len` | `0`, `return`, `1`, `4` | The same values as `FT.CONFIG` `TIMEOUT`, `ON_TIMEOUT`, `DEFAULT_DIALECT` and `MINSTEMLEN`, under Redis 8's names (`search-on-timeout`: `return`, `fail` or `return-strict`; `search-min-stem-len` from 2). See [SEARCH.md](SEARCH.md) |
| `masterauth`, `masteruser` | none | The password and ACL user a replica presents to its master; `primaryauth` and `primaryuser` are the same settings. `masterauth` is needed when the master has `requirepass` or ACL users |
| `repl-timeout` | `60` | Seconds without a byte from the master before a replica takes the link to be down and reconnects; it also bounds each step of the handshake. While a master makes the snapshot of a full sync it sends the replica an empty line every second, which counts as a byte: from 1.4 on, to replicas of 1.4 on |
| `shutdown-timeout` | `10` | Seconds a master that is shutting down waits for its replicas to acknowledge the end of its write stream before it saves and exits; `0` does not wait, and neither does `SHUTDOWN NOW` or `NOSAVE` |
| `min-replicas-to-write`, `min-replicas-max-lag` | `0`, `10` | Writes are refused with `NOREPLICAS` while fewer than that many replicas have acknowledged within that many seconds; `0` is off. `min-slaves-to-write` and `min-slaves-max-lag` are the same settings |
| `repl-ping-replica-period` | `10` | Seconds between the PINGs a master writes into the replication stream |
| `repl-backlog-ttl` | `3600` | Seconds a master with no replicas keeps its replication backlog before it frees it and takes a new replication ID: a replica that comes back later takes a full copy. `0` keeps it |
| `repl-diskless-load` | `disabled` | `disabled`, `flushdb` and `on-empty-db` drop the replica's data before a full sync loads; `swapdb` keeps serving it until the new data is loaded (memory for two datasets) |
| `repl-replica-max-backlog-bytes`, `repl-replica-sync-max-backlog-bytes` | 256 MiB, 1 GiB | The most a master queues for one replica that is not keeping up, and for one that is loading a full sync. A replica past it is disconnected and must sync again. `0` is no limit. The result of a `SORT ... STORE` reaches a replica as one `RPUSH` of all its elements: a very large one counts towards this limit, and towards `repl-backlog-size`, by its size. `CONFIG SET` |
| `replica-full-sync-guard`, `replica-full-sync-guard-ratio` | `empty`, `50` | What a replica does when a full sync would replace its data with less: `off` accepts it, `empty` refuses a master with no keys while the replica holds some, `shrink` also refuses one with fewer than the ratio's percent of the replica's keys. A refused sync keeps the data and is tried again. `CONFIG SET` |
| `replica-announce-port` | server port | Same as `--replica-announced-port`; `slave-announce-port` is the same setting. Start-up only |
| `cluster-config-file` | `nodes.conf` | Where the cluster's topology is kept. Start-up only |
| `cluster-port` | `0` (`port` + 10000) | The port of the cluster bus. Start-up only |
| `cluster-announce-ip`, `cluster-announce-hostname` | none | The address and the hostname this node tells the other nodes. The hostname holds letters, digits, `-` and `.` |
| `cluster-announce-port`, `cluster-announce-client-port`, `cluster-announce-bus-port` | `0` | The client port announced to the cluster (`0`: `port`), the port clients are told to reach this node on where it differs from the one nodes use (`0`: the client port; `CONFIG SET`), and the bus port announced (`0`: `port` + 10000) |
| `cluster-preferred-endpoint-type <ip\|hostname\|unknown-endpoint>` | `ip` | What clients are told to connect to in `MOVED`, `ASK` and the topology replies |
| `cluster-bus-secret` | none | A secret every node shares: a node that connects to another's bus port proves that it knows it before anything it says is read, and the secret is never sent. Set it on every node or none. Start-up only |
| `cluster-bus-port-protected-mode <yes\|no>` | `no` | `yes` refuses to start a cluster node without `cluster-bus-secret`; `no` starts and logs a warning. Start-up only |
| `cluster-require-full-coverage <yes\|no>` | `yes` | Keyed commands are refused while a hash slot has no owner or its owner has failed |
| `cluster-replica-validity-factor` | `10` | A replica whose link to its master has been down for more than that many node timeouts (plus `repl-ping-replica-period`) does not stand for election; `0` always stands |
| `cluster-slot-migration-handoff-max-lag-bytes` | `1048576` | In an atomic slot migration, the source pauses writes and hands the slots over once it has less than this many bytes of its write stream left to send |
| `cluster-slot-migration-write-pause-timeout` | `10000` | In an atomic slot migration, the milliseconds the source waits, writes paused, for the destination's answer to the takeover before it asks whether the destination took the slots |

Some of Redis's directives are accepted so that a `redis.conf` carried over starts, and have no
effect: `daemonize yes` (KiviDB runs in the foreground), `pidfile` and `unixsocket` with a value,
a `save` schedule (use `appendonly yes` or `BGSAVE`), `replica-read-only no` (a replica is always
read-only), `aof-load-truncated no` (a truncated append-only file is always loaded),
`activerehashing`, `hz`, `io-threads` and `maxmemory-clients` (kept for `CONFIG GET`, and no
client is evicted for it). Each logs one warning. `dbfilename` and `appendfilename` accept only
`dump.kdb` (or `dump.rdb`) and `appendonly.aof`, which are the names KiviDB uses.

### Idle clients, keepalive and stale replicas

These three are Redis's, and behave as in Redis 8.10, in the file, on the command line (`--timeout 300`) or with `CONFIG SET`,
reported by `CONFIG GET` and written by `CONFIG REWRITE`:

- `timeout <seconds>` (default `0`, off): a client that has sent nothing for longer is closed,
  as `CLIENT KILL` closes it. Checked once a second, so a client is closed within about a second
  of going past it. Not a replica's link, nor a replica's link to its master, nor a `MONITOR`,
  nor a client blocked in a command (`BLPOP`, `XREAD BLOCK`, `WAIT`, ...) or subscribed to a
  channel or pattern (RESP2 or RESP3); nor one in the middle of a command, which has `timeout`
  from the end of it. A client in a transaction, or watching keys, is closed like any other, and
  its transaction does not run. A `CONFIG SET` applies to the clients already connected.
- `tcp-keepalive <seconds>` (default `300`; `0` turns it off): TCP keepalive on each client
  connection accepted, so that a client that has gone without closing its connection (a host
  that crashed, a NAT or load balancer that dropped the flow) is found by the kernel and its
  connection closed. The first probe follows that many seconds of silence; on Linux, macOS and
  FreeBSD the next ones a third of that apart, and the connection is given up after three
  unanswered. As in Redis, a `CONFIG SET` applies to the connections accepted after it; those
  already open keep what they were given.
- `replica-serve-stale-data <yes|no>` (default `yes`; `slave-serve-stale-data` is the same
  setting): with `no`, a replica whose link to its master is not up (`master_link_status:down`
  in `INFO replication`, also while it connects to its master) answers
  `-MASTERDOWN Link with MASTER is down and replica-serve-stale-data is set to 'no'.` instead of
  the data it holds. The commands Redis answers then are answered: `INFO`, `REPLICAOF`, `AUTH`,
  `HELLO`, `CONFIG`, `CLIENT`, `COMMAND`, `ACL`, `ECHO`, `TIME`, `ROLE`, `SELECT`, `SLOWLOG`,
  `LATENCY`, `SHUTDOWN`, `MULTI`, `WATCH`, the pub/sub commands, and the others the Redis
  command table flags `stale`. `PING`, `DBSIZE`, `WAIT` and the scripting commands are not. A
  write is answered `-READONLY` first, as in Redis. Inside `MULTI` a command is refused as it is
  queued, and `EXEC` answers `EXECABORT`; an `EXEC` whose queue holds a refused command once the
  link is down is refused whole, with `EXECABORT Transaction discarded because of: MASTERDOWN
  ...`. Once the link is up, or after `REPLICAOF NO ONE`, the replica answers normally; with
  `yes` it answers from what it holds. On a master, and on a replica with `yes`, it costs a
  command nothing.

### ACL users in the config file

The config file takes `user <name> <rule>...` lines, as Redis's does: each
is read as a line of an ACL file (the rules of `ACL SETUSER`, a quoted word
read with `\"`, `\\` and `\xHH`), and defines that user at startup. A
`user default` line wins over `requirepass`. With no `aclfile` set,
`CONFIG REWRITE` writes one such line for each user, `default` first, the
passwords as `#<sha256>` hashes, and `requirepass` beside it as it is set;
the default user has a line only when it is not the user `requirepass`
gives by itself. A file with `user` lines is read by 1.3.0 and later.
`user` lines and `aclfile` together are refused at startup; with an
`aclfile`, `ACL SAVE` writes the users there. `CONFIG GET` lists no users.

```
requirepass change-me
user default on #<sha256 of change-me> ~* &* +@all
user reader on >reader-password ~cache:* +@read
```

### Active defrag

Keys' entries, and string values kept apart from them, whose block (header included) is at
most 2 KiB live in 64 KiB slabs of one block size each, and those of up to 26,208 bytes in
1 MiB slabs, whose block sizes are at most 2.5 % apart and each a slab's size over a count of
blocks, 4,096 among them (a value of 4,088 bytes takes a block of 4,096, one of 4,100 a block of 4,192); a larger
value is the system allocator's. `used_memory`, `maxmemory` and `MEMORY USAGE` count a value at its block's
size: up to 2.5 % over the value from 2 KiB to 26 KB. A slab nobody is filling is used for new blocks again once a quarter of it is free
(a 1 MiB slab, once a sixteenth is);
until then its free blocks are memory the process holds.

**Room an `APPEND` keeps.** A string of the system allocator's (a block over 26,208 bytes)
that `APPEND` grows gets room for the next appends: a quarter of its length more, at most
16 MiB, and none past 512 MiB. The appends after it are written into that room, in place,
and one that finds no room left grows the block with `realloc` by a quarter again (the
allocator can often extend a large block where it is, or remap its pages, rather than copy it), so
a string built by many small appends costs about the same a call whatever its length. That
room is allocated memory: `used_memory`, `maxmemory` and `MEMORY USAGE` count it, at most a
fifth of the block (25 % of the string's length, 16 MiB at most); pages of it not yet written
are usually address space only, not RSS. Nothing else sees it: replies, `STRLEN`, `DUMP`,
`DEBUG DIGEST-VALUE`, snapshots, the AOF and replication all use the string's length, and a
string loaded from a snapshot, an AOF or a replica's full sync has none. A `COPY` shares the
block, room included, with the new key; the next write to either key copies it, an `APPEND` into
a block with room and any other write at the string's exact length. A string that stops
being appended to keeps its room until it is written again: a `SET` of another length gives
it back, and active defrag does not move such blocks (they are not in the slabs). A string up to
26,208 bytes gets no room beyond its block's size: appends move it from one block size to the
next, at most 2.5 % apart, copying at most 26 KB. A string held elsewhere (shared with another
key since a `COPY`, being read by a `GETEX` or `DUMP`, or captured by a `BGSAVE`, an AOF rewrite
or a replica's full sync) is copied once by the next `APPEND`, into a block with that room, and
the holder keeps the bytes from before.

Active defrag (`activedefrag`, on by
default) moves values out of the sparsest slabs so that they empty and their pages go back to
the system: the slabs a quarter free and more, and the full ones with at least
`active-defrag-full-slab-free-percent` of their blocks free. What it moves goes into the room
of the other slabs of its size first, and only then into new slabs. It runs on a thread of its
own and lets go of a shard between batches, so a command waits for at most one batch of moves.
Every pass uses at most `active-defrag-cycle-max` per cent of one core, resting after every
100 us of work, except that the pass started right after a delete on a quiet server runs without
rests until a command arrives (from then on it rests until 20 ms pass with no command, and
throughout a snapshot, an AOF rewrite, a backup or a client pause).

A pass starts when either of two triggers is met, and stops when the waste is under half of
both:

| setting | default | |
|---|---|---|
| `active-defrag-threshold-lower` | `20` | the slabs hold this many per cent more than the values in them ... |
| `active-defrag-ignore-bytes` | `64mb` | ... and that is more than this many bytes (both as in Redis) |
| `active-defrag-slab-waste-percent` | `10` | or the free room inside the slabs is more than this many per cent of them ... (`0` turns this trigger off) |
| `active-defrag-slab-waste-bytes` | `16mb` | ... and more than this many bytes |
| `active-defrag-full-slab-free-percent` | `12` | a full slab is emptied when at least this many per cent of its blocks are free (`0` or `100`: full slabs are left alone) |
| `active-defrag-cycle-max` | `10` | the most of one core a pass uses, a percentage (all but the pass started right after a delete on a quiet server, which runs without rests until a command arrives) |

The slab-waste trigger counts free blocks only: the end of a slab that no block fits in (1,120
bytes of a slab of 1,952-byte blocks) is no room any pass gets back.

No pass starts until the bytes of the blocks in the slabs have changed by less than a 32nd of
the slabs each second for 5 seconds in a row (a large delete, or its refill: the writes take
the free room themselves), and a round that sees such a change while it runs (it looks every
10 ms, or every 20 times as long as its last look took, if longer) ends there, with its pass; the next pass then waits for 5 calm seconds again.
After a delete that the writes have not filled again (what is in the slabs has not grown back by
a 32nd of them), a pass does not wait for the 5 calm seconds: it starts at the second look in a
row that finds the server quiet (the thread looks every 100 ms while a delete waits for that):
fewer than 10 commands since the look before, nothing waiting to be freed in the background, no
client pause in progress, and what is in the slabs fallen by less than a 320th of them since the
look before. While commands keep coming, the 5 calm seconds apply. Once such a pass is cut short,
the next one waits for the 5 calm seconds again. The defrag thread's own slabs count block by
block in these bytes, so the values a pass moves look like neither a delete nor a refill. In the
1.3.0 benchmark suite `03-give-back` (300,000 strings of 32 to 4,096 bytes and 50 hashes, about
half the strings deleted, a quarter rewritten and half the hashes deleted, on an Azure D4s_v5),
RSS 1.5 s after the last command is 379-382 MiB, from 686 MiB loaded. A round
moves values out of a set of slabs in one look through the keys; what it puts in new slabs is
held twice until the round ends, so a round takes at most a 128th of the slabs' size in new
slabs (at least 1 MiB), or what is left below the most the slabs have taken before, up to an
eighth (that mark comes down when the slabs fall under half of it, after a `FLUSHALL` for
example): in the recorded runs the peak during a churn is 1.2-2.1 % above the same churn with
active defrag off. While a snapshot (`BGSAVE`), an AOF rewrite or a backup is being written,
the slab-waste trigger waits (the values a snapshot holds cannot move, and the old values of
what is written meanwhile are freed when it ends); the ratio trigger does not, so a server
that saves all the time is still compacted. A pass that the slab-waste trigger started and
that got little back (the slabs it emptied, less the new ones it took, under one in 32 of
those it emptied), or that a delete cut short, keeps that trigger off for 10 seconds, then
twice as long each time in a row, up to a minute. All of these change at run time with
`CONFIG SET`.

`INFO memory` shows the slabs (`value_slab_bytes`), the values in them
(`value_slab_live_bytes`), the free blocks of the full slabs (`value_slab_full_free_bytes`), and
active defrag's work: `active_defrag_running`, `active_defrag_hits` (values moved),
`active_defrag_misses` (values left where they were because something else held them, such as a
snapshot being written), `active_defrag_passes`, `active_defrag_slabs_emptied` and
`active_defrag_last_pass_ms` (how long the last pass took). `CONFIG RESETSTAT` sets the counts
to 0.

Persistence (snapshots and the AOF) is described in [PERSISTENCE.md](PERSISTENCE.md),
including when a write is acknowledged under `appendfsync` and `aof-ack-after-write`, on a
master and on a replica: a replica with `appendfsync always` or `aof-ack-after-write yes`
acknowledges an offset to its master (what `WAIT` counts) once its AOF holds the records up to
it, synced under `always`; with `aof-ack-after-write no` and `everysec` or `no`, once it has
applied them ([A replica's acknowledgement](PERSISTENCE.md#a-replicas-acknowledgement)). Also
`rdbcompression` (default `no`; `yes` writes snapshots compressed, which 1.2 cannot read) and the
`kividb kdb-decompress <in> <out>` and `kividb kdb-compress <in> <out>` tools, which convert a
snapshot between the compressed form and the plain one KiviDB 1.2 reads (refusing an input the
server would not load, and an existing output unless `--force` is given).

### Resident memory

`used_memory` is what the server has allocated, a slab block at its block's size; RSS
(`used_memory_rss`, and `mem_fragmentation_ratio`, RSS over `used_memory`) is what the
process holds. RSS holds besides the binary's own pages (about 15 MB), the threads' stacks,
the free room of the slabs, and free memory the allocator keeps.

**Transparent huge pages** are off by default for all of the process's memory but the blocks
of vector indexes, which ask for them (`disable-thp yes`). A huge page is two MiB resident
whole as soon as one byte of it is touched, however little of it is in use, and a host whose
`/sys/kernel/mm/transparent_hugepage/enabled` is `always` backs every mapping so. The value
slabs ask for no huge pages, and mimalloc, the allocator of the builds with Lua, is built not to
ask for them for its memory. The blocks of a FLAT or HNSW index do ask: a block of 2 MiB or
more asks (`MADV_HUGEPAGE`) when it is allocated, and smaller blocks, past the first few of an
index, are cut from chunks of whole huge pages, each of which is collapsed (`MADV_COLLAPSE`)
once the blocks over it are all in use. A KNN reads vectors from all over these blocks, and in
4 KiB pages nearly every vector costs a page-table walk: filtered FLAT KNN of 1536-dimension
vectors (`benchmarks/1.3.0/regressions` suite 51, `big` rows) answers 17-21 % more queries a
second with them than with huge pages off for the whole process. A block of 2 MiB or more that
is only partly filled can be resident in full, so an index with few vectors of many dimensions
can hold up to about 2 MiB more resident memory than in 4 KiB pages; the block is counted in
`used_memory` at its size.

How the server does this depends on the kernel:

- Linux 6.18 and later: `PR_SET_THP_DISABLE` with `PR_THP_DISABLE_EXCEPT_ADVISED`, whatever
  the host's setting. Huge pages are then given only to the ranges that ask for them.
- An older kernel, on a host that gives huge pages only to memory that asks (`madvise`, which
  is Ubuntu's default, or `never`; and no page size under `hugepages-<size>kB/enabled` set to
  `always`): nothing is set, which comes to the same.
- An older kernel, on a host that gives huge pages to memory that does not ask (`always`, which
  some distributions ship, or a page size set to `always`), or whose settings cannot be read:
  huge pages are off for the whole process, the vector index blocks included.

The server logs at startup which of these it took, and why. The host's setting is read at
startup only: on a kernel before 6.18, a host switched to `always` after the server started
gives its heap huge pages until the server is restarted. An operator who asks the allocator
for huge pages (`GLIBC_TUNABLES=glibc.malloc.hugetlb=1` on the default build,
`MIMALLOC_LARGE_OS_PAGES=1` on the builds with Lua) gets them for the heap too, except where
the whole process has them off.

`disable-thp no` leaves the host's setting in effect. It is read at startup only:
`CONFIG GET disable-thp` shows it, and `CONFIG SET` to another value is refused as immutable.

**The arrays of large collections** go back to the system as soon as they are freed. A large
hash, set or sorted set (`OBJECT ENCODING` `hashtable` or `skiplist`) keeps its elements in a
table: an array of slots, and overflow groups in chunks of up to 64 KiB. An array or chunk of
64 KiB or more is a memory mapping of its own, with no transparent huge pages, unmapped when
it is freed, on whichever thread frees it, on both builds and whatever the allocator's
settings. The array reaches 64 KiB at the collection's 3,137th element and keeps that size
until the collection is under an eighth full, below 896 elements; a resize then frees it.
Deleting the key frees all of them. `used_memory` counts each at its size.

Smaller arrays and chunks come from the allocator, and so do new ones while 16,384 are mapped
(a quarter of the kernel's default `vm.max_map_count`), until mapped ones are freed. glibc
maps a block of 128 KiB or more itself, and freeing one raises that size (up to 32 MiB); a
smaller block comes from the heap of the thread that allocates it, and once freed stays there
as free memory, which `malloc_trim` does not hand back from a thread's heap. mimalloc keeps a
block freed on another thread (a deleted key is freed on `lazyfree`'s) with the heap of the
thread that allocated it.

If the kernel refuses to unmap a block (taking out part of a merged mapping needs one more
mapping, which `vm.max_map_count` can refuse), its pages are released with `MADV_DONTNEED` and
the empty mapping is kept: it leaves `used_memory` and keeps its place among the 16,384. A
warning is logged the first time. `INFO memory` reports `mem_tables_mapped_blocks` (mappings
held, kept ones included), `mem_tables_mapped_bytes` (bytes of the mapped arrays and chunks in
use) and `mem_tables_mapped_kept` (mappings kept after a refused unmap).

Anonymous memory (`RssAnon`) above an idle server's, 1.5 s and 15 s after the command, measured
on a `Standard_D4s_v5` with `--threads 2`, default build (build with Lua): `HDEL` of every
field of a 1,000,000-field hash 0.4 MiB (0.5), of a 10,000,000-field hash 0.6 MiB (0.6), `DEL`
of a 3,000,000-field hash 0.4 MiB (0.6).

**The slabs' free room** goes back to the system through active defrag (see above): an empty
slab's pages at once, and the free blocks inside slabs that still hold values once a pass has
moved those values out. After a delete on a quiet server that is within about a second of the
last command; under writes, after 5 seconds without a large delete or refill.

**Free memory** goes back to the system with `allocator-give-back` (on by default). On the
default build (glibc) a thread trims the allocator once the server is idle, after a large fall
in what is allocated or once RSS has drifted far above it; `MEMORY PURGE` trims at once. On the
builds with Lua, mimalloc keeps a heap for each thread and gives a heap's free pages back
shortly after they were freed, but only when that thread next calls into it, so a worker that
has gone quiet keeps what it freed last (on io_uring a connection stays on one worker, so a
worker can be quiet while others serve). So once the server has been busy (1,000 commands and
new connections a second or more) and the rate has then stayed under that for two seconds,
every worker thread hands its heap's free pages back once, on its own thread: the buffers of
many connections that have just closed, for example. It does so when RSS is then above what is
allocated by 16 MiB and a sixteenth of it, past what the last hand-back left (the same test as
for a trim after a drift), and by no more than 256 MiB. A worker returning pages is held about
0.1 ms for each MiB it returns, about 25 ms at the 256 MiB cap; a gap past the cap stays until
a `MEMORY PURGE`. That is once for each busy period,
whether the server then goes idle or goes on at a lower rate; a server that never reaches
1,000 a second does not hand back this way. Nothing is added to the path of a command.
`allocator-give-back no` turns it off.
`MEMORY PURGE` has every worker hand back at once, whatever the gap. `allocator_trims` in `INFO memory` counts
the trims, and on the builds with Lua the times the workers were told to hand back.

### Worker threads

Commands run on the worker threads, every worker serving its own share of the connections.
`--threads N` starts exactly `N`. `--threads 0`, the default, starts the CPUs the process
may actually run on minus 2, and all of them where it may use fewer than 4: 1 on 1 CPU, 2 on 2,
3 on 3, 2 on 4, 4 on 6, 6 on 8, 14 on 16, 30 on 32. The
CPUs counted are the CPUs online, cut down to the process's affinity mask (`taskset`, a cpuset,
Docker's `--cpuset-cpus`, the Kubernetes static CPU manager) and to its cgroup CPU quota
(Docker's `--cpus`, a Kubernetes CPU limit; a fraction is rounded down, so `--cpus 1.5` is
1 CPU and one worker), and never fewer than one. A container limited to 4 CPUs on a 64-CPU host
starts 2. The startup banner says how the number was chosen:

```
  * CPUs           : 8 online, 4 available (a cgroup CPU quota of 4 CPUs)
  * Worker threads : 2 (auto: the available CPUs minus 2, all of them below 4)
```

The server's other threads (the AOF writer, the replication hub, expiry, a background save,
the accept and timer threads) run beside the workers; none is given a CPU of its own, and the
CPUs the workers leave are what they, the application and the load generator use.

On a server that has its machine to itself the count matters a good deal. On a `c7gn.metal`
confined to 32 cores (memtier_benchmark from a second `c7gn.metal`, 300 connections at pipeline
16, 10 million keys of 100 bytes), 16 workers (half the CPUs) served `GET` at 13.16M operations
a second against 21.45M with `--threads 32` (p99 0.531 ms against 0.363 ms), and `SET` at
10.91M against 18.34M (0.627 ms against 0.451 ms); with no pipelining (1,200 connections),
`GET` 2.76M against 3.17M and `SET` 2.85M against 3.30M. A query that works a CPU for its whole run, a vector search above all, is
answered by the worker of its connection, so with more connections searching at once than
workers the count of workers is the ceiling. Measured on a 32-vCPU `Standard_D32ps_v5` the
server has to itself (client on a `Standard_D16ps_v5`, KNN search over an HNSW index,
100 connections, queries per second), what a lower count costs:

| Dataset | 16 workers (half the CPUs) | 32 workers (`--threads 32`) |
|---|---:|---:|
| h-and-m, ef 128 | 3,097 | 4,553 |
| dbpedia-100K, ef 128 | 7,529 | 10,239 |
| glove-25, ef 64 | 28,702 | 51,579 |
| glove-25, ef 128 | 27,007 | 49,579 |

With 16 connections the two counts answer the same number of queries (within 3%), and the
time to load the vectors is the same with either. On the same `Standard_D32ps_v5`, 100
connections on 16 workers got 0.71-0.80x of 1.2.2's queries a second (30 workers
there), and 1.02-1.48x with `--threads 32`.

A server that shares a small machine with its load generator or its application, at a
moderate load, can do better with fewer workers. Measured on a `Standard_D8s_v5` with the
server on 4, 6 and 8 vCPUs, across 14 workloads, against the best count of each workload:

| count | worst loss | average loss | workloads within 3% of the best |
|---|---:|---:|---:|
| the CPUs minus 2, all of them below 4 (the default) | 26.2% | 4.8% | 10 of 14 |
| half the CPUs, rounded up | 6.3% | 1.3% | 13 of 14 |
| one per CPU | 37.9% | 8.2% | 9 of 14 |

So the default serves a machine of its own best, and on a machine the server shares, set
`--threads` to half the CPUs (`--threads 2` on 4 CPUs, `--threads 4` on 8) when the load is
moderate and the p99 matters more than the last of the throughput. On 2 dedicated CPUs one
worker served 78-85% of the best count's throughput on `GET` (50 connections) and 84% on
`SET` pipelined 16, and had a p99 of 64.5 ms against 3.2 ms with two workers on tokio (500
connections), which is why auto starts 2 on 2 CPUs.
[PERFORMANCE.md](PERFORMANCE.md#worker-threads) has the numbers.

`--threads N` starts exactly `N`, whatever the CPUs: give it a count when the server shares
its machine, or to use every CPU on a machine it has to itself.

A Kubernetes pod with a CPU request but no CPU limit has no quota, so the server sees every CPU
of the node: give it a limit, or `--threads`.

### Search reply shape over RESP3

`--search-resp3-reply` (`search-resp3-reply` in the configuration file; `CONFIG GET` and
`CONFIG SET` take it, and it applies to connections that are already open) is the shape of
the replies of `FT.SEARCH`, `FT.AGGREGATE` (and its cursor), `FT.HYBRID`, `FT.INFO` and
`FT._LIST` to a connection that has sent `HELLO 3`:

| Value | Reply over RESP3 |
|-------|------------------|
| `auto` (default) | Redis 8's, a map, except to a client that named itself valkey-glide with `CLIENT SETINFO LIB-NAME`: valkey-search's |
| `redis` | Redis 8's for every connection |
| `valkey` | valkey-search's for every connection |

In Redis 8's reply the names that are fixed (`attributes`, `format`, `results`, `id`, `score`,
`payload`, `sortkey`, `extra_attributes`, `values`, `total_results`, `warning`, and the value
`STRING` of `FT.SEARCH` and `FT.AGGREGATE`; the names of `FT.HYBRID`, `FT.PROFILE` and
`FT.CONFIG GET`) are simple strings, as Redis writes them. A document's key, its field names and
values, and the values of a `GROUPBY` row are bulk strings. `FT._LIST` answers a set of simple
strings, `FT.TAGVALS` a set and `FT.SYNDUMP` a map of each term to its groups, as Redis does.

valkey-search answers a RESP3 connection with the arrays it answers RESP2 with, and
valkey-glide converts that reply itself: it reads `[total, key, [field, value, ...], ...]` and
refuses a map. In the valkey shape, then, `FT.SEARCH`, `FT.AGGREGATE`, `FT.CURSOR READ`,
`FT._LIST` and `FT.INFO` are the RESP2 layout on a RESP3 connection:

- `FT.SEARCH`: the count, then each key and its fields as a flat array (a key alone with
  `NOCONTENT`). The count is an integer; values, scores and distances are bulk strings, a vector
  blob included.
- `FT.AGGREGATE` and `FT.CURSOR READ` (`[rows, cursor]`): the count, then each row as a flat array
  whose names are simple strings.
- `FT._LIST`: an array of simple strings.
- `FT.INFO`: a flat array with a simple string for each name, in every list in it, and without the
  `fields` list of strings that the Redis shape keeps for older readers. Its fields are KiviDB's,
  not valkey-search's.

`FT.HYBRID` is not RESP2's layout (RESP2 gets Redis 8's reply, as a flat list of `total_results`,
`results`, `warnings` and `execution_time`). In the valkey shape it is valkey-search's: the count,
then each row as a flat array whose names are simple strings, a row being `__key` and `__score`
or the fields `LOAD`ed. `warnings` and `execution_time` are not in it.

Not in the valkey layout either, because valkey-search has no equivalent: the warning that a
query cut short by `ON_TIMEOUT` carries in RESP3's `warning` (the client gets the partial result
with no signal, as over RESP2). A `WITHSCORES` on a KNN query gives each document's distance as
its score, as Redis does; valkey-search gives `0`.

`FT.INFO` lists a vector field's `dimensions`, `distance_metric`, `data_type` and `algorithm` in an
`index` list in the valkey shape, as valkey-search does (Open WebUI reads the dimensions from there).

valkey-search 1.2 has no `FT.PROFILE`. In the valkey shape it is the array valkey-glide converts: the
search's reply in that shape, then a flat list of simple-string names and numbers (`parse.time`,
`total.time` in milliseconds, `all.count`). `FT.SPELLCHECK`, `FT.CONFIG GET`, `FT.TAGVALS`, the alias
list and every other search command keep the Redis shape in every mode.

The text of the error for an index that does not exist follows the same setting, on RESP2 and RESP3:
in the valkey shape (`valkey`, or `auto` and a GLIDE client) it is valkey-search's, `Index with name
'<name>' not found in database <n>`, for every `FT.*` command that takes an index name; otherwise it is
Redis 8.10's, `SEARCH_INDEX_NOT_FOUND Index not found: <name>`. valkey-glide's callers look for `not
found in database` (Open WebUI's Valkey vector store), and Redis's clients for `Index not found`.

A client is valkey-glide when its library name begins with `Glide`, in any case (`GlidePy`,
`GlidePySync`, `GlideJS`, `GlideJava`, `GlideGo`, `GlideFFI`, and any of them followed by a tag in
brackets). RESP2 replies are the same in every mode, as are a script's (`redis.call` reads RESP2
unless the script says `redis.setresp(3)`) and the parts that the masters of a cluster give one
another.

The setting belongs to the node: in a cluster, the node that is asked writes the reply, so set
every node alike.

### FLAT int8 first pass

`--search-flat-int8` (`search-flat-int8` in the configuration file; `CONFIG GET` and
`CONFIG SET` take it) gives each FLAT vector field of 256 dimensions or more, once it holds
1,024 vectors, an int8 copy of its vectors, and lets a KNN scan of 1,024 candidates or more
(and at least 8 times `k`) measure each candidate against the copy first. A candidate is
measured exactly unless the k nearest are already held and the copy's lower bound on its
distance is at least the k-th, so the reply is the exact scan's, ties and order included.
Once the k nearest are held, the scan looks at each 1,024 candidates in turn: if more than
half of them had to be measured exactly, the pass is not paying for itself, and the scan
measures the rest of its candidates exactly, without the pass. x86_64 only; elsewhere the
switch is taken and the pass is not used.

The copy is made and kept up to date by one thread, `flat-int8`, not by the writes: a write
marks its slot, and the thread codes what is marked with no lock held, stores each code
under the write lock only if the slot still holds the same vector, and lets writers and
searches in every 50 µs. Until a slot is coded again a scan measures it exactly. Switched
on at run time, the switch makes no copy by itself: an index's copy is started by the first
search or write that reaches that index afterwards. After each run the thread sleeps as long
as the run took, three times as long while writes to the index keep arriving; on an Azure
D8s_v5 it took about 30% of a CPU under steady overwrites, and none with no traffic. While
the copy is kept up to date, writes to the index are a little slower: loading 1M vectors of
1,536 dimensions there was 7% slower on average with the switch on than with it off. The copy
takes 16 bytes plus one a dimension per vector, is counted in `used_memory`, is not saved,
and is made again after a restart. `FT.INFO` shows it under `flat_int8_indexes`: the field,
its bytes, and how many candidates the pass skipped and measured exactly since the index
was made (`CONFIG RESETSTAT` leaves them). Turning the switch off stops the pass at once,
but a copy already made keeps its memory, and is kept up to date, until the index is
dropped.

The copy counts against `maxmemory` like any other memory. An index whose copy would take
`used_memory` past `maxmemory` gets none, and a warning says so; setting `search-flat-int8`
again (`CONFIG SET search-flat-int8 yes`) lets it try once more. Made near the limit, a copy
can still leave too little room for the writes that follow, which then evict keys or, under
`noeviction`, are refused.

While a copy is being made, the median search of its index is already faster than with the
switch off, but the slowest are slower; once it is made, both are faster. On an Azure
D8s_v5 (server on 4 CPUs) with 1M vectors of 1,536 dimensions and 4 clients each running a
KNN 5 over 100,000 candidates, the p50 / p99 was 71 / 74 ms with the switch off, 31 / 133 ms
while the copy was made, and 31 / 36 ms after. Making it took about 80 s under those 4
clients, and 37 s after a load with no clients. Switching it on over a large index is best
done when the index is not busiest.

A scan the query's timeout cuts returns the nearest of the candidates it reached, as it
does without the pass.

### GEOSHAPE query work

`search-geoshape-max-steps` (in the configuration file; `CONFIG GET` and `CONFIG SET` take it)
is how many steps the GEOSHAPE clauses of one query may take together: shapes looked at,
pairs of segments compared, and segments a point is located by. The default, 134,217,728, is
about a second of one worker for the costliest shapes measured (a release build on a 4-CPU
Azure D4s_v5). It applies at `TIMEOUT 0` too: a query that needs more answers an error. `FT.HYBRID`
gives each of its two queries half, and `MULTI`/`EXEC` or a script run alone a sixteenth, since
every other command waits for those. It takes 1 to 1,099,511,627,776. See
[SEARCH.md](SEARCH.md#geoshape-fields).

### Search index threads

`--search-index-threads` (`search-index-threads` in the configuration file; read at startup,
`CONFIG GET search-index-threads` shows it, `CONFIG SET` refuses it) is how many helper
threads link the vectors written to HNSW indexes into their graphs, so that one client
loading documents does not build the graph on one CPU. `0` starts none: each write links
its own vector, as up to 1.2. `auto`, the default, starts none under a CPU quota (Docker's
`--cpus`, a Kubernetes CPU limit) or with fewer than 8 CPUs. Otherwise it starts one fewer
than the CPUs (seven on 8, fifteen on 16) and changes how many of them link as the load
changes:
- while the server serves clients, (CPUs - 2) / 2 of them link (three on 8, seven on 16)
  and the rest wait;
- while it does nothing but take the writes that fill the backlogs (a bulk load,
  `FT.CREATE` over existing keys, a replica's full sync, which follows the same rule),
  all of them link.

Nothing is added to the workers' loop to tell the two apart. Every 50 ms the helper that
has just finished a job reads counters the server keeps anyway: the commands served, the
process's CPU time, the helpers' own CPU time and that of links made in writes. The vector
code also counts the commands that wrote vectors (once each, however many indexes and
fields they write) and times one in 64 of them on its thread's CPU clock. The server
counts as serving when, besides the commands that wrote vectors, it served 500 commands a
second, or its threads used a CPU's worth of time besides the links and what those
commands cost (the timed ones' average times their number), so that loading connections
are not taken for clients. The count goes down at
the first look that finds clients. It goes up again only after four quiet looks in a row
(200 ms). A look more than 200 ms after the last one (the helpers had nothing to do
meanwhile) starts from the serving count. Each extra helper's thread costs its stack and
its search buffers: with seven, the peak RSS of a 200,000 × 64-d build was at most 5 MiB
more than with three. On an Azure D8s_v5, with all seven a one-client load of 50,000
384-d documents takes 0.89x Redis 8.10's time and one of 200,000 64-d documents
0.97-0.98x; clients served meanwhile see the three, as they did
([PERFORMANCE.md](PERFORMANCE.md#vector-index-builds) has the builds and the latencies).

A number starts exactly that many on any machine, and all of them always link. The log
says how many started, on the first write that needs them; `FT.INFO` shows
`hnsw_index_threads` (started) and `hnsw_index_threads_active` (linking now).

While KNN `FT.SEARCH`es beside vector writes keep the workers busy, the vectors written
are linked by the threads those searches then run on, not by the helpers, whether
`auto` started any or not; `0` keeps each link in its write
([SEARCH.md](SEARCH.md#index-builds-and-ef_runtime) has the rule).

Vector sets' graphs (`VADD`) use the same helpers. When `auto` starts none, a vector set's
writes are linked by threads of their own instead (`vset-link-N`, half the CPUs, one to
four, started on the first such write): the writes of one key run one after another, and
each linking its own vector would link a set one vector at a time (on a 4-vCPU D4s_v5,
2,664 `VADD`s a second against 6,608 with them). `0` starts neither: each `VADD` links its
own vector.

So on a server of fewer than 8 CPUs builds run at 1.2's speed by default, and
`search-index-threads 1` (or more) trades serving latency for build speed. The helpers take
CPU time the workers would otherwise have. With every CPU of a 4-vCPU server busy (GET/SET
from memtier, one client loading 384-d vectors in pipelines, one `HSET` every 2 ms from
another client):

| helpers | GET/SET p99 | KNN p50 | `HSET` p99 | build alone |
|---|---:|---:|---:|---:|
| master (links in the writes) | 1.61 ms | 0.87 ms | 2.25 ms | 1,550 docs/s |
| 0 (`auto` below 8 CPUs) | 1.64 ms | 0.89 ms | 2.32 ms | 1,540 docs/s |
| 1 | 2.10 ms | 1.08 ms | 4.4-34 ms | 3,190 docs/s |
| 2 | 2.62 ms | 1.13 ms | 5.5 ms | 3,620 docs/s |

The `HSET` column is one writer connection, so it shows where that connection landed:
4.4-34 ms with one helper is a connection that shared the bulk loader's worker in two runs
of three. Over 8 writer connections (one `HSET` every 2 ms in turn), the one or few on the bulk
loader's worker wait behind its pipelines in every build, helpers or not (their median
15-25 ms with none, 12-16 ms with one helper); on the others one helper raised the `HSET`
p99 from 2.3-2.7 ms to 4.5-4.7 ms. Under a CPU quota a helper spends the quota and the
whole server is throttled (GET/SET p99 8-9 ms against 0.35 ms beside a load with
`--cpus 2` and one helper), which is why `auto` starts none there: in a container or a
Kubernetes pod with a CPU limit, builds run at 1.2's speed unless the setting is given a
number. [SEARCH.md](SEARCH.md#index-builds-and-ef_runtime) and
[PERFORMANCE.md](PERFORMANCE.md#vector-index-builds) have more.

### Worker CPU affinity

`--worker-cpu-affinity auto` (or `worker-cpu-affinity auto` in the configuration file;
`CONFIG GET` reports it, it is read only at startup) binds each io_uring worker to a CPU
of its own: worker N to the N-th CPU the process may use. It does so only when the workers
are exactly as many as those CPUs: `--threads` set to the CPUs of the cpuset, or to the N CPUs of a
`taskset`. The default count is the CPUs minus 2 (all of them below 4), so it binds on its own only on 1, 2 or 3 CPUs (as many workers as CPUs); on more it takes `--threads` set to the CPUs. It never binds when what limits the process is a cgroup CPU quota
(Docker's `--cpus`, a Kubernetes CPU limit): a quota is time on any CPU, not CPUs of the
server's own. The default is `off`: the workers run wherever the scheduler puts them.

An io_uring worker serves its connections alone. When the scheduler puts two workers on one
CPU, which it does at times when a third busy thread shares their CPUs (the replication hub
while a replication backlog is kept, a background save), every connection of one waits out
the other's time slice, and the p99 goes to milliseconds
([#894](https://github.com/kividbio/kividb/issues/894)). Bound, each worker keeps its CPU.

Turn it on when the server has its CPUs to itself: a Kubernetes pod under the static CPU
manager policy (Guaranteed QoS, whole CPUs), a VM or host where the server is confined with
`taskset` or a cpuset and nothing else runs on those CPUs. Leave it off when the server
shares its CPUs with other busy processes: a bound worker cannot move to a CPU that is free
while its own is busy. [PERFORMANCE.md](PERFORMANCE.md#worker-cpu-affinity) has both
cases measured.

The server says what it did, after the I/O model line, once every worker has tried its
bind:

```
I/O model      : io_uring
Worker CPUs    : pinned 2 of 2: worker 0 on CPU 0, worker 1 on CPU 2 (worker-cpu-affinity auto)
```

or that only some binds took (`pinned 1 of 2 (worker-cpu-affinity auto); refused: ...`, naming each refused bind and
the error), or
why it did not bind (`not pinned: 2 workers on 4 CPUs: pinned only when they are as many`).
The server's other threads (the replication hub, the AOF writer, expiry, the script runner,
a full sync's or a backup's work) are not bound: they run on any of the process's CPUs,
which with `auto` in effect are the workers' CPUs, so they take turns with the workers as
before; a thread a worker starts is given all of the process's CPUs back first. The tokio
I/O model is not bound (its workers take each other's connections, so none waits behind one
that is held up). Linux only: macOS has no call that binds a thread to a CPU, and on
FreeBSD the setting is not implemented; there it is accepted and the server says it did
nothing. The binds are made once, at startup: if the cpuset changes later, the kernel
decides (verified on cgroup v2, Linux 7.0: a worker whose CPU is removed runs on the whole
new set and goes back to its CPU when it returns; cgroup v1, not verified here, resets each
thread to the new set), the startup line is not updated, and a thread started after the
change is given the CPUs the process had at startup; a Kubernetes pod's exclusive CPUs
under the static CPU manager do not change while its container runs. Redis's `server-cpulist` binds the server's threads to a list of CPUs together,
not one each; KiviDB accepts it, as it accepts Redis's other settings, and does nothing
with it.

### Pub/Sub backpressure

`pubsub-backpressure` controls what happens when a subscribed client's output buffer reaches
`client-output-buffer-limit pubsub` (by default `32mb 8mb 60`, or disabled with `0 0 0`):

- **`disconnect`** (default, as in Redis): when a published message pushes the subscriber's
  queued output at or above the hard limit, or when it stays at or above the soft limit for
  longer than `soft_seconds`, the subscriber is disconnected (and counted in
  `client_output_buffer_limit_disconnections`). `PUBLISH` counts the subscriber because the
  message is queued before the connection is closed.
- **`drop`**: when the subscriber is at or above the hard limit, or has been at or above the
  soft limit for longer than `soft_seconds`, incoming published messages (`message`,
  `pmessage`, `smessage` — including keyspace notifications, which are published messages)
  are discarded whole rather than queued, and the subscriber stays connected. A single
  message whose size is at or above the hard limit is dropped every time in `drop` mode
  rather than queued. Replies to `SUBSCRIBE`, `UNSUBSCRIBE`, `PING`, and RESP3
  client-tracking invalidations are never dropped. When `client-output-buffer-limit pubsub`
  is `0 0 0`, no limit is enforced in either mode. In `drop` mode, `PUBLISH` / `SPUBLISH`
  does not count a subscriber whose message was dropped; drops are counted globally in
  `INFO stats` (`pubsub_dropped_messages`, reset by `CONFIG RESETSTAT`) and per client in
  `CLIENT LIST` / `CLIENT INFO` (`pubsub-dropped`).

## TLS

TLS is an optional Cargo feature (`--features tls`): it is in the `tls` and `full` builds
(see [BUILDING.md](BUILDING.md#builds)).

TLS clients connect on a separate port, `--tls-port`; plain traffic stays on `--port`. With
`--port 0` there is no plaintext port, and the server is reached over TLS only (it needs a
`--tls-port`; a cluster node needs `--tls-cluster yes` as well, and its bus is then
`<tls-port> + 10000`). A replica of such a master connects with `--tls-replication yes`.

```bash
cargo build --release --features tls
./target/release/kividb --port 6380 --tls-port 6381 --tls-cert-file cert.pem --tls-key-file key.pem
redis-cli --tls -p 6381 --cacert ca.pem   # ca.pem: the CA that signed cert.pem
```

**Client certificates (mutual TLS).** With `--tls-ca-cert-file ca.pem`, clients must present a
certificate signed by that CA; others are refused during the handshake.
`--tls-auth-clients optional` accepts clients without a certificate but still refuses an
invalid one, and `--tls-auth-clients no` does not ask for one. With `redis-cli`:
`redis-cli --tls -p 6381 --cacert ca.pem --cert client.pem --key client.key`.

**Pinning client certificates by name.** `--tls-auth-clients-allowed-names "*.db1.example
admin.example"` (spaces or commas between names) accepts a client certificate only if its subject
CN or one of its DNS names matches one of the names; others signed by the same CA fail the
handshake, and the server logs the names they carried. `*` stands for exactly one label:
`*.db1.example` takes `node-0.db1.example`, not `a.b.db1.example` or `db1.example`. Case does
not matter. It applies to clients, replicas and, with `tls-cluster`, nodes on the cluster bus;
empty (the default) is off. KiviDB's own setting: Redis has none.

**Changed without a restart.** `CONFIG SET` of `tls-cert-file`, `tls-key-file`,
`tls-ca-cert-file`, `tls-auth-clients`, `tls-client-cert-file` and `tls-client-key-file` loads the
files again for every handshake from then on. `CONFIG SET tls-port <port>` opens the TLS port
(also on a server that started without TLS: `CONFIG SET tls-cert-file cert.pem tls-key-file
key.pem tls-port 6381`), moves it, or closes it with `0`; connections already open stay open.
`CONFIG SET tls-replication yes` makes a replica's next connection to its master TLS. What cannot
be loaded or listened on is refused, and nothing changes. `tls-cluster` needs a restart, and so
does `tls-port` on a node with `tls-cluster yes`.

**Clients must use TLS on the TLS port.** A plain connection to it (for example `redis-cli -p 6381`
without `--tls`) fails the handshake; at `--loglevel verbose` the server logs
`TLS: handshake failed from <address>`. For
memtier_benchmark, add `--tls` (and `--tls-skip-verify` for a self-signed certificate).

## Health checks

`kividb --ping` checks that a server is up, with nothing but the binary: the Docker images
have no shell and no `redis-cli`, so it is the health check to use there, in exec form.

```yaml
healthcheck:
  test: ["CMD", "kividb", "--ping"]
```

It connects to `127.0.0.1` on the server's port, sends `PING`, prints `PONG` and exits **0**
if the server answers `PONG`. A replica with `replica-serve-stale-data no` whose link to its
master is down answers `-MASTERDOWN`; that is a server that is up too: exit **0**, with a note
on standard error, so that a health or liveness check does not restart a replica while its
master is away (`-LOADING` still fails the check). Anything else (no connection, a refused
password, an error reply, no reply within about a second, or an argument it cannot read)
exits **1**, with the reason on standard error. It starts no server, writes no log and does not touch the data
directory.

**It is a separate process.** It does not see the arguments the server was started with (the
container's `command:` or `args:`), only its own and the config file. A `--port`,
`--requirepass`, `--dir` or `--tls-*` given to the server must be given to the check too, or
moved into the config file, which both read:

- **Port**: `--port`, or `port` in the config file. With `--port 0` it connects to
  `--tls-port` over TLS. `--ping-port` picks another port.
- **Address**: `127.0.0.1`. If `bind` does not cover loopback (for example `--bind
  10.0.0.5`), give the check the address with `--ping-host`.
- **Password**: `KIVIDB_PASSWORD` in the environment, else `requirepass` from the config file
  or the command line, sent as `AUTH <password>` for the default user. Prefer the environment
  variable or the config file: an argument shows in `ps` and `docker inspect`. A password the
  server does not need is ignored. The password goes to whatever `--ping-host` and
  `--ping-port` point at.
- **ACL users**: with `KIVIDB_USER` set as well, it sends `AUTH <user> <password>` with
  `KIVIDB_PASSWORD` (`requirepass` is the default user's, so it is not used). Where an
  `aclfile` or `ACL SETUSER` turns the default user off, give the check a user of its own that
  may run `PING` and nothing else, for example `user health on >long-password -@all +ping`,
  and set `KIVIDB_USER=health` and `KIVIDB_PASSWORD` in its environment.
- **TLS**: on the TLS port it uses TLS (the `tls` or `full` build). With
  `--tls-ca-cert-file`, it checks the server's certificate chain against that CA (not the
  name, as between nodes) and presents `tls-client-cert-file`, or `tls-cert-file`, which
  `tls-auth-clients yes` asks for. Without a CA file it takes the server's certificate as it
  is, but only from a server on this host (a loopback address): a server elsewhere needs the
  CA file, since the password would go to whoever answers. Relative TLS file names are read
  from `dir`, as the server reads them.

**Kubernetes.** A server opens its ports only once it has loaded its snapshot and append-only
file, so the check fails while a large dataset loads. Use it as a `readinessProbe`, or as a
`livenessProbe` together with a `startupProbe` that allows for the load, so that a slow start
is not taken for a dead server:

```yaml
startupProbe:
  exec:
    command: ["kividb", "--ping"]
  periodSeconds: 5
  failureThreshold: 120      # up to 10 minutes to load
livenessProbe:
  exec:
    command: ["kividb", "--ping"]
  periodSeconds: 10
readinessProbe:
  exec:
    command: ["kividb", "--ping"]
  periodSeconds: 5
```

## Logs and errors

The log goes to standard error, or to `--logfile`. [LOGGING.md](LOGGING.md)
describes the log; [ERRORS.md](ERRORS.md) explains the warnings, errors and error
replies, and what to do about each.

## Startup update check

When it starts, a release build of KiviDB makes **one HTTPS request** to
`https://github.com/kividbio/kividb/releases/latest`, the same page you would open to find
the newest release. GitHub answers with a redirect to that release's tag; if it is newer
than the running build, KiviDB prints a short notice with the link before the startup
banner. Nothing is sent but the request itself, with a `User-Agent` of `kividb/<version>`:
no host name, configuration, keys, data or identifier. GitHub sees the request's source IP
address, as any web server would.

Startup waits at most 1.5 seconds for the reply; a failure is logged at debug level only and
never affects clients. Only a version-shaped tag is accepted from the reply, and nothing
else from it is printed.

Any one of these turns it off:

- `--update-check no` on the command line;
- `update-check no` in the configuration file;
- `KIVIDB_NO_UPDATE_CHECK=1` in the environment.

It is also never made by a debug build or when the `CI` environment variable is set.
`--update-check-url` points it at another `https://` address, such as a mirror inside a
closed network. [UPDATE_CHECK.md](UPDATE_CHECK.md) has the details.
