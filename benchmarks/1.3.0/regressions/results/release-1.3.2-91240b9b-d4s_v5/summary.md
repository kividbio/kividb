# Regression suite: release-1.3.2-91240b9b-d4s_v5

Verdict: **ok**

1 row failed against the recorded value and was cleared beside the previous release: 16-random-sample/n10k/hrandfield_none_us

- WARN: candidate was built by rustc 1.100.1 and v1_2_2 by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2
- WARN: candidate_full was built by rustc 1.100.1 and v1_2_2_full by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2

- Machine: Standard_D4s_v5, 4 vCPU, Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz, kernel 7.0.0-1027-azure, glibc 2.39
- CPU: recorded on INTEL(R) XEON(R) PLATINUM 8573C / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz / Intel(R) Xeon(R) Platinum 8473C; now Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz
- calibration (indicative only): 111.0 ms for a fixed sha256 loop, 4 cores
- Client: Python 3.12.3, redis-py 5.2.1
- v1_2_2: `kividb 1.2.2`, sha256 `38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e`, rustc 1.100.0
- candidate: `kividb 1.3.2-rc1 (default build: no Lua, no TLS)`, sha256 `0c252478ccfaed65a49335dbc7ab28f5d8c258758ff4df414a40dd62a227374c`, rustc 1.100.1
- redis: `Redis server v=8.10.2 sha=00000000:1 malloc=jemalloc-5.3.0 bits=64 build=4860d5341bf538d6`, sha256 `679ef7b8569e12554ee4d4d91d99ad696298dd2caf385db896822de7f4405755`
- v1_2_2_full: `kividb 1.2.2`, sha256 `ac5e05fe1274fd1167780e512bc03aa103340f42525a2cef4a2a762e47317ad5`, rustc 1.100.0
- candidate_full: `kividb 1.3.2-rc1 (full build: Lua, TLS)`, sha256 `bd4d99e9178a7a4af6817b21b4da90581e61a8e5875a540b4713f588139e18f7`, rustc 1.100.1
- not run, need more CPUs than this machine's 4 (run them with --min-cpus-only on one that big): 04-long-commands (8), 18-mastodon-feed-fanout (8), 19-hash-memory (8), 20-envoy-ratelimit (8), 31-zset-memory (8), 34-kong-ratelimit (8), 36-litellm-ratelimit (8), 38-centrifuge-history (8), 39-bgsave-strings (8), 40-wp-object-cache (8), 41-ft-hnsw-vs-redis (8), 42-alone-scripts-mix (8), 43-slab-churn (8), 44-vector-sets-hnsw (8), 46-values-near-slab-limits (8), 49-request-response (8), 50-keys-wildcard (8), 51-filtered-flat-knn (8), 54-yii2-mutex (8), 56-burst-between-commands (8), 63-scripts-one-key (8), 64-ft-and-small-large (8)
- candidate commit: `91240b9bac72aabcd52448f01257c2dba92e87f4`
- date: 2026-12-29; FULL=1, SCALE=1
- run time: 01-scan-match 120s, 02-growth-ping 697s, 03-give-back 198s, 05-stream-memory 109s, 06-stream-consumers 27s, 07-save-ping 10s, 08-ft-info 58s, 09-vector-sets 189s, 10-redisvl 10s, 11-migrate-conns 3s, 12-search-fanout 4s, 13-cluster-reshard 523s, 14-sinter-big-small 361s, 15-brpop-many-keys 327s, 16-random-sample 71s, 17-set-memory 263s, 21-list-memory 244s, 22-scan-large-count 40s, 23-pubsub-pattern-fanout 139s, 24-snapshot-size 420s, 25-centrifuge-scripts-publish 363s, 26-vector-sets-ann 598s, 27-ratelimit-restarted 760s, 28-ft-hnsw 567s, 29-unpipelined-commands 964s, 30-script-call-cost 550s, 32-default-threads 680s, 33-ft-aggregate-groupby 146s, 35-tokio-pipelined-reads 117s, 37-zrandmember-by-count 136s, 45-json-embedding-memory 101s, 47-bgsave-collections 268s, 48-zset-rank-range 71s, 52-small-lists-memory 298s, 53-large-string-writes 20s, 55-idle-connection-memory 94s, 57-xinfo-stream-nodes 51s, 58-rss-per-key 148s, 59-zremrangebylex 28s, 60-instruction-counts 1123s, 61-eviction-soak 1365s, 62-probabilistic-types 384s

Host speed (this host vs the recorded one; 1.00 = same, below 1 = slower), from v1.2.2 measured in both sessions: global 0.99x over 365 metrics
- 01-scan-match/default: 1.07x (8 metrics)
- 02-growth-ping/ex17m: 1.02x (1 metrics, too few: the recording host's factor is used)
- 02-growth-ping/tokio: 1.01x (1 metrics, too few: the recording host's factor is used)
- 02-growth-ping/uring1: 1.03x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/churn: 1.01x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/hashdel: 1.00x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/hdel: 1.06x (1 metrics, too few: the recording host's factor is used)
- 05-stream-memory/one1m: 1.05x (1 metrics, too few: the recording host's factor is used)
- 05-stream-memory/shapes: 0.98x (6 metrics)
- 06-stream-consumers/pel: 0.92x (8 metrics)
- 07-save-ping/tokio1: 0.97x (1 metrics, too few: the recording host's factor is used)
- 08-ft-info/ftinfo: 0.99x (6 metrics)
- 09-vector-sets/bin_768_50k: 1.13x (2 metrics, too few: the recording host's factor is used)
- 09-vector-sets/f32_768_10k: 1.02x (3 metrics)
- 09-vector-sets/q8_768_10k: 1.02x (3 metrics)
- 09-vector-sets/q8_768_50k: 1.14x (2 metrics, too few: the recording host's factor is used)
- 11-migrate-conns/migrate: 0.91x (1 metrics, too few: the recording host's factor is used)
- 12-search-fanout/cluster3: 0.96x (1 metrics, too few: the recording host's factor is used)
- 13-cluster-reshard/reshard1000: 0.96x (2 metrics, too few: the recording host's factor is used)
- 14-sinter-big-small/default: 1.02x (14 metrics)
- 14-sinter-big-small/n20m: 1.04x (7 metrics)
- 14-sinter-big-small/sunion: 1.02x (1 metrics, too few: the recording host's factor is used)
- 16-random-sample/n100: 0.84x (12 metrics)
- 16-random-sample/n10k: 1.12x (12 metrics)
- 16-random-sample/n1m: 1.00x (12 metrics)
- 17-set-memory/ints: 1.18x (8 metrics)
- 17-set-memory/strings: 1.62x (8 metrics)
- 21-list-memory/packed: 1.00x (4 metrics)
- 21-list-memory/plain: 1.00x (4 metrics)
- 21-list-memory/short: 1.02x (4 metrics)
- 22-scan-large-count/t4: 1.06x (3 metrics)
- 23-pubsub-pattern-fanout/channel: 0.95x (2 metrics, too few: the recording host's factor is used)
- 23-pubsub-pattern-fanout/pattern: 0.97x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/coll-default: 1.01x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/coll-yes: 0.97x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/issue-default: 0.99x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/issue-yes: 1.01x (2 metrics, too few: the recording host's factor is used)
- 25-centrifuge-scripts-publish/publish: 0.93x (2 metrics, too few: the recording host's factor is used)
- 25-centrifuge-scripts-publish/scripts: 0.92x (2 metrics, too few: the recording host's factor is used)
- 26-vector-sets-ann/cohere768_100k: 0.96x (4 metrics)
- 26-vector-sets-ann/glove100_100k: 1.00x (4 metrics)
- 27-ratelimit-restarted/t2: 1.04x (5 metrics)
- 28-ft-hnsw/beside: 0.91x (2 metrics, too few: the recording host's factor is used)
- 28-ft-hnsw/pipeline: 0.97x (4 metrics)
- 28-ft-hnsw/pipeline-n3: 0.96x (4 metrics)
- 30-script-call-cost/scripts: 0.90x (12 metrics)
- 32-default-threads/shared: 1.00x (8 metrics)
- 33-ft-aggregate-groupby/docs2m: 0.99x (4 metrics)
- 35-tokio-pipelined-reads/tokio: 0.95x (3 metrics)
- 37-zrandmember-by-count/n100k: 0.98x (22 metrics)
- 37-zrandmember-by-count/n1k: 0.90x (22 metrics)
- 37-zrandmember-by-count/n1m: 0.84x (22 metrics)
- 45-json-embedding-memory/flat: 1.01x (1 metrics, too few: the recording host's factor is used)
- 45-json-embedding-memory/hnsw: 0.94x (1 metrics, too few: the recording host's factor is used)
- 45-json-embedding-memory/plain: 1.74x (1 metrics, too few: the recording host's factor is used)
- 48-zset-rank-range/n100k: 0.98x (15 metrics)
- 48-zset-rank-range/n1k: 0.97x (15 metrics)
- 48-zset-rank-range/n1m: 0.92x (15 metrics)
- 52-small-lists-memory/load: 2.00x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/load-batch: 1.37x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/size32: 1.47x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/size64: 1.22x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/timeline: 1.15x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/tiny: 2.08x (1 metrics, too few: the recording host's factor is used)
- 53-large-string-writes/s64m: 1.03x (14 metrics)
- 55-idle-connection-memory/tokio-idle: 0.65x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/tokio-ping: 1.01x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/uring-idle: 1.13x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/uring-ping: 1.39x (1 metrics, too few: the recording host's factor is used)
- 57-xinfo-stream-nodes/s1m: 1.00x (10 metrics)
- 59-zremrangebylex/n100k: 0.97x (4 metrics)
- 59-zremrangebylex/n10k: 0.97x (4 metrics)
- 59-zremrangebylex/n1m: 0.99x (4 metrics)
- recorded on Standard_D4s_v5 / ?: 1.00x (40 metrics)
- recorded on Standard_D4s_v5 / INTEL(R) XEON(R) PLATINUM 8573C: 0.91x (98 metrics)
- recorded on Standard_D4s_v5 / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz: 1.00x (227 metrics)

Metrics whose own v1.2.2 factor differs from their group's by more than 1.3x (rule applied in brackets):

- 16-random-sample/n10k/hrandfield_10_wv_us: own 0.75x, group 1.12x (own-slower)
- 16-random-sample/n10k/hrandfield_1_us: own 1.46x, group 1.12x (own-capped)
- 37-zrandmember-by-count/n1k/c1_srv_us: own 0.57x, group 0.90x (own-slower)

## Judged again beside v1.3.1

v1.3.1 (its release tarball, rustc 1.100.1) and the candidate in turn on this machine, 5 rounds, 1167 s. A failed row is cleared if the candidate's median is within the row's own limit of v1.3.1's. Any row fails that is past its limit, or 2% or more worse by the median with the two ranges apart.

| row | first judgement | v1.3.1 (range) | candidate (range) | the candidate is | second judgement | result |
|---|---|---:|---:|---:|---|---|
| 16-random-sample/n10k/hrandfield_10_us | pass | 60.65 (58.97 to 80.45) | 63.61 (59.39 to 80.15) | 4.9% worse | within its limit of 50% or 20 | pass |
| 16-random-sample/n10k/hrandfield_10_wv_us | pass | 67.54 (67.35 to 85.54) | 69.62 (68.04 to 90.17) | 3.1% worse | within its limit of 50% or 20 | pass |
| 16-random-sample/n10k/hrandfield_1_us | pass | 51.54 (51.04 to 70.17) | 51.94 (50.45 to 71.20) | 0.8% worse | within its limit of 50% or 20 | pass |
| 16-random-sample/n10k/hrandfield_m10_us | pass | 58.40 (58.01 to 60.00) | 59.17 (58.06 to 78.57) | 1.3% worse | within its limit of 50% or 20 | pass |
| 16-random-sample/n10k/hrandfield_m1_us | pass | 50.68 (50.48 to 58.69) | 51.75 (50.49 to 68.89) | 2.1% worse | within its limit of 50% or 20 | pass |
| 16-random-sample/n10k/hrandfield_none_us | FAIL: <= 64.32 (50% over 42.88, +20, recorded 47.95 scaled by host speed 1.12x (group)) | 58.85 (47.92 to 66.12) | 48.50 (47.21 to 48.92) | 17.6% better | within its limit of 50% or 20 | cleared |
| 16-random-sample/n10k/zrandmember_10_us | pass | 72.37 (59.18 to 78.35) | 60.20 (58.04 to 74.28) | 16.8% better | within its limit of 50% or 20 | pass |
| 16-random-sample/n10k/zrandmember_10_ws_us | pass | 67.66 (66.58 to 85.84) | 68.54 (67.20 to 87.11) | 1.3% worse | within its limit of 50% or 20 | pass |
| 16-random-sample/n10k/zrandmember_1_us | pass | 58.35 (50.91 to 69.35) | 50.99 (50.37 to 51.62) | 12.6% better | within its limit of 50% or 20 | pass |
| 16-random-sample/n10k/zrandmember_m10_us | pass | 59.34 (57.69 to 60.86) | 59.45 (57.75 to 70.33) | 0.2% worse | within its limit of 50% or 20 | pass |
| 16-random-sample/n10k/zrandmember_m1_us | pass | 60.01 (50.33 to 66.51) | 51.22 (50.09 to 52.04) | 14.7% better | within its limit of 50% or 20 | pass |
| 16-random-sample/n10k/zrandmember_none_us | pass | 49.19 (48.28 to 67.81) | 48.16 (47.75 to 60.24) | 2.1% better | within its limit of 50% or 20 | pass |
| 27-ratelimit-restarted/t2/set_p100_per_s | pass | 1,727,729 (1,708,749 to 1,752,980) | 1,740,487 (1,660,922 to 1,791,542) | 0.7% better | within its limit of 10% | pass |
| 27-ratelimit-restarted/t2/set_p16_per_s | pass | 1,229,132 (1,214,726 to 1,245,654) | 1,238,024 (1,202,325 to 1,254,698) | 0.7% better | within its limit of 10% | pass |
| 35-tokio-pipelined-reads/tokio/set_1k_p16_per_s | pass | 580,500 (569,463 to 589,384) | 584,008 (571,859 to 589,057) | 0.6% better | within its limit of 10% | pass |
| 35-tokio-pipelined-reads/tokio/set_4k_p32_per_s | pass | 247,661 (246,049 to 250,046) | 246,558 (243,186 to 249,433) | 0.5% worse | within its limit of 10% | pass |

## 01-scan-match

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | dbsize | keys | 2,002,003 | 2,002,003 | 2,002,003 | 2,002,003 | bound: == 2,002,003 | pass |
| default | hscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | hscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | hscan_match_c1000_ms | ms | 399.9 | 14.85 | 28.19 | 428.0 | rel: <= 539.4 (35% over 399.5, recorded 428.0 scaled by host speed 1.07x (group)) | pass |
| default | keys_schedule_ms | ms | 117.3 | 47.10 | 137.1 | 60.44 | rel: <= 62.07 (10% over 56.42, recorded 60.44 scaled by host speed 1.07x (group)) | pass |
| default | keys_schedule_returned | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_all_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_all_c1000_distinct | keys | 2,002,003 | 2,002,003 | 2,002,003 | 2,002,003 | bound: == 2,002,003 | pass |
| default | scan_all_c1000_ms | ms | 3,412 | 1,778 | 2,128 | 2,180 | rel: <= 2,239 (10% over 2,035, recorded 2,180 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 1.92x >= 1.00x (60% of recorded 1.66x)<br>vs_redis: 0.84x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_infix_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_infix_c1000_distinct | keys | 1,112,222 | 1,112,222 | 1,112,222 | 1,112,222 | bound: == 1,112,222 | pass |
| default | scan_infix_c1000_ms | ms | 2,866 | 1,075 | 1,735 | 1,494 | rel: <= 1,535 (10% over 1,395, recorded 1,494 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 2.67x >= 1.08x (60% of recorded 1.80x)<br>vs_redis: 0.62x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_match_c10000_calls | calls | 193.0 | 193.0 | 201.0 | 193.0 | info | info |
| default | scan_match_c10000_distinct | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_match_c10000_ms | ms | 760.6 | 103.0 | 382.7 | 238.9 | rel: <= 245.3 (10% over 223.0, recorded 238.9 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 7.38x >= 2.07x (60% of recorded 3.45x)<br>vs_redis: 0.27x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_match_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_match_c1000_distinct | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_match_c1000_ms | ms | 1,545 | 206.0 | 516.6 | 406.2 | rel: <= 417.2 (10% over 379.2, recorded 406.2 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 7.50x >= 2.47x (60% of recorded 4.12x)<br>vs_redis: 0.40x Redis <= 1.3x | pass<br>pass<br>pass |
| default | sscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | sscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | sscan_match_c1000_ms | ms | 913.8 | 14.48 | 27.61 | 1,093 | rel: <= 1,378 (35% over 1,021, recorded 1,093 scaled by host speed 1.07x (group)) | pass |
| default | zscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | zscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | zscan_match_c1000_ms | ms | 676.0 | 15.51 | 42.48 | 829.5 | rel: <= 1,046 (35% over 774.5, recorded 829.5 scaled by host speed 1.07x (group)) | pass |

## 02-growth-ping

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ex17m | dbsize | keys | 17,500,000 | 17,500,000 | 17,500,000 | 17,500,000 | bound: == 17,500,000 | pass |
| ex17m | load_s | s | 142.7 | 142.2 | 144.6 | 143.2 | rel: <= 157.7 (10% over 143.4, recorded 143.2 scaled by host speed 1.00x (host)) | pass |
| ex17m | ping_max_ms | ms | 151.9 | 8.56 | 10.16 | 17.02 | rel: <= 25.53 (50% over 17.02, Redis 10.16 + 10) | pass |
| ex17m | ping_p99_ms | ms | 3.4 | 2.52 | 1.84 | 3.64 | rel: <= 11.84 (50% over 3.64, Redis 1.84 + 10) | pass |
| ex17m | pings | pings | 123,977 | 128,527 | 132,569 | 120,736 | info | info |
| ex17m | pings_over_10ms | pings | 65.00 | 0 | 1 | 14.00 | info | info |
| ex17m | rss_loaded_mib | MiB | 1,507 | 1,509 | 2,080 | 1,507 | rel: <= 1,583 (5% over 1,507) | pass |
| ex17m | used_memory_mib | MiB | 1,613 | 1,613 | 2,027 | 1,613 | rel: <= 1,694 (5% over 1,613) | pass |
| tokio | dbsize | keys | 8,000,000 | 8,000,000 | 8,000,000 | 8,000,000 | bound: == 8,000,000 | pass |
| tokio | load_s | s | 50.91 | 52.93 | 51.32 | 50.84 | rel: <= 56.00 (10% over 50.91, recorded 50.84 scaled by host speed 1.00x (host)) | pass |
| tokio | ping_max_ms | ms | 144.4 | 7.93 | 5.89 | 9.66 | rel: <= 15.89 (50% over 9.66, Redis 5.89 + 10)<br>ratio: gain over v1.2.2 18.21x >= 6.96x (60% of recorded 11.61x) | pass<br>pass |
| tokio | ping_p99_ms | ms | 1.98 | 2.03 | 1.22 | 3.03 | rel: <= 11.22 (50% over 3.03, Redis 1.22 + 10) | pass |
| tokio | pings | pings | 45,875 | 48,377 | 48,611 | 44,740 | info | info |
| tokio | pings_over_10ms | pings | 28.00 | 0 | 0 | 0 | info | info |
| tokio | rss_loaded_mib | MiB | 524.7 | 526.4 | 547.9 | 525.0 | rel: <= 551.3 (5% over 525.0) | pass |
| tokio | used_memory_mib | MiB | 511.4 | 511.5 | 534.7 | 511.4 | rel: <= 537.0 (5% over 511.4) | pass |
| uring1 | dbsize | keys | 8,000,000 | 8,000,000 | - | 8,000,000 | bound: == 8,000,000 | pass |
| uring1 | load_s | s | 51.84 | 51.38 | - | 55.60 | rel: <= 61.25 (10% over 55.68, recorded 55.60 scaled by host speed 1.00x (host)) | pass |
| uring1 | ping_max_ms | ms | 70.90 | 8.87 | - | 20.83 | rel: <= 31.25 (50% over 20.83)<br>ratio: gain over v1.2.2 8.00x >= 2.09x (60% of recorded 3.49x) | pass<br>pass |
| uring1 | ping_p99_ms | ms | 0.555 | 0.901 | - | 1.54 | rel: <= 2.32 (50% over 1.54) | pass |
| uring1 | pings | pings | 48,457 | 48,792 | - | 51,940 | info | info |
| uring1 | pings_over_10ms | pings | 28.00 | 0 | - | 2 | info | info |
| uring1 | rss_loaded_mib | MiB | 524.5 | 526.1 | - | 524.5 | rel: <= 550.7 (5% over 524.5) | pass |
| uring1 | used_memory_mib | MiB | 511.5 | 511.6 | - | 511.6 | rel: <= 537.2 (5% over 511.6) | pass |

## 03-give-back

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| churn | delete_ms | ms | 1,519 | 1,483 | 1,522 | 1,538 | info | info |
| churn | rss_after_15s_mib | MiB | 479.6 | 380.4 | 613.3 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_after_1_5s_mib | MiB | 479.6 | 380.4 | 733.6 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_after_5s_mib | MiB | 479.6 | 380.4 | 671.1 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_loaded_mib | MiB | 788.5 | 686.1 | 742.4 | 789.3 | rel: <= 828.8 (5% over 789.3) | pass |
| churn | rss_start_mib | MiB | 12.36 | 14.86 | 8.8 | 12.73 | info | info |
| churn | used_after_mib | MiB | 372.1 | 333.3 | 361.8 | 372.1 | info | info |
| churn | used_loaded_mib | MiB | 742.5 | 665.3 | 719.1 | 742.6 | rel: <= 779.7 (5% over 742.6) | pass |
| hashdel | delete_ms | ms | 130.4 | 90.50 | 296.7 | 134.4 | info | info |
| hashdel | rss_after_15s_mib | MiB | 196.0 | 15.90 | 23.30 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hashdel | rss_after_1_5s_mib | MiB | 196.0 | 15.90 | 72.40 | 13.60 | rel: <= 18.60 (25% over 13.60, +5)<br>ratio: gain over v1.2.2 12.33x >= 8.66x (60% of recorded 14.44x) | pass<br>pass |
| hashdel | rss_after_5s_mib | MiB | 196.0 | 15.90 | 72.40 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hashdel | rss_loaded_mib | MiB | 369.2 | 100.4 | 120.5 | 369.9 | rel: <= 388.4 (5% over 369.9) | pass |
| hashdel | rss_start_mib | MiB | 12.48 | 15.07 | 8.67 | 13.28 | info | info |
| hashdel | used_after_mib | MiB | 1.36 | 1.38 | 0.846 | 1.39 | info | info |
| hashdel | used_loaded_mib | MiB | 295.9 | 86.19 | 109.3 | 295.9 | rel: <= 310.7 (5% over 295.9) | pass |
| hdel | delete_ms | ms | 1,262 | 1,071 | 1,190 | 1,344 | info | info |
| hdel | rss_after_15s_mib | MiB | 74.00 | 15.90 | 9.8 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hdel | rss_after_1_5s_mib | MiB | 74.00 | 15.90 | 35.40 | 13.60 | rel: <= 18.60 (25% over 13.60, +5)<br>ratio: gain over v1.2.2 4.65x >= 3.27x (60% of recorded 5.45x) | pass<br>pass |
| hdel | rss_after_5s_mib | MiB | 74.00 | 15.90 | 20.60 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hdel | rss_loaded_mib | MiB | 137.5 | 47.57 | 43.41 | 138.2 | rel: <= 145.1 (5% over 138.2) | pass |
| hdel | rss_start_mib | MiB | 12.46 | 15.07 | 8.8 | 13.18 | info | info |
| hdel | used_after_mib | MiB | 1.36 | 1.37 | 0.846 | 1.39 | info | info |
| hdel | used_loaded_mib | MiB | 132.8 | 33.24 | 29.51 | 132.8 | rel: <= 139.5 (5% over 132.8) | pass |

## 05-stream-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| one1m | one_field_bytes_per_entry | B | 158.4 | 6.3 | 13.10 | 6.23 | rel: <= 7.23 (5% over 6.23, +1)<br>ratio: gain over v1.2.2 25.13x >= 15.26x (60% of recorded 25.43x) | pass<br>pass |
| one1m | one_field_load_s | s | 7.97 | 7.82 | 8.03 | 8.19 | info | info |
| one1m | one_field_rss_mib | MiB | 195.9 | 21.57 | 21.34 | 20.71 | rel: <= 25.71 (5% over 20.71, +5)<br>ratio: gain over v1.2.2 9.08x >= 5.67x (60% of recorded 9.45x) | pass<br>pass |
| one1m | one_field_used_mib | MiB | 152.4 | 7.34 | 13.29 | 7.33 | info | info |
| shapes | shared5_bytes_per_entry | B | 478.4 | 14.91 | 26.15 | 14.65 | rel: <= 15.65 (5% over 14.65, +1)<br>ratio: gain over v1.2.2 32.07x >= 19.59x (60% of recorded 32.65x) | pass<br>pass |
| shapes | shared5_load_s | s | 2.69 | 2.62 | 2.63 | 2.66 | info | info |
| shapes | unique5_bytes_per_entry | B | 478.4 | 54.01 | 75.37 | 54.01 | rel: <= 56.71 (5% over 54.01, +1)<br>ratio: gain over v1.2.2 8.86x >= 5.32x (60% of recorded 8.86x) | pass<br>pass |
| shapes | unique5_load_s | s | 2.78 | 2.73 | 2.75 | 2.76 | info | info |
| shapes | val200_bytes_per_entry | B | 350.9 | 216.5 | 216.3 | 216.5 | rel: <= 227.3 (5% over 216.5, +1)<br>ratio: gain over v1.2.2 1.62x >= 0.97x (60% of recorded 1.62x) | pass<br>pass |
| shapes | val200_load_s | s | 1.5 | 1.49 | 1.5 | 1.53 | info | info |
| shapes | xadd5_rps | req/s | 320,513 | 576,037 | 483,559 | 535,332 | rel: >= 447,124 (15% under 526,028, recorded 535,332 scaled by host speed 0.98x (group)) | pass |
| shapes | xrange5_count10_rps | req/s | 81,103 | 85,446 | 129,310 | 86,381 | rel: >= 72,147 (15% under 84,879, recorded 86,381 scaled by host speed 0.98x (group)) | pass |
| shapes | xrange_one_id_rps | req/s | 462,963 | 435,920 | 452,489 | 443,262 | rel: >= 370,225 (15% under 435,558, recorded 443,262 scaled by host speed 0.98x (group)) | pass |

## 06-stream-consumers

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| pel | pending_bytes_per_entry | B | 116.5 | 122.6 | 166.6 | 122.3 | rel: <= 128.4 (5% over 122.3, +2) | pass |
| pel | xadd_other_stream_max_ms | ms | 171.5 | 0.319 | 1.53 | 0.471 | info | info |
| pel | xadd_other_stream_rps | req/s | 84,424 | 130,890 | 141,443 | 104,384 | rel: >= 72,185 (25% under 96,246, recorded 104,384 scaled by host speed 0.92x (group)) | pass |
| pel | xadd_polled_stream_max_ms | ms | 89.22 | 0.767 | 0.519 | 0.823 | info | info |
| pel | xadd_polled_stream_rps | req/s | 42,965 | 121,877 | 138,313 | 117,371 | rel: >= 81,166 (25% under 108,221, recorded 117,371 scaled by host speed 0.92x (group))<br>ratio: gain over v1.2.2 2.84x >= 1.65x (60% of recorded 2.74x) | pass<br>pass |
| pel | xinfo_consumers_ms | ms | 72.11 | 0.399 | 0.375 | 0.395 | rel: <= 0.929 (50% over 0.429, +0.5, recorded 0.395 scaled by host speed 0.92x (group))<br>ratio: gain over v1.2.2 180.87x >= 98.93x (60% of recorded 164.88x) | pass<br>pass |
| pel | xinfo_polls | calls | 17.00 | 34.00 | 32.00 | 42.00 | bound: >= 5 | pass |
| pel | xpending_c50_ms | ms | 1.57 | 0.113 | 0.0898 | 0.11 | rel: <= 0.619 (50% over 0.119, +0.5, recorded 0.11 scaled by host speed 0.92x (group))<br>ratio: gain over v1.2.2 13.83x >= 8.76x (60% of recorded 14.60x) | pass<br>pass |
| pel | xpending_summary_ms | ms | 8.08 | 0.201 | 0.173 | 0.193 | rel: <= 0.709 (50% over 0.209, +0.5, recorded 0.193 scaled by host speed 0.92x (group))<br>ratio: gain over v1.2.2 40.15x >= 23.61x (60% of recorded 39.34x) | pass<br>pass |
| pel | xreadgroup_c50_history_ms | ms | 1.68 | 0.135 | 0.107 | 0.133 | rel: <= 0.644 (50% over 0.144, +0.5, recorded 0.133 scaled by host speed 0.92x (group))<br>ratio: gain over v1.2.2 12.48x >= 7.21x (60% of recorded 12.02x) | pass<br>pass |

## 07-save-ping

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio1 | ping_during_save_max_ms | ms | 350.9 | 2 | 539.9 | 2.19 | bound: <= 20.00 | pass |
| tokio1 | ping_during_save_ms | ms | 343.0 | 1.27 | 520.0 | 1.48 | bound: <= 20.00 | pass |
| tokio1 | save_ms | ms | 343.5 | 340.3 | 521.3 | 339.4 | info | info |

## 08-ft-info

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ftinfo | ft_info_polls_per_s | calls/s | 18.09 | 14,447 | - | 15,600 | info | info |
| ftinfo | ft_info_text_ms | ms | 118.3 | 0.109 | - | 0.12 | rel: <= 0.622 (50% over 0.122, +0.5, recorded 0.12 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 1086.39x >= 580.04x (60% of recorded 966.74x) | pass<br>pass |
| ftinfo | ft_info_vec_ms | ms | 117.9 | 0.108 | - | 0.125 | rel: <= 0.627 (50% over 0.127, +0.5, recorded 0.125 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 1095.06x >= 561.09x (60% of recorded 935.15x) | pass<br>pass |
| ftinfo | hset_vec_doc_rps | req/s | 114,943 | 125,786 | - | 107,797 | rel: >= 90,371 (15% under 106,319, recorded 107,797 scaled by host speed 0.99x (group)) | pass |
| ftinfo | populate_s | s | 2.2 | 2.19 | - | 2.09 | info | info |
| ftinfo | set_rps_beside_ft_info | req/s | 98.70 | 49,667 | - | 47,430 | rel: >= 37,424 (20% under 46,780, recorded 47,430 scaled by host speed 0.99x (group)) | pass |
| ftinfo | vec_doc_bytes | B | 474.5 | 317.2 | - | 494.1 | rel: <= 518.9 (5% over 494.1, +4) | pass |

## 09-vector-sets

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| bin_768_50k | bytes_per_vector | B | 3,168 | 552.0 | 853.6 | 551.9 | rel: <= 579.5 (5% over 551.9)<br>ratio: gain over v1.2.2 5.74x >= 3.44x (60% of recorded 5.74x) | pass<br>pass |
| bin_768_50k | recall_at_10 | ratio | 1 | 0.103 | 0.103 | 0.103 | rel: >= 0.101 (2% under 0.103) | pass |
| bin_768_50k | vadd_per_s | VADD/s | 92,466 | 11,154 | 5,523 | 10,763 | info | info |
| bin_768_50k | vsim_qps | q/s | 109.0 | 12,860 | 7,398 | 12,563 | info | info |
| f32_768_10k | recall_at_10 | ratio | 1 | 1 | 1 | 1 | rel: >= 0.98 (2% under 1) | pass |
| f32_768_10k | vadd_per_s | VADD/s | 78,013 | 7,261 | 2,236 | 7,101 | rel: >= 5,409 (25% under 7,212, recorded 7,101 scaled by host speed 1.02x (group)) | pass |
| f32_768_10k | vsim_p50_ms | ms | 2.38 | 0.426 | 0.403 | 0.401 | info | info |
| f32_768_10k | vsim_qps | q/s | 927.8 | 7,174 | 6,242 | 6,954 | rel: >= 5,297 (25% under 7,062, recorded 6,954 scaled by host speed 1.02x (group)) | pass |
| q8_768_10k | recall_at_10 | ratio | 1 | 0.972 | 0.972 | 0.972 | rel: >= 0.953 (2% under 0.972) | pass |
| q8_768_10k | vadd_per_s | VADD/s | 75,364 | 12,303 | 3,729 | 12,202 | rel: >= 9,296 (25% under 12,395, recorded 12,202 scaled by host speed 1.02x (group)) | pass |
| q8_768_10k | vsim_p50_ms | ms | 2.34 | 0.193 | 0.314 | 0.261 | info | info |
| q8_768_10k | vsim_qps | q/s | 935.6 | 12,214 | 7,538 | 11,876 | rel: >= 9,048 (25% under 12,064, recorded 11,876 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 13.05x >= 7.74x (60% of recorded 12.89x) | pass<br>pass |
| q8_768_50k | bytes_per_vector | B | 3,168 | 1,255 | 1,527 | 1,255 | rel: <= 1,318 (5% over 1,255)<br>ratio: gain over v1.2.2 2.52x >= 1.51x (60% of recorded 2.52x) | pass<br>pass |
| q8_768_50k | recall_at_10 | ratio | 1 | 0.964 | 0.963 | 0.964 | rel: >= 0.945 (2% under 0.964) | pass |
| q8_768_50k | vadd_per_s | VADD/s | 93,449 | 9,575 | 3,350 | 8,636 | info | info |
| q8_768_50k | vsim_qps | q/s | 109.2 | 9,504 | 6,356 | 8,031 | info | info |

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
| migrate | migrate_ms | ms | 0.175 | 0.108 | 0.0933 | 0.105 | info | info |
| migrate | target_connections | connections | 2,000 | 1 | 1 | 1 | bound: <= 3 | pass |

## 12-search-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| cluster3 | peer_connections_max | connections | 2,000 | 7 | - | 1 | bound: <= 20.00 | pass |
| cluster3 | peer_kept_clients_max | clients | 0 | 8 | - | 2 | info | info |
| cluster3 | searches_per_s | searches/s | 4,350 | 7,739 | - | 5,772 | rel: >= 4,323 (25% under 5,764, recorded 5,772 scaled by host speed 1.00x (host)) | pass |
| cluster3 | searches_wrong_count | searches | 0 | 0 | - | 0 | bound: == 0 | pass |

## 13-cluster-reshard

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| reshard1000 | cluster_check_failed | - | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| reshard1000 | keys_after | keys | 3,000,000 | 3,000,000 | 3,000,000 | 3,000,000 | bound: == 3,000,000 | pass |
| reshard1000 | keys_moved | keys | 183,078 | 183,078 | 183,078 | 183,078 | bound: == 183,078 | pass |
| reshard1000 | load_s | s | 24.47 | 24.30 | 24.32 | 24.21 | info | info |
| reshard1000 | reshard_gate_s | s | 401.5 | 30.94 | 8.91 | - | vs_v1_2_2: 0.08x v1.2.2 <= 0.1x | pass |
| reshard1000 | reshard_s | s | 401.5 | 30.94 | 8.91 | 25.30 | info | info |

## 14-sinter-big-small

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | 1m_big_card | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| default | 1m_sdiff_small_big_ms | ms | 68.31 | 2 | 2.48 | 1.95 | rel: <= 3.91 (50% over 1.91, +2, recorded 1.95 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 34.11x >= 21.50x (60% of recorded 35.83x)<br>vs_redis: 0.81x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sdiff_small_big_reply | members | 1,999 | 1,999 | 1,999 | 1,999 | bound: == 1,999 | pass |
| default | 1m_sdiffstore_big_small_ms | ms | 277.7 | 147.3 | 314.8 | 253.6 | rel: <= 310.6 (25% over 248.5, recorded 253.6 scaled by host speed 1.02x (group)) | pass |
| default | 1m_sdiffstore_big_small_reply | members | 997,903 | 997,903 | 997,903 | 997,903 | bound: == 997,903 | pass |
| default | 1m_sinter_big_small_ms | ms | 92.12 | 2.23 | 2.32 | 2.33 | rel: <= 4.28 (50% over 2.28, +2, recorded 2.33 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 41.40x >= 24.66x (60% of recorded 41.11x)<br>vs_redis: 0.96x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sinter_big_small_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sinter_small_big_ms | ms | 70.41 | 2.11 | 2.26 | 2.09 | rel: <= 4.05 (50% over 2.05, +2, recorded 2.09 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 33.45x >= 19.93x (60% of recorded 33.21x)<br>vs_redis: 0.93x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sinter_small_big_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sintercard_limit_ms | ms | 89.79 | 0.0794 | 0.0575 | 0.0547 | rel: <= 2.05 (50% over 0.0536, +2, recorded 0.0547 scaled by host speed 1.02x (group)) | pass |
| default | 1m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| default | 1m_sintercard_ms | ms | 90.71 | 0.307 | 0.449 | 0.184 | rel: <= 2.18 (50% over 0.18, +2, recorded 0.184 scaled by host speed 1.02x (group)) | pass |
| default | 1m_sintercard_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sinterstore_ms | ms | 89.13 | 0.412 | 0.906 | 0.3 | rel: <= 2.29 (50% over 0.294, +2, recorded 0.3 scaled by host speed 1.02x (group)) | pass |
| default | 1m_sinterstore_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 5m_big_card | members | 5,000,000 | 5,000,000 | 5,000,000 | 5,000,000 | bound: == 5,000,000 | pass |
| default | 5m_sdiff_small_big_ms | ms | 445.5 | 1.98 | 3.78 | 2.03 | rel: <= 3.99 (50% over 1.99, +2, recorded 2.03 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 224.64x >= 132.00x (60% of recorded 220.01x)<br>vs_redis: 0.52x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sdiff_small_big_reply | members | 1,998 | 1,998 | 1,998 | 1,998 | bound: == 1,998 | pass |
| default | 5m_sdiffstore_big_small_ms | ms | 1,598 | 824.1 | 1,812 | 1,424 | rel: <= 1,744 (25% over 1,395, recorded 1,424 scaled by host speed 1.02x (group)) | pass |
| default | 5m_sdiffstore_big_small_reply | members | 4,997,902 | 4,997,902 | 4,997,902 | 4,997,902 | bound: == 4,997,902 | pass |
| default | 5m_sinter_big_small_ms | ms | 530.8 | 2.05 | 3.41 | 2.22 | rel: <= 4.17 (50% over 2.17, +2, recorded 2.22 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 258.73x >= 145.00x (60% of recorded 241.66x)<br>vs_redis: 0.60x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sinter_big_small_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sinter_small_big_ms | ms | 446.8 | 1.98 | 3.29 | 2.06 | rel: <= 4.02 (50% over 2.02, +2, recorded 2.06 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 226.18x >= 130.08x (60% of recorded 216.80x)<br>vs_redis: 0.60x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sinter_small_big_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sintercard_limit_ms | ms | 523.1 | 0.0556 | 0.11 | 0.0539 | rel: <= 2.05 (50% over 0.0528, +2, recorded 0.0539 scaled by host speed 1.02x (group)) | pass |
| default | 5m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| default | 5m_sintercard_ms | ms | 523.1 | 0.241 | 1.5 | 0.223 | rel: <= 2.22 (50% over 0.218, +2, recorded 0.223 scaled by host speed 1.02x (group)) | pass |
| default | 5m_sintercard_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sinterstore_ms | ms | 523.7 | 0.609 | 2.13 | 0.476 | rel: <= 2.47 (50% over 0.466, +2, recorded 0.476 scaled by host speed 1.02x (group)) | pass |
| default | 5m_sinterstore_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| n20m | 20m_big_card | members | 20,000,000 | 20,000,000 | 20,000,000 | 20,000,000 | bound: == 20,000,000 | pass |
| n20m | 20m_sdiff_small_big_ms | ms | 2,327 | 1.93 | 4.18 | 2.01 | rel: <= 3.94 (50% over 1.94, +2, recorded 2.01 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 1207.18x >= 733.04x (60% of recorded 1221.73x)<br>vs_redis: 0.46x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sdiff_small_big_reply | members | 1,999 | 1,999 | 1,999 | 1,999 | bound: == 1,999 | pass |
| n20m | 20m_sdiffstore_big_small_ms | ms | 7,567 | 4,171 | 7,785 | 6,899 | rel: <= 8,321 (25% over 6,657, recorded 6,899 scaled by host speed 1.04x (group)) | pass |
| n20m | 20m_sdiffstore_big_small_reply | members | 19,997,903 | 19,997,903 | 19,997,903 | 19,997,903 | bound: == 19,997,903 | pass |
| n20m | 20m_sinter_big_small_ms | ms | 2,539 | 2.13 | 3.58 | 2.29 | rel: <= 4.21 (50% over 2.21, +2, recorded 2.29 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 1193.93x >= 674.97x (60% of recorded 1124.96x)<br>vs_redis: 0.59x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sinter_big_small_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sinter_small_big_ms | ms | 2,387 | 1.99 | 3.52 | 2.1 | rel: <= 4.03 (50% over 2.03, +2, recorded 2.1 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 1199.74x >= 694.18x (60% of recorded 1156.97x)<br>vs_redis: 0.57x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sinter_small_big_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sintercard_limit_ms | ms | 2,481 | 0.0553 | 0.114 | 0.0569 | rel: <= 2.05 (50% over 0.0549, +2, recorded 0.0569 scaled by host speed 1.04x (group)) | pass |
| n20m | 20m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n20m | 20m_sintercard_ms | ms | 2,494 | 0.267 | 1.67 | 0.296 | rel: <= 2.29 (50% over 0.286, +2, recorded 0.296 scaled by host speed 1.04x (group)) | pass |
| n20m | 20m_sintercard_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sinterstore_ms | ms | 2,477 | 0.45 | 2.56 | 0.381 | rel: <= 2.37 (50% over 0.368, +2, recorded 0.381 scaled by host speed 1.04x (group)) | pass |
| n20m | 20m_sinterstore_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| sunion | sunion_ms | ms | 1,304 | 1,105 | 1,264 | 1,331 | rel: <= 1,663 (25% over 1,331, recorded 1,331 scaled by host speed 1.00x (host)) | pass |
| sunion | sunion_reply | members | 1,001,999 | 1,001,999 | 1,001,999 | 1,001,999 | bound: == 1,001,999 | pass |
| sunion | sunion_worst_sadd_ms | ms | 348.0 | 0.709 | 295.7 | 0.482 | bound: <= 20.00 | pass |

## 15-brpop-many-keys

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| c1000 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000 | jobs_per_s | jobs/s | 370.0 | 1,926 | 1,577 | 1,934 | rel: >= 1,741 (10% under 1,934)<br>ratio: gain over v1.2.2 5.20x >= 3.06x (60% of recorded 5.10x)<br>vs_redis: 0.82x Redis <= 1.5x | pass<br>pass<br>pass |
| c1000 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000 | ping_max_ms | ms | 1,226 | 25.57 | 36.31 | 37.72 | rel: <= 75.44 (100% over 37.72, Redis 36.31 + 10) | pass |
| c1000 | ping_p99_ms | ms | 18.94 | 6.81 | 28.40 | 5.21 | info | info |
| c1000x1 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000x1 | jobs_per_s | jobs/s | 1,934 | 1,948 | 1,841 | 1,950 | rel: >= 1,755 (10% under 1,950) | pass |
| c1000x1 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000x1 | ping_max_ms | ms | 5.07 | 6.38 | 9.45 | 1.91 | rel: <= 19.45 (50% over 1.91, Redis 9.45 + 10) | pass |
| c1000x1 | ping_p99_ms | ms | 0.804 | 0.649 | 6.34 | 0.407 | info | info |
| c4000 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c4000 | jobs_per_s | jobs/s | 39.22 | 1,914 | 951.8 | 1,924 | rel: >= 1,732 (10% under 1,924)<br>vs_redis: 0.50x Redis <= 1.5x | pass<br>pass |
| c4000 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c4000 | ping_max_ms | ms | 5,868 | 31.72 | 180.7 | 72.41 | rel: <= 190.7 (50% over 72.41, Redis 180.7 + 10) | pass |
| c4000 | ping_p99_ms | ms | 5,868 | 5.67 | 102.2 | 4.99 | info | info |

## 16-random-sample

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100 | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100 | hlen | fields | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n100 | hrandfield_10_us | us | 78.95 | 61.01 | 63.84 | 76.54 | rel: <= 136.4 (50% over 90.95, +20, recorded 76.54 scaled by host speed 0.84x (group)) | pass |
| n100 | hrandfield_10_wv_us | us | 78.48 | 68.84 | 69.81 | 67.69 | rel: <= 120.7 (50% over 80.44, +20, recorded 67.69 scaled by host speed 0.84x (group)) | pass |
| n100 | hrandfield_1_us | us | 69.49 | 52.73 | 51.58 | 69.09 | rel: <= 123.2 (50% over 82.11, +20, recorded 69.09 scaled by host speed 0.84x (group)) | pass |
| n100 | hrandfield_m10_us | us | 63.33 | 60.01 | 66.62 | 58.77 | rel: <= 104.7 (50% over 69.83, +20, recorded 58.77 scaled by host speed 0.84x (group)) | pass |
| n100 | hrandfield_m1_us | us | 69.03 | 50.95 | 51.55 | 51.93 | rel: <= 92.57 (50% over 61.71, +20, recorded 51.93 scaled by host speed 0.84x (group)) | pass |
| n100 | hrandfield_none_us | us | 65.53 | 49.61 | 49.59 | 48.71 | rel: <= 86.83 (50% over 57.89, +20, recorded 48.71 scaled by host speed 0.84x (group)) | pass |
| n100 | zcard | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n100 | zrandmember_10_us | us | 72.73 | 68.65 | 60.30 | 59.50 | rel: <= 106.1 (50% over 70.70, +20, recorded 59.50 scaled by host speed 0.84x (group)) | pass |
| n100 | zrandmember_10_ws_us | us | 79.63 | 78.46 | 81.75 | 68.01 | rel: <= 121.2 (50% over 80.82, +20, recorded 68.01 scaled by host speed 0.84x (group)) | pass |
| n100 | zrandmember_1_us | us | 60.15 | 55.68 | 50.54 | 51.35 | rel: <= 91.54 (50% over 61.03, +20, recorded 51.35 scaled by host speed 0.84x (group)) | pass |
| n100 | zrandmember_m10_us | us | 77.80 | 62.49 | 60.07 | 58.91 | rel: <= 105.0 (50% over 70.01, +20, recorded 58.91 scaled by host speed 0.84x (group)) | pass |
| n100 | zrandmember_m1_us | us | 68.59 | 57.25 | 54.17 | 51.64 | rel: <= 92.05 (50% over 61.37, +20, recorded 51.64 scaled by host speed 0.84x (group)) | pass |
| n100 | zrandmember_none_us | us | 51.13 | 57.03 | 48.13 | 48.14 | rel: <= 85.82 (50% over 57.21, +20, recorded 48.14 scaled by host speed 0.84x (group)) | pass |
| n10k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n10k | hlen | fields | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | hrandfield_10_us | us | 68.10 | 80.42 | 62.71 | 63.16 | rel: <= 84.71 (50% over 56.47, +20, recorded 63.16 scaled by host speed 1.12x (group)) | pass |
| n10k | hrandfield_10_wv_us | us | 99.75 | 80.82 | 73.46 | 75.70 | rel: <= 151.7 (50% over 101.2, +20, recorded 75.70 scaled by host speed 0.75x (own-slower)) | pass |
| n10k | hrandfield_1_us | us | 57.09 | 70.47 | 54.96 | 69.71 | rel: <= 93.49 (50% over 62.33, +20, recorded 69.71 scaled by host speed 1.12x (own-capped)) | pass |
| n10k | hrandfield_m10_us | us | 65.76 | 78.93 | 61.69 | 79.38 | rel: <= 106.5 (50% over 70.98, +20, recorded 79.38 scaled by host speed 1.12x (group)) | pass |
| n10k | hrandfield_m1_us | us | 56.72 | 69.10 | 52.84 | 69.82 | rel: <= 93.64 (50% over 62.43, +20, recorded 69.82 scaled by host speed 1.12x (group)) | pass |
| n10k | hrandfield_none_us | us | 65.86 | 65.94 | 50.90 | 47.95 | rel: <= 64.32 (50% over 42.88, +20, recorded 47.95 scaled by host speed 1.12x (group)) | cleared |
| n10k | zcard | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | zrandmember_10_us | us | 84.67 | 78.15 | 63.15 | 71.55 | rel: <= 95.97 (50% over 63.98, +20, recorded 71.55 scaled by host speed 1.12x (group)) | pass |
| n10k | zrandmember_10_ws_us | us | 96.58 | 86.56 | 70.97 | 78.67 | rel: <= 105.5 (50% over 70.35, +20, recorded 78.67 scaled by host speed 1.12x (group)) | pass |
| n10k | zrandmember_1_us | us | 75.76 | 53.10 | 65.21 | 74.70 | rel: <= 100.2 (50% over 66.79, +20, recorded 74.70 scaled by host speed 1.12x (group)) | pass |
| n10k | zrandmember_m10_us | us | 85.27 | 78.02 | 61.58 | 74.28 | rel: <= 99.62 (50% over 66.41, +20, recorded 74.28 scaled by host speed 1.12x (group)) | pass |
| n10k | zrandmember_m1_us | us | 89.84 | 67.79 | 51.38 | 64.89 | rel: <= 87.03 (50% over 58.02, +20, recorded 64.89 scaled by host speed 1.12x (group)) | pass |
| n10k | zrandmember_none_us | us | 71.67 | 48.77 | 63.78 | 60.13 | rel: <= 80.65 (50% over 53.77, +20, recorded 60.13 scaled by host speed 1.12x (group)) | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | hlen | fields | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | hrandfield_10_us | us | 1,035 | 81.88 | 70.81 | 62.89 | rel: <= 94.79 (50% over 63.19, +20, recorded 62.89 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 12.65x >= 10.01x (60% of recorded 16.68x)<br>vs_redis: 1.16x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_10_wv_us | us | 1,137 | 90.91 | 90.79 | 69.82 | rel: <= 105.2 (50% over 70.16, +20, recorded 69.82 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 12.51x >= 9.54x (60% of recorded 15.91x)<br>vs_redis: 1.00x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_1_us | us | 1,074 | 69.99 | 52.41 | 50.94 | rel: <= 76.78 (50% over 51.19, +20, recorded 50.94 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 15.35x >= 12.91x (60% of recorded 21.52x)<br>vs_redis: 1.34x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_m10_us | us | 653.6 | 80.07 | 65.53 | 59.96 | rel: <= 90.36 (50% over 60.24, +20, recorded 59.96 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 8.16x >= 7.01x (60% of recorded 11.68x)<br>vs_redis: 1.22x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_m1_us | us | 639.3 | 68.47 | 56.15 | 51.03 | rel: <= 76.91 (50% over 51.27, +20, recorded 51.03 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 9.34x >= 8.06x (60% of recorded 13.43x)<br>vs_redis: 1.22x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_none_us | us | 55.46 | 66.29 | 50.52 | 48.56 | rel: <= 73.18 (50% over 48.79, +20, recorded 48.56 scaled by host speed 1.00x (group))<br>vs_redis: 1.31x Redis <= 2x | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zrandmember_10_us | us | 6,681 | 59.17 | 66.14 | 1,852 | rel: <= 2,792 (50% over 1,861, +20, recorded 1,852 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 112.92x >= 2.09x (60% of recorded 3.48x) | pass<br>pass |
| n1m | zrandmember_10_ws_us | us | 6,473 | 87.40 | 75.82 | 1,820 | rel: <= 2,743 (50% over 1,829, +20, recorded 1,820 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 74.07x >= 2.16x (60% of recorded 3.60x) | pass<br>pass |
| n1m | zrandmember_1_us | us | 6,698 | 50.84 | 50.72 | 995.2 | rel: <= 1,500 (50% over 1,000, +20, recorded 995.2 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 131.74x >= 3.96x (60% of recorded 6.59x) | pass<br>pass |
| n1m | zrandmember_m10_us | us | 5,701 | 68.06 | 65.07 | 1,803 | rel: <= 2,718 (50% over 1,812, +20, recorded 1,803 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 83.77x >= 1.82x (60% of recorded 3.03x) | pass<br>pass |
| n1m | zrandmember_m1_us | us | 5,847 | 50.21 | 51.10 | 1,040 | rel: <= 1,567 (50% over 1,045, +20, recorded 1,040 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 116.45x >= 3.23x (60% of recorded 5.38x) | pass<br>pass |
| n1m | zrandmember_none_us | us | 5,810 | 48.28 | 48.38 | 1,121 | rel: <= 1,690 (50% over 1,126, +20, recorded 1,121 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 120.33x >= 3.00x (60% of recorded 5.00x) | pass<br>pass |

## 17-set-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ints | bytes_per_member_10 | B | 67.58 | 14.79 | 8.76 | 14.78 | rel: <= 15.78 (5% over 14.78, +1)<br>ratio: gain over v1.2.2 4.57x >= 2.74x (60% of recorded 4.57x) | pass<br>pass |
| ints | bytes_per_member_100 | B | 47.43 | 3.51 | 2.81 | 3.51 | rel: <= 4.51 (5% over 3.51, +1)<br>ratio: gain over v1.2.2 13.53x >= 8.11x (60% of recorded 13.52x) | pass<br>pass |
| ints | bytes_per_member_1000 | B | 58.99 | 18.01 | 22.23 | 18.01 | rel: <= 19.01 (5% over 18.01, +1) | pass |
| ints | bytes_per_member_100000 | B | 46.28 | 13.77 | 28.81 | 13.77 | rel: <= 14.77 (5% over 13.77, +1) | pass |
| ints | bytes_per_member_1000000 | B | 59.65 | 17.50 | 22.08 | 17.50 | rel: <= 18.50 (5% over 17.50, +1) | pass |
| ints | bytes_per_member_3000000 | B | 47.77 | 13.68 | 35.24 | 13.68 | rel: <= 14.68 (5% over 13.68, +1) | pass |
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
| ints | load_1000000_s | s | 1.14 | 1.06 | 1.36 | 1.07 | info | info |
| ints | load_100000_s | s | 1.04 | 1.02 | 1.18 | 1.66 | info | info |
| ints | load_1000_s | s | 0.995 | 0.972 | 1.04 | 1.96 | info | info |
| ints | load_100_s | s | 0.969 | 0.9 | 0.958 | 1.22 | info | info |
| ints | load_10_s | s | 1.45 | 1.4 | 1.42 | 2.8 | info | info |
| ints | load_3000000_s | s | 3.4 | 3.12 | 4.22 | 3.18 | info | info |
| ints | load_3211264_s | s | 3.67 | 3.36 | 4.45 | 3.34 | info | info |
| ints | load_3211265_s | s | 3.65 | 3.36 | 4.46 | 3.37 | info | info |
| strings | bytes_per_member_10 | B | 75.58 | 31.79 | 24.76 | 31.78 | rel: <= 33.37 (5% over 31.78, +1)<br>ratio: gain over v1.2.2 2.38x >= 1.43x (60% of recorded 2.38x) | pass<br>pass |
| strings | bytes_per_member_100 | B | 55.43 | 20.09 | 18.49 | 20.09 | rel: <= 21.09 (5% over 20.09, +1)<br>ratio: gain over v1.2.2 2.76x >= 1.66x (60% of recorded 2.76x) | pass<br>pass |
| strings | bytes_per_member_1000 | B | 66.99 | 34.01 | 29.99 | 34.01 | rel: <= 35.71 (5% over 34.01, +1) | pass |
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
| strings | load_1000000_s | s | 1.24 | 1.25 | 1.43 | 1.23 | info | info |
| strings | load_100000_s | s | 1.12 | 1.16 | 1.29 | 2.54 | info | info |
| strings | load_1000_s | s | 1.09 | 1.09 | 1.11 | 2.41 | info | info |
| strings | load_100_s | s | 1.11 | 1.08 | 1.35 | 2.37 | info | info |
| strings | load_10_s | s | 1.52 | 1.53 | 1.55 | 3.25 | info | info |
| strings | load_3000000_s | s | 3.69 | 3.61 | 4.5 | 3.65 | info | info |
| strings | load_3211264_s | s | 3.94 | 3.86 | 4.94 | 3.87 | info | info |
| strings | load_3211265_s | s | 3.92 | 3.87 | 4.96 | 3.84 | info | info |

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
| packed | load_100000_s | s | 1.1 | 1.06 | 1.11 | 1.08 | info | info |
| packed | load_1000_s | s | 1.12 | 1.06 | 1.11 | 1.08 | info | info |
| packed | load_100_s | s | 1.11 | 1.07 | 1.14 | 1.09 | info | info |
| packed | load_10_s | s | 1.5 | 1.5 | 1.51 | 1.51 | info | info |
| plain | bytes_per_element_10 | B | 77.18 | 61.29 | 44.00 | 77.98 | rel: <= 81.88 (5% over 77.98, +1) | pass |
| plain | bytes_per_element_100 | B | 65.35 | 49.35 | 36.41 | 65.43 | rel: <= 68.70 (5% over 65.43, +1) | pass |
| plain | bytes_per_element_1000 | B | 64.15 | 48.15 | 34.60 | 64.16 | rel: <= 67.37 (5% over 64.16, +1) | pass |
| plain | bytes_per_element_100000 | B | 68.52 | 52.52 | 34.31 | 68.52 | rel: <= 71.95 (5% over 68.52, +1) | pass |
| plain | encoding_10 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| plain | encoding_100 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| plain | encoding_1000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| plain | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| plain | load_100000_s | s | 1.09 | 1.11 | 1.12 | 1.09 | info | info |
| plain | load_1000_s | s | 1.12 | 1.1 | 1.19 | 1.13 | info | info |
| plain | load_100_s | s | 1.22 | 1.2 | 1.27 | 1.22 | info | info |
| plain | load_10_s | s | 2.86 | 2.91 | 2.78 | 2.78 | info | info |
| queue | bullmq_200000_bytes_per_element | B | 44.98 | 8.19 | 5.03 | 8.11 | rel: <= 9.11 (5% over 8.11, +1)<br>ratio: gain over v1.2.2 5.49x >= 3.33x (60% of recorded 5.55x) | pass<br>pass |
| queue | memory_usage_bullmq_200000 | % | 11.12 | 96.92 | 96.36 | 99.95 | info | info |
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
| short | load_100000_s | s | 1.01 | 0.987 | 1.04 | 0.987 | info | info |
| short | load_1000_s | s | 1.01 | 0.974 | 1.02 | 0.98 | info | info |
| short | load_100_s | s | 0.994 | 0.96 | 1.02 | 0.966 | info | info |
| short | load_10_s | s | 1.44 | 1.41 | 1.45 | 1.43 | info | info |

## 22-scan-large-count

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| t4 | dbsize | keys | 40,000 | 40,000 | 40,000 | 40,000 | bound: == 40,000 | pass |
| t4 | ping_max_ms | ms | 5.19 | 2.94 | 6.64 | 5.54 | info | info |
| t4 | ping_p99_ms | ms | 2.41 | 0.457 | 3.2 | 0.542 | rel: <= 1.54 (50% over 0.542, +1) | pass |
| t4 | scan_call_us | us | 693.1 | 139.4 | 718.4 | 144.1 | rel: <= 169.1 (25% over 135.3, +30, recorded 144.1 scaled by host speed 1.06x (group)) | pass |
| t4 | scan_calls | calls | 4 | 4 | 4 | 4 | info | info |
| t4 | scan_returned | keys | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| t4 | scan_server_us | us | 590.0 | 77.20 | 639.0 | 75.50 | rel: <= 100.9 (25% over 70.91, +30, recorded 75.50 scaled by host speed 1.06x (group))<br>ratio: gain over v1.2.2 7.64x >= 4.99x (60% of recorded 8.32x) | pass<br>pass |

## 23-pubsub-pattern-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| channel | delivered_per_s | msg/s | 1,430,578 | 1,535,322 | 1,442,918 | 1,468,950 | rel: >= 1,322,739 (10% under 1,469,710, recorded 1,468,950 scaled by host speed 1.00x (host))<br>vs_redis: 0.94x Redis <= 1.1x | pass<br>pass |
| channel | delivery_p99_ms | ms | 0.925 | 0.576 | 0.88 | 0.685 | rel: <= 1.68 (50% over 0.685, +1) | pass |
| channel | lost | messages | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| channel | published_per_s | req/s | 89,459 | 96,031 | 90,239 | 91,870 | info | info |
| pattern | delivered_per_s | msg/s | 1,268,232 | 1,544,644 | 1,404,658 | 1,467,643 | rel: >= 1,321,562 (10% under 1,468,403, recorded 1,467,643 scaled by host speed 1.00x (host))<br>vs_redis: 0.91x Redis <= 1.1x | pass<br>pass |
| pattern | delivery_p99_ms | ms | 0.849 | 0.582 | 0.908 | 0.765 | rel: <= 1.77 (50% over 0.765, +1) | pass |
| pattern | lost | messages | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| pattern | published_per_s | req/s | 78,349 | 95,648 | 86,868 | 90,840 | info | info |

## 24-snapshot-size

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| coll-default | keys | keys | 350,000 | 350,000 | 350,000 | 350,000 | info | info |
| coll-default | load_ms | ms | 1,105 | 1,004 | 507.2 | 1,004 | vs_v1_2_2: 0.91x v1.2.2 <= 1.5x | pass |
| coll-default | save_ms | ms | 948.0 | 946.7 | 939.6 | 803.0 | vs_v1_2_2: 1.00x v1.2.2 <= 2.5x | pass |
| coll-default | snapshot_mb | MB | 107.5 | 107.5 | 84.11 | 107.5 | vs_v1_2_2: 1.00x v1.2.2 <= 1.01x | pass |
| coll-yes | keys | keys | 350,000 | 350,000 | 350,000 | 350,000 | info | info |
| coll-yes | load_ms | ms | 1,105 | 1,205 | 507.5 | 1,205 | vs_v1_2_2: 1.09x v1.2.2 <= 1.5x | pass |
| coll-yes | save_ms | ms | 944.0 | 551.0 | 951.2 | 476.1 | vs_v1_2_2: 0.58x v1.2.2 <= 2.5x | pass |
| coll-yes | snapshot_mb | MB | 107.5 | 46.09 | 84.11 | 46.09 | ratio: gain over v1.2.2 2.33x >= 1.40x (60% of recorded 2.33x) | pass |
| issue-default | keys | keys | 6,000,000 | 6,000,000 | 6,000,000 | 6,000,000 | info | info |
| issue-default | load_ms | ms | 7,221 | 7,122 | 5,370 | 7,021 | vs_v1_2_2: 0.99x v1.2.2 <= 1.5x | pass |
| issue-default | save_ms | ms | 6,102 | 6,158 | 6,787 | 6,102 | vs_v1_2_2: 1.01x v1.2.2 <= 2.5x | pass |
| issue-default | snapshot_mb | MB | 1,007 | 1,007 | 213.8 | 1,007 | vs_v1_2_2: 1.00x v1.2.2 <= 1.01x | pass |
| issue-yes | keys | keys | 6,000,000 | 6,000,000 | 6,000,000 | 6,000,000 | info | info |
| issue-yes | load_ms | ms | 7,221 | 7,121 | 5,471 | 7,325 | vs_v1_2_2: 0.99x v1.2.2 <= 1.5x | pass |
| issue-yes | save_ms | ms | 6,104 | 1,283 | 6,973 | 1,375 | vs_v1_2_2: 0.21x v1.2.2 <= 2.5x | pass |
| issue-yes | snapshot_mb | MB | 1,007 | 49.47 | 213.8 | 49.47 | ratio: gain over v1.2.2 20.35x >= 12.21x (60% of recorded 20.35x)<br>vs_redis: 0.23x Redis <= 1.5x | pass<br>pass |

## 25-centrifuge-scripts-publish

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| publish | publish_8x16_per_s | calls/s | 1,362,465 | 1,445,309 | 1,258,340 | 1,554,222 | rel: >= 1,279,160 (10% under 1,421,289, recorded 1,554,222 scaled by host speed 0.91x (host))<br>vs_v1_2_2: 0.94x v1.2.2 <= 1.08x | pass<br>pass |
| publish | publish_p16_per_s | calls/s | 371,503 | 387,354 | 416,631 | 382,411 | rel: >= 314,733 (10% under 349,703, recorded 382,411 scaled by host speed 0.91x (host))<br>vs_v1_2_2: 0.96x v1.2.2 <= 1.05x | pass<br>pass |
| scripts | add_calls_per_s | calls/s | 46,157 | 66,370 | 56,947 | 50,280 | rel: >= 41,382 (10% under 45,980, recorded 50,280 scaled by host speed 0.91x (host))<br>vs_v1_2_2: 0.70x v1.2.2 <= 1.05x | pass<br>pass |
| scripts | history_calls_per_s | calls/s | 55,580 | 87,082 | 69,381 | 60,044 | rel: >= 49,417 (10% under 54,908, recorded 60,044 scaled by host speed 0.91x (host))<br>vs_v1_2_2: 0.64x v1.2.2 <= 1.05x | pass<br>pass |

## 26-vector-sets-ann

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| cohere768_100k | bytes_per_vector | B | 3,168 | 1,251 | 1,525 | 1,252 | rel: <= 1,315 (5% over 1,252)<br>vs_redis: 0.82x Redis <= 1x | pass<br>pass |
| cohere768_100k | ef | EF | 10.00 | 160.0 | 320.0 | 160.0 | info | info |
| cohere768_100k | recall_at_10 | ratio | 1 | 0.951 | 0.954 | 0.951 | bound: >= 0.95 | pass |
| cohere768_100k | rss_per_vector | B | 3,187 | 1,366 | 1,555 | 1,362 | info | info |
| cohere768_100k | vadd_per_s | VADD/s | 109,643 | 4,871 | 1,468 | 4,805 | rel: >= 4,173 (10% under 4,636, recorded 4,805 scaled by host speed 0.96x (group))<br>vs_redis: 0.30x Redis <= 0.5x | pass<br>pass |
| cohere768_100k | vsim_p99_ms_c1 | ms | 41.23 | 0.795 | 1.92 | 0.829 | info | info |
| cohere768_100k | vsim_p99_ms_c100 | ms | 3,094 | 25.37 | 105.6 | 36.04 | info | info |
| cohere768_100k | vsim_p99_ms_c16 | ms | 321.7 | 5.57 | 18.05 | 5.33 | info | info |
| cohere768_100k | vsim_qps_c1 | q/s | 25.51 | 1,507 | 673.9 | 1,535 | rel: >= 1,111 (25% under 1,481, recorded 1,535 scaled by host speed 0.96x (group)) | pass |
| cohere768_100k | vsim_qps_c100 | q/s | 68.09 | 4,596 | 1,777 | 4,424 | rel: >= 3,202 (25% under 4,269, recorded 4,424 scaled by host speed 0.96x (group)) | pass |
| cohere768_100k | vsim_qps_c16 | q/s | 66.59 | 4,536 | 1,764 | 4,465 | rel: >= 3,232 (25% under 4,309, recorded 4,465 scaled by host speed 0.96x (group)) | pass |
| glove100_100k | bytes_per_vector | B | 495.7 | 546.3 | 869.4 | 546.7 | rel: <= 574.0 (5% over 546.7)<br>vs_redis: 0.63x Redis <= 1x | pass<br>pass |
| glove100_100k | ef | EF | 10.00 | 320.0 | 640.0 | 320.0 | info | info |
| glove100_100k | recall_at_10 | ratio | 1 | 0.959 | 0.97 | 0.958 | bound: >= 0.95 | pass |
| glove100_100k | rss_per_vector | B | 513.9 | 618.3 | 888.8 | 615.8 | info | info |
| glove100_100k | vadd_per_s | VADD/s | 182,664 | 7,446 | 2,330 | 6,608 | rel: >= 5,925 (10% under 6,583, recorded 6,608 scaled by host speed 1.00x (group))<br>vs_redis: 0.31x Redis <= 0.5x | pass<br>pass |
| glove100_100k | vsim_p99_ms_c1 | ms | 12.44 | 0.772 | 2.54 | 0.877 | info | info |
| glove100_100k | vsim_p99_ms_c100 | ms | 861.1 | 31.11 | 149.1 | 36.15 | info | info |
| glove100_100k | vsim_p99_ms_c16 | ms | 112.1 | 6.74 | 22.40 | 7.01 | info | info |
| glove100_100k | vsim_qps_c1 | q/s | 85.33 | 1,571 | 564.6 | 1,325 | rel: >= 989.7 (25% under 1,320, recorded 1,325 scaled by host speed 1.00x (group)) | pass |
| glove100_100k | vsim_qps_c100 | q/s | 198.0 | 4,343 | 1,350 | 3,873 | rel: >= 2,894 (25% under 3,858, recorded 3,873 scaled by host speed 1.00x (group)) | pass |
| glove100_100k | vsim_qps_c16 | q/s | 197.2 | 4,220 | 1,395 | 3,803 | rel: >= 2,841 (25% under 3,789, recorded 3,803 scaled by host speed 1.00x (group)) | pass |

## 27-ratelimit-restarted

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| t2 | checks_per_s_bg0k | checks/s | 31,381 | 31,400 | 31,643 | 31,168 | rel: >= 29,235 (10% under 32,483, recorded 31,168 scaled by host speed 1.04x (group))<br>vs_redis: 1.01x Redis <= 1.05x | pass<br>pass |
| t2 | checks_per_s_bg100k | checks/s | 28,943 | 31,830 | 31,850 | 31,399 | rel: >= 29,452 (10% under 32,724, recorded 31,399 scaled by host speed 1.04x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | checks_per_s_bg50k | checks/s | 30,862 | 31,833 | 31,843 | 31,553 | rel: >= 29,596 (10% under 32,885, recorded 31,553 scaled by host speed 1.04x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | p99_ms_bg0k | ms | 0.195 | 0.11 | 0.119 | 0.218 | rel: <= 0.718 (100% over 0.218, +0.5) | pass |
| t2 | p99_ms_bg100k | ms | 2.39 | 0.073 | 0.089 | 0.19 | rel: <= 0.69 (100% over 0.19, +0.5)<br>vs_v1_2_2: 0.03x v1.2.2 <= 0.5x | pass<br>pass |
| t2 | p99_ms_bg50k | ms | 0.931 | 0.069 | 0.089 | 0.145 | rel: <= 0.645 (100% over 0.145, +0.5)<br>vs_v1_2_2: 0.07x v1.2.2 <= 0.5x | pass<br>pass |
| t2 | set_p100_per_s | SETs/s | 981,238 | 1,705,424 | 1,162,355 | 1,374,437 | rel: >= 1,289,197 (10% under 1,432,441, recorded 1,374,437 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 1.74x >= 0.89x (60% of recorded 1.48x) | pass<br>pass |
| t2 | set_p16_per_s | SETs/s | 812,785 | 1,207,424 | 804,591 | 1,056,867 | rel: >= 991,322 (10% under 1,101,469, recorded 1,056,867 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 1.49x >= 0.83x (60% of recorded 1.39x) | pass<br>pass |

## 28-ft-hnsw

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| beside | getset_ops_beside_build | ops/s | 77,380 | 92,161 | 2,267 | 86,892 | info | info |
| beside | getset_p99_ms_beside_build | ms | 0.743 | 0.655 | 20.73 | 0.655 | rel: <= 1.16 (50% over 0.655, +0.5)<br>vs_v1_2_2: 0.88x v1.2.2 <= 2x | pass<br>pass |
| beside | ingest_docs_per_s_beside | docs/s | 1,007 | 1,137 | 1,814 | 1,089 | info | info |
| beside | knn_p50_ms_beside_ingest | ms | 0.753 | 0.696 | 18.56 | 0.708 | rel: <= 0.92 (30% over 0.708, +0.2)<br>vs_v1_2_2: 0.92x v1.2.2 <= 2x | pass<br>pass |
| pipeline-n3 | acked_docs_per_s | docs/s | 1,574 | 4,572 | 4,138 | 4,163 | info | info |
| pipeline-n3 | build_docs_per_s | docs/s | 1,574 | 4,525 | 3,948 | 4,124 | rel: >= 3,573 (10% under 3,970, recorded 4,124 scaled by host speed 0.96x (group))<br>ratio: gain over v1.2.2 2.88x >= 1.53x (60% of recorded 2.55x)<br>vs_redis: 0.87x Redis <= 1.5x | pass<br>pass<br>pass |
| pipeline-n3 | knn_p99_ms_ef100 | ms | 0.628 | 0.581 | 0.7 | 0.71 | info | info |
| pipeline-n3 | knn_qps_ef100 | q/s | 1,924 | 2,098 | 1,755 | 2,005 | rel: >= 1,737 (10% under 1,930, recorded 2,005 scaled by host speed 0.96x (group)) | pass |
| pipeline-n3 | knn_recall_at_10 | ratio | 0.526 | 0.517 | 0.463 | 0.514 | rel: >= 0.504 (2% under 0.514) | pass |
| pipeline-n3 | rss_per_doc | B | 4,173 | 4,014 | 4,470 | 4,180 | rel: <= 4,389 (5% over 4,180) | pass |
| pipeline | acked_docs_per_s | docs/s | 1,568 | 1,806 | 4,063 | 1,629 | info | info |
| pipeline | build_docs_per_s | docs/s | 1,568 | 1,805 | 3,879 | 1,629 | rel: >= 1,426 (10% under 1,585, recorded 1,629 scaled by host speed 0.97x (group))<br>vs_v1_2_2: 0.87x v1.2.2 <= 1.05x | pass<br>pass |
| pipeline | knn_p99_ms_ef100 | ms | 0.561 | 0.558 | 0.74 | 0.68 | info | info |
| pipeline | knn_qps_ef100 | q/s | 2,039 | 2,205 | 1,630 | 2,094 | rel: >= 1,834 (10% under 2,037, recorded 2,094 scaled by host speed 0.97x (group)) | pass |
| pipeline | knn_recall_at_10 | ratio | 0.522 | 0.515 | 0.466 | 0.517 | rel: >= 0.506 (2% under 0.517) | pass |
| pipeline | rss_per_doc | B | 4,170 | 3,978 | 4,543 | 4,128 | rel: <= 4,334 (5% over 4,128) | pass |

## 29-unpipelined-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio1 | get_client_cpus | cpus | 1.37 | 1.41 | - | - | info | info |
| tokio1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | get_per_s | req/s | 106,879 | 107,656 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| tokio1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | incr_client_cpus | cpus | 1.35 | 1.39 | - | - | info | info |
| tokio1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | incr_per_s | req/s | 106,048 | 106,716 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| tokio1 | incr_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | pttl_client_cpus | cpus | 1.36 | 1.41 | - | - | info | info |
| tokio1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | pttl_per_s | req/s | 107,517 | 108,719 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| tokio1 | pttl_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | publish_client_cpus | cpus | 1.36 | 1.44 | - | - | info | info |
| tokio1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | publish_per_s | req/s | 107,355 | 110,863 | - | - | vs_v1_2_2: 0.97x v1.2.2 <= 1.05x | pass |
| tokio1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | set_client_cpus | cpus | 1.34 | 1.39 | - | - | info | info |
| tokio1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | set_per_s | req/s | 104,546 | 106,339 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| tokio1 | set_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio2 | get_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | get_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | get_per_s | req/s | 178,146 | 181,653 | - | - | info | info |
| tokio2 | get_server_cpus | cpus | 1.83 | 1.85 | - | - | info | info |
| tokio2 | incr_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | incr_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | incr_per_s | req/s | 181,745 | 181,979 | - | - | info | info |
| tokio2 | incr_server_cpus | cpus | 1.86 | 1.86 | - | - | info | info |
| tokio2 | pttl_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | pttl_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | pttl_per_s | req/s | 179,862 | 182,723 | - | - | info | info |
| tokio2 | pttl_server_cpus | cpus | 1.84 | 1.85 | - | - | info | info |
| tokio2 | publish_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | publish_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | publish_per_s | req/s | 180,285 | 181,532 | - | - | info | info |
| tokio2 | publish_server_cpus | cpus | 1.84 | 1.82 | - | - | info | info |
| tokio2 | set_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | set_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | set_per_s | req/s | 181,125 | 181,781 | - | - | info | info |
| tokio2 | set_server_cpus | cpus | 1.86 | 1.86 | - | - | info | info |
| uring1 | get_client_cpus | cpus | 1.39 | 1.4 | - | - | info | info |
| uring1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | get_per_s | req/s | 137,894 | 139,984 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| uring1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | incr_client_cpus | cpus | 1.38 | 1.4 | - | - | info | info |
| uring1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | incr_per_s | req/s | 139,232 | 139,129 | - | - | vs_v1_2_2: 1.00x v1.2.2 <= 1.05x | pass |
| uring1 | incr_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | pttl_client_cpus | cpus | 1.4 | 1.42 | - | - | info | info |
| uring1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | pttl_per_s | req/s | 141,044 | 143,887 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring1 | pttl_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | publish_client_cpus | cpus | 1.42 | 1.42 | - | - | info | info |
| uring1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | publish_per_s | req/s | 141,758 | 149,033 | - | - | vs_v1_2_2: 0.95x v1.2.2 <= 1.05x | pass |
| uring1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | set_client_cpus | cpus | 1.4 | 1.37 | - | - | info | info |
| uring1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | set_per_s | req/s | 136,667 | 139,881 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring1 | set_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring2 | get_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | get_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | get_per_s | req/s | 159,336 | 177,479 | - | - | info | info |
| uring2 | get_server_cpus | cpus | 1.93 | 1.95 | - | - | info | info |
| uring2 | incr_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | incr_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | incr_per_s | req/s | 160,144 | 177,854 | - | - | info | info |
| uring2 | incr_server_cpus | cpus | 1.93 | 1.95 | - | - | info | info |
| uring2 | pttl_client_cpus | cpus | 1.99 | 2 | - | - | info | info |
| uring2 | pttl_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | pttl_per_s | req/s | 160,468 | 178,049 | - | - | info | info |
| uring2 | pttl_server_cpus | cpus | 1.92 | 1.94 | - | - | info | info |
| uring2 | publish_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | publish_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | publish_per_s | req/s | 161,546 | 178,970 | - | - | info | info |
| uring2 | publish_server_cpus | cpus | 1.92 | 1.93 | - | - | info | info |
| uring2 | set_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | set_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | set_per_s | req/s | 159,264 | 177,494 | - | - | info | info |
| uring2 | set_server_cpus | cpus | 1.94 | 1.96 | - | - | info | info |

## 30-script-call-cost

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| scripts | lock_calls_per_s | calls/s | 94,979 | 103,106 | 114,029 | 111,013 | rel: >= 89,894 (10% under 99,882, recorded 111,013 scaled by host speed 0.90x (group)) | pass |
| scripts | lock_cpu_us_per_call | us | 10.54 | 9.71 | 8.77 | 9.01 | rel: <= 11.01 (10% over 10.01, recorded 9.01 scaled by host speed 0.90x (group))<br>vs_v1_2_2: 0.92x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | lock_tag_calls_per_s | calls/s | 91,246 | 99,356 | 106,448 | 106,473 | rel: >= 86,218 (10% under 95,798, recorded 106,473 scaled by host speed 0.90x (group)) | pass |
| scripts | lock_tag_cpu_us_per_call | us | 10.97 | 10.09 | 9.39 | 9.4 | rel: <= 11.50 (10% over 10.45, recorded 9.4 scaled by host speed 0.90x (group))<br>vs_v1_2_2: 0.92x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | return1_calls_per_s | calls/s | 110,299 | 130,756 | 155,299 | 125,187 | rel: >= 101,371 (10% under 112,635, recorded 125,187 scaled by host speed 0.90x (group)) | pass |
| scripts | return1_cpu_us_per_call | us | 9.08 | 7.67 | 6.45 | 8 | rel: <= 9.78 (10% over 8.89, recorded 8 scaled by host speed 0.90x (group))<br>vs_v1_2_2: 0.84x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | return1_tag_calls_per_s | calls/s | 110,986 | 122,106 | 130,791 | 116,000 | rel: >= 93,932 (10% under 104,369, recorded 116,000 scaled by host speed 0.90x (group)) | pass |
| scripts | return1_tag_cpu_us_per_call | us | 9.03 | 8.22 | 7.65 | 8.65 | rel: <= 10.58 (10% over 9.62, recorded 8.65 scaled by host speed 0.90x (group))<br>vs_v1_2_2: 0.91x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | tyk_calls_per_s | calls/s | 55,335 | 67,838 | 71,969 | 79,574 | rel: >= 64,436 (10% under 71,595, recorded 79,574 scaled by host speed 0.90x (group)) | pass |
| scripts | tyk_cpu_us_per_call | us | 18.09 | 14.78 | 13.91 | 12.60 | rel: <= 15.40 (10% over 14.00, recorded 12.60 scaled by host speed 0.90x (group))<br>vs_v1_2_2: 0.82x v1.2.2 <= 0.93x | pass<br>pass |
| scripts | tyk_tag_calls_per_s | calls/s | 56,972 | 66,793 | 71,356 | 74,439 | rel: >= 60,278 (10% under 66,976, recorded 74,439 scaled by host speed 0.90x (group)) | pass |
| scripts | tyk_tag_cpu_us_per_call | us | 17.55 | 14.99 | 14.03 | 13.47 | rel: <= 16.46 (10% over 14.97, recorded 13.47 scaled by host speed 0.90x (group))<br>vs_v1_2_2: 0.85x v1.2.2 <= 0.93x | pass<br>pass |

## 32-default-threads

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| shared | default_threads | threads | 2 | 2 | - | 2 | info | info |
| shared | get_c50_rps_best | req/s | 120,472 | 133,914 | - | 118,506 | info | info |
| shared | get_c50_rps_best_threads | threads | 1 | 1 | - | 1 | info | info |
| shared | get_c50_rps_default | req/s | 109,197 | 117,384 | - | 103,748 | info | info |
| shared | get_c50_rps_default_vs_best | ratio | 0.906 | 0.877 | - | 0.875 | info | info |
| shared | pubsub_lost | messages | 0 | 0 | - | 0 | bound: == 0 | pass |
| shared | pubsub_per_s_best | msg/s | 1,292,367 | 1,582,057 | - | 1,441,490 | info | info |
| shared | pubsub_per_s_best_threads | threads | 2 | 2 | - | 2 | info | info |
| shared | pubsub_per_s_default | msg/s | 1,243,512 | 1,599,745 | - | 1,513,947 | info | info |
| shared | pubsub_per_s_default_vs_best | ratio | 0.962 | 1.01 | - | 1.05 | info | info |
| shared | set_p16_rps_best | req/s | 1,262,718 | 1,215,630 | - | 1,078,546 | info | info |
| shared | set_p16_rps_best_threads | threads | 2 | 1 | - | 1 | info | info |
| shared | set_p16_rps_default | req/s | 1,175,608 | 1,314,819 | - | 1,298,379 | info | info |
| shared | set_p16_rps_default_vs_best | ratio | 0.931 | 1.08 | - | 1.2 | info | info |
| shared | xadd5_rps_best | req/s | 418,302 | 614,549 | - | 597,641 | info | info |
| shared | xadd5_rps_best_threads | threads | 1 | 1 | - | 1 | info | info |
| shared | xadd5_rps_default | req/s | 307,419 | 552,890 | - | 559,162 | info | info |
| shared | xadd5_rps_default_vs_best | ratio | 0.735 | 0.9 | - | 0.936 | info | info |

## 33-ft-aggregate-groupby

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| docs2m | avg_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | avg_ms | ms | 3,607 | 1,083 | - | 1,033 | rel: <= 1,142 (10% over 1,038, recorded 1,033 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 3.33x >= 2.08x (60% of recorded 3.47x) | pass<br>pass |
| docs2m | bytes_per_doc | B | 1,366 | 614.1 | - | 640.9 | info | info |
| docs2m | count_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | count_ms | ms | 3,206 | 915.2 | - | 913.2 | rel: <= 1,010 (10% over 917.9, recorded 913.2 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 3.50x >= 2.09x (60% of recorded 3.48x) | pass<br>pass |
| docs2m | filtered_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | filtered_ms | ms | 1,188 | 348.9 | - | 358.1 | rel: <= 395.9 (10% over 359.9, recorded 358.1 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 3.41x >= 1.99x (60% of recorded 3.31x) | pass<br>pass |
| docs2m | load_s | s | 33.42 | 31.47 | - | 31.57 | info | info |
| docs2m | postings_ids_mib | MiB | 188.9 | 146.1 | - | 122.4 | info | info |
| docs2m | postings_numeric_mib | MiB | 94.04 | 94.04 | - | 94.04 | info | info |
| docs2m | postings_tag_mib | MiB | 282.5 | 214.6 | - | 198.6 | info | info |
| docs2m | rss_loaded_mib | MiB | 3,235 | 1,366 | - | 1,488 | rel: <= 1,563 (5% over 1,488)<br>ratio: gain over v1.2.2 2.37x >= 1.31x (60% of recorded 2.18x) | pass<br>pass |
| docs2m | rss_peak_load_mib | MiB | 3,288 | 1,438 | - | 1,509 | info | info |
| docs2m | rss_peak_mib | MiB | 4,806 | 1,451 | - | 1,543 | rel: <= 1,697 (10% over 1,543)<br>ratio: gain over v1.2.2 3.31x >= 1.86x (60% of recorded 3.10x) | pass<br>pass |
| docs2m | text_docs_mib | MiB | 54.89 | 54.89 | - | 54.89 | info | info |
| docs2m | text_postings_mib | MiB | 335.9 | 0.25 | - | 0.25 | info | info |
| docs2m | text_terms_mib | MiB | 125.8 | 173.8 | - | 157.8 | info | info |
| docs2m | used_memory_mib | MiB | 2,607 | 1,173 | - | 1,224 | rel: <= 1,285 (5% over 1,224)<br>ratio: gain over v1.2.2 2.22x >= 1.28x (60% of recorded 2.13x) | pass<br>pass |

## 35-tokio-pipelined-reads

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | set_1k_p16_per_s | req/s | 273,869 | 566,103 | - | 587,037 | rel: >= 503,080 (10% under 558,977, recorded 587,037 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 2.07x >= 1.22x (60% of recorded 2.04x) | pass<br>pass |
| tokio | set_4k_p32_per_s | req/s | 90,928 | 238,655 | - | 235,149 | rel: >= 201,518 (10% under 223,909, recorded 235,149 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 2.62x >= 1.47x (60% of recorded 2.44x) | pass<br>pass |
| tokio | small_rcvbuf_pipeline_ok | flag | 0 | 1 | - | 1 | bound: >= 1 | pass |
| tokio | small_rcvbuf_pipeline_s | s | 20.02 | 0.152 | - | 0.133 | info | info |

## 37-zrandmember-by-count

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | c1000_srv_us | us | 411.3 | 114.6 | 484.7 | 86.93 | rel: <= 176.7 (100% over 88.37, +3, recorded 86.93 scaled by host speed 0.98x (group))<br>vs_redis: 0.24x Redis <= 3x | pass<br>pass |
| n100k | c1000_us | us | 1,259 | 907.2 | 1,325 | 788.9 | rel: <= 1,203 (50% over 802.0, +20, recorded 788.9 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 1.39x >= 0.84x (60% of recorded 1.40x) | pass<br>pass |
| n100k | c1000_ws_srv_us | us | 554.9 | 149.1 | 541.6 | 131.9 | rel: <= 268.2 (100% over 134.1, +3, recorded 131.9 scaled by host speed 0.98x (group))<br>vs_redis: 0.28x Redis <= 3x | pass<br>pass |
| n100k | c1000_ws_us | us | 2,097 | 1,692 | 2,127 | 1,469 | rel: <= 2,241 (50% over 1,494, +20, recorded 1,469 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 1.24x >= 0.79x (60% of recorded 1.32x) | pass<br>pass |
| n100k | c10_srv_us | us | 255.3 | 1.91 | 8.27 | 1.29 | rel: <= 4.31 (100% over 1.31, +3, recorded 1.29 scaled by host speed 0.98x (group))<br>vs_redis: 0.23x Redis <= 3x | pass<br>pass |
| n100k | c10_us | us | 339.0 | 59.44 | 81.18 | 56.75 | rel: <= 86.53 (50% over 57.69, +20, recorded 56.75 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 5.70x >= 3.51x (60% of recorded 5.84x) | pass<br>pass |
| n100k | c10_ws_srv_us | us | 257.0 | 2.11 | 8.63 | 2.03 | rel: <= 5.06 (100% over 2.06, +3, recorded 2.03 scaled by host speed 0.98x (group))<br>vs_redis: 0.24x Redis <= 3x | pass<br>pass |
| n100k | c10_ws_us | us | 338.6 | 69.36 | 89.75 | 64.86 | rel: <= 98.89 (50% over 65.93, +20, recorded 64.86 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 4.88x >= 3.14x (60% of recorded 5.23x) | pass<br>pass |
| n100k | c1_srv_us | us | 262.9 | 0.39 | 1.77 | 0.487 | rel: <= 3.49 (100% over 0.495, +3, recorded 0.487 scaled by host speed 0.98x (group)) | pass |
| n100k | c1_us | us | 369.7 | 51.73 | 65.80 | 49.31 | rel: <= 75.19 (50% over 50.12, +20, recorded 49.31 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 7.15x >= 3.91x (60% of recorded 6.52x) | pass<br>pass |
| n100k | c1_ws_srv_us | us | 253.4 | 0.387 | 2.01 | 1 | rel: <= 4.02 (100% over 1.02, +3, recorded 1 scaled by host speed 0.98x (group)) | pass |
| n100k | c1_ws_us | us | 321.2 | 52.96 | 68.58 | 56.31 | rel: <= 85.85 (50% over 57.24, +20, recorded 56.31 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 6.06x >= 3.45x (60% of recorded 5.75x) | pass<br>pass |
| n100k | m1000_srv_us | us | 387.6 | 100.3 | 374.6 | 128.4 | rel: <= 261.0 (100% over 130.5, +3, recorded 128.4 scaled by host speed 0.98x (group))<br>vs_redis: 0.27x Redis <= 3x | pass<br>pass |
| n100k | m1000_us | us | 1,227 | 914.3 | 1,231 | 833.2 | rel: <= 1,270 (50% over 847.0, +20, recorded 833.2 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 1.34x >= 0.76x (60% of recorded 1.27x) | pass<br>pass |
| n100k | m1000_ws_srv_us | us | 533.8 | 199.9 | 438.8 | 207.8 | rel: <= 422.4 (100% over 211.2, +3, recorded 207.8 scaled by host speed 0.98x (group))<br>vs_redis: 0.46x Redis <= 3x | pass<br>pass |
| n100k | m1000_ws_us | us | 2,134 | 1,773 | 2,047 | 1,547 | rel: <= 2,359 (50% over 1,573, +20, recorded 1,547 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 1.20x >= 0.73x (60% of recorded 1.21x) | pass<br>pass |
| n100k | m10_srv_us | us | 233.9 | 1.57 | 6.36 | 2.33 | rel: <= 5.37 (100% over 2.37, +3, recorded 2.33 scaled by host speed 0.98x (group))<br>vs_redis: 0.25x Redis <= 3x | pass<br>pass |
| n100k | m10_us | us | 305.9 | 59.95 | 78.66 | 60.31 | rel: <= 91.96 (50% over 61.31, +20, recorded 60.31 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 5.10x >= 3.01x (60% of recorded 5.02x) | pass<br>pass |
| n100k | m10_ws_srv_us | us | 241.3 | 2.46 | 6.73 | 2.84 | rel: <= 5.88 (100% over 2.88, +3, recorded 2.84 scaled by host speed 0.98x (group))<br>vs_redis: 0.37x Redis <= 3x | pass<br>pass |
| n100k | m10_ws_us | us | 371.5 | 69.37 | 87.65 | 68.73 | rel: <= 104.8 (50% over 69.86, +20, recorded 68.73 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 5.36x >= 2.68x (60% of recorded 4.47x) | pass<br>pass |
| n100k | none_srv_us | us | 232.1 | 0.0433 | 2.45 | 0.06 | rel: <= 3.06 (100% over 0.061, +3, recorded 0.06 scaled by host speed 0.98x (group)) | pass |
| n100k | none_us | us | 337.4 | 49.05 | 64.22 | 46.79 | rel: <= 71.35 (50% over 47.56, +20, recorded 46.79 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 6.88x >= 3.70x (60% of recorded 6.16x) | pass<br>pass |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n1k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1k | c1000_srv_us | us | 76.04 | 17.56 | 47.94 | 14.76 | rel: <= 32.96 (100% over 16.48, +3, recorded 14.76 scaled by host speed 0.90x (group)) | pass |
| n1k | c1000_us | us | 878.0 | 812.9 | 848.5 | 700.2 | rel: <= 1,173 (50% over 781.8, +20, recorded 700.2 scaled by host speed 0.90x (group)) | pass |
| n1k | c1000_ws_srv_us | us | 157.1 | 30.99 | 72.18 | 26.08 | rel: <= 58.25 (100% over 29.12, +3, recorded 26.08 scaled by host speed 0.90x (group)) | pass |
| n1k | c1000_ws_us | us | 1,697 | 1,577 | 1,630 | 1,338 | rel: <= 2,240 (50% over 1,494, +20, recorded 1,338 scaled by host speed 0.90x (group)) | pass |
| n1k | c10_srv_us | us | 3.61 | 1.03 | 4.59 | 1.01 | rel: <= 4.13 (100% over 1.13, +3, recorded 1.01 scaled by host speed 0.90x (group)) | pass |
| n1k | c10_us | us | 64.70 | 59.57 | 76.51 | 55.14 | rel: <= 92.35 (50% over 61.57, +20, recorded 55.14 scaled by host speed 0.90x (group)) | pass |
| n1k | c10_ws_srv_us | us | 4.86 | 1.04 | 4.36 | 1.14 | rel: <= 4.27 (100% over 1.27, +3, recorded 1.14 scaled by host speed 0.90x (group)) | pass |
| n1k | c10_ws_us | us | 82.29 | 66.81 | 78.26 | 62.99 | rel: <= 105.5 (50% over 70.33, +20, recorded 62.99 scaled by host speed 0.90x (group)) | pass |
| n1k | c1_srv_us | us | 4.15 | 0.02 | 0.54 | 0.09 | rel: <= 3.16 (100% over 0.157, +3, recorded 0.09 scaled by host speed 0.57x (own-slower)) | pass |
| n1k | c1_us | us | 72.63 | 50.97 | 51.79 | 48.83 | rel: <= 81.79 (50% over 54.53, +20, recorded 48.83 scaled by host speed 0.90x (group)) | pass |
| n1k | c1_ws_srv_us | us | 3.33 | 0.027 | 0.985 | 0.171 | rel: <= 3.19 (100% over 0.191, +3, recorded 0.171 scaled by host speed 0.90x (group)) | pass |
| n1k | c1_ws_us | us | 73.47 | 52.93 | 58.85 | 50.56 | rel: <= 84.69 (50% over 56.46, +20, recorded 50.56 scaled by host speed 0.90x (group)) | pass |
| n1k | m1000_srv_us | us | 83.71 | 67.24 | 159.5 | 66.41 | rel: <= 148.3 (100% over 74.16, +3, recorded 66.41 scaled by host speed 0.90x (group)) | pass |
| n1k | m1000_us | us | 913.0 | 893.4 | 996.5 | 743.9 | rel: <= 1,246 (50% over 830.6, +20, recorded 743.9 scaled by host speed 0.90x (group)) | pass |
| n1k | m1000_ws_srv_us | us | 160.6 | 58.08 | 188.9 | 78.68 | rel: <= 175.7 (100% over 87.86, +3, recorded 78.68 scaled by host speed 0.90x (group)) | pass |
| n1k | m1000_ws_us | us | 1,731 | 1,641 | 1,778 | 1,390 | rel: <= 2,329 (50% over 1,552, +20, recorded 1,390 scaled by host speed 0.90x (group)) | pass |
| n1k | m10_srv_us | us | 3.11 | 0.396 | 2.96 | 0.985 | rel: <= 4.1 (100% over 1.1, +3, recorded 0.985 scaled by host speed 0.90x (group)) | pass |
| n1k | m10_us | us | 64.28 | 59.52 | 74.87 | 55.36 | rel: <= 92.71 (50% over 61.81, +20, recorded 55.36 scaled by host speed 0.90x (group)) | pass |
| n1k | m10_ws_srv_us | us | 4.13 | 0.93 | 3.42 | 1.01 | rel: <= 4.13 (100% over 1.13, +3, recorded 1.01 scaled by host speed 0.90x (group)) | pass |
| n1k | m10_ws_us | us | 71.33 | 67.60 | 83.38 | 62.61 | rel: <= 104.9 (50% over 69.92, +20, recorded 62.61 scaled by host speed 0.90x (group)) | pass |
| n1k | none_srv_us | us | 2.25 | 0.005 | 0.422 | 0.011 | rel: <= 3.01 (100% over 0.0123, +3, recorded 0.011 scaled by host speed 0.90x (group)) | pass |
| n1k | none_us | us | 55.42 | 47.90 | 47.49 | 47.30 | rel: <= 79.23 (50% over 52.82, +20, recorded 47.30 scaled by host speed 0.90x (group)) | pass |
| n1k | zcard | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | c1000_srv_us | us | 6,544 | 168.1 | 652.7 | 158.9 | rel: <= 378.4 (100% over 189.2, +3, recorded 158.9 scaled by host speed 0.84x (group))<br>vs_redis: 0.26x Redis <= 3x | pass<br>pass |
| n1m | c1000_us | us | 7,451 | 960.1 | 1,511 | 858.4 | rel: <= 1,533 (50% over 1,022, +20, recorded 858.4 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 7.76x >= 4.50x (60% of recorded 7.50x) | pass<br>pass |
| n1m | c1000_ws_srv_us | us | 6,870 | 183.8 | 697.5 | 215.7 | rel: <= 513.6 (100% over 256.8, +3, recorded 215.7 scaled by host speed 0.84x (group))<br>vs_redis: 0.26x Redis <= 3x | pass<br>pass |
| n1m | c1000_ws_us | us | 8,526 | 1,713 | 2,291 | 1,548 | rel: <= 2,764 (50% over 1,843, +20, recorded 1,548 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 4.98x >= 3.22x (60% of recorded 5.37x) | pass<br>pass |
| n1m | c10_srv_us | us | 6,306 | 2.15 | 7.86 | 3.18 | rel: <= 7.57 (100% over 3.79, +3, recorded 3.18 scaled by host speed 0.84x (group))<br>vs_redis: 0.27x Redis <= 3x | pass<br>pass |
| n1m | c10_us | us | 6,470 | 59.24 | 65.51 | 66.32 | rel: <= 118.4 (50% over 78.95, +20, recorded 66.32 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 109.21x >= 48.90x (60% of recorded 81.50x) | pass<br>pass |
| n1m | c10_ws_srv_us | us | 6,353 | 2.32 | 8.21 | 3.94 | rel: <= 9.38 (100% over 4.69, +3, recorded 3.94 scaled by host speed 0.84x (group))<br>vs_redis: 0.28x Redis <= 3x | pass<br>pass |
| n1m | c10_ws_us | us | 6,528 | 68.19 | 75.03 | 73.77 | rel: <= 131.7 (50% over 87.82, +20, recorded 73.77 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 95.73x >= 46.62x (60% of recorded 77.70x) | pass<br>pass |
| n1m | c1_srv_us | us | 6,511 | 1.48 | 1.11 | 1.11 | rel: <= 4.32 (100% over 1.32, +3, recorded 1.11 scaled by host speed 0.84x (group)) | pass |
| n1m | c1_us | us | 6,731 | 65.18 | 50.08 | 56.75 | rel: <= 101.3 (50% over 67.56, +20, recorded 56.75 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 103.26x >= 55.26x (60% of recorded 92.10x) | pass<br>pass |
| n1m | c1_ws_srv_us | us | 6,564 | 0.76 | 1.15 | 1.43 | rel: <= 4.71 (100% over 1.71, +3, recorded 1.43 scaled by host speed 0.84x (group)) | pass |
| n1m | c1_ws_us | us | 6,727 | 53.03 | 52.06 | 61.75 | rel: <= 110.3 (50% over 73.51, +20, recorded 61.75 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 126.85x >= 52.69x (60% of recorded 87.81x) | pass<br>pass |
| n1m | m1000_srv_us | us | 5,691 | 160.7 | 519.3 | 242.6 | rel: <= 577.6 (100% over 288.8, +3, recorded 242.6 scaled by host speed 0.84x (group))<br>vs_redis: 0.31x Redis <= 3x | pass<br>pass |
| n1m | m1000_us | us | 6,592 | 973.3 | 1,332 | 943.7 | rel: <= 1,685 (50% over 1,123, +20, recorded 943.7 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 6.77x >= 3.71x (60% of recorded 6.18x) | pass<br>pass |
| n1m | m1000_ws_srv_us | us | 6,064 | 243.4 | 594.3 | 327.5 | rel: <= 779.8 (100% over 389.9, +3, recorded 327.5 scaled by host speed 0.84x (group))<br>vs_redis: 0.41x Redis <= 3x | pass<br>pass |
| n1m | m1000_ws_us | us | 7,768 | 1,823 | 2,174 | 1,640 | rel: <= 2,928 (50% over 1,952, +20, recorded 1,640 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 4.26x >= 2.60x (60% of recorded 4.34x) | pass<br>pass |
| n1m | m10_srv_us | us | 5,609 | 2.45 | 6.19 | 3.15 | rel: <= 7.49 (100% over 3.75, +3, recorded 3.15 scaled by host speed 0.84x (group))<br>vs_redis: 0.40x Redis <= 3x | pass<br>pass |
| n1m | m10_us | us | 5,762 | 60.59 | 62.43 | 58.31 | rel: <= 104.1 (50% over 69.42, +20, recorded 58.31 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 95.11x >= 47.87x (60% of recorded 79.78x) | pass<br>pass |
| n1m | m10_ws_srv_us | us | 5,363 | 2.73 | 6.6 | 5.7 | rel: <= 13.57 (100% over 6.79, +3, recorded 5.7 scaled by host speed 0.84x (group))<br>vs_redis: 0.41x Redis <= 3x | pass<br>pass |
| n1m | m10_ws_us | us | 5,529 | 69.01 | 71.70 | 83.89 | rel: <= 149.8 (50% over 99.87, +20, recorded 83.89 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 80.11x >= 31.93x (60% of recorded 53.22x) | pass<br>pass |
| n1m | none_srv_us | us | 5,544 | 1.04 | 0.993 | 1.02 | rel: <= 4.21 (100% over 1.21, +3, recorded 1.02 scaled by host speed 0.84x (group)) | pass |
| n1m | none_us | us | 5,745 | 65.77 | 47.04 | 54.67 | rel: <= 97.63 (50% over 65.09, +20, recorded 54.67 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 87.35x >= 51.78x (60% of recorded 86.30x) | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |

## 45-json-embedding-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| flat | bytes_per_doc | B | 118,385 | 13,686 | 27,651 | 13,540 | rel: <= 14,217 (5% over 13,540)<br>ratio: gain over v1.2.2 8.65x >= 5.25x (60% of recorded 8.74x)<br>vs_redis: 0.49x Redis <= 1x | pass<br>pass<br>pass |
| flat | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| flat | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| flat | knn_hits | docs | 10.00 | 10.00 | 10.00 | 10.00 | bound: == 10.00 | pass |
| flat | load_s | s | 4.58 | 4.43 | 4.46 | 4.56 | info | info |
| flat | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| flat | peak_per_doc | B | 118,386 | 13,693 | 27,667 | 13,542 | info | info |
| flat | rss_per_doc | B | 118,941 | 14,223 | 23,567 | 14,103 | info | info |
| hnsw | bytes_per_doc | B | 118,798 | 13,994 | 27,967 | 13,954 | rel: <= 14,652 (5% over 13,954)<br>ratio: gain over v1.2.2 8.49x >= 5.11x (60% of recorded 8.51x)<br>vs_redis: 0.50x Redis <= 1x | pass<br>pass<br>pass |
| hnsw | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| hnsw | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| hnsw | knn_hits | docs | 10.00 | 10.00 | 10.00 | 10.00 | bound: == 10.00 | pass |
| hnsw | load_s | s | 9.41 | 8.85 | 6.04 | 8.36 | info | info |
| hnsw | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| hnsw | peak_per_doc | B | 118,800 | 14,009 | 29,486 | 13,956 | info | info |
| hnsw | rss_per_doc | B | 119,425 | 14,583 | 24,570 | 14,502 | info | info |
| plain | bytes_per_doc | B | 111,657 | 6,994 | 19,779 | 6,993 | rel: <= 7,343 (5% over 6,993)<br>ratio: gain over v1.2.2 15.96x >= 9.58x (60% of recorded 15.97x)<br>vs_redis: 0.35x Redis <= 1x | pass<br>pass<br>pass |
| plain | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| plain | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| plain | load_s | s | 4.43 | 4.25 | 4.3 | 4.28 | info | info |
| plain | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| plain | number_forms_kept |  | 0 | 1 | 0 | 1 | bound: == 1 | pass |
| plain | peak_per_doc | B | 111,657 | 7,000 | 19,792 | 6,993 | info | info |
| plain | rss_per_doc | B | 112,081 | 7,422 | 16,562 | 7,417 | info | info |

## 47-bgsave-collections

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| hash | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| hash | bgsave_s | s | 4.86 | 5.82 | 4.03 | 4.69 | info | info |
| hash | cgroup_growth_mib | MiB | 1,311 | 645.2 | 472.1 | 656.7 | info | info |
| hash | dirty_peak_mib | MiB | 630.1 | 609.9 | 4.42 | 628.1 | info | info |
| hash | dump_mib | MiB | 641.2 | 641.2 | 549.6 | 641.2 | info | info |
| hash | growth_mib | MiB | 641.6 | 2.67 | 451.7 | 2.5 | bound: <= 128.0<br>rel: <= 18.50 (25% over 2.5, +16) | pass<br>pass |
| hash | idle_mib | MiB | 2,223 | 958.4 | 862.3 | 959.0 | rel: <= 1,007 (5% over 959.0) | pass |
| hash | peak_mib | MiB | 2,864 | 961.1 | 1,314 | 961.5 | info | info |
| hash | peak_x_idle | x | 1.29 | 1 | 1.52 | 1 | rel: <= 1.05 (5% over 1) | pass |
| hash | worst_write_ms | ms | 408.3 | 499.1 | 18.08 | 511.1 | rel: <= 766.7 (50% over 511.1, +10)<br>vs_v1_2_2: 1.22x v1.2.2 <= 1.3x | pass<br>pass |
| hash | writes | commands | 432,640 | 542,000 | 288,240 | 495,000 | info | info |
| zset | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| zset | bgsave_s | s | 3.51 | 3.33 | 3.34 | 3.28 | info | info |
| zset | cgroup_growth_mib | MiB | 941.0 | 463.1 | 351.9 | 468.3 | info | info |
| zset | dirty_peak_mib | MiB | 356.2 | 437.5 | 3.92 | 434.2 | info | info |
| zset | dump_mib | MiB | 458.1 | 458.1 | 412.2 | 458.1 | info | info |
| zset | growth_mib | MiB | 460.5 | 16.48 | 332.7 | 11.74 | bound: <= 128.0<br>rel: <= 27.74 (25% over 11.74, +16) | pass<br>pass |
| zset | idle_mib | MiB | 2,004 | 1,161 | 1,234 | 1,426 | rel: <= 1,498 (5% over 1,426) | pass |
| zset | peak_mib | MiB | 2,464 | 1,177 | 1,567 | 1,438 | info | info |
| zset | peak_x_idle | x | 1.23 | 1.01 | 1.27 | 1.01 | rel: <= 1.06 (5% over 1.01) | pass |
| zset | worst_write_ms | ms | 380.3 | 277.3 | 29.51 | 357.6 | rel: <= 536.4 (50% over 357.6, +10)<br>vs_v1_2_2: 0.73x v1.2.2 <= 1.3x | pass<br>pass |
| zset | writes | commands | 208,880 | 304,640 | 289,360 | 330,960 | info | info |

## 48-zset-rank-range

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | zadd_new_srv_us | us | 2.06 | 2.5 | 1.64 | 2.21 | info | info |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcard_after | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcount_srv_us | us | 57.68 | 0.857 | 2.33 | 0.857 | info | info |
| n100k | zcount_us | us | 111.9 | 49.35 | 65.98 | 49.94 | vs_v1_2_2: 0.44x v1.2.2 <= 1x | pass |
| n100k | zincrby_move_srv_us | us | 1.16 | 1.42 | 1.61 | 3.09 | info | info |
| n100k | zrange_deep_srv_us | us | 158.1 | 2.07 | 2.48 | 0.81 | info | info |
| n100k | zrange_deep_us | us | 270.5 | 79.88 | 77.44 | 60.88 | vs_v1_2_2: 0.30x v1.2.2 <= 1x | pass |
| n100k | zrangebyscore_10_srv_us | us | 2.02 | 1.06 | 3.13 | 1.1 | info | info |
| n100k | zrangebyscore_10_us | us | 66.65 | 63.43 | 82.19 | 67.34 | info | info |
| n100k | zrangebyscore_off_srv_us | us | 800.0 | 1.25 | 3.14 | 1.01 | info | info |
| n100k | zrangebyscore_off_us | us | 932.9 | 67.34 | 82.34 | 65.95 | vs_v1_2_2: 0.07x v1.2.2 <= 0.333333x | pass |
| n100k | zrank_srv_us | us | 137.8 | 2.07 | 2.52 | 0.29 | info | info |
| n100k | zrank_us | us | 197.7 | 76.01 | 66.14 | 48.60 | vs_v1_2_2: 0.38x v1.2.2 <= 1x | pass |
| n100k | zrem_srv_us | us | 0.822 | 0.726 | 0.838 | 2.05 | info | info |
| n100k | zrevrank_srv_us | us | 137.4 | 1.49 | 2.51 | 0.12 | info | info |
| n100k | zrevrank_us | us | 197.1 | 67.04 | 65.72 | 50.51 | vs_v1_2_2: 0.34x v1.2.2 <= 1x | pass |
| n1k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1k | zadd_new_srv_us | us | 1.14 | 1.17 | 0.849 | 2.17 | info | info |
| n1k | zcard | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1k | zcard_after | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1k | zcount_srv_us | us | 1.01 | 0.016 | 0.487 | 0.026 | info | info |
| n1k | zcount_us | us | 51.30 | 49.95 | 49.75 | 49.62 | info | info |
| n1k | zincrby_move_srv_us | us | 2.44 | 1.04 | 0.784 | 1.05 | info | info |
| n1k | zrange_deep_srv_us | us | 3.24 | 0.91 | 0.69 | 1.35 | info | info |
| n1k | zrange_deep_us | us | 81.64 | 74.81 | 59.05 | 71.39 | info | info |
| n1k | zrangebyscore_10_srv_us | us | 1.2 | 1 | 1.04 | 2.15 | info | info |
| n1k | zrangebyscore_10_us | us | 66.26 | 64.63 | 63.34 | 83.41 | info | info |
| n1k | zrangebyscore_off_srv_us | us | 8.51 | 2.4 | 1.05 | 1.01 | info | info |
| n1k | zrangebyscore_off_us | us | 76.75 | 86.14 | 64.18 | 63.55 | info | info |
| n1k | zrank_srv_us | us | 2 | 0.017 | 0.365 | 0.008 | info | info |
| n1k | zrank_us | us | 67.54 | 51.92 | 48.32 | 49.93 | info | info |
| n1k | zrem_srv_us | us | 0.24 | 0.185 | 0.806 | 0.388 | info | info |
| n1k | zrevrank_srv_us | us | 2.13 | 0.008 | 1.89 | 0.007 | info | info |
| n1k | zrevrank_us | us | 67.55 | 49.53 | 63.07 | 51.97 | info | info |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | zadd_new_srv_us | us | 1.73 | 2.12 | 2.27 | 3.51 | info | info |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcard_after | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcount_srv_us | us | 1,021 | 0.96 | 1.7 | 2.18 | info | info |
| n1m | zcount_us | us | 1,093 | 50.51 | 50.78 | 67.40 | vs_v1_2_2: 0.05x v1.2.2 <= 0.333333x | pass |
| n1m | zincrby_move_srv_us | us | 1.51 | 1.57 | 1.76 | 2.82 | info | info |
| n1m | zrange_deep_srv_us | us | 2,682 | 1 | 1.19 | 2.02 | info | info |
| n1m | zrange_deep_us | us | 2,810 | 62.07 | 61.54 | 78.54 | vs_v1_2_2: 0.02x v1.2.2 <= 0.142857x | pass |
| n1m | zrangebyscore_10_srv_us | us | 7.19 | 1.31 | 1.44 | 2.96 | info | info |
| n1m | zrangebyscore_10_us | us | 86.09 | 70.20 | 63.56 | 82.85 | info | info |
| n1m | zrangebyscore_off_srv_us | us | 11,022 | 1.02 | 1.75 | 2.57 | info | info |
| n1m | zrangebyscore_off_us | us | 11,224 | 65.38 | 66.06 | 82.43 | vs_v1_2_2: 0.01x v1.2.2 <= 0.025x | pass |
| n1m | zrank_srv_us | us | 2,055 | 0.2 | 0.96 | 1.69 | info | info |
| n1m | zrank_us | us | 2,160 | 49.79 | 48.97 | 67.05 | vs_v1_2_2: 0.02x v1.2.2 <= 0.142857x | pass |
| n1m | zrem_srv_us | us | 1.03 | 1.13 | 0.716 | 0.958 | info | info |
| n1m | zrevrank_srv_us | us | 1,802 | 0.01 | 0.85 | 1.24 | info | info |
| n1m | zrevrank_us | us | 1,915 | 49.49 | 48.55 | 66.17 | vs_v1_2_2: 0.03x v1.2.2 <= 0.142857x | pass |

## 52-small-lists-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| load-batch | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| load-batch | push_s | s | 1.62 | 1.6 | 1.61 | 2.21 | info | info |
| load-batch | rss_per_element | B | 64.52 | 13.51 | 14.35 | 13.51 | rel: <= 14.86 (10% over 13.51, +1)<br>vs_redis: 0.94x Redis <= 1.5x<br>vs_v1_2_2: 0.21x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load-batch | usage_one | B | 3,144 | 3,974 | 3,641 | 3,974 | info | info |
| load-batch | used_per_element | B | 48.40 | 13.25 | 13.85 | 13.25 | rel: <= 14.25 (5% over 13.25, +1)<br>vs_redis: 0.96x Redis <= 1.3x<br>vs_v1_2_2: 0.27x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| load | push_s | s | 4.73 | 4.58 | 5.01 | 8.7 | info | info |
| load | rss_per_element | B | 76.15 | 14.08 | 14.36 | 14.07 | rel: <= 15.48 (10% over 14.07, +1)<br>vs_redis: 0.98x Redis <= 1.5x<br>vs_v1_2_2: 0.18x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load | usage_one | B | 3,144 | 4,134 | 3,641 | 4,134 | info | info |
| load | used_per_element | B | 59.70 | 13.78 | 13.85 | 13.78 | rel: <= 14.78 (5% over 13.78, +1)<br>vs_redis: 1.00x Redis <= 1.3x<br>vs_v1_2_2: 0.23x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size32 | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| size32 | push_s | s | 1.9 | 1.8 | 1.87 | 1.98 | info | info |
| size32 | rss_per_element | B | 80.52 | 35.67 | 35.57 | 35.63 | rel: <= 39.20 (10% over 35.63, +1)<br>vs_redis: 1.00x Redis <= 1.5x<br>vs_v1_2_2: 0.44x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size32 | usage_one | B | 9,744 | 10,566 | 10,376 | 10,566 | info | info |
| size32 | used_per_element | B | 64.40 | 35.22 | 34.76 | 35.22 | rel: <= 36.98 (5% over 35.22, +1)<br>vs_redis: 1.01x Redis <= 1.3x<br>vs_v1_2_2: 0.55x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size64 | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| size64 | push_s | s | 2.05 | 1.91 | 2.05 | 2.59 | info | info |
| size64 | rss_per_element | B | 112.5 | 69.66 | 70.62 | 69.63 | rel: <= 76.59 (10% over 69.63, +1)<br>vs_redis: 0.99x Redis <= 1.5x<br>vs_v1_2_2: 0.62x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size64 | usage_one | B | 19,344 | 20,198 | 20,323 | 20,198 | info | info |
| size64 | used_per_element | B | 96.40 | 67.33 | 69.03 | 67.33 | rel: <= 70.70 (5% over 67.33, +1)<br>vs_redis: 0.98x Redis <= 1.3x<br>vs_v1_2_2: 0.70x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| timeline | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| timeline | push_s | s | 52.25 | 45.83 | 53.71 | 46.84 | info | info |
| timeline | rss_per_element | B | 96.58 | 16.67 | 14.35 | 16.72 | rel: <= 18.40 (10% over 16.72, +1)<br>vs_redis: 1.16x Redis <= 1.4x<br>vs_v1_2_2: 0.17x v1.2.2 <= 0.5x | pass<br>pass<br>pass |
| timeline | usage_one | B | 3,144 | 4,134 | 3,641 | 4,134 | info | info |
| timeline | used_per_element | B | 64.40 | 13.79 | 13.87 | 13.79 | rel: <= 14.79 (5% over 13.79, +1)<br>vs_redis: 0.99x Redis <= 1.3x<br>vs_v1_2_2: 0.21x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| tiny | list_len | elements | 30.00 | 30.00 | 30.00 | 30.00 | bound: == 30.00 | pass |
| tiny | push_s | s | 0.457 | 0.45 | 0.469 | 0.832 | info | info |
| tiny | rss_per_element | B | 71.20 | 18.04 | 15.07 | 18.19 | info | info |
| tiny | usage_one | B | 444.0 | 518.0 | 401.0 | 518.0 | info | info |
| tiny | used_per_element | B | 53.03 | 17.31 | 14.80 | 17.30 | rel: <= 18.30 (5% over 17.30, +1)<br>vs_redis: 1.17x Redis <= 1.3x<br>vs_v1_2_2: 0.33x v1.2.2 <= 0.8x | pass<br>pass<br>pass |

## 53-large-string-writes

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| s64m | append_1k_srv_us | us | 37,253 | 0.55 | 0.805 | 1.09 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | append_1k_strlen | bytes | 67,142,656 | 73,255,936 | 73,255,936 | 73,255,936 | bound: == 73,255,936 | pass |
| s64m | append_1k_us | us | 37,475 | 52.19 | 49.75 | 56.95 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.05x Redis <= 2x | pass<br>pass |
| s64m | append_3b_srv_us | us | 37,277 | 0.028 | 0.302 | 0.048 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | append_3b_strlen | bytes | 67,108,963 | 67,126,873 | 67,126,873 | 67,126,873 | bound: == 67,126,873 | pass |
| s64m | append_3b_us | us | 37,493 | 49.49 | 47.57 | 48.98 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.04x Redis <= 2x | pass<br>pass |
| s64m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| s64m | bitfield_get_srv_us | us | 75,259 | 0.0735 | 0.389 | 0.759 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | bitfield_get_us | us | 75,519 | 53.70 | 55.80 | 56.01 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 0.96x Redis <= 2x | pass<br>pass |
| s64m | setbit_change_srv_us | us | 75,242 | 2.11 | 0.288 | 1.77 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setbit_change_us | us | 75,468 | 66.44 | 49.31 | 55.04 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.35x Redis <= 2x | pass<br>pass |
| s64m | setbit_noop_srv_us | us | 37,443 | 0.102 | 0.242 | 0.206 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setbit_noop_us | us | 37,675 | 51.24 | 52.79 | 51.28 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 0.97x Redis <= 2x | pass<br>pass |
| s64m | setrange_gap_srv_us | us | 76,174 | 0.975 | 0.889 | 0.677 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setrange_gap_strlen | bytes | 67,142,755 | 73,273,945 | 73,273,945 | 73,273,945 | bound: == 73,273,945 | pass |
| s64m | setrange_gap_us | us | 76,401 | 53.22 | 51.23 | 54.55 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.04x Redis <= 2x | pass<br>pass |
| s64m | setrange_grow_srv_us | us | 75,555 | 1.95 | 0.349 | 2.01 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setrange_grow_strlen | bytes | 67,108,963 | 67,126,873 | 67,126,873 | 67,126,873 | bound: == 67,126,873 | pass |
| s64m | setrange_grow_us | us | 75,785 | 60.91 | 49.42 | 69.51 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.23x Redis <= 2x | pass<br>pass |

## 55-idle-connection-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio-idle | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| tokio-idle | open_s | s | 5.44 | 0.352 | 0.249 | 4.47 | info | info |
| tokio-idle | rss_per_conn | B | 23,493 | 12,130 | 2,026 | 11,913 | rel: <= 13,105 (10% over 11,913, +1024) | pass |
| tokio-idle | used_per_conn | B | 27,080 | 11,630 | 2,800 | 11,408 | rel: <= 11,978 (5% over 11,408, +256)<br>ratio: gain over v1.2.2 2.33x >= 1.42x (60% of recorded 2.37x) | pass<br>pass |
| tokio-ping | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| tokio-ping | open_s | s | 5.61 | 0.458 | 0.363 | 5.63 | info | info |
| tokio-ping | rss_per_conn | B | 23,494 | 12,163 | 5,162 | 11,945 | rel: <= 13,140 (10% over 11,945, +1024) | pass |
| tokio-ping | used_per_conn | B | 27,080 | 11,638 | 2,800 | 11,416 | rel: <= 11,986 (5% over 11,416, +256)<br>ratio: gain over v1.2.2 2.33x >= 1.42x (60% of recorded 2.37x) | pass<br>pass |
| uring-idle | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| uring-idle | open_s | s | 0.294 | 0.3 | 1.31 | 0.267 | info | info |
| uring-idle | rss_per_conn | B | 19,407 | 12,976 | 2,025 | 12,549 | rel: <= 13,804 (10% over 12,549, +1024) | pass |
| uring-idle | used_per_conn | B | 170,616 | 12,646 | 2,799 | 12,223 | rel: <= 12,834 (5% over 12,223, +256)<br>ratio: gain over v1.2.2 13.49x >= 8.38x (60% of recorded 13.96x) | pass<br>pass |
| uring-ping | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| uring-ping | open_s | s | 0.348 | 0.358 | 1.37 | 0.342 | info | info |
| uring-ping | rss_per_conn | B | 19,444 | 13,007 | 4,976 | 12,581 | rel: <= 13,839 (10% over 12,581, +1024) | pass |
| uring-ping | used_per_conn | B | 170,616 | 12,654 | 2,799 | 12,231 | rel: <= 12,843 (5% over 12,231, +256)<br>ratio: gain over v1.2.2 13.48x >= 8.37x (60% of recorded 13.95x) | pass<br>pass |

## 57-xinfo-stream-nodes

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| per-node | radix_tree_keys | keys | - | 100,000 | - | 100,000 | bound: == 100,000 | pass |
| per-node | xadd_alone_avg_ms | ms | - | 0.035 | - | 0.034 | info | info |
| per-node | xadd_alone_max_ms | ms | - | 0.255 | - | 0.071 | info | info |
| per-node | xadd_alone_p99_ms | ms | - | 0.055 | - | 0.055 | info | info |
| per-node | xadd_beside_avg_ms | ms | - | 0.046 | - | 0.046 | info | info |
| per-node | xadd_beside_max_ms | ms | - | 0.327 | - | 0.599 | info | info |
| per-node | xadd_beside_p99_ms | ms | - | 0.071 | - | 0.071 | info | info |
| per-node | xinfo_avg_ms | ms | - | 0.114 | - | 0.111 | info | info |
| per-node | xinfo_beside_avg_ms | ms | - | 0.101 | - | 0.0989 | info | info |
| per-node | xinfo_beside_calls | calls | - | 2,972 | - | 3,060 | bound: >= 5 | pass |
| per-node | xinfo_p99_ms | ms | - | 0.143 | - | 0.133 | info | info |
| per-node | xinfo_srv_us | us | - | 7.32 | - | 7.14 | rel: <= 27.14 (100% over 7.14, +20, recorded 7.14 scaled by host speed 1.00x (host)) | pass |
| s1m | radix_tree_keys | keys | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| s1m | xadd_alone_avg_ms | ms | 0.032 | 0.034 | 0.031 | 0.037 | info | info |
| s1m | xadd_alone_max_ms | ms | 0.239 | 0.583 | 0.335 | 0.391 | info | info |
| s1m | xadd_alone_p99_ms | ms | 0.055 | 0.063 | 0.055 | 0.063 | info | info |
| s1m | xadd_beside_avg_ms | ms | 9.38 | 0.041 | 0.039 | 0.04 | info | info |
| s1m | xadd_beside_max_ms | ms | 40.38 | 0.351 | 0.159 | 0.495 | info | info |
| s1m | xadd_beside_p99_ms | ms | 30.13 | 0.071 | 0.063 | 0.063 | vs_v1_2_2: 0.00x v1.2.2 <= 0.2x | pass |
| s1m | xinfo_avg_ms | ms | 29.50 | 0.0964 | 0.0872 | 0.107 | vs_v1_2_2: 0.00x v1.2.2 <= 0.1x<br>vs_redis: 1.11x Redis <= 3x | pass<br>pass |
| s1m | xinfo_beside_avg_ms | ms | 29.77 | 0.111 | 0.0931 | 0.105 | info | info |
| s1m | xinfo_beside_calls | calls | 639.0 | 2,630 | 3,054 | 2,758 | bound: >= 5 | pass |
| s1m | xinfo_p99_ms | ms | 31.43 | 0.145 | 0.105 | 0.132 | info | info |
| s1m | xinfo_srv_us | us | 29,201 | 4.26 | 2.76 | 6.17 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>rel: <= 26.19 (100% over 6.19, +20, recorded 6.17 scaled by host speed 1.00x (group)) | pass<br>pass |

## 58-rss-per-key

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| 10k-4k | rss_mb | MiB | 53.48 | 56.65 | 59.18 | 56.54 | vs_redis: 0.96x Redis <= 1.1x | pass |
| 10k-4k | rss_over_used | x | 1.28 | 1.33 | 1.17 | 1.33 | rel: <= 1.39 (5% over 1.33) | pass |
| 10k-4k | used_mb | MiB | 41.75 | 42.60 | 50.74 | 42.59 | info | info |
| 10k-mixed-conns | rss_mb | MiB | 140.3 | 84.99 | 105.4 | 84.77 | vs_redis: 0.81x Redis <= 1.1x | pass |
| 10k-mixed-conns | rss_over_used | x | 2.04 | 1.22 | 1.43 | 1.22 | rel: <= 1.28 (5% over 1.22) | pass |
| 10k-mixed-conns | used_mb | MiB | 68.90 | 69.61 | 73.95 | 69.56 | info | info |
| 10k-mixed | rss_mb | MiB | 80.44 | 83.23 | 82.81 | 83.23 | vs_redis: 1.01x Redis <= 1.1x | pass |
| 10k-mixed | rss_over_used | x | 1.17 | 1.2 | 1.12 | 1.2 | rel: <= 1.26 (5% over 1.2) | pass |
| 10k-mixed | used_mb | MiB | 68.54 | 69.18 | 73.91 | 69.17 | info | info |
| 200k-4k | rss_mb | MiB | 820.7 | 838.6 | 1,019 | 838.5 | vs_redis: 0.82x Redis <= 1.1x | pass |
| 200k-4k | rss_over_used | x | 1.02 | 1.02 | 1.02 | 1.02 | rel: <= 1.07 (5% over 1.02) | pass |
| 200k-4k | used_mb | MiB | 807.0 | 823.8 | 998.5 | 823.8 | info | info |
| 50k-4k | rss_mb | MiB | 214.9 | 221.2 | 261.0 | 220.9 | vs_redis: 0.85x Redis <= 1.1x | pass |
| 50k-4k | rss_over_used | x | 1.06 | 1.07 | 1.04 | 1.07 | rel: <= 1.12 (5% over 1.07) | pass |
| 50k-4k | used_mb | MiB | 202.8 | 207.0 | 250.2 | 207.0 | info | info |
| full-10k-4k | rss_mb | MiB | 89.42 | 59.59 | 59.11 | 60.17 | vs_redis: 1.01x Redis <= 1.1x | pass |
| full-10k-4k | rss_over_used | x | 2.14 | 1.4 | 1.17 | 1.41 | rel: <= 1.48 (5% over 1.41)<br>ratio: gain over v1.2.2 1.53x >= 0.91x (60% of recorded 1.51x) | pass<br>pass |
| full-10k-4k | used_mb | MiB | 41.78 | 42.63 | 50.74 | 42.62 | info | info |
| full-10k-mixed-conns | rss_mb | MiB | 328.3 | 88.77 | 109.8 | 89.14 | vs_redis: 0.81x Redis <= 1.1x | pass |
| full-10k-mixed-conns | rss_over_used | x | 4.76 | 1.27 | 1.49 | 1.28 | rel: <= 1.35 (5% over 1.28)<br>ratio: gain over v1.2.2 3.74x >= 2.26x (60% of recorded 3.76x) | pass<br>pass |
| full-10k-mixed-conns | used_mb | MiB | 68.92 | 69.64 | 73.95 | 69.59 | info | info |
| full-10k-mixed | rss_mb | MiB | 112.3 | 86.27 | 82.96 | 86.38 | vs_redis: 1.04x Redis <= 1.1x | pass |
| full-10k-mixed | rss_over_used | x | 1.64 | 1.25 | 1.12 | 1.25 | rel: <= 1.31 (5% over 1.25)<br>ratio: gain over v1.2.2 1.31x >= 0.80x (60% of recorded 1.33x) | pass<br>pass |
| full-10k-mixed | used_mb | MiB | 68.56 | 69.21 | 73.91 | 69.21 | info | info |
| full-200k-4k | rss_mb | MiB | 1,102 | 842.0 | 1,019 | 842.1 | vs_redis: 0.83x Redis <= 1.1x | pass |
| full-200k-4k | rss_over_used | x | 1.37 | 1.02 | 1.02 | 1.02 | rel: <= 1.07 (5% over 1.02)<br>ratio: gain over v1.2.2 1.34x >= 0.80x (60% of recorded 1.34x) | pass<br>pass |
| full-200k-4k | used_mb | MiB | 807.0 | 823.8 | 998.5 | 823.8 | info | info |
| full-50k-4k | rss_mb | MiB | 304.4 | 224.1 | 260.9 | 224.8 | vs_redis: 0.86x Redis <= 1.1x | pass |
| full-50k-4k | rss_over_used | x | 1.5 | 1.08 | 1.04 | 1.09 | rel: <= 1.14 (5% over 1.09)<br>ratio: gain over v1.2.2 1.39x >= 0.83x (60% of recorded 1.38x) | pass<br>pass |
| full-50k-4k | used_mb | MiB | 202.8 | 207.0 | 250.2 | 207.0 | info | info |
| full-idle | rss_mb | MiB | 38.41 | 17.80 | 8.58 | 18.50 | rel: <= 20.50 (10% over 18.50, +2) | pass |
| full-idle | used_mb | MiB | 1.45 | 1.42 | 0.775 | 1.41 | info | info |
| idle | rss_mb | MiB | 12.59 | 15.04 | 8.46 | 15.28 | rel: <= 17.28 (10% over 15.28, +2) | pass |
| idle | used_mb | MiB | 1.42 | 1.39 | 0.775 | 1.38 | info | info |

## 59-zremrangebylex

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | empty_srv_us | us | 937.0 | 1.91 | 1.11 | 1.5 | info | info |
| n100k | empty_us | us | 1,037 | 52.97 | 52.98 | 50.73 | vs_v1_2_2: 0.05x v1.2.2 <= 0.25x<br>vs_redis: 1.00x Redis <= 2x | pass<br>pass |
| n100k | remove10_srv_us | us | 916.3 | 7.54 | 3.67 | 7.33 | info | info |
| n100k | remove10_us | us | 1,017 | 60.37 | 55.05 | 60.06 | vs_v1_2_2: 0.06x v1.2.2 <= 0.25x<br>vs_redis: 1.10x Redis <= 2x | pass<br>pass |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcard_after | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n10k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n10k | empty_srv_us | us | 92.92 | 2.97 | 0.683 | 2.97 | info | info |
| n10k | empty_us | us | 174.4 | 71.52 | 51.38 | 69.70 | info | info |
| n10k | remove10_srv_us | us | 101.8 | 6.64 | 2.79 | 8.27 | info | info |
| n10k | remove10_us | us | 180.7 | 62.98 | 55.14 | 78.06 | info | info |
| n10k | zcard | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | zcard_after | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | empty_srv_us | us | 15,243 | 1.97 | 1.68 | 4.05 | info | info |
| n1m | empty_us | us | 15,490 | 51.73 | 49.97 | 69.93 | vs_v1_2_2: 0.00x v1.2.2 <= 0.0166667x<br>vs_redis: 1.04x Redis <= 2x | pass<br>pass |
| n1m | remove10_srv_us | us | 14,686 | 7.75 | 3.25 | 9.26 | info | info |
| n1m | remove10_us | us | 14,849 | 59.39 | 53.61 | 78.29 | vs_v1_2_2: 0.00x v1.2.2 <= 0.0166667x<br>vs_redis: 1.11x Redis <= 2x | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcard_after | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |

## 60-instruction-counts

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| access | access_overhead_pct_GET_100_p16 | % | - | 2.34 | - | 2.43 | bound: <= 3 | pass |
| access | access_overhead_pct_GET_1K_p16 | % | - | 2.45 | - | 1.89 | bound: <= 3 | pass |
| access | access_overhead_pct_HGET | % | - | 1.64 | - | 1.93 | bound: <= 3 | pass |
| access | access_overhead_pct_INCR | % | - | 1.66 | - | 1.75 | bound: <= 3 | pass |
| access | access_overhead_pct_LPOP | % | - | 1.56 | - | 1.65 | bound: <= 3 | pass |
| access | access_overhead_pct_LPUSH | % | - | 1.51 | - | 1.68 | bound: <= 3 | pass |
| access | access_overhead_pct_MGET16 | % | - | 0.234 | - | 0.62 | bound: <= 3 | pass |
| access | access_overhead_pct_SET_100_p16 | % | - | 1.97 | - | 1.88 | bound: <= 3 | pass |
| access | access_overhead_pct_SET_1K_p16 | % | - | 1.71 | - | 1.9 | bound: <= 3 | pass |
| access | ir_GET_100_p16_no | instr | - | 2,869 | - | 2,883 | rel: <= 2,969 (3% over 2,883) | pass |
| access | ir_GET_100_p16_yes | instr | - | 2,936 | - | 2,953 | rel: <= 3,042 (3% over 2,953) | pass |
| access | ir_GET_1K_p16_no | instr | - | 3,505 | - | 3,438 | rel: <= 3,610 (5% over 3,438) | pass |
| access | ir_GET_1K_p16_yes | instr | - | 3,591 | - | 3,503 | rel: <= 3,678 (5% over 3,503) | pass |
| access | ir_HGET_no | instr | - | 3,851 | - | 3,843 | rel: <= 3,958 (3% over 3,843) | pass |
| access | ir_HGET_yes | instr | - | 3,914 | - | 3,917 | rel: <= 4,035 (3% over 3,917) | pass |
| access | ir_INCR_no | instr | - | 4,104 | - | 4,055 | rel: <= 4,177 (3% over 4,055) | pass |
| access | ir_INCR_yes | instr | - | 4,172 | - | 4,126 | rel: <= 4,250 (3% over 4,126) | pass |
| access | ir_LPOP_no | instr | - | 4,368 | - | 4,308 | rel: <= 4,437 (3% over 4,308) | pass |
| access | ir_LPOP_yes | instr | - | 4,436 | - | 4,379 | rel: <= 4,510 (3% over 4,379) | pass |
| access | ir_LPUSH_no | instr | - | 4,385 | - | 4,342 | rel: <= 4,472 (3% over 4,342) | pass |
| access | ir_LPUSH_yes | instr | - | 4,451 | - | 4,415 | rel: <= 4,547 (3% over 4,415) | pass |
| access | ir_MGET16_no | instr | - | 19,275 | - | 20,487 | rel: <= 21,102 (3% over 20,487) | pass |
| access | ir_MGET16_yes | instr | - | 19,320 | - | 20,614 | rel: <= 21,232 (3% over 20,614) | pass |
| access | ir_SET_100_p16_no | instr | - | 3,558 | - | 3,564 | rel: <= 3,671 (3% over 3,564) | pass |
| access | ir_SET_100_p16_yes | instr | - | 3,628 | - | 3,631 | rel: <= 3,740 (3% over 3,631) | pass |
| access | ir_SET_1K_p16_no | instr | - | 3,797 | - | 3,739 | rel: <= 3,926 (5% over 3,739) | pass |
| access | ir_SET_1K_p16_yes | instr | - | 3,862 | - | 3,810 | rel: <= 4,000 (5% over 3,810) | pass |
| core | ir_DEL | instr | 4,035 | 3,986 | - | 3,953 | rel: <= 4,072 (3% over 3,953) | pass |
| core | ir_GET_100 | instr | 2,926 | 2,869 | - | 2,888 | rel: <= 2,975 (3% over 2,888) | pass |
| core | ir_GET_1K | instr | 3,475 | 3,496 | - | 3,436 | rel: <= 3,608 (5% over 3,436) | pass |
| core | ir_INCR | instr | 4,103 | 4,104 | - | 4,057 | rel: <= 4,179 (3% over 4,057) | pass |
| core | ir_LPOP | instr | 4,306 | 4,028 | - | 4,151 | rel: <= 4,276 (3% over 4,151) | pass |
| core | ir_LPUSH | instr | 4,128 | 3,979 | - | 4,027 | rel: <= 4,148 (3% over 4,027) | pass |
| core | ir_RPUSH | instr | 4,881 | 4,768 | - | 4,805 | rel: <= 4,949 (3% over 4,805) | pass |
| core | ir_SET_100 | instr | 3,641 | 3,557 | - | 3,564 | rel: <= 3,671 (3% over 3,564) | pass |
| core | ir_SET_1K | instr | 4,566 | 3,797 | - | 3,741 | rel: <= 3,928 (5% over 3,741) | pass |
| hashes | ir_HDEL_HSET_H10 | instr | 10,432 | 8,829 | - | 8,775 | rel: <= 9,038 (3% over 8,775) | pass |
| hashes | ir_HDEL_HSET_H100000 | instr | 10,282 | 9,133 | - | 9,079 | rel: <= 9,351 (3% over 9,079) | pass |
| hashes | ir_HDEL_HSET_H128 | instr | 12,825 | 9,377 | - | 9,321 | rel: <= 9,601 (3% over 9,321) | pass |
| hashes | ir_HGETALL_H10 | instr | 11,613 | 6,984 | - | 6,978 | rel: <= 7,187 (3% over 6,978) | pass |
| hashes | ir_HGETALL_H100000 | instr | 75,393,510 | 29,011,938 | - | 28,912,940 | rel: <= 29,780,328 (3% over 28,912,940) | pass |
| hashes | ir_HGETALL_H128 | instr | 100,892 | 43,717 | - | 43,610 | rel: <= 44,918 (3% over 43,610) | pass |
| hashes | ir_HGET_HIT_H10 | instr | 3,782 | 3,334 | - | 3,422 | rel: <= 3,525 (3% over 3,422) | pass |
| hashes | ir_HGET_HIT_H100000 | instr | 3,787 | 3,433 | - | 3,523 | rel: <= 3,629 (3% over 3,523) | pass |
| hashes | ir_HGET_HIT_H128 | instr | 3,779 | 3,394 | - | 3,491 | rel: <= 3,596 (3% over 3,491) | pass |
| hashes | ir_HINCRBY_H10 | instr | 5,819 | 5,210 | - | 5,288 | rel: <= 5,447 (3% over 5,288) | pass |
| hashes | ir_HINCRBY_H100000 | instr | 5,822 | 5,216 | - | 5,295 | rel: <= 5,454 (3% over 5,295) | pass |
| hashes | ir_HINCRBY_H128 | instr | 5,820 | 5,428 | - | 5,504 | rel: <= 5,669 (3% over 5,504) | pass |
| hashes | ir_HMGET_H10 | instr | 7,440 | 5,754 | - | 6,126 | rel: <= 6,310 (3% over 6,126) | pass |
| hashes | ir_HMGET_H100000 | instr | 7,417 | 6,088 | - | 6,462 | rel: <= 6,656 (3% over 6,462) | pass |
| hashes | ir_HMGET_H128 | instr | 7,405 | 6,072 | - | 6,443 | rel: <= 6,636 (3% over 6,443) | pass |
| hashes | ir_HSET_H10 | instr | 5,145 | 3,833 | - | 3,855 | rel: <= 3,971 (3% over 3,855) | pass |
| hashes | ir_HSET_H100000 | instr | 5,155 | 4,000 | - | 4,027 | rel: <= 4,148 (3% over 4,027) | pass |
| hashes | ir_HSET_H128 | instr | 5,150 | 3,896 | - | 3,923 | rel: <= 4,041 (3% over 3,923) | pass |
| search | ir_aggregate_filter_knn_ttl0 | instr | - | 6,252,605 | - | 6,239,214 | rel: <= 6,301,606 (1% over 6,239,214) | pass |
| search | ir_aggregate_filter_knn_ttl1 | instr | - | 10,840,797 | - | 10,842,915 | rel: <= 10,951,344 (1% over 10,842,915) | pass |
| search | ir_aggregate_knn_ttl0 | instr | - | 18,174,410 | - | 18,226,077 | rel: <= 18,408,338 (1% over 18,226,077) | pass |
| search | ir_aggregate_knn_ttl1 | instr | - | 21,661,501 | - | 21,699,569 | rel: <= 21,916,565 (1% over 21,699,569) | pass |
| search | ir_search_filter_knn_ttl0 | instr | - | 312,331 | - | 354,857 | rel: <= 358,406 (1% over 354,857) | pass |
| search | ir_search_filter_knn_ttl1 | instr | - | 4,641,463 | - | 4,712,555 | rel: <= 4,759,681 (1% over 4,712,555) | pass |
| search | ir_search_knn_ttl0 | instr | - | 510,511 | - | 561,935 | rel: <= 567,554 (1% over 561,935) | pass |
| search | ir_search_knn_ttl1 | instr | - | 516,486 | - | 566,432 | rel: <= 572,096 (1% over 566,432) | pass |
| search | ir_search_tag_ttl0 | instr | - | 99,075 | - | 182,344 | rel: <= 184,167 (1% over 182,344) | pass |
| search | ir_search_tag_ttl1 | instr | - | 4,435,770 | - | 4,517,048 | rel: <= 4,562,218 (1% over 4,517,048) | pass |
| sets | ir_SADD_I512 | instr | - | 3,698 | - | 3,725 | rel: <= 3,837 (3% over 3,725) | pass |
| sets | ir_SADD_S100000 | instr | - | 3,802 | - | 3,826 | rel: <= 3,941 (3% over 3,826) | pass |
| sets | ir_SADD_S128 | instr | - | 3,737 | - | 3,761 | rel: <= 3,874 (3% over 3,761) | pass |
| sets | ir_SINTERSTORE_S100000 | instr | - | 749,854 | - | 806,507 | rel: <= 830,702 (3% over 806,507) | pass |
| sets | ir_SISMEMBER_HIT_I512 | instr | - | 3,457 | - | 3,491 | rel: <= 3,596 (3% over 3,491) | pass |
| sets | ir_SISMEMBER_HIT_S100000 | instr | - | 3,561 | - | 3,595 | rel: <= 3,703 (3% over 3,595) | pass |
| sets | ir_SISMEMBER_HIT_S128 | instr | - | 3,499 | - | 3,534 | rel: <= 3,640 (3% over 3,534) | pass |
| sets | ir_SMEMBERS_S100000 | instr | - | 10,390,328 | - | 15,825,287 | rel: <= 16,300,046 (3% over 15,825,287) | pass |
| sets | ir_SMISMEMBER_I512 | instr | - | 5,912 | - | 6,066 | rel: <= 6,248 (3% over 6,066) | pass |
| sets | ir_SMISMEMBER_S100000 | instr | - | 6,182 | - | 6,342 | rel: <= 6,532 (3% over 6,342) | pass |
| sets | ir_SMISMEMBER_S128 | instr | - | 6,057 | - | 6,220 | rel: <= 6,407 (3% over 6,220) | pass |
| sets | ir_SPOP_SADD_I512 | instr | - | 8,538 | - | 8,492 | rel: <= 8,747 (3% over 8,492) | pass |
| sets | ir_SPOP_SADD_S100000 | instr | - | 8,769 | - | 8,722 | rel: <= 8,984 (3% over 8,722) | pass |
| sets | ir_SPOP_SADD_S128 | instr | - | 9,664 | - | 9,622 | rel: <= 9,911 (3% over 9,622) | pass |
| sets | ir_SREM_SADD_I512 | instr | - | 8,392 | - | 8,330 | rel: <= 8,580 (3% over 8,330) | pass |
| sets | ir_SREM_SADD_S100000 | instr | - | 8,664 | - | 8,605 | rel: <= 8,863 (3% over 8,605) | pass |
| sets | ir_SREM_SADD_S128 | instr | - | 9,584 | - | 9,524 | rel: <= 9,810 (3% over 9,524) | pass |
| sets | ir_SUNIONSTORE_S100000 | instr | - | 39,228,404 | - | 49,851,912 | rel: <= 51,347,469 (3% over 49,851,912) | pass |
| stream | ir_SET_100 | instr | 3,641 | 3,559 | - | 3,563 | rel: <= 3,670 (3% over 3,563) | pass |
| stream | ir_SET_100_AOF | instr | 7,005 | 6,829 | - | 7,000 | rel: <= 7,210 (3% over 7,000) | pass |
| stream | ir_SET_100_BACKLOG | instr | 7,205 | 4,628 | - | 4,610 | rel: <= 4,748 (3% over 4,610) | pass |
| stream | ir_SET_100_REPLICA | instr | 8,347 | 5,063 | - | 5,020 | rel: <= 5,171 (3% over 5,020) | pass |
| tags | ir_EVALSHA_ALONE | instr | 19,393 | 17,770 | - | 17,620 | rel: <= 18,149 (3% over 17,620) | pass |
| tags | ir_EVALSHA_TAG | instr | 20,696 | 16,741 | - | 16,420 | rel: <= 16,913 (3% over 16,420) | pass |
| tags | ir_GET_100 | instr | 3,082 | 2,843 | - | 2,825 | rel: <= 2,910 (3% over 2,825) | pass |
| tags | ir_GET_TAG | instr | 3,227 | 3,128 | - | 3,108 | rel: <= 3,201 (3% over 3,108) | pass |
| tags | ir_MGET10 | instr | 13,258 | 12,196 | - | 12,895 | rel: <= 13,282 (3% over 12,895) | pass |
| tags | ir_MULTI_2SET | instr | 19,937 | 20,708 | - | 20,337 | rel: <= 20,947 (3% over 20,337) | pass |
| tags | ir_SET_100 | instr | 3,913 | 3,621 | - | 3,649 | rel: <= 3,758 (3% over 3,649) | pass |
| tags | ir_SET_TAG | instr | 4,139 | 4,043 | - | 3,971 | rel: <= 4,090 (3% over 3,971) | pass |
| zsets | ir_GEOSEARCH_Z100000 | instr | 175,872 | 186,917 | - | 184,049 | rel: <= 193,251 (5% over 184,049) | pass |
| zsets | ir_GEOSEARCH_Z128 | instr | 62,206 | 73,087 | - | 73,401 | rel: <= 75,603 (3% over 73,401) | pass |
| zsets | ir_ZADD_EXISTING_Z100000 | instr | 7,935 | 7,304 | - | 7,277 | rel: <= 7,641 (5% over 7,277) | pass |
| zsets | ir_ZADD_EXISTING_Z128 | instr | 7,168 | 7,141 | - | 7,158 | rel: <= 7,373 (3% over 7,158) | pass |
| zsets | ir_ZADD_ZREMRANGEBYRANK_Z100000 | instr | 2,849,273 | 12,998 | - | 13,097 | rel: <= 13,752 (5% over 13,097) | pass |
| zsets | ir_ZADD_ZREMRANGEBYRANK_Z128 | instr | 16,130 | 12,215 | - | 12,262 | rel: <= 12,630 (3% over 12,262) | pass |
| zsets | ir_ZCOUNT_Z100000 | instr | 162,175 | 5,312 | - | 5,597 | rel: <= 5,877 (5% over 5,597) | pass |
| zsets | ir_ZCOUNT_Z128 | instr | 6,459 | 5,419 | - | 5,451 | rel: <= 5,615 (3% over 5,451) | pass |
| zsets | ir_ZINCRBY_Z100000 | instr | 7,452 | 6,122 | - | 6,188 | rel: <= 6,497 (5% over 6,188) | pass |
| zsets | ir_ZINCRBY_Z128 | instr | 6,817 | 5,898 | - | 5,917 | rel: <= 6,095 (3% over 5,917) | pass |
| zsets | ir_ZLEXCOUNT_EQ_Z100000 | instr | 22,618,643 | 8,568 | - | 8,641 | rel: <= 9,073 (5% over 8,641) | pass |
| zsets | ir_ZLEXCOUNT_EQ_Z128 | instr | 35,346 | 6,504 | - | 6,562 | rel: <= 6,759 (3% over 6,562) | pass |
| zsets | ir_ZPOPMIN_ZADD_Z100000 | instr | 11,915 | 11,614 | - | 11,638 | rel: <= 12,220 (5% over 11,638) | pass |
| zsets | ir_ZPOPMIN_ZADD_Z128 | instr | 11,453 | 11,672 | - | 11,695 | rel: <= 12,046 (3% over 11,695) | pass |
| zsets | ir_ZRANGEBYLEX_EQ_Z100000 | instr | 8,295,522 | 9,807 | - | 10,583 | rel: <= 11,112 (5% over 10,583) | pass |
| zsets | ir_ZRANGEBYLEX_EQ_Z128 | instr | 24,532 | 8,558 | - | 9,195 | rel: <= 9,471 (3% over 9,195) | pass |
| zsets | ir_ZRANGEBYSCORE_OFFSET_Z100000 | instr | 11,346,140 | 8,241 | - | 8,858 | rel: <= 9,301 (5% over 8,858) | pass |
| zsets | ir_ZRANGEBYSCORE_OFFSET_Z128 | instr | 26,354 | 7,792 | - | 8,501 | rel: <= 8,756 (3% over 8,501) | pass |
| zsets | ir_ZRANGEBYSCORE_Z100000 | instr | 12,474 | 8,237 | - | 8,853 | rel: <= 9,296 (5% over 8,853) | pass |
| zsets | ir_ZRANGEBYSCORE_Z128 | instr | 11,567 | 8,033 | - | 8,663 | rel: <= 8,923 (3% over 8,663) | pass |
| zsets | ir_ZRANGE_0_9_Z100000 | instr | 8,993 | 6,065 | - | 6,757 | rel: <= 7,095 (5% over 6,757) | pass |
| zsets | ir_ZRANGE_0_9_Z128 | instr | 8,606 | 6,296 | - | 6,995 | rel: <= 7,205 (3% over 6,995) | pass |
| zsets | ir_ZRANGE_DEEP_Z100000 | instr | 1,043,063 | 6,825 | - | 7,424 | rel: <= 7,795 (5% over 7,424) | pass |
| zsets | ir_ZRANGE_DEEP_Z128 | instr | 9,852 | 6,429 | - | 7,061 | rel: <= 7,273 (3% over 7,061) | pass |
| zsets | ir_ZRANK_Z100000 | instr | 831,593 | 3,999 | - | 4,027 | rel: <= 4,228 (5% over 4,027) | pass |
| zsets | ir_ZRANK_Z128 | instr | 4,981 | 3,399 | - | 3,403 | rel: <= 3,505 (3% over 3,403) | pass |
| zsets | ir_ZREVRANK_Z100000 | instr | 910,372 | 4,161 | - | 3,988 | rel: <= 4,187 (5% over 3,988) | pass |
| zsets | ir_ZREVRANK_Z128 | instr | 4,944 | 3,276 | - | 3,306 | rel: <= 3,405 (3% over 3,306) | pass |
| zsets | ir_ZSCORE_Z100000 | instr | 4,045 | 3,960 | - | 4,026 | rel: <= 4,227 (5% over 4,026) | pass |
| zsets | ir_ZSCORE_Z128 | instr | 4,019 | 3,952 | - | 4,021 | rel: <= 4,142 (3% over 4,021) | pass |

## 61-eviction-soak

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| allkeys-lfu | evicted | keys | - | 47,018,688 | - | 34,554,346 | bound: >= 1 | pass |
| allkeys-lfu | fruitless_logs | lines | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom_other | replies | - | 0 | - | 0 | bound: <= 0 | pass |
| allkeys-lfu | oom_per_million | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom_queues_behind | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | peak_over_held | bytes | - | 4,153 | - | 243,311 | info | info |
| allkeys-lfu | writes | writes | - | 75,311,481 | - | 54,797,888 | bound: >= 1,000,000 | pass |
| allkeys-lru | evicted | keys | - | 31,025,156 | - | 33,642,602 | bound: >= 1 | pass |
| allkeys-lru | fruitless_logs | lines | - | 0 | - | 0 | info | info |
| allkeys-lru | oom | replies | - | 225.0 | - | 0 | info | info |
| allkeys-lru | oom_other | replies | - | 0 | - | 0 | bound: <= 0 | pass |
| allkeys-lru | oom_per_million | replies | - | 4.32 | - | 0 | info | info |
| allkeys-lru | oom_queues_behind | replies | - | 225.0 | - | 0 | info | info |
| allkeys-lru | peak_over_held | bytes | - | 7,050 | - | 180,913 | info | info |
| allkeys-lru | writes | writes | - | 52,060,357 | - | 57,285,571 | bound: >= 1,000,000 | pass |

## 62-probabilistic-types

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| one-key | cf_add_per_s | cmds/s | - | 943,913 | 943,291 | 834,185 | rel: >= 751,155 (10% under 834,617, recorded 834,185 scaled by host speed 1.00x (host))<br>vs_redis: 1.00x Redis <= 1.15x | pass<br>pass |
| one-key | cf_exists_per_s | cmds/s | - | 1,232,027 | 1,080,099 | 1,208,834 | rel: >= 1,088,514 (10% under 1,209,460, recorded 1,208,834 scaled by host speed 1.00x (host))<br>vs_redis: 0.88x Redis <= 1.05x | pass<br>pass |
| one-key | cms_incrby_per_s | cmds/s | - | 1,031,166 | 972,102 | 1,032,857 | rel: >= 930,053 (10% under 1,033,392, recorded 1,032,857 scaled by host speed 1.00x (host))<br>vs_redis: 0.94x Redis <= 1.1x | pass<br>pass |
| one-key | cms_query_per_s | cmds/s | - | 1,093,507 | 1,062,726 | 1,086,164 | rel: >= 978,054 (10% under 1,086,727, recorded 1,086,164 scaled by host speed 1.00x (host))<br>vs_redis: 0.97x Redis <= 1.15x | pass<br>pass |
| one-key | tdigest_add_per_s | cmds/s | - | 1,085,621 | 982,420 | 1,030,879 | rel: >= 928,271 (10% under 1,031,412, recorded 1,030,879 scaled by host speed 1.00x (host))<br>vs_redis: 0.90x Redis <= 1.2x | pass<br>pass |
| one-key | tdigest_quantile_per_s | cmds/s | - | 1,034,465 | 975,297 | 1,034,635 | rel: >= 931,654 (10% under 1,035,171, recorded 1,034,635 scaled by host speed 1.00x (host))<br>vs_redis: 0.94x Redis <= 1.1x | pass<br>pass |
| one-key | topk_add_per_s | cmds/s | - | 871,345 | 1,136,169 | 854,046 | rel: >= 769,039 (10% under 854,488, recorded 854,046 scaled by host speed 1.00x (host))<br>vs_redis: 1.30x Redis <= 1.5x | pass<br>pass |
| one-key | topk_query_per_s | cmds/s | - | 1,132,440 | 1,183,616 | 1,124,135 | rel: >= 1,012,245 (10% under 1,124,717, recorded 1,124,135 scaled by host speed 1.00x (host))<br>vs_redis: 1.05x Redis <= 1.2x | pass<br>pass |

## Not run this time

`04-long-commands/tokio/dbsize`, `04-long-commands/tokio/del_cmd_ms`, `04-long-commands/tokio/del_probes_stalled`, `04-long-commands/tokio/del_reply`, `04-long-commands/tokio/del_worst_ping_max_ms`, `04-long-commands/tokio/del_worst_ping_ms`, `04-long-commands/tokio/keys_cmd_ms`, `04-long-commands/tokio/keys_probes_stalled`, `04-long-commands/tokio/keys_reply`, `04-long-commands/tokio/keys_worst_ping_max_ms`, `04-long-commands/tokio/keys_worst_ping_ms`, `04-long-commands/tokio/scan_cmd_ms`, `04-long-commands/tokio/scan_probes_stalled`, `04-long-commands/tokio/scan_reply`, `04-long-commands/tokio/scan_worst_ping_max_ms`, `04-long-commands/tokio/scan_worst_ping_ms`, `04-long-commands/uring/dbsize`, `04-long-commands/uring/del_cmd_ms`, `04-long-commands/uring/del_least_worst_ping_ms`, `04-long-commands/uring/del_probes_stalled`, `04-long-commands/uring/del_reply`, `04-long-commands/uring/del_worst_ping_max_ms`, `04-long-commands/uring/del_worst_ping_ms`, `04-long-commands/uring/keys_cmd_ms`, `04-long-commands/uring/keys_least_worst_ping_ms`, `04-long-commands/uring/keys_probes_stalled`, `04-long-commands/uring/keys_reply`, `04-long-commands/uring/keys_worst_ping_max_ms`, `04-long-commands/uring/keys_worst_ping_ms`, `04-long-commands/uring/scan_cmd_ms`, `04-long-commands/uring/scan_least_worst_ping_ms`, `04-long-commands/uring/scan_probes_stalled`, `04-long-commands/uring/scan_reply`, `04-long-commands/uring/scan_worst_ping_max_ms`, `04-long-commands/uring/scan_worst_ping_ms`, `04-long-commands/uring1/dbsize`, `04-long-commands/uring1/del_cmd_ms`, `04-long-commands/uring1/del_get_over_10ms`, `04-long-commands/uring1/del_get_p999_ms`, `04-long-commands/uring1/del_get_worst_ms`, `04-long-commands/uring1/del_multi_cmd_ms`, `04-long-commands/uring1/del_multi_get_over_10ms`, `04-long-commands/uring1/del_multi_get_p999_ms`, `04-long-commands/uring1/del_multi_get_worst_ms`, `04-long-commands/uring1/del_multi_probes_stalled`, `04-long-commands/uring1/del_multi_reply`, `04-long-commands/uring1/del_multi_set_over_10ms`, `04-long-commands/uring1/del_multi_set_p999_ms`, `04-long-commands/uring1/del_multi_set_worst_ms`, `04-long-commands/uring1/del_multi_worst_ping_max_ms`, `04-long-commands/uring1/del_multi_worst_ping_ms`, `04-long-commands/uring1/del_probes_stalled`, `04-long-commands/uring1/del_reply`, `04-long-commands/uring1/del_set_over_10ms`, `04-long-commands/uring1/del_set_p999_ms`, `04-long-commands/uring1/del_set_worst_ms`, `04-long-commands/uring1/del_worst_ping_max_ms`, `04-long-commands/uring1/del_worst_ping_ms`, `04-long-commands/uring1/hgetall_cmd_ms`, `04-long-commands/uring1/hgetall_get_over_10ms`, `04-long-commands/uring1/hgetall_get_p999_ms`, `04-long-commands/uring1/hgetall_get_worst_ms`, `04-long-commands/uring1/hgetall_probes_stalled`, `04-long-commands/uring1/hgetall_reply`, `04-long-commands/uring1/hgetall_set_over_10ms`, `04-long-commands/uring1/hgetall_set_p999_ms`, `04-long-commands/uring1/hgetall_set_worst_ms`, `04-long-commands/uring1/hgetall_worst_ping_max_ms`, `04-long-commands/uring1/hgetall_worst_ping_ms`, `04-long-commands/uring1/keys_cmd_ms`, `04-long-commands/uring1/keys_get_over_10ms`, `04-long-commands/uring1/keys_get_p999_ms`, `04-long-commands/uring1/keys_get_worst_ms`, `04-long-commands/uring1/keys_probes_stalled`, `04-long-commands/uring1/keys_reply`, `04-long-commands/uring1/keys_set_over_10ms`, `04-long-commands/uring1/keys_set_p999_ms`, `04-long-commands/uring1/keys_set_worst_ms`, `04-long-commands/uring1/keys_worst_ping_max_ms`, `04-long-commands/uring1/keys_worst_ping_ms`, `04-long-commands/uring1/scan_cmd_ms`, `04-long-commands/uring1/scan_get_over_10ms`, `04-long-commands/uring1/scan_get_p999_ms`, `04-long-commands/uring1/scan_get_worst_ms`, `04-long-commands/uring1/scan_probes_stalled`, `04-long-commands/uring1/scan_reply`, `04-long-commands/uring1/scan_set_over_10ms`, `04-long-commands/uring1/scan_set_p999_ms`, `04-long-commands/uring1/scan_set_worst_ms`, `04-long-commands/uring1/scan_worst_ping_max_ms`, `04-long-commands/uring1/scan_worst_ping_ms`, `18-mastodon-feed-fanout/default/bytes_per_member`, `18-mastodon-feed-fanout/default/feeds`, `18-mastodon-feed-fanout/default/ops_c200`, `18-mastodon-feed-fanout/default/ops_c500`, `18-mastodon-feed-fanout/default/ops_paced`, `18-mastodon-feed-fanout/default/p99_ms_c200`, `18-mastodon-feed-fanout/default/p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_c200`, `18-mastodon-feed-fanout/default/read_p50_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_paced`, `18-mastodon-feed-fanout/default/read_p99_ms_c200`, `18-mastodon-feed-fanout/default/read_p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p99_ms_paced`, `18-mastodon-feed-fanout/default/used_memory_mib`, `19-hash-memory/plain/bytes_per_field_10`, `19-hash-memory/plain/bytes_per_field_100`, `19-hash-memory/plain/bytes_per_field_1000`, `19-hash-memory/plain/bytes_per_field_100000`, `19-hash-memory/plain/bytes_per_field_3000000`, `19-hash-memory/plain/bytes_per_field_3211264`, `19-hash-memory/plain/bytes_per_field_3211265`, `19-hash-memory/plain/encoding_10`, `19-hash-memory/plain/encoding_100`, `19-hash-memory/plain/encoding_1000`, `19-hash-memory/plain/encoding_100000`, `19-hash-memory/plain/encoding_3000000`, `19-hash-memory/plain/encoding_3211264`, `19-hash-memory/plain/encoding_3211265`, `19-hash-memory/plain/load_100000_s`, `19-hash-memory/plain/load_1000_s`, `19-hash-memory/plain/load_100_s`, `19-hash-memory/plain/load_10_s`, `19-hash-memory/plain/load_3000000_s`, `19-hash-memory/plain/load_3211264_s`, `19-hash-memory/plain/load_3211265_s`, `19-hash-memory/small-table/encoding_small_table`, `19-hash-memory/small-table/load_small_table_s`, `19-hash-memory/small-table/memory_usage_small_table`, `19-hash-memory/small-table/rss_per_key_small_table`, `19-hash-memory/small-table/used_per_key_small_table`, `19-hash-memory/ttl/bytes_per_field_10`, `19-hash-memory/ttl/bytes_per_field_100`, `19-hash-memory/ttl/bytes_per_field_1000`, `19-hash-memory/ttl/bytes_per_field_100000`, `19-hash-memory/ttl/bytes_per_field_3000000`, `19-hash-memory/ttl/bytes_per_field_3211264`, `19-hash-memory/ttl/bytes_per_field_3211265`, `19-hash-memory/ttl/encoding_10`, `19-hash-memory/ttl/encoding_100`, `19-hash-memory/ttl/encoding_1000`, `19-hash-memory/ttl/encoding_100000`, `19-hash-memory/ttl/encoding_3000000`, `19-hash-memory/ttl/encoding_3211264`, `19-hash-memory/ttl/encoding_3211265`, `19-hash-memory/ttl/load_100000_s`, `19-hash-memory/ttl/load_1000_s`, `19-hash-memory/ttl/load_100_s`, `19-hash-memory/ttl/load_10_s`, `19-hash-memory/ttl/load_3000000_s`, `19-hash-memory/ttl/load_3211264_s`, `19-hash-memory/ttl/load_3211265_s`, `20-envoy-ratelimit/default/keys_without_ttl`, `20-envoy-ratelimit/default/ops_c200`, `20-envoy-ratelimit/default/ops_c500`, `20-envoy-ratelimit/default/p99_ms_c200`, `20-envoy-ratelimit/default/p99_ms_c500`, `31-zset-memory/float/bytes_per_member_10`, `31-zset-memory/float/bytes_per_member_100`, `31-zset-memory/float/bytes_per_member_1000`, `31-zset-memory/float/bytes_per_member_100000`, `31-zset-memory/float/bytes_per_member_128`, `31-zset-memory/float/bytes_per_member_129`, `31-zset-memory/float/bytes_per_member_3000000`, `31-zset-memory/float/encoding_10`, `31-zset-memory/float/encoding_100`, `31-zset-memory/float/encoding_1000`, `31-zset-memory/float/encoding_100000`, `31-zset-memory/float/encoding_128`, `31-zset-memory/float/encoding_129`, `31-zset-memory/float/encoding_3000000`, `31-zset-memory/float/load_100000_s`, `31-zset-memory/float/load_1000_s`, `31-zset-memory/float/load_100_s`, `31-zset-memory/float/load_10_s`, `31-zset-memory/float/load_128_s`, `31-zset-memory/float/load_129_s`, `31-zset-memory/float/load_3000000_s`, `31-zset-memory/int/bytes_per_member_10`, `31-zset-memory/int/bytes_per_member_100`, `31-zset-memory/int/bytes_per_member_1000`, `31-zset-memory/int/bytes_per_member_100000`, `31-zset-memory/int/bytes_per_member_128`, `31-zset-memory/int/bytes_per_member_129`, `31-zset-memory/int/bytes_per_member_3000000`, `31-zset-memory/int/encoding_10`, `31-zset-memory/int/encoding_100`, `31-zset-memory/int/encoding_1000`, `31-zset-memory/int/encoding_100000`, `31-zset-memory/int/encoding_128`, `31-zset-memory/int/encoding_129`, `31-zset-memory/int/encoding_3000000`, `31-zset-memory/int/load_100000_s`, `31-zset-memory/int/load_1000_s`, `31-zset-memory/int/load_100_s`, `31-zset-memory/int/load_10_s`, `31-zset-memory/int/load_128_s`, `31-zset-memory/int/load_129_s`, `31-zset-memory/int/load_3000000_s`, `34-kong-ratelimit/default/eval_plain_keys_without_ttl`, `34-kong-ratelimit/default/eval_plain_ops_c200`, `34-kong-ratelimit/default/eval_plain_ops_c500`, `34-kong-ratelimit/default/eval_plain_p99_ms_c200`, `34-kong-ratelimit/default/eval_plain_p99_ms_c500`, `34-kong-ratelimit/default/eval_tag_keys_without_ttl`, `34-kong-ratelimit/default/eval_tag_ops_c200`, `34-kong-ratelimit/default/eval_tag_ops_c500`, `34-kong-ratelimit/default/eval_tag_p99_ms_c200`, `34-kong-ratelimit/default/eval_tag_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_plain_ops_c200`, `34-kong-ratelimit/default/evalsha_plain_ops_c500`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_tag_ops_c200`, `34-kong-ratelimit/default/evalsha_tag_ops_c500`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c500`, `34-kong-ratelimit/serial/eval_plain_keys_without_ttl`, `34-kong-ratelimit/serial/eval_plain_ops_c200`, `34-kong-ratelimit/serial/eval_plain_ops_c500`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c200`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c500`, `34-kong-ratelimit/serial/eval_tag_keys_without_ttl`, `34-kong-ratelimit/serial/eval_tag_ops_c200`, `34-kong-ratelimit/serial/eval_tag_ops_c500`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c200`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_plain_ops_c200`, `34-kong-ratelimit/serial/evalsha_plain_ops_c500`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_tag_ops_c200`, `34-kong-ratelimit/serial/evalsha_tag_ops_c500`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c500`, `36-litellm-ratelimit/default/keys_without_ttl`, `36-litellm-ratelimit/default/parallel_key_team_ops_c200`, `36-litellm-ratelimit/default/parallel_key_team_ops_c500`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/request_mix_ops_c200`, `36-litellm-ratelimit/default/request_mix_ops_c500`, `36-litellm-ratelimit/default/request_mix_p99_ms_c200`, `36-litellm-ratelimit/default/request_mix_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_ops_c200`, `36-litellm-ratelimit/default/rpm_key_ops_c500`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_team_ops_c200`, `36-litellm-ratelimit/default/rpm_key_team_ops_c500`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/tpm_key_team_ops_c200`, `36-litellm-ratelimit/default/tpm_key_team_ops_c500`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c500`, `38-centrifuge-history/default/list_add_many_per_s`, `38-centrifuge-history/default/list_add_one_per_s`, `38-centrifuge-history/default/list_read_many_per_s`, `38-centrifuge-history/default/list_read_one_per_s`, `38-centrifuge-history/default/stream_add_many_per_s`, `38-centrifuge-history/default/stream_add_one_per_s`, `38-centrifuge-history/default/xrange_many_per_s`, `38-centrifuge-history/default/xrange_one_per_s`, `38-centrifuge-history/default/xrevrange_many_per_s`, `38-centrifuge-history/default/xrevrange_one_per_s`, `38-centrifuge-history/threads4/list_add_many_per_s`, `38-centrifuge-history/threads4/list_add_one_per_s`, `38-centrifuge-history/threads4/list_read_many_per_s`, `38-centrifuge-history/threads4/list_read_one_per_s`, `38-centrifuge-history/threads4/stream_add_many_per_s`, `38-centrifuge-history/threads4/stream_add_one_per_s`, `38-centrifuge-history/threads4/xrange_many_per_s`, `38-centrifuge-history/threads4/xrange_one_per_s`, `38-centrifuge-history/threads4/xrevrange_many_per_s`, `38-centrifuge-history/threads4/xrevrange_one_per_s`, `39-bgsave-strings/mixed/bgsave_ok`, `39-bgsave-strings/mixed/bgsave_s`, `39-bgsave-strings/mixed/fits_1_5gib`, `39-bgsave-strings/mixed/idle_mib`, `39-bgsave-strings/mixed/peak_mib`, `39-bgsave-strings/mixed/peak_x_idle`, `39-bgsave-strings/mixed/writes`, `39-bgsave-strings/small64/bgsave_ok`, `39-bgsave-strings/small64/bgsave_s`, `39-bgsave-strings/small64/fits_1_5gib`, `39-bgsave-strings/small64/idle_mib`, `39-bgsave-strings/small64/peak_mib`, `39-bgsave-strings/small64/peak_x_idle`, `39-bgsave-strings/small64/writes`, `40-wp-object-cache/d2048/bytes_per_key`, `40-wp-object-cache/d2048/get_p50_ms`, `40-wp-object-cache/d2048/get_p99_ms`, `40-wp-object-cache/d2048/get_rps`, `40-wp-object-cache/d2048/keys`, `40-wp-object-cache/d2048/rss_mib`, `40-wp-object-cache/d2048/set_p50_ms`, `40-wp-object-cache/d2048/set_p99_ms`, `40-wp-object-cache/d2048/set_rps`, `40-wp-object-cache/d2048/used_memory_mib`, `40-wp-object-cache/d512/bytes_per_key`, `40-wp-object-cache/d512/get_p50_ms`, `40-wp-object-cache/d512/get_p99_ms`, `40-wp-object-cache/d512/get_rps`, `40-wp-object-cache/d512/keys`, `40-wp-object-cache/d512/rss_mib`, `40-wp-object-cache/d512/set_p50_ms`, `40-wp-object-cache/d512/set_p99_ms`, `40-wp-object-cache/d512/set_rps`, `40-wp-object-cache/d512/used_memory_mib`, `41-ft-hnsw-vs-redis/d384/build_docs_per_s`, `41-ft-hnsw-vs-redis/d384/narrow_default_qps`, `41-ft-hnsw-vs-redis/d384/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_default_qps`, `41-ft-hnsw-vs-redis/d384/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef100_qps`, `41-ft-hnsw-vs-redis/d384/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef200_qps`, `41-ft-hnsw-vs-redis/d384/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef50_qps`, `41-ft-hnsw-vs-redis/d384/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d384/peak_rss_mib`, `41-ft-hnsw-vs-redis/d384/wide_default_qps`, `41-ft-hnsw-vs-redis/d384/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/build_docs_per_s`, `41-ft-hnsw-vs-redis/d64/knn_max_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/knn_p99_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/narrow_default_qps`, `41-ft-hnsw-vs-redis/d64/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_default_qps`, `41-ft-hnsw-vs-redis/d64/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef100_qps`, `41-ft-hnsw-vs-redis/d64/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef200_qps`, `41-ft-hnsw-vs-redis/d64/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef50_qps`, `41-ft-hnsw-vs-redis/d64/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/peak_rss_mib`, `41-ft-hnsw-vs-redis/d64/wide_default_qps`, `41-ft-hnsw-vs-redis/d64/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef50_recall_at_10`, `42-alone-scripts-mix/default/appwrite_ops_c200`, `42-alone-scripts-mix/default/appwrite_ops_c500`, `42-alone-scripts-mix/default/appwrite_p50_ms_c200`, `42-alone-scripts-mix/default/appwrite_p50_ms_c500`, `42-alone-scripts-mix/default/appwrite_p999_ms_c200`, `42-alone-scripts-mix/default/appwrite_p999_ms_c500`, `42-alone-scripts-mix/default/appwrite_p99_ms_c200`, `42-alone-scripts-mix/default/appwrite_p99_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_ops_c200`, `42-alone-scripts-mix/default/appwrite_tag_ops_c500`, `42-alone-scripts-mix/default/appwrite_tag_p50_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p50_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_p999_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p999_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_p99_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p99_ms_c500`, `42-alone-scripts-mix/default/cad_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/cad_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/cad_ops_c200`, `42-alone-scripts-mix/default/cad_ops_c500`, `42-alone-scripts-mix/default/cad_p50_ms_c200`, `42-alone-scripts-mix/default/cad_p50_ms_c500`, `42-alone-scripts-mix/default/cad_p999_ms_c200`, `42-alone-scripts-mix/default/cad_p999_ms_c500`, `42-alone-scripts-mix/default/cad_p99_ms_c200`, `42-alone-scripts-mix/default/cad_p99_ms_c500`, `42-alone-scripts-mix/default/cad_tag_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/cad_tag_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/cad_tag_ops_c200`, `42-alone-scripts-mix/default/cad_tag_ops_c500`, `42-alone-scripts-mix/default/cad_tag_p50_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p50_ms_c500`, `42-alone-scripts-mix/default/cad_tag_p999_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p999_ms_c500`, `42-alone-scripts-mix/default/cad_tag_p99_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/nextcloud_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_ops_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_ops_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p50_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p50_ms_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p999_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p999_ms_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p99_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_ops_c200`, `42-alone-scripts-mix/default/nextcloud_ops_c500`, `42-alone-scripts-mix/default/nextcloud_p50_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p50_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p999_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p999_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p99_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p99_over_noscript_c200`, `42-alone-scripts-mix/default/nextcloud_p99_over_noscript_c500`, `42-alone-scripts-mix/default/superset_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/superset_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/superset_ops_c200`, `42-alone-scripts-mix/default/superset_ops_c500`, `42-alone-scripts-mix/default/superset_p50_ms_c200`, `42-alone-scripts-mix/default/superset_p50_ms_c500`, `42-alone-scripts-mix/default/superset_p999_ms_c200`, `42-alone-scripts-mix/default/superset_p999_ms_c500`, `42-alone-scripts-mix/default/superset_p99_ms_c200`, `42-alone-scripts-mix/default/superset_p99_ms_c500`, `43-slab-churn/b100-c10/load_rss_mib`, `43-slab-churn/b100-c10/load_used_mib`, `43-slab-churn/b100-c10/peak_rss_mib`, `43-slab-churn/b100-c10/peak_vs_off`, `43-slab-churn/b100-c10/peak_x_load`, `43-slab-churn/b100-c10/peak_x_load_off`, `43-slab-churn/b100-c10/settled_rss_mib`, `43-slab-churn/b100-c10/settled_used_mib`, `43-slab-churn/b100-c10/settled_x_load`, `43-slab-churn/b100-c20/load_rss_mib`, `43-slab-churn/b100-c20/load_used_mib`, `43-slab-churn/b100-c20/peak_rss_mib`, `43-slab-churn/b100-c20/peak_vs_off`, `43-slab-churn/b100-c20/peak_x_load`, `43-slab-churn/b100-c20/peak_x_load_off`, `43-slab-churn/b100-c20/settled_rss_mib`, `43-slab-churn/b100-c20/settled_used_mib`, `43-slab-churn/b100-c20/settled_x_load`, `43-slab-churn/kb1-c10/load_rss_mib`, `43-slab-churn/kb1-c10/load_used_mib`, `43-slab-churn/kb1-c10/peak_rss_mib`, `43-slab-churn/kb1-c10/peak_vs_off`, `43-slab-churn/kb1-c10/peak_x_load`, `43-slab-churn/kb1-c10/peak_x_load_off`, `43-slab-churn/kb1-c10/settled_rss_mib`, `43-slab-churn/kb1-c10/settled_used_mib`, `43-slab-churn/kb1-c10/settled_x_load`, `43-slab-churn/kb1-c20/load_rss_mib`, `43-slab-churn/kb1-c20/load_used_mib`, `43-slab-churn/kb1-c20/peak_rss_mib`, `43-slab-churn/kb1-c20/peak_vs_off`, `43-slab-churn/kb1-c20/peak_x_load`, `43-slab-churn/kb1-c20/peak_x_load_off`, `43-slab-churn/kb1-c20/settled_rss_mib`, `43-slab-churn/kb1-c20/settled_used_mib`, `43-slab-churn/kb1-c20/settled_x_load`, `43-slab-churn/mixed-c10/load_rss_mib`, `43-slab-churn/mixed-c10/load_used_mib`, `43-slab-churn/mixed-c10/peak_rss_mib`, `43-slab-churn/mixed-c10/peak_x_load`, `43-slab-churn/mixed-c10/settled_rss_mib`, `43-slab-churn/mixed-c10/settled_used_mib`, `43-slab-churn/mixed-c10/settled_x_load`, `43-slab-churn/mixed-c20/load_rss_mib`, `43-slab-churn/mixed-c20/load_used_mib`, `43-slab-churn/mixed-c20/peak_rss_mib`, `43-slab-churn/mixed-c20/peak_x_load`, `43-slab-churn/mixed-c20/settled_rss_mib`, `43-slab-churn/mixed-c20/settled_used_mib`, `43-slab-churn/mixed-c20/settled_x_load`, `43-slab-churn/pass-latency/get_ops_per_s_pass`, `43-slab-churn/pass-latency/get_p999_ms`, `43-slab-churn/pass-latency/get_p99_excess_ms`, `43-slab-churn/pass-latency/get_p99_idle_ms`, `43-slab-churn/pass-latency/get_p99_ms`, `43-slab-churn/pass-latency/get_p99_pass_over_idle`, `43-slab-churn/pass-latency/pass_s`, `43-slab-churn/pass-latency/set_ops_per_s_pass`, `43-slab-churn/pass-latency/set_p999_ms`, `43-slab-churn/pass-latency/set_p99_excess_ms`, `43-slab-churn/pass-latency/set_p99_idle_ms`, `43-slab-churn/pass-latency/set_p99_ms`, `43-slab-churn/pass-latency/set_p99_pass_over_idle`, `43-slab-churn/snapshot/bgsave_rss_mib`, `43-slab-churn/snapshot/final_rss_mib`, `43-slab-churn/snapshot/final_used_mib`, `43-slab-churn/snapshot/final_x_used`, `43-slab-churn/snapshot/load_rss_mib`, `43-slab-churn/snapshot/peak_rss_mib`, `43-slab-churn/snapshot/rewrite_rss_mib`, `44-vector-sets-hnsw/cohere768_100k/bytes_per_vector`, `44-vector-sets-hnsw/cohere768_100k/graph_ready_s`, `44-vector-sets-hnsw/cohere768_100k/recall_at_10`, `44-vector-sets-hnsw/cohere768_100k/vadd_per_s`, `44-vector-sets-hnsw/cohere768_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/cohere768_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/cohere768_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/cohere768_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/cohere768_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/cohere768_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/cohere768_100k/vsim_qps_c1`, `44-vector-sets-hnsw/cohere768_100k/vsim_qps_c50`, `44-vector-sets-hnsw/cohere768_100k/vsim_qps_c8`, `44-vector-sets-hnsw/cohere768_100k_noquant/bytes_per_vector`, `44-vector-sets-hnsw/cohere768_100k_noquant/graph_ready_s`, `44-vector-sets-hnsw/cohere768_100k_noquant/recall_at_10`, `44-vector-sets-hnsw/cohere768_100k_noquant/vadd_per_s`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p50_ms_c1`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p50_ms_c50`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p50_ms_c8`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p99_ms_c1`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p99_ms_c50`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p99_ms_c8`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_qps_c1`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_qps_c50`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_qps_c8`, `44-vector-sets-hnsw/glove100_100k/bytes_per_vector`, `44-vector-sets-hnsw/glove100_100k/graph_ready_s`, `44-vector-sets-hnsw/glove100_100k/recall_at_10`, `44-vector-sets-hnsw/glove100_100k/vadd_per_s`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k/recall_at_10`, `44-vector-sets-hnsw/sift128_100k/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k_default/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k_default/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k_default/recall_at_10`, `44-vector-sets-hnsw/sift128_100k_default/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k_noquant/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k_noquant/recall_at_10`, `44-vector-sets-hnsw/sift128_100k_noquant/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_10k/bytes_per_vector`, `44-vector-sets-hnsw/sift128_10k/graph_ready_s`, `44-vector-sets-hnsw/sift128_10k/recall_at_10`, `44-vector-sets-hnsw/sift128_10k/vadd_per_s`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_1m/bytes_per_vector`, `44-vector-sets-hnsw/sift128_1m/graph_ready_s`, `44-vector-sets-hnsw/sift128_1m/recall_at_10`, `44-vector-sets-hnsw/sift128_1m/vadd_per_s`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c8`, `46-values-near-slab-limits/near-2k/cpu_step_2016_2028`, `46-values-near-slab-limits/near-2k/cpu_us_1900`, `46-values-near-slab-limits/near-2k/cpu_us_2000`, `46-values-near-slab-limits/near-2k/cpu_us_2016`, `46-values-near-slab-limits/near-2k/cpu_us_2028`, `46-values-near-slab-limits/near-2k/cpu_us_2100`, `46-values-near-slab-limits/near-2k/cpu_us_2200`, `46-values-near-slab-limits/near-2k/rss_b_1900`, `46-values-near-slab-limits/near-2k/rss_b_2000`, `46-values-near-slab-limits/near-2k/rss_b_2016`, `46-values-near-slab-limits/near-2k/rss_b_2028`, `46-values-near-slab-limits/near-2k/rss_b_2100`, `46-values-near-slab-limits/near-2k/rss_b_2200`, `46-values-near-slab-limits/near-2k/set_kops_1900`, `46-values-near-slab-limits/near-2k/set_kops_2000`, `46-values-near-slab-limits/near-2k/set_kops_2016`, `46-values-near-slab-limits/near-2k/set_kops_2028`, `46-values-near-slab-limits/near-2k/set_kops_2100`, `46-values-near-slab-limits/near-2k/set_kops_2200`, `46-values-near-slab-limits/near-2k/step_2016_2028`, `46-values-near-slab-limits/near-2k/used_b_1900`, `46-values-near-slab-limits/near-2k/used_b_2000`, `46-values-near-slab-limits/near-2k/used_b_2016`, `46-values-near-slab-limits/near-2k/used_b_2028`, `46-values-near-slab-limits/near-2k/used_b_2100`, `46-values-near-slab-limits/near-2k/used_b_2200`, `46-values-near-slab-limits/near-2k/worst_overhead_pct`, `46-values-near-slab-limits/near-4k/cpu_step_4048_4056`, `46-values-near-slab-limits/near-4k/cpu_step_4064_4072`, `46-values-near-slab-limits/near-4k/cpu_step_4088_4100`, `46-values-near-slab-limits/near-4k/cpu_us_3500`, `46-values-near-slab-limits/near-4k/cpu_us_3600`, `46-values-near-slab-limits/near-4k/cpu_us_3700`, `46-values-near-slab-limits/near-4k/cpu_us_3800`, `46-values-near-slab-limits/near-4k/cpu_us_3900`, `46-values-near-slab-limits/near-4k/cpu_us_4000`, `46-values-near-slab-limits/near-4k/cpu_us_4048`, `46-values-near-slab-limits/near-4k/cpu_us_4056`, `46-values-near-slab-limits/near-4k/cpu_us_4064`, `46-values-near-slab-limits/near-4k/cpu_us_4072`, `46-values-near-slab-limits/near-4k/cpu_us_4088`, `46-values-near-slab-limits/near-4k/cpu_us_4100`, `46-values-near-slab-limits/near-4k/cpu_us_4200`, `46-values-near-slab-limits/near-4k/cpu_us_4300`, `46-values-near-slab-limits/near-4k/cpu_us_4400`, `46-values-near-slab-limits/near-4k/cpu_us_4500`, `46-values-near-slab-limits/near-4k/rss_b_3500`, `46-values-near-slab-limits/near-4k/rss_b_3600`, `46-values-near-slab-limits/near-4k/rss_b_3700`, `46-values-near-slab-limits/near-4k/rss_b_3800`, `46-values-near-slab-limits/near-4k/rss_b_3900`, `46-values-near-slab-limits/near-4k/rss_b_4000`, `46-values-near-slab-limits/near-4k/rss_b_4048`, `46-values-near-slab-limits/near-4k/rss_b_4056`, `46-values-near-slab-limits/near-4k/rss_b_4064`, `46-values-near-slab-limits/near-4k/rss_b_4072`, `46-values-near-slab-limits/near-4k/rss_b_4088`, `46-values-near-slab-limits/near-4k/rss_b_4100`, `46-values-near-slab-limits/near-4k/rss_b_4200`, `46-values-near-slab-limits/near-4k/rss_b_4300`, `46-values-near-slab-limits/near-4k/rss_b_4400`, `46-values-near-slab-limits/near-4k/rss_b_4500`, `46-values-near-slab-limits/near-4k/set_kops_3500`, `46-values-near-slab-limits/near-4k/set_kops_3600`, `46-values-near-slab-limits/near-4k/set_kops_3700`, `46-values-near-slab-limits/near-4k/set_kops_3800`, `46-values-near-slab-limits/near-4k/set_kops_3900`, `46-values-near-slab-limits/near-4k/set_kops_4000`, `46-values-near-slab-limits/near-4k/set_kops_4048`, `46-values-near-slab-limits/near-4k/set_kops_4056`, `46-values-near-slab-limits/near-4k/set_kops_4064`, `46-values-near-slab-limits/near-4k/set_kops_4072`, `46-values-near-slab-limits/near-4k/set_kops_4088`, `46-values-near-slab-limits/near-4k/set_kops_4100`, `46-values-near-slab-limits/near-4k/set_kops_4200`, `46-values-near-slab-limits/near-4k/set_kops_4300`, `46-values-near-slab-limits/near-4k/set_kops_4400`, `46-values-near-slab-limits/near-4k/set_kops_4500`, `46-values-near-slab-limits/near-4k/step_4048_4056`, `46-values-near-slab-limits/near-4k/step_4064_4072`, `46-values-near-slab-limits/near-4k/step_4088_4100`, `46-values-near-slab-limits/near-4k/used_b_3500`, `46-values-near-slab-limits/near-4k/used_b_3600`, `46-values-near-slab-limits/near-4k/used_b_3700`, `46-values-near-slab-limits/near-4k/used_b_3800`, `46-values-near-slab-limits/near-4k/used_b_3900`, `46-values-near-slab-limits/near-4k/used_b_4000`, `46-values-near-slab-limits/near-4k/used_b_4048`, `46-values-near-slab-limits/near-4k/used_b_4056`, `46-values-near-slab-limits/near-4k/used_b_4064`, `46-values-near-slab-limits/near-4k/used_b_4072`, `46-values-near-slab-limits/near-4k/used_b_4088`, `46-values-near-slab-limits/near-4k/used_b_4100`, `46-values-near-slab-limits/near-4k/used_b_4200`, `46-values-near-slab-limits/near-4k/used_b_4300`, `46-values-near-slab-limits/near-4k/used_b_4400`, `46-values-near-slab-limits/near-4k/used_b_4500`, `46-values-near-slab-limits/near-4k/worst_overhead_pct`, `46-values-near-slab-limits/near-max/cpu_step_26192_26208`, `46-values-near-slab-limits/near-max/cpu_us_24000`, `46-values-near-slab-limits/near-max/cpu_us_25000`, `46-values-near-slab-limits/near-max/cpu_us_26000`, `46-values-near-slab-limits/near-max/cpu_us_26192`, `46-values-near-slab-limits/near-max/cpu_us_26208`, `46-values-near-slab-limits/near-max/cpu_us_27000`, `46-values-near-slab-limits/near-max/cpu_us_28000`, `46-values-near-slab-limits/near-max/rss_b_24000`, `46-values-near-slab-limits/near-max/rss_b_25000`, `46-values-near-slab-limits/near-max/rss_b_26000`, `46-values-near-slab-limits/near-max/rss_b_26192`, `46-values-near-slab-limits/near-max/rss_b_26208`, `46-values-near-slab-limits/near-max/rss_b_27000`, `46-values-near-slab-limits/near-max/rss_b_28000`, `46-values-near-slab-limits/near-max/set_kops_24000`, `46-values-near-slab-limits/near-max/set_kops_25000`, `46-values-near-slab-limits/near-max/set_kops_26000`, `46-values-near-slab-limits/near-max/set_kops_26192`, `46-values-near-slab-limits/near-max/set_kops_26208`, `46-values-near-slab-limits/near-max/set_kops_27000`, `46-values-near-slab-limits/near-max/set_kops_28000`, `46-values-near-slab-limits/near-max/step_26192_26208`, `46-values-near-slab-limits/near-max/used_b_24000`, `46-values-near-slab-limits/near-max/used_b_25000`, `46-values-near-slab-limits/near-max/used_b_26000`, `46-values-near-slab-limits/near-max/used_b_26192`, `46-values-near-slab-limits/near-max/used_b_26208`, `46-values-near-slab-limits/near-max/used_b_27000`, `46-values-near-slab-limits/near-max/used_b_28000`, `46-values-near-slab-limits/near-max/worst_overhead_pct`, `49-request-response/tokio4/c16_client_cpus`, `49-request-response/tokio4/c16_ops_per_s`, `49-request-response/tokio4/c16_p50_us`, `49-request-response/tokio4/c16_p99_us`, `49-request-response/tokio4/c16_server_cpus`, `49-request-response/tokio4/c1_client_cpus`, `49-request-response/tokio4/c1_ops_per_s`, `49-request-response/tokio4/c1_p50_us`, `49-request-response/tokio4/c1_p99_us`, `49-request-response/tokio4/c1_server_cpus`, `49-request-response/tokio4/c48_client_cpus`, `49-request-response/tokio4/c48_ops_per_s`, `49-request-response/tokio4/c48_p50_us`, `49-request-response/tokio4/c48_p99_us`, `49-request-response/tokio4/c48_server_cpus`, `49-request-response/tokio4/c4_client_cpus`, `49-request-response/tokio4/c4_ops_per_s`, `49-request-response/tokio4/c4_p50_us`, `49-request-response/tokio4/c4_p99_us`, `49-request-response/tokio4/c4_server_cpus`, `49-request-response/tokio4/c500_client_cpus`, `49-request-response/tokio4/c500_ops_per_s`, `49-request-response/tokio4/c500_p50_us`, `49-request-response/tokio4/c500_p99_us`, `49-request-response/tokio4/c500_server_cpus`, `49-request-response/tokio8/c16_client_cpus`, `49-request-response/tokio8/c16_ops_per_s`, `49-request-response/tokio8/c16_p50_us`, `49-request-response/tokio8/c16_p99_us`, `49-request-response/tokio8/c16_server_cpus`, `49-request-response/tokio8/c1_client_cpus`, `49-request-response/tokio8/c1_ops_per_s`, `49-request-response/tokio8/c1_p50_us`, `49-request-response/tokio8/c1_p99_us`, `49-request-response/tokio8/c1_server_cpus`, `49-request-response/tokio8/c48_client_cpus`, `49-request-response/tokio8/c48_ops_per_s`, `49-request-response/tokio8/c48_p50_us`, `49-request-response/tokio8/c48_p99_us`, `49-request-response/tokio8/c48_server_cpus`, `49-request-response/tokio8/c4_client_cpus`, `49-request-response/tokio8/c4_ops_per_s`, `49-request-response/tokio8/c4_p50_us`, `49-request-response/tokio8/c4_p99_us`, `49-request-response/tokio8/c4_server_cpus`, `49-request-response/tokio8/c500_client_cpus`, `49-request-response/tokio8/c500_ops_per_s`, `49-request-response/tokio8/c500_p50_us`, `49-request-response/tokio8/c500_p99_us`, `49-request-response/tokio8/c500_server_cpus`, `49-request-response/uring4/c16_client_cpus`, `49-request-response/uring4/c16_ops_per_s`, `49-request-response/uring4/c16_p50_us`, `49-request-response/uring4/c16_p99_us`, `49-request-response/uring4/c16_server_cpus`, `49-request-response/uring4/c1_client_cpus`, `49-request-response/uring4/c1_ops_per_s`, `49-request-response/uring4/c1_p50_us`, `49-request-response/uring4/c1_p99_us`, `49-request-response/uring4/c1_server_cpus`, `49-request-response/uring4/c48_client_cpus`, `49-request-response/uring4/c48_ops_per_s`, `49-request-response/uring4/c48_p50_us`, `49-request-response/uring4/c48_p99_us`, `49-request-response/uring4/c48_server_cpus`, `49-request-response/uring4/c4_client_cpus`, `49-request-response/uring4/c4_ops_per_s`, `49-request-response/uring4/c4_p50_us`, `49-request-response/uring4/c4_p99_us`, `49-request-response/uring4/c4_server_cpus`, `49-request-response/uring4/c500_client_cpus`, `49-request-response/uring4/c500_ops_per_s`, `49-request-response/uring4/c500_p50_us`, `49-request-response/uring4/c500_p99_us`, `49-request-response/uring4/c500_server_cpus`, `50-keys-wildcard/uring4/get_max_scan_ms`, `50-keys-wildcard/uring4/get_ops_noscan`, `50-keys-wildcard/uring4/get_ops_scan`, `50-keys-wildcard/uring4/get_p999_noscan_ms`, `50-keys-wildcard/uring4/get_p999_scan_ms`, `50-keys-wildcard/uring4/get_p99_scan_ms`, `50-keys-wildcard/uring4/keys_ms`, `50-keys-wildcard/uring4/keys_scan_ms`, `51-filtered-flat-knn/flat1536/big_c64_lookups_per_s`, `51-filtered-flat-knn/flat1536/big_c64_p99_ms`, `51-filtered-flat-knn/flat1536/big_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/big_c8_p99_ms`, `51-filtered-flat-knn/flat1536/load_docs_per_s`, `51-filtered-flat-knn/flat1536/none_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/none_c8_p99_ms`, `51-filtered-flat-knn/flat1536/small_c64_lookups_per_s`, `51-filtered-flat-knn/flat1536/small_c64_p99_ms`, `51-filtered-flat-knn/flat1536/small_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/small_c8_p99_ms`, `51-filtered-flat-knn/flat1536/used_memory_per_doc`, `51-filtered-flat-knn/flat1536/wrong_top5`, `54-yii2-mutex/uring4/eval_p50_us`, `54-yii2-mutex/uring4/eval_p99_us`, `54-yii2-mutex/uring4/ops_per_s`, `54-yii2-mutex/uring4/server_cpus`, `54-yii2-mutex/uring4/set_p50_us`, `54-yii2-mutex/uring4/set_p99_us`, `56-burst-between-commands/tokio/burst_cpu_us`, `56-burst-between-commands/tokio/burst_reads`, `56-burst-between-commands/tokio/slow_cpu_us`, `56-burst-between-commands/uring/burst_cpu_us`, `56-burst-between-commands/uring/burst_reads`, `56-burst-between-commands/uring/slow_cpu_us`, `63-scripts-one-key/uring2/hot_eval_ops`, `63-scripts-one-key/uring2/hot_eval_p50_us`, `63-scripts-one-key/uring2/hot_eval_p99_us`, `63-scripts-one-key/uring2/hot_evalsha_ops`, `63-scripts-one-key/uring2/hot_evalsha_p50_us`, `63-scripts-one-key/uring2/hot_evalsha_p99_us`, `63-scripts-one-key/uring2/keys_ops`, `63-scripts-one-key/uring2/keys_p50_us`, `63-scripts-one-key/uring2/keys_p99_us`, `63-scripts-one-key/uring2/tags_ops`, `63-scripts-one-key/uring2/tags_p50_us`, `63-scripts-one-key/uring2/tags_p99_us`, `63-scripts-one-key/uring4/hot_eval_ops`, `63-scripts-one-key/uring4/hot_eval_p50_us`, `63-scripts-one-key/uring4/hot_eval_p99_us`, `63-scripts-one-key/uring4/hot_evalsha_ops`, `63-scripts-one-key/uring4/hot_evalsha_p50_us`, `63-scripts-one-key/uring4/hot_evalsha_p99_us`, `63-scripts-one-key/uring4/keys_ops`, `63-scripts-one-key/uring4/keys_p50_us`, `63-scripts-one-key/uring4/keys_p99_us`, `63-scripts-one-key/uring4/tags_ops`, `63-scripts-one-key/uring4/tags_p50_us`, `63-scripts-one-key/uring4/tags_p99_us`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_hits`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_server_us`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_hits`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_server_us`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_hits`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_server_us`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_hits`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_server_us`, `64-ft-and-small-large/gorse-1m/index_bytes_per_doc`, `64-ft-and-small-large/gorse-1m/load_docs_per_s`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_hits`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_server_us`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_hits`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_server_us`, `64-ft-and-small-large/gorse-1m/rec_sort_hits`, `64-ft-and-small-large/gorse-1m/rec_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_sort_server_us`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_hits`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_server_us`, `64-ft-and-small-large/gorse-1m/subset_sort_hits`, `64-ft-and-small-large/gorse-1m/subset_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/subset_sort_server_us`, `64-ft-and-small-large/gorse-1m/u2u_match_hits`, `64-ft-and-small-large/gorse-1m/u2u_match_p50_ms`, `64-ft-and-small-large/gorse-1m/u2u_match_server_us`

