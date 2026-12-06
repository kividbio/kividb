# Regression suite: v1.3.0-rc1-d4s_v5

Verdict: **INVALID** (13 failed)

Why the run is invalid:

- the run failed: 26-vector-sets-ann glove100_100k v1_2_2: suite exited 1; 26-vector-sets-ann glove100_100k candidate: suite exited 1; 26-vector-sets-ann glove100_100k redis: suite exited 1; 26-vector-sets-ann laion768_100k v1_2_2: suite exited 1; 26-vector-sets-ann laion768_100k candidate: suite exited 1; 26-vector-sets-ann laion768_100k redis: suite exited 1
- 15-brpop-many-keys/c4000/ping_p99_ms: no v1_2_2 value
- 26-vector-sets-ann/glove100_100k/bytes_per_vector: missing
- 26-vector-sets-ann/glove100_100k/ef: missing
- 26-vector-sets-ann/glove100_100k/recall_at_10: missing
- 26-vector-sets-ann/glove100_100k/rss_per_vector: missing
- 26-vector-sets-ann/glove100_100k/vadd_per_s: missing
- 26-vector-sets-ann/glove100_100k/vsim_p99_ms_c1: missing
- 26-vector-sets-ann/glove100_100k/vsim_p99_ms_c100: missing
- 26-vector-sets-ann/glove100_100k/vsim_p99_ms_c16: missing
- 26-vector-sets-ann/glove100_100k/vsim_qps_c1: missing
- 26-vector-sets-ann/glove100_100k/vsim_qps_c100: missing
- 26-vector-sets-ann/glove100_100k/vsim_qps_c16: missing
- 26-vector-sets-ann/laion768_100k/bytes_per_vector: missing
- 26-vector-sets-ann/laion768_100k/ef: missing
- 26-vector-sets-ann/laion768_100k/recall_at_10: missing
- 26-vector-sets-ann/laion768_100k/rss_per_vector: missing
- 26-vector-sets-ann/laion768_100k/vadd_per_s: missing
- 26-vector-sets-ann/laion768_100k/vsim_p99_ms_c1: missing
- 26-vector-sets-ann/laion768_100k/vsim_p99_ms_c100: missing
- 26-vector-sets-ann/laion768_100k/vsim_p99_ms_c16: missing
- 26-vector-sets-ann/laion768_100k/vsim_qps_c1: missing
- 26-vector-sets-ann/laion768_100k/vsim_qps_c100: missing
- 26-vector-sets-ann/laion768_100k/vsim_qps_c16: missing
- 62-probabilistic-types/one-key/cf_add_per_s: no redis value
- 62-probabilistic-types/one-key/cf_exists_per_s: no redis value
- 62-probabilistic-types/one-key/cms_incrby_per_s: no redis value
- 62-probabilistic-types/one-key/cms_query_per_s: no redis value
- 62-probabilistic-types/one-key/tdigest_add_per_s: no redis value
- 62-probabilistic-types/one-key/tdigest_quantile_per_s: no redis value
- 62-probabilistic-types/one-key/topk_add_per_s: no redis value
- 62-probabilistic-types/one-key/topk_query_per_s: no redis value

- Machine: Standard_D4s_v5, 4 vCPU, Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz, kernel 7.0.0-1017-azure, glibc 2.39
- CPU: recorded on INTEL(R) XEON(R) PLATINUM 8573C / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz / Intel(R) Xeon(R) Platinum 8473C; now Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz
- calibration (indicative only): 94.6 ms for a fixed sha256 loop, 4 cores
- Client: Python 3.12.3, redis-py 5.2.1
- v1_2_2: `kividb 1.2.2`, sha256 `38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e`, rustc 1.100.0
- candidate: `kividb 1.3.0-rc1 (default build: no Lua, no TLS)`, sha256 `5081c7d472c8785d7e1ad137febb06f31e200e39cdbf465bb9351340c2094aaa`, rustc 1.100.0
- redis: `Redis server v=8.10.2 sha=00000000:1 malloc=jemalloc-5.3.0 bits=64 build=75a9b36b1f0aa00`, sha256 `b0cd304980112fa6cd8dced524fdd6b136fd8efb802f5cf9e81610051a11891c`
- v1_2_2_full: `kividb 1.2.2`, sha256 `ac5e05fe1274fd1167780e512bc03aa103340f42525a2cef4a2a762e47317ad5`, rustc 1.100.0
- candidate_full: `kividb 1.3.0-rc1 (full build: Lua, TLS)`, sha256 `95dd70737daf078aaac81cf1e0c473fa2b2daf263128e80efcac7a6435fdd1fb`, rustc 1.100.0
- not run, need more CPUs than this machine's 4 (run them with --min-cpus-only on one that big): 04-long-commands (8), 18-mastodon-feed-fanout (8), 19-hash-memory (8), 20-envoy-ratelimit (8), 31-zset-memory (8), 34-kong-ratelimit (8), 36-litellm-ratelimit (8), 38-centrifuge-history (8), 39-bgsave-strings (8), 40-wp-object-cache (8), 41-ft-hnsw-vs-redis (8), 42-alone-scripts-mix (8), 43-slab-churn (8), 44-vector-sets-hnsw (8), 46-values-near-slab-limits (8), 49-request-response (8), 50-keys-wildcard (8), 51-filtered-flat-knn (8), 54-yii2-mutex (8), 56-burst-between-commands (8)
- candidate commit: `b4e858ad`
- date: 2026-12-05; FULL=1, SCALE=1
- run time: 01-scan-match 113s, 02-growth-ping 689s, 03-give-back 197s, 05-stream-memory 108s, 06-stream-consumers 26s, 07-save-ping 10s, 08-ft-info 58s, 09-vector-sets 186s, 10-redisvl 10s, 11-migrate-conns 3s, 12-search-fanout 4s, 13-cluster-reshard 437s, 14-sinter-big-small 369s, 15-brpop-many-keys 365s, 16-random-sample 70s, 17-set-memory 261s, 21-list-memory 241s, 22-scan-large-count 38s, 23-pubsub-pattern-fanout 135s, 24-snapshot-size 414s, 25-centrifuge-scripts-publish 363s, 26-vector-sets-ann 2s, 27-ratelimit-restarted 760s, 28-ft-hnsw 396s, 29-unpipelined-commands 964s, 30-script-call-cost 550s, 32-default-threads 671s, 33-ft-aggregate-groupby 142s, 35-tokio-pipelined-reads 117s, 37-zrandmember-by-count 133s, 45-json-embedding-memory 70s, 47-bgsave-collections 266s, 48-zset-rank-range 69s, 52-small-lists-memory 293s, 53-large-string-writes 20s, 55-idle-connection-memory 95s, 57-xinfo-stream-nodes 53s, 58-rss-per-key 148s, 59-zremrangebylex 26s, 60-instruction-counts 1117s, 61-eviction-soak 1359s, 62-probabilistic-types 192s

Host speed (this host vs the recorded one; 1.00 = same, below 1 = slower), from v1.2.2 measured in both sessions: global 1.01x over 357 metrics
- 01-scan-match/default: 1.17x (8 metrics)
- 02-growth-ping/ex17m: 1.02x (1 metrics, too few: the recording host's factor is used)
- 02-growth-ping/tokio: 1.01x (1 metrics, too few: the recording host's factor is used)
- 02-growth-ping/uring1: 1.05x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/churn: 0.96x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/hashdel: 0.97x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/hdel: 1.05x (1 metrics, too few: the recording host's factor is used)
- 05-stream-memory/one1m: 1.06x (1 metrics, too few: the recording host's factor is used)
- 05-stream-memory/shapes: 1.02x (6 metrics)
- 06-stream-consumers/pel: 1.02x (8 metrics)
- 07-save-ping/tokio1: 1.14x (1 metrics, too few: the recording host's factor is used)
- 08-ft-info/ftinfo: 1.01x (6 metrics)
- 09-vector-sets/bin_768_50k: 0.94x (2 metrics, too few: the recording host's factor is used)
- 09-vector-sets/f32_768_10k: 0.87x (3 metrics)
- 09-vector-sets/q8_768_10k: 0.99x (3 metrics)
- 09-vector-sets/q8_768_50k: 0.98x (2 metrics, too few: the recording host's factor is used)
- 11-migrate-conns/migrate: 0.95x (1 metrics, too few: the recording host's factor is used)
- 12-search-fanout/cluster3: 0.88x (1 metrics, too few: the recording host's factor is used)
- 13-cluster-reshard/reshard1000: 1.12x (2 metrics, too few: the recording host's factor is used)
- 14-sinter-big-small/default: 1.07x (14 metrics)
- 14-sinter-big-small/n20m: 1.04x (7 metrics)
- 14-sinter-big-small/sunion: 1.04x (1 metrics, too few: the recording host's factor is used)
- 16-random-sample/n100: 0.98x (12 metrics)
- 16-random-sample/n10k: 1.06x (12 metrics)
- 16-random-sample/n1m: 1.01x (12 metrics)
- 17-set-memory/ints: 1.20x (8 metrics)
- 17-set-memory/strings: 1.64x (8 metrics)
- 21-list-memory/packed: 1.01x (4 metrics)
- 21-list-memory/plain: 1.00x (4 metrics)
- 21-list-memory/short: 1.03x (4 metrics)
- 22-scan-large-count/t4: 1.15x (3 metrics)
- 23-pubsub-pattern-fanout/channel: 1.00x (2 metrics, too few: the recording host's factor is used)
- 23-pubsub-pattern-fanout/pattern: 1.04x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/coll-default: 1.08x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/coll-yes: 1.07x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/issue-default: 1.01x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/issue-yes: 1.02x (2 metrics, too few: the recording host's factor is used)
- 25-centrifuge-scripts-publish/publish: 0.97x (2 metrics, too few: the recording host's factor is used)
- 25-centrifuge-scripts-publish/scripts: 0.91x (2 metrics, too few: the recording host's factor is used)
- 27-ratelimit-restarted/t2: 1.05x (5 metrics)
- 28-ft-hnsw/beside: 0.94x (2 metrics, too few: the recording host's factor is used)
- 28-ft-hnsw/pipeline: 1.02x (4 metrics)
- 28-ft-hnsw/pipeline-n3: 1.02x (4 metrics)
- 30-script-call-cost/scripts: 0.93x (12 metrics)
- 32-default-threads/shared: 1.03x (8 metrics)
- 33-ft-aggregate-groupby/docs2m: 1.02x (4 metrics)
- 35-tokio-pipelined-reads/tokio: 1.00x (3 metrics)
- 37-zrandmember-by-count/n100k: 0.97x (22 metrics)
- 37-zrandmember-by-count/n1k: 0.96x (22 metrics)
- 37-zrandmember-by-count/n1m: 0.88x (22 metrics)
- 45-json-embedding-memory/flat: 1.01x (1 metrics, too few: the recording host's factor is used)
- 45-json-embedding-memory/hnsw: 1.00x (1 metrics, too few: the recording host's factor is used)
- 45-json-embedding-memory/plain: 1.73x (1 metrics, too few: the recording host's factor is used)
- 48-zset-rank-range/n100k: 0.98x (15 metrics)
- 48-zset-rank-range/n1k: 0.96x (15 metrics)
- 48-zset-rank-range/n1m: 1.05x (15 metrics)
- 52-small-lists-memory/load: 1.99x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/load-batch: 1.39x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/size32: 1.50x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/size64: 1.20x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/timeline: 1.23x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/tiny: 2.00x (1 metrics, too few: the recording host's factor is used)
- 53-large-string-writes/s64m: 1.01x (14 metrics)
- 55-idle-connection-memory/tokio-idle: 0.64x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/tokio-ping: 0.85x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/uring-idle: 1.30x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/uring-ping: 1.38x (1 metrics, too few: the recording host's factor is used)
- 57-xinfo-stream-nodes/s1m: 1.00x (10 metrics)
- 59-zremrangebylex/n100k: 0.97x (4 metrics)
- 59-zremrangebylex/n10k: 1.09x (4 metrics)
- 59-zremrangebylex/n1m: 1.01x (4 metrics)
- recorded on Standard_D4s_v5 / ?: 1.01x (50 metrics)
- recorded on Standard_D4s_v5 / INTEL(R) XEON(R) PLATINUM 8573C: 0.96x (98 metrics)
- recorded on Standard_D4s_v5 / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz: 1.02x (209 metrics)

Metrics whose own v1.2.2 factor differs from their group's by more than 1.3x (rule applied in brackets):

- 09-vector-sets/q8_768_10k/vsim_qps: own 1.46x, group 0.99x (own-capped)
- 16-random-sample/n10k/hrandfield_10_wv_us: own 0.78x, group 1.06x (own-slower)
- 16-random-sample/n10k/hrandfield_m10_us: own 0.72x, group 1.06x (own-slower)
- 16-random-sample/n10k/hrandfield_m1_us: own 0.71x, group 1.06x (own-slower)
- 16-random-sample/n1m/hrandfield_none_us: own 1.38x, group 1.01x (own-capped)
- 37-zrandmember-by-count/n1k/m10_srv_us: own 0.62x, group 0.96x (own-slower)
- 37-zrandmember-by-count/n1k/m10_us: own 0.73x, group 0.96x (own-slower)
- 37-zrandmember-by-count/n1k/m10_ws_srv_us: own 0.67x, group 0.96x (own-slower)
- 37-zrandmember-by-count/n1k/m10_ws_us: own 0.72x, group 0.96x (own-slower)

## 01-scan-match

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | dbsize | keys | 2,002,003 | 2,002,003 | 2,002,003 | 2,002,003 | bound: == 2,002,003 | pass |
| default | hscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | hscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | hscan_match_c1000_ms | ms | 407.7 | 14.29 | 26.30 | 428.0 | rel: <= 494.0 (35% over 365.9, recorded 428.0 scaled by host speed 1.17x (group)) | pass |
| default | keys_schedule_ms | ms | 116.5 | 46.80 | 128.0 | 60.44 | rel: <= 56.84 (10% over 51.67, recorded 60.44 scaled by host speed 1.17x (group)) | pass |
| default | keys_schedule_returned | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_all_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_all_c1000_distinct | keys | 2,002,003 | 2,002,003 | 2,002,003 | 2,002,003 | bound: == 2,002,003 | pass |
| default | scan_all_c1000_ms | ms | 3,052 | 1,756 | 2,140 | 2,180 | rel: <= 2,050 (10% over 1,864, recorded 2,180 scaled by host speed 1.17x (group))<br>ratio: gain over v1.2.2 1.74x >= 1.00x (60% of recorded 1.66x)<br>vs_redis: 0.82x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_infix_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_infix_c1000_distinct | keys | 1,112,222 | 1,112,222 | 1,112,222 | 1,112,222 | bound: == 1,112,222 | pass |
| default | scan_infix_c1000_ms | ms | 2,395 | 1,072 | 1,671 | 1,494 | rel: <= 1,405 (10% over 1,278, recorded 1,494 scaled by host speed 1.17x (group))<br>ratio: gain over v1.2.2 2.23x >= 1.08x (60% of recorded 1.80x)<br>vs_redis: 0.64x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_match_c10000_calls | calls | 193.0 | 193.0 | 201.0 | 193.0 | info | info |
| default | scan_match_c10000_distinct | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_match_c10000_ms | ms | 713.2 | 101.0 | 377.9 | 238.9 | rel: <= 224.7 (10% over 204.2, recorded 238.9 scaled by host speed 1.17x (group))<br>ratio: gain over v1.2.2 7.06x >= 2.07x (60% of recorded 3.45x)<br>vs_redis: 0.27x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_match_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_match_c1000_distinct | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_match_c1000_ms | ms | 1,347 | 180.9 | 534.1 | 406.2 | rel: <= 382.0 (10% over 347.3, recorded 406.2 scaled by host speed 1.17x (group))<br>ratio: gain over v1.2.2 7.45x >= 2.47x (60% of recorded 4.12x)<br>vs_redis: 0.34x Redis <= 1.3x | pass<br>pass<br>pass |
| default | sscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | sscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | sscan_match_c1000_ms | ms | 716.8 | 13.67 | 26.50 | 1,093 | rel: <= 1,262 (35% over 934.7, recorded 1,093 scaled by host speed 1.17x (group)) | pass |
| default | zscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | zscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | zscan_match_c1000_ms | ms | 663.1 | 14.07 | 32.55 | 829.5 | rel: <= 957.5 (35% over 709.3, recorded 829.5 scaled by host speed 1.17x (group)) | pass |

## 02-growth-ping

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ex17m | dbsize | keys | 17,500,000 | 17,500,000 | 17,500,000 | 17,500,000 | bound: == 17,500,000 | pass |
| ex17m | load_s | s | 142.7 | 140.2 | 143.3 | 143.2 | rel: <= 156.0 (10% over 141.8, recorded 143.2 scaled by host speed 1.01x (host)) | pass |
| ex17m | ping_max_ms | ms | 147.4 | 8.63 | 9.34 | 17.02 | rel: <= 25.53 (50% over 17.02, Redis 9.34 + 10) | pass |
| ex17m | ping_p99_ms | ms | 3.3 | 2.94 | 1.76 | 3.64 | rel: <= 11.76 (50% over 3.64, Redis 1.76 + 10) | pass |
| ex17m | pings | pings | 123,979 | 127,233 | 132,440 | 120,736 | info | info |
| ex17m | pings_over_10ms | pings | 60.00 | 0 | 0 | 14.00 | info | info |
| ex17m | rss_loaded_mib | MiB | 1,507 | 1,508 | 2,084 | 1,507 | rel: <= 1,583 (5% over 1,507) | pass |
| ex17m | used_memory_mib | MiB | 1,613 | 1,613 | 2,027 | 1,613 | rel: <= 1,694 (5% over 1,613) | pass |
| tokio | dbsize | keys | 8,000,000 | 8,000,000 | 8,000,000 | 8,000,000 | bound: == 8,000,000 | pass |
| tokio | load_s | s | 50.82 | 51.82 | 49.96 | 50.84 | rel: <= 55.37 (10% over 50.34, recorded 50.84 scaled by host speed 1.01x (host)) | pass |
| tokio | ping_max_ms | ms | 140.1 | 7.58 | 5.97 | 9.66 | rel: <= 15.97 (50% over 9.66, Redis 5.97 + 10)<br>ratio: gain over v1.2.2 18.48x >= 6.96x (60% of recorded 11.61x) | pass<br>pass |
| tokio | ping_p99_ms | ms | 1.67 | 1.72 | 1.19 | 3.03 | rel: <= 11.19 (50% over 3.03, Redis 1.19 + 10) | pass |
| tokio | pings | pings | 46,347 | 47,623 | 47,427 | 44,740 | info | info |
| tokio | pings_over_10ms | pings | 26.00 | 0 | 0 | 0 | info | info |
| tokio | rss_loaded_mib | MiB | 524.1 | 526.0 | 551.9 | 525.0 | rel: <= 551.3 (5% over 525.0) | pass |
| tokio | used_memory_mib | MiB | 511.4 | 511.5 | 534.8 | 511.4 | rel: <= 537.0 (5% over 511.4) | pass |
| uring1 | dbsize | keys | 8,000,000 | 8,000,000 | - | 8,000,000 | bound: == 8,000,000 | pass |
| uring1 | load_s | s | 50.74 | 49.73 | - | 55.60 | rel: <= 60.57 (10% over 55.06, recorded 55.60 scaled by host speed 1.01x (host)) | pass |
| uring1 | ping_max_ms | ms | 69.37 | 4.84 | - | 20.83 | rel: <= 31.25 (50% over 20.83)<br>ratio: gain over v1.2.2 14.32x >= 2.09x (60% of recorded 3.49x) | pass<br>pass |
| uring1 | ping_p99_ms | ms | 0.576 | 1.15 | - | 1.54 | rel: <= 2.32 (50% over 1.54) | pass |
| uring1 | pings | pings | 47,536 | 47,331 | - | 51,940 | info | info |
| uring1 | pings_over_10ms | pings | 28.00 | 0 | - | 2 | info | info |
| uring1 | rss_loaded_mib | MiB | 524.4 | 525.7 | - | 524.5 | rel: <= 550.7 (5% over 524.5) | pass |
| uring1 | used_memory_mib | MiB | 511.5 | 511.5 | - | 511.6 | rel: <= 537.2 (5% over 511.6) | pass |

## 03-give-back

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| churn | delete_ms | ms | 1,595 | 1,443 | 1,480 | 1,538 | info | info |
| churn | rss_after_15s_mib | MiB | 464.5 | 379.8 | 617.7 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_after_1_5s_mib | MiB | 464.5 | 667.9 | 740.3 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | **FAIL** |
| churn | rss_after_5s_mib | MiB | 464.5 | 667.9 | 675.6 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | **FAIL** |
| churn | rss_loaded_mib | MiB | 788.5 | 685.0 | 746.4 | 789.3 | rel: <= 828.8 (5% over 789.3) | pass |
| churn | rss_start_mib | MiB | 12.32 | 14.69 | 12.65 | 12.73 | info | info |
| churn | used_after_mib | MiB | 372.0 | 333.1 | 361.8 | 372.1 | info | info |
| churn | used_loaded_mib | MiB | 742.5 | 665.0 | 719.1 | 742.6 | rel: <= 779.7 (5% over 742.6) | pass |
| hashdel | delete_ms | ms | 135.4 | 86.77 | 289.0 | 134.4 | info | info |
| hashdel | rss_after_15s_mib | MiB | 195.9 | 17.80 | 30.00 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hashdel | rss_after_1_5s_mib | MiB | 195.9 | 17.80 | 76.50 | 13.60 | rel: <= 18.60 (25% over 13.60, +5)<br>ratio: gain over v1.2.2 11.01x >= 8.66x (60% of recorded 14.44x) | pass<br>pass |
| hashdel | rss_after_5s_mib | MiB | 195.9 | 17.80 | 76.50 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hashdel | rss_loaded_mib | MiB | 369.0 | 99.94 | 124.5 | 369.9 | rel: <= 388.4 (5% over 369.9) | pass |
| hashdel | rss_start_mib | MiB | 12.36 | 14.54 | 12.69 | 13.28 | info | info |
| hashdel | used_after_mib | MiB | 1.36 | 1.38 | 0.846 | 1.39 | info | info |
| hashdel | used_loaded_mib | MiB | 295.9 | 86.19 | 109.3 | 295.9 | rel: <= 310.7 (5% over 295.9) | pass |
| hdel | delete_ms | ms | 1,283 | 1,084 | 1,182 | 1,344 | info | info |
| hdel | rss_after_15s_mib | MiB | 73.90 | 19.70 | 13.80 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | **FAIL** |
| hdel | rss_after_1_5s_mib | MiB | 73.90 | 22.10 | 39.40 | 13.60 | rel: <= 18.60 (25% over 13.60, +5)<br>ratio: gain over v1.2.2 3.34x >= 3.27x (60% of recorded 5.45x) | **FAIL** |
| hdel | rss_after_5s_mib | MiB | 73.90 | 19.70 | 24.60 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | **FAIL** |
| hdel | rss_loaded_mib | MiB | 137.5 | 49.04 | 47.32 | 138.2 | rel: <= 145.1 (5% over 138.2) | pass |
| hdel | rss_start_mib | MiB | 12.33 | 14.75 | 12.62 | 13.18 | info | info |
| hdel | used_after_mib | MiB | 1.36 | 1.36 | 0.846 | 1.39 | info | info |
| hdel | used_loaded_mib | MiB | 132.8 | 33.23 | 29.50 | 132.8 | rel: <= 139.5 (5% over 132.8) | pass |

## 05-stream-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| one1m | one_field_bytes_per_entry | B | 158.4 | 6.3 | 13.09 | 6.23 | rel: <= 7.23 (5% over 6.23, +1)<br>ratio: gain over v1.2.2 25.14x >= 15.26x (60% of recorded 25.43x) | pass<br>pass |
| one1m | one_field_load_s | s | 7.89 | 7.79 | 7.76 | 8.19 | info | info |
| one1m | one_field_rss_mib | MiB | 195.9 | 21.44 | 25.44 | 20.71 | rel: <= 25.71 (5% over 20.71, +5)<br>ratio: gain over v1.2.2 9.14x >= 5.67x (60% of recorded 9.45x) | pass<br>pass |
| one1m | one_field_used_mib | MiB | 152.4 | 7.34 | 13.28 | 7.33 | info | info |
| shapes | shared5_bytes_per_entry | B | 478.4 | 14.91 | 26.15 | 14.65 | rel: <= 15.65 (5% over 14.65, +1)<br>ratio: gain over v1.2.2 32.08x >= 19.59x (60% of recorded 32.65x) | pass<br>pass |
| shapes | shared5_load_s | s | 2.69 | 2.63 | 2.7 | 2.66 | info | info |
| shapes | unique5_bytes_per_entry | B | 478.4 | 54.01 | 75.40 | 54.01 | rel: <= 56.71 (5% over 54.01, +1)<br>ratio: gain over v1.2.2 8.86x >= 5.32x (60% of recorded 8.86x) | pass<br>pass |
| shapes | unique5_load_s | s | 2.76 | 2.75 | 2.79 | 2.76 | info | info |
| shapes | val200_bytes_per_entry | B | 350.9 | 216.5 | 216.3 | 216.5 | rel: <= 227.3 (5% over 216.5, +1)<br>ratio: gain over v1.2.2 1.62x >= 0.97x (60% of recorded 1.62x) | pass<br>pass |
| shapes | val200_load_s | s | 1.49 | 1.5 | 1.5 | 1.53 | info | info |
| shapes | xadd5_rps | req/s | 321,750 | 558,659 | 523,560 | 535,332 | rel: >= 463,297 (15% under 545,055, recorded 535,332 scaled by host speed 1.02x (group)) | pass |
| shapes | xrange5_count10_rps | req/s | 86,655 | 89,499 | 132,275 | 86,381 | rel: >= 74,757 (15% under 87,950, recorded 86,381 scaled by host speed 1.02x (group)) | pass |
| shapes | xrange_one_id_rps | req/s | 502,008 | 425,894 | 446,828 | 443,262 | rel: >= 383,616 (15% under 451,313, recorded 443,262 scaled by host speed 1.02x (group)) | pass |

## 06-stream-consumers

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| pel | pending_bytes_per_entry | B | 116.5 | 122.6 | 166.6 | 122.3 | rel: <= 128.4 (5% over 122.3, +2) | pass |
| pel | xadd_other_stream_max_ms | ms | 123.6 | 0.335 | 0.351 | 0.471 | info | info |
| pel | xadd_other_stream_rps | req/s | 98,571 | 123,533 | 140,746 | 104,384 | rel: >= 79,546 (25% under 106,061, recorded 104,384 scaled by host speed 1.02x (group)) | pass |
| pel | xadd_polled_stream_max_ms | ms | 102.1 | 0.375 | 0.791 | 0.823 | info | info |
| pel | xadd_polled_stream_rps | req/s | 44,924 | 128,205 | 144,092 | 117,371 | rel: >= 89,443 (25% under 119,257, recorded 117,371 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 2.85x >= 1.65x (60% of recorded 2.74x) | pass<br>pass |
| pel | xinfo_consumers_ms | ms | 69.82 | 0.382 | 0.36 | 0.395 | rel: <= 0.889 (50% over 0.389, +0.5, recorded 0.395 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 182.96x >= 98.93x (60% of recorded 164.88x) | pass<br>pass |
| pel | xinfo_polls | calls | 16.00 | 36.00 | 32.00 | 42.00 | bound: >= 5 | pass |
| pel | xpending_c50_ms | ms | 1.57 | 0.0925 | 0.0886 | 0.11 | rel: <= 0.608 (50% over 0.108, +0.5, recorded 0.11 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 16.96x >= 8.76x (60% of recorded 14.60x) | pass<br>pass |
| pel | xpending_summary_ms | ms | 6.33 | 0.176 | 0.168 | 0.193 | rel: <= 0.69 (50% over 0.19, +0.5, recorded 0.193 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 36.00x >= 23.61x (60% of recorded 39.34x) | pass<br>pass |
| pel | xreadgroup_c50_history_ms | ms | 1.58 | 0.111 | 0.103 | 0.133 | rel: <= 0.63 (50% over 0.13, +0.5, recorded 0.133 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 14.26x >= 7.21x (60% of recorded 12.02x) | pass<br>pass |

## 07-save-ping

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio1 | ping_during_save_max_ms | ms | 348.2 | 2.82 | 537.4 | 2.19 | bound: <= 20.00 | pass |
| tokio1 | ping_during_save_ms | ms | 291.8 | 2 | 509.5 | 1.48 | bound: <= 20.00 | pass |
| tokio1 | save_ms | ms | 293.8 | 340.5 | 510.2 | 339.4 | info | info |

## 08-ft-info

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ftinfo | ft_info_polls_per_s | calls/s | 18.19 | 13,910 | - | 15,600 | info | info |
| ftinfo | ft_info_text_ms | ms | 116.1 | 0.106 | - | 0.12 | rel: <= 0.619 (50% over 0.119, +0.5, recorded 0.12 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 1090.28x >= 580.04x (60% of recorded 966.74x) | pass<br>pass |
| ftinfo | ft_info_vec_ms | ms | 116.2 | 0.107 | - | 0.125 | rel: <= 0.624 (50% over 0.124, +0.5, recorded 0.125 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 1087.14x >= 561.09x (60% of recorded 935.15x) | pass<br>pass |
| ftinfo | hset_vec_doc_rps | req/s | 113,938 | 105,783 | - | 107,797 | rel: >= 92,330 (15% under 108,623, recorded 107,797 scaled by host speed 1.01x (group)) | pass |
| ftinfo | populate_s | s | 2.04 | 2.09 | - | 2.09 | info | info |
| ftinfo | set_rps_beside_ft_info | req/s | 109.2 | 54,697 | - | 47,430 | rel: >= 38,235 (20% under 47,793, recorded 47,430 scaled by host speed 1.01x (group)) | pass |
| ftinfo | vec_doc_bytes | B | 474.5 | 317.2 | - | 494.1 | rel: <= 518.9 (5% over 494.1, +4) | pass |

## 09-vector-sets

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| bin_768_50k | bytes_per_vector | B | 3,168 | 551.9 | 854.3 | 191.7 | rel: <= 201.3 (5% over 191.7)<br>ratio: gain over v1.2.2 5.74x >= 9.91x (60% of recorded 16.52x) | **FAIL** |
| bin_768_50k | recall_at_10 | ratio | 1 | 0.103 | 0.107 | 0.103 | rel: >= 0.101 (2% under 0.103) | pass |
| bin_768_50k | vadd_per_s | VADD/s | 88,627 | 11,264 | 5,907 | 61,976 | info | info |
| bin_768_50k | vsim_qps | q/s | 111.2 | 12,796 | 7,605 | 750.2 | info | info |
| f32_768_10k | recall_at_10 | ratio | 1 | 1 | 1 | 1 | rel: >= 0.98 (2% under 1) | pass |
| f32_768_10k | vadd_per_s | VADD/s | 66,265 | 7,148 | 2,227 | 62,038 | rel: >= 40,633 (25% under 54,178, recorded 62,038 scaled by host speed 0.87x (group)) | **FAIL** |
| f32_768_10k | vsim_p50_ms | ms | 2.35 | 0.373 | 0.411 | 1.91 | info | info |
| f32_768_10k | vsim_qps | q/s | 981.5 | 7,366 | 6,280 | 1,116 | rel: >= 730.6 (25% under 974.2, recorded 1,116 scaled by host speed 0.87x (group)) | pass |
| q8_768_10k | recall_at_10 | ratio | 1 | 0.972 | 0.972 | 0.972 | rel: >= 0.953 (2% under 0.972) | pass |
| q8_768_10k | vadd_per_s | VADD/s | 66,221 | 12,183 | 3,857 | 52,817 | rel: >= 39,219 (25% under 52,292, recorded 52,817 scaled by host speed 0.99x (group)) | **FAIL** |
| q8_768_10k | vsim_p50_ms | ms | 2.26 | 0.197 | 0.337 | 2.07 | info | info |
| q8_768_10k | vsim_qps | q/s | 987.4 | 12,109 | 6,895 | 2,493 | rel: >= 1,870 (25% under 2,493, host speed 1.00x (own-capped))<br>ratio: gain over v1.2.2 12.26x >= 2.20x (60% of recorded 3.67x) | pass<br>pass |
| q8_768_50k | bytes_per_vector | B | 3,168 | 1,255 | 1,526 | 863.7 | rel: <= 906.9 (5% over 863.7)<br>ratio: gain over v1.2.2 2.52x >= 2.20x (60% of recorded 3.67x) | **FAIL** |
| q8_768_50k | recall_at_10 | ratio | 1 | 0.964 | 0.963 | 0.965 | rel: >= 0.946 (2% under 0.965) | pass |
| q8_768_50k | vadd_per_s | VADD/s | 74,364 | 9,242 | 3,654 | 64,379 | info | info |
| q8_768_50k | vsim_qps | q/s | 111.5 | 9,157 | 6,654 | 118.1 | info | info |

## 10-redisvl

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| redisvl | checks_failed | checks | 8 | 4 | - | 0 | bound: <= 0 | **FAIL** |
| redisvl | checks_passed | checks | 59.00 | 63.00 | - | 67.00 | bound: == 67.00 | **FAIL** |
| redisvl | lua_commands_sent | commands | 0 | 0 | - | 0 | info | info |

## 11-migrate-conns

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| migrate | keys_left_on_source | keys | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| migrate | keys_on_target | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| migrate | migrate_ms | ms | 0.169 | 0.102 | 0.0898 | 0.105 | info | info |
| migrate | target_connections | connections | 2,000 | 1 | 1 | 1 | bound: <= 3 | pass |

## 12-search-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| cluster3 | peer_connections_max | connections | 2,000 | 1 | - | 1 | bound: <= 20.00 | pass |
| cluster3 | peer_kept_clients_max | clients | 0 | 2 | - | 2 | info | info |
| cluster3 | searches_per_s | searches/s | 3,987 | 5,295 | - | 5,772 | rel: >= 4,372 (25% under 5,829, recorded 5,772 scaled by host speed 1.01x (host)) | pass |
| cluster3 | searches_wrong_count | searches | 0 | 0 | - | 0 | bound: == 0 | pass |

## 13-cluster-reshard

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| reshard1000 | cluster_check_failed | - | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| reshard1000 | keys_after | keys | 3,000,000 | 3,000,000 | 3,000,000 | 3,000,000 | bound: == 3,000,000 | pass |
| reshard1000 | keys_moved | keys | 183,078 | 183,078 | 183,078 | 183,078 | bound: == 183,078 | pass |
| reshard1000 | load_s | s | 23.65 | 23.66 | 23.97 | 24.21 | info | info |
| reshard1000 | reshard_s | s | 311.7 | 39.25 | 6.52 | 25.30 | rel: <= 28.81 (15% over 25.05, recorded 25.30 scaled by host speed 1.01x (host))<br>ratio: gain over v1.2.2 7.94x >= 9.05x (60% of recorded 15.09x) | **FAIL** |

## 14-sinter-big-small

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | 1m_big_card | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| default | 1m_sdiff_small_big_ms | ms | 64.32 | 1.83 | 2.49 | 1.95 | rel: <= 3.83 (50% over 1.83, +2, recorded 1.95 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 35.16x >= 21.50x (60% of recorded 35.83x)<br>vs_redis: 0.74x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sdiff_small_big_reply | members | 1,999 | 1,999 | 1,999 | 1,999 | bound: == 1,999 | pass |
| default | 1m_sdiffstore_big_small_ms | ms | 240.9 | 142.3 | 264.6 | 253.6 | rel: <= 297.0 (25% over 237.6, recorded 253.6 scaled by host speed 1.07x (group)) | pass |
| default | 1m_sdiffstore_big_small_reply | members | 997,903 | 997,903 | 997,903 | 997,903 | bound: == 997,903 | pass |
| default | 1m_sinter_big_small_ms | ms | 84.72 | 2 | 2.37 | 2.33 | rel: <= 4.18 (50% over 2.18, +2, recorded 2.33 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 42.45x >= 24.66x (60% of recorded 41.11x)<br>vs_redis: 0.84x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sinter_big_small_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sinter_small_big_ms | ms | 62.64 | 1.93 | 2.24 | 2.09 | rel: <= 3.96 (50% over 1.96, +2, recorded 2.09 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 32.40x >= 19.93x (60% of recorded 33.21x)<br>vs_redis: 0.86x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sinter_small_big_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sintercard_limit_ms | ms | 86.75 | 0.0573 | 0.0655 | 0.0547 | rel: <= 2.05 (50% over 0.0512, +2, recorded 0.0547 scaled by host speed 1.07x (group)) | pass |
| default | 1m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| default | 1m_sintercard_ms | ms | 85.39 | 0.212 | 0.459 | 0.184 | rel: <= 2.17 (50% over 0.173, +2, recorded 0.184 scaled by host speed 1.07x (group)) | pass |
| default | 1m_sintercard_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sinterstore_ms | ms | 82.28 | 0.317 | 0.887 | 0.3 | rel: <= 2.28 (50% over 0.281, +2, recorded 0.3 scaled by host speed 1.07x (group)) | pass |
| default | 1m_sinterstore_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 5m_big_card | members | 5,000,000 | 5,000,000 | 5,000,000 | 5,000,000 | bound: == 5,000,000 | pass |
| default | 5m_sdiff_small_big_ms | ms | 436.5 | 1.88 | 3.72 | 2.03 | rel: <= 3.9 (50% over 1.9, +2, recorded 2.03 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 231.66x >= 132.00x (60% of recorded 220.01x)<br>vs_redis: 0.51x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sdiff_small_big_reply | members | 1,998 | 1,998 | 1,998 | 1,998 | bound: == 1,998 | pass |
| default | 5m_sdiffstore_big_small_ms | ms | 1,550 | 952.3 | 1,766 | 1,424 | rel: <= 1,668 (25% over 1,334, recorded 1,424 scaled by host speed 1.07x (group)) | pass |
| default | 5m_sdiffstore_big_small_reply | members | 4,997,902 | 4,997,902 | 4,997,902 | 4,997,902 | bound: == 4,997,902 | pass |
| default | 5m_sinter_big_small_ms | ms | 544.6 | 1.97 | 3.27 | 2.22 | rel: <= 4.08 (50% over 2.08, +2, recorded 2.22 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 277.14x >= 145.00x (60% of recorded 241.66x)<br>vs_redis: 0.60x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sinter_big_small_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sinter_small_big_ms | ms | 435.3 | 1.94 | 3.25 | 2.06 | rel: <= 3.93 (50% over 1.93, +2, recorded 2.06 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 224.01x >= 130.08x (60% of recorded 216.80x)<br>vs_redis: 0.60x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sinter_small_big_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sintercard_limit_ms | ms | 528.9 | 0.0579 | 0.113 | 0.0539 | rel: <= 2.05 (50% over 0.0505, +2, recorded 0.0539 scaled by host speed 1.07x (group)) | pass |
| default | 5m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| default | 5m_sintercard_ms | ms | 528.3 | 0.252 | 1.48 | 0.223 | rel: <= 2.21 (50% over 0.209, +2, recorded 0.223 scaled by host speed 1.07x (group)) | pass |
| default | 5m_sintercard_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sinterstore_ms | ms | 531.5 | 0.393 | 2.28 | 0.476 | rel: <= 2.45 (50% over 0.446, +2, recorded 0.476 scaled by host speed 1.07x (group)) | pass |
| default | 5m_sinterstore_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| n20m | 20m_big_card | members | 20,000,000 | 20,000,000 | 20,000,000 | 20,000,000 | bound: == 20,000,000 | pass |
| n20m | 20m_sdiff_small_big_ms | ms | 2,343 | 2 | 4.18 | 2.01 | rel: <= 3.93 (50% over 1.93, +2, recorded 2.01 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 1169.00x >= 733.04x (60% of recorded 1221.73x)<br>vs_redis: 0.48x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sdiff_small_big_reply | members | 1,999 | 1,999 | 1,999 | 1,999 | bound: == 1,999 | pass |
| n20m | 20m_sdiffstore_big_small_ms | ms | 7,421 | 6,230 | 7,628 | 6,899 | rel: <= 8,270 (25% over 6,616, recorded 6,899 scaled by host speed 1.04x (group)) | pass |
| n20m | 20m_sdiffstore_big_small_reply | members | 19,997,903 | 19,997,903 | 19,997,903 | 19,997,903 | bound: == 19,997,903 | pass |
| n20m | 20m_sinter_big_small_ms | ms | 2,465 | 2.12 | 3.6 | 2.29 | rel: <= 4.19 (50% over 2.19, +2, recorded 2.29 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 1161.93x >= 674.97x (60% of recorded 1124.96x)<br>vs_redis: 0.59x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sinter_big_small_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sinter_small_big_ms | ms | 2,338 | 2.04 | 3.52 | 2.1 | rel: <= 4.02 (50% over 2.02, +2, recorded 2.1 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 1147.24x >= 694.18x (60% of recorded 1156.97x)<br>vs_redis: 0.58x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sinter_small_big_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sintercard_limit_ms | ms | 2,465 | 0.0558 | 0.118 | 0.0569 | rel: <= 2.05 (50% over 0.0546, +2, recorded 0.0569 scaled by host speed 1.04x (group)) | pass |
| n20m | 20m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n20m | 20m_sintercard_ms | ms | 2,468 | 0.26 | 1.73 | 0.296 | rel: <= 2.28 (50% over 0.284, +2, recorded 0.296 scaled by host speed 1.04x (group)) | pass |
| n20m | 20m_sintercard_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sinterstore_ms | ms | 2,469 | 0.477 | 2.55 | 0.381 | rel: <= 2.37 (50% over 0.365, +2, recorded 0.381 scaled by host speed 1.04x (group)) | pass |
| n20m | 20m_sinterstore_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| sunion | sunion_ms | ms | 1,278 | 1,094 | 1,222 | 1,331 | rel: <= 1,634 (25% over 1,307, recorded 1,331 scaled by host speed 1.02x (host)) | pass |
| sunion | sunion_reply | members | 1,001,999 | 1,001,999 | 1,001,999 | 1,001,999 | bound: == 1,001,999 | pass |
| sunion | sunion_worst_sadd_ms | ms | 328.7 | 3.15 | 263.1 | 0.482 | bound: <= 20.00 | pass |

## 15-brpop-many-keys

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| c1000 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000 | jobs_per_s | jobs/s | 379.8 | 1,918 | 1,597 | 1,934 | rel: >= 1,741 (10% under 1,934)<br>ratio: gain over v1.2.2 5.05x >= 3.06x (60% of recorded 5.10x)<br>vs_redis: 0.83x Redis <= 1.5x | pass<br>pass<br>pass |
| c1000 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000 | ping_max_ms | ms | 939.1 | 27.34 | 36.92 | 37.72 | rel: <= 75.44 (100% over 37.72, Redis 36.92 + 10) | pass |
| c1000 | ping_p99_ms | ms | 497.9 | 3.57 | 25.91 | 5.21 | info | info |
| c1000x1 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000x1 | jobs_per_s | jobs/s | 1,938 | 1,951 | 1,843 | 1,950 | rel: >= 1,755 (10% under 1,950) | pass |
| c1000x1 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000x1 | ping_max_ms | ms | 8.7 | 5.53 | 12.36 | 1.91 | rel: <= 22.36 (50% over 1.91, Redis 12.36 + 10) | pass |
| c1000x1 | ping_p99_ms | ms | 1.22 | 0.525 | 6.03 | 0.407 | info | info |
| c4000 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c4000 | jobs_per_s | jobs/s | 7.5 | 1,929 | 1,021 | 1,924 | rel: >= 1,732 (10% under 1,924)<br>vs_redis: 0.53x Redis <= 1.5x | pass<br>pass |
| c4000 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c4000 | ping_max_ms | ms | 32,685 | 32.43 | 197.2 | 72.41 | rel: <= 207.2 (50% over 72.41, Redis 197.2 + 10) | pass |
| c4000 | ping_p99_ms | ms | - | 6.16 | 91.52 | 4.99 | info | info |

## 16-random-sample

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100 | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100 | hlen | fields | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n100 | hrandfield_10_us | us | 60.71 | 75.39 | 74.81 | 76.54 | rel: <= 116.9 (50% over 77.92, +20, recorded 76.54 scaled by host speed 0.98x (group)) | pass |
| n100 | hrandfield_10_wv_us | us | 66.26 | 66.45 | 66.33 | 67.69 | rel: <= 103.4 (50% over 68.92, +20, recorded 67.69 scaled by host speed 0.98x (group)) | pass |
| n100 | hrandfield_1_us | us | 63.71 | 57.15 | 62.81 | 69.09 | rel: <= 105.5 (50% over 70.35, +20, recorded 69.09 scaled by host speed 0.98x (group)) | pass |
| n100 | hrandfield_m10_us | us | 57.65 | 58.02 | 57.15 | 58.77 | rel: <= 89.75 (50% over 59.83, +20, recorded 58.77 scaled by host speed 0.98x (group)) | pass |
| n100 | hrandfield_m1_us | us | 52.85 | 53.19 | 63.78 | 51.93 | rel: <= 79.31 (50% over 52.87, +20, recorded 51.93 scaled by host speed 0.98x (group)) | pass |
| n100 | hrandfield_none_us | us | 55.04 | 56.95 | 45.50 | 48.71 | rel: <= 74.40 (50% over 49.60, +20, recorded 48.71 scaled by host speed 0.98x (group)) | pass |
| n100 | zcard | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n100 | zrandmember_10_us | us | 60.25 | 77.22 | 61.60 | 59.50 | rel: <= 90.87 (50% over 60.58, +20, recorded 59.50 scaled by host speed 0.98x (group)) | pass |
| n100 | zrandmember_10_ws_us | us | 78.23 | 66.15 | 66.40 | 68.01 | rel: <= 103.9 (50% over 69.24, +20, recorded 68.01 scaled by host speed 0.98x (group)) | pass |
| n100 | zrandmember_1_us | us | 64.37 | 51.35 | 60.08 | 51.35 | rel: <= 78.43 (50% over 52.29, +20, recorded 51.35 scaled by host speed 0.98x (group)) | pass |
| n100 | zrandmember_m10_us | us | 57.63 | 57.13 | 60.73 | 58.91 | rel: <= 89.97 (50% over 59.98, +20, recorded 58.91 scaled by host speed 0.98x (group)) | pass |
| n100 | zrandmember_m1_us | us | 50.43 | 59.23 | 55.66 | 51.64 | rel: <= 78.87 (50% over 52.58, +20, recorded 51.64 scaled by host speed 0.98x (group)) | pass |
| n100 | zrandmember_none_us | us | 55.64 | 47.19 | 51.18 | 48.14 | rel: <= 73.53 (50% over 49.02, +20, recorded 48.14 scaled by host speed 0.98x (group)) | pass |
| n10k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n10k | hlen | fields | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | hrandfield_10_us | us | 91.10 | 58.96 | 76.88 | 63.16 | rel: <= 89.59 (50% over 59.73, +20, recorded 63.16 scaled by host speed 1.06x (group)) | pass |
| n10k | hrandfield_10_wv_us | us | 95.98 | 67.78 | 84.45 | 75.70 | rel: <= 146.0 (50% over 97.33, +20, recorded 75.70 scaled by host speed 0.78x (own-slower)) | pass |
| n10k | hrandfield_1_us | us | 81.45 | 50.71 | 65.50 | 69.71 | rel: <= 98.88 (50% over 65.92, +20, recorded 69.71 scaled by host speed 1.06x (group)) | pass |
| n10k | hrandfield_m10_us | us | 86.99 | 74.09 | 75.48 | 79.38 | rel: <= 164.4 (50% over 109.6, +20, recorded 79.38 scaled by host speed 0.72x (own-slower)) | pass |
| n10k | hrandfield_m1_us | us | 77.17 | 50.87 | 65.35 | 69.82 | rel: <= 148.3 (50% over 98.87, +20, recorded 69.82 scaled by host speed 0.71x (own-slower)) | pass |
| n10k | hrandfield_none_us | us | 51.83 | 47.46 | 62.79 | 47.95 | rel: <= 68.02 (50% over 45.35, +20, recorded 47.95 scaled by host speed 1.06x (group)) | pass |
| n10k | zcard | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | zrandmember_10_us | us | 83.27 | 57.64 | 77.79 | 71.55 | rel: <= 101.5 (50% over 67.66, +20, recorded 71.55 scaled by host speed 1.06x (group)) | pass |
| n10k | zrandmember_10_ws_us | us | 103.3 | 66.04 | 83.97 | 78.67 | rel: <= 111.6 (50% over 74.40, +20, recorded 78.67 scaled by host speed 1.06x (group)) | pass |
| n10k | zrandmember_1_us | us | 74.46 | 53.67 | 65.12 | 74.70 | rel: <= 106.0 (50% over 70.64, +20, recorded 74.70 scaled by host speed 1.06x (group)) | pass |
| n10k | zrandmember_m10_us | us | 81.29 | 57.11 | 63.29 | 74.28 | rel: <= 105.4 (50% over 70.24, +20, recorded 74.28 scaled by host speed 1.06x (group)) | pass |
| n10k | zrandmember_m1_us | us | 71.59 | 50.38 | 60.13 | 64.89 | rel: <= 92.04 (50% over 61.36, +20, recorded 64.89 scaled by host speed 1.06x (group)) | pass |
| n10k | zrandmember_none_us | us | 69.49 | 74.53 | 46.10 | 60.13 | rel: <= 85.30 (50% over 56.87, +20, recorded 60.13 scaled by host speed 1.06x (group)) | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | hlen | fields | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | hrandfield_10_us | us | 1,108 | 59.32 | 79.80 | 62.89 | rel: <= 93.27 (50% over 62.18, +20, recorded 62.89 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 18.67x >= 10.01x (60% of recorded 16.68x)<br>vs_redis: 0.74x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_10_wv_us | us | 1,068 | 68.93 | 89.39 | 69.82 | rel: <= 103.5 (50% over 69.03, +20, recorded 69.82 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 15.50x >= 9.54x (60% of recorded 15.91x)<br>vs_redis: 0.77x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_1_us | us | 1,104 | 50.32 | 49.33 | 50.94 | rel: <= 75.55 (50% over 50.37, +20, recorded 50.94 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 21.93x >= 12.91x (60% of recorded 21.52x)<br>vs_redis: 1.02x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_m10_us | us | 678.0 | 59.30 | 78.53 | 59.96 | rel: <= 88.91 (50% over 59.28, +20, recorded 59.96 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 11.43x >= 7.01x (60% of recorded 11.68x)<br>vs_redis: 0.76x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_m1_us | us | 694.6 | 50.10 | 65.20 | 51.03 | rel: <= 75.68 (50% over 50.45, +20, recorded 51.03 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 13.86x >= 8.06x (60% of recorded 13.43x)<br>vs_redis: 0.77x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_none_us | us | 47.88 | 47.92 | 46.56 | 48.56 | rel: <= 72.01 (50% over 48.01, +20, recorded 48.56 scaled by host speed 1.01x (own-capped))<br>vs_redis: 1.03x Redis <= 2x | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zrandmember_10_us | us | 6,413 | 59.30 | 80.89 | 1,852 | rel: <= 2,747 (50% over 1,831, +20, recorded 1,852 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 108.15x >= 2.09x (60% of recorded 3.48x) | pass<br>pass |
| n1m | zrandmember_10_ws_us | us | 6,446 | 66.86 | 71.17 | 1,820 | rel: <= 2,699 (50% over 1,799, +20, recorded 1,820 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 96.41x >= 2.16x (60% of recorded 3.60x) | pass<br>pass |
| n1m | zrandmember_1_us | us | 6,231 | 49.72 | 65.68 | 995.2 | rel: <= 1,476 (50% over 984.0, +20, recorded 995.2 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 125.32x >= 3.96x (60% of recorded 6.59x) | pass<br>pass |
| n1m | zrandmember_m10_us | us | 5,450 | 59.78 | 61.58 | 1,803 | rel: <= 2,674 (50% over 1,783, +20, recorded 1,803 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 91.17x >= 1.82x (60% of recorded 3.03x) | pass<br>pass |
| n1m | zrandmember_m1_us | us | 5,550 | 50.51 | 49.29 | 1,040 | rel: <= 1,542 (50% over 1,028, +20, recorded 1,040 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 109.87x >= 3.23x (60% of recorded 5.38x) | pass<br>pass |
| n1m | zrandmember_none_us | us | 5,292 | 47.21 | 55.48 | 1,121 | rel: <= 1,662 (50% over 1,108, +20, recorded 1,121 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 112.11x >= 3.00x (60% of recorded 5.00x) | pass<br>pass |

## 17-set-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ints | bytes_per_member_10 | B | 67.58 | 14.79 | 8.76 | 14.78 | rel: <= 15.78 (5% over 14.78, +1)<br>ratio: gain over v1.2.2 4.57x >= 2.74x (60% of recorded 4.57x) | pass<br>pass |
| ints | bytes_per_member_100 | B | 47.43 | 3.51 | 2.81 | 3.51 | rel: <= 4.51 (5% over 3.51, +1)<br>ratio: gain over v1.2.2 13.52x >= 8.11x (60% of recorded 13.52x) | pass<br>pass |
| ints | bytes_per_member_1000 | B | 58.99 | 18.00 | 22.01 | 18.01 | rel: <= 19.01 (5% over 18.01, +1) | pass |
| ints | bytes_per_member_100000 | B | 46.28 | 13.77 | 28.79 | 13.77 | rel: <= 14.77 (5% over 13.77, +1) | pass |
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
| ints | load_1000000_s | s | 1.13 | 1.05 | 1.26 | 1.07 | info | info |
| ints | load_100000_s | s | 1 | 1 | 1.13 | 1.66 | info | info |
| ints | load_1000_s | s | 0.982 | 0.976 | 1.03 | 1.96 | info | info |
| ints | load_100_s | s | 0.959 | 0.907 | 0.971 | 1.22 | info | info |
| ints | load_10_s | s | 1.46 | 1.41 | 1.4 | 2.8 | info | info |
| ints | load_3000000_s | s | 3.33 | 3.14 | 4.03 | 3.18 | info | info |
| ints | load_3211264_s | s | 3.54 | 3.3 | 4.35 | 3.34 | info | info |
| ints | load_3211265_s | s | 3.57 | 3.32 | 4.35 | 3.37 | info | info |
| strings | bytes_per_member_10 | B | 75.58 | 31.79 | 24.76 | 31.78 | rel: <= 33.37 (5% over 31.78, +1)<br>ratio: gain over v1.2.2 2.38x >= 1.43x (60% of recorded 2.38x) | pass<br>pass |
| strings | bytes_per_member_100 | B | 55.43 | 20.09 | 18.49 | 20.09 | rel: <= 21.09 (5% over 20.09, +1)<br>ratio: gain over v1.2.2 2.76x >= 1.66x (60% of recorded 2.76x) | pass<br>pass |
| strings | bytes_per_member_1000 | B | 66.99 | 34.01 | 29.93 | 34.01 | rel: <= 35.71 (5% over 34.01, +1) | pass |
| strings | bytes_per_member_100000 | B | 54.28 | 29.77 | 36.79 | 29.77 | rel: <= 31.26 (5% over 29.77, +1) | pass |
| strings | bytes_per_member_1000000 | B | 67.65 | 33.50 | 30.07 | 33.50 | rel: <= 35.18 (5% over 33.50, +1) | pass |
| strings | bytes_per_member_3000000 | B | 55.77 | 29.68 | 37.89 | 29.68 | rel: <= 31.16 (5% over 29.68, +1) | pass |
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
| strings | load_1000000_s | s | 1.21 | 1.18 | 1.39 | 1.23 | info | info |
| strings | load_100000_s | s | 1.11 | 1.09 | 1.22 | 2.54 | info | info |
| strings | load_1000_s | s | 1.08 | 1.09 | 1.1 | 2.41 | info | info |
| strings | load_100_s | s | 1.09 | 1.07 | 1.34 | 2.37 | info | info |
| strings | load_10_s | s | 1.51 | 1.48 | 1.53 | 3.25 | info | info |
| strings | load_3000000_s | s | 3.62 | 3.63 | 4.4 | 3.65 | info | info |
| strings | load_3211264_s | s | 3.85 | 3.79 | 4.74 | 3.87 | info | info |
| strings | load_3211265_s | s | 3.85 | 3.76 | 4.71 | 3.84 | info | info |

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
| packed | load_1000_s | s | 1.1 | 1.06 | 1.12 | 1.08 | info | info |
| packed | load_100_s | s | 1.11 | 1.07 | 1.14 | 1.09 | info | info |
| packed | load_10_s | s | 1.51 | 1.49 | 1.51 | 1.51 | info | info |
| plain | bytes_per_element_10 | B | 77.18 | 77.29 | 44.00 | 77.98 | rel: <= 81.88 (5% over 77.98, +1) | pass |
| plain | bytes_per_element_100 | B | 65.35 | 65.35 | 36.41 | 65.43 | rel: <= 68.70 (5% over 65.43, +1) | pass |
| plain | bytes_per_element_1000 | B | 64.15 | 64.15 | 34.61 | 64.16 | rel: <= 67.37 (5% over 64.16, +1) | pass |
| plain | bytes_per_element_100000 | B | 68.52 | 68.52 | 34.31 | 68.52 | rel: <= 71.95 (5% over 68.52, +1) | pass |
| plain | encoding_10 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| plain | encoding_100 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| plain | encoding_1000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| plain | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| plain | load_100000_s | s | 1.1 | 1.13 | 1.14 | 1.09 | info | info |
| plain | load_1000_s | s | 1.13 | 1.12 | 1.13 | 1.13 | info | info |
| plain | load_100_s | s | 1.23 | 1.21 | 1.24 | 1.22 | info | info |
| plain | load_10_s | s | 2.72 | 2.77 | 2.75 | 2.78 | info | info |
| queue | bullmq_200000_bytes_per_element | B | 44.98 | 8.19 | 5.03 | 8.11 | rel: <= 9.11 (5% over 8.11, +1)<br>ratio: gain over v1.2.2 5.49x >= 3.33x (60% of recorded 5.55x) | pass<br>pass |
| queue | memory_usage_bullmq_200000 | % | 11.12 | 96.96 | 96.37 | 99.95 | info | info |
| queue | memory_usage_rotated_200000 | % | 13.34 | 98.91 | 97.34 | 99.98 | info | info |
| queue | memory_usage_sawtooth_low_1000000 | % | 3.13 | 99.99 | 99.31 | 99.99 | info | info |
| queue | rotated_200000_bytes_per_element | B | 44.97 | 8.59 | 5.17 | 8.66 | rel: <= 9.66 (5% over 8.66, +1)<br>ratio: gain over v1.2.2 5.24x >= 3.12x (60% of recorded 5.19x) | pass<br>pass |
| queue | sawtooth_low_1000000_bytes_per_element | B | 191.8 | 8.99 | 5.06 | 9.32 | rel: <= 10.32 (5% over 9.32, +1)<br>ratio: gain over v1.2.2 21.34x >= 12.35x (60% of recorded 20.58x) | pass<br>pass |
| short | bytes_per_element_10 | B | 51.58 | 19.61 | 11.96 | 20.38 | rel: <= 21.40 (5% over 20.38, +1)<br>ratio: gain over v1.2.2 2.63x >= 1.52x (60% of recorded 2.53x) | pass<br>pass |
| short | bytes_per_element_100 | B | 41.19 | 10.15 | 5.69 | 10.39 | rel: <= 11.39 (5% over 10.39, +1)<br>ratio: gain over v1.2.2 4.06x >= 2.38x (60% of recorded 3.96x) | pass<br>pass |
| short | bytes_per_element_1000 | B | 40.12 | 8.55 | 5.17 | 8.69 | rel: <= 9.69 (5% over 8.69, +1)<br>ratio: gain over v1.2.2 4.69x >= 2.77x (60% of recorded 4.62x) | pass<br>pass |
| short | bytes_per_element_100000 | B | 44.48 | 8.49 | 5.04 | 8.66 | rel: <= 9.66 (5% over 8.66, +1)<br>ratio: gain over v1.2.2 5.24x >= 3.08x (60% of recorded 5.14x) | pass<br>pass |
| short | encoding_10 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| short | encoding_100 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| short | encoding_1000 | code | 5 | 5 | 2 | 5 | bound: == 5 | pass |
| short | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| short | load_100000_s | s | 1.01 | 0.999 | 1.02 | 0.987 | info | info |
| short | load_1000_s | s | 1 | 0.988 | 1.02 | 0.98 | info | info |
| short | load_100_s | s | 0.978 | 0.965 | 1.01 | 0.966 | info | info |
| short | load_10_s | s | 1.44 | 1.42 | 1.45 | 1.43 | info | info |

## 22-scan-large-count

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| t4 | dbsize | keys | 40,000 | 40,000 | 40,000 | 40,000 | bound: == 40,000 | pass |
| t4 | ping_max_ms | ms | 4.34 | 3.11 | 5.88 | 5.54 | info | info |
| t4 | ping_p99_ms | ms | 2.14 | 0.478 | 3.06 | 0.542 | rel: <= 1.54 (50% over 0.542, +1) | pass |
| t4 | scan_call_us | us | 652.4 | 137.6 | 740.8 | 144.1 | rel: <= 156.9 (25% over 125.5, +30, recorded 144.1 scaled by host speed 1.15x (group)) | pass |
| t4 | scan_calls | calls | 4 | 4 | 4 | 4 | info | info |
| t4 | scan_returned | keys | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| t4 | scan_server_us | us | 579.2 | 75.15 | 665.9 | 75.50 | rel: <= 95.79 (25% over 65.79, +30, recorded 75.50 scaled by host speed 1.15x (group))<br>ratio: gain over v1.2.2 7.71x >= 4.99x (60% of recorded 8.32x) | pass<br>pass |

## 23-pubsub-pattern-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| channel | delivered_per_s | msg/s | 1,504,601 | 1,610,783 | 1,459,462 | 1,468,950 | rel: >= 1,346,623 (10% under 1,496,248, recorded 1,468,950 scaled by host speed 1.02x (host))<br>vs_redis: 0.91x Redis <= 1.1x | pass<br>pass |
| channel | delivery_p99_ms | ms | 1.13 | 0.616 | 0.843 | 0.685 | rel: <= 1.68 (50% over 0.685, +1) | pass |
| channel | lost | messages | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| channel | published_per_s | req/s | 94,118 | 100,756 | 91,283 | 91,870 | info | info |
| pattern | delivered_per_s | msg/s | 1,359,223 | 1,641,317 | 1,402,300 | 1,467,643 | rel: >= 1,345,425 (10% under 1,494,916, recorded 1,467,643 scaled by host speed 1.02x (host))<br>vs_redis: 0.85x Redis <= 1.1x | pass<br>pass |
| pattern | delivery_p99_ms | ms | 0.759 | 0.516 | 0.892 | 0.765 | rel: <= 1.77 (50% over 0.765, +1) | pass |
| pattern | lost | messages | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| pattern | published_per_s | req/s | 84,022 | 101,712 | 86,680 | 90,840 | info | info |

## 24-snapshot-size

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| coll-default | keys | keys | 350,000 | 350,000 | 350,000 | 350,000 | info | info |
| coll-default | load_ms | ms | 1,004 | 1,004 | 510.0 | 1,004 | vs_v1_2_2: 1.00x v1.2.2 <= 1.5x | pass |
| coll-default | save_ms | ms | 910.5 | 902.0 | 925.0 | 803.0 | vs_v1_2_2: 0.99x v1.2.2 <= 2.5x | pass |
| coll-default | snapshot_mb | MB | 107.5 | 107.5 | 84.11 | 107.5 | vs_v1_2_2: 1.00x v1.2.2 <= 1.01x | pass |
| coll-yes | keys | keys | 350,000 | 350,000 | 350,000 | 350,000 | info | info |
| coll-yes | load_ms | ms | 1,004 | 1,105 | 510.7 | 1,205 | vs_v1_2_2: 1.10x v1.2.2 <= 1.5x | pass |
| coll-yes | save_ms | ms | 852.9 | 450.0 | 1,037 | 476.1 | vs_v1_2_2: 0.53x v1.2.2 <= 2.5x | pass |
| coll-yes | snapshot_mb | MB | 107.5 | 46.09 | 84.11 | 46.09 | ratio: gain over v1.2.2 2.33x >= 1.40x (60% of recorded 2.33x) | pass |
| issue-default | keys | keys | 6,000,000 | 6,000,000 | 6,000,000 | 6,000,000 | info | info |
| issue-default | load_ms | ms | 6,921 | 6,620 | 5,204 | 7,021 | vs_v1_2_2: 0.96x v1.2.2 <= 1.5x | pass |
| issue-default | save_ms | ms | 6,095 | 6,079 | 6,561 | 6,102 | vs_v1_2_2: 1.00x v1.2.2 <= 2.5x | pass |
| issue-default | snapshot_mb | MB | 1,007 | 1,007 | 213.8 | 1,007 | vs_v1_2_2: 1.00x v1.2.2 <= 1.01x | pass |
| issue-yes | keys | keys | 6,000,000 | 6,000,000 | 6,000,000 | 6,000,000 | info | info |
| issue-yes | load_ms | ms | 7,023 | 6,719 | 5,187 | 7,325 | vs_v1_2_2: 0.96x v1.2.2 <= 1.5x | pass |
| issue-yes | save_ms | ms | 6,111 | 1,198 | 6,645 | 1,375 | vs_v1_2_2: 0.20x v1.2.2 <= 2.5x | pass |
| issue-yes | snapshot_mb | MB | 1,007 | 49.47 | 213.8 | 49.47 | ratio: gain over v1.2.2 20.35x >= 12.21x (60% of recorded 20.35x)<br>vs_redis: 0.23x Redis <= 1.5x | pass<br>pass |

## 25-centrifuge-scripts-publish

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| publish | publish_8x16_per_s | calls/s | 1,381,643 | 1,480,773 | 1,138,241 | 1,554,222 | rel: >= 1,337,870 (10% under 1,486,522, recorded 1,554,222 scaled by host speed 0.96x (host))<br>vs_v1_2_2: 0.93x v1.2.2 <= 1.08x | pass<br>pass |
| publish | publish_p16_per_s | calls/s | 396,075 | 389,403 | 417,684 | 382,411 | rel: >= 329,178 (10% under 365,754, recorded 382,411 scaled by host speed 0.96x (host))<br>vs_v1_2_2: 1.02x v1.2.2 <= 1.05x | pass<br>pass |
| scripts | add_calls_per_s | calls/s | 45,514 | 69,676 | 58,434 | 50,280 | rel: >= 43,281 (10% under 48,090, recorded 50,280 scaled by host speed 0.96x (host))<br>vs_v1_2_2: 0.65x v1.2.2 <= 1.05x | pass<br>pass |
| scripts | history_calls_per_s | calls/s | 55,244 | 88,392 | 68,154 | 60,044 | rel: >= 51,685 (10% under 57,428, recorded 60,044 scaled by host speed 0.96x (host))<br>vs_v1_2_2: 0.62x v1.2.2 <= 1.05x | pass<br>pass |

## 27-ratelimit-restarted

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| t2 | checks_per_s_bg0k | checks/s | 31,639 | 31,729 | 31,783 | 31,168 | rel: >= 29,392 (10% under 32,657, recorded 31,168 scaled by host speed 1.05x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | checks_per_s_bg100k | checks/s | 29,098 | 31,820 | 31,847 | 31,399 | rel: >= 29,609 (10% under 32,899, recorded 31,399 scaled by host speed 1.05x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | checks_per_s_bg50k | checks/s | 30,878 | 31,843 | 31,919 | 31,553 | rel: >= 29,755 (10% under 33,061, recorded 31,553 scaled by host speed 1.05x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | p99_ms_bg0k | ms | 0.119 | 0.08 | 0.163 | 0.218 | rel: <= 0.718 (100% over 0.218, +0.5) | pass |
| t2 | p99_ms_bg100k | ms | 2.46 | 0.075 | 0.088 | 0.19 | rel: <= 0.69 (100% over 0.19, +0.5)<br>vs_v1_2_2: 0.03x v1.2.2 <= 0.5x | pass<br>pass |
| t2 | p99_ms_bg50k | ms | 0.889 | 0.067 | 0.072 | 0.145 | rel: <= 0.645 (100% over 0.145, +0.5)<br>vs_v1_2_2: 0.08x v1.2.2 <= 0.5x | pass<br>pass |
| t2 | set_p100_per_s | SETs/s | 981,173 | 1,540,686 | 1,213,449 | 1,374,437 | rel: >= 1,296,101 (10% under 1,440,113, recorded 1,374,437 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 1.57x >= 0.89x (60% of recorded 1.48x) | pass<br>pass |
| t2 | set_p16_per_s | SETs/s | 805,765 | 1,166,778 | 820,821 | 1,056,867 | rel: >= 996,631 (10% under 1,107,368, recorded 1,056,867 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 1.45x >= 0.83x (60% of recorded 1.39x) | pass<br>pass |

## 28-ft-hnsw

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| beside | getset_ops_beside_build | ops/s | 78,650 | 93,181 | - | 86,892 | info | info |
| beside | getset_p99_ms_beside_build | ms | 0.719 | 0.671 | - | 0.655 | rel: <= 1.16 (50% over 0.655, +0.5)<br>vs_v1_2_2: 0.93x v1.2.2 <= 2x | pass<br>pass |
| beside | ingest_docs_per_s_beside | docs/s | 1,056 | 1,117 | - | 1,089 | info | info |
| beside | knn_p50_ms_beside_ingest | ms | 0.694 | 0.719 | - | 0.708 | rel: <= 0.92 (30% over 0.708, +0.2)<br>vs_v1_2_2: 1.04x v1.2.2 <= 2x | pass<br>pass |
| pipeline-n3 | acked_docs_per_s | docs/s | 1,647 | 4,332 | - | 4,163 | info | info |
| pipeline-n3 | build_docs_per_s | docs/s | 1,647 | 4,290 | - | 4,124 | rel: >= 3,785 (10% under 4,205, recorded 4,124 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 2.60x >= 1.53x (60% of recorded 2.55x)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>pass<br>skip |
| pipeline-n3 | knn_p99_ms_ef100 | ms | 0.599 | 0.581 | - | 0.71 | info | info |
| pipeline-n3 | knn_qps_ef100 | q/s | 2,063 | 2,068 | - | 2,005 | rel: >= 1,840 (10% under 2,044, recorded 2,005 scaled by host speed 1.02x (group)) | pass |
| pipeline-n3 | knn_recall_at_10 | ratio | 0.521 | 0.525 | - | 0.514 | rel: >= 0.504 (2% under 0.514) | pass |
| pipeline-n3 | rss_per_doc | B | 4,175 | 3,987 | - | 4,180 | rel: <= 4,389 (5% over 4,180) | pass |
| pipeline | acked_docs_per_s | docs/s | 1,641 | 1,765 | - | 1,629 | info | info |
| pipeline | build_docs_per_s | docs/s | 1,641 | 1,765 | - | 1,629 | rel: >= 1,496 (10% under 1,662, recorded 1,629 scaled by host speed 1.02x (group))<br>vs_v1_2_2: 0.93x v1.2.2 <= 1.05x | pass<br>pass |
| pipeline | knn_p99_ms_ef100 | ms | 0.547 | 0.576 | - | 0.68 | info | info |
| pipeline | knn_qps_ef100 | q/s | 2,142 | 1,998 | - | 2,094 | rel: >= 1,923 (10% under 2,136, recorded 2,094 scaled by host speed 1.02x (group)) | pass |
| pipeline | knn_recall_at_10 | ratio | 0.521 | 0.519 | - | 0.517 | rel: >= 0.506 (2% under 0.517) | pass |
| pipeline | rss_per_doc | B | 4,174 | 3,963 | - | 4,128 | rel: <= 4,334 (5% over 4,128) | pass |

## 29-unpipelined-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio1 | get_client_cpus | cpus | 1.36 | 1.34 | - | - | info | info |
| tokio1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | get_per_s | req/s | 110,801 | 108,946 | - | - | vs_v1_2_2: 1.02x v1.2.2 <= 1.05x | pass |
| tokio1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | incr_client_cpus | cpus | 1.33 | 1.32 | - | - | info | info |
| tokio1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | incr_per_s | req/s | 109,943 | 108,164 | - | - | vs_v1_2_2: 1.02x v1.2.2 <= 1.05x | pass |
| tokio1 | incr_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | pttl_client_cpus | cpus | 1.36 | 1.34 | - | - | info | info |
| tokio1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | pttl_per_s | req/s | 111,931 | 110,040 | - | - | vs_v1_2_2: 1.02x v1.2.2 <= 1.05x | pass |
| tokio1 | pttl_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | publish_client_cpus | cpus | 1.35 | 1.34 | - | - | info | info |
| tokio1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | publish_per_s | req/s | 112,051 | 111,200 | - | - | vs_v1_2_2: 1.01x v1.2.2 <= 1.05x | pass |
| tokio1 | publish_server_cpus | cpus | 1 | 0.998 | - | - | info | info |
| tokio1 | set_client_cpus | cpus | 1.33 | 1.32 | - | - | info | info |
| tokio1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | set_per_s | req/s | 108,490 | 107,550 | - | - | vs_v1_2_2: 1.01x v1.2.2 <= 1.05x | pass |
| tokio1 | set_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio2 | get_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | get_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | get_per_s | req/s | 186,518 | 186,313 | - | - | info | info |
| tokio2 | get_server_cpus | cpus | 1.84 | 1.84 | - | - | info | info |
| tokio2 | incr_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | incr_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | incr_per_s | req/s | 188,195 | 188,636 | - | - | info | info |
| tokio2 | incr_server_cpus | cpus | 1.85 | 1.86 | - | - | info | info |
| tokio2 | pttl_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | pttl_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | pttl_per_s | req/s | 188,186 | 187,909 | - | - | info | info |
| tokio2 | pttl_server_cpus | cpus | 1.84 | 1.83 | - | - | info | info |
| tokio2 | publish_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | publish_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | publish_per_s | req/s | 188,972 | 188,980 | - | - | info | info |
| tokio2 | publish_server_cpus | cpus | 1.84 | 1.83 | - | - | info | info |
| tokio2 | set_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | set_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | set_per_s | req/s | 187,467 | 188,218 | - | - | info | info |
| tokio2 | set_server_cpus | cpus | 1.87 | 1.86 | - | - | info | info |
| uring1 | get_client_cpus | cpus | 1.41 | 1.38 | - | - | info | info |
| uring1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | get_per_s | req/s | 144,241 | 145,895 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| uring1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | incr_client_cpus | cpus | 1.39 | 1.34 | - | - | info | info |
| uring1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | incr_per_s | req/s | 146,238 | 146,652 | - | - | vs_v1_2_2: 1.00x v1.2.2 <= 1.05x | pass |
| uring1 | incr_server_cpus | cpus | 0.998 | 1 | - | - | info | info |
| uring1 | pttl_client_cpus | cpus | 1.4 | 1.37 | - | - | info | info |
| uring1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | pttl_per_s | req/s | 147,741 | 149,402 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| uring1 | pttl_server_cpus | cpus | 1 | 0.998 | - | - | info | info |
| uring1 | publish_client_cpus | cpus | 1.41 | 1.38 | - | - | info | info |
| uring1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | publish_per_s | req/s | 149,987 | 152,539 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | set_client_cpus | cpus | 1.39 | 1.33 | - | - | info | info |
| uring1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | set_per_s | req/s | 142,312 | 145,681 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring1 | set_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring2 | get_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | get_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | get_per_s | req/s | 166,674 | 184,098 | - | - | info | info |
| uring2 | get_server_cpus | cpus | 1.94 | 1.96 | - | - | info | info |
| uring2 | incr_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | incr_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | incr_per_s | req/s | 166,633 | 184,718 | - | - | info | info |
| uring2 | incr_server_cpus | cpus | 1.94 | 1.97 | - | - | info | info |
| uring2 | pttl_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | pttl_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | pttl_per_s | req/s | 167,828 | 185,099 | - | - | info | info |
| uring2 | pttl_server_cpus | cpus | 1.93 | 1.95 | - | - | info | info |
| uring2 | publish_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | publish_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | publish_per_s | req/s | 167,680 | 186,236 | - | - | info | info |
| uring2 | publish_server_cpus | cpus | 1.93 | 1.95 | - | - | info | info |
| uring2 | set_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | set_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | set_per_s | req/s | 166,089 | 183,235 | - | - | info | info |
| uring2 | set_server_cpus | cpus | 1.93 | 1.96 | - | - | info | info |

## 30-script-call-cost

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| scripts | lock_calls_per_s | calls/s | 100,060 | 106,354 | 117,410 | 111,013 | rel: >= 92,776 (10% under 103,085, recorded 111,013 scaled by host speed 0.93x (group)) | pass |
| scripts | lock_cpu_us_per_call | us | 9.99 | 9.41 | 8.52 | 9.01 | rel: <= 10.67 (10% over 9.7, recorded 9.01 scaled by host speed 0.93x (group))<br>vs_v1_2_2: 0.94x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | lock_tag_calls_per_s | calls/s | 94,855 | 109,511 | 110,974 | 106,473 | rel: >= 88,982 (10% under 98,869, recorded 106,473 scaled by host speed 0.93x (group)) | pass |
| scripts | lock_tag_cpu_us_per_call | us | 10.54 | 9.15 | 9 | 9.4 | rel: <= 11.14 (10% over 10.13, recorded 9.4 scaled by host speed 0.93x (group))<br>vs_v1_2_2: 0.87x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | return1_calls_per_s | calls/s | 115,401 | 136,927 | 141,568 | 125,187 | rel: >= 104,621 (10% under 116,246, recorded 125,187 scaled by host speed 0.93x (group)) | pass |
| scripts | return1_cpu_us_per_call | us | 8.68 | 7.3 | 7.06 | 8 | rel: <= 9.47 (10% over 8.61, recorded 8 scaled by host speed 0.93x (group))<br>vs_v1_2_2: 0.84x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | return1_tag_calls_per_s | calls/s | 109,082 | 123,966 | 131,349 | 116,000 | rel: >= 96,944 (10% under 107,716, recorded 116,000 scaled by host speed 0.93x (group)) | pass |
| scripts | return1_tag_cpu_us_per_call | us | 9.17 | 8.1 | 7.61 | 8.65 | rel: <= 10.25 (10% over 9.32, recorded 8.65 scaled by host speed 0.93x (group))<br>vs_v1_2_2: 0.88x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | tyk_calls_per_s | calls/s | 62,098 | 72,697 | 75,047 | 79,574 | rel: >= 66,502 (10% under 73,891, recorded 79,574 scaled by host speed 0.93x (group)) | pass |
| scripts | tyk_cpu_us_per_call | us | 16.12 | 13.77 | 13.32 | 12.60 | rel: <= 14.92 (10% over 13.57, recorded 12.60 scaled by host speed 0.93x (group))<br>vs_v1_2_2: 0.85x v1.2.2 <= 0.93x | pass<br>pass |
| scripts | tyk_tag_calls_per_s | calls/s | 55,889 | 69,703 | 76,877 | 74,439 | rel: >= 62,211 (10% under 69,123, recorded 74,439 scaled by host speed 0.93x (group)) | pass |
| scripts | tyk_tag_cpu_us_per_call | us | 17.87 | 14.38 | 13.01 | 13.47 | rel: <= 15.95 (10% over 14.50, recorded 13.47 scaled by host speed 0.93x (group))<br>vs_v1_2_2: 0.80x v1.2.2 <= 0.93x | pass<br>pass |

## 32-default-threads

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| shared | default_threads | threads | 2 | 2 | - | 2 | info | info |
| shared | get_c50_rps_best | req/s | 118,884 | 137,445 | - | 118,506 | info | info |
| shared | get_c50_rps_best_threads | threads | 1 | 1 | - | 1 | info | info |
| shared | get_c50_rps_default | req/s | 108,098 | 119,233 | - | 103,748 | info | info |
| shared | get_c50_rps_default_vs_best | ratio | 0.909 | 0.868 | - | 0.875 | info | info |
| shared | pubsub_lost | messages | 0 | 0 | - | 0 | bound: == 0 | pass |
| shared | pubsub_per_s_best | msg/s | 1,257,135 | 1,615,096 | - | 1,441,490 | info | info |
| shared | pubsub_per_s_best_threads | threads | 2 | 2 | - | 2 | info | info |
| shared | pubsub_per_s_default | msg/s | 1,319,178 | 1,601,579 | - | 1,513,947 | info | info |
| shared | pubsub_per_s_default_vs_best | ratio | 1.05 | 0.992 | - | 1.05 | info | info |
| shared | set_p16_rps_best | req/s | 1,326,462 | 1,331,076 | - | 1,078,546 | info | info |
| shared | set_p16_rps_best_threads | threads | 2 | 2 | - | 1 | info | info |
| shared | set_p16_rps_default | req/s | 1,232,824 | 1,328,599 | - | 1,298,379 | info | info |
| shared | set_p16_rps_default_vs_best | ratio | 0.929 | 0.998 | - | 1.2 | info | info |
| shared | xadd5_rps_best | req/s | 444,998 | 619,272 | - | 597,641 | info | info |
| shared | xadd5_rps_best_threads | threads | 1 | 1 | - | 1 | info | info |
| shared | xadd5_rps_default | req/s | 319,916 | 573,412 | - | 559,162 | info | info |
| shared | xadd5_rps_default_vs_best | ratio | 0.719 | 0.926 | - | 0.936 | info | info |

## 33-ft-aggregate-groupby

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| docs2m | avg_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | avg_ms | ms | 3,547 | 1,002 | - | 1,033 | rel: <= 1,117 (10% over 1,015, recorded 1,033 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 3.54x >= 2.08x (60% of recorded 3.47x) | pass<br>pass |
| docs2m | bytes_per_doc | B | 1,366 | 597.3 | - | 640.9 | info | info |
| docs2m | count_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | count_ms | ms | 3,141 | 849.2 | - | 913.2 | rel: <= 987.7 (10% over 897.9, recorded 913.2 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 3.70x >= 2.09x (60% of recorded 3.48x) | pass<br>pass |
| docs2m | filtered_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | filtered_ms | ms | 1,155 | 328.2 | - | 358.1 | rel: <= 387.3 (10% over 352.1, recorded 358.1 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 3.52x >= 1.99x (60% of recorded 3.31x) | pass<br>pass |
| docs2m | load_s | s | 33.00 | 30.81 | - | 31.57 | info | info |
| docs2m | postings_ids_mib | MiB | 188.9 | 146.1 | - | 122.4 | info | info |
| docs2m | postings_numeric_mib | MiB | 94.04 | 94.04 | - | 94.04 | info | info |
| docs2m | postings_tag_mib | MiB | 282.5 | 198.6 | - | 198.6 | info | info |
| docs2m | rss_loaded_mib | MiB | 3,273 | 1,346 | - | 1,488 | rel: <= 1,563 (5% over 1,488)<br>ratio: gain over v1.2.2 2.43x >= 1.31x (60% of recorded 2.18x) | pass<br>pass |
| docs2m | rss_peak_load_mib | MiB | 3,332 | 1,401 | - | 1,509 | info | info |
| docs2m | rss_peak_mib | MiB | 4,828 | 1,425 | - | 1,543 | rel: <= 1,697 (10% over 1,543)<br>ratio: gain over v1.2.2 3.39x >= 1.86x (60% of recorded 3.10x) | pass<br>pass |
| docs2m | text_docs_mib | MiB | 54.89 | 54.89 | - | 54.89 | info | info |
| docs2m | text_postings_mib | MiB | 335.9 | 0.25 | - | 0.25 | info | info |
| docs2m | text_terms_mib | MiB | 125.8 | 157.8 | - | 157.8 | info | info |
| docs2m | used_memory_mib | MiB | 2,607 | 1,141 | - | 1,224 | rel: <= 1,285 (5% over 1,224)<br>ratio: gain over v1.2.2 2.29x >= 1.28x (60% of recorded 2.13x) | pass<br>pass |

## 35-tokio-pipelined-reads

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | set_1k_p16_per_s | req/s | 285,870 | 577,023 | - | 587,037 | rel: >= 528,333 (10% under 587,037, host speed 1.00x (group))<br>ratio: gain over v1.2.2 2.02x >= 1.22x (60% of recorded 2.04x) | pass<br>pass |
| tokio | set_4k_p32_per_s | req/s | 96,316 | 257,826 | - | 235,149 | rel: >= 211,634 (10% under 235,149, host speed 1.00x (group))<br>ratio: gain over v1.2.2 2.68x >= 1.47x (60% of recorded 2.44x) | pass<br>pass |
| tokio | small_rcvbuf_pipeline_ok | flag | 0 | 1 | - | 1 | bound: >= 1 | pass |
| tokio | small_rcvbuf_pipeline_s | s | 20.02 | 0.131 | - | 0.133 | info | info |

## 37-zrandmember-by-count

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | c1000_srv_us | us | 416.9 | 95.24 | 443.2 | 86.93 | rel: <= 178.3 (100% over 89.17, +3, recorded 86.93 scaled by host speed 0.97x (group))<br>vs_redis: 0.21x Redis <= 3x | pass<br>pass |
| n100k | c1000_us | us | 1,211 | 919.8 | 1,246 | 788.9 | rel: <= 1,214 (50% over 809.3, +20, recorded 788.9 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 1.32x >= 0.84x (60% of recorded 1.40x) | pass<br>pass |
| n100k | c1000_ws_srv_us | us | 543.7 | 126.4 | 475.7 | 131.9 | rel: <= 270.6 (100% over 135.3, +3, recorded 131.9 scaled by host speed 0.97x (group))<br>vs_redis: 0.27x Redis <= 3x | pass<br>pass |
| n100k | c1000_ws_us | us | 2,096 | 1,717 | 2,034 | 1,469 | rel: <= 2,261 (50% over 1,507, +20, recorded 1,469 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 1.22x >= 0.79x (60% of recorded 1.32x) | pass<br>pass |
| n100k | c10_srv_us | us | 272.3 | 3.29 | 5.62 | 1.29 | rel: <= 4.32 (100% over 1.32, +3, recorded 1.29 scaled by host speed 0.97x (group))<br>vs_redis: 0.59x Redis <= 3x | pass<br>pass |
| n100k | c10_us | us | 393.9 | 78.63 | 61.45 | 56.75 | rel: <= 87.32 (50% over 58.21, +20, recorded 56.75 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 5.01x >= 3.51x (60% of recorded 5.84x) | pass<br>pass |
| n100k | c10_ws_srv_us | us | 274.2 | 3.45 | 5.69 | 2.03 | rel: <= 5.08 (100% over 2.08, +3, recorded 2.03 scaled by host speed 0.97x (group))<br>vs_redis: 0.61x Redis <= 3x | pass<br>pass |
| n100k | c10_ws_us | us | 404.4 | 87.38 | 69.81 | 64.86 | rel: <= 99.80 (50% over 66.53, +20, recorded 64.86 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 4.63x >= 3.14x (60% of recorded 5.23x) | pass<br>pass |
| n100k | c1_srv_us | us | 258.2 | 1.58 | 0.82 | 0.487 | rel: <= 3.5 (100% over 0.499, +3, recorded 0.487 scaled by host speed 0.97x (group)) | pass |
| n100k | c1_us | us | 321.7 | 68.85 | 49.11 | 49.31 | rel: <= 75.87 (50% over 50.58, +20, recorded 49.31 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 4.67x >= 3.91x (60% of recorded 6.52x) | pass<br>pass |
| n100k | c1_ws_srv_us | us | 270.3 | 0.27 | 0.833 | 1 | rel: <= 4.03 (100% over 1.03, +3, recorded 1 scaled by host speed 0.97x (group)) | pass |
| n100k | c1_ws_us | us | 386.6 | 52.03 | 51.31 | 56.31 | rel: <= 86.64 (50% over 57.76, +20, recorded 56.31 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 7.43x >= 3.45x (60% of recorded 5.75x) | pass<br>pass |
| n100k | m1000_srv_us | us | 382.6 | 81.64 | 347.7 | 128.4 | rel: <= 263.4 (100% over 131.7, +3, recorded 128.4 scaled by host speed 0.97x (group))<br>vs_redis: 0.23x Redis <= 3x | pass<br>pass |
| n100k | m1000_us | us | 1,206 | 903.7 | 1,188 | 833.2 | rel: <= 1,282 (50% over 854.7, +20, recorded 833.2 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 1.33x >= 0.76x (60% of recorded 1.27x) | pass<br>pass |
| n100k | m1000_ws_srv_us | us | 512.9 | 156.6 | 373.2 | 207.8 | rel: <= 426.3 (100% over 213.1, +3, recorded 207.8 scaled by host speed 0.97x (group))<br>vs_redis: 0.42x Redis <= 3x | pass<br>pass |
| n100k | m1000_ws_us | us | 2,072 | 1,748 | 1,946 | 1,547 | rel: <= 2,380 (50% over 1,587, +20, recorded 1,547 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 1.19x >= 0.73x (60% of recorded 1.21x) | pass<br>pass |
| n100k | m10_srv_us | us | 233.9 | 2.43 | 5.62 | 2.33 | rel: <= 5.39 (100% over 2.39, +3, recorded 2.33 scaled by host speed 0.97x (group))<br>vs_redis: 0.43x Redis <= 3x | pass<br>pass |
| n100k | m10_us | us | 305.1 | 80.03 | 77.33 | 60.31 | rel: <= 92.80 (50% over 61.87, +20, recorded 60.31 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 3.81x >= 3.01x (60% of recorded 5.02x) | pass<br>pass |
| n100k | m10_ws_srv_us | us | 235.5 | 3.68 | 6.57 | 2.84 | rel: <= 5.91 (100% over 2.91, +3, recorded 2.84 scaled by host speed 0.97x (group))<br>vs_redis: 0.56x Redis <= 3x | pass<br>pass |
| n100k | m10_ws_us | us | 314.5 | 89.97 | 85.57 | 68.73 | rel: <= 105.8 (50% over 70.50, +20, recorded 68.73 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 3.50x >= 2.68x (60% of recorded 4.47x) | pass<br>pass |
| n100k | none_srv_us | us | 227.9 | 3 | 1.46 | 0.06 | rel: <= 3.06 (100% over 0.0615, +3, recorded 0.06 scaled by host speed 0.97x (group)) | pass |
| n100k | none_us | us | 288.7 | 74.99 | 47.32 | 46.79 | rel: <= 72.00 (50% over 48.00, +20, recorded 46.79 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 3.85x >= 3.70x (60% of recorded 6.16x) | **FAIL** |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n1k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1k | c1000_srv_us | us | 75.22 | 20.26 | 43.35 | 14.76 | rel: <= 30.76 (100% over 15.38, +3, recorded 14.76 scaled by host speed 0.96x (group)) | pass |
| n1k | c1000_us | us | 865.6 | 801.0 | 819.7 | 700.2 | rel: <= 1,095 (50% over 729.7, +20, recorded 700.2 scaled by host speed 0.96x (group)) | pass |
| n1k | c1000_ws_srv_us | us | 155.9 | 38.24 | 71.27 | 26.08 | rel: <= 54.36 (100% over 27.18, +3, recorded 26.08 scaled by host speed 0.96x (group)) | pass |
| n1k | c1000_ws_us | us | 1,699 | 1,583 | 1,629 | 1,338 | rel: <= 2,091 (50% over 1,394, +20, recorded 1,338 scaled by host speed 0.96x (group)) | pass |
| n1k | c10_srv_us | us | 3.08 | 1.02 | 3.01 | 1.01 | rel: <= 4.06 (100% over 1.06, +3, recorded 1.01 scaled by host speed 0.96x (group)) | pass |
| n1k | c10_us | us | 60.26 | 58.44 | 58.64 | 55.14 | rel: <= 86.19 (50% over 57.46, +20, recorded 55.14 scaled by host speed 0.96x (group)) | pass |
| n1k | c10_ws_srv_us | us | 4.16 | 1.01 | 3.34 | 1.14 | rel: <= 4.19 (100% over 1.19, +3, recorded 1.14 scaled by host speed 0.96x (group)) | pass |
| n1k | c10_ws_us | us | 70.02 | 66.83 | 67.12 | 62.99 | rel: <= 98.47 (50% over 65.64, +20, recorded 62.99 scaled by host speed 0.96x (group)) | pass |
| n1k | c1_srv_us | us | 2.16 | 0.004 | 0.466 | 0.09 | rel: <= 3.09 (100% over 0.0938, +3, recorded 0.09 scaled by host speed 0.96x (group)) | pass |
| n1k | c1_us | us | 54.08 | 50.51 | 49.83 | 48.83 | rel: <= 76.33 (50% over 50.89, +20, recorded 48.83 scaled by host speed 0.96x (group)) | pass |
| n1k | c1_ws_srv_us | us | 2.91 | 0.022 | 0.558 | 0.171 | rel: <= 3.18 (100% over 0.178, +3, recorded 0.171 scaled by host speed 0.96x (group)) | pass |
| n1k | c1_ws_us | us | 56.76 | 52.86 | 51.33 | 50.56 | rel: <= 79.04 (50% over 52.69, +20, recorded 50.56 scaled by host speed 0.96x (group)) | pass |
| n1k | m1000_srv_us | us | 70.17 | 41.19 | 148.3 | 66.41 | rel: <= 138.4 (100% over 69.21, +3, recorded 66.41 scaled by host speed 0.96x (group)) | pass |
| n1k | m1000_us | us | 882.2 | 845.8 | 958.8 | 743.9 | rel: <= 1,163 (50% over 775.2, +20, recorded 743.9 scaled by host speed 0.96x (group)) | pass |
| n1k | m1000_ws_srv_us | us | 154.8 | 65.71 | 175.5 | 78.68 | rel: <= 164.0 (100% over 82.00, +3, recorded 78.68 scaled by host speed 0.96x (group)) | pass |
| n1k | m1000_ws_us | us | 1,714 | 1,617 | 1,731 | 1,390 | rel: <= 2,173 (50% over 1,449, +20, recorded 1,390 scaled by host speed 0.96x (group)) | pass |
| n1k | m10_srv_us | us | 5.06 | 1.85 | 2.89 | 0.985 | rel: <= 4.59 (100% over 1.59, +3, recorded 0.985 scaled by host speed 0.62x (own-slower)) | pass |
| n1k | m10_us | us | 80.35 | 77.54 | 70.79 | 55.36 | rel: <= 113.6 (50% over 75.74, +20, recorded 55.36 scaled by host speed 0.73x (own-slower)) | pass |
| n1k | m10_ws_srv_us | us | 6.14 | 2.05 | 3.52 | 1.01 | rel: <= 4.51 (100% over 1.51, +3, recorded 1.01 scaled by host speed 0.67x (own-slower)) | pass |
| n1k | m10_ws_us | us | 90.82 | 85.86 | 82.73 | 62.61 | rel: <= 130.0 (50% over 86.70, +20, recorded 62.61 scaled by host speed 0.72x (own-slower)) | pass |
| n1k | none_srv_us | us | 2.07 | 0.002 | 0.415 | 0.011 | rel: <= 3.01 (100% over 0.0115, +3, recorded 0.011 scaled by host speed 0.96x (group)) | pass |
| n1k | none_us | us | 49.88 | 47.22 | 46.52 | 47.30 | rel: <= 73.94 (50% over 49.30, +20, recorded 47.30 scaled by host speed 0.96x (group)) | pass |
| n1k | zcard | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | c1000_srv_us | us | 6,531 | 160.8 | 577.7 | 158.9 | rel: <= 362.6 (100% over 181.3, +3, recorded 158.9 scaled by host speed 0.88x (group))<br>vs_redis: 0.28x Redis <= 3x | pass<br>pass |
| n1m | c1000_us | us | 7,484 | 1,014 | 1,382 | 858.4 | rel: <= 1,469 (50% over 979.3, +20, recorded 858.4 scaled by host speed 0.88x (group))<br>ratio: gain over v1.2.2 7.38x >= 4.50x (60% of recorded 7.50x) | pass<br>pass |
| n1m | c1000_ws_srv_us | us | 6,727 | 179.6 | 645.9 | 215.7 | rel: <= 492.1 (100% over 246.1, +3, recorded 215.7 scaled by host speed 0.88x (group))<br>vs_redis: 0.28x Redis <= 3x | pass<br>pass |
| n1m | c1000_ws_us | us | 8,373 | 1,714 | 2,222 | 1,548 | rel: <= 2,649 (50% over 1,766, +20, recorded 1,548 scaled by host speed 0.88x (group))<br>ratio: gain over v1.2.2 4.89x >= 3.22x (60% of recorded 5.37x) | pass<br>pass |
| n1m | c10_srv_us | us | 6,220 | 2.04 | 7.67 | 3.18 | rel: <= 7.26 (100% over 3.63, +3, recorded 3.18 scaled by host speed 0.88x (group))<br>vs_redis: 0.27x Redis <= 3x | pass<br>pass |
| n1m | c10_us | us | 6,389 | 58.08 | 62.86 | 66.32 | rel: <= 113.5 (50% over 75.65, +20, recorded 66.32 scaled by host speed 0.88x (group))<br>ratio: gain over v1.2.2 110.01x >= 48.90x (60% of recorded 81.50x) | pass<br>pass |
| n1m | c10_ws_srv_us | us | 6,085 | 2.21 | 7.6 | 3.94 | rel: <= 8.99 (100% over 4.49, +3, recorded 3.94 scaled by host speed 0.88x (group))<br>vs_redis: 0.29x Redis <= 3x | pass<br>pass |
| n1m | c10_ws_us | us | 6,264 | 66.58 | 71.16 | 73.77 | rel: <= 126.2 (50% over 84.15, +20, recorded 73.77 scaled by host speed 0.88x (group))<br>ratio: gain over v1.2.2 94.09x >= 46.62x (60% of recorded 77.70x) | pass<br>pass |
| n1m | c1_srv_us | us | 6,044 | 1.15 | 0.94 | 1.11 | rel: <= 4.26 (100% over 1.26, +3, recorded 1.11 scaled by host speed 0.88x (group)) | pass |
| n1m | c1_us | us | 6,198 | 56.50 | 50.59 | 56.75 | rel: <= 97.11 (50% over 64.74, +20, recorded 56.75 scaled by host speed 0.88x (group))<br>ratio: gain over v1.2.2 109.71x >= 55.26x (60% of recorded 92.10x) | pass<br>pass |
| n1m | c1_ws_srv_us | us | 6,099 | 3.26 | 1.06 | 1.43 | rel: <= 4.64 (100% over 1.64, +3, recorded 1.43 scaled by host speed 0.88x (group)) | pass |
| n1m | c1_ws_us | us | 6,267 | 80.12 | 52.31 | 61.75 | rel: <= 105.7 (50% over 70.44, +20, recorded 61.75 scaled by host speed 0.88x (group))<br>ratio: gain over v1.2.2 78.22x >= 52.69x (60% of recorded 87.81x) | pass<br>pass |
| n1m | m1000_srv_us | us | 5,449 | 159.3 | 462.9 | 242.6 | rel: <= 553.5 (100% over 276.7, +3, recorded 242.6 scaled by host speed 0.88x (group))<br>vs_redis: 0.34x Redis <= 3x | pass<br>pass |
| n1m | m1000_us | us | 6,317 | 953.2 | 1,260 | 943.7 | rel: <= 1,615 (50% over 1,077, +20, recorded 943.7 scaled by host speed 0.88x (group))<br>ratio: gain over v1.2.2 6.63x >= 3.71x (60% of recorded 6.18x) | pass<br>pass |
| n1m | m1000_ws_srv_us | us | 5,782 | 244.6 | 547.0 | 327.5 | rel: <= 747.2 (100% over 373.6, +3, recorded 327.5 scaled by host speed 0.88x (group))<br>vs_redis: 0.45x Redis <= 3x | pass<br>pass |
| n1m | m1000_ws_us | us | 7,414 | 1,777 | 2,092 | 1,640 | rel: <= 2,806 (50% over 1,871, +20, recorded 1,640 scaled by host speed 0.88x (group))<br>ratio: gain over v1.2.2 4.17x >= 2.60x (60% of recorded 4.34x) | pass<br>pass |
| n1m | m10_srv_us | us | 5,245 | 1.56 | 5.26 | 3.15 | rel: <= 7.18 (100% over 3.59, +3, recorded 3.15 scaled by host speed 0.88x (group))<br>vs_redis: 0.30x Redis <= 3x | pass<br>pass |
| n1m | m10_us | us | 5,396 | 58.16 | 60.56 | 58.31 | rel: <= 99.78 (50% over 66.52, +20, recorded 58.31 scaled by host speed 0.88x (group))<br>ratio: gain over v1.2.2 92.79x >= 47.87x (60% of recorded 79.78x) | pass<br>pass |
| n1m | m10_ws_srv_us | us | 5,257 | 2.75 | 6.15 | 5.7 | rel: <= 13.00 (100% over 6.5, +3, recorded 5.7 scaled by host speed 0.88x (group))<br>vs_redis: 0.45x Redis <= 3x | pass<br>pass |
| n1m | m10_ws_us | us | 5,417 | 68.93 | 70.35 | 83.89 | rel: <= 143.6 (50% over 95.70, +20, recorded 83.89 scaled by host speed 0.88x (group))<br>ratio: gain over v1.2.2 78.58x >= 31.93x (60% of recorded 53.22x) | pass<br>pass |
| n1m | none_srv_us | us | 5,183 | 2.6 | 0.887 | 1.02 | rel: <= 4.16 (100% over 1.16, +3, recorded 1.02 scaled by host speed 0.88x (group)) | pass |
| n1m | none_us | us | 5,328 | 73.97 | 46.45 | 54.67 | rel: <= 93.56 (50% over 62.37, +20, recorded 54.67 scaled by host speed 0.88x (group))<br>ratio: gain over v1.2.2 72.03x >= 51.78x (60% of recorded 86.30x) | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |

## 45-json-embedding-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| flat | bytes_per_doc | B | 118,385 | 13,673 | - | 13,540 | rel: <= 14,217 (5% over 13,540)<br>ratio: gain over v1.2.2 8.66x >= 5.25x (60% of recorded 8.74x)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>pass<br>skip |
| flat | get_same | docs | 41.00 | 41.00 | - | 41.00 | bound: == 41.00 | pass |
| flat | json_debug_memory_embedding | B | 110,664 | 6,208 | - | 6,208 | info | info |
| flat | knn_hits | docs | 10.00 | 10.00 | - | 10.00 | bound: == 10.00 | pass |
| flat | load_s | s | 4.57 | 4.3 | - | 4.56 | info | info |
| flat | memory_usage_per_doc | B | 30,627 | 6,992 | - | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| flat | peak_per_doc | B | 118,386 | 13,679 | - | 13,542 | info | info |
| flat | rss_per_doc | B | 119,035 | 14,052 | - | 14,103 | info | info |
| hnsw | bytes_per_doc | B | 118,799 | 13,981 | - | 13,954 | rel: <= 14,652 (5% over 13,954)<br>ratio: gain over v1.2.2 8.50x >= 5.11x (60% of recorded 8.51x)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>pass<br>skip |
| hnsw | get_same | docs | 41.00 | 41.00 | - | 41.00 | bound: == 41.00 | pass |
| hnsw | json_debug_memory_embedding | B | 110,664 | 6,208 | - | 6,208 | info | info |
| hnsw | knn_hits | docs | 10.00 | 10.00 | - | 10.00 | bound: == 10.00 | pass |
| hnsw | load_s | s | 8.91 | 8.88 | - | 8.36 | info | info |
| hnsw | memory_usage_per_doc | B | 30,627 | 6,992 | - | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| hnsw | peak_per_doc | B | 118,801 | 13,987 | - | 13,956 | info | info |
| hnsw | rss_per_doc | B | 119,408 | 14,568 | - | 14,502 | info | info |
| plain | bytes_per_doc | B | 111,651 | 6,994 | - | 6,993 | rel: <= 7,343 (5% over 6,993)<br>ratio: gain over v1.2.2 15.96x >= 9.58x (60% of recorded 15.97x)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>pass<br>skip |
| plain | get_same | docs | 41.00 | 41.00 | - | 41.00 | bound: == 41.00 | pass |
| plain | json_debug_memory_embedding | B | 110,664 | 6,208 | - | 6,208 | info | info |
| plain | load_s | s | 4.45 | 4.28 | - | 4.28 | info | info |
| plain | memory_usage_per_doc | B | 30,627 | 6,992 | - | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| plain | number_forms_kept |  | 0 | 1 | - | 1 | bound: == 1 | pass |
| plain | peak_per_doc | B | 111,658 | 7,000 | - | 6,993 | info | info |
| plain | rss_per_doc | B | 112,031 | 7,449 | - | 7,417 | info | info |

## 47-bgsave-collections

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| hash | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| hash | bgsave_s | s | 4.76 | 4.69 | 4.29 | 4.69 | info | info |
| hash | cgroup_growth_mib | MiB | 1,310 | 668.2 | 513.7 | 656.7 | info | info |
| hash | dirty_peak_mib | MiB | 569.6 | 640.8 | 3.97 | 628.1 | info | info |
| hash | dump_mib | MiB | 641.2 | 641.2 | 549.6 | 641.2 | info | info |
| hash | growth_mib | MiB | 641.6 | 2.72 | 494.3 | 2.5 | bound: <= 128.0<br>rel: <= 18.50 (25% over 2.5, +16) | pass<br>pass |
| hash | idle_mib | MiB | 2,223 | 958.1 | 864.3 | 959.0 | rel: <= 1,007 (5% over 959.0) | pass |
| hash | peak_mib | MiB | 2,864 | 960.8 | 1,359 | 961.5 | info | info |
| hash | peak_x_idle | x | 1.29 | 1 | 1.57 | 1 | rel: <= 1.05 (5% over 1) | pass |
| hash | worst_write_ms | ms | 427.8 | 514.9 | 17.85 | 511.1 | rel: <= 766.7 (50% over 511.1, +10)<br>vs_v1_2_2: 1.20x v1.2.2 <= 1.3x | pass<br>pass |
| hash | writes | commands | 423,640 | 444,680 | 356,280 | 495,000 | info | info |
| zset | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| zset | bgsave_s | s | 3.5 | 3.34 | 3.35 | 3.28 | info | info |
| zset | cgroup_growth_mib | MiB | 941.0 | 466.3 | 356.0 | 468.3 | info | info |
| zset | dirty_peak_mib | MiB | 386.1 | 438.1 | 3.96 | 434.2 | info | info |
| zset | dump_mib | MiB | 458.1 | 458.1 | 412.2 | 458.1 | info | info |
| zset | growth_mib | MiB | 460.5 | 12.86 | 336.3 | 11.74 | bound: <= 128.0<br>rel: <= 27.74 (25% over 11.74, +16) | pass<br>pass |
| zset | idle_mib | MiB | 2,004 | 1,156 | 1,235 | 1,426 | rel: <= 1,498 (5% over 1,426) | pass |
| zset | peak_mib | MiB | 2,464 | 1,169 | 1,572 | 1,438 | info | info |
| zset | peak_x_idle | x | 1.23 | 1.01 | 1.27 | 1.01 | rel: <= 1.06 (5% over 1.01) | pass |
| zset | worst_write_ms | ms | 376.6 | 285.3 | 26.39 | 357.6 | rel: <= 536.4 (50% over 357.6, +10)<br>vs_v1_2_2: 0.76x v1.2.2 <= 1.3x | pass<br>pass |
| zset | writes | commands | 212,320 | 348,800 | 294,880 | 330,960 | info | info |

## 48-zset-rank-range

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | zadd_new_srv_us | us | 1.1 | 2.2 | 2.92 | 2.21 | info | info |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcard_after | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcount_srv_us | us | 63.71 | 1.93 | 1.11 | 0.857 | info | info |
| n100k | zcount_us | us | 116.6 | 60.14 | 49.15 | 49.94 | vs_v1_2_2: 0.52x v1.2.2 <= 1x | pass |
| n100k | zincrby_move_srv_us | us | 1.66 | 1.15 | 1.59 | 3.09 | info | info |
| n100k | zrange_deep_srv_us | us | 159.0 | 3.31 | 1.06 | 0.81 | info | info |
| n100k | zrange_deep_us | us | 270.3 | 74.56 | 59.05 | 60.88 | vs_v1_2_2: 0.28x v1.2.2 <= 1x | pass |
| n100k | zrangebyscore_10_srv_us | us | 1.81 | 2.59 | 1.38 | 1.1 | info | info |
| n100k | zrangebyscore_10_us | us | 63.68 | 76.03 | 62.73 | 67.34 | info | info |
| n100k | zrangebyscore_off_srv_us | us | 801.5 | 2.46 | 1.42 | 1.01 | info | info |
| n100k | zrangebyscore_off_us | us | 932.7 | 75.41 | 63.50 | 65.95 | vs_v1_2_2: 0.08x v1.2.2 <= 0.333333x | pass |
| n100k | zrank_srv_us | us | 139.4 | 1.19 | 1.04 | 0.29 | info | info |
| n100k | zrank_us | us | 198.2 | 66.12 | 48.66 | 48.60 | vs_v1_2_2: 0.33x v1.2.2 <= 1x | pass |
| n100k | zrem_srv_us | us | 0.267 | 1.01 | 1.6 | 2.05 | info | info |
| n100k | zrevrank_srv_us | us | 145.8 | 1.21 | 0.967 | 0.12 | info | info |
| n100k | zrevrank_us | us | 228.0 | 66.77 | 47.90 | 50.51 | vs_v1_2_2: 0.29x v1.2.2 <= 1x | pass |
| n1k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1k | zadd_new_srv_us | us | 1.15 | 2 | 0.974 | 2.17 | info | info |
| n1k | zcard | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1k | zcard_after | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1k | zcount_srv_us | us | 1.01 | 0 | 0.572 | 0.026 | info | info |
| n1k | zcount_us | us | 49.25 | 50.34 | 49.56 | 49.62 | info | info |
| n1k | zincrby_move_srv_us | us | 1.03 | 1.03 | 1.73 | 1.05 | info | info |
| n1k | zrange_deep_srv_us | us | 3.08 | 2.02 | 1.41 | 1.35 | info | info |
| n1k | zrange_deep_us | us | 75.44 | 79.46 | 75.32 | 71.39 | info | info |
| n1k | zrangebyscore_10_srv_us | us | 3.19 | 1.03 | 1.99 | 2.15 | info | info |
| n1k | zrangebyscore_10_us | us | 85.03 | 63.28 | 75.62 | 83.41 | info | info |
| n1k | zrangebyscore_off_srv_us | us | 8.83 | 2.05 | 1.4 | 1.01 | info | info |
| n1k | zrangebyscore_off_us | us | 72.89 | 82.93 | 67.04 | 63.55 | info | info |
| n1k | zrank_srv_us | us | 1.95 | 0.012 | 0.414 | 0.008 | info | info |
| n1k | zrank_us | us | 67.60 | 49.08 | 47.98 | 49.93 | info | info |
| n1k | zrem_srv_us | us | 0.687 | 0.411 | 1.46 | 0.388 | info | info |
| n1k | zrevrank_srv_us | us | 2.13 | 1.08 | 0.406 | 0.007 | info | info |
| n1k | zrevrank_us | us | 67.56 | 66.42 | 47.98 | 51.97 | info | info |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | zadd_new_srv_us | us | 1.49 | 1.94 | 2.05 | 3.51 | info | info |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcard_after | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcount_srv_us | us | 772.8 | 1 | 1.51 | 2.18 | info | info |
| n1m | zcount_us | us | 839.6 | 49.44 | 48.62 | 67.40 | vs_v1_2_2: 0.06x v1.2.2 <= 0.333333x | pass |
| n1m | zincrby_move_srv_us | us | 1.62 | 2.65 | 1.58 | 2.82 | info | info |
| n1m | zrange_deep_srv_us | us | 2,094 | 1.02 | 1.34 | 2.02 | info | info |
| n1m | zrange_deep_us | us | 2,215 | 59.35 | 58.82 | 78.54 | vs_v1_2_2: 0.03x v1.2.2 <= 0.142857x | pass |
| n1m | zrangebyscore_10_srv_us | us | 6.65 | 1.01 | 1.54 | 2.96 | info | info |
| n1m | zrangebyscore_10_us | us | 84.32 | 62.59 | 62.63 | 82.85 | info | info |
| n1m | zrangebyscore_off_srv_us | us | 10,218 | 1 | 1.48 | 2.57 | info | info |
| n1m | zrangebyscore_off_us | us | 10,399 | 63.29 | 62.95 | 82.43 | vs_v1_2_2: 0.01x v1.2.2 <= 0.025x | pass |
| n1m | zrank_srv_us | us | 1,655 | 0.24 | 0.97 | 1.69 | info | info |
| n1m | zrank_us | us | 1,773 | 49.16 | 47.87 | 67.05 | vs_v1_2_2: 0.03x v1.2.2 <= 0.142857x | pass |
| n1m | zrem_srv_us | us | 1.1 | 0.953 | 0.677 | 0.958 | info | info |
| n1m | zrevrank_srv_us | us | 1,654 | 0.17 | 0.77 | 1.24 | info | info |
| n1m | zrevrank_us | us | 1,765 | 48.99 | 47.62 | 66.17 | vs_v1_2_2: 0.03x v1.2.2 <= 0.142857x | pass |

## 52-small-lists-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| load-batch | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| load-batch | push_s | s | 1.6 | 1.59 | 1.6 | 2.21 | info | info |
| load-batch | rss_per_element | B | 64.53 | 13.54 | 14.36 | 13.51 | rel: <= 14.86 (10% over 13.51, +1)<br>vs_redis: 0.94x Redis <= 1.5x<br>vs_v1_2_2: 0.21x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load-batch | usage_one | B | 3,144 | 3,974 | 3,641 | 3,974 | info | info |
| load-batch | used_per_element | B | 48.40 | 13.25 | 13.85 | 13.25 | rel: <= 14.25 (5% over 13.25, +1)<br>vs_redis: 0.96x Redis <= 1.3x<br>vs_v1_2_2: 0.27x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| load | push_s | s | 4.76 | 4.72 | 4.78 | 8.7 | info | info |
| load | rss_per_element | B | 76.14 | 14.04 | 14.34 | 14.07 | rel: <= 15.48 (10% over 14.07, +1)<br>vs_redis: 0.98x Redis <= 1.5x<br>vs_v1_2_2: 0.18x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load | usage_one | B | 3,144 | 4,134 | 3,641 | 4,134 | info | info |
| load | used_per_element | B | 59.70 | 13.78 | 13.85 | 13.78 | rel: <= 14.78 (5% over 13.78, +1)<br>vs_redis: 1.00x Redis <= 1.3x<br>vs_v1_2_2: 0.23x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size32 | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| size32 | push_s | s | 1.87 | 1.77 | 1.85 | 1.98 | info | info |
| size32 | rss_per_element | B | 80.52 | 35.68 | 35.59 | 35.63 | rel: <= 39.20 (10% over 35.63, +1)<br>vs_redis: 1.00x Redis <= 1.5x<br>vs_v1_2_2: 0.44x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size32 | usage_one | B | 9,744 | 10,566 | 10,376 | 10,566 | info | info |
| size32 | used_per_element | B | 64.40 | 35.22 | 34.76 | 35.22 | rel: <= 36.98 (5% over 35.22, +1)<br>vs_redis: 1.01x Redis <= 1.3x<br>vs_v1_2_2: 0.55x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size64 | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| size64 | push_s | s | 2.09 | 1.9 | 2.14 | 2.59 | info | info |
| size64 | rss_per_element | B | 112.5 | 69.65 | 70.62 | 69.63 | rel: <= 76.59 (10% over 69.63, +1)<br>vs_redis: 0.99x Redis <= 1.5x<br>vs_v1_2_2: 0.62x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size64 | usage_one | B | 19,344 | 20,198 | 20,323 | 20,198 | info | info |
| size64 | used_per_element | B | 96.40 | 67.33 | 69.03 | 67.33 | rel: <= 70.70 (5% over 67.33, +1)<br>vs_redis: 0.98x Redis <= 1.3x<br>vs_v1_2_2: 0.70x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| timeline | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| timeline | push_s | s | 48.75 | 43.21 | 54.16 | 46.84 | info | info |
| timeline | rss_per_element | B | 96.59 | 16.69 | 14.37 | 16.72 | rel: <= 18.40 (10% over 16.72, +1)<br>vs_redis: 1.16x Redis <= 1.4x<br>vs_v1_2_2: 0.17x v1.2.2 <= 0.5x | pass<br>pass<br>pass |
| timeline | usage_one | B | 3,144 | 4,134 | 3,641 | 4,134 | info | info |
| timeline | used_per_element | B | 64.40 | 13.79 | 13.87 | 13.79 | rel: <= 14.79 (5% over 13.79, +1)<br>vs_redis: 0.99x Redis <= 1.3x<br>vs_v1_2_2: 0.21x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| tiny | list_len | elements | 30.00 | 30.00 | 30.00 | 30.00 | bound: == 30.00 | pass |
| tiny | push_s | s | 0.475 | 0.454 | 0.458 | 0.832 | info | info |
| tiny | rss_per_element | B | 71.41 | 18.42 | 15.06 | 18.19 | info | info |
| tiny | usage_one | B | 444.0 | 518.0 | 401.0 | 518.0 | info | info |
| tiny | used_per_element | B | 53.03 | 17.31 | 14.80 | 17.30 | rel: <= 18.30 (5% over 17.30, +1)<br>vs_redis: 1.17x Redis <= 1.3x<br>vs_v1_2_2: 0.33x v1.2.2 <= 0.8x | pass<br>pass<br>pass |

## 53-large-string-writes

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| s64m | append_1k_srv_us | us | 37,847 | 0.573 | 0.831 | 1.09 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | append_1k_strlen | bytes | 67,142,656 | 73,255,936 | 73,255,936 | 73,255,936 | bound: == 73,255,936 | pass |
| s64m | append_1k_us | us | 38,069 | 49.45 | 47.99 | 56.95 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.03x Redis <= 2x | pass<br>pass |
| s64m | append_3b_srv_us | us | 38,094 | 0.0135 | 0.324 | 0.048 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | append_3b_strlen | bytes | 67,108,963 | 67,126,873 | 67,126,873 | 67,126,873 | bound: == 67,126,873 | pass |
| s64m | append_3b_us | us | 38,343 | 48.32 | 46.69 | 48.98 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.03x Redis <= 2x | pass<br>pass |
| s64m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| s64m | bitfield_get_srv_us | us | 75,362 | 2 | 0.795 | 0.759 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | bitfield_get_us | us | 75,631 | 64.01 | 60.03 | 56.01 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.07x Redis <= 2x | pass<br>pass |
| s64m | setbit_change_srv_us | us | 76,812 | 2.35 | 0.315 | 1.77 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setbit_change_us | us | 77,081 | 61.52 | 48.30 | 55.04 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.27x Redis <= 2x | pass<br>pass |
| s64m | setbit_noop_srv_us | us | 37,143 | 2.09 | 0.793 | 0.206 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setbit_noop_us | us | 37,416 | 68.72 | 63.47 | 51.28 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.08x Redis <= 2x | pass<br>pass |
| s64m | setrange_gap_srv_us | us | 76,012 | 0.591 | 0.823 | 0.677 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setrange_gap_strlen | bytes | 67,142,755 | 73,273,945 | 73,273,945 | 73,273,945 | bound: == 73,273,945 | pass |
| s64m | setrange_gap_us | us | 76,276 | 50.83 | 49.29 | 54.55 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.03x Redis <= 2x | pass<br>pass |
| s64m | setrange_grow_srv_us | us | 76,096 | 0.0285 | 0.363 | 2.01 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setrange_grow_strlen | bytes | 67,108,963 | 67,126,873 | 67,126,873 | 67,126,873 | bound: == 67,126,873 | pass |
| s64m | setrange_grow_us | us | 76,342 | 50.47 | 49.08 | 69.51 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.03x Redis <= 2x | pass<br>pass |

## 55-idle-connection-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio-idle | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| tokio-idle | open_s | s | 5.49 | 0.332 | 0.24 | 4.47 | info | info |
| tokio-idle | rss_per_conn | B | 23,493 | 11,924 | 2,026 | 11,913 | rel: <= 13,105 (10% over 11,913, +1024) | pass |
| tokio-idle | used_per_conn | B | 27,080 | 11,416 | 2,800 | 11,408 | rel: <= 11,978 (5% over 11,408, +256)<br>ratio: gain over v1.2.2 2.37x >= 1.42x (60% of recorded 2.37x) | pass<br>pass |
| tokio-ping | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| tokio-ping | open_s | s | 6.66 | 0.437 | 1.37 | 5.63 | info | info |
| tokio-ping | rss_per_conn | B | 23,493 | 11,956 | 5,181 | 11,945 | rel: <= 13,140 (10% over 11,945, +1024) | pass |
| tokio-ping | used_per_conn | B | 27,080 | 11,424 | 2,799 | 11,416 | rel: <= 11,986 (5% over 11,416, +256)<br>ratio: gain over v1.2.2 2.37x >= 1.42x (60% of recorded 2.37x) | pass<br>pass |
| uring-idle | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| uring-idle | open_s | s | 0.255 | 0.232 | 1.28 | 0.267 | info | info |
| uring-idle | rss_per_conn | B | 19,418 | 12,526 | 2,025 | 12,549 | rel: <= 13,804 (10% over 12,549, +1024) | pass |
| uring-idle | used_per_conn | B | 170,616 | 12,231 | 2,799 | 12,223 | rel: <= 12,834 (5% over 12,223, +256)<br>ratio: gain over v1.2.2 13.95x >= 8.38x (60% of recorded 13.96x) | pass<br>pass |
| uring-ping | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| uring-ping | open_s | s | 0.353 | 0.35 | 1.41 | 0.342 | info | info |
| uring-ping | rss_per_conn | B | 19,444 | 12,581 | 5,004 | 12,581 | rel: <= 13,839 (10% over 12,581, +1024) | pass |
| uring-ping | used_per_conn | B | 170,616 | 12,239 | 2,799 | 12,231 | rel: <= 12,843 (5% over 12,231, +256)<br>ratio: gain over v1.2.2 13.94x >= 8.37x (60% of recorded 13.95x) | pass<br>pass |

## 57-xinfo-stream-nodes

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| per-node | radix_tree_keys | keys | - | 100,000 | - | 100,000 | bound: == 100,000 | pass |
| per-node | xadd_alone_avg_ms | ms | - | 0.038 | - | 0.034 | info | info |
| per-node | xadd_alone_max_ms | ms | - | 0.223 | - | 0.071 | info | info |
| per-node | xadd_alone_p99_ms | ms | - | 0.063 | - | 0.055 | info | info |
| per-node | xadd_beside_avg_ms | ms | - | 0.044 | - | 0.046 | info | info |
| per-node | xadd_beside_max_ms | ms | - | 0.311 | - | 0.599 | info | info |
| per-node | xadd_beside_p99_ms | ms | - | 0.079 | - | 0.071 | info | info |
| per-node | xinfo_avg_ms | ms | - | 0.0866 | - | 0.111 | info | info |
| per-node | xinfo_beside_avg_ms | ms | - | 0.113 | - | 0.0989 | info | info |
| per-node | xinfo_beside_calls | calls | - | 2,667 | - | 3,060 | bound: >= 5 | pass |
| per-node | xinfo_p99_ms | ms | - | 0.111 | - | 0.133 | info | info |
| per-node | xinfo_srv_us | us | - | 4.47 | - | 7.14 | rel: <= 27.01 (100% over 7.01, +20, recorded 7.14 scaled by host speed 1.02x (host)) | pass |
| s1m | radix_tree_keys | keys | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| s1m | xadd_alone_avg_ms | ms | 0.036 | 0.029 | 0.029 | 0.037 | info | info |
| s1m | xadd_alone_max_ms | ms | 0.071 | 0.111 | 0.135 | 0.391 | info | info |
| s1m | xadd_alone_p99_ms | ms | 0.055 | 0.055 | 0.047 | 0.063 | info | info |
| s1m | xadd_beside_avg_ms | ms | 9.94 | 0.039 | 0.034 | 0.04 | info | info |
| s1m | xadd_beside_max_ms | ms | 31.81 | 0.223 | 0.071 | 0.495 | info | info |
| s1m | xadd_beside_p99_ms | ms | 29.76 | 0.063 | 0.055 | 0.063 | vs_v1_2_2: 0.00x v1.2.2 <= 0.2x | pass |
| s1m | xinfo_avg_ms | ms | 29.44 | 0.0828 | 0.0807 | 0.107 | vs_v1_2_2: 0.00x v1.2.2 <= 0.1x<br>vs_redis: 1.03x Redis <= 3x | pass<br>pass |
| s1m | xinfo_beside_avg_ms | ms | 29.63 | 0.0989 | 0.0825 | 0.105 | info | info |
| s1m | xinfo_beside_calls | calls | 679.0 | 2,915 | 3,401 | 2,758 | bound: >= 5 | pass |
| s1m | xinfo_p99_ms | ms | 29.75 | 0.112 | 0.106 | 0.132 | info | info |
| s1m | xinfo_srv_us | us | 29,188 | 3.1 | 2.76 | 6.17 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>rel: <= 26.14 (100% over 6.14, +20, recorded 6.17 scaled by host speed 1.00x (group)) | pass<br>pass |

## 58-rss-per-key

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| 10k-4k | rss_mb | MiB | 53.41 | 56.02 | 63.14 | 56.54 | vs_redis: 0.89x Redis <= 1.1x | pass |
| 10k-4k | rss_over_used | x | 1.28 | 1.32 | 1.24 | 1.33 | rel: <= 1.39 (5% over 1.33) | pass |
| 10k-4k | used_mb | MiB | 41.75 | 42.59 | 50.74 | 42.59 | info | info |
| 10k-mixed-conns | rss_mb | MiB | 131.2 | 84.41 | 119.6 | 84.77 | vs_redis: 0.71x Redis <= 1.1x | pass |
| 10k-mixed-conns | rss_over_used | x | 1.9 | 1.21 | 1.62 | 1.22 | rel: <= 1.28 (5% over 1.22) | pass |
| 10k-mixed-conns | used_mb | MiB | 68.90 | 69.56 | 73.95 | 69.56 | info | info |
| 10k-mixed | rss_mb | MiB | 80.38 | 83.17 | 86.87 | 83.23 | vs_redis: 0.96x Redis <= 1.1x | pass |
| 10k-mixed | rss_over_used | x | 1.17 | 1.2 | 1.18 | 1.2 | rel: <= 1.26 (5% over 1.2) | pass |
| 10k-mixed | used_mb | MiB | 68.54 | 69.17 | 73.91 | 69.17 | info | info |
| 200k-4k | rss_mb | MiB | 820.7 | 838.1 | 1,023 | 838.5 | vs_redis: 0.82x Redis <= 1.1x | pass |
| 200k-4k | rss_over_used | x | 1.02 | 1.02 | 1.02 | 1.02 | rel: <= 1.07 (5% over 1.02) | pass |
| 200k-4k | used_mb | MiB | 807.0 | 823.8 | 998.5 | 823.8 | info | info |
| 50k-4k | rss_mb | MiB | 214.7 | 220.9 | 264.7 | 220.9 | vs_redis: 0.83x Redis <= 1.1x | pass |
| 50k-4k | rss_over_used | x | 1.06 | 1.07 | 1.06 | 1.07 | rel: <= 1.12 (5% over 1.07) | pass |
| 50k-4k | used_mb | MiB | 202.8 | 207.0 | 250.2 | 207.0 | info | info |
| full-10k-4k | rss_mb | MiB | 91.55 | 59.02 | 63.10 | 60.17 | vs_redis: 0.94x Redis <= 1.1x | pass |
| full-10k-4k | rss_over_used | x | 2.19 | 1.38 | 1.24 | 1.41 | rel: <= 1.48 (5% over 1.41)<br>ratio: gain over v1.2.2 1.58x >= 0.91x (60% of recorded 1.51x) | pass<br>pass |
| full-10k-4k | used_mb | MiB | 41.78 | 42.62 | 50.74 | 42.62 | info | info |
| full-10k-mixed-conns | rss_mb | MiB | 332.2 | 88.15 | 121.1 | 89.14 | vs_redis: 0.73x Redis <= 1.1x | pass |
| full-10k-mixed-conns | rss_over_used | x | 4.82 | 1.27 | 1.64 | 1.28 | rel: <= 1.35 (5% over 1.28)<br>ratio: gain over v1.2.2 3.81x >= 2.26x (60% of recorded 3.76x) | pass<br>pass |
| full-10k-mixed-conns | used_mb | MiB | 68.92 | 69.58 | 73.95 | 69.59 | info | info |
| full-10k-mixed | rss_mb | MiB | 114.0 | 86.10 | 86.78 | 86.38 | vs_redis: 0.99x Redis <= 1.1x | pass |
| full-10k-mixed | rss_over_used | x | 1.66 | 1.24 | 1.17 | 1.25 | rel: <= 1.31 (5% over 1.25)<br>ratio: gain over v1.2.2 1.34x >= 0.80x (60% of recorded 1.33x) | pass<br>pass |
| full-10k-mixed | used_mb | MiB | 68.57 | 69.20 | 73.91 | 69.21 | info | info |
| full-200k-4k | rss_mb | MiB | 1,106 | 841.0 | 1,023 | 842.1 | vs_redis: 0.82x Redis <= 1.1x | pass |
| full-200k-4k | rss_over_used | x | 1.37 | 1.02 | 1.02 | 1.02 | rel: <= 1.07 (5% over 1.02)<br>ratio: gain over v1.2.2 1.34x >= 0.80x (60% of recorded 1.34x) | pass<br>pass |
| full-200k-4k | used_mb | MiB | 807.0 | 823.8 | 998.5 | 823.8 | info | info |
| full-50k-4k | rss_mb | MiB | 301.0 | 224.5 | 264.6 | 224.8 | vs_redis: 0.85x Redis <= 1.1x | pass |
| full-50k-4k | rss_over_used | x | 1.48 | 1.08 | 1.06 | 1.09 | rel: <= 1.14 (5% over 1.09)<br>ratio: gain over v1.2.2 1.37x >= 0.83x (60% of recorded 1.38x) | pass<br>pass |
| full-50k-4k | used_mb | MiB | 202.8 | 207.0 | 250.2 | 207.0 | info | info |
| full-idle | rss_mb | MiB | 38.35 | 17.61 | 12.48 | 18.50 | rel: <= 20.50 (10% over 18.50, +2) | pass |
| full-idle | used_mb | MiB | 1.45 | 1.41 | 0.775 | 1.41 | info | info |
| idle | rss_mb | MiB | 12.45 | 14.50 | 12.37 | 15.28 | rel: <= 17.28 (10% over 15.28, +2) | pass |
| idle | used_mb | MiB | 1.42 | 1.38 | 0.775 | 1.38 | info | info |

## 59-zremrangebylex

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | empty_srv_us | us | 937.3 | 2.54 | 0.867 | 1.5 | info | info |
| n100k | empty_us | us | 1,028 | 58.08 | 48.60 | 50.73 | vs_v1_2_2: 0.06x v1.2.2 <= 0.25x<br>vs_redis: 1.20x Redis <= 2x | pass<br>pass |
| n100k | remove10_srv_us | us | 915.5 | 9.49 | 2.81 | 7.33 | info | info |
| n100k | remove10_us | us | 1,015 | 73.16 | 52.36 | 60.06 | vs_v1_2_2: 0.07x v1.2.2 <= 0.25x<br>vs_redis: 1.40x Redis <= 2x | pass<br>pass |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcard_after | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n10k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n10k | empty_srv_us | us | 89.06 | 2.46 | 0.709 | 2.97 | info | info |
| n10k | empty_us | us | 147.6 | 63.33 | 49.16 | 69.70 | info | info |
| n10k | remove10_srv_us | us | 95.14 | 8.17 | 2.32 | 8.27 | info | info |
| n10k | remove10_us | us | 150.3 | 78.09 | 52.12 | 78.06 | info | info |
| n10k | zcard | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | zcard_after | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | empty_srv_us | us | 14,809 | 3.85 | 1.4 | 4.05 | info | info |
| n1m | empty_us | us | 15,012 | 71.68 | 49.52 | 69.93 | vs_v1_2_2: 0.00x v1.2.2 <= 0.0166667x<br>vs_redis: 1.45x Redis <= 2x | pass<br>pass |
| n1m | remove10_srv_us | us | 14,313 | 10.23 | 3.23 | 9.26 | info | info |
| n1m | remove10_us | us | 14,471 | 79.82 | 52.58 | 78.29 | vs_v1_2_2: 0.01x v1.2.2 <= 0.0166667x<br>vs_redis: 1.52x Redis <= 2x | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcard_after | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |

## 60-instruction-counts

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| access | access_overhead_pct_GET_100_p16 | % | - | 2.35 | - | 2.43 | bound: <= 3 | pass |
| access | access_overhead_pct_GET_1K_p16 | % | - | 2.36 | - | 1.89 | bound: <= 3 | pass |
| access | access_overhead_pct_HGET | % | - | 1.63 | - | 1.93 | bound: <= 3 | pass |
| access | access_overhead_pct_INCR | % | - | 1.77 | - | 1.75 | bound: <= 3 | pass |
| access | access_overhead_pct_LPOP | % | - | 1.6 | - | 1.65 | bound: <= 3 | pass |
| access | access_overhead_pct_LPUSH | % | - | 1.52 | - | 1.68 | bound: <= 3 | pass |
| access | access_overhead_pct_MGET16 | % | - | 0.572 | - | 0.62 | bound: <= 3 | pass |
| access | access_overhead_pct_SET_100_p16 | % | - | 1.76 | - | 1.88 | bound: <= 3 | pass |
| access | access_overhead_pct_SET_1K_p16 | % | - | 1.84 | - | 1.9 | bound: <= 3 | pass |
| access | ir_GET_100_p16_no | instr | - | 2,896 | - | 2,883 | rel: <= 2,969 (3% over 2,883) | pass |
| access | ir_GET_100_p16_yes | instr | - | 2,964 | - | 2,953 | rel: <= 3,042 (3% over 2,953) | pass |
| access | ir_GET_1K_p16_no | instr | - | 3,438 | - | 3,438 | rel: <= 3,610 (5% over 3,438) | pass |
| access | ir_GET_1K_p16_yes | instr | - | 3,519 | - | 3,503 | rel: <= 3,678 (5% over 3,503) | pass |
| access | ir_HGET_no | instr | - | 3,863 | - | 3,843 | rel: <= 3,958 (3% over 3,843) | pass |
| access | ir_HGET_yes | instr | - | 3,926 | - | 3,917 | rel: <= 4,035 (3% over 3,917) | pass |
| access | ir_INCR_no | instr | - | 4,062 | - | 4,055 | rel: <= 4,177 (3% over 4,055) | pass |
| access | ir_INCR_yes | instr | - | 4,134 | - | 4,126 | rel: <= 4,250 (3% over 4,126) | pass |
| access | ir_LPOP_no | instr | - | 4,316 | - | 4,308 | rel: <= 4,437 (3% over 4,308) | pass |
| access | ir_LPOP_yes | instr | - | 4,385 | - | 4,379 | rel: <= 4,510 (3% over 4,379) | pass |
| access | ir_LPUSH_no | instr | - | 4,354 | - | 4,342 | rel: <= 4,472 (3% over 4,342) | pass |
| access | ir_LPUSH_yes | instr | - | 4,420 | - | 4,415 | rel: <= 4,547 (3% over 4,415) | pass |
| access | ir_MGET16_no | instr | - | 20,462 | - | 20,487 | rel: <= 21,102 (3% over 20,487) | pass |
| access | ir_MGET16_yes | instr | - | 20,579 | - | 20,614 | rel: <= 21,232 (3% over 20,614) | pass |
| access | ir_SET_100_p16_no | instr | - | 3,576 | - | 3,564 | rel: <= 3,671 (3% over 3,564) | pass |
| access | ir_SET_100_p16_yes | instr | - | 3,639 | - | 3,631 | rel: <= 3,740 (3% over 3,631) | pass |
| access | ir_SET_1K_p16_no | instr | - | 3,753 | - | 3,739 | rel: <= 3,926 (5% over 3,739) | pass |
| access | ir_SET_1K_p16_yes | instr | - | 3,822 | - | 3,810 | rel: <= 4,000 (5% over 3,810) | pass |
| core | ir_DEL | instr | 4,035 | 3,965 | - | 3,953 | rel: <= 4,072 (3% over 3,953) | pass |
| core | ir_GET_100 | instr | 2,925 | 2,899 | - | 2,888 | rel: <= 2,975 (3% over 2,888) | pass |
| core | ir_GET_1K | instr | 3,482 | 3,444 | - | 3,436 | rel: <= 3,608 (5% over 3,436) | pass |
| core | ir_INCR | instr | 4,105 | 4,061 | - | 4,057 | rel: <= 4,179 (3% over 4,057) | pass |
| core | ir_LPOP | instr | 4,308 | 4,154 | - | 4,151 | rel: <= 4,276 (3% over 4,151) | pass |
| core | ir_LPUSH | instr | 4,128 | 4,020 | - | 4,027 | rel: <= 4,148 (3% over 4,027) | pass |
| core | ir_RPUSH | instr | 4,885 | 4,814 | - | 4,805 | rel: <= 4,949 (3% over 4,805) | pass |
| core | ir_SET_100 | instr | 3,642 | 3,574 | - | 3,564 | rel: <= 3,671 (3% over 3,564) | pass |
| core | ir_SET_1K | instr | 4,565 | 3,753 | - | 3,741 | rel: <= 3,928 (5% over 3,741) | pass |
| hashes | ir_HDEL_HSET_H10 | instr | 10,432 | 8,793 | - | 8,775 | rel: <= 9,038 (3% over 8,775) | pass |
| hashes | ir_HDEL_HSET_H100000 | instr | 10,278 | 9,098 | - | 9,079 | rel: <= 9,351 (3% over 9,079) | pass |
| hashes | ir_HDEL_HSET_H128 | instr | 12,817 | 9,343 | - | 9,321 | rel: <= 9,601 (3% over 9,321) | pass |
| hashes | ir_HGETALL_H10 | instr | 11,609 | 6,988 | - | 6,978 | rel: <= 7,187 (3% over 6,978) | pass |
| hashes | ir_HGETALL_H100000 | instr | 75,393,836 | 28,917,072 | - | 28,912,940 | rel: <= 29,780,328 (3% over 28,912,940) | pass |
| hashes | ir_HGETALL_H128 | instr | 100,892 | 43,636 | - | 43,610 | rel: <= 44,918 (3% over 43,610) | pass |
| hashes | ir_HGET_HIT_H10 | instr | 3,777 | 3,432 | - | 3,422 | rel: <= 3,525 (3% over 3,422) | pass |
| hashes | ir_HGET_HIT_H100000 | instr | 3,784 | 3,536 | - | 3,523 | rel: <= 3,629 (3% over 3,523) | pass |
| hashes | ir_HGET_HIT_H128 | instr | 3,783 | 3,497 | - | 3,491 | rel: <= 3,596 (3% over 3,491) | pass |
| hashes | ir_HINCRBY_H10 | instr | 5,819 | 5,302 | - | 5,288 | rel: <= 5,447 (3% over 5,288) | pass |
| hashes | ir_HINCRBY_H100000 | instr | 5,854 | 5,300 | - | 5,295 | rel: <= 5,454 (3% over 5,295) | pass |
| hashes | ir_HINCRBY_H128 | instr | 5,820 | 5,516 | - | 5,504 | rel: <= 5,669 (3% over 5,504) | pass |
| hashes | ir_HMGET_H10 | instr | 7,412 | 6,137 | - | 6,126 | rel: <= 6,310 (3% over 6,126) | pass |
| hashes | ir_HMGET_H100000 | instr | 7,417 | 6,471 | - | 6,462 | rel: <= 6,656 (3% over 6,462) | pass |
| hashes | ir_HMGET_H128 | instr | 7,401 | 6,455 | - | 6,443 | rel: <= 6,636 (3% over 6,443) | pass |
| hashes | ir_HSET_H10 | instr | 5,164 | 3,864 | - | 3,855 | rel: <= 3,971 (3% over 3,855) | pass |
| hashes | ir_HSET_H100000 | instr | 5,155 | 4,037 | - | 4,027 | rel: <= 4,148 (3% over 4,027) | pass |
| hashes | ir_HSET_H128 | instr | 5,152 | 3,932 | - | 3,923 | rel: <= 4,041 (3% over 3,923) | pass |
| search | ir_aggregate_filter_knn_ttl0 | instr | - | 6,239,557 | - | 6,239,214 | rel: <= 6,301,606 (1% over 6,239,214) | pass |
| search | ir_aggregate_filter_knn_ttl1 | instr | - | 10,845,465 | - | 10,842,915 | rel: <= 10,951,344 (1% over 10,842,915) | pass |
| search | ir_aggregate_knn_ttl0 | instr | - | 18,200,722 | - | 18,226,077 | rel: <= 18,408,338 (1% over 18,226,077) | pass |
| search | ir_aggregate_knn_ttl1 | instr | - | 21,702,942 | - | 21,699,569 | rel: <= 21,916,565 (1% over 21,699,569) | pass |
| search | ir_search_filter_knn_ttl0 | instr | - | 354,813 | - | 354,857 | rel: <= 358,406 (1% over 354,857) | pass |
| search | ir_search_filter_knn_ttl1 | instr | - | 4,712,298 | - | 4,712,555 | rel: <= 4,759,681 (1% over 4,712,555) | pass |
| search | ir_search_knn_ttl0 | instr | - | 561,912 | - | 561,935 | rel: <= 567,554 (1% over 561,935) | pass |
| search | ir_search_knn_ttl1 | instr | - | 566,265 | - | 566,432 | rel: <= 572,096 (1% over 566,432) | pass |
| search | ir_search_tag_ttl0 | instr | - | 182,259 | - | 182,344 | rel: <= 184,167 (1% over 182,344) | pass |
| search | ir_search_tag_ttl1 | instr | - | 4,517,103 | - | 4,517,048 | rel: <= 4,562,218 (1% over 4,517,048) | pass |
| sets | ir_SADD_I512 | instr | - | 3,737 | - | 3,725 | rel: <= 3,837 (3% over 3,725) | pass |
| sets | ir_SADD_S100000 | instr | - | 3,840 | - | 3,826 | rel: <= 3,941 (3% over 3,826) | pass |
| sets | ir_SADD_S128 | instr | - | 3,770 | - | 3,761 | rel: <= 3,874 (3% over 3,761) | pass |
| sets | ir_SINTERSTORE_S100000 | instr | - | 807,988 | - | 806,507 | rel: <= 830,702 (3% over 806,507) | pass |
| sets | ir_SISMEMBER_HIT_I512 | instr | - | 3,507 | - | 3,491 | rel: <= 3,596 (3% over 3,491) | pass |
| sets | ir_SISMEMBER_HIT_S100000 | instr | - | 3,612 | - | 3,595 | rel: <= 3,703 (3% over 3,595) | pass |
| sets | ir_SISMEMBER_HIT_S128 | instr | - | 3,548 | - | 3,534 | rel: <= 3,640 (3% over 3,534) | pass |
| sets | ir_SMEMBERS_S100000 | instr | - | 15,824,776 | - | 15,825,287 | rel: <= 16,300,046 (3% over 15,825,287) | pass |
| sets | ir_SMISMEMBER_I512 | instr | - | 6,078 | - | 6,066 | rel: <= 6,248 (3% over 6,066) | pass |
| sets | ir_SMISMEMBER_S100000 | instr | - | 6,359 | - | 6,342 | rel: <= 6,532 (3% over 6,342) | pass |
| sets | ir_SMISMEMBER_S128 | instr | - | 6,236 | - | 6,220 | rel: <= 6,407 (3% over 6,220) | pass |
| sets | ir_SPOP_SADD_I512 | instr | - | 8,506 | - | 8,492 | rel: <= 8,747 (3% over 8,492) | pass |
| sets | ir_SPOP_SADD_S100000 | instr | - | 8,742 | - | 8,722 | rel: <= 8,984 (3% over 8,722) | pass |
| sets | ir_SPOP_SADD_S128 | instr | - | 9,640 | - | 9,622 | rel: <= 9,911 (3% over 9,622) | pass |
| sets | ir_SREM_SADD_I512 | instr | - | 8,356 | - | 8,330 | rel: <= 8,580 (3% over 8,330) | pass |
| sets | ir_SREM_SADD_S100000 | instr | - | 8,624 | - | 8,605 | rel: <= 8,863 (3% over 8,605) | pass |
| sets | ir_SREM_SADD_S128 | instr | - | 9,539 | - | 9,524 | rel: <= 9,810 (3% over 9,524) | pass |
| sets | ir_SUNIONSTORE_S100000 | instr | - | 49,886,388 | - | 49,851,912 | rel: <= 51,347,469 (3% over 49,851,912) | pass |
| stream | ir_SET_100 | instr | 3,641 | 3,574 | - | 3,563 | rel: <= 3,670 (3% over 3,563) | pass |
| stream | ir_SET_100_AOF | instr | 6,958 | 7,019 | - | 7,000 | rel: <= 7,210 (3% over 7,000) | pass |
| stream | ir_SET_100_BACKLOG | instr | 7,188 | 4,637 | - | 4,610 | rel: <= 4,748 (3% over 4,610) | pass |
| stream | ir_SET_100_REPLICA | instr | 8,313 | 5,052 | - | 5,020 | rel: <= 5,171 (3% over 5,020) | pass |
| tags | ir_EVALSHA_ALONE | instr | 19,421 | 17,605 | - | 17,620 | rel: <= 18,149 (3% over 17,620) | pass |
| tags | ir_EVALSHA_TAG | instr | 20,686 | 16,478 | - | 16,420 | rel: <= 16,913 (3% over 16,420) | pass |
| tags | ir_GET_100 | instr | 3,082 | 2,825 | - | 2,825 | rel: <= 2,910 (3% over 2,825) | pass |
| tags | ir_GET_TAG | instr | 3,230 | 3,113 | - | 3,108 | rel: <= 3,201 (3% over 3,108) | pass |
| tags | ir_MGET10 | instr | 13,244 | 12,897 | - | 12,895 | rel: <= 13,282 (3% over 12,895) | pass |
| tags | ir_MULTI_2SET | instr | 19,937 | 20,498 | - | 20,337 | rel: <= 20,947 (3% over 20,337) | pass |
| tags | ir_SET_100 | instr | 3,912 | 3,662 | - | 3,649 | rel: <= 3,758 (3% over 3,649) | pass |
| tags | ir_SET_TAG | instr | 4,138 | 3,987 | - | 3,971 | rel: <= 4,090 (3% over 3,971) | pass |
| zsets | ir_GEOSEARCH_Z100000 | instr | 175,855 | 183,887 | - | 184,049 | rel: <= 193,251 (5% over 184,049) | pass |
| zsets | ir_GEOSEARCH_Z128 | instr | 61,860 | 73,791 | - | 73,401 | rel: <= 75,603 (3% over 73,401) | pass |
| zsets | ir_ZADD_EXISTING_Z100000 | instr | 7,858 | 7,273 | - | 7,277 | rel: <= 7,641 (5% over 7,277) | pass |
| zsets | ir_ZADD_EXISTING_Z128 | instr | 7,188 | 7,127 | - | 7,158 | rel: <= 7,373 (3% over 7,158) | pass |
| zsets | ir_ZADD_ZREMRANGEBYRANK_Z100000 | instr | 2,849,349 | 13,085 | - | 13,097 | rel: <= 13,752 (5% over 13,097) | pass |
| zsets | ir_ZADD_ZREMRANGEBYRANK_Z128 | instr | 16,112 | 12,312 | - | 12,262 | rel: <= 12,630 (3% over 12,262) | pass |
| zsets | ir_ZCOUNT_Z100000 | instr | 162,123 | 5,627 | - | 5,597 | rel: <= 5,877 (5% over 5,597) | pass |
| zsets | ir_ZCOUNT_Z128 | instr | 6,461 | 5,467 | - | 5,451 | rel: <= 5,615 (3% over 5,451) | pass |
| zsets | ir_ZINCRBY_Z100000 | instr | 7,393 | 6,169 | - | 6,188 | rel: <= 6,497 (5% over 6,188) | pass |
| zsets | ir_ZINCRBY_Z128 | instr | 6,816 | 5,884 | - | 5,917 | rel: <= 6,095 (3% over 5,917) | pass |
| zsets | ir_ZLEXCOUNT_EQ_Z100000 | instr | 22,618,535 | 8,660 | - | 8,641 | rel: <= 9,073 (5% over 8,641) | pass |
| zsets | ir_ZLEXCOUNT_EQ_Z128 | instr | 35,347 | 6,576 | - | 6,562 | rel: <= 6,759 (3% over 6,562) | pass |
| zsets | ir_ZPOPMIN_ZADD_Z100000 | instr | 11,912 | 11,625 | - | 11,638 | rel: <= 12,220 (5% over 11,638) | pass |
| zsets | ir_ZPOPMIN_ZADD_Z128 | instr | 11,449 | 11,762 | - | 11,695 | rel: <= 12,046 (3% over 11,695) | pass |
| zsets | ir_ZRANGEBYLEX_EQ_Z100000 | instr | 8,295,755 | 10,641 | - | 10,583 | rel: <= 11,112 (5% over 10,583) | pass |
| zsets | ir_ZRANGEBYLEX_EQ_Z128 | instr | 24,360 | 9,195 | - | 9,195 | rel: <= 9,471 (3% over 9,195) | pass |
| zsets | ir_ZRANGEBYSCORE_OFFSET_Z100000 | instr | 11,346,160 | 8,878 | - | 8,858 | rel: <= 9,301 (5% over 8,858) | pass |
| zsets | ir_ZRANGEBYSCORE_OFFSET_Z128 | instr | 26,287 | 8,535 | - | 8,501 | rel: <= 8,756 (3% over 8,501) | pass |
| zsets | ir_ZRANGEBYSCORE_Z100000 | instr | 12,849 | 8,869 | - | 8,853 | rel: <= 9,296 (5% over 8,853) | pass |
| zsets | ir_ZRANGEBYSCORE_Z128 | instr | 11,490 | 8,678 | - | 8,663 | rel: <= 8,923 (3% over 8,663) | pass |
| zsets | ir_ZRANGE_0_9_Z100000 | instr | 8,625 | 6,759 | - | 6,757 | rel: <= 7,095 (5% over 6,757) | pass |
| zsets | ir_ZRANGE_0_9_Z128 | instr | 8,607 | 7,010 | - | 6,995 | rel: <= 7,205 (3% over 6,995) | pass |
| zsets | ir_ZRANGE_DEEP_Z100000 | instr | 1,043,005 | 7,431 | - | 7,424 | rel: <= 7,795 (5% over 7,424) | pass |
| zsets | ir_ZRANGE_DEEP_Z128 | instr | 9,692 | 7,023 | - | 7,061 | rel: <= 7,273 (3% over 7,061) | pass |
| zsets | ir_ZRANK_Z100000 | instr | 831,590 | 4,040 | - | 4,027 | rel: <= 4,228 (5% over 4,027) | pass |
| zsets | ir_ZRANK_Z128 | instr | 4,980 | 3,398 | - | 3,403 | rel: <= 3,505 (3% over 3,403) | pass |
| zsets | ir_ZREVRANK_Z100000 | instr | 910,396 | 4,037 | - | 3,988 | rel: <= 4,187 (5% over 3,988) | pass |
| zsets | ir_ZREVRANK_Z128 | instr | 4,943 | 3,322 | - | 3,306 | rel: <= 3,405 (3% over 3,306) | pass |
| zsets | ir_ZSCORE_Z100000 | instr | 4,037 | 4,044 | - | 4,026 | rel: <= 4,227 (5% over 4,026) | pass |
| zsets | ir_ZSCORE_Z128 | instr | 4,017 | 4,034 | - | 4,021 | rel: <= 4,142 (3% over 4,021) | pass |

## 61-eviction-soak

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| allkeys-lfu | evicted | keys | - | 38,553,556 | - | 34,554,346 | bound: >= 1 | pass |
| allkeys-lfu | fruitless_logs | lines | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom_other | replies | - | 0 | - | 0 | bound: <= 0 | pass |
| allkeys-lfu | oom_per_million | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom_queues_behind | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | peak_over_held | bytes | - | 199,076 | - | 243,311 | info | info |
| allkeys-lfu | writes | writes | - | 60,481,262 | - | 54,797,888 | bound: >= 1,000,000 | pass |
| allkeys-lru | evicted | keys | - | 38,796,899 | - | 33,642,602 | bound: >= 1 | pass |
| allkeys-lru | fruitless_logs | lines | - | 0 | - | 0 | info | info |
| allkeys-lru | oom | replies | - | 0 | - | 0 | info | info |
| allkeys-lru | oom_other | replies | - | 0 | - | 0 | bound: <= 0 | pass |
| allkeys-lru | oom_per_million | replies | - | 0 | - | 0 | info | info |
| allkeys-lru | oom_queues_behind | replies | - | 0 | - | 0 | info | info |
| allkeys-lru | peak_over_held | bytes | - | 197,802 | - | 180,913 | info | info |
| allkeys-lru | writes | writes | - | 66,682,267 | - | 57,285,571 | bound: >= 1,000,000 | pass |

## 62-probabilistic-types

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| one-key | cf_add_per_s | cmds/s | - | 929,960 | - | 834,185 | rel: >= 764,718 (10% under 849,687, recorded 834,185 scaled by host speed 1.02x (host))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| one-key | cf_exists_per_s | cmds/s | - | 1,276,401 | - | 1,208,834 | rel: >= 1,108,168 (10% under 1,231,298, recorded 1,208,834 scaled by host speed 1.02x (host))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| one-key | cms_incrby_per_s | cmds/s | - | 1,083,738 | - | 1,032,857 | rel: >= 946,846 (10% under 1,052,051, recorded 1,032,857 scaled by host speed 1.02x (host))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| one-key | cms_query_per_s | cmds/s | - | 1,052,590 | - | 1,086,164 | rel: >= 995,714 (10% under 1,106,349, recorded 1,086,164 scaled by host speed 1.02x (host))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| one-key | tdigest_add_per_s | cmds/s | - | 1,061,185 | - | 1,030,879 | rel: >= 945,032 (10% under 1,050,036, recorded 1,030,879 scaled by host speed 1.02x (host))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| one-key | tdigest_quantile_per_s | cmds/s | - | 1,044,403 | - | 1,034,635 | rel: >= 948,476 (10% under 1,053,862, recorded 1,034,635 scaled by host speed 1.02x (host))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| one-key | topk_add_per_s | cmds/s | - | 829,461 | - | 854,046 | rel: >= 782,925 (10% under 869,917, recorded 854,046 scaled by host speed 1.02x (host))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| one-key | topk_query_per_s | cmds/s | - | 1,048,628 | - | 1,124,135 | rel: >= 1,030,522 (10% under 1,145,025, recorded 1,124,135 scaled by host speed 1.02x (host))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |

## Not run this time

`04-long-commands/tokio/dbsize`, `04-long-commands/tokio/del_cmd_ms`, `04-long-commands/tokio/del_probes_stalled`, `04-long-commands/tokio/del_reply`, `04-long-commands/tokio/del_worst_ping_max_ms`, `04-long-commands/tokio/del_worst_ping_ms`, `04-long-commands/tokio/keys_cmd_ms`, `04-long-commands/tokio/keys_probes_stalled`, `04-long-commands/tokio/keys_reply`, `04-long-commands/tokio/keys_worst_ping_max_ms`, `04-long-commands/tokio/keys_worst_ping_ms`, `04-long-commands/tokio/scan_cmd_ms`, `04-long-commands/tokio/scan_probes_stalled`, `04-long-commands/tokio/scan_reply`, `04-long-commands/tokio/scan_worst_ping_max_ms`, `04-long-commands/tokio/scan_worst_ping_ms`, `04-long-commands/uring/dbsize`, `04-long-commands/uring/del_cmd_ms`, `04-long-commands/uring/del_least_worst_ping_ms`, `04-long-commands/uring/del_probes_stalled`, `04-long-commands/uring/del_reply`, `04-long-commands/uring/del_worst_ping_max_ms`, `04-long-commands/uring/del_worst_ping_ms`, `04-long-commands/uring/keys_cmd_ms`, `04-long-commands/uring/keys_least_worst_ping_ms`, `04-long-commands/uring/keys_probes_stalled`, `04-long-commands/uring/keys_reply`, `04-long-commands/uring/keys_worst_ping_max_ms`, `04-long-commands/uring/keys_worst_ping_ms`, `04-long-commands/uring/scan_cmd_ms`, `04-long-commands/uring/scan_least_worst_ping_ms`, `04-long-commands/uring/scan_probes_stalled`, `04-long-commands/uring/scan_reply`, `04-long-commands/uring/scan_worst_ping_max_ms`, `04-long-commands/uring/scan_worst_ping_ms`, `04-long-commands/uring1/dbsize`, `04-long-commands/uring1/del_cmd_ms`, `04-long-commands/uring1/del_get_over_10ms`, `04-long-commands/uring1/del_get_p999_ms`, `04-long-commands/uring1/del_get_worst_ms`, `04-long-commands/uring1/del_multi_cmd_ms`, `04-long-commands/uring1/del_multi_get_over_10ms`, `04-long-commands/uring1/del_multi_get_p999_ms`, `04-long-commands/uring1/del_multi_get_worst_ms`, `04-long-commands/uring1/del_multi_probes_stalled`, `04-long-commands/uring1/del_multi_reply`, `04-long-commands/uring1/del_multi_set_over_10ms`, `04-long-commands/uring1/del_multi_set_p999_ms`, `04-long-commands/uring1/del_multi_set_worst_ms`, `04-long-commands/uring1/del_multi_worst_ping_max_ms`, `04-long-commands/uring1/del_multi_worst_ping_ms`, `04-long-commands/uring1/del_probes_stalled`, `04-long-commands/uring1/del_reply`, `04-long-commands/uring1/del_set_over_10ms`, `04-long-commands/uring1/del_set_p999_ms`, `04-long-commands/uring1/del_set_worst_ms`, `04-long-commands/uring1/del_worst_ping_max_ms`, `04-long-commands/uring1/del_worst_ping_ms`, `04-long-commands/uring1/hgetall_cmd_ms`, `04-long-commands/uring1/hgetall_get_over_10ms`, `04-long-commands/uring1/hgetall_get_p999_ms`, `04-long-commands/uring1/hgetall_get_worst_ms`, `04-long-commands/uring1/hgetall_probes_stalled`, `04-long-commands/uring1/hgetall_reply`, `04-long-commands/uring1/hgetall_set_over_10ms`, `04-long-commands/uring1/hgetall_set_p999_ms`, `04-long-commands/uring1/hgetall_set_worst_ms`, `04-long-commands/uring1/hgetall_worst_ping_max_ms`, `04-long-commands/uring1/hgetall_worst_ping_ms`, `04-long-commands/uring1/keys_cmd_ms`, `04-long-commands/uring1/keys_get_over_10ms`, `04-long-commands/uring1/keys_get_p999_ms`, `04-long-commands/uring1/keys_get_worst_ms`, `04-long-commands/uring1/keys_probes_stalled`, `04-long-commands/uring1/keys_reply`, `04-long-commands/uring1/keys_set_over_10ms`, `04-long-commands/uring1/keys_set_p999_ms`, `04-long-commands/uring1/keys_set_worst_ms`, `04-long-commands/uring1/keys_worst_ping_max_ms`, `04-long-commands/uring1/keys_worst_ping_ms`, `04-long-commands/uring1/scan_cmd_ms`, `04-long-commands/uring1/scan_get_over_10ms`, `04-long-commands/uring1/scan_get_p999_ms`, `04-long-commands/uring1/scan_get_worst_ms`, `04-long-commands/uring1/scan_probes_stalled`, `04-long-commands/uring1/scan_reply`, `04-long-commands/uring1/scan_set_over_10ms`, `04-long-commands/uring1/scan_set_p999_ms`, `04-long-commands/uring1/scan_set_worst_ms`, `04-long-commands/uring1/scan_worst_ping_max_ms`, `04-long-commands/uring1/scan_worst_ping_ms`, `18-mastodon-feed-fanout/default/bytes_per_member`, `18-mastodon-feed-fanout/default/feeds`, `18-mastodon-feed-fanout/default/ops_c200`, `18-mastodon-feed-fanout/default/ops_c500`, `18-mastodon-feed-fanout/default/ops_paced`, `18-mastodon-feed-fanout/default/p99_ms_c200`, `18-mastodon-feed-fanout/default/p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_c200`, `18-mastodon-feed-fanout/default/read_p50_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_paced`, `18-mastodon-feed-fanout/default/read_p99_ms_c200`, `18-mastodon-feed-fanout/default/read_p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p99_ms_paced`, `18-mastodon-feed-fanout/default/used_memory_mib`, `19-hash-memory/plain/bytes_per_field_10`, `19-hash-memory/plain/bytes_per_field_100`, `19-hash-memory/plain/bytes_per_field_1000`, `19-hash-memory/plain/bytes_per_field_100000`, `19-hash-memory/plain/bytes_per_field_3000000`, `19-hash-memory/plain/bytes_per_field_3211264`, `19-hash-memory/plain/bytes_per_field_3211265`, `19-hash-memory/plain/encoding_10`, `19-hash-memory/plain/encoding_100`, `19-hash-memory/plain/encoding_1000`, `19-hash-memory/plain/encoding_100000`, `19-hash-memory/plain/encoding_3000000`, `19-hash-memory/plain/encoding_3211264`, `19-hash-memory/plain/encoding_3211265`, `19-hash-memory/plain/load_100000_s`, `19-hash-memory/plain/load_1000_s`, `19-hash-memory/plain/load_100_s`, `19-hash-memory/plain/load_10_s`, `19-hash-memory/plain/load_3000000_s`, `19-hash-memory/plain/load_3211264_s`, `19-hash-memory/plain/load_3211265_s`, `19-hash-memory/small-table/encoding_small_table`, `19-hash-memory/small-table/load_small_table_s`, `19-hash-memory/small-table/memory_usage_small_table`, `19-hash-memory/small-table/rss_per_key_small_table`, `19-hash-memory/small-table/used_per_key_small_table`, `19-hash-memory/ttl/bytes_per_field_10`, `19-hash-memory/ttl/bytes_per_field_100`, `19-hash-memory/ttl/bytes_per_field_1000`, `19-hash-memory/ttl/bytes_per_field_100000`, `19-hash-memory/ttl/bytes_per_field_3000000`, `19-hash-memory/ttl/bytes_per_field_3211264`, `19-hash-memory/ttl/bytes_per_field_3211265`, `19-hash-memory/ttl/encoding_10`, `19-hash-memory/ttl/encoding_100`, `19-hash-memory/ttl/encoding_1000`, `19-hash-memory/ttl/encoding_100000`, `19-hash-memory/ttl/encoding_3000000`, `19-hash-memory/ttl/encoding_3211264`, `19-hash-memory/ttl/encoding_3211265`, `19-hash-memory/ttl/load_100000_s`, `19-hash-memory/ttl/load_1000_s`, `19-hash-memory/ttl/load_100_s`, `19-hash-memory/ttl/load_10_s`, `19-hash-memory/ttl/load_3000000_s`, `19-hash-memory/ttl/load_3211264_s`, `19-hash-memory/ttl/load_3211265_s`, `20-envoy-ratelimit/default/keys_without_ttl`, `20-envoy-ratelimit/default/ops_c200`, `20-envoy-ratelimit/default/ops_c500`, `20-envoy-ratelimit/default/p99_ms_c200`, `20-envoy-ratelimit/default/p99_ms_c500`, `26-vector-sets-ann/glove100_100k/bytes_per_vector`, `26-vector-sets-ann/glove100_100k/ef`, `26-vector-sets-ann/glove100_100k/recall_at_10`, `26-vector-sets-ann/glove100_100k/rss_per_vector`, `26-vector-sets-ann/glove100_100k/vadd_per_s`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c1`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c100`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c16`, `26-vector-sets-ann/glove100_100k/vsim_qps_c1`, `26-vector-sets-ann/glove100_100k/vsim_qps_c100`, `26-vector-sets-ann/glove100_100k/vsim_qps_c16`, `26-vector-sets-ann/laion768_100k/bytes_per_vector`, `26-vector-sets-ann/laion768_100k/ef`, `26-vector-sets-ann/laion768_100k/recall_at_10`, `26-vector-sets-ann/laion768_100k/rss_per_vector`, `26-vector-sets-ann/laion768_100k/vadd_per_s`, `26-vector-sets-ann/laion768_100k/vsim_p99_ms_c1`, `26-vector-sets-ann/laion768_100k/vsim_p99_ms_c100`, `26-vector-sets-ann/laion768_100k/vsim_p99_ms_c16`, `26-vector-sets-ann/laion768_100k/vsim_qps_c1`, `26-vector-sets-ann/laion768_100k/vsim_qps_c100`, `26-vector-sets-ann/laion768_100k/vsim_qps_c16`, `31-zset-memory/float/bytes_per_member_10`, `31-zset-memory/float/bytes_per_member_100`, `31-zset-memory/float/bytes_per_member_1000`, `31-zset-memory/float/bytes_per_member_100000`, `31-zset-memory/float/bytes_per_member_128`, `31-zset-memory/float/bytes_per_member_129`, `31-zset-memory/float/bytes_per_member_3000000`, `31-zset-memory/float/encoding_10`, `31-zset-memory/float/encoding_100`, `31-zset-memory/float/encoding_1000`, `31-zset-memory/float/encoding_100000`, `31-zset-memory/float/encoding_128`, `31-zset-memory/float/encoding_129`, `31-zset-memory/float/encoding_3000000`, `31-zset-memory/float/load_100000_s`, `31-zset-memory/float/load_1000_s`, `31-zset-memory/float/load_100_s`, `31-zset-memory/float/load_10_s`, `31-zset-memory/float/load_128_s`, `31-zset-memory/float/load_129_s`, `31-zset-memory/float/load_3000000_s`, `31-zset-memory/int/bytes_per_member_10`, `31-zset-memory/int/bytes_per_member_100`, `31-zset-memory/int/bytes_per_member_1000`, `31-zset-memory/int/bytes_per_member_100000`, `31-zset-memory/int/bytes_per_member_128`, `31-zset-memory/int/bytes_per_member_129`, `31-zset-memory/int/bytes_per_member_3000000`, `31-zset-memory/int/encoding_10`, `31-zset-memory/int/encoding_100`, `31-zset-memory/int/encoding_1000`, `31-zset-memory/int/encoding_100000`, `31-zset-memory/int/encoding_128`, `31-zset-memory/int/encoding_129`, `31-zset-memory/int/encoding_3000000`, `31-zset-memory/int/load_100000_s`, `31-zset-memory/int/load_1000_s`, `31-zset-memory/int/load_100_s`, `31-zset-memory/int/load_10_s`, `31-zset-memory/int/load_128_s`, `31-zset-memory/int/load_129_s`, `31-zset-memory/int/load_3000000_s`, `34-kong-ratelimit/default/eval_plain_keys_without_ttl`, `34-kong-ratelimit/default/eval_plain_ops_c200`, `34-kong-ratelimit/default/eval_plain_ops_c500`, `34-kong-ratelimit/default/eval_plain_p99_ms_c200`, `34-kong-ratelimit/default/eval_plain_p99_ms_c500`, `34-kong-ratelimit/default/eval_tag_keys_without_ttl`, `34-kong-ratelimit/default/eval_tag_ops_c200`, `34-kong-ratelimit/default/eval_tag_ops_c500`, `34-kong-ratelimit/default/eval_tag_p99_ms_c200`, `34-kong-ratelimit/default/eval_tag_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_plain_ops_c200`, `34-kong-ratelimit/default/evalsha_plain_ops_c500`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_tag_ops_c200`, `34-kong-ratelimit/default/evalsha_tag_ops_c500`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c500`, `34-kong-ratelimit/serial/eval_plain_keys_without_ttl`, `34-kong-ratelimit/serial/eval_plain_ops_c200`, `34-kong-ratelimit/serial/eval_plain_ops_c500`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c200`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c500`, `34-kong-ratelimit/serial/eval_tag_keys_without_ttl`, `34-kong-ratelimit/serial/eval_tag_ops_c200`, `34-kong-ratelimit/serial/eval_tag_ops_c500`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c200`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_plain_ops_c200`, `34-kong-ratelimit/serial/evalsha_plain_ops_c500`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_tag_ops_c200`, `34-kong-ratelimit/serial/evalsha_tag_ops_c500`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c500`, `36-litellm-ratelimit/default/keys_without_ttl`, `36-litellm-ratelimit/default/parallel_key_team_ops_c200`, `36-litellm-ratelimit/default/parallel_key_team_ops_c500`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/request_mix_ops_c200`, `36-litellm-ratelimit/default/request_mix_ops_c500`, `36-litellm-ratelimit/default/request_mix_p99_ms_c200`, `36-litellm-ratelimit/default/request_mix_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_ops_c200`, `36-litellm-ratelimit/default/rpm_key_ops_c500`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_team_ops_c200`, `36-litellm-ratelimit/default/rpm_key_team_ops_c500`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/tpm_key_team_ops_c200`, `36-litellm-ratelimit/default/tpm_key_team_ops_c500`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c500`, `38-centrifuge-history/default/list_add_many_per_s`, `38-centrifuge-history/default/list_add_one_per_s`, `38-centrifuge-history/default/list_read_many_per_s`, `38-centrifuge-history/default/list_read_one_per_s`, `38-centrifuge-history/default/stream_add_many_per_s`, `38-centrifuge-history/default/stream_add_one_per_s`, `38-centrifuge-history/default/xrange_many_per_s`, `38-centrifuge-history/default/xrange_one_per_s`, `38-centrifuge-history/default/xrevrange_many_per_s`, `38-centrifuge-history/default/xrevrange_one_per_s`, `38-centrifuge-history/threads4/list_add_many_per_s`, `38-centrifuge-history/threads4/list_add_one_per_s`, `38-centrifuge-history/threads4/list_read_many_per_s`, `38-centrifuge-history/threads4/list_read_one_per_s`, `38-centrifuge-history/threads4/stream_add_many_per_s`, `38-centrifuge-history/threads4/stream_add_one_per_s`, `38-centrifuge-history/threads4/xrange_many_per_s`, `38-centrifuge-history/threads4/xrange_one_per_s`, `38-centrifuge-history/threads4/xrevrange_many_per_s`, `38-centrifuge-history/threads4/xrevrange_one_per_s`, `39-bgsave-strings/mixed/bgsave_ok`, `39-bgsave-strings/mixed/bgsave_s`, `39-bgsave-strings/mixed/fits_1_5gib`, `39-bgsave-strings/mixed/idle_mib`, `39-bgsave-strings/mixed/peak_mib`, `39-bgsave-strings/mixed/peak_x_idle`, `39-bgsave-strings/mixed/writes`, `39-bgsave-strings/small64/bgsave_ok`, `39-bgsave-strings/small64/bgsave_s`, `39-bgsave-strings/small64/fits_1_5gib`, `39-bgsave-strings/small64/idle_mib`, `39-bgsave-strings/small64/peak_mib`, `39-bgsave-strings/small64/peak_x_idle`, `39-bgsave-strings/small64/writes`, `40-wp-object-cache/d2048/bytes_per_key`, `40-wp-object-cache/d2048/get_p50_ms`, `40-wp-object-cache/d2048/get_p99_ms`, `40-wp-object-cache/d2048/get_rps`, `40-wp-object-cache/d2048/keys`, `40-wp-object-cache/d2048/rss_mib`, `40-wp-object-cache/d2048/set_p50_ms`, `40-wp-object-cache/d2048/set_p99_ms`, `40-wp-object-cache/d2048/set_rps`, `40-wp-object-cache/d2048/used_memory_mib`, `40-wp-object-cache/d512/bytes_per_key`, `40-wp-object-cache/d512/get_p50_ms`, `40-wp-object-cache/d512/get_p99_ms`, `40-wp-object-cache/d512/get_rps`, `40-wp-object-cache/d512/keys`, `40-wp-object-cache/d512/rss_mib`, `40-wp-object-cache/d512/set_p50_ms`, `40-wp-object-cache/d512/set_p99_ms`, `40-wp-object-cache/d512/set_rps`, `40-wp-object-cache/d512/used_memory_mib`, `41-ft-hnsw-vs-redis/d384/build_docs_per_s`, `41-ft-hnsw-vs-redis/d384/narrow_default_qps`, `41-ft-hnsw-vs-redis/d384/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_default_qps`, `41-ft-hnsw-vs-redis/d384/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef100_qps`, `41-ft-hnsw-vs-redis/d384/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef200_qps`, `41-ft-hnsw-vs-redis/d384/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef50_qps`, `41-ft-hnsw-vs-redis/d384/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d384/peak_rss_mib`, `41-ft-hnsw-vs-redis/d384/wide_default_qps`, `41-ft-hnsw-vs-redis/d384/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/build_docs_per_s`, `41-ft-hnsw-vs-redis/d64/knn_max_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/knn_p99_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/narrow_default_qps`, `41-ft-hnsw-vs-redis/d64/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_default_qps`, `41-ft-hnsw-vs-redis/d64/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef100_qps`, `41-ft-hnsw-vs-redis/d64/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef200_qps`, `41-ft-hnsw-vs-redis/d64/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef50_qps`, `41-ft-hnsw-vs-redis/d64/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/peak_rss_mib`, `41-ft-hnsw-vs-redis/d64/wide_default_qps`, `41-ft-hnsw-vs-redis/d64/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef50_recall_at_10`, `42-alone-scripts-mix/default/appwrite_ops_c200`, `42-alone-scripts-mix/default/appwrite_ops_c500`, `42-alone-scripts-mix/default/appwrite_p50_ms_c200`, `42-alone-scripts-mix/default/appwrite_p50_ms_c500`, `42-alone-scripts-mix/default/appwrite_p999_ms_c200`, `42-alone-scripts-mix/default/appwrite_p999_ms_c500`, `42-alone-scripts-mix/default/appwrite_p99_ms_c200`, `42-alone-scripts-mix/default/appwrite_p99_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_ops_c200`, `42-alone-scripts-mix/default/appwrite_tag_ops_c500`, `42-alone-scripts-mix/default/appwrite_tag_p50_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p50_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_p999_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p999_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_p99_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p99_ms_c500`, `42-alone-scripts-mix/default/cad_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/cad_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/cad_ops_c200`, `42-alone-scripts-mix/default/cad_ops_c500`, `42-alone-scripts-mix/default/cad_p50_ms_c200`, `42-alone-scripts-mix/default/cad_p50_ms_c500`, `42-alone-scripts-mix/default/cad_p999_ms_c200`, `42-alone-scripts-mix/default/cad_p999_ms_c500`, `42-alone-scripts-mix/default/cad_p99_ms_c200`, `42-alone-scripts-mix/default/cad_p99_ms_c500`, `42-alone-scripts-mix/default/cad_tag_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/cad_tag_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/cad_tag_ops_c200`, `42-alone-scripts-mix/default/cad_tag_ops_c500`, `42-alone-scripts-mix/default/cad_tag_p50_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p50_ms_c500`, `42-alone-scripts-mix/default/cad_tag_p999_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p999_ms_c500`, `42-alone-scripts-mix/default/cad_tag_p99_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/nextcloud_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_ops_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_ops_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p50_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p50_ms_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p999_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p999_ms_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p99_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_ops_c200`, `42-alone-scripts-mix/default/nextcloud_ops_c500`, `42-alone-scripts-mix/default/nextcloud_p50_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p50_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p999_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p999_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p99_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p99_over_noscript_c200`, `42-alone-scripts-mix/default/nextcloud_p99_over_noscript_c500`, `42-alone-scripts-mix/default/superset_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/superset_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/superset_ops_c200`, `42-alone-scripts-mix/default/superset_ops_c500`, `42-alone-scripts-mix/default/superset_p50_ms_c200`, `42-alone-scripts-mix/default/superset_p50_ms_c500`, `42-alone-scripts-mix/default/superset_p999_ms_c200`, `42-alone-scripts-mix/default/superset_p999_ms_c500`, `42-alone-scripts-mix/default/superset_p99_ms_c200`, `42-alone-scripts-mix/default/superset_p99_ms_c500`, `43-slab-churn/b100-c10/load_rss_mib`, `43-slab-churn/b100-c10/load_used_mib`, `43-slab-churn/b100-c10/peak_rss_mib`, `43-slab-churn/b100-c10/peak_vs_off`, `43-slab-churn/b100-c10/peak_x_load`, `43-slab-churn/b100-c10/peak_x_load_off`, `43-slab-churn/b100-c10/settled_rss_mib`, `43-slab-churn/b100-c10/settled_used_mib`, `43-slab-churn/b100-c10/settled_x_load`, `43-slab-churn/b100-c20/load_rss_mib`, `43-slab-churn/b100-c20/load_used_mib`, `43-slab-churn/b100-c20/peak_rss_mib`, `43-slab-churn/b100-c20/peak_vs_off`, `43-slab-churn/b100-c20/peak_x_load`, `43-slab-churn/b100-c20/peak_x_load_off`, `43-slab-churn/b100-c20/settled_rss_mib`, `43-slab-churn/b100-c20/settled_used_mib`, `43-slab-churn/b100-c20/settled_x_load`, `43-slab-churn/kb1-c10/load_rss_mib`, `43-slab-churn/kb1-c10/load_used_mib`, `43-slab-churn/kb1-c10/peak_rss_mib`, `43-slab-churn/kb1-c10/peak_vs_off`, `43-slab-churn/kb1-c10/peak_x_load`, `43-slab-churn/kb1-c10/peak_x_load_off`, `43-slab-churn/kb1-c10/settled_rss_mib`, `43-slab-churn/kb1-c10/settled_used_mib`, `43-slab-churn/kb1-c10/settled_x_load`, `43-slab-churn/kb1-c20/load_rss_mib`, `43-slab-churn/kb1-c20/load_used_mib`, `43-slab-churn/kb1-c20/peak_rss_mib`, `43-slab-churn/kb1-c20/peak_vs_off`, `43-slab-churn/kb1-c20/peak_x_load`, `43-slab-churn/kb1-c20/peak_x_load_off`, `43-slab-churn/kb1-c20/settled_rss_mib`, `43-slab-churn/kb1-c20/settled_used_mib`, `43-slab-churn/kb1-c20/settled_x_load`, `43-slab-churn/mixed-c10/load_rss_mib`, `43-slab-churn/mixed-c10/load_used_mib`, `43-slab-churn/mixed-c10/peak_rss_mib`, `43-slab-churn/mixed-c10/peak_x_load`, `43-slab-churn/mixed-c10/settled_rss_mib`, `43-slab-churn/mixed-c10/settled_used_mib`, `43-slab-churn/mixed-c10/settled_x_load`, `43-slab-churn/mixed-c20/load_rss_mib`, `43-slab-churn/mixed-c20/load_used_mib`, `43-slab-churn/mixed-c20/peak_rss_mib`, `43-slab-churn/mixed-c20/peak_x_load`, `43-slab-churn/mixed-c20/settled_rss_mib`, `43-slab-churn/mixed-c20/settled_used_mib`, `43-slab-churn/mixed-c20/settled_x_load`, `43-slab-churn/pass-latency/get_ops_per_s_pass`, `43-slab-churn/pass-latency/get_p999_ms`, `43-slab-churn/pass-latency/get_p99_excess_ms`, `43-slab-churn/pass-latency/get_p99_idle_ms`, `43-slab-churn/pass-latency/get_p99_ms`, `43-slab-churn/pass-latency/get_p99_pass_over_idle`, `43-slab-churn/pass-latency/pass_s`, `43-slab-churn/pass-latency/set_ops_per_s_pass`, `43-slab-churn/pass-latency/set_p999_ms`, `43-slab-churn/pass-latency/set_p99_excess_ms`, `43-slab-churn/pass-latency/set_p99_idle_ms`, `43-slab-churn/pass-latency/set_p99_ms`, `43-slab-churn/pass-latency/set_p99_pass_over_idle`, `43-slab-churn/snapshot/bgsave_rss_mib`, `43-slab-churn/snapshot/final_rss_mib`, `43-slab-churn/snapshot/final_used_mib`, `43-slab-churn/snapshot/final_x_used`, `43-slab-churn/snapshot/load_rss_mib`, `43-slab-churn/snapshot/peak_rss_mib`, `43-slab-churn/snapshot/rewrite_rss_mib`, `44-vector-sets-hnsw/glove100_100k/bytes_per_vector`, `44-vector-sets-hnsw/glove100_100k/graph_ready_s`, `44-vector-sets-hnsw/glove100_100k/recall_at_10`, `44-vector-sets-hnsw/glove100_100k/vadd_per_s`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c8`, `44-vector-sets-hnsw/laion768_100k/bytes_per_vector`, `44-vector-sets-hnsw/laion768_100k/graph_ready_s`, `44-vector-sets-hnsw/laion768_100k/recall_at_10`, `44-vector-sets-hnsw/laion768_100k/vadd_per_s`, `44-vector-sets-hnsw/laion768_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/laion768_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/laion768_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/laion768_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/laion768_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/laion768_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/laion768_100k/vsim_qps_c1`, `44-vector-sets-hnsw/laion768_100k/vsim_qps_c50`, `44-vector-sets-hnsw/laion768_100k/vsim_qps_c8`, `44-vector-sets-hnsw/laion768_100k_noquant/bytes_per_vector`, `44-vector-sets-hnsw/laion768_100k_noquant/graph_ready_s`, `44-vector-sets-hnsw/laion768_100k_noquant/recall_at_10`, `44-vector-sets-hnsw/laion768_100k_noquant/vadd_per_s`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_p50_ms_c1`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_p50_ms_c50`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_p50_ms_c8`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_p99_ms_c1`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_p99_ms_c50`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_p99_ms_c8`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_qps_c1`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_qps_c50`, `44-vector-sets-hnsw/laion768_100k_noquant/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k/recall_at_10`, `44-vector-sets-hnsw/sift128_100k/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k_default/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k_default/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k_default/recall_at_10`, `44-vector-sets-hnsw/sift128_100k_default/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k_noquant/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k_noquant/recall_at_10`, `44-vector-sets-hnsw/sift128_100k_noquant/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_10k/bytes_per_vector`, `44-vector-sets-hnsw/sift128_10k/graph_ready_s`, `44-vector-sets-hnsw/sift128_10k/recall_at_10`, `44-vector-sets-hnsw/sift128_10k/vadd_per_s`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_1m/bytes_per_vector`, `44-vector-sets-hnsw/sift128_1m/graph_ready_s`, `44-vector-sets-hnsw/sift128_1m/recall_at_10`, `44-vector-sets-hnsw/sift128_1m/vadd_per_s`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c8`, `46-values-near-slab-limits/near-2k/cpu_step_2016_2028`, `46-values-near-slab-limits/near-2k/cpu_us_1900`, `46-values-near-slab-limits/near-2k/cpu_us_2000`, `46-values-near-slab-limits/near-2k/cpu_us_2016`, `46-values-near-slab-limits/near-2k/cpu_us_2028`, `46-values-near-slab-limits/near-2k/cpu_us_2100`, `46-values-near-slab-limits/near-2k/cpu_us_2200`, `46-values-near-slab-limits/near-2k/rss_b_1900`, `46-values-near-slab-limits/near-2k/rss_b_2000`, `46-values-near-slab-limits/near-2k/rss_b_2016`, `46-values-near-slab-limits/near-2k/rss_b_2028`, `46-values-near-slab-limits/near-2k/rss_b_2100`, `46-values-near-slab-limits/near-2k/rss_b_2200`, `46-values-near-slab-limits/near-2k/set_kops_1900`, `46-values-near-slab-limits/near-2k/set_kops_2000`, `46-values-near-slab-limits/near-2k/set_kops_2016`, `46-values-near-slab-limits/near-2k/set_kops_2028`, `46-values-near-slab-limits/near-2k/set_kops_2100`, `46-values-near-slab-limits/near-2k/set_kops_2200`, `46-values-near-slab-limits/near-2k/step_2016_2028`, `46-values-near-slab-limits/near-2k/used_b_1900`, `46-values-near-slab-limits/near-2k/used_b_2000`, `46-values-near-slab-limits/near-2k/used_b_2016`, `46-values-near-slab-limits/near-2k/used_b_2028`, `46-values-near-slab-limits/near-2k/used_b_2100`, `46-values-near-slab-limits/near-2k/used_b_2200`, `46-values-near-slab-limits/near-2k/worst_overhead_pct`, `46-values-near-slab-limits/near-4k/cpu_step_4048_4056`, `46-values-near-slab-limits/near-4k/cpu_step_4064_4072`, `46-values-near-slab-limits/near-4k/cpu_step_4088_4100`, `46-values-near-slab-limits/near-4k/cpu_us_3500`, `46-values-near-slab-limits/near-4k/cpu_us_3600`, `46-values-near-slab-limits/near-4k/cpu_us_3700`, `46-values-near-slab-limits/near-4k/cpu_us_3800`, `46-values-near-slab-limits/near-4k/cpu_us_3900`, `46-values-near-slab-limits/near-4k/cpu_us_4000`, `46-values-near-slab-limits/near-4k/cpu_us_4048`, `46-values-near-slab-limits/near-4k/cpu_us_4056`, `46-values-near-slab-limits/near-4k/cpu_us_4064`, `46-values-near-slab-limits/near-4k/cpu_us_4072`, `46-values-near-slab-limits/near-4k/cpu_us_4088`, `46-values-near-slab-limits/near-4k/cpu_us_4100`, `46-values-near-slab-limits/near-4k/cpu_us_4200`, `46-values-near-slab-limits/near-4k/cpu_us_4300`, `46-values-near-slab-limits/near-4k/cpu_us_4400`, `46-values-near-slab-limits/near-4k/cpu_us_4500`, `46-values-near-slab-limits/near-4k/rss_b_3500`, `46-values-near-slab-limits/near-4k/rss_b_3600`, `46-values-near-slab-limits/near-4k/rss_b_3700`, `46-values-near-slab-limits/near-4k/rss_b_3800`, `46-values-near-slab-limits/near-4k/rss_b_3900`, `46-values-near-slab-limits/near-4k/rss_b_4000`, `46-values-near-slab-limits/near-4k/rss_b_4048`, `46-values-near-slab-limits/near-4k/rss_b_4056`, `46-values-near-slab-limits/near-4k/rss_b_4064`, `46-values-near-slab-limits/near-4k/rss_b_4072`, `46-values-near-slab-limits/near-4k/rss_b_4088`, `46-values-near-slab-limits/near-4k/rss_b_4100`, `46-values-near-slab-limits/near-4k/rss_b_4200`, `46-values-near-slab-limits/near-4k/rss_b_4300`, `46-values-near-slab-limits/near-4k/rss_b_4400`, `46-values-near-slab-limits/near-4k/rss_b_4500`, `46-values-near-slab-limits/near-4k/set_kops_3500`, `46-values-near-slab-limits/near-4k/set_kops_3600`, `46-values-near-slab-limits/near-4k/set_kops_3700`, `46-values-near-slab-limits/near-4k/set_kops_3800`, `46-values-near-slab-limits/near-4k/set_kops_3900`, `46-values-near-slab-limits/near-4k/set_kops_4000`, `46-values-near-slab-limits/near-4k/set_kops_4048`, `46-values-near-slab-limits/near-4k/set_kops_4056`, `46-values-near-slab-limits/near-4k/set_kops_4064`, `46-values-near-slab-limits/near-4k/set_kops_4072`, `46-values-near-slab-limits/near-4k/set_kops_4088`, `46-values-near-slab-limits/near-4k/set_kops_4100`, `46-values-near-slab-limits/near-4k/set_kops_4200`, `46-values-near-slab-limits/near-4k/set_kops_4300`, `46-values-near-slab-limits/near-4k/set_kops_4400`, `46-values-near-slab-limits/near-4k/set_kops_4500`, `46-values-near-slab-limits/near-4k/step_4048_4056`, `46-values-near-slab-limits/near-4k/step_4064_4072`, `46-values-near-slab-limits/near-4k/step_4088_4100`, `46-values-near-slab-limits/near-4k/used_b_3500`, `46-values-near-slab-limits/near-4k/used_b_3600`, `46-values-near-slab-limits/near-4k/used_b_3700`, `46-values-near-slab-limits/near-4k/used_b_3800`, `46-values-near-slab-limits/near-4k/used_b_3900`, `46-values-near-slab-limits/near-4k/used_b_4000`, `46-values-near-slab-limits/near-4k/used_b_4048`, `46-values-near-slab-limits/near-4k/used_b_4056`, `46-values-near-slab-limits/near-4k/used_b_4064`, `46-values-near-slab-limits/near-4k/used_b_4072`, `46-values-near-slab-limits/near-4k/used_b_4088`, `46-values-near-slab-limits/near-4k/used_b_4100`, `46-values-near-slab-limits/near-4k/used_b_4200`, `46-values-near-slab-limits/near-4k/used_b_4300`, `46-values-near-slab-limits/near-4k/used_b_4400`, `46-values-near-slab-limits/near-4k/used_b_4500`, `46-values-near-slab-limits/near-4k/worst_overhead_pct`, `46-values-near-slab-limits/near-max/cpu_step_26192_26208`, `46-values-near-slab-limits/near-max/cpu_us_24000`, `46-values-near-slab-limits/near-max/cpu_us_25000`, `46-values-near-slab-limits/near-max/cpu_us_26000`, `46-values-near-slab-limits/near-max/cpu_us_26192`, `46-values-near-slab-limits/near-max/cpu_us_26208`, `46-values-near-slab-limits/near-max/cpu_us_27000`, `46-values-near-slab-limits/near-max/cpu_us_28000`, `46-values-near-slab-limits/near-max/rss_b_24000`, `46-values-near-slab-limits/near-max/rss_b_25000`, `46-values-near-slab-limits/near-max/rss_b_26000`, `46-values-near-slab-limits/near-max/rss_b_26192`, `46-values-near-slab-limits/near-max/rss_b_26208`, `46-values-near-slab-limits/near-max/rss_b_27000`, `46-values-near-slab-limits/near-max/rss_b_28000`, `46-values-near-slab-limits/near-max/set_kops_24000`, `46-values-near-slab-limits/near-max/set_kops_25000`, `46-values-near-slab-limits/near-max/set_kops_26000`, `46-values-near-slab-limits/near-max/set_kops_26192`, `46-values-near-slab-limits/near-max/set_kops_26208`, `46-values-near-slab-limits/near-max/set_kops_27000`, `46-values-near-slab-limits/near-max/set_kops_28000`, `46-values-near-slab-limits/near-max/step_26192_26208`, `46-values-near-slab-limits/near-max/used_b_24000`, `46-values-near-slab-limits/near-max/used_b_25000`, `46-values-near-slab-limits/near-max/used_b_26000`, `46-values-near-slab-limits/near-max/used_b_26192`, `46-values-near-slab-limits/near-max/used_b_26208`, `46-values-near-slab-limits/near-max/used_b_27000`, `46-values-near-slab-limits/near-max/used_b_28000`, `46-values-near-slab-limits/near-max/worst_overhead_pct`, `49-request-response/tokio4/c16_client_cpus`, `49-request-response/tokio4/c16_ops_per_s`, `49-request-response/tokio4/c16_p50_us`, `49-request-response/tokio4/c16_p99_us`, `49-request-response/tokio4/c16_server_cpus`, `49-request-response/tokio4/c1_client_cpus`, `49-request-response/tokio4/c1_ops_per_s`, `49-request-response/tokio4/c1_p50_us`, `49-request-response/tokio4/c1_p99_us`, `49-request-response/tokio4/c1_server_cpus`, `49-request-response/tokio4/c48_client_cpus`, `49-request-response/tokio4/c48_ops_per_s`, `49-request-response/tokio4/c48_p50_us`, `49-request-response/tokio4/c48_p99_us`, `49-request-response/tokio4/c48_server_cpus`, `49-request-response/tokio4/c4_client_cpus`, `49-request-response/tokio4/c4_ops_per_s`, `49-request-response/tokio4/c4_p50_us`, `49-request-response/tokio4/c4_p99_us`, `49-request-response/tokio4/c4_server_cpus`, `49-request-response/tokio4/c500_client_cpus`, `49-request-response/tokio4/c500_ops_per_s`, `49-request-response/tokio4/c500_p50_us`, `49-request-response/tokio4/c500_p99_us`, `49-request-response/tokio4/c500_server_cpus`, `49-request-response/tokio8/c16_client_cpus`, `49-request-response/tokio8/c16_ops_per_s`, `49-request-response/tokio8/c16_p50_us`, `49-request-response/tokio8/c16_p99_us`, `49-request-response/tokio8/c16_server_cpus`, `49-request-response/tokio8/c1_client_cpus`, `49-request-response/tokio8/c1_ops_per_s`, `49-request-response/tokio8/c1_p50_us`, `49-request-response/tokio8/c1_p99_us`, `49-request-response/tokio8/c1_server_cpus`, `49-request-response/tokio8/c48_client_cpus`, `49-request-response/tokio8/c48_ops_per_s`, `49-request-response/tokio8/c48_p50_us`, `49-request-response/tokio8/c48_p99_us`, `49-request-response/tokio8/c48_server_cpus`, `49-request-response/tokio8/c4_client_cpus`, `49-request-response/tokio8/c4_ops_per_s`, `49-request-response/tokio8/c4_p50_us`, `49-request-response/tokio8/c4_p99_us`, `49-request-response/tokio8/c4_server_cpus`, `49-request-response/tokio8/c500_client_cpus`, `49-request-response/tokio8/c500_ops_per_s`, `49-request-response/tokio8/c500_p50_us`, `49-request-response/tokio8/c500_p99_us`, `49-request-response/tokio8/c500_server_cpus`, `49-request-response/uring4/c16_client_cpus`, `49-request-response/uring4/c16_ops_per_s`, `49-request-response/uring4/c16_p50_us`, `49-request-response/uring4/c16_p99_us`, `49-request-response/uring4/c16_server_cpus`, `49-request-response/uring4/c1_client_cpus`, `49-request-response/uring4/c1_ops_per_s`, `49-request-response/uring4/c1_p50_us`, `49-request-response/uring4/c1_p99_us`, `49-request-response/uring4/c1_server_cpus`, `49-request-response/uring4/c48_client_cpus`, `49-request-response/uring4/c48_ops_per_s`, `49-request-response/uring4/c48_p50_us`, `49-request-response/uring4/c48_p99_us`, `49-request-response/uring4/c48_server_cpus`, `49-request-response/uring4/c4_client_cpus`, `49-request-response/uring4/c4_ops_per_s`, `49-request-response/uring4/c4_p50_us`, `49-request-response/uring4/c4_p99_us`, `49-request-response/uring4/c4_server_cpus`, `49-request-response/uring4/c500_client_cpus`, `49-request-response/uring4/c500_ops_per_s`, `49-request-response/uring4/c500_p50_us`, `49-request-response/uring4/c500_p99_us`, `49-request-response/uring4/c500_server_cpus`, `50-keys-wildcard/uring4/get_max_scan_ms`, `50-keys-wildcard/uring4/get_ops_noscan`, `50-keys-wildcard/uring4/get_ops_scan`, `50-keys-wildcard/uring4/get_p999_noscan_ms`, `50-keys-wildcard/uring4/get_p999_scan_ms`, `50-keys-wildcard/uring4/get_p99_scan_ms`, `50-keys-wildcard/uring4/keys_ms`, `50-keys-wildcard/uring4/keys_scan_ms`, `51-filtered-flat-knn/flat1536/big_c64_lookups_per_s`, `51-filtered-flat-knn/flat1536/big_c64_p99_ms`, `51-filtered-flat-knn/flat1536/big_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/big_c8_p99_ms`, `51-filtered-flat-knn/flat1536/load_docs_per_s`, `51-filtered-flat-knn/flat1536/none_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/none_c8_p99_ms`, `51-filtered-flat-knn/flat1536/small_c64_lookups_per_s`, `51-filtered-flat-knn/flat1536/small_c64_p99_ms`, `51-filtered-flat-knn/flat1536/small_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/small_c8_p99_ms`, `51-filtered-flat-knn/flat1536/used_memory_per_doc`, `51-filtered-flat-knn/flat1536/wrong_top5`, `54-yii2-mutex/uring4/eval_p50_us`, `54-yii2-mutex/uring4/eval_p99_us`, `54-yii2-mutex/uring4/ops_per_s`, `54-yii2-mutex/uring4/server_cpus`, `54-yii2-mutex/uring4/set_p50_us`, `54-yii2-mutex/uring4/set_p99_us`, `56-burst-between-commands/tokio/burst_cpu_us`, `56-burst-between-commands/tokio/burst_reads`, `56-burst-between-commands/tokio/slow_cpu_us`, `56-burst-between-commands/uring/burst_cpu_us`, `56-burst-between-commands/uring/burst_reads`, `56-burst-between-commands/uring/slow_cpu_us`

