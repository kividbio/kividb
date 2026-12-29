# Regression suite: release-1.3.0-cb78c223-d4s_v5

Verdict: **ok**

- WARN: candidate was built by rustc 1.100.1 and v1_2_2 by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2
- WARN: candidate_full was built by rustc 1.100.1 and v1_2_2_full by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2

- Machine: Standard_D4s_v5, 4 vCPU, Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz, kernel 7.0.0-1017-azure, glibc 2.39
- CPU: recorded on INTEL(R) XEON(R) PLATINUM 8573C / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz / Intel(R) Xeon(R) Platinum 8473C; now Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz
- calibration (indicative only): 95.6 ms for a fixed sha256 loop, 4 cores
- Client: Python 3.12.3, redis-py 5.2.1
- v1_2_2: `kividb 1.2.2`, sha256 `38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e`, rustc 1.100.0
- candidate: `kividb 1.3.0 (default build: no Lua, no TLS)`, sha256 `e0aaa652c148519e3ac86ed45e13b9cbe092e40303632c785286a1adb673e0b0`, rustc 1.100.1
- redis: `Redis server v=8.10.2 sha=00000000:1 malloc=jemalloc-5.3.0 bits=64 build=75a9b36b1f0aa00`, sha256 `b0cd304980112fa6cd8dced524fdd6b136fd8efb802f5cf9e81610051a11891c`
- v1_2_2_full: `kividb 1.2.2`, sha256 `ac5e05fe1274fd1167780e512bc03aa103340f42525a2cef4a2a762e47317ad5`, rustc 1.100.0
- candidate_full: `kividb 1.3.0 (full build: Lua, TLS)`, sha256 `0608a9172d44cfe56e9dbacfcfd1e6804960b44668e81aa48ff29ea98bfeb37e`, rustc 1.100.1
- not run, need more CPUs than this machine's 4 (run them with --min-cpus-only on one that big): 04-long-commands (8), 18-mastodon-feed-fanout (8), 19-hash-memory (8), 20-envoy-ratelimit (8), 31-zset-memory (8), 34-kong-ratelimit (8), 36-litellm-ratelimit (8), 38-centrifuge-history (8), 39-bgsave-strings (8), 40-wp-object-cache (8), 41-ft-hnsw-vs-redis (8), 42-alone-scripts-mix (8), 43-slab-churn (8), 44-vector-sets-hnsw (8), 46-values-near-slab-limits (8), 49-request-response (8), 50-keys-wildcard (8), 51-filtered-flat-knn (8), 54-yii2-mutex (8), 56-burst-between-commands (8), 63-scripts-one-key (8), 64-ft-and-small-large (8)
- candidate commit: `cb78c223`
- date: 2026-12-15; FULL=1, SCALE=1
- run time: 01-scan-match 119s, 02-growth-ping 700s, 03-give-back 199s, 05-stream-memory 111s, 06-stream-consumers 30s, 07-save-ping 11s, 08-ft-info 58s, 09-vector-sets 195s, 10-redisvl 13s, 11-migrate-conns 2s, 12-search-fanout 4s, 13-cluster-reshard 535s, 14-sinter-big-small 363s, 15-brpop-many-keys 343s, 16-random-sample 73s, 17-set-memory 266s, 21-list-memory 248s, 22-scan-large-count 40s, 23-pubsub-pattern-fanout 139s, 24-snapshot-size 422s, 25-centrifuge-scripts-publish 363s, 26-vector-sets-ann 605s, 27-ratelimit-restarted 762s, 28-ft-hnsw 572s, 29-unpipelined-commands 964s, 30-script-call-cost 550s, 32-default-threads 675s, 33-ft-aggregate-groupby 149s, 35-tokio-pipelined-reads 118s, 37-zrandmember-by-count 138s, 45-json-embedding-memory 99s, 47-bgsave-collections 265s, 48-zset-rank-range 72s, 52-small-lists-memory 297s, 53-large-string-writes 20s, 55-idle-connection-memory 95s, 57-xinfo-stream-nodes 66s, 58-rss-per-key 148s, 59-zremrangebylex 26s, 60-instruction-counts 1127s, 61-eviction-soak 1358s, 62-probabilistic-types 385s

Host speed (this host vs the recorded one; 1.00 = same, below 1 = slower), from v1.2.2 measured in both sessions: global 0.99x over 365 metrics
- 01-scan-match/default: 1.08x (8 metrics)
- 02-growth-ping/ex17m: 1.02x (1 metrics, too few: the recording host's factor is used)
- 02-growth-ping/tokio: 1.01x (1 metrics, too few: the recording host's factor is used)
- 02-growth-ping/uring1: 1.04x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/churn: 0.95x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/hashdel: 1.01x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/hdel: 1.00x (1 metrics, too few: the recording host's factor is used)
- 05-stream-memory/one1m: 0.98x (1 metrics, too few: the recording host's factor is used)
- 05-stream-memory/shapes: 0.98x (6 metrics)
- 06-stream-consumers/pel: 0.66x (8 metrics)
- 07-save-ping/tokio1: 0.94x (1 metrics, too few: the recording host's factor is used)
- 08-ft-info/ftinfo: 1.00x (6 metrics)
- 09-vector-sets/bin_768_50k: 1.11x (2 metrics, too few: the recording host's factor is used)
- 09-vector-sets/f32_768_10k: 0.74x (3 metrics)
- 09-vector-sets/q8_768_10k: 0.74x (3 metrics)
- 09-vector-sets/q8_768_50k: 1.12x (2 metrics, too few: the recording host's factor is used)
- 11-migrate-conns/migrate: 0.96x (1 metrics, too few: the recording host's factor is used)
- 12-search-fanout/cluster3: 1.00x (1 metrics, too few: the recording host's factor is used)
- 13-cluster-reshard/reshard1000: 0.95x (2 metrics, too few: the recording host's factor is used)
- 14-sinter-big-small/default: 1.03x (14 metrics)
- 14-sinter-big-small/n20m: 1.05x (7 metrics)
- 14-sinter-big-small/sunion: 1.01x (1 metrics, too few: the recording host's factor is used)
- 16-random-sample/n100: 0.97x (12 metrics)
- 16-random-sample/n10k: 0.97x (12 metrics)
- 16-random-sample/n1m: 0.94x (12 metrics)
- 17-set-memory/ints: 1.17x (8 metrics)
- 17-set-memory/strings: 1.59x (8 metrics)
- 21-list-memory/packed: 0.98x (4 metrics)
- 21-list-memory/plain: 0.99x (4 metrics)
- 21-list-memory/short: 1.00x (4 metrics)
- 22-scan-large-count/t4: 1.10x (3 metrics)
- 23-pubsub-pattern-fanout/channel: 0.98x (2 metrics, too few: the recording host's factor is used)
- 23-pubsub-pattern-fanout/pattern: 0.94x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/coll-default: 1.10x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/coll-yes: 0.99x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/issue-default: 0.97x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/issue-yes: 0.99x (2 metrics, too few: the recording host's factor is used)
- 25-centrifuge-scripts-publish/publish: 0.99x (2 metrics, too few: the recording host's factor is used)
- 25-centrifuge-scripts-publish/scripts: 0.95x (2 metrics, too few: the recording host's factor is used)
- 26-vector-sets-ann/glove100_100k: 1.00x (4 metrics)
- 26-vector-sets-ann/laion768_100k: 0.97x (4 metrics)
- 27-ratelimit-restarted/t2: 1.00x (5 metrics)
- 28-ft-hnsw/beside: 0.87x (2 metrics, too few: the recording host's factor is used)
- 28-ft-hnsw/pipeline: 0.89x (4 metrics)
- 28-ft-hnsw/pipeline-n3: 0.93x (4 metrics)
- 30-script-call-cost/scripts: 0.91x (12 metrics)
- 32-default-threads/shared: 1.03x (8 metrics)
- 33-ft-aggregate-groupby/docs2m: 0.99x (4 metrics)
- 35-tokio-pipelined-reads/tokio: 1.00x (3 metrics)
- 37-zrandmember-by-count/n100k: 0.99x (22 metrics)
- 37-zrandmember-by-count/n1k: 0.97x (22 metrics)
- 37-zrandmember-by-count/n1m: 0.81x (22 metrics)
- 45-json-embedding-memory/flat: 1.00x (1 metrics, too few: the recording host's factor is used)
- 45-json-embedding-memory/hnsw: 0.95x (1 metrics, too few: the recording host's factor is used)
- 45-json-embedding-memory/plain: 1.69x (1 metrics, too few: the recording host's factor is used)
- 48-zset-rank-range/n100k: 0.93x (15 metrics)
- 48-zset-rank-range/n1k: 0.85x (15 metrics)
- 48-zset-rank-range/n1m: 0.97x (15 metrics)
- 52-small-lists-memory/load: 2.03x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/load-batch: 1.39x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/size32: 1.55x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/size64: 1.20x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/timeline: 1.15x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/tiny: 2.12x (1 metrics, too few: the recording host's factor is used)
- 53-large-string-writes/s64m: 1.05x (14 metrics)
- 55-idle-connection-memory/tokio-idle: 0.54x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/tokio-ping: 1.25x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/uring-idle: 1.52x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/uring-ping: 1.22x (1 metrics, too few: the recording host's factor is used)
- 57-xinfo-stream-nodes/s1m: 0.99x (10 metrics)
- 59-zremrangebylex/n100k: 1.03x (4 metrics)
- 59-zremrangebylex/n10k: 1.04x (4 metrics)
- 59-zremrangebylex/n1m: 0.99x (4 metrics)
- recorded on Standard_D4s_v5 / ?: 0.99x (40 metrics)
- recorded on Standard_D4s_v5 / INTEL(R) XEON(R) PLATINUM 8573C: 0.91x (98 metrics)
- recorded on Standard_D4s_v5 / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz: 1.00x (227 metrics)

Metrics whose own v1.2.2 factor differs from their group's by more than 1.3x (rule applied in brackets):

- 06-stream-consumers/pel/xadd_other_stream_rps: own 0.90x, group 0.66x (own-capped)
- 09-vector-sets/f32_768_10k/vadd_per_s: own 1.00x, group 0.74x (own-capped)
- 09-vector-sets/q8_768_10k/vadd_per_s: own 1.00x, group 0.74x (own-capped)
- 16-random-sample/n10k/hrandfield_10_us: own 1.34x, group 0.97x (own-capped)
- 16-random-sample/n10k/hrandfield_1_us: own 1.38x, group 0.97x (own-capped)
- 16-random-sample/n10k/hrandfield_none_us: own 1.29x, group 0.97x (own-capped)
- 16-random-sample/n1m/hrandfield_10_us: own 0.56x, group 0.94x (own-slower)
- 16-random-sample/n1m/hrandfield_10_wv_us: own 0.71x, group 0.94x (own-slower)
- 16-random-sample/n1m/hrandfield_1_us: own 0.64x, group 0.94x (own-slower)
- 16-random-sample/n1m/hrandfield_m1_us: own 0.70x, group 0.94x (own-slower)
- 37-zrandmember-by-count/n1k/c10_ws_srv_us: own 0.65x, group 0.97x (own-slower)

## 01-scan-match

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | dbsize | keys | 2,002,003 | 2,002,003 | 2,002,003 | 2,002,003 | bound: == 2,002,003 | pass |
| default | hscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | hscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | hscan_match_c1000_ms | ms | 407.2 | 14.76 | 25.56 | 428.0 | rel: <= 534.9 (35% over 396.2, recorded 428.0 scaled by host speed 1.08x (group)) | pass |
| default | keys_schedule_ms | ms | 112.7 | 46.79 | 131.9 | 60.44 | rel: <= 61.55 (10% over 55.96, recorded 60.44 scaled by host speed 1.08x (group)) | pass |
| default | keys_schedule_returned | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_all_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_all_c1000_distinct | keys | 2,002,003 | 2,002,003 | 2,002,003 | 2,002,003 | bound: == 2,002,003 | pass |
| default | scan_all_c1000_ms | ms | 3,644 | 1,802 | 2,143 | 2,180 | rel: <= 2,220 (10% over 2,019, recorded 2,180 scaled by host speed 1.08x (group))<br>ratio: gain over v1.2.2 2.02x >= 1.00x (60% of recorded 1.66x)<br>vs_redis: 0.84x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_infix_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_infix_c1000_distinct | keys | 1,112,222 | 1,112,222 | 1,112,222 | 1,112,222 | bound: == 1,112,222 | pass |
| default | scan_infix_c1000_ms | ms | 2,737 | 1,092 | 1,630 | 1,494 | rel: <= 1,522 (10% over 1,384, recorded 1,494 scaled by host speed 1.08x (group))<br>ratio: gain over v1.2.2 2.51x >= 1.08x (60% of recorded 1.80x)<br>vs_redis: 0.67x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_match_c10000_calls | calls | 193.0 | 193.0 | 201.0 | 193.0 | info | info |
| default | scan_match_c10000_distinct | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_match_c10000_ms | ms | 744.8 | 100.2 | 372.8 | 238.9 | rel: <= 243.3 (10% over 221.2, recorded 238.9 scaled by host speed 1.08x (group))<br>ratio: gain over v1.2.2 7.43x >= 2.07x (60% of recorded 3.45x)<br>vs_redis: 0.27x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_match_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_match_c1000_distinct | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_match_c1000_ms | ms | 1,415 | 180.8 | 486.4 | 406.2 | rel: <= 413.7 (10% over 376.1, recorded 406.2 scaled by host speed 1.08x (group))<br>ratio: gain over v1.2.2 7.83x >= 2.47x (60% of recorded 4.12x)<br>vs_redis: 0.37x Redis <= 1.3x | pass<br>pass<br>pass |
| default | sscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | sscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | sscan_match_c1000_ms | ms | 881.5 | 13.38 | 30.73 | 1,093 | rel: <= 1,366 (35% over 1,012, recorded 1,093 scaled by host speed 1.08x (group)) | pass |
| default | zscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | zscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | zscan_match_c1000_ms | ms | 667.1 | 14.17 | 46.12 | 829.5 | rel: <= 1,037 (35% over 768.1, recorded 829.5 scaled by host speed 1.08x (group)) | pass |

## 02-growth-ping

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ex17m | dbsize | keys | 17,500,000 | 17,500,000 | 17,500,000 | 17,500,000 | bound: == 17,500,000 | pass |
| ex17m | load_s | s | 142.5 | 147.1 | 145.9 | 143.2 | rel: <= 159.5 (10% over 145.0, recorded 143.2 scaled by host speed 0.99x (host)) | pass |
| ex17m | ping_max_ms | ms | 163.8 | 11.26 | 8.65 | 17.02 | rel: <= 25.53 (50% over 17.02, Redis 8.65 + 10) | pass |
| ex17m | ping_p99_ms | ms | 3.34 | 2.67 | 1.75 | 3.64 | rel: <= 11.75 (50% over 3.64, Redis 1.75 + 10) | pass |
| ex17m | pings | pings | 123,882 | 132,115 | 133,780 | 120,736 | info | info |
| ex17m | pings_over_10ms | pings | 62.00 | 1 | 0 | 14.00 | info | info |
| ex17m | rss_loaded_mib | MiB | 1,507 | 1,506 | 2,084 | 1,507 | rel: <= 1,583 (5% over 1,507) | pass |
| ex17m | used_memory_mib | MiB | 1,613 | 1,613 | 2,027 | 1,613 | rel: <= 1,694 (5% over 1,613) | pass |
| tokio | dbsize | keys | 8,000,000 | 8,000,000 | 8,000,000 | 8,000,000 | bound: == 8,000,000 | pass |
| tokio | load_s | s | 50.63 | 52.62 | 50.72 | 50.84 | rel: <= 56.65 (10% over 51.50, recorded 50.84 scaled by host speed 0.99x (host)) | pass |
| tokio | ping_max_ms | ms | 139.0 | 5.95 | 7.15 | 9.66 | rel: <= 17.15 (50% over 9.66, Redis 7.15 + 10)<br>ratio: gain over v1.2.2 23.34x >= 6.96x (60% of recorded 11.61x) | pass<br>pass |
| tokio | ping_p99_ms | ms | 1.8 | 1.93 | 1.2 | 3.03 | rel: <= 11.20 (50% over 3.03, Redis 1.2 + 10) | pass |
| tokio | pings | pings | 45,637 | 48,253 | 48,092 | 44,740 | info | info |
| tokio | pings_over_10ms | pings | 27.00 | 0 | 0 | 0 | info | info |
| tokio | rss_loaded_mib | MiB | 524.4 | 526.0 | 551.8 | 525.0 | rel: <= 551.3 (5% over 525.0) | pass |
| tokio | used_memory_mib | MiB | 511.4 | 511.5 | 534.7 | 511.4 | rel: <= 537.0 (5% over 511.4) | pass |
| uring1 | dbsize | keys | 8,000,000 | 8,000,000 | - | 8,000,000 | bound: == 8,000,000 | pass |
| uring1 | load_s | s | 51.03 | 50.08 | - | 55.60 | rel: <= 61.96 (10% over 56.32, recorded 55.60 scaled by host speed 0.99x (host)) | pass |
| uring1 | ping_max_ms | ms | 69.36 | 2.67 | - | 20.83 | rel: <= 31.25 (50% over 20.83)<br>ratio: gain over v1.2.2 26.01x >= 2.09x (60% of recorded 3.49x) | pass<br>pass |
| uring1 | ping_p99_ms | ms | 0.529 | 0.893 | - | 1.54 | rel: <= 2.32 (50% over 1.54) | pass |
| uring1 | pings | pings | 47,783 | 47,758 | - | 51,940 | info | info |
| uring1 | pings_over_10ms | pings | 28.00 | 0 | - | 2 | info | info |
| uring1 | rss_loaded_mib | MiB | 524.3 | 525.8 | - | 524.5 | rel: <= 550.7 (5% over 524.5) | pass |
| uring1 | used_memory_mib | MiB | 511.5 | 511.5 | - | 511.6 | rel: <= 537.2 (5% over 511.6) | pass |

## 03-give-back

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| churn | delete_ms | ms | 1,617 | 1,541 | 1,529 | 1,538 | info | info |
| churn | rss_after_15s_mib | MiB | 485.7 | 378.3 | 618.5 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_after_1_5s_mib | MiB | 485.7 | 378.3 | 738.0 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_after_5s_mib | MiB | 485.7 | 378.3 | 674.7 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_loaded_mib | MiB | 788.9 | 684.0 | 746.5 | 789.3 | rel: <= 828.8 (5% over 789.3) | pass |
| churn | rss_start_mib | MiB | 12.46 | 14.49 | 12.65 | 12.73 | info | info |
| churn | used_after_mib | MiB | 372.0 | 333.2 | 361.9 | 372.1 | info | info |
| churn | used_loaded_mib | MiB | 742.5 | 665.3 | 719.2 | 742.6 | rel: <= 779.7 (5% over 742.6) | pass |
| hashdel | delete_ms | ms | 129.3 | 92.71 | 326.2 | 134.4 | info | info |
| hashdel | rss_after_15s_mib | MiB | 196.1 | 15.60 | 25.00 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hashdel | rss_after_1_5s_mib | MiB | 196.1 | 15.60 | 76.40 | 13.60 | rel: <= 18.60 (25% over 13.60, +5)<br>ratio: gain over v1.2.2 12.57x >= 8.66x (60% of recorded 14.44x) | pass<br>pass |
| hashdel | rss_after_5s_mib | MiB | 196.1 | 15.60 | 76.40 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hashdel | rss_loaded_mib | MiB | 369.2 | 100.2 | 124.4 | 369.9 | rel: <= 388.4 (5% over 369.9) | pass |
| hashdel | rss_start_mib | MiB | 12.50 | 14.73 | 12.55 | 13.28 | info | info |
| hashdel | used_after_mib | MiB | 1.36 | 1.38 | 0.846 | 1.39 | info | info |
| hashdel | used_loaded_mib | MiB | 295.9 | 86.19 | 109.3 | 295.9 | rel: <= 310.7 (5% over 295.9) | pass |
| hdel | delete_ms | ms | 1,348 | 1,084 | 1,224 | 1,344 | info | info |
| hdel | rss_after_15s_mib | MiB | 73.90 | 15.70 | 13.70 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hdel | rss_after_1_5s_mib | MiB | 73.90 | 15.70 | 39.30 | 13.60 | rel: <= 18.60 (25% over 13.60, +5)<br>ratio: gain over v1.2.2 4.71x >= 3.27x (60% of recorded 5.45x) | pass<br>pass |
| hdel | rss_after_5s_mib | MiB | 73.90 | 15.70 | 24.40 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hdel | rss_loaded_mib | MiB | 137.3 | 47.35 | 47.33 | 138.2 | rel: <= 145.1 (5% over 138.2) | pass |
| hdel | rss_start_mib | MiB | 12.30 | 14.87 | 12.63 | 13.18 | info | info |
| hdel | used_after_mib | MiB | 1.36 | 1.36 | 0.846 | 1.39 | info | info |
| hdel | used_loaded_mib | MiB | 132.8 | 33.23 | 29.50 | 132.8 | rel: <= 139.5 (5% over 132.8) | pass |

## 05-stream-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| one1m | one_field_bytes_per_entry | B | 158.4 | 6.3 | 13.10 | 6.23 | rel: <= 7.23 (5% over 6.23, +1)<br>ratio: gain over v1.2.2 25.13x >= 15.26x (60% of recorded 25.43x) | pass<br>pass |
| one1m | one_field_load_s | s | 8.59 | 8.09 | 8.18 | 8.19 | info | info |
| one1m | one_field_rss_mib | MiB | 195.9 | 21.19 | 25.39 | 20.71 | rel: <= 25.71 (5% over 20.71, +5)<br>ratio: gain over v1.2.2 9.24x >= 5.67x (60% of recorded 9.45x) | pass<br>pass |
| one1m | one_field_used_mib | MiB | 152.4 | 7.34 | 13.29 | 7.33 | info | info |
| shapes | shared5_bytes_per_entry | B | 478.4 | 14.91 | 26.16 | 14.65 | rel: <= 15.65 (5% over 14.65, +1)<br>ratio: gain over v1.2.2 32.07x >= 19.59x (60% of recorded 32.65x) | pass<br>pass |
| shapes | shared5_load_s | s | 2.83 | 2.67 | 2.7 | 2.66 | info | info |
| shapes | unique5_bytes_per_entry | B | 478.4 | 54.01 | 75.30 | 54.01 | rel: <= 56.71 (5% over 54.01, +1)<br>ratio: gain over v1.2.2 8.86x >= 5.32x (60% of recorded 8.86x) | pass<br>pass |
| shapes | unique5_load_s | s | 2.87 | 2.77 | 2.81 | 2.76 | info | info |
| shapes | val200_bytes_per_entry | B | 350.9 | 216.5 | 216.3 | 216.5 | rel: <= 227.3 (5% over 216.5, +1)<br>ratio: gain over v1.2.2 1.62x >= 0.97x (60% of recorded 1.62x) | pass<br>pass |
| shapes | val200_load_s | s | 1.55 | 1.51 | 1.53 | 1.53 | info | info |
| shapes | xadd5_rps | req/s | 324,886 | 539,374 | 493,097 | 535,332 | rel: >= 446,899 (15% under 525,763, recorded 535,332 scaled by host speed 0.98x (group)) | pass |
| shapes | xrange5_count10_rps | req/s | 88,522 | 77,141 | 129,926 | 86,381 | rel: >= 72,111 (15% under 84,837, recorded 86,381 scaled by host speed 0.98x (group)) | pass |
| shapes | xrange_one_id_rps | req/s | 500,000 | 431,779 | 439,367 | 443,262 | rel: >= 370,039 (15% under 435,339, recorded 443,262 scaled by host speed 0.98x (group)) | pass |

## 06-stream-consumers

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| pel | pending_bytes_per_entry | B | 115.3 | 122.6 | 166.7 | 122.3 | rel: <= 128.4 (5% over 122.3, +2) | pass |
| pel | xadd_other_stream_max_ms | ms | 238.0 | 0.911 | 0.807 | 0.471 | info | info |
| pel | xadd_other_stream_rps | req/s | 92,678 | 118,133 | 138,792 | 104,384 | rel: >= 70,089 (25% under 93,452, recorded 104,384 scaled by host speed 0.90x (own-capped)) | pass |
| pel | xadd_polled_stream_max_ms | ms | 203.4 | 0.367 | 0.599 | 0.823 | info | info |
| pel | xadd_polled_stream_rps | req/s | 29,338 | 125,549 | 139,567 | 117,371 | rel: >= 58,320 (25% under 77,760, recorded 117,371 scaled by host speed 0.66x (group))<br>ratio: gain over v1.2.2 4.28x >= 1.65x (60% of recorded 2.74x) | pass<br>pass |
| pel | xinfo_consumers_ms | ms | 100.1 | 0.398 | 0.375 | 0.395 | rel: <= 1.1 (50% over 0.597, +0.5, recorded 0.395 scaled by host speed 0.66x (group))<br>ratio: gain over v1.2.2 251.69x >= 98.93x (60% of recorded 164.88x) | pass<br>pass |
| pel | xinfo_polls | calls | 10.00 | 38.00 | 33.00 | 42.00 | bound: >= 5 | pass |
| pel | xpending_c50_ms | ms | 2.97 | 0.118 | 0.0885 | 0.11 | rel: <= 0.666 (50% over 0.166, +0.5, recorded 0.11 scaled by host speed 0.66x (group))<br>ratio: gain over v1.2.2 25.19x >= 8.76x (60% of recorded 14.60x) | pass<br>pass |
| pel | xpending_summary_ms | ms | 9.86 | 0.202 | 0.176 | 0.193 | rel: <= 0.791 (50% over 0.291, +0.5, recorded 0.193 scaled by host speed 0.66x (group))<br>ratio: gain over v1.2.2 48.79x >= 23.61x (60% of recorded 39.34x) | pass<br>pass |
| pel | xreadgroup_c50_history_ms | ms | 2.36 | 0.138 | 0.102 | 0.133 | rel: <= 0.7 (50% over 0.2, +0.5, recorded 0.133 scaled by host speed 0.66x (group))<br>ratio: gain over v1.2.2 17.12x >= 7.21x (60% of recorded 12.02x) | pass<br>pass |

## 07-save-ping

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio1 | ping_during_save_max_ms | ms | 358.8 | 2.08 | 539.5 | 2.19 | bound: <= 20.00 | pass |
| tokio1 | ping_during_save_ms | ms | 354.7 | 1.14 | 538.7 | 1.48 | bound: <= 20.00 | pass |
| tokio1 | save_ms | ms | 356.7 | 341.9 | 539.4 | 339.4 | info | info |

## 08-ft-info

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ftinfo | ft_info_polls_per_s | calls/s | 17.99 | 14,349 | - | 15,600 | info | info |
| ftinfo | ft_info_text_ms | ms | 117.6 | 0.11 | - | 0.12 | rel: <= 0.621 (50% over 0.121, +0.5, recorded 0.12 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 1072.60x >= 580.04x (60% of recorded 966.74x) | pass<br>pass |
| ftinfo | ft_info_vec_ms | ms | 117.8 | 0.112 | - | 0.125 | rel: <= 0.625 (50% over 0.125, +0.5, recorded 0.125 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 1051.42x >= 561.09x (60% of recorded 935.15x) | pass<br>pass |
| ftinfo | hset_vec_doc_rps | req/s | 112,486 | 126,369 | - | 107,797 | rel: >= 91,216 (15% under 107,313, recorded 107,797 scaled by host speed 1.00x (group)) | pass |
| ftinfo | populate_s | s | 2.32 | 2.29 | - | 2.09 | info | info |
| ftinfo | set_rps_beside_ft_info | req/s | 128.5 | 48,602 | - | 47,430 | rel: >= 37,773 (20% under 47,217, recorded 47,430 scaled by host speed 1.00x (group)) | pass |
| ftinfo | vec_doc_bytes | B | 474.5 | 317.2 | - | 494.1 | rel: <= 518.9 (5% over 494.1, +4) | pass |

## 09-vector-sets

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| bin_768_50k | bytes_per_vector | B | 3,168 | 551.9 | 854.0 | 551.9 | rel: <= 579.5 (5% over 551.9)<br>ratio: gain over v1.2.2 5.74x >= 3.44x (60% of recorded 5.74x) | pass<br>pass |
| bin_768_50k | recall_at_10 | ratio | 1 | 0.103 | 0.104 | 0.103 | rel: >= 0.101 (2% under 0.103) | pass |
| bin_768_50k | vadd_per_s | VADD/s | 94,642 | 10,922 | 4,588 | 10,763 | info | info |
| bin_768_50k | vsim_qps | q/s | 102.2 | 12,614 | 7,038 | 12,563 | info | info |
| f32_768_10k | recall_at_10 | ratio | 1 | 1 | 1 | 1 | rel: >= 0.98 (2% under 1) | pass |
| f32_768_10k | vadd_per_s | VADD/s | 66,340 | 7,583 | 1,973 | 7,101 | rel: >= 5,326 (25% under 7,101, host speed 1.00x (own-capped)) | pass |
| f32_768_10k | vsim_p50_ms | ms | 3.44 | 0.471 | 0.454 | 0.401 | info | info |
| f32_768_10k | vsim_qps | q/s | 675.2 | 6,335 | 5,800 | 6,954 | rel: >= 3,855 (25% under 5,140, recorded 6,954 scaled by host speed 0.74x (group)) | pass |
| q8_768_10k | recall_at_10 | ratio | 1 | 0.972 | 0.972 | 0.972 | rel: >= 0.953 (2% under 0.972) | pass |
| q8_768_10k | vadd_per_s | VADD/s | 66,295 | 12,177 | 3,567 | 12,202 | rel: >= 9,130 (25% under 12,174, recorded 12,202 scaled by host speed 1.00x (own-capped)) | pass |
| q8_768_10k | vsim_p50_ms | ms | 3.21 | 0.225 | 0.343 | 0.261 | info | info |
| q8_768_10k | vsim_qps | q/s | 681.6 | 11,387 | 7,142 | 11,876 | rel: >= 6,591 (25% under 8,789, recorded 11,876 scaled by host speed 0.74x (group))<br>ratio: gain over v1.2.2 16.71x >= 7.74x (60% of recorded 12.89x) | pass<br>pass |
| q8_768_50k | bytes_per_vector | B | 3,168 | 1,255 | 1,525 | 1,255 | rel: <= 1,318 (5% over 1,255)<br>ratio: gain over v1.2.2 2.52x >= 1.51x (60% of recorded 2.52x) | pass<br>pass |
| q8_768_50k | recall_at_10 | ratio | 1 | 0.964 | 0.963 | 0.964 | rel: >= 0.945 (2% under 0.964) | pass |
| q8_768_50k | vadd_per_s | VADD/s | 93,591 | 9,182 | 2,998 | 8,636 | info | info |
| q8_768_50k | vsim_qps | q/s | 105.2 | 8,639 | 5,839 | 8,031 | info | info |

## 10-redisvl

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| redisvl | checks_failed | checks | 8 | 0 | - | 0 | bound: <= 0 | pass |
| redisvl | checks_passed | checks | 59.00 | 67.00 | - | 67.00 | bound: == 67.00 | pass |
| redisvl | lua_commands_sent | commands | 0 | 0 | - | 0 | info | info |

## 11-migrate-conns

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| migrate | keys_left_on_source | keys | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| migrate | keys_on_target | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| migrate | migrate_ms | ms | 0.167 | 0.123 | 0.107 | 0.105 | info | info |
| migrate | target_connections | connections | 2,000 | 1 | 1 | 1 | bound: <= 3 | pass |

## 12-search-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| cluster3 | peer_connections_max | connections | 2,000 | 1 | - | 1 | bound: <= 20.00 | pass |
| cluster3 | peer_kept_clients_max | clients | 0 | 2 | - | 2 | info | info |
| cluster3 | searches_per_s | searches/s | 4,522 | 5,429 | - | 5,772 | rel: >= 4,274 (25% under 5,698, recorded 5,772 scaled by host speed 0.99x (host)) | pass |
| cluster3 | searches_wrong_count | searches | 0 | 0 | - | 0 | bound: == 0 | pass |

## 13-cluster-reshard

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| reshard1000 | cluster_check_failed | - | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| reshard1000 | keys_after | keys | 3,000,000 | 3,000,000 | 3,000,000 | 3,000,000 | bound: == 3,000,000 | pass |
| reshard1000 | keys_moved | keys | 183,078 | 183,078 | 183,078 | 183,078 | bound: == 183,078 | pass |
| reshard1000 | load_s | s | 24.72 | 24.79 | 24.53 | 24.21 | info | info |
| reshard1000 | reshard_gate_s | s | 412.2 | 31.55 | 7.69 | - | vs_v1_2_2: 0.08x v1.2.2 <= 0.1x | pass |
| reshard1000 | reshard_s | s | 412.2 | 31.55 | 7.69 | 25.30 | info | info |

## 14-sinter-big-small

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | 1m_big_card | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| default | 1m_sdiff_small_big_ms | ms | 68.05 | 1.84 | 2.64 | 1.95 | rel: <= 3.89 (50% over 1.89, +2, recorded 1.95 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 37.07x >= 21.50x (60% of recorded 35.83x)<br>vs_redis: 0.70x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sdiff_small_big_reply | members | 1,999 | 1,999 | 1,999 | 1,999 | bound: == 1,999 | pass |
| default | 1m_sdiffstore_big_small_ms | ms | 282.9 | 148.9 | 310.2 | 253.6 | rel: <= 307.4 (25% over 245.9, recorded 253.6 scaled by host speed 1.03x (group)) | pass |
| default | 1m_sdiffstore_big_small_reply | members | 997,903 | 997,903 | 997,903 | 997,903 | bound: == 997,903 | pass |
| default | 1m_sinter_big_small_ms | ms | 92.50 | 1.98 | 2.63 | 2.33 | rel: <= 4.26 (50% over 2.26, +2, recorded 2.33 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 46.68x >= 24.66x (60% of recorded 41.11x)<br>vs_redis: 0.75x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sinter_big_small_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sinter_small_big_ms | ms | 67.23 | 1.93 | 2.39 | 2.09 | rel: <= 4.03 (50% over 2.03, +2, recorded 2.09 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 34.85x >= 19.93x (60% of recorded 33.21x)<br>vs_redis: 0.81x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sinter_small_big_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sintercard_limit_ms | ms | 89.38 | 0.0541 | 0.076 | 0.0547 | rel: <= 2.05 (50% over 0.053, +2, recorded 0.0547 scaled by host speed 1.03x (group)) | pass |
| default | 1m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| default | 1m_sintercard_ms | ms | 91.13 | 0.207 | 0.527 | 0.184 | rel: <= 2.18 (50% over 0.179, +2, recorded 0.184 scaled by host speed 1.03x (group)) | pass |
| default | 1m_sintercard_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sinterstore_ms | ms | 90.28 | 0.324 | 0.926 | 0.3 | rel: <= 2.29 (50% over 0.291, +2, recorded 0.3 scaled by host speed 1.03x (group)) | pass |
| default | 1m_sinterstore_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 5m_big_card | members | 5,000,000 | 5,000,000 | 5,000,000 | 5,000,000 | bound: == 5,000,000 | pass |
| default | 5m_sdiff_small_big_ms | ms | 433.4 | 1.98 | 3.84 | 2.03 | rel: <= 3.97 (50% over 1.97, +2, recorded 2.03 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 218.44x >= 132.00x (60% of recorded 220.01x)<br>vs_redis: 0.52x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sdiff_small_big_reply | members | 1,998 | 1,998 | 1,998 | 1,998 | bound: == 1,998 | pass |
| default | 5m_sdiffstore_big_small_ms | ms | 1,618 | 832.3 | 1,786 | 1,424 | rel: <= 1,726 (25% over 1,381, recorded 1,424 scaled by host speed 1.03x (group)) | pass |
| default | 5m_sdiffstore_big_small_reply | members | 4,997,902 | 4,997,902 | 4,997,902 | 4,997,902 | bound: == 4,997,902 | pass |
| default | 5m_sinter_big_small_ms | ms | 519.0 | 2.05 | 3.52 | 2.22 | rel: <= 4.15 (50% over 2.15, +2, recorded 2.22 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 253.57x >= 145.00x (60% of recorded 241.66x)<br>vs_redis: 0.58x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sinter_big_small_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sinter_small_big_ms | ms | 435.2 | 1.93 | 3.38 | 2.06 | rel: <= 4 (50% over 2, +2, recorded 2.06 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 225.82x >= 130.08x (60% of recorded 216.80x)<br>vs_redis: 0.57x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sinter_small_big_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sintercard_limit_ms | ms | 517.8 | 0.0542 | 0.11 | 0.0539 | rel: <= 2.05 (50% over 0.0523, +2, recorded 0.0539 scaled by host speed 1.03x (group)) | pass |
| default | 5m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| default | 5m_sintercard_ms | ms | 514.6 | 0.243 | 1.49 | 0.223 | rel: <= 2.22 (50% over 0.216, +2, recorded 0.223 scaled by host speed 1.03x (group)) | pass |
| default | 5m_sintercard_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sinterstore_ms | ms | 517.1 | 0.553 | 2.73 | 0.476 | rel: <= 2.46 (50% over 0.461, +2, recorded 0.476 scaled by host speed 1.03x (group)) | pass |
| default | 5m_sinterstore_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| n20m | 20m_big_card | members | 20,000,000 | 20,000,000 | 20,000,000 | 20,000,000 | bound: == 20,000,000 | pass |
| n20m | 20m_sdiff_small_big_ms | ms | 2,342 | 1.96 | 4.29 | 2.01 | rel: <= 3.92 (50% over 1.92, +2, recorded 2.01 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 1194.76x >= 733.04x (60% of recorded 1221.73x)<br>vs_redis: 0.46x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sdiff_small_big_reply | members | 1,999 | 1,999 | 1,999 | 1,999 | bound: == 1,999 | pass |
| n20m | 20m_sdiffstore_big_small_ms | ms | 7,646 | 4,193 | 8,057 | 6,899 | rel: <= 8,252 (25% over 6,602, recorded 6,899 scaled by host speed 1.05x (group)) | pass |
| n20m | 20m_sdiffstore_big_small_reply | members | 19,997,903 | 19,997,903 | 19,997,903 | 19,997,903 | bound: == 19,997,903 | pass |
| n20m | 20m_sinter_big_small_ms | ms | 2,474 | 2.28 | 4.19 | 2.29 | rel: <= 4.19 (50% over 2.19, +2, recorded 2.29 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 1083.61x >= 674.97x (60% of recorded 1124.96x)<br>vs_redis: 0.55x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sinter_big_small_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sinter_small_big_ms | ms | 2,323 | 2.03 | 3.82 | 2.1 | rel: <= 4.01 (50% over 2.01, +2, recorded 2.1 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 1146.54x >= 694.18x (60% of recorded 1156.97x)<br>vs_redis: 0.53x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sinter_small_big_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sintercard_limit_ms | ms | 2,466 | 0.0607 | 0.125 | 0.0569 | rel: <= 2.05 (50% over 0.0544, +2, recorded 0.0569 scaled by host speed 1.05x (group)) | pass |
| n20m | 20m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n20m | 20m_sintercard_ms | ms | 2,458 | 0.249 | 1.81 | 0.296 | rel: <= 2.28 (50% over 0.284, +2, recorded 0.296 scaled by host speed 1.05x (group)) | pass |
| n20m | 20m_sintercard_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sinterstore_ms | ms | 2,465 | 0.443 | 2.66 | 0.381 | rel: <= 2.36 (50% over 0.364, +2, recorded 0.381 scaled by host speed 1.05x (group)) | pass |
| n20m | 20m_sinterstore_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| sunion | sunion_ms | ms | 1,319 | 1,155 | 1,298 | 1,331 | rel: <= 1,661 (25% over 1,328, recorded 1,331 scaled by host speed 1.00x (host)) | pass |
| sunion | sunion_reply | members | 1,001,999 | 1,001,999 | 1,001,999 | 1,001,999 | bound: == 1,001,999 | pass |
| sunion | sunion_worst_sadd_ms | ms | 342.8 | 0.338 | 314.4 | 0.482 | bound: <= 20.00 | pass |

## 15-brpop-many-keys

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| c1000 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000 | jobs_per_s | jobs/s | 382.8 | 1,928 | 1,534 | 1,934 | rel: >= 1,741 (10% under 1,934)<br>ratio: gain over v1.2.2 5.04x >= 3.06x (60% of recorded 5.10x)<br>vs_redis: 0.80x Redis <= 1.5x | pass<br>pass<br>pass |
| c1000 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000 | ping_max_ms | ms | 1,351 | 19.71 | 37.94 | 37.72 | rel: <= 75.44 (100% over 37.72, Redis 37.94 + 10) | pass |
| c1000 | ping_p99_ms | ms | 95.43 | 5.23 | 30.90 | 5.21 | info | info |
| c1000x1 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000x1 | jobs_per_s | jobs/s | 1,935 | 1,948 | 1,833 | 1,950 | rel: >= 1,755 (10% under 1,950) | pass |
| c1000x1 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000x1 | ping_max_ms | ms | 4.17 | 1.95 | 13.50 | 1.91 | rel: <= 23.50 (50% over 1.91, Redis 13.50 + 10) | pass |
| c1000x1 | ping_p99_ms | ms | 0.904 | 0.468 | 6.43 | 0.407 | info | info |
| c4000 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c4000 | jobs_per_s | jobs/s | 9.1 | 1,913 | 930.4 | 1,924 | rel: >= 1,732 (10% under 1,924)<br>vs_redis: 0.49x Redis <= 1.5x | pass<br>pass |
| c4000 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c4000 | ping_max_ms | ms | 10,323 | 43.17 | 242.6 | 72.41 | rel: <= 252.6 (50% over 72.41, Redis 242.6 + 10) | pass |
| c4000 | ping_p99_ms | ms | 10,323 | 6.93 | 106.6 | 4.99 | info | info |

## 16-random-sample

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100 | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100 | hlen | fields | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n100 | hrandfield_10_us | us | 61.00 | 67.79 | 60.15 | 76.54 | rel: <= 118.1 (50% over 78.71, +20, recorded 76.54 scaled by host speed 0.97x (group)) | pass |
| n100 | hrandfield_10_wv_us | us | 69.56 | 80.70 | 70.10 | 67.69 | rel: <= 104.4 (50% over 69.62, +20, recorded 67.69 scaled by host speed 0.97x (group)) | pass |
| n100 | hrandfield_1_us | us | 63.29 | 55.48 | 49.25 | 69.09 | rel: <= 106.6 (50% over 71.06, +20, recorded 69.09 scaled by host speed 0.97x (group)) | pass |
| n100 | hrandfield_m10_us | us | 59.87 | 70.85 | 58.12 | 58.77 | rel: <= 90.65 (50% over 60.44, +20, recorded 58.77 scaled by host speed 0.97x (group)) | pass |
| n100 | hrandfield_m1_us | us | 54.40 | 51.35 | 49.71 | 51.93 | rel: <= 80.11 (50% over 53.41, +20, recorded 51.93 scaled by host speed 0.97x (group)) | pass |
| n100 | hrandfield_none_us | us | 58.83 | 56.63 | 56.90 | 48.71 | rel: <= 75.15 (50% over 50.10, +20, recorded 48.71 scaled by host speed 0.97x (group)) | pass |
| n100 | zcard | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n100 | zrandmember_10_us | us | 65.19 | 71.33 | 59.98 | 59.50 | rel: <= 91.78 (50% over 61.19, +20, recorded 59.50 scaled by host speed 0.97x (group)) | pass |
| n100 | zrandmember_10_ws_us | us | 73.27 | 82.88 | 75.73 | 68.01 | rel: <= 104.9 (50% over 69.94, +20, recorded 68.01 scaled by host speed 0.97x (group)) | pass |
| n100 | zrandmember_1_us | us | 56.46 | 58.60 | 55.34 | 51.35 | rel: <= 79.22 (50% over 52.81, +20, recorded 51.35 scaled by host speed 0.97x (group)) | pass |
| n100 | zrandmember_m10_us | us | 60.74 | 70.07 | 70.56 | 58.91 | rel: <= 90.88 (50% over 60.59, +20, recorded 58.91 scaled by host speed 0.97x (group)) | pass |
| n100 | zrandmember_m1_us | us | 59.29 | 59.13 | 53.16 | 51.64 | rel: <= 79.67 (50% over 53.11, +20, recorded 51.64 scaled by host speed 0.97x (group)) | pass |
| n100 | zrandmember_none_us | us | 50.36 | 58.50 | 47.14 | 48.14 | rel: <= 74.27 (50% over 49.51, +20, recorded 48.14 scaled by host speed 0.97x (group)) | pass |
| n10k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n10k | hlen | fields | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | hrandfield_10_us | us | 70.21 | 59.85 | 72.23 | 63.16 | rel: <= 94.74 (50% over 63.16, +20, host speed 1.00x (own-capped)) | pass |
| n10k | hrandfield_10_wv_us | us | 96.18 | 67.69 | 72.07 | 75.70 | rel: <= 117.4 (50% over 78.24, +20, recorded 75.70 scaled by host speed 0.97x (group)) | pass |
| n10k | hrandfield_1_us | us | 60.06 | 51.72 | 60.77 | 69.71 | rel: <= 104.6 (50% over 69.71, +20, host speed 1.00x (own-capped)) | pass |
| n10k | hrandfield_m10_us | us | 70.27 | 58.07 | 71.18 | 79.38 | rel: <= 123.1 (50% over 82.05, +20, recorded 79.38 scaled by host speed 0.97x (group)) | pass |
| n10k | hrandfield_m1_us | us | 65.93 | 51.26 | 61.07 | 69.82 | rel: <= 108.2 (50% over 72.16, +20, recorded 69.82 scaled by host speed 0.97x (group)) | pass |
| n10k | hrandfield_none_us | us | 50.93 | 56.52 | 58.40 | 47.95 | rel: <= 71.93 (50% over 47.95, +20, host speed 1.00x (own-capped)) | pass |
| n10k | zcard | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | zrandmember_10_us | us | 109.9 | 72.56 | 73.94 | 71.55 | rel: <= 110.9 (50% over 73.95, +20, recorded 71.55 scaled by host speed 0.97x (group)) | pass |
| n10k | zrandmember_10_ws_us | us | 123.4 | 69.77 | 82.44 | 78.67 | rel: <= 122.0 (50% over 81.31, +20, recorded 78.67 scaled by host speed 0.97x (group)) | pass |
| n10k | zrandmember_1_us | us | 87.49 | 64.58 | 60.75 | 74.70 | rel: <= 115.8 (50% over 77.20, +20, recorded 74.70 scaled by host speed 0.97x (group)) | pass |
| n10k | zrandmember_m10_us | us | 110.7 | 69.51 | 71.46 | 74.28 | rel: <= 115.2 (50% over 76.77, +20, recorded 74.28 scaled by host speed 0.97x (group)) | pass |
| n10k | zrandmember_m1_us | us | 102.5 | 51.20 | 61.05 | 64.89 | rel: <= 100.6 (50% over 67.06, +20, recorded 64.89 scaled by host speed 0.97x (group)) | pass |
| n10k | zrandmember_none_us | us | 81.19 | 60.56 | 58.06 | 60.13 | rel: <= 93.23 (50% over 62.15, +20, recorded 60.13 scaled by host speed 0.97x (group)) | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | hlen | fields | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | hrandfield_10_us | us | 1,890 | 83.94 | 66.16 | 62.89 | rel: <= 169.9 (50% over 113.3, +20, recorded 62.89 scaled by host speed 0.56x (own-slower))<br>ratio: gain over v1.2.2 22.51x >= 10.01x (60% of recorded 16.68x)<br>vs_redis: 1.27x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_10_wv_us | us | 1,563 | 85.23 | 76.41 | 69.82 | rel: <= 147.4 (50% over 98.26, +20, recorded 69.82 scaled by host speed 0.71x (own-slower))<br>ratio: gain over v1.2.2 18.34x >= 9.54x (60% of recorded 15.91x)<br>vs_redis: 1.12x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_1_us | us | 1,704 | 59.00 | 51.38 | 50.94 | rel: <= 118.8 (50% over 79.17, +20, recorded 50.94 scaled by host speed 0.64x (own-slower))<br>ratio: gain over v1.2.2 28.88x >= 12.91x (60% of recorded 21.52x)<br>vs_redis: 1.15x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_m10_us | us | 716.0 | 74.74 | 66.94 | 59.96 | rel: <= 95.50 (50% over 63.67, +20, recorded 59.96 scaled by host speed 0.94x (group))<br>ratio: gain over v1.2.2 9.58x >= 7.01x (60% of recorded 11.68x)<br>vs_redis: 1.12x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_m1_us | us | 975.8 | 71.47 | 52.32 | 51.03 | rel: <= 109.0 (50% over 72.64, +20, recorded 51.03 scaled by host speed 0.70x (own-slower))<br>ratio: gain over v1.2.2 13.65x >= 8.06x (60% of recorded 13.43x)<br>vs_redis: 1.37x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_none_us | us | 56.02 | 50.26 | 47.58 | 48.56 | rel: <= 77.35 (50% over 51.56, +20, recorded 48.56 scaled by host speed 0.94x (group))<br>vs_redis: 1.06x Redis <= 2x | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zrandmember_10_us | us | 6,589 | 66.33 | 65.90 | 1,852 | rel: <= 2,951 (50% over 1,967, +20, recorded 1,852 scaled by host speed 0.94x (group))<br>ratio: gain over v1.2.2 99.34x >= 2.09x (60% of recorded 3.48x) | pass<br>pass |
| n1m | zrandmember_10_ws_us | us | 6,814 | 72.96 | 75.51 | 1,820 | rel: <= 2,899 (50% over 1,933, +20, recorded 1,820 scaled by host speed 0.94x (group))<br>ratio: gain over v1.2.2 93.39x >= 2.16x (60% of recorded 3.60x) | pass<br>pass |
| n1m | zrandmember_1_us | us | 6,777 | 63.68 | 53.10 | 995.2 | rel: <= 1,585 (50% over 1,057, +20, recorded 995.2 scaled by host speed 0.94x (group))<br>ratio: gain over v1.2.2 106.42x >= 3.96x (60% of recorded 6.59x) | pass<br>pass |
| n1m | zrandmember_m10_us | us | 5,957 | 62.69 | 65.40 | 1,803 | rel: <= 2,872 (50% over 1,915, +20, recorded 1,803 scaled by host speed 0.94x (group))<br>ratio: gain over v1.2.2 95.02x >= 1.82x (60% of recorded 3.03x) | pass<br>pass |
| n1m | zrandmember_m1_us | us | 5,778 | 51.47 | 49.74 | 1,040 | rel: <= 1,656 (50% over 1,104, +20, recorded 1,040 scaled by host speed 0.94x (group))<br>ratio: gain over v1.2.2 112.28x >= 3.23x (60% of recorded 5.38x) | pass<br>pass |
| n1m | zrandmember_none_us | us | 6,077 | 47.20 | 48.91 | 1,121 | rel: <= 1,786 (50% over 1,190, +20, recorded 1,121 scaled by host speed 0.94x (group))<br>ratio: gain over v1.2.2 128.74x >= 3.00x (60% of recorded 5.00x) | pass<br>pass |

## 17-set-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ints | bytes_per_member_10 | B | 67.58 | 14.78 | 8.76 | 14.78 | rel: <= 15.78 (5% over 14.78, +1)<br>ratio: gain over v1.2.2 4.57x >= 2.74x (60% of recorded 4.57x) | pass<br>pass |
| ints | bytes_per_member_100 | B | 47.43 | 3.51 | 2.81 | 3.51 | rel: <= 4.51 (5% over 3.51, +1)<br>ratio: gain over v1.2.2 13.53x >= 8.11x (60% of recorded 13.52x) | pass<br>pass |
| ints | bytes_per_member_1000 | B | 58.99 | 18.02 | 21.99 | 18.01 | rel: <= 19.01 (5% over 18.01, +1) | pass |
| ints | bytes_per_member_100000 | B | 46.28 | 13.77 | 28.81 | 13.77 | rel: <= 14.77 (5% over 13.77, +1) | pass |
| ints | bytes_per_member_1000000 | B | 59.65 | 17.50 | 22.08 | 17.50 | rel: <= 18.50 (5% over 17.50, +1) | pass |
| ints | bytes_per_member_3000000 | B | 47.77 | 13.68 | 35.23 | 13.68 | rel: <= 14.68 (5% over 13.68, +1) | pass |
| ints | bytes_per_member_3211264 | B | 46.20 | 13.37 | 34.26 | 13.37 | rel: <= 14.37 (5% over 13.37, +1) | pass |
| ints | bytes_per_member_3211265 | B | 46.20 | 21.18 | 34.26 | 21.18 | rel: <= 22.24 (5% over 21.18, +1) | pass |
| ints | encoding_10 | code | 1 | 1 | 1 | 1 | bound: == 1 | pass |
| ints | encoding_100 | code | 1 | 1 | 1 | 1 | bound: == 1 | pass |
| ints | encoding_1000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| ints | encoding_100000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| ints | encoding_1000000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| ints | encoding_3000000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| ints | encoding_3211264 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| ints | encoding_3211265 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| ints | load_1000000_s | s | 1.16 | 1.09 | 1.34 | 1.07 | info | info |
| ints | load_100000_s | s | 1.05 | 1.03 | 1.2 | 1.66 | info | info |
| ints | load_1000_s | s | 1.01 | 0.983 | 1.05 | 1.96 | info | info |
| ints | load_100_s | s | 0.977 | 0.914 | 0.976 | 1.22 | info | info |
| ints | load_10_s | s | 1.48 | 1.42 | 1.44 | 2.8 | info | info |
| ints | load_3000000_s | s | 3.45 | 3.28 | 4.22 | 3.18 | info | info |
| ints | load_3211264_s | s | 3.65 | 3.51 | 4.61 | 3.34 | info | info |
| ints | load_3211265_s | s | 3.63 | 3.5 | 4.52 | 3.37 | info | info |
| strings | bytes_per_member_10 | B | 75.58 | 31.79 | 24.76 | 31.78 | rel: <= 33.37 (5% over 31.78, +1)<br>ratio: gain over v1.2.2 2.38x >= 1.43x (60% of recorded 2.38x) | pass<br>pass |
| strings | bytes_per_member_100 | B | 55.43 | 20.09 | 18.49 | 20.09 | rel: <= 21.09 (5% over 20.09, +1)<br>ratio: gain over v1.2.2 2.76x >= 1.66x (60% of recorded 2.76x) | pass<br>pass |
| strings | bytes_per_member_1000 | B | 66.99 | 34.01 | 30.15 | 34.01 | rel: <= 35.71 (5% over 34.01, +1) | pass |
| strings | bytes_per_member_100000 | B | 54.28 | 29.77 | 36.80 | 29.77 | rel: <= 31.26 (5% over 29.77, +1) | pass |
| strings | bytes_per_member_1000000 | B | 67.65 | 33.50 | 30.08 | 33.50 | rel: <= 35.18 (5% over 33.50, +1) | pass |
| strings | bytes_per_member_3000000 | B | 55.77 | 29.68 | 37.90 | 29.68 | rel: <= 31.16 (5% over 29.68, +1) | pass |
| strings | bytes_per_member_3211264 | B | 54.20 | 29.37 | 36.76 | 29.35 | rel: <= 30.82 (5% over 29.35, +1) | pass |
| strings | bytes_per_member_3211265 | B | 54.20 | 37.18 | 36.76 | 37.18 | rel: <= 39.04 (5% over 37.18, +1) | pass |
| strings | encoding_10 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| strings | encoding_100 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| strings | encoding_1000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| strings | encoding_100000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| strings | encoding_1000000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| strings | encoding_3000000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| strings | encoding_3211264 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| strings | encoding_3211265 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| strings | load_1000000_s | s | 1.28 | 1.26 | 1.48 | 1.23 | info | info |
| strings | load_100000_s | s | 1.16 | 1.16 | 1.35 | 2.54 | info | info |
| strings | load_1000_s | s | 1.12 | 1.1 | 1.13 | 2.41 | info | info |
| strings | load_100_s | s | 1.11 | 1.07 | 1.41 | 2.37 | info | info |
| strings | load_10_s | s | 1.55 | 1.52 | 1.58 | 3.25 | info | info |
| strings | load_3000000_s | s | 3.8 | 3.76 | 4.62 | 3.65 | info | info |
| strings | load_3211264_s | s | 4.03 | 3.96 | 4.96 | 3.87 | info | info |
| strings | load_3211265_s | s | 4.03 | 3.95 | 4.98 | 3.84 | info | info |

## 21-list-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| packed | bytes_per_element_10 | B | 75.58 | 46.81 | 43.96 | 46.38 | rel: <= 48.70 (5% over 46.38, +1)<br>ratio: gain over v1.2.2 1.61x >= 0.98x (60% of recorded 1.63x) | pass<br>pass |
| packed | bytes_per_element_100 | B | 65.19 | 36.39 | 36.41 | 36.39 | rel: <= 38.21 (5% over 36.39, +1)<br>ratio: gain over v1.2.2 1.79x >= 1.07x (60% of recorded 1.79x) | pass<br>pass |
| packed | bytes_per_element_1000 | B | 64.12 | 34.57 | 34.61 | 34.69 | rel: <= 36.42 (5% over 34.69, +1)<br>ratio: gain over v1.2.2 1.85x >= 1.11x (60% of recorded 1.85x) | pass<br>pass |
| packed | bytes_per_element_100000 | B | 68.48 | 34.49 | 34.31 | 34.66 | rel: <= 36.39 (5% over 34.66, +1)<br>ratio: gain over v1.2.2 1.99x >= 1.19x (60% of recorded 1.98x) | pass<br>pass |
| packed | encoding_10 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| packed | encoding_100 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| packed | encoding_1000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| packed | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| packed | load_100000_s | s | 1.11 | 1.09 | 1.14 | 1.08 | info | info |
| packed | load_1000_s | s | 1.12 | 1.09 | 1.13 | 1.08 | info | info |
| packed | load_100_s | s | 1.14 | 1.09 | 1.16 | 1.09 | info | info |
| packed | load_10_s | s | 1.57 | 1.5 | 1.57 | 1.51 | info | info |
| plain | bytes_per_element_10 | B | 77.18 | 61.29 | 44.00 | 77.98 | rel: <= 81.88 (5% over 77.98, +1) | pass |
| plain | bytes_per_element_100 | B | 65.35 | 49.35 | 36.41 | 65.43 | rel: <= 68.70 (5% over 65.43, +1) | pass |
| plain | bytes_per_element_1000 | B | 64.15 | 48.15 | 34.61 | 64.16 | rel: <= 67.37 (5% over 64.16, +1) | pass |
| plain | bytes_per_element_100000 | B | 68.52 | 52.52 | 34.31 | 68.52 | rel: <= 71.95 (5% over 68.52, +1) | pass |
| plain | encoding_10 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| plain | encoding_100 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| plain | encoding_1000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| plain | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| plain | load_100000_s | s | 1.1 | 1.1 | 1.14 | 1.09 | info | info |
| plain | load_1000_s | s | 1.13 | 1.11 | 1.15 | 1.13 | info | info |
| plain | load_100_s | s | 1.23 | 1.22 | 1.26 | 1.22 | info | info |
| plain | load_10_s | s | 2.81 | 2.84 | 2.78 | 2.78 | info | info |
| queue | bullmq_200000_bytes_per_element | B | 44.98 | 8.19 | 5.03 | 8.11 | rel: <= 9.11 (5% over 8.11, +1)<br>ratio: gain over v1.2.2 5.49x >= 3.33x (60% of recorded 5.55x) | pass<br>pass |
| queue | memory_usage_bullmq_200000 | % | 11.12 | 96.93 | 96.37 | 99.95 | info | info |
| queue | memory_usage_rotated_200000 | % | 13.34 | 99.50 | 97.34 | 99.98 | info | info |
| queue | memory_usage_sawtooth_low_1000000 | % | 3.13 | 98.81 | 99.31 | 99.99 | info | info |
| queue | rotated_200000_bytes_per_element | B | 44.97 | 8.53 | 5.17 | 8.66 | rel: <= 9.66 (5% over 8.66, +1)<br>ratio: gain over v1.2.2 5.27x >= 3.12x (60% of recorded 5.19x) | pass<br>pass |
| queue | sawtooth_low_1000000_bytes_per_element | B | 191.8 | 9.09 | 5.06 | 9.32 | rel: <= 10.32 (5% over 9.32, +1)<br>ratio: gain over v1.2.2 21.09x >= 12.35x (60% of recorded 20.58x) | pass<br>pass |
| short | bytes_per_element_10 | B | 51.58 | 19.62 | 11.96 | 20.38 | rel: <= 21.40 (5% over 20.38, +1)<br>ratio: gain over v1.2.2 2.63x >= 1.52x (60% of recorded 2.53x) | pass<br>pass |
| short | bytes_per_element_100 | B | 41.19 | 10.15 | 5.69 | 10.39 | rel: <= 11.39 (5% over 10.39, +1)<br>ratio: gain over v1.2.2 4.06x >= 2.38x (60% of recorded 3.96x) | pass<br>pass |
| short | bytes_per_element_1000 | B | 40.12 | 8.55 | 5.17 | 8.69 | rel: <= 9.69 (5% over 8.69, +1)<br>ratio: gain over v1.2.2 4.69x >= 2.77x (60% of recorded 4.62x) | pass<br>pass |
| short | bytes_per_element_100000 | B | 44.48 | 8.49 | 5.04 | 8.66 | rel: <= 9.66 (5% over 8.66, +1)<br>ratio: gain over v1.2.2 5.24x >= 3.08x (60% of recorded 5.14x) | pass<br>pass |
| short | encoding_10 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| short | encoding_100 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| short | encoding_1000 | code | 5 | 5 | 2 | 5 | bound: == 5 | pass |
| short | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| short | load_100000_s | s | 1.02 | 0.991 | 1.05 | 0.987 | info | info |
| short | load_1000_s | s | 1.02 | 0.976 | 1.03 | 0.98 | info | info |
| short | load_100_s | s | 1 | 0.971 | 1.03 | 0.966 | info | info |
| short | load_10_s | s | 1.48 | 1.45 | 1.48 | 1.43 | info | info |

## 22-scan-large-count

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| t4 | dbsize | keys | 40,000 | 40,000 | 40,000 | 40,000 | bound: == 40,000 | pass |
| t4 | ping_max_ms | ms | 4.71 | 3.01 | 4.19 | 5.54 | info | info |
| t4 | ping_p99_ms | ms | 1.27 | 0.481 | 2.97 | 0.542 | rel: <= 1.54 (50% over 0.542, +1) | pass |
| t4 | scan_call_us | us | 661.5 | 144.7 | 700.9 | 144.1 | rel: <= 164.1 (25% over 131.2, +30, recorded 144.1 scaled by host speed 1.10x (group)) | pass |
| t4 | scan_calls | calls | 4 | 4 | 4 | 4 | info | info |
| t4 | scan_returned | keys | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| t4 | scan_server_us | us | 594.0 | 76.40 | 634.4 | 75.50 | rel: <= 98.78 (25% over 68.78, +30, recorded 75.50 scaled by host speed 1.10x (group))<br>ratio: gain over v1.2.2 7.77x >= 4.99x (60% of recorded 8.32x) | pass<br>pass |

## 23-pubsub-pattern-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| channel | delivered_per_s | msg/s | 1,478,819 | 1,573,580 | 1,473,973 | 1,468,950 | rel: >= 1,324,768 (10% under 1,471,965, recorded 1,468,950 scaled by host speed 1.00x (host))<br>vs_redis: 0.94x Redis <= 1.1x | pass<br>pass |
| channel | delivery_p99_ms | ms | 0.617 | 0.552 | 0.861 | 0.685 | rel: <= 1.68 (50% over 0.685, +1) | pass |
| channel | lost | messages | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| channel | published_per_s | req/s | 92,493 | 98,425 | 92,194 | 91,870 | info | info |
| pattern | delivered_per_s | msg/s | 1,228,473 | 1,564,375 | 1,392,470 | 1,467,643 | rel: >= 1,323,590 (10% under 1,470,655, recorded 1,467,643 scaled by host speed 1.00x (host))<br>vs_redis: 0.89x Redis <= 1.1x | pass<br>pass |
| pattern | delivery_p99_ms | ms | 0.831 | 0.623 | 0.912 | 0.765 | rel: <= 1.77 (50% over 0.765, +1) | pass |
| pattern | lost | messages | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| pattern | published_per_s | req/s | 75,863 | 96,962 | 86,120 | 90,840 | info | info |

## 24-snapshot-size

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| coll-default | keys | keys | 350,000 | 350,000 | 350,000 | 350,000 | info | info |
| coll-default | load_ms | ms | 1,106 | 1,004 | 508.4 | 1,004 | vs_v1_2_2: 0.91x v1.2.2 <= 1.5x | pass |
| coll-default | save_ms | ms | 801.0 | 682.7 | 896.9 | 803.0 | vs_v1_2_2: 0.85x v1.2.2 <= 2.5x | pass |
| coll-default | snapshot_mb | MB | 107.5 | 107.5 | 84.11 | 107.5 | vs_v1_2_2: 1.00x v1.2.2 <= 1.01x | pass |
| coll-yes | keys | keys | 350,000 | 350,000 | 350,000 | 350,000 | info | info |
| coll-yes | load_ms | ms | 1,105 | 1,205 | 504.3 | 1,205 | vs_v1_2_2: 1.09x v1.2.2 <= 1.5x | pass |
| coll-yes | save_ms | ms | 902.1 | 502.7 | 946.4 | 476.1 | vs_v1_2_2: 0.56x v1.2.2 <= 2.5x | pass |
| coll-yes | snapshot_mb | MB | 107.5 | 46.09 | 84.11 | 46.09 | ratio: gain over v1.2.2 2.33x >= 1.40x (60% of recorded 2.33x) | pass |
| issue-default | keys | keys | 6,000,000 | 6,000,000 | 6,000,000 | 6,000,000 | info | info |
| issue-default | load_ms | ms | 7,524 | 7,323 | 5,386 | 7,021 | vs_v1_2_2: 0.97x v1.2.2 <= 1.5x | pass |
| issue-default | save_ms | ms | 6,096 | 5,946 | 7,059 | 6,102 | vs_v1_2_2: 0.98x v1.2.2 <= 2.5x | pass |
| issue-default | snapshot_mb | MB | 1,007 | 1,007 | 213.8 | 1,007 | vs_v1_2_2: 1.00x v1.2.2 <= 1.01x | pass |
| issue-yes | keys | keys | 6,000,000 | 6,000,000 | 6,000,000 | 6,000,000 | info | info |
| issue-yes | load_ms | ms | 7,422 | 7,222 | 5,390 | 7,325 | vs_v1_2_2: 0.97x v1.2.2 <= 1.5x | pass |
| issue-yes | save_ms | ms | 6,089 | 1,349 | 7,000 | 1,375 | vs_v1_2_2: 0.22x v1.2.2 <= 2.5x | pass |
| issue-yes | snapshot_mb | MB | 1,007 | 49.47 | 213.8 | 49.47 | ratio: gain over v1.2.2 20.35x >= 12.21x (60% of recorded 20.35x)<br>vs_redis: 0.23x Redis <= 1.5x | pass<br>pass |

## 25-centrifuge-scripts-publish

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| publish | publish_8x16_per_s | calls/s | 1,420,568 | 1,521,673 | 1,239,016 | 1,554,222 | rel: >= 1,275,371 (10% under 1,417,079, recorded 1,554,222 scaled by host speed 0.91x (host))<br>vs_v1_2_2: 0.93x v1.2.2 <= 1.08x | pass<br>pass |
| publish | publish_p16_per_s | calls/s | 400,917 | 419,738 | 428,604 | 382,411 | rel: >= 313,801 (10% under 348,667, recorded 382,411 scaled by host speed 0.91x (host))<br>vs_v1_2_2: 0.96x v1.2.2 <= 1.05x | pass<br>pass |
| scripts | add_calls_per_s | calls/s | 48,075 | 67,774 | 57,925 | 50,280 | rel: >= 41,259 (10% under 45,844, recorded 50,280 scaled by host speed 0.91x (host))<br>vs_v1_2_2: 0.71x v1.2.2 <= 1.05x | pass<br>pass |
| scripts | history_calls_per_s | calls/s | 56,414 | 84,084 | 69,095 | 60,044 | rel: >= 49,271 (10% under 54,745, recorded 60,044 scaled by host speed 0.91x (host))<br>vs_v1_2_2: 0.67x v1.2.2 <= 1.05x | pass<br>pass |

## 26-vector-sets-ann

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| glove100_100k | bytes_per_vector | B | 495.8 | 546.3 | 869.0 | 546.7 | rel: <= 574.0 (5% over 546.7)<br>vs_redis: 0.63x Redis <= 1x | pass<br>pass |
| glove100_100k | ef | EF | 10.00 | 320.0 | 640.0 | 320.0 | info | info |
| glove100_100k | recall_at_10 | ratio | 1 | 0.961 | 0.97 | 0.958 | bound: >= 0.95 | pass |
| glove100_100k | rss_per_vector | B | 514.2 | 615.2 | 888.5 | 615.8 | info | info |
| glove100_100k | vadd_per_s | VADD/s | 189,930 | 7,426 | 2,258 | 6,608 | rel: >= 5,943 (10% under 6,604, recorded 6,608 scaled by host speed 1.00x (group))<br>vs_redis: 0.30x Redis <= 0.5x | pass<br>pass |
| glove100_100k | vsim_p99_ms_c1 | ms | 12.54 | 0.717 | 2.89 | 0.877 | info | info |
| glove100_100k | vsim_p99_ms_c100 | ms | 1,583 | 30.69 | 168.7 | 36.15 | info | info |
| glove100_100k | vsim_p99_ms_c16 | ms | 104.7 | 5.84 | 23.77 | 7.01 | info | info |
| glove100_100k | vsim_qps_c1 | q/s | 84.51 | 1,665 | 501.7 | 1,325 | rel: >= 992.7 (25% under 1,324, recorded 1,325 scaled by host speed 1.00x (group)) | pass |
| glove100_100k | vsim_qps_c100 | q/s | 196.2 | 4,347 | 1,231 | 3,873 | rel: >= 2,903 (25% under 3,870, recorded 3,873 scaled by host speed 1.00x (group)) | pass |
| glove100_100k | vsim_qps_c16 | q/s | 196.8 | 4,295 | 1,289 | 3,803 | rel: >= 2,850 (25% under 3,800, recorded 3,803 scaled by host speed 1.00x (group)) | pass |
| laion768_100k | bytes_per_vector | B | 3,168 | 1,252 | 1,524 | 1,251 | rel: <= 1,314 (5% over 1,251)<br>vs_redis: 0.82x Redis <= 1x | pass<br>pass |
| laion768_100k | ef | EF | 10.00 | 10.00 | 40.00 | 10.00 | info | info |
| laion768_100k | recall_at_10 | ratio | 0.998 | 0.964 | 0.951 | 0.965 | bound: >= 0.95 | pass |
| laion768_100k | rss_per_vector | B | 3,187 | 1,347 | 1,554 | 1,348 | info | info |
| laion768_100k | vadd_per_s | VADD/s | 111,970 | 5,402 | 1,716 | 4,892 | rel: >= 4,269 (10% under 4,743, recorded 4,892 scaled by host speed 0.97x (group))<br>vs_redis: 0.32x Redis <= 0.5x | pass<br>pass |
| laion768_100k | vsim_p99_ms_c1 | ms | 42.22 | 0.393 | 0.653 | 0.462 | info | info |
| laion768_100k | vsim_p99_ms_c100 | ms | 2,284 | 22.55 | 35.96 | 21.21 | info | info |
| laion768_100k | vsim_p99_ms_c16 | ms | 269.1 | 3.25 | 5.8 | 3.28 | info | info |
| laion768_100k | vsim_qps_c1 | q/s | 24.78 | 3,481 | 2,046 | 2,881 | rel: >= 2,095 (25% under 2,793, recorded 2,881 scaled by host speed 0.97x (group)) | pass |
| laion768_100k | vsim_qps_c100 | q/s | 65.63 | 9,761 | 4,810 | 8,918 | rel: >= 6,485 (25% under 8,647, recorded 8,918 scaled by host speed 0.97x (group)) | pass |
| laion768_100k | vsim_qps_c16 | q/s | 66.57 | 9,586 | 5,192 | 8,685 | rel: >= 6,316 (25% under 8,421, recorded 8,685 scaled by host speed 0.97x (group)) | pass |

## 27-ratelimit-restarted

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| t2 | checks_per_s_bg0k | checks/s | 31,078 | 31,021 | 31,557 | 31,168 | rel: >= 28,191 (10% under 31,324, recorded 31,168 scaled by host speed 1.00x (group))<br>vs_redis: 1.02x Redis <= 1.05x | pass<br>pass |
| t2 | checks_per_s_bg100k | checks/s | 27,828 | 31,789 | 31,806 | 31,399 | rel: >= 28,400 (10% under 31,556, recorded 31,399 scaled by host speed 1.00x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | checks_per_s_bg50k | checks/s | 30,799 | 31,843 | 31,915 | 31,553 | rel: >= 28,539 (10% under 31,711, recorded 31,553 scaled by host speed 1.00x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | p99_ms_bg0k | ms | 0.248 | 0.149 | 0.123 | 0.218 | rel: <= 0.718 (100% over 0.218, +0.5) | pass |
| t2 | p99_ms_bg100k | ms | 2.78 | 0.082 | 0.105 | 0.19 | rel: <= 0.69 (100% over 0.19, +0.5)<br>vs_v1_2_2: 0.03x v1.2.2 <= 0.5x | pass<br>pass |
| t2 | p99_ms_bg50k | ms | 1.03 | 0.07 | 0.074 | 0.145 | rel: <= 0.645 (100% over 0.145, +0.5)<br>vs_v1_2_2: 0.07x v1.2.2 <= 0.5x | pass<br>pass |
| t2 | set_p100_per_s | SETs/s | 973,270 | 1,455,777 | 1,130,036 | 1,374,437 | rel: >= 1,243,169 (10% under 1,381,299, recorded 1,374,437 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 1.50x >= 0.89x (60% of recorded 1.48x) | pass<br>pass |
| t2 | set_p16_per_s | SETs/s | 818,279 | 1,075,613 | 789,557 | 1,056,867 | rel: >= 955,929 (10% under 1,062,143, recorded 1,056,867 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 1.31x >= 0.83x (60% of recorded 1.39x) | pass<br>pass |

## 28-ft-hnsw

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| beside | getset_ops_beside_build | ops/s | 79,553 | 91,946 | 1,984 | 86,892 | info | info |
| beside | getset_p99_ms_beside_build | ms | 0.743 | 0.663 | 22.91 | 0.655 | rel: <= 1.16 (50% over 0.655, +0.5)<br>vs_v1_2_2: 0.89x v1.2.2 <= 2x | pass<br>pass |
| beside | ingest_docs_per_s_beside | docs/s | 906.3 | 1,066 | 1,595 | 1,089 | info | info |
| beside | knn_p50_ms_beside_ingest | ms | 0.83 | 0.707 | 21.96 | 0.708 | rel: <= 0.92 (30% over 0.708, +0.2)<br>vs_v1_2_2: 0.85x v1.2.2 <= 2x | pass<br>pass |
| pipeline-n3 | acked_docs_per_s | docs/s | 1,481 | 4,927 | 4,173 | 4,163 | info | info |
| pipeline-n3 | build_docs_per_s | docs/s | 1,481 | 4,874 | 3,979 | 4,124 | rel: >= 3,469 (10% under 3,855, recorded 4,124 scaled by host speed 0.93x (group))<br>ratio: gain over v1.2.2 3.29x >= 1.53x (60% of recorded 2.55x)<br>vs_redis: 0.82x Redis <= 1.5x | pass<br>pass<br>pass |
| pipeline-n3 | knn_p99_ms_ef100 | ms | 0.6 | 0.579 | 0.728 | 0.71 | info | info |
| pipeline-n3 | knn_qps_ef100 | q/s | 1,928 | 2,126 | 1,644 | 2,005 | rel: >= 1,686 (10% under 1,874, recorded 2,005 scaled by host speed 0.93x (group)) | pass |
| pipeline-n3 | knn_recall_at_10 | ratio | 0.522 | 0.517 | 0.469 | 0.514 | rel: >= 0.504 (2% under 0.514) | pass |
| pipeline-n3 | rss_per_doc | B | 4,174 | 4,015 | 4,358 | 4,180 | rel: <= 4,389 (5% over 4,180) | pass |
| pipeline | acked_docs_per_s | docs/s | 1,451 | 1,728 | 4,151 | 1,629 | info | info |
| pipeline | build_docs_per_s | docs/s | 1,450 | 1,728 | 3,959 | 1,629 | rel: >= 1,306 (10% under 1,451, recorded 1,629 scaled by host speed 0.89x (group))<br>vs_v1_2_2: 0.84x v1.2.2 <= 1.05x | pass<br>pass |
| pipeline | knn_p99_ms_ef100 | ms | 0.63 | 0.552 | 0.738 | 0.68 | info | info |
| pipeline | knn_qps_ef100 | q/s | 1,848 | 2,160 | 1,613 | 2,094 | rel: >= 1,679 (10% under 1,866, recorded 2,094 scaled by host speed 0.89x (group)) | pass |
| pipeline | knn_recall_at_10 | ratio | 0.519 | 0.525 | 0.462 | 0.517 | rel: >= 0.506 (2% under 0.517) | pass |
| pipeline | rss_per_doc | B | 4,178 | 3,981 | 4,522 | 4,128 | rel: <= 4,334 (5% over 4,128) | pass |

## 29-unpipelined-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio1 | get_client_cpus | cpus | 1.5 | 1.45 | - | - | info | info |
| tokio1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | get_per_s | req/s | 113,097 | 112,692 | - | - | vs_v1_2_2: 1.00x v1.2.2 <= 1.05x | pass |
| tokio1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | incr_client_cpus | cpus | 1.46 | 1.41 | - | - | info | info |
| tokio1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | incr_per_s | req/s | 110,639 | 111,467 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| tokio1 | incr_server_cpus | cpus | 1 | 0.998 | - | - | info | info |
| tokio1 | pttl_client_cpus | cpus | 1.51 | 1.45 | - | - | info | info |
| tokio1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | pttl_per_s | req/s | 115,264 | 115,490 | - | - | vs_v1_2_2: 1.00x v1.2.2 <= 1.05x | pass |
| tokio1 | pttl_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | publish_client_cpus | cpus | 1.5 | 1.45 | - | - | info | info |
| tokio1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | publish_per_s | req/s | 115,541 | 117,307 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| tokio1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | set_client_cpus | cpus | 1.44 | 1.42 | - | - | info | info |
| tokio1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | set_per_s | req/s | 111,361 | 110,773 | - | - | vs_v1_2_2: 1.01x v1.2.2 <= 1.05x | pass |
| tokio1 | set_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio2 | get_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | get_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | get_per_s | req/s | 182,222 | 184,668 | - | - | info | info |
| tokio2 | get_server_cpus | cpus | 1.84 | 1.84 | - | - | info | info |
| tokio2 | incr_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | incr_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | incr_per_s | req/s | 183,920 | 185,530 | - | - | info | info |
| tokio2 | incr_server_cpus | cpus | 1.85 | 1.85 | - | - | info | info |
| tokio2 | pttl_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | pttl_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | pttl_per_s | req/s | 185,463 | 185,842 | - | - | info | info |
| tokio2 | pttl_server_cpus | cpus | 1.84 | 1.84 | - | - | info | info |
| tokio2 | publish_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | publish_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | publish_per_s | req/s | 185,278 | 185,475 | - | - | info | info |
| tokio2 | publish_server_cpus | cpus | 1.83 | 1.83 | - | - | info | info |
| tokio2 | set_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | set_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | set_per_s | req/s | 183,535 | 184,797 | - | - | info | info |
| tokio2 | set_server_cpus | cpus | 1.86 | 1.86 | - | - | info | info |
| uring1 | get_client_cpus | cpus | 1.43 | 1.44 | - | - | info | info |
| uring1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | get_per_s | req/s | 139,442 | 137,899 | - | - | vs_v1_2_2: 1.01x v1.2.2 <= 1.05x | pass |
| uring1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | incr_client_cpus | cpus | 1.4 | 1.43 | - | - | info | info |
| uring1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | incr_per_s | req/s | 140,408 | 139,046 | - | - | vs_v1_2_2: 1.01x v1.2.2 <= 1.05x | pass |
| uring1 | incr_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | pttl_client_cpus | cpus | 1.46 | 1.45 | - | - | info | info |
| uring1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | pttl_per_s | req/s | 140,860 | 141,852 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| uring1 | pttl_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | publish_client_cpus | cpus | 1.48 | 1.48 | - | - | info | info |
| uring1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | publish_per_s | req/s | 143,317 | 146,475 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | set_client_cpus | cpus | 1.4 | 1.43 | - | - | info | info |
| uring1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | set_per_s | req/s | 138,008 | 137,665 | - | - | vs_v1_2_2: 1.00x v1.2.2 <= 1.05x | pass |
| uring1 | set_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring2 | get_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | get_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | get_per_s | req/s | 158,674 | 178,734 | - | - | info | info |
| uring2 | get_server_cpus | cpus | 1.94 | 1.95 | - | - | info | info |
| uring2 | incr_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | incr_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | incr_per_s | req/s | 161,614 | 180,866 | - | - | info | info |
| uring2 | incr_server_cpus | cpus | 1.95 | 1.97 | - | - | info | info |
| uring2 | pttl_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | pttl_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | pttl_per_s | req/s | 161,916 | 179,292 | - | - | info | info |
| uring2 | pttl_server_cpus | cpus | 1.94 | 1.95 | - | - | info | info |
| uring2 | publish_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | publish_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | publish_per_s | req/s | 162,028 | 180,511 | - | - | info | info |
| uring2 | publish_server_cpus | cpus | 1.93 | 1.93 | - | - | info | info |
| uring2 | set_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | set_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | set_per_s | req/s | 158,699 | 177,298 | - | - | info | info |
| uring2 | set_server_cpus | cpus | 1.95 | 1.96 | - | - | info | info |

## 30-script-call-cost

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| scripts | lock_calls_per_s | calls/s | 93,551 | 99,891 | 119,949 | 111,013 | rel: >= 90,854 (10% under 100,949, recorded 111,013 scaled by host speed 0.91x (group)) | pass |
| scripts | lock_cpu_us_per_call | us | 10.70 | 10.02 | 8.34 | 9.01 | rel: <= 10.90 (10% over 9.9, recorded 9.01 scaled by host speed 0.91x (group))<br>vs_v1_2_2: 0.94x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | lock_tag_calls_per_s | calls/s | 95,578 | 100,499 | 117,736 | 106,473 | rel: >= 87,138 (10% under 96,820, recorded 106,473 scaled by host speed 0.91x (group)) | pass |
| scripts | lock_tag_cpu_us_per_call | us | 10.46 | 9.96 | 8.48 | 9.4 | rel: <= 11.37 (10% over 10.34, recorded 9.4 scaled by host speed 0.91x (group))<br>vs_v1_2_2: 0.95x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | return1_calls_per_s | calls/s | 116,099 | 124,317 | 141,320 | 125,187 | rel: >= 102,454 (10% under 113,837, recorded 125,187 scaled by host speed 0.91x (group)) | pass |
| scripts | return1_cpu_us_per_call | us | 8.64 | 8.05 | 7.07 | 8 | rel: <= 9.67 (10% over 8.79, recorded 8 scaled by host speed 0.91x (group))<br>vs_v1_2_2: 0.93x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | return1_tag_calls_per_s | calls/s | 107,294 | 124,847 | 143,439 | 116,000 | rel: >= 94,935 (10% under 105,484, recorded 116,000 scaled by host speed 0.91x (group)) | pass |
| scripts | return1_tag_cpu_us_per_call | us | 9.35 | 8.03 | 6.97 | 8.65 | rel: <= 10.47 (10% over 9.51, recorded 8.65 scaled by host speed 0.91x (group))<br>vs_v1_2_2: 0.86x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | tyk_calls_per_s | calls/s | 57,697 | 66,273 | 72,083 | 79,574 | rel: >= 65,124 (10% under 72,360, recorded 79,574 scaled by host speed 0.91x (group)) | pass |
| scripts | tyk_cpu_us_per_call | us | 17.35 | 15.13 | 13.87 | 12.60 | rel: <= 15.24 (10% over 13.85, recorded 12.60 scaled by host speed 0.91x (group))<br>vs_v1_2_2: 0.87x v1.2.2 <= 0.93x | pass<br>pass |
| scripts | tyk_tag_calls_per_s | calls/s | 55,533 | 63,820 | 79,831 | 74,439 | rel: >= 60,922 (10% under 67,691, recorded 74,439 scaled by host speed 0.91x (group)) | pass |
| scripts | tyk_tag_cpu_us_per_call | us | 18.00 | 15.71 | 12.51 | 13.47 | rel: <= 16.29 (10% over 14.81, recorded 13.47 scaled by host speed 0.91x (group))<br>vs_v1_2_2: 0.87x v1.2.2 <= 0.93x | pass<br>pass |

## 32-default-threads

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| shared | default_threads | threads | 2 | 2 | - | 2 | info | info |
| shared | get_c50_rps_best | req/s | 118,487 | 130,483 | - | 118,506 | info | info |
| shared | get_c50_rps_best_threads | threads | 1 | 1 | - | 1 | info | info |
| shared | get_c50_rps_default | req/s | 106,436 | 111,798 | - | 103,748 | info | info |
| shared | get_c50_rps_default_vs_best | ratio | 0.898 | 0.857 | - | 0.875 | info | info |
| shared | pubsub_lost | messages | 0 | 0 | - | 0 | bound: == 0 | pass |
| shared | pubsub_per_s_best | msg/s | 1,299,304 | 1,554,093 | - | 1,441,490 | info | info |
| shared | pubsub_per_s_best_threads | threads | 2 | 2 | - | 2 | info | info |
| shared | pubsub_per_s_default | msg/s | 1,320,749 | 1,543,758 | - | 1,513,947 | info | info |
| shared | pubsub_per_s_default_vs_best | ratio | 1.02 | 0.993 | - | 1.05 | info | info |
| shared | set_p16_rps_best | req/s | 1,295,357 | 1,234,920 | - | 1,078,546 | info | info |
| shared | set_p16_rps_best_threads | threads | 2 | 2 | - | 1 | info | info |
| shared | set_p16_rps_default | req/s | 1,250,950 | 1,331,839 | - | 1,298,379 | info | info |
| shared | set_p16_rps_default_vs_best | ratio | 0.966 | 1.08 | - | 1.2 | info | info |
| shared | xadd5_rps_best | req/s | 442,807 | 590,105 | - | 597,641 | info | info |
| shared | xadd5_rps_best_threads | threads | 1 | 1 | - | 1 | info | info |
| shared | xadd5_rps_default | req/s | 324,798 | 544,515 | - | 559,162 | info | info |
| shared | xadd5_rps_default_vs_best | ratio | 0.734 | 0.923 | - | 0.936 | info | info |

## 33-ft-aggregate-groupby

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| docs2m | avg_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | avg_ms | ms | 3,612 | 1,091 | - | 1,033 | rel: <= 1,150 (10% over 1,046, recorded 1,033 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 3.31x >= 2.08x (60% of recorded 3.47x) | pass<br>pass |
| docs2m | bytes_per_doc | B | 1,366 | 614.1 | - | 640.9 | info | info |
| docs2m | count_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | count_ms | ms | 3,233 | 954.2 | - | 913.2 | rel: <= 1,018 (10% over 925.0, recorded 913.2 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 3.39x >= 2.09x (60% of recorded 3.48x) | pass<br>pass |
| docs2m | filtered_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | filtered_ms | ms | 1,182 | 349.3 | - | 358.1 | rel: <= 399.0 (10% over 362.7, recorded 358.1 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 3.38x >= 1.99x (60% of recorded 3.31x) | pass<br>pass |
| docs2m | load_s | s | 34.50 | 32.95 | - | 31.57 | info | info |
| docs2m | postings_ids_mib | MiB | 188.9 | 146.1 | - | 122.4 | info | info |
| docs2m | postings_numeric_mib | MiB | 94.04 | 94.04 | - | 94.04 | info | info |
| docs2m | postings_tag_mib | MiB | 282.5 | 214.6 | - | 198.6 | info | info |
| docs2m | rss_loaded_mib | MiB | 3,250 | 1,367 | - | 1,488 | rel: <= 1,563 (5% over 1,488)<br>ratio: gain over v1.2.2 2.38x >= 1.31x (60% of recorded 2.18x) | pass<br>pass |
| docs2m | rss_peak_load_mib | MiB | 3,309 | 1,438 | - | 1,509 | info | info |
| docs2m | rss_peak_mib | MiB | 4,803 | 1,451 | - | 1,543 | rel: <= 1,697 (10% over 1,543)<br>ratio: gain over v1.2.2 3.31x >= 1.86x (60% of recorded 3.10x) | pass<br>pass |
| docs2m | text_docs_mib | MiB | 54.89 | 54.89 | - | 54.89 | info | info |
| docs2m | text_postings_mib | MiB | 335.9 | 0.25 | - | 0.25 | info | info |
| docs2m | text_terms_mib | MiB | 125.8 | 173.8 | - | 157.8 | info | info |
| docs2m | used_memory_mib | MiB | 2,607 | 1,173 | - | 1,224 | rel: <= 1,285 (5% over 1,224)<br>ratio: gain over v1.2.2 2.22x >= 1.28x (60% of recorded 2.13x) | pass<br>pass |

## 35-tokio-pipelined-reads

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | set_1k_p16_per_s | req/s | 288,526 | 562,712 | - | 587,037 | rel: >= 530,003 (10% under 588,892, recorded 587,037 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 1.95x >= 1.22x (60% of recorded 2.04x) | pass<br>pass |
| tokio | set_4k_p32_per_s | req/s | 99,741 | 250,028 | - | 235,149 | rel: >= 212,303 (10% under 235,892, recorded 235,149 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 2.51x >= 1.47x (60% of recorded 2.44x) | pass<br>pass |
| tokio | small_rcvbuf_pipeline_ok | flag | 0 | 1 | - | 1 | bound: >= 1 | pass |
| tokio | small_rcvbuf_pipeline_s | s | 20.01 | 0.136 | - | 0.133 | info | info |

## 37-zrandmember-by-count

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | c1000_srv_us | us | 411.2 | 149.1 | 507.9 | 86.93 | rel: <= 175.6 (100% over 87.78, +3, recorded 86.93 scaled by host speed 0.99x (group))<br>vs_redis: 0.29x Redis <= 3x | pass<br>pass |
| n100k | c1000_us | us | 1,214 | 973.6 | 1,344 | 788.9 | rel: <= 1,195 (50% over 796.6, +20, recorded 788.9 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 1.25x >= 0.84x (60% of recorded 1.40x) | pass<br>pass |
| n100k | c1000_ws_srv_us | us | 555.4 | 166.0 | 574.2 | 131.9 | rel: <= 266.4 (100% over 133.2, +3, recorded 131.9 scaled by host speed 0.99x (group))<br>vs_redis: 0.29x Redis <= 3x | pass<br>pass |
| n100k | c1000_ws_us | us | 2,139 | 1,748 | 2,173 | 1,469 | rel: <= 2,226 (50% over 1,484, +20, recorded 1,469 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 1.22x >= 0.79x (60% of recorded 1.32x) | pass<br>pass |
| n100k | c10_srv_us | us | 252.8 | 1.93 | 6.37 | 1.29 | rel: <= 4.3 (100% over 1.3, +3, recorded 1.29 scaled by host speed 0.99x (group))<br>vs_redis: 0.30x Redis <= 3x | pass<br>pass |
| n100k | c10_us | us | 326.2 | 63.66 | 63.26 | 56.75 | rel: <= 85.96 (50% over 57.30, +20, recorded 56.75 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 5.12x >= 3.51x (60% of recorded 5.84x) | pass<br>pass |
| n100k | c10_ws_srv_us | us | 258.2 | 2.13 | 6.77 | 2.03 | rel: <= 5.05 (100% over 2.05, +3, recorded 2.03 scaled by host speed 0.99x (group))<br>vs_redis: 0.31x Redis <= 3x | pass<br>pass |
| n100k | c10_ws_us | us | 335.0 | 71.85 | 73.61 | 64.86 | rel: <= 98.24 (50% over 65.49, +20, recorded 64.86 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 4.66x >= 3.14x (60% of recorded 5.23x) | pass<br>pass |
| n100k | c1_srv_us | us | 257.9 | 1 | 1.44 | 0.487 | rel: <= 3.49 (100% over 0.491, +3, recorded 0.487 scaled by host speed 0.99x (group)) | pass |
| n100k | c1_us | us | 357.8 | 56.13 | 62.30 | 49.31 | rel: <= 74.69 (50% over 49.79, +20, recorded 49.31 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 6.37x >= 3.91x (60% of recorded 6.52x) | pass<br>pass |
| n100k | c1_ws_srv_us | us | 258.0 | 0.923 | 0.93 | 1 | rel: <= 4.01 (100% over 1.01, +3, recorded 1 scaled by host speed 0.99x (group)) | pass |
| n100k | c1_ws_us | us | 359.6 | 57.81 | 52.08 | 56.31 | rel: <= 85.29 (50% over 56.86, +20, recorded 56.31 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 6.22x >= 3.45x (60% of recorded 5.75x) | pass<br>pass |
| n100k | m1000_srv_us | us | 389.0 | 137.8 | 386.7 | 128.4 | rel: <= 259.3 (100% over 129.6, +3, recorded 128.4 scaled by host speed 0.99x (group))<br>vs_redis: 0.36x Redis <= 3x | pass<br>pass |
| n100k | m1000_us | us | 1,197 | 958.4 | 1,207 | 833.2 | rel: <= 1,262 (50% over 841.4, +20, recorded 833.2 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 1.25x >= 0.76x (60% of recorded 1.27x) | pass<br>pass |
| n100k | m1000_ws_srv_us | us | 587.6 | 217.6 | 458.8 | 207.8 | rel: <= 419.6 (100% over 209.8, +3, recorded 207.8 scaled by host speed 0.99x (group))<br>vs_redis: 0.47x Redis <= 3x | pass<br>pass |
| n100k | m1000_ws_us | us | 2,177 | 1,808 | 2,049 | 1,547 | rel: <= 2,343 (50% over 1,562, +20, recorded 1,547 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 1.20x >= 0.73x (60% of recorded 1.21x) | pass<br>pass |
| n100k | m10_srv_us | us | 229.1 | 1.72 | 5.23 | 2.33 | rel: <= 5.36 (100% over 2.36, +3, recorded 2.33 scaled by host speed 0.99x (group))<br>vs_redis: 0.33x Redis <= 3x | pass<br>pass |
| n100k | m10_us | us | 336.2 | 59.98 | 62.46 | 60.31 | rel: <= 91.35 (50% over 60.90, +20, recorded 60.31 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 5.60x >= 3.01x (60% of recorded 5.02x) | pass<br>pass |
| n100k | m10_ws_srv_us | us | 232.6 | 2.56 | 5.53 | 2.84 | rel: <= 5.86 (100% over 2.86, +3, recorded 2.84 scaled by host speed 0.99x (group))<br>vs_redis: 0.46x Redis <= 3x | pass<br>pass |
| n100k | m10_ws_us | us | 348.4 | 70.67 | 71.04 | 68.73 | rel: <= 104.1 (50% over 69.40, +20, recorded 68.73 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 4.93x >= 2.68x (60% of recorded 4.47x) | pass<br>pass |
| n100k | none_srv_us | us | 222.3 | 1.11 | 1.68 | 0.06 | rel: <= 3.06 (100% over 0.0606, +3, recorded 0.06 scaled by host speed 0.99x (group)) | pass |
| n100k | none_us | us | 278.6 | 68.32 | 50.53 | 46.79 | rel: <= 70.87 (50% over 47.25, +20, recorded 46.79 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 4.08x >= 3.70x (60% of recorded 6.16x) | pass<br>pass |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n1k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1k | c1000_srv_us | us | 72.77 | 21.14 | 42.59 | 14.76 | rel: <= 30.34 (100% over 15.17, +3, recorded 14.76 scaled by host speed 0.97x (group)) | pass |
| n1k | c1000_us | us | 892.4 | 826.8 | 853.5 | 700.2 | rel: <= 1,080 (50% over 719.7, +20, recorded 700.2 scaled by host speed 0.97x (group)) | pass |
| n1k | c1000_ws_srv_us | us | 153.6 | 37.77 | 70.45 | 26.08 | rel: <= 53.62 (100% over 26.81, +3, recorded 26.08 scaled by host speed 0.97x (group)) | pass |
| n1k | c1000_ws_us | us | 1,737 | 1,611 | 1,623 | 1,338 | rel: <= 2,063 (50% over 1,375, +20, recorded 1,338 scaled by host speed 0.97x (group)) | pass |
| n1k | c10_srv_us | us | 3.06 | 0.982 | 4.36 | 1.01 | rel: <= 4.04 (100% over 1.04, +3, recorded 1.01 scaled by host speed 0.97x (group)) | pass |
| n1k | c10_us | us | 60.81 | 60.35 | 71.85 | 55.14 | rel: <= 85.01 (50% over 56.68, +20, recorded 55.14 scaled by host speed 0.97x (group)) | pass |
| n1k | c10_ws_srv_us | us | 6.19 | 2.26 | 3.37 | 1.14 | rel: <= 4.75 (100% over 1.75, +3, recorded 1.14 scaled by host speed 0.65x (own-slower)) | pass |
| n1k | c10_ws_us | us | 85.71 | 71.91 | 67.93 | 62.99 | rel: <= 97.12 (50% over 64.75, +20, recorded 62.99 scaled by host speed 0.97x (group)) | pass |
| n1k | c1_srv_us | us | 2.15 | 0.027 | 1.16 | 0.09 | rel: <= 3.09 (100% over 0.0925, +3, recorded 0.09 scaled by host speed 0.97x (group)) | pass |
| n1k | c1_us | us | 53.19 | 50.78 | 61.35 | 48.83 | rel: <= 75.30 (50% over 50.20, +20, recorded 48.83 scaled by host speed 0.97x (group)) | pass |
| n1k | c1_ws_srv_us | us | 2.39 | 0.035 | 0.922 | 0.171 | rel: <= 3.18 (100% over 0.176, +3, recorded 0.171 scaled by host speed 0.97x (group)) | pass |
| n1k | c1_ws_us | us | 54.60 | 51.33 | 54.98 | 50.56 | rel: <= 77.96 (50% over 51.97, +20, recorded 50.56 scaled by host speed 0.97x (group)) | pass |
| n1k | m1000_srv_us | us | 87.68 | 71.57 | 147.8 | 66.41 | rel: <= 136.5 (100% over 68.27, +3, recorded 66.41 scaled by host speed 0.97x (group)) | pass |
| n1k | m1000_us | us | 909.7 | 884.7 | 949.3 | 743.9 | rel: <= 1,147 (50% over 764.7, +20, recorded 743.9 scaled by host speed 0.97x (group)) | pass |
| n1k | m1000_ws_srv_us | us | 157.3 | 72.80 | 171.6 | 78.68 | rel: <= 161.8 (100% over 80.88, +3, recorded 78.68 scaled by host speed 0.97x (group)) | pass |
| n1k | m1000_ws_us | us | 1,727 | 1,639 | 1,745 | 1,390 | rel: <= 2,144 (50% over 1,429, +20, recorded 1,390 scaled by host speed 0.97x (group)) | pass |
| n1k | m10_srv_us | us | 3.11 | 0.199 | 1.89 | 0.985 | rel: <= 4.01 (100% over 1.01, +3, recorded 0.985 scaled by host speed 0.97x (group)) | pass |
| n1k | m10_us | us | 63.21 | 56.17 | 56.83 | 55.36 | rel: <= 85.35 (50% over 56.90, +20, recorded 55.36 scaled by host speed 0.97x (group)) | pass |
| n1k | m10_ws_srv_us | us | 4.14 | 0.941 | 3.16 | 1.01 | rel: <= 4.04 (100% over 1.04, +3, recorded 1.01 scaled by host speed 0.97x (group)) | pass |
| n1k | m10_ws_us | us | 72.23 | 66.22 | 77.63 | 62.61 | rel: <= 96.55 (50% over 64.36, +20, recorded 62.61 scaled by host speed 0.97x (group)) | pass |
| n1k | none_srv_us | us | 2.02 | 0.922 | 1.03 | 0.011 | rel: <= 3.01 (100% over 0.0113, +3, recorded 0.011 scaled by host speed 0.97x (group)) | pass |
| n1k | none_us | us | 50.90 | 59.67 | 58.25 | 47.30 | rel: <= 72.94 (50% over 48.63, +20, recorded 47.30 scaled by host speed 0.97x (group)) | pass |
| n1k | zcard | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | c1000_srv_us | us | 6,864 | 168.9 | 680.1 | 158.9 | rel: <= 393.5 (100% over 196.8, +3, recorded 158.9 scaled by host speed 0.81x (group))<br>vs_redis: 0.25x Redis <= 3x | pass<br>pass |
| n1m | c1000_us | us | 7,994 | 986.0 | 1,579 | 858.4 | rel: <= 1,594 (50% over 1,063, +20, recorded 858.4 scaled by host speed 0.81x (group))<br>ratio: gain over v1.2.2 8.11x >= 4.50x (60% of recorded 7.50x) | pass<br>pass |
| n1m | c1000_ws_srv_us | us | 7,252 | 193.4 | 715.9 | 215.7 | rel: <= 534.0 (100% over 267.0, +3, recorded 215.7 scaled by host speed 0.81x (group))<br>vs_redis: 0.27x Redis <= 3x | pass<br>pass |
| n1m | c1000_ws_us | us | 9,284 | 1,759 | 2,369 | 1,548 | rel: <= 2,874 (50% over 1,916, +20, recorded 1,548 scaled by host speed 0.81x (group))<br>ratio: gain over v1.2.2 5.28x >= 3.22x (60% of recorded 5.37x) | pass<br>pass |
| n1m | c10_srv_us | us | 6,564 | 3.38 | 7.91 | 3.18 | rel: <= 7.87 (100% over 3.94, +3, recorded 3.18 scaled by host speed 0.81x (group))<br>vs_redis: 0.43x Redis <= 3x | pass<br>pass |
| n1m | c10_us | us | 6,717 | 74.09 | 64.05 | 66.32 | rel: <= 123.1 (50% over 82.10, +20, recorded 66.32 scaled by host speed 0.81x (group))<br>ratio: gain over v1.2.2 90.65x >= 48.90x (60% of recorded 81.50x) | pass<br>pass |
| n1m | c10_ws_srv_us | us | 6,541 | 3.63 | 7.89 | 3.94 | rel: <= 9.75 (100% over 4.88, +3, recorded 3.94 scaled by host speed 0.81x (group))<br>vs_redis: 0.46x Redis <= 3x | pass<br>pass |
| n1m | c10_ws_us | us | 6,708 | 82.72 | 73.21 | 73.77 | rel: <= 137.0 (50% over 91.32, +20, recorded 73.77 scaled by host speed 0.81x (group))<br>ratio: gain over v1.2.2 81.09x >= 46.62x (60% of recorded 77.70x) | pass<br>pass |
| n1m | c1_srv_us | us | 6,500 | 1.37 | 1.03 | 1.11 | rel: <= 4.37 (100% over 1.37, +3, recorded 1.11 scaled by host speed 0.81x (group)) | pass |
| n1m | c1_us | us | 6,642 | 64.81 | 50.08 | 56.75 | rel: <= 105.4 (50% over 70.25, +20, recorded 56.75 scaled by host speed 0.81x (group))<br>ratio: gain over v1.2.2 102.48x >= 55.26x (60% of recorded 92.10x) | pass<br>pass |
| n1m | c1_ws_srv_us | us | 6,488 | 1.43 | 1.11 | 1.43 | rel: <= 4.77 (100% over 1.77, +3, recorded 1.43 scaled by host speed 0.81x (group)) | pass |
| n1m | c1_ws_us | us | 6,687 | 66.13 | 53.00 | 61.75 | rel: <= 114.7 (50% over 76.44, +20, recorded 61.75 scaled by host speed 0.81x (group))<br>ratio: gain over v1.2.2 101.13x >= 52.69x (60% of recorded 87.81x) | pass<br>pass |
| n1m | m1000_srv_us | us | 6,143 | 165.3 | 577.1 | 242.6 | rel: <= 600.6 (100% over 300.3, +3, recorded 242.6 scaled by host speed 0.81x (group))<br>vs_redis: 0.29x Redis <= 3x | pass<br>pass |
| n1m | m1000_us | us | 7,245 | 982.1 | 1,408 | 943.7 | rel: <= 1,752 (50% over 1,168, +20, recorded 943.7 scaled by host speed 0.81x (group))<br>ratio: gain over v1.2.2 7.38x >= 3.71x (60% of recorded 6.18x) | pass<br>pass |
| n1m | m1000_ws_srv_us | us | 6,412 | 259.1 | 625.0 | 327.5 | rel: <= 810.8 (100% over 405.4, +3, recorded 327.5 scaled by host speed 0.81x (group))<br>vs_redis: 0.41x Redis <= 3x | pass<br>pass |
| n1m | m1000_ws_us | us | 8,439 | 1,813 | 2,283 | 1,640 | rel: <= 3,045 (50% over 2,030, +20, recorded 1,640 scaled by host speed 0.81x (group))<br>ratio: gain over v1.2.2 4.65x >= 2.60x (60% of recorded 4.34x) | pass<br>pass |
| n1m | m10_srv_us | us | 5,831 | 2.02 | 6.57 | 3.15 | rel: <= 7.79 (100% over 3.9, +3, recorded 3.15 scaled by host speed 0.81x (group))<br>vs_redis: 0.31x Redis <= 3x | pass<br>pass |
| n1m | m10_us | us | 5,981 | 60.77 | 63.30 | 58.31 | rel: <= 108.3 (50% over 72.19, +20, recorded 58.31 scaled by host speed 0.81x (group))<br>ratio: gain over v1.2.2 98.42x >= 47.87x (60% of recorded 79.78x) | pass<br>pass |
| n1m | m10_ws_srv_us | us | 5,714 | 2.78 | 6.93 | 5.7 | rel: <= 14.11 (100% over 7.06, +3, recorded 5.7 scaled by host speed 0.81x (group))<br>vs_redis: 0.40x Redis <= 3x | pass<br>pass |
| n1m | m10_ws_us | us | 5,874 | 70.69 | 72.23 | 83.89 | rel: <= 155.8 (50% over 103.9, +20, recorded 83.89 scaled by host speed 0.81x (group))<br>ratio: gain over v1.2.2 83.10x >= 31.93x (60% of recorded 53.22x) | pass<br>pass |
| n1m | none_srv_us | us | 5,760 | 1.03 | 1.02 | 1.02 | rel: <= 4.26 (100% over 1.26, +3, recorded 1.02 scaled by host speed 0.81x (group)) | pass |
| n1m | none_us | us | 5,893 | 61.68 | 47.32 | 54.67 | rel: <= 101.5 (50% over 67.68, +20, recorded 54.67 scaled by host speed 0.81x (group))<br>ratio: gain over v1.2.2 95.53x >= 51.78x (60% of recorded 86.30x) | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |

## 45-json-embedding-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| flat | bytes_per_doc | B | 118,385 | 13,686 | 27,651 | 13,540 | rel: <= 14,217 (5% over 13,540)<br>ratio: gain over v1.2.2 8.65x >= 5.25x (60% of recorded 8.74x)<br>vs_redis: 0.49x Redis <= 1x | pass<br>pass<br>pass |
| flat | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| flat | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| flat | knn_hits | docs | 10.00 | 10.00 | 10.00 | 10.00 | bound: == 10.00 | pass |
| flat | load_s | s | 4.63 | 4.37 | 4.51 | 4.56 | info | info |
| flat | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| flat | peak_per_doc | B | 118,387 | 13,693 | 27,668 | 13,542 | info | info |
| flat | rss_per_doc | B | 119,031 | 14,166 | 23,564 | 14,103 | info | info |
| hnsw | bytes_per_doc | B | 118,800 | 13,993 | 27,968 | 13,954 | rel: <= 14,652 (5% over 13,954)<br>ratio: gain over v1.2.2 8.49x >= 5.11x (60% of recorded 8.51x)<br>vs_redis: 0.50x Redis <= 1x | pass<br>pass<br>pass |
| hnsw | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| hnsw | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| hnsw | knn_hits | docs | 10.00 | 10.00 | 10.00 | 10.00 | bound: == 10.00 | pass |
| hnsw | load_s | s | 9.34 | 8.83 | 6.02 | 8.36 | info | info |
| hnsw | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| hnsw | peak_per_doc | B | 118,802 | 14,000 | 29,505 | 13,956 | info | info |
| hnsw | rss_per_doc | B | 119,406 | 14,538 | 24,533 | 14,502 | info | info |
| plain | bytes_per_doc | B | 111,651 | 6,994 | 19,779 | 6,993 | rel: <= 7,343 (5% over 6,993)<br>ratio: gain over v1.2.2 15.96x >= 9.58x (60% of recorded 15.97x)<br>vs_redis: 0.35x Redis <= 1x | pass<br>pass<br>pass |
| plain | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| plain | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| plain | load_s | s | 4.55 | 4.27 | 4.36 | 4.28 | info | info |
| plain | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| plain | number_forms_kept |  | 0 | 1 | 0 | 1 | bound: == 1 | pass |
| plain | peak_per_doc | B | 111,658 | 7,001 | 19,791 | 6,993 | info | info |
| plain | rss_per_doc | B | 112,053 | 7,415 | 16,566 | 7,417 | info | info |

## 47-bgsave-collections

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| hash | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| hash | bgsave_s | s | 4.71 | 4.5 | 4.24 | 4.69 | info | info |
| hash | cgroup_growth_mib | MiB | 1,310 | 628.5 | 507.5 | 656.7 | info | info |
| hash | dirty_peak_mib | MiB | 585.3 | 594.3 | 4.54 | 628.1 | info | info |
| hash | dump_mib | MiB | 641.2 | 641.2 | 549.6 | 641.2 | info | info |
| hash | growth_mib | MiB | 641.6 | 2.64 | 487.6 | 2.5 | bound: <= 128.0<br>rel: <= 18.50 (25% over 2.5, +16) | pass<br>pass |
| hash | idle_mib | MiB | 2,222 | 958.5 | 865.7 | 959.0 | rel: <= 1,007 (5% over 959.0) | pass |
| hash | peak_mib | MiB | 2,864 | 961.1 | 1,353 | 961.5 | info | info |
| hash | peak_x_idle | x | 1.29 | 1 | 1.56 | 1 | rel: <= 1.05 (5% over 1) | pass |
| hash | worst_write_ms | ms | 429.9 | 484.1 | 18.92 | 511.1 | rel: <= 766.7 (50% over 511.1, +10)<br>vs_v1_2_2: 1.13x v1.2.2 <= 1.3x | pass<br>pass |
| hash | writes | commands | 419,080 | 429,080 | 345,480 | 495,000 | info | info |
| zset | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| zset | bgsave_s | s | 3.46 | 3.11 | 3.24 | 3.28 | info | info |
| zset | cgroup_growth_mib | MiB | 940.9 | 443.2 | 353.9 | 468.3 | info | info |
| zset | dirty_peak_mib | MiB | 386.6 | 411.0 | 3.86 | 434.2 | info | info |
| zset | dump_mib | MiB | 458.1 | 458.1 | 412.2 | 458.1 | info | info |
| zset | growth_mib | MiB | 460.6 | 16.81 | 334.7 | 11.74 | bound: <= 128.0<br>rel: <= 27.74 (25% over 11.74, +16) | pass<br>pass |
| zset | idle_mib | MiB | 2,004 | 1,161 | 1,235 | 1,426 | rel: <= 1,498 (5% over 1,426) | pass |
| zset | peak_mib | MiB | 2,464 | 1,178 | 1,570 | 1,438 | info | info |
| zset | peak_x_idle | x | 1.23 | 1.01 | 1.27 | 1.01 | rel: <= 1.06 (5% over 1.01) | pass |
| zset | worst_write_ms | ms | 378.4 | 281.2 | 21.34 | 357.6 | rel: <= 536.4 (50% over 357.6, +10)<br>vs_v1_2_2: 0.74x v1.2.2 <= 1.3x | pass<br>pass |
| zset | writes | commands | 216,560 | 323,360 | 287,760 | 330,960 | info | info |

## 48-zset-rank-range

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | zadd_new_srv_us | us | 2.57 | 2.63 | 1.78 | 2.21 | info | info |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcard_after | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcount_srv_us | us | 68.27 | 1.18 | 1.3 | 0.857 | info | info |
| n100k | zcount_us | us | 145.4 | 55.95 | 47.05 | 49.94 | vs_v1_2_2: 0.38x v1.2.2 <= 1x | pass |
| n100k | zincrby_move_srv_us | us | 1.54 | 1.95 | 1.36 | 3.09 | info | info |
| n100k | zrange_deep_srv_us | us | 146.7 | 2.04 | 1.33 | 0.81 | info | info |
| n100k | zrange_deep_us | us | 245.9 | 75.26 | 60.34 | 60.88 | vs_v1_2_2: 0.31x v1.2.2 <= 1x | pass |
| n100k | zrangebyscore_10_srv_us | us | 6.16 | 1.32 | 4.53 | 1.1 | info | info |
| n100k | zrangebyscore_10_us | us | 81.39 | 64.70 | 81.76 | 67.34 | info | info |
| n100k | zrangebyscore_off_srv_us | us | 780.9 | 2.52 | 1.72 | 1.01 | info | info |
| n100k | zrangebyscore_off_us | us | 895.9 | 80.04 | 64.17 | 65.95 | vs_v1_2_2: 0.09x v1.2.2 <= 0.333333x | pass |
| n100k | zrank_srv_us | us | 125.1 | 1.52 | 1.38 | 0.29 | info | info |
| n100k | zrank_us | us | 195.1 | 69.85 | 52.74 | 48.60 | vs_v1_2_2: 0.36x v1.2.2 <= 1x | pass |
| n100k | zrem_srv_us | us | 1.57 | 1.15 | 0.587 | 2.05 | info | info |
| n100k | zrevrank_srv_us | us | 128.8 | 1.51 | 2.98 | 0.12 | info | info |
| n100k | zrevrank_us | us | 218.8 | 63.62 | 66.18 | 50.51 | vs_v1_2_2: 0.29x v1.2.2 <= 1x | pass |
| n1k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1k | zadd_new_srv_us | us | 2.86 | 1.02 | 0.784 | 2.17 | info | info |
| n1k | zcard | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1k | zcard_after | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1k | zcount_srv_us | us | 1.86 | 0.011 | 0.838 | 0.026 | info | info |
| n1k | zcount_us | us | 64.08 | 47.92 | 51.98 | 49.62 | info | info |
| n1k | zincrby_move_srv_us | us | 1.61 | 2.16 | 1.61 | 1.05 | info | info |
| n1k | zrange_deep_srv_us | us | 2.06 | 0.124 | 1.18 | 1.35 | info | info |
| n1k | zrange_deep_us | us | 59.59 | 60.28 | 68.43 | 71.39 | info | info |
| n1k | zrangebyscore_10_srv_us | us | 3.1 | 1.01 | 1.04 | 2.15 | info | info |
| n1k | zrangebyscore_10_us | us | 80.24 | 62.11 | 64.67 | 83.41 | info | info |
| n1k | zrangebyscore_off_srv_us | us | 10.45 | 1 | 1.08 | 1.01 | info | info |
| n1k | zrangebyscore_off_us | us | 89.66 | 62.02 | 61.84 | 63.55 | info | info |
| n1k | zrank_srv_us | us | 1.18 | 0.324 | 0.39 | 0.008 | info | info |
| n1k | zrank_us | us | 48.52 | 52.44 | 49.49 | 49.93 | info | info |
| n1k | zrem_srv_us | us | 1.78 | 2.04 | 0.908 | 0.388 | info | info |
| n1k | zrevrank_srv_us | us | 1.03 | 0.004 | 0.355 | 0.007 | info | info |
| n1k | zrevrank_us | us | 47.36 | 47.81 | 47.65 | 51.97 | info | info |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | zadd_new_srv_us | us | 1.79 | 2.71 | 2.17 | 3.51 | info | info |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcard_after | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcount_srv_us | us | 952.2 | 0.96 | 1.33 | 2.18 | info | info |
| n1m | zcount_us | us | 1,019 | 48.92 | 49.28 | 67.40 | vs_v1_2_2: 0.05x v1.2.2 <= 0.333333x | pass |
| n1m | zincrby_move_srv_us | us | 1.94 | 2.79 | 2.2 | 2.82 | info | info |
| n1m | zrange_deep_srv_us | us | 2,916 | 1 | 1.13 | 2.02 | info | info |
| n1m | zrange_deep_us | us | 3,013 | 59.09 | 59.39 | 78.54 | vs_v1_2_2: 0.02x v1.2.2 <= 0.142857x | pass |
| n1m | zrangebyscore_10_srv_us | us | 2.08 | 1.05 | 1.44 | 2.96 | info | info |
| n1m | zrangebyscore_10_us | us | 65.79 | 61.87 | 63.64 | 82.85 | info | info |
| n1m | zrangebyscore_off_srv_us | us | 10,923 | 1 | 1.48 | 2.57 | info | info |
| n1m | zrangebyscore_off_us | us | 11,119 | 62.40 | 63.02 | 82.43 | vs_v1_2_2: 0.01x v1.2.2 <= 0.025x | pass |
| n1m | zrank_srv_us | us | 2,294 | 0.4 | 0.96 | 1.69 | info | info |
| n1m | zrank_us | us | 2,420 | 48.69 | 46.62 | 67.05 | vs_v1_2_2: 0.02x v1.2.2 <= 0.142857x | pass |
| n1m | zrem_srv_us | us | 1.29 | 1.83 | 0.742 | 0.958 | info | info |
| n1m | zrevrank_srv_us | us | 1,792 | 0.09 | 0.64 | 1.24 | info | info |
| n1m | zrevrank_us | us | 1,867 | 47.91 | 46.69 | 66.17 | vs_v1_2_2: 0.03x v1.2.2 <= 0.142857x | pass |

## 52-small-lists-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| load-batch | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| load-batch | push_s | s | 1.59 | 1.59 | 1.6 | 2.21 | info | info |
| load-batch | rss_per_element | B | 64.52 | 13.49 | 14.35 | 13.51 | rel: <= 14.86 (10% over 13.51, +1)<br>vs_redis: 0.94x Redis <= 1.5x<br>vs_v1_2_2: 0.21x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load-batch | usage_one | B | 3,144 | 3,974 | 3,641 | 3,974 | info | info |
| load-batch | used_per_element | B | 48.40 | 13.25 | 13.85 | 13.25 | rel: <= 14.25 (5% over 13.25, +1)<br>vs_redis: 0.96x Redis <= 1.3x<br>vs_v1_2_2: 0.27x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| load | push_s | s | 4.67 | 4.72 | 5.54 | 8.7 | info | info |
| load | rss_per_element | B | 76.14 | 14.10 | 14.36 | 14.07 | rel: <= 15.48 (10% over 14.07, +1)<br>vs_redis: 0.98x Redis <= 1.5x<br>vs_v1_2_2: 0.19x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load | usage_one | B | 3,144 | 4,134 | 3,641 | 4,134 | info | info |
| load | used_per_element | B | 59.70 | 13.78 | 13.85 | 13.78 | rel: <= 14.78 (5% over 13.78, +1)<br>vs_redis: 0.99x Redis <= 1.3x<br>vs_v1_2_2: 0.23x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size32 | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| size32 | push_s | s | 1.8 | 1.73 | 1.89 | 1.98 | info | info |
| size32 | rss_per_element | B | 80.52 | 35.70 | 35.59 | 35.63 | rel: <= 39.20 (10% over 35.63, +1)<br>vs_redis: 1.00x Redis <= 1.5x<br>vs_v1_2_2: 0.44x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size32 | usage_one | B | 9,744 | 10,566 | 10,376 | 10,566 | info | info |
| size32 | used_per_element | B | 64.40 | 35.22 | 34.76 | 35.22 | rel: <= 36.98 (5% over 35.22, +1)<br>vs_redis: 1.01x Redis <= 1.3x<br>vs_v1_2_2: 0.55x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size64 | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| size64 | push_s | s | 2.09 | 1.89 | 2.12 | 2.59 | info | info |
| size64 | rss_per_element | B | 112.6 | 69.62 | 70.61 | 69.63 | rel: <= 76.59 (10% over 69.63, +1)<br>vs_redis: 0.99x Redis <= 1.5x<br>vs_v1_2_2: 0.62x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size64 | usage_one | B | 19,344 | 20,198 | 20,323 | 20,198 | info | info |
| size64 | used_per_element | B | 96.40 | 67.33 | 69.03 | 67.33 | rel: <= 70.70 (5% over 67.33, +1)<br>vs_redis: 0.98x Redis <= 1.3x<br>vs_v1_2_2: 0.70x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| timeline | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| timeline | push_s | s | 52.17 | 43.32 | 55.07 | 46.84 | info | info |
| timeline | rss_per_element | B | 96.61 | 16.70 | 14.34 | 16.72 | rel: <= 18.40 (10% over 16.72, +1)<br>vs_redis: 1.16x Redis <= 1.4x<br>vs_v1_2_2: 0.17x v1.2.2 <= 0.5x | pass<br>pass<br>pass |
| timeline | usage_one | B | 3,144 | 4,134 | 3,641 | 4,134 | info | info |
| timeline | used_per_element | B | 64.40 | 13.79 | 13.87 | 13.79 | rel: <= 14.79 (5% over 13.79, +1)<br>vs_redis: 0.99x Redis <= 1.3x<br>vs_v1_2_2: 0.21x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| tiny | list_len | elements | 30.00 | 30.00 | 30.00 | 30.00 | bound: == 30.00 | pass |
| tiny | push_s | s | 0.448 | 0.471 | 0.487 | 0.832 | info | info |
| tiny | rss_per_element | B | 71.17 | 18.17 | 15.05 | 18.19 | info | info |
| tiny | usage_one | B | 444.0 | 518.0 | 401.0 | 518.0 | info | info |
| tiny | used_per_element | B | 53.03 | 17.31 | 14.80 | 17.30 | rel: <= 18.30 (5% over 17.30, +1)<br>vs_redis: 1.17x Redis <= 1.3x<br>vs_v1_2_2: 0.33x v1.2.2 <= 0.8x | pass<br>pass<br>pass |

## 53-large-string-writes

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| s64m | append_1k_srv_us | us | 36,517 | 1.78 | 0.765 | 1.09 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | append_1k_strlen | bytes | 67,142,656 | 73,255,936 | 73,255,936 | 73,255,936 | bound: == 73,255,936 | pass |
| s64m | append_1k_us | us | 36,736 | 55.54 | 47.21 | 56.95 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.18x Redis <= 2x | pass<br>pass |
| s64m | append_3b_srv_us | us | 36,792 | 1.1 | 0.265 | 0.048 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | append_3b_strlen | bytes | 67,108,963 | 67,126,873 | 67,126,873 | 67,126,873 | bound: == 67,126,873 | pass |
| s64m | append_3b_us | us | 37,018 | 54.10 | 46.43 | 48.98 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.17x Redis <= 2x | pass<br>pass |
| s64m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| s64m | bitfield_get_srv_us | us | 72,133 | 1.69 | 0.366 | 0.759 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | bitfield_get_us | us | 72,357 | 66.47 | 54.89 | 56.01 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.21x Redis <= 2x | pass<br>pass |
| s64m | setbit_change_srv_us | us | 73,298 | 2.06 | 0.722 | 1.77 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setbit_change_us | us | 73,525 | 60.40 | 54.82 | 55.04 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.10x Redis <= 2x | pass<br>pass |
| s64m | setbit_noop_srv_us | us | 37,272 | 1.51 | 0.518 | 0.206 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setbit_noop_us | us | 37,493 | 61.00 | 52.05 | 51.28 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.17x Redis <= 2x | pass<br>pass |
| s64m | setrange_gap_srv_us | us | 73,061 | 0.615 | 1.7 | 0.677 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setrange_gap_strlen | bytes | 67,142,755 | 73,273,945 | 73,273,945 | 73,273,945 | bound: == 73,273,945 | pass |
| s64m | setrange_gap_us | us | 73,310 | 49.16 | 58.99 | 54.55 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 0.83x Redis <= 2x | pass<br>pass |
| s64m | setrange_grow_srv_us | us | 72,937 | 0.852 | 0.31 | 2.01 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setrange_grow_strlen | bytes | 67,108,963 | 67,126,873 | 67,126,873 | 67,126,873 | bound: == 67,126,873 | pass |
| s64m | setrange_grow_us | us | 73,239 | 52.70 | 48.01 | 69.51 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.10x Redis <= 2x | pass<br>pass |

## 55-idle-connection-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio-idle | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| tokio-idle | open_s | s | 6.5 | 0.319 | 1.26 | 4.47 | info | info |
| tokio-idle | rss_per_conn | B | 23,500 | 11,970 | 2,017 | 11,913 | rel: <= 13,105 (10% over 11,913, +1024) | pass |
| tokio-idle | used_per_conn | B | 27,080 | 11,455 | 2,799 | 11,408 | rel: <= 11,978 (5% over 11,408, +256)<br>ratio: gain over v1.2.2 2.36x >= 1.42x (60% of recorded 2.37x) | pass<br>pass |
| tokio-ping | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| tokio-ping | open_s | s | 4.54 | 0.412 | 1.35 | 5.63 | info | info |
| tokio-ping | rss_per_conn | B | 23,493 | 11,996 | 4,881 | 11,945 | rel: <= 13,140 (10% over 11,945, +1024) | pass |
| tokio-ping | used_per_conn | B | 27,080 | 11,463 | 2,799 | 11,416 | rel: <= 11,986 (5% over 11,416, +256)<br>ratio: gain over v1.2.2 2.36x >= 1.42x (60% of recorded 2.37x) | pass<br>pass |
| uring-idle | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| uring-idle | open_s | s | 0.218 | 0.219 | 1.26 | 0.267 | info | info |
| uring-idle | rss_per_conn | B | 19,410 | 12,681 | 2,018 | 12,549 | rel: <= 13,804 (10% over 12,549, +1024) | pass |
| uring-idle | used_per_conn | B | 170,616 | 12,398 | 2,799 | 12,223 | rel: <= 12,834 (5% over 12,223, +256)<br>ratio: gain over v1.2.2 13.76x >= 8.38x (60% of recorded 13.96x) | pass<br>pass |
| uring-ping | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| uring-ping | open_s | s | 0.398 | 0.366 | 0.331 | 0.342 | info | info |
| uring-ping | rss_per_conn | B | 19,444 | 12,748 | 5,100 | 12,581 | rel: <= 13,839 (10% over 12,581, +1024) | pass |
| uring-ping | used_per_conn | B | 170,616 | 12,406 | 2,800 | 12,231 | rel: <= 12,843 (5% over 12,231, +256)<br>ratio: gain over v1.2.2 13.75x >= 8.37x (60% of recorded 13.95x) | pass<br>pass |

## 57-xinfo-stream-nodes

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| per-node | radix_tree_keys | keys | - | 100,000 | - | 100,000 | bound: == 100,000 | pass |
| per-node | xadd_alone_avg_ms | ms | - | 0.038 | - | 0.034 | info | info |
| per-node | xadd_alone_max_ms | ms | - | 0.103 | - | 0.071 | info | info |
| per-node | xadd_alone_p99_ms | ms | - | 0.063 | - | 0.055 | info | info |
| per-node | xadd_beside_avg_ms | ms | - | 0.044 | - | 0.046 | info | info |
| per-node | xadd_beside_max_ms | ms | - | 0.111 | - | 0.599 | info | info |
| per-node | xadd_beside_p99_ms | ms | - | 0.071 | - | 0.071 | info | info |
| per-node | xinfo_avg_ms | ms | - | 0.0975 | - | 0.111 | info | info |
| per-node | xinfo_beside_avg_ms | ms | - | 0.103 | - | 0.0989 | info | info |
| per-node | xinfo_beside_calls | calls | - | 2,887 | - | 3,060 | bound: >= 5 | pass |
| per-node | xinfo_p99_ms | ms | - | 0.139 | - | 0.133 | info | info |
| per-node | xinfo_srv_us | us | - | 5.95 | - | 7.14 | rel: <= 27.13 (100% over 7.13, +20, recorded 7.14 scaled by host speed 1.00x (host)) | pass |
| s1m | radix_tree_keys | keys | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| s1m | xadd_alone_avg_ms | ms | 0.035 | 0.03 | 0.031 | 0.037 | info | info |
| s1m | xadd_alone_max_ms | ms | 0.135 | 0.079 | 0.287 | 0.391 | info | info |
| s1m | xadd_alone_p99_ms | ms | 0.055 | 0.047 | 0.055 | 0.063 | info | info |
| s1m | xadd_beside_avg_ms | ms | 16.22 | 0.037 | 0.039 | 0.04 | info | info |
| s1m | xadd_beside_max_ms | ms | 59.33 | 0.367 | 0.159 | 0.495 | info | info |
| s1m | xadd_beside_p99_ms | ms | 30.08 | 0.063 | 0.063 | 0.063 | vs_v1_2_2: 0.00x v1.2.2 <= 0.2x | pass |
| s1m | xinfo_avg_ms | ms | 29.67 | 0.0877 | 0.0852 | 0.107 | vs_v1_2_2: 0.00x v1.2.2 <= 0.1x<br>vs_redis: 1.03x Redis <= 3x | pass<br>pass |
| s1m | xinfo_beside_avg_ms | ms | 29.67 | 0.0928 | 0.084 | 0.105 | info | info |
| s1m | xinfo_beside_calls | calls | 1,102 | 3,085 | 3,419 | 2,758 | bound: >= 5 | pass |
| s1m | xinfo_p99_ms | ms | 31.44 | 0.116 | 0.112 | 0.132 | info | info |
| s1m | xinfo_srv_us | us | 29,237 | 3.16 | 2.79 | 6.17 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>rel: <= 26.20 (100% over 6.2, +20, recorded 6.17 scaled by host speed 0.99x (group)) | pass<br>pass |

## 58-rss-per-key

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| 10k-4k | rss_mb | MiB | 53.36 | 56.18 | 63.07 | 56.54 | vs_redis: 0.89x Redis <= 1.1x | pass |
| 10k-4k | rss_over_used | x | 1.28 | 1.32 | 1.24 | 1.33 | rel: <= 1.39 (5% over 1.33) | pass |
| 10k-4k | used_mb | MiB | 41.75 | 42.59 | 50.74 | 42.59 | info | info |
| 10k-mixed-conns | rss_mb | MiB | 127.7 | 84.71 | 117.3 | 84.77 | vs_redis: 0.72x Redis <= 1.1x | pass |
| 10k-mixed-conns | rss_over_used | x | 1.85 | 1.22 | 1.59 | 1.22 | rel: <= 1.28 (5% over 1.22) | pass |
| 10k-mixed-conns | used_mb | MiB | 68.90 | 69.58 | 73.95 | 69.56 | info | info |
| 10k-mixed | rss_mb | MiB | 80.54 | 83.18 | 86.73 | 83.23 | vs_redis: 0.96x Redis <= 1.1x | pass |
| 10k-mixed | rss_over_used | x | 1.18 | 1.2 | 1.17 | 1.2 | rel: <= 1.26 (5% over 1.2) | pass |
| 10k-mixed | used_mb | MiB | 68.54 | 69.18 | 73.91 | 69.17 | info | info |
| 200k-4k | rss_mb | MiB | 820.4 | 838.2 | 1,023 | 838.5 | vs_redis: 0.82x Redis <= 1.1x | pass |
| 200k-4k | rss_over_used | x | 1.02 | 1.02 | 1.02 | 1.02 | rel: <= 1.07 (5% over 1.02) | pass |
| 200k-4k | used_mb | MiB | 807.0 | 823.8 | 998.5 | 823.8 | info | info |
| 50k-4k | rss_mb | MiB | 214.9 | 221.0 | 264.7 | 220.9 | vs_redis: 0.83x Redis <= 1.1x | pass |
| 50k-4k | rss_over_used | x | 1.06 | 1.07 | 1.06 | 1.07 | rel: <= 1.12 (5% over 1.07) | pass |
| 50k-4k | used_mb | MiB | 202.8 | 207.0 | 250.2 | 207.0 | info | info |
| full-10k-4k | rss_mb | MiB | 89.37 | 59.11 | 63.15 | 60.17 | vs_redis: 0.94x Redis <= 1.1x | pass |
| full-10k-4k | rss_over_used | x | 2.14 | 1.39 | 1.24 | 1.41 | rel: <= 1.48 (5% over 1.41)<br>ratio: gain over v1.2.2 1.54x >= 0.91x (60% of recorded 1.51x) | pass<br>pass |
| full-10k-4k | used_mb | MiB | 41.78 | 42.62 | 50.74 | 42.62 | info | info |
| full-10k-mixed-conns | rss_mb | MiB | 332.4 | 88.57 | 121.8 | 89.14 | vs_redis: 0.73x Redis <= 1.1x | pass |
| full-10k-mixed-conns | rss_over_used | x | 4.82 | 1.27 | 1.65 | 1.28 | rel: <= 1.35 (5% over 1.28)<br>ratio: gain over v1.2.2 3.79x >= 2.26x (60% of recorded 3.76x) | pass<br>pass |
| full-10k-mixed-conns | used_mb | MiB | 68.92 | 69.61 | 73.95 | 69.59 | info | info |
| full-10k-mixed | rss_mb | MiB | 114.4 | 85.83 | 86.75 | 86.38 | vs_redis: 0.99x Redis <= 1.1x | pass |
| full-10k-mixed | rss_over_used | x | 1.67 | 1.24 | 1.17 | 1.25 | rel: <= 1.31 (5% over 1.25)<br>ratio: gain over v1.2.2 1.35x >= 0.80x (60% of recorded 1.33x) | pass<br>pass |
| full-10k-mixed | used_mb | MiB | 68.57 | 69.21 | 73.91 | 69.21 | info | info |
| full-200k-4k | rss_mb | MiB | 1,104 | 841.4 | 1,023 | 842.1 | vs_redis: 0.82x Redis <= 1.1x | pass |
| full-200k-4k | rss_over_used | x | 1.37 | 1.02 | 1.02 | 1.02 | rel: <= 1.07 (5% over 1.02)<br>ratio: gain over v1.2.2 1.34x >= 0.80x (60% of recorded 1.34x) | pass<br>pass |
| full-200k-4k | used_mb | MiB | 807.0 | 823.8 | 998.5 | 823.8 | info | info |
| full-50k-4k | rss_mb | MiB | 303.1 | 224.1 | 264.7 | 224.8 | vs_redis: 0.85x Redis <= 1.1x | pass |
| full-50k-4k | rss_over_used | x | 1.49 | 1.08 | 1.06 | 1.09 | rel: <= 1.14 (5% over 1.09)<br>ratio: gain over v1.2.2 1.38x >= 0.83x (60% of recorded 1.38x) | pass<br>pass |
| full-50k-4k | used_mb | MiB | 202.8 | 207.0 | 250.2 | 207.0 | info | info |
| full-idle | rss_mb | MiB | 38.43 | 17.15 | 12.59 | 18.50 | rel: <= 20.50 (10% over 18.50, +2) | pass |
| full-idle | used_mb | MiB | 1.45 | 1.41 | 0.775 | 1.41 | info | info |
| idle | rss_mb | MiB | 12.58 | 14.80 | 12.72 | 15.28 | rel: <= 17.28 (10% over 15.28, +2) | pass |
| idle | used_mb | MiB | 1.42 | 1.38 | 0.775 | 1.38 | info | info |

## 59-zremrangebylex

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | empty_srv_us | us | 896.7 | 1.9 | 2.01 | 1.5 | info | info |
| n100k | empty_us | us | 962.1 | 51.43 | 60.86 | 50.73 | vs_v1_2_2: 0.05x v1.2.2 <= 0.25x<br>vs_redis: 0.85x Redis <= 2x | pass<br>pass |
| n100k | remove10_srv_us | us | 865.2 | 7.71 | 5.28 | 7.33 | info | info |
| n100k | remove10_us | us | 926.2 | 58.40 | 66.07 | 60.06 | vs_v1_2_2: 0.06x v1.2.2 <= 0.25x<br>vs_redis: 0.88x Redis <= 2x | pass<br>pass |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcard_after | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n10k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n10k | empty_srv_us | us | 86.36 | 1.06 | 0.786 | 2.97 | info | info |
| n10k | empty_us | us | 141.2 | 50.77 | 52.50 | 69.70 | info | info |
| n10k | remove10_srv_us | us | 100.5 | 5.67 | 2.86 | 8.27 | info | info |
| n10k | remove10_us | us | 171.2 | 57.51 | 57.85 | 78.06 | info | info |
| n10k | zcard | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | zcard_after | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | empty_srv_us | us | 15,118 | 4.18 | 2.77 | 4.05 | info | info |
| n1m | empty_us | us | 15,422 | 66.33 | 62.42 | 69.93 | vs_v1_2_2: 0.00x v1.2.2 <= 0.0166667x<br>vs_redis: 1.06x Redis <= 2x | pass<br>pass |
| n1m | remove10_srv_us | us | 14,571 | 9 | 6.08 | 9.26 | info | info |
| n1m | remove10_us | us | 14,813 | 61.60 | 69.05 | 78.29 | vs_v1_2_2: 0.00x v1.2.2 <= 0.0166667x<br>vs_redis: 0.89x Redis <= 2x | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcard_after | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |

## 60-instruction-counts

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| access | access_overhead_pct_GET_100_p16 | % | - | 2.31 | - | 2.43 | bound: <= 3 | pass |
| access | access_overhead_pct_GET_1K_p16 | % | - | 2.24 | - | 1.89 | bound: <= 3 | pass |
| access | access_overhead_pct_HGET | % | - | 1.71 | - | 1.93 | bound: <= 3 | pass |
| access | access_overhead_pct_INCR | % | - | 1.85 | - | 1.75 | bound: <= 3 | pass |
| access | access_overhead_pct_LPOP | % | - | 1.62 | - | 1.65 | bound: <= 3 | pass |
| access | access_overhead_pct_LPUSH | % | - | 1.65 | - | 1.68 | bound: <= 3 | pass |
| access | access_overhead_pct_MGET16 | % | - | 0.439 | - | 0.62 | bound: <= 3 | pass |
| access | access_overhead_pct_SET_100_p16 | % | - | 1.99 | - | 1.88 | bound: <= 3 | pass |
| access | access_overhead_pct_SET_1K_p16 | % | - | 1.89 | - | 1.9 | bound: <= 3 | pass |
| access | ir_GET_100_p16_no | instr | - | 2,901 | - | 2,883 | rel: <= 2,969 (3% over 2,883) | pass |
| access | ir_GET_100_p16_yes | instr | - | 2,968 | - | 2,953 | rel: <= 3,042 (3% over 2,953) | pass |
| access | ir_GET_1K_p16_no | instr | - | 3,440 | - | 3,438 | rel: <= 3,610 (5% over 3,438) | pass |
| access | ir_GET_1K_p16_yes | instr | - | 3,517 | - | 3,503 | rel: <= 3,678 (5% over 3,503) | pass |
| access | ir_HGET_no | instr | - | 3,853 | - | 3,843 | rel: <= 3,958 (3% over 3,843) | pass |
| access | ir_HGET_yes | instr | - | 3,919 | - | 3,917 | rel: <= 4,035 (3% over 3,917) | pass |
| access | ir_INCR_no | instr | - | 4,062 | - | 4,055 | rel: <= 4,177 (3% over 4,055) | pass |
| access | ir_INCR_yes | instr | - | 4,137 | - | 4,126 | rel: <= 4,250 (3% over 4,126) | pass |
| access | ir_LPOP_no | instr | - | 4,326 | - | 4,308 | rel: <= 4,437 (3% over 4,308) | pass |
| access | ir_LPOP_yes | instr | - | 4,396 | - | 4,379 | rel: <= 4,510 (3% over 4,379) | pass |
| access | ir_LPUSH_no | instr | - | 4,353 | - | 4,342 | rel: <= 4,472 (3% over 4,342) | pass |
| access | ir_LPUSH_yes | instr | - | 4,425 | - | 4,415 | rel: <= 4,547 (3% over 4,415) | pass |
| access | ir_MGET16_no | instr | - | 20,498 | - | 20,487 | rel: <= 21,102 (3% over 20,487) | pass |
| access | ir_MGET16_yes | instr | - | 20,588 | - | 20,614 | rel: <= 21,232 (3% over 20,614) | pass |
| access | ir_SET_100_p16_no | instr | - | 3,572 | - | 3,564 | rel: <= 3,671 (3% over 3,564) | pass |
| access | ir_SET_100_p16_yes | instr | - | 3,643 | - | 3,631 | rel: <= 3,740 (3% over 3,631) | pass |
| access | ir_SET_1K_p16_no | instr | - | 3,751 | - | 3,739 | rel: <= 3,926 (5% over 3,739) | pass |
| access | ir_SET_1K_p16_yes | instr | - | 3,822 | - | 3,810 | rel: <= 4,000 (5% over 3,810) | pass |
| core | ir_DEL | instr | 4,032 | 3,963 | - | 3,953 | rel: <= 4,072 (3% over 3,953) | pass |
| core | ir_GET_100 | instr | 2,929 | 2,901 | - | 2,888 | rel: <= 2,975 (3% over 2,888) | pass |
| core | ir_GET_1K | instr | 3,479 | 3,448 | - | 3,436 | rel: <= 3,608 (5% over 3,436) | pass |
| core | ir_INCR | instr | 4,103 | 4,062 | - | 4,057 | rel: <= 4,179 (3% over 4,057) | pass |
| core | ir_LPOP | instr | 4,306 | 4,167 | - | 4,151 | rel: <= 4,276 (3% over 4,151) | pass |
| core | ir_LPUSH | instr | 4,129 | 4,023 | - | 4,027 | rel: <= 4,148 (3% over 4,027) | pass |
| core | ir_RPUSH | instr | 4,883 | 4,813 | - | 4,805 | rel: <= 4,949 (3% over 4,805) | pass |
| core | ir_SET_100 | instr | 3,642 | 3,572 | - | 3,564 | rel: <= 3,671 (3% over 3,564) | pass |
| core | ir_SET_1K | instr | 4,565 | 3,750 | - | 3,741 | rel: <= 3,928 (5% over 3,741) | pass |
| hashes | ir_HDEL_HSET_H10 | instr | 10,427 | 8,798 | - | 8,775 | rel: <= 9,038 (3% over 8,775) | pass |
| hashes | ir_HDEL_HSET_H100000 | instr | 10,280 | 9,101 | - | 9,079 | rel: <= 9,351 (3% over 9,079) | pass |
| hashes | ir_HDEL_HSET_H128 | instr | 12,823 | 9,351 | - | 9,321 | rel: <= 9,601 (3% over 9,321) | pass |
| hashes | ir_HGETALL_H10 | instr | 11,608 | 6,978 | - | 6,978 | rel: <= 7,187 (3% over 6,978) | pass |
| hashes | ir_HGETALL_H100000 | instr | 75,394,287 | 28,913,068 | - | 28,912,940 | rel: <= 29,780,328 (3% over 28,912,940) | pass |
| hashes | ir_HGETALL_H128 | instr | 100,889 | 43,621 | - | 43,610 | rel: <= 44,918 (3% over 43,610) | pass |
| hashes | ir_HGET_HIT_H10 | instr | 3,782 | 3,423 | - | 3,422 | rel: <= 3,525 (3% over 3,422) | pass |
| hashes | ir_HGET_HIT_H100000 | instr | 3,782 | 3,516 | - | 3,523 | rel: <= 3,629 (3% over 3,523) | pass |
| hashes | ir_HGET_HIT_H128 | instr | 3,779 | 3,487 | - | 3,491 | rel: <= 3,596 (3% over 3,491) | pass |
| hashes | ir_HINCRBY_H10 | instr | 5,814 | 5,298 | - | 5,288 | rel: <= 5,447 (3% over 5,288) | pass |
| hashes | ir_HINCRBY_H100000 | instr | 5,851 | 5,302 | - | 5,295 | rel: <= 5,454 (3% over 5,295) | pass |
| hashes | ir_HINCRBY_H128 | instr | 5,820 | 5,514 | - | 5,504 | rel: <= 5,669 (3% over 5,504) | pass |
| hashes | ir_HMGET_H10 | instr | 7,397 | 6,103 | - | 6,126 | rel: <= 6,310 (3% over 6,126) | pass |
| hashes | ir_HMGET_H100000 | instr | 7,411 | 6,440 | - | 6,462 | rel: <= 6,656 (3% over 6,462) | pass |
| hashes | ir_HMGET_H128 | instr | 7,399 | 6,421 | - | 6,443 | rel: <= 6,636 (3% over 6,443) | pass |
| hashes | ir_HSET_H10 | instr | 5,145 | 3,868 | - | 3,855 | rel: <= 3,971 (3% over 3,855) | pass |
| hashes | ir_HSET_H100000 | instr | 5,149 | 4,038 | - | 4,027 | rel: <= 4,148 (3% over 4,027) | pass |
| hashes | ir_HSET_H128 | instr | 5,150 | 3,937 | - | 3,923 | rel: <= 4,041 (3% over 3,923) | pass |
| search | ir_aggregate_filter_knn_ttl0 | instr | - | 6,257,133 | - | 6,239,214 | rel: <= 6,301,606 (1% over 6,239,214) | pass |
| search | ir_aggregate_filter_knn_ttl1 | instr | - | 10,861,882 | - | 10,842,915 | rel: <= 10,951,344 (1% over 10,842,915) | pass |
| search | ir_aggregate_knn_ttl0 | instr | - | 18,208,247 | - | 18,226,077 | rel: <= 18,408,338 (1% over 18,226,077) | pass |
| search | ir_aggregate_knn_ttl1 | instr | - | 21,692,871 | - | 21,699,569 | rel: <= 21,916,565 (1% over 21,699,569) | pass |
| search | ir_search_filter_knn_ttl0 | instr | - | 298,195 | - | 354,857 | rel: <= 358,406 (1% over 354,857) | pass |
| search | ir_search_filter_knn_ttl1 | instr | - | 4,653,067 | - | 4,712,555 | rel: <= 4,759,681 (1% over 4,712,555) | pass |
| search | ir_search_knn_ttl0 | instr | - | 505,736 | - | 561,935 | rel: <= 567,554 (1% over 561,935) | pass |
| search | ir_search_knn_ttl1 | instr | - | 506,739 | - | 566,432 | rel: <= 572,096 (1% over 566,432) | pass |
| search | ir_search_tag_ttl0 | instr | - | 104,140 | - | 182,344 | rel: <= 184,167 (1% over 182,344) | pass |
| search | ir_search_tag_ttl1 | instr | - | 4,442,054 | - | 4,517,048 | rel: <= 4,562,218 (1% over 4,517,048) | pass |
| sets | ir_SADD_I512 | instr | - | 3,737 | - | 3,725 | rel: <= 3,837 (3% over 3,725) | pass |
| sets | ir_SADD_S100000 | instr | - | 3,839 | - | 3,826 | rel: <= 3,941 (3% over 3,826) | pass |
| sets | ir_SADD_S128 | instr | - | 3,771 | - | 3,761 | rel: <= 3,874 (3% over 3,761) | pass |
| sets | ir_SINTERSTORE_S100000 | instr | - | 727,179 | - | 806,507 | rel: <= 830,702 (3% over 806,507) | pass |
| sets | ir_SISMEMBER_HIT_I512 | instr | - | 3,501 | - | 3,491 | rel: <= 3,596 (3% over 3,491) | pass |
| sets | ir_SISMEMBER_HIT_S100000 | instr | - | 3,606 | - | 3,595 | rel: <= 3,703 (3% over 3,595) | pass |
| sets | ir_SISMEMBER_HIT_S128 | instr | - | 3,541 | - | 3,534 | rel: <= 3,640 (3% over 3,534) | pass |
| sets | ir_SMEMBERS_S100000 | instr | - | 15,844,080 | - | 15,825,287 | rel: <= 16,300,046 (3% over 15,825,287) | pass |
| sets | ir_SMISMEMBER_I512 | instr | - | 6,097 | - | 6,066 | rel: <= 6,248 (3% over 6,066) | pass |
| sets | ir_SMISMEMBER_S100000 | instr | - | 6,355 | - | 6,342 | rel: <= 6,532 (3% over 6,342) | pass |
| sets | ir_SMISMEMBER_S128 | instr | - | 6,232 | - | 6,220 | rel: <= 6,407 (3% over 6,220) | pass |
| sets | ir_SPOP_SADD_I512 | instr | - | 8,517 | - | 8,492 | rel: <= 8,747 (3% over 8,492) | pass |
| sets | ir_SPOP_SADD_S100000 | instr | - | 8,748 | - | 8,722 | rel: <= 8,984 (3% over 8,722) | pass |
| sets | ir_SPOP_SADD_S128 | instr | - | 9,634 | - | 9,622 | rel: <= 9,911 (3% over 9,622) | pass |
| sets | ir_SREM_SADD_I512 | instr | - | 8,356 | - | 8,330 | rel: <= 8,580 (3% over 8,330) | pass |
| sets | ir_SREM_SADD_S100000 | instr | - | 8,627 | - | 8,605 | rel: <= 8,863 (3% over 8,605) | pass |
| sets | ir_SREM_SADD_S128 | instr | - | 9,545 | - | 9,524 | rel: <= 9,810 (3% over 9,524) | pass |
| sets | ir_SUNIONSTORE_S100000 | instr | - | 40,899,110 | - | 49,851,912 | rel: <= 51,347,469 (3% over 49,851,912) | pass |
| stream | ir_SET_100 | instr | 3,641 | 3,571 | - | 3,563 | rel: <= 3,670 (3% over 3,563) | pass |
| stream | ir_SET_100_AOF | instr | 6,991 | 7,027 | - | 7,000 | rel: <= 7,210 (3% over 7,000) | pass |
| stream | ir_SET_100_BACKLOG | instr | 7,229 | 4,626 | - | 4,610 | rel: <= 4,748 (3% over 4,610) | pass |
| stream | ir_SET_100_REPLICA | instr | 8,311 | 5,066 | - | 5,020 | rel: <= 5,171 (3% over 5,020) | pass |
| tags | ir_EVALSHA_ALONE | instr | 19,380 | 17,767 | - | 17,620 | rel: <= 18,149 (3% over 17,620) | pass |
| tags | ir_EVALSHA_TAG | instr | 20,653 | 16,550 | - | 16,420 | rel: <= 16,913 (3% over 16,420) | pass |
| tags | ir_GET_100 | instr | 3,078 | 2,815 | - | 2,825 | rel: <= 2,910 (3% over 2,825) | pass |
| tags | ir_GET_TAG | instr | 3,230 | 3,101 | - | 3,108 | rel: <= 3,201 (3% over 3,108) | pass |
| tags | ir_MGET10 | instr | 13,264 | 12,840 | - | 12,895 | rel: <= 13,282 (3% over 12,895) | pass |
| tags | ir_MULTI_2SET | instr | 19,938 | 20,458 | - | 20,337 | rel: <= 20,947 (3% over 20,337) | pass |
| tags | ir_SET_100 | instr | 3,914 | 3,654 | - | 3,649 | rel: <= 3,758 (3% over 3,649) | pass |
| tags | ir_SET_TAG | instr | 4,138 | 3,978 | - | 3,971 | rel: <= 4,090 (3% over 3,971) | pass |
| zsets | ir_GEOSEARCH_Z100000 | instr | 175,965 | 187,640 | - | 184,049 | rel: <= 193,251 (5% over 184,049) | pass |
| zsets | ir_GEOSEARCH_Z128 | instr | 62,395 | 72,480 | - | 73,401 | rel: <= 75,603 (3% over 73,401) | pass |
| zsets | ir_ZADD_EXISTING_Z100000 | instr | 7,858 | 7,308 | - | 7,277 | rel: <= 7,641 (5% over 7,277) | pass |
| zsets | ir_ZADD_EXISTING_Z128 | instr | 7,162 | 7,134 | - | 7,158 | rel: <= 7,373 (3% over 7,158) | pass |
| zsets | ir_ZADD_ZREMRANGEBYRANK_Z100000 | instr | 2,849,231 | 13,131 | - | 13,097 | rel: <= 13,752 (5% over 13,097) | pass |
| zsets | ir_ZADD_ZREMRANGEBYRANK_Z128 | instr | 16,130 | 12,354 | - | 12,262 | rel: <= 12,630 (3% over 12,262) | pass |
| zsets | ir_ZCOUNT_Z100000 | instr | 162,122 | 5,477 | - | 5,597 | rel: <= 5,877 (5% over 5,597) | pass |
| zsets | ir_ZCOUNT_Z128 | instr | 6,459 | 5,461 | - | 5,451 | rel: <= 5,615 (3% over 5,451) | pass |
| zsets | ir_ZINCRBY_Z100000 | instr | 7,363 | 6,159 | - | 6,188 | rel: <= 6,497 (5% over 6,188) | pass |
| zsets | ir_ZINCRBY_Z128 | instr | 6,815 | 5,892 | - | 5,917 | rel: <= 6,095 (3% over 5,917) | pass |
| zsets | ir_ZLEXCOUNT_EQ_Z100000 | instr | 22,619,187 | 8,651 | - | 8,641 | rel: <= 9,073 (5% over 8,641) | pass |
| zsets | ir_ZLEXCOUNT_EQ_Z128 | instr | 35,303 | 6,566 | - | 6,562 | rel: <= 6,759 (3% over 6,562) | pass |
| zsets | ir_ZPOPMIN_ZADD_Z100000 | instr | 11,896 | 11,695 | - | 11,638 | rel: <= 12,220 (5% over 11,638) | pass |
| zsets | ir_ZPOPMIN_ZADD_Z128 | instr | 11,448 | 11,720 | - | 11,695 | rel: <= 12,046 (3% over 11,695) | pass |
| zsets | ir_ZRANGEBYLEX_EQ_Z100000 | instr | 8,295,684 | 10,636 | - | 10,583 | rel: <= 11,112 (5% over 10,583) | pass |
| zsets | ir_ZRANGEBYLEX_EQ_Z128 | instr | 24,372 | 9,198 | - | 9,195 | rel: <= 9,471 (3% over 9,195) | pass |
| zsets | ir_ZRANGEBYSCORE_OFFSET_Z100000 | instr | 11,346,644 | 8,877 | - | 8,858 | rel: <= 9,301 (5% over 8,858) | pass |
| zsets | ir_ZRANGEBYSCORE_OFFSET_Z128 | instr | 26,284 | 8,494 | - | 8,501 | rel: <= 8,756 (3% over 8,501) | pass |
| zsets | ir_ZRANGEBYSCORE_Z100000 | instr | 12,984 | 8,872 | - | 8,853 | rel: <= 9,296 (5% over 8,853) | pass |
| zsets | ir_ZRANGEBYSCORE_Z128 | instr | 11,394 | 8,642 | - | 8,663 | rel: <= 8,923 (3% over 8,663) | pass |
| zsets | ir_ZRANGE_0_9_Z100000 | instr | 8,640 | 6,776 | - | 6,757 | rel: <= 7,095 (5% over 6,757) | pass |
| zsets | ir_ZRANGE_0_9_Z128 | instr | 8,607 | 6,961 | - | 6,995 | rel: <= 7,205 (3% over 6,995) | pass |
| zsets | ir_ZRANGE_DEEP_Z100000 | instr | 1,042,853 | 7,445 | - | 7,424 | rel: <= 7,795 (5% over 7,424) | pass |
| zsets | ir_ZRANGE_DEEP_Z128 | instr | 9,694 | 7,069 | - | 7,061 | rel: <= 7,273 (3% over 7,061) | pass |
| zsets | ir_ZRANK_Z100000 | instr | 831,634 | 4,028 | - | 4,027 | rel: <= 4,228 (5% over 4,027) | pass |
| zsets | ir_ZRANK_Z128 | instr | 4,981 | 3,462 | - | 3,403 | rel: <= 3,505 (3% over 3,403) | pass |
| zsets | ir_ZREVRANK_Z100000 | instr | 910,436 | 4,034 | - | 3,988 | rel: <= 4,187 (5% over 3,988) | pass |
| zsets | ir_ZREVRANK_Z128 | instr | 4,942 | 3,325 | - | 3,306 | rel: <= 3,405 (3% over 3,306) | pass |
| zsets | ir_ZSCORE_Z100000 | instr | 4,042 | 4,101 | - | 4,026 | rel: <= 4,227 (5% over 4,026) | pass |
| zsets | ir_ZSCORE_Z128 | instr | 4,017 | 4,038 | - | 4,021 | rel: <= 4,142 (3% over 4,021) | pass |

## 61-eviction-soak

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| allkeys-lfu | evicted | keys | - | 37,637,920 | - | 34,554,346 | bound: >= 1 | pass |
| allkeys-lfu | fruitless_logs | lines | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom_other | replies | - | 0 | - | 0 | bound: <= 0 | pass |
| allkeys-lfu | oom_per_million | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom_queues_behind | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | peak_over_held | bytes | - | 4,370 | - | 243,311 | info | info |
| allkeys-lfu | writes | writes | - | 59,470,271 | - | 54,797,888 | bound: >= 1,000,000 | pass |
| allkeys-lru | evicted | keys | - | 36,987,333 | - | 33,642,602 | bound: >= 1 | pass |
| allkeys-lru | fruitless_logs | lines | - | 0 | - | 0 | info | info |
| allkeys-lru | oom | replies | - | 0 | - | 0 | info | info |
| allkeys-lru | oom_other | replies | - | 0 | - | 0 | bound: <= 0 | pass |
| allkeys-lru | oom_per_million | replies | - | 0 | - | 0 | info | info |
| allkeys-lru | oom_queues_behind | replies | - | 0 | - | 0 | info | info |
| allkeys-lru | peak_over_held | bytes | - | 5,972 | - | 180,913 | info | info |
| allkeys-lru | writes | writes | - | 62,850,638 | - | 57,285,571 | bound: >= 1,000,000 | pass |

## 62-probabilistic-types

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| one-key | cf_add_per_s | cmds/s | - | 935,195 | 934,358 | 834,185 | rel: >= 752,307 (10% under 835,897, recorded 834,185 scaled by host speed 1.00x (host))<br>vs_redis: 1.00x Redis <= 1.15x | pass<br>pass |
| one-key | cf_exists_per_s | cmds/s | - | 1,233,845 | 1,138,000 | 1,208,834 | rel: >= 1,090,184 (10% under 1,211,315, recorded 1,208,834 scaled by host speed 1.00x (host))<br>vs_redis: 0.92x Redis <= 1.05x | pass<br>pass |
| one-key | cms_incrby_per_s | cmds/s | - | 1,083,786 | 1,023,045 | 1,032,857 | rel: >= 931,480 (10% under 1,034,977, recorded 1,032,857 scaled by host speed 1.00x (host))<br>vs_redis: 0.94x Redis <= 1.1x | pass<br>pass |
| one-key | cms_query_per_s | cmds/s | - | 1,123,419 | 1,130,341 | 1,086,164 | rel: >= 979,554 (10% under 1,088,394, recorded 1,086,164 scaled by host speed 1.00x (host))<br>vs_redis: 1.01x Redis <= 1.15x | pass<br>pass |
| one-key | tdigest_add_per_s | cmds/s | - | 1,002,533 | 1,052,863 | 1,030,879 | rel: >= 929,695 (10% under 1,032,994, recorded 1,030,879 scaled by host speed 1.00x (host))<br>vs_redis: 1.05x Redis <= 1.2x | pass<br>pass |
| one-key | tdigest_quantile_per_s | cmds/s | - | 1,046,136 | 996,122 | 1,034,635 | rel: >= 933,083 (10% under 1,036,759, recorded 1,034,635 scaled by host speed 1.00x (host))<br>vs_redis: 0.95x Redis <= 1.1x | pass<br>pass |
| one-key | topk_add_per_s | cmds/s | - | 851,638 | 1,130,804 | 854,046 | rel: >= 770,219 (10% under 855,799, recorded 854,046 scaled by host speed 1.00x (host))<br>vs_redis: 1.33x Redis <= 1.5x | pass<br>pass |
| one-key | topk_query_per_s | cmds/s | - | 1,112,190 | 1,185,320 | 1,124,135 | rel: >= 1,013,798 (10% under 1,126,442, recorded 1,124,135 scaled by host speed 1.00x (host))<br>vs_redis: 1.07x Redis <= 1.2x | pass<br>pass |

## Not run this time

`04-long-commands/tokio/dbsize`, `04-long-commands/tokio/del_cmd_ms`, `04-long-commands/tokio/del_probes_stalled`, `04-long-commands/tokio/del_reply`, `04-long-commands/tokio/del_worst_ping_max_ms`, `04-long-commands/tokio/del_worst_ping_ms`, `04-long-commands/tokio/keys_cmd_ms`, `04-long-commands/tokio/keys_probes_stalled`, `04-long-commands/tokio/keys_reply`, `04-long-commands/tokio/keys_worst_ping_max_ms`, `04-long-commands/tokio/keys_worst_ping_ms`, `04-long-commands/tokio/scan_cmd_ms`, `04-long-commands/tokio/scan_probes_stalled`, `04-long-commands/tokio/scan_reply`, `04-long-commands/tokio/scan_worst_ping_max_ms`, `04-long-commands/tokio/scan_worst_ping_ms`, `04-long-commands/uring/dbsize`, `04-long-commands/uring/del_cmd_ms`, `04-long-commands/uring/del_least_worst_ping_ms`, `04-long-commands/uring/del_probes_stalled`, `04-long-commands/uring/del_reply`, `04-long-commands/uring/del_worst_ping_max_ms`, `04-long-commands/uring/del_worst_ping_ms`, `04-long-commands/uring/keys_cmd_ms`, `04-long-commands/uring/keys_least_worst_ping_ms`, `04-long-commands/uring/keys_probes_stalled`, `04-long-commands/uring/keys_reply`, `04-long-commands/uring/keys_worst_ping_max_ms`, `04-long-commands/uring/keys_worst_ping_ms`, `04-long-commands/uring/scan_cmd_ms`, `04-long-commands/uring/scan_least_worst_ping_ms`, `04-long-commands/uring/scan_probes_stalled`, `04-long-commands/uring/scan_reply`, `04-long-commands/uring/scan_worst_ping_max_ms`, `04-long-commands/uring/scan_worst_ping_ms`, `04-long-commands/uring1/dbsize`, `04-long-commands/uring1/del_cmd_ms`, `04-long-commands/uring1/del_get_over_10ms`, `04-long-commands/uring1/del_get_p999_ms`, `04-long-commands/uring1/del_get_worst_ms`, `04-long-commands/uring1/del_multi_cmd_ms`, `04-long-commands/uring1/del_multi_get_over_10ms`, `04-long-commands/uring1/del_multi_get_p999_ms`, `04-long-commands/uring1/del_multi_get_worst_ms`, `04-long-commands/uring1/del_multi_probes_stalled`, `04-long-commands/uring1/del_multi_reply`, `04-long-commands/uring1/del_multi_set_over_10ms`, `04-long-commands/uring1/del_multi_set_p999_ms`, `04-long-commands/uring1/del_multi_set_worst_ms`, `04-long-commands/uring1/del_multi_worst_ping_max_ms`, `04-long-commands/uring1/del_multi_worst_ping_ms`, `04-long-commands/uring1/del_probes_stalled`, `04-long-commands/uring1/del_reply`, `04-long-commands/uring1/del_set_over_10ms`, `04-long-commands/uring1/del_set_p999_ms`, `04-long-commands/uring1/del_set_worst_ms`, `04-long-commands/uring1/del_worst_ping_max_ms`, `04-long-commands/uring1/del_worst_ping_ms`, `04-long-commands/uring1/hgetall_cmd_ms`, `04-long-commands/uring1/hgetall_get_over_10ms`, `04-long-commands/uring1/hgetall_get_p999_ms`, `04-long-commands/uring1/hgetall_get_worst_ms`, `04-long-commands/uring1/hgetall_probes_stalled`, `04-long-commands/uring1/hgetall_reply`, `04-long-commands/uring1/hgetall_set_over_10ms`, `04-long-commands/uring1/hgetall_set_p999_ms`, `04-long-commands/uring1/hgetall_set_worst_ms`, `04-long-commands/uring1/hgetall_worst_ping_max_ms`, `04-long-commands/uring1/hgetall_worst_ping_ms`, `04-long-commands/uring1/keys_cmd_ms`, `04-long-commands/uring1/keys_get_over_10ms`, `04-long-commands/uring1/keys_get_p999_ms`, `04-long-commands/uring1/keys_get_worst_ms`, `04-long-commands/uring1/keys_probes_stalled`, `04-long-commands/uring1/keys_reply`, `04-long-commands/uring1/keys_set_over_10ms`, `04-long-commands/uring1/keys_set_p999_ms`, `04-long-commands/uring1/keys_set_worst_ms`, `04-long-commands/uring1/keys_worst_ping_max_ms`, `04-long-commands/uring1/keys_worst_ping_ms`, `04-long-commands/uring1/scan_cmd_ms`, `04-long-commands/uring1/scan_get_over_10ms`, `04-long-commands/uring1/scan_get_p999_ms`, `04-long-commands/uring1/scan_get_worst_ms`, `04-long-commands/uring1/scan_probes_stalled`, `04-long-commands/uring1/scan_reply`, `04-long-commands/uring1/scan_set_over_10ms`, `04-long-commands/uring1/scan_set_p999_ms`, `04-long-commands/uring1/scan_set_worst_ms`, `04-long-commands/uring1/scan_worst_ping_max_ms`, `04-long-commands/uring1/scan_worst_ping_ms`, `18-mastodon-feed-fanout/default/bytes_per_member`, `18-mastodon-feed-fanout/default/feeds`, `18-mastodon-feed-fanout/default/ops_c200`, `18-mastodon-feed-fanout/default/ops_c500`, `18-mastodon-feed-fanout/default/ops_paced`, `18-mastodon-feed-fanout/default/p99_ms_c200`, `18-mastodon-feed-fanout/default/p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_c200`, `18-mastodon-feed-fanout/default/read_p50_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_paced`, `18-mastodon-feed-fanout/default/read_p99_ms_c200`, `18-mastodon-feed-fanout/default/read_p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p99_ms_paced`, `18-mastodon-feed-fanout/default/used_memory_mib`, `19-hash-memory/plain/bytes_per_field_10`, `19-hash-memory/plain/bytes_per_field_100`, `19-hash-memory/plain/bytes_per_field_1000`, `19-hash-memory/plain/bytes_per_field_100000`, `19-hash-memory/plain/bytes_per_field_3000000`, `19-hash-memory/plain/bytes_per_field_3211264`, `19-hash-memory/plain/bytes_per_field_3211265`, `19-hash-memory/plain/encoding_10`, `19-hash-memory/plain/encoding_100`, `19-hash-memory/plain/encoding_1000`, `19-hash-memory/plain/encoding_100000`, `19-hash-memory/plain/encoding_3000000`, `19-hash-memory/plain/encoding_3211264`, `19-hash-memory/plain/encoding_3211265`, `19-hash-memory/plain/load_100000_s`, `19-hash-memory/plain/load_1000_s`, `19-hash-memory/plain/load_100_s`, `19-hash-memory/plain/load_10_s`, `19-hash-memory/plain/load_3000000_s`, `19-hash-memory/plain/load_3211264_s`, `19-hash-memory/plain/load_3211265_s`, `19-hash-memory/small-table/encoding_small_table`, `19-hash-memory/small-table/load_small_table_s`, `19-hash-memory/small-table/memory_usage_small_table`, `19-hash-memory/small-table/rss_per_key_small_table`, `19-hash-memory/small-table/used_per_key_small_table`, `19-hash-memory/ttl/bytes_per_field_10`, `19-hash-memory/ttl/bytes_per_field_100`, `19-hash-memory/ttl/bytes_per_field_1000`, `19-hash-memory/ttl/bytes_per_field_100000`, `19-hash-memory/ttl/bytes_per_field_3000000`, `19-hash-memory/ttl/bytes_per_field_3211264`, `19-hash-memory/ttl/bytes_per_field_3211265`, `19-hash-memory/ttl/encoding_10`, `19-hash-memory/ttl/encoding_100`, `19-hash-memory/ttl/encoding_1000`, `19-hash-memory/ttl/encoding_100000`, `19-hash-memory/ttl/encoding_3000000`, `19-hash-memory/ttl/encoding_3211264`, `19-hash-memory/ttl/encoding_3211265`, `19-hash-memory/ttl/load_100000_s`, `19-hash-memory/ttl/load_1000_s`, `19-hash-memory/ttl/load_100_s`, `19-hash-memory/ttl/load_10_s`, `19-hash-memory/ttl/load_3000000_s`, `19-hash-memory/ttl/load_3211264_s`, `19-hash-memory/ttl/load_3211265_s`, `20-envoy-ratelimit/default/keys_without_ttl`, `20-envoy-ratelimit/default/ops_c200`, `20-envoy-ratelimit/default/ops_c500`, `20-envoy-ratelimit/default/p99_ms_c200`, `20-envoy-ratelimit/default/p99_ms_c500`, `31-zset-memory/float/bytes_per_member_10`, `31-zset-memory/float/bytes_per_member_100`, `31-zset-memory/float/bytes_per_member_1000`, `31-zset-memory/float/bytes_per_member_100000`, `31-zset-memory/float/bytes_per_member_128`, `31-zset-memory/float/bytes_per_member_129`, `31-zset-memory/float/bytes_per_member_3000000`, `31-zset-memory/float/encoding_10`, `31-zset-memory/float/encoding_100`, `31-zset-memory/float/encoding_1000`, `31-zset-memory/float/encoding_100000`, `31-zset-memory/float/encoding_128`, `31-zset-memory/float/encoding_129`, `31-zset-memory/float/encoding_3000000`, `31-zset-memory/float/load_100000_s`, `31-zset-memory/float/load_1000_s`, `31-zset-memory/float/load_100_s`, `31-zset-memory/float/load_10_s`, `31-zset-memory/float/load_128_s`, `31-zset-memory/float/load_129_s`, `31-zset-memory/float/load_3000000_s`, `31-zset-memory/int/bytes_per_member_10`, `31-zset-memory/int/bytes_per_member_100`, `31-zset-memory/int/bytes_per_member_1000`, `31-zset-memory/int/bytes_per_member_100000`, `31-zset-memory/int/bytes_per_member_128`, `31-zset-memory/int/bytes_per_member_129`, `31-zset-memory/int/bytes_per_member_3000000`, `31-zset-memory/int/encoding_10`, `31-zset-memory/int/encoding_100`, `31-zset-memory/int/encoding_1000`, `31-zset-memory/int/encoding_100000`, `31-zset-memory/int/encoding_128`, `31-zset-memory/int/encoding_129`, `31-zset-memory/int/encoding_3000000`, `31-zset-memory/int/load_100000_s`, `31-zset-memory/int/load_1000_s`, `31-zset-memory/int/load_100_s`, `31-zset-memory/int/load_10_s`, `31-zset-memory/int/load_128_s`, `31-zset-memory/int/load_129_s`, `31-zset-memory/int/load_3000000_s`, `34-kong-ratelimit/default/eval_plain_keys_without_ttl`, `34-kong-ratelimit/default/eval_plain_ops_c200`, `34-kong-ratelimit/default/eval_plain_ops_c500`, `34-kong-ratelimit/default/eval_plain_p99_ms_c200`, `34-kong-ratelimit/default/eval_plain_p99_ms_c500`, `34-kong-ratelimit/default/eval_tag_keys_without_ttl`, `34-kong-ratelimit/default/eval_tag_ops_c200`, `34-kong-ratelimit/default/eval_tag_ops_c500`, `34-kong-ratelimit/default/eval_tag_p99_ms_c200`, `34-kong-ratelimit/default/eval_tag_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_plain_ops_c200`, `34-kong-ratelimit/default/evalsha_plain_ops_c500`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_tag_ops_c200`, `34-kong-ratelimit/default/evalsha_tag_ops_c500`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c500`, `34-kong-ratelimit/serial/eval_plain_keys_without_ttl`, `34-kong-ratelimit/serial/eval_plain_ops_c200`, `34-kong-ratelimit/serial/eval_plain_ops_c500`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c200`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c500`, `34-kong-ratelimit/serial/eval_tag_keys_without_ttl`, `34-kong-ratelimit/serial/eval_tag_ops_c200`, `34-kong-ratelimit/serial/eval_tag_ops_c500`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c200`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_plain_ops_c200`, `34-kong-ratelimit/serial/evalsha_plain_ops_c500`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_tag_ops_c200`, `34-kong-ratelimit/serial/evalsha_tag_ops_c500`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c500`, `36-litellm-ratelimit/default/keys_without_ttl`, `36-litellm-ratelimit/default/parallel_key_team_ops_c200`, `36-litellm-ratelimit/default/parallel_key_team_ops_c500`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/request_mix_ops_c200`, `36-litellm-ratelimit/default/request_mix_ops_c500`, `36-litellm-ratelimit/default/request_mix_p99_ms_c200`, `36-litellm-ratelimit/default/request_mix_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_ops_c200`, `36-litellm-ratelimit/default/rpm_key_ops_c500`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_team_ops_c200`, `36-litellm-ratelimit/default/rpm_key_team_ops_c500`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/tpm_key_team_ops_c200`, `36-litellm-ratelimit/default/tpm_key_team_ops_c500`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c500`, `38-centrifuge-history/default/list_add_many_per_s`, `38-centrifuge-history/default/list_add_one_per_s`, `38-centrifuge-history/default/list_read_many_per_s`, `38-centrifuge-history/default/list_read_one_per_s`, `38-centrifuge-history/default/stream_add_many_per_s`, `38-centrifuge-history/default/stream_add_one_per_s`, `38-centrifuge-history/default/xrange_many_per_s`, `38-centrifuge-history/default/xrange_one_per_s`, `38-centrifuge-history/default/xrevrange_many_per_s`, `38-centrifuge-history/default/xrevrange_one_per_s`, `38-centrifuge-history/threads4/list_add_many_per_s`, `38-centrifuge-history/threads4/list_add_one_per_s`, `38-centrifuge-history/threads4/list_read_many_per_s`, `38-centrifuge-history/threads4/list_read_one_per_s`, `38-centrifuge-history/threads4/stream_add_many_per_s`, `38-centrifuge-history/threads4/stream_add_one_per_s`, `38-centrifuge-history/threads4/xrange_many_per_s`, `38-centrifuge-history/threads4/xrange_one_per_s`, `38-centrifuge-history/threads4/xrevrange_many_per_s`, `38-centrifuge-history/threads4/xrevrange_one_per_s`, `39-bgsave-strings/mixed/bgsave_ok`, `39-bgsave-strings/mixed/bgsave_s`, `39-bgsave-strings/mixed/fits_1_5gib`, `39-bgsave-strings/mixed/idle_mib`, `39-bgsave-strings/mixed/peak_mib`, `39-bgsave-strings/mixed/peak_x_idle`, `39-bgsave-strings/mixed/writes`, `39-bgsave-strings/small64/bgsave_ok`, `39-bgsave-strings/small64/bgsave_s`, `39-bgsave-strings/small64/fits_1_5gib`, `39-bgsave-strings/small64/idle_mib`, `39-bgsave-strings/small64/peak_mib`, `39-bgsave-strings/small64/peak_x_idle`, `39-bgsave-strings/small64/writes`, `40-wp-object-cache/d2048/bytes_per_key`, `40-wp-object-cache/d2048/get_p50_ms`, `40-wp-object-cache/d2048/get_p99_ms`, `40-wp-object-cache/d2048/get_rps`, `40-wp-object-cache/d2048/keys`, `40-wp-object-cache/d2048/rss_mib`, `40-wp-object-cache/d2048/set_p50_ms`, `40-wp-object-cache/d2048/set_p99_ms`, `40-wp-object-cache/d2048/set_rps`, `40-wp-object-cache/d2048/used_memory_mib`, `40-wp-object-cache/d512/bytes_per_key`, `40-wp-object-cache/d512/get_p50_ms`, `40-wp-object-cache/d512/get_p99_ms`, `40-wp-object-cache/d512/get_rps`, `40-wp-object-cache/d512/keys`, `40-wp-object-cache/d512/rss_mib`, `40-wp-object-cache/d512/set_p50_ms`, `40-wp-object-cache/d512/set_p99_ms`, `40-wp-object-cache/d512/set_rps`, `40-wp-object-cache/d512/used_memory_mib`, `41-ft-hnsw-vs-redis/d384/build_docs_per_s`, `41-ft-hnsw-vs-redis/d384/narrow_default_qps`, `41-ft-hnsw-vs-redis/d384/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_default_qps`, `41-ft-hnsw-vs-redis/d384/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef100_qps`, `41-ft-hnsw-vs-redis/d384/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef200_qps`, `41-ft-hnsw-vs-redis/d384/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef50_qps`, `41-ft-hnsw-vs-redis/d384/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d384/peak_rss_mib`, `41-ft-hnsw-vs-redis/d384/wide_default_qps`, `41-ft-hnsw-vs-redis/d384/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/build_docs_per_s`, `41-ft-hnsw-vs-redis/d64/knn_max_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/knn_p99_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/narrow_default_qps`, `41-ft-hnsw-vs-redis/d64/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_default_qps`, `41-ft-hnsw-vs-redis/d64/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef100_qps`, `41-ft-hnsw-vs-redis/d64/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef200_qps`, `41-ft-hnsw-vs-redis/d64/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef50_qps`, `41-ft-hnsw-vs-redis/d64/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/peak_rss_mib`, `41-ft-hnsw-vs-redis/d64/wide_default_qps`, `41-ft-hnsw-vs-redis/d64/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef50_recall_at_10`, `42-alone-scripts-mix/default/appwrite_ops_c200`, `42-alone-scripts-mix/default/appwrite_ops_c500`, `42-alone-scripts-mix/default/appwrite_p50_ms_c200`, `42-alone-scripts-mix/default/appwrite_p50_ms_c500`, `42-alone-scripts-mix/default/appwrite_p999_ms_c200`, `42-alone-scripts-mix/default/appwrite_p999_ms_c500`, `42-alone-scripts-mix/default/appwrite_p99_ms_c200`, `42-alone-scripts-mix/default/appwrite_p99_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_ops_c200`, `42-alone-scripts-mix/default/appwrite_tag_ops_c500`, `42-alone-scripts-mix/default/appwrite_tag_p50_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p50_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_p999_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p999_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_p99_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p99_ms_c500`, `42-alone-scripts-mix/default/cad_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/cad_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/cad_ops_c200`, `42-alone-scripts-mix/default/cad_ops_c500`, `42-alone-scripts-mix/default/cad_p50_ms_c200`, `42-alone-scripts-mix/default/cad_p50_ms_c500`, `42-alone-scripts-mix/default/cad_p999_ms_c200`, `42-alone-scripts-mix/default/cad_p999_ms_c500`, `42-alone-scripts-mix/default/cad_p99_ms_c200`, `42-alone-scripts-mix/default/cad_p99_ms_c500`, `42-alone-scripts-mix/default/cad_tag_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/cad_tag_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/cad_tag_ops_c200`, `42-alone-scripts-mix/default/cad_tag_ops_c500`, `42-alone-scripts-mix/default/cad_tag_p50_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p50_ms_c500`, `42-alone-scripts-mix/default/cad_tag_p999_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p999_ms_c500`, `42-alone-scripts-mix/default/cad_tag_p99_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/nextcloud_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_ops_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_ops_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p50_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p50_ms_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p999_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p999_ms_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p99_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_ops_c200`, `42-alone-scripts-mix/default/nextcloud_ops_c500`, `42-alone-scripts-mix/default/nextcloud_p50_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p50_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p999_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p999_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p99_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p99_over_noscript_c200`, `42-alone-scripts-mix/default/nextcloud_p99_over_noscript_c500`, `42-alone-scripts-mix/default/superset_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/superset_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/superset_ops_c200`, `42-alone-scripts-mix/default/superset_ops_c500`, `42-alone-scripts-mix/default/superset_p50_ms_c200`, `42-alone-scripts-mix/default/superset_p50_ms_c500`, `42-alone-scripts-mix/default/superset_p999_ms_c200`, `42-alone-scripts-mix/default/superset_p999_ms_c500`, `42-alone-scripts-mix/default/superset_p99_ms_c200`, `42-alone-scripts-mix/default/superset_p99_ms_c500`, `43-slab-churn/b100-c10/load_rss_mib`, `43-slab-churn/b100-c10/load_used_mib`, `43-slab-churn/b100-c10/peak_rss_mib`, `43-slab-churn/b100-c10/peak_vs_off`, `43-slab-churn/b100-c10/peak_x_load`, `43-slab-churn/b100-c10/peak_x_load_off`, `43-slab-churn/b100-c10/settled_rss_mib`, `43-slab-churn/b100-c10/settled_used_mib`, `43-slab-churn/b100-c10/settled_x_load`, `43-slab-churn/b100-c20/load_rss_mib`, `43-slab-churn/b100-c20/load_used_mib`, `43-slab-churn/b100-c20/peak_rss_mib`, `43-slab-churn/b100-c20/peak_vs_off`, `43-slab-churn/b100-c20/peak_x_load`, `43-slab-churn/b100-c20/peak_x_load_off`, `43-slab-churn/b100-c20/settled_rss_mib`, `43-slab-churn/b100-c20/settled_used_mib`, `43-slab-churn/b100-c20/settled_x_load`, `43-slab-churn/kb1-c10/load_rss_mib`, `43-slab-churn/kb1-c10/load_used_mib`, `43-slab-churn/kb1-c10/peak_rss_mib`, `43-slab-churn/kb1-c10/peak_vs_off`, `43-slab-churn/kb1-c10/peak_x_load`, `43-slab-churn/kb1-c10/peak_x_load_off`, `43-slab-churn/kb1-c10/settled_rss_mib`, `43-slab-churn/kb1-c10/settled_used_mib`, `43-slab-churn/kb1-c10/settled_x_load`, `43-slab-churn/kb1-c20/load_rss_mib`, `43-slab-churn/kb1-c20/load_used_mib`, `43-slab-churn/kb1-c20/peak_rss_mib`, `43-slab-churn/kb1-c20/peak_vs_off`, `43-slab-churn/kb1-c20/peak_x_load`, `43-slab-churn/kb1-c20/peak_x_load_off`, `43-slab-churn/kb1-c20/settled_rss_mib`, `43-slab-churn/kb1-c20/settled_used_mib`, `43-slab-churn/kb1-c20/settled_x_load`, `43-slab-churn/mixed-c10/load_rss_mib`, `43-slab-churn/mixed-c10/load_used_mib`, `43-slab-churn/mixed-c10/peak_rss_mib`, `43-slab-churn/mixed-c10/peak_x_load`, `43-slab-churn/mixed-c10/settled_rss_mib`, `43-slab-churn/mixed-c10/settled_used_mib`, `43-slab-churn/mixed-c10/settled_x_load`, `43-slab-churn/mixed-c20/load_rss_mib`, `43-slab-churn/mixed-c20/load_used_mib`, `43-slab-churn/mixed-c20/peak_rss_mib`, `43-slab-churn/mixed-c20/peak_x_load`, `43-slab-churn/mixed-c20/settled_rss_mib`, `43-slab-churn/mixed-c20/settled_used_mib`, `43-slab-churn/mixed-c20/settled_x_load`, `43-slab-churn/pass-latency/get_ops_per_s_pass`, `43-slab-churn/pass-latency/get_p999_ms`, `43-slab-churn/pass-latency/get_p99_excess_ms`, `43-slab-churn/pass-latency/get_p99_idle_ms`, `43-slab-churn/pass-latency/get_p99_ms`, `43-slab-churn/pass-latency/get_p99_pass_over_idle`, `43-slab-churn/pass-latency/pass_s`, `43-slab-churn/pass-latency/set_ops_per_s_pass`, `43-slab-churn/pass-latency/set_p999_ms`, `43-slab-churn/pass-latency/set_p99_excess_ms`, `43-slab-churn/pass-latency/set_p99_idle_ms`, `43-slab-churn/pass-latency/set_p99_ms`, `43-slab-churn/pass-latency/set_p99_pass_over_idle`, `43-slab-churn/snapshot/bgsave_rss_mib`, `43-slab-churn/snapshot/final_rss_mib`, `43-slab-churn/snapshot/final_used_mib`, `43-slab-churn/snapshot/final_x_used`, `43-slab-churn/snapshot/load_rss_mib`, `43-slab-churn/snapshot/peak_rss_mib`, `43-slab-churn/snapshot/rewrite_rss_mib`, `44-vector-sets-hnsw/glove100_100k/bytes_per_vector`, `44-vector-sets-hnsw/glove100_100k/graph_ready_s`, `44-vector-sets-hnsw/glove100_100k/recall_at_10`, `44-vector-sets-hnsw/glove100_100k/vadd_per_s`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c8`, `44-vector-sets-hnsw/laion768_100k/bytes_per_vector`, `44-vector-sets-hnsw/laion768_100k/graph_ready_s`, `44-vector-sets-hnsw/laion768_100k/recall_at_10`, `44-vector-sets-hnsw/laion768_100k/vadd_per_s`, `44-vector-sets-hnsw/laion768_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/laion768_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/laion768_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/laion768_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/laion768_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/laion768_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/laion768_100k/vsim_qps_c1`, `44-vector-sets-hnsw/laion768_100k/vsim_qps_c50`, `44-vector-sets-hnsw/laion768_100k/vsim_qps_c8`, `44-vector-sets-hnsw/laion768_100k_noquant/bytes_per_vector`, `44-vector-sets-hnsw/laion768_100k_noquant/graph_ready_s`, `44-vector-sets-hnsw/laion768_100k_noquant/recall_at_10`, `44-vector-sets-hnsw/laion768_100k_noquant/vadd_per_s`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_p50_ms_c1`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_p50_ms_c50`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_p50_ms_c8`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_p99_ms_c1`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_p99_ms_c50`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_p99_ms_c8`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_qps_c1`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_qps_c50`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k/recall_at_10`, `44-vector-sets-hnsw/sift128_100k/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k_default/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k_default/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k_default/recall_at_10`, `44-vector-sets-hnsw/sift128_100k_default/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k_noquant/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k_noquant/recall_at_10`, `44-vector-sets-hnsw/sift128_100k_noquant/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_10k/bytes_per_vector`, `44-vector-sets-hnsw/sift128_10k/graph_ready_s`, `44-vector-sets-hnsw/sift128_10k/recall_at_10`, `44-vector-sets-hnsw/sift128_10k/vadd_per_s`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_1m/bytes_per_vector`, `44-vector-sets-hnsw/sift128_1m/graph_ready_s`, `44-vector-sets-hnsw/sift128_1m/recall_at_10`, `44-vector-sets-hnsw/sift128_1m/vadd_per_s`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c8`, `46-values-near-slab-limits/near-2k/cpu_step_2016_2028`, `46-values-near-slab-limits/near-2k/cpu_us_1900`, `46-values-near-slab-limits/near-2k/cpu_us_2000`, `46-values-near-slab-limits/near-2k/cpu_us_2016`, `46-values-near-slab-limits/near-2k/cpu_us_2028`, `46-values-near-slab-limits/near-2k/cpu_us_2100`, `46-values-near-slab-limits/near-2k/cpu_us_2200`, `46-values-near-slab-limits/near-2k/rss_b_1900`, `46-values-near-slab-limits/near-2k/rss_b_2000`, `46-values-near-slab-limits/near-2k/rss_b_2016`, `46-values-near-slab-limits/near-2k/rss_b_2028`, `46-values-near-slab-limits/near-2k/rss_b_2100`, `46-values-near-slab-limits/near-2k/rss_b_2200`, `46-values-near-slab-limits/near-2k/set_kops_1900`, `46-values-near-slab-limits/near-2k/set_kops_2000`, `46-values-near-slab-limits/near-2k/set_kops_2016`, `46-values-near-slab-limits/near-2k/set_kops_2028`, `46-values-near-slab-limits/near-2k/set_kops_2100`, `46-values-near-slab-limits/near-2k/set_kops_2200`, `46-values-near-slab-limits/near-2k/step_2016_2028`, `46-values-near-slab-limits/near-2k/used_b_1900`, `46-values-near-slab-limits/near-2k/used_b_2000`, `46-values-near-slab-limits/near-2k/used_b_2016`, `46-values-near-slab-limits/near-2k/used_b_2028`, `46-values-near-slab-limits/near-2k/used_b_2100`, `46-values-near-slab-limits/near-2k/used_b_2200`, `46-values-near-slab-limits/near-2k/worst_overhead_pct`, `46-values-near-slab-limits/near-4k/cpu_step_4048_4056`, `46-values-near-slab-limits/near-4k/cpu_step_4064_4072`, `46-values-near-slab-limits/near-4k/cpu_step_4088_4100`, `46-values-near-slab-limits/near-4k/cpu_us_3500`, `46-values-near-slab-limits/near-4k/cpu_us_3600`, `46-values-near-slab-limits/near-4k/cpu_us_3700`, `46-values-near-slab-limits/near-4k/cpu_us_3800`, `46-values-near-slab-limits/near-4k/cpu_us_3900`, `46-values-near-slab-limits/near-4k/cpu_us_4000`, `46-values-near-slab-limits/near-4k/cpu_us_4048`, `46-values-near-slab-limits/near-4k/cpu_us_4056`, `46-values-near-slab-limits/near-4k/cpu_us_4064`, `46-values-near-slab-limits/near-4k/cpu_us_4072`, `46-values-near-slab-limits/near-4k/cpu_us_4088`, `46-values-near-slab-limits/near-4k/cpu_us_4100`, `46-values-near-slab-limits/near-4k/cpu_us_4200`, `46-values-near-slab-limits/near-4k/cpu_us_4300`, `46-values-near-slab-limits/near-4k/cpu_us_4400`, `46-values-near-slab-limits/near-4k/cpu_us_4500`, `46-values-near-slab-limits/near-4k/rss_b_3500`, `46-values-near-slab-limits/near-4k/rss_b_3600`, `46-values-near-slab-limits/near-4k/rss_b_3700`, `46-values-near-slab-limits/near-4k/rss_b_3800`, `46-values-near-slab-limits/near-4k/rss_b_3900`, `46-values-near-slab-limits/near-4k/rss_b_4000`, `46-values-near-slab-limits/near-4k/rss_b_4048`, `46-values-near-slab-limits/near-4k/rss_b_4056`, `46-values-near-slab-limits/near-4k/rss_b_4064`, `46-values-near-slab-limits/near-4k/rss_b_4072`, `46-values-near-slab-limits/near-4k/rss_b_4088`, `46-values-near-slab-limits/near-4k/rss_b_4100`, `46-values-near-slab-limits/near-4k/rss_b_4200`, `46-values-near-slab-limits/near-4k/rss_b_4300`, `46-values-near-slab-limits/near-4k/rss_b_4400`, `46-values-near-slab-limits/near-4k/rss_b_4500`, `46-values-near-slab-limits/near-4k/set_kops_3500`, `46-values-near-slab-limits/near-4k/set_kops_3600`, `46-values-near-slab-limits/near-4k/set_kops_3700`, `46-values-near-slab-limits/near-4k/set_kops_3800`, `46-values-near-slab-limits/near-4k/set_kops_3900`, `46-values-near-slab-limits/near-4k/set_kops_4000`, `46-values-near-slab-limits/near-4k/set_kops_4048`, `46-values-near-slab-limits/near-4k/set_kops_4056`, `46-values-near-slab-limits/near-4k/set_kops_4064`, `46-values-near-slab-limits/near-4k/set_kops_4072`, `46-values-near-slab-limits/near-4k/set_kops_4088`, `46-values-near-slab-limits/near-4k/set_kops_4100`, `46-values-near-slab-limits/near-4k/set_kops_4200`, `46-values-near-slab-limits/near-4k/set_kops_4300`, `46-values-near-slab-limits/near-4k/set_kops_4400`, `46-values-near-slab-limits/near-4k/set_kops_4500`, `46-values-near-slab-limits/near-4k/step_4048_4056`, `46-values-near-slab-limits/near-4k/step_4064_4072`, `46-values-near-slab-limits/near-4k/step_4088_4100`, `46-values-near-slab-limits/near-4k/used_b_3500`, `46-values-near-slab-limits/near-4k/used_b_3600`, `46-values-near-slab-limits/near-4k/used_b_3700`, `46-values-near-slab-limits/near-4k/used_b_3800`, `46-values-near-slab-limits/near-4k/used_b_3900`, `46-values-near-slab-limits/near-4k/used_b_4000`, `46-values-near-slab-limits/near-4k/used_b_4048`, `46-values-near-slab-limits/near-4k/used_b_4056`, `46-values-near-slab-limits/near-4k/used_b_4064`, `46-values-near-slab-limits/near-4k/used_b_4072`, `46-values-near-slab-limits/near-4k/used_b_4088`, `46-values-near-slab-limits/near-4k/used_b_4100`, `46-values-near-slab-limits/near-4k/used_b_4200`, `46-values-near-slab-limits/near-4k/used_b_4300`, `46-values-near-slab-limits/near-4k/used_b_4400`, `46-values-near-slab-limits/near-4k/used_b_4500`, `46-values-near-slab-limits/near-4k/worst_overhead_pct`, `46-values-near-slab-limits/near-max/cpu_step_26192_26208`, `46-values-near-slab-limits/near-max/cpu_us_24000`, `46-values-near-slab-limits/near-max/cpu_us_25000`, `46-values-near-slab-limits/near-max/cpu_us_26000`, `46-values-near-slab-limits/near-max/cpu_us_26192`, `46-values-near-slab-limits/near-max/cpu_us_26208`, `46-values-near-slab-limits/near-max/cpu_us_27000`, `46-values-near-slab-limits/near-max/cpu_us_28000`, `46-values-near-slab-limits/near-max/rss_b_24000`, `46-values-near-slab-limits/near-max/rss_b_25000`, `46-values-near-slab-limits/near-max/rss_b_26000`, `46-values-near-slab-limits/near-max/rss_b_26192`, `46-values-near-slab-limits/near-max/rss_b_26208`, `46-values-near-slab-limits/near-max/rss_b_27000`, `46-values-near-slab-limits/near-max/rss_b_28000`, `46-values-near-slab-limits/near-max/set_kops_24000`, `46-values-near-slab-limits/near-max/set_kops_25000`, `46-values-near-slab-limits/near-max/set_kops_26000`, `46-values-near-slab-limits/near-max/set_kops_26192`, `46-values-near-slab-limits/near-max/set_kops_26208`, `46-values-near-slab-limits/near-max/set_kops_27000`, `46-values-near-slab-limits/near-max/set_kops_28000`, `46-values-near-slab-limits/near-max/step_26192_26208`, `46-values-near-slab-limits/near-max/used_b_24000`, `46-values-near-slab-limits/near-max/used_b_25000`, `46-values-near-slab-limits/near-max/used_b_26000`, `46-values-near-slab-limits/near-max/used_b_26192`, `46-values-near-slab-limits/near-max/used_b_26208`, `46-values-near-slab-limits/near-max/used_b_27000`, `46-values-near-slab-limits/near-max/used_b_28000`, `46-values-near-slab-limits/near-max/worst_overhead_pct`, `49-request-response/tokio4/c16_client_cpus`, `49-request-response/tokio4/c16_ops_per_s`, `49-request-response/tokio4/c16_p50_us`, `49-request-response/tokio4/c16_p99_us`, `49-request-response/tokio4/c16_server_cpus`, `49-request-response/tokio4/c1_client_cpus`, `49-request-response/tokio4/c1_ops_per_s`, `49-request-response/tokio4/c1_p50_us`, `49-request-response/tokio4/c1_p99_us`, `49-request-response/tokio4/c1_server_cpus`, `49-request-response/tokio4/c48_client_cpus`, `49-request-response/tokio4/c48_ops_per_s`, `49-request-response/tokio4/c48_p50_us`, `49-request-response/tokio4/c48_p99_us`, `49-request-response/tokio4/c48_server_cpus`, `49-request-response/tokio4/c4_client_cpus`, `49-request-response/tokio4/c4_ops_per_s`, `49-request-response/tokio4/c4_p50_us`, `49-request-response/tokio4/c4_p99_us`, `49-request-response/tokio4/c4_server_cpus`, `49-request-response/tokio4/c500_client_cpus`, `49-request-response/tokio4/c500_ops_per_s`, `49-request-response/tokio4/c500_p50_us`, `49-request-response/tokio4/c500_p99_us`, `49-request-response/tokio4/c500_server_cpus`, `49-request-response/tokio8/c16_client_cpus`, `49-request-response/tokio8/c16_ops_per_s`, `49-request-response/tokio8/c16_p50_us`, `49-request-response/tokio8/c16_p99_us`, `49-request-response/tokio8/c16_server_cpus`, `49-request-response/tokio8/c1_client_cpus`, `49-request-response/tokio8/c1_ops_per_s`, `49-request-response/tokio8/c1_p50_us`, `49-request-response/tokio8/c1_p99_us`, `49-request-response/tokio8/c1_server_cpus`, `49-request-response/tokio8/c48_client_cpus`, `49-request-response/tokio8/c48_ops_per_s`, `49-request-response/tokio8/c48_p50_us`, `49-request-response/tokio8/c48_p99_us`, `49-request-response/tokio8/c48_server_cpus`, `49-request-response/tokio8/c4_client_cpus`, `49-request-response/tokio8/c4_ops_per_s`, `49-request-response/tokio8/c4_p50_us`, `49-request-response/tokio8/c4_p99_us`, `49-request-response/tokio8/c4_server_cpus`, `49-request-response/tokio8/c500_client_cpus`, `49-request-response/tokio8/c500_ops_per_s`, `49-request-response/tokio8/c500_p50_us`, `49-request-response/tokio8/c500_p99_us`, `49-request-response/tokio8/c500_server_cpus`, `49-request-response/uring4/c16_client_cpus`, `49-request-response/uring4/c16_ops_per_s`, `49-request-response/uring4/c16_p50_us`, `49-request-response/uring4/c16_p99_us`, `49-request-response/uring4/c16_server_cpus`, `49-request-response/uring4/c1_client_cpus`, `49-request-response/uring4/c1_ops_per_s`, `49-request-response/uring4/c1_p50_us`, `49-request-response/uring4/c1_p99_us`, `49-request-response/uring4/c1_server_cpus`, `49-request-response/uring4/c48_client_cpus`, `49-request-response/uring4/c48_ops_per_s`, `49-request-response/uring4/c48_p50_us`, `49-request-response/uring4/c48_p99_us`, `49-request-response/uring4/c48_server_cpus`, `49-request-response/uring4/c4_client_cpus`, `49-request-response/uring4/c4_ops_per_s`, `49-request-response/uring4/c4_p50_us`, `49-request-response/uring4/c4_p99_us`, `49-request-response/uring4/c4_server_cpus`, `49-request-response/uring4/c500_client_cpus`, `49-request-response/uring4/c500_ops_per_s`, `49-request-response/uring4/c500_p50_us`, `49-request-response/uring4/c500_p99_us`, `49-request-response/uring4/c500_server_cpus`, `50-keys-wildcard/uring4/get_max_scan_ms`, `50-keys-wildcard/uring4/get_ops_noscan`, `50-keys-wildcard/uring4/get_ops_scan`, `50-keys-wildcard/uring4/get_p999_noscan_ms`, `50-keys-wildcard/uring4/get_p999_scan_ms`, `50-keys-wildcard/uring4/get_p99_scan_ms`, `50-keys-wildcard/uring4/keys_ms`, `50-keys-wildcard/uring4/keys_scan_ms`, `51-filtered-flat-knn/flat1536/big_c64_lookups_per_s`, `51-filtered-flat-knn/flat1536/big_c64_p99_ms`, `51-filtered-flat-knn/flat1536/big_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/big_c8_p99_ms`, `51-filtered-flat-knn/flat1536/load_docs_per_s`, `51-filtered-flat-knn/flat1536/none_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/none_c8_p99_ms`, `51-filtered-flat-knn/flat1536/small_c64_lookups_per_s`, `51-filtered-flat-knn/flat1536/small_c64_p99_ms`, `51-filtered-flat-knn/flat1536/small_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/small_c8_p99_ms`, `51-filtered-flat-knn/flat1536/used_memory_per_doc`, `51-filtered-flat-knn/flat1536/wrong_top5`, `54-yii2-mutex/uring4/eval_p50_us`, `54-yii2-mutex/uring4/eval_p99_us`, `54-yii2-mutex/uring4/ops_per_s`, `54-yii2-mutex/uring4/server_cpus`, `54-yii2-mutex/uring4/set_p50_us`, `54-yii2-mutex/uring4/set_p99_us`, `56-burst-between-commands/tokio/burst_cpu_us`, `56-burst-between-commands/tokio/burst_reads`, `56-burst-between-commands/tokio/slow_cpu_us`, `56-burst-between-commands/uring/burst_cpu_us`, `56-burst-between-commands/uring/burst_reads`, `56-burst-between-commands/uring/slow_cpu_us`, `63-scripts-one-key/uring2/hot_eval_ops`, `63-scripts-one-key/uring2/hot_eval_p50_us`, `63-scripts-one-key/uring2/hot_eval_p99_us`, `63-scripts-one-key/uring2/hot_evalsha_ops`, `63-scripts-one-key/uring2/hot_evalsha_p50_us`, `63-scripts-one-key/uring2/hot_evalsha_p99_us`, `63-scripts-one-key/uring2/keys_ops`, `63-scripts-one-key/uring2/keys_p50_us`, `63-scripts-one-key/uring2/keys_p99_us`, `63-scripts-one-key/uring2/tags_ops`, `63-scripts-one-key/uring2/tags_p50_us`, `63-scripts-one-key/uring2/tags_p99_us`, `63-scripts-one-key/uring4/hot_eval_ops`, `63-scripts-one-key/uring4/hot_eval_p50_us`, `63-scripts-one-key/uring4/hot_eval_p99_us`, `63-scripts-one-key/uring4/hot_evalsha_ops`, `63-scripts-one-key/uring4/hot_evalsha_p50_us`, `63-scripts-one-key/uring4/hot_evalsha_p99_us`, `63-scripts-one-key/uring4/keys_ops`, `63-scripts-one-key/uring4/keys_p50_us`, `63-scripts-one-key/uring4/keys_p99_us`, `63-scripts-one-key/uring4/tags_ops`, `63-scripts-one-key/uring4/tags_p50_us`, `63-scripts-one-key/uring4/tags_p99_us`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_hits`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_server_us`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_hits`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_server_us`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_hits`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_server_us`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_hits`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_server_us`, `64-ft-and-small-large/gorse-1m/index_bytes_per_doc`, `64-ft-and-small-large/gorse-1m/load_docs_per_s`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_hits`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_server_us`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_hits`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_server_us`, `64-ft-and-small-large/gorse-1m/rec_sort_hits`, `64-ft-and-small-large/gorse-1m/rec_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_sort_server_us`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_hits`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_server_us`, `64-ft-and-small-large/gorse-1m/subset_sort_hits`, `64-ft-and-small-large/gorse-1m/subset_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/subset_sort_server_us`, `64-ft-and-small-large/gorse-1m/u2u_match_hits`, `64-ft-and-small-large/gorse-1m/u2u_match_p50_ms`, `64-ft-and-small-large/gorse-1m/u2u_match_server_us`

