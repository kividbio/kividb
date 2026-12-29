# Regression suite: release-1.3.0-cb78c223-d8s_v5-mc

Verdict: **INVALID** (4 failed)

Why the run is invalid:

- VM size 'Standard_D8s_v5' differs from the Standard_D4s_v5 that 35-tokio-pipelined-reads, 47-bgsave-collections were recorded on

- WARN: candidate was built by rustc 1.100.1 and v1_2_2 by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2
- WARN: candidate_full was built by rustc 1.100.1 and v1_2_2_full by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2

- Machine: Standard_D8s_v5, 8 vCPU, Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz, kernel 7.0.0-1017-azure, glibc 2.39
- CPU: recorded on INTEL(R) XEON(R) PLATINUM 8573C / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz / Intel(R) Xeon(R) Platinum 8473C; now Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz
- calibration (indicative only): 91.7 ms for a fixed sha256 loop, 8 cores
- Client: Python 3.12.3, redis-py 5.2.1
- v1_2_2: `kividb 1.2.2`, sha256 `38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e`, rustc 1.100.0
- candidate: `kividb 1.3.0 (default build: no Lua, no TLS)`, sha256 `e0aaa652c148519e3ac86ed45e13b9cbe092e40303632c785286a1adb673e0b0`, rustc 1.100.1
- redis: `Redis server v=8.10.2 sha=00000000:1 malloc=jemalloc-5.3.0 bits=64 build=75a9b36b1f0aa00`, sha256 `b0cd304980112fa6cd8dced524fdd6b136fd8efb802f5cf9e81610051a11891c`
- v1_2_2_full: `kividb 1.2.2`, sha256 `ac5e05fe1274fd1167780e512bc03aa103340f42525a2cef4a2a762e47317ad5`, rustc 1.100.0
- candidate_full: `kividb 1.3.0 (full build: Lua, TLS)`, sha256 `0608a9172d44cfe56e9dbacfcfd1e6804960b44668e81aa48ff29ea98bfeb37e`, rustc 1.100.1
- --min-cpus-only: just the suites that declare min_cpus
- candidate commit: `cb78c223`
- date: 2026-12-16; FULL=1, SCALE=1
- run time: 04-long-commands 346s, 18-mastodon-feed-fanout 779s, 19-hash-memory 384s, 20-envoy-ratelimit 447s, 29-unpipelined-commands 964s, 31-zset-memory 350s, 34-kong-ratelimit 3512s, 35-tokio-pipelined-reads 118s, 36-litellm-ratelimit 1599s, 38-centrifuge-history 724s, 39-bgsave-strings 114s, 40-wp-object-cache 337s, 41-ft-hnsw-vs-redis 361s, 42-alone-scripts-mix 2470s, 43-slab-churn 2407s, 44-vector-sets-hnsw 2209s, 46-values-near-slab-limits 2112s, 47-bgsave-collections 270s, 49-request-response 1549s, 50-keys-wildcard 91s, 51-filtered-flat-knn 465s, 54-yii2-mutex 109s, 56-burst-between-commands 23s, 63-scripts-one-key 477s, 64-ft-and-small-large 121s

Host speed (this host vs the recorded one; 1.00 = same, below 1 = slower), from v1.2.2 measured in both sessions: global 1.01x over 292 metrics
- 04-long-commands/tokio: 1.03x (3 metrics)
- 04-long-commands/uring: 1.03x (3 metrics)
- 04-long-commands/uring1: 1.01x (5 metrics)
- 18-mastodon-feed-fanout/default: 1.02x (3 metrics)
- 19-hash-memory/plain: 1.00x (7 metrics)
- 19-hash-memory/small-table: 1.04x (1 metrics, too few: the recording host's factor is used)
- 19-hash-memory/ttl: 1.02x (7 metrics)
- 20-envoy-ratelimit/default: 1.01x (2 metrics, too few: the recording host's factor is used)
- 31-zset-memory/float: 1.07x (7 metrics)
- 31-zset-memory/int: 1.04x (7 metrics)
- 34-kong-ratelimit/default: 1.01x (8 metrics)
- 34-kong-ratelimit/serial: 1.00x (8 metrics)
- 35-tokio-pipelined-reads/tokio: 0.99x (3 metrics)
- 36-litellm-ratelimit/default: 1.01x (10 metrics)
- 38-centrifuge-history/default: 1.00x (10 metrics)
- 38-centrifuge-history/threads4: 1.00x (10 metrics)
- 40-wp-object-cache/d2048: 1.00x (2 metrics, too few: the recording host's factor is used)
- 40-wp-object-cache/d512: 1.00x (2 metrics, too few: the recording host's factor is used)
- 41-ft-hnsw-vs-redis/d384: 0.86x (9 metrics)
- 41-ft-hnsw-vs-redis/d64: 0.87x (10 metrics)
- 42-alone-scripts-mix/default: 1.00x (14 metrics)
- 43-slab-churn/pass-latency: 1.02x (4 metrics)
- 44-vector-sets-hnsw/glove100_100k: 1.04x (5 metrics)
- 44-vector-sets-hnsw/laion768_100k: 1.03x (5 metrics)
- 44-vector-sets-hnsw/laion768_100k_noquant: 1.05x (5 metrics)
- 44-vector-sets-hnsw/sift128_100k: 0.98x (5 metrics)
- 44-vector-sets-hnsw/sift128_100k_default: 1.04x (5 metrics)
- 44-vector-sets-hnsw/sift128_100k_noquant: 1.00x (5 metrics)
- 44-vector-sets-hnsw/sift128_10k: 1.00x (5 metrics)
- 44-vector-sets-hnsw/sift128_1m: 1.01x (5 metrics)
- 46-values-near-slab-limits/near-2k: 0.86x (6 metrics)
- 46-values-near-slab-limits/near-4k: 0.89x (16 metrics)
- 46-values-near-slab-limits/near-max: 0.91x (7 metrics)
- 49-request-response/uring4: 1.05x (15 metrics)
- 50-keys-wildcard/uring4: 1.01x (8 metrics)
- 51-filtered-flat-knn/flat1536: 1.04x (11 metrics)
- 54-yii2-mutex/uring4: 1.01x (5 metrics)
- 56-burst-between-commands/tokio: 1.05x (2 metrics, too few: the recording host's factor is used)
- 56-burst-between-commands/uring: 1.01x (2 metrics, too few: the recording host's factor is used)
- 63-scripts-one-key/uring2: 0.98x (12 metrics)
- 63-scripts-one-key/uring4: 1.02x (12 metrics)
- 64-ft-and-small-large/gorse-1m: 1.07x (21 metrics)
- recorded on Standard_D4s_v5 / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz: 0.99x (3 metrics)
- recorded on Standard_D8s_v5 / INTEL(R) XEON(R) PLATINUM 8573C: 0.89x (55 metrics)
- recorded on Standard_D8s_v5 / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz: 1.01x (213 metrics)
- recorded on Standard_D8s_v5 / Intel(R) Xeon(R) Platinum 8473C: 1.07x (21 metrics)

## 04-long-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | dbsize | keys | 2,000,000 | 2,000,000 | 2,000,000 | 2,000,000 | bound: == 2,000,000 | pass |
| tokio | del_cmd_ms | ms | 126.6 | 96.09 | 327.8 | 135.2 | rel: <= 144.4 (10% over 131.3, recorded 135.2 scaled by host speed 1.03x (group)) | pass |
| tokio | del_probes_stalled | probes | 4 | 0 | 4 | 0 | info | info |
| tokio | del_reply | items | 1 | 1 | 1 | 1 | bound: == 1 | pass |
| tokio | del_worst_ping_max_ms | ms | 126.2 | 0.117 | 339.9 | 1.67 | bound: <= 20.00 | pass |
| tokio | del_worst_ping_ms | ms | 126.1 | 0.115 | 327.5 | 0.754 | bound: <= 20.00 | pass |
| tokio | keys_cmd_ms | ms | 135.4 | 62.56 | 211.9 | 89.24 | rel: <= 95.28 (10% over 86.62, recorded 89.24 scaled by host speed 1.03x (group))<br>vs_v1_2_2: 0.46x v1.2.2 <= 0.85x | pass<br>pass |
| tokio | keys_probes_stalled | probes | 4 | 0 | 4 | 0 | info | info |
| tokio | keys_reply | items | 11,111 | 11,111 | 11,111 | 11,111 | bound: == 11,111 | pass |
| tokio | keys_worst_ping_max_ms | ms | 125.0 | 0.235 | 203.8 | 1.91 | bound: <= 20.00 | pass |
| tokio | keys_worst_ping_ms | ms | 124.9 | 0.0773 | 200.7 | 0.381 | bound: <= 20.00 | pass |
| tokio | scan_cmd_ms | ms | 278.2 | 61.96 | 457.9 | 61.63 | rel: <= 65.80 (10% over 59.82, recorded 61.63 scaled by host speed 1.03x (group)) | pass |
| tokio | scan_probes_stalled | probes | 4 | 0 | 4 | 0 | info | info |
| tokio | scan_reply | items | 11,111 | 11,111 | 11,111 | 11,111 | info | info |
| tokio | scan_worst_ping_max_ms | ms | 267.0 | 0.0919 | 447.4 | 2.48 | bound: <= 20.00 | pass |
| tokio | scan_worst_ping_ms | ms | 266.8 | 0.0843 | 446.8 | 0.534 | bound: <= 20.00 | pass |
| uring | dbsize | keys | 2,000,000 | 2,000,000 | - | 2,000,000 | bound: == 2,000,000 | pass |
| uring | del_cmd_ms | ms | 129.8 | 92.65 | - | 132.7 | rel: <= 141.7 (10% over 128.8, recorded 132.7 scaled by host speed 1.03x (group)) | pass |
| uring | del_least_worst_ping_ms | ms | 0.06 | 0.07 | - | 0.07 | rel: <= 10.07 (50% over 0.07, +10) | pass |
| uring | del_probes_stalled | probes | 1 | 0 | - | 0 | info | info |
| uring | del_reply | items | 1 | 1 | - | 1 | bound: == 1 | pass |
| uring | del_worst_ping_max_ms | ms | 129.5 | 0.127 | - | 0.977 | bound: <= 20.00 | pass |
| uring | del_worst_ping_ms | ms | 129.3 | 0.114 | - | 0.125 | bound: <= 20.00 | pass |
| uring | keys_cmd_ms | ms | 141.1 | 60.99 | - | 89.78 | rel: <= 95.91 (10% over 87.19, recorded 89.78 scaled by host speed 1.03x (group))<br>vs_v1_2_2: 0.43x v1.2.2 <= 0.85x | pass<br>pass |
| uring | keys_least_worst_ping_ms | ms | 0.06 | 0.06 | - | 0.06 | rel: <= 10.06 (50% over 0.06, +10) | pass |
| uring | keys_probes_stalled | probes | 1 | 0 | - | 0 | info | info |
| uring | keys_reply | items | 11,111 | 11,111 | - | 11,111 | bound: == 11,111 | pass |
| uring | keys_worst_ping_max_ms | ms | 131.3 | 0.0988 | - | 6.03 | bound: <= 20.00 | pass |
| uring | keys_worst_ping_ms | ms | 130.8 | 0.081 | - | 0.604 | bound: <= 20.00 | pass |
| uring | scan_cmd_ms | ms | 276.7 | 61.22 | - | 63.79 | rel: <= 68.15 (10% over 61.95, recorded 63.79 scaled by host speed 1.03x (group)) | pass |
| uring | scan_least_worst_ping_ms | ms | 0.07 | 0.05 | - | 0.07 | rel: <= 10.07 (50% over 0.07, +10) | pass |
| uring | scan_probes_stalled | probes | 2 | 0 | - | 0 | info | info |
| uring | scan_reply | items | 11,111 | 11,111 | - | 11,111 | info | info |
| uring | scan_worst_ping_max_ms | ms | 274.0 | 0.489 | - | 0.639 | bound: <= 20.00 | pass |
| uring | scan_worst_ping_ms | ms | 267.0 | 0.101 | - | 0.13 | bound: <= 20.00 | pass |
| uring1 | dbsize | keys | 2,000,000 | 2,000,000 | - | 2,000,000 | bound: == 2,000,000 | pass |
| uring1 | del_cmd_ms | ms | 125.9 | 98.66 | - | 149.7 | rel: <= 162.3 (10% over 147.5, recorded 149.7 scaled by host speed 1.01x (group)) | pass |
| uring1 | del_get_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | del_get_p999_ms | ms | 125.2 | 0.0966 | - | 0.272 | info | info |
| uring1 | del_get_worst_ms | ms | 125.2 | 0.0966 | - | 0.272 | info | info |
| uring1 | del_multi_cmd_ms | ms | 126.7 | 100.3 | - | 132.4 | rel: <= 143.6 (10% over 130.5, recorded 132.4 scaled by host speed 1.01x (group)) | pass |
| uring1 | del_multi_get_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | del_multi_get_p999_ms | ms | 125.8 | 0.093 | - | 0.081 | info | info |
| uring1 | del_multi_get_worst_ms | ms | 125.8 | 0.093 | - | 0.081 | info | info |
| uring1 | del_multi_probes_stalled | probes | 4 | 0 | - | 0 | info | info |
| uring1 | del_multi_reply | items | 2 | 2 | - | 2 | bound: == 2 | pass |
| uring1 | del_multi_set_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | del_multi_set_p999_ms | ms | 126.0 | 0.0995 | - | 0.0978 | info | info |
| uring1 | del_multi_set_worst_ms | ms | 126.0 | 0.0995 | - | 0.0978 | info | info |
| uring1 | del_multi_worst_ping_max_ms | ms | 126.1 | 0.109 | - | 0.0793 | bound: <= 20.00 | pass |
| uring1 | del_multi_worst_ping_ms | ms | 125.5 | 0.105 | - | 0.073 | bound: <= 20.00 | pass |
| uring1 | del_probes_stalled | probes | 4 | 0 | - | 0 | info | info |
| uring1 | del_reply | items | 1 | 1 | - | 1 | bound: == 1 | pass |
| uring1 | del_set_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | del_set_p999_ms | ms | 125.1 | 0.095 | - | 0.222 | info | info |
| uring1 | del_set_worst_ms | ms | 125.1 | 0.095 | - | 0.222 | info | info |
| uring1 | del_worst_ping_max_ms | ms | 125.5 | 0.0989 | - | 4.64 | bound: <= 20.00 | pass |
| uring1 | del_worst_ping_ms | ms | 125.3 | 0.0861 | - | 0.113 | bound: <= 20.00 | pass |
| uring1 | hgetall_cmd_ms | ms | 1,978 | 1,967 | - | 1,994 | rel: <= 2,162 (10% over 1,965, recorded 1,994 scaled by host speed 1.01x (group)) | pass |
| uring1 | hgetall_get_over_10ms | requests | 4 | 4 | - | 0 | info | info |
| uring1 | hgetall_get_p999_ms | ms | 0.397 | 0.417 | - | 2.67 | info | info |
| uring1 | hgetall_get_worst_ms | ms | 60.81 | 14.27 | - | 8.29 | info | info |
| uring1 | hgetall_probes_stalled | probes | 0 | 0 | - | 0 | info | info |
| uring1 | hgetall_reply | items | 1,000,000 | 1,000,000 | - | 1,000,000 | bound: == 1,000,000 | pass |
| uring1 | hgetall_set_over_10ms | requests | 4 | 4 | - | 0 | info | info |
| uring1 | hgetall_set_p999_ms | ms | 0.39 | 0.449 | - | 1.28 | info | info |
| uring1 | hgetall_set_worst_ms | ms | 60.85 | 14.14 | - | 8.29 | info | info |
| uring1 | hgetall_worst_ping_max_ms | ms | 61.53 | 14.87 | - | 10.27 | info | info |
| uring1 | hgetall_worst_ping_ms | ms | 60.99 | 14.24 | - | 8.28 | info | info |
| uring1 | keys_cmd_ms | ms | 140.0 | 63.08 | - | 92.20 | rel: <= 99.96 (10% over 90.87, recorded 92.20 scaled by host speed 1.01x (group))<br>vs_v1_2_2: 0.45x v1.2.2 <= 0.85x | pass<br>pass |
| uring1 | keys_get_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | keys_get_p999_ms | ms | 127.5 | 0.106 | - | 1.07 | info | info |
| uring1 | keys_get_worst_ms | ms | 127.5 | 0.106 | - | 1.07 | info | info |
| uring1 | keys_probes_stalled | probes | 4 | 0 | - | 0 | info | info |
| uring1 | keys_reply | items | 11,111 | 11,111 | - | 11,111 | bound: == 11,111 | pass |
| uring1 | keys_set_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | keys_set_p999_ms | ms | 127.6 | 0.0829 | - | 1.11 | info | info |
| uring1 | keys_set_worst_ms | ms | 127.6 | 0.0829 | - | 1.11 | info | info |
| uring1 | keys_worst_ping_max_ms | ms | 128.3 | 0.117 | - | 1.1 | bound: <= 20.00 | pass |
| uring1 | keys_worst_ping_ms | ms | 127.5 | 0.0909 | - | 1.08 | bound: <= 20.00 | pass |
| uring1 | scan_cmd_ms | ms | 276.6 | 61.78 | - | 66.11 | rel: <= 71.67 (10% over 65.16, recorded 66.11 scaled by host speed 1.01x (group)) | pass |
| uring1 | scan_get_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | scan_get_p999_ms | ms | 265.9 | 0.427 | - | 0.671 | info | info |
| uring1 | scan_get_worst_ms | ms | 265.9 | 0.427 | - | 0.671 | info | info |
| uring1 | scan_probes_stalled | probes | 4 | 0 | - | 0 | info | info |
| uring1 | scan_reply | items | 11,111 | 11,111 | - | 11,111 | info | info |
| uring1 | scan_set_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | scan_set_p999_ms | ms | 266.1 | 0.422 | - | 0.707 | info | info |
| uring1 | scan_set_worst_ms | ms | 266.1 | 0.422 | - | 0.707 | info | info |
| uring1 | scan_worst_ping_max_ms | ms | 268.2 | 0.473 | - | 1.74 | bound: <= 20.00 | pass |
| uring1 | scan_worst_ping_ms | ms | 266.0 | 0.23 | - | 0.581 | bound: <= 20.00 | pass |

## 18-mastodon-feed-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | bytes_per_member | bytes | 113.2 | 66.31 | 79.55 | 80.01 | info | info |
| default | feeds | keys | 20,000 | 20,000 | 20,000 | 20,000 | bound: == 20,000 | pass |
| default | ops_c200 | ops/s | 266,854 | 277,485 | 128,742 | 260,802 | rel: >= 239,109 (10% under 265,677, recorded 260,802 scaled by host speed 1.02x (group))<br>vs_redis: 0.46x Redis <= 0.571x<br>vs_v1_2_2: 0.96x v1.2.2 <= 1.1x | pass<br>pass<br>pass |
| default | ops_c500 | ops/s | 267,068 | 277,824 | 127,710 | 258,713 | rel: >= 237,194 (10% under 263,548, recorded 258,713 scaled by host speed 1.02x (group))<br>vs_redis: 0.46x Redis <= 0.571x<br>vs_v1_2_2: 0.96x v1.2.2 <= 1.1x | pass<br>pass<br>pass |
| default | ops_paced | ops/s | 199,937 | 199,944 | 128,925 | 199,928 | info | info |
| default | p99_ms_c200 | ms | 3.9 | 1.34 | 2.9 | 1.44 | info | info |
| default | p99_ms_c500 | ms | 5.44 | 3.01 | 7.39 | 3.39 | info | info |
| default | read_p50_ms_c200 | ms | 0.503 | 0.671 | 1.46 | 0.703 | vs_redis: 0.46x Redis <= 0.55x<br>rel: <= 0.808 (15% over 0.703)<br>vs_v1_2_2: 1.33x v1.2.2 <= 1.5x | pass<br>pass<br>pass |
| default | read_p50_ms_c500 | ms | 1.54 | 1.72 | 3.76 | 1.81 | vs_redis: 0.46x Redis <= 0.55x<br>rel: <= 2.08 (15% over 1.81)<br>vs_v1_2_2: 1.11x v1.2.2 <= 1.5x | pass<br>pass<br>pass |
| default | read_p50_ms_paced | ms | 0.495 | 0.519 | 1.49 | 0.527 | vs_v1_2_2: 1.05x v1.2.2 <= 1.15x | pass |
| default | read_p99_ms_c200 | ms | 3.92 | 1.34 | 2.94 | 1.45 | info | info |
| default | read_p99_ms_c500 | ms | 5.47 | 3.01 | 7.71 | 3.41 | info | info |
| default | read_p99_ms_paced | ms | 1.21 | 1.11 | 2.98 | 1.1 | info | info |
| default | used_memory_mib | MiB | 1,727 | 1,012 | 1,214 | 1,221 | rel: <= 1,282 (5% over 1,221)<br>ratio: gain over v1.2.2 1.71x >= 0.85x (60% of recorded 1.41x) | pass<br>pass |

## 19-hash-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| plain | bytes_per_field_10 | B | 162.4 | 65.78 | 56.76 | 65.78 | rel: <= 69.07 (5% over 65.78, +1)<br>ratio: gain over v1.2.2 2.47x >= 1.48x (60% of recorded 2.47x) | pass<br>pass |
| plain | bytes_per_field_100 | B | 129.2 | 55.21 | 51.77 | 55.21 | rel: <= 57.97 (5% over 55.21, +1)<br>ratio: gain over v1.2.2 2.34x >= 1.40x (60% of recorded 2.34x) | pass<br>pass |
| plain | bytes_per_field_1000 | B | 166.6 | 66.00 | 69.99 | 66.02 | rel: <= 69.32 (5% over 66.02, +1) | pass |
| plain | bytes_per_field_100000 | B | 128.8 | 61.77 | 76.81 | 61.77 | rel: <= 64.86 (5% over 61.77, +1) | pass |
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
| plain | load_100000_s | s | 2.4 | 2.27 | 2.49 | 2.26 | info | info |
| plain | load_1000_s | s | 2.32 | 2.22 | 3.07 | 2.19 | info | info |
| plain | load_100_s | s | 2.33 | 2.18 | 2.27 | 2.18 | info | info |
| plain | load_10_s | s | 2.72 | 2.54 | 2.58 | 2.53 | info | info |
| plain | load_3000000_s | s | 7.75 | 6.95 | 8.1 | 6.99 | info | info |
| plain | load_3211264_s | s | 8.38 | 7.48 | 8.71 | 7.45 | info | info |
| plain | load_3211265_s | s | 8.35 | 7.41 | 8.79 | 7.48 | info | info |
| small-table | encoding_small_table | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| small-table | load_small_table_s | s | 3.35 | 3.24 | 3.4 | 3.35 | info | info |
| small-table | memory_usage_small_table | B | 2,629 | 2,235 | 2,433 | 2,235 | info | info |
| small-table | rss_per_key_small_table | B | 2,893 | 2,272 | 2,530 | 2,272 | rel: <= 2,499 (10% over 2,272, +1) | pass |
| small-table | used_per_key_small_table | B | 2,630 | 2,236 | 2,447 | 2,236 | rel: <= 2,258 (1% over 2,236, +1) | pass |
| ttl | bytes_per_field_10 | B | 192.2 | 92.41 | 72.14 | 92.41 | rel: <= 97.03 (5% over 92.41, +1)<br>ratio: gain over v1.2.2 2.08x >= 1.25x (60% of recorded 2.08x) | pass<br>pass |
| ttl | bytes_per_field_100 | B | 131.5 | 57.23 | 62.26 | 57.23 | rel: <= 60.09 (5% over 57.23, +1)<br>ratio: gain over v1.2.2 2.30x >= 1.38x (60% of recorded 2.30x) | pass<br>pass |
| ttl | bytes_per_field_1000 | B | 166.9 | 66.21 | 70.32 | 66.21 | rel: <= 69.52 (5% over 66.21, +1) | pass |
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
| ttl | load_100000_s | s | 2.41 | 2.26 | 2.49 | 2.34 | info | info |
| ttl | load_1000_s | s | 2.34 | 2.2 | 3.1 | 2.28 | info | info |
| ttl | load_100_s | s | 2.42 | 2.25 | 2.4 | 2.34 | info | info |
| ttl | load_10_s | s | 3.58 | 3.48 | 3.4 | 3.63 | info | info |
| ttl | load_3000000_s | s | 7.74 | 6.96 | 8.1 | 7.23 | info | info |
| ttl | load_3211264_s | s | 8.33 | 7.46 | 8.7 | 7.71 | info | info |
| ttl | load_3211265_s | s | 8.27 | 7.42 | 8.71 | 7.77 | info | info |

## 20-envoy-ratelimit

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | ops_c200 | ops/s | 572,188 | 628,668 | 289,570 | 564,750 | rel: >= 515,476 (10% under 572,751, recorded 564,750 scaled by host speed 1.01x (host))<br>vs_redis: 0.46x Redis <= 0.556x<br>vs_v1_2_2: 0.91x v1.2.2 <= 1.08x | pass<br>pass<br>pass |
| default | ops_c500 | ops/s | 556,773 | 600,132 | 302,097 | 545,100 | rel: >= 497,540 (10% under 552,822, recorded 545,100 scaled by host speed 1.01x (host))<br>vs_redis: 0.50x Redis <= 0.556x<br>vs_v1_2_2: 0.93x v1.2.2 <= 1.08x | pass<br>pass<br>pass |
| default | p99_ms_c200 | ms | 1.02 | 0.927 | 2.7 | 1.05 | info | info |
| default | p99_ms_c500 | ms | 2.65 | 2.48 | 6.43 | 2.75 | info | info |

## 29-unpipelined-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio1 | get_client_cpus | cpus | 1.29 | 1.27 | - | - | info | info |
| tokio1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | get_per_s | req/s | 105,782 | 105,009 | - | - | vs_v1_2_2: 1.01x v1.2.2 <= 1.05x | pass |
| tokio1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | incr_client_cpus | cpus | 1.28 | 1.26 | - | - | info | info |
| tokio1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | incr_per_s | req/s | 106,695 | 104,424 | - | - | vs_v1_2_2: 1.02x v1.2.2 <= 1.05x | pass |
| tokio1 | incr_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | pttl_client_cpus | cpus | 1.29 | 1.28 | - | - | info | info |
| tokio1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | pttl_per_s | req/s | 107,495 | 106,177 | - | - | vs_v1_2_2: 1.01x v1.2.2 <= 1.05x | pass |
| tokio1 | pttl_server_cpus | cpus | 1 | 0.998 | - | - | info | info |
| tokio1 | publish_client_cpus | cpus | 1.26 | 1.29 | - | - | info | info |
| tokio1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | publish_per_s | req/s | 108,257 | 108,143 | - | - | vs_v1_2_2: 1.00x v1.2.2 <= 1.05x | pass |
| tokio1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | set_client_cpus | cpus | 1.26 | 1.24 | - | - | info | info |
| tokio1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | set_per_s | req/s | 104,378 | 102,908 | - | - | vs_v1_2_2: 1.01x v1.2.2 <= 1.05x | pass |
| tokio1 | set_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio2 | get_client_cpus | cpus | 2.49 | 2.46 | - | - | info | info |
| tokio2 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio2 | get_per_s | req/s | 190,922 | 188,509 | - | - | vs_v1_2_2: 1.01x v1.2.2 <= 1.05x | pass |
| tokio2 | get_server_cpus | cpus | 1.97 | 1.97 | - | - | info | info |
| tokio2 | incr_client_cpus | cpus | 2.43 | 2.38 | - | - | info | info |
| tokio2 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio2 | incr_per_s | req/s | 189,858 | 186,372 | - | - | vs_v1_2_2: 1.02x v1.2.2 <= 1.05x | pass |
| tokio2 | incr_server_cpus | cpus | 1.97 | 1.97 | - | - | info | info |
| tokio2 | pttl_client_cpus | cpus | 2.45 | 2.42 | - | - | info | info |
| tokio2 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio2 | pttl_per_s | req/s | 192,177 | 188,684 | - | - | vs_v1_2_2: 1.02x v1.2.2 <= 1.05x | pass |
| tokio2 | pttl_server_cpus | cpus | 1.97 | 1.97 | - | - | info | info |
| tokio2 | publish_client_cpus | cpus | 2.38 | 2.39 | - | - | info | info |
| tokio2 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio2 | publish_per_s | req/s | 190,441 | 188,103 | - | - | vs_v1_2_2: 1.01x v1.2.2 <= 1.05x | pass |
| tokio2 | publish_server_cpus | cpus | 1.97 | 1.97 | - | - | info | info |
| tokio2 | set_client_cpus | cpus | 2.4 | 2.35 | - | - | info | info |
| tokio2 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio2 | set_per_s | req/s | 189,075 | 180,470 | - | - | vs_v1_2_2: 1.05x v1.2.2 <= 1.05x | pass |
| tokio2 | set_server_cpus | cpus | 1.97 | 1.97 | - | - | info | info |
| uring1 | get_client_cpus | cpus | 1.36 | 1.37 | - | - | info | info |
| uring1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | get_per_s | req/s | 111,698 | 127,743 | - | - | vs_v1_2_2: 0.87x v1.2.2 <= 1.05x | pass |
| uring1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | incr_client_cpus | cpus | 1.37 | 1.35 | - | - | info | info |
| uring1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | incr_per_s | req/s | 114,823 | 120,462 | - | - | vs_v1_2_2: 0.95x v1.2.2 <= 1.05x | pass |
| uring1 | incr_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | pttl_client_cpus | cpus | 1.4 | 1.38 | - | - | info | info |
| uring1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | pttl_per_s | req/s | 119,676 | 115,233 | - | - | vs_v1_2_2: 1.04x v1.2.2 <= 1.05x | pass |
| uring1 | pttl_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | publish_client_cpus | cpus | 1.33 | 1.38 | - | - | info | info |
| uring1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | publish_per_s | req/s | 113,944 | 132,210 | - | - | vs_v1_2_2: 0.86x v1.2.2 <= 1.05x | pass |
| uring1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | set_client_cpus | cpus | 1.4 | 1.34 | - | - | info | info |
| uring1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | set_per_s | req/s | 117,681 | 123,701 | - | - | vs_v1_2_2: 0.95x v1.2.2 <= 1.05x | pass |
| uring1 | set_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring2 | get_client_cpus | cpus | 2.48 | 2.45 | - | - | info | info |
| uring2 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| uring2 | get_per_s | req/s | 213,010 | 214,482 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| uring2 | get_server_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | incr_client_cpus | cpus | 2.43 | 2.39 | - | - | info | info |
| uring2 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| uring2 | incr_per_s | req/s | 210,948 | 214,973 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring2 | incr_server_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | pttl_client_cpus | cpus | 2.45 | 2.45 | - | - | info | info |
| uring2 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| uring2 | pttl_per_s | req/s | 216,158 | 222,766 | - | - | vs_v1_2_2: 0.97x v1.2.2 <= 1.05x | pass |
| uring2 | pttl_server_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | publish_client_cpus | cpus | 2.41 | 2.47 | - | - | info | info |
| uring2 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| uring2 | publish_per_s | req/s | 216,439 | 222,117 | - | - | vs_v1_2_2: 0.97x v1.2.2 <= 1.05x | pass |
| uring2 | publish_server_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | set_client_cpus | cpus | 2.37 | 2.41 | - | - | info | info |
| uring2 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| uring2 | set_per_s | req/s | 212,794 | 215,427 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| uring2 | set_server_cpus | cpus | 2 | 2 | - | - | info | info |

## 31-zset-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| float | bytes_per_member_10 | B | 118.8 | 37.59 | 27.96 | 37.58 | rel: <= 39.46 (5% over 37.58, +1)<br>ratio: gain over v1.2.2 3.16x >= 1.90x (60% of recorded 3.16x) | pass<br>pass |
| float | bytes_per_member_100 | B | 116.4 | 27.31 | 26.17 | 27.31 | rel: <= 28.67 (5% over 27.31, +1)<br>ratio: gain over v1.2.2 4.26x >= 2.56x (60% of recorded 4.26x) | pass<br>pass |
| float | bytes_per_member_1000 | B | 132.5 | 64.69 | 68.16 | 76.39 | rel: <= 80.21 (5% over 76.39, +1)<br>ratio: gain over v1.2.2 2.05x >= 1.04x (60% of recorded 1.73x) | pass<br>pass |
| float | bytes_per_member_100000 | B | 113.7 | 58.09 | 74.13 | 72.05 | rel: <= 75.66 (5% over 72.05, +1)<br>ratio: gain over v1.2.2 1.96x >= 0.95x (60% of recorded 1.58x) | pass<br>pass |
| float | bytes_per_member_128 | B | 131.7 | 26.96 | 24.42 | 26.96 | rel: <= 28.31 (5% over 26.96, +1)<br>ratio: gain over v1.2.2 4.89x >= 2.93x (60% of recorded 4.89x) | pass<br>pass |
| float | bytes_per_member_129 | B | 130.9 | 75.59 | 79.30 | 79.12 | rel: <= 83.08 (5% over 79.12, +1)<br>ratio: gain over v1.2.2 1.73x >= 0.99x (60% of recorded 1.65x) | pass<br>pass |
| float | bytes_per_member_3000000 | B | 115.9 | 57.97 | 75.24 | 71.94 | rel: <= 75.54 (5% over 71.94, +1)<br>ratio: gain over v1.2.2 2.00x >= 0.97x (60% of recorded 1.61x) | pass<br>pass |
| float | encoding_10 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| float | encoding_100 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| float | encoding_1000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| float | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| float | encoding_128 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| float | encoding_129 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| float | encoding_3000000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| float | load_100000_s | s | 2.28 | 2.26 | 2.51 | 2.31 | info | info |
| float | load_1000_s | s | 2.21 | 2.15 | 2.26 | 2.23 | info | info |
| float | load_100_s | s | 2.18 | 2.12 | 3.71 | 2.13 | info | info |
| float | load_10_s | s | 2.56 | 2.46 | 2.73 | 2.72 | info | info |
| float | load_128_s | s | 2.19 | 2.11 | 4.08 | 2.15 | info | info |
| float | load_129_s | s | 2.2 | 2.16 | 2.21 | 2.26 | info | info |
| float | load_3000000_s | s | 7.31 | 7.06 | 8.34 | 7.43 | info | info |
| int | bytes_per_member_10 | B | 118.8 | 29.59 | 24.76 | 29.58 | rel: <= 31.06 (5% over 29.58, +1)<br>ratio: gain over v1.2.2 4.01x >= 2.41x (60% of recorded 4.02x) | pass<br>pass |
| int | bytes_per_member_100 | B | 116.4 | 19.31 | 21.04 | 19.31 | rel: <= 20.31 (5% over 19.31, +1)<br>ratio: gain over v1.2.2 6.03x >= 3.62x (60% of recorded 6.03x) | pass<br>pass |
| int | bytes_per_member_1000 | B | 132.5 | 64.68 | 68.30 | 76.40 | rel: <= 80.22 (5% over 76.40, +1)<br>ratio: gain over v1.2.2 2.05x >= 1.04x (60% of recorded 1.73x) | pass<br>pass |
| int | bytes_per_member_100000 | B | 113.7 | 58.09 | 74.17 | 72.05 | rel: <= 75.66 (5% over 72.05, +1)<br>ratio: gain over v1.2.2 1.96x >= 0.95x (60% of recorded 1.58x) | pass<br>pass |
| int | bytes_per_member_128 | B | 131.7 | 18.96 | 20.42 | 18.96 | rel: <= 19.96 (5% over 18.96, +1)<br>ratio: gain over v1.2.2 6.95x >= 4.17x (60% of recorded 6.95x) | pass<br>pass |
| int | bytes_per_member_129 | B | 130.9 | 75.59 | 78.43 | 79.13 | rel: <= 83.08 (5% over 79.13, +1)<br>ratio: gain over v1.2.2 1.73x >= 0.99x (60% of recorded 1.65x) | pass<br>pass |
| int | bytes_per_member_3000000 | B | 115.9 | 57.97 | 75.24 | 71.96 | rel: <= 75.56 (5% over 71.96, +1)<br>ratio: gain over v1.2.2 2.00x >= 0.97x (60% of recorded 1.61x) | pass<br>pass |
| int | encoding_10 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| int | encoding_100 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| int | encoding_1000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| int | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| int | encoding_128 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| int | encoding_129 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| int | encoding_3000000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| int | load_100000_s | s | 2.33 | 2.22 | 2.5 | 2.43 | info | info |
| int | load_1000_s | s | 2.21 | 2.14 | 2.26 | 2.25 | info | info |
| int | load_100_s | s | 2.15 | 2.08 | 3.21 | 2.3 | info | info |
| int | load_10_s | s | 2.54 | 2.44 | 2.61 | 2.5 | info | info |
| int | load_128_s | s | 2.16 | 2.09 | 3.53 | 2.13 | info | info |
| int | load_129_s | s | 2.15 | 2.14 | 2.22 | 2.37 | info | info |
| int | load_3000000_s | s | 7.4 | 6.94 | 8.33 | 8.63 | info | info |

## 34-kong-ratelimit

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | eval_plain_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | eval_plain_ops_c200 | ops/s | 144,258 | 188,667 | 111,395 | 195,384 | rel: >= 177,851 (10% under 197,613, recorded 195,384 scaled by host speed 1.01x (group))<br>vs_redis: 0.59x Redis <= 0.833x | pass<br>pass |
| default | eval_plain_ops_c500 | ops/s | 144,165 | 190,022 | 113,434 | 197,557 | rel: >= 179,829 (10% under 199,810, recorded 197,557 scaled by host speed 1.01x (group))<br>vs_redis: 0.60x Redis <= 0.769x | pass<br>pass |
| default | eval_plain_p99_ms_c200 | ms | 1.61 | 1.39 | 3.5 | 1.39 | info | info |
| default | eval_plain_p99_ms_c500 | ms | 3.89 | 3.21 | 8.45 | 3.47 | info | info |
| default | eval_tag_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | eval_tag_ops_c200 | ops/s | 263,896 | 282,638 | 110,866 | 295,022 | rel: >= 268,548 (10% under 298,387, recorded 295,022 scaled by host speed 1.01x (group))<br>vs_redis: 0.39x Redis <= 0.833x | pass<br>pass |
| default | eval_tag_ops_c500 | ops/s | 266,353 | 286,533 | 113,053 | 293,956 | rel: >= 267,578 (10% under 297,309, recorded 293,956 scaled by host speed 1.01x (group))<br>vs_redis: 0.39x Redis <= 0.769x | pass<br>pass |
| default | eval_tag_p99_ms_c200 | ms | 0.871 | 0.799 | 3.52 | 0.791 | info | info |
| default | eval_tag_p99_ms_c500 | ms | 2.1 | 1.93 | 8.51 | 2.46 | info | info |
| default | evalsha_plain_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | evalsha_plain_ops_c200 | ops/s | 156,517 | 206,281 | 121,680 | 214,454 | rel: >= 195,210 (10% under 216,900, recorded 214,454 scaled by host speed 1.01x (group))<br>vs_redis: 0.59x Redis <= 0.833x | pass<br>pass |
| default | evalsha_plain_ops_c500 | ops/s | 153,658 | 209,798 | 120,260 | 215,431 | rel: >= 196,100 (10% under 217,889, recorded 215,431 scaled by host speed 1.01x (group))<br>vs_redis: 0.57x Redis <= 0.769x | pass<br>pass |
| default | evalsha_plain_p99_ms_c200 | ms | 1.56 | 1.38 | 3.21 | 1.44 | info | info |
| default | evalsha_plain_p99_ms_c500 | ms | 3.77 | 3.15 | 7.93 | 3.41 | info | info |
| default | evalsha_tag_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | evalsha_tag_ops_c200 | ops/s | 268,826 | 294,298 | 124,104 | 304,623 | rel: >= 277,288 (10% under 308,097, recorded 304,623 scaled by host speed 1.01x (group))<br>vs_redis: 0.42x Redis <= 0.833x | pass<br>pass |
| default | evalsha_tag_ops_c500 | ops/s | 271,339 | 301,501 | 127,027 | 307,333 | rel: >= 279,755 (10% under 310,839, recorded 307,333 scaled by host speed 1.01x (group))<br>vs_redis: 0.42x Redis <= 0.769x | pass<br>pass |
| default | evalsha_tag_p99_ms_c200 | ms | 0.839 | 0.767 | 3.13 | 0.791 | info | info |
| default | evalsha_tag_p99_ms_c500 | ms | 2.08 | 1.83 | 7.58 | 1.81 | info | info |
| serial | eval_plain_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| serial | eval_plain_ops_c200 | ops/s | 148,120 | 198,107 | 110,453 | 199,520 | rel: >= 179,828 (10% under 199,808, recorded 199,520 scaled by host speed 1.00x (group))<br>vs_redis: 0.56x Redis <= 0.833x | pass<br>pass |
| serial | eval_plain_ops_c500 | ops/s | 146,831 | 200,587 | 114,001 | 201,847 | rel: >= 181,924 (10% under 202,138, recorded 201,847 scaled by host speed 1.00x (group))<br>vs_redis: 0.57x Redis <= 0.769x | pass<br>pass |
| serial | eval_plain_p99_ms_c200 | ms | 1.57 | 1.37 | 3.54 | 1.42 | info | info |
| serial | eval_plain_p99_ms_c500 | ms | 3.9 | 3.18 | 8.38 | 3.44 | info | info |
| serial | eval_tag_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| serial | eval_tag_ops_c200 | ops/s | 147,551 | 198,091 | 109,946 | 195,594 | rel: >= 176,289 (10% under 195,876, recorded 195,594 scaled by host speed 1.00x (group))<br>vs_redis: 0.56x Redis <= 0.833x | pass<br>pass |
| serial | eval_tag_ops_c500 | ops/s | 146,152 | 201,183 | 113,799 | 201,204 | rel: >= 181,345 (10% under 201,495, recorded 201,204 scaled by host speed 1.00x (group))<br>vs_redis: 0.57x Redis <= 0.769x | pass<br>pass |
| serial | eval_tag_p99_ms_c200 | ms | 1.55 | 1.37 | 3.55 | 1.46 | info | info |
| serial | eval_tag_p99_ms_c500 | ms | 3.87 | 3.18 | 8.51 | 3.34 | info | info |
| serial | evalsha_plain_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| serial | evalsha_plain_ops_c200 | ops/s | 156,729 | 216,114 | 122,499 | 222,578 | rel: >= 200,610 (10% under 222,900, recorded 222,578 scaled by host speed 1.00x (group))<br>vs_redis: 0.57x Redis <= 0.833x | pass<br>pass |
| serial | evalsha_plain_ops_c500 | ops/s | 155,131 | 219,601 | 124,889 | 224,883 | rel: >= 202,687 (10% under 225,208, recorded 224,883 scaled by host speed 1.00x (group))<br>vs_redis: 0.57x Redis <= 0.769x | pass<br>pass |
| serial | evalsha_plain_p99_ms_c200 | ms | 1.54 | 1.34 | 3.18 | 1.37 | info | info |
| serial | evalsha_plain_p99_ms_c500 | ms | 3.73 | 3.17 | 7.81 | 3.13 | info | info |
| serial | evalsha_tag_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| serial | evalsha_tag_ops_c200 | ops/s | 157,186 | 216,290 | 119,818 | 216,294 | rel: >= 194,946 (10% under 216,606, recorded 216,294 scaled by host speed 1.00x (group))<br>vs_redis: 0.55x Redis <= 0.833x | pass<br>pass |
| serial | evalsha_tag_ops_c500 | ops/s | 156,460 | 222,334 | 119,106 | 221,394 | rel: >= 199,543 (10% under 221,714, recorded 221,394 scaled by host speed 1.00x (group))<br>vs_redis: 0.54x Redis <= 0.769x | pass<br>pass |
| serial | evalsha_tag_p99_ms_c200 | ms | 1.5 | 1.34 | 3.26 | 1.37 | info | info |
| serial | evalsha_tag_p99_ms_c500 | ms | 3.6 | 3.04 | 8 | 3.49 | info | info |

## 35-tokio-pipelined-reads

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | set_1k_p16_per_s | req/s | 285,325 | 573,574 | - | 587,037 | rel: >= 524,123 (10% under 582,358, recorded 587,037 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 2.01x >= 1.22x (60% of recorded 2.04x) | pass<br>pass |
| tokio | set_4k_p32_per_s | req/s | 94,768 | 256,450 | - | 235,149 | rel: >= 209,947 (10% under 233,275, recorded 235,149 scaled by host speed 0.99x (group))<br>ratio: gain over v1.2.2 2.71x >= 1.47x (60% of recorded 2.44x) | pass<br>pass |
| tokio | small_rcvbuf_pipeline_ok | flag | 0 | 1 | - | 1 | bound: >= 1 | pass |
| tokio | small_rcvbuf_pipeline_s | s | 20.02 | 0.133 | - | 0.133 | info | info |

## 36-litellm-ratelimit

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | parallel_key_team_ops_c200 | ops/s | 34,900 | 116,526 | 51,341 | 117,500 | rel: >= 106,618 (10% under 118,464, recorded 117,500 scaled by host speed 1.01x (group))<br>vs_redis: 0.44x Redis <= 0.625x | pass<br>pass |
| default | parallel_key_team_ops_c500 | ops/s | 33,831 | 118,643 | 49,448 | 119,404 | rel: >= 108,346 (10% under 120,384, recorded 119,404 scaled by host speed 1.01x (group))<br>vs_redis: 0.42x Redis <= 0.625x | pass<br>pass |
| default | parallel_key_team_p99_ms_c200 | ms | 6.75 | 1.86 | 7.62 | 1.85 | info | info |
| default | parallel_key_team_p99_ms_c500 | ms | 16.25 | 4.51 | 19.07 | 4.51 | info | info |
| default | request_mix_ops_c200 | ops/s | 76,177 | 231,247 | 93,796 | 232,043 | rel: >= 210,552 (10% under 233,947, recorded 232,043 scaled by host speed 1.01x (group))<br>vs_redis: 0.41x Redis <= 0.588x | pass<br>pass |
| default | request_mix_ops_c500 | ops/s | 74,381 | 230,683 | 88,917 | 234,294 | rel: >= 212,594 (10% under 236,216, recorded 234,294 scaled by host speed 1.01x (group))<br>vs_redis: 0.39x Redis <= 0.588x | pass<br>pass |
| default | request_mix_p99_ms_c200 | ms | 8 | 1.33 | 4.19 | 1.41 | info | info |
| default | request_mix_p99_ms_c500 | ms | 19.84 | 3.9 | 10.94 | 3.63 | info | info |
| default | rpm_key_ops_c200 | ops/s | 185,757 | 224,597 | 85,372 | 224,614 | rel: >= 203,811 (10% under 226,457, recorded 224,614 scaled by host speed 1.01x (group))<br>vs_redis: 0.38x Redis <= 0.556x | pass<br>pass |
| default | rpm_key_ops_c500 | ops/s | 185,302 | 227,774 | 85,664 | 225,923 | rel: >= 204,999 (10% under 227,776, recorded 225,923 scaled by host speed 1.01x (group))<br>vs_redis: 0.38x Redis <= 0.556x | pass<br>pass |
| default | rpm_key_p99_ms_c200 | ms | 1.2 | 0.999 | 4.58 | 1.07 | info | info |
| default | rpm_key_p99_ms_c500 | ms | 2.96 | 2.42 | 11.26 | 2.73 | info | info |
| default | rpm_key_team_ops_c200 | ops/s | 60,426 | 166,679 | 67,786 | 167,294 | rel: >= 151,800 (10% under 168,666, recorded 167,294 scaled by host speed 1.01x (group))<br>vs_redis: 0.41x Redis <= 0.588x | pass<br>pass |
| default | rpm_key_team_ops_c500 | ops/s | 59,690 | 167,475 | 63,680 | 166,639 | rel: >= 151,205 (10% under 168,006, recorded 166,639 scaled by host speed 1.01x (group))<br>vs_redis: 0.38x Redis <= 0.588x | pass<br>pass |
| default | rpm_key_team_p99_ms_c200 | ms | 3.76 | 1.35 | 5.76 | 1.36 | info | info |
| default | rpm_key_team_p99_ms_c500 | ms | 11.71 | 3.58 | 14.91 | 3.73 | info | info |
| default | tpm_key_team_ops_c200 | ops/s | 40,005 | 118,944 | 46,867 | 119,169 | rel: >= 108,132 (10% under 120,147, recorded 119,169 scaled by host speed 1.01x (group))<br>vs_redis: 0.39x Redis <= 0.588x | pass<br>pass |
| default | tpm_key_team_ops_c500 | ops/s | 41,059 | 121,209 | 44,498 | 121,206 | rel: >= 109,980 (10% under 122,201, recorded 121,206 scaled by host speed 1.01x (group))<br>vs_redis: 0.37x Redis <= 0.588x | pass<br>pass |
| default | tpm_key_team_p99_ms_c200 | ms | 5.47 | 1.81 | 8.26 | 1.85 | info | info |
| default | tpm_key_team_p99_ms_c500 | ms | 13.18 | 4.48 | 21.50 | 4.51 | info | info |

## 38-centrifuge-history

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | list_add_many_per_s | calls/s | 43,999 | 58,631 | 57,648 | 64,365 | rel: >= 58,132 (10% under 64,591, recorded 64,365 scaled by host speed 1.00x (group)) | pass |
| default | list_add_one_per_s | calls/s | 43,995 | 59,275 | 58,240 | 64,933 | rel: >= 58,645 (10% under 65,161, recorded 64,933 scaled by host speed 1.00x (group)) | pass |
| default | list_read_many_per_s | calls/s | 52,776 | 82,578 | 66,982 | 89,763 | rel: >= 81,071 (10% under 90,079, recorded 89,763 scaled by host speed 1.00x (group)) | pass |
| default | list_read_one_per_s | calls/s | 52,880 | 83,010 | 67,945 | 90,646 | rel: >= 81,869 (10% under 90,965, recorded 90,646 scaled by host speed 1.00x (group)) | pass |
| default | stream_add_many_per_s | calls/s | 42,653 | 55,487 | 47,805 | 60,590 | rel: >= 54,723 (10% under 60,803, recorded 60,590 scaled by host speed 1.00x (group)) | pass |
| default | stream_add_one_per_s | calls/s | 42,835 | 55,614 | 48,290 | 60,689 | rel: >= 54,812 (10% under 60,902, recorded 60,689 scaled by host speed 1.00x (group)) | pass |
| default | xrange_many_per_s | calls/s | 25,909 | 59,047 | 43,454 | 63,821 | rel: >= 57,641 (10% under 64,045, recorded 63,821 scaled by host speed 1.00x (group)) | pass |
| default | xrange_one_per_s | calls/s | 26,874 | 59,457 | 43,085 | 63,780 | rel: >= 57,604 (10% under 64,004, recorded 63,780 scaled by host speed 1.00x (group)) | pass |
| default | xrevrange_many_per_s | calls/s | 27,021 | 58,883 | 43,279 | 63,707 | rel: >= 57,538 (10% under 63,931, recorded 63,707 scaled by host speed 1.00x (group)) | pass |
| default | xrevrange_one_per_s | calls/s | 26,753 | 59,125 | 43,363 | 63,505 | rel: >= 57,355 (10% under 63,728, recorded 63,505 scaled by host speed 1.00x (group)) | pass |
| threads4 | list_add_many_per_s | calls/s | 46,758 | 63,385 | 59,383 | 64,360 | rel: >= 57,846 (10% under 64,273, recorded 64,360 scaled by host speed 1.00x (group)) | pass |
| threads4 | list_add_one_per_s | calls/s | 47,426 | 63,983 | 60,182 | 64,787 | rel: >= 58,229 (10% under 64,699, recorded 64,787 scaled by host speed 1.00x (group)) | pass |
| threads4 | list_read_many_per_s | calls/s | 56,640 | 89,586 | 69,475 | 89,624 | rel: >= 80,552 (10% under 89,503, recorded 89,624 scaled by host speed 1.00x (group)) | pass |
| threads4 | list_read_one_per_s | calls/s | 57,075 | 90,145 | 69,472 | 89,833 | rel: >= 80,740 (10% under 89,711, recorded 89,833 scaled by host speed 1.00x (group)) | pass |
| threads4 | stream_add_many_per_s | calls/s | 45,099 | 60,176 | 47,732 | 60,703 | rel: >= 54,558 (10% under 60,620, recorded 60,703 scaled by host speed 1.00x (group)) | pass |
| threads4 | stream_add_one_per_s | calls/s | 46,361 | 60,683 | 48,385 | 61,294 | rel: >= 55,090 (10% under 61,211, recorded 61,294 scaled by host speed 1.00x (group)) | pass |
| threads4 | xrange_many_per_s | calls/s | 27,211 | 63,555 | 43,888 | 63,413 | rel: >= 56,994 (10% under 63,327, recorded 63,413 scaled by host speed 1.00x (group)) | pass |
| threads4 | xrange_one_per_s | calls/s | 27,189 | 63,315 | 44,212 | 63,790 | rel: >= 57,333 (10% under 63,703, recorded 63,790 scaled by host speed 1.00x (group)) | pass |
| threads4 | xrevrange_many_per_s | calls/s | 27,309 | 62,637 | 43,507 | 63,745 | rel: >= 57,293 (10% under 63,659, recorded 63,745 scaled by host speed 1.00x (group)) | pass |
| threads4 | xrevrange_one_per_s | calls/s | 27,296 | 63,276 | 43,685 | 63,809 | rel: >= 57,350 (10% under 63,722, recorded 63,809 scaled by host speed 1.00x (group)) | pass |

## 39-bgsave-strings

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| mixed | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| mixed | bgsave_s | s | 9.49 | 10.79 | 11.06 | 6.4 | info | info |
| mixed | fits_1_5gib | bool | 0 | 0 | 0 | 0 | info | info |
| mixed | idle_mib | MiB | 1,060 | 1,067 | 1,146 | 1,062 | rel: <= 1,115 (5% over 1,062) | pass |
| mixed | peak_mib | MiB | 2,245 | 1,608 | 1,831 | 2,176 | vs_redis: 0.88x Redis <= 1.3x<br>rel: <= 2,502 (15% over 2,176) | pass<br>pass |
| mixed | peak_x_idle | x | 2.12 | 1.51 | 1.6 | 2.05 | info | info |
| mixed | writes | SETs | 1,480,480 | 1,762,280 | 1,638,000 | 947,920 | info | info |
| small64 | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| small64 | bgsave_s | s | 5.54 | 7.2 | 11.65 | 6.65 | info | info |
| small64 | fits_1_5gib | bool | 1 | 1 | 0 | 1 | bound: >= 1 | pass |
| small64 | idle_mib | MiB | 1,075 | 1,075 | 1,261 | 1,076 | rel: <= 1,129 (5% over 1,076) | pass |
| small64 | peak_mib | MiB | 1,166 | 1,167 | 2,331 | 1,165 | vs_redis: 0.50x Redis <= 0.6x<br>bound: <= 1,536<br>rel: <= 1,339 (15% over 1,165) | pass<br>pass<br>pass |
| small64 | peak_x_idle | x | 1.08 | 1.09 | 1.85 | 1.08 | info | info |
| small64 | writes | SETs | 1,331,400 | 1,701,720 | 2,437,360 | 1,484,880 | info | info |

## 40-wp-object-cache

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| d2048 | bytes_per_key | B | 2,131 | 2,115 | 2,614 | 2,131 | info | info |
| d2048 | get_p50_ms | ms | 0.183 | 0.167 | 0.695 | 0.183 | info | info |
| d2048 | get_p99_ms | ms | 0.271 | 0.247 | 1.41 | 0.279 | info | info |
| d2048 | get_rps | ops/s | 296,165 | 333,222 | 135,556 | 296,165 | rel: >= 270,324 (10% under 300,360, recorded 296,165 scaled by host speed 1.01x (host))<br>vs_redis: 0.41x Redis <= 0.769x | pass<br>pass |
| d2048 | keys | keys | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | info | info |
| d2048 | rss_mib | MiB | 2,053 | 2,034 | 2,531 | 2,055 | vs_redis: 0.80x Redis <= 1x<br>rel: <= 2,158 (5% over 2,055) | pass<br>pass |
| d2048 | set_p50_ms | ms | 0.183 | 0.167 | 0.687 | 0.183 | info | info |
| d2048 | set_p99_ms | ms | 0.271 | 0.247 | 1.38 | 0.279 | info | info |
| d2048 | set_rps | ops/s | 285,551 | 332,890 | 133,262 | 285,551 | rel: >= 260,637 (10% under 289,596, recorded 285,551 scaled by host speed 1.01x (host)) | pass |
| d2048 | used_memory_mib | MiB | 2,034 | 2,018 | 2,494 | 2,034 | info | info |
| d512 | bytes_per_key | B | 562.9 | 562.9 | 694.1 | 562.9 | info | info |
| d512 | get_p50_ms | ms | 0.175 | 0.159 | 0.655 | 0.183 | info | info |
| d512 | get_p99_ms | ms | 0.263 | 0.255 | 1.33 | 0.271 | info | info |
| d512 | get_rps | ops/s | 307,598 | 333,222 | 145,412 | 296,209 | rel: >= 270,364 (10% under 300,405, recorded 296,209 scaled by host speed 1.01x (host)) | pass |
| d512 | keys | keys | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | info | info |
| d512 | rss_mib | MiB | 554.2 | 555.1 | 687.7 | 554.7 | vs_redis: 0.81x Redis <= 1x<br>rel: <= 582.5 (5% over 554.7) | pass<br>pass |
| d512 | set_p50_ms | ms | 0.183 | 0.167 | 0.663 | 0.183 | info | info |
| d512 | set_p99_ms | ms | 0.263 | 0.255 | 1.34 | 0.279 | info | info |
| d512 | set_rps | ops/s | 285,551 | 333,111 | 142,776 | 285,551 | rel: >= 260,637 (10% under 289,596, recorded 285,551 scaled by host speed 1.01x (host)) | pass |
| d512 | used_memory_mib | MiB | 538.4 | 538.4 | 662.8 | 538.4 | info | info |

## 41-ft-hnsw-vs-redis

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| d384 | build_docs_per_s | docs/s | 1,545 | 8,563 | - | 8,199 | rel: >= 6,330 (10% under 7,034, recorded 8,199 scaled by host speed 0.86x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | narrow_default_qps | q/s | 2,542 | 2,683 | - | 3,204 | rel: >= 2,474 (10% under 2,749, recorded 3,204 scaled by host speed 0.86x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | narrow_default_recall_at_10 | ratio | 1 | 1 | - | 1 | rel: >= 0.98 (2% under 1) | pass |
| d384 | none_default_qps | q/s | 2,704 | 3,154 | - | 3,301 | rel: >= 2,548 (10% under 2,831, recorded 3,301 scaled by host speed 0.86x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | none_default_recall_at_10 | ratio | 0.376 | 0.376 | - | 0.372 | rel: >= 0.364 (2% under 0.372)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | none_ef100_qps | q/s | 1,935 | 2,189 | - | 2,229 | rel: >= 1,721 (10% under 1,912, recorded 2,229 scaled by host speed 0.86x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | none_ef100_recall_at_10 | ratio | 0.529 | 0.528 | - | 0.525 | rel: >= 0.515 (2% under 0.525)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | none_ef200_qps | q/s | 1,202 | 1,304 | - | 1,364 | rel: >= 1,053 (10% under 1,170, recorded 1,364 scaled by host speed 0.86x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | none_ef200_recall_at_10 | ratio | 0.682 | 0.679 | - | 0.681 | rel: >= 0.667 (2% under 0.681)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | none_ef50_qps | q/s | 3,083 | 3,091 | - | 3,213 | rel: >= 2,481 (10% under 2,757, recorded 3,213 scaled by host speed 0.86x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | none_ef50_recall_at_10 | ratio | 0.376 | 0.376 | - | 0.372 | rel: >= 0.364 (2% under 0.372)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | peak_rss_mib | MiB | 213.4 | 208.1 | - | 216.0 | rel: <= 226.8 (5% over 216.0)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | wide_default_qps | q/s | 1,642 | 1,752 | - | 1,959 | rel: >= 1,512 (10% under 1,680, recorded 1,959 scaled by host speed 0.86x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | wide_default_recall_at_10 | ratio | 0.495 | 0.498 | - | 0.493 | rel: >= 0.483 (2% under 0.493)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | wide_ef100_qps | q/s | 1,089 | 1,104 | - | 1,283 | rel: >= 990.2 (10% under 1,100, recorded 1,283 scaled by host speed 0.86x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | wide_ef100_recall_at_10 | ratio | 0.653 | 0.651 | - | 0.649 | rel: >= 0.636 (2% under 0.649)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | wide_ef50_qps | q/s | 1,654 | 1,743 | - | 2,026 | rel: >= 1,564 (10% under 1,738, recorded 2,026 scaled by host speed 0.86x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d384 | wide_ef50_recall_at_10 | ratio | 0.495 | 0.498 | - | 0.493 | rel: >= 0.483 (2% under 0.493)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | build_docs_per_s | docs/s | 2,474 | 15,499 | - | 15,276 | rel: >= 11,995 (10% under 13,328, recorded 15,276 scaled by host speed 0.87x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | knn_max_ms_beside_writes | ms | 0.995 | 0.655 | - | 4.96 | info | info |
| d64 | knn_p99_ms_beside_writes | ms | 0.332 | 0.303 | - | 0.278 | rel: <= 0.478 (50% over 0.278, +0.2) | pass |
| d64 | narrow_default_qps | q/s | 1,137 | 1,205 | - | 1,297 | rel: >= 1,019 (10% under 1,132, recorded 1,297 scaled by host speed 0.87x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | narrow_default_recall_at_10 | ratio | 1 | 1 | - | 1 | rel: >= 0.98 (2% under 1) | pass |
| d64 | none_default_qps | q/s | 4,693 | 4,755 | - | 5,073 | rel: >= 3,983 (10% under 4,426, recorded 5,073 scaled by host speed 0.87x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | none_default_recall_at_10 | ratio | 0.498 | 0.502 | - | 0.502 | rel: >= 0.492 (2% under 0.502)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | none_ef100_qps | q/s | 2,821 | 3,626 | - | 3,395 | rel: >= 2,666 (10% under 2,962, recorded 3,395 scaled by host speed 0.87x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | none_ef100_recall_at_10 | ratio | 0.664 | 0.667 | - | 0.667 | rel: >= 0.654 (2% under 0.667)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | none_ef200_qps | q/s | 1,850 | 2,325 | - | 2,006 | rel: >= 1,575 (10% under 1,750, recorded 2,006 scaled by host speed 0.87x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | none_ef200_recall_at_10 | ratio | 0.813 | 0.815 | - | 0.815 | rel: >= 0.799 (2% under 0.815)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | none_ef50_qps | q/s | 4,115 | 5,157 | - | 5,133 | rel: >= 4,031 (10% under 4,478, recorded 5,133 scaled by host speed 0.87x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | none_ef50_recall_at_10 | ratio | 0.498 | 0.502 | - | 0.502 | rel: >= 0.492 (2% under 0.502)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | peak_rss_mib | MiB | 319.1 | 272.3 | - | 315.2 | rel: <= 331.0 (5% over 315.2)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | wide_default_qps | q/s | 1,789 | 2,227 | - | 2,302 | rel: >= 1,808 (10% under 2,009, recorded 2,302 scaled by host speed 0.87x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | wide_default_recall_at_10 | ratio | 0.626 | 0.628 | - | 0.627 | rel: >= 0.614 (2% under 0.627)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | wide_ef100_qps | q/s | 1,234 | 1,557 | - | 1,562 | rel: >= 1,227 (10% under 1,363, recorded 1,562 scaled by host speed 0.87x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | wide_ef100_recall_at_10 | ratio | 0.784 | 0.783 | - | 0.784 | rel: >= 0.768 (2% under 0.784)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | wide_ef50_qps | q/s | 1,739 | 2,319 | - | 2,302 | rel: >= 1,808 (10% under 2,009, recorded 2,302 scaled by host speed 0.87x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| d64 | wide_ef50_recall_at_10 | ratio | 0.626 | 0.628 | - | 0.627 | rel: >= 0.614 (2% under 0.627)<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |

## 42-alone-scripts-mix

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | appwrite_ops_c200 | ops/s | 100,349 | 229,826 | 94,637 | 135,076 | rel: >= 121,234 (10% under 134,704, recorded 135,076 scaled by host speed 1.00x (group))<br>vs_redis: 0.41x Redis <= 1x | pass<br>pass |
| default | appwrite_ops_c500 | ops/s | 97,989 | 232,529 | 92,710 | 134,280 | rel: >= 120,519 (10% under 133,910, recorded 134,280 scaled by host speed 1.00x (group))<br>vs_redis: 0.40x Redis <= 1x | pass<br>pass |
| default | appwrite_p50_ms_c200 | ms | 1.99 | 0.871 | 2.05 | 1.49 | info | info |
| default | appwrite_p50_ms_c500 | ms | 5.12 | 2.14 | 5.28 | 3.73 | info | info |
| default | appwrite_p999_ms_c200 | ms | 2.58 | 1.33 | 4.45 | 2.04 | info | info |
| default | appwrite_p999_ms_c500 | ms | 6.37 | 3.74 | 11.26 | 5.15 | info | info |
| default | appwrite_p99_ms_c200 | ms | 2.21 | 0.991 | 4.13 | 1.71 | info | info |
| default | appwrite_p99_ms_c500 | ms | 5.57 | 2.42 | 10.24 | 4.25 | info | info |
| default | appwrite_tag_ops_c200 | ops/s | 208,999 | 237,440 | 94,203 | 245,644 | rel: >= 220,470 (10% under 244,967, recorded 245,644 scaled by host speed 1.00x (group))<br>vs_redis: 0.40x Redis <= 0.556x | pass<br>pass |
| default | appwrite_tag_ops_c500 | ops/s | 208,715 | 240,840 | 94,950 | 247,389 | rel: >= 222,036 (10% under 246,707, recorded 247,389 scaled by host speed 1.00x (group))<br>vs_redis: 0.39x Redis <= 0.556x | pass<br>pass |
| default | appwrite_tag_p50_ms_c200 | ms | 0.951 | 0.839 | 2.06 | 0.807 | info | info |
| default | appwrite_tag_p50_ms_c500 | ms | 2.4 | 2.08 | 5.18 | 2.02 | info | info |
| default | appwrite_tag_p999_ms_c200 | ms | 1.38 | 1.26 | 4.48 | 1.57 | info | info |
| default | appwrite_tag_p999_ms_c500 | ms | 3.82 | 3.68 | 11.26 | 4.48 | info | info |
| default | appwrite_tag_p99_ms_c200 | ms | 1.07 | 0.959 | 4.13 | 0.927 | info | info |
| default | appwrite_tag_p99_ms_c500 | ms | 2.67 | 2.3 | 9.98 | 2.3 | info | info |
| default | cad_cad_deleted_pct_c200 | % | 3.78 | 2.22 | 5.23 | 2.69 | info | info |
| default | cad_cad_deleted_pct_c500 | % | 3.65 | 2.16 | 5.34 | 2.58 | info | info |
| default | cad_ops_c200 | ops/s | 176,543 | 299,498 | 127,439 | 247,935 | rel: >= 222,526 (10% under 247,252, recorded 247,935 scaled by host speed 1.00x (group))<br>vs_redis: 0.43x Redis <= 0.714x | pass<br>pass |
| default | cad_ops_c500 | ops/s | 182,573 | 309,549 | 124,255 | 258,536 | rel: >= 232,042 (10% under 257,824, recorded 258,536 scaled by host speed 1.00x (group))<br>vs_redis: 0.40x Redis <= 0.714x | pass<br>pass |
| default | cad_p50_ms_c200 | ms | 1.13 | 0.663 | 1.53 | 0.791 | info | info |
| default | cad_p50_ms_c500 | ms | 2.73 | 1.61 | 3.92 | 1.91 | info | info |
| default | cad_p999_ms_c200 | ms | 1.86 | 1.05 | 3.26 | 1.89 | info | info |
| default | cad_p999_ms_c500 | ms | 4.42 | 3.06 | 8.64 | 4.25 | info | info |
| default | cad_p99_ms_c200 | ms | 1.6 | 0.775 | 3.06 | 1.46 | info | info |
| default | cad_p99_ms_c500 | ms | 3.79 | 1.85 | 7.52 | 3.28 | info | info |
| default | cad_tag_cad_deleted_pct_c200 | % | 2.36 | 2.14 | 5.25 | 2.1 | info | info |
| default | cad_tag_cad_deleted_pct_c500 | % | 2.35 | 2.12 | 5.42 | 2.1 | info | info |
| default | cad_tag_ops_c200 | ops/s | 282,030 | 310,818 | 126,954 | 316,963 | rel: >= 284,481 (10% under 316,090, recorded 316,963 scaled by host speed 1.00x (group))<br>vs_redis: 0.41x Redis <= 0.556x | pass<br>pass |
| default | cad_tag_ops_c500 | ops/s | 283,195 | 313,722 | 123,794 | 318,944 | rel: >= 286,259 (10% under 318,066, recorded 318,944 scaled by host speed 1.00x (group))<br>vs_redis: 0.39x Redis <= 0.556x | pass<br>pass |
| default | cad_tag_p50_ms_c200 | ms | 0.703 | 0.639 | 1.53 | 0.631 | info | info |
| default | cad_tag_p50_ms_c500 | ms | 1.75 | 1.59 | 3.95 | 1.56 | info | info |
| default | cad_tag_p999_ms_c200 | ms | 1.22 | 0.983 | 3.29 | 1.03 | info | info |
| default | cad_tag_p999_ms_c500 | ms | 4.67 | 4.51 | 8.57 | 4.86 | info | info |
| default | cad_tag_p99_ms_c200 | ms | 0.815 | 0.751 | 3.07 | 0.727 | info | info |
| default | cad_tag_p99_ms_c500 | ms | 2.11 | 1.79 | 7.62 | 1.81 | info | info |
| default | nextcloud_cad_deleted_pct_c200 | % | 34.20 | 30.74 | 42.85 | 31.02 | info | info |
| default | nextcloud_cad_deleted_pct_c500 | % | 34.02 | 31.60 | 45.27 | 31.33 | info | info |
| default | nextcloud_noscript_ops_c200 | ops/s | 307,730 | 334,432 | 155,208 | 305,409 | rel: >= 274,111 (10% under 304,568, recorded 305,409 scaled by host speed 1.00x (group))<br>vs_redis: 0.46x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_noscript_ops_c500 | ops/s | 280,138 | 317,459 | 147,908 | 291,432 | rel: >= 261,566 (10% under 290,629, recorded 291,432 scaled by host speed 1.00x (group))<br>vs_redis: 0.47x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_noscript_p50_ms_c200 | ms | 0.599 | 0.559 | 1.25 | 0.615 | info | info |
| default | nextcloud_noscript_p50_ms_c500 | ms | 1.7 | 1.53 | 3.31 | 1.67 | info | info |
| default | nextcloud_noscript_p999_ms_c200 | ms | 1.27 | 1.17 | 2.75 | 1.33 | info | info |
| default | nextcloud_noscript_p999_ms_c500 | ms | 5.6 | 5.21 | 7.33 | 5.28 | info | info |
| default | nextcloud_noscript_p99_ms_c200 | ms | 0.951 | 0.871 | 2.51 | 0.967 | info | info |
| default | nextcloud_noscript_p99_ms_c500 | ms | 2.72 | 2.37 | 6.08 | 2.58 | info | info |
| default | nextcloud_ops_c200 | ops/s | 251,997 | 330,041 | 151,176 | 323,553 | rel: >= 290,396 (10% under 322,662, recorded 323,553 scaled by host speed 1.00x (group))<br>vs_redis: 0.46x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_ops_c500 | ops/s | 255,603 | 305,748 | 135,235 | 313,767 | rel: >= 281,612 (10% under 312,902, recorded 313,767 scaled by host speed 1.00x (group))<br>vs_redis: 0.44x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_p50_ms_c200 | ms | 0.559 | 0.543 | 1.29 | 0.607 | info | info |
| default | nextcloud_p50_ms_c500 | ms | 1.44 | 1.56 | 3.6 | 1.53 | info | info |
| default | nextcloud_p999_ms_c200 | ms | 12.35 | 1.28 | 2.86 | 1.81 | info | info |
| default | nextcloud_p999_ms_c500 | ms | 21.89 | 5.92 | 8.45 | 6.01 | info | info |
| default | nextcloud_p99_ms_c200 | ms | 5.47 | 0.879 | 2.56 | 0.887 | rel: <= 1.89 (50% over 0.887, +1)<br>vs_redis: 0.34x Redis <= 0.75x | pass<br>pass |
| default | nextcloud_p99_ms_c500 | ms | 12.03 | 2.53 | 6.46 | 2.46 | rel: <= 3.69 (50% over 2.46, +1)<br>vs_redis: 0.39x Redis <= 0.75x | pass<br>pass |
| default | nextcloud_p99_over_noscript_c200 | x | 5.75 | 1.01 | 1.02 | 0.917 | bound: <= 2 | pass |
| default | nextcloud_p99_over_noscript_c500 | x | 4.42 | 1.07 | 1.06 | 0.957 | bound: <= 2 | pass |
| default | superset_cad_deleted_pct_c200 | % | 52.57 | 51.84 | 45.95 | 52.73 | info | info |
| default | superset_cad_deleted_pct_c500 | % | 51.20 | 50.54 | 43.30 | 51.56 | info | info |
| default | superset_ops_c200 | ops/s | 105,677 | 99,098 | 56,124 | 111,666 | rel: >= 100,222 (10% under 111,358, recorded 111,666 scaled by host speed 1.00x (group))<br>vs_redis: 0.57x Redis <= 0.833x | **FAIL** |
| default | superset_ops_c500 | ops/s | 90,976 | 83,878 | 45,337 | 96,888 | rel: >= 86,959 (10% under 96,621, recorded 96,888 scaled by host speed 1.00x (group))<br>vs_redis: 0.54x Redis <= 0.833x | **FAIL** |
| default | superset_p50_ms_c200 | ms | 1.8 | 2.01 | 3.55 | 1.77 | info | info |
| default | superset_p50_ms_c500 | ms | 5.34 | 5.92 | 11.01 | 5.12 | info | info |
| default | superset_p999_ms_c200 | ms | 24.06 | 4.48 | 7.52 | 4.05 | info | info |
| default | superset_p999_ms_c500 | ms | 29.95 | 14.72 | 23.30 | 11.90 | info | info |
| default | superset_p99_ms_c200 | ms | 5.76 | 2.93 | 6.69 | 2.67 | rel: <= 4.01 (50% over 2.67, +1)<br>vs_redis: 0.44x Redis <= 0.75x | pass<br>pass |
| default | superset_p99_ms_c500 | ms | 11.52 | 9.47 | 18.05 | 8.51 | rel: <= 12.77 (50% over 8.51, +1)<br>vs_redis: 0.52x Redis <= 0.75x | pass<br>pass |

## 43-slab-churn

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| b100-c10 | load_rss_mib | MiB | 155.6 | 157.2 | 178.7 | 156.5 | info | info |
| b100-c10 | load_used_mib | MiB | 141.6 | 141.6 | 159.2 | 141.6 | info | info |
| b100-c10 | peak_rss_mib | MiB | 180.5 | 182.0 | 178.7 | 182.9 | info | info |
| b100-c10 | peak_vs_off | x | 1 | 1.07 | 1 | 1.04 | bound: <= 1.07 | **FAIL** |
| b100-c10 | peak_x_load | x | 1.16 | 1.16 | 1 | 1.17 | rel: <= 1.23 (5% over 1.17) | pass |
| b100-c10 | peak_x_load_off | x | 1.16 | 1.08 | 1 | 1.12 | info | info |
| b100-c10 | settled_rss_mib | MiB | 180.5 | 160.0 | 173.8 | 160.8 | rel: <= 168.8 (5% over 160.8) | pass |
| b100-c10 | settled_used_mib | MiB | 141.7 | 141.7 | 160.2 | 141.7 | info | info |
| b100-c10 | settled_x_load | x | 1.16 | 1.02 | 0.973 | 1.03 | rel: <= 1.08 (5% over 1.03)<br>bound: <= 1.08 | pass<br>pass |
| b100-c20 | load_rss_mib | MiB | 155.2 | 156.3 | 178.9 | 157.5 | info | info |
| b100-c20 | load_used_mib | MiB | 141.6 | 141.6 | 159.2 | 141.6 | info | info |
| b100-c20 | peak_rss_mib | MiB | 183.6 | 189.6 | 178.9 | 184.5 | info | info |
| b100-c20 | peak_vs_off | x | 1.02 | 1.05 | 0.993 | 1.02 | bound: <= 1.07 | pass |
| b100-c20 | peak_x_load | x | 1.18 | 1.21 | 1 | 1.17 | rel: <= 1.23 (5% over 1.17) | pass |
| b100-c20 | peak_x_load_off | x | 1.16 | 1.15 | 1.01 | 1.15 | info | info |
| b100-c20 | settled_rss_mib | MiB | 178.9 | 164.3 | 174.7 | 165.1 | rel: <= 173.3 (5% over 165.1) | pass |
| b100-c20 | settled_used_mib | MiB | 141.7 | 141.7 | 160.9 | 141.7 | info | info |
| b100-c20 | settled_x_load | x | 1.15 | 1.05 | 0.976 | 1.05 | rel: <= 1.1 (5% over 1.05)<br>bound: <= 1.08 | pass<br>pass |
| kb1-c10 | load_rss_mib | MiB | 1,043 | 1,044 | 1,302 | 1,045 | info | info |
| kb1-c10 | load_used_mib | MiB | 1,027 | 1,027 | 1,273 | 1,027 | info | info |
| kb1-c10 | peak_rss_mib | MiB | 1,195 | 1,205 | 1,303 | 1,206 | info | info |
| kb1-c10 | peak_vs_off | x | 1 | 1.01 | 1 | 1.01 | bound: <= 1.07 | pass |
| kb1-c10 | peak_x_load | x | 1.15 | 1.15 | 1 | 1.15 | rel: <= 1.21 (5% over 1.15) | pass |
| kb1-c10 | peak_x_load_off | x | 1.15 | 1.14 | 1 | 1.14 | info | info |
| kb1-c10 | settled_rss_mib | MiB | 1,195 | 1,076 | 1,299 | 1,079 | rel: <= 1,133 (5% over 1,079) | pass |
| kb1-c10 | settled_used_mib | MiB | 1,027 | 1,027 | 1,274 | 1,027 | info | info |
| kb1-c10 | settled_x_load | x | 1.15 | 1.03 | 0.998 | 1.03 | rel: <= 1.08 (5% over 1.03)<br>bound: <= 1.07 | pass<br>pass |
| kb1-c20 | load_rss_mib | MiB | 1,044 | 1,043 | 1,302 | 1,045 | info | info |
| kb1-c20 | load_used_mib | MiB | 1,027 | 1,027 | 1,273 | 1,027 | info | info |
| kb1-c20 | peak_rss_mib | MiB | 1,319 | 1,192 | 1,304 | 1,193 | info | info |
| kb1-c20 | peak_vs_off | x | 1.12 | 1.01 | 1 | 1.01 | bound: <= 1.07 | pass |
| kb1-c20 | peak_x_load | x | 1.26 | 1.14 | 1 | 1.14 | rel: <= 1.2 (5% over 1.14) | pass |
| kb1-c20 | peak_x_load_off | x | 1.13 | 1.13 | 1 | 1.13 | info | info |
| kb1-c20 | settled_rss_mib | MiB | 1,146 | 1,080 | 1,300 | 1,099 | rel: <= 1,154 (5% over 1,099) | pass |
| kb1-c20 | settled_used_mib | MiB | 1,027 | 1,027 | 1,275 | 1,027 | info | info |
| kb1-c20 | settled_x_load | x | 1.1 | 1.03 | 0.998 | 1.05 | rel: <= 1.1 (5% over 1.05)<br>bound: <= 1.07 | pass<br>pass |
| mixed-c10 | load_rss_mib | MiB | 970.9 | 979.9 | 1,056 | 973.8 | info | info |
| mixed-c10 | load_used_mib | MiB | 954.9 | 963.2 | 1,032 | 954.9 | info | info |
| mixed-c10 | peak_rss_mib | MiB | 1,017 | 1,004 | 1,063 | 1,009 | info | info |
| mixed-c10 | peak_x_load | x | 1.05 | 1.02 | 1.01 | 1.04 | rel: <= 1.14 (10% over 1.04) | pass |
| mixed-c10 | settled_rss_mib | MiB | 1,017 | 1,004 | 1,055 | 1,009 | rel: <= 1,060 (5% over 1,009) | pass |
| mixed-c10 | settled_used_mib | MiB | 953.4 | 961.7 | 1,030 | 953.4 | info | info |
| mixed-c10 | settled_x_load | x | 1.05 | 1.02 | 1 | 1.04 | rel: <= 1.09 (5% over 1.04) | pass |
| mixed-c20 | load_rss_mib | MiB | 970.6 | 979.9 | 1,056 | 973.9 | info | info |
| mixed-c20 | load_used_mib | MiB | 954.9 | 963.2 | 1,032 | 954.9 | info | info |
| mixed-c20 | peak_rss_mib | MiB | 1,030 | 1,019 | 1,075 | 992.6 | info | info |
| mixed-c20 | peak_x_load | x | 1.06 | 1.04 | 1.02 | 1.02 | rel: <= 1.12 (10% over 1.02) | pass |
| mixed-c20 | settled_rss_mib | MiB | 1,030 | 1,019 | 1,056 | 992.6 | rel: <= 1,042 (5% over 992.6) | pass |
| mixed-c20 | settled_used_mib | MiB | 953.7 | 962.0 | 1,030 | 953.7 | info | info |
| mixed-c20 | settled_x_load | x | 1.06 | 1.04 | 1 | 1.02 | rel: <= 1.07 (5% over 1.02) | pass |
| pass-latency | get_ops_per_s_pass | ops/s | 157,758 | 169,818 | - | 154,320 | info | info |
| pass-latency | get_p999_ms | ms | 0.619 | 0.631 | - | 0.627 | rel: <= 0.827 (25% over 0.627, +0.2) | pass |
| pass-latency | get_p99_excess_ms | ms | -0.232 | -0.203 | - | -0.228 | bound: <= 0.2 | pass |
| pass-latency | get_p99_idle_ms | ms | 0.471 | 0.431 | - | 0.479 | info | info |
| pass-latency | get_p99_ms | ms | 0.475 | 0.439 | - | 0.487 | rel: <= 0.687 (25% over 0.487, +0.2) | pass |
| pass-latency | get_p99_pass_over_idle | x | 1.01 | 1.02 | - | 1.02 | info | info |
| pass-latency | pass_s | s | 6.77 | 13.93 | - | 18.91 | info | info |
| pass-latency | set_ops_per_s_pass | ops/s | 157,764 | 169,822 | - | 154,322 | info | info |
| pass-latency | set_p999_ms | ms | 0.671 | 0.591 | - | 0.671 | rel: <= 0.871 (25% over 0.671, +0.2) | pass |
| pass-latency | set_p99_excess_ms | ms | -0.232 | -0.207 | - | -0.232 | bound: <= 0.2 | pass |
| pass-latency | set_p99_idle_ms | ms | 0.475 | 0.431 | - | 0.479 | info | info |
| pass-latency | set_p99_ms | ms | 0.483 | 0.439 | - | 0.487 | rel: <= 0.687 (25% over 0.487, +0.2) | pass |
| pass-latency | set_p99_pass_over_idle | x | 1.02 | 1.02 | - | 1.02 | info | info |
| snapshot | bgsave_rss_mib | MiB | 2,287 | 2,285 | 2,584 | 2,289 | info | info |
| snapshot | final_rss_mib | MiB | 2,293 | 2,162 | 2,584 | 2,208 | rel: <= 2,319 (5% over 2,208) | pass |
| snapshot | final_used_mib | MiB | 2,052 | 2,053 | 2,545 | 2,053 | info | info |
| snapshot | final_x_used | x | 1.12 | 1.05 | 1.01 | 1.08 | rel: <= 1.13 (5% over 1.08) | pass |
| snapshot | load_rss_mib | MiB | 2,072 | 2,071 | 2,588 | 2,074 | info | info |
| snapshot | peak_rss_mib | MiB | 2,714 | 2,848 | 2,610 | 2,564 | info | info |
| snapshot | rewrite_rss_mib | MiB | 2,293 | 2,163 | 2,586 | 2,210 | info | info |

## 44-vector-sets-hnsw

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| glove100_100k | bytes_per_vector | B | 495.8 | 547.8 | 869.4 | 547.9 | rel: <= 575.3 (5% over 547.9) | pass |
| glove100_100k | graph_ready_s | s | 0.0001 | 0.156 | 0.0002 | 0.21 | info | info |
| glove100_100k | recall_at_10 | ratio | 1 | 0.894 | 0.873 | 0.896 | rel: >= 0.878 (2% under 0.896)<br>vs_redis: 0.98x Redis <= 1.0101x | pass<br>pass |
| glove100_100k | vadd_per_s | VADD/s | 300,041 | 15,495 | 2,334 | 13,500 | rel: >= 12,635 (10% under 14,039, recorded 13,500 scaled by host speed 1.04x (group)) | pass |
| glove100_100k | vsim_p50_ms_c1 | ms | 11.96 | 0.3 | 0.581 | 0.347 | info | info |
| glove100_100k | vsim_p50_ms_c50 | ms | 148.2 | 3.1 | 6.37 | 3.56 | info | info |
| glove100_100k | vsim_p50_ms_c8 | ms | 24.16 | 0.542 | 1.1 | 0.628 | info | info |
| glove100_100k | vsim_p99_ms_c1 | ms | 12.54 | 0.356 | 0.796 | 0.454 | info | info |
| glove100_100k | vsim_p99_ms_c50 | ms | 160.3 | 3.77 | 11.34 | 4.21 | info | info |
| glove100_100k | vsim_p99_ms_c8 | ms | 37.22 | 0.953 | 2.21 | 1.07 | info | info |
| glove100_100k | vsim_qps_c1 | q/s | 83.60 | 3,328 | 1,709 | 2,815 | rel: >= 2,488 (15% under 2,927, recorded 2,815 scaled by host speed 1.04x (group))<br>vs_redis: 0.51x Redis <= 1.2x | pass<br>pass |
| glove100_100k | vsim_qps_c50 | q/s | 331.6 | 16,223 | 7,656 | 14,211 | rel: >= 12,562 (15% under 14,779, recorded 14,211 scaled by host speed 1.04x (group))<br>vs_redis: 0.47x Redis <= 1.15x | pass<br>pass |
| glove100_100k | vsim_qps_c8 | q/s | 330.2 | 13,608 | 6,708 | 12,097 | rel: >= 10,693 (15% under 12,580, recorded 12,097 scaled by host speed 1.04x (group))<br>vs_redis: 0.49x Redis <= 1.15x | pass<br>pass |
| laion768_100k | bytes_per_vector | B | 3,168 | 1,254 | 1,526 | 1,253 | rel: <= 1,316 (5% over 1,253) | pass |
| laion768_100k | graph_ready_s | s | 0.0001 | 0.312 | 0.0001 | 0.365 | info | info |
| laion768_100k | recall_at_10 | ratio | 0.998 | 0.969 | 0.97 | 0.969 | rel: >= 0.95 (2% under 0.969)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| laion768_100k | vadd_per_s | VADD/s | 130,595 | 12,065 | 1,750 | 9,848 | rel: >= 9,128 (10% under 10,143, recorded 9,848 scaled by host speed 1.03x (group)) | pass |
| laion768_100k | vsim_p50_ms_c1 | ms | 39.22 | 0.461 | 0.632 | 0.492 | info | info |
| laion768_100k | vsim_p50_ms_c50 | ms | 513.1 | 4.65 | 7.74 | 5.28 | info | info |
| laion768_100k | vsim_p50_ms_c8 | ms | 79.11 | 0.784 | 1.27 | 0.909 | info | info |
| laion768_100k | vsim_p99_ms_c1 | ms | 41.37 | 0.597 | 0.9 | 0.629 | info | info |
| laion768_100k | vsim_p99_ms_c50 | ms | 531.3 | 5.68 | 13.72 | 6.27 | info | info |
| laion768_100k | vsim_p99_ms_c8 | ms | 122.3 | 1.35 | 2.53 | 1.61 | info | info |
| laion768_100k | vsim_qps_c1 | q/s | 25.42 | 2,180 | 1,568 | 2,052 | rel: >= 1,796 (15% under 2,113, recorded 2,052 scaled by host speed 1.03x (group))<br>vs_redis: 0.72x Redis <= 1.2x | pass<br>pass |
| laion768_100k | vsim_qps_c50 | q/s | 97.40 | 10,869 | 6,322 | 9,493 | rel: >= 8,311 (15% under 9,777, recorded 9,493 scaled by host speed 1.03x (group))<br>vs_redis: 0.58x Redis <= 1.15x | pass<br>pass |
| laion768_100k | vsim_qps_c8 | q/s | 100.5 | 9,612 | 5,818 | 8,305 | rel: >= 7,271 (15% under 8,554, recorded 8,305 scaled by host speed 1.03x (group))<br>vs_redis: 0.61x Redis <= 1.15x | pass<br>pass |
| laion768_100k_noquant | bytes_per_vector | B | 3,168 | 3,564 | 3,829 | 3,564 | rel: <= 3,742 (5% over 3,564)<br>vs_redis: 0.93x Redis <= 1x | pass<br>pass |
| laion768_100k_noquant | graph_ready_s | s | 0.0001 | 0.781 | 0.0001 | 0.787 | info | info |
| laion768_100k_noquant | recall_at_10 | ratio | 0.998 | 0.992 | 0.988 | 0.992 | rel: >= 0.972 (2% under 0.992)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| laion768_100k_noquant | vadd_per_s | VADD/s | 144,038 | 5,036 | 1,029 | 4,849 | rel: >= 4,567 (10% under 5,074, recorded 4,849 scaled by host speed 1.05x (group)) | pass |
| laion768_100k_noquant | vsim_p50_ms_c1 | ms | 38.37 | 0.705 | 0.786 | 0.753 | info | info |
| laion768_100k_noquant | vsim_p50_ms_c50 | ms | 499.7 | 8.7 | 9.84 | 8.98 | info | info |
| laion768_100k_noquant | vsim_p50_ms_c8 | ms | 78.08 | 1.38 | 1.61 | 1.49 | info | info |
| laion768_100k_noquant | vsim_p99_ms_c1 | ms | 49.55 | 0.961 | 1.05 | 1.02 | info | info |
| laion768_100k_noquant | vsim_p99_ms_c50 | ms | 970.9 | 10.13 | 17.64 | 10.57 | info | info |
| laion768_100k_noquant | vsim_p99_ms_c8 | ms | 121.1 | 1.87 | 3.1 | 2.68 | info | info |
| laion768_100k_noquant | vsim_qps_c1 | q/s | 25.51 | 1,429 | 1,275 | 1,333 | rel: >= 1,186 (15% under 1,395, recorded 1,333 scaled by host speed 1.05x (group))<br>vs_redis: 0.89x Redis <= 1.2x | pass<br>pass |
| laion768_100k_noquant | vsim_qps_c50 | q/s | 101.6 | 5,819 | 4,944 | 5,590 | rel: >= 4,972 (15% under 5,850, recorded 5,590 scaled by host speed 1.05x (group))<br>vs_redis: 0.85x Redis <= 1.15x | pass<br>pass |
| laion768_100k_noquant | vsim_qps_c8 | q/s | 102.0 | 5,835 | 4,653 | 5,173 | rel: >= 4,601 (15% under 5,413, recorded 5,173 scaled by host speed 1.05x (group))<br>vs_redis: 0.80x Redis <= 1.15x | pass<br>pass |
| sift128_100k | bytes_per_vector | B | 607.7 | 611.4 | 885.2 | 612.2 | rel: <= 642.8 (5% over 612.2) | pass |
| sift128_100k | graph_ready_s | s | 0.0001 | 0.0531 | 0.0001 | 0.105 | info | info |
| sift128_100k | recall_at_10 | ratio | 1 | 0.975 | 0.973 | 0.976 | rel: >= 0.956 (2% under 0.976)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| sift128_100k | vadd_per_s | VADD/s | 256,534 | 20,791 | 3,773 | 18,853 | rel: >= 16,653 (10% under 18,504, recorded 18,853 scaled by host speed 0.98x (group)) | pass |
| sift128_100k | vsim_p50_ms_c1 | ms | 12.98 | 0.275 | 0.466 | 0.294 | info | info |
| sift128_100k | vsim_p50_ms_c50 | ms | 162.6 | 2.66 | 5.63 | 2.96 | info | info |
| sift128_100k | vsim_p50_ms_c8 | ms | 25.99 | 0.47 | 0.978 | 0.522 | info | info |
| sift128_100k | vsim_p99_ms_c1 | ms | 13.73 | 0.349 | 0.575 | 0.341 | info | info |
| sift128_100k | vsim_p99_ms_c50 | ms | 176.2 | 3.25 | 10.03 | 3.57 | info | info |
| sift128_100k | vsim_p99_ms_c8 | ms | 40.23 | 0.855 | 1.82 | 0.698 | info | info |
| sift128_100k | vsim_qps_c1 | q/s | 76.99 | 3,623 | 2,145 | 3,408 | rel: >= 2,843 (15% under 3,345, recorded 3,408 scaled by host speed 0.98x (group))<br>vs_redis: 0.59x Redis <= 1.2x | pass<br>pass |
| sift128_100k | vsim_qps_c50 | q/s | 306.5 | 18,767 | 8,637 | 16,855 | rel: >= 14,061 (15% under 16,542, recorded 16,855 scaled by host speed 0.98x (group))<br>vs_redis: 0.46x Redis <= 1.15x | pass<br>pass |
| sift128_100k | vsim_qps_c8 | q/s | 306.9 | 15,826 | 7,781 | 15,264 | rel: >= 12,734 (15% under 14,981, recorded 15,264 scaled by host speed 0.98x (group))<br>vs_redis: 0.49x Redis <= 1.15x | pass<br>pass |
| sift128_100k_default | bytes_per_vector | B | 607.7 | 997.4 | 885.8 | 997.3 | rel: <= 1,047 (5% over 997.3) | pass |
| sift128_100k_default | graph_ready_s | s | 0.0001 | 0.158 | 0.0001 | 0.21 | info | info |
| sift128_100k_default | recall_at_10 | ratio | 1 | 0.998 | 0.973 | 0.998 | rel: >= 0.978 (2% under 0.998)<br>vs_redis: 0.97x Redis <= 1.0101x | pass<br>pass |
| sift128_100k_default | vadd_per_s | VADD/s | 291,499 | 17,942 | 4,009 | 15,201 | rel: >= 14,163 (10% under 15,737, recorded 15,201 scaled by host speed 1.04x (group)) | pass |
| sift128_100k_default | vsim_p50_ms_c1 | ms | 11.74 | 0.335 | 0.474 | 0.386 | info | info |
| sift128_100k_default | vsim_p50_ms_c50 | ms | 145.6 | 3.44 | 5.96 | 3.95 | info | info |
| sift128_100k_default | vsim_p50_ms_c8 | ms | 23.83 | 0.59 | 1.01 | 0.69 | info | info |
| sift128_100k_default | vsim_p99_ms_c1 | ms | 12.70 | 0.398 | 0.589 | 0.49 | info | info |
| sift128_100k_default | vsim_p99_ms_c50 | ms | 157.4 | 4.21 | 10.50 | 4.56 | info | info |
| sift128_100k_default | vsim_p99_ms_c8 | ms | 36.80 | 0.792 | 1.88 | 1.14 | info | info |
| sift128_100k_default | vsim_qps_c1 | q/s | 85.08 | 3,011 | 2,113 | 2,603 | rel: >= 2,291 (15% under 2,695, recorded 2,603 scaled by host speed 1.04x (group))<br>vs_redis: 0.70x Redis <= 1.2x | pass<br>pass |
| sift128_100k_default | vsim_qps_c50 | q/s | 333.6 | 14,470 | 8,185 | 12,691 | rel: >= 11,167 (15% under 13,138, recorded 12,691 scaled by host speed 1.04x (group))<br>vs_redis: 0.57x Redis <= 1.15x | pass<br>pass |
| sift128_100k_default | vsim_qps_c8 | q/s | 334.8 | 13,539 | 7,545 | 10,929 | rel: >= 9,617 (15% under 11,314, recorded 10,929 scaled by host speed 1.04x (group))<br>vs_redis: 0.56x Redis <= 1.15x | pass<br>pass |
| sift128_100k_noquant | bytes_per_vector | B | 607.7 | 997.5 | 1,269 | 997.4 | rel: <= 1,047 (5% over 997.4)<br>vs_redis: 0.79x Redis <= 1x | pass<br>pass |
| sift128_100k_noquant | graph_ready_s | s | 0.0001 | 0.157 | 0.0002 | 0.105 | info | info |
| sift128_100k_noquant | recall_at_10 | ratio | 1 | 0.999 | 0.994 | 0.998 | rel: >= 0.978 (2% under 0.998)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| sift128_100k_noquant | vadd_per_s | VADD/s | 280,043 | 17,429 | 3,522 | 14,781 | rel: >= 13,285 (10% under 14,761, recorded 14,781 scaled by host speed 1.00x (group)) | pass |
| sift128_100k_noquant | vsim_p50_ms_c1 | ms | 12.51 | 0.345 | 0.437 | 0.384 | info | info |
| sift128_100k_noquant | vsim_p50_ms_c50 | ms | 157.5 | 3.63 | 5.66 | 3.89 | info | info |
| sift128_100k_noquant | vsim_p50_ms_c8 | ms | 24.99 | 0.625 | 1 | 0.664 | info | info |
| sift128_100k_noquant | vsim_p99_ms_c1 | ms | 13.15 | 0.413 | 0.548 | 0.46 | info | info |
| sift128_100k_noquant | vsim_p99_ms_c50 | ms | 168.9 | 4.37 | 10.03 | 4.59 | info | info |
| sift128_100k_noquant | vsim_p99_ms_c8 | ms | 38.62 | 1.05 | 1.99 | 0.907 | info | info |
| sift128_100k_noquant | vsim_qps_c1 | q/s | 79.86 | 2,913 | 2,282 | 2,625 | rel: >= 2,228 (15% under 2,621, recorded 2,625 scaled by host speed 1.00x (group))<br>vs_redis: 0.78x Redis <= 1.2x | pass<br>pass |
| sift128_100k_noquant | vsim_qps_c50 | q/s | 319.2 | 13,809 | 8,597 | 12,843 | rel: >= 10,902 (15% under 12,826, recorded 12,843 scaled by host speed 1.00x (group))<br>vs_redis: 0.62x Redis <= 1.15x | pass<br>pass |
| sift128_100k_noquant | vsim_qps_c8 | q/s | 319.8 | 12,064 | 7,534 | 12,003 | rel: >= 10,189 (15% under 11,987, recorded 12,003 scaled by host speed 1.00x (group))<br>vs_redis: 0.62x Redis <= 1.15x | pass<br>pass |
| sift128_10k | bytes_per_vector | B | 632.3 | 712.0 | 885.0 | 701.9 | rel: <= 737.0 (5% over 701.9) | pass |
| sift128_10k | graph_ready_s | s | 0.0001 | 0.103 | 0.0001 | 0.153 | info | info |
| sift128_10k | recall_at_10 | ratio | 1 | 0.982 | 0.982 | 0.982 | rel: >= 0.962 (2% under 0.982)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| sift128_10k | vadd_per_s | VADD/s | 147,774 | 34,378 | 8,311 | 29,779 | rel: >= 26,801 (10% under 29,779, host speed 1.00x (group)) | pass |
| sift128_10k | vsim_p50_ms_c1 | ms | 0.623 | 0.207 | 0.321 | 0.238 | info | info |
| sift128_10k | vsim_p50_ms_c50 | ms | 7.26 | 1.91 | 4.62 | 2.17 | info | info |
| sift128_10k | vsim_p50_ms_c8 | ms | 1.22 | 0.34 | 0.779 | 0.395 | info | info |
| sift128_10k | vsim_p99_ms_c1 | ms | 0.72 | 0.244 | 0.445 | 0.303 | info | info |
| sift128_10k | vsim_p99_ms_c50 | ms | 8.47 | 2.44 | 8.16 | 2.73 | info | info |
| sift128_10k | vsim_p99_ms_c8 | ms | 2.03 | 0.659 | 1.34 | 0.732 | info | info |
| sift128_10k | vsim_qps_c1 | q/s | 1,591 | 4,808 | 3,021 | 4,166 | rel: >= 3,541 (15% under 4,166, host speed 1.00x (group))<br>vs_redis: 0.63x Redis <= 1.2x | pass<br>pass |
| sift128_10k | vsim_qps_c50 | q/s | 6,817 | 26,028 | 10,498 | 22,907 | rel: >= 19,471 (15% under 22,907, host speed 1.00x (group))<br>vs_redis: 0.40x Redis <= 1.15x | pass<br>pass |
| sift128_10k | vsim_qps_c8 | q/s | 6,163 | 21,307 | 9,902 | 18,742 | rel: >= 15,931 (15% under 18,742, host speed 1.00x (group))<br>vs_redis: 0.46x Redis <= 1.15x | pass<br>pass |
| sift128_1m | bytes_per_vector | B | 665.1 | 754.4 | 885.4 | 754.3 | rel: <= 792.0 (5% over 754.3) | pass |
| sift128_1m | graph_ready_s | s | 0.0001 | 0.0128 | 0.0001 | 0.0137 | info | info |
| sift128_1m | recall_at_10 | ratio | 0.999 | 0.957 | 0.952 | 0.957 | rel: >= 0.938 (2% under 0.957)<br>vs_redis: 0.99x Redis <= 1.0101x | pass<br>pass |
| sift128_1m | vadd_per_s | VADD/s | 295,763 | 15,253 | 2,126 | 12,658 | rel: >= 11,495 (10% under 12,772, recorded 12,658 scaled by host speed 1.01x (group)) | pass |
| sift128_1m | vsim_p50_ms_c1 | ms | 148.7 | 0.345 | 0.546 | 0.393 | info | info |
| sift128_1m | vsim_p50_ms_c50 | ms | 1,766 | 3.43 | 6.62 | 4.09 | info | info |
| sift128_1m | vsim_p50_ms_c8 | ms | 310.9 | 0.596 | 1.1 | 0.72 | info | info |
| sift128_1m | vsim_p99_ms_c1 | ms | 155.8 | 0.399 | 0.681 | 0.462 | info | info |
| sift128_1m | vsim_p99_ms_c50 | ms | 4,929 | 4.11 | 11.60 | 4.79 | info | info |
| sift128_1m | vsim_p99_ms_c8 | ms | 493.7 | 1.03 | 2.22 | 1.25 | info | info |
| sift128_1m | vsim_qps_c1 | q/s | 6.72 | 2,915 | 1,836 | 2,565 | rel: >= 2,200 (15% under 2,588, recorded 2,565 scaled by host speed 1.01x (group))<br>vs_redis: 0.63x Redis <= 1.2x | pass<br>pass |
| sift128_1m | vsim_qps_c50 | q/s | 26.41 | 14,861 | 7,378 | 12,248 | rel: >= 10,504 (15% under 12,358, recorded 12,248 scaled by host speed 1.01x (group))<br>vs_redis: 0.50x Redis <= 1.15x | pass<br>pass |
| sift128_1m | vsim_qps_c8 | q/s | 25.62 | 12,643 | 6,645 | 10,387 | rel: >= 8,908 (15% under 10,480, recorded 10,387 scaled by host speed 1.01x (group))<br>vs_redis: 0.53x Redis <= 1.15x | pass<br>pass |

## 46-values-near-slab-limits

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| near-2k | cpu_step_2016_2028 | x | 1.04 | 1.02 | 1.01 | 1.01 | info | info |
| near-2k | cpu_us_1900 | us | 2.11 | 1.98 | 1.77 | 1.77 | info | info |
| near-2k | cpu_us_2000 | us | 2.12 | 1.99 | 1.77 | 1.79 | info | info |
| near-2k | cpu_us_2016 | us | 2.07 | 1.97 | 1.86 | 1.79 | info | info |
| near-2k | cpu_us_2028 | us | 2.18 | 2.05 | 1.9 | 1.81 | info | info |
| near-2k | cpu_us_2100 | us | 2.14 | 2.08 | 1.9 | 1.83 | info | info |
| near-2k | cpu_us_2200 | us | 2.2 | 2.11 | 1.99 | 1.94 | info | info |
| near-2k | rss_b_1900 | B | 2,035 | 2,044 | 2,191 | 2,035 | info | info |
| near-2k | rss_b_2000 | B | 2,101 | 2,104 | 2,191 | 2,106 | info | info |
| near-2k | rss_b_2016 | B | 2,101 | 2,104 | 2,192 | 2,105 | info | info |
| near-2k | rss_b_2028 | B | 2,168 | 2,151 | 2,189 | 2,152 | info | info |
| near-2k | rss_b_2100 | B | 2,236 | 2,198 | 2,658 | 2,201 | rel: <= 2,267 (3% over 2,201) | pass |
| near-2k | rss_b_2200 | B | 2,314 | 2,297 | 2,657 | 2,297 | info | info |
| near-2k | set_kops_1900 | kops | 1,680 | 1,736 | 565.3 | 1,868 | info | info |
| near-2k | set_kops_2000 | kops | 1,661 | 1,705 | 566.5 | 1,786 | info | info |
| near-2k | set_kops_2016 | kops | 1,667 | 1,683 | 536.8 | 1,763 | info | info |
| near-2k | set_kops_2028 | kops | 1,634 | 1,661 | 525.1 | 1,770 | info | info |
| near-2k | set_kops_2100 | kops | 1,661 | 1,636 | 526.2 | 1,788 | info | info |
| near-2k | set_kops_2200 | kops | 1,509 | 1,515 | 501.9 | 1,629 | info | info |
| near-2k | step_2016_2028 | x | 0.98 | 0.984 | 0.989 | 1.01 | bound: >= 0.97 | pass |
| near-2k | used_b_1900 | B | 1,967 | 1,967 | 2,106 | 1,967 | info | info |
| near-2k | used_b_2000 | B | 2,063 | 2,063 | 2,106 | 2,063 | info | info |
| near-2k | used_b_2016 | B | 2,063 | 2,063 | 2,106 | 2,063 | info | info |
| near-2k | used_b_2028 | B | 2,127 | 2,111 | 2,106 | 2,111 | info | info |
| near-2k | used_b_2100 | B | 2,191 | 2,159 | 2,618 | 2,159 | info | info |
| near-2k | used_b_2200 | B | 2,255 | 2,255 | 2,618 | 2,255 | info | info |
| near-2k | worst_overhead_pct | % | 2.71 | 2.95 | 18.87 | 2.46 | bound: <= 3 | pass |
| near-4k | cpu_step_4048_4056 | x | 1.09 | 1.07 | 1.03 | 1.08 | info | info |
| near-4k | cpu_step_4064_4072 | x | 1.14 | 1.06 | 1.01 | 1.06 | info | info |
| near-4k | cpu_step_4088_4100 | x | 1.04 | 1.05 | 1.06 | 1.02 | info | info |
| near-4k | cpu_us_3500 | us | 2.98 | 2.91 | 2.76 | 2.58 | info | info |
| near-4k | cpu_us_3600 | us | 3.27 | 3.01 | 2.78 | 2.67 | info | info |
| near-4k | cpu_us_3700 | us | 3.32 | 2.99 | 2.65 | 2.67 | info | info |
| near-4k | cpu_us_3800 | us | 3.27 | 3.04 | 2.72 | 2.68 | info | info |
| near-4k | cpu_us_3900 | us | 3.25 | 3.06 | 2.75 | 2.74 | info | info |
| near-4k | cpu_us_4000 | us | 3.24 | 3.09 | 2.8 | 2.76 | info | info |
| near-4k | cpu_us_4048 | us | 3.11 | 2.95 | 2.89 | 2.65 | info | info |
| near-4k | cpu_us_4056 | us | 3.34 | 3.16 | 2.93 | 2.87 | info | info |
| near-4k | cpu_us_4064 | us | 3.36 | 3.21 | 3.06 | 2.84 | info | info |
| near-4k | cpu_us_4072 | us | 3.69 | 3.39 | 3.03 | 2.98 | info | info |
| near-4k | cpu_us_4088 | us | 3.78 | 3.32 | 3.02 | 2.93 | info | info |
| near-4k | cpu_us_4100 | us | 4.01 | 3.47 | 3.23 | 2.99 | info | info |
| near-4k | cpu_us_4200 | us | 3.9 | 3.47 | 3.28 | 3.05 | info | info |
| near-4k | cpu_us_4300 | us | 3.9 | 3.52 | 3.24 | 3.08 | info | info |
| near-4k | cpu_us_4400 | us | 4.02 | 3.58 | 2.53 | 3.07 | info | info |
| near-4k | cpu_us_4500 | us | 3.93 | 3.54 | 2.51 | 3.12 | info | info |
| near-4k | rss_b_3500 | B | 3,683 | 3,586 | 3,681 | 3,589 | info | info |
| near-4k | rss_b_3600 | B | 3,899 | 3,749 | 4,299 | 3,749 | info | info |
| near-4k | rss_b_3700 | B | 3,905 | 3,829 | 4,300 | 3,832 | info | info |
| near-4k | rss_b_3800 | B | 3,900 | 3,912 | 4,300 | 3,915 | info | info |
| near-4k | rss_b_3900 | B | 4,144 | 4,001 | 4,299 | 4,003 | info | info |
| near-4k | rss_b_4000 | B | 4,145 | 4,094 | 4,299 | 4,094 | info | info |
| near-4k | rss_b_4048 | B | 4,146 | 4,141 | 4,300 | 4,140 | info | info |
| near-4k | rss_b_4056 | B | 4,141 | 4,141 | 4,299 | 4,139 | info | info |
| near-4k | rss_b_4064 | B | 4,141 | 4,139 | 4,300 | 4,142 | info | info |
| near-4k | rss_b_4072 | B | 4,192 | 4,187 | 4,301 | 4,190 | info | info |
| near-4k | rss_b_4088 | B | 4,190 | 4,190 | 4,301 | 4,184 | info | info |
| near-4k | rss_b_4100 | B | 4,211 | 4,285 | 5,234 | 4,287 | info | info |
| near-4k | rss_b_4200 | B | 4,309 | 4,389 | 5,233 | 4,393 | info | info |
| near-4k | rss_b_4300 | B | 4,402 | 4,482 | 5,233 | 4,484 | rel: <= 4,618 (3% over 4,484) | pass |
| near-4k | rss_b_4400 | B | 4,501 | 4,576 | 5,233 | 4,573 | info | info |
| near-4k | rss_b_4500 | B | 4,614 | 4,693 | 5,234 | 4,695 | info | info |
| near-4k | set_kops_3500 | kops | 1,195 | 1,216 | 362.1 | 1,269 | info | info |
| near-4k | set_kops_3600 | kops | 1,102 | 1,144 | 360.5 | 1,178 | info | info |
| near-4k | set_kops_3700 | kops | 1,098 | 1,143 | 376.1 | 1,169 | info | info |
| near-4k | set_kops_3800 | kops | 1,126 | 1,130 | 368.4 | 1,172 | info | info |
| near-4k | set_kops_3900 | kops | 1,127 | 1,135 | 364.5 | 1,171 | info | info |
| near-4k | set_kops_4000 | kops | 1,130 | 1,117 | 356.7 | 1,165 | info | info |
| near-4k | set_kops_4048 | kops | 1,139 | 1,124 | 346.2 | 1,173 | info | info |
| near-4k | set_kops_4056 | kops | 1,038 | 1,035 | 341.0 | 1,098 | info | info |
| near-4k | set_kops_4064 | kops | 1,048 | 1,034 | 328.1 | 1,091 | info | info |
| near-4k | set_kops_4072 | kops | 1,001 | 1,037 | 329.6 | 1,087 | info | info |
| near-4k | set_kops_4088 | kops | 982.8 | 1,043 | 330.5 | 1,075 | info | info |
| near-4k | set_kops_4100 | kops | 936.2 | 1,031 | 309.8 | 1,074 | info | info |
| near-4k | set_kops_4200 | kops | 942.1 | 1,024 | 305.9 | 1,085 | info | info |
| near-4k | set_kops_4300 | kops | 960.3 | 1,017 | 308.4 | 1,067 | info | info |
| near-4k | set_kops_4400 | kops | 935.3 | 1,002 | 394.8 | 1,074 | info | info |
| near-4k | set_kops_4500 | kops | 925.2 | 959.7 | 397.4 | 1,051 | info | info |
| near-4k | step_4048_4056 | x | 0.939 | 0.92 | 0.969 | 0.935 | info | info |
| near-4k | step_4064_4072 | x | 0.939 | 1.01 | 0.992 | 1 | rel: >= 0.97 (3% under 1) | pass |
| near-4k | step_4088_4100 | x | 0.986 | 0.988 | 0.936 | 0.988 | bound: >= 0.97 | pass |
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
| near-4k | worst_overhead_pct | % | 6.18 | 2.72 | 23.24 | 2.74 | bound: <= 3 | pass |
| near-max | cpu_step_26192_26208 | x | 1.02 | 0.994 | 1.01 | 0.973 | info | info |
| near-max | cpu_us_24000 | us | 20.82 | 20.57 | 9.4 | 18.89 | info | info |
| near-max | cpu_us_25000 | us | 15.63 | 16.06 | 9.67 | 13.92 | info | info |
| near-max | cpu_us_26000 | us | 17.35 | 17.11 | 9.86 | 14.86 | info | info |
| near-max | cpu_us_26192 | us | 16.22 | 15.93 | 10.11 | 14.51 | info | info |
| near-max | cpu_us_26208 | us | 16.47 | 15.89 | 10.12 | 14.08 | info | info |
| near-max | cpu_us_27000 | us | 16.47 | 16.42 | 10.07 | 14.39 | info | info |
| near-max | cpu_us_28000 | us | 16.50 | 16.16 | 12.02 | 14.18 | info | info |
| near-max | rss_b_24000 | B | 24,170 | 24,556 | 24,869 | 24,555 | info | info |
| near-max | rss_b_25000 | B | 25,169 | 25,757 | 28,986 | 25,761 | rel: <= 26,534 (3% over 25,761) | pass |
| near-max | rss_b_26000 | B | 26,179 | 26,395 | 28,986 | 26,390 | info | info |
| near-max | rss_b_26192 | B | 26,357 | 26,397 | 28,986 | 26,411 | info | info |
| near-max | rss_b_26208 | B | 26,374 | 26,406 | 28,984 | 26,400 | info | info |
| near-max | rss_b_27000 | B | 27,172 | 27,199 | 28,984 | 27,191 | info | info |
| near-max | rss_b_28000 | B | 28,172 | 28,200 | 28,984 | 28,197 | info | info |
| near-max | set_kops_24000 | kops | 191.0 | 193.1 | 106.2 | 210.1 | info | info |
| near-max | set_kops_25000 | kops | 253.6 | 245.9 | 103.6 | 282.3 | info | info |
| near-max | set_kops_26000 | kops | 228.3 | 231.4 | 101.4 | 261.3 | info | info |
| near-max | set_kops_26192 | kops | 244.3 | 248.9 | 98.50 | 270.8 | info | info |
| near-max | set_kops_26208 | kops | 239.8 | 248.6 | 98.52 | 279.9 | info | info |
| near-max | set_kops_27000 | kops | 240.5 | 239.7 | 99.19 | 273.9 | info | info |
| near-max | set_kops_28000 | kops | 236.7 | 243.8 | 83.27 | 272.1 | info | info |
| near-max | step_26192_26208 | x | 0.981 | 1.01 | 0.993 | 1.03 | bound: >= 0.97 | pass |
| near-max | used_b_24000 | B | 24,075 | 24,451 | 24,632 | 24,451 | info | info |
| near-max | used_b_25000 | B | 25,075 | 25,635 | 28,728 | 25,635 | info | info |
| near-max | used_b_26000 | B | 26,075 | 26,275 | 28,728 | 26,275 | info | info |
| near-max | used_b_26192 | B | 26,267 | 26,275 | 28,728 | 26,275 | info | info |
| near-max | used_b_26208 | B | 26,283 | 26,291 | 28,728 | 26,283 | info | info |
| near-max | used_b_27000 | B | 27,075 | 27,083 | 28,728 | 27,075 | info | info |
| near-max | used_b_28000 | B | 28,075 | 28,083 | 28,728 | 28,075 | info | info |
| near-max | worst_overhead_pct | % | 0.0551 | 2.24 | 12.47 | 2.28 | bound: <= 3 | pass |

## 47-bgsave-collections

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| hash | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| hash | bgsave_s | s | 4.49 | 6.85 | 5.66 | 4.69 | info | info |
| hash | cgroup_growth_mib | MiB | 1,312 | 653.7 | 600.1 | 656.7 | info | info |
| hash | dirty_peak_mib | MiB | 614.1 | 617.5 | 4.28 | 628.1 | info | info |
| hash | dump_mib | MiB | 641.2 | 641.2 | 549.6 | 641.2 | info | info |
| hash | growth_mib | MiB | 641.8 | 2.63 | 581.6 | 2.5 | bound: <= 128.0<br>rel: <= 18.50 (25% over 2.5, +16) | pass<br>pass |
| hash | idle_mib | MiB | 2,223 | 958.6 | 864.7 | 959.0 | rel: <= 1,007 (5% over 959.0) | pass |
| hash | peak_mib | MiB | 2,865 | 961.3 | 1,446 | 961.5 | info | info |
| hash | peak_x_idle | x | 1.29 | 1 | 1.67 | 1 | rel: <= 1.05 (5% over 1) | pass |
| hash | worst_write_ms | ms | 432.3 | 360.6 | 14.51 | 511.1 | rel: <= 766.7 (50% over 511.1, +10)<br>vs_v1_2_2: 0.83x v1.2.2 <= 1.3x | pass<br>pass |
| hash | writes | commands | 476,240 | 700,240 | 571,720 | 495,000 | info | info |
| zset | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| zset | bgsave_s | s | 3.6 | 3.63 | 2.59 | 3.28 | info | info |
| zset | cgroup_growth_mib | MiB | 940.4 | 459.9 | 354.9 | 468.3 | info | info |
| zset | dirty_peak_mib | MiB | 444.1 | 426.1 | 3.82 | 434.2 | info | info |
| zset | dump_mib | MiB | 458.1 | 458.1 | 412.2 | 458.1 | info | info |
| zset | growth_mib | MiB | 460.1 | 18.21 | 335.3 | 11.74 | bound: <= 128.0<br>rel: <= 27.74 (25% over 11.74, +16) | pass<br>pass |
| zset | idle_mib | MiB | 2,004 | 1,161 | 1,235 | 1,426 | rel: <= 1,498 (5% over 1,426) | pass |
| zset | peak_mib | MiB | 2,464 | 1,179 | 1,571 | 1,438 | info | info |
| zset | peak_x_idle | x | 1.23 | 1.02 | 1.27 | 1.01 | rel: <= 1.06 (5% over 1.01) | pass |
| zset | worst_write_ms | ms | 376.0 | 185.5 | 22.25 | 357.6 | rel: <= 536.4 (50% over 357.6, +10)<br>vs_v1_2_2: 0.49x v1.2.2 <= 1.3x | pass<br>pass |
| zset | writes | commands | 236,880 | 380,400 | 298,320 | 330,960 | info | info |

## 49-request-response

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio4 | c16_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio4 | c16_ops_per_s | ops/s | 117,946 | 118,021 | 113,632 | 117,094 | info | info |
| tokio4 | c16_p50_us | us | 130.0 | 130.0 | 136.0 | 131.0 | info | info |
| tokio4 | c16_p99_us | us | 158.0 | 158.0 | 168.0 | 160.0 | info | info |
| tokio4 | c16_server_cpus | cpus | 1.69 | 1.71 | 2.2 | 1.72 | info | info |
| tokio4 | c1_client_cpus | cpus | 0.674 | 0.681 | 0.44 | 0.685 | info | info |
| tokio4 | c1_ops_per_s | ops/s | 22,198 | 22,172 | 14,204 | 22,412 | info | info |
| tokio4 | c1_p50_us | us | 41.00 | 41.00 | 66.00 | 41.00 | info | info |
| tokio4 | c1_p99_us | us | 56.00 | 55.00 | 89.00 | 52.00 | info | info |
| tokio4 | c1_server_cpus | cpus | 0.302 | 0.298 | 0.477 | 0.301 | info | info |
| tokio4 | c48_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio4 | c48_ops_per_s | ops/s | 130,178 | 130,469 | 126,549 | 129,316 | vs_redis: 0.97x Redis <= 1.03x<br>rel: >= 118,033 (10% under 131,148, recorded 129,316 scaled by host speed 1.01x (host)) | pass<br>pass |
| tokio4 | c48_p50_us | us | 364.0 | 363.0 | 372.0 | 366.0 | info | info |
| tokio4 | c48_p99_us | us | 398.0 | 395.0 | 436.0 | 403.0 | info | info |
| tokio4 | c48_server_cpus | cpus | 1.86 | 1.87 | 2.33 | 1.89 | info | info |
| tokio4 | c4_client_cpus | cpus | 2.79 | 2.79 | 2.14 | 2.78 | info | info |
| tokio4 | c4_ops_per_s | ops/s | 61,495 | 61,271 | 47,479 | 61,406 | info | info |
| tokio4 | c4_p50_us | us | 58.00 | 58.00 | 79.00 | 58.00 | info | info |
| tokio4 | c4_p99_us | us | 87.00 | 88.00 | 101.0 | 88.00 | info | info |
| tokio4 | c4_server_cpus | cpus | 1.09 | 1.1 | 1.4 | 1.1 | info | info |
| tokio4 | c500_client_cpus | cpus | 4.01 | 4.01 | 4.01 | 4.01 | info | info |
| tokio4 | c500_ops_per_s | ops/s | 139,710 | 140,312 | 138,764 | 139,375 | vs_redis: 0.99x Redis <= 1.08x<br>rel: >= 127,215 (10% under 141,350, recorded 139,375 scaled by host speed 1.01x (host)) | pass<br>pass |
| tokio4 | c500_p50_us | us | 3,576 | 3,580 | 3,604 | 3,596 | info | info |
| tokio4 | c500_p99_us | us | 4,029 | 4,068 | 4,027 | 4,062 | info | info |
| tokio4 | c500_server_cpus | cpus | 2.02 | 2.02 | 2.35 | 2.05 | info | info |
| tokio8 | c16_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio8 | c16_ops_per_s | ops/s | 117,961 | 117,816 | 112,389 | 116,854 | info | info |
| tokio8 | c16_p50_us | us | 130.0 | 130.0 | 138.0 | 131.0 | info | info |
| tokio8 | c16_p99_us | us | 158.0 | 159.0 | 169.0 | 161.0 | info | info |
| tokio8 | c16_server_cpus | cpus | 1.68 | 1.71 | 2.19 | 1.71 | info | info |
| tokio8 | c1_client_cpus | cpus | 0.683 | 0.675 | 0.456 | 0.687 | info | info |
| tokio8 | c1_ops_per_s | ops/s | 22,086 | 22,296 | 14,780 | 22,245 | info | info |
| tokio8 | c1_p50_us | us | 42.00 | 41.00 | 63.00 | 41.00 | info | info |
| tokio8 | c1_p99_us | us | 54.00 | 55.00 | 85.00 | 57.00 | info | info |
| tokio8 | c1_server_cpus | cpus | 0.297 | 0.302 | 0.437 | 0.301 | info | info |
| tokio8 | c48_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio8 | c48_ops_per_s | ops/s | 130,806 | 129,864 | 126,281 | 129,704 | vs_redis: 0.97x Redis <= 1.03x<br>rel: >= 118,387 (10% under 131,541, recorded 129,704 scaled by host speed 1.01x (host)) | pass<br>pass |
| tokio8 | c48_p50_us | us | 362.0 | 365.0 | 373.0 | 365.0 | info | info |
| tokio8 | c48_p99_us | us | 396.0 | 400.0 | 438.0 | 401.0 | info | info |
| tokio8 | c48_server_cpus | cpus | 1.89 | 1.91 | 2.33 | 1.91 | info | info |
| tokio8 | c4_client_cpus | cpus | 2.8 | 2.78 | 2.14 | 2.79 | info | info |
| tokio8 | c4_ops_per_s | ops/s | 61,384 | 61,654 | 46,875 | 61,039 | info | info |
| tokio8 | c4_p50_us | us | 58.00 | 58.00 | 80.00 | 59.00 | info | info |
| tokio8 | c4_p99_us | us | 87.00 | 87.00 | 104.0 | 89.00 | info | info |
| tokio8 | c4_server_cpus | cpus | 1.09 | 1.1 | 1.4 | 1.1 | info | info |
| tokio8 | c500_client_cpus | cpus | 4.01 | 4.01 | 4.02 | 4.01 | info | info |
| tokio8 | c500_ops_per_s | ops/s | 141,250 | 140,625 | 137,410 | 139,694 | vs_redis: 0.98x Redis <= 1.08x<br>rel: >= 127,505 (10% under 141,673, recorded 139,694 scaled by host speed 1.01x (host)) | pass<br>pass |
| tokio8 | c500_p50_us | us | 3,543 | 3,560 | 3,647 | 3,564 | info | info |
| tokio8 | c500_p99_us | us | 3,990 | 4,016 | 4,166 | 3,988 | info | info |
| tokio8 | c500_server_cpus | cpus | 1.8 | 1.74 | 2.36 | 1.76 | info | info |
| uring4 | c16_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| uring4 | c16_ops_per_s | ops/s | 111,168 | 114,236 | 113,009 | 110,606 | info | info |
| uring4 | c16_p50_us | us | 139.0 | 135.0 | 137.0 | 140.0 | info | info |
| uring4 | c16_p99_us | us | 164.0 | 161.0 | 168.0 | 166.0 | info | info |
| uring4 | c16_server_cpus | cpus | 1.53 | 1.44 | 2.24 | 1.5 | info | info |
| uring4 | c1_client_cpus | cpus | 0.66 | 0.657 | 0.449 | 0.655 | info | info |
| uring4 | c1_ops_per_s | ops/s | 21,301 | 21,551 | 14,482 | 20,221 | info | info |
| uring4 | c1_p50_us | us | 43.00 | 43.00 | 64.00 | 46.00 | info | info |
| uring4 | c1_p99_us | us | 56.00 | 59.00 | 88.00 | 62.00 | info | info |
| uring4 | c1_server_cpus | cpus | 0.341 | 0.346 | 0.452 | 0.356 | info | info |
| uring4 | c48_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| uring4 | c48_ops_per_s | ops/s | 121,432 | 125,046 | 126,035 | 120,845 | vs_redis: 1.01x Redis <= 1.03x<br>vs_v1_2_2: 0.97x v1.2.2 <= 0.99x<br>rel: >= 113,754 (10% under 126,393, recorded 120,845 scaled by host speed 1.05x (group)) | pass<br>pass<br>pass |
| uring4 | c48_p50_us | us | 391.0 | 380.0 | 374.0 | 393.0 | info | info |
| uring4 | c48_p99_us | us | 426.0 | 418.0 | 438.0 | 433.0 | info | info |
| uring4 | c48_server_cpus | cpus | 1.71 | 1.68 | 2.34 | 1.71 | info | info |
| uring4 | c4_client_cpus | cpus | 2.91 | 2.92 | 2.14 | 2.86 | info | info |
| uring4 | c4_ops_per_s | ops/s | 60,180 | 60,728 | 47,266 | 57,595 | info | info |
| uring4 | c4_p50_us | us | 61.00 | 60.00 | 79.00 | 64.00 | info | info |
| uring4 | c4_p99_us | us | 78.00 | 79.00 | 102.0 | 83.00 | info | info |
| uring4 | c4_server_cpus | cpus | 1.1 | 0.993 | 1.39 | 1.07 | info | info |
| uring4 | c500_client_cpus | cpus | 4.01 | 4.01 | 4.01 | 4.02 | info | info |
| uring4 | c500_ops_per_s | ops/s | 131,422 | 134,248 | 138,438 | 124,811 | vs_redis: 1.03x Redis <= 1.08x<br>rel: >= 117,487 (10% under 130,541, recorded 124,811 scaled by host speed 1.05x (group)) | pass<br>pass |
| uring4 | c500_p50_us | us | 3,807 | 3,717 | 3,617 | 3,995 | info | info |
| uring4 | c500_p99_us | us | 4,305 | 4,230 | 4,109 | 4,483 | info | info |
| uring4 | c500_server_cpus | cpus | 1.91 | 1.88 | 2.33 | 1.94 | info | info |

## 50-keys-wildcard

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| uring4 | get_max_scan_ms | ms | 1000.0 | 6.01 | 734.4 | 6.08 | vs_v1_2_2: 0.01x v1.2.2 <= 0.25x<br>vs_redis: 0.01x Redis <= 0.25x | pass<br>pass |
| uring4 | get_ops_noscan | ops/s | 148,200 | 153,050 | 149,845 | 179,084 | info | info |
| uring4 | get_ops_scan | ops/s | 149,734 | 147,122 | 41,663 | 182,457 | rel: >= 147,270 (10% under 163,633, recorded 182,457 scaled by host speed 0.90x (anchor)) | **FAIL** |
| uring4 | get_p999_noscan_ms | ms | 3.59 | 3.54 | 3.88 | 3.12 | info | info |
| uring4 | get_p999_scan_ms | ms | 307.5 | 4.05 | 281.1 | 3.58 | vs_v1_2_2: 0.01x v1.2.2 <= 0.25x<br>vs_redis: 0.01x Redis <= 0.25x | pass<br>pass |
| uring4 | get_p99_scan_ms | ms | 2.41 | 3.7 | 179.9 | 2.97 | info | info |
| uring4 | keys_ms | ms | 191.1 | 19.79 | 171.2 | 17.64 | vs_v1_2_2: 0.10x v1.2.2 <= 0.2x<br>vs_redis: 0.12x Redis <= 0.2x | pass<br>pass |
| uring4 | keys_scan_ms | ms | 306.7 | 29.77 | 176.8 | 26.25 | info | info |

## 51-filtered-flat-knn

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| flat1536 | big_c64_lookups_per_s | q/s | 441.3 | 852.5 | - | 844.1 | vs_v1_2_2: 0.52x v1.2.2 <= 0.8x<br>vs_redis: vs_redis: Redis not measured this run<br>rel: >= 787.7 (10% under 875.2, recorded 844.1 scaled by host speed 1.04x (group)) | pass<br>skip<br>pass |
| flat1536 | big_c64_p99_ms | ms | 157.4 | 85.71 | - | 89.77 | info | info |
| flat1536 | big_c8_lookups_per_s | q/s | 438.0 | 852.4 | - | 834.2 | vs_v1_2_2: 0.51x v1.2.2 <= 0.8x<br>vs_redis: vs_redis: Redis not measured this run<br>rel: >= 778.5 (10% under 865.0, recorded 834.2 scaled by host speed 1.04x (group)) | pass<br>skip<br>pass |
| flat1536 | big_c8_p99_ms | ms | 28.45 | 11.46 | - | 15.39 | info | info |
| flat1536 | load_docs_per_s | docs/s | 46,312 | 49,993 | - | 47,266 | info | info |
| flat1536 | none_c8_lookups_per_s | q/s | 48.80 | 85.20 | - | 83.20 | info | info |
| flat1536 | none_c8_p99_ms | ms | 169.7 | 148.4 | - | 149.6 | info | info |
| flat1536 | small_c64_lookups_per_s | q/s | 23,728 | 32,042 | - | 29,616 | info | info |
| flat1536 | small_c64_p99_ms | ms | 3.21 | 2.58 | - | 2.69 | info | info |
| flat1536 | small_c8_lookups_per_s | q/s | 21,286 | 25,841 | - | 24,517 | info | info |
| flat1536 | small_c8_p99_ms | ms | 0.495 | 0.533 | - | 0.546 | info | info |
| flat1536 | used_memory_per_doc | B | 12,992 | 12,854 | - | 12,892 | rel: <= 13,537 (5% over 12,892) | pass |
| flat1536 | wrong_top5 | queries | 0 | 0 | - | 0 | bound: <= 0 | pass |

## 54-yii2-mutex

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| uring4 | eval_p50_us | us | 241.0 | 127.0 | 170.0 | 125.0 | vs_redis: 0.75x Redis <= 0.9x | pass |
| uring4 | eval_p99_us | us | 684.0 | 172.0 | 288.0 | 172.0 | vs_redis: 0.60x Redis <= 1.1x | pass |
| uring4 | ops_per_s | ops/s | 132,730 | 255,187 | 186,536 | 258,952 | vs_redis: 0.73x Redis <= 0.833333x<br>vs_v1_2_2: 0.52x v1.2.2 <= 0.625x<br>rel: >= 235,442 (10% under 261,602, recorded 258,952 scaled by host speed 1.01x (group)) | pass<br>pass<br>pass |
| uring4 | server_cpus | cpus | 3.35 | 4 | 2.84 | 4 | info | info |
| uring4 | set_p50_us | us | 176.0 | 122.0 | 166.0 | 119.0 | info | info |
| uring4 | set_p99_us | us | 724.0 | 167.0 | 283.0 | 164.0 | info | info |

## 56-burst-between-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | burst_cpu_us | us | 279.4 | 227.4 | 293.2 | 253.3 | info | info |
| tokio | burst_reads | reads | 13.00 | 2 | 3 | 2 | rel: <= 2.25 (0% over 2, +0.25)<br>vs_v1_2_2: 0.15x v1.2.2 <= 1.1x | pass<br>pass |
| tokio | slow_cpu_us | us | 105.1 | 93.41 | 75.90 | 120.4 | info | info |
| uring | burst_cpu_us | us | 250.7 | 242.2 | 291.4 | 252.5 | info | info |
| uring | burst_reads | reads | 2 | 2 | 3 | 2 | rel: <= 2.25 (0% over 2, +0.25)<br>vs_v1_2_2: 1.00x v1.2.2 <= 1.1x | pass<br>pass |
| uring | slow_cpu_us | us | 105.4 | 101.2 | 74.68 | 127.6 | info | info |

## 63-scripts-one-key

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| uring2 | hot_eval_ops | calls/s | 149,366 | 179,798 | 109,759 | 181,998 | vs_redis: 0.61x Redis <= 0.769231x<br>vs_v1_2_2: 0.83x v1.2.2 <= 1x<br>rel: >= 160,220 (10% under 178,022, recorded 181,998 scaled by host speed 0.98x (group)) | pass<br>pass<br>pass |
| uring2 | hot_eval_p50_us | us | 213.0 | 170.0 | 289.0 | 167.0 | info | info |
| uring2 | hot_eval_p99_us | us | 296.0 | 276.0 | 407.0 | 276.0 | info | info |
| uring2 | hot_evalsha_ops | calls/s | 148,783 | 184,920 | 115,752 | 185,143 | vs_redis: 0.63x Redis <= 0.769231x<br>vs_v1_2_2: 0.80x v1.2.2 <= 1x<br>rel: >= 162,989 (10% under 181,099, recorded 185,143 scaled by host speed 0.98x (group)) | pass<br>pass<br>pass |
| uring2 | hot_evalsha_p50_us | us | 212.0 | 166.0 | 275.0 | 165.0 | info | info |
| uring2 | hot_evalsha_p99_us | us | 298.0 | 258.0 | 381.0 | 266.0 | info | info |
| uring2 | keys_ops | calls/s | 141,384 | 173,475 | 111,846 | 173,283 | vs_redis: 0.64x Redis <= 0.714286x<br>rel: >= 152,548 (10% under 169,497, recorded 173,283 scaled by host speed 0.98x (group)) | pass<br>pass |
| uring2 | keys_p50_us | us | 222.0 | 182.0 | 284.0 | 182.0 | info | info |
| uring2 | keys_p99_us | us | 307.0 | 233.0 | 395.0 | 235.0 | info | info |
| uring2 | tags_ops | calls/s | 164,118 | 176,358 | 109,692 | 174,864 | vs_redis: 0.62x Redis <= 0.714286x<br>rel: >= 153,940 (10% under 171,044, recorded 174,864 scaled by host speed 0.98x (group)) | pass<br>pass |
| uring2 | tags_p50_us | us | 193.0 | 178.0 | 290.0 | 180.0 | info | info |
| uring2 | tags_p99_us | us | 238.0 | 224.0 | 403.0 | 233.0 | info | info |
| uring4 | hot_eval_ops | calls/s | 165,444 | 186,002 | 182,730 | 183,156 | vs_redis: 0.98x Redis <= 1.25x<br>vs_v1_2_2: 0.89x v1.2.2 <= 1x<br>rel: >= 167,661 (10% under 186,290, recorded 183,156 scaled by host speed 1.02x (group)) | pass<br>pass<br>pass |
| uring4 | hot_eval_p50_us | us | 190.0 | 134.0 | 171.0 | 136.0 | info | info |
| uring4 | hot_eval_p99_us | us | 309.0 | 385.0 | 287.0 | 391.0 | info | info |
| uring4 | hot_evalsha_ops | calls/s | 169,417 | 192,862 | 193,894 | 190,872 | vs_redis: 1.01x Redis <= 1.25x<br>vs_v1_2_2: 0.88x v1.2.2 <= 1x<br>rel: >= 174,725 (10% under 194,139, recorded 190,872 scaled by host speed 1.02x (group)) | pass<br>pass<br>pass |
| uring4 | hot_evalsha_p50_us | us | 185.0 | 129.0 | 161.0 | 131.0 | info | info |
| uring4 | hot_evalsha_p99_us | us | 313.0 | 397.0 | 277.0 | 425.0 | info | info |
| uring4 | keys_ops | calls/s | 150,541 | 233,532 | 184,949 | 227,772 | vs_redis: 0.79x Redis <= 0.909091x<br>rel: >= 208,503 (10% under 231,670, recorded 227,772 scaled by host speed 1.02x (group)) | pass<br>pass |
| uring4 | keys_p50_us | us | 209.0 | 135.0 | 169.0 | 137.0 | info | info |
| uring4 | keys_p99_us | us | 279.0 | 182.0 | 293.0 | 190.0 | info | info |
| uring4 | tags_ops | calls/s | 215,465 | 238,514 | 185,212 | 229,591 | vs_redis: 0.78x Redis <= 0.909091x<br>rel: >= 210,168 (10% under 233,520, recorded 229,591 scaled by host speed 1.02x (group)) | pass<br>pass |
| uring4 | tags_p50_us | us | 145.0 | 131.0 | 168.0 | 136.0 | info | info |
| uring4 | tags_p99_us | us | 196.0 | 180.0 | 288.0 | 188.0 | info | info |

## 64-ft-and-small-large

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| gorse-1m | hidden_subset_sort_hits | docs | 210.0 | 210.0 | - | 210.0 | bound: == 210.0 | pass |
| gorse-1m | hidden_subset_sort_p50_ms | ms | 7.55 | 4.81 | - | 4.81 | rel: <= 5.82 (30% over 4.48, +0.05, recorded 4.81 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| gorse-1m | hidden_subset_sort_server_us | us | 3,833 | 1,066 | - | 1,409 | rel: <= 1,706 (30% over 1,313, +10, recorded 1,409 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run<br>vs_v1_2_2: 0.28x v1.2.2 <= 0.36x | pass<br>skip<br>pass |
| gorse-1m | i2i_absent_subset_hits | docs | 0 | 0 | - | 0 | bound: == 0 | pass |
| gorse-1m | i2i_absent_subset_p50_ms | ms | 1.98 | 0.0633 | - | 0.067 | rel: <= 0.112 (30% over 0.0624, +0.05, recorded 0.067 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| gorse-1m | i2i_absent_subset_server_us | us | 1,892 | 5.68 | - | 5.3 | rel: <= 14.93 (30% over 4.93, +10, recorded 5.3 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run<br>vs_v1_2_2: 0.00x v1.2.2 <= 0.02x | pass<br>skip<br>pass |
| gorse-1m | i2i_disjoint_category_hits | docs | 0 | 0 | - | 0 | bound: == 0 | pass |
| gorse-1m | i2i_disjoint_category_p50_ms | ms | 2.04 | 0.0703 | - | 0.075 | rel: <= 0.12 (30% over 0.0699, +0.05, recorded 0.075 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| gorse-1m | i2i_disjoint_category_server_us | us | 1,945 | 10.69 | - | 12.63 | rel: <= 21.77 (30% over 11.77, +10, recorded 12.63 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run<br>vs_v1_2_2: 0.01x v1.2.2 <= 0.02x | pass<br>skip<br>pass |
| gorse-1m | i2i_disjoint_subset_hits | docs | 0 | 0 | - | 0 | bound: == 0 | pass |
| gorse-1m | i2i_disjoint_subset_p50_ms | ms | 2.02 | 0.0669 | - | 0.0707 | rel: <= 0.116 (30% over 0.0659, +0.05, recorded 0.0707 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| gorse-1m | i2i_disjoint_subset_server_us | us | 1,935 | 10.70 | - | 10.35 | rel: <= 19.65 (30% over 9.65, +10, recorded 10.35 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run<br>vs_v1_2_2: 0.01x v1.2.2 <= 0.02x | pass<br>skip<br>pass |
| gorse-1m | index_bytes_per_doc | B | 423.0 | 370.6 | - | 370.6 | info | info |
| gorse-1m | load_docs_per_s | docs/s | 42,243 | 43,238 | - | 42,849 | info | info |
| gorse-1m | rec_hidden_nosort_hits | docs | 155.0 | 155.0 | - | 155.0 | bound: == 155.0 | pass |
| gorse-1m | rec_hidden_nosort_p50_ms | ms | 4.58 | 2.33 | - | 2.34 | rel: <= 2.84 (30% over 2.18, +0.05, recorded 2.34 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| gorse-1m | rec_hidden_nosort_server_us | us | 2,720 | 479.0 | - | 625.0 | rel: <= 756.9 (30% over 582.3, +10, recorded 625.0 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run<br>vs_v1_2_2: 0.18x v1.2.2 <= 0.27x | pass<br>skip<br>pass |
| gorse-1m | rec_hidden_sort_hits | docs | 130.0 | 130.0 | - | 130.0 | bound: == 130.0 | pass |
| gorse-1m | rec_hidden_sort_p50_ms | ms | 4.78 | 2.45 | - | 2.5 | rel: <= 3.03 (30% over 2.33, +0.05, recorded 2.5 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| gorse-1m | rec_hidden_sort_server_us | us | 2,845 | 515.9 | - | 682.0 | rel: <= 825.9 (30% over 635.3, +10, recorded 682.0 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run<br>vs_v1_2_2: 0.18x v1.2.2 <= 0.27x | pass<br>skip<br>pass |
| gorse-1m | rec_sort_hits | docs | 155.0 | 155.0 | - | 155.0 | bound: == 155.0 | pass |
| gorse-1m | rec_sort_p50_ms | ms | 2.81 | 2.49 | - | 2.5 | rel: <= 3.03 (30% over 2.33, +0.05, recorded 2.5 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| gorse-1m | rec_sort_server_us | us | 832.9 | 512.0 | - | 680.2 | rel: <= 823.8 (30% over 633.7, +10, recorded 680.2 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| gorse-1m | subset_hidden_sort_hits | docs | 212.0 | 212.0 | - | 212.0 | bound: == 212.0 | pass |
| gorse-1m | subset_hidden_sort_p50_ms | ms | 7.75 | 4.91 | - | 4.91 | rel: <= 5.95 (30% over 4.58, +0.05, recorded 4.91 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| gorse-1m | subset_hidden_sort_server_us | us | 3,898 | 1,091 | - | 1,413 | rel: <= 1,712 (30% over 1,317, +10, recorded 1,413 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run<br>vs_v1_2_2: 0.28x v1.2.2 <= 0.36x | pass<br>skip<br>pass |
| gorse-1m | subset_sort_hits | docs | 320.0 | 320.0 | - | 320.0 | bound: == 320.0 | pass |
| gorse-1m | subset_sort_p50_ms | ms | 5.49 | 4.86 | - | 4.83 | rel: <= 5.84 (30% over 4.5, +0.05, recorded 4.83 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| gorse-1m | subset_sort_server_us | us | 1,665 | 1,078 | - | 1,390 | rel: <= 1,684 (30% over 1,295, +10, recorded 1,390 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| gorse-1m | u2u_match_hits | docs | 148.0 | 148.0 | - | 148.0 | bound: == 148.0 | pass |
| gorse-1m | u2u_match_p50_ms | ms | 4.84 | 2.47 | - | 2.43 | rel: <= 2.95 (30% over 2.27, +0.05, recorded 2.43 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run | pass<br>skip |
| gorse-1m | u2u_match_server_us | us | 2,891 | 536.0 | - | 682.5 | rel: <= 826.6 (30% over 635.8, +10, recorded 682.5 scaled by host speed 1.07x (group))<br>vs_redis: vs_redis: Redis not measured this run<br>vs_v1_2_2: 0.19x v1.2.2 <= 0.27x | pass<br>skip<br>pass |

## Not run this time

`01-scan-match/default/dbsize`, `01-scan-match/default/hscan_match_c1000_calls`, `01-scan-match/default/hscan_match_c1000_distinct`, `01-scan-match/default/hscan_match_c1000_ms`, `01-scan-match/default/keys_schedule_ms`, `01-scan-match/default/keys_schedule_returned`, `01-scan-match/default/scan_all_c1000_calls`, `01-scan-match/default/scan_all_c1000_distinct`, `01-scan-match/default/scan_all_c1000_ms`, `01-scan-match/default/scan_infix_c1000_calls`, `01-scan-match/default/scan_infix_c1000_distinct`, `01-scan-match/default/scan_infix_c1000_ms`, `01-scan-match/default/scan_match_c10000_calls`, `01-scan-match/default/scan_match_c10000_distinct`, `01-scan-match/default/scan_match_c10000_ms`, `01-scan-match/default/scan_match_c1000_calls`, `01-scan-match/default/scan_match_c1000_distinct`, `01-scan-match/default/scan_match_c1000_ms`, `01-scan-match/default/sscan_match_c1000_calls`, `01-scan-match/default/sscan_match_c1000_distinct`, `01-scan-match/default/sscan_match_c1000_ms`, `01-scan-match/default/zscan_match_c1000_calls`, `01-scan-match/default/zscan_match_c1000_distinct`, `01-scan-match/default/zscan_match_c1000_ms`, `02-growth-ping/ex17m/dbsize`, `02-growth-ping/ex17m/load_s`, `02-growth-ping/ex17m/ping_max_ms`, `02-growth-ping/ex17m/ping_p99_ms`, `02-growth-ping/ex17m/pings`, `02-growth-ping/ex17m/pings_over_10ms`, `02-growth-ping/ex17m/rss_loaded_mib`, `02-growth-ping/ex17m/used_memory_mib`, `02-growth-ping/tokio/dbsize`, `02-growth-ping/tokio/load_s`, `02-growth-ping/tokio/ping_max_ms`, `02-growth-ping/tokio/ping_p99_ms`, `02-growth-ping/tokio/pings`, `02-growth-ping/tokio/pings_over_10ms`, `02-growth-ping/tokio/rss_loaded_mib`, `02-growth-ping/tokio/used_memory_mib`, `02-growth-ping/uring1/dbsize`, `02-growth-ping/uring1/load_s`, `02-growth-ping/uring1/ping_max_ms`, `02-growth-ping/uring1/ping_p99_ms`, `02-growth-ping/uring1/pings`, `02-growth-ping/uring1/pings_over_10ms`, `02-growth-ping/uring1/rss_loaded_mib`, `02-growth-ping/uring1/used_memory_mib`, `03-give-back/churn/delete_ms`, `03-give-back/churn/rss_after_15s_mib`, `03-give-back/churn/rss_after_1_5s_mib`, `03-give-back/churn/rss_after_5s_mib`, `03-give-back/churn/rss_loaded_mib`, `03-give-back/churn/rss_start_mib`, `03-give-back/churn/used_after_mib`, `03-give-back/churn/used_loaded_mib`, `03-give-back/hashdel/delete_ms`, `03-give-back/hashdel/rss_after_15s_mib`, `03-give-back/hashdel/rss_after_1_5s_mib`, `03-give-back/hashdel/rss_after_5s_mib`, `03-give-back/hashdel/rss_loaded_mib`, `03-give-back/hashdel/rss_start_mib`, `03-give-back/hashdel/used_after_mib`, `03-give-back/hashdel/used_loaded_mib`, `03-give-back/hdel/delete_ms`, `03-give-back/hdel/rss_after_15s_mib`, `03-give-back/hdel/rss_after_1_5s_mib`, `03-give-back/hdel/rss_after_5s_mib`, `03-give-back/hdel/rss_loaded_mib`, `03-give-back/hdel/rss_start_mib`, `03-give-back/hdel/used_after_mib`, `03-give-back/hdel/used_loaded_mib`, `05-stream-memory/one1m/one_field_bytes_per_entry`, `05-stream-memory/one1m/one_field_load_s`, `05-stream-memory/one1m/one_field_rss_mib`, `05-stream-memory/one1m/one_field_used_mib`, `05-stream-memory/shapes/shared5_bytes_per_entry`, `05-stream-memory/shapes/shared5_load_s`, `05-stream-memory/shapes/unique5_bytes_per_entry`, `05-stream-memory/shapes/unique5_load_s`, `05-stream-memory/shapes/val200_bytes_per_entry`, `05-stream-memory/shapes/val200_load_s`, `05-stream-memory/shapes/xadd5_rps`, `05-stream-memory/shapes/xrange5_count10_rps`, `05-stream-memory/shapes/xrange_one_id_rps`, `06-stream-consumers/pel/pending_bytes_per_entry`, `06-stream-consumers/pel/xadd_other_stream_max_ms`, `06-stream-consumers/pel/xadd_other_stream_rps`, `06-stream-consumers/pel/xadd_polled_stream_max_ms`, `06-stream-consumers/pel/xadd_polled_stream_rps`, `06-stream-consumers/pel/xinfo_consumers_ms`, `06-stream-consumers/pel/xinfo_polls`, `06-stream-consumers/pel/xpending_c50_ms`, `06-stream-consumers/pel/xpending_summary_ms`, `06-stream-consumers/pel/xreadgroup_c50_history_ms`, `07-save-ping/tokio1/ping_during_save_max_ms`, `07-save-ping/tokio1/ping_during_save_ms`, `07-save-ping/tokio1/save_ms`, `08-ft-info/ftinfo/ft_info_polls_per_s`, `08-ft-info/ftinfo/ft_info_text_ms`, `08-ft-info/ftinfo/ft_info_vec_ms`, `08-ft-info/ftinfo/hset_vec_doc_rps`, `08-ft-info/ftinfo/populate_s`, `08-ft-info/ftinfo/set_rps_beside_ft_info`, `08-ft-info/ftinfo/vec_doc_bytes`, `09-vector-sets/bin_768_50k/bytes_per_vector`, `09-vector-sets/bin_768_50k/recall_at_10`, `09-vector-sets/bin_768_50k/vadd_per_s`, `09-vector-sets/bin_768_50k/vsim_qps`, `09-vector-sets/f32_768_10k/recall_at_10`, `09-vector-sets/f32_768_10k/vadd_per_s`, `09-vector-sets/f32_768_10k/vsim_p50_ms`, `09-vector-sets/f32_768_10k/vsim_qps`, `09-vector-sets/q8_768_10k/recall_at_10`, `09-vector-sets/q8_768_10k/vadd_per_s`, `09-vector-sets/q8_768_10k/vsim_p50_ms`, `09-vector-sets/q8_768_10k/vsim_qps`, `09-vector-sets/q8_768_50k/bytes_per_vector`, `09-vector-sets/q8_768_50k/recall_at_10`, `09-vector-sets/q8_768_50k/vadd_per_s`, `09-vector-sets/q8_768_50k/vsim_qps`, `10-redisvl/redisvl/checks_failed`, `10-redisvl/redisvl/checks_passed`, `10-redisvl/redisvl/lua_commands_sent`, `11-migrate-conns/migrate/keys_left_on_source`, `11-migrate-conns/migrate/keys_on_target`, `11-migrate-conns/migrate/migrate_ms`, `11-migrate-conns/migrate/target_connections`, `12-search-fanout/cluster3/peer_connections_max`, `12-search-fanout/cluster3/peer_kept_clients_max`, `12-search-fanout/cluster3/searches_per_s`, `12-search-fanout/cluster3/searches_wrong_count`, `13-cluster-reshard/reshard1000/cluster_check_failed`, `13-cluster-reshard/reshard1000/keys_after`, `13-cluster-reshard/reshard1000/keys_moved`, `13-cluster-reshard/reshard1000/load_s`, `13-cluster-reshard/reshard1000/reshard_s`, `14-sinter-big-small/default/1m_big_card`, `14-sinter-big-small/default/1m_sdiff_small_big_ms`, `14-sinter-big-small/default/1m_sdiff_small_big_reply`, `14-sinter-big-small/default/1m_sdiffstore_big_small_ms`, `14-sinter-big-small/default/1m_sdiffstore_big_small_reply`, `14-sinter-big-small/default/1m_sinter_big_small_ms`, `14-sinter-big-small/default/1m_sinter_big_small_reply`, `14-sinter-big-small/default/1m_sinter_small_big_ms`, `14-sinter-big-small/default/1m_sinter_small_big_reply`, `14-sinter-big-small/default/1m_sintercard_limit_ms`, `14-sinter-big-small/default/1m_sintercard_limit_reply`, `14-sinter-big-small/default/1m_sintercard_ms`, `14-sinter-big-small/default/1m_sintercard_reply`, `14-sinter-big-small/default/1m_sinterstore_ms`, `14-sinter-big-small/default/1m_sinterstore_reply`, `14-sinter-big-small/default/5m_big_card`, `14-sinter-big-small/default/5m_sdiff_small_big_ms`, `14-sinter-big-small/default/5m_sdiff_small_big_reply`, `14-sinter-big-small/default/5m_sdiffstore_big_small_ms`, `14-sinter-big-small/default/5m_sdiffstore_big_small_reply`, `14-sinter-big-small/default/5m_sinter_big_small_ms`, `14-sinter-big-small/default/5m_sinter_big_small_reply`, `14-sinter-big-small/default/5m_sinter_small_big_ms`, `14-sinter-big-small/default/5m_sinter_small_big_reply`, `14-sinter-big-small/default/5m_sintercard_limit_ms`, `14-sinter-big-small/default/5m_sintercard_limit_reply`, `14-sinter-big-small/default/5m_sintercard_ms`, `14-sinter-big-small/default/5m_sintercard_reply`, `14-sinter-big-small/default/5m_sinterstore_ms`, `14-sinter-big-small/default/5m_sinterstore_reply`, `14-sinter-big-small/n20m/20m_big_card`, `14-sinter-big-small/n20m/20m_sdiff_small_big_ms`, `14-sinter-big-small/n20m/20m_sdiff_small_big_reply`, `14-sinter-big-small/n20m/20m_sdiffstore_big_small_ms`, `14-sinter-big-small/n20m/20m_sdiffstore_big_small_reply`, `14-sinter-big-small/n20m/20m_sinter_big_small_ms`, `14-sinter-big-small/n20m/20m_sinter_big_small_reply`, `14-sinter-big-small/n20m/20m_sinter_small_big_ms`, `14-sinter-big-small/n20m/20m_sinter_small_big_reply`, `14-sinter-big-small/n20m/20m_sintercard_limit_ms`, `14-sinter-big-small/n20m/20m_sintercard_limit_reply`, `14-sinter-big-small/n20m/20m_sintercard_ms`, `14-sinter-big-small/n20m/20m_sintercard_reply`, `14-sinter-big-small/n20m/20m_sinterstore_ms`, `14-sinter-big-small/n20m/20m_sinterstore_reply`, `14-sinter-big-small/sunion/sunion_ms`, `14-sinter-big-small/sunion/sunion_reply`, `14-sinter-big-small/sunion/sunion_worst_sadd_ms`, `15-brpop-many-keys/c1000/blocked_after`, `15-brpop-many-keys/c1000/jobs_per_s`, `15-brpop-many-keys/c1000/lost`, `15-brpop-many-keys/c1000/ping_max_ms`, `15-brpop-many-keys/c1000/ping_p99_ms`, `15-brpop-many-keys/c1000x1/blocked_after`, `15-brpop-many-keys/c1000x1/jobs_per_s`, `15-brpop-many-keys/c1000x1/lost`, `15-brpop-many-keys/c1000x1/ping_max_ms`, `15-brpop-many-keys/c1000x1/ping_p99_ms`, `15-brpop-many-keys/c4000/blocked_after`, `15-brpop-many-keys/c4000/jobs_per_s`, `15-brpop-many-keys/c4000/lost`, `15-brpop-many-keys/c4000/ping_max_ms`, `15-brpop-many-keys/c4000/ping_p99_ms`, `16-random-sample/n100/bad_replies`, `16-random-sample/n100/hlen`, `16-random-sample/n100/hrandfield_10_us`, `16-random-sample/n100/hrandfield_10_wv_us`, `16-random-sample/n100/hrandfield_1_us`, `16-random-sample/n100/hrandfield_m10_us`, `16-random-sample/n100/hrandfield_m1_us`, `16-random-sample/n100/hrandfield_none_us`, `16-random-sample/n100/zcard`, `16-random-sample/n100/zrandmember_10_us`, `16-random-sample/n100/zrandmember_10_ws_us`, `16-random-sample/n100/zrandmember_1_us`, `16-random-sample/n100/zrandmember_m10_us`, `16-random-sample/n100/zrandmember_m1_us`, `16-random-sample/n100/zrandmember_none_us`, `16-random-sample/n10k/bad_replies`, `16-random-sample/n10k/hlen`, `16-random-sample/n10k/hrandfield_10_us`, `16-random-sample/n10k/hrandfield_10_wv_us`, `16-random-sample/n10k/hrandfield_1_us`, `16-random-sample/n10k/hrandfield_m10_us`, `16-random-sample/n10k/hrandfield_m1_us`, `16-random-sample/n10k/hrandfield_none_us`, `16-random-sample/n10k/zcard`, `16-random-sample/n10k/zrandmember_10_us`, `16-random-sample/n10k/zrandmember_10_ws_us`, `16-random-sample/n10k/zrandmember_1_us`, `16-random-sample/n10k/zrandmember_m10_us`, `16-random-sample/n10k/zrandmember_m1_us`, `16-random-sample/n10k/zrandmember_none_us`, `16-random-sample/n1m/bad_replies`, `16-random-sample/n1m/hlen`, `16-random-sample/n1m/hrandfield_10_us`, `16-random-sample/n1m/hrandfield_10_wv_us`, `16-random-sample/n1m/hrandfield_1_us`, `16-random-sample/n1m/hrandfield_m10_us`, `16-random-sample/n1m/hrandfield_m1_us`, `16-random-sample/n1m/hrandfield_none_us`, `16-random-sample/n1m/zcard`, `16-random-sample/n1m/zrandmember_10_us`, `16-random-sample/n1m/zrandmember_10_ws_us`, `16-random-sample/n1m/zrandmember_1_us`, `16-random-sample/n1m/zrandmember_m10_us`, `16-random-sample/n1m/zrandmember_m1_us`, `16-random-sample/n1m/zrandmember_none_us`, `17-set-memory/ints/bytes_per_member_10`, `17-set-memory/ints/bytes_per_member_100`, `17-set-memory/ints/bytes_per_member_1000`, `17-set-memory/ints/bytes_per_member_100000`, `17-set-memory/ints/bytes_per_member_1000000`, `17-set-memory/ints/bytes_per_member_3000000`, `17-set-memory/ints/bytes_per_member_3211264`, `17-set-memory/ints/bytes_per_member_3211265`, `17-set-memory/ints/encoding_10`, `17-set-memory/ints/encoding_100`, `17-set-memory/ints/encoding_1000`, `17-set-memory/ints/encoding_100000`, `17-set-memory/ints/encoding_1000000`, `17-set-memory/ints/encoding_3000000`, `17-set-memory/ints/encoding_3211264`, `17-set-memory/ints/encoding_3211265`, `17-set-memory/ints/load_1000000_s`, `17-set-memory/ints/load_100000_s`, `17-set-memory/ints/load_1000_s`, `17-set-memory/ints/load_100_s`, `17-set-memory/ints/load_10_s`, `17-set-memory/ints/load_3000000_s`, `17-set-memory/ints/load_3211264_s`, `17-set-memory/ints/load_3211265_s`, `17-set-memory/strings/bytes_per_member_10`, `17-set-memory/strings/bytes_per_member_100`, `17-set-memory/strings/bytes_per_member_1000`, `17-set-memory/strings/bytes_per_member_100000`, `17-set-memory/strings/bytes_per_member_1000000`, `17-set-memory/strings/bytes_per_member_3000000`, `17-set-memory/strings/bytes_per_member_3211264`, `17-set-memory/strings/bytes_per_member_3211265`, `17-set-memory/strings/encoding_10`, `17-set-memory/strings/encoding_100`, `17-set-memory/strings/encoding_1000`, `17-set-memory/strings/encoding_100000`, `17-set-memory/strings/encoding_1000000`, `17-set-memory/strings/encoding_3000000`, `17-set-memory/strings/encoding_3211264`, `17-set-memory/strings/encoding_3211265`, `17-set-memory/strings/load_1000000_s`, `17-set-memory/strings/load_100000_s`, `17-set-memory/strings/load_1000_s`, `17-set-memory/strings/load_100_s`, `17-set-memory/strings/load_10_s`, `17-set-memory/strings/load_3000000_s`, `17-set-memory/strings/load_3211264_s`, `17-set-memory/strings/load_3211265_s`, `21-list-memory/packed/bytes_per_element_10`, `21-list-memory/packed/bytes_per_element_100`, `21-list-memory/packed/bytes_per_element_1000`, `21-list-memory/packed/bytes_per_element_100000`, `21-list-memory/packed/encoding_10`, `21-list-memory/packed/encoding_100`, `21-list-memory/packed/encoding_1000`, `21-list-memory/packed/encoding_100000`, `21-list-memory/packed/load_100000_s`, `21-list-memory/packed/load_1000_s`, `21-list-memory/packed/load_100_s`, `21-list-memory/packed/load_10_s`, `21-list-memory/plain/bytes_per_element_10`, `21-list-memory/plain/bytes_per_element_100`, `21-list-memory/plain/bytes_per_element_1000`, `21-list-memory/plain/bytes_per_element_100000`, `21-list-memory/plain/encoding_10`, `21-list-memory/plain/encoding_100`, `21-list-memory/plain/encoding_1000`, `21-list-memory/plain/encoding_100000`, `21-list-memory/plain/load_100000_s`, `21-list-memory/plain/load_1000_s`, `21-list-memory/plain/load_100_s`, `21-list-memory/plain/load_10_s`, `21-list-memory/queue/bullmq_200000_bytes_per_element`, `21-list-memory/queue/memory_usage_bullmq_200000`, `21-list-memory/queue/memory_usage_rotated_200000`, `21-list-memory/queue/memory_usage_sawtooth_low_1000000`, `21-list-memory/queue/rotated_200000_bytes_per_element`, `21-list-memory/queue/sawtooth_low_1000000_bytes_per_element`, `21-list-memory/short/bytes_per_element_10`, `21-list-memory/short/bytes_per_element_100`, `21-list-memory/short/bytes_per_element_1000`, `21-list-memory/short/bytes_per_element_100000`, `21-list-memory/short/encoding_10`, `21-list-memory/short/encoding_100`, `21-list-memory/short/encoding_1000`, `21-list-memory/short/encoding_100000`, `21-list-memory/short/load_100000_s`, `21-list-memory/short/load_1000_s`, `21-list-memory/short/load_100_s`, `21-list-memory/short/load_10_s`, `22-scan-large-count/t4/dbsize`, `22-scan-large-count/t4/ping_max_ms`, `22-scan-large-count/t4/ping_p99_ms`, `22-scan-large-count/t4/scan_call_us`, `22-scan-large-count/t4/scan_calls`, `22-scan-large-count/t4/scan_returned`, `22-scan-large-count/t4/scan_server_us`, `23-pubsub-pattern-fanout/channel/delivered_per_s`, `23-pubsub-pattern-fanout/channel/delivery_p99_ms`, `23-pubsub-pattern-fanout/channel/lost`, `23-pubsub-pattern-fanout/channel/published_per_s`, `23-pubsub-pattern-fanout/pattern/delivered_per_s`, `23-pubsub-pattern-fanout/pattern/delivery_p99_ms`, `23-pubsub-pattern-fanout/pattern/lost`, `23-pubsub-pattern-fanout/pattern/published_per_s`, `24-snapshot-size/coll-default/keys`, `24-snapshot-size/coll-default/load_ms`, `24-snapshot-size/coll-default/save_ms`, `24-snapshot-size/coll-default/snapshot_mb`, `24-snapshot-size/coll-yes/keys`, `24-snapshot-size/coll-yes/load_ms`, `24-snapshot-size/coll-yes/save_ms`, `24-snapshot-size/coll-yes/snapshot_mb`, `24-snapshot-size/issue-default/keys`, `24-snapshot-size/issue-default/load_ms`, `24-snapshot-size/issue-default/save_ms`, `24-snapshot-size/issue-default/snapshot_mb`, `24-snapshot-size/issue-yes/keys`, `24-snapshot-size/issue-yes/load_ms`, `24-snapshot-size/issue-yes/save_ms`, `24-snapshot-size/issue-yes/snapshot_mb`, `25-centrifuge-scripts-publish/publish/publish_8x16_per_s`, `25-centrifuge-scripts-publish/publish/publish_p16_per_s`, `25-centrifuge-scripts-publish/scripts/add_calls_per_s`, `25-centrifuge-scripts-publish/scripts/history_calls_per_s`, `26-vector-sets-ann/glove100_100k/bytes_per_vector`, `26-vector-sets-ann/glove100_100k/ef`, `26-vector-sets-ann/glove100_100k/recall_at_10`, `26-vector-sets-ann/glove100_100k/rss_per_vector`, `26-vector-sets-ann/glove100_100k/vadd_per_s`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c1`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c100`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c16`, `26-vector-sets-ann/glove100_100k/vsim_qps_c1`, `26-vector-sets-ann/glove100_100k/vsim_qps_c100`, `26-vector-sets-ann/glove100_100k/vsim_qps_c16`, `26-vector-sets-ann/laion768_100k/bytes_per_vector`, `26-vector-sets-ann/laion768_100k/ef`, `26-vector-sets-ann/laion768_100k/recall_at_10`, `26-vector-sets-ann/laion768_100k/rss_per_vector`, `26-vector-sets-ann/laion768_100k/vadd_per_s`, `26-vector-sets-ann/laion768_100k/vsim_p99_ms_c1`, `26-vector-sets-ann/laion768_100k/vsim_p99_ms_c100`, `26-vector-sets-ann/laion768_100k/vsim_p99_ms_c16`, `26-vector-sets-ann/laion768_100k/vsim_qps_c1`, `26-vector-sets-ann/laion768_100k/vsim_qps_c100`, `26-vector-sets-ann/laion768_100k/vsim_qps_c16`, `27-ratelimit-restarted/t2/checks_per_s_bg0k`, `27-ratelimit-restarted/t2/checks_per_s_bg100k`, `27-ratelimit-restarted/t2/checks_per_s_bg50k`, `27-ratelimit-restarted/t2/p99_ms_bg0k`, `27-ratelimit-restarted/t2/p99_ms_bg100k`, `27-ratelimit-restarted/t2/p99_ms_bg50k`, `27-ratelimit-restarted/t2/set_p100_per_s`, `27-ratelimit-restarted/t2/set_p16_per_s`, `28-ft-hnsw/beside/getset_ops_beside_build`, `28-ft-hnsw/beside/getset_p99_ms_beside_build`, `28-ft-hnsw/beside/ingest_docs_per_s_beside`, `28-ft-hnsw/beside/knn_p50_ms_beside_ingest`, `28-ft-hnsw/pipeline-n3/acked_docs_per_s`, `28-ft-hnsw/pipeline-n3/build_docs_per_s`, `28-ft-hnsw/pipeline-n3/knn_p99_ms_ef100`, `28-ft-hnsw/pipeline-n3/knn_qps_ef100`, `28-ft-hnsw/pipeline-n3/knn_recall_at_10`, `28-ft-hnsw/pipeline-n3/rss_per_doc`, `28-ft-hnsw/pipeline/acked_docs_per_s`, `28-ft-hnsw/pipeline/build_docs_per_s`, `28-ft-hnsw/pipeline/knn_p99_ms_ef100`, `28-ft-hnsw/pipeline/knn_qps_ef100`, `28-ft-hnsw/pipeline/knn_recall_at_10`, `28-ft-hnsw/pipeline/rss_per_doc`, `30-script-call-cost/scripts/lock_calls_per_s`, `30-script-call-cost/scripts/lock_cpu_us_per_call`, `30-script-call-cost/scripts/lock_tag_calls_per_s`, `30-script-call-cost/scripts/lock_tag_cpu_us_per_call`, `30-script-call-cost/scripts/return1_calls_per_s`, `30-script-call-cost/scripts/return1_cpu_us_per_call`, `30-script-call-cost/scripts/return1_tag_calls_per_s`, `30-script-call-cost/scripts/return1_tag_cpu_us_per_call`, `30-script-call-cost/scripts/tyk_calls_per_s`, `30-script-call-cost/scripts/tyk_cpu_us_per_call`, `30-script-call-cost/scripts/tyk_tag_calls_per_s`, `30-script-call-cost/scripts/tyk_tag_cpu_us_per_call`, `32-default-threads/shared/default_threads`, `32-default-threads/shared/get_c50_rps_best`, `32-default-threads/shared/get_c50_rps_best_threads`, `32-default-threads/shared/get_c50_rps_default`, `32-default-threads/shared/get_c50_rps_default_vs_best`, `32-default-threads/shared/pubsub_lost`, `32-default-threads/shared/pubsub_per_s_best`, `32-default-threads/shared/pubsub_per_s_best_threads`, `32-default-threads/shared/pubsub_per_s_default`, `32-default-threads/shared/pubsub_per_s_default_vs_best`, `32-default-threads/shared/set_p16_rps_best`, `32-default-threads/shared/set_p16_rps_best_threads`, `32-default-threads/shared/set_p16_rps_default`, `32-default-threads/shared/set_p16_rps_default_vs_best`, `32-default-threads/shared/xadd5_rps_best`, `32-default-threads/shared/xadd5_rps_best_threads`, `32-default-threads/shared/xadd5_rps_default`, `32-default-threads/shared/xadd5_rps_default_vs_best`, `33-ft-aggregate-groupby/docs2m/avg_groups`, `33-ft-aggregate-groupby/docs2m/avg_ms`, `33-ft-aggregate-groupby/docs2m/bytes_per_doc`, `33-ft-aggregate-groupby/docs2m/count_groups`, `33-ft-aggregate-groupby/docs2m/count_ms`, `33-ft-aggregate-groupby/docs2m/filtered_groups`, `33-ft-aggregate-groupby/docs2m/filtered_ms`, `33-ft-aggregate-groupby/docs2m/load_s`, `33-ft-aggregate-groupby/docs2m/postings_ids_mib`, `33-ft-aggregate-groupby/docs2m/postings_numeric_mib`, `33-ft-aggregate-groupby/docs2m/postings_tag_mib`, `33-ft-aggregate-groupby/docs2m/rss_loaded_mib`, `33-ft-aggregate-groupby/docs2m/rss_peak_load_mib`, `33-ft-aggregate-groupby/docs2m/rss_peak_mib`, `33-ft-aggregate-groupby/docs2m/text_docs_mib`, `33-ft-aggregate-groupby/docs2m/text_postings_mib`, `33-ft-aggregate-groupby/docs2m/text_terms_mib`, `33-ft-aggregate-groupby/docs2m/used_memory_mib`, `37-zrandmember-by-count/n100k/bad_replies`, `37-zrandmember-by-count/n100k/c1000_srv_us`, `37-zrandmember-by-count/n100k/c1000_us`, `37-zrandmember-by-count/n100k/c1000_ws_srv_us`, `37-zrandmember-by-count/n100k/c1000_ws_us`, `37-zrandmember-by-count/n100k/c10_srv_us`, `37-zrandmember-by-count/n100k/c10_us`, `37-zrandmember-by-count/n100k/c10_ws_srv_us`, `37-zrandmember-by-count/n100k/c10_ws_us`, `37-zrandmember-by-count/n100k/c1_srv_us`, `37-zrandmember-by-count/n100k/c1_us`, `37-zrandmember-by-count/n100k/c1_ws_srv_us`, `37-zrandmember-by-count/n100k/c1_ws_us`, `37-zrandmember-by-count/n100k/m1000_srv_us`, `37-zrandmember-by-count/n100k/m1000_us`, `37-zrandmember-by-count/n100k/m1000_ws_srv_us`, `37-zrandmember-by-count/n100k/m1000_ws_us`, `37-zrandmember-by-count/n100k/m10_srv_us`, `37-zrandmember-by-count/n100k/m10_us`, `37-zrandmember-by-count/n100k/m10_ws_srv_us`, `37-zrandmember-by-count/n100k/m10_ws_us`, `37-zrandmember-by-count/n100k/none_srv_us`, `37-zrandmember-by-count/n100k/none_us`, `37-zrandmember-by-count/n100k/zcard`, `37-zrandmember-by-count/n1k/bad_replies`, `37-zrandmember-by-count/n1k/c1000_srv_us`, `37-zrandmember-by-count/n1k/c1000_us`, `37-zrandmember-by-count/n1k/c1000_ws_srv_us`, `37-zrandmember-by-count/n1k/c1000_ws_us`, `37-zrandmember-by-count/n1k/c10_srv_us`, `37-zrandmember-by-count/n1k/c10_us`, `37-zrandmember-by-count/n1k/c10_ws_srv_us`, `37-zrandmember-by-count/n1k/c10_ws_us`, `37-zrandmember-by-count/n1k/c1_srv_us`, `37-zrandmember-by-count/n1k/c1_us`, `37-zrandmember-by-count/n1k/c1_ws_srv_us`, `37-zrandmember-by-count/n1k/c1_ws_us`, `37-zrandmember-by-count/n1k/m1000_srv_us`, `37-zrandmember-by-count/n1k/m1000_us`, `37-zrandmember-by-count/n1k/m1000_ws_srv_us`, `37-zrandmember-by-count/n1k/m1000_ws_us`, `37-zrandmember-by-count/n1k/m10_srv_us`, `37-zrandmember-by-count/n1k/m10_us`, `37-zrandmember-by-count/n1k/m10_ws_srv_us`, `37-zrandmember-by-count/n1k/m10_ws_us`, `37-zrandmember-by-count/n1k/none_srv_us`, `37-zrandmember-by-count/n1k/none_us`, `37-zrandmember-by-count/n1k/zcard`, `37-zrandmember-by-count/n1m/bad_replies`, `37-zrandmember-by-count/n1m/c1000_srv_us`, `37-zrandmember-by-count/n1m/c1000_us`, `37-zrandmember-by-count/n1m/c1000_ws_srv_us`, `37-zrandmember-by-count/n1m/c1000_ws_us`, `37-zrandmember-by-count/n1m/c10_srv_us`, `37-zrandmember-by-count/n1m/c10_us`, `37-zrandmember-by-count/n1m/c10_ws_srv_us`, `37-zrandmember-by-count/n1m/c10_ws_us`, `37-zrandmember-by-count/n1m/c1_srv_us`, `37-zrandmember-by-count/n1m/c1_us`, `37-zrandmember-by-count/n1m/c1_ws_srv_us`, `37-zrandmember-by-count/n1m/c1_ws_us`, `37-zrandmember-by-count/n1m/m1000_srv_us`, `37-zrandmember-by-count/n1m/m1000_us`, `37-zrandmember-by-count/n1m/m1000_ws_srv_us`, `37-zrandmember-by-count/n1m/m1000_ws_us`, `37-zrandmember-by-count/n1m/m10_srv_us`, `37-zrandmember-by-count/n1m/m10_us`, `37-zrandmember-by-count/n1m/m10_ws_srv_us`, `37-zrandmember-by-count/n1m/m10_ws_us`, `37-zrandmember-by-count/n1m/none_srv_us`, `37-zrandmember-by-count/n1m/none_us`, `37-zrandmember-by-count/n1m/zcard`, `45-json-embedding-memory/flat/bytes_per_doc`, `45-json-embedding-memory/flat/get_same`, `45-json-embedding-memory/flat/json_debug_memory_embedding`, `45-json-embedding-memory/flat/knn_hits`, `45-json-embedding-memory/flat/load_s`, `45-json-embedding-memory/flat/memory_usage_per_doc`, `45-json-embedding-memory/flat/peak_per_doc`, `45-json-embedding-memory/flat/rss_per_doc`, `45-json-embedding-memory/hnsw/bytes_per_doc`, `45-json-embedding-memory/hnsw/get_same`, `45-json-embedding-memory/hnsw/json_debug_memory_embedding`, `45-json-embedding-memory/hnsw/knn_hits`, `45-json-embedding-memory/hnsw/load_s`, `45-json-embedding-memory/hnsw/memory_usage_per_doc`, `45-json-embedding-memory/hnsw/peak_per_doc`, `45-json-embedding-memory/hnsw/rss_per_doc`, `45-json-embedding-memory/plain/bytes_per_doc`, `45-json-embedding-memory/plain/get_same`, `45-json-embedding-memory/plain/json_debug_memory_embedding`, `45-json-embedding-memory/plain/load_s`, `45-json-embedding-memory/plain/memory_usage_per_doc`, `45-json-embedding-memory/plain/number_forms_kept`, `45-json-embedding-memory/plain/peak_per_doc`, `45-json-embedding-memory/plain/rss_per_doc`, `48-zset-rank-range/n100k/bad_replies`, `48-zset-rank-range/n100k/zadd_new_srv_us`, `48-zset-rank-range/n100k/zcard`, `48-zset-rank-range/n100k/zcard_after`, `48-zset-rank-range/n100k/zcount_srv_us`, `48-zset-rank-range/n100k/zcount_us`, `48-zset-rank-range/n100k/zincrby_move_srv_us`, `48-zset-rank-range/n100k/zrange_deep_srv_us`, `48-zset-rank-range/n100k/zrange_deep_us`, `48-zset-rank-range/n100k/zrangebyscore_10_srv_us`, `48-zset-rank-range/n100k/zrangebyscore_10_us`, `48-zset-rank-range/n100k/zrangebyscore_off_srv_us`, `48-zset-rank-range/n100k/zrangebyscore_off_us`, `48-zset-rank-range/n100k/zrank_srv_us`, `48-zset-rank-range/n100k/zrank_us`, `48-zset-rank-range/n100k/zrem_srv_us`, `48-zset-rank-range/n100k/zrevrank_srv_us`, `48-zset-rank-range/n100k/zrevrank_us`, `48-zset-rank-range/n1k/bad_replies`, `48-zset-rank-range/n1k/zadd_new_srv_us`, `48-zset-rank-range/n1k/zcard`, `48-zset-rank-range/n1k/zcard_after`, `48-zset-rank-range/n1k/zcount_srv_us`, `48-zset-rank-range/n1k/zcount_us`, `48-zset-rank-range/n1k/zincrby_move_srv_us`, `48-zset-rank-range/n1k/zrange_deep_srv_us`, `48-zset-rank-range/n1k/zrange_deep_us`, `48-zset-rank-range/n1k/zrangebyscore_10_srv_us`, `48-zset-rank-range/n1k/zrangebyscore_10_us`, `48-zset-rank-range/n1k/zrangebyscore_off_srv_us`, `48-zset-rank-range/n1k/zrangebyscore_off_us`, `48-zset-rank-range/n1k/zrank_srv_us`, `48-zset-rank-range/n1k/zrank_us`, `48-zset-rank-range/n1k/zrem_srv_us`, `48-zset-rank-range/n1k/zrevrank_srv_us`, `48-zset-rank-range/n1k/zrevrank_us`, `48-zset-rank-range/n1m/bad_replies`, `48-zset-rank-range/n1m/zadd_new_srv_us`, `48-zset-rank-range/n1m/zcard`, `48-zset-rank-range/n1m/zcard_after`, `48-zset-rank-range/n1m/zcount_srv_us`, `48-zset-rank-range/n1m/zcount_us`, `48-zset-rank-range/n1m/zincrby_move_srv_us`, `48-zset-rank-range/n1m/zrange_deep_srv_us`, `48-zset-rank-range/n1m/zrange_deep_us`, `48-zset-rank-range/n1m/zrangebyscore_10_srv_us`, `48-zset-rank-range/n1m/zrangebyscore_10_us`, `48-zset-rank-range/n1m/zrangebyscore_off_srv_us`, `48-zset-rank-range/n1m/zrangebyscore_off_us`, `48-zset-rank-range/n1m/zrank_srv_us`, `48-zset-rank-range/n1m/zrank_us`, `48-zset-rank-range/n1m/zrem_srv_us`, `48-zset-rank-range/n1m/zrevrank_srv_us`, `48-zset-rank-range/n1m/zrevrank_us`, `52-small-lists-memory/load-batch/list_len`, `52-small-lists-memory/load-batch/push_s`, `52-small-lists-memory/load-batch/rss_per_element`, `52-small-lists-memory/load-batch/usage_one`, `52-small-lists-memory/load-batch/used_per_element`, `52-small-lists-memory/load/list_len`, `52-small-lists-memory/load/push_s`, `52-small-lists-memory/load/rss_per_element`, `52-small-lists-memory/load/usage_one`, `52-small-lists-memory/load/used_per_element`, `52-small-lists-memory/size32/list_len`, `52-small-lists-memory/size32/push_s`, `52-small-lists-memory/size32/rss_per_element`, `52-small-lists-memory/size32/usage_one`, `52-small-lists-memory/size32/used_per_element`, `52-small-lists-memory/size64/list_len`, `52-small-lists-memory/size64/push_s`, `52-small-lists-memory/size64/rss_per_element`, `52-small-lists-memory/size64/usage_one`, `52-small-lists-memory/size64/used_per_element`, `52-small-lists-memory/timeline/list_len`, `52-small-lists-memory/timeline/push_s`, `52-small-lists-memory/timeline/rss_per_element`, `52-small-lists-memory/timeline/usage_one`, `52-small-lists-memory/timeline/used_per_element`, `52-small-lists-memory/tiny/list_len`, `52-small-lists-memory/tiny/push_s`, `52-small-lists-memory/tiny/rss_per_element`, `52-small-lists-memory/tiny/usage_one`, `52-small-lists-memory/tiny/used_per_element`, `53-large-string-writes/s64m/append_1k_srv_us`, `53-large-string-writes/s64m/append_1k_strlen`, `53-large-string-writes/s64m/append_1k_us`, `53-large-string-writes/s64m/append_3b_srv_us`, `53-large-string-writes/s64m/append_3b_strlen`, `53-large-string-writes/s64m/append_3b_us`, `53-large-string-writes/s64m/bad_replies`, `53-large-string-writes/s64m/bitfield_get_srv_us`, `53-large-string-writes/s64m/bitfield_get_us`, `53-large-string-writes/s64m/setbit_change_srv_us`, `53-large-string-writes/s64m/setbit_change_us`, `53-large-string-writes/s64m/setbit_noop_srv_us`, `53-large-string-writes/s64m/setbit_noop_us`, `53-large-string-writes/s64m/setrange_gap_srv_us`, `53-large-string-writes/s64m/setrange_gap_strlen`, `53-large-string-writes/s64m/setrange_gap_us`, `53-large-string-writes/s64m/setrange_grow_srv_us`, `53-large-string-writes/s64m/setrange_grow_strlen`, `53-large-string-writes/s64m/setrange_grow_us`, `55-idle-connection-memory/tokio-idle/clients`, `55-idle-connection-memory/tokio-idle/open_s`, `55-idle-connection-memory/tokio-idle/rss_per_conn`, `55-idle-connection-memory/tokio-idle/used_per_conn`, `55-idle-connection-memory/tokio-ping/clients`, `55-idle-connection-memory/tokio-ping/open_s`, `55-idle-connection-memory/tokio-ping/rss_per_conn`, `55-idle-connection-memory/tokio-ping/used_per_conn`, `55-idle-connection-memory/uring-idle/clients`, `55-idle-connection-memory/uring-idle/open_s`, `55-idle-connection-memory/uring-idle/rss_per_conn`, `55-idle-connection-memory/uring-idle/used_per_conn`, `55-idle-connection-memory/uring-ping/clients`, `55-idle-connection-memory/uring-ping/open_s`, `55-idle-connection-memory/uring-ping/rss_per_conn`, `55-idle-connection-memory/uring-ping/used_per_conn`, `57-xinfo-stream-nodes/per-node/radix_tree_keys`, `57-xinfo-stream-nodes/per-node/xadd_alone_avg_ms`, `57-xinfo-stream-nodes/per-node/xadd_alone_max_ms`, `57-xinfo-stream-nodes/per-node/xadd_alone_p99_ms`, `57-xinfo-stream-nodes/per-node/xadd_beside_avg_ms`, `57-xinfo-stream-nodes/per-node/xadd_beside_max_ms`, `57-xinfo-stream-nodes/per-node/xadd_beside_p99_ms`, `57-xinfo-stream-nodes/per-node/xinfo_avg_ms`, `57-xinfo-stream-nodes/per-node/xinfo_beside_avg_ms`, `57-xinfo-stream-nodes/per-node/xinfo_beside_calls`, `57-xinfo-stream-nodes/per-node/xinfo_p99_ms`, `57-xinfo-stream-nodes/per-node/xinfo_srv_us`, `57-xinfo-stream-nodes/s1m/radix_tree_keys`, `57-xinfo-stream-nodes/s1m/xadd_alone_avg_ms`, `57-xinfo-stream-nodes/s1m/xadd_alone_max_ms`, `57-xinfo-stream-nodes/s1m/xadd_alone_p99_ms`, `57-xinfo-stream-nodes/s1m/xadd_beside_avg_ms`, `57-xinfo-stream-nodes/s1m/xadd_beside_max_ms`, `57-xinfo-stream-nodes/s1m/xadd_beside_p99_ms`, `57-xinfo-stream-nodes/s1m/xinfo_avg_ms`, `57-xinfo-stream-nodes/s1m/xinfo_beside_avg_ms`, `57-xinfo-stream-nodes/s1m/xinfo_beside_calls`, `57-xinfo-stream-nodes/s1m/xinfo_p99_ms`, `57-xinfo-stream-nodes/s1m/xinfo_srv_us`, `58-rss-per-key/10k-4k/rss_mb`, `58-rss-per-key/10k-4k/rss_over_used`, `58-rss-per-key/10k-4k/used_mb`, `58-rss-per-key/10k-mixed-conns/rss_mb`, `58-rss-per-key/10k-mixed-conns/rss_over_used`, `58-rss-per-key/10k-mixed-conns/used_mb`, `58-rss-per-key/10k-mixed/rss_mb`, `58-rss-per-key/10k-mixed/rss_over_used`, `58-rss-per-key/10k-mixed/used_mb`, `58-rss-per-key/200k-4k/rss_mb`, `58-rss-per-key/200k-4k/rss_over_used`, `58-rss-per-key/200k-4k/used_mb`, `58-rss-per-key/50k-4k/rss_mb`, `58-rss-per-key/50k-4k/rss_over_used`, `58-rss-per-key/50k-4k/used_mb`, `58-rss-per-key/full-10k-4k/rss_mb`, `58-rss-per-key/full-10k-4k/rss_over_used`, `58-rss-per-key/full-10k-4k/used_mb`, `58-rss-per-key/full-10k-mixed-conns/rss_mb`, `58-rss-per-key/full-10k-mixed-conns/rss_over_used`, `58-rss-per-key/full-10k-mixed-conns/used_mb`, `58-rss-per-key/full-10k-mixed/rss_mb`, `58-rss-per-key/full-10k-mixed/rss_over_used`, `58-rss-per-key/full-10k-mixed/used_mb`, `58-rss-per-key/full-200k-4k/rss_mb`, `58-rss-per-key/full-200k-4k/rss_over_used`, `58-rss-per-key/full-200k-4k/used_mb`, `58-rss-per-key/full-50k-4k/rss_mb`, `58-rss-per-key/full-50k-4k/rss_over_used`, `58-rss-per-key/full-50k-4k/used_mb`, `58-rss-per-key/full-idle/rss_mb`, `58-rss-per-key/full-idle/used_mb`, `58-rss-per-key/idle/rss_mb`, `58-rss-per-key/idle/used_mb`, `59-zremrangebylex/n100k/bad_replies`, `59-zremrangebylex/n100k/empty_srv_us`, `59-zremrangebylex/n100k/empty_us`, `59-zremrangebylex/n100k/remove10_srv_us`, `59-zremrangebylex/n100k/remove10_us`, `59-zremrangebylex/n100k/zcard`, `59-zremrangebylex/n100k/zcard_after`, `59-zremrangebylex/n10k/bad_replies`, `59-zremrangebylex/n10k/empty_srv_us`, `59-zremrangebylex/n10k/empty_us`, `59-zremrangebylex/n10k/remove10_srv_us`, `59-zremrangebylex/n10k/remove10_us`, `59-zremrangebylex/n10k/zcard`, `59-zremrangebylex/n10k/zcard_after`, `59-zremrangebylex/n1m/bad_replies`, `59-zremrangebylex/n1m/empty_srv_us`, `59-zremrangebylex/n1m/empty_us`, `59-zremrangebylex/n1m/remove10_srv_us`, `59-zremrangebylex/n1m/remove10_us`, `59-zremrangebylex/n1m/zcard`, `59-zremrangebylex/n1m/zcard_after`, `60-instruction-counts/access/access_overhead_pct_GET_100_p16`, `60-instruction-counts/access/access_overhead_pct_GET_1K_p16`, `60-instruction-counts/access/access_overhead_pct_HGET`, `60-instruction-counts/access/access_overhead_pct_INCR`, `60-instruction-counts/access/access_overhead_pct_LPOP`, `60-instruction-counts/access/access_overhead_pct_LPUSH`, `60-instruction-counts/access/access_overhead_pct_MGET16`, `60-instruction-counts/access/access_overhead_pct_SET_100_p16`, `60-instruction-counts/access/access_overhead_pct_SET_1K_p16`, `60-instruction-counts/access/ir_GET_100_p16_no`, `60-instruction-counts/access/ir_GET_100_p16_yes`, `60-instruction-counts/access/ir_GET_1K_p16_no`, `60-instruction-counts/access/ir_GET_1K_p16_yes`, `60-instruction-counts/access/ir_HGET_no`, `60-instruction-counts/access/ir_HGET_yes`, `60-instruction-counts/access/ir_INCR_no`, `60-instruction-counts/access/ir_INCR_yes`, `60-instruction-counts/access/ir_LPOP_no`, `60-instruction-counts/access/ir_LPOP_yes`, `60-instruction-counts/access/ir_LPUSH_no`, `60-instruction-counts/access/ir_LPUSH_yes`, `60-instruction-counts/access/ir_MGET16_no`, `60-instruction-counts/access/ir_MGET16_yes`, `60-instruction-counts/access/ir_SET_100_p16_no`, `60-instruction-counts/access/ir_SET_100_p16_yes`, `60-instruction-counts/access/ir_SET_1K_p16_no`, `60-instruction-counts/access/ir_SET_1K_p16_yes`, `60-instruction-counts/core/ir_DEL`, `60-instruction-counts/core/ir_GET_100`, `60-instruction-counts/core/ir_GET_1K`, `60-instruction-counts/core/ir_INCR`, `60-instruction-counts/core/ir_LPOP`, `60-instruction-counts/core/ir_LPUSH`, `60-instruction-counts/core/ir_RPUSH`, `60-instruction-counts/core/ir_SET_100`, `60-instruction-counts/core/ir_SET_1K`, `60-instruction-counts/hashes/ir_HDEL_HSET_H10`, `60-instruction-counts/hashes/ir_HDEL_HSET_H100000`, `60-instruction-counts/hashes/ir_HDEL_HSET_H128`, `60-instruction-counts/hashes/ir_HGETALL_H10`, `60-instruction-counts/hashes/ir_HGETALL_H100000`, `60-instruction-counts/hashes/ir_HGETALL_H128`, `60-instruction-counts/hashes/ir_HGET_HIT_H10`, `60-instruction-counts/hashes/ir_HGET_HIT_H100000`, `60-instruction-counts/hashes/ir_HGET_HIT_H128`, `60-instruction-counts/hashes/ir_HINCRBY_H10`, `60-instruction-counts/hashes/ir_HINCRBY_H100000`, `60-instruction-counts/hashes/ir_HINCRBY_H128`, `60-instruction-counts/hashes/ir_HMGET_H10`, `60-instruction-counts/hashes/ir_HMGET_H100000`, `60-instruction-counts/hashes/ir_HMGET_H128`, `60-instruction-counts/hashes/ir_HSET_H10`, `60-instruction-counts/hashes/ir_HSET_H100000`, `60-instruction-counts/hashes/ir_HSET_H128`, `60-instruction-counts/search/ir_aggregate_filter_knn_ttl0`, `60-instruction-counts/search/ir_aggregate_filter_knn_ttl1`, `60-instruction-counts/search/ir_aggregate_knn_ttl0`, `60-instruction-counts/search/ir_aggregate_knn_ttl1`, `60-instruction-counts/search/ir_search_filter_knn_ttl0`, `60-instruction-counts/search/ir_search_filter_knn_ttl1`, `60-instruction-counts/search/ir_search_knn_ttl0`, `60-instruction-counts/search/ir_search_knn_ttl1`, `60-instruction-counts/search/ir_search_tag_ttl0`, `60-instruction-counts/search/ir_search_tag_ttl1`, `60-instruction-counts/sets/ir_SADD_I512`, `60-instruction-counts/sets/ir_SADD_S100000`, `60-instruction-counts/sets/ir_SADD_S128`, `60-instruction-counts/sets/ir_SINTERSTORE_S100000`, `60-instruction-counts/sets/ir_SISMEMBER_HIT_I512`, `60-instruction-counts/sets/ir_SISMEMBER_HIT_S100000`, `60-instruction-counts/sets/ir_SISMEMBER_HIT_S128`, `60-instruction-counts/sets/ir_SMEMBERS_S100000`, `60-instruction-counts/sets/ir_SMISMEMBER_I512`, `60-instruction-counts/sets/ir_SMISMEMBER_S100000`, `60-instruction-counts/sets/ir_SMISMEMBER_S128`, `60-instruction-counts/sets/ir_SPOP_SADD_I512`, `60-instruction-counts/sets/ir_SPOP_SADD_S100000`, `60-instruction-counts/sets/ir_SPOP_SADD_S128`, `60-instruction-counts/sets/ir_SREM_SADD_I512`, `60-instruction-counts/sets/ir_SREM_SADD_S100000`, `60-instruction-counts/sets/ir_SREM_SADD_S128`, `60-instruction-counts/sets/ir_SUNIONSTORE_S100000`, `60-instruction-counts/stream/ir_SET_100`, `60-instruction-counts/stream/ir_SET_100_AOF`, `60-instruction-counts/stream/ir_SET_100_BACKLOG`, `60-instruction-counts/stream/ir_SET_100_REPLICA`, `60-instruction-counts/tags/ir_EVALSHA_ALONE`, `60-instruction-counts/tags/ir_EVALSHA_TAG`, `60-instruction-counts/tags/ir_GET_100`, `60-instruction-counts/tags/ir_GET_TAG`, `60-instruction-counts/tags/ir_MGET10`, `60-instruction-counts/tags/ir_MULTI_2SET`, `60-instruction-counts/tags/ir_SET_100`, `60-instruction-counts/tags/ir_SET_TAG`, `60-instruction-counts/zsets/ir_GEOSEARCH_Z100000`, `60-instruction-counts/zsets/ir_GEOSEARCH_Z128`, `60-instruction-counts/zsets/ir_ZADD_EXISTING_Z100000`, `60-instruction-counts/zsets/ir_ZADD_EXISTING_Z128`, `60-instruction-counts/zsets/ir_ZADD_ZREMRANGEBYRANK_Z100000`, `60-instruction-counts/zsets/ir_ZADD_ZREMRANGEBYRANK_Z128`, `60-instruction-counts/zsets/ir_ZCOUNT_Z100000`, `60-instruction-counts/zsets/ir_ZCOUNT_Z128`, `60-instruction-counts/zsets/ir_ZINCRBY_Z100000`, `60-instruction-counts/zsets/ir_ZINCRBY_Z128`, `60-instruction-counts/zsets/ir_ZLEXCOUNT_EQ_Z100000`, `60-instruction-counts/zsets/ir_ZLEXCOUNT_EQ_Z128`, `60-instruction-counts/zsets/ir_ZPOPMIN_ZADD_Z100000`, `60-instruction-counts/zsets/ir_ZPOPMIN_ZADD_Z128`, `60-instruction-counts/zsets/ir_ZRANGEBYLEX_EQ_Z100000`, `60-instruction-counts/zsets/ir_ZRANGEBYLEX_EQ_Z128`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_OFFSET_Z100000`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_OFFSET_Z128`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_Z100000`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_Z128`, `60-instruction-counts/zsets/ir_ZRANGE_0_9_Z100000`, `60-instruction-counts/zsets/ir_ZRANGE_0_9_Z128`, `60-instruction-counts/zsets/ir_ZRANGE_DEEP_Z100000`, `60-instruction-counts/zsets/ir_ZRANGE_DEEP_Z128`, `60-instruction-counts/zsets/ir_ZRANK_Z100000`, `60-instruction-counts/zsets/ir_ZRANK_Z128`, `60-instruction-counts/zsets/ir_ZREVRANK_Z100000`, `60-instruction-counts/zsets/ir_ZREVRANK_Z128`, `60-instruction-counts/zsets/ir_ZSCORE_Z100000`, `60-instruction-counts/zsets/ir_ZSCORE_Z128`, `61-eviction-soak/allkeys-lfu/evicted`, `61-eviction-soak/allkeys-lfu/fruitless_logs`, `61-eviction-soak/allkeys-lfu/oom`, `61-eviction-soak/allkeys-lfu/oom_other`, `61-eviction-soak/allkeys-lfu/oom_per_million`, `61-eviction-soak/allkeys-lfu/oom_queues_behind`, `61-eviction-soak/allkeys-lfu/peak_over_held`, `61-eviction-soak/allkeys-lfu/writes`, `61-eviction-soak/allkeys-lru/evicted`, `61-eviction-soak/allkeys-lru/fruitless_logs`, `61-eviction-soak/allkeys-lru/oom`, `61-eviction-soak/allkeys-lru/oom_other`, `61-eviction-soak/allkeys-lru/oom_per_million`, `61-eviction-soak/allkeys-lru/oom_queues_behind`, `61-eviction-soak/allkeys-lru/peak_over_held`, `61-eviction-soak/allkeys-lru/writes`, `62-probabilistic-types/one-key/cf_add_per_s`, `62-probabilistic-types/one-key/cf_exists_per_s`, `62-probabilistic-types/one-key/cms_incrby_per_s`, `62-probabilistic-types/one-key/cms_query_per_s`, `62-probabilistic-types/one-key/tdigest_add_per_s`, `62-probabilistic-types/one-key/tdigest_quantile_per_s`, `62-probabilistic-types/one-key/topk_add_per_s`, `62-probabilistic-types/one-key/topk_query_per_s`

