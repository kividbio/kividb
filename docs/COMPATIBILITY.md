# Compatibility with Redis

KiviDB aims to behave like **Redis 8.12** for every command it implements.
The commands Redis 8.12 adds are in the next release:
see [REDIS_8_12_PARITY.md](REDIS_8_12_PARITY.md).
The compatibility, client smoke and Sentinel workflows compare KiviDB with
Redis 8.12.2.
This page sums up where it stands and where it differs. The details are in
other files:

- [COMMANDS.md](../COMMANDS.md): every command, with its syntax.
- [REDIS_8_4_TO_8_10_PARITY.md](REDIS_8_4_TO_8_10_PARITY.md): each Redis
  8.4–8.10 addition, and what isn't implemented.
- [REDIS_8_12_PARITY.md](REDIS_8_12_PARITY.md): each Redis 8.12 addition, its
  status, and how KiviDB differs from Redis 8.12.2.
- [REDIS_TEST_SUITE.md](REDIS_TEST_SUITE.md): Redis's own test suite run
  against KiviDB, unit by unit, with what still fails and why.
- [MIGRATING_FROM_REDIS.md](MIGRATING_FROM_REDIS.md): moving an application
  and its data.

## At a glance

| Area | Status |
|---|---|
| Protocol | RESP2 and RESP3 (`HELLO`). Redis clients, `redis-cli` and cluster-aware clients work unchanged. |
| Core data types | Strings, lists, sets, sorted sets, hashes (with per-field TTLs), streams and consumer groups, bitmaps, geo, Pub/Sub (including sharded). HyperLogLog, which reads Redis's encoding: see *Differences*. |
| Redis 8 data types | JSON, search and query (`FT.*`, full-text, tag, numeric and vector), time series (`TS.*`), vector sets (`V*`), Bloom filters (`BF.*`), Cuckoo filters (`CF.*`), Count-min sketches (`CMS.*`), Top-K (`TOPK.*`), t-digests (`TDIGEST.*`). All built in, nothing to load. |
| Transactions and scripts | `MULTI`/`EXEC`/`WATCH` and scripts run as one step, as in Redis ([EXEC_ATOMICITY.md](EXEC_ATOMICITY.md)). Lua (`EVAL`, `FUNCTION`, `FCALL`) needs the `lua` or `full` build. |
| Security | `AUTH`, ACLs (users, key and channel patterns, ACL file), protected mode, TLS in the `tls` and `full` builds. |
| Persistence | Snapshots (`dump.kdb`, compressed with `rdbcompression yes`, which is off by default) and an append-only file. Reads a Redis `dump.rdb`. ([PERSISTENCE.md](PERSISTENCE.md)) |
| Replication | `REPLICAOF`, partial resync, and replicating from a Redis primary. |
| Cluster | Redis's cluster protocol: hash slots, `CLUSTER` commands, gossip, failover, atomic slot migration. |
| Sentinel | No Sentinel of its own. Redis Sentinel manages KiviDB nodes: fails over, and redis-py, ioredis and Lettuce follow it ([SENTINEL.md](SENTINEL.md)). |
| Modules | `MODULE LOAD` is not supported; the Redis 8 modules' commands are built in. |

## Tested with

- Redis's own test suite: [REDIS_TEST_SUITE.md](REDIS_TEST_SUITE.md).
- Nine client libraries, over RESP2 and RESP3: redis-py, valkey-glide, ioredis, node-redis, Jedis,
  Lettuce, go-redis, StackExchange.Redis and redis-rs send the same 103 commands to Redis 8.12.2 and to
  KiviDB, and must get the same replies back, of the same kinds (a map, a set, a double), except for
  the cases listed in `scripts/client_smoke/reported.json`: valkey-glide 2.6 cannot read Redis 8's
  RESP3 search replies, and reads KiviDB's (`search-resp3-reply auto`). The Client smoke suite
  workflow runs it by hand, against a server built from the branch it is started on unless it is given an image; the
  clients are pinned to exact versions.
- BullMQ's own test suite (its default config), on each release in the
  [compatibility workflow](../.github/workflows/compat.yml) (`benchmarks/bullmq-compat/`).
- Sidekiq's own test suite, and kill-and-restart soaks of BullMQ and Sidekiq
  (`scripts/client_compat/`).
- LiteLLM's caches (exact and semantic), router counters and proxy rate limiter (the `lua` build for the
  proxy), with LiteLLM's own Redis tests: [benchmarks/litellm-compat/REPORT.md](../benchmarks/litellm-compat/REPORT.md)
  and [docs/integrations/litellm.md](integrations/litellm.md).
- LangChain's Redis integration (`langchain-redis`): vector store, LLM and semantic cache, chat history:
  [benchmarks/langchain-compat/REPORT.md](../benchmarks/langchain-compat/REPORT.md) and
  [docs/integrations/langchain.md](integrations/langchain.md).
- LangGraph's Redis checkpointer and store (`langgraph-checkpoint-redis`):
  [benchmarks/langgraph-compat/REPORT.md](../benchmarks/langgraph-compat/REPORT.md) and
  [docs/integrations/langgraph.md](integrations/langgraph.md).
- LlamaIndex's Redis vector store, document store, index store and key-value store:
  [benchmarks/llamaindex-compat/REPORT.md](../benchmarks/llamaindex-compat/REPORT.md) and
  [docs/integrations/llamaindex.md](integrations/llamaindex.md).
- RedisVL (`redisvl`): SearchIndex create, load and query, including filters, SemanticCache,
  SemanticRouter and `HybridQuery` (`FT.HYBRID`, from the fix for #767); the default image is enough,
  no Lua: [benchmarks/redisvl-compat/REPORT.md](../benchmarks/redisvl-compat/REPORT.md) and
  [docs/integrations/redisvl.md](integrations/redisvl.md).
- Mem0's Redis vector store and the `Memory` API on top of it, in the Python SDK and the TypeScript SDK
  (whose Valkey store works too):
  [benchmarks/mem0-compat/REPORT.md](../benchmarks/mem0-compat/REPORT.md),
  [benchmarks/mem0-ts-compat/](../benchmarks/mem0-ts-compat/) and
  [docs/integrations/mem0.md](integrations/mem0.md).
- claude-mem's server job queue (BullMQ; the `lua` build): its own Docker E2E, and enqueue, retry,
  failure, cancel and restarts with real workers: [benchmarks/claude-mem-compat/](../benchmarks/claude-mem-compat/)
  and [docs/integrations/claude-mem.md](integrations/claude-mem.md).
- OpenViking's Redis parts (the `lua` build): its RAGFS cache runtime and PathLock tests, its gateway suite
  (standalone and cluster), and its expiry scheduler:
  [benchmarks/openviking-compat/](../benchmarks/openviking-compat/) and
  [docs/integrations/openviking.md](integrations/openviking.md).
- LightRAG's Redis KV and doc-status storages, with LightRAG's own contract suite:
  [benchmarks/lightrag-compat/](../benchmarks/lightrag-compat/) and
  [docs/integrations/lightrag.md](integrations/lightrag.md).
- cognee's Redis cache (sessions, usage logs, the shared graph lock, which needs the `lua` build):
  [benchmarks/cognee-compat/](../benchmarks/cognee-compat/) and
  [docs/integrations/cognee.md](integrations/cognee.md).
- OmniRoute's rate limiter (a Lua script, so the `lua` build), auth cache, quota store, circuit
  breaker and semantic cache: [benchmarks/omniroute-compat/](../benchmarks/omniroute-compat/) and
  [docs/integrations/omniroute.md](integrations/omniroute.md).
- Dify's self-hosted stack (cache, Celery broker and result backend, pub/sub, locks; the `lua` build),
  end to end and with Dify's own Redis tests: [benchmarks/dify-compat/](../benchmarks/dify-compat/) and
  [docs/integrations/dify.md](integrations/dify.md).
- RAGFlow's self-hosted stack, end to end (the `lua` build): RAGFlow 1.0 in place of its Kvrocks
  service (secret key, agent-run lease, locks, media cache), with RAGFlow's own Go HTTP API suite, and
  RAGFlow 0.27 in place of its Valkey service (the stream task queue, cache and locks):
  [benchmarks/ragflow-compat/](../benchmarks/ragflow-compat/) and
  [docs/integrations/ragflow.md](integrations/ragflow.md).
- n8n's queue mode (Bull; the `lua` build) end to end, with worker and server restarts, and n8n's own
  Redis tests: [benchmarks/n8n-compat/](../benchmarks/n8n-compat/) and
  [docs/integrations/n8n.md](integrations/n8n.md).
- Self-hosted Firecrawl (BullMQ, crawl state, rate limits; the `lua` build) with its own test suite and
  its docker compose: [benchmarks/firecrawl-compat/](../benchmarks/firecrawl-compat/) and
  [docs/integrations/firecrawl.md](integrations/firecrawl.md).
- Celery and kombu (broker and result backend; the `lua` build), with their own Redis integration suites
  and a real worker through a SIGKILL and server restarts. Chords need the result backend on RESP2 on
  1.2.0 ([#431](https://github.com/kividbio/kividb/issues/431), fixed in 1.2.1):
  [benchmarks/celery-compat/](../benchmarks/celery-compat/) and [docs/integrations/celery.md](integrations/celery.md).
- Semantic Kernel's Redis vector store (Python; JSON and hash collections), with its own Redis tests:
  [benchmarks/semantic-kernel-compat/](../benchmarks/semantic-kernel-compat/) and
  [docs/integrations/semantic-kernel.md](integrations/semantic-kernel.md).
- Spring AI's Redis vector store and chat memory repository (the `lua` build for chat memory), with its own
  Redis integration tests: [benchmarks/spring-ai-compat/](../benchmarks/spring-ai-compat/) and
  [docs/integrations/spring-ai.md](integrations/spring-ai.md).
- GPTCache's Redis scalar store, vector store and distributed eviction, with its own Redis tests:
  [benchmarks/gptcache-compat/](../benchmarks/gptcache-compat/) and [docs/integrations/gptcache.md](integrations/gptcache.md).
- `@upstash/ratelimit` 2.0 through the Serverless Redis HTTP proxy (KiviDB has no REST API; the `lua`
  build), with its own test suite: [benchmarks/upstash-ratelimit-compat/](../benchmarks/upstash-ratelimit-compat/)
  and [docs/integrations/upstash-ratelimit.md](integrations/upstash-ratelimit.md).
- valkey-glide (Python, Node.js, Java, Go): `FT.SEARCH`, `FT.AGGREGATE`, `FT.INFO` and the commands
  around them, through `custom_command` and GLIDE's own search API. GLIDE speaks RESP3 and converts
  these replies itself, from valkey-search's shape (the RESP2 layout on a RESP3 connection for
  `FT.SEARCH`, `FT.AGGREGATE`, `FT.CURSOR READ`, `FT._LIST` and `FT.INFO`, with its own for
  `FT.HYBRID`), so a connection that names itself GLIDE (`CLIENT SETINFO LIB-NAME`) is answered in
  that shape; `search-resp3-reply valkey` does it for every connection. A KNN `WITHSCORES` gives the
  distance where valkey-search gives 0; `FT.INFO` lists a vector field's dimensions in an `index`
  list, and `FT.PROFILE` is the array GLIDE converts, in that shape; the other search commands keep
  the Redis shape; an index that does not exist is named in valkey-search's words (`Index with name
  '<name>' not found in database <n>`) there and in Redis's elsewhere; the setting is per node, so in
  a cluster set every node alike:
  [docs/CONFIGURATION.md](CONFIGURATION.md#search-reply-shape-over-resp3).
- From 1.3.0, Open WebUI's Valkey vector store (`VECTOR_DB=valkey`, valkey-glide-sync), with its client
  unpatched: its own `ValkeyClient` through insert, search, filtered search, query, get, upsert, delete and reset, 17
  checks, passing on KiviDB and on valkey/valkey-bundle 9.2.0. `INFO` reports `valkey_version:9.0.1`,
  which its version gate reads: [docs/integrations/open-webui.md](integrations/open-webui.md).
- Not compatible: Haystack's Valkey document store, which needs valkey-search's reply formats (it fails on
  Redis 8 too): [docs/integrations/haystack.md](integrations/haystack.md).
- `redis-py` throughout the end-to-end tests (`tests/e2e/`).

## Differences you may notice

**Builds and defaults**
- The default port is **6380**, not 6379.
- The default build has no Lua. The scripting commands return an error
  there; use the `lua` or `full` build for job queues and anything else that
  runs scripts.
- Scripts run on **Lua 5.4**, not Redis's Lua 5.1. `string.format('%d')`
  and the other integer conversions take numbers with a fraction as 5.1
  does, and numbers are passed to commands, returned, and encoded by
  `cjson` and `cmsgpack` as Redis does. What stays 5.4: `/` gives a float
  that is written with `.0` (`tostring(10 / 2)` is `"5.0"`, so keys built
  with `..` from a division differ; use `math.floor` or
  `string.format('%d')`), integers are exact 64-bit numbers, and 5.4's
  syntax (`//`, bitwise operators, `goto`) and `table.unpack` are there.
  The full list, with workarounds: [SCRIPTS.md](SCRIPTS.md#lua-54-and-how-it-differs-from-rediss-lua-51).
- Valkey's scripts say `server.call`, `server.pcall` and so on: `server` is the same table as
  `redis` (the constants are Redis's, and `server.SERVER_NAME` and `server.VALKEY_VERSION` are
  not there): [SCRIPTS.md](SCRIPTS.md#what-a-script-may-do).
- The globals and the library tables are read-only to scripts, as in Redis
  7 and later (`Attempt to modify a readonly table`). `next(_G)` and
  `next(string)` find nothing, where `pairs` lists them:
  [SCRIPTS.md](SCRIPTS.md#what-a-script-may-do).
- `save <points>` has no effect: KiviDB doesn't snapshot on a schedule. Use
  the AOF or `BGSAVE`.
- `appendfsync no` is taken as `everysec`; `always` and `everysec` do what
  they do in Redis.
- The config file is read strictly: an unknown directive stops the server.
- Without `--configfile`, KiviDB still reads `/etc/kividb/kividb.conf` if it
  exists, where Redis reads a config file only when one is named. Such a
  server logs a deprecation warning at startup and refuses `CONFIG REWRITE`;
  start it with `--configfile` to rewrite the file. A future minor release
  will read only a named config file.

**Sets**
- Small sets are kept as Redis keeps them, and `OBJECT ENCODING` says so:
  `intset` for up to `set-max-intset-entries` (512) integers, `listpack` for
  up to `set-max-listpack-entries` (128) members of up to
  `set-max-listpack-value` (64) bytes, `hashtable` otherwise. The two
  `listpack` limits go no higher than 128 and 64; a larger value is taken as
  those, and `CONFIG GET` says so. With `set-max-intset-entries` set under
  128, an intset that passes it becomes a `listpack` where Redis makes a
  `hashtable`; at the defaults the two agree.
- `SSCAN` returns an `intset` or a `listpack` whole, with cursor 0, as
  Redis does. A `hashtable` is scanned a page at a time, `COUNT` being a
  hint as in Redis: a page can be shorter than `COUNT`, or empty, before
  the cursor comes back 0. Every member there for the whole scan is
  returned at least once, except in one case no ordinary data reaches: if
  a run of members that all hash alike makes the table rehash its members
  with a new seed while a scan is in progress, that scan may miss members
  (it still ends). A scan begun on 1.2.x or earlier and continued
  after an upgrade (or a cursor from another server) still ends without an
  error, but may miss or repeat members: begin it again.
- `SMEMBERS`, `SSCAN`, `SINTER`, `SUNION`, `SDIFF`, `SPOP` and
  `SRANDMEMBER` give a `hashtable`'s members in no particular order, as in
  Redis, and the order is not the one 1.2.x gave.
- Set members can have their own TTLs, as in Redis 8.12: `SEXPIRE`,
  `SPEXPIRE`, `SEXPIREAT`, `SPEXPIREAT`, `STTL`, `SPTTL`, `SEXPIRETIME`,
  `SPEXPIRETIME`, `SPERSIST` and `SADDEX`, with Redis 8.12's replies,
  errors and keyspace events (`sexpire`, `spersist`, `sexpired`, and `del`
  when the last member goes), the members named on the subkey channels
  (`S`, `T`, `I`, `V`). A small set with member TTLs is a
  `listpackex`, as in Redis. `SUNIONSTORE`, `SINTERSTORE`, `SDIFFSTORE` and
  `SMOVE` carry the TTLs as Redis 8.12 does. A set with no member TTLs
  costs no more memory than before.
- On a master, a read of a set (`SCARD`, `SMEMBERS`, `SISMEMBER` and the
  others) first removes its members past their time, and sends each
  removal on as an `SREM`, as KiviDB does for hash fields; Redis hides such
  members from the read and leaves them until its sweep, so its `SCARD`
  can count members a read does not show. A replica, and a master whose
  writes are paused, hide them as Redis does.
- Member TTL changes reach replicas and the AOF as absolute times
  (`SPEXPIREAT`, `SADDEX ... PXAT`), without the `NX`/`XX`/`GT`/`LT`
  condition, and a member set to a time already past as an `SREM`.
- A snapshot writes a set none of whose members has a TTL left as a plain
  set: after a restart its `OBJECT ENCODING` is `listpack` (or `intset`,
  `hashtable`) where Redis keeps `listpackex`.

**Hashes**
- Small hashes are kept as Redis keeps them, and `OBJECT ENCODING` says so:
  `listpack` for up to `hash-max-listpack-entries` (512) fields with no
  field or value longer than `hash-max-listpack-value` (64) bytes,
  `listpackex` for such a hash once a field has a TTL, `hashtable`
  otherwise; a hash never goes back, and `HSCAN` returns a `listpack` whole,
  with cursor 0. The two limits go no higher than 512 and 64 (the most one
  block holds); a larger value is taken as those, and `CONFIG GET` says so
  (Redis keeps what it is given). The `hash-max-ziplist-*` names set and
  report the same two settings.
- A hash whose fields and values pass 65,535 bytes together is a
  `hashtable` even when it is within both limits (at most 511 fields of 64
  bytes with 64-byte values fit one block); Redis's listpack holds more.
- The 64-byte and 65,535-byte limits count a field's own bytes, as Redis's
  do, whatever bytes it holds: a field that is not UTF-8 is as long as it
  is, and `MEMORY USAGE` counts it so.
- A lowered limit applies to a hash at its next write that sets a field
  (`HSET` and the like); `HDEL` and field expiry never move a hash, as in
  Redis.
- `HGETALL`, `HKEYS`, `HVALS`, `HSCAN` and `HRANDFIELD` give the fields of a
  `listpack` or a `listpackex` in the order they were first set, field TTLs
  or not. Redis keeps a `listpackex` in the order of its deadlines, the
  fields with one first, soonest first; so once a field of a small hash has
  a TTL the two orders differ. They agree for a `listpack`.
- A `hashtable` gives its fields in no particular order, as in Redis, and
  the order is not the one 1.2.x gave (which kept the order fields were
  first set in, also for a hash that was a `hashtable` only because of one
  long value).
- `HSCAN` of a `hashtable` reads a page at a time, `COUNT` being a hint as
  in Redis: a page can be shorter than `COUNT`, or empty, before the cursor
  comes back 0. Every field there for the whole scan is returned at least
  once, except in one case no ordinary data reaches: if a run of fields
  that all hash alike makes the table rehash its fields with a new seed
  while a scan is in progress, that scan may miss fields (it still ends). A
  field whose TTL is due is left out of a page where readers do not see it.
  A scan begun on 1.2.x or earlier and continued after an upgrade (or a
  cursor from another server) still ends without an error, but may miss or
  repeat fields: begin it again.

**Sorted sets**
- Small sorted sets are kept as Redis keeps them, and `OBJECT ENCODING`
  says so: `listpack` for up to `zset-max-listpack-entries` (128) members
  of up to `zset-max-listpack-value` (64) bytes, `skiplist` otherwise (a
  table of members and an ordered index of them here). A set moves when a write adds a
  member past either limit, or when one `ZADD` (or `GEOADD`) gives more
  pairs than the entries limit, as in Redis; never back: a set taken back
  under the limit stays a `skiplist`, as in Redis. A set made whole (a
  load, `RESTORE`, `MIGRATE`, `ZRANGESTORE`, `ZUNIONSTORE` and the other
  `*STORE` commands) is a `listpack` if it fits, as Redis loads one.
- `ZSCAN` returns a `listpack` whole, in order, with cursor 0, whatever
  `COUNT` says, as Redis does. A `skiplist` is scanned a page at a time,
  in no particular order, `COUNT` being a hint as in Redis: a page can be
  shorter than `COUNT`, or empty, before the cursor comes back 0. Every
  member there for the whole scan is returned at least once, except in one
  case no ordinary data reaches: if a run of members that all hash alike
  makes the table rehash its members with a new seed while a scan is in
  progress, that scan may miss members (it still ends). A scan begun on
  1.2.x or earlier and continued after an upgrade (or a cursor from another
  server) still ends without an error, but may miss or repeat members:
  begin it again.
- The two limits go no higher than 128 and 64 (the most one block holds);
  a larger value is taken as those, and `CONFIG GET` says so (Redis keeps
  what it is given, and its listpack holds more). The `zset-max-ziplist-*`
  names set and report the same two settings. A lowered limit applies to
  a set at its next new member; a changed score never moves a set, as in
  Redis.
- `SORT` of a `listpack` sorted set leaves it a `listpack`; Redis 8.10
  turns the set it sorts into a `skiplist`, so `OBJECT ENCODING` differs
  after a `SORT` (the replies do not).

**Lists**
- A list's elements are kept end to end in chunks of up to 64, as Redis
  keeps a quicklist of listpacks, but the size of a chunk is fixed: Redis
  closes a node at `list-max-listpack-size` (8 kB by default), KiviDB at 64
  elements. A list that has had an element longer than 1,024 bytes keeps
  every element in a block of its own from then on, as 1.2 kept every list.
- `OBJECT ENCODING` says `listpack` while a list is one chunk and
  `quicklist` otherwise, so it differs from Redis in two ways:
  - Redis `listpack`, KiviDB `quicklist`: lists of 65 to about 240 small
    elements (32 bytes each, say), and short lists that hold, or held, an
    element of 1,025 to 8,192 bytes.
  - Redis `quicklist`, KiviDB `listpack`: up to 64 elements of more than
    8 kB in all, such as a few dozen elements of 1 kB.

  Redis goes back to `listpack` when a quicklist shrinks to one node of
  half the limit; KiviDB when it is down to one chunk, and never once its
  elements are kept apart.
- `list-max-listpack-size`, `list-max-ziplist-size` and
  `list-compress-depth` are accepted and reported, and change nothing: no
  chunk is compressed.

**Durability**
- With the AOF on, a write is acknowledged once its record is in the file,
  as in Redis: a hard kill (`kill -9`, the OOM killer) loses no acknowledged
  write while the disk keeps up, and a power failure up to a second, as with
  Redis's `everysec`. A reply waits at most 5 s for its record: a disk more
  than 5 s behind gets replies sent without their writes, counted in
  `aof_acks_before_write` (Redis waits for as long as the write takes).
  Before 1.2 a write was acknowledged once its record was queued,
  and a hard kill could lose the last few; `aof-ack-after-write no` still
  does that, for more writes a second.
- A replica with the AOF on and `appendfsync always` or
  `aof-ack-after-write yes` acknowledges an offset to its master (`REPLCONF
  ACK`, which `WAIT` counts) once its AOF holds the records up to it, synced
  to disk under `always`. A Redis replica acknowledges what it has applied,
  and reports what its AOF holds separately, for `WAITAOF`. With
  `aof-ack-after-write no` and `appendfsync everysec` or `no`, or the AOF
  off, a KiviDB replica acknowledges what it has applied, as Redis's does.
  See [PERSISTENCE.md](PERSISTENCE.md#a-replicas-acknowledgement).

**Data**
- Keys, values, hash fields, set and sorted-set members, list elements,
  stream consumer group and consumer names and vector-set element names are
  any bytes, as in Redis. A hash keeps a field name as the bytes it was sent
  as: `HSCAN MATCH`, `HRANDFIELD`, field TTLs, keyspace notifications and
  `SORT ... ->field` see those bytes. KDB snapshots, `DUMP` payloads and
  `DEBUG DIGEST-VALUE` write a field name in the form 1.2 wrote it (a name
  that is UTF-8 is itself; any other is escaped as text), so files and
  payloads read the same on 1.2 and here, both ways.
- ACL key and channel patterns (`~`, `%R~`, `%W~`, `&`, and in selectors)
  are any bytes, and match a key's or channel's bytes exactly. `ACL
  SETUSER` refuses white space and NUL in a pattern, as Redis does (and any
  Unicode white space, which the ACL file is split at). `ACL LIST`,
  `ACL GETUSER`, `ACL LOG` and the ACL file give a pattern's own bytes, as
  Redis writes them. In the ACL file a user name is read as written; a
  rule word that begins with a quote is read as Redis reads a quoted one
  (`"~app:\xff*"`); a line is split at white space, ASCII white space for
  a line that is not UTF-8; a pattern may hold a NUL. A user name in an ACL
  file must be UTF-8. What is still text: ACL user names and command rules, search index
  names, prefixes and field names, and time-series label names and values.
- A HyperLogLog copied from Redis (`DUMP`/`RESTORE`, an RDB, replication)
  loads and counts as it did on Redis. By default KiviDB writes new
  HyperLogLogs in its own format, which Redis refuses (`INVALIDOBJ`), and
  `PFMERGE` or a multi-key `PFCOUNT` refuses to combine the two formats. After
  moving from Redis, set `hll-write-format redis` so new and copied
  HyperLogLogs mix and can move back, or `redis-sparse` to keep small ones
  sparse as Redis does ([PERSISTENCE.md](PERSISTENCE.md)).
- Redis's RDB files, full syncs and `DUMP` payloads are read up to Redis
  8.12's (RDB 17): `RESTORE` and `MIGRATE` from Redis 8.12 take what they
  take from Redis 8.10, in each encoding 8.12 writes (a large sorted set is
  a `btree` there, and comes across as any sorted set). A set whose
  members have their own TTLs comes across with each member's TTL. A roaring
  bitmap (`TYPE` `bitmap`, made while `bitmap-default-roaring` is `yes`)
  comes across as a string holding the same bits, as Redis writes the bitmap
  out with `DEBUG BITMAP-RAW`: `TYPE` says `string` and `OBJECT ENCODING`
  `embstr` or `raw` by its length, as for any bitmap KiviDB holds, since
  KiviDB keeps one string type for every bitmap, and `GET`, `STRLEN` and
  `APPEND` answer on it where Redis answers `WRONGTYPE`. `GETBIT`,
  `BITCOUNT`, `BITPOS` and `BITRANGEINTARRAY` answer as in Redis. A roaring
  bitmap longer than 512 MiB, the longest string KiviDB holds, is refused,
  naming the key. A hash made from a template (`HIMPORT`, or
  `hash-min-template-entries`) comes across as a plain hash, an array
  (`ARSET`) as an array with its next insert position, and a key Redis
  keeps from eviction (`BLESS ... NO-EVICT`) with its mark, as KiviDB has
  `BLESS` too. Both of the first two can take far more
  memory here than in Redis: a roaring bitmap takes its whole length as a
  string (one bit set at offset 4,000,000,000 is 500 MB), and each template
  hash keeps its own copy of the template's field names. A `RESTORE` of a
  roaring bitmap is held to `maxmemory` by its length before it is made; a
  file or full sync whose roaring bitmaps and template hashes come to more
  than `maxmemory` this way (without `maxmemory`, more than the machine's
  memory) is refused, naming the key where it went past. A replica of a
  Redis 8.12 master follows the internal commands its bitmap writes reach
  the replica as (`BITCONVERT`, `BITROAROP`); clients cannot call them, as
  in Redis. A KiviDB replica of that replica gets the master's stream as
  it came, so every KiviDB node behind a Redis 8.12 master needs a release
  that reads it.
  A file, full sync or payload from a newer Redis is refused, as Redis refuses
  one newer than its own.
- Valkey 9.2's RDB format (version 81) isn't read yet: a file, full sync
  or `DUMP` payload from it is refused. Valkey 9.0's and 9.1's (version 80,
  a `VALKEY080` header) is read, hash field TTLs included.
- Redis and Valkey can't read KiviDB's `DUMP` payloads or replicate from
  KiviDB ([#450](https://github.com/kividbio/kividb/issues/450)), so moving
  data back off KiviDB means copying it key by key. Bloom and Cuckoo
  filters, Count-min sketches and Top-K sketches are the exception: their
  payloads are Redis's, and Redis restores them.
- `DUMP`/`RESTORE` and `MIGRATE` of time series and vector sets work between
  KiviDB nodes only: their payloads are KiviDB's own, and Redis's for these
  types (module values) aren't read either. A series' compaction rules and
  source are left out, as RedisTimeSeries leaves them out, so after
  `RESTORE`, `MIGRATE` or `MIGRATE`-based resharding run `TS.CREATERULE`
  again; an atomic slot migration (`CLUSTER MIGRATION`) recreates the rules
  itself. A vector set made
  `NOQUANT` arrives as a set made without an option, so it then accepts a
  `VADD` with any quantization option, the same as after a snapshot reload.
- Vector sets: a set of 4,096 elements or more is searched in an HNSW graph,
  as in Redis, and a smaller one is scanned (exact, and at that size no
  slower). The graph is not saved in snapshots, `DUMP` payloads or full
  syncs, so files stay readable by 1.2: it is made again from the vectors
  after a load, `RESTORE` or `COPY`, in the background, and `VSIM` scans
  the set until it is ([COMMANDS.md](../COMMANDS.md#how-vsim-searches)).
  For the same reason `M` and the build `EF` given to the `VADD` that made a
  set are not kept across a restart: the set has Redis's 16 and 200 again,
  and since it no longer knows the `M` it was made with, it takes a `VADD`
  with any `M`, where Redis refuses one other than the set's (`asked M value
  mismatch`; KiviDB refuses it too while the set's `M` is known). `CAS` is accepted and changes
  nothing. A filtered `VSIM` that reaches its `FILTER-EF` effort scans the
  set and answers exactly, where Redis answers with what it found so far.
  `VLINKS` answers one layer, the element's nearest `2 * M` elements, where
  there are no graph links to give: for a set under 4,096 elements (which
  has no graph), one whose graph is being made, and an element written and
  not linked yet. `VINFO`'s `projection-input-dim` is always 0 (`REDUCE` is
  refused), `hnsw-max-node-uid` is the graph's node slots in use (slots of
  removed elements are used again), and `vset-uid` numbers the sets a
  process has made, loaded, restored or copied: a `COPY` has a number of
  its own. A set that shrinks under 2,048 elements lets go of its graph.
- Search: `SORTBY` on a `GEO` field is refused (Redis orders by the
  geohash). `GEOSHAPE` fields answer as in Redis 8.10 (`POINT` and `POLYGON`,
  `FLAT` and `SPHERICAL`, the four predicates from dialect 2 on); a
  SPHERICAL edge is a great-circle arc, where Redis measures it on the
  ellipsoid, a SPHERICAL polygon reaches at most 44.5 degrees from the
  middle of its points, a query has at most 16 shape clauses, and
  `POINT EMPTY` is refused, and a `FLAT` coordinate must be 0 or between
  1e-100 and 1e100 in magnitude, where Redis takes any finite one (see
  [SEARCH.md](SEARCH.md)).
  `GEO` fields, `@field:[lon lat radius unit]`
  and `GEOFILTER` answer as in Redis 8.10, a document whose `GEO` field holds
  no point being left out of the index and counted in
  `hash_indexing_failures`; FT.INFO reports the failures under `Index
  Errors`, not per field (`field statistics`). Query
  `TIMEOUT` (or `search-timeout`) cuts a query short; `ON_TIMEOUT` or
  `search-on-timeout` chooses a partial reply with a warning, or an error.
  With neither set a query has no time limit, where Redis's default is
  500 ms, so `FT.CONFIG GET TIMEOUT` answers `0` and Redis `500`.
  `FT.CREATE … FILTER <expr>` restricts an index to matching documents
  (using the same expression engine as `FT.AGGREGATE`). `INT8`
  and `UINT8` vectors aren't supported. Scores, `NOFREQS`, `PHONETIC`
  (`dm:en`, `dm:fr`, `dm:pt`, `dm:es`: the codes and the scores), the `~` and
  `-` of dialect 1 and the way `FT.AGGREGATE` writes numbers (12 significant
  digits) were compared with Redis 8.10.2 on the same data, and are its,
  but for these differences:
  - Scores: three of the compared queries differ from Redis's in the last
    digit, all of three words (`apple cherry banana`: `SCORER BM25` on two
    indexes, and the default scorer on one with field weights; the order
    Redis adds the terms in); `TFIDF`, `TFIDF.DOCNORM` and `BM25` of three or
    more words, one of which has a stem, can differ in the proximity factor;
    a fuzzy term scores one of the document's words it matches, which one
    can differ (see `vector/score.rs`). Documents with the same score come
    in the order they were written, as in Redis.
  - Limits of that order: `HEXPIRE` of an indexed field leaves the document where it is; with KNN and `k` below the number of vectors at the same distance, which of those are returned is not decided by the order they were written in; with `aof-preamble no`, the order after an AOF rewrite is that of the rewritten file; `FT.HYBRID` does not use it; a replica fed from its master's stream can order level documents written at the same time from different connections otherwise than its master, so a `LIMIT` page that ends among them can differ; an index of vector fields only keeps the order of the keys; the documents written after an `FT.CREATE` while its first walk is still filling the index, saved in that window, load in the order of their keys. A `RENAME` keeps the document's place, as in Redis. `FT.AGGREGATE` gives groups in the order of their first documents written.
  - Dialect 1: a field modifier applies to the bare words that follow it
    (`@title:a b` is `@title:(a b)`) in Redis, to the first only here;
    `=> {$weight: …}` on a clause is accepted but does not weigh it (and is
    refused with a space after `=>`); `$phonetic: false` on a group
    (`@p:(a b)=>{…}`) does not score as Redis does; the text of a syntax
    error and its offset differ.
  - After a document with a `PHONETIC` field is changed or deleted, Redis
    keeps counting it in the frequency of the code term until its index
    cleanup has run, so scores differ until then; here the count is
    exact.
  - `FT.SEARCH RETURN` shows a NUMERIC field as it was stored (Redis writes
    it as a double) and a `KNN` distance as the shortest text of a 32-bit
    float (Redis, 12 significant digits); `FT.AGGREGATE` with a `GROUPBY` and
    no `LIMIT` returns every group (Redis, 10); in the expressions of `APPLY`
    and `FILTER`, `-x`, `a+b` with no space and `round`/`pow` are accepted
    (Redis refuses them), a text that is not a number is
    0 in arithmetic and on no side of a number in `<` and `>` (Redis refuses
    both), the text `0` is false as a condition (Redis, true), a character
    that is no part of an expression
    and a quote that is not closed are errors (Redis can pass over them), the
    escapes of a string are read once (Redis reads `"a\\*"` as `a*`),
    `"price $5"` finds a document that holds `price $5` (Redis, from dialect 2
    on, looks for the word `$5`, which no document is split into),
    `SORTBY` on a TEXT field of numbers
    sorts them as numbers (Redis, as text); `COUNT_DISTINCTISH` is exact and
    `TOLIST` lists in the order the values came, where Redis's order is its
    own; `QUANTILE` is exact (the value at rank `ceil(q * n)`), which is what
    Redis gives for a small group, while for a group of thousands of values
    (4,000 were compared) Redis's answer is an estimate, close to it but not
    the same.
  - `FT.SPELLCHECK` scores a suggestion by the documents that hold it over
    the documents in the index. Redis counts each time the term was indexed,
    so writing a document again raises the score: with `sp:1` holding
    `hello` and `sp:2` `world`, `FT.SPELLCHECK sp helo` scores `hello` 0.5,
    and after `HSET sp:1 t hello` twice more Redis scores it 1.5.
  - Without `RETURN`, `FT.SEARCH` gives a hash's fields in the order of
    their names. Redis gives the `SORTBY` field first, then the fields in
    the order they first appear across the page's documents, so the order
    of one document's fields depends on which documents share its page.
- A Redis RDB with search index definitions loads without them: run
  `FT.CREATE` again. Bloom filters load (RedisBloom 2.4 and later: Redis
  Stack 6.2 to 7.4, Redis 8), and so do Cuckoo filters, Count-min sketches
  and Top-K sketches. One with other module data (time series, vector sets,
  t-digests) is refused.
- Bloom filters: `COPY` copies one, which Redis refuses. A filter made before
  RedisBloom 2.0 (32-bit hashes) is not loaded. A filter has size limits
  Redis does not have: a client's commands do not make or grow one past
  `bloom-max-filter-bytes` (512 MiB unless raised) or 65,536 hashes in all
  its layers, and none of more than 2048 layers or 600,000 hashes is made,
  grown or loaded. Replication, the AOF and loads are held only to the
  last two, which no filter Redis grows reaches. `BF.MADD`, `BF.INSERT`
  and `BF.MEXISTS` have a per-command limit. What a header, a
  snapshot, an RDB file or a `DUMP` payload says about a filter is checked
  before it is used: one Redis could not have made is refused. Their `DUMP` payloads carry RDB version 9, so every Redis
  since 6.0 can `RESTORE` them.
- Count-min sketches: counts are Redis's exactly (items are placed as
  Redis places them), with counters of 1, 2, 4 or 8 bytes (`CELL_SIZE`).
  1.3.x does not read a sketch whose counters are not of 4 bytes, the
  default, nor apply an increment below 0 (it applies the other items of the
  same command): use them once every node, and every version that may have to
  read the files, is 1.4. `COPY` copies one, which Redis refuses. A sketch has
  at most 134,217,728 counters and 65,536 rows, made or loaded; `CMS.INCRBY`,
  `CMS.QUERY` and `CMS.MERGE` have per-command limits, checked before they
  start. `CMS.MERGE` names its sources as keys (ACL patterns and cluster
  slots apply to them), and needs read permission on them and write
  permission on its destination (Redis checks only the destination,
  and takes read or write permission on it). See [COMMANDS.md](../COMMANDS.md).
- Top-K: with a decay of 1 every answer is Redis's; below 1, which bucket
  decays is left to chance, drawn from a generator each sketch keeps (so
  replicas and the AOF stay identical to the master), and answers are as
  good as Redis's, not bit for bit the same. `DUMP` (Redis's format) does
  not carry the generator: a copy made by `RESTORE`, `MIGRATE` or a slot's
  move starts it afresh, and from then on does not make the choices the
  original would have. Items are binary-safe (Redis
  cuts them at a zero byte in replies). `COPY` copies one, which Redis
  refuses. Size limits (k 65,536, 67,108,864 buckets, 65,536 rows) and a
  per-command limit on `TOPK.ADD`, `TOPK.INCRBY`, `TOPK.QUERY` and
  `TOPK.COUNT`, checked before they start. See [COMMANDS.md](../COMMANDS.md).
- Cuckoo filters are Redis's byte for byte (replies, `CF.SCANDUMP` chunks,
  `DUMP`). `COPY` copies one, which Redis refuses. At most 1 GiB and 99
  sub-filters, made, grown or loaded; `CF.INSERT`, `CF.INSERTNX` and
  `CF.MEXISTS` have a per-command limit, checked before they start, and a
  compaction stops at a limit of its own (a large filter compacts in part,
  where Redis's compaction goes on). A sub-filter over 16 MiB is dumped in
  pieces that follow on, which Redis does not do. See
  [COMMANDS.md](../COMMANDS.md).
- t-digests: answers are approximations within the same bounds as Redis's,
  not bit for bit the same (where nothing is approximated, they are Redis's).
  A query never changes a digest, so `TDIGEST.INFO`'s node counts can differ.
  Their `DUMP` payloads are KiviDB's own (Redis's are refused). A compression
  of at most 100,000; queries of many values and merges have a per-command
  limit. `TDIGEST.MERGE` needs read permission on its sources and write
  permission on its destination (Redis takes read
  permission on the destination for write). See [COMMANDS.md](../COMMANDS.md).
- Sorted-set members can't have their own TTLs. Set member TTLs load from
  Redis 8.12's form, a Dragonfly file's `SADDEX` set, and a KeyDB file's or
  stream's `EXPIREMEMBER` on a set member; a KeyDB file or stream with
  `EXPIREMEMBER` on a sorted-set member is refused, naming the key. Hash
  field TTLs from either load. Dragonfly's Bloom, Cuckoo, count-min and top-k keys and its
  compressed snapshot blocks are refused (save with `--compression_mode=0`).
- KiviDB can't be a replica of a KeyDB primary in active replication
  (`active-replica yes`): the link ends at its first `RREPLAY`, saying so.
  Move that data by RDB file or with `MIGRATE`.
- `JSON.NUMINCRBY` and `JSON.NUMMULTBY` refuse any integer result that does
  not fit an `i64` with `ERR numeric overflow`, and change nothing. Redis
  returns that error too, with three exceptions KiviDB doesn't copy: it
  stores a `u64` for some array elements (`JSON.NUMINCRBY k $[0] 1` on
  `[9223372036854775807]` succeeds), it gives a float for some integers
  above `i64::MAX`, losing precision, and it can leave a multi-match path
  half done ([#536](https://github.com/kividbio/kividb/issues/536)).
- A JSON array of 8 or more numbers, all integers that fit an `i64` or all
  floats, is held packed, as Redis packs such arrays: 8 bytes an element,
  4 for floats that are exactly `float32` values (an embedding written as
  doubles). Replies are the same whichever way an array is held, and
  `JSON.DEBUG MEMORY` and `MEMORY USAGE` report the bytes it takes held so.
  Redis also holds small integers in fewer bytes; KiviDB holds every
  integer of a packed array in 8
  ([#1001](https://github.com/kividbio/kividb/issues/1001)).

**Server and introspection**
- `timeout` closes an idle client as Redis 8.10 does, and leaves the same
  clients alone: replicas and a replica's link to its master, `MONITOR`,
  clients blocked in a command, and subscribers. It is checked once a
  second for every client. A client in the middle of a long command is not
  idle; Redis, which runs one command at a time, does not look while one
  runs. `tcp-keepalive` sets the probe interval to a third of its value and
  three probes where the system lets them be set (Linux, macOS, FreeBSD;
  on Windows the interval only), as Redis does on Linux; a `CONFIG SET`
  applies to connections accepted after it, as in Redis.
- Where `timeout` differs from Redis 8.10: a client that ran a command for
  longer than `timeout` is given a full `timeout` from the end of that
  command (Redis closes it right after its reply); a client that does not
  read its replies counts as busy, and is bounded by
  `client-output-buffer-limit` rather than by `timeout`; and a client that
  has sent `REPLCONF` is taken for a replica in its handshake and left
  alone.
- `replica-serve-stale-data no` answers `-MASTERDOWN` as Redis 8.10 does, with
  the commands the Redis command table flags `stale` still answered.
  Differences: a script (`EVAL`, `EVALSHA`, `FCALL` and their `_RO` forms)
  is refused whatever its flags, where Redis runs one with
  `#!lua flags=allow-stale` (or a function registered with `allow-stale`);
  while a replica loads the dataset of a full sync it answers
  `-LOADING`, where Redis answers `-MASTERDOWN`; and inside `EXEC` each
  queued command is checked as it runs, so if the link goes down part way
  through, the later commands answer `-MASTERDOWN` (Redis runs the whole
  queue once `EXEC` has started).
- `HELLO` and `INFO`'s `redis_version` report the Redis release KiviDB
  follows (`server: redis`, `version: 8.10.0`), as Dragonfly does, so that
  clients use what that release has: redis-py's and Jedis's client-side
  caches need Redis 7.4 or later. KiviDB's own release is `kividb_version`,
  in `HELLO` and in `INFO`. `INFO` also has `valkey_version:9.0.1`, for
  clients that gate on the Valkey release (Open WebUI's Valkey vector
  store wants 9.0.1 or later); `HELLO` says `redis` only.
- `enable-debug-command` is Redis's, `no` by default from 1.3.0 (1.2.2 and
  earlier ignored it): `DEBUG` is refused with Redis's error unless the
  server started with `yes`, or with `local` and the client is on loopback
  (KiviDB has no Unix socket). Inside `MULTI` the refusal discards the
  transaction, as in Redis. `CONFIG SET` refuses it, whatever the value, as
  Redis does. One difference: a user whose ACL does not allow `DEBUG` gets
  `NOPERM` (Redis checks the setting first).
- `enable-protected-configs` and `enable-module-command` are accepted, in
  the config file and by `CONFIG SET`, and change nothing: KiviDB has no
  protected configs and no modules.
- `MEMORY USAGE` is an estimate; `MEMORY MALLOC-STATS` is a stub.
- `keyspace_hits` and `keyspace_misses` of `INFO stats` count a key a read
  command looks up as Redis does: a hit when the key is there (whatever its
  type, and whether or not the member, field or index asked for is in it), a
  miss when it is not; commands that write count neither, except for the
  keys they read first, as in Redis (`BITOP`'s sources, `PFMERGE`'s keys,
  the source of `GEOSEARCHSTORE`, `SORT ... STORE`, the set and sorted-set
  `STORE` forms). `XREAD` and `XREADGROUP` count each stream twice, as Redis
  does; the keys `SORT`'s `BY` and `GET` patterns name count too. Known
  differences from Redis 8.12: `TS.MGET`, `TS.MRANGE` and `TS.MREVRANGE`
  count nothing (Redis counts 2 hits for each series a filter matches);
  `LINDEX l notanint`, and a `WEIGHTS`, `AGGREGATE` or `LIMIT` that does not
  parse in `ZUNION`, `ZINTER` or `ZINTERCARD`, count nothing, where Redis
  counts the key it looked up before it refused the argument.
- `OBJECT IDLETIME` is `0` unless a `maxmemory-policy` that uses it is set,
  or `key-access-tracking yes` is (Redis always keeps it; the setting costs
  about 70 to 120 instructions a command, 1.8 to 3.3% of a pipelined `GET` or `SET`).
- `CLIENT NO-TOUCH`: the client's reads leave a key's idle time and LFU
  count alone, and `TOUCH` still touches, as in Redis. Its writes count as
  uses of their keys, and so do the keys a script declares when the client
  runs one that may write (`EVAL`, `EVALSHA`, `FCALL`); in Redis a
  `NO-TOUCH` client's write to a key that is already there, or its script,
  leaves the key's use alone, and only a key it creates is marked used.
- `client-output-buffer-limit`'s replica hard limit is
  `repl-replica-max-backlog-bytes` (0: no limit, which lifts
  `repl-replica-sync-max-backlog-bytes` too); during a full sync a replica
  is held to `repl-replica-sync-max-backlog-bytes` instead. A replica has no
  soft limit by default (`slave 268435456 0 0`; Redis: 64 MB for 60
  seconds), on purpose: a burst a replica comes through should not become a
  full resync of a large dataset. One that is set holds only once the
  replica's queue has been under it after its full sync or partial resync.
  A redis.conf line `client-output-buffer-limit replica 256mb 64mb 60` turns
  it on, and overrides a raised `repl-replica-max-backlog-bytes` earlier in
  the file (the last line wins). The limits count the bytes waiting, not
  the allocator's rounding of them.
- A `GET` of 64 KB or more is written from the value itself. `omem` in `CLIENT LIST` and
  `mem_clients_normal` in `INFO` count that value for each client being sent it, though they
  share it: their sum can be more than the memory in use. `used_memory` and
  `mem_clients_normal` show the room reserved for a large value on its way in a `SET`, 32 MB
  at most before that much has come; `maxmemory` does not count what has not come.
- `MONITOR` shows every command once, as Redis does: nothing is dropped.
  A monitor that reads more slowly than commands run has what it has not
  read kept for it, held to `client-output-buffer-limit normal` (the class
  Redis counts a monitor in; no limit by default, as in Redis); past that
  limit it is disconnected, with `Client id=… closed: it is in MONITOR and
  … bytes behind` in the log and `client_output_buffer_limit_disconnections`
  counted; what it has not read shows in its `omem` in `CLIENT LIST`.
  Every monitor sees the same order, a connection's commands always in the
  order it sent them, and time stamps in the order of the lines (they are
  read from the system clock, so they go back only when the clock is set
  back, as in Redis). A command is shown when it is called, before it runs;
  Redis shows it once it has run. So a script's `EVAL` is shown before the
  commands it calls (Redis: after them), `SELECT` is shown with the
  database it was called in (Redis: the one it selected), and two
  connections' commands on one key that arrive at nearly the same moment
  on two worker threads can have run in the other order than they are
  shown; Redis, with one thread, has no such moment. `AUTH` and `HELLO …
  AUTH` are not shown at all (Redis shows them with the password as
  `(redacted)`). A monitor that falls behind is closed once what it has not
  read passes `client-output-buffer-limit normal` (see
  [ERRORS.md](ERRORS.md)), rather than shown only part of what ran.
- A replica doesn't enforce `maxmemory` on what its master sends. A replica
  of a KiviDB master older than 1.1.3 expires keys by its own clock (such a
  master sends no `DEL` for the keys it expires). A replica of a 1.2.0
  master, and a 1.2.0 replica, expire hash fields by their own clock (1.2.0
  sends no `HDEL` for the fields it expires, and a 1.2.0 replica does not
  wait for one).

**Cluster**
- `FT.SPELLCHECK`, `FT.PROFILE` and `FT.SYNDUMP` answer from the node
  they're sent to.
- `FT.HYBRID` is refused in a cluster of more than one master ("FT.HYBRID is
  not supported across a cluster's masters yet"), where Redis answers it
  from every shard: one node's answer would be part of the cluster's. A
  cluster of one master answers it.
- Without `tls-cluster`, traffic between nodes is unencrypted, as in Redis.
- KiviDB nodes cluster only with KiviDB nodes.
- A master that starts serves its slots once it knows that no other node
  has taken them over while it was down. Until then it answers commands on
  its keys, reads on a `READONLY` connection included, and searches with
  `CLUSTERDOWN The cluster is down`, `CLUSTER INFO` says
  `cluster_state:fail`, and a replica that asks for its dataset is told to
  ask again (`LOADING`). So it answers writes that name no key too
  (`FLUSHALL`, `FUNCTION LOAD`), which Redis runs while the cluster is down;
  `SCAN`, `KEYS`, `RANDOMKEY` and `CLUSTER GETKEYSINSLOT` are answered from
  what the node holds, as in Redis. Redis waits two seconds after every
  start; KiviDB asks every node it knows:
  - When all of them say that its slots are its own, it serves at once, a few
    milliseconds after the start. A node that the others hold failed is left
    out.
  - Else, with a node that does not answer or is of a version before 1.3.1,
    it serves two seconds after so many masters have answered that a majority
    of them cannot have elected a replica without one of those knowing: one
    other master of 3 or 4, two of 5 or 6; none in a cluster of 1 or 2.
    Without them it goes on waiting, as the cluster is down without its
    majority; with `cluster-require-full-coverage no`, for two node timeouts.
  - While a node says that a replica of it may be taking over (it is held
    failed, or a vote was given), it waits until one has, or until no node
    says so: two node timeouts as a rule, and up to four when a vote was given
    late.
  - While a node says that another one owns its slots, it waits until it has
    heard that one. If the node named is up, and a replica (it restarted
    before it had saved that it is a master), run `CLUSTER FAILOVER TAKEOVER`
    on it: it has the writes made since. Only if it is gone for good, remove it
    with `CLUSTER FORGET` on every node, or run `CLUSTER BUMPEPOCH` here to
    serve what this node holds.
  - A cluster of one node, a node without slots and a replica do not wait.

  What remains possible: a write acknowledged after those two seconds is
  undone if a new owner exists that this node cannot reach and that none of
  the nodes that answered has heard of (a `CLUSTER FAILOVER TAKEOVER` on the
  far side of a network partition, for example). So is one acknowledged by a
  master that stops during a `CLUSTER FAILOVER` and is back before its replica
  has caught up and taken over. In a rolling upgrade, fail each master over to
  a replica first: a master restarted in place answers `CLUSTERDOWN` for two
  seconds while a node of an earlier version is in the cluster.
- `cluster-node-timeout` is read only at startup: `CONFIG SET` refuses a
  new value, where Redis takes it at runtime. Set it in the config file or
  with `--cluster-node-timeout` and restart the node. The announce settings
  (`cluster-announce-ip`, `-port`, `-bus-port`, `-hostname`,
  `-client-port`, and Valkey 8's `-client-ipv4` and `-client-ipv6`) and
  `cluster-require-full-coverage` can be changed at runtime, as in Redis.
- `cluster-announce-client-ipv4` / `-ipv6` (Valkey 8): a client is told the
  address for the family of its own connection, as in Valkey; one that
  reaches a node listening on `::` over IPv4 (an IPv4-mapped address) counts
  as IPv4. They travel in a node's own heartbeats (the bus's flags
  string, not Valkey's ping extensions; never in gossip, as in Valkey), and
  are not saved in `nodes.conf`: a restarted
  node tells clients a peer's own address until that peer's first heartbeat
  (about a second).
- Keys a master holds of slots it does not serve (left, for example, on a
  replica promoted after its master crashed right after handing slots over
  in an atomic slot migration) are not deleted on their own. KiviDB logs a
  warning, reports them in `INFO cluster` (`cluster_orphan_slots`,
  `cluster_orphan_keys`) and `CLUSTER ORPHANSLOTS`, and deletes them when
  told with `CLUSTER DROPORPHANS`, which only runs on a master, for slots
  another master that is up owns, with no migration of them under way, and
  deletes only the keys that owner, asked directly, says it has. Both commands
  are KiviDB's own: Valkey's `CLUSTER FLUSHSLOT` deletes any slot's keys,
  the node's own included, and Redis's `SFLUSH` only those of slots the
  node owns. See [COMMANDS.md](../COMMANDS.md#keys-of-slots-a-master-does-not-serve).
- A replica promoted after its master died part way through an atomic slot
  import deletes what the import brought, as Redis 8 does, which tells its
  replicas of the import in the stream (`CLUSTER SYNCSLOTS CONF ASM-TASK`).
  Unlike Redis, which deletes every key of the import's slots the node does
  not own (and does so too when an import begins), KiviDB keeps the keys
  that were there before the import, and deletes only once the slot's
  owner, asked directly, says it owns the slot and is not moving it. The
  message (`KIVIDB.IMPORTS`) is KiviDB's own, sent only to replicas that ask
  for it with `REPLCONF capa slot-imports`, and is not part of the stream.

**Performance**
- Many clients writing to **one key** are slower while something follows the
  write stream (a replica, the replication backlog, a backup): about 210,000
  writes a second against 1.1 million without, on 8 CPUs. Writes spread over
  many keys aren't affected.

## Commands not implemented

KiviDB answers these as unknown commands. Redis 8.12.2 has them:

- `TRIMSLOTS` and `RESTORE-ASKING`
- `JSON.NUMPOWBY`
- the older search commands `FT.ADD`, `FT.DEL`, `FT.DROP`, `FT.GET`,
  `FT.MGET`, `FT.SAFEADD`, `FT.SUG*` and `FT.SYNADD`

[COMMANDS.md](../COMMANDS.md#not-yet-supported) lists the rest, down to
single options. If something you rely on behaves differently from Redis and
isn't listed here, please
[open an issue](https://github.com/kividbio/kividb/issues/new/choose).
