# 1.3.0 regression suite

Every performance, latency or memory improvement in 1.3.0 gets a suite here: a
re-runnable harness, the numbers it recorded, and a gate that fails when a
later build loses the improvement. Each suite measures three engines on the
same machine, one server at a time:

- **v1.2.2**: the release tarball from GitHub, checked against the release's
  `SHA256SUMS.txt`. It never changes, so "how much better than 1.2.2" can be
  measured again on any machine, in the same session.
- **candidate**: the build under test (a binary, or a release tag).
- **Redis 8.10.x** (8.10.2 by default), for the gates that compare with Redis.

Suites 01-13 cover every measured gain in the "What 1.3.0 changed" table of
`docs/PERFORMANCE.md`; see [Not covered](#not-covered) for what is left out
and why.

| suite | issue / fix | what it measures |
|---|---|---|
| `01-scan-match` | #751 / #769 | full `SCAN` iterations over 2,002,000 keys (`MATCH schedule:*`, no `MATCH`, `*:1*`, `COUNT 10000`), `KEYS schedule:*`; `HSCAN`/`SSCAN`/`ZSCAN` of 200k-element collections as guard rows for #770 |
| `02-growth-ping` | #752 / #780 | worst `PING` while 8M keys are loaded in 2,000-`SET` pipelines; Tokio, and io_uring with `--threads 1`; `FULL=1` adds 17.5M keys with `EX` |
| `03-give-back` | #753 / #763 | RSS 1.5, 5 and 15 s after deleting a 3M-field hash, `HDEL` of 1M fields, and a mixed churn |
| `04-long-commands` | #754 / #757, #762 | `KEYS` over 2M keys, `SCAN COUNT 2000000`, `DEL` of a 3M-field hash, each with 4 `PING` probes; Tokio and io_uring (`--threads 2`), and io_uring with one ring (`uring1`, `--threads 1`: every probe on the command's thread), which also runs `DEL` of the hash and another key (the command gate held alone) and `HGETALL` of a 1M-field hash, with `GET` and `SET` probes on random keys beside the `PING`s; `min_cpus=8`, recorded on a `Standard_D8s_v5`: runs with `--min-cpus-only` on one (the D4s_v5 run does not run it) |
| `05-stream-memory` | #639 / #683 (#713) | `used_memory` per stream entry: 1M one-field entries (and RSS), 200k entries of five shared fields, five unique fields, one 200-byte value; `XADD`/`XRANGE` rates as cost guards |
| `06-stream-consumers` | #637 / #736 | 200k pending over 50 consumers: `XINFO CONSUMERS`, `XPENDING` summary and per consumer, `XREADGROUP` history; `XADD` rate while `XINFO CONSUMERS` is polled every 50 ms; bytes per pending entry |
| `07-save-ping` | #605 / #696 | worst `PING` during a `SAVE` of 1.5M keys, Tokio `--threads 1` |
| `08-ft-info` | #590 / #727 | `FT.INFO` of 1,000-document indexes (TEXT, vectors alone) beside 5.4M keys; `SET` rate beside 4 `FT.INFO` pollers; `HSET` and bytes per document of a vector-only index as cost guards |
| `09-vector-sets` | #697 / #730, #710 | runs `../vector-sets/bench.py`: bytes per vector and recall@10 of 50,000 768-d vectors in `Q8` and `BIN` (a set of 4,096 or more elements holds an HNSW graph since #710, so these bytes include it); `VSIM` q/s and `VADD` a second of 10,000 `Q8` and f32 vectors from 8 clients, `VSIM` through the graph; recorded on master `5da74c98` (`results/master-5da74c98-09-record-d4s_v5`) |
| `10-redisvl` | #767 / #779 | the RedisVL 0.32.0 harness of `benchmarks/redisvl-compat/` (67 checks), in its own venv |
| `11-migrate-conns` | #726 / #733 | connections the target of 2,000 `MIGRATE`s receives (a second server of the engine) |
| `12-search-fanout` | #723 / #725 | 3-master cluster on one VM: connections each other master receives for 2,000 `FT.SEARCH` calls |
| `13-cluster-reshard` | #294 / #724 | 3-master cluster on one VM, 3M keys: `redis-cli` 7.0.15 `--cluster reshard` of 1,000 slots. Gate: the time at most 0.10 of v1.2.2's in the same run (`reshard_gate_s`; the time in seconds, `reshard_s`, is shown, not gated: most of it is `CLUSTER SETSLOT NODE` waiting for a synced save of the cluster configuration, so it follows the host's disk) |
| `14-sinter-big-small` | #759 | `SINTER`/`SINTERCARD`/`SINTERSTORE`/`SDIFF` of a 1M, 5M and (`FULL=1`) 20M-member integer set with a 4,096-member one; `SDIFFSTORE big small` as a cost guard; worst `SADD` to the small set during `SUNION big small` (Tokio, 1M) |
| `15-brpop-many-keys` | #758 | jobs/s delivered to 1,000 and 4,000 workers each in `BRPOP` over 270 queues (and 1,000 over one queue, a guard) while 200 `LPUSH`es go out every 0.1 s; PING p99/max beside it; jobs lost (exactly 0) and clients left blocked after the workers go (0) |
| `16-random-sample` | #839 | `ZRANDMEMBER` / `HRANDFIELD` of a sorted set / hash of 100, 10,000 and 1,000,000 members, with no count, 1, 10, -1, -10, `WITHSCORES` / `WITHVALUES`: microseconds a call (mean of 150-3,000 calls, median of 3 rounds) and the replies checked (length, distinct for a positive count) |
| `17-set-memory` | #297 (step 1), #764 (step 2) | `used_memory` per set member, 1,000,000 members in sets of 10, 100, 1,000 and 100,000, and one set each of 1M, 3M, 3,211,264 and 3,211,265 members (either side of a doubling of the table): 14-byte strings (`membr:<i>`) and integers (`0`..`n-1`); `OBJECT ENCODING` of each size recorded exactly |
| `18-mastodon-feed-fanout` | #849 | Mastodon's home-feed fan-out (FeedManager mix: `ZADD`, `ZREMRANGEBYRANK 0 -801`, `ZREVRANGE 40 40 WITHSCORES`, `ZSCORE`, `EXISTS`, `ZREVRANGEBYSCORE ... LIMIT 0 20`, `ZRANGEBYSCORE`) over 20,000 feeds of 800 members with memtier_benchmark at 200 and 500 connections: ops/s and the timeline read's p50 against Redis and v1.2.2, p99 shown beside them; the same mix paced at 200k requests a second, its read p50 against v1.2.2; `used_memory` and bytes per member; recorded on a `Standard_D8s_v5` (see [the run](#recorded-run-suite-18)) |
| `19-hash-memory` | collection storage step 2, #764 (step 3) | `used_memory` per hash field, 1,000,000 fields in hashes of 10, 100, 1,000 and 100,000, and one hash each of 3M, 3,211,264 and 3,211,265 fields (either side of a doubling of the table): 14-byte fields (`field:<i>`) with 32-byte values, plain and with one field TTL a hash; `OBJECT ENCODING` of each size recorded exactly (`listpack`, `listpackex`, `hashtable`); `small-table`: 200,000 hashes of six fields with one 1,822-byte value (the long value forces a hash table at six fields), `used_memory` and RSS a hash (`used_per_key_small_table` 1 %, `rss_per_key_small_table` 10 %) and its encoding recorded exactly; recorded on a D8s_v5 with the default-features (glibc) candidate and the v1.2.2 and Redis 8.10.2 binaries (`results/s19-b510-d8s_v5`; the `small-table` case and a re-record of the rest in `results/pr-1067-19-record`); `min_cpus=8`, recorded on a `Standard_D8s_v5`: runs with `--min-cpus-only` on one (the D4s_v5 run does not run it) |
| `20-envoy-ratelimit` | #849 | envoyproxy/ratelimit's pipelined `INCRBY` + `EXPIRE` pair on one key (memtier_benchmark, `--pipeline 2 --transaction`, 100,000 keys) at 200 and 500 connections: ops/s against Redis, p99 shown beside it, and keys left without a TTL (must be 0); on Linux the server and the client are pinned to separate halves of the CPUs; recorded on a `Standard_D8s_v5` (see [the run](#recorded-run-suite-20)) |
| `21-list-memory` | #297 (step 3) | `used_memory` per list element, 1,000,000 32-byte elements in lists of 10, 100, 1,000 and 100,000, packed in chunks; the same made plain (an element over 1,024 bytes pushed and popped first) as guard rows; the same sizes with 6-byte elements (job ids); one list of short elements as a queue leaves it: BullMQ's wait list (ids 1 to 200,000 pushed one `LPUSH` at a time), 200,000 ids after ten full rotations (`LPUSH` one, `RPOP` one), and 1,000,000 drained to 100,000 three times, with `MEMORY USAGE` over the growth of `used_memory` beside each (info); `OBJECT ENCODING` of each size recorded exactly |
| `22-scan-large-count` | #884 | Argo CD's `SCAN <cursor> MATCH revoked-token\|* COUNT 10000` over 40,000 keys of 50 KB that it never matches (`--threads 4`): microseconds a call, client side and the server's own (`INFO commandstats`), calls and keys returned (exactly 0) for a full iteration, and the p99 of four `PING` probes while four other connections loop the same `SCAN` |
| `23-pubsub-pattern-fanout` | #851 | socket.io's Redis adapter: 48 `redis-benchmark` connections `PUBLISH` 200-byte messages to `socket.io#/#room<n>#`, 16 subscribers `PSUBSCRIBE socket.io#/#*` (`pattern`) or `SUBSCRIBE` one channel (`channel`, the plain fan-out guard): messages delivered a second until every subscriber has all of them, messages lost (exactly 0), and the p99 of a probe's own messages from publish to receipt |
| `27-ratelimit-restarted` | #894 | envoyproxy/ratelimit's checks (`INCRBY` + `EXPIRE` on two keys, four commands in one write, 65 connections with 2 ms of the limiter's own time after each) beside 100 connections of pipelined `INCRBY` + `EXPIRE` pairs at 0, 50k and 100k commands a second, on a server restarted from its own snapshot of 100,000 keys (KiviDB keeps the replication backlog then: `repl_backlog_active` is kept in the raw data); of the 4 vCPUs the server on 0 and 2 (`--threads 2`), the checks on 1, the load on 3: checks a second and their p99, every row gated; recorded on a D4s_v5 (`results/pr-894-d4s_v5`). Needs a C compiler (`lib/ratelimit_load.c`). The issue's own shape, with the clients on CPUs of their own up to 300k, needs 8 CPUs: run the suite's load by hand as the PR describes |
| `24-snapshot-size` | #879 | `SAVE` of #879's dataset (`DEBUG POPULATE 6000000 k 150`) and of a collections mix (200,000 hashes of 10 fields, 50,000 each of sets, sorted sets and lists of 20), each twice: `-default` (the candidate as it starts, `rdbcompression no`) and `-yes` (the suite sets `CONFIG SET rdbcompression yes` on the candidate): the snapshot's size, the `SAVE` time (median of 3 after a warm-up) and the time a new server takes to load it (best of 2). Gates: `-yes` keeps 60 % of the size gain over v1.2.2 and #879's dataset within 1.5x of Redis's `dump.rdb`; `-default` within 1 % of v1.2.2's size; the save at most 2.5x v1.2.2's time, the load 1.5x |
| `25-centrifuge-scripts-publish` | #900 | centrifuge v0.40.1's history scripts with the arguments its broker sends (30-day meta TTL), whose 2-3 keys carry no hash tag (each runs alone, on the script-runner thread): `EVALSHA` of `broker_history_list.lua` and `broker_history_add_list.lua` from 16 connections (`scripts`, the `lua,tls` builds); `PUBLISH` to 1,000 channels nobody subscribes to, beside 4 idle subscribers, from 1 connection and from 8, pipeline 16 (`publish`): calls a second counted by the server; a round with any error reply, or a history list of the wrong length, fails the suite. Gates: 10 % and at most 1.05x worse than v1.2.2 in the same session (for now 1.08x for the 8-connection `PUBLISH`, where master is behind v1.2.2 with matching compilers; to go back to 1.05x when that gap is fixed) |
| `26-vector-sets-ann` | #627 | Vector sets on real embeddings (glove-100, and Cohere's Wikipedia text embeddings at 768 dimensions; 100,000 vectors, and 1,000,000 with `VSET_1M=1`), `Q8` on every server, cosine: `VADD` a second (pipelined, 4 clients), `used_memory` and RSS a vector, then `VSIM ... COUNT 10 EF <ef>` at the first EF whose recall@10 against exact results is at least 0.95 (matched recall, not matched parameters): queries a second and p99 at 1, 16 and 100 connections. Redis 8.10.2 measured the same way, and Garnet v2.2.13 (`$GARNET_SERVER`, `--enable-vector-set-preview`, a preview) in Redis's run, kept in `raw["garnet"]`, not in rows. Gates: `VADD` at least 10x Redis, bytes a vector at most 0.8x, recall at least 0.95, q/s within 25 % of recorded |
| `28-ft-hnsw` | #760 | `FT.CREATE ... VECTOR HNSW` (384-d, COSINE, M 16, EF_CONSTRUCTION 200) and 50,000 random documents written by one client in pipelines of 1,000: documents a second until all are in the graph (FT.INFO `hnsw_backlog` 0); recall@10 against exact and one client's KNN q/s and p99 at `EF_RUNTIME 100`; RSS a document. `pipeline`: the candidate as it starts (`search-index-threads auto`: no helper on the D4s_v5, below 8 CPUs), build within 10 % and at most 1.05x slower than v1.2.2 in the same session. `pipeline-n3`: the candidate with `--search-index-threads 3` (`auto` on 8 CPUs), build within 10 %, 60 % of the gain over v1.2.2 and at most 1.5x Redis's time when `REGRESS_REDISEARCH_SO` points at the query engine module. Both: q/s within 10 %, recall within 2 %, RSS 5 %. `beside` (`--threads 2`, the server on CPUs 0 and 2, so `auto` starts no helper; memtier GET/SET on 1, the loading client and a KNN probe over 8 connections on 3; 20,000 documents, then five rounds of 20 s): GET/SET p99 beside the build and the probe's fastest connection's KNN p50 beside the ingest, each at most 2x v1.2.2's in the same session and within its recorded value (50 % + 0.5 ms, 30 % + 0.2 ms); documents and GET/SET a second shown. Needs memtier_benchmark. Recorded on a D4s_v5 (`results/pr-942-d4s_v5-r3`) |
| `29-unpipelined-commands` | 1.3.0 regression, never released | an API gateway's per-request commands (Tyk's) sent one at a time from 64 connections (`redis-benchmark -c 64`, no `-P`), io_uring and Tokio, against `--threads 1` (`uring1`, `tokio1`) and `--threads 2` (`uring2`, `tokio2`): `SET` of 385 bytes, `GET`, `INCR`, `PTTL`, `PUBLISH` of 177 bytes to no subscriber, a second each from the server's own `total_commands_processed`; the server pinned to its first CPUs, the client to the next (at most 6). Gate: each rate at most 1.05x worse than v1.2.2 in the same session; a row where the client used 95 % of its CPUs is shown, not gated (on a `Standard_D4s_v5`, the two-worker rows); `min_cpus=4`: not run on a smaller machine |
| `30-script-call-cost` | #901 | server CPU per call and calls a second of short scripts by `EVALSHA` (`redis-benchmark`, 32 connections, one KiviDB worker): Tyk's sliding-log limiter over 5,000 keys of 144 members, the compare-and-delete lock release of #880 on keys another owner holds, and `return 1`, each also with its keys under a hash tag. Needs a `lua,tls` candidate (`--candidate-full`, #921). Gates: CPU per call within 10 % of the recorded value and at most 0.93x v1.2.2's for Tyk, 1.03x for the others; calls a second 10 % |
| `31-zset-memory` | #825, #297 (step 4), #875 (storage half) | `used_memory` per sorted-set member, once settled, 1,000,000 members in sets of 10, 100, 128, 129 and 1,000, and one set each of 100,000 and 3,000,000: 14-byte members (`membr:<i>`), scores whole (`int`) or with a fraction (`float`); `OBJECT ENCODING` of each size recorded exactly (`listpack` up to 128, `skiplist` past it); every size keeps 60 % of its gain over v1.2.2; recorded on a D8s_v5 (`results/s31-branch-d8s_v5`); `min_cpus=8`, recorded on a `Standard_D8s_v5`: runs with `--min-cpus-only` on one (the D4s_v5 run does not run it) |
| `32-default-threads` | #903 | the default worker count itself: unpipelined `GET` (50 connections), `SET` pipeline 16, suite 05's `XADD` and suite 23's pattern fan-out, each with no `--threads` and with every explicit count from 1 to the CPUs, server and clients sharing the machine; `<row>_default_vs_best` (default / best) recorded but informational (the default is the CPUs minus two, all of them below four; it may become a gate at 0.90); `pubsub_lost` exact |
| `33-ft-aggregate-groupby` | #761 | #761's 2,000,000 hashes (`name TEXT email TAG communityNumber NUMERIC age NUMERIC`, pipelines of 2,000): `FT.AGGREGATE userIdx * GROUPBY 1 @communityNumber REDUCE COUNT 0 AS n LIMIT 0 10`, the same with `REDUCE AVG 1 @age` and `SORTBY 2 @n DESC`, and the first over `@age:[20 40]`: median ms of 5 after a warm-up, and the reply's group total (exactly 1000); `used_memory` and RSS once loaded, the peak RSS (`VmHWM`) after the queries, and FT.INFO's memory parts as info rows. v1.2.2 and the candidate only: the VM image's Redis has no Query Engine |
| `34-kong-ratelimit` | #849 | Kong's rate-limiting plugin with `policy: redis`: its per-request script (`incr`, and `expire` when the count is 1; Kong 3.9.4's `usage()`, verbatim) sent as Kong sends it (`EVAL` with the script text) and by `EVALSHA`, on one key, `ratelimit:<route>:<service>:<identifier>:<period_date>:minute`, from memtier_benchmark at 200 and 500 connections over 100,000 identifiers; with the key as Kong builds it (`plain`) and with the identifier under a hash tag (`tag`), in two configurations: `default` (`lua-parallel-scripts yes`) and `serial` (`lua-parallel-scripts no` on KiviDB). ops/s against Redis, p99 shown, keys left without a TTL (must be 0); every call's key checked under MONITOR first, for each way of calling. Gates: at least 1.2x Redis at 200 connections and 1.3x at 500 in every configuration and key form. Needs 8 vCPUs and the `lua,tls` builds (`--candidate-full`) |
| `35-tokio-pipelined-reads` | #432 / #891 | the Tokio loop (`--io-model tokio --threads 1`, the server on the first CPU, `redis-benchmark --threads 3` on the next three, 50 connections): `SET` of 1,024-byte values at pipeline 16 and of 4,096-byte values at pipeline 32, a second from the server's own `total_commands_processed` (median of 3); and one connection with a 64 KiB receive buffer that sends 400,000 `SET`s of 20-byte values (19 MB) in one write before reading a reply: 1 if it is written within 20 s and every reply arrives. Gates: the rates 10 % and 60 % of the gain over v1.2.2 in the same session; the pipeline `>= 1` (v1.2.2 stalls). Recorded on a D4s_v5 (`results/pr-891-d4s_v5`) |
| `36-litellm-ratelimit` | #871 | LiteLLM's proxy rate limiter: its five Lua scripts byte for byte (`litellm/rust/crates/redis-store/src/rate_limits/lua.rs`, main @ 4b12a405; SHA-1s checked against `SCRIPT LOAD`), called as one request calls them, by `EVALSHA`, from memtier_benchmark (`--transaction`: one key and its team a call) at 200 and 500 connections over 50,000 keys: `BATCH_RATE_LIMITER` for one descriptor (one hash tag) and for key + team (two), `CHECK_AND_INCREMENT_BY_N` and `PARALLEL_ACQUIRE` for key + team, and the 13-command per-request mix. A 22-call transcript checked exactly first (window reset, all-or-nothing over the limit, the reconcile, acquire and release, TTLs), and every script call's keys under MONITOR; the candidate must run at least 90 % of its scripts beside others (`INFO stats` `scripts_run_beside_others`), or the suite fails. ops/s against Redis (a floor per workload, see the docstring), p99 shown, keys left without a TTL (must be 0). Needs 8 vCPUs and the `lua,tls` builds (`--candidate-full`) |
| `37-zrandmember-by-count` | #862 | `ZRANDMEMBER` of a large sorted set (a table and a tree) of 1,000, 100,000 and 1,000,000 members: no count, 1, 10, 1000, -10, -1000, each count with and without `WITHSCORES`; the server's own microseconds a call (`INFO commandstats`, reset before each case) and the client's wall time, median of 3 rounds; replies checked (length, distinct for a positive count). Gates: server time 100 % or 3 us (the same build measured 66 and 110 us on two D4s_v5s), and at 100,000 and 1,000,000 at most 3x Redis for counts of ±10 and ±1000; wall time 50 % or 20 us, and at 100,000 and 1,000,000 60 % of the gain over v1.2.2. See [the run](#recorded-run-suite-37) |
| `38-centrifuge-history` | #900 | Centrifuge v0.40.1's untagged list and stream history Lua scripts: reads and appends on one channel and on 16 distinct channels from 16 connections; stream reads take the `XRANGE` and `XREVRANGE` `COUNT 4` arms; 16 idle `SUBSCRIBE` connections remain live. Both explicit `--threads 4` and the server default are recorded, with the server pinned to four CPUs and the clients to the other four on a D8s_v5. Rates are the server's `EVALSHA` calls/s, median of two five-second rounds; current master is the 10 % regression baseline and Redis 8.10.2 is shown beside it. Needs the `lua,tls` builds and 8 vCPUs. |
| `39-bgsave-strings` | #849 | `BGSAVE` while two clients overwrite random keys as fast as they can (kividb.io/blog/redis-bgsave-memory-fork, getsentry/self-hosted#4619): the peak memory from `BGSAVE` to its end (`Pss` summed over the server and the processes it forked, every 50 ms), the memory before, how long the save took and how many writes got through; `small64` is 10,000,000 keys of 64-byte values (about 1 GiB; the published test, 6 million, at the issue's size) and `mixed` is the issue's ~1 GiB of 100 B to 8 KB values. Gates, `small64`: peak at most 0.6x Redis's in the same session, at most 1,536 MiB (the stand-in for "completes in a 1.5 GiB container where Redis fails"; no container is started) and within 15 % of recorded; `mixed`: at most 1.3x Redis's (see [the run](#recorded-run-suite-39-and-40)); the save must succeed. Server on the first half of the CPUs, writers on the other; `min_cpus=8`, recorded on a `Standard_D8s_v5` |
| `40-wp-object-cache` | #849 | a WordPress-shaped object cache (kividb.io/blog/wordpress-redis-object-cache-slow-under-load-how-to-speed-it-up): 1,000,000 string keys of 512 (`d512`) or 2,048 (`d2048`) bytes, `redis-benchmark -c 100 -d D -r 1000000 -t get` and `-t set` with `--threads 4`: requests a second, p50 and p99 against Redis, and the server's RSS and `used_memory` once loaded. Gates: `GET` at 2 KB at least 1.3x Redis in the same session, RSS at most 1.0x Redis's at both sizes, every rate within 10 % of recorded; server on the first half of the CPUs, client on the other; `min_cpus=8`, recorded on a `Standard_D8s_v5` (see [the run](#recorded-run-suite-39-and-40)) |
| `41-ft-hnsw-vs-redis` | #760 | #760's own cases against Redis's query engine in the same session: 50,000 384-d (`d384`) and 200,000 64-d (`d64`) random documents (`score` NUMERIC, HNSW `COSINE M 16 EF_CONSTRUCTION 200`) written by one client in `HSET` pipelines of 1,000, documents a second until all are in the graph; then one client, 5 s a case, `KNN 10`: no filter, `@score:[50 100]` (half) and `@score:[0 2]` (3 %) at the default `EF_RUNTIME`, no filter at 50, 100 and 200 and the wide filter at 50 and 100: q/s and recall@10 against exact; `d64` also KNN p99 beside 500 `HSET`s a second; peak RSS. The candidate as it starts on 8 CPUs (`--threads 4`, `search-index-threads auto`: 7 helpers, all of them linking while the load is all the server does, 3 while it serves). Gates: 10 % (rates), 2 % (recall), 5 % (RSS); and against Redis this session: build at most 1.05x (`d384`) / 1.15x (`d64`) slower, the rows at the same `EF_RUNTIME` at most 1.1x (no filter) / 1.2x (wide) slower with recall at least Redis's, the narrow filter faster than Redis, the default rows at most 2.2x (no filter) / 1.8x (wide) slower (a KiviDB KNN looks at no fewer than 50 candidates, Redis's default at 10), peak RSS at most Redis's. Needs `REGRESS_REDISEARCH_SO` (as `28`); `min_cpus=8`, recall@10 over 1,200 queries (the rates over the first 300); recorded on a D8s_v5 (`results/pr-760-d8s_v5`; the build and recall rows in `results/pr-760-insert-d8s_v5`, see [below](#recorded-run-suite-41-build-and-recall-rows)) |
| `42-alone-scripts-mix` | #880 | plain commands beside scripts on a key with no hash tag, which ran alone when it was recorded (since #1049 the compare-and-delete and Appwrite's limiter keep to their keys and run beside others, so the rows of those scripts measure that; the gates are in the worse direction only): Nextcloud's mix (`GET` 40, `TTL` 15, `INCRBY` 15, `EXPIRE` 15, `EVALSHA` of its compare-and-delete 12, `SETEX` 3) and the same mix with no script, the compare-and-delete alone, Appwrite's abuse limiter (`EVAL`), both on a tagged key too, and Superset's cache and lock (`GET` 85 of 50 KB values, `SETEX` 10, `SET NX EX` 3, unlock 2); memtier, 200 and 500 connections, 100,000 keys (written again before every run): ops/s, p50, p99, p99.9. Gates: Nextcloud's p99 at most 2x the same mix's with no script and 0.75x Redis's in the same session; ops/s at least a floor times Redis's and within 10 % of recorded; server on the first half of the CPUs (`--threads 4`), memtier on the other; `min_cpus=8`, recorded on a `Standard_D8s_v5` (see [the run](#recorded-run-suite-42)) |
| `43-slab-churn` | #240 | memory after the issue's delete/refill churn (1,000,000 keys of 100 B and of 1 KB, 120,000 of 100 B to 16 KB; 10 % and 20 % of the keys deleted and written anew, 3 cycles, 8 pipelining clients): VmRSS and `used_memory` at load, the peak (50 ms samples) and 60 s after, and the peak against the same churn run again with active defrag off; VmRSS after `BGSAVE` and after `BGREWRITEAOF` under 40,000 SETs a second on 2,000,000 keys of 1 KB; GET/SET p99 and p99.9 (memtier, per second, median of three trials) while active defrag runs a pass under reads and overwrites, against the same trial's seconds before it (`min_cpus=8`) |
| `44-vector-sets-hnsw` | #710 | `VSIM` through a vector set's HNSW graph at the defaults every client gets (no `EF` on `VSIM` or `VADD`: Redis's `M` 16, build `EF` 200, search `EF` 100), against Redis 8.10.2's vector sets in the same session: `Q8` on both servers for SIFT (128-d) at 10,000 and 100,000 vectors (1,000,000 with `FULL=1`) and glove-100 and Cohere's text embeddings (768-d) at 100,000 (suite 26's datasets); `NOQUANT` on both for SIFT and Cohere at 100,000; and no option (each server's default: Redis `Q8`, KiviDB f32) for SIFT at 100,000: `VADD` a second (pipelined, 4 clients), seconds until the graph serves `VSIM` (`VINFO` `index-type HNSW`), `used_memory` a vector, recall@10 against exact at the default `EF`, and `VSIM ... COUNT 10` q/s, p50 and p99 at 1, 8 and 50 connections. Gates: recall within 2 % of recorded and at most 0.01 below Redis's this session; q/s within 15 % and at most 1.2x (1 connection) / 1.15x (8, 50) slower than Redis; `VADD` 10 %, bytes 5 % and at most Redis's where both store alike. v1.2.2 (an exact scan) shown. `load_time.py` and `aof_replay.py` in `benchmarks/vector-sets/` measure the graph's rebuild after a restart and an AOF replay. `min_cpus=8`, recorded on a D8s_v5 with `FULL=1` (`results/pr-991-44-d8s_v5`; suite 41 on the final build, whose out-of-line quantized distances leave these rows as they were: `results/pr-991-41-d8s_v5`) |
| `45-json-embedding-memory` | #1001 | 5,000 JSON documents of langgraph-redis's and spring-ai's shape (a 1,536-element float32 `embedding` printed as doubles, about 30 KB of text, and five short fields), written by `JSON.SET` in pipelines of 50, with no index (`plain`), a FLAT and an HNSW (`M 16 EF_CONSTRUCTION 200`) VECTOR index `ON JSON` beside TAG, TEXT and NUMERIC fields: `used_memory`, RSS and `used_memory_peak` growth a document, `MEMORY USAGE` (`SAMPLES 0`) and `JSON.DEBUG MEMORY` of `$.embedding`, whether `JSON.GET` returns the text written (`get_same`), and one KNN 10 query's hits (exactly 10); `plain` keeps in the raw data how each engine prints back numbers in different textual forms, and arrays of floats only (with `-0.0` and `1.0`) and of integers only. Redis 8.10.x runs when `REGRESS_REDISJSON_SO` and `REGRESS_REDISEARCH_SO` name its modules (self-hosted configurations). Gates: `bytes_per_doc` within 5 % of recorded, keeping 60 % of the gain over v1.2.2, and at most Redis's in each configuration; `memory_usage_per_doc` within 5 %; `get_same` and `knn_hits` as recorded; `number_forms_kept` 1 (JSON.GET prints every number list as it does since #473, packed or not). Recorded on a `Standard_D4s_v5` with Redis 8.10.2's `rejson.so` and `redisearch.so` from the `redis:8.10.2` image |
| `46-values-near-slab-limits` | #240 | string values on both sides of each size where their memory changes kind, each size's keys in a server of their own: 1,900 to 2,200 B with 2,016 / 2,028 (an entry in a 64 KiB slab, then a 1 MiB one); 3,500 to 4,500 B with 4,064 / 4,072 (inline, then a block of its own), 4,088 / 4,100 and, shown, 4,048 / 4,056 (the request crosses 4,096 bytes); 24,000 to 28,000 B with 26,192 / 26,208 (the largest slab block, then the system allocator's). VmRSS and `used_memory` per key, SETs a second (8 pipelining clients overwriting random keys, 3 s, median of 7 trials) and server CPU a SET at each size; gates: RSS per key within 3 % of the value plus the smallest overhead, each boundary's SET rate within 3 % (4,064 / 4,072: within 3 % of its recorded value) (`min_cpus=8`) |
| `47-bgsave-collections` | #825 | `BGSAVE` of large collections under writes: `zset` is #825's 20,000 Mastodon home feeds (sorted sets of 800 18-digit status ids; the writer adds a status to a random feed and trims it to 800), `hash` 20,000 hashes of 800 fields (the writer sets a field anew); one writer, pipelines of 40, from 2 s before `BGSAVE` to 1 s after it. The memory before, the peak from `BGSAVE` to its end and the growth (`Pss` summed over the server and the processes it forked, every 50 ms, as suite 39), the slowest `SET` of a probe process sending one every 1 ms during the save (writes are held for the capture), the growth of the server cgroup's `memory.current` and the peak of `Dirty:` in `/proc/meminfo` (the page cache of the spill files and the dump, shown), the dump's size and the save's time. Gates: growth at most 128 MiB (a capture thread hands what it lays out to a spill writer in 1 MiB buffers, 8 MiB of them a thread, #825) and within 25 % or 16 MiB of recorded, peak over idle 5 %, the slowest `SET` within 50 % or 10 ms of recorded and, in both configurations, at most 1.3x v1.2.2's this session; the save must succeed. v1.2.2 (grows by about the dump: +0.45 GiB for `zset`) and Redis shown. Server on the first half of the CPUs, clients on the other; `min_cpus=4`, recorded on a `Standard_D4s_v5` (`results/pr-1009-47-d4s_v5`, Xeon Platinum 8370C, with the `zset` rows; the `hash` rows in `results/hash-capture-47-d4s_v5`, Xeon Platinum 8473C, where the same suite gives `zset` a slowest write of 413.5 ms, v1.2.2 448.8 ms) |
| `48-zset-rank-range` | #875 | one sorted set of 1,000, 100,000 and 1,000,000 members (`membr:<i>`, score i, `--threads 2`): `ZRANK` and `ZREVRANK` of a member in the middle half, `ZRANGE` of 10 from such a rank, `ZRANGEBYSCORE -inf +inf LIMIT <rank> 10`, `ZCOUNT` over a quarter of the set, `ZRANGEBYSCORE <score> +inf LIMIT 0 10`, and the writes `ZADD` of a new member at a random score with its `ZREM`, and a `ZINCRBY` that moves a member past the highest score and back: the server's own microseconds a call (`INFO commandstats`) and the client's wall time (reads), median of 3 rounds (writes: 2,000 pairs a round, 7 rounds: the server counts each call in whole microseconds, and a write takes one or two); replies checked in the timed rounds (a rank, a count, a range's first member) and, outside the timing, the first 100 calls of each case compared whole with replies worked out from the dataset (every member and score of a range, each write's reply) (`bad_replies` exactly 0). Gates: `bad_replies` exactly 0; `ZRANK`, `ZREVRANK`, `ZRANGE` from a rank, `ZCOUNT` and `ZRANGEBYSCORE ... LIMIT <rank> 10` at 100,000 and 1,000,000 members on the client's wall time a call against v1.2.2's in the same session, with a fixed floor of how many times faster (no recorded value): 1x (not slower) at 100,000 for `ZRANK`, `ZREVRANK`, `ZRANGE` and `ZCOUNT`, 3x for the `LIMIT` range; at 1,000,000 7x for `ZRANK`, `ZREVRANK` and `ZRANGE`, 3x for `ZCOUNT`, 40x for the `LIMIT` range (a third of the smallest gain seen in three runs, rounded down: a call's wall time carries about 45 us of round trip). Shown, not gated: every server-time row (the candidate's calls take under 5 us against a server clock in whole microseconds), every row at 1,000 members, `ZRANGEBYSCORE <score> +inf LIMIT 0 10` and the writes; their cost is held by the instruction-count rows of `scripts/perf`. Recorded on a D4s_v5 (`results/pr-875-d4s_v5`) |
| `49-request-response` | #1015 | @keyv/redis's benchmark shape: 200,000 keys of 1 KB with a TTL, each connection one `SET ... PX` of a key of its share then nine `GET`s, every reply awaited and checked, from this suite's own client (one Python asyncio process a client CPU, at most 4), which is itself the limit, as Node's is in the issue; 1, 4, 16, 48 and 500 connections, `--threads 4` (Redis `--io-threads 4`) on the first half of the CPUs, the client on the other: operations a second, p50 and p99, the server's and the client's CPUs, median of 3 rounds. Gates at 48 connections: at most 1.03x worse than Redis and at least 1.01x better than v1.2.2 in the same session, and within 10 % of recorded; at 500, at most 1.08x worse than Redis; the rest shown. The Tokio loop is two more configurations, `tokio4` (`--io-model tokio --threads 4`) and `tokio8` (`--threads 8` on the same four server CPUs), gated as above without the v1.2.2 bound. `min_cpus=8`, recorded on a `Standard_D8s_v5` (see [the run](#recorded-run-suite-49)) |
| `50-keys-wildcard` | #1018 | Plane's cache invalidation, `KEYS */api/workspaces/acme/labels/*` (django-redis `cache.keys(f"*{key}*")`), over 500,000 keys of 2 KB (`:1:/api/workspaces/other-ws/labels/:user-N`) and 5 that match: one `KEYS` alone (client wall time, median of 20), then GETs of random keys from 500 connections (this suite's own client, one asyncio process a client CPU, each connection one GET at a time) for 10 s, without and with another connection sending the `KEYS` every 250 ms: GETs a second, p99, p99.9 and the slowest GET. `--threads 4` (Redis `--io-threads 4`) on the first half of the CPUs, the clients on the other. Gates in the same session: `KEYS` at most 0.2x v1.2.2's and 0.2x Redis's; the GET p99.9 and the slowest GET with scans at most 0.25x v1.2.2's and 0.25x Redis's; GETs a second with scans within 10 % of recorded; the rest shown. `min_cpus=8`, recorded on a `Standard_D8s_v5` (see [the run](#recorded-run-suite-50)) |
| `51-filtered-flat-knn` | #1020 | KNN 5 on a FLAT FLOAT32 COSINE index of 100,000 1536-d HASH documents (numpy seed 1020) with #1020's TAG filter, `(@user_id:{user\-<u>|__shared__})`, about 10,090 matching documents (`big`), a second TAG field matching 100 (`small`) and no filter (`none`), one random user of 1,000 and query of 256 each time, `RETURN 1 vector_distance`: lookups a second and p99 from a closed loop of 8 and 64 connections (threads of 4 client processes on the client's CPUs), median of 3 rounds of 10 s; `--threads 4` (Redis `--io-threads 4 --search-workers 4`) on the first half of the CPUs; the exact top 5 of 10 queries of each layout checked against numpy (`wrong_top5`, exactly 0); `used_memory` a document and the load rate. Gates: `big` at 8 and 64 connections at least 1.25x v1.2.2's and 1.15x Redis's in the same session and within 10 % of recorded; `used_memory` a document 5 %; `small` (the Python client is the limit there), `none`, p99s and the load shown. Needs `REGRESS_REDISEARCH_SO` for Redis (as `28`); `min_cpus=8`, recorded on a `Standard_D8s_v5` (see [the run](#recorded-run-suite-51)) |
| `52-small-lists-memory` | #1022 | Misskey's home timelines: 10,000 lists of 300 ten-byte ids (`load`: `RPUSH`, one element a command through a raw pipelined socket as `redis-cli --pipe` sends them; `load-batch`: one `RPUSH` of 300 a list), then every list taken through 3,000 `LPUSH` + `LTRIM key 0 299` pairs (`timeline`: chunks filled at the front, trimmed at the back and given up), the same lists of 32- and 64-byte elements (`size32`, `size64`) and 10,000 lists of 30 elements (`tiny`): `used_memory` and RSS a list element and `MEMORY USAGE` of the first list, `LLEN` of it (300, 30). Gates: `used_per_element` within 5 % (or 1 B) of recorded, at most 1.3x Redis's in the same session and at most 0.8x v1.2.2's; `rss_per_element` within 10 % (or 1 B) of recorded, at most 1.5x Redis's (1.4x for `timeline`, whose chunks come and go in slab blocks: 1.17x measured) and at most 0.8x v1.2.2's (0.5x for `timeline`); `list_len` as recorded; the RSS of `tiny` (4.5 MB in all) is shown, not gated. Recorded through `run-all.sh --candidate <default build> --only 52 --record` on a `Standard_D4s_v5` with the default-features (glibc) candidate, the v1.2.2 release tarball's binary and the source-built Redis 8.10.2 (`results/pr-1022-52-d4s_v5`) |
| `53-large-string-writes` | #1027, #1031, #1016, #1065 | one string of 64 MiB a case (`SETRANGE k 67108863 a`), one connection, one call at a time (2,000 calls a round; v1.2.2, which copies the string on every call: 10), 3 rounds: a `SETBIT` that leaves the bit as it is and a `BITFIELD ... GET u8` (#1027), a `SETBIT` that changes a bit, by turns set and cleared (#1031), `APPEND` of 3 bytes and of 1 KiB (#1016), and `SETRANGE` of 3 bytes at the string's end and 1 KiB past it (#1065): the server's own microseconds a call (`INFO commandstats`) and the client's wall time a call, median of the rounds; `bad_replies` and the lengths the appends and `SETRANGE`s end at. Gates in the same session, with fixed margins: every server time at most 0.01x v1.2.2's (100x faster: v1.2.2 takes 30-130 ms a call, the candidate one or two microseconds), every wall time at most 0.05x v1.2.2's and at most 2x Redis's; no gate on the server times against Redis's (both about a microsecond, on a clock of whole microseconds); `bad_replies` exactly 0 and the lengths as recorded. Recorded through `run-all.sh --candidate <default build> --only 53 --record` on a `Standard_D4s_v5` (`results/pr-1065-53-record`: all seven cases, with the `SETRANGE` ones, from the PR's head built by rustc 1.100.0; the five earlier cases are in `results/pr-append-53-record`) |
| `54-yii2-mutex` | #1049 | yii2-redis's `Mutex` cycle: `SET <lock> <token> NX PX 30000`, then the release, `EVAL` of the compare-and-delete with the script's text every time, on a lock of the connection's own (no hash tag), from 32 connections one command at a time each (`lib/mutex_load.c`, one thread a connection; needs a C compiler); the calls checked under MONITOR first. `--threads 4` (Redis `--io-threads 4`) on the first half of the CPUs, the load on the other: commands a second, the `EVAL` and `SET` p50 and p99, the server's CPUs, median of 3 rounds of 10 s; the candidate must run 90 % of the releases beside others. Gates in the same session: commands a second at least 1.2x Redis's and 1.6x v1.2.2's, and within 10 % of recorded; the `EVAL` p50 at most 0.9x and its p99 at most 1.1x Redis's. Needs the `lua,tls` builds (`--candidate-full`); `min_cpus=8`, recorded on a `Standard_D8s_v5` (`results/pr-1049-54-final`) |
| `55-idle-connection-memory` | idle connections | 10,000 connections opened from one client and left idle, on Tokio and on io_uring, each a configuration: ones that send nothing (`*-idle`) and ones that send one `PING` (`*-ping`); `used_memory` and VmRSS growth a connection, 5 s after the last went idle, with Redis's figure beside it; `CONFIG SET maxclients 20000` first. Gates: `used_per_conn` within 5 % (or 256 B) of recorded and at least 60 % of the recorded gain over v1.2.2; `rss_per_conn` within 10 % (or 1 KiB); `clients` as recorded. Recorded through `run-all.sh --candidate <default build> --only 55 --record` on a `Standard_D4s_v5` (`results/idle-connections-55-d4s_v5`) |
| `56-burst-between-commands` | idle connections, the read buffer kept | one connection, on io_uring and on Tokio, each a configuration (`--threads 2`): 2,000 cycles of a pipelined burst of 400 `SET`s of 100 B (about 50 KiB in one write) then 4 `GET`s one at a time; and 200 `SET`s of an 8 KiB value sent in 2 KiB pieces 2 ms apart. The server's reads a burst (INFO `total_reads_processed`, less the `GET`s'), and its CPU time a burst cycle and a slow request (every thread's schedstat, shown). Gates: `burst_reads` within 0.25 of recorded and at most 1.1x v1.2.2's in the same session (a read buffer given back between bursts makes each burst one read more). Recorded on a `Standard_D8s_v5` (`results/buffer-reuse-56-d8s_v5`); `min_cpus=8`, recorded on a `Standard_D8s_v5`: runs with `--min-cpus-only` on one (the D4s_v5 run does not run it) |
| `57-xinfo-stream-nodes` | #1086 | `XINFO STREAM` on a long fresh stream (not reloaded: a reloaded stream has no recorded node starts), `--threads 4`, one connection, one call at a time (20 warm-up calls, then 200): the client's mean and p99 ms a call and the server's microseconds a call (`INFO commandstats`); `redis-benchmark -c 1 -n 2000 XADD s * f <value>` alone and while another connection sends `XINFO STREAM` back to back: the mean, p99 and longest `XADD`; `radix-tree-keys` after the load. `s1m`: 1,000,000 entries `f v` (10,000 nodes), all three engines. `per-node`: 100,000 entries of a 2 KiB value, one node each under the default `stream-node-max-bytes 4096`, the candidate only. Gates: `xinfo_srv_us` at most twice the recorded value or 20 us more (it varies by a factor of two between runs: 3 to 6 us at 10,000 nodes, 4 to 8 us at 100,000; a count over every node takes hundreds of microseconds) in both; for `s1m` also at most 0.05x v1.2.2's, `xinfo_avg_ms` at most 0.1x v1.2.2's and 3x Redis's, `xadd_beside_p99_ms` at most 0.2x v1.2.2's; `xinfo_beside_calls` at least 5 and `radix_tree_keys` exactly as recorded. Recorded through `run-all.sh --candidate <default build> --only 57 --record` on a `Standard_D4s_v5` (`results/xinfo-nodes-57-d4s_v5`: `s1m` 6.2 us a call against v1.2.2's 29,219 us and Redis's 2.7 us, the client's mean 0.107 ms against 29.6 ms, the `XADD` p99 beside the polling 0.063 ms against 29.9 ms; `per-node` 7.1 us) |
| `58-rss-per-key` | #1102 | #1102's datasets: values of 4 KB (and of 1.5 to 12 KB, seeded) under `k:<n>` beside as many 16-byte values under `e:<n>`, 10,000, 50,000 and 200,000 of each, and an idle server; `SET`s 500 a pipeline from one connection; `10k-mixed-conns` then opens 500 connections at once, 3 times, sends 20 `GET`s on each, reads every reply and closes them; each on the default build (glibc) and on the `lua,tls` builds (`full-*`, mimalloc; needs `--candidate-full`): VmRSS 3 s after the load, and VmRSS over `used_memory`. Gates: `rss_over_used` within 5 % of recorded, `rss_mb` at most 1.1x Redis's in the same session (`*-conns` too), and for `full-*` `rss_over_used` keeping 60 % of the recorded gain over v1.2.2; idle `rss_mb` within 10 % (or 2 MiB) of recorded. Recorded through `run-all.sh --candidate <default build> --candidate-full <lua,tls build> --only 58 --record` on a `Standard_D4s_v5` (see [the run](#recorded-run-suite-58)) |
| `59-zremrangebylex` | #1111 | one sorted set of 10,000, 100,000 and 1,000,000 members (`membr:<8 digits>`, all at score 0, `--threads 2`): `ZREMRANGEBYLEX` of a range between two neighbours (nothing removed) and of ten members (put back by a `ZADD` that is not timed), from one connection, one call at a time, 3 rounds; the client's wall time a call and the server's microseconds a call (`INFO commandstats`). Gates: `bad_replies` exactly 0, `zcard`/`zcard_after` exact; at 100,000 and 1,000,000 members the wall time a call at least 4x / 60x faster than v1.2.2's in the same session and at most 2x Redis's. Shown: the server-time rows and every row at 10,000. Recorded on a D4s_v5 (`results/pr-1111-59-d4s_v5`) |
| `60-instruction-counts` | #21, #867, #889, #894, #764, #875, search clock | instructions per command, whole server, under callgrind (`scripts/perf/measure.sh`, Tokio loop, one worker, pipeline 16, `CMP=plain`): `core` (GET and SET of 100 B and 1 KB, INCR, DEL, LPUSH, RPUSH, LPOP: #867), `stream` (SET with no backlog, with a kept one, with a replica, with the AOF: #894), `access` (GET, SET, INCR, HGET, LPUSH, LPOP, a 16-key MGET with `key-access-tracking no` and `yes`, and the percentage `yes` adds: #21), `tags` (hash-tag look of a Lua build: #889), `sets`, `hashes`, `zsets` (commands by form and size: #764, #875), `search` (`../search-clock/run.sh`: FT.SEARCH and FT.AGGREGATE per query, with and without a field TTL). Counts do not move with the host: every count within 2 % of recorded (the search rows 1 %), `access_overhead_pct_*` (what `key-access-tracking yes` adds to a command) at most 3. v1.2.2 runs beside the candidate in `core`, `stream`, `tags`, `hashes` and `zsets`, so the gain each note names is in the recorded values. Needs valgrind, perl and `redis-tools` (7.0.x `redis-benchmark`); a D4s_v5, recorded with the candidate built by rustc 1.100.0 (see [the run](#recorded-run-suites-38-60-61-and-62)) |
| `61-eviction-soak` | #520, #824 | `../eviction-soak/soak.sh`: a master with the AOF (`everysec`) and a replica, `maxmemory 512mb` set once the dataset is past it, ten minutes of memtier `SET`/`GET` pipelined and not, `HSET` + `HEXPIRE` traffic and `redis-benchmark` pushes and adds to lists, sets, hashes and sorted sets at once; `allkeys-lfu` and `allkeys-lru`, the candidate only, `--threads 2`. Gates: `oom_other` exactly 0 (`errorstat_OOM` from the moment the limit is set, less `oom_refused_queues_behind`: writes refused while more is on its way to the AOF and the replicas than its cap, which eviction cannot bring down), `evicted` at least 1, `writes` at least 1,000,000; `oom`, `oom_queues_behind`, the guard's log lines and the longest overshoot of the limit are shown. The counters are reset just before the limit is set. Needs memtier_benchmark; about 13 minutes a policy (see [the run](#recorded-run-suites-38-60-61-and-62)) |
| `62-probabilistic-types` | docs/PERFORMANCE.md, "Probabilistic types on one key" | `CMS.INCRBY`/`CMS.QUERY`, `TOPK.ADD`/`TOPK.QUERY`, `CF.ADD` (random items: `redis-benchmark` stops at the first error reply and both engines' cuckoo filters refuse one item after 125 copies)/`CF.EXISTS` and `TDIGEST.ADD`/`TDIGEST.QUANTILE` on one key of each type, `redis-benchmark -P 16 -c 50`, 3 rounds of 8 s, the median; the candidate `--threads 2`, Redis 8.10.2 one thread with `redisbloom.so` (`REGRESS_REDISBLOOM_SO`, from the `redis:8.10.2` image; without it Redis's rows are left out). v1.2.2 has none of these commands. Gates: a rate within 10 % of recorded and, against Redis in the same session, at most the factor in the suite (the recorded one with 5 to 15 % to spare, 1.5 for `TOPK.ADD`) (see [the run](#recorded-run-suites-38-60-61-and-62)) |
| `63-scripts-one-key` | #1167 | short scripts from 32 connections on ONE key, one call at a time each (`lib/script_load.c`, one thread a connection; needs a C compiler): the compare-and-delete release on `lock:hot` by `EVAL` with the script's text and by `EVALSHA`, and as guards an `INCRBY` + `EXPIRE` script on keys drawn from 100,000 without (`keys`) and with (`tags`) a hash tag; the calls checked under MONITOR first. `--threads 4` and `--threads 2` (Redis `--io-threads` the same) on the first half of the CPUs, the load on the other: calls a second, p50 and p99, median of 3 rounds of 5 s; the candidate must run 90 % of the hot calls beside others. Gates in the same session: the hot cases at least 0.8x Redis's calls a second with 4 threads and 1.3x with 2, and at least v1.2.2's; `keys` and `tags` at least 1.1x and 1.4x Redis's; every rate within 10 % of recorded. Needs the `lua,tls` builds (`--candidate-full`); `min_cpus=8`, recorded on a `Standard_D8s_v5` (see [the run](#recorded-run-suite-63)) |
| `64-ft-and-small-large` | #1162 | Gorse 0.5.11's index (`FT.CREATE documents ... collection TAG subset TAG id TAG score NUMERIC is_hidden NUMERIC categories TAG SEPARATOR ";" timestamp NUMERIC`) and 1,000,000 documents written as Gorse writes them (`is_hidden` 0 on all, 99 to 198 a `subset`), then Gorse's queries (`SORTBY score DESC LIMIT 0 10000 DIALECT 2`, whole documents): a TAG few documents hold ANDed with `@collection:{ recommend }` and `@is_hidden:[0 0]`, which nearly all match, in both orders, with and without SORTBY; three that match nothing (a subset no document holds; two tags held by no common document; a category only other documents hold); `@subset` alone. 300 calls a row, one client; the server on CPUs 0-1 (`--threads 2`), Redis 8.10.2 with `redisearch.so` (`REGRESS_REDISEARCH_SO`, as `28`). Each row gives the server's time a call (`CONFIG RESETSTAT` after the warm-up, then `INFO commandstats`) and the client's p50. Gates: the server's time at most 1.3x Redis's (1.15x for `hidden_subset_sort` and `subset_hidden_sort`, 0.6x for the rows that match nothing) and, for the rows with `@is_hidden:[0 0]`, at most 0.27x v1.2.2's (0.36x; 0.02x), both in the same session, bounds a build that reads `is_hidden`'s whole set fails; within 30 % (+10 µs) of recorded; the client's p50 at most 1.5x Redis's and within 30 % (+0.05 ms); each row's hits as recorded. Index memory a document shown. `min_cpus=8`, recorded on a `Standard_D8s_v5` (see [the run](#recorded-run-suite-64)) |
| `65-hll-memory` | #1120 | 10,000 HyperLogLogs of 1, 10 and 100 elements (`hll:<8 digits>`, one pipelined `PFADD` of all of a key's elements), each size on a fresh server (configurations `n1`, `n10` and `n100`), `--threads 2`: the candidate under `hll-write-format redis-sparse` (`CONFIG SET`), v1.2.2 under `redis` (every HLL dense, 12,304 bytes), Redis with its defaults (`hll-sparse-max-bytes 3000`). `used_memory` and VmRSS growth an HLL, 3 s after the load, and the first key's `MEMORY USAGE`, `STRLEN`, `PFDEBUG ENCODING` and `PFCOUNT`. Gates: `bytes_per_hll` within 5 % (or 1 B) of recorded, at most Redis's and at most 0.1x v1.2.2's in the same session; `strlen` as recorded and at most Redis's; `encoding` sparse at every size; `count` as recorded; RSS, `MEMORY USAGE` and the load time shown. Not recorded yet. A preview in arm64 Docker measured 66, 98 and 334 B an HLL against Redis 8.10.3's 98, 150 and 509 B (jemalloc) and v1.2.2's 12,375 B; a build with sparse writes turned off failed 9 of the 21 rows there |

## Running it

Linux only (it reads `/proc/<pid>/status`, and io_uring needs a kernel and a
sandbox that allow it: not Docker's default seccomp profile). Run it on a VM,
not on a laptop, and nothing else on the machine.

```sh
rustup update stable    # the Rust release v1.2.2's binaries were built by, or later: see below
cargo build --release
cargo build --release --features lua,tls --target-dir target-full
benchmarks/1.3.0/regressions/run-all.sh --candidate target/release/kividb \
    --candidate-full target-full/release/kividb \
    --candidate-commit "$(git rev-parse --short HEAD)" --label master-$(git rev-parse --short HEAD)-d4s_v5
```

**Build the candidate with the Rust release the reference was built by.**
The release workflow builds with the stable Rust of the day (v1.2.2: rustc
1.100.0, on Amazon Linux 2023). A VM image's older toolchain is not that: on
2026-11-18 the same master tree built by rustc 1.99.1 ran centrifuge's script
rows 10-13 % and its one-connection `PUBLISH` row 4-7 % slower than built by
1.100.0, and v1.2.2 built by 1.99.1 was as slow; an earlier comparison of the
two read that as a regression of master (#900). `env.json` records the rustc
of every KiviDB binary (from its `.comment` section), `baseline.json` records
the candidate's with each value (`recorded.rustc`, `rustc_full`), and
`compare.py` judges it against v1.2.2's (and the `full` pair's):

- **older** than v1.2.2's, or **unknown** (no `rustc version` in the binary):
  the run is `INVALID`, because its rows against v1.2.2 compare compilers;
- **newer**: a `WARN` line only (`rust-toolchain.toml` says `stable`, so a
  later release is normally built by a newer rustc);
- `REGRESS_ALLOW_RUSTC=1` turns the `INVALID` cases into warnings, for a
  deliberate check of the compiler's effect. Run that way in #921, the master
  `lua,tls` build by rustc 1.99.1 was `REGRESSED` against v1.2.2's on suite 25's
  script rows by 8-18 % (not kept as a result: it measures the compiler).

| option | |
|---|---|
| `--candidate <path\|tag>` | a kividb binary, or a release tag such as `v1.3.0` (its default-build tarball, SHA-256 checked) |
| `--candidate-full <path\|tag>` | the candidate built with `--features lua,tls` (or a tag: its `full` tarball), for the configurations that need scripts (`Config(lua=True)`: `25-centrifuge-scripts-publish/scripts`); they run v1.2.2's `full` build against it. Without it they are skipped, listed in `summary.md`, and not expected |
| `--label NAME` | results go to `results/NAME/` (default `run-<UTC time>`) |
| `--only 01,04` | only these suites (number or full name); an entry that names no suite is an error |
| `--engines v1_2_2,candidate` | only these engines; gates that need a missing engine are reported as skipped |
| `--record` | write this run's values into `baseline.json` (see below) |
| `--candidate-commit SHA` | recorded with the values (default: the binary's `--version`) |
| `--previous <tag\|path>` | the release before the candidate's: failed rows are judged again beside it ([below](#judged-again-beside-the-previous-release)). A tag is its release tarballs; for builds of it, `--previous <default build> --previous-full <lua,tls build> --previous-tag vX.Y.Z` |
| `--previous-commit SHA` | the commit of that release's tag, recorded in `env.json`; the release gate asks for it |
| `--pair-until <epoch seconds>` | no round beside it starts or goes on past then |
| `FULL=1` | also the long configurations (`02-growth-ping/ex17m`: 17.5M keys, about 8 more minutes) |
| `SCALE=0.01` | a smoke run of the code paths with tiny datasets: verdict `SMOKE`, gates not checked, `--record` refused |
| `ALLOW_VM_CHANGE=1` | compare (or record) on another VM size than the one the baseline was recorded on |
| `REGRESS_REDIS_SHA256=<sha>` | accept a redis-server other than the pinned one (a deliberate Redis bump; `--record` then pins it) |
| `REDIS_SERVER`, `REDIS_VERSION` | a Redis binary to use; otherwise `/opt/redis-$REDIS_VERSION/src/redis-server`, otherwise Redis is built from its tag |
| `REGRESS_CACHE` | downloads, the Redis build and the Python venv (default `~/.cache/kividb-regress`) |
| `SUITE_TIMEOUT` | seconds one suite may take against one server (default 1800) |

`run-all.sh` creates a venv with the client pinned in `requirements.txt`
(redis-py 5.2.1), downloads and checks v1.2.2 (the default build, used by these
suites, and the `full` build, for suites that need Lua), starts each server on
a free port below the ephemeral range, waits for `PING`, runs the suite,
stops the server (`SHUTDOWN NOSAVE`, then a signal), and always stops it on
exit. Then `lib/compare.py` compares the run with `baseline.json`:

- `results/<label>/summary.md` and `summary.json`: every metric for the three
  engines, the recorded value, each gate's limit and result;
- `results/<label>/env.json`: VM size, CPU, kernel, glibc, Python, redis-py,
  each binary's path, version and SHA-256, the candidate's allocator, `FULL`,
  `SCALE`, `--only`, the engines, the suite/configurations that were run, any
  failures, and the run time of each suite;
- `results/<label>/raw.tar.gz`: per server run, the metrics with their
  samples, the slowest `PING`s, RSS timelines and the server's log tail.

The verdict and exit status:

| verdict | when | exit |
|---|---|---|
| `ok` | every gate passed | 0 |
| `REGRESSED` | a gate failed | 1 |
| `INVALID` | the run cannot be judged: a suite failed to import, list its configurations or finish, a server did not start, nothing ran, a recorded metric of a suite/configuration that ran is missing or lacks an engine's value, the VM size differs from the recorded one, or the v1.2.2 or redis-server binary differs from the SHA-256 pinned in `baseline.json` (`pins`) | 1 |
| `SMOKE` | `SCALE` is not 1: only that every metric came out | 0 |

A wrong argument (an unknown `--only` entry or engine) exits 2 before
anything runs. `--record` refuses (exit 1, `baseline.json` untouched) on an
`INVALID` run, a `SCALE` run, a run without all three engines, or a null
value, and never overwrites a recorded value with null.

Binaries: the v1.2.2 tarball (cached or not) is checked against the release's
`SHA256SUMS.txt` on every run and the binary unpacked from it afresh; its
SHA-256 must also equal `pins.v1_2_2_sha256`
(`38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e`).
redis-server must match `pins.redis_sha256`
(`b0cd304980112fa6cd8dced524fdd6b136fd8efb802f5cf9e81610051a11891c`, the
8.10.2 build in `/opt/redis-8.10.2` of our Azure VM image; a build made
elsewhere differs, so set `REGRESS_REDIS_SHA256` to use it). Suite 03 measures
glibc malloc's give-back: a candidate that links mimalloc (a `lua` or `full`
build) fails it on purpose.

Suite 26 also uses h5py (pinned in `requirements.txt`), downloads its two
datasets once into `$VSET_DATASETS` (default `$REGRESS_CACHE/datasets`:
glove-100-angular from ann-benchmarks.com, 485 MB, and
`Cohere-1M-wikipedia-768d` (Hugging Face, YoKONCy/Cohere-1M-wikipedia-768d,
Apache-2.0, at the fixed revision `25ad59fd88a30aec3370cbc4c46dcbfc1e19591f`:
1,000,000 embeddings of English Wikipedia passages made by Cohere's
multilingual-22-12 model, headerless float32, 768 dimensions, cosine). Of it the
suite fetches the first 100,000 vectors with a range request (307 MB) and the
1,000 query vectors (3 MB); the whole file (3.07 GB) only with `VSET_1M=1`.
Everything is over https and SHA-256 checked (`lib/f32data.py`; suite 44 uses the
same files), and needs `GARNET_SERVER`, the
GarnetServer of Garnet v2.2.13 (`linux-x64-based.tar.xz`, SHA-256
`23a4f19d5ffd1c533f1db7cc9ef4c00a5f811aa2914544cc819fd23215fa557c`, on .NET
10), or `GARNET_SERVER=none` to leave Garnet out. Its 1,000,000-vector
configurations run only with `VSET_1M=1`, not with `FULL=1`: Redis loads
them at under 1,000 `VADD`/s, so they need `SUITE_TIMEOUT=7200`.

Suites 05-13 and 40 also use `redis-benchmark` and `redis-cli` from the directory of
the Redis binary, numpy (pinned in `requirements.txt`, for
`../vector-sets/bench.py`), a second venv for RedisVL (`10-redisvl`,
`$REGRESS_CACHE/venv-redisvl`, from `../../redisvl-compat/requirements.txt`)
and a `redis-cli` 7.0.x for `13-cluster-reshard` (`$REDIS_CLI_7`, else
`/usr/bin/redis-cli` if it is 7.0.x, as Ubuntu 24.04's `redis-tools` is, else
built from Redis's 7.0.15 tag into `$REGRESS_CACHE`, which needs git, make
and a C compiler). Suites 18, 20 and 34 use `memtier_benchmark` 2.6.1 or newer
(`--transaction` and its error-reply lines; `$MEMTIER`, else on `PATH`).

## Method

- One server at a time, started fresh for each configuration, in an empty
  directory, with no persistence (`--save ''`/`--appendonly no` for Redis;
  KiviDB saves nothing by default). KiviDB runs with `--protected-mode no
  --bind 127.0.0.1`, `--io-model` as the configuration says (`auto`
  otherwise), `--threads` as it says (every configuration states its
  thread count: see [Thread counts](#thread-counts)) and
  `enable-debug-command yes` in a `--configfile` (v1.2.2 has no flag for
  it). Redis runs with its defaults (`io-threads 1`, jemalloc) and
  `--enable-debug-command yes`.
- Client and server share the machine. Absolute numbers depend on it; the
  gates that compare with v1.2.2 or Redis measure both in the same session,
  and the gates against recorded values are only meaningful on the VM size
  they were recorded on (`recorded.vm`). A different VM size is `INVALID`.
  The same size can still land on another CPU generation (two
  `Standard_D4s_v5` differed by about 40 %: f32 `VSIM` 639-679 q/s against
  1,104-1,124), so speed gates are judged against v1.2.2 of the same session,
  see "Host speed" below. A different CPU model is not `INVALID`:
  `env.json` has `cpu`, `nproc` and `calib_ms` (best of 3 of 200k chained
  sha256 on one core; indicative only, not used by any gate) and `summary.md`
  shows the recorded and the current CPU model.
- Fixed data: the datasets are generated in order, and the churn scenario uses
  `random.Random(7)`.
- Warm-ups and medians: SCAN cases run one warm-up iteration and three timed
  ones (median); long commands run three times (median, and the max for the
  Tokio bound). Loads (suite 02) and give-back scenarios (suite 03) run once per
  server: each one is the measurement, and takes 15-140 s.
- PING probes (`lib/probe.py`) are separate processes with raw sockets,
  each sending `PING` every 1 ms, so they share no GIL with the workload. The
  issues' harnesses ran the probe as a thread of the loader, which inflates the
  probe's p99 (and Redis's worst PING in #752): compare numbers within this
  suite, not with the issues.
- RSS is `VmRSS` from `/proc/<pid>/status`; after a delete the harness sends
  nothing until the 15 s mark, because the give-back thread waits for an idle
  server.
- Memory per item (streams, pending entries, vector-set elements, index
  documents) is the growth of `INFO used_memory` over the load divided by the
  items, as the PRs measured it; it is deterministic to the byte for a given
  build.
- Throughput rows that the PRs took with `redis-benchmark` use it here too
  (`-c 4 -P 16` for the stream cost rows, `-c 20` for `XADD` beside polling,
  `-c 8` for `SET`/`HSET` beside `FT.INFO`), median of 3 where it is cheap.
  Beside the `FT.INFO` pollers it runs for a fixed 10 s, not a fixed count,
  because v1.2.2 gets through only 30-115 `SET`s a second there
  (`lib/nodes.py` `redis_benchmark_for`).
- Several servers on one VM (`11-migrate-conns`, `12-search-fanout`,
  `13-cluster-reshard`): a configuration declared `self_hosted` gets no server
  from `run-all.sh`; the suite starts its own from the engine's binary
  (`lib/nodes.py`), each in an empty directory on its own port (cluster nodes
  also keep the bus port, port + 10000, below the ephemeral range), forms the
  a node that fails to start has its directory and log removed before the error is raised, and every node's pid
  goes to a run-scoped directory (`$REGRESS_PIDDIR`) so that `run-all.sh` kills nodes a SIGKILLed suite left
  behind, only pids whose `/proc/<pid>/cmdline` still holds the recorded binary; `ctx.client()` on such a
  configuration raises (use `node.client()`),
  cluster with `CLUSTER ADDSLOTSRANGE` (slots split evenly) and `CLUSTER MEET`,
  waits for `cluster_state:ok` on every node, and stops every node on exit,
  on an error and on `SIGTERM` (the suite timeout). The nodes share the VM's 4
  vCPUs, as the PRs' nodes did (#724 and #725 ran theirs on one D4s_v5 too).
- KiviDB-only rows: the Redis 8.10.2 of the VM image has no Query Engine or
  JSON module, so `08-ft-info`, `10-redisvl` and `12-search-fanout` run v1.2.2
  and the candidate only (none of their PRs measured Redis either, except
  RedisVL's 67/67 on the `redis:8.10` image).

### Thread counts

The default worker count is a policy, not code under test: #903 changed it
from the CPUs minus two (all of them below four) to one per available CPU,
which on the `Standard_D4s_v5` is 4 workers instead of 2; the default is the CPUs minus two again
(2 on a `Standard_D4s_v5`, 6 on a `Standard_D8s_v5`; all the CPUs below four), counted from the CPUs the process may use. With the clients
on the same 4 vCPUs that moved rows that `--threads` did not pin: `05`
`shapes/xadd5_rps` 594k/s with 2 workers, 426k with 4; `08`
`ftinfo/hset_vec_doc_rps` 98.6k against 89.1k. So every configuration now
states its count (`Config(..., threads=N)`; `lib/suite.py` refuses one that
does not), and it is the count its values were recorded with, so no value
was re-recorded for it:

| suites / configurations | `--threads` | why |
|---|---:|---|
| `01`-`06`, `08`-`12`, `14`-`17`, `19` (every configuration that had none) | 2 | recorded before #903 (commits `2468f226`, `d66f0f93`, `9501caa6`, `219b9656`, `f767a149`, `9c466db3`, `8160700c`, `5b4a04a4`, `c7e0b47e`, `36771af1`: none contains it), where the default on 4 vCPUs was 2 (the servers' logs in `raw.tar.gz` say `Worker threads : 2`) |
| `24-snapshot-size`, `31-zset-memory` | 4 | recorded on branches that had merged #903: the candidate's logs say `Worker threads : 4 (auto: one per available CPU)`. v1.2.2 ran with its default of 2 there and runs with 4 now: `24`'s v1.2.2 values are only used by its same-session `vs_v1_2_2` gates on the `SAVE`/load time, and `31` gates memory |
| `02 uring1`, `07`, `13` | 1 | as before |
| `04 uring1` | 1 | one ring, so every probe is on the long command's thread (#762) |
| `22` | 4 | as before |
| `23`, `25`, `27` | 2 | as before |
| `18-mastodon-feed-fanout` | 8 | recorded on a `Standard_D8s_v5` (`min_cpus=8`) with the default of the day: the candidate's log says `Worker threads : 8 (auto: one per available CPU)` |
| `20-envoy-ratelimit` | the server's pinned CPUs (4) | as before: it pins the server to half the CPUs and passes `--threads` to match |
| `30-script-call-cost` | 1 | as before |
| `21-list-memory` (all four configurations) | 4 | re-recorded in #940 with the candidate at its default of the day on 4 vCPUs (4 workers, after #903) |
| `33-ft-aggregate-groupby` | 4 | as recorded (#944) |
| `34-kong-ratelimit` | the server's pinned CPUs (4) | as suite `20`: the server is pinned to half the CPUs of a `Standard_D8s_v5` and gets `--threads` to match |
| `35-tokio-pipelined-reads` | 1 | as recorded: one worker on its own CPU, the client on the other three |
| `36-litellm-ratelimit` | the server's pinned CPUs (4) | as suites `20` and `34` |
| `37-zrandmember-by-count` | 2 | as suite `16`, whose sizes it extends |
| `38-centrifuge-history` | 4 and 0 (default) | #900 explicitly compares `--threads 4` with the current default; both use a D8s_v5 split into four server and four client CPUs |
| `39-bgsave-strings`, `40-wp-object-cache`, `43-slab-churn`, `46-values-near-slab-limits` | the server's pinned CPUs (4) | as suites `20` and `34`: the server is pinned to half the CPUs of a `Standard_D8s_v5` and gets `--threads` to match |
| `42-alone-scripts-mix` | the server's pinned CPUs (4) | as suites `20`, `34` and `36` |
| `47-bgsave-collections` | the server's pinned CPUs (2) | as suite `39`, on the `Standard_D4s_v5` it is recorded on |
| `49-request-response` | 4 (`uring4`, `tokio4`), 8 (`tokio8`) | the issue's: the server pinned to half the CPUs of a `Standard_D8s_v5`, Redis with `--io-threads 4`; `tokio8` runs more workers than the 4 CPUs the load keeps busy |
| `50-keys-wildcard` | 4 | the issue's: as suite `49` |
| `51-filtered-flat-knn` | 4 | #1020's: the server pinned to half the CPUs of a `Standard_D8s_v5`, Redis with `--io-threads 4 --search-workers 4` |
| `52-small-lists-memory` | 4 | #1022's: `--threads 4` on a `Standard_D4s_v5`, Redis with its defaults; one connection loads, so the clients do not compete with the server |
| `53-large-string-writes` | 2 | one connection, one call at a time, as suite `48` |
| `54-yii2-mutex` | 4 | the issue's: the server pinned to half the CPUs of a `Standard_D8s_v5`, Redis with `--io-threads 4` |
| `63-scripts-one-key` | 4 (`uring4`) and 2 (`uring2`) | #1167's two: the server pinned to half the CPUs of a `Standard_D8s_v5`, Redis with `--io-threads` of the same number |
| `55-idle-connection-memory` | 2 | the default on a `Standard_D4s_v5`: what a connection holds does not depend on the count |
| `56-burst-between-commands` | 2 | as suite `55`: one connection |
| `57-xinfo-stream-nodes` | 4 | the issue's: four workers |
| `58-rss-per-key` | 4 | the issue's: `--threads 4` |
| `59-zremrangebylex` | 2 | one connection, one call at a time, as suite `48` |
| `65-hll-memory` | 2 | the default on a `Standard_D4s_v5`, as for suite `55`; one connection loads, as in suite `52`, and what an HLL holds does not depend on the count |
| `32-default-threads` | 0 (none) | measures the default on purpose |

Redis ignores the count. The default itself is watched by
`32-default-threads`; suite `38` records it as well because #900 explicitly
requires a side-by-side default-worker result.

## Tolerances (gates)

Each metric in `baseline.json` has one gate or a list of them; all must pass.
They are checked against the candidate only.

| kind | rule | used for |
|---|---|---|
| `rel` | within `pct` % of the recorded candidate value, in the worse direction; `abs` adds a slack in the metric's unit (the larger wins); `redis_plus` also allows up to Redis's value this session plus that much | throughput/time: 10 %; memory held: 5 %; RSS after a give-back: 25 % or 5 MiB; worst PING: max(1.5x recorded, Redis + 10 ms); #770 guard rows: 35 % (measured spread up to 28 %) |
| `ratio` | the gain over v1.2.2 measured this session (v1.2.2/candidate for lower-is-better) is at least `keep` x the recorded gain | every claimed improvement: keep 60 % |
| `vs_redis` | candidate at most `max_x` times worse than Redis this session | SCAN iterations: 1.3x |
| `vs_v1_2_2` | candidate at most `max_x` times v1.2.2's value this session (below 1: that much better) | `KEYS user:99*` (04): 0.85x |
| `bound` | absolute: `eq` (`"recorded"`: equal to the recorded value), `max`, `min` | counts (exact); worst PING on Tokio during a long command: 20 ms |
| `info` | shown, never gated | call counts, PINGs over 10 ms, probes stalled |

### Host speed

v1.2.2 is re-measured in every session, so it tells how fast this host is
compared with the one the baseline was recorded on. A **speed-dependent** metric
is one whose unit is a time or a rate: `ms`, `s`, `us`, `ns` or anything ending
in `/s`. A gate can say `"speed": false` (or `true`) to override the unit rule.
Bytes, MiB, counts, connections, recall and ratios are never scaled.

For a `rel` gate on a speed-dependent metric, `compare.py` scales the recorded
candidate value by an effective factor `f` before applying `pct`/`abs`: rates
are multiplied by `f`, times divided by it (1.00 = same host, 0.6 = this host is
40 % slower). `abs` is not scaled. `own` is the metric's own v1.2.2
now/recorded (rates) or recorded/now (times), from that entry's own recorded
v1.2.2 value; `grp` is the median of `own` over the speed metrics of the same
suite/configuration (at least 3 of them, else the median over all suites).

| case | f | rule in `summary.json` |
|---|---|---|
| v1.2.2 has no usable value for the metric (missing, 0, NaN) | `grp` | `group` / `global` |
| `own` < `grp` / 1.3: this metric slowed more than its group | `own` | `own-slower` |
| `own` > `grp` x 1.3: it slowed less than its group | `min(own, max(grp, 1))` | `own-capped` |
| otherwise | `grp` | `group` / `global` |
| no v1.2.2 value in the whole run | 1 (compared absolutely; `summary.md` and the console say so) | `none` |

A gate can force the rule: `"anchor": true` always uses `own`, `"anchor": false`
never does (`set_rps_beside_ft_info` has it: v1.2.2's rate there varies 3x). The
summary lists every metric whose `own` and `grp` differ by more than 1.3x.

Two real cases decided these rules:

- `09-vector-sets` f32 on a `Standard_D4s_v5` where v1.2.2 `VSIM` ran 639-679
  q/s against 1,124 recorded, while its `VADD` was unchanged (65.4k against
  66.4k/s). The config's `grp` is 0.57 (VSIM-bound), so `VSIM` is judged at 0.57
  and passes. A `VADD` that had collapsed to 27k/s is judged at its own 0.98
  (`own-capped`: it did not slow, so it gets no excuse) and fails.
- `13-cluster-reshard` `reshard_gate_s`: v1.2.2 does it by another, 10x slower
  method, and about 16 of the 20 ms a slot takes is `CLUSTER
  SETSLOT NODE` waiting for a synced save of the cluster configuration on three
  nodes, so the time follows the host's disk, not its CPU: the commit recorded
  at 25.30 s measures 28.2-32.1 s on another `Standard_D4s_v5` on another day,
  while v1.2.2 measures 380-420 s in the same sessions. Neither a host factor
  nor the recorded time is a fair yardstick, so the gate is the candidate's
  time over v1.2.2's from the same run (`vs_v1_2_2` 0.10; 0.066 recorded,
  0.067-0.085 measured later), and the time in seconds (`reshard_s`) is shown.

Sanity: if an `own` or a `grp` that is used for scaling is outside 0.4-2.5 (v1.2.2
was starved, or the host is of another class), the run is `INVALID` and names the
metric: rerun. A higher-is-better `rel` gate whose `abs` is not below the
(scaled) recorded value is a configuration error and also `INVALID`.

Scheduling jitter is not CPU speed. The PING latency rows (`02-growth-ping`
`ping_p99_ms`/`ping_max_ms`, `04-long-commands` `*_worst_ping_*`/`*_least_worst_ping_ms`,
`07-save-ping` `ping_during_save_*`) are marked `"speed": false` in the suites
(`jitter()` in `lib/suite.py`) and in `baseline.json`: they are neither scaled
nor counted toward a factor. `04` and `07` are `bound` gates anyway.

Still absolute: `bound` gates (a worst PING of at most 20 ms is a promise to
users, not a ratio), `eq` counts, all memory gates, and `info`. `ratio` and
`vs_redis` already compare within the session. If the global factor is under
0.7 or over 1.4, the summary adds a `WARN` line (not a failure): the bounds were
recorded on a faster or slower host. `--record` stores the CPU model in
`recorded.cpu` (and the candidate's rustc in `recorded.rustc`). Re-run the
self-tests with `python lib/test_compare.py` and `python lib/test_suite25.py`
(suite 25's error check) after changing this logic.

Why a few rows differ from the plan's defaults:

- `15-brpop-many-keys` c1000 `ping_max_ms`: the worst PING of 1,000 blocked
  workers beside a producer and a probe on 4 vCPUs is scheduling jitter. Five
  runs of the master build on a `Standard_D4s_v5` gave 31.9-43.6 ms
  (median 37.7) for the candidate, 39.6-48.8 ms (median 42.0) for Redis and
  1,125-1,486 ms for v1.2.2 (`results/flaky15-r1` to `r5`). The first
  recording, 32.2 ms with the usual 1.5x, failed healthy runs; the row now
  records the median of the five and is judged at 2x it or Redis + 10 ms
  (75 ms), still 15x under v1.2.2's. The other two configurations keep 1.5x.
- `04-long-commands` on Tokio: the worst PING is 0.4-8 ms against 130-260 ms
  on v1.2.2. A ratio of those two is mostly noise in the denominator, and
  "Redis + 10 ms" would allow the full stall back (Redis stalls everyone). The
  gate is an absolute 20 ms, on the median and on the worst of the 3 runs.
- `04-long-commands` on io_uring is not fixed yet (#762): the probes that share
  the command's thread still wait, and how many of the four do is chance. The
  worst PING over all probes is shown, not gated; the gate is on the probe that
  waited least (`*_least_worst_ping_ms`, 1.5x or +10 ms), which fails if a long
  command holds up every connection. The fix will show up as an improvement.
- `01-scan-match` `HSCAN`/`SSCAN`/`ZSCAN` (#770) are 10-20x slower than Redis
  today: gated only against getting slower than recorded.
- `04-long-commands` `keys_cmd_ms`: its recorded value (161 ms, master
  `2468f226`) was 15 % slower than v1.2.2; #789 made it about 0.6x v1.2.2's
  time. Rather than re-record, the gate was tightened by hand: besides 10 %
  over the recorded value, it must stay at most 0.85x v1.2.2's time measured
  in the same session (0.61x in #789's runs, so the noise of a few % is far
  from it; losing about half the gain fails).
- Memory per item (`05`, `06`, `08`, `09`) is deterministic, so 5 % is wide;
  a few bytes of `abs` slack (1-4 B) keep the small values (6.2 B per one-field
  stream entry) from failing on an allocator rounding.
- `06`'s `xinfo_polls` (XINFO CONSUMERS calls during the second XADD run) is gated `min` 5 (recorded 42, v1.2.2 14);
  a poller thread that raises fails the suite instead of leaving the XADD rate unpolled.
- Connection counts (`11`, `12`) and the worst `PING` during a `SAVE` (`07`)
  are absolute bounds, from the PRs' own tests: at most 3 connections for
  2,000 `MIGRATE`s, at most 20 per other master for 2,000 searches (16 kept +
  4), at most 20 ms. A ratio against 1 connection or 1 ms means nothing.
- `XADD` rates beside polling (`06`) move by up to 14 % between runs: 25 %.
  The `SET` rate beside `FT.INFO` pollers (`08`) has no ratio gate: v1.2.2's
  rate (30-115 a second) is too noisy a denominator.
- `SAVE` time (`07`) and `VADD` rates of the 50k memory rows (`09`) are shown,
  not gated (the same build's `SAVE` took 339 and 503 ms in two runs).
- `09-vector-sets` `VSIM` q/s: rel 25 % (#730 saw 15 % between repeats). Q8 at
  10K also keeps 60 % of its gain over v1.2.2's f32 search, measured within the
  run: since #793 (run-time AVX-512BW / AVX2 int8 kernel) it was 3.7x on this VM
  size; before it, Q8 was 0.9x and had no gain to keep. Since #710 `VSIM`
  searches the set's graph and the recorded gain is 12.9x (11,876 against
  921 q/s), so the same rule now keeps 60 % of that: at least 7.7x, which
  holds the graph's gain and the kernel's together.

### Judged again beside the previous release

A gate against a recorded value compares two machines, not two builds. The
host-speed factor takes out what a whole configuration has in common; single
rows still differ between two machines of one VM size by more than their 10 %,
even with the same CPU model. So a failed row says "look again". With
`--previous`, `run-all.sh` looks again after the suites have run:

1. The configurations with a failed row run again, the previous release and the
   candidate in turn on this machine, 5 rounds each, a fresh server every time,
   and which goes first alternates. A suite that can leaves out what the failed
   rows do not need (`ctx.wants()`; suites 27 and 42 do).
2. Two run this way whether or not a row failed (`PAIR_ALWAYS` in
   `lib/compare.py`): suite 35, and the `SET` rows of suite 27. A few percent on
   every pipelined `SET` is within 10 % of a recorded value, and only a pair
   shows it.
3. `compare.py` judges those rows between the two builds, by their medians:

| the candidate's median is | result |
|---|---|
| within the row's own limit of the previous release's (its `rel` gate's percent and `abs`; 10 % for a row that has only `ratio`, `vs_redis` or `vs_v1_2_2`) | a failed row is **cleared** |
| further off than that | **FAIL**, also for a row that had passed |
| 2 % or more worse, and the ranges of the 5 rounds do not overlap | **FAIL**, also for a row that had passed |

Rows marked `jitter` (a p99, a worst ping) have their own limit only. `info`
rows and rows with nothing but `bound` gates are not judged this way, and a row
that failed a `bound` (a count, a flag, a pause) is never cleared: it is an
absolute limit, whatever the previous release does.

**Both sides come from the same Rust release**, or the pair compares compilers
([Running it](#running-it)): two binaries by different ones make the run
`INVALID`. `scripts/ci/regression-suite-vm.sh` takes the previous release's
published binaries when the candidate was built by the rustc that built them,
and otherwise builds that release from its tag on the machine with the
candidate's rustc. Measured with v1.3.0 on
a `Standard_D4s_v5` (8370C), its published binaries (rustc 1.100.1) against
builds of its tag made there, 6 rounds of 3 s, 15 rows of `SET`, `GET`, `XADD`,
`LPUSH`, `MSET`, `EVAL` and `PUBLISH`: by the same rustc, 14 rows within 1.8 %
and `MSET` on the `lua,tls` build 4.4 % faster than the published one (ranges overlapping); by rustc
1.99.1, `PUBLISH` 9.5 and 11.8 % slower and most of the others 1 to 4 %.

**Time.** The configurations that always run come first, then the failed ones,
quickest first, each with its rounds together. One is not begun when a round
would not fit before `--pair-until`, stops when its remaining rounds would not,
and a round under way is ended at that time. Such a configuration clears
nothing: its rows keep the first judgement, and the run is `INVALID`, with the
reason in `summary.md`. That holds for all of a configuration's rows when the
rounds of one are not all there. In CI that time is 330 minutes after the machine starts
its work, of the 355 a job has. Run it again with `--only` naming that suite,
where the gate accepts such a run, or the whole suite.

`summary.md` has a table with both judgements of every such row, `env.json` a
`paired` object (the release, its commit, SHA-256 and rustc, what was not
finished), and `raw.tar.gz` every value of every round (`raw/paired.jsonl`).
The release gate makes the second judgement again from those.

## Baselines

`baseline.json` has one entry per metric, keyed `suite/config/metric`:

```json
"02-growth-ping/tokio/ping_max_ms": {
  "suite": "02-growth-ping", "config": "tokio", "metric": "ping_max_ms",
  "unit": "ms", "better": "lower",
  "recorded": {"v1_2_2": 112.0991, "candidate": 9.6577, "redis": 8.1904,
               "vm": "Standard_D4s_v5", "date": "2026-11-14", "commit": "2468f226",
               "label": "master-2468f226-d4s_v5"},
  "gate": [{"kind": "rel", "pct": 50, "redis_plus": 10}, {"kind": "ratio", "keep": 0.6}]
}
```

To record new values, run with `--record` (on the VM size the baseline names,
from a clean tree), check `summary.md`, then commit `baseline.json` and
`results/<label>/`. A re-record keeps each metric's gate, so a tolerance tuned
by hand survives; `lib/compare.py <dir> --record --reset-gates` takes the
suites' declared gates instead. Only record values you have explained: a
re-record that hides a regression defeats the suite.

## How a release uses it

1. Once the release's scope is frozen and the final RC is cut (never on a
   build that may still change), run the whole suite with `FULL=1` against the
   RC on the VM size in `baseline.json` (`Standard_D4s_v5`):
   `run-all.sh --candidate v1.3.0-rcN --candidate-full v1.3.0-rcN --previous v1.2.2 --previous-commit "$(git rev-list -n 1 v1.2.2)" --label v1.3.0-rcN-d4s_v5`
   (`--previous` is the newest stable release before this one, and the gate
   checks its commit against the tag; if another rustc built its binaries than
   the candidate's, give builds of the tag by the candidate's rustc instead,
   `--previous <default build> --previous-full <lua,tls build> --previous-tag v1.2.2`)
   (`--candidate-full` takes the RC's `full` tarball, or a `lua,tls` build of
   the same commit; without it suite 25's `scripts` is skipped and the release
   gate refuses the run). The Actions workflow (below) builds both. Suites
   that declare `min_cpus` above the machine's 4 CPUs are not run there
   (`needs_more_cpus` in `env.json`, their metrics "not run").
2. For those suites, the same candidate with `FULL=1` on a machine with at
   least that many CPUs (`Standard_D8s_v5` for `min_cpus=8`):
   `run-all.sh --candidate v1.3.0-rcN --candidate-full v1.3.0-rcN --previous v1.2.2 --previous-commit "$(git rev-list -n 1 v1.2.2)" --min-cpus-only --label v1.3.0-rcN-d8s_v5`.
   Their baseline values were recorded on that machine (`recorded.vm`), and
   each metric is judged on the machine size it was recorded on. Host-speed
   scaling (below) works per run: each run's factors come from the v1.2.2
   values of the suites it ran, against their own recorded ones, so the two
   machine sizes never mix. With no suite declaring `min_cpus`, this step
   runs nothing and is not needed.
3. Every gate must pass in both. A failure is either a regression to fix
   before the release, or an intended change that is explained in the
   release PR, after which the baseline is re-recorded.
4. Commit both `results/<label>/` with the release PR, so the release's
   numbers stay next to the harness that produced them. The release workflow
   refuses a stable tag unless the committed runs together cover every suite
   (`scripts/release/check-regression-results.sh vX.Y.Z --ref HEAD`, or with
   `--runs v1.3.0-rcN-d4s_v5,v1.3.0-rcN-d8s_v5` to judge just those: runs
   with verdict `ok` whose candidate commit is an ancestor of the tag, with
   `src/`, `Cargo.toml`, `Cargo.lock` and `rust-toolchain.toml` unchanged
   since, and every `min_cpus` suite run on a machine that big; it names
   every suite no run covers). The Actions workflow "Regression suite"
   (`.github/workflows/regression-suite.yml`) makes both machines (the
   second with `big`, its default), builds the candidate on each, runs the
   suite and uploads each `results/<label>/` as an artifact;
   docs/RELEASING.md has the steps.
5. For a new improvement in the release, its suite and its first recorded
   values land with the fix's PR (or right after it), not at release time.

## Adding a suite

Checklist (the release gate refuses a tree that misses any of these):

- [ ] The suite's number is free (directory and open PRs).
- [ ] If its load generator is the limit on the `Standard_D4s_v5`, it declares
      `S = Suite("NN-name", [...], min_cpus=8)`; its README text runs it with
      `run-all.sh --min-cpus-only`, not `--only NN`.
- [ ] Its baseline is recorded (`--record`) **on the machine it declares**: a
      `Standard_D4s_v5` without `min_cpus`, a `Standard_D8s_v5` with
      `min_cpus=8` (`--min-cpus-only --record`). A suite with no rows in
      `baseline.json` fails the gate ("no recorded values"), and so does a
      run whose rows say `new`.
- [ ] Recorded with a candidate built by the release's rustc (or newer), and
      without `ALLOW_VM_CHANGE`/`REGRESS_ALLOW_RUSTC`: the gate refuses runs
      that used either.
- [ ] Every configuration states `threads=N` (`lib/suite.py` refuses one
      that does not, and the run is then `INVALID`): the count you record
      it with, so a later change of the default worker count does not move
      its rows. Only `32-default-threads` uses `threads=0` (the default).
- [ ] Its row in the table above, its gates explained in its docstring.

A suite is `suites/NN-name.py`. `run-all.sh` picks up every file named
`[0-9][0-9]-*.py`, in order.

```python
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "lib"))
from suite import Suite, Config, THROUGHPUT, MEMORY, WORST_PING, KEEP_IMPROVEMENT, EXACT, rel, bound, info, median, scaled
from probe import Probe   # PING probes
from rss import vmrss_mib, used_memory_mib, sample_at

S = Suite("05-example", [
    Config("tokio", io="tokio", threads=2),                       # all three engines
    Config("uring1", io="uring", threads=1, engines=("v1_2_2", "candidate")),
    Config("big", threads=2, full_only=True),                    # FULL=1 only
])

@S.run
def run(ctx):                 # one engine, one configuration, a fresh server
    c = ctx.client()          # redis-py client on ctx.port; ctx.pid is the server's pid
    ...                       # ctx.engine: v1_2_2 | candidate | redis; ctx.kind: kividb | redis
    ctx.emit("load_s", secs, "s", "lower", gate=THROUGHPUT, samples=[...])
    ctx.raw["anything"] = ...  # goes into raw.tar.gz

if __name__ == "__main__":
    sys.exit(S.main())
```

- Use the named tolerances in `lib/suite.py` (`THROUGHPUT`, `MEMORY`,
  `GIVE_BACK`, `WORST_PING`, `KEEP_IMPROVEMENT`, `EXACT`) unless the metric
  needs another, and say why in the suite's docstring and in this README.
- Make the data deterministic, warm up, take the median of 3 where a run is
  cheap, and keep each server run under `SUITE_TIMEOUT`.
- Wrap dataset sizes in `scaled()` so `SCALE=0.01` can smoke-test the suite.
- A suite whose load generator, not the server, is the limit on the
  `Standard_D4s_v5` declares the CPUs it needs, in one line:
  `S = Suite("18-example", [...], min_cpus=8)`. `run-all.sh` then does not
  run it on a smaller machine (`needs_more_cpus` in `env.json`: not run, not
  `INVALID`); `--only 18` runs it anyway and makes the run `INVALID` ("not
  valid for the gate"); `--min-cpus-only` on a big enough machine runs only
  such suites. Record its baseline on that machine
  (`run-all.sh --min-cpus-only --record` on a `Standard_D8s_v5`): its
  metrics then carry that `recorded.vm`, and the release gate needs its run
  from such a machine (see "How a release uses it").
- A configuration that needs Lua says `Config(..., lua=True)`: `run-all.sh`
  then starts v1.2.2's `full` build (fetched to
  `$REGRESS_CACHE/releases/v1.2.2/full/kividb`, SHA-256 checked) and the
  `--candidate-full` binary under the usual engine names `v1_2_2` and
  `candidate`, and skips the configuration when `--candidate-full` is not
  given. `env.json` lists both binaries as `v1_2_2_full` and `candidate_full`.
- Smoke it (`SCALE=0.01 run-all.sh --only 05 ...`), then run it for real with
  `--only 05 --record`, and twice more without `--record` to see the noise;
  widen a tolerance only for noise you measured.
- A suite that needs several servers declares its configuration
  `Config(..., self_hosted=True)` and starts them with `lib/nodes.py`
  (`with Nodes(ctx) as ns: nodes = ns.cluster(3)`); `ctx.bin` is the engine's
  binary and `ctx.port`/`ctx.pid` are None. A suite that needs one more
  server beside run-all.sh's uses `ns.start()` the same way.
- Record it (`--record`) unless every gate it emits is session-relative
  (`vs_v1_2_2`, `vs_redis`, `info`): the release gate refuses a suite with no
  rows in `baseline.json` (`scripts/release/regression_gate.py`, `unrecorded()`)
  except such a session-only one (`session_only()`), which needs nothing
  recorded. One row with a recorded gate (`rel`, `ratio`, `bound`) and the
  suite must be recorded like any other. Recording freezes each gate as the
  suite declared it then, so a suite that picks a row's gate at run time
  (`29-unpipelined-commands`: client-limited rows are `info`) must stay
  session-only. A run covers a session-only suite only if at least one of
  its `vs_v1_2_2`/`vs_redis` gates passed and none was skipped (no v1.2.2 or
  Redis value): rows that are all `info` judge nothing, and a session-only
  suite no run judged is refused like an unrecorded one (`session_exempt()`).
- State `threads=` on every `Config`.
- Add its row to the table at the top and its numbers below.

## Recorded run, suites 01-04

Recorded 2026-11-14 on an Azure Standard_D4s_v5 (4 vCPU, Xeon Platinum 8370C,
16 GB, Ubuntu 24.04, kernel 7.0.0-1017-azure, glibc 2.39), Python 3.12.3,
redis-py 5.2.1. Client and server on the same VM.

| engine | build | SHA-256 |
|---|---|---|
| v1.2.2 | `kividb-linux-x86_64.tar.gz` of the v1.2.2 release (checked against its `SHA256SUMS.txt`) | tarball `3af9821b71801006835b7fc208a16a890fb0c8fa709ffabf2ad115641da9c51d`, binary `38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e` |
| candidate | master `2468f226`, `cargo build --release` (LTO fat, default features: glibc, no Lua) on the VM | binary `76dcdd0414c70f4501de77d99f9dcf189c2b4d5f626ac6c0fc12843aa9d6e7af` |
| Redis | 8.10.2 built from its tag (`/opt/redis-8.10.2` on our VM image), jemalloc 5.3.0 | binary `b0cd304980112fa6cd8dced524fdd6b136fd8efb802f5cf9e81610051a11891c` |

Runs, all in `results/`:

- `master-2468f226-d4s_v5`: the recorded run, `FULL=1 --record`, all four suites.
- `master-2468f226-d4s_v5-04`: suite 04 recorded again (its summary says
  `rec04`) after its io_uring gate moved from the median probe to the
  least-stalled probe (the median of four probes flips when two of them share
  the command's ring).
- `master-2468f226-d4s_v5-rerun`: the noise check, the same binaries again
  without `FULL`, compared with the baseline: every gate passed.

Run time per suite: 01 136 s, 02 261 s (711 s with `FULL=1`), 03 200 s,
04 200 s; about 13 minutes for a default run, 21 with `FULL=1`.

Recorded values (medians where the suite takes them; counts, call counts and
informational rows are in `baseline.json` and the summaries):

| suite / config | metric | v1.2.2 | candidate | Redis 8.10.2 | gate |
|---|---|---:|---:|---:|---|
| 01-scan-match / default | hscan_match_c1000_ms (ms) | 443.7 | 428.0 | 41.4 | rel 35% |
| 01-scan-match / default | keys_schedule_ms (ms) | 116.9 | 60.4 | 130.6 | rel 10% |
| 01-scan-match / default | scan_all_c1000_ms (ms) | 3,616 | 2,180 | 2,213 | rel 10%; keep 60% of gain; <= 1.3x Redis |
| 01-scan-match / default | scan_infix_c1000_ms (ms) | 2,696 | 1,494 | 1,801 | rel 10%; keep 60% of gain; <= 1.3x Redis |
| 01-scan-match / default | scan_match_c10000_ms (ms) | 823.3 | 238.9 | 390.7 | rel 10%; keep 60% of gain; <= 1.3x Redis |
| 01-scan-match / default | scan_match_c1000_ms (ms) | 1,672 | 406.2 | 570.5 | rel 10%; keep 60% of gain; <= 1.3x Redis |
| 01-scan-match / default | sscan_match_c1000_ms (ms) | 943.5 | 1,093 | 38.9 | rel 35% |
| 01-scan-match / default | zscan_match_c1000_ms (ms) | 799.5 | 829.5 | 50.4 | rel 35% |
| 02-growth-ping / ex17m | load_s (s) | 145.5 | 143.2 | 149.1 | rel 10% |
| 02-growth-ping / ex17m | ping_max_ms (ms) | 160.5 | 17.0 | 12.2 | rel 50% or Redis+10 |
| 02-growth-ping / ex17m | ping_p99_ms (ms) | 3.36 | 3.64 | 1.91 | rel 50% or Redis+10 |
| 02-growth-ping / ex17m | rss_loaded_mib (MiB) | 1,506 | 1,507 | 2,084 | rel 5% |
| 02-growth-ping / ex17m | used_memory_mib (MiB) | 1,613 | 1,613 | 2,027 | rel 5% |
| 02-growth-ping / tokio | load_s (s) | 51.3 | 50.8 | 52.2 | rel 10% |
| 02-growth-ping / tokio | ping_max_ms (ms) | 112.1 | 9.66 | 8.19 | rel 50% or Redis+10; keep 60% of gain |
| 02-growth-ping / tokio | ping_p99_ms (ms) | 1.98 | 3.03 | 1.38 | rel 50% or Redis+10 |
| 02-growth-ping / tokio | rss_loaded_mib (MiB) | 524.2 | 525.0 | 552.0 | rel 5% |
| 02-growth-ping / tokio | used_memory_mib (MiB) | 511.4 | 511.4 | 534.7 | rel 5% |
| 02-growth-ping / uring1 | load_s (s) | 53.3 | 55.6 | - | rel 10% |
| 02-growth-ping / uring1 | ping_max_ms (ms) | 72.7 | 20.8 | - | rel 50% or Redis+10; keep 60% of gain |
| 02-growth-ping / uring1 | ping_p99_ms (ms) | 0.71 | 1.54 | - | rel 50% or Redis+10 |
| 02-growth-ping / uring1 | rss_loaded_mib (MiB) | 524.4 | 524.5 | - | rel 5% |
| 02-growth-ping / uring1 | used_memory_mib (MiB) | 511.5 | 511.6 | - | rel 5% |
| 03-give-back / churn | rss_after_15s_mib (MiB) | 483.5 | 429.4 | 616.5 | rel 25% or +5 |
| 03-give-back / churn | rss_after_1_5s_mib (MiB) | 483.5 | 429.4 | 737.1 | rel 25% or +5 |
| 03-give-back / churn | rss_after_5s_mib (MiB) | 483.5 | 429.4 | 670.2 | rel 25% or +5 |
| 03-give-back / churn | rss_loaded_mib (MiB) | 788.6 | 789.3 | 746.3 | rel 5% |
| 03-give-back / churn | used_loaded_mib (MiB) | 742.5 | 742.6 | 719.1 | rel 5% |
| 03-give-back / hashdel | rss_after_15s_mib (MiB) | 196.4 | 13.6 | 19.5 | rel 25% or +5 |
| 03-give-back / hashdel | rss_after_1_5s_mib (MiB) | 196.4 | 13.6 | 75.8 | rel 25% or +5; keep 60% of gain |
| 03-give-back / hashdel | rss_after_5s_mib (MiB) | 196.4 | 13.6 | 56.2 | rel 25% or +5 |
| 03-give-back / hashdel | rss_loaded_mib (MiB) | 369.6 | 369.9 | 124.5 | rel 5% |
| 03-give-back / hashdel | used_loaded_mib (MiB) | 295.9 | 295.9 | 109.2 | rel 5% |
| 03-give-back / hdel | rss_after_15s_mib (MiB) | 74.1 | 13.6 | 13.6 | rel 25% or +5 |
| 03-give-back / hdel | rss_after_1_5s_mib (MiB) | 74.1 | 13.6 | 39.3 | rel 25% or +5; keep 60% of gain |
| 03-give-back / hdel | rss_after_5s_mib (MiB) | 74.1 | 13.6 | 24.5 | rel 25% or +5 |
| 03-give-back / hdel | rss_loaded_mib (MiB) | 137.7 | 138.2 | 47.3 | rel 5% |
| 03-give-back / hdel | used_loaded_mib (MiB) | 132.8 | 132.8 | 29.5 | rel 5% |
| 04-long-commands / tokio | del_cmd_ms (ms) | 132.2 | 143.3 | 333.5 | rel 10% |
| 04-long-commands / tokio | del_worst_ping_max_ms (ms) | 131.2 | 1.22 | 335.7 | max 20 |
| 04-long-commands / tokio | del_worst_ping_ms (ms) | 131.0 | 0.94 | 332.7 | max 20 |
| 04-long-commands / tokio | keys_cmd_ms (ms) | 141.1 | 161.3 | 216.5 | rel 10%; <= 0.85x v1.2.2 |
| 04-long-commands / tokio | keys_worst_ping_max_ms (ms) | 132.1 | 8.09 | 205.1 | max 20 |
| 04-long-commands / tokio | keys_worst_ping_ms (ms) | 129.3 | 5.94 | 203.6 | max 20 |
| 04-long-commands / tokio | scan_cmd_ms (ms) | 254.3 | 112.5 | 471.7 | rel 10% |
| 04-long-commands / tokio | scan_worst_ping_max_ms (ms) | 243.4 | 5.19 | 467.2 | max 20 |
| 04-long-commands / tokio | scan_worst_ping_ms (ms) | 241.0 | 0.45 | 461.2 | max 20 |
| 04-long-commands / uring | del_cmd_ms (ms) | 136.4 | 134.3 | - | rel 10% |
| 04-long-commands / uring | del_least_worst_ping_ms (ms) | 0.21 | 0.41 | - | rel 50% or +10 |
| 04-long-commands / uring | del_worst_ping_ms (ms) | 135.8 | 132.9 | - | info |
| 04-long-commands / uring | keys_cmd_ms (ms) | 145.6 | 153.6 | - | rel 10%; <= 0.85x v1.2.2 |
| 04-long-commands / uring | keys_least_worst_ping_ms (ms) | 0.17 | 0.95 | - | rel 50% or +10 |
| 04-long-commands / uring | keys_worst_ping_ms (ms) | 134.9 | 142.8 | - | info |
| 04-long-commands / uring | scan_cmd_ms (ms) | 265.5 | 112.6 | - | rel 10% |
| 04-long-commands / uring | scan_least_worst_ping_ms (ms) | 0.57 | 0.13 | - | rel 50% or +10 |
| 04-long-commands / uring | scan_worst_ping_ms (ms) | 254.9 | 101.6 | - | info |

Run-to-run spread of the candidate between the recorded run and the rerun:
SCAN iterations -2 to +6 %, `KEYS` -2 %, loads -1 to -8 %, memory 0 to +0.2 %,
RSS after give-back +0.7 to +2.2 % (0.1-0.3 MiB), long-command times -3 to
+4 %. Larger: `SSCAN`/`ZSCAN` of 200k members -28 % / -16 % (hence their 35 %
gate), the worst PING of the growth load (9.7 vs 8.5 ms on Tokio, 20.8 vs
9.4 ms on io_uring with one thread), and sub-10 ms worst PINGs during long
commands on Tokio (0.4-8 ms), which is why those use an absolute 20 ms bound.

What this run shows besides the gated gains:

- `KEYS user:99*` over 2M keys takes 161-164 ms on master against 141-142 ms
  on v1.2.2 on Tokio (about 15 % slower), and 154-163 ms against 146-149 ms on
  io_uring; `KEYS schedule:*` is twice
  as fast. Fixed in #789 (below).
- The incremental table growth (#780) raised the growth load's PING p99 on
  Tokio from 2.0 to 3.0 ms (and 0.7 to 1.5 ms on io_uring with one thread),
  while its worst PING fell from 112 to 9.7 ms.
- `SCAN 0 MATCH user:99* COUNT 2000000` takes 112 ms instead of 254-265 ms.

### #789: `KEYS` with a selective pattern

`KEYS` matched every key in place through the general glob matcher
(`glob_redis::match_from`): 136 instructions a key for `user:99*`, 76 % of
the command. v1.2.2 copied every key and checked each one's time to live as
well, twice the instructions, and was still faster: matching interleaved
with the walk over 2M entries costs more time than its instruction count
says. Since #789 `KEYS` makes the pattern ready once (`glob_redis::Glob`,
as `SCAN` does), tells most keys by their first or last byte, and writes
matches straight into the reply. Not related to #757: the loss was the same
on io_uring, where `long_work` does nothing.

Instructions of one `KEYS` over `DEBUG POPULATE 2000000 user` (callgrind,
whole server, Tokio):

| pattern | v1.2.2 | master `5809ac61` | #789 |
|---|---:|---:|---:|
| `user:99*` (11,111 keys) | 697.9 M | 358.5 M | 184.9 M |
| `schedule:*` (none) | 491.3 M | 150.1 M | 110.0 M |

Wall time on a D4s_v5, median of 7 (9 for suite 01's keyspace), one engine
at a time:

| | v1.2.2 | master `5809ac61` | #789 |
|---|---:|---:|---:|
| `KEYS user:99*`, Tokio, no other client | 137-139 ms | 143-145 ms | 83-84 ms |
| same, with suite 04's four PING probes | 137-138 ms | 153-155 ms | 87 ms |
| same, io_uring, no other client | 136-138 ms | 142-146 ms | 83-84 ms |
| suite 01's keyspace: `KEYS schedule:*` | 113 ms | 57 ms | 54 ms |
| suite 01's keyspace: `KEYS user:99*` | 135 ms | 144 ms | 82 ms |
| suite 01's keyspace: `KEYS *:1999` | 203 ms | 309 ms | 59 ms |

Suites 01 and 04 with the fix (`results/pr789-d4s_v5`, compared with the
baseline recorded above, the new gate included): every gate passed;
`keys_cmd_ms` 90.2 ms against v1.2.2's 136.9 on Tokio (0.66x) and 87.0
against 141.8 on io_uring (0.61x), `keys_schedule_ms` 53.7 ms (recorded
60.4), and the `SCAN` rows within their recorded values. Two more runs of
the same build before the gate was added gave 90.0/87.9 ms (0.61x/0.61x)
and 97.5/94.3 ms (0.72x/0.67x, before the comparison was inlined). The probes' extra 10 ms on master is the PINGs being served
meanwhile, which is #757's point: v1.2.2 served none.

### #762: io_uring, the long command's own thread

Suite 04 re-recorded on a `Standard_D8s_v5` (`results/pr-762-d8s_v5-r2`,
rustc 1.100.0, all three engines, `ALLOW_VM_CHANGE=1`; checked again by
`results/pr-762-d8s_v5-r2-verify`, verdict ok). It adds the configuration
`uring1` (one ring: every probe on the command's thread), with `del_multi`
(`DEL big user:1`, which takes the command gate alone), `hgetall`
(`HGETALL` of a 1M-field hash) and, beside the 4 `PING` probes, 4 `GET` and
4 `SET` probes on random keys of the 2M. The worst-PING rows of `uring` are
gated as Tokio's are (at most 20 ms). Worst request while the command ran,
median of 3 runs, `PING` / `GET` / `SET`:

| `uring1` | master `f4806977` (`results/master-f4806977-d8s_v5-04`) | #762 | v1.2.2 (`PING`) |
|---|---:|---:|---:|
| `KEYS user:99*` over 2M keys | 74.1 / 74.2 / 74.3 ms | 1.1 / 1.1 / 1.1 ms | 131.1 ms |
| `SCAN ... COUNT 2000000` | 49.6 / 49.7 / 49.6 ms | 0.6 / 0.7 / 0.7 ms | 271.1 ms |
| `DEL` of a 3M-field hash | 126.5 / 126.7 / 126.7 ms | 0.1 / 0.3 / 0.2 ms | 127.3 ms |
| `DEL` of the hash and another key | 126.1 / 126.3 / 126.1 ms | 0.07 / 0.08 / 0.10 ms | 127.5 ms |
| `HGETALL` of 1M fields | 39.0 / 39.0 / 39.0 ms | 8.3 / 8.3 / 8.3 ms (max 10.4) | 61.5 ms |

What is moved to the pool is the work, not its locks. The run of `HGETALL`
holds its key's shard for reading while it builds the reply, so a `SET` to a
key of that shard (one of 64 on 8 CPUs) waits for it, and holds up its ring
thread; the thread also handles the 1M-field reply itself. The two were not
told apart: the result is 6-10 ms behind an `HGETALL` of 1M fields, against
39 ms on master. In the recording run, 4 `SET`s of about 8,000 took over
10 ms in one run, none in the other two (`hgetall_set_over_10ms`); p99.9 of
the probes over the whole command was 1-3.5 ms. A command that takes the
command gate alone waits for a `KEYS` or `SCAN` run on the pool in the same
way (not probed here). The commands take as long as before (`KEYS` 92 ms,
`SCAN` 66 ms, `DEL` 132-150 ms on `uring1`, with the 12 probes beside them).
The master run is `--engines candidate` and fails the new gates, as it
should.

## Recorded run, suites 05-13

Recorded 2026-11-14 on the same VM size and image as suites 01-04 (Azure
Standard_D4s_v5, Xeon Platinum 8370C, Ubuntu 24.04, kernel 7.0.0-1017-azure,
glibc 2.39, Python 3.12.3, redis-py 5.2.1, numpy 2.1.3), a fresh VM, with the
same v1.2.2 and Redis binaries (the pinned SHA-256s). The candidate is master
`d66f0f93` (`cargo build --release`, default build, glibc), binary
`9771dc1ec052679fa29498cf39b3daedb3f5718d29bc1501732aa32c2df5f556`. `redis-cli`
for the reshard: Ubuntu's 7.0.15 (`/usr/bin/redis-cli`).

Runs, all in `results/`:

- `master-d66f0f93-d4s_v5-part2`: the recorded run, `--only 05,...,13 --record`.
- `master-d66f0f93-d4s_v5-part2-09`: suite 09 recorded again after the
  `f32_768_10k` configuration was added and its q/s gate lost the ratio.
- `master-d66f0f93-d4s_v5-part2-rerun1`: the first noise check. Its one
  failure, `07-save-ping` `save_ms` (503 ms against 339), is why the SAVE time
  is no longer gated; `06` and `08` gates were widened the same way, from
  this run's spread (see Tolerances).
- `master-d66f0f93-d4s_v5-part2-rerun2` and `master-d66f0f93-d4s_v5-part2-09-rerun`:
  the second noise check with the final gates: every gate passed.
- `simd-9501caa6-d4s_v5-09` and `simd-9501caa6-d4s_v5-09-rerun`: suite 09 on
  #793's branch, on a D4s_v5 about 40 % slower at f32 `VSIM` than the one
  above (v1.2.2: 639-679 q/s against 1,104-1,124), so the unchanged f32 row
  failed its absolute q/s gate in both while the f32 code did not change.
  Only `q8_768_10k` `vsim_qps` was re-recorded from the first, with the new
  ratio gate; the rerun is its noise check.
- `master-5da74c98-09-record-d4s_v5` and `master-5da74c98-09-judge-d4s_v5`:
  suite 09 recorded again on master `5da74c98` (2026-12-06; the first
  recording is from `d66f0f93`, before the graph of #710 and its 4,096-element
  threshold), `run-all.sh --candidate target/release/kividb --candidate-full
  target-full/release/kividb --only 09 --record`, both builds by rustc 1.100.0,
  and the same command without `--record` as the judging run: verdict `ok`,
  16 metrics, none failed. The record run itself, judged against the old
  values, failed 4 gates (`bin_768_50k` and `q8_768_50k` `bytes_per_vector`,
  `f32_768_10k` and `q8_768_10k` `vadd_per_s`): the changes #710 makes.

Run time per suite: 05 109 s, 06 27 s, 07 10 s, 08 59 s, 09 180 s, 10 2 s
(after the RedisVL venv exists; its first install takes about a minute),
11 3 s, 12 4 s, 13 380-500 s (v1.2.2's reshard alone takes 270-380 s); about
13-15 minutes, so about 27 minutes for a default run of 01-13 and 35 with
`FULL=1`.

What each PR claimed and what this VM measured (the PRs' machines differ; the
gates compare within this suite):

| row of docs/PERFORMANCE.md | PR | PR: 1.2.2 / 1.3.0 / Redis | here: v1.2.2 / master / Redis 8.10.2 |
|---|---|---|---|
| `--cluster reshard` of 1,000 slots, 3 masters, 3M keys | #724 | 272.2 s / 23.6 s / - | 268-382 s / 25.3-27.0 s / 6.8-7.7 s (183,078 keys move) |
| connections each other master gets for 2,000 `FT.SEARCH` | #725 | 2,001 / <= 20 (1-16 kept) / n/a | 2,000 / 1 (2 kept) / n/a |
| connections the target gets for 2,000 `MIGRATE`s | #733 | 2,000 / 1 / 1 | 2,000 / 1 / 1 |
| stream, one field, 1M entries, B an entry | #683 | 158.4 / 6.1 / - | 158.4 / 6.23 / 13.1 |
| stream, five shared fields, 200k entries | #683 | 478.5 / 51.2 / - | 478.4 / 14.65 / 26.2 (values `v`, not the PR's) |
| stream, five unique field names | #683 | 498.6 / 101.1 / - | 478.4 / 54.0 / 75.4 (names `a<i>`..`e<i>`) |
| stream, one 200-byte value | #683 | 350.9 / 215.8 / - | 350.9 / 216.5 / 216.3 |
| RSS, 1M one-field entries | #683 | 207 MB / 22 MB / - | 195.8 / 20.7-20.9 / 25.4 MiB |
| `XINFO CONSUMERS`, 200k pending over 50 consumers | #736 | 82.5 / 0.059 ms / - | 65.0-65.8 / 0.37-0.40 / 0.36 ms (from Python, one client: includes the round trip) |
| `XADD` to a stream polled by `XINFO CONSUMERS` every 50 ms | #736 | 38,820 / 104,384 /s / - | 42,800-47,500 / 102,500-117,400 / 143,500-144,100 /s |
| another client's `PING` during a `SAVE` of 1.5M keys | #696 | 532 ms / at once / - | 292-336 / 1.1-2.0 / 501-588 ms (Redis blocks all clients by design) |
| `FT.INFO` beside 5.4M keys (p50) | #727 | 53 / 0.06 ms / - | 115-117 / 0.096-0.125 ms / - |
| `SET`s a second beside 4 `FT.INFO` pollers | #727 | 15-20k / 50-65k / - | 33-113 / 47,400-53,700 / - |
| vector set, 768-d, 50k, `Q8`, B a vector | #730, #710 | 3,168 / 864 / 1,526 (#730's run kept no graph) | 3,168 / 1,255 / 1,526 (master, with the graph of #710; 863.7 in this suite's first recording, without it) |
| the same, `BIN` | #730, #710 | 3,168 / 192 / 854 (no graph) | 3,168 / 551.9 / 854 (with the graph; 191.7 without it) |
| `VSIM` q/s, 768-d, 10k, `Q8`, 8 clients | #730, #710 | 1,637 / 12,635 / 23,625 (HNSW) | 902-921 / 11,876-12,060 / 7,461-7,466 (HNSW): master's `VSIM` searches its graph (970-986 q/s in this suite's first recording, an exact scan) |
| the same, before #710 (another D4s_v5, slower: v1.2.2 f32 639-679) | #793 | 686 / 2,621 / 6,960 (HNSW) | 679 / 2,493 / 6,732 (HNSW): an exact scan with the int8 kernel of #793 |
| RedisVL 0.32.0 checks passed | #779 | 59 / 67 / 67 | 59 / 67 / not run (no Query Engine module in this Redis build) |

Recorded values (counts, timings shown for information and the rows of
`load_s` are in `baseline.json` and the summaries):

| suite / config | metric | v1.2.2 | candidate | Redis 8.10.2 | gate |
|---|---|---:|---:|---:|---|
| 05-stream-memory / one1m | one_field_bytes_per_entry (B) | 158.4 | 6.23 | 13.10 | rel 5% or +1; keep 60% of gain |
| 05-stream-memory / one1m | one_field_rss_mib (MiB) | 195.8 | 20.71 | 25.44 | rel 5% or +5; keep 60% of gain |
| 05-stream-memory / shapes | shared5_bytes_per_entry (B) | 478.4 | 14.65 | 26.16 | rel 5% or +1; keep 60% of gain |
| 05-stream-memory / shapes | unique5_bytes_per_entry (B) | 478.4 | 54.01 | 75.36 | rel 5% or +1; keep 60% of gain |
| 05-stream-memory / shapes | val200_bytes_per_entry (B) | 350.9 | 216.5 | 216.3 | rel 5% or +1; keep 60% of gain |
| 05-stream-memory / shapes | xadd5_rps (req/s) | 332,447 | 535,332 | 516,529 | rel 15% |
| 05-stream-memory / shapes | xrange5_count10_rps (req/s) | 89,955 | 86,381 | 131,810 | rel 15% |
| 05-stream-memory / shapes | xrange_one_id_rps (req/s) | 485,437 | 443,262 | 454,545 | rel 15% |
| 06-stream-consumers / pel | pending_bytes_per_entry (B) | 115.9 | 122.3 | 166.7 | rel 5% or +2 |
| 06-stream-consumers / pel | xadd_other_stream_rps (req/s) | 103,520 | 104,384 | 139,958 | rel 25% |
| 06-stream-consumers / pel | xadd_polled_stream_rps (req/s) | 42,799 | 117,371 | 144,092 | rel 25%; keep 60% of gain |
| 06-stream-consumers / pel | xinfo_consumers_ms (ms) | 65.19 | 0.395 | 0.362 | rel 50% or +0.5; keep 60% of gain |
| 06-stream-consumers / pel | xpending_c50_ms (ms) | 1.61 | 0.11 | 0.0859 | rel 50% or +0.5; keep 60% of gain |
| 06-stream-consumers / pel | xpending_summary_ms (ms) | 7.59 | 0.193 | 0.165 | rel 50% or +0.5; keep 60% of gain |
| 06-stream-consumers / pel | xreadgroup_c50_history_ms (ms) | 1.59 | 0.133 | 0.0992 | rel 50% or +0.5; keep 60% of gain |
| 07-save-ping / tokio1 | ping_during_save_max_ms (ms) | 338.2 | 2.19 | 531.7 | max 20 |
| 07-save-ping / tokio1 | ping_during_save_ms (ms) | 333.3 | 1.48 | 501.4 | max 20 |
| 08-ft-info / ftinfo | ft_info_text_ms (ms) | 116.3 | 0.12 | - | rel 50% or +0.5; keep 60% of gain |
| 08-ft-info / ftinfo | ft_info_vec_ms (ms) | 116.7 | 0.125 | - | rel 50% or +0.5; keep 60% of gain |
| 08-ft-info / ftinfo | hset_vec_doc_rps (req/s) | 110,865 | 107,797 | - | rel 15% |
| 08-ft-info / ftinfo | set_rps_beside_ft_info (req/s) | 113.1 | 47,430 | - | rel 20% |
| 08-ft-info / ftinfo | vec_doc_bytes (B) | 474.5 | 494.1 | - | rel 5% or +4 |
| 09-vector-sets / bin_768_50k | bytes_per_vector (B) | 3,168 | 551.9 | 854.2 | rel 5%; keep 60% of gain |
| 09-vector-sets / bin_768_50k | recall_at_10 (ratio) | 1 | 0.103 | 0.105 | rel 2% |
| 09-vector-sets / f32_768_10k | recall_at_10 (ratio) | 1 | 1 | 1 | rel 2% |
| 09-vector-sets / f32_768_10k | vadd_per_s (VADD/s) | 66,104 | 7,101 | 2,130 | rel 25% |
| 09-vector-sets / f32_768_10k | vsim_qps (q/s) | 913.5 | 6,954 | 5,949 | rel 25% |
| 09-vector-sets / q8_768_10k | recall_at_10 (ratio) | 1 | 0.972 | 0.972 | rel 2% |
| 09-vector-sets / q8_768_10k | vadd_per_s (VADD/s) | 66,450 | 12,202 | 3,697 | rel 25% |
| 09-vector-sets / q8_768_10k | vsim_qps (q/s) | 921.0 | 11,876 | 7,461 | rel 25%; keep 60% of gain |
| 09-vector-sets / q8_768_50k | bytes_per_vector (B) | 3,168 | 1,255 | 1,526 | rel 5%; keep 60% of gain |
| 09-vector-sets / q8_768_50k | recall_at_10 (ratio) | 1 | 0.964 | 0.963 | rel 2% |
| 10-redisvl / redisvl | checks_failed (checks) | 8 | 0 | - | max 0 |
| 10-redisvl / redisvl | checks_passed (checks) | 59.00 | 67.00 | - | exact |
| 11-migrate-conns / migrate | keys_left_on_source (keys) | 0 | 0 | 0 | exact |
| 11-migrate-conns / migrate | keys_on_target (keys) | 2,000 | 2,000 | 2,000 | exact |
| 11-migrate-conns / migrate | target_connections (connections) | 2,000 | 1 | 1 | max 3 |
| 12-search-fanout / cluster3 | peer_connections_max (connections) | 2,000 | 1 | - | max 20 |
| 12-search-fanout / cluster3 | searches_per_s (searches/s) | 4,520 | 5,772 | - | rel 25% |
| 12-search-fanout / cluster3 | searches_wrong_count (searches) | 0 | 0 | - | exact |
| 13-cluster-reshard / reshard1000 | cluster_check_failed (-) | 0 | 0 | 0 | max 0 |
| 13-cluster-reshard / reshard1000 | keys_after (keys) | 3,000,000 | 3,000,000 | 3,000,000 | exact |
| 13-cluster-reshard / reshard1000 | keys_moved (keys) | 183,078 | 183,078 | 183,078 | exact |
| 13-cluster-reshard / reshard1000 | reshard_s (s) | 381.8 | 25.30 | 7.11 | info |
| 13-cluster-reshard / reshard1000 | reshard_gate_s (s) | - | - | - | at most 0.10x v1.2.2 in the same run (0.066 on the recorded run); recorded by the next `--record` |

Run-to-run spread of the candidate over the three runs: memory per item 0 %
(deterministic), RSS +1 %; `redis-benchmark` rates of `05` -4 to +8 %, of
`06` -13 to +17 %, of `08` +1 to +13 %; command latencies of `06`/`08` 0 to
-22 % (sub-millisecond values from one Python client); worst `PING` during
`SAVE` 1.1-2.8 ms; `VSIM` q/s -3 to +18 % (the 50k rows: about 110-140 q/s)
and VADD/s 0 to +4 %; reshard +3 to +7 %; connection counts, key counts and
RedisVL checks exact.

What these runs show besides the gated gains:

- **Suite 09's rows are the ones of a set with an HNSW graph (#710).** A set of
  4,096 elements or more has one, so the 10,000-vector configurations and the
  50,000-vector ones all search it. `VSIM` of 10,000 768-d vectors answers
  11,876-12,060 q/s as `Q8` and 6,954-6,995 as f32, against v1.2.2's 902-923
  (an exact scan) and Redis's 7,461-7,466 and 5,949-6,132 (Redis's HNSW);
  50,000 `Q8` vectors 8,031-8,865 q/s against v1.2.2's 105-109 and Redis's
  5,782-6,289, and `BIN` 12,194-12,563 against 103-108 and 7,349-7,378 (the
  50k rows are shown, not gated). The graph holds each vector once, as the
  set stores it, and its links are the memory cost: 50,000 vectors take 1,255 B
  each as `Q8` (v1.2.2 3,168 B stored as f32, Redis 1,526 B with its graph) and
  551.9 B as `BIN` (Redis 854 B), a gain of 2.5x and 5.7x over v1.2.2's; this
  suite's first recording, which was made before the graph and kept no links,
  has 863.7 B and 191.7 B (3.7x and 16.5x). Recall is the one of the recorded
  `Q8` and `BIN` vectors (0.964-0.972 and 0.103, within 0.002 of Redis's).
- `VADD` links each element into the graph: 7,057-7,101 a second as f32 and
  12,202-12,236 as `Q8` at 10,000 vectors, 8,636-9,032 as `Q8` and 10,763-10,914
  as `BIN` at 50,000, against 62,000 and 52,800 for the same 10,000-vector
  configurations recorded without a graph, v1.2.2's 66,000-66,450 at 10,000 (an
  insert there only stores the vector) and Redis's 2,130-5,323. `VADD` of `Q8`
  costs less than f32 here (the graph's distances are int8 ones).
- The costs the PRs accepted show as they said: `XRANGE - + COUNT 10` over
  five-field entries 4-12 % slower than v1.2.2 (82,600-86,400 against
  89,900-96,500 a second; Redis 130,000-131,800); 122.3 B per pending entry
  against 115.9-116.5 (#736: +7 B); 494.1 B per document of a vector-only
  index against 474.5 (#727: +31 B); `HSET` into it within noise. `XADD` of
  five fields is 60 % faster than on v1.2.2 (535,000-579,000 against
  332,000-343,000).
- `redis-cli --cluster reshard` on master is 3.5-4x slower than on Redis
  (25-27 s against 7 s); #724 says the rest is mostly `MIGRATE` itself.

## Recorded run, suite 14

Recorded 2026-11-14 on an Azure Standard_D4s_v5 (Xeon Platinum 8370C, a
fresh VM of the same image), `FULL=1 --only 14 --record` with the harness of
master `6297d818` (host-speed rules); the candidate is commit `219b9656` of
#798, `cargo build --release`. Runs: `pr759-d4s_v5` (recorded) and
`pr759-d4s_v5-rerun` (the noise check: every gate passed, host factor
1.01x). About 6.5 minutes with `FULL=1`, most of it loading 20M members into
each engine and the `SDIFFSTORE` rows.

Medians of 5 timed runs (ms; `SUNION` 3), recorded run:

| N | command | v1.2.2 | candidate | Redis 8.10.2 | gate |
|---|---|---:|---:|---:|---|
| 1M | `SINTER big small` | 95.75 | 2.33 | 2.56 | rel 50% or 2 ms; keep 60% of gain; <= 2x Redis |
| 1M | `SINTER small big` | 69.5 | 2.09 | 2.30 | same |
| 1M | `SINTERCARD 2 big small` | 92.7 | 0.18 | 0.46 | rel 50% or 2 ms |
| 1M | `... LIMIT 100` | 93.2 | 0.055 | 0.063 | rel 50% or 2 ms |
| 1M | `SINTERSTORE dst big small` | 93.7 | 0.30 | 0.85 | rel 50% or 2 ms |
| 1M | `SDIFF small big` | 69.9 | 1.95 | 2.57 | as `SINTER` |
| 1M | `SDIFFSTORE dst big small` | 288.1 | 253.6 | 314.2 | rel 25% (cost guard) |
| 5M | `SINTER big small` | 535.3 | 2.22 | 3.87 | as above |
| 5M | `SINTER small big` | 446.3 | 2.06 | 3.52 |  |
| 5M | `SINTERCARD 2 big small` | 533.3 | 0.22 | 1.56 |  |
| 5M | `... LIMIT 100` | 533.4 | 0.054 | 0.12 |  |
| 5M | `SINTERSTORE dst big small` | 533.3 | 0.48 | 2.52 |  |
| 5M | `SDIFF small big` | 447.2 | 2.03 | 3.94 |  |
| 5M | `SDIFFSTORE dst big small` | 1,645 | 1,424 | 1,825 |  |
| 20M | `SINTER big small` | 2,573 | 2.29 | 4.76 |  |
| 20M | `SINTER small big` | 2,431 | 2.10 | 3.82 |  |
| 20M | `SINTERCARD 2 big small` | 2,568 | 0.30 | 1.89 |  |
| 20M | `... LIMIT 100` | 2,571 | 0.057 | 0.13 |  |
| 20M | `SINTERSTORE dst big small` | 2,573 | 0.38 | 2.84 |  |
| 20M | `SDIFF small big` | 2,457 | 2.01 | 4.70 |  |
| 20M | `SDIFFSTORE dst big small` | 7,993 | 6,899 | 8,067 |  |
| 1M, Tokio | `SUNION big small` | 1,330 | 1,331 | 1,305 | rel 25% |
| 1M, Tokio | worst `SADD small` during it | 362.7 | 0.48 | 321.9 | max 20 ms (jitter: not scaled) |

The replies (2,097 members at 1M and 20M, 2,098 at 5M; 1,998-1,999 for
`SDIFF`; the `SDIFFSTORE` and `SUNION` sizes) are the same on all three
engines and gated exactly. The candidate's spread between the two runs:
-8 to +4 % on `SINTER`/`SDIFF`, 0 to +3 % on `SDIFFSTORE`, -1 % on
`SUNION`, and -22 to +4 % on the count-only rows (0.05-0.48 ms: round-trip
noise, hence no ratio or Redis gate on them); the worst `SADD` was 0.48 and
0.43 ms. The `SINTER`/`SDIFF` times no longer depend on N: what is left is
the round trip and redis-py building a Python set of ~2,000 members.
`SDIFFSTORE big small` and `SUNION` walk all of `big` on every engine; they
are there so that cost does not grow, and so a writer of the small set is
not held up by the walk (v1.2.2 and Redis hold it for the whole command).

## Recorded run, suite 15

Recorded 2026-11-15 on an Azure Standard_D4s_v5 (Xeon Platinum 8370C),
`--only 15 --record`; the candidate is commit `f767a149` of #822 (#758),
`cargo build --release`. Runs: `pr822-d4s_v5` (recorded) and
`pr822-d4s_v5-rerun` (the noise check: every gate passed). About 5.5 minutes:
3 configurations x 3 engines, each 8 s of warm-up, 20 s measured and the
drain.

Workers are raw sockets in two processes, each sending `BRPOP <270 queues in
an order of its own> 2` again as soon as it is answered; the producer sends
200 `LPUSH queue:<random> job` in one pipeline every 0.1 s (at most about
2,000 jobs/s offered, as in the issue). Recorded run (rerun in brackets):

| workers x queues | metric | v1.2.2 | candidate | Redis 8.10.2 | gate |
|---|---|---:|---:|---:|---|
| 1,000 x 270 | jobs/s | 380 (375) | 1,934 (1,931) | 1,567 (1,569) | rel 10 %; keep 60 % of the gain; <= 1.5x Redis |
| 1,000 x 270 | worst PING | 973 (1,015) ms | 32 (23) | 38 (36) | max(1.5x recorded, Redis + 10 ms) |
| 4,000 x 270 | jobs/s | 8 (39) | 1,924 (1,919) | 950 (975) | rel 10 %; <= 1.5x Redis |
| 4,000 x 270 | worst PING | 20,224 (5,919) ms | 72 (57) | 216 (174) | max(1.5x recorded, Redis + 10 ms) |
| 1,000 x 1 | jobs/s | 1,920 (1,935) | 1,950 (1,950) | 1,838 (1,838) | rel 10 % (guard) |
| 1,000 x 1 | worst PING | 3.0 (2.8) ms | 1.9 (2.4) | 12.2 (11.5) | max(1.5x recorded, Redis + 10 ms) |

The candidate delivers what is offered at every size: the rate is the
producer's, which is why no gate is scaled by the host's speed (`jitter()`),
and the worst `PING` is scheduling, not CPU speed, so it is not scaled
either. v1.2.2's 4,000 x 270 rate is 8-39 jobs/s from run to run, so that
row has no ratio gate (one failed a rerun on v1.2.2's noise alone, the
candidate unchanged). The p99 `PING` is shown, not gated: candidate 4-7 ms,
Redis 27-101, v1.2.2 0.4-9.3 s. Every engine delivered every job exactly
once (`lost` 0) and left no client blocked once the workers had gone
(`blocked_after` 0; the issue's 469 left on 1.2.2 were not reproduced here,
with workers that close cleanly).

## Recorded run, suite 16

Recorded 2026-11-16 on an Azure Standard_D4s_v5 (Xeon Platinum 8370C),
`--only 16 --record`; the candidate is commit `8160700c` (#839),
`cargo build --release --features lua,tls`. Runs: `pr-839-d4s_v5` (recorded)
and `pr-839-d4s_v5-rerun` (the noise check: every gate passed, host speed
1.03x). A run takes 75 s.

One connection, `redis-py`, one reply at a time: each figure is a mean over
150 (1,000,000 members), 1,000 (10,000) or 3,000 (100) calls, the median of 3
rounds, and includes the round trip, about 50 us here. `bad_replies` (a reply
of the wrong length, or with a member twice for a positive count) is 0 on
every engine. Recorded run (rerun in brackets):

1,000,000 members / fields (microseconds a call, rerun in brackets):

| command | v1.2.2 | candidate | Redis 8.10.2 |
|---|---:|---:|---:|
| `ZRANDMEMBER z` | 5,608 (5,537) | 1,121 (1,065) | 46 (47) |
| `ZRANDMEMBER z 1` | 6,560 (6,210) | 995 (1,056) | 49 (50) |
| `ZRANDMEMBER z 10` | 6,443 (6,375) | 1,852 (1,871) | 84 (64) |
| `ZRANDMEMBER z -10` | 5,470 (5,426) | 1,803 (1,877) | 79 (79) |
| `ZRANDMEMBER z 10 WITHSCORES` | 6,544 (6,272) | 1,820 (1,860) | 90 (72) |
| `HRANDFIELD h` | 66 (50) | 49 (67) | 50 (48) |
| `HRANDFIELD h 1` | 1,096 (1,055) | 51 (71) | 66 (50) |
| `HRANDFIELD h 10` | 1,049 (1,135) | 63 (60) | 80 (63) |
| `HRANDFIELD h -10` | 700 (695) | 60 (59) | 79 (80) |
| `HRANDFIELD h 10 WITHVALUES` | 1,111 (1,211) | 70 (69) | 88 (72) |

10,000 members / fields (microseconds a call, rerun in brackets):

| command | v1.2.2 | candidate | Redis 8.10.2 |
|---|---:|---:|---:|
| `ZRANDMEMBER z` | 95 (84) | 60 (68) | 50 (47) |
| `ZRANDMEMBER z 1` | 78 (98) | 75 (59) | 58 (66) |
| `ZRANDMEMBER z 10` | 113 (107) | 72 (69) | 78 (79) |
| `ZRANDMEMBER z -10` | 108 (99) | 74 (69) | 59 (59) |
| `ZRANDMEMBER z 10 WITHSCORES` | 110 (98) | 79 (99) | 85 (69) |
| `HRANDFIELD h` | 66 (48) | 48 (66) | 58 (47) |
| `HRANDFIELD h 1` | 83 (57) | 70 (71) | 65 (50) |
| `HRANDFIELD h 10` | 94 (90) | 63 (80) | 60 (77) |
| `HRANDFIELD h -10` | 63 (87) | 79 (79) | 75 (75) |
| `HRANDFIELD h 10 WITHVALUES` | 75 (75) | 76 (89) | 77 (84) |

100 members / fields (microseconds a call, rerun in brackets):

| command | v1.2.2 | candidate | Redis 8.10.2 |
|---|---:|---:|---:|
| `ZRANDMEMBER z` | 50 (65) | 48 (50) | 47 (53) |
| `ZRANDMEMBER z 1` | 51 (54) | 51 (52) | 51 (56) |
| `ZRANDMEMBER z 10` | 59 (71) | 59 (59) | 59 (60) |
| `ZRANDMEMBER z -10` | 65 (60) | 59 (60) | 59 (75) |
| `ZRANDMEMBER z 10 WITHSCORES` | 87 (68) | 68 (68) | 68 (71) |
| `HRANDFIELD h` | 48 (54) | 49 (48) | 47 (48) |
| `HRANDFIELD h 1` | 61 (51) | 69 (51) | 50 (56) |
| `HRANDFIELD h 10` | 60 (64) | 77 (59) | 59 (67) |
| `HRANDFIELD h -10` | 65 (59) | 59 (80) | 59 (75) |
| `HRANDFIELD h 10 WITHVALUES` | 78 (74) | 68 (67) | 71 (71) |

What it shows:

- **The hash is O(count)**, as in Redis: at 1,000,000 fields `HRANDFIELD h 10`
  takes 63 us against 1,049 us in v1.2.2 (Redis 80), whatever the size. At 100 and
  10,000 there was nothing to gain and nothing is lost (the figures are the
  round trip).
- **The sorted set is not.** It has no index by position (a hash map of
  members beside an ordered tree), so a sample is found by walking the member
  table up to the last position picked, without copying it: about half of it
  for one member (about a millisecond at 1,000,000, v1.2.2: 5.6 ms), nearly
  all of it for ten (1.8 ms, v1.2.2: 6.4 ms). Redis, which indexes by rank,
  takes 50-90 us. At 10,000 members the walk is within the round trip. A
  member table that can be asked for its Nth member, as the sets' is
  (`member_set.rs`) or an order-statistic tree, would make it O(count), and is
  the storage change this needs.

Gates: `rel` 50 % or 20 us (whichever is larger) on every row; at 1,000,000
also `ratio` (keep 60 % of the gain over v1.2.2, every row but `HRANDFIELD h`,
which never copied) and, for the hash rows, at most 2x Redis. The sorted set's
rows are not compared with Redis (see above). The figures are of the client's
round trip as much as of the server: compare within a session, as the gates do.

## Recorded run, suite 17

Recorded 2026-11-17 on an Azure Standard_D4s_v5 (Xeon Platinum 8370C),
`--only 17 --record`; the candidate is commit `5b4a04a4` (#297 step 1, built
on #309), `cargo build --release`. Runs: `pr-packed-sets-5b4a04a4-d4s_v5`
(recorded) and `pr-packed-sets-5b4a04a4-d4s_v5-rerun` (the noise check:
every gate passed; the figures agree to 0.001 B). A run takes 71 s.

Bytes of `used_memory` a member, 1,000,000 members in sets of each size
(`OBJECT ENCODING` of the candidate's sets in brackets; Redis's are the same):

| members a set | v1.2.2 strings | candidate strings | Redis 8.10.2 strings | v1.2.2 integers | candidate integers | Redis 8.10.2 integers |
|---:|---:|---:|---:|---:|---:|---:|
| 10 | 75.6 | 34.2 (listpack) | 24.8 | 67.6 | 17.2 (intset) | 8.8 |
| 100 | 55.4 | 20.3 (listpack) | 18.5 | 47.4 | 3.7 (intset) | 2.8 |
| 1,000 | 67.0 | 67.0 (hashtable) | 30.2 | 59.0 | 59.0 (hashtable) | 22.0 |
| 100,000 | 54.3 | 54.3 (hashtable) | 36.8 | 46.3 | 46.3 (hashtable) | 28.8 |

The 1,000 and 100,000 rows are guards: sets past the block's and the array's
limits are tables, as in v1.2.2, and must not grow. Instructions per command
are not measured here (the suite has no callgrind harness); #297's PR has
them from `scripts/perf`-style runs.

### Re-recorded for #764 step 2 (large sets on `CollectionTable`)

Recorded 2026-11-20 on an Azure Standard_D4s_v5 (Xeon Platinum 8370C),
rustc 1.100.0, `cargo build --release`: the candidate is commit `99467f18`
(run `s17-branch-99467f18-d4s_v5`), against master `0caf6055` measured the
same way in the same session (`s17-master-0caf6055-d4s_v5`, not recorded).
Only the changed and new rows were taken into `baseline.json`: every
`bytes_per_member_*` row, and every row of the new sizes; the `encoding_*`
and `load_*_s` rows of 10 to 100,000 members are as recorded before. The
suite now also has one set each of 1,000,000, 3,000,000, 3,211,264 and
3,211,265 members (the last two either side of the table's doubling from
2^19 to 2^20 groups), and reads `used_memory` once the server has stopped
giving memory back (a growth finished in the background frees its old
array at its end).

| members a set | v1.2.2 strings | master strings | candidate strings | Redis 8.10.2 strings | v1.2.2 integers | master integers | candidate integers | Redis 8.10.2 integers |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 10 | 75.6 | 34.2 | 31.8 | 24.8 | 67.6 | 17.2 | 14.8 | 8.8 |
| 100 | 55.4 | 20.3 | 20.1 | 18.5 | 47.4 | 3.75 | 3.51 | 2.8 |
| 1,000 | 67.0 | 67.0 | 34.0 | 30.0 | 59.0 | 59.0 | 18.0 | 21.9 |
| 100,000 | 54.3 | 54.3 | 29.8 | 36.8 | 46.3 | 46.3 | 13.8 | 28.8 |
| 1,000,000 | 67.7 | 67.7 | 33.5 | 30.1 | 59.7 | 59.7 | 17.5 | 22.1 |
| 3,000,000 | 55.8 | 55.8 | 29.7 | 37.9 | 47.8 | 47.8 | 13.7 | 35.2 |
| 3,211,264 (fullest) | 54.2 | 54.2 | 29.4 | 36.8 | 46.2 | 46.2 | 13.4 | 34.3 |
| 3,211,265 (just grown) | 54.2 | 54.2 | 37.2 | 36.8 | 46.2 | 46.2 | 21.2 | 34.3 |

The block and the array (10 and 100 members) are the same structures as
before; each set key is 24 bytes smaller because a set's header (`MemberSet`)
went from 64 to 40 bytes with the table boxed (2.4 B a member at 10, 0.24 at
100). `OBJECT ENCODING` is unchanged at every size.

## Recorded run, suite 18

Recorded 2026-11-18 on an Azure Standard_D8s_v5 (Xeon Platinum 8370C),
the values of `pr870-d1a6712c-d8s_v5-rerun2` (`compare.py --record`, with
`--allow-vm-change`); the candidate is master `d1a6712c` (this PR adds only
the suite), `cargo build --release` with rustc 1.100.0 (the compiler of the
v1.2.2 release binary: a build by 1.99.1 would look 5-13 % slower);
memtier_benchmark 2.6.1; Redis 8.10.2 from the VM image. Four runs, all with
verdict `ok`: `pr870-d1a6712c-d8s_v5` (the first: its 500-connection master
rate, 231,000, is the low outlier below, so the baseline takes the second),
`-rerun2` (recorded), `-rerun3`, and `-verify` (a fresh run against the
recorded values and the final gates). A run takes about 10 minutes. Nothing is
pinned: the server (8 threads) and memtier share the 8 vCPUs.

Three runs (the range over them):

| | v1.2.2 | master | Redis 8.10.2 | master / Redis | master / v1.2.2 |
|---|---:|---:|---:|---:|---:|
| ops/s, 200 connections | 253,000-261,000 | 254,000-261,000 | 126,000-131,000 | 1.98-2.02x | 1.00-1.03x |
| ops/s, 500 connections | 245,000-264,000 | 231,000-261,000 | 124,000 | 1.86-2.11x | 0.945-0.988x |
| timeline read p50, 200, ms | 0.54-0.57 | 0.70-0.71 | 1.46-1.48 | 0.48x | 1.25-1.30x |
| timeline read p50, 500, ms | 1.36-1.48 | 1.79-2.00 | 3.85-3.94 | 0.46-0.51x | 1.31-1.35x |
| mix p99, 200 / 500, ms | 3.9-4.0 / 5.7-6.1 | 1.4-1.6 / 3.4-4.0 | 2.9-3.0 / 7.5-7.7 | | |
| `used_memory`, MiB (bytes per member) | 1,727 (113.2) | 1,727 (113.2) | 1,214 (79.5) | 1.42x | 1.00x |

What is true and not flattering: master is not ahead of v1.2.2 in the mix's
rate (the same within noise, 500 connections up to 5.5 % below it in the low
run), its timeline read p50 is 25-35 % worse than v1.2.2's (still half of
Redis's), and a member costs 42 % more memory than in Redis, as in v1.2.2.
What it does better is p99: a third to two thirds of v1.2.2's, and below
Redis's. So the gates are "at least 1.75x Redis" (6 % under the lowest
ratio measured), "at most 10 % under v1.2.2" (`vs_v1_2_2` 1.1: the
runs went up to 5.5 % under it), the read p50 at most 0.55x Redis's and 15 %
over the recorded one (master's read p50 against v1.2.2 was recorded, not
gated, at first: see "The read p50 against v1.2.2" below), 10 % against the recorded rate and 5 % on the memory. This suite is
noisier than 20: a 10 % loss in the rate is caught by the `v1.2.2` gate only
at its edge.

Which side is the limit. Master used 346 % of CPU on average (v1.2.2 378 %)
and memtier's four threads were at 100 % of a CPU each (400 %) in 29 of 87
samples, the rest of the time Redis's runs, warm-ups and the load: server and
client together fill the 8 vCPUs, so the mix's rate is bounded by the client
and by the machine, not by the server alone. That the two builds are equal
here says the client is the limit; the p50 and p99 are the rows that see the
server.

Verified 2026-11-19 on a fresh Standard_D8s_v5 (the same CPU) against the master
`7fd67dbb` (#921 merged), `rustc 1.100.0`, `run-all.sh --min-cpus-only`
(`results/pr870-7fd67dbb-d8s_v5-verify`): verdict `ok`, host speed 0.97x; 200 / 500
connections 248,500 / 246,800 ops/s against Redis's 115,100 / 96,700. The
recorded rows carry `recorded.rustc` 1.100.0, the compiler of the recorded run's
`env.json`.

### The read p50 against v1.2.2

Bisected 2026-11-19 on a D8s_v5 (fat LTO, rustc 1.100.0, each first-parent
merge built in its own target dir, five alternating runs of this mix at 200
connections, the md5 of every binary checked). The v1.2.2 tag built on the
VM and the release binary measure the same (p50 0.48-0.50 ms, p99 3.84-3.87).

| build | read p50, ms | mix p99, ms | ops/s | mean, ms | `ZREVRANGEBYSCORE`, us a call |
|---|---:|---:|---:|---:|---:|
| v1.2.2 | 0.50 [0.49-0.51] | 3.86 | 280,000 | 0.71 | 19.4 |
| `59583540` (before #712) | 0.50 [0.48-0.50] | 3.86 | 280,000 | 0.71 | 19.0 |
| `e585c821` (#712) | 0.62 [0.61-0.63] | 1.18 | 296,000 | 0.67 | 6.0 |
| `e3a8d2c5` (before #903) | 0.63 [0.61-0.64] | 1.22 | 294,000 | 0.68 | |
| `e8a0fdda` (#903) | 0.65 [0.64-0.66] | 1.43 | 282,000 | 0.71 | |
| master `05b3ffec` | 0.65 [0.64-0.66] | 1.43-1.46 | 282,000 | 0.70 | 4.9 |
| master, `--threads 6` | 0.62 [0.61-0.62] | 1.17 | 292,000 | 0.68 | |
| master + 14 us of busy work in each by-score read | 0.50 [0.46-0.53] | 3.82 | 275,000 | 0.72 | 22.8 |
| master without #712's integer scores | 0.44 [0.41-0.53] | 3.97 | 286,000 | 0.70 | 23.1 |

Flat out, memtier is the limit and the mean latency is fixed by connections
/ ops/s, so a lower p99 at the same rate means a higher median. #712 replies
a whole-number score as an integer (Redis's format, #472; a feed's scores
are status ids, whole numbers of 15 digits) instead of through `{:e}` and a
string rebuilt from it: the 20-member `WITHSCORES` page became 3x cheaper,
the workers sleep between requests (voluntary context switches 123k to 257k
a run) instead of running behind, and the 4 ms waits of connections queued
behind a busy worker are gone. Making the read as dear again on master, by
busy work or by taking the integer path out, gives back v1.2.2's p50, and
its p99 with it. #903 (one worker per CPU: 8 here, where v1.2.2 started 6)
adds 0.02-0.03 ms with memtier on the same 8 vCPUs; `--threads 6` gives it
back. Neither is reverted: one is Redis's reply format and a 3x cheaper
read, the other #903's choice for a server with CPUs of its own. #877 and
#938 do not move this row.

With the server not saturated the two are equal: at 200k requests a second
(`--rate-limiting=1000` per connection) the read p50 is 0.46-0.53 ms on
master against 0.48-0.51 on v1.2.2 (p99 1.12 / 1.11 ms), and 0.29 ms both
at 100k. Pinned (server on CPUs 0-3 with `--threads 4`, memtier on 4-7) it
is 0.663 against 0.655; with the server held to 2 workers (the server the
limit) master is ahead: 0.83 ms against 0.98, at 230k ops/s against 192k.

So the suite gates the flat-out read p50 at most 1.5x v1.2.2's in the same
session (it is 1.28-1.35x), and adds the paced run, whose read p50 is gated
at most 1.15x v1.2.2's: that row sees a read that got dearer or replies held
longer, which the flat-out one cannot tell from a fairer schedule.

The paced rows (`ops_paced`, `read_p50_ms_paced`, `read_p99_ms_paced`) are
recorded from `results/p50-c153b8d0-d8s_v5` (master `c153b8d0`, rustc 1.100.0,
a D8s_v5 with a Xeon Platinum 8573C; `run-all.sh --only 18`, verdict `ok`, its
summary judged with these gates): read p50 0.527 ms against v1.2.2's 0.495
(1.06x), p99 1.10 against 1.13; flat out 0.647 / 0.511 ms (1.27x) and 1.66 /
1.29 ms (1.29x) at 200 / 500 connections. Redis serves 128k a second flat out,
so its paced row is a flat-out one. The other rows keep their recorded values.

This suite declares `min_cpus=8`: the normal run on the D4s_v5 of the other
suites does not run it (`needs_more_cpus` in `env.json`), and `--only 18` on it
makes the run `INVALID`. Run it on a D8s_v5 with `run-all.sh --candidate <bin>
--candidate-full <bin> --min-cpus-only --label <label>-d8s_v5` (see "How a
release uses it").

## Recorded run, suite 19

Recorded 2026-11-17 on an Azure Standard_D4s_v5 (Xeon Platinum 8370C),
`--only 19 --record`; the candidate is commit `c7e0b47e` (small hashes in one
block), `cargo build --release`. Runs: `pr-packed-hashes-d4s_v5` (recorded)
and `pr-packed-hashes-d4s_v5-rerun` (the noise check: every gate passed; the
figures agree to 0.2 B). A run takes 84 s.

Bytes of `used_memory` a field, 1,000,000 fields of 14 bytes with 32-byte
values in hashes of each size (`OBJECT ENCODING` of the candidate's hashes
in brackets; Redis's are the same):

| fields a hash | v1.2.2 plain | candidate plain | Redis 8.10.2 plain | v1.2.2 one TTL | candidate one TTL | Redis 8.10.2 one TTL |
|---:|---:|---:|---:|---:|---:|---:|
| 10 | 162.4 | 71.4 (listpack) | 56.8 | 192.2 | 101.2 (listpackex) | 72.1 |
| 100 | 129.2 | 55.8 (listpack) | 51.8 | 131.5 | 58.1 (listpackex) | 62.3 |
| 1,000 | 166.6 | 166.6 (hashtable) | 70.4 | 166.9 | 166.9 (hashtable) | 70.4 |
| 100,000 | 128.8 | 128.8 (hashtable) | 76.8 | 128.9 | 128.9 (hashtable) | 76.8 |

The 1,000 and 100,000 rows are guards: hashes past the block's limits are
tables, as in v1.2.2, and must not grow. Instructions per command are not
measured here; the PR has them from callgrind runs of the same builds.

## Recorded run, suite 20

Recorded 2026-11-18 on an Azure Standard_D8s_v5 (Xeon Platinum 8370C),
`--only 20 --record` with `ALLOW_VM_CHANGE=1`; the candidate is master
`d1a6712c` (this PR adds only the suite), `cargo build --release` with rustc
1.100.0 (the compiler of the v1.2.2 release binary: a build by 1.99.1 would
look 5-13 % slower); memtier_benchmark 2.6.1; Redis 8.10.2 from the VM image.
Runs: `pr887-d1a6712c-d8s_v5` (recorded) and `-rerun2`, `-rerun3` (the noise
check: every gate passed). A run takes 447 s. The server has CPUs 0-3 and memtier 4-7 (the
suite's own split).

Three runs (the range over them; the recorded run is inside it):

| connections | v1.2.2 ops/s | master ops/s | Redis 8.10.2 ops/s | master / Redis | master / v1.2.2 |
|---:|---:|---:|---:|---:|---:|
| 200 | 568,000-571,000 | 565,000-574,000 | 289,000-291,000 | 1.94-1.99x | 0.989-1.008x |
| 500 | 546,000-550,000 | 544,000-549,000 | 283,000-286,000 | 1.90-1.92x | 0.989-1.005x |

p99 (shown, not gated): 1.03-1.05 ms against Redis's 2.7 ms at 200
connections, 2.7-2.9 ms against 6.8 ms at 500. `keys_without_ttl` was 0 on all
three engines.

Master is not ahead of v1.2.2 here: the two run within 2 % of each other, and
both are 1.9-2.0x Redis. So the gates are "at least 1.8x Redis" (5 % under
the lowest ratio measured, so a loss of 10 % fails), "at most 8 % under v1.2.2"
(`vs_v1_2_2` 1.08, the within-session gate that would catch a loss), and 10 %
against the recorded rate. The 1.5x and 1.7x placeholders came from an M3
laptop.

Which side is the limit. On a `Standard_D4s_v5` (server on 2 CPUs, memtier
on 2) master, v1.2.2 and Redis are all near 280-310k ops/s: master 0.86-0.94x
Redis, v1.2.2 the same. There memtier used about 83 % of its two CPUs and
KiviDB 87-90 % of its two, so neither side had room and the ratio said
nothing about the server; Redis, one thread at 95-100 % of a CPU, was the only
one limited by its server. That is why the suite is recorded on 8 vCPUs.
On the D8s_v5 (server on 4 CPUs) KiviDB uses 337-344 of 400 % and memtier's four
threads are at 100 % of a CPU each in most samples while they drive it (400 %
in 40 of 59), so
KiviDB's rate here is a floor under what it can do, and the ratio to Redis
a lower bound: the gates are sound against losses, but a server that gets
10 % faster does not show. A larger client (more memtier threads, more CPUs)
would measure the server's own limit. KiviDB is 2x Redis here because it
uses four threads to Redis's one: per CPU it handles about 140,000 ops/s, Redis
290,000.

KiviDB's `MONITOR` feed is not lossless under load (the suite's check: 3,040 of
56,867 pairs looked as if on two keys with four connections, 0 of 20,000 with
one): the check runs on one connection and tolerates 5 %.

Verified 2026-11-19 on a fresh Standard_D8s_v5 (the same CPU) against the master
`7fd67dbb` (#921 merged), `rustc 1.100.0`, `run-all.sh --min-cpus-only`
(`results/pr887-7fd67dbb-d8s_v5-verify`): verdict `ok`, host speed 0.94x; 200 / 500
connections 544,000 / 509,000 ops/s against Redis's 268,000 / 234,000 (2.03x,
2.17x) and v1.2.2's 549,000 / 499,000. The recorded rows carry `recorded.rustc`
1.100.0, the compiler of the recorded run's `env.json`.

This suite declares `min_cpus=8`: the normal run on the D4s_v5 of the other
suites does not run it (`needs_more_cpus` in `env.json`; the Redis gate would
fail by design there), and `--only 20` on it makes the run `INVALID`. Run it on a
D8s_v5 with `run-all.sh --candidate <bin> --candidate-full <bin> --min-cpus-only
--label <label>-d8s_v5` (see "How a release uses it").

## Recorded run, suite 23

Recorded 2026-11-18 on an Azure Standard_D4s_v5 (Xeon Platinum 8370C),
`--only 23 --record`; the candidate is commit `37c98d80` (#851, merged with
master `aee34f90`), `cargo build --release`. Runs: `pr851-37c98d80-d4s_v5`
(recorded) and `pr851-37c98d80-d4s_v5-rerun` (the noise check: every gate
passed). A run takes 140 s.

| config | metric | v1.2.2 | candidate | Redis 8.10.2 |
|---|---|---:|---:|---:|
| pattern | delivered a second | 1,306,995 | 1,467,643 | 1,366,055 |
| pattern | p99 publish to receipt, ms | 0.75 | 0.77 | 0.92 |
| channel | delivered a second | 1,508,943 | 1,468,950 | 1,429,524 |
| channel | p99 publish to receipt, ms | 0.86 | 0.68 | 0.86 |

KiviDB runs with `--threads 2` here (see the suite's docstring): with the
default of one worker a CPU, its 4 workers share the 4 vCPUs with the
clients, and master delivered 1.15M a second with a 4.3 ms p99 in the
pattern row against Redis's 1.35M and 0.9 ms. The channel row is a guard:
the 4 Python readers are near their limit there, so it catches a loss, not
a gain. #851's PR has the pinned measurements (server on 2 vCPUs, clients
on the other 2, a Rust client), where the difference is larger.

## Recorded run, suite 26

The configurations on Cohere's text embeddings (`cohere768_100k`; the LAION file
the suite used before is no longer served) were recorded on 2026-12-23 on a
`Standard_D4s_v5` (Xeon Platinum 8370C) made as the workflow makes it (plain
Ubuntu 24.04, 100 GB disk), with the published v1.3.0 as the candidate (its
release tarballs, built by rustc 1.100.1), `--only 26 --record`, `GARNET_SERVER`
set, `SUITE_TIMEOUT=3600` (`results/v1.3.0-cohere768-record-d4s_v5`, 600 s).
The same run rerun against the recorded values passed on every gate
(`results/v1.3.0-cohere768-judge-d4s_v5/summary.md`, 592 s, host speed 0.95x). `glove100_100k`
keeps its values recorded on 2026-11-21 (`pr-991-26-d4s_v5`, commit `8aa73ff9`,
rustc 1.100.0); the rerun above measured it too and passed.

| config | metric | v1.2.2 | v1.3.0 | Redis 8.10.2 |
|---|---|---:|---:|---:|
| cohere768_100k | `VADD` a second | 113,377 | 4,805 | 1,377 |
| cohere768_100k | `used_memory` a vector, bytes | 3,168 | 1,252 | 1,525 |
| cohere768_100k | EF, recall@10 | 10, 1.000 | 160, 0.951 | 320, 0.954 |
| cohere768_100k | `VSIM` a second at 1 / 16 / 100 connections | 26 / 69 / 74 | 1,535 / 4,465 / 4,424 | 649 / 1,692 / 1,707 |
| cohere768_100k | `VSIM` p99 ms at 1 / 16 / 100 | 41.8 / 334 / 3,108 | 0.83 / 5.3 / 36.0 | 2.04 / 18.8 / 114 |
| glove100_100k (the rerun) | `VADD` a second | 190,860 | 7,273 | 2,280 |
| glove100_100k (the rerun) | `used_memory` a vector, bytes | 496 | 547 | 869 |
| glove100_100k (the rerun) | EF, recall@10 | 10, 1.000 | 320, 0.960 | 640, 0.971 |
| glove100_100k (the rerun) | `VSIM` a second at 1 / 16 / 100 connections | 82 / 196 / 195 | 1,619 / 4,240 / 4,213 | 563 / 1,302 / 1,329 |

`VADD` is 0.29x of Redis's time per vector on both sets (the gate allows 0.5x)
and `used_memory` a vector 0.82x (cohere768) and 0.63x (glove100) of Redis's
(limit 1.0x); recall is at least 0.95 everywhere. Since #710 a set of 4,096
vectors or more is searched through its HNSW graph, so `VSIM` is 2.4x (1
connection) to 2.6x (16, 100) Redis's rate on cohere768 at the same recall; v1.2.2
scans every vector. The vectors of cohere768 are not normalized (norms about
14); every server computes cosine.

Garnet v2.2.13 (`raw["garnet"]` in `raw.tar.gz`, not a row), measured the same
way on cohere768: `VADD` 3,144 a second; EF 160 (recall 0.952); `VSIM`
855 / 2,665 / 2,686 a second, p99 1.5 / 22.6 / 61 ms at 1 / 16 / 100
connections; RSS a vector 13,951 bytes (it has no `used_memory`); on glove100
4,092 `VADD` a second, EF 1,280, `VSIM` 211 / 625 / 619, RSS 10,517 bytes a
vector. It needs the .NET 10 runtime (`DOTNET_ROOT`; the tarball is
framework-dependent).

### Suite 44 on Cohere's embeddings

`cohere768_100k` and `cohere768_100k_noquant` replace the LAION configurations
(same dataset as suite 26). Recorded 2026-12-23 on a `Standard_D8s_v5`
(`--only 44 --record`, `FULL=1`, v1.3.0's release tarballs as the candidate,
`results/v1.3.0-cohere768-44-record-d8s_v5`, 2,042 s; only these two
configurations' values were taken into `baseline.json`), and rerun once against
them: every gate passed (`results/v1.3.0-cohere768-44-judge-d8s_v5`, 2,021 s,
host speed 1.00x). At the defaults, `Q8`: `VADD` 11,269 a second (Redis 1,592,
v1.2.2 148,365), 1,253 bytes a vector (Redis 1,525), recall@10 0.947 (Redis
0.939), `VSIM` 2,259 / 9,692 / 10,842 a second at 1 / 8 / 50 connections (Redis
1,299 / 5,601 / 6,205). `NOQUANT`: 4,328 `VADD` a second (Redis 838), 3,564
bytes a vector (Redis 3,829), recall@10 0.983 (Redis 0.973), `VSIM` 1,073 /
4,449 / 5,026 (Redis 969 / 3,981 / 4,346).

## Recorded run, suite 29

Run 2026-11-19 on an Azure Standard_D8s_v5 (Xeon Platinum 8370C) held to
4 vCPUs (`taskset -c 0-3 run-all.sh --only 29`, so the suite sees what a
`Standard_D4s_v5` gives it), default builds, rustc 1.100.0. Not recorded
into `baseline.json`: every gate is against v1.2.2 in the same session, and
the rows that are gated depend on the machine (see "client-limited" below).
Runs: `s29-master-1-4cpu` (master `16da886f`, before the fix: `REGRESSED`,
the five `uring1` rows), `s29-fin2-2-4cpu` and `s29-fin2-3-4cpu` (the fix:
`ok` twice). A run takes about 17 minutes.

| config | metric | v1.2.2 | master | fix (2 runs) |
|---|---|---:|---:|---:|
| uring1 | `GET` a second | 140,575 | 123,222 (1.14x worse) | 141,460 / 142,411 |
| uring1 | `SET` a second | 138,398 | 125,494 (1.10x) | 140,410 / 140,455 |
| uring1 | `INCR` a second | 142,126 | 129,305 (1.10x) | 142,186 / 141,634 |
| uring1 | `PTTL` a second | 146,795 | 128,952 (1.14x) | 144,641 / 140,803 |
| uring1 | `PUBLISH` a second | 146,000 | 131,320 (1.11x) | 142,371 / 145,229 |
| tokio1 | `GET` a second | 109,109 | 107,966 | 107,964 / 107,981 |
| uring2 | `GET` a second, client-limited | 164,597 | 165,644 | 164,035 / 164,161 |

On 4 vCPUs the two-worker rows (`uring2`, `tokio2`) are client-limited:
redis-benchmark's two CPUs run at 2.0 and the server's two at about 1.93,
and master measured the same as v1.2.2 there, so they are shown, not
gated. On 8 vCPUs (six client CPUs) they are gated, and there master ran
9-10 % behind v1.2.2 as well (the PR's Go client: `GET` 216k against 238k).
v1.2.2's own samples of a row on one worker spread by up to 7 % (the client
shares the server's core), so a median 1.05x worse is the smallest loss the
gate catches reliably; master's was 1.10-1.14x.

## Recorded run, suite 30

Recorded 2026-11-19 on an Azure Standard_D4s_v5 (4 vCPU, Xeon Platinum **8573C**:
this VM came with a newer CPU than the 8370C of most other baselines, and
`recorded.cpu` says so), `--only 30 --record`, the candidate master `7fd67dbb`
(#921 merged; it holds #928), the default `lua,tls` build by rustc 1.100.0 (the
compiler of the v1.2.2 release binaries), Redis 8.10.2 from the VM image.
One KiviDB worker. Runs: `pr934-7fd67dbb-d4s_v5` (recorded), `-rerun2`, `-rerun3`
(the noise check; every gate passed; a run takes 549 s).

CPU per call, microseconds (the three runs; the recorded value is the first):

| workload | v1.2.2 | master | Redis 8.10.2 | master / v1.2.2 | gate |
|---|---:|---:|---:|---:|---:|
| Tyk's sliding log | 14.9-15.1 | 12.5-12.6 | 12.0-12.5 | 0.82-0.84x | 0.93x |
| compare-and-delete lock | 9.3-9.7 | 8.8-9.1 | 8.0-8.2 | 0.93-0.95x | 1.03x |
| `return 1` | 8.2-8.4 | 8.0 | 6.7-7.2 | 0.96-0.98x | 1.03x |
| Tyk, keys under a hash tag | 14.9-15.4 | 12.8-13.5 | 12.1-12.5 | 0.86-0.87x | 0.93x |
| lock, hash tag | 9.6-9.7 | 9.0-9.4 | 7.7-8.2 | 0.94-0.97x | 1.03x |
| `return 1`, hash tag | 8.5-8.6 | 8.3-8.7 | 7.0-7.3 | 0.97-1.01x | 1.03x |

The calls a second move by 0.7-5.4 % between the runs (10 % against the recorded
value is the gate). The gates against v1.2.2 hold in all three runs; the
nearest is the `return 1` row under a hash tag: 1.012x in the first run, 0.980x
and 0.966x in the others, so a 1.03x gate is 1.8 % above the worst of three
while the three differ by 4.6 %.

## Recorded run, suite 33

Recorded 2026-11-19 on an Azure Standard_D4s_v5 (Xeon Platinum 8370C),
`--only 33 --record`; the candidate is commit `6f4dc275` (#761: `GROUPBY` as
the documents are read, and index terms, tags and keys held in place),
`cargo build --release` by rustc 1.100.0, both engines on `--threads 4`. Runs:
`pr-761-6f4dc275-d4s_v5` (recorded) and `pr-761-6f4dc275-d4s_v5-rerun` (the
noise check: every gate passed, host speed 1.00x). A run takes 146 s.

| metric | v1.2.2 | candidate (recorded / rerun) | Redis 8.10.3 | gate |
|---|---:|---:|---:|---|
| `count_ms` | 3,179 | 913 / 913 | 1,907 | rel 10%; keep 60% of gain |
| `avg_ms` | 3,581 | 1,033 / 1,027 | 2,428 | rel 10%; keep 60% of gain |
| `filtered_ms` | 1,185 | 358 / 355 | 759 | rel 10%; keep 60% of gain |
| `used_memory_mib` | 2,607 | 1,224 / 1,224 | 1,454 | rel 5%; keep 60% of gain |
| `rss_loaded_mib` | 3,238 | 1,488 / 1,478 | 1,509 | rel 5%; keep 60% of gain |
| `rss_peak_mib` | 4,785 | 1,543 / 1,531 | 2,158 | rel 10%; keep 60% of gain |
| `*_groups` | 10 | 1,000 | 1,000 | exact |

The Redis column is not part of the suite: it is the median of 3 runs of the
same workload on the same VM against the `redis:8` image (8.10.3, `--save ""
--appendonly no`, in Docker on CPUs 0-2, the client on CPU 3), and master
`f8cc49ee` before this change took 3,453 / 3,885 / 1,308 ms, 1,755 MiB of
`used_memory`, 2,171 MiB of RSS once loaded and a peak of 3,722 MiB in the same
runs. v1.2.2's group total is the page's 10 rows (#795 fixed it). The peak is
the server's whole RSS high-water mark, load included: v1.2.2 and master made
a row (a map of every field, as strings) of each of the 2,000,000 documents
before grouping them, some 1.5 GB above the loaded RSS.

FT.INFO's memory parts, MiB (v1.2.2 / candidate): TEXT terms 125.8 / 157.8,
TEXT postings 335.9 / 0.25, TEXT forward entries 54.9 / 54.9, key ids 188.9 /
122.4, TAG 282.5 / 198.6, NUMERIC 94.0 / 94.0. Most of the 2,000,001 terms
and 2,000,000 tags are in one document each: the documents of such a term or
tag are held in place now, not in lists (of capacity 4 for a term's fields)
of their own.

## Recorded run, suite 34

Recorded 2026-11-19 on an Azure Standard_D8s_v5 (Xeon Platinum 8370C),
`--only 34 --record`; the candidate is master `249f76eb` (this PR adds only the
suite), `cargo build --release --features lua,tls` by rustc 1.100.0 (the
compiler of the v1.2.2 release binaries, which are the `full` build here too);
memtier_benchmark 2.6.1; Redis 8.10.2 from the VM image. Runs:
`pr-951-d8s_v5-r1` (recorded) and `pr-951-d8s_v5-r2` (the noise check: every
gate passed, host speed 0.99x). A run takes 3,510 s. The server has CPUs 0-3
(KiviDB `--threads 4`, Redis one thread) and memtier 4-7, the suite's own split.

Kong sends its script as `EVAL` with the script text (lua-resty-redis
`red:eval`), not by its SHA-1, so the suite measures both: `eval` is what Kong
does, `evalsha` what a client that caches the script would do. The script is
Kong 3.9.4's `usage()`, as it is. `eval` is 9 % slower than `evalsha` for the candidate with the key
untagged (3 % tagged, 5 % for v1.2.2) and 9 % for Redis.

Operations a second, recorded run / rerun, and the candidate's ratio to Redis in
the same session. `default` is `lua-parallel-scripts yes`, which is also what
`yes` set by hand gives; `serial` is `lua-parallel-scripts no`. `plain` is
Kong's key as it is, `tag` has the identifier under a hash tag.

| config | call | key | conns | v1.2.2 | candidate | Redis 8.10.2 | candidate / Redis | candidate / v1.2.2 |
|---|---|---|---:|---:|---:|---:|---:|---:|
| default | eval | plain | 200 | 145,966 / 144,167 | 195,384 / 192,917 | 110,299 / 110,455 | 1.77x / 1.75x | 1.34x / 1.34x |
| default | eval | plain | 500 | 144,961 / 142,708 | 197,557 / 195,546 | 111,209 / 108,801 | 1.78x / 1.80x | 1.36x / 1.37x |
| default | eval | tag | 200 | 236,123 / 260,205 | 295,022 / 291,084 | 110,837 / 109,932 | 2.66x / 2.65x | 1.25x / 1.12x |
| default | eval | tag | 500 | 245,229 / 252,859 | 293,956 / 294,773 | 109,869 / 107,935 | 2.68x / 2.73x | 1.20x / 1.17x |
| default | evalsha | plain | 200 | 154,272 / 151,656 | 214,454 / 213,963 | 121,170 / 120,070 | 1.77x / 1.78x | 1.39x / 1.41x |
| default | evalsha | plain | 500 | 151,512 / 150,185 | 215,431 / 214,924 | 122,009 / 119,321 | 1.77x / 1.80x | 1.42x / 1.43x |
| default | evalsha | tag | 200 | 266,521 / 267,731 | 304,623 / 301,953 | 120,857 / 120,728 | 2.52x / 2.50x | 1.14x / 1.13x |
| default | evalsha | tag | 500 | 270,589 / 269,061 | 307,333 / 300,376 | 122,303 / 118,419 | 2.51x / 2.54x | 1.14x / 1.12x |
| serial | eval | plain | 200 | 147,491 / 146,087 | 199,520 / 200,858 | 112,644 / 109,557 | 1.77x / 1.83x | 1.35x / 1.37x |
| serial | eval | plain | 500 | 146,716 / 143,164 | 201,847 / 203,569 | 113,382 / 108,361 | 1.78x / 1.88x | 1.38x / 1.42x |
| serial | eval | tag | 200 | 146,608 / 144,801 | 195,594 / 199,348 | 112,494 / 110,001 | 1.74x / 1.81x | 1.33x / 1.38x |
| serial | eval | tag | 500 | 146,283 / 143,633 | 201,204 / 202,797 | 111,122 / 108,938 | 1.81x / 1.86x | 1.38x / 1.41x |
| serial | evalsha | plain | 200 | 156,399 / 155,812 | 222,578 / 220,570 | 122,079 / 120,015 | 1.82x / 1.84x | 1.42x / 1.42x |
| serial | evalsha | plain | 500 | 156,056 / 152,188 | 224,883 / 225,832 | 124,882 / 118,002 | 1.80x / 1.91x | 1.44x / 1.48x |
| serial | evalsha | tag | 200 | 155,754 / 153,276 | 216,294 / 216,415 | 123,404 / 119,917 | 1.75x / 1.80x | 1.39x / 1.41x |
| serial | evalsha | tag | 500 | 156,716 / 153,223 | 221,394 / 223,335 | 124,635 / 118,533 | 1.78x / 1.88x | 1.41x / 1.46x |

Every row is over the floors the suite gates on (1.2x Redis at 200 connections,
1.3x at 500): the lowest ratio measured is 1.74x. Those floors are about 30 %
under what was measured; they are the ones proposed in #849, and were not
changed to fit.

Against Redis, v1.2.2 runs Kong's key as it is (`plain`) at 1.24-1.33x at 200
and 500 connections, `eval` and `evalsha`, in both configurations; the master
candidate at 1.75-1.91x. With the key tagged, `default` runs the script
beside other work under the tag's lock: 2.2-2.4x Redis for v1.2.2 and 2.5-2.7x
for the candidate. With `lua-parallel-scripts no` a tagged key is as slow as
an untagged one (1.74-1.91x for the candidate), as the setting says. So the
1.4x at 200 connections and 1.5x at 500 published for v1.2.2 on Kong's script
is not reproduced by v1.2.2 here with the key untagged (1.24-1.33x on this
split of 4 server CPUs and 4 client CPUs), and the candidate clears it
(1.75-1.91x) in every configuration. p99 (shown, not gated) with the key untagged is
1.4-1.7 ms for KiviDB at 200 connections and 3.1-4.0 ms at 500, against
Redis's 3.2-3.5 ms and 7.8-8.8 ms.

`keys_without_ttl` was 0 on all three engines in every pass. The `MONITOR`
check passed everywhere: 2,000 calls (4 connections x 500) per engine,
configuration, call and key form, 1,978 distinct keys in them, every call with
one key of the asked-for form in the KEYS position and `60` as its only ARGV,
and 2,000 `incr` calls inside the scripts, each on a key a call named; for
`eval`, the script text equal to Kong's. For example (the first with the key as
Kong builds it, the second tagged):

```
"EVALSHA" "6d1bd3dc..." "1" "ratelimit:6f9c5f5c-...:0d3c6e1a-...:c87421:1763571600000:minute" "60"
"EVALSHA" "6d1bd3dc..." "1" "ratelimit:6f9c5f5c-...:0d3c6e1a-...:{c773}:1763571600000:minute" "60"
```

KiviDB v1.2.2 writes a newline in `MONITOR`'s script text as `\x0a`, Redis and
the candidate as `\n`: the check reads both. A call to an unknown SHA-1 makes
memtier log error replies and the suite fails, which was checked by hand.

This suite declares `min_cpus=8`: run it on a Standard_D8s_v5 with
`run-all.sh --candidate <bin> --candidate-full <bin> --min-cpus-only --label
<label>-d8s_v5`, or `--only 34` on a machine with 8 CPUs.

## Recorded run, suite 35

Recorded 2026-11-19 on an Azure Standard_D4s_v5 (Xeon Platinum 8370C),
`--only 35 --record`; the candidate is #891 at `3747bb7b` (master `b701f59f`
merged in), `cargo build --release` by rustc 1.100.0. Runs:
`pr-891-d4s_v5` (recorded) and `pr-891-d4s_v5-rerun1`, `-rerun2` (the same
binaries again: `ok` twice). A run takes about 2 minutes.

| metric | v1.2.2 | candidate (recorded / rerun 1 / rerun 2) | gate |
|---|---:|---:|---|
| `SET` 1 KiB, pipeline 16, a second | 287,617 | 587,037 / 581,730 / 589,116 (2.0x) | rel 10%; keep 60% of gain |
| `SET` 4 KiB, pipeline 32, a second | 96,304 | 235,149 / 237,883 / 239,279 (2.4-2.5x) | rel 10%; keep 60% of gain |
| 19 MB pipeline through a 64 KiB receive buffer | stalls (0; given up after 20 s) | 1 (written in 0.13 s) | `>= 1` |

v1.2.2's rates moved by 3 % across the three runs (287,617 to 296,520 for
1 KiB), the candidate's by 1-2 %.

## Recorded run, suite 36

Recorded 2026-11-19 on an Azure Standard_D8s_v5 (Xeon Platinum 8370C),
`--only 36 --record`; the candidate is `2cb7377cf` (PR #962),
`cargo build --release --features lua,tls` by rustc 1.100.0; memtier_benchmark
2.6.1; Redis 8.10.2 from the VM image. Runs: `pr962-d8s_v5-r1` (recorded)
and `pr962-d8s_v5-r2` (the noise check: every gate passed, host speed 1.00x).
A run before them, not kept, measured the ratios the floors are set from
(`FLOORS` in the suite). A run takes 1,600 s. The server has CPUs 0-3
(KiviDB `--threads 4`, Redis one thread) and memtier 4-7.

Operations a second at 200 / 500 connections, recorded run, and the
candidate's ratio to Redis in the same session (the noise run within 2 % of
each candidate value):

| workload | v1.2.2 | candidate | Redis 8.10.2 | candidate / Redis | floor |
|---|---:|---:|---:|---:|---:|
| `rpm_key` (`BATCH_RATE_LIMITER`, one tag) | 181,858 / 184,200 | 224,614 / 225,923 | 84,888 / 81,477 | 2.65x / 2.77x | 1.8x |
| `rpm_key_team` (`BATCH_RATE_LIMITER`, two tags) | 60,975 / 59,788 | 167,294 / 166,639 | 67,136 / 64,231 | 2.49x / 2.59x | 1.7x |
| `tpm_key_team` (`CHECK_AND_INCREMENT_BY_N`) | 40,079 / 40,865 | 119,169 / 121,206 | 47,175 / 45,604 | 2.53x / 2.66x | 1.7x |
| `parallel_key_team` (`PARALLEL_ACQUIRE`) | 32,251 / 33,121 | 117,500 / 119,404 | 51,643 / 50,442 | 2.28x / 2.37x | 1.6x |
| `request_mix` (13 commands a request) | 75,363 / 73,614 | 232,043 / 234,294 | 93,134 / 88,008 | 2.49x / 2.66x | 1.7x |

p99 (shown, not gated), ms at 200 / 500 connections, candidate against
Redis: `rpm_key_team` 1.36 / 3.73 against 5.79 / 14.97, the mix 1.41 / 3.63
against 4.22 / 11.26; v1.2.2 runs a key + team call alone and its p99 for
the mix is 8.03 / 20.35.

With one tag, v1.2.2 already ran the script beside others (2.1-2.3x Redis);
with two (`*_key_team` and the mix), where it ran alone, it is 0.6-0.9x
Redis and the candidate 2.3-2.7x. Of the candidate's 4 to 10 million
scripts a row, all but at most 63 ran beside others (`script_counts` in
`raw.tar.gz`; the gate is 90 %), the transcript
matched on all three engines, `keys_without_ttl` was 0 everywhere, and the
MONITOR check found one `<n>` across each call's `api_key` and `team` keys.

This suite declares `min_cpus=8`: run it on a Standard_D8s_v5 with
`run-all.sh --candidate <bin> --candidate-full <bin> --min-cpus-only --label
<label>-d8s_v5`, or `--only 36` on a machine with 8 CPUs.

## Recorded run, suite 37

Recorded 2026-11-20 on an Azure Standard_D4s_v5 (Xeon Platinum 8573C),
`--only 37 --record`; the candidate is the #862 change (`abba1a73` on its
branch, on master `73bb6fba`), the default build, rustc 1.100.0. Runs:
`pr-862-d4s_v5` (recorded), `pr-862-d4s_v5-rerun` (the noise check, with
the gates as they are now: every gate passed) and
`master-73bb6fba-d4s_v5-37` (master itself as the candidate, the
candidate engine only: the walk this replaces). A run takes about 2
minutes.

The server's own time a call (`INFO commandstats`), microseconds; rerun in
brackets:

1,000,000 members:

| command | v1.2.2 | master | candidate | Redis 8.10.2 |
|---|---:|---:|---:|---:|
| `ZRANDMEMBER z` | 4,641 | 1,047 | 1.02 (0.47) | 1.13 (1.15) |
| `ZRANDMEMBER z 1` | 5,147 | 1,124 | 1.11 (0.93) | 1.21 (1.18) |
| `ZRANDMEMBER z 10` | 5,316 | 1,975 | 3.18 (2.35) | 8.24 (8.49) |
| `ZRANDMEMBER z 10 WITHSCORES` | 5,554 | 1,981 | 3.94 (2.91) | 8.57 (8.65) |
| `ZRANDMEMBER z 1000` | 5,731 | 2,454 | 159 (163) | 711 (683) |
| `ZRANDMEMBER z 1000 WITHSCORES` | 6,857 | 2,680 | 216 (224) | 740 (768) |
| `ZRANDMEMBER z -10` | 4,490 | 1,994 | 3.15 (4.05) | 7.29 (7.51) |
| `ZRANDMEMBER z -1000` | 5,101 | 2,444 | 243 (253) | 485 (531) |
| `ZRANDMEMBER z -1000 WITHSCORES` | 5,723 | 2,662 | 328 (353) | 652 (652) |

100,000 members:

| command | v1.2.2 | master | candidate | Redis 8.10.2 |
|---|---:|---:|---:|---:|
| `ZRANDMEMBER z` | 231 | 70.3 | 0.06 (0.31) | 2.02 (2.11) |
| `ZRANDMEMBER z 10` | 264 | 143 | 1.29 (3.38) | 6.58 (6.88) |
| `ZRANDMEMBER z 1000` | 399 | 345 | 86.9 (90.0) | 474 (513) |
| `ZRANDMEMBER z -1000` | 377 | 333 | 128 (146) | 341 (377) |

At 1,000 members (a table of a thousand: the walk was short) every row is
within a few microseconds on all four; a count of 1000 there is the whole
set. The client's wall time a call (`<case>_us`) is the server's plus about
50 us of round trip and redis-py's parsing, about 0.7 ms for a thousand
members: at 1,000,000 members `ZRANDMEMBER z 10` takes 66 us (57) against
master's 2,040 and Redis's 61 (60). `bad_replies` is 0 on every engine.
## Recorded run, suites 39 and 40

Recorded 2026-11-20 on an Azure Standard_D8s_v5 (Xeon Platinum 8370C),
`--only 39,40 --min-cpus-only --record` (`results/gates849-7c03b24e-d8s_v5`);
the candidate is master `7c03b24e` (this PR adds only the suites),
`cargo build --release` with rustc 1.100.0 (the compiler of the v1.2.2 release
binary); Redis 8.10.2 from the VM image; `redis-benchmark` 8.10.2. The server
has CPUs 0-3 and the clients 4-7 (the suites' own split). Recording both took about 11 minutes.

**39-bgsave-strings**, `BGSAVE` while two clients overwrite random keys:

| | v1.2.2 | master | Redis 8.10.2 | master / Redis |
|---|---:|---:|---:|---:|
| `small64` memory before (MiB) | 1,075 | 1,076 | 1,259 | 0.85x |
| `small64` peak during the save (MiB) | 1,166 | 1,165 | 2,329 | **0.50x** |
| `small64` fits in 1.5 GiB | yes | yes | no | |
| `small64` save time (s) / writes through | 6.4 / 1.48M | 6.65 / 1.48M | 11.5 / 2.27M | |
| `mixed` memory before (MiB) | 1,060 | 1,062 | 1,144 | 0.93x |
| `mixed` peak during the save (MiB) | 2,174 | 2,176 | 1,833 | **1.19x** |
| `mixed` fits in 1.5 GiB | no | no | no | |

`small64`, 10,000,000 keys of 64-byte values: KiviDB's peak is half Redis's
(0.50x, gate 0.6x), 1.17 GiB against 2.33 GiB, so a 1.5 GiB limit holds
KiviDB and not Redis. A write here changes a 64-byte value: KiviDB keeps the
old value only until the snapshot has passed it, Redis copies the 4 KB page.

`mixed`, about 1 GiB of 100 B to 8 KB values: KiviDB's peak is 1.19x Redis's
with unpaced writers (three runs) and 1.06x with the same writers paced at
16,000 `SET`s a second; neither server fits in 1.5 GiB. A value of about 4 KB
that the snapshot holds on to costs as much as the page Redis copies for it,
and with every key overwritten before the snapshot reaches it (about a
million writes over 259,000 keys) the old and the new value are both there:
2.05x the memory before, where Redis's copies reached 1.6x. The gate for this
row is 1.3x Redis's peak (a little over the measured spread), so the row
watches that it does not get worse.

**40-wp-object-cache**, 1,000,000 keys, `redis-benchmark -c 100 --threads 4`:

| | v1.2.2 | master | Redis 8.10.2 | master / Redis |
|---|---:|---:|---:|---:|
| `d2048` GET (requests/s) | 296,165 | 296,165 | 137,883 | 2.15x (floor 1.3x) |
| `d2048` SET | 285,551 | 285,551 | 133,262 | 2.14x |
| `d2048` GET p50 / p99 (ms) | 0.191 / 0.279 | 0.183 / 0.279 | 0.687 / 1.39 | 0.27x / 0.20x |
| `d2048` RSS (MiB) | 2,053 | 2,055 | 2,531 | **0.81x** (gate 1.0x) |
| `d512` GET | 307,550 | 296,209 | 148,115 | 2.00x |
| `d512` SET | 285,551 | 285,551 | 142,776 | 2.00x |
| `d512` GET p50 / p99 (ms) | 0.183 / 0.271 | 0.183 / 0.271 | 0.631 / 1.29 | 0.29x / 0.21x |
| `d512` RSS (MiB) | 554 | 555 | 688 | 0.81x |

Both servers' ratios are above the published 1.4-1.75x because the published
load (a single-threaded `redis-benchmark`) is limited by the client on this
machine: with one client thread, Redis and master both answered about 131,000
requests a second (2 KB, 100 connections, an experiment on the recording VM,
not kept as a result), so the ratio was 1.0 and said nothing about the
servers. With `--threads 4` KiviDB's 296,000 and 286,000 are still the client's
limit (v1.2.2 gives the very same values), so the ratio is a lower bound, and
the floor (1.3x, the issue's) sits well below it: it fails a loss of half of
the gain, the rate row (10 % under the recorded value) a smaller one.

## Recorded run, suite 41 (build rows)

Re-recorded 2026-11-20 for #760 on an Azure Standard_D8s_v5 (Xeon Platinum
8370C), `--only 41 --record` with `REGRESS_REDISEARCH_SO` set
(`results/pr-760-adaptive-d8s_v5`). The candidate is commit `f9acb0fb`
(`search-index-threads auto` linking on all seven helpers while the load is
all the server does), `cargo build --release` with rustc 1.100.0. Redis is
8.10.2 from the VM image with the query engine module of the `redis:8.10.2`
image. Two more runs without `--record` (`-verify1`, `-verify2`) and master
`41005579` in the same session (`results/master-41005579-d8s_v5`):

| documents a second | master | recorded | verify1 | verify2 |
|---|---:|---:|---:|---:|
| `d384` candidate / Redis | 6,565 / 8,152 (1.24x) | 7,479 / 7,699 (1.03x) | 7,499 / 7,837 (1.05x) | 7,471 / 7,570 (1.01x) |
| `d64` candidate / Redis | 9,638 / 16,096 (1.67x) | 12,216 / 16,416 (1.34x) | 11,569 / 15,546 (1.34x) | 12,284 / 15,489 (1.26x) |

The build gates against Redis are now 1.25x (`d384`) and 1.6x (`d64`); they
were 1.6x and 2.0x. The worst of these runs, 1.05x and 1.34x, with room for
a run's noise and for the other CPU a D8s_v5 can be (a Xeon 8573C).

Only the two `build_docs_per_s` rows were recorded. The other 36 keep the
values of `results/pr-760-d8s_v5`, for two reasons:
- **Peak RSS.** `d64/peak_rss_mib` fails in every run here, master's included:
  335-340 MiB against the recorded 315 and v1.2.2's 316 in the same sessions.
  Master `c474e378f` (before #976) peaks at 314-315 MiB on the same load and
  `6e7b05a74` (#976) at 333. That is a master change, not this one, and
  re-recording would hide it.
- **The query rows.** One client's q/s moves by up to ±10 % from run to run on
  this VM, master's included. Recall@10 moved by at most 0.017 between the
  candidate's three runs, either way. In one of them (`-verify2`), and in
  master's run, a recall case fell below its 2 % gate: `d384` wide filter at
  the default `EF_RUNTIME` and at 50 (the same search), 0.488 against 0.494;
  master's `d384` no filter at the default and at 50, 0.36 against 0.364.

## Recorded run, suite 41 (build and recall rows)

Re-recorded 2026-11-21 for #760 on an Azure Standard_D8s_v5 (Xeon Platinum
8370C), `--only 41 --record` with `REGRESS_REDISEARCH_SO` set
(`results/pr-760-insert-d8s_v5`). The candidate is commit `befcd92e` (built as `14b697d5`, the same code
before the branch was rebased onto master; each
HNSW insert costing about Redis's CPU), `cargo build --release` with rustc
1.100.0; Redis 8.10.2 from the VM image with the query engine module of the
`redis:8.10.2` image. Two more runs without `--record` (`-verify1`,
`-verify2`) and master `ff49a8f7` in the same session
(`results/master-ff49a8f7-41-d8s_v5`):

| documents a second | master | recorded | verify1 | verify2 |
|---|---:|---:|---:|---:|
| `d384` candidate / Redis | 7,522 / 7,598 (1.01x Redis's time) | 8,199 / 7,032 (0.86x) | 8,020 / 7,163 (0.89x) | 8,986 / 7,253 (0.81x) |
| `d64` candidate / Redis | 11,919 / 15,787 (1.32x) | 15,276 / 14,962 (0.98x) | 15,530 / 15,883 (1.02x) | 15,647 / 15,409 (0.98x) |

The build gates against Redis are now 1.05x (`d384`) and 1.15x (`d64`); they
were 1.25x and 1.6x.

Recall is measured over 1,200 queries (seed 761: the 300 the rates use, then
900 more). With 300, a recall row moved by up to 4 % between runs of one
build (`d384` wide filter 0.488-0.508 in four runs), more than its 2 % gate:
the graph is built by several threads and differs from run to run. With
1,200, the same row was 0.491-0.493 in the candidate's three runs (0.493 on
master), and no row of the candidate's moved by more than 0.005. The recall
rows were re-recorded, as their values changed with the queries.

After the review fixes (huge pages collapsed on a thread of their own,
chunks mapped with huge pages off), four more runs of `53331f9d`
(`results/pr-760-fix-d8s_v5-run1` to `-run4`): `d384` 0.89x, 0.93x, 0.91x
and 0.85x Redis's time, `d64` 1.01x, 0.99x, 1.00x and 0.96x, recall within the
recorded spread; no row was recorded again. Master in the same session as
`-run4` (`results/master-50b8bdbe-41-d8s_v5-r2`) had the same
`narrow_default_qps` (d64 1,028 against 1,058) and a d64 build at 1.24x
Redis's time.

Only those 18 rows (2 builds, 16 recalls) were recorded. The others keep the
values of `results/pr-760-d8s_v5`: the rates move by up to ±10 % from run to
run on this VM, master's included (one rate row was below its gate in each
verify run), and `d64/peak_rss_mib` fails on master too since #976 (335-338
MiB against the recorded 315; this change moves it by at most 2 MiB).

## Recorded run, suite 42

Recorded 2026-11-21 on an Azure Standard_D8s_v5 (Xeon Platinum 8370C),
`--only 42 --record`; the candidate is `8458c10f` (PR #986 merged with
master), `cargo build --release --features lua,tls` by rustc 1.100.0;
memtier_benchmark 2.6.1; Redis 8.10.2 from the VM image. Runs: `pr986-d8s_v5`
(recorded) and `pr986-d8s_v5-r2` (the noise check: every gate passed, host speed 1.01x, every rate within
2 % of the recorded one). A run takes
2,472 s. The server has CPUs 0-3 (KiviDB `--threads 4`, Redis one thread) and
memtier 4-7.

Operations a second at 200 / 500 connections, recorded run:

| workload | v1.2.2 | candidate | Redis 8.10.2 | floor (x Redis) |
|---|---:|---:|---:|---:|
| `nextcloud` | 245,821 / 251,151 | 323,553 / 313,767 | 159,944 / 154,613 | 1.4x |
| `nextcloud_noscript` | 298,827 / 291,798 | 305,409 / 291,432 | 161,604 / 161,930 | 1.4x |
| `cad` | 178,498 / 181,501 | 247,935 / 258,536 | 132,509 / 135,118 | 1.4x |
| `appwrite` | 101,921 / 100,741 | 135,076 / 134,280 | 97,165 / 100,455 | 1.0x |
| `cad_tag` | 282,562 / 283,334 | 316,963 / 318,944 | 129,865 / 130,855 | 1.8x |
| `appwrite_tag` | 204,720 / 209,505 | 245,644 / 247,389 | 96,278 / 96,450 | 1.8x |
| `superset` | 106,061 / 92,990 | 111,666 / 96,888 | 54,803 / 53,659 | 1.2x |

p99, ms at 200 / 500 connections:

| workload | v1.2.2 | candidate | Redis 8.10.2 |
|---|---:|---:|---:|
| `nextcloud` (gated) | 5.70 / 12.03 | 0.887 / 2.46 | 2.43 / 6.01 |
| `nextcloud_noscript` | 0.983 / 2.58 | 0.967 / 2.58 | 2.42 / 5.92 |
| `superset` (gated) | 5.92 / 9.98 | 2.67 / 8.51 | 6.91 / 15.10 |

`nextcloud_p99_over_noscript`: 0.92 / 0.96 for the candidate (gate 2.0),
5.79 / 4.67 for v1.2.2. Master before #880 (`6bcf8afa`), run interleaved
with the PR on the same machine type (docs/PERFORMANCE.md), had a p99 of 4.38
/ 8.45 ms for the mix, 4.6x / 3.3x its no-script mix: it fails the gate, as
v1.2.2 does here. Valkey 8.1 with `--io-threads 4`, measured in the same
harness outside the suite in another session, gives 0.72 / 2.06 ms for the
mix and 0.73 / 1.97 ms with no script.

Every run had no error reply. MONITOR showed one key of the workload's form
in each call's KEYS, with its ARGV, and more than 90 % distinct keys.
Compare-and-delete deleted the key in about a third of the mix's calls.
Alone it deleted about 2.5 %: once a key is deleted, later calls on it miss.

This suite declares `min_cpus=8`: run it on a Standard_D8s_v5 with
`run-all.sh --candidate <bin> --candidate-full <bin> --min-cpus-only --label
<label>-d8s_v5`, or `--only 42` on a machine with 8 CPUs.

Three more runs, 2026-12-06, on one `Standard_D8s_v5` (Xeon Platinum 8370C,
calibration 94-103 ms), master `ba5f883c`, rustc 1.100.0 for every binary,
`run-all.sh --only 42` with all three engines and the `lua,tls` builds
(`results/suite42-8370c-r1` to `-r3`); every gate passed, host speed 0.99x
(the median of the suite's 14 rate rows, from v1.2.2). `superset`, operations
a second at 200 / 500 connections (v1.2.2 / candidate / Redis 8.10.2, and the
limit of its `rel` gate):

| run | v1.2.2 | candidate | Redis | limit |
|---|---:|---:|---:|---:|
| r1 | 102,291 / 88,635 | 103,868 / 88,682 | 54,332 / 50,331 | 99,637 / 86,451 |
| r2 | 102,208 / 88,954 | 104,570 / 89,107 | 54,187 / 49,112 | 99,100 / 85,985 |
| r3 | 102,086 / 89,281 | 103,495 / 88,765 | 54,306 / 50,203 | 99,707 / 86,512 |

On this VM v1.2.2's `superset` rows read 0.96 / 0.96 of the recorded ones
(106,061 / 92,990) and the candidate's 0.93 / 0.92 of its own (111,666 /
96,888), while the median over the 14 rate rows was 0.99: the `superset` rows
(50 KB values) moved more than the rest. The limit uses the median unless a
row's own v1.2.2 value is below 1/1.3 of it (see "Host speed"), so a `superset`
rate 4-8 % under the recorded one on a VM like this one is 4 % from its limit.

## Recorded run, suite 43

Recorded 2026-11-21 on an Azure Standard_D8s_v5 (Xeon Platinum 8370C),
`--only 43 --record` (`results/pr990-41910e65-d8s_v5`); the candidate is
`41910e65` (#240), `cargo build --release` with rustc 1.100.0; Redis 8.10.2
from the VM image. The server has CPUs 0-3 and the clients 4-7. The run took
39 minutes.

| MiB | v1.2.2 | candidate | Redis 8.10.2 |
|---|---:|---:|---:|
| 1 KB, 10 %: loaded / peak / 60 s after | 1,043 / 1,194 / 1,194 | 1,045 / 1,206 / **1,079** | 1,302 / 1,303 / 1,299 |
| 1 KB, 20 % | 1,043 / 1,340 / 1,147 | 1,045 / **1,193** / **1,099** | 1,302 / 1,304 / 1,300 |
| 100 B, 10 % | 155.1 / 179.2 / 179.2 | 156.5 / 182.9 / **160.8** | 178.8 / 178.8 / 174.0 |
| 100 B, 20 % | 155.6 / 183.7 / 179.4 | 157.5 / 184.5 / **165.1** | 176.8 / 178.5 / 174.5 |
| 100 B-16 KB, 10 % / 20 %, 60 s after | 1,005 / 1,052 | 1,009 / 993 | 1,056 / 1,056 |
| snapshot: after `BGSAVE` / after the rewrite / 30 s after the writes / highest | 2,287 / 2,367 / 2,367 / 2,861 | 2,289 / 2,210 / **2,208** / **2,564** | 2,584 / 2,586 / 2,584 / 2,644 |

- After the churn the candidate holds 1.03x to 1.05x what it held loaded,
  against 1.10x to 1.16x. `peak_vs_off`, its peak over the same churn's peak
  with active defrag off on the same server: 1.012 to 1.021 (v1.2.2's pass,
  started by the ratio trigger in the 1 KB 20 % churn: 1.14).
- 100 B to 16 KB: three quarters of the values are above 4 KiB, in the
  system allocator; the rows move within glibc's spread.
- Snapshot: after `BGSAVE` the free room inside the slabs (in full slabs, 9.7 %
  of them) is just under the slab-waste trigger; the writers (40,000 `SET`s a
  second over every key) make new room about as fast as a pass at 10 % of a
  core takes it back, and the pass after the writes stop brings it to 2,208.
- `pass-latency`, medians of three trials (each trial's value in
  `summary.json`): `GET`/`SET` p99 during the pass 0.487/0.487 ms (the
  seconds before it 0.479/0.479), p99.9 0.627/0.671 (v1.2.2 0.559/0.847);
  the pass took 18.9 s (v1.2.2 7.4 s: it moves the values of full slabs too).
- Gates: `settled_x_load` at most 1.07x (1 KB) and 1.08x (100 B) and +5 %;
  `peak_vs_off` at most 1.03; `settled_rss_mib` and `final_rss_mib` +5 %;
  `peak_x_load` +10 %; the pass's p99 at most 1.5x the seconds before it plus
  0.2 ms (`*_p99_excess_ms`), and its p99 and p99.9 within 25 % or 0.2 ms.

## Recorded run, suite 49

Run 2026-11-24 on an Azure `Standard_D8s_v5` (Xeon Platinum 8370C),
`run-all.sh --only 49 --record` (`results/pr-1015-49-d8s_v5`) and once more
without `--record` (`results/pr-1015-49-d8s_v5-r2`), the candidate built
with rustc 1.100.0 (master `43157786` with the change of #1015). The server
on vCPUs 0-3, the suite's client processes on 4-7; operations a second,
median of 3 rounds (p50 / p99 in microseconds, first run):

| connections | v1.2.2 | candidate | Redis 8.10.2 `--io-threads 4` |
|---:|---:|---:|---:|
| 1 | 20,366 / 19,564 (45 / 62) | 20,221 / 20,206 (46 / 62) | 13,561 / 13,700 (68 / 96) |
| 4 | 57,769 / 55,696 (64 / 84) | 57,595 / 57,513 (64 / 83) | 45,620 / 45,726 (82 / 107) |
| 16 | 107,354 / 105,874 (144 / 170) | 110,606 / 109,359 (140 / 166) | 108,689 / 110,693 (142 / 176) |
| 48 | 117,298 / 116,848 (405 / 439) | 120,845 / 120,789 (393 / 433) | 122,569 / 123,535 (384 / 454) |
| 500 | 121,406 / 120,469 (4,115 / 4,558) | 124,811 / 121,719 (3,995 / 4,483) | 125,313 / 129,045 (3,988 / 4,499) |

The client used 4.0 of its 4 CPUs at 16 connections and more, with every
engine: it is the limit, as Node's is in the issue, and the rows measure what
the server costs it. The second run failed the 500-connection row's first gate,
1.03x Redis (1.06x: Redis's own samples there
were 122,031 / 129,688 / 129,045), so that gate is 1.08x; the 48-connection
gates passed in both runs. The Node client of the issue measures the same
order on this VM (docs/PERFORMANCE.md, "Request-response from many
connections"). A run takes about 7 minutes.

### The Tokio loop (`tokio4`, `tokio8`)

Run 2026-11-29 on a `Standard_D8s_v5` (Xeon Platinum 8370C), rustc 1.100.0,
master `6b8f59cd`, Redis 8.10.2 with `--io-threads 4`; three runs of
`run-all.sh --only 49 --engines candidate,redis`
(`results/master-6b8f59cd-49-tokio-d8s_v5-r1`, `-r2`, `-r3`), `baseline.json`
recorded from the first. `uring4` is in each run as a control and reads as
recorded above. The server on vCPUs 0-3, the client on 4-7. Operations a
second, median of 3 rounds, the three runs side by side (p50 / p99 of the
candidate in microseconds, first run):

| config | connections | candidate | Redis 8.10.2 `--io-threads 4` |
|---|---:|---:|---:|
| tokio4 | 1 | 22,412 / 22,266 / 22,160 (41 / 52) | 14,589 / 14,330 / 14,544 |
| tokio4 | 4 | 61,406 / 60,792 / 61,002 (58 / 88) | 46,609 / 47,111 / 48,108 |
| tokio4 | 16 | 117,094 / 116,890 / 117,182 (131 / 160) | 112,639 / 112,964 / 112,475 |
| tokio4 | 48 | 129,316 / 129,280 / 129,499 (366 / 403) | 126,198 / 126,139 / 126,212 |
| tokio4 | 500 | 139,375 / 137,812 / 139,062 (3,596 / 4,062) | 137,034 / 137,188 / 137,382 |
| tokio8 | 1 | 22,245 / 22,130 / 22,118 (41 / 57) | 14,275 / 14,670 / 14,634 |
| tokio8 | 4 | 61,039 / 61,326 / 60,946 (59 / 89) | 47,292 / 46,732 / 47,416 |
| tokio8 | 16 | 116,854 / 116,904 / 116,736 (131 / 161) | 113,035 / 112,256 / 112,939 |
| tokio8 | 48 | 129,704 / 129,900 / 129,489 (365 / 401) | 125,342 / 125,661 / 125,844 |
| tokio8 | 500 | 139,694 / 139,436 / 139,559 (3,564 / 3,988) | 136,406 / 137,500 / 135,790 |

Gates, at 48 connections: at most 1.03x worse than Redis in the same session
and within 10 % of recorded; at 500, at most 1.08x worse than Redis. There is
no v1.2.2 bound, and the run left v1.2.2 out, so the rows are compared with
the recorded values as they are, not scaled to the host. All three runs pass
every gate. The candidate's time against Redis's (Redis's operations a second
over the candidate's, below 1 = the candidate is ahead): `tokio4` 0.97-0.98x at 48
connections and 0.98-1.00x at 500, `tokio8` 0.97-0.97x at 48 and 0.97-0.99x at 500.

## Recorded run, suite 50

Run 2026-11-24 on an Azure `Standard_D8s_v5` (Xeon Platinum 8573C),
`run-all.sh --only 50 --record` (`results/pr-1018-50-d8s_v5`) and once more
without `--record` (`results/pr-1018-50-d8s_v5-r2`), the candidate built
with rustc 1.100.0 (master `d97bda1e` with the change of #1018). The server
on vCPUs 0-3, the suite's client processes on 4-7 (first run / second run):

| row | v1.2.2 | candidate | Redis 8.10.2 `--io-threads 4` |
|---|---:|---:|---:|
| `KEYS` alone, ms | 202.0 / 200.7 | 17.6 / 17.2 | 183.9 / 180.0 |
| GETs a second, no `KEYS` | 162,406 / 161,688 | 179,084 / 178,068 | 186,320 / 185,668 |
| GETs a second, `KEYS` every 250 ms | 166,958 / 166,897 | 182,457 / 181,720 | 48,552 / 49,059 |
| GET p99.9 with `KEYS`, ms | 310.9 / 315.4 | 3.6 / 3.7 | 190.6 / 189.5 |
| slowest GET with `KEYS`, ms | 1,000 / 1,000 | 6.1 / 6.0 | 192.2 / 191.0 |

v1.2.2 runs a `KEYS` on the io_uring worker that read it, so the
connections of that worker wait for the whole scan, and for the next one
when scans come back to back (its slowest GET is the suite's 1 s ceiling);
the others are not held up. Redis runs it alone, and every GET waits for it.
The candidate runs it on a thread of its own (#762), reads the entries'
lines ahead of the walk, and lets a waiting write into a shard between two
parts of 4,096 buckets. Master before the change (`d97bda1e`), run as the
candidate on the same VM, failed the `keys_ms` gates at 44.1 ms (0.22x
v1.2.2, 0.25x Redis) and passed the others (GET p99.9 with scans 4.0 ms,
slowest GET 6.1 ms). A run takes about 2 minutes.

Which CPU each recording is from: every value of this suite in `baseline.json`
was recorded on the Xeon Platinum 8573C of the run above
(`recorded.cpu`); there is no recording from another CPU.

Judged on the Xeon Platinum 8370C (the CPU Azure gives a `Standard_D8s_v5`
most of the time; calibration 93 ms against 89 ms on the 8573C), master
`ba5f883c`, rustc 1.100.0 for every binary, `run-all.sh --only 50`
(`results/anchor-50-8370c-r1` and `-r2`). The GET rates here are lower than
on the 8573C for every engine: v1.2.2 146-147k a second with `KEYS` every
250 ms against 167k recorded, the candidate 149.6-149.9k against 182.5k. The
rows that are not rates (`KEYS` alone 19.5-19.8 ms, GET p99.9 with `KEYS`
4.5-4.7 ms, slowest GET 6.8-7.3 ms) pass the same limits as on the 8573C.
Before the change below, the same build read 147,753 against a limit of
158,703: the limit was the recorded rate scaled by 0.97, the median over the
suite's eight v1.2.2 rows, and most of those rows are tails and times that
move little between the two CPUs, while v1.2.2's own `get_ops_scan` was
0.88x of its recorded one. Now `get_ops_scan` is judged by v1.2.2's own
`get_ops_scan` of the session (`"anchor": true`, as for other rows whose rate
moves on its own): 0.87-0.88x here, a limit of 143,534 and 144,892, and the
candidate passes at 149,895 and 149,643. Nothing was re-recorded, and the
gate's 10 % is unchanged.

| row (8370C) | v1.2.2 r1 / r2 | candidate r1 / r2 | Redis 8.10.2 r1 / r2 |
|---|---:|---:|---:|
| `KEYS` alone, ms | 196.4 / 194.5 | 19.84 / 19.48 | 170.2 / 170.7 |
| GETs a second, no `KEYS` | 143,329 / 142,437 | 148,176 / 149,077 | 153,385 / 152,280 |
| GETs a second, `KEYS` every 250 ms | 145,935 / 147,316 | 149,895 / 149,643 | 47,466 / 46,368 |
| GET p99.9 with `KEYS`, ms | 322.5 / 320.8 | 4.67 / 4.50 | 176.1 / 184.2 |
| slowest GET with `KEYS`, ms | 1,000 / 1,000 | 6.84 / 7.30 | 178.4 / 188.2 |

## Recorded run, suite 51

Run 2026-11-24 on an Azure `Standard_D8s_v5` (Xeon Platinum 8370C),
`run-all.sh --only 51` (`results/pr-1020-51-d8s_v5`), the candidate the
default build of the branch of #1020 by rustc 1.100.0, Redis 8.10.2 with the
query engine module of the `redis:8.10.2` image; its values spliced into
`baseline.json`. The server on vCPUs 0-3, the suite's client processes on
4-7; lookups a second, median of 3 rounds:

| layout | connections | v1.2.2 | candidate | Redis 8.10.2 |
|---|---:|---:|---:|---:|
| big (~10,090 matches) | 8 | 423.6 | 834.2 | 476.6 |
| big (~10,090 matches) | 64 | 421.2 | 844.1 | 494.9 |
| small (100 matches) | 8 | 19,845 | 24,517 | 10,398 |
| small (100 matches) | 64 | 23,345 | 29,616 | 13,908 |
| none | 8 | 48.0 | 83.2 | 48.0 |

`used_memory` a document (its hash and the index): 12,992 / 12,892 / 14,780
bytes. Every engine returned the exact top 5 of the 20 checked queries. The
big rows are 2.0x v1.2.2's and 1.7x Redis's: their gates (1.25x and 1.15x)
keep most of that. Measured with the `lua,tls` builds, Redis 8.12 and the
issue's compiled client: docs/PERFORMANCE.md, "Filtered KNN on a FLAT
index". A run takes about 12 minutes.

## Recorded run, suite 58

Run 2026-12-01 on an Azure `Standard_D4s_v5` (Xeon Platinum 8370C, Ubuntu 24.04,
`transparent_hugepage/enabled` = `madvise`), `run-all.sh --candidate <default build>
--candidate-full <lua,tls build> --only 58 --record` (`results/rss-58-d4s_v5-idle`), the
candidate the branch of the workers' hand-back at 73bd867e built by rustc 1.100.0, Redis 8.10.2
built from source; its values spliced into `baseline.json`, the `*-conns` `rss_mb` gates set to
1.1x Redis's like the other data rows. `used_memory` / VmRSS in MiB, and VmRSS over
`used_memory`:

| configuration | v1.2.2 | candidate | Redis 8.10.2 | RSS / used (v1.2.2 / candidate / Redis) |
|---|---:|---:|---:|---:|
| `idle` | 1.4 / 12.7 | 1.4 / 15.3 | 0.8 / 12.4 | |
| `full-idle` | 1.4 / 36.3 | 1.4 / 18.5 | 0.8 / 12.5 | |
| `10k-4k` | 41.8 / 53.5 | 42.6 / 56.5 | 50.7 / 63.2 | 1.281 / 1.327 / 1.245 |
| `full-10k-4k` | 41.8 / 89.3 | 42.6 / 60.2 | 50.7 / 63.2 | 2.138 / 1.412 / 1.246 |
| `10k-mixed` | 68.5 / 80.4 | 69.2 / 83.2 | 73.9 / 86.7 | 1.174 / 1.203 / 1.173 |
| `full-10k-mixed` | 68.6 / 114.2 | 69.2 / 86.4 | 73.9 / 86.8 | 1.665 / 1.248 / 1.174 |
| `10k-mixed-conns` | 68.9 / 120.8 | 69.6 / 84.8 | 74.0 / 118.6 | 1.753 / 1.219 / 1.603 |
| `full-10k-mixed-conns` | 68.9 / 332.1 | 69.6 / 89.1 | 74.0 / 117.3 | 4.818 / 1.281 / 1.587 |
| `50k-4k` | 202.8 / 214.7 | 207.0 / 220.9 | 250.2 / 264.7 | 1.059 / 1.067 / 1.058 |
| `full-50k-4k` | 202.8 / 303.1 | 207.0 / 224.8 | 250.2 / 264.8 | 1.494 / 1.086 / 1.058 |
| `200k-4k` | 807.0 / 820.4 | 823.8 / 838.5 | 998.5 / 1022.5 | 1.017 / 1.018 / 1.024 |
| `full-200k-4k` | 807.0 / 1104.3 | 823.8 / 842.1 | 998.5 / 1022.4 | 1.368 / 1.022 / 1.024 |

In the candidate's `lua,tls` build mimalloc asks for no transparent huge pages and the process
has them off but for vector index blocks (`disable-thp`), and value blocks of 2 KiB to 26 KB are in KiviDB's slabs (a
4,104-byte block in one of 4,192 bytes, where mimalloc's next size class is 5,120). The idle
and 10,000-key rows of the candidate are 3 to 6 MiB above Redis's, which is the binary's own
pages (`used_memory` does not count them); with 1.5 to 12 KB values that is all that separates
them (`full-10k-mixed`: 86.4 against 86.8 MiB), hence the 1.1x gate. After the 1,500
connections of `*-conns`, each of which had 20 replies of up to 12 KB waiting, the server is
quiet: on the default build the give-back thread trims glibc's arenas about a second after the
last reply, and on the `lua,tls` build every worker thread hands mimalloc's free pages back
(`mi_collect`, on its own heap) two seconds after it, so the 3 s reading is below Redis's.
master (276fbb78) without the workers' hand-back read 157.3 MiB on `full-10k-mixed-conns` in
the same session, against Redis's 130.5, and fails that gate. Earlier recordings:
`results/rss-58-d4s_v5` (the first `*-conns` rows) and `results/rss-58-d4s_v5-rec2` (before
them). A run takes about 2.5 minutes.

## Recorded run, suites 38, 60, 61 and 62

Run 2026-12-02 on master `21c21724`, built by rustc 1.100.0 (the version v1.2.2's
release binaries were built by) into the default build and the `lua,tls` build; the
reference is the v1.2.2 release tarball, Redis 8.10.2 the source build of the VM image
(`/opt/redis-8.10.2`). `--record` writes `baseline.json`; only the rows of these four suites
were added to it (`results/gategaps-38-d8s_v5`, `results/gategaps-60-d4s_v5`,
`results/gategaps-61-d4s_v5`, `results/gategaps-62-d4s_v5`; each holds `env.json`,
`summary.json` and the run's raw data in `raw.tar.gz`).

**Suites 04, 19, 31 and 56** were recorded on a `Standard_D8s_v5` and now declare
`min_cpus=8`, so the D4s_v5 run of the release gate does not run them (it would call
them `INVALID`: the VM size differs from the recorded one) and the D8s_v5 run does
(`results/gategaps-minc-check-d8s_v5`: all 186 rows of the four judged, none
`INVALID`; `lib/test_baseline_machines.py` keeps the two in step).

**Suite 38** (Centrifuge history scripts, `Standard_D8s_v5`, 20 gated rows, 12 minutes a run;
`--only 38 --candidate-full --record`): list and stream calls a second in `threads4` and
`default`, each within 10 % of recorded. `threads4`, one call at a time from 16 connections:

| metric | v1.2.2 | candidate | Redis 8.10.2 |
|---|---:|---:|---:|
| `list_read_one_per_s` | 57,079 | 89,833 | 69,748 |
| `list_add_one_per_s` | 47,976 | 64,787 | 59,359 |
| `stream_add_one_per_s` | 46,364 | 61,294 | 47,749 |
| `xrange_one_per_s` | 27,695 | 63,790 | 44,073 |
| `xrevrange_one_per_s` | 27,368 | 63,809 | 43,683 |

A second run (`results/gategaps-38-verify-d8s_v5`) judged against the recorded rows: `ok`.
Suite 29 stays unrecorded on purpose (see [suite 29](#recorded-run-suite-29)): every one of
its gates is against v1.2.2 in the same session, and the release gate judges such a suite
without recorded values.

**Suite 60** (a `Standard_D4s_v5`, 124 rows, 19 minutes a run; v1.2.2's release binary and the
candidate's, both stripped, so the counts are of the shipped code). Instructions per
command, candidate against v1.2.2 (Tokio loop, pipeline 16):

| row | v1.2.2 | candidate | |
|---|---:|---:|---|
| `GET` 100 B / `SET` 100 B | 2,925 / 3,642 | 2,888 / 3,564 | 37 / 78 fewer (#867) |
| `SET` 100 B, backlog kept / replica attached | 7,234 / 8,369 | 4,610 / 5,020 | 0.64x / 0.60x (#894) |
| `GET` / `SET` untagged, Lua build | 3,082 / 3,912 | 2,825 / 3,649 | 257 / 263 fewer (#889) |
| `HGETALL` of 10 / 128 / 100,000 fields | 11,613 / 100,892 / 75.4M | 6,978 / 43,610 / 28.9M | 0.60x / 0.43x / 0.38x |
| `ZRANK` / `ZRANGE` of 10 from a random rank, 100,000 members | 831,582 / 1,042,782 | 4,027 / 7,424 | 0.005x / 0.007x (#875) |
| `ZRANGEBYLEX` / `ZLEXCOUNT` on equal scores, 100,000 members | 8.30M / 22.6M | 10,583 / 8,641 | #875 |

`key-access-tracking yes` adds 0.62 % (a 16-key `MGET`) to 2.43 % (`GET` of 100 B) over
`no`: 1.7 to 1.9 % for `INCR`, `HGET`, `LPUSH`, `LPOP`, 1.9 % for `SET`, 1.9 % for `GET` of 1 KB. That
is more than the notes' "about 1.5 % of a pipelined `GET`" (+1.01 % and +1.52 %): the same
rows under the I/O loop of those notes (`--io-model uring`) give 2.2 % for `GET` and `SET` of
100 B (3,071 and 3,757 instructions with it off, 3,141 and 3,820 on), so it is not the loop.
The gate is 3 %, the ceiling of what the setting may add; the notes' figure is not what a
run of this suite gives.

Two runs of one binary (`results/gategaps-60-d4s_v5` and the run before it, `-run1`) differ by under
1 % for 175 of the 184 values (v1.2.2's and the candidate's), by up to 4.6 % for `GET` of 1 KB and for sorted sets of 100,000
members (their skiplist levels are drawn at random), and by under 0.06 % for the search rows.
Hence 3 % for a row, 5 % for those two kinds, 1 % for the search rows. A third run
(`results/gategaps-60-verify-d4s_v5`) was judged against the recorded rows:
`ok`, 124 rows, none failed; of the 115 counts the largest differences from the recorded value
were +1.35 % (`ZRANK`, 128 members), +1.25 %, +1.21 % and +1.19 % (sorted sets of 100,000), the
rest under 0.65 %.

**Suite 61** (a `Standard_D4s_v5`, `--threads 2`, 13 minutes a policy, ten minutes of load after
the limit is set; the candidate only):

| policy | run | writes | evicted | OOM replies | `oom_queues_behind` | `oom_other` (gate) | guard lines | `peak_over_held` |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| `allkeys-lfu` | recorded (`results/s61-rec-d4s_v5`) | 54.8M | 34.6M | 0 | 0 | **0** | 0 | 0.24 MB |
| `allkeys-lfu` | judged (`results/s61-judge-d4s_v5`) | 60.4M | 35.9M | 0 | 0 | **0** | 0 | 0.87 MB |
| `allkeys-lru` | recorded | 57.3M | 33.6M | 0 | 0 | **0** | 0 | 0.18 MB |
| `allkeys-lru` | judged | 59.0M | 34.9M | 0 | 0 | **0** | 0 | 0.21 MB |

Both runs are of master `a91d24c0`, built by rustc 1.100.0; the judged run passed every gate
against the recorded rows. The counters are reset just before the limit is set, so the
rows hold every OOM reply from that moment on, and the `oom_other` and `oom_queues_behind` rows
are recorded for both policies.

The gate is `oom_other`, exactly 0 for both policies, whatever the recorded row holds: the release
gate passes only when the build under test refuses no write that eviction could have made room for.
Writes refused while the AOF or replication is more than its cap behind (`oom_queues_behind`, from
`oom_refused_queues_behind`) are shown, not gated: in this soak the disk can fall that far behind
while the dataset grows with no limit, and those refusals come as the limit is set.

**Suite 62** (a `Standard_D4s_v5`, 8 rows, 6.5 minutes a run, the candidate with `--threads 2`, Redis
with `redisbloom.so` from the `redis:8.10.2` image): commands a second of one command at a time on
one key, `redis-benchmark -P 16 -c 50`, the median of 3 rounds of 8 s, Redis's rate beside:

| row | candidate | Redis 8.10.2 | Redis / candidate (gate) |
|---|---:|---:|---|
| `CMS.INCRBY` | 1,032,857 | 1,013,354 | 0.98 (at most 1.1) |
| `CMS.QUERY` | 1,086,165 | 1,116,289 | 1.03 (1.15) |
| `TOPK.ADD` | 854,046 | 1,112,866 | 1.30 (1.5) |
| `TOPK.QUERY` | 1,124,135 | 1,157,755 | 1.03 (1.2) |
| `CF.ADD`, random items | 834,185 | 847,458 | 1.02 (1.15) |
| `CF.EXISTS` | 1,208,834 | 1,144,041 | 0.95 (1.05) |
| `TDIGEST.ADD` | 1,030,879 | 1,007,829 | 0.98 (1.2) |
| `TDIGEST.QUANTILE` | 1,034,635 | 965,498 | 0.93 (1.1) |

The table in [docs/PERFORMANCE.md](../../../docs/PERFORMANCE.md#probabilistic-types-on-one-key) holds these figures.
The candidate runs 0.83M to 1.21M a second on every row, `CMS.INCRBY` is level with Redis, and
`TOPK.ADD` is 23 % behind. The cuckoo filter row is of random items, because `CF.ADD` of one
item fails after 125 copies (in both engines) and `redis-benchmark` stops at the first error.

## Recorded run, suite 63

Run 2026-12-10 on an Azure `Standard_D8s_v5` (Xeon Platinum 8370C), `run-all.sh --candidate
<lua,tls build> --candidate-full <lua,tls build> --only 63 --record`
(`results/pr-1167-63-r2`, verdict ok), the candidate the #1167 branch (bea59f73 on 3fc89dac)
built by rustc 1.100.0, Redis 8.10.2 built from source; its values spliced into
`baseline.json`. Calls a second, median of 3 rounds of 5 s:

| configuration, case | v1.2.2 | candidate | Redis 8.10.2 |
|---|---:|---:|---:|
| `uring4`, `hot_eval` | 163,234 | 183,156 | 180,374 |
| `uring4`, `hot_evalsha` | 168,002 | 190,872 | 191,171 |
| `uring4`, `keys` | 148,953 | 227,772 | 181,132 |
| `uring4`, `tags` | 210,806 | 229,591 | 181,632 |
| `uring2`, `hot_eval` | 159,174 | 181,998 | 107,110 |
| `uring2`, `hot_evalsha` | 164,406 | 185,143 | 109,558 |
| `uring2`, `keys` | 136,503 | 173,283 | 108,858 |
| `uring2`, `tags` | 161,170 | 174,864 | 109,048 |

Every hot call ran beside others; the thread holding the key's turn ran 95 % of them with 4
threads and 29 % with 2. With 4 threads the server used 3.4 to 3.5 of its 4 CPUs on the hot
cases and all 4 on `keys` and `tags`. With this load (a thread per connection) Redis runs the
hot cases at 180-191k a second; `redis-benchmark --threads 3` drives it to 212-223k against the
candidate's 188-194k (docs/SCRIPTS.md, "Scripts on one key").

## Recorded run, suite 64

Run 2026-12-10 on an Azure `Standard_D8s_v5` (Xeon Platinum 8370C), the branch of
#1162 built by rustc 1.100.0; the reference is the v1.2.2 release tarball, Redis 8.10.2
the source build of the VM image with `redisearch.so` from the `redis:8.10.2` image
(`REGRESS_REDISEARCH_SO`). `--only 64 --record` (`results/pr-1162-64-d8s_v5`: `env.json`,
`summary.json`, `summary.md` and the run's raw data in `raw.tar.gz`); only the 32 rows of
this suite were added to `baseline.json`, and the bounds of the `_server_us` gates were then
set by hand (below). 1,000,000 documents, the server on CPUs 0-1 (`--threads 2`), one client;
the server's µs a call (`INFO commandstats`) and the client's p50 in ms (redis-py reading
whole documents):

| row | hits | v1.2.2 µs | candidate µs | Redis µs | v1.2.2 ms | candidate ms | Redis ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| `rec_hidden_sort` | 130 | 3,294 | 682 | 657 | 5.09 | 2.50 | 2.43 |
| `rec_sort` | 155 | 1,159 | 680 | 669 | 2.93 | 2.50 | 2.43 |
| `rec_hidden_nosort` | 155 | 3,224 | 625 | 606 | 4.93 | 2.34 | 2.29 |
| `hidden_subset_sort` | 210 | 4,679 | 1,409 | 1,459 | 8.05 | 4.81 | 4.84 |
| `subset_hidden_sort` | 212 | 4,827 | 1,413 | 1,442 | 8.32 | 4.91 | 4.90 |
| `i2i_absent_subset` | 0 | 2,028 | 5.3 | 32.7 | 2.11 | 0.067 | 0.112 |
| `i2i_disjoint_subset` | 0 | 2,079 | 10.4 | 35.0 | 2.16 | 0.071 | 0.114 |
| `i2i_disjoint_category` | 0 | 2,082 | 12.6 | 36.6 | 2.18 | 0.075 | 0.120 |
| `u2u_match` | 148 | 3,573 | 683 | 602 | 5.26 | 2.43 | 2.34 |
| `subset_sort` | 320 | 2,249 | 1,390 | 1,391 | 5.68 | 4.83 | 4.75 |
| index bytes a document | | 423 | 371 | 300 | | | |

The client's p50 of the rows that return documents is mostly the client reading 100 to 300
whole documents (2.3 to 4.8 ms on every server), so the server's own time is gated as well.
To set its bounds, the same run was made with a build that reads `@is_hidden:[0 0]`'s whole
set instead of trying the documents left on it one by one (`results/pr-1162-64-off-d8s_v5`,
not committed): 1,109, 1,038, 1,854, 1,832 and 1,115 µs for the five rows with
`is_hidden` that return documents, 1.25x to 1.87x Redis's and 0.33x to 0.42x v1.2.2's. The
bounds sit between the two builds: at most 1.3x Redis (1.15x for `hidden_subset_sort` and
`subset_hidden_sort`) and 0.27x v1.2.2 (0.36x for those two); the rows that match nothing at
most 0.6x Redis and 0.02x v1.2.2; `rec_sort` and `subset_sort`, which do not take that
path, 1.25x Redis. That build, judged against the recorded rows, fails all five rows on
all three gates (`REGRESSED`, 5 failed); the branch after merging master
(`results/pr-1162-64-verify-d8s_v5`) is `ok`, 32 rows, none failed, every server time
within 4 % of the recorded one.

## Not covered

Every row of the gains table in `docs/PERFORMANCE.md` has a suite here (01-13; 14 is #759 and 15 is #758, after that table).
From its costs table, these are not re-measured by this suite:

- Instructions per command: suite `60` counts the rows it lists (`core`, `stream`, `access`,
  `tags`, `sets`, `hashes`, `zsets` and the search clock). What `scripts/perf/run.sh` measures
  beyond them (the `-EXEC` rows, TTLs and `maxmemory-policy` variants, ACL, JSON, `LRANGE`,
  collections of 1,000,000 members, the stream commands of #683, `GET`/`SET` within 0.1 % for
  #724) is not gated; `05`'s `redis-benchmark` rates catch a large loss on the stream commands,
  not a 3-7 % one.
- The load of 3.2M out-of-order stream entries (#683: 0.82 s to 2.0 s): it
  needs the crafted snapshot the PR made, which is not in the repository.
- `EVALSHA` of a script of 20 `string.format` calls (#768: -4.4 %): it needs
  the Lua build. The v1.2.2 `full` build is already fetched by `run-all.sh`;
  a candidate `full` build and an engine pair for it would have to be added.
- The RedisVL checks and the search rows against Redis: they need Redis with
  its Query Engine and JSON modules (`BUILD_WITH_MODULES=yes`, or the
  `redis:8.10` image), which the VM image does not have.
