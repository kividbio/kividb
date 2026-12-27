# Regression suite: release-1.3.1-e2ea8e9f-d4s_v5

Verdict: **ok**

2 rows failed against the recorded value and were cleared beside the previous release: 22-scan-large-count/t4/scan_call_us, 37-zrandmember-by-count/n100k/none_us

- WARN: candidate was built by rustc 1.100.1 and v1_2_2 by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2
- WARN: candidate_full was built by rustc 1.100.1 and v1_2_2_full by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2

- Machine: Standard_D4s_v5, 4 vCPU, Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz, kernel 7.0.0-1027-azure, glibc 2.39
- CPU: recorded on INTEL(R) XEON(R) PLATINUM 8573C / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz / Intel(R) Xeon(R) Platinum 8473C; now Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz
- calibration (indicative only): 106.3 ms for a fixed sha256 loop, 4 cores
- Client: Python 3.12.3, redis-py 5.2.1
- v1_2_2: `kividb 1.2.2`, sha256 `38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e`, rustc 1.100.0
- candidate: `kividb 1.3.1-rc3 (default build: no Lua, no TLS)`, sha256 `af4eb5742fa8cc071670823f136a3dc200b3eab51dd09f207897cf0c4703cf16`, rustc 1.100.1
- redis: `Redis server v=8.10.2 sha=00000000:1 malloc=jemalloc-5.3.0 bits=64 build=9bf8f030d85be6e5`, sha256 `c78ec057e135c63198507e031a2d14b900db9ddb1bc66a8c64164b2fcfb3e006`
- v1_2_2_full: `kividb 1.2.2`, sha256 `ac5e05fe1274fd1167780e512bc03aa103340f42525a2cef4a2a762e47317ad5`, rustc 1.100.0
- candidate_full: `kividb 1.3.1-rc3 (full build: Lua, TLS)`, sha256 `1e947d90a29a5a3959ff5e99a595969c82495933bb03671053cd25fc6c390674`, rustc 1.100.1
- not run, need more CPUs than this machine's 4 (run them with --min-cpus-only on one that big): 04-long-commands (8), 18-mastodon-feed-fanout (8), 19-hash-memory (8), 20-envoy-ratelimit (8), 31-zset-memory (8), 34-kong-ratelimit (8), 36-litellm-ratelimit (8), 38-centrifuge-history (8), 39-bgsave-strings (8), 40-wp-object-cache (8), 41-ft-hnsw-vs-redis (8), 42-alone-scripts-mix (8), 43-slab-churn (8), 44-vector-sets-hnsw (8), 46-values-near-slab-limits (8), 49-request-response (8), 50-keys-wildcard (8), 51-filtered-flat-knn (8), 54-yii2-mutex (8), 56-burst-between-commands (8), 63-scripts-one-key (8), 64-ft-and-small-large (8)
- candidate commit: `e2ea8e9fa830bef287a274a49e5cff8168e701f0`
- date: 2026-12-24; FULL=1, SCALE=1
- run time: 01-scan-match 119s, 02-growth-ping 702s, 03-give-back 198s, 05-stream-memory 108s, 06-stream-consumers 28s, 07-save-ping 10s, 08-ft-info 59s, 09-vector-sets 190s, 10-redisvl 11s, 11-migrate-conns 3s, 12-search-fanout 4s, 13-cluster-reshard 506s, 14-sinter-big-small 364s, 15-brpop-many-keys 324s, 16-random-sample 72s, 17-set-memory 264s, 21-list-memory 244s, 22-scan-large-count 40s, 23-pubsub-pattern-fanout 140s, 24-snapshot-size 426s, 25-centrifuge-scripts-publish 362s, 26-vector-sets-ann 590s, 27-ratelimit-restarted 760s, 28-ft-hnsw 576s, 29-unpipelined-commands 963s, 30-script-call-cost 549s, 32-default-threads 681s, 33-ft-aggregate-groupby 146s, 35-tokio-pipelined-reads 118s, 37-zrandmember-by-count 137s, 45-json-embedding-memory 101s, 47-bgsave-collections 275s, 48-zset-rank-range 73s, 52-small-lists-memory 295s, 53-large-string-writes 21s, 55-idle-connection-memory 92s, 57-xinfo-stream-nodes 45s, 58-rss-per-key 149s, 59-zremrangebylex 28s, 60-instruction-counts 1122s, 61-eviction-soak 1357s, 62-probabilistic-types 385s

Host speed (this host vs the recorded one; 1.00 = same, below 1 = slower), from v1.2.2 measured in both sessions: global 0.98x over 365 metrics
- 01-scan-match/default: 1.05x (8 metrics)
- 02-growth-ping/ex17m: 1.02x (1 metrics, too few: the recording host's factor is used)
- 02-growth-ping/tokio: 0.99x (1 metrics, too few: the recording host's factor is used)
- 02-growth-ping/uring1: 1.03x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/churn: 1.00x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/hashdel: 1.01x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/hdel: 1.05x (1 metrics, too few: the recording host's factor is used)
- 05-stream-memory/one1m: 1.04x (1 metrics, too few: the recording host's factor is used)
- 05-stream-memory/shapes: 0.99x (6 metrics)
- 06-stream-consumers/pel: 0.91x (8 metrics)
- 07-save-ping/tokio1: 0.99x (1 metrics, too few: the recording host's factor is used)
- 08-ft-info/ftinfo: 0.97x (6 metrics)
- 09-vector-sets/bin_768_50k: 1.08x (2 metrics, too few: the recording host's factor is used)
- 09-vector-sets/f32_768_10k: 0.96x (3 metrics)
- 09-vector-sets/q8_768_10k: 0.88x (3 metrics)
- 09-vector-sets/q8_768_50k: 1.08x (2 metrics, too few: the recording host's factor is used)
- 11-migrate-conns/migrate: 0.89x (1 metrics, too few: the recording host's factor is used)
- 12-search-fanout/cluster3: 0.94x (1 metrics, too few: the recording host's factor is used)
- 13-cluster-reshard/reshard1000: 0.98x (2 metrics, too few: the recording host's factor is used)
- 14-sinter-big-small/default: 1.00x (14 metrics)
- 14-sinter-big-small/n20m: 1.03x (7 metrics)
- 14-sinter-big-small/sunion: 1.03x (1 metrics, too few: the recording host's factor is used)
- 16-random-sample/n100: 0.86x (12 metrics)
- 16-random-sample/n10k: 1.07x (12 metrics)
- 16-random-sample/n1m: 0.95x (12 metrics)
- 17-set-memory/ints: 1.19x (8 metrics)
- 17-set-memory/strings: 1.60x (8 metrics)
- 21-list-memory/packed: 1.00x (4 metrics)
- 21-list-memory/plain: 1.00x (4 metrics)
- 21-list-memory/short: 1.00x (4 metrics)
- 22-scan-large-count/t4: 1.07x (3 metrics)
- 23-pubsub-pattern-fanout/channel: 0.98x (2 metrics, too few: the recording host's factor is used)
- 23-pubsub-pattern-fanout/pattern: 0.91x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/coll-default: 1.07x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/coll-yes: 0.97x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/issue-default: 0.81x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/issue-yes: 1.00x (2 metrics, too few: the recording host's factor is used)
- 25-centrifuge-scripts-publish/publish: 0.94x (2 metrics, too few: the recording host's factor is used)
- 25-centrifuge-scripts-publish/scripts: 0.91x (2 metrics, too few: the recording host's factor is used)
- 26-vector-sets-ann/cohere768_100k: 0.97x (4 metrics)
- 26-vector-sets-ann/glove100_100k: 1.00x (4 metrics)
- 27-ratelimit-restarted/t2: 1.04x (5 metrics)
- 28-ft-hnsw/beside: 0.90x (2 metrics, too few: the recording host's factor is used)
- 28-ft-hnsw/pipeline: 0.92x (4 metrics)
- 28-ft-hnsw/pipeline-n3: 0.91x (4 metrics)
- 30-script-call-cost/scripts: 0.91x (12 metrics)
- 32-default-threads/shared: 1.01x (8 metrics)
- 33-ft-aggregate-groupby/docs2m: 1.00x (4 metrics)
- 35-tokio-pipelined-reads/tokio: 0.99x (3 metrics)
- 37-zrandmember-by-count/n100k: 0.92x (22 metrics)
- 37-zrandmember-by-count/n1k: 0.95x (22 metrics)
- 37-zrandmember-by-count/n1m: 0.84x (22 metrics)
- 45-json-embedding-memory/flat: 1.01x (1 metrics, too few: the recording host's factor is used)
- 45-json-embedding-memory/hnsw: 0.94x (1 metrics, too few: the recording host's factor is used)
- 45-json-embedding-memory/plain: 1.73x (1 metrics, too few: the recording host's factor is used)
- 48-zset-rank-range/n100k: 0.99x (15 metrics)
- 48-zset-rank-range/n1k: 0.96x (15 metrics)
- 48-zset-rank-range/n1m: 0.97x (15 metrics)
- 52-small-lists-memory/load: 1.89x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/load-batch: 1.39x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/size32: 1.55x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/size64: 1.21x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/timeline: 1.18x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/tiny: 2.05x (1 metrics, too few: the recording host's factor is used)
- 53-large-string-writes/s64m: 1.00x (14 metrics)
- 55-idle-connection-memory/tokio-idle: 0.64x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/tokio-ping: 1.25x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/uring-idle: 1.19x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/uring-ping: 0.99x (1 metrics, too few: the recording host's factor is used)
- 57-xinfo-stream-nodes/s1m: 1.00x (10 metrics)
- 59-zremrangebylex/n100k: 0.97x (4 metrics)
- 59-zremrangebylex/n10k: 0.98x (4 metrics)
- 59-zremrangebylex/n1m: 0.97x (4 metrics)
- recorded on Standard_D4s_v5 / ?: 0.99x (40 metrics)
- recorded on Standard_D4s_v5 / INTEL(R) XEON(R) PLATINUM 8573C: 0.91x (98 metrics)
- recorded on Standard_D4s_v5 / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz: 1.00x (227 metrics)

Metrics whose own v1.2.2 factor differs from their group's by more than 1.3x (rule applied in brackets):

- 16-random-sample/n100/zrandmember_10_ws_us: own 1.27x, group 0.86x (own-capped)
- 16-random-sample/n10k/hrandfield_1_us: own 1.42x, group 1.07x (own-capped)
- 16-random-sample/n1m/hrandfield_none_us: own 1.25x, group 0.95x (own-capped)

## Judged again beside v1.3.0

v1.3.0 (its release tarball, rustc 1.100.1) and the candidate in turn on this machine, 5 rounds, 1337 s. A failed row is cleared if the candidate's median is within the row's own limit of v1.3.0's. Any row fails that is past its limit, or 2% or more worse by the median with the two ranges apart.

| row | first judgement | v1.3.0 (range) | candidate (range) | the candidate is | second judgement | result |
|---|---|---:|---:|---:|---|---|
| 22-scan-large-count/t4/ping_p99_ms | pass | 0.484 (0.447 to 0.6) | 0.477 (0.466 to 0.523) | 1.5% better | within its limit of 50% or 1 | pass |
| 22-scan-large-count/t4/scan_call_us | FAIL: <= 167.7 (25% over 134.2, +30, recorded 144.1 scaled by host speed 1.07x (group)) | 146.8 (145.3 to 155.1) | 146.2 (145.6 to 194.3) | 0.4% better | within its limit of 25% or 30 | cleared |
| 22-scan-large-count/t4/scan_server_us | pass | 81.10 (80.85 to 83.62) | 81.95 (81.62 to 86.95) | 1.1% worse | within its limit of 25% or 30 | pass |
| 27-ratelimit-restarted/t2/set_p100_per_s | pass | 1,518,132 (1,502,599 to 1,546,963) | 1,689,428 (1,684,593 to 1,709,036) | 11.3% better | within its limit of 10% | pass |
| 27-ratelimit-restarted/t2/set_p16_per_s | pass | 1,142,017 (1,136,888 to 1,143,220) | 1,223,628 (1,213,038 to 1,239,405) | 7.2% better | within its limit of 10% | pass |
| 35-tokio-pipelined-reads/tokio/set_1k_p16_per_s | pass | 563,261 (556,666 to 566,574) | 579,041 (570,258 to 583,400) | 2.8% better | within its limit of 10% | pass |
| 35-tokio-pipelined-reads/tokio/set_4k_p32_per_s | pass | 249,724 (245,275 to 251,247) | 249,861 (243,845 to 250,073) | 0.1% better | within its limit of 10% | pass |
| 37-zrandmember-by-count/n100k/c1000_srv_us | pass | 117.7 (115.8 to 133.1) | 119.3 (105.0 to 125.3) | 1.4% worse | within its limit of 100% or 3 | pass |
| 37-zrandmember-by-count/n100k/c1000_us | pass | 914.7 (905.7 to 941.1) | 921.2 (914.6 to 938.7) | 0.7% worse | within its limit of 50% or 20 | pass |
| 37-zrandmember-by-count/n100k/c1000_ws_srv_us | pass | 158.1 (153.3 to 161.1) | 153.4 (147.6 to 155.2) | 3.0% better | within its limit of 100% or 3 | pass |
| 37-zrandmember-by-count/n100k/c1000_ws_us | pass | 1,714 (1,690 to 1,725) | 1,713 (1,698 to 1,731) | 0.1% better | within its limit of 50% or 20 | pass |
| 37-zrandmember-by-count/n100k/c10_srv_us | pass | 2.03 (1.95 to 2.68) | 1.79 (1.69 to 3.93) | 11.8% better | within its limit of 100% or 3 | pass |
| 37-zrandmember-by-count/n100k/c10_us | pass | 60.61 (59.58 to 65.14) | 60.40 (59.42 to 81.73) | 0.3% better | within its limit of 50% or 20 | pass |
| 37-zrandmember-by-count/n100k/c10_ws_srv_us | pass | 2.21 (2.18 to 2.43) | 2.01 (1.96 to 2.17) | 9.3% better | within its limit of 100% or 3 | pass |
| 37-zrandmember-by-count/n100k/c10_ws_us | pass | 68.80 (68.01 to 70.23) | 68.73 (67.30 to 70.02) | 0.1% better | within its limit of 50% or 20 | pass |
| 37-zrandmember-by-count/n100k/c1_srv_us | pass | 0.9 (0.133 to 1.39) | 0.213 (0.16 to 0.337) | 76.3% better | within its limit of 100% or 3 | pass |
| 37-zrandmember-by-count/n100k/c1_us | pass | 55.22 (50.55 to 71.27) | 50.63 (49.87 to 52.24) | 8.3% better | within its limit of 50% or 20 | pass |
| 37-zrandmember-by-count/n100k/c1_ws_srv_us | pass | 0.337 (0.243 to 1.53) | 0.29 (0.217 to 0.397) | 13.9% better | within its limit of 100% or 3 | pass |
| 37-zrandmember-by-count/n100k/c1_ws_us | pass | 54.38 (53.37 to 71.68) | 53.45 (52.15 to 54.86) | 1.7% better | within its limit of 50% or 20 | pass |
| 37-zrandmember-by-count/n100k/m1000_srv_us | pass | 108.7 (101.3 to 121.0) | 118.5 (110.2 to 148.7) | 9.0% worse | within its limit of 100% or 3 | pass |
| 37-zrandmember-by-count/n100k/m1000_us | pass | 942.5 (921.2 to 953.5) | 942.0 (926.0 to 972.9) | 0.1% better | within its limit of 50% or 20 | pass |
| 37-zrandmember-by-count/n100k/m1000_ws_srv_us | pass | 198.8 (189.9 to 226.4) | 188.5 (180.4 to 194.0) | 5.2% better | within its limit of 100% or 3 | pass |
| 37-zrandmember-by-count/n100k/m1000_ws_us | pass | 1,772 (1,758 to 1,827) | 1,761 (1,757 to 1,793) | 0.6% better | within its limit of 50% or 20 | pass |
| 37-zrandmember-by-count/n100k/m10_srv_us | pass | 2.99 (2 to 3.14) | 1.82 (1.6 to 3.12) | 39.2% better | within its limit of 100% or 3 | pass |
| 37-zrandmember-by-count/n100k/m10_us | pass | 78.31 (59.96 to 78.46) | 62.97 (59.75 to 78.50) | 19.6% better | within its limit of 50% or 20 | pass |
| 37-zrandmember-by-count/n100k/m10_ws_srv_us | pass | 2.44 (2.38 to 3.81) | 2.54 (2.37 to 3.72) | 4.0% worse | within its limit of 100% or 3 | pass |
| 37-zrandmember-by-count/n100k/m10_ws_us | pass | 69.94 (69.23 to 88.60) | 70.38 (69.30 to 87.69) | 0.6% worse | within its limit of 50% or 20 | pass |
| 37-zrandmember-by-count/n100k/none_srv_us | pass | 0.3 (0.0267 to 1.01) | 0.05 (0.03 to 0.15) | 83.3% better | within its limit of 100% or 3 | pass |
| 37-zrandmember-by-count/n100k/none_us | FAIL: <= 76.41 (50% over 50.94, +20, recorded 46.79 scaled by host speed 0.92x (group)) | 51.75 (47.50 to 66.27) | 48.52 (47.18 to 56.04) | 6.2% better | within its limit of 50% or 20 | cleared |

## 01-scan-match

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | dbsize | keys | 2,002,003 | 2,002,003 | 2,002,003 | 2,002,003 | bound: == 2,002,003 | pass |
| default | hscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | hscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | hscan_match_c1000_ms | ms | 423.6 | 20.10 | 26.84 | 428.0 | rel: <= 549.8 (35% over 407.3, recorded 428.0 scaled by host speed 1.05x (group)) | pass |
| default | keys_schedule_ms | ms | 116.2 | 48.15 | 134.5 | 60.44 | rel: <= 63.27 (10% over 57.52, recorded 60.44 scaled by host speed 1.05x (group)) | pass |
| default | keys_schedule_returned | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_all_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_all_c1000_distinct | keys | 2,002,003 | 2,002,003 | 2,002,003 | 2,002,003 | bound: == 2,002,003 | pass |
| default | scan_all_c1000_ms | ms | 3,431 | 1,798 | 2,209 | 2,180 | rel: <= 2,282 (10% over 2,075, recorded 2,180 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 1.91x >= 1.00x (60% of recorded 1.66x)<br>vs_redis: 0.81x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_infix_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_infix_c1000_distinct | keys | 1,112,222 | 1,112,222 | 1,112,222 | 1,112,222 | bound: == 1,112,222 | pass |
| default | scan_infix_c1000_ms | ms | 2,507 | 1,109 | 1,649 | 1,494 | rel: <= 1,564 (10% over 1,422, recorded 1,494 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 2.26x >= 1.08x (60% of recorded 1.80x)<br>vs_redis: 0.67x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_match_c10000_calls | calls | 193.0 | 193.0 | 201.0 | 193.0 | info | info |
| default | scan_match_c10000_distinct | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_match_c10000_ms | ms | 762.6 | 113.8 | 379.6 | 238.9 | rel: <= 250.1 (10% over 227.3, recorded 238.9 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 6.70x >= 2.07x (60% of recorded 3.45x)<br>vs_redis: 0.30x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_match_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_match_c1000_distinct | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_match_c1000_ms | ms | 1,647 | 210.6 | 503.2 | 406.2 | rel: <= 425.2 (10% over 386.6, recorded 406.2 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 7.82x >= 2.47x (60% of recorded 4.12x)<br>vs_redis: 0.42x Redis <= 1.3x | pass<br>pass<br>pass |
| default | sscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | sscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | sscan_match_c1000_ms | ms | 915.3 | 17.42 | 26.17 | 1,093 | rel: <= 1,405 (35% over 1,040, recorded 1,093 scaled by host speed 1.05x (group)) | pass |
| default | zscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | zscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | zscan_match_c1000_ms | ms | 690.4 | 15.07 | 36.70 | 829.5 | rel: <= 1,066 (35% over 789.5, recorded 829.5 scaled by host speed 1.05x (group)) | pass |

## 02-growth-ping

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ex17m | dbsize | keys | 17,500,000 | 17,500,000 | 17,500,000 | 17,500,000 | bound: == 17,500,000 | pass |
| ex17m | load_s | s | 143.0 | 143.1 | 146.7 | 143.2 | rel: <= 158.6 (10% over 144.2, recorded 143.2 scaled by host speed 0.99x (host)) | pass |
| ex17m | ping_max_ms | ms | 152.3 | 12.80 | 9.24 | 17.02 | rel: <= 25.53 (50% over 17.02, Redis 9.24 + 10) | pass |
| ex17m | ping_p99_ms | ms | 3.03 | 2.53 | 1.83 | 3.64 | rel: <= 11.83 (50% over 3.64, Redis 1.83 + 10) | pass |
| ex17m | pings | pings | 124,459 | 130,002 | 134,821 | 120,736 | info | info |
| ex17m | pings_over_10ms | pings | 65.00 | 3 | 0 | 14.00 | info | info |
| ex17m | rss_loaded_mib | MiB | 1,507 | 1,509 | 2,080 | 1,507 | rel: <= 1,583 (5% over 1,507) | pass |
| ex17m | used_memory_mib | MiB | 1,613 | 1,613 | 2,027 | 1,613 | rel: <= 1,694 (5% over 1,613) | pass |
| tokio | dbsize | keys | 8,000,000 | 8,000,000 | 8,000,000 | 8,000,000 | bound: == 8,000,000 | pass |
| tokio | load_s | s | 51.65 | 52.52 | 51.47 | 50.84 | rel: <= 56.30 (10% over 51.18, recorded 50.84 scaled by host speed 0.99x (host)) | pass |
| tokio | ping_max_ms | ms | 143.1 | 6.33 | 6.07 | 9.66 | rel: <= 16.07 (50% over 9.66, Redis 6.07 + 10)<br>ratio: gain over v1.2.2 22.60x >= 6.96x (60% of recorded 11.61x) | pass<br>pass |
| tokio | ping_p99_ms | ms | 1.95 | 2.05 | 1.18 | 3.03 | rel: <= 11.18 (50% over 3.03, Redis 1.18 + 10) | pass |
| tokio | pings | pings | 46,477 | 48,213 | 48,714 | 44,740 | info | info |
| tokio | pings_over_10ms | pings | 25.00 | 0 | 0 | 0 | info | info |
| tokio | rss_loaded_mib | MiB | 524.1 | 526.4 | 548.1 | 525.0 | rel: <= 551.3 (5% over 525.0) | pass |
| tokio | used_memory_mib | MiB | 511.4 | 511.5 | 534.7 | 511.4 | rel: <= 537.0 (5% over 511.4) | pass |
| uring1 | dbsize | keys | 8,000,000 | 8,000,000 | - | 8,000,000 | bound: == 8,000,000 | pass |
| uring1 | load_s | s | 51.91 | 51.51 | - | 55.60 | rel: <= 61.58 (10% over 55.98, recorded 55.60 scaled by host speed 0.99x (host)) | pass |
| uring1 | ping_max_ms | ms | 71.39 | 7.67 | - | 20.83 | rel: <= 31.25 (50% over 20.83)<br>ratio: gain over v1.2.2 9.31x >= 2.09x (60% of recorded 3.49x) | pass<br>pass |
| uring1 | ping_p99_ms | ms | 0.584 | 1.15 | - | 1.54 | rel: <= 2.32 (50% over 1.54) | pass |
| uring1 | pings | pings | 48,384 | 48,697 | - | 51,940 | info | info |
| uring1 | pings_over_10ms | pings | 29.00 | 0 | - | 2 | info | info |
| uring1 | rss_loaded_mib | MiB | 524.4 | 525.9 | - | 524.5 | rel: <= 550.7 (5% over 524.5) | pass |
| uring1 | used_memory_mib | MiB | 511.5 | 511.6 | - | 511.6 | rel: <= 537.2 (5% over 511.6) | pass |

## 03-give-back

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| churn | delete_ms | ms | 1,530 | 1,493 | 1,512 | 1,538 | info | info |
| churn | rss_after_15s_mib | MiB | 485.0 | 379.9 | 613.9 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_after_1_5s_mib | MiB | 485.0 | 379.9 | 734.0 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_after_5s_mib | MiB | 485.0 | 379.9 | 674.2 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_loaded_mib | MiB | 788.8 | 685.5 | 742.3 | 789.3 | rel: <= 828.8 (5% over 789.3) | pass |
| churn | rss_start_mib | MiB | 12.50 | 15.22 | 8.68 | 12.73 | info | info |
| churn | used_after_mib | MiB | 372.1 | 333.1 | 361.8 | 372.1 | info | info |
| churn | used_loaded_mib | MiB | 742.5 | 665.1 | 719.1 | 742.6 | rel: <= 779.7 (5% over 742.6) | pass |
| hashdel | delete_ms | ms | 129.8 | 94.02 | 299.2 | 134.4 | info | info |
| hashdel | rss_after_15s_mib | MiB | 196.2 | 16.30 | 15.90 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hashdel | rss_after_1_5s_mib | MiB | 196.2 | 16.30 | 71.60 | 13.60 | rel: <= 18.60 (25% over 13.60, +5)<br>ratio: gain over v1.2.2 12.04x >= 8.66x (60% of recorded 14.44x) | pass<br>pass |
| hashdel | rss_after_5s_mib | MiB | 196.2 | 16.30 | 61.80 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hashdel | rss_loaded_mib | MiB | 369.2 | 100.7 | 120.0 | 369.9 | rel: <= 388.4 (5% over 369.9) | pass |
| hashdel | rss_start_mib | MiB | 12.53 | 15.42 | 8.79 | 13.28 | info | info |
| hashdel | used_after_mib | MiB | 1.36 | 1.38 | 0.846 | 1.39 | info | info |
| hashdel | used_loaded_mib | MiB | 295.9 | 86.19 | 109.3 | 295.9 | rel: <= 310.7 (5% over 295.9) | pass |
| hdel | delete_ms | ms | 1,278 | 1,059 | 1,212 | 1,344 | info | info |
| hdel | rss_after_15s_mib | MiB | 73.90 | 15.70 | 9.7 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hdel | rss_after_1_5s_mib | MiB | 73.90 | 15.70 | 35.40 | 13.60 | rel: <= 18.60 (25% over 13.60, +5)<br>ratio: gain over v1.2.2 4.71x >= 3.27x (60% of recorded 5.45x) | pass<br>pass |
| hdel | rss_after_5s_mib | MiB | 73.90 | 15.70 | 24.20 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hdel | rss_loaded_mib | MiB | 137.4 | 47.33 | 43.37 | 138.2 | rel: <= 145.1 (5% over 138.2) | pass |
| hdel | rss_start_mib | MiB | 12.41 | 14.96 | 8.68 | 13.18 | info | info |
| hdel | used_after_mib | MiB | 1.36 | 1.37 | 0.846 | 1.39 | info | info |
| hdel | used_loaded_mib | MiB | 132.8 | 33.24 | 29.51 | 132.8 | rel: <= 139.5 (5% over 132.8) | pass |

## 05-stream-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| one1m | one_field_bytes_per_entry | B | 158.4 | 6.3 | 13.09 | 6.23 | rel: <= 7.23 (5% over 6.23, +1)<br>ratio: gain over v1.2.2 25.13x >= 15.26x (60% of recorded 25.43x) | pass<br>pass |
| one1m | one_field_load_s | s | 8.05 | 8 | 7.87 | 8.19 | info | info |
| one1m | one_field_rss_mib | MiB | 195.9 | 21.96 | 21.28 | 20.71 | rel: <= 25.71 (5% over 20.71, +5)<br>ratio: gain over v1.2.2 8.92x >= 5.67x (60% of recorded 9.45x) | pass<br>pass |
| one1m | one_field_used_mib | MiB | 152.4 | 7.34 | 13.28 | 7.33 | info | info |
| shapes | shared5_bytes_per_entry | B | 478.4 | 14.91 | 26.15 | 14.65 | rel: <= 15.65 (5% over 14.65, +1)<br>ratio: gain over v1.2.2 32.07x >= 19.59x (60% of recorded 32.65x) | pass<br>pass |
| shapes | shared5_load_s | s | 2.83 | 2.65 | 2.66 | 2.66 | info | info |
| shapes | unique5_bytes_per_entry | B | 478.4 | 54.01 | 75.24 | 54.01 | rel: <= 56.71 (5% over 54.01, +1)<br>ratio: gain over v1.2.2 8.86x >= 5.32x (60% of recorded 8.86x) | pass<br>pass |
| shapes | unique5_load_s | s | 2.79 | 2.75 | 2.77 | 2.76 | info | info |
| shapes | val200_bytes_per_entry | B | 350.9 | 216.5 | 216.3 | 216.5 | rel: <= 227.3 (5% over 216.5, +1)<br>ratio: gain over v1.2.2 1.62x >= 0.97x (60% of recorded 1.62x) | pass<br>pass |
| shapes | val200_load_s | s | 1.51 | 1.51 | 1.52 | 1.53 | info | info |
| shapes | xadd5_rps | req/s | 331,785 | 563,063 | 504,541 | 535,332 | rel: >= 448,475 (15% under 527,617, recorded 535,332 scaled by host speed 0.99x (group)) | pass |
| shapes | xrange5_count10_rps | req/s | 81,235 | 85,911 | 129,534 | 86,381 | rel: >= 72,365 (15% under 85,136, recorded 86,381 scaled by host speed 0.99x (group)) | pass |
| shapes | xrange_one_id_rps | req/s | 457,457 | 507,099 | 448,029 | 443,262 | rel: >= 371,343 (15% under 436,875, recorded 443,262 scaled by host speed 0.99x (group)) | pass |

## 06-stream-consumers

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| pel | pending_bytes_per_entry | B | 116.5 | 122.6 | 166.6 | 122.3 | rel: <= 128.4 (5% over 122.3, +2) | pass |
| pel | xadd_other_stream_max_ms | ms | 202.2 | 0.319 | 0.559 | 0.471 | info | info |
| pel | xadd_other_stream_rps | req/s | 93,284 | 129,534 | 139,762 | 104,384 | rel: >= 71,502 (25% under 95,337, recorded 104,384 scaled by host speed 0.91x (group)) | pass |
| pel | xadd_polled_stream_max_ms | ms | 88.77 | 1.66 | 0.439 | 0.823 | info | info |
| pel | xadd_polled_stream_rps | req/s | 39,612 | 118,906 | 139,179 | 117,371 | rel: >= 80,398 (25% under 107,198, recorded 117,371 scaled by host speed 0.91x (group))<br>ratio: gain over v1.2.2 3.00x >= 1.65x (60% of recorded 2.74x) | pass<br>pass |
| pel | xinfo_consumers_ms | ms | 73.01 | 0.376 | 0.374 | 0.395 | rel: <= 0.933 (50% over 0.433, +0.5, recorded 0.395 scaled by host speed 0.91x (group))<br>ratio: gain over v1.2.2 194.17x >= 98.93x (60% of recorded 164.88x) | pass<br>pass |
| pel | xinfo_polls | calls | 14.00 | 35.00 | 33.00 | 42.00 | bound: >= 5 | pass |
| pel | xpending_c50_ms | ms | 1.48 | 0.091 | 0.0907 | 0.11 | rel: <= 0.621 (50% over 0.121, +0.5, recorded 0.11 scaled by host speed 0.91x (group))<br>ratio: gain over v1.2.2 16.29x >= 8.76x (60% of recorded 14.60x) | pass<br>pass |
| pel | xpending_summary_ms | ms | 6.86 | 0.177 | 0.17 | 0.193 | rel: <= 0.711 (50% over 0.211, +0.5, recorded 0.193 scaled by host speed 0.91x (group))<br>ratio: gain over v1.2.2 38.74x >= 23.61x (60% of recorded 39.34x) | pass<br>pass |
| pel | xreadgroup_c50_history_ms | ms | 1.46 | 0.11 | 0.106 | 0.133 | rel: <= 0.645 (50% over 0.145, +0.5, recorded 0.133 scaled by host speed 0.91x (group))<br>ratio: gain over v1.2.2 13.36x >= 7.21x (60% of recorded 12.02x) | pass<br>pass |

## 07-save-ping

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio1 | ping_during_save_max_ms | ms | 348.5 | 4.85 | 554.6 | 2.19 | bound: <= 20.00 | pass |
| tokio1 | ping_during_save_ms | ms | 335.6 | 2 | 512.6 | 1.48 | bound: <= 20.00 | pass |
| tokio1 | save_ms | ms | 336.2 | 341.5 | 513.1 | 339.4 | info | info |

## 08-ft-info

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ftinfo | ft_info_polls_per_s | calls/s | 17.49 | 14,282 | - | 15,600 | info | info |
| ftinfo | ft_info_text_ms | ms | 120.5 | 0.107 | - | 0.12 | rel: <= 0.624 (50% over 0.124, +0.5, recorded 0.12 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 1122.67x >= 580.04x (60% of recorded 966.74x) | pass<br>pass |
| ftinfo | ft_info_vec_ms | ms | 120.1 | 0.109 | - | 0.125 | rel: <= 0.629 (50% over 0.129, +0.5, recorded 0.125 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 1103.78x >= 561.09x (60% of recorded 935.15x) | pass<br>pass |
| ftinfo | hset_vec_doc_rps | req/s | 108,460 | 124,172 | - | 107,797 | rel: >= 88,753 (15% under 104,415, recorded 107,797 scaled by host speed 0.97x (group)) | pass |
| ftinfo | populate_s | s | 2.23 | 2.26 | - | 2.09 | info | info |
| ftinfo | set_rps_beside_ft_info | req/s | 84.70 | 49,310 | - | 47,430 | rel: >= 36,753 (20% under 45,942, recorded 47,430 scaled by host speed 0.97x (group)) | pass |
| ftinfo | vec_doc_bytes | B | 474.5 | 317.2 | - | 494.1 | rel: <= 518.9 (5% over 494.1, +4) | pass |

## 09-vector-sets

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| bin_768_50k | bytes_per_vector | B | 3,168 | 551.9 | 853.5 | 551.9 | rel: <= 579.5 (5% over 551.9)<br>ratio: gain over v1.2.2 5.74x >= 3.44x (60% of recorded 5.74x) | pass<br>pass |
| bin_768_50k | recall_at_10 | ratio | 1 | 0.103 | 0.106 | 0.103 | rel: >= 0.101 (2% under 0.103) | pass |
| bin_768_50k | vadd_per_s | VADD/s | 87,463 | 11,225 | 5,502 | 10,763 | info | info |
| bin_768_50k | vsim_qps | q/s | 105.8 | 12,696 | 7,409 | 12,563 | info | info |
| f32_768_10k | recall_at_10 | ratio | 1 | 1 | 1 | 1 | rel: >= 0.98 (2% under 1) | pass |
| f32_768_10k | vadd_per_s | VADD/s | 65,207 | 6,676 | 2,023 | 7,101 | rel: >= 5,137 (25% under 6,849, recorded 7,101 scaled by host speed 0.96x (group)) | pass |
| f32_768_10k | vsim_p50_ms | ms | 2.45 | 0.351 | 0.44 | 0.401 | info | info |
| f32_768_10k | vsim_qps | q/s | 800.4 | 6,619 | 5,708 | 6,954 | rel: >= 5,030 (25% under 6,707, recorded 6,954 scaled by host speed 0.96x (group)) | pass |
| q8_768_10k | recall_at_10 | ratio | 1 | 0.972 | 0.972 | 0.972 | rel: >= 0.953 (2% under 0.972) | pass |
| q8_768_10k | vadd_per_s | VADD/s | 65,412 | 12,155 | 3,746 | 12,202 | rel: >= 8,013 (25% under 10,684, recorded 12,202 scaled by host speed 0.88x (group)) | pass |
| q8_768_10k | vsim_p50_ms | ms | 2.77 | 0.269 | 0.322 | 0.261 | info | info |
| q8_768_10k | vsim_qps | q/s | 806.4 | 11,939 | 7,302 | 11,876 | rel: >= 7,798 (25% under 10,398, recorded 11,876 scaled by host speed 0.88x (group))<br>ratio: gain over v1.2.2 14.81x >= 7.74x (60% of recorded 12.89x) | pass<br>pass |
| q8_768_50k | bytes_per_vector | B | 3,168 | 1,255 | 1,526 | 1,255 | rel: <= 1,318 (5% over 1,255)<br>ratio: gain over v1.2.2 2.52x >= 1.51x (60% of recorded 2.52x) | pass<br>pass |
| q8_768_50k | recall_at_10 | ratio | 1 | 0.964 | 0.963 | 0.964 | rel: >= 0.945 (2% under 0.964) | pass |
| q8_768_50k | vadd_per_s | VADD/s | 88,418 | 9,184 | 3,348 | 8,636 | info | info |
| q8_768_50k | vsim_qps | q/s | 104.9 | 8,824 | 6,026 | 8,031 | info | info |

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
| migrate | migrate_ms | ms | 0.181 | 0.125 | 0.097 | 0.105 | info | info |
| migrate | target_connections | connections | 2,000 | 1 | 1 | 1 | bound: <= 3 | pass |

## 12-search-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| cluster3 | peer_connections_max | connections | 2,000 | 7 | - | 1 | bound: <= 20.00 | pass |
| cluster3 | peer_kept_clients_max | clients | 0 | 8 | - | 2 | info | info |
| cluster3 | searches_per_s | searches/s | 4,234 | 7,484 | - | 5,772 | rel: >= 4,300 (25% under 5,733, recorded 5,772 scaled by host speed 0.99x (host)) | pass |
| cluster3 | searches_wrong_count | searches | 0 | 0 | - | 0 | bound: == 0 | pass |

## 13-cluster-reshard

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| reshard1000 | cluster_check_failed | - | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| reshard1000 | keys_after | keys | 3,000,000 | 3,000,000 | 3,000,000 | 3,000,000 | bound: == 3,000,000 | pass |
| reshard1000 | keys_moved | keys | 183,078 | 183,078 | 183,078 | 183,078 | bound: == 183,078 | pass |
| reshard1000 | load_s | s | 24.42 | 24.15 | 24.36 | 24.21 | info | info |
| reshard1000 | reshard_gate_s | s | 386.3 | 31.23 | 7.5 | - | vs_v1_2_2: 0.08x v1.2.2 <= 0.1x | pass |
| reshard1000 | reshard_s | s | 386.3 | 31.23 | 7.5 | 25.30 | info | info |

## 14-sinter-big-small

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | 1m_big_card | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| default | 1m_sdiff_small_big_ms | ms | 68.42 | 1.86 | 2.55 | 1.95 | rel: <= 3.95 (50% over 1.95, +2, recorded 1.95 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 36.82x >= 21.50x (60% of recorded 35.83x)<br>vs_redis: 0.73x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sdiff_small_big_reply | members | 1,999 | 1,999 | 1,999 | 1,999 | bound: == 1,999 | pass |
| default | 1m_sdiffstore_big_small_ms | ms | 262.4 | 129.9 | 298.1 | 253.6 | rel: <= 317.1 (25% over 253.7, recorded 253.6 scaled by host speed 1.00x (group)) | pass |
| default | 1m_sdiffstore_big_small_reply | members | 997,903 | 997,903 | 997,903 | 997,903 | bound: == 997,903 | pass |
| default | 1m_sinter_big_small_ms | ms | 96.52 | 2.06 | 2.34 | 2.33 | rel: <= 4.33 (50% over 2.33, +2, recorded 2.33 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 46.82x >= 24.66x (60% of recorded 41.11x)<br>vs_redis: 0.88x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sinter_big_small_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sinter_small_big_ms | ms | 67.58 | 1.99 | 2.33 | 2.09 | rel: <= 4.09 (50% over 2.09, +2, recorded 2.09 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 34.03x >= 19.93x (60% of recorded 33.21x)<br>vs_redis: 0.85x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sinter_small_big_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sintercard_limit_ms | ms | 92.60 | 0.0562 | 0.0595 | 0.0547 | rel: <= 2.05 (50% over 0.0547, +2, recorded 0.0547 scaled by host speed 1.00x (group)) | pass |
| default | 1m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| default | 1m_sintercard_ms | ms | 93.72 | 0.215 | 0.475 | 0.184 | rel: <= 2.18 (50% over 0.184, +2, recorded 0.184 scaled by host speed 1.00x (group)) | pass |
| default | 1m_sintercard_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sinterstore_ms | ms | 95.77 | 0.331 | 0.895 | 0.3 | rel: <= 2.3 (50% over 0.3, +2, recorded 0.3 scaled by host speed 1.00x (group)) | pass |
| default | 1m_sinterstore_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 5m_big_card | members | 5,000,000 | 5,000,000 | 5,000,000 | 5,000,000 | bound: == 5,000,000 | pass |
| default | 5m_sdiff_small_big_ms | ms | 443.9 | 1.98 | 3.86 | 2.03 | rel: <= 4.03 (50% over 2.03, +2, recorded 2.03 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 223.95x >= 132.00x (60% of recorded 220.01x)<br>vs_redis: 0.51x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sdiff_small_big_reply | members | 1,998 | 1,998 | 1,998 | 1,998 | bound: == 1,998 | pass |
| default | 5m_sdiffstore_big_small_ms | ms | 1,601 | 817.1 | 1,818 | 1,424 | rel: <= 1,781 (25% over 1,425, recorded 1,424 scaled by host speed 1.00x (group)) | pass |
| default | 5m_sdiffstore_big_small_reply | members | 4,997,902 | 4,997,902 | 4,997,902 | 4,997,902 | bound: == 4,997,902 | pass |
| default | 5m_sinter_big_small_ms | ms | 542.6 | 2.16 | 3.48 | 2.22 | rel: <= 4.22 (50% over 2.22, +2, recorded 2.22 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 251.38x >= 145.00x (60% of recorded 241.66x)<br>vs_redis: 0.62x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sinter_big_small_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sinter_small_big_ms | ms | 441.2 | 2.1 | 3.37 | 2.06 | rel: <= 4.06 (50% over 2.06, +2, recorded 2.06 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 209.77x >= 130.08x (60% of recorded 216.80x)<br>vs_redis: 0.62x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sinter_small_big_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sintercard_limit_ms | ms | 537.7 | 0.0804 | 0.135 | 0.0539 | rel: <= 2.05 (50% over 0.0539, +2, recorded 0.0539 scaled by host speed 1.00x (group)) | pass |
| default | 5m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| default | 5m_sintercard_ms | ms | 536.9 | 0.37 | 1.59 | 0.223 | rel: <= 2.22 (50% over 0.223, +2, recorded 0.223 scaled by host speed 1.00x (group)) | pass |
| default | 5m_sintercard_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sinterstore_ms | ms | 538.5 | 0.605 | 2.4 | 0.476 | rel: <= 2.48 (50% over 0.476, +2, recorded 0.476 scaled by host speed 1.00x (group)) | pass |
| default | 5m_sinterstore_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| n20m | 20m_big_card | members | 20,000,000 | 20,000,000 | 20,000,000 | 20,000,000 | bound: == 20,000,000 | pass |
| n20m | 20m_sdiff_small_big_ms | ms | 2,395 | 1.93 | 4.28 | 2.01 | rel: <= 3.96 (50% over 1.96, +2, recorded 2.01 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 1238.97x >= 733.04x (60% of recorded 1221.73x)<br>vs_redis: 0.45x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sdiff_small_big_reply | members | 1,999 | 1,999 | 1,999 | 1,999 | bound: == 1,999 | pass |
| n20m | 20m_sdiffstore_big_small_ms | ms | 7,673 | 4,251 | 7,882 | 6,899 | rel: <= 8,404 (25% over 6,723, recorded 6,899 scaled by host speed 1.03x (group)) | pass |
| n20m | 20m_sdiffstore_big_small_reply | members | 19,997,903 | 19,997,903 | 19,997,903 | 19,997,903 | bound: == 19,997,903 | pass |
| n20m | 20m_sinter_big_small_ms | ms | 2,499 | 2.07 | 3.64 | 2.29 | rel: <= 4.23 (50% over 2.23, +2, recorded 2.29 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 1209.66x >= 674.97x (60% of recorded 1124.96x)<br>vs_redis: 0.57x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sinter_big_small_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sinter_small_big_ms | ms | 2,406 | 2 | 3.53 | 2.1 | rel: <= 4.05 (50% over 2.05, +2, recorded 2.1 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 1200.20x >= 694.18x (60% of recorded 1156.97x)<br>vs_redis: 0.57x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sinter_small_big_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sintercard_limit_ms | ms | 2,508 | 0.0593 | 0.117 | 0.0569 | rel: <= 2.06 (50% over 0.0555, +2, recorded 0.0569 scaled by host speed 1.03x (group)) | pass |
| n20m | 20m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n20m | 20m_sintercard_ms | ms | 2,509 | 0.26 | 1.7 | 0.296 | rel: <= 2.29 (50% over 0.289, +2, recorded 0.296 scaled by host speed 1.03x (group)) | pass |
| n20m | 20m_sintercard_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sinterstore_ms | ms | 2,503 | 0.448 | 2.62 | 0.381 | rel: <= 2.37 (50% over 0.371, +2, recorded 0.381 scaled by host speed 1.03x (group)) | pass |
| n20m | 20m_sinterstore_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| sunion | sunion_ms | ms | 1,287 | 1,137 | 1,286 | 1,331 | rel: <= 1,671 (25% over 1,337, recorded 1,331 scaled by host speed 1.00x (host)) | pass |
| sunion | sunion_reply | members | 1,001,999 | 1,001,999 | 1,001,999 | 1,001,999 | bound: == 1,001,999 | pass |
| sunion | sunion_worst_sadd_ms | ms | 301.6 | 5.16 | 302.9 | 0.482 | bound: <= 20.00 | pass |

## 15-brpop-many-keys

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| c1000 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000 | jobs_per_s | jobs/s | 363.4 | 1,927 | 1,578 | 1,934 | rel: >= 1,741 (10% under 1,934)<br>ratio: gain over v1.2.2 5.30x >= 3.06x (60% of recorded 5.10x)<br>vs_redis: 0.82x Redis <= 1.5x | pass<br>pass<br>pass |
| c1000 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000 | ping_max_ms | ms | 1,293 | 21.88 | 36.62 | 37.72 | rel: <= 75.44 (100% over 37.72, Redis 36.62 + 10) | pass |
| c1000 | ping_p99_ms | ms | 544.9 | 3.91 | 28.66 | 5.21 | info | info |
| c1000x1 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000x1 | jobs_per_s | jobs/s | 1,923 | 1,952 | 1,840 | 1,950 | rel: >= 1,755 (10% under 1,950) | pass |
| c1000x1 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000x1 | ping_max_ms | ms | 5.76 | 5.86 | 11.43 | 1.91 | rel: <= 21.43 (50% over 1.91, Redis 11.43 + 10) | pass |
| c1000x1 | ping_p99_ms | ms | 1.39 | 0.674 | 6.04 | 0.407 | info | info |
| c4000 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c4000 | jobs_per_s | jobs/s | 30.49 | 1,928 | 949.7 | 1,924 | rel: >= 1,732 (10% under 1,924)<br>vs_redis: 0.49x Redis <= 1.5x | pass<br>pass |
| c4000 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c4000 | ping_max_ms | ms | 6,193 | 37.36 | 171.1 | 72.41 | rel: <= 181.1 (50% over 72.41, Redis 171.1 + 10) | pass |
| c4000 | ping_p99_ms | ms | 6,193 | 6.65 | 99.08 | 4.99 | info | info |

## 16-random-sample

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100 | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100 | hlen | fields | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n100 | hrandfield_10_us | us | 78.30 | 73.92 | 61.76 | 76.54 | rel: <= 132.8 (50% over 88.53, +20, recorded 76.54 scaled by host speed 0.86x (group)) | pass |
| n100 | hrandfield_10_wv_us | us | 70.59 | 68.77 | 78.99 | 67.69 | rel: <= 117.4 (50% over 78.30, +20, recorded 67.69 scaled by host speed 0.86x (group)) | pass |
| n100 | hrandfield_1_us | us | 68.77 | 59.45 | 54.83 | 69.09 | rel: <= 119.9 (50% over 79.92, +20, recorded 69.09 scaled by host speed 0.86x (group)) | pass |
| n100 | hrandfield_m10_us | us | 72.51 | 60.32 | 60.98 | 58.77 | rel: <= 102.0 (50% over 67.97, +20, recorded 58.77 scaled by host speed 0.86x (group)) | pass |
| n100 | hrandfield_m1_us | us | 51.90 | 64.25 | 50.57 | 51.93 | rel: <= 90.10 (50% over 60.07, +20, recorded 51.93 scaled by host speed 0.86x (group)) | pass |
| n100 | hrandfield_none_us | us | 56.71 | 48.55 | 47.28 | 48.71 | rel: <= 84.52 (50% over 56.34, +20, recorded 48.71 scaled by host speed 0.86x (group)) | pass |
| n100 | zcard | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n100 | zrandmember_10_us | us | 71.48 | 77.08 | 64.73 | 59.50 | rel: <= 103.2 (50% over 68.82, +20, recorded 59.50 scaled by host speed 0.86x (group)) | pass |
| n100 | zrandmember_10_ws_us | us | 68.31 | 68.45 | 69.50 | 68.01 | rel: <= 102.0 (50% over 68.01, +20, host speed 1.00x (own-capped)) | pass |
| n100 | zrandmember_1_us | us | 68.70 | 59.83 | 50.19 | 51.35 | rel: <= 89.10 (50% over 59.40, +20, recorded 51.35 scaled by host speed 0.86x (group)) | pass |
| n100 | zrandmember_m10_us | us | 68.46 | 77.34 | 61.50 | 58.91 | rel: <= 102.2 (50% over 68.14, +20, recorded 58.91 scaled by host speed 0.86x (group)) | pass |
| n100 | zrandmember_m1_us | us | 67.55 | 67.77 | 66.21 | 51.64 | rel: <= 89.60 (50% over 59.73, +20, recorded 51.64 scaled by host speed 0.86x (group)) | pass |
| n100 | zrandmember_none_us | us | 62.97 | 55.51 | 48.00 | 48.14 | rel: <= 83.53 (50% over 55.69, +20, recorded 48.14 scaled by host speed 0.86x (group)) | pass |
| n10k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n10k | hlen | fields | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | hrandfield_10_us | us | 68.25 | 59.78 | 77.88 | 63.16 | rel: <= 88.25 (50% over 58.84, +20, recorded 63.16 scaled by host speed 1.07x (group)) | pass |
| n10k | hrandfield_10_wv_us | us | 75.97 | 69.67 | 85.23 | 75.70 | rel: <= 105.8 (50% over 70.52, +20, recorded 75.70 scaled by host speed 1.07x (group)) | pass |
| n10k | hrandfield_1_us | us | 58.30 | 51.47 | 65.54 | 69.71 | rel: <= 97.41 (50% over 64.94, +20, recorded 69.71 scaled by host speed 1.07x (own-capped)) | pass |
| n10k | hrandfield_m10_us | us | 65.83 | 58.96 | 66.36 | 79.38 | rel: <= 110.9 (50% over 73.95, +20, recorded 79.38 scaled by host speed 1.07x (group)) | pass |
| n10k | hrandfield_m1_us | us | 56.57 | 50.94 | 65.86 | 69.82 | rel: <= 97.56 (50% over 65.04, +20, recorded 69.82 scaled by host speed 1.07x (group)) | pass |
| n10k | hrandfield_none_us | us | 49.45 | 49.04 | 62.76 | 47.95 | rel: <= 67.01 (50% over 44.67, +20, recorded 47.95 scaled by host speed 1.07x (group)) | pass |
| n10k | zcard | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | zrandmember_10_us | us | 113.2 | 60.00 | 71.31 | 71.55 | rel: <= 99.98 (50% over 66.65, +20, recorded 71.55 scaled by host speed 1.07x (group)) | pass |
| n10k | zrandmember_10_ws_us | us | 97.37 | 68.91 | 87.63 | 78.67 | rel: <= 109.9 (50% over 73.29, +20, recorded 78.67 scaled by host speed 1.07x (group)) | pass |
| n10k | zrandmember_1_us | us | 76.87 | 53.70 | 51.26 | 74.70 | rel: <= 104.4 (50% over 69.58, +20, recorded 74.70 scaled by host speed 1.07x (group)) | pass |
| n10k | zrandmember_m10_us | us | 108.9 | 63.56 | 76.70 | 74.28 | rel: <= 103.8 (50% over 69.19, +20, recorded 74.28 scaled by host speed 1.07x (group)) | pass |
| n10k | zrandmember_m1_us | us | 79.52 | 51.38 | 65.47 | 64.89 | rel: <= 90.67 (50% over 60.45, +20, recorded 64.89 scaled by host speed 1.07x (group)) | pass |
| n10k | zrandmember_none_us | us | 71.13 | 50.43 | 46.84 | 60.13 | rel: <= 84.03 (50% over 56.02, +20, recorded 60.13 scaled by host speed 1.07x (group)) | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | hlen | fields | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | hrandfield_10_us | us | 1,387 | 62.60 | 82.49 | 62.89 | rel: <= 99.59 (50% over 66.39, +20, recorded 62.89 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 22.15x >= 10.01x (60% of recorded 16.68x)<br>vs_redis: 0.76x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_10_wv_us | us | 1,328 | 71.31 | 90.90 | 69.82 | rel: <= 110.6 (50% over 73.71, +20, recorded 69.82 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 18.63x >= 9.54x (60% of recorded 15.91x)<br>vs_redis: 0.78x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_1_us | us | 1,481 | 59.57 | 57.69 | 50.94 | rel: <= 80.67 (50% over 53.78, +20, recorded 50.94 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 24.87x >= 12.91x (60% of recorded 21.52x)<br>vs_redis: 1.03x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_m10_us | us | 771.5 | 62.93 | 80.18 | 59.96 | rel: <= 94.95 (50% over 63.30, +20, recorded 59.96 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 12.26x >= 7.01x (60% of recorded 11.68x)<br>vs_redis: 0.78x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_m1_us | us | 727.0 | 51.91 | 66.24 | 51.03 | rel: <= 80.81 (50% over 53.87, +20, recorded 51.03 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 14.00x >= 8.06x (60% of recorded 13.43x)<br>vs_redis: 0.78x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_none_us | us | 52.65 | 66.89 | 63.39 | 48.56 | rel: <= 72.84 (50% over 48.56, +20, host speed 1.00x (own-capped))<br>vs_redis: 1.06x Redis <= 2x | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zrandmember_10_us | us | 6,772 | 78.97 | 65.62 | 1,852 | rel: <= 2,933 (50% over 1,956, +20, recorded 1,852 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 85.75x >= 2.09x (60% of recorded 3.48x) | pass<br>pass |
| n1m | zrandmember_10_ws_us | us | 6,869 | 87.42 | 91.15 | 1,820 | rel: <= 2,882 (50% over 1,921, +20, recorded 1,820 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 78.58x >= 2.16x (60% of recorded 3.60x) | pass<br>pass |
| n1m | zrandmember_1_us | us | 6,749 | 68.98 | 53.58 | 995.2 | rel: <= 1,576 (50% over 1,051, +20, recorded 995.2 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 97.84x >= 3.96x (60% of recorded 6.59x) | pass<br>pass |
| n1m | zrandmember_m10_us | us | 5,918 | 77.85 | 81.26 | 1,803 | rel: <= 2,856 (50% over 1,904, +20, recorded 1,803 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 76.02x >= 1.82x (60% of recorded 3.03x) | pass<br>pass |
| n1m | zrandmember_m1_us | us | 5,872 | 67.73 | 66.77 | 1,040 | rel: <= 1,646 (50% over 1,097, +20, recorded 1,040 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 86.70x >= 3.23x (60% of recorded 5.38x) | pass<br>pass |
| n1m | zrandmember_none_us | us | 5,856 | 65.85 | 63.20 | 1,121 | rel: <= 1,775 (50% over 1,184, +20, recorded 1,121 scaled by host speed 0.95x (group))<br>ratio: gain over v1.2.2 88.93x >= 3.00x (60% of recorded 5.00x) | pass<br>pass |

## 17-set-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ints | bytes_per_member_10 | B | 67.58 | 14.79 | 8.76 | 14.78 | rel: <= 15.78 (5% over 14.78, +1)<br>ratio: gain over v1.2.2 4.57x >= 2.74x (60% of recorded 4.57x) | pass<br>pass |
| ints | bytes_per_member_100 | B | 47.43 | 3.51 | 2.81 | 3.51 | rel: <= 4.51 (5% over 3.51, +1)<br>ratio: gain over v1.2.2 13.53x >= 8.11x (60% of recorded 13.52x) | pass<br>pass |
| ints | bytes_per_member_1000 | B | 58.99 | 18.02 | 21.88 | 18.01 | rel: <= 19.01 (5% over 18.01, +1) | pass |
| ints | bytes_per_member_100000 | B | 46.28 | 13.77 | 28.78 | 13.77 | rel: <= 14.77 (5% over 13.77, +1) | pass |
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
| ints | load_1000000_s | s | 1.15 | 1.04 | 1.35 | 1.07 | info | info |
| ints | load_100000_s | s | 1.03 | 1.02 | 1.17 | 1.66 | info | info |
| ints | load_1000_s | s | 0.99 | 0.97 | 1.03 | 1.96 | info | info |
| ints | load_100_s | s | 0.966 | 0.913 | 0.956 | 1.22 | info | info |
| ints | load_10_s | s | 1.46 | 1.38 | 1.42 | 2.8 | info | info |
| ints | load_3000000_s | s | 3.4 | 3.12 | 4.25 | 3.18 | info | info |
| ints | load_3211264_s | s | 3.62 | 3.3 | 4.46 | 3.34 | info | info |
| ints | load_3211265_s | s | 3.6 | 3.37 | 4.45 | 3.37 | info | info |
| strings | bytes_per_member_10 | B | 75.58 | 31.79 | 24.76 | 31.78 | rel: <= 33.37 (5% over 31.78, +1)<br>ratio: gain over v1.2.2 2.38x >= 1.43x (60% of recorded 2.38x) | pass<br>pass |
| strings | bytes_per_member_100 | B | 55.43 | 20.09 | 18.49 | 20.09 | rel: <= 21.09 (5% over 20.09, +1)<br>ratio: gain over v1.2.2 2.76x >= 1.66x (60% of recorded 2.76x) | pass<br>pass |
| strings | bytes_per_member_1000 | B | 66.99 | 34.02 | 30.21 | 34.01 | rel: <= 35.71 (5% over 34.01, +1) | pass |
| strings | bytes_per_member_100000 | B | 54.28 | 29.77 | 36.82 | 29.77 | rel: <= 31.26 (5% over 29.77, +1) | pass |
| strings | bytes_per_member_1000000 | B | 67.65 | 33.50 | 30.08 | 33.50 | rel: <= 35.18 (5% over 33.50, +1) | pass |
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
| strings | load_1000000_s | s | 1.24 | 1.22 | 1.41 | 1.23 | info | info |
| strings | load_100000_s | s | 1.16 | 1.14 | 1.26 | 2.54 | info | info |
| strings | load_1000_s | s | 1.1 | 1.09 | 1.13 | 2.41 | info | info |
| strings | load_100_s | s | 1.13 | 1.09 | 1.37 | 2.37 | info | info |
| strings | load_10_s | s | 1.54 | 1.51 | 1.56 | 3.25 | info | info |
| strings | load_3000000_s | s | 3.73 | 3.69 | 4.5 | 3.65 | info | info |
| strings | load_3211264_s | s | 3.91 | 3.91 | 4.85 | 3.87 | info | info |
| strings | load_3211265_s | s | 3.91 | 3.9 | 4.91 | 3.84 | info | info |

## 21-list-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| packed | bytes_per_element_10 | B | 75.58 | 46.81 | 43.96 | 46.38 | rel: <= 48.70 (5% over 46.38, +1)<br>ratio: gain over v1.2.2 1.61x >= 0.98x (60% of recorded 1.63x) | pass<br>pass |
| packed | bytes_per_element_100 | B | 65.19 | 36.39 | 36.41 | 36.39 | rel: <= 38.21 (5% over 36.39, +1)<br>ratio: gain over v1.2.2 1.79x >= 1.07x (60% of recorded 1.79x) | pass<br>pass |
| packed | bytes_per_element_1000 | B | 64.12 | 34.57 | 34.60 | 34.69 | rel: <= 36.42 (5% over 34.69, +1)<br>ratio: gain over v1.2.2 1.85x >= 1.11x (60% of recorded 1.85x) | pass<br>pass |
| packed | bytes_per_element_100000 | B | 68.48 | 34.49 | 34.31 | 34.66 | rel: <= 36.39 (5% over 34.66, +1)<br>ratio: gain over v1.2.2 1.99x >= 1.19x (60% of recorded 1.98x) | pass<br>pass |
| packed | encoding_10 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| packed | encoding_100 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| packed | encoding_1000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| packed | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| packed | load_100000_s | s | 1.1 | 1.07 | 1.13 | 1.08 | info | info |
| packed | load_1000_s | s | 1.11 | 1.06 | 1.11 | 1.08 | info | info |
| packed | load_100_s | s | 1.14 | 1.08 | 1.14 | 1.09 | info | info |
| packed | load_10_s | s | 1.5 | 1.5 | 1.53 | 1.51 | info | info |
| plain | bytes_per_element_10 | B | 77.18 | 61.29 | 44.00 | 77.98 | rel: <= 81.88 (5% over 77.98, +1) | pass |
| plain | bytes_per_element_100 | B | 65.35 | 49.35 | 36.40 | 65.43 | rel: <= 68.70 (5% over 65.43, +1) | pass |
| plain | bytes_per_element_1000 | B | 64.15 | 48.15 | 34.61 | 64.16 | rel: <= 67.37 (5% over 64.16, +1) | pass |
| plain | bytes_per_element_100000 | B | 68.52 | 52.52 | 34.31 | 68.52 | rel: <= 71.95 (5% over 68.52, +1) | pass |
| plain | encoding_10 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| plain | encoding_100 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| plain | encoding_1000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| plain | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| plain | load_100000_s | s | 1.1 | 1.09 | 1.12 | 1.09 | info | info |
| plain | load_1000_s | s | 1.12 | 1.09 | 1.13 | 1.13 | info | info |
| plain | load_100_s | s | 1.23 | 1.2 | 1.25 | 1.22 | info | info |
| plain | load_10_s | s | 2.98 | 2.9 | 2.87 | 2.78 | info | info |
| queue | bullmq_200000_bytes_per_element | B | 44.98 | 8.19 | 5.03 | 8.11 | rel: <= 9.11 (5% over 8.11, +1)<br>ratio: gain over v1.2.2 5.49x >= 3.33x (60% of recorded 5.55x) | pass<br>pass |
| queue | memory_usage_bullmq_200000 | % | 11.12 | 96.94 | 96.36 | 99.95 | info | info |
| queue | memory_usage_rotated_200000 | % | 13.34 | 99.49 | 97.34 | 99.98 | info | info |
| queue | memory_usage_sawtooth_low_1000000 | % | 3.13 | 98.81 | 99.31 | 99.99 | info | info |
| queue | rotated_200000_bytes_per_element | B | 44.97 | 8.54 | 5.17 | 8.66 | rel: <= 9.66 (5% over 8.66, +1)<br>ratio: gain over v1.2.2 5.27x >= 3.12x (60% of recorded 5.19x) | pass<br>pass |
| queue | sawtooth_low_1000000_bytes_per_element | B | 191.8 | 9.09 | 5.06 | 9.32 | rel: <= 10.32 (5% over 9.32, +1)<br>ratio: gain over v1.2.2 21.09x >= 12.35x (60% of recorded 20.58x) | pass<br>pass |
| short | bytes_per_element_10 | B | 51.58 | 19.62 | 11.96 | 20.38 | rel: <= 21.40 (5% over 20.38, +1)<br>ratio: gain over v1.2.2 2.63x >= 1.52x (60% of recorded 2.53x) | pass<br>pass |
| short | bytes_per_element_100 | B | 41.19 | 10.15 | 5.69 | 10.39 | rel: <= 11.39 (5% over 10.39, +1)<br>ratio: gain over v1.2.2 4.06x >= 2.38x (60% of recorded 3.96x) | pass<br>pass |
| short | bytes_per_element_1000 | B | 40.12 | 8.55 | 5.17 | 8.69 | rel: <= 9.69 (5% over 8.69, +1)<br>ratio: gain over v1.2.2 4.69x >= 2.77x (60% of recorded 4.62x) | pass<br>pass |
| short | bytes_per_element_100000 | B | 44.48 | 8.49 | 5.04 | 8.66 | rel: <= 9.66 (5% over 8.66, +1)<br>ratio: gain over v1.2.2 5.24x >= 3.08x (60% of recorded 5.14x) | pass<br>pass |
| short | encoding_10 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| short | encoding_100 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| short | encoding_1000 | code | 5 | 5 | 2 | 5 | bound: == 5 | pass |
| short | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| short | load_100000_s | s | 1.04 | 0.986 | 1.05 | 0.987 | info | info |
| short | load_1000_s | s | 1.01 | 0.989 | 1.03 | 0.98 | info | info |
| short | load_100_s | s | 1 | 0.966 | 1.03 | 0.966 | info | info |
| short | load_10_s | s | 1.46 | 1.47 | 1.45 | 1.43 | info | info |

## 22-scan-large-count

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| t4 | dbsize | keys | 40,000 | 40,000 | 40,000 | 40,000 | bound: == 40,000 | pass |
| t4 | ping_max_ms | ms | 4.28 | 3.05 | 7.89 | 5.54 | info | info |
| t4 | ping_p99_ms | ms | 2.48 | 0.479 | 3.08 | 0.542 | rel: <= 1.54 (50% over 0.542, +1) | pass |
| t4 | scan_call_us | us | 697.5 | 195.9 | 733.1 | 144.1 | rel: <= 167.7 (25% over 134.2, +30, recorded 144.1 scaled by host speed 1.07x (group)) | cleared |
| t4 | scan_calls | calls | 4 | 4 | 4 | 4 | info | info |
| t4 | scan_returned | keys | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| t4 | scan_server_us | us | 621.6 | 88.03 | 662.5 | 75.50 | rel: <= 100.3 (25% over 70.33, +30, recorded 75.50 scaled by host speed 1.07x (group))<br>ratio: gain over v1.2.2 7.06x >= 4.99x (60% of recorded 8.32x) | pass<br>pass |

## 23-pubsub-pattern-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| channel | delivered_per_s | msg/s | 1,484,760 | 1,601,309 | 1,449,586 | 1,468,950 | rel: >= 1,316,641 (10% under 1,462,934, recorded 1,468,950 scaled by host speed 1.00x (host))<br>vs_redis: 0.91x Redis <= 1.1x | pass<br>pass |
| channel | delivery_p99_ms | ms | 1.08 | 0.573 | 0.905 | 0.685 | rel: <= 1.68 (50% over 0.685, +1) | pass |
| channel | lost | messages | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| channel | published_per_s | req/s | 92,851 | 100,150 | 90,648 | 91,870 | info | info |
| pattern | delivered_per_s | msg/s | 1,191,916 | 1,541,110 | 1,383,580 | 1,467,643 | rel: >= 1,315,469 (10% under 1,461,633, recorded 1,467,643 scaled by host speed 1.00x (host))<br>vs_redis: 0.90x Redis <= 1.1x | pass<br>pass |
| pattern | delivery_p99_ms | ms | 0.884 | 0.544 | 0.889 | 0.765 | rel: <= 1.77 (50% over 0.765, +1) | pass |
| pattern | lost | messages | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| pattern | published_per_s | req/s | 73,529 | 95,435 | 85,555 | 90,840 | info | info |

## 24-snapshot-size

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| coll-default | keys | keys | 350,000 | 350,000 | 350,000 | 350,000 | info | info |
| coll-default | load_ms | ms | 1,105 | 1,004 | 507.4 | 1,004 | vs_v1_2_2: 0.91x v1.2.2 <= 1.5x | pass |
| coll-default | save_ms | ms | 846.0 | 921.9 | 993.8 | 803.0 | vs_v1_2_2: 1.09x v1.2.2 <= 2.5x | pass |
| coll-default | snapshot_mb | MB | 107.5 | 107.5 | 84.11 | 107.5 | vs_v1_2_2: 1.00x v1.2.2 <= 1.01x | pass |
| coll-yes | keys | keys | 350,000 | 350,000 | 350,000 | 350,000 | info | info |
| coll-yes | load_ms | ms | 1,105 | 1,104 | 504.7 | 1,205 | vs_v1_2_2: 1.00x v1.2.2 <= 1.5x | pass |
| coll-yes | save_ms | ms | 941.3 | 500.7 | 928.9 | 476.1 | vs_v1_2_2: 0.53x v1.2.2 <= 2.5x | pass |
| coll-yes | snapshot_mb | MB | 107.5 | 46.09 | 84.11 | 46.09 | ratio: gain over v1.2.2 2.33x >= 1.40x (60% of recorded 2.33x) | pass |
| issue-default | keys | keys | 6,000,000 | 6,000,000 | 6,000,000 | 6,000,000 | info | info |
| issue-default | load_ms | ms | 7,322 | 7,025 | 5,370 | 7,021 | vs_v1_2_2: 0.96x v1.2.2 <= 1.5x | pass |
| issue-default | save_ms | ms | 9,246 | 6,048 | 6,828 | 6,102 | vs_v1_2_2: 0.65x v1.2.2 <= 2.5x | pass |
| issue-default | snapshot_mb | MB | 1,007 | 1,007 | 213.8 | 1,007 | vs_v1_2_2: 1.00x v1.2.2 <= 1.01x | pass |
| issue-yes | keys | keys | 6,000,000 | 6,000,000 | 6,000,000 | 6,000,000 | info | info |
| issue-yes | load_ms | ms | 7,322 | 7,021 | 5,381 | 7,325 | vs_v1_2_2: 0.96x v1.2.2 <= 1.5x | pass |
| issue-yes | save_ms | ms | 6,047 | 1,275 | 6,884 | 1,375 | vs_v1_2_2: 0.21x v1.2.2 <= 2.5x | pass |
| issue-yes | snapshot_mb | MB | 1,007 | 49.47 | 213.8 | 49.47 | ratio: gain over v1.2.2 20.35x >= 12.21x (60% of recorded 20.35x)<br>vs_redis: 0.23x Redis <= 1.5x | pass<br>pass |

## 25-centrifuge-scripts-publish

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| publish | publish_8x16_per_s | calls/s | 1,362,912 | 1,479,231 | 1,219,456 | 1,554,222 | rel: >= 1,278,554 (10% under 1,420,616, recorded 1,554,222 scaled by host speed 0.91x (host))<br>vs_v1_2_2: 0.92x v1.2.2 <= 1.08x | pass<br>pass |
| publish | publish_p16_per_s | calls/s | 382,803 | 383,089 | 415,345 | 382,411 | rel: >= 314,584 (10% under 349,537, recorded 382,411 scaled by host speed 0.91x (host))<br>vs_v1_2_2: 1.00x v1.2.2 <= 1.05x | pass<br>pass |
| scripts | add_calls_per_s | calls/s | 45,418 | 68,953 | 56,865 | 50,280 | rel: >= 41,362 (10% under 45,958, recorded 50,280 scaled by host speed 0.91x (host))<br>vs_v1_2_2: 0.66x v1.2.2 <= 1.05x | pass<br>pass |
| scripts | history_calls_per_s | calls/s | 54,574 | 83,181 | 68,145 | 60,044 | rel: >= 49,394 (10% under 54,882, recorded 60,044 scaled by host speed 0.91x (host))<br>vs_v1_2_2: 0.66x v1.2.2 <= 1.05x | pass<br>pass |

## 26-vector-sets-ann

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| cohere768_100k | bytes_per_vector | B | 3,168 | 1,251 | 1,525 | 1,252 | rel: <= 1,315 (5% over 1,252)<br>vs_redis: 0.82x Redis <= 1x | pass<br>pass |
| cohere768_100k | ef | EF | 10.00 | 160.0 | 320.0 | 160.0 | info | info |
| cohere768_100k | recall_at_10 | ratio | 1 | 0.952 | 0.953 | 0.951 | bound: >= 0.95 | pass |
| cohere768_100k | rss_per_vector | B | 3,186 | 1,366 | 1,555 | 1,362 | info | info |
| cohere768_100k | vadd_per_s | VADD/s | 108,403 | 4,919 | 1,438 | 4,805 | rel: >= 4,196 (10% under 4,663, recorded 4,805 scaled by host speed 0.97x (group))<br>vs_redis: 0.29x Redis <= 0.5x | pass<br>pass |
| cohere768_100k | vsim_p99_ms_c1 | ms | 41.70 | 0.804 | 1.97 | 0.829 | info | info |
| cohere768_100k | vsim_p99_ms_c100 | ms | 3,133 | 32.15 | 119.8 | 36.04 | info | info |
| cohere768_100k | vsim_p99_ms_c16 | ms | 304.0 | 5.54 | 18.82 | 5.33 | info | info |
| cohere768_100k | vsim_qps_c1 | q/s | 25.11 | 1,598 | 669.2 | 1,535 | rel: >= 1,117 (25% under 1,490, recorded 1,535 scaled by host speed 0.97x (group)) | pass |
| cohere768_100k | vsim_qps_c100 | q/s | 67.03 | 4,522 | 1,720 | 4,424 | rel: >= 3,220 (25% under 4,293, recorded 4,424 scaled by host speed 0.97x (group)) | pass |
| cohere768_100k | vsim_qps_c16 | q/s | 77.83 | 4,524 | 1,718 | 4,465 | rel: >= 3,250 (25% under 4,333, recorded 4,465 scaled by host speed 0.97x (group)) | pass |
| glove100_100k | bytes_per_vector | B | 495.8 | 546.2 | 869.0 | 546.7 | rel: <= 574.0 (5% over 546.7)<br>vs_redis: 0.63x Redis <= 1x | pass<br>pass |
| glove100_100k | ef | EF | 10.00 | 320.0 | 640.0 | 320.0 | info | info |
| glove100_100k | recall_at_10 | ratio | 1 | 0.96 | 0.971 | 0.958 | bound: >= 0.95 | pass |
| glove100_100k | rss_per_vector | B | 514.7 | 616.1 | 888.7 | 615.8 | info | info |
| glove100_100k | vadd_per_s | VADD/s | 187,762 | 7,339 | 2,453 | 6,608 | rel: >= 5,933 (10% under 6,592, recorded 6,608 scaled by host speed 1.00x (group))<br>vs_redis: 0.33x Redis <= 0.5x | pass<br>pass |
| glove100_100k | vsim_p99_ms_c1 | ms | 12.56 | 0.777 | 2.57 | 0.877 | info | info |
| glove100_100k | vsim_p99_ms_c100 | ms | 955.4 | 40.91 | 136.4 | 36.15 | info | info |
| glove100_100k | vsim_p99_ms_c16 | ms | 142.6 | 5.34 | 22.29 | 7.01 | info | info |
| glove100_100k | vsim_qps_c1 | q/s | 84.68 | 1,603 | 580.4 | 1,325 | rel: >= 991.0 (25% under 1,321, recorded 1,325 scaled by host speed 1.00x (group)) | pass |
| glove100_100k | vsim_qps_c100 | q/s | 196.1 | 4,248 | 1,423 | 3,873 | rel: >= 2,897 (25% under 3,863, recorded 3,873 scaled by host speed 1.00x (group)) | pass |
| glove100_100k | vsim_qps_c16 | q/s | 195.5 | 4,221 | 1,423 | 3,803 | rel: >= 2,845 (25% under 3,794, recorded 3,803 scaled by host speed 1.00x (group)) | pass |

## 27-ratelimit-restarted

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| t2 | checks_per_s_bg0k | checks/s | 31,448 | 31,455 | 31,572 | 31,168 | rel: >= 29,126 (10% under 32,363, recorded 31,168 scaled by host speed 1.04x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | checks_per_s_bg100k | checks/s | 28,897 | 31,824 | 31,807 | 31,399 | rel: >= 29,342 (10% under 32,603, recorded 31,399 scaled by host speed 1.04x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | checks_per_s_bg50k | checks/s | 30,854 | 31,839 | 31,861 | 31,553 | rel: >= 29,486 (10% under 32,763, recorded 31,553 scaled by host speed 1.04x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | p99_ms_bg0k | ms | 0.197 | 0.133 | 0.243 | 0.218 | rel: <= 0.718 (100% over 0.218, +0.5) | pass |
| t2 | p99_ms_bg100k | ms | 2.35 | 0.077 | 0.108 | 0.19 | rel: <= 0.69 (100% over 0.19, +0.5)<br>vs_v1_2_2: 0.03x v1.2.2 <= 0.5x | pass<br>pass |
| t2 | p99_ms_bg50k | ms | 1.09 | 0.07 | 0.084 | 0.145 | rel: <= 0.645 (100% over 0.145, +0.5)<br>vs_v1_2_2: 0.06x v1.2.2 <= 0.5x | pass<br>pass |
| t2 | set_p100_per_s | SETs/s | 962,190 | 1,634,320 | 1,163,146 | 1,374,437 | rel: >= 1,284,410 (10% under 1,427,122, recorded 1,374,437 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 1.70x >= 0.89x (60% of recorded 1.48x) | pass<br>pass |
| t2 | set_p16_per_s | SETs/s | 853,713 | 1,182,537 | 808,563 | 1,056,867 | rel: >= 987,641 (10% under 1,097,379, recorded 1,056,867 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 1.39x >= 0.83x (60% of recorded 1.39x) | pass<br>pass |

## 28-ft-hnsw

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| beside | getset_ops_beside_build | ops/s | 77,655 | 91,409 | 2,272 | 86,892 | info | info |
| beside | getset_p99_ms_beside_build | ms | 0.751 | 0.655 | 21.25 | 0.655 | rel: <= 1.16 (50% over 0.655, +0.5)<br>vs_v1_2_2: 0.87x v1.2.2 <= 2x | pass<br>pass |
| beside | ingest_docs_per_s_beside | docs/s | 978.0 | 1,114 | 1,809 | 1,089 | info | info |
| beside | knn_p50_ms_beside_ingest | ms | 0.771 | 0.699 | 19.55 | 0.708 | rel: <= 0.92 (30% over 0.708, +0.2)<br>vs_v1_2_2: 0.91x v1.2.2 <= 2x | pass<br>pass |
| pipeline-n3 | acked_docs_per_s | docs/s | 1,491 | 3,979 | 3,891 | 4,163 | info | info |
| pipeline-n3 | build_docs_per_s | docs/s | 1,490 | 3,938 | 3,712 | 4,124 | rel: >= 3,360 (10% under 3,734, recorded 4,124 scaled by host speed 0.91x (group))<br>ratio: gain over v1.2.2 2.64x >= 1.53x (60% of recorded 2.55x)<br>vs_redis: 0.94x Redis <= 1.5x | pass<br>pass<br>pass |
| pipeline-n3 | knn_p99_ms_ef100 | ms | 0.664 | 0.672 | 0.77 | 0.71 | info | info |
| pipeline-n3 | knn_qps_ef100 | q/s | 1,750 | 1,996 | 1,689 | 2,005 | rel: >= 1,633 (10% under 1,815, recorded 2,005 scaled by host speed 0.91x (group)) | pass |
| pipeline-n3 | knn_recall_at_10 | ratio | 0.516 | 0.516 | 0.462 | 0.514 | rel: >= 0.504 (2% under 0.514) | pass |
| pipeline-n3 | rss_per_doc | B | 4,173 | 4,020 | 4,478 | 4,180 | rel: <= 4,389 (5% over 4,180) | pass |
| pipeline | acked_docs_per_s | docs/s | 1,541 | 1,698 | 3,902 | 1,629 | info | info |
| pipeline | build_docs_per_s | docs/s | 1,541 | 1,698 | 3,733 | 1,629 | rel: >= 1,355 (10% under 1,505, recorded 1,629 scaled by host speed 0.92x (group))<br>vs_v1_2_2: 0.91x v1.2.2 <= 1.05x | pass<br>pass |
| pipeline | knn_p99_ms_ef100 | ms | 0.658 | 0.613 | 0.723 | 0.68 | info | info |
| pipeline | knn_qps_ef100 | q/s | 1,848 | 2,034 | 1,691 | 2,094 | rel: >= 1,741 (10% under 1,935, recorded 2,094 scaled by host speed 0.92x (group)) | pass |
| pipeline | knn_recall_at_10 | ratio | 0.522 | 0.525 | 0.47 | 0.517 | rel: >= 0.506 (2% under 0.517) | pass |
| pipeline | rss_per_doc | B | 4,173 | 3,986 | 4,371 | 4,128 | rel: <= 4,334 (5% over 4,128) | pass |

## 29-unpipelined-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio1 | get_client_cpus | cpus | 1.35 | 1.43 | - | - | info | info |
| tokio1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | get_per_s | req/s | 106,604 | 111,258 | - | - | vs_v1_2_2: 0.96x v1.2.2 <= 1.05x | pass |
| tokio1 | get_server_cpus | cpus | 0.998 | 1 | - | - | info | info |
| tokio1 | incr_client_cpus | cpus | 1.32 | 1.4 | - | - | info | info |
| tokio1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | incr_per_s | req/s | 105,766 | 109,892 | - | - | vs_v1_2_2: 0.96x v1.2.2 <= 1.05x | pass |
| tokio1 | incr_server_cpus | cpus | 1 | 0.998 | - | - | info | info |
| tokio1 | pttl_client_cpus | cpus | 1.34 | 1.42 | - | - | info | info |
| tokio1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | pttl_per_s | req/s | 107,638 | 112,077 | - | - | vs_v1_2_2: 0.96x v1.2.2 <= 1.05x | pass |
| tokio1 | pttl_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | publish_client_cpus | cpus | 1.33 | 1.43 | - | - | info | info |
| tokio1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | publish_per_s | req/s | 107,022 | 114,387 | - | - | vs_v1_2_2: 0.94x v1.2.2 <= 1.05x | pass |
| tokio1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | set_client_cpus | cpus | 1.32 | 1.38 | - | - | info | info |
| tokio1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | set_per_s | req/s | 104,906 | 108,313 | - | - | vs_v1_2_2: 0.97x v1.2.2 <= 1.05x | pass |
| tokio1 | set_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio2 | get_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | get_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | get_per_s | req/s | 179,916 | 182,674 | - | - | info | info |
| tokio2 | get_server_cpus | cpus | 1.84 | 1.83 | - | - | info | info |
| tokio2 | incr_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | incr_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | incr_per_s | req/s | 183,518 | 183,603 | - | - | info | info |
| tokio2 | incr_server_cpus | cpus | 1.87 | 1.86 | - | - | info | info |
| tokio2 | pttl_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | pttl_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | pttl_per_s | req/s | 183,199 | 183,704 | - | - | info | info |
| tokio2 | pttl_server_cpus | cpus | 1.85 | 1.84 | - | - | info | info |
| tokio2 | publish_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | publish_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | publish_per_s | req/s | 184,445 | 183,797 | - | - | info | info |
| tokio2 | publish_server_cpus | cpus | 1.87 | 1.82 | - | - | info | info |
| tokio2 | set_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | set_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | set_per_s | req/s | 182,032 | 183,249 | - | - | info | info |
| tokio2 | set_server_cpus | cpus | 1.87 | 1.85 | - | - | info | info |
| uring1 | get_client_cpus | cpus | 1.39 | 1.4 | - | - | info | info |
| uring1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | get_per_s | req/s | 130,184 | 136,738 | - | - | vs_v1_2_2: 0.95x v1.2.2 <= 1.05x | pass |
| uring1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | incr_client_cpus | cpus | 1.37 | 1.42 | - | - | info | info |
| uring1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | incr_per_s | req/s | 131,958 | 139,347 | - | - | vs_v1_2_2: 0.95x v1.2.2 <= 1.05x | pass |
| uring1 | incr_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | pttl_client_cpus | cpus | 1.38 | 1.42 | - | - | info | info |
| uring1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | pttl_per_s | req/s | 138,831 | 141,218 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring1 | pttl_server_cpus | cpus | 1 | 0.998 | - | - | info | info |
| uring1 | publish_client_cpus | cpus | 1.41 | 1.45 | - | - | info | info |
| uring1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | publish_per_s | req/s | 141,790 | 144,822 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | set_client_cpus | cpus | 1.39 | 1.4 | - | - | info | info |
| uring1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | set_per_s | req/s | 129,605 | 135,654 | - | - | vs_v1_2_2: 0.96x v1.2.2 <= 1.05x | pass |
| uring1 | set_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring2 | get_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | get_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | get_per_s | req/s | 159,525 | 177,288 | - | - | info | info |
| uring2 | get_server_cpus | cpus | 1.93 | 1.95 | - | - | info | info |
| uring2 | incr_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | incr_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | incr_per_s | req/s | 160,716 | 179,059 | - | - | info | info |
| uring2 | incr_server_cpus | cpus | 1.94 | 1.96 | - | - | info | info |
| uring2 | pttl_client_cpus | cpus | 1.99 | 2 | - | - | info | info |
| uring2 | pttl_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | pttl_per_s | req/s | 159,658 | 178,927 | - | - | info | info |
| uring2 | pttl_server_cpus | cpus | 1.91 | 1.94 | - | - | info | info |
| uring2 | publish_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | publish_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | publish_per_s | req/s | 161,430 | 179,036 | - | - | info | info |
| uring2 | publish_server_cpus | cpus | 1.92 | 1.92 | - | - | info | info |
| uring2 | set_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | set_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | set_per_s | req/s | 160,528 | 177,364 | - | - | info | info |
| uring2 | set_server_cpus | cpus | 1.93 | 1.95 | - | - | info | info |

## 30-script-call-cost

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| scripts | lock_calls_per_s | calls/s | 99,602 | 101,419 | 121,094 | 111,013 | rel: >= 90,782 (10% under 100,868, recorded 111,013 scaled by host speed 0.91x (group)) | pass |
| scripts | lock_cpu_us_per_call | us | 10.05 | 9.88 | 8.25 | 9.01 | rel: <= 10.90 (10% over 9.91, recorded 9.01 scaled by host speed 0.91x (group))<br>vs_v1_2_2: 0.98x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | lock_tag_calls_per_s | calls/s | 87,869 | 104,679 | 112,834 | 106,473 | rel: >= 87,069 (10% under 96,743, recorded 106,473 scaled by host speed 0.91x (group)) | pass |
| scripts | lock_tag_cpu_us_per_call | us | 11.39 | 9.58 | 8.85 | 9.4 | rel: <= 11.38 (10% over 10.35, recorded 9.4 scaled by host speed 0.91x (group))<br>vs_v1_2_2: 0.84x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | return1_calls_per_s | calls/s | 115,529 | 127,082 | 149,607 | 125,187 | rel: >= 102,372 (10% under 113,747, recorded 125,187 scaled by host speed 0.91x (group)) | pass |
| scripts | return1_cpu_us_per_call | us | 8.67 | 7.89 | 6.69 | 8 | rel: <= 9.68 (10% over 8.8, recorded 8 scaled by host speed 0.91x (group))<br>vs_v1_2_2: 0.91x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | return1_tag_calls_per_s | calls/s | 110,154 | 120,459 | 127,504 | 116,000 | rel: >= 94,860 (10% under 105,400, recorded 116,000 scaled by host speed 0.91x (group)) | pass |
| scripts | return1_tag_cpu_us_per_call | us | 9.11 | 8.34 | 7.84 | 8.65 | rel: <= 10.47 (10% over 9.52, recorded 8.65 scaled by host speed 0.91x (group))<br>vs_v1_2_2: 0.92x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | tyk_calls_per_s | calls/s | 58,816 | 69,352 | 74,638 | 79,574 | rel: >= 65,072 (10% under 72,302, recorded 79,574 scaled by host speed 0.91x (group)) | pass |
| scripts | tyk_cpu_us_per_call | us | 17.04 | 14.44 | 13.40 | 12.60 | rel: <= 15.25 (10% over 13.86, recorded 12.60 scaled by host speed 0.91x (group))<br>vs_v1_2_2: 0.85x v1.2.2 <= 0.93x | pass<br>pass |
| scripts | tyk_tag_calls_per_s | calls/s | 56,850 | 64,399 | 71,770 | 74,439 | rel: >= 60,873 (10% under 67,637, recorded 74,439 scaled by host speed 0.91x (group)) | pass |
| scripts | tyk_tag_cpu_us_per_call | us | 17.63 | 15.57 | 13.95 | 13.47 | rel: <= 16.30 (10% over 14.82, recorded 13.47 scaled by host speed 0.91x (group))<br>vs_v1_2_2: 0.88x v1.2.2 <= 0.93x | pass<br>pass |

## 32-default-threads

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| shared | default_threads | threads | 2 | 2 | - | 2 | info | info |
| shared | get_c50_rps_best | req/s | 118,396 | 132,191 | - | 118,506 | info | info |
| shared | get_c50_rps_best_threads | threads | 1 | 1 | - | 1 | info | info |
| shared | get_c50_rps_default | req/s | 107,558 | 109,877 | - | 103,748 | info | info |
| shared | get_c50_rps_default_vs_best | ratio | 0.908 | 0.831 | - | 0.875 | info | info |
| shared | pubsub_lost | messages | 0 | 0 | - | 0 | bound: == 0 | pass |
| shared | pubsub_per_s_best | msg/s | 1,312,799 | 1,570,772 | - | 1,441,490 | info | info |
| shared | pubsub_per_s_best_threads | threads | 2 | 2 | - | 2 | info | info |
| shared | pubsub_per_s_default | msg/s | 1,269,797 | 1,566,257 | - | 1,513,947 | info | info |
| shared | pubsub_per_s_default_vs_best | ratio | 0.967 | 0.997 | - | 1.05 | info | info |
| shared | set_p16_rps_best | req/s | 1,262,560 | 1,267,664 | - | 1,078,546 | info | info |
| shared | set_p16_rps_best_threads | threads | 2 | 2 | - | 1 | info | info |
| shared | set_p16_rps_default | req/s | 1,313,164 | 1,374,237 | - | 1,298,379 | info | info |
| shared | set_p16_rps_default_vs_best | ratio | 1.04 | 1.08 | - | 1.2 | info | info |
| shared | xadd5_rps_best | req/s | 411,690 | 632,183 | - | 597,641 | info | info |
| shared | xadd5_rps_best_threads | threads | 1 | 1 | - | 1 | info | info |
| shared | xadd5_rps_default | req/s | 309,020 | 549,158 | - | 559,162 | info | info |
| shared | xadd5_rps_default_vs_best | ratio | 0.751 | 0.869 | - | 0.936 | info | info |

## 33-ft-aggregate-groupby

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| docs2m | avg_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | avg_ms | ms | 3,614 | 1,041 | - | 1,033 | rel: <= 1,137 (10% over 1,034, recorded 1,033 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 3.47x >= 2.08x (60% of recorded 3.47x) | pass<br>pass |
| docs2m | bytes_per_doc | B | 1,366 | 614.1 | - | 640.9 | info | info |
| docs2m | count_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | count_ms | ms | 3,184 | 908.6 | - | 913.2 | rel: <= 1,006 (10% over 914.4, recorded 913.2 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 3.50x >= 2.09x (60% of recorded 3.48x) | pass<br>pass |
| docs2m | filtered_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | filtered_ms | ms | 1,186 | 340.7 | - | 358.1 | rel: <= 394.4 (10% over 358.6, recorded 358.1 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 3.48x >= 1.99x (60% of recorded 3.31x) | pass<br>pass |
| docs2m | load_s | s | 33.77 | 31.93 | - | 31.57 | info | info |
| docs2m | postings_ids_mib | MiB | 188.9 | 146.1 | - | 122.4 | info | info |
| docs2m | postings_numeric_mib | MiB | 94.04 | 94.04 | - | 94.04 | info | info |
| docs2m | postings_tag_mib | MiB | 282.5 | 214.6 | - | 198.6 | info | info |
| docs2m | rss_loaded_mib | MiB | 3,240 | 1,371 | - | 1,488 | rel: <= 1,563 (5% over 1,488)<br>ratio: gain over v1.2.2 2.36x >= 1.31x (60% of recorded 2.18x) | pass<br>pass |
| docs2m | rss_peak_load_mib | MiB | 3,290 | 1,429 | - | 1,509 | info | info |
| docs2m | rss_peak_mib | MiB | 4,789 | 1,454 | - | 1,543 | rel: <= 1,697 (10% over 1,543)<br>ratio: gain over v1.2.2 3.29x >= 1.86x (60% of recorded 3.10x) | pass<br>pass |
| docs2m | text_docs_mib | MiB | 54.89 | 54.89 | - | 54.89 | info | info |
| docs2m | text_postings_mib | MiB | 335.9 | 0.25 | - | 0.25 | info | info |
| docs2m | text_terms_mib | MiB | 125.8 | 173.8 | - | 157.8 | info | info |
| docs2m | used_memory_mib | MiB | 2,607 | 1,173 | - | 1,224 | rel: <= 1,285 (5% over 1,224)<br>ratio: gain over v1.2.2 2.22x >= 1.28x (60% of recorded 2.13x) | pass<br>pass |

## 35-tokio-pipelined-reads

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | set_1k_p16_per_s | req/s | 285,804 | 579,859 | - | 587,037 | rel: >= 525,008 (10% under 583,342, recorded 587,037 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 2.03x >= 1.22x (60% of recorded 2.04x) | pass<br>pass |
| tokio | set_4k_p32_per_s | req/s | 95,698 | 246,203 | - | 235,149 | rel: >= 210,302 (10% under 233,669, recorded 235,149 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 2.57x >= 1.47x (60% of recorded 2.44x) | pass<br>pass |
| tokio | small_rcvbuf_pipeline_ok | flag | 0 | 1 | - | 1 | bound: >= 1 | pass |
| tokio | small_rcvbuf_pipeline_s | s | 20.02 | 0.126 | - | 0.133 | info | info |

## 37-zrandmember-by-count

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | c1000_srv_us | us | 434.8 | 113.2 | 459.4 | 86.93 | rel: <= 189.3 (100% over 94.64, +3, recorded 86.93 scaled by host speed 0.92x (group))<br>vs_redis: 0.25x Redis <= 3x | pass<br>pass |
| n100k | c1000_us | us | 1,291 | 915.9 | 1,265 | 788.9 | rel: <= 1,288 (50% over 858.9, +20, recorded 788.9 scaled by host speed 0.92x (group))<br>ratio: gain over v1.2.2 1.41x >= 0.84x (60% of recorded 1.40x) | pass<br>pass |
| n100k | c1000_ws_srv_us | us | 586.1 | 147.2 | 518.4 | 131.9 | rel: <= 287.2 (100% over 143.6, +3, recorded 131.9 scaled by host speed 0.92x (group))<br>vs_redis: 0.28x Redis <= 3x | pass<br>pass |
| n100k | c1000_ws_us | us | 2,188 | 1,716 | 2,073 | 1,469 | rel: <= 2,400 (50% over 1,600, +20, recorded 1,469 scaled by host speed 0.92x (group))<br>ratio: gain over v1.2.2 1.28x >= 0.79x (60% of recorded 1.32x) | pass<br>pass |
| n100k | c10_srv_us | us | 277.2 | 3.13 | 5.96 | 1.29 | rel: <= 4.4 (100% over 1.4, +3, recorded 1.29 scaled by host speed 0.92x (group))<br>vs_redis: 0.53x Redis <= 3x | pass<br>pass |
| n100k | c10_us | us | 352.5 | 77.85 | 62.42 | 56.75 | rel: <= 92.67 (50% over 61.78, +20, recorded 56.75 scaled by host speed 0.92x (group))<br>ratio: gain over v1.2.2 4.53x >= 3.51x (60% of recorded 5.84x) | pass<br>pass |
| n100k | c10_ws_srv_us | us | 287.4 | 3.24 | 6 | 2.03 | rel: <= 5.21 (100% over 2.21, +3, recorded 2.03 scaled by host speed 0.92x (group))<br>vs_redis: 0.54x Redis <= 3x | pass<br>pass |
| n100k | c10_ws_us | us | 415.9 | 87.42 | 70.53 | 64.86 | rel: <= 105.9 (50% over 70.61, +20, recorded 64.86 scaled by host speed 0.92x (group))<br>ratio: gain over v1.2.2 4.76x >= 3.14x (60% of recorded 5.23x) | pass<br>pass |
| n100k | c1_srv_us | us | 284.0 | 1.56 | 0.853 | 0.487 | rel: <= 3.53 (100% over 0.53, +3, recorded 0.487 scaled by host speed 0.92x (group)) | pass |
| n100k | c1_us | us | 397.1 | 69.33 | 49.49 | 49.31 | rel: <= 80.52 (50% over 53.68, +20, recorded 49.31 scaled by host speed 0.92x (group))<br>ratio: gain over v1.2.2 5.73x >= 3.91x (60% of recorded 6.52x) | pass<br>pass |
| n100k | c1_ws_srv_us | us | 278.5 | 1.69 | 0.927 | 1 | rel: <= 4.09 (100% over 1.09, +3, recorded 1 scaled by host speed 0.92x (group)) | pass |
| n100k | c1_ws_us | us | 364.8 | 71.72 | 53.10 | 56.31 | rel: <= 91.95 (50% over 61.30, +20, recorded 56.31 scaled by host speed 0.92x (group))<br>ratio: gain over v1.2.2 5.09x >= 3.45x (60% of recorded 5.75x) | pass<br>pass |
| n100k | m1000_srv_us | us | 402.4 | 123.0 | 347.5 | 128.4 | rel: <= 279.5 (100% over 139.8, +3, recorded 128.4 scaled by host speed 0.92x (group))<br>vs_redis: 0.35x Redis <= 3x | pass<br>pass |
| n100k | m1000_us | us | 1,283 | 966.4 | 1,166 | 833.2 | rel: <= 1,361 (50% over 907.1, +20, recorded 833.2 scaled by host speed 0.92x (group))<br>ratio: gain over v1.2.2 1.33x >= 0.76x (60% of recorded 1.27x) | pass<br>pass |
| n100k | m1000_ws_srv_us | us | 547.1 | 205.2 | 400.0 | 207.8 | rel: <= 452.4 (100% over 226.2, +3, recorded 207.8 scaled by host speed 0.92x (group))<br>vs_redis: 0.51x Redis <= 3x | pass<br>pass |
| n100k | m1000_ws_us | us | 2,175 | 1,801 | 1,988 | 1,547 | rel: <= 2,526 (50% over 1,684, +20, recorded 1,547 scaled by host speed 0.92x (group))<br>ratio: gain over v1.2.2 1.21x >= 0.73x (60% of recorded 1.21x) | pass<br>pass |
| n100k | m10_srv_us | us | 253.0 | 2.8 | 4.57 | 2.33 | rel: <= 5.54 (100% over 2.54, +3, recorded 2.33 scaled by host speed 0.92x (group))<br>vs_redis: 0.61x Redis <= 3x | pass<br>pass |
| n100k | m10_us | us | 373.8 | 78.64 | 62.02 | 60.31 | rel: <= 98.49 (50% over 65.66, +20, recorded 60.31 scaled by host speed 0.92x (group))<br>ratio: gain over v1.2.2 4.75x >= 3.01x (60% of recorded 5.02x) | pass<br>pass |
| n100k | m10_ws_srv_us | us | 244.4 | 3.71 | 4.76 | 2.84 | rel: <= 6.18 (100% over 3.09, +3, recorded 2.84 scaled by host speed 0.92x (group))<br>vs_redis: 0.78x Redis <= 3x | pass<br>pass |
| n100k | m10_ws_us | us | 324.8 | 87.98 | 70.18 | 68.73 | rel: <= 112.2 (50% over 74.82, +20, recorded 68.73 scaled by host speed 0.92x (group))<br>ratio: gain over v1.2.2 3.69x >= 2.68x (60% of recorded 4.47x) | pass<br>pass |
| n100k | none_srv_us | us | 246.1 | 1.32 | 1.6 | 0.06 | rel: <= 3.07 (100% over 0.0653, +3, recorded 0.06 scaled by host speed 0.92x (group)) | pass |
| n100k | none_us | us | 341.9 | 76.78 | 47.80 | 46.79 | rel: <= 76.41 (50% over 50.94, +20, recorded 46.79 scaled by host speed 0.92x (group))<br>ratio: gain over v1.2.2 4.45x >= 3.70x (60% of recorded 6.16x) | cleared<br>pass |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n1k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1k | c1000_srv_us | us | 74.90 | 19.27 | 48.24 | 14.76 | rel: <= 31.01 (100% over 15.51, +3, recorded 14.76 scaled by host speed 0.95x (group)) | pass |
| n1k | c1000_us | us | 869.0 | 839.8 | 855.0 | 700.2 | rel: <= 1,104 (50% over 735.8, +20, recorded 700.2 scaled by host speed 0.95x (group)) | pass |
| n1k | c1000_ws_srv_us | us | 158.4 | 30.80 | 75.43 | 26.08 | rel: <= 54.82 (100% over 27.41, +3, recorded 26.08 scaled by host speed 0.95x (group)) | pass |
| n1k | c1000_ws_us | us | 1,691 | 1,615 | 1,624 | 1,338 | rel: <= 2,108 (50% over 1,406, +20, recorded 1,338 scaled by host speed 0.95x (group)) | pass |
| n1k | c10_srv_us | us | 3.12 | 1.02 | 3.05 | 1.01 | rel: <= 4.06 (100% over 1.06, +3, recorded 1.01 scaled by host speed 0.95x (group)) | pass |
| n1k | c10_us | us | 66.53 | 58.56 | 59.28 | 55.14 | rel: <= 86.91 (50% over 57.94, +20, recorded 55.14 scaled by host speed 0.95x (group)) | pass |
| n1k | c10_ws_srv_us | us | 4.04 | 1.02 | 3.42 | 1.14 | rel: <= 4.2 (100% over 1.2, +3, recorded 1.14 scaled by host speed 0.95x (group)) | pass |
| n1k | c10_ws_us | us | 70.66 | 67.16 | 68.43 | 62.99 | rel: <= 99.29 (50% over 66.19, +20, recorded 62.99 scaled by host speed 0.95x (group)) | pass |
| n1k | c1_srv_us | us | 2.45 | 1 | 1.07 | 0.09 | rel: <= 3.09 (100% over 0.0946, +3, recorded 0.09 scaled by host speed 0.95x (group)) | pass |
| n1k | c1_us | us | 54.15 | 67.95 | 62.75 | 48.83 | rel: <= 76.97 (50% over 51.31, +20, recorded 48.83 scaled by host speed 0.95x (group)) | pass |
| n1k | c1_ws_srv_us | us | 2.94 | 0.041 | 0.541 | 0.171 | rel: <= 3.18 (100% over 0.18, +3, recorded 0.171 scaled by host speed 0.95x (group)) | pass |
| n1k | c1_ws_us | us | 55.57 | 53.21 | 51.81 | 50.56 | rel: <= 79.70 (50% over 53.13, +20, recorded 50.56 scaled by host speed 0.95x (group)) | pass |
| n1k | m1000_srv_us | us | 85.98 | 38.80 | 153.6 | 66.41 | rel: <= 139.6 (100% over 69.79, +3, recorded 66.41 scaled by host speed 0.95x (group)) | pass |
| n1k | m1000_us | us | 905.1 | 884.1 | 969.4 | 743.9 | rel: <= 1,173 (50% over 781.7, +20, recorded 743.9 scaled by host speed 0.95x (group)) | pass |
| n1k | m1000_ws_srv_us | us | 162.8 | 53.78 | 182.1 | 78.68 | rel: <= 165.4 (100% over 82.68, +3, recorded 78.68 scaled by host speed 0.95x (group)) | pass |
| n1k | m1000_ws_us | us | 1,729 | 1,663 | 1,743 | 1,390 | rel: <= 2,192 (50% over 1,461, +20, recorded 1,390 scaled by host speed 0.95x (group)) | pass |
| n1k | m10_srv_us | us | 3.07 | 1.75 | 2.77 | 0.985 | rel: <= 4.04 (100% over 1.04, +3, recorded 0.985 scaled by host speed 0.95x (group)) | pass |
| n1k | m10_us | us | 61.40 | 77.19 | 70.04 | 55.36 | rel: <= 87.25 (50% over 58.17, +20, recorded 55.36 scaled by host speed 0.95x (group)) | pass |
| n1k | m10_ws_srv_us | us | 4.12 | 2.04 | 3.25 | 1.01 | rel: <= 4.06 (100% over 1.06, +3, recorded 1.01 scaled by host speed 0.95x (group)) | pass |
| n1k | m10_ws_us | us | 71.19 | 86.11 | 83.43 | 62.61 | rel: <= 98.70 (50% over 65.80, +20, recorded 62.61 scaled by host speed 0.95x (group)) | pass |
| n1k | none_srv_us | us | 2.43 | 0.208 | 0.994 | 0.011 | rel: <= 3.01 (100% over 0.0116, +3, recorded 0.011 scaled by host speed 0.95x (group)) | pass |
| n1k | none_us | us | 56.79 | 52.15 | 62.63 | 47.30 | rel: <= 74.56 (50% over 49.71, +20, recorded 47.30 scaled by host speed 0.95x (group)) | pass |
| n1k | zcard | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | c1000_srv_us | us | 6,729 | 164.4 | 672.1 | 158.9 | rel: <= 380.4 (100% over 190.2, +3, recorded 158.9 scaled by host speed 0.84x (group))<br>vs_redis: 0.24x Redis <= 3x | pass<br>pass |
| n1m | c1000_us | us | 7,674 | 954.8 | 1,539 | 858.4 | rel: <= 1,541 (50% over 1,027, +20, recorded 858.4 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 8.04x >= 4.50x (60% of recorded 7.50x) | pass<br>pass |
| n1m | c1000_ws_srv_us | us | 6,858 | 183.7 | 721.0 | 215.7 | rel: <= 516.2 (100% over 258.1, +3, recorded 215.7 scaled by host speed 0.84x (group))<br>vs_redis: 0.25x Redis <= 3x | pass<br>pass |
| n1m | c1000_ws_us | us | 8,489 | 1,715 | 2,308 | 1,548 | rel: <= 2,778 (50% over 1,852, +20, recorded 1,548 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 4.95x >= 3.22x (60% of recorded 5.37x) | pass<br>pass |
| n1m | c10_srv_us | us | 6,426 | 1.99 | 7.87 | 3.18 | rel: <= 7.61 (100% over 3.81, +3, recorded 3.18 scaled by host speed 0.84x (group))<br>vs_redis: 0.25x Redis <= 3x | pass<br>pass |
| n1m | c10_us | us | 6,647 | 65.10 | 66.07 | 66.32 | rel: <= 119.0 (50% over 79.36, +20, recorded 66.32 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 102.11x >= 48.90x (60% of recorded 81.50x) | pass<br>pass |
| n1m | c10_ws_srv_us | us | 6,272 | 2.1 | 7.99 | 3.94 | rel: <= 9.43 (100% over 4.71, +3, recorded 3.94 scaled by host speed 0.84x (group))<br>vs_redis: 0.26x Redis <= 3x | pass<br>pass |
| n1m | c10_ws_us | us | 6,496 | 68.97 | 75.04 | 73.77 | rel: <= 132.4 (50% over 88.27, +20, recorded 73.77 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 94.18x >= 46.62x (60% of recorded 77.70x) | pass<br>pass |
| n1m | c1_srv_us | us | 6,516 | 0.38 | 1.11 | 1.11 | rel: <= 4.32 (100% over 1.32, +3, recorded 1.11 scaled by host speed 0.84x (group)) | pass |
| n1m | c1_us | us | 6,697 | 50.47 | 51.71 | 56.75 | rel: <= 101.9 (50% over 67.91, +20, recorded 56.75 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 132.70x >= 55.26x (60% of recorded 92.10x) | pass<br>pass |
| n1m | c1_ws_srv_us | us | 6,306 | 0.467 | 1.13 | 1.43 | rel: <= 4.72 (100% over 1.72, +3, recorded 1.43 scaled by host speed 0.84x (group)) | pass |
| n1m | c1_ws_us | us | 6,517 | 56.81 | 53.76 | 61.75 | rel: <= 110.8 (50% over 73.90, +20, recorded 61.75 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 114.72x >= 52.69x (60% of recorded 87.81x) | pass<br>pass |
| n1m | m1000_srv_us | us | 5,748 | 171.9 | 558.3 | 242.6 | rel: <= 580.6 (100% over 290.3, +3, recorded 242.6 scaled by host speed 0.84x (group))<br>vs_redis: 0.31x Redis <= 3x | pass<br>pass |
| n1m | m1000_us | us | 6,674 | 990.6 | 1,429 | 943.7 | rel: <= 1,694 (50% over 1,129, +20, recorded 943.7 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 6.74x >= 3.71x (60% of recorded 6.18x) | pass<br>pass |
| n1m | m1000_ws_srv_us | us | 6,155 | 250.2 | 609.1 | 327.5 | rel: <= 783.8 (100% over 391.9, +3, recorded 327.5 scaled by host speed 0.84x (group))<br>vs_redis: 0.41x Redis <= 3x | pass<br>pass |
| n1m | m1000_ws_us | us | 7,872 | 1,864 | 2,246 | 1,640 | rel: <= 2,944 (50% over 1,962, +20, recorded 1,640 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 4.22x >= 2.60x (60% of recorded 4.34x) | pass<br>pass |
| n1m | m10_srv_us | us | 5,407 | 2 | 7.85 | 3.15 | rel: <= 7.53 (100% over 3.77, +3, recorded 3.15 scaled by host speed 0.84x (group))<br>vs_redis: 0.25x Redis <= 3x | pass<br>pass |
| n1m | m10_us | us | 5,596 | 60.42 | 80.57 | 58.31 | rel: <= 104.7 (50% over 69.78, +20, recorded 58.31 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 92.62x >= 47.87x (60% of recorded 79.78x) | pass<br>pass |
| n1m | m10_ws_srv_us | us | 5,535 | 2.61 | 8.39 | 5.7 | rel: <= 13.64 (100% over 6.82, +3, recorded 5.7 scaled by host speed 0.84x (group))<br>vs_redis: 0.31x Redis <= 3x | pass<br>pass |
| n1m | m10_ws_us | us | 5,716 | 69.26 | 88.86 | 83.89 | rel: <= 150.6 (50% over 100.4, +20, recorded 83.89 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 82.54x >= 31.93x (60% of recorded 53.22x) | pass<br>pass |
| n1m | none_srv_us | us | 5,609 | 0.153 | 1.41 | 1.02 | rel: <= 4.22 (100% over 1.22, +3, recorded 1.02 scaled by host speed 0.84x (group)) | pass |
| n1m | none_us | us | 5,771 | 48.30 | 54.17 | 54.67 | rel: <= 98.14 (50% over 65.43, +20, recorded 54.67 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 119.47x >= 51.78x (60% of recorded 86.30x) | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |

## 45-json-embedding-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| flat | bytes_per_doc | B | 118,385 | 13,686 | 27,651 | 13,540 | rel: <= 14,217 (5% over 13,540)<br>ratio: gain over v1.2.2 8.65x >= 5.25x (60% of recorded 8.74x)<br>vs_redis: 0.49x Redis <= 1x | pass<br>pass<br>pass |
| flat | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| flat | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| flat | knn_hits | docs | 10.00 | 10.00 | 10.00 | 10.00 | bound: == 10.00 | pass |
| flat | load_s | s | 4.56 | 4.33 | 4.47 | 4.56 | info | info |
| flat | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| flat | peak_per_doc | B | 118,387 | 13,692 | 27,667 | 13,542 | info | info |
| flat | rss_per_doc | B | 118,966 | 14,256 | 23,563 | 14,103 | info | info |
| hnsw | bytes_per_doc | B | 118,800 | 13,993 | 27,967 | 13,954 | rel: <= 14,652 (5% over 13,954)<br>ratio: gain over v1.2.2 8.49x >= 5.11x (60% of recorded 8.51x)<br>vs_redis: 0.50x Redis <= 1x | pass<br>pass<br>pass |
| hnsw | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| hnsw | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| hnsw | knn_hits | docs | 10.00 | 10.00 | 10.00 | 10.00 | bound: == 10.00 | pass |
| hnsw | load_s | s | 9.5 | 9.05 | 6.15 | 8.36 | info | info |
| hnsw | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| hnsw | peak_per_doc | B | 118,802 | 14,009 | 29,508 | 13,956 | info | info |
| hnsw | rss_per_doc | B | 119,369 | 14,556 | 24,534 | 14,502 | info | info |
| plain | bytes_per_doc | B | 111,657 | 6,994 | 19,779 | 6,993 | rel: <= 7,343 (5% over 6,993)<br>ratio: gain over v1.2.2 15.96x >= 9.58x (60% of recorded 15.97x)<br>vs_redis: 0.35x Redis <= 1x | pass<br>pass<br>pass |
| plain | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| plain | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| plain | load_s | s | 4.45 | 4.2 | 4.28 | 4.28 | info | info |
| plain | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| plain | number_forms_kept |  | 0 | 1 | 0 | 1 | bound: == 1 | pass |
| plain | peak_per_doc | B | 111,657 | 7,000 | 19,791 | 6,993 | info | info |
| plain | rss_per_doc | B | 112,077 | 7,442 | 16,561 | 7,417 | info | info |

## 47-bgsave-collections

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| hash | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| hash | bgsave_s | s | 7.32 | 5.89 | 5.98 | 4.69 | info | info |
| hash | cgroup_growth_mib | MiB | 1,311 | 645.0 | 575.2 | 656.7 | info | info |
| hash | dirty_peak_mib | MiB | 614.1 | 603.0 | 4.52 | 628.1 | info | info |
| hash | dump_mib | MiB | 641.2 | 641.2 | 549.6 | 641.2 | info | info |
| hash | growth_mib | MiB | 641.6 | 2.78 | 558.4 | 2.5 | bound: <= 128.0<br>rel: <= 18.50 (25% over 2.5, +16) | pass<br>pass |
| hash | idle_mib | MiB | 2,223 | 958.3 | 856.6 | 959.0 | rel: <= 1,007 (5% over 959.0) | pass |
| hash | peak_mib | MiB | 2,864 | 961.0 | 1,415 | 961.5 | info | info |
| hash | peak_x_idle | x | 1.29 | 1 | 1.65 | 1 | rel: <= 1.05 (5% over 1) | pass |
| hash | worst_write_ms | ms | 432.9 | 498.3 | 18.40 | 511.1 | rel: <= 766.7 (50% over 511.1, +10)<br>vs_v1_2_2: 1.15x v1.2.2 <= 1.3x | pass<br>pass |
| hash | writes | commands | 629,120 | 549,000 | 470,000 | 495,000 | info | info |
| zset | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| zset | bgsave_s | s | 3.96 | 3.09 | 4.53 | 3.28 | info | info |
| zset | cgroup_growth_mib | MiB | 941.0 | 458.7 | 355.6 | 468.3 | info | info |
| zset | dirty_peak_mib | MiB | 386.3 | 432.6 | 3.95 | 434.2 | info | info |
| zset | dump_mib | MiB | 458.1 | 458.1 | 412.2 | 458.1 | info | info |
| zset | growth_mib | MiB | 460.4 | 16.20 | 337.3 | 11.74 | bound: <= 128.0<br>rel: <= 27.74 (25% over 11.74, +16) | pass<br>pass |
| zset | idle_mib | MiB | 2,004 | 1,161 | 1,234 | 1,426 | rel: <= 1,498 (5% over 1,426) | pass |
| zset | peak_mib | MiB | 2,464 | 1,178 | 1,572 | 1,438 | info | info |
| zset | peak_x_idle | x | 1.23 | 1.01 | 1.27 | 1.01 | rel: <= 1.06 (5% over 1.01) | pass |
| zset | worst_write_ms | ms | 382.2 | 294.8 | 29.27 | 357.6 | rel: <= 536.4 (50% over 357.6, +10)<br>vs_v1_2_2: 0.77x v1.2.2 <= 1.3x | pass<br>pass |
| zset | writes | commands | 229,840 | 297,200 | 381,840 | 330,960 | info | info |

## 48-zset-rank-range

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | zadd_new_srv_us | us | 1.18 | 1.21 | 1.49 | 2.21 | info | info |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcard_after | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcount_srv_us | us | 62.68 | 0.863 | 1.29 | 0.857 | info | info |
| n100k | zcount_us | us | 122.4 | 50.43 | 50.09 | 49.94 | vs_v1_2_2: 0.41x v1.2.2 <= 1x | pass |
| n100k | zincrby_move_srv_us | us | 2.99 | 1.44 | 1.3 | 3.09 | info | info |
| n100k | zrange_deep_srv_us | us | 148.3 | 0.987 | 2.27 | 0.81 | info | info |
| n100k | zrange_deep_us | us | 218.5 | 61.84 | 76.94 | 60.88 | vs_v1_2_2: 0.28x v1.2.2 <= 1x | pass |
| n100k | zrangebyscore_10_srv_us | us | 2.04 | 1.03 | 1.64 | 1.1 | info | info |
| n100k | zrangebyscore_10_us | us | 67.64 | 65.59 | 65.43 | 67.34 | info | info |
| n100k | zrangebyscore_off_srv_us | us | 788.0 | 1.01 | 1.63 | 1.01 | info | info |
| n100k | zrangebyscore_off_us | us | 880.0 | 65.56 | 64.60 | 65.95 | vs_v1_2_2: 0.07x v1.2.2 <= 0.333333x | pass |
| n100k | zrank_srv_us | us | 136.4 | 0.297 | 2.47 | 0.29 | info | info |
| n100k | zrank_us | us | 195.8 | 49.75 | 66.06 | 48.60 | vs_v1_2_2: 0.25x v1.2.2 <= 1x | pass |
| n100k | zrem_srv_us | us | 2.11 | 0.141 | 0.623 | 2.05 | info | info |
| n100k | zrevrank_srv_us | us | 136.0 | 1.78 | 2.18 | 0.12 | info | info |
| n100k | zrevrank_us | us | 195.7 | 71.42 | 66.10 | 50.51 | vs_v1_2_2: 0.37x v1.2.2 <= 1x | pass |
| n1k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1k | zadd_new_srv_us | us | 1.03 | 2.65 | 1.82 | 2.17 | info | info |
| n1k | zcard | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1k | zcard_after | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1k | zcount_srv_us | us | 1.03 | 0.696 | 0.903 | 0.026 | info | info |
| n1k | zcount_us | us | 52.42 | 55.08 | 60.14 | 49.62 | info | info |
| n1k | zincrby_move_srv_us | us | 2.79 | 2.69 | 0.812 | 1.05 | info | info |
| n1k | zrange_deep_srv_us | us | 3.7 | 0.249 | 1.42 | 1.35 | info | info |
| n1k | zrange_deep_us | us | 77.80 | 62.39 | 76.81 | 71.39 | info | info |
| n1k | zrangebyscore_10_srv_us | us | 1.28 | 2.08 | 2.14 | 2.15 | info | info |
| n1k | zrangebyscore_10_us | us | 65.70 | 83.72 | 81.74 | 83.41 | info | info |
| n1k | zrangebyscore_off_srv_us | us | 9.19 | 2.01 | 1.08 | 1.01 | info | info |
| n1k | zrangebyscore_off_us | us | 78.69 | 81.40 | 64.69 | 63.55 | info | info |
| n1k | zrank_srv_us | us | 2.65 | 0.42 | 0.932 | 0.008 | info | info |
| n1k | zrank_us | us | 63.10 | 54.24 | 61.28 | 49.93 | info | info |
| n1k | zrem_srv_us | us | 0.716 | 2.05 | 0.534 | 0.388 | info | info |
| n1k | zrevrank_srv_us | us | 2.46 | 0.107 | 0.473 | 0.007 | info | info |
| n1k | zrevrank_us | us | 61.14 | 54.48 | 50.46 | 51.97 | info | info |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | zadd_new_srv_us | us | 1.7 | 2.65 | 3.57 | 3.51 | info | info |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcard_after | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcount_srv_us | us | 1,090 | 2.21 | 2.68 | 2.18 | info | info |
| n1m | zcount_us | us | 1,161 | 68.56 | 66.61 | 67.40 | vs_v1_2_2: 0.06x v1.2.2 <= 0.333333x | pass |
| n1m | zincrby_move_srv_us | us | 3.43 | 1.8 | 1.72 | 2.82 | info | info |
| n1m | zrange_deep_srv_us | us | 2,514 | 2.01 | 2.49 | 2.02 | info | info |
| n1m | zrange_deep_us | us | 2,625 | 80.12 | 77.41 | 78.54 | vs_v1_2_2: 0.03x v1.2.2 <= 0.142857x | pass |
| n1m | zrangebyscore_10_srv_us | us | 2.02 | 2.38 | 2.98 | 2.96 | info | info |
| n1m | zrangebyscore_10_us | us | 65.62 | 81.72 | 81.98 | 82.85 | info | info |
| n1m | zrangebyscore_off_srv_us | us | 11,087 | 2.16 | 2.94 | 2.57 | info | info |
| n1m | zrangebyscore_off_us | us | 11,307 | 84.11 | 81.56 | 82.43 | vs_v1_2_2: 0.01x v1.2.2 <= 0.025x | pass |
| n1m | zrank_srv_us | us | 1,868 | 1.92 | 2.34 | 1.69 | info | info |
| n1m | zrank_us | us | 1,961 | 68.79 | 66.02 | 67.05 | vs_v1_2_2: 0.04x v1.2.2 <= 0.142857x | pass |
| n1m | zrem_srv_us | us | 1.01 | 1.62 | 0.732 | 0.958 | info | info |
| n1m | zrevrank_srv_us | us | 1,970 | 1.28 | 1.86 | 1.24 | info | info |
| n1m | zrevrank_us | us | 2,063 | 68.31 | 65.49 | 66.17 | vs_v1_2_2: 0.03x v1.2.2 <= 0.142857x | pass |

## 52-small-lists-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| load-batch | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| load-batch | push_s | s | 1.6 | 1.67 | 1.62 | 2.21 | info | info |
| load-batch | rss_per_element | B | 64.51 | 13.55 | 14.36 | 13.51 | rel: <= 14.86 (10% over 13.51, +1)<br>vs_redis: 0.94x Redis <= 1.5x<br>vs_v1_2_2: 0.21x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load-batch | usage_one | B | 3,144 | 3,974 | 3,641 | 3,974 | info | info |
| load-batch | used_per_element | B | 48.40 | 13.25 | 13.85 | 13.25 | rel: <= 14.25 (5% over 13.25, +1)<br>vs_redis: 0.96x Redis <= 1.3x<br>vs_v1_2_2: 0.27x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| load | push_s | s | 5 | 4.76 | 5.08 | 8.7 | info | info |
| load | rss_per_element | B | 76.15 | 14.07 | 14.37 | 14.07 | rel: <= 15.48 (10% over 14.07, +1)<br>vs_redis: 0.98x Redis <= 1.5x<br>vs_v1_2_2: 0.18x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load | usage_one | B | 3,144 | 4,134 | 3,641 | 4,134 | info | info |
| load | used_per_element | B | 59.70 | 13.78 | 13.85 | 13.78 | rel: <= 14.78 (5% over 13.78, +1)<br>vs_redis: 1.00x Redis <= 1.3x<br>vs_v1_2_2: 0.23x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size32 | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| size32 | push_s | s | 1.81 | 1.68 | 1.75 | 1.98 | info | info |
| size32 | rss_per_element | B | 80.50 | 35.62 | 35.57 | 35.63 | rel: <= 39.20 (10% over 35.63, +1)<br>vs_redis: 1.00x Redis <= 1.5x<br>vs_v1_2_2: 0.44x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size32 | usage_one | B | 9,744 | 10,566 | 10,376 | 10,566 | info | info |
| size32 | used_per_element | B | 64.40 | 35.22 | 34.76 | 35.22 | rel: <= 36.98 (5% over 35.22, +1)<br>vs_redis: 1.01x Redis <= 1.3x<br>vs_v1_2_2: 0.55x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size64 | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| size64 | push_s | s | 2.08 | 1.9 | 2.07 | 2.59 | info | info |
| size64 | rss_per_element | B | 112.5 | 69.66 | 70.62 | 69.63 | rel: <= 76.59 (10% over 69.63, +1)<br>vs_redis: 0.99x Redis <= 1.5x<br>vs_v1_2_2: 0.62x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size64 | usage_one | B | 19,344 | 20,198 | 20,323 | 20,198 | info | info |
| size64 | used_per_element | B | 96.40 | 67.33 | 69.03 | 67.33 | rel: <= 70.70 (5% over 67.33, +1)<br>vs_redis: 0.98x Redis <= 1.3x<br>vs_v1_2_2: 0.70x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| timeline | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| timeline | push_s | s | 50.54 | 44.64 | 53.60 | 46.84 | info | info |
| timeline | rss_per_element | B | 96.60 | 16.69 | 14.34 | 16.72 | rel: <= 18.40 (10% over 16.72, +1)<br>vs_redis: 1.16x Redis <= 1.4x<br>vs_v1_2_2: 0.17x v1.2.2 <= 0.5x | pass<br>pass<br>pass |
| timeline | usage_one | B | 3,144 | 4,134 | 3,641 | 4,134 | info | info |
| timeline | used_per_element | B | 64.40 | 13.79 | 13.87 | 13.79 | rel: <= 14.79 (5% over 13.79, +1)<br>vs_redis: 0.99x Redis <= 1.3x<br>vs_v1_2_2: 0.21x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| tiny | list_len | elements | 30.00 | 30.00 | 30.00 | 30.00 | bound: == 30.00 | pass |
| tiny | push_s | s | 0.462 | 0.495 | 0.454 | 0.832 | info | info |
| tiny | rss_per_element | B | 71.33 | 18.19 | 15.06 | 18.19 | info | info |
| tiny | usage_one | B | 444.0 | 518.0 | 401.0 | 518.0 | info | info |
| tiny | used_per_element | B | 53.03 | 17.31 | 14.79 | 17.30 | rel: <= 18.30 (5% over 17.30, +1)<br>vs_redis: 1.17x Redis <= 1.3x<br>vs_v1_2_2: 0.33x v1.2.2 <= 0.8x | pass<br>pass<br>pass |

## 53-large-string-writes

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| s64m | append_1k_srv_us | us | 38,379 | 0.552 | 1.28 | 1.09 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | append_1k_strlen | bytes | 67,142,656 | 73,255,936 | 73,255,936 | 73,255,936 | bound: == 73,255,936 | pass |
| s64m | append_1k_us | us | 38,621 | 50.08 | 61.37 | 56.95 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 0.82x Redis <= 2x | pass<br>pass |
| s64m | append_3b_srv_us | us | 38,397 | 0.0115 | 0.376 | 0.048 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | append_3b_strlen | bytes | 67,108,963 | 67,126,873 | 67,126,873 | 67,126,873 | bound: == 67,126,873 | pass |
| s64m | append_3b_us | us | 38,630 | 49.09 | 51.20 | 48.98 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 0.96x Redis <= 2x | pass<br>pass |
| s64m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| s64m | bitfield_get_srv_us | us | 76,964 | 0.0555 | 0.391 | 0.759 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | bitfield_get_us | us | 77,235 | 53.24 | 52.13 | 56.01 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.02x Redis <= 2x | pass<br>pass |
| s64m | setbit_change_srv_us | us | 77,256 | 1 | 0.322 | 1.77 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setbit_change_us | us | 77,511 | 52.68 | 51.22 | 55.04 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.03x Redis <= 2x | pass<br>pass |
| s64m | setbit_noop_srv_us | us | 38,774 | 0.307 | 0.289 | 0.206 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setbit_noop_us | us | 39,040 | 57.48 | 49.71 | 51.28 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.16x Redis <= 2x | pass<br>pass |
| s64m | setrange_gap_srv_us | us | 77,622 | 0.586 | 1.6 | 0.677 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setrange_gap_strlen | bytes | 67,142,755 | 73,273,945 | 73,273,945 | 73,273,945 | bound: == 73,273,945 | pass |
| s64m | setrange_gap_us | us | 77,873 | 51.28 | 58.39 | 54.55 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 0.88x Redis <= 2x | pass<br>pass |
| s64m | setrange_grow_srv_us | us | 78,069 | 0.0275 | 0.766 | 2.01 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setrange_grow_strlen | bytes | 67,108,963 | 67,126,873 | 67,126,873 | 67,126,873 | bound: == 67,126,873 | pass |
| s64m | setrange_grow_us | us | 78,337 | 51.20 | 58.36 | 69.51 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 0.88x Redis <= 2x | pass<br>pass |

## 55-idle-connection-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio-idle | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| tokio-idle | open_s | s | 5.46 | 0.349 | 0.238 | 4.47 | info | info |
| tokio-idle | rss_per_conn | B | 23,493 | 12,130 | 2,026 | 11,913 | rel: <= 13,105 (10% over 11,913, +1024) | pass |
| tokio-idle | used_per_conn | B | 27,080 | 11,630 | 2,800 | 11,408 | rel: <= 11,978 (5% over 11,408, +256)<br>ratio: gain over v1.2.2 2.33x >= 1.42x (60% of recorded 2.37x) | pass<br>pass |
| tokio-ping | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| tokio-ping | open_s | s | 4.53 | 0.474 | 0.342 | 5.63 | info | info |
| tokio-ping | rss_per_conn | B | 23,493 | 12,163 | 5,274 | 11,945 | rel: <= 13,140 (10% over 11,945, +1024) | pass |
| tokio-ping | used_per_conn | B | 27,080 | 11,638 | 2,800 | 11,416 | rel: <= 11,986 (5% over 11,416, +256)<br>ratio: gain over v1.2.2 2.33x >= 1.42x (60% of recorded 2.37x) | pass<br>pass |
| uring-idle | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| uring-idle | open_s | s | 0.278 | 0.223 | 0.242 | 0.267 | info | info |
| uring-idle | rss_per_conn | B | 19,410 | 12,975 | 2,026 | 12,549 | rel: <= 13,804 (10% over 12,549, +1024) | pass |
| uring-idle | used_per_conn | B | 170,616 | 12,646 | 2,800 | 12,223 | rel: <= 12,834 (5% over 12,223, +256)<br>ratio: gain over v1.2.2 13.49x >= 8.38x (60% of recorded 13.96x) | pass<br>pass |
| uring-ping | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| uring-ping | open_s | s | 0.49 | 0.321 | 1.41 | 0.342 | info | info |
| uring-ping | rss_per_conn | B | 19,447 | 13,008 | 5,004 | 12,581 | rel: <= 13,839 (10% over 12,581, +1024) | pass |
| uring-ping | used_per_conn | B | 170,616 | 12,654 | 2,799 | 12,231 | rel: <= 12,843 (5% over 12,231, +256)<br>ratio: gain over v1.2.2 13.48x >= 8.37x (60% of recorded 13.95x) | pass<br>pass |

## 57-xinfo-stream-nodes

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| per-node | radix_tree_keys | keys | - | 100,000 | - | 100,000 | bound: == 100,000 | pass |
| per-node | xadd_alone_avg_ms | ms | - | 0.042 | - | 0.034 | info | info |
| per-node | xadd_alone_max_ms | ms | - | 0.095 | - | 0.071 | info | info |
| per-node | xadd_alone_p99_ms | ms | - | 0.063 | - | 0.055 | info | info |
| per-node | xadd_beside_avg_ms | ms | - | 0.046 | - | 0.046 | info | info |
| per-node | xadd_beside_max_ms | ms | - | 0.127 | - | 0.599 | info | info |
| per-node | xadd_beside_p99_ms | ms | - | 0.079 | - | 0.071 | info | info |
| per-node | xinfo_avg_ms | ms | - | 0.113 | - | 0.111 | info | info |
| per-node | xinfo_beside_avg_ms | ms | - | 0.103 | - | 0.0989 | info | info |
| per-node | xinfo_beside_calls | calls | - | 2,912 | - | 3,060 | bound: >= 5 | pass |
| per-node | xinfo_p99_ms | ms | - | 0.144 | - | 0.133 | info | info |
| per-node | xinfo_srv_us | us | - | 7.62 | - | 7.14 | rel: <= 27.17 (100% over 7.17, +20, recorded 7.14 scaled by host speed 1.00x (host)) | pass |
| s1m | radix_tree_keys | keys | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| s1m | xadd_alone_avg_ms | ms | 0.038 | 0.029 | 0.036 | 0.037 | info | info |
| s1m | xadd_alone_max_ms | ms | 0.095 | 0.255 | 0.143 | 0.391 | info | info |
| s1m | xadd_alone_p99_ms | ms | 0.055 | 0.047 | 0.055 | 0.063 | info | info |
| s1m | xadd_beside_avg_ms | ms | 6.48 | 0.041 | 0.039 | 0.04 | info | info |
| s1m | xadd_beside_max_ms | ms | 33.05 | 0.503 | 0.151 | 0.495 | info | info |
| s1m | xadd_beside_p99_ms | ms | 29.82 | 0.079 | 0.063 | 0.063 | vs_v1_2_2: 0.00x v1.2.2 <= 0.2x | pass |
| s1m | xinfo_avg_ms | ms | 29.46 | 0.0845 | 0.0827 | 0.107 | vs_v1_2_2: 0.00x v1.2.2 <= 0.1x<br>vs_redis: 1.02x Redis <= 3x | pass<br>pass |
| s1m | xinfo_beside_avg_ms | ms | 29.80 | 0.0973 | 0.0932 | 0.105 | info | info |
| s1m | xinfo_beside_calls | calls | 443.0 | 3,010 | 3,040 | 2,758 | bound: >= 5 | pass |
| s1m | xinfo_p99_ms | ms | 29.80 | 0.107 | 0.0981 | 0.132 | info | info |
| s1m | xinfo_srv_us | us | 29,184 | 3.17 | 2.71 | 6.17 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>rel: <= 26.16 (100% over 6.16, +20, recorded 6.17 scaled by host speed 1.00x (group)) | pass<br>pass |

## 58-rss-per-key

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| 10k-4k | rss_mb | MiB | 53.47 | 56.93 | 59.07 | 56.54 | vs_redis: 0.96x Redis <= 1.1x | pass |
| 10k-4k | rss_over_used | x | 1.28 | 1.34 | 1.16 | 1.33 | rel: <= 1.39 (5% over 1.33) | pass |
| 10k-4k | used_mb | MiB | 41.75 | 42.60 | 50.74 | 42.59 | info | info |
| 10k-mixed-conns | rss_mb | MiB | 135.3 | 84.72 | 113.0 | 84.77 | vs_redis: 0.75x Redis <= 1.1x | pass |
| 10k-mixed-conns | rss_over_used | x | 1.96 | 1.22 | 1.53 | 1.22 | rel: <= 1.28 (5% over 1.22) | pass |
| 10k-mixed-conns | used_mb | MiB | 68.90 | 69.61 | 73.95 | 69.56 | info | info |
| 10k-mixed | rss_mb | MiB | 80.53 | 83.50 | 83.00 | 83.23 | vs_redis: 1.01x Redis <= 1.1x | pass |
| 10k-mixed | rss_over_used | x | 1.18 | 1.21 | 1.12 | 1.2 | rel: <= 1.26 (5% over 1.2) | pass |
| 10k-mixed | used_mb | MiB | 68.54 | 69.18 | 73.91 | 69.17 | info | info |
| 200k-4k | rss_mb | MiB | 820.6 | 838.5 | 1,019 | 838.5 | vs_redis: 0.82x Redis <= 1.1x | pass |
| 200k-4k | rss_over_used | x | 1.02 | 1.02 | 1.02 | 1.02 | rel: <= 1.07 (5% over 1.02) | pass |
| 200k-4k | used_mb | MiB | 807.0 | 823.8 | 998.5 | 823.8 | info | info |
| 50k-4k | rss_mb | MiB | 214.6 | 221.0 | 260.7 | 220.9 | vs_redis: 0.85x Redis <= 1.1x | pass |
| 50k-4k | rss_over_used | x | 1.06 | 1.07 | 1.04 | 1.07 | rel: <= 1.12 (5% over 1.07) | pass |
| 50k-4k | used_mb | MiB | 202.8 | 207.0 | 250.2 | 207.0 | info | info |
| full-10k-4k | rss_mb | MiB | 89.27 | 59.29 | 59.12 | 60.17 | vs_redis: 1.00x Redis <= 1.1x | pass |
| full-10k-4k | rss_over_used | x | 2.14 | 1.39 | 1.17 | 1.41 | rel: <= 1.48 (5% over 1.41)<br>ratio: gain over v1.2.2 1.54x >= 0.91x (60% of recorded 1.51x) | pass<br>pass |
| full-10k-4k | used_mb | MiB | 41.78 | 42.63 | 50.74 | 42.62 | info | info |
| full-10k-mixed-conns | rss_mb | MiB | 330.1 | 88.91 | 116.6 | 89.14 | vs_redis: 0.76x Redis <= 1.1x | pass |
| full-10k-mixed-conns | rss_over_used | x | 4.79 | 1.28 | 1.58 | 1.28 | rel: <= 1.35 (5% over 1.28)<br>ratio: gain over v1.2.2 3.75x >= 2.26x (60% of recorded 3.76x) | pass<br>pass |
| full-10k-mixed-conns | used_mb | MiB | 68.92 | 69.64 | 73.95 | 69.59 | info | info |
| full-10k-mixed | rss_mb | MiB | 112.1 | 86.04 | 82.96 | 86.38 | vs_redis: 1.04x Redis <= 1.1x | pass |
| full-10k-mixed | rss_over_used | x | 1.63 | 1.24 | 1.12 | 1.25 | rel: <= 1.31 (5% over 1.25)<br>ratio: gain over v1.2.2 1.31x >= 0.80x (60% of recorded 1.33x) | pass<br>pass |
| full-10k-mixed | used_mb | MiB | 68.56 | 69.21 | 73.91 | 69.21 | info | info |
| full-200k-4k | rss_mb | MiB | 1,106 | 841.4 | 1,019 | 842.1 | vs_redis: 0.83x Redis <= 1.1x | pass |
| full-200k-4k | rss_over_used | x | 1.37 | 1.02 | 1.02 | 1.02 | rel: <= 1.07 (5% over 1.02)<br>ratio: gain over v1.2.2 1.34x >= 0.80x (60% of recorded 1.34x) | pass<br>pass |
| full-200k-4k | used_mb | MiB | 807.0 | 823.8 | 998.5 | 823.8 | info | info |
| full-50k-4k | rss_mb | MiB | 302.1 | 224.3 | 260.7 | 224.8 | vs_redis: 0.86x Redis <= 1.1x | pass |
| full-50k-4k | rss_over_used | x | 1.49 | 1.08 | 1.04 | 1.09 | rel: <= 1.14 (5% over 1.09)<br>ratio: gain over v1.2.2 1.38x >= 0.83x (60% of recorded 1.38x) | pass<br>pass |
| full-50k-4k | used_mb | MiB | 202.8 | 207.0 | 250.2 | 207.0 | info | info |
| full-idle | rss_mb | MiB | 36.60 | 18.11 | 8.6 | 18.50 | rel: <= 20.50 (10% over 18.50, +2) | pass |
| full-idle | used_mb | MiB | 1.45 | 1.42 | 0.775 | 1.41 | info | info |
| idle | rss_mb | MiB | 12.47 | 15.07 | 8.67 | 15.28 | rel: <= 17.28 (10% over 15.28, +2) | pass |
| idle | used_mb | MiB | 1.42 | 1.39 | 0.775 | 1.38 | info | info |

## 59-zremrangebylex

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | empty_srv_us | us | 948.7 | 3.82 | 0.94 | 1.5 | info | info |
| n100k | empty_us | us | 1,048 | 72.56 | 49.78 | 50.73 | vs_v1_2_2: 0.07x v1.2.2 <= 0.25x<br>vs_redis: 1.46x Redis <= 2x | pass<br>pass |
| n100k | remove10_srv_us | us | 903.5 | 10.55 | 3.77 | 7.33 | info | info |
| n100k | remove10_us | us | 974.5 | 80.72 | 54.94 | 60.06 | vs_v1_2_2: 0.08x v1.2.2 <= 0.25x<br>vs_redis: 1.47x Redis <= 2x | pass<br>pass |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcard_after | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n10k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n10k | empty_srv_us | us | 89.63 | 3.11 | 0.668 | 2.97 | info | info |
| n10k | empty_us | us | 150.8 | 71.44 | 49.82 | 69.70 | info | info |
| n10k | remove10_srv_us | us | 105.1 | 8.49 | 2.49 | 8.27 | info | info |
| n10k | remove10_us | us | 189.9 | 77.95 | 57.71 | 78.06 | info | info |
| n10k | zcard | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | zcard_after | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | empty_srv_us | us | 15,388 | 4.28 | 1.59 | 4.05 | info | info |
| n1m | empty_us | us | 15,618 | 72.47 | 52.85 | 69.93 | vs_v1_2_2: 0.00x v1.2.2 <= 0.0166667x<br>vs_redis: 1.37x Redis <= 2x | pass<br>pass |
| n1m | remove10_srv_us | us | 14,908 | 11.41 | 5.38 | 9.26 | info | info |
| n1m | remove10_us | us | 15,089 | 81.70 | 73.61 | 78.29 | vs_v1_2_2: 0.01x v1.2.2 <= 0.0166667x<br>vs_redis: 1.11x Redis <= 2x | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcard_after | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |

## 60-instruction-counts

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| access | access_overhead_pct_GET_100_p16 | % | - | 2.3 | - | 2.43 | bound: <= 3 | pass |
| access | access_overhead_pct_GET_1K_p16 | % | - | 2.03 | - | 1.89 | bound: <= 3 | pass |
| access | access_overhead_pct_HGET | % | - | 1.92 | - | 1.93 | bound: <= 3 | pass |
| access | access_overhead_pct_INCR | % | - | 1.78 | - | 1.75 | bound: <= 3 | pass |
| access | access_overhead_pct_LPOP | % | - | 1.56 | - | 1.65 | bound: <= 3 | pass |
| access | access_overhead_pct_LPUSH | % | - | 1.48 | - | 1.68 | bound: <= 3 | pass |
| access | access_overhead_pct_MGET16 | % | - | 0.748 | - | 0.62 | bound: <= 3 | pass |
| access | access_overhead_pct_SET_100_p16 | % | - | 1.83 | - | 1.88 | bound: <= 3 | pass |
| access | access_overhead_pct_SET_1K_p16 | % | - | 1.79 | - | 1.9 | bound: <= 3 | pass |
| access | ir_GET_100_p16_no | instr | - | 2,870 | - | 2,883 | rel: <= 2,969 (3% over 2,883) | pass |
| access | ir_GET_100_p16_yes | instr | - | 2,936 | - | 2,953 | rel: <= 3,042 (3% over 2,953) | pass |
| access | ir_GET_1K_p16_no | instr | - | 3,496 | - | 3,438 | rel: <= 3,610 (5% over 3,438) | pass |
| access | ir_GET_1K_p16_yes | instr | - | 3,567 | - | 3,503 | rel: <= 3,678 (5% over 3,503) | pass |
| access | ir_HGET_no | instr | - | 3,850 | - | 3,843 | rel: <= 3,958 (3% over 3,843) | pass |
| access | ir_HGET_yes | instr | - | 3,924 | - | 3,917 | rel: <= 4,035 (3% over 3,917) | pass |
| access | ir_INCR_no | instr | - | 4,102 | - | 4,055 | rel: <= 4,177 (3% over 4,055) | pass |
| access | ir_INCR_yes | instr | - | 4,175 | - | 4,126 | rel: <= 4,250 (3% over 4,126) | pass |
| access | ir_LPOP_no | instr | - | 4,368 | - | 4,308 | rel: <= 4,437 (3% over 4,308) | pass |
| access | ir_LPOP_yes | instr | - | 4,436 | - | 4,379 | rel: <= 4,510 (3% over 4,379) | pass |
| access | ir_LPUSH_no | instr | - | 4,383 | - | 4,342 | rel: <= 4,472 (3% over 4,342) | pass |
| access | ir_LPUSH_yes | instr | - | 4,448 | - | 4,415 | rel: <= 4,547 (3% over 4,415) | pass |
| access | ir_MGET16_no | instr | - | 19,252 | - | 20,487 | rel: <= 21,102 (3% over 20,487) | pass |
| access | ir_MGET16_yes | instr | - | 19,396 | - | 20,614 | rel: <= 21,232 (3% over 20,614) | pass |
| access | ir_SET_100_p16_no | instr | - | 3,560 | - | 3,564 | rel: <= 3,671 (3% over 3,564) | pass |
| access | ir_SET_100_p16_yes | instr | - | 3,625 | - | 3,631 | rel: <= 3,740 (3% over 3,631) | pass |
| access | ir_SET_1K_p16_no | instr | - | 3,793 | - | 3,739 | rel: <= 3,926 (5% over 3,739) | pass |
| access | ir_SET_1K_p16_yes | instr | - | 3,861 | - | 3,810 | rel: <= 4,000 (5% over 3,810) | pass |
| core | ir_DEL | instr | 4,037 | 3,989 | - | 3,953 | rel: <= 4,072 (3% over 3,953) | pass |
| core | ir_GET_100 | instr | 2,926 | 2,869 | - | 2,888 | rel: <= 2,975 (3% over 2,888) | pass |
| core | ir_GET_1K | instr | 3,479 | 3,497 | - | 3,436 | rel: <= 3,608 (5% over 3,436) | pass |
| core | ir_INCR | instr | 4,102 | 4,103 | - | 4,057 | rel: <= 4,179 (3% over 4,057) | pass |
| core | ir_LPOP | instr | 4,307 | 4,024 | - | 4,151 | rel: <= 4,276 (3% over 4,151) | pass |
| core | ir_LPUSH | instr | 4,130 | 3,981 | - | 4,027 | rel: <= 4,148 (3% over 4,027) | pass |
| core | ir_RPUSH | instr | 4,882 | 4,770 | - | 4,805 | rel: <= 4,949 (3% over 4,805) | pass |
| core | ir_SET_100 | instr | 3,641 | 3,562 | - | 3,564 | rel: <= 3,671 (3% over 3,564) | pass |
| core | ir_SET_1K | instr | 4,564 | 3,798 | - | 3,741 | rel: <= 3,928 (5% over 3,741) | pass |
| hashes | ir_HDEL_HSET_H10 | instr | 10,466 | 8,829 | - | 8,775 | rel: <= 9,038 (3% over 8,775) | pass |
| hashes | ir_HDEL_HSET_H100000 | instr | 10,278 | 9,137 | - | 9,079 | rel: <= 9,351 (3% over 9,079) | pass |
| hashes | ir_HDEL_HSET_H128 | instr | 12,812 | 9,376 | - | 9,321 | rel: <= 9,601 (3% over 9,321) | pass |
| hashes | ir_HGETALL_H10 | instr | 11,612 | 6,979 | - | 6,978 | rel: <= 7,187 (3% over 6,978) | pass |
| hashes | ir_HGETALL_H100000 | instr | 75,392,344 | 29,017,003 | - | 28,912,940 | rel: <= 29,780,328 (3% over 28,912,940) | pass |
| hashes | ir_HGETALL_H128 | instr | 100,892 | 43,629 | - | 43,610 | rel: <= 44,918 (3% over 43,610) | pass |
| hashes | ir_HGET_HIT_H10 | instr | 3,777 | 3,334 | - | 3,422 | rel: <= 3,525 (3% over 3,422) | pass |
| hashes | ir_HGET_HIT_H100000 | instr | 3,787 | 3,430 | - | 3,523 | rel: <= 3,629 (3% over 3,523) | pass |
| hashes | ir_HGET_HIT_H128 | instr | 3,780 | 3,396 | - | 3,491 | rel: <= 3,596 (3% over 3,491) | pass |
| hashes | ir_HINCRBY_H10 | instr | 5,819 | 5,211 | - | 5,288 | rel: <= 5,447 (3% over 5,288) | pass |
| hashes | ir_HINCRBY_H100000 | instr | 5,818 | 5,216 | - | 5,295 | rel: <= 5,454 (3% over 5,295) | pass |
| hashes | ir_HINCRBY_H128 | instr | 5,820 | 5,429 | - | 5,504 | rel: <= 5,669 (3% over 5,504) | pass |
| hashes | ir_HMGET_H10 | instr | 7,403 | 5,759 | - | 6,126 | rel: <= 6,310 (3% over 6,126) | pass |
| hashes | ir_HMGET_H100000 | instr | 7,411 | 6,094 | - | 6,462 | rel: <= 6,656 (3% over 6,462) | pass |
| hashes | ir_HMGET_H128 | instr | 7,403 | 6,072 | - | 6,443 | rel: <= 6,636 (3% over 6,443) | pass |
| hashes | ir_HSET_H10 | instr | 5,150 | 3,833 | - | 3,855 | rel: <= 3,971 (3% over 3,855) | pass |
| hashes | ir_HSET_H100000 | instr | 5,154 | 4,000 | - | 4,027 | rel: <= 4,148 (3% over 4,027) | pass |
| hashes | ir_HSET_H128 | instr | 5,151 | 3,894 | - | 3,923 | rel: <= 4,041 (3% over 3,923) | pass |
| search | ir_aggregate_filter_knn_ttl0 | instr | - | 6,253,097 | - | 6,239,214 | rel: <= 6,301,606 (1% over 6,239,214) | pass |
| search | ir_aggregate_filter_knn_ttl1 | instr | - | 10,851,823 | - | 10,842,915 | rel: <= 10,951,344 (1% over 10,842,915) | pass |
| search | ir_aggregate_knn_ttl0 | instr | - | 18,186,118 | - | 18,226,077 | rel: <= 18,408,338 (1% over 18,226,077) | pass |
| search | ir_aggregate_knn_ttl1 | instr | - | 21,645,456 | - | 21,699,569 | rel: <= 21,916,565 (1% over 21,699,569) | pass |
| search | ir_search_filter_knn_ttl0 | instr | - | 312,497 | - | 354,857 | rel: <= 358,406 (1% over 354,857) | pass |
| search | ir_search_filter_knn_ttl1 | instr | - | 4,641,234 | - | 4,712,555 | rel: <= 4,759,681 (1% over 4,712,555) | pass |
| search | ir_search_knn_ttl0 | instr | - | 510,056 | - | 561,935 | rel: <= 567,554 (1% over 561,935) | pass |
| search | ir_search_knn_ttl1 | instr | - | 516,811 | - | 566,432 | rel: <= 572,096 (1% over 566,432) | pass |
| search | ir_search_tag_ttl0 | instr | - | 99,098 | - | 182,344 | rel: <= 184,167 (1% over 182,344) | pass |
| search | ir_search_tag_ttl1 | instr | - | 4,436,667 | - | 4,517,048 | rel: <= 4,562,218 (1% over 4,517,048) | pass |
| sets | ir_SADD_I512 | instr | - | 3,703 | - | 3,725 | rel: <= 3,837 (3% over 3,725) | pass |
| sets | ir_SADD_S100000 | instr | - | 3,802 | - | 3,826 | rel: <= 3,941 (3% over 3,826) | pass |
| sets | ir_SADD_S128 | instr | - | 3,732 | - | 3,761 | rel: <= 3,874 (3% over 3,761) | pass |
| sets | ir_SINTERSTORE_S100000 | instr | - | 730,037 | - | 806,507 | rel: <= 830,702 (3% over 806,507) | pass |
| sets | ir_SISMEMBER_HIT_I512 | instr | - | 3,457 | - | 3,491 | rel: <= 3,596 (3% over 3,491) | pass |
| sets | ir_SISMEMBER_HIT_S100000 | instr | - | 3,560 | - | 3,595 | rel: <= 3,703 (3% over 3,595) | pass |
| sets | ir_SISMEMBER_HIT_S128 | instr | - | 3,497 | - | 3,534 | rel: <= 3,640 (3% over 3,534) | pass |
| sets | ir_SMEMBERS_S100000 | instr | - | 10,381,875 | - | 15,825,287 | rel: <= 16,300,046 (3% over 15,825,287) | pass |
| sets | ir_SMISMEMBER_I512 | instr | - | 5,912 | - | 6,066 | rel: <= 6,248 (3% over 6,066) | pass |
| sets | ir_SMISMEMBER_S100000 | instr | - | 6,180 | - | 6,342 | rel: <= 6,532 (3% over 6,342) | pass |
| sets | ir_SMISMEMBER_S128 | instr | - | 6,057 | - | 6,220 | rel: <= 6,407 (3% over 6,220) | pass |
| sets | ir_SPOP_SADD_I512 | instr | - | 8,538 | - | 8,492 | rel: <= 8,747 (3% over 8,492) | pass |
| sets | ir_SPOP_SADD_S100000 | instr | - | 8,769 | - | 8,722 | rel: <= 8,984 (3% over 8,722) | pass |
| sets | ir_SPOP_SADD_S128 | instr | - | 9,652 | - | 9,622 | rel: <= 9,911 (3% over 9,622) | pass |
| sets | ir_SREM_SADD_I512 | instr | - | 8,393 | - | 8,330 | rel: <= 8,580 (3% over 8,330) | pass |
| sets | ir_SREM_SADD_S100000 | instr | - | 8,666 | - | 8,605 | rel: <= 8,863 (3% over 8,605) | pass |
| sets | ir_SREM_SADD_S128 | instr | - | 9,579 | - | 9,524 | rel: <= 9,810 (3% over 9,524) | pass |
| sets | ir_SUNIONSTORE_S100000 | instr | - | 39,389,825 | - | 49,851,912 | rel: <= 51,347,469 (3% over 49,851,912) | pass |
| stream | ir_SET_100 | instr | 3,643 | 3,558 | - | 3,563 | rel: <= 3,670 (3% over 3,563) | pass |
| stream | ir_SET_100_AOF | instr | 6,849 | 6,862 | - | 7,000 | rel: <= 7,210 (3% over 7,000) | pass |
| stream | ir_SET_100_BACKLOG | instr | 7,166 | 4,628 | - | 4,610 | rel: <= 4,748 (3% over 4,610) | pass |
| stream | ir_SET_100_REPLICA | instr | 8,289 | 5,055 | - | 5,020 | rel: <= 5,171 (3% over 5,020) | pass |
| tags | ir_EVALSHA_ALONE | instr | 19,446 | 17,753 | - | 17,620 | rel: <= 18,149 (3% over 17,620) | pass |
| tags | ir_EVALSHA_TAG | instr | 20,700 | 16,746 | - | 16,420 | rel: <= 16,913 (3% over 16,420) | pass |
| tags | ir_GET_100 | instr | 3,076 | 2,844 | - | 2,825 | rel: <= 2,910 (3% over 2,825) | pass |
| tags | ir_GET_TAG | instr | 3,232 | 3,125 | - | 3,108 | rel: <= 3,201 (3% over 3,108) | pass |
| tags | ir_MGET10 | instr | 13,257 | 12,203 | - | 12,895 | rel: <= 13,282 (3% over 12,895) | pass |
| tags | ir_MULTI_2SET | instr | 19,938 | 20,714 | - | 20,337 | rel: <= 20,947 (3% over 20,337) | pass |
| tags | ir_SET_100 | instr | 3,915 | 3,623 | - | 3,649 | rel: <= 3,758 (3% over 3,649) | pass |
| tags | ir_SET_TAG | instr | 4,138 | 4,041 | - | 3,971 | rel: <= 4,090 (3% over 3,971) | pass |
| zsets | ir_GEOSEARCH_Z100000 | instr | 175,830 | 186,724 | - | 184,049 | rel: <= 193,251 (5% over 184,049) | pass |
| zsets | ir_GEOSEARCH_Z128 | instr | 60,991 | 73,608 | - | 73,401 | rel: <= 75,603 (3% over 73,401) | pass |
| zsets | ir_ZADD_EXISTING_Z100000 | instr | 7,858 | 7,293 | - | 7,277 | rel: <= 7,641 (5% over 7,277) | pass |
| zsets | ir_ZADD_EXISTING_Z128 | instr | 7,162 | 7,121 | - | 7,158 | rel: <= 7,373 (3% over 7,158) | pass |
| zsets | ir_ZADD_ZREMRANGEBYRANK_Z100000 | instr | 2,849,494 | 12,995 | - | 13,097 | rel: <= 13,752 (5% over 13,097) | pass |
| zsets | ir_ZADD_ZREMRANGEBYRANK_Z128 | instr | 16,116 | 12,220 | - | 12,262 | rel: <= 12,630 (3% over 12,262) | pass |
| zsets | ir_ZCOUNT_Z100000 | instr | 162,143 | 5,548 | - | 5,597 | rel: <= 5,877 (5% over 5,597) | pass |
| zsets | ir_ZCOUNT_Z128 | instr | 6,460 | 5,408 | - | 5,451 | rel: <= 5,615 (3% over 5,451) | pass |
| zsets | ir_ZINCRBY_Z100000 | instr | 7,392 | 6,185 | - | 6,188 | rel: <= 6,497 (5% over 6,188) | pass |
| zsets | ir_ZINCRBY_Z128 | instr | 6,816 | 5,898 | - | 5,917 | rel: <= 6,095 (3% over 5,917) | pass |
| zsets | ir_ZLEXCOUNT_EQ_Z100000 | instr | 22,618,548 | 8,554 | - | 8,641 | rel: <= 9,073 (5% over 8,641) | pass |
| zsets | ir_ZLEXCOUNT_EQ_Z128 | instr | 35,347 | 6,504 | - | 6,562 | rel: <= 6,759 (3% over 6,562) | pass |
| zsets | ir_ZPOPMIN_ZADD_Z100000 | instr | 11,909 | 11,691 | - | 11,638 | rel: <= 12,220 (5% over 11,638) | pass |
| zsets | ir_ZPOPMIN_ZADD_Z128 | instr | 11,453 | 11,674 | - | 11,695 | rel: <= 12,046 (3% over 11,695) | pass |
| zsets | ir_ZRANGEBYLEX_EQ_Z100000 | instr | 8,295,227 | 9,821 | - | 10,583 | rel: <= 11,112 (5% over 10,583) | pass |
| zsets | ir_ZRANGEBYLEX_EQ_Z128 | instr | 24,357 | 8,606 | - | 9,195 | rel: <= 9,471 (3% over 9,195) | pass |
| zsets | ir_ZRANGEBYSCORE_OFFSET_Z100000 | instr | 11,347,115 | 8,107 | - | 8,858 | rel: <= 9,301 (5% over 8,858) | pass |
| zsets | ir_ZRANGEBYSCORE_OFFSET_Z128 | instr | 26,294 | 7,771 | - | 8,501 | rel: <= 8,756 (3% over 8,501) | pass |
| zsets | ir_ZRANGEBYSCORE_Z100000 | instr | 12,975 | 8,252 | - | 8,853 | rel: <= 9,296 (5% over 8,853) | pass |
| zsets | ir_ZRANGEBYSCORE_Z128 | instr | 11,488 | 8,016 | - | 8,663 | rel: <= 8,923 (3% over 8,663) | pass |
| zsets | ir_ZRANGE_0_9_Z100000 | instr | 8,647 | 6,084 | - | 6,757 | rel: <= 7,095 (5% over 6,757) | pass |
| zsets | ir_ZRANGE_0_9_Z128 | instr | 8,677 | 6,297 | - | 6,995 | rel: <= 7,205 (3% over 6,995) | pass |
| zsets | ir_ZRANGE_DEEP_Z100000 | instr | 1,042,729 | 6,778 | - | 7,424 | rel: <= 7,795 (5% over 7,424) | pass |
| zsets | ir_ZRANGE_DEEP_Z128 | instr | 9,695 | 6,427 | - | 7,061 | rel: <= 7,273 (3% over 7,061) | pass |
| zsets | ir_ZRANK_Z100000 | instr | 831,638 | 4,008 | - | 4,027 | rel: <= 4,228 (5% over 4,027) | pass |
| zsets | ir_ZRANK_Z128 | instr | 4,978 | 3,325 | - | 3,403 | rel: <= 3,505 (3% over 3,403) | pass |
| zsets | ir_ZREVRANK_Z100000 | instr | 910,534 | 4,174 | - | 3,988 | rel: <= 4,187 (5% over 3,988) | pass |
| zsets | ir_ZREVRANK_Z128 | instr | 4,954 | 3,298 | - | 3,306 | rel: <= 3,405 (3% over 3,306) | pass |
| zsets | ir_ZSCORE_Z100000 | instr | 4,046 | 3,958 | - | 4,026 | rel: <= 4,227 (5% over 4,026) | pass |
| zsets | ir_ZSCORE_Z128 | instr | 4,013 | 3,950 | - | 4,021 | rel: <= 4,142 (3% over 4,021) | pass |

## 61-eviction-soak

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| allkeys-lfu | evicted | keys | - | 33,292,197 | - | 34,554,346 | bound: >= 1 | pass |
| allkeys-lfu | fruitless_logs | lines | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom_other | replies | - | 0 | - | 0 | bound: <= 0 | pass |
| allkeys-lfu | oom_per_million | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom_queues_behind | replies | - | 0 | - | 0 | info | info |
| allkeys-lfu | peak_over_held | bytes | - | 5,106 | - | 243,311 | info | info |
| allkeys-lfu | writes | writes | - | 53,727,999 | - | 54,797,888 | bound: >= 1,000,000 | pass |
| allkeys-lru | evicted | keys | - | 33,443,637 | - | 33,642,602 | bound: >= 1 | pass |
| allkeys-lru | fruitless_logs | lines | - | 0 | - | 0 | info | info |
| allkeys-lru | oom | replies | - | 204.0 | - | 0 | info | info |
| allkeys-lru | oom_other | replies | - | 0 | - | 0 | bound: <= 0 | pass |
| allkeys-lru | oom_per_million | replies | - | 3.61 | - | 0 | info | info |
| allkeys-lru | oom_queues_behind | replies | - | 204.0 | - | 0 | info | info |
| allkeys-lru | peak_over_held | bytes | - | 5,388 | - | 180,913 | info | info |
| allkeys-lru | writes | writes | - | 56,495,508 | - | 57,285,571 | bound: >= 1,000,000 | pass |

## 62-probabilistic-types

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| one-key | cf_add_per_s | cmds/s | - | 930,878 | 932,487 | 834,185 | rel: >= 747,692 (10% under 830,769, recorded 834,185 scaled by host speed 1.00x (host))<br>vs_redis: 1.00x Redis <= 1.15x | pass<br>pass |
| one-key | cf_exists_per_s | cmds/s | - | 1,225,661 | 1,068,395 | 1,208,834 | rel: >= 1,083,495 (10% under 1,203,884, recorded 1,208,834 scaled by host speed 1.00x (host))<br>vs_redis: 0.87x Redis <= 1.05x | pass<br>pass |
| one-key | cms_incrby_per_s | cmds/s | - | 1,038,087 | 1,039,161 | 1,032,857 | rel: >= 925,765 (10% under 1,028,628, recorded 1,032,857 scaled by host speed 1.00x (host))<br>vs_redis: 1.00x Redis <= 1.1x | pass<br>pass |
| one-key | cms_query_per_s | cmds/s | - | 1,147,279 | 1,057,215 | 1,086,164 | rel: >= 973,545 (10% under 1,081,717, recorded 1,086,164 scaled by host speed 1.00x (host))<br>vs_redis: 0.92x Redis <= 1.15x | pass<br>pass |
| one-key | tdigest_add_per_s | cmds/s | - | 1,056,559 | 1,073,670 | 1,030,879 | rel: >= 923,991 (10% under 1,026,657, recorded 1,030,879 scaled by host speed 1.00x (host))<br>vs_redis: 1.02x Redis <= 1.2x | pass<br>pass |
| one-key | tdigest_quantile_per_s | cmds/s | - | 1,030,128 | 974,612 | 1,034,635 | rel: >= 927,358 (10% under 1,030,398, recorded 1,034,635 scaled by host speed 1.00x (host))<br>vs_redis: 0.95x Redis <= 1.1x | pass<br>pass |
| one-key | topk_add_per_s | cmds/s | - | 853,414 | 1,040,973 | 854,046 | rel: >= 765,494 (10% under 850,549, recorded 854,046 scaled by host speed 1.00x (host))<br>vs_redis: 1.22x Redis <= 1.5x | pass<br>pass |
| one-key | topk_query_per_s | cmds/s | - | 1,097,897 | 1,081,136 | 1,124,135 | rel: >= 1,007,578 (10% under 1,119,531, recorded 1,124,135 scaled by host speed 1.00x (host))<br>vs_redis: 0.98x Redis <= 1.2x | pass<br>pass |

## Not run this time

`04-long-commands/tokio/dbsize`, `04-long-commands/tokio/del_cmd_ms`, `04-long-commands/tokio/del_probes_stalled`, `04-long-commands/tokio/del_reply`, `04-long-commands/tokio/del_worst_ping_max_ms`, `04-long-commands/tokio/del_worst_ping_ms`, `04-long-commands/tokio/keys_cmd_ms`, `04-long-commands/tokio/keys_probes_stalled`, `04-long-commands/tokio/keys_reply`, `04-long-commands/tokio/keys_worst_ping_max_ms`, `04-long-commands/tokio/keys_worst_ping_ms`, `04-long-commands/tokio/scan_cmd_ms`, `04-long-commands/tokio/scan_probes_stalled`, `04-long-commands/tokio/scan_reply`, `04-long-commands/tokio/scan_worst_ping_max_ms`, `04-long-commands/tokio/scan_worst_ping_ms`, `04-long-commands/uring/dbsize`, `04-long-commands/uring/del_cmd_ms`, `04-long-commands/uring/del_least_worst_ping_ms`, `04-long-commands/uring/del_probes_stalled`, `04-long-commands/uring/del_reply`, `04-long-commands/uring/del_worst_ping_max_ms`, `04-long-commands/uring/del_worst_ping_ms`, `04-long-commands/uring/keys_cmd_ms`, `04-long-commands/uring/keys_least_worst_ping_ms`, `04-long-commands/uring/keys_probes_stalled`, `04-long-commands/uring/keys_reply`, `04-long-commands/uring/keys_worst_ping_max_ms`, `04-long-commands/uring/keys_worst_ping_ms`, `04-long-commands/uring/scan_cmd_ms`, `04-long-commands/uring/scan_least_worst_ping_ms`, `04-long-commands/uring/scan_probes_stalled`, `04-long-commands/uring/scan_reply`, `04-long-commands/uring/scan_worst_ping_max_ms`, `04-long-commands/uring/scan_worst_ping_ms`, `04-long-commands/uring1/dbsize`, `04-long-commands/uring1/del_cmd_ms`, `04-long-commands/uring1/del_get_over_10ms`, `04-long-commands/uring1/del_get_p999_ms`, `04-long-commands/uring1/del_get_worst_ms`, `04-long-commands/uring1/del_multi_cmd_ms`, `04-long-commands/uring1/del_multi_get_over_10ms`, `04-long-commands/uring1/del_multi_get_p999_ms`, `04-long-commands/uring1/del_multi_get_worst_ms`, `04-long-commands/uring1/del_multi_probes_stalled`, `04-long-commands/uring1/del_multi_reply`, `04-long-commands/uring1/del_multi_set_over_10ms`, `04-long-commands/uring1/del_multi_set_p999_ms`, `04-long-commands/uring1/del_multi_set_worst_ms`, `04-long-commands/uring1/del_multi_worst_ping_max_ms`, `04-long-commands/uring1/del_multi_worst_ping_ms`, `04-long-commands/uring1/del_probes_stalled`, `04-long-commands/uring1/del_reply`, `04-long-commands/uring1/del_set_over_10ms`, `04-long-commands/uring1/del_set_p999_ms`, `04-long-commands/uring1/del_set_worst_ms`, `04-long-commands/uring1/del_worst_ping_max_ms`, `04-long-commands/uring1/del_worst_ping_ms`, `04-long-commands/uring1/hgetall_cmd_ms`, `04-long-commands/uring1/hgetall_get_over_10ms`, `04-long-commands/uring1/hgetall_get_p999_ms`, `04-long-commands/uring1/hgetall_get_worst_ms`, `04-long-commands/uring1/hgetall_probes_stalled`, `04-long-commands/uring1/hgetall_reply`, `04-long-commands/uring1/hgetall_set_over_10ms`, `04-long-commands/uring1/hgetall_set_p999_ms`, `04-long-commands/uring1/hgetall_set_worst_ms`, `04-long-commands/uring1/hgetall_worst_ping_max_ms`, `04-long-commands/uring1/hgetall_worst_ping_ms`, `04-long-commands/uring1/keys_cmd_ms`, `04-long-commands/uring1/keys_get_over_10ms`, `04-long-commands/uring1/keys_get_p999_ms`, `04-long-commands/uring1/keys_get_worst_ms`, `04-long-commands/uring1/keys_probes_stalled`, `04-long-commands/uring1/keys_reply`, `04-long-commands/uring1/keys_set_over_10ms`, `04-long-commands/uring1/keys_set_p999_ms`, `04-long-commands/uring1/keys_set_worst_ms`, `04-long-commands/uring1/keys_worst_ping_max_ms`, `04-long-commands/uring1/keys_worst_ping_ms`, `04-long-commands/uring1/scan_cmd_ms`, `04-long-commands/uring1/scan_get_over_10ms`, `04-long-commands/uring1/scan_get_p999_ms`, `04-long-commands/uring1/scan_get_worst_ms`, `04-long-commands/uring1/scan_probes_stalled`, `04-long-commands/uring1/scan_reply`, `04-long-commands/uring1/scan_set_over_10ms`, `04-long-commands/uring1/scan_set_p999_ms`, `04-long-commands/uring1/scan_set_worst_ms`, `04-long-commands/uring1/scan_worst_ping_max_ms`, `04-long-commands/uring1/scan_worst_ping_ms`, `18-mastodon-feed-fanout/default/bytes_per_member`, `18-mastodon-feed-fanout/default/feeds`, `18-mastodon-feed-fanout/default/ops_c200`, `18-mastodon-feed-fanout/default/ops_c500`, `18-mastodon-feed-fanout/default/ops_paced`, `18-mastodon-feed-fanout/default/p99_ms_c200`, `18-mastodon-feed-fanout/default/p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_c200`, `18-mastodon-feed-fanout/default/read_p50_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_paced`, `18-mastodon-feed-fanout/default/read_p99_ms_c200`, `18-mastodon-feed-fanout/default/read_p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p99_ms_paced`, `18-mastodon-feed-fanout/default/used_memory_mib`, `19-hash-memory/plain/bytes_per_field_10`, `19-hash-memory/plain/bytes_per_field_100`, `19-hash-memory/plain/bytes_per_field_1000`, `19-hash-memory/plain/bytes_per_field_100000`, `19-hash-memory/plain/bytes_per_field_3000000`, `19-hash-memory/plain/bytes_per_field_3211264`, `19-hash-memory/plain/bytes_per_field_3211265`, `19-hash-memory/plain/encoding_10`, `19-hash-memory/plain/encoding_100`, `19-hash-memory/plain/encoding_1000`, `19-hash-memory/plain/encoding_100000`, `19-hash-memory/plain/encoding_3000000`, `19-hash-memory/plain/encoding_3211264`, `19-hash-memory/plain/encoding_3211265`, `19-hash-memory/plain/load_100000_s`, `19-hash-memory/plain/load_1000_s`, `19-hash-memory/plain/load_100_s`, `19-hash-memory/plain/load_10_s`, `19-hash-memory/plain/load_3000000_s`, `19-hash-memory/plain/load_3211264_s`, `19-hash-memory/plain/load_3211265_s`, `19-hash-memory/small-table/encoding_small_table`, `19-hash-memory/small-table/load_small_table_s`, `19-hash-memory/small-table/memory_usage_small_table`, `19-hash-memory/small-table/rss_per_key_small_table`, `19-hash-memory/small-table/used_per_key_small_table`, `19-hash-memory/ttl/bytes_per_field_10`, `19-hash-memory/ttl/bytes_per_field_100`, `19-hash-memory/ttl/bytes_per_field_1000`, `19-hash-memory/ttl/bytes_per_field_100000`, `19-hash-memory/ttl/bytes_per_field_3000000`, `19-hash-memory/ttl/bytes_per_field_3211264`, `19-hash-memory/ttl/bytes_per_field_3211265`, `19-hash-memory/ttl/encoding_10`, `19-hash-memory/ttl/encoding_100`, `19-hash-memory/ttl/encoding_1000`, `19-hash-memory/ttl/encoding_100000`, `19-hash-memory/ttl/encoding_3000000`, `19-hash-memory/ttl/encoding_3211264`, `19-hash-memory/ttl/encoding_3211265`, `19-hash-memory/ttl/load_100000_s`, `19-hash-memory/ttl/load_1000_s`, `19-hash-memory/ttl/load_100_s`, `19-hash-memory/ttl/load_10_s`, `19-hash-memory/ttl/load_3000000_s`, `19-hash-memory/ttl/load_3211264_s`, `19-hash-memory/ttl/load_3211265_s`, `20-envoy-ratelimit/default/keys_without_ttl`, `20-envoy-ratelimit/default/ops_c200`, `20-envoy-ratelimit/default/ops_c500`, `20-envoy-ratelimit/default/p99_ms_c200`, `20-envoy-ratelimit/default/p99_ms_c500`, `31-zset-memory/float/bytes_per_member_10`, `31-zset-memory/float/bytes_per_member_100`, `31-zset-memory/float/bytes_per_member_1000`, `31-zset-memory/float/bytes_per_member_100000`, `31-zset-memory/float/bytes_per_member_128`, `31-zset-memory/float/bytes_per_member_129`, `31-zset-memory/float/bytes_per_member_3000000`, `31-zset-memory/float/encoding_10`, `31-zset-memory/float/encoding_100`, `31-zset-memory/float/encoding_1000`, `31-zset-memory/float/encoding_100000`, `31-zset-memory/float/encoding_128`, `31-zset-memory/float/encoding_129`, `31-zset-memory/float/encoding_3000000`, `31-zset-memory/float/load_100000_s`, `31-zset-memory/float/load_1000_s`, `31-zset-memory/float/load_100_s`, `31-zset-memory/float/load_10_s`, `31-zset-memory/float/load_128_s`, `31-zset-memory/float/load_129_s`, `31-zset-memory/float/load_3000000_s`, `31-zset-memory/int/bytes_per_member_10`, `31-zset-memory/int/bytes_per_member_100`, `31-zset-memory/int/bytes_per_member_1000`, `31-zset-memory/int/bytes_per_member_100000`, `31-zset-memory/int/bytes_per_member_128`, `31-zset-memory/int/bytes_per_member_129`, `31-zset-memory/int/bytes_per_member_3000000`, `31-zset-memory/int/encoding_10`, `31-zset-memory/int/encoding_100`, `31-zset-memory/int/encoding_1000`, `31-zset-memory/int/encoding_100000`, `31-zset-memory/int/encoding_128`, `31-zset-memory/int/encoding_129`, `31-zset-memory/int/encoding_3000000`, `31-zset-memory/int/load_100000_s`, `31-zset-memory/int/load_1000_s`, `31-zset-memory/int/load_100_s`, `31-zset-memory/int/load_10_s`, `31-zset-memory/int/load_128_s`, `31-zset-memory/int/load_129_s`, `31-zset-memory/int/load_3000000_s`, `34-kong-ratelimit/default/eval_plain_keys_without_ttl`, `34-kong-ratelimit/default/eval_plain_ops_c200`, `34-kong-ratelimit/default/eval_plain_ops_c500`, `34-kong-ratelimit/default/eval_plain_p99_ms_c200`, `34-kong-ratelimit/default/eval_plain_p99_ms_c500`, `34-kong-ratelimit/default/eval_tag_keys_without_ttl`, `34-kong-ratelimit/default/eval_tag_ops_c200`, `34-kong-ratelimit/default/eval_tag_ops_c500`, `34-kong-ratelimit/default/eval_tag_p99_ms_c200`, `34-kong-ratelimit/default/eval_tag_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_plain_ops_c200`, `34-kong-ratelimit/default/evalsha_plain_ops_c500`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_tag_ops_c200`, `34-kong-ratelimit/default/evalsha_tag_ops_c500`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c500`, `34-kong-ratelimit/serial/eval_plain_keys_without_ttl`, `34-kong-ratelimit/serial/eval_plain_ops_c200`, `34-kong-ratelimit/serial/eval_plain_ops_c500`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c200`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c500`, `34-kong-ratelimit/serial/eval_tag_keys_without_ttl`, `34-kong-ratelimit/serial/eval_tag_ops_c200`, `34-kong-ratelimit/serial/eval_tag_ops_c500`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c200`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_plain_ops_c200`, `34-kong-ratelimit/serial/evalsha_plain_ops_c500`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_tag_ops_c200`, `34-kong-ratelimit/serial/evalsha_tag_ops_c500`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c500`, `36-litellm-ratelimit/default/keys_without_ttl`, `36-litellm-ratelimit/default/parallel_key_team_ops_c200`, `36-litellm-ratelimit/default/parallel_key_team_ops_c500`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/request_mix_ops_c200`, `36-litellm-ratelimit/default/request_mix_ops_c500`, `36-litellm-ratelimit/default/request_mix_p99_ms_c200`, `36-litellm-ratelimit/default/request_mix_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_ops_c200`, `36-litellm-ratelimit/default/rpm_key_ops_c500`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_team_ops_c200`, `36-litellm-ratelimit/default/rpm_key_team_ops_c500`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/tpm_key_team_ops_c200`, `36-litellm-ratelimit/default/tpm_key_team_ops_c500`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c500`, `38-centrifuge-history/default/list_add_many_per_s`, `38-centrifuge-history/default/list_add_one_per_s`, `38-centrifuge-history/default/list_read_many_per_s`, `38-centrifuge-history/default/list_read_one_per_s`, `38-centrifuge-history/default/stream_add_many_per_s`, `38-centrifuge-history/default/stream_add_one_per_s`, `38-centrifuge-history/default/xrange_many_per_s`, `38-centrifuge-history/default/xrange_one_per_s`, `38-centrifuge-history/default/xrevrange_many_per_s`, `38-centrifuge-history/default/xrevrange_one_per_s`, `38-centrifuge-history/threads4/list_add_many_per_s`, `38-centrifuge-history/threads4/list_add_one_per_s`, `38-centrifuge-history/threads4/list_read_many_per_s`, `38-centrifuge-history/threads4/list_read_one_per_s`, `38-centrifuge-history/threads4/stream_add_many_per_s`, `38-centrifuge-history/threads4/stream_add_one_per_s`, `38-centrifuge-history/threads4/xrange_many_per_s`, `38-centrifuge-history/threads4/xrange_one_per_s`, `38-centrifuge-history/threads4/xrevrange_many_per_s`, `38-centrifuge-history/threads4/xrevrange_one_per_s`, `39-bgsave-strings/mixed/bgsave_ok`, `39-bgsave-strings/mixed/bgsave_s`, `39-bgsave-strings/mixed/fits_1_5gib`, `39-bgsave-strings/mixed/idle_mib`, `39-bgsave-strings/mixed/peak_mib`, `39-bgsave-strings/mixed/peak_x_idle`, `39-bgsave-strings/mixed/writes`, `39-bgsave-strings/small64/bgsave_ok`, `39-bgsave-strings/small64/bgsave_s`, `39-bgsave-strings/small64/fits_1_5gib`, `39-bgsave-strings/small64/idle_mib`, `39-bgsave-strings/small64/peak_mib`, `39-bgsave-strings/small64/peak_x_idle`, `39-bgsave-strings/small64/writes`, `40-wp-object-cache/d2048/bytes_per_key`, `40-wp-object-cache/d2048/get_p50_ms`, `40-wp-object-cache/d2048/get_p99_ms`, `40-wp-object-cache/d2048/get_rps`, `40-wp-object-cache/d2048/keys`, `40-wp-object-cache/d2048/rss_mib`, `40-wp-object-cache/d2048/set_p50_ms`, `40-wp-object-cache/d2048/set_p99_ms`, `40-wp-object-cache/d2048/set_rps`, `40-wp-object-cache/d2048/used_memory_mib`, `40-wp-object-cache/d512/bytes_per_key`, `40-wp-object-cache/d512/get_p50_ms`, `40-wp-object-cache/d512/get_p99_ms`, `40-wp-object-cache/d512/get_rps`, `40-wp-object-cache/d512/keys`, `40-wp-object-cache/d512/rss_mib`, `40-wp-object-cache/d512/set_p50_ms`, `40-wp-object-cache/d512/set_p99_ms`, `40-wp-object-cache/d512/set_rps`, `40-wp-object-cache/d512/used_memory_mib`, `41-ft-hnsw-vs-redis/d384/build_docs_per_s`, `41-ft-hnsw-vs-redis/d384/narrow_default_qps`, `41-ft-hnsw-vs-redis/d384/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_default_qps`, `41-ft-hnsw-vs-redis/d384/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef100_qps`, `41-ft-hnsw-vs-redis/d384/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef200_qps`, `41-ft-hnsw-vs-redis/d384/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef50_qps`, `41-ft-hnsw-vs-redis/d384/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d384/peak_rss_mib`, `41-ft-hnsw-vs-redis/d384/wide_default_qps`, `41-ft-hnsw-vs-redis/d384/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/build_docs_per_s`, `41-ft-hnsw-vs-redis/d64/knn_max_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/knn_p99_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/narrow_default_qps`, `41-ft-hnsw-vs-redis/d64/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_default_qps`, `41-ft-hnsw-vs-redis/d64/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef100_qps`, `41-ft-hnsw-vs-redis/d64/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef200_qps`, `41-ft-hnsw-vs-redis/d64/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef50_qps`, `41-ft-hnsw-vs-redis/d64/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/peak_rss_mib`, `41-ft-hnsw-vs-redis/d64/wide_default_qps`, `41-ft-hnsw-vs-redis/d64/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef50_recall_at_10`, `42-alone-scripts-mix/default/appwrite_ops_c200`, `42-alone-scripts-mix/default/appwrite_ops_c500`, `42-alone-scripts-mix/default/appwrite_p50_ms_c200`, `42-alone-scripts-mix/default/appwrite_p50_ms_c500`, `42-alone-scripts-mix/default/appwrite_p999_ms_c200`, `42-alone-scripts-mix/default/appwrite_p999_ms_c500`, `42-alone-scripts-mix/default/appwrite_p99_ms_c200`, `42-alone-scripts-mix/default/appwrite_p99_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_ops_c200`, `42-alone-scripts-mix/default/appwrite_tag_ops_c500`, `42-alone-scripts-mix/default/appwrite_tag_p50_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p50_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_p999_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p999_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_p99_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p99_ms_c500`, `42-alone-scripts-mix/default/cad_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/cad_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/cad_ops_c200`, `42-alone-scripts-mix/default/cad_ops_c500`, `42-alone-scripts-mix/default/cad_p50_ms_c200`, `42-alone-scripts-mix/default/cad_p50_ms_c500`, `42-alone-scripts-mix/default/cad_p999_ms_c200`, `42-alone-scripts-mix/default/cad_p999_ms_c500`, `42-alone-scripts-mix/default/cad_p99_ms_c200`, `42-alone-scripts-mix/default/cad_p99_ms_c500`, `42-alone-scripts-mix/default/cad_tag_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/cad_tag_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/cad_tag_ops_c200`, `42-alone-scripts-mix/default/cad_tag_ops_c500`, `42-alone-scripts-mix/default/cad_tag_p50_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p50_ms_c500`, `42-alone-scripts-mix/default/cad_tag_p999_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p999_ms_c500`, `42-alone-scripts-mix/default/cad_tag_p99_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/nextcloud_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_ops_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_ops_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p50_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p50_ms_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p999_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p999_ms_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p99_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_ops_c200`, `42-alone-scripts-mix/default/nextcloud_ops_c500`, `42-alone-scripts-mix/default/nextcloud_p50_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p50_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p999_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p999_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p99_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p99_over_noscript_c200`, `42-alone-scripts-mix/default/nextcloud_p99_over_noscript_c500`, `42-alone-scripts-mix/default/superset_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/superset_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/superset_ops_c200`, `42-alone-scripts-mix/default/superset_ops_c500`, `42-alone-scripts-mix/default/superset_p50_ms_c200`, `42-alone-scripts-mix/default/superset_p50_ms_c500`, `42-alone-scripts-mix/default/superset_p999_ms_c200`, `42-alone-scripts-mix/default/superset_p999_ms_c500`, `42-alone-scripts-mix/default/superset_p99_ms_c200`, `42-alone-scripts-mix/default/superset_p99_ms_c500`, `43-slab-churn/b100-c10/load_rss_mib`, `43-slab-churn/b100-c10/load_used_mib`, `43-slab-churn/b100-c10/peak_rss_mib`, `43-slab-churn/b100-c10/peak_vs_off`, `43-slab-churn/b100-c10/peak_x_load`, `43-slab-churn/b100-c10/peak_x_load_off`, `43-slab-churn/b100-c10/settled_rss_mib`, `43-slab-churn/b100-c10/settled_used_mib`, `43-slab-churn/b100-c10/settled_x_load`, `43-slab-churn/b100-c20/load_rss_mib`, `43-slab-churn/b100-c20/load_used_mib`, `43-slab-churn/b100-c20/peak_rss_mib`, `43-slab-churn/b100-c20/peak_vs_off`, `43-slab-churn/b100-c20/peak_x_load`, `43-slab-churn/b100-c20/peak_x_load_off`, `43-slab-churn/b100-c20/settled_rss_mib`, `43-slab-churn/b100-c20/settled_used_mib`, `43-slab-churn/b100-c20/settled_x_load`, `43-slab-churn/kb1-c10/load_rss_mib`, `43-slab-churn/kb1-c10/load_used_mib`, `43-slab-churn/kb1-c10/peak_rss_mib`, `43-slab-churn/kb1-c10/peak_vs_off`, `43-slab-churn/kb1-c10/peak_x_load`, `43-slab-churn/kb1-c10/peak_x_load_off`, `43-slab-churn/kb1-c10/settled_rss_mib`, `43-slab-churn/kb1-c10/settled_used_mib`, `43-slab-churn/kb1-c10/settled_x_load`, `43-slab-churn/kb1-c20/load_rss_mib`, `43-slab-churn/kb1-c20/load_used_mib`, `43-slab-churn/kb1-c20/peak_rss_mib`, `43-slab-churn/kb1-c20/peak_vs_off`, `43-slab-churn/kb1-c20/peak_x_load`, `43-slab-churn/kb1-c20/peak_x_load_off`, `43-slab-churn/kb1-c20/settled_rss_mib`, `43-slab-churn/kb1-c20/settled_used_mib`, `43-slab-churn/kb1-c20/settled_x_load`, `43-slab-churn/mixed-c10/load_rss_mib`, `43-slab-churn/mixed-c10/load_used_mib`, `43-slab-churn/mixed-c10/peak_rss_mib`, `43-slab-churn/mixed-c10/peak_x_load`, `43-slab-churn/mixed-c10/settled_rss_mib`, `43-slab-churn/mixed-c10/settled_used_mib`, `43-slab-churn/mixed-c10/settled_x_load`, `43-slab-churn/mixed-c20/load_rss_mib`, `43-slab-churn/mixed-c20/load_used_mib`, `43-slab-churn/mixed-c20/peak_rss_mib`, `43-slab-churn/mixed-c20/peak_x_load`, `43-slab-churn/mixed-c20/settled_rss_mib`, `43-slab-churn/mixed-c20/settled_used_mib`, `43-slab-churn/mixed-c20/settled_x_load`, `43-slab-churn/pass-latency/get_ops_per_s_pass`, `43-slab-churn/pass-latency/get_p999_ms`, `43-slab-churn/pass-latency/get_p99_excess_ms`, `43-slab-churn/pass-latency/get_p99_idle_ms`, `43-slab-churn/pass-latency/get_p99_ms`, `43-slab-churn/pass-latency/get_p99_pass_over_idle`, `43-slab-churn/pass-latency/pass_s`, `43-slab-churn/pass-latency/set_ops_per_s_pass`, `43-slab-churn/pass-latency/set_p999_ms`, `43-slab-churn/pass-latency/set_p99_excess_ms`, `43-slab-churn/pass-latency/set_p99_idle_ms`, `43-slab-churn/pass-latency/set_p99_ms`, `43-slab-churn/pass-latency/set_p99_pass_over_idle`, `43-slab-churn/snapshot/bgsave_rss_mib`, `43-slab-churn/snapshot/final_rss_mib`, `43-slab-churn/snapshot/final_used_mib`, `43-slab-churn/snapshot/final_x_used`, `43-slab-churn/snapshot/load_rss_mib`, `43-slab-churn/snapshot/peak_rss_mib`, `43-slab-churn/snapshot/rewrite_rss_mib`, `44-vector-sets-hnsw/cohere768_100k/bytes_per_vector`, `44-vector-sets-hnsw/cohere768_100k/graph_ready_s`, `44-vector-sets-hnsw/cohere768_100k/recall_at_10`, `44-vector-sets-hnsw/cohere768_100k/vadd_per_s`, `44-vector-sets-hnsw/cohere768_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/cohere768_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/cohere768_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/cohere768_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/cohere768_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/cohere768_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/cohere768_100k/vsim_qps_c1`, `44-vector-sets-hnsw/cohere768_100k/vsim_qps_c50`, `44-vector-sets-hnsw/cohere768_100k/vsim_qps_c8`, `44-vector-sets-hnsw/cohere768_100k_noquant/bytes_per_vector`, `44-vector-sets-hnsw/cohere768_100k_noquant/graph_ready_s`, `44-vector-sets-hnsw/cohere768_100k_noquant/recall_at_10`, `44-vector-sets-hnsw/cohere768_100k_noquant/vadd_per_s`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p50_ms_c1`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p50_ms_c50`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p50_ms_c8`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p99_ms_c1`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p99_ms_c50`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p99_ms_c8`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_qps_c1`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_qps_c50`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_qps_c8`, `44-vector-sets-hnsw/glove100_100k/bytes_per_vector`, `44-vector-sets-hnsw/glove100_100k/graph_ready_s`, `44-vector-sets-hnsw/glove100_100k/recall_at_10`, `44-vector-sets-hnsw/glove100_100k/vadd_per_s`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k/recall_at_10`, `44-vector-sets-hnsw/sift128_100k/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k_default/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k_default/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k_default/recall_at_10`, `44-vector-sets-hnsw/sift128_100k_default/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k_noquant/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k_noquant/recall_at_10`, `44-vector-sets-hnsw/sift128_100k_noquant/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_10k/bytes_per_vector`, `44-vector-sets-hnsw/sift128_10k/graph_ready_s`, `44-vector-sets-hnsw/sift128_10k/recall_at_10`, `44-vector-sets-hnsw/sift128_10k/vadd_per_s`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_1m/bytes_per_vector`, `44-vector-sets-hnsw/sift128_1m/graph_ready_s`, `44-vector-sets-hnsw/sift128_1m/recall_at_10`, `44-vector-sets-hnsw/sift128_1m/vadd_per_s`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c8`, `46-values-near-slab-limits/near-2k/cpu_step_2016_2028`, `46-values-near-slab-limits/near-2k/cpu_us_1900`, `46-values-near-slab-limits/near-2k/cpu_us_2000`, `46-values-near-slab-limits/near-2k/cpu_us_2016`, `46-values-near-slab-limits/near-2k/cpu_us_2028`, `46-values-near-slab-limits/near-2k/cpu_us_2100`, `46-values-near-slab-limits/near-2k/cpu_us_2200`, `46-values-near-slab-limits/near-2k/rss_b_1900`, `46-values-near-slab-limits/near-2k/rss_b_2000`, `46-values-near-slab-limits/near-2k/rss_b_2016`, `46-values-near-slab-limits/near-2k/rss_b_2028`, `46-values-near-slab-limits/near-2k/rss_b_2100`, `46-values-near-slab-limits/near-2k/rss_b_2200`, `46-values-near-slab-limits/near-2k/set_kops_1900`, `46-values-near-slab-limits/near-2k/set_kops_2000`, `46-values-near-slab-limits/near-2k/set_kops_2016`, `46-values-near-slab-limits/near-2k/set_kops_2028`, `46-values-near-slab-limits/near-2k/set_kops_2100`, `46-values-near-slab-limits/near-2k/set_kops_2200`, `46-values-near-slab-limits/near-2k/step_2016_2028`, `46-values-near-slab-limits/near-2k/used_b_1900`, `46-values-near-slab-limits/near-2k/used_b_2000`, `46-values-near-slab-limits/near-2k/used_b_2016`, `46-values-near-slab-limits/near-2k/used_b_2028`, `46-values-near-slab-limits/near-2k/used_b_2100`, `46-values-near-slab-limits/near-2k/used_b_2200`, `46-values-near-slab-limits/near-2k/worst_overhead_pct`, `46-values-near-slab-limits/near-4k/cpu_step_4048_4056`, `46-values-near-slab-limits/near-4k/cpu_step_4064_4072`, `46-values-near-slab-limits/near-4k/cpu_step_4088_4100`, `46-values-near-slab-limits/near-4k/cpu_us_3500`, `46-values-near-slab-limits/near-4k/cpu_us_3600`, `46-values-near-slab-limits/near-4k/cpu_us_3700`, `46-values-near-slab-limits/near-4k/cpu_us_3800`, `46-values-near-slab-limits/near-4k/cpu_us_3900`, `46-values-near-slab-limits/near-4k/cpu_us_4000`, `46-values-near-slab-limits/near-4k/cpu_us_4048`, `46-values-near-slab-limits/near-4k/cpu_us_4056`, `46-values-near-slab-limits/near-4k/cpu_us_4064`, `46-values-near-slab-limits/near-4k/cpu_us_4072`, `46-values-near-slab-limits/near-4k/cpu_us_4088`, `46-values-near-slab-limits/near-4k/cpu_us_4100`, `46-values-near-slab-limits/near-4k/cpu_us_4200`, `46-values-near-slab-limits/near-4k/cpu_us_4300`, `46-values-near-slab-limits/near-4k/cpu_us_4400`, `46-values-near-slab-limits/near-4k/cpu_us_4500`, `46-values-near-slab-limits/near-4k/rss_b_3500`, `46-values-near-slab-limits/near-4k/rss_b_3600`, `46-values-near-slab-limits/near-4k/rss_b_3700`, `46-values-near-slab-limits/near-4k/rss_b_3800`, `46-values-near-slab-limits/near-4k/rss_b_3900`, `46-values-near-slab-limits/near-4k/rss_b_4000`, `46-values-near-slab-limits/near-4k/rss_b_4048`, `46-values-near-slab-limits/near-4k/rss_b_4056`, `46-values-near-slab-limits/near-4k/rss_b_4064`, `46-values-near-slab-limits/near-4k/rss_b_4072`, `46-values-near-slab-limits/near-4k/rss_b_4088`, `46-values-near-slab-limits/near-4k/rss_b_4100`, `46-values-near-slab-limits/near-4k/rss_b_4200`, `46-values-near-slab-limits/near-4k/rss_b_4300`, `46-values-near-slab-limits/near-4k/rss_b_4400`, `46-values-near-slab-limits/near-4k/rss_b_4500`, `46-values-near-slab-limits/near-4k/set_kops_3500`, `46-values-near-slab-limits/near-4k/set_kops_3600`, `46-values-near-slab-limits/near-4k/set_kops_3700`, `46-values-near-slab-limits/near-4k/set_kops_3800`, `46-values-near-slab-limits/near-4k/set_kops_3900`, `46-values-near-slab-limits/near-4k/set_kops_4000`, `46-values-near-slab-limits/near-4k/set_kops_4048`, `46-values-near-slab-limits/near-4k/set_kops_4056`, `46-values-near-slab-limits/near-4k/set_kops_4064`, `46-values-near-slab-limits/near-4k/set_kops_4072`, `46-values-near-slab-limits/near-4k/set_kops_4088`, `46-values-near-slab-limits/near-4k/set_kops_4100`, `46-values-near-slab-limits/near-4k/set_kops_4200`, `46-values-near-slab-limits/near-4k/set_kops_4300`, `46-values-near-slab-limits/near-4k/set_kops_4400`, `46-values-near-slab-limits/near-4k/set_kops_4500`, `46-values-near-slab-limits/near-4k/step_4048_4056`, `46-values-near-slab-limits/near-4k/step_4064_4072`, `46-values-near-slab-limits/near-4k/step_4088_4100`, `46-values-near-slab-limits/near-4k/used_b_3500`, `46-values-near-slab-limits/near-4k/used_b_3600`, `46-values-near-slab-limits/near-4k/used_b_3700`, `46-values-near-slab-limits/near-4k/used_b_3800`, `46-values-near-slab-limits/near-4k/used_b_3900`, `46-values-near-slab-limits/near-4k/used_b_4000`, `46-values-near-slab-limits/near-4k/used_b_4048`, `46-values-near-slab-limits/near-4k/used_b_4056`, `46-values-near-slab-limits/near-4k/used_b_4064`, `46-values-near-slab-limits/near-4k/used_b_4072`, `46-values-near-slab-limits/near-4k/used_b_4088`, `46-values-near-slab-limits/near-4k/used_b_4100`, `46-values-near-slab-limits/near-4k/used_b_4200`, `46-values-near-slab-limits/near-4k/used_b_4300`, `46-values-near-slab-limits/near-4k/used_b_4400`, `46-values-near-slab-limits/near-4k/used_b_4500`, `46-values-near-slab-limits/near-4k/worst_overhead_pct`, `46-values-near-slab-limits/near-max/cpu_step_26192_26208`, `46-values-near-slab-limits/near-max/cpu_us_24000`, `46-values-near-slab-limits/near-max/cpu_us_25000`, `46-values-near-slab-limits/near-max/cpu_us_26000`, `46-values-near-slab-limits/near-max/cpu_us_26192`, `46-values-near-slab-limits/near-max/cpu_us_26208`, `46-values-near-slab-limits/near-max/cpu_us_27000`, `46-values-near-slab-limits/near-max/cpu_us_28000`, `46-values-near-slab-limits/near-max/rss_b_24000`, `46-values-near-slab-limits/near-max/rss_b_25000`, `46-values-near-slab-limits/near-max/rss_b_26000`, `46-values-near-slab-limits/near-max/rss_b_26192`, `46-values-near-slab-limits/near-max/rss_b_26208`, `46-values-near-slab-limits/near-max/rss_b_27000`, `46-values-near-slab-limits/near-max/rss_b_28000`, `46-values-near-slab-limits/near-max/set_kops_24000`, `46-values-near-slab-limits/near-max/set_kops_25000`, `46-values-near-slab-limits/near-max/set_kops_26000`, `46-values-near-slab-limits/near-max/set_kops_26192`, `46-values-near-slab-limits/near-max/set_kops_26208`, `46-values-near-slab-limits/near-max/set_kops_27000`, `46-values-near-slab-limits/near-max/set_kops_28000`, `46-values-near-slab-limits/near-max/step_26192_26208`, `46-values-near-slab-limits/near-max/used_b_24000`, `46-values-near-slab-limits/near-max/used_b_25000`, `46-values-near-slab-limits/near-max/used_b_26000`, `46-values-near-slab-limits/near-max/used_b_26192`, `46-values-near-slab-limits/near-max/used_b_26208`, `46-values-near-slab-limits/near-max/used_b_27000`, `46-values-near-slab-limits/near-max/used_b_28000`, `46-values-near-slab-limits/near-max/worst_overhead_pct`, `49-request-response/tokio4/c16_client_cpus`, `49-request-response/tokio4/c16_ops_per_s`, `49-request-response/tokio4/c16_p50_us`, `49-request-response/tokio4/c16_p99_us`, `49-request-response/tokio4/c16_server_cpus`, `49-request-response/tokio4/c1_client_cpus`, `49-request-response/tokio4/c1_ops_per_s`, `49-request-response/tokio4/c1_p50_us`, `49-request-response/tokio4/c1_p99_us`, `49-request-response/tokio4/c1_server_cpus`, `49-request-response/tokio4/c48_client_cpus`, `49-request-response/tokio4/c48_ops_per_s`, `49-request-response/tokio4/c48_p50_us`, `49-request-response/tokio4/c48_p99_us`, `49-request-response/tokio4/c48_server_cpus`, `49-request-response/tokio4/c4_client_cpus`, `49-request-response/tokio4/c4_ops_per_s`, `49-request-response/tokio4/c4_p50_us`, `49-request-response/tokio4/c4_p99_us`, `49-request-response/tokio4/c4_server_cpus`, `49-request-response/tokio4/c500_client_cpus`, `49-request-response/tokio4/c500_ops_per_s`, `49-request-response/tokio4/c500_p50_us`, `49-request-response/tokio4/c500_p99_us`, `49-request-response/tokio4/c500_server_cpus`, `49-request-response/tokio8/c16_client_cpus`, `49-request-response/tokio8/c16_ops_per_s`, `49-request-response/tokio8/c16_p50_us`, `49-request-response/tokio8/c16_p99_us`, `49-request-response/tokio8/c16_server_cpus`, `49-request-response/tokio8/c1_client_cpus`, `49-request-response/tokio8/c1_ops_per_s`, `49-request-response/tokio8/c1_p50_us`, `49-request-response/tokio8/c1_p99_us`, `49-request-response/tokio8/c1_server_cpus`, `49-request-response/tokio8/c48_client_cpus`, `49-request-response/tokio8/c48_ops_per_s`, `49-request-response/tokio8/c48_p50_us`, `49-request-response/tokio8/c48_p99_us`, `49-request-response/tokio8/c48_server_cpus`, `49-request-response/tokio8/c4_client_cpus`, `49-request-response/tokio8/c4_ops_per_s`, `49-request-response/tokio8/c4_p50_us`, `49-request-response/tokio8/c4_p99_us`, `49-request-response/tokio8/c4_server_cpus`, `49-request-response/tokio8/c500_client_cpus`, `49-request-response/tokio8/c500_ops_per_s`, `49-request-response/tokio8/c500_p50_us`, `49-request-response/tokio8/c500_p99_us`, `49-request-response/tokio8/c500_server_cpus`, `49-request-response/uring4/c16_client_cpus`, `49-request-response/uring4/c16_ops_per_s`, `49-request-response/uring4/c16_p50_us`, `49-request-response/uring4/c16_p99_us`, `49-request-response/uring4/c16_server_cpus`, `49-request-response/uring4/c1_client_cpus`, `49-request-response/uring4/c1_ops_per_s`, `49-request-response/uring4/c1_p50_us`, `49-request-response/uring4/c1_p99_us`, `49-request-response/uring4/c1_server_cpus`, `49-request-response/uring4/c48_client_cpus`, `49-request-response/uring4/c48_ops_per_s`, `49-request-response/uring4/c48_p50_us`, `49-request-response/uring4/c48_p99_us`, `49-request-response/uring4/c48_server_cpus`, `49-request-response/uring4/c4_client_cpus`, `49-request-response/uring4/c4_ops_per_s`, `49-request-response/uring4/c4_p50_us`, `49-request-response/uring4/c4_p99_us`, `49-request-response/uring4/c4_server_cpus`, `49-request-response/uring4/c500_client_cpus`, `49-request-response/uring4/c500_ops_per_s`, `49-request-response/uring4/c500_p50_us`, `49-request-response/uring4/c500_p99_us`, `49-request-response/uring4/c500_server_cpus`, `50-keys-wildcard/uring4/get_max_scan_ms`, `50-keys-wildcard/uring4/get_ops_noscan`, `50-keys-wildcard/uring4/get_ops_scan`, `50-keys-wildcard/uring4/get_p999_noscan_ms`, `50-keys-wildcard/uring4/get_p999_scan_ms`, `50-keys-wildcard/uring4/get_p99_scan_ms`, `50-keys-wildcard/uring4/keys_ms`, `50-keys-wildcard/uring4/keys_scan_ms`, `51-filtered-flat-knn/flat1536/big_c64_lookups_per_s`, `51-filtered-flat-knn/flat1536/big_c64_p99_ms`, `51-filtered-flat-knn/flat1536/big_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/big_c8_p99_ms`, `51-filtered-flat-knn/flat1536/load_docs_per_s`, `51-filtered-flat-knn/flat1536/none_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/none_c8_p99_ms`, `51-filtered-flat-knn/flat1536/small_c64_lookups_per_s`, `51-filtered-flat-knn/flat1536/small_c64_p99_ms`, `51-filtered-flat-knn/flat1536/small_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/small_c8_p99_ms`, `51-filtered-flat-knn/flat1536/used_memory_per_doc`, `51-filtered-flat-knn/flat1536/wrong_top5`, `54-yii2-mutex/uring4/eval_p50_us`, `54-yii2-mutex/uring4/eval_p99_us`, `54-yii2-mutex/uring4/ops_per_s`, `54-yii2-mutex/uring4/server_cpus`, `54-yii2-mutex/uring4/set_p50_us`, `54-yii2-mutex/uring4/set_p99_us`, `56-burst-between-commands/tokio/burst_cpu_us`, `56-burst-between-commands/tokio/burst_reads`, `56-burst-between-commands/tokio/slow_cpu_us`, `56-burst-between-commands/uring/burst_cpu_us`, `56-burst-between-commands/uring/burst_reads`, `56-burst-between-commands/uring/slow_cpu_us`, `63-scripts-one-key/uring2/hot_eval_ops`, `63-scripts-one-key/uring2/hot_eval_p50_us`, `63-scripts-one-key/uring2/hot_eval_p99_us`, `63-scripts-one-key/uring2/hot_evalsha_ops`, `63-scripts-one-key/uring2/hot_evalsha_p50_us`, `63-scripts-one-key/uring2/hot_evalsha_p99_us`, `63-scripts-one-key/uring2/keys_ops`, `63-scripts-one-key/uring2/keys_p50_us`, `63-scripts-one-key/uring2/keys_p99_us`, `63-scripts-one-key/uring2/tags_ops`, `63-scripts-one-key/uring2/tags_p50_us`, `63-scripts-one-key/uring2/tags_p99_us`, `63-scripts-one-key/uring4/hot_eval_ops`, `63-scripts-one-key/uring4/hot_eval_p50_us`, `63-scripts-one-key/uring4/hot_eval_p99_us`, `63-scripts-one-key/uring4/hot_evalsha_ops`, `63-scripts-one-key/uring4/hot_evalsha_p50_us`, `63-scripts-one-key/uring4/hot_evalsha_p99_us`, `63-scripts-one-key/uring4/keys_ops`, `63-scripts-one-key/uring4/keys_p50_us`, `63-scripts-one-key/uring4/keys_p99_us`, `63-scripts-one-key/uring4/tags_ops`, `63-scripts-one-key/uring4/tags_p50_us`, `63-scripts-one-key/uring4/tags_p99_us`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_hits`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_server_us`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_hits`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_server_us`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_hits`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_server_us`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_hits`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_server_us`, `64-ft-and-small-large/gorse-1m/index_bytes_per_doc`, `64-ft-and-small-large/gorse-1m/load_docs_per_s`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_hits`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_server_us`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_hits`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_server_us`, `64-ft-and-small-large/gorse-1m/rec_sort_hits`, `64-ft-and-small-large/gorse-1m/rec_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_sort_server_us`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_hits`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_server_us`, `64-ft-and-small-large/gorse-1m/subset_sort_hits`, `64-ft-and-small-large/gorse-1m/subset_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/subset_sort_server_us`, `64-ft-and-small-large/gorse-1m/u2u_match_hits`, `64-ft-and-small-large/gorse-1m/u2u_match_p50_ms`, `64-ft-and-small-large/gorse-1m/u2u_match_server_us`

