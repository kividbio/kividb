# Regression suite: release-1.3.3-6231a6f3-d4s_v5

Verdict: **INVALID** (1 failed)

3 rows failed against the recorded value and were cleared beside the previous release: 05-stream-memory/shapes/xrange5_count10_rps, 30-script-call-cost/scripts/tyk_calls_per_s, 30-script-call-cost/scripts/tyk_cpu_us_per_call

Why the run is invalid:

- the run failed: 65-hll-memory n1 candidate: suite exited 1; 65-hll-memory n10 candidate: suite exited 1; 65-hll-memory n100 candidate: suite exited 1
- 65-hll-memory/n1/bytes_per_hll_1: no candidate value
- 65-hll-memory/n1/count_1: no candidate value
- 65-hll-memory/n1/encoding_1: no candidate value
- 65-hll-memory/n1/load_1_s: no candidate value
- 65-hll-memory/n1/rss_per_hll_1: no candidate value
- 65-hll-memory/n1/strlen_1: no candidate value
- 65-hll-memory/n1/usage_1: no candidate value
- 65-hll-memory/n10/bytes_per_hll_10: no candidate value
- 65-hll-memory/n10/count_10: no candidate value
- 65-hll-memory/n10/encoding_10: no candidate value
- 65-hll-memory/n10/load_10_s: no candidate value
- 65-hll-memory/n10/rss_per_hll_10: no candidate value
- 65-hll-memory/n10/strlen_10: no candidate value
- 65-hll-memory/n10/usage_10: no candidate value
- 65-hll-memory/n100/bytes_per_hll_100: no candidate value
- 65-hll-memory/n100/count_100: no candidate value
- 65-hll-memory/n100/encoding_100: no candidate value
- 65-hll-memory/n100/load_100_s: no candidate value
- 65-hll-memory/n100/rss_per_hll_100: no candidate value
- 65-hll-memory/n100/strlen_100: no candidate value
- 65-hll-memory/n100/usage_100: no candidate value

- WARN: candidate was built by rustc 1.100.1 and v1_2_2 by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2
- WARN: candidate_full was built by rustc 1.100.1 and v1_2_2_full by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2

- Machine: Standard_D4s_v5, 4 vCPU, Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz, kernel 7.0.0-1027-azure, glibc 2.39
- CPU: recorded on INTEL(R) XEON(R) PLATINUM 8573C / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz / Intel(R) Xeon(R) Platinum 8473C; now Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz
- calibration (indicative only): 110.4 ms for a fixed sha256 loop, 4 cores
- Client: Python 3.12.3, redis-py 5.2.1
- v1_2_2: `kividb 1.2.2`, sha256 `38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e`, rustc 1.100.0
- candidate: `kividb 1.3.3-rc1 (default build: no Lua, no TLS)`, sha256 `cbed44d8e6558464e5978a100315f9662db082a94ab5c7757642632c66bd7bd9`, rustc 1.100.1
- redis: `Redis server v=8.10.2 sha=00000000:1 malloc=jemalloc-5.3.0 bits=64 build=5ce0093c3d0c1a31`, sha256 `46a8ccf2774480ebc0fd7d4d8368912148cbf14dccf02886aea00be39fa39fab`
- v1_2_2_full: `kividb 1.2.2`, sha256 `ac5e05fe1274fd1167780e512bc03aa103340f42525a2cef4a2a762e47317ad5`, rustc 1.100.0
- candidate_full: `kividb 1.3.3-rc1 (full build: Lua, TLS)`, sha256 `6a7aa6bff82fbfe49b2bf4efe906b06991581f98c72a386ef97772a39c0f8bc4`, rustc 1.100.1
- not run, need more CPUs than this machine's 4 (run them with --min-cpus-only on one that big): 04-long-commands (8), 18-mastodon-feed-fanout (8), 19-hash-memory (8), 20-envoy-ratelimit (8), 31-zset-memory (8), 34-kong-ratelimit (8), 36-litellm-ratelimit (8), 38-centrifuge-history (8), 39-bgsave-strings (8), 40-wp-object-cache (8), 41-ft-hnsw-vs-redis (8), 42-alone-scripts-mix (8), 43-slab-churn (8), 44-vector-sets-hnsw (8), 46-values-near-slab-limits (8), 49-request-response (8), 50-keys-wildcard (8), 51-filtered-flat-knn (8), 54-yii2-mutex (8), 56-burst-between-commands (8), 63-scripts-one-key (8), 64-ft-and-small-large (8)
- candidate commit: `6231a6f30205594dcfc5e69cafe5fe2f2ecb58fd`
- date: 2026-12-31; FULL=1, SCALE=1
- run time: 01-scan-match 115s, 02-growth-ping 694s, 03-give-back 198s, 05-stream-memory 114s, 06-stream-consumers 29s, 07-save-ping 10s, 08-ft-info 58s, 09-vector-sets 194s, 10-redisvl 12s, 11-migrate-conns 3s, 12-search-fanout 4s, 13-cluster-reshard 532s, 14-sinter-big-small 361s, 15-brpop-many-keys 333s, 16-random-sample 67s, 17-set-memory 261s, 21-list-memory 240s, 22-scan-large-count 39s, 23-pubsub-pattern-fanout 137s, 24-snapshot-size 416s, 25-centrifuge-scripts-publish 363s, 26-vector-sets-ann 593s, 27-ratelimit-restarted 760s, 28-ft-hnsw 557s, 29-unpipelined-commands 964s, 30-script-call-cost 550s, 32-default-threads 674s, 33-ft-aggregate-groupby 145s, 35-tokio-pipelined-reads 117s, 37-zrandmember-by-count 136s, 45-json-embedding-memory 99s, 47-bgsave-collections 272s, 48-zset-rank-range 70s, 52-small-lists-memory 294s, 53-large-string-writes 20s, 55-idle-connection-memory 92s, 57-xinfo-stream-nodes 46s, 58-rss-per-key 148s, 59-zremrangebylex 27s, 60-instruction-counts 1120s, 61-eviction-soak 1365s, 62-probabilistic-types 384s, 65-hll-memory 24s

Host speed (this host vs the recorded one; 1.00 = same, below 1 = slower), from v1.2.2 measured in both sessions: global 1.01x over 368 metrics
- 01-scan-match/default: 1.15x (8 metrics)
- 02-growth-ping/ex17m: 1.03x (1 metrics, too few: the recording host's factor is used)
- 02-growth-ping/tokio: 0.99x (1 metrics, too few: the recording host's factor is used)
- 02-growth-ping/uring1: 1.03x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/churn: 0.99x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/hashdel: 1.02x (1 metrics, too few: the recording host's factor is used)
- 03-give-back/hdel: 1.04x (1 metrics, too few: the recording host's factor is used)
- 05-stream-memory/one1m: 1.00x (1 metrics, too few: the recording host's factor is used)
- 05-stream-memory/shapes: 1.01x (6 metrics)
- 06-stream-consumers/pel: 0.78x (8 metrics)
- 07-save-ping/tokio1: 0.98x (1 metrics, too few: the recording host's factor is used)
- 08-ft-info/ftinfo: 1.00x (6 metrics)
- 09-vector-sets/bin_768_50k: 0.96x (2 metrics, too few: the recording host's factor is used)
- 09-vector-sets/f32_768_10k: 0.81x (3 metrics)
- 09-vector-sets/q8_768_10k: 0.85x (3 metrics)
- 09-vector-sets/q8_768_50k: 1.09x (2 metrics, too few: the recording host's factor is used)
- 11-migrate-conns/migrate: 0.87x (1 metrics, too few: the recording host's factor is used)
- 12-search-fanout/cluster3: 0.86x (1 metrics, too few: the recording host's factor is used)
- 13-cluster-reshard/reshard1000: 0.94x (2 metrics, too few: the recording host's factor is used)
- 14-sinter-big-small/default: 1.03x (14 metrics)
- 14-sinter-big-small/n20m: 1.04x (7 metrics)
- 14-sinter-big-small/sunion: 1.01x (1 metrics, too few: the recording host's factor is used)
- 16-random-sample/n100: 1.00x (12 metrics)
- 16-random-sample/n10k: 1.33x (12 metrics)
- 16-random-sample/n1m: 1.03x (12 metrics)
- 17-set-memory/ints: 1.20x (8 metrics)
- 17-set-memory/strings: 1.65x (8 metrics)
- 21-list-memory/packed: 1.02x (4 metrics)
- 21-list-memory/plain: 1.02x (4 metrics)
- 21-list-memory/short: 1.03x (4 metrics)
- 22-scan-large-count/t4: 1.15x (3 metrics)
- 23-pubsub-pattern-fanout/channel: 1.00x (2 metrics, too few: the recording host's factor is used)
- 23-pubsub-pattern-fanout/pattern: 0.97x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/coll-default: 1.03x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/coll-yes: 0.97x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/issue-default: 0.99x (2 metrics, too few: the recording host's factor is used)
- 24-snapshot-size/issue-yes: 1.01x (2 metrics, too few: the recording host's factor is used)
- 25-centrifuge-scripts-publish/publish: 0.97x (2 metrics, too few: the recording host's factor is used)
- 25-centrifuge-scripts-publish/scripts: 0.92x (2 metrics, too few: the recording host's factor is used)
- 26-vector-sets-ann/cohere768_100k: 0.99x (4 metrics)
- 26-vector-sets-ann/glove100_100k: 1.00x (4 metrics)
- 27-ratelimit-restarted/t2: 1.05x (5 metrics)
- 28-ft-hnsw/beside: 0.91x (2 metrics, too few: the recording host's factor is used)
- 28-ft-hnsw/pipeline: 1.02x (4 metrics)
- 28-ft-hnsw/pipeline-n3: 1.04x (4 metrics)
- 30-script-call-cost/scripts: 0.97x (12 metrics)
- 32-default-threads/shared: 1.04x (8 metrics)
- 33-ft-aggregate-groupby/docs2m: 1.01x (4 metrics)
- 35-tokio-pipelined-reads/tokio: 0.99x (3 metrics)
- 37-zrandmember-by-count/n100k: 1.02x (22 metrics)
- 37-zrandmember-by-count/n1k: 0.73x (22 metrics)
- 37-zrandmember-by-count/n1m: 0.84x (22 metrics)
- 45-json-embedding-memory/flat: 0.99x (1 metrics, too few: the recording host's factor is used)
- 45-json-embedding-memory/hnsw: 0.97x (1 metrics, too few: the recording host's factor is used)
- 45-json-embedding-memory/plain: 1.71x (1 metrics, too few: the recording host's factor is used)
- 48-zset-rank-range/n100k: 1.01x (15 metrics)
- 48-zset-rank-range/n1k: 1.08x (15 metrics)
- 48-zset-rank-range/n1m: 1.04x (15 metrics)
- 52-small-lists-memory/load: 1.96x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/load-batch: 1.39x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/size32: 1.47x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/size64: 1.19x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/timeline: 1.16x (1 metrics, too few: the recording host's factor is used)
- 52-small-lists-memory/tiny: 2.13x (1 metrics, too few: the recording host's factor is used)
- 53-large-string-writes/s64m: 1.03x (14 metrics)
- 55-idle-connection-memory/tokio-idle: 0.64x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/tokio-ping: 1.25x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/uring-idle: 1.32x (1 metrics, too few: the recording host's factor is used)
- 55-idle-connection-memory/uring-ping: 1.31x (1 metrics, too few: the recording host's factor is used)
- 57-xinfo-stream-nodes/s1m: 1.00x (10 metrics)
- 59-zremrangebylex/n100k: 0.99x (4 metrics)
- 59-zremrangebylex/n10k: 1.00x (4 metrics)
- 59-zremrangebylex/n1m: 1.00x (4 metrics)
- 65-hll-memory/n1: 1.03x (1 metrics, too few: the recording host's factor is used)
- 65-hll-memory/n10: 1.00x (1 metrics, too few: the recording host's factor is used)
- 65-hll-memory/n100: 1.00x (1 metrics, too few: the recording host's factor is used)
- recorded on Standard_D4s_v5 / ?: 1.00x (40 metrics)
- recorded on Standard_D4s_v5 / INTEL(R) XEON(R) PLATINUM 8573C: 0.91x (98 metrics)
- recorded on Standard_D4s_v5 / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz: 1.02x (230 metrics)

Metrics whose own v1.2.2 factor differs from their group's by more than 1.3x (rule applied in brackets):

- 08-ft-info/ftinfo/set_rps_beside_ft_info: own 0.29x, group 1.00x (group)
- 16-random-sample/n100/hrandfield_10_us: own 0.76x, group 1.00x (own-slower)
- 16-random-sample/n10k/hrandfield_10_wv_us: own 1.00x, group 1.33x (own-slower)
- 16-random-sample/n10k/hrandfield_m10_us: own 0.99x, group 1.33x (own-slower)
- 16-random-sample/n10k/hrandfield_m1_us: own 0.93x, group 1.33x (own-slower)
- 16-random-sample/n1m/hrandfield_none_us: own 1.38x, group 1.03x (own-capped)
- 37-zrandmember-by-count/n1k/c1000_srv_us: own 1.02x, group 0.73x (own-capped)
- 37-zrandmember-by-count/n1k/c1000_ws_srv_us: own 1.02x, group 0.73x (own-capped)
- 37-zrandmember-by-count/n1k/m1000_srv_us: own 0.99x, group 0.73x (own-capped)
- 37-zrandmember-by-count/n1k/m1000_ws_srv_us: own 0.97x, group 0.73x (own-capped)

## Judged again beside v1.3.2

v1.3.2 (its release tarball, rustc 1.100.1) and the candidate in turn on this machine, 5 rounds, 3245 s. A failed row is cleared if the candidate's median is within the row's own limit of v1.3.2's. Any row fails that is past its limit, or 2% or more worse by the median with the two ranges apart.

| row | first judgement | v1.3.2 (range) | candidate (range) | the candidate is | second judgement | result |
|---|---|---:|---:|---:|---|---|
| 05-stream-memory/shapes/shared5_bytes_per_entry | pass | 14.91 (14.91 to 14.91) | 14.91 (14.91 to 14.91) | 0.0% better | within its limit of 5% or 1 | pass |
| 05-stream-memory/shapes/unique5_bytes_per_entry | pass | 54.01 (54.01 to 54.01) | 54.01 (54.01 to 54.01) | 0.0% better | within its limit of 5% or 1 | pass |
| 05-stream-memory/shapes/val200_bytes_per_entry | pass | 216.5 (216.5 to 216.5) | 216.5 (216.5 to 216.5) | 0.0% better | within its limit of 5% or 1 | pass |
| 05-stream-memory/shapes/xadd5_rps | pass | 575,374 (566,893 to 600,240) | 584,795 (559,284 to 603,136) | 1.6% better | within its limit of 15% | pass |
| 05-stream-memory/shapes/xrange5_count10_rps | FAIL: >= 74,182 (15% under 87,273, recorded 86,381 scaled by host speed 1.01x (group)) | 85,543 (80,192 to 89,206) | 80,950 (50,531 to 90,144) | 5.4% worse | within its limit of 15% | cleared |
| 05-stream-memory/shapes/xrange_one_id_rps | pass | 471,698 (434,783 to 505,561) | 469,484 (432,152 to 509,165) | 0.5% worse | within its limit of 15% | pass |
| 27-ratelimit-restarted/t2/set_p100_per_s | pass | 1,771,785 (1,730,099 to 1,781,995) | 1,725,279 (1,672,510 to 1,750,444) | 2.6% worse | within its limit of 10% | pass |
| 27-ratelimit-restarted/t2/set_p16_per_s | pass | 1,249,824 (1,242,316 to 1,265,443) | 1,238,722 (1,213,912 to 1,243,534) | 0.9% worse | within its limit of 10% | pass |
| 30-script-call-cost/scripts/lock_calls_per_s | pass | 101,749 (97,296 to 104,873) | 104,232 (99,913 to 108,449) | 2.4% better | within its limit of 10% | pass |
| 30-script-call-cost/scripts/lock_cpu_us_per_call | pass | 9.84 (9.55 to 10.30) | 9.61 (9.23 to 10.03) | 2.4% better | within its limit of 10% | pass |
| 30-script-call-cost/scripts/lock_tag_calls_per_s | pass | 106,951 (102,141 to 107,654) | 107,466 (103,977 to 107,807) | 0.5% better | within its limit of 10% | pass |
| 30-script-call-cost/scripts/lock_tag_cpu_us_per_call | pass | 9.37 (9.31 to 9.8) | 9.33 (9.29 to 9.64) | 0.5% better | within its limit of 10% | pass |
| 30-script-call-cost/scripts/return1_calls_per_s | pass | 126,750 (125,316 to 134,430) | 134,260 (121,433 to 136,098) | 5.9% better | within its limit of 10% | pass |
| 30-script-call-cost/scripts/return1_cpu_us_per_call | pass | 7.9 (7.46 to 8) | 7.48 (7.37 to 8.25) | 5.4% better | within its limit of 10% | pass |
| 30-script-call-cost/scripts/return1_tag_calls_per_s | pass | 124,132 (122,091 to 125,701) | 124,706 (121,555 to 126,552) | 0.5% better | within its limit of 10% | pass |
| 30-script-call-cost/scripts/return1_tag_cpu_us_per_call | pass | 8.08 (7.97 to 8.2) | 8.04 (7.93 to 8.25) | 0.5% better | within its limit of 10% | pass |
| 30-script-call-cost/scripts/tyk_calls_per_s | FAIL: >= 69,223 (10% under 76,914, recorded 79,574 scaled by host speed 0.97x (group)) | 69,517 (67,193 to 70,603) | 68,726 (66,834 to 69,886) | 1.1% worse | within its limit of 10% | cleared |
| 30-script-call-cost/scripts/tyk_cpu_us_per_call | FAIL: <= 14.34 (10% over 13.03, recorded 12.60 scaled by host speed 0.97x (group)) | 14.40 (14.20 to 14.92) | 14.57 (14.33 to 14.98) | 1.1% worse | within its limit of 10% | cleared |
| 30-script-call-cost/scripts/tyk_tag_calls_per_s | pass | 67,721 (65,686 to 71,722) | 69,278 (64,705 to 69,943) | 2.3% better | within its limit of 10% | pass |
| 30-script-call-cost/scripts/tyk_tag_cpu_us_per_call | pass | 14.78 (13.96 to 15.26) | 14.47 (14.31 to 15.49) | 2.1% better | within its limit of 10% | pass |
| 35-tokio-pipelined-reads/tokio/set_1k_p16_per_s | pass | 599,655 (591,333 to 604,537) | 597,200 (582,425 to 602,890) | 0.4% worse | within its limit of 10% | pass |
| 35-tokio-pipelined-reads/tokio/set_4k_p32_per_s | pass | 255,223 (254,196 to 257,804) | 256,266 (250,995 to 259,032) | 0.4% better | within its limit of 10% | pass |

## 01-scan-match

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | dbsize | keys | 2,002,003 | 2,002,003 | 2,002,003 | 2,002,003 | bound: == 2,002,003 | pass |
| default | hscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | hscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | hscan_match_c1000_ms | ms | 415.4 | 14.24 | 26.48 | 428.0 | rel: <= 502.8 (35% over 372.5, recorded 428.0 scaled by host speed 1.15x (group)) | pass |
| default | keys_schedule_ms | ms | 115.8 | 46.19 | 135.0 | 60.44 | rel: <= 57.86 (10% over 52.60, recorded 60.44 scaled by host speed 1.15x (group)) | pass |
| default | keys_schedule_returned | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_all_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_all_c1000_distinct | keys | 2,002,003 | 2,002,003 | 2,002,003 | 2,002,003 | bound: == 2,002,003 | pass |
| default | scan_all_c1000_ms | ms | 3,086 | 1,743 | 2,077 | 2,180 | rel: <= 2,087 (10% over 1,897, recorded 2,180 scaled by host speed 1.15x (group))<br>ratio: gain over v1.2.2 1.77x >= 1.00x (60% of recorded 1.66x)<br>vs_redis: 0.84x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_infix_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_infix_c1000_distinct | keys | 1,112,222 | 1,112,222 | 1,112,222 | 1,112,222 | bound: == 1,112,222 | pass |
| default | scan_infix_c1000_ms | ms | 2,333 | 1,066 | 1,695 | 1,494 | rel: <= 1,431 (10% over 1,301, recorded 1,494 scaled by host speed 1.15x (group))<br>ratio: gain over v1.2.2 2.19x >= 1.08x (60% of recorded 1.80x)<br>vs_redis: 0.63x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_match_c10000_calls | calls | 193.0 | 193.0 | 201.0 | 193.0 | info | info |
| default | scan_match_c10000_distinct | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_match_c10000_ms | ms | 720.5 | 100.3 | 371.3 | 238.9 | rel: <= 228.7 (10% over 207.9, recorded 238.9 scaled by host speed 1.15x (group))<br>ratio: gain over v1.2.2 7.19x >= 2.07x (60% of recorded 3.45x)<br>vs_redis: 0.27x Redis <= 1.3x | pass<br>pass<br>pass |
| default | scan_match_c1000_calls | calls | 513.0 | 512.0 | 2,002 | 512.0 | info | info |
| default | scan_match_c1000_distinct | keys | 2,000 | 2,000 | 2,000 | 2,000 | bound: == 2,000 | pass |
| default | scan_match_c1000_ms | ms | 1,311 | 182.6 | 486.6 | 406.2 | rel: <= 388.9 (10% over 353.5, recorded 406.2 scaled by host speed 1.15x (group))<br>ratio: gain over v1.2.2 7.18x >= 2.47x (60% of recorded 4.12x)<br>vs_redis: 0.38x Redis <= 1.3x | pass<br>pass<br>pass |
| default | sscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | sscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | sscan_match_c1000_ms | ms | 892.4 | 13.87 | 28.88 | 1,093 | rel: <= 1,285 (35% over 951.5, recorded 1,093 scaled by host speed 1.15x (group)) | pass |
| default | zscan_match_c1000_calls | calls | 201.0 | 200.0 | 201.0 | 201.0 | info | info |
| default | zscan_match_c1000_distinct | keys | 200.0 | 200.0 | 200.0 | 200.0 | bound: == 200.0 | pass |
| default | zscan_match_c1000_ms | ms | 684.4 | 14.33 | 39.17 | 829.5 | rel: <= 974.7 (35% over 722.0, recorded 829.5 scaled by host speed 1.15x (group)) | pass |

## 02-growth-ping

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ex17m | dbsize | keys | 17,500,000 | 17,500,000 | 17,500,000 | 17,500,000 | bound: == 17,500,000 | pass |
| ex17m | load_s | s | 141.5 | 141.4 | 143.4 | 143.2 | rel: <= 158.1 (10% over 143.8, recorded 143.2 scaled by host speed 1.00x (host)) | pass |
| ex17m | ping_max_ms | ms | 151.2 | 8.17 | 8.86 | 17.02 | rel: <= 25.53 (50% over 17.02, Redis 8.86 + 10) | pass |
| ex17m | ping_p99_ms | ms | 3.36 | 2.6 | 1.79 | 3.64 | rel: <= 11.79 (50% over 3.64, Redis 1.79 + 10) | pass |
| ex17m | pings | pings | 124,076 | 128,082 | 132,280 | 120,736 | info | info |
| ex17m | pings_over_10ms | pings | 66.00 | 0 | 0 | 14.00 | info | info |
| ex17m | rss_loaded_mib | MiB | 1,508 | 1,511 | 2,080 | 1,507 | rel: <= 1,583 (5% over 1,507) | pass |
| ex17m | used_memory_mib | MiB | 1,613 | 1,613 | 2,027 | 1,613 | rel: <= 1,694 (5% over 1,613) | pass |
| tokio | dbsize | keys | 8,000,000 | 8,000,000 | 8,000,000 | 8,000,000 | bound: == 8,000,000 | pass |
| tokio | load_s | s | 51.68 | 51.78 | 51.17 | 50.84 | rel: <= 56.14 (10% over 51.04, recorded 50.84 scaled by host speed 1.00x (host)) | pass |
| tokio | ping_max_ms | ms | 138.9 | 5.73 | 6.49 | 9.66 | rel: <= 16.49 (50% over 9.66, Redis 6.49 + 10)<br>ratio: gain over v1.2.2 24.26x >= 6.96x (60% of recorded 11.61x) | pass<br>pass |
| tokio | ping_p99_ms | ms | 1.83 | 1.95 | 1.25 | 3.03 | rel: <= 11.25 (50% over 3.03, Redis 1.25 + 10) | pass |
| tokio | pings | pings | 47,004 | 47,885 | 48,536 | 44,740 | info | info |
| tokio | pings_over_10ms | pings | 26.00 | 0 | 0 | 0 | info | info |
| tokio | rss_loaded_mib | MiB | 524.2 | 526.8 | 547.9 | 525.0 | rel: <= 551.3 (5% over 525.0) | pass |
| tokio | used_memory_mib | MiB | 511.4 | 511.5 | 534.7 | 511.4 | rel: <= 537.0 (5% over 511.4) | pass |
| uring1 | dbsize | keys | 8,000,000 | 8,000,000 | - | 8,000,000 | bound: == 8,000,000 | pass |
| uring1 | load_s | s | 51.70 | 51.28 | - | 55.60 | rel: <= 61.41 (10% over 55.83, recorded 55.60 scaled by host speed 1.00x (host)) | pass |
| uring1 | ping_max_ms | ms | 70.75 | 3.25 | - | 20.83 | rel: <= 31.25 (50% over 20.83)<br>ratio: gain over v1.2.2 21.80x >= 2.09x (60% of recorded 3.49x) | pass<br>pass |
| uring1 | ping_p99_ms | ms | 0.57 | 1.25 | - | 1.54 | rel: <= 2.32 (50% over 1.54) | pass |
| uring1 | pings | pings | 48,426 | 48,650 | - | 51,940 | info | info |
| uring1 | pings_over_10ms | pings | 28.00 | 0 | - | 2 | info | info |
| uring1 | rss_loaded_mib | MiB | 524.3 | 526.4 | - | 524.5 | rel: <= 550.7 (5% over 524.5) | pass |
| uring1 | used_memory_mib | MiB | 511.5 | 511.6 | - | 511.6 | rel: <= 537.2 (5% over 511.6) | pass |

## 03-give-back

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| churn | delete_ms | ms | 1,546 | 1,516 | 1,521 | 1,538 | info | info |
| churn | rss_after_15s_mib | MiB | 483.8 | 380.9 | 613.4 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_after_1_5s_mib | MiB | 483.8 | 380.9 | 734.9 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_after_5s_mib | MiB | 483.8 | 380.9 | 670.2 | 429.4 | rel: <= 536.8 (25% over 429.4, +5) | pass |
| churn | rss_loaded_mib | MiB | 788.6 | 685.5 | 742.4 | 789.3 | rel: <= 828.8 (5% over 789.3) | pass |
| churn | rss_start_mib | MiB | 12.48 | 15.37 | 8.71 | 12.73 | info | info |
| churn | used_after_mib | MiB | 372.0 | 333.1 | 361.8 | 372.1 | info | info |
| churn | used_loaded_mib | MiB | 742.5 | 665.0 | 719.1 | 742.6 | rel: <= 779.7 (5% over 742.6) | pass |
| hashdel | delete_ms | ms | 128.9 | 91.64 | 305.0 | 134.4 | info | info |
| hashdel | rss_after_15s_mib | MiB | 196.0 | 16.40 | 23.00 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hashdel | rss_after_1_5s_mib | MiB | 196.0 | 16.40 | 72.60 | 13.60 | rel: <= 18.60 (25% over 13.60, +5)<br>ratio: gain over v1.2.2 11.95x >= 8.66x (60% of recorded 14.44x) | pass<br>pass |
| hashdel | rss_after_5s_mib | MiB | 196.0 | 16.40 | 72.60 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hashdel | rss_loaded_mib | MiB | 369.1 | 100.8 | 120.6 | 369.9 | rel: <= 388.4 (5% over 369.9) | pass |
| hashdel | rss_start_mib | MiB | 12.36 | 15.34 | 8.72 | 13.28 | info | info |
| hashdel | used_after_mib | MiB | 1.36 | 1.38 | 0.846 | 1.39 | info | info |
| hashdel | used_loaded_mib | MiB | 295.9 | 86.19 | 109.3 | 295.9 | rel: <= 310.7 (5% over 295.9) | pass |
| hdel | delete_ms | ms | 1,288 | 1,073 | 1,219 | 1,344 | info | info |
| hdel | rss_after_15s_mib | MiB | 74.10 | 15.90 | 9.8 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hdel | rss_after_1_5s_mib | MiB | 74.10 | 15.90 | 35.40 | 13.60 | rel: <= 18.60 (25% over 13.60, +5)<br>ratio: gain over v1.2.2 4.66x >= 3.27x (60% of recorded 5.45x) | pass<br>pass |
| hdel | rss_after_5s_mib | MiB | 74.10 | 15.90 | 20.50 | 13.60 | rel: <= 18.60 (25% over 13.60, +5) | pass |
| hdel | rss_loaded_mib | MiB | 137.6 | 47.58 | 43.38 | 138.2 | rel: <= 145.1 (5% over 138.2) | pass |
| hdel | rss_start_mib | MiB | 12.51 | 15.23 | 8.75 | 13.18 | info | info |
| hdel | used_after_mib | MiB | 1.36 | 1.37 | 0.846 | 1.39 | info | info |
| hdel | used_loaded_mib | MiB | 132.8 | 33.24 | 29.50 | 132.8 | rel: <= 139.5 (5% over 132.8) | pass |

## 05-stream-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| one1m | one_field_bytes_per_entry | B | 158.4 | 6.3 | 13.09 | 6.23 | rel: <= 7.23 (5% over 6.23, +1)<br>ratio: gain over v1.2.2 25.14x >= 15.26x (60% of recorded 25.43x) | pass<br>pass |
| one1m | one_field_load_s | s | 8.41 | 7.89 | 7.83 | 8.19 | info | info |
| one1m | one_field_rss_mib | MiB | 195.9 | 21.80 | 21.34 | 20.71 | rel: <= 25.71 (5% over 20.71, +5)<br>ratio: gain over v1.2.2 8.99x >= 5.67x (60% of recorded 9.45x) | pass<br>pass |
| one1m | one_field_used_mib | MiB | 152.4 | 7.34 | 13.28 | 7.33 | info | info |
| shapes | shared5_bytes_per_entry | B | 478.4 | 14.91 | 26.15 | 14.65 | rel: <= 15.65 (5% over 14.65, +1)<br>ratio: gain over v1.2.2 32.08x >= 19.59x (60% of recorded 32.65x) | pass<br>pass |
| shapes | shared5_load_s | s | 2.71 | 2.61 | 2.66 | 2.66 | info | info |
| shapes | unique5_bytes_per_entry | B | 478.4 | 54.01 | 75.29 | 54.01 | rel: <= 56.71 (5% over 54.01, +1)<br>ratio: gain over v1.2.2 8.86x >= 5.32x (60% of recorded 8.86x) | pass<br>pass |
| shapes | unique5_load_s | s | 2.8 | 2.73 | 2.79 | 2.76 | info | info |
| shapes | val200_bytes_per_entry | B | 350.9 | 216.5 | 216.3 | 216.5 | rel: <= 227.3 (5% over 216.5, +1)<br>ratio: gain over v1.2.2 1.62x >= 0.97x (60% of recorded 1.62x) | pass<br>pass |
| shapes | val200_load_s | s | 1.5 | 1.57 | 1.5 | 1.53 | info | info |
| shapes | xadd5_rps | req/s | 313,873 | 553,097 | 493,097 | 535,332 | rel: >= 459,734 (15% under 540,863, recorded 535,332 scaled by host speed 1.01x (group)) | pass |
| shapes | xrange5_count10_rps | req/s | 92,822 | 56,380 | 131,521 | 86,381 | rel: >= 74,182 (15% under 87,273, recorded 86,381 scaled by host speed 1.01x (group)) | cleared |
| shapes | xrange_one_id_rps | req/s | 478,927 | 457,875 | 454,545 | 443,262 | rel: >= 380,666 (15% under 447,842, recorded 443,262 scaled by host speed 1.01x (group)) | pass |

## 06-stream-consumers

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| pel | pending_bytes_per_entry | B | 116.5 | 122.6 | 166.6 | 122.3 | rel: <= 128.4 (5% over 122.3, +2) | pass |
| pel | xadd_other_stream_max_ms | ms | 203.9 | 0.367 | 0.767 | 0.471 | info | info |
| pel | xadd_other_stream_rps | req/s | 72,490 | 120,773 | 143,678 | 104,384 | rel: >= 60,851 (25% under 81,134, recorded 104,384 scaled by host speed 0.78x (group)) | pass |
| pel | xadd_polled_stream_max_ms | ms | 116.9 | 0.999 | 0.791 | 0.823 | info | info |
| pel | xadd_polled_stream_rps | req/s | 35,670 | 120,700 | 143,062 | 117,371 | rel: >= 68,421 (25% under 91,228, recorded 117,371 scaled by host speed 0.78x (group))<br>ratio: gain over v1.2.2 3.38x >= 1.65x (60% of recorded 2.74x) | pass<br>pass |
| pel | xinfo_consumers_ms | ms | 82.80 | 0.41 | 0.378 | 0.395 | rel: <= 1.01 (50% over 0.509, +0.5, recorded 0.395 scaled by host speed 0.78x (group))<br>ratio: gain over v1.2.2 202.05x >= 98.93x (60% of recorded 164.88x) | pass<br>pass |
| pel | xinfo_polls | calls | 15.00 | 37.00 | 32.00 | 42.00 | bound: >= 5 | pass |
| pel | xpending_c50_ms | ms | 1.96 | 0.115 | 0.0913 | 0.11 | rel: <= 0.642 (50% over 0.142, +0.5, recorded 0.11 scaled by host speed 0.78x (group))<br>ratio: gain over v1.2.2 17.13x >= 8.76x (60% of recorded 14.60x) | pass<br>pass |
| pel | xpending_summary_ms | ms | 9.9 | 0.201 | 0.173 | 0.193 | rel: <= 0.748 (50% over 0.248, +0.5, recorded 0.193 scaled by host speed 0.78x (group))<br>ratio: gain over v1.2.2 49.29x >= 23.61x (60% of recorded 39.34x) | pass<br>pass |
| pel | xreadgroup_c50_history_ms | ms | 1.62 | 0.135 | 0.104 | 0.133 | rel: <= 0.67 (50% over 0.17, +0.5, recorded 0.133 scaled by host speed 0.78x (group))<br>ratio: gain over v1.2.2 12.02x >= 7.21x (60% of recorded 12.02x) | pass<br>pass |

## 07-save-ping

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio1 | ping_during_save_max_ms | ms | 361.3 | 1.75 | 537.8 | 2.19 | bound: <= 20.00 | pass |
| tokio1 | ping_during_save_ms | ms | 339.1 | 1.14 | 528.7 | 1.48 | bound: <= 20.00 | pass |
| tokio1 | save_ms | ms | 339.7 | 339.7 | 529.4 | 339.4 | info | info |

## 08-ft-info

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ftinfo | ft_info_polls_per_s | calls/s | 18.19 | 14,388 | - | 15,600 | info | info |
| ftinfo | ft_info_text_ms | ms | 116.5 | 0.11 | - | 0.12 | rel: <= 0.621 (50% over 0.121, +0.5, recorded 0.12 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 1064.30x >= 580.04x (60% of recorded 966.74x) | pass<br>pass |
| ftinfo | ft_info_vec_ms | ms | 116.6 | 0.109 | - | 0.125 | rel: <= 0.625 (50% over 0.125, +0.5, recorded 0.125 scaled by host speed 1.00x (group))<br>ratio: gain over v1.2.2 1071.07x >= 561.09x (60% of recorded 935.15x) | pass<br>pass |
| ftinfo | hset_vec_doc_rps | req/s | 110,375 | 120,676 | - | 107,797 | rel: >= 91,330 (15% under 107,447, recorded 107,797 scaled by host speed 1.00x (group)) | pass |
| ftinfo | populate_s | s | 2.24 | 2.39 | - | 2.09 | info | info |
| ftinfo | set_rps_beside_ft_info | req/s | 32.70 | 50,409 | - | 47,430 | rel: >= 37,821 (20% under 47,276, recorded 47,430 scaled by host speed 1.00x (group)) | pass |
| ftinfo | vec_doc_bytes | B | 474.5 | 317.2 | - | 494.1 | rel: <= 518.9 (5% over 494.1, +4) | pass |

## 09-vector-sets

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| bin_768_50k | bytes_per_vector | B | 3,168 | 551.8 | 853.5 | 551.9 | rel: <= 579.5 (5% over 551.9)<br>ratio: gain over v1.2.2 5.74x >= 3.44x (60% of recorded 5.74x) | pass<br>pass |
| bin_768_50k | recall_at_10 | ratio | 1 | 0.103 | 0.106 | 0.103 | rel: >= 0.101 (2% under 0.103) | pass |
| bin_768_50k | vadd_per_s | VADD/s | 73,027 | 11,245 | 5,188 | 10,763 | info | info |
| bin_768_50k | vsim_qps | q/s | 101.4 | 12,498 | 7,402 | 12,563 | info | info |
| f32_768_10k | recall_at_10 | ratio | 1 | 1 | 1 | 1 | rel: >= 0.98 (2% under 1) | pass |
| f32_768_10k | vadd_per_s | VADD/s | 65,188 | 7,556 | 1,906 | 7,101 | rel: >= 4,305 (25% under 5,740, recorded 7,101 scaled by host speed 0.81x (group)) | pass |
| f32_768_10k | vsim_p50_ms | ms | 3.09 | 0.394 | 0.481 | 0.401 | info | info |
| f32_768_10k | vsim_qps | q/s | 738.4 | 6,705 | 5,595 | 6,954 | rel: >= 4,215 (25% under 5,621, recorded 6,954 scaled by host speed 0.81x (group)) | pass |
| q8_768_10k | recall_at_10 | ratio | 1 | 0.972 | 0.972 | 0.972 | rel: >= 0.953 (2% under 0.972) | pass |
| q8_768_10k | vadd_per_s | VADD/s | 65,017 | 12,293 | 3,312 | 12,202 | rel: >= 7,776 (25% under 10,368, recorded 12,202 scaled by host speed 0.85x (group)) | pass |
| q8_768_10k | vsim_p50_ms | ms | 2.73 | 0.215 | 0.401 | 0.261 | info | info |
| q8_768_10k | vsim_qps | q/s | 782.5 | 12,082 | 7,070 | 11,876 | rel: >= 7,568 (25% under 10,090, recorded 11,876 scaled by host speed 0.85x (group))<br>ratio: gain over v1.2.2 15.44x >= 7.74x (60% of recorded 12.89x) | pass<br>pass |
| q8_768_50k | bytes_per_vector | B | 3,168 | 1,255 | 1,526 | 1,255 | rel: <= 1,318 (5% over 1,255)<br>ratio: gain over v1.2.2 2.52x >= 1.51x (60% of recorded 2.52x) | pass<br>pass |
| q8_768_50k | recall_at_10 | ratio | 1 | 0.965 | 0.963 | 0.964 | rel: >= 0.945 (2% under 0.964) | pass |
| q8_768_50k | vadd_per_s | VADD/s | 93,559 | 9,199 | 3,137 | 8,636 | info | info |
| q8_768_50k | vsim_qps | q/s | 99.60 | 9,430 | 5,919 | 8,031 | info | info |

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
| migrate | migrate_ms | ms | 0.183 | 0.135 | 0.0952 | 0.105 | info | info |
| migrate | target_connections | connections | 2,000 | 1 | 1 | 1 | bound: <= 3 | pass |

## 12-search-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| cluster3 | peer_connections_max | connections | 2,000 | 7 | - | 1 | bound: <= 20.00 | pass |
| cluster3 | peer_kept_clients_max | clients | 0 | 8 | - | 2 | info | info |
| cluster3 | searches_per_s | searches/s | 3,884 | 7,636 | - | 5,772 | rel: >= 4,312 (25% under 5,749, recorded 5,772 scaled by host speed 1.00x (host)) | pass |
| cluster3 | searches_wrong_count | searches | 0 | 0 | - | 0 | bound: == 0 | pass |

## 13-cluster-reshard

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| reshard1000 | cluster_check_failed | - | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| reshard1000 | keys_after | keys | 3,000,000 | 3,000,000 | 3,000,000 | 3,000,000 | bound: == 3,000,000 | pass |
| reshard1000 | keys_moved | keys | 183,078 | 183,078 | 183,078 | 183,078 | bound: == 183,078 | pass |
| reshard1000 | load_s | s | 25.05 | 24.20 | 24.18 | 24.21 | info | info |
| reshard1000 | reshard_gate_s | s | 411.8 | 30.95 | 7.12 | - | vs_v1_2_2: 0.08x v1.2.2 <= 0.1x | pass |
| reshard1000 | reshard_s | s | 411.8 | 30.95 | 7.12 | 25.30 | info | info |

## 14-sinter-big-small

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | 1m_big_card | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| default | 1m_sdiff_small_big_ms | ms | 69.20 | 1.95 | 2.46 | 1.95 | rel: <= 3.9 (50% over 1.9, +2, recorded 1.95 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 35.45x >= 21.50x (60% of recorded 35.83x)<br>vs_redis: 0.79x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sdiff_small_big_reply | members | 1,999 | 1,999 | 1,999 | 1,999 | bound: == 1,999 | pass |
| default | 1m_sdiffstore_big_small_ms | ms | 267.2 | 125.4 | 277.5 | 253.6 | rel: <= 308.5 (25% over 246.8, recorded 253.6 scaled by host speed 1.03x (group)) | pass |
| default | 1m_sdiffstore_big_small_reply | members | 997,903 | 997,903 | 997,903 | 997,903 | bound: == 997,903 | pass |
| default | 1m_sinter_big_small_ms | ms | 89.95 | 2.15 | 2.3 | 2.33 | rel: <= 4.27 (50% over 2.27, +2, recorded 2.33 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 41.83x >= 24.66x (60% of recorded 41.11x)<br>vs_redis: 0.93x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sinter_big_small_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sinter_small_big_ms | ms | 68.69 | 2.06 | 2.29 | 2.09 | rel: <= 4.04 (50% over 2.04, +2, recorded 2.09 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 33.39x >= 19.93x (60% of recorded 33.21x)<br>vs_redis: 0.90x Redis <= 2x | pass<br>pass<br>pass |
| default | 1m_sinter_small_big_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sintercard_limit_ms | ms | 87.82 | 0.0761 | 0.0587 | 0.0547 | rel: <= 2.05 (50% over 0.0532, +2, recorded 0.0547 scaled by host speed 1.03x (group)) | pass |
| default | 1m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| default | 1m_sintercard_ms | ms | 86.43 | 0.29 | 0.447 | 0.184 | rel: <= 2.18 (50% over 0.179, +2, recorded 0.184 scaled by host speed 1.03x (group)) | pass |
| default | 1m_sintercard_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 1m_sinterstore_ms | ms | 86.79 | 0.405 | 0.859 | 0.3 | rel: <= 2.29 (50% over 0.292, +2, recorded 0.3 scaled by host speed 1.03x (group)) | pass |
| default | 1m_sinterstore_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| default | 5m_big_card | members | 5,000,000 | 5,000,000 | 5,000,000 | 5,000,000 | bound: == 5,000,000 | pass |
| default | 5m_sdiff_small_big_ms | ms | 440.7 | 2.14 | 3.73 | 2.03 | rel: <= 3.98 (50% over 1.98, +2, recorded 2.03 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 206.11x >= 132.00x (60% of recorded 220.01x)<br>vs_redis: 0.57x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sdiff_small_big_reply | members | 1,998 | 1,998 | 1,998 | 1,998 | bound: == 1,998 | pass |
| default | 5m_sdiffstore_big_small_ms | ms | 1,580 | 835.4 | 1,796 | 1,424 | rel: <= 1,732 (25% over 1,386, recorded 1,424 scaled by host speed 1.03x (group)) | pass |
| default | 5m_sdiffstore_big_small_reply | members | 4,997,902 | 4,997,902 | 4,997,902 | 4,997,902 | bound: == 4,997,902 | pass |
| default | 5m_sinter_big_small_ms | ms | 521.0 | 2.06 | 3.34 | 2.22 | rel: <= 4.16 (50% over 2.16, +2, recorded 2.22 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 252.60x >= 145.00x (60% of recorded 241.66x)<br>vs_redis: 0.62x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sinter_big_small_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sinter_small_big_ms | ms | 443.4 | 1.96 | 3.24 | 2.06 | rel: <= 4 (50% over 2, +2, recorded 2.06 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 225.96x >= 130.08x (60% of recorded 216.80x)<br>vs_redis: 0.61x Redis <= 2x | pass<br>pass<br>pass |
| default | 5m_sinter_small_big_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sintercard_limit_ms | ms | 518.8 | 0.0596 | 0.11 | 0.0539 | rel: <= 2.05 (50% over 0.0524, +2, recorded 0.0539 scaled by host speed 1.03x (group)) | pass |
| default | 5m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| default | 5m_sintercard_ms | ms | 519.6 | 0.292 | 1.45 | 0.223 | rel: <= 2.22 (50% over 0.217, +2, recorded 0.223 scaled by host speed 1.03x (group)) | pass |
| default | 5m_sintercard_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| default | 5m_sinterstore_ms | ms | 522.7 | 0.409 | 2.22 | 0.476 | rel: <= 2.46 (50% over 0.463, +2, recorded 0.476 scaled by host speed 1.03x (group)) | pass |
| default | 5m_sinterstore_reply | members | 2,098 | 2,098 | 2,098 | 2,098 | bound: == 2,098 | pass |
| n20m | 20m_big_card | members | 20,000,000 | 20,000,000 | 20,000,000 | 20,000,000 | bound: == 20,000,000 | pass |
| n20m | 20m_sdiff_small_big_ms | ms | 2,333 | 1.94 | 4.11 | 2.01 | rel: <= 3.93 (50% over 1.93, +2, recorded 2.01 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 1205.18x >= 733.04x (60% of recorded 1221.73x)<br>vs_redis: 0.47x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sdiff_small_big_reply | members | 1,999 | 1,999 | 1,999 | 1,999 | bound: == 1,999 | pass |
| n20m | 20m_sdiffstore_big_small_ms | ms | 7,463 | 4,281 | 7,838 | 6,899 | rel: <= 8,291 (25% over 6,633, recorded 6,899 scaled by host speed 1.04x (group)) | pass |
| n20m | 20m_sdiffstore_big_small_reply | members | 19,997,903 | 19,997,903 | 19,997,903 | 19,997,903 | bound: == 19,997,903 | pass |
| n20m | 20m_sinter_big_small_ms | ms | 2,461 | 2.22 | 3.61 | 2.29 | rel: <= 4.2 (50% over 2.2, +2, recorded 2.29 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 1107.33x >= 674.97x (60% of recorded 1124.96x)<br>vs_redis: 0.62x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sinter_big_small_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sinter_small_big_ms | ms | 2,337 | 2.08 | 3.52 | 2.1 | rel: <= 4.02 (50% over 2.02, +2, recorded 2.1 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 1121.72x >= 694.18x (60% of recorded 1156.97x)<br>vs_redis: 0.59x Redis <= 2x | pass<br>pass<br>pass |
| n20m | 20m_sinter_small_big_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sintercard_limit_ms | ms | 2,488 | 0.0739 | 0.12 | 0.0569 | rel: <= 2.05 (50% over 0.0547, +2, recorded 0.0569 scaled by host speed 1.04x (group)) | pass |
| n20m | 20m_sintercard_limit_reply | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n20m | 20m_sintercard_ms | ms | 2,486 | 0.337 | 1.68 | 0.296 | rel: <= 2.28 (50% over 0.285, +2, recorded 0.296 scaled by host speed 1.04x (group)) | pass |
| n20m | 20m_sintercard_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| n20m | 20m_sinterstore_ms | ms | 2,479 | 0.452 | 2.58 | 0.381 | rel: <= 2.37 (50% over 0.366, +2, recorded 0.381 scaled by host speed 1.04x (group)) | pass |
| n20m | 20m_sinterstore_reply | members | 2,097 | 2,097 | 2,097 | 2,097 | bound: == 2,097 | pass |
| sunion | sunion_ms | ms | 1,314 | 1,119 | 1,235 | 1,331 | rel: <= 1,631 (25% over 1,304, recorded 1,331 scaled by host speed 1.02x (host)) | pass |
| sunion | sunion_reply | members | 1,001,999 | 1,001,999 | 1,001,999 | 1,001,999 | bound: == 1,001,999 | pass |
| sunion | sunion_worst_sadd_ms | ms | 348.9 | 0.476 | 275.8 | 0.482 | bound: <= 20.00 | pass |

## 15-brpop-many-keys

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| c1000 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000 | jobs_per_s | jobs/s | 378.8 | 1,940 | 1,592 | 1,934 | rel: >= 1,741 (10% under 1,934)<br>ratio: gain over v1.2.2 5.12x >= 3.06x (60% of recorded 5.10x)<br>vs_redis: 0.82x Redis <= 1.5x | pass<br>pass<br>pass |
| c1000 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000 | ping_max_ms | ms | 1,077 | 20.74 | 33.38 | 37.72 | rel: <= 75.44 (100% over 37.72, Redis 33.38 + 10) | pass |
| c1000 | ping_p99_ms | ms | 179.3 | 5.06 | 25.36 | 5.21 | info | info |
| c1000x1 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000x1 | jobs_per_s | jobs/s | 1,941 | 1,952 | 1,837 | 1,950 | rel: >= 1,755 (10% under 1,950) | pass |
| c1000x1 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c1000x1 | ping_max_ms | ms | 2.73 | 2.53 | 12.56 | 1.91 | rel: <= 22.56 (50% over 1.91, Redis 12.56 + 10) | pass |
| c1000x1 | ping_p99_ms | ms | 0.711 | 0.524 | 6.64 | 0.407 | info | info |
| c4000 | blocked_after | clients | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c4000 | jobs_per_s | jobs/s | 26.57 | 1,916 | 1,010 | 1,924 | rel: >= 1,732 (10% under 1,924)<br>vs_redis: 0.53x Redis <= 1.5x | pass<br>pass |
| c4000 | lost | jobs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| c4000 | ping_max_ms | ms | 10,252 | 31.67 | 199.0 | 72.41 | rel: <= 209.0 (50% over 72.41, Redis 199.0 + 10) | pass |
| c4000 | ping_p99_ms | ms | 5,909 | 6.72 | 94.76 | 4.99 | info | info |

## 16-random-sample

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100 | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100 | hlen | fields | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n100 | hrandfield_10_us | us | 79.20 | 59.39 | 59.10 | 76.54 | rel: <= 151.8 (50% over 101.2, +20, recorded 76.54 scaled by host speed 0.76x (own-slower)) | pass |
| n100 | hrandfield_10_wv_us | us | 67.54 | 71.52 | 67.44 | 67.69 | rel: <= 101.1 (50% over 67.37, +20, recorded 67.69 scaled by host speed 1.00x (group)) | pass |
| n100 | hrandfield_1_us | us | 50.58 | 51.12 | 49.19 | 69.09 | rel: <= 103.1 (50% over 68.76, +20, recorded 69.09 scaled by host speed 1.00x (group)) | pass |
| n100 | hrandfield_m10_us | us | 59.32 | 58.93 | 58.59 | 58.77 | rel: <= 87.73 (50% over 58.48, +20, recorded 58.77 scaled by host speed 1.00x (group)) | pass |
| n100 | hrandfield_m1_us | us | 60.54 | 50.93 | 49.61 | 51.93 | rel: <= 77.53 (50% over 51.68, +20, recorded 51.93 scaled by host speed 1.00x (group)) | pass |
| n100 | hrandfield_none_us | us | 47.23 | 48.06 | 47.10 | 48.71 | rel: <= 72.72 (50% over 48.48, +20, recorded 48.71 scaled by host speed 1.00x (group)) | pass |
| n100 | zcard | members | 100.0 | 100.0 | 100.0 | 100.0 | bound: == 100.0 | pass |
| n100 | zrandmember_10_us | us | 58.86 | 58.88 | 58.98 | 59.50 | rel: <= 88.82 (50% over 59.21, +20, recorded 59.50 scaled by host speed 1.00x (group)) | pass |
| n100 | zrandmember_10_ws_us | us | 72.29 | 69.77 | 67.57 | 68.01 | rel: <= 101.5 (50% over 67.68, +20, recorded 68.01 scaled by host speed 1.00x (group)) | pass |
| n100 | zrandmember_1_us | us | 50.51 | 51.36 | 49.45 | 51.35 | rel: <= 76.66 (50% over 51.11, +20, recorded 51.35 scaled by host speed 1.00x (group)) | pass |
| n100 | zrandmember_m10_us | us | 69.73 | 61.32 | 58.65 | 58.91 | rel: <= 87.94 (50% over 58.63, +20, recorded 58.91 scaled by host speed 1.00x (group)) | pass |
| n100 | zrandmember_m1_us | us | 51.72 | 50.46 | 49.26 | 51.64 | rel: <= 77.09 (50% over 51.39, +20, recorded 51.64 scaled by host speed 1.00x (group)) | pass |
| n100 | zrandmember_none_us | us | 54.48 | 48.83 | 46.70 | 48.14 | rel: <= 71.87 (50% over 47.91, +20, recorded 48.14 scaled by host speed 1.00x (group)) | pass |
| n10k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n10k | hlen | fields | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | hrandfield_10_us | us | 71.64 | 58.52 | 76.65 | 63.16 | rel: <= 71.48 (50% over 47.65, +20, recorded 63.16 scaled by host speed 1.33x (group)) | pass |
| n10k | hrandfield_10_wv_us | us | 74.43 | 67.31 | 84.79 | 75.70 | rel: <= 113.2 (50% over 75.48, +20, recorded 75.70 scaled by host speed 1.00x (own-slower)) | pass |
| n10k | hrandfield_1_us | us | 58.44 | 65.14 | 62.95 | 69.71 | rel: <= 78.89 (50% over 52.59, +20, recorded 69.71 scaled by host speed 1.33x (group)) | pass |
| n10k | hrandfield_m10_us | us | 63.55 | 65.68 | 75.21 | 79.38 | rel: <= 120.1 (50% over 80.09, +20, recorded 79.38 scaled by host speed 0.99x (own-slower)) | pass |
| n10k | hrandfield_m1_us | us | 58.62 | 50.18 | 65.23 | 69.82 | rel: <= 112.7 (50% over 75.11, +20, recorded 69.82 scaled by host speed 0.93x (own-slower)) | pass |
| n10k | hrandfield_none_us | us | 47.29 | 47.46 | 62.37 | 47.95 | rel: <= 56.18 (50% over 36.18, +20, recorded 47.95 scaled by host speed 1.33x (group)) | pass |
| n10k | zcard | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | zrandmember_10_us | us | 83.15 | 57.58 | 75.44 | 71.55 | rel: <= 80.98 (50% over 53.98, +20, recorded 71.55 scaled by host speed 1.33x (group)) | pass |
| n10k | zrandmember_10_ws_us | us | 93.31 | 72.81 | 86.13 | 78.67 | rel: <= 89.04 (50% over 59.36, +20, recorded 78.67 scaled by host speed 1.33x (group)) | pass |
| n10k | zrandmember_1_us | us | 75.08 | 49.74 | 49.83 | 74.70 | rel: <= 84.53 (50% over 56.36, +20, recorded 74.70 scaled by host speed 1.33x (group)) | pass |
| n10k | zrandmember_m10_us | us | 80.87 | 57.58 | 75.64 | 74.28 | rel: <= 84.06 (50% over 56.04, +20, recorded 74.28 scaled by host speed 1.33x (group)) | pass |
| n10k | zrandmember_m1_us | us | 72.41 | 49.60 | 59.12 | 64.89 | rel: <= 73.43 (50% over 48.96, +20, recorded 64.89 scaled by host speed 1.33x (group)) | pass |
| n10k | zrandmember_none_us | us | 69.42 | 47.19 | 61.11 | 60.13 | rel: <= 68.05 (50% over 45.37, +20, recorded 60.13 scaled by host speed 1.33x (group)) | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | hlen | fields | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | hrandfield_10_us | us | 1,045 | 60.58 | 65.14 | 62.89 | rel: <= 91.90 (50% over 61.26, +20, recorded 62.89 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 17.25x >= 10.01x (60% of recorded 16.68x)<br>vs_redis: 0.93x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_10_wv_us | us | 1,071 | 90.86 | 72.86 | 69.82 | rel: <= 102.0 (50% over 68.02, +20, recorded 69.82 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 11.79x >= 9.54x (60% of recorded 15.91x)<br>vs_redis: 1.25x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_1_us | us | 988.6 | 49.50 | 66.37 | 50.94 | rel: <= 74.44 (50% over 49.63, +20, recorded 50.94 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 19.97x >= 12.91x (60% of recorded 21.52x)<br>vs_redis: 0.75x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_m10_us | us | 687.6 | 79.64 | 62.75 | 59.96 | rel: <= 87.61 (50% over 58.41, +20, recorded 59.96 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 8.63x >= 7.01x (60% of recorded 11.68x)<br>vs_redis: 1.27x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_m1_us | us | 675.7 | 68.69 | 49.77 | 51.03 | rel: <= 74.57 (50% over 49.71, +20, recorded 51.03 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 9.84x >= 8.06x (60% of recorded 13.43x)<br>vs_redis: 1.38x Redis <= 2x | pass<br>pass<br>pass |
| n1m | hrandfield_none_us | us | 47.87 | 46.44 | 49.17 | 48.56 | rel: <= 70.95 (50% over 47.30, +20, recorded 48.56 scaled by host speed 1.03x (own-capped))<br>vs_redis: 0.94x Redis <= 2x | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zrandmember_10_us | us | 6,403 | 78.64 | 64.76 | 1,852 | rel: <= 2,707 (50% over 1,805, +20, recorded 1,852 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 81.43x >= 2.09x (60% of recorded 3.48x) | pass<br>pass |
| n1m | zrandmember_10_ws_us | us | 6,275 | 66.33 | 75.29 | 1,820 | rel: <= 2,659 (50% over 1,773, +20, recorded 1,820 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 94.60x >= 2.16x (60% of recorded 3.60x) | pass<br>pass |
| n1m | zrandmember_1_us | us | 6,338 | 68.55 | 49.10 | 995.2 | rel: <= 1,454 (50% over 969.5, +20, recorded 995.2 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 92.46x >= 3.96x (60% of recorded 6.59x) | pass<br>pass |
| n1m | zrandmember_m10_us | us | 5,545 | 57.93 | 64.63 | 1,803 | rel: <= 2,635 (50% over 1,757, +20, recorded 1,803 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 95.71x >= 1.82x (60% of recorded 3.03x) | pass<br>pass |
| n1m | zrandmember_m1_us | us | 5,570 | 50.57 | 50.78 | 1,040 | rel: <= 1,519 (50% over 1,013, +20, recorded 1,040 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 110.14x >= 3.23x (60% of recorded 5.38x) | pass<br>pass |
| n1m | zrandmember_none_us | us | 5,419 | 65.39 | 46.67 | 1,121 | rel: <= 1,638 (50% over 1,092, +20, recorded 1,121 scaled by host speed 1.03x (group))<br>ratio: gain over v1.2.2 82.87x >= 3.00x (60% of recorded 5.00x) | pass<br>pass |

## 17-set-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| ints | bytes_per_member_10 | B | 67.58 | 14.79 | 8.76 | 14.78 | rel: <= 15.78 (5% over 14.78, +1)<br>ratio: gain over v1.2.2 4.57x >= 2.74x (60% of recorded 4.57x) | pass<br>pass |
| ints | bytes_per_member_100 | B | 47.43 | 3.51 | 2.81 | 3.51 | rel: <= 4.51 (5% over 3.51, +1)<br>ratio: gain over v1.2.2 13.52x >= 8.11x (60% of recorded 13.52x) | pass<br>pass |
| ints | bytes_per_member_1000 | B | 58.99 | 18.01 | 22.04 | 18.01 | rel: <= 19.01 (5% over 18.01, +1) | pass |
| ints | bytes_per_member_100000 | B | 46.28 | 13.77 | 28.83 | 13.77 | rel: <= 14.77 (5% over 13.77, +1) | pass |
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
| ints | load_1000000_s | s | 1.11 | 1.03 | 1.31 | 1.07 | info | info |
| ints | load_100000_s | s | 1.01 | 0.987 | 1.15 | 1.66 | info | info |
| ints | load_1000_s | s | 0.979 | 0.959 | 1.08 | 1.96 | info | info |
| ints | load_100_s | s | 0.95 | 0.895 | 0.941 | 1.22 | info | info |
| ints | load_10_s | s | 1.45 | 1.37 | 1.39 | 2.8 | info | info |
| ints | load_3000000_s | s | 3.33 | 3.13 | 4.17 | 3.18 | info | info |
| ints | load_3211264_s | s | 3.55 | 3.34 | 4.45 | 3.34 | info | info |
| ints | load_3211265_s | s | 3.61 | 3.3 | 4.35 | 3.37 | info | info |
| strings | bytes_per_member_10 | B | 75.58 | 31.78 | 24.76 | 31.78 | rel: <= 33.37 (5% over 31.78, +1)<br>ratio: gain over v1.2.2 2.38x >= 1.43x (60% of recorded 2.38x) | pass<br>pass |
| strings | bytes_per_member_100 | B | 55.43 | 20.09 | 18.49 | 20.09 | rel: <= 21.09 (5% over 20.09, +1)<br>ratio: gain over v1.2.2 2.76x >= 1.66x (60% of recorded 2.76x) | pass<br>pass |
| strings | bytes_per_member_1000 | B | 66.99 | 34.00 | 30.45 | 34.01 | rel: <= 35.71 (5% over 34.01, +1) | pass |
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
| strings | load_1000000_s | s | 1.21 | 1.22 | 1.43 | 1.23 | info | info |
| strings | load_100000_s | s | 1.12 | 1.14 | 1.28 | 2.54 | info | info |
| strings | load_1000_s | s | 1.08 | 1.1 | 1.12 | 2.41 | info | info |
| strings | load_100_s | s | 1.09 | 1.06 | 1.35 | 2.37 | info | info |
| strings | load_10_s | s | 1.5 | 1.53 | 1.51 | 3.25 | info | info |
| strings | load_3000000_s | s | 3.63 | 3.65 | 4.4 | 3.65 | info | info |
| strings | load_3211264_s | s | 3.9 | 3.91 | 4.77 | 3.87 | info | info |
| strings | load_3211265_s | s | 3.86 | 3.91 | 4.76 | 3.84 | info | info |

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
| packed | load_100000_s | s | 1.07 | 1.07 | 1.1 | 1.08 | info | info |
| packed | load_1000_s | s | 1.09 | 1.07 | 1.1 | 1.08 | info | info |
| packed | load_100_s | s | 1.1 | 1.09 | 1.12 | 1.09 | info | info |
| packed | load_10_s | s | 1.48 | 1.49 | 1.48 | 1.51 | info | info |
| plain | bytes_per_element_10 | B | 77.18 | 61.29 | 44.00 | 77.98 | rel: <= 81.88 (5% over 77.98, +1) | pass |
| plain | bytes_per_element_100 | B | 65.35 | 49.35 | 36.41 | 65.43 | rel: <= 68.70 (5% over 65.43, +1) | pass |
| plain | bytes_per_element_1000 | B | 64.15 | 48.15 | 34.61 | 64.16 | rel: <= 67.37 (5% over 64.16, +1) | pass |
| plain | bytes_per_element_100000 | B | 68.52 | 52.52 | 34.31 | 68.52 | rel: <= 71.95 (5% over 68.52, +1) | pass |
| plain | encoding_10 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| plain | encoding_100 | code | 2 | 5 | 2 | 5 | bound: == 5 | pass |
| plain | encoding_1000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| plain | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| plain | load_100000_s | s | 1.09 | 1.07 | 1.13 | 1.09 | info | info |
| plain | load_1000_s | s | 1.1 | 1.07 | 1.11 | 1.13 | info | info |
| plain | load_100_s | s | 1.21 | 1.18 | 1.22 | 1.22 | info | info |
| plain | load_10_s | s | 2.81 | 2.83 | 2.77 | 2.78 | info | info |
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
| short | load_100000_s | s | 1.01 | 0.989 | 1.03 | 0.987 | info | info |
| short | load_1000_s | s | 1.02 | 0.977 | 1.01 | 0.98 | info | info |
| short | load_100_s | s | 0.976 | 0.959 | 1.01 | 0.966 | info | info |
| short | load_10_s | s | 1.43 | 1.41 | 1.43 | 1.43 | info | info |

## 22-scan-large-count

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| t4 | dbsize | keys | 40,000 | 40,000 | 40,000 | 40,000 | bound: == 40,000 | pass |
| t4 | ping_max_ms | ms | 4.35 | 4.47 | 3.45 | 5.54 | info | info |
| t4 | ping_p99_ms | ms | 2.16 | 0.473 | 2.87 | 0.542 | rel: <= 1.54 (50% over 0.542, +1) | pass |
| t4 | scan_call_us | us | 651.5 | 141.2 | 694.6 | 144.1 | rel: <= 156.7 (25% over 125.3, +30, recorded 144.1 scaled by host speed 1.15x (group)) | pass |
| t4 | scan_calls | calls | 4 | 4 | 4 | 4 | info | info |
| t4 | scan_returned | keys | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| t4 | scan_server_us | us | 576.2 | 77.97 | 624.2 | 75.50 | rel: <= 95.70 (25% over 65.70, +30, recorded 75.50 scaled by host speed 1.15x (group))<br>ratio: gain over v1.2.2 7.39x >= 4.99x (60% of recorded 8.32x) | pass<br>pass |

## 23-pubsub-pattern-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| channel | delivered_per_s | msg/s | 1,511,334 | 1,583,103 | 1,446,106 | 1,468,950 | rel: >= 1,349,213 (10% under 1,499,126, recorded 1,468,950 scaled by host speed 1.02x (host))<br>vs_redis: 0.91x Redis <= 1.1x | pass<br>pass |
| channel | delivery_p99_ms | ms | 0.712 | 0.591 | 0.859 | 0.685 | rel: <= 1.68 (50% over 0.685, +1) | pass |
| channel | lost | messages | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| channel | published_per_s | req/s | 94,518 | 99,010 | 90,430 | 91,870 | info | info |
| pattern | delivered_per_s | msg/s | 1,274,278 | 1,589,355 | 1,418,465 | 1,467,643 | rel: >= 1,348,013 (10% under 1,497,792, recorded 1,467,643 scaled by host speed 1.02x (host))<br>vs_redis: 0.89x Redis <= 1.1x | pass<br>pass |
| pattern | delivery_p99_ms | ms | 0.776 | 0.571 | 0.9 | 0.765 | rel: <= 1.77 (50% over 0.765, +1) | pass |
| pattern | lost | messages | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| pattern | published_per_s | req/s | 78,740 | 98,458 | 87,758 | 90,840 | info | info |

## 24-snapshot-size

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| coll-default | keys | keys | 350,000 | 350,000 | 350,000 | 350,000 | info | info |
| coll-default | load_ms | ms | 1,105 | 1,004 | 505.9 | 1,004 | vs_v1_2_2: 0.91x v1.2.2 <= 1.5x | pass |
| coll-default | save_ms | ms | 910.2 | 916.2 | 1,089 | 803.0 | vs_v1_2_2: 1.01x v1.2.2 <= 2.5x | pass |
| coll-default | snapshot_mb | MB | 107.5 | 107.5 | 84.11 | 107.5 | vs_v1_2_2: 1.00x v1.2.2 <= 1.01x | pass |
| coll-yes | keys | keys | 350,000 | 350,000 | 350,000 | 350,000 | info | info |
| coll-yes | load_ms | ms | 1,105 | 1,104 | 508.9 | 1,205 | vs_v1_2_2: 1.00x v1.2.2 <= 1.5x | pass |
| coll-yes | save_ms | ms | 939.1 | 550.1 | 1,038 | 476.1 | vs_v1_2_2: 0.59x v1.2.2 <= 2.5x | pass |
| coll-yes | snapshot_mb | MB | 107.5 | 46.09 | 84.11 | 46.09 | ratio: gain over v1.2.2 2.33x >= 1.40x (60% of recorded 2.33x) | pass |
| issue-default | keys | keys | 6,000,000 | 6,000,000 | 6,000,000 | 6,000,000 | info | info |
| issue-default | load_ms | ms | 7,122 | 6,822 | 5,327 | 7,021 | vs_v1_2_2: 0.96x v1.2.2 <= 1.5x | pass |
| issue-default | save_ms | ms | 6,149 | 6,153 | 6,847 | 6,102 | vs_v1_2_2: 1.00x v1.2.2 <= 2.5x | pass |
| issue-default | snapshot_mb | MB | 1,007 | 1,007 | 213.8 | 1,007 | vs_v1_2_2: 1.00x v1.2.2 <= 1.01x | pass |
| issue-yes | keys | keys | 6,000,000 | 6,000,000 | 6,000,000 | 6,000,000 | info | info |
| issue-yes | load_ms | ms | 7,121 | 7,020 | 5,260 | 7,325 | vs_v1_2_2: 0.99x v1.2.2 <= 1.5x | pass |
| issue-yes | save_ms | ms | 6,201 | 1,163 | 6,728 | 1,375 | vs_v1_2_2: 0.19x v1.2.2 <= 2.5x | pass |
| issue-yes | snapshot_mb | MB | 1,007 | 49.46 | 213.8 | 49.47 | ratio: gain over v1.2.2 20.36x >= 12.21x (60% of recorded 20.35x)<br>vs_redis: 0.23x Redis <= 1.5x | pass<br>pass |

## 25-centrifuge-scripts-publish

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| publish | publish_8x16_per_s | calls/s | 1,391,513 | 1,459,152 | 1,259,839 | 1,554,222 | rel: >= 1,278,796 (10% under 1,420,884, recorded 1,554,222 scaled by host speed 0.91x (host))<br>vs_v1_2_2: 0.95x v1.2.2 <= 1.08x | pass<br>pass |
| publish | publish_p16_per_s | calls/s | 396,185 | 386,861 | 418,028 | 382,411 | rel: >= 314,643 (10% under 349,604, recorded 382,411 scaled by host speed 0.91x (host))<br>vs_v1_2_2: 1.02x v1.2.2 <= 1.05x | pass<br>pass |
| scripts | add_calls_per_s | calls/s | 44,995 | 67,853 | 60,128 | 50,280 | rel: >= 41,370 (10% under 45,967, recorded 50,280 scaled by host speed 0.91x (host))<br>vs_v1_2_2: 0.66x v1.2.2 <= 1.05x | pass<br>pass |
| scripts | history_calls_per_s | calls/s | 55,936 | 86,221 | 68,079 | 60,044 | rel: >= 49,403 (10% under 54,892, recorded 60,044 scaled by host speed 0.91x (host))<br>vs_v1_2_2: 0.65x v1.2.2 <= 1.05x | pass<br>pass |

## 26-vector-sets-ann

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| cohere768_100k | bytes_per_vector | B | 3,168 | 1,252 | 1,525 | 1,252 | rel: <= 1,315 (5% over 1,252)<br>vs_redis: 0.82x Redis <= 1x | pass<br>pass |
| cohere768_100k | ef | EF | 10.00 | 160.0 | 320.0 | 160.0 | info | info |
| cohere768_100k | recall_at_10 | ratio | 1 | 0.951 | 0.954 | 0.951 | bound: >= 0.95 | pass |
| cohere768_100k | rss_per_vector | B | 3,186 | 1,345 | 1,555 | 1,362 | info | info |
| cohere768_100k | vadd_per_s | VADD/s | 112,555 | 5,143 | 1,500 | 4,805 | rel: >= 4,300 (10% under 4,777, recorded 4,805 scaled by host speed 0.99x (group))<br>vs_redis: 0.29x Redis <= 0.5x | pass<br>pass |
| cohere768_100k | vsim_p99_ms_c1 | ms | 42.06 | 0.749 | 1.78 | 0.829 | info | info |
| cohere768_100k | vsim_p99_ms_c100 | ms | 3,477 | 32.93 | 102.7 | 36.04 | info | info |
| cohere768_100k | vsim_p99_ms_c16 | ms | 261.5 | 5.66 | 17.66 | 5.33 | info | info |
| cohere768_100k | vsim_qps_c1 | q/s | 25.40 | 1,635 | 723.2 | 1,535 | rel: >= 1,145 (25% under 1,526, recorded 1,535 scaled by host speed 0.99x (group)) | pass |
| cohere768_100k | vsim_qps_c100 | q/s | 65.70 | 4,577 | 1,831 | 4,424 | rel: >= 3,299 (25% under 4,399, recorded 4,424 scaled by host speed 0.99x (group)) | pass |
| cohere768_100k | vsim_qps_c16 | q/s | 71.89 | 4,546 | 1,856 | 4,465 | rel: >= 3,330 (25% under 4,440, recorded 4,465 scaled by host speed 0.99x (group)) | pass |
| glove100_100k | bytes_per_vector | B | 495.8 | 546.4 | 869.1 | 546.7 | rel: <= 574.0 (5% over 546.7)<br>vs_redis: 0.63x Redis <= 1x | pass<br>pass |
| glove100_100k | ef | EF | 10.00 | 320.0 | 640.0 | 320.0 | info | info |
| glove100_100k | recall_at_10 | ratio | 1 | 0.961 | 0.971 | 0.958 | bound: >= 0.95 | pass |
| glove100_100k | rss_per_vector | B | 514.2 | 620.6 | 888.9 | 615.8 | info | info |
| glove100_100k | vadd_per_s | VADD/s | 185,392 | 7,347 | 2,373 | 6,608 | rel: >= 5,934 (10% under 6,593, recorded 6,608 scaled by host speed 1.00x (group))<br>vs_redis: 0.32x Redis <= 0.5x | pass<br>pass |
| glove100_100k | vsim_p99_ms_c1 | ms | 13.00 | 0.794 | 2.38 | 0.877 | info | info |
| glove100_100k | vsim_p99_ms_c100 | ms | 944.8 | 32.64 | 152.4 | 36.15 | info | info |
| glove100_100k | vsim_p99_ms_c16 | ms | 102.2 | 7.37 | 23.05 | 7.01 | info | info |
| glove100_100k | vsim_qps_c1 | q/s | 85.04 | 1,551 | 607.7 | 1,325 | rel: >= 991.1 (25% under 1,321, recorded 1,325 scaled by host speed 1.00x (group)) | pass |
| glove100_100k | vsim_qps_c100 | q/s | 194.3 | 4,218 | 1,327 | 3,873 | rel: >= 2,898 (25% under 3,864, recorded 3,873 scaled by host speed 1.00x (group)) | pass |
| glove100_100k | vsim_qps_c16 | q/s | 199.9 | 4,096 | 1,372 | 3,803 | rel: >= 2,846 (25% under 3,794, recorded 3,803 scaled by host speed 1.00x (group)) | pass |

## 27-ratelimit-restarted

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| t2 | checks_per_s_bg0k | checks/s | 31,638 | 31,691 | 31,798 | 31,168 | rel: >= 29,455 (10% under 32,728, recorded 31,168 scaled by host speed 1.05x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | checks_per_s_bg100k | checks/s | 29,161 | 31,856 | 31,861 | 31,399 | rel: >= 29,674 (10% under 32,971, recorded 31,399 scaled by host speed 1.05x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | checks_per_s_bg50k | checks/s | 31,005 | 31,864 | 31,899 | 31,553 | rel: >= 29,819 (10% under 33,132, recorded 31,553 scaled by host speed 1.05x (group))<br>vs_redis: 1.00x Redis <= 1.05x | pass<br>pass |
| t2 | p99_ms_bg0k | ms | 0.122 | 0.083 | 0.128 | 0.218 | rel: <= 0.718 (100% over 0.218, +0.5) | pass |
| t2 | p99_ms_bg100k | ms | 2.21 | 0.071 | 0.087 | 0.19 | rel: <= 0.69 (100% over 0.19, +0.5)<br>vs_v1_2_2: 0.03x v1.2.2 <= 0.5x | pass<br>pass |
| t2 | p99_ms_bg50k | ms | 0.755 | 0.066 | 0.077 | 0.145 | rel: <= 0.645 (100% over 0.145, +0.5)<br>vs_v1_2_2: 0.09x v1.2.2 <= 0.5x | pass<br>pass |
| t2 | set_p100_per_s | SETs/s | 982,373 | 1,683,998 | 1,181,279 | 1,374,437 | rel: >= 1,298,907 (10% under 1,443,231, recorded 1,374,437 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 1.71x >= 0.89x (60% of recorded 1.48x) | pass<br>pass |
| t2 | set_p16_per_s | SETs/s | 825,877 | 1,223,774 | 815,238 | 1,056,867 | rel: >= 998,789 (10% under 1,109,766, recorded 1,056,867 scaled by host speed 1.05x (group))<br>ratio: gain over v1.2.2 1.48x >= 0.83x (60% of recorded 1.39x) | pass<br>pass |

## 28-ft-hnsw

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| beside | getset_ops_beside_build | ops/s | 77,747 | 89,830 | 2,314 | 86,892 | info | info |
| beside | getset_p99_ms_beside_build | ms | 0.735 | 0.647 | 21.12 | 0.655 | rel: <= 1.16 (50% over 0.655, +0.5)<br>vs_v1_2_2: 0.88x v1.2.2 <= 2x | pass<br>pass |
| beside | ingest_docs_per_s_beside | docs/s | 1,004 | 1,182 | 1,853 | 1,089 | info | info |
| beside | knn_p50_ms_beside_ingest | ms | 0.745 | 0.629 | 18.61 | 0.708 | rel: <= 0.92 (30% over 0.708, +0.2)<br>vs_v1_2_2: 0.84x v1.2.2 <= 2x | pass<br>pass |
| pipeline-n3 | acked_docs_per_s | docs/s | 1,688 | 5,289 | 4,530 | 4,163 | info | info |
| pipeline-n3 | build_docs_per_s | docs/s | 1,687 | 5,226 | 4,320 | 4,124 | rel: >= 3,864 (10% under 4,293, recorded 4,124 scaled by host speed 1.04x (group))<br>ratio: gain over v1.2.2 3.10x >= 1.53x (60% of recorded 2.55x)<br>vs_redis: 0.83x Redis <= 1.5x | pass<br>pass<br>pass |
| pipeline-n3 | knn_p99_ms_ef100 | ms | 0.575 | 0.562 | 0.649 | 0.71 | info | info |
| pipeline-n3 | knn_qps_ef100 | q/s | 2,099 | 2,315 | 1,862 | 2,005 | rel: >= 1,878 (10% under 2,087, recorded 2,005 scaled by host speed 1.04x (group)) | pass |
| pipeline-n3 | knn_recall_at_10 | ratio | 0.523 | 0.523 | 0.464 | 0.514 | rel: >= 0.504 (2% under 0.514) | pass |
| pipeline-n3 | rss_per_doc | B | 4,166 | 4,012 | 4,443 | 4,180 | rel: <= 4,389 (5% over 4,180) | pass |
| pipeline | acked_docs_per_s | docs/s | 1,654 | 1,937 | 4,320 | 1,629 | info | info |
| pipeline | build_docs_per_s | docs/s | 1,653 | 1,937 | 4,128 | 1,629 | rel: >= 1,492 (10% under 1,658, recorded 1,629 scaled by host speed 1.02x (group))<br>vs_v1_2_2: 0.85x v1.2.2 <= 1.05x | pass<br>pass |
| pipeline | knn_p99_ms_ef100 | ms | 0.57 | 0.542 | 0.641 | 0.68 | info | info |
| pipeline | knn_qps_ef100 | q/s | 2,116 | 2,123 | 1,884 | 2,094 | rel: >= 1,918 (10% under 2,131, recorded 2,094 scaled by host speed 1.02x (group)) | pass |
| pipeline | knn_recall_at_10 | ratio | 0.519 | 0.523 | 0.473 | 0.517 | rel: >= 0.506 (2% under 0.517) | pass |
| pipeline | rss_per_doc | B | 4,170 | 3,977 | 4,358 | 4,128 | rel: <= 4,334 (5% over 4,128) | pass |

## 29-unpipelined-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio1 | get_client_cpus | cpus | 1.36 | 1.44 | - | - | info | info |
| tokio1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | get_per_s | req/s | 110,240 | 112,991 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| tokio1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | incr_client_cpus | cpus | 1.34 | 1.41 | - | - | info | info |
| tokio1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | incr_per_s | req/s | 109,243 | 111,950 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| tokio1 | incr_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | pttl_client_cpus | cpus | 1.37 | 1.43 | - | - | info | info |
| tokio1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | pttl_per_s | req/s | 111,308 | 113,947 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| tokio1 | pttl_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | publish_client_cpus | cpus | 1.35 | 1.44 | - | - | info | info |
| tokio1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | publish_per_s | req/s | 111,475 | 116,342 | - | - | vs_v1_2_2: 0.96x v1.2.2 <= 1.05x | pass |
| tokio1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | set_client_cpus | cpus | 1.33 | 1.4 | - | - | info | info |
| tokio1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | set_per_s | req/s | 108,367 | 111,212 | - | - | vs_v1_2_2: 0.97x v1.2.2 <= 1.05x | pass |
| tokio1 | set_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio2 | get_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | get_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | get_per_s | req/s | 183,239 | 186,200 | - | - | info | info |
| tokio2 | get_server_cpus | cpus | 1.83 | 1.84 | - | - | info | info |
| tokio2 | incr_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | incr_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | incr_per_s | req/s | 186,864 | 186,687 | - | - | info | info |
| tokio2 | incr_server_cpus | cpus | 1.86 | 1.85 | - | - | info | info |
| tokio2 | pttl_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | pttl_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | pttl_per_s | req/s | 184,442 | 187,294 | - | - | info | info |
| tokio2 | pttl_server_cpus | cpus | 1.82 | 1.83 | - | - | info | info |
| tokio2 | publish_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | publish_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | publish_per_s | req/s | 187,146 | 186,598 | - | - | info | info |
| tokio2 | publish_server_cpus | cpus | 1.83 | 1.82 | - | - | info | info |
| tokio2 | set_client_cpus | cpus | 2 | 2 | - | - | info | info |
| tokio2 | set_client_limited | flag | 1 | 1 | - | - | info | info |
| tokio2 | set_per_s | req/s | 186,059 | 186,357 | - | - | info | info |
| tokio2 | set_server_cpus | cpus | 1.86 | 1.86 | - | - | info | info |
| uring1 | get_client_cpus | cpus | 1.38 | 1.41 | - | - | info | info |
| uring1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | get_per_s | req/s | 145,763 | 143,384 | - | - | vs_v1_2_2: 1.02x v1.2.2 <= 1.05x | pass |
| uring1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | incr_client_cpus | cpus | 1.4 | 1.38 | - | - | info | info |
| uring1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | incr_per_s | req/s | 144,335 | 147,482 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring1 | incr_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | pttl_client_cpus | cpus | 1.37 | 1.41 | - | - | info | info |
| uring1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | pttl_per_s | req/s | 146,972 | 148,544 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| uring1 | pttl_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | publish_client_cpus | cpus | 1.39 | 1.42 | - | - | info | info |
| uring1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | publish_per_s | req/s | 148,814 | 151,564 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | set_client_cpus | cpus | 1.36 | 1.36 | - | - | info | info |
| uring1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | set_per_s | req/s | 142,694 | 141,990 | - | - | vs_v1_2_2: 1.00x v1.2.2 <= 1.05x | pass |
| uring1 | set_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring2 | get_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | get_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | get_per_s | req/s | 164,401 | 182,379 | - | - | info | info |
| uring2 | get_server_cpus | cpus | 1.93 | 1.95 | - | - | info | info |
| uring2 | incr_client_cpus | cpus | 1.99 | 2 | - | - | info | info |
| uring2 | incr_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | incr_per_s | req/s | 166,396 | 183,447 | - | - | info | info |
| uring2 | incr_server_cpus | cpus | 1.94 | 1.95 | - | - | info | info |
| uring2 | pttl_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | pttl_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | pttl_per_s | req/s | 165,576 | 183,983 | - | - | info | info |
| uring2 | pttl_server_cpus | cpus | 1.92 | 1.95 | - | - | info | info |
| uring2 | publish_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | publish_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | publish_per_s | req/s | 166,649 | 184,010 | - | - | info | info |
| uring2 | publish_server_cpus | cpus | 1.93 | 1.94 | - | - | info | info |
| uring2 | set_client_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | set_client_limited | flag | 1 | 1 | - | - | info | info |
| uring2 | set_per_s | req/s | 165,222 | 181,892 | - | - | info | info |
| uring2 | set_server_cpus | cpus | 1.94 | 1.96 | - | - | info | info |

## 30-script-call-cost

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| scripts | lock_calls_per_s | calls/s | 100,316 | 106,944 | 118,263 | 111,013 | rel: >= 96,572 (10% under 107,303, recorded 111,013 scaled by host speed 0.97x (group)) | pass |
| scripts | lock_cpu_us_per_call | us | 9.97 | 9.37 | 8.44 | 9.01 | rel: <= 10.25 (10% over 9.32, recorded 9.01 scaled by host speed 0.97x (group))<br>vs_v1_2_2: 0.94x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | lock_tag_calls_per_s | calls/s | 99,199 | 102,617 | 112,020 | 106,473 | rel: >= 92,623 (10% under 102,915, recorded 106,473 scaled by host speed 0.97x (group)) | pass |
| scripts | lock_tag_cpu_us_per_call | us | 10.09 | 9.76 | 8.93 | 9.4 | rel: <= 10.70 (10% over 9.73, recorded 9.4 scaled by host speed 0.97x (group))<br>vs_v1_2_2: 0.97x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | return1_calls_per_s | calls/s | 118,937 | 133,392 | 142,540 | 125,187 | rel: >= 108,902 (10% under 121,003, recorded 125,187 scaled by host speed 0.97x (group)) | pass |
| scripts | return1_cpu_us_per_call | us | 8.42 | 7.52 | 7.01 | 8 | rel: <= 9.1 (10% over 8.27, recorded 8 scaled by host speed 0.97x (group))<br>vs_v1_2_2: 0.89x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | return1_tag_calls_per_s | calls/s | 114,235 | 127,578 | 134,898 | 116,000 | rel: >= 100,911 (10% under 112,123, recorded 116,000 scaled by host speed 0.97x (group)) | pass |
| scripts | return1_tag_cpu_us_per_call | us | 8.76 | 7.86 | 7.41 | 8.65 | rel: <= 9.85 (10% over 8.95, recorded 8.65 scaled by host speed 0.97x (group))<br>vs_v1_2_2: 0.90x v1.2.2 <= 1.03x | pass<br>pass |
| scripts | tyk_calls_per_s | calls/s | 60,169 | 66,943 | 76,542 | 79,574 | rel: >= 69,223 (10% under 76,914, recorded 79,574 scaled by host speed 0.97x (group)) | cleared |
| scripts | tyk_cpu_us_per_call | us | 16.62 | 14.96 | 13.08 | 12.60 | rel: <= 14.34 (10% over 13.03, recorded 12.60 scaled by host speed 0.97x (group))<br>vs_v1_2_2: 0.90x v1.2.2 <= 0.93x | cleared<br>pass |
| scripts | tyk_tag_calls_per_s | calls/s | 56,254 | 68,017 | 75,526 | 74,439 | rel: >= 64,756 (10% under 71,951, recorded 74,439 scaled by host speed 0.97x (group)) | pass |
| scripts | tyk_tag_cpu_us_per_call | us | 17.77 | 14.72 | 13.24 | 13.47 | rel: <= 15.32 (10% over 13.93, recorded 13.47 scaled by host speed 0.97x (group))<br>vs_v1_2_2: 0.83x v1.2.2 <= 0.93x | pass<br>pass |

## 32-default-threads

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| shared | default_threads | threads | 2 | 2 | - | 2 | info | info |
| shared | get_c50_rps_best | req/s | 122,615 | 138,732 | - | 118,506 | info | info |
| shared | get_c50_rps_best_threads | threads | 1 | 1 | - | 1 | info | info |
| shared | get_c50_rps_default | req/s | 101,264 | 130,354 | - | 103,748 | info | info |
| shared | get_c50_rps_default_vs_best | ratio | 0.826 | 0.94 | - | 0.875 | info | info |
| shared | pubsub_lost | messages | 0 | 0 | - | 0 | bound: == 0 | pass |
| shared | pubsub_per_s_best | msg/s | 1,256,839 | 1,625,319 | - | 1,441,490 | info | info |
| shared | pubsub_per_s_best_threads | threads | 2 | 2 | - | 2 | info | info |
| shared | pubsub_per_s_default | msg/s | 1,340,840 | 1,601,941 | - | 1,513,947 | info | info |
| shared | pubsub_per_s_default_vs_best | ratio | 1.07 | 0.986 | - | 1.05 | info | info |
| shared | set_p16_rps_best | req/s | 1,283,469 | 1,341,412 | - | 1,078,546 | info | info |
| shared | set_p16_rps_best_threads | threads | 2 | 2 | - | 1 | info | info |
| shared | set_p16_rps_default | req/s | 1,353,558 | 1,297,400 | - | 1,298,379 | info | info |
| shared | set_p16_rps_default_vs_best | ratio | 1.05 | 0.967 | - | 1.2 | info | info |
| shared | xadd5_rps_best | req/s | 443,261 | 624,283 | - | 597,641 | info | info |
| shared | xadd5_rps_best_threads | threads | 1 | 1 | - | 1 | info | info |
| shared | xadd5_rps_default | req/s | 311,616 | 570,056 | - | 559,162 | info | info |
| shared | xadd5_rps_default_vs_best | ratio | 0.703 | 0.913 | - | 0.936 | info | info |

## 33-ft-aggregate-groupby

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| docs2m | avg_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | avg_ms | ms | 3,539 | 1,080 | - | 1,033 | rel: <= 1,120 (10% over 1,018, recorded 1,033 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 3.28x >= 2.08x (60% of recorded 3.47x) | pass<br>pass |
| docs2m | bytes_per_doc | B | 1,366 | 614.1 | - | 640.9 | info | info |
| docs2m | count_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | count_ms | ms | 3,147 | 936.1 | - | 913.2 | rel: <= 990.7 (10% over 900.6, recorded 913.2 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 3.36x >= 2.09x (60% of recorded 3.48x) | pass<br>pass |
| docs2m | filtered_groups | groups | 10.00 | 1,000 | - | 1,000 | bound: == 1,000 | pass |
| docs2m | filtered_ms | ms | 1,165 | 348.2 | - | 358.1 | rel: <= 388.5 (10% over 353.2, recorded 358.1 scaled by host speed 1.01x (group))<br>ratio: gain over v1.2.2 3.35x >= 1.99x (60% of recorded 3.31x) | pass<br>pass |
| docs2m | load_s | s | 33.20 | 32.23 | - | 31.57 | info | info |
| docs2m | postings_ids_mib | MiB | 188.9 | 146.1 | - | 122.4 | info | info |
| docs2m | postings_numeric_mib | MiB | 94.04 | 94.04 | - | 94.04 | info | info |
| docs2m | postings_tag_mib | MiB | 282.5 | 214.6 | - | 198.6 | info | info |
| docs2m | rss_loaded_mib | MiB | 3,349 | 1,368 | - | 1,488 | rel: <= 1,563 (5% over 1,488)<br>ratio: gain over v1.2.2 2.45x >= 1.31x (60% of recorded 2.18x) | pass<br>pass |
| docs2m | rss_peak_load_mib | MiB | 3,407 | 1,436 | - | 1,509 | info | info |
| docs2m | rss_peak_mib | MiB | 4,901 | 1,451 | - | 1,543 | rel: <= 1,697 (10% over 1,543)<br>ratio: gain over v1.2.2 3.38x >= 1.86x (60% of recorded 3.10x) | pass<br>pass |
| docs2m | text_docs_mib | MiB | 54.89 | 54.89 | - | 54.89 | info | info |
| docs2m | text_postings_mib | MiB | 335.9 | 0.25 | - | 0.25 | info | info |
| docs2m | text_terms_mib | MiB | 125.8 | 173.8 | - | 157.8 | info | info |
| docs2m | used_memory_mib | MiB | 2,607 | 1,173 | - | 1,224 | rel: <= 1,285 (5% over 1,224)<br>ratio: gain over v1.2.2 2.22x >= 1.28x (60% of recorded 2.13x) | pass<br>pass |

## 35-tokio-pipelined-reads

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | set_1k_p16_per_s | req/s | 284,745 | 591,230 | - | 587,037 | rel: >= 525,427 (10% under 583,808, recorded 587,037 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 2.08x >= 1.22x (60% of recorded 2.04x) | pass<br>pass |
| tokio | set_4k_p32_per_s | req/s | 95,774 | 250,259 | - | 235,149 | rel: >= 210,470 (10% under 233,856, recorded 235,149 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 2.61x >= 1.47x (60% of recorded 2.44x) | pass<br>pass |
| tokio | small_rcvbuf_pipeline_ok | flag | 0 | 1 | - | 1 | bound: >= 1 | pass |
| tokio | small_rcvbuf_pipeline_s | s | 20.02 | 0.132 | - | 0.133 | info | info |

## 37-zrandmember-by-count

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | c1000_srv_us | us | 407.4 | 131.9 | 451.7 | 86.93 | rel: <= 169.9 (100% over 84.97, +3, recorded 86.93 scaled by host speed 1.02x (group))<br>vs_redis: 0.29x Redis <= 3x | pass<br>pass |
| n100k | c1000_us | us | 1,201 | 933.1 | 1,243 | 788.9 | rel: <= 1,157 (50% over 771.1, +20, recorded 788.9 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 1.29x >= 0.84x (60% of recorded 1.40x) | pass<br>pass |
| n100k | c1000_ws_srv_us | us | 543.2 | 158.9 | 484.0 | 131.9 | rel: <= 257.9 (100% over 128.9, +3, recorded 131.9 scaled by host speed 1.02x (group))<br>vs_redis: 0.33x Redis <= 3x | pass<br>pass |
| n100k | c1000_ws_us | us | 2,131 | 1,724 | 2,022 | 1,469 | rel: <= 2,154 (50% over 1,436, +20, recorded 1,469 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 1.24x >= 0.79x (60% of recorded 1.32x) | pass<br>pass |
| n100k | c10_srv_us | us | 253.0 | 1.64 | 5.92 | 1.29 | rel: <= 4.26 (100% over 1.26, +3, recorded 1.29 scaled by host speed 1.02x (group))<br>vs_redis: 0.28x Redis <= 3x | pass<br>pass |
| n100k | c10_us | us | 322.0 | 61.09 | 62.28 | 56.75 | rel: <= 83.20 (50% over 55.47, +20, recorded 56.75 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 5.27x >= 3.51x (60% of recorded 5.84x) | pass<br>pass |
| n100k | c10_ws_srv_us | us | 254.5 | 1.99 | 6.34 | 2.03 | rel: <= 4.98 (100% over 1.98, +3, recorded 2.03 scaled by host speed 1.02x (group))<br>vs_redis: 0.31x Redis <= 3x | pass<br>pass |
| n100k | c10_ws_us | us | 332.0 | 73.00 | 71.82 | 64.86 | rel: <= 95.09 (50% over 63.40, +20, recorded 64.86 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 4.55x >= 3.14x (60% of recorded 5.23x) | pass<br>pass |
| n100k | c1_srv_us | us | 252.1 | 0.163 | 0.897 | 0.487 | rel: <= 3.48 (100% over 0.476, +3, recorded 0.487 scaled by host speed 1.02x (group)) | pass |
| n100k | c1_us | us | 313.8 | 51.83 | 50.11 | 49.31 | rel: <= 72.30 (50% over 48.20, +20, recorded 49.31 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 6.05x >= 3.91x (60% of recorded 6.52x) | pass<br>pass |
| n100k | c1_ws_srv_us | us | 252.2 | 0.247 | 0.907 | 1 | rel: <= 3.98 (100% over 0.981, +3, recorded 1 scaled by host speed 1.02x (group)) | pass |
| n100k | c1_ws_us | us | 316.0 | 53.76 | 51.56 | 56.31 | rel: <= 82.55 (50% over 55.04, +20, recorded 56.31 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 5.88x >= 3.45x (60% of recorded 5.75x) | pass<br>pass |
| n100k | m1000_srv_us | us | 376.2 | 134.3 | 335.4 | 128.4 | rel: <= 251.0 (100% over 125.5, +3, recorded 128.4 scaled by host speed 1.02x (group))<br>vs_redis: 0.40x Redis <= 3x | pass<br>pass |
| n100k | m1000_us | us | 1,192 | 984.2 | 1,149 | 833.2 | rel: <= 1,222 (50% over 814.4, +20, recorded 833.2 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 1.21x >= 0.76x (60% of recorded 1.27x) | pass<br>pass |
| n100k | m1000_ws_srv_us | us | 518.1 | 203.1 | 394.2 | 207.8 | rel: <= 406.2 (100% over 203.1, +3, recorded 207.8 scaled by host speed 1.02x (group))<br>vs_redis: 0.52x Redis <= 3x | pass<br>pass |
| n100k | m1000_ws_us | us | 2,133 | 1,801 | 1,963 | 1,547 | rel: <= 2,268 (50% over 1,512, +20, recorded 1,547 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 1.18x >= 0.73x (60% of recorded 1.21x) | pass<br>pass |
| n100k | m10_srv_us | us | 233.1 | 1.4 | 4.46 | 2.33 | rel: <= 5.28 (100% over 2.28, +3, recorded 2.33 scaled by host speed 1.02x (group))<br>vs_redis: 0.31x Redis <= 3x | pass<br>pass |
| n100k | m10_us | us | 343.6 | 60.04 | 61.22 | 60.31 | rel: <= 88.42 (50% over 58.95, +20, recorded 60.31 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 5.72x >= 3.01x (60% of recorded 5.02x) | pass<br>pass |
| n100k | m10_ws_srv_us | us | 226.7 | 2.39 | 4.59 | 2.84 | rel: <= 5.77 (100% over 2.77, +3, recorded 2.84 scaled by host speed 1.02x (group))<br>vs_redis: 0.52x Redis <= 3x | pass<br>pass |
| n100k | m10_ws_us | us | 304.2 | 69.77 | 70.15 | 68.73 | rel: <= 100.8 (50% over 67.18, +20, recorded 68.73 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 4.36x >= 2.68x (60% of recorded 4.47x) | pass<br>pass |
| n100k | none_srv_us | us | 222.9 | 0.03 | 1.5 | 0.06 | rel: <= 3.06 (100% over 0.0586, +3, recorded 0.06 scaled by host speed 1.02x (group)) | pass |
| n100k | none_us | us | 282.1 | 51.44 | 47.52 | 46.79 | rel: <= 68.60 (50% over 45.74, +20, recorded 46.79 scaled by host speed 1.02x (group))<br>ratio: gain over v1.2.2 5.48x >= 3.70x (60% of recorded 6.16x) | pass<br>pass |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n1k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1k | c1000_srv_us | us | 70.86 | 16.50 | 46.97 | 14.76 | rel: <= 29.51 (100% over 14.76, +3, host speed 1.00x (own-capped)) | pass |
| n1k | c1000_us | us | 880.6 | 802.1 | 835.8 | 700.2 | rel: <= 1,441 (50% over 960.7, +20, recorded 700.2 scaled by host speed 0.73x (group)) | pass |
| n1k | c1000_ws_srv_us | us | 153.1 | 30.97 | 71.46 | 26.08 | rel: <= 52.17 (100% over 26.08, +3, host speed 1.00x (own-capped)) | pass |
| n1k | c1000_ws_us | us | 1,703 | 1,585 | 1,611 | 1,338 | rel: <= 2,753 (50% over 1,835, +20, recorded 1,338 scaled by host speed 0.73x (group)) | pass |
| n1k | c10_srv_us | us | 4.55 | 1.01 | 3.13 | 1.01 | rel: <= 4.39 (100% over 1.39, +3, recorded 1.01 scaled by host speed 0.73x (group)) | pass |
| n1k | c10_us | us | 75.90 | 57.33 | 60.26 | 55.14 | rel: <= 113.5 (50% over 75.65, +20, recorded 55.14 scaled by host speed 0.73x (group)) | pass |
| n1k | c10_ws_srv_us | us | 6.35 | 1.02 | 3.79 | 1.14 | rel: <= 4.57 (100% over 1.57, +3, recorded 1.14 scaled by host speed 0.73x (group)) | pass |
| n1k | c10_ws_us | us | 91.71 | 66.24 | 70.64 | 62.99 | rel: <= 129.6 (50% over 86.42, +20, recorded 62.99 scaled by host speed 0.73x (group)) | pass |
| n1k | c1_srv_us | us | 4.1 | 0.024 | 0.477 | 0.09 | rel: <= 3.12 (100% over 0.123, +3, recorded 0.09 scaled by host speed 0.73x (group)) | pass |
| n1k | c1_us | us | 72.91 | 49.81 | 49.80 | 48.83 | rel: <= 100.5 (50% over 67.00, +20, recorded 48.83 scaled by host speed 0.73x (group)) | pass |
| n1k | c1_ws_srv_us | us | 4.14 | 0.031 | 0.597 | 0.171 | rel: <= 3.23 (100% over 0.235, +3, recorded 0.171 scaled by host speed 0.73x (group)) | pass |
| n1k | c1_ws_us | us | 75.50 | 52.10 | 51.93 | 50.56 | rel: <= 104.1 (50% over 69.37, +20, recorded 50.56 scaled by host speed 0.73x (group)) | pass |
| n1k | m1000_srv_us | us | 69.27 | 66.90 | 160.6 | 66.41 | rel: <= 134.6 (100% over 67.29, +3, recorded 66.41 scaled by host speed 0.99x (own-capped)) | pass |
| n1k | m1000_us | us | 903.5 | 876.1 | 994.2 | 743.9 | rel: <= 1,531 (50% over 1,021, +20, recorded 743.9 scaled by host speed 0.73x (group)) | pass |
| n1k | m1000_ws_srv_us | us | 154.8 | 59.77 | 188.4 | 78.68 | rel: <= 161.6 (100% over 80.82, +3, recorded 78.68 scaled by host speed 0.97x (own-capped)) | pass |
| n1k | m1000_ws_us | us | 1,728 | 1,628 | 1,775 | 1,390 | rel: <= 2,861 (50% over 1,908, +20, recorded 1,390 scaled by host speed 0.73x (group)) | pass |
| n1k | m10_srv_us | us | 4.96 | 0.361 | 3.14 | 0.985 | rel: <= 4.35 (100% over 1.35, +3, recorded 0.985 scaled by host speed 0.73x (group)) | pass |
| n1k | m10_us | us | 81.05 | 59.23 | 73.88 | 55.36 | rel: <= 113.9 (50% over 75.95, +20, recorded 55.36 scaled by host speed 0.73x (group)) | pass |
| n1k | m10_ws_srv_us | us | 6.2 | 0.96 | 3.54 | 1.01 | rel: <= 4.39 (100% over 1.39, +3, recorded 1.01 scaled by host speed 0.73x (group)) | pass |
| n1k | m10_ws_us | us | 91.17 | 66.85 | 83.28 | 62.61 | rel: <= 128.9 (50% over 85.91, +20, recorded 62.61 scaled by host speed 0.73x (group)) | pass |
| n1k | none_srv_us | us | 3.14 | 0.008 | 0.421 | 0.011 | rel: <= 3.02 (100% over 0.0151, +3, recorded 0.011 scaled by host speed 0.73x (group)) | pass |
| n1k | none_us | us | 68.13 | 47.25 | 46.46 | 47.30 | rel: <= 97.35 (50% over 64.90, +20, recorded 47.30 scaled by host speed 0.73x (group)) | pass |
| n1k | zcard | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | c1000_srv_us | us | 6,560 | 166.6 | 619.7 | 158.9 | rel: <= 377.2 (100% over 188.6, +3, recorded 158.9 scaled by host speed 0.84x (group))<br>vs_redis: 0.27x Redis <= 3x | pass<br>pass |
| n1m | c1000_us | us | 7,421 | 960.1 | 1,450 | 858.4 | rel: <= 1,528 (50% over 1,019, +20, recorded 858.4 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 7.73x >= 4.50x (60% of recorded 7.50x) | pass<br>pass |
| n1m | c1000_ws_srv_us | us | 6,880 | 176.2 | 667.4 | 215.7 | rel: <= 511.9 (100% over 255.9, +3, recorded 215.7 scaled by host speed 0.84x (group))<br>vs_redis: 0.26x Redis <= 3x | pass<br>pass |
| n1m | c1000_ws_us | us | 8,477 | 1,699 | 2,247 | 1,548 | rel: <= 2,755 (50% over 1,837, +20, recorded 1,548 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 4.99x >= 3.22x (60% of recorded 5.37x) | pass<br>pass |
| n1m | c10_srv_us | us | 6,450 | 1.96 | 7.63 | 3.18 | rel: <= 7.55 (100% over 3.77, +3, recorded 3.18 scaled by host speed 0.84x (group))<br>vs_redis: 0.26x Redis <= 3x | pass<br>pass |
| n1m | c10_us | us | 6,610 | 58.47 | 63.80 | 66.32 | rel: <= 118.0 (50% over 78.69, +20, recorded 66.32 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 113.04x >= 48.90x (60% of recorded 81.50x) | pass<br>pass |
| n1m | c10_ws_srv_us | us | 6,352 | 2.14 | 7.87 | 3.94 | rel: <= 9.35 (100% over 4.68, +3, recorded 3.94 scaled by host speed 0.84x (group))<br>vs_redis: 0.27x Redis <= 3x | pass<br>pass |
| n1m | c10_ws_us | us | 6,506 | 67.17 | 73.54 | 73.77 | rel: <= 131.3 (50% over 87.53, +20, recorded 73.77 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 96.85x >= 46.62x (60% of recorded 77.70x) | pass<br>pass |
| n1m | c1_srv_us | us | 6,706 | 0.5 | 1.04 | 1.11 | rel: <= 4.31 (100% over 1.31, +3, recorded 1.11 scaled by host speed 0.84x (group)) | pass |
| n1m | c1_us | us | 6,853 | 49.85 | 49.75 | 56.75 | rel: <= 101.0 (50% over 67.34, +20, recorded 56.75 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 137.49x >= 55.26x (60% of recorded 92.10x) | pass<br>pass |
| n1m | c1_ws_srv_us | us | 6,648 | 0.66 | 1.09 | 1.43 | rel: <= 4.7 (100% over 1.7, +3, recorded 1.43 scaled by host speed 0.84x (group)) | pass |
| n1m | c1_ws_us | us | 6,795 | 52.61 | 51.41 | 61.75 | rel: <= 109.9 (50% over 73.27, +20, recorded 61.75 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 129.15x >= 52.69x (60% of recorded 87.81x) | pass<br>pass |
| n1m | m1000_srv_us | us | 5,870 | 159.0 | 548.6 | 242.6 | rel: <= 575.7 (100% over 287.8, +3, recorded 242.6 scaled by host speed 0.84x (group))<br>vs_redis: 0.29x Redis <= 3x | pass<br>pass |
| n1m | m1000_us | us | 6,756 | 972.8 | 1,368 | 943.7 | rel: <= 1,680 (50% over 1,120, +20, recorded 943.7 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 6.94x >= 3.71x (60% of recorded 6.18x) | pass<br>pass |
| n1m | m1000_ws_srv_us | us | 6,320 | 252.9 | 584.2 | 327.5 | rel: <= 777.2 (100% over 388.6, +3, recorded 327.5 scaled by host speed 0.84x (group))<br>vs_redis: 0.43x Redis <= 3x | pass<br>pass |
| n1m | m1000_ws_us | us | 7,987 | 1,853 | 2,160 | 1,640 | rel: <= 2,919 (50% over 1,946, +20, recorded 1,640 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 4.31x >= 2.60x (60% of recorded 4.34x) | pass<br>pass |
| n1m | m10_srv_us | us | 5,388 | 1.75 | 6.71 | 3.15 | rel: <= 7.47 (100% over 3.73, +3, recorded 3.15 scaled by host speed 0.84x (group))<br>vs_redis: 0.26x Redis <= 3x | pass<br>pass |
| n1m | m10_us | us | 5,520 | 58.81 | 64.87 | 58.31 | rel: <= 103.8 (50% over 69.19, +20, recorded 58.31 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 93.87x >= 47.87x (60% of recorded 79.78x) | pass<br>pass |
| n1m | m10_ws_srv_us | us | 5,512 | 2.72 | 6.89 | 5.7 | rel: <= 13.53 (100% over 6.76, +3, recorded 5.7 scaled by host speed 0.84x (group))<br>vs_redis: 0.39x Redis <= 3x | pass<br>pass |
| n1m | m10_ws_us | us | 5,663 | 68.85 | 73.31 | 83.89 | rel: <= 149.3 (50% over 99.55, +20, recorded 83.89 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 82.24x >= 31.93x (60% of recorded 53.22x) | pass<br>pass |
| n1m | none_srv_us | us | 5,506 | 0.167 | 0.913 | 1.02 | rel: <= 4.21 (100% over 1.21, +3, recorded 1.02 scaled by host speed 0.84x (group)) | pass |
| n1m | none_us | us | 5,701 | 47.38 | 47.06 | 54.67 | rel: <= 97.31 (50% over 64.88, +20, recorded 54.67 scaled by host speed 0.84x (group))<br>ratio: gain over v1.2.2 120.32x >= 51.78x (60% of recorded 86.30x) | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |

## 45-json-embedding-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| flat | bytes_per_doc | B | 118,385 | 13,686 | 27,651 | 13,540 | rel: <= 14,217 (5% over 13,540)<br>ratio: gain over v1.2.2 8.65x >= 5.25x (60% of recorded 8.74x)<br>vs_redis: 0.49x Redis <= 1x | pass<br>pass<br>pass |
| flat | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| flat | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| flat | knn_hits | docs | 10.00 | 10.00 | 10.00 | 10.00 | bound: == 10.00 | pass |
| flat | load_s | s | 4.65 | 4.27 | 4.43 | 4.56 | info | info |
| flat | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| flat | peak_per_doc | B | 118,387 | 13,692 | 27,668 | 13,542 | info | info |
| flat | rss_per_doc | B | 118,967 | 14,179 | 23,563 | 14,103 | info | info |
| hnsw | bytes_per_doc | B | 118,800 | 13,994 | 27,967 | 13,954 | rel: <= 14,652 (5% over 13,954)<br>ratio: gain over v1.2.2 8.49x >= 5.11x (60% of recorded 8.51x)<br>vs_redis: 0.50x Redis <= 1x | pass<br>pass<br>pass |
| hnsw | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| hnsw | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| hnsw | knn_hits | docs | 10.00 | 10.00 | 10.00 | 10.00 | bound: == 10.00 | pass |
| hnsw | load_s | s | 9.14 | 8.7 | 5.99 | 8.36 | info | info |
| hnsw | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| hnsw | peak_per_doc | B | 118,802 | 14,000 | 29,498 | 13,956 | info | info |
| hnsw | rss_per_doc | B | 119,465 | 14,530 | 24,599 | 14,502 | info | info |
| plain | bytes_per_doc | B | 111,651 | 6,994 | 19,779 | 6,993 | rel: <= 7,343 (5% over 6,993)<br>ratio: gain over v1.2.2 15.96x >= 9.58x (60% of recorded 15.97x)<br>vs_redis: 0.35x Redis <= 1x | pass<br>pass<br>pass |
| plain | get_same | docs | 41.00 | 41.00 | 0 | 41.00 | bound: == 41.00 | pass |
| plain | json_debug_memory_embedding | B | 110,664 | 6,208 | 16,052 | 6,208 | info | info |
| plain | load_s | s | 4.5 | 4.26 | 4.31 | 4.28 | info | info |
| plain | memory_usage_per_doc | B | 30,627 | 6,992 | 16,352 | 6,992 | rel: <= 7,342 (5% over 6,992) | pass |
| plain | number_forms_kept |  | 0 | 1 | 0 | 1 | bound: == 1 | pass |
| plain | peak_per_doc | B | 111,658 | 7,001 | 19,792 | 6,993 | info | info |
| plain | rss_per_doc | B | 112,066 | 7,386 | 16,564 | 7,417 | info | info |

## 47-bgsave-collections

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| hash | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| hash | bgsave_s | s | 4.74 | 7.43 | 5.53 | 4.69 | info | info |
| hash | cgroup_growth_mib | MiB | 1,311 | 672.5 | 567.0 | 656.7 | info | info |
| hash | dirty_peak_mib | MiB | 585.3 | 641.9 | 4.48 | 628.1 | info | info |
| hash | dump_mib | MiB | 641.2 | 641.2 | 549.6 | 641.2 | info | info |
| hash | growth_mib | MiB | 641.5 | 5.68 | 548.2 | 2.5 | bound: <= 128.0<br>rel: <= 18.50 (25% over 2.5, +16) | pass<br>pass |
| hash | idle_mib | MiB | 2,223 | 958.6 | 863.9 | 959.0 | rel: <= 1,007 (5% over 959.0) | pass |
| hash | peak_mib | MiB | 2,864 | 964.3 | 1,412 | 961.5 | info | info |
| hash | peak_x_idle | x | 1.29 | 1.01 | 1.63 | 1 | rel: <= 1.05 (5% over 1) | pass |
| hash | worst_write_ms | ms | 428.5 | 517.3 | 27.27 | 511.1 | rel: <= 766.7 (50% over 511.1, +10)<br>vs_v1_2_2: 1.21x v1.2.2 <= 1.3x | pass<br>pass |
| hash | writes | commands | 425,920 | 698,040 | 456,120 | 495,000 | info | info |
| zset | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| zset | bgsave_s | s | 3.71 | 3.32 | 3.24 | 3.28 | info | info |
| zset | cgroup_growth_mib | MiB | 940.8 | 467.6 | 354.5 | 468.3 | info | info |
| zset | dirty_peak_mib | MiB | 402.3 | 441.6 | 3.99 | 434.2 | info | info |
| zset | dump_mib | MiB | 458.1 | 458.1 | 412.2 | 458.1 | info | info |
| zset | growth_mib | MiB | 460.5 | 17.05 | 335.7 | 11.74 | bound: <= 128.0<br>rel: <= 27.74 (25% over 11.74, +16) | pass<br>pass |
| zset | idle_mib | MiB | 2,004 | 1,161 | 1,234 | 1,426 | rel: <= 1,498 (5% over 1,426) | pass |
| zset | peak_mib | MiB | 2,464 | 1,178 | 1,570 | 1,438 | info | info |
| zset | peak_x_idle | x | 1.23 | 1.01 | 1.27 | 1.01 | rel: <= 1.06 (5% over 1.01) | pass |
| zset | worst_write_ms | ms | 380.2 | 285.6 | 27.62 | 357.6 | rel: <= 536.4 (50% over 357.6, +10)<br>vs_v1_2_2: 0.75x v1.2.2 <= 1.3x | pass<br>pass |
| zset | writes | commands | 221,440 | 320,560 | 286,080 | 330,960 | info | info |

## 48-zset-rank-range

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | zadd_new_srv_us | us | 1.19 | 2.07 | 3.24 | 2.21 | info | info |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcard_after | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcount_srv_us | us | 70.87 | 0.873 | 2.22 | 0.857 | info | info |
| n100k | zcount_us | us | 155.4 | 49.90 | 65.32 | 49.94 | vs_v1_2_2: 0.32x v1.2.2 <= 1x | pass |
| n100k | zincrby_move_srv_us | us | 1.22 | 1.22 | 1.24 | 3.09 | info | info |
| n100k | zrange_deep_srv_us | us | 144.2 | 2.15 | 1.09 | 0.81 | info | info |
| n100k | zrange_deep_us | us | 230.7 | 80.20 | 59.28 | 60.88 | vs_v1_2_2: 0.35x v1.2.2 <= 1x | pass |
| n100k | zrangebyscore_10_srv_us | us | 4 | 1.05 | 2.91 | 1.1 | info | info |
| n100k | zrangebyscore_10_us | us | 78.19 | 65.21 | 80.36 | 67.34 | info | info |
| n100k | zrangebyscore_off_srv_us | us | 787.7 | 1.37 | 3.03 | 1.01 | info | info |
| n100k | zrangebyscore_off_us | us | 912.5 | 70.27 | 81.32 | 65.95 | vs_v1_2_2: 0.08x v1.2.2 <= 0.333333x | pass |
| n100k | zrank_srv_us | us | 125.6 | 1.47 | 1.3 | 0.29 | info | info |
| n100k | zrank_us | us | 183.3 | 67.60 | 49.05 | 48.60 | vs_v1_2_2: 0.37x v1.2.2 <= 1x | pass |
| n100k | zrem_srv_us | us | 1.23 | 1.43 | 1.66 | 2.05 | info | info |
| n100k | zrevrank_srv_us | us | 125.2 | 1.56 | 1.15 | 0.12 | info | info |
| n100k | zrevrank_us | us | 183.1 | 67.46 | 48.52 | 50.51 | vs_v1_2_2: 0.37x v1.2.2 <= 1x | pass |
| n1k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1k | zadd_new_srv_us | us | 1.59 | 1.04 | 1.72 | 2.17 | info | info |
| n1k | zcard | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1k | zcard_after | members | 1,000 | 1,000 | 1,000 | 1,000 | bound: == 1,000 | pass |
| n1k | zcount_srv_us | us | 1.02 | 1.26 | 1.42 | 0.026 | info | info |
| n1k | zcount_us | us | 55.13 | 67.52 | 59.46 | 49.62 | info | info |
| n1k | zincrby_move_srv_us | us | 1.03 | 1.38 | 0.97 | 1.05 | info | info |
| n1k | zrange_deep_srv_us | us | 2.03 | 0.9 | 0.65 | 1.35 | info | info |
| n1k | zrange_deep_us | us | 62.58 | 68.26 | 60.62 | 71.39 | info | info |
| n1k | zrangebyscore_10_srv_us | us | 1.22 | 1.45 | 2.48 | 2.15 | info | info |
| n1k | zrangebyscore_10_us | us | 65.53 | 72.25 | 80.38 | 83.41 | info | info |
| n1k | zrangebyscore_off_srv_us | us | 8.39 | 2.04 | 1.08 | 1.01 | info | info |
| n1k | zrangebyscore_off_us | us | 73.00 | 83.13 | 63.86 | 63.55 | info | info |
| n1k | zrank_srv_us | us | 1.05 | 1.03 | 0.364 | 0.008 | info | info |
| n1k | zrank_us | us | 52.96 | 66.86 | 47.80 | 49.93 | info | info |
| n1k | zrem_srv_us | us | 0.209 | 0.338 | 0.817 | 0.388 | info | info |
| n1k | zrevrank_srv_us | us | 1.04 | 0.238 | 0.344 | 0.007 | info | info |
| n1k | zrevrank_us | us | 50.67 | 52.64 | 47.92 | 51.97 | info | info |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | zadd_new_srv_us | us | 1.73 | 1.97 | 2.27 | 3.51 | info | info |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcard_after | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcount_srv_us | us | 797.8 | 0.77 | 1.31 | 2.18 | info | info |
| n1m | zcount_us | us | 906.5 | 49.67 | 49.18 | 67.40 | vs_v1_2_2: 0.05x v1.2.2 <= 0.333333x | pass |
| n1m | zincrby_move_srv_us | us | 1.53 | 2.88 | 1.63 | 2.82 | info | info |
| n1m | zrange_deep_srv_us | us | 1,995 | 0.75 | 1.33 | 2.02 | info | info |
| n1m | zrange_deep_us | us | 2,086 | 62.36 | 61.04 | 78.54 | vs_v1_2_2: 0.03x v1.2.2 <= 0.142857x | pass |
| n1m | zrangebyscore_10_srv_us | us | 6.51 | 1.02 | 1.43 | 2.96 | info | info |
| n1m | zrangebyscore_10_us | us | 84.95 | 64.38 | 63.04 | 82.85 | info | info |
| n1m | zrangebyscore_off_srv_us | us | 10,403 | 1 | 1.5 | 2.57 | info | info |
| n1m | zrangebyscore_off_us | us | 10,599 | 64.64 | 64.16 | 82.43 | vs_v1_2_2: 0.01x v1.2.2 <= 0.025x | pass |
| n1m | zrank_srv_us | us | 1,428 | 1.27 | 0.94 | 1.69 | info | info |
| n1m | zrank_us | us | 1,501 | 63.57 | 48.48 | 67.05 | vs_v1_2_2: 0.04x v1.2.2 <= 0.142857x | pass |
| n1m | zrem_srv_us | us | 1.02 | 0.875 | 0.704 | 0.958 | info | info |
| n1m | zrevrank_srv_us | us | 1,432 | 1.12 | 0.69 | 1.24 | info | info |
| n1m | zrevrank_us | us | 1,508 | 68.02 | 48.16 | 66.17 | vs_v1_2_2: 0.05x v1.2.2 <= 0.142857x | pass |

## 52-small-lists-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| load-batch | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| load-batch | push_s | s | 1.6 | 1.61 | 1.62 | 2.21 | info | info |
| load-batch | rss_per_element | B | 64.52 | 13.52 | 14.36 | 13.51 | rel: <= 14.86 (10% over 13.51, +1)<br>vs_redis: 0.94x Redis <= 1.5x<br>vs_v1_2_2: 0.21x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load-batch | usage_one | B | 3,144 | 3,974 | 3,641 | 3,974 | info | info |
| load-batch | used_per_element | B | 48.40 | 13.25 | 13.85 | 13.25 | rel: <= 14.25 (5% over 13.25, +1)<br>vs_redis: 0.96x Redis <= 1.3x<br>vs_v1_2_2: 0.27x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| load | push_s | s | 4.82 | 5.29 | 4.66 | 8.7 | info | info |
| load | rss_per_element | B | 76.13 | 14.07 | 14.36 | 14.07 | rel: <= 15.48 (10% over 14.07, +1)<br>vs_redis: 0.98x Redis <= 1.5x<br>vs_v1_2_2: 0.18x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| load | usage_one | B | 3,144 | 4,134 | 3,641 | 4,134 | info | info |
| load | used_per_element | B | 59.70 | 13.78 | 13.85 | 13.78 | rel: <= 14.78 (5% over 13.78, +1)<br>vs_redis: 1.00x Redis <= 1.3x<br>vs_v1_2_2: 0.23x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size32 | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| size32 | push_s | s | 1.91 | 1.76 | 1.86 | 1.98 | info | info |
| size32 | rss_per_element | B | 80.51 | 35.66 | 35.57 | 35.63 | rel: <= 39.20 (10% over 35.63, +1)<br>vs_redis: 1.00x Redis <= 1.5x<br>vs_v1_2_2: 0.44x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size32 | usage_one | B | 9,744 | 10,566 | 10,376 | 10,566 | info | info |
| size32 | used_per_element | B | 64.40 | 35.22 | 34.76 | 35.22 | rel: <= 36.98 (5% over 35.22, +1)<br>vs_redis: 1.01x Redis <= 1.3x<br>vs_v1_2_2: 0.55x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size64 | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| size64 | push_s | s | 2.11 | 1.94 | 2.09 | 2.59 | info | info |
| size64 | rss_per_element | B | 112.5 | 69.63 | 70.64 | 69.63 | rel: <= 76.59 (10% over 69.63, +1)<br>vs_redis: 0.99x Redis <= 1.5x<br>vs_v1_2_2: 0.62x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| size64 | usage_one | B | 19,344 | 20,198 | 20,323 | 20,198 | info | info |
| size64 | used_per_element | B | 96.40 | 67.33 | 69.03 | 67.33 | rel: <= 70.70 (5% over 67.33, +1)<br>vs_redis: 0.98x Redis <= 1.3x<br>vs_v1_2_2: 0.70x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| timeline | list_len | elements | 300.0 | 300.0 | 300.0 | 300.0 | bound: == 300.0 | pass |
| timeline | push_s | s | 51.75 | 42.19 | 53.34 | 46.84 | info | info |
| timeline | rss_per_element | B | 96.60 | 16.67 | 14.37 | 16.72 | rel: <= 18.40 (10% over 16.72, +1)<br>vs_redis: 1.16x Redis <= 1.4x<br>vs_v1_2_2: 0.17x v1.2.2 <= 0.5x | pass<br>pass<br>pass |
| timeline | usage_one | B | 3,144 | 4,134 | 3,641 | 4,134 | info | info |
| timeline | used_per_element | B | 64.40 | 13.79 | 13.87 | 13.79 | rel: <= 14.79 (5% over 13.79, +1)<br>vs_redis: 0.99x Redis <= 1.3x<br>vs_v1_2_2: 0.21x v1.2.2 <= 0.8x | pass<br>pass<br>pass |
| tiny | list_len | elements | 30.00 | 30.00 | 30.00 | 30.00 | bound: == 30.00 | pass |
| tiny | push_s | s | 0.445 | 0.464 | 0.454 | 0.832 | info | info |
| tiny | rss_per_element | B | 71.54 | 18.04 | 15.05 | 18.19 | info | info |
| tiny | usage_one | B | 444.0 | 518.0 | 401.0 | 518.0 | info | info |
| tiny | used_per_element | B | 53.03 | 17.31 | 14.80 | 17.30 | rel: <= 18.30 (5% over 17.30, +1)<br>vs_redis: 1.17x Redis <= 1.3x<br>vs_v1_2_2: 0.33x v1.2.2 <= 0.8x | pass<br>pass<br>pass |

## 53-large-string-writes

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| s64m | append_1k_srv_us | us | 37,411 | 0.584 | 0.857 | 1.09 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | append_1k_strlen | bytes | 67,142,656 | 73,255,936 | 73,255,936 | 73,255,936 | bound: == 73,255,936 | pass |
| s64m | append_1k_us | us | 37,645 | 49.84 | 48.69 | 56.95 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.02x Redis <= 2x | pass<br>pass |
| s64m | append_3b_srv_us | us | 37,321 | 0.0305 | 0.321 | 0.048 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | append_3b_strlen | bytes | 67,108,963 | 67,126,873 | 67,126,873 | 67,126,873 | bound: == 67,126,873 | pass |
| s64m | append_3b_us | us | 37,568 | 48.49 | 47.43 | 48.98 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.02x Redis <= 2x | pass<br>pass |
| s64m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| s64m | bitfield_get_srv_us | us | 74,342 | 0.121 | 0.358 | 0.759 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | bitfield_get_us | us | 74,610 | 54.69 | 50.87 | 56.01 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.08x Redis <= 2x | pass<br>pass |
| s64m | setbit_change_srv_us | us | 75,266 | 1.04 | 0.503 | 1.77 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setbit_change_us | us | 75,522 | 52.25 | 52.64 | 55.04 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 0.99x Redis <= 2x | pass<br>pass |
| s64m | setbit_noop_srv_us | us | 37,303 | 0.777 | 0.273 | 0.206 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setbit_noop_us | us | 37,579 | 50.61 | 49.10 | 51.28 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.03x Redis <= 2x | pass<br>pass |
| s64m | setrange_gap_srv_us | us | 76,529 | 0.634 | 0.834 | 0.677 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setrange_gap_strlen | bytes | 67,142,755 | 73,273,945 | 73,273,945 | 73,273,945 | bound: == 73,273,945 | pass |
| s64m | setrange_gap_us | us | 76,791 | 51.08 | 49.31 | 54.55 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.04x Redis <= 2x | pass<br>pass |
| s64m | setrange_grow_srv_us | us | 76,082 | 0.0505 | 0.347 | 2.01 | vs_v1_2_2: 0.00x v1.2.2 <= 0.01x | pass |
| s64m | setrange_grow_strlen | bytes | 67,108,963 | 67,126,873 | 67,126,873 | 67,126,873 | bound: == 67,126,873 | pass |
| s64m | setrange_grow_us | us | 76,354 | 50.68 | 48.74 | 69.51 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>vs_redis: 1.04x Redis <= 2x | pass<br>pass |

## 55-idle-connection-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio-idle | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| tokio-idle | open_s | s | 5.53 | 0.345 | 0.236 | 4.47 | info | info |
| tokio-idle | rss_per_conn | B | 23,493 | 12,148 | 2,027 | 11,913 | rel: <= 13,105 (10% over 11,913, +1024) | pass |
| tokio-idle | used_per_conn | B | 27,080 | 11,643 | 2,800 | 11,408 | rel: <= 11,978 (5% over 11,408, +256)<br>ratio: gain over v1.2.2 2.33x >= 1.42x (60% of recorded 2.37x) | pass<br>pass |
| tokio-ping | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| tokio-ping | open_s | s | 4.53 | 0.441 | 1.35 | 5.63 | info | info |
| tokio-ping | rss_per_conn | B | 23,500 | 12,176 | 5,046 | 11,945 | rel: <= 13,140 (10% over 11,945, +1024) | pass |
| tokio-ping | used_per_conn | B | 27,080 | 11,651 | 2,799 | 11,416 | rel: <= 11,986 (5% over 11,416, +256)<br>ratio: gain over v1.2.2 2.32x >= 1.42x (60% of recorded 2.37x) | pass<br>pass |
| uring-idle | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| uring-idle | open_s | s | 0.251 | 0.269 | 0.239 | 0.267 | info | info |
| uring-idle | rss_per_conn | B | 19,411 | 12,988 | 2,027 | 12,549 | rel: <= 13,804 (10% over 12,549, +1024) | pass |
| uring-idle | used_per_conn | B | 170,616 | 12,659 | 2,800 | 12,223 | rel: <= 12,834 (5% over 12,223, +256)<br>ratio: gain over v1.2.2 13.48x >= 8.38x (60% of recorded 13.96x) | pass<br>pass |
| uring-ping | clients | connections | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| uring-ping | open_s | s | 0.369 | 0.467 | 0.357 | 0.342 | info | info |
| uring-ping | rss_per_conn | B | 19,442 | 13,025 | 5,153 | 12,581 | rel: <= 13,839 (10% over 12,581, +1024) | pass |
| uring-ping | used_per_conn | B | 170,616 | 12,667 | 2,800 | 12,231 | rel: <= 12,843 (5% over 12,231, +256)<br>ratio: gain over v1.2.2 13.47x >= 8.37x (60% of recorded 13.95x) | pass<br>pass |

## 57-xinfo-stream-nodes

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| per-node | radix_tree_keys | keys | - | 100,000 | - | 100,000 | bound: == 100,000 | pass |
| per-node | xadd_alone_avg_ms | ms | - | 0.043 | - | 0.034 | info | info |
| per-node | xadd_alone_max_ms | ms | - | 0.255 | - | 0.071 | info | info |
| per-node | xadd_alone_p99_ms | ms | - | 0.063 | - | 0.055 | info | info |
| per-node | xadd_beside_avg_ms | ms | - | 0.042 | - | 0.046 | info | info |
| per-node | xadd_beside_max_ms | ms | - | 0.399 | - | 0.599 | info | info |
| per-node | xadd_beside_p99_ms | ms | - | 0.071 | - | 0.071 | info | info |
| per-node | xinfo_avg_ms | ms | - | 0.0877 | - | 0.111 | info | info |
| per-node | xinfo_beside_avg_ms | ms | - | 0.11 | - | 0.0989 | info | info |
| per-node | xinfo_beside_calls | calls | - | 2,660 | - | 3,060 | bound: >= 5 | pass |
| per-node | xinfo_p99_ms | ms | - | 0.111 | - | 0.133 | info | info |
| per-node | xinfo_srv_us | us | - | 4.11 | - | 7.14 | rel: <= 27.00 (100% over 7, +20, recorded 7.14 scaled by host speed 1.02x (host)) | pass |
| s1m | radix_tree_keys | keys | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| s1m | xadd_alone_avg_ms | ms | 0.032 | 0.03 | 0.034 | 0.037 | info | info |
| s1m | xadd_alone_max_ms | ms | 0.095 | 0.071 | 0.135 | 0.391 | info | info |
| s1m | xadd_alone_p99_ms | ms | 0.055 | 0.055 | 0.055 | 0.063 | info | info |
| s1m | xadd_beside_avg_ms | ms | 7.11 | 0.039 | 0.038 | 0.04 | info | info |
| s1m | xadd_beside_max_ms | ms | 59.04 | 0.199 | 0.079 | 0.495 | info | info |
| s1m | xadd_beside_p99_ms | ms | 29.92 | 0.063 | 0.063 | 0.063 | vs_v1_2_2: 0.00x v1.2.2 <= 0.2x | pass |
| s1m | xinfo_avg_ms | ms | 29.40 | 0.083 | 0.0816 | 0.107 | vs_v1_2_2: 0.00x v1.2.2 <= 0.1x<br>vs_redis: 1.02x Redis <= 3x | pass<br>pass |
| s1m | xinfo_beside_avg_ms | ms | 29.83 | 0.103 | 0.0916 | 0.105 | info | info |
| s1m | xinfo_beside_calls | calls | 485.0 | 2,783 | 3,129 | 2,758 | bound: >= 5 | pass |
| s1m | xinfo_p99_ms | ms | 31.27 | 0.104 | 0.104 | 0.132 | info | info |
| s1m | xinfo_srv_us | us | 29,239 | 3.09 | 2.8 | 6.17 | vs_v1_2_2: 0.00x v1.2.2 <= 0.05x<br>rel: <= 26.17 (100% over 6.17, +20, recorded 6.17 scaled by host speed 1.00x (group)) | pass<br>pass |

## 58-rss-per-key

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| 10k-4k | rss_mb | MiB | 53.47 | 56.97 | 59.14 | 56.54 | vs_redis: 0.96x Redis <= 1.1x | pass |
| 10k-4k | rss_over_used | x | 1.28 | 1.34 | 1.17 | 1.33 | rel: <= 1.39 (5% over 1.33) | pass |
| 10k-4k | used_mb | MiB | 41.75 | 42.60 | 50.74 | 42.59 | info | info |
| 10k-mixed-conns | rss_mb | MiB | 136.9 | 85.11 | 111.2 | 84.77 | vs_redis: 0.77x Redis <= 1.1x | pass |
| 10k-mixed-conns | rss_over_used | x | 1.99 | 1.22 | 1.5 | 1.22 | rel: <= 1.28 (5% over 1.22) | pass |
| 10k-mixed-conns | used_mb | MiB | 68.90 | 69.62 | 73.95 | 69.56 | info | info |
| 10k-mixed | rss_mb | MiB | 80.57 | 83.70 | 82.99 | 83.23 | vs_redis: 1.01x Redis <= 1.1x | pass |
| 10k-mixed | rss_over_used | x | 1.18 | 1.21 | 1.12 | 1.2 | rel: <= 1.26 (5% over 1.2) | pass |
| 10k-mixed | used_mb | MiB | 68.54 | 69.18 | 73.91 | 69.17 | info | info |
| 200k-4k | rss_mb | MiB | 820.7 | 838.8 | 1,019 | 838.5 | vs_redis: 0.82x Redis <= 1.1x | pass |
| 200k-4k | rss_over_used | x | 1.02 | 1.02 | 1.02 | 1.02 | rel: <= 1.07 (5% over 1.02) | pass |
| 200k-4k | used_mb | MiB | 807.0 | 823.8 | 998.5 | 823.8 | info | info |
| 50k-4k | rss_mb | MiB | 214.7 | 221.6 | 260.9 | 220.9 | vs_redis: 0.85x Redis <= 1.1x | pass |
| 50k-4k | rss_over_used | x | 1.06 | 1.07 | 1.04 | 1.07 | rel: <= 1.12 (5% over 1.07) | pass |
| 50k-4k | used_mb | MiB | 202.8 | 207.0 | 250.2 | 207.0 | info | info |
| full-10k-4k | rss_mb | MiB | 89.23 | 59.75 | 59.05 | 60.17 | vs_redis: 1.01x Redis <= 1.1x | pass |
| full-10k-4k | rss_over_used | x | 2.14 | 1.4 | 1.16 | 1.41 | rel: <= 1.48 (5% over 1.41)<br>ratio: gain over v1.2.2 1.52x >= 0.91x (60% of recorded 1.51x) | pass<br>pass |
| full-10k-4k | used_mb | MiB | 41.78 | 42.63 | 50.74 | 42.62 | info | info |
| full-10k-mixed-conns | rss_mb | MiB | 336.2 | 88.20 | 115.4 | 89.14 | vs_redis: 0.76x Redis <= 1.1x | pass |
| full-10k-mixed-conns | rss_over_used | x | 4.88 | 1.27 | 1.56 | 1.28 | rel: <= 1.35 (5% over 1.28)<br>ratio: gain over v1.2.2 3.85x >= 2.26x (60% of recorded 3.76x) | pass<br>pass |
| full-10k-mixed-conns | used_mb | MiB | 68.92 | 69.65 | 73.95 | 69.59 | info | info |
| full-10k-mixed | rss_mb | MiB | 112.1 | 85.95 | 82.86 | 86.38 | vs_redis: 1.04x Redis <= 1.1x | pass |
| full-10k-mixed | rss_over_used | x | 1.64 | 1.24 | 1.12 | 1.25 | rel: <= 1.31 (5% over 1.25)<br>ratio: gain over v1.2.2 1.32x >= 0.80x (60% of recorded 1.33x) | pass<br>pass |
| full-10k-mixed | used_mb | MiB | 68.56 | 69.21 | 73.91 | 69.21 | info | info |
| full-200k-4k | rss_mb | MiB | 1,104 | 841.6 | 1,019 | 842.1 | vs_redis: 0.83x Redis <= 1.1x | pass |
| full-200k-4k | rss_over_used | x | 1.37 | 1.02 | 1.02 | 1.02 | rel: <= 1.07 (5% over 1.02)<br>ratio: gain over v1.2.2 1.34x >= 0.80x (60% of recorded 1.34x) | pass<br>pass |
| full-200k-4k | used_mb | MiB | 807.0 | 823.8 | 998.5 | 823.8 | info | info |
| full-50k-4k | rss_mb | MiB | 303.2 | 224.2 | 260.8 | 224.8 | vs_redis: 0.86x Redis <= 1.1x | pass |
| full-50k-4k | rss_over_used | x | 1.49 | 1.08 | 1.04 | 1.09 | rel: <= 1.14 (5% over 1.09)<br>ratio: gain over v1.2.2 1.38x >= 0.83x (60% of recorded 1.38x) | pass<br>pass |
| full-50k-4k | used_mb | MiB | 202.8 | 207.0 | 250.2 | 207.0 | info | info |
| full-idle | rss_mb | MiB | 38.34 | 18.04 | 8.54 | 18.50 | rel: <= 20.50 (10% over 18.50, +2) | pass |
| full-idle | used_mb | MiB | 1.45 | 1.42 | 0.775 | 1.41 | info | info |
| idle | rss_mb | MiB | 12.55 | 15.60 | 8.57 | 15.28 | rel: <= 17.28 (10% over 15.28, +2) | pass |
| idle | used_mb | MiB | 1.42 | 1.39 | 0.775 | 1.38 | info | info |

## 59-zremrangebylex

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n100k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n100k | empty_srv_us | us | 914.2 | 1.86 | 1.2 | 1.5 | info | info |
| n100k | empty_us | us | 1,026 | 51.73 | 54.77 | 50.73 | vs_v1_2_2: 0.05x v1.2.2 <= 0.25x<br>vs_redis: 0.94x Redis <= 2x | pass<br>pass |
| n100k | remove10_srv_us | us | 884.9 | 7.61 | 3.69 | 7.33 | info | info |
| n100k | remove10_us | us | 982.2 | 61.27 | 55.84 | 60.06 | vs_v1_2_2: 0.06x v1.2.2 <= 0.25x<br>vs_redis: 1.10x Redis <= 2x | pass<br>pass |
| n100k | zcard | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n100k | zcard_after | members | 100,000 | 100,000 | 100,000 | 100,000 | bound: == 100,000 | pass |
| n10k | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n10k | empty_srv_us | us | 93.78 | 1.12 | 2.45 | 2.97 | info | info |
| n10k | empty_us | us | 178.6 | 51.31 | 52.28 | 69.70 | info | info |
| n10k | remove10_srv_us | us | 97.23 | 8.65 | 1.97 | 8.27 | info | info |
| n10k | remove10_us | us | 155.2 | 78.09 | 53.21 | 78.06 | info | info |
| n10k | zcard | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n10k | zcard_after | members | 10,000 | 10,000 | 10,000 | 10,000 | bound: == 10,000 | pass |
| n1m | bad_replies | replies | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| n1m | empty_srv_us | us | 15,081 | 4.01 | 2.51 | 4.05 | info | info |
| n1m | empty_us | us | 15,310 | 71.52 | 66.98 | 69.93 | vs_v1_2_2: 0.00x v1.2.2 <= 0.0166667x<br>vs_redis: 1.07x Redis <= 2x | pass<br>pass |
| n1m | remove10_srv_us | us | 14,462 | 9.88 | 4.47 | 9.26 | info | info |
| n1m | remove10_us | us | 14,627 | 71.79 | 71.23 | 78.29 | vs_v1_2_2: 0.00x v1.2.2 <= 0.0166667x<br>vs_redis: 1.01x Redis <= 2x | pass<br>pass |
| n1m | zcard | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |
| n1m | zcard_after | members | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | bound: == 1,000,000 | pass |

## 60-instruction-counts

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| access | access_overhead_pct_GET_100_p16 | % | - | 2.3 | - | 2.43 | bound: <= 3 | pass |
| access | access_overhead_pct_GET_1K_p16 | % | - | 3.35 | - | 1.89 | bound: <= 3 | **FAIL** |
| access | access_overhead_pct_HGET | % | - | 1.93 | - | 1.93 | bound: <= 3 | pass |
| access | access_overhead_pct_INCR | % | - | 1.83 | - | 1.75 | bound: <= 3 | pass |
| access | access_overhead_pct_LPOP | % | - | 1.51 | - | 1.65 | bound: <= 3 | pass |
| access | access_overhead_pct_LPUSH | % | - | 1.51 | - | 1.68 | bound: <= 3 | pass |
| access | access_overhead_pct_MGET16 | % | - | 0.591 | - | 0.62 | bound: <= 3 | pass |
| access | access_overhead_pct_SET_100_p16 | % | - | 1.91 | - | 1.88 | bound: <= 3 | pass |
| access | access_overhead_pct_SET_1K_p16 | % | - | 1.66 | - | 1.9 | bound: <= 3 | pass |
| access | ir_GET_100_p16_no | instr | - | 2,871 | - | 2,883 | rel: <= 2,969 (3% over 2,883) | pass |
| access | ir_GET_100_p16_yes | instr | - | 2,937 | - | 2,953 | rel: <= 3,042 (3% over 2,953) | pass |
| access | ir_GET_1K_p16_no | instr | - | 3,494 | - | 3,438 | rel: <= 3,610 (5% over 3,438) | pass |
| access | ir_GET_1K_p16_yes | instr | - | 3,611 | - | 3,503 | rel: <= 3,678 (5% over 3,503) | pass |
| access | ir_HGET_no | instr | - | 3,844 | - | 3,843 | rel: <= 3,958 (3% over 3,843) | pass |
| access | ir_HGET_yes | instr | - | 3,918 | - | 3,917 | rel: <= 4,035 (3% over 3,917) | pass |
| access | ir_INCR_no | instr | - | 4,099 | - | 4,055 | rel: <= 4,177 (3% over 4,055) | pass |
| access | ir_INCR_yes | instr | - | 4,174 | - | 4,126 | rel: <= 4,250 (3% over 4,126) | pass |
| access | ir_LPOP_no | instr | - | 4,368 | - | 4,308 | rel: <= 4,437 (3% over 4,308) | pass |
| access | ir_LPOP_yes | instr | - | 4,434 | - | 4,379 | rel: <= 4,510 (3% over 4,379) | pass |
| access | ir_LPUSH_no | instr | - | 4,382 | - | 4,342 | rel: <= 4,472 (3% over 4,342) | pass |
| access | ir_LPUSH_yes | instr | - | 4,448 | - | 4,415 | rel: <= 4,547 (3% over 4,415) | pass |
| access | ir_MGET16_no | instr | - | 19,293 | - | 20,487 | rel: <= 21,102 (3% over 20,487) | pass |
| access | ir_MGET16_yes | instr | - | 19,407 | - | 20,614 | rel: <= 21,232 (3% over 20,614) | pass |
| access | ir_SET_100_p16_no | instr | - | 3,559 | - | 3,564 | rel: <= 3,671 (3% over 3,564) | pass |
| access | ir_SET_100_p16_yes | instr | - | 3,627 | - | 3,631 | rel: <= 3,740 (3% over 3,631) | pass |
| access | ir_SET_1K_p16_no | instr | - | 3,799 | - | 3,739 | rel: <= 3,926 (5% over 3,739) | pass |
| access | ir_SET_1K_p16_yes | instr | - | 3,862 | - | 3,810 | rel: <= 4,000 (5% over 3,810) | pass |
| core | ir_DEL | instr | 4,036 | 3,983 | - | 3,953 | rel: <= 4,072 (3% over 3,953) | pass |
| core | ir_GET_100 | instr | 2,927 | 2,867 | - | 2,888 | rel: <= 2,975 (3% over 2,888) | pass |
| core | ir_GET_1K | instr | 3,475 | 3,506 | - | 3,436 | rel: <= 3,608 (5% over 3,436) | pass |
| core | ir_INCR | instr | 4,102 | 4,102 | - | 4,057 | rel: <= 4,179 (3% over 4,057) | pass |
| core | ir_LPOP | instr | 4,306 | 4,027 | - | 4,151 | rel: <= 4,276 (3% over 4,151) | pass |
| core | ir_LPUSH | instr | 4,132 | 3,979 | - | 4,027 | rel: <= 4,148 (3% over 4,027) | pass |
| core | ir_RPUSH | instr | 4,881 | 4,772 | - | 4,805 | rel: <= 4,949 (3% over 4,805) | pass |
| core | ir_SET_100 | instr | 3,643 | 3,558 | - | 3,564 | rel: <= 3,671 (3% over 3,564) | pass |
| core | ir_SET_1K | instr | 4,565 | 3,791 | - | 3,741 | rel: <= 3,928 (5% over 3,741) | pass |
| hashes | ir_HDEL_HSET_H10 | instr | 10,438 | 8,827 | - | 8,775 | rel: <= 9,038 (3% over 8,775) | pass |
| hashes | ir_HDEL_HSET_H100000 | instr | 10,283 | 9,138 | - | 9,079 | rel: <= 9,351 (3% over 9,079) | pass |
| hashes | ir_HDEL_HSET_H128 | instr | 12,818 | 9,373 | - | 9,321 | rel: <= 9,601 (3% over 9,321) | pass |
| hashes | ir_HGETALL_H10 | instr | 11,614 | 6,980 | - | 6,978 | rel: <= 7,187 (3% over 6,978) | pass |
| hashes | ir_HGETALL_H100000 | instr | 75,393,589 | 29,015,676 | - | 28,912,940 | rel: <= 29,780,328 (3% over 28,912,940) | pass |
| hashes | ir_HGETALL_H128 | instr | 100,891 | 43,624 | - | 43,610 | rel: <= 44,918 (3% over 43,610) | pass |
| hashes | ir_HGET_HIT_H10 | instr | 3,782 | 3,334 | - | 3,422 | rel: <= 3,525 (3% over 3,422) | pass |
| hashes | ir_HGET_HIT_H100000 | instr | 3,787 | 3,433 | - | 3,523 | rel: <= 3,629 (3% over 3,523) | pass |
| hashes | ir_HGET_HIT_H128 | instr | 3,780 | 3,395 | - | 3,491 | rel: <= 3,596 (3% over 3,491) | pass |
| hashes | ir_HINCRBY_H10 | instr | 5,819 | 5,213 | - | 5,288 | rel: <= 5,447 (3% over 5,288) | pass |
| hashes | ir_HINCRBY_H100000 | instr | 5,822 | 5,216 | - | 5,295 | rel: <= 5,454 (3% over 5,295) | pass |
| hashes | ir_HINCRBY_H128 | instr | 5,818 | 5,427 | - | 5,504 | rel: <= 5,669 (3% over 5,504) | pass |
| hashes | ir_HMGET_H10 | instr | 7,401 | 5,753 | - | 6,126 | rel: <= 6,310 (3% over 6,126) | pass |
| hashes | ir_HMGET_H100000 | instr | 7,417 | 6,095 | - | 6,462 | rel: <= 6,656 (3% over 6,462) | pass |
| hashes | ir_HMGET_H128 | instr | 7,404 | 6,073 | - | 6,443 | rel: <= 6,636 (3% over 6,443) | pass |
| hashes | ir_HSET_H10 | instr | 5,149 | 3,832 | - | 3,855 | rel: <= 3,971 (3% over 3,855) | pass |
| hashes | ir_HSET_H100000 | instr | 5,155 | 3,999 | - | 4,027 | rel: <= 4,148 (3% over 4,027) | pass |
| hashes | ir_HSET_H128 | instr | 5,169 | 3,897 | - | 3,923 | rel: <= 4,041 (3% over 3,923) | pass |
| search | ir_aggregate_filter_knn_ttl0 | instr | - | 6,252,610 | - | 6,239,214 | rel: <= 6,301,606 (1% over 6,239,214) | pass |
| search | ir_aggregate_filter_knn_ttl1 | instr | - | 10,849,163 | - | 10,842,915 | rel: <= 10,951,344 (1% over 10,842,915) | pass |
| search | ir_aggregate_knn_ttl0 | instr | - | 18,171,368 | - | 18,226,077 | rel: <= 18,408,338 (1% over 18,226,077) | pass |
| search | ir_aggregate_knn_ttl1 | instr | - | 21,663,646 | - | 21,699,569 | rel: <= 21,916,565 (1% over 21,699,569) | pass |
| search | ir_search_filter_knn_ttl0 | instr | - | 313,285 | - | 354,857 | rel: <= 358,406 (1% over 354,857) | pass |
| search | ir_search_filter_knn_ttl1 | instr | - | 4,638,490 | - | 4,712,555 | rel: <= 4,759,681 (1% over 4,712,555) | pass |
| search | ir_search_knn_ttl0 | instr | - | 510,299 | - | 561,935 | rel: <= 567,554 (1% over 561,935) | pass |
| search | ir_search_knn_ttl1 | instr | - | 517,374 | - | 566,432 | rel: <= 572,096 (1% over 566,432) | pass |
| search | ir_search_tag_ttl0 | instr | - | 98,722 | - | 182,344 | rel: <= 184,167 (1% over 182,344) | pass |
| search | ir_search_tag_ttl1 | instr | - | 4,433,456 | - | 4,517,048 | rel: <= 4,562,218 (1% over 4,517,048) | pass |
| sets | ir_SADD_I512 | instr | - | 3,703 | - | 3,725 | rel: <= 3,837 (3% over 3,725) | pass |
| sets | ir_SADD_S100000 | instr | - | 3,800 | - | 3,826 | rel: <= 3,941 (3% over 3,826) | pass |
| sets | ir_SADD_S128 | instr | - | 3,737 | - | 3,761 | rel: <= 3,874 (3% over 3,761) | pass |
| sets | ir_SINTERSTORE_S100000 | instr | - | 732,176 | - | 806,507 | rel: <= 830,702 (3% over 806,507) | pass |
| sets | ir_SISMEMBER_HIT_I512 | instr | - | 3,458 | - | 3,491 | rel: <= 3,596 (3% over 3,491) | pass |
| sets | ir_SISMEMBER_HIT_S100000 | instr | - | 3,560 | - | 3,595 | rel: <= 3,703 (3% over 3,595) | pass |
| sets | ir_SISMEMBER_HIT_S128 | instr | - | 3,492 | - | 3,534 | rel: <= 3,640 (3% over 3,534) | pass |
| sets | ir_SMEMBERS_S100000 | instr | - | 10,385,848 | - | 15,825,287 | rel: <= 16,300,046 (3% over 15,825,287) | pass |
| sets | ir_SMISMEMBER_I512 | instr | - | 5,909 | - | 6,066 | rel: <= 6,248 (3% over 6,066) | pass |
| sets | ir_SMISMEMBER_S100000 | instr | - | 6,175 | - | 6,342 | rel: <= 6,532 (3% over 6,342) | pass |
| sets | ir_SMISMEMBER_S128 | instr | - | 6,055 | - | 6,220 | rel: <= 6,407 (3% over 6,220) | pass |
| sets | ir_SPOP_SADD_I512 | instr | - | 8,540 | - | 8,492 | rel: <= 8,747 (3% over 8,492) | pass |
| sets | ir_SPOP_SADD_S100000 | instr | - | 8,763 | - | 8,722 | rel: <= 8,984 (3% over 8,722) | pass |
| sets | ir_SPOP_SADD_S128 | instr | - | 9,665 | - | 9,622 | rel: <= 9,911 (3% over 9,622) | pass |
| sets | ir_SREM_SADD_I512 | instr | - | 8,391 | - | 8,330 | rel: <= 8,580 (3% over 8,330) | pass |
| sets | ir_SREM_SADD_S100000 | instr | - | 8,666 | - | 8,605 | rel: <= 8,863 (3% over 8,605) | pass |
| sets | ir_SREM_SADD_S128 | instr | - | 9,583 | - | 9,524 | rel: <= 9,810 (3% over 9,524) | pass |
| sets | ir_SUNIONSTORE_S100000 | instr | - | 40,241,211 | - | 49,851,912 | rel: <= 51,347,469 (3% over 49,851,912) | pass |
| stream | ir_SET_100 | instr | 3,642 | 3,557 | - | 3,563 | rel: <= 3,670 (3% over 3,563) | pass |
| stream | ir_SET_100_AOF | instr | 6,971 | 6,838 | - | 7,000 | rel: <= 7,210 (3% over 7,000) | pass |
| stream | ir_SET_100_BACKLOG | instr | 7,174 | 4,632 | - | 4,610 | rel: <= 4,748 (3% over 4,610) | pass |
| stream | ir_SET_100_REPLICA | instr | 8,321 | 5,063 | - | 5,020 | rel: <= 5,171 (3% over 5,020) | pass |
| tags | ir_EVALSHA_ALONE | instr | 19,380 | 17,785 | - | 17,620 | rel: <= 18,149 (3% over 17,620) | pass |
| tags | ir_EVALSHA_TAG | instr | 20,705 | 16,714 | - | 16,420 | rel: <= 16,913 (3% over 16,420) | pass |
| tags | ir_GET_100 | instr | 3,082 | 2,838 | - | 2,825 | rel: <= 2,910 (3% over 2,825) | pass |
| tags | ir_GET_TAG | instr | 3,227 | 3,128 | - | 3,108 | rel: <= 3,201 (3% over 3,108) | pass |
| tags | ir_MGET10 | instr | 13,251 | 12,199 | - | 12,895 | rel: <= 13,282 (3% over 12,895) | pass |
| tags | ir_MULTI_2SET | instr | 19,938 | 20,707 | - | 20,337 | rel: <= 20,947 (3% over 20,337) | pass |
| tags | ir_SET_100 | instr | 3,913 | 3,620 | - | 3,649 | rel: <= 3,758 (3% over 3,649) | pass |
| tags | ir_SET_TAG | instr | 4,142 | 4,045 | - | 3,971 | rel: <= 4,090 (3% over 3,971) | pass |
| zsets | ir_GEOSEARCH_Z100000 | instr | 175,699 | 185,715 | - | 184,049 | rel: <= 193,251 (5% over 184,049) | pass |
| zsets | ir_GEOSEARCH_Z128 | instr | 60,862 | 73,555 | - | 73,401 | rel: <= 75,603 (3% over 73,401) | pass |
| zsets | ir_ZADD_EXISTING_Z100000 | instr | 7,860 | 7,281 | - | 7,277 | rel: <= 7,641 (5% over 7,277) | pass |
| zsets | ir_ZADD_EXISTING_Z128 | instr | 7,161 | 7,161 | - | 7,158 | rel: <= 7,373 (3% over 7,158) | pass |
| zsets | ir_ZADD_ZREMRANGEBYRANK_Z100000 | instr | 2,849,396 | 12,996 | - | 13,097 | rel: <= 13,752 (5% over 13,097) | pass |
| zsets | ir_ZADD_ZREMRANGEBYRANK_Z128 | instr | 16,129 | 12,221 | - | 12,262 | rel: <= 12,630 (3% over 12,262) | pass |
| zsets | ir_ZCOUNT_Z100000 | instr | 162,117 | 5,529 | - | 5,597 | rel: <= 5,877 (5% over 5,597) | pass |
| zsets | ir_ZCOUNT_Z128 | instr | 6,461 | 5,433 | - | 5,451 | rel: <= 5,615 (3% over 5,451) | pass |
| zsets | ir_ZINCRBY_Z100000 | instr | 7,453 | 6,134 | - | 6,188 | rel: <= 6,497 (5% over 6,188) | pass |
| zsets | ir_ZINCRBY_Z128 | instr | 6,819 | 5,851 | - | 5,917 | rel: <= 6,095 (3% over 5,917) | pass |
| zsets | ir_ZLEXCOUNT_EQ_Z100000 | instr | 22,618,543 | 8,583 | - | 8,641 | rel: <= 9,073 (5% over 8,641) | pass |
| zsets | ir_ZLEXCOUNT_EQ_Z128 | instr | 35,347 | 6,484 | - | 6,562 | rel: <= 6,759 (3% over 6,562) | pass |
| zsets | ir_ZPOPMIN_ZADD_Z100000 | instr | 11,914 | 11,681 | - | 11,638 | rel: <= 12,220 (5% over 11,638) | pass |
| zsets | ir_ZPOPMIN_ZADD_Z128 | instr | 11,457 | 11,821 | - | 11,695 | rel: <= 12,046 (3% over 11,695) | pass |
| zsets | ir_ZRANGEBYLEX_EQ_Z100000 | instr | 8,295,489 | 9,829 | - | 10,583 | rel: <= 11,112 (5% over 10,583) | pass |
| zsets | ir_ZRANGEBYLEX_EQ_Z128 | instr | 24,358 | 8,609 | - | 9,195 | rel: <= 9,471 (3% over 9,195) | pass |
| zsets | ir_ZRANGEBYSCORE_OFFSET_Z100000 | instr | 11,346,334 | 8,095 | - | 8,858 | rel: <= 9,301 (5% over 8,858) | pass |
| zsets | ir_ZRANGEBYSCORE_OFFSET_Z128 | instr | 26,284 | 7,835 | - | 8,501 | rel: <= 8,756 (3% over 8,501) | pass |
| zsets | ir_ZRANGEBYSCORE_Z100000 | instr | 12,984 | 8,224 | - | 8,853 | rel: <= 9,296 (5% over 8,853) | pass |
| zsets | ir_ZRANGEBYSCORE_Z128 | instr | 11,489 | 8,031 | - | 8,663 | rel: <= 8,923 (3% over 8,663) | pass |
| zsets | ir_ZRANGE_0_9_Z100000 | instr | 8,640 | 6,084 | - | 6,757 | rel: <= 7,095 (5% over 6,757) | pass |
| zsets | ir_ZRANGE_0_9_Z128 | instr | 8,607 | 6,295 | - | 6,995 | rel: <= 7,205 (3% over 6,995) | pass |
| zsets | ir_ZRANGE_DEEP_Z100000 | instr | 1,043,101 | 6,824 | - | 7,424 | rel: <= 7,795 (5% over 7,424) | pass |
| zsets | ir_ZRANGE_DEEP_Z128 | instr | 9,694 | 6,428 | - | 7,061 | rel: <= 7,273 (3% over 7,061) | pass |
| zsets | ir_ZRANK_Z100000 | instr | 831,618 | 4,003 | - | 4,027 | rel: <= 4,228 (5% over 4,027) | pass |
| zsets | ir_ZRANK_Z128 | instr | 4,981 | 3,391 | - | 3,403 | rel: <= 3,505 (3% over 3,403) | pass |
| zsets | ir_ZREVRANK_Z100000 | instr | 910,579 | 4,165 | - | 3,988 | rel: <= 4,187 (5% over 3,988) | pass |
| zsets | ir_ZREVRANK_Z128 | instr | 4,943 | 3,295 | - | 3,306 | rel: <= 3,405 (3% over 3,306) | pass |
| zsets | ir_ZSCORE_Z100000 | instr | 4,036 | 3,957 | - | 4,026 | rel: <= 4,227 (5% over 4,026) | pass |
| zsets | ir_ZSCORE_Z128 | instr | 4,016 | 3,979 | - | 4,021 | rel: <= 4,142 (3% over 4,021) | pass |

## 61-eviction-soak

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| allkeys-lfu | evicted | keys | - | 47,035,913 | - | 34,554,346 | bound: >= 1 | pass |
| allkeys-lfu | fruitless_logs | lines | - | 0 | - | 0 | info | info |
| allkeys-lfu | oom | replies | - | 217.0 | - | 0 | info | info |
| allkeys-lfu | oom_other | replies | - | 0 | - | 0 | bound: <= 0 | pass |
| allkeys-lfu | oom_per_million | replies | - | 2.93 | - | 0 | info | info |
| allkeys-lfu | oom_queues_behind | replies | - | 217.0 | - | 0 | info | info |
| allkeys-lfu | peak_over_held | bytes | - | 3,496 | - | 243,311 | info | info |
| allkeys-lfu | writes | writes | - | 74,115,869 | - | 54,797,888 | bound: >= 1,000,000 | pass |
| allkeys-lru | evicted | keys | - | 40,154,431 | - | 33,642,602 | bound: >= 1 | pass |
| allkeys-lru | fruitless_logs | lines | - | 0 | - | 0 | info | info |
| allkeys-lru | oom | replies | - | 0 | - | 0 | info | info |
| allkeys-lru | oom_other | replies | - | 0 | - | 0 | bound: <= 0 | pass |
| allkeys-lru | oom_per_million | replies | - | 0 | - | 0 | info | info |
| allkeys-lru | oom_queues_behind | replies | - | 0 | - | 0 | info | info |
| allkeys-lru | peak_over_held | bytes | - | 4,648 | - | 180,913 | info | info |
| allkeys-lru | writes | writes | - | 69,209,579 | - | 57,285,571 | bound: >= 1,000,000 | pass |

## 62-probabilistic-types

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| one-key | cf_add_per_s | cmds/s | - | 903,060 | 934,775 | 834,185 | rel: >= 766,189 (10% under 851,321, recorded 834,185 scaled by host speed 1.02x (host))<br>vs_redis: 1.04x Redis <= 1.15x | pass<br>pass |
| one-key | cf_exists_per_s | cmds/s | - | 1,202,401 | 1,184,004 | 1,208,834 | rel: >= 1,110,300 (10% under 1,233,666, recorded 1,208,834 scaled by host speed 1.02x (host))<br>vs_redis: 0.98x Redis <= 1.05x | pass<br>pass |
| one-key | cms_incrby_per_s | cmds/s | - | 1,069,943 | 1,050,135 | 1,032,857 | rel: >= 948,667 (10% under 1,054,075, recorded 1,032,857 scaled by host speed 1.02x (host))<br>vs_redis: 0.98x Redis <= 1.1x | pass<br>pass |
| one-key | cms_query_per_s | cmds/s | - | 1,120,891 | 1,152,728 | 1,086,164 | rel: >= 997,629 (10% under 1,108,477, recorded 1,086,164 scaled by host speed 1.02x (host))<br>vs_redis: 1.03x Redis <= 1.15x | pass<br>pass |
| one-key | tdigest_add_per_s | cmds/s | - | 1,028,548 | 1,082,694 | 1,030,879 | rel: >= 946,850 (10% under 1,052,055, recorded 1,030,879 scaled by host speed 1.02x (host))<br>vs_redis: 1.05x Redis <= 1.2x | pass<br>pass |
| one-key | tdigest_quantile_per_s | cmds/s | - | 1,057,212 | 1,013,940 | 1,034,635 | rel: >= 950,300 (10% under 1,055,889, recorded 1,034,635 scaled by host speed 1.02x (host))<br>vs_redis: 0.96x Redis <= 1.1x | pass<br>pass |
| one-key | topk_add_per_s | cmds/s | - | 872,467 | 1,148,359 | 854,046 | rel: >= 784,431 (10% under 871,590, recorded 854,046 scaled by host speed 1.02x (host))<br>vs_redis: 1.32x Redis <= 1.5x | pass<br>pass |
| one-key | topk_query_per_s | cmds/s | - | 1,119,047 | 1,204,662 | 1,124,135 | rel: >= 1,032,504 (10% under 1,147,227, recorded 1,124,135 scaled by host speed 1.02x (host))<br>vs_redis: 1.08x Redis <= 1.2x | pass<br>pass |

## 65-hll-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| n1 | bytes_per_hll_1 | B | 12,375 | - | 98.50 | 66.39 | rel: no candidate value<br>vs_redis: no candidate value<br>vs_v1_2_2: no candidate value | skip<br>skip<br>skip |
| n1 | count_1 | elements | 1 | - | 1 | 1 | bound: no candidate value | skip |
| n1 | encoding_1 | code | 2 | - | 1 | 1 | bound: no candidate value | skip |
| n1 | load_1_s | s | 0.119 | - | 0.0653 | 0.0712 | info | info |
| n1 | rss_per_hll_1 | B | 12,456 | - | 113.9 | 162.2 | info | info |
| n1 | strlen_1 | B | 12,304 | - | 21.00 | 21.00 | bound: no candidate value<br>vs_redis: no candidate value | skip<br>skip |
| n1 | usage_1 | B | 14,336 | - | 79.00 | 64.00 | info | info |
| n10 | bytes_per_hll_10 | B | 12,375 | - | 149.6 | 98.19 | rel: no candidate value<br>vs_redis: no candidate value<br>vs_v1_2_2: no candidate value | skip<br>skip<br>skip |
| n10 | count_10 | elements | 10.00 | - | 10.00 | 10.00 | bound: no candidate value | skip |
| n10 | encoding_10 | code | 2 | - | 1 | 1 | bound: no candidate value | skip |
| n10 | load_10_s | s | 0.197 | - | 0.141 | 0.145 | info | info |
| n10 | rss_per_hll_10 | B | 12,465 | - | 160.6 | 192.9 | info | info |
| n10 | strlen_10 | B | 12,304 | - | 48.00 | 48.00 | bound: no candidate value<br>vs_redis: no candidate value | skip<br>skip |
| n10 | usage_10 | B | 14,336 | - | 127.0 | 80.00 | info | info |
| n100 | bytes_per_hll_100 | B | 12,375 | - | 508.6 | 333.9 | rel: no candidate value<br>vs_redis: no candidate value<br>vs_v1_2_2: no candidate value | skip<br>skip<br>skip |
| n100 | count_100 | elements | 100.0 | - | 100.0 | 100.0 | bound: no candidate value | skip |
| n100 | encoding_100 | code | 2 | - | 1 | 1 | bound: no candidate value | skip |
| n100 | load_100_s | s | 1.07 | - | 1.17 | 1.15 | info | info |
| n100 | rss_per_hll_100 | B | 12,458 | - | 523.9 | 425.6 | info | info |
| n100 | strlen_100 | B | 12,304 | - | 289.0 | 289.0 | bound: no candidate value<br>vs_redis: no candidate value | skip<br>skip |
| n100 | usage_100 | B | 14,336 | - | 415.0 | 384.0 | info | info |

## Not run this time

`04-long-commands/tokio/dbsize`, `04-long-commands/tokio/del_cmd_ms`, `04-long-commands/tokio/del_probes_stalled`, `04-long-commands/tokio/del_reply`, `04-long-commands/tokio/del_worst_ping_max_ms`, `04-long-commands/tokio/del_worst_ping_ms`, `04-long-commands/tokio/keys_cmd_ms`, `04-long-commands/tokio/keys_probes_stalled`, `04-long-commands/tokio/keys_reply`, `04-long-commands/tokio/keys_worst_ping_max_ms`, `04-long-commands/tokio/keys_worst_ping_ms`, `04-long-commands/tokio/scan_cmd_ms`, `04-long-commands/tokio/scan_probes_stalled`, `04-long-commands/tokio/scan_reply`, `04-long-commands/tokio/scan_worst_ping_max_ms`, `04-long-commands/tokio/scan_worst_ping_ms`, `04-long-commands/uring/dbsize`, `04-long-commands/uring/del_cmd_ms`, `04-long-commands/uring/del_least_worst_ping_ms`, `04-long-commands/uring/del_probes_stalled`, `04-long-commands/uring/del_reply`, `04-long-commands/uring/del_worst_ping_max_ms`, `04-long-commands/uring/del_worst_ping_ms`, `04-long-commands/uring/keys_cmd_ms`, `04-long-commands/uring/keys_least_worst_ping_ms`, `04-long-commands/uring/keys_probes_stalled`, `04-long-commands/uring/keys_reply`, `04-long-commands/uring/keys_worst_ping_max_ms`, `04-long-commands/uring/keys_worst_ping_ms`, `04-long-commands/uring/scan_cmd_ms`, `04-long-commands/uring/scan_least_worst_ping_ms`, `04-long-commands/uring/scan_probes_stalled`, `04-long-commands/uring/scan_reply`, `04-long-commands/uring/scan_worst_ping_max_ms`, `04-long-commands/uring/scan_worst_ping_ms`, `04-long-commands/uring1/dbsize`, `04-long-commands/uring1/del_cmd_ms`, `04-long-commands/uring1/del_get_over_10ms`, `04-long-commands/uring1/del_get_p999_ms`, `04-long-commands/uring1/del_get_worst_ms`, `04-long-commands/uring1/del_multi_cmd_ms`, `04-long-commands/uring1/del_multi_get_over_10ms`, `04-long-commands/uring1/del_multi_get_p999_ms`, `04-long-commands/uring1/del_multi_get_worst_ms`, `04-long-commands/uring1/del_multi_probes_stalled`, `04-long-commands/uring1/del_multi_reply`, `04-long-commands/uring1/del_multi_set_over_10ms`, `04-long-commands/uring1/del_multi_set_p999_ms`, `04-long-commands/uring1/del_multi_set_worst_ms`, `04-long-commands/uring1/del_multi_worst_ping_max_ms`, `04-long-commands/uring1/del_multi_worst_ping_ms`, `04-long-commands/uring1/del_probes_stalled`, `04-long-commands/uring1/del_reply`, `04-long-commands/uring1/del_set_over_10ms`, `04-long-commands/uring1/del_set_p999_ms`, `04-long-commands/uring1/del_set_worst_ms`, `04-long-commands/uring1/del_worst_ping_max_ms`, `04-long-commands/uring1/del_worst_ping_ms`, `04-long-commands/uring1/hgetall_cmd_ms`, `04-long-commands/uring1/hgetall_get_over_10ms`, `04-long-commands/uring1/hgetall_get_p999_ms`, `04-long-commands/uring1/hgetall_get_worst_ms`, `04-long-commands/uring1/hgetall_probes_stalled`, `04-long-commands/uring1/hgetall_reply`, `04-long-commands/uring1/hgetall_set_over_10ms`, `04-long-commands/uring1/hgetall_set_p999_ms`, `04-long-commands/uring1/hgetall_set_worst_ms`, `04-long-commands/uring1/hgetall_worst_ping_max_ms`, `04-long-commands/uring1/hgetall_worst_ping_ms`, `04-long-commands/uring1/keys_cmd_ms`, `04-long-commands/uring1/keys_get_over_10ms`, `04-long-commands/uring1/keys_get_p999_ms`, `04-long-commands/uring1/keys_get_worst_ms`, `04-long-commands/uring1/keys_probes_stalled`, `04-long-commands/uring1/keys_reply`, `04-long-commands/uring1/keys_set_over_10ms`, `04-long-commands/uring1/keys_set_p999_ms`, `04-long-commands/uring1/keys_set_worst_ms`, `04-long-commands/uring1/keys_worst_ping_max_ms`, `04-long-commands/uring1/keys_worst_ping_ms`, `04-long-commands/uring1/scan_cmd_ms`, `04-long-commands/uring1/scan_get_over_10ms`, `04-long-commands/uring1/scan_get_p999_ms`, `04-long-commands/uring1/scan_get_worst_ms`, `04-long-commands/uring1/scan_probes_stalled`, `04-long-commands/uring1/scan_reply`, `04-long-commands/uring1/scan_set_over_10ms`, `04-long-commands/uring1/scan_set_p999_ms`, `04-long-commands/uring1/scan_set_worst_ms`, `04-long-commands/uring1/scan_worst_ping_max_ms`, `04-long-commands/uring1/scan_worst_ping_ms`, `18-mastodon-feed-fanout/default/bytes_per_member`, `18-mastodon-feed-fanout/default/feeds`, `18-mastodon-feed-fanout/default/ops_c200`, `18-mastodon-feed-fanout/default/ops_c500`, `18-mastodon-feed-fanout/default/ops_paced`, `18-mastodon-feed-fanout/default/p99_ms_c200`, `18-mastodon-feed-fanout/default/p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_c200`, `18-mastodon-feed-fanout/default/read_p50_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_paced`, `18-mastodon-feed-fanout/default/read_p99_ms_c200`, `18-mastodon-feed-fanout/default/read_p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p99_ms_paced`, `18-mastodon-feed-fanout/default/used_memory_mib`, `19-hash-memory/plain/bytes_per_field_10`, `19-hash-memory/plain/bytes_per_field_100`, `19-hash-memory/plain/bytes_per_field_1000`, `19-hash-memory/plain/bytes_per_field_100000`, `19-hash-memory/plain/bytes_per_field_3000000`, `19-hash-memory/plain/bytes_per_field_3211264`, `19-hash-memory/plain/bytes_per_field_3211265`, `19-hash-memory/plain/encoding_10`, `19-hash-memory/plain/encoding_100`, `19-hash-memory/plain/encoding_1000`, `19-hash-memory/plain/encoding_100000`, `19-hash-memory/plain/encoding_3000000`, `19-hash-memory/plain/encoding_3211264`, `19-hash-memory/plain/encoding_3211265`, `19-hash-memory/plain/load_100000_s`, `19-hash-memory/plain/load_1000_s`, `19-hash-memory/plain/load_100_s`, `19-hash-memory/plain/load_10_s`, `19-hash-memory/plain/load_3000000_s`, `19-hash-memory/plain/load_3211264_s`, `19-hash-memory/plain/load_3211265_s`, `19-hash-memory/small-table/encoding_small_table`, `19-hash-memory/small-table/load_small_table_s`, `19-hash-memory/small-table/memory_usage_small_table`, `19-hash-memory/small-table/rss_per_key_small_table`, `19-hash-memory/small-table/used_per_key_small_table`, `19-hash-memory/ttl/bytes_per_field_10`, `19-hash-memory/ttl/bytes_per_field_100`, `19-hash-memory/ttl/bytes_per_field_1000`, `19-hash-memory/ttl/bytes_per_field_100000`, `19-hash-memory/ttl/bytes_per_field_3000000`, `19-hash-memory/ttl/bytes_per_field_3211264`, `19-hash-memory/ttl/bytes_per_field_3211265`, `19-hash-memory/ttl/encoding_10`, `19-hash-memory/ttl/encoding_100`, `19-hash-memory/ttl/encoding_1000`, `19-hash-memory/ttl/encoding_100000`, `19-hash-memory/ttl/encoding_3000000`, `19-hash-memory/ttl/encoding_3211264`, `19-hash-memory/ttl/encoding_3211265`, `19-hash-memory/ttl/load_100000_s`, `19-hash-memory/ttl/load_1000_s`, `19-hash-memory/ttl/load_100_s`, `19-hash-memory/ttl/load_10_s`, `19-hash-memory/ttl/load_3000000_s`, `19-hash-memory/ttl/load_3211264_s`, `19-hash-memory/ttl/load_3211265_s`, `20-envoy-ratelimit/default/keys_without_ttl`, `20-envoy-ratelimit/default/ops_c200`, `20-envoy-ratelimit/default/ops_c500`, `20-envoy-ratelimit/default/p99_ms_c200`, `20-envoy-ratelimit/default/p99_ms_c500`, `31-zset-memory/float/bytes_per_member_10`, `31-zset-memory/float/bytes_per_member_100`, `31-zset-memory/float/bytes_per_member_1000`, `31-zset-memory/float/bytes_per_member_100000`, `31-zset-memory/float/bytes_per_member_128`, `31-zset-memory/float/bytes_per_member_129`, `31-zset-memory/float/bytes_per_member_3000000`, `31-zset-memory/float/encoding_10`, `31-zset-memory/float/encoding_100`, `31-zset-memory/float/encoding_1000`, `31-zset-memory/float/encoding_100000`, `31-zset-memory/float/encoding_128`, `31-zset-memory/float/encoding_129`, `31-zset-memory/float/encoding_3000000`, `31-zset-memory/float/load_100000_s`, `31-zset-memory/float/load_1000_s`, `31-zset-memory/float/load_100_s`, `31-zset-memory/float/load_10_s`, `31-zset-memory/float/load_128_s`, `31-zset-memory/float/load_129_s`, `31-zset-memory/float/load_3000000_s`, `31-zset-memory/int/bytes_per_member_10`, `31-zset-memory/int/bytes_per_member_100`, `31-zset-memory/int/bytes_per_member_1000`, `31-zset-memory/int/bytes_per_member_100000`, `31-zset-memory/int/bytes_per_member_128`, `31-zset-memory/int/bytes_per_member_129`, `31-zset-memory/int/bytes_per_member_3000000`, `31-zset-memory/int/encoding_10`, `31-zset-memory/int/encoding_100`, `31-zset-memory/int/encoding_1000`, `31-zset-memory/int/encoding_100000`, `31-zset-memory/int/encoding_128`, `31-zset-memory/int/encoding_129`, `31-zset-memory/int/encoding_3000000`, `31-zset-memory/int/load_100000_s`, `31-zset-memory/int/load_1000_s`, `31-zset-memory/int/load_100_s`, `31-zset-memory/int/load_10_s`, `31-zset-memory/int/load_128_s`, `31-zset-memory/int/load_129_s`, `31-zset-memory/int/load_3000000_s`, `34-kong-ratelimit/default/eval_plain_keys_without_ttl`, `34-kong-ratelimit/default/eval_plain_ops_c200`, `34-kong-ratelimit/default/eval_plain_ops_c500`, `34-kong-ratelimit/default/eval_plain_p99_ms_c200`, `34-kong-ratelimit/default/eval_plain_p99_ms_c500`, `34-kong-ratelimit/default/eval_tag_keys_without_ttl`, `34-kong-ratelimit/default/eval_tag_ops_c200`, `34-kong-ratelimit/default/eval_tag_ops_c500`, `34-kong-ratelimit/default/eval_tag_p99_ms_c200`, `34-kong-ratelimit/default/eval_tag_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_plain_ops_c200`, `34-kong-ratelimit/default/evalsha_plain_ops_c500`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_tag_ops_c200`, `34-kong-ratelimit/default/evalsha_tag_ops_c500`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c500`, `34-kong-ratelimit/serial/eval_plain_keys_without_ttl`, `34-kong-ratelimit/serial/eval_plain_ops_c200`, `34-kong-ratelimit/serial/eval_plain_ops_c500`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c200`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c500`, `34-kong-ratelimit/serial/eval_tag_keys_without_ttl`, `34-kong-ratelimit/serial/eval_tag_ops_c200`, `34-kong-ratelimit/serial/eval_tag_ops_c500`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c200`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_plain_ops_c200`, `34-kong-ratelimit/serial/evalsha_plain_ops_c500`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_tag_ops_c200`, `34-kong-ratelimit/serial/evalsha_tag_ops_c500`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c500`, `36-litellm-ratelimit/default/keys_without_ttl`, `36-litellm-ratelimit/default/parallel_key_team_ops_c200`, `36-litellm-ratelimit/default/parallel_key_team_ops_c500`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/request_mix_ops_c200`, `36-litellm-ratelimit/default/request_mix_ops_c500`, `36-litellm-ratelimit/default/request_mix_p99_ms_c200`, `36-litellm-ratelimit/default/request_mix_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_ops_c200`, `36-litellm-ratelimit/default/rpm_key_ops_c500`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_team_ops_c200`, `36-litellm-ratelimit/default/rpm_key_team_ops_c500`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/tpm_key_team_ops_c200`, `36-litellm-ratelimit/default/tpm_key_team_ops_c500`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c500`, `38-centrifuge-history/default/list_add_many_per_s`, `38-centrifuge-history/default/list_add_one_per_s`, `38-centrifuge-history/default/list_read_many_per_s`, `38-centrifuge-history/default/list_read_one_per_s`, `38-centrifuge-history/default/stream_add_many_per_s`, `38-centrifuge-history/default/stream_add_one_per_s`, `38-centrifuge-history/default/xrange_many_per_s`, `38-centrifuge-history/default/xrange_one_per_s`, `38-centrifuge-history/default/xrevrange_many_per_s`, `38-centrifuge-history/default/xrevrange_one_per_s`, `38-centrifuge-history/threads4/list_add_many_per_s`, `38-centrifuge-history/threads4/list_add_one_per_s`, `38-centrifuge-history/threads4/list_read_many_per_s`, `38-centrifuge-history/threads4/list_read_one_per_s`, `38-centrifuge-history/threads4/stream_add_many_per_s`, `38-centrifuge-history/threads4/stream_add_one_per_s`, `38-centrifuge-history/threads4/xrange_many_per_s`, `38-centrifuge-history/threads4/xrange_one_per_s`, `38-centrifuge-history/threads4/xrevrange_many_per_s`, `38-centrifuge-history/threads4/xrevrange_one_per_s`, `39-bgsave-strings/mixed/bgsave_ok`, `39-bgsave-strings/mixed/bgsave_s`, `39-bgsave-strings/mixed/fits_1_5gib`, `39-bgsave-strings/mixed/idle_mib`, `39-bgsave-strings/mixed/peak_mib`, `39-bgsave-strings/mixed/peak_x_idle`, `39-bgsave-strings/mixed/writes`, `39-bgsave-strings/small64/bgsave_ok`, `39-bgsave-strings/small64/bgsave_s`, `39-bgsave-strings/small64/fits_1_5gib`, `39-bgsave-strings/small64/idle_mib`, `39-bgsave-strings/small64/peak_mib`, `39-bgsave-strings/small64/peak_x_idle`, `39-bgsave-strings/small64/writes`, `40-wp-object-cache/d2048/bytes_per_key`, `40-wp-object-cache/d2048/get_p50_ms`, `40-wp-object-cache/d2048/get_p99_ms`, `40-wp-object-cache/d2048/get_rps`, `40-wp-object-cache/d2048/keys`, `40-wp-object-cache/d2048/rss_mib`, `40-wp-object-cache/d2048/set_p50_ms`, `40-wp-object-cache/d2048/set_p99_ms`, `40-wp-object-cache/d2048/set_rps`, `40-wp-object-cache/d2048/used_memory_mib`, `40-wp-object-cache/d512/bytes_per_key`, `40-wp-object-cache/d512/get_p50_ms`, `40-wp-object-cache/d512/get_p99_ms`, `40-wp-object-cache/d512/get_rps`, `40-wp-object-cache/d512/keys`, `40-wp-object-cache/d512/rss_mib`, `40-wp-object-cache/d512/set_p50_ms`, `40-wp-object-cache/d512/set_p99_ms`, `40-wp-object-cache/d512/set_rps`, `40-wp-object-cache/d512/used_memory_mib`, `41-ft-hnsw-vs-redis/d384/build_docs_per_s`, `41-ft-hnsw-vs-redis/d384/narrow_default_qps`, `41-ft-hnsw-vs-redis/d384/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_default_qps`, `41-ft-hnsw-vs-redis/d384/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef100_qps`, `41-ft-hnsw-vs-redis/d384/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef200_qps`, `41-ft-hnsw-vs-redis/d384/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef50_qps`, `41-ft-hnsw-vs-redis/d384/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d384/peak_rss_mib`, `41-ft-hnsw-vs-redis/d384/wide_default_qps`, `41-ft-hnsw-vs-redis/d384/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/build_docs_per_s`, `41-ft-hnsw-vs-redis/d64/knn_max_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/knn_p99_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/narrow_default_qps`, `41-ft-hnsw-vs-redis/d64/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_default_qps`, `41-ft-hnsw-vs-redis/d64/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef100_qps`, `41-ft-hnsw-vs-redis/d64/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef200_qps`, `41-ft-hnsw-vs-redis/d64/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef50_qps`, `41-ft-hnsw-vs-redis/d64/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/peak_rss_mib`, `41-ft-hnsw-vs-redis/d64/wide_default_qps`, `41-ft-hnsw-vs-redis/d64/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef50_recall_at_10`, `42-alone-scripts-mix/default/appwrite_ops_c200`, `42-alone-scripts-mix/default/appwrite_ops_c500`, `42-alone-scripts-mix/default/appwrite_p50_ms_c200`, `42-alone-scripts-mix/default/appwrite_p50_ms_c500`, `42-alone-scripts-mix/default/appwrite_p999_ms_c200`, `42-alone-scripts-mix/default/appwrite_p999_ms_c500`, `42-alone-scripts-mix/default/appwrite_p99_ms_c200`, `42-alone-scripts-mix/default/appwrite_p99_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_ops_c200`, `42-alone-scripts-mix/default/appwrite_tag_ops_c500`, `42-alone-scripts-mix/default/appwrite_tag_p50_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p50_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_p999_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p999_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_p99_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p99_ms_c500`, `42-alone-scripts-mix/default/cad_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/cad_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/cad_ops_c200`, `42-alone-scripts-mix/default/cad_ops_c500`, `42-alone-scripts-mix/default/cad_p50_ms_c200`, `42-alone-scripts-mix/default/cad_p50_ms_c500`, `42-alone-scripts-mix/default/cad_p999_ms_c200`, `42-alone-scripts-mix/default/cad_p999_ms_c500`, `42-alone-scripts-mix/default/cad_p99_ms_c200`, `42-alone-scripts-mix/default/cad_p99_ms_c500`, `42-alone-scripts-mix/default/cad_tag_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/cad_tag_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/cad_tag_ops_c200`, `42-alone-scripts-mix/default/cad_tag_ops_c500`, `42-alone-scripts-mix/default/cad_tag_p50_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p50_ms_c500`, `42-alone-scripts-mix/default/cad_tag_p999_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p999_ms_c500`, `42-alone-scripts-mix/default/cad_tag_p99_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/nextcloud_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_ops_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_ops_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p50_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p50_ms_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p999_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p999_ms_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p99_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_ops_c200`, `42-alone-scripts-mix/default/nextcloud_ops_c500`, `42-alone-scripts-mix/default/nextcloud_p50_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p50_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p999_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p999_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p99_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p99_over_noscript_c200`, `42-alone-scripts-mix/default/nextcloud_p99_over_noscript_c500`, `42-alone-scripts-mix/default/superset_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/superset_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/superset_ops_c200`, `42-alone-scripts-mix/default/superset_ops_c500`, `42-alone-scripts-mix/default/superset_p50_ms_c200`, `42-alone-scripts-mix/default/superset_p50_ms_c500`, `42-alone-scripts-mix/default/superset_p999_ms_c200`, `42-alone-scripts-mix/default/superset_p999_ms_c500`, `42-alone-scripts-mix/default/superset_p99_ms_c200`, `42-alone-scripts-mix/default/superset_p99_ms_c500`, `43-slab-churn/b100-c10/load_rss_mib`, `43-slab-churn/b100-c10/load_used_mib`, `43-slab-churn/b100-c10/peak_rss_mib`, `43-slab-churn/b100-c10/peak_vs_off`, `43-slab-churn/b100-c10/peak_x_load`, `43-slab-churn/b100-c10/peak_x_load_off`, `43-slab-churn/b100-c10/settled_rss_mib`, `43-slab-churn/b100-c10/settled_used_mib`, `43-slab-churn/b100-c10/settled_x_load`, `43-slab-churn/b100-c20/load_rss_mib`, `43-slab-churn/b100-c20/load_used_mib`, `43-slab-churn/b100-c20/peak_rss_mib`, `43-slab-churn/b100-c20/peak_vs_off`, `43-slab-churn/b100-c20/peak_x_load`, `43-slab-churn/b100-c20/peak_x_load_off`, `43-slab-churn/b100-c20/settled_rss_mib`, `43-slab-churn/b100-c20/settled_used_mib`, `43-slab-churn/b100-c20/settled_x_load`, `43-slab-churn/kb1-c10/load_rss_mib`, `43-slab-churn/kb1-c10/load_used_mib`, `43-slab-churn/kb1-c10/peak_rss_mib`, `43-slab-churn/kb1-c10/peak_vs_off`, `43-slab-churn/kb1-c10/peak_x_load`, `43-slab-churn/kb1-c10/peak_x_load_off`, `43-slab-churn/kb1-c10/settled_rss_mib`, `43-slab-churn/kb1-c10/settled_used_mib`, `43-slab-churn/kb1-c10/settled_x_load`, `43-slab-churn/kb1-c20/load_rss_mib`, `43-slab-churn/kb1-c20/load_used_mib`, `43-slab-churn/kb1-c20/peak_rss_mib`, `43-slab-churn/kb1-c20/peak_vs_off`, `43-slab-churn/kb1-c20/peak_x_load`, `43-slab-churn/kb1-c20/peak_x_load_off`, `43-slab-churn/kb1-c20/settled_rss_mib`, `43-slab-churn/kb1-c20/settled_used_mib`, `43-slab-churn/kb1-c20/settled_x_load`, `43-slab-churn/mixed-c10/load_rss_mib`, `43-slab-churn/mixed-c10/load_used_mib`, `43-slab-churn/mixed-c10/peak_rss_mib`, `43-slab-churn/mixed-c10/peak_x_load`, `43-slab-churn/mixed-c10/settled_rss_mib`, `43-slab-churn/mixed-c10/settled_used_mib`, `43-slab-churn/mixed-c10/settled_x_load`, `43-slab-churn/mixed-c20/load_rss_mib`, `43-slab-churn/mixed-c20/load_used_mib`, `43-slab-churn/mixed-c20/peak_rss_mib`, `43-slab-churn/mixed-c20/peak_x_load`, `43-slab-churn/mixed-c20/settled_rss_mib`, `43-slab-churn/mixed-c20/settled_used_mib`, `43-slab-churn/mixed-c20/settled_x_load`, `43-slab-churn/pass-latency/get_ops_per_s_pass`, `43-slab-churn/pass-latency/get_p999_ms`, `43-slab-churn/pass-latency/get_p99_excess_ms`, `43-slab-churn/pass-latency/get_p99_idle_ms`, `43-slab-churn/pass-latency/get_p99_ms`, `43-slab-churn/pass-latency/get_p99_pass_over_idle`, `43-slab-churn/pass-latency/pass_s`, `43-slab-churn/pass-latency/set_ops_per_s_pass`, `43-slab-churn/pass-latency/set_p999_ms`, `43-slab-churn/pass-latency/set_p99_excess_ms`, `43-slab-churn/pass-latency/set_p99_idle_ms`, `43-slab-churn/pass-latency/set_p99_ms`, `43-slab-churn/pass-latency/set_p99_pass_over_idle`, `43-slab-churn/snapshot/bgsave_rss_mib`, `43-slab-churn/snapshot/final_rss_mib`, `43-slab-churn/snapshot/final_used_mib`, `43-slab-churn/snapshot/final_x_used`, `43-slab-churn/snapshot/load_rss_mib`, `43-slab-churn/snapshot/peak_rss_mib`, `43-slab-churn/snapshot/rewrite_rss_mib`, `44-vector-sets-hnsw/cohere768_100k/bytes_per_vector`, `44-vector-sets-hnsw/cohere768_100k/graph_ready_s`, `44-vector-sets-hnsw/cohere768_100k/recall_at_10`, `44-vector-sets-hnsw/cohere768_100k/vadd_per_s`, `44-vector-sets-hnsw/cohere768_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/cohere768_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/cohere768_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/cohere768_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/cohere768_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/cohere768_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/cohere768_100k/vsim_qps_c1`, `44-vector-sets-hnsw/cohere768_100k/vsim_qps_c50`, `44-vector-sets-hnsw/cohere768_100k/vsim_qps_c8`, `44-vector-sets-hnsw/cohere768_100k_noquant/bytes_per_vector`, `44-vector-sets-hnsw/cohere768_100k_noquant/graph_ready_s`, `44-vector-sets-hnsw/cohere768_100k_noquant/recall_at_10`, `44-vector-sets-hnsw/cohere768_100k_noquant/vadd_per_s`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p50_ms_c1`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p50_ms_c50`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p50_ms_c8`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p99_ms_c1`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p99_ms_c50`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_p99_ms_c8`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_qps_c1`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_qps_c50`, `44-vector-sets-hnsw/cohere768_100k_noquant/vsim_qps_c8`, `44-vector-sets-hnsw/glove100_100k/bytes_per_vector`, `44-vector-sets-hnsw/glove100_100k/graph_ready_s`, `44-vector-sets-hnsw/glove100_100k/recall_at_10`, `44-vector-sets-hnsw/glove100_100k/vadd_per_s`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c1`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c50`, `44-vector-sets-hnsw/glove100_100k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k/recall_at_10`, `44-vector-sets-hnsw/sift128_100k/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k_default/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k_default/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k_default/recall_at_10`, `44-vector-sets-hnsw/sift128_100k_default/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k_default/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/bytes_per_vector`, `44-vector-sets-hnsw/sift128_100k_noquant/graph_ready_s`, `44-vector-sets-hnsw/sift128_100k_noquant/recall_at_10`, `44-vector-sets-hnsw/sift128_100k_noquant/vadd_per_s`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_100k_noquant/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_10k/bytes_per_vector`, `44-vector-sets-hnsw/sift128_10k/graph_ready_s`, `44-vector-sets-hnsw/sift128_10k/recall_at_10`, `44-vector-sets-hnsw/sift128_10k/vadd_per_s`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_10k/vsim_qps_c8`, `44-vector-sets-hnsw/sift128_1m/bytes_per_vector`, `44-vector-sets-hnsw/sift128_1m/graph_ready_s`, `44-vector-sets-hnsw/sift128_1m/recall_at_10`, `44-vector-sets-hnsw/sift128_1m/vadd_per_s`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_p50_ms_c8`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_p99_ms_c8`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c1`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c50`, `44-vector-sets-hnsw/sift128_1m/vsim_qps_c8`, `46-values-near-slab-limits/near-2k/cpu_step_2016_2028`, `46-values-near-slab-limits/near-2k/cpu_us_1900`, `46-values-near-slab-limits/near-2k/cpu_us_2000`, `46-values-near-slab-limits/near-2k/cpu_us_2016`, `46-values-near-slab-limits/near-2k/cpu_us_2028`, `46-values-near-slab-limits/near-2k/cpu_us_2100`, `46-values-near-slab-limits/near-2k/cpu_us_2200`, `46-values-near-slab-limits/near-2k/rss_b_1900`, `46-values-near-slab-limits/near-2k/rss_b_2000`, `46-values-near-slab-limits/near-2k/rss_b_2016`, `46-values-near-slab-limits/near-2k/rss_b_2028`, `46-values-near-slab-limits/near-2k/rss_b_2100`, `46-values-near-slab-limits/near-2k/rss_b_2200`, `46-values-near-slab-limits/near-2k/set_kops_1900`, `46-values-near-slab-limits/near-2k/set_kops_2000`, `46-values-near-slab-limits/near-2k/set_kops_2016`, `46-values-near-slab-limits/near-2k/set_kops_2028`, `46-values-near-slab-limits/near-2k/set_kops_2100`, `46-values-near-slab-limits/near-2k/set_kops_2200`, `46-values-near-slab-limits/near-2k/step_2016_2028`, `46-values-near-slab-limits/near-2k/used_b_1900`, `46-values-near-slab-limits/near-2k/used_b_2000`, `46-values-near-slab-limits/near-2k/used_b_2016`, `46-values-near-slab-limits/near-2k/used_b_2028`, `46-values-near-slab-limits/near-2k/used_b_2100`, `46-values-near-slab-limits/near-2k/used_b_2200`, `46-values-near-slab-limits/near-2k/worst_overhead_pct`, `46-values-near-slab-limits/near-4k/cpu_step_4048_4056`, `46-values-near-slab-limits/near-4k/cpu_step_4064_4072`, `46-values-near-slab-limits/near-4k/cpu_step_4088_4100`, `46-values-near-slab-limits/near-4k/cpu_us_3500`, `46-values-near-slab-limits/near-4k/cpu_us_3600`, `46-values-near-slab-limits/near-4k/cpu_us_3700`, `46-values-near-slab-limits/near-4k/cpu_us_3800`, `46-values-near-slab-limits/near-4k/cpu_us_3900`, `46-values-near-slab-limits/near-4k/cpu_us_4000`, `46-values-near-slab-limits/near-4k/cpu_us_4048`, `46-values-near-slab-limits/near-4k/cpu_us_4056`, `46-values-near-slab-limits/near-4k/cpu_us_4064`, `46-values-near-slab-limits/near-4k/cpu_us_4072`, `46-values-near-slab-limits/near-4k/cpu_us_4088`, `46-values-near-slab-limits/near-4k/cpu_us_4100`, `46-values-near-slab-limits/near-4k/cpu_us_4200`, `46-values-near-slab-limits/near-4k/cpu_us_4300`, `46-values-near-slab-limits/near-4k/cpu_us_4400`, `46-values-near-slab-limits/near-4k/cpu_us_4500`, `46-values-near-slab-limits/near-4k/rss_b_3500`, `46-values-near-slab-limits/near-4k/rss_b_3600`, `46-values-near-slab-limits/near-4k/rss_b_3700`, `46-values-near-slab-limits/near-4k/rss_b_3800`, `46-values-near-slab-limits/near-4k/rss_b_3900`, `46-values-near-slab-limits/near-4k/rss_b_4000`, `46-values-near-slab-limits/near-4k/rss_b_4048`, `46-values-near-slab-limits/near-4k/rss_b_4056`, `46-values-near-slab-limits/near-4k/rss_b_4064`, `46-values-near-slab-limits/near-4k/rss_b_4072`, `46-values-near-slab-limits/near-4k/rss_b_4088`, `46-values-near-slab-limits/near-4k/rss_b_4100`, `46-values-near-slab-limits/near-4k/rss_b_4200`, `46-values-near-slab-limits/near-4k/rss_b_4300`, `46-values-near-slab-limits/near-4k/rss_b_4400`, `46-values-near-slab-limits/near-4k/rss_b_4500`, `46-values-near-slab-limits/near-4k/set_kops_3500`, `46-values-near-slab-limits/near-4k/set_kops_3600`, `46-values-near-slab-limits/near-4k/set_kops_3700`, `46-values-near-slab-limits/near-4k/set_kops_3800`, `46-values-near-slab-limits/near-4k/set_kops_3900`, `46-values-near-slab-limits/near-4k/set_kops_4000`, `46-values-near-slab-limits/near-4k/set_kops_4048`, `46-values-near-slab-limits/near-4k/set_kops_4056`, `46-values-near-slab-limits/near-4k/set_kops_4064`, `46-values-near-slab-limits/near-4k/set_kops_4072`, `46-values-near-slab-limits/near-4k/set_kops_4088`, `46-values-near-slab-limits/near-4k/set_kops_4100`, `46-values-near-slab-limits/near-4k/set_kops_4200`, `46-values-near-slab-limits/near-4k/set_kops_4300`, `46-values-near-slab-limits/near-4k/set_kops_4400`, `46-values-near-slab-limits/near-4k/set_kops_4500`, `46-values-near-slab-limits/near-4k/step_4048_4056`, `46-values-near-slab-limits/near-4k/step_4064_4072`, `46-values-near-slab-limits/near-4k/step_4088_4100`, `46-values-near-slab-limits/near-4k/used_b_3500`, `46-values-near-slab-limits/near-4k/used_b_3600`, `46-values-near-slab-limits/near-4k/used_b_3700`, `46-values-near-slab-limits/near-4k/used_b_3800`, `46-values-near-slab-limits/near-4k/used_b_3900`, `46-values-near-slab-limits/near-4k/used_b_4000`, `46-values-near-slab-limits/near-4k/used_b_4048`, `46-values-near-slab-limits/near-4k/used_b_4056`, `46-values-near-slab-limits/near-4k/used_b_4064`, `46-values-near-slab-limits/near-4k/used_b_4072`, `46-values-near-slab-limits/near-4k/used_b_4088`, `46-values-near-slab-limits/near-4k/used_b_4100`, `46-values-near-slab-limits/near-4k/used_b_4200`, `46-values-near-slab-limits/near-4k/used_b_4300`, `46-values-near-slab-limits/near-4k/used_b_4400`, `46-values-near-slab-limits/near-4k/used_b_4500`, `46-values-near-slab-limits/near-4k/worst_overhead_pct`, `46-values-near-slab-limits/near-max/cpu_step_26192_26208`, `46-values-near-slab-limits/near-max/cpu_us_24000`, `46-values-near-slab-limits/near-max/cpu_us_25000`, `46-values-near-slab-limits/near-max/cpu_us_26000`, `46-values-near-slab-limits/near-max/cpu_us_26192`, `46-values-near-slab-limits/near-max/cpu_us_26208`, `46-values-near-slab-limits/near-max/cpu_us_27000`, `46-values-near-slab-limits/near-max/cpu_us_28000`, `46-values-near-slab-limits/near-max/rss_b_24000`, `46-values-near-slab-limits/near-max/rss_b_25000`, `46-values-near-slab-limits/near-max/rss_b_26000`, `46-values-near-slab-limits/near-max/rss_b_26192`, `46-values-near-slab-limits/near-max/rss_b_26208`, `46-values-near-slab-limits/near-max/rss_b_27000`, `46-values-near-slab-limits/near-max/rss_b_28000`, `46-values-near-slab-limits/near-max/set_kops_24000`, `46-values-near-slab-limits/near-max/set_kops_25000`, `46-values-near-slab-limits/near-max/set_kops_26000`, `46-values-near-slab-limits/near-max/set_kops_26192`, `46-values-near-slab-limits/near-max/set_kops_26208`, `46-values-near-slab-limits/near-max/set_kops_27000`, `46-values-near-slab-limits/near-max/set_kops_28000`, `46-values-near-slab-limits/near-max/step_26192_26208`, `46-values-near-slab-limits/near-max/used_b_24000`, `46-values-near-slab-limits/near-max/used_b_25000`, `46-values-near-slab-limits/near-max/used_b_26000`, `46-values-near-slab-limits/near-max/used_b_26192`, `46-values-near-slab-limits/near-max/used_b_26208`, `46-values-near-slab-limits/near-max/used_b_27000`, `46-values-near-slab-limits/near-max/used_b_28000`, `46-values-near-slab-limits/near-max/worst_overhead_pct`, `49-request-response/tokio4/c16_client_cpus`, `49-request-response/tokio4/c16_ops_per_s`, `49-request-response/tokio4/c16_p50_us`, `49-request-response/tokio4/c16_p99_us`, `49-request-response/tokio4/c16_server_cpus`, `49-request-response/tokio4/c1_client_cpus`, `49-request-response/tokio4/c1_ops_per_s`, `49-request-response/tokio4/c1_p50_us`, `49-request-response/tokio4/c1_p99_us`, `49-request-response/tokio4/c1_server_cpus`, `49-request-response/tokio4/c48_client_cpus`, `49-request-response/tokio4/c48_ops_per_s`, `49-request-response/tokio4/c48_p50_us`, `49-request-response/tokio4/c48_p99_us`, `49-request-response/tokio4/c48_server_cpus`, `49-request-response/tokio4/c4_client_cpus`, `49-request-response/tokio4/c4_ops_per_s`, `49-request-response/tokio4/c4_p50_us`, `49-request-response/tokio4/c4_p99_us`, `49-request-response/tokio4/c4_server_cpus`, `49-request-response/tokio4/c500_client_cpus`, `49-request-response/tokio4/c500_ops_per_s`, `49-request-response/tokio4/c500_p50_us`, `49-request-response/tokio4/c500_p99_us`, `49-request-response/tokio4/c500_server_cpus`, `49-request-response/tokio8/c16_client_cpus`, `49-request-response/tokio8/c16_ops_per_s`, `49-request-response/tokio8/c16_p50_us`, `49-request-response/tokio8/c16_p99_us`, `49-request-response/tokio8/c16_server_cpus`, `49-request-response/tokio8/c1_client_cpus`, `49-request-response/tokio8/c1_ops_per_s`, `49-request-response/tokio8/c1_p50_us`, `49-request-response/tokio8/c1_p99_us`, `49-request-response/tokio8/c1_server_cpus`, `49-request-response/tokio8/c48_client_cpus`, `49-request-response/tokio8/c48_ops_per_s`, `49-request-response/tokio8/c48_p50_us`, `49-request-response/tokio8/c48_p99_us`, `49-request-response/tokio8/c48_server_cpus`, `49-request-response/tokio8/c4_client_cpus`, `49-request-response/tokio8/c4_ops_per_s`, `49-request-response/tokio8/c4_p50_us`, `49-request-response/tokio8/c4_p99_us`, `49-request-response/tokio8/c4_server_cpus`, `49-request-response/tokio8/c500_client_cpus`, `49-request-response/tokio8/c500_ops_per_s`, `49-request-response/tokio8/c500_p50_us`, `49-request-response/tokio8/c500_p99_us`, `49-request-response/tokio8/c500_server_cpus`, `49-request-response/uring4/c16_client_cpus`, `49-request-response/uring4/c16_ops_per_s`, `49-request-response/uring4/c16_p50_us`, `49-request-response/uring4/c16_p99_us`, `49-request-response/uring4/c16_server_cpus`, `49-request-response/uring4/c1_client_cpus`, `49-request-response/uring4/c1_ops_per_s`, `49-request-response/uring4/c1_p50_us`, `49-request-response/uring4/c1_p99_us`, `49-request-response/uring4/c1_server_cpus`, `49-request-response/uring4/c48_client_cpus`, `49-request-response/uring4/c48_ops_per_s`, `49-request-response/uring4/c48_p50_us`, `49-request-response/uring4/c48_p99_us`, `49-request-response/uring4/c48_server_cpus`, `49-request-response/uring4/c4_client_cpus`, `49-request-response/uring4/c4_ops_per_s`, `49-request-response/uring4/c4_p50_us`, `49-request-response/uring4/c4_p99_us`, `49-request-response/uring4/c4_server_cpus`, `49-request-response/uring4/c500_client_cpus`, `49-request-response/uring4/c500_ops_per_s`, `49-request-response/uring4/c500_p50_us`, `49-request-response/uring4/c500_p99_us`, `49-request-response/uring4/c500_server_cpus`, `50-keys-wildcard/uring4/get_max_scan_ms`, `50-keys-wildcard/uring4/get_ops_noscan`, `50-keys-wildcard/uring4/get_ops_scan`, `50-keys-wildcard/uring4/get_p999_noscan_ms`, `50-keys-wildcard/uring4/get_p999_scan_ms`, `50-keys-wildcard/uring4/get_p99_scan_ms`, `50-keys-wildcard/uring4/keys_ms`, `50-keys-wildcard/uring4/keys_scan_ms`, `51-filtered-flat-knn/flat1536/big_c64_lookups_per_s`, `51-filtered-flat-knn/flat1536/big_c64_p99_ms`, `51-filtered-flat-knn/flat1536/big_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/big_c8_p99_ms`, `51-filtered-flat-knn/flat1536/load_docs_per_s`, `51-filtered-flat-knn/flat1536/none_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/none_c8_p99_ms`, `51-filtered-flat-knn/flat1536/small_c64_lookups_per_s`, `51-filtered-flat-knn/flat1536/small_c64_p99_ms`, `51-filtered-flat-knn/flat1536/small_c8_lookups_per_s`, `51-filtered-flat-knn/flat1536/small_c8_p99_ms`, `51-filtered-flat-knn/flat1536/used_memory_per_doc`, `51-filtered-flat-knn/flat1536/wrong_top5`, `54-yii2-mutex/uring4/eval_p50_us`, `54-yii2-mutex/uring4/eval_p99_us`, `54-yii2-mutex/uring4/ops_per_s`, `54-yii2-mutex/uring4/server_cpus`, `54-yii2-mutex/uring4/set_p50_us`, `54-yii2-mutex/uring4/set_p99_us`, `56-burst-between-commands/tokio/burst_cpu_us`, `56-burst-between-commands/tokio/burst_reads`, `56-burst-between-commands/tokio/slow_cpu_us`, `56-burst-between-commands/uring/burst_cpu_us`, `56-burst-between-commands/uring/burst_reads`, `56-burst-between-commands/uring/slow_cpu_us`, `63-scripts-one-key/uring2/hot_eval_ops`, `63-scripts-one-key/uring2/hot_eval_p50_us`, `63-scripts-one-key/uring2/hot_eval_p99_us`, `63-scripts-one-key/uring2/hot_evalsha_ops`, `63-scripts-one-key/uring2/hot_evalsha_p50_us`, `63-scripts-one-key/uring2/hot_evalsha_p99_us`, `63-scripts-one-key/uring2/keys_ops`, `63-scripts-one-key/uring2/keys_p50_us`, `63-scripts-one-key/uring2/keys_p99_us`, `63-scripts-one-key/uring2/tags_ops`, `63-scripts-one-key/uring2/tags_p50_us`, `63-scripts-one-key/uring2/tags_p99_us`, `63-scripts-one-key/uring4/hot_eval_ops`, `63-scripts-one-key/uring4/hot_eval_p50_us`, `63-scripts-one-key/uring4/hot_eval_p99_us`, `63-scripts-one-key/uring4/hot_evalsha_ops`, `63-scripts-one-key/uring4/hot_evalsha_p50_us`, `63-scripts-one-key/uring4/hot_evalsha_p99_us`, `63-scripts-one-key/uring4/keys_ops`, `63-scripts-one-key/uring4/keys_p50_us`, `63-scripts-one-key/uring4/keys_p99_us`, `63-scripts-one-key/uring4/tags_ops`, `63-scripts-one-key/uring4/tags_p50_us`, `63-scripts-one-key/uring4/tags_p99_us`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_hits`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/hidden_subset_sort_server_us`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_hits`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_absent_subset_server_us`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_hits`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_category_server_us`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_hits`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_p50_ms`, `64-ft-and-small-large/gorse-1m/i2i_disjoint_subset_server_us`, `64-ft-and-small-large/gorse-1m/index_bytes_per_doc`, `64-ft-and-small-large/gorse-1m/load_docs_per_s`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_hits`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_hidden_nosort_server_us`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_hits`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_hidden_sort_server_us`, `64-ft-and-small-large/gorse-1m/rec_sort_hits`, `64-ft-and-small-large/gorse-1m/rec_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/rec_sort_server_us`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_hits`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/subset_hidden_sort_server_us`, `64-ft-and-small-large/gorse-1m/subset_sort_hits`, `64-ft-and-small-large/gorse-1m/subset_sort_p50_ms`, `64-ft-and-small-large/gorse-1m/subset_sort_server_us`, `64-ft-and-small-large/gorse-1m/u2u_match_hits`, `64-ft-and-small-large/gorse-1m/u2u_match_p50_ms`, `64-ft-and-small-large/gorse-1m/u2u_match_server_us`

