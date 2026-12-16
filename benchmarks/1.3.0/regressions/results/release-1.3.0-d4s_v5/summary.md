# Regression suite: release-1.3.0-d4s_v5

Verdict: **REGRESSED** (6 failed)

- WARN: candidate was built by rustc 1.100.1 and v1_2_2 by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2
- WARN: candidate_full was built by rustc 1.100.1 and v1_2_2_full by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2

- Machine: Standard_D4s_v5, 4 vCPU, Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz, kernel 7.0.0-1017-azure, glibc 2.39
- CPU: recorded on INTEL(R) XEON(R) PLATINUM 8573C / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz / Intel(R) Xeon(R) Platinum 8473C; now Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz
- calibration (indicative only): 96.5 ms for a fixed sha256 loop, 4 cores
- Client: Python 3.12.3, redis-py 5.2.1
- v1_2_2: `kividb 1.2.2`, sha256 `38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e`, rustc 1.100.0
- candidate: `kividb 1.3.0 (default build: no Lua, no TLS)`, sha256 `dd35dcacc0e048e33021f8d23642ef51985a86c0a3a6f762fa71817fd45e610d`, rustc 1.100.1
- redis: `Redis server v=8.10.2 sha=00000000:1 malloc=jemalloc-5.3.0 bits=64 build=75a9b36b1f0aa00`, sha256 `b0cd304980112fa6cd8dced524fdd6b136fd8efb802f5cf9e81610051a11891c`
- v1_2_2_full: `kividb 1.2.2`, sha256 `ac5e05fe1274fd1167780e512bc03aa103340f42525a2cef4a2a762e47317ad5`, rustc 1.100.0
- candidate_full: `kividb 1.3.0 (full build: Lua, TLS)`, sha256 `867b74c4717defc95d0cf6b2004dd6b1d60ae6491ac35cd0c1f3e214d5af554c`, rustc 1.100.1
- not run, need more CPUs than this machine's 4 (run them with --min-cpus-only on one that big): 04-long-commands (8), 18-mastodon-feed-fanout (8), 19-hash-memory (8), 20-envoy-ratelimit (8), 31-zset-memory (8), 34-kong-ratelimit (8), 36-litellm-ratelimit (8), 38-centrifuge-history (8), 39-bgsave-strings (8), 40-wp-object-cache (8), 41-ft-hnsw-vs-redis (8), 42-alone-scripts-mix (8), 43-slab-churn (8), 44-vector-sets-hnsw (8), 46-values-near-slab-limits (8), 49-request-response (8), 50-keys-wildcard (8), 51-filtered-flat-knn (8), 54-yii2-mutex (8), 56-burst-between-commands (8), 63-scripts-one-key (8), 64-ft-and-small-large (8)
- candidate commit: `d013eed5`
- date: 2026-12-11; FULL=1, SCALE=1
- run time: 01-scan-match 114s, 02-growth-ping 692s, 03-give-back 196s, 05-stream-memory 108s, 06-stream-consumers 26s, 07-save-ping 11s, 08-ft-info 57s, 09-vector-sets 186s, 10-redisvl 11s, 11-migrate-conns 3s, 12-search-fanout 4s, 13-cluster-reshard 488s, 14-sinter-big-small 360s, 15-brpop-many-keys 348s, 16-random-sample 71s, 17-set-memory 265s, 21-list-memory 246s, 22-scan-large-count 40s, 23-pubsub-pattern-fanout 136s, 24-snapshot-size 435s, 25-centrifuge-scripts-publish 362s, 26-vector-sets-ann 604s, 27-ratelimit-restarted 762s, 28-ft-hnsw 579s, 29-unpipelined-commands 964s, 30-script-call-cost 550s, 32-default-threads 670s, 33-ft-aggregate-groupby 142s, 35-tokio-pipelined-reads 117s, 37-zrandmember-by-count 134s, 45-json-embedding-memory 98s, 47-bgsave-collections 266s, 48-zset-rank-range 67s, 52-small-lists-memory 288s, 53-large-string-writes 20s, 55-idle-connection-memory 91s, 57-xinfo-stream-nodes 52s, 58-rss-per-key 148s, 59-zremrangebylex 27s, 60-instruction-counts 1113s, 61-eviction-soak 1358s, 62-probabilistic-types 384s

Host speed (this host vs the recorded one; 1.00 = same, below 1 = slower), from v1.2.2 measured in both sessions: global 1.00x over 365 metrics
- 01-scan-match/default: 1.16x (8 metrics)
- 02-growth-ping/ex17m: 1.03x (1 metrics, too few: the recording host's factor is used)
- 02-growth-ping/tokio: 1.02x (1 metrics, too few: the recording host's factor is used)
- 02-growth-ping/uring1: 1.05x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/churn: 1.02x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/hashdel: 1.01x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/hdel: 1.08x (1 metrics, too few: the recording host's factor is used)
- 05-stream-memory/one1m: 1.00x (1 metrics, too few: the recording host's factor is used)
- 05-stream-memory/shapes: 1.01x (6 metrics)
- 06-stream-consumers/pel: 1.05x (8 metrics)
- 07-save-ping/tokio1: 0.97x (1 metrics, too few: the recording host's factor is used)
- 08-ft-info/ftinfo: 1.02x (6 metrics)
- 09-vector-sets/bin_768_50k: 1.16x (2 metrics, too few: the recording host's factor is used)
- 09-vector-sets/f32_768_10k: 1.04x (3 metrics)
- 09-vector-sets/q8_768_10k: 1.04x (3 metrics)
- 09-vector-sets/q8_768_50k: 1.07x (2 metrics, too few: the recording host's factor is used)
- 11-migrate-conns/migrate: 0.97x (1 metrics, too few: the recording host's factor is used)
- 12-search-fanout/cluster3: 0.90x (1 metrics, too few: the recording host's factor is used)
- 13-cluster-reshard/reshard1000: 1.02x (2 metrics, too few: the recording host's factor is used)
- 14-sinter-big-small/default: 1.07x (14 metrics)
- 14-sinter-big-small/n20m: 1.05x (7 metrics)
- 14-sinter-big-small/sunion: 1.03x (1 metrics, too few: the recording host's factor is used)
- 16-random-sample/n100: 1.06x (12 metrics)
- 16-random-sample/n10k: 1.10x (12 metrics)
- 16-random-sample/n1m: 0.94x (12 metrics)
- 17-set-memory/ints: 1.18x (8 metrics)
- 17-set-memory/strings: 1.59x (8 metrics)
- 21-list-memory/packed: 0.97x (4 metrics)
- 21-list-memory/plain: 0.98x (4 metrics)
- 21-list-memory/short: 1.00x (4 metrics)
- 22-scan-large-count/t4: 1.09x (3 metrics)
- 23-pubsub-pattern-fanout/channel: 1.00x (2 metrics, too few: the recording host's factor is used)
- 23-pubsub-pattern-fanout/pattern: 1.02x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/coll-default: 1.03x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/coll-yes: 1.08x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/issue-default: 0.82x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/issue-yes: 1.01x (2 metrics, too few: the recording host's factor is used)
- 25-centrifuge-scripts-publish/publish: 1.00x (2 metrics, too few: the recording host's factor is used)
- 25-centrifuge-scripts-publish/scripts: 0.95x (2 metrics, too few: the recording host's factor is used)
- 26-vector-sets-ann/glove100_100k: 1.01x (4 metrics)
- 26-vector-sets-ann/laion768_100k: 0.98x (4 metrics)
- 27-ratelimit-restarted/t2: 1.00x (5 metrics)
- 28-ft-hnsw/beside: 0.92x (2 metrics, too few: the recording host's factor is used)
- 28-ft-hnsw/pipeline: 0.87x (4 metrics)
- 28-ft-hnsw/pipeline-n3: 0.87x (4 metrics)
- 30-script-call-cost/scripts: 0.92x (12 metrics)
- 32-default-threads/shared: 1.03x (8 metrics)
- 33-ft-aggregate-groupby/docs2m: 1.02x (4 metrics)
- 35-tokio-pipelined-reads/tokio: 1.05x (3 metrics)
- 37-zrandmember-by-count/n100k: 0.98x (22 metrics)
- 37-zrandmember-by-count/n1k: 0.90x (22 metrics)
- 37-zrandmember-by-count/n1m: 0.85x (22 metrics)
- 45-json-embedding-memory/flat: 1.01x (1 metrics, too few: the recording host's factor is used)
- 45-json-embedding-memory/hnsw: 1.00x (1 metrics, too few: the recording host's factor is used)
- 45-json-embedding-memory/plain: 1.73x (1 metrics, too few: the recording host's factor is used)
- 48-zset-rank-range/n100k: 0.99x (15 metrics)
- 48-zset-rank-range/n1k: 1.04x (15 metrics)
- 48-zset-rank-range/n1m: 1.21x (15 metrics)
- 52-small-lists-memory/load: 1.97x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/load-batch: 1.40x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/size32: 1.52x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/size64: 1.24x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/timeline: 1.23x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/tiny: 1.97x (1 metrics, too few: the recording host's factor is used)
- 53-large-string-writes/s64m: 1.05x (14 metrics)
- 55-idle-connection-memory/tokio-idle: 0.79x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/tokio-ping: 1.59x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/uring-idle: 1.07x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/uring-ping: 1.20x (1 metrics, too few: the recording host's factor is used)
- 57-xinfo-stream-nodes/s1m: 1.00x (10 metrics)
- 59-zremrangebylex/n100k: 1.00x (4 metrics)
- 59-zremrangebylex/n10k: 1.13x (4 metrics)
- 59-zremrangebylex/n1m: 0.99x (4 metrics)
- recorded on Standard_D4s_v5 / ?: 1.03x (40 metrics)
- recorded on Standard_D4s_v5 / INTEL(R) XEON(R) PLATINUM 8573C: 0.90x (98 metrics)
- recorded on Standard_D4s_v5 / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz: 1.03x (227 metrics)

Metrics whose own v1.2.2 factor differs from their group's by more than 1.3x (rule applied in brackets):

- 08-ft-info/ftinfo/set_rps_beside_ft_info: own 0.30x, group 1.02x (group)
- 16-random-sample/n10k/zrandmember_1_us: own 0.74x, group 1.10x (own-slower)
- 16-random-sample/n1m/hrandfield_10_us: own 0.52x, group 0.94x (own-slower)
- 16-random-sample/n1m/hrandfield_10_wv_us: own 0.51x, group 0.94x (own-slower)
- 16-random-sample/n1m/hrandfield_1_us: own 0.53x, group 0.94x (own-slower)
- 16-random-sample/n1m/hrandfield_m1_us: own 0.65x, group 0.94x (own-slower)
- 37-zrandmember-by-count/n1k/c1_srv_us: own 0.59x, group 0.90x (own-slower)
- 37-zrandmember-by-count/n1k/none_srv_us: own 0.66x, group 0.90x (own-slower)

## 01-scan-match

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | dbsize | keys | 2,002,003 | 2,002,003 | 2,002,003 | 2,002,003 | bound: == 2,002,003 | pass |
| default | hscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | hscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | hscan_match_c1000_ms | ms | 398.1 | 17.83 | 26.14 | 428.0 | rel: <= 496.9 (35% over 368.1, recorded 428.0 scaled by host speed 1.16x (group)) | pass |
| default | keys_schedule_ms | ms | 112.6 | 45.36 | 126.6 | 60.44 | rel: <= 57.18 (10% over 51.98, recorded 60.44 scaled by host speed 1.16x (group)) | pass |
| default | keys_schedule_returned | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_all_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_all_c1000_distinct | keys | 2,002,003 | 2,002,003 | 2,002,003 | 2,002,003 | bound: == 2,002,003 | pass |
| default | scan_all_c1000_ms | ms | 3,232 | 1,815 | 2,076 | 2,180 | rel: <= 2,063 (10% over 1,875, recorded 2,180 scaled by host speed 1.16x (group))<br>ratio: gain over v1.2.2 1.78x >= 1.00x (60% of recorded 1.66x)<br>vs_redis: 0.87x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_infix_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_infix_c1000_distinct | keys | 1,112,222 | 1,112,222 | 1,112,222 | 1,112,222 | bound: == 1,112,222 | pass |
| default | scan_infix_c1000_ms | ms | 2,476 | 1,091 | 1,635 | 1,494 | rel: <= 1,414 (10% over 1,285, recorded 1,494 scaled by host speed 1.16x (group))<br>ratio: gain over v1.2.2 2.27x >= 1.08x (60% of recorded 1.80x)<br>vs_redis: 0.67x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_match_c10000_calls | calls | 193.0 | 193.0 | 201.0 | 193.0 | info | info |
| default | scan_match_c10000_distinct | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_match_c10000_ms | ms | 682.4 | 108.9 | 369.8 | 238.9 | rel: <= 226.0 (10% over 205.5, recorded 238.9 scaled by host speed 1.16x (group))<br>ratio: gain over v1.2.2 6.27x >= 2.07x (60% of recorded 3.45x)<br>vs_redis: 0.29x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_match_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_match_c1000_distinct | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_match_c1000_ms | ms | 1,296 | 205.5 | 472.1 | 406.2 | rel: <= 384.3 (10% over 349.4, recorded 406.2 scaled by host speed 1.16x (group))<br>ratio: gain over v1.2.2 6.31x >= 2.47x (60% of recorded 4.12x)<br>vs_redis: 0.44x Redis <= 1.3x | pass<br>pass<br>pass |
| default | sscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | sscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | sscan_match_c1000_ms | ms | 657.0 | 16.01 | 25.61 | 1,093 | rel: <= 1,269 (35% over 940.3, recorded 1,093 scaled by host speed 1.16x (group)) | pass |
| default | zscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | zscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | zscan_match_c1000_ms | ms | 635.7 | 13.90 | 31.16 | 829.5 | rel: <= 963.2 (35% over 713.5, recorded 829.5 scaled by host speed 1.16x (group)) | pass |

## 02-growth-ping

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ex17m | dbsize | keys | 17,500,000 | 17,500,000 | 17,500,000 | 17,500,000 | bound: == 17,500,000 | pass |
| ex17m | load_s | s | 141.4 | 141.5 | 145.1 | 143.2 | rel: <= 153.6 (10% over 139.6, recorded 143.2 scaled by host speed 1.03x (host)) | pass |
| ex17m | ping_max_ms | ms | 153.4 | 8.73 | 8.64 | 17.02 | rel: <= 25.53 (50% over 17.02, Redis 8.64 + 10) | pass |
| ex17m | ping_p99_ms | ms | 3.2 | 2.77 | 1.81 | 3.64 | rel: <= 11.81 (50% over 3.64, Redis 1.81 + 10) | pass |
| ex17m | pings | pings | 123,964 | 128,314 | 133,237 | 120,736 | info | info |
| ex17m | pings_over_10ms | pings | 68.00 | 0 | 0 | 14.00 | info | info |
| ex17m | rss_loaded_mib | MiB | 1,507 | 1,506 | 2,084 | 1,507 | rel: <= 1,583 (5% over 1,507) | pass |
| ex17m | used_memory_mib | MiB | 1,613 | 1,613 | 2,027 | 1,613 | rel: <= 1,694 (5% over 1,613) | pass |
| tokio | dbsize | keys | 8,000,000 | 8,000,000 | 8,000,000 | 8,000,000 | bound: == 8,000,000 | pass |
| tokio | load_s | s | 50.51 | 51.60 | 50.88 | 50.84 | rel: <= 54.52 (10% over 49.56, recorded 50.84 scaled by host speed 1.03x (host)) | pass |
| tokio | ping_max_ms | ms | 138.3 | 5.98 | 5.15 | 9.66 | rel: <= 15.15 (50% over 9.66, Redis 5.15 + 10)<br>ratio: gain over v1.2.2 23.14x >= 6.96x (60% of recorded 11.61x) | pass<br>pass |
| tokio | ping_p99_ms | ms | 1.66 | 1.69 | 1.14 | 3.03 | rel: <= 11.14 (50% over 3.03, Redis 1.14 + 10) | pass |
| tokio | pings | pings | 46,055 | 47,739 | 48,382 | 44,740 | info | info |
| tokio | pings_over_10ms | pings | 24.00 | 0 | 0 | 0 | info | info |
| tokio | rss_loaded_mib | MiB | 523.8 | 525.8 | 551.9 | 525.0 | rel: <= 551.3 (5% over 525.0) | pass |
| tokio | used_memory_mib | MiB | 511.4 | 511.5 | 534.7 | 511.4 | rel: <= 537.0 (5% over 511.4) | pass |
| uring1 | dbsize | keys | 8,000,000 | 8,000,000 | - | 8,000,000 | bound: == 8,000,000 | pass |
| uring1 | load_s | s | 50.53 | 50.78 | - | 55.60 | rel: <= 59.63 (10% over 54.21, recorded 55.60 scaled by host speed 1.03x (host)) | pass |
| uring1 | ping_max_ms | ms | 68.49 | 2.37 | - | 20.83 | rel: <= 31.25 (50% over 20.83)<br>ratio: gain over v1.2.2 28.92x >= 2.09x (60% of recorded 3.49x) | pass<br>pass |
| uring1 | ping_p99_ms | ms | 0.53 | 0.954 | - | 1.54 | rel: <= 2.32 (50% over 1.54) | pass |
| uring1 | pings | pings | 47,357 | 48,432 | - | 51,940 | info | info |
| uring1 | pings_over_10ms | pings | 30.00 | 0 | - | 2 | info | info |
| uring1 | rss_loaded_mib | MiB | 524.4 | 525.5 | - | 524.5 | rel: <= 550.7 (5% over 524.5) | pass |
| uring1 | used_memory_mib | MiB | 511.5 | 511.5 | - | 511.6 | rel: <= 537.2 (5% over 511.6) | pass |

## 03-give-back

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| churn | delete_ms | ms | 1,500 | 1,462 | 1,479 | 1,538 | info | info |
| churn | rss_after_15s_mib | MiB | 507.9 | 379.0 | 617.5 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_after_1_5s_mib | MiB | 507.9 | 379.0 | 738.5 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_after_5s_mib | MiB | 507.9 | 379.0 | 676.1 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_loaded_mib | MiB | 788.7 | 684.4 | 746.4 | 789.3 | rel: <= 828.8 (5% over 789.3) | pass |
| churn | rss_start_mib | MiB | 12.36 | 14.94 | 12.77 | 12.73 | info | info |
| churn | used_after_mib | MiB | 372.0 | 333.2 | 361.8 | 372.1 | info | info |
| churn | used_loaded_mib | MiB | 742.5 | 665.3 | 719.1 | 742.6 | rel: <= 779.7 (5% over 742.6) | pass |
| hashdel | delete_ms | ms | 129.9 | 86.55 | 284.9 | 134.4 | info | info |
| hashdel | rss_after_15s_mib | MiB | 196.0 | 15.50 | 28.20 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hashdel | rss_after_1_5s_mib | MiB | 196.0 | 15.50 | 76.40 | 13.60 | rel: <= 18.60 (25% over 13.60, +5)<br>ratio: gain over v1.2.2 12.65x >= 8.66x (60% of recorded 14.44x) | pass<br>pass |
| hashdel | rss_after_5s_mib | MiB | 196.0 | 15.50 | 76.40 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hashdel | rss_loaded_mib | MiB | 369.1 | 100.0 | 124.4 | 369.9 | rel: <= 388.4 (5% over 369.9) | pass |
| hashdel | rss_start_mib | MiB | 12.41 | 14.69 | 12.56 | 13.28 | info | info |
| hashdel | used_after_mib | MiB | 1.36 | 1.38 | 0.846 | 1.39 | info | info |
| hashdel | used_loaded_mib | MiB | 295.9 | 86.19 | 109.3 | 295.9 | rel: <= 310.7 (5% over 295.9) | pass |
| hdel | delete_ms | ms | 1,242 | 1,065 | 1,177 | 1,344 | info | info |
| hdel | rss_after_15s_mib | MiB | 73.90 | 15.70 | 13.70 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hdel | rss_after_1_5s_mib | MiB | 73.90 | 15.70 | 39.30 | 13.60 | rel: <= 18.60 (25% over 13.60, +5)<br>ratio: gain over v1.2.2 4.71x >= 3.27x (60% of recorded 5.45x) | pass<br>pass |
| hdel | rss_after_5s_mib | MiB | 73.90 | 15.70 | 24.50 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hdel | rss_loaded_mib | MiB | 137.3 | 47.24 | 47.27 | 138.2 | rel: <= 145.1 (5% over 138.2) | pass |
| hdel | rss_start_mib | MiB | 12.34 | 14.75 | 12.68 | 13.18 | info | info |
| hdel | used_after_mib | MiB | 1.36 | 1.36 | 0.846 | 1.39 | info | info |
| hdel | used_loaded_mib | MiB | 132.8 | 33.23 | 29.50 | 132.8 | rel: <= 139.5 (5% over 132.8) | pass |

## 05-stream-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| one1m | one_field_bytes_per_entry | B | 158.4 | 6.3 | 13.10 | 6.23 | rel: <= 7.23 (5% over 6.23, +1)<br>ratio: gain over v1.2.2 25.13x >= 15.26x (60% of recorded 25.43x) | pass<br>pass |
| one1m | one_field_load_s | s | 8.41 | 8.09 | 7.98 | 8.19 | info | info |
| one1m | one_field_rss_mib | MiB | 195.9 | 21.20 | 25.35 | 20.71 | rel: <= 25.71 (5% over 20.71, +5)<br>ratio: gain over v1.2.2 9.24x >= 5.67x (60% of recorded 9.45x) | pass<br>pass |
| one1m | one_field_used_mib | MiB | 152.4 | 7.34 | 13.29 | 7.33 | info | info |
| shapes | shared5_bytes_per_entry | B | 478.4 | 14.91 | 26.15 | 14.65 | rel: <= 15.65 (5% over 14.65, +1)<br>ratio: gain over v1.2.2 32.08x >= 19.59x (60% of recorded 32.65x) | pass<br>pass |
| shapes | shared5_load_s | s | 2.72 | 2.66 | 2.67 | 2.66 | info | info |
| shapes | unique5_bytes_per_entry | B | 478.4 | 54.01 | 75.29 | 54.01 | rel: <= 56.71 (5% over 54.01, +1)<br>ratio: gain over v1.2.2 8.86x >= 5.32x (60% of recorded 8.86x) | pass<br>pass |
| shapes | unique5_load_s | s | 2.8 | 2.75 | 2.8 | 2.76 | info | info |
| shapes | val200_bytes_per_entry | B | 350.9 | 216.5 | 216.3 | 216.5 | rel: <= 227.3 (5% over 216.5, +1)<br>ratio: gain over v1.2.2 1.62x >= 0.97x (60% of recorded 1.62x) | pass<br>pass |
| shapes | val200_load_s | s | 1.5 | 1.51 | 1.51 | 1.53 | info | info |
| shapes | xadd5_rps | req/s | 351,370 | 600,240 | 469,484 | 535,332 | rel: >= 458,341 (15% under 539,225, recorded 535,332 scaled by host speed 1.01x (group)) | pass |
| shapes | xrange5_count10_rps | req/s | 87,668 | 84,175 | 130,890 | 86,381 | rel: >= 73,958 (15% under 87,009, recorded 86,381 scaled by host speed 1.01x (group)) | pass |
| shapes | xrange_one_id_rps | req/s | 432,526 | 475,285 | 459,137 | 443,262 | rel: >= 379,513 (15% under 446,486, recorded 443,262 scaled by host speed 1.01x (group)) | pass |

## 06-stream-consumers

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| pel | pending_bytes_per_entry | B | 116.5 | 122.6 | 166.6 | 122.3 | rel: <= 128.4 (5% over 122.3, +2) | pass |
| pel | xadd_other_stream_max_ms | ms | 117.6 | 0.391 | 0.567 | 0.471 | info | info |
| pel | xadd_other_stream_rps | req/s | 97,847 | 132,013 | 142,248 | 104,384 | rel: >= 82,451 (25% under 109,935, recorded 104,384 scaled by host speed 1.05x (group)) | pass |
| pel | xadd_polled_stream_max_ms | ms | 77.57 | 1.12 | 0.511 | 0.823 | info | info |
| pel | xadd_polled_stream_rps | req/s | 47,596 | 127,065 | 142,146 | 117,371 | rel: >= 92,710 (25% under 123,613, recorded 117,371 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 2.67x >= 1.65x (60% of recorded 2.74x) | pass<br>pass |
| pel | xinfo_consumers_ms | ms | 66.78 | 0.395 | 0.362 | 0.395 | rel: <= 0.875 (50% over 0.375, +0.5, recorded 0.395 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 169.16x >= 98.93x (60% of recorded 164.88x) | pass<br>pass |
| pel | xinfo_polls | calls | 16.00 | 34.00 | 32.00 | 42.00 | bound: >= 5 | pass |
| pel | xpending_c50_ms | ms | 1.48 | 0.109 | 0.0907 | 0.11 | rel: <= 0.605 (50% over 0.105, +0.5, recorded 0.11 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 13.57x >= 8.76x (60% of recorded 14.60x) | pass<br>pass |
| pel | xpending_summary_ms | ms | 7.21 | 0.196 | 0.173 | 0.193 | rel: <= 0.683 (50% over 0.183, +0.5, recorded 0.193 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 36.86x >= 23.61x (60% of recorded 39.34x) | pass<br>pass |
| pel | xreadgroup_c50_history_ms | ms | 1.51 | 0.134 | 0.104 | 0.133 | rel: <= 0.626 (50% over 0.126, +0.5, recorded 0.133 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 11.31x >= 7.21x (60% of recorded 12.02x) | pass<br>pass |

## 07-save-ping

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio1 | ping_during_save_max_ms | ms | 357.4 | 3 | 643.8 | 2.19 | bound: <= 20.00 | pass |
| tokio1 | ping_during_save_ms | ms | 343.2 | 2.51 | 550.4 | 1.48 | bound: <= 20.00 | pass |
| tokio1 | save_ms | ms | 343.7 | 345.5 | 551.1 | 339.4 | info | info |

## 08-ft-info

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ftinfo | ft_info_polls_per_s | calls/s | 18.69 | 14,584 | - | 15,600 | info | info |
| ftinfo | ft_info_text_ms | ms | 113.6 | 0.104 | - | 0.12 | rel: <= 0.618 (50% over 0.118, +0.5, recorded 0.12 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 1096.70x >= 580.04x (60% of recorded 966.74x) | pass<br>pass |
| ftinfo | ft_info_vec_ms | ms | 113.6 | 0.104 | - | 0.125 | rel: <= 0.622 (50% over 0.122, +0.5, recorded 0.125 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 1091.89x >= 561.09x (60% of recorded 935.15x) | pass<br>pass |
| ftinfo | hset_vec_doc_rps | req/s | 112,909 | 115,696 | - | 107,797 | rel: >= 93,553 (15% under 110,063, recorded 107,797 scaled by host speed 1.02x (group)) | pass |
| ftinfo | populate_s | s | 2.11 | 2.04 | - | 2.09 | info | info |
| ftinfo | set_rps_beside_ft_info | req/s | 33.70 | 51,954 | - | 47,430 | rel: >= 38,741 (20% under 48,427, recorded 47,430 scaled by host speed 1.02x (group)) | pass |
| ftinfo | vec_doc_bytes | B | 474.5 | 317.2 | - | 494.1 | rel: <= 518.9 (5% over 494.1, +4) | pass |

## 09-vector-sets

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| bin_768_50k | bytes_per_vector | B | 3,168 | 551.6 | 853.9 | 551.9 | rel: <= 579.5 (5% over 551.9)<br>ratio: gain over v1.2.2 5.74x >= 3.44x (60% of recorded 5.74x) | pass<br>pass |
| bin_768_50k | recall_at_10 | ratio | 1 | 0.103 | 0.108 | 0.103 | rel: >= 0.101 (2% under 0.103) | pass |
| bin_768_50k | vadd_per_s | VADD/s | 96,179 | 11,336 | 5,759 | 10,763 | info | info |
| bin_768_50k | vsim_qps | q/s | 111.6 | 13,546 | 7,850 | 12,563 | info | info |
| f32_768_10k | recall_at_10 | ratio | 1 | 1 | 1 | 1 | rel: >= 0.98 (2% under 1) | pass |
| f32_768_10k | vadd_per_s | VADD/s | 67,285 | 7,213 | 2,238 | 7,101 | rel: >= 5,526 (25% under 7,368, recorded 7,101 scaled by host speed 1.04x (group)) | pass |
| f32_768_10k | vsim_p50_ms | ms | 2.17 | 0.33 | 0.421 | 0.401 | info | info |
| f32_768_10k | vsim_qps | q/s | 947.9 | 7,731 | 6,087 | 6,954 | rel: >= 5,412 (25% under 7,215, recorded 6,954 scaled by host speed 1.04x (group)) | pass |
| q8_768_10k | recall_at_10 | ratio | 1 | 0.972 | 0.972 | 0.972 | rel: >= 0.953 (2% under 0.972) | pass |
| q8_768_10k | vadd_per_s | VADD/s | 66,848 | 12,349 | 3,800 | 12,202 | rel: >= 9,499 (25% under 12,666, recorded 12,202 scaled by host speed 1.04x (group)) | pass |
| q8_768_10k | vsim_p50_ms | ms | 2.09 | 0.245 | 0.304 | 0.261 | info | info |
| q8_768_10k | vsim_qps | q/s | 956.0 | 12,488 | 7,676 | 11,876 | rel: >= 9,245 (25% under 12,327, recorded 11,876 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 13.06x >= 7.74x (60% of recorded 12.89x) | pass<br>pass |
| q8_768_50k | bytes_per_vector | B | 3,168 | 1,255 | 1,525 | 1,255 | rel: <= 1,318 (5% over 1,255)<br>ratio: gain over v1.2.2 2.52x >= 1.51x (60% of recorded 2.52x) | pass<br>pass |
| q8_768_50k | recall_at_10 | ratio | 1 | 0.964 | 0.963 | 0.964 | rel: >= 0.945 (2% under 0.964) | pass |
| q8_768_50k | vadd_per_s | VADD/s | 80,350 | 9,760 | 3,701 | 8,636 | info | info |
| q8_768_50k | vsim_qps | q/s | 114.0 | 10,128 | 6,623 | 8,031 | info | info |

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
| migrate | migrate_ms | ms | 0.166 | 0.105 | 0.0887 | 0.105 | info | info |
| migrate | target_connections | connections | 2,000 | 1 | 1 | 1 | bound: <= 3 | pass |

## 12-search-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| cluster3 | peer_connections_max | connections | 2,000 | 1 | - | 1 | bound: <= 20.00 | pass |
| cluster3 | peer_kept_clients_max | clients | 0 | 2 | - | 2 | info | info |
| cluster3 | searches_per_s | searches/s | 4,051 | 6,135 | - | 5,772 | rel: >= 4,440 (25% under 5,920, recorded 5,772 scaled by host speed 1.03x (host)) | pass |
| cluster3 | searches_wrong_count | searches | 0 | 0 | - | 0 | bound: == 0 | pass |

## 13-cluster-reshard

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| reshard1000 | cluster_check_failed | - | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| reshard1000 | keys_after | keys | 3,000,000 | 3,000,000 | 3,000,000 | 3,000,000 | bound: == 3,000,000 | pass |
| reshard1000 | keys_moved | keys | 183,078 | 183,078 | 183,078 | 183,078 | bound: == 183,078 | pass |
| reshard1000 | load_s | s | 23.92 | 24.19 | 24.14 | 24.21 | info | info |
| reshard1000 | reshard_gate_s | s | 368.7 | 29.56 | 9.35 | - | vs_v1_2_2: 0.08x v1.2.2 <= 0.1x | pass |
| reshard1000 | reshard_s | s | 368.7 | 29.56 | 9.35 | 25.30 | info | info |

## 14-sinter-big-small

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | 1m_big_card | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| default | 1m_sdiff_small_big_ms | ms | 64.89 | 1.84 | 2.6 | 1.95 | rel: <= 3.82 (50% over 1.82, +2, recorded 1.95 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 35.28x >= 21.50x (60% of recorded 35.83x)<br>vs_redis: 0.71x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sdiff_small_big_reply | members | 1,999 | 1,999 | 1,999 | 1,999 | bound: == 1,999 | pass |
| default | 1m_sdiffstore_big_small_ms | ms | 247.5 | 137.3 | 316.3 | 253.6 | rel: <= 295.7 (25% over 236.6, recorded 253.6 scaled by host speed 1.07x (group)) | pass |
| default | 1m_sdiffstore_big_small_reply | members | 997,903 | 997,903 | 997,903 | 997,903 | bound: == 997,903 | pass |
| default | 1m_sinter_big_small_ms | ms | 83.61 | 1.99 | 3.05 | 2.33 | rel: <= 4.17 (50% over 2.17, +2, recorded 2.33 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 42.06x >= 24.66x (60% of recorded 41.11x)<br>vs_redis: 0.65x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sinter_big_small_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sinter_small_big_ms | ms | 64.28 | 1.94 | 2.4 | 2.09 | rel: <= 3.95 (50% over 1.95, +2, recorded 2.09 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 33.21x >= 19.93x (60% of recorded 33.21x)<br>vs_redis: 0.81x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sinter_small_big_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sintercard_limit_ms | ms | 83.17 | 0.0577 | 0.0766 | 0.0547 | rel: <= 2.05 (50% over 0.051, +2, recorded 0.0547 scaled by host speed 1.07x (group)) | pass |
| default | 1m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| default | 1m_sintercard_ms | ms | 84.07 | 0.211 | 0.513 | 0.184 | rel: <= 2.17 (50% over 0.172, +2, recorded 0.184 scaled by host speed 1.07x (group)) | pass |
| default | 1m_sintercard_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sinterstore_ms | ms | 82.68 | 0.32 | 0.928 | 0.3 | rel: <= 2.28 (50% over 0.28, +2, recorded 0.3 scaled by host speed 1.07x (group)) | pass |
| default | 1m_sinterstore_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 5m_big_card | members | 5,000,000 | 5,000,000 | 5,000,000 | 5,000,000 | bound: == 5,000,000 | pass |
| default | 5m_sdiff_small_big_ms | ms | 427.6 | 2.04 | 4.21 | 2.03 | rel: <= 3.9 (50% over 1.9, +2, recorded 2.03 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 210.10x >= 132.00x (60% of recorded 220.01x)<br>vs_redis: 0.48x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sdiff_small_big_reply | members | 1,998 | 1,998 | 1,998 | 1,998 | bound: == 1,998 | pass |
| default | 5m_sdiffstore_big_small_ms | ms | 1,546 | 849.9 | 1,831 | 1,424 | rel: <= 1,661 (25% over 1,329, recorded 1,424 scaled by host speed 1.07x (group)) | pass |
| default | 5m_sdiffstore_big_small_reply | members | 4,997,902 | 4,997,902 | 4,997,902 | 4,997,902 | bound: == 4,997,902 | pass |
| default | 5m_sinter_big_small_ms | ms | 504.2 | 2.11 | 3.67 | 2.22 | rel: <= 4.07 (50% over 2.07, +2, recorded 2.22 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 238.77x >= 145.00x (60% of recorded 241.66x)<br>vs_redis: 0.58x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sinter_big_small_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sinter_small_big_ms | ms | 425.0 | 2.06 | 3.58 | 2.06 | rel: <= 3.92 (50% over 1.92, +2, recorded 2.06 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 206.20x >= 130.08x (60% of recorded 216.80x)<br>vs_redis: 0.58x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sinter_small_big_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sintercard_limit_ms | ms | 500.1 | 0.0657 | 0.132 | 0.0539 | rel: <= 2.05 (50% over 0.0503, +2, recorded 0.0539 scaled by host speed 1.07x (group)) | pass |
| default | 5m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| default | 5m_sintercard_ms | ms | 501.3 | 0.332 | 1.63 | 0.223 | rel: <= 2.21 (50% over 0.208, +2, recorded 0.223 scaled by host speed 1.07x (group)) | pass |
| default | 5m_sintercard_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sinterstore_ms | ms | 501.5 | 0.448 | 2.83 | 0.476 | rel: <= 2.44 (50% over 0.444, +2, recorded 0.476 scaled by host speed 1.07x (group)) | pass |
| default | 5m_sinterstore_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| n20m | 20m_big_card | members | 20,000,000 | 20,000,000 | 20,000,000 | 20,000,000 | bound: == 20,000,000 | pass |
| n20m | 20m_sdiff_small_big_ms | ms | 2,314 | 2.2 | 4.28 | 2.01 | rel: <= 3.91 (50% over 1.91, +2, recorded 2.01 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 1051.34x >= 733.04x (60% of recorded 1221.73x)<br>vs_redis: 0.51x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sdiff_small_big_reply | members | 1,999 | 1,999 | 1,999 | 1,999 | bound: == 1,999 | pass |
| n20m | 20m_sdiffstore_big_small_ms | ms | 7,811 | 4,076 | 7,749 | 6,899 | rel: <= 8,194 (25% over 6,555, recorded 6,899 scaled by host speed 1.05x (group)) | pass |
| n20m | 20m_sdiffstore_big_small_reply | members | 19,997,903 | 19,997,903 | 19,997,903 | 19,997,903 | bound: == 19,997,903 | pass |
| n20m | 20m_sinter_big_small_ms | ms | 2,546 | 2.24 | 3.78 | 2.29 | rel: <= 4.17 (50% over 2.17, +2, recorded 2.29 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 1135.71x >= 674.97x (60% of recorded 1124.96x)<br>vs_redis: 0.59x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sinter_big_small_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sinter_small_big_ms | ms | 2,310 | 2.15 | 3.82 | 2.1 | rel: <= 4 (50% over 2, +2, recorded 2.1 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 1076.85x >= 694.18x (60% of recorded 1156.97x)<br>vs_redis: 0.56x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sinter_small_big_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sintercard_limit_ms | ms | 2,447 | 0.0539 | 0.128 | 0.0569 | rel: <= 2.05 (50% over 0.0541, +2, recorded 0.0569 scaled by host speed 1.05x (group)) | pass |
| n20m | 20m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n20m | 20m_sintercard_ms | ms | 2,422 | 0.286 | 1.77 | 0.296 | rel: <= 2.28 (50% over 0.282, +2, recorded 0.296 scaled by host speed 1.05x (group)) | pass |
| n20m | 20m_sintercard_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sinterstore_ms | ms | 2,443 | 0.438 | 2.62 | 0.381 | rel: <= 2.36 (50% over 0.362, +2, recorded 0.381 scaled by host speed 1.05x (group)) | pass |
| n20m | 20m_sinterstore_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| sunion | sunion_ms | ms | 1,294 | 1,110 | 1,244 | 1,331 | rel: <= 1,609 (25% over 1,287, recorded 1,331 scaled by host speed 1.03x (host)) | pass |
| sunion | sunion_reply | members | 1,001,999 | 1,001,999 | 1,001,999 | 1,001,999 | bound: == 1,001,999 | pass |
| sunion | sunion_worst_sadd_ms | ms | 340.7 | 0.718 | 296.1 | 0.482 | bound: <= 20.00 | pass |

## 15-brpop-many-keys

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| c1000 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000 | jobs_per_s | jobs/s | 367.2 | 1,917 | 1,575 | 1,934 | rel: >= 1,741 (10% under 1,934)<br>ratio: gain over v1.2.2 5.22x >= 3.06x (60% of recorded 5.10x)<br>vs_redis: 0.82x Redis <= 1.5x | pass<br>pass<br>pass |
| c1000 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000 | ping_max_ms | ms | 1,064 | 19.12 | 34.79 | 37.72 | rel: <= 75.44 (100% over 37.72, Redis 34.79 + 10) | pass |
| c1000 | ping_p99_ms | ms | 358.6 | 6.99 | 26.11 | 5.21 | info | info |
| c1000x1 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000x1 | jobs_per_s | jobs/s | 1,935 | 1,946 | 1,840 | 1,950 | rel: >= 1,755 (10% under 1,950) | pass |
| c1000x1 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000x1 | ping_max_ms | ms | 3.18 | 4.89 | 8.65 | 1.91 | rel: <= 18.65 (50% over 1.91, Redis 8.65 + 10) | pass |
| c1000x1 | ping_p99_ms | ms | 0.602 | 0.576 | 6.12 | 0.407 | info | info |
| c4000 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c4000 | jobs_per_s | jobs/s | 21.96 | 1,914 | 946.0 | 1,924 | rel: >= 1,732 (10% under 1,924)<br>vs_redis: 0.49x Redis <= 1.5x | pass<br>pass |
| c4000 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c4000 | ping_max_ms | ms | 8,769 | 42.06 | 227.9 | 72.41 | rel: <= 237.9 (50% over 72.41, Redis 227.9 + 10) | pass |
| c4000 | ping_p99_ms | ms | 8,769 | 7.23 | 104.6 | 4.99 | info | info |

## 16-random-sample

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100 | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100 | hlen | fields | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n100 | hrandfield_10_us | us | 56.22 | 65.80 | 56.62 | 76.54 | rel: <= 108.6 (50% over 72.42, +20, recorded 76.54 scaled by host speed 1.06x (group)) | pass |
| n100 | hrandfield_10_wv_us | us | 77.93 | 76.26 | 65.99 | 67.69 | rel: <= 96.08 (50% over 64.05, +20, recorded 67.69 scaled by host speed 1.06x (group)) | pass |
| n100 | hrandfield_1_us | us | 48.77 | 55.57 | 47.38 | 69.09 | rel: <= 98.07 (50% over 65.38, +20, recorded 69.09 scaled by host speed 1.06x (group)) | pass |
| n100 | hrandfield_m10_us | us | 60.99 | 60.54 | 56.16 | 58.77 | rel: <= 83.41 (50% over 55.61, +20, recorded 58.77 scaled by host speed 1.06x (group)) | pass |
| n100 | hrandfield_m1_us | us | 48.62 | 54.74 | 47.75 | 51.93 | rel: <= 73.71 (50% over 49.14, +20, recorded 51.93 scaled by host speed 1.06x (group)) | pass |
| n100 | hrandfield_none_us | us | 45.35 | 52.89 | 47.06 | 48.71 | rel: <= 69.14 (50% over 46.09, +20, recorded 48.71 scaled by host speed 1.06x (group)) | pass |
| n100 | zcard | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n100 | zrandmember_10_us | us | 62.92 | 56.69 | 66.82 | 59.50 | rel: <= 84.45 (50% over 56.30, +20, recorded 59.50 scaled by host speed 1.06x (group)) | pass |
| n100 | zrandmember_10_ws_us | us | 66.10 | 80.25 | 74.77 | 68.01 | rel: <= 96.53 (50% over 64.35, +20, recorded 68.01 scaled by host speed 1.06x (group)) | pass |
| n100 | zrandmember_1_us | us | 48.52 | 52.83 | 48.62 | 51.35 | rel: <= 72.89 (50% over 48.59, +20, recorded 51.35 scaled by host speed 1.06x (group)) | pass |
| n100 | zrandmember_m10_us | us | 55.92 | 65.71 | 71.04 | 58.91 | rel: <= 83.61 (50% over 55.74, +20, recorded 58.91 scaled by host speed 1.06x (group)) | pass |
| n100 | zrandmember_m1_us | us | 53.63 | 47.76 | 52.83 | 51.64 | rel: <= 73.30 (50% over 48.86, +20, recorded 51.64 scaled by host speed 1.06x (group)) | pass |
| n100 | zrandmember_none_us | us | 45.97 | 44.53 | 45.52 | 48.14 | rel: <= 68.33 (50% over 45.55, +20, recorded 48.14 scaled by host speed 1.06x (group)) | pass |
| n10k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n10k | hlen | fields | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | hrandfield_10_us | us | 65.91 | 75.59 | 60.70 | 63.16 | rel: <= 86.19 (50% over 57.46, +20, recorded 63.16 scaled by host speed 1.10x (group)) | pass |
| n10k | hrandfield_10_wv_us | us | 71.68 | 83.20 | 74.47 | 75.70 | rel: <= 103.3 (50% over 68.87, +20, recorded 75.70 scaled by host speed 1.10x (group)) | pass |
| n10k | hrandfield_1_us | us | 65.98 | 66.28 | 61.97 | 69.71 | rel: <= 95.13 (50% over 63.42, +20, recorded 69.71 scaled by host speed 1.10x (group)) | pass |
| n10k | hrandfield_m10_us | us | 61.90 | 73.15 | 70.97 | 79.38 | rel: <= 108.3 (50% over 72.22, +20, recorded 79.38 scaled by host speed 1.10x (group)) | pass |
| n10k | hrandfield_m1_us | us | 54.30 | 64.59 | 62.03 | 69.82 | rel: <= 95.28 (50% over 63.52, +20, recorded 69.82 scaled by host speed 1.10x (group)) | pass |
| n10k | hrandfield_none_us | us | 53.59 | 45.39 | 45.77 | 47.95 | rel: <= 65.44 (50% over 43.63, +20, recorded 47.95 scaled by host speed 1.10x (group)) | pass |
| n10k | zcard | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | zrandmember_10_us | us | 102.6 | 59.19 | 58.33 | 71.55 | rel: <= 97.64 (50% over 65.10, +20, recorded 71.55 scaled by host speed 1.10x (group)) | pass |
| n10k | zrandmember_10_ws_us | us | 114.0 | 64.94 | 75.40 | 78.67 | rel: <= 107.4 (50% over 71.58, +20, recorded 78.67 scaled by host speed 1.10x (group)) | pass |
| n10k | zrandmember_1_us | us | 104.6 | 64.13 | 47.65 | 74.70 | rel: <= 150.5 (50% over 100.3, +20, recorded 74.70 scaled by host speed 0.74x (own-slower)) | pass |
| n10k | zrandmember_m10_us | us | 98.61 | 56.56 | 62.17 | 74.28 | rel: <= 101.4 (50% over 67.57, +20, recorded 74.28 scaled by host speed 1.10x (group)) | pass |
| n10k | zrandmember_m1_us | us | 82.90 | 56.48 | 47.79 | 64.89 | rel: <= 88.55 (50% over 59.03, +20, recorded 64.89 scaled by host speed 1.10x (group)) | pass |
| n10k | zrandmember_none_us | us | 83.56 | 61.27 | 47.34 | 60.13 | rel: <= 82.06 (50% over 54.71, +20, recorded 60.13 scaled by host speed 1.10x (group)) | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | hlen | fields | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | hrandfield_10_us | us | 2,017 | 58.77 | 65.85 | 62.89 | rel: <= 181.4 (50% over 120.9, +20, recorded 62.89 scaled by host speed 0.52x (own-slower))<br>ratio: gain over v1.2.2 34.32x >= 10.01x (60% of recorded 16.68x)<br>vs_redis: 0.89x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_10_wv_us | us | 2,196 | 71.75 | 85.74 | 69.82 | rel: <= 207.1 (50% over 138.1, +20, recorded 69.82 scaled by host speed 0.51x (own-slower))<br>ratio: gain over v1.2.2 30.61x >= 9.54x (60% of recorded 15.91x)<br>vs_redis: 0.84x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_1_us | us | 2,064 | 50.99 | 52.11 | 50.94 | rel: <= 143.8 (50% over 95.88, +20, recorded 50.94 scaled by host speed 0.53x (own-slower))<br>ratio: gain over v1.2.2 40.47x >= 12.91x (60% of recorded 21.52x)<br>vs_redis: 0.98x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_m10_us | us | 956.1 | 60.68 | 64.34 | 59.96 | rel: <= 95.92 (50% over 63.95, +20, recorded 59.96 scaled by host speed 0.94x (group))<br>ratio: gain over v1.2.2 15.76x >= 7.01x (60% of recorded 11.68x)<br>vs_redis: 0.94x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_m1_us | us | 1,052 | 49.14 | 50.92 | 51.03 | rel: <= 117.5 (50% over 78.30, +20, recorded 51.03 scaled by host speed 0.65x (own-slower))<br>ratio: gain over v1.2.2 21.41x >= 8.06x (60% of recorded 13.43x)<br>vs_redis: 0.97x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_none_us | us | 59.75 | 46.03 | 48.08 | 48.56 | rel: <= 77.68 (50% over 51.79, +20, recorded 48.56 scaled by host speed 0.94x (group))<br>vs_redis: 0.96x Redis <= 2x | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zrandmember_10_us | us | 6,848 | 65.98 | 65.86 | 1,852 | rel: <= 2,964 (50% over 1,976, +20, recorded 1,852 scaled by host speed 0.94x (group))<br>ratio: gain over v1.2.2 103.79x >= 2.09x (60% of recorded 3.48x) | pass<br>pass |
| n1m | zrandmember_10_ws_us | us | 6,688 | 67.51 | 75.80 | 1,820 | rel: <= 2,911 (50% over 1,941, +20, recorded 1,820 scaled by host speed 0.94x (group))<br>ratio: gain over v1.2.2 99.08x >= 2.16x (60% of recorded 3.60x) | pass<br>pass |
| n1m | zrandmember_1_us | us | 6,553 | 51.09 | 51.03 | 995.2 | rel: <= 1,592 (50% over 1,062, +20, recorded 995.2 scaled by host speed 0.94x (group))<br>ratio: gain over v1.2.2 128.27x >= 3.96x (60% of recorded 6.59x) | pass<br>pass |
| n1m | zrandmember_m10_us | us | 5,855 | 57.60 | 65.04 | 1,803 | rel: <= 2,885 (50% over 1,923, +20, recorded 1,803 scaled by host speed 0.94x (group))<br>ratio: gain over v1.2.2 101.64x >= 1.82x (60% of recorded 3.03x) | pass<br>pass |
| n1m | zrandmember_m1_us | us | 5,944 | 63.81 | 50.85 | 1,040 | rel: <= 1,663 (50% over 1,109, +20, recorded 1,040 scaled by host speed 0.94x (group))<br>ratio: gain over v1.2.2 93.16x >= 3.23x (60% of recorded 5.38x) | pass<br>pass |
| n1m | zrandmember_none_us | us | 5,522 | 47.49 | 48.47 | 1,121 | rel: <= 1,793 (50% over 1,196, +20, recorded 1,121 scaled by host speed 0.94x (group))<br>ratio: gain over v1.2.2 116.28x >= 3.00x (60% of recorded 5.00x) | pass<br>pass |

## 17-set-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ints | bytes_per_member_10 | B | 67.58 | 14.79 | 8.76 | 14.78 | rel: <= 15.78 (5% over 14.78, +1)<br>ratio: gain over v1.2.2 4.57x >= 2.74x (60% of recorded 4.57x) | pass<br>pass |
| ints | bytes_per_member_100 | B | 47.43 | 3.51 | 2.81 | 3.51 | rel: <= 4.51 (5% over 3.51, +1)<br>ratio: gain over v1.2.2 13.53x >= 8.11x (60% of recorded 13.52x) | pass<br>pass |
| ints | bytes_per_member_1000 | B | 58.99 | 17.99 | 21.94 | 18.01 | rel: <= 19.01 (5% over 18.01, +1) | pass |
| ints | bytes_per_member_100000 | B | 46.28 | 13.77 | 28.80 | 13.77 | rel: <= 14.77 (5% over 13.77, +1) | pass |
| ints | bytes_per_member_1000000 | B | 59.65 | 17.50 | 22.08 | 17.50 | rel: <= 18.50 (5% over 17.50, +1) | pass |
| ints | bytes_per_member_3000000 | B | 47.77 | 13.65 | 35.23 | 13.68 | rel: <= 14.68 (5% over 13.68, +1) | pass |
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
| ints | load_1000000_s | s | 1.15 | 1.06 | 1.31 | 1.07 | info | info |
| ints | load_100000_s | s | 1.04 | 1.01 | 1.16 | 1.66 | info | info |
| ints | load_1000_s | s | 1 | 0.975 | 1.04 | 1.96 | info | info |
| ints | load_100_s | s | 0.976 | 0.911 | 0.969 | 1.22 | info | info |
| ints | load_10_s | s | 1.49 | 1.42 | 1.42 | 2.8 | info | info |
| ints | load_3000000_s | s | 3.4 | 3.16 | 4.15 | 3.18 | info | info |
| ints | load_3211264_s | s | 3.63 | 3.38 | 4.52 | 3.34 | info | info |
| ints | load_3211265_s | s | 3.61 | 3.4 | 4.65 | 3.37 | info | info |
| strings | bytes_per_member_10 | B | 75.58 | 31.78 | 24.76 | 31.78 | rel: <= 33.37 (5% over 31.78, +1)<br>ratio: gain over v1.2.2 2.38x >= 1.43x (60% of recorded 2.38x) | pass<br>pass |
| strings | bytes_per_member_100 | B | 55.43 | 20.09 | 18.49 | 20.09 | rel: <= 21.09 (5% over 20.09, +1)<br>ratio: gain over v1.2.2 2.76x >= 1.66x (60% of recorded 2.76x) | pass<br>pass |
| strings | bytes_per_member_1000 | B | 66.99 | 34.01 | 30.28 | 34.01 | rel: <= 35.71 (5% over 34.01, +1) | pass |
| strings | bytes_per_member_100000 | B | 54.28 | 29.77 | 36.82 | 29.77 | rel: <= 31.26 (5% over 29.77, +1) | pass |
| strings | bytes_per_member_1000000 | B | 67.65 | 33.50 | 30.07 | 33.50 | rel: <= 35.18 (5% over 33.50, +1) | pass |
| strings | bytes_per_member_3000000 | B | 55.77 | 29.68 | 37.90 | 29.68 | rel: <= 31.16 (5% over 29.68, +1) | pass |
| strings | bytes_per_member_3211264 | B | 54.20 | 29.37 | 36.75 | 29.35 | rel: <= 30.82 (5% over 29.35, +1) | pass |
| strings | bytes_per_member_3211265 | B | 54.20 | 37.18 | 36.75 | 37.18 | rel: <= 39.04 (5% over 37.18, +1) | pass |
| strings | encoding_10 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| strings | encoding_100 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| strings | encoding_1000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| strings | encoding_100000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| strings | encoding_1000000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| strings | encoding_3000000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| strings | encoding_3211264 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| strings | encoding_3211265 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| strings | load_1000000_s | s | 1.26 | 1.22 | 1.47 | 1.23 | info | info |
| strings | load_100000_s | s | 1.15 | 1.16 | 1.32 | 2.54 | info | info |
| strings | load_1000_s | s | 1.12 | 1.1 | 1.14 | 2.41 | info | info |
| strings | load_100_s | s | 1.13 | 1.08 | 1.4 | 2.37 | info | info |
| strings | load_10_s | s | 1.55 | 1.52 | 1.57 | 3.25 | info | info |
| strings | load_3000000_s | s | 3.73 | 3.68 | 4.57 | 3.65 | info | info |
| strings | load_3211264_s | s | 3.99 | 3.92 | 4.94 | 3.87 | info | info |
| strings | load_3211265_s | s | 3.93 | 3.94 | 4.93 | 3.84 | info | info |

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
| packed | load_100000_s | s | 1.12 | 1.1 | 1.14 | 1.08 | info | info |
| packed | load_1000_s | s | 1.15 | 1.09 | 1.16 | 1.08 | info | info |
| packed | load_100_s | s | 1.16 | 1.1 | 1.17 | 1.09 | info | info |
| packed | load_10_s | s | 1.56 | 1.51 | 1.57 | 1.51 | info | info |
| plain | bytes_per_element_10 | B | 77.18 | 77.29 | 44.00 | 77.98 | rel: <= 81.88 (5% over 77.98, +1) | pass |
| plain | bytes_per_element_100 | B | 65.35 | 65.35 | 36.41 | 65.43 | rel: <= 68.70 (5% over 65.43, +1) | pass |
| plain | bytes_per_element_1000 | B | 64.15 | 64.15 | 34.60 | 64.16 | rel: <= 67.37 (5% over 64.16, +1) | pass |
| plain | bytes_per_element_100000 | B | 68.52 | 68.52 | 34.31 | 68.52 | rel: <= 71.95 (5% over 68.52, +1) | pass |
| plain | encoding_10 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| plain | encoding_100 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| plain | encoding_1000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| plain | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| plain | load_100000_s | s | 1.11 | 1.11 | 1.14 | 1.09 | info | info |
| plain | load_1000_s | s | 1.15 | 1.12 | 1.15 | 1.13 | info | info |
| plain | load_100_s | s | 1.26 | 1.25 | 1.26 | 1.22 | info | info |
| plain | load_10_s | s | 2.89 | 3.06 | 2.81 | 2.78 | info | info |
| queue | bullmq_200000_bytes_per_element | B | 44.98 | 8.19 | 5.03 | 8.11 | rel: <= 9.11 (5% over 8.11, +1)<br>ratio: gain over v1.2.2 5.49x >= 3.33x (60% of recorded 5.55x) | pass<br>pass |
| queue | memory_usage_bullmq_200000 | % | 11.12 | 96.92 | 96.37 | 99.95 | info | info |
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
| short | load_100000_s | s | 1.01 | 0.99 | 1.07 | 0.987 | info | info |
| short | load_1000_s | s | 1.01 | 0.985 | 1.05 | 0.98 | info | info |
| short | load_100_s | s | 1 | 0.973 | 1.05 | 0.966 | info | info |
| short | load_10_s | s | 1.5 | 1.45 | 1.5 | 1.43 | info | info |

## 22-scan-large-count

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| t4 | dbsize | keys | 40,000 | 40,000 | 40,000 | 40,000 | bound: == 40,000 | pass |
| t4 | ping_max_ms | ms | 5.32 | 2.47 | 5.26 | 5.54 | info | info |
| t4 | ping_p99_ms | ms | 1.79 | 0.454 | 2.9 | 0.542 | rel: <= 1.54 (50% over 0.542, +1) | pass |
| t4 | scan_call_us | us | 649.6 | 180.9 | 580.3 | 144.1 | rel: <= 165.8 (25% over 132.7, +30, recorded 144.1 scaled by host speed 1.09x (group)) | **FAIL** |
| t4 | scan_calls | calls | 4 | 4 | 5 | 4 | info | info |
| t4 | scan_returned | keys | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| t4 | scan_server_us | us | 578.5 | 82.50 | 511.9 | 75.50 | rel: <= 99.52 (25% over 69.52, +30, recorded 75.50 scaled by host speed 1.09x (group))<br>ratio: gain over v1.2.2 7.01x >= 4.99x (60% of recorded 8.32x) | pass<br>pass |

## 23-pubsub-pattern-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| channel | delivered_per_s | msg/s | 1,513,883 | 1,586,092 | 1,455,758 | 1,468,950 | rel: >= 1,367,009 (10% under 1,518,899, recorded 1,468,950 scaled by host speed 1.03x (host))<br>vs_redis: 0.92x Redis <= 1.1x | pass<br>pass |
| channel | delivery_p99_ms | ms | 0.997 | 0.559 | 0.843 | 0.685 | rel: <= 1.68 (50% over 0.685, +1) | pass |
| channel | lost | messages | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| channel | published_per_s | req/s | 94,682 | 99,206 | 91,047 | 91,870 | info | info |
| pattern | delivered_per_s | msg/s | 1,328,529 | 1,621,178 | 1,433,502 | 1,467,643 | rel: >= 1,365,793 (10% under 1,517,547, recorded 1,467,643 scaled by host speed 1.03x (host))<br>vs_redis: 0.88x Redis <= 1.1x | pass<br>pass |
| pattern | delivery_p99_ms | ms | 0.781 | 0.565 | 0.865 | 0.765 | rel: <= 1.77 (50% over 0.765, +1) | pass |
| pattern | lost | messages | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| pattern | published_per_s | req/s | 82,147 | 100,452 | 88,679 | 90,840 | info | info |

## 24-snapshot-size

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| coll-default | keys | keys | 350,000 | 350,000 | 350,000 | 350,000 | info | info |
| coll-default | load_ms | ms | 1,105 | 1,004 | 507.4 | 1,004 | vs_v1_2_2: 0.91x v1.2.2 <= 1.5x | pass |
| coll-default | save_ms | ms | 914.7 | 893.4 | 957.5 | 803.0 | vs_v1_2_2: 0.98x v1.2.2 <= 2.5x | pass |
| coll-default | snapshot_mb | MB | 107.5 | 107.5 | 84.11 | 107.5 | vs_v1_2_2: 1.00x v1.2.2 <= 1.01x | pass |
| coll-yes | keys | keys | 350,000 | 350,000 | 350,000 | 350,000 | info | info |
| coll-yes | load_ms | ms | 1,105 | 1,205 | 506.1 | 1,205 | vs_v1_2_2: 1.09x v1.2.2 <= 1.5x | pass |
| coll-yes | save_ms | ms | 758.3 | 551.1 | 945.3 | 476.1 | vs_v1_2_2: 0.73x v1.2.2 <= 2.5x | pass |
| coll-yes | snapshot_mb | MB | 107.5 | 46.09 | 84.11 | 46.09 | ratio: gain over v1.2.2 2.33x >= 1.40x (60% of recorded 2.33x) | pass |
| issue-default | keys | keys | 6,000,000 | 6,000,000 | 6,000,000 | 6,000,000 | info | info |
| issue-default | load_ms | ms | 7,121 | 6,920 | 5,244 | 7,021 | vs_v1_2_2: 0.97x v1.2.2 <= 1.5x | pass |
| issue-default | save_ms | ms | 9,444 | 9,058 | 6,915 | 6,102 | vs_v1_2_2: 0.96x v1.2.2 <= 2.5x | pass |
| issue-default | snapshot_mb | MB | 1,007 | 1,007 | 213.8 | 1,007 | vs_v1_2_2: 1.00x v1.2.2 <= 1.01x | pass |
| issue-yes | keys | keys | 6,000,000 | 6,000,000 | 6,000,000 | 6,000,000 | info | info |
| issue-yes | load_ms | ms | 7,222 | 7,021 | 5,243 | 7,325 | vs_v1_2_2: 0.97x v1.2.2 <= 1.5x | pass |
| issue-yes | save_ms | ms | 6,101 | 1,346 | 6,982 | 1,375 | vs_v1_2_2: 0.22x v1.2.2 <= 2.5x | pass |
| issue-yes | snapshot_mb | MB | 1,007 | 49.47 | 213.8 | 49.47 | ratio: gain over v1.2.2 20.35x >= 12.21x (60% of recorded 20.35x)<br>vs_redis: 0.23x Redis <= 1.5x | pass<br>pass |

## 25-centrifuge-scripts-publish

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| publish | publish_8x16_per_s | calls/s | 1,428,484 | 1,487,747 | 1,297,854 | 1,554,222 | rel: >= 1,265,872 (10% under 1,406,525, recorded 1,554,222 scaled by host speed 0.90x (host))<br>vs_v1_2_2: 0.96x v1.2.2 <= 1.08x | pass<br>pass |
| publish | publish_p16_per_s | calls/s | 408,236 | 409,600 | 438,810 | 382,411 | rel: >= 311,463 (10% under 346,070, recorded 382,411 scaled by host speed 0.90x (host))<br>vs_v1_2_2: 1.00x v1.2.2 <= 1.05x | pass<br>pass |
| scripts | add_calls_per_s | calls/s | 47,841 | 70,414 | 60,272 | 50,280 | rel: >= 40,952 (10% under 45,502, recorded 50,280 scaled by host speed 0.90x (host))<br>vs_v1_2_2: 0.68x v1.2.2 <= 1.05x | pass<br>pass |
| scripts | history_calls_per_s | calls/s | 57,233 | 86,663 | 70,363 | 60,044 | rel: >= 48,904 (10% under 54,338, recorded 60,044 scaled by host speed 0.90x (host))<br>vs_v1_2_2: 0.66x v1.2.2 <= 1.05x | pass<br>pass |

## 26-vector-sets-ann

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| glove100_100k | bytes_per_vector | B | 495.8 | 546.3 | 869.0 | 546.7 | rel: <= 574.0 (5% over 546.7)<br>vs_redis: 0.63x Redis <= 1x | pass<br>pass |
| glove100_100k | ef | EF | 10.00 | 320.0 | 640.0 | 320.0 | info | info |
| glove100_100k | recall_at_10 | ratio | 1 | 0.959 | 0.97 | 0.958 | bound: >= 0.95 | pass |
| glove100_100k | rss_per_vector | B | 515.2 | 615.3 | 888.9 | 615.8 | info | info |
| glove100_100k | vadd_per_s | VADD/s | 181,748 | 7,361 | 2,422 | 6,608 | rel: >= 5,989 (10% under 6,655, recorded 6,608 scaled by host speed 1.01x (group))<br>vs_redis: 0.33x Redis <= 0.5x | pass<br>pass |
| glove100_100k | vsim_p99_ms_c1 | ms | 12.43 | 0.754 | 2.56 | 0.877 | info | info |
| glove100_100k | vsim_p99_ms_c100 | ms | 834.4 | 32.16 | 152.1 | 36.15 | info | info |
| glove100_100k | vsim_p99_ms_c16 | ms | 102.0 | 6.41 | 21.33 | 7.01 | info | info |
| glove100_100k | vsim_qps_c1 | q/s | 87.24 | 1,579 | 578.8 | 1,325 | rel: >= 1,000 (25% under 1,334, recorded 1,325 scaled by host speed 1.01x (group)) | pass |
| glove100_100k | vsim_qps_c100 | q/s | 199.7 | 4,281 | 1,335 | 3,873 | rel: >= 2,925 (25% under 3,900, recorded 3,873 scaled by host speed 1.01x (group)) | pass |
| glove100_100k | vsim_qps_c16 | q/s | 199.8 | 4,289 | 1,457 | 3,803 | rel: >= 2,872 (25% under 3,830, recorded 3,803 scaled by host speed 1.01x (group)) | pass |
| laion768_100k | bytes_per_vector | B | 3,168 | 1,252 | 1,525 | 1,251 | rel: <= 1,314 (5% over 1,251)<br>vs_redis: 0.82x Redis <= 1x | pass<br>pass |
| laion768_100k | ef | EF | 10.00 | 10.00 | 40.00 | 10.00 | info | info |
| laion768_100k | recall_at_10 | ratio | 0.997 | 0.962 | 0.954 | 0.965 | bound: >= 0.95 | pass |
| laion768_100k | rss_per_vector | B | 3,187 | 1,349 | 1,555 | 1,348 | info | info |
| laion768_100k | vadd_per_s | VADD/s | 110,328 | 5,383 | 1,737 | 4,892 | rel: >= 4,294 (10% under 4,771, recorded 4,892 scaled by host speed 0.98x (group))<br>vs_redis: 0.32x Redis <= 0.5x | pass<br>pass |
| laion768_100k | vsim_p99_ms_c1 | ms | 43.15 | 0.399 | 0.646 | 0.462 | info | info |
| laion768_100k | vsim_p99_ms_c100 | ms | 3,050 | 22.34 | 34.03 | 21.21 | info | info |
| laion768_100k | vsim_p99_ms_c16 | ms | 261.2 | 3.61 | 5.87 | 3.28 | info | info |
| laion768_100k | vsim_qps_c1 | q/s | 24.48 | 3,449 | 2,106 | 2,881 | rel: >= 2,107 (25% under 2,810, recorded 2,881 scaled by host speed 0.98x (group)) | pass |
| laion768_100k | vsim_qps_c100 | q/s | 64.77 | 9,732 | 4,978 | 8,918 | rel: >= 6,524 (25% under 8,698, recorded 8,918 scaled by host speed 0.98x (group)) | pass |
| laion768_100k | vsim_qps_c16 | q/s | 68.13 | 9,445 | 5,233 | 8,685 | rel: >= 6,354 (25% under 8,471, recorded 8,685 scaled by host speed 0.98x (group)) | pass |

## 27-ratelimit-restarted

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| t2 | checks_per_s_bg0k | checks/s | 30,942 | 31,063 | 31,463 | 31,168 | rel: >= 27,955 (10% under 31,062, recorded 31,168 scaled by host speed 1.00x (group))<br>vs_redis: 1.01x Redis <= 1.05x | pass<br>pass |
| t2 | checks_per_s_bg100k | checks/s | 27,841 | 31,773 | 31,776 | 31,399 | rel: >= 28,163 (10% under 31,292, recorded 31,399 scaled by host speed 1.00x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | checks_per_s_bg50k | checks/s | 30,351 | 31,806 | 31,878 | 31,553 | rel: >= 28,301 (10% under 31,445, recorded 31,553 scaled by host speed 1.00x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | p99_ms_bg0k | ms | 0.253 | 0.142 | 0.132 | 0.218 | rel: <= 0.718 (100% over 0.218, +0.5) | pass |
| t2 | p99_ms_bg100k | ms | 3 | 0.081 | 0.121 | 0.19 | rel: <= 0.69 (100% over 0.19, +0.5)<br>vs_v1_2_2: 0.03x v1.2.2 <= 0.5x | pass<br>pass |
| t2 | p99_ms_bg50k | ms | 1.4 | 0.073 | 0.079 | 0.145 | rel: <= 0.645 (100% over 0.145, +0.5)<br>vs_v1_2_2: 0.05x v1.2.2 <= 0.5x | pass<br>pass |
| t2 | set_p100_per_s | SETs/s | 892,460 | 1,376,042 | 1,127,507 | 1,374,437 | rel: >= 1,232,770 (10% under 1,369,744, recorded 1,374,437 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 1.54x >= 0.89x (60% of recorded 1.48x) | pass<br>pass |
| t2 | set_p16_per_s | SETs/s | 783,110 | 1,022,574 | 791,673 | 1,056,867 | rel: >= 947,933 (10% under 1,053,259, recorded 1,056,867 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 1.31x >= 0.83x (60% of recorded 1.39x) | pass<br>pass |

## 28-ft-hnsw

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| beside | getset_ops_beside_build | ops/s | 79,891 | 92,102 | 2,294 | 86,892 | info | info |
| beside | getset_p99_ms_beside_build | ms | 0.711 | 0.663 | 20.73 | 0.655 | rel: <= 1.16 (50% over 0.655, +0.5)<br>vs_v1_2_2: 0.93x v1.2.2 <= 2x | pass<br>pass |
| beside | ingest_docs_per_s_beside | docs/s | 1,002 | 1,085 | 1,854 | 1,089 | info | info |
| beside | knn_p50_ms_beside_ingest | ms | 0.746 | 0.7 | 18.84 | 0.708 | rel: <= 0.92 (30% over 0.708, +0.2)<br>vs_v1_2_2: 0.94x v1.2.2 <= 2x | pass<br>pass |
| pipeline-n3 | acked_docs_per_s | docs/s | 1,400 | 4,246 | 3,817 | 4,163 | info | info |
| pipeline-n3 | build_docs_per_s | docs/s | 1,400 | 4,200 | 3,642 | 4,124 | rel: >= 3,238 (10% under 3,598, recorded 4,124 scaled by host speed 0.87x (group))<br>ratio: gain over v1.2.2 3.00x >= 1.53x (60% of recorded 2.55x)<br>vs_redis: 0.87x Redis <= 1.5x | pass<br>pass<br>pass |
| pipeline-n3 | knn_p99_ms_ef100 | ms | 0.653 | 0.595 | 0.666 | 0.71 | info | info |
| pipeline-n3 | knn_qps_ef100 | q/s | 1,776 | 2,025 | 1,772 | 2,005 | rel: >= 1,574 (10% under 1,749, recorded 2,005 scaled by host speed 0.87x (group)) | pass |
| pipeline-n3 | knn_recall_at_10 | ratio | 0.518 | 0.526 | 0.467 | 0.514 | rel: >= 0.504 (2% under 0.514) | pass |
| pipeline-n3 | rss_per_doc | B | 4,155 | 4,012 | 4,595 | 4,180 | rel: <= 4,389 (5% over 4,180) | pass |
| pipeline | acked_docs_per_s | docs/s | 1,397 | 1,725 | 3,652 | 1,629 | info | info |
| pipeline | build_docs_per_s | docs/s | 1,397 | 1,725 | 3,491 | 1,629 | rel: >= 1,273 (10% under 1,414, recorded 1,629 scaled by host speed 0.87x (group))<br>vs_v1_2_2: 0.81x v1.2.2 <= 1.05x | pass<br>pass |
| pipeline | knn_p99_ms_ef100 | ms | 0.647 | 0.612 | 0.759 | 0.68 | info | info |
| pipeline | knn_qps_ef100 | q/s | 1,821 | 1,879 | 1,550 | 2,094 | rel: >= 1,636 (10% under 1,818, recorded 2,094 scaled by host speed 0.87x (group)) | pass |
| pipeline | knn_recall_at_10 | ratio | 0.523 | 0.527 | 0.466 | 0.517 | rel: >= 0.506 (2% under 0.517) | pass |
| pipeline | rss_per_doc | B | 4,162 | 3,980 | 4,465 | 4,128 | rel: <= 4,334 (5% over 4,128) | pass |

## 29-unpipelined-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio1 | get_client_cpus | cpus | 1.46 | 1.45 | - | - | info | info |
| tokio1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | get_per_s | req/s | 110,498 | 112,015 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| tokio1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | incr_client_cpus | cpus | 1.43 | 1.42 | - | - | info | info |
| tokio1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | incr_per_s | req/s | 110,199 | 110,475 | - | - | vs_v1_2_2: 1.00x v1.2.2 <= 1.05x | pass |
| tokio1 | incr_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | pttl_client_cpus | cpus | 1.45 | 1.43 | - | - | info | info |
| tokio1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | pttl_per_s | req/s | 111,585 | 112,965 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| tokio1 | pttl_server_cpus | cpus | 0.998 | 1 | - | - | info | info |
| tokio1 | publish_client_cpus | cpus | 1.46 | 1.47 | - | - | info | info |
| tokio1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | publish_per_s | req/s | 113,767 | 115,624 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| tokio1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | set_client_cpus | cpus | 1.42 | 1.41 | - | - | info | info |
| tokio1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | set_per_s | req/s | 107,854 | 109,756 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| tokio1 | set_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio2 | get_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | get_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | get_per_s | req/s | 182,829 | 181,411 | - | - | info | info |
| tokio2 | get_server_cpus | cpus | 1.84 | 1.84 | - | - | info | info |
| tokio2 | incr_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | incr_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | incr_per_s | req/s | 182,999 | 182,276 | - | - | info | info |
| tokio2 | incr_server_cpus | cpus | 1.86 | 1.85 | - | - | info | info |
| tokio2 | pttl_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | pttl_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | pttl_per_s | req/s | 182,068 | 183,047 | - | - | info | info |
| tokio2 | pttl_server_cpus | cpus | 1.83 | 1.84 | - | - | info | info |
| tokio2 | publish_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | publish_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | publish_per_s | req/s | 183,362 | 183,494 | - | - | info | info |
| tokio2 | publish_server_cpus | cpus | 1.83 | 1.83 | - | - | info | info |
| tokio2 | set_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | set_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | set_per_s | req/s | 183,434 | 183,091 | - | - | info | info |
| tokio2 | set_server_cpus | cpus | 1.86 | 1.85 | - | - | info | info |
| uring1 | get_client_cpus | cpus | 1.42 | 1.43 | - | - | info | info |
| uring1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | get_per_s | req/s | 142,110 | 143,567 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| uring1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | incr_client_cpus | cpus | 1.4 | 1.42 | - | - | info | info |
| uring1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | incr_per_s | req/s | 141,297 | 144,044 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring1 | incr_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | pttl_client_cpus | cpus | 1.4 | 1.42 | - | - | info | info |
| uring1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | pttl_per_s | req/s | 142,461 | 145,536 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring1 | pttl_server_cpus | cpus | 0.998 | 1 | - | - | info | info |
| uring1 | publish_client_cpus | cpus | 1.4 | 1.44 | - | - | info | info |
| uring1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | publish_per_s | req/s | 149,650 | 151,255 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| uring1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | set_client_cpus | cpus | 1.39 | 1.4 | - | - | info | info |
| uring1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | set_per_s | req/s | 140,085 | 142,430 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring1 | set_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring2 | get_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | get_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | get_per_s | req/s | 163,691 | 180,396 | - | - | info | info |
| uring2 | get_server_cpus | cpus | 1.94 | 1.95 | - | - | info | info |
| uring2 | incr_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | incr_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | incr_per_s | req/s | 164,592 | 181,794 | - | - | info | info |
| uring2 | incr_server_cpus | cpus | 1.95 | 1.96 | - | - | info | info |
| uring2 | pttl_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | pttl_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | pttl_per_s | req/s | 166,091 | 182,237 | - | - | info | info |
| uring2 | pttl_server_cpus | cpus | 1.93 | 1.94 | - | - | info | info |
| uring2 | publish_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | publish_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | publish_per_s | req/s | 166,977 | 182,514 | - | - | info | info |
| uring2 | publish_server_cpus | cpus | 1.93 | 1.93 | - | - | info | info |
| uring2 | set_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | set_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | set_per_s | req/s | 163,775 | 181,144 | - | - | info | info |
| uring2 | set_server_cpus | cpus | 1.95 | 1.96 | - | - | info | info |

## 30-script-call-cost

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| scripts | lock_calls_per_s | calls/s | 98,214 | 108,147 | 115,778 | 111,013 | rel: >= 91,885 (10% under 102,095, recorded 111,013 scaled by host speed 0.92x (group)) | pass |
| scripts | lock_cpu_us_per_call | us | 10.19 | 9.27 | 8.65 | 9.01 | rel: <= 10.77 (10% over 9.79, recorded 9.01 scaled by host speed 0.92x (group))<br>vs_v1_2_2: 0.91x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | lock_tag_calls_per_s | calls/s | 94,777 | 105,360 | 123,603 | 106,473 | rel: >= 88,128 (10% under 97,920, recorded 106,473 scaled by host speed 0.92x (group)) | pass |
| scripts | lock_tag_cpu_us_per_call | us | 10.56 | 9.51 | 8.09 | 9.4 | rel: <= 11.25 (10% over 10.22, recorded 9.4 scaled by host speed 0.92x (group))<br>vs_v1_2_2: 0.90x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | return1_calls_per_s | calls/s | 118,550 | 132,310 | 141,767 | 125,187 | rel: >= 103,617 (10% under 115,130, recorded 125,187 scaled by host speed 0.92x (group)) | pass |
| scripts | return1_cpu_us_per_call | us | 8.46 | 7.57 | 7.05 | 8 | rel: <= 9.57 (10% over 8.7, recorded 8 scaled by host speed 0.92x (group))<br>vs_v1_2_2: 0.90x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | return1_tag_calls_per_s | calls/s | 107,917 | 116,401 | 128,690 | 116,000 | rel: >= 96,013 (10% under 106,681, recorded 116,000 scaled by host speed 0.92x (group)) | pass |
| scripts | return1_tag_cpu_us_per_call | us | 9.27 | 8.61 | 7.77 | 8.65 | rel: <= 10.35 (10% over 9.41, recorded 8.65 scaled by host speed 0.92x (group))<br>vs_v1_2_2: 0.93x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | tyk_calls_per_s | calls/s | 59,387 | 66,292 | 73,814 | 79,574 | rel: >= 65,863 (10% under 73,181, recorded 79,574 scaled by host speed 0.92x (group)) | pass |
| scripts | tyk_cpu_us_per_call | us | 16.86 | 15.12 | 13.55 | 12.60 | rel: <= 15.07 (10% over 13.70, recorded 12.60 scaled by host speed 0.92x (group))<br>vs_v1_2_2: 0.90x v1.2.2 <= 0.93x | **FAIL** |
| scripts | tyk_tag_calls_per_s | calls/s | 55,334 | 67,100 | 77,799 | 74,439 | rel: >= 61,613 (10% under 68,459, recorded 74,439 scaled by host speed 0.92x (group)) | pass |
| scripts | tyk_tag_cpu_us_per_call | us | 18.09 | 14.94 | 12.84 | 13.47 | rel: <= 16.11 (10% over 14.64, recorded 13.47 scaled by host speed 0.92x (group))<br>vs_v1_2_2: 0.83x v1.2.2 <= 0.93x | pass<br>pass |

## 32-default-threads

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| shared | default_threads | threads | 2 | 2 | - | 2 | info | info |
| shared | get_c50_rps_best | req/s | 121,686 | 138,114 | - | 118,506 | info | info |
| shared | get_c50_rps_best_threads | threads | 1 | 1 | - | 1 | info | info |
| shared | get_c50_rps_default | req/s | 103,203 | 119,779 | - | 103,748 | info | info |
| shared | get_c50_rps_default_vs_best | ratio | 0.848 | 0.867 | - | 0.875 | info | info |
| shared | pubsub_lost | messages | 0 | 0 | - | 0 | bound: == 0 | pass |
| shared | pubsub_per_s_best | msg/s | 1,316,610 | 1,592,965 | - | 1,441,490 | info | info |
| shared | pubsub_per_s_best_threads | threads | 2 | 2 | - | 2 | info | info |
| shared | pubsub_per_s_default | msg/s | 1,314,205 | 1,611,726 | - | 1,513,947 | info | info |
| shared | pubsub_per_s_default_vs_best | ratio | 0.998 | 1.01 | - | 1.05 | info | info |
| shared | set_p16_rps_best | req/s | 1,360,488 | 1,300,270 | - | 1,078,546 | info | info |
| shared | set_p16_rps_best_threads | threads | 2 | 2 | - | 1 | info | info |
| shared | set_p16_rps_default | req/s | 1,225,994 | 1,310,021 | - | 1,298,379 | info | info |
| shared | set_p16_rps_default_vs_best | ratio | 0.901 | 1.01 | - | 1.2 | info | info |
| shared | xadd5_rps_best | req/s | 447,721 | 614,294 | - | 597,641 | info | info |
| shared | xadd5_rps_best_threads | threads | 1 | 1 | - | 1 | info | info |
| shared | xadd5_rps_default | req/s | 324,199 | 567,914 | - | 559,162 | info | info |
| shared | xadd5_rps_default_vs_best | ratio | 0.724 | 0.924 | - | 0.936 | info | info |

## 33-ft-aggregate-groupby

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| docs2m | avg_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | avg_ms | ms | 3,518 | 1,051 | - | 1,033 | rel: <= 1,110 (10% over 1,010, recorded 1,033 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 3.35x >= 2.08x (60% of recorded 3.47x) | pass<br>pass |
| docs2m | bytes_per_doc | B | 1,366 | 614.1 | - | 640.9 | info | info |
| docs2m | count_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | count_ms | ms | 3,094 | 897.3 | - | 913.2 | rel: <= 982.1 (10% over 892.8, recorded 913.2 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 3.45x >= 2.09x (60% of recorded 3.48x) | pass<br>pass |
| docs2m | filtered_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | filtered_ms | ms | 1,154 | 334.7 | - | 358.1 | rel: <= 385.1 (10% over 350.1, recorded 358.1 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 3.45x >= 1.99x (60% of recorded 3.31x) | pass<br>pass |
| docs2m | load_s | s | 33.11 | 31.07 | - | 31.57 | info | info |
| docs2m | postings_ids_mib | MiB | 188.9 | 146.1 | - | 122.4 | info | info |
| docs2m | postings_numeric_mib | MiB | 94.04 | 94.04 | - | 94.04 | info | info |
| docs2m | postings_tag_mib | MiB | 282.5 | 214.6 | - | 198.6 | info | info |
| docs2m | rss_loaded_mib | MiB | 3,336 | 1,366 | - | 1,488 | rel: <= 1,563 (5% over 1,488)<br>ratio: gain over v1.2.2 2.44x >= 1.31x (60% of recorded 2.18x) | pass<br>pass |
| docs2m | rss_peak_load_mib | MiB | 3,386 | 1,439 | - | 1,509 | info | info |
| docs2m | rss_peak_mib | MiB | 4,887 | 1,453 | - | 1,543 | rel: <= 1,697 (10% over 1,543)<br>ratio: gain over v1.2.2 3.36x >= 1.86x (60% of recorded 3.10x) | pass<br>pass |
| docs2m | text_docs_mib | MiB | 54.89 | 54.89 | - | 54.89 | info | info |
| docs2m | text_postings_mib | MiB | 335.9 | 0.25 | - | 0.25 | info | info |
| docs2m | text_terms_mib | MiB | 125.8 | 173.8 | - | 157.8 | info | info |
| docs2m | used_memory_mib | MiB | 2,607 | 1,173 | - | 1,224 | rel: <= 1,285 (5% over 1,224)<br>ratio: gain over v1.2.2 2.22x >= 1.28x (60% of recorded 2.13x) | pass<br>pass |

## 35-tokio-pipelined-reads

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | set_1k_p16_per_s | req/s | 300,946 | 603,248 | - | 587,037 | rel: >= 552,818 (10% under 614,242, recorded 587,037 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 2.00x >= 1.22x (60% of recorded 2.04x) | pass<br>pass |
| tokio | set_4k_p32_per_s | req/s | 103,505 | 270,031 | - | 235,149 | rel: >= 221,442 (10% under 246,047, recorded 235,149 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 2.61x >= 1.47x (60% of recorded 2.44x) | pass<br>pass |
| tokio | small_rcvbuf_pipeline_ok | flag | 0 | 1 | - | 1 | bound: >= 1 | pass |
| tokio | small_rcvbuf_pipeline_s | s | 20.01 | 0.141 | - | 0.133 | info | info |

## 37-zrandmember-by-count

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | c1000_srv_us | us | 406.7 | 100.9 | 427.2 | 86.93 | rel: <= 176.9 (100% over 88.45, +3, recorded 86.93 scaled by host speed 0.98x (group))<br>vs_redis: 0.24x Redis <= 3x | pass<br>pass |
| n100k | c1000_us | us | 1,248 | 915.7 | 1,238 | 788.9 | rel: <= 1,204 (50% over 802.8, +20, recorded 788.9 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 1.36x >= 0.84x (60% of recorded 1.40x) | pass<br>pass |
| n100k | c1000_ws_srv_us | us | 542.6 | 135.3 | 465.5 | 131.9 | rel: <= 268.4 (100% over 134.2, +3, recorded 131.9 scaled by host speed 0.98x (group))<br>vs_redis: 0.29x Redis <= 3x | pass<br>pass |
| n100k | c1000_ws_us | us | 2,128 | 1,683 | 2,025 | 1,469 | rel: <= 2,243 (50% over 1,495, +20, recorded 1,469 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 1.26x >= 0.79x (60% of recorded 1.32x) | pass<br>pass |
| n100k | c10_srv_us | us | 266.6 | 1.68 | 6.56 | 1.29 | rel: <= 4.31 (100% over 1.31, +3, recorded 1.29 scaled by host speed 0.98x (group))<br>vs_redis: 0.26x Redis <= 3x | pass<br>pass |
| n100k | c10_us | us | 375.9 | 56.79 | 69.10 | 56.75 | rel: <= 86.62 (50% over 57.74, +20, recorded 56.75 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 6.62x >= 3.51x (60% of recorded 5.84x) | pass<br>pass |
| n100k | c10_ws_srv_us | us | 268.2 | 2.01 | 5.82 | 2.03 | rel: <= 5.06 (100% over 2.06, +3, recorded 2.03 scaled by host speed 0.98x (group))<br>vs_redis: 0.35x Redis <= 3x | pass<br>pass |
| n100k | c10_ws_us | us | 386.9 | 65.81 | 68.58 | 64.86 | rel: <= 98.99 (50% over 66.00, +20, recorded 64.86 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 5.88x >= 3.14x (60% of recorded 5.23x) | pass<br>pass |
| n100k | c1_srv_us | us | 262.1 | 0.143 | 0.83 | 0.487 | rel: <= 3.5 (100% over 0.495, +3, recorded 0.487 scaled by host speed 0.98x (group)) | pass |
| n100k | c1_us | us | 357.0 | 48.39 | 46.97 | 49.31 | rel: <= 75.26 (50% over 50.17, +20, recorded 49.31 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 7.38x >= 3.91x (60% of recorded 6.52x) | pass<br>pass |
| n100k | c1_ws_srv_us | us | 264.6 | 0.213 | 0.917 | 1 | rel: <= 4.02 (100% over 1.02, +3, recorded 1 scaled by host speed 0.98x (group)) | pass |
| n100k | c1_ws_us | us | 369.1 | 49.88 | 48.96 | 56.31 | rel: <= 85.94 (50% over 57.29, +20, recorded 56.31 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 7.40x >= 3.45x (60% of recorded 5.75x) | pass<br>pass |
| n100k | m1000_srv_us | us | 379.4 | 90.16 | 318.6 | 128.4 | rel: <= 261.3 (100% over 130.6, +3, recorded 128.4 scaled by host speed 0.98x (group))<br>vs_redis: 0.28x Redis <= 3x | pass<br>pass |
| n100k | m1000_us | us | 1,225 | 898.0 | 1,129 | 833.2 | rel: <= 1,272 (50% over 847.8, +20, recorded 833.2 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 1.36x >= 0.76x (60% of recorded 1.27x) | pass<br>pass |
| n100k | m1000_ws_srv_us | us | 517.5 | 164.5 | 369.1 | 207.8 | rel: <= 422.8 (100% over 211.4, +3, recorded 207.8 scaled by host speed 0.98x (group))<br>vs_redis: 0.45x Redis <= 3x | pass<br>pass |
| n100k | m1000_ws_us | us | 2,111 | 1,728 | 1,925 | 1,547 | rel: <= 2,361 (50% over 1,574, +20, recorded 1,547 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 1.22x >= 0.73x (60% of recorded 1.21x) | pass<br>pass |
| n100k | m10_srv_us | us | 232.1 | 1.07 | 4.16 | 2.33 | rel: <= 5.37 (100% over 2.37, +3, recorded 2.33 scaled by host speed 0.98x (group))<br>vs_redis: 0.26x Redis <= 3x | pass<br>pass |
| n100k | m10_us | us | 307.3 | 55.45 | 57.97 | 60.31 | rel: <= 92.05 (50% over 61.37, +20, recorded 60.31 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 5.54x >= 3.01x (60% of recorded 5.02x) | pass<br>pass |
| n100k | m10_ws_srv_us | us | 239.0 | 2.01 | 4.66 | 2.84 | rel: <= 5.89 (100% over 2.89, +3, recorded 2.84 scaled by host speed 0.98x (group))<br>vs_redis: 0.43x Redis <= 3x | pass<br>pass |
| n100k | m10_ws_us | us | 352.1 | 64.84 | 67.13 | 68.73 | rel: <= 104.9 (50% over 69.93, +20, recorded 68.73 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 5.43x >= 2.68x (60% of recorded 4.47x) | pass<br>pass |
| n100k | none_srv_us | us | 232.6 | 0.0633 | 1.38 | 0.06 | rel: <= 3.06 (100% over 0.0611, +3, recorded 0.06 scaled by host speed 0.98x (group)) | pass |
| n100k | none_us | us | 335.7 | 44.80 | 44.85 | 46.79 | rel: <= 71.42 (50% over 47.61, +20, recorded 46.79 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 7.49x >= 3.70x (60% of recorded 6.16x) | pass<br>pass |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n1k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1k | c1000_srv_us | us | 75.07 | 21.02 | 42.98 | 14.76 | rel: <= 32.97 (100% over 16.48, +3, recorded 14.76 scaled by host speed 0.90x (group)) | pass |
| n1k | c1000_us | us | 880.9 | 822.2 | 849.0 | 700.2 | rel: <= 1,173 (50% over 782.2, +20, recorded 700.2 scaled by host speed 0.90x (group)) | pass |
| n1k | c1000_ws_srv_us | us | 157.5 | 40.45 | 71.42 | 26.08 | rel: <= 58.27 (100% over 29.14, +3, recorded 26.08 scaled by host speed 0.90x (group)) | pass |
| n1k | c1000_ws_us | us | 1,707 | 1,604 | 1,621 | 1,338 | rel: <= 2,241 (50% over 1,494, +20, recorded 1,338 scaled by host speed 0.90x (group)) | pass |
| n1k | c10_srv_us | us | 3.66 | 2.04 | 3.05 | 1.01 | rel: <= 4.13 (100% over 1.13, +3, recorded 1.01 scaled by host speed 0.90x (group)) | pass |
| n1k | c10_us | us | 63.37 | 71.58 | 56.69 | 55.14 | rel: <= 92.39 (50% over 61.59, +20, recorded 55.14 scaled by host speed 0.90x (group)) | pass |
| n1k | c10_ws_srv_us | us | 4.37 | 1.33 | 3.46 | 1.14 | rel: <= 4.27 (100% over 1.27, +3, recorded 1.14 scaled by host speed 0.90x (group)) | pass |
| n1k | c10_ws_us | us | 70.80 | 69.38 | 65.89 | 62.99 | rel: <= 105.5 (50% over 70.37, +20, recorded 62.99 scaled by host speed 0.90x (group)) | pass |
| n1k | c1_srv_us | us | 4.04 | 0.387 | 0.617 | 0.09 | rel: <= 3.15 (100% over 0.152, +3, recorded 0.09 scaled by host speed 0.59x (own-slower)) | pass |
| n1k | c1_us | us | 66.69 | 49.33 | 50.29 | 48.83 | rel: <= 81.83 (50% over 54.55, +20, recorded 48.83 scaled by host speed 0.90x (group)) | pass |
| n1k | c1_ws_srv_us | us | 3.57 | 1.05 | 0.558 | 0.171 | rel: <= 3.19 (100% over 0.191, +3, recorded 0.171 scaled by host speed 0.90x (group)) | pass |
| n1k | c1_ws_us | us | 63.45 | 64.10 | 49.35 | 50.56 | rel: <= 84.72 (50% over 56.48, +20, recorded 50.56 scaled by host speed 0.90x (group)) | pass |
| n1k | m1000_srv_us | us | 82.61 | 56.79 | 149.2 | 66.41 | rel: <= 148.4 (100% over 74.19, +3, recorded 66.41 scaled by host speed 0.90x (group)) | pass |
| n1k | m1000_us | us | 899.9 | 859.4 | 947.2 | 743.9 | rel: <= 1,246 (50% over 831.0, +20, recorded 743.9 scaled by host speed 0.90x (group)) | pass |
| n1k | m1000_ws_srv_us | us | 156.7 | 57.12 | 176.3 | 78.68 | rel: <= 175.8 (100% over 87.89, +3, recorded 78.68 scaled by host speed 0.90x (group)) | pass |
| n1k | m1000_ws_us | us | 1,708 | 1,602 | 1,721 | 1,390 | rel: <= 2,330 (50% over 1,553, +20, recorded 1,390 scaled by host speed 0.90x (group)) | pass |
| n1k | m10_srv_us | us | 3.07 | 0.332 | 2.63 | 0.985 | rel: <= 4.1 (100% over 1.1, +3, recorded 0.985 scaled by host speed 0.90x (group)) | pass |
| n1k | m10_us | us | 58.39 | 55.34 | 69.90 | 55.36 | rel: <= 92.75 (50% over 61.84, +20, recorded 55.36 scaled by host speed 0.90x (group)) | pass |
| n1k | m10_ws_srv_us | us | 4.13 | 0.924 | 3.09 | 1.01 | rel: <= 4.13 (100% over 1.13, +3, recorded 1.01 scaled by host speed 0.90x (group)) | pass |
| n1k | m10_ws_us | us | 69.33 | 64.40 | 78.85 | 62.61 | rel: <= 104.9 (50% over 69.95, +20, recorded 62.61 scaled by host speed 0.90x (group)) | pass |
| n1k | none_srv_us | us | 3.05 | 0.004 | 0.477 | 0.011 | rel: <= 3.02 (100% over 0.0166, +3, recorded 0.011 scaled by host speed 0.66x (own-slower)) | pass |
| n1k | none_us | us | 63.57 | 46.65 | 44.24 | 47.30 | rel: <= 79.26 (50% over 52.84, +20, recorded 47.30 scaled by host speed 0.90x (group)) | pass |
| n1k | zcard | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | c1000_srv_us | us | 6,727 | 163.1 | 618.4 | 158.9 | rel: <= 372.5 (100% over 186.3, +3, recorded 158.9 scaled by host speed 0.85x (group))<br>vs_redis: 0.26x Redis <= 3x | pass<br>pass |
| n1m | c1000_us | us | 7,797 | 983.0 | 1,471 | 858.4 | rel: <= 1,509 (50% over 1,006, +20, recorded 858.4 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 7.93x >= 4.50x (60% of recorded 7.50x) | pass<br>pass |
| n1m | c1000_ws_srv_us | us | 6,911 | 179.7 | 662.6 | 215.7 | rel: <= 505.6 (100% over 252.8, +3, recorded 215.7 scaled by host speed 0.85x (group))<br>vs_redis: 0.27x Redis <= 3x | pass<br>pass |
| n1m | c1000_ws_us | us | 8,629 | 1,783 | 2,268 | 1,548 | rel: <= 2,721 (50% over 1,814, +20, recorded 1,548 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 4.84x >= 3.22x (60% of recorded 5.37x) | pass<br>pass |
| n1m | c10_srv_us | us | 6,252 | 2.14 | 9.08 | 3.18 | rel: <= 7.45 (100% over 3.73, +3, recorded 3.18 scaled by host speed 0.85x (group))<br>vs_redis: 0.24x Redis <= 3x | pass<br>pass |
| n1m | c10_us | us | 6,389 | 56.48 | 76.77 | 66.32 | rel: <= 116.6 (50% over 77.72, +20, recorded 66.32 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 113.12x >= 48.90x (60% of recorded 81.50x) | pass<br>pass |
| n1m | c10_ws_srv_us | us | 6,167 | 2.29 | 9.39 | 3.94 | rel: <= 9.23 (100% over 4.62, +3, recorded 3.94 scaled by host speed 0.85x (group))<br>vs_redis: 0.24x Redis <= 3x | pass<br>pass |
| n1m | c10_ws_us | us | 6,314 | 65.99 | 85.70 | 73.77 | rel: <= 129.7 (50% over 86.45, +20, recorded 73.77 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 95.68x >= 46.62x (60% of recorded 77.70x) | pass<br>pass |
| n1m | c1_srv_us | us | 6,211 | 0.353 | 1.47 | 1.11 | rel: <= 4.3 (100% over 1.3, +3, recorded 1.11 scaled by host speed 0.85x (group)) | pass |
| n1m | c1_us | us | 6,407 | 48.92 | 61.58 | 56.75 | rel: <= 99.76 (50% over 66.51, +20, recorded 56.75 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 130.95x >= 55.26x (60% of recorded 92.10x) | pass<br>pass |
| n1m | c1_ws_srv_us | us | 6,107 | 0.4 | 1.81 | 1.43 | rel: <= 4.68 (100% over 1.68, +3, recorded 1.43 scaled by host speed 0.85x (group)) | pass |
| n1m | c1_ws_us | us | 6,233 | 49.62 | 64.54 | 61.75 | rel: <= 108.6 (50% over 72.37, +20, recorded 61.75 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 125.62x >= 52.69x (60% of recorded 87.81x) | pass<br>pass |
| n1m | m1000_srv_us | us | 5,791 | 162.8 | 474.5 | 242.6 | rel: <= 568.6 (100% over 284.3, +3, recorded 242.6 scaled by host speed 0.85x (group))<br>vs_redis: 0.34x Redis <= 3x | pass<br>pass |
| n1m | m1000_us | us | 6,845 | 973.4 | 1,292 | 943.7 | rel: <= 1,659 (50% over 1,106, +20, recorded 943.7 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 7.03x >= 3.71x (60% of recorded 6.18x) | pass<br>pass |
| n1m | m1000_ws_srv_us | us | 5,907 | 238.9 | 579.1 | 327.5 | rel: <= 767.6 (100% over 383.8, +3, recorded 327.5 scaled by host speed 0.85x (group))<br>vs_redis: 0.41x Redis <= 3x | pass<br>pass |
| n1m | m1000_ws_us | us | 7,787 | 1,790 | 2,140 | 1,640 | rel: <= 2,883 (50% over 1,922, +20, recorded 1,640 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 4.35x >= 2.60x (60% of recorded 4.34x) | pass<br>pass |
| n1m | m10_srv_us | us | 5,350 | 1.65 | 5.93 | 3.15 | rel: <= 7.38 (100% over 3.69, +3, recorded 3.15 scaled by host speed 0.85x (group))<br>vs_redis: 0.28x Redis <= 3x | pass<br>pass |
| n1m | m10_us | us | 5,483 | 56.19 | 59.78 | 58.31 | rel: <= 102.5 (50% over 68.34, +20, recorded 58.31 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 97.57x >= 47.87x (60% of recorded 79.78x) | pass<br>pass |
| n1m | m10_ws_srv_us | us | 5,473 | 2.47 | 6.65 | 5.7 | rel: <= 13.36 (100% over 6.68, +3, recorded 5.7 scaled by host speed 0.85x (group))<br>vs_redis: 0.37x Redis <= 3x | pass<br>pass |
| n1m | m10_ws_us | us | 5,621 | 66.11 | 69.27 | 83.89 | rel: <= 147.5 (50% over 98.32, +20, recorded 83.89 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 85.02x >= 31.93x (60% of recorded 53.22x) | pass<br>pass |
| n1m | none_srv_us | us | 5,336 | 0.113 | 1.31 | 1.02 | rel: <= 4.2 (100% over 1.2, +3, recorded 1.02 scaled by host speed 0.85x (group)) | pass |
| n1m | none_us | us | 5,521 | 45.02 | 59.14 | 54.67 | rel: <= 96.11 (50% over 64.08, +20, recorded 54.67 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 122.64x >= 51.78x (60% of recorded 86.30x) | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |

## 45-json-embedding-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| flat | bytes_per_doc | B | 118,385 | 13,686 | 27,651 | 13,540 | rel: <= 14,217 (5% over 13,540)<br>ratio: gain over v1.2.2 8.65x >= 5.25x (60% of recorded 8.74x)<br>vs_redis: 0.49x Redis <= 1x | pass<br>pass<br>pass |
| flat | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| flat | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| flat | knn_hits | docs | 10.00 | 10.00 | 10.00 | 10.00 | bound: == 10.00 | pass |
| flat | load_s | s | 4.55 | 4.32 | 4.46 | 4.56 | info | info |
| flat | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| flat | peak_per_doc | B | 118,386 | 13,693 | 27,667 | 13,542 | info | info |
| flat | rss_per_doc | B | 118,974 | 14,216 | 23,568 | 14,103 | info | info |
| hnsw | bytes_per_doc | B | 118,799 | 13,994 | 27,968 | 13,954 | rel: <= 14,652 (5% over 13,954)<br>ratio: gain over v1.2.2 8.49x >= 5.11x (60% of recorded 8.51x)<br>vs_redis: 0.50x Redis <= 1x | pass<br>pass<br>pass |
| hnsw | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| hnsw | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| hnsw | knn_hits | docs | 10.00 | 10.00 | 10.00 | 10.00 | bound: == 10.00 | pass |
| hnsw | load_s | s | 8.87 | 8.51 | 6.01 | 8.36 | info | info |
| hnsw | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| hnsw | peak_per_doc | B | 118,801 | 14,000 | 29,491 | 13,956 | info | info |
| hnsw | rss_per_doc | B | 119,391 | 14,552 | 24,501 | 14,502 | info | info |
| plain | bytes_per_doc | B | 111,651 | 6,994 | 19,779 | 6,993 | rel: <= 7,343 (5% over 6,993)<br>ratio: gain over v1.2.2 15.96x >= 9.58x (60% of recorded 15.97x)<br>vs_redis: 0.35x Redis <= 1x | pass<br>pass<br>pass |
| plain | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| plain | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| plain | load_s | s | 4.45 | 4.24 | 4.31 | 4.28 | info | info |
| plain | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| plain | number_forms_kept |  | 0 | 1 | 0 | 1 | bound: == 1 | pass |
| plain | peak_per_doc | B | 111,658 | 7,001 | 19,795 | 6,993 | info | info |
| plain | rss_per_doc | B | 112,086 | 7,420 | 16,562 | 7,417 | info | info |

## 47-bgsave-collections

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| hash | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| hash | bgsave_s | s | 4.7 | 5.54 | 4.03 | 4.69 | info | info |
| hash | cgroup_growth_mib | MiB | 1,310 | 669.8 | 495.8 | 656.7 | info | info |
| hash | dirty_peak_mib | MiB | 585.3 | 626.3 | 3.95 | 628.1 | info | info |
| hash | dump_mib | MiB | 641.2 | 641.2 | 549.6 | 641.2 | info | info |
| hash | growth_mib | MiB | 641.6 | 2.65 | 483.7 | 2.5 | bound: <= 128.0<br>rel: <= 18.50 (25% over 2.5, +16) | pass<br>pass |
| hash | idle_mib | MiB | 2,223 | 958.2 | 862.4 | 959.0 | rel: <= 1,007 (5% over 959.0) | pass |
| hash | peak_mib | MiB | 2,864 | 960.8 | 1,346 | 961.5 | info | info |
| hash | peak_x_idle | x | 1.29 | 1 | 1.56 | 1 | rel: <= 1.05 (5% over 1) | pass |
| hash | worst_write_ms | ms | 422.0 | 488.2 | 13.86 | 511.1 | rel: <= 766.7 (50% over 511.1, +10)<br>vs_v1_2_2: 1.16x v1.2.2 <= 1.3x | pass<br>pass |
| hash | writes | commands | 430,760 | 536,640 | 338,480 | 495,000 | info | info |
| zset | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| zset | bgsave_s | s | 3.5 | 3.3 | 3.29 | 3.28 | info | info |
| zset | cgroup_growth_mib | MiB | 940.7 | 443.6 | 355.5 | 468.3 | info | info |
| zset | dirty_peak_mib | MiB | 386.7 | 418.4 | 3.75 | 434.2 | info | info |
| zset | dump_mib | MiB | 458.1 | 458.1 | 412.2 | 458.1 | info | info |
| zset | growth_mib | MiB | 460.6 | 13.97 | 336.2 | 11.74 | bound: <= 128.0<br>rel: <= 27.74 (25% over 11.74, +16) | pass<br>pass |
| zset | idle_mib | MiB | 2,004 | 1,156 | 1,235 | 1,426 | rel: <= 1,498 (5% over 1,426) | pass |
| zset | peak_mib | MiB | 2,464 | 1,170 | 1,572 | 1,438 | info | info |
| zset | peak_x_idle | x | 1.23 | 1.01 | 1.27 | 1.01 | rel: <= 1.06 (5% over 1.01) | pass |
| zset | worst_write_ms | ms | 380.6 | 274.1 | 29.16 | 357.6 | rel: <= 536.4 (50% over 357.6, +10)<br>vs_v1_2_2: 0.72x v1.2.2 <= 1.3x | pass<br>pass |
| zset | writes | commands | 216,880 | 365,040 | 296,480 | 330,960 | info | info |

## 48-zset-rank-range

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | zadd_new_srv_us | us | 1.63 | 2.66 | 1.54 | 2.21 | info | info |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcard_after | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcount_srv_us | us | 58.06 | 1.44 | 1.98 | 0.857 | info | info |
| n100k | zcount_us | us | 109.1 | 55.75 | 61.40 | 49.94 | vs_v1_2_2: 0.51x v1.2.2 <= 1x | pass |
| n100k | zincrby_move_srv_us | us | 1.1 | 1.89 | 1.08 | 3.09 | info | info |
| n100k | zrange_deep_srv_us | us | 149.8 | 2.01 | 1.79 | 0.81 | info | info |
| n100k | zrange_deep_us | us | 253.1 | 75.50 | 71.63 | 60.88 | vs_v1_2_2: 0.30x v1.2.2 <= 1x | pass |
| n100k | zrangebyscore_10_srv_us | us | 2.05 | 1.06 | 2.51 | 1.1 | info | info |
| n100k | zrangebyscore_10_us | us | 65.72 | 60.99 | 76.60 | 67.34 | info | info |
| n100k | zrangebyscore_off_srv_us | us | 768.3 | 1.98 | 2.38 | 1.01 | info | info |
| n100k | zrangebyscore_off_us | us | 848.2 | 77.96 | 76.71 | 65.95 | vs_v1_2_2: 0.09x v1.2.2 <= 0.333333x | pass |
| n100k | zrank_srv_us | us | 137.1 | 1.12 | 1.12 | 0.29 | info | info |
| n100k | zrank_us | us | 230.5 | 62.58 | 47.11 | 48.60 | vs_v1_2_2: 0.27x v1.2.2 <= 1x | pass |
| n100k | zrem_srv_us | us | 0.548 | 0.329 | 0.558 | 2.05 | info | info |
| n100k | zrevrank_srv_us | us | 136.7 | 1.19 | 0.983 | 0.12 | info | info |
| n100k | zrevrank_us | us | 230.2 | 63.19 | 47.61 | 50.51 | vs_v1_2_2: 0.27x v1.2.2 <= 1x | pass |
| n1k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1k | zadd_new_srv_us | us | 1.01 | 1.05 | 0.714 | 2.17 | info | info |
| n1k | zcard | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1k | zcard_after | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1k | zcount_srv_us | us | 2.04 | 0.266 | 0.464 | 0.026 | info | info |
| n1k | zcount_us | us | 63.81 | 48.07 | 45.86 | 49.62 | info | info |
| n1k | zincrby_move_srv_us | us | 1.01 | 1.64 | 0.69 | 1.05 | info | info |
| n1k | zrange_deep_srv_us | us | 3.13 | 0.065 | 1.25 | 1.35 | info | info |
| n1k | zrange_deep_us | us | 77.06 | 64.69 | 71.65 | 71.39 | info | info |
| n1k | zrangebyscore_10_srv_us | us | 1.56 | 1.02 | 1.06 | 2.15 | info | info |
| n1k | zrangebyscore_10_us | us | 65.13 | 61.97 | 61.09 | 83.41 | info | info |
| n1k | zrangebyscore_off_srv_us | us | 10.48 | 1.38 | 1.09 | 1.01 | info | info |
| n1k | zrangebyscore_off_us | us | 88.98 | 65.83 | 61.13 | 63.55 | info | info |
| n1k | zrank_srv_us | us | 1.01 | 0.423 | 0.395 | 0.008 | info | info |
| n1k | zrank_us | us | 51.80 | 55.00 | 45.32 | 49.93 | info | info |
| n1k | zrem_srv_us | us | 0.094 | 0.194 | 0.47 | 0.388 | info | info |
| n1k | zrevrank_srv_us | us | 1.71 | 0.294 | 0.948 | 0.007 | info | info |
| n1k | zrevrank_us | us | 58.06 | 54.26 | 60.74 | 51.97 | info | info |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | zadd_new_srv_us | us | 2.3 | 3.39 | 3.18 | 3.51 | info | info |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcard_after | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcount_srv_us | us | 762.2 | 0.98 | 2.43 | 2.18 | info | info |
| n1m | zcount_us | us | 837.8 | 48.53 | 53.68 | 67.40 | vs_v1_2_2: 0.06x v1.2.2 <= 0.333333x | pass |
| n1m | zincrby_move_srv_us | us | 1.51 | 2.38 | 1.49 | 2.82 | info | info |
| n1m | zrange_deep_srv_us | us | 1,933 | 1.07 | 2.14 | 2.02 | info | info |
| n1m | zrange_deep_us | us | 2,024 | 58.25 | 72.96 | 78.54 | vs_v1_2_2: 0.03x v1.2.2 <= 0.142857x | pass |
| n1m | zrangebyscore_10_srv_us | us | 1.93 | 1.1 | 1.38 | 2.96 | info | info |
| n1m | zrangebyscore_10_us | us | 62.53 | 61.94 | 61.14 | 82.85 | info | info |
| n1m | zrangebyscore_off_srv_us | us | 10,329 | 1.05 | 2.66 | 2.57 | info | info |
| n1m | zrangebyscore_off_us | us | 10,513 | 62.01 | 69.15 | 82.43 | vs_v1_2_2: 0.01x v1.2.2 <= 0.025x | pass |
| n1m | zrank_srv_us | us | 1,512 | 0.4 | 1.96 | 1.69 | info | info |
| n1m | zrank_us | us | 1,586 | 45.86 | 62.41 | 67.05 | vs_v1_2_2: 0.03x v1.2.2 <= 0.142857x | pass |
| n1m | zrem_srv_us | us | 0.884 | 1.53 | 0.997 | 0.958 | info | info |
| n1m | zrevrank_srv_us | us | 1,487 | 0.02 | 1.54 | 1.24 | info | info |
| n1m | zrevrank_us | us | 1,560 | 46.98 | 61.02 | 66.17 | vs_v1_2_2: 0.03x v1.2.2 <= 0.142857x | pass |

## 52-small-lists-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| load-batch | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| load-batch | push_s | s | 1.59 | 1.66 | 1.6 | 2.21 | info | info |
| load-batch | rss_per_element | B | 64.54 | 13.54 | 14.36 | 13.51 | rel: <= 14.86 (10% over 13.51, +1)<br>vs_redis: 0.94x Redis <= 1.5x<br>vs_v1_2_2: 0.21x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load-batch | usage_one | B | 3,144 | 3,974 | 3,641 | 3,974 | info | info |
| load-batch | used_per_element | B | 48.40 | 13.25 | 13.85 | 13.25 | rel: <= 14.25 (5% over 13.25, +1)<br>vs_redis: 0.96x Redis <= 1.3x<br>vs_v1_2_2: 0.27x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| load | push_s | s | 4.81 | 4.98 | 5.18 | 8.7 | info | info |
| load | rss_per_element | B | 76.15 | 14.07 | 14.34 | 14.07 | rel: <= 15.48 (10% over 14.07, +1)<br>vs_redis: 0.98x Redis <= 1.5x<br>vs_v1_2_2: 0.18x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load | usage_one | B | 3,144 | 4,134 | 3,641 | 4,134 | info | info |
| load | used_per_element | B | 59.70 | 13.78 | 13.85 | 13.78 | rel: <= 14.78 (5% over 13.78, +1)<br>vs_redis: 1.00x Redis <= 1.3x<br>vs_v1_2_2: 0.23x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size32 | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| size32 | push_s | s | 1.84 | 1.7 | 1.84 | 1.98 | info | info |
| size32 | rss_per_element | B | 80.51 | 35.72 | 35.57 | 35.63 | rel: <= 39.20 (10% over 35.63, +1)<br>vs_redis: 1.00x Redis <= 1.5x<br>vs_v1_2_2: 0.44x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size32 | usage_one | B | 9,744 | 10,566 | 10,376 | 10,566 | info | info |
| size32 | used_per_element | B | 64.40 | 35.22 | 34.76 | 35.22 | rel: <= 36.98 (5% over 35.22, +1)<br>vs_redis: 1.01x Redis <= 1.3x<br>vs_v1_2_2: 0.55x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size64 | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| size64 | push_s | s | 2.03 | 1.91 | 2.16 | 2.59 | info | info |
| size64 | rss_per_element | B | 112.5 | 69.66 | 70.61 | 69.63 | rel: <= 76.59 (10% over 69.63, +1)<br>vs_redis: 0.99x Redis <= 1.5x<br>vs_v1_2_2: 0.62x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size64 | usage_one | B | 19,344 | 20,198 | 20,323 | 20,198 | info | info |
| size64 | used_per_element | B | 96.40 | 67.33 | 69.03 | 67.33 | rel: <= 70.70 (5% over 67.33, +1)<br>vs_redis: 0.98x Redis <= 1.3x<br>vs_v1_2_2: 0.70x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| timeline | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| timeline | push_s | s | 48.78 | 40.22 | 52.82 | 46.84 | info | info |
| timeline | rss_per_element | B | 96.59 | 16.68 | 14.34 | 16.72 | rel: <= 18.40 (10% over 16.72, +1)<br>vs_redis: 1.16x Redis <= 1.4x<br>vs_v1_2_2: 0.17x v1.2.2 <= 0.5x | pass<br>pass<br>pass |
| timeline | usage_one | B | 3,144 | 4,134 | 3,641 | 4,134 | info | info |
| timeline | used_per_element | B | 64.40 | 13.79 | 13.87 | 13.79 | rel: <= 14.79 (5% over 13.79, +1)<br>vs_redis: 0.99x Redis <= 1.3x<br>vs_v1_2_2: 0.21x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| tiny | list_len | elements | 30.00 | 30.00 | 30.00 | 30.00 | bound: == 30.00 | pass |
| tiny | push_s | s | 0.481 | 0.446 | 0.449 | 0.832 | info | info |
| tiny | rss_per_element | B | 71.75 | 18.84 | 15.05 | 18.19 | info | info |
| tiny | usage_one | B | 444.0 | 518.0 | 401.0 | 518.0 | info | info |
| tiny | used_per_element | B | 53.03 | 17.31 | 14.80 | 17.30 | rel: <= 18.30 (5% over 17.30, +1)<br>vs_redis: 1.17x Redis <= 1.3x<br>vs_v1_2_2: 0.33x v1.2.2 <= 0.8x | pass<br>pass<br>pass |

## 53-large-string-writes

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| s64m | append_1k_srv_us | us | 36,754 | 0.641 | 0.917 | 1.09 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | append_1k_strlen | bytes | 67,142,656 | 73,255,936 | 73,255,936 | 73,255,936 | bound: == 73,255,936 | pass |
| s64m | append_1k_us | us | 37,004 | 48.30 | 49.06 | 56.95 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 0.98x Redis <= 2x | pass<br>pass |
| s64m | append_3b_srv_us | us | 36,580 | 1.07 | 0.269 | 0.048 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | append_3b_strlen | bytes | 67,108,963 | 67,126,873 | 67,126,873 | 67,126,873 | bound: == 67,126,873 | pass |
| s64m | append_3b_us | us | 36,811 | 54.60 | 45.53 | 48.98 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.20x Redis <= 2x | pass<br>pass |
| s64m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| s64m | bitfield_get_srv_us | us | 73,205 | 0.792 | 0.363 | 0.759 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | bitfield_get_us | us | 73,468 | 63.26 | 49.55 | 56.01 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.28x Redis <= 2x | pass<br>pass |
| s64m | setbit_change_srv_us | us | 73,810 | 1.73 | 0.242 | 1.77 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setbit_change_us | us | 74,069 | 57.57 | 46.63 | 55.04 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.23x Redis <= 2x | pass<br>pass |
| s64m | setbit_noop_srv_us | us | 36,487 | 0.092 | 0.209 | 0.206 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setbit_noop_us | us | 36,697 | 48.11 | 47.89 | 51.28 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.00x Redis <= 2x | pass<br>pass |
| s64m | setrange_gap_srv_us | us | 73,640 | 0.624 | 0.774 | 0.677 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setrange_gap_strlen | bytes | 67,142,755 | 73,273,945 | 73,273,945 | 73,273,945 | bound: == 73,273,945 | pass |
| s64m | setrange_gap_us | us | 73,889 | 48.41 | 47.15 | 54.55 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.03x Redis <= 2x | pass<br>pass |
| s64m | setrange_grow_srv_us | us | 73,887 | 0.021 | 0.29 | 2.01 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setrange_grow_strlen | bytes | 67,108,963 | 67,126,873 | 67,126,873 | 67,126,873 | bound: == 67,126,873 | pass |
| s64m | setrange_grow_us | us | 74,125 | 48.21 | 47.07 | 69.51 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.02x Redis <= 2x | pass<br>pass |

## 55-idle-connection-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio-idle | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| tokio-idle | open_s | s | 4.46 | 0.335 | 1.27 | 4.47 | info | info |
| tokio-idle | rss_per_conn | B | 23,492 | 11,970 | 2,026 | 11,913 | rel: <= 13,105 (10% over 11,913, +1024) | pass |
| tokio-idle | used_per_conn | B | 27,080 | 11,455 | 2,799 | 11,408 | rel: <= 11,978 (5% over 11,408, +256)<br>ratio: gain over v1.2.2 2.36x >= 1.42x (60% of recorded 2.37x) | pass<br>pass |
| tokio-ping | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| tokio-ping | open_s | s | 3.57 | 0.455 | 1.39 | 5.63 | info | info |
| tokio-ping | rss_per_conn | B | 23,493 | 11,996 | 4,980 | 11,945 | rel: <= 13,140 (10% over 11,945, +1024) | pass |
| tokio-ping | used_per_conn | B | 27,080 | 11,463 | 2,799 | 11,416 | rel: <= 11,986 (5% over 11,416, +256)<br>ratio: gain over v1.2.2 2.36x >= 1.42x (60% of recorded 2.37x) | pass<br>pass |
| uring-idle | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| uring-idle | open_s | s | 0.309 | 0.23 | 0.229 | 0.267 | info | info |
| uring-idle | rss_per_conn | B | 19,412 | 12,684 | 2,025 | 12,549 | rel: <= 13,804 (10% over 12,549, +1024) | pass |
| uring-idle | used_per_conn | B | 170,616 | 12,398 | 2,800 | 12,223 | rel: <= 12,834 (5% over 12,223, +256)<br>ratio: gain over v1.2.2 13.76x >= 8.38x (60% of recorded 13.96x) | pass<br>pass |
| uring-ping | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| uring-ping | open_s | s | 0.405 | 0.316 | 1.35 | 0.342 | info | info |
| uring-ping | rss_per_conn | B | 19,447 | 12,748 | 5,110 | 12,581 | rel: <= 13,839 (10% over 12,581, +1024) | pass |
| uring-ping | used_per_conn | B | 170,616 | 12,407 | 2,799 | 12,231 | rel: <= 12,843 (5% over 12,231, +256)<br>ratio: gain over v1.2.2 13.75x >= 8.37x (60% of recorded 13.95x) | pass<br>pass |

## 57-xinfo-stream-nodes

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| per-node | radix_tree_keys | keys | - | 100,000 | - | 100,000 | bound: == 100,000 | pass |
| per-node | xadd_alone_avg_ms | ms | - | 0.034 | - | 0.034 | info | info |
| per-node | xadd_alone_max_ms | ms | - | 0.391 | - | 0.071 | info | info |
| per-node | xadd_alone_p99_ms | ms | - | 0.055 | - | 0.055 | info | info |
| per-node | xadd_beside_avg_ms | ms | - | 0.042 | - | 0.046 | info | info |
| per-node | xadd_beside_max_ms | ms | - | 0.095 | - | 0.599 | info | info |
| per-node | xadd_beside_p99_ms | ms | - | 0.071 | - | 0.071 | info | info |
| per-node | xinfo_avg_ms | ms | - | 0.108 | - | 0.111 | info | info |
| per-node | xinfo_beside_avg_ms | ms | - | 0.113 | - | 0.0989 | info | info |
| per-node | xinfo_beside_calls | calls | - | 2,610 | - | 3,060 | bound: >= 5 | pass |
| per-node | xinfo_p99_ms | ms | - | 0.131 | - | 0.133 | info | info |
| per-node | xinfo_srv_us | us | - | 7.2 | - | 7.14 | rel: <= 26.91 (100% over 6.91, +20, recorded 7.14 scaled by host speed 1.03x (host)) | pass |
| s1m | radix_tree_keys | keys | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| s1m | xadd_alone_avg_ms | ms | 0.033 | 0.029 | 0.029 | 0.037 | info | info |
| s1m | xadd_alone_max_ms | ms | 0.071 | 0.239 | 0.455 | 0.391 | info | info |
| s1m | xadd_alone_p99_ms | ms | 0.055 | 0.047 | 0.047 | 0.063 | info | info |
| s1m | xadd_beside_avg_ms | ms | 9.29 | 0.038 | 0.037 | 0.04 | info | info |
| s1m | xadd_beside_max_ms | ms | 32.51 | 0.391 | 0.159 | 0.495 | info | info |
| s1m | xadd_beside_p99_ms | ms | 29.81 | 0.063 | 0.055 | 0.063 | vs_v1_2_2: 0.00x v1.2.2 <= 0.2x | pass |
| s1m | xinfo_avg_ms | ms | 29.50 | 0.0849 | 0.0783 | 0.107 | vs_v1_2_2: 0.00x v1.2.2 <= 0.1x<br>vs_redis: 1.08x Redis <= 3x | pass<br>pass |
| s1m | xinfo_beside_avg_ms | ms | 29.66 | 0.0906 | 0.0898 | 0.105 | info | info |
| s1m | xinfo_beside_calls | calls | 635.0 | 3,152 | 3,126 | 2,758 | bound: >= 5 | pass |
| s1m | xinfo_p99_ms | ms | 31.12 | 0.105 | 0.114 | 0.132 | info | info |
| s1m | xinfo_srv_us | us | 29,214 | 3.42 | 2.65 | 6.17 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>rel: <= 26.16 (100% over 6.16, +20, recorded 6.17 scaled by host speed 1.00x (group)) | pass<br>pass |

## 58-rss-per-key

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| 10k-4k | rss_mb | MiB | 53.52 | 56.45 | 63.00 | 56.54 | vs_redis: 0.90x Redis <= 1.1x | pass |
| 10k-4k | rss_over_used | x | 1.28 | 1.33 | 1.24 | 1.33 | rel: <= 1.39 (5% over 1.33) | pass |
| 10k-4k | used_mb | MiB | 41.75 | 42.59 | 50.74 | 42.59 | info | info |
| 10k-mixed-conns | rss_mb | MiB | 124.6 | 84.41 | 121.0 | 84.77 | vs_redis: 0.70x Redis <= 1.1x | pass |
| 10k-mixed-conns | rss_over_used | x | 1.81 | 1.21 | 1.64 | 1.22 | rel: <= 1.28 (5% over 1.22) | pass |
| 10k-mixed-conns | used_mb | MiB | 68.90 | 69.58 | 73.95 | 69.56 | info | info |
| 10k-mixed | rss_mb | MiB | 80.51 | 83.23 | 86.97 | 83.23 | vs_redis: 0.96x Redis <= 1.1x | pass |
| 10k-mixed | rss_over_used | x | 1.17 | 1.2 | 1.18 | 1.2 | rel: <= 1.26 (5% over 1.2) | pass |
| 10k-mixed | used_mb | MiB | 68.54 | 69.17 | 73.91 | 69.17 | info | info |
| 200k-4k | rss_mb | MiB | 820.5 | 838.4 | 1,022 | 838.5 | vs_redis: 0.82x Redis <= 1.1x | pass |
| 200k-4k | rss_over_used | x | 1.02 | 1.02 | 1.02 | 1.02 | rel: <= 1.07 (5% over 1.02) | pass |
| 200k-4k | used_mb | MiB | 807.0 | 823.8 | 998.5 | 823.8 | info | info |
| 50k-4k | rss_mb | MiB | 214.8 | 220.6 | 265.0 | 220.9 | vs_redis: 0.83x Redis <= 1.1x | pass |
| 50k-4k | rss_over_used | x | 1.06 | 1.07 | 1.06 | 1.07 | rel: <= 1.12 (5% over 1.07) | pass |
| 50k-4k | used_mb | MiB | 202.8 | 207.0 | 250.2 | 207.0 | info | info |
| full-10k-4k | rss_mb | MiB | 89.38 | 59.13 | 63.18 | 60.17 | vs_redis: 0.94x Redis <= 1.1x | pass |
| full-10k-4k | rss_over_used | x | 2.14 | 1.39 | 1.25 | 1.41 | rel: <= 1.48 (5% over 1.41)<br>ratio: gain over v1.2.2 1.54x >= 0.91x (60% of recorded 1.51x) | pass<br>pass |
| full-10k-4k | used_mb | MiB | 41.78 | 42.62 | 50.74 | 42.62 | info | info |
| full-10k-mixed-conns | rss_mb | MiB | 328.2 | 88.46 | 121.5 | 89.14 | vs_redis: 0.73x Redis <= 1.1x | pass |
| full-10k-mixed-conns | rss_over_used | x | 4.76 | 1.27 | 1.64 | 1.28 | rel: <= 1.35 (5% over 1.28)<br>ratio: gain over v1.2.2 3.75x >= 2.26x (60% of recorded 3.76x) | pass<br>pass |
| full-10k-mixed-conns | used_mb | MiB | 68.92 | 69.61 | 73.95 | 69.59 | info | info |
| full-10k-mixed | rss_mb | MiB | 114.4 | 85.89 | 86.76 | 86.38 | vs_redis: 0.99x Redis <= 1.1x | pass |
| full-10k-mixed | rss_over_used | x | 1.67 | 1.24 | 1.17 | 1.25 | rel: <= 1.31 (5% over 1.25)<br>ratio: gain over v1.2.2 1.34x >= 0.80x (60% of recorded 1.33x) | pass<br>pass |
| full-10k-mixed | used_mb | MiB | 68.56 | 69.21 | 73.91 | 69.21 | info | info |
| full-200k-4k | rss_mb | MiB | 1,104 | 841.2 | 1,023 | 842.1 | vs_redis: 0.82x Redis <= 1.1x | pass |
| full-200k-4k | rss_over_used | x | 1.37 | 1.02 | 1.02 | 1.02 | rel: <= 1.07 (5% over 1.02)<br>ratio: gain over v1.2.2 1.34x >= 0.80x (60% of recorded 1.34x) | pass<br>pass |
| full-200k-4k | used_mb | MiB | 807.0 | 823.8 | 998.5 | 823.8 | info | info |
| full-50k-4k | rss_mb | MiB | 304.1 | 224.1 | 264.9 | 224.8 | vs_redis: 0.85x Redis <= 1.1x | pass |
| full-50k-4k | rss_over_used | x | 1.5 | 1.08 | 1.06 | 1.09 | rel: <= 1.14 (5% over 1.09)<br>ratio: gain over v1.2.2 1.39x >= 0.83x (60% of recorded 1.38x) | pass<br>pass |
| full-50k-4k | used_mb | MiB | 202.8 | 207.0 | 250.2 | 207.0 | info | info |
| full-idle | rss_mb | MiB | 38.58 | 17.54 | 12.59 | 18.50 | rel: <= 20.50 (10% over 18.50, +2) | pass |
| full-idle | used_mb | MiB | 1.45 | 1.41 | 0.775 | 1.41 | info | info |
| idle | rss_mb | MiB | 12.60 | 14.70 | 12.57 | 15.28 | rel: <= 17.28 (10% over 15.28, +2) | pass |
| idle | used_mb | MiB | 1.42 | 1.38 | 0.775 | 1.38 | info | info |

## 59-zremrangebylex

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | empty_srv_us | us | 909.6 | 2.16 | 1.43 | 1.5 | info | info |
| n100k | empty_us | us | 977.0 | 51.87 | 53.69 | 50.73 | vs_v1_2_2: 0.05x v1.2.2 <= 0.25x<br>vs_redis: 0.97x Redis <= 2x | pass<br>pass |
| n100k | remove10_srv_us | us | 885.0 | 7.06 | 6.08 | 7.33 | info | info |
| n100k | remove10_us | us | 967.3 | 58.15 | 71.19 | 60.06 | vs_v1_2_2: 0.06x v1.2.2 <= 0.25x<br>vs_redis: 0.82x Redis <= 2x | pass<br>pass |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcard_after | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n10k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n10k | empty_srv_us | us | 87.12 | 1.02 | 0.696 | 2.97 | info | info |
| n10k | empty_us | us | 139.1 | 48.10 | 46.66 | 69.70 | info | info |
| n10k | remove10_srv_us | us | 93.95 | 5.11 | 2.91 | 8.27 | info | info |
| n10k | remove10_us | us | 145.6 | 54.48 | 59.88 | 78.06 | info | info |
| n10k | zcard | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | zcard_after | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | empty_srv_us | us | 15,149 | 3.68 | 2.34 | 4.05 | info | info |
| n1m | empty_us | us | 15,369 | 66.80 | 62.80 | 69.93 | vs_v1_2_2: 0.00x v1.2.2 <= 0.0166667x<br>vs_redis: 1.06x Redis <= 2x | pass<br>pass |
| n1m | remove10_srv_us | us | 14,600 | 9.89 | 4.99 | 9.26 | info | info |
| n1m | remove10_us | us | 14,761 | 76.06 | 68.07 | 78.29 | vs_v1_2_2: 0.01x v1.2.2 <= 0.0166667x<br>vs_redis: 1.12x Redis <= 2x | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcard_after | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |

## 60-instruction-counts

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| access | access_overhead_pct_GET_100_p16 | % | - | 2.24 | - | 2.43 | bound: <= 3 | pass |
| access | access_overhead_pct_GET_1K_p16 | % | - | 1.48 | - | 1.89 | bound: <= 3 | pass |
| access | access_overhead_pct_HGET | % | - | 1.84 | - | 1.93 | bound: <= 3 | pass |
| access | access_overhead_pct_INCR | % | - | 1.65 | - | 1.75 | bound: <= 3 | pass |
| access | access_overhead_pct_LPOP | % | - | 1.44 | - | 1.65 | bound: <= 3 | pass |
| access | access_overhead_pct_LPUSH | % | - | 1.54 | - | 1.68 | bound: <= 3 | pass |
| access | access_overhead_pct_MGET16 | % | - | 0.415 | - | 0.62 | bound: <= 3 | pass |
| access | access_overhead_pct_SET_100_p16 | % | - | 1.99 | - | 1.88 | bound: <= 3 | pass |
| access | access_overhead_pct_SET_1K_p16 | % | - | 1.89 | - | 1.9 | bound: <= 3 | pass |
| access | ir_GET_100_p16_no | instr | - | 2,900 | - | 2,883 | rel: <= 2,969 (3% over 2,883) | pass |
| access | ir_GET_100_p16_yes | instr | - | 2,965 | - | 2,953 | rel: <= 3,042 (3% over 2,953) | pass |
| access | ir_GET_1K_p16_no | instr | - | 3,450 | - | 3,438 | rel: <= 3,610 (5% over 3,438) | pass |
| access | ir_GET_1K_p16_yes | instr | - | 3,501 | - | 3,503 | rel: <= 3,678 (5% over 3,503) | pass |
| access | ir_HGET_no | instr | - | 3,859 | - | 3,843 | rel: <= 3,958 (3% over 3,843) | pass |
| access | ir_HGET_yes | instr | - | 3,930 | - | 3,917 | rel: <= 4,035 (3% over 3,917) | pass |
| access | ir_INCR_no | instr | - | 4,063 | - | 4,055 | rel: <= 4,177 (3% over 4,055) | pass |
| access | ir_INCR_yes | instr | - | 4,130 | - | 4,126 | rel: <= 4,250 (3% over 4,126) | pass |
| access | ir_LPOP_no | instr | - | 4,317 | - | 4,308 | rel: <= 4,437 (3% over 4,308) | pass |
| access | ir_LPOP_yes | instr | - | 4,379 | - | 4,379 | rel: <= 4,510 (3% over 4,379) | pass |
| access | ir_LPUSH_no | instr | - | 4,356 | - | 4,342 | rel: <= 4,472 (3% over 4,342) | pass |
| access | ir_LPUSH_yes | instr | - | 4,423 | - | 4,415 | rel: <= 4,547 (3% over 4,415) | pass |
| access | ir_MGET16_no | instr | - | 20,484 | - | 20,487 | rel: <= 21,102 (3% over 20,487) | pass |
| access | ir_MGET16_yes | instr | - | 20,569 | - | 20,614 | rel: <= 21,232 (3% over 20,614) | pass |
| access | ir_SET_100_p16_no | instr | - | 3,572 | - | 3,564 | rel: <= 3,671 (3% over 3,564) | pass |
| access | ir_SET_100_p16_yes | instr | - | 3,643 | - | 3,631 | rel: <= 3,740 (3% over 3,631) | pass |
| access | ir_SET_1K_p16_no | instr | - | 3,752 | - | 3,739 | rel: <= 3,926 (5% over 3,739) | pass |
| access | ir_SET_1K_p16_yes | instr | - | 3,823 | - | 3,810 | rel: <= 4,000 (5% over 3,810) | pass |
| core | ir_DEL | instr | 4,031 | 3,964 | - | 3,953 | rel: <= 4,072 (3% over 3,953) | pass |
| core | ir_GET_100 | instr | 2,921 | 2,895 | - | 2,888 | rel: <= 2,975 (3% over 2,888) | pass |
| core | ir_GET_1K | instr | 3,472 | 3,450 | - | 3,436 | rel: <= 3,608 (5% over 3,436) | pass |
| core | ir_INCR | instr | 4,100 | 4,063 | - | 4,057 | rel: <= 4,179 (3% over 4,057) | pass |
| core | ir_LPOP | instr | 4,306 | 4,156 | - | 4,151 | rel: <= 4,276 (3% over 4,151) | pass |
| core | ir_LPUSH | instr | 4,130 | 4,021 | - | 4,027 | rel: <= 4,148 (3% over 4,027) | pass |
| core | ir_RPUSH | instr | 4,881 | 4,809 | - | 4,805 | rel: <= 4,949 (3% over 4,805) | pass |
| core | ir_SET_100 | instr | 3,641 | 3,575 | - | 3,564 | rel: <= 3,671 (3% over 3,564) | pass |
| core | ir_SET_1K | instr | 4,565 | 3,753 | - | 3,741 | rel: <= 3,928 (5% over 3,741) | pass |
| hashes | ir_HDEL_HSET_H10 | instr | 10,428 | 8,793 | - | 8,775 | rel: <= 9,038 (3% over 8,775) | pass |
| hashes | ir_HDEL_HSET_H100000 | instr | 10,278 | 9,095 | - | 9,079 | rel: <= 9,351 (3% over 9,079) | pass |
| hashes | ir_HDEL_HSET_H128 | instr | 12,831 | 9,343 | - | 9,321 | rel: <= 9,601 (3% over 9,321) | pass |
| hashes | ir_HGETALL_H10 | instr | 11,606 | 6,986 | - | 6,978 | rel: <= 7,187 (3% over 6,978) | pass |
| hashes | ir_HGETALL_H100000 | instr | 75,401,783 | 28,914,152 | - | 28,912,940 | rel: <= 29,780,328 (3% over 28,912,940) | pass |
| hashes | ir_HGETALL_H128 | instr | 100,890 | 43,627 | - | 43,610 | rel: <= 44,918 (3% over 43,610) | pass |
| hashes | ir_HGET_HIT_H10 | instr | 3,777 | 3,437 | - | 3,422 | rel: <= 3,525 (3% over 3,422) | pass |
| hashes | ir_HGET_HIT_H100000 | instr | 3,782 | 3,555 | - | 3,523 | rel: <= 3,629 (3% over 3,523) | pass |
| hashes | ir_HGET_HIT_H128 | instr | 3,779 | 3,497 | - | 3,491 | rel: <= 3,596 (3% over 3,491) | pass |
| hashes | ir_HINCRBY_H10 | instr | 5,815 | 5,302 | - | 5,288 | rel: <= 5,447 (3% over 5,288) | pass |
| hashes | ir_HINCRBY_H100000 | instr | 5,822 | 5,339 | - | 5,295 | rel: <= 5,454 (3% over 5,295) | pass |
| hashes | ir_HINCRBY_H128 | instr | 5,816 | 5,515 | - | 5,504 | rel: <= 5,669 (3% over 5,504) | pass |
| hashes | ir_HMGET_H10 | instr | 7,390 | 6,139 | - | 6,126 | rel: <= 6,310 (3% over 6,126) | pass |
| hashes | ir_HMGET_H100000 | instr | 7,412 | 6,474 | - | 6,462 | rel: <= 6,656 (3% over 6,462) | pass |
| hashes | ir_HMGET_H128 | instr | 7,396 | 6,456 | - | 6,443 | rel: <= 6,636 (3% over 6,443) | pass |
| hashes | ir_HSET_H10 | instr | 5,145 | 3,864 | - | 3,855 | rel: <= 3,971 (3% over 3,855) | pass |
| hashes | ir_HSET_H100000 | instr | 5,151 | 4,032 | - | 4,027 | rel: <= 4,148 (3% over 4,027) | pass |
| hashes | ir_HSET_H128 | instr | 5,145 | 3,932 | - | 3,923 | rel: <= 4,041 (3% over 3,923) | pass |
| search | ir_aggregate_filter_knn_ttl0 | instr | - | 6,490,627 | - | 6,239,214 | rel: <= 6,301,606 (1% over 6,239,214) | **FAIL** |
| search | ir_aggregate_filter_knn_ttl1 | instr | - | 11,301,816 | - | 10,842,915 | rel: <= 10,951,344 (1% over 10,842,915) | **FAIL** |
| search | ir_aggregate_knn_ttl0 | instr | - | 18,267,186 | - | 18,226,077 | rel: <= 18,408,338 (1% over 18,226,077) | pass |
| search | ir_aggregate_knn_ttl1 | instr | - | 21,742,886 | - | 21,699,569 | rel: <= 21,916,565 (1% over 21,699,569) | pass |
| search | ir_search_filter_knn_ttl0 | instr | - | 333,857 | - | 354,857 | rel: <= 358,406 (1% over 354,857) | pass |
| search | ir_search_filter_knn_ttl1 | instr | - | 4,909,314 | - | 4,712,555 | rel: <= 4,759,681 (1% over 4,712,555) | **FAIL** |
| search | ir_search_knn_ttl0 | instr | - | 505,794 | - | 561,935 | rel: <= 567,554 (1% over 561,935) | pass |
| search | ir_search_knn_ttl1 | instr | - | 506,446 | - | 566,432 | rel: <= 572,096 (1% over 566,432) | pass |
| search | ir_search_tag_ttl0 | instr | - | 140,105 | - | 182,344 | rel: <= 184,167 (1% over 182,344) | pass |
| search | ir_search_tag_ttl1 | instr | - | 4,716,824 | - | 4,517,048 | rel: <= 4,562,218 (1% over 4,517,048) | **FAIL** |
| sets | ir_SADD_I512 | instr | - | 3,736 | - | 3,725 | rel: <= 3,837 (3% over 3,725) | pass |
| sets | ir_SADD_S100000 | instr | - | 3,835 | - | 3,826 | rel: <= 3,941 (3% over 3,826) | pass |
| sets | ir_SADD_S128 | instr | - | 3,768 | - | 3,761 | rel: <= 3,874 (3% over 3,761) | pass |
| sets | ir_SINTERSTORE_S100000 | instr | - | 763,110 | - | 806,507 | rel: <= 830,702 (3% over 806,507) | pass |
| sets | ir_SISMEMBER_HIT_I512 | instr | - | 3,506 | - | 3,491 | rel: <= 3,596 (3% over 3,491) | pass |
| sets | ir_SISMEMBER_HIT_S100000 | instr | - | 3,609 | - | 3,595 | rel: <= 3,703 (3% over 3,595) | pass |
| sets | ir_SISMEMBER_HIT_S128 | instr | - | 3,546 | - | 3,534 | rel: <= 3,640 (3% over 3,534) | pass |
| sets | ir_SMEMBERS_S100000 | instr | - | 15,842,298 | - | 15,825,287 | rel: <= 16,300,046 (3% over 15,825,287) | pass |
| sets | ir_SMISMEMBER_I512 | instr | - | 6,070 | - | 6,066 | rel: <= 6,248 (3% over 6,066) | pass |
| sets | ir_SMISMEMBER_S100000 | instr | - | 6,356 | - | 6,342 | rel: <= 6,532 (3% over 6,342) | pass |
| sets | ir_SMISMEMBER_S128 | instr | - | 6,235 | - | 6,220 | rel: <= 6,407 (3% over 6,220) | pass |
| sets | ir_SPOP_SADD_I512 | instr | - | 8,510 | - | 8,492 | rel: <= 8,747 (3% over 8,492) | pass |
| sets | ir_SPOP_SADD_S100000 | instr | - | 8,738 | - | 8,722 | rel: <= 8,984 (3% over 8,722) | pass |
| sets | ir_SPOP_SADD_S128 | instr | - | 9,685 | - | 9,622 | rel: <= 9,911 (3% over 9,622) | pass |
| sets | ir_SREM_SADD_I512 | instr | - | 8,351 | - | 8,330 | rel: <= 8,580 (3% over 8,330) | pass |
| sets | ir_SREM_SADD_S100000 | instr | - | 8,622 | - | 8,605 | rel: <= 8,863 (3% over 8,605) | pass |
| sets | ir_SREM_SADD_S128 | instr | - | 9,541 | - | 9,524 | rel: <= 9,810 (3% over 9,524) | pass |
| sets | ir_SUNIONSTORE_S100000 | instr | - | 39,398,223 | - | 49,851,912 | rel: <= 51,347,469 (3% over 49,851,912) | pass |
| stream | ir_SET_100 | instr | 3,641 | 3,576 | - | 3,563 | rel: <= 3,670 (3% over 3,563) | pass |
| stream | ir_SET_100_AOF | instr | 7,029 | 6,976 | - | 7,000 | rel: <= 7,210 (3% over 7,000) | pass |
| stream | ir_SET_100_BACKLOG | instr | 7,235 | 4,633 | - | 4,610 | rel: <= 4,748 (3% over 4,610) | pass |
| stream | ir_SET_100_REPLICA | instr | 8,355 | 5,053 | - | 5,020 | rel: <= 5,171 (3% over 5,020) | pass |
| tags | ir_EVALSHA_ALONE | instr | 19,390 | 17,845 | - | 17,620 | rel: <= 18,149 (3% over 17,620) | pass |
| tags | ir_EVALSHA_TAG | instr | 20,696 | 16,623 | - | 16,420 | rel: <= 16,913 (3% over 16,420) | pass |
| tags | ir_GET_100 | instr | 3,080 | 2,817 | - | 2,825 | rel: <= 2,910 (3% over 2,825) | pass |
| tags | ir_GET_TAG | instr | 3,228 | 3,100 | - | 3,108 | rel: <= 3,201 (3% over 3,108) | pass |
| tags | ir_MGET10 | instr | 13,248 | 12,814 | - | 12,895 | rel: <= 13,282 (3% over 12,895) | pass |
| tags | ir_MULTI_2SET | instr | 19,934 | 20,363 | - | 20,337 | rel: <= 20,947 (3% over 20,337) | pass |
| tags | ir_SET_100 | instr | 3,913 | 3,658 | - | 3,649 | rel: <= 3,758 (3% over 3,649) | pass |
| tags | ir_SET_TAG | instr | 4,138 | 3,980 | - | 3,971 | rel: <= 4,090 (3% over 3,971) | pass |
| zsets | ir_GEOSEARCH_Z100000 | instr | 175,669 | 183,377 | - | 184,049 | rel: <= 193,251 (5% over 184,049) | pass |
| zsets | ir_GEOSEARCH_Z128 | instr | 60,824 | 72,441 | - | 73,401 | rel: <= 75,603 (3% over 73,401) | pass |
| zsets | ir_ZADD_EXISTING_Z100000 | instr | 7,859 | 7,338 | - | 7,277 | rel: <= 7,641 (5% over 7,277) | pass |
| zsets | ir_ZADD_EXISTING_Z128 | instr | 7,172 | 7,142 | - | 7,158 | rel: <= 7,373 (3% over 7,158) | pass |
| zsets | ir_ZADD_ZREMRANGEBYRANK_Z100000 | instr | 2,849,289 | 13,102 | - | 13,097 | rel: <= 13,752 (5% over 13,097) | pass |
| zsets | ir_ZADD_ZREMRANGEBYRANK_Z128 | instr | 16,115 | 12,288 | - | 12,262 | rel: <= 12,630 (3% over 12,262) | pass |
| zsets | ir_ZCOUNT_Z100000 | instr | 162,075 | 5,608 | - | 5,597 | rel: <= 5,877 (5% over 5,597) | pass |
| zsets | ir_ZCOUNT_Z128 | instr | 6,462 | 5,471 | - | 5,451 | rel: <= 5,615 (3% over 5,451) | pass |
| zsets | ir_ZINCRBY_Z100000 | instr | 7,393 | 6,223 | - | 6,188 | rel: <= 6,497 (5% over 6,188) | pass |
| zsets | ir_ZINCRBY_Z128 | instr | 6,817 | 5,894 | - | 5,917 | rel: <= 6,095 (3% over 5,917) | pass |
| zsets | ir_ZLEXCOUNT_EQ_Z100000 | instr | 22,618,748 | 8,669 | - | 8,641 | rel: <= 9,073 (5% over 8,641) | pass |
| zsets | ir_ZLEXCOUNT_EQ_Z128 | instr | 35,298 | 6,576 | - | 6,562 | rel: <= 6,759 (3% over 6,562) | pass |
| zsets | ir_ZPOPMIN_ZADD_Z100000 | instr | 11,916 | 11,658 | - | 11,638 | rel: <= 12,220 (5% over 11,638) | pass |
| zsets | ir_ZPOPMIN_ZADD_Z128 | instr | 11,449 | 11,751 | - | 11,695 | rel: <= 12,046 (3% over 11,695) | pass |
| zsets | ir_ZRANGEBYLEX_EQ_Z100000 | instr | 8,295,452 | 10,631 | - | 10,583 | rel: <= 11,112 (5% over 10,583) | pass |
| zsets | ir_ZRANGEBYLEX_EQ_Z128 | instr | 24,377 | 9,204 | - | 9,195 | rel: <= 9,471 (3% over 9,195) | pass |
| zsets | ir_ZRANGEBYSCORE_OFFSET_Z100000 | instr | 11,346,251 | 8,869 | - | 8,858 | rel: <= 9,301 (5% over 8,858) | pass |
| zsets | ir_ZRANGEBYSCORE_OFFSET_Z128 | instr | 26,264 | 8,517 | - | 8,501 | rel: <= 8,756 (3% over 8,501) | pass |
| zsets | ir_ZRANGEBYSCORE_Z100000 | instr | 12,702 | 8,881 | - | 8,853 | rel: <= 9,296 (5% over 8,853) | pass |
| zsets | ir_ZRANGEBYSCORE_Z128 | instr | 11,623 | 8,665 | - | 8,663 | rel: <= 8,923 (3% over 8,663) | pass |
| zsets | ir_ZRANGE_0_9_Z100000 | instr | 8,642 | 6,767 | - | 6,757 | rel: <= 7,095 (5% over 6,757) | pass |
| zsets | ir_ZRANGE_0_9_Z128 | instr | 8,607 | 6,983 | - | 6,995 | rel: <= 7,205 (3% over 6,995) | pass |
| zsets | ir_ZRANGE_DEEP_Z100000 | instr | 1,042,735 | 7,442 | - | 7,424 | rel: <= 7,795 (5% over 7,424) | pass |
| zsets | ir_ZRANGE_DEEP_Z128 | instr | 9,759 | 7,015 | - | 7,061 | rel: <= 7,273 (3% over 7,061) | pass |
| zsets | ir_ZRANK_Z100000 | instr | 831,579 | 4,031 | - | 4,027 | rel: <= 4,228 (5% over 4,027) | pass |
| zsets | ir_ZRANK_Z128 | instr | 4,979 | 3,445 | - | 3,403 | rel: <= 3,505 (3% over 3,403) | pass |
| zsets | ir_ZREVRANK_Z100000 | instr | 910,338 | 4,033 | - | 3,988 | rel: <= 4,187 (5% over 3,988) | pass |
| zsets | ir_ZREVRANK_Z128 | instr | 4,943 | 3,325 | - | 3,306 | rel: <= 3,405 (3% over 3,306) | pass |
| zsets | ir_ZSCORE_Z100000 | instr | 4,033 | 4,042 | - | 4,026 | rel: <= 4,227 (5% over 4,026) | pass |
| zsets | ir_ZSCORE_Z128 | instr | 4,018 | 4,033 | - | 4,021 | rel: <= 4,142 (3% over 4,021) | pass |

## 61-eviction-soak

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| allkeys-lfu | evicted | keys | - | 36,846,196 | - | 34,554,346 | bound: >= 1 | pass |
| allkeys-lfu | fruitless_logs | lines | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom_other | replies | - | 0 | - | 0 | bound: <= 0 | pass |
| allkeys-lfu | oom_per_million | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom_queues_behind | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | peak_over_held | bytes | - | 4,377 | - | 243,311 | info | info |
| allkeys-lfu | writes | writes | - | 57,739,471 | - | 54,797,888 | bound: >= 1,000,000 | pass |
| allkeys-lru | evicted | keys | - | 30,807,935 | - | 33,642,602 | bound: >= 1 | pass |
| allkeys-lru | fruitless_logs | lines | - | 0 | - | 0 | info | info |
| allkeys-lru | oom | replies | - | 0 | - | 0 | info | info |
| allkeys-lru | oom_other | replies | - | 0 | - | 0 | bound: <= 0 | pass |
| allkeys-lru | oom_per_million | replies | - | 0 | - | 0 | info | info |
| allkeys-lru | oom_queues_behind | replies | - | 0 | - | 0 | info | info |
| allkeys-lru | peak_over_held | bytes | - | 4,706 | - | 180,913 | info | info |
| allkeys-lru | writes | writes | - | 52,598,065 | - | 57,285,571 | bound: >= 1,000,000 | pass |

## 62-probabilistic-types

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| one-key | cf_add_per_s | cmds/s | - | 923,584 | 914,437 | 834,185 | rel: >= 776,295 (10% under 862,550, recorded 834,185 scaled by host speed 1.03x (host))<br>vs_redis: 0.99x Redis <= 1.15x | pass<br>pass |
| one-key | cf_exists_per_s | cmds/s | - | 1,232,388 | 1,165,005 | 1,208,834 | rel: >= 1,124,944 (10% under 1,249,938, recorded 1,208,834 scaled by host speed 1.03x (host))<br>vs_redis: 0.95x Redis <= 1.05x | pass<br>pass |
| one-key | cms_incrby_per_s | cmds/s | - | 1,096,203 | 1,041,429 | 1,032,857 | rel: >= 961,180 (10% under 1,067,978, recorded 1,032,857 scaled by host speed 1.03x (host))<br>vs_redis: 0.95x Redis <= 1.1x | pass<br>pass |
| one-key | cms_query_per_s | cmds/s | - | 1,053,262 | 1,147,968 | 1,086,164 | rel: >= 1,010,788 (10% under 1,123,097, recorded 1,086,164 scaled by host speed 1.03x (host))<br>vs_redis: 1.09x Redis <= 1.15x | pass<br>pass |
| one-key | tdigest_add_per_s | cmds/s | - | 1,038,019 | 1,084,312 | 1,030,879 | rel: >= 959,339 (10% under 1,065,932, recorded 1,030,879 scaled by host speed 1.03x (host))<br>vs_redis: 1.04x Redis <= 1.2x | pass<br>pass |
| one-key | tdigest_quantile_per_s | cmds/s | - | 1,039,720 | 997,430 | 1,034,635 | rel: >= 962,834 (10% under 1,069,816, recorded 1,034,635 scaled by host speed 1.03x (host))<br>vs_redis: 0.96x Redis <= 1.1x | pass<br>pass |
| one-key | topk_add_per_s | cmds/s | - | 866,465 | 1,045,924 | 854,046 | rel: >= 794,778 (10% under 883,086, recorded 854,046 scaled by host speed 1.03x (host))<br>vs_redis: 1.21x Redis <= 1.5x | pass<br>pass |
| one-key | topk_query_per_s | cmds/s | - | 1,097,267 | 1,189,969 | 1,124,135 | rel: >= 1,046,123 (10% under 1,162,359, recorded 1,124,135 scaled by host speed 1.03x (host))<br>vs_redis: 1.08x Redis <= 1.2x | pass<br>pass |

## Not run this time

`04-long-commands/tokio/dbsize`, `04-long-commands/tokio/del_cmd_ms`, `04-long-commands/tokio/del_probes_stalled`, `04-long-commands/tokio/del_reply`, `04-long-commands/tokio/del_worst_ping_max_ms`, `04-long-commands/tokio/del_worst_ping_ms`, `04-long-commands/tokio/keys_cmd_ms`, `04-long-commands/tokio/keys_probes_stalled`, `04-long-commands/tokio/keys_reply`, `04-long-commands/tokio/keys_worst_ping_max_ms`, `04-long-commands/tokio/keys_worst_ping_ms`, `04-long-commands/tokio/scan_cmd_ms`, `04-long-commands/tokio/scan_probes_stalled`, `04-long-commands/tokio/scan_reply`, `04-long-commands/tokio/scan_worst_ping_max_ms`, `04-long-commands/tokio/scan_worst_ping_ms`, `04-long-commands/uring/dbsize`, `04-long-commands/uring/del_cmd_ms`, `04-long-commands/uring/del_least_worst_ping_ms`, `04-long-commands/uring/del_probes_stalled`, `04-long-commands/uring/del_reply`, `04-long-commands/uring/del_worst_ping_max_ms`, `04-long-commands/uring/del_worst_ping_ms`, `04-long-commands/uring/keys_cmd_ms`, `04-long-commands/uring/keys_least_worst_ping_ms`, `04-long-commands/uring/keys_probes_stalled`, `04-long-commands/uring/keys_reply`, `04-long-commands/uring/keys_worst_ping_max_ms`, `04-long-commands/uring/keys_worst_ping_ms`, `04-long-commands/uring/scan_cmd_ms`, `04-long-commands/uring/scan_least_worst_ping_ms`, `04-long-commands/uring/scan_probes_stalled`, `04-long-commands/uring/scan_reply`, `04-long-commands/uring/scan_worst_ping_max_ms`, `04-long-commands/uring/scan_worst_ping_ms`, `04-long-commands/uring1/dbsize`, `04-long-commands/uring1/del_cmd_ms`, `04-long-commands/uring1/del_get_over_10ms`, `04-long-commands/uring1/del_get_p999_ms`, `04-long-commands/uring1/del_get_worst_ms`, `04-long-commands/uring1/del_multi_cmd_ms`, `04-long-commands/uring1/del_multi_get_over_10ms`, `04-long-commands/uring1/del_multi_get_p999_ms`, `04-long-commands/uring1/del_multi_get_worst_ms`, `04-long-commands/uring1/del_multi_probes_stalled`, `04-long-commands/uring1/del_multi_reply`, `04-long-commands/uring1/del_multi_set_over_10ms`, `04-long-commands/uring1/del_multi_set_p999_ms`, `04-long-commands/uring1/del_multi_set_worst_ms`, `04-long-commands/uring1/del_multi_worst_ping_max_ms`, `04-long-commands/uring1/del_multi_worst_ping_ms`, `04-long-commands/uring1/del_probes_stalled`, `04-long-commands/uring1/del_reply`, `04-long-commands/uring1/del_set_over_10ms`, `04-long-commands/uring1/del_set_p999_ms`, `04-long-commands/uring1/del_set_worst_ms`, `04-long-commands/uring1/del_worst_ping_max_ms`, `04-long-commands/uring1/del_worst_ping_ms`, `04-long-commands/uring1/hgetall_cmd_ms`, `04-long-commands/uring1/hgetall_get_over_10ms`, `04-long-commands/uring1/hgetall_get_p999_ms`, `04-long-commands/uring1/hgetall_get_worst_ms`, `04-long-commands/uring1/hgetall_probes_stalled`, `04-long-commands/uring1/hgetall_reply`, `04-long-commands/uring1/hgetall_set_over_10ms`, `04-long-commands/uring1/hgetall_set_p999_ms`, `04-long-commands/uring1/hgetall_set_worst_ms`, `04-long-commands/uring1/hgetall_worst_ping_max_ms`, `04-long-commands/uring1/hgetall_worst_ping_ms`, `04-long-commands/uring1/keys_cmd_ms`, `04-long-commands/uring1/keys_get_over_10ms`, `04-long-commands/uring1/keys_get_p999_ms`, `04-long-commands/uring1/keys_get_worst_ms`, `04-long-commands/uring1/keys_probes_stalled`, `04-long-commands/uring1/keys_reply`, `04-long-commands/uring1/keys_set_over_10ms`, `04-long-commands/uring1/keys_set_p999_ms`, `04-long-commands/uring1/keys_set_worst_ms`, `04-long-commands/uring1/keys_worst_ping_max_ms`, `04-long-commands/uring1/keys_worst_ping_ms`, `04-long-commands/uring1/scan_cmd_ms`, `04-long-commands/uring1/scan_get_over_10ms`, `04-long-commands/uring1/scan_get_p999_ms`, `04-long-commands/uring1/scan_get_worst_ms`, `04-long-commands/uring1/scan_probes_stalled`, `04-long-commands/uring1/scan_reply`, `04-long-commands/uring1/scan_set_over_10ms`, `04-long-commands/uring1/scan_set_p999_ms`, `04-long-commands/uring1/scan_set_worst_ms`, `04-long-commands/uring1/scan_worst_ping_max_ms`, `04-long-commands/uring1/scan_worst_ping_ms`, `18-mastodon-feed-fanout/default/bytes_per_member`, `18-mastodon-feed-fanout/default/feeds`, `18-mastodon-feed-fanout/default/ops_c200`, `18-mastodon-feed-fanout/default/ops_c500`, `18-mastodon-feed-fanout/default/ops_paced`, `18-mastodon-feed-fanout/default/p99_ms_c200`, `18-mastodon-feed-fanout/default/p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_c200`, `18-mastodon-feed-fanout/default/read_p50_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_paced`, `18-mastodon-feed-fanout/default/read_p99_ms_c200`, `18-mastodon-feed-fanout/default/read_p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p99_ms_paced`, `18-mastodon-feed-fanout/default/used_memory_mib`, `19-hash-memory/plain/bytes_per_field_10`, `19-hash-memory/plain/bytes_per_field_100`, `19-hash-memory/plain/bytes_per_field_1000`, `19-hash-memory/plain/bytes_per_field_100000`, `19-hash-memory/plain/bytes_per_field_3000000`, `19-hash-memory/plain/bytes_per_field_3211264`, `19-hash-memory/plain/bytes_per_field_3211265`, `19-hash-memory/plain/encoding_10`, `19-hash-memory/plain/encoding_100`, `19-hash-memory/plain/encoding_1000`, `19-hash-memory/plain/encoding_100000`, `19-hash-memory/plain/encoding_3000000`, `19-hash-memory/plain/encoding_3211264`, `19-hash-memory/plain/encoding_3211265`, `19-hash-memory/plain/load_100000_s`, `19-hash-memory/plain/load_1000_s`, `19-hash-memory/plain/load_100_s`, `19-hash-memory/plain/load_10_s`, `19-hash-memory/plain/load_3000000_s`, `19-hash-memory/plain/load_3211264_s`, `19-hash-memory/plain/load_3211265_s`, `19-hash-memory/small-table/encoding_small_table`, `19-hash-memory/small-table/load_small_table_s`, `19-hash-memory/small-table/memory_usage_small_table`, `19-hash-memory/small-table/rss_per_key_small_table`, `19-hash-memory/small-table/used_per_key_small_table`, `19-hash-memory/ttl/bytes_per_field_10`, `19-hash-memory/ttl/bytes_per_field_100`, `19-hash-memory/ttl/bytes_per_field_1000`, `19-hash-memory/ttl/bytes_per_field_100000`, `19-hash-memory/ttl/bytes_per_field_3000000`, `19-hash-memory/ttl/bytes_per_field_3211264`, `19-hash-memory/ttl/bytes_per_field_3211265`, `19-hash-memory/ttl/encoding_10`, `19-hash-memory/ttl/encoding_100`, `19-hash-memory/ttl/encoding_1000`, `19-hash-memory/ttl/encoding_100000`, `19-hash-memory/ttl/encoding_3000000`, `19-hash-memory/ttl/encoding_3211264`, `19-hash-memory/ttl/encoding_3211265`, `19-hash-memory/ttl/load_100000_s`, `19-hash-memory/ttl/load_1000_s`, `19-hash-memory/ttl/load_100_s`, `19-hash-memory/ttl/load_10_s`, `19-hash-memory/ttl/load_3000000_s`, `19-hash-memory/ttl/load_3211264_s`, `19-hash-memory/ttl/load_3211265_s`, `20-envoy-ratelimit/default/keys_without_ttl`, `20-envoy-ratelimit/default/ops_c200`, `20-envoy-ratelimit/default/ops_c500`, `20-envoy-ratelimit/default/p99_ms_c200`, `20-envoy-ratelimit/default/p99_ms_c500`, `31-zset-memory/float/bytes_per_member_10`, `31-zset-memory/float/bytes_per_member_100`, `31-zset-memory/float/bytes_per_member_1000`, `31-zset-memory/float/bytes_per_member_100000`, `31-zset-memory/float/bytes_per_member_128`, `31-zset-memory/float/bytes_per_member_129`, `31-zset-memory/float/bytes_per_member_3000000`, `31-zset-memory/float/encoding_10`, `31-zset-memory/float/encoding_100`, `31-zset-memory/float/encoding_1000`, `31-zset-memory/float/encoding_100000`, `31-zset-memory/float/encoding_128`, `31-zset-memory/float/encoding_129`, `31-zset-memory/float/encoding_3000000`, `31-zset-memory/float/load_100000_s`, `31-zset-memory/float/load_1000_s`, `31-zset-memory/float/load_100_s`, `31-zset-memory/float/load_10_s`, `31-zset-memory/float/load_128_s`, `31-zset-memory/float/load_129_s`, `31-zset-memory/float/load_3000000_s`, `31-zset-memory/int/bytes_per_member_10`, `31-zset-memory/int/bytes_per_member_100`, `31-zset-memory/int/bytes_per_member_1000`, `31-zset-memory/int/bytes_per_member_100000`, `31-zset-memory/int/bytes_per_member_128`, `31-zset-memory/int/bytes_per_member_129`, `31-zset-memory/int/bytes_per_member_3000000`, `31-zset-memory/int/encoding_10`, `31-zset-memory/int/encoding_100`, `31-zset-memory/int/encoding_1000`, `31-zset-memory/int/encoding_100000`, `31-zset-memory/int/encoding_128`, `31-zset-memory/int/encoding_129`, `31-zset-memory/int/encoding_3000000`, `31-zset-memory/int/load_100000_s`, `31-zset-memory/int/load_1000_s`, `31-zset-memory/int/load_100_s`, `31-zset-memory/int/load_10_s`, `31-zset-memory/int/load_128_s`, `31-zset-memory/int/load_129_s`, `31-zset-memory/int/load_3000000_s`, `34-kong-ratelimit/default/eval_plain_keys_without_ttl`, `34-kong-ratelimit/default/eval_plain_ops_c200`, `34-kong-ratelimit/default/eval_plain_ops_c500`, `34-kong-ratelimit/default/eval_plain_p99_ms_c200`, `34-kong-ratelimit/default/eval_plain_p99_ms_c500`, `34-kong-ratelimit/default/eval_tag_keys_without_ttl`, `34-kong-ratelimit/default/eval_tag_ops_c200`, `34-kong-ratelimit/default/eval_tag_ops_c500`, `34-kong-ratelimit/default/eval_tag_p99_ms_c200`, `34-kong-ratelimit/default/eval_tag_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_plain_ops_c200`, `34-kong-ratelimit/default/evalsha_plain_ops_c500`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_tag_ops_c200`, `34-kong-ratelimit/default/evalsha_tag_ops_c500`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c500`, `34-kong-ratelimit/serial/eval_plain_keys_without_ttl`, `34-kong-ratelimit/serial/eval_plain_ops_c200`, `34-kong-ratelimit/serial/eval_plain_ops_c500`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c200`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c500`, `34-kong-ratelimit/serial/eval_tag_keys_without_ttl`, `34-kong-ratelimit/serial/eval_tag_ops_c200`, `34-kong-ratelimit/serial/eval_tag_ops_c500`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c200`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_plain_ops_c200`, `34-kong-ratelimit/serial/evalsha_plain_ops_c500`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_tag_ops_c200`, `34-kong-ratelimit/serial/evalsha_tag_ops_c500`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c500`, `36-litellm-ratelimit/default/keys_without_ttl`, `36-litellm-ratelimit/default/parallel_key_team_ops_c200`, `36-litellm-ratelimit/default/parallel_key_team_ops_c500`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/request_mix_ops_c200`, `36-litellm-ratelimit/default/request_mix_ops_c500`, `36-litellm-ratelimit/default/request_mix_p99_ms_c200`, `36-litellm-ratelimit/default/request_mix_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_ops_c200`, `36-litellm-ratelimit/default/rpm_key_ops_c500`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_team_ops_c200`, `36-litellm-ratelimit/default/rpm_key_team_ops_c500`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/tpm_key_team_ops_c200`, `36-litellm-ratelimit/default/tpm_key_team_ops_c500`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c500`, `38-centrifuge-history/default/list_add_many_per_s`, `38-centrifuge-history/default/list_add_one_per_s`, `38-centrifuge-history/default/list_read_many_per_s`, `38-centrifuge-history/default/list_read_one_per_s`, `38-centrifuge-history/default/stream_add_many_per_s`, `38-centrifuge-history/default/stream_add_one_per_s`, `38-centrifuge-history/default/xrange_many_per_s`, `38-centrifuge-history/default/xrange_one_per_s`, `38-centrifuge-history/default/xrevrange_many_per_s`, `38-centrifuge-history/default/xrevrange_one_per_s`, `38-centrifuge-history/threads4/list_add_many_per_s`, `38-centrifuge-history/threads4/list_add_one_per_s`, `38-centrifuge-history/threads4/list_read_many_per_s`, `38-centrifuge-history/threads4/list_read_one_per_s`, `38-centrifuge-history/threads4/stream_add_many_per_s`, `38-centrifuge-history/threads4/stream_add_one_per_s`, `38-centrifuge-history/threads4/xrange_many_per_s`, `38-centrifuge-history/threads4/xrange_one_per_s`, `38-centrifuge-history/threads4/xrevrange_many_per_s`, `38-centrifuge-history/threads4/xrevrange_one_per_s`, `39-bgsave-strings/mixed/bgsave_ok`, `39-bgsave-strings/mixed/bgsave_s`, `39-bgsave-strings/mixed/fits_1_5gib`, `39-bgsave-strings/mixed/idle_mib`, `39-bgsave-strings/mixed/peak_mib`, `39-bgsave-strings/mixed/peak_x_idle`, `39-bgsave-strings/mixed/writes`, `39-bgsave-strings/small64/bgsave_ok`, `39-bgsave-strings/small64/bgsave_s`, `39-bgsave-strings/small64/fits_1_5gib`, `39-bgsave-strings/small64/idle_mib`, `39-bgsave-strings/small64/peak_mib`, `39-bgsave-strings/small64/peak_x_idle`, `39-bgsave-strings/small64/writes`, `40-wp-object-cache/d2048/bytes_per_key`, `40-wp-object-cache/d2048/get_p50_ms`, `40-wp-object-cache/d2048/get_p99_ms`, `40-wp-object-cache/d2048/get_rps`, `40-wp-object-cache/d2048/keys`, `40-wp-object-cache/d2048/rss_mib`, `40-wp-object-cache/d2048/set_p50_ms`, `40-wp-object-cache/d2048/set_p99_ms`, `40-wp-object-cache/d2048/set_rps`, `40-wp-object-cache/d2048/used_memory_mib`, `40-wp-object-cache/d512/bytes_per_key`, `40-wp-object-cache/d512/get_p50_ms`, `40-wp-object-cache/d512/get_p99_ms`, `40-wp-object-cache/d512/get_rps`, `40-wp-object-cache/d512/keys`, `40-wp-object-cache/d512/rss_mib`, `40-wp-object-cache/d512/set_p50_ms`, `40-wp-object-cache/d512/set_p99_ms`, `40-wp-object-cache/d512/set_rps`, `40-wp-object-cache/d512/used_memory_mib`, `41-ft-hnsw-vs-redis/d384/build_docs_per_s`, `41-ft-hnsw-vs-redis/d384/narrow_default_qps`, `41-ft-hnsw-vs-redis/d384/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_default_qps`, `41-ft-hnsw-vs-redis/d384/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef100_qps`, `41-ft-hnsw-vs-redis/d384/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef200_qps`, `41-ft-hnsw-vs-redis/d384/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef50_qps`, `41-ft-hnsw-vs-redis/d384/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d384/peak_rss_mib`, `41-ft-hnsw-vs-redis/d384/wide_default_qps`, `41-ft-hnsw-vs-redis/d384/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/build_docs_per_s`, `41-ft-hnsw-vs-redis/d64/knn_max_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/knn_p99_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/narrow_default_qps`, `41-ft-hnsw-vs-redis/d64/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_default_qps`, `41-ft-hnsw-vs-redis/d64/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef100_qps`, `41-ft-hnsw-vs-redis/d64/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef200_qps`, `41-ft-hnsw-vs-redis/d64/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef50_qps`, `41-ft-hnsw-vs-redis/d64/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/peak_rss_mib`, `41-ft-hnsw-vs-redis/d64/wide_default_qps`, `41-ft-hnsw-vs-redis/d64/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef50_recall_at_10`, `42-alone-scripts-mix/default/appwrite_ops_c200`, `42-alone-scripts-mix/default/appwrite_ops_c500`, `42-alone-scripts-mix/default/appwrite_p50_ms_c200`, `42-alone-scripts-mix/default/appwrite_p50_ms_c500`, `42-alone-scripts-mix/default/appwrite_p999_ms_c200`, `42-alone-scripts-mix/default/appwrite_p999_ms_c500`, `42-alone-scripts-mix/default/appwrite_p99_ms_c200`, `42-alone-scripts-mix/default/appwrite_p99_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_ops_c200`, `42-alone-scripts-mix/default/appwrite_tag_ops_c500`, `42-alone-scripts-mix/default/appwrite_tag_p50_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p50_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_p999_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p999_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_p99_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p99_ms_c500`, `42-alone-scripts-mix/default/cad_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/cad_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/cad_ops_c200`, `42-alone-scripts-mix/default/cad_ops_c500`, `42-alone-scripts-mix/default/cad_p50_ms_c200`, `42-alone-scripts-mix/default/cad_p50_ms_c500`, `42-alone-scripts-mix/default/cad_p999_ms_c200`, `42-alone-scripts-mix/default/cad_p999_ms_c500`, `42-alone-scripts-mix/default/cad_p99_ms_c200`, `42-alone-scripts-mix/default/cad_p99_ms_c500`, `42-alone-scripts-mix/default/cad_tag_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/cad_tag_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/cad_tag_ops_c200`, `42-alone-scripts-mix/default/cad_tag_ops_c500`, `42-alone-scripts-mix/default/cad_tag_p50_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p50_ms_c500`, `42-alone-scripts-mix/default/cad_tag_p999_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p999_ms_c500`, `42-alone-scripts-mix/default/cad_tag_p99_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/nextcloud_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_ops_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_ops_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p50_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p50_ms_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p999_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p999_ms_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p99_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_ops_c200`, `42-alone-scripts-mix/default/nextcloud_ops_c500`, `42-alone-scripts-mix/default/nextcloud_p50_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p50_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p999_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p999_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p99_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p99_over_noscript_c200`, `42-alone-scripts-mix/default/nextcloud_p99_over_noscript_c500`, `42-alone-scripts-mix/default/superset_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/superset_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/superset_ops_c200`, `42-alone-scripts-mix/default/superset_ops_c500`, `42-alone-scripts-mix/default/superset_p50_ms_c200`, `42-alone-scripts-mix/default/superset_p50_ms_c500`, `42-alone-scripts-mix/default/superset_p999_ms_c200`, `42-alone-scripts-mix/default/superset_p999_ms_c500`, `42-alone-scripts-mix/default/superset_p99_ms_c200`, `42-alone-scripts-mix/default/superset_p99_ms_c500`, `43-slab-churn/b100-c10/load_rss_mib`, `43-slab-churn/b100-c10/load_used_mib`, `43-slab-churn/b100-c10/peak_rss_mib`, `43-slab-churn/b100-c10/peak_vs_off`, `43-slab-churn/b100-c10/peak_x_load`, `43-slab-churn/b100-c10/peak_x_load_off`, `43-slab-churn/b100-c10/settled_rss_mib`, `43-slab-churn/b100-c10/settled_used_mib`, `43-slab-churn/b100-c10/settled_x_load`, `43-slab-churn/b100-c20/load_rss_mib`, `43-slab-churn/b100-c20/load_used_mib`, `43-slab-churn/b100-c20/peak_rss_mib`, `43-slab-churn/b100-c20/peak_vs_off`, `43-slab-churn/b100-c20/peak_x_load`, `43-slab-churn/b100-c20/peak_x_load_off`, `43-slab-churn/b100-c20/settled_rss_mib`, `43-slab-churn/b100-c20/settled_used_mib`, `43-slab-churn/b100-c20/settled_x_load`, `43-slab-churn/kb1-c10/load_rss_mib`, `43-slab-churn/kb1-c10/load_used_mib`, `43-slab-churn/kb1-c10/peak_rss_mib`, `43-slab-churn/kb1-c10/peak_vs_off`, `43-slab-churn/kb1-c10/peak_x_load`, `43-slab-churn/kb1-c10/peak_x_load_off`, `43-slab-churn/kb1-c10/settled_rss_mib`, `43-slab-churn/kb1-c10/settled_used_mib`, `43-slab-churn/kb1-c10/settled_x_load`, `43-slab-churn/kb1-c20/load_rss_mib`, `43-slab-churn/kb1-c20/load_used_mib`, `43-slab-churn/kb1-c20/peak_rss_mib`, `43-slab-churn/kb1-c20/peak_vs_off`, `43-slab-churn/kb1-c20/peak_x_load`, `43-slab-churn/kb1-c20/peak_x_load_off`, `43-slab-churn/kb1-c20/settled_rss_mib`, `43-slab-churn/kb1-c20/settled_used_mib`, `43-slab-churn/kb1-c20/settled_x_load`, `43-slab-churn/mixed-c10/load_rss_mib`, `43-slab-churn/mixed-c10/load_used_mib`, `43-slab-churn/mixed-c10/peak_rss_mib`, `43-slab-churn/mixed-c10/peak_x_load`, `43-slab-churn/mixed-c10/settled_rss_mib`, `43-slab-churn/mixed-c10/settled_used_mib`, `43-slab-churn/mixed-c10/settled_x_load`, `43-slab-churn/mixed-c20/load_rss_mib`, `43-slab-churn/mixed-c20/load_used_mib`, `43-slab-churn/mixed-c20/peak_rss_mib`, `43-slab-churn/mixed-c20/peak_x_load`, `43-slab-churn/mixed-c20/settled_rss_mib`, `43-slab-churn/mixed-c20/settled_used_mib`, `43-slab-churn/mixed-c20/settled_x_load`, `43-slab-churn/pass-latency/get_ops_per_s_pass`, `43-slab-churn/pass-latency/get_p999_ms`, `43-slab-churn/pass-latency/get_p99_excess_ms`, `43-slab-churn/pass-latency/get_p99_idle_ms`, `43-slab-churn/pass-latency/get_p99_ms`, `43-slab-churn/pass-latency/get_p99_pass_over_idle`, `43-slab-churn/pass-latency/pass_s`, `43-slab-churn/pass-latency/set_ops_per_s_pass`, `43-slab-churn/pass-latency/set_p999_ms`, `43-slab-churn/pass-latency/set_p99_excess_ms`, `43-slab-churn/pass-latency/set_p99_idle_ms`, `43-slab-churn/pass-latency/set_p99_ms`, `43-slab-churn/pass-latency/set_p99_pass_over_idle`, `43-slab-churn/snapshot/bgsave_rss_mib`, `43-slab-churn/snapshot/final_rss_mib`, `43-slab-churn/snapshot/final_used_mib`, `43-slab-churn/snapshot/final_x_used`, `43-slab-churn/snapshot/load_rss_mib`, `43-slab-churn/snapshot/peak_rss_mib`, `43-slab-churn/snapshot/rewrite_rss_mib`, `44-vector-sets-hnsw/glove100_100k/bytes_per_vector`, `44-vector-sets-hnsw/glove100_100k/graph_ready_s`, `44-vector-sets-hnsw/glove100_100k/recall_at_10`, `44-vector-sets-hnsw/glove100_100k/vadd_per_s`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c8`, `44-vector-sets-hnsw/laion768_100k/bytes_per_vector`, `44-vector-sets-hnsw/laion768_100k/graph_ready_s`, `44-vector-sets-hnsw/laion768_100k/recall_at_10`, `44-vector-sets-hnsw/laion768_100k/vadd_per_s`, `44-vector-sets-hnsw/laion768_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/laion768_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/laion768_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/laion768_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/laion768_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/laion768_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/laion768_100k/vsim_qps_c1`, `44-vector-sets-hnsw/laion768_100k/vsim_qps_c50`, `44-vector-sets-hnsw/laion768_100k/vsim_qps_c8`, `44-vector-sets-hnsw/laion768_100k_noquant/bytes_per_vector`, `44-vector-sets-hnsw/laion768_100k_noquant/graph_ready_s`, `44-vector-sets-hnsw/laion768_100k_noquant/recall_at_10`, `44-vector-sets-hnsw/laion768_100k_noquant/vadd_per_s`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_p50_ms_c1`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_p50_ms_c50`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_p50_ms_c8`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_p99_ms_c1`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_p99_ms_c50`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_p99_ms_c8`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_qps_c1`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_qps_c50`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k/recall_at_10`, `44-vector-sets-hnsw/sift128_100k/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k_default/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k_default/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k_default/recall_at_10`, `44-vector-sets-hnsw/sift128_100k_default/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k_noquant/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k_noquant/recall_at_10`, `44-vector-sets-hnsw/sift128_100k_noquant/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_10k/bytes_per_vector`, `44-vector-sets-hnsw/sift128_10k/graph_ready_s`, `44-vector-sets-hnsw/sift128_10k/recall_at_10`, `44-vector-sets-hnsw/sift128_10k/vadd_per_s`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_1m/bytes_per_vector`, `44-vector-sets-hnsw/sift128_1m/graph_ready_s`, `44-vector-sets-hnsw/sift128_1m/recall_at_10`, `44-vector-sets-hnsw/sift128_1m/vadd_per_s`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c8`, `46-values-near-slab-limits/near-2k/cpu_step_2016_2028`, `46-values-near-slab-limits/near-2k/cpu_us_1900`, `46-values-near-slab-limits/near-2k/cpu_us_2000`, `46-values-near-slab-limits/near-2k/cpu_us_2016`, `46-values-near-slab-limits/near-2k/cpu_us_2028`, `46-values-near-slab-limits/near-2k/cpu_us_2100`, `46-values-near-slab-limits/near-2k/cpu_us_2200`, `46-values-near-slab-limits/near-2k/rss_b_1900`, `46-values-near-slab-limits/near-2k/rss_b_2000`, `46-values-near-slab-limits/near-2k/rss_b_2016`, `46-values-near-slab-limits/near-2k/rss_b_2028`, `46-values-near-slab-limits/near-2k/rss_b_2100`, `46-values-near-slab-limits/near-2k/rss_b_2200`, `46-values-near-slab-limits/near-2k/set_kops_1900`, `46-values-near-slab-limits/near-2k/set_kops_2000`, `46-values-near-slab-limits/near-2k/set_kops_2016`, `46-values-near-slab-limits/near-2k/set_kops_2028`, `46-values-near-slab-limits/near-2k/set_kops_2100`, `46-values-near-slab-limits/near-2k/set_kops_2200`, `46-values-near-slab-limits/near-2k/step_2016_2028`, `46-values-near-slab-limits/near-2k/used_b_1900`, `46-values-near-slab-limits/near-2k/used_b_2000`, `46-values-near-slab-limits/near-2k/used_b_2016`, `46-values-near-slab-limits/near-2k/used_b_2028`, `46-values-near-slab-limits/near-2k/used_b_2100`, `46-values-near-slab-limits/near-2k/used_b_2200`, `46-values-near-slab-limits/near-2k/worst_overhead_pct`, `46-values-near-slab-limits/near-4k/cpu_step_4048_4056`, `46-values-near-slab-limits/near-4k/cpu_step_4064_4072`, `46-values-near-slab-limits/near-4k/cpu_step_4088_4100`, `46-values-near-slab-limits/near-4k/cpu_us_3500`, `46-values-near-slab-limits/near-4k/cpu_us_3600`, `46-values-near-slab-limits/near-4k/cpu_us_3700`, `46-values-near-slab-limits/near-4k/cpu_us_3800`, `46-values-near-slab-limits/near-4k/cpu_us_3900`, `46-values-near-slab-limits/near-4k/cpu_us_4000`, `46-values-near-slab-limits/near-4k/cpu_us_4048`, `46-values-near-slab-limits/near-4k/cpu_us_4056`, `46-values-near-slab-limits/near-4k/cpu_us_4064`, `46-values-near-slab-limits/near-4k/cpu_us_4072`, `46-values-near-slab-limits/near-4k/cpu_us_4088`, `46-values-near-slab-limits/near-4k/cpu_us_4100`, `46-values-near-slab-limits/near-4k/cpu_us_4200`, `46-values-near-slab-limits/near-4k/cpu_us_4300`, `46-values-near-slab-limits/near-4k/cpu_us_4400`, `46-values-near-slab-limits/near-4k/cpu_us_4500`, `46-values-near-slab-limits/near-4k/rss_b_3500`, `46-values-near-slab-limits/near-4k/rss_b_3600`, `46-values-near-slab-limits/near-4k/rss_b_3700`, `46-values-near-slab-limits/near-4k/rss_b_3800`, `46-values-near-slab-limits/near-4k/rss_b_3900`, `46-values-near-slab-limits/near-4k/rss_b_4000`, `46-values-near-slab-limits/near-4k/rss_b_4048`, `46-values-near-slab-limits/near-4k/rss_b_4056`, `46-values-near-slab-limits/near-4k/rss_b_4064`, `46-values-near-slab-limits/near-4k/rss_b_4072`, `46-values-near-slab-limits/near-4k/rss_b_4088`, `46-values-near-slab-limits/near-4k/rss_b_4100`, `46-values-near-slab-limits/near-4k/rss_b_4200`, `46-values-near-slab-limits/near-4k/rss_b_4300`, `46-values-near-slab-limits/near-4k/rss_b_4400`, `46-values-near-slab-limits/near-4k/rss_b_4500`, `46-values-near-slab-limits/near-4k/set_kops_3500`, `46-values-near-slab-limits/near-4k/set_kops_3600`, `46-values-near-slab-limits/near-4k/set_kops_3700`, `46-values-near-slab-limits/near-4k/set_kops_3800`, `46-values-near-slab-limits/near-4k/set_kops_3900`, `46-values-near-slab-limits/near-4k/set_kops_4000`, `46-values-near-slab-limits/near-4k/set_kops_4048`, `46-values-near-slab-limits/near-4k/set_kops_4056`, `46-values-near-slab-limits/near-4k/set_kops_4064`, `46-values-near-slab-limits/near-4k/set_kops_4072`, `46-values-near-slab-limits/near-4k/set_kops_4088`, `46-values-near-slab-limits/near-4k/set_kops_4100`, `46-values-near-slab-limits/near-4k/set_kops_4200`, `46-values-near-slab-limits/near-4k/set_kops_4300`, `46-values-near-slab-limits/near-4k/set_kops_4400`, `46-values-near-slab-limits/near-4k/set_kops_4500`, `46-values-near-slab-limits/near-4k/step_4048_4056`, `46-values-near-slab-limits/near-4k/step_4064_4072`, `46-values-near-slab-limits/near-4k/step_4088_4100`, `46-values-near-slab-limits/near-4k/used_b_3500`, `46-values-near-slab-limits/near-4k/used_b_3600`, `46-values-near-slab-limits/near-4k/used_b_3700`, `46-values-near-slab-limits/near-4k/used_b_3800`, `46-values-near-slab-limits/near-4k/used_b_3900`, `46-values-near-slab-limits/near-4k/used_b_4000`, `46-values-near-slab-limits/near-4k/used_b_4048`, `46-values-near-slab-limits/near-4k/used_b_4056`, `46-values-near-slab-limits/near-4k/used_b_4064`, `46-values-near-slab-limits/near-4k/used_b_4072`, `46-values-near-slab-limits/near-4k/used_b_4088`, `46-values-near-slab-limits/near-4k/used_b_4100`, `46-values-near-slab-limits/near-4k/used_b_4200`, `46-values-near-slab-limits/near-4k/used_b_4300`, `46-values-near-slab-limits/near-4k/used_b_4400`, `46-values-near-slab-limits/near-4k/used_b_4500`, `46-values-near-slab-limits/near-4k/worst_overhead_pct`, `46-values-near-slab-limits/near-max/cpu_step_26192_26208`, `46-values-near-slab-limits/near-max/cpu_us_24000`, `46-values-near-slab-limits/near-max/cpu_us_25000`, `46-values-near-slab-limits/near-max/cpu_us_26000`, `46-values-near-slab-limits/near-max/cpu_us_26192`, `46-values-near-slab-limits/near-max/cpu_us_26208`, `46-values-near-slab-limits/near-max/cpu_us_27000`, `46-values-near-slab-limits/near-max/cpu_us_28000`, `46-values-near-slab-limits/near-max/rss_b_24000`, `46-values-near-slab-limits/near-max/rss_b_25000`, `46-values-near-slab-limits/near-max/rss_b_26000`, `46-values-near-slab-limits/near-max/rss_b_26192`, `46-values-near-slab-limits/near-max/rss_b_26208`, `46-values-near-slab-limits/near-max/rss_b_27000`, `46-values-near-slab-limits/near-max/rss_b_28000`, `46-values-near-slab-limits/near-max/set_kops_24000`, `46-values-near-slab-limits/near-max/set_kops_25000`, `46-values-near-slab-limits/near-max/set_kops_26000`, `46-values-near-slab-limits/near-max/set_kops_26192`, `46-values-near-slab-limits/near-max/set_kops_26208`, `46-values-near-slab-limits/near-max/set_kops_27000`, `46-values-near-slab-limits/near-max/set_kops_28000`, `46-values-near-slab-limits/near-max/step_26192_26208`, `46-values-near-slab-limits/near-max/used_b_24000`, `46-values-near-slab-limits/near-max/used_b_25000`, `46-values-near-slab-limits/near-max/used_b_26000`, `46-values-near-slab-limits/near-max/used_b_26192`, `46-values-near-slab-limits/near-max/used_b_26208`, `46-values-near-slab-limits/near-max/used_b_27000`, `46-values-near-slab-limits/near-max/used_b_28000`, `46-values-near-slab-limits/near-max/worst_overhead_pct`, `49-request-response/tokio4/c16_client_cpus`, `49-request-response/tokio4/c16_ops_per_s`, `49-request-response/tokio4/c16_p50_us`, `49-request-response/tokio4/c16_p99_us`, `49-request-response/tokio4/c16_server_cpus`, `49-request-response/tokio4/c1_client_cpus`, `49-request-response/tokio4/c1_ops_per_s`, `49-request-response/tokio4/c1_p50_us`, `49-request-response/tokio4/c1_p99_us`, `49-request-response/tokio4/c1_server_cpus`, `49-request-response/tokio4/c48_client_cpus`, `49-request-response/tokio4/c48_ops_per_s`, `49-request-response/tokio4/c48_p50_us`, `49-request-response/tokio4/c48_p99_us`, `49-request-response/tokio4/c48_server_cpus`, `49-request-response/tokio4/c4_client_cpus`, `49-request-response/tokio4/c4_ops_per_s`, `49-request-response/tokio4/c4_p50_us`, `49-request-response/tokio4/c4_p99_us`, `49-request-response/tokio4/c4_server_cpus`, `49-request-response/tokio4/c500_client_cpus`, `49-request-response/tokio4/c500_ops_per_s`, `49-request-response/tokio4/c500_p50_us`, `49-request-response/tokio4/c500_p99_us`, `49-request-response/tokio4/c500_server_cpus`, `49-request-response/tokio8/c16_client_cpus`, `49-request-response/tokio8/c16_ops_per_s`, `49-request-response/tokio8/c16_p50_us`, `49-request-response/tokio8/c16_p99_us`, `49-request-response/tokio8/c16_server_cpus`, `49-request-response/tokio8/c1_client_cpus`, `49-request-response/tokio8/c1_ops_per_s`, `49-request-response/tokio8/c1_p50_us`, `49-request-response/tokio8/c1_p99_us`, `49-request-response/tokio8/c1_server_cpus`, `49-request-response/tokio8/c48_client_cpus`, `49-request-response/tokio8/c48_ops_per_s`, `49-request-response/tokio8/c48_p50_us`, `49-request-response/tokio8/c48_p99_us`, `49-request-response/tokio8/c48_server_cpus`, `49-request-response/tokio8/c4_client_cpus`, `49-request-response/tokio8/c4_ops_per_s`, `49-request-response/tokio8/c4_p50_us`, `49-request-response/tokio8/c4_p99_us`, `49-request-response/tokio8/c4_server_cpus`, `49-request-response/tokio8/c500_client_cpus`, `49-request-response/tokio8/c500_ops_per_s`, `49-request-response/tokio8/c500_p50_us`, `49-request-response/tokio8/c500_p99_us`, `49-request-response/tokio8/c500_server_cpus`, `49-request-response/uring4/c16_client_cpus`, `49-request-response/uring4/c16_ops_per_s`, `49-request-response/uring4/c16_p50_us`, `49-request-response/uring4/c16_p99_us`, `49-request-response/uring4/c16_server_cpus`, `49-request-response/uring4/c1_client_cpus`, `49-request-response/uring4/c1_ops_per_s`, `49-request-response/uring4/c1_p50_us`, `49-request-response/uring4/c1_p99_us`, `49-request-response/uring4/c1_server_cpus`, `49-request-response/uring4/c48_client_cpus`, `49-request-response/uring4/c48_ops_per_s`, `49-request-response/uring4/c48_p50_us`, `49-request-response/uring4/c48_p99_us`, `49-request-response/uring4/c48_server_cpus`, `49-request-response/uring4/c4_client_cpus`, `49-request-response/uring4/c4_ops_per_s`, `49-request-response/uring4/c4_p50_us`, `49-request-response/uring4/c4_p99_us`, `49-request-response/uring4/c4_server_cpus`, `49-request-response/uring4/c500_client_cpus`, `49-request-response/uring4/c500_ops_per_s`, `49-request-response/uring4/c500_p50_us`, `49-request-response/uring4/c500_p99_us`, `49-request-response/uring4/c500_server_cpus`, `50-keys-wildcard/uring4/get_max_scan_ms`, `50-keys-wildcard/uring4/get_ops_noscan`, `50-keys-wildcard/uring4/get_ops_scan`, `50-keys-wildcard/uring4/get_p999_noscan_ms`, `50-keys-wildcard/uring4/get_p999_scan_ms`, `50-keys-wildcard/uring4/get_p99_scan_ms`, `50-keys-wildcard/uring4/keys_ms`, `50-keys-wildcard/uring4/keys_scan_ms`, `51-filtered-flat-knn/flat1536/big_c64_lookups_per_s`, `51-filtered-flat-knn/flat1536/big_c64_p99_ms`, `51-filtered-flat-knn/flat1536/big_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/big_c8_p99_ms`, `51-filtered-flat-knn/flat1536/load_docs_per_s`, `51-filtered-flat-knn/flat1536/none_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/none_c8_p99_ms`, `51-filtered-flat-knn/flat1536/small_c64_lookups_per_s`, `51-filtered-flat-knn/flat1536/small_c64_p99_ms`, `51-filtered-flat-knn/flat1536/small_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/small_c8_p99_ms`, `51-filtered-flat-knn/flat1536/used_memory_per_doc`, `51-filtered-flat-knn/flat1536/wrong_top5`, `54-yii2-mutex/uring4/eval_p50_us`, `54-yii2-mutex/uring4/eval_p99_us`, `54-yii2-mutex/uring4/ops_per_s`, `54-yii2-mutex/uring4/server_cpus`, `54-yii2-mutex/uring4/set_p50_us`, `54-yii2-mutex/uring4/set_p99_us`, `56-burst-between-commands/tokio/burst_cpu_us`, `56-burst-between-commands/tokio/burst_reads`, `56-burst-between-commands/tokio/slow_cpu_us`, `56-burst-between-commands/uring/burst_cpu_us`, `56-burst-between-commands/uring/burst_reads`, `56-burst-between-commands/uring/slow_cpu_us`, `63-scripts-one-key/uring2/hot_eval_ops`, `63-scripts-one-key/uring2/hot_eval_p50_us`, `63-scripts-one-key/uring2/hot_eval_p99_us`, `63-scripts-one-key/uring2/hot_evalsha_ops`, `63-scripts-one-key/uring2/hot_evalsha_p50_us`, `63-scripts-one-key/uring2/hot_evalsha_p99_us`, `63-scripts-one-key/uring2/keys_ops`, `63-scripts-one-key/uring2/keys_p50_us`, `63-scripts-one-key/uring2/keys_p99_us`, `63-scripts-one-key/uring2/tags_ops`, `63-scripts-one-key/uring2/tags_p50_us`, `63-scripts-one-key/uring2/tags_p99_us`, `63-scripts-one-key/uring4/hot_eval_ops`, `63-scripts-one-key/uring4/hot_eval_p50_us`, `63-scripts-one-key/uring4/hot_eval_p99_us`, `63-scripts-one-key/uring4/hot_evalsha_ops`, `63-scripts-one-key/uring4/hot_evalsha_p50_us`, `63-scripts-one-key/uring4/hot_evalsha_p99_us`, `63-scripts-one-key/uring4/keys_ops`, `63-scripts-one-key/uring4/keys_p50_us`, `63-scripts-one-key/uring4/keys_p99_us`, `63-scripts-one-key/uring4/tags_ops`, `63-scripts-one-key/uring4/tags_p50_us`, `63-scripts-one-key/uring4/tags_p99_us`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_hits`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_server_us`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_hits`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_server_us`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_hits`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_server_us`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_hits`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_server_us`, `64-ft-and-small-large/gorse-1m/index_bytes_per_doc`, `64-ft-and-small-large/gorse-1m/load_docs_per_s`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_hits`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_server_us`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_hits`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_server_us`, `64-ft-and-small-large/gorse-1m/rec_sort_hits`, `64-ft-and-small-large/gorse-1m/rec_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_sort_server_us`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_hits`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_server_us`, `64-ft-and-small-large/gorse-1m/subset_sort_hits`, `64-ft-and-small-large/gorse-1m/subset_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/subset_sort_server_us`, `64-ft-and-small-large/gorse-1m/u2u_match_hits`, `64-ft-and-small-large/gorse-1m/u2u_match_p50_ms`, `64-ft-and-small-large/gorse-1m/u2u_match_server_us`

