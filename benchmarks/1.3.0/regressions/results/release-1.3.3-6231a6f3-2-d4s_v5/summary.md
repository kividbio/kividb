# Regression suite: release-1.3.3-6231a6f3-2-d4s_v5

Verdict: **ok**

- WARN: candidate was built by rustc 1.100.1 and v1_2_2 by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2
- WARN: candidate_full was built by rustc 1.100.1 and v1_2_2_full by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2

- Machine: Standard_D4s_v5, 4 vCPU, Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz, kernel 7.0.0-1017-azure, glibc 2.39
- CPU: recorded on INTEL(R) XEON(R) PLATINUM 8573C / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz / Intel(R) Xeon(R) Platinum 8473C; now Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz
- calibration (indicative only): 93.7 ms for a fixed sha256 loop, 4 cores
- Client: Python 3.12.3, redis-py 5.2.1
- v1_2_2: `kividb 1.2.2`, sha256 `38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e`, rustc 1.100.0
- candidate: `kividb 1.3.3-rc1 (default build: no Lua, no TLS)`, sha256 `7d33468009e87bdda174fa4469f4320ef3189bb4b520343ad5aa9faecd0ee754`, rustc 1.100.1
- redis: `Redis server v=8.10.2 sha=00000000:1 malloc=jemalloc-5.3.0 bits=64 build=75a9b36b1f0aa00`, sha256 `b0cd304980112fa6cd8dced524fdd6b136fd8efb802f5cf9e81610051a11891c`
- v1_2_2_full: `kividb 1.2.2`, sha256 `ac5e05fe1274fd1167780e512bc03aa103340f42525a2cef4a2a762e47317ad5`, rustc 1.100.0
- candidate_full: `kividb 1.3.3-rc1 (full build: Lua, TLS)`, sha256 `669387fba0067e319fca17d1de0357f0fd33500b4e057412979f637340644726`, rustc 1.100.1
- not run, need more CPUs than this machine's 4 (run them with --min-cpus-only on one that big): 04-long-commands (8), 18-mastodon-feed-fanout (8), 19-hash-memory (8), 20-envoy-ratelimit (8), 31-zset-memory (8), 34-kong-ratelimit (8), 36-litellm-ratelimit (8), 38-centrifuge-history (8), 39-bgsave-strings (8), 40-wp-object-cache (8), 41-ft-hnsw-vs-redis (8), 42-alone-scripts-mix (8), 43-slab-churn (8), 44-vector-sets-hnsw (8), 46-values-near-slab-limits (8), 49-request-response (8), 50-keys-wildcard (8), 51-filtered-flat-knn (8), 54-yii2-mutex (8), 56-burst-between-commands (8), 63-scripts-one-key (8), 64-ft-and-small-large (8)
- candidate commit: `6231a6f30205594dcfc5e69cafe5fe2f2ecb58fd`
- date: 2026-12-31; FULL=1, SCALE=1
- run time: 01-scan-match 113s, 02-growth-ping 687s, 03-give-back 197s, 05-stream-memory 108s, 06-stream-consumers 27s, 07-save-ping 10s, 08-ft-info 59s, 09-vector-sets 186s, 10-redisvl 13s, 11-migrate-conns 2s, 12-search-fanout 3s, 13-cluster-reshard 387s, 14-sinter-big-small 351s, 15-brpop-many-keys 331s, 16-random-sample 66s, 17-set-memory 262s, 21-list-memory 241s, 22-scan-large-count 40s, 23-pubsub-pattern-fanout 135s, 24-snapshot-size 428s, 25-centrifuge-scripts-publish 362s, 26-vector-sets-ann 563s, 27-ratelimit-restarted 760s, 28-ft-hnsw 561s, 29-unpipelined-commands 964s, 30-script-call-cost 549s, 32-default-threads 672s, 33-ft-aggregate-groupby 141s, 35-tokio-pipelined-reads 117s, 37-zrandmember-by-count 131s, 45-json-embedding-memory 99s, 47-bgsave-collections 263s, 48-zset-rank-range 68s, 52-small-lists-memory 286s, 53-large-string-writes 20s, 55-idle-connection-memory 94s, 57-xinfo-stream-nodes 51s, 58-rss-per-key 148s, 59-zremrangebylex 26s, 60-instruction-counts 1110s, 61-eviction-soak 1361s, 62-probabilistic-types 385s

Host speed (this host vs the recorded one; 1.00 = same, below 1 = slower), from v1.2.2 measured in both sessions: global 1.02x over 365 metrics
- 01-scan-match/default: 1.18x (8 metrics)
- 02-growth-ping/ex17m: 1.02x (1 metrics, too few: the recording host's factor is used)
- 02-growth-ping/tokio: 1.03x (1 metrics, too few: the recording host's factor is used)
- 02-growth-ping/uring1: 1.06x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/churn: 0.95x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/hashdel: 1.01x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/hdel: 1.08x (1 metrics, too few: the recording host's factor is used)
- 05-stream-memory/one1m: 1.03x (1 metrics, too few: the recording host's factor is used)
- 05-stream-memory/shapes: 1.01x (6 metrics)
- 06-stream-consumers/pel: 0.97x (8 metrics)
- 07-save-ping/tokio1: 1.00x (1 metrics, too few: the recording host's factor is used)
- 08-ft-info/ftinfo: 1.00x (6 metrics)
- 09-vector-sets/bin_768_50k: 1.16x (2 metrics, too few: the recording host's factor is used)
- 09-vector-sets/f32_768_10k: 0.99x (3 metrics)
- 09-vector-sets/q8_768_10k: 0.99x (3 metrics)
- 09-vector-sets/q8_768_50k: 1.04x (2 metrics, too few: the recording host's factor is used)
- 11-migrate-conns/migrate: 0.99x (1 metrics, too few: the recording host's factor is used)
- 12-search-fanout/cluster3: 0.90x (1 metrics, too few: the recording host's factor is used)
- 13-cluster-reshard/reshard1000: 1.19x (2 metrics, too few: the recording host's factor is used)
- 14-sinter-big-small/default: 1.19x (14 metrics)
- 14-sinter-big-small/n20m: 1.07x (7 metrics)
- 14-sinter-big-small/sunion: 1.07x (1 metrics, too few: the recording host's factor is used)
- 16-random-sample/n100: 1.07x (12 metrics)
- 16-random-sample/n10k: 1.09x (12 metrics)
- 16-random-sample/n1m: 1.03x (12 metrics)
- 17-set-memory/ints: 1.19x (8 metrics)
- 17-set-memory/strings: 1.63x (8 metrics)
- 21-list-memory/packed: 1.01x (4 metrics)
- 21-list-memory/plain: 1.00x (4 metrics)
- 21-list-memory/short: 1.01x (4 metrics)
- 22-scan-large-count/t4: 1.10x (3 metrics)
- 23-pubsub-pattern-fanout/channel: 1.02x (2 metrics, too few: the recording host's factor is used)
- 23-pubsub-pattern-fanout/pattern: 0.94x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/coll-default: 1.13x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/coll-yes: 1.14x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/issue-default: 0.93x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/issue-yes: 1.03x (2 metrics, too few: the recording host's factor is used)
- 25-centrifuge-scripts-publish/publish: 1.00x (2 metrics, too few: the recording host's factor is used)
- 25-centrifuge-scripts-publish/scripts: 0.95x (2 metrics, too few: the recording host's factor is used)
- 26-vector-sets-ann/cohere768_100k: 1.05x (4 metrics)
- 26-vector-sets-ann/glove100_100k: 1.12x (4 metrics)
- 27-ratelimit-restarted/t2: 1.04x (5 metrics)
- 28-ft-hnsw/beside: 0.94x (2 metrics, too few: the recording host's factor is used)
- 28-ft-hnsw/pipeline: 1.05x (4 metrics)
- 28-ft-hnsw/pipeline-n3: 1.04x (4 metrics)
- 30-script-call-cost/scripts: 0.94x (12 metrics)
- 32-default-threads/shared: 1.04x (8 metrics)
- 33-ft-aggregate-groupby/docs2m: 1.02x (4 metrics)
- 35-tokio-pipelined-reads/tokio: 1.12x (3 metrics)
- 37-zrandmember-by-count/n100k: 0.95x (22 metrics)
- 37-zrandmember-by-count/n1k: 0.95x (22 metrics)
- 37-zrandmember-by-count/n1m: 0.91x (22 metrics)
- 45-json-embedding-memory/flat: 1.02x (1 metrics, too few: the recording host's factor is used)
- 45-json-embedding-memory/hnsw: 1.05x (1 metrics, too few: the recording host's factor is used)
- 45-json-embedding-memory/plain: 1.74x (1 metrics, too few: the recording host's factor is used)
- 48-zset-rank-range/n100k: 0.99x (15 metrics)
- 48-zset-rank-range/n1k: 0.95x (15 metrics)
- 48-zset-rank-range/n1m: 1.14x (15 metrics)
- 52-small-lists-memory/load: 2.07x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/load-batch: 1.40x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/size32: 1.60x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/size64: 1.21x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/timeline: 1.22x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/tiny: 1.90x (1 metrics, too few: the recording host's factor is used)
- 53-large-string-writes/s64m: 1.04x (14 metrics)
- 55-idle-connection-memory/tokio-idle: 0.54x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/tokio-ping: 1.02x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/uring-idle: 1.22x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/uring-ping: 1.07x (1 metrics, too few: the recording host's factor is used)
- 57-xinfo-stream-nodes/s1m: 1.00x (10 metrics)
- 59-zremrangebylex/n100k: 0.96x (4 metrics)
- 59-zremrangebylex/n10k: 1.10x (4 metrics)
- 59-zremrangebylex/n1m: 1.06x (4 metrics)
- recorded on Standard_D4s_v5 / ?: 1.01x (40 metrics)
- recorded on Standard_D4s_v5 / INTEL(R) XEON(R) PLATINUM 8573C: 0.95x (98 metrics)
- recorded on Standard_D4s_v5 / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz: 1.04x (227 metrics)

Metrics whose own v1.2.2 factor differs from their group's by more than 1.3x (rule applied in brackets):

- 08-ft-info/ftinfo/set_rps_beside_ft_info: own 0.74x, group 1.00x (group)
- 16-random-sample/n10k/hrandfield_10_us: own 1.46x, group 1.09x (own-capped)
- 16-random-sample/n10k/hrandfield_1_us: own 1.58x, group 1.09x (own-capped)
- 16-random-sample/n10k/hrandfield_none_us: own 1.43x, group 1.09x (own-capped)
- 16-random-sample/n10k/zrandmember_none_us: own 1.43x, group 1.09x (own-capped)
- 16-random-sample/n1m/hrandfield_none_us: own 1.45x, group 1.03x (own-capped)
- 37-zrandmember-by-count/n1k/c1_srv_us: own 0.58x, group 0.95x (own-slower)
- 37-zrandmember-by-count/n1k/c1_ws_srv_us: own 1.26x, group 0.95x (own-capped)
- 37-zrandmember-by-count/n1k/m10_srv_us: own 0.72x, group 0.95x (own-slower)
- 37-zrandmember-by-count/n1k/none_srv_us: own 0.66x, group 0.95x (own-slower)

## Judged again beside v1.3.2

v1.3.2 (its release tarball, rustc 1.100.1) and the candidate in turn on this machine, 5 rounds, 1139 s. A failed row is cleared if the candidate's median is within the row's own limit of v1.3.2's. Any row fails that is past its limit, or 2% or more worse by the median with the two ranges apart.

| row | first judgement | v1.3.2 (range) | candidate (range) | the candidate is | second judgement | result |
|---|---|---:|---:|---:|---|---|
| 27-ratelimit-restarted/t2/set_p100_per_s | pass | 1,734,081 (1,717,733 to 1,768,078) | 1,734,906 (1,671,694 to 1,762,180) | 0.1% better | within its limit of 10% | pass |
| 27-ratelimit-restarted/t2/set_p16_per_s | pass | 1,251,479 (1,234,657 to 1,278,522) | 1,267,591 (1,220,438 to 1,286,043) | 1.3% better | within its limit of 10% | pass |
| 35-tokio-pipelined-reads/tokio/set_1k_p16_per_s | pass | 636,155 (631,898 to 639,667) | 639,521 (638,244 to 640,727) | 0.5% better | within its limit of 10% | pass |
| 35-tokio-pipelined-reads/tokio/set_4k_p32_per_s | pass | 278,421 (276,013 to 278,869) | 275,721 (274,114 to 280,361) | 1.0% worse | within its limit of 10% | pass |

## 01-scan-match

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | dbsize | keys | 2,002,003 | 2,002,003 | 2,002,003 | 2,002,003 | bound: == 2,002,003 | pass |
| default | hscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | hscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | hscan_match_c1000_ms | ms | 399.8 | 13.71 | 30.50 | 428.0 | rel: <= 490.0 (35% over 363.0, recorded 428.0 scaled by host speed 1.18x (group)) | pass |
| default | keys_schedule_ms | ms | 114.4 | 46.33 | 111.4 | 60.44 | rel: <= 56.38 (10% over 51.26, recorded 60.44 scaled by host speed 1.18x (group)) | pass |
| default | keys_schedule_returned | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_all_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_all_c1000_distinct | keys | 2,002,003 | 2,002,003 | 2,002,003 | 2,002,003 | bound: == 2,002,003 | pass |
| default | scan_all_c1000_ms | ms | 3,216 | 1,797 | 2,088 | 2,180 | rel: <= 2,034 (10% over 1,849, recorded 2,180 scaled by host speed 1.18x (group))<br>ratio: gain over v1.2.2 1.79x >= 1.00x (60% of recorded 1.66x)<br>vs_redis: 0.86x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_infix_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_infix_c1000_distinct | keys | 1,112,222 | 1,112,222 | 1,112,222 | 1,112,222 | bound: == 1,112,222 | pass |
| default | scan_infix_c1000_ms | ms | 2,461 | 1,082 | 1,644 | 1,494 | rel: <= 1,394 (10% over 1,267, recorded 1,494 scaled by host speed 1.18x (group))<br>ratio: gain over v1.2.2 2.27x >= 1.08x (60% of recorded 1.80x)<br>vs_redis: 0.66x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_match_c10000_calls | calls | 193.0 | 193.0 | 201.0 | 193.0 | info | info |
| default | scan_match_c10000_distinct | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_match_c10000_ms | ms | 667.3 | 99.50 | 324.3 | 238.9 | rel: <= 222.9 (10% over 202.6, recorded 238.9 scaled by host speed 1.18x (group))<br>ratio: gain over v1.2.2 6.71x >= 2.07x (60% of recorded 3.45x)<br>vs_redis: 0.31x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_match_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_match_c1000_distinct | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_match_c1000_ms | ms | 1,273 | 181.5 | 437.5 | 406.2 | rel: <= 379.0 (10% over 344.5, recorded 406.2 scaled by host speed 1.18x (group))<br>ratio: gain over v1.2.2 7.01x >= 2.47x (60% of recorded 4.12x)<br>vs_redis: 0.41x Redis <= 1.3x | pass<br>pass<br>pass |
| default | sscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | sscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | sscan_match_c1000_ms | ms | 660.8 | 13.00 | 24.70 | 1,093 | rel: <= 1,252 (35% over 927.2, recorded 1,093 scaled by host speed 1.18x (group)) | pass |
| default | zscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | zscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | zscan_match_c1000_ms | ms | 634.0 | 13.52 | 27.35 | 829.5 | rel: <= 949.8 (35% over 703.5, recorded 829.5 scaled by host speed 1.18x (group)) | pass |

## 02-growth-ping

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ex17m | dbsize | keys | 17,500,000 | 17,500,000 | 17,500,000 | 17,500,000 | bound: == 17,500,000 | pass |
| ex17m | load_s | s | 142.6 | 139.9 | 143.8 | 143.2 | rel: <= 155.9 (10% over 141.7, recorded 143.2 scaled by host speed 1.01x (host)) | pass |
| ex17m | ping_max_ms | ms | 148.0 | 8.89 | 9.46 | 17.02 | rel: <= 25.53 (50% over 17.02, Redis 9.46 + 10) | pass |
| ex17m | ping_p99_ms | ms | 3.17 | 2.8 | 1.74 | 3.64 | rel: <= 11.74 (50% over 3.64, Redis 1.74 + 10) | pass |
| ex17m | pings | pings | 123,842 | 126,427 | 132,580 | 120,736 | info | info |
| ex17m | pings_over_10ms | pings | 66.00 | 0 | 0 | 14.00 | info | info |
| ex17m | rss_loaded_mib | MiB | 1,509 | 1,508 | 2,084 | 1,507 | rel: <= 1,583 (5% over 1,507) | pass |
| ex17m | used_memory_mib | MiB | 1,613 | 1,613 | 2,027 | 1,613 | rel: <= 1,694 (5% over 1,613) | pass |
| tokio | dbsize | keys | 8,000,000 | 8,000,000 | 8,000,000 | 8,000,000 | bound: == 8,000,000 | pass |
| tokio | load_s | s | 49.74 | 51.56 | 50.11 | 50.84 | rel: <= 55.36 (10% over 50.32, recorded 50.84 scaled by host speed 1.01x (host)) | pass |
| tokio | ping_max_ms | ms | 136.1 | 7.62 | 5.78 | 9.66 | rel: <= 15.78 (50% over 9.66, Redis 5.78 + 10)<br>ratio: gain over v1.2.2 17.86x >= 6.96x (60% of recorded 11.61x) | pass<br>pass |
| tokio | ping_p99_ms | ms | 2.16 | 1.61 | 1.13 | 3.03 | rel: <= 11.13 (50% over 3.03, Redis 1.13 + 10) | pass |
| tokio | pings | pings | 45,207 | 47,745 | 47,698 | 44,740 | info | info |
| tokio | pings_over_10ms | pings | 25.00 | 0 | 0 | 0 | info | info |
| tokio | rss_loaded_mib | MiB | 524.3 | 526.3 | 551.8 | 525.0 | rel: <= 551.3 (5% over 525.0) | pass |
| tokio | used_memory_mib | MiB | 511.4 | 511.5 | 534.7 | 511.4 | rel: <= 537.0 (5% over 511.4) | pass |
| uring1 | dbsize | keys | 8,000,000 | 8,000,000 | - | 8,000,000 | bound: == 8,000,000 | pass |
| uring1 | load_s | s | 50.32 | 49.44 | - | 55.60 | rel: <= 60.55 (10% over 55.04, recorded 55.60 scaled by host speed 1.01x (host)) | pass |
| uring1 | ping_max_ms | ms | 68.60 | 2.14 | - | 20.83 | rel: <= 31.25 (50% over 20.83)<br>ratio: gain over v1.2.2 31.98x >= 2.09x (60% of recorded 3.49x) | pass<br>pass |
| uring1 | ping_p99_ms | ms | 0.486 | 0.849 | - | 1.54 | rel: <= 2.32 (50% over 1.54) | pass |
| uring1 | pings | pings | 47,233 | 47,224 | - | 51,940 | info | info |
| uring1 | pings_over_10ms | pings | 28.00 | 0 | - | 2 | info | info |
| uring1 | rss_loaded_mib | MiB | 524.4 | 526.0 | - | 524.5 | rel: <= 550.7 (5% over 524.5) | pass |
| uring1 | used_memory_mib | MiB | 511.5 | 511.6 | - | 511.6 | rel: <= 537.2 (5% over 511.6) | pass |

## 03-give-back

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| churn | delete_ms | ms | 1,612 | 1,469 | 1,487 | 1,538 | info | info |
| churn | rss_after_15s_mib | MiB | 464.8 | 379.1 | 617.1 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_after_1_5s_mib | MiB | 464.8 | 379.1 | 738.2 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_after_5s_mib | MiB | 464.8 | 379.1 | 674.2 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_loaded_mib | MiB | 788.7 | 684.3 | 746.4 | 789.3 | rel: <= 828.8 (5% over 789.3) | pass |
| churn | rss_start_mib | MiB | 12.52 | 15.02 | 12.74 | 12.73 | info | info |
| churn | used_after_mib | MiB | 372.0 | 333.2 | 361.8 | 372.1 | info | info |
| churn | used_loaded_mib | MiB | 742.5 | 665.1 | 719.1 | 742.6 | rel: <= 779.7 (5% over 742.6) | pass |
| hashdel | delete_ms | ms | 129.8 | 86.72 | 307.8 | 134.4 | info | info |
| hashdel | rss_after_15s_mib | MiB | 195.9 | 15.60 | 24.60 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hashdel | rss_after_1_5s_mib | MiB | 195.9 | 15.60 | 76.40 | 13.60 | rel: <= 18.60 (25% over 13.60, +5)<br>ratio: gain over v1.2.2 12.56x >= 8.66x (60% of recorded 14.44x) | pass<br>pass |
| hashdel | rss_after_5s_mib | MiB | 195.9 | 15.60 | 76.40 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hashdel | rss_loaded_mib | MiB | 369.1 | 100.1 | 124.4 | 369.9 | rel: <= 388.4 (5% over 369.9) | pass |
| hashdel | rss_start_mib | MiB | 12.43 | 14.86 | 12.55 | 13.28 | info | info |
| hashdel | used_after_mib | MiB | 1.36 | 1.38 | 0.846 | 1.39 | info | info |
| hashdel | used_loaded_mib | MiB | 295.9 | 86.13 | 109.3 | 295.9 | rel: <= 310.7 (5% over 295.9) | pass |
| hdel | delete_ms | ms | 1,241 | 1,058 | 1,204 | 1,344 | info | info |
| hdel | rss_after_15s_mib | MiB | 73.90 | 15.80 | 13.60 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hdel | rss_after_1_5s_mib | MiB | 73.90 | 15.80 | 39.30 | 13.60 | rel: <= 18.60 (25% over 13.60, +5)<br>ratio: gain over v1.2.2 4.68x >= 3.27x (60% of recorded 5.45x) | pass<br>pass |
| hdel | rss_after_5s_mib | MiB | 73.90 | 15.80 | 28.10 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hdel | rss_loaded_mib | MiB | 137.4 | 47.40 | 47.24 | 138.2 | rel: <= 145.1 (5% over 138.2) | pass |
| hdel | rss_start_mib | MiB | 12.39 | 14.92 | 12.52 | 13.18 | info | info |
| hdel | used_after_mib | MiB | 1.36 | 1.37 | 0.846 | 1.39 | info | info |
| hdel | used_loaded_mib | MiB | 132.8 | 33.24 | 29.51 | 132.8 | rel: <= 139.5 (5% over 132.8) | pass |

## 05-stream-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| one1m | one_field_bytes_per_entry | B | 158.4 | 6.3 | 13.10 | 6.23 | rel: <= 7.23 (5% over 6.23, +1)<br>ratio: gain over v1.2.2 25.13x >= 15.26x (60% of recorded 25.43x) | pass<br>pass |
| one1m | one_field_load_s | s | 8.1 | 7.98 | 8.08 | 8.19 | info | info |
| one1m | one_field_rss_mib | MiB | 195.8 | 21.70 | 25.30 | 20.71 | rel: <= 25.71 (5% over 20.71, +5)<br>ratio: gain over v1.2.2 9.02x >= 5.67x (60% of recorded 9.45x) | pass<br>pass |
| one1m | one_field_used_mib | MiB | 152.4 | 7.34 | 13.29 | 7.33 | info | info |
| shapes | shared5_bytes_per_entry | B | 478.4 | 14.91 | 26.16 | 14.65 | rel: <= 15.65 (5% over 14.65, +1)<br>ratio: gain over v1.2.2 32.07x >= 19.59x (60% of recorded 32.65x) | pass<br>pass |
| shapes | shared5_load_s | s | 2.72 | 2.65 | 2.72 | 2.66 | info | info |
| shapes | unique5_bytes_per_entry | B | 478.4 | 54.01 | 75.30 | 54.01 | rel: <= 56.71 (5% over 54.01, +1)<br>ratio: gain over v1.2.2 8.86x >= 5.32x (60% of recorded 8.86x) | pass<br>pass |
| shapes | unique5_load_s | s | 2.8 | 2.76 | 2.78 | 2.76 | info | info |
| shapes | val200_bytes_per_entry | B | 350.9 | 216.5 | 216.3 | 216.5 | rel: <= 227.3 (5% over 216.5, +1)<br>ratio: gain over v1.2.2 1.62x >= 0.97x (60% of recorded 1.62x) | pass<br>pass |
| shapes | val200_load_s | s | 1.48 | 1.49 | 1.49 | 1.53 | info | info |
| shapes | xadd5_rps | req/s | 335,570 | 589,623 | 500,000 | 535,332 | rel: >= 461,207 (15% under 542,597, recorded 535,332 scaled by host speed 1.01x (group)) | pass |
| shapes | xrange5_count10_rps | req/s | 83,195 | 86,034 | 131,176 | 86,381 | rel: >= 74,420 (15% under 87,553, recorded 86,381 scaled by host speed 1.01x (group)) | pass |
| shapes | xrange_one_id_rps | req/s | 514,403 | 510,204 | 449,640 | 443,262 | rel: >= 381,886 (15% under 449,278, recorded 443,262 scaled by host speed 1.01x (group)) | pass |

## 06-stream-consumers

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| pel | pending_bytes_per_entry | B | 116.5 | 122.6 | 166.7 | 122.3 | rel: <= 128.4 (5% over 122.3, +2) | pass |
| pel | xadd_other_stream_max_ms | ms | 137.5 | 2.81 | 0.439 | 0.471 | info | info |
| pel | xadd_other_stream_rps | req/s | 93,110 | 131,752 | 142,248 | 104,384 | rel: >= 75,907 (25% under 101,209, recorded 104,384 scaled by host speed 0.97x (group)) | pass |
| pel | xadd_polled_stream_max_ms | ms | 97.22 | 0.775 | 0.583 | 0.823 | info | info |
| pel | xadd_polled_stream_rps | req/s | 41,391 | 121,139 | 141,945 | 117,371 | rel: >= 85,350 (25% under 113,801, recorded 117,371 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 2.93x >= 1.65x (60% of recorded 2.74x) | pass<br>pass |
| pel | xinfo_consumers_ms | ms | 75.87 | 0.363 | 0.358 | 0.395 | rel: <= 0.908 (50% over 0.408, +0.5, recorded 0.395 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 209.18x >= 98.93x (60% of recorded 164.88x) | pass<br>pass |
| pel | xinfo_polls | calls | 15.00 | 34.00 | 32.00 | 42.00 | bound: >= 5 | pass |
| pel | xpending_c50_ms | ms | 1.63 | 0.087 | 0.0866 | 0.11 | rel: <= 0.614 (50% over 0.114, +0.5, recorded 0.11 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 18.70x >= 8.76x (60% of recorded 14.60x) | pass<br>pass |
| pel | xpending_summary_ms | ms | 6.64 | 0.173 | 0.165 | 0.193 | rel: <= 0.699 (50% over 0.199, +0.5, recorded 0.193 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 38.47x >= 23.61x (60% of recorded 39.34x) | pass<br>pass |
| pel | xreadgroup_c50_history_ms | ms | 1.57 | 0.105 | 0.103 | 0.133 | rel: <= 0.637 (50% over 0.137, +0.5, recorded 0.133 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 15.01x >= 7.21x (60% of recorded 12.02x) | pass<br>pass |

## 07-save-ping

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio1 | ping_during_save_max_ms | ms | 340.8 | 2 | 557.1 | 2.19 | bound: <= 20.00 | pass |
| tokio1 | ping_during_save_ms | ms | 331.9 | 1.07 | 542.5 | 1.48 | bound: <= 20.00 | pass |
| tokio1 | save_ms | ms | 332.4 | 347.2 | 543.1 | 339.4 | info | info |

## 08-ft-info

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ftinfo | ft_info_polls_per_s | calls/s | 18.19 | 14,121 | - | 15,600 | info | info |
| ftinfo | ft_info_text_ms | ms | 115.8 | 0.104 | - | 0.12 | rel: <= 0.621 (50% over 0.121, +0.5, recorded 0.12 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 1117.11x >= 580.04x (60% of recorded 966.74x) | pass<br>pass |
| ftinfo | ft_info_vec_ms | ms | 115.8 | 0.105 | - | 0.125 | rel: <= 0.625 (50% over 0.125, +0.5, recorded 0.125 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 1099.49x >= 561.09x (60% of recorded 935.15x) | pass<br>pass |
| ftinfo | hset_vec_doc_rps | req/s | 104,312 | 126,636 | - | 107,797 | rel: >= 91,210 (15% under 107,306, recorded 107,797 scaled by host speed 1.00x (group)) | pass |
| ftinfo | populate_s | s | 2.13 | 1.93 | - | 2.09 | info | info |
| ftinfo | set_rps_beside_ft_info | req/s | 84.20 | 56,025 | - | 47,430 | rel: >= 37,771 (20% under 47,214, recorded 47,430 scaled by host speed 1.00x (group)) | pass |
| ftinfo | vec_doc_bytes | B | 474.5 | 317.2 | - | 494.1 | rel: <= 518.9 (5% over 494.1, +4) | pass |

## 09-vector-sets

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| bin_768_50k | bytes_per_vector | B | 3,168 | 551.6 | 854.1 | 551.9 | rel: <= 579.5 (5% over 551.9)<br>ratio: gain over v1.2.2 5.74x >= 3.44x (60% of recorded 5.74x) | pass<br>pass |
| bin_768_50k | recall_at_10 | ratio | 1 | 0.103 | 0.107 | 0.103 | rel: >= 0.101 (2% under 0.103) | pass |
| bin_768_50k | vadd_per_s | VADD/s | 95,783 | 11,497 | 5,909 | 10,763 | info | info |
| bin_768_50k | vsim_qps | q/s | 111.6 | 13,401 | 7,806 | 12,563 | info | info |
| f32_768_10k | recall_at_10 | ratio | 1 | 1 | 1 | 1 | rel: >= 0.98 (2% under 1) | pass |
| f32_768_10k | vadd_per_s | VADD/s | 66,362 | 7,019 | 2,258 | 7,101 | rel: >= 5,288 (25% under 7,051, recorded 7,101 scaled by host speed 0.99x (group)) | pass |
| f32_768_10k | vsim_p50_ms | ms | 2.43 | 0.389 | 0.432 | 0.401 | info | info |
| f32_768_10k | vsim_qps | q/s | 907.1 | 7,323 | 6,104 | 6,954 | rel: >= 5,179 (25% under 6,905, recorded 6,954 scaled by host speed 0.99x (group)) | pass |
| q8_768_10k | recall_at_10 | ratio | 1 | 0.972 | 0.972 | 0.972 | rel: >= 0.953 (2% under 0.972) | pass |
| q8_768_10k | vadd_per_s | VADD/s | 65,927 | 12,176 | 3,795 | 12,202 | rel: >= 9,079 (25% under 12,106, recorded 12,202 scaled by host speed 0.99x (group)) | pass |
| q8_768_10k | vsim_p50_ms | ms | 2.37 | 0.178 | 0.296 | 0.261 | info | info |
| q8_768_10k | vsim_qps | q/s | 921.5 | 12,540 | 7,673 | 11,876 | rel: >= 8,837 (25% under 11,782, recorded 11,876 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 13.61x >= 7.74x (60% of recorded 12.89x) | pass<br>pass |
| q8_768_50k | bytes_per_vector | B | 3,168 | 1,255 | 1,526 | 1,255 | rel: <= 1,318 (5% over 1,255)<br>ratio: gain over v1.2.2 2.52x >= 1.51x (60% of recorded 2.52x) | pass<br>pass |
| q8_768_50k | recall_at_10 | ratio | 1 | 0.964 | 0.963 | 0.964 | rel: >= 0.945 (2% under 0.964) | pass |
| q8_768_50k | vadd_per_s | VADD/s | 76,366 | 9,755 | 3,655 | 8,636 | info | info |
| q8_768_50k | vsim_qps | q/s | 111.4 | 10,227 | 6,719 | 8,031 | info | info |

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
| migrate | migrate_ms | ms | 0.161 | 0.105 | 0.0844 | 0.105 | info | info |
| migrate | target_connections | connections | 2,000 | 1 | 1 | 1 | bound: <= 3 | pass |

## 12-search-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| cluster3 | peer_connections_max | connections | 2,000 | 6 | - | 1 | bound: <= 20.00 | pass |
| cluster3 | peer_kept_clients_max | clients | 0 | 7 | - | 2 | info | info |
| cluster3 | searches_per_s | searches/s | 4,046 | 7,672 | - | 5,772 | rel: >= 4,373 (25% under 5,831, recorded 5,772 scaled by host speed 1.01x (host)) | pass |
| cluster3 | searches_wrong_count | searches | 0 | 0 | - | 0 | bound: == 0 | pass |

## 13-cluster-reshard

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| reshard1000 | cluster_check_failed | - | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| reshard1000 | keys_after | keys | 3,000,000 | 3,000,000 | 3,000,000 | 3,000,000 | bound: == 3,000,000 | pass |
| reshard1000 | keys_moved | keys | 183,078 | 183,078 | 183,078 | 183,078 | bound: == 183,078 | pass |
| reshard1000 | load_s | s | 23.86 | 23.77 | 23.75 | 24.21 | info | info |
| reshard1000 | reshard_gate_s | s | 276.7 | 24.66 | 6.43 | - | vs_v1_2_2: 0.09x v1.2.2 <= 0.1x | pass |
| reshard1000 | reshard_s | s | 276.7 | 24.66 | 6.43 | 25.30 | info | info |

## 14-sinter-big-small

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | 1m_big_card | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| default | 1m_sdiff_small_big_ms | ms | 53.48 | 1.86 | 2.46 | 1.95 | rel: <= 3.64 (50% over 1.64, +2, recorded 1.95 scaled by host speed 1.19x (group))<br>ratio: gain over v1.2.2 28.72x >= 21.50x (60% of recorded 35.83x)<br>vs_redis: 0.76x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sdiff_small_big_reply | members | 1,999 | 1,999 | 1,999 | 1,999 | bound: == 1,999 | pass |
| default | 1m_sdiffstore_big_small_ms | ms | 200.3 | 96.48 | 240.5 | 253.6 | rel: <= 265.8 (25% over 212.6, recorded 253.6 scaled by host speed 1.19x (group)) | pass |
| default | 1m_sdiffstore_big_small_reply | members | 997,903 | 997,903 | 997,903 | 997,903 | bound: == 997,903 | pass |
| default | 1m_sinter_big_small_ms | ms | 67.58 | 1.96 | 2.46 | 2.33 | rel: <= 3.95 (50% over 1.95, +2, recorded 2.33 scaled by host speed 1.19x (group))<br>ratio: gain over v1.2.2 34.56x >= 24.66x (60% of recorded 41.11x)<br>vs_redis: 0.79x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sinter_big_small_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sinter_small_big_ms | ms | 51.90 | 1.91 | 2.26 | 2.09 | rel: <= 3.75 (50% over 1.75, +2, recorded 2.09 scaled by host speed 1.19x (group))<br>ratio: gain over v1.2.2 27.15x >= 19.93x (60% of recorded 33.21x)<br>vs_redis: 0.84x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sinter_small_big_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sintercard_limit_ms | ms | 69.64 | 0.0532 | 0.058 | 0.0547 | rel: <= 2.05 (50% over 0.0458, +2, recorded 0.0547 scaled by host speed 1.19x (group)) | pass |
| default | 1m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| default | 1m_sintercard_ms | ms | 69.84 | 0.253 | 0.464 | 0.184 | rel: <= 2.15 (50% over 0.154, +2, recorded 0.184 scaled by host speed 1.19x (group)) | pass |
| default | 1m_sintercard_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sinterstore_ms | ms | 67.84 | 0.319 | 0.88 | 0.3 | rel: <= 2.25 (50% over 0.252, +2, recorded 0.3 scaled by host speed 1.19x (group)) | pass |
| default | 1m_sinterstore_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 5m_big_card | members | 5,000,000 | 5,000,000 | 5,000,000 | 5,000,000 | bound: == 5,000,000 | pass |
| default | 5m_sdiff_small_big_ms | ms | 428.9 | 2.03 | 3.9 | 2.03 | rel: <= 3.7 (50% over 1.7, +2, recorded 2.03 scaled by host speed 1.19x (group))<br>ratio: gain over v1.2.2 210.98x >= 132.00x (60% of recorded 220.01x)<br>vs_redis: 0.52x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sdiff_small_big_reply | members | 1,998 | 1,998 | 1,998 | 1,998 | bound: == 1,998 | pass |
| default | 5m_sdiffstore_big_small_ms | ms | 1,525 | 708.4 | 1,726 | 1,424 | rel: <= 1,492 (25% over 1,194, recorded 1,424 scaled by host speed 1.19x (group)) | pass |
| default | 5m_sdiffstore_big_small_reply | members | 4,997,902 | 4,997,902 | 4,997,902 | 4,997,902 | bound: == 4,997,902 | pass |
| default | 5m_sinter_big_small_ms | ms | 511.2 | 2.1 | 3.37 | 2.22 | rel: <= 3.86 (50% over 1.86, +2, recorded 2.22 scaled by host speed 1.19x (group))<br>ratio: gain over v1.2.2 242.95x >= 145.00x (60% of recorded 241.66x)<br>vs_redis: 0.62x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sinter_big_small_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sinter_small_big_ms | ms | 432.1 | 2.07 | 3.23 | 2.06 | rel: <= 3.73 (50% over 1.73, +2, recorded 2.06 scaled by host speed 1.19x (group))<br>ratio: gain over v1.2.2 209.06x >= 130.08x (60% of recorded 216.80x)<br>vs_redis: 0.64x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sinter_small_big_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sintercard_limit_ms | ms | 510.1 | 0.0775 | 0.115 | 0.0539 | rel: <= 2.05 (50% over 0.0452, +2, recorded 0.0539 scaled by host speed 1.19x (group)) | pass |
| default | 5m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| default | 5m_sintercard_ms | ms | 509.8 | 0.342 | 1.48 | 0.223 | rel: <= 2.19 (50% over 0.187, +2, recorded 0.223 scaled by host speed 1.19x (group)) | pass |
| default | 5m_sintercard_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sinterstore_ms | ms | 506.3 | 0.594 | 2.02 | 0.476 | rel: <= 2.4 (50% over 0.399, +2, recorded 0.476 scaled by host speed 1.19x (group)) | pass |
| default | 5m_sinterstore_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| n20m | 20m_big_card | members | 20,000,000 | 20,000,000 | 20,000,000 | 20,000,000 | bound: == 20,000,000 | pass |
| n20m | 20m_sdiff_small_big_ms | ms | 2,302 | 1.95 | 4.52 | 2.01 | rel: <= 3.88 (50% over 1.88, +2, recorded 2.01 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 1183.63x >= 733.04x (60% of recorded 1221.73x)<br>vs_redis: 0.43x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sdiff_small_big_reply | members | 1,999 | 1,999 | 1,999 | 1,999 | bound: == 1,999 | pass |
| n20m | 20m_sdiffstore_big_small_ms | ms | 7,231 | 4,131 | 7,628 | 6,899 | rel: <= 8,080 (25% over 6,464, recorded 6,899 scaled by host speed 1.07x (group)) | pass |
| n20m | 20m_sdiffstore_big_small_reply | members | 19,997,903 | 19,997,903 | 19,997,903 | 19,997,903 | bound: == 19,997,903 | pass |
| n20m | 20m_sinter_big_small_ms | ms | 2,480 | 2.04 | 3.66 | 2.29 | rel: <= 4.14 (50% over 2.14, +2, recorded 2.29 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 1214.32x >= 674.97x (60% of recorded 1124.96x)<br>vs_redis: 0.56x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sinter_big_small_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sinter_small_big_ms | ms | 2,381 | 2.01 | 3.81 | 2.1 | rel: <= 3.97 (50% over 1.97, +2, recorded 2.1 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 1187.00x >= 694.18x (60% of recorded 1156.97x)<br>vs_redis: 0.53x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sinter_small_big_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sintercard_limit_ms | ms | 2,409 | 0.0537 | 0.128 | 0.0569 | rel: <= 2.05 (50% over 0.0533, +2, recorded 0.0569 scaled by host speed 1.07x (group)) | pass |
| n20m | 20m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n20m | 20m_sintercard_ms | ms | 2,475 | 0.264 | 1.71 | 0.296 | rel: <= 2.28 (50% over 0.278, +2, recorded 0.296 scaled by host speed 1.07x (group)) | pass |
| n20m | 20m_sintercard_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sinterstore_ms | ms | 2,404 | 0.45 | 2.53 | 0.381 | rel: <= 2.36 (50% over 0.357, +2, recorded 0.381 scaled by host speed 1.07x (group)) | pass |
| n20m | 20m_sinterstore_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| sunion | sunion_ms | ms | 1,238 | 1,052 | 1,196 | 1,331 | rel: <= 1,598 (25% over 1,278, recorded 1,331 scaled by host speed 1.04x (host)) | pass |
| sunion | sunion_reply | members | 1,001,999 | 1,001,999 | 1,001,999 | 1,001,999 | bound: == 1,001,999 | pass |
| sunion | sunion_worst_sadd_ms | ms | 283.9 | 0.35 | 262.1 | 0.482 | bound: <= 20.00 | pass |

## 15-brpop-many-keys

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| c1000 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000 | jobs_per_s | jobs/s | 371.7 | 1,929 | 1,568 | 1,934 | rel: >= 1,741 (10% under 1,934)<br>ratio: gain over v1.2.2 5.19x >= 3.06x (60% of recorded 5.10x)<br>vs_redis: 0.81x Redis <= 1.5x | pass<br>pass<br>pass |
| c1000 | lost | jobs | 254.0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000 | ping_max_ms | ms | 1,049 | 16.67 | 35.74 | 37.72 | rel: <= 75.44 (100% over 37.72, Redis 35.74 + 10) | pass |
| c1000 | ping_p99_ms | ms | 475.0 | 3.68 | 27.91 | 5.21 | info | info |
| c1000x1 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000x1 | jobs_per_s | jobs/s | 1,923 | 1,952 | 1,843 | 1,950 | rel: >= 1,755 (10% under 1,950) | pass |
| c1000x1 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000x1 | ping_max_ms | ms | 2.82 | 2.63 | 8.26 | 1.91 | rel: <= 18.26 (50% over 1.91, Redis 8.26 + 10) | pass |
| c1000x1 | ping_p99_ms | ms | 0.789 | 0.541 | 6.16 | 0.407 | info | info |
| c4000 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c4000 | jobs_per_s | jobs/s | 46.41 | 1,903 | 1,003 | 1,924 | rel: >= 1,732 (10% under 1,924)<br>vs_redis: 0.53x Redis <= 1.5x | pass<br>pass |
| c4000 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c4000 | ping_max_ms | ms | 5,807 | 46.75 | 180.3 | 72.41 | rel: <= 190.3 (50% over 72.41, Redis 180.3 + 10) | pass |
| c4000 | ping_p99_ms | ms | 5,807 | 7.78 | 95.43 | 4.99 | info | info |

## 16-random-sample

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100 | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100 | hlen | fields | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n100 | hrandfield_10_us | us | 56.50 | 59.55 | 56.49 | 76.54 | rel: <= 107.4 (50% over 71.60, +20, recorded 76.54 scaled by host speed 1.07x (group)) | pass |
| n100 | hrandfield_10_wv_us | us | 64.52 | 72.33 | 64.27 | 67.69 | rel: <= 94.99 (50% over 63.33, +20, recorded 67.69 scaled by host speed 1.07x (group)) | pass |
| n100 | hrandfield_1_us | us | 47.86 | 65.03 | 46.61 | 69.09 | rel: <= 96.95 (50% over 64.63, +20, recorded 69.09 scaled by host speed 1.07x (group)) | pass |
| n100 | hrandfield_m10_us | us | 55.68 | 55.90 | 55.07 | 58.77 | rel: <= 82.46 (50% over 54.97, +20, recorded 58.77 scaled by host speed 1.07x (group)) | pass |
| n100 | hrandfield_m1_us | us | 47.82 | 48.04 | 46.68 | 51.93 | rel: <= 72.87 (50% over 48.58, +20, recorded 51.93 scaled by host speed 1.07x (group)) | pass |
| n100 | hrandfield_none_us | us | 44.89 | 44.84 | 43.60 | 48.71 | rel: <= 68.35 (50% over 45.57, +20, recorded 48.71 scaled by host speed 1.07x (group)) | pass |
| n100 | zcard | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n100 | zrandmember_10_us | us | 59.77 | 64.61 | 70.26 | 59.50 | rel: <= 83.49 (50% over 55.66, +20, recorded 59.50 scaled by host speed 1.07x (group)) | pass |
| n100 | zrandmember_10_ws_us | us | 65.70 | 63.61 | 65.33 | 68.01 | rel: <= 95.43 (50% over 63.62, +20, recorded 68.01 scaled by host speed 1.07x (group)) | pass |
| n100 | zrandmember_1_us | us | 48.46 | 53.94 | 53.27 | 51.35 | rel: <= 72.06 (50% over 48.04, +20, recorded 51.35 scaled by host speed 1.07x (group)) | pass |
| n100 | zrandmember_m10_us | us | 55.91 | 58.83 | 70.75 | 58.91 | rel: <= 82.66 (50% over 55.11, +20, recorded 58.91 scaled by host speed 1.07x (group)) | pass |
| n100 | zrandmember_m1_us | us | 47.95 | 47.69 | 61.72 | 51.64 | rel: <= 72.46 (50% over 48.31, +20, recorded 51.64 scaled by host speed 1.07x (group)) | pass |
| n100 | zrandmember_none_us | us | 53.23 | 50.04 | 46.43 | 48.14 | rel: <= 67.56 (50% over 45.04, +20, recorded 48.14 scaled by host speed 1.07x (group)) | pass |
| n10k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n10k | hlen | fields | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | hrandfield_10_us | us | 64.67 | 56.91 | 57.32 | 63.16 | rel: <= 86.93 (50% over 57.96, +20, recorded 63.16 scaled by host speed 1.09x (own-capped)) | pass |
| n10k | hrandfield_10_wv_us | us | 70.08 | 82.38 | 64.89 | 75.70 | rel: <= 104.2 (50% over 69.47, +20, recorded 75.70 scaled by host speed 1.09x (group)) | pass |
| n10k | hrandfield_1_us | us | 52.72 | 65.61 | 46.74 | 69.71 | rel: <= 95.95 (50% over 63.96, +20, recorded 69.71 scaled by host speed 1.09x (own-capped)) | pass |
| n10k | hrandfield_m10_us | us | 60.94 | 72.67 | 56.36 | 79.38 | rel: <= 109.3 (50% over 72.84, +20, recorded 79.38 scaled by host speed 1.09x (group)) | pass |
| n10k | hrandfield_m1_us | us | 52.11 | 47.32 | 46.33 | 69.82 | rel: <= 96.10 (50% over 64.07, +20, recorded 69.82 scaled by host speed 1.09x (group)) | pass |
| n10k | hrandfield_none_us | us | 45.89 | 61.07 | 43.45 | 47.95 | rel: <= 66.01 (50% over 44.00, +20, recorded 47.95 scaled by host speed 1.09x (own-capped)) | pass |
| n10k | zcard | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | zrandmember_10_us | us | 80.43 | 72.06 | 59.51 | 71.55 | rel: <= 98.48 (50% over 65.66, +20, recorded 71.55 scaled by host speed 1.09x (group)) | pass |
| n10k | zrandmember_10_ws_us | us | 114.1 | 80.52 | 65.05 | 78.67 | rel: <= 108.3 (50% over 72.19, +20, recorded 78.67 scaled by host speed 1.09x (group)) | pass |
| n10k | zrandmember_1_us | us | 71.74 | 64.41 | 51.08 | 74.70 | rel: <= 102.8 (50% over 68.54, +20, recorded 74.70 scaled by host speed 1.09x (group)) | pass |
| n10k | zrandmember_m10_us | us | 98.82 | 71.28 | 62.47 | 74.28 | rel: <= 102.2 (50% over 68.16, +20, recorded 74.28 scaled by host speed 1.09x (group)) | pass |
| n10k | zrandmember_m1_us | us | 90.73 | 60.20 | 61.86 | 64.89 | rel: <= 89.31 (50% over 59.54, +20, recorded 64.89 scaled by host speed 1.09x (group)) | pass |
| n10k | zrandmember_none_us | us | 66.69 | 61.45 | 45.81 | 60.13 | rel: <= 82.77 (50% over 55.18, +20, recorded 60.13 scaled by host speed 1.09x (own-capped)) | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | hlen | fields | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | hrandfield_10_us | us | 1,093 | 60.75 | 60.64 | 62.89 | rel: <= 91.18 (50% over 60.79, +20, recorded 62.89 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 17.99x >= 10.01x (60% of recorded 16.68x)<br>vs_redis: 1.00x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_10_wv_us | us | 1,107 | 66.78 | 68.83 | 69.82 | rel: <= 101.2 (50% over 67.49, +20, recorded 69.82 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 16.57x >= 9.54x (60% of recorded 15.91x)<br>vs_redis: 0.97x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_1_us | us | 1,082 | 57.73 | 47.56 | 50.94 | rel: <= 73.86 (50% over 49.24, +20, recorded 50.94 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 18.74x >= 12.91x (60% of recorded 21.52x)<br>vs_redis: 1.21x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_m10_us | us | 726.1 | 57.70 | 59.76 | 59.96 | rel: <= 86.93 (50% over 57.95, +20, recorded 59.96 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 12.58x >= 7.01x (60% of recorded 11.68x)<br>vs_redis: 0.97x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_m1_us | us | 714.6 | 47.63 | 47.28 | 51.03 | rel: <= 73.99 (50% over 49.32, +20, recorded 51.03 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 15.00x >= 8.06x (60% of recorded 13.43x)<br>vs_redis: 1.01x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_none_us | us | 45.64 | 48.69 | 44.37 | 48.56 | rel: <= 70.40 (50% over 46.94, +20, recorded 48.56 scaled by host speed 1.03x (own-capped))<br>vs_redis: 1.10x Redis <= 2x | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zrandmember_10_us | us | 5,987 | 72.35 | 60.84 | 1,852 | rel: <= 2,686 (50% over 1,791, +20, recorded 1,852 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 82.75x >= 2.09x (60% of recorded 3.48x) | pass<br>pass |
| n1m | zrandmember_10_ws_us | us | 6,227 | 80.12 | 69.79 | 1,820 | rel: <= 2,639 (50% over 1,759, +20, recorded 1,820 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 77.73x >= 2.16x (60% of recorded 3.60x) | pass<br>pass |
| n1m | zrandmember_1_us | us | 6,061 | 74.21 | 46.94 | 995.2 | rel: <= 1,443 (50% over 962.0, +20, recorded 995.2 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 81.67x >= 3.96x (60% of recorded 6.59x) | pass<br>pass |
| n1m | zrandmember_m10_us | us | 5,372 | 71.94 | 59.45 | 1,803 | rel: <= 2,615 (50% over 1,743, +20, recorded 1,803 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 74.68x >= 1.82x (60% of recorded 3.03x) | pass<br>pass |
| n1m | zrandmember_m1_us | us | 5,180 | 63.79 | 47.25 | 1,040 | rel: <= 1,507 (50% over 1,005, +20, recorded 1,040 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 81.21x >= 3.23x (60% of recorded 5.38x) | pass<br>pass |
| n1m | zrandmember_none_us | us | 5,124 | 44.70 | 43.54 | 1,121 | rel: <= 1,625 (50% over 1,084, +20, recorded 1,121 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 114.63x >= 3.00x (60% of recorded 5.00x) | pass<br>pass |

## 17-set-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ints | bytes_per_member_10 | B | 67.58 | 14.78 | 8.76 | 14.78 | rel: <= 15.78 (5% over 14.78, +1)<br>ratio: gain over v1.2.2 4.57x >= 2.74x (60% of recorded 4.57x) | pass<br>pass |
| ints | bytes_per_member_100 | B | 47.43 | 3.51 | 2.81 | 3.51 | rel: <= 4.51 (5% over 3.51, +1)<br>ratio: gain over v1.2.2 13.52x >= 8.11x (60% of recorded 13.52x) | pass<br>pass |
| ints | bytes_per_member_1000 | B | 58.99 | 18.00 | 22.28 | 18.01 | rel: <= 19.01 (5% over 18.01, +1) | pass |
| ints | bytes_per_member_100000 | B | 46.28 | 13.77 | 28.81 | 13.77 | rel: <= 14.77 (5% over 13.77, +1) | pass |
| ints | bytes_per_member_1000000 | B | 59.65 | 17.50 | 22.09 | 17.50 | rel: <= 18.50 (5% over 17.50, +1) | pass |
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
| ints | load_1000000_s | s | 1.11 | 1.03 | 1.32 | 1.07 | info | info |
| ints | load_100000_s | s | 1.01 | 0.996 | 1.16 | 1.66 | info | info |
| ints | load_1000_s | s | 0.997 | 0.97 | 1.05 | 1.96 | info | info |
| ints | load_100_s | s | 0.976 | 0.909 | 0.969 | 1.22 | info | info |
| ints | load_10_s | s | 1.49 | 1.4 | 1.41 | 2.8 | info | info |
| ints | load_3000000_s | s | 3.31 | 3.11 | 4.13 | 3.18 | info | info |
| ints | load_3211264_s | s | 3.58 | 3.29 | 4.43 | 3.34 | info | info |
| ints | load_3211265_s | s | 3.54 | 3.36 | 4.4 | 3.37 | info | info |
| strings | bytes_per_member_10 | B | 75.58 | 31.79 | 24.76 | 31.78 | rel: <= 33.37 (5% over 31.78, +1)<br>ratio: gain over v1.2.2 2.38x >= 1.43x (60% of recorded 2.38x) | pass<br>pass |
| strings | bytes_per_member_100 | B | 55.43 | 20.09 | 18.49 | 20.09 | rel: <= 21.09 (5% over 20.09, +1)<br>ratio: gain over v1.2.2 2.76x >= 1.66x (60% of recorded 2.76x) | pass<br>pass |
| strings | bytes_per_member_1000 | B | 66.99 | 34.01 | 30.18 | 34.01 | rel: <= 35.71 (5% over 34.01, +1) | pass |
| strings | bytes_per_member_100000 | B | 54.28 | 29.77 | 36.81 | 29.77 | rel: <= 31.26 (5% over 29.77, +1) | pass |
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
| strings | load_1000000_s | s | 1.21 | 1.2 | 1.38 | 1.23 | info | info |
| strings | load_100000_s | s | 1.09 | 1.12 | 1.25 | 2.54 | info | info |
| strings | load_1000_s | s | 1.1 | 1.09 | 1.13 | 2.41 | info | info |
| strings | load_100_s | s | 1.11 | 1.06 | 1.39 | 2.37 | info | info |
| strings | load_10_s | s | 1.53 | 1.52 | 1.55 | 3.25 | info | info |
| strings | load_3000000_s | s | 3.65 | 3.64 | 4.48 | 3.65 | info | info |
| strings | load_3211264_s | s | 3.88 | 3.82 | 4.79 | 3.87 | info | info |
| strings | load_3211265_s | s | 3.85 | 3.84 | 4.84 | 3.84 | info | info |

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
| packed | load_100000_s | s | 1.09 | 1.07 | 1.14 | 1.08 | info | info |
| packed | load_1000_s | s | 1.11 | 1.06 | 1.13 | 1.08 | info | info |
| packed | load_100_s | s | 1.12 | 1.07 | 1.15 | 1.09 | info | info |
| packed | load_10_s | s | 1.5 | 1.48 | 1.54 | 1.51 | info | info |
| plain | bytes_per_element_10 | B | 77.18 | 61.29 | 44.00 | 77.98 | rel: <= 81.88 (5% over 77.98, +1) | pass |
| plain | bytes_per_element_100 | B | 65.35 | 49.35 | 36.41 | 65.43 | rel: <= 68.70 (5% over 65.43, +1) | pass |
| plain | bytes_per_element_1000 | B | 64.15 | 48.15 | 34.60 | 64.16 | rel: <= 67.37 (5% over 64.16, +1) | pass |
| plain | bytes_per_element_100000 | B | 68.52 | 52.52 | 34.31 | 68.52 | rel: <= 71.95 (5% over 68.52, +1) | pass |
| plain | encoding_10 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| plain | encoding_100 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| plain | encoding_1000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| plain | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| plain | load_100000_s | s | 1.1 | 1.1 | 1.13 | 1.09 | info | info |
| plain | load_1000_s | s | 1.12 | 1.09 | 1.14 | 1.13 | info | info |
| plain | load_100_s | s | 1.22 | 1.2 | 1.25 | 1.22 | info | info |
| plain | load_10_s | s | 2.83 | 2.84 | 2.81 | 2.78 | info | info |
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
| short | load_100000_s | s | 0.999 | 0.981 | 1.04 | 0.987 | info | info |
| short | load_1000_s | s | 1 | 0.969 | 1.03 | 0.98 | info | info |
| short | load_100_s | s | 0.987 | 0.954 | 1.03 | 0.966 | info | info |
| short | load_10_s | s | 1.46 | 1.42 | 1.47 | 1.43 | info | info |

## 22-scan-large-count

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| t4 | dbsize | keys | 40,000 | 40,000 | 40,000 | 40,000 | bound: == 40,000 | pass |
| t4 | ping_max_ms | ms | 3.6 | 2.76 | 5.54 | 5.54 | info | info |
| t4 | ping_p99_ms | ms | 2.11 | 0.495 | 3.06 | 0.542 | rel: <= 1.54 (50% over 0.542, +1) | pass |
| t4 | scan_call_us | us | 679.3 | 151.8 | 726.9 | 144.1 | rel: <= 163.4 (25% over 130.7, +30, recorded 144.1 scaled by host speed 1.10x (group)) | pass |
| t4 | scan_calls | calls | 4 | 4 | 4 | 4 | info | info |
| t4 | scan_returned | keys | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| t4 | scan_server_us | us | 603.1 | 83.40 | 654.7 | 75.50 | rel: <= 98.50 (25% over 68.50, +30, recorded 75.50 scaled by host speed 1.10x (group))<br>ratio: gain over v1.2.2 7.23x >= 4.99x (60% of recorded 8.32x) | pass<br>pass |

## 23-pubsub-pattern-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| channel | delivered_per_s | msg/s | 1,532,329 | 1,607,927 | 1,491,036 | 1,468,950 | rel: >= 1,377,079 (10% under 1,530,088, recorded 1,468,950 scaled by host speed 1.04x (host))<br>vs_redis: 0.93x Redis <= 1.1x | pass<br>pass |
| channel | delivery_p99_ms | ms | 0.763 | 0.524 | 0.841 | 0.685 | rel: <= 1.68 (50% over 0.685, +1) | pass |
| channel | lost | messages | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| channel | published_per_s | req/s | 95,847 | 100,570 | 93,255 | 91,870 | info | info |
| pattern | delivered_per_s | msg/s | 1,227,100 | 1,621,687 | 1,442,462 | 1,467,643 | rel: >= 1,375,854 (10% under 1,528,726, recorded 1,467,643 scaled by host speed 1.04x (host))<br>vs_redis: 0.89x Redis <= 1.1x | pass<br>pass |
| pattern | delivery_p99_ms | ms | 0.839 | 0.589 | 0.868 | 0.765 | rel: <= 1.77 (50% over 0.765, +1) | pass |
| pattern | lost | messages | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| pattern | published_per_s | req/s | 75,844 | 100,503 | 89,246 | 90,840 | info | info |

## 24-snapshot-size

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| coll-default | keys | keys | 350,000 | 350,000 | 350,000 | 350,000 | info | info |
| coll-default | load_ms | ms | 1,004 | 1,004 | 508.0 | 1,004 | vs_v1_2_2: 1.00x v1.2.2 <= 1.5x | pass |
| coll-default | save_ms | ms | 835.8 | 896.1 | 1,036 | 803.0 | vs_v1_2_2: 1.07x v1.2.2 <= 2.5x | pass |
| coll-default | snapshot_mb | MB | 107.5 | 107.5 | 84.11 | 107.5 | vs_v1_2_2: 1.00x v1.2.2 <= 1.01x | pass |
| coll-yes | keys | keys | 350,000 | 350,000 | 350,000 | 350,000 | info | info |
| coll-yes | load_ms | ms | 1,004 | 1,104 | 406.5 | 1,205 | vs_v1_2_2: 1.10x v1.2.2 <= 1.5x | pass |
| coll-yes | save_ms | ms | 753.6 | 507.7 | 959.5 | 476.1 | vs_v1_2_2: 0.67x v1.2.2 <= 2.5x | pass |
| coll-yes | snapshot_mb | MB | 107.5 | 46.09 | 84.11 | 46.09 | ratio: gain over v1.2.2 2.33x >= 1.40x (60% of recorded 2.33x) | pass |
| issue-default | keys | keys | 6,000,000 | 6,000,000 | 6,000,000 | 6,000,000 | info | info |
| issue-default | load_ms | ms | 6,922 | 6,820 | 5,208 | 7,021 | vs_v1_2_2: 0.99x v1.2.2 <= 1.5x | pass |
| issue-default | save_ms | ms | 7,256 | 6,115 | 6,776 | 6,102 | vs_v1_2_2: 0.84x v1.2.2 <= 2.5x | pass |
| issue-default | snapshot_mb | MB | 1,007 | 1,007 | 213.8 | 1,007 | vs_v1_2_2: 1.00x v1.2.2 <= 1.01x | pass |
| issue-yes | keys | keys | 6,000,000 | 6,000,000 | 6,000,000 | 6,000,000 | info | info |
| issue-yes | load_ms | ms | 6,921 | 7,021 | 5,200 | 7,325 | vs_v1_2_2: 1.01x v1.2.2 <= 1.5x | pass |
| issue-yes | save_ms | ms | 6,110 | 1,199 | 6,664 | 1,375 | vs_v1_2_2: 0.20x v1.2.2 <= 2.5x | pass |
| issue-yes | snapshot_mb | MB | 1,007 | 49.46 | 213.8 | 49.47 | ratio: gain over v1.2.2 20.36x >= 12.21x (60% of recorded 20.35x)<br>vs_redis: 0.23x Redis <= 1.5x | pass<br>pass |

## 25-centrifuge-scripts-publish

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| publish | publish_8x16_per_s | calls/s | 1,450,485 | 1,490,807 | 1,233,932 | 1,554,222 | rel: >= 1,324,231 (10% under 1,471,368, recorded 1,554,222 scaled by host speed 0.95x (host))<br>vs_v1_2_2: 0.97x v1.2.2 <= 1.08x | pass<br>pass |
| publish | publish_p16_per_s | calls/s | 405,702 | 431,516 | 447,015 | 382,411 | rel: >= 325,822 (10% under 362,025, recorded 382,411 scaled by host speed 0.95x (host))<br>vs_v1_2_2: 0.94x v1.2.2 <= 1.05x | pass<br>pass |
| scripts | add_calls_per_s | calls/s | 47,792 | 70,550 | 62,579 | 50,280 | rel: >= 42,840 (10% under 47,600, recorded 50,280 scaled by host speed 0.95x (host))<br>vs_v1_2_2: 0.68x v1.2.2 <= 1.05x | pass<br>pass |
| scripts | history_calls_per_s | calls/s | 57,329 | 89,835 | 72,947 | 60,044 | rel: >= 51,158 (10% under 56,843, recorded 60,044 scaled by host speed 0.95x (host))<br>vs_v1_2_2: 0.64x v1.2.2 <= 1.05x | pass<br>pass |

## 26-vector-sets-ann

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| cohere768_100k | bytes_per_vector | B | 3,168 | 1,252 | 1,525 | 1,252 | rel: <= 1,315 (5% over 1,252)<br>vs_redis: 0.82x Redis <= 1x | pass<br>pass |
| cohere768_100k | ef | EF | 10.00 | 160.0 | 320.0 | 160.0 | info | info |
| cohere768_100k | recall_at_10 | ratio | 1 | 0.951 | 0.953 | 0.951 | bound: >= 0.95 | pass |
| cohere768_100k | rss_per_vector | B | 3,187 | 1,347 | 1,555 | 1,362 | info | info |
| cohere768_100k | vadd_per_s | VADD/s | 114,935 | 5,231 | 1,674 | 4,805 | rel: >= 4,546 (10% under 5,051, recorded 4,805 scaled by host speed 1.05x (group))<br>vs_redis: 0.32x Redis <= 0.5x | pass<br>pass |
| cohere768_100k | vsim_p99_ms_c1 | ms | 38.09 | 0.708 | 1.62 | 0.829 | info | info |
| cohere768_100k | vsim_p99_ms_c100 | ms | 3,616 | 31.24 | 101.5 | 36.04 | info | info |
| cohere768_100k | vsim_p99_ms_c16 | ms | 244.0 | 5.81 | 16.87 | 5.33 | info | info |
| cohere768_100k | vsim_qps_c1 | q/s | 26.98 | 1,725 | 782.3 | 1,535 | rel: >= 1,210 (25% under 1,614, recorded 1,535 scaled by host speed 1.05x (group)) | pass |
| cohere768_100k | vsim_qps_c100 | q/s | 76.94 | 4,868 | 1,903 | 4,424 | rel: >= 3,488 (25% under 4,651, recorded 4,424 scaled by host speed 1.05x (group)) | pass |
| cohere768_100k | vsim_qps_c16 | q/s | 79.61 | 4,805 | 1,964 | 4,465 | rel: >= 3,521 (25% under 4,694, recorded 4,465 scaled by host speed 1.05x (group)) | pass |
| glove100_100k | bytes_per_vector | B | 495.8 | 546.7 | 869.3 | 546.7 | rel: <= 574.0 (5% over 546.7)<br>vs_redis: 0.63x Redis <= 1x | pass<br>pass |
| glove100_100k | ef | EF | 10.00 | 320.0 | 640.0 | 320.0 | info | info |
| glove100_100k | recall_at_10 | ratio | 1 | 0.959 | 0.97 | 0.958 | bound: >= 0.95 | pass |
| glove100_100k | rss_per_vector | B | 514.3 | 618.9 | 888.9 | 615.8 | info | info |
| glove100_100k | vadd_per_s | VADD/s | 191,135 | 7,627 | 2,846 | 6,608 | rel: >= 6,688 (10% under 7,431, recorded 6,608 scaled by host speed 1.12x (group))<br>vs_redis: 0.37x Redis <= 0.5x | pass<br>pass |
| glove100_100k | vsim_p99_ms_c1 | ms | 10.85 | 0.717 | 1.92 | 0.877 | info | info |
| glove100_100k | vsim_p99_ms_c100 | ms | 965.8 | 43.35 | 131.9 | 36.15 | info | info |
| glove100_100k | vsim_p99_ms_c16 | ms | 94.57 | 6.06 | 20.52 | 7.01 | info | info |
| glove100_100k | vsim_qps_c1 | q/s | 106.8 | 1,705 | 719.9 | 1,325 | rel: >= 1,117 (25% under 1,489, recorded 1,325 scaled by host speed 1.12x (group)) | pass |
| glove100_100k | vsim_qps_c100 | q/s | 222.5 | 4,419 | 1,577 | 3,873 | rel: >= 3,266 (25% under 4,355, recorded 3,873 scaled by host speed 1.12x (group)) | pass |
| glove100_100k | vsim_qps_c16 | q/s | 223.6 | 4,386 | 1,616 | 3,803 | rel: >= 3,207 (25% under 4,276, recorded 3,803 scaled by host speed 1.12x (group)) | pass |

## 27-ratelimit-restarted

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| t2 | checks_per_s_bg0k | checks/s | 31,697 | 31,859 | 31,941 | 31,168 | rel: >= 29,289 (10% under 32,543, recorded 31,168 scaled by host speed 1.04x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | checks_per_s_bg100k | checks/s | 28,996 | 31,878 | 31,921 | 31,399 | rel: >= 29,506 (10% under 32,784, recorded 31,399 scaled by host speed 1.04x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | checks_per_s_bg50k | checks/s | 30,964 | 31,901 | 32,005 | 31,553 | rel: >= 29,650 (10% under 32,945, recorded 31,553 scaled by host speed 1.04x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | p99_ms_bg0k | ms | 0.111 | 0.063 | 0.089 | 0.218 | rel: <= 0.718 (100% over 0.218, +0.5) | pass |
| t2 | p99_ms_bg100k | ms | 2.32 | 0.07 | 0.07 | 0.19 | rel: <= 0.69 (100% over 0.19, +0.5)<br>vs_v1_2_2: 0.03x v1.2.2 <= 0.5x | pass<br>pass |
| t2 | p99_ms_bg50k | ms | 0.789 | 0.063 | 0.055 | 0.145 | rel: <= 0.645 (100% over 0.145, +0.5)<br>vs_v1_2_2: 0.08x v1.2.2 <= 0.5x | pass<br>pass |
| t2 | set_p100_per_s | SETs/s | 1,041,405 | 1,723,248 | 1,295,202 | 1,374,437 | rel: >= 1,291,558 (10% under 1,435,064, recorded 1,374,437 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 1.65x >= 0.89x (60% of recorded 1.48x) | pass<br>pass |
| t2 | set_p16_per_s | SETs/s | 894,914 | 1,246,314 | 877,910 | 1,056,867 | rel: >= 993,138 (10% under 1,103,486, recorded 1,056,867 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 1.39x >= 0.83x (60% of recorded 1.39x) | pass<br>pass |

## 28-ft-hnsw

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| beside | getset_ops_beside_build | ops/s | 80,925 | 92,598 | 2,432 | 86,892 | info | info |
| beside | getset_p99_ms_beside_build | ms | 0.679 | 0.599 | 19.71 | 0.655 | rel: <= 1.16 (50% over 0.655, +0.5)<br>vs_v1_2_2: 0.88x v1.2.2 <= 2x | pass<br>pass |
| beside | ingest_docs_per_s_beside | docs/s | 1,026 | 1,185 | 1,927 | 1,089 | info | info |
| beside | knn_p50_ms_beside_ingest | ms | 0.723 | 0.625 | 17.91 | 0.708 | rel: <= 0.92 (30% over 0.708, +0.2)<br>vs_v1_2_2: 0.86x v1.2.2 <= 2x | pass<br>pass |
| pipeline-n3 | acked_docs_per_s | docs/s | 1,604 | 4,397 | 3,982 | 4,163 | info | info |
| pipeline-n3 | build_docs_per_s | docs/s | 1,604 | 4,353 | 3,818 | 4,124 | rel: >= 3,842 (10% under 4,269, recorded 4,124 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 2.71x >= 1.53x (60% of recorded 2.55x)<br>vs_redis: 0.88x Redis <= 1.5x | pass<br>pass<br>pass |
| pipeline-n3 | knn_p99_ms_ef100 | ms | 0.548 | 0.527 | 0.639 | 0.71 | info | info |
| pipeline-n3 | knn_qps_ef100 | q/s | 2,188 | 2,357 | 1,893 | 2,005 | rel: >= 1,868 (10% under 2,075, recorded 2,005 scaled by host speed 1.04x (group)) | pass |
| pipeline-n3 | knn_recall_at_10 | ratio | 0.525 | 0.517 | 0.464 | 0.514 | rel: >= 0.504 (2% under 0.514) | pass |
| pipeline-n3 | rss_per_doc | B | 4,171 | 4,022 | 4,415 | 4,180 | rel: <= 4,389 (5% over 4,180) | pass |
| pipeline | acked_docs_per_s | docs/s | 1,728 | 2,032 | 3,980 | 1,629 | info | info |
| pipeline | build_docs_per_s | docs/s | 1,728 | 2,032 | 3,816 | 1,629 | rel: >= 1,541 (10% under 1,712, recorded 1,629 scaled by host speed 1.05x (group))<br>vs_v1_2_2: 0.85x v1.2.2 <= 1.05x | pass<br>pass |
| pipeline | knn_p99_ms_ef100 | ms | 0.532 | 0.522 | 0.623 | 0.68 | info | info |
| pipeline | knn_qps_ef100 | q/s | 2,123 | 2,381 | 1,856 | 2,094 | rel: >= 1,981 (10% under 2,201, recorded 2,094 scaled by host speed 1.05x (group)) | pass |
| pipeline | knn_recall_at_10 | ratio | 0.52 | 0.523 | 0.457 | 0.517 | rel: >= 0.506 (2% under 0.517) | pass |
| pipeline | rss_per_doc | B | 4,176 | 3,980 | 4,503 | 4,128 | rel: <= 4,334 (5% over 4,128) | pass |

## 29-unpipelined-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio1 | get_client_cpus | cpus | 1.43 | 1.49 | - | - | info | info |
| tokio1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | get_per_s | req/s | 119,036 | 122,792 | - | - | vs_v1_2_2: 0.97x v1.2.2 <= 1.05x | pass |
| tokio1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | incr_client_cpus | cpus | 1.38 | 1.46 | - | - | info | info |
| tokio1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | incr_per_s | req/s | 117,052 | 121,411 | - | - | vs_v1_2_2: 0.96x v1.2.2 <= 1.05x | pass |
| tokio1 | incr_server_cpus | cpus | 0.998 | 0.998 | - | - | info | info |
| tokio1 | pttl_client_cpus | cpus | 1.41 | 1.48 | - | - | info | info |
| tokio1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | pttl_per_s | req/s | 118,720 | 123,118 | - | - | vs_v1_2_2: 0.96x v1.2.2 <= 1.05x | pass |
| tokio1 | pttl_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | publish_client_cpus | cpus | 1.4 | 1.48 | - | - | info | info |
| tokio1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | publish_per_s | req/s | 118,800 | 125,136 | - | - | vs_v1_2_2: 0.95x v1.2.2 <= 1.05x | pass |
| tokio1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | set_client_cpus | cpus | 1.38 | 1.46 | - | - | info | info |
| tokio1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | set_per_s | req/s | 115,206 | 121,033 | - | - | vs_v1_2_2: 0.95x v1.2.2 <= 1.05x | pass |
| tokio1 | set_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio2 | get_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | get_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | get_per_s | req/s | 186,008 | 187,340 | - | - | info | info |
| tokio2 | get_server_cpus | cpus | 1.82 | 1.82 | - | - | info | info |
| tokio2 | incr_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | incr_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | incr_per_s | req/s | 187,620 | 188,862 | - | - | info | info |
| tokio2 | incr_server_cpus | cpus | 1.85 | 1.84 | - | - | info | info |
| tokio2 | pttl_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | pttl_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | pttl_per_s | req/s | 188,365 | 188,491 | - | - | info | info |
| tokio2 | pttl_server_cpus | cpus | 1.83 | 1.83 | - | - | info | info |
| tokio2 | publish_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | publish_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | publish_per_s | req/s | 188,325 | 187,886 | - | - | info | info |
| tokio2 | publish_server_cpus | cpus | 1.83 | 1.81 | - | - | info | info |
| tokio2 | set_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | set_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | set_per_s | req/s | 187,056 | 187,627 | - | - | info | info |
| tokio2 | set_server_cpus | cpus | 1.84 | 1.83 | - | - | info | info |
| uring1 | get_client_cpus | cpus | 1.41 | 1.43 | - | - | info | info |
| uring1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | get_per_s | req/s | 149,637 | 150,910 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| uring1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | incr_client_cpus | cpus | 1.39 | 1.41 | - | - | info | info |
| uring1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | incr_per_s | req/s | 150,191 | 152,472 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| uring1 | incr_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | pttl_client_cpus | cpus | 1.41 | 1.42 | - | - | info | info |
| uring1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | pttl_per_s | req/s | 151,068 | 154,894 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring1 | pttl_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | publish_client_cpus | cpus | 1.41 | 1.42 | - | - | info | info |
| uring1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | publish_per_s | req/s | 153,325 | 154,947 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| uring1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | set_client_cpus | cpus | 1.4 | 1.39 | - | - | info | info |
| uring1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | set_per_s | req/s | 148,515 | 150,283 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| uring1 | set_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring2 | get_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | get_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | get_per_s | req/s | 168,488 | 184,788 | - | - | info | info |
| uring2 | get_server_cpus | cpus | 1.94 | 1.96 | - | - | info | info |
| uring2 | incr_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | incr_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | incr_per_s | req/s | 169,726 | 186,032 | - | - | info | info |
| uring2 | incr_server_cpus | cpus | 1.95 | 1.96 | - | - | info | info |
| uring2 | pttl_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | pttl_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | pttl_per_s | req/s | 169,678 | 186,863 | - | - | info | info |
| uring2 | pttl_server_cpus | cpus | 1.93 | 1.95 | - | - | info | info |
| uring2 | publish_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | publish_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | publish_per_s | req/s | 170,729 | 186,949 | - | - | info | info |
| uring2 | publish_server_cpus | cpus | 1.94 | 1.95 | - | - | info | info |
| uring2 | set_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | set_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | set_per_s | req/s | 167,951 | 184,574 | - | - | info | info |
| uring2 | set_server_cpus | cpus | 1.95 | 1.96 | - | - | info | info |

## 30-script-call-cost

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| scripts | lock_calls_per_s | calls/s | 97,619 | 101,697 | 110,729 | 111,013 | rel: >= 94,323 (10% under 104,803, recorded 111,013 scaled by host speed 0.94x (group)) | pass |
| scripts | lock_cpu_us_per_call | us | 10.24 | 9.86 | 9.03 | 9.01 | rel: <= 10.49 (10% over 9.54, recorded 9.01 scaled by host speed 0.94x (group))<br>vs_v1_2_2: 0.96x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | lock_tag_calls_per_s | calls/s | 96,670 | 106,300 | 114,243 | 106,473 | rel: >= 90,465 (10% under 100,517, recorded 106,473 scaled by host speed 0.94x (group)) | pass |
| scripts | lock_tag_cpu_us_per_call | us | 10.36 | 9.44 | 8.75 | 9.4 | rel: <= 10.96 (10% over 9.96, recorded 9.4 scaled by host speed 0.94x (group))<br>vs_v1_2_2: 0.91x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | return1_calls_per_s | calls/s | 116,216 | 130,452 | 134,701 | 125,187 | rel: >= 106,365 (10% under 118,184, recorded 125,187 scaled by host speed 0.94x (group)) | pass |
| scripts | return1_cpu_us_per_call | us | 8.63 | 7.69 | 7.41 | 8 | rel: <= 9.32 (10% over 8.47, recorded 8 scaled by host speed 0.94x (group))<br>vs_v1_2_2: 0.89x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | return1_tag_calls_per_s | calls/s | 110,800 | 121,304 | 130,920 | 116,000 | rel: >= 98,560 (10% under 109,511, recorded 116,000 scaled by host speed 0.94x (group)) | pass |
| scripts | return1_tag_cpu_us_per_call | us | 9.05 | 8.26 | 7.65 | 8.65 | rel: <= 10.08 (10% over 9.16, recorded 8.65 scaled by host speed 0.94x (group))<br>vs_v1_2_2: 0.91x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | tyk_calls_per_s | calls/s | 59,930 | 69,610 | 71,043 | 79,574 | rel: >= 67,610 (10% under 75,122, recorded 79,574 scaled by host speed 0.94x (group)) | pass |
| scripts | tyk_cpu_us_per_call | us | 16.71 | 14.40 | 14.09 | 12.60 | rel: <= 14.68 (10% over 13.34, recorded 12.60 scaled by host speed 0.94x (group))<br>vs_v1_2_2: 0.86x v1.2.2 <= 0.93x | pass<br>pass |
| scripts | tyk_tag_calls_per_s | calls/s | 61,565 | 67,836 | 73,038 | 74,439 | rel: >= 63,248 (10% under 70,275, recorded 74,439 scaled by host speed 0.94x (group)) | pass |
| scripts | tyk_tag_cpu_us_per_call | us | 16.26 | 14.74 | 13.67 | 13.47 | rel: <= 15.69 (10% over 14.26, recorded 13.47 scaled by host speed 0.94x (group))<br>vs_v1_2_2: 0.91x v1.2.2 <= 0.93x | pass<br>pass |

## 32-default-threads

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| shared | default_threads | threads | 2 | 2 | - | 2 | info | info |
| shared | get_c50_rps_best | req/s | 121,795 | 131,212 | - | 118,506 | info | info |
| shared | get_c50_rps_best_threads | threads | 1 | 1 | - | 1 | info | info |
| shared | get_c50_rps_default | req/s | 104,373 | 115,316 | - | 103,748 | info | info |
| shared | get_c50_rps_default_vs_best | ratio | 0.857 | 0.879 | - | 0.875 | info | info |
| shared | pubsub_lost | messages | 0 | 0 | - | 0 | bound: == 0 | pass |
| shared | pubsub_per_s_best | msg/s | 1,302,397 | 1,593,133 | - | 1,441,490 | info | info |
| shared | pubsub_per_s_best_threads | threads | 2 | 2 | - | 2 | info | info |
| shared | pubsub_per_s_default | msg/s | 1,341,162 | 1,605,308 | - | 1,513,947 | info | info |
| shared | pubsub_per_s_default_vs_best | ratio | 1.03 | 1.01 | - | 1.05 | info | info |
| shared | set_p16_rps_best | req/s | 1,320,808 | 1,397,394 | - | 1,078,546 | info | info |
| shared | set_p16_rps_best_threads | threads | 2 | 2 | - | 1 | info | info |
| shared | set_p16_rps_default | req/s | 1,302,874 | 1,352,469 | - | 1,298,379 | info | info |
| shared | set_p16_rps_default_vs_best | ratio | 0.986 | 0.968 | - | 1.2 | info | info |
| shared | xadd5_rps_best | req/s | 446,395 | 618,662 | - | 597,641 | info | info |
| shared | xadd5_rps_best_threads | threads | 1 | 1 | - | 1 | info | info |
| shared | xadd5_rps_default | req/s | 322,514 | 563,292 | - | 559,162 | info | info |
| shared | xadd5_rps_default_vs_best | ratio | 0.723 | 0.91 | - | 0.936 | info | info |

## 33-ft-aggregate-groupby

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| docs2m | avg_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | avg_ms | ms | 3,521 | 937.8 | - | 1,033 | rel: <= 1,115 (10% over 1,013, recorded 1,033 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 3.75x >= 2.08x (60% of recorded 3.47x) | pass<br>pass |
| docs2m | bytes_per_doc | B | 1,366 | 614.1 | - | 640.9 | info | info |
| docs2m | count_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | count_ms | ms | 3,114 | 803.3 | - | 913.2 | rel: <= 986.0 (10% over 896.3, recorded 913.2 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 3.88x >= 2.09x (60% of recorded 3.48x) | pass<br>pass |
| docs2m | filtered_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | filtered_ms | ms | 1,153 | 304.3 | - | 358.1 | rel: <= 386.6 (10% over 351.5, recorded 358.1 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 3.79x >= 1.99x (60% of recorded 3.31x) | pass<br>pass |
| docs2m | load_s | s | 33.47 | 30.57 | - | 31.57 | info | info |
| docs2m | postings_ids_mib | MiB | 188.9 | 146.1 | - | 122.4 | info | info |
| docs2m | postings_numeric_mib | MiB | 94.04 | 94.04 | - | 94.04 | info | info |
| docs2m | postings_tag_mib | MiB | 282.5 | 214.6 | - | 198.6 | info | info |
| docs2m | rss_loaded_mib | MiB | 3,302 | 1,373 | - | 1,488 | rel: <= 1,563 (5% over 1,488)<br>ratio: gain over v1.2.2 2.40x >= 1.31x (60% of recorded 2.18x) | pass<br>pass |
| docs2m | rss_peak_load_mib | MiB | 3,360 | 1,444 | - | 1,509 | info | info |
| docs2m | rss_peak_mib | MiB | 4,854 | 1,455 | - | 1,543 | rel: <= 1,697 (10% over 1,543)<br>ratio: gain over v1.2.2 3.34x >= 1.86x (60% of recorded 3.10x) | pass<br>pass |
| docs2m | text_docs_mib | MiB | 54.89 | 54.89 | - | 54.89 | info | info |
| docs2m | text_postings_mib | MiB | 335.9 | 0.25 | - | 0.25 | info | info |
| docs2m | text_terms_mib | MiB | 125.8 | 173.8 | - | 157.8 | info | info |
| docs2m | used_memory_mib | MiB | 2,607 | 1,173 | - | 1,224 | rel: <= 1,285 (5% over 1,224)<br>ratio: gain over v1.2.2 2.22x >= 1.28x (60% of recorded 2.13x) | pass<br>pass |

## 35-tokio-pipelined-reads

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | set_1k_p16_per_s | req/s | 321,776 | 638,993 | - | 587,037 | rel: >= 591,081 (10% under 656,756, recorded 587,037 scaled by host speed 1.12x (group))<br>ratio: gain over v1.2.2 1.99x >= 1.22x (60% of recorded 2.04x) | pass<br>pass |
| tokio | set_4k_p32_per_s | req/s | 108,841 | 279,376 | - | 235,149 | rel: >= 236,769 (10% under 263,076, recorded 235,149 scaled by host speed 1.12x (group))<br>ratio: gain over v1.2.2 2.57x >= 1.47x (60% of recorded 2.44x) | pass<br>pass |
| tokio | small_rcvbuf_pipeline_ok | flag | 0 | 1 | - | 1 | bound: >= 1 | pass |
| tokio | small_rcvbuf_pipeline_s | s | 20.02 | 0.131 | - | 0.133 | info | info |

## 37-zrandmember-by-count

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | c1000_srv_us | us | 402.9 | 82.00 | 392.8 | 86.93 | rel: <= 182.2 (100% over 91.10, +3, recorded 86.93 scaled by host speed 0.95x (group))<br>vs_redis: 0.21x Redis <= 3x | pass<br>pass |
| n100k | c1000_us | us | 1,240 | 886.9 | 1,204 | 788.9 | rel: <= 1,240 (50% over 826.7, +20, recorded 788.9 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 1.40x >= 0.84x (60% of recorded 1.40x) | pass<br>pass |
| n100k | c1000_ws_srv_us | us | 539.5 | 97.78 | 428.2 | 131.9 | rel: <= 276.5 (100% over 138.2, +3, recorded 131.9 scaled by host speed 0.95x (group))<br>vs_redis: 0.23x Redis <= 3x | pass<br>pass |
| n100k | c1000_ws_us | us | 2,130 | 1,651 | 2,000 | 1,469 | rel: <= 2,310 (50% over 1,540, +20, recorded 1,469 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 1.29x >= 0.79x (60% of recorded 1.32x) | pass<br>pass |
| n100k | c10_srv_us | us | 276.8 | 1.34 | 4.94 | 1.29 | rel: <= 4.35 (100% over 1.35, +3, recorded 1.29 scaled by host speed 0.95x (group))<br>vs_redis: 0.27x Redis <= 3x | pass<br>pass |
| n100k | c10_us | us | 345.7 | 55.81 | 57.87 | 56.75 | rel: <= 89.20 (50% over 59.47, +20, recorded 56.75 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 6.19x >= 3.51x (60% of recorded 5.84x) | pass<br>pass |
| n100k | c10_ws_srv_us | us | 278.6 | 1.34 | 5.15 | 2.03 | rel: <= 5.12 (100% over 2.12, +3, recorded 2.03 scaled by host speed 0.95x (group))<br>vs_redis: 0.26x Redis <= 3x | pass<br>pass |
| n100k | c10_ws_us | us | 356.0 | 63.75 | 66.77 | 64.86 | rel: <= 101.9 (50% over 67.97, +20, recorded 64.86 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 5.58x >= 3.14x (60% of recorded 5.23x) | pass<br>pass |
| n100k | c1_srv_us | us | 274.1 | 0.107 | 0.65 | 0.487 | rel: <= 3.51 (100% over 0.51, +3, recorded 0.487 scaled by host speed 0.95x (group)) | pass |
| n100k | c1_us | us | 336.1 | 51.66 | 50.01 | 49.31 | rel: <= 77.51 (50% over 51.67, +20, recorded 49.31 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 6.51x >= 3.91x (60% of recorded 6.52x) | pass<br>pass |
| n100k | c1_ws_srv_us | us | 275.0 | 0.0833 | 0.75 | 1 | rel: <= 4.05 (100% over 1.05, +3, recorded 1 scaled by host speed 0.95x (group)) | pass |
| n100k | c1_ws_us | us | 338.6 | 50.06 | 48.66 | 56.31 | rel: <= 88.51 (50% over 59.00, +20, recorded 56.31 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 6.76x >= 3.45x (60% of recorded 5.75x) | pass<br>pass |
| n100k | m1000_srv_us | us | 364.9 | 61.07 | 342.9 | 128.4 | rel: <= 269.1 (100% over 134.5, +3, recorded 128.4 scaled by host speed 0.95x (group))<br>vs_redis: 0.18x Redis <= 3x | pass<br>pass |
| n100k | m1000_us | us | 1,211 | 865.8 | 1,166 | 833.2 | rel: <= 1,310 (50% over 873.2, +20, recorded 833.2 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 1.40x >= 0.76x (60% of recorded 1.27x) | pass<br>pass |
| n100k | m1000_ws_srv_us | us | 505.9 | 112.9 | 348.3 | 207.8 | rel: <= 435.5 (100% over 217.7, +3, recorded 207.8 scaled by host speed 0.95x (group))<br>vs_redis: 0.32x Redis <= 3x | pass<br>pass |
| n100k | m1000_ws_us | us | 2,094 | 1,663 | 1,925 | 1,547 | rel: <= 2,432 (50% over 1,621, +20, recorded 1,547 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 1.26x >= 0.73x (60% of recorded 1.21x) | pass<br>pass |
| n100k | m10_srv_us | us | 251.6 | 1.29 | 3.97 | 2.33 | rel: <= 5.45 (100% over 2.45, +3, recorded 2.33 scaled by host speed 0.95x (group))<br>vs_redis: 0.33x Redis <= 3x | pass<br>pass |
| n100k | m10_us | us | 368.6 | 61.50 | 57.26 | 60.31 | rel: <= 94.80 (50% over 63.20, +20, recorded 60.31 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 5.99x >= 3.01x (60% of recorded 5.02x) | pass<br>pass |
| n100k | m10_ws_srv_us | us | 253.6 | 1.43 | 4.42 | 2.84 | rel: <= 5.97 (100% over 2.97, +3, recorded 2.84 scaled by host speed 0.95x (group))<br>vs_redis: 0.32x Redis <= 3x | pass<br>pass |
| n100k | m10_ws_us | us | 378.9 | 65.45 | 66.27 | 68.73 | rel: <= 108.0 (50% over 72.02, +20, recorded 68.73 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 5.79x >= 2.68x (60% of recorded 4.47x) | pass<br>pass |
| n100k | none_srv_us | us | 241.2 | 0.0167 | 0.893 | 0.06 | rel: <= 3.06 (100% over 0.0629, +3, recorded 0.06 scaled by host speed 0.95x (group)) | pass |
| n100k | none_us | us | 299.6 | 45.78 | 45.71 | 46.79 | rel: <= 73.55 (50% over 49.03, +20, recorded 46.79 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 6.54x >= 3.70x (60% of recorded 6.16x) | pass<br>pass |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n1k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1k | c1000_srv_us | us | 73.58 | 18.69 | 43.02 | 14.76 | rel: <= 31.04 (100% over 15.52, +3, recorded 14.76 scaled by host speed 0.95x (group)) | pass |
| n1k | c1000_us | us | 874.6 | 824.7 | 846.1 | 700.2 | rel: <= 1,105 (50% over 736.4, +20, recorded 700.2 scaled by host speed 0.95x (group)) | pass |
| n1k | c1000_ws_srv_us | us | 150.6 | 34.78 | 71.16 | 26.08 | rel: <= 54.86 (100% over 27.43, +3, recorded 26.08 scaled by host speed 0.95x (group)) | pass |
| n1k | c1000_ws_us | us | 1,701 | 1,607 | 1,633 | 1,338 | rel: <= 2,110 (50% over 1,407, +20, recorded 1,338 scaled by host speed 0.95x (group)) | pass |
| n1k | c10_srv_us | us | 3.03 | 1 | 4.2 | 1.01 | rel: <= 4.07 (100% over 1.07, +3, recorded 1.01 scaled by host speed 0.95x (group)) | pass |
| n1k | c10_us | us | 57.64 | 55.32 | 73.05 | 55.14 | rel: <= 86.98 (50% over 57.98, +20, recorded 55.14 scaled by host speed 0.95x (group)) | pass |
| n1k | c10_ws_srv_us | us | 4.06 | 1.02 | 4.62 | 1.14 | rel: <= 4.2 (100% over 1.2, +3, recorded 1.14 scaled by host speed 0.95x (group)) | pass |
| n1k | c10_ws_us | us | 67.04 | 66.55 | 81.18 | 62.99 | rel: <= 99.37 (50% over 66.24, +20, recorded 62.99 scaled by host speed 0.95x (group)) | pass |
| n1k | c1_srv_us | us | 4.08 | 0.007 | 0.451 | 0.09 | rel: <= 3.15 (100% over 0.154, +3, recorded 0.09 scaled by host speed 0.58x (own-slower)) | pass |
| n1k | c1_us | us | 66.88 | 49.46 | 46.95 | 48.83 | rel: <= 77.03 (50% over 51.36, +20, recorded 48.83 scaled by host speed 0.95x (group)) | pass |
| n1k | c1_ws_srv_us | us | 2.39 | 0.006 | 1.12 | 0.171 | rel: <= 3.17 (100% over 0.171, +3, host speed 1.00x (own-capped)) | pass |
| n1k | c1_ws_us | us | 52.36 | 50.36 | 63.59 | 50.56 | rel: <= 79.76 (50% over 53.17, +20, recorded 50.56 scaled by host speed 0.95x (group)) | pass |
| n1k | m1000_srv_us | us | 73.15 | 63.71 | 144.3 | 66.41 | rel: <= 139.7 (100% over 69.84, +3, recorded 66.41 scaled by host speed 0.95x (group)) | pass |
| n1k | m1000_us | us | 872.3 | 869.9 | 948.6 | 743.9 | rel: <= 1,173 (50% over 782.3, +20, recorded 743.9 scaled by host speed 0.95x (group)) | pass |
| n1k | m1000_ws_srv_us | us | 152.1 | 68.15 | 174.3 | 78.68 | rel: <= 165.5 (100% over 82.75, +3, recorded 78.68 scaled by host speed 0.95x (group)) | pass |
| n1k | m1000_ws_us | us | 1,694 | 1,631 | 1,722 | 1,390 | rel: <= 2,193 (50% over 1,462, +20, recorded 1,390 scaled by host speed 0.95x (group)) | pass |
| n1k | m10_srv_us | us | 4.37 | 0.459 | 1.92 | 0.985 | rel: <= 4.37 (100% over 1.37, +3, recorded 0.985 scaled by host speed 0.72x (own-slower)) | pass |
| n1k | m10_us | us | 75.70 | 54.37 | 55.74 | 55.36 | rel: <= 87.32 (50% over 58.22, +20, recorded 55.36 scaled by host speed 0.95x (group)) | pass |
| n1k | m10_ws_srv_us | us | 4.06 | 0.944 | 2.15 | 1.01 | rel: <= 4.06 (100% over 1.06, +3, recorded 1.01 scaled by host speed 0.95x (group)) | pass |
| n1k | m10_ws_us | us | 67.81 | 63.16 | 63.97 | 62.61 | rel: <= 98.77 (50% over 65.85, +20, recorded 62.61 scaled by host speed 0.95x (group)) | pass |
| n1k | none_srv_us | us | 3.07 | 0.009 | 0.439 | 0.011 | rel: <= 3.02 (100% over 0.0167, +3, recorded 0.011 scaled by host speed 0.66x (own-slower)) | pass |
| n1k | none_us | us | 63.77 | 45.26 | 48.38 | 47.30 | rel: <= 74.62 (50% over 49.75, +20, recorded 47.30 scaled by host speed 0.95x (group)) | pass |
| n1k | zcard | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | c1000_srv_us | us | 6,262 | 143.9 | 598.1 | 158.9 | rel: <= 351.0 (100% over 175.5, +3, recorded 158.9 scaled by host speed 0.91x (group))<br>vs_redis: 0.24x Redis <= 3x | pass<br>pass |
| n1m | c1000_us | us | 7,312 | 956.4 | 1,410 | 858.4 | rel: <= 1,422 (50% over 948.0, +20, recorded 858.4 scaled by host speed 0.91x (group))<br>ratio: gain over v1.2.2 7.64x >= 4.50x (60% of recorded 7.50x) | pass<br>pass |
| n1m | c1000_ws_srv_us | us | 6,578 | 166.5 | 610.2 | 215.7 | rel: <= 476.4 (100% over 238.2, +3, recorded 215.7 scaled by host speed 0.91x (group))<br>vs_redis: 0.27x Redis <= 3x | pass<br>pass |
| n1m | c1000_ws_us | us | 8,480 | 1,709 | 2,184 | 1,548 | rel: <= 2,564 (50% over 1,709, +20, recorded 1,548 scaled by host speed 0.91x (group))<br>ratio: gain over v1.2.2 4.96x >= 3.22x (60% of recorded 5.37x) | pass<br>pass |
| n1m | c10_srv_us | us | 5,978 | 2.07 | 7.27 | 3.18 | rel: <= 7.02 (100% over 3.51, +3, recorded 3.18 scaled by host speed 0.91x (group))<br>vs_redis: 0.28x Redis <= 3x | pass<br>pass |
| n1m | c10_us | us | 6,097 | 56.09 | 60.68 | 66.32 | rel: <= 109.9 (50% over 73.23, +20, recorded 66.32 scaled by host speed 0.91x (group))<br>ratio: gain over v1.2.2 108.70x >= 48.90x (60% of recorded 81.50x) | pass<br>pass |
| n1m | c10_ws_srv_us | us | 5,955 | 2.17 | 7.3 | 3.94 | rel: <= 8.7 (100% over 4.35, +3, recorded 3.94 scaled by host speed 0.91x (group))<br>vs_redis: 0.30x Redis <= 3x | pass<br>pass |
| n1m | c10_ws_us | us | 6,081 | 64.61 | 68.53 | 73.77 | rel: <= 122.2 (50% over 81.46, +20, recorded 73.77 scaled by host speed 0.91x (group))<br>ratio: gain over v1.2.2 94.13x >= 46.62x (60% of recorded 77.70x) | pass<br>pass |
| n1m | c1_srv_us | us | 5,924 | 0.26 | 1.26 | 1.11 | rel: <= 4.22 (100% over 1.22, +3, recorded 1.11 scaled by host speed 0.91x (group)) | pass |
| n1m | c1_us | us | 6,029 | 47.67 | 49.80 | 56.75 | rel: <= 94.00 (50% over 62.67, +20, recorded 56.75 scaled by host speed 0.91x (group))<br>ratio: gain over v1.2.2 126.45x >= 55.26x (60% of recorded 92.10x) | pass<br>pass |
| n1m | c1_ws_srv_us | us | 5,912 | 0.293 | 1.07 | 1.43 | rel: <= 4.58 (100% over 1.58, +3, recorded 1.43 scaled by host speed 0.91x (group)) | pass |
| n1m | c1_ws_us | us | 6,017 | 50.09 | 49.66 | 61.75 | rel: <= 102.3 (50% over 68.19, +20, recorded 61.75 scaled by host speed 0.91x (group))<br>ratio: gain over v1.2.2 120.13x >= 52.69x (60% of recorded 87.81x) | pass<br>pass |
| n1m | m1000_srv_us | us | 5,372 | 147.5 | 410.2 | 242.6 | rel: <= 535.8 (100% over 267.9, +3, recorded 242.6 scaled by host speed 0.91x (group))<br>vs_redis: 0.36x Redis <= 3x | pass<br>pass |
| n1m | m1000_us | us | 6,421 | 958.6 | 1,237 | 943.7 | rel: <= 1,563 (50% over 1,042, +20, recorded 943.7 scaled by host speed 0.91x (group))<br>ratio: gain over v1.2.2 6.70x >= 3.71x (60% of recorded 6.18x) | pass<br>pass |
| n1m | m1000_ws_srv_us | us | 5,645 | 219.4 | 525.4 | 327.5 | rel: <= 723.3 (100% over 361.6, +3, recorded 327.5 scaled by host speed 0.91x (group))<br>vs_redis: 0.42x Redis <= 3x | pass<br>pass |
| n1m | m1000_ws_us | us | 7,522 | 1,772 | 2,102 | 1,640 | rel: <= 2,716 (50% over 1,811, +20, recorded 1,640 scaled by host speed 0.91x (group))<br>ratio: gain over v1.2.2 4.24x >= 2.60x (60% of recorded 4.34x) | pass<br>pass |
| n1m | m10_srv_us | us | 5,096 | 2.27 | 4.65 | 3.15 | rel: <= 6.95 (100% over 3.47, +3, recorded 3.15 scaled by host speed 0.91x (group))<br>vs_redis: 0.49x Redis <= 3x | pass<br>pass |
| n1m | m10_us | us | 5,204 | 57.64 | 57.85 | 58.31 | rel: <= 96.59 (50% over 64.39, +20, recorded 58.31 scaled by host speed 0.91x (group))<br>ratio: gain over v1.2.2 90.29x >= 47.87x (60% of recorded 79.78x) | pass<br>pass |
| n1m | m10_ws_srv_us | us | 5,129 | 2.51 | 4.95 | 5.7 | rel: <= 12.59 (100% over 6.29, +3, recorded 5.7 scaled by host speed 0.91x (group))<br>vs_redis: 0.51x Redis <= 3x | pass<br>pass |
| n1m | m10_ws_us | us | 5,251 | 65.67 | 66.79 | 83.89 | rel: <= 139.0 (50% over 92.64, +20, recorded 83.89 scaled by host speed 0.91x (group))<br>ratio: gain over v1.2.2 79.96x >= 31.93x (60% of recorded 53.22x) | pass<br>pass |
| n1m | none_srv_us | us | 4,985 | 0.06 | 1.31 | 1.02 | rel: <= 4.13 (100% over 1.13, +3, recorded 1.02 scaled by host speed 0.91x (group)) | pass |
| n1m | none_us | us | 5,135 | 44.70 | 59.94 | 54.67 | rel: <= 90.56 (50% over 60.38, +20, recorded 54.67 scaled by host speed 0.91x (group))<br>ratio: gain over v1.2.2 114.89x >= 51.78x (60% of recorded 86.30x) | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |

## 45-json-embedding-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| flat | bytes_per_doc | B | 118,385 | 13,686 | 27,651 | 13,540 | rel: <= 14,217 (5% over 13,540)<br>ratio: gain over v1.2.2 8.65x >= 5.25x (60% of recorded 8.74x)<br>vs_redis: 0.49x Redis <= 1x | pass<br>pass<br>pass |
| flat | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| flat | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| flat | knn_hits | docs | 10.00 | 10.00 | 10.00 | 10.00 | bound: == 10.00 | pass |
| flat | load_s | s | 4.51 | 4.34 | 4.46 | 4.56 | info | info |
| flat | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| flat | peak_per_doc | B | 118,386 | 13,693 | 27,667 | 13,542 | info | info |
| flat | rss_per_doc | B | 118,978 | 14,217 | 23,563 | 14,103 | info | info |
| hnsw | bytes_per_doc | B | 118,800 | 13,994 | 27,967 | 13,954 | rel: <= 14,652 (5% over 13,954)<br>ratio: gain over v1.2.2 8.49x >= 5.11x (60% of recorded 8.51x)<br>vs_redis: 0.50x Redis <= 1x | pass<br>pass<br>pass |
| hnsw | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| hnsw | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| hnsw | knn_hits | docs | 10.00 | 10.00 | 10.00 | 10.00 | bound: == 10.00 | pass |
| hnsw | load_s | s | 8.5 | 8.5 | 6 | 8.36 | info | info |
| hnsw | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| hnsw | peak_per_doc | B | 118,802 | 14,000 | 29,498 | 13,956 | info | info |
| hnsw | rss_per_doc | B | 119,416 | 14,561 | 24,539 | 14,502 | info | info |
| plain | bytes_per_doc | B | 111,657 | 6,994 | 19,779 | 6,993 | rel: <= 7,343 (5% over 6,993)<br>ratio: gain over v1.2.2 15.96x >= 9.58x (60% of recorded 15.97x)<br>vs_redis: 0.35x Redis <= 1x | pass<br>pass<br>pass |
| plain | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| plain | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| plain | load_s | s | 4.43 | 4.21 | 4.27 | 4.28 | info | info |
| plain | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| plain | number_forms_kept |  | 0 | 1 | 0 | 1 | bound: == 1 | pass |
| plain | peak_per_doc | B | 111,657 | 7,000 | 19,792 | 6,993 | info | info |
| plain | rss_per_doc | B | 112,044 | 7,412 | 16,563 | 7,417 | info | info |

## 47-bgsave-collections

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| hash | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| hash | bgsave_s | s | 4.82 | 4.8 | 4.02 | 4.69 | info | info |
| hash | cgroup_growth_mib | MiB | 1,311 | 645.5 | 489.5 | 656.7 | info | info |
| hash | dirty_peak_mib | MiB | 618.4 | 609.4 | 3.96 | 628.1 | info | info |
| hash | dump_mib | MiB | 641.2 | 641.2 | 549.6 | 641.2 | info | info |
| hash | growth_mib | MiB | 641.6 | 2.71 | 476.1 | 2.5 | bound: <= 128.0<br>rel: <= 18.50 (25% over 2.5, +16) | pass<br>pass |
| hash | idle_mib | MiB | 2,222 | 958.5 | 866.3 | 959.0 | rel: <= 1,007 (5% over 959.0) | pass |
| hash | peak_mib | MiB | 2,864 | 961.2 | 1,342 | 961.5 | info | info |
| hash | peak_x_idle | x | 1.29 | 1 | 1.55 | 1 | rel: <= 1.05 (5% over 1) | pass |
| hash | worst_write_ms | ms | 414.0 | 487.1 | 16.65 | 511.1 | rel: <= 766.7 (50% over 511.1, +10)<br>vs_v1_2_2: 1.18x v1.2.2 <= 1.3x | pass<br>pass |
| hash | writes | commands | 442,520 | 476,040 | 337,680 | 495,000 | info | info |
| zset | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| zset | bgsave_s | s | 4.14 | 3.39 | 3.34 | 3.28 | info | info |
| zset | cgroup_growth_mib | MiB | 941.3 | 466.3 | 352.5 | 468.3 | info | info |
| zset | dirty_peak_mib | MiB | 403.2 | 439.1 | 3.99 | 434.2 | info | info |
| zset | dump_mib | MiB | 458.1 | 458.1 | 412.2 | 458.1 | info | info |
| zset | growth_mib | MiB | 460.6 | 17.70 | 333.0 | 11.74 | bound: <= 128.0<br>rel: <= 27.74 (25% over 11.74, +16) | pass<br>pass |
| zset | idle_mib | MiB | 2,004 | 1,161 | 1,235 | 1,426 | rel: <= 1,498 (5% over 1,426) | pass |
| zset | peak_mib | MiB | 2,464 | 1,179 | 1,568 | 1,438 | info | info |
| zset | peak_x_idle | x | 1.23 | 1.02 | 1.27 | 1.01 | rel: <= 1.06 (5% over 1.01) | pass |
| zset | worst_write_ms | ms | 379.8 | 284.4 | 24.78 | 357.6 | rel: <= 536.4 (50% over 357.6, +10)<br>vs_v1_2_2: 0.75x v1.2.2 <= 1.3x | pass<br>pass |
| zset | writes | commands | 246,960 | 342,160 | 304,160 | 330,960 | info | info |

## 48-zset-rank-range

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | zadd_new_srv_us | us | 1.55 | 1.44 | 1.45 | 2.21 | info | info |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcard_after | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcount_srv_us | us | 75.01 | 0.333 | 1.15 | 0.857 | info | info |
| n100k | zcount_us | us | 157.9 | 46.50 | 46.75 | 49.94 | vs_v1_2_2: 0.29x v1.2.2 <= 1x | pass |
| n100k | zincrby_move_srv_us | us | 1.58 | 1.25 | 1.05 | 3.09 | info | info |
| n100k | zrange_deep_srv_us | us | 148.5 | 1 | 1.05 | 0.81 | info | info |
| n100k | zrange_deep_us | us | 214.6 | 61.33 | 56.44 | 60.88 | vs_v1_2_2: 0.29x v1.2.2 <= 1x | pass |
| n100k | zrangebyscore_10_srv_us | us | 1.22 | 1 | 1.28 | 1.1 | info | info |
| n100k | zrangebyscore_10_us | us | 70.98 | 61.14 | 60.81 | 67.34 | info | info |
| n100k | zrangebyscore_off_srv_us | us | 796.3 | 1.02 | 1.39 | 1.01 | info | info |
| n100k | zrangebyscore_off_us | us | 925.8 | 62.27 | 61.50 | 65.95 | vs_v1_2_2: 0.07x v1.2.2 <= 0.333333x | pass |
| n100k | zrank_srv_us | us | 137.3 | 1.04 | 0.877 | 0.29 | info | info |
| n100k | zrank_us | us | 197.4 | 62.78 | 44.86 | 48.60 | vs_v1_2_2: 0.32x v1.2.2 <= 1x | pass |
| n100k | zrem_srv_us | us | 0.998 | 0.308 | 1.07 | 2.05 | info | info |
| n100k | zrevrank_srv_us | us | 136.7 | 1.02 | 0.94 | 0.12 | info | info |
| n100k | zrevrank_us | us | 192.9 | 49.56 | 45.01 | 50.51 | vs_v1_2_2: 0.26x v1.2.2 <= 1x | pass |
| n1k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1k | zadd_new_srv_us | us | 1.03 | 1.03 | 1.16 | 2.17 | info | info |
| n1k | zcard | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1k | zcard_after | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1k | zcount_srv_us | us | 2.05 | 1.05 | 1.31 | 0.026 | info | info |
| n1k | zcount_us | us | 64.07 | 57.46 | 62.94 | 49.62 | info | info |
| n1k | zincrby_move_srv_us | us | 1.03 | 2.46 | 0.652 | 1.05 | info | info |
| n1k | zrange_deep_srv_us | us | 2.81 | 0.092 | 0.706 | 1.35 | info | info |
| n1k | zrange_deep_us | us | 70.06 | 58.37 | 56.10 | 71.39 | info | info |
| n1k | zrangebyscore_10_srv_us | us | 3.11 | 1.02 | 2.03 | 2.15 | info | info |
| n1k | zrangebyscore_10_us | us | 80.64 | 63.09 | 76.75 | 83.41 | info | info |
| n1k | zrangebyscore_off_srv_us | us | 9.24 | 1 | 2.21 | 1.01 | info | info |
| n1k | zrangebyscore_off_us | us | 75.14 | 61.29 | 70.16 | 63.55 | info | info |
| n1k | zrank_srv_us | us | 1.92 | 0.024 | 0.431 | 0.008 | info | info |
| n1k | zrank_us | us | 63.98 | 47.84 | 45.16 | 49.93 | info | info |
| n1k | zrem_srv_us | us | 0.0945 | 0.147 | 0.466 | 0.388 | info | info |
| n1k | zrevrank_srv_us | us | 2.02 | 0.013 | 0.884 | 0.007 | info | info |
| n1k | zrevrank_us | us | 64.19 | 46.40 | 60.71 | 51.97 | info | info |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | zadd_new_srv_us | us | 1.46 | 2.02 | 2.99 | 3.51 | info | info |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcard_after | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcount_srv_us | us | 800.2 | 1.02 | 2.17 | 2.18 | info | info |
| n1m | zcount_us | us | 868.1 | 46.95 | 61.97 | 67.40 | vs_v1_2_2: 0.05x v1.2.2 <= 0.333333x | pass |
| n1m | zincrby_move_srv_us | us | 2.93 | 3.12 | 1.47 | 2.82 | info | info |
| n1m | zrange_deep_srv_us | us | 1,721 | 1 | 2.08 | 2.02 | info | info |
| n1m | zrange_deep_us | us | 1,819 | 57.18 | 72.08 | 78.54 | vs_v1_2_2: 0.03x v1.2.2 <= 0.142857x | pass |
| n1m | zrangebyscore_10_srv_us | us | 1.83 | 1.01 | 2.64 | 2.96 | info | info |
| n1m | zrangebyscore_10_us | us | 62.04 | 61.40 | 76.22 | 82.85 | info | info |
| n1m | zrangebyscore_off_srv_us | us | 9,845 | 1.03 | 2.71 | 2.57 | info | info |
| n1m | zrangebyscore_off_us | us | 10,012 | 60.99 | 77.45 | 82.43 | vs_v1_2_2: 0.01x v1.2.2 <= 0.025x | pass |
| n1m | zrank_srv_us | us | 1,464 | 0.37 | 1.79 | 1.69 | info | info |
| n1m | zrank_us | us | 1,535 | 46.78 | 61.34 | 67.05 | vs_v1_2_2: 0.03x v1.2.2 <= 0.142857x | pass |
| n1m | zrem_srv_us | us | 2.07 | 1.95 | 0.838 | 0.958 | info | info |
| n1m | zrevrank_srv_us | us | 1,621 | 0.09 | 1.55 | 1.24 | info | info |
| n1m | zrevrank_us | us | 1,722 | 46.53 | 61.76 | 66.17 | vs_v1_2_2: 0.03x v1.2.2 <= 0.142857x | pass |

## 52-small-lists-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| load-batch | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| load-batch | push_s | s | 1.59 | 1.66 | 1.59 | 2.21 | info | info |
| load-batch | rss_per_element | B | 64.52 | 13.54 | 14.38 | 13.51 | rel: <= 14.86 (10% over 13.51, +1)<br>vs_redis: 0.94x Redis <= 1.5x<br>vs_v1_2_2: 0.21x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load-batch | usage_one | B | 3,144 | 3,974 | 3,641 | 3,974 | info | info |
| load-batch | used_per_element | B | 48.40 | 13.25 | 13.85 | 13.25 | rel: <= 14.25 (5% over 13.25, +1)<br>vs_redis: 0.96x Redis <= 1.3x<br>vs_v1_2_2: 0.27x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| load | push_s | s | 4.57 | 5.21 | 5.07 | 8.7 | info | info |
| load | rss_per_element | B | 76.14 | 14.08 | 14.36 | 14.07 | rel: <= 15.48 (10% over 14.07, +1)<br>vs_redis: 0.98x Redis <= 1.5x<br>vs_v1_2_2: 0.18x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load | usage_one | B | 3,144 | 4,134 | 3,641 | 4,134 | info | info |
| load | used_per_element | B | 59.70 | 13.78 | 13.85 | 13.78 | rel: <= 14.78 (5% over 13.78, +1)<br>vs_redis: 1.00x Redis <= 1.3x<br>vs_v1_2_2: 0.23x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size32 | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| size32 | push_s | s | 1.75 | 1.7 | 1.77 | 1.98 | info | info |
| size32 | rss_per_element | B | 80.52 | 35.68 | 35.60 | 35.63 | rel: <= 39.20 (10% over 35.63, +1)<br>vs_redis: 1.00x Redis <= 1.5x<br>vs_v1_2_2: 0.44x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size32 | usage_one | B | 9,744 | 10,566 | 10,376 | 10,566 | info | info |
| size32 | used_per_element | B | 64.40 | 35.22 | 34.76 | 35.22 | rel: <= 36.98 (5% over 35.22, +1)<br>vs_redis: 1.01x Redis <= 1.3x<br>vs_v1_2_2: 0.55x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size64 | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| size64 | push_s | s | 2.07 | 1.86 | 2.02 | 2.59 | info | info |
| size64 | rss_per_element | B | 112.5 | 69.66 | 70.64 | 69.63 | rel: <= 76.59 (10% over 69.63, +1)<br>vs_redis: 0.99x Redis <= 1.5x<br>vs_v1_2_2: 0.62x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size64 | usage_one | B | 19,344 | 20,198 | 20,323 | 20,198 | info | info |
| size64 | used_per_element | B | 96.40 | 67.33 | 69.03 | 67.33 | rel: <= 70.70 (5% over 67.33, +1)<br>vs_redis: 0.98x Redis <= 1.3x<br>vs_v1_2_2: 0.70x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| timeline | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| timeline | push_s | s | 49.07 | 39.46 | 50.63 | 46.84 | info | info |
| timeline | rss_per_element | B | 96.60 | 16.69 | 14.37 | 16.72 | rel: <= 18.40 (10% over 16.72, +1)<br>vs_redis: 1.16x Redis <= 1.4x<br>vs_v1_2_2: 0.17x v1.2.2 <= 0.5x | pass<br>pass<br>pass |
| timeline | usage_one | B | 3,144 | 4,134 | 3,641 | 4,134 | info | info |
| timeline | used_per_element | B | 64.40 | 13.79 | 13.87 | 13.79 | rel: <= 14.79 (5% over 13.79, +1)<br>vs_redis: 0.99x Redis <= 1.3x<br>vs_v1_2_2: 0.21x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| tiny | list_len | elements | 30.00 | 30.00 | 30.00 | 30.00 | bound: == 30.00 | pass |
| tiny | push_s | s | 0.499 | 0.466 | 0.454 | 0.832 | info | info |
| tiny | rss_per_element | B | 71.17 | 18.17 | 15.05 | 18.19 | info | info |
| tiny | usage_one | B | 444.0 | 518.0 | 401.0 | 518.0 | info | info |
| tiny | used_per_element | B | 53.03 | 17.31 | 14.80 | 17.30 | rel: <= 18.30 (5% over 17.30, +1)<br>vs_redis: 1.17x Redis <= 1.3x<br>vs_v1_2_2: 0.33x v1.2.2 <= 0.8x | pass<br>pass<br>pass |

## 53-large-string-writes

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| s64m | append_1k_srv_us | us | 37,037 | 0.559 | 1.35 | 1.09 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | append_1k_strlen | bytes | 67,142,656 | 73,255,936 | 73,255,936 | 73,255,936 | bound: == 73,255,936 | pass |
| s64m | append_1k_us | us | 37,250 | 50.69 | 50.84 | 56.95 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.00x Redis <= 2x | pass<br>pass |
| s64m | append_3b_srv_us | us | 37,208 | 0.014 | 0.333 | 0.048 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | append_3b_strlen | bytes | 67,108,963 | 67,126,873 | 67,126,873 | 67,126,873 | bound: == 67,126,873 | pass |
| s64m | append_3b_us | us | 37,421 | 45.87 | 44.43 | 48.98 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.03x Redis <= 2x | pass<br>pass |
| s64m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| s64m | bitfield_get_srv_us | us | 73,820 | 0.688 | 0.663 | 0.759 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | bitfield_get_us | us | 74,062 | 52.63 | 60.86 | 56.01 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 0.86x Redis <= 2x | pass<br>pass |
| s64m | setbit_change_srv_us | us | 75,018 | 1.01 | 0.34 | 1.77 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setbit_change_us | us | 75,246 | 47.91 | 46.65 | 55.04 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.03x Redis <= 2x | pass<br>pass |
| s64m | setbit_noop_srv_us | us | 36,555 | 1.01 | 0.282 | 0.206 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setbit_noop_us | us | 36,776 | 51.85 | 46.48 | 51.28 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.12x Redis <= 2x | pass<br>pass |
| s64m | setrange_gap_srv_us | us | 75,764 | 0.551 | 1.77 | 0.677 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setrange_gap_strlen | bytes | 67,142,755 | 73,273,945 | 73,273,945 | 73,273,945 | bound: == 73,273,945 | pass |
| s64m | setrange_gap_us | us | 75,998 | 47.85 | 61.36 | 54.55 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 0.78x Redis <= 2x | pass<br>pass |
| s64m | setrange_grow_srv_us | us | 76,038 | 0.816 | 0.484 | 2.01 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setrange_grow_strlen | bytes | 67,108,963 | 67,126,873 | 67,126,873 | 67,126,873 | bound: == 67,126,873 | pass |
| s64m | setrange_grow_us | us | 76,271 | 49.93 | 48.92 | 69.51 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.02x Redis <= 2x | pass<br>pass |

## 55-idle-connection-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio-idle | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| tokio-idle | open_s | s | 6.47 | 0.326 | 1.23 | 4.47 | info | info |
| tokio-idle | rss_per_conn | B | 23,493 | 12,143 | 2,021 | 11,913 | rel: <= 13,105 (10% over 11,913, +1024) | pass |
| tokio-idle | used_per_conn | B | 27,080 | 11,643 | 2,799 | 11,408 | rel: <= 11,978 (5% over 11,408, +256)<br>ratio: gain over v1.2.2 2.33x >= 1.42x (60% of recorded 2.37x) | pass<br>pass |
| tokio-ping | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| tokio-ping | open_s | s | 5.56 | 0.437 | 0.324 | 5.63 | info | info |
| tokio-ping | rss_per_conn | B | 23,493 | 12,176 | 5,192 | 11,945 | rel: <= 13,140 (10% over 11,945, +1024) | pass |
| tokio-ping | used_per_conn | B | 27,080 | 11,651 | 2,800 | 11,416 | rel: <= 11,986 (5% over 11,416, +256)<br>ratio: gain over v1.2.2 2.32x >= 1.42x (60% of recorded 2.37x) | pass<br>pass |
| uring-idle | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| uring-idle | open_s | s | 0.273 | 0.321 | 1.24 | 0.267 | info | info |
| uring-idle | rss_per_conn | B | 19,413 | 12,993 | 2,026 | 12,549 | rel: <= 13,804 (10% over 12,549, +1024) | pass |
| uring-idle | used_per_conn | B | 170,616 | 12,659 | 2,799 | 12,223 | rel: <= 12,834 (5% over 12,223, +256)<br>ratio: gain over v1.2.2 13.48x >= 8.38x (60% of recorded 13.96x) | pass<br>pass |
| uring-ping | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| uring-ping | open_s | s | 0.453 | 0.397 | 0.349 | 0.342 | info | info |
| uring-ping | rss_per_conn | B | 19,448 | 13,021 | 5,104 | 12,581 | rel: <= 13,839 (10% over 12,581, +1024) | pass |
| uring-ping | used_per_conn | B | 170,616 | 12,667 | 2,800 | 12,231 | rel: <= 12,843 (5% over 12,231, +256)<br>ratio: gain over v1.2.2 13.47x >= 8.37x (60% of recorded 13.95x) | pass<br>pass |

## 57-xinfo-stream-nodes

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| per-node | radix_tree_keys | keys | - | 100,000 | - | 100,000 | bound: == 100,000 | pass |
| per-node | xadd_alone_avg_ms | ms | - | 0.031 | - | 0.034 | info | info |
| per-node | xadd_alone_max_ms | ms | - | 0.255 | - | 0.071 | info | info |
| per-node | xadd_alone_p99_ms | ms | - | 0.047 | - | 0.055 | info | info |
| per-node | xadd_beside_avg_ms | ms | - | 0.043 | - | 0.046 | info | info |
| per-node | xadd_beside_max_ms | ms | - | 0.095 | - | 0.599 | info | info |
| per-node | xadd_beside_p99_ms | ms | - | 0.071 | - | 0.071 | info | info |
| per-node | xinfo_avg_ms | ms | - | 0.112 | - | 0.111 | info | info |
| per-node | xinfo_beside_avg_ms | ms | - | 0.0988 | - | 0.0989 | info | info |
| per-node | xinfo_beside_calls | calls | - | 2,983 | - | 3,060 | bound: >= 5 | pass |
| per-node | xinfo_p99_ms | ms | - | 0.149 | - | 0.133 | info | info |
| per-node | xinfo_srv_us | us | - | 8.4 | - | 7.14 | rel: <= 26.85 (100% over 6.85, +20, recorded 7.14 scaled by host speed 1.04x (host)) | pass |
| s1m | radix_tree_keys | keys | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| s1m | xadd_alone_avg_ms | ms | 0.032 | 0.029 | 0.035 | 0.037 | info | info |
| s1m | xadd_alone_max_ms | ms | 0.071 | 0.063 | 0.327 | 0.391 | info | info |
| s1m | xadd_alone_p99_ms | ms | 0.047 | 0.047 | 0.055 | 0.063 | info | info |
| s1m | xadd_beside_avg_ms | ms | 9.17 | 0.039 | 0.038 | 0.04 | info | info |
| s1m | xadd_beside_max_ms | ms | 38.05 | 0.071 | 0.287 | 0.495 | info | info |
| s1m | xadd_beside_p99_ms | ms | 29.89 | 0.063 | 0.063 | 0.063 | vs_v1_2_2: 0.00x v1.2.2 <= 0.2x | pass |
| s1m | xinfo_avg_ms | ms | 29.41 | 0.0813 | 0.079 | 0.107 | vs_v1_2_2: 0.00x v1.2.2 <= 0.1x<br>vs_redis: 1.03x Redis <= 3x | pass<br>pass |
| s1m | xinfo_beside_avg_ms | ms | 29.69 | 0.0903 | 0.0856 | 0.105 | info | info |
| s1m | xinfo_beside_calls | calls | 626.0 | 3,149 | 3,259 | 2,758 | bound: >= 5 | pass |
| s1m | xinfo_p99_ms | ms | 29.71 | 0.106 | 0.103 | 0.132 | info | info |
| s1m | xinfo_srv_us | us | 29,154 | 3.15 | 2.68 | 6.17 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>rel: <= 26.14 (100% over 6.14, +20, recorded 6.17 scaled by host speed 1.00x (group)) | pass<br>pass |

## 58-rss-per-key

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| 10k-4k | rss_mb | MiB | 53.58 | 56.67 | 63.29 | 56.54 | vs_redis: 0.90x Redis <= 1.1x | pass |
| 10k-4k | rss_over_used | x | 1.28 | 1.33 | 1.25 | 1.33 | rel: <= 1.39 (5% over 1.33) | pass |
| 10k-4k | used_mb | MiB | 41.75 | 42.60 | 50.74 | 42.59 | info | info |
| 10k-mixed-conns | rss_mb | MiB | 124.6 | 84.91 | 123.6 | 84.77 | vs_redis: 0.69x Redis <= 1.1x | pass |
| 10k-mixed-conns | rss_over_used | x | 1.81 | 1.22 | 1.67 | 1.22 | rel: <= 1.28 (5% over 1.22) | pass |
| 10k-mixed-conns | used_mb | MiB | 68.90 | 69.62 | 73.95 | 69.56 | info | info |
| 10k-mixed | rss_mb | MiB | 80.36 | 83.33 | 86.81 | 83.23 | vs_redis: 0.96x Redis <= 1.1x | pass |
| 10k-mixed | rss_over_used | x | 1.17 | 1.2 | 1.17 | 1.2 | rel: <= 1.26 (5% over 1.2) | pass |
| 10k-mixed | used_mb | MiB | 68.54 | 69.18 | 73.91 | 69.17 | info | info |
| 200k-4k | rss_mb | MiB | 820.4 | 839.9 | 1,023 | 838.5 | vs_redis: 0.82x Redis <= 1.1x | pass |
| 200k-4k | rss_over_used | x | 1.02 | 1.02 | 1.02 | 1.02 | rel: <= 1.07 (5% over 1.02) | pass |
| 200k-4k | used_mb | MiB | 807.0 | 823.8 | 998.5 | 823.8 | info | info |
| 50k-4k | rss_mb | MiB | 214.6 | 221.1 | 264.8 | 220.9 | vs_redis: 0.84x Redis <= 1.1x | pass |
| 50k-4k | rss_over_used | x | 1.06 | 1.07 | 1.06 | 1.07 | rel: <= 1.12 (5% over 1.07) | pass |
| 50k-4k | used_mb | MiB | 202.8 | 207.0 | 250.2 | 207.0 | info | info |
| full-10k-4k | rss_mb | MiB | 89.24 | 59.52 | 63.35 | 60.17 | vs_redis: 0.94x Redis <= 1.1x | pass |
| full-10k-4k | rss_over_used | x | 2.14 | 1.4 | 1.25 | 1.41 | rel: <= 1.48 (5% over 1.41)<br>ratio: gain over v1.2.2 1.53x >= 0.91x (60% of recorded 1.51x) | pass<br>pass |
| full-10k-4k | used_mb | MiB | 41.78 | 42.63 | 50.74 | 42.62 | info | info |
| full-10k-mixed-conns | rss_mb | MiB | 338.1 | 88.66 | 119.5 | 89.14 | vs_redis: 0.74x Redis <= 1.1x | pass |
| full-10k-mixed-conns | rss_over_used | x | 4.9 | 1.27 | 1.62 | 1.28 | rel: <= 1.35 (5% over 1.28)<br>ratio: gain over v1.2.2 3.85x >= 2.26x (60% of recorded 3.76x) | pass<br>pass |
| full-10k-mixed-conns | used_mb | MiB | 68.92 | 69.65 | 73.95 | 69.59 | info | info |
| full-10k-mixed | rss_mb | MiB | 116.1 | 86.09 | 86.78 | 86.38 | vs_redis: 0.99x Redis <= 1.1x | pass |
| full-10k-mixed | rss_over_used | x | 1.69 | 1.24 | 1.17 | 1.25 | rel: <= 1.31 (5% over 1.25)<br>ratio: gain over v1.2.2 1.36x >= 0.80x (60% of recorded 1.33x) | pass<br>pass |
| full-10k-mixed | used_mb | MiB | 68.57 | 69.21 | 73.91 | 69.21 | info | info |
| full-200k-4k | rss_mb | MiB | 1,104 | 841.6 | 1,023 | 842.1 | vs_redis: 0.82x Redis <= 1.1x | pass |
| full-200k-4k | rss_over_used | x | 1.37 | 1.02 | 1.02 | 1.02 | rel: <= 1.07 (5% over 1.02)<br>ratio: gain over v1.2.2 1.34x >= 0.80x (60% of recorded 1.34x) | pass<br>pass |
| full-200k-4k | used_mb | MiB | 807.0 | 823.8 | 998.5 | 823.8 | info | info |
| full-50k-4k | rss_mb | MiB | 302.2 | 223.9 | 264.6 | 224.8 | vs_redis: 0.85x Redis <= 1.1x | pass |
| full-50k-4k | rss_over_used | x | 1.49 | 1.08 | 1.06 | 1.09 | rel: <= 1.14 (5% over 1.09)<br>ratio: gain over v1.2.2 1.38x >= 0.83x (60% of recorded 1.38x) | pass<br>pass |
| full-50k-4k | used_mb | MiB | 202.8 | 207.0 | 250.2 | 207.0 | info | info |
| full-idle | rss_mb | MiB | 36.27 | 17.33 | 12.54 | 18.50 | rel: <= 20.50 (10% over 18.50, +2) | pass |
| full-idle | used_mb | MiB | 1.45 | 1.42 | 0.775 | 1.41 | info | info |
| idle | rss_mb | MiB | 12.67 | 15.05 | 12.46 | 15.28 | rel: <= 17.28 (10% over 15.28, +2) | pass |
| idle | used_mb | MiB | 1.42 | 1.39 | 0.775 | 1.38 | info | info |

## 59-zremrangebylex

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | empty_srv_us | us | 948.9 | 1.23 | 0.963 | 1.5 | info | info |
| n100k | empty_us | us | 1,063 | 48.11 | 49.65 | 50.73 | vs_v1_2_2: 0.05x v1.2.2 <= 0.25x<br>vs_redis: 0.97x Redis <= 2x | pass<br>pass |
| n100k | remove10_srv_us | us | 908.1 | 6.53 | 2.47 | 7.33 | info | info |
| n100k | remove10_us | us | 976.1 | 55.25 | 49.11 | 60.06 | vs_v1_2_2: 0.06x v1.2.2 <= 0.25x<br>vs_redis: 1.12x Redis <= 2x | pass<br>pass |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcard_after | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n10k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n10k | empty_srv_us | us | 87.09 | 1.04 | 0.588 | 2.97 | info | info |
| n10k | empty_us | us | 139.3 | 48.87 | 48.44 | 69.70 | info | info |
| n10k | remove10_srv_us | us | 96.67 | 7.46 | 1.71 | 8.27 | info | info |
| n10k | remove10_us | us | 153.2 | 70.08 | 51.97 | 78.06 | info | info |
| n10k | zcard | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | zcard_after | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | empty_srv_us | us | 14,196 | 1.79 | 1.29 | 4.05 | info | info |
| n1m | empty_us | us | 14,439 | 48.58 | 46.36 | 69.93 | vs_v1_2_2: 0.00x v1.2.2 <= 0.0166667x<br>vs_redis: 1.05x Redis <= 2x | pass<br>pass |
| n1m | remove10_srv_us | us | 13,574 | 6.76 | 2.82 | 9.26 | info | info |
| n1m | remove10_us | us | 13,737 | 54.82 | 50.10 | 78.29 | vs_v1_2_2: 0.00x v1.2.2 <= 0.0166667x<br>vs_redis: 1.09x Redis <= 2x | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcard_after | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |

## 60-instruction-counts

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| access | access_overhead_pct_GET_100_p16 | % | - | 2.4 | - | 2.43 | bound: <= 3 | pass |
| access | access_overhead_pct_GET_1K_p16 | % | - | 1.85 | - | 1.89 | bound: <= 3 | pass |
| access | access_overhead_pct_HGET | % | - | 2.03 | - | 1.93 | bound: <= 3 | pass |
| access | access_overhead_pct_INCR | % | - | 1.71 | - | 1.75 | bound: <= 3 | pass |
| access | access_overhead_pct_LPOP | % | - | 1.4 | - | 1.65 | bound: <= 3 | pass |
| access | access_overhead_pct_LPUSH | % | - | 1.37 | - | 1.68 | bound: <= 3 | pass |
| access | access_overhead_pct_MGET16 | % | - | 0.467 | - | 0.62 | bound: <= 3 | pass |
| access | access_overhead_pct_SET_100_p16 | % | - | 1.88 | - | 1.88 | bound: <= 3 | pass |
| access | access_overhead_pct_SET_1K_p16 | % | - | 1.71 | - | 1.9 | bound: <= 3 | pass |
| access | ir_GET_100_p16_no | instr | - | 2,870 | - | 2,883 | rel: <= 2,969 (3% over 2,883) | pass |
| access | ir_GET_100_p16_yes | instr | - | 2,939 | - | 2,953 | rel: <= 3,042 (3% over 2,953) | pass |
| access | ir_GET_1K_p16_no | instr | - | 3,344 | - | 3,438 | rel: <= 3,610 (5% over 3,438) | pass |
| access | ir_GET_1K_p16_yes | instr | - | 3,406 | - | 3,503 | rel: <= 3,678 (5% over 3,503) | pass |
| access | ir_HGET_no | instr | - | 3,843 | - | 3,843 | rel: <= 3,958 (3% over 3,843) | pass |
| access | ir_HGET_yes | instr | - | 3,921 | - | 3,917 | rel: <= 4,035 (3% over 3,917) | pass |
| access | ir_INCR_no | instr | - | 4,102 | - | 4,055 | rel: <= 4,177 (3% over 4,055) | pass |
| access | ir_INCR_yes | instr | - | 4,172 | - | 4,126 | rel: <= 4,250 (3% over 4,126) | pass |
| access | ir_LPOP_no | instr | - | 4,370 | - | 4,308 | rel: <= 4,437 (3% over 4,308) | pass |
| access | ir_LPOP_yes | instr | - | 4,431 | - | 4,379 | rel: <= 4,510 (3% over 4,379) | pass |
| access | ir_LPUSH_no | instr | - | 4,386 | - | 4,342 | rel: <= 4,472 (3% over 4,342) | pass |
| access | ir_LPUSH_yes | instr | - | 4,446 | - | 4,415 | rel: <= 4,547 (3% over 4,415) | pass |
| access | ir_MGET16_no | instr | - | 19,287 | - | 20,487 | rel: <= 21,102 (3% over 20,487) | pass |
| access | ir_MGET16_yes | instr | - | 19,377 | - | 20,614 | rel: <= 21,232 (3% over 20,614) | pass |
| access | ir_SET_100_p16_no | instr | - | 3,558 | - | 3,564 | rel: <= 3,671 (3% over 3,564) | pass |
| access | ir_SET_100_p16_yes | instr | - | 3,625 | - | 3,631 | rel: <= 3,740 (3% over 3,631) | pass |
| access | ir_SET_1K_p16_no | instr | - | 3,797 | - | 3,739 | rel: <= 3,926 (5% over 3,739) | pass |
| access | ir_SET_1K_p16_yes | instr | - | 3,862 | - | 3,810 | rel: <= 4,000 (5% over 3,810) | pass |
| core | ir_DEL | instr | 4,032 | 3,986 | - | 3,953 | rel: <= 4,072 (3% over 3,953) | pass |
| core | ir_GET_100 | instr | 2,929 | 2,866 | - | 2,888 | rel: <= 2,975 (3% over 2,888) | pass |
| core | ir_GET_1K | instr | 3,420 | 3,508 | - | 3,436 | rel: <= 3,608 (5% over 3,436) | pass |
| core | ir_INCR | instr | 4,105 | 4,099 | - | 4,057 | rel: <= 4,179 (3% over 4,057) | pass |
| core | ir_LPOP | instr | 4,304 | 4,027 | - | 4,151 | rel: <= 4,276 (3% over 4,151) | pass |
| core | ir_LPUSH | instr | 4,127 | 3,980 | - | 4,027 | rel: <= 4,148 (3% over 4,027) | pass |
| core | ir_RPUSH | instr | 4,880 | 4,772 | - | 4,805 | rel: <= 4,949 (3% over 4,805) | pass |
| core | ir_SET_100 | instr | 3,641 | 3,555 | - | 3,564 | rel: <= 3,671 (3% over 3,564) | pass |
| core | ir_SET_1K | instr | 4,566 | 3,797 | - | 3,741 | rel: <= 3,928 (5% over 3,741) | pass |
| hashes | ir_HDEL_HSET_H10 | instr | 10,427 | 8,829 | - | 8,775 | rel: <= 9,038 (3% over 8,775) | pass |
| hashes | ir_HDEL_HSET_H100000 | instr | 10,278 | 9,136 | - | 9,079 | rel: <= 9,351 (3% over 9,079) | pass |
| hashes | ir_HDEL_HSET_H128 | instr | 12,810 | 9,377 | - | 9,321 | rel: <= 9,601 (3% over 9,321) | pass |
| hashes | ir_HGETALL_H10 | instr | 11,627 | 6,985 | - | 6,978 | rel: <= 7,187 (3% over 6,978) | pass |
| hashes | ir_HGETALL_H100000 | instr | 75,397,265 | 29,014,939 | - | 28,912,940 | rel: <= 29,780,328 (3% over 28,912,940) | pass |
| hashes | ir_HGETALL_H128 | instr | 100,886 | 43,632 | - | 43,610 | rel: <= 44,918 (3% over 43,610) | pass |
| hashes | ir_HGET_HIT_H10 | instr | 3,777 | 3,330 | - | 3,422 | rel: <= 3,525 (3% over 3,422) | pass |
| hashes | ir_HGET_HIT_H100000 | instr | 3,782 | 3,433 | - | 3,523 | rel: <= 3,629 (3% over 3,523) | pass |
| hashes | ir_HGET_HIT_H128 | instr | 3,778 | 3,396 | - | 3,491 | rel: <= 3,596 (3% over 3,491) | pass |
| hashes | ir_HINCRBY_H10 | instr | 5,814 | 5,211 | - | 5,288 | rel: <= 5,447 (3% over 5,288) | pass |
| hashes | ir_HINCRBY_H100000 | instr | 5,818 | 5,251 | - | 5,295 | rel: <= 5,454 (3% over 5,295) | pass |
| hashes | ir_HINCRBY_H128 | instr | 5,815 | 5,427 | - | 5,504 | rel: <= 5,669 (3% over 5,504) | pass |
| hashes | ir_HMGET_H10 | instr | 7,404 | 5,758 | - | 6,126 | rel: <= 6,310 (3% over 6,126) | pass |
| hashes | ir_HMGET_H100000 | instr | 7,420 | 6,090 | - | 6,462 | rel: <= 6,656 (3% over 6,462) | pass |
| hashes | ir_HMGET_H128 | instr | 7,399 | 6,073 | - | 6,443 | rel: <= 6,636 (3% over 6,443) | pass |
| hashes | ir_HSET_H10 | instr | 5,144 | 3,829 | - | 3,855 | rel: <= 3,971 (3% over 3,855) | pass |
| hashes | ir_HSET_H100000 | instr | 5,154 | 3,999 | - | 4,027 | rel: <= 4,148 (3% over 4,027) | pass |
| hashes | ir_HSET_H128 | instr | 5,147 | 3,893 | - | 3,923 | rel: <= 4,041 (3% over 3,923) | pass |
| search | ir_aggregate_filter_knn_ttl0 | instr | - | 6,248,300 | - | 6,239,214 | rel: <= 6,301,606 (1% over 6,239,214) | pass |
| search | ir_aggregate_filter_knn_ttl1 | instr | - | 10,844,899 | - | 10,842,915 | rel: <= 10,951,344 (1% over 10,842,915) | pass |
| search | ir_aggregate_knn_ttl0 | instr | - | 18,171,552 | - | 18,226,077 | rel: <= 18,408,338 (1% over 18,226,077) | pass |
| search | ir_aggregate_knn_ttl1 | instr | - | 21,655,119 | - | 21,699,569 | rel: <= 21,916,565 (1% over 21,699,569) | pass |
| search | ir_search_filter_knn_ttl0 | instr | - | 313,706 | - | 354,857 | rel: <= 358,406 (1% over 354,857) | pass |
| search | ir_search_filter_knn_ttl1 | instr | - | 4,637,981 | - | 4,712,555 | rel: <= 4,759,681 (1% over 4,712,555) | pass |
| search | ir_search_knn_ttl0 | instr | - | 510,837 | - | 561,935 | rel: <= 567,554 (1% over 561,935) | pass |
| search | ir_search_knn_ttl1 | instr | - | 518,382 | - | 566,432 | rel: <= 572,096 (1% over 566,432) | pass |
| search | ir_search_tag_ttl0 | instr | - | 98,742 | - | 182,344 | rel: <= 184,167 (1% over 182,344) | pass |
| search | ir_search_tag_ttl1 | instr | - | 4,433,070 | - | 4,517,048 | rel: <= 4,562,218 (1% over 4,517,048) | pass |
| sets | ir_SADD_I512 | instr | - | 3,700 | - | 3,725 | rel: <= 3,837 (3% over 3,725) | pass |
| sets | ir_SADD_S100000 | instr | - | 3,800 | - | 3,826 | rel: <= 3,941 (3% over 3,826) | pass |
| sets | ir_SADD_S128 | instr | - | 3,735 | - | 3,761 | rel: <= 3,874 (3% over 3,761) | pass |
| sets | ir_SINTERSTORE_S100000 | instr | - | 725,738 | - | 806,507 | rel: <= 830,702 (3% over 806,507) | pass |
| sets | ir_SISMEMBER_HIT_I512 | instr | - | 3,464 | - | 3,491 | rel: <= 3,596 (3% over 3,491) | pass |
| sets | ir_SISMEMBER_HIT_S100000 | instr | - | 3,554 | - | 3,595 | rel: <= 3,703 (3% over 3,595) | pass |
| sets | ir_SISMEMBER_HIT_S128 | instr | - | 3,497 | - | 3,534 | rel: <= 3,640 (3% over 3,534) | pass |
| sets | ir_SMEMBERS_S100000 | instr | - | 10,386,005 | - | 15,825,287 | rel: <= 16,300,046 (3% over 15,825,287) | pass |
| sets | ir_SMISMEMBER_I512 | instr | - | 5,911 | - | 6,066 | rel: <= 6,248 (3% over 6,066) | pass |
| sets | ir_SMISMEMBER_S100000 | instr | - | 6,181 | - | 6,342 | rel: <= 6,532 (3% over 6,342) | pass |
| sets | ir_SMISMEMBER_S128 | instr | - | 6,056 | - | 6,220 | rel: <= 6,407 (3% over 6,220) | pass |
| sets | ir_SPOP_SADD_I512 | instr | - | 8,537 | - | 8,492 | rel: <= 8,747 (3% over 8,492) | pass |
| sets | ir_SPOP_SADD_S100000 | instr | - | 8,765 | - | 8,722 | rel: <= 8,984 (3% over 8,722) | pass |
| sets | ir_SPOP_SADD_S128 | instr | - | 9,665 | - | 9,622 | rel: <= 9,911 (3% over 9,622) | pass |
| sets | ir_SREM_SADD_I512 | instr | - | 8,391 | - | 8,330 | rel: <= 8,580 (3% over 8,330) | pass |
| sets | ir_SREM_SADD_S100000 | instr | - | 8,666 | - | 8,605 | rel: <= 8,863 (3% over 8,605) | pass |
| sets | ir_SREM_SADD_S128 | instr | - | 9,583 | - | 9,524 | rel: <= 9,810 (3% over 9,524) | pass |
| sets | ir_SUNIONSTORE_S100000 | instr | - | 39,389,092 | - | 49,851,912 | rel: <= 51,347,469 (3% over 49,851,912) | pass |
| stream | ir_SET_100 | instr | 3,640 | 3,558 | - | 3,563 | rel: <= 3,670 (3% over 3,563) | pass |
| stream | ir_SET_100_AOF | instr | 6,885 | 6,786 | - | 7,000 | rel: <= 7,210 (3% over 7,000) | pass |
| stream | ir_SET_100_BACKLOG | instr | 7,167 | 4,629 | - | 4,610 | rel: <= 4,748 (3% over 4,610) | pass |
| stream | ir_SET_100_REPLICA | instr | 8,311 | 5,071 | - | 5,020 | rel: <= 5,171 (3% over 5,020) | pass |
| tags | ir_EVALSHA_ALONE | instr | 19,400 | 17,810 | - | 17,620 | rel: <= 18,149 (3% over 17,620) | pass |
| tags | ir_EVALSHA_TAG | instr | 20,673 | 16,748 | - | 16,420 | rel: <= 16,913 (3% over 16,420) | pass |
| tags | ir_GET_100 | instr | 3,080 | 2,847 | - | 2,825 | rel: <= 2,910 (3% over 2,825) | pass |
| tags | ir_GET_TAG | instr | 3,229 | 3,128 | - | 3,108 | rel: <= 3,201 (3% over 3,108) | pass |
| tags | ir_MGET10 | instr | 13,271 | 12,206 | - | 12,895 | rel: <= 13,282 (3% over 12,895) | pass |
| tags | ir_MULTI_2SET | instr | 19,935 | 20,713 | - | 20,337 | rel: <= 20,947 (3% over 20,337) | pass |
| tags | ir_SET_100 | instr | 3,915 | 3,626 | - | 3,649 | rel: <= 3,758 (3% over 3,649) | pass |
| tags | ir_SET_TAG | instr | 4,138 | 4,041 | - | 3,971 | rel: <= 4,090 (3% over 3,971) | pass |
| zsets | ir_GEOSEARCH_Z100000 | instr | 175,757 | 185,673 | - | 184,049 | rel: <= 193,251 (5% over 184,049) | pass |
| zsets | ir_GEOSEARCH_Z128 | instr | 60,790 | 73,053 | - | 73,401 | rel: <= 75,603 (3% over 73,401) | pass |
| zsets | ir_ZADD_EXISTING_Z100000 | instr | 7,856 | 7,293 | - | 7,277 | rel: <= 7,641 (5% over 7,277) | pass |
| zsets | ir_ZADD_EXISTING_Z128 | instr | 7,161 | 7,163 | - | 7,158 | rel: <= 7,373 (3% over 7,158) | pass |
| zsets | ir_ZADD_ZREMRANGEBYRANK_Z100000 | instr | 2,849,197 | 13,011 | - | 13,097 | rel: <= 13,752 (5% over 13,097) | pass |
| zsets | ir_ZADD_ZREMRANGEBYRANK_Z128 | instr | 16,113 | 12,224 | - | 12,262 | rel: <= 12,630 (3% over 12,262) | pass |
| zsets | ir_ZCOUNT_Z100000 | instr | 162,125 | 5,533 | - | 5,597 | rel: <= 5,877 (5% over 5,597) | pass |
| zsets | ir_ZCOUNT_Z128 | instr | 6,461 | 5,438 | - | 5,451 | rel: <= 5,615 (3% over 5,451) | pass |
| zsets | ir_ZINCRBY_Z100000 | instr | 7,397 | 6,122 | - | 6,188 | rel: <= 6,497 (5% over 6,188) | pass |
| zsets | ir_ZINCRBY_Z128 | instr | 6,822 | 5,852 | - | 5,917 | rel: <= 6,095 (3% over 5,917) | pass |
| zsets | ir_ZLEXCOUNT_EQ_Z100000 | instr | 22,618,830 | 8,582 | - | 8,641 | rel: <= 9,073 (5% over 8,641) | pass |
| zsets | ir_ZLEXCOUNT_EQ_Z128 | instr | 35,296 | 6,506 | - | 6,562 | rel: <= 6,759 (3% over 6,562) | pass |
| zsets | ir_ZPOPMIN_ZADD_Z100000 | instr | 11,913 | 11,638 | - | 11,638 | rel: <= 12,220 (5% over 11,638) | pass |
| zsets | ir_ZPOPMIN_ZADD_Z128 | instr | 11,464 | 11,703 | - | 11,695 | rel: <= 12,046 (3% over 11,695) | pass |
| zsets | ir_ZRANGEBYLEX_EQ_Z100000 | instr | 8,295,321 | 9,776 | - | 10,583 | rel: <= 11,112 (5% over 10,583) | pass |
| zsets | ir_ZRANGEBYLEX_EQ_Z128 | instr | 24,372 | 8,587 | - | 9,195 | rel: <= 9,471 (3% over 9,195) | pass |
| zsets | ir_ZRANGEBYSCORE_OFFSET_Z100000 | instr | 11,346,242 | 8,182 | - | 8,858 | rel: <= 9,301 (5% over 8,858) | pass |
| zsets | ir_ZRANGEBYSCORE_OFFSET_Z128 | instr | 26,272 | 7,793 | - | 8,501 | rel: <= 8,756 (3% over 8,501) | pass |
| zsets | ir_ZRANGEBYSCORE_Z100000 | instr | 12,631 | 8,239 | - | 8,853 | rel: <= 9,296 (5% over 8,853) | pass |
| zsets | ir_ZRANGEBYSCORE_Z128 | instr | 11,493 | 8,033 | - | 8,663 | rel: <= 8,923 (3% over 8,663) | pass |
| zsets | ir_ZRANGE_0_9_Z100000 | instr | 8,641 | 6,082 | - | 6,757 | rel: <= 7,095 (5% over 6,757) | pass |
| zsets | ir_ZRANGE_0_9_Z128 | instr | 8,608 | 6,299 | - | 6,995 | rel: <= 7,205 (3% over 6,995) | pass |
| zsets | ir_ZRANGE_DEEP_Z100000 | instr | 1,042,721 | 6,821 | - | 7,424 | rel: <= 7,795 (5% over 7,424) | pass |
| zsets | ir_ZRANGE_DEEP_Z128 | instr | 9,758 | 6,454 | - | 7,061 | rel: <= 7,273 (3% over 7,061) | pass |
| zsets | ir_ZRANK_Z100000 | instr | 831,624 | 4,001 | - | 4,027 | rel: <= 4,228 (5% over 4,027) | pass |
| zsets | ir_ZRANK_Z128 | instr | 4,981 | 3,325 | - | 3,403 | rel: <= 3,505 (3% over 3,403) | pass |
| zsets | ir_ZREVRANK_Z100000 | instr | 910,569 | 4,061 | - | 3,988 | rel: <= 4,187 (5% over 3,988) | pass |
| zsets | ir_ZREVRANK_Z128 | instr | 4,942 | 3,300 | - | 3,306 | rel: <= 3,405 (3% over 3,306) | pass |
| zsets | ir_ZSCORE_Z100000 | instr | 4,028 | 3,959 | - | 4,026 | rel: <= 4,227 (5% over 4,026) | pass |
| zsets | ir_ZSCORE_Z128 | instr | 4,017 | 3,950 | - | 4,021 | rel: <= 4,142 (3% over 4,021) | pass |

## 61-eviction-soak

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| allkeys-lfu | evicted | keys | - | 39,262,793 | - | 34,554,346 | bound: >= 1 | pass |
| allkeys-lfu | fruitless_logs | lines | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom_other | replies | - | 0 | - | 0 | bound: <= 0 | pass |
| allkeys-lfu | oom_per_million | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom_queues_behind | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | peak_over_held | bytes | - | 8,578 | - | 243,311 | info | info |
| allkeys-lfu | writes | writes | - | 62,268,694 | - | 54,797,888 | bound: >= 1,000,000 | pass |
| allkeys-lru | evicted | keys | - | 39,209,919 | - | 33,642,602 | bound: >= 1 | pass |
| allkeys-lru | fruitless_logs | lines | - | 0 | - | 0 | info | info |
| allkeys-lru | oom | replies | - | 7 | - | 0 | info | info |
| allkeys-lru | oom_other | replies | - | 0 | - | 0 | bound: <= 0 | pass |
| allkeys-lru | oom_per_million | replies | - | 0.104 | - | 0 | info | info |
| allkeys-lru | oom_queues_behind | replies | - | 7 | - | 0 | info | info |
| allkeys-lru | peak_over_held | bytes | - | 2,585 | - | 180,913 | info | info |
| allkeys-lru | writes | writes | - | 67,042,477 | - | 57,285,571 | bound: >= 1,000,000 | pass |

## 62-probabilistic-types

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| one-key | cf_add_per_s | cmds/s | - | 939,154 | 965,850 | 834,185 | rel: >= 782,013 (10% under 868,904, recorded 834,185 scaled by host speed 1.04x (host))<br>vs_redis: 1.03x Redis <= 1.15x | pass<br>pass |
| one-key | cf_exists_per_s | cmds/s | - | 1,269,631 | 1,175,520 | 1,208,834 | rel: >= 1,133,231 (10% under 1,259,146, recorded 1,208,834 scaled by host speed 1.04x (host))<br>vs_redis: 0.93x Redis <= 1.05x | pass<br>pass |
| one-key | cms_incrby_per_s | cmds/s | - | 1,094,292 | 1,037,024 | 1,032,857 | rel: >= 968,260 (10% under 1,075,845, recorded 1,032,857 scaled by host speed 1.04x (host))<br>vs_redis: 0.95x Redis <= 1.1x | pass<br>pass |
| one-key | cms_query_per_s | cmds/s | - | 1,145,669 | 1,137,590 | 1,086,164 | rel: >= 1,018,234 (10% under 1,131,371, recorded 1,086,164 scaled by host speed 1.04x (host))<br>vs_redis: 0.99x Redis <= 1.15x | pass<br>pass |
| one-key | tdigest_add_per_s | cmds/s | - | 1,060,057 | 1,064,356 | 1,030,879 | rel: >= 966,405 (10% under 1,073,784, recorded 1,030,879 scaled by host speed 1.04x (host))<br>vs_redis: 1.00x Redis <= 1.2x | pass<br>pass |
| one-key | tdigest_quantile_per_s | cmds/s | - | 1,083,156 | 969,914 | 1,034,635 | rel: >= 969,927 (10% under 1,077,697, recorded 1,034,635 scaled by host speed 1.04x (host))<br>vs_redis: 0.90x Redis <= 1.1x | pass<br>pass |
| one-key | topk_add_per_s | cmds/s | - | 857,537 | 1,135,466 | 854,046 | rel: >= 800,632 (10% under 889,591, recorded 854,046 scaled by host speed 1.04x (host))<br>vs_redis: 1.32x Redis <= 1.5x | pass<br>pass |
| one-key | topk_query_per_s | cmds/s | - | 1,080,314 | 1,183,220 | 1,124,135 | rel: >= 1,053,829 (10% under 1,170,921, recorded 1,124,135 scaled by host speed 1.04x (host))<br>vs_redis: 1.10x Redis <= 1.2x | pass<br>pass |

## Not run this time

`04-long-commands/tokio/dbsize`, `04-long-commands/tokio/del_cmd_ms`, `04-long-commands/tokio/del_probes_stalled`, `04-long-commands/tokio/del_reply`, `04-long-commands/tokio/del_worst_ping_max_ms`, `04-long-commands/tokio/del_worst_ping_ms`, `04-long-commands/tokio/keys_cmd_ms`, `04-long-commands/tokio/keys_probes_stalled`, `04-long-commands/tokio/keys_reply`, `04-long-commands/tokio/keys_worst_ping_max_ms`, `04-long-commands/tokio/keys_worst_ping_ms`, `04-long-commands/tokio/scan_cmd_ms`, `04-long-commands/tokio/scan_probes_stalled`, `04-long-commands/tokio/scan_reply`, `04-long-commands/tokio/scan_worst_ping_max_ms`, `04-long-commands/tokio/scan_worst_ping_ms`, `04-long-commands/uring/dbsize`, `04-long-commands/uring/del_cmd_ms`, `04-long-commands/uring/del_least_worst_ping_ms`, `04-long-commands/uring/del_probes_stalled`, `04-long-commands/uring/del_reply`, `04-long-commands/uring/del_worst_ping_max_ms`, `04-long-commands/uring/del_worst_ping_ms`, `04-long-commands/uring/keys_cmd_ms`, `04-long-commands/uring/keys_least_worst_ping_ms`, `04-long-commands/uring/keys_probes_stalled`, `04-long-commands/uring/keys_reply`, `04-long-commands/uring/keys_worst_ping_max_ms`, `04-long-commands/uring/keys_worst_ping_ms`, `04-long-commands/uring/scan_cmd_ms`, `04-long-commands/uring/scan_least_worst_ping_ms`, `04-long-commands/uring/scan_probes_stalled`, `04-long-commands/uring/scan_reply`, `04-long-commands/uring/scan_worst_ping_max_ms`, `04-long-commands/uring/scan_worst_ping_ms`, `04-long-commands/uring1/dbsize`, `04-long-commands/uring1/del_cmd_ms`, `04-long-commands/uring1/del_get_over_10ms`, `04-long-commands/uring1/del_get_p999_ms`, `04-long-commands/uring1/del_get_worst_ms`, `04-long-commands/uring1/del_multi_cmd_ms`, `04-long-commands/uring1/del_multi_get_over_10ms`, `04-long-commands/uring1/del_multi_get_p999_ms`, `04-long-commands/uring1/del_multi_get_worst_ms`, `04-long-commands/uring1/del_multi_probes_stalled`, `04-long-commands/uring1/del_multi_reply`, `04-long-commands/uring1/del_multi_set_over_10ms`, `04-long-commands/uring1/del_multi_set_p999_ms`, `04-long-commands/uring1/del_multi_set_worst_ms`, `04-long-commands/uring1/del_multi_worst_ping_max_ms`, `04-long-commands/uring1/del_multi_worst_ping_ms`, `04-long-commands/uring1/del_probes_stalled`, `04-long-commands/uring1/del_reply`, `04-long-commands/uring1/del_set_over_10ms`, `04-long-commands/uring1/del_set_p999_ms`, `04-long-commands/uring1/del_set_worst_ms`, `04-long-commands/uring1/del_worst_ping_max_ms`, `04-long-commands/uring1/del_worst_ping_ms`, `04-long-commands/uring1/hgetall_cmd_ms`, `04-long-commands/uring1/hgetall_get_over_10ms`, `04-long-commands/uring1/hgetall_get_p999_ms`, `04-long-commands/uring1/hgetall_get_worst_ms`, `04-long-commands/uring1/hgetall_probes_stalled`, `04-long-commands/uring1/hgetall_reply`, `04-long-commands/uring1/hgetall_set_over_10ms`, `04-long-commands/uring1/hgetall_set_p999_ms`, `04-long-commands/uring1/hgetall_set_worst_ms`, `04-long-commands/uring1/hgetall_worst_ping_max_ms`, `04-long-commands/uring1/hgetall_worst_ping_ms`, `04-long-commands/uring1/keys_cmd_ms`, `04-long-commands/uring1/keys_get_over_10ms`, `04-long-commands/uring1/keys_get_p999_ms`, `04-long-commands/uring1/keys_get_worst_ms`, `04-long-commands/uring1/keys_probes_stalled`, `04-long-commands/uring1/keys_reply`, `04-long-commands/uring1/keys_set_over_10ms`, `04-long-commands/uring1/keys_set_p999_ms`, `04-long-commands/uring1/keys_set_worst_ms`, `04-long-commands/uring1/keys_worst_ping_max_ms`, `04-long-commands/uring1/keys_worst_ping_ms`, `04-long-commands/uring1/scan_cmd_ms`, `04-long-commands/uring1/scan_get_over_10ms`, `04-long-commands/uring1/scan_get_p999_ms`, `04-long-commands/uring1/scan_get_worst_ms`, `04-long-commands/uring1/scan_probes_stalled`, `04-long-commands/uring1/scan_reply`, `04-long-commands/uring1/scan_set_over_10ms`, `04-long-commands/uring1/scan_set_p999_ms`, `04-long-commands/uring1/scan_set_worst_ms`, `04-long-commands/uring1/scan_worst_ping_max_ms`, `04-long-commands/uring1/scan_worst_ping_ms`, `18-mastodon-feed-fanout/default/bytes_per_member`, `18-mastodon-feed-fanout/default/feeds`, `18-mastodon-feed-fanout/default/ops_c200`, `18-mastodon-feed-fanout/default/ops_c500`, `18-mastodon-feed-fanout/default/ops_paced`, `18-mastodon-feed-fanout/default/p99_ms_c200`, `18-mastodon-feed-fanout/default/p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_c200`, `18-mastodon-feed-fanout/default/read_p50_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_paced`, `18-mastodon-feed-fanout/default/read_p99_ms_c200`, `18-mastodon-feed-fanout/default/read_p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p99_ms_paced`, `18-mastodon-feed-fanout/default/used_memory_mib`, `19-hash-memory/plain/bytes_per_field_10`, `19-hash-memory/plain/bytes_per_field_100`, `19-hash-memory/plain/bytes_per_field_1000`, `19-hash-memory/plain/bytes_per_field_100000`, `19-hash-memory/plain/bytes_per_field_3000000`, `19-hash-memory/plain/bytes_per_field_3211264`, `19-hash-memory/plain/bytes_per_field_3211265`, `19-hash-memory/plain/encoding_10`, `19-hash-memory/plain/encoding_100`, `19-hash-memory/plain/encoding_1000`, `19-hash-memory/plain/encoding_100000`, `19-hash-memory/plain/encoding_3000000`, `19-hash-memory/plain/encoding_3211264`, `19-hash-memory/plain/encoding_3211265`, `19-hash-memory/plain/load_100000_s`, `19-hash-memory/plain/load_1000_s`, `19-hash-memory/plain/load_100_s`, `19-hash-memory/plain/load_10_s`, `19-hash-memory/plain/load_3000000_s`, `19-hash-memory/plain/load_3211264_s`, `19-hash-memory/plain/load_3211265_s`, `19-hash-memory/small-table/encoding_small_table`, `19-hash-memory/small-table/load_small_table_s`, `19-hash-memory/small-table/memory_usage_small_table`, `19-hash-memory/small-table/rss_per_key_small_table`, `19-hash-memory/small-table/used_per_key_small_table`, `19-hash-memory/ttl/bytes_per_field_10`, `19-hash-memory/ttl/bytes_per_field_100`, `19-hash-memory/ttl/bytes_per_field_1000`, `19-hash-memory/ttl/bytes_per_field_100000`, `19-hash-memory/ttl/bytes_per_field_3000000`, `19-hash-memory/ttl/bytes_per_field_3211264`, `19-hash-memory/ttl/bytes_per_field_3211265`, `19-hash-memory/ttl/encoding_10`, `19-hash-memory/ttl/encoding_100`, `19-hash-memory/ttl/encoding_1000`, `19-hash-memory/ttl/encoding_100000`, `19-hash-memory/ttl/encoding_3000000`, `19-hash-memory/ttl/encoding_3211264`, `19-hash-memory/ttl/encoding_3211265`, `19-hash-memory/ttl/load_100000_s`, `19-hash-memory/ttl/load_1000_s`, `19-hash-memory/ttl/load_100_s`, `19-hash-memory/ttl/load_10_s`, `19-hash-memory/ttl/load_3000000_s`, `19-hash-memory/ttl/load_3211264_s`, `19-hash-memory/ttl/load_3211265_s`, `20-envoy-ratelimit/default/keys_without_ttl`, `20-envoy-ratelimit/default/ops_c200`, `20-envoy-ratelimit/default/ops_c500`, `20-envoy-ratelimit/default/p99_ms_c200`, `20-envoy-ratelimit/default/p99_ms_c500`, `31-zset-memory/float/bytes_per_member_10`, `31-zset-memory/float/bytes_per_member_100`, `31-zset-memory/float/bytes_per_member_1000`, `31-zset-memory/float/bytes_per_member_100000`, `31-zset-memory/float/bytes_per_member_128`, `31-zset-memory/float/bytes_per_member_129`, `31-zset-memory/float/bytes_per_member_3000000`, `31-zset-memory/float/encoding_10`, `31-zset-memory/float/encoding_100`, `31-zset-memory/float/encoding_1000`, `31-zset-memory/float/encoding_100000`, `31-zset-memory/float/encoding_128`, `31-zset-memory/float/encoding_129`, `31-zset-memory/float/encoding_3000000`, `31-zset-memory/float/load_100000_s`, `31-zset-memory/float/load_1000_s`, `31-zset-memory/float/load_100_s`, `31-zset-memory/float/load_10_s`, `31-zset-memory/float/load_128_s`, `31-zset-memory/float/load_129_s`, `31-zset-memory/float/load_3000000_s`, `31-zset-memory/int/bytes_per_member_10`, `31-zset-memory/int/bytes_per_member_100`, `31-zset-memory/int/bytes_per_member_1000`, `31-zset-memory/int/bytes_per_member_100000`, `31-zset-memory/int/bytes_per_member_128`, `31-zset-memory/int/bytes_per_member_129`, `31-zset-memory/int/bytes_per_member_3000000`, `31-zset-memory/int/encoding_10`, `31-zset-memory/int/encoding_100`, `31-zset-memory/int/encoding_1000`, `31-zset-memory/int/encoding_100000`, `31-zset-memory/int/encoding_128`, `31-zset-memory/int/encoding_129`, `31-zset-memory/int/encoding_3000000`, `31-zset-memory/int/load_100000_s`, `31-zset-memory/int/load_1000_s`, `31-zset-memory/int/load_100_s`, `31-zset-memory/int/load_10_s`, `31-zset-memory/int/load_128_s`, `31-zset-memory/int/load_129_s`, `31-zset-memory/int/load_3000000_s`, `34-kong-ratelimit/default/eval_plain_keys_without_ttl`, `34-kong-ratelimit/default/eval_plain_ops_c200`, `34-kong-ratelimit/default/eval_plain_ops_c500`, `34-kong-ratelimit/default/eval_plain_p99_ms_c200`, `34-kong-ratelimit/default/eval_plain_p99_ms_c500`, `34-kong-ratelimit/default/eval_tag_keys_without_ttl`, `34-kong-ratelimit/default/eval_tag_ops_c200`, `34-kong-ratelimit/default/eval_tag_ops_c500`, `34-kong-ratelimit/default/eval_tag_p99_ms_c200`, `34-kong-ratelimit/default/eval_tag_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_plain_ops_c200`, `34-kong-ratelimit/default/evalsha_plain_ops_c500`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_tag_ops_c200`, `34-kong-ratelimit/default/evalsha_tag_ops_c500`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c500`, `34-kong-ratelimit/serial/eval_plain_keys_without_ttl`, `34-kong-ratelimit/serial/eval_plain_ops_c200`, `34-kong-ratelimit/serial/eval_plain_ops_c500`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c200`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c500`, `34-kong-ratelimit/serial/eval_tag_keys_without_ttl`, `34-kong-ratelimit/serial/eval_tag_ops_c200`, `34-kong-ratelimit/serial/eval_tag_ops_c500`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c200`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_plain_ops_c200`, `34-kong-ratelimit/serial/evalsha_plain_ops_c500`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_tag_ops_c200`, `34-kong-ratelimit/serial/evalsha_tag_ops_c500`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c500`, `36-litellm-ratelimit/default/keys_without_ttl`, `36-litellm-ratelimit/default/parallel_key_team_ops_c200`, `36-litellm-ratelimit/default/parallel_key_team_ops_c500`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/request_mix_ops_c200`, `36-litellm-ratelimit/default/request_mix_ops_c500`, `36-litellm-ratelimit/default/request_mix_p99_ms_c200`, `36-litellm-ratelimit/default/request_mix_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_ops_c200`, `36-litellm-ratelimit/default/rpm_key_ops_c500`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_team_ops_c200`, `36-litellm-ratelimit/default/rpm_key_team_ops_c500`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/tpm_key_team_ops_c200`, `36-litellm-ratelimit/default/tpm_key_team_ops_c500`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c500`, `38-centrifuge-history/default/list_add_many_per_s`, `38-centrifuge-history/default/list_add_one_per_s`, `38-centrifuge-history/default/list_read_many_per_s`, `38-centrifuge-history/default/list_read_one_per_s`, `38-centrifuge-history/default/stream_add_many_per_s`, `38-centrifuge-history/default/stream_add_one_per_s`, `38-centrifuge-history/default/xrange_many_per_s`, `38-centrifuge-history/default/xrange_one_per_s`, `38-centrifuge-history/default/xrevrange_many_per_s`, `38-centrifuge-history/default/xrevrange_one_per_s`, `38-centrifuge-history/threads4/list_add_many_per_s`, `38-centrifuge-history/threads4/list_add_one_per_s`, `38-centrifuge-history/threads4/list_read_many_per_s`, `38-centrifuge-history/threads4/list_read_one_per_s`, `38-centrifuge-history/threads4/stream_add_many_per_s`, `38-centrifuge-history/threads4/stream_add_one_per_s`, `38-centrifuge-history/threads4/xrange_many_per_s`, `38-centrifuge-history/threads4/xrange_one_per_s`, `38-centrifuge-history/threads4/xrevrange_many_per_s`, `38-centrifuge-history/threads4/xrevrange_one_per_s`, `39-bgsave-strings/mixed/bgsave_ok`, `39-bgsave-strings/mixed/bgsave_s`, `39-bgsave-strings/mixed/fits_1_5gib`, `39-bgsave-strings/mixed/idle_mib`, `39-bgsave-strings/mixed/peak_mib`, `39-bgsave-strings/mixed/peak_x_idle`, `39-bgsave-strings/mixed/writes`, `39-bgsave-strings/small64/bgsave_ok`, `39-bgsave-strings/small64/bgsave_s`, `39-bgsave-strings/small64/fits_1_5gib`, `39-bgsave-strings/small64/idle_mib`, `39-bgsave-strings/small64/peak_mib`, `39-bgsave-strings/small64/peak_x_idle`, `39-bgsave-strings/small64/writes`, `40-wp-object-cache/d2048/bytes_per_key`, `40-wp-object-cache/d2048/get_p50_ms`, `40-wp-object-cache/d2048/get_p99_ms`, `40-wp-object-cache/d2048/get_rps`, `40-wp-object-cache/d2048/keys`, `40-wp-object-cache/d2048/rss_mib`, `40-wp-object-cache/d2048/set_p50_ms`, `40-wp-object-cache/d2048/set_p99_ms`, `40-wp-object-cache/d2048/set_rps`, `40-wp-object-cache/d2048/used_memory_mib`, `40-wp-object-cache/d512/bytes_per_key`, `40-wp-object-cache/d512/get_p50_ms`, `40-wp-object-cache/d512/get_p99_ms`, `40-wp-object-cache/d512/get_rps`, `40-wp-object-cache/d512/keys`, `40-wp-object-cache/d512/rss_mib`, `40-wp-object-cache/d512/set_p50_ms`, `40-wp-object-cache/d512/set_p99_ms`, `40-wp-object-cache/d512/set_rps`, `40-wp-object-cache/d512/used_memory_mib`, `41-ft-hnsw-vs-redis/d384/build_docs_per_s`, `41-ft-hnsw-vs-redis/d384/narrow_default_qps`, `41-ft-hnsw-vs-redis/d384/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_default_qps`, `41-ft-hnsw-vs-redis/d384/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef100_qps`, `41-ft-hnsw-vs-redis/d384/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef200_qps`, `41-ft-hnsw-vs-redis/d384/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef50_qps`, `41-ft-hnsw-vs-redis/d384/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d384/peak_rss_mib`, `41-ft-hnsw-vs-redis/d384/wide_default_qps`, `41-ft-hnsw-vs-redis/d384/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/build_docs_per_s`, `41-ft-hnsw-vs-redis/d64/knn_max_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/knn_p99_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/narrow_default_qps`, `41-ft-hnsw-vs-redis/d64/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_default_qps`, `41-ft-hnsw-vs-redis/d64/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef100_qps`, `41-ft-hnsw-vs-redis/d64/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef200_qps`, `41-ft-hnsw-vs-redis/d64/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef50_qps`, `41-ft-hnsw-vs-redis/d64/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/peak_rss_mib`, `41-ft-hnsw-vs-redis/d64/wide_default_qps`, `41-ft-hnsw-vs-redis/d64/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef50_recall_at_10`, `42-alone-scripts-mix/default/appwrite_ops_c200`, `42-alone-scripts-mix/default/appwrite_ops_c500`, `42-alone-scripts-mix/default/appwrite_p50_ms_c200`, `42-alone-scripts-mix/default/appwrite_p50_ms_c500`, `42-alone-scripts-mix/default/appwrite_p999_ms_c200`, `42-alone-scripts-mix/default/appwrite_p999_ms_c500`, `42-alone-scripts-mix/default/appwrite_p99_ms_c200`, `42-alone-scripts-mix/default/appwrite_p99_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_ops_c200`, `42-alone-scripts-mix/default/appwrite_tag_ops_c500`, `42-alone-scripts-mix/default/appwrite_tag_p50_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p50_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_p999_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p999_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_p99_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p99_ms_c500`, `42-alone-scripts-mix/default/cad_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/cad_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/cad_ops_c200`, `42-alone-scripts-mix/default/cad_ops_c500`, `42-alone-scripts-mix/default/cad_p50_ms_c200`, `42-alone-scripts-mix/default/cad_p50_ms_c500`, `42-alone-scripts-mix/default/cad_p999_ms_c200`, `42-alone-scripts-mix/default/cad_p999_ms_c500`, `42-alone-scripts-mix/default/cad_p99_ms_c200`, `42-alone-scripts-mix/default/cad_p99_ms_c500`, `42-alone-scripts-mix/default/cad_tag_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/cad_tag_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/cad_tag_ops_c200`, `42-alone-scripts-mix/default/cad_tag_ops_c500`, `42-alone-scripts-mix/default/cad_tag_p50_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p50_ms_c500`, `42-alone-scripts-mix/default/cad_tag_p999_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p999_ms_c500`, `42-alone-scripts-mix/default/cad_tag_p99_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/nextcloud_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_ops_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_ops_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p50_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p50_ms_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p999_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p999_ms_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p99_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_ops_c200`, `42-alone-scripts-mix/default/nextcloud_ops_c500`, `42-alone-scripts-mix/default/nextcloud_p50_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p50_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p999_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p999_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p99_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p99_over_noscript_c200`, `42-alone-scripts-mix/default/nextcloud_p99_over_noscript_c500`, `42-alone-scripts-mix/default/superset_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/superset_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/superset_ops_c200`, `42-alone-scripts-mix/default/superset_ops_c500`, `42-alone-scripts-mix/default/superset_p50_ms_c200`, `42-alone-scripts-mix/default/superset_p50_ms_c500`, `42-alone-scripts-mix/default/superset_p999_ms_c200`, `42-alone-scripts-mix/default/superset_p999_ms_c500`, `42-alone-scripts-mix/default/superset_p99_ms_c200`, `42-alone-scripts-mix/default/superset_p99_ms_c500`, `43-slab-churn/b100-c10/load_rss_mib`, `43-slab-churn/b100-c10/load_used_mib`, `43-slab-churn/b100-c10/peak_rss_mib`, `43-slab-churn/b100-c10/peak_vs_off`, `43-slab-churn/b100-c10/peak_x_load`, `43-slab-churn/b100-c10/peak_x_load_off`, `43-slab-churn/b100-c10/settled_rss_mib`, `43-slab-churn/b100-c10/settled_used_mib`, `43-slab-churn/b100-c10/settled_x_load`, `43-slab-churn/b100-c20/load_rss_mib`, `43-slab-churn/b100-c20/load_used_mib`, `43-slab-churn/b100-c20/peak_rss_mib`, `43-slab-churn/b100-c20/peak_vs_off`, `43-slab-churn/b100-c20/peak_x_load`, `43-slab-churn/b100-c20/peak_x_load_off`, `43-slab-churn/b100-c20/settled_rss_mib`, `43-slab-churn/b100-c20/settled_used_mib`, `43-slab-churn/b100-c20/settled_x_load`, `43-slab-churn/kb1-c10/load_rss_mib`, `43-slab-churn/kb1-c10/load_used_mib`, `43-slab-churn/kb1-c10/peak_rss_mib`, `43-slab-churn/kb1-c10/peak_vs_off`, `43-slab-churn/kb1-c10/peak_x_load`, `43-slab-churn/kb1-c10/peak_x_load_off`, `43-slab-churn/kb1-c10/settled_rss_mib`, `43-slab-churn/kb1-c10/settled_used_mib`, `43-slab-churn/kb1-c10/settled_x_load`, `43-slab-churn/kb1-c20/load_rss_mib`, `43-slab-churn/kb1-c20/load_used_mib`, `43-slab-churn/kb1-c20/peak_rss_mib`, `43-slab-churn/kb1-c20/peak_vs_off`, `43-slab-churn/kb1-c20/peak_x_load`, `43-slab-churn/kb1-c20/peak_x_load_off`, `43-slab-churn/kb1-c20/settled_rss_mib`, `43-slab-churn/kb1-c20/settled_used_mib`, `43-slab-churn/kb1-c20/settled_x_load`, `43-slab-churn/mixed-c10/load_rss_mib`, `43-slab-churn/mixed-c10/load_used_mib`, `43-slab-churn/mixed-c10/peak_rss_mib`, `43-slab-churn/mixed-c10/peak_x_load`, `43-slab-churn/mixed-c10/settled_rss_mib`, `43-slab-churn/mixed-c10/settled_used_mib`, `43-slab-churn/mixed-c10/settled_x_load`, `43-slab-churn/mixed-c20/load_rss_mib`, `43-slab-churn/mixed-c20/load_used_mib`, `43-slab-churn/mixed-c20/peak_rss_mib`, `43-slab-churn/mixed-c20/peak_x_load`, `43-slab-churn/mixed-c20/settled_rss_mib`, `43-slab-churn/mixed-c20/settled_used_mib`, `43-slab-churn/mixed-c20/settled_x_load`, `43-slab-churn/pass-latency/get_ops_per_s_pass`, `43-slab-churn/pass-latency/get_p999_ms`, `43-slab-churn/pass-latency/get_p99_excess_ms`, `43-slab-churn/pass-latency/get_p99_idle_ms`, `43-slab-churn/pass-latency/get_p99_ms`, `43-slab-churn/pass-latency/get_p99_pass_over_idle`, `43-slab-churn/pass-latency/pass_s`, `43-slab-churn/pass-latency/set_ops_per_s_pass`, `43-slab-churn/pass-latency/set_p999_ms`, `43-slab-churn/pass-latency/set_p99_excess_ms`, `43-slab-churn/pass-latency/set_p99_idle_ms`, `43-slab-churn/pass-latency/set_p99_ms`, `43-slab-churn/pass-latency/set_p99_pass_over_idle`, `43-slab-churn/snapshot/bgsave_rss_mib`, `43-slab-churn/snapshot/final_rss_mib`, `43-slab-churn/snapshot/final_used_mib`, `43-slab-churn/snapshot/final_x_used`, `43-slab-churn/snapshot/load_rss_mib`, `43-slab-churn/snapshot/peak_rss_mib`, `43-slab-churn/snapshot/rewrite_rss_mib`, `44-vector-sets-hnsw/cohere768_100k/bytes_per_vector`, `44-vector-sets-hnsw/cohere768_100k/graph_ready_s`, `44-vector-sets-hnsw/cohere768_100k/recall_at_10`, `44-vector-sets-hnsw/cohere768_100k/vadd_per_s`, `44-vector-sets-hnsw/cohere768_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/cohere768_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/cohere768_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/cohere768_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/cohere768_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/cohere768_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/cohere768_100k/vsim_qps_c1`, `44-vector-sets-hnsw/cohere768_100k/vsim_qps_c50`, `44-vector-sets-hnsw/cohere768_100k/vsim_qps_c8`, `44-vector-sets-hnsw/cohere768_100k_noquant/bytes_per_vector`, `44-vector-sets-hnsw/cohere768_100k_noquant/graph_ready_s`, `44-vector-sets-hnsw/cohere768_100k_noquant/recall_at_10`, `44-vector-sets-hnsw/cohere768_100k_noquant/vadd_per_s`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p50_ms_c1`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p50_ms_c50`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p50_ms_c8`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p99_ms_c1`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p99_ms_c50`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p99_ms_c8`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_qps_c1`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_qps_c50`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_qps_c8`, `44-vector-sets-hnsw/glove100_100k/bytes_per_vector`, `44-vector-sets-hnsw/glove100_100k/graph_ready_s`, `44-vector-sets-hnsw/glove100_100k/recall_at_10`, `44-vector-sets-hnsw/glove100_100k/vadd_per_s`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k/recall_at_10`, `44-vector-sets-hnsw/sift128_100k/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k_default/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k_default/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k_default/recall_at_10`, `44-vector-sets-hnsw/sift128_100k_default/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k_noquant/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k_noquant/recall_at_10`, `44-vector-sets-hnsw/sift128_100k_noquant/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_10k/bytes_per_vector`, `44-vector-sets-hnsw/sift128_10k/graph_ready_s`, `44-vector-sets-hnsw/sift128_10k/recall_at_10`, `44-vector-sets-hnsw/sift128_10k/vadd_per_s`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_1m/bytes_per_vector`, `44-vector-sets-hnsw/sift128_1m/graph_ready_s`, `44-vector-sets-hnsw/sift128_1m/recall_at_10`, `44-vector-sets-hnsw/sift128_1m/vadd_per_s`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c8`, `46-values-near-slab-limits/near-2k/cpu_step_2016_2028`, `46-values-near-slab-limits/near-2k/cpu_us_1900`, `46-values-near-slab-limits/near-2k/cpu_us_2000`, `46-values-near-slab-limits/near-2k/cpu_us_2016`, `46-values-near-slab-limits/near-2k/cpu_us_2028`, `46-values-near-slab-limits/near-2k/cpu_us_2100`, `46-values-near-slab-limits/near-2k/cpu_us_2200`, `46-values-near-slab-limits/near-2k/rss_b_1900`, `46-values-near-slab-limits/near-2k/rss_b_2000`, `46-values-near-slab-limits/near-2k/rss_b_2016`, `46-values-near-slab-limits/near-2k/rss_b_2028`, `46-values-near-slab-limits/near-2k/rss_b_2100`, `46-values-near-slab-limits/near-2k/rss_b_2200`, `46-values-near-slab-limits/near-2k/set_kops_1900`, `46-values-near-slab-limits/near-2k/set_kops_2000`, `46-values-near-slab-limits/near-2k/set_kops_2016`, `46-values-near-slab-limits/near-2k/set_kops_2028`, `46-values-near-slab-limits/near-2k/set_kops_2100`, `46-values-near-slab-limits/near-2k/set_kops_2200`, `46-values-near-slab-limits/near-2k/step_2016_2028`, `46-values-near-slab-limits/near-2k/used_b_1900`, `46-values-near-slab-limits/near-2k/used_b_2000`, `46-values-near-slab-limits/near-2k/used_b_2016`, `46-values-near-slab-limits/near-2k/used_b_2028`, `46-values-near-slab-limits/near-2k/used_b_2100`, `46-values-near-slab-limits/near-2k/used_b_2200`, `46-values-near-slab-limits/near-2k/worst_overhead_pct`, `46-values-near-slab-limits/near-4k/cpu_step_4048_4056`, `46-values-near-slab-limits/near-4k/cpu_step_4064_4072`, `46-values-near-slab-limits/near-4k/cpu_step_4088_4100`, `46-values-near-slab-limits/near-4k/cpu_us_3500`, `46-values-near-slab-limits/near-4k/cpu_us_3600`, `46-values-near-slab-limits/near-4k/cpu_us_3700`, `46-values-near-slab-limits/near-4k/cpu_us_3800`, `46-values-near-slab-limits/near-4k/cpu_us_3900`, `46-values-near-slab-limits/near-4k/cpu_us_4000`, `46-values-near-slab-limits/near-4k/cpu_us_4048`, `46-values-near-slab-limits/near-4k/cpu_us_4056`, `46-values-near-slab-limits/near-4k/cpu_us_4064`, `46-values-near-slab-limits/near-4k/cpu_us_4072`, `46-values-near-slab-limits/near-4k/cpu_us_4088`, `46-values-near-slab-limits/near-4k/cpu_us_4100`, `46-values-near-slab-limits/near-4k/cpu_us_4200`, `46-values-near-slab-limits/near-4k/cpu_us_4300`, `46-values-near-slab-limits/near-4k/cpu_us_4400`, `46-values-near-slab-limits/near-4k/cpu_us_4500`, `46-values-near-slab-limits/near-4k/rss_b_3500`, `46-values-near-slab-limits/near-4k/rss_b_3600`, `46-values-near-slab-limits/near-4k/rss_b_3700`, `46-values-near-slab-limits/near-4k/rss_b_3800`, `46-values-near-slab-limits/near-4k/rss_b_3900`, `46-values-near-slab-limits/near-4k/rss_b_4000`, `46-values-near-slab-limits/near-4k/rss_b_4048`, `46-values-near-slab-limits/near-4k/rss_b_4056`, `46-values-near-slab-limits/near-4k/rss_b_4064`, `46-values-near-slab-limits/near-4k/rss_b_4072`, `46-values-near-slab-limits/near-4k/rss_b_4088`, `46-values-near-slab-limits/near-4k/rss_b_4100`, `46-values-near-slab-limits/near-4k/rss_b_4200`, `46-values-near-slab-limits/near-4k/rss_b_4300`, `46-values-near-slab-limits/near-4k/rss_b_4400`, `46-values-near-slab-limits/near-4k/rss_b_4500`, `46-values-near-slab-limits/near-4k/set_kops_3500`, `46-values-near-slab-limits/near-4k/set_kops_3600`, `46-values-near-slab-limits/near-4k/set_kops_3700`, `46-values-near-slab-limits/near-4k/set_kops_3800`, `46-values-near-slab-limits/near-4k/set_kops_3900`, `46-values-near-slab-limits/near-4k/set_kops_4000`, `46-values-near-slab-limits/near-4k/set_kops_4048`, `46-values-near-slab-limits/near-4k/set_kops_4056`, `46-values-near-slab-limits/near-4k/set_kops_4064`, `46-values-near-slab-limits/near-4k/set_kops_4072`, `46-values-near-slab-limits/near-4k/set_kops_4088`, `46-values-near-slab-limits/near-4k/set_kops_4100`, `46-values-near-slab-limits/near-4k/set_kops_4200`, `46-values-near-slab-limits/near-4k/set_kops_4300`, `46-values-near-slab-limits/near-4k/set_kops_4400`, `46-values-near-slab-limits/near-4k/set_kops_4500`, `46-values-near-slab-limits/near-4k/step_4048_4056`, `46-values-near-slab-limits/near-4k/step_4064_4072`, `46-values-near-slab-limits/near-4k/step_4088_4100`, `46-values-near-slab-limits/near-4k/used_b_3500`, `46-values-near-slab-limits/near-4k/used_b_3600`, `46-values-near-slab-limits/near-4k/used_b_3700`, `46-values-near-slab-limits/near-4k/used_b_3800`, `46-values-near-slab-limits/near-4k/used_b_3900`, `46-values-near-slab-limits/near-4k/used_b_4000`, `46-values-near-slab-limits/near-4k/used_b_4048`, `46-values-near-slab-limits/near-4k/used_b_4056`, `46-values-near-slab-limits/near-4k/used_b_4064`, `46-values-near-slab-limits/near-4k/used_b_4072`, `46-values-near-slab-limits/near-4k/used_b_4088`, `46-values-near-slab-limits/near-4k/used_b_4100`, `46-values-near-slab-limits/near-4k/used_b_4200`, `46-values-near-slab-limits/near-4k/used_b_4300`, `46-values-near-slab-limits/near-4k/used_b_4400`, `46-values-near-slab-limits/near-4k/used_b_4500`, `46-values-near-slab-limits/near-4k/worst_overhead_pct`, `46-values-near-slab-limits/near-max/cpu_step_26192_26208`, `46-values-near-slab-limits/near-max/cpu_us_24000`, `46-values-near-slab-limits/near-max/cpu_us_25000`, `46-values-near-slab-limits/near-max/cpu_us_26000`, `46-values-near-slab-limits/near-max/cpu_us_26192`, `46-values-near-slab-limits/near-max/cpu_us_26208`, `46-values-near-slab-limits/near-max/cpu_us_27000`, `46-values-near-slab-limits/near-max/cpu_us_28000`, `46-values-near-slab-limits/near-max/rss_b_24000`, `46-values-near-slab-limits/near-max/rss_b_25000`, `46-values-near-slab-limits/near-max/rss_b_26000`, `46-values-near-slab-limits/near-max/rss_b_26192`, `46-values-near-slab-limits/near-max/rss_b_26208`, `46-values-near-slab-limits/near-max/rss_b_27000`, `46-values-near-slab-limits/near-max/rss_b_28000`, `46-values-near-slab-limits/near-max/set_kops_24000`, `46-values-near-slab-limits/near-max/set_kops_25000`, `46-values-near-slab-limits/near-max/set_kops_26000`, `46-values-near-slab-limits/near-max/set_kops_26192`, `46-values-near-slab-limits/near-max/set_kops_26208`, `46-values-near-slab-limits/near-max/set_kops_27000`, `46-values-near-slab-limits/near-max/set_kops_28000`, `46-values-near-slab-limits/near-max/step_26192_26208`, `46-values-near-slab-limits/near-max/used_b_24000`, `46-values-near-slab-limits/near-max/used_b_25000`, `46-values-near-slab-limits/near-max/used_b_26000`, `46-values-near-slab-limits/near-max/used_b_26192`, `46-values-near-slab-limits/near-max/used_b_26208`, `46-values-near-slab-limits/near-max/used_b_27000`, `46-values-near-slab-limits/near-max/used_b_28000`, `46-values-near-slab-limits/near-max/worst_overhead_pct`, `49-request-response/tokio4/c16_client_cpus`, `49-request-response/tokio4/c16_ops_per_s`, `49-request-response/tokio4/c16_p50_us`, `49-request-response/tokio4/c16_p99_us`, `49-request-response/tokio4/c16_server_cpus`, `49-request-response/tokio4/c1_client_cpus`, `49-request-response/tokio4/c1_ops_per_s`, `49-request-response/tokio4/c1_p50_us`, `49-request-response/tokio4/c1_p99_us`, `49-request-response/tokio4/c1_server_cpus`, `49-request-response/tokio4/c48_client_cpus`, `49-request-response/tokio4/c48_ops_per_s`, `49-request-response/tokio4/c48_p50_us`, `49-request-response/tokio4/c48_p99_us`, `49-request-response/tokio4/c48_server_cpus`, `49-request-response/tokio4/c4_client_cpus`, `49-request-response/tokio4/c4_ops_per_s`, `49-request-response/tokio4/c4_p50_us`, `49-request-response/tokio4/c4_p99_us`, `49-request-response/tokio4/c4_server_cpus`, `49-request-response/tokio4/c500_client_cpus`, `49-request-response/tokio4/c500_ops_per_s`, `49-request-response/tokio4/c500_p50_us`, `49-request-response/tokio4/c500_p99_us`, `49-request-response/tokio4/c500_server_cpus`, `49-request-response/tokio8/c16_client_cpus`, `49-request-response/tokio8/c16_ops_per_s`, `49-request-response/tokio8/c16_p50_us`, `49-request-response/tokio8/c16_p99_us`, `49-request-response/tokio8/c16_server_cpus`, `49-request-response/tokio8/c1_client_cpus`, `49-request-response/tokio8/c1_ops_per_s`, `49-request-response/tokio8/c1_p50_us`, `49-request-response/tokio8/c1_p99_us`, `49-request-response/tokio8/c1_server_cpus`, `49-request-response/tokio8/c48_client_cpus`, `49-request-response/tokio8/c48_ops_per_s`, `49-request-response/tokio8/c48_p50_us`, `49-request-response/tokio8/c48_p99_us`, `49-request-response/tokio8/c48_server_cpus`, `49-request-response/tokio8/c4_client_cpus`, `49-request-response/tokio8/c4_ops_per_s`, `49-request-response/tokio8/c4_p50_us`, `49-request-response/tokio8/c4_p99_us`, `49-request-response/tokio8/c4_server_cpus`, `49-request-response/tokio8/c500_client_cpus`, `49-request-response/tokio8/c500_ops_per_s`, `49-request-response/tokio8/c500_p50_us`, `49-request-response/tokio8/c500_p99_us`, `49-request-response/tokio8/c500_server_cpus`, `49-request-response/uring4/c16_client_cpus`, `49-request-response/uring4/c16_ops_per_s`, `49-request-response/uring4/c16_p50_us`, `49-request-response/uring4/c16_p99_us`, `49-request-response/uring4/c16_server_cpus`, `49-request-response/uring4/c1_client_cpus`, `49-request-response/uring4/c1_ops_per_s`, `49-request-response/uring4/c1_p50_us`, `49-request-response/uring4/c1_p99_us`, `49-request-response/uring4/c1_server_cpus`, `49-request-response/uring4/c48_client_cpus`, `49-request-response/uring4/c48_ops_per_s`, `49-request-response/uring4/c48_p50_us`, `49-request-response/uring4/c48_p99_us`, `49-request-response/uring4/c48_server_cpus`, `49-request-response/uring4/c4_client_cpus`, `49-request-response/uring4/c4_ops_per_s`, `49-request-response/uring4/c4_p50_us`, `49-request-response/uring4/c4_p99_us`, `49-request-response/uring4/c4_server_cpus`, `49-request-response/uring4/c500_client_cpus`, `49-request-response/uring4/c500_ops_per_s`, `49-request-response/uring4/c500_p50_us`, `49-request-response/uring4/c500_p99_us`, `49-request-response/uring4/c500_server_cpus`, `50-keys-wildcard/uring4/get_max_scan_ms`, `50-keys-wildcard/uring4/get_ops_noscan`, `50-keys-wildcard/uring4/get_ops_scan`, `50-keys-wildcard/uring4/get_p999_noscan_ms`, `50-keys-wildcard/uring4/get_p999_scan_ms`, `50-keys-wildcard/uring4/get_p99_scan_ms`, `50-keys-wildcard/uring4/keys_ms`, `50-keys-wildcard/uring4/keys_scan_ms`, `51-filtered-flat-knn/flat1536/big_c64_lookups_per_s`, `51-filtered-flat-knn/flat1536/big_c64_p99_ms`, `51-filtered-flat-knn/flat1536/big_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/big_c8_p99_ms`, `51-filtered-flat-knn/flat1536/load_docs_per_s`, `51-filtered-flat-knn/flat1536/none_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/none_c8_p99_ms`, `51-filtered-flat-knn/flat1536/small_c64_lookups_per_s`, `51-filtered-flat-knn/flat1536/small_c64_p99_ms`, `51-filtered-flat-knn/flat1536/small_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/small_c8_p99_ms`, `51-filtered-flat-knn/flat1536/used_memory_per_doc`, `51-filtered-flat-knn/flat1536/wrong_top5`, `54-yii2-mutex/uring4/eval_p50_us`, `54-yii2-mutex/uring4/eval_p99_us`, `54-yii2-mutex/uring4/ops_per_s`, `54-yii2-mutex/uring4/server_cpus`, `54-yii2-mutex/uring4/set_p50_us`, `54-yii2-mutex/uring4/set_p99_us`, `56-burst-between-commands/tokio/burst_cpu_us`, `56-burst-between-commands/tokio/burst_reads`, `56-burst-between-commands/tokio/slow_cpu_us`, `56-burst-between-commands/uring/burst_cpu_us`, `56-burst-between-commands/uring/burst_reads`, `56-burst-between-commands/uring/slow_cpu_us`, `63-scripts-one-key/uring2/hot_eval_ops`, `63-scripts-one-key/uring2/hot_eval_p50_us`, `63-scripts-one-key/uring2/hot_eval_p99_us`, `63-scripts-one-key/uring2/hot_evalsha_ops`, `63-scripts-one-key/uring2/hot_evalsha_p50_us`, `63-scripts-one-key/uring2/hot_evalsha_p99_us`, `63-scripts-one-key/uring2/keys_ops`, `63-scripts-one-key/uring2/keys_p50_us`, `63-scripts-one-key/uring2/keys_p99_us`, `63-scripts-one-key/uring2/tags_ops`, `63-scripts-one-key/uring2/tags_p50_us`, `63-scripts-one-key/uring2/tags_p99_us`, `63-scripts-one-key/uring4/hot_eval_ops`, `63-scripts-one-key/uring4/hot_eval_p50_us`, `63-scripts-one-key/uring4/hot_eval_p99_us`, `63-scripts-one-key/uring4/hot_evalsha_ops`, `63-scripts-one-key/uring4/hot_evalsha_p50_us`, `63-scripts-one-key/uring4/hot_evalsha_p99_us`, `63-scripts-one-key/uring4/keys_ops`, `63-scripts-one-key/uring4/keys_p50_us`, `63-scripts-one-key/uring4/keys_p99_us`, `63-scripts-one-key/uring4/tags_ops`, `63-scripts-one-key/uring4/tags_p50_us`, `63-scripts-one-key/uring4/tags_p99_us`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_hits`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_server_us`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_hits`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_server_us`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_hits`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_server_us`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_hits`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_server_us`, `64-ft-and-small-large/gorse-1m/index_bytes_per_doc`, `64-ft-and-small-large/gorse-1m/load_docs_per_s`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_hits`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_server_us`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_hits`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_server_us`, `64-ft-and-small-large/gorse-1m/rec_sort_hits`, `64-ft-and-small-large/gorse-1m/rec_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_sort_server_us`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_hits`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_server_us`, `64-ft-and-small-large/gorse-1m/subset_sort_hits`, `64-ft-and-small-large/gorse-1m/subset_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/subset_sort_server_us`, `64-ft-and-small-large/gorse-1m/u2u_match_hits`, `64-ft-and-small-large/gorse-1m/u2u_match_p50_ms`, `64-ft-and-small-large/gorse-1m/u2u_match_server_us`

