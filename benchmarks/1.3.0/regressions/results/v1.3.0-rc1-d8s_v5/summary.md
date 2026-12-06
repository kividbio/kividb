# Regression suite: v1.3.0-rc1-d8s_v5

Verdict: **INVALID** (8 failed)

Why the run is invalid:

- VM size 'Standard_D8s_v5' differs from the Standard_D4s_v5 that 35-tokio-pipelined-reads, 47-bgsave-collections were recorded on

- Machine: Standard_D8s_v5, 8 vCPU, Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz, kernel 7.0.0-1017-azure, glibc 2.39
- CPU: recorded on INTEL(R) XEON(R) PLATINUM 8573C / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz / Intel(R) Xeon(R) Platinum 8473C; now Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz
- calibration (indicative only): 93.4 ms for a fixed sha256 loop, 8 cores
- Client: Python 3.12.3, redis-py 5.2.1
- v1_2_2: `kividb 1.2.2`, sha256 `38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e`, rustc 1.100.0
- candidate: `kividb 1.3.0-rc1 (default build: no Lua, no TLS)`, sha256 `5081c7d472c8785d7e1ad137febb06f31e200e39cdbf465bb9351340c2094aaa`, rustc 1.100.0
- redis: `Redis server v=8.10.2 sha=00000000:1 malloc=jemalloc-5.3.0 bits=64 build=75a9b36b1f0aa00`, sha256 `b0cd304980112fa6cd8dced524fdd6b136fd8efb802f5cf9e81610051a11891c`
- v1_2_2_full: `kividb 1.2.2`, sha256 `ac5e05fe1274fd1167780e512bc03aa103340f42525a2cef4a2a762e47317ad5`, rustc 1.100.0
- candidate_full: `kividb 1.3.0-rc1 (full build: Lua, TLS)`, sha256 `2dacc935d395a49936fc7599300260a37e819cfd68741f89749111412d81556e`, rustc 1.100.0
- --min-cpus-only: just the suites that declare min_cpus
- candidate commit: `b4e858ad`
- date: 2026-12-05; FULL=1, SCALE=1
- run time: 04-long-commands 348s, 18-mastodon-feed-fanout 777s, 19-hash-memory 387s, 20-envoy-ratelimit 447s, 29-unpipelined-commands 964s, 31-zset-memory 350s, 34-kong-ratelimit 3511s, 35-tokio-pipelined-reads 117s, 36-litellm-ratelimit 1605s, 38-centrifuge-history 724s, 39-bgsave-strings 100s, 40-wp-object-cache 337s, 41-ft-hnsw-vs-redis 359s, 42-alone-scripts-mix 2467s, 43-slab-churn 2323s, 44-vector-sets-hnsw 2231s, 46-values-near-slab-limits 2113s, 47-bgsave-collections 264s, 49-request-response 1553s, 50-keys-wildcard 91s, 51-filtered-flat-knn 466s, 54-yii2-mutex 109s, 56-burst-between-commands 23s

Host speed (this host vs the recorded one; 1.00 = same, below 1 = slower), from v1.2.2 measured in both sessions: global 0.99x over 247 metrics
- 04-long-commands/tokio: 1.00x (3 metrics)
- 04-long-commands/uring: 0.98x (3 metrics)
- 04-long-commands/uring1: 0.99x (5 metrics)
- 18-mastodon-feed-fanout/default: 1.00x (3 metrics)
- 19-hash-memory/plain: 1.00x (7 metrics)
- 19-hash-memory/small-table: 1.01x (1 metrics, too few: the recording host's factor is used)
- 19-hash-memory/ttl: 1.03x (7 metrics)
- 20-envoy-ratelimit/default: 0.97x (2 metrics, too few: the recording host's factor is used)
- 31-zset-memory/float: 1.05x (7 metrics)
- 31-zset-memory/int: 1.05x (7 metrics)
- 34-kong-ratelimit/default: 0.99x (8 metrics)
- 34-kong-ratelimit/serial: 0.99x (8 metrics)
- 35-tokio-pipelined-reads/tokio: 0.97x (3 metrics)
- 36-litellm-ratelimit/default: 0.99x (10 metrics)
- 38-centrifuge-history/default: 1.00x (10 metrics)
- 38-centrifuge-history/threads4: 0.99x (10 metrics)
- 40-wp-object-cache/d2048: 1.00x (2 metrics, too few: the recording host's factor is used)
- 40-wp-object-cache/d512: 0.98x (2 metrics, too few: the recording host's factor is used)
- 41-ft-hnsw-vs-redis/d384: 0.86x (9 metrics)
- 41-ft-hnsw-vs-redis/d64: 0.91x (10 metrics)
- 42-alone-scripts-mix/default: 1.00x (14 metrics)
- 43-slab-churn/pass-latency: 0.99x (4 metrics)
- 44-vector-sets-hnsw/glove100_100k: 1.00x (5 metrics)
- 44-vector-sets-hnsw/laion768_100k: 1.00x (5 metrics)
- 44-vector-sets-hnsw/laion768_100k_noquant: 1.00x (5 metrics)
- 44-vector-sets-hnsw/sift128_100k: 1.00x (5 metrics)
- 44-vector-sets-hnsw/sift128_100k_default: 1.00x (5 metrics)
- 44-vector-sets-hnsw/sift128_100k_noquant: 0.97x (5 metrics)
- 44-vector-sets-hnsw/sift128_10k: 0.97x (5 metrics)
- 44-vector-sets-hnsw/sift128_1m: 1.00x (5 metrics)
- 46-values-near-slab-limits/near-2k: 0.88x (6 metrics)
- 46-values-near-slab-limits/near-4k: 0.87x (16 metrics)
- 46-values-near-slab-limits/near-max: 0.87x (7 metrics)
- 49-request-response/uring4: 1.02x (15 metrics)
- 50-keys-wildcard/uring4: 1.00x (8 metrics)
- 51-filtered-flat-knn/flat1536: 1.00x (11 metrics)
- 54-yii2-mutex/uring4: 0.97x (5 metrics)
- 56-burst-between-commands/tokio: 1.08x (2 metrics, too few: the recording host's factor is used)
- 56-burst-between-commands/uring: 0.98x (2 metrics, too few: the recording host's factor is used)
- recorded on Standard_D4s_v5 / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz: 0.97x (3 metrics)
- recorded on Standard_D8s_v5 / INTEL(R) XEON(R) PLATINUM 8573C: 0.88x (55 metrics)
- recorded on Standard_D8s_v5 / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz: 1.00x (189 metrics)

## 04-long-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | dbsize | keys | 2,000,000 | 2,000,000 | 2,000,000 | 2,000,000 | bound: == 2,000,000 | pass |
| tokio | del_cmd_ms | ms | 132.7 | 96.10 | 338.0 | 135.2 | rel: <= 148.8 (10% over 135.3, recorded 135.2 scaled by host speed 1.00x (group)) | pass |
| tokio | del_probes_stalled | probes | 4 | 0 | 4 | 0 | info | info |
| tokio | del_reply | items | 1 | 1 | 1 | 1 | bound: == 1 | pass |
| tokio | del_worst_ping_max_ms | ms | 133.6 | 0.306 | 341.6 | 1.67 | bound: <= 20.00 | pass |
| tokio | del_worst_ping_ms | ms | 132.2 | 0.107 | 337.5 | 0.754 | bound: <= 20.00 | pass |
| tokio | keys_cmd_ms | ms | 139.2 | 63.68 | 216.9 | 89.24 | rel: <= 98.18 (10% over 89.25, recorded 89.24 scaled by host speed 1.00x (group))<br>vs_v1_2_2: 0.46x v1.2.2 <= 0.85x | pass<br>pass |
| tokio | keys_probes_stalled | probes | 4 | 0 | 4 | 0 | info | info |
| tokio | keys_reply | items | 11,111 | 11,111 | 11,111 | 11,111 | bound: == 11,111 | pass |
| tokio | keys_worst_ping_max_ms | ms | 128.7 | 1.1 | 207.9 | 1.91 | bound: <= 20.00 | pass |
| tokio | keys_worst_ping_ms | ms | 127.9 | 0.138 | 206.7 | 0.381 | bound: <= 20.00 | pass |
| tokio | scan_cmd_ms | ms | 285.9 | 62.90 | 468.4 | 61.63 | rel: <= 67.81 (10% over 61.64, recorded 61.63 scaled by host speed 1.00x (group)) | pass |
| tokio | scan_probes_stalled | probes | 4 | 0 | 4 | 0 | info | info |
| tokio | scan_reply | items | 11,111 | 11,111 | 11,111 | 11,111 | info | info |
| tokio | scan_worst_ping_max_ms | ms | 275.9 | 1.18 | 461.1 | 2.48 | bound: <= 20.00 | pass |
| tokio | scan_worst_ping_ms | ms | 274.2 | 0.194 | 456.6 | 0.534 | bound: <= 20.00 | pass |
| uring | dbsize | keys | 2,000,000 | 2,000,000 | - | 2,000,000 | bound: == 2,000,000 | pass |
| uring | del_cmd_ms | ms | 128.2 | 96.91 | - | 132.7 | rel: <= 148.8 (10% over 135.3, recorded 132.7 scaled by host speed 0.98x (group)) | pass |
| uring | del_least_worst_ping_ms | ms | 0.07 | 0.07 | - | 0.07 | rel: <= 10.07 (50% over 0.07, +10) | pass |
| uring | del_probes_stalled | probes | 1 | 0 | - | 0 | info | info |
| uring | del_reply | items | 1 | 1 | - | 1 | bound: == 1 | pass |
| uring | del_worst_ping_max_ms | ms | 211.1 | 0.329 | - | 0.977 | bound: <= 20.00 | pass |
| uring | del_worst_ping_ms | ms | 127.5 | 0.12 | - | 0.125 | bound: <= 20.00 | pass |
| uring | keys_cmd_ms | ms | 142.5 | 63.47 | - | 89.78 | rel: <= 100.7 (10% over 91.54, recorded 89.78 scaled by host speed 0.98x (group))<br>vs_v1_2_2: 0.45x v1.2.2 <= 0.85x | pass<br>pass |
| uring | keys_least_worst_ping_ms | ms | 0.06 | 0.06 | - | 0.06 | rel: <= 10.06 (50% over 0.06, +10) | pass |
| uring | keys_probes_stalled | probes | 1 | 0 | - | 0 | info | info |
| uring | keys_reply | items | 11,111 | 11,111 | - | 11,111 | bound: == 11,111 | pass |
| uring | keys_worst_ping_max_ms | ms | 136.0 | 0.489 | - | 6.03 | bound: <= 20.00 | pass |
| uring | keys_worst_ping_ms | ms | 131.9 | 0.141 | - | 0.604 | bound: <= 20.00 | pass |
| uring | scan_cmd_ms | ms | 295.3 | 62.23 | - | 63.79 | rel: <= 71.55 (10% over 65.04, recorded 63.79 scaled by host speed 0.98x (group)) | pass |
| uring | scan_least_worst_ping_ms | ms | 0.07 | 0.06 | - | 0.07 | rel: <= 10.07 (50% over 0.07, +10) | pass |
| uring | scan_probes_stalled | probes | 2 | 0 | - | 0 | info | info |
| uring | scan_reply | items | 11,111 | 11,111 | - | 11,111 | info | info |
| uring | scan_worst_ping_max_ms | ms | 285.3 | 0.214 | - | 0.639 | bound: <= 20.00 | pass |
| uring | scan_worst_ping_ms | ms | 284.1 | 0.102 | - | 0.13 | bound: <= 20.00 | pass |
| uring1 | dbsize | keys | 2,000,000 | 2,000,000 | - | 2,000,000 | bound: == 2,000,000 | pass |
| uring1 | del_cmd_ms | ms | 129.4 | 100.9 | - | 149.7 | rel: <= 165.5 (10% over 150.5, recorded 149.7 scaled by host speed 0.99x (group)) | pass |
| uring1 | del_get_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | del_get_p999_ms | ms | 128.8 | 0.0926 | - | 0.272 | info | info |
| uring1 | del_get_worst_ms | ms | 128.8 | 0.0926 | - | 0.272 | info | info |
| uring1 | del_multi_cmd_ms | ms | 128.8 | 98.76 | - | 132.4 | rel: <= 146.5 (10% over 133.1, recorded 132.4 scaled by host speed 0.99x (group)) | pass |
| uring1 | del_multi_get_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | del_multi_get_p999_ms | ms | 128.2 | 0.105 | - | 0.081 | info | info |
| uring1 | del_multi_get_worst_ms | ms | 128.2 | 0.105 | - | 0.081 | info | info |
| uring1 | del_multi_probes_stalled | probes | 4 | 0 | - | 0 | info | info |
| uring1 | del_multi_reply | items | 2 | 2 | - | 2 | bound: == 2 | pass |
| uring1 | del_multi_set_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | del_multi_set_p999_ms | ms | 127.8 | 0.124 | - | 0.0978 | info | info |
| uring1 | del_multi_set_worst_ms | ms | 127.8 | 0.124 | - | 0.0978 | info | info |
| uring1 | del_multi_worst_ping_max_ms | ms | 128.3 | 0.384 | - | 0.0793 | bound: <= 20.00 | pass |
| uring1 | del_multi_worst_ping_ms | ms | 128.3 | 0.124 | - | 0.073 | bound: <= 20.00 | pass |
| uring1 | del_probes_stalled | probes | 4 | 0 | - | 0 | info | info |
| uring1 | del_reply | items | 1 | 1 | - | 1 | bound: == 1 | pass |
| uring1 | del_set_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | del_set_p999_ms | ms | 128.7 | 0.0955 | - | 0.222 | info | info |
| uring1 | del_set_worst_ms | ms | 128.7 | 0.0955 | - | 0.222 | info | info |
| uring1 | del_worst_ping_max_ms | ms | 132.0 | 0.63 | - | 4.64 | bound: <= 20.00 | pass |
| uring1 | del_worst_ping_ms | ms | 128.8 | 0.0899 | - | 0.113 | bound: <= 20.00 | pass |
| uring1 | hgetall_cmd_ms | ms | 1,964 | 1,925 | - | 1,994 | rel: <= 2,205 (10% over 2,005, recorded 1,994 scaled by host speed 0.99x (group)) | pass |
| uring1 | hgetall_get_over_10ms | requests | 4 | 4 | - | 0 | info | info |
| uring1 | hgetall_get_p999_ms | ms | 0.95 | 0.407 | - | 2.67 | info | info |
| uring1 | hgetall_get_worst_ms | ms | 61.82 | 14.81 | - | 8.29 | info | info |
| uring1 | hgetall_probes_stalled | probes | 0 | 0 | - | 0 | info | info |
| uring1 | hgetall_reply | items | 1,000,000 | 1,000,000 | - | 1,000,000 | bound: == 1,000,000 | pass |
| uring1 | hgetall_set_over_10ms | requests | 4 | 4 | - | 0 | info | info |
| uring1 | hgetall_set_p999_ms | ms | 0.957 | 0.403 | - | 1.28 | info | info |
| uring1 | hgetall_set_worst_ms | ms | 62.15 | 14.94 | - | 8.29 | info | info |
| uring1 | hgetall_worst_ping_max_ms | ms | 62.16 | 15.31 | - | 10.27 | info | info |
| uring1 | hgetall_worst_ping_ms | ms | 61.75 | 15.09 | - | 8.28 | info | info |
| uring1 | keys_cmd_ms | ms | 140.5 | 64.98 | - | 92.20 | rel: <= 102.0 (10% over 92.69, recorded 92.20 scaled by host speed 0.99x (group))<br>vs_v1_2_2: 0.46x v1.2.2 <= 0.85x | pass<br>pass |
| uring1 | keys_get_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | keys_get_p999_ms | ms | 128.8 | 0.148 | - | 1.07 | info | info |
| uring1 | keys_get_worst_ms | ms | 128.8 | 0.148 | - | 1.07 | info | info |
| uring1 | keys_probes_stalled | probes | 4 | 0 | - | 0 | info | info |
| uring1 | keys_reply | items | 11,111 | 11,111 | - | 11,111 | bound: == 11,111 | pass |
| uring1 | keys_set_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | keys_set_p999_ms | ms | 128.4 | 0.147 | - | 1.11 | info | info |
| uring1 | keys_set_worst_ms | ms | 128.4 | 0.147 | - | 1.11 | info | info |
| uring1 | keys_worst_ping_max_ms | ms | 130.2 | 0.211 | - | 1.1 | bound: <= 20.00 | pass |
| uring1 | keys_worst_ping_ms | ms | 128.9 | 0.0825 | - | 1.08 | bound: <= 20.00 | pass |
| uring1 | scan_cmd_ms | ms | 284.5 | 64.88 | - | 66.11 | rel: <= 73.11 (10% over 66.47, recorded 66.11 scaled by host speed 0.99x (group)) | pass |
| uring1 | scan_get_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | scan_get_p999_ms | ms | 273.5 | 0.775 | - | 0.671 | info | info |
| uring1 | scan_get_worst_ms | ms | 273.5 | 0.775 | - | 0.671 | info | info |
| uring1 | scan_probes_stalled | probes | 4 | 0 | - | 0 | info | info |
| uring1 | scan_reply | items | 11,111 | 11,111 | - | 11,111 | info | info |
| uring1 | scan_set_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | scan_set_p999_ms | ms | 273.0 | 0.804 | - | 0.707 | info | info |
| uring1 | scan_set_worst_ms | ms | 273.0 | 0.804 | - | 0.707 | info | info |
| uring1 | scan_worst_ping_max_ms | ms | 274.8 | 1.24 | - | 1.74 | bound: <= 20.00 | pass |
| uring1 | scan_worst_ping_ms | ms | 273.3 | 0.514 | - | 0.581 | bound: <= 20.00 | pass |

## 18-mastodon-feed-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | bytes_per_member | bytes | 113.2 | 66.30 | 79.55 | 80.01 | info | info |
| default | feeds | keys | 20,000 | 20,000 | 20,000 | 20,000 | bound: == 20,000 | pass |
| default | ops_c200 | ops/s | 260,549 | 274,101 | 123,874 | 260,802 | rel: >= 235,453 (10% under 261,614, recorded 260,802 scaled by host speed 1.00x (group))<br>vs_redis: 0.45x Redis <= 0.571x<br>vs_v1_2_2: 0.95x v1.2.2 <= 1.1x | pass<br>pass<br>pass |
| default | ops_c500 | ops/s | 262,984 | 275,602 | 128,919 | 258,713 | rel: >= 233,566 (10% under 259,518, recorded 258,713 scaled by host speed 1.00x (group))<br>vs_redis: 0.47x Redis <= 0.571x<br>vs_v1_2_2: 0.95x v1.2.2 <= 1.1x | pass<br>pass<br>pass |
| default | ops_paced | ops/s | 199,929 | 199,941 | 123,066 | 199,928 | info | info |
| default | p99_ms_c200 | ms | 3.97 | 1.25 | 3.02 | 1.44 | info | info |
| default | p99_ms_c500 | ms | 5.57 | 2.98 | 7.39 | 3.39 | info | info |
| default | read_p50_ms_c200 | ms | 0.551 | 0.671 | 1.51 | 0.703 | vs_redis: 0.44x Redis <= 0.55x<br>rel: <= 0.808 (15% over 0.703)<br>vs_v1_2_2: 1.22x v1.2.2 <= 1.5x | pass<br>pass<br>pass |
| default | read_p50_ms_c500 | ms | 1.58 | 1.74 | 3.74 | 1.81 | vs_redis: 0.46x Redis <= 0.55x<br>rel: <= 2.08 (15% over 1.81)<br>vs_v1_2_2: 1.10x v1.2.2 <= 1.5x | pass<br>pass<br>pass |
| default | read_p50_ms_paced | ms | 0.567 | 0.527 | 1.49 | 0.527 | vs_v1_2_2: 0.93x v1.2.2 <= 1.15x | pass |
| default | read_p99_ms_c200 | ms | 3.97 | 1.25 | 3.06 | 1.45 | info | info |
| default | read_p99_ms_c500 | ms | 5.57 | 2.98 | 7.39 | 3.41 | info | info |
| default | read_p99_ms_paced | ms | 1.33 | 1.15 | 2.94 | 1.1 | info | info |
| default | used_memory_mib | MiB | 1,727 | 1,012 | 1,214 | 1,221 | rel: <= 1,282 (5% over 1,221)<br>ratio: gain over v1.2.2 1.71x >= 0.85x (60% of recorded 1.41x) | pass<br>pass |

## 19-hash-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| plain | bytes_per_field_10 | B | 162.4 | 65.78 | 56.76 | 65.78 | rel: <= 69.07 (5% over 65.78, +1)<br>ratio: gain over v1.2.2 2.47x >= 1.48x (60% of recorded 2.47x) | pass<br>pass |
| plain | bytes_per_field_100 | B | 129.2 | 55.21 | 51.77 | 55.21 | rel: <= 57.97 (5% over 55.21, +1)<br>ratio: gain over v1.2.2 2.34x >= 1.40x (60% of recorded 2.34x) | pass<br>pass |
| plain | bytes_per_field_1000 | B | 166.6 | 66.01 | 69.93 | 66.02 | rel: <= 69.32 (5% over 66.02, +1) | pass |
| plain | bytes_per_field_100000 | B | 128.8 | 61.77 | 76.82 | 61.77 | rel: <= 64.86 (5% over 61.77, +1) | pass |
| plain | bytes_per_field_3000000 | B | 133.3 | 61.68 | 77.90 | 61.68 | rel: <= 64.76 (5% over 61.68, +1) | pass |
| plain | bytes_per_field_3211264 | B | 128.6 | 61.37 | 76.76 | 61.37 | rel: <= 64.44 (5% over 61.37, +1) | pass |
| plain | bytes_per_field_3211265 | B | 128.6 | 69.18 | 76.76 | 69.18 | rel: <= 72.64 (5% over 69.18, +1) | pass |
| plain | encoding_10 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| plain | encoding_100 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| plain | encoding_1000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| plain | encoding_100000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| plain | encoding_3000000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| plain | encoding_3211264 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| plain | encoding_3211265 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| plain | load_100000_s | s | 2.42 | 2.3 | 2.6 | 2.26 | info | info |
| plain | load_1000_s | s | 2.33 | 2.24 | 3.09 | 2.19 | info | info |
| plain | load_100_s | s | 2.32 | 2.19 | 2.26 | 2.18 | info | info |
| plain | load_10_s | s | 2.71 | 2.57 | 2.61 | 2.53 | info | info |
| plain | load_3000000_s | s | 7.86 | 7.04 | 8.29 | 6.99 | info | info |
| plain | load_3211264_s | s | 8.39 | 7.5 | 8.89 | 7.45 | info | info |
| plain | load_3211265_s | s | 8.44 | 7.52 | 8.96 | 7.48 | info | info |
| small-table | encoding_small_table | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| small-table | load_small_table_s | s | 3.45 | 3.28 | 3.51 | 3.35 | info | info |
| small-table | memory_usage_small_table | B | 2,629 | 2,235 | 2,433 | 2,235 | info | info |
| small-table | rss_per_key_small_table | B | 2,893 | 2,272 | 2,498 | 2,272 | rel: <= 2,499 (10% over 2,272, +1) | pass |
| small-table | used_per_key_small_table | B | 2,630 | 2,236 | 2,415 | 2,236 | rel: <= 2,258 (1% over 2,236, +1) | pass |
| ttl | bytes_per_field_10 | B | 192.2 | 92.41 | 72.14 | 92.41 | rel: <= 97.03 (5% over 92.41, +1)<br>ratio: gain over v1.2.2 2.08x >= 1.25x (60% of recorded 2.08x) | pass<br>pass |
| ttl | bytes_per_field_100 | B | 131.5 | 57.23 | 62.26 | 57.23 | rel: <= 60.09 (5% over 57.23, +1)<br>ratio: gain over v1.2.2 2.30x >= 1.38x (60% of recorded 2.30x) | pass<br>pass |
| ttl | bytes_per_field_1000 | B | 166.9 | 66.19 | 70.34 | 66.21 | rel: <= 69.52 (5% over 66.21, +1) | pass |
| ttl | bytes_per_field_100000 | B | 128.9 | 61.77 | 76.82 | 61.77 | rel: <= 64.86 (5% over 61.77, +1) | pass |
| ttl | bytes_per_field_3000000 | B | 133.3 | 61.68 | 77.90 | 61.68 | rel: <= 64.76 (5% over 61.68, +1) | pass |
| ttl | bytes_per_field_3211264 | B | 128.6 | 61.37 | 76.76 | 61.35 | rel: <= 64.42 (5% over 61.35, +1) | pass |
| ttl | bytes_per_field_3211265 | B | 128.6 | 69.18 | 76.76 | 69.18 | rel: <= 72.64 (5% over 69.18, +1) | pass |
| ttl | encoding_10 | code | 4 | 4 | 4 | 4 | bound: == 4 | pass |
| ttl | encoding_100 | code | 4 | 4 | 4 | 4 | bound: == 4 | pass |
| ttl | encoding_1000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| ttl | encoding_100000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| ttl | encoding_3000000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| ttl | encoding_3211264 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| ttl | encoding_3211265 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| ttl | load_100000_s | s | 2.39 | 2.25 | 2.54 | 2.34 | info | info |
| ttl | load_1000_s | s | 2.32 | 2.22 | 3.13 | 2.28 | info | info |
| ttl | load_100_s | s | 2.43 | 2.27 | 2.4 | 2.34 | info | info |
| ttl | load_10_s | s | 3.61 | 3.52 | 3.44 | 3.63 | info | info |
| ttl | load_3000000_s | s | 7.81 | 6.98 | 8.31 | 7.23 | info | info |
| ttl | load_3211264_s | s | 8.37 | 7.46 | 8.9 | 7.71 | info | info |
| ttl | load_3211265_s | s | 8.27 | 7.49 | 8.9 | 7.77 | info | info |

## 20-envoy-ratelimit

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | ops_c200 | ops/s | 561,297 | 608,778 | 286,159 | 564,750 | rel: >= 508,275 (10% under 564,750, host speed 1.00x (host))<br>vs_redis: 0.47x Redis <= 0.556x<br>vs_v1_2_2: 0.92x v1.2.2 <= 1.08x | pass<br>pass<br>pass |
| default | ops_c500 | ops/s | 525,058 | 580,970 | 278,607 | 545,100 | rel: >= 490,590 (10% under 545,100, host speed 1.00x (host))<br>vs_redis: 0.48x Redis <= 0.556x<br>vs_v1_2_2: 0.90x v1.2.2 <= 1.08x | pass<br>pass<br>pass |
| default | p99_ms_c200 | ms | 1.05 | 0.967 | 2.73 | 1.05 | info | info |
| default | p99_ms_c500 | ms | 2.86 | 2.59 | 6.91 | 2.75 | info | info |

## 29-unpipelined-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio1 | get_client_cpus | cpus | 1.29 | 1.28 | - | - | info | info |
| tokio1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | get_per_s | req/s | 103,958 | 104,847 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| tokio1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | incr_client_cpus | cpus | 1.25 | 1.25 | - | - | info | info |
| tokio1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | incr_per_s | req/s | 103,152 | 103,955 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| tokio1 | incr_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | pttl_client_cpus | cpus | 1.29 | 1.28 | - | - | info | info |
| tokio1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | pttl_per_s | req/s | 105,866 | 106,607 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| tokio1 | pttl_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | publish_client_cpus | cpus | 1.27 | 1.3 | - | - | info | info |
| tokio1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | publish_per_s | req/s | 105,254 | 109,225 | - | - | vs_v1_2_2: 0.96x v1.2.2 <= 1.05x | pass |
| tokio1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | set_client_cpus | cpus | 1.25 | 1.26 | - | - | info | info |
| tokio1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | set_per_s | req/s | 101,951 | 103,680 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| tokio1 | set_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio2 | get_client_cpus | cpus | 2.56 | 2.56 | - | - | info | info |
| tokio2 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio2 | get_per_s | req/s | 191,403 | 191,146 | - | - | vs_v1_2_2: 1.00x v1.2.2 <= 1.05x | pass |
| tokio2 | get_server_cpus | cpus | 1.97 | 1.97 | - | - | info | info |
| tokio2 | incr_client_cpus | cpus | 2.54 | 2.47 | - | - | info | info |
| tokio2 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio2 | incr_per_s | req/s | 189,756 | 188,336 | - | - | vs_v1_2_2: 1.01x v1.2.2 <= 1.05x | pass |
| tokio2 | incr_server_cpus | cpus | 1.97 | 1.97 | - | - | info | info |
| tokio2 | pttl_client_cpus | cpus | 2.54 | 2.51 | - | - | info | info |
| tokio2 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio2 | pttl_per_s | req/s | 193,551 | 191,333 | - | - | vs_v1_2_2: 1.01x v1.2.2 <= 1.05x | pass |
| tokio2 | pttl_server_cpus | cpus | 1.97 | 1.97 | - | - | info | info |
| tokio2 | publish_client_cpus | cpus | 2.44 | 2.48 | - | - | info | info |
| tokio2 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio2 | publish_per_s | req/s | 191,868 | 193,734 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| tokio2 | publish_server_cpus | cpus | 1.97 | 1.97 | - | - | info | info |
| tokio2 | set_client_cpus | cpus | 2.51 | 2.45 | - | - | info | info |
| tokio2 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio2 | set_per_s | req/s | 187,570 | 187,250 | - | - | vs_v1_2_2: 1.00x v1.2.2 <= 1.05x | pass |
| tokio2 | set_server_cpus | cpus | 1.97 | 1.97 | - | - | info | info |
| uring1 | get_client_cpus | cpus | 1.36 | 1.3 | - | - | info | info |
| uring1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | get_per_s | req/s | 142,663 | 143,593 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| uring1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | incr_client_cpus | cpus | 1.33 | 1.38 | - | - | info | info |
| uring1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | incr_per_s | req/s | 134,459 | 147,094 | - | - | vs_v1_2_2: 0.91x v1.2.2 <= 1.05x | pass |
| uring1 | incr_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | pttl_client_cpus | cpus | 1.36 | 1.35 | - | - | info | info |
| uring1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | pttl_per_s | req/s | 144,462 | 142,476 | - | - | vs_v1_2_2: 1.01x v1.2.2 <= 1.05x | pass |
| uring1 | pttl_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | publish_client_cpus | cpus | 1.32 | 1.39 | - | - | info | info |
| uring1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | publish_per_s | req/s | 146,129 | 156,189 | - | - | vs_v1_2_2: 0.94x v1.2.2 <= 1.05x | pass |
| uring1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | set_client_cpus | cpus | 1.32 | 1.32 | - | - | info | info |
| uring1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | set_per_s | req/s | 137,263 | 143,551 | - | - | vs_v1_2_2: 0.96x v1.2.2 <= 1.05x | pass |
| uring1 | set_server_cpus | cpus | 0.998 | 1 | - | - | info | info |
| uring2 | get_client_cpus | cpus | 2.44 | 2.4 | - | - | info | info |
| uring2 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| uring2 | get_per_s | req/s | 213,004 | 218,884 | - | - | vs_v1_2_2: 0.97x v1.2.2 <= 1.05x | pass |
| uring2 | get_server_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | incr_client_cpus | cpus | 2.39 | 2.35 | - | - | info | info |
| uring2 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| uring2 | incr_per_s | req/s | 214,186 | 216,698 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| uring2 | incr_server_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | pttl_client_cpus | cpus | 2.42 | 2.44 | - | - | info | info |
| uring2 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| uring2 | pttl_per_s | req/s | 215,829 | 220,857 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring2 | pttl_server_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | publish_client_cpus | cpus | 2.38 | 2.42 | - | - | info | info |
| uring2 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| uring2 | publish_per_s | req/s | 214,924 | 222,314 | - | - | vs_v1_2_2: 0.97x v1.2.2 <= 1.05x | pass |
| uring2 | publish_server_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | set_client_cpus | cpus | 2.36 | 2.37 | - | - | info | info |
| uring2 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| uring2 | set_per_s | req/s | 212,401 | 216,847 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring2 | set_server_cpus | cpus | 2 | 2 | - | - | info | info |

## 31-zset-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| float | bytes_per_member_10 | B | 118.8 | 37.59 | 27.96 | 37.58 | rel: <= 39.46 (5% over 37.58, +1)<br>ratio: gain over v1.2.2 3.16x >= 1.90x (60% of recorded 3.16x) | pass<br>pass |
| float | bytes_per_member_100 | B | 116.4 | 27.31 | 26.17 | 27.31 | rel: <= 28.67 (5% over 27.31, +1)<br>ratio: gain over v1.2.2 4.26x >= 2.56x (60% of recorded 4.26x) | pass<br>pass |
| float | bytes_per_member_1000 | B | 132.5 | 64.66 | 68.06 | 76.39 | rel: <= 80.21 (5% over 76.39, +1)<br>ratio: gain over v1.2.2 2.05x >= 1.04x (60% of recorded 1.73x) | pass<br>pass |
| float | bytes_per_member_100000 | B | 113.7 | 58.09 | 74.11 | 72.05 | rel: <= 75.66 (5% over 72.05, +1)<br>ratio: gain over v1.2.2 1.96x >= 0.95x (60% of recorded 1.58x) | pass<br>pass |
| float | bytes_per_member_128 | B | 131.7 | 26.96 | 24.42 | 26.96 | rel: <= 28.31 (5% over 26.96, +1)<br>ratio: gain over v1.2.2 4.89x >= 2.93x (60% of recorded 4.89x) | pass<br>pass |
| float | bytes_per_member_129 | B | 130.9 | 75.53 | 79.05 | 79.12 | rel: <= 83.08 (5% over 79.12, +1)<br>ratio: gain over v1.2.2 1.73x >= 0.99x (60% of recorded 1.65x) | pass<br>pass |
| float | bytes_per_member_3000000 | B | 115.9 | 57.97 | 75.25 | 71.94 | rel: <= 75.54 (5% over 71.94, +1)<br>ratio: gain over v1.2.2 2.00x >= 0.97x (60% of recorded 1.61x) | pass<br>pass |
| float | encoding_10 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| float | encoding_100 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| float | encoding_1000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| float | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| float | encoding_128 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| float | encoding_129 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| float | encoding_3000000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| float | load_100000_s | s | 2.33 | 2.21 | 2.56 | 2.31 | info | info |
| float | load_1000_s | s | 2.27 | 2.13 | 2.34 | 2.23 | info | info |
| float | load_100_s | s | 2.17 | 2.12 | 3.71 | 2.13 | info | info |
| float | load_10_s | s | 2.56 | 2.47 | 2.75 | 2.72 | info | info |
| float | load_128_s | s | 2.2 | 2.09 | 4.13 | 2.15 | info | info |
| float | load_129_s | s | 2.21 | 2.13 | 2.24 | 2.26 | info | info |
| float | load_3000000_s | s | 7.52 | 7 | 8.45 | 7.43 | info | info |
| int | bytes_per_member_10 | B | 118.8 | 29.59 | 24.76 | 29.58 | rel: <= 31.06 (5% over 29.58, +1)<br>ratio: gain over v1.2.2 4.01x >= 2.41x (60% of recorded 4.02x) | pass<br>pass |
| int | bytes_per_member_100 | B | 116.4 | 19.31 | 21.04 | 19.31 | rel: <= 20.31 (5% over 19.31, +1)<br>ratio: gain over v1.2.2 6.03x >= 3.62x (60% of recorded 6.03x) | pass<br>pass |
| int | bytes_per_member_1000 | B | 132.5 | 64.68 | 68.13 | 76.40 | rel: <= 80.22 (5% over 76.40, +1)<br>ratio: gain over v1.2.2 2.05x >= 1.04x (60% of recorded 1.73x) | pass<br>pass |
| int | bytes_per_member_100000 | B | 113.7 | 58.09 | 74.19 | 72.05 | rel: <= 75.66 (5% over 72.05, +1)<br>ratio: gain over v1.2.2 1.96x >= 0.95x (60% of recorded 1.58x) | pass<br>pass |
| int | bytes_per_member_128 | B | 131.7 | 18.96 | 20.42 | 18.96 | rel: <= 19.96 (5% over 18.96, +1)<br>ratio: gain over v1.2.2 6.95x >= 4.17x (60% of recorded 6.95x) | pass<br>pass |
| int | bytes_per_member_129 | B | 130.9 | 75.52 | 79.19 | 79.13 | rel: <= 83.08 (5% over 79.13, +1)<br>ratio: gain over v1.2.2 1.73x >= 0.99x (60% of recorded 1.65x) | pass<br>pass |
| int | bytes_per_member_3000000 | B | 115.9 | 57.97 | 75.24 | 71.96 | rel: <= 75.56 (5% over 71.96, +1)<br>ratio: gain over v1.2.2 2.00x >= 0.97x (60% of recorded 1.61x) | pass<br>pass |
| int | encoding_10 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| int | encoding_100 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| int | encoding_1000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| int | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| int | encoding_128 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| int | encoding_129 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| int | encoding_3000000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| int | load_100000_s | s | 2.32 | 2.2 | 2.52 | 2.43 | info | info |
| int | load_1000_s | s | 2.2 | 2.13 | 2.26 | 2.25 | info | info |
| int | load_100_s | s | 2.14 | 2.09 | 3.18 | 2.3 | info | info |
| int | load_10_s | s | 2.52 | 2.42 | 2.62 | 2.5 | info | info |
| int | load_128_s | s | 2.16 | 2.09 | 3.5 | 2.13 | info | info |
| int | load_129_s | s | 2.15 | 2.1 | 2.22 | 2.37 | info | info |
| int | load_3000000_s | s | 7.3 | 6.94 | 8.33 | 8.63 | info | info |

## 34-kong-ratelimit

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | eval_plain_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | eval_plain_ops_c200 | ops/s | 143,116 | 192,631 | 109,119 | 195,384 | rel: >= 173,256 (10% under 192,507, recorded 195,384 scaled by host speed 0.99x (group))<br>vs_redis: 0.57x Redis <= 0.833x | pass<br>pass |
| default | eval_plain_ops_c500 | ops/s | 141,081 | 192,817 | 103,578 | 197,557 | rel: >= 175,183 (10% under 194,648, recorded 197,557 scaled by host speed 0.99x (group))<br>vs_redis: 0.54x Redis <= 0.769x | pass<br>pass |
| default | eval_plain_p99_ms_c200 | ms | 1.66 | 1.39 | 3.58 | 1.39 | info | info |
| default | eval_plain_p99_ms_c500 | ms | 4.09 | 3.36 | 9.21 | 3.47 | info | info |
| default | eval_tag_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | eval_tag_ops_c200 | ops/s | 257,749 | 284,869 | 107,897 | 295,022 | rel: >= 261,610 (10% under 290,678, recorded 295,022 scaled by host speed 0.99x (group))<br>vs_redis: 0.38x Redis <= 0.833x | pass<br>pass |
| default | eval_tag_ops_c500 | ops/s | 260,262 | 279,161 | 103,973 | 293,956 | rel: >= 260,665 (10% under 289,628, recorded 293,956 scaled by host speed 0.99x (group))<br>vs_redis: 0.37x Redis <= 0.769x | pass<br>pass |
| default | eval_tag_p99_ms_c200 | ms | 0.863 | 0.791 | 3.62 | 0.791 | info | info |
| default | eval_tag_p99_ms_c500 | ms | 2.14 | 2.02 | 9.15 | 2.46 | info | info |
| default | evalsha_plain_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | evalsha_plain_ops_c200 | ops/s | 152,256 | 209,974 | 118,291 | 214,454 | rel: >= 190,166 (10% under 211,296, recorded 214,454 scaled by host speed 0.99x (group))<br>vs_redis: 0.56x Redis <= 0.833x | pass<br>pass |
| default | evalsha_plain_ops_c500 | ops/s | 148,863 | 213,637 | 118,270 | 215,431 | rel: >= 191,033 (10% under 212,259, recorded 215,431 scaled by host speed 0.99x (group))<br>vs_redis: 0.55x Redis <= 0.769x | pass<br>pass |
| default | evalsha_plain_p99_ms_c200 | ms | 1.61 | 1.36 | 3.29 | 1.44 | info | info |
| default | evalsha_plain_p99_ms_c500 | ms | 3.97 | 3.2 | 8.03 | 3.41 | info | info |
| default | evalsha_tag_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | evalsha_tag_ops_c200 | ops/s | 265,052 | 298,205 | 118,205 | 304,623 | rel: >= 270,123 (10% under 300,137, recorded 304,623 scaled by host speed 0.99x (group))<br>vs_redis: 0.40x Redis <= 0.833x | pass<br>pass |
| default | evalsha_tag_ops_c500 | ops/s | 266,158 | 303,650 | 117,202 | 307,333 | rel: >= 272,527 (10% under 302,807, recorded 307,333 scaled by host speed 0.99x (group))<br>vs_redis: 0.39x Redis <= 0.769x | pass<br>pass |
| default | evalsha_tag_p99_ms_c200 | ms | 0.855 | 0.759 | 3.31 | 0.791 | info | info |
| default | evalsha_tag_p99_ms_c500 | ms | 2.33 | 1.81 | 8.16 | 1.81 | info | info |
| serial | eval_plain_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| serial | eval_plain_ops_c200 | ops/s | 146,222 | 196,280 | 107,486 | 199,520 | rel: >= 177,248 (10% under 196,943, recorded 199,520 scaled by host speed 0.99x (group))<br>vs_redis: 0.55x Redis <= 0.833x | pass<br>pass |
| serial | eval_plain_ops_c500 | ops/s | 143,972 | 198,165 | 101,501 | 201,847 | rel: >= 179,315 (10% under 199,239, recorded 201,847 scaled by host speed 0.99x (group))<br>vs_redis: 0.51x Redis <= 0.769x | pass<br>pass |
| serial | eval_plain_p99_ms_c200 | ms | 1.61 | 1.49 | 3.63 | 1.42 | info | info |
| serial | eval_plain_p99_ms_c500 | ms | 4.09 | 3.5 | 9.41 | 3.44 | info | info |
| serial | eval_tag_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| serial | eval_tag_ops_c200 | ops/s | 146,695 | 198,485 | 109,727 | 195,594 | rel: >= 173,760 (10% under 193,067, recorded 195,594 scaled by host speed 0.99x (group))<br>vs_redis: 0.55x Redis <= 0.833x | pass<br>pass |
| serial | eval_tag_ops_c500 | ops/s | 143,034 | 198,913 | 106,621 | 201,204 | rel: >= 178,744 (10% under 198,605, recorded 201,204 scaled by host speed 0.99x (group))<br>vs_redis: 0.54x Redis <= 0.769x | pass<br>pass |
| serial | eval_tag_p99_ms_c200 | ms | 1.59 | 1.43 | 3.55 | 1.46 | info | info |
| serial | eval_tag_p99_ms_c500 | ms | 4.05 | 3.44 | 9.02 | 3.34 | info | info |
| serial | evalsha_plain_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| serial | evalsha_plain_ops_c200 | ops/s | 155,282 | 215,278 | 115,557 | 222,578 | rel: >= 197,732 (10% under 219,703, recorded 222,578 scaled by host speed 0.99x (group))<br>vs_redis: 0.54x Redis <= 0.833x | pass<br>pass |
| serial | evalsha_plain_ops_c500 | ops/s | 153,972 | 221,388 | 112,439 | 224,883 | rel: >= 199,780 (10% under 221,978, recorded 224,883 scaled by host speed 0.99x (group))<br>vs_redis: 0.51x Redis <= 0.769x | pass<br>pass |
| serial | evalsha_plain_p99_ms_c200 | ms | 1.59 | 1.45 | 3.38 | 1.37 | info | info |
| serial | evalsha_plain_p99_ms_c500 | ms | 3.79 | 3.54 | 8.57 | 3.13 | info | info |
| serial | evalsha_tag_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| serial | evalsha_tag_ops_c200 | ops/s | 153,809 | 216,985 | 117,092 | 216,294 | rel: >= 192,150 (10% under 213,500, recorded 216,294 scaled by host speed 0.99x (group))<br>vs_redis: 0.54x Redis <= 0.833x | pass<br>pass |
| serial | evalsha_tag_ops_c500 | ops/s | 152,894 | 223,067 | 113,451 | 221,394 | rel: >= 196,681 (10% under 218,534, recorded 221,394 scaled by host speed 0.99x (group))<br>vs_redis: 0.51x Redis <= 0.769x | pass<br>pass |
| serial | evalsha_tag_p99_ms_c200 | ms | 1.58 | 1.44 | 3.33 | 1.37 | info | info |
| serial | evalsha_tag_p99_ms_c500 | ms | 3.85 | 3.39 | 8.51 | 3.49 | info | info |

## 35-tokio-pipelined-reads

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | set_1k_p16_per_s | req/s | 274,629 | 553,318 | - | 587,037 | rel: >= 514,164 (10% under 571,293, recorded 587,037 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 2.01x >= 1.22x (60% of recorded 2.04x) | pass<br>pass |
| tokio | set_4k_p32_per_s | req/s | 93,721 | 239,912 | - | 235,149 | rel: >= 205,958 (10% under 228,843, recorded 235,149 scaled by host speed 0.97x (group))<br>ratio: gain over v1.2.2 2.56x >= 1.47x (60% of recorded 2.44x) | pass<br>pass |
| tokio | small_rcvbuf_pipeline_ok | flag | 0 | 1 | - | 1 | bound: >= 1 | pass |
| tokio | small_rcvbuf_pipeline_s | s | 20.02 | 0.135 | - | 0.133 | info | info |

## 36-litellm-ratelimit

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | parallel_key_team_ops_c200 | ops/s | 33,941 | 117,018 | 50,623 | 117,500 | rel: >= 104,411 (10% under 116,013, recorded 117,500 scaled by host speed 0.99x (group))<br>vs_redis: 0.43x Redis <= 0.625x | pass<br>pass |
| default | parallel_key_team_ops_c500 | ops/s | 33,660 | 118,547 | 49,602 | 119,404 | rel: >= 106,104 (10% under 117,893, recorded 119,404 scaled by host speed 0.99x (group))<br>vs_redis: 0.42x Redis <= 0.625x | pass<br>pass |
| default | parallel_key_team_p99_ms_c200 | ms | 6.69 | 1.85 | 7.65 | 1.85 | info | info |
| default | parallel_key_team_p99_ms_c500 | ms | 16.06 | 4.54 | 19.33 | 4.51 | info | info |
| default | request_mix_ops_c200 | ops/s | 74,395 | 230,258 | 92,068 | 232,043 | rel: >= 206,195 (10% under 229,106, recorded 232,043 scaled by host speed 0.99x (group))<br>vs_redis: 0.40x Redis <= 0.588x | pass<br>pass |
| default | request_mix_ops_c500 | ops/s | 72,696 | 235,099 | 88,135 | 234,294 | rel: >= 208,195 (10% under 231,328, recorded 234,294 scaled by host speed 0.99x (group))<br>vs_redis: 0.37x Redis <= 0.588x | pass<br>pass |
| default | request_mix_p99_ms_c200 | ms | 8.03 | 1.37 | 4.29 | 1.41 | info | info |
| default | request_mix_p99_ms_c500 | ms | 20.09 | 3.62 | 11.13 | 3.63 | info | info |
| default | rpm_key_ops_c200 | ops/s | 182,461 | 223,661 | 85,574 | 224,614 | rel: >= 199,594 (10% under 221,771, recorded 224,614 scaled by host speed 0.99x (group))<br>vs_redis: 0.38x Redis <= 0.556x | pass<br>pass |
| default | rpm_key_ops_c500 | ops/s | 181,679 | 224,769 | 79,796 | 225,923 | rel: >= 200,757 (10% under 223,063, recorded 225,923 scaled by host speed 0.99x (group))<br>vs_redis: 0.36x Redis <= 0.556x | pass<br>pass |
| default | rpm_key_p99_ms_c200 | ms | 1.22 | 1.02 | 4.58 | 1.07 | info | info |
| default | rpm_key_p99_ms_c500 | ms | 3.04 | 2.45 | 11.90 | 2.73 | info | info |
| default | rpm_key_team_ops_c200 | ops/s | 59,250 | 165,398 | 66,855 | 167,294 | rel: >= 148,658 (10% under 165,176, recorded 167,294 scaled by host speed 0.99x (group))<br>vs_redis: 0.40x Redis <= 0.588x | pass<br>pass |
| default | rpm_key_team_ops_c500 | ops/s | 56,569 | 165,987 | 59,156 | 166,639 | rel: >= 148,076 (10% under 164,529, recorded 166,639 scaled by host speed 0.99x (group))<br>vs_redis: 0.36x Redis <= 0.588x | pass<br>pass |
| default | rpm_key_team_p99_ms_c200 | ms | 3.92 | 1.35 | 5.86 | 1.36 | info | info |
| default | rpm_key_team_p99_ms_c500 | ms | 12.03 | 3.71 | 16.06 | 3.73 | info | info |
| default | tpm_key_team_ops_c200 | ops/s | 41,422 | 118,083 | 45,692 | 119,169 | rel: >= 105,895 (10% under 117,661, recorded 119,169 scaled by host speed 0.99x (group))<br>vs_redis: 0.39x Redis <= 0.588x | pass<br>pass |
| default | tpm_key_team_ops_c500 | ops/s | 39,846 | 119,119 | 44,279 | 121,206 | rel: >= 107,705 (10% under 119,672, recorded 121,206 scaled by host speed 0.99x (group))<br>vs_redis: 0.37x Redis <= 0.588x | pass<br>pass |
| default | tpm_key_team_p99_ms_c200 | ms | 5.28 | 1.85 | 8.51 | 1.85 | info | info |
| default | tpm_key_team_p99_ms_c500 | ms | 13.50 | 4.54 | 21.63 | 4.51 | info | info |

## 38-centrifuge-history

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | list_add_many_per_s | calls/s | 44,166 | 63,369 | 58,443 | 64,365 | rel: >= 57,789 (10% under 64,210, recorded 64,365 scaled by host speed 1.00x (group)) | pass |
| default | list_add_one_per_s | calls/s | 44,877 | 64,577 | 59,363 | 64,933 | rel: >= 58,299 (10% under 64,776, recorded 64,933 scaled by host speed 1.00x (group)) | pass |
| default | list_read_many_per_s | calls/s | 52,614 | 89,955 | 68,460 | 89,763 | rel: >= 80,593 (10% under 89,548, recorded 89,763 scaled by host speed 1.00x (group)) | pass |
| default | list_read_one_per_s | calls/s | 52,921 | 90,924 | 69,612 | 90,646 | rel: >= 81,385 (10% under 90,428, recorded 90,646 scaled by host speed 1.00x (group)) | pass |
| default | stream_add_many_per_s | calls/s | 42,305 | 60,890 | 47,249 | 60,590 | rel: >= 54,400 (10% under 60,444, recorded 60,590 scaled by host speed 1.00x (group)) | pass |
| default | stream_add_one_per_s | calls/s | 42,588 | 61,340 | 48,072 | 60,689 | rel: >= 54,488 (10% under 60,543, recorded 60,689 scaled by host speed 1.00x (group)) | pass |
| default | xrange_many_per_s | calls/s | 25,707 | 63,095 | 44,046 | 63,821 | rel: >= 57,301 (10% under 63,667, recorded 63,821 scaled by host speed 1.00x (group)) | pass |
| default | xrange_one_per_s | calls/s | 26,672 | 63,748 | 44,238 | 63,780 | rel: >= 57,264 (10% under 63,626, recorded 63,780 scaled by host speed 1.00x (group)) | pass |
| default | xrevrange_many_per_s | calls/s | 25,791 | 63,386 | 43,225 | 63,707 | rel: >= 57,198 (10% under 63,554, recorded 63,707 scaled by host speed 1.00x (group)) | pass |
| default | xrevrange_one_per_s | calls/s | 26,126 | 63,892 | 43,803 | 63,505 | rel: >= 57,017 (10% under 63,352, recorded 63,505 scaled by host speed 1.00x (group)) | pass |
| threads4 | list_add_many_per_s | calls/s | 47,046 | 63,715 | 58,759 | 64,360 | rel: >= 57,523 (10% under 63,914, recorded 64,360 scaled by host speed 0.99x (group)) | pass |
| threads4 | list_add_one_per_s | calls/s | 48,254 | 64,342 | 59,745 | 64,787 | rel: >= 57,904 (10% under 64,338, recorded 64,787 scaled by host speed 0.99x (group)) | pass |
| threads4 | list_read_many_per_s | calls/s | 56,377 | 89,991 | 69,772 | 89,624 | rel: >= 80,103 (10% under 89,003, recorded 89,624 scaled by host speed 0.99x (group)) | pass |
| threads4 | list_read_one_per_s | calls/s | 56,873 | 90,208 | 70,274 | 89,833 | rel: >= 80,289 (10% under 89,210, recorded 89,833 scaled by host speed 0.99x (group)) | pass |
| threads4 | stream_add_many_per_s | calls/s | 44,925 | 60,519 | 46,962 | 60,703 | rel: >= 54,253 (10% under 60,282, recorded 60,703 scaled by host speed 0.99x (group)) | pass |
| threads4 | stream_add_one_per_s | calls/s | 46,205 | 60,707 | 47,725 | 61,294 | rel: >= 54,782 (10% under 60,869, recorded 61,294 scaled by host speed 0.99x (group)) | pass |
| threads4 | xrange_many_per_s | calls/s | 26,582 | 63,109 | 43,485 | 63,413 | rel: >= 56,676 (10% under 62,973, recorded 63,413 scaled by host speed 0.99x (group)) | pass |
| threads4 | xrange_one_per_s | calls/s | 27,135 | 63,110 | 43,914 | 63,790 | rel: >= 57,013 (10% under 63,347, recorded 63,790 scaled by host speed 0.99x (group)) | pass |
| threads4 | xrevrange_many_per_s | calls/s | 26,432 | 63,156 | 42,786 | 63,745 | rel: >= 56,973 (10% under 63,303, recorded 63,745 scaled by host speed 0.99x (group)) | pass |
| threads4 | xrevrange_one_per_s | calls/s | 27,008 | 63,662 | 43,358 | 63,809 | rel: >= 57,030 (10% under 63,366, recorded 63,809 scaled by host speed 0.99x (group)) | pass |

## 39-bgsave-strings

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| mixed | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| mixed | bgsave_s | s | 6.51 | 6.35 | 6.73 | 6.4 | info | info |
| mixed | fits_1_5gib | bool | 0 | 0 | 0 | 0 | info | info |
| mixed | idle_mib | MiB | 1,060 | 1,067 | 1,146 | 1,062 | rel: <= 1,115 (5% over 1,062) | pass |
| mixed | peak_mib | MiB | 2,169 | 1,608 | 1,834 | 2,176 | vs_redis: 0.88x Redis <= 1.3x<br>rel: <= 2,502 (15% over 2,176) | pass<br>pass |
| mixed | peak_x_idle | x | 2.05 | 1.51 | 1.6 | 2.05 | info | info |
| mixed | writes | SETs | 961,280 | 1,090,120 | 987,040 | 947,920 | info | info |
| small64 | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| small64 | bgsave_s | s | 5.54 | 5.19 | 11.84 | 6.65 | info | info |
| small64 | fits_1_5gib | bool | 1 | 1 | 0 | 1 | bound: >= 1 | pass |
| small64 | idle_mib | MiB | 1,073 | 1,075 | 1,261 | 1,076 | rel: <= 1,129 (5% over 1,076) | pass |
| small64 | peak_mib | MiB | 1,173 | 1,167 | 2,331 | 1,165 | vs_redis: 0.50x Redis <= 0.6x<br>bound: <= 1,536<br>rel: <= 1,339 (15% over 1,165) | pass<br>pass<br>pass |
| small64 | peak_x_idle | x | 1.09 | 1.09 | 1.85 | 1.08 | info | info |
| small64 | writes | SETs | 1,296,120 | 1,222,760 | 2,376,080 | 1,484,880 | info | info |

## 40-wp-object-cache

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| d2048 | bytes_per_key | B | 2,131 | 2,115 | 2,614 | 2,131 | info | info |
| d2048 | get_p50_ms | ms | 0.183 | 0.167 | 0.695 | 0.183 | info | info |
| d2048 | get_p99_ms | ms | 0.271 | 0.247 | 1.4 | 0.279 | info | info |
| d2048 | get_rps | ops/s | 296,165 | 333,222 | 135,556 | 296,165 | rel: >= 266,548 (10% under 296,165, host speed 1.00x (host))<br>vs_redis: 0.41x Redis <= 0.769x | pass<br>pass |
| d2048 | keys | keys | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | info | info |
| d2048 | rss_mib | MiB | 2,053 | 2,034 | 2,531 | 2,055 | vs_redis: 0.80x Redis <= 1x<br>rel: <= 2,158 (5% over 2,055) | pass<br>pass |
| d2048 | set_p50_ms | ms | 0.183 | 0.167 | 0.687 | 0.183 | info | info |
| d2048 | set_p99_ms | ms | 0.271 | 0.247 | 1.38 | 0.279 | info | info |
| d2048 | set_rps | ops/s | 285,551 | 333,111 | 133,262 | 285,551 | rel: >= 256,996 (10% under 285,551, host speed 1.00x (host)) | pass |
| d2048 | used_memory_mib | MiB | 2,034 | 2,018 | 2,494 | 2,034 | info | info |
| d512 | bytes_per_key | B | 562.9 | 562.9 | 694.1 | 562.9 | info | info |
| d512 | get_p50_ms | ms | 0.183 | 0.159 | 0.663 | 0.183 | info | info |
| d512 | get_p99_ms | ms | 0.263 | 0.247 | 1.33 | 0.271 | info | info |
| d512 | get_rps | ops/s | 296,209 | 333,167 | 142,827 | 296,209 | rel: >= 266,588 (10% under 296,209, host speed 1.00x (host)) | pass |
| d512 | keys | keys | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | info | info |
| d512 | rss_mib | MiB | 554.1 | 555.1 | 687.7 | 554.7 | vs_redis: 0.81x Redis <= 1x<br>rel: <= 582.5 (5% over 554.7) | pass<br>pass |
| d512 | set_p50_ms | ms | 0.183 | 0.159 | 0.663 | 0.183 | info | info |
| d512 | set_p99_ms | ms | 0.263 | 0.247 | 1.35 | 0.279 | info | info |
| d512 | set_rps | ops/s | 285,551 | 332,890 | 142,816 | 285,551 | rel: >= 256,996 (10% under 285,551, host speed 1.00x (host)) | pass |
| d512 | used_memory_mib | MiB | 538.4 | 538.4 | 662.8 | 538.4 | info | info |

## 41-ft-hnsw-vs-redis

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| d384 | build_docs_per_s | docs/s | 1,594 | 8,358 | - | 8,199 | rel: >= 6,375 (10% under 7,084, recorded 8,199 scaled by host speed 0.86x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | narrow_default_qps | q/s | 2,771 | 2,624 | - | 3,204 | rel: >= 2,491 (10% under 2,768, recorded 3,204 scaled by host speed 0.86x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | narrow_default_recall_at_10 | ratio | 1 | 1 | - | 1 | rel: >= 0.98 (2% under 1) | pass |
| d384 | none_default_qps | q/s | 3,083 | 2,706 | - | 3,301 | rel: >= 2,566 (10% under 2,852, recorded 3,301 scaled by host speed 0.86x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | none_default_recall_at_10 | ratio | 0.377 | 0.373 | - | 0.372 | rel: >= 0.364 (2% under 0.372)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | none_ef100_qps | q/s | 2,016 | 1,990 | - | 2,229 | rel: >= 1,733 (10% under 1,926, recorded 2,229 scaled by host speed 0.86x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | none_ef100_recall_at_10 | ratio | 0.528 | 0.524 | - | 0.525 | rel: >= 0.515 (2% under 0.525)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | none_ef200_qps | q/s | 1,255 | 1,198 | - | 1,364 | rel: >= 1,060 (10% under 1,178, recorded 1,364 scaled by host speed 0.86x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | none_ef200_recall_at_10 | ratio | 0.68 | 0.677 | - | 0.681 | rel: >= 0.667 (2% under 0.681)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | none_ef50_qps | q/s | 2,680 | 2,760 | - | 3,213 | rel: >= 2,499 (10% under 2,776, recorded 3,213 scaled by host speed 0.86x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | none_ef50_recall_at_10 | ratio | 0.377 | 0.373 | - | 0.372 | rel: >= 0.364 (2% under 0.372)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | peak_rss_mib | MiB | 213.2 | 207.3 | - | 216.0 | rel: <= 226.8 (5% over 216.0)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | wide_default_qps | q/s | 1,591 | 1,645 | - | 1,959 | rel: >= 1,523 (10% under 1,692, recorded 1,959 scaled by host speed 0.86x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | wide_default_recall_at_10 | ratio | 0.496 | 0.494 | - | 0.493 | rel: >= 0.483 (2% under 0.493)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | wide_ef100_qps | q/s | 1,086 | 1,067 | - | 1,283 | rel: >= 997.3 (10% under 1,108, recorded 1,283 scaled by host speed 0.86x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | wide_ef100_recall_at_10 | ratio | 0.65 | 0.649 | - | 0.649 | rel: >= 0.636 (2% under 0.649)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | wide_ef50_qps | q/s | 1,639 | 1,791 | - | 2,026 | rel: >= 1,575 (10% under 1,751, recorded 2,026 scaled by host speed 0.86x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | wide_ef50_recall_at_10 | ratio | 0.496 | 0.494 | - | 0.493 | rel: >= 0.483 (2% under 0.493)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | build_docs_per_s | docs/s | 2,520 | 14,799 | - | 15,276 | rel: >= 12,495 (10% under 13,883, recorded 15,276 scaled by host speed 0.91x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | knn_max_ms_beside_writes | ms | 3.31 | 9.05 | - | 4.96 | info | info |
| d64 | knn_p99_ms_beside_writes | ms | 0.33 | 0.333 | - | 0.278 | rel: <= 0.478 (50% over 0.278, +0.2) | pass |
| d64 | narrow_default_qps | q/s | 1,175 | 1,096 | - | 1,297 | rel: >= 1,061 (10% under 1,179, recorded 1,297 scaled by host speed 0.91x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | narrow_default_recall_at_10 | ratio | 1 | 1 | - | 1 | rel: >= 0.98 (2% under 1) | pass |
| d64 | none_default_qps | q/s | 4,738 | 4,412 | - | 5,073 | rel: >= 4,149 (10% under 4,610, recorded 5,073 scaled by host speed 0.91x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | none_default_recall_at_10 | ratio | 0.506 | 0.506 | - | 0.502 | rel: >= 0.492 (2% under 0.502)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | none_ef100_qps | q/s | 3,192 | 3,356 | - | 3,395 | rel: >= 2,777 (10% under 3,086, recorded 3,395 scaled by host speed 0.91x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | none_ef100_recall_at_10 | ratio | 0.669 | 0.669 | - | 0.667 | rel: >= 0.654 (2% under 0.667)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | none_ef200_qps | q/s | 1,840 | 2,189 | - | 2,006 | rel: >= 1,641 (10% under 1,823, recorded 2,006 scaled by host speed 0.91x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | none_ef200_recall_at_10 | ratio | 0.812 | 0.817 | - | 0.815 | rel: >= 0.799 (2% under 0.815)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | none_ef50_qps | q/s | 4,752 | 4,102 | - | 5,133 | rel: >= 4,198 (10% under 4,665, recorded 5,133 scaled by host speed 0.91x (group))<br>vs_redis: vs_redis: Redis not measured this run | **FAIL** |
| d64 | none_ef50_recall_at_10 | ratio | 0.506 | 0.506 | - | 0.502 | rel: >= 0.492 (2% under 0.502)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | peak_rss_mib | MiB | 315.7 | 271.3 | - | 315.2 | rel: <= 331.0 (5% over 315.2)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | wide_default_qps | q/s | 1,852 | 2,096 | - | 2,302 | rel: >= 1,883 (10% under 2,092, recorded 2,302 scaled by host speed 0.91x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | wide_default_recall_at_10 | ratio | 0.631 | 0.629 | - | 0.627 | rel: >= 0.614 (2% under 0.627)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | wide_ef100_qps | q/s | 1,232 | 1,356 | - | 1,562 | rel: >= 1,278 (10% under 1,420, recorded 1,562 scaled by host speed 0.91x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | wide_ef100_recall_at_10 | ratio | 0.783 | 0.785 | - | 0.784 | rel: >= 0.768 (2% under 0.784)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | wide_ef50_qps | q/s | 1,666 | 2,153 | - | 2,302 | rel: >= 1,883 (10% under 2,092, recorded 2,302 scaled by host speed 0.91x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | wide_ef50_recall_at_10 | ratio | 0.631 | 0.629 | - | 0.627 | rel: >= 0.614 (2% under 0.627)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |

## 42-alone-scripts-mix

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | appwrite_ops_c200 | ops/s | 101,077 | 236,540 | 96,298 | 135,076 | rel: >= 121,962 (10% under 135,514, recorded 135,076 scaled by host speed 1.00x (group))<br>vs_redis: 0.41x Redis <= 1x | pass<br>pass |
| default | appwrite_ops_c500 | ops/s | 98,743 | 239,179 | 89,073 | 134,280 | rel: >= 121,243 (10% under 134,715, recorded 134,280 scaled by host speed 1.00x (group))<br>vs_redis: 0.37x Redis <= 1x | pass<br>pass |
| default | appwrite_p50_ms_c200 | ms | 1.98 | 0.847 | 2 | 1.49 | info | info |
| default | appwrite_p50_ms_c500 | ms | 5.05 | 2.1 | 5.5 | 3.73 | info | info |
| default | appwrite_p999_ms_c200 | ms | 2.61 | 1.44 | 4.64 | 2.04 | info | info |
| default | appwrite_p999_ms_c500 | ms | 6.14 | 3.68 | 11.65 | 5.15 | info | info |
| default | appwrite_p99_ms_c200 | ms | 2.19 | 0.967 | 4.03 | 1.71 | info | info |
| default | appwrite_p99_ms_c500 | ms | 5.54 | 2.32 | 10.69 | 4.25 | info | info |
| default | appwrite_tag_ops_c200 | ops/s | 206,092 | 240,949 | 95,335 | 245,644 | rel: >= 221,796 (10% under 246,440, recorded 245,644 scaled by host speed 1.00x (group))<br>vs_redis: 0.40x Redis <= 0.556x | pass<br>pass |
| default | appwrite_tag_ops_c500 | ops/s | 212,119 | 242,877 | 91,941 | 247,389 | rel: >= 223,371 (10% under 248,190, recorded 247,389 scaled by host speed 1.00x (group))<br>vs_redis: 0.38x Redis <= 0.556x | pass<br>pass |
| default | appwrite_tag_p50_ms_c200 | ms | 0.967 | 0.831 | 2.02 | 0.807 | info | info |
| default | appwrite_tag_p50_ms_c500 | ms | 2.35 | 2.06 | 5.31 | 2.02 | info | info |
| default | appwrite_tag_p999_ms_c200 | ms | 1.44 | 1.34 | 4.51 | 1.57 | info | info |
| default | appwrite_tag_p999_ms_c500 | ms | 3.89 | 3.71 | 11.52 | 4.48 | info | info |
| default | appwrite_tag_p99_ms_c200 | ms | 1.09 | 0.959 | 4.08 | 0.927 | info | info |
| default | appwrite_tag_p99_ms_c500 | ms | 2.69 | 2.3 | 10.49 | 2.3 | info | info |
| default | cad_cad_deleted_pct_c200 | % | 3.76 | 2.16 | 5.19 | 2.69 | info | info |
| default | cad_cad_deleted_pct_c500 | % | 3.65 | 2.14 | 5.3 | 2.58 | info | info |
| default | cad_ops_c200 | ops/s | 177,404 | 308,416 | 128,360 | 247,935 | rel: >= 223,864 (10% under 248,738, recorded 247,935 scaled by host speed 1.00x (group))<br>vs_redis: 0.42x Redis <= 0.714x | pass<br>pass |
| default | cad_ops_c500 | ops/s | 182,854 | 311,210 | 124,937 | 258,536 | rel: >= 233,436 (10% under 259,374, recorded 258,536 scaled by host speed 1.00x (group))<br>vs_redis: 0.40x Redis <= 0.714x | pass<br>pass |
| default | cad_p50_ms_c200 | ms | 1.13 | 0.647 | 1.51 | 0.791 | info | info |
| default | cad_p50_ms_c500 | ms | 2.73 | 1.6 | 3.89 | 1.91 | info | info |
| default | cad_p999_ms_c200 | ms | 1.9 | 1.14 | 3.25 | 1.89 | info | info |
| default | cad_p999_ms_c500 | ms | 4.25 | 3.41 | 8.51 | 4.25 | info | info |
| default | cad_p99_ms_c200 | ms | 1.55 | 0.751 | 3.04 | 1.46 | info | info |
| default | cad_p99_ms_c500 | ms | 3.69 | 1.8 | 7.62 | 3.28 | info | info |
| default | cad_tag_cad_deleted_pct_c200 | % | 2.36 | 2.12 | 5.33 | 2.1 | info | info |
| default | cad_tag_cad_deleted_pct_c500 | % | 2.35 | 2.12 | 5.37 | 2.1 | info | info |
| default | cad_tag_ops_c200 | ops/s | 280,797 | 313,853 | 124,812 | 316,963 | rel: >= 286,190 (10% under 317,989, recorded 316,963 scaled by host speed 1.00x (group))<br>vs_redis: 0.40x Redis <= 0.556x | pass<br>pass |
| default | cad_tag_ops_c500 | ops/s | 283,372 | 314,538 | 124,464 | 318,944 | rel: >= 287,980 (10% under 319,977, recorded 318,944 scaled by host speed 1.00x (group))<br>vs_redis: 0.40x Redis <= 0.556x | pass<br>pass |
| default | cad_tag_p50_ms_c200 | ms | 0.711 | 0.639 | 1.55 | 0.631 | info | info |
| default | cad_tag_p50_ms_c500 | ms | 1.76 | 1.58 | 3.94 | 1.56 | info | info |
| default | cad_tag_p999_ms_c200 | ms | 1.27 | 1.05 | 3.39 | 1.03 | info | info |
| default | cad_tag_p999_ms_c500 | ms | 3.55 | 4.7 | 8.7 | 4.86 | info | info |
| default | cad_tag_p99_ms_c200 | ms | 0.815 | 0.743 | 3.12 | 0.727 | info | info |
| default | cad_tag_p99_ms_c500 | ms | 1.99 | 1.87 | 7.68 | 1.81 | info | info |
| default | nextcloud_cad_deleted_pct_c200 | % | 34.04 | 30.50 | 43.01 | 31.02 | info | info |
| default | nextcloud_cad_deleted_pct_c500 | % | 34.04 | 31.06 | 43.86 | 31.33 | info | info |
| default | nextcloud_noscript_ops_c200 | ops/s | 304,740 | 333,740 | 157,351 | 305,409 | rel: >= 275,758 (10% under 306,398, recorded 305,409 scaled by host speed 1.00x (group))<br>vs_redis: 0.47x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_noscript_ops_c500 | ops/s | 294,662 | 319,894 | 154,696 | 291,432 | rel: >= 263,138 (10% under 292,376, recorded 291,432 scaled by host speed 1.00x (group))<br>vs_redis: 0.48x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_noscript_p50_ms_c200 | ms | 0.615 | 0.559 | 1.24 | 0.615 | info | info |
| default | nextcloud_noscript_p50_ms_c500 | ms | 1.65 | 1.53 | 3.17 | 1.67 | info | info |
| default | nextcloud_noscript_p999_ms_c200 | ms | 1.49 | 1.05 | 2.67 | 1.33 | info | info |
| default | nextcloud_noscript_p999_ms_c500 | ms | 5.31 | 4.99 | 7.04 | 5.28 | info | info |
| default | nextcloud_noscript_p99_ms_c200 | ms | 0.967 | 0.879 | 2.48 | 0.967 | info | info |
| default | nextcloud_noscript_p99_ms_c500 | ms | 2.54 | 2.33 | 6.08 | 2.58 | info | info |
| default | nextcloud_ops_c200 | ops/s | 253,375 | 339,074 | 150,761 | 323,553 | rel: >= 292,141 (10% under 324,601, recorded 323,553 scaled by host speed 1.00x (group))<br>vs_redis: 0.44x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_ops_c500 | ops/s | 252,744 | 323,995 | 144,428 | 313,767 | rel: >= 283,305 (10% under 314,783, recorded 313,767 scaled by host speed 1.00x (group))<br>vs_redis: 0.45x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_p50_ms_c200 | ms | 0.559 | 0.543 | 1.29 | 0.607 | info | info |
| default | nextcloud_p50_ms_c500 | ms | 1.51 | 1.49 | 3.38 | 1.53 | info | info |
| default | nextcloud_p999_ms_c200 | ms | 11.46 | 1.13 | 2.86 | 1.81 | info | info |
| default | nextcloud_p999_ms_c500 | ms | 20.73 | 5.41 | 7.71 | 6.01 | info | info |
| default | nextcloud_p99_ms_c200 | ms | 5.28 | 0.863 | 2.59 | 0.887 | rel: <= 1.89 (50% over 0.887, +1)<br>vs_redis: 0.33x Redis <= 0.75x | pass<br>pass |
| default | nextcloud_p99_ms_c500 | ms | 11.01 | 2.32 | 6.46 | 2.46 | rel: <= 3.69 (50% over 2.46, +1)<br>vs_redis: 0.36x Redis <= 0.75x | pass<br>pass |
| default | nextcloud_p99_over_noscript_c200 | x | 5.46 | 0.982 | 1.05 | 0.917 | bound: <= 2 | pass |
| default | nextcloud_p99_over_noscript_c500 | x | 4.33 | 0.993 | 1.06 | 0.957 | bound: <= 2 | pass |
| default | superset_cad_deleted_pct_c200 | % | 52.41 | 52.32 | 45.09 | 52.73 | info | info |
| default | superset_cad_deleted_pct_c500 | % | 51.01 | 50.94 | 43.75 | 51.56 | info | info |
| default | superset_ops_c200 | ops/s | 103,549 | 100,779 | 53,373 | 111,666 | rel: >= 100,825 (10% under 112,027, recorded 111,666 scaled by host speed 1.00x (group))<br>vs_redis: 0.53x Redis <= 0.833x | **FAIL** |
| default | superset_ops_c500 | ops/s | 88,969 | 87,120 | 47,368 | 96,888 | rel: >= 87,482 (10% under 97,202, recorded 96,888 scaled by host speed 1.00x (group))<br>vs_redis: 0.54x Redis <= 0.833x | **FAIL** |
| default | superset_p50_ms_c200 | ms | 1.82 | 1.97 | 3.73 | 1.77 | info | info |
| default | superset_p50_ms_c500 | ms | 5.47 | 5.7 | 10.62 | 5.12 | info | info |
| default | superset_p999_ms_c200 | ms | 22.78 | 4.51 | 7.81 | 4.05 | info | info |
| default | superset_p999_ms_c500 | ms | 30.21 | 12.93 | 21.89 | 11.90 | info | info |
| default | superset_p99_ms_c200 | ms | 5.79 | 2.86 | 7.1 | 2.67 | rel: <= 4.01 (50% over 2.67, +1)<br>vs_redis: 0.40x Redis <= 0.75x | pass<br>pass |
| default | superset_p99_ms_c500 | ms | 11.33 | 9.28 | 17.79 | 8.51 | rel: <= 12.77 (50% over 8.51, +1)<br>vs_redis: 0.52x Redis <= 0.75x | pass<br>pass |

## 43-slab-churn

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| b100-c10 | load_rss_mib | MiB | 155.8 | 155.9 | 178.9 | 156.5 | info | info |
| b100-c10 | load_used_mib | MiB | 141.6 | 141.6 | 159.2 | 141.6 | info | info |
| b100-c10 | peak_rss_mib | MiB | 180.2 | 182.2 | 179.7 | 182.9 | info | info |
| b100-c10 | peak_vs_off | x | 1 | 1.05 | 1 | 1.04 | bound: <= 1.07 | pass |
| b100-c10 | peak_x_load | x | 1.16 | 1.17 | 1 | 1.17 | rel: <= 1.23 (5% over 1.17) | pass |
| b100-c10 | peak_x_load_off | x | 1.15 | 1.12 | 1 | 1.12 | info | info |
| b100-c10 | settled_rss_mib | MiB | 180.2 | 163.8 | 174.0 | 160.8 | rel: <= 168.8 (5% over 160.8) | pass |
| b100-c10 | settled_used_mib | MiB | 141.7 | 141.7 | 160.2 | 141.7 | info | info |
| b100-c10 | settled_x_load | x | 1.16 | 1.05 | 0.973 | 1.03 | rel: <= 1.08 (5% over 1.03)<br>bound: <= 1.08 | pass<br>pass |
| b100-c20 | load_rss_mib | MiB | 156.8 | 156.3 | 178.8 | 157.5 | info | info |
| b100-c20 | load_used_mib | MiB | 141.6 | 141.6 | 159.2 | 141.6 | info | info |
| b100-c20 | peak_rss_mib | MiB | 181.6 | 183.5 | 178.8 | 184.5 | info | info |
| b100-c20 | peak_vs_off | x | 1.01 | 1.02 | 1 | 1.02 | bound: <= 1.07 | pass |
| b100-c20 | peak_x_load | x | 1.16 | 1.17 | 1 | 1.17 | rel: <= 1.23 (5% over 1.17) | pass |
| b100-c20 | peak_x_load_off | x | 1.15 | 1.15 | 1 | 1.15 | info | info |
| b100-c20 | settled_rss_mib | MiB | 181.6 | 164.1 | 174.6 | 165.1 | rel: <= 173.3 (5% over 165.1) | pass |
| b100-c20 | settled_used_mib | MiB | 141.7 | 141.7 | 160.9 | 141.7 | info | info |
| b100-c20 | settled_x_load | x | 1.16 | 1.05 | 0.976 | 1.05 | rel: <= 1.1 (5% over 1.05)<br>bound: <= 1.08 | pass<br>pass |
| kb1-c10 | load_rss_mib | MiB | 1,044 | 1,043 | 1,302 | 1,045 | info | info |
| kb1-c10 | load_used_mib | MiB | 1,027 | 1,027 | 1,273 | 1,027 | info | info |
| kb1-c10 | peak_rss_mib | MiB | 1,195 | 1,204 | 1,303 | 1,206 | info | info |
| kb1-c10 | peak_vs_off | x | 1 | 1.01 | 1 | 1.01 | bound: <= 1.07 | pass |
| kb1-c10 | peak_x_load | x | 1.14 | 1.15 | 1 | 1.15 | rel: <= 1.21 (5% over 1.15) | pass |
| kb1-c10 | peak_x_load_off | x | 1.14 | 1.14 | 1 | 1.14 | info | info |
| kb1-c10 | settled_rss_mib | MiB | 1,195 | 1,078 | 1,299 | 1,079 | rel: <= 1,133 (5% over 1,079) | pass |
| kb1-c10 | settled_used_mib | MiB | 1,027 | 1,027 | 1,274 | 1,027 | info | info |
| kb1-c10 | settled_x_load | x | 1.14 | 1.03 | 0.998 | 1.03 | rel: <= 1.08 (5% over 1.03)<br>bound: <= 1.07 | pass<br>pass |
| kb1-c20 | load_rss_mib | MiB | 1,044 | 1,044 | 1,302 | 1,045 | info | info |
| kb1-c20 | load_used_mib | MiB | 1,027 | 1,027 | 1,273 | 1,027 | info | info |
| kb1-c20 | peak_rss_mib | MiB | 1,342 | 1,192 | 1,304 | 1,193 | info | info |
| kb1-c20 | peak_vs_off | x | 1.14 | 1.01 | 1 | 1.01 | bound: <= 1.07 | pass |
| kb1-c20 | peak_x_load | x | 1.29 | 1.14 | 1 | 1.14 | rel: <= 1.2 (5% over 1.14) | pass |
| kb1-c20 | peak_x_load_off | x | 1.13 | 1.13 | 1 | 1.13 | info | info |
| kb1-c20 | settled_rss_mib | MiB | 1,146 | 1,079 | 1,300 | 1,099 | rel: <= 1,154 (5% over 1,099) | pass |
| kb1-c20 | settled_used_mib | MiB | 1,027 | 1,027 | 1,275 | 1,027 | info | info |
| kb1-c20 | settled_x_load | x | 1.1 | 1.03 | 0.998 | 1.05 | rel: <= 1.1 (5% over 1.05)<br>bound: <= 1.07 | pass<br>pass |
| mixed-c10 | load_rss_mib | MiB | 970.6 | 979.9 | 1,056 | 973.8 | info | info |
| mixed-c10 | load_used_mib | MiB | 954.9 | 963.2 | 1,032 | 954.9 | info | info |
| mixed-c10 | peak_rss_mib | MiB | 1,015 | 1,003 | 1,063 | 1,009 | info | info |
| mixed-c10 | peak_x_load | x | 1.05 | 1.02 | 1.01 | 1.04 | rel: <= 1.14 (10% over 1.04) | pass |
| mixed-c10 | settled_rss_mib | MiB | 1,015 | 1,003 | 1,055 | 1,009 | rel: <= 1,060 (5% over 1,009) | pass |
| mixed-c10 | settled_used_mib | MiB | 953.4 | 961.7 | 1,030 | 953.4 | info | info |
| mixed-c10 | settled_x_load | x | 1.05 | 1.02 | 1 | 1.04 | rel: <= 1.09 (5% over 1.04) | pass |
| mixed-c20 | load_rss_mib | MiB | 971.0 | 980.2 | 1,056 | 973.9 | info | info |
| mixed-c20 | load_used_mib | MiB | 954.9 | 963.2 | 1,032 | 954.9 | info | info |
| mixed-c20 | peak_rss_mib | MiB | 989.9 | 1,020 | 1,075 | 992.6 | info | info |
| mixed-c20 | peak_x_load | x | 1.02 | 1.04 | 1.02 | 1.02 | rel: <= 1.12 (10% over 1.02) | pass |
| mixed-c20 | settled_rss_mib | MiB | 989.9 | 1,020 | 1,056 | 992.6 | rel: <= 1,042 (5% over 992.6) | pass |
| mixed-c20 | settled_used_mib | MiB | 953.7 | 962.0 | 1,030 | 953.7 | info | info |
| mixed-c20 | settled_x_load | x | 1.02 | 1.04 | 1 | 1.02 | rel: <= 1.07 (5% over 1.02) | pass |
| pass-latency | get_ops_per_s_pass | ops/s | 152,013 | 166,452 | - | 154,320 | info | info |
| pass-latency | get_p999_ms | ms | 0.639 | 0.663 | - | 0.627 | rel: <= 0.827 (25% over 0.627, +0.2) | pass |
| pass-latency | get_p99_excess_ms | ms | -0.235 | -0.209 | - | -0.228 | bound: <= 0.2 | pass |
| pass-latency | get_p99_idle_ms | ms | 0.491 | 0.443 | - | 0.479 | info | info |
| pass-latency | get_p99_ms | ms | 0.495 | 0.455 | - | 0.487 | rel: <= 0.687 (25% over 0.487, +0.2) | pass |
| pass-latency | get_p99_pass_over_idle | x | 1.02 | 1.03 | - | 1.02 | info | info |
| pass-latency | pass_s | s | 6.77 | 14.34 | - | 18.91 | info | info |
| pass-latency | set_ops_per_s_pass | ops/s | 152,016 | 166,449 | - | 154,322 | info | info |
| pass-latency | set_p999_ms | ms | 0.623 | 0.591 | - | 0.671 | rel: <= 0.871 (25% over 0.671, +0.2) | pass |
| pass-latency | set_p99_excess_ms | ms | -0.235 | -0.209 | - | -0.232 | bound: <= 0.2 | pass |
| pass-latency | set_p99_idle_ms | ms | 0.487 | 0.443 | - | 0.479 | info | info |
| pass-latency | set_p99_ms | ms | 0.495 | 0.455 | - | 0.487 | rel: <= 0.687 (25% over 0.487, +0.2) | pass |
| pass-latency | set_p99_pass_over_idle | x | 1.02 | 1.03 | - | 1.02 | info | info |
| snapshot | bgsave_rss_mib | MiB | 2,289 | 2,285 | 2,583 | 2,289 | info | info |
| snapshot | final_rss_mib | MiB | 2,373 | 2,207 | 2,584 | 2,208 | rel: <= 2,319 (5% over 2,208) | pass |
| snapshot | final_used_mib | MiB | 2,052 | 2,053 | 2,545 | 2,053 | info | info |
| snapshot | final_x_used | x | 1.16 | 1.08 | 1.01 | 1.08 | rel: <= 1.13 (5% over 1.08) | pass |
| snapshot | load_rss_mib | MiB | 2,074 | 2,071 | 2,587 | 2,074 | info | info |
| snapshot | peak_rss_mib | MiB | 2,890 | 2,668 | 2,647 | 2,564 | info | info |
| snapshot | rewrite_rss_mib | MiB | 2,373 | 2,209 | 2,586 | 2,210 | info | info |

## 44-vector-sets-hnsw

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| glove100_100k | bytes_per_vector | B | 495.8 | 547.7 | 869.3 | 547.9 | rel: <= 575.3 (5% over 547.9) | pass |
| glove100_100k | graph_ready_s | s | 0.0001 | 0.157 | 0.0001 | 0.21 | info | info |
| glove100_100k | recall_at_10 | ratio | 1 | 0.897 | 0.874 | 0.896 | rel: >= 0.878 (2% under 0.896)<br>vs_redis: 0.97x Redis <= 1.0101x | pass<br>pass |
| glove100_100k | vadd_per_s | VADD/s | 304,798 | 14,599 | 2,137 | 13,500 | rel: >= 12,150 (10% under 13,500, host speed 1.00x (group)) | pass |
| glove100_100k | vsim_p50_ms_c1 | ms | 12.73 | 0.309 | 0.611 | 0.347 | info | info |
| glove100_100k | vsim_p50_ms_c50 | ms | 156.2 | 3.33 | 6.67 | 3.56 | info | info |
| glove100_100k | vsim_p50_ms_c8 | ms | 25.00 | 0.56 | 1.14 | 0.628 | info | info |
| glove100_100k | vsim_p99_ms_c1 | ms | 13.43 | 0.402 | 0.894 | 0.454 | info | info |
| glove100_100k | vsim_p99_ms_c50 | ms | 169.8 | 3.96 | 11.96 | 4.21 | info | info |
| glove100_100k | vsim_p99_ms_c8 | ms | 26.34 | 0.984 | 2.27 | 1.07 | info | info |
| glove100_100k | vsim_qps_c1 | q/s | 78.55 | 3,210 | 1,612 | 2,815 | rel: >= 2,392 (15% under 2,815, host speed 1.00x (group))<br>vs_redis: 0.50x Redis <= 1.2x | pass<br>pass |
| glove100_100k | vsim_qps_c50 | q/s | 319.3 | 15,326 | 7,301 | 14,211 | rel: >= 12,079 (15% under 14,211, host speed 1.00x (group))<br>vs_redis: 0.48x Redis <= 1.15x | pass<br>pass |
| glove100_100k | vsim_qps_c8 | q/s | 319.6 | 13,200 | 6,481 | 12,097 | rel: >= 10,282 (15% under 12,097, host speed 1.00x (group))<br>vs_redis: 0.49x Redis <= 1.15x | pass<br>pass |
| laion768_100k | bytes_per_vector | B | 3,168 | 1,253 | 1,525 | 1,253 | rel: <= 1,316 (5% over 1,253) | pass |
| laion768_100k | graph_ready_s | s | 0.0001 | 0.312 | 0.0001 | 0.365 | info | info |
| laion768_100k | recall_at_10 | ratio | 0.998 | 0.972 | 0.969 | 0.969 | rel: >= 0.95 (2% under 0.969)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| laion768_100k | vadd_per_s | VADD/s | 133,961 | 11,054 | 1,706 | 9,848 | rel: >= 8,863 (10% under 9,848, host speed 1.00x (group)) | pass |
| laion768_100k | vsim_p50_ms_c1 | ms | 41.05 | 0.476 | 0.665 | 0.492 | info | info |
| laion768_100k | vsim_p50_ms_c50 | ms | 525.8 | 4.96 | 7.44 | 5.28 | info | info |
| laion768_100k | vsim_p50_ms_c8 | ms | 82.18 | 0.846 | 1.25 | 0.909 | info | info |
| laion768_100k | vsim_p99_ms_c1 | ms | 43.58 | 0.641 | 0.945 | 0.629 | info | info |
| laion768_100k | vsim_p99_ms_c50 | ms | 547.1 | 5.84 | 13.30 | 6.27 | info | info |
| laion768_100k | vsim_p99_ms_c8 | ms | 126.2 | 1.55 | 2.5 | 1.61 | info | info |
| laion768_100k | vsim_qps_c1 | q/s | 24.33 | 2,099 | 1,488 | 2,052 | rel: >= 1,744 (15% under 2,052, host speed 1.00x (group))<br>vs_redis: 0.71x Redis <= 1.2x | pass<br>pass |
| laion768_100k | vsim_qps_c50 | q/s | 96.26 | 10,046 | 6,553 | 9,493 | rel: >= 8,069 (15% under 9,493, host speed 1.00x (group))<br>vs_redis: 0.65x Redis <= 1.15x | pass<br>pass |
| laion768_100k | vsim_qps_c8 | q/s | 96.87 | 8,826 | 5,862 | 8,305 | rel: >= 7,059 (15% under 8,305, host speed 1.00x (group))<br>vs_redis: 0.66x Redis <= 1.15x | pass<br>pass |
| laion768_100k_noquant | bytes_per_vector | B | 3,168 | 3,565 | 3,830 | 3,564 | rel: <= 3,742 (5% over 3,564)<br>vs_redis: 0.93x Redis <= 1x | pass<br>pass |
| laion768_100k_noquant | graph_ready_s | s | 0.0001 | 0.78 | 0.0001 | 0.787 | info | info |
| laion768_100k_noquant | recall_at_10 | ratio | 0.998 | 0.991 | 0.986 | 0.992 | rel: >= 0.972 (2% under 0.992)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| laion768_100k_noquant | vadd_per_s | VADD/s | 138,959 | 4,684 | 993.8 | 4,849 | rel: >= 4,365 (10% under 4,849, host speed 1.00x (group)) | pass |
| laion768_100k_noquant | vsim_p50_ms_c1 | ms | 39.57 | 0.777 | 0.834 | 0.753 | info | info |
| laion768_100k_noquant | vsim_p50_ms_c50 | ms | 503.0 | 8.98 | 9.94 | 8.98 | info | info |
| laion768_100k_noquant | vsim_p50_ms_c8 | ms | 81.39 | 1.52 | 1.65 | 1.49 | info | info |
| laion768_100k_noquant | vsim_p99_ms_c1 | ms | 42.65 | 1.07 | 1.15 | 1.02 | info | info |
| laion768_100k_noquant | vsim_p99_ms_c50 | ms | 1,023 | 10.42 | 17.58 | 10.57 | info | info |
| laion768_100k_noquant | vsim_p99_ms_c8 | ms | 84.50 | 2.93 | 3.15 | 2.68 | info | info |
| laion768_100k_noquant | vsim_qps_c1 | q/s | 25.19 | 1,295 | 1,199 | 1,333 | rel: >= 1,133 (15% under 1,333, host speed 1.00x (group))<br>vs_redis: 0.93x Redis <= 1.2x | pass<br>pass |
| laion768_100k_noquant | vsim_qps_c50 | q/s | 96.28 | 5,546 | 4,898 | 5,590 | rel: >= 4,752 (15% under 5,590, host speed 1.00x (group))<br>vs_redis: 0.88x Redis <= 1.15x | pass<br>pass |
| laion768_100k_noquant | vsim_qps_c8 | q/s | 98.26 | 5,031 | 4,543 | 5,173 | rel: >= 4,397 (15% under 5,173, host speed 1.00x (group))<br>vs_redis: 0.90x Redis <= 1.15x | pass<br>pass |
| sift128_100k | bytes_per_vector | B | 607.8 | 611.7 | 885.3 | 612.2 | rel: <= 642.8 (5% over 612.2) | pass |
| sift128_100k | graph_ready_s | s | 0.0001 | 0.053 | 0.0001 | 0.105 | info | info |
| sift128_100k | recall_at_10 | ratio | 1 | 0.976 | 0.972 | 0.976 | rel: >= 0.956 (2% under 0.976)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| sift128_100k | vadd_per_s | VADD/s | 261,643 | 20,444 | 3,948 | 18,853 | rel: >= 16,917 (10% under 18,796, recorded 18,853 scaled by host speed 1.00x (group)) | pass |
| sift128_100k | vsim_p50_ms_c1 | ms | 12.86 | 0.279 | 0.437 | 0.294 | info | info |
| sift128_100k | vsim_p50_ms_c50 | ms | 159.1 | 2.75 | 5.51 | 2.96 | info | info |
| sift128_100k | vsim_p50_ms_c8 | ms | 25.64 | 0.492 | 0.968 | 0.522 | info | info |
| sift128_100k | vsim_p99_ms_c1 | ms | 13.57 | 0.358 | 0.588 | 0.341 | info | info |
| sift128_100k | vsim_p99_ms_c50 | ms | 172.3 | 3.71 | 9.72 | 3.57 | info | info |
| sift128_100k | vsim_p99_ms_c8 | ms | 26.53 | 0.871 | 1.76 | 0.698 | info | info |
| sift128_100k | vsim_qps_c1 | q/s | 77.68 | 3,568 | 2,254 | 3,408 | rel: >= 2,888 (15% under 3,398, recorded 3,408 scaled by host speed 1.00x (group))<br>vs_redis: 0.63x Redis <= 1.2x | pass<br>pass |
| sift128_100k | vsim_qps_c50 | q/s | 305.6 | 18,078 | 8,842 | 16,855 | rel: >= 14,283 (15% under 16,804, recorded 16,855 scaled by host speed 1.00x (group))<br>vs_redis: 0.49x Redis <= 1.15x | pass<br>pass |
| sift128_100k | vsim_qps_c8 | q/s | 311.8 | 15,085 | 7,890 | 15,264 | rel: >= 12,935 (15% under 15,218, recorded 15,264 scaled by host speed 1.00x (group))<br>vs_redis: 0.52x Redis <= 1.15x | pass<br>pass |
| sift128_100k_default | bytes_per_vector | B | 607.7 | 997.5 | 885.0 | 997.3 | rel: <= 1,047 (5% over 997.3) | pass |
| sift128_100k_default | graph_ready_s | s | 0.0001 | 0.213 | 0.0001 | 0.21 | info | info |
| sift128_100k_default | recall_at_10 | ratio | 1 | 0.998 | 0.973 | 0.998 | rel: >= 0.978 (2% under 0.998)<br>vs_redis: 0.97x Redis <= 1.0101x | pass<br>pass |
| sift128_100k_default | vadd_per_s | VADD/s | 265,656 | 16,193 | 4,097 | 15,201 | rel: >= 13,641 (10% under 15,157, recorded 15,201 scaled by host speed 1.00x (group)) | pass |
| sift128_100k_default | vsim_p50_ms_c1 | ms | 11.99 | 0.373 | 0.456 | 0.386 | info | info |
| sift128_100k_default | vsim_p50_ms_c50 | ms | 152.3 | 3.97 | 5.43 | 3.95 | info | info |
| sift128_100k_default | vsim_p50_ms_c8 | ms | 24.83 | 0.682 | 0.962 | 0.69 | info | info |
| sift128_100k_default | vsim_p99_ms_c1 | ms | 12.77 | 0.445 | 0.607 | 0.49 | info | info |
| sift128_100k_default | vsim_p99_ms_c50 | ms | 166.1 | 4.65 | 9.72 | 4.56 | info | info |
| sift128_100k_default | vsim_p99_ms_c8 | ms | 38.51 | 1.2 | 1.75 | 1.14 | info | info |
| sift128_100k_default | vsim_qps_c1 | q/s | 83.33 | 2,703 | 2,173 | 2,603 | rel: >= 2,206 (15% under 2,595, recorded 2,603 scaled by host speed 1.00x (group))<br>vs_redis: 0.80x Redis <= 1.2x | pass<br>pass |
| sift128_100k_default | vsim_qps_c50 | q/s | 319.2 | 12,886 | 8,955 | 12,691 | rel: >= 10,755 (15% under 12,653, recorded 12,691 scaled by host speed 1.00x (group))<br>vs_redis: 0.69x Redis <= 1.15x | pass<br>pass |
| sift128_100k_default | vsim_qps_c8 | q/s | 321.5 | 10,978 | 7,953 | 10,929 | rel: >= 9,263 (15% under 10,897, recorded 10,929 scaled by host speed 1.00x (group))<br>vs_redis: 0.72x Redis <= 1.15x | pass<br>pass |
| sift128_100k_noquant | bytes_per_vector | B | 607.8 | 997.9 | 1,270 | 997.4 | rel: <= 1,047 (5% over 997.4)<br>vs_redis: 0.79x Redis <= 1x | pass<br>pass |
| sift128_100k_noquant | graph_ready_s | s | 0.0001 | 0.208 | 0.0001 | 0.105 | info | info |
| sift128_100k_noquant | recall_at_10 | ratio | 1 | 0.998 | 0.995 | 0.998 | rel: >= 0.978 (2% under 0.998)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| sift128_100k_noquant | vadd_per_s | VADD/s | 284,227 | 15,186 | 3,100 | 14,781 | rel: >= 12,936 (10% under 14,374, recorded 14,781 scaled by host speed 0.97x (group)) | pass |
| sift128_100k_noquant | vsim_p50_ms_c1 | ms | 12.92 | 0.399 | 0.479 | 0.384 | info | info |
| sift128_100k_noquant | vsim_p50_ms_c50 | ms | 156.8 | 4.1 | 6.08 | 3.89 | info | info |
| sift128_100k_noquant | vsim_p50_ms_c8 | ms | 25.70 | 0.687 | 1.05 | 0.664 | info | info |
| sift128_100k_noquant | vsim_p99_ms_c1 | ms | 13.55 | 0.481 | 0.601 | 0.46 | info | info |
| sift128_100k_noquant | vsim_p99_ms_c50 | ms | 170.1 | 4.81 | 10.77 | 4.59 | info | info |
| sift128_100k_noquant | vsim_p99_ms_c8 | ms | 39.51 | 0.892 | 1.97 | 0.907 | info | info |
| sift128_100k_noquant | vsim_qps_c1 | q/s | 77.42 | 2,522 | 2,082 | 2,625 | rel: >= 2,170 (15% under 2,552, recorded 2,625 scaled by host speed 0.97x (group))<br>vs_redis: 0.83x Redis <= 1.2x | pass<br>pass |
| sift128_100k_noquant | vsim_qps_c50 | q/s | 312.2 | 12,236 | 8,009 | 12,843 | rel: >= 10,616 (15% under 12,489, recorded 12,843 scaled by host speed 0.97x (group))<br>vs_redis: 0.65x Redis <= 1.15x | pass<br>pass |
| sift128_100k_noquant | vsim_qps_c8 | q/s | 310.7 | 11,681 | 7,221 | 12,003 | rel: >= 9,922 (15% under 11,672, recorded 12,003 scaled by host speed 0.97x (group))<br>vs_redis: 0.62x Redis <= 1.15x | pass<br>pass |
| sift128_10k | bytes_per_vector | B | 632.3 | 703.2 | 884.1 | 701.9 | rel: <= 737.0 (5% over 701.9) | pass |
| sift128_10k | graph_ready_s | s | 0.0001 | 0.103 | 0.0002 | 0.153 | info | info |
| sift128_10k | recall_at_10 | ratio | 1 | 0.982 | 0.982 | 0.982 | rel: >= 0.962 (2% under 0.982)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| sift128_10k | vadd_per_s | VADD/s | 151,751 | 35,224 | 8,310 | 29,779 | rel: >= 26,130 (10% under 29,033, recorded 29,779 scaled by host speed 0.97x (group)) | pass |
| sift128_10k | vsim_p50_ms_c1 | ms | 0.627 | 0.212 | 0.315 | 0.238 | info | info |
| sift128_10k | vsim_p50_ms_c50 | ms | 7.9 | 1.99 | 4.49 | 2.17 | info | info |
| sift128_10k | vsim_p50_ms_c8 | ms | 1.24 | 0.37 | 0.774 | 0.395 | info | info |
| sift128_10k | vsim_p99_ms_c1 | ms | 0.736 | 0.281 | 0.469 | 0.303 | info | info |
| sift128_10k | vsim_p99_ms_c50 | ms | 8.5 | 2.57 | 7.9 | 2.73 | info | info |
| sift128_10k | vsim_p99_ms_c8 | ms | 2.83 | 0.686 | 1.32 | 0.732 | info | info |
| sift128_10k | vsim_qps_c1 | q/s | 1,539 | 4,650 | 3,035 | 4,166 | rel: >= 3,453 (15% under 4,062, recorded 4,166 scaled by host speed 0.97x (group))<br>vs_redis: 0.65x Redis <= 1.2x | pass<br>pass |
| sift128_10k | vsim_qps_c50 | q/s | 6,616 | 24,960 | 10,789 | 22,907 | rel: >= 18,983 (15% under 22,333, recorded 22,907 scaled by host speed 0.97x (group))<br>vs_redis: 0.43x Redis <= 1.15x | pass<br>pass |
| sift128_10k | vsim_qps_c8 | q/s | 5,957 | 20,097 | 9,979 | 18,742 | rel: >= 15,532 (15% under 18,272, recorded 18,742 scaled by host speed 0.97x (group))<br>vs_redis: 0.50x Redis <= 1.15x | pass<br>pass |
| sift128_1m | bytes_per_vector | B | 665.1 | 754.6 | 885.3 | 754.3 | rel: <= 792.0 (5% over 754.3) | pass |
| sift128_1m | graph_ready_s | s | 0.0001 | 0.0131 | 0.0002 | 0.0137 | info | info |
| sift128_1m | recall_at_10 | ratio | 0.999 | 0.958 | 0.952 | 0.957 | rel: >= 0.938 (2% under 0.957)<br>vs_redis: 0.99x Redis <= 1.0101x | pass<br>pass |
| sift128_1m | vadd_per_s | VADD/s | 286,380 | 13,855 | 2,162 | 12,658 | rel: >= 11,392 (10% under 12,658, host speed 1.00x (group)) | pass |
| sift128_1m | vsim_p50_ms_c1 | ms | 141.6 | 0.389 | 0.531 | 0.393 | info | info |
| sift128_1m | vsim_p50_ms_c50 | ms | 1,977 | 3.81 | 6.56 | 4.09 | info | info |
| sift128_1m | vsim_p50_ms_c8 | ms | 309.1 | 0.659 | 1.1 | 0.72 | info | info |
| sift128_1m | vsim_p99_ms_c1 | ms | 148.5 | 0.509 | 0.688 | 0.462 | info | info |
| sift128_1m | vsim_p99_ms_c50 | ms | 4,831 | 4.49 | 11.69 | 4.79 | info | info |
| sift128_1m | vsim_p99_ms_c8 | ms | 329.4 | 1.16 | 2.2 | 1.25 | info | info |
| sift128_1m | vsim_qps_c1 | q/s | 7.04 | 2,524 | 1,875 | 2,565 | rel: >= 2,180 (15% under 2,565, host speed 1.00x (group))<br>vs_redis: 0.74x Redis <= 1.2x | pass<br>pass |
| sift128_1m | vsim_qps_c50 | q/s | 25.55 | 13,362 | 7,445 | 12,248 | rel: >= 10,411 (15% under 12,248, host speed 1.00x (group))<br>vs_redis: 0.56x Redis <= 1.15x | pass<br>pass |
| sift128_1m | vsim_qps_c8 | q/s | 25.91 | 11,259 | 6,672 | 10,387 | rel: >= 8,829 (15% under 10,387, host speed 1.00x (group))<br>vs_redis: 0.59x Redis <= 1.15x | pass<br>pass |

## 46-values-near-slab-limits

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| near-2k | cpu_step_2016_2028 | x | 1.02 | 1.03 | 1 | 1.01 | info | info |
| near-2k | cpu_us_1900 | us | 2.04 | 1.97 | 1.86 | 1.77 | info | info |
| near-2k | cpu_us_2000 | us | 2.07 | 2.08 | 1.86 | 1.79 | info | info |
| near-2k | cpu_us_2016 | us | 2.03 | 2.04 | 1.96 | 1.79 | info | info |
| near-2k | cpu_us_2028 | us | 2.08 | 2.08 | 1.96 | 1.81 | info | info |
| near-2k | cpu_us_2100 | us | 2.13 | 2.13 | 2.09 | 1.83 | info | info |
| near-2k | cpu_us_2200 | us | 2.18 | 2.12 | 2.1 | 1.94 | info | info |
| near-2k | rss_b_1900 | B | 2,039 | 2,044 | 2,192 | 2,035 | info | info |
| near-2k | rss_b_2000 | B | 2,101 | 2,098 | 2,189 | 2,106 | info | info |
| near-2k | rss_b_2016 | B | 2,101 | 2,107 | 2,192 | 2,105 | info | info |
| near-2k | rss_b_2028 | B | 2,164 | 2,152 | 2,192 | 2,152 | info | info |
| near-2k | rss_b_2100 | B | 2,237 | 2,203 | 2,658 | 2,201 | rel: <= 2,267 (3% over 2,201) | pass |
| near-2k | rss_b_2200 | B | 2,318 | 2,295 | 2,657 | 2,297 | info | info |
| near-2k | set_kops_1900 | kops | 1,708 | 1,752 | 537.6 | 1,868 | info | info |
| near-2k | set_kops_2000 | kops | 1,665 | 1,658 | 538.1 | 1,786 | info | info |
| near-2k | set_kops_2016 | kops | 1,672 | 1,691 | 510.7 | 1,763 | info | info |
| near-2k | set_kops_2028 | kops | 1,646 | 1,670 | 510.4 | 1,770 | info | info |
| near-2k | set_kops_2100 | kops | 1,627 | 1,647 | 479.1 | 1,788 | info | info |
| near-2k | set_kops_2200 | kops | 1,517 | 1,538 | 476.4 | 1,629 | info | info |
| near-2k | step_2016_2028 | x | 0.988 | 0.991 | 0.996 | 1.01 | bound: >= 0.97 | pass |
| near-2k | used_b_1900 | B | 1,967 | 1,967 | 2,106 | 1,967 | info | info |
| near-2k | used_b_2000 | B | 2,063 | 2,063 | 2,106 | 2,063 | info | info |
| near-2k | used_b_2016 | B | 2,063 | 2,063 | 2,106 | 2,063 | info | info |
| near-2k | used_b_2028 | B | 2,127 | 2,111 | 2,106 | 2,111 | info | info |
| near-2k | used_b_2100 | B | 2,191 | 2,159 | 2,618 | 2,159 | info | info |
| near-2k | used_b_2200 | B | 2,255 | 2,255 | 2,618 | 2,255 | info | info |
| near-2k | worst_overhead_pct | % | 2.84 | 2.8 | 18.79 | 2.46 | bound: <= 3 | pass |
| near-4k | cpu_step_4048_4056 | x | 1.09 | 1.09 | 1.03 | 1.08 | info | info |
| near-4k | cpu_step_4064_4072 | x | 1.11 | 1.06 | 1 | 1.06 | info | info |
| near-4k | cpu_step_4088_4100 | x | 1.06 | 1.04 | 1.05 | 1.02 | info | info |
| near-4k | cpu_us_3500 | us | 3.03 | 3.16 | 3.04 | 2.58 | info | info |
| near-4k | cpu_us_3600 | us | 3.22 | 3.29 | 2.96 | 2.67 | info | info |
| near-4k | cpu_us_3700 | us | 3.28 | 3.3 | 2.92 | 2.67 | info | info |
| near-4k | cpu_us_3800 | us | 3.31 | 3.37 | 2.88 | 2.68 | info | info |
| near-4k | cpu_us_3900 | us | 3.28 | 3.4 | 2.99 | 2.74 | info | info |
| near-4k | cpu_us_4000 | us | 3.28 | 3.54 | 2.98 | 2.76 | info | info |
| near-4k | cpu_us_4048 | us | 3.18 | 3.33 | 3.03 | 2.65 | info | info |
| near-4k | cpu_us_4056 | us | 3.46 | 3.65 | 3.13 | 2.87 | info | info |
| near-4k | cpu_us_4064 | us | 3.42 | 3.49 | 3.32 | 2.84 | info | info |
| near-4k | cpu_us_4072 | us | 3.81 | 3.79 | 3.33 | 2.98 | info | info |
| near-4k | cpu_us_4088 | us | 3.81 | 3.79 | 3.29 | 2.93 | info | info |
| near-4k | cpu_us_4100 | us | 4.06 | 3.98 | 3.47 | 2.99 | info | info |
| near-4k | cpu_us_4200 | us | 4.05 | 3.96 | 3.55 | 3.05 | info | info |
| near-4k | cpu_us_4300 | us | 4.09 | 4.02 | 3.38 | 3.08 | info | info |
| near-4k | cpu_us_4400 | us | 4.19 | 3.98 | 2.9 | 3.07 | info | info |
| near-4k | cpu_us_4500 | us | 4.11 | 3.98 | 2.65 | 3.12 | info | info |
| near-4k | rss_b_3500 | B | 3,691 | 3,586 | 3,681 | 3,589 | info | info |
| near-4k | rss_b_3600 | B | 3,900 | 3,752 | 4,299 | 3,749 | info | info |
| near-4k | rss_b_3700 | B | 3,901 | 3,826 | 4,299 | 3,832 | info | info |
| near-4k | rss_b_3800 | B | 3,898 | 3,913 | 4,301 | 3,915 | info | info |
| near-4k | rss_b_3900 | B | 4,141 | 4,004 | 4,299 | 4,003 | info | info |
| near-4k | rss_b_4000 | B | 4,144 | 4,091 | 4,299 | 4,094 | info | info |
| near-4k | rss_b_4048 | B | 4,140 | 4,144 | 4,299 | 4,140 | info | info |
| near-4k | rss_b_4056 | B | 4,147 | 4,138 | 4,301 | 4,139 | info | info |
| near-4k | rss_b_4064 | B | 4,145 | 4,141 | 4,300 | 4,142 | info | info |
| near-4k | rss_b_4072 | B | 4,189 | 4,188 | 4,299 | 4,190 | info | info |
| near-4k | rss_b_4088 | B | 4,191 | 4,186 | 4,300 | 4,184 | info | info |
| near-4k | rss_b_4100 | B | 4,212 | 4,287 | 5,233 | 4,287 | info | info |
| near-4k | rss_b_4200 | B | 4,306 | 4,388 | 5,232 | 4,393 | info | info |
| near-4k | rss_b_4300 | B | 4,402 | 4,484 | 5,234 | 4,484 | rel: <= 4,618 (3% over 4,484) | pass |
| near-4k | rss_b_4400 | B | 4,499 | 4,575 | 5,232 | 4,573 | info | info |
| near-4k | rss_b_4500 | B | 4,610 | 4,689 | 5,233 | 4,695 | info | info |
| near-4k | set_kops_3500 | kops | 1,153 | 1,134 | 328.0 | 1,269 | info | info |
| near-4k | set_kops_3600 | kops | 1,091 | 1,066 | 339.3 | 1,178 | info | info |
| near-4k | set_kops_3700 | kops | 1,084 | 1,093 | 342.3 | 1,169 | info | info |
| near-4k | set_kops_3800 | kops | 1,092 | 1,085 | 347.1 | 1,172 | info | info |
| near-4k | set_kops_3900 | kops | 1,087 | 1,070 | 334.7 | 1,171 | info | info |
| near-4k | set_kops_4000 | kops | 1,070 | 1,033 | 335.3 | 1,165 | info | info |
| near-4k | set_kops_4048 | kops | 1,082 | 1,078 | 328.8 | 1,173 | info | info |
| near-4k | set_kops_4056 | kops | 1,007 | 991.7 | 320.7 | 1,098 | info | info |
| near-4k | set_kops_4064 | kops | 999.8 | 999.1 | 301.9 | 1,091 | info | info |
| near-4k | set_kops_4072 | kops | 965.8 | 964.6 | 300.4 | 1,087 | info | info |
| near-4k | set_kops_4088 | kops | 965.8 | 964.2 | 304.1 | 1,075 | info | info |
| near-4k | set_kops_4100 | kops | 917.1 | 934.8 | 287.8 | 1,074 | info | info |
| near-4k | set_kops_4200 | kops | 925.1 | 923.9 | 281.6 | 1,085 | info | info |
| near-4k | set_kops_4300 | kops | 916.8 | 915.2 | 295.5 | 1,067 | info | info |
| near-4k | set_kops_4400 | kops | 899.4 | 936.9 | 345.1 | 1,074 | info | info |
| near-4k | set_kops_4500 | kops | 870.2 | 905.4 | 377.0 | 1,051 | info | info |
| near-4k | step_4048_4056 | x | 0.929 | 0.922 | 0.975 | 0.935 | info | info |
| near-4k | step_4064_4072 | x | 0.966 | 0.969 | 0.994 | 1 | rel: >= 0.97 (3% under 1) | **FAIL** |
| near-4k | step_4088_4100 | x | 0.964 | 0.975 | 0.945 | 0.988 | bound: >= 0.97 | pass |
| near-4k | used_b_3500 | B | 3,596 | 3,548 | 3,640 | 3,548 | info | info |
| near-4k | used_b_3600 | B | 3,660 | 3,708 | 4,152 | 3,708 | info | info |
| near-4k | used_b_3700 | B | 3,788 | 3,788 | 4,152 | 3,788 | info | info |
| near-4k | used_b_3800 | B | 3,852 | 3,868 | 4,152 | 3,868 | info | info |
| near-4k | used_b_3900 | B | 3,980 | 3,964 | 4,152 | 3,964 | info | info |
| near-4k | used_b_4000 | B | 4,044 | 4,060 | 4,152 | 4,060 | info | info |
| near-4k | used_b_4048 | B | 4,108 | 4,108 | 4,152 | 4,108 | info | info |
| near-4k | used_b_4056 | B | 4,108 | 4,108 | 4,152 | 4,108 | info | info |
| near-4k | used_b_4064 | B | 4,108 | 4,108 | 4,152 | 4,108 | info | info |
| near-4k | used_b_4072 | B | 4,156 | 4,156 | 4,152 | 4,156 | info | info |
| near-4k | used_b_4088 | B | 4,156 | 4,156 | 4,152 | 4,156 | info | info |
| near-4k | used_b_4100 | B | 4,168 | 4,252 | 5,176 | 4,252 | info | info |
| near-4k | used_b_4200 | B | 4,268 | 4,348 | 5,176 | 4,348 | info | info |
| near-4k | used_b_4300 | B | 4,368 | 4,444 | 5,176 | 4,444 | info | info |
| near-4k | used_b_4400 | B | 4,468 | 4,540 | 5,176 | 4,540 | info | info |
| near-4k | used_b_4500 | B | 4,568 | 4,652 | 5,176 | 4,652 | info | info |
| near-4k | worst_overhead_pct | % | 6.09 | 2.67 | 23.22 | 2.74 | bound: <= 3 | pass |
| near-max | cpu_step_26192_26208 | x | 0.972 | 1.03 | 1.01 | 0.973 | info | info |
| near-max | cpu_us_24000 | us | 21.67 | 20.77 | 9.43 | 18.89 | info | info |
| near-max | cpu_us_25000 | us | 17.11 | 15.65 | 9.77 | 13.92 | info | info |
| near-max | cpu_us_26000 | us | 17.43 | 16.75 | 9.89 | 14.86 | info | info |
| near-max | cpu_us_26192 | us | 17.06 | 15.51 | 9.84 | 14.51 | info | info |
| near-max | cpu_us_26208 | us | 16.58 | 15.94 | 9.99 | 14.08 | info | info |
| near-max | cpu_us_27000 | us | 16.90 | 15.77 | 10.09 | 14.39 | info | info |
| near-max | cpu_us_28000 | us | 16.85 | 15.84 | 11.94 | 14.18 | info | info |
| near-max | rss_b_24000 | B | 24,160 | 24,545 | 24,869 | 24,555 | info | info |
| near-max | rss_b_25000 | B | 25,179 | 25,762 | 28,985 | 25,761 | rel: <= 26,534 (3% over 25,761) | pass |
| near-max | rss_b_26000 | B | 26,163 | 26,409 | 28,985 | 26,390 | info | info |
| near-max | rss_b_26192 | B | 26,355 | 26,390 | 28,984 | 26,411 | info | info |
| near-max | rss_b_26208 | B | 26,376 | 26,407 | 28,985 | 26,400 | info | info |
| near-max | rss_b_27000 | B | 27,188 | 27,185 | 28,989 | 27,191 | info | info |
| near-max | rss_b_28000 | B | 28,175 | 28,194 | 28,984 | 28,197 | info | info |
| near-max | set_kops_24000 | kops | 183.7 | 191.3 | 105.9 | 210.1 | info | info |
| near-max | set_kops_25000 | kops | 231.3 | 252.8 | 102.2 | 282.3 | info | info |
| near-max | set_kops_26000 | kops | 227.6 | 235.9 | 101.3 | 261.3 | info | info |
| near-max | set_kops_26192 | kops | 232.2 | 254.8 | 101.7 | 270.8 | info | info |
| near-max | set_kops_26208 | kops | 238.4 | 247.5 | 99.94 | 279.9 | info | info |
| near-max | set_kops_27000 | kops | 234.2 | 250.5 | 99.22 | 273.9 | info | info |
| near-max | set_kops_28000 | kops | 231.3 | 246.7 | 83.66 | 272.1 | info | info |
| near-max | step_26192_26208 | x | 1.03 | 0.968 | 0.986 | 1.03 | bound: >= 0.97 | **FAIL** |
| near-max | used_b_24000 | B | 24,075 | 24,451 | 24,632 | 24,451 | info | info |
| near-max | used_b_25000 | B | 25,075 | 25,635 | 28,728 | 25,635 | info | info |
| near-max | used_b_26000 | B | 26,075 | 26,275 | 28,728 | 26,275 | info | info |
| near-max | used_b_26192 | B | 26,267 | 26,275 | 28,728 | 26,275 | info | info |
| near-max | used_b_26208 | B | 26,283 | 26,291 | 28,728 | 26,283 | info | info |
| near-max | used_b_27000 | B | 27,075 | 27,083 | 28,728 | 27,075 | info | info |
| near-max | used_b_28000 | B | 28,075 | 28,083 | 28,728 | 28,075 | info | info |
| near-max | worst_overhead_pct | % | 0.104 | 2.31 | 12.46 | 2.28 | bound: <= 3 | pass |

## 47-bgsave-collections

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| hash | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| hash | bgsave_s | s | 4.85 | 4.43 | 3.49 | 4.69 | info | info |
| hash | cgroup_growth_mib | MiB | 1,311 | 654.2 | 505.5 | 656.7 | info | info |
| hash | dirty_peak_mib | MiB | 641.9 | 625.1 | 4.55 | 628.1 | info | info |
| hash | dump_mib | MiB | 641.2 | 641.2 | 549.6 | 641.2 | info | info |
| hash | growth_mib | MiB | 641.6 | 2.64 | 485.8 | 2.5 | bound: <= 128.0<br>rel: <= 18.50 (25% over 2.5, +16) | pass<br>pass |
| hash | idle_mib | MiB | 2,223 | 958.5 | 861.0 | 959.0 | rel: <= 1,007 (5% over 959.0) | pass |
| hash | peak_mib | MiB | 2,865 | 961.1 | 1,347 | 961.5 | info | info |
| hash | peak_x_idle | x | 1.29 | 1 | 1.56 | 1 | rel: <= 1.05 (5% over 1) | pass |
| hash | worst_write_ms | ms | 435.6 | 398.2 | 17.58 | 511.1 | rel: <= 766.7 (50% over 511.1, +10)<br>vs_v1_2_2: 0.91x v1.2.2 <= 1.3x | pass<br>pass |
| hash | writes | commands | 488,760 | 455,120 | 361,800 | 495,000 | info | info |
| zset | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| zset | bgsave_s | s | 3.75 | 3.23 | 2.95 | 3.28 | info | info |
| zset | cgroup_growth_mib | MiB | 940.8 | 443.0 | 352.2 | 468.3 | info | info |
| zset | dirty_peak_mib | MiB | 394.4 | 410.1 | 3.77 | 434.2 | info | info |
| zset | dump_mib | MiB | 458.1 | 458.1 | 412.2 | 458.1 | info | info |
| zset | growth_mib | MiB | 460.1 | 13.81 | 332.1 | 11.74 | bound: <= 128.0<br>rel: <= 27.74 (25% over 11.74, +16) | pass<br>pass |
| zset | idle_mib | MiB | 2,004 | 1,157 | 1,235 | 1,426 | rel: <= 1,498 (5% over 1,426) | pass |
| zset | peak_mib | MiB | 2,464 | 1,170 | 1,567 | 1,438 | info | info |
| zset | peak_x_idle | x | 1.23 | 1.01 | 1.27 | 1.01 | rel: <= 1.06 (5% over 1.01) | pass |
| zset | worst_write_ms | ms | 380.6 | 181.3 | 25.89 | 357.6 | rel: <= 536.4 (50% over 357.6, +10)<br>vs_v1_2_2: 0.48x v1.2.2 <= 1.3x | pass<br>pass |
| zset | writes | commands | 226,640 | 361,920 | 321,360 | 330,960 | info | info |

## 49-request-response

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio4 | c16_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio4 | c16_ops_per_s | ops/s | 116,840 | 116,760 | 112,304 | 117,094 | info | info |
| tokio4 | c16_p50_us | us | 132.0 | 132.0 | 138.0 | 131.0 | info | info |
| tokio4 | c16_p99_us | us | 160.0 | 160.0 | 171.0 | 160.0 | info | info |
| tokio4 | c16_server_cpus | cpus | 1.69 | 1.7 | 2.18 | 1.72 | info | info |
| tokio4 | c1_client_cpus | cpus | 0.673 | 0.674 | 0.452 | 0.685 | info | info |
| tokio4 | c1_ops_per_s | ops/s | 22,039 | 21,868 | 14,541 | 22,412 | info | info |
| tokio4 | c1_p50_us | us | 42.00 | 42.00 | 64.00 | 41.00 | info | info |
| tokio4 | c1_p99_us | us | 57.00 | 55.00 | 87.00 | 52.00 | info | info |
| tokio4 | c1_server_cpus | cpus | 0.3 | 0.301 | 0.444 | 0.301 | info | info |
| tokio4 | c48_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio4 | c48_ops_per_s | ops/s | 129,320 | 128,868 | 125,995 | 129,316 | vs_redis: 0.98x Redis <= 1.03x<br>rel: >= 116,385 (10% under 129,316, host speed 1.00x (host)) | pass<br>pass |
| tokio4 | c48_p50_us | us | 367.0 | 368.0 | 374.0 | 366.0 | info | info |
| tokio4 | c48_p99_us | us | 401.0 | 401.0 | 440.0 | 403.0 | info | info |
| tokio4 | c48_server_cpus | cpus | 1.86 | 1.87 | 2.33 | 1.89 | info | info |
| tokio4 | c4_client_cpus | cpus | 2.78 | 2.78 | 2.13 | 2.78 | info | info |
| tokio4 | c4_ops_per_s | ops/s | 60,476 | 60,380 | 46,602 | 61,406 | info | info |
| tokio4 | c4_p50_us | us | 59.00 | 59.00 | 81.00 | 58.00 | info | info |
| tokio4 | c4_p99_us | us | 90.00 | 90.00 | 104.0 | 88.00 | info | info |
| tokio4 | c4_server_cpus | cpus | 1.1 | 1.1 | 1.39 | 1.1 | info | info |
| tokio4 | c500_client_cpus | cpus | 4.01 | 4.01 | 4.01 | 4.01 | info | info |
| tokio4 | c500_ops_per_s | ops/s | 138,318 | 138,438 | 137,500 | 139,375 | vs_redis: 0.99x Redis <= 1.08x<br>rel: >= 125,438 (10% under 139,375, host speed 1.00x (host)) | pass<br>pass |
| tokio4 | c500_p50_us | us | 3,611 | 3,622 | 3,641 | 3,596 | info | info |
| tokio4 | c500_p99_us | us | 4,062 | 4,103 | 4,139 | 4,062 | info | info |
| tokio4 | c500_server_cpus | cpus | 2 | 2.04 | 2.36 | 2.05 | info | info |
| tokio8 | c16_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio8 | c16_ops_per_s | ops/s | 117,311 | 116,945 | 112,520 | 116,854 | info | info |
| tokio8 | c16_p50_us | us | 131.0 | 131.0 | 137.0 | 131.0 | info | info |
| tokio8 | c16_p99_us | us | 159.0 | 160.0 | 171.0 | 161.0 | info | info |
| tokio8 | c16_server_cpus | cpus | 1.7 | 1.71 | 2.19 | 1.71 | info | info |
| tokio8 | c1_client_cpus | cpus | 0.672 | 0.672 | 0.438 | 0.687 | info | info |
| tokio8 | c1_ops_per_s | ops/s | 22,024 | 22,069 | 14,128 | 22,245 | info | info |
| tokio8 | c1_p50_us | us | 42.00 | 42.00 | 66.00 | 41.00 | info | info |
| tokio8 | c1_p99_us | us | 56.00 | 55.00 | 90.00 | 57.00 | info | info |
| tokio8 | c1_server_cpus | cpus | 0.302 | 0.301 | 0.471 | 0.301 | info | info |
| tokio8 | c48_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio8 | c48_ops_per_s | ops/s | 129,914 | 129,596 | 125,780 | 129,704 | vs_redis: 0.97x Redis <= 1.03x<br>rel: >= 116,733 (10% under 129,704, host speed 1.00x (host)) | pass<br>pass |
| tokio8 | c48_p50_us | us | 365.0 | 366.0 | 374.0 | 365.0 | info | info |
| tokio8 | c48_p99_us | us | 399.0 | 401.0 | 441.0 | 401.0 | info | info |
| tokio8 | c48_server_cpus | cpus | 1.89 | 1.9 | 2.34 | 1.91 | info | info |
| tokio8 | c4_client_cpus | cpus | 2.77 | 2.77 | 2.11 | 2.79 | info | info |
| tokio8 | c4_ops_per_s | ops/s | 60,565 | 60,410 | 46,329 | 61,039 | info | info |
| tokio8 | c4_p50_us | us | 59.00 | 59.00 | 81.00 | 59.00 | info | info |
| tokio8 | c4_p99_us | us | 89.00 | 90.00 | 107.0 | 89.00 | info | info |
| tokio8 | c4_server_cpus | cpus | 1.1 | 1.11 | 1.4 | 1.1 | info | info |
| tokio8 | c500_client_cpus | cpus | 4.02 | 4.01 | 4.01 | 4.01 | info | info |
| tokio8 | c500_ops_per_s | ops/s | 138,718 | 138,686 | 137,661 | 139,694 | vs_redis: 0.99x Redis <= 1.08x<br>rel: >= 125,724 (10% under 139,694, host speed 1.00x (host)) | pass<br>pass |
| tokio8 | c500_p50_us | us | 3,581 | 3,611 | 3,626 | 3,564 | info | info |
| tokio8 | c500_p99_us | us | 3,989 | 4,071 | 4,103 | 3,988 | info | info |
| tokio8 | c500_server_cpus | cpus | 1.8 | 1.85 | 2.37 | 1.76 | info | info |
| uring4 | c16_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| uring4 | c16_ops_per_s | ops/s | 108,925 | 112,131 | 111,661 | 110,606 | info | info |
| uring4 | c16_p50_us | us | 142.0 | 138.0 | 138.0 | 140.0 | info | info |
| uring4 | c16_p99_us | us | 168.0 | 164.0 | 172.0 | 166.0 | info | info |
| uring4 | c16_server_cpus | cpus | 1.52 | 1.48 | 2.2 | 1.5 | info | info |
| uring4 | c1_client_cpus | cpus | 0.654 | 0.655 | 0.439 | 0.655 | info | info |
| uring4 | c1_ops_per_s | ops/s | 21,181 | 21,255 | 14,324 | 20,221 | info | info |
| uring4 | c1_p50_us | us | 44.00 | 43.00 | 64.00 | 46.00 | info | info |
| uring4 | c1_p99_us | us | 57.00 | 57.00 | 90.00 | 62.00 | info | info |
| uring4 | c1_server_cpus | cpus | 0.346 | 0.35 | 0.462 | 0.356 | info | info |
| uring4 | c48_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| uring4 | c48_ops_per_s | ops/s | 119,799 | 123,431 | 125,266 | 120,845 | vs_redis: 1.01x Redis <= 1.03x<br>vs_v1_2_2: 0.97x v1.2.2 <= 0.99x<br>rel: >= 111,413 (10% under 123,792, recorded 120,845 scaled by host speed 1.02x (group)) | pass<br>pass<br>pass |
| uring4 | c48_p50_us | us | 396.0 | 384.0 | 375.0 | 393.0 | info | info |
| uring4 | c48_p99_us | us | 434.0 | 425.0 | 442.0 | 433.0 | info | info |
| uring4 | c48_server_cpus | cpus | 1.71 | 1.69 | 2.33 | 1.71 | info | info |
| uring4 | c4_client_cpus | cpus | 2.89 | 2.92 | 2.11 | 2.86 | info | info |
| uring4 | c4_ops_per_s | ops/s | 59,182 | 59,660 | 48,244 | 57,595 | info | info |
| uring4 | c4_p50_us | us | 62.00 | 61.00 | 78.00 | 64.00 | info | info |
| uring4 | c4_p99_us | us | 82.00 | 81.00 | 103.0 | 83.00 | info | info |
| uring4 | c4_server_cpus | cpus | 0.955 | 1.01 | 1.45 | 1.07 | info | info |
| uring4 | c500_client_cpus | cpus | 4.01 | 4.01 | 4.01 | 4.02 | info | info |
| uring4 | c500_ops_per_s | ops/s | 128,125 | 131,976 | 137,031 | 124,811 | vs_redis: 1.04x Redis <= 1.08x<br>rel: >= 115,070 (10% under 127,855, recorded 124,811 scaled by host speed 1.02x (group)) | pass<br>pass |
| uring4 | c500_p50_us | us | 3,896 | 3,776 | 3,650 | 3,995 | info | info |
| uring4 | c500_p99_us | us | 4,338 | 4,136 | 4,127 | 4,483 | info | info |
| uring4 | c500_server_cpus | cpus | 1.87 | 1.85 | 2.35 | 1.94 | info | info |

## 50-keys-wildcard

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| uring4 | get_max_scan_ms | ms | 1000.0 | 6.64 | 180.7 | 6.08 | vs_v1_2_2: 0.01x v1.2.2 <= 0.25x<br>vs_redis: 0.04x Redis <= 0.25x | pass<br>pass |
| uring4 | get_ops_noscan | ops/s | 145,424 | 152,880 | 156,750 | 179,084 | info | info |
| uring4 | get_ops_scan | ops/s | 147,204 | 151,960 | 46,302 | 182,457 | rel: >= 163,782 (10% under 181,980, recorded 182,457 scaled by host speed 1.00x (group)) | **FAIL** |
| uring4 | get_p999_noscan_ms | ms | 3.69 | 4.58 | 3.54 | 3.12 | info | info |
| uring4 | get_p999_scan_ms | ms | 312.2 | 3.98 | 178.9 | 3.58 | vs_v1_2_2: 0.01x v1.2.2 <= 0.25x<br>vs_redis: 0.02x Redis <= 0.25x | pass<br>pass |
| uring4 | get_p99_scan_ms | ms | 2.56 | 3.47 | 177.3 | 2.97 | info | info |
| uring4 | keys_ms | ms | 192.0 | 19.55 | 169.0 | 17.64 | vs_v1_2_2: 0.10x v1.2.2 <= 0.2x<br>vs_redis: 0.12x Redis <= 0.2x | pass<br>pass |
| uring4 | keys_scan_ms | ms | 311.0 | 27.74 | 175.5 | 26.25 | info | info |

## 51-filtered-flat-knn

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| flat1536 | big_c64_lookups_per_s | q/s | 419.8 | 705.2 | - | 844.1 | vs_v1_2_2: 0.60x v1.2.2 <= 0.8x<br>vs_redis: vs_redis: Redis not measured this run<br>rel: >= 757.2 (10% under 841.3, recorded 844.1 scaled by host speed 1.00x (group)) | **FAIL** |
| flat1536 | big_c64_p99_ms | ms | 168.0 | 97.79 | - | 89.77 | info | info |
| flat1536 | big_c8_lookups_per_s | q/s | 415.0 | 707.3 | - | 834.2 | vs_v1_2_2: 0.59x v1.2.2 <= 0.8x<br>vs_redis: vs_redis: Redis not measured this run<br>rel: >= 748.3 (10% under 831.4, recorded 834.2 scaled by host speed 1.00x (group)) | **FAIL** |
| flat1536 | big_c8_p99_ms | ms | 30.19 | 18.25 | - | 15.39 | info | info |
| flat1536 | load_docs_per_s | docs/s | 45,260 | 46,044 | - | 47,266 | info | info |
| flat1536 | none_c8_lookups_per_s | q/s | 46.80 | 68.40 | - | 83.20 | info | info |
| flat1536 | none_c8_p99_ms | ms | 256.2 | 185.1 | - | 149.6 | info | info |
| flat1536 | small_c64_lookups_per_s | q/s | 22,982 | 29,239 | - | 29,616 | info | info |
| flat1536 | small_c64_p99_ms | ms | 3.36 | 2.72 | - | 2.69 | info | info |
| flat1536 | small_c8_lookups_per_s | q/s | 20,156 | 23,965 | - | 24,517 | info | info |
| flat1536 | small_c8_p99_ms | ms | 0.526 | 0.544 | - | 0.546 | info | info |
| flat1536 | used_memory_per_doc | B | 12,992 | 12,854 | - | 12,892 | rel: <= 13,537 (5% over 12,892) | pass |
| flat1536 | wrong_top5 | queries | 0 | 0 | - | 0 | bound: <= 0 | pass |

## 54-yii2-mutex

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| uring4 | eval_p50_us | us | 250.0 | 128.0 | 173.0 | 125.0 | vs_redis: 0.74x Redis <= 0.9x | pass |
| uring4 | eval_p99_us | us | 713.0 | 177.0 | 293.0 | 172.0 | vs_redis: 0.60x Redis <= 1.1x | pass |
| uring4 | ops_per_s | ops/s | 127,952 | 252,235 | 182,632 | 258,952 | vs_redis: 0.72x Redis <= 0.833333x<br>vs_v1_2_2: 0.51x v1.2.2 <= 0.625x<br>rel: >= 226,110 (10% under 251,233, recorded 258,952 scaled by host speed 0.97x (group)) | pass<br>pass<br>pass |
| uring4 | server_cpus | cpus | 3.32 | 4 | 2.85 | 4 | info | info |
| uring4 | set_p50_us | us | 181.0 | 123.0 | 170.0 | 119.0 | info | info |
| uring4 | set_p99_us | us | 769.0 | 169.0 | 288.0 | 164.0 | info | info |

## 56-burst-between-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | burst_cpu_us | us | 278.5 | 256.0 | 290.0 | 253.3 | info | info |
| tokio | burst_reads | reads | 13.00 | 2 | 3 | 2 | rel: <= 2.25 (0% over 2, +0.25)<br>vs_v1_2_2: 0.15x v1.2.2 <= 1.1x | pass<br>pass |
| tokio | slow_cpu_us | us | 99.35 | 109.7 | 95.33 | 120.4 | info | info |
| uring | burst_cpu_us | us | 246.9 | 240.4 | 293.0 | 252.5 | info | info |
| uring | burst_reads | reads | 2 | 2 | 3 | 2 | rel: <= 2.25 (0% over 2, +0.25)<br>vs_v1_2_2: 1.00x v1.2.2 <= 1.1x | pass<br>pass |
| uring | slow_cpu_us | us | 115.2 | 118.0 | 95.69 | 127.6 | info | info |

## Not run this time

`01-scan-match/default/dbsize`, `01-scan-match/default/hscan_match_c1000_calls`, `01-scan-match/default/hscan_match_c1000_distinct`, `01-scan-match/default/hscan_match_c1000_ms`, `01-scan-match/default/keys_schedule_ms`, `01-scan-match/default/keys_schedule_returned`, `01-scan-match/default/scan_all_c1000_calls`, `01-scan-match/default/scan_all_c1000_distinct`, `01-scan-match/default/scan_all_c1000_ms`, `01-scan-match/default/scan_infix_c1000_calls`, `01-scan-match/default/scan_infix_c1000_distinct`, `01-scan-match/default/scan_infix_c1000_ms`, `01-scan-match/default/scan_match_c10000_calls`, `01-scan-match/default/scan_match_c10000_distinct`, `01-scan-match/default/scan_match_c10000_ms`, `01-scan-match/default/scan_match_c1000_calls`, `01-scan-match/default/scan_match_c1000_distinct`, `01-scan-match/default/scan_match_c1000_ms`, `01-scan-match/default/sscan_match_c1000_calls`, `01-scan-match/default/sscan_match_c1000_distinct`, `01-scan-match/default/sscan_match_c1000_ms`, `01-scan-match/default/zscan_match_c1000_calls`, `01-scan-match/default/zscan_match_c1000_distinct`, `01-scan-match/default/zscan_match_c1000_ms`, `02-growth-ping/ex17m/dbsize`, `02-growth-ping/ex17m/load_s`, `02-growth-ping/ex17m/ping_max_ms`, `02-growth-ping/ex17m/ping_p99_ms`, `02-growth-ping/ex17m/pings`, `02-growth-ping/ex17m/pings_over_10ms`, `02-growth-ping/ex17m/rss_loaded_mib`, `02-growth-ping/ex17m/used_memory_mib`, `02-growth-ping/tokio/dbsize`, `02-growth-ping/tokio/load_s`, `02-growth-ping/tokio/ping_max_ms`, `02-growth-ping/tokio/ping_p99_ms`, `02-growth-ping/tokio/pings`, `02-growth-ping/tokio/pings_over_10ms`, `02-growth-ping/tokio/rss_loaded_mib`, `02-growth-ping/tokio/used_memory_mib`, `02-growth-ping/uring1/dbsize`, `02-growth-ping/uring1/load_s`, `02-growth-ping/uring1/ping_max_ms`, `02-growth-ping/uring1/ping_p99_ms`, `02-growth-ping/uring1/pings`, `02-growth-ping/uring1/pings_over_10ms`, `02-growth-ping/uring1/rss_loaded_mib`, `02-growth-ping/uring1/used_memory_mib`, `03-give-back/churn/delete_ms`, `03-give-back/churn/rss_after_15s_mib`, `03-give-back/churn/rss_after_1_5s_mib`, `03-give-back/churn/rss_after_5s_mib`, `03-give-back/churn/rss_loaded_mib`, `03-give-back/churn/rss_start_mib`, `03-give-back/churn/used_after_mib`, `03-give-back/churn/used_loaded_mib`, `03-give-back/hashdel/delete_ms`, `03-give-back/hashdel/rss_after_15s_mib`, `03-give-back/hashdel/rss_after_1_5s_mib`, `03-give-back/hashdel/rss_after_5s_mib`, `03-give-back/hashdel/rss_loaded_mib`, `03-give-back/hashdel/rss_start_mib`, `03-give-back/hashdel/used_after_mib`, `03-give-back/hashdel/used_loaded_mib`, `03-give-back/hdel/delete_ms`, `03-give-back/hdel/rss_after_15s_mib`, `03-give-back/hdel/rss_after_1_5s_mib`, `03-give-back/hdel/rss_after_5s_mib`, `03-give-back/hdel/rss_loaded_mib`, `03-give-back/hdel/rss_start_mib`, `03-give-back/hdel/used_after_mib`, `03-give-back/hdel/used_loaded_mib`, `05-stream-memory/one1m/one_field_bytes_per_entry`, `05-stream-memory/one1m/one_field_load_s`, `05-stream-memory/one1m/one_field_rss_mib`, `05-stream-memory/one1m/one_field_used_mib`, `05-stream-memory/shapes/shared5_bytes_per_entry`, `05-stream-memory/shapes/shared5_load_s`, `05-stream-memory/shapes/unique5_bytes_per_entry`, `05-stream-memory/shapes/unique5_load_s`, `05-stream-memory/shapes/val200_bytes_per_entry`, `05-stream-memory/shapes/val200_load_s`, `05-stream-memory/shapes/xadd5_rps`, `05-stream-memory/shapes/xrange5_count10_rps`, `05-stream-memory/shapes/xrange_one_id_rps`, `06-stream-consumers/pel/pending_bytes_per_entry`, `06-stream-consumers/pel/xadd_other_stream_max_ms`, `06-stream-consumers/pel/xadd_other_stream_rps`, `06-stream-consumers/pel/xadd_polled_stream_max_ms`, `06-stream-consumers/pel/xadd_polled_stream_rps`, `06-stream-consumers/pel/xinfo_consumers_ms`, `06-stream-consumers/pel/xinfo_polls`, `06-stream-consumers/pel/xpending_c50_ms`, `06-stream-consumers/pel/xpending_summary_ms`, `06-stream-consumers/pel/xreadgroup_c50_history_ms`, `07-save-ping/tokio1/ping_during_save_max_ms`, `07-save-ping/tokio1/ping_during_save_ms`, `07-save-ping/tokio1/save_ms`, `08-ft-info/ftinfo/ft_info_polls_per_s`, `08-ft-info/ftinfo/ft_info_text_ms`, `08-ft-info/ftinfo/ft_info_vec_ms`, `08-ft-info/ftinfo/hset_vec_doc_rps`, `08-ft-info/ftinfo/populate_s`, `08-ft-info/ftinfo/set_rps_beside_ft_info`, `08-ft-info/ftinfo/vec_doc_bytes`, `09-vector-sets/bin_768_50k/bytes_per_vector`, `09-vector-sets/bin_768_50k/recall_at_10`, `09-vector-sets/bin_768_50k/vadd_per_s`, `09-vector-sets/bin_768_50k/vsim_qps`, `09-vector-sets/f32_768_10k/recall_at_10`, `09-vector-sets/f32_768_10k/vadd_per_s`, `09-vector-sets/f32_768_10k/vsim_p50_ms`, `09-vector-sets/f32_768_10k/vsim_qps`, `09-vector-sets/q8_768_10k/recall_at_10`, `09-vector-sets/q8_768_10k/vadd_per_s`, `09-vector-sets/q8_768_10k/vsim_p50_ms`, `09-vector-sets/q8_768_10k/vsim_qps`, `09-vector-sets/q8_768_50k/bytes_per_vector`, `09-vector-sets/q8_768_50k/recall_at_10`, `09-vector-sets/q8_768_50k/vadd_per_s`, `09-vector-sets/q8_768_50k/vsim_qps`, `10-redisvl/redisvl/checks_failed`, `10-redisvl/redisvl/checks_passed`, `10-redisvl/redisvl/lua_commands_sent`, `11-migrate-conns/migrate/keys_left_on_source`, `11-migrate-conns/migrate/keys_on_target`, `11-migrate-conns/migrate/migrate_ms`, `11-migrate-conns/migrate/target_connections`, `12-search-fanout/cluster3/peer_connections_max`, `12-search-fanout/cluster3/peer_kept_clients_max`, `12-search-fanout/cluster3/searches_per_s`, `12-search-fanout/cluster3/searches_wrong_count`, `13-cluster-reshard/reshard1000/cluster_check_failed`, `13-cluster-reshard/reshard1000/keys_after`, `13-cluster-reshard/reshard1000/keys_moved`, `13-cluster-reshard/reshard1000/load_s`, `13-cluster-reshard/reshard1000/reshard_s`, `14-sinter-big-small/default/1m_big_card`, `14-sinter-big-small/default/1m_sdiff_small_big_ms`, `14-sinter-big-small/default/1m_sdiff_small_big_reply`, `14-sinter-big-small/default/1m_sdiffstore_big_small_ms`, `14-sinter-big-small/default/1m_sdiffstore_big_small_reply`, `14-sinter-big-small/default/1m_sinter_big_small_ms`, `14-sinter-big-small/default/1m_sinter_big_small_reply`, `14-sinter-big-small/default/1m_sinter_small_big_ms`, `14-sinter-big-small/default/1m_sinter_small_big_reply`, `14-sinter-big-small/default/1m_sintercard_limit_ms`, `14-sinter-big-small/default/1m_sintercard_limit_reply`, `14-sinter-big-small/default/1m_sintercard_ms`, `14-sinter-big-small/default/1m_sintercard_reply`, `14-sinter-big-small/default/1m_sinterstore_ms`, `14-sinter-big-small/default/1m_sinterstore_reply`, `14-sinter-big-small/default/5m_big_card`, `14-sinter-big-small/default/5m_sdiff_small_big_ms`, `14-sinter-big-small/default/5m_sdiff_small_big_reply`, `14-sinter-big-small/default/5m_sdiffstore_big_small_ms`, `14-sinter-big-small/default/5m_sdiffstore_big_small_reply`, `14-sinter-big-small/default/5m_sinter_big_small_ms`, `14-sinter-big-small/default/5m_sinter_big_small_reply`, `14-sinter-big-small/default/5m_sinter_small_big_ms`, `14-sinter-big-small/default/5m_sinter_small_big_reply`, `14-sinter-big-small/default/5m_sintercard_limit_ms`, `14-sinter-big-small/default/5m_sintercard_limit_reply`, `14-sinter-big-small/default/5m_sintercard_ms`, `14-sinter-big-small/default/5m_sintercard_reply`, `14-sinter-big-small/default/5m_sinterstore_ms`, `14-sinter-big-small/default/5m_sinterstore_reply`, `14-sinter-big-small/n20m/20m_big_card`, `14-sinter-big-small/n20m/20m_sdiff_small_big_ms`, `14-sinter-big-small/n20m/20m_sdiff_small_big_reply`, `14-sinter-big-small/n20m/20m_sdiffstore_big_small_ms`, `14-sinter-big-small/n20m/20m_sdiffstore_big_small_reply`, `14-sinter-big-small/n20m/20m_sinter_big_small_ms`, `14-sinter-big-small/n20m/20m_sinter_big_small_reply`, `14-sinter-big-small/n20m/20m_sinter_small_big_ms`, `14-sinter-big-small/n20m/20m_sinter_small_big_reply`, `14-sinter-big-small/n20m/20m_sintercard_limit_ms`, `14-sinter-big-small/n20m/20m_sintercard_limit_reply`, `14-sinter-big-small/n20m/20m_sintercard_ms`, `14-sinter-big-small/n20m/20m_sintercard_reply`, `14-sinter-big-small/n20m/20m_sinterstore_ms`, `14-sinter-big-small/n20m/20m_sinterstore_reply`, `14-sinter-big-small/sunion/sunion_ms`, `14-sinter-big-small/sunion/sunion_reply`, `14-sinter-big-small/sunion/sunion_worst_sadd_ms`, `15-brpop-many-keys/c1000/blocked_after`, `15-brpop-many-keys/c1000/jobs_per_s`, `15-brpop-many-keys/c1000/lost`, `15-brpop-many-keys/c1000/ping_max_ms`, `15-brpop-many-keys/c1000/ping_p99_ms`, `15-brpop-many-keys/c1000x1/blocked_after`, `15-brpop-many-keys/c1000x1/jobs_per_s`, `15-brpop-many-keys/c1000x1/lost`, `15-brpop-many-keys/c1000x1/ping_max_ms`, `15-brpop-many-keys/c1000x1/ping_p99_ms`, `15-brpop-many-keys/c4000/blocked_after`, `15-brpop-many-keys/c4000/jobs_per_s`, `15-brpop-many-keys/c4000/lost`, `15-brpop-many-keys/c4000/ping_max_ms`, `15-brpop-many-keys/c4000/ping_p99_ms`, `16-random-sample/n100/bad_replies`, `16-random-sample/n100/hlen`, `16-random-sample/n100/hrandfield_10_us`, `16-random-sample/n100/hrandfield_10_wv_us`, `16-random-sample/n100/hrandfield_1_us`, `16-random-sample/n100/hrandfield_m10_us`, `16-random-sample/n100/hrandfield_m1_us`, `16-random-sample/n100/hrandfield_none_us`, `16-random-sample/n100/zcard`, `16-random-sample/n100/zrandmember_10_us`, `16-random-sample/n100/zrandmember_10_ws_us`, `16-random-sample/n100/zrandmember_1_us`, `16-random-sample/n100/zrandmember_m10_us`, `16-random-sample/n100/zrandmember_m1_us`, `16-random-sample/n100/zrandmember_none_us`, `16-random-sample/n10k/bad_replies`, `16-random-sample/n10k/hlen`, `16-random-sample/n10k/hrandfield_10_us`, `16-random-sample/n10k/hrandfield_10_wv_us`, `16-random-sample/n10k/hrandfield_1_us`, `16-random-sample/n10k/hrandfield_m10_us`, `16-random-sample/n10k/hrandfield_m1_us`, `16-random-sample/n10k/hrandfield_none_us`, `16-random-sample/n10k/zcard`, `16-random-sample/n10k/zrandmember_10_us`, `16-random-sample/n10k/zrandmember_10_ws_us`, `16-random-sample/n10k/zrandmember_1_us`, `16-random-sample/n10k/zrandmember_m10_us`, `16-random-sample/n10k/zrandmember_m1_us`, `16-random-sample/n10k/zrandmember_none_us`, `16-random-sample/n1m/bad_replies`, `16-random-sample/n1m/hlen`, `16-random-sample/n1m/hrandfield_10_us`, `16-random-sample/n1m/hrandfield_10_wv_us`, `16-random-sample/n1m/hrandfield_1_us`, `16-random-sample/n1m/hrandfield_m10_us`, `16-random-sample/n1m/hrandfield_m1_us`, `16-random-sample/n1m/hrandfield_none_us`, `16-random-sample/n1m/zcard`, `16-random-sample/n1m/zrandmember_10_us`, `16-random-sample/n1m/zrandmember_10_ws_us`, `16-random-sample/n1m/zrandmember_1_us`, `16-random-sample/n1m/zrandmember_m10_us`, `16-random-sample/n1m/zrandmember_m1_us`, `16-random-sample/n1m/zrandmember_none_us`, `17-set-memory/ints/bytes_per_member_10`, `17-set-memory/ints/bytes_per_member_100`, `17-set-memory/ints/bytes_per_member_1000`, `17-set-memory/ints/bytes_per_member_100000`, `17-set-memory/ints/bytes_per_member_1000000`, `17-set-memory/ints/bytes_per_member_3000000`, `17-set-memory/ints/bytes_per_member_3211264`, `17-set-memory/ints/bytes_per_member_3211265`, `17-set-memory/ints/encoding_10`, `17-set-memory/ints/encoding_100`, `17-set-memory/ints/encoding_1000`, `17-set-memory/ints/encoding_100000`, `17-set-memory/ints/encoding_1000000`, `17-set-memory/ints/encoding_3000000`, `17-set-memory/ints/encoding_3211264`, `17-set-memory/ints/encoding_3211265`, `17-set-memory/ints/load_1000000_s`, `17-set-memory/ints/load_100000_s`, `17-set-memory/ints/load_1000_s`, `17-set-memory/ints/load_100_s`, `17-set-memory/ints/load_10_s`, `17-set-memory/ints/load_3000000_s`, `17-set-memory/ints/load_3211264_s`, `17-set-memory/ints/load_3211265_s`, `17-set-memory/strings/bytes_per_member_10`, `17-set-memory/strings/bytes_per_member_100`, `17-set-memory/strings/bytes_per_member_1000`, `17-set-memory/strings/bytes_per_member_100000`, `17-set-memory/strings/bytes_per_member_1000000`, `17-set-memory/strings/bytes_per_member_3000000`, `17-set-memory/strings/bytes_per_member_3211264`, `17-set-memory/strings/bytes_per_member_3211265`, `17-set-memory/strings/encoding_10`, `17-set-memory/strings/encoding_100`, `17-set-memory/strings/encoding_1000`, `17-set-memory/strings/encoding_100000`, `17-set-memory/strings/encoding_1000000`, `17-set-memory/strings/encoding_3000000`, `17-set-memory/strings/encoding_3211264`, `17-set-memory/strings/encoding_3211265`, `17-set-memory/strings/load_1000000_s`, `17-set-memory/strings/load_100000_s`, `17-set-memory/strings/load_1000_s`, `17-set-memory/strings/load_100_s`, `17-set-memory/strings/load_10_s`, `17-set-memory/strings/load_3000000_s`, `17-set-memory/strings/load_3211264_s`, `17-set-memory/strings/load_3211265_s`, `21-list-memory/packed/bytes_per_element_10`, `21-list-memory/packed/bytes_per_element_100`, `21-list-memory/packed/bytes_per_element_1000`, `21-list-memory/packed/bytes_per_element_100000`, `21-list-memory/packed/encoding_10`, `21-list-memory/packed/encoding_100`, `21-list-memory/packed/encoding_1000`, `21-list-memory/packed/encoding_100000`, `21-list-memory/packed/load_100000_s`, `21-list-memory/packed/load_1000_s`, `21-list-memory/packed/load_100_s`, `21-list-memory/packed/load_10_s`, `21-list-memory/plain/bytes_per_element_10`, `21-list-memory/plain/bytes_per_element_100`, `21-list-memory/plain/bytes_per_element_1000`, `21-list-memory/plain/bytes_per_element_100000`, `21-list-memory/plain/encoding_10`, `21-list-memory/plain/encoding_100`, `21-list-memory/plain/encoding_1000`, `21-list-memory/plain/encoding_100000`, `21-list-memory/plain/load_100000_s`, `21-list-memory/plain/load_1000_s`, `21-list-memory/plain/load_100_s`, `21-list-memory/plain/load_10_s`, `21-list-memory/queue/bullmq_200000_bytes_per_element`, `21-list-memory/queue/memory_usage_bullmq_200000`, `21-list-memory/queue/memory_usage_rotated_200000`, `21-list-memory/queue/memory_usage_sawtooth_low_1000000`, `21-list-memory/queue/rotated_200000_bytes_per_element`, `21-list-memory/queue/sawtooth_low_1000000_bytes_per_element`, `21-list-memory/short/bytes_per_element_10`, `21-list-memory/short/bytes_per_element_100`, `21-list-memory/short/bytes_per_element_1000`, `21-list-memory/short/bytes_per_element_100000`, `21-list-memory/short/encoding_10`, `21-list-memory/short/encoding_100`, `21-list-memory/short/encoding_1000`, `21-list-memory/short/encoding_100000`, `21-list-memory/short/load_100000_s`, `21-list-memory/short/load_1000_s`, `21-list-memory/short/load_100_s`, `21-list-memory/short/load_10_s`, `22-scan-large-count/t4/dbsize`, `22-scan-large-count/t4/ping_max_ms`, `22-scan-large-count/t4/ping_p99_ms`, `22-scan-large-count/t4/scan_call_us`, `22-scan-large-count/t4/scan_calls`, `22-scan-large-count/t4/scan_returned`, `22-scan-large-count/t4/scan_server_us`, `23-pubsub-pattern-fanout/channel/delivered_per_s`, `23-pubsub-pattern-fanout/channel/delivery_p99_ms`, `23-pubsub-pattern-fanout/channel/lost`, `23-pubsub-pattern-fanout/channel/published_per_s`, `23-pubsub-pattern-fanout/pattern/delivered_per_s`, `23-pubsub-pattern-fanout/pattern/delivery_p99_ms`, `23-pubsub-pattern-fanout/pattern/lost`, `23-pubsub-pattern-fanout/pattern/published_per_s`, `24-snapshot-size/coll-default/keys`, `24-snapshot-size/coll-default/load_ms`, `24-snapshot-size/coll-default/save_ms`, `24-snapshot-size/coll-default/snapshot_mb`, `24-snapshot-size/coll-yes/keys`, `24-snapshot-size/coll-yes/load_ms`, `24-snapshot-size/coll-yes/save_ms`, `24-snapshot-size/coll-yes/snapshot_mb`, `24-snapshot-size/issue-default/keys`, `24-snapshot-size/issue-default/load_ms`, `24-snapshot-size/issue-default/save_ms`, `24-snapshot-size/issue-default/snapshot_mb`, `24-snapshot-size/issue-yes/keys`, `24-snapshot-size/issue-yes/load_ms`, `24-snapshot-size/issue-yes/save_ms`, `24-snapshot-size/issue-yes/snapshot_mb`, `25-centrifuge-scripts-publish/publish/publish_8x16_per_s`, `25-centrifuge-scripts-publish/publish/publish_p16_per_s`, `25-centrifuge-scripts-publish/scripts/add_calls_per_s`, `25-centrifuge-scripts-publish/scripts/history_calls_per_s`, `26-vector-sets-ann/glove100_100k/bytes_per_vector`, `26-vector-sets-ann/glove100_100k/ef`, `26-vector-sets-ann/glove100_100k/recall_at_10`, `26-vector-sets-ann/glove100_100k/rss_per_vector`, `26-vector-sets-ann/glove100_100k/vadd_per_s`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c1`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c100`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c16`, `26-vector-sets-ann/glove100_100k/vsim_qps_c1`, `26-vector-sets-ann/glove100_100k/vsim_qps_c100`, `26-vector-sets-ann/glove100_100k/vsim_qps_c16`, `26-vector-sets-ann/laion768_100k/bytes_per_vector`, `26-vector-sets-ann/laion768_100k/ef`, `26-vector-sets-ann/laion768_100k/recall_at_10`, `26-vector-sets-ann/laion768_100k/rss_per_vector`, `26-vector-sets-ann/laion768_100k/vadd_per_s`, `26-vector-sets-ann/laion768_100k/vsim_p99_ms_c1`, `26-vector-sets-ann/laion768_100k/vsim_p99_ms_c100`, `26-vector-sets-ann/laion768_100k/vsim_p99_ms_c16`, `26-vector-sets-ann/laion768_100k/vsim_qps_c1`, `26-vector-sets-ann/laion768_100k/vsim_qps_c100`, `26-vector-sets-ann/laion768_100k/vsim_qps_c16`, `27-ratelimit-restarted/t2/checks_per_s_bg0k`, `27-ratelimit-restarted/t2/checks_per_s_bg100k`, `27-ratelimit-restarted/t2/checks_per_s_bg50k`, `27-ratelimit-restarted/t2/p99_ms_bg0k`, `27-ratelimit-restarted/t2/p99_ms_bg100k`, `27-ratelimit-restarted/t2/p99_ms_bg50k`, `27-ratelimit-restarted/t2/set_p100_per_s`, `27-ratelimit-restarted/t2/set_p16_per_s`, `28-ft-hnsw/beside/getset_ops_beside_build`, `28-ft-hnsw/beside/getset_p99_ms_beside_build`, `28-ft-hnsw/beside/ingest_docs_per_s_beside`, `28-ft-hnsw/beside/knn_p50_ms_beside_ingest`, `28-ft-hnsw/pipeline-n3/acked_docs_per_s`, `28-ft-hnsw/pipeline-n3/build_docs_per_s`, `28-ft-hnsw/pipeline-n3/knn_p99_ms_ef100`, `28-ft-hnsw/pipeline-n3/knn_qps_ef100`, `28-ft-hnsw/pipeline-n3/knn_recall_at_10`, `28-ft-hnsw/pipeline-n3/rss_per_doc`, `28-ft-hnsw/pipeline/acked_docs_per_s`, `28-ft-hnsw/pipeline/build_docs_per_s`, `28-ft-hnsw/pipeline/knn_p99_ms_ef100`, `28-ft-hnsw/pipeline/knn_qps_ef100`, `28-ft-hnsw/pipeline/knn_recall_at_10`, `28-ft-hnsw/pipeline/rss_per_doc`, `30-script-call-cost/scripts/lock_calls_per_s`, `30-script-call-cost/scripts/lock_cpu_us_per_call`, `30-script-call-cost/scripts/lock_tag_calls_per_s`, `30-script-call-cost/scripts/lock_tag_cpu_us_per_call`, `30-script-call-cost/scripts/return1_calls_per_s`, `30-script-call-cost/scripts/return1_cpu_us_per_call`, `30-script-call-cost/scripts/return1_tag_calls_per_s`, `30-script-call-cost/scripts/return1_tag_cpu_us_per_call`, `30-script-call-cost/scripts/tyk_calls_per_s`, `30-script-call-cost/scripts/tyk_cpu_us_per_call`, `30-script-call-cost/scripts/tyk_tag_calls_per_s`, `30-script-call-cost/scripts/tyk_tag_cpu_us_per_call`, `32-default-threads/shared/default_threads`, `32-default-threads/shared/get_c50_rps_best`, `32-default-threads/shared/get_c50_rps_best_threads`, `32-default-threads/shared/get_c50_rps_default`, `32-default-threads/shared/get_c50_rps_default_vs_best`, `32-default-threads/shared/pubsub_lost`, `32-default-threads/shared/pubsub_per_s_best`, `32-default-threads/shared/pubsub_per_s_best_threads`, `32-default-threads/shared/pubsub_per_s_default`, `32-default-threads/shared/pubsub_per_s_default_vs_best`, `32-default-threads/shared/set_p16_rps_best`, `32-default-threads/shared/set_p16_rps_best_threads`, `32-default-threads/shared/set_p16_rps_default`, `32-default-threads/shared/set_p16_rps_default_vs_best`, `32-default-threads/shared/xadd5_rps_best`, `32-default-threads/shared/xadd5_rps_best_threads`, `32-default-threads/shared/xadd5_rps_default`, `32-default-threads/shared/xadd5_rps_default_vs_best`, `33-ft-aggregate-groupby/docs2m/avg_groups`, `33-ft-aggregate-groupby/docs2m/avg_ms`, `33-ft-aggregate-groupby/docs2m/bytes_per_doc`, `33-ft-aggregate-groupby/docs2m/count_groups`, `33-ft-aggregate-groupby/docs2m/count_ms`, `33-ft-aggregate-groupby/docs2m/filtered_groups`, `33-ft-aggregate-groupby/docs2m/filtered_ms`, `33-ft-aggregate-groupby/docs2m/load_s`, `33-ft-aggregate-groupby/docs2m/postings_ids_mib`, `33-ft-aggregate-groupby/docs2m/postings_numeric_mib`, `33-ft-aggregate-groupby/docs2m/postings_tag_mib`, `33-ft-aggregate-groupby/docs2m/rss_loaded_mib`, `33-ft-aggregate-groupby/docs2m/rss_peak_load_mib`, `33-ft-aggregate-groupby/docs2m/rss_peak_mib`, `33-ft-aggregate-groupby/docs2m/text_docs_mib`, `33-ft-aggregate-groupby/docs2m/text_postings_mib`, `33-ft-aggregate-groupby/docs2m/text_terms_mib`, `33-ft-aggregate-groupby/docs2m/used_memory_mib`, `37-zrandmember-by-count/n100k/bad_replies`, `37-zrandmember-by-count/n100k/c1000_srv_us`, `37-zrandmember-by-count/n100k/c1000_us`, `37-zrandmember-by-count/n100k/c1000_ws_srv_us`, `37-zrandmember-by-count/n100k/c1000_ws_us`, `37-zrandmember-by-count/n100k/c10_srv_us`, `37-zrandmember-by-count/n100k/c10_us`, `37-zrandmember-by-count/n100k/c10_ws_srv_us`, `37-zrandmember-by-count/n100k/c10_ws_us`, `37-zrandmember-by-count/n100k/c1_srv_us`, `37-zrandmember-by-count/n100k/c1_us`, `37-zrandmember-by-count/n100k/c1_ws_srv_us`, `37-zrandmember-by-count/n100k/c1_ws_us`, `37-zrandmember-by-count/n100k/m1000_srv_us`, `37-zrandmember-by-count/n100k/m1000_us`, `37-zrandmember-by-count/n100k/m1000_ws_srv_us`, `37-zrandmember-by-count/n100k/m1000_ws_us`, `37-zrandmember-by-count/n100k/m10_srv_us`, `37-zrandmember-by-count/n100k/m10_us`, `37-zrandmember-by-count/n100k/m10_ws_srv_us`, `37-zrandmember-by-count/n100k/m10_ws_us`, `37-zrandmember-by-count/n100k/none_srv_us`, `37-zrandmember-by-count/n100k/none_us`, `37-zrandmember-by-count/n100k/zcard`, `37-zrandmember-by-count/n1k/bad_replies`, `37-zrandmember-by-count/n1k/c1000_srv_us`, `37-zrandmember-by-count/n1k/c1000_us`, `37-zrandmember-by-count/n1k/c1000_ws_srv_us`, `37-zrandmember-by-count/n1k/c1000_ws_us`, `37-zrandmember-by-count/n1k/c10_srv_us`, `37-zrandmember-by-count/n1k/c10_us`, `37-zrandmember-by-count/n1k/c10_ws_srv_us`, `37-zrandmember-by-count/n1k/c10_ws_us`, `37-zrandmember-by-count/n1k/c1_srv_us`, `37-zrandmember-by-count/n1k/c1_us`, `37-zrandmember-by-count/n1k/c1_ws_srv_us`, `37-zrandmember-by-count/n1k/c1_ws_us`, `37-zrandmember-by-count/n1k/m1000_srv_us`, `37-zrandmember-by-count/n1k/m1000_us`, `37-zrandmember-by-count/n1k/m1000_ws_srv_us`, `37-zrandmember-by-count/n1k/m1000_ws_us`, `37-zrandmember-by-count/n1k/m10_srv_us`, `37-zrandmember-by-count/n1k/m10_us`, `37-zrandmember-by-count/n1k/m10_ws_srv_us`, `37-zrandmember-by-count/n1k/m10_ws_us`, `37-zrandmember-by-count/n1k/none_srv_us`, `37-zrandmember-by-count/n1k/none_us`, `37-zrandmember-by-count/n1k/zcard`, `37-zrandmember-by-count/n1m/bad_replies`, `37-zrandmember-by-count/n1m/c1000_srv_us`, `37-zrandmember-by-count/n1m/c1000_us`, `37-zrandmember-by-count/n1m/c1000_ws_srv_us`, `37-zrandmember-by-count/n1m/c1000_ws_us`, `37-zrandmember-by-count/n1m/c10_srv_us`, `37-zrandmember-by-count/n1m/c10_us`, `37-zrandmember-by-count/n1m/c10_ws_srv_us`, `37-zrandmember-by-count/n1m/c10_ws_us`, `37-zrandmember-by-count/n1m/c1_srv_us`, `37-zrandmember-by-count/n1m/c1_us`, `37-zrandmember-by-count/n1m/c1_ws_srv_us`, `37-zrandmember-by-count/n1m/c1_ws_us`, `37-zrandmember-by-count/n1m/m1000_srv_us`, `37-zrandmember-by-count/n1m/m1000_us`, `37-zrandmember-by-count/n1m/m1000_ws_srv_us`, `37-zrandmember-by-count/n1m/m1000_ws_us`, `37-zrandmember-by-count/n1m/m10_srv_us`, `37-zrandmember-by-count/n1m/m10_us`, `37-zrandmember-by-count/n1m/m10_ws_srv_us`, `37-zrandmember-by-count/n1m/m10_ws_us`, `37-zrandmember-by-count/n1m/none_srv_us`, `37-zrandmember-by-count/n1m/none_us`, `37-zrandmember-by-count/n1m/zcard`, `45-json-embedding-memory/flat/bytes_per_doc`, `45-json-embedding-memory/flat/get_same`, `45-json-embedding-memory/flat/json_debug_memory_embedding`, `45-json-embedding-memory/flat/knn_hits`, `45-json-embedding-memory/flat/load_s`, `45-json-embedding-memory/flat/memory_usage_per_doc`, `45-json-embedding-memory/flat/peak_per_doc`, `45-json-embedding-memory/flat/rss_per_doc`, `45-json-embedding-memory/hnsw/bytes_per_doc`, `45-json-embedding-memory/hnsw/get_same`, `45-json-embedding-memory/hnsw/json_debug_memory_embedding`, `45-json-embedding-memory/hnsw/knn_hits`, `45-json-embedding-memory/hnsw/load_s`, `45-json-embedding-memory/hnsw/memory_usage_per_doc`, `45-json-embedding-memory/hnsw/peak_per_doc`, `45-json-embedding-memory/hnsw/rss_per_doc`, `45-json-embedding-memory/plain/bytes_per_doc`, `45-json-embedding-memory/plain/get_same`, `45-json-embedding-memory/plain/json_debug_memory_embedding`, `45-json-embedding-memory/plain/load_s`, `45-json-embedding-memory/plain/memory_usage_per_doc`, `45-json-embedding-memory/plain/number_forms_kept`, `45-json-embedding-memory/plain/peak_per_doc`, `45-json-embedding-memory/plain/rss_per_doc`, `48-zset-rank-range/n100k/bad_replies`, `48-zset-rank-range/n100k/zadd_new_srv_us`, `48-zset-rank-range/n100k/zcard`, `48-zset-rank-range/n100k/zcard_after`, `48-zset-rank-range/n100k/zcount_srv_us`, `48-zset-rank-range/n100k/zcount_us`, `48-zset-rank-range/n100k/zincrby_move_srv_us`, `48-zset-rank-range/n100k/zrange_deep_srv_us`, `48-zset-rank-range/n100k/zrange_deep_us`, `48-zset-rank-range/n100k/zrangebyscore_10_srv_us`, `48-zset-rank-range/n100k/zrangebyscore_10_us`, `48-zset-rank-range/n100k/zrangebyscore_off_srv_us`, `48-zset-rank-range/n100k/zrangebyscore_off_us`, `48-zset-rank-range/n100k/zrank_srv_us`, `48-zset-rank-range/n100k/zrank_us`, `48-zset-rank-range/n100k/zrem_srv_us`, `48-zset-rank-range/n100k/zrevrank_srv_us`, `48-zset-rank-range/n100k/zrevrank_us`, `48-zset-rank-range/n1k/bad_replies`, `48-zset-rank-range/n1k/zadd_new_srv_us`, `48-zset-rank-range/n1k/zcard`, `48-zset-rank-range/n1k/zcard_after`, `48-zset-rank-range/n1k/zcount_srv_us`, `48-zset-rank-range/n1k/zcount_us`, `48-zset-rank-range/n1k/zincrby_move_srv_us`, `48-zset-rank-range/n1k/zrange_deep_srv_us`, `48-zset-rank-range/n1k/zrange_deep_us`, `48-zset-rank-range/n1k/zrangebyscore_10_srv_us`, `48-zset-rank-range/n1k/zrangebyscore_10_us`, `48-zset-rank-range/n1k/zrangebyscore_off_srv_us`, `48-zset-rank-range/n1k/zrangebyscore_off_us`, `48-zset-rank-range/n1k/zrank_srv_us`, `48-zset-rank-range/n1k/zrank_us`, `48-zset-rank-range/n1k/zrem_srv_us`, `48-zset-rank-range/n1k/zrevrank_srv_us`, `48-zset-rank-range/n1k/zrevrank_us`, `48-zset-rank-range/n1m/bad_replies`, `48-zset-rank-range/n1m/zadd_new_srv_us`, `48-zset-rank-range/n1m/zcard`, `48-zset-rank-range/n1m/zcard_after`, `48-zset-rank-range/n1m/zcount_srv_us`, `48-zset-rank-range/n1m/zcount_us`, `48-zset-rank-range/n1m/zincrby_move_srv_us`, `48-zset-rank-range/n1m/zrange_deep_srv_us`, `48-zset-rank-range/n1m/zrange_deep_us`, `48-zset-rank-range/n1m/zrangebyscore_10_srv_us`, `48-zset-rank-range/n1m/zrangebyscore_10_us`, `48-zset-rank-range/n1m/zrangebyscore_off_srv_us`, `48-zset-rank-range/n1m/zrangebyscore_off_us`, `48-zset-rank-range/n1m/zrank_srv_us`, `48-zset-rank-range/n1m/zrank_us`, `48-zset-rank-range/n1m/zrem_srv_us`, `48-zset-rank-range/n1m/zrevrank_srv_us`, `48-zset-rank-range/n1m/zrevrank_us`, `52-small-lists-memory/load-batch/list_len`, `52-small-lists-memory/load-batch/push_s`, `52-small-lists-memory/load-batch/rss_per_element`, `52-small-lists-memory/load-batch/usage_one`, `52-small-lists-memory/load-batch/used_per_element`, `52-small-lists-memory/load/list_len`, `52-small-lists-memory/load/push_s`, `52-small-lists-memory/load/rss_per_element`, `52-small-lists-memory/load/usage_one`, `52-small-lists-memory/load/used_per_element`, `52-small-lists-memory/size32/list_len`, `52-small-lists-memory/size32/push_s`, `52-small-lists-memory/size32/rss_per_element`, `52-small-lists-memory/size32/usage_one`, `52-small-lists-memory/size32/used_per_element`, `52-small-lists-memory/size64/list_len`, `52-small-lists-memory/size64/push_s`, `52-small-lists-memory/size64/rss_per_element`, `52-small-lists-memory/size64/usage_one`, `52-small-lists-memory/size64/used_per_element`, `52-small-lists-memory/timeline/list_len`, `52-small-lists-memory/timeline/push_s`, `52-small-lists-memory/timeline/rss_per_element`, `52-small-lists-memory/timeline/usage_one`, `52-small-lists-memory/timeline/used_per_element`, `52-small-lists-memory/tiny/list_len`, `52-small-lists-memory/tiny/push_s`, `52-small-lists-memory/tiny/rss_per_element`, `52-small-lists-memory/tiny/usage_one`, `52-small-lists-memory/tiny/used_per_element`, `53-large-string-writes/s64m/append_1k_srv_us`, `53-large-string-writes/s64m/append_1k_strlen`, `53-large-string-writes/s64m/append_1k_us`, `53-large-string-writes/s64m/append_3b_srv_us`, `53-large-string-writes/s64m/append_3b_strlen`, `53-large-string-writes/s64m/append_3b_us`, `53-large-string-writes/s64m/bad_replies`, `53-large-string-writes/s64m/bitfield_get_srv_us`, `53-large-string-writes/s64m/bitfield_get_us`, `53-large-string-writes/s64m/setbit_change_srv_us`, `53-large-string-writes/s64m/setbit_change_us`, `53-large-string-writes/s64m/setbit_noop_srv_us`, `53-large-string-writes/s64m/setbit_noop_us`, `53-large-string-writes/s64m/setrange_gap_srv_us`, `53-large-string-writes/s64m/setrange_gap_strlen`, `53-large-string-writes/s64m/setrange_gap_us`, `53-large-string-writes/s64m/setrange_grow_srv_us`, `53-large-string-writes/s64m/setrange_grow_strlen`, `53-large-string-writes/s64m/setrange_grow_us`, `55-idle-connection-memory/tokio-idle/clients`, `55-idle-connection-memory/tokio-idle/open_s`, `55-idle-connection-memory/tokio-idle/rss_per_conn`, `55-idle-connection-memory/tokio-idle/used_per_conn`, `55-idle-connection-memory/tokio-ping/clients`, `55-idle-connection-memory/tokio-ping/open_s`, `55-idle-connection-memory/tokio-ping/rss_per_conn`, `55-idle-connection-memory/tokio-ping/used_per_conn`, `55-idle-connection-memory/uring-idle/clients`, `55-idle-connection-memory/uring-idle/open_s`, `55-idle-connection-memory/uring-idle/rss_per_conn`, `55-idle-connection-memory/uring-idle/used_per_conn`, `55-idle-connection-memory/uring-ping/clients`, `55-idle-connection-memory/uring-ping/open_s`, `55-idle-connection-memory/uring-ping/rss_per_conn`, `55-idle-connection-memory/uring-ping/used_per_conn`, `57-xinfo-stream-nodes/per-node/radix_tree_keys`, `57-xinfo-stream-nodes/per-node/xadd_alone_avg_ms`, `57-xinfo-stream-nodes/per-node/xadd_alone_max_ms`, `57-xinfo-stream-nodes/per-node/xadd_alone_p99_ms`, `57-xinfo-stream-nodes/per-node/xadd_beside_avg_ms`, `57-xinfo-stream-nodes/per-node/xadd_beside_max_ms`, `57-xinfo-stream-nodes/per-node/xadd_beside_p99_ms`, `57-xinfo-stream-nodes/per-node/xinfo_avg_ms`, `57-xinfo-stream-nodes/per-node/xinfo_beside_avg_ms`, `57-xinfo-stream-nodes/per-node/xinfo_beside_calls`, `57-xinfo-stream-nodes/per-node/xinfo_p99_ms`, `57-xinfo-stream-nodes/per-node/xinfo_srv_us`, `57-xinfo-stream-nodes/s1m/radix_tree_keys`, `57-xinfo-stream-nodes/s1m/xadd_alone_avg_ms`, `57-xinfo-stream-nodes/s1m/xadd_alone_max_ms`, `57-xinfo-stream-nodes/s1m/xadd_alone_p99_ms`, `57-xinfo-stream-nodes/s1m/xadd_beside_avg_ms`, `57-xinfo-stream-nodes/s1m/xadd_beside_max_ms`, `57-xinfo-stream-nodes/s1m/xadd_beside_p99_ms`, `57-xinfo-stream-nodes/s1m/xinfo_avg_ms`, `57-xinfo-stream-nodes/s1m/xinfo_beside_avg_ms`, `57-xinfo-stream-nodes/s1m/xinfo_beside_calls`, `57-xinfo-stream-nodes/s1m/xinfo_p99_ms`, `57-xinfo-stream-nodes/s1m/xinfo_srv_us`, `58-rss-per-key/10k-4k/rss_mb`, `58-rss-per-key/10k-4k/rss_over_used`, `58-rss-per-key/10k-4k/used_mb`, `58-rss-per-key/10k-mixed-conns/rss_mb`, `58-rss-per-key/10k-mixed-conns/rss_over_used`, `58-rss-per-key/10k-mixed-conns/used_mb`, `58-rss-per-key/10k-mixed/rss_mb`, `58-rss-per-key/10k-mixed/rss_over_used`, `58-rss-per-key/10k-mixed/used_mb`, `58-rss-per-key/200k-4k/rss_mb`, `58-rss-per-key/200k-4k/rss_over_used`, `58-rss-per-key/200k-4k/used_mb`, `58-rss-per-key/50k-4k/rss_mb`, `58-rss-per-key/50k-4k/rss_over_used`, `58-rss-per-key/50k-4k/used_mb`, `58-rss-per-key/full-10k-4k/rss_mb`, `58-rss-per-key/full-10k-4k/rss_over_used`, `58-rss-per-key/full-10k-4k/used_mb`, `58-rss-per-key/full-10k-mixed-conns/rss_mb`, `58-rss-per-key/full-10k-mixed-conns/rss_over_used`, `58-rss-per-key/full-10k-mixed-conns/used_mb`, `58-rss-per-key/full-10k-mixed/rss_mb`, `58-rss-per-key/full-10k-mixed/rss_over_used`, `58-rss-per-key/full-10k-mixed/used_mb`, `58-rss-per-key/full-200k-4k/rss_mb`, `58-rss-per-key/full-200k-4k/rss_over_used`, `58-rss-per-key/full-200k-4k/used_mb`, `58-rss-per-key/full-50k-4k/rss_mb`, `58-rss-per-key/full-50k-4k/rss_over_used`, `58-rss-per-key/full-50k-4k/used_mb`, `58-rss-per-key/full-idle/rss_mb`, `58-rss-per-key/full-idle/used_mb`, `58-rss-per-key/idle/rss_mb`, `58-rss-per-key/idle/used_mb`, `59-zremrangebylex/n100k/bad_replies`, `59-zremrangebylex/n100k/empty_srv_us`, `59-zremrangebylex/n100k/empty_us`, `59-zremrangebylex/n100k/remove10_srv_us`, `59-zremrangebylex/n100k/remove10_us`, `59-zremrangebylex/n100k/zcard`, `59-zremrangebylex/n100k/zcard_after`, `59-zremrangebylex/n10k/bad_replies`, `59-zremrangebylex/n10k/empty_srv_us`, `59-zremrangebylex/n10k/empty_us`, `59-zremrangebylex/n10k/remove10_srv_us`, `59-zremrangebylex/n10k/remove10_us`, `59-zremrangebylex/n10k/zcard`, `59-zremrangebylex/n10k/zcard_after`, `59-zremrangebylex/n1m/bad_replies`, `59-zremrangebylex/n1m/empty_srv_us`, `59-zremrangebylex/n1m/empty_us`, `59-zremrangebylex/n1m/remove10_srv_us`, `59-zremrangebylex/n1m/remove10_us`, `59-zremrangebylex/n1m/zcard`, `59-zremrangebylex/n1m/zcard_after`, `60-instruction-counts/access/access_overhead_pct_GET_100_p16`, `60-instruction-counts/access/access_overhead_pct_GET_1K_p16`, `60-instruction-counts/access/access_overhead_pct_HGET`, `60-instruction-counts/access/access_overhead_pct_INCR`, `60-instruction-counts/access/access_overhead_pct_LPOP`, `60-instruction-counts/access/access_overhead_pct_LPUSH`, `60-instruction-counts/access/access_overhead_pct_MGET16`, `60-instruction-counts/access/access_overhead_pct_SET_100_p16`, `60-instruction-counts/access/access_overhead_pct_SET_1K_p16`, `60-instruction-counts/access/ir_GET_100_p16_no`, `60-instruction-counts/access/ir_GET_100_p16_yes`, `60-instruction-counts/access/ir_GET_1K_p16_no`, `60-instruction-counts/access/ir_GET_1K_p16_yes`, `60-instruction-counts/access/ir_HGET_no`, `60-instruction-counts/access/ir_HGET_yes`, `60-instruction-counts/access/ir_INCR_no`, `60-instruction-counts/access/ir_INCR_yes`, `60-instruction-counts/access/ir_LPOP_no`, `60-instruction-counts/access/ir_LPOP_yes`, `60-instruction-counts/access/ir_LPUSH_no`, `60-instruction-counts/access/ir_LPUSH_yes`, `60-instruction-counts/access/ir_MGET16_no`, `60-instruction-counts/access/ir_MGET16_yes`, `60-instruction-counts/access/ir_SET_100_p16_no`, `60-instruction-counts/access/ir_SET_100_p16_yes`, `60-instruction-counts/access/ir_SET_1K_p16_no`, `60-instruction-counts/access/ir_SET_1K_p16_yes`, `60-instruction-counts/core/ir_DEL`, `60-instruction-counts/core/ir_GET_100`, `60-instruction-counts/core/ir_GET_1K`, `60-instruction-counts/core/ir_INCR`, `60-instruction-counts/core/ir_LPOP`, `60-instruction-counts/core/ir_LPUSH`, `60-instruction-counts/core/ir_RPUSH`, `60-instruction-counts/core/ir_SET_100`, `60-instruction-counts/core/ir_SET_1K`, `60-instruction-counts/hashes/ir_HDEL_HSET_H10`, `60-instruction-counts/hashes/ir_HDEL_HSET_H100000`, `60-instruction-counts/hashes/ir_HDEL_HSET_H128`, `60-instruction-counts/hashes/ir_HGETALL_H10`, `60-instruction-counts/hashes/ir_HGETALL_H100000`, `60-instruction-counts/hashes/ir_HGETALL_H128`, `60-instruction-counts/hashes/ir_HGET_HIT_H10`, `60-instruction-counts/hashes/ir_HGET_HIT_H100000`, `60-instruction-counts/hashes/ir_HGET_HIT_H128`, `60-instruction-counts/hashes/ir_HINCRBY_H10`, `60-instruction-counts/hashes/ir_HINCRBY_H100000`, `60-instruction-counts/hashes/ir_HINCRBY_H128`, `60-instruction-counts/hashes/ir_HMGET_H10`, `60-instruction-counts/hashes/ir_HMGET_H100000`, `60-instruction-counts/hashes/ir_HMGET_H128`, `60-instruction-counts/hashes/ir_HSET_H10`, `60-instruction-counts/hashes/ir_HSET_H100000`, `60-instruction-counts/hashes/ir_HSET_H128`, `60-instruction-counts/search/ir_aggregate_filter_knn_ttl0`, `60-instruction-counts/search/ir_aggregate_filter_knn_ttl1`, `60-instruction-counts/search/ir_aggregate_knn_ttl0`, `60-instruction-counts/search/ir_aggregate_knn_ttl1`, `60-instruction-counts/search/ir_search_filter_knn_ttl0`, `60-instruction-counts/search/ir_search_filter_knn_ttl1`, `60-instruction-counts/search/ir_search_knn_ttl0`, `60-instruction-counts/search/ir_search_knn_ttl1`, `60-instruction-counts/search/ir_search_tag_ttl0`, `60-instruction-counts/search/ir_search_tag_ttl1`, `60-instruction-counts/sets/ir_SADD_I512`, `60-instruction-counts/sets/ir_SADD_S100000`, `60-instruction-counts/sets/ir_SADD_S128`, `60-instruction-counts/sets/ir_SINTERSTORE_S100000`, `60-instruction-counts/sets/ir_SISMEMBER_HIT_I512`, `60-instruction-counts/sets/ir_SISMEMBER_HIT_S100000`, `60-instruction-counts/sets/ir_SISMEMBER_HIT_S128`, `60-instruction-counts/sets/ir_SMEMBERS_S100000`, `60-instruction-counts/sets/ir_SMISMEMBER_I512`, `60-instruction-counts/sets/ir_SMISMEMBER_S100000`, `60-instruction-counts/sets/ir_SMISMEMBER_S128`, `60-instruction-counts/sets/ir_SPOP_SADD_I512`, `60-instruction-counts/sets/ir_SPOP_SADD_S100000`, `60-instruction-counts/sets/ir_SPOP_SADD_S128`, `60-instruction-counts/sets/ir_SREM_SADD_I512`, `60-instruction-counts/sets/ir_SREM_SADD_S100000`, `60-instruction-counts/sets/ir_SREM_SADD_S128`, `60-instruction-counts/sets/ir_SUNIONSTORE_S100000`, `60-instruction-counts/stream/ir_SET_100`, `60-instruction-counts/stream/ir_SET_100_AOF`, `60-instruction-counts/stream/ir_SET_100_BACKLOG`, `60-instruction-counts/stream/ir_SET_100_REPLICA`, `60-instruction-counts/tags/ir_EVALSHA_ALONE`, `60-instruction-counts/tags/ir_EVALSHA_TAG`, `60-instruction-counts/tags/ir_GET_100`, `60-instruction-counts/tags/ir_GET_TAG`, `60-instruction-counts/tags/ir_MGET10`, `60-instruction-counts/tags/ir_MULTI_2SET`, `60-instruction-counts/tags/ir_SET_100`, `60-instruction-counts/tags/ir_SET_TAG`, `60-instruction-counts/zsets/ir_GEOSEARCH_Z100000`, `60-instruction-counts/zsets/ir_GEOSEARCH_Z128`, `60-instruction-counts/zsets/ir_ZADD_EXISTING_Z100000`, `60-instruction-counts/zsets/ir_ZADD_EXISTING_Z128`, `60-instruction-counts/zsets/ir_ZADD_ZREMRANGEBYRANK_Z100000`, `60-instruction-counts/zsets/ir_ZADD_ZREMRANGEBYRANK_Z128`, `60-instruction-counts/zsets/ir_ZCOUNT_Z100000`, `60-instruction-counts/zsets/ir_ZCOUNT_Z128`, `60-instruction-counts/zsets/ir_ZINCRBY_Z100000`, `60-instruction-counts/zsets/ir_ZINCRBY_Z128`, `60-instruction-counts/zsets/ir_ZLEXCOUNT_EQ_Z100000`, `60-instruction-counts/zsets/ir_ZLEXCOUNT_EQ_Z128`, `60-instruction-counts/zsets/ir_ZPOPMIN_ZADD_Z100000`, `60-instruction-counts/zsets/ir_ZPOPMIN_ZADD_Z128`, `60-instruction-counts/zsets/ir_ZRANGEBYLEX_EQ_Z100000`, `60-instruction-counts/zsets/ir_ZRANGEBYLEX_EQ_Z128`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_OFFSET_Z100000`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_OFFSET_Z128`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_Z100000`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_Z128`, `60-instruction-counts/zsets/ir_ZRANGE_0_9_Z100000`, `60-instruction-counts/zsets/ir_ZRANGE_0_9_Z128`, `60-instruction-counts/zsets/ir_ZRANGE_DEEP_Z100000`, `60-instruction-counts/zsets/ir_ZRANGE_DEEP_Z128`, `60-instruction-counts/zsets/ir_ZRANK_Z100000`, `60-instruction-counts/zsets/ir_ZRANK_Z128`, `60-instruction-counts/zsets/ir_ZREVRANK_Z100000`, `60-instruction-counts/zsets/ir_ZREVRANK_Z128`, `60-instruction-counts/zsets/ir_ZSCORE_Z100000`, `60-instruction-counts/zsets/ir_ZSCORE_Z128`, `61-eviction-soak/allkeys-lfu/evicted`, `61-eviction-soak/allkeys-lfu/fruitless_logs`, `61-eviction-soak/allkeys-lfu/oom`, `61-eviction-soak/allkeys-lfu/oom_other`, `61-eviction-soak/allkeys-lfu/oom_per_million`, `61-eviction-soak/allkeys-lfu/oom_queues_behind`, `61-eviction-soak/allkeys-lfu/peak_over_held`, `61-eviction-soak/allkeys-lfu/writes`, `61-eviction-soak/allkeys-lru/evicted`, `61-eviction-soak/allkeys-lru/fruitless_logs`, `61-eviction-soak/allkeys-lru/oom`, `61-eviction-soak/allkeys-lru/oom_other`, `61-eviction-soak/allkeys-lru/oom_per_million`, `61-eviction-soak/allkeys-lru/oom_queues_behind`, `61-eviction-soak/allkeys-lru/peak_over_held`, `61-eviction-soak/allkeys-lru/writes`, `62-probabilistic-types/one-key/cf_add_per_s`, `62-probabilistic-types/one-key/cf_exists_per_s`, `62-probabilistic-types/one-key/cms_incrby_per_s`, `62-probabilistic-types/one-key/cms_query_per_s`, `62-probabilistic-types/one-key/tdigest_add_per_s`, `62-probabilistic-types/one-key/tdigest_quantile_per_s`, `62-probabilistic-types/one-key/topk_add_per_s`, `62-probabilistic-types/one-key/topk_query_per_s`

