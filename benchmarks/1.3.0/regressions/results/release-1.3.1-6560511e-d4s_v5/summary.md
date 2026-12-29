# Regression suite: release-1.3.1-6560511e

Verdict: **ok**

- WARN: candidate was built by rustc 1.100.1 and v1_2_2 by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2
- WARN: candidate_full was built by rustc 1.100.1 and v1_2_2_full by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2

- Machine: Standard_D4s_v5, 4 vCPU, Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz, kernel 7.0.0-1027-azure, glibc 2.39
- CPU: recorded on INTEL(R) XEON(R) PLATINUM 8573C / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz / Intel(R) Xeon(R) Platinum 8473C; now Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz
- calibration (indicative only): 111.1 ms for a fixed sha256 loop, 4 cores
- Client: Python 3.12.3, redis-py 5.2.1
- v1_2_2: `kividb 1.2.2`, sha256 `38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e`, rustc 1.100.0
- candidate: `kividb 1.3.1-rc5 (default build: no Lua, no TLS)`, sha256 `4e1b6cd9cc50a85eda9f90fdf8b44a9a1f1a0df535bf2854247c6bb2d0773396`, rustc 1.100.1
- redis: `Redis server v=8.10.2 sha=00000000:1 malloc=jemalloc-5.3.0 bits=64 build=5d007327d1b41856`, sha256 `3c00e91da4d903a8529a9235d165a0ffbe8ccb4ef668568b98a4fb8c795fd907`
- v1_2_2_full: `kividb 1.2.2`, sha256 `ac5e05fe1274fd1167780e512bc03aa103340f42525a2cef4a2a762e47317ad5`, rustc 1.100.0
- candidate_full: `kividb 1.3.1-rc5 (full build: Lua, TLS)`, sha256 `2e00b2306cb72b57bb1bfbee0834c15aae062420d0625f2dda09eb4361e2c4c1`, rustc 1.100.1
- not run, need more CPUs than this machine's 4 (run them with --min-cpus-only on one that big): 04-long-commands (8), 18-mastodon-feed-fanout (8), 19-hash-memory (8), 20-envoy-ratelimit (8), 31-zset-memory (8), 34-kong-ratelimit (8), 36-litellm-ratelimit (8), 38-centrifuge-history (8), 39-bgsave-strings (8), 40-wp-object-cache (8), 41-ft-hnsw-vs-redis (8), 42-alone-scripts-mix (8), 43-slab-churn (8), 44-vector-sets-hnsw (8), 46-values-near-slab-limits (8), 49-request-response (8), 50-keys-wildcard (8), 51-filtered-flat-knn (8), 54-yii2-mutex (8), 56-burst-between-commands (8), 63-scripts-one-key (8), 64-ft-and-small-large (8)
- candidate commit: `6560511e1ac8a24cc37b1b46ac8b3aa4d076a381`
- date: 2026-12-25; FULL=1, SCALE=1
- run time: 01-scan-match 121s, 02-growth-ping 708s, 03-give-back 198s, 05-stream-memory 110s, 06-stream-consumers 31s, 07-save-ping 10s, 08-ft-info 59s, 09-vector-sets 189s, 10-redisvl 11s, 11-migrate-conns 3s, 12-search-fanout 4s, 13-cluster-reshard 496s, 14-sinter-big-small 357s, 15-brpop-many-keys 329s, 16-random-sample 71s, 17-set-memory 263s, 21-list-memory 245s, 22-scan-large-count 39s, 23-pubsub-pattern-fanout 138s, 24-snapshot-size 429s, 25-centrifuge-scripts-publish 362s, 26-vector-sets-ann 590s, 27-ratelimit-restarted 760s, 28-ft-hnsw 565s, 29-unpipelined-commands 964s, 30-script-call-cost 550s, 32-default-threads 679s, 33-ft-aggregate-groupby 146s, 35-tokio-pipelined-reads 117s, 37-zrandmember-by-count 136s, 45-json-embedding-memory 100s, 47-bgsave-collections 268s, 48-zset-rank-range 71s, 52-small-lists-memory 298s, 53-large-string-writes 21s, 55-idle-connection-memory 91s, 57-xinfo-stream-nodes 47s, 58-rss-per-key 149s, 59-zremrangebylex 26s, 60-instruction-counts 1122s, 61-eviction-soak 1359s, 62-probabilistic-types 384s

Host speed (this host vs the recorded one; 1.00 = same, below 1 = slower), from v1.2.2 measured in both sessions: global 0.99x over 365 metrics
- 01-scan-match/default: 1.01x (8 metrics)
- 02-growth-ping/ex17m: 1.01x (1 metrics, too few: the recording host's factor is used)
- 02-growth-ping/tokio: 0.97x (1 metrics, too few: the recording host's factor is used)
- 02-growth-ping/uring1: 1.00x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/churn: 1.00x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/hashdel: 1.01x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/hdel: 1.06x (1 metrics, too few: the recording host's factor is used)
- 05-stream-memory/one1m: 1.02x (1 metrics, too few: the recording host's factor is used)
- 05-stream-memory/shapes: 0.98x (6 metrics)
- 06-stream-consumers/pel: 0.65x (8 metrics)
- 07-save-ping/tokio1: 0.97x (1 metrics, too few: the recording host's factor is used)
- 08-ft-info/ftinfo: 0.93x (6 metrics)
- 09-vector-sets/bin_768_50k: 1.13x (2 metrics, too few: the recording host's factor is used)
- 09-vector-sets/f32_768_10k: 0.97x (3 metrics)
- 09-vector-sets/q8_768_10k: 0.91x (3 metrics)
- 09-vector-sets/q8_768_50k: 1.00x (2 metrics, too few: the recording host's factor is used)
- 11-migrate-conns/migrate: 0.90x (1 metrics, too few: the recording host's factor is used)
- 12-search-fanout/cluster3: 0.86x (1 metrics, too few: the recording host's factor is used)
- 13-cluster-reshard/reshard1000: 0.99x (2 metrics, too few: the recording host's factor is used)
- 14-sinter-big-small/default: 1.04x (14 metrics)
- 14-sinter-big-small/n20m: 1.05x (7 metrics)
- 14-sinter-big-small/sunion: 1.02x (1 metrics, too few: the recording host's factor is used)
- 16-random-sample/n100: 0.87x (12 metrics)
- 16-random-sample/n10k: 1.32x (12 metrics)
- 16-random-sample/n1m: 0.98x (12 metrics)
- 17-set-memory/ints: 1.20x (8 metrics)
- 17-set-memory/strings: 1.61x (8 metrics)
- 21-list-memory/packed: 1.01x (4 metrics)
- 21-list-memory/plain: 0.99x (4 metrics)
- 21-list-memory/short: 1.02x (4 metrics)
- 22-scan-large-count/t4: 1.14x (3 metrics)
- 23-pubsub-pattern-fanout/channel: 0.95x (2 metrics, too few: the recording host's factor is used)
- 23-pubsub-pattern-fanout/pattern: 0.98x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/coll-default: 1.02x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/coll-yes: 0.94x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/issue-default: 0.80x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/issue-yes: 1.00x (2 metrics, too few: the recording host's factor is used)
- 25-centrifuge-scripts-publish/publish: 0.94x (2 metrics, too few: the recording host's factor is used)
- 25-centrifuge-scripts-publish/scripts: 0.92x (2 metrics, too few: the recording host's factor is used)
- 26-vector-sets-ann/cohere768_100k: 0.95x (4 metrics)
- 26-vector-sets-ann/glove100_100k: 1.01x (4 metrics)
- 27-ratelimit-restarted/t2: 1.04x (5 metrics)
- 28-ft-hnsw/beside: 0.91x (2 metrics, too few: the recording host's factor is used)
- 28-ft-hnsw/pipeline: 0.96x (4 metrics)
- 28-ft-hnsw/pipeline-n3: 0.96x (4 metrics)
- 30-script-call-cost/scripts: 0.92x (12 metrics)
- 32-default-threads/shared: 1.00x (8 metrics)
- 33-ft-aggregate-groupby/docs2m: 1.00x (4 metrics)
- 35-tokio-pipelined-reads/tokio: 1.00x (3 metrics)
- 37-zrandmember-by-count/n100k: 0.97x (22 metrics)
- 37-zrandmember-by-count/n1k: 0.92x (22 metrics)
- 37-zrandmember-by-count/n1m: 0.85x (22 metrics)
- 45-json-embedding-memory/flat: 1.01x (1 metrics, too few: the recording host's factor is used)
- 45-json-embedding-memory/hnsw: 0.95x (1 metrics, too few: the recording host's factor is used)
- 45-json-embedding-memory/plain: 1.72x (1 metrics, too few: the recording host's factor is used)
- 48-zset-rank-range/n100k: 1.00x (15 metrics)
- 48-zset-rank-range/n1k: 1.05x (15 metrics)
- 48-zset-rank-range/n1m: 0.94x (15 metrics)
- 52-small-lists-memory/load: 2.01x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/load-batch: 1.37x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/size32: 1.54x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/size64: 1.23x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/timeline: 1.15x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/tiny: 2.06x (1 metrics, too few: the recording host's factor is used)
- 53-large-string-writes/s64m: 1.01x (14 metrics)
- 55-idle-connection-memory/tokio-idle: 0.80x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/tokio-ping: 1.24x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/uring-idle: 0.99x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/uring-ping: 1.13x (1 metrics, too few: the recording host's factor is used)
- 57-xinfo-stream-nodes/s1m: 1.00x (10 metrics)
- 59-zremrangebylex/n100k: 1.01x (4 metrics)
- 59-zremrangebylex/n10k: 1.10x (4 metrics)
- 59-zremrangebylex/n1m: 0.98x (4 metrics)
- recorded on Standard_D4s_v5 / ?: 0.97x (40 metrics)
- recorded on Standard_D4s_v5 / INTEL(R) XEON(R) PLATINUM 8573C: 0.92x (98 metrics)
- recorded on Standard_D4s_v5 / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz: 1.00x (227 metrics)

Metrics whose own v1.2.2 factor differs from their group's by more than 1.3x (rule applied in brackets):

- 06-stream-consumers/pel/xadd_other_stream_rps: own 0.86x, group 0.65x (own-capped)
- 16-random-sample/n100/zrandmember_10_ws_us: own 1.27x, group 0.87x (own-capped)
- 16-random-sample/n10k/hrandfield_10_wv_us: own 0.99x, group 1.32x (own-slower)
- 16-random-sample/n10k/hrandfield_m10_us: own 0.98x, group 1.32x (own-slower)
- 16-random-sample/n10k/hrandfield_m1_us: own 1.00x, group 1.32x (own-slower)
- 16-random-sample/n1m/hrandfield_10_us: own 0.60x, group 0.98x (own-slower)
- 16-random-sample/n1m/hrandfield_10_wv_us: own 0.67x, group 0.98x (own-slower)
- 16-random-sample/n1m/hrandfield_1_us: own 0.70x, group 0.98x (own-slower)
- 37-zrandmember-by-count/n1k/c1_srv_us: own 0.68x, group 0.92x (own-slower)
- 37-zrandmember-by-count/n1k/m10_srv_us: own 0.62x, group 0.92x (own-slower)

## Judged again beside v1.3.0

v1.3.0 (its release tarball, rustc 1.100.1) and the candidate in turn on this machine, 5 rounds, 1140 s. A failed row is cleared if the candidate's median is within the row's own limit of v1.3.0's. Any row fails that is past its limit, or 2% or more worse by the median with the two ranges apart.

| row | first judgement | v1.3.0 (range) | candidate (range) | the candidate is | second judgement | result |
|---|---|---:|---:|---:|---|---|
| 27-ratelimit-restarted/t2/set_p100_per_s | pass | 1,552,986 (1,505,321 to 1,602,088) | 1,701,905 (1,698,430 to 1,720,865) | 9.6% better | within its limit of 10% | pass |
| 27-ratelimit-restarted/t2/set_p16_per_s | pass | 1,150,172 (1,124,770 to 1,158,615) | 1,232,878 (1,203,560 to 1,246,182) | 7.2% better | within its limit of 10% | pass |
| 35-tokio-pipelined-reads/tokio/set_1k_p16_per_s | pass | 569,980 (564,255 to 571,152) | 590,454 (585,589 to 592,308) | 3.6% better | within its limit of 10% | pass |
| 35-tokio-pipelined-reads/tokio/set_4k_p32_per_s | pass | 247,616 (246,028 to 250,108) | 250,170 (248,649 to 253,124) | 1.0% better | within its limit of 10% | pass |

## 01-scan-match

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | dbsize | keys | 2,002,003 | 2,002,003 | 2,002,003 | 2,002,003 | bound: == 2,002,003 | pass |
| default | hscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | hscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | hscan_match_c1000_ms | ms | 436.8 | 14.51 | 32.28 | 428.0 | rel: <= 572.7 (35% over 424.2, recorded 428.0 scaled by host speed 1.01x (group)) | pass |
| default | keys_schedule_ms | ms | 116.4 | 47.41 | 134.5 | 60.44 | rel: <= 65.90 (10% over 59.91, recorded 60.44 scaled by host speed 1.01x (group)) | pass |
| default | keys_schedule_returned | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_all_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_all_c1000_distinct | keys | 2,002,003 | 2,002,003 | 2,002,003 | 2,002,003 | bound: == 2,002,003 | pass |
| default | scan_all_c1000_ms | ms | 3,569 | 1,820 | 2,092 | 2,180 | rel: <= 2,377 (10% over 2,161, recorded 2,180 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 1.96x >= 1.00x (60% of recorded 1.66x)<br>vs_redis: 0.87x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_infix_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_infix_c1000_distinct | keys | 1,112,222 | 1,112,222 | 1,112,222 | 1,112,222 | bound: == 1,112,222 | pass |
| default | scan_infix_c1000_ms | ms | 2,867 | 1,102 | 1,622 | 1,494 | rel: <= 1,630 (10% over 1,481, recorded 1,494 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 2.60x >= 1.08x (60% of recorded 1.80x)<br>vs_redis: 0.68x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_match_c10000_calls | calls | 193.0 | 193.0 | 201.0 | 193.0 | info | info |
| default | scan_match_c10000_distinct | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_match_c10000_ms | ms | 886.8 | 100.9 | 388.2 | 238.9 | rel: <= 260.5 (10% over 236.8, recorded 238.9 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 8.79x >= 2.07x (60% of recorded 3.45x)<br>vs_redis: 0.26x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_match_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_match_c1000_distinct | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_match_c1000_ms | ms | 1,461 | 205.7 | 539.5 | 406.2 | rel: <= 442.9 (10% over 402.7, recorded 406.2 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 7.10x >= 2.47x (60% of recorded 4.12x)<br>vs_redis: 0.38x Redis <= 1.3x | pass<br>pass<br>pass |
| default | sscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | sscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | sscan_match_c1000_ms | ms | 1,194 | 14.27 | 28.67 | 1,093 | rel: <= 1,463 (35% over 1,084, recorded 1,093 scaled by host speed 1.01x (group)) | pass |
| default | zscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | zscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | zscan_match_c1000_ms | ms | 768.7 | 14.65 | 33.21 | 829.5 | rel: <= 1,110 (35% over 822.3, recorded 829.5 scaled by host speed 1.01x (group)) | pass |

## 02-growth-ping

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ex17m | dbsize | keys | 17,500,000 | 17,500,000 | 17,500,000 | 17,500,000 | bound: == 17,500,000 | pass |
| ex17m | load_s | s | 144.3 | 143.3 | 146.2 | 143.2 | rel: <= 162.3 (10% over 147.5, recorded 143.2 scaled by host speed 0.97x (host)) | pass |
| ex17m | ping_max_ms | ms | 158.6 | 9.41 | 8.23 | 17.02 | rel: <= 25.53 (50% over 17.02, Redis 8.23 + 10) | pass |
| ex17m | ping_p99_ms | ms | 3.3 | 2.68 | 1.83 | 3.64 | rel: <= 11.83 (50% over 3.64, Redis 1.83 + 10) | pass |
| ex17m | pings | pings | 125,102 | 129,869 | 134,594 | 120,736 | info | info |
| ex17m | pings_over_10ms | pings | 67.00 | 0 | 0 | 14.00 | info | info |
| ex17m | rss_loaded_mib | MiB | 1,506 | 1,506 | 2,080 | 1,507 | rel: <= 1,583 (5% over 1,507) | pass |
| ex17m | used_memory_mib | MiB | 1,613 | 1,613 | 2,027 | 1,613 | rel: <= 1,694 (5% over 1,613) | pass |
| tokio | dbsize | keys | 8,000,000 | 8,000,000 | 8,000,000 | 8,000,000 | bound: == 8,000,000 | pass |
| tokio | load_s | s | 52.66 | 52.49 | 52.69 | 50.84 | rel: <= 57.61 (10% over 52.37, recorded 50.84 scaled by host speed 0.97x (host)) | pass |
| tokio | ping_max_ms | ms | 142.1 | 6.4 | 6.83 | 9.66 | rel: <= 16.83 (50% over 9.66, Redis 6.83 + 10)<br>ratio: gain over v1.2.2 22.20x >= 6.96x (60% of recorded 11.61x) | pass<br>pass |
| tokio | ping_p99_ms | ms | 2.1 | 2.01 | 1.33 | 3.03 | rel: <= 11.33 (50% over 3.03, Redis 1.33 + 10) | pass |
| tokio | pings | pings | 47,403 | 48,329 | 49,714 | 44,740 | info | info |
| tokio | pings_over_10ms | pings | 28.00 | 0 | 0 | 0 | info | info |
| tokio | rss_loaded_mib | MiB | 524.1 | 526.1 | 548.0 | 525.0 | rel: <= 551.3 (5% over 525.0) | pass |
| tokio | used_memory_mib | MiB | 511.4 | 511.5 | 534.8 | 511.4 | rel: <= 537.0 (5% over 511.4) | pass |
| uring1 | dbsize | keys | 8,000,000 | 8,000,000 | - | 8,000,000 | bound: == 8,000,000 | pass |
| uring1 | load_s | s | 53.36 | 52.67 | - | 55.60 | rel: <= 63.01 (10% over 57.28, recorded 55.60 scaled by host speed 0.97x (host)) | pass |
| uring1 | ping_max_ms | ms | 110.4 | 2.87 | - | 20.83 | rel: <= 31.25 (50% over 20.83)<br>ratio: gain over v1.2.2 38.54x >= 2.09x (60% of recorded 3.49x) | pass<br>pass |
| uring1 | ping_p99_ms | ms | 0.62 | 1.08 | - | 1.54 | rel: <= 2.32 (50% over 1.54) | pass |
| uring1 | pings | pings | 49,678 | 49,969 | - | 51,940 | info | info |
| uring1 | pings_over_10ms | pings | 28.00 | 0 | - | 2 | info | info |
| uring1 | rss_loaded_mib | MiB | 524.3 | 526.2 | - | 524.5 | rel: <= 550.7 (5% over 524.5) | pass |
| uring1 | used_memory_mib | MiB | 511.5 | 511.6 | - | 511.6 | rel: <= 537.2 (5% over 511.6) | pass |

## 03-give-back

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| churn | delete_ms | ms | 1,537 | 1,489 | 1,512 | 1,538 | info | info |
| churn | rss_after_15s_mib | MiB | 485.3 | 379.8 | 612.6 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_after_1_5s_mib | MiB | 485.3 | 379.8 | 734.3 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_after_5s_mib | MiB | 485.3 | 379.8 | 666.0 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_loaded_mib | MiB | 788.9 | 685.3 | 742.5 | 789.3 | rel: <= 828.8 (5% over 789.3) | pass |
| churn | rss_start_mib | MiB | 12.36 | 15.06 | 8.72 | 12.73 | info | info |
| churn | used_after_mib | MiB | 372.0 | 333.2 | 361.8 | 372.1 | info | info |
| churn | used_loaded_mib | MiB | 742.5 | 665.2 | 719.1 | 742.6 | rel: <= 779.7 (5% over 742.6) | pass |
| hashdel | delete_ms | ms | 129.8 | 90.90 | 303.3 | 134.4 | info | info |
| hashdel | rss_after_15s_mib | MiB | 196.1 | 15.80 | 24.00 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hashdel | rss_after_1_5s_mib | MiB | 196.1 | 15.80 | 72.40 | 13.60 | rel: <= 18.60 (25% over 13.60, +5)<br>ratio: gain over v1.2.2 12.41x >= 8.66x (60% of recorded 14.44x) | pass<br>pass |
| hashdel | rss_after_5s_mib | MiB | 196.1 | 15.80 | 72.40 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hashdel | rss_loaded_mib | MiB | 369.2 | 100.2 | 120.4 | 369.9 | rel: <= 388.4 (5% over 369.9) | pass |
| hashdel | rss_start_mib | MiB | 12.51 | 14.88 | 8.72 | 13.28 | info | info |
| hashdel | used_after_mib | MiB | 1.36 | 1.38 | 0.846 | 1.39 | info | info |
| hashdel | used_loaded_mib | MiB | 295.9 | 86.19 | 109.3 | 295.9 | rel: <= 310.7 (5% over 295.9) | pass |
| hdel | delete_ms | ms | 1,271 | 1,062 | 1,235 | 1,344 | info | info |
| hdel | rss_after_15s_mib | MiB | 74.10 | 15.50 | 9.6 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hdel | rss_after_1_5s_mib | MiB | 74.10 | 15.50 | 31.30 | 13.60 | rel: <= 18.60 (25% over 13.60, +5)<br>ratio: gain over v1.2.2 4.78x >= 3.27x (60% of recorded 5.45x) | pass<br>pass |
| hdel | rss_after_5s_mib | MiB | 74.10 | 15.50 | 19.10 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hdel | rss_loaded_mib | MiB | 137.6 | 47.11 | 43.28 | 138.2 | rel: <= 145.1 (5% over 138.2) | pass |
| hdel | rss_start_mib | MiB | 12.52 | 14.69 | 8.59 | 13.18 | info | info |
| hdel | used_after_mib | MiB | 1.36 | 1.37 | 0.846 | 1.39 | info | info |
| hdel | used_loaded_mib | MiB | 132.8 | 33.24 | 29.50 | 132.8 | rel: <= 139.5 (5% over 132.8) | pass |

## 05-stream-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| one1m | one_field_bytes_per_entry | B | 158.4 | 6.3 | 13.10 | 6.23 | rel: <= 7.23 (5% over 6.23, +1)<br>ratio: gain over v1.2.2 25.14x >= 15.26x (60% of recorded 25.43x) | pass<br>pass |
| one1m | one_field_load_s | s | 8.19 | 7.92 | 8.06 | 8.19 | info | info |
| one1m | one_field_rss_mib | MiB | 195.8 | 21.65 | 21.36 | 20.71 | rel: <= 25.71 (5% over 20.71, +5)<br>ratio: gain over v1.2.2 9.04x >= 5.67x (60% of recorded 9.45x) | pass<br>pass |
| one1m | one_field_used_mib | MiB | 152.4 | 7.34 | 13.29 | 7.33 | info | info |
| shapes | shared5_bytes_per_entry | B | 478.4 | 14.91 | 26.15 | 14.65 | rel: <= 15.65 (5% over 14.65, +1)<br>ratio: gain over v1.2.2 32.08x >= 19.59x (60% of recorded 32.65x) | pass<br>pass |
| shapes | shared5_load_s | s | 2.7 | 2.62 | 2.67 | 2.66 | info | info |
| shapes | unique5_bytes_per_entry | B | 478.4 | 54.01 | 75.31 | 54.01 | rel: <= 56.71 (5% over 54.01, +1)<br>ratio: gain over v1.2.2 8.86x >= 5.32x (60% of recorded 8.86x) | pass<br>pass |
| shapes | unique5_load_s | s | 2.84 | 2.91 | 2.79 | 2.76 | info | info |
| shapes | val200_bytes_per_entry | B | 350.9 | 216.5 | 216.3 | 216.5 | rel: <= 227.3 (5% over 216.5, +1)<br>ratio: gain over v1.2.2 1.62x >= 0.97x (60% of recorded 1.62x) | pass<br>pass |
| shapes | val200_load_s | s | 1.5 | 1.49 | 1.52 | 1.53 | info | info |
| shapes | xadd5_rps | req/s | 320,102 | 573,394 | 490,196 | 535,332 | rel: >= 445,389 (15% under 523,988, recorded 535,332 scaled by host speed 0.98x (group)) | pass |
| shapes | xrange5_count10_rps | req/s | 80,214 | 83,612 | 131,062 | 86,381 | rel: >= 71,868 (15% under 84,550, recorded 86,381 scaled by host speed 0.98x (group)) | pass |
| shapes | xrange_one_id_rps | req/s | 419,463 | 459,137 | 442,870 | 443,262 | rel: >= 368,789 (15% under 433,869, recorded 443,262 scaled by host speed 0.98x (group)) | pass |

## 06-stream-consumers

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| pel | pending_bytes_per_entry | B | 115.9 | 122.0 | 166.6 | 122.3 | rel: <= 128.4 (5% over 122.3, +2) | pass |
| pel | xadd_other_stream_max_ms | ms | 204.3 | 0.391 | 0.335 | 0.471 | info | info |
| pel | xadd_other_stream_rps | req/s | 89,405 | 121,212 | 136,986 | 104,384 | rel: >= 67,614 (25% under 90,152, recorded 104,384 scaled by host speed 0.86x (own-capped)) | pass |
| pel | xadd_polled_stream_max_ms | ms | 174.5 | 0.695 | 1.74 | 0.823 | info | info |
| pel | xadd_polled_stream_rps | req/s | 26,660 | 124,224 | 135,962 | 117,371 | rel: >= 57,057 (25% under 76,077, recorded 117,371 scaled by host speed 0.65x (group))<br>ratio: gain over v1.2.2 4.66x >= 1.65x (60% of recorded 2.74x) | pass<br>pass |
| pel | xinfo_consumers_ms | ms | 101.5 | 0.391 | 0.394 | 0.395 | rel: <= 1.11 (50% over 0.61, +0.5, recorded 0.395 scaled by host speed 0.65x (group))<br>ratio: gain over v1.2.2 259.37x >= 98.93x (60% of recorded 164.88x) | pass<br>pass |
| pel | xinfo_polls | calls | 13.00 | 37.00 | 33.00 | 42.00 | bound: >= 5 | pass |
| pel | xpending_c50_ms | ms | 2.41 | 0.0987 | 0.108 | 0.11 | rel: <= 0.67 (50% over 0.17, +0.5, recorded 0.11 scaled by host speed 0.65x (group))<br>ratio: gain over v1.2.2 24.45x >= 8.76x (60% of recorded 14.60x) | pass<br>pass |
| pel | xpending_summary_ms | ms | 10.20 | 0.186 | 0.192 | 0.193 | rel: <= 0.798 (50% over 0.298, +0.5, recorded 0.193 scaled by host speed 0.65x (group))<br>ratio: gain over v1.2.2 54.69x >= 23.61x (60% of recorded 39.34x) | pass<br>pass |
| pel | xreadgroup_c50_history_ms | ms | 3 | 0.121 | 0.127 | 0.133 | rel: <= 0.704 (50% over 0.204, +0.5, recorded 0.133 scaled by host speed 0.65x (group))<br>ratio: gain over v1.2.2 24.75x >= 7.21x (60% of recorded 12.02x) | pass<br>pass |

## 07-save-ping

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio1 | ping_during_save_max_ms | ms | 345.1 | 2.01 | 524.1 | 2.19 | bound: <= 20.00 | pass |
| tokio1 | ping_during_save_ms | ms | 341.5 | 2 | 520.0 | 1.48 | bound: <= 20.00 | pass |
| tokio1 | save_ms | ms | 343.8 | 339.0 | 521.2 | 339.4 | info | info |

## 08-ft-info

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ftinfo | ft_info_polls_per_s | calls/s | 18.09 | 14,631 | - | 15,600 | info | info |
| ftinfo | ft_info_text_ms | ms | 119.8 | 0.11 | - | 0.12 | rel: <= 0.629 (50% over 0.129, +0.5, recorded 0.12 scaled by host speed 0.93x (group))<br>ratio: gain over v1.2.2 1094.35x >= 580.04x (60% of recorded 966.74x) | pass<br>pass |
| ftinfo | ft_info_vec_ms | ms | 118.1 | 0.11 | - | 0.125 | rel: <= 0.634 (50% over 0.134, +0.5, recorded 0.125 scaled by host speed 0.93x (group))<br>ratio: gain over v1.2.2 1074.42x >= 561.09x (60% of recorded 935.15x) | pass<br>pass |
| ftinfo | hset_vec_doc_rps | req/s | 99,469 | 122,349 | - | 107,797 | rel: >= 85,579 (15% under 100,681, recorded 107,797 scaled by host speed 0.93x (group)) | pass |
| ftinfo | populate_s | s | 2.34 | 2.24 | - | 2.09 | info | info |
| ftinfo | set_rps_beside_ft_info | req/s | 100.7 | 48,721 | - | 47,430 | rel: >= 35,439 (20% under 44,299, recorded 47,430 scaled by host speed 0.93x (group)) | pass |
| ftinfo | vec_doc_bytes | B | 474.5 | 317.2 | - | 494.1 | rel: <= 518.9 (5% over 494.1, +4) | pass |

## 09-vector-sets

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| bin_768_50k | bytes_per_vector | B | 3,168 | 551.8 | 854.0 | 551.9 | rel: <= 579.5 (5% over 551.9)<br>ratio: gain over v1.2.2 5.74x >= 3.44x (60% of recorded 5.74x) | pass<br>pass |
| bin_768_50k | recall_at_10 | ratio | 1 | 0.103 | 0.107 | 0.103 | rel: >= 0.101 (2% under 0.103) | pass |
| bin_768_50k | vadd_per_s | VADD/s | 93,149 | 11,194 | 5,430 | 10,763 | info | info |
| bin_768_50k | vsim_qps | q/s | 108.1 | 12,706 | 7,438 | 12,563 | info | info |
| f32_768_10k | recall_at_10 | ratio | 1 | 1 | 1 | 1 | rel: >= 0.98 (2% under 1) | pass |
| f32_768_10k | vadd_per_s | VADD/s | 75,628 | 7,233 | 2,162 | 7,101 | rel: >= 5,183 (25% under 6,911, recorded 7,101 scaled by host speed 0.97x (group)) | pass |
| f32_768_10k | vsim_p50_ms | ms | 2.48 | 0.33 | 0.385 | 0.401 | info | info |
| f32_768_10k | vsim_qps | q/s | 889.0 | 7,206 | 6,107 | 6,954 | rel: >= 5,075 (25% under 6,767, recorded 6,954 scaled by host speed 0.97x (group)) | pass |
| q8_768_10k | recall_at_10 | ratio | 1 | 0.972 | 0.972 | 0.972 | rel: >= 0.953 (2% under 0.972) | pass |
| q8_768_10k | vadd_per_s | VADD/s | 65,546 | 12,364 | 3,843 | 12,202 | rel: >= 8,372 (25% under 11,163, recorded 12,202 scaled by host speed 0.91x (group)) | pass |
| q8_768_10k | vsim_p50_ms | ms | 2.69 | 0.186 | 0.341 | 0.261 | info | info |
| q8_768_10k | vsim_qps | q/s | 842.6 | 12,224 | 7,588 | 11,876 | rel: >= 8,148 (25% under 10,865, recorded 11,876 scaled by host speed 0.91x (group))<br>ratio: gain over v1.2.2 14.51x >= 7.74x (60% of recorded 12.89x) | pass<br>pass |
| q8_768_50k | bytes_per_vector | B | 3,168 | 1,255 | 1,525 | 1,255 | rel: <= 1,318 (5% over 1,255)<br>ratio: gain over v1.2.2 2.52x >= 1.51x (60% of recorded 2.52x) | pass<br>pass |
| q8_768_50k | recall_at_10 | ratio | 1 | 0.964 | 0.963 | 0.964 | rel: >= 0.945 (2% under 0.964) | pass |
| q8_768_50k | vadd_per_s | VADD/s | 74,094 | 9,295 | 3,433 | 8,636 | info | info |
| q8_768_50k | vsim_qps | q/s | 107.6 | 9,719 | 6,312 | 8,031 | info | info |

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
| migrate | migrate_ms | ms | 0.178 | 0.104 | 0.0939 | 0.105 | info | info |
| migrate | target_connections | connections | 2,000 | 1 | 1 | 1 | bound: <= 3 | pass |

## 12-search-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| cluster3 | peer_connections_max | connections | 2,000 | 7 | - | 1 | bound: <= 20.00 | pass |
| cluster3 | peer_kept_clients_max | clients | 0 | 8 | - | 2 | info | info |
| cluster3 | searches_per_s | searches/s | 3,882 | 7,643 | - | 5,772 | rel: >= 4,202 (25% under 5,603, recorded 5,772 scaled by host speed 0.97x (host)) | pass |
| cluster3 | searches_wrong_count | searches | 0 | 0 | - | 0 | bound: == 0 | pass |

## 13-cluster-reshard

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| reshard1000 | cluster_check_failed | - | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| reshard1000 | keys_after | keys | 3,000,000 | 3,000,000 | 3,000,000 | 3,000,000 | bound: == 3,000,000 | pass |
| reshard1000 | keys_moved | keys | 183,078 | 183,078 | 183,078 | 183,078 | bound: == 183,078 | pass |
| reshard1000 | load_s | s | 24.39 | 24.10 | 24.26 | 24.21 | info | info |
| reshard1000 | reshard_gate_s | s | 380.1 | 28.06 | 6.37 | - | vs_v1_2_2: 0.07x v1.2.2 <= 0.1x | pass |
| reshard1000 | reshard_s | s | 380.1 | 28.06 | 6.37 | 25.30 | info | info |

## 14-sinter-big-small

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | 1m_big_card | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| default | 1m_sdiff_small_big_ms | ms | 67.76 | 1.84 | 2.5 | 1.95 | rel: <= 3.88 (50% over 1.88, +2, recorded 1.95 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 36.82x >= 21.50x (60% of recorded 35.83x)<br>vs_redis: 0.74x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sdiff_small_big_reply | members | 1,999 | 1,999 | 1,999 | 1,999 | bound: == 1,999 | pass |
| default | 1m_sdiffstore_big_small_ms | ms | 272.4 | 131.9 | 307.4 | 253.6 | rel: <= 305.5 (25% over 244.4, recorded 253.6 scaled by host speed 1.04x (group)) | pass |
| default | 1m_sdiffstore_big_small_reply | members | 997,903 | 997,903 | 997,903 | 997,903 | bound: == 997,903 | pass |
| default | 1m_sinter_big_small_ms | ms | 89.40 | 1.99 | 2.38 | 2.33 | rel: <= 4.24 (50% over 2.24, +2, recorded 2.33 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 44.93x >= 24.66x (60% of recorded 41.11x)<br>vs_redis: 0.84x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sinter_big_small_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sinter_small_big_ms | ms | 66.88 | 1.93 | 2.28 | 2.09 | rel: <= 4.02 (50% over 2.02, +2, recorded 2.09 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 34.62x >= 19.93x (60% of recorded 33.21x)<br>vs_redis: 0.85x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sinter_small_big_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sintercard_limit_ms | ms | 86.62 | 0.0576 | 0.0768 | 0.0547 | rel: <= 2.05 (50% over 0.0527, +2, recorded 0.0547 scaled by host speed 1.04x (group)) | pass |
| default | 1m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| default | 1m_sintercard_ms | ms | 83.58 | 0.212 | 0.469 | 0.184 | rel: <= 2.18 (50% over 0.177, +2, recorded 0.184 scaled by host speed 1.04x (group)) | pass |
| default | 1m_sintercard_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sinterstore_ms | ms | 86.86 | 0.333 | 0.899 | 0.3 | rel: <= 2.29 (50% over 0.289, +2, recorded 0.3 scaled by host speed 1.04x (group)) | pass |
| default | 1m_sinterstore_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 5m_big_card | members | 5,000,000 | 5,000,000 | 5,000,000 | 5,000,000 | bound: == 5,000,000 | pass |
| default | 5m_sdiff_small_big_ms | ms | 435.7 | 2.1 | 3.76 | 2.03 | rel: <= 3.96 (50% over 1.96, +2, recorded 2.03 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 207.22x >= 132.00x (60% of recorded 220.01x)<br>vs_redis: 0.56x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sdiff_small_big_reply | members | 1,998 | 1,998 | 1,998 | 1,998 | bound: == 1,998 | pass |
| default | 5m_sdiffstore_big_small_ms | ms | 1,576 | 822.5 | 1,792 | 1,424 | rel: <= 1,715 (25% over 1,372, recorded 1,424 scaled by host speed 1.04x (group)) | pass |
| default | 5m_sdiffstore_big_small_reply | members | 4,997,902 | 4,997,902 | 4,997,902 | 4,997,902 | bound: == 4,997,902 | pass |
| default | 5m_sinter_big_small_ms | ms | 518.5 | 2.04 | 3.31 | 2.22 | rel: <= 4.13 (50% over 2.13, +2, recorded 2.22 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 253.97x >= 145.00x (60% of recorded 241.66x)<br>vs_redis: 0.62x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sinter_big_small_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sinter_small_big_ms | ms | 436.7 | 1.95 | 3.26 | 2.06 | rel: <= 3.98 (50% over 1.98, +2, recorded 2.06 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 224.03x >= 130.08x (60% of recorded 216.80x)<br>vs_redis: 0.60x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sinter_small_big_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sintercard_limit_ms | ms | 517.0 | 0.0557 | 0.108 | 0.0539 | rel: <= 2.05 (50% over 0.0519, +2, recorded 0.0539 scaled by host speed 1.04x (group)) | pass |
| default | 5m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| default | 5m_sintercard_ms | ms | 514.2 | 0.238 | 1.47 | 0.223 | rel: <= 2.21 (50% over 0.215, +2, recorded 0.223 scaled by host speed 1.04x (group)) | pass |
| default | 5m_sintercard_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sinterstore_ms | ms | 516.7 | 0.508 | 2.18 | 0.476 | rel: <= 2.46 (50% over 0.458, +2, recorded 0.476 scaled by host speed 1.04x (group)) | pass |
| default | 5m_sinterstore_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| n20m | 20m_big_card | members | 20,000,000 | 20,000,000 | 20,000,000 | 20,000,000 | bound: == 20,000,000 | pass |
| n20m | 20m_sdiff_small_big_ms | ms | 2,322 | 2 | 4.14 | 2.01 | rel: <= 3.91 (50% over 1.91, +2, recorded 2.01 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 1159.09x >= 733.04x (60% of recorded 1221.73x)<br>vs_redis: 0.48x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sdiff_small_big_reply | members | 1,999 | 1,999 | 1,999 | 1,999 | bound: == 1,999 | pass |
| n20m | 20m_sdiffstore_big_small_ms | ms | 7,510 | 4,099 | 7,745 | 6,899 | rel: <= 8,188 (25% over 6,551, recorded 6,899 scaled by host speed 1.05x (group)) | pass |
| n20m | 20m_sdiffstore_big_small_reply | members | 19,997,903 | 19,997,903 | 19,997,903 | 19,997,903 | bound: == 19,997,903 | pass |
| n20m | 20m_sinter_big_small_ms | ms | 2,443 | 2.12 | 3.75 | 2.29 | rel: <= 4.17 (50% over 2.17, +2, recorded 2.29 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 1150.56x >= 674.97x (60% of recorded 1124.96x)<br>vs_redis: 0.57x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sinter_big_small_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sinter_small_big_ms | ms | 2,330 | 2.09 | 3.61 | 2.1 | rel: <= 4 (50% over 2, +2, recorded 2.1 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 1113.89x >= 694.18x (60% of recorded 1156.97x)<br>vs_redis: 0.58x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sinter_small_big_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sintercard_limit_ms | ms | 2,460 | 0.0881 | 0.153 | 0.0569 | rel: <= 2.05 (50% over 0.054, +2, recorded 0.0569 scaled by host speed 1.05x (group)) | pass |
| n20m | 20m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n20m | 20m_sintercard_ms | ms | 2,458 | 0.362 | 1.79 | 0.296 | rel: <= 2.28 (50% over 0.281, +2, recorded 0.296 scaled by host speed 1.05x (group)) | pass |
| n20m | 20m_sintercard_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sinterstore_ms | ms | 2,442 | 0.522 | 2.64 | 0.381 | rel: <= 2.36 (50% over 0.362, +2, recorded 0.381 scaled by host speed 1.05x (group)) | pass |
| n20m | 20m_sinterstore_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| sunion | sunion_ms | ms | 1,308 | 1,123 | 1,271 | 1,331 | rel: <= 1,656 (25% over 1,325, recorded 1,331 scaled by host speed 1.00x (host)) | pass |
| sunion | sunion_reply | members | 1,001,999 | 1,001,999 | 1,001,999 | 1,001,999 | bound: == 1,001,999 | pass |
| sunion | sunion_worst_sadd_ms | ms | 336.9 | 0.508 | 301.8 | 0.482 | bound: <= 20.00 | pass |

## 15-brpop-many-keys

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| c1000 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000 | jobs_per_s | jobs/s | 376.0 | 1,920 | 1,586 | 1,934 | rel: >= 1,741 (10% under 1,934)<br>ratio: gain over v1.2.2 5.11x >= 3.06x (60% of recorded 5.10x)<br>vs_redis: 0.83x Redis <= 1.5x | pass<br>pass<br>pass |
| c1000 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000 | ping_max_ms | ms | 991.9 | 20.73 | 35.45 | 37.72 | rel: <= 75.44 (100% over 37.72, Redis 35.45 + 10) | pass |
| c1000 | ping_p99_ms | ms | 377.9 | 4.7 | 25.99 | 5.21 | info | info |
| c1000x1 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000x1 | jobs_per_s | jobs/s | 1,943 | 1,946 | 1,842 | 1,950 | rel: >= 1,755 (10% under 1,950) | pass |
| c1000x1 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000x1 | ping_max_ms | ms | 3.08 | 2.16 | 8.51 | 1.91 | rel: <= 18.51 (50% over 1.91, Redis 8.51 + 10) | pass |
| c1000x1 | ping_p99_ms | ms | 0.513 | 0.582 | 5.89 | 0.407 | info | info |
| c4000 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c4000 | jobs_per_s | jobs/s | 39.09 | 1,926 | 991.7 | 1,924 | rel: >= 1,732 (10% under 1,924)<br>vs_redis: 0.52x Redis <= 1.5x | pass<br>pass |
| c4000 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c4000 | ping_max_ms | ms | 6,113 | 33.09 | 165.4 | 72.41 | rel: <= 175.4 (50% over 72.41, Redis 165.4 + 10) | pass |
| c4000 | ping_p99_ms | ms | 6,113 | 5.79 | 97.09 | 4.99 | info | info |

## 16-random-sample

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100 | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100 | hlen | fields | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n100 | hrandfield_10_us | us | 67.63 | 60.36 | 58.95 | 76.54 | rel: <= 131.8 (50% over 87.86, +20, recorded 76.54 scaled by host speed 0.87x (group)) | pass |
| n100 | hrandfield_10_wv_us | us | 81.64 | 68.89 | 75.19 | 67.69 | rel: <= 116.6 (50% over 77.71, +20, recorded 67.69 scaled by host speed 0.87x (group)) | pass |
| n100 | hrandfield_1_us | us | 69.78 | 50.45 | 49.67 | 69.09 | rel: <= 119.0 (50% over 79.31, +20, recorded 69.09 scaled by host speed 0.87x (group)) | pass |
| n100 | hrandfield_m10_us | us | 74.29 | 58.32 | 67.03 | 58.77 | rel: <= 101.2 (50% over 67.46, +20, recorded 58.77 scaled by host speed 0.87x (group)) | pass |
| n100 | hrandfield_m1_us | us | 69.63 | 59.57 | 49.73 | 51.93 | rel: <= 89.42 (50% over 59.62, +20, recorded 51.93 scaled by host speed 0.87x (group)) | pass |
| n100 | hrandfield_none_us | us | 60.24 | 47.94 | 62.87 | 48.71 | rel: <= 83.88 (50% over 55.92, +20, recorded 48.71 scaled by host speed 0.87x (group)) | pass |
| n100 | zcard | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n100 | zrandmember_10_us | us | 75.19 | 58.51 | 60.31 | 59.50 | rel: <= 102.5 (50% over 68.30, +20, recorded 59.50 scaled by host speed 0.87x (group)) | pass |
| n100 | zrandmember_10_ws_us | us | 68.65 | 67.06 | 84.36 | 68.01 | rel: <= 102.0 (50% over 68.01, +20, host speed 1.00x (own-capped)) | pass |
| n100 | zrandmember_1_us | us | 58.67 | 50.67 | 50.10 | 51.35 | rel: <= 88.43 (50% over 58.95, +20, recorded 51.35 scaled by host speed 0.87x (group)) | pass |
| n100 | zrandmember_m10_us | us | 63.58 | 75.62 | 71.69 | 58.91 | rel: <= 101.4 (50% over 67.63, +20, recorded 58.91 scaled by host speed 0.87x (group)) | pass |
| n100 | zrandmember_m1_us | us | 50.70 | 55.99 | 60.79 | 51.64 | rel: <= 88.92 (50% over 59.28, +20, recorded 51.64 scaled by host speed 0.87x (group)) | pass |
| n100 | zrandmember_none_us | us | 61.19 | 48.10 | 47.19 | 48.14 | rel: <= 82.90 (50% over 55.27, +20, recorded 48.14 scaled by host speed 0.87x (group)) | pass |
| n10k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n10k | hlen | fields | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | hrandfield_10_us | us | 65.49 | 61.13 | 59.38 | 63.16 | rel: <= 71.53 (50% over 47.69, +20, recorded 63.16 scaled by host speed 1.32x (group)) | pass |
| n10k | hrandfield_10_wv_us | us | 75.11 | 67.14 | 75.50 | 75.70 | rel: <= 114.3 (50% over 76.17, +20, recorded 75.70 scaled by host speed 0.99x (own-slower)) | pass |
| n10k | hrandfield_1_us | us | 56.35 | 51.86 | 49.01 | 69.71 | rel: <= 78.95 (50% over 52.63, +20, recorded 69.71 scaled by host speed 1.32x (group)) | pass |
| n10k | hrandfield_m10_us | us | 64.05 | 58.01 | 58.61 | 79.38 | rel: <= 121.1 (50% over 80.72, +20, recorded 79.38 scaled by host speed 0.98x (own-slower)) | pass |
| n10k | hrandfield_m1_us | us | 54.68 | 51.15 | 50.25 | 69.82 | rel: <= 105.1 (50% over 70.06, +20, recorded 69.82 scaled by host speed 1.00x (own-slower)) | pass |
| n10k | hrandfield_none_us | us | 48.07 | 53.00 | 47.17 | 47.95 | rel: <= 56.21 (50% over 36.21, +20, recorded 47.95 scaled by host speed 1.32x (group)) | pass |
| n10k | zcard | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | zrandmember_10_us | us | 84.60 | 57.78 | 59.55 | 71.55 | rel: <= 81.03 (50% over 54.02, +20, recorded 71.55 scaled by host speed 1.32x (group)) | pass |
| n10k | zrandmember_10_ws_us | us | 95.20 | 66.39 | 70.37 | 78.67 | rel: <= 89.10 (50% over 59.40, +20, recorded 78.67 scaled by host speed 1.32x (group)) | pass |
| n10k | zrandmember_1_us | us | 75.63 | 53.97 | 62.76 | 74.70 | rel: <= 84.60 (50% over 56.40, +20, recorded 74.70 scaled by host speed 1.32x (group)) | pass |
| n10k | zrandmember_m10_us | us | 82.37 | 57.82 | 74.19 | 74.28 | rel: <= 84.12 (50% over 56.08, +20, recorded 74.28 scaled by host speed 1.32x (group)) | pass |
| n10k | zrandmember_m1_us | us | 73.37 | 50.15 | 49.42 | 64.89 | rel: <= 73.49 (50% over 48.99, +20, recorded 64.89 scaled by host speed 1.32x (group)) | pass |
| n10k | zrandmember_none_us | us | 69.79 | 66.06 | 63.37 | 60.13 | rel: <= 68.10 (50% over 45.40, +20, recorded 60.13 scaled by host speed 1.32x (group)) | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | hlen | fields | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | hrandfield_10_us | us | 1,734 | 64.86 | 88.86 | 62.89 | rel: <= 155.9 (50% over 104.0, +20, recorded 62.89 scaled by host speed 0.60x (own-slower))<br>ratio: gain over v1.2.2 26.74x >= 10.01x (60% of recorded 16.68x)<br>vs_redis: 0.73x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_10_wv_us | us | 1,655 | 70.66 | 90.01 | 69.82 | rel: <= 156.1 (50% over 104.1, +20, recorded 69.82 scaled by host speed 0.67x (own-slower))<br>ratio: gain over v1.2.2 23.42x >= 9.54x (60% of recorded 15.91x)<br>vs_redis: 0.78x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_1_us | us | 1,566 | 66.09 | 50.44 | 50.94 | rel: <= 109.1 (50% over 72.75, +20, recorded 50.94 scaled by host speed 0.70x (own-slower))<br>ratio: gain over v1.2.2 23.69x >= 12.91x (60% of recorded 21.52x)<br>vs_redis: 1.31x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_m10_us | us | 708.7 | 60.84 | 80.08 | 59.96 | rel: <= 91.94 (50% over 61.29, +20, recorded 59.96 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 11.65x >= 7.01x (60% of recorded 11.68x)<br>vs_redis: 0.76x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_m1_us | us | 705.0 | 52.94 | 49.53 | 51.03 | rel: <= 78.25 (50% over 52.17, +20, recorded 51.03 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 13.32x >= 8.06x (60% of recorded 13.43x)<br>vs_redis: 1.07x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_none_us | us | 56.93 | 52.91 | 47.58 | 48.56 | rel: <= 74.46 (50% over 49.64, +20, recorded 48.56 scaled by host speed 0.98x (group))<br>vs_redis: 1.11x Redis <= 2x | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zrandmember_10_us | us | 6,498 | 64.74 | 68.29 | 1,852 | rel: <= 2,840 (50% over 1,894, +20, recorded 1,852 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 100.36x >= 2.09x (60% of recorded 3.48x) | pass<br>pass |
| n1m | zrandmember_10_ws_us | us | 6,661 | 68.37 | 73.71 | 1,820 | rel: <= 2,791 (50% over 1,860, +20, recorded 1,820 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 97.42x >= 2.16x (60% of recorded 3.60x) | pass<br>pass |
| n1m | zrandmember_1_us | us | 6,553 | 60.26 | 66.25 | 995.2 | rel: <= 1,526 (50% over 1,017, +20, recorded 995.2 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 108.74x >= 3.96x (60% of recorded 6.59x) | pass<br>pass |
| n1m | zrandmember_m10_us | us | 5,866 | 60.22 | 70.30 | 1,803 | rel: <= 2,765 (50% over 1,843, +20, recorded 1,803 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 97.41x >= 1.82x (60% of recorded 3.03x) | pass<br>pass |
| n1m | zrandmember_m1_us | us | 5,742 | 50.51 | 53.93 | 1,040 | rel: <= 1,594 (50% over 1,063, +20, recorded 1,040 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 113.68x >= 3.23x (60% of recorded 5.38x) | pass<br>pass |
| n1m | zrandmember_none_us | us | 5,605 | 60.38 | 62.65 | 1,121 | rel: <= 1,719 (50% over 1,146, +20, recorded 1,121 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 92.83x >= 3.00x (60% of recorded 5.00x) | pass<br>pass |

## 17-set-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ints | bytes_per_member_10 | B | 67.58 | 14.79 | 8.76 | 14.78 | rel: <= 15.78 (5% over 14.78, +1)<br>ratio: gain over v1.2.2 4.57x >= 2.74x (60% of recorded 4.57x) | pass<br>pass |
| ints | bytes_per_member_100 | B | 47.43 | 3.51 | 2.81 | 3.51 | rel: <= 4.51 (5% over 3.51, +1)<br>ratio: gain over v1.2.2 13.53x >= 8.11x (60% of recorded 13.52x) | pass<br>pass |
| ints | bytes_per_member_1000 | B | 58.99 | 18.01 | 22.09 | 18.01 | rel: <= 19.01 (5% over 18.01, +1) | pass |
| ints | bytes_per_member_100000 | B | 46.28 | 13.77 | 28.77 | 13.77 | rel: <= 14.77 (5% over 13.77, +1) | pass |
| ints | bytes_per_member_1000000 | B | 59.65 | 17.50 | 22.07 | 17.50 | rel: <= 18.50 (5% over 17.50, +1) | pass |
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
| ints | load_1000000_s | s | 1.11 | 1.06 | 1.29 | 1.07 | info | info |
| ints | load_100000_s | s | 1.02 | 0.992 | 1.16 | 1.66 | info | info |
| ints | load_1000_s | s | 0.982 | 0.967 | 1.02 | 1.96 | info | info |
| ints | load_100_s | s | 0.955 | 0.909 | 0.952 | 1.22 | info | info |
| ints | load_10_s | s | 1.45 | 1.4 | 1.41 | 2.8 | info | info |
| ints | load_3000000_s | s | 3.33 | 3.14 | 4.2 | 3.18 | info | info |
| ints | load_3211264_s | s | 3.6 | 3.34 | 4.41 | 3.34 | info | info |
| ints | load_3211265_s | s | 3.55 | 3.34 | 4.41 | 3.37 | info | info |
| strings | bytes_per_member_10 | B | 75.58 | 31.79 | 24.76 | 31.78 | rel: <= 33.37 (5% over 31.78, +1)<br>ratio: gain over v1.2.2 2.38x >= 1.43x (60% of recorded 2.38x) | pass<br>pass |
| strings | bytes_per_member_100 | B | 55.43 | 20.09 | 18.49 | 20.09 | rel: <= 21.09 (5% over 20.09, +1)<br>ratio: gain over v1.2.2 2.76x >= 1.66x (60% of recorded 2.76x) | pass<br>pass |
| strings | bytes_per_member_1000 | B | 66.99 | 34.01 | 30.21 | 34.01 | rel: <= 35.71 (5% over 34.01, +1) | pass |
| strings | bytes_per_member_100000 | B | 54.28 | 29.77 | 36.77 | 29.77 | rel: <= 31.26 (5% over 29.77, +1) | pass |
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
| strings | load_1000000_s | s | 1.25 | 1.24 | 1.43 | 1.23 | info | info |
| strings | load_100000_s | s | 1.15 | 1.16 | 1.28 | 2.54 | info | info |
| strings | load_1000_s | s | 1.08 | 1.1 | 1.12 | 2.41 | info | info |
| strings | load_100_s | s | 1.1 | 1.06 | 1.35 | 2.37 | info | info |
| strings | load_10_s | s | 1.51 | 1.5 | 1.54 | 3.25 | info | info |
| strings | load_3000000_s | s | 3.73 | 3.63 | 4.46 | 3.65 | info | info |
| strings | load_3211264_s | s | 3.9 | 3.85 | 4.78 | 3.87 | info | info |
| strings | load_3211265_s | s | 3.94 | 3.93 | 4.77 | 3.84 | info | info |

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
| packed | load_100000_s | s | 1.09 | 1.07 | 1.12 | 1.08 | info | info |
| packed | load_1000_s | s | 1.1 | 1.07 | 1.11 | 1.08 | info | info |
| packed | load_100_s | s | 1.12 | 1.09 | 1.13 | 1.09 | info | info |
| packed | load_10_s | s | 1.5 | 1.49 | 1.51 | 1.51 | info | info |
| plain | bytes_per_element_10 | B | 77.18 | 61.29 | 44.00 | 77.98 | rel: <= 81.88 (5% over 77.98, +1) | pass |
| plain | bytes_per_element_100 | B | 65.35 | 49.35 | 36.41 | 65.43 | rel: <= 68.70 (5% over 65.43, +1) | pass |
| plain | bytes_per_element_1000 | B | 64.15 | 48.15 | 34.60 | 64.16 | rel: <= 67.37 (5% over 64.16, +1) | pass |
| plain | bytes_per_element_100000 | B | 68.52 | 52.52 | 34.31 | 68.52 | rel: <= 71.95 (5% over 68.52, +1) | pass |
| plain | encoding_10 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| plain | encoding_100 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| plain | encoding_1000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| plain | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| plain | load_100000_s | s | 1.08 | 1.09 | 1.11 | 1.09 | info | info |
| plain | load_1000_s | s | 1.12 | 1.08 | 1.13 | 1.13 | info | info |
| plain | load_100_s | s | 1.25 | 1.21 | 1.23 | 1.22 | info | info |
| plain | load_10_s | s | 3.13 | 2.8 | 2.8 | 2.78 | info | info |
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
| short | load_100000_s | s | 1 | 0.983 | 1.04 | 0.987 | info | info |
| short | load_1000_s | s | 1.02 | 0.978 | 1.04 | 0.98 | info | info |
| short | load_100_s | s | 0.987 | 0.961 | 1.02 | 0.966 | info | info |
| short | load_10_s | s | 1.45 | 1.42 | 1.44 | 1.43 | info | info |

## 22-scan-large-count

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| t4 | dbsize | keys | 40,000 | 40,000 | 40,000 | 40,000 | bound: == 40,000 | pass |
| t4 | ping_max_ms | ms | 3.11 | 2.37 | 4.23 | 5.54 | info | info |
| t4 | ping_p99_ms | ms | 1.32 | 0.409 | 2.94 | 0.542 | rel: <= 1.54 (50% over 0.542, +1) | pass |
| t4 | scan_call_us | us | 656.2 | 139.7 | 709.5 | 144.1 | rel: <= 157.8 (25% over 126.2, +30, recorded 144.1 scaled by host speed 1.14x (group)) | pass |
| t4 | scan_calls | calls | 4 | 4 | 4 | 4 | info | info |
| t4 | scan_returned | keys | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| t4 | scan_server_us | us | 581.2 | 77.80 | 632.6 | 75.50 | rel: <= 96.17 (25% over 66.17, +30, recorded 75.50 scaled by host speed 1.14x (group))<br>ratio: gain over v1.2.2 7.47x >= 4.99x (60% of recorded 8.32x) | pass<br>pass |

## 23-pubsub-pattern-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| channel | delivered_per_s | msg/s | 1,431,596 | 1,586,691 | 1,447,662 | 1,468,950 | rel: >= 1,328,569 (10% under 1,476,188, recorded 1,468,950 scaled by host speed 1.00x (host))<br>vs_redis: 0.91x Redis <= 1.1x | pass<br>pass |
| channel | delivery_p99_ms | ms | 0.789 | 0.586 | 0.887 | 0.685 | rel: <= 1.68 (50% over 0.685, +1) | pass |
| channel | lost | messages | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| channel | published_per_s | req/s | 89,526 | 99,223 | 90,525 | 91,870 | info | info |
| pattern | delivered_per_s | msg/s | 1,282,021 | 1,572,377 | 1,390,374 | 1,467,643 | rel: >= 1,327,387 (10% under 1,474,875, recorded 1,467,643 scaled by host speed 1.00x (host))<br>vs_redis: 0.88x Redis <= 1.1x | pass<br>pass |
| pattern | delivery_p99_ms | ms | 0.82 | 0.582 | 0.893 | 0.765 | rel: <= 1.77 (50% over 0.765, +1) | pass |
| pattern | lost | messages | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| pattern | published_per_s | req/s | 79,250 | 97,387 | 85,960 | 90,840 | info | info |

## 24-snapshot-size

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| coll-default | keys | keys | 350,000 | 350,000 | 350,000 | 350,000 | info | info |
| coll-default | load_ms | ms | 1,104 | 1,004 | 509.2 | 1,004 | vs_v1_2_2: 0.91x v1.2.2 <= 1.5x | pass |
| coll-default | save_ms | ms | 931.6 | 913.0 | 944.0 | 803.0 | vs_v1_2_2: 0.98x v1.2.2 <= 2.5x | pass |
| coll-default | snapshot_mb | MB | 107.5 | 107.5 | 84.11 | 107.5 | vs_v1_2_2: 1.00x v1.2.2 <= 1.01x | pass |
| coll-yes | keys | keys | 350,000 | 350,000 | 350,000 | 350,000 | info | info |
| coll-yes | load_ms | ms | 1,105 | 1,104 | 506.2 | 1,205 | vs_v1_2_2: 1.00x v1.2.2 <= 1.5x | pass |
| coll-yes | save_ms | ms | 1,008 | 498.2 | 956.4 | 476.1 | vs_v1_2_2: 0.49x v1.2.2 <= 2.5x | pass |
| coll-yes | snapshot_mb | MB | 107.5 | 46.09 | 84.11 | 46.09 | ratio: gain over v1.2.2 2.33x >= 1.40x (60% of recorded 2.33x) | pass |
| issue-default | keys | keys | 6,000,000 | 6,000,000 | 6,000,000 | 6,000,000 | info | info |
| issue-default | load_ms | ms | 7,022 | 6,820 | 5,341 | 7,021 | vs_v1_2_2: 0.97x v1.2.2 <= 1.5x | pass |
| issue-default | save_ms | ms | 10,101 | 6,101 | 6,820 | 6,102 | vs_v1_2_2: 0.60x v1.2.2 <= 2.5x | pass |
| issue-default | snapshot_mb | MB | 1,007 | 1,007 | 213.8 | 1,007 | vs_v1_2_2: 1.00x v1.2.2 <= 1.01x | pass |
| issue-yes | keys | keys | 6,000,000 | 6,000,000 | 6,000,000 | 6,000,000 | info | info |
| issue-yes | load_ms | ms | 7,222 | 7,020 | 5,254 | 7,325 | vs_v1_2_2: 0.97x v1.2.2 <= 1.5x | pass |
| issue-yes | save_ms | ms | 6,146 | 1,248 | 6,855 | 1,375 | vs_v1_2_2: 0.20x v1.2.2 <= 2.5x | pass |
| issue-yes | snapshot_mb | MB | 1,007 | 49.47 | 213.8 | 49.47 | ratio: gain over v1.2.2 20.35x >= 12.21x (60% of recorded 20.35x)<br>vs_redis: 0.23x Redis <= 1.5x | pass<br>pass |

## 25-centrifuge-scripts-publish

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| publish | publish_8x16_per_s | calls/s | 1,364,112 | 1,472,045 | 1,169,796 | 1,554,222 | rel: >= 1,289,096 (10% under 1,432,329, recorded 1,554,222 scaled by host speed 0.92x (host))<br>vs_v1_2_2: 0.93x v1.2.2 <= 1.08x | pass<br>pass |
| publish | publish_p16_per_s | calls/s | 382,183 | 384,471 | 419,393 | 382,411 | rel: >= 317,178 (10% under 352,420, recorded 382,411 scaled by host speed 0.92x (host))<br>vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass<br>pass |
| scripts | add_calls_per_s | calls/s | 45,813 | 66,222 | 56,618 | 50,280 | rel: >= 41,703 (10% under 46,337, recorded 50,280 scaled by host speed 0.92x (host))<br>vs_v1_2_2: 0.69x v1.2.2 <= 1.05x | pass<br>pass |
| scripts | history_calls_per_s | calls/s | 55,243 | 84,085 | 67,463 | 60,044 | rel: >= 49,801 (10% under 55,335, recorded 60,044 scaled by host speed 0.92x (host))<br>vs_v1_2_2: 0.66x v1.2.2 <= 1.05x | pass<br>pass |

## 26-vector-sets-ann

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| cohere768_100k | bytes_per_vector | B | 3,168 | 1,252 | 1,525 | 1,252 | rel: <= 1,315 (5% over 1,252)<br>vs_redis: 0.82x Redis <= 1x | pass<br>pass |
| cohere768_100k | ef | EF | 10.00 | 160.0 | 320.0 | 160.0 | info | info |
| cohere768_100k | recall_at_10 | ratio | 1 | 0.952 | 0.953 | 0.951 | bound: >= 0.95 | pass |
| cohere768_100k | rss_per_vector | B | 3,187 | 1,349 | 1,555 | 1,362 | info | info |
| cohere768_100k | vadd_per_s | VADD/s | 106,280 | 4,718 | 1,437 | 4,805 | rel: >= 4,123 (10% under 4,581, recorded 4,805 scaled by host speed 0.95x (group))<br>vs_redis: 0.30x Redis <= 0.5x | pass<br>pass |
| cohere768_100k | vsim_p99_ms_c1 | ms | 43.60 | 0.782 | 1.96 | 0.829 | info | info |
| cohere768_100k | vsim_p99_ms_c100 | ms | 2,624 | 32.97 | 108.2 | 36.04 | info | info |
| cohere768_100k | vsim_p99_ms_c16 | ms | 328.5 | 6 | 18.44 | 5.33 | info | info |
| cohere768_100k | vsim_qps_c1 | q/s | 24.72 | 1,587 | 662.0 | 1,535 | rel: >= 1,098 (25% under 1,463, recorded 1,535 scaled by host speed 0.95x (group)) | pass |
| cohere768_100k | vsim_qps_c100 | q/s | 67.80 | 4,534 | 1,801 | 4,424 | rel: >= 3,163 (25% under 4,218, recorded 4,424 scaled by host speed 0.95x (group)) | pass |
| cohere768_100k | vsim_qps_c16 | q/s | 69.10 | 4,277 | 1,735 | 4,465 | rel: >= 3,193 (25% under 4,257, recorded 4,465 scaled by host speed 0.95x (group)) | pass |
| glove100_100k | bytes_per_vector | B | 495.8 | 547.2 | 869.2 | 546.7 | rel: <= 574.0 (5% over 546.7)<br>vs_redis: 0.63x Redis <= 1x | pass<br>pass |
| glove100_100k | ef | EF | 10.00 | 320.0 | 640.0 | 320.0 | info | info |
| glove100_100k | recall_at_10 | ratio | 1 | 0.957 | 0.97 | 0.958 | bound: >= 0.95 | pass |
| glove100_100k | rss_per_vector | B | 514.8 | 619.9 | 889.0 | 615.8 | info | info |
| glove100_100k | vadd_per_s | VADD/s | 189,375 | 7,353 | 2,505 | 6,608 | rel: >= 6,006 (10% under 6,674, recorded 6,608 scaled by host speed 1.01x (group))<br>vs_redis: 0.34x Redis <= 0.5x | pass<br>pass |
| glove100_100k | vsim_p99_ms_c1 | ms | 12.31 | 0.766 | 2.53 | 0.877 | info | info |
| glove100_100k | vsim_p99_ms_c100 | ms | 604.8 | 32.01 | 160.7 | 36.15 | info | info |
| glove100_100k | vsim_p99_ms_c16 | ms | 103.8 | 6.98 | 22.65 | 7.01 | info | info |
| glove100_100k | vsim_qps_c1 | q/s | 89.45 | 1,609 | 592.3 | 1,325 | rel: >= 1,003 (25% under 1,338, recorded 1,325 scaled by host speed 1.01x (group)) | pass |
| glove100_100k | vsim_qps_c100 | q/s | 199.2 | 4,292 | 1,280 | 3,873 | rel: >= 2,933 (25% under 3,911, recorded 3,873 scaled by host speed 1.01x (group)) | pass |
| glove100_100k | vsim_qps_c16 | q/s | 200.3 | 4,282 | 1,408 | 3,803 | rel: >= 2,880 (25% under 3,841, recorded 3,803 scaled by host speed 1.01x (group)) | pass |

## 27-ratelimit-restarted

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| t2 | checks_per_s_bg0k | checks/s | 31,457 | 31,595 | 31,707 | 31,168 | rel: >= 29,311 (10% under 32,568, recorded 31,168 scaled by host speed 1.04x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | checks_per_s_bg100k | checks/s | 29,018 | 31,829 | 31,862 | 31,399 | rel: >= 29,528 (10% under 32,809, recorded 31,399 scaled by host speed 1.04x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | checks_per_s_bg50k | checks/s | 30,865 | 31,848 | 31,870 | 31,553 | rel: >= 29,673 (10% under 32,970, recorded 31,553 scaled by host speed 1.04x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | p99_ms_bg0k | ms | 0.175 | 0.095 | 0.104 | 0.218 | rel: <= 0.718 (100% over 0.218, +0.5) | pass |
| t2 | p99_ms_bg100k | ms | 2.42 | 0.075 | 0.083 | 0.19 | rel: <= 0.69 (100% over 0.19, +0.5)<br>vs_v1_2_2: 0.03x v1.2.2 <= 0.5x | pass<br>pass |
| t2 | p99_ms_bg50k | ms | 0.974 | 0.067 | 0.085 | 0.145 | rel: <= 0.645 (100% over 0.145, +0.5)<br>vs_v1_2_2: 0.07x v1.2.2 <= 0.5x | pass<br>pass |
| t2 | set_p100_per_s | SETs/s | 971,768 | 1,659,565 | 1,173,266 | 1,374,437 | rel: >= 1,292,538 (10% under 1,436,153, recorded 1,374,437 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 1.71x >= 0.89x (60% of recorded 1.48x) | pass<br>pass |
| t2 | set_p16_per_s | SETs/s | 815,926 | 1,204,760 | 809,728 | 1,056,867 | rel: >= 993,891 (10% under 1,104,323, recorded 1,056,867 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 1.48x >= 0.83x (60% of recorded 1.39x) | pass<br>pass |

## 28-ft-hnsw

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| beside | getset_ops_beside_build | ops/s | 76,735 | 89,743 | 2,319 | 86,892 | info | info |
| beside | getset_p99_ms_beside_build | ms | 0.751 | 0.647 | 19.97 | 0.655 | rel: <= 1.16 (50% over 0.655, +0.5)<br>vs_v1_2_2: 0.86x v1.2.2 <= 2x | pass<br>pass |
| beside | ingest_docs_per_s_beside | docs/s | 1,020 | 1,153 | 1,831 | 1,089 | info | info |
| beside | knn_p50_ms_beside_ingest | ms | 0.705 | 0.647 | 18.29 | 0.708 | rel: <= 0.92 (30% over 0.708, +0.2)<br>vs_v1_2_2: 0.92x v1.2.2 <= 2x | pass<br>pass |
| pipeline-n3 | acked_docs_per_s | docs/s | 1,571 | 4,551 | 4,049 | 4,163 | info | info |
| pipeline-n3 | build_docs_per_s | docs/s | 1,571 | 4,505 | 3,866 | 4,124 | rel: >= 3,575 (10% under 3,972, recorded 4,124 scaled by host speed 0.96x (group))<br>ratio: gain over v1.2.2 2.87x >= 1.53x (60% of recorded 2.55x)<br>vs_redis: 0.86x Redis <= 1.5x | pass<br>pass<br>pass |
| pipeline-n3 | knn_p99_ms_ef100 | ms | 0.627 | 0.586 | 0.667 | 0.71 | info | info |
| pipeline-n3 | knn_qps_ef100 | q/s | 1,930 | 2,011 | 1,802 | 2,005 | rel: >= 1,738 (10% under 1,931, recorded 2,005 scaled by host speed 0.96x (group)) | pass |
| pipeline-n3 | knn_recall_at_10 | ratio | 0.528 | 0.515 | 0.457 | 0.514 | rel: >= 0.504 (2% under 0.514) | pass |
| pipeline-n3 | rss_per_doc | B | 4,170 | 4,005 | 4,408 | 4,180 | rel: <= 4,389 (5% over 4,180) | pass |
| pipeline | acked_docs_per_s | docs/s | 1,565 | 1,853 | 4,099 | 1,629 | info | info |
| pipeline | build_docs_per_s | docs/s | 1,564 | 1,853 | 3,923 | 1,629 | rel: >= 1,411 (10% under 1,568, recorded 1,629 scaled by host speed 0.96x (group))<br>vs_v1_2_2: 0.84x v1.2.2 <= 1.05x | pass<br>pass |
| pipeline | knn_p99_ms_ef100 | ms | 0.593 | 0.501 | 0.674 | 0.68 | info | info |
| pipeline | knn_qps_ef100 | q/s | 2,000 | 2,288 | 1,791 | 2,094 | rel: >= 1,814 (10% under 2,016, recorded 2,094 scaled by host speed 0.96x (group)) | pass |
| pipeline | knn_recall_at_10 | ratio | 0.517 | 0.508 | 0.466 | 0.517 | rel: >= 0.506 (2% under 0.517) | pass |
| pipeline | rss_per_doc | B | 4,165 | 3,984 | 4,549 | 4,128 | rel: <= 4,334 (5% over 4,128) | pass |

## 29-unpipelined-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio1 | get_client_cpus | cpus | 1.38 | 1.44 | - | - | info | info |
| tokio1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | get_per_s | req/s | 107,711 | 111,856 | - | - | vs_v1_2_2: 0.96x v1.2.2 <= 1.05x | pass |
| tokio1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | incr_client_cpus | cpus | 1.35 | 1.41 | - | - | info | info |
| tokio1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | incr_per_s | req/s | 106,162 | 110,479 | - | - | vs_v1_2_2: 0.96x v1.2.2 <= 1.05x | pass |
| tokio1 | incr_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | pttl_client_cpus | cpus | 1.38 | 1.44 | - | - | info | info |
| tokio1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | pttl_per_s | req/s | 109,361 | 112,542 | - | - | vs_v1_2_2: 0.97x v1.2.2 <= 1.05x | pass |
| tokio1 | pttl_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | publish_client_cpus | cpus | 1.37 | 1.44 | - | - | info | info |
| tokio1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | publish_per_s | req/s | 108,462 | 114,672 | - | - | vs_v1_2_2: 0.95x v1.2.2 <= 1.05x | pass |
| tokio1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | set_client_cpus | cpus | 1.35 | 1.41 | - | - | info | info |
| tokio1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | set_per_s | req/s | 105,687 | 109,155 | - | - | vs_v1_2_2: 0.97x v1.2.2 <= 1.05x | pass |
| tokio1 | set_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio2 | get_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | get_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | get_per_s | req/s | 182,414 | 183,142 | - | - | info | info |
| tokio2 | get_server_cpus | cpus | 1.83 | 1.83 | - | - | info | info |
| tokio2 | incr_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | incr_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | incr_per_s | req/s | 183,162 | 183,586 | - | - | info | info |
| tokio2 | incr_server_cpus | cpus | 1.85 | 1.84 | - | - | info | info |
| tokio2 | pttl_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | pttl_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | pttl_per_s | req/s | 184,061 | 185,403 | - | - | info | info |
| tokio2 | pttl_server_cpus | cpus | 1.82 | 1.83 | - | - | info | info |
| tokio2 | publish_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | publish_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | publish_per_s | req/s | 184,851 | 185,355 | - | - | info | info |
| tokio2 | publish_server_cpus | cpus | 1.83 | 1.81 | - | - | info | info |
| tokio2 | set_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | set_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | set_per_s | req/s | 184,388 | 183,634 | - | - | info | info |
| tokio2 | set_server_cpus | cpus | 1.86 | 1.85 | - | - | info | info |
| uring1 | get_client_cpus | cpus | 1.38 | 1.4 | - | - | info | info |
| uring1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | get_per_s | req/s | 140,442 | 142,645 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | incr_client_cpus | cpus | 1.38 | 1.38 | - | - | info | info |
| uring1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | incr_per_s | req/s | 139,629 | 146,071 | - | - | vs_v1_2_2: 0.96x v1.2.2 <= 1.05x | pass |
| uring1 | incr_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | pttl_client_cpus | cpus | 1.39 | 1.41 | - | - | info | info |
| uring1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | pttl_per_s | req/s | 144,097 | 147,235 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring1 | pttl_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | publish_client_cpus | cpus | 1.4 | 1.43 | - | - | info | info |
| uring1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | publish_per_s | req/s | 146,004 | 149,975 | - | - | vs_v1_2_2: 0.97x v1.2.2 <= 1.05x | pass |
| uring1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | set_client_cpus | cpus | 1.35 | 1.4 | - | - | info | info |
| uring1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | set_per_s | req/s | 139,870 | 144,012 | - | - | vs_v1_2_2: 0.97x v1.2.2 <= 1.05x | pass |
| uring1 | set_server_cpus | cpus | 1 | 0.998 | - | - | info | info |
| uring2 | get_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | get_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | get_per_s | req/s | 161,832 | 178,053 | - | - | info | info |
| uring2 | get_server_cpus | cpus | 1.92 | 1.95 | - | - | info | info |
| uring2 | incr_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | incr_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | incr_per_s | req/s | 162,021 | 180,767 | - | - | info | info |
| uring2 | incr_server_cpus | cpus | 1.93 | 1.95 | - | - | info | info |
| uring2 | pttl_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | pttl_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | pttl_per_s | req/s | 163,190 | 181,073 | - | - | info | info |
| uring2 | pttl_server_cpus | cpus | 1.92 | 1.94 | - | - | info | info |
| uring2 | publish_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | publish_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | publish_per_s | req/s | 163,326 | 181,347 | - | - | info | info |
| uring2 | publish_server_cpus | cpus | 1.92 | 1.93 | - | - | info | info |
| uring2 | set_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | set_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | set_per_s | req/s | 161,173 | 178,521 | - | - | info | info |
| uring2 | set_server_cpus | cpus | 1.93 | 1.95 | - | - | info | info |

## 30-script-call-cost

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| scripts | lock_calls_per_s | calls/s | 96,679 | 104,493 | 112,901 | 111,013 | rel: >= 91,502 (10% under 101,668, recorded 111,013 scaled by host speed 0.92x (group)) | pass |
| scripts | lock_cpu_us_per_call | us | 10.37 | 9.58 | 8.86 | 9.01 | rel: <= 10.82 (10% over 9.83, recorded 9.01 scaled by host speed 0.92x (group))<br>vs_v1_2_2: 0.92x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | lock_tag_calls_per_s | calls/s | 93,710 | 100,440 | 115,485 | 106,473 | rel: >= 87,760 (10% under 97,511, recorded 106,473 scaled by host speed 0.92x (group)) | pass |
| scripts | lock_tag_cpu_us_per_call | us | 10.67 | 9.98 | 8.66 | 9.4 | rel: <= 11.29 (10% over 10.27, recorded 9.4 scaled by host speed 0.92x (group))<br>vs_v1_2_2: 0.94x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | return1_calls_per_s | calls/s | 115,970 | 133,146 | 141,880 | 125,187 | rel: >= 103,184 (10% under 114,649, recorded 125,187 scaled by host speed 0.92x (group)) | pass |
| scripts | return1_cpu_us_per_call | us | 8.63 | 7.53 | 7.05 | 8 | rel: <= 9.61 (10% over 8.73, recorded 8 scaled by host speed 0.92x (group))<br>vs_v1_2_2: 0.87x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | return1_tag_calls_per_s | calls/s | 108,231 | 118,524 | 117,369 | 116,000 | rel: >= 95,612 (10% under 106,236, recorded 116,000 scaled by host speed 0.92x (group)) | pass |
| scripts | return1_tag_cpu_us_per_call | us | 9.24 | 8.48 | 8.51 | 8.65 | rel: <= 10.39 (10% over 9.45, recorded 8.65 scaled by host speed 0.92x (group))<br>vs_v1_2_2: 0.92x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | tyk_calls_per_s | calls/s | 59,550 | 70,029 | 71,570 | 79,574 | rel: >= 65,588 (10% under 72,876, recorded 79,574 scaled by host speed 0.92x (group)) | pass |
| scripts | tyk_cpu_us_per_call | us | 16.79 | 14.31 | 13.99 | 12.60 | rel: <= 15.13 (10% over 13.75, recorded 12.60 scaled by host speed 0.92x (group))<br>vs_v1_2_2: 0.85x v1.2.2 <= 0.93x | pass<br>pass |
| scripts | tyk_tag_calls_per_s | calls/s | 56,322 | 63,672 | 71,464 | 74,439 | rel: >= 61,356 (10% under 68,173, recorded 74,439 scaled by host speed 0.92x (group)) | pass |
| scripts | tyk_tag_cpu_us_per_call | us | 17.77 | 15.72 | 13.99 | 13.47 | rel: <= 16.17 (10% over 14.70, recorded 13.47 scaled by host speed 0.92x (group))<br>vs_v1_2_2: 0.88x v1.2.2 <= 0.93x | pass<br>pass |

## 32-default-threads

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| shared | default_threads | threads | 2 | 2 | - | 2 | info | info |
| shared | get_c50_rps_best | req/s | 117,509 | 135,167 | - | 118,506 | info | info |
| shared | get_c50_rps_best_threads | threads | 1 | 1 | - | 1 | info | info |
| shared | get_c50_rps_default | req/s | 101,962 | 121,491 | - | 103,748 | info | info |
| shared | get_c50_rps_default_vs_best | ratio | 0.868 | 0.899 | - | 0.875 | info | info |
| shared | pubsub_lost | messages | 0 | 0 | - | 0 | bound: == 0 | pass |
| shared | pubsub_per_s_best | msg/s | 1,310,806 | 1,538,750 | - | 1,441,490 | info | info |
| shared | pubsub_per_s_best_threads | threads | 2 | 2 | - | 2 | info | info |
| shared | pubsub_per_s_default | msg/s | 1,339,178 | 1,529,541 | - | 1,513,947 | info | info |
| shared | pubsub_per_s_default_vs_best | ratio | 1.02 | 0.994 | - | 1.05 | info | info |
| shared | set_p16_rps_best | req/s | 1,243,935 | 1,325,766 | - | 1,078,546 | info | info |
| shared | set_p16_rps_best_threads | threads | 2 | 2 | - | 1 | info | info |
| shared | set_p16_rps_default | req/s | 1,243,292 | 1,359,835 | - | 1,298,379 | info | info |
| shared | set_p16_rps_default_vs_best | ratio | 1 | 1.03 | - | 1.2 | info | info |
| shared | xadd5_rps_best | req/s | 397,443 | 621,163 | - | 597,641 | info | info |
| shared | xadd5_rps_best_threads | threads | 1 | 1 | - | 1 | info | info |
| shared | xadd5_rps_default | req/s | 310,747 | 539,959 | - | 559,162 | info | info |
| shared | xadd5_rps_default_vs_best | ratio | 0.782 | 0.869 | - | 0.936 | info | info |

## 33-ft-aggregate-groupby

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| docs2m | avg_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | avg_ms | ms | 3,630 | 1,047 | - | 1,033 | rel: <= 1,134 (10% over 1,031, recorded 1,033 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 3.47x >= 2.08x (60% of recorded 3.47x) | pass<br>pass |
| docs2m | bytes_per_doc | B | 1,366 | 614.1 | - | 640.9 | info | info |
| docs2m | count_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | count_ms | ms | 3,204 | 913.0 | - | 913.2 | rel: <= 1,003 (10% over 912.0, recorded 913.2 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 3.51x >= 2.09x (60% of recorded 3.48x) | pass<br>pass |
| docs2m | filtered_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | filtered_ms | ms | 1,173 | 338.7 | - | 358.1 | rel: <= 393.4 (10% over 357.6, recorded 358.1 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 3.46x >= 1.99x (60% of recorded 3.31x) | pass<br>pass |
| docs2m | load_s | s | 33.22 | 32.44 | - | 31.57 | info | info |
| docs2m | postings_ids_mib | MiB | 188.9 | 146.1 | - | 122.4 | info | info |
| docs2m | postings_numeric_mib | MiB | 94.04 | 94.04 | - | 94.04 | info | info |
| docs2m | postings_tag_mib | MiB | 282.5 | 214.6 | - | 198.6 | info | info |
| docs2m | rss_loaded_mib | MiB | 3,285 | 1,369 | - | 1,488 | rel: <= 1,563 (5% over 1,488)<br>ratio: gain over v1.2.2 2.40x >= 1.31x (60% of recorded 2.18x) | pass<br>pass |
| docs2m | rss_peak_load_mib | MiB | 3,336 | 1,428 | - | 1,509 | info | info |
| docs2m | rss_peak_mib | MiB | 4,837 | 1,452 | - | 1,543 | rel: <= 1,697 (10% over 1,543)<br>ratio: gain over v1.2.2 3.33x >= 1.86x (60% of recorded 3.10x) | pass<br>pass |
| docs2m | text_docs_mib | MiB | 54.89 | 54.89 | - | 54.89 | info | info |
| docs2m | text_postings_mib | MiB | 335.9 | 0.25 | - | 0.25 | info | info |
| docs2m | text_terms_mib | MiB | 125.8 | 173.8 | - | 157.8 | info | info |
| docs2m | used_memory_mib | MiB | 2,607 | 1,173 | - | 1,224 | rel: <= 1,285 (5% over 1,224)<br>ratio: gain over v1.2.2 2.22x >= 1.28x (60% of recorded 2.13x) | pass<br>pass |

## 35-tokio-pipelined-reads

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | set_1k_p16_per_s | req/s | 286,336 | 591,518 | - | 587,037 | rel: >= 525,981 (10% under 584,423, recorded 587,037 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 2.07x >= 1.22x (60% of recorded 2.04x) | pass<br>pass |
| tokio | set_4k_p32_per_s | req/s | 94,754 | 250,244 | - | 235,149 | rel: >= 210,692 (10% under 234,102, recorded 235,149 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 2.64x >= 1.47x (60% of recorded 2.44x) | pass<br>pass |
| tokio | small_rcvbuf_pipeline_ok | flag | 0 | 1 | - | 1 | bound: >= 1 | pass |
| tokio | small_rcvbuf_pipeline_s | s | 20.02 | 0.131 | - | 0.133 | info | info |

## 37-zrandmember-by-count

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | c1000_srv_us | us | 417.2 | 116.2 | 456.4 | 86.93 | rel: <= 180.1 (100% over 90.06, +3, recorded 86.93 scaled by host speed 0.97x (group))<br>vs_redis: 0.25x Redis <= 3x | pass<br>pass |
| n100k | c1000_us | us | 1,271 | 910.0 | 1,260 | 788.9 | rel: <= 1,226 (50% over 817.3, +20, recorded 788.9 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 1.40x >= 0.84x (60% of recorded 1.40x) | pass<br>pass |
| n100k | c1000_ws_srv_us | us | 594.9 | 141.7 | 497.8 | 131.9 | rel: <= 273.3 (100% over 136.7, +3, recorded 131.9 scaled by host speed 0.97x (group))<br>vs_redis: 0.28x Redis <= 3x | pass<br>pass |
| n100k | c1000_ws_us | us | 2,198 | 1,684 | 2,048 | 1,469 | rel: <= 2,284 (50% over 1,522, +20, recorded 1,469 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 1.30x >= 0.79x (60% of recorded 1.32x) | pass<br>pass |
| n100k | c10_srv_us | us | 264.5 | 1.85 | 10.40 | 1.29 | rel: <= 4.33 (100% over 1.33, +3, recorded 1.29 scaled by host speed 0.97x (group))<br>vs_redis: 0.18x Redis <= 3x | pass<br>pass |
| n100k | c10_us | us | 360.0 | 58.33 | 87.20 | 56.75 | rel: <= 88.19 (50% over 58.79, +20, recorded 56.75 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 6.17x >= 3.51x (60% of recorded 5.84x) | pass<br>pass |
| n100k | c10_ws_srv_us | us | 264.0 | 2.1 | 6.13 | 2.03 | rel: <= 5.1 (100% over 2.1, +3, recorded 2.03 scaled by host speed 0.97x (group))<br>vs_redis: 0.34x Redis <= 3x | pass<br>pass |
| n100k | c10_ws_us | us | 356.1 | 67.77 | 70.90 | 64.86 | rel: <= 100.8 (50% over 67.19, +20, recorded 64.86 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 5.25x >= 3.14x (60% of recorded 5.23x) | pass<br>pass |
| n100k | c1_srv_us | us | 264.0 | 0.24 | 0.897 | 0.487 | rel: <= 3.5 (100% over 0.504, +3, recorded 0.487 scaled by host speed 0.97x (group)) | pass |
| n100k | c1_us | us | 371.5 | 55.06 | 50.13 | 49.31 | rel: <= 76.63 (50% over 51.08, +20, recorded 49.31 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 6.75x >= 3.91x (60% of recorded 6.52x) | pass<br>pass |
| n100k | c1_ws_srv_us | us | 256.6 | 0.283 | 0.99 | 1 | rel: <= 4.04 (100% over 1.04, +3, recorded 1 scaled by host speed 0.97x (group)) | pass |
| n100k | c1_ws_us | us | 321.6 | 52.58 | 53.16 | 56.31 | rel: <= 87.50 (50% over 58.33, +20, recorded 56.31 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 6.12x >= 3.45x (60% of recorded 5.75x) | pass<br>pass |
| n100k | m1000_srv_us | us | 387.2 | 107.2 | 346.4 | 128.4 | rel: <= 266.0 (100% over 133.0, +3, recorded 128.4 scaled by host speed 0.97x (group))<br>vs_redis: 0.31x Redis <= 3x | pass<br>pass |
| n100k | m1000_us | us | 1,264 | 924.5 | 1,165 | 833.2 | rel: <= 1,295 (50% over 863.2, +20, recorded 833.2 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 1.37x >= 0.76x (60% of recorded 1.27x) | pass<br>pass |
| n100k | m1000_ws_srv_us | us | 515.3 | 187.4 | 393.1 | 207.8 | rel: <= 430.5 (100% over 215.3, +3, recorded 207.8 scaled by host speed 0.97x (group))<br>vs_redis: 0.48x Redis <= 3x | pass<br>pass |
| n100k | m1000_ws_us | us | 2,085 | 1,758 | 1,966 | 1,547 | rel: <= 2,404 (50% over 1,603, +20, recorded 1,547 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 1.19x >= 0.73x (60% of recorded 1.21x) | pass<br>pass |
| n100k | m10_srv_us | us | 238.3 | 2.02 | 4.52 | 2.33 | rel: <= 5.42 (100% over 2.42, +3, recorded 2.33 scaled by host speed 0.97x (group))<br>vs_redis: 0.45x Redis <= 3x | pass<br>pass |
| n100k | m10_us | us | 357.8 | 60.93 | 61.31 | 60.31 | rel: <= 93.72 (50% over 62.48, +20, recorded 60.31 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 5.87x >= 3.01x (60% of recorded 5.02x) | pass<br>pass |
| n100k | m10_ws_srv_us | us | 240.7 | 2.43 | 5.15 | 2.84 | rel: <= 5.94 (100% over 2.94, +3, recorded 2.84 scaled by host speed 0.97x (group))<br>vs_redis: 0.47x Redis <= 3x | pass<br>pass |
| n100k | m10_ws_us | us | 369.2 | 69.36 | 70.78 | 68.73 | rel: <= 106.8 (50% over 71.20, +20, recorded 68.73 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 5.32x >= 2.68x (60% of recorded 4.47x) | pass<br>pass |
| n100k | none_srv_us | us | 234.3 | 0.0667 | 1.35 | 0.06 | rel: <= 3.06 (100% over 0.0622, +3, recorded 0.06 scaled by host speed 0.97x (group)) | pass |
| n100k | none_us | us | 339.7 | 47.32 | 46.97 | 46.79 | rel: <= 72.71 (50% over 48.48, +20, recorded 46.79 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 7.18x >= 3.70x (60% of recorded 6.16x) | pass<br>pass |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n1k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1k | c1000_srv_us | us | 70.50 | 16.39 | 47.52 | 14.76 | rel: <= 31.94 (100% over 15.97, +3, recorded 14.76 scaled by host speed 0.92x (group)) | pass |
| n1k | c1000_us | us | 888.4 | 812.1 | 841.1 | 700.2 | rel: <= 1,137 (50% over 757.8, +20, recorded 700.2 scaled by host speed 0.92x (group)) | pass |
| n1k | c1000_ws_srv_us | us | 154.0 | 31.70 | 71.63 | 26.08 | rel: <= 56.46 (100% over 28.23, +3, recorded 26.08 scaled by host speed 0.92x (group)) | pass |
| n1k | c1000_ws_us | us | 1,715 | 1,585 | 1,615 | 1,338 | rel: <= 2,172 (50% over 1,448, +20, recorded 1,338 scaled by host speed 0.92x (group)) | pass |
| n1k | c10_srv_us | us | 3.07 | 1.06 | 4.33 | 1.01 | rel: <= 4.1 (100% over 1.1, +3, recorded 1.01 scaled by host speed 0.92x (group)) | pass |
| n1k | c10_us | us | 61.59 | 59.70 | 76.64 | 55.14 | rel: <= 89.51 (50% over 59.68, +20, recorded 55.14 scaled by host speed 0.92x (group)) | pass |
| n1k | c10_ws_srv_us | us | 4.15 | 1.14 | 3.85 | 1.14 | rel: <= 4.23 (100% over 1.23, +3, recorded 1.14 scaled by host speed 0.92x (group)) | pass |
| n1k | c10_ws_us | us | 71.83 | 69.88 | 71.48 | 62.99 | rel: <= 102.3 (50% over 68.18, +20, recorded 62.99 scaled by host speed 0.92x (group)) | pass |
| n1k | c1_srv_us | us | 3.53 | 0.021 | 1.3 | 0.09 | rel: <= 3.13 (100% over 0.133, +3, recorded 0.09 scaled by host speed 0.68x (own-slower)) | pass |
| n1k | c1_us | us | 65.32 | 51.25 | 65.96 | 48.83 | rel: <= 79.28 (50% over 52.85, +20, recorded 48.83 scaled by host speed 0.92x (group)) | pass |
| n1k | c1_ws_srv_us | us | 3.2 | 0.082 | 1.45 | 0.171 | rel: <= 3.19 (100% over 0.185, +3, recorded 0.171 scaled by host speed 0.92x (group)) | pass |
| n1k | c1_ws_us | us | 58.46 | 55.06 | 68.37 | 50.56 | rel: <= 82.09 (50% over 54.72, +20, recorded 50.56 scaled by host speed 0.92x (group)) | pass |
| n1k | m1000_srv_us | us | 64.23 | 63.98 | 153.4 | 66.41 | rel: <= 143.8 (100% over 71.88, +3, recorded 66.41 scaled by host speed 0.92x (group)) | pass |
| n1k | m1000_us | us | 913.6 | 888.5 | 967.0 | 743.9 | rel: <= 1,208 (50% over 805.1, +20, recorded 743.9 scaled by host speed 0.92x (group)) | pass |
| n1k | m1000_ws_srv_us | us | 155.4 | 69.61 | 179.9 | 78.68 | rel: <= 170.3 (100% over 85.16, +3, recorded 78.68 scaled by host speed 0.92x (group)) | pass |
| n1k | m1000_ws_us | us | 1,758 | 1,640 | 1,743 | 1,390 | rel: <= 2,257 (50% over 1,505, +20, recorded 1,390 scaled by host speed 0.92x (group)) | pass |
| n1k | m10_srv_us | us | 5.08 | 1.68 | 2.83 | 0.985 | rel: <= 4.6 (100% over 1.6, +3, recorded 0.985 scaled by host speed 0.62x (own-slower)) | pass |
| n1k | m10_us | us | 81.45 | 76.76 | 74.70 | 55.36 | rel: <= 89.87 (50% over 59.91, +20, recorded 55.36 scaled by host speed 0.92x (group)) | pass |
| n1k | m10_ws_srv_us | us | 4.13 | 2.05 | 2.49 | 1.01 | rel: <= 4.1 (100% over 1.1, +3, recorded 1.01 scaled by host speed 0.92x (group)) | pass |
| n1k | m10_ws_us | us | 72.05 | 86.57 | 71.31 | 62.61 | rel: <= 101.7 (50% over 67.77, +20, recorded 62.61 scaled by host speed 0.92x (group)) | pass |
| n1k | none_srv_us | us | 2.04 | 0.008 | 0.474 | 0.011 | rel: <= 3.01 (100% over 0.0119, +3, recorded 0.011 scaled by host speed 0.92x (group)) | pass |
| n1k | none_us | us | 59.78 | 50.02 | 49.36 | 47.30 | rel: <= 76.80 (50% over 51.20, +20, recorded 47.30 scaled by host speed 0.92x (group)) | pass |
| n1k | zcard | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | c1000_srv_us | us | 6,678 | 165.7 | 663.2 | 158.9 | rel: <= 375.8 (100% over 187.9, +3, recorded 158.9 scaled by host speed 0.85x (group))<br>vs_redis: 0.25x Redis <= 3x | pass<br>pass |
| n1m | c1000_us | us | 7,559 | 961.4 | 1,523 | 858.4 | rel: <= 1,522 (50% over 1,015, +20, recorded 858.4 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 7.86x >= 4.50x (60% of recorded 7.50x) | pass<br>pass |
| n1m | c1000_ws_srv_us | us | 6,957 | 180.2 | 706.2 | 215.7 | rel: <= 510.0 (100% over 255.0, +3, recorded 215.7 scaled by host speed 0.85x (group))<br>vs_redis: 0.26x Redis <= 3x | pass<br>pass |
| n1m | c1000_ws_us | us | 8,588 | 1,720 | 2,289 | 1,548 | rel: <= 2,745 (50% over 1,830, +20, recorded 1,548 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 4.99x >= 3.22x (60% of recorded 5.37x) | pass<br>pass |
| n1m | c10_srv_us | us | 6,381 | 2.08 | 8 | 3.18 | rel: <= 7.52 (100% over 3.76, +3, recorded 3.18 scaled by host speed 0.85x (group))<br>vs_redis: 0.26x Redis <= 3x | pass<br>pass |
| n1m | c10_us | us | 6,604 | 59.48 | 64.56 | 66.32 | rel: <= 117.6 (50% over 78.40, +20, recorded 66.32 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 111.03x >= 48.90x (60% of recorded 81.50x) | pass<br>pass |
| n1m | c10_ws_srv_us | us | 6,368 | 2.31 | 8.15 | 3.94 | rel: <= 9.32 (100% over 4.66, +3, recorded 3.94 scaled by host speed 0.85x (group))<br>vs_redis: 0.28x Redis <= 3x | pass<br>pass |
| n1m | c10_ws_us | us | 6,599 | 68.07 | 74.18 | 73.77 | rel: <= 130.8 (50% over 87.21, +20, recorded 73.77 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 96.95x >= 46.62x (60% of recorded 77.70x) | pass<br>pass |
| n1m | c1_srv_us | us | 6,319 | 0.34 | 1.08 | 1.11 | rel: <= 4.31 (100% over 1.31, +3, recorded 1.11 scaled by host speed 0.85x (group)) | pass |
| n1m | c1_us | us | 6,460 | 50.42 | 50.40 | 56.75 | rel: <= 100.6 (50% over 67.09, +20, recorded 56.75 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 128.11x >= 55.26x (60% of recorded 92.10x) | pass<br>pass |
| n1m | c1_ws_srv_us | us | 6,295 | 0.407 | 1.2 | 1.43 | rel: <= 4.69 (100% over 1.69, +3, recorded 1.43 scaled by host speed 0.85x (group)) | pass |
| n1m | c1_ws_us | us | 6,429 | 52.59 | 52.71 | 61.75 | rel: <= 109.5 (50% over 73.00, +20, recorded 61.75 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 122.27x >= 52.69x (60% of recorded 87.81x) | pass<br>pass |
| n1m | m1000_srv_us | us | 5,799 | 166.1 | 548.3 | 242.6 | rel: <= 573.6 (100% over 286.8, +3, recorded 242.6 scaled by host speed 0.85x (group))<br>vs_redis: 0.30x Redis <= 3x | pass<br>pass |
| n1m | m1000_us | us | 6,695 | 989.7 | 1,413 | 943.7 | rel: <= 1,673 (50% over 1,116, +20, recorded 943.7 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 6.76x >= 3.71x (60% of recorded 6.18x) | pass<br>pass |
| n1m | m1000_ws_srv_us | us | 6,303 | 246.8 | 576.2 | 327.5 | rel: <= 774.4 (100% over 387.2, +3, recorded 327.5 scaled by host speed 0.85x (group))<br>vs_redis: 0.43x Redis <= 3x | pass<br>pass |
| n1m | m1000_ws_us | us | 7,979 | 1,844 | 2,174 | 1,640 | rel: <= 2,908 (50% over 1,939, +20, recorded 1,640 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 4.33x >= 2.60x (60% of recorded 4.34x) | pass<br>pass |
| n1m | m10_srv_us | us | 5,412 | 2.28 | 7.77 | 3.15 | rel: <= 7.44 (100% over 3.72, +3, recorded 3.15 scaled by host speed 0.85x (group))<br>vs_redis: 0.29x Redis <= 3x | pass<br>pass |
| n1m | m10_us | us | 5,549 | 59.81 | 80.13 | 58.31 | rel: <= 103.4 (50% over 68.94, +20, recorded 58.31 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 92.77x >= 47.87x (60% of recorded 79.78x) | pass<br>pass |
| n1m | m10_ws_srv_us | us | 5,530 | 2.7 | 8.23 | 5.7 | rel: <= 13.48 (100% over 6.74, +3, recorded 5.7 scaled by host speed 0.85x (group))<br>vs_redis: 0.33x Redis <= 3x | pass<br>pass |
| n1m | m10_ws_us | us | 5,686 | 68.58 | 89.30 | 83.89 | rel: <= 148.8 (50% over 99.18, +20, recorded 83.89 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 82.92x >= 31.93x (60% of recorded 53.22x) | pass<br>pass |
| n1m | none_srv_us | us | 5,527 | 0.107 | 0.947 | 1.02 | rel: <= 4.21 (100% over 1.21, +3, recorded 1.02 scaled by host speed 0.85x (group)) | pass |
| n1m | none_us | us | 5,730 | 47.69 | 47.45 | 54.67 | rel: <= 96.96 (50% over 64.64, +20, recorded 54.67 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 120.15x >= 51.78x (60% of recorded 86.30x) | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |

## 45-json-embedding-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| flat | bytes_per_doc | B | 118,385 | 13,686 | 27,651 | 13,540 | rel: <= 14,217 (5% over 13,540)<br>ratio: gain over v1.2.2 8.65x >= 5.25x (60% of recorded 8.74x)<br>vs_redis: 0.49x Redis <= 1x | pass<br>pass<br>pass |
| flat | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| flat | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| flat | knn_hits | docs | 10.00 | 10.00 | 10.00 | 10.00 | bound: == 10.00 | pass |
| flat | load_s | s | 4.57 | 4.28 | 4.45 | 4.56 | info | info |
| flat | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| flat | peak_per_doc | B | 118,386 | 13,692 | 27,668 | 13,542 | info | info |
| flat | rss_per_doc | B | 118,964 | 14,232 | 23,562 | 14,103 | info | info |
| hnsw | bytes_per_doc | B | 118,799 | 13,993 | 27,967 | 13,954 | rel: <= 14,652 (5% over 13,954)<br>ratio: gain over v1.2.2 8.49x >= 5.11x (60% of recorded 8.51x)<br>vs_redis: 0.50x Redis <= 1x | pass<br>pass<br>pass |
| hnsw | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| hnsw | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| hnsw | knn_hits | docs | 10.00 | 10.00 | 10.00 | 10.00 | bound: == 10.00 | pass |
| hnsw | load_s | s | 9.33 | 8.72 | 6.17 | 8.36 | info | info |
| hnsw | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| hnsw | peak_per_doc | B | 118,801 | 13,999 | 29,491 | 13,956 | info | info |
| hnsw | rss_per_doc | B | 119,407 | 14,560 | 24,483 | 14,502 | info | info |
| plain | bytes_per_doc | B | 111,651 | 6,994 | 19,779 | 6,993 | rel: <= 7,343 (5% over 6,993)<br>ratio: gain over v1.2.2 15.96x >= 9.58x (60% of recorded 15.97x)<br>vs_redis: 0.35x Redis <= 1x | pass<br>pass<br>pass |
| plain | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| plain | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| plain | load_s | s | 4.48 | 4.21 | 4.32 | 4.28 | info | info |
| plain | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| plain | number_forms_kept |  | 0 | 1 | 0 | 1 | bound: == 1 | pass |
| plain | peak_per_doc | B | 111,658 | 7,000 | 19,792 | 6,993 | info | info |
| plain | rss_per_doc | B | 112,053 | 7,401 | 16,563 | 7,417 | info | info |

## 47-bgsave-collections

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| hash | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| hash | bgsave_s | s | 4.76 | 4.3 | 4.03 | 4.69 | info | info |
| hash | cgroup_growth_mib | MiB | 1,311 | 653.5 | 491.6 | 656.7 | info | info |
| hash | dirty_peak_mib | MiB | 601.4 | 610.4 | 4.45 | 628.1 | info | info |
| hash | dump_mib | MiB | 641.2 | 641.2 | 549.6 | 641.2 | info | info |
| hash | growth_mib | MiB | 641.8 | 2.78 | 478.1 | 2.5 | bound: <= 128.0<br>rel: <= 18.50 (25% over 2.5, +16) | pass<br>pass |
| hash | idle_mib | MiB | 2,223 | 958.4 | 862.9 | 959.0 | rel: <= 1,007 (5% over 959.0) | pass |
| hash | peak_mib | MiB | 2,864 | 961.1 | 1,341 | 961.5 | info | info |
| hash | peak_x_idle | x | 1.29 | 1 | 1.55 | 1 | rel: <= 1.05 (5% over 1) | pass |
| hash | worst_write_ms | ms | 426.4 | 488.0 | 17.82 | 511.1 | rel: <= 766.7 (50% over 511.1, +10)<br>vs_v1_2_2: 1.14x v1.2.2 <= 1.3x | pass<br>pass |
| hash | writes | commands | 426,800 | 414,080 | 334,120 | 495,000 | info | info |
| zset | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| zset | bgsave_s | s | 3.55 | 3.32 | 3.5 | 3.28 | info | info |
| zset | cgroup_growth_mib | MiB | 941.0 | 466.9 | 361.8 | 468.3 | info | info |
| zset | dirty_peak_mib | MiB | 386.2 | 441.6 | 4.54 | 434.2 | info | info |
| zset | dump_mib | MiB | 458.1 | 458.1 | 412.2 | 458.1 | info | info |
| zset | growth_mib | MiB | 460.5 | 16.99 | 342.4 | 11.74 | bound: <= 128.0<br>rel: <= 27.74 (25% over 11.74, +16) | pass<br>pass |
| zset | idle_mib | MiB | 2,004 | 1,161 | 1,234 | 1,426 | rel: <= 1,498 (5% over 1,426) | pass |
| zset | peak_mib | MiB | 2,464 | 1,178 | 1,577 | 1,438 | info | info |
| zset | peak_x_idle | x | 1.23 | 1.01 | 1.28 | 1.01 | rel: <= 1.06 (5% over 1.01) | pass |
| zset | worst_write_ms | ms | 375.2 | 290.4 | 27.95 | 357.6 | rel: <= 536.4 (50% over 357.6, +10)<br>vs_v1_2_2: 0.77x v1.2.2 <= 1.3x | pass<br>pass |
| zset | writes | commands | 214,400 | 317,040 | 299,920 | 330,960 | info | info |

## 48-zset-rank-range

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | zadd_new_srv_us | us | 1.13 | 1.44 | 2.02 | 2.21 | info | info |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcard_after | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcount_srv_us | us | 60.20 | 2.03 | 1.42 | 0.857 | info | info |
| n100k | zcount_us | us | 113.9 | 68.55 | 50.86 | 49.94 | vs_v1_2_2: 0.60x v1.2.2 <= 1x | pass |
| n100k | zincrby_move_srv_us | us | 1.19 | 1.13 | 1.47 | 3.09 | info | info |
| n100k | zrange_deep_srv_us | us | 150.4 | 2.03 | 1.97 | 0.81 | info | info |
| n100k | zrange_deep_us | us | 243.9 | 80.38 | 69.36 | 60.88 | vs_v1_2_2: 0.33x v1.2.2 <= 1x | pass |
| n100k | zrangebyscore_10_srv_us | us | 2.01 | 2.13 | 1.5 | 1.1 | info | info |
| n100k | zrangebyscore_10_us | us | 65.57 | 76.57 | 64.41 | 67.34 | info | info |
| n100k | zrangebyscore_off_srv_us | us | 794.2 | 2.16 | 1.93 | 1.01 | info | info |
| n100k | zrangebyscore_off_us | us | 925.0 | 84.03 | 68.22 | 65.95 | vs_v1_2_2: 0.09x v1.2.2 <= 0.333333x | pass |
| n100k | zrank_srv_us | us | 134.4 | 1.05 | 1.43 | 0.29 | info | info |
| n100k | zrank_us | us | 194.1 | 61.25 | 51.78 | 48.60 | vs_v1_2_2: 0.32x v1.2.2 <= 1x | pass |
| n100k | zrem_srv_us | us | 0.429 | 0.805 | 0.631 | 2.05 | info | info |
| n100k | zrevrank_srv_us | us | 134.5 | 1.24 | 1.91 | 0.12 | info | info |
| n100k | zrevrank_us | us | 214.0 | 67.36 | 58.29 | 50.51 | vs_v1_2_2: 0.31x v1.2.2 <= 1x | pass |
| n1k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1k | zadd_new_srv_us | us | 1.66 | 2.24 | 0.814 | 2.17 | info | info |
| n1k | zcard | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1k | zcard_after | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1k | zcount_srv_us | us | 1.73 | 1.08 | 1.08 | 0.026 | info | info |
| n1k | zcount_us | us | 56.61 | 67.46 | 64.81 | 49.62 | info | info |
| n1k | zincrby_move_srv_us | us | 1.04 | 1.02 | 0.774 | 1.05 | info | info |
| n1k | zrange_deep_srv_us | us | 2.04 | 0.043 | 1.34 | 1.35 | info | info |
| n1k | zrange_deep_us | us | 62.80 | 61.69 | 74.38 | 71.39 | info | info |
| n1k | zrangebyscore_10_srv_us | us | 2.73 | 1.01 | 2.16 | 2.15 | info | info |
| n1k | zrangebyscore_10_us | us | 81.14 | 64.98 | 81.63 | 83.41 | info | info |
| n1k | zrangebyscore_off_srv_us | us | 8.41 | 0.962 | 1.4 | 1.01 | info | info |
| n1k | zrangebyscore_off_us | us | 72.06 | 64.53 | 67.15 | 63.55 | info | info |
| n1k | zrank_srv_us | us | 1.07 | 0.466 | 1.01 | 0.008 | info | info |
| n1k | zrank_us | us | 51.27 | 57.68 | 64.24 | 49.93 | info | info |
| n1k | zrem_srv_us | us | 1.47 | 0.722 | 0.515 | 0.388 | info | info |
| n1k | zrevrank_srv_us | us | 1.03 | 0.094 | 1.02 | 0.007 | info | info |
| n1k | zrevrank_us | us | 50.81 | 51.04 | 64.41 | 51.97 | info | info |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | zadd_new_srv_us | us | 1.71 | 4.05 | 2.85 | 3.51 | info | info |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcard_after | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcount_srv_us | us | 922.4 | 0.79 | 1.25 | 2.18 | info | info |
| n1m | zcount_us | us | 1,034 | 49.82 | 49.79 | 67.40 | vs_v1_2_2: 0.05x v1.2.2 <= 0.333333x | pass |
| n1m | zincrby_move_srv_us | us | 1.74 | 1.57 | 2.69 | 2.82 | info | info |
| n1m | zrange_deep_srv_us | us | 2,640 | 0.9 | 1.06 | 2.02 | info | info |
| n1m | zrange_deep_us | us | 2,774 | 61.22 | 59.39 | 78.54 | vs_v1_2_2: 0.02x v1.2.2 <= 0.142857x | pass |
| n1m | zrangebyscore_10_srv_us | us | 7.6 | 1.01 | 1.59 | 2.96 | info | info |
| n1m | zrangebyscore_10_us | us | 86.84 | 64.00 | 66.45 | 82.85 | info | info |
| n1m | zrangebyscore_off_srv_us | us | 10,951 | 1 | 1.54 | 2.57 | info | info |
| n1m | zrangebyscore_off_us | us | 11,174 | 65.18 | 63.49 | 82.43 | vs_v1_2_2: 0.01x v1.2.2 <= 0.025x | pass |
| n1m | zrank_srv_us | us | 1,775 | 1.23 | 0.99 | 1.69 | info | info |
| n1m | zrank_us | us | 1,893 | 66.75 | 48.49 | 67.05 | vs_v1_2_2: 0.04x v1.2.2 <= 0.142857x | pass |
| n1m | zrem_srv_us | us | 1.02 | 1.37 | 1.38 | 0.958 | info | info |
| n1m | zrevrank_srv_us | us | 1,977 | 0.87 | 0.81 | 1.24 | info | info |
| n1m | zrevrank_us | us | 2,100 | 53.11 | 47.75 | 66.17 | vs_v1_2_2: 0.03x v1.2.2 <= 0.142857x | pass |

## 52-small-lists-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| load-batch | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| load-batch | push_s | s | 1.62 | 1.59 | 1.6 | 2.21 | info | info |
| load-batch | rss_per_element | B | 64.52 | 13.56 | 14.36 | 13.51 | rel: <= 14.86 (10% over 13.51, +1)<br>vs_redis: 0.94x Redis <= 1.5x<br>vs_v1_2_2: 0.21x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load-batch | usage_one | B | 3,144 | 3,974 | 3,641 | 3,974 | info | info |
| load-batch | used_per_element | B | 48.40 | 13.25 | 13.85 | 13.25 | rel: <= 14.25 (5% over 13.25, +1)<br>vs_redis: 0.96x Redis <= 1.3x<br>vs_v1_2_2: 0.27x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| load | push_s | s | 4.72 | 4.9 | 5.01 | 8.7 | info | info |
| load | rss_per_element | B | 76.13 | 14.08 | 14.34 | 14.07 | rel: <= 15.48 (10% over 14.07, +1)<br>vs_redis: 0.98x Redis <= 1.5x<br>vs_v1_2_2: 0.19x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load | usage_one | B | 3,144 | 4,134 | 3,641 | 4,134 | info | info |
| load | used_per_element | B | 59.70 | 13.78 | 13.85 | 13.78 | rel: <= 14.78 (5% over 13.78, +1)<br>vs_redis: 1.00x Redis <= 1.3x<br>vs_v1_2_2: 0.23x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size32 | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| size32 | push_s | s | 1.82 | 1.77 | 1.91 | 1.98 | info | info |
| size32 | rss_per_element | B | 80.54 | 35.66 | 35.57 | 35.63 | rel: <= 39.20 (10% over 35.63, +1)<br>vs_redis: 1.00x Redis <= 1.5x<br>vs_v1_2_2: 0.44x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size32 | usage_one | B | 9,744 | 10,566 | 10,376 | 10,566 | info | info |
| size32 | used_per_element | B | 64.40 | 35.22 | 34.76 | 35.22 | rel: <= 36.98 (5% over 35.22, +1)<br>vs_redis: 1.01x Redis <= 1.3x<br>vs_v1_2_2: 0.55x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size64 | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| size64 | push_s | s | 2.04 | 1.93 | 2.19 | 2.59 | info | info |
| size64 | rss_per_element | B | 112.6 | 69.68 | 70.62 | 69.63 | rel: <= 76.59 (10% over 69.63, +1)<br>vs_redis: 0.99x Redis <= 1.5x<br>vs_v1_2_2: 0.62x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size64 | usage_one | B | 19,344 | 20,198 | 20,323 | 20,198 | info | info |
| size64 | used_per_element | B | 96.40 | 67.33 | 69.03 | 67.33 | rel: <= 70.70 (5% over 67.33, +1)<br>vs_redis: 0.98x Redis <= 1.3x<br>vs_v1_2_2: 0.70x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| timeline | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| timeline | push_s | s | 51.85 | 45.30 | 54.29 | 46.84 | info | info |
| timeline | rss_per_element | B | 96.61 | 16.66 | 14.37 | 16.72 | rel: <= 18.40 (10% over 16.72, +1)<br>vs_redis: 1.16x Redis <= 1.4x<br>vs_v1_2_2: 0.17x v1.2.2 <= 0.5x | pass<br>pass<br>pass |
| timeline | usage_one | B | 3,144 | 4,134 | 3,641 | 4,134 | info | info |
| timeline | used_per_element | B | 64.40 | 13.79 | 13.87 | 13.79 | rel: <= 14.79 (5% over 13.79, +1)<br>vs_redis: 0.99x Redis <= 1.3x<br>vs_v1_2_2: 0.21x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| tiny | list_len | elements | 30.00 | 30.00 | 30.00 | 30.00 | bound: == 30.00 | pass |
| tiny | push_s | s | 0.461 | 0.447 | 0.454 | 0.832 | info | info |
| tiny | rss_per_element | B | 71.75 | 18.25 | 15.06 | 18.19 | info | info |
| tiny | usage_one | B | 444.0 | 518.0 | 401.0 | 518.0 | info | info |
| tiny | used_per_element | B | 53.03 | 17.31 | 14.80 | 17.30 | rel: <= 18.30 (5% over 17.30, +1)<br>vs_redis: 1.17x Redis <= 1.3x<br>vs_v1_2_2: 0.33x v1.2.2 <= 0.8x | pass<br>pass<br>pass |

## 53-large-string-writes

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| s64m | append_1k_srv_us | us | 38,120 | 0.578 | 1.62 | 1.09 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | append_1k_strlen | bytes | 67,142,656 | 73,255,936 | 73,255,936 | 73,255,936 | bound: == 73,255,936 | pass |
| s64m | append_1k_us | us | 38,381 | 49.17 | 58.68 | 56.95 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 0.84x Redis <= 2x | pass<br>pass |
| s64m | append_3b_srv_us | us | 38,160 | 0.022 | 0.287 | 0.048 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | append_3b_strlen | bytes | 67,108,963 | 67,126,873 | 67,126,873 | 67,126,873 | bound: == 67,126,873 | pass |
| s64m | append_3b_us | us | 38,388 | 48.44 | 49.82 | 48.98 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 0.97x Redis <= 2x | pass<br>pass |
| s64m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| s64m | bitfield_get_srv_us | us | 76,820 | 0.103 | 0.395 | 0.759 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | bitfield_get_us | us | 77,093 | 53.60 | 52.30 | 56.01 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.02x Redis <= 2x | pass<br>pass |
| s64m | setbit_change_srv_us | us | 76,858 | 1.01 | 0.309 | 1.77 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setbit_change_us | us | 77,097 | 51.47 | 49.62 | 55.04 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.04x Redis <= 2x | pass<br>pass |
| s64m | setbit_noop_srv_us | us | 38,588 | 0.304 | 0.265 | 0.206 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setbit_noop_us | us | 38,810 | 52.59 | 49.30 | 51.28 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.07x Redis <= 2x | pass<br>pass |
| s64m | setrange_gap_srv_us | us | 76,701 | 2.76 | 0.864 | 0.677 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setrange_gap_strlen | bytes | 67,142,755 | 73,273,945 | 73,273,945 | 73,273,945 | bound: == 73,273,945 | pass |
| s64m | setrange_gap_us | us | 76,956 | 62.59 | 51.63 | 54.55 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.21x Redis <= 2x | pass<br>pass |
| s64m | setrange_grow_srv_us | us | 76,920 | 0.409 | 0.463 | 2.01 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setrange_grow_strlen | bytes | 67,108,963 | 67,126,873 | 67,126,873 | 67,126,873 | bound: == 67,126,873 | pass |
| s64m | setrange_grow_us | us | 77,186 | 54.42 | 51.05 | 69.51 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.07x Redis <= 2x | pass<br>pass |

## 55-idle-connection-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio-idle | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| tokio-idle | open_s | s | 4.43 | 0.34 | 1.26 | 4.47 | info | info |
| tokio-idle | rss_per_conn | B | 23,493 | 12,130 | 2,028 | 11,913 | rel: <= 13,105 (10% over 11,913, +1024) | pass |
| tokio-idle | used_per_conn | B | 27,080 | 11,630 | 2,799 | 11,408 | rel: <= 11,978 (5% over 11,408, +256)<br>ratio: gain over v1.2.2 2.33x >= 1.42x (60% of recorded 2.37x) | pass<br>pass |
| tokio-ping | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| tokio-ping | open_s | s | 4.56 | 0.455 | 0.403 | 5.63 | info | info |
| tokio-ping | rss_per_conn | B | 23,493 | 12,162 | 5,157 | 11,945 | rel: <= 13,140 (10% over 11,945, +1024) | pass |
| tokio-ping | used_per_conn | B | 27,080 | 11,638 | 2,799 | 11,416 | rel: <= 11,986 (5% over 11,416, +256)<br>ratio: gain over v1.2.2 2.33x >= 1.42x (60% of recorded 2.37x) | pass<br>pass |
| uring-idle | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| uring-idle | open_s | s | 0.334 | 0.309 | 0.237 | 0.267 | info | info |
| uring-idle | rss_per_conn | B | 19,411 | 12,977 | 2,026 | 12,549 | rel: <= 13,804 (10% over 12,549, +1024) | pass |
| uring-idle | used_per_conn | B | 170,616 | 12,646 | 2,800 | 12,223 | rel: <= 12,834 (5% over 12,223, +256)<br>ratio: gain over v1.2.2 13.49x >= 8.38x (60% of recorded 13.96x) | pass<br>pass |
| uring-ping | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| uring-ping | open_s | s | 0.43 | 0.375 | 0.348 | 0.342 | info | info |
| uring-ping | rss_per_conn | B | 19,443 | 13,007 | 5,222 | 12,581 | rel: <= 13,839 (10% over 12,581, +1024) | pass |
| uring-ping | used_per_conn | B | 170,616 | 12,654 | 2,800 | 12,231 | rel: <= 12,843 (5% over 12,231, +256)<br>ratio: gain over v1.2.2 13.48x >= 8.37x (60% of recorded 13.95x) | pass<br>pass |

## 57-xinfo-stream-nodes

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| per-node | radix_tree_keys | keys | - | 100,000 | - | 100,000 | bound: == 100,000 | pass |
| per-node | xadd_alone_avg_ms | ms | - | 0.036 | - | 0.034 | info | info |
| per-node | xadd_alone_max_ms | ms | - | 0.103 | - | 0.071 | info | info |
| per-node | xadd_alone_p99_ms | ms | - | 0.055 | - | 0.055 | info | info |
| per-node | xadd_beside_avg_ms | ms | - | 0.045 | - | 0.046 | info | info |
| per-node | xadd_beside_max_ms | ms | - | 0.271 | - | 0.599 | info | info |
| per-node | xadd_beside_p99_ms | ms | - | 0.079 | - | 0.071 | info | info |
| per-node | xinfo_avg_ms | ms | - | 0.112 | - | 0.111 | info | info |
| per-node | xinfo_beside_avg_ms | ms | - | 0.1 | - | 0.0989 | info | info |
| per-node | xinfo_beside_calls | calls | - | 2,978 | - | 3,060 | bound: >= 5 | pass |
| per-node | xinfo_p99_ms | ms | - | 0.146 | - | 0.133 | info | info |
| per-node | xinfo_srv_us | us | - | 7.45 | - | 7.14 | rel: <= 27.10 (100% over 7.1, +20, recorded 7.14 scaled by host speed 1.00x (host)) | pass |
| s1m | radix_tree_keys | keys | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| s1m | xadd_alone_avg_ms | ms | 0.031 | 0.037 | 0.037 | 0.037 | info | info |
| s1m | xadd_alone_max_ms | ms | 0.151 | 0.383 | 0.167 | 0.391 | info | info |
| s1m | xadd_alone_p99_ms | ms | 0.055 | 0.063 | 0.055 | 0.063 | info | info |
| s1m | xadd_beside_avg_ms | ms | 7.11 | 0.043 | 0.036 | 0.04 | info | info |
| s1m | xadd_beside_max_ms | ms | 32.08 | 0.255 | 0.143 | 0.495 | info | info |
| s1m | xadd_beside_p99_ms | ms | 29.86 | 0.063 | 0.055 | 0.063 | vs_v1_2_2: 0.00x v1.2.2 <= 0.2x | pass |
| s1m | xinfo_avg_ms | ms | 29.61 | 0.107 | 0.082 | 0.107 | vs_v1_2_2: 0.00x v1.2.2 <= 0.1x<br>vs_redis: 1.30x Redis <= 3x | pass<br>pass |
| s1m | xinfo_beside_avg_ms | ms | 29.82 | 0.0957 | 0.0877 | 0.105 | info | info |
| s1m | xinfo_beside_calls | calls | 485.0 | 3,096 | 3,235 | 2,758 | bound: >= 5 | pass |
| s1m | xinfo_p99_ms | ms | 30.04 | 0.134 | 0.106 | 0.132 | info | info |
| s1m | xinfo_srv_us | us | 29,230 | 5.94 | 2.72 | 6.17 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>rel: <= 26.18 (100% over 6.18, +20, recorded 6.17 scaled by host speed 1.00x (group)) | pass<br>pass |

## 58-rss-per-key

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| 10k-4k | rss_mb | MiB | 53.43 | 56.53 | 59.24 | 56.54 | vs_redis: 0.95x Redis <= 1.1x | pass |
| 10k-4k | rss_over_used | x | 1.28 | 1.33 | 1.17 | 1.33 | rel: <= 1.39 (5% over 1.33) | pass |
| 10k-4k | used_mb | MiB | 41.75 | 42.60 | 50.74 | 42.59 | info | info |
| 10k-mixed-conns | rss_mb | MiB | 131.1 | 84.86 | 119.2 | 84.77 | vs_redis: 0.71x Redis <= 1.1x | pass |
| 10k-mixed-conns | rss_over_used | x | 1.9 | 1.22 | 1.61 | 1.22 | rel: <= 1.28 (5% over 1.22) | pass |
| 10k-mixed-conns | used_mb | MiB | 68.90 | 69.61 | 73.95 | 69.56 | info | info |
| 10k-mixed | rss_mb | MiB | 80.34 | 83.25 | 82.82 | 83.23 | vs_redis: 1.01x Redis <= 1.1x | pass |
| 10k-mixed | rss_over_used | x | 1.17 | 1.2 | 1.12 | 1.2 | rel: <= 1.26 (5% over 1.2) | pass |
| 10k-mixed | used_mb | MiB | 68.54 | 69.18 | 73.91 | 69.17 | info | info |
| 200k-4k | rss_mb | MiB | 820.6 | 838.5 | 1,019 | 838.5 | vs_redis: 0.82x Redis <= 1.1x | pass |
| 200k-4k | rss_over_used | x | 1.02 | 1.02 | 1.02 | 1.02 | rel: <= 1.07 (5% over 1.02) | pass |
| 200k-4k | used_mb | MiB | 807.0 | 823.8 | 998.5 | 823.8 | info | info |
| 50k-4k | rss_mb | MiB | 214.9 | 221.2 | 260.8 | 220.9 | vs_redis: 0.85x Redis <= 1.1x | pass |
| 50k-4k | rss_over_used | x | 1.06 | 1.07 | 1.04 | 1.07 | rel: <= 1.12 (5% over 1.07) | pass |
| 50k-4k | used_mb | MiB | 202.8 | 207.0 | 250.2 | 207.0 | info | info |
| full-10k-4k | rss_mb | MiB | 89.65 | 59.49 | 59.18 | 60.17 | vs_redis: 1.01x Redis <= 1.1x | pass |
| full-10k-4k | rss_over_used | x | 2.15 | 1.4 | 1.17 | 1.41 | rel: <= 1.48 (5% over 1.41)<br>ratio: gain over v1.2.2 1.54x >= 0.91x (60% of recorded 1.51x) | pass<br>pass |
| full-10k-4k | used_mb | MiB | 41.78 | 42.63 | 50.74 | 42.62 | info | info |
| full-10k-mixed-conns | rss_mb | MiB | 324.4 | 88.55 | 103.6 | 89.14 | vs_redis: 0.85x Redis <= 1.1x | pass |
| full-10k-mixed-conns | rss_over_used | x | 4.71 | 1.27 | 1.4 | 1.28 | rel: <= 1.35 (5% over 1.28)<br>ratio: gain over v1.2.2 3.70x >= 2.26x (60% of recorded 3.76x) | pass<br>pass |
| full-10k-mixed-conns | used_mb | MiB | 68.93 | 69.64 | 73.95 | 69.59 | info | info |
| full-10k-mixed | rss_mb | MiB | 112.0 | 85.88 | 82.95 | 86.38 | vs_redis: 1.04x Redis <= 1.1x | pass |
| full-10k-mixed | rss_over_used | x | 1.63 | 1.24 | 1.12 | 1.25 | rel: <= 1.31 (5% over 1.25)<br>ratio: gain over v1.2.2 1.32x >= 0.80x (60% of recorded 1.33x) | pass<br>pass |
| full-10k-mixed | used_mb | MiB | 68.56 | 69.21 | 73.91 | 69.21 | info | info |
| full-200k-4k | rss_mb | MiB | 1,102 | 841.1 | 1,019 | 842.1 | vs_redis: 0.83x Redis <= 1.1x | pass |
| full-200k-4k | rss_over_used | x | 1.37 | 1.02 | 1.02 | 1.02 | rel: <= 1.07 (5% over 1.02)<br>ratio: gain over v1.2.2 1.34x >= 0.80x (60% of recorded 1.34x) | pass<br>pass |
| full-200k-4k | used_mb | MiB | 807.0 | 823.8 | 998.5 | 823.8 | info | info |
| full-50k-4k | rss_mb | MiB | 301.1 | 224.8 | 260.8 | 224.8 | vs_redis: 0.86x Redis <= 1.1x | pass |
| full-50k-4k | rss_over_used | x | 1.48 | 1.09 | 1.04 | 1.09 | rel: <= 1.14 (5% over 1.09)<br>ratio: gain over v1.2.2 1.37x >= 0.83x (60% of recorded 1.38x) | pass<br>pass |
| full-50k-4k | used_mb | MiB | 202.8 | 207.0 | 250.2 | 207.0 | info | info |
| full-idle | rss_mb | MiB | 36.39 | 17.41 | 8.63 | 18.50 | rel: <= 20.50 (10% over 18.50, +2) | pass |
| full-idle | used_mb | MiB | 1.45 | 1.42 | 0.775 | 1.41 | info | info |
| idle | rss_mb | MiB | 12.66 | 14.95 | 8.68 | 15.28 | rel: <= 17.28 (10% over 15.28, +2) | pass |
| idle | used_mb | MiB | 1.42 | 1.39 | 0.775 | 1.38 | info | info |

## 59-zremrangebylex

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | empty_srv_us | us | 913.7 | 3.95 | 1.02 | 1.5 | info | info |
| n100k | empty_us | us | 983.1 | 71.90 | 50.04 | 50.73 | vs_v1_2_2: 0.07x v1.2.2 <= 0.25x<br>vs_redis: 1.44x Redis <= 2x | pass<br>pass |
| n100k | remove10_srv_us | us | 885.4 | 8.41 | 3.48 | 7.33 | info | info |
| n100k | remove10_us | us | 951.6 | 63.36 | 54.59 | 60.06 | vs_v1_2_2: 0.07x v1.2.2 <= 0.25x<br>vs_redis: 1.16x Redis <= 2x | pass<br>pass |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcard_after | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n10k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n10k | empty_srv_us | us | 87.95 | 1.58 | 0.759 | 2.97 | info | info |
| n10k | empty_us | us | 144.7 | 55.45 | 50.03 | 69.70 | info | info |
| n10k | remove10_srv_us | us | 95.94 | 6.66 | 2.72 | 8.27 | info | info |
| n10k | remove10_us | us | 152.1 | 65.87 | 59.77 | 78.06 | info | info |
| n10k | zcard | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | zcard_after | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | empty_srv_us | us | 15,218 | 2.3 | 1.46 | 4.05 | info | info |
| n1m | empty_us | us | 15,530 | 52.94 | 51.82 | 69.93 | vs_v1_2_2: 0.00x v1.2.2 <= 0.0166667x<br>vs_redis: 1.02x Redis <= 2x | pass<br>pass |
| n1m | remove10_srv_us | us | 14,775 | 7.8 | 4.17 | 9.26 | info | info |
| n1m | remove10_us | us | 15,027 | 60.42 | 57.12 | 78.29 | vs_v1_2_2: 0.00x v1.2.2 <= 0.0166667x<br>vs_redis: 1.06x Redis <= 2x | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcard_after | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |

## 60-instruction-counts

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| access | access_overhead_pct_GET_100_p16 | % | - | 2.3 | - | 2.43 | bound: <= 3 | pass |
| access | access_overhead_pct_GET_1K_p16 | % | - | 1.54 | - | 1.89 | bound: <= 3 | pass |
| access | access_overhead_pct_HGET | % | - | 1.64 | - | 1.93 | bound: <= 3 | pass |
| access | access_overhead_pct_INCR | % | - | 1.81 | - | 1.75 | bound: <= 3 | pass |
| access | access_overhead_pct_LPOP | % | - | 1.6 | - | 1.65 | bound: <= 3 | pass |
| access | access_overhead_pct_LPUSH | % | - | 1.6 | - | 1.68 | bound: <= 3 | pass |
| access | access_overhead_pct_MGET16 | % | - | 0.456 | - | 0.62 | bound: <= 3 | pass |
| access | access_overhead_pct_SET_100_p16 | % | - | 2.02 | - | 1.88 | bound: <= 3 | pass |
| access | access_overhead_pct_SET_1K_p16 | % | - | 1.66 | - | 1.9 | bound: <= 3 | pass |
| access | ir_GET_100_p16_no | instr | - | 2,868 | - | 2,883 | rel: <= 2,969 (3% over 2,883) | pass |
| access | ir_GET_100_p16_yes | instr | - | 2,934 | - | 2,953 | rel: <= 3,042 (3% over 2,953) | pass |
| access | ir_GET_1K_p16_no | instr | - | 3,506 | - | 3,438 | rel: <= 3,610 (5% over 3,438) | pass |
| access | ir_GET_1K_p16_yes | instr | - | 3,560 | - | 3,503 | rel: <= 3,678 (5% over 3,503) | pass |
| access | ir_HGET_no | instr | - | 3,851 | - | 3,843 | rel: <= 3,958 (3% over 3,843) | pass |
| access | ir_HGET_yes | instr | - | 3,914 | - | 3,917 | rel: <= 4,035 (3% over 3,917) | pass |
| access | ir_INCR_no | instr | - | 4,099 | - | 4,055 | rel: <= 4,177 (3% over 4,055) | pass |
| access | ir_INCR_yes | instr | - | 4,173 | - | 4,126 | rel: <= 4,250 (3% over 4,126) | pass |
| access | ir_LPOP_no | instr | - | 4,367 | - | 4,308 | rel: <= 4,437 (3% over 4,308) | pass |
| access | ir_LPOP_yes | instr | - | 4,437 | - | 4,379 | rel: <= 4,510 (3% over 4,379) | pass |
| access | ir_LPUSH_no | instr | - | 4,383 | - | 4,342 | rel: <= 4,472 (3% over 4,342) | pass |
| access | ir_LPUSH_yes | instr | - | 4,453 | - | 4,415 | rel: <= 4,547 (3% over 4,415) | pass |
| access | ir_MGET16_no | instr | - | 19,296 | - | 20,487 | rel: <= 21,102 (3% over 20,487) | pass |
| access | ir_MGET16_yes | instr | - | 19,384 | - | 20,614 | rel: <= 21,232 (3% over 20,614) | pass |
| access | ir_SET_100_p16_no | instr | - | 3,557 | - | 3,564 | rel: <= 3,671 (3% over 3,564) | pass |
| access | ir_SET_100_p16_yes | instr | - | 3,629 | - | 3,631 | rel: <= 3,740 (3% over 3,631) | pass |
| access | ir_SET_1K_p16_no | instr | - | 3,799 | - | 3,739 | rel: <= 3,926 (5% over 3,739) | pass |
| access | ir_SET_1K_p16_yes | instr | - | 3,862 | - | 3,810 | rel: <= 4,000 (5% over 3,810) | pass |
| core | ir_DEL | instr | 4,031 | 3,985 | - | 3,953 | rel: <= 4,072 (3% over 3,953) | pass |
| core | ir_GET_100 | instr | 2,927 | 2,868 | - | 2,888 | rel: <= 2,975 (3% over 2,888) | pass |
| core | ir_GET_1K | instr | 3,488 | 3,510 | - | 3,436 | rel: <= 3,608 (5% over 3,436) | pass |
| core | ir_INCR | instr | 4,103 | 4,101 | - | 4,057 | rel: <= 4,179 (3% over 4,057) | pass |
| core | ir_LPOP | instr | 4,306 | 4,027 | - | 4,151 | rel: <= 4,276 (3% over 4,151) | pass |
| core | ir_LPUSH | instr | 4,127 | 3,979 | - | 4,027 | rel: <= 4,148 (3% over 4,027) | pass |
| core | ir_RPUSH | instr | 4,882 | 4,769 | - | 4,805 | rel: <= 4,949 (3% over 4,805) | pass |
| core | ir_SET_100 | instr | 3,642 | 3,562 | - | 3,564 | rel: <= 3,671 (3% over 3,564) | pass |
| core | ir_SET_1K | instr | 4,566 | 3,796 | - | 3,741 | rel: <= 3,928 (5% over 3,741) | pass |
| hashes | ir_HDEL_HSET_H10 | instr | 10,433 | 8,831 | - | 8,775 | rel: <= 9,038 (3% over 8,775) | pass |
| hashes | ir_HDEL_HSET_H100000 | instr | 10,283 | 9,135 | - | 9,079 | rel: <= 9,351 (3% over 9,079) | pass |
| hashes | ir_HDEL_HSET_H128 | instr | 12,820 | 9,378 | - | 9,321 | rel: <= 9,601 (3% over 9,321) | pass |
| hashes | ir_HGETALL_H10 | instr | 11,612 | 6,983 | - | 6,978 | rel: <= 7,187 (3% over 6,978) | pass |
| hashes | ir_HGETALL_H100000 | instr | 75,394,114 | 29,058,788 | - | 28,912,940 | rel: <= 29,780,328 (3% over 28,912,940) | pass |
| hashes | ir_HGETALL_H128 | instr | 100,685 | 43,619 | - | 43,610 | rel: <= 44,918 (3% over 43,610) | pass |
| hashes | ir_HGET_HIT_H10 | instr | 3,780 | 3,335 | - | 3,422 | rel: <= 3,525 (3% over 3,422) | pass |
| hashes | ir_HGET_HIT_H100000 | instr | 3,785 | 3,430 | - | 3,523 | rel: <= 3,629 (3% over 3,523) | pass |
| hashes | ir_HGET_HIT_H128 | instr | 3,784 | 3,396 | - | 3,491 | rel: <= 3,596 (3% over 3,491) | pass |
| hashes | ir_HINCRBY_H10 | instr | 5,819 | 5,210 | - | 5,288 | rel: <= 5,447 (3% over 5,288) | pass |
| hashes | ir_HINCRBY_H100000 | instr | 5,822 | 5,216 | - | 5,295 | rel: <= 5,454 (3% over 5,295) | pass |
| hashes | ir_HINCRBY_H128 | instr | 5,820 | 5,427 | - | 5,504 | rel: <= 5,669 (3% over 5,504) | pass |
| hashes | ir_HMGET_H10 | instr | 7,399 | 5,757 | - | 6,126 | rel: <= 6,310 (3% over 6,126) | pass |
| hashes | ir_HMGET_H100000 | instr | 7,417 | 6,087 | - | 6,462 | rel: <= 6,656 (3% over 6,462) | pass |
| hashes | ir_HMGET_H128 | instr | 7,400 | 6,072 | - | 6,443 | rel: <= 6,636 (3% over 6,443) | pass |
| hashes | ir_HSET_H10 | instr | 5,149 | 3,835 | - | 3,855 | rel: <= 3,971 (3% over 3,855) | pass |
| hashes | ir_HSET_H100000 | instr | 5,155 | 3,997 | - | 4,027 | rel: <= 4,148 (3% over 4,027) | pass |
| hashes | ir_HSET_H128 | instr | 5,150 | 3,894 | - | 3,923 | rel: <= 4,041 (3% over 3,923) | pass |
| search | ir_aggregate_filter_knn_ttl0 | instr | - | 6,252,141 | - | 6,239,214 | rel: <= 6,301,606 (1% over 6,239,214) | pass |
| search | ir_aggregate_filter_knn_ttl1 | instr | - | 10,844,758 | - | 10,842,915 | rel: <= 10,951,344 (1% over 10,842,915) | pass |
| search | ir_aggregate_knn_ttl0 | instr | - | 18,175,442 | - | 18,226,077 | rel: <= 18,408,338 (1% over 18,226,077) | pass |
| search | ir_aggregate_knn_ttl1 | instr | - | 21,656,056 | - | 21,699,569 | rel: <= 21,916,565 (1% over 21,699,569) | pass |
| search | ir_search_filter_knn_ttl0 | instr | - | 310,834 | - | 354,857 | rel: <= 358,406 (1% over 354,857) | pass |
| search | ir_search_filter_knn_ttl1 | instr | - | 4,646,416 | - | 4,712,555 | rel: <= 4,759,681 (1% over 4,712,555) | pass |
| search | ir_search_knn_ttl0 | instr | - | 510,190 | - | 561,935 | rel: <= 567,554 (1% over 561,935) | pass |
| search | ir_search_knn_ttl1 | instr | - | 516,281 | - | 566,432 | rel: <= 572,096 (1% over 566,432) | pass |
| search | ir_search_tag_ttl0 | instr | - | 99,088 | - | 182,344 | rel: <= 184,167 (1% over 182,344) | pass |
| search | ir_search_tag_ttl1 | instr | - | 4,434,722 | - | 4,517,048 | rel: <= 4,562,218 (1% over 4,517,048) | pass |
| sets | ir_SADD_I512 | instr | - | 3,703 | - | 3,725 | rel: <= 3,837 (3% over 3,725) | pass |
| sets | ir_SADD_S100000 | instr | - | 3,802 | - | 3,826 | rel: <= 3,941 (3% over 3,826) | pass |
| sets | ir_SADD_S128 | instr | - | 3,735 | - | 3,761 | rel: <= 3,874 (3% over 3,761) | pass |
| sets | ir_SINTERSTORE_S100000 | instr | - | 753,297 | - | 806,507 | rel: <= 830,702 (3% over 806,507) | pass |
| sets | ir_SISMEMBER_HIT_I512 | instr | - | 3,456 | - | 3,491 | rel: <= 3,596 (3% over 3,491) | pass |
| sets | ir_SISMEMBER_HIT_S100000 | instr | - | 3,560 | - | 3,595 | rel: <= 3,703 (3% over 3,595) | pass |
| sets | ir_SISMEMBER_HIT_S128 | instr | - | 3,492 | - | 3,534 | rel: <= 3,640 (3% over 3,534) | pass |
| sets | ir_SMEMBERS_S100000 | instr | - | 10,387,211 | - | 15,825,287 | rel: <= 16,300,046 (3% over 15,825,287) | pass |
| sets | ir_SMISMEMBER_I512 | instr | - | 5,911 | - | 6,066 | rel: <= 6,248 (3% over 6,066) | pass |
| sets | ir_SMISMEMBER_S100000 | instr | - | 6,177 | - | 6,342 | rel: <= 6,532 (3% over 6,342) | pass |
| sets | ir_SMISMEMBER_S128 | instr | - | 6,055 | - | 6,220 | rel: <= 6,407 (3% over 6,220) | pass |
| sets | ir_SPOP_SADD_I512 | instr | - | 8,534 | - | 8,492 | rel: <= 8,747 (3% over 8,492) | pass |
| sets | ir_SPOP_SADD_S100000 | instr | - | 8,769 | - | 8,722 | rel: <= 8,984 (3% over 8,722) | pass |
| sets | ir_SPOP_SADD_S128 | instr | - | 9,659 | - | 9,622 | rel: <= 9,911 (3% over 9,622) | pass |
| sets | ir_SREM_SADD_I512 | instr | - | 8,389 | - | 8,330 | rel: <= 8,580 (3% over 8,330) | pass |
| sets | ir_SREM_SADD_S100000 | instr | - | 8,665 | - | 8,605 | rel: <= 8,863 (3% over 8,605) | pass |
| sets | ir_SREM_SADD_S128 | instr | - | 9,580 | - | 9,524 | rel: <= 9,810 (3% over 9,524) | pass |
| sets | ir_SUNIONSTORE_S100000 | instr | - | 39,816,873 | - | 49,851,912 | rel: <= 51,347,469 (3% over 49,851,912) | pass |
| stream | ir_SET_100 | instr | 3,641 | 3,560 | - | 3,563 | rel: <= 3,670 (3% over 3,563) | pass |
| stream | ir_SET_100_AOF | instr | 7,005 | 6,864 | - | 7,000 | rel: <= 7,210 (3% over 7,000) | pass |
| stream | ir_SET_100_BACKLOG | instr | 7,216 | 4,623 | - | 4,610 | rel: <= 4,748 (3% over 4,610) | pass |
| stream | ir_SET_100_REPLICA | instr | 8,302 | 5,045 | - | 5,020 | rel: <= 5,171 (3% over 5,020) | pass |
| tags | ir_EVALSHA_ALONE | instr | 19,400 | 17,814 | - | 17,620 | rel: <= 18,149 (3% over 17,620) | pass |
| tags | ir_EVALSHA_TAG | instr | 20,702 | 16,758 | - | 16,420 | rel: <= 16,913 (3% over 16,420) | pass |
| tags | ir_GET_100 | instr | 3,080 | 2,843 | - | 2,825 | rel: <= 2,910 (3% over 2,825) | pass |
| tags | ir_GET_TAG | instr | 3,232 | 3,129 | - | 3,108 | rel: <= 3,201 (3% over 3,108) | pass |
| tags | ir_MGET10 | instr | 13,249 | 12,207 | - | 12,895 | rel: <= 13,282 (3% over 12,895) | pass |
| tags | ir_MULTI_2SET | instr | 19,935 | 20,709 | - | 20,337 | rel: <= 20,947 (3% over 20,337) | pass |
| tags | ir_SET_100 | instr | 3,916 | 3,623 | - | 3,649 | rel: <= 3,758 (3% over 3,649) | pass |
| tags | ir_SET_TAG | instr | 4,138 | 4,045 | - | 3,971 | rel: <= 4,090 (3% over 3,971) | pass |
| zsets | ir_GEOSEARCH_Z100000 | instr | 175,704 | 186,628 | - | 184,049 | rel: <= 193,251 (5% over 184,049) | pass |
| zsets | ir_GEOSEARCH_Z128 | instr | 62,356 | 72,357 | - | 73,401 | rel: <= 75,603 (3% over 73,401) | pass |
| zsets | ir_ZADD_EXISTING_Z100000 | instr | 7,859 | 7,340 | - | 7,277 | rel: <= 7,641 (5% over 7,277) | pass |
| zsets | ir_ZADD_EXISTING_Z128 | instr | 7,164 | 7,101 | - | 7,158 | rel: <= 7,373 (3% over 7,158) | pass |
| zsets | ir_ZADD_ZREMRANGEBYRANK_Z100000 | instr | 2,849,111 | 12,996 | - | 13,097 | rel: <= 13,752 (5% over 13,097) | pass |
| zsets | ir_ZADD_ZREMRANGEBYRANK_Z128 | instr | 16,117 | 12,187 | - | 12,262 | rel: <= 12,630 (3% over 12,262) | pass |
| zsets | ir_ZCOUNT_Z100000 | instr | 162,127 | 5,531 | - | 5,597 | rel: <= 5,877 (5% over 5,597) | pass |
| zsets | ir_ZCOUNT_Z128 | instr | 6,461 | 5,422 | - | 5,451 | rel: <= 5,615 (3% over 5,451) | pass |
| zsets | ir_ZINCRBY_Z100000 | instr | 7,394 | 6,131 | - | 6,188 | rel: <= 6,497 (5% over 6,188) | pass |
| zsets | ir_ZINCRBY_Z128 | instr | 6,880 | 5,901 | - | 5,917 | rel: <= 6,095 (3% over 5,917) | pass |
| zsets | ir_ZLEXCOUNT_EQ_Z100000 | instr | 22,618,633 | 8,568 | - | 8,641 | rel: <= 9,073 (5% over 8,641) | pass |
| zsets | ir_ZLEXCOUNT_EQ_Z128 | instr | 35,292 | 6,502 | - | 6,562 | rel: <= 6,759 (3% over 6,562) | pass |
| zsets | ir_ZPOPMIN_ZADD_Z100000 | instr | 11,917 | 11,668 | - | 11,638 | rel: <= 12,220 (5% over 11,638) | pass |
| zsets | ir_ZPOPMIN_ZADD_Z128 | instr | 11,530 | 11,675 | - | 11,695 | rel: <= 12,046 (3% over 11,695) | pass |
| zsets | ir_ZRANGEBYLEX_EQ_Z100000 | instr | 8,295,201 | 9,950 | - | 10,583 | rel: <= 11,112 (5% over 10,583) | pass |
| zsets | ir_ZRANGEBYLEX_EQ_Z128 | instr | 24,379 | 8,584 | - | 9,195 | rel: <= 9,471 (3% over 9,195) | pass |
| zsets | ir_ZRANGEBYSCORE_OFFSET_Z100000 | instr | 11,346,438 | 8,164 | - | 8,858 | rel: <= 9,301 (5% over 8,858) | pass |
| zsets | ir_ZRANGEBYSCORE_OFFSET_Z128 | instr | 26,265 | 7,810 | - | 8,501 | rel: <= 8,756 (3% over 8,501) | pass |
| zsets | ir_ZRANGEBYSCORE_Z100000 | instr | 12,985 | 8,206 | - | 8,853 | rel: <= 9,296 (5% over 8,853) | pass |
| zsets | ir_ZRANGEBYSCORE_Z128 | instr | 11,565 | 8,034 | - | 8,663 | rel: <= 8,923 (3% over 8,663) | pass |
| zsets | ir_ZRANGE_0_9_Z100000 | instr | 8,637 | 6,079 | - | 6,757 | rel: <= 7,095 (5% over 6,757) | pass |
| zsets | ir_ZRANGE_0_9_Z128 | instr | 8,749 | 6,362 | - | 6,995 | rel: <= 7,205 (3% over 6,995) | pass |
| zsets | ir_ZRANGE_DEEP_Z100000 | instr | 1,043,147 | 6,799 | - | 7,424 | rel: <= 7,795 (5% over 7,424) | pass |
| zsets | ir_ZRANGE_DEEP_Z128 | instr | 9,953 | 6,432 | - | 7,061 | rel: <= 7,273 (3% over 7,061) | pass |
| zsets | ir_ZRANK_Z100000 | instr | 831,514 | 4,007 | - | 4,027 | rel: <= 4,228 (5% over 4,027) | pass |
| zsets | ir_ZRANK_Z128 | instr | 4,980 | 3,361 | - | 3,403 | rel: <= 3,505 (3% over 3,403) | pass |
| zsets | ir_ZREVRANK_Z100000 | instr | 910,381 | 4,173 | - | 3,988 | rel: <= 4,187 (5% over 3,988) | pass |
| zsets | ir_ZREVRANK_Z128 | instr | 4,944 | 3,299 | - | 3,306 | rel: <= 3,405 (3% over 3,306) | pass |
| zsets | ir_ZSCORE_Z100000 | instr | 4,036 | 3,958 | - | 4,026 | rel: <= 4,227 (5% over 4,026) | pass |
| zsets | ir_ZSCORE_Z128 | instr | 4,015 | 3,953 | - | 4,021 | rel: <= 4,142 (3% over 4,021) | pass |

## 61-eviction-soak

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| allkeys-lfu | evicted | keys | - | 37,182,781 | - | 34,554,346 | bound: >= 1 | pass |
| allkeys-lfu | fruitless_logs | lines | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom_other | replies | - | 0 | - | 0 | bound: <= 0 | pass |
| allkeys-lfu | oom_per_million | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom_queues_behind | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | peak_over_held | bytes | - | 6,497 | - | 243,311 | info | info |
| allkeys-lfu | writes | writes | - | 59,151,717 | - | 54,797,888 | bound: >= 1,000,000 | pass |
| allkeys-lru | evicted | keys | - | 37,994,494 | - | 33,642,602 | bound: >= 1 | pass |
| allkeys-lru | fruitless_logs | lines | - | 0 | - | 0 | info | info |
| allkeys-lru | oom | replies | - | 229.0 | - | 0 | info | info |
| allkeys-lru | oom_other | replies | - | 0 | - | 0 | bound: <= 0 | pass |
| allkeys-lru | oom_per_million | replies | - | 3.55 | - | 0 | info | info |
| allkeys-lru | oom_queues_behind | replies | - | 229.0 | - | 0 | info | info |
| allkeys-lru | peak_over_held | bytes | - | 6,383 | - | 180,913 | info | info |
| allkeys-lru | writes | writes | - | 64,537,364 | - | 57,285,571 | bound: >= 1,000,000 | pass |

## 62-probabilistic-types

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| one-key | cf_add_per_s | cmds/s | - | 973,609 | 906,520 | 834,185 | rel: >= 754,466 (10% under 838,295, recorded 834,185 scaled by host speed 1.00x (host))<br>vs_redis: 0.93x Redis <= 1.15x | pass<br>pass |
| one-key | cf_exists_per_s | cmds/s | - | 1,236,981 | 1,080,155 | 1,208,834 | rel: >= 1,093,311 (10% under 1,214,790, recorded 1,208,834 scaled by host speed 1.00x (host))<br>vs_redis: 0.87x Redis <= 1.05x | pass<br>pass |
| one-key | cms_incrby_per_s | cmds/s | - | 1,049,516 | 954,782 | 1,032,857 | rel: >= 934,152 (10% under 1,037,947, recorded 1,032,857 scaled by host speed 1.00x (host))<br>vs_redis: 0.91x Redis <= 1.1x | pass<br>pass |
| one-key | cms_query_per_s | cmds/s | - | 1,136,320 | 1,056,621 | 1,086,164 | rel: >= 982,365 (10% under 1,091,517, recorded 1,086,164 scaled by host speed 1.00x (host))<br>vs_redis: 0.93x Redis <= 1.15x | pass<br>pass |
| one-key | tdigest_add_per_s | cmds/s | - | 1,045,698 | 1,046,215 | 1,030,879 | rel: >= 932,362 (10% under 1,035,958, recorded 1,030,879 scaled by host speed 1.00x (host))<br>vs_redis: 1.00x Redis <= 1.2x | pass<br>pass |
| one-key | tdigest_quantile_per_s | cmds/s | - | 1,012,573 | 951,804 | 1,034,635 | rel: >= 935,760 (10% under 1,039,733, recorded 1,034,635 scaled by host speed 1.00x (host))<br>vs_redis: 0.94x Redis <= 1.1x | pass<br>pass |
| one-key | topk_add_per_s | cmds/s | - | 873,393 | 1,126,581 | 854,046 | rel: >= 772,429 (10% under 858,254, recorded 854,046 scaled by host speed 1.00x (host))<br>vs_redis: 1.29x Redis <= 1.5x | pass<br>pass |
| one-key | topk_query_per_s | cmds/s | - | 1,084,022 | 1,170,176 | 1,124,135 | rel: >= 1,016,706 (10% under 1,129,674, recorded 1,124,135 scaled by host speed 1.00x (host))<br>vs_redis: 1.08x Redis <= 1.2x | pass<br>pass |

## Not run this time

`04-long-commands/tokio/dbsize`, `04-long-commands/tokio/del_cmd_ms`, `04-long-commands/tokio/del_probes_stalled`, `04-long-commands/tokio/del_reply`, `04-long-commands/tokio/del_worst_ping_max_ms`, `04-long-commands/tokio/del_worst_ping_ms`, `04-long-commands/tokio/keys_cmd_ms`, `04-long-commands/tokio/keys_probes_stalled`, `04-long-commands/tokio/keys_reply`, `04-long-commands/tokio/keys_worst_ping_max_ms`, `04-long-commands/tokio/keys_worst_ping_ms`, `04-long-commands/tokio/scan_cmd_ms`, `04-long-commands/tokio/scan_probes_stalled`, `04-long-commands/tokio/scan_reply`, `04-long-commands/tokio/scan_worst_ping_max_ms`, `04-long-commands/tokio/scan_worst_ping_ms`, `04-long-commands/uring/dbsize`, `04-long-commands/uring/del_cmd_ms`, `04-long-commands/uring/del_least_worst_ping_ms`, `04-long-commands/uring/del_probes_stalled`, `04-long-commands/uring/del_reply`, `04-long-commands/uring/del_worst_ping_max_ms`, `04-long-commands/uring/del_worst_ping_ms`, `04-long-commands/uring/keys_cmd_ms`, `04-long-commands/uring/keys_least_worst_ping_ms`, `04-long-commands/uring/keys_probes_stalled`, `04-long-commands/uring/keys_reply`, `04-long-commands/uring/keys_worst_ping_max_ms`, `04-long-commands/uring/keys_worst_ping_ms`, `04-long-commands/uring/scan_cmd_ms`, `04-long-commands/uring/scan_least_worst_ping_ms`, `04-long-commands/uring/scan_probes_stalled`, `04-long-commands/uring/scan_reply`, `04-long-commands/uring/scan_worst_ping_max_ms`, `04-long-commands/uring/scan_worst_ping_ms`, `04-long-commands/uring1/dbsize`, `04-long-commands/uring1/del_cmd_ms`, `04-long-commands/uring1/del_get_over_10ms`, `04-long-commands/uring1/del_get_p999_ms`, `04-long-commands/uring1/del_get_worst_ms`, `04-long-commands/uring1/del_multi_cmd_ms`, `04-long-commands/uring1/del_multi_get_over_10ms`, `04-long-commands/uring1/del_multi_get_p999_ms`, `04-long-commands/uring1/del_multi_get_worst_ms`, `04-long-commands/uring1/del_multi_probes_stalled`, `04-long-commands/uring1/del_multi_reply`, `04-long-commands/uring1/del_multi_set_over_10ms`, `04-long-commands/uring1/del_multi_set_p999_ms`, `04-long-commands/uring1/del_multi_set_worst_ms`, `04-long-commands/uring1/del_multi_worst_ping_max_ms`, `04-long-commands/uring1/del_multi_worst_ping_ms`, `04-long-commands/uring1/del_probes_stalled`, `04-long-commands/uring1/del_reply`, `04-long-commands/uring1/del_set_over_10ms`, `04-long-commands/uring1/del_set_p999_ms`, `04-long-commands/uring1/del_set_worst_ms`, `04-long-commands/uring1/del_worst_ping_max_ms`, `04-long-commands/uring1/del_worst_ping_ms`, `04-long-commands/uring1/hgetall_cmd_ms`, `04-long-commands/uring1/hgetall_get_over_10ms`, `04-long-commands/uring1/hgetall_get_p999_ms`, `04-long-commands/uring1/hgetall_get_worst_ms`, `04-long-commands/uring1/hgetall_probes_stalled`, `04-long-commands/uring1/hgetall_reply`, `04-long-commands/uring1/hgetall_set_over_10ms`, `04-long-commands/uring1/hgetall_set_p999_ms`, `04-long-commands/uring1/hgetall_set_worst_ms`, `04-long-commands/uring1/hgetall_worst_ping_max_ms`, `04-long-commands/uring1/hgetall_worst_ping_ms`, `04-long-commands/uring1/keys_cmd_ms`, `04-long-commands/uring1/keys_get_over_10ms`, `04-long-commands/uring1/keys_get_p999_ms`, `04-long-commands/uring1/keys_get_worst_ms`, `04-long-commands/uring1/keys_probes_stalled`, `04-long-commands/uring1/keys_reply`, `04-long-commands/uring1/keys_set_over_10ms`, `04-long-commands/uring1/keys_set_p999_ms`, `04-long-commands/uring1/keys_set_worst_ms`, `04-long-commands/uring1/keys_worst_ping_max_ms`, `04-long-commands/uring1/keys_worst_ping_ms`, `04-long-commands/uring1/scan_cmd_ms`, `04-long-commands/uring1/scan_get_over_10ms`, `04-long-commands/uring1/scan_get_p999_ms`, `04-long-commands/uring1/scan_get_worst_ms`, `04-long-commands/uring1/scan_probes_stalled`, `04-long-commands/uring1/scan_reply`, `04-long-commands/uring1/scan_set_over_10ms`, `04-long-commands/uring1/scan_set_p999_ms`, `04-long-commands/uring1/scan_set_worst_ms`, `04-long-commands/uring1/scan_worst_ping_max_ms`, `04-long-commands/uring1/scan_worst_ping_ms`, `18-mastodon-feed-fanout/default/bytes_per_member`, `18-mastodon-feed-fanout/default/feeds`, `18-mastodon-feed-fanout/default/ops_c200`, `18-mastodon-feed-fanout/default/ops_c500`, `18-mastodon-feed-fanout/default/ops_paced`, `18-mastodon-feed-fanout/default/p99_ms_c200`, `18-mastodon-feed-fanout/default/p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_c200`, `18-mastodon-feed-fanout/default/read_p50_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_paced`, `18-mastodon-feed-fanout/default/read_p99_ms_c200`, `18-mastodon-feed-fanout/default/read_p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p99_ms_paced`, `18-mastodon-feed-fanout/default/used_memory_mib`, `19-hash-memory/plain/bytes_per_field_10`, `19-hash-memory/plain/bytes_per_field_100`, `19-hash-memory/plain/bytes_per_field_1000`, `19-hash-memory/plain/bytes_per_field_100000`, `19-hash-memory/plain/bytes_per_field_3000000`, `19-hash-memory/plain/bytes_per_field_3211264`, `19-hash-memory/plain/bytes_per_field_3211265`, `19-hash-memory/plain/encoding_10`, `19-hash-memory/plain/encoding_100`, `19-hash-memory/plain/encoding_1000`, `19-hash-memory/plain/encoding_100000`, `19-hash-memory/plain/encoding_3000000`, `19-hash-memory/plain/encoding_3211264`, `19-hash-memory/plain/encoding_3211265`, `19-hash-memory/plain/load_100000_s`, `19-hash-memory/plain/load_1000_s`, `19-hash-memory/plain/load_100_s`, `19-hash-memory/plain/load_10_s`, `19-hash-memory/plain/load_3000000_s`, `19-hash-memory/plain/load_3211264_s`, `19-hash-memory/plain/load_3211265_s`, `19-hash-memory/small-table/encoding_small_table`, `19-hash-memory/small-table/load_small_table_s`, `19-hash-memory/small-table/memory_usage_small_table`, `19-hash-memory/small-table/rss_per_key_small_table`, `19-hash-memory/small-table/used_per_key_small_table`, `19-hash-memory/ttl/bytes_per_field_10`, `19-hash-memory/ttl/bytes_per_field_100`, `19-hash-memory/ttl/bytes_per_field_1000`, `19-hash-memory/ttl/bytes_per_field_100000`, `19-hash-memory/ttl/bytes_per_field_3000000`, `19-hash-memory/ttl/bytes_per_field_3211264`, `19-hash-memory/ttl/bytes_per_field_3211265`, `19-hash-memory/ttl/encoding_10`, `19-hash-memory/ttl/encoding_100`, `19-hash-memory/ttl/encoding_1000`, `19-hash-memory/ttl/encoding_100000`, `19-hash-memory/ttl/encoding_3000000`, `19-hash-memory/ttl/encoding_3211264`, `19-hash-memory/ttl/encoding_3211265`, `19-hash-memory/ttl/load_100000_s`, `19-hash-memory/ttl/load_1000_s`, `19-hash-memory/ttl/load_100_s`, `19-hash-memory/ttl/load_10_s`, `19-hash-memory/ttl/load_3000000_s`, `19-hash-memory/ttl/load_3211264_s`, `19-hash-memory/ttl/load_3211265_s`, `20-envoy-ratelimit/default/keys_without_ttl`, `20-envoy-ratelimit/default/ops_c200`, `20-envoy-ratelimit/default/ops_c500`, `20-envoy-ratelimit/default/p99_ms_c200`, `20-envoy-ratelimit/default/p99_ms_c500`, `31-zset-memory/float/bytes_per_member_10`, `31-zset-memory/float/bytes_per_member_100`, `31-zset-memory/float/bytes_per_member_1000`, `31-zset-memory/float/bytes_per_member_100000`, `31-zset-memory/float/bytes_per_member_128`, `31-zset-memory/float/bytes_per_member_129`, `31-zset-memory/float/bytes_per_member_3000000`, `31-zset-memory/float/encoding_10`, `31-zset-memory/float/encoding_100`, `31-zset-memory/float/encoding_1000`, `31-zset-memory/float/encoding_100000`, `31-zset-memory/float/encoding_128`, `31-zset-memory/float/encoding_129`, `31-zset-memory/float/encoding_3000000`, `31-zset-memory/float/load_100000_s`, `31-zset-memory/float/load_1000_s`, `31-zset-memory/float/load_100_s`, `31-zset-memory/float/load_10_s`, `31-zset-memory/float/load_128_s`, `31-zset-memory/float/load_129_s`, `31-zset-memory/float/load_3000000_s`, `31-zset-memory/int/bytes_per_member_10`, `31-zset-memory/int/bytes_per_member_100`, `31-zset-memory/int/bytes_per_member_1000`, `31-zset-memory/int/bytes_per_member_100000`, `31-zset-memory/int/bytes_per_member_128`, `31-zset-memory/int/bytes_per_member_129`, `31-zset-memory/int/bytes_per_member_3000000`, `31-zset-memory/int/encoding_10`, `31-zset-memory/int/encoding_100`, `31-zset-memory/int/encoding_1000`, `31-zset-memory/int/encoding_100000`, `31-zset-memory/int/encoding_128`, `31-zset-memory/int/encoding_129`, `31-zset-memory/int/encoding_3000000`, `31-zset-memory/int/load_100000_s`, `31-zset-memory/int/load_1000_s`, `31-zset-memory/int/load_100_s`, `31-zset-memory/int/load_10_s`, `31-zset-memory/int/load_128_s`, `31-zset-memory/int/load_129_s`, `31-zset-memory/int/load_3000000_s`, `34-kong-ratelimit/default/eval_plain_keys_without_ttl`, `34-kong-ratelimit/default/eval_plain_ops_c200`, `34-kong-ratelimit/default/eval_plain_ops_c500`, `34-kong-ratelimit/default/eval_plain_p99_ms_c200`, `34-kong-ratelimit/default/eval_plain_p99_ms_c500`, `34-kong-ratelimit/default/eval_tag_keys_without_ttl`, `34-kong-ratelimit/default/eval_tag_ops_c200`, `34-kong-ratelimit/default/eval_tag_ops_c500`, `34-kong-ratelimit/default/eval_tag_p99_ms_c200`, `34-kong-ratelimit/default/eval_tag_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_plain_ops_c200`, `34-kong-ratelimit/default/evalsha_plain_ops_c500`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_tag_ops_c200`, `34-kong-ratelimit/default/evalsha_tag_ops_c500`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c500`, `34-kong-ratelimit/serial/eval_plain_keys_without_ttl`, `34-kong-ratelimit/serial/eval_plain_ops_c200`, `34-kong-ratelimit/serial/eval_plain_ops_c500`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c200`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c500`, `34-kong-ratelimit/serial/eval_tag_keys_without_ttl`, `34-kong-ratelimit/serial/eval_tag_ops_c200`, `34-kong-ratelimit/serial/eval_tag_ops_c500`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c200`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_plain_ops_c200`, `34-kong-ratelimit/serial/evalsha_plain_ops_c500`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_tag_ops_c200`, `34-kong-ratelimit/serial/evalsha_tag_ops_c500`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c500`, `36-litellm-ratelimit/default/keys_without_ttl`, `36-litellm-ratelimit/default/parallel_key_team_ops_c200`, `36-litellm-ratelimit/default/parallel_key_team_ops_c500`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/request_mix_ops_c200`, `36-litellm-ratelimit/default/request_mix_ops_c500`, `36-litellm-ratelimit/default/request_mix_p99_ms_c200`, `36-litellm-ratelimit/default/request_mix_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_ops_c200`, `36-litellm-ratelimit/default/rpm_key_ops_c500`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_team_ops_c200`, `36-litellm-ratelimit/default/rpm_key_team_ops_c500`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/tpm_key_team_ops_c200`, `36-litellm-ratelimit/default/tpm_key_team_ops_c500`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c500`, `38-centrifuge-history/default/list_add_many_per_s`, `38-centrifuge-history/default/list_add_one_per_s`, `38-centrifuge-history/default/list_read_many_per_s`, `38-centrifuge-history/default/list_read_one_per_s`, `38-centrifuge-history/default/stream_add_many_per_s`, `38-centrifuge-history/default/stream_add_one_per_s`, `38-centrifuge-history/default/xrange_many_per_s`, `38-centrifuge-history/default/xrange_one_per_s`, `38-centrifuge-history/default/xrevrange_many_per_s`, `38-centrifuge-history/default/xrevrange_one_per_s`, `38-centrifuge-history/threads4/list_add_many_per_s`, `38-centrifuge-history/threads4/list_add_one_per_s`, `38-centrifuge-history/threads4/list_read_many_per_s`, `38-centrifuge-history/threads4/list_read_one_per_s`, `38-centrifuge-history/threads4/stream_add_many_per_s`, `38-centrifuge-history/threads4/stream_add_one_per_s`, `38-centrifuge-history/threads4/xrange_many_per_s`, `38-centrifuge-history/threads4/xrange_one_per_s`, `38-centrifuge-history/threads4/xrevrange_many_per_s`, `38-centrifuge-history/threads4/xrevrange_one_per_s`, `39-bgsave-strings/mixed/bgsave_ok`, `39-bgsave-strings/mixed/bgsave_s`, `39-bgsave-strings/mixed/fits_1_5gib`, `39-bgsave-strings/mixed/idle_mib`, `39-bgsave-strings/mixed/peak_mib`, `39-bgsave-strings/mixed/peak_x_idle`, `39-bgsave-strings/mixed/writes`, `39-bgsave-strings/small64/bgsave_ok`, `39-bgsave-strings/small64/bgsave_s`, `39-bgsave-strings/small64/fits_1_5gib`, `39-bgsave-strings/small64/idle_mib`, `39-bgsave-strings/small64/peak_mib`, `39-bgsave-strings/small64/peak_x_idle`, `39-bgsave-strings/small64/writes`, `40-wp-object-cache/d2048/bytes_per_key`, `40-wp-object-cache/d2048/get_p50_ms`, `40-wp-object-cache/d2048/get_p99_ms`, `40-wp-object-cache/d2048/get_rps`, `40-wp-object-cache/d2048/keys`, `40-wp-object-cache/d2048/rss_mib`, `40-wp-object-cache/d2048/set_p50_ms`, `40-wp-object-cache/d2048/set_p99_ms`, `40-wp-object-cache/d2048/set_rps`, `40-wp-object-cache/d2048/used_memory_mib`, `40-wp-object-cache/d512/bytes_per_key`, `40-wp-object-cache/d512/get_p50_ms`, `40-wp-object-cache/d512/get_p99_ms`, `40-wp-object-cache/d512/get_rps`, `40-wp-object-cache/d512/keys`, `40-wp-object-cache/d512/rss_mib`, `40-wp-object-cache/d512/set_p50_ms`, `40-wp-object-cache/d512/set_p99_ms`, `40-wp-object-cache/d512/set_rps`, `40-wp-object-cache/d512/used_memory_mib`, `41-ft-hnsw-vs-redis/d384/build_docs_per_s`, `41-ft-hnsw-vs-redis/d384/narrow_default_qps`, `41-ft-hnsw-vs-redis/d384/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_default_qps`, `41-ft-hnsw-vs-redis/d384/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef100_qps`, `41-ft-hnsw-vs-redis/d384/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef200_qps`, `41-ft-hnsw-vs-redis/d384/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef50_qps`, `41-ft-hnsw-vs-redis/d384/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d384/peak_rss_mib`, `41-ft-hnsw-vs-redis/d384/wide_default_qps`, `41-ft-hnsw-vs-redis/d384/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/build_docs_per_s`, `41-ft-hnsw-vs-redis/d64/knn_max_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/knn_p99_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/narrow_default_qps`, `41-ft-hnsw-vs-redis/d64/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_default_qps`, `41-ft-hnsw-vs-redis/d64/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef100_qps`, `41-ft-hnsw-vs-redis/d64/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef200_qps`, `41-ft-hnsw-vs-redis/d64/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef50_qps`, `41-ft-hnsw-vs-redis/d64/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/peak_rss_mib`, `41-ft-hnsw-vs-redis/d64/wide_default_qps`, `41-ft-hnsw-vs-redis/d64/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef50_recall_at_10`, `42-alone-scripts-mix/default/appwrite_ops_c200`, `42-alone-scripts-mix/default/appwrite_ops_c500`, `42-alone-scripts-mix/default/appwrite_p50_ms_c200`, `42-alone-scripts-mix/default/appwrite_p50_ms_c500`, `42-alone-scripts-mix/default/appwrite_p999_ms_c200`, `42-alone-scripts-mix/default/appwrite_p999_ms_c500`, `42-alone-scripts-mix/default/appwrite_p99_ms_c200`, `42-alone-scripts-mix/default/appwrite_p99_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_ops_c200`, `42-alone-scripts-mix/default/appwrite_tag_ops_c500`, `42-alone-scripts-mix/default/appwrite_tag_p50_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p50_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_p999_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p999_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_p99_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p99_ms_c500`, `42-alone-scripts-mix/default/cad_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/cad_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/cad_ops_c200`, `42-alone-scripts-mix/default/cad_ops_c500`, `42-alone-scripts-mix/default/cad_p50_ms_c200`, `42-alone-scripts-mix/default/cad_p50_ms_c500`, `42-alone-scripts-mix/default/cad_p999_ms_c200`, `42-alone-scripts-mix/default/cad_p999_ms_c500`, `42-alone-scripts-mix/default/cad_p99_ms_c200`, `42-alone-scripts-mix/default/cad_p99_ms_c500`, `42-alone-scripts-mix/default/cad_tag_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/cad_tag_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/cad_tag_ops_c200`, `42-alone-scripts-mix/default/cad_tag_ops_c500`, `42-alone-scripts-mix/default/cad_tag_p50_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p50_ms_c500`, `42-alone-scripts-mix/default/cad_tag_p999_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p999_ms_c500`, `42-alone-scripts-mix/default/cad_tag_p99_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/nextcloud_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_ops_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_ops_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p50_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p50_ms_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p999_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p999_ms_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p99_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_ops_c200`, `42-alone-scripts-mix/default/nextcloud_ops_c500`, `42-alone-scripts-mix/default/nextcloud_p50_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p50_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p999_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p999_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p99_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p99_over_noscript_c200`, `42-alone-scripts-mix/default/nextcloud_p99_over_noscript_c500`, `42-alone-scripts-mix/default/superset_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/superset_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/superset_ops_c200`, `42-alone-scripts-mix/default/superset_ops_c500`, `42-alone-scripts-mix/default/superset_p50_ms_c200`, `42-alone-scripts-mix/default/superset_p50_ms_c500`, `42-alone-scripts-mix/default/superset_p999_ms_c200`, `42-alone-scripts-mix/default/superset_p999_ms_c500`, `42-alone-scripts-mix/default/superset_p99_ms_c200`, `42-alone-scripts-mix/default/superset_p99_ms_c500`, `43-slab-churn/b100-c10/load_rss_mib`, `43-slab-churn/b100-c10/load_used_mib`, `43-slab-churn/b100-c10/peak_rss_mib`, `43-slab-churn/b100-c10/peak_vs_off`, `43-slab-churn/b100-c10/peak_x_load`, `43-slab-churn/b100-c10/peak_x_load_off`, `43-slab-churn/b100-c10/settled_rss_mib`, `43-slab-churn/b100-c10/settled_used_mib`, `43-slab-churn/b100-c10/settled_x_load`, `43-slab-churn/b100-c20/load_rss_mib`, `43-slab-churn/b100-c20/load_used_mib`, `43-slab-churn/b100-c20/peak_rss_mib`, `43-slab-churn/b100-c20/peak_vs_off`, `43-slab-churn/b100-c20/peak_x_load`, `43-slab-churn/b100-c20/peak_x_load_off`, `43-slab-churn/b100-c20/settled_rss_mib`, `43-slab-churn/b100-c20/settled_used_mib`, `43-slab-churn/b100-c20/settled_x_load`, `43-slab-churn/kb1-c10/load_rss_mib`, `43-slab-churn/kb1-c10/load_used_mib`, `43-slab-churn/kb1-c10/peak_rss_mib`, `43-slab-churn/kb1-c10/peak_vs_off`, `43-slab-churn/kb1-c10/peak_x_load`, `43-slab-churn/kb1-c10/peak_x_load_off`, `43-slab-churn/kb1-c10/settled_rss_mib`, `43-slab-churn/kb1-c10/settled_used_mib`, `43-slab-churn/kb1-c10/settled_x_load`, `43-slab-churn/kb1-c20/load_rss_mib`, `43-slab-churn/kb1-c20/load_used_mib`, `43-slab-churn/kb1-c20/peak_rss_mib`, `43-slab-churn/kb1-c20/peak_vs_off`, `43-slab-churn/kb1-c20/peak_x_load`, `43-slab-churn/kb1-c20/peak_x_load_off`, `43-slab-churn/kb1-c20/settled_rss_mib`, `43-slab-churn/kb1-c20/settled_used_mib`, `43-slab-churn/kb1-c20/settled_x_load`, `43-slab-churn/mixed-c10/load_rss_mib`, `43-slab-churn/mixed-c10/load_used_mib`, `43-slab-churn/mixed-c10/peak_rss_mib`, `43-slab-churn/mixed-c10/peak_x_load`, `43-slab-churn/mixed-c10/settled_rss_mib`, `43-slab-churn/mixed-c10/settled_used_mib`, `43-slab-churn/mixed-c10/settled_x_load`, `43-slab-churn/mixed-c20/load_rss_mib`, `43-slab-churn/mixed-c20/load_used_mib`, `43-slab-churn/mixed-c20/peak_rss_mib`, `43-slab-churn/mixed-c20/peak_x_load`, `43-slab-churn/mixed-c20/settled_rss_mib`, `43-slab-churn/mixed-c20/settled_used_mib`, `43-slab-churn/mixed-c20/settled_x_load`, `43-slab-churn/pass-latency/get_ops_per_s_pass`, `43-slab-churn/pass-latency/get_p999_ms`, `43-slab-churn/pass-latency/get_p99_excess_ms`, `43-slab-churn/pass-latency/get_p99_idle_ms`, `43-slab-churn/pass-latency/get_p99_ms`, `43-slab-churn/pass-latency/get_p99_pass_over_idle`, `43-slab-churn/pass-latency/pass_s`, `43-slab-churn/pass-latency/set_ops_per_s_pass`, `43-slab-churn/pass-latency/set_p999_ms`, `43-slab-churn/pass-latency/set_p99_excess_ms`, `43-slab-churn/pass-latency/set_p99_idle_ms`, `43-slab-churn/pass-latency/set_p99_ms`, `43-slab-churn/pass-latency/set_p99_pass_over_idle`, `43-slab-churn/snapshot/bgsave_rss_mib`, `43-slab-churn/snapshot/final_rss_mib`, `43-slab-churn/snapshot/final_used_mib`, `43-slab-churn/snapshot/final_x_used`, `43-slab-churn/snapshot/load_rss_mib`, `43-slab-churn/snapshot/peak_rss_mib`, `43-slab-churn/snapshot/rewrite_rss_mib`, `44-vector-sets-hnsw/cohere768_100k/bytes_per_vector`, `44-vector-sets-hnsw/cohere768_100k/graph_ready_s`, `44-vector-sets-hnsw/cohere768_100k/recall_at_10`, `44-vector-sets-hnsw/cohere768_100k/vadd_per_s`, `44-vector-sets-hnsw/cohere768_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/cohere768_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/cohere768_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/cohere768_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/cohere768_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/cohere768_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/cohere768_100k/vsim_qps_c1`, `44-vector-sets-hnsw/cohere768_100k/vsim_qps_c50`, `44-vector-sets-hnsw/cohere768_100k/vsim_qps_c8`, `44-vector-sets-hnsw/cohere768_100k_noquant/bytes_per_vector`, `44-vector-sets-hnsw/cohere768_100k_noquant/graph_ready_s`, `44-vector-sets-hnsw/cohere768_100k_noquant/recall_at_10`, `44-vector-sets-hnsw/cohere768_100k_noquant/vadd_per_s`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p50_ms_c1`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p50_ms_c50`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p50_ms_c8`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p99_ms_c1`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p99_ms_c50`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p99_ms_c8`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_qps_c1`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_qps_c50`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_qps_c8`, `44-vector-sets-hnsw/glove100_100k/bytes_per_vector`, `44-vector-sets-hnsw/glove100_100k/graph_ready_s`, `44-vector-sets-hnsw/glove100_100k/recall_at_10`, `44-vector-sets-hnsw/glove100_100k/vadd_per_s`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k/recall_at_10`, `44-vector-sets-hnsw/sift128_100k/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k_default/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k_default/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k_default/recall_at_10`, `44-vector-sets-hnsw/sift128_100k_default/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k_noquant/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k_noquant/recall_at_10`, `44-vector-sets-hnsw/sift128_100k_noquant/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_10k/bytes_per_vector`, `44-vector-sets-hnsw/sift128_10k/graph_ready_s`, `44-vector-sets-hnsw/sift128_10k/recall_at_10`, `44-vector-sets-hnsw/sift128_10k/vadd_per_s`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_1m/bytes_per_vector`, `44-vector-sets-hnsw/sift128_1m/graph_ready_s`, `44-vector-sets-hnsw/sift128_1m/recall_at_10`, `44-vector-sets-hnsw/sift128_1m/vadd_per_s`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c8`, `46-values-near-slab-limits/near-2k/cpu_step_2016_2028`, `46-values-near-slab-limits/near-2k/cpu_us_1900`, `46-values-near-slab-limits/near-2k/cpu_us_2000`, `46-values-near-slab-limits/near-2k/cpu_us_2016`, `46-values-near-slab-limits/near-2k/cpu_us_2028`, `46-values-near-slab-limits/near-2k/cpu_us_2100`, `46-values-near-slab-limits/near-2k/cpu_us_2200`, `46-values-near-slab-limits/near-2k/rss_b_1900`, `46-values-near-slab-limits/near-2k/rss_b_2000`, `46-values-near-slab-limits/near-2k/rss_b_2016`, `46-values-near-slab-limits/near-2k/rss_b_2028`, `46-values-near-slab-limits/near-2k/rss_b_2100`, `46-values-near-slab-limits/near-2k/rss_b_2200`, `46-values-near-slab-limits/near-2k/set_kops_1900`, `46-values-near-slab-limits/near-2k/set_kops_2000`, `46-values-near-slab-limits/near-2k/set_kops_2016`, `46-values-near-slab-limits/near-2k/set_kops_2028`, `46-values-near-slab-limits/near-2k/set_kops_2100`, `46-values-near-slab-limits/near-2k/set_kops_2200`, `46-values-near-slab-limits/near-2k/step_2016_2028`, `46-values-near-slab-limits/near-2k/used_b_1900`, `46-values-near-slab-limits/near-2k/used_b_2000`, `46-values-near-slab-limits/near-2k/used_b_2016`, `46-values-near-slab-limits/near-2k/used_b_2028`, `46-values-near-slab-limits/near-2k/used_b_2100`, `46-values-near-slab-limits/near-2k/used_b_2200`, `46-values-near-slab-limits/near-2k/worst_overhead_pct`, `46-values-near-slab-limits/near-4k/cpu_step_4048_4056`, `46-values-near-slab-limits/near-4k/cpu_step_4064_4072`, `46-values-near-slab-limits/near-4k/cpu_step_4088_4100`, `46-values-near-slab-limits/near-4k/cpu_us_3500`, `46-values-near-slab-limits/near-4k/cpu_us_3600`, `46-values-near-slab-limits/near-4k/cpu_us_3700`, `46-values-near-slab-limits/near-4k/cpu_us_3800`, `46-values-near-slab-limits/near-4k/cpu_us_3900`, `46-values-near-slab-limits/near-4k/cpu_us_4000`, `46-values-near-slab-limits/near-4k/cpu_us_4048`, `46-values-near-slab-limits/near-4k/cpu_us_4056`, `46-values-near-slab-limits/near-4k/cpu_us_4064`, `46-values-near-slab-limits/near-4k/cpu_us_4072`, `46-values-near-slab-limits/near-4k/cpu_us_4088`, `46-values-near-slab-limits/near-4k/cpu_us_4100`, `46-values-near-slab-limits/near-4k/cpu_us_4200`, `46-values-near-slab-limits/near-4k/cpu_us_4300`, `46-values-near-slab-limits/near-4k/cpu_us_4400`, `46-values-near-slab-limits/near-4k/cpu_us_4500`, `46-values-near-slab-limits/near-4k/rss_b_3500`, `46-values-near-slab-limits/near-4k/rss_b_3600`, `46-values-near-slab-limits/near-4k/rss_b_3700`, `46-values-near-slab-limits/near-4k/rss_b_3800`, `46-values-near-slab-limits/near-4k/rss_b_3900`, `46-values-near-slab-limits/near-4k/rss_b_4000`, `46-values-near-slab-limits/near-4k/rss_b_4048`, `46-values-near-slab-limits/near-4k/rss_b_4056`, `46-values-near-slab-limits/near-4k/rss_b_4064`, `46-values-near-slab-limits/near-4k/rss_b_4072`, `46-values-near-slab-limits/near-4k/rss_b_4088`, `46-values-near-slab-limits/near-4k/rss_b_4100`, `46-values-near-slab-limits/near-4k/rss_b_4200`, `46-values-near-slab-limits/near-4k/rss_b_4300`, `46-values-near-slab-limits/near-4k/rss_b_4400`, `46-values-near-slab-limits/near-4k/rss_b_4500`, `46-values-near-slab-limits/near-4k/set_kops_3500`, `46-values-near-slab-limits/near-4k/set_kops_3600`, `46-values-near-slab-limits/near-4k/set_kops_3700`, `46-values-near-slab-limits/near-4k/set_kops_3800`, `46-values-near-slab-limits/near-4k/set_kops_3900`, `46-values-near-slab-limits/near-4k/set_kops_4000`, `46-values-near-slab-limits/near-4k/set_kops_4048`, `46-values-near-slab-limits/near-4k/set_kops_4056`, `46-values-near-slab-limits/near-4k/set_kops_4064`, `46-values-near-slab-limits/near-4k/set_kops_4072`, `46-values-near-slab-limits/near-4k/set_kops_4088`, `46-values-near-slab-limits/near-4k/set_kops_4100`, `46-values-near-slab-limits/near-4k/set_kops_4200`, `46-values-near-slab-limits/near-4k/set_kops_4300`, `46-values-near-slab-limits/near-4k/set_kops_4400`, `46-values-near-slab-limits/near-4k/set_kops_4500`, `46-values-near-slab-limits/near-4k/step_4048_4056`, `46-values-near-slab-limits/near-4k/step_4064_4072`, `46-values-near-slab-limits/near-4k/step_4088_4100`, `46-values-near-slab-limits/near-4k/used_b_3500`, `46-values-near-slab-limits/near-4k/used_b_3600`, `46-values-near-slab-limits/near-4k/used_b_3700`, `46-values-near-slab-limits/near-4k/used_b_3800`, `46-values-near-slab-limits/near-4k/used_b_3900`, `46-values-near-slab-limits/near-4k/used_b_4000`, `46-values-near-slab-limits/near-4k/used_b_4048`, `46-values-near-slab-limits/near-4k/used_b_4056`, `46-values-near-slab-limits/near-4k/used_b_4064`, `46-values-near-slab-limits/near-4k/used_b_4072`, `46-values-near-slab-limits/near-4k/used_b_4088`, `46-values-near-slab-limits/near-4k/used_b_4100`, `46-values-near-slab-limits/near-4k/used_b_4200`, `46-values-near-slab-limits/near-4k/used_b_4300`, `46-values-near-slab-limits/near-4k/used_b_4400`, `46-values-near-slab-limits/near-4k/used_b_4500`, `46-values-near-slab-limits/near-4k/worst_overhead_pct`, `46-values-near-slab-limits/near-max/cpu_step_26192_26208`, `46-values-near-slab-limits/near-max/cpu_us_24000`, `46-values-near-slab-limits/near-max/cpu_us_25000`, `46-values-near-slab-limits/near-max/cpu_us_26000`, `46-values-near-slab-limits/near-max/cpu_us_26192`, `46-values-near-slab-limits/near-max/cpu_us_26208`, `46-values-near-slab-limits/near-max/cpu_us_27000`, `46-values-near-slab-limits/near-max/cpu_us_28000`, `46-values-near-slab-limits/near-max/rss_b_24000`, `46-values-near-slab-limits/near-max/rss_b_25000`, `46-values-near-slab-limits/near-max/rss_b_26000`, `46-values-near-slab-limits/near-max/rss_b_26192`, `46-values-near-slab-limits/near-max/rss_b_26208`, `46-values-near-slab-limits/near-max/rss_b_27000`, `46-values-near-slab-limits/near-max/rss_b_28000`, `46-values-near-slab-limits/near-max/set_kops_24000`, `46-values-near-slab-limits/near-max/set_kops_25000`, `46-values-near-slab-limits/near-max/set_kops_26000`, `46-values-near-slab-limits/near-max/set_kops_26192`, `46-values-near-slab-limits/near-max/set_kops_26208`, `46-values-near-slab-limits/near-max/set_kops_27000`, `46-values-near-slab-limits/near-max/set_kops_28000`, `46-values-near-slab-limits/near-max/step_26192_26208`, `46-values-near-slab-limits/near-max/used_b_24000`, `46-values-near-slab-limits/near-max/used_b_25000`, `46-values-near-slab-limits/near-max/used_b_26000`, `46-values-near-slab-limits/near-max/used_b_26192`, `46-values-near-slab-limits/near-max/used_b_26208`, `46-values-near-slab-limits/near-max/used_b_27000`, `46-values-near-slab-limits/near-max/used_b_28000`, `46-values-near-slab-limits/near-max/worst_overhead_pct`, `49-request-response/tokio4/c16_client_cpus`, `49-request-response/tokio4/c16_ops_per_s`, `49-request-response/tokio4/c16_p50_us`, `49-request-response/tokio4/c16_p99_us`, `49-request-response/tokio4/c16_server_cpus`, `49-request-response/tokio4/c1_client_cpus`, `49-request-response/tokio4/c1_ops_per_s`, `49-request-response/tokio4/c1_p50_us`, `49-request-response/tokio4/c1_p99_us`, `49-request-response/tokio4/c1_server_cpus`, `49-request-response/tokio4/c48_client_cpus`, `49-request-response/tokio4/c48_ops_per_s`, `49-request-response/tokio4/c48_p50_us`, `49-request-response/tokio4/c48_p99_us`, `49-request-response/tokio4/c48_server_cpus`, `49-request-response/tokio4/c4_client_cpus`, `49-request-response/tokio4/c4_ops_per_s`, `49-request-response/tokio4/c4_p50_us`, `49-request-response/tokio4/c4_p99_us`, `49-request-response/tokio4/c4_server_cpus`, `49-request-response/tokio4/c500_client_cpus`, `49-request-response/tokio4/c500_ops_per_s`, `49-request-response/tokio4/c500_p50_us`, `49-request-response/tokio4/c500_p99_us`, `49-request-response/tokio4/c500_server_cpus`, `49-request-response/tokio8/c16_client_cpus`, `49-request-response/tokio8/c16_ops_per_s`, `49-request-response/tokio8/c16_p50_us`, `49-request-response/tokio8/c16_p99_us`, `49-request-response/tokio8/c16_server_cpus`, `49-request-response/tokio8/c1_client_cpus`, `49-request-response/tokio8/c1_ops_per_s`, `49-request-response/tokio8/c1_p50_us`, `49-request-response/tokio8/c1_p99_us`, `49-request-response/tokio8/c1_server_cpus`, `49-request-response/tokio8/c48_client_cpus`, `49-request-response/tokio8/c48_ops_per_s`, `49-request-response/tokio8/c48_p50_us`, `49-request-response/tokio8/c48_p99_us`, `49-request-response/tokio8/c48_server_cpus`, `49-request-response/tokio8/c4_client_cpus`, `49-request-response/tokio8/c4_ops_per_s`, `49-request-response/tokio8/c4_p50_us`, `49-request-response/tokio8/c4_p99_us`, `49-request-response/tokio8/c4_server_cpus`, `49-request-response/tokio8/c500_client_cpus`, `49-request-response/tokio8/c500_ops_per_s`, `49-request-response/tokio8/c500_p50_us`, `49-request-response/tokio8/c500_p99_us`, `49-request-response/tokio8/c500_server_cpus`, `49-request-response/uring4/c16_client_cpus`, `49-request-response/uring4/c16_ops_per_s`, `49-request-response/uring4/c16_p50_us`, `49-request-response/uring4/c16_p99_us`, `49-request-response/uring4/c16_server_cpus`, `49-request-response/uring4/c1_client_cpus`, `49-request-response/uring4/c1_ops_per_s`, `49-request-response/uring4/c1_p50_us`, `49-request-response/uring4/c1_p99_us`, `49-request-response/uring4/c1_server_cpus`, `49-request-response/uring4/c48_client_cpus`, `49-request-response/uring4/c48_ops_per_s`, `49-request-response/uring4/c48_p50_us`, `49-request-response/uring4/c48_p99_us`, `49-request-response/uring4/c48_server_cpus`, `49-request-response/uring4/c4_client_cpus`, `49-request-response/uring4/c4_ops_per_s`, `49-request-response/uring4/c4_p50_us`, `49-request-response/uring4/c4_p99_us`, `49-request-response/uring4/c4_server_cpus`, `49-request-response/uring4/c500_client_cpus`, `49-request-response/uring4/c500_ops_per_s`, `49-request-response/uring4/c500_p50_us`, `49-request-response/uring4/c500_p99_us`, `49-request-response/uring4/c500_server_cpus`, `50-keys-wildcard/uring4/get_max_scan_ms`, `50-keys-wildcard/uring4/get_ops_noscan`, `50-keys-wildcard/uring4/get_ops_scan`, `50-keys-wildcard/uring4/get_p999_noscan_ms`, `50-keys-wildcard/uring4/get_p999_scan_ms`, `50-keys-wildcard/uring4/get_p99_scan_ms`, `50-keys-wildcard/uring4/keys_ms`, `50-keys-wildcard/uring4/keys_scan_ms`, `51-filtered-flat-knn/flat1536/big_c64_lookups_per_s`, `51-filtered-flat-knn/flat1536/big_c64_p99_ms`, `51-filtered-flat-knn/flat1536/big_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/big_c8_p99_ms`, `51-filtered-flat-knn/flat1536/load_docs_per_s`, `51-filtered-flat-knn/flat1536/none_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/none_c8_p99_ms`, `51-filtered-flat-knn/flat1536/small_c64_lookups_per_s`, `51-filtered-flat-knn/flat1536/small_c64_p99_ms`, `51-filtered-flat-knn/flat1536/small_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/small_c8_p99_ms`, `51-filtered-flat-knn/flat1536/used_memory_per_doc`, `51-filtered-flat-knn/flat1536/wrong_top5`, `54-yii2-mutex/uring4/eval_p50_us`, `54-yii2-mutex/uring4/eval_p99_us`, `54-yii2-mutex/uring4/ops_per_s`, `54-yii2-mutex/uring4/server_cpus`, `54-yii2-mutex/uring4/set_p50_us`, `54-yii2-mutex/uring4/set_p99_us`, `56-burst-between-commands/tokio/burst_cpu_us`, `56-burst-between-commands/tokio/burst_reads`, `56-burst-between-commands/tokio/slow_cpu_us`, `56-burst-between-commands/uring/burst_cpu_us`, `56-burst-between-commands/uring/burst_reads`, `56-burst-between-commands/uring/slow_cpu_us`, `63-scripts-one-key/uring2/hot_eval_ops`, `63-scripts-one-key/uring2/hot_eval_p50_us`, `63-scripts-one-key/uring2/hot_eval_p99_us`, `63-scripts-one-key/uring2/hot_evalsha_ops`, `63-scripts-one-key/uring2/hot_evalsha_p50_us`, `63-scripts-one-key/uring2/hot_evalsha_p99_us`, `63-scripts-one-key/uring2/keys_ops`, `63-scripts-one-key/uring2/keys_p50_us`, `63-scripts-one-key/uring2/keys_p99_us`, `63-scripts-one-key/uring2/tags_ops`, `63-scripts-one-key/uring2/tags_p50_us`, `63-scripts-one-key/uring2/tags_p99_us`, `63-scripts-one-key/uring4/hot_eval_ops`, `63-scripts-one-key/uring4/hot_eval_p50_us`, `63-scripts-one-key/uring4/hot_eval_p99_us`, `63-scripts-one-key/uring4/hot_evalsha_ops`, `63-scripts-one-key/uring4/hot_evalsha_p50_us`, `63-scripts-one-key/uring4/hot_evalsha_p99_us`, `63-scripts-one-key/uring4/keys_ops`, `63-scripts-one-key/uring4/keys_p50_us`, `63-scripts-one-key/uring4/keys_p99_us`, `63-scripts-one-key/uring4/tags_ops`, `63-scripts-one-key/uring4/tags_p50_us`, `63-scripts-one-key/uring4/tags_p99_us`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_hits`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_server_us`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_hits`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_server_us`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_hits`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_server_us`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_hits`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_server_us`, `64-ft-and-small-large/gorse-1m/index_bytes_per_doc`, `64-ft-and-small-large/gorse-1m/load_docs_per_s`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_hits`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_server_us`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_hits`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_server_us`, `64-ft-and-small-large/gorse-1m/rec_sort_hits`, `64-ft-and-small-large/gorse-1m/rec_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_sort_server_us`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_hits`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_server_us`, `64-ft-and-small-large/gorse-1m/subset_sort_hits`, `64-ft-and-small-large/gorse-1m/subset_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/subset_sort_server_us`, `64-ft-and-small-large/gorse-1m/u2u_match_hits`, `64-ft-and-small-large/gorse-1m/u2u_match_p50_ms`, `64-ft-and-small-large/gorse-1m/u2u_match_server_us`

