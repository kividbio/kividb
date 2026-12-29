# Regression suite: release-1.3.0-d8s_v5

Verdict: **INVALID** (1 failed)

Why the run is invalid:

- VM size 'Standard_D8s_v5' differs from the Standard_D4s_v5 that 35-tokio-pipelined-reads, 47-bgsave-collections were recorded on

- WARN: candidate was built by rustc 1.100.1 and v1_2_2 by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2
- WARN: candidate_full was built by rustc 1.100.1 and v1_2_2_full by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2

- Machine: Standard_D8s_v5, 8 vCPU, Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz, kernel 7.0.0-1017-azure, glibc 2.39
- CPU: recorded on INTEL(R) XEON(R) PLATINUM 8573C / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz / Intel(R) Xeon(R) Platinum 8473C; now Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz
- calibration (indicative only): 93.5 ms for a fixed sha256 loop, 8 cores
- Client: Python 3.12.3, redis-py 5.2.1
- v1_2_2: `kividb 1.2.2`, sha256 `38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e`, rustc 1.100.0
- candidate: `kividb 1.3.0 (default build: no Lua, no TLS)`, sha256 `dd35dcacc0e048e33021f8d23642ef51985a86c0a3a6f762fa71817fd45e610d`, rustc 1.100.1
- redis: `Redis server v=8.10.2 sha=00000000:1 malloc=jemalloc-5.3.0 bits=64 build=75a9b36b1f0aa00`, sha256 `b0cd304980112fa6cd8dced524fdd6b136fd8efb802f5cf9e81610051a11891c`
- v1_2_2_full: `kividb 1.2.2`, sha256 `ac5e05fe1274fd1167780e512bc03aa103340f42525a2cef4a2a762e47317ad5`, rustc 1.100.0
- candidate_full: `kividb 1.3.0 (full build: Lua, TLS)`, sha256 `867b74c4717defc95d0cf6b2004dd6b1d60ae6491ac35cd0c1f3e214d5af554c`, rustc 1.100.1
- --min-cpus-only: just the suites that declare min_cpus
- candidate commit: `d013eed5`
- date: 2026-12-11; FULL=1, SCALE=1
- run time: 04-long-commands 351s, 18-mastodon-feed-fanout 778s, 19-hash-memory 393s, 20-envoy-ratelimit 444s, 29-unpipelined-commands 964s, 31-zset-memory 354s, 34-kong-ratelimit 3503s, 35-tokio-pipelined-reads 117s, 36-litellm-ratelimit 1602s, 38-centrifuge-history 725s, 39-bgsave-strings 99s, 40-wp-object-cache 337s, 41-ft-hnsw-vs-redis 498s, 42-alone-scripts-mix 2460s, 43-slab-churn 2326s, 44-vector-sets-hnsw 2213s, 46-values-near-slab-limits 2112s, 47-bgsave-collections 264s, 49-request-response 1549s, 50-keys-wildcard 90s, 51-filtered-flat-knn 699s, 54-yii2-mutex 110s, 56-burst-between-commands 22s, 63-scripts-one-key 477s, 64-ft-and-small-large 181s

Host speed (this host vs the recorded one; 1.00 = same, below 1 = slower), from v1.2.2 measured in both sessions: global 1.00x over 292 metrics
- 04-long-commands/tokio: 1.02x (3 metrics)
- 04-long-commands/uring: 0.99x (3 metrics)
- 04-long-commands/uring1: 1.00x (5 metrics)
- 18-mastodon-feed-fanout/default: 1.00x (3 metrics)
- 19-hash-memory/plain: 0.96x (7 metrics)
- 19-hash-memory/small-table: 1.02x (1 metrics, too few: the recording host's factor is used)
- 19-hash-memory/ttl: 1.00x (7 metrics)
- 20-envoy-ratelimit/default: 0.99x (2 metrics, too few: the recording host's factor is used)
- 31-zset-memory/float: 1.05x (7 metrics)
- 31-zset-memory/int: 1.02x (7 metrics)
- 34-kong-ratelimit/default: 1.00x (8 metrics)
- 34-kong-ratelimit/serial: 0.97x (8 metrics)
- 35-tokio-pipelined-reads/tokio: 0.98x (3 metrics)
- 36-litellm-ratelimit/default: 0.98x (10 metrics)
- 38-centrifuge-history/default: 0.99x (10 metrics)
- 38-centrifuge-history/threads4: 1.00x (10 metrics)
- 40-wp-object-cache/d2048: 1.00x (2 metrics, too few: the recording host's factor is used)
- 40-wp-object-cache/d512: 1.00x (2 metrics, too few: the recording host's factor is used)
- 41-ft-hnsw-vs-redis/d384: 0.78x (9 metrics)
- 41-ft-hnsw-vs-redis/d64: 0.91x (10 metrics)
- 42-alone-scripts-mix/default: 1.01x (14 metrics)
- 43-slab-churn/pass-latency: 1.02x (4 metrics)
- 44-vector-sets-hnsw/glove100_100k: 1.04x (5 metrics)
- 44-vector-sets-hnsw/laion768_100k: 1.03x (5 metrics)
- 44-vector-sets-hnsw/laion768_100k_noquant: 1.00x (5 metrics)
- 44-vector-sets-hnsw/sift128_100k: 1.04x (5 metrics)
- 44-vector-sets-hnsw/sift128_100k_default: 0.98x (5 metrics)
- 44-vector-sets-hnsw/sift128_100k_noquant: 1.01x (5 metrics)
- 44-vector-sets-hnsw/sift128_10k: 1.00x (5 metrics)
- 44-vector-sets-hnsw/sift128_1m: 1.01x (5 metrics)
- 46-values-near-slab-limits/near-2k: 0.88x (6 metrics)
- 46-values-near-slab-limits/near-4k: 0.87x (16 metrics)
- 46-values-near-slab-limits/near-max: 0.90x (7 metrics)
- 49-request-response/uring4: 1.05x (15 metrics)
- 50-keys-wildcard/uring4: 0.99x (8 metrics)
- 51-filtered-flat-knn/flat1536: 1.03x (11 metrics)
- 54-yii2-mutex/uring4: 1.00x (5 metrics)
- 56-burst-between-commands/tokio: 1.03x (2 metrics, too few: the recording host's factor is used)
- 56-burst-between-commands/uring: 1.01x (2 metrics, too few: the recording host's factor is used)
- 63-scripts-one-key/uring2: 0.97x (12 metrics)
- 63-scripts-one-key/uring4: 1.01x (12 metrics)
- 64-ft-and-small-large/gorse-1m: 1.07x (21 metrics)
- recorded on Standard_D4s_v5 / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz: 0.98x (3 metrics)
- recorded on Standard_D8s_v5 / INTEL(R) XEON(R) PLATINUM 8573C: 0.88x (55 metrics)
- recorded on Standard_D8s_v5 / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz: 1.00x (213 metrics)
- recorded on Standard_D8s_v5 / Intel(R) Xeon(R) Platinum 8473C: 1.07x (21 metrics)

## 04-long-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | dbsize | keys | 2,000,000 | 2,000,000 | 2,000,000 | 2,000,000 | bound: == 2,000,000 | pass |
| tokio | del_cmd_ms | ms | 160.9 | 97.46 | 357.6 | 135.2 | rel: <= 145.7 (10% over 132.5, recorded 135.2 scaled by host speed 1.02x (group)) | pass |
| tokio | del_probes_stalled | probes | 4 | 0 | 4 | 0 | info | info |
| tokio | del_reply | items | 1 | 1 | 1 | 1 | bound: == 1 | pass |
| tokio | del_worst_ping_max_ms | ms | 164.3 | 0.795 | 357.7 | 1.67 | bound: <= 20.00 | pass |
| tokio | del_worst_ping_ms | ms | 160.5 | 0.6 | 357.4 | 0.754 | bound: <= 20.00 | pass |
| tokio | keys_cmd_ms | ms | 136.7 | 62.40 | 229.6 | 89.24 | rel: <= 96.18 (10% over 87.44, recorded 89.24 scaled by host speed 1.02x (group))<br>vs_v1_2_2: 0.46x v1.2.2 <= 0.85x | pass<br>pass |
| tokio | keys_probes_stalled | probes | 4 | 0 | 4 | 0 | info | info |
| tokio | keys_reply | items | 11,111 | 11,111 | 11,111 | 11,111 | bound: == 11,111 | pass |
| tokio | keys_worst_ping_max_ms | ms | 124.7 | 0.697 | 218.9 | 1.91 | bound: <= 20.00 | pass |
| tokio | keys_worst_ping_ms | ms | 124.6 | 0.216 | 217.2 | 0.381 | bound: <= 20.00 | pass |
| tokio | scan_cmd_ms | ms | 279.9 | 61.70 | 479.8 | 61.63 | rel: <= 66.42 (10% over 60.39, recorded 61.63 scaled by host speed 1.02x (group)) | pass |
| tokio | scan_probes_stalled | probes | 4 | 0 | 4 | 0 | info | info |
| tokio | scan_reply | items | 11,111 | 11,111 | 11,111 | 11,111 | info | info |
| tokio | scan_worst_ping_max_ms | ms | 269.1 | 0.338 | 483.0 | 2.48 | bound: <= 20.00 | pass |
| tokio | scan_worst_ping_ms | ms | 268.5 | 0.117 | 468.5 | 0.534 | bound: <= 20.00 | pass |
| uring | dbsize | keys | 2,000,000 | 2,000,000 | - | 2,000,000 | bound: == 2,000,000 | pass |
| uring | del_cmd_ms | ms | 135.4 | 101.4 | - | 132.7 | rel: <= 147.5 (10% over 134.1, recorded 132.7 scaled by host speed 0.99x (group)) | pass |
| uring | del_least_worst_ping_ms | ms | 0.07 | 0.09 | - | 0.07 | rel: <= 10.07 (50% over 0.07, +10) | pass |
| uring | del_probes_stalled | probes | 1 | 0 | - | 0 | info | info |
| uring | del_reply | items | 1 | 1 | - | 1 | bound: == 1 | pass |
| uring | del_worst_ping_max_ms | ms | 142.4 | 0.557 | - | 0.977 | bound: <= 20.00 | pass |
| uring | del_worst_ping_ms | ms | 134.1 | 0.368 | - | 0.125 | bound: <= 20.00 | pass |
| uring | keys_cmd_ms | ms | 143.0 | 62.30 | - | 89.78 | rel: <= 99.82 (10% over 90.74, recorded 89.78 scaled by host speed 0.99x (group))<br>vs_v1_2_2: 0.44x v1.2.2 <= 0.85x | pass<br>pass |
| uring | keys_least_worst_ping_ms | ms | 0.26 | 0.07 | - | 0.06 | rel: <= 10.06 (50% over 0.06, +10) | pass |
| uring | keys_probes_stalled | probes | 1 | 0 | - | 0 | info | info |
| uring | keys_reply | items | 11,111 | 11,111 | - | 11,111 | bound: == 11,111 | pass |
| uring | keys_worst_ping_max_ms | ms | 134.3 | 5.21 | - | 6.03 | bound: <= 20.00 | pass |
| uring | keys_worst_ping_ms | ms | 132.6 | 0.183 | - | 0.604 | bound: <= 20.00 | pass |
| uring | scan_cmd_ms | ms | 285.3 | 61.86 | - | 63.79 | rel: <= 70.92 (10% over 64.48, recorded 63.79 scaled by host speed 0.99x (group)) | pass |
| uring | scan_least_worst_ping_ms | ms | 0.09 | 0.07 | - | 0.07 | rel: <= 10.07 (50% over 0.07, +10) | pass |
| uring | scan_probes_stalled | probes | 2 | 0 | - | 0 | info | info |
| uring | scan_reply | items | 11,111 | 11,111 | - | 11,111 | info | info |
| uring | scan_worst_ping_max_ms | ms | 336.1 | 7.18 | - | 0.639 | bound: <= 20.00 | pass |
| uring | scan_worst_ping_ms | ms | 274.7 | 0.984 | - | 0.13 | bound: <= 20.00 | pass |
| uring1 | dbsize | keys | 2,000,000 | 2,000,000 | - | 2,000,000 | bound: == 2,000,000 | pass |
| uring1 | del_cmd_ms | ms | 128.2 | 100.1 | - | 149.7 | rel: <= 165.2 (10% over 150.2, recorded 149.7 scaled by host speed 1.00x (group)) | pass |
| uring1 | del_get_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | del_get_p999_ms | ms | 128.4 | 0.112 | - | 0.272 | info | info |
| uring1 | del_get_worst_ms | ms | 128.4 | 0.112 | - | 0.272 | info | info |
| uring1 | del_multi_cmd_ms | ms | 130.7 | 105.3 | - | 132.4 | rel: <= 146.2 (10% over 132.9, recorded 132.4 scaled by host speed 1.00x (group)) | pass |
| uring1 | del_multi_get_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | del_multi_get_p999_ms | ms | 129.9 | 0.445 | - | 0.081 | info | info |
| uring1 | del_multi_get_worst_ms | ms | 129.9 | 0.445 | - | 0.081 | info | info |
| uring1 | del_multi_probes_stalled | probes | 4 | 0 | - | 0 | info | info |
| uring1 | del_multi_reply | items | 2 | 2 | - | 2 | bound: == 2 | pass |
| uring1 | del_multi_set_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | del_multi_set_p999_ms | ms | 130.0 | 0.225 | - | 0.0978 | info | info |
| uring1 | del_multi_set_worst_ms | ms | 130.0 | 0.225 | - | 0.0978 | info | info |
| uring1 | del_multi_worst_ping_max_ms | ms | 134.7 | 0.769 | - | 0.0793 | bound: <= 20.00 | pass |
| uring1 | del_multi_worst_ping_ms | ms | 129.9 | 0.636 | - | 0.073 | bound: <= 20.00 | pass |
| uring1 | del_probes_stalled | probes | 4 | 0 | - | 0 | info | info |
| uring1 | del_reply | items | 1 | 1 | - | 1 | bound: == 1 | pass |
| uring1 | del_set_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | del_set_p999_ms | ms | 128.4 | 0.16 | - | 0.222 | info | info |
| uring1 | del_set_worst_ms | ms | 128.4 | 0.16 | - | 0.222 | info | info |
| uring1 | del_worst_ping_max_ms | ms | 199.9 | 0.271 | - | 4.64 | bound: <= 20.00 | pass |
| uring1 | del_worst_ping_ms | ms | 128.5 | 0.256 | - | 0.113 | bound: <= 20.00 | pass |
| uring1 | hgetall_cmd_ms | ms | 1,999 | 2,055 | - | 1,994 | rel: <= 2,201 (10% over 2,001, recorded 1,994 scaled by host speed 1.00x (group)) | pass |
| uring1 | hgetall_get_over_10ms | requests | 4 | 4 | - | 0 | info | info |
| uring1 | hgetall_get_p999_ms | ms | 2.98 | 1.1 | - | 2.67 | info | info |
| uring1 | hgetall_get_worst_ms | ms | 51.80 | 15.09 | - | 8.29 | info | info |
| uring1 | hgetall_probes_stalled | probes | 0 | 0 | - | 0 | info | info |
| uring1 | hgetall_reply | items | 1,000,000 | 1,000,000 | - | 1,000,000 | bound: == 1,000,000 | pass |
| uring1 | hgetall_set_over_10ms | requests | 4 | 4 | - | 0 | info | info |
| uring1 | hgetall_set_p999_ms | ms | 2.84 | 1.1 | - | 1.28 | info | info |
| uring1 | hgetall_set_worst_ms | ms | 51.62 | 15.07 | - | 8.29 | info | info |
| uring1 | hgetall_worst_ping_max_ms | ms | 52.16 | 16.56 | - | 10.27 | info | info |
| uring1 | hgetall_worst_ping_ms | ms | 51.69 | 15.07 | - | 8.28 | info | info |
| uring1 | keys_cmd_ms | ms | 140.6 | 66.10 | - | 92.20 | rel: <= 101.8 (10% over 92.51, recorded 92.20 scaled by host speed 1.00x (group))<br>vs_v1_2_2: 0.47x v1.2.2 <= 0.85x | pass<br>pass |
| uring1 | keys_get_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | keys_get_p999_ms | ms | 128.1 | 0.211 | - | 1.07 | info | info |
| uring1 | keys_get_worst_ms | ms | 128.1 | 0.211 | - | 1.07 | info | info |
| uring1 | keys_probes_stalled | probes | 4 | 0 | - | 0 | info | info |
| uring1 | keys_reply | items | 11,111 | 11,111 | - | 11,111 | bound: == 11,111 | pass |
| uring1 | keys_set_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | keys_set_p999_ms | ms | 128.0 | 0.943 | - | 1.11 | info | info |
| uring1 | keys_set_worst_ms | ms | 128.0 | 0.943 | - | 1.11 | info | info |
| uring1 | keys_worst_ping_max_ms | ms | 138.9 | 3.29 | - | 1.1 | bound: <= 20.00 | pass |
| uring1 | keys_worst_ping_ms | ms | 127.5 | 0.436 | - | 1.08 | bound: <= 20.00 | pass |
| uring1 | scan_cmd_ms | ms | 284.9 | 64.29 | - | 66.11 | rel: <= 72.97 (10% over 66.34, recorded 66.11 scaled by host speed 1.00x (group)) | pass |
| uring1 | scan_get_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | scan_get_p999_ms | ms | 272.2 | 0.771 | - | 0.671 | info | info |
| uring1 | scan_get_worst_ms | ms | 272.2 | 0.771 | - | 0.671 | info | info |
| uring1 | scan_probes_stalled | probes | 4 | 0 | - | 0 | info | info |
| uring1 | scan_reply | items | 11,111 | 11,111 | - | 11,111 | info | info |
| uring1 | scan_set_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | scan_set_p999_ms | ms | 272.0 | 1.4 | - | 0.707 | info | info |
| uring1 | scan_set_worst_ms | ms | 272.0 | 1.4 | - | 0.707 | info | info |
| uring1 | scan_worst_ping_max_ms | ms | 276.0 | 1.96 | - | 1.74 | bound: <= 20.00 | pass |
| uring1 | scan_worst_ping_ms | ms | 272.0 | 0.965 | - | 0.581 | bound: <= 20.00 | pass |

## 18-mastodon-feed-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | bytes_per_member | bytes | 113.2 | 66.30 | 79.56 | 80.01 | info | info |
| default | feeds | keys | 20,000 | 20,000 | 20,000 | 20,000 | bound: == 20,000 | pass |
| default | ops_c200 | ops/s | 257,350 | 272,746 | 122,736 | 260,802 | rel: >= 234,717 (10% under 260,797, recorded 260,802 scaled by host speed 1.00x (group))<br>vs_redis: 0.45x Redis <= 0.571x<br>vs_v1_2_2: 0.94x v1.2.2 <= 1.1x | pass<br>pass<br>pass |
| default | ops_c500 | ops/s | 257,158 | 267,793 | 111,380 | 258,713 | rel: >= 232,836 (10% under 258,707, recorded 258,713 scaled by host speed 1.00x (group))<br>vs_redis: 0.42x Redis <= 0.571x<br>vs_v1_2_2: 0.96x v1.2.2 <= 1.1x | pass<br>pass<br>pass |
| default | ops_paced | ops/s | 199,934 | 199,942 | 123,324 | 199,928 | info | info |
| default | p99_ms_c200 | ms | 3.94 | 1.4 | 3.13 | 1.44 | info | info |
| default | p99_ms_c500 | ms | 5.63 | 3.17 | 8.51 | 3.39 | info | info |
| default | read_p50_ms_c200 | ms | 0.535 | 0.671 | 1.56 | 0.703 | vs_redis: 0.43x Redis <= 0.55x<br>rel: <= 0.808 (15% over 0.703)<br>vs_v1_2_2: 1.25x v1.2.2 <= 1.5x | pass<br>pass<br>pass |
| default | read_p50_ms_c500 | ms | 1.66 | 1.77 | 4.32 | 1.81 | vs_redis: 0.41x Redis <= 0.55x<br>rel: <= 2.08 (15% over 1.81)<br>vs_v1_2_2: 1.07x v1.2.2 <= 1.5x | pass<br>pass<br>pass |
| default | read_p50_ms_paced | ms | 0.527 | 0.495 | 1.55 | 0.527 | vs_v1_2_2: 0.94x v1.2.2 <= 1.15x | pass |
| default | read_p99_ms_c200 | ms | 3.94 | 1.41 | 3.15 | 1.45 | info | info |
| default | read_p99_ms_c500 | ms | 5.66 | 3.17 | 8.7 | 3.41 | info | info |
| default | read_p99_ms_paced | ms | 1.36 | 1.14 | 3.15 | 1.1 | info | info |
| default | used_memory_mib | MiB | 1,727 | 1,012 | 1,214 | 1,221 | rel: <= 1,282 (5% over 1,221)<br>ratio: gain over v1.2.2 1.71x >= 0.85x (60% of recorded 1.41x) | pass<br>pass |

## 19-hash-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| plain | bytes_per_field_10 | B | 162.4 | 65.79 | 56.76 | 65.78 | rel: <= 69.07 (5% over 65.78, +1)<br>ratio: gain over v1.2.2 2.47x >= 1.48x (60% of recorded 2.47x) | pass<br>pass |
| plain | bytes_per_field_100 | B | 129.2 | 55.21 | 51.77 | 55.21 | rel: <= 57.97 (5% over 55.21, +1)<br>ratio: gain over v1.2.2 2.34x >= 1.40x (60% of recorded 2.34x) | pass<br>pass |
| plain | bytes_per_field_1000 | B | 166.6 | 65.99 | 69.82 | 66.02 | rel: <= 69.32 (5% over 66.02, +1) | pass |
| plain | bytes_per_field_100000 | B | 128.8 | 61.77 | 76.80 | 61.77 | rel: <= 64.86 (5% over 61.77, +1) | pass |
| plain | bytes_per_field_3000000 | B | 133.3 | 61.68 | 77.90 | 61.68 | rel: <= 64.76 (5% over 61.68, +1) | pass |
| plain | bytes_per_field_3211264 | B | 128.6 | 61.35 | 76.76 | 61.37 | rel: <= 64.44 (5% over 61.37, +1) | pass |
| plain | bytes_per_field_3211265 | B | 128.6 | 69.18 | 76.76 | 69.18 | rel: <= 72.64 (5% over 69.18, +1) | pass |
| plain | encoding_10 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| plain | encoding_100 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| plain | encoding_1000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| plain | encoding_100000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| plain | encoding_3000000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| plain | encoding_3211264 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| plain | encoding_3211265 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| plain | load_100000_s | s | 2.52 | 2.32 | 2.61 | 2.26 | info | info |
| plain | load_1000_s | s | 2.42 | 2.23 | 3.19 | 2.19 | info | info |
| plain | load_100_s | s | 2.38 | 2.18 | 2.33 | 2.18 | info | info |
| plain | load_10_s | s | 2.74 | 2.6 | 2.66 | 2.53 | info | info |
| plain | load_3000000_s | s | 8.15 | 7.13 | 8.48 | 6.99 | info | info |
| plain | load_3211264_s | s | 8.84 | 7.77 | 9.03 | 7.45 | info | info |
| plain | load_3211265_s | s | 8.64 | 7.57 | 9.24 | 7.48 | info | info |
| small-table | encoding_small_table | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| small-table | load_small_table_s | s | 3.41 | 3.44 | 3.59 | 3.35 | info | info |
| small-table | memory_usage_small_table | B | 2,629 | 2,235 | 2,433 | 2,235 | info | info |
| small-table | rss_per_key_small_table | B | 2,893 | 2,272 | 2,498 | 2,272 | rel: <= 2,499 (10% over 2,272, +1) | pass |
| small-table | used_per_key_small_table | B | 2,630 | 2,236 | 2,415 | 2,236 | rel: <= 2,258 (1% over 2,236, +1) | pass |
| ttl | bytes_per_field_10 | B | 192.2 | 92.41 | 72.14 | 92.41 | rel: <= 97.03 (5% over 92.41, +1)<br>ratio: gain over v1.2.2 2.08x >= 1.25x (60% of recorded 2.08x) | pass<br>pass |
| ttl | bytes_per_field_100 | B | 131.5 | 57.23 | 62.26 | 57.23 | rel: <= 60.09 (5% over 57.23, +1)<br>ratio: gain over v1.2.2 2.30x >= 1.38x (60% of recorded 2.30x) | pass<br>pass |
| ttl | bytes_per_field_1000 | B | 166.9 | 66.20 | 70.27 | 66.21 | rel: <= 69.52 (5% over 66.21, +1) | pass |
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
| ttl | load_100000_s | s | 2.45 | 2.36 | 2.6 | 2.34 | info | info |
| ttl | load_1000_s | s | 2.44 | 2.27 | 3.19 | 2.28 | info | info |
| ttl | load_100_s | s | 2.56 | 2.39 | 2.46 | 2.34 | info | info |
| ttl | load_10_s | s | 3.74 | 3.61 | 3.52 | 3.63 | info | info |
| ttl | load_3000000_s | s | 7.9 | 7.15 | 8.51 | 7.23 | info | info |
| ttl | load_3211264_s | s | 8.54 | 7.82 | 9 | 7.71 | info | info |
| ttl | load_3211265_s | s | 8.63 | 7.66 | 9.05 | 7.77 | info | info |

## 20-envoy-ratelimit

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | ops_c200 | ops/s | 571,722 | 623,643 | 275,731 | 564,750 | rel: >= 508,981 (10% under 565,534, recorded 564,750 scaled by host speed 1.00x (host))<br>vs_redis: 0.44x Redis <= 0.556x<br>vs_v1_2_2: 0.92x v1.2.2 <= 1.08x | pass<br>pass<br>pass |
| default | ops_c500 | ops/s | 536,943 | 590,841 | 262,696 | 545,100 | rel: >= 491,271 (10% under 545,857, recorded 545,100 scaled by host speed 1.00x (host))<br>vs_redis: 0.44x Redis <= 0.556x<br>vs_v1_2_2: 0.91x v1.2.2 <= 1.08x | pass<br>pass<br>pass |
| default | p99_ms_c200 | ms | 1.02 | 0.943 | 2.85 | 1.05 | info | info |
| default | p99_ms_c500 | ms | 2.8 | 2.56 | 7.39 | 2.75 | info | info |

## 29-unpipelined-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio1 | get_client_cpus | cpus | 1.39 | 1.41 | - | - | info | info |
| tokio1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | get_per_s | req/s | 107,822 | 106,608 | - | - | vs_v1_2_2: 1.01x v1.2.2 <= 1.05x | pass |
| tokio1 | get_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | incr_client_cpus | cpus | 1.37 | 1.39 | - | - | info | info |
| tokio1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | incr_per_s | req/s | 106,175 | 107,628 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| tokio1 | incr_server_cpus | cpus | 1 | 0.998 | - | - | info | info |
| tokio1 | pttl_client_cpus | cpus | 1.36 | 1.42 | - | - | info | info |
| tokio1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | pttl_per_s | req/s | 107,151 | 107,814 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| tokio1 | pttl_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | publish_client_cpus | cpus | 1.39 | 1.38 | - | - | info | info |
| tokio1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | publish_per_s | req/s | 109,038 | 109,954 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| tokio1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| tokio1 | set_client_cpus | cpus | 1.32 | 1.4 | - | - | info | info |
| tokio1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio1 | set_per_s | req/s | 104,239 | 105,993 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| tokio1 | set_server_cpus | cpus | 1 | 0.998 | - | - | info | info |
| tokio2 | get_client_cpus | cpus | 2.6 | 2.52 | - | - | info | info |
| tokio2 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio2 | get_per_s | req/s | 191,007 | 188,438 | - | - | vs_v1_2_2: 1.01x v1.2.2 <= 1.05x | pass |
| tokio2 | get_server_cpus | cpus | 1.97 | 1.97 | - | - | info | info |
| tokio2 | incr_client_cpus | cpus | 2.48 | 2.5 | - | - | info | info |
| tokio2 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio2 | incr_per_s | req/s | 187,910 | 187,906 | - | - | vs_v1_2_2: 1.00x v1.2.2 <= 1.05x | pass |
| tokio2 | incr_server_cpus | cpus | 1.97 | 1.97 | - | - | info | info |
| tokio2 | pttl_client_cpus | cpus | 2.56 | 2.53 | - | - | info | info |
| tokio2 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio2 | pttl_per_s | req/s | 191,454 | 190,717 | - | - | vs_v1_2_2: 1.00x v1.2.2 <= 1.05x | pass |
| tokio2 | pttl_server_cpus | cpus | 1.97 | 1.97 | - | - | info | info |
| tokio2 | publish_client_cpus | cpus | 2.51 | 2.53 | - | - | info | info |
| tokio2 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio2 | publish_per_s | req/s | 192,430 | 193,143 | - | - | vs_v1_2_2: 1.00x v1.2.2 <= 1.05x | pass |
| tokio2 | publish_server_cpus | cpus | 1.97 | 1.97 | - | - | info | info |
| tokio2 | set_client_cpus | cpus | 2.54 | 2.5 | - | - | info | info |
| tokio2 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| tokio2 | set_per_s | req/s | 186,637 | 186,052 | - | - | vs_v1_2_2: 1.00x v1.2.2 <= 1.05x | pass |
| tokio2 | set_server_cpus | cpus | 1.97 | 1.97 | - | - | info | info |
| uring1 | get_client_cpus | cpus | 1.43 | 1.38 | - | - | info | info |
| uring1 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | get_per_s | req/s | 139,021 | 138,996 | - | - | vs_v1_2_2: 1.00x v1.2.2 <= 1.05x | pass |
| uring1 | get_server_cpus | cpus | 0.998 | 0.998 | - | - | info | info |
| uring1 | incr_client_cpus | cpus | 1.39 | 1.46 | - | - | info | info |
| uring1 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | incr_per_s | req/s | 140,341 | 139,845 | - | - | vs_v1_2_2: 1.00x v1.2.2 <= 1.05x | pass |
| uring1 | incr_server_cpus | cpus | 1 | 0.998 | - | - | info | info |
| uring1 | pttl_client_cpus | cpus | 1.45 | 1.42 | - | - | info | info |
| uring1 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | pttl_per_s | req/s | 143,640 | 143,449 | - | - | vs_v1_2_2: 1.00x v1.2.2 <= 1.05x | pass |
| uring1 | pttl_server_cpus | cpus | 1 | 0.998 | - | - | info | info |
| uring1 | publish_client_cpus | cpus | 1.39 | 1.46 | - | - | info | info |
| uring1 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | publish_per_s | req/s | 149,707 | 151,388 | - | - | vs_v1_2_2: 0.99x v1.2.2 <= 1.05x | pass |
| uring1 | publish_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring1 | set_client_cpus | cpus | 1.33 | 1.37 | - | - | info | info |
| uring1 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| uring1 | set_per_s | req/s | 138,200 | 143,343 | - | - | vs_v1_2_2: 0.96x v1.2.2 <= 1.05x | pass |
| uring1 | set_server_cpus | cpus | 1 | 1 | - | - | info | info |
| uring2 | get_client_cpus | cpus | 2.54 | 2.52 | - | - | info | info |
| uring2 | get_client_limited | flag | 0 | 0 | - | - | info | info |
| uring2 | get_per_s | req/s | 216,400 | 221,614 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring2 | get_server_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | incr_client_cpus | cpus | 2.49 | 2.47 | - | - | info | info |
| uring2 | incr_client_limited | flag | 0 | 0 | - | - | info | info |
| uring2 | incr_per_s | req/s | 214,055 | 221,285 | - | - | vs_v1_2_2: 0.97x v1.2.2 <= 1.05x | pass |
| uring2 | incr_server_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | pttl_client_cpus | cpus | 2.49 | 2.53 | - | - | info | info |
| uring2 | pttl_client_limited | flag | 0 | 0 | - | - | info | info |
| uring2 | pttl_per_s | req/s | 217,066 | 224,414 | - | - | vs_v1_2_2: 0.97x v1.2.2 <= 1.05x | pass |
| uring2 | pttl_server_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | publish_client_cpus | cpus | 2.5 | 2.49 | - | - | info | info |
| uring2 | publish_client_limited | flag | 0 | 0 | - | - | info | info |
| uring2 | publish_per_s | req/s | 220,822 | 227,653 | - | - | vs_v1_2_2: 0.97x v1.2.2 <= 1.05x | pass |
| uring2 | publish_server_cpus | cpus | 2 | 2 | - | - | info | info |
| uring2 | set_client_cpus | cpus | 2.43 | 2.4 | - | - | info | info |
| uring2 | set_client_limited | flag | 0 | 0 | - | - | info | info |
| uring2 | set_per_s | req/s | 213,162 | 218,286 | - | - | vs_v1_2_2: 0.98x v1.2.2 <= 1.05x | pass |
| uring2 | set_server_cpus | cpus | 2 | 2 | - | - | info | info |

## 31-zset-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| float | bytes_per_member_10 | B | 118.8 | 37.59 | 27.96 | 37.58 | rel: <= 39.46 (5% over 37.58, +1)<br>ratio: gain over v1.2.2 3.16x >= 1.90x (60% of recorded 3.16x) | pass<br>pass |
| float | bytes_per_member_100 | B | 116.4 | 27.31 | 26.16 | 27.31 | rel: <= 28.67 (5% over 27.31, +1)<br>ratio: gain over v1.2.2 4.26x >= 2.56x (60% of recorded 4.26x) | pass<br>pass |
| float | bytes_per_member_1000 | B | 132.5 | 64.67 | 68.07 | 76.39 | rel: <= 80.21 (5% over 76.39, +1)<br>ratio: gain over v1.2.2 2.05x >= 1.04x (60% of recorded 1.73x) | pass<br>pass |
| float | bytes_per_member_100000 | B | 113.7 | 58.09 | 74.14 | 72.05 | rel: <= 75.66 (5% over 72.05, +1)<br>ratio: gain over v1.2.2 1.96x >= 0.95x (60% of recorded 1.58x) | pass<br>pass |
| float | bytes_per_member_128 | B | 131.7 | 26.96 | 24.42 | 26.96 | rel: <= 28.31 (5% over 26.96, +1)<br>ratio: gain over v1.2.2 4.89x >= 2.93x (60% of recorded 4.89x) | pass<br>pass |
| float | bytes_per_member_129 | B | 130.9 | 75.52 | 78.80 | 79.12 | rel: <= 83.08 (5% over 79.12, +1)<br>ratio: gain over v1.2.2 1.73x >= 0.99x (60% of recorded 1.65x) | pass<br>pass |
| float | bytes_per_member_3000000 | B | 115.9 | 57.97 | 75.24 | 71.94 | rel: <= 75.54 (5% over 71.94, +1)<br>ratio: gain over v1.2.2 2.00x >= 0.97x (60% of recorded 1.61x) | pass<br>pass |
| float | encoding_10 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| float | encoding_100 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| float | encoding_1000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| float | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| float | encoding_128 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| float | encoding_129 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| float | encoding_3000000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| float | load_100000_s | s | 2.41 | 2.3 | 2.72 | 2.31 | info | info |
| float | load_1000_s | s | 2.25 | 2.16 | 2.34 | 2.23 | info | info |
| float | load_100_s | s | 2.19 | 2.13 | 3.82 | 2.13 | info | info |
| float | load_10_s | s | 2.59 | 2.55 | 2.84 | 2.72 | info | info |
| float | load_128_s | s | 2.24 | 2.11 | 4.2 | 2.15 | info | info |
| float | load_129_s | s | 2.21 | 2.17 | 2.28 | 2.26 | info | info |
| float | load_3000000_s | s | 7.65 | 7.12 | 8.78 | 7.43 | info | info |
| int | bytes_per_member_10 | B | 118.8 | 29.59 | 24.76 | 29.58 | rel: <= 31.06 (5% over 29.58, +1)<br>ratio: gain over v1.2.2 4.01x >= 2.41x (60% of recorded 4.02x) | pass<br>pass |
| int | bytes_per_member_100 | B | 116.4 | 19.31 | 21.05 | 19.31 | rel: <= 20.31 (5% over 19.31, +1)<br>ratio: gain over v1.2.2 6.03x >= 3.62x (60% of recorded 6.03x) | pass<br>pass |
| int | bytes_per_member_1000 | B | 132.5 | 64.65 | 68.11 | 76.40 | rel: <= 80.22 (5% over 76.40, +1)<br>ratio: gain over v1.2.2 2.05x >= 1.04x (60% of recorded 1.73x) | pass<br>pass |
| int | bytes_per_member_100000 | B | 113.7 | 58.09 | 74.15 | 72.05 | rel: <= 75.66 (5% over 72.05, +1)<br>ratio: gain over v1.2.2 1.96x >= 0.95x (60% of recorded 1.58x) | pass<br>pass |
| int | bytes_per_member_128 | B | 131.7 | 18.96 | 20.42 | 18.96 | rel: <= 19.96 (5% over 18.96, +1)<br>ratio: gain over v1.2.2 6.95x >= 4.17x (60% of recorded 6.95x) | pass<br>pass |
| int | bytes_per_member_129 | B | 130.9 | 75.53 | 78.45 | 79.13 | rel: <= 83.08 (5% over 79.13, +1)<br>ratio: gain over v1.2.2 1.73x >= 0.99x (60% of recorded 1.65x) | pass<br>pass |
| int | bytes_per_member_3000000 | B | 115.9 | 57.97 | 75.24 | 71.96 | rel: <= 75.56 (5% over 71.96, +1)<br>ratio: gain over v1.2.2 2.00x >= 0.97x (60% of recorded 1.61x) | pass<br>pass |
| int | encoding_10 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| int | encoding_100 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| int | encoding_1000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| int | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| int | encoding_128 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| int | encoding_129 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| int | encoding_3000000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| int | load_100000_s | s | 2.36 | 2.25 | 2.6 | 2.43 | info | info |
| int | load_1000_s | s | 2.27 | 2.16 | 2.28 | 2.25 | info | info |
| int | load_100_s | s | 2.2 | 2.12 | 3.26 | 2.3 | info | info |
| int | load_10_s | s | 2.6 | 2.53 | 2.61 | 2.5 | info | info |
| int | load_128_s | s | 2.2 | 2.11 | 3.54 | 2.13 | info | info |
| int | load_129_s | s | 2.19 | 2.17 | 2.22 | 2.37 | info | info |
| int | load_3000000_s | s | 7.78 | 7.14 | 8.48 | 8.63 | info | info |

## 34-kong-ratelimit

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | eval_plain_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | eval_plain_ops_c200 | ops/s | 143,484 | 187,249 | 107,054 | 195,384 | rel: >= 175,349 (10% under 194,832, recorded 195,384 scaled by host speed 1.00x (group))<br>vs_redis: 0.57x Redis <= 0.833x | pass<br>pass |
| default | eval_plain_ops_c500 | ops/s | 140,225 | 187,743 | 104,564 | 197,557 | rel: >= 177,299 (10% under 196,998, recorded 197,557 scaled by host speed 1.00x (group))<br>vs_redis: 0.56x Redis <= 0.769x | pass<br>pass |
| default | eval_plain_p99_ms_c200 | ms | 1.7 | 1.46 | 3.65 | 1.39 | info | info |
| default | eval_plain_p99_ms_c500 | ms | 4.25 | 3.46 | 9.28 | 3.47 | info | info |
| default | eval_tag_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | eval_tag_ops_c200 | ops/s | 257,453 | 277,504 | 106,855 | 295,022 | rel: >= 264,769 (10% under 294,188, recorded 295,022 scaled by host speed 1.00x (group))<br>vs_redis: 0.39x Redis <= 0.833x | pass<br>pass |
| default | eval_tag_ops_c500 | ops/s | 257,163 | 280,980 | 105,601 | 293,956 | rel: >= 263,813 (10% under 293,125, recorded 293,956 scaled by host speed 1.00x (group))<br>vs_redis: 0.38x Redis <= 0.769x | pass<br>pass |
| default | eval_tag_p99_ms_c200 | ms | 1.01 | 0.903 | 3.65 | 0.791 | info | info |
| default | eval_tag_p99_ms_c500 | ms | 2.61 | 2.27 | 9.15 | 2.46 | info | info |
| default | evalsha_plain_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | evalsha_plain_ops_c200 | ops/s | 153,682 | 205,381 | 116,124 | 214,454 | rel: >= 192,463 (10% under 213,848, recorded 214,454 scaled by host speed 1.00x (group))<br>vs_redis: 0.57x Redis <= 0.833x | pass<br>pass |
| default | evalsha_plain_ops_c500 | ops/s | 151,612 | 208,340 | 112,001 | 215,431 | rel: >= 193,340 (10% under 214,823, recorded 215,431 scaled by host speed 1.00x (group))<br>vs_redis: 0.54x Redis <= 0.769x | pass<br>pass |
| default | evalsha_plain_p99_ms_c200 | ms | 1.63 | 1.42 | 3.38 | 1.44 | info | info |
| default | evalsha_plain_p99_ms_c500 | ms | 3.9 | 3.36 | 8.57 | 3.41 | info | info |
| default | evalsha_tag_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | evalsha_tag_ops_c200 | ops/s | 266,035 | 288,718 | 116,890 | 304,623 | rel: >= 273,386 (10% under 303,762, recorded 304,623 scaled by host speed 1.00x (group))<br>vs_redis: 0.40x Redis <= 0.833x | pass<br>pass |
| default | evalsha_tag_ops_c500 | ops/s | 264,163 | 289,875 | 112,829 | 307,333 | rel: >= 275,818 (10% under 306,464, recorded 307,333 scaled by host speed 1.00x (group))<br>vs_redis: 0.39x Redis <= 0.769x | pass<br>pass |
| default | evalsha_tag_p99_ms_c200 | ms | 0.895 | 0.799 | 3.34 | 0.791 | info | info |
| default | evalsha_tag_p99_ms_c500 | ms | 2.67 | 2.37 | 8.57 | 1.81 | info | info |
| serial | eval_plain_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| serial | eval_plain_ops_c200 | ops/s | 145,019 | 197,774 | 109,328 | 199,520 | rel: >= 174,596 (10% under 193,996, recorded 199,520 scaled by host speed 0.97x (group))<br>vs_redis: 0.55x Redis <= 0.833x | pass<br>pass |
| serial | eval_plain_ops_c500 | ops/s | 142,314 | 199,455 | 106,129 | 201,847 | rel: >= 176,632 (10% under 196,258, recorded 201,847 scaled by host speed 0.97x (group))<br>vs_redis: 0.53x Redis <= 0.769x | pass<br>pass |
| serial | eval_plain_p99_ms_c200 | ms | 1.66 | 1.42 | 3.57 | 1.42 | info | info |
| serial | eval_plain_p99_ms_c500 | ms | 4.22 | 3.36 | 9.09 | 3.44 | info | info |
| serial | eval_tag_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| serial | eval_tag_ops_c200 | ops/s | 144,492 | 196,639 | 107,795 | 195,594 | rel: >= 171,160 (10% under 190,178, recorded 195,594 scaled by host speed 0.97x (group))<br>vs_redis: 0.55x Redis <= 0.833x | pass<br>pass |
| serial | eval_tag_ops_c500 | ops/s | 142,056 | 198,125 | 106,391 | 201,204 | rel: >= 176,070 (10% under 195,633, recorded 201,204 scaled by host speed 0.97x (group))<br>vs_redis: 0.54x Redis <= 0.769x | pass<br>pass |
| serial | eval_tag_p99_ms_c200 | ms | 1.66 | 1.43 | 3.63 | 1.46 | info | info |
| serial | eval_tag_p99_ms_c500 | ms | 4.25 | 3.39 | 9.02 | 3.34 | info | info |
| serial | evalsha_plain_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| serial | evalsha_plain_ops_c200 | ops/s | 154,554 | 213,987 | 117,311 | 222,578 | rel: >= 194,774 (10% under 216,416, recorded 222,578 scaled by host speed 0.97x (group))<br>vs_redis: 0.55x Redis <= 0.833x | pass<br>pass |
| serial | evalsha_plain_ops_c500 | ops/s | 151,213 | 220,442 | 114,522 | 224,883 | rel: >= 196,791 (10% under 218,656, recorded 224,883 scaled by host speed 0.97x (group))<br>vs_redis: 0.52x Redis <= 0.769x | pass<br>pass |
| serial | evalsha_plain_p99_ms_c200 | ms | 1.61 | 1.42 | 3.34 | 1.37 | info | info |
| serial | evalsha_plain_p99_ms_c500 | ms | 3.94 | 3.34 | 8.38 | 3.13 | info | info |
| serial | evalsha_tag_keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| serial | evalsha_tag_ops_c200 | ops/s | 151,629 | 214,808 | 116,275 | 216,294 | rel: >= 189,275 (10% under 210,305, recorded 216,294 scaled by host speed 0.97x (group))<br>vs_redis: 0.54x Redis <= 0.833x | pass<br>pass |
| serial | evalsha_tag_ops_c500 | ops/s | 151,307 | 221,169 | 113,971 | 221,394 | rel: >= 193,738 (10% under 215,264, recorded 221,394 scaled by host speed 0.97x (group))<br>vs_redis: 0.52x Redis <= 0.769x | pass<br>pass |
| serial | evalsha_tag_p99_ms_c200 | ms | 1.66 | 1.42 | 3.36 | 1.37 | info | info |
| serial | evalsha_tag_p99_ms_c500 | ms | 3.87 | 3.28 | 8.38 | 3.49 | info | info |

## 35-tokio-pipelined-reads

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | set_1k_p16_per_s | req/s | 275,608 | 560,756 | - | 587,037 | rel: >= 518,218 (10% under 575,798, recorded 587,037 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 2.03x >= 1.22x (60% of recorded 2.04x) | pass<br>pass |
| tokio | set_4k_p32_per_s | req/s | 94,460 | 243,735 | - | 235,149 | rel: >= 207,582 (10% under 230,647, recorded 235,149 scaled by host speed 0.98x (group))<br>ratio: gain over v1.2.2 2.58x >= 1.47x (60% of recorded 2.44x) | pass<br>pass |
| tokio | small_rcvbuf_pipeline_ok | flag | 0 | 1 | - | 1 | bound: >= 1 | pass |
| tokio | small_rcvbuf_pipeline_s | s | 20.02 | 0.138 | - | 0.133 | info | info |

## 36-litellm-ratelimit

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | parallel_key_team_ops_c200 | ops/s | 31,920 | 113,951 | 50,844 | 117,500 | rel: >= 103,738 (10% under 115,264, recorded 117,500 scaled by host speed 0.98x (group))<br>vs_redis: 0.45x Redis <= 0.625x | pass<br>pass |
| default | parallel_key_team_ops_c500 | ops/s | 31,796 | 114,749 | 49,008 | 119,404 | rel: >= 105,419 (10% under 117,132, recorded 119,404 scaled by host speed 0.98x (group))<br>vs_redis: 0.43x Redis <= 0.625x | pass<br>pass |
| default | parallel_key_team_p99_ms_c200 | ms | 7.29 | 2.17 | 7.58 | 1.85 | info | info |
| default | parallel_key_team_p99_ms_c500 | ms | 17.15 | 5.02 | 19.45 | 4.51 | info | info |
| default | request_mix_ops_c200 | ops/s | 73,815 | 227,536 | 92,629 | 232,043 | rel: >= 204,865 (10% under 227,628, recorded 232,043 scaled by host speed 0.98x (group))<br>vs_redis: 0.41x Redis <= 0.588x | pass<br>pass |
| default | request_mix_ops_c500 | ops/s | 72,243 | 229,815 | 83,168 | 234,294 | rel: >= 206,852 (10% under 229,836, recorded 234,294 scaled by host speed 0.98x (group))<br>vs_redis: 0.36x Redis <= 0.588x | pass<br>pass |
| default | request_mix_p99_ms_c200 | ms | 8.26 | 1.38 | 4.25 | 1.41 | info | info |
| default | request_mix_p99_ms_c500 | ms | 20.35 | 3.62 | 11.78 | 3.63 | info | info |
| default | rpm_key_ops_c200 | ops/s | 182,155 | 219,507 | 84,140 | 224,614 | rel: >= 198,306 (10% under 220,340, recorded 224,614 scaled by host speed 0.98x (group))<br>vs_redis: 0.38x Redis <= 0.556x | pass<br>pass |
| default | rpm_key_ops_c500 | ops/s | 180,621 | 220,897 | 78,592 | 225,923 | rel: >= 199,462 (10% under 221,624, recorded 225,923 scaled by host speed 0.98x (group))<br>vs_redis: 0.36x Redis <= 0.556x | pass<br>pass |
| default | rpm_key_p99_ms_c200 | ms | 1.23 | 1.14 | 4.64 | 1.07 | info | info |
| default | rpm_key_p99_ms_c500 | ms | 3.41 | 2.65 | 12.03 | 2.73 | info | info |
| default | rpm_key_team_ops_c200 | ops/s | 55,735 | 160,034 | 67,072 | 167,294 | rel: >= 147,699 (10% under 164,110, recorded 167,294 scaled by host speed 0.98x (group))<br>vs_redis: 0.42x Redis <= 0.588x | pass<br>pass |
| default | rpm_key_team_ops_c500 | ops/s | 55,719 | 162,134 | 61,666 | 166,639 | rel: >= 147,121 (10% under 163,468, recorded 166,639 scaled by host speed 0.98x (group))<br>vs_redis: 0.38x Redis <= 0.588x | pass<br>pass |
| default | rpm_key_team_p99_ms_c200 | ms | 3.97 | 1.52 | 5.82 | 1.36 | info | info |
| default | rpm_key_team_p99_ms_c500 | ms | 12.22 | 3.81 | 15.42 | 3.73 | info | info |
| default | tpm_key_team_ops_c200 | ops/s | 39,585 | 117,407 | 46,930 | 119,169 | rel: >= 105,212 (10% under 116,902, recorded 119,169 scaled by host speed 0.98x (group))<br>vs_redis: 0.40x Redis <= 0.588x | pass<br>pass |
| default | tpm_key_team_ops_c500 | ops/s | 40,186 | 117,096 | 43,755 | 121,206 | rel: >= 107,010 (10% under 118,900, recorded 121,206 scaled by host speed 0.98x (group))<br>vs_redis: 0.37x Redis <= 0.588x | pass<br>pass |
| default | tpm_key_team_p99_ms_c200 | ms | 5.57 | 2.04 | 8.26 | 1.85 | info | info |
| default | tpm_key_team_p99_ms_c500 | ms | 13.70 | 4.86 | 22.02 | 4.51 | info | info |

## 38-centrifuge-history

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | list_add_many_per_s | calls/s | 43,464 | 58,105 | 59,061 | 64,365 | rel: >= 57,381 (10% under 63,756, recorded 64,365 scaled by host speed 0.99x (group)) | pass |
| default | list_add_one_per_s | calls/s | 44,492 | 59,106 | 60,244 | 64,933 | rel: >= 57,887 (10% under 64,319, recorded 64,933 scaled by host speed 0.99x (group)) | pass |
| default | list_read_many_per_s | calls/s | 51,907 | 81,559 | 68,977 | 89,763 | rel: >= 80,023 (10% under 88,915, recorded 89,763 scaled by host speed 0.99x (group)) | pass |
| default | list_read_one_per_s | calls/s | 52,607 | 82,137 | 69,578 | 90,646 | rel: >= 80,810 (10% under 89,789, recorded 90,646 scaled by host speed 0.99x (group)) | pass |
| default | stream_add_many_per_s | calls/s | 41,292 | 54,523 | 47,455 | 60,590 | rel: >= 54,015 (10% under 60,017, recorded 60,590 scaled by host speed 0.99x (group)) | pass |
| default | stream_add_one_per_s | calls/s | 42,411 | 54,916 | 48,168 | 60,689 | rel: >= 54,103 (10% under 60,115, recorded 60,689 scaled by host speed 0.99x (group)) | pass |
| default | xrange_many_per_s | calls/s | 25,687 | 58,057 | 43,690 | 63,821 | rel: >= 56,896 (10% under 63,217, recorded 63,821 scaled by host speed 0.99x (group)) | pass |
| default | xrange_one_per_s | calls/s | 26,144 | 58,922 | 43,863 | 63,780 | rel: >= 56,859 (10% under 63,177, recorded 63,780 scaled by host speed 0.99x (group)) | pass |
| default | xrevrange_many_per_s | calls/s | 26,918 | 58,220 | 43,307 | 63,707 | rel: >= 56,794 (10% under 63,104, recorded 63,707 scaled by host speed 0.99x (group)) | pass |
| default | xrevrange_one_per_s | calls/s | 26,045 | 59,070 | 43,481 | 63,505 | rel: >= 56,614 (10% under 62,904, recorded 63,505 scaled by host speed 0.99x (group)) | pass |
| threads4 | list_add_many_per_s | calls/s | 47,415 | 63,600 | 58,378 | 64,360 | rel: >= 57,726 (10% under 64,140, recorded 64,360 scaled by host speed 1.00x (group)) | pass |
| threads4 | list_add_one_per_s | calls/s | 47,614 | 64,410 | 59,416 | 64,787 | rel: >= 58,108 (10% under 64,565, recorded 64,787 scaled by host speed 1.00x (group)) | pass |
| threads4 | list_read_many_per_s | calls/s | 56,959 | 89,525 | 68,777 | 89,624 | rel: >= 80,385 (10% under 89,317, recorded 89,624 scaled by host speed 1.00x (group)) | pass |
| threads4 | list_read_one_per_s | calls/s | 56,842 | 89,949 | 69,205 | 89,833 | rel: >= 80,572 (10% under 89,524, recorded 89,833 scaled by host speed 1.00x (group)) | pass |
| threads4 | stream_add_many_per_s | calls/s | 45,373 | 60,147 | 47,193 | 60,703 | rel: >= 54,445 (10% under 60,494, recorded 60,703 scaled by host speed 1.00x (group)) | pass |
| threads4 | stream_add_one_per_s | calls/s | 46,180 | 60,717 | 47,896 | 61,294 | rel: >= 54,976 (10% under 61,084, recorded 61,294 scaled by host speed 1.00x (group)) | pass |
| threads4 | xrange_many_per_s | calls/s | 26,722 | 63,682 | 42,650 | 63,413 | rel: >= 56,876 (10% under 63,195, recorded 63,413 scaled by host speed 1.00x (group)) | pass |
| threads4 | xrange_one_per_s | calls/s | 27,085 | 63,811 | 43,138 | 63,790 | rel: >= 57,214 (10% under 63,571, recorded 63,790 scaled by host speed 1.00x (group)) | pass |
| threads4 | xrevrange_many_per_s | calls/s | 27,479 | 63,714 | 42,515 | 63,745 | rel: >= 57,174 (10% under 63,526, recorded 63,745 scaled by host speed 1.00x (group)) | pass |
| threads4 | xrevrange_one_per_s | calls/s | 27,289 | 63,965 | 42,755 | 63,809 | rel: >= 57,231 (10% under 63,590, recorded 63,809 scaled by host speed 1.00x (group)) | pass |

## 39-bgsave-strings

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| mixed | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| mixed | bgsave_s | s | 6.4 | 6.35 | 6.58 | 6.4 | info | info |
| mixed | fits_1_5gib | bool | 0 | 0 | 0 | 0 | info | info |
| mixed | idle_mib | MiB | 1,060 | 1,067 | 1,146 | 1,062 | rel: <= 1,115 (5% over 1,062) | pass |
| mixed | peak_mib | MiB | 2,198 | 1,608 | 1,828 | 2,176 | vs_redis: 0.88x Redis <= 1.3x<br>rel: <= 2,502 (15% over 2,176) | pass<br>pass |
| mixed | peak_x_idle | x | 2.07 | 1.51 | 1.59 | 2.05 | info | info |
| mixed | writes | SETs | 973,000 | 1,093,080 | 946,000 | 947,920 | info | info |
| small64 | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| small64 | bgsave_s | s | 5.39 | 5.14 | 11.56 | 6.65 | info | info |
| small64 | fits_1_5gib | bool | 1 | 1 | 0 | 1 | bound: >= 1 | pass |
| small64 | idle_mib | MiB | 1,074 | 1,075 | 1,261 | 1,076 | rel: <= 1,129 (5% over 1,076) | pass |
| small64 | peak_mib | MiB | 1,165 | 1,166 | 2,331 | 1,165 | vs_redis: 0.50x Redis <= 0.6x<br>bound: <= 1,536<br>rel: <= 1,339 (15% over 1,165) | pass<br>pass<br>pass |
| small64 | peak_x_idle | x | 1.08 | 1.09 | 1.85 | 1.08 | info | info |
| small64 | writes | SETs | 1,315,400 | 1,232,400 | 2,330,800 | 1,484,880 | info | info |

## 40-wp-object-cache

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| d2048 | bytes_per_key | B | 2,131 | 2,115 | 2,614 | 2,131 | info | info |
| d2048 | get_p50_ms | ms | 0.183 | 0.167 | 0.703 | 0.183 | info | info |
| d2048 | get_p99_ms | ms | 0.271 | 0.255 | 1.42 | 0.279 | info | info |
| d2048 | get_rps | ops/s | 296,165 | 333,167 | 135,566 | 296,165 | rel: >= 266,918 (10% under 296,576, recorded 296,165 scaled by host speed 1.00x (host))<br>vs_redis: 0.41x Redis <= 0.769x | pass<br>pass |
| d2048 | keys | keys | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | info | info |
| d2048 | rss_mib | MiB | 2,052 | 2,035 | 2,531 | 2,055 | vs_redis: 0.80x Redis <= 1x<br>rel: <= 2,158 (5% over 2,055) | pass<br>pass |
| d2048 | set_p50_ms | ms | 0.183 | 0.167 | 0.703 | 0.183 | info | info |
| d2048 | set_p99_ms | ms | 0.271 | 0.255 | 1.42 | 0.279 | info | info |
| d2048 | set_rps | ops/s | 285,388 | 333,111 | 133,262 | 285,551 | rel: >= 257,353 (10% under 285,947, recorded 285,551 scaled by host speed 1.00x (host)) | pass |
| d2048 | used_memory_mib | MiB | 2,034 | 2,018 | 2,494 | 2,034 | info | info |
| d512 | bytes_per_key | B | 562.9 | 562.9 | 694.1 | 562.9 | info | info |
| d512 | get_p50_ms | ms | 0.175 | 0.159 | 0.663 | 0.183 | info | info |
| d512 | get_p99_ms | ms | 0.263 | 0.247 | 1.35 | 0.271 | info | info |
| d512 | get_rps | ops/s | 307,550 | 333,167 | 142,827 | 296,209 | rel: >= 266,958 (10% under 296,620, recorded 296,209 scaled by host speed 1.00x (host)) | pass |
| d512 | keys | keys | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | info | info |
| d512 | rss_mib | MiB | 554.1 | 554.9 | 687.7 | 554.7 | vs_redis: 0.81x Redis <= 1x<br>rel: <= 582.5 (5% over 554.7) | pass<br>pass |
| d512 | set_p50_ms | ms | 0.183 | 0.159 | 0.663 | 0.183 | info | info |
| d512 | set_p99_ms | ms | 0.271 | 0.247 | 1.33 | 0.279 | info | info |
| d512 | set_rps | ops/s | 285,551 | 333,111 | 142,816 | 285,551 | rel: >= 257,353 (10% under 285,947, recorded 285,551 scaled by host speed 1.00x (host)) | pass |
| d512 | used_memory_mib | MiB | 538.4 | 538.4 | 662.8 | 538.4 | info | info |

## 41-ft-hnsw-vs-redis

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| d384 | build_docs_per_s | docs/s | 1,483 | 8,652 | 7,568 | 8,199 | rel: >= 5,778 (10% under 6,419, recorded 8,199 scaled by host speed 0.78x (group))<br>vs_redis: 0.87x Redis <= 1.05x | pass<br>pass |
| d384 | narrow_default_qps | q/s | 2,552 | 2,929 | 1,876 | 3,204 | rel: >= 2,258 (10% under 2,508, recorded 3,204 scaled by host speed 0.78x (group))<br>vs_redis: 0.64x Redis <= 1x | pass<br>pass |
| d384 | narrow_default_recall_at_10 | ratio | 1 | 1 | 1 | 1 | rel: >= 0.98 (2% under 1) | pass |
| d384 | none_default_qps | q/s | 2,914 | 3,165 | 4,462 | 3,301 | rel: >= 2,326 (10% under 2,584, recorded 3,301 scaled by host speed 0.78x (group))<br>vs_redis: 1.41x Redis <= 2.2x | pass<br>pass |
| d384 | none_default_recall_at_10 | ratio | 0.376 | 0.375 | 0.111 | 0.372 | rel: >= 0.364 (2% under 0.372)<br>vs_redis: 0.30x Redis <= 1x | pass<br>pass |
| d384 | none_ef100_qps | q/s | 1,812 | 2,067 | 1,833 | 2,229 | rel: >= 1,571 (10% under 1,745, recorded 2,229 scaled by host speed 0.78x (group))<br>vs_redis: 0.89x Redis <= 1.1x | pass<br>pass |
| d384 | none_ef100_recall_at_10 | ratio | 0.527 | 0.528 | 0.468 | 0.525 | rel: >= 0.515 (2% under 0.525)<br>vs_redis: 0.89x Redis <= 1x | pass<br>pass |
| d384 | none_ef200_qps | q/s | 1,117 | 1,335 | 1,084 | 1,364 | rel: >= 960.8 (10% under 1,068, recorded 1,364 scaled by host speed 0.78x (group))<br>vs_redis: 0.81x Redis <= 1.1x | pass<br>pass |
| d384 | none_ef200_recall_at_10 | ratio | 0.68 | 0.679 | 0.622 | 0.681 | rel: >= 0.667 (2% under 0.681)<br>vs_redis: 0.92x Redis <= 1x | pass<br>pass |
| d384 | none_ef50_qps | q/s | 2,543 | 3,312 | 2,464 | 3,213 | rel: >= 2,264 (10% under 2,516, recorded 3,213 scaled by host speed 0.78x (group))<br>vs_redis: 0.74x Redis <= 1.1x | pass<br>pass |
| d384 | none_ef50_recall_at_10 | ratio | 0.376 | 0.375 | 0.328 | 0.372 | rel: >= 0.364 (2% under 0.372)<br>vs_redis: 0.87x Redis <= 1x | pass<br>pass |
| d384 | peak_rss_mib | MiB | 213.3 | 208.4 | 248.2 | 216.0 | rel: <= 226.8 (5% over 216.0)<br>vs_redis: 0.84x Redis <= 1x | pass<br>pass |
| d384 | wide_default_qps | q/s | 1,505 | 1,852 | 2,114 | 1,959 | rel: >= 1,380 (10% under 1,533, recorded 1,959 scaled by host speed 0.78x (group))<br>vs_redis: 1.14x Redis <= 1.8x | pass<br>pass |
| d384 | wide_default_recall_at_10 | ratio | 0.495 | 0.493 | 0.188 | 0.493 | rel: >= 0.483 (2% under 0.493)<br>vs_redis: 0.38x Redis <= 1x | pass<br>pass |
| d384 | wide_ef100_qps | q/s | 970.8 | 1,160 | 1,121 | 1,283 | rel: >= 903.8 (10% under 1,004, recorded 1,283 scaled by host speed 0.78x (group))<br>vs_redis: 0.97x Redis <= 1.2x | pass<br>pass |
| d384 | wide_ef100_recall_at_10 | ratio | 0.651 | 0.65 | 0.469 | 0.649 | rel: >= 0.636 (2% under 0.649)<br>vs_redis: 0.72x Redis <= 1x | pass<br>pass |
| d384 | wide_ef50_qps | q/s | 1,563 | 1,894 | 1,395 | 2,026 | rel: >= 1,428 (10% under 1,586, recorded 2,026 scaled by host speed 0.78x (group))<br>vs_redis: 0.74x Redis <= 1.2x | pass<br>pass |
| d384 | wide_ef50_recall_at_10 | ratio | 0.495 | 0.493 | 0.343 | 0.493 | rel: >= 0.483 (2% under 0.493)<br>vs_redis: 0.70x Redis <= 1x | pass<br>pass |
| d64 | build_docs_per_s | docs/s | 2,443 | 15,629 | 15,295 | 15,276 | rel: >= 12,445 (10% under 13,827, recorded 15,276 scaled by host speed 0.91x (group))<br>vs_redis: 0.98x Redis <= 1.15x | pass<br>pass |
| d64 | knn_max_ms_beside_writes | ms | 0.628 | 0.646 | 17.83 | 4.96 | info | info |
| d64 | knn_p99_ms_beside_writes | ms | 0.335 | 0.273 | 0.4 | 0.278 | rel: <= 0.478 (50% over 0.278, +0.2) | pass |
| d64 | narrow_default_qps | q/s | 1,125 | 1,188 | 912.8 | 1,297 | rel: >= 1,057 (10% under 1,174, recorded 1,297 scaled by host speed 0.91x (group))<br>vs_redis: 0.77x Redis <= 1x | pass<br>pass |
| d64 | narrow_default_recall_at_10 | ratio | 1 | 1 | 1 | 1 | rel: >= 0.98 (2% under 1) | pass |
| d64 | none_default_qps | q/s | 4,536 | 5,354 | 5,886 | 5,073 | rel: >= 4,133 (10% under 4,592, recorded 5,073 scaled by host speed 0.91x (group))<br>vs_redis: 1.10x Redis <= 2.2x | pass<br>pass |
| d64 | none_default_recall_at_10 | ratio | 0.503 | 0.499 | 0.149 | 0.502 | rel: >= 0.492 (2% under 0.502)<br>vs_redis: 0.30x Redis <= 1x | pass<br>pass |
| d64 | none_ef100_qps | q/s | 3,092 | 3,710 | 2,646 | 3,395 | rel: >= 2,766 (10% under 3,073, recorded 3,395 scaled by host speed 0.91x (group))<br>vs_redis: 0.71x Redis <= 1.1x | pass<br>pass |
| d64 | none_ef100_recall_at_10 | ratio | 0.666 | 0.667 | 0.595 | 0.667 | rel: >= 0.654 (2% under 0.667)<br>vs_redis: 0.89x Redis <= 1x | pass<br>pass |
| d64 | none_ef200_qps | q/s | 1,941 | 2,166 | 1,706 | 2,006 | rel: >= 1,634 (10% under 1,816, recorded 2,006 scaled by host speed 0.91x (group))<br>vs_redis: 0.79x Redis <= 1.1x | pass<br>pass |
| d64 | none_ef200_recall_at_10 | ratio | 0.813 | 0.815 | 0.755 | 0.815 | rel: >= 0.799 (2% under 0.815)<br>vs_redis: 0.93x Redis <= 1x | pass<br>pass |
| d64 | none_ef50_qps | q/s | 4,612 | 5,307 | 3,698 | 5,133 | rel: >= 4,182 (10% under 4,646, recorded 5,133 scaled by host speed 0.91x (group))<br>vs_redis: 0.70x Redis <= 1.1x | pass<br>pass |
| d64 | none_ef50_recall_at_10 | ratio | 0.503 | 0.499 | 0.43 | 0.502 | rel: >= 0.492 (2% under 0.502)<br>vs_redis: 0.86x Redis <= 1x | pass<br>pass |
| d64 | peak_rss_mib | MiB | 316.4 | 273.6 | 356.5 | 315.2 | rel: <= 331.0 (5% over 315.2)<br>vs_redis: 0.77x Redis <= 1x | pass<br>pass |
| d64 | wide_default_qps | q/s | 1,755 | 2,309 | 1,862 | 2,302 | rel: >= 1,876 (10% under 2,084, recorded 2,302 scaled by host speed 0.91x (group))<br>vs_redis: 0.81x Redis <= 1.8x | pass<br>pass |
| d64 | wide_default_recall_at_10 | ratio | 0.624 | 0.627 | 0.24 | 0.627 | rel: >= 0.614 (2% under 0.627)<br>vs_redis: 0.38x Redis <= 1x | pass<br>pass |
| d64 | wide_ef100_qps | q/s | 1,267 | 1,427 | 1,242 | 1,562 | rel: >= 1,273 (10% under 1,414, recorded 1,562 scaled by host speed 0.91x (group))<br>vs_redis: 0.87x Redis <= 1.2x | pass<br>pass |
| d64 | wide_ef100_recall_at_10 | ratio | 0.782 | 0.787 | 0.576 | 0.784 | rel: >= 0.768 (2% under 0.784)<br>vs_redis: 0.73x Redis <= 1x | pass<br>pass |
| d64 | wide_ef50_qps | q/s | 1,803 | 2,217 | 1,529 | 2,302 | rel: >= 1,876 (10% under 2,084, recorded 2,302 scaled by host speed 0.91x (group))<br>vs_redis: 0.69x Redis <= 1.2x | pass<br>pass |
| d64 | wide_ef50_recall_at_10 | ratio | 0.624 | 0.627 | 0.419 | 0.627 | rel: >= 0.614 (2% under 0.627)<br>vs_redis: 0.67x Redis <= 1x | pass<br>pass |

## 42-alone-scripts-mix

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | appwrite_ops_c200 | ops/s | 101,485 | 234,553 | 93,953 | 135,076 | rel: >= 122,585 (10% under 136,206, recorded 135,076 scaled by host speed 1.01x (group))<br>vs_redis: 0.40x Redis <= 1x | pass<br>pass |
| default | appwrite_ops_c500 | ops/s | 99,854 | 237,787 | 89,559 | 134,280 | rel: >= 121,862 (10% under 135,403, recorded 134,280 scaled by host speed 1.01x (group))<br>vs_redis: 0.38x Redis <= 1x | pass<br>pass |
| default | appwrite_p50_ms_c200 | ms | 1.98 | 0.855 | 2.06 | 1.49 | info | info |
| default | appwrite_p50_ms_c500 | ms | 5.02 | 2.11 | 5.44 | 3.73 | info | info |
| default | appwrite_p999_ms_c200 | ms | 2.53 | 1.19 | 4.48 | 2.04 | info | info |
| default | appwrite_p999_ms_c500 | ms | 6.14 | 3.49 | 11.84 | 5.15 | info | info |
| default | appwrite_p99_ms_c200 | ms | 2.19 | 0.959 | 4.13 | 1.71 | info | info |
| default | appwrite_p99_ms_c500 | ms | 5.47 | 2.3 | 10.43 | 4.25 | info | info |
| default | appwrite_tag_ops_c200 | ops/s | 208,387 | 237,666 | 94,636 | 245,644 | rel: >= 222,928 (10% under 247,698, recorded 245,644 scaled by host speed 1.01x (group))<br>vs_redis: 0.40x Redis <= 0.556x | pass<br>pass |
| default | appwrite_tag_ops_c500 | ops/s | 213,215 | 242,052 | 91,824 | 247,389 | rel: >= 224,512 (10% under 249,457, recorded 247,389 scaled by host speed 1.01x (group))<br>vs_redis: 0.38x Redis <= 0.556x | pass<br>pass |
| default | appwrite_tag_p50_ms_c200 | ms | 0.959 | 0.839 | 2.04 | 0.807 | info | info |
| default | appwrite_tag_p50_ms_c500 | ms | 2.33 | 2.06 | 5.31 | 2.02 | info | info |
| default | appwrite_tag_p999_ms_c200 | ms | 1.4 | 1.34 | 4.48 | 1.57 | info | info |
| default | appwrite_tag_p999_ms_c500 | ms | 3.76 | 3.57 | 11.58 | 4.48 | info | info |
| default | appwrite_tag_p99_ms_c200 | ms | 1.09 | 0.959 | 4.09 | 0.927 | info | info |
| default | appwrite_tag_p99_ms_c500 | ms | 2.65 | 2.3 | 10.30 | 2.3 | info | info |
| default | cad_cad_deleted_pct_c200 | % | 3.77 | 2.18 | 5.35 | 2.69 | info | info |
| default | cad_cad_deleted_pct_c500 | % | 3.71 | 2.16 | 5.48 | 2.58 | info | info |
| default | cad_ops_c200 | ops/s | 176,765 | 306,161 | 124,367 | 247,935 | rel: >= 225,007 (10% under 250,008, recorded 247,935 scaled by host speed 1.01x (group))<br>vs_redis: 0.41x Redis <= 0.714x | pass<br>pass |
| default | cad_ops_c500 | ops/s | 179,764 | 307,977 | 121,161 | 258,536 | rel: >= 234,629 (10% under 260,699, recorded 258,536 scaled by host speed 1.01x (group))<br>vs_redis: 0.39x Redis <= 0.714x | pass<br>pass |
| default | cad_p50_ms_c200 | ms | 1.14 | 0.655 | 1.57 | 0.791 | info | info |
| default | cad_p50_ms_c500 | ms | 2.78 | 1.61 | 4.05 | 1.91 | info | info |
| default | cad_p999_ms_c200 | ms | 1.73 | 1.33 | 3.39 | 1.89 | info | info |
| default | cad_p999_ms_c500 | ms | 4.13 | 3.49 | 8.83 | 4.25 | info | info |
| default | cad_p99_ms_c200 | ms | 1.52 | 0.751 | 3.13 | 1.46 | info | info |
| default | cad_p99_ms_c500 | ms | 3.66 | 1.82 | 7.71 | 3.28 | info | info |
| default | cad_tag_cad_deleted_pct_c200 | % | 2.34 | 2.13 | 5.26 | 2.1 | info | info |
| default | cad_tag_cad_deleted_pct_c500 | % | 2.34 | 2.13 | 5.44 | 2.1 | info | info |
| default | cad_tag_ops_c200 | ops/s | 285,383 | 314,282 | 126,869 | 316,963 | rel: >= 287,652 (10% under 319,614, recorded 316,963 scaled by host speed 1.01x (group))<br>vs_redis: 0.40x Redis <= 0.556x | pass<br>pass |
| default | cad_tag_ops_c500 | ops/s | 285,244 | 313,683 | 122,648 | 318,944 | rel: >= 289,451 (10% under 321,612, recorded 318,944 scaled by host speed 1.01x (group))<br>vs_redis: 0.39x Redis <= 0.556x | pass<br>pass |
| default | cad_tag_p50_ms_c200 | ms | 0.695 | 0.631 | 1.53 | 0.631 | info | info |
| default | cad_tag_p50_ms_c500 | ms | 1.74 | 1.58 | 3.98 | 1.56 | info | info |
| default | cad_tag_p999_ms_c200 | ms | 1.17 | 1.06 | 3.31 | 1.03 | info | info |
| default | cad_tag_p999_ms_c500 | ms | 4.8 | 3.85 | 8.77 | 4.86 | info | info |
| default | cad_tag_p99_ms_c200 | ms | 0.807 | 0.735 | 3.07 | 0.727 | info | info |
| default | cad_tag_p99_ms_c500 | ms | 2.06 | 1.81 | 7.71 | 1.81 | info | info |
| default | nextcloud_cad_deleted_pct_c200 | % | 33.75 | 30.20 | 42.67 | 31.02 | info | info |
| default | nextcloud_cad_deleted_pct_c500 | % | 33.32 | 30.69 | 43.79 | 31.33 | info | info |
| default | nextcloud_noscript_ops_c200 | ops/s | 314,662 | 345,090 | 155,761 | 305,409 | rel: >= 277,167 (10% under 307,963, recorded 305,409 scaled by host speed 1.01x (group))<br>vs_redis: 0.45x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_noscript_ops_c500 | ops/s | 301,962 | 329,102 | 143,425 | 291,432 | rel: >= 264,482 (10% under 293,869, recorded 291,432 scaled by host speed 1.01x (group))<br>vs_redis: 0.44x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_noscript_p50_ms_c200 | ms | 0.591 | 0.543 | 1.25 | 0.615 | info | info |
| default | nextcloud_noscript_p50_ms_c500 | ms | 1.57 | 1.48 | 3.42 | 1.67 | info | info |
| default | nextcloud_noscript_p999_ms_c200 | ms | 1.18 | 1.04 | 2.73 | 1.33 | info | info |
| default | nextcloud_noscript_p999_ms_c500 | ms | 5.15 | 4.89 | 7.62 | 5.28 | info | info |
| default | nextcloud_noscript_p99_ms_c200 | ms | 0.935 | 0.855 | 2.5 | 0.967 | info | info |
| default | nextcloud_noscript_p99_ms_c500 | ms | 2.46 | 2.27 | 6.21 | 2.58 | info | info |
| default | nextcloud_ops_c200 | ops/s | 257,504 | 349,630 | 152,462 | 323,553 | rel: >= 293,633 (10% under 326,259, recorded 323,553 scaled by host speed 1.01x (group))<br>vs_redis: 0.44x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_ops_c500 | ops/s | 267,804 | 337,449 | 145,560 | 313,767 | rel: >= 284,752 (10% under 316,391, recorded 313,767 scaled by host speed 1.01x (group))<br>vs_redis: 0.43x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_p50_ms_c200 | ms | 0.551 | 0.519 | 1.27 | 0.607 | info | info |
| default | nextcloud_p50_ms_c500 | ms | 1.38 | 1.42 | 3.34 | 1.53 | info | info |
| default | nextcloud_p999_ms_c200 | ms | 12.10 | 1.18 | 2.93 | 1.81 | info | info |
| default | nextcloud_p999_ms_c500 | ms | 21.25 | 5.18 | 7.81 | 6.01 | info | info |
| default | nextcloud_p99_ms_c200 | ms | 5.18 | 0.839 | 2.54 | 0.887 | rel: <= 1.89 (50% over 0.887, +1)<br>vs_redis: 0.33x Redis <= 0.75x | pass<br>pass |
| default | nextcloud_p99_ms_c500 | ms | 11.39 | 2.22 | 6.14 | 2.46 | rel: <= 3.69 (50% over 2.46, +1)<br>vs_redis: 0.36x Redis <= 0.75x | pass<br>pass |
| default | nextcloud_p99_over_noscript_c200 | x | 5.54 | 0.981 | 1.02 | 0.917 | bound: <= 2 | pass |
| default | nextcloud_p99_over_noscript_c500 | x | 4.62 | 0.979 | 0.99 | 0.957 | bound: <= 2 | pass |
| default | superset_cad_deleted_pct_c200 | % | 52.46 | 52.60 | 45.44 | 52.73 | info | info |
| default | superset_cad_deleted_pct_c500 | % | 51.20 | 51.19 | 44.23 | 51.56 | info | info |
| default | superset_ops_c200 | ops/s | 105,256 | 107,516 | 53,464 | 111,666 | rel: >= 101,339 (10% under 112,599, recorded 111,666 scaled by host speed 1.01x (group))<br>vs_redis: 0.50x Redis <= 0.833x | pass<br>pass |
| default | superset_ops_c500 | ops/s | 91,399 | 91,399 | 49,172 | 96,888 | rel: >= 87,928 (10% under 97,698, recorded 96,888 scaled by host speed 1.01x (group))<br>vs_redis: 0.54x Redis <= 0.833x | pass<br>pass |
| default | superset_p50_ms_c200 | ms | 1.81 | 1.85 | 3.71 | 1.77 | info | info |
| default | superset_p50_ms_c500 | ms | 5.34 | 5.44 | 10.24 | 5.12 | info | info |
| default | superset_p999_ms_c200 | ms | 18.18 | 3.92 | 7.84 | 4.05 | info | info |
| default | superset_p999_ms_c500 | ms | 28.67 | 12.54 | 21.38 | 11.90 | info | info |
| default | superset_p99_ms_c200 | ms | 4.86 | 2.7 | 7.1 | 2.67 | rel: <= 4.01 (50% over 2.67, +1)<br>vs_redis: 0.38x Redis <= 0.75x | pass<br>pass |
| default | superset_p99_ms_c500 | ms | 10.88 | 8.64 | 16.19 | 8.51 | rel: <= 12.77 (50% over 8.51, +1)<br>vs_redis: 0.53x Redis <= 0.75x | pass<br>pass |

## 43-slab-churn

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| b100-c10 | load_rss_mib | MiB | 156.2 | 156.1 | 178.8 | 156.5 | info | info |
| b100-c10 | load_used_mib | MiB | 141.6 | 141.6 | 159.2 | 141.6 | info | info |
| b100-c10 | peak_rss_mib | MiB | 181.1 | 182.2 | 179.6 | 182.9 | info | info |
| b100-c10 | peak_vs_off | x | 1 | 1.07 | 1 | 1.04 | bound: <= 1.07 | **FAIL** |
| b100-c10 | peak_x_load | x | 1.16 | 1.17 | 1 | 1.17 | rel: <= 1.23 (5% over 1.17) | pass |
| b100-c10 | peak_x_load_off | x | 1.16 | 1.09 | 1 | 1.12 | info | info |
| b100-c10 | settled_rss_mib | MiB | 181.1 | 160.0 | 173.9 | 160.8 | rel: <= 168.8 (5% over 160.8) | pass |
| b100-c10 | settled_used_mib | MiB | 141.7 | 141.7 | 160.2 | 141.7 | info | info |
| b100-c10 | settled_x_load | x | 1.16 | 1.03 | 0.973 | 1.03 | rel: <= 1.08 (5% over 1.03)<br>bound: <= 1.08 | pass<br>pass |
| b100-c20 | load_rss_mib | MiB | 157.7 | 155.9 | 178.7 | 157.5 | info | info |
| b100-c20 | load_used_mib | MiB | 141.6 | 141.6 | 159.2 | 141.6 | info | info |
| b100-c20 | peak_rss_mib | MiB | 182.4 | 182.8 | 178.7 | 184.5 | info | info |
| b100-c20 | peak_vs_off | x | 1 | 1.02 | 0.991 | 1.02 | bound: <= 1.07 | pass |
| b100-c20 | peak_x_load | x | 1.16 | 1.17 | 1 | 1.17 | rel: <= 1.23 (5% over 1.17) | pass |
| b100-c20 | peak_x_load_off | x | 1.15 | 1.15 | 1.01 | 1.15 | info | info |
| b100-c20 | settled_rss_mib | MiB | 182.4 | 163.9 | 174.5 | 165.1 | rel: <= 173.3 (5% over 165.1) | pass |
| b100-c20 | settled_used_mib | MiB | 141.7 | 141.7 | 160.9 | 141.7 | info | info |
| b100-c20 | settled_x_load | x | 1.16 | 1.05 | 0.976 | 1.05 | rel: <= 1.1 (5% over 1.05)<br>bound: <= 1.08 | pass<br>pass |
| kb1-c10 | load_rss_mib | MiB | 1,043 | 1,044 | 1,302 | 1,045 | info | info |
| kb1-c10 | load_used_mib | MiB | 1,027 | 1,027 | 1,273 | 1,027 | info | info |
| kb1-c10 | peak_rss_mib | MiB | 1,194 | 1,203 | 1,303 | 1,206 | info | info |
| kb1-c10 | peak_vs_off | x | 1 | 1.01 | 1 | 1.01 | bound: <= 1.07 | pass |
| kb1-c10 | peak_x_load | x | 1.15 | 1.15 | 1 | 1.15 | rel: <= 1.21 (5% over 1.15) | pass |
| kb1-c10 | peak_x_load_off | x | 1.14 | 1.14 | 1 | 1.14 | info | info |
| kb1-c10 | settled_rss_mib | MiB | 1,194 | 1,077 | 1,299 | 1,079 | rel: <= 1,133 (5% over 1,079) | pass |
| kb1-c10 | settled_used_mib | MiB | 1,027 | 1,027 | 1,274 | 1,027 | info | info |
| kb1-c10 | settled_x_load | x | 1.15 | 1.03 | 0.998 | 1.03 | rel: <= 1.08 (5% over 1.03)<br>bound: <= 1.07 | pass<br>pass |
| kb1-c20 | load_rss_mib | MiB | 1,043 | 1,043 | 1,302 | 1,045 | info | info |
| kb1-c20 | load_used_mib | MiB | 1,027 | 1,027 | 1,273 | 1,027 | info | info |
| kb1-c20 | peak_rss_mib | MiB | 1,179 | 1,197 | 1,304 | 1,193 | info | info |
| kb1-c20 | peak_vs_off | x | 1 | 1.02 | 1 | 1.01 | bound: <= 1.07 | pass |
| kb1-c20 | peak_x_load | x | 1.13 | 1.15 | 1 | 1.14 | rel: <= 1.2 (5% over 1.14) | pass |
| kb1-c20 | peak_x_load_off | x | 1.13 | 1.13 | 1 | 1.13 | info | info |
| kb1-c20 | settled_rss_mib | MiB | 1,179 | 1,094 | 1,300 | 1,099 | rel: <= 1,154 (5% over 1,099) | pass |
| kb1-c20 | settled_used_mib | MiB | 1,027 | 1,027 | 1,275 | 1,027 | info | info |
| kb1-c20 | settled_x_load | x | 1.13 | 1.05 | 0.998 | 1.05 | rel: <= 1.1 (5% over 1.05)<br>bound: <= 1.07 | pass<br>pass |
| mixed-c10 | load_rss_mib | MiB | 970.5 | 979.9 | 1,056 | 973.8 | info | info |
| mixed-c10 | load_used_mib | MiB | 954.9 | 963.2 | 1,032 | 954.9 | info | info |
| mixed-c10 | peak_rss_mib | MiB | 1,014 | 1,008 | 1,061 | 1,009 | info | info |
| mixed-c10 | peak_x_load | x | 1.04 | 1.03 | 1 | 1.04 | rel: <= 1.14 (10% over 1.04) | pass |
| mixed-c10 | settled_rss_mib | MiB | 1,014 | 1,008 | 1,055 | 1,009 | rel: <= 1,060 (5% over 1,009) | pass |
| mixed-c10 | settled_used_mib | MiB | 953.4 | 961.7 | 1,030 | 953.4 | info | info |
| mixed-c10 | settled_x_load | x | 1.04 | 1.03 | 0.999 | 1.04 | rel: <= 1.09 (5% over 1.04) | pass |
| mixed-c20 | load_rss_mib | MiB | 971.2 | 980.1 | 1,056 | 973.9 | info | info |
| mixed-c20 | load_used_mib | MiB | 954.9 | 963.2 | 1,032 | 954.9 | info | info |
| mixed-c20 | peak_rss_mib | MiB | 1,053 | 1,016 | 1,075 | 992.6 | info | info |
| mixed-c20 | peak_x_load | x | 1.08 | 1.04 | 1.02 | 1.02 | rel: <= 1.12 (10% over 1.02) | pass |
| mixed-c20 | settled_rss_mib | MiB | 1,053 | 1,016 | 1,056 | 992.6 | rel: <= 1,042 (5% over 992.6) | pass |
| mixed-c20 | settled_used_mib | MiB | 953.7 | 962.0 | 1,030 | 953.7 | info | info |
| mixed-c20 | settled_x_load | x | 1.08 | 1.04 | 1 | 1.02 | rel: <= 1.07 (5% over 1.02) | pass |
| pass-latency | get_ops_per_s_pass | ops/s | 156,959 | 169,956 | - | 154,320 | info | info |
| pass-latency | get_p999_ms | ms | 0.527 | 0.563 | - | 0.627 | rel: <= 0.827 (25% over 0.627, +0.2) | pass |
| pass-latency | get_p99_excess_ms | ms | -0.243 | -0.198 | - | -0.228 | bound: <= 0.2 | pass |
| pass-latency | get_p99_idle_ms | ms | 0.471 | 0.431 | - | 0.479 | info | info |
| pass-latency | get_p99_ms | ms | 0.467 | 0.439 | - | 0.487 | rel: <= 0.687 (25% over 0.487, +0.2) | pass |
| pass-latency | get_p99_pass_over_idle | x | 0.983 | 1.04 | - | 1.02 | info | info |
| pass-latency | pass_s | s | 7.47 | 14.44 | - | 18.91 | info | info |
| pass-latency | set_ops_per_s_pass | ops/s | 156,970 | 169,952 | - | 154,322 | info | info |
| pass-latency | set_p999_ms | ms | 0.507 | 0.551 | - | 0.671 | rel: <= 0.871 (25% over 0.671, +0.2) | pass |
| pass-latency | set_p99_excess_ms | ms | -0.234 | -0.207 | - | -0.232 | bound: <= 0.2 | pass |
| pass-latency | set_p99_idle_ms | ms | 0.475 | 0.431 | - | 0.479 | info | info |
| pass-latency | set_p99_ms | ms | 0.471 | 0.439 | - | 0.487 | rel: <= 0.687 (25% over 0.487, +0.2) | pass |
| pass-latency | set_p99_pass_over_idle | x | 1.01 | 1.02 | - | 1.02 | info | info |
| snapshot | bgsave_rss_mib | MiB | 2,289 | 2,294 | 2,584 | 2,289 | info | info |
| snapshot | final_rss_mib | MiB | 2,439 | 2,179 | 2,584 | 2,208 | rel: <= 2,319 (5% over 2,208) | pass |
| snapshot | final_used_mib | MiB | 2,052 | 2,053 | 2,545 | 2,053 | info | info |
| snapshot | final_x_used | x | 1.19 | 1.06 | 1.01 | 1.08 | rel: <= 1.13 (5% over 1.08) | pass |
| snapshot | load_rss_mib | MiB | 2,074 | 2,070 | 2,587 | 2,074 | info | info |
| snapshot | peak_rss_mib | MiB | 2,692 | 2,531 | 2,600 | 2,564 | info | info |
| snapshot | rewrite_rss_mib | MiB | 2,439 | 2,178 | 2,591 | 2,210 | info | info |

## 44-vector-sets-hnsw

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| glove100_100k | bytes_per_vector | B | 495.7 | 548.0 | 869.2 | 547.9 | rel: <= 575.3 (5% over 547.9) | pass |
| glove100_100k | graph_ready_s | s | 0.0001 | 0.209 | 0.0002 | 0.21 | info | info |
| glove100_100k | recall_at_10 | ratio | 1 | 0.902 | 0.873 | 0.896 | rel: >= 0.878 (2% under 0.896)<br>vs_redis: 0.97x Redis <= 1.0101x | pass<br>pass |
| glove100_100k | vadd_per_s | VADD/s | 277,462 | 15,385 | 2,334 | 13,500 | rel: >= 12,605 (10% under 14,005, recorded 13,500 scaled by host speed 1.04x (group)) | pass |
| glove100_100k | vsim_p50_ms_c1 | ms | 11.96 | 0.29 | 0.598 | 0.347 | info | info |
| glove100_100k | vsim_p50_ms_c50 | ms | 152.1 | 3.01 | 6.58 | 3.56 | info | info |
| glove100_100k | vsim_p50_ms_c8 | ms | 23.71 | 0.526 | 1.13 | 0.628 | info | info |
| glove100_100k | vsim_p99_ms_c1 | ms | 12.72 | 0.335 | 0.804 | 0.454 | info | info |
| glove100_100k | vsim_p99_ms_c50 | ms | 157.7 | 3.59 | 11.77 | 4.21 | info | info |
| glove100_100k | vsim_p99_ms_c8 | ms | 36.52 | 0.893 | 2.26 | 1.07 | info | info |
| glove100_100k | vsim_qps_c1 | q/s | 83.40 | 3,462 | 1,663 | 2,815 | rel: >= 2,482 (15% under 2,920, recorded 2,815 scaled by host speed 1.04x (group))<br>vs_redis: 0.48x Redis <= 1.2x | pass<br>pass |
| glove100_100k | vsim_qps_c50 | q/s | 337.1 | 16,643 | 7,424 | 14,211 | rel: >= 12,532 (15% under 14,743, recorded 14,211 scaled by host speed 1.04x (group))<br>vs_redis: 0.45x Redis <= 1.15x | pass<br>pass |
| glove100_100k | vsim_qps_c8 | q/s | 337.2 | 14,223 | 6,518 | 12,097 | rel: >= 10,667 (15% under 12,550, recorded 12,097 scaled by host speed 1.04x (group))<br>vs_redis: 0.46x Redis <= 1.15x | pass<br>pass |
| laion768_100k | bytes_per_vector | B | 3,168 | 1,253 | 1,525 | 1,253 | rel: <= 1,316 (5% over 1,253) | pass |
| laion768_100k | graph_ready_s | s | 0.0001 | 0.261 | 0.0001 | 0.365 | info | info |
| laion768_100k | recall_at_10 | ratio | 0.998 | 0.972 | 0.967 | 0.969 | rel: >= 0.95 (2% under 0.969)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| laion768_100k | vadd_per_s | VADD/s | 131,332 | 12,071 | 1,817 | 9,848 | rel: >= 9,091 (10% under 10,101, recorded 9,848 scaled by host speed 1.03x (group)) | pass |
| laion768_100k | vsim_p50_ms_c1 | ms | 39.38 | 0.412 | 0.624 | 0.492 | info | info |
| laion768_100k | vsim_p50_ms_c50 | ms | 482.1 | 4.41 | 7.41 | 5.28 | info | info |
| laion768_100k | vsim_p50_ms_c8 | ms | 78.82 | 0.745 | 1.22 | 0.909 | info | info |
| laion768_100k | vsim_p99_ms_c1 | ms | 41.75 | 0.522 | 0.85 | 0.629 | info | info |
| laion768_100k | vsim_p99_ms_c50 | ms | 524.0 | 5.22 | 13.12 | 6.27 | info | info |
| laion768_100k | vsim_p99_ms_c8 | ms | 81.60 | 1.28 | 2.46 | 1.61 | info | info |
| laion768_100k | vsim_qps_c1 | q/s | 25.31 | 2,439 | 1,600 | 2,052 | rel: >= 1,789 (15% under 2,105, recorded 2,052 scaled by host speed 1.03x (group))<br>vs_redis: 0.66x Redis <= 1.2x | pass<br>pass |
| laion768_100k | vsim_qps_c50 | q/s | 100.1 | 11,347 | 6,593 | 9,493 | rel: >= 8,277 (15% under 9,737, recorded 9,493 scaled by host speed 1.03x (group))<br>vs_redis: 0.58x Redis <= 1.15x | pass<br>pass |
| laion768_100k | vsim_qps_c8 | q/s | 101.4 | 10,085 | 6,014 | 8,305 | rel: >= 7,241 (15% under 8,519, recorded 8,305 scaled by host speed 1.03x (group))<br>vs_redis: 0.60x Redis <= 1.15x | pass<br>pass |
| laion768_100k_noquant | bytes_per_vector | B | 3,168 | 3,564 | 3,829 | 3,564 | rel: <= 3,742 (5% over 3,564)<br>vs_redis: 0.93x Redis <= 1x | pass<br>pass |
| laion768_100k_noquant | graph_ready_s | s | 0.0001 | 0.73 | 0.0001 | 0.787 | info | info |
| laion768_100k_noquant | recall_at_10 | ratio | 0.997 | 0.992 | 0.988 | 0.992 | rel: >= 0.972 (2% under 0.992)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| laion768_100k_noquant | vadd_per_s | VADD/s | 131,005 | 5,031 | 1,030 | 4,849 | rel: >= 4,365 (10% under 4,849, host speed 1.00x (group)) | pass |
| laion768_100k_noquant | vsim_p50_ms_c1 | ms | 38.89 | 0.752 | 0.801 | 0.753 | info | info |
| laion768_100k_noquant | vsim_p50_ms_c50 | ms | 509.7 | 8.65 | 9.84 | 8.98 | info | info |
| laion768_100k_noquant | vsim_p50_ms_c8 | ms | 78.70 | 1.45 | 1.62 | 1.49 | info | info |
| laion768_100k_noquant | vsim_p99_ms_c1 | ms | 43.34 | 1.03 | 1.07 | 1.02 | info | info |
| laion768_100k_noquant | vsim_p99_ms_c50 | ms | 1,053 | 9.97 | 17.35 | 10.57 | info | info |
| laion768_100k_noquant | vsim_p99_ms_c8 | ms | 122.5 | 2.68 | 3.1 | 2.68 | info | info |
| laion768_100k_noquant | vsim_qps_c1 | q/s | 25.55 | 1,335 | 1,251 | 1,333 | rel: >= 1,133 (15% under 1,333, host speed 1.00x (group))<br>vs_redis: 0.94x Redis <= 1.2x | pass<br>pass |
| laion768_100k_noquant | vsim_qps_c50 | q/s | 100.6 | 5,776 | 4,956 | 5,590 | rel: >= 4,752 (15% under 5,590, host speed 1.00x (group))<br>vs_redis: 0.86x Redis <= 1.15x | pass<br>pass |
| laion768_100k_noquant | vsim_qps_c8 | q/s | 101.4 | 5,236 | 4,614 | 5,173 | rel: >= 4,397 (15% under 5,173, host speed 1.00x (group))<br>vs_redis: 0.88x Redis <= 1.15x | pass<br>pass |
| sift128_100k | bytes_per_vector | B | 607.7 | 612.1 | 884.6 | 612.2 | rel: <= 642.8 (5% over 612.2) | pass |
| sift128_100k | graph_ready_s | s | 0.0001 | 0.054 | 0.0001 | 0.105 | info | info |
| sift128_100k | recall_at_10 | ratio | 1 | 0.974 | 0.972 | 0.976 | rel: >= 0.956 (2% under 0.976)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| sift128_100k | vadd_per_s | VADD/s | 276,108 | 21,034 | 4,042 | 18,853 | rel: >= 17,671 (10% under 19,635, recorded 18,853 scaled by host speed 1.04x (group)) | pass |
| sift128_100k | vsim_p50_ms_c1 | ms | 11.99 | 0.262 | 0.457 | 0.294 | info | info |
| sift128_100k | vsim_p50_ms_c50 | ms | 151.4 | 2.69 | 5.49 | 2.96 | info | info |
| sift128_100k | vsim_p50_ms_c8 | ms | 24.53 | 0.466 | 0.973 | 0.522 | info | info |
| sift128_100k | vsim_p99_ms_c1 | ms | 12.62 | 0.298 | 0.558 | 0.341 | info | info |
| sift128_100k | vsim_p99_ms_c50 | ms | 170.7 | 3.26 | 9.65 | 3.57 | info | info |
| sift128_100k | vsim_p99_ms_c8 | ms | 37.83 | 0.848 | 1.78 | 0.698 | info | info |
| sift128_100k | vsim_qps_c1 | q/s | 83.41 | 3,830 | 2,194 | 3,408 | rel: >= 3,017 (15% under 3,549, recorded 3,408 scaled by host speed 1.04x (group))<br>vs_redis: 0.57x Redis <= 1.2x | pass<br>pass |
| sift128_100k | vsim_qps_c50 | q/s | 324.1 | 18,826 | 8,885 | 16,855 | rel: >= 14,921 (15% under 17,554, recorded 16,855 scaled by host speed 1.04x (group))<br>vs_redis: 0.47x Redis <= 1.15x | pass<br>pass |
| sift128_100k | vsim_qps_c8 | q/s | 325.7 | 15,916 | 7,855 | 15,264 | rel: >= 13,512 (15% under 15,896, recorded 15,264 scaled by host speed 1.04x (group))<br>vs_redis: 0.49x Redis <= 1.15x | pass<br>pass |
| sift128_100k_default | bytes_per_vector | B | 607.7 | 997.6 | 885.3 | 997.3 | rel: <= 1,047 (5% over 997.3) | pass |
| sift128_100k_default | graph_ready_s | s | 0.0001 | 0.158 | 0.0001 | 0.21 | info | info |
| sift128_100k_default | recall_at_10 | ratio | 1 | 0.999 | 0.973 | 0.998 | rel: >= 0.978 (2% under 0.998)<br>vs_redis: 0.97x Redis <= 1.0101x | pass<br>pass |
| sift128_100k_default | vadd_per_s | VADD/s | 321,247 | 16,883 | 3,778 | 15,201 | rel: >= 13,382 (10% under 14,869, recorded 15,201 scaled by host speed 0.98x (group)) | pass |
| sift128_100k_default | vsim_p50_ms_c1 | ms | 12.64 | 0.373 | 0.463 | 0.386 | info | info |
| sift128_100k_default | vsim_p50_ms_c50 | ms | 155.3 | 3.74 | 5.54 | 3.95 | info | info |
| sift128_100k_default | vsim_p50_ms_c8 | ms | 25.30 | 0.643 | 0.978 | 0.69 | info | info |
| sift128_100k_default | vsim_p99_ms_c1 | ms | 13.45 | 0.483 | 0.57 | 0.49 | info | info |
| sift128_100k_default | vsim_p99_ms_c50 | ms | 168.2 | 4.74 | 9.78 | 4.56 | info | info |
| sift128_100k_default | vsim_p99_ms_c8 | ms | 39.02 | 1.13 | 1.81 | 1.14 | info | info |
| sift128_100k_default | vsim_qps_c1 | q/s | 78.93 | 2,687 | 2,160 | 2,603 | rel: >= 2,164 (15% under 2,546, recorded 2,603 scaled by host speed 0.98x (group))<br>vs_redis: 0.80x Redis <= 1.2x | pass<br>pass |
| sift128_100k_default | vsim_qps_c50 | q/s | 314.6 | 13,318 | 8,804 | 12,691 | rel: >= 10,551 (15% under 12,413, recorded 12,691 scaled by host speed 0.98x (group))<br>vs_redis: 0.66x Redis <= 1.15x | pass<br>pass |
| sift128_100k_default | vsim_qps_c8 | q/s | 315.4 | 11,634 | 7,788 | 10,929 | rel: >= 9,087 (15% under 10,690, recorded 10,929 scaled by host speed 0.98x (group))<br>vs_redis: 0.67x Redis <= 1.15x | pass<br>pass |
| sift128_100k_noquant | bytes_per_vector | B | 607.7 | 997.7 | 1,270 | 997.4 | rel: <= 1,047 (5% over 997.4)<br>vs_redis: 0.79x Redis <= 1x | pass<br>pass |
| sift128_100k_noquant | graph_ready_s | s | 0.0001 | 0.158 | 0.0001 | 0.105 | info | info |
| sift128_100k_noquant | recall_at_10 | ratio | 1 | 0.998 | 0.995 | 0.998 | rel: >= 0.978 (2% under 0.998)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| sift128_100k_noquant | vadd_per_s | VADD/s | 255,332 | 17,156 | 3,552 | 14,781 | rel: >= 13,446 (10% under 14,940, recorded 14,781 scaled by host speed 1.01x (group)) | pass |
| sift128_100k_noquant | vsim_p50_ms_c1 | ms | 11.96 | 0.348 | 0.427 | 0.384 | info | info |
| sift128_100k_noquant | vsim_p50_ms_c50 | ms | 158.4 | 3.61 | 5.83 | 3.89 | info | info |
| sift128_100k_noquant | vsim_p50_ms_c8 | ms | 24.38 | 0.599 | 1.02 | 0.664 | info | info |
| sift128_100k_noquant | vsim_p99_ms_c1 | ms | 13.00 | 0.419 | 0.544 | 0.46 | info | info |
| sift128_100k_noquant | vsim_p99_ms_c50 | ms | 164.4 | 4.25 | 10.37 | 4.59 | info | info |
| sift128_100k_noquant | vsim_p99_ms_c8 | ms | 37.54 | 1.04 | 1.89 | 0.907 | info | info |
| sift128_100k_noquant | vsim_qps_c1 | q/s | 83.23 | 2,889 | 2,323 | 2,625 | rel: >= 2,255 (15% under 2,653, recorded 2,625 scaled by host speed 1.01x (group))<br>vs_redis: 0.80x Redis <= 1.2x | pass<br>pass |
| sift128_100k_noquant | vsim_qps_c50 | q/s | 324.8 | 14,135 | 8,347 | 12,843 | rel: >= 11,034 (15% under 12,982, recorded 12,843 scaled by host speed 1.01x (group))<br>vs_redis: 0.59x Redis <= 1.15x | pass<br>pass |
| sift128_100k_noquant | vsim_qps_c8 | q/s | 327.7 | 12,360 | 7,477 | 12,003 | rel: >= 10,313 (15% under 12,133, recorded 12,003 scaled by host speed 1.01x (group))<br>vs_redis: 0.60x Redis <= 1.15x | pass<br>pass |
| sift128_10k | bytes_per_vector | B | 632.3 | 702.7 | 885.3 | 701.9 | rel: <= 737.0 (5% over 701.9) | pass |
| sift128_10k | graph_ready_s | s | 0.0001 | 0.102 | 0.0001 | 0.153 | info | info |
| sift128_10k | recall_at_10 | ratio | 1 | 0.982 | 0.982 | 0.982 | rel: >= 0.962 (2% under 0.982)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| sift128_10k | vadd_per_s | VADD/s | 193,668 | 34,090 | 8,459 | 29,779 | rel: >= 26,767 (10% under 29,741, recorded 29,779 scaled by host speed 1.00x (group)) | pass |
| sift128_10k | vsim_p50_ms_c1 | ms | 0.596 | 0.21 | 0.343 | 0.238 | info | info |
| sift128_10k | vsim_p50_ms_c50 | ms | 7.49 | 1.93 | 4.45 | 2.17 | info | info |
| sift128_10k | vsim_p50_ms_c8 | ms | 1.26 | 0.366 | 0.766 | 0.395 | info | info |
| sift128_10k | vsim_p99_ms_c1 | ms | 0.665 | 0.27 | 0.436 | 0.303 | info | info |
| sift128_10k | vsim_p99_ms_c50 | ms | 8.28 | 2.48 | 7.73 | 2.73 | info | info |
| sift128_10k | vsim_p99_ms_c8 | ms | 2.02 | 0.664 | 1.32 | 0.732 | info | info |
| sift128_10k | vsim_qps_c1 | q/s | 1,670 | 4,748 | 2,855 | 4,166 | rel: >= 3,537 (15% under 4,161, recorded 4,166 scaled by host speed 1.00x (group))<br>vs_redis: 0.60x Redis <= 1.2x | pass<br>pass |
| sift128_10k | vsim_qps_c50 | q/s | 6,681 | 25,800 | 10,892 | 22,907 | rel: >= 19,446 (15% under 22,878, recorded 22,907 scaled by host speed 1.00x (group))<br>vs_redis: 0.42x Redis <= 1.15x | pass<br>pass |
| sift128_10k | vsim_qps_c8 | q/s | 6,074 | 20,588 | 10,077 | 18,742 | rel: >= 15,910 (15% under 18,718, recorded 18,742 scaled by host speed 1.00x (group))<br>vs_redis: 0.49x Redis <= 1.15x | pass<br>pass |
| sift128_1m | bytes_per_vector | B | 665.1 | 754.5 | 885.1 | 754.3 | rel: <= 792.0 (5% over 754.3) | pass |
| sift128_1m | graph_ready_s | s | 0.0001 | 0.0131 | 0.0001 | 0.0137 | info | info |
| sift128_1m | recall_at_10 | ratio | 1 | 0.959 | 0.952 | 0.957 | rel: >= 0.938 (2% under 0.957)<br>vs_redis: 0.99x Redis <= 1.0101x | pass<br>pass |
| sift128_1m | vadd_per_s | VADD/s | 299,431 | 14,846 | 2,162 | 12,658 | rel: >= 11,494 (10% under 12,771, recorded 12,658 scaled by host speed 1.01x (group)) | pass |
| sift128_1m | vsim_p50_ms_c1 | ms | 144.7 | 0.342 | 0.541 | 0.393 | info | info |
| sift128_1m | vsim_p50_ms_c50 | ms | 1,819 | 3.48 | 6.56 | 4.09 | info | info |
| sift128_1m | vsim_p50_ms_c8 | ms | 310.5 | 0.598 | 1.1 | 0.72 | info | info |
| sift128_1m | vsim_p99_ms_c1 | ms | 151.0 | 0.393 | 0.663 | 0.462 | info | info |
| sift128_1m | vsim_p99_ms_c50 | ms | 3,547 | 4.07 | 11.64 | 4.79 | info | info |
| sift128_1m | vsim_p99_ms_c8 | ms | 470.2 | 0.991 | 2.21 | 1.25 | info | info |
| sift128_1m | vsim_qps_c1 | q/s | 6.9 | 2,939 | 1,858 | 2,565 | rel: >= 2,199 (15% under 2,588, recorded 2,565 scaled by host speed 1.01x (group))<br>vs_redis: 0.63x Redis <= 1.2x | pass<br>pass |
| sift128_1m | vsim_qps_c50 | q/s | 26.02 | 14,416 | 7,426 | 12,248 | rel: >= 10,504 (15% under 12,357, recorded 12,248 scaled by host speed 1.01x (group))<br>vs_redis: 0.52x Redis <= 1.15x | pass<br>pass |
| sift128_1m | vsim_qps_c8 | q/s | 25.51 | 12,443 | 6,658 | 10,387 | rel: >= 8,908 (15% under 10,480, recorded 10,387 scaled by host speed 1.01x (group))<br>vs_redis: 0.54x Redis <= 1.15x | pass<br>pass |

## 46-values-near-slab-limits

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| near-2k | cpu_step_2016_2028 | x | 1.03 | 1.02 | 1 | 1.01 | info | info |
| near-2k | cpu_us_1900 | us | 2 | 2 | 1.79 | 1.77 | info | info |
| near-2k | cpu_us_2000 | us | 2.06 | 2.08 | 1.81 | 1.79 | info | info |
| near-2k | cpu_us_2016 | us | 2.03 | 2.04 | 1.88 | 1.79 | info | info |
| near-2k | cpu_us_2028 | us | 2.07 | 2.05 | 1.91 | 1.81 | info | info |
| near-2k | cpu_us_2100 | us | 2.13 | 2.11 | 1.97 | 1.83 | info | info |
| near-2k | cpu_us_2200 | us | 2.15 | 2.16 | 2.06 | 1.94 | info | info |
| near-2k | rss_b_1900 | B | 2,038 | 2,044 | 2,192 | 2,035 | info | info |
| near-2k | rss_b_2000 | B | 2,098 | 2,103 | 2,191 | 2,106 | info | info |
| near-2k | rss_b_2016 | B | 2,101 | 2,104 | 2,191 | 2,105 | info | info |
| near-2k | rss_b_2028 | B | 2,166 | 2,159 | 2,191 | 2,152 | info | info |
| near-2k | rss_b_2100 | B | 2,235 | 2,204 | 2,659 | 2,201 | rel: <= 2,267 (3% over 2,201) | pass |
| near-2k | rss_b_2200 | B | 2,310 | 2,297 | 2,659 | 2,297 | info | info |
| near-2k | set_kops_1900 | kops | 1,740 | 1,736 | 558.1 | 1,868 | info | info |
| near-2k | set_kops_2000 | kops | 1,687 | 1,673 | 553.9 | 1,786 | info | info |
| near-2k | set_kops_2016 | kops | 1,678 | 1,686 | 529.1 | 1,763 | info | info |
| near-2k | set_kops_2028 | kops | 1,671 | 1,664 | 524.3 | 1,770 | info | info |
| near-2k | set_kops_2100 | kops | 1,660 | 1,653 | 508.3 | 1,788 | info | info |
| near-2k | set_kops_2200 | kops | 1,514 | 1,509 | 485.2 | 1,629 | info | info |
| near-2k | step_2016_2028 | x | 0.993 | 0.993 | 0.995 | 1.01 | bound: >= 0.97 | pass |
| near-2k | used_b_1900 | B | 1,967 | 1,967 | 2,106 | 1,967 | info | info |
| near-2k | used_b_2000 | B | 2,063 | 2,063 | 2,106 | 2,063 | info | info |
| near-2k | used_b_2016 | B | 2,063 | 2,063 | 2,106 | 2,063 | info | info |
| near-2k | used_b_2028 | B | 2,127 | 2,111 | 2,106 | 2,111 | info | info |
| near-2k | used_b_2100 | B | 2,191 | 2,159 | 2,618 | 2,159 | info | info |
| near-2k | used_b_2200 | B | 2,255 | 2,255 | 2,618 | 2,255 | info | info |
| near-2k | worst_overhead_pct | % | 2.77 | 2.96 | 18.88 | 2.46 | bound: <= 3 | pass |
| near-4k | cpu_step_4048_4056 | x | 1.05 | 1.06 | 1.02 | 1.08 | info | info |
| near-4k | cpu_step_4064_4072 | x | 1.1 | 1.06 | 0.995 | 1.06 | info | info |
| near-4k | cpu_step_4088_4100 | x | 1.05 | 1.04 | 1.06 | 1.02 | info | info |
| near-4k | cpu_us_3500 | us | 3.03 | 2.99 | 2.81 | 2.58 | info | info |
| near-4k | cpu_us_3600 | us | 3.24 | 3.2 | 2.82 | 2.67 | info | info |
| near-4k | cpu_us_3700 | us | 3.29 | 3.14 | 2.71 | 2.67 | info | info |
| near-4k | cpu_us_3800 | us | 3.25 | 3.11 | 2.75 | 2.68 | info | info |
| near-4k | cpu_us_3900 | us | 3.27 | 3.14 | 2.83 | 2.74 | info | info |
| near-4k | cpu_us_4000 | us | 3.35 | 3.21 | 2.83 | 2.76 | info | info |
| near-4k | cpu_us_4048 | us | 3.19 | 3.02 | 2.89 | 2.65 | info | info |
| near-4k | cpu_us_4056 | us | 3.4 | 3.27 | 2.96 | 2.87 | info | info |
| near-4k | cpu_us_4064 | us | 3.46 | 3.34 | 3.11 | 2.84 | info | info |
| near-4k | cpu_us_4072 | us | 3.8 | 3.47 | 3.09 | 2.98 | info | info |
| near-4k | cpu_us_4088 | us | 3.79 | 3.39 | 3.09 | 2.93 | info | info |
| near-4k | cpu_us_4100 | us | 4.04 | 3.51 | 3.3 | 2.99 | info | info |
| near-4k | cpu_us_4200 | us | 4.05 | 3.52 | 3.34 | 3.05 | info | info |
| near-4k | cpu_us_4300 | us | 4 | 3.66 | 3.36 | 3.08 | info | info |
| near-4k | cpu_us_4400 | us | 4.09 | 3.65 | 2.69 | 3.07 | info | info |
| near-4k | cpu_us_4500 | us | 4.18 | 3.7 | 2.54 | 3.12 | info | info |
| near-4k | rss_b_3500 | B | 3,689 | 3,593 | 3,680 | 3,589 | info | info |
| near-4k | rss_b_3600 | B | 3,900 | 3,752 | 4,299 | 3,749 | info | info |
| near-4k | rss_b_3700 | B | 3,899 | 3,831 | 4,300 | 3,832 | info | info |
| near-4k | rss_b_3800 | B | 3,900 | 3,915 | 4,299 | 3,915 | info | info |
| near-4k | rss_b_3900 | B | 4,142 | 4,003 | 4,299 | 4,003 | info | info |
| near-4k | rss_b_4000 | B | 4,143 | 4,100 | 4,300 | 4,094 | info | info |
| near-4k | rss_b_4048 | B | 4,142 | 4,144 | 4,299 | 4,140 | info | info |
| near-4k | rss_b_4056 | B | 4,142 | 4,144 | 4,300 | 4,139 | info | info |
| near-4k | rss_b_4064 | B | 4,144 | 4,144 | 4,299 | 4,142 | info | info |
| near-4k | rss_b_4072 | B | 4,190 | 4,193 | 4,300 | 4,190 | info | info |
| near-4k | rss_b_4088 | B | 4,192 | 4,192 | 4,300 | 4,184 | info | info |
| near-4k | rss_b_4100 | B | 4,212 | 4,289 | 5,232 | 4,287 | info | info |
| near-4k | rss_b_4200 | B | 4,307 | 4,392 | 5,234 | 4,393 | info | info |
| near-4k | rss_b_4300 | B | 4,405 | 4,483 | 5,233 | 4,484 | rel: <= 4,618 (3% over 4,484) | pass |
| near-4k | rss_b_4400 | B | 4,499 | 4,573 | 5,233 | 4,573 | info | info |
| near-4k | rss_b_4500 | B | 4,611 | 4,694 | 5,232 | 4,695 | info | info |
| near-4k | set_kops_3500 | kops | 1,181 | 1,183 | 354.8 | 1,269 | info | info |
| near-4k | set_kops_3600 | kops | 1,109 | 1,104 | 355.3 | 1,178 | info | info |
| near-4k | set_kops_3700 | kops | 1,099 | 1,120 | 368.8 | 1,169 | info | info |
| near-4k | set_kops_3800 | kops | 1,108 | 1,130 | 362.4 | 1,172 | info | info |
| near-4k | set_kops_3900 | kops | 1,096 | 1,106 | 353.4 | 1,171 | info | info |
| near-4k | set_kops_4000 | kops | 1,093 | 1,115 | 354.2 | 1,165 | info | info |
| near-4k | set_kops_4048 | kops | 1,114 | 1,112 | 345.6 | 1,173 | info | info |
| near-4k | set_kops_4056 | kops | 1,034 | 1,037 | 337.8 | 1,098 | info | info |
| near-4k | set_kops_4064 | kops | 1,039 | 1,024 | 322.0 | 1,091 | info | info |
| near-4k | set_kops_4072 | kops | 978.7 | 1,022 | 323.3 | 1,087 | info | info |
| near-4k | set_kops_4088 | kops | 978.4 | 1,031 | 323.3 | 1,075 | info | info |
| near-4k | set_kops_4100 | kops | 932.8 | 1,013 | 302.9 | 1,074 | info | info |
| near-4k | set_kops_4200 | kops | 929.5 | 1,017 | 299.8 | 1,085 | info | info |
| near-4k | set_kops_4300 | kops | 933.9 | 987.6 | 297.6 | 1,067 | info | info |
| near-4k | set_kops_4400 | kops | 920.3 | 980.7 | 371.7 | 1,074 | info | info |
| near-4k | set_kops_4500 | kops | 891.5 | 949.4 | 393.4 | 1,051 | info | info |
| near-4k | step_4048_4056 | x | 0.932 | 0.933 | 0.982 | 0.935 | info | info |
| near-4k | step_4064_4072 | x | 0.942 | 0.983 | 1 | 1 | rel: >= 0.97 (3% under 1) | pass |
| near-4k | step_4088_4100 | x | 0.96 | 0.98 | 0.946 | 0.988 | bound: >= 0.97 | pass |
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
| near-4k | worst_overhead_pct | % | 6.11 | 2.68 | 23.22 | 2.74 | bound: <= 3 | pass |
| near-max | cpu_step_26192_26208 | x | 1.01 | 1.01 | 1.01 | 0.973 | info | info |
| near-max | cpu_us_24000 | us | 21.01 | 20.06 | 9.15 | 18.89 | info | info |
| near-max | cpu_us_25000 | us | 16.45 | 15.94 | 9.54 | 13.92 | info | info |
| near-max | cpu_us_26000 | us | 17.26 | 16.80 | 9.66 | 14.86 | info | info |
| near-max | cpu_us_26192 | us | 16.38 | 15.98 | 9.71 | 14.51 | info | info |
| near-max | cpu_us_26208 | us | 16.43 | 16.07 | 9.8 | 14.08 | info | info |
| near-max | cpu_us_27000 | us | 17.06 | 15.82 | 9.94 | 14.39 | info | info |
| near-max | cpu_us_28000 | us | 16.38 | 15.69 | 11.68 | 14.18 | info | info |
| near-max | rss_b_24000 | B | 24,165 | 24,566 | 24,870 | 24,555 | info | info |
| near-max | rss_b_25000 | B | 25,174 | 25,755 | 28,984 | 25,761 | rel: <= 26,534 (3% over 25,761) | pass |
| near-max | rss_b_26000 | B | 26,164 | 26,405 | 28,983 | 26,390 | info | info |
| near-max | rss_b_26192 | B | 26,362 | 26,394 | 28,989 | 26,411 | info | info |
| near-max | rss_b_26208 | B | 26,388 | 26,408 | 28,984 | 26,400 | info | info |
| near-max | rss_b_27000 | B | 27,168 | 27,199 | 28,988 | 27,191 | info | info |
| near-max | rss_b_28000 | B | 28,176 | 28,198 | 28,984 | 28,197 | info | info |
| near-max | set_kops_24000 | kops | 189.3 | 198.3 | 109.1 | 210.1 | info | info |
| near-max | set_kops_25000 | kops | 241.0 | 247.5 | 104.6 | 282.3 | info | info |
| near-max | set_kops_26000 | kops | 228.8 | 235.9 | 103.3 | 261.3 | info | info |
| near-max | set_kops_26192 | kops | 241.3 | 247.4 | 102.9 | 270.8 | info | info |
| near-max | set_kops_26208 | kops | 241.3 | 245.8 | 101.8 | 279.9 | info | info |
| near-max | set_kops_27000 | kops | 232.5 | 248.6 | 100.8 | 273.9 | info | info |
| near-max | set_kops_28000 | kops | 238.9 | 248.2 | 85.47 | 272.1 | info | info |
| near-max | step_26192_26208 | x | 0.991 | 0.988 | 0.99 | 1.03 | bound: >= 0.97 | pass |
| near-max | used_b_24000 | B | 24,075 | 24,451 | 24,632 | 24,451 | info | info |
| near-max | used_b_25000 | B | 25,075 | 25,635 | 28,728 | 25,635 | info | info |
| near-max | used_b_26000 | B | 26,075 | 26,275 | 28,728 | 26,275 | info | info |
| near-max | used_b_26192 | B | 26,267 | 26,275 | 28,728 | 26,275 | info | info |
| near-max | used_b_26208 | B | 26,283 | 26,291 | 28,728 | 26,283 | info | info |
| near-max | used_b_27000 | B | 27,075 | 27,083 | 28,728 | 27,075 | info | info |
| near-max | used_b_28000 | B | 28,075 | 28,083 | 28,728 | 28,075 | info | info |
| near-max | worst_overhead_pct | % | 0.062 | 2.23 | 12.46 | 2.28 | bound: <= 3 | pass |

## 47-bgsave-collections

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| hash | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| hash | bgsave_s | s | 4.6 | 4.38 | 3.39 | 4.69 | info | info |
| hash | cgroup_growth_mib | MiB | 1,311 | 653.9 | 504.6 | 656.7 | info | info |
| hash | dirty_peak_mib | MiB | 601.3 | 617.6 | 3.85 | 628.1 | info | info |
| hash | dump_mib | MiB | 641.2 | 641.2 | 549.6 | 641.2 | info | info |
| hash | growth_mib | MiB | 641.6 | 2.76 | 487.8 | 2.5 | bound: <= 128.0<br>rel: <= 18.50 (25% over 2.5, +16) | pass<br>pass |
| hash | idle_mib | MiB | 2,223 | 958.6 | 863.0 | 959.0 | rel: <= 1,007 (5% over 959.0) | pass |
| hash | peak_mib | MiB | 2,865 | 961.4 | 1,351 | 961.5 | info | info |
| hash | peak_x_idle | x | 1.29 | 1 | 1.57 | 1 | rel: <= 1.05 (5% over 1) | pass |
| hash | worst_write_ms | ms | 441.3 | 479.2 | 14.06 | 511.1 | rel: <= 766.7 (50% over 511.1, +10)<br>vs_v1_2_2: 1.09x v1.2.2 <= 1.3x | pass<br>pass |
| hash | writes | commands | 487,400 | 474,080 | 354,280 | 495,000 | info | info |
| zset | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| zset | bgsave_s | s | 3.39 | 3.22 | 2.95 | 3.28 | info | info |
| zset | cgroup_growth_mib | MiB | 940.6 | 468.4 | 353.2 | 468.3 | info | info |
| zset | dirty_peak_mib | MiB | 420.0 | 434.8 | 3.9 | 434.2 | info | info |
| zset | dump_mib | MiB | 458.1 | 458.1 | 412.2 | 458.1 | info | info |
| zset | growth_mib | MiB | 460.0 | 14.16 | 334.3 | 11.74 | bound: <= 128.0<br>rel: <= 27.74 (25% over 11.74, +16) | pass<br>pass |
| zset | idle_mib | MiB | 2,004 | 1,157 | 1,235 | 1,426 | rel: <= 1,498 (5% over 1,426) | pass |
| zset | peak_mib | MiB | 2,464 | 1,171 | 1,570 | 1,438 | info | info |
| zset | peak_x_idle | x | 1.23 | 1.01 | 1.27 | 1.01 | rel: <= 1.06 (5% over 1.01) | pass |
| zset | worst_write_ms | ms | 375.5 | 179.0 | 20.61 | 357.6 | rel: <= 536.4 (50% over 357.6, +10)<br>vs_v1_2_2: 0.48x v1.2.2 <= 1.3x | pass<br>pass |
| zset | writes | commands | 220,160 | 376,080 | 332,000 | 330,960 | info | info |

## 49-request-response

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio4 | c16_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio4 | c16_ops_per_s | ops/s | 117,714 | 118,178 | 113,648 | 117,094 | info | info |
| tokio4 | c16_p50_us | us | 131.0 | 130.0 | 136.0 | 131.0 | info | info |
| tokio4 | c16_p99_us | us | 158.0 | 158.0 | 168.0 | 160.0 | info | info |
| tokio4 | c16_server_cpus | cpus | 1.68 | 1.69 | 2.22 | 1.72 | info | info |
| tokio4 | c1_client_cpus | cpus | 0.678 | 0.682 | 0.444 | 0.685 | info | info |
| tokio4 | c1_ops_per_s | ops/s | 22,002 | 22,190 | 14,341 | 22,412 | info | info |
| tokio4 | c1_p50_us | us | 42.00 | 41.00 | 65.00 | 41.00 | info | info |
| tokio4 | c1_p99_us | us | 56.00 | 54.00 | 88.00 | 52.00 | info | info |
| tokio4 | c1_server_cpus | cpus | 0.297 | 0.296 | 0.461 | 0.301 | info | info |
| tokio4 | c48_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio4 | c48_ops_per_s | ops/s | 130,400 | 130,588 | 127,240 | 129,316 | vs_redis: 0.97x Redis <= 1.03x<br>rel: >= 116,546 (10% under 129,496, recorded 129,316 scaled by host speed 1.00x (host)) | pass<br>pass |
| tokio4 | c48_p50_us | us | 364.0 | 363.0 | 370.0 | 366.0 | info | info |
| tokio4 | c48_p99_us | us | 398.0 | 396.0 | 435.0 | 403.0 | info | info |
| tokio4 | c48_server_cpus | cpus | 1.85 | 1.85 | 2.34 | 1.89 | info | info |
| tokio4 | c4_client_cpus | cpus | 2.79 | 2.79 | 2.14 | 2.78 | info | info |
| tokio4 | c4_ops_per_s | ops/s | 61,056 | 61,199 | 47,706 | 61,406 | info | info |
| tokio4 | c4_p50_us | us | 58.00 | 59.00 | 79.00 | 58.00 | info | info |
| tokio4 | c4_p99_us | us | 88.00 | 88.00 | 100.0 | 88.00 | info | info |
| tokio4 | c4_server_cpus | cpus | 1.09 | 1.1 | 1.4 | 1.1 | info | info |
| tokio4 | c500_client_cpus | cpus | 4.01 | 4.01 | 4.01 | 4.01 | info | info |
| tokio4 | c500_ops_per_s | ops/s | 139,688 | 140,721 | 140,126 | 139,375 | vs_redis: 1.00x Redis <= 1.08x<br>rel: >= 125,612 (10% under 139,568, recorded 139,375 scaled by host speed 1.00x (host)) | pass<br>pass |
| tokio4 | c500_p50_us | us | 3,563 | 3,569 | 3,575 | 3,596 | info | info |
| tokio4 | c500_p99_us | us | 4,029 | 4,039 | 4,072 | 4,062 | info | info |
| tokio4 | c500_server_cpus | cpus | 2.03 | 2.02 | 2.37 | 2.05 | info | info |
| tokio8 | c16_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio8 | c16_ops_per_s | ops/s | 118,512 | 119,055 | 113,205 | 116,854 | info | info |
| tokio8 | c16_p50_us | us | 130.0 | 129.0 | 137.0 | 131.0 | info | info |
| tokio8 | c16_p99_us | us | 157.0 | 156.0 | 168.0 | 161.0 | info | info |
| tokio8 | c16_server_cpus | cpus | 1.7 | 1.7 | 2.22 | 1.71 | info | info |
| tokio8 | c1_client_cpus | cpus | 0.681 | 0.677 | 0.445 | 0.687 | info | info |
| tokio8 | c1_ops_per_s | ops/s | 22,265 | 22,290 | 14,429 | 22,245 | info | info |
| tokio8 | c1_p50_us | us | 41.00 | 41.00 | 64.00 | 41.00 | info | info |
| tokio8 | c1_p99_us | us | 56.00 | 55.00 | 88.00 | 57.00 | info | info |
| tokio8 | c1_server_cpus | cpus | 0.297 | 0.301 | 0.456 | 0.301 | info | info |
| tokio8 | c48_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio8 | c48_ops_per_s | ops/s | 130,932 | 131,275 | 126,275 | 129,704 | vs_redis: 0.96x Redis <= 1.03x<br>rel: >= 116,895 (10% under 129,884, recorded 129,704 scaled by host speed 1.00x (host)) | pass<br>pass |
| tokio8 | c48_p50_us | us | 362.0 | 361.0 | 373.0 | 365.0 | info | info |
| tokio8 | c48_p99_us | us | 396.0 | 396.0 | 437.0 | 401.0 | info | info |
| tokio8 | c48_server_cpus | cpus | 1.89 | 1.9 | 2.34 | 1.91 | info | info |
| tokio8 | c4_client_cpus | cpus | 2.79 | 2.78 | 2.12 | 2.79 | info | info |
| tokio8 | c4_ops_per_s | ops/s | 61,494 | 61,525 | 47,496 | 61,039 | info | info |
| tokio8 | c4_p50_us | us | 58.00 | 58.00 | 79.00 | 59.00 | info | info |
| tokio8 | c4_p99_us | us | 87.00 | 87.00 | 102.0 | 89.00 | info | info |
| tokio8 | c4_server_cpus | cpus | 1.1 | 1.11 | 1.4 | 1.1 | info | info |
| tokio8 | c500_client_cpus | cpus | 4.01 | 4.01 | 4.01 | 4.01 | info | info |
| tokio8 | c500_ops_per_s | ops/s | 140,938 | 141,551 | 138,076 | 139,694 | vs_redis: 0.98x Redis <= 1.08x<br>rel: >= 125,899 (10% under 139,888, recorded 139,694 scaled by host speed 1.00x (host)) | pass<br>pass |
| tokio8 | c500_p50_us | us | 3,549 | 3,541 | 3,627 | 3,564 | info | info |
| tokio8 | c500_p99_us | us | 3,983 | 3,985 | 4,121 | 3,988 | info | info |
| tokio8 | c500_server_cpus | cpus | 1.81 | 1.8 | 2.34 | 1.76 | info | info |
| uring4 | c16_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| uring4 | c16_ops_per_s | ops/s | 111,634 | 114,162 | 113,388 | 110,606 | info | info |
| uring4 | c16_p50_us | us | 138.0 | 135.0 | 136.0 | 140.0 | info | info |
| uring4 | c16_p99_us | us | 164.0 | 161.0 | 168.0 | 166.0 | info | info |
| uring4 | c16_server_cpus | cpus | 1.53 | 1.51 | 2.21 | 1.5 | info | info |
| uring4 | c1_client_cpus | cpus | 0.656 | 0.66 | 0.432 | 0.655 | info | info |
| uring4 | c1_ops_per_s | ops/s | 21,300 | 21,521 | 13,832 | 20,221 | info | info |
| uring4 | c1_p50_us | us | 43.00 | 43.00 | 67.00 | 46.00 | info | info |
| uring4 | c1_p99_us | us | 57.00 | 57.00 | 92.00 | 62.00 | info | info |
| uring4 | c1_server_cpus | cpus | 0.347 | 0.346 | 0.488 | 0.356 | info | info |
| uring4 | c48_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| uring4 | c48_ops_per_s | ops/s | 122,482 | 125,458 | 126,738 | 120,845 | vs_redis: 1.01x Redis <= 1.03x<br>vs_v1_2_2: 0.98x v1.2.2 <= 0.99x<br>rel: >= 113,747 (10% under 126,385, recorded 120,845 scaled by host speed 1.05x (group)) | pass<br>pass<br>pass |
| uring4 | c48_p50_us | us | 387.0 | 378.0 | 371.0 | 393.0 | info | info |
| uring4 | c48_p99_us | us | 426.0 | 417.0 | 437.0 | 433.0 | info | info |
| uring4 | c48_server_cpus | cpus | 1.73 | 1.69 | 2.34 | 1.71 | info | info |
| uring4 | c4_client_cpus | cpus | 2.85 | 2.92 | 2.13 | 2.86 | info | info |
| uring4 | c4_ops_per_s | ops/s | 59,772 | 61,548 | 47,312 | 57,595 | info | info |
| uring4 | c4_p50_us | us | 61.00 | 59.00 | 79.00 | 64.00 | info | info |
| uring4 | c4_p99_us | us | 82.00 | 79.00 | 102.0 | 83.00 | info | info |
| uring4 | c4_server_cpus | cpus | 0.972 | 1.01 | 1.4 | 1.07 | info | info |
| uring4 | c500_client_cpus | cpus | 4.01 | 4.01 | 4.01 | 4.02 | info | info |
| uring4 | c500_ops_per_s | ops/s | 132,188 | 135,781 | 139,375 | 124,811 | vs_redis: 1.03x Redis <= 1.08x<br>rel: >= 117,480 (10% under 130,534, recorded 124,811 scaled by host speed 1.05x (group)) | pass<br>pass |
| uring4 | c500_p50_us | us | 3,781 | 3,680 | 3,591 | 3,995 | info | info |
| uring4 | c500_p99_us | us | 4,278 | 4,170 | 4,087 | 4,483 | info | info |
| uring4 | c500_server_cpus | cpus | 1.93 | 1.88 | 2.34 | 1.94 | info | info |

## 50-keys-wildcard

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| uring4 | get_max_scan_ms | ms | 1000.0 | 6.56 | 190.1 | 6.08 | vs_v1_2_2: 0.01x v1.2.2 <= 0.25x<br>vs_redis: 0.03x Redis <= 0.25x | pass<br>pass |
| uring4 | get_ops_noscan | ops/s | 149,261 | 154,566 | 159,261 | 179,084 | info | info |
| uring4 | get_ops_scan | ops/s | 150,128 | 155,624 | 50,693 | 182,457 | rel: >= 147,658 (10% under 164,065, recorded 182,457 scaled by host speed 0.90x (anchor)) | pass |
| uring4 | get_p999_noscan_ms | ms | 3.56 | 3.46 | 3.42 | 3.12 | info | info |
| uring4 | get_p999_scan_ms | ms | 313.8 | 3.92 | 179.4 | 3.58 | vs_v1_2_2: 0.01x v1.2.2 <= 0.25x<br>vs_redis: 0.02x Redis <= 0.25x | pass<br>pass |
| uring4 | get_p99_scan_ms | ms | 2.49 | 3.37 | 173.5 | 2.97 | info | info |
| uring4 | keys_ms | ms | 191.3 | 19.57 | 171.1 | 17.64 | vs_v1_2_2: 0.10x v1.2.2 <= 0.2x<br>vs_redis: 0.11x Redis <= 0.2x | pass<br>pass |
| uring4 | keys_scan_ms | ms | 312.8 | 27.69 | 171.2 | 26.25 | info | info |

## 51-filtered-flat-knn

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| flat1536 | big_c64_lookups_per_s | q/s | 444.4 | 865.8 | 460.8 | 844.1 | vs_v1_2_2: 0.51x v1.2.2 <= 0.8x<br>vs_redis: 0.53x Redis <= 0.87x<br>rel: >= 786.0 (10% under 873.4, recorded 844.1 scaled by host speed 1.03x (group)) | pass<br>pass<br>pass |
| flat1536 | big_c64_p99_ms | ms | 156.2 | 85.90 | 244.8 | 89.77 | info | info |
| flat1536 | big_c8_lookups_per_s | q/s | 441.9 | 852.3 | 440.6 | 834.2 | vs_v1_2_2: 0.52x v1.2.2 <= 0.8x<br>vs_redis: 0.52x Redis <= 0.87x<br>rel: >= 776.8 (10% under 863.1, recorded 834.2 scaled by host speed 1.03x (group)) | pass<br>pass<br>pass |
| flat1536 | big_c8_p99_ms | ms | 27.68 | 15.47 | 31.31 | 15.39 | info | info |
| flat1536 | load_docs_per_s | docs/s | 47,055 | 50,664 | 34,919 | 47,266 | info | info |
| flat1536 | none_c8_lookups_per_s | q/s | 49.20 | 85.20 | 46.90 | 83.20 | info | info |
| flat1536 | none_c8_p99_ms | ms | 247.4 | 146.5 | 224.0 | 149.6 | info | info |
| flat1536 | small_c64_lookups_per_s | q/s | 23,853 | 32,088 | 13,730 | 29,616 | info | info |
| flat1536 | small_c64_p99_ms | ms | 3.2 | 2.48 | 8.15 | 2.69 | info | info |
| flat1536 | small_c8_lookups_per_s | q/s | 20,143 | 25,600 | 10,768 | 24,517 | info | info |
| flat1536 | small_c8_p99_ms | ms | 0.659 | 0.527 | 3.33 | 0.546 | info | info |
| flat1536 | used_memory_per_doc | B | 12,992 | 12,854 | 14,780 | 12,892 | rel: <= 13,537 (5% over 12,892) | pass |
| flat1536 | wrong_top5 | queries | 0 | 0 | 0 | 0 | bound: <= 0 | pass |

## 54-yii2-mutex

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| uring4 | eval_p50_us | us | 245.0 | 130.0 | 173.0 | 125.0 | vs_redis: 0.75x Redis <= 0.9x | pass |
| uring4 | eval_p99_us | us | 685.0 | 179.0 | 293.0 | 172.0 | vs_redis: 0.61x Redis <= 1.1x | pass |
| uring4 | ops_per_s | ops/s | 130,966 | 248,828 | 182,672 | 258,952 | vs_redis: 0.73x Redis <= 0.833333x<br>vs_v1_2_2: 0.53x v1.2.2 <= 0.625x<br>rel: >= 232,106 (10% under 257,895, recorded 258,952 scaled by host speed 1.00x (group)) | pass<br>pass<br>pass |
| uring4 | server_cpus | cpus | 3.35 | 4 | 2.83 | 4 | info | info |
| uring4 | set_p50_us | us | 181.0 | 125.0 | 170.0 | 119.0 | info | info |
| uring4 | set_p99_us | us | 728.0 | 172.0 | 289.0 | 164.0 | info | info |

## 56-burst-between-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | burst_cpu_us | us | 285.0 | 231.6 | 312.9 | 253.3 | info | info |
| tokio | burst_reads | reads | 13.00 | 2 | 3 | 2 | rel: <= 2.25 (0% over 2, +0.25)<br>vs_v1_2_2: 0.15x v1.2.2 <= 1.1x | pass<br>pass |
| tokio | slow_cpu_us | us | 106.1 | 105.7 | 88.81 | 120.4 | info | info |
| uring | burst_cpu_us | us | 249.4 | 287.8 | 314.7 | 252.5 | info | info |
| uring | burst_reads | reads | 2 | 2 | 3 | 2 | rel: <= 2.25 (0% over 2, +0.25)<br>vs_v1_2_2: 1.00x v1.2.2 <= 1.1x | pass<br>pass |
| uring | slow_cpu_us | us | 107.4 | 135.9 | 92.95 | 127.6 | info | info |

## 63-scripts-one-key

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| uring2 | hot_eval_ops | calls/s | 141,448 | 180,510 | 107,095 | 181,998 | vs_redis: 0.59x Redis <= 0.769231x<br>vs_v1_2_2: 0.78x v1.2.2 <= 1x<br>rel: >= 159,271 (10% under 176,968, recorded 181,998 scaled by host speed 0.97x (group)) | pass<br>pass<br>pass |
| uring2 | hot_eval_p50_us | us | 223.0 | 169.0 | 297.0 | 167.0 | info | info |
| uring2 | hot_eval_p99_us | us | 301.0 | 266.0 | 412.0 | 276.0 | info | info |
| uring2 | hot_evalsha_ops | calls/s | 142,064 | 184,396 | 109,815 | 185,143 | vs_redis: 0.60x Redis <= 0.769231x<br>vs_v1_2_2: 0.77x v1.2.2 <= 1x<br>rel: >= 162,023 (10% under 180,026, recorded 185,143 scaled by host speed 0.97x (group)) | pass<br>pass<br>pass |
| uring2 | hot_evalsha_p50_us | us | 222.0 | 167.0 | 289.0 | 165.0 | info | info |
| uring2 | hot_evalsha_p99_us | us | 299.0 | 258.0 | 409.0 | 266.0 | info | info |
| uring2 | keys_ops | calls/s | 142,904 | 173,454 | 105,756 | 173,283 | vs_redis: 0.61x Redis <= 0.714286x<br>rel: >= 151,644 (10% under 168,493, recorded 173,283 scaled by host speed 0.97x (group)) | pass<br>pass |
| uring2 | keys_p50_us | us | 218.0 | 183.0 | 300.0 | 182.0 | info | info |
| uring2 | keys_p99_us | us | 298.0 | 224.0 | 428.0 | 235.0 | info | info |
| uring2 | tags_ops | calls/s | 163,505 | 175,724 | 107,728 | 174,864 | vs_redis: 0.61x Redis <= 0.714286x<br>rel: >= 153,028 (10% under 170,031, recorded 174,864 scaled by host speed 0.97x (group)) | pass<br>pass |
| uring2 | tags_p50_us | us | 191.0 | 180.0 | 295.0 | 180.0 | info | info |
| uring2 | tags_p99_us | us | 237.0 | 227.0 | 414.0 | 233.0 | info | info |
| uring4 | hot_eval_ops | calls/s | 163,744 | 181,375 | 181,521 | 183,156 | vs_redis: 1.00x Redis <= 1.25x<br>vs_v1_2_2: 0.90x v1.2.2 <= 1x<br>rel: >= 167,215 (10% under 185,795, recorded 183,156 scaled by host speed 1.01x (group)) | pass<br>pass<br>pass |
| uring4 | hot_eval_p50_us | us | 192.0 | 138.0 | 172.0 | 136.0 | info | info |
| uring4 | hot_eval_p99_us | us | 310.0 | 392.0 | 291.0 | 391.0 | info | info |
| uring4 | hot_evalsha_ops | calls/s | 167,697 | 187,867 | 189,794 | 190,872 | vs_redis: 1.01x Redis <= 1.25x<br>vs_v1_2_2: 0.89x v1.2.2 <= 1x<br>rel: >= 174,260 (10% under 193,622, recorded 190,872 scaled by host speed 1.01x (group)) | pass<br>pass<br>pass |
| uring4 | hot_evalsha_p50_us | us | 185.0 | 133.0 | 164.0 | 131.0 | info | info |
| uring4 | hot_evalsha_p99_us | us | 316.0 | 414.0 | 283.0 | 425.0 | info | info |
| uring4 | keys_ops | calls/s | 151,097 | 227,357 | 182,855 | 227,772 | vs_redis: 0.80x Redis <= 0.909091x<br>rel: >= 207,948 (10% under 231,053, recorded 227,772 scaled by host speed 1.01x (group)) | pass<br>pass |
| uring4 | keys_p50_us | us | 208.0 | 138.0 | 171.0 | 137.0 | info | info |
| uring4 | keys_p99_us | us | 282.0 | 188.0 | 289.0 | 190.0 | info | info |
| uring4 | tags_ops | calls/s | 215,165 | 229,093 | 182,070 | 229,591 | vs_redis: 0.79x Redis <= 0.909091x<br>rel: >= 209,609 (10% under 232,899, recorded 229,591 scaled by host speed 1.01x (group)) | pass<br>pass |
| uring4 | tags_p50_us | us | 146.0 | 137.0 | 172.0 | 136.0 | info | info |
| uring4 | tags_p99_us | us | 196.0 | 190.0 | 288.0 | 188.0 | info | info |

## 64-ft-and-small-large

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| gorse-1m | hidden_subset_sort_hits | docs | 210.0 | 210.0 | 210.0 | 210.0 | bound: == 210.0 | pass |
| gorse-1m | hidden_subset_sort_p50_ms | ms | 7.79 | 4.79 | 4.89 | 4.81 | rel: <= 5.85 (30% over 4.5, +0.05, recorded 4.81 scaled by host speed 1.07x (group))<br>vs_redis: 0.98x Redis <= 1.5x | pass<br>pass |
| gorse-1m | hidden_subset_sort_server_us | us | 3,998 | 1,072 | 1,261 | 1,409 | rel: <= 1,716 (30% over 1,320, +10, recorded 1,409 scaled by host speed 1.07x (group))<br>vs_redis: 0.85x Redis <= 1.15x<br>vs_v1_2_2: 0.27x v1.2.2 <= 0.36x | pass<br>pass<br>pass |
| gorse-1m | i2i_absent_subset_hits | docs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| gorse-1m | i2i_absent_subset_p50_ms | ms | 1.98 | 0.064 | 0.104 | 0.067 | rel: <= 0.113 (30% over 0.0628, +0.05, recorded 0.067 scaled by host speed 1.07x (group))<br>vs_redis: 0.61x Redis <= 1.5x | pass<br>pass |
| gorse-1m | i2i_absent_subset_server_us | us | 1,889 | 5.37 | 33.45 | 5.3 | rel: <= 14.96 (30% over 4.96, +10, recorded 5.3 scaled by host speed 1.07x (group))<br>vs_redis: 0.16x Redis <= 0.6x<br>vs_v1_2_2: 0.00x v1.2.2 <= 0.02x | pass<br>pass<br>pass |
| gorse-1m | i2i_disjoint_category_hits | docs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| gorse-1m | i2i_disjoint_category_p50_ms | ms | 2.04 | 0.0719 | 0.11 | 0.075 | rel: <= 0.12 (30% over 0.0703, +0.05, recorded 0.075 scaled by host speed 1.07x (group))<br>vs_redis: 0.65x Redis <= 1.5x | pass<br>pass |
| gorse-1m | i2i_disjoint_category_server_us | us | 1,952 | 10.99 | 35.49 | 12.63 | rel: <= 21.83 (30% over 11.83, +10, recorded 12.63 scaled by host speed 1.07x (group))<br>vs_redis: 0.31x Redis <= 0.6x<br>vs_v1_2_2: 0.01x v1.2.2 <= 0.02x | pass<br>pass<br>pass |
| gorse-1m | i2i_disjoint_subset_hits | docs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| gorse-1m | i2i_disjoint_subset_p50_ms | ms | 2.01 | 0.0695 | 0.107 | 0.0707 | rel: <= 0.116 (30% over 0.0662, +0.05, recorded 0.0707 scaled by host speed 1.07x (group))<br>vs_redis: 0.65x Redis <= 1.5x | pass<br>pass |
| gorse-1m | i2i_disjoint_subset_server_us | us | 1,931 | 10.64 | 35.05 | 10.35 | rel: <= 19.70 (30% over 9.7, +10, recorded 10.35 scaled by host speed 1.07x (group))<br>vs_redis: 0.30x Redis <= 0.6x<br>vs_v1_2_2: 0.01x v1.2.2 <= 0.02x | pass<br>pass<br>pass |
| gorse-1m | index_bytes_per_doc | B | 423.0 | 370.6 | 299.6 | 370.6 | info | info |
| gorse-1m | load_docs_per_s | docs/s | 41,838 | 43,157 | 36,772 | 42,849 | info | info |
| gorse-1m | rec_hidden_nosort_hits | docs | 155.0 | 155.0 | 155.0 | 155.0 | bound: == 155.0 | pass |
| gorse-1m | rec_hidden_nosort_p50_ms | ms | 4.73 | 2.31 | 2.32 | 2.34 | rel: <= 2.86 (30% over 2.2, +0.05, recorded 2.34 scaled by host speed 1.07x (group))<br>vs_redis: 1.00x Redis <= 1.5x | pass<br>pass |
| gorse-1m | rec_hidden_nosort_server_us | us | 2,869 | 483.6 | 510.2 | 625.0 | rel: <= 761.1 (30% over 585.5, +10, recorded 625.0 scaled by host speed 1.07x (group))<br>vs_redis: 0.95x Redis <= 1.3x<br>vs_v1_2_2: 0.17x v1.2.2 <= 0.27x | pass<br>pass<br>pass |
| gorse-1m | rec_hidden_sort_hits | docs | 130.0 | 130.0 | 130.0 | 130.0 | bound: == 130.0 | pass |
| gorse-1m | rec_hidden_sort_p50_ms | ms | 4.85 | 2.44 | 2.61 | 2.5 | rel: <= 3.04 (30% over 2.34, +0.05, recorded 2.5 scaled by host speed 1.07x (group))<br>vs_redis: 0.94x Redis <= 1.5x | pass<br>pass |
| gorse-1m | rec_hidden_sort_server_us | us | 2,929 | 526.4 | 616.4 | 682.0 | rel: <= 830.5 (30% over 638.8, +10, recorded 682.0 scaled by host speed 1.07x (group))<br>vs_redis: 0.85x Redis <= 1.3x<br>vs_v1_2_2: 0.18x v1.2.2 <= 0.27x | pass<br>pass<br>pass |
| gorse-1m | rec_sort_hits | docs | 155.0 | 155.0 | 155.0 | 155.0 | bound: == 155.0 | pass |
| gorse-1m | rec_sort_p50_ms | ms | 2.85 | 2.46 | 2.54 | 2.5 | rel: <= 3.05 (30% over 2.34, +0.05, recorded 2.5 scaled by host speed 1.07x (group))<br>vs_redis: 0.97x Redis <= 1.5x | pass<br>pass |
| gorse-1m | rec_sort_server_us | us | 902.2 | 525.2 | 583.3 | 680.2 | rel: <= 828.3 (30% over 637.2, +10, recorded 680.2 scaled by host speed 1.07x (group))<br>vs_redis: 0.90x Redis <= 1.25x | pass<br>pass |
| gorse-1m | subset_hidden_sort_hits | docs | 212.0 | 212.0 | 212.0 | 212.0 | bound: == 212.0 | pass |
| gorse-1m | subset_hidden_sort_p50_ms | ms | 7.85 | 4.96 | 5.05 | 4.91 | rel: <= 5.98 (30% over 4.6, +0.05, recorded 4.91 scaled by host speed 1.07x (group))<br>vs_redis: 0.98x Redis <= 1.5x | pass<br>pass |
| gorse-1m | subset_hidden_sort_server_us | us | 3,958 | 1,089 | 1,265 | 1,413 | rel: <= 1,721 (30% over 1,324, +10, recorded 1,413 scaled by host speed 1.07x (group))<br>vs_redis: 0.86x Redis <= 1.15x<br>vs_v1_2_2: 0.28x v1.2.2 <= 0.36x | pass<br>pass<br>pass |
| gorse-1m | subset_sort_hits | docs | 320.0 | 320.0 | 320.0 | 320.0 | bound: == 320.0 | pass |
| gorse-1m | subset_sort_p50_ms | ms | 5.45 | 4.81 | 4.98 | 4.83 | rel: <= 5.88 (30% over 4.52, +0.05, recorded 4.83 scaled by host speed 1.07x (group))<br>vs_redis: 0.97x Redis <= 1.5x | pass<br>pass |
| gorse-1m | subset_sort_server_us | us | 1,712 | 1,052 | 1,239 | 1,390 | rel: <= 1,693 (30% over 1,302, +10, recorded 1,390 scaled by host speed 1.07x (group))<br>vs_redis: 0.85x Redis <= 1.25x | pass<br>pass |
| gorse-1m | u2u_match_hits | docs | 148.0 | 148.0 | 148.0 | 148.0 | bound: == 148.0 | pass |
| gorse-1m | u2u_match_p50_ms | ms | 4.98 | 2.45 | 2.47 | 2.43 | rel: <= 2.96 (30% over 2.28, +0.05, recorded 2.43 scaled by host speed 1.07x (group))<br>vs_redis: 0.99x Redis <= 1.5x | pass<br>pass |
| gorse-1m | u2u_match_server_us | us | 3,055 | 528.1 | 553.0 | 682.5 | rel: <= 831.2 (30% over 639.4, +10, recorded 682.5 scaled by host speed 1.07x (group))<br>vs_redis: 0.95x Redis <= 1.3x<br>vs_v1_2_2: 0.17x v1.2.2 <= 0.27x | pass<br>pass<br>pass |

## Not run this time

`01-scan-match/default/dbsize`, `01-scan-match/default/hscan_match_c1000_calls`, `01-scan-match/default/hscan_match_c1000_distinct`, `01-scan-match/default/hscan_match_c1000_ms`, `01-scan-match/default/keys_schedule_ms`, `01-scan-match/default/keys_schedule_returned`, `01-scan-match/default/scan_all_c1000_calls`, `01-scan-match/default/scan_all_c1000_distinct`, `01-scan-match/default/scan_all_c1000_ms`, `01-scan-match/default/scan_infix_c1000_calls`, `01-scan-match/default/scan_infix_c1000_distinct`, `01-scan-match/default/scan_infix_c1000_ms`, `01-scan-match/default/scan_match_c10000_calls`, `01-scan-match/default/scan_match_c10000_distinct`, `01-scan-match/default/scan_match_c10000_ms`, `01-scan-match/default/scan_match_c1000_calls`, `01-scan-match/default/scan_match_c1000_distinct`, `01-scan-match/default/scan_match_c1000_ms`, `01-scan-match/default/sscan_match_c1000_calls`, `01-scan-match/default/sscan_match_c1000_distinct`, `01-scan-match/default/sscan_match_c1000_ms`, `01-scan-match/default/zscan_match_c1000_calls`, `01-scan-match/default/zscan_match_c1000_distinct`, `01-scan-match/default/zscan_match_c1000_ms`, `02-growth-ping/ex17m/dbsize`, `02-growth-ping/ex17m/load_s`, `02-growth-ping/ex17m/ping_max_ms`, `02-growth-ping/ex17m/ping_p99_ms`, `02-growth-ping/ex17m/pings`, `02-growth-ping/ex17m/pings_over_10ms`, `02-growth-ping/ex17m/rss_loaded_mib`, `02-growth-ping/ex17m/used_memory_mib`, `02-growth-ping/tokio/dbsize`, `02-growth-ping/tokio/load_s`, `02-growth-ping/tokio/ping_max_ms`, `02-growth-ping/tokio/ping_p99_ms`, `02-growth-ping/tokio/pings`, `02-growth-ping/tokio/pings_over_10ms`, `02-growth-ping/tokio/rss_loaded_mib`, `02-growth-ping/tokio/used_memory_mib`, `02-growth-ping/uring1/dbsize`, `02-growth-ping/uring1/load_s`, `02-growth-ping/uring1/ping_max_ms`, `02-growth-ping/uring1/ping_p99_ms`, `02-growth-ping/uring1/pings`, `02-growth-ping/uring1/pings_over_10ms`, `02-growth-ping/uring1/rss_loaded_mib`, `02-growth-ping/uring1/used_memory_mib`, `03-give-back/churn/delete_ms`, `03-give-back/churn/rss_after_15s_mib`, `03-give-back/churn/rss_after_1_5s_mib`, `03-give-back/churn/rss_after_5s_mib`, `03-give-back/churn/rss_loaded_mib`, `03-give-back/churn/rss_start_mib`, `03-give-back/churn/used_after_mib`, `03-give-back/churn/used_loaded_mib`, `03-give-back/hashdel/delete_ms`, `03-give-back/hashdel/rss_after_15s_mib`, `03-give-back/hashdel/rss_after_1_5s_mib`, `03-give-back/hashdel/rss_after_5s_mib`, `03-give-back/hashdel/rss_loaded_mib`, `03-give-back/hashdel/rss_start_mib`, `03-give-back/hashdel/used_after_mib`, `03-give-back/hashdel/used_loaded_mib`, `03-give-back/hdel/delete_ms`, `03-give-back/hdel/rss_after_15s_mib`, `03-give-back/hdel/rss_after_1_5s_mib`, `03-give-back/hdel/rss_after_5s_mib`, `03-give-back/hdel/rss_loaded_mib`, `03-give-back/hdel/rss_start_mib`, `03-give-back/hdel/used_after_mib`, `03-give-back/hdel/used_loaded_mib`, `05-stream-memory/one1m/one_field_bytes_per_entry`, `05-stream-memory/one1m/one_field_load_s`, `05-stream-memory/one1m/one_field_rss_mib`, `05-stream-memory/one1m/one_field_used_mib`, `05-stream-memory/shapes/shared5_bytes_per_entry`, `05-stream-memory/shapes/shared5_load_s`, `05-stream-memory/shapes/unique5_bytes_per_entry`, `05-stream-memory/shapes/unique5_load_s`, `05-stream-memory/shapes/val200_bytes_per_entry`, `05-stream-memory/shapes/val200_load_s`, `05-stream-memory/shapes/xadd5_rps`, `05-stream-memory/shapes/xrange5_count10_rps`, `05-stream-memory/shapes/xrange_one_id_rps`, `06-stream-consumers/pel/pending_bytes_per_entry`, `06-stream-consumers/pel/xadd_other_stream_max_ms`, `06-stream-consumers/pel/xadd_other_stream_rps`, `06-stream-consumers/pel/xadd_polled_stream_max_ms`, `06-stream-consumers/pel/xadd_polled_stream_rps`, `06-stream-consumers/pel/xinfo_consumers_ms`, `06-stream-consumers/pel/xinfo_polls`, `06-stream-consumers/pel/xpending_c50_ms`, `06-stream-consumers/pel/xpending_summary_ms`, `06-stream-consumers/pel/xreadgroup_c50_history_ms`, `07-save-ping/tokio1/ping_during_save_max_ms`, `07-save-ping/tokio1/ping_during_save_ms`, `07-save-ping/tokio1/save_ms`, `08-ft-info/ftinfo/ft_info_polls_per_s`, `08-ft-info/ftinfo/ft_info_text_ms`, `08-ft-info/ftinfo/ft_info_vec_ms`, `08-ft-info/ftinfo/hset_vec_doc_rps`, `08-ft-info/ftinfo/populate_s`, `08-ft-info/ftinfo/set_rps_beside_ft_info`, `08-ft-info/ftinfo/vec_doc_bytes`, `09-vector-sets/bin_768_50k/bytes_per_vector`, `09-vector-sets/bin_768_50k/recall_at_10`, `09-vector-sets/bin_768_50k/vadd_per_s`, `09-vector-sets/bin_768_50k/vsim_qps`, `09-vector-sets/f32_768_10k/recall_at_10`, `09-vector-sets/f32_768_10k/vadd_per_s`, `09-vector-sets/f32_768_10k/vsim_p50_ms`, `09-vector-sets/f32_768_10k/vsim_qps`, `09-vector-sets/q8_768_10k/recall_at_10`, `09-vector-sets/q8_768_10k/vadd_per_s`, `09-vector-sets/q8_768_10k/vsim_p50_ms`, `09-vector-sets/q8_768_10k/vsim_qps`, `09-vector-sets/q8_768_50k/bytes_per_vector`, `09-vector-sets/q8_768_50k/recall_at_10`, `09-vector-sets/q8_768_50k/vadd_per_s`, `09-vector-sets/q8_768_50k/vsim_qps`, `10-redisvl/redisvl/checks_failed`, `10-redisvl/redisvl/checks_passed`, `10-redisvl/redisvl/lua_commands_sent`, `11-migrate-conns/migrate/keys_left_on_source`, `11-migrate-conns/migrate/keys_on_target`, `11-migrate-conns/migrate/migrate_ms`, `11-migrate-conns/migrate/target_connections`, `12-search-fanout/cluster3/peer_connections_max`, `12-search-fanout/cluster3/peer_kept_clients_max`, `12-search-fanout/cluster3/searches_per_s`, `12-search-fanout/cluster3/searches_wrong_count`, `13-cluster-reshard/reshard1000/cluster_check_failed`, `13-cluster-reshard/reshard1000/keys_after`, `13-cluster-reshard/reshard1000/keys_moved`, `13-cluster-reshard/reshard1000/load_s`, `13-cluster-reshard/reshard1000/reshard_s`, `14-sinter-big-small/default/1m_big_card`, `14-sinter-big-small/default/1m_sdiff_small_big_ms`, `14-sinter-big-small/default/1m_sdiff_small_big_reply`, `14-sinter-big-small/default/1m_sdiffstore_big_small_ms`, `14-sinter-big-small/default/1m_sdiffstore_big_small_reply`, `14-sinter-big-small/default/1m_sinter_big_small_ms`, `14-sinter-big-small/default/1m_sinter_big_small_reply`, `14-sinter-big-small/default/1m_sinter_small_big_ms`, `14-sinter-big-small/default/1m_sinter_small_big_reply`, `14-sinter-big-small/default/1m_sintercard_limit_ms`, `14-sinter-big-small/default/1m_sintercard_limit_reply`, `14-sinter-big-small/default/1m_sintercard_ms`, `14-sinter-big-small/default/1m_sintercard_reply`, `14-sinter-big-small/default/1m_sinterstore_ms`, `14-sinter-big-small/default/1m_sinterstore_reply`, `14-sinter-big-small/default/5m_big_card`, `14-sinter-big-small/default/5m_sdiff_small_big_ms`, `14-sinter-big-small/default/5m_sdiff_small_big_reply`, `14-sinter-big-small/default/5m_sdiffstore_big_small_ms`, `14-sinter-big-small/default/5m_sdiffstore_big_small_reply`, `14-sinter-big-small/default/5m_sinter_big_small_ms`, `14-sinter-big-small/default/5m_sinter_big_small_reply`, `14-sinter-big-small/default/5m_sinter_small_big_ms`, `14-sinter-big-small/default/5m_sinter_small_big_reply`, `14-sinter-big-small/default/5m_sintercard_limit_ms`, `14-sinter-big-small/default/5m_sintercard_limit_reply`, `14-sinter-big-small/default/5m_sintercard_ms`, `14-sinter-big-small/default/5m_sintercard_reply`, `14-sinter-big-small/default/5m_sinterstore_ms`, `14-sinter-big-small/default/5m_sinterstore_reply`, `14-sinter-big-small/n20m/20m_big_card`, `14-sinter-big-small/n20m/20m_sdiff_small_big_ms`, `14-sinter-big-small/n20m/20m_sdiff_small_big_reply`, `14-sinter-big-small/n20m/20m_sdiffstore_big_small_ms`, `14-sinter-big-small/n20m/20m_sdiffstore_big_small_reply`, `14-sinter-big-small/n20m/20m_sinter_big_small_ms`, `14-sinter-big-small/n20m/20m_sinter_big_small_reply`, `14-sinter-big-small/n20m/20m_sinter_small_big_ms`, `14-sinter-big-small/n20m/20m_sinter_small_big_reply`, `14-sinter-big-small/n20m/20m_sintercard_limit_ms`, `14-sinter-big-small/n20m/20m_sintercard_limit_reply`, `14-sinter-big-small/n20m/20m_sintercard_ms`, `14-sinter-big-small/n20m/20m_sintercard_reply`, `14-sinter-big-small/n20m/20m_sinterstore_ms`, `14-sinter-big-small/n20m/20m_sinterstore_reply`, `14-sinter-big-small/sunion/sunion_ms`, `14-sinter-big-small/sunion/sunion_reply`, `14-sinter-big-small/sunion/sunion_worst_sadd_ms`, `15-brpop-many-keys/c1000/blocked_after`, `15-brpop-many-keys/c1000/jobs_per_s`, `15-brpop-many-keys/c1000/lost`, `15-brpop-many-keys/c1000/ping_max_ms`, `15-brpop-many-keys/c1000/ping_p99_ms`, `15-brpop-many-keys/c1000x1/blocked_after`, `15-brpop-many-keys/c1000x1/jobs_per_s`, `15-brpop-many-keys/c1000x1/lost`, `15-brpop-many-keys/c1000x1/ping_max_ms`, `15-brpop-many-keys/c1000x1/ping_p99_ms`, `15-brpop-many-keys/c4000/blocked_after`, `15-brpop-many-keys/c4000/jobs_per_s`, `15-brpop-many-keys/c4000/lost`, `15-brpop-many-keys/c4000/ping_max_ms`, `15-brpop-many-keys/c4000/ping_p99_ms`, `16-random-sample/n100/bad_replies`, `16-random-sample/n100/hlen`, `16-random-sample/n100/hrandfield_10_us`, `16-random-sample/n100/hrandfield_10_wv_us`, `16-random-sample/n100/hrandfield_1_us`, `16-random-sample/n100/hrandfield_m10_us`, `16-random-sample/n100/hrandfield_m1_us`, `16-random-sample/n100/hrandfield_none_us`, `16-random-sample/n100/zcard`, `16-random-sample/n100/zrandmember_10_us`, `16-random-sample/n100/zrandmember_10_ws_us`, `16-random-sample/n100/zrandmember_1_us`, `16-random-sample/n100/zrandmember_m10_us`, `16-random-sample/n100/zrandmember_m1_us`, `16-random-sample/n100/zrandmember_none_us`, `16-random-sample/n10k/bad_replies`, `16-random-sample/n10k/hlen`, `16-random-sample/n10k/hrandfield_10_us`, `16-random-sample/n10k/hrandfield_10_wv_us`, `16-random-sample/n10k/hrandfield_1_us`, `16-random-sample/n10k/hrandfield_m10_us`, `16-random-sample/n10k/hrandfield_m1_us`, `16-random-sample/n10k/hrandfield_none_us`, `16-random-sample/n10k/zcard`, `16-random-sample/n10k/zrandmember_10_us`, `16-random-sample/n10k/zrandmember_10_ws_us`, `16-random-sample/n10k/zrandmember_1_us`, `16-random-sample/n10k/zrandmember_m10_us`, `16-random-sample/n10k/zrandmember_m1_us`, `16-random-sample/n10k/zrandmember_none_us`, `16-random-sample/n1m/bad_replies`, `16-random-sample/n1m/hlen`, `16-random-sample/n1m/hrandfield_10_us`, `16-random-sample/n1m/hrandfield_10_wv_us`, `16-random-sample/n1m/hrandfield_1_us`, `16-random-sample/n1m/hrandfield_m10_us`, `16-random-sample/n1m/hrandfield_m1_us`, `16-random-sample/n1m/hrandfield_none_us`, `16-random-sample/n1m/zcard`, `16-random-sample/n1m/zrandmember_10_us`, `16-random-sample/n1m/zrandmember_10_ws_us`, `16-random-sample/n1m/zrandmember_1_us`, `16-random-sample/n1m/zrandmember_m10_us`, `16-random-sample/n1m/zrandmember_m1_us`, `16-random-sample/n1m/zrandmember_none_us`, `17-set-memory/ints/bytes_per_member_10`, `17-set-memory/ints/bytes_per_member_100`, `17-set-memory/ints/bytes_per_member_1000`, `17-set-memory/ints/bytes_per_member_100000`, `17-set-memory/ints/bytes_per_member_1000000`, `17-set-memory/ints/bytes_per_member_3000000`, `17-set-memory/ints/bytes_per_member_3211264`, `17-set-memory/ints/bytes_per_member_3211265`, `17-set-memory/ints/encoding_10`, `17-set-memory/ints/encoding_100`, `17-set-memory/ints/encoding_1000`, `17-set-memory/ints/encoding_100000`, `17-set-memory/ints/encoding_1000000`, `17-set-memory/ints/encoding_3000000`, `17-set-memory/ints/encoding_3211264`, `17-set-memory/ints/encoding_3211265`, `17-set-memory/ints/load_1000000_s`, `17-set-memory/ints/load_100000_s`, `17-set-memory/ints/load_1000_s`, `17-set-memory/ints/load_100_s`, `17-set-memory/ints/load_10_s`, `17-set-memory/ints/load_3000000_s`, `17-set-memory/ints/load_3211264_s`, `17-set-memory/ints/load_3211265_s`, `17-set-memory/strings/bytes_per_member_10`, `17-set-memory/strings/bytes_per_member_100`, `17-set-memory/strings/bytes_per_member_1000`, `17-set-memory/strings/bytes_per_member_100000`, `17-set-memory/strings/bytes_per_member_1000000`, `17-set-memory/strings/bytes_per_member_3000000`, `17-set-memory/strings/bytes_per_member_3211264`, `17-set-memory/strings/bytes_per_member_3211265`, `17-set-memory/strings/encoding_10`, `17-set-memory/strings/encoding_100`, `17-set-memory/strings/encoding_1000`, `17-set-memory/strings/encoding_100000`, `17-set-memory/strings/encoding_1000000`, `17-set-memory/strings/encoding_3000000`, `17-set-memory/strings/encoding_3211264`, `17-set-memory/strings/encoding_3211265`, `17-set-memory/strings/load_1000000_s`, `17-set-memory/strings/load_100000_s`, `17-set-memory/strings/load_1000_s`, `17-set-memory/strings/load_100_s`, `17-set-memory/strings/load_10_s`, `17-set-memory/strings/load_3000000_s`, `17-set-memory/strings/load_3211264_s`, `17-set-memory/strings/load_3211265_s`, `21-list-memory/packed/bytes_per_element_10`, `21-list-memory/packed/bytes_per_element_100`, `21-list-memory/packed/bytes_per_element_1000`, `21-list-memory/packed/bytes_per_element_100000`, `21-list-memory/packed/encoding_10`, `21-list-memory/packed/encoding_100`, `21-list-memory/packed/encoding_1000`, `21-list-memory/packed/encoding_100000`, `21-list-memory/packed/load_100000_s`, `21-list-memory/packed/load_1000_s`, `21-list-memory/packed/load_100_s`, `21-list-memory/packed/load_10_s`, `21-list-memory/plain/bytes_per_element_10`, `21-list-memory/plain/bytes_per_element_100`, `21-list-memory/plain/bytes_per_element_1000`, `21-list-memory/plain/bytes_per_element_100000`, `21-list-memory/plain/encoding_10`, `21-list-memory/plain/encoding_100`, `21-list-memory/plain/encoding_1000`, `21-list-memory/plain/encoding_100000`, `21-list-memory/plain/load_100000_s`, `21-list-memory/plain/load_1000_s`, `21-list-memory/plain/load_100_s`, `21-list-memory/plain/load_10_s`, `21-list-memory/queue/bullmq_200000_bytes_per_element`, `21-list-memory/queue/memory_usage_bullmq_200000`, `21-list-memory/queue/memory_usage_rotated_200000`, `21-list-memory/queue/memory_usage_sawtooth_low_1000000`, `21-list-memory/queue/rotated_200000_bytes_per_element`, `21-list-memory/queue/sawtooth_low_1000000_bytes_per_element`, `21-list-memory/short/bytes_per_element_10`, `21-list-memory/short/bytes_per_element_100`, `21-list-memory/short/bytes_per_element_1000`, `21-list-memory/short/bytes_per_element_100000`, `21-list-memory/short/encoding_10`, `21-list-memory/short/encoding_100`, `21-list-memory/short/encoding_1000`, `21-list-memory/short/encoding_100000`, `21-list-memory/short/load_100000_s`, `21-list-memory/short/load_1000_s`, `21-list-memory/short/load_100_s`, `21-list-memory/short/load_10_s`, `22-scan-large-count/t4/dbsize`, `22-scan-large-count/t4/ping_max_ms`, `22-scan-large-count/t4/ping_p99_ms`, `22-scan-large-count/t4/scan_call_us`, `22-scan-large-count/t4/scan_calls`, `22-scan-large-count/t4/scan_returned`, `22-scan-large-count/t4/scan_server_us`, `23-pubsub-pattern-fanout/channel/delivered_per_s`, `23-pubsub-pattern-fanout/channel/delivery_p99_ms`, `23-pubsub-pattern-fanout/channel/lost`, `23-pubsub-pattern-fanout/channel/published_per_s`, `23-pubsub-pattern-fanout/pattern/delivered_per_s`, `23-pubsub-pattern-fanout/pattern/delivery_p99_ms`, `23-pubsub-pattern-fanout/pattern/lost`, `23-pubsub-pattern-fanout/pattern/published_per_s`, `24-snapshot-size/coll-default/keys`, `24-snapshot-size/coll-default/load_ms`, `24-snapshot-size/coll-default/save_ms`, `24-snapshot-size/coll-default/snapshot_mb`, `24-snapshot-size/coll-yes/keys`, `24-snapshot-size/coll-yes/load_ms`, `24-snapshot-size/coll-yes/save_ms`, `24-snapshot-size/coll-yes/snapshot_mb`, `24-snapshot-size/issue-default/keys`, `24-snapshot-size/issue-default/load_ms`, `24-snapshot-size/issue-default/save_ms`, `24-snapshot-size/issue-default/snapshot_mb`, `24-snapshot-size/issue-yes/keys`, `24-snapshot-size/issue-yes/load_ms`, `24-snapshot-size/issue-yes/save_ms`, `24-snapshot-size/issue-yes/snapshot_mb`, `25-centrifuge-scripts-publish/publish/publish_8x16_per_s`, `25-centrifuge-scripts-publish/publish/publish_p16_per_s`, `25-centrifuge-scripts-publish/scripts/add_calls_per_s`, `25-centrifuge-scripts-publish/scripts/history_calls_per_s`, `26-vector-sets-ann/glove100_100k/bytes_per_vector`, `26-vector-sets-ann/glove100_100k/ef`, `26-vector-sets-ann/glove100_100k/recall_at_10`, `26-vector-sets-ann/glove100_100k/rss_per_vector`, `26-vector-sets-ann/glove100_100k/vadd_per_s`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c1`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c100`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c16`, `26-vector-sets-ann/glove100_100k/vsim_qps_c1`, `26-vector-sets-ann/glove100_100k/vsim_qps_c100`, `26-vector-sets-ann/glove100_100k/vsim_qps_c16`, `26-vector-sets-ann/laion768_100k/bytes_per_vector`, `26-vector-sets-ann/laion768_100k/ef`, `26-vector-sets-ann/laion768_100k/recall_at_10`, `26-vector-sets-ann/laion768_100k/rss_per_vector`, `26-vector-sets-ann/laion768_100k/vadd_per_s`, `26-vector-sets-ann/laion768_100k/vsim_p99_ms_c1`, `26-vector-sets-ann/laion768_100k/vsim_p99_ms_c100`, `26-vector-sets-ann/laion768_100k/vsim_p99_ms_c16`, `26-vector-sets-ann/laion768_100k/vsim_qps_c1`, `26-vector-sets-ann/laion768_100k/vsim_qps_c100`, `26-vector-sets-ann/laion768_100k/vsim_qps_c16`, `27-ratelimit-restarted/t2/checks_per_s_bg0k`, `27-ratelimit-restarted/t2/checks_per_s_bg100k`, `27-ratelimit-restarted/t2/checks_per_s_bg50k`, `27-ratelimit-restarted/t2/p99_ms_bg0k`, `27-ratelimit-restarted/t2/p99_ms_bg100k`, `27-ratelimit-restarted/t2/p99_ms_bg50k`, `27-ratelimit-restarted/t2/set_p100_per_s`, `27-ratelimit-restarted/t2/set_p16_per_s`, `28-ft-hnsw/beside/getset_ops_beside_build`, `28-ft-hnsw/beside/getset_p99_ms_beside_build`, `28-ft-hnsw/beside/ingest_docs_per_s_beside`, `28-ft-hnsw/beside/knn_p50_ms_beside_ingest`, `28-ft-hnsw/pipeline-n3/acked_docs_per_s`, `28-ft-hnsw/pipeline-n3/build_docs_per_s`, `28-ft-hnsw/pipeline-n3/knn_p99_ms_ef100`, `28-ft-hnsw/pipeline-n3/knn_qps_ef100`, `28-ft-hnsw/pipeline-n3/knn_recall_at_10`, `28-ft-hnsw/pipeline-n3/rss_per_doc`, `28-ft-hnsw/pipeline/acked_docs_per_s`, `28-ft-hnsw/pipeline/build_docs_per_s`, `28-ft-hnsw/pipeline/knn_p99_ms_ef100`, `28-ft-hnsw/pipeline/knn_qps_ef100`, `28-ft-hnsw/pipeline/knn_recall_at_10`, `28-ft-hnsw/pipeline/rss_per_doc`, `30-script-call-cost/scripts/lock_calls_per_s`, `30-script-call-cost/scripts/lock_cpu_us_per_call`, `30-script-call-cost/scripts/lock_tag_calls_per_s`, `30-script-call-cost/scripts/lock_tag_cpu_us_per_call`, `30-script-call-cost/scripts/return1_calls_per_s`, `30-script-call-cost/scripts/return1_cpu_us_per_call`, `30-script-call-cost/scripts/return1_tag_calls_per_s`, `30-script-call-cost/scripts/return1_tag_cpu_us_per_call`, `30-script-call-cost/scripts/tyk_calls_per_s`, `30-script-call-cost/scripts/tyk_cpu_us_per_call`, `30-script-call-cost/scripts/tyk_tag_calls_per_s`, `30-script-call-cost/scripts/tyk_tag_cpu_us_per_call`, `32-default-threads/shared/default_threads`, `32-default-threads/shared/get_c50_rps_best`, `32-default-threads/shared/get_c50_rps_best_threads`, `32-default-threads/shared/get_c50_rps_default`, `32-default-threads/shared/get_c50_rps_default_vs_best`, `32-default-threads/shared/pubsub_lost`, `32-default-threads/shared/pubsub_per_s_best`, `32-default-threads/shared/pubsub_per_s_best_threads`, `32-default-threads/shared/pubsub_per_s_default`, `32-default-threads/shared/pubsub_per_s_default_vs_best`, `32-default-threads/shared/set_p16_rps_best`, `32-default-threads/shared/set_p16_rps_best_threads`, `32-default-threads/shared/set_p16_rps_default`, `32-default-threads/shared/set_p16_rps_default_vs_best`, `32-default-threads/shared/xadd5_rps_best`, `32-default-threads/shared/xadd5_rps_best_threads`, `32-default-threads/shared/xadd5_rps_default`, `32-default-threads/shared/xadd5_rps_default_vs_best`, `33-ft-aggregate-groupby/docs2m/avg_groups`, `33-ft-aggregate-groupby/docs2m/avg_ms`, `33-ft-aggregate-groupby/docs2m/bytes_per_doc`, `33-ft-aggregate-groupby/docs2m/count_groups`, `33-ft-aggregate-groupby/docs2m/count_ms`, `33-ft-aggregate-groupby/docs2m/filtered_groups`, `33-ft-aggregate-groupby/docs2m/filtered_ms`, `33-ft-aggregate-groupby/docs2m/load_s`, `33-ft-aggregate-groupby/docs2m/postings_ids_mib`, `33-ft-aggregate-groupby/docs2m/postings_numeric_mib`, `33-ft-aggregate-groupby/docs2m/postings_tag_mib`, `33-ft-aggregate-groupby/docs2m/rss_loaded_mib`, `33-ft-aggregate-groupby/docs2m/rss_peak_load_mib`, `33-ft-aggregate-groupby/docs2m/rss_peak_mib`, `33-ft-aggregate-groupby/docs2m/text_docs_mib`, `33-ft-aggregate-groupby/docs2m/text_postings_mib`, `33-ft-aggregate-groupby/docs2m/text_terms_mib`, `33-ft-aggregate-groupby/docs2m/used_memory_mib`, `37-zrandmember-by-count/n100k/bad_replies`, `37-zrandmember-by-count/n100k/c1000_srv_us`, `37-zrandmember-by-count/n100k/c1000_us`, `37-zrandmember-by-count/n100k/c1000_ws_srv_us`, `37-zrandmember-by-count/n100k/c1000_ws_us`, `37-zrandmember-by-count/n100k/c10_srv_us`, `37-zrandmember-by-count/n100k/c10_us`, `37-zrandmember-by-count/n100k/c10_ws_srv_us`, `37-zrandmember-by-count/n100k/c10_ws_us`, `37-zrandmember-by-count/n100k/c1_srv_us`, `37-zrandmember-by-count/n100k/c1_us`, `37-zrandmember-by-count/n100k/c1_ws_srv_us`, `37-zrandmember-by-count/n100k/c1_ws_us`, `37-zrandmember-by-count/n100k/m1000_srv_us`, `37-zrandmember-by-count/n100k/m1000_us`, `37-zrandmember-by-count/n100k/m1000_ws_srv_us`, `37-zrandmember-by-count/n100k/m1000_ws_us`, `37-zrandmember-by-count/n100k/m10_srv_us`, `37-zrandmember-by-count/n100k/m10_us`, `37-zrandmember-by-count/n100k/m10_ws_srv_us`, `37-zrandmember-by-count/n100k/m10_ws_us`, `37-zrandmember-by-count/n100k/none_srv_us`, `37-zrandmember-by-count/n100k/none_us`, `37-zrandmember-by-count/n100k/zcard`, `37-zrandmember-by-count/n1k/bad_replies`, `37-zrandmember-by-count/n1k/c1000_srv_us`, `37-zrandmember-by-count/n1k/c1000_us`, `37-zrandmember-by-count/n1k/c1000_ws_srv_us`, `37-zrandmember-by-count/n1k/c1000_ws_us`, `37-zrandmember-by-count/n1k/c10_srv_us`, `37-zrandmember-by-count/n1k/c10_us`, `37-zrandmember-by-count/n1k/c10_ws_srv_us`, `37-zrandmember-by-count/n1k/c10_ws_us`, `37-zrandmember-by-count/n1k/c1_srv_us`, `37-zrandmember-by-count/n1k/c1_us`, `37-zrandmember-by-count/n1k/c1_ws_srv_us`, `37-zrandmember-by-count/n1k/c1_ws_us`, `37-zrandmember-by-count/n1k/m1000_srv_us`, `37-zrandmember-by-count/n1k/m1000_us`, `37-zrandmember-by-count/n1k/m1000_ws_srv_us`, `37-zrandmember-by-count/n1k/m1000_ws_us`, `37-zrandmember-by-count/n1k/m10_srv_us`, `37-zrandmember-by-count/n1k/m10_us`, `37-zrandmember-by-count/n1k/m10_ws_srv_us`, `37-zrandmember-by-count/n1k/m10_ws_us`, `37-zrandmember-by-count/n1k/none_srv_us`, `37-zrandmember-by-count/n1k/none_us`, `37-zrandmember-by-count/n1k/zcard`, `37-zrandmember-by-count/n1m/bad_replies`, `37-zrandmember-by-count/n1m/c1000_srv_us`, `37-zrandmember-by-count/n1m/c1000_us`, `37-zrandmember-by-count/n1m/c1000_ws_srv_us`, `37-zrandmember-by-count/n1m/c1000_ws_us`, `37-zrandmember-by-count/n1m/c10_srv_us`, `37-zrandmember-by-count/n1m/c10_us`, `37-zrandmember-by-count/n1m/c10_ws_srv_us`, `37-zrandmember-by-count/n1m/c10_ws_us`, `37-zrandmember-by-count/n1m/c1_srv_us`, `37-zrandmember-by-count/n1m/c1_us`, `37-zrandmember-by-count/n1m/c1_ws_srv_us`, `37-zrandmember-by-count/n1m/c1_ws_us`, `37-zrandmember-by-count/n1m/m1000_srv_us`, `37-zrandmember-by-count/n1m/m1000_us`, `37-zrandmember-by-count/n1m/m1000_ws_srv_us`, `37-zrandmember-by-count/n1m/m1000_ws_us`, `37-zrandmember-by-count/n1m/m10_srv_us`, `37-zrandmember-by-count/n1m/m10_us`, `37-zrandmember-by-count/n1m/m10_ws_srv_us`, `37-zrandmember-by-count/n1m/m10_ws_us`, `37-zrandmember-by-count/n1m/none_srv_us`, `37-zrandmember-by-count/n1m/none_us`, `37-zrandmember-by-count/n1m/zcard`, `45-json-embedding-memory/flat/bytes_per_doc`, `45-json-embedding-memory/flat/get_same`, `45-json-embedding-memory/flat/json_debug_memory_embedding`, `45-json-embedding-memory/flat/knn_hits`, `45-json-embedding-memory/flat/load_s`, `45-json-embedding-memory/flat/memory_usage_per_doc`, `45-json-embedding-memory/flat/peak_per_doc`, `45-json-embedding-memory/flat/rss_per_doc`, `45-json-embedding-memory/hnsw/bytes_per_doc`, `45-json-embedding-memory/hnsw/get_same`, `45-json-embedding-memory/hnsw/json_debug_memory_embedding`, `45-json-embedding-memory/hnsw/knn_hits`, `45-json-embedding-memory/hnsw/load_s`, `45-json-embedding-memory/hnsw/memory_usage_per_doc`, `45-json-embedding-memory/hnsw/peak_per_doc`, `45-json-embedding-memory/hnsw/rss_per_doc`, `45-json-embedding-memory/plain/bytes_per_doc`, `45-json-embedding-memory/plain/get_same`, `45-json-embedding-memory/plain/json_debug_memory_embedding`, `45-json-embedding-memory/plain/load_s`, `45-json-embedding-memory/plain/memory_usage_per_doc`, `45-json-embedding-memory/plain/number_forms_kept`, `45-json-embedding-memory/plain/peak_per_doc`, `45-json-embedding-memory/plain/rss_per_doc`, `48-zset-rank-range/n100k/bad_replies`, `48-zset-rank-range/n100k/zadd_new_srv_us`, `48-zset-rank-range/n100k/zcard`, `48-zset-rank-range/n100k/zcard_after`, `48-zset-rank-range/n100k/zcount_srv_us`, `48-zset-rank-range/n100k/zcount_us`, `48-zset-rank-range/n100k/zincrby_move_srv_us`, `48-zset-rank-range/n100k/zrange_deep_srv_us`, `48-zset-rank-range/n100k/zrange_deep_us`, `48-zset-rank-range/n100k/zrangebyscore_10_srv_us`, `48-zset-rank-range/n100k/zrangebyscore_10_us`, `48-zset-rank-range/n100k/zrangebyscore_off_srv_us`, `48-zset-rank-range/n100k/zrangebyscore_off_us`, `48-zset-rank-range/n100k/zrank_srv_us`, `48-zset-rank-range/n100k/zrank_us`, `48-zset-rank-range/n100k/zrem_srv_us`, `48-zset-rank-range/n100k/zrevrank_srv_us`, `48-zset-rank-range/n100k/zrevrank_us`, `48-zset-rank-range/n1k/bad_replies`, `48-zset-rank-range/n1k/zadd_new_srv_us`, `48-zset-rank-range/n1k/zcard`, `48-zset-rank-range/n1k/zcard_after`, `48-zset-rank-range/n1k/zcount_srv_us`, `48-zset-rank-range/n1k/zcount_us`, `48-zset-rank-range/n1k/zincrby_move_srv_us`, `48-zset-rank-range/n1k/zrange_deep_srv_us`, `48-zset-rank-range/n1k/zrange_deep_us`, `48-zset-rank-range/n1k/zrangebyscore_10_srv_us`, `48-zset-rank-range/n1k/zrangebyscore_10_us`, `48-zset-rank-range/n1k/zrangebyscore_off_srv_us`, `48-zset-rank-range/n1k/zrangebyscore_off_us`, `48-zset-rank-range/n1k/zrank_srv_us`, `48-zset-rank-range/n1k/zrank_us`, `48-zset-rank-range/n1k/zrem_srv_us`, `48-zset-rank-range/n1k/zrevrank_srv_us`, `48-zset-rank-range/n1k/zrevrank_us`, `48-zset-rank-range/n1m/bad_replies`, `48-zset-rank-range/n1m/zadd_new_srv_us`, `48-zset-rank-range/n1m/zcard`, `48-zset-rank-range/n1m/zcard_after`, `48-zset-rank-range/n1m/zcount_srv_us`, `48-zset-rank-range/n1m/zcount_us`, `48-zset-rank-range/n1m/zincrby_move_srv_us`, `48-zset-rank-range/n1m/zrange_deep_srv_us`, `48-zset-rank-range/n1m/zrange_deep_us`, `48-zset-rank-range/n1m/zrangebyscore_10_srv_us`, `48-zset-rank-range/n1m/zrangebyscore_10_us`, `48-zset-rank-range/n1m/zrangebyscore_off_srv_us`, `48-zset-rank-range/n1m/zrangebyscore_off_us`, `48-zset-rank-range/n1m/zrank_srv_us`, `48-zset-rank-range/n1m/zrank_us`, `48-zset-rank-range/n1m/zrem_srv_us`, `48-zset-rank-range/n1m/zrevrank_srv_us`, `48-zset-rank-range/n1m/zrevrank_us`, `52-small-lists-memory/load-batch/list_len`, `52-small-lists-memory/load-batch/push_s`, `52-small-lists-memory/load-batch/rss_per_element`, `52-small-lists-memory/load-batch/usage_one`, `52-small-lists-memory/load-batch/used_per_element`, `52-small-lists-memory/load/list_len`, `52-small-lists-memory/load/push_s`, `52-small-lists-memory/load/rss_per_element`, `52-small-lists-memory/load/usage_one`, `52-small-lists-memory/load/used_per_element`, `52-small-lists-memory/size32/list_len`, `52-small-lists-memory/size32/push_s`, `52-small-lists-memory/size32/rss_per_element`, `52-small-lists-memory/size32/usage_one`, `52-small-lists-memory/size32/used_per_element`, `52-small-lists-memory/size64/list_len`, `52-small-lists-memory/size64/push_s`, `52-small-lists-memory/size64/rss_per_element`, `52-small-lists-memory/size64/usage_one`, `52-small-lists-memory/size64/used_per_element`, `52-small-lists-memory/timeline/list_len`, `52-small-lists-memory/timeline/push_s`, `52-small-lists-memory/timeline/rss_per_element`, `52-small-lists-memory/timeline/usage_one`, `52-small-lists-memory/timeline/used_per_element`, `52-small-lists-memory/tiny/list_len`, `52-small-lists-memory/tiny/push_s`, `52-small-lists-memory/tiny/rss_per_element`, `52-small-lists-memory/tiny/usage_one`, `52-small-lists-memory/tiny/used_per_element`, `53-large-string-writes/s64m/append_1k_srv_us`, `53-large-string-writes/s64m/append_1k_strlen`, `53-large-string-writes/s64m/append_1k_us`, `53-large-string-writes/s64m/append_3b_srv_us`, `53-large-string-writes/s64m/append_3b_strlen`, `53-large-string-writes/s64m/append_3b_us`, `53-large-string-writes/s64m/bad_replies`, `53-large-string-writes/s64m/bitfield_get_srv_us`, `53-large-string-writes/s64m/bitfield_get_us`, `53-large-string-writes/s64m/setbit_change_srv_us`, `53-large-string-writes/s64m/setbit_change_us`, `53-large-string-writes/s64m/setbit_noop_srv_us`, `53-large-string-writes/s64m/setbit_noop_us`, `53-large-string-writes/s64m/setrange_gap_srv_us`, `53-large-string-writes/s64m/setrange_gap_strlen`, `53-large-string-writes/s64m/setrange_gap_us`, `53-large-string-writes/s64m/setrange_grow_srv_us`, `53-large-string-writes/s64m/setrange_grow_strlen`, `53-large-string-writes/s64m/setrange_grow_us`, `55-idle-connection-memory/tokio-idle/clients`, `55-idle-connection-memory/tokio-idle/open_s`, `55-idle-connection-memory/tokio-idle/rss_per_conn`, `55-idle-connection-memory/tokio-idle/used_per_conn`, `55-idle-connection-memory/tokio-ping/clients`, `55-idle-connection-memory/tokio-ping/open_s`, `55-idle-connection-memory/tokio-ping/rss_per_conn`, `55-idle-connection-memory/tokio-ping/used_per_conn`, `55-idle-connection-memory/uring-idle/clients`, `55-idle-connection-memory/uring-idle/open_s`, `55-idle-connection-memory/uring-idle/rss_per_conn`, `55-idle-connection-memory/uring-idle/used_per_conn`, `55-idle-connection-memory/uring-ping/clients`, `55-idle-connection-memory/uring-ping/open_s`, `55-idle-connection-memory/uring-ping/rss_per_conn`, `55-idle-connection-memory/uring-ping/used_per_conn`, `57-xinfo-stream-nodes/per-node/radix_tree_keys`, `57-xinfo-stream-nodes/per-node/xadd_alone_avg_ms`, `57-xinfo-stream-nodes/per-node/xadd_alone_max_ms`, `57-xinfo-stream-nodes/per-node/xadd_alone_p99_ms`, `57-xinfo-stream-nodes/per-node/xadd_beside_avg_ms`, `57-xinfo-stream-nodes/per-node/xadd_beside_max_ms`, `57-xinfo-stream-nodes/per-node/xadd_beside_p99_ms`, `57-xinfo-stream-nodes/per-node/xinfo_avg_ms`, `57-xinfo-stream-nodes/per-node/xinfo_beside_avg_ms`, `57-xinfo-stream-nodes/per-node/xinfo_beside_calls`, `57-xinfo-stream-nodes/per-node/xinfo_p99_ms`, `57-xinfo-stream-nodes/per-node/xinfo_srv_us`, `57-xinfo-stream-nodes/s1m/radix_tree_keys`, `57-xinfo-stream-nodes/s1m/xadd_alone_avg_ms`, `57-xinfo-stream-nodes/s1m/xadd_alone_max_ms`, `57-xinfo-stream-nodes/s1m/xadd_alone_p99_ms`, `57-xinfo-stream-nodes/s1m/xadd_beside_avg_ms`, `57-xinfo-stream-nodes/s1m/xadd_beside_max_ms`, `57-xinfo-stream-nodes/s1m/xadd_beside_p99_ms`, `57-xinfo-stream-nodes/s1m/xinfo_avg_ms`, `57-xinfo-stream-nodes/s1m/xinfo_beside_avg_ms`, `57-xinfo-stream-nodes/s1m/xinfo_beside_calls`, `57-xinfo-stream-nodes/s1m/xinfo_p99_ms`, `57-xinfo-stream-nodes/s1m/xinfo_srv_us`, `58-rss-per-key/10k-4k/rss_mb`, `58-rss-per-key/10k-4k/rss_over_used`, `58-rss-per-key/10k-4k/used_mb`, `58-rss-per-key/10k-mixed-conns/rss_mb`, `58-rss-per-key/10k-mixed-conns/rss_over_used`, `58-rss-per-key/10k-mixed-conns/used_mb`, `58-rss-per-key/10k-mixed/rss_mb`, `58-rss-per-key/10k-mixed/rss_over_used`, `58-rss-per-key/10k-mixed/used_mb`, `58-rss-per-key/200k-4k/rss_mb`, `58-rss-per-key/200k-4k/rss_over_used`, `58-rss-per-key/200k-4k/used_mb`, `58-rss-per-key/50k-4k/rss_mb`, `58-rss-per-key/50k-4k/rss_over_used`, `58-rss-per-key/50k-4k/used_mb`, `58-rss-per-key/full-10k-4k/rss_mb`, `58-rss-per-key/full-10k-4k/rss_over_used`, `58-rss-per-key/full-10k-4k/used_mb`, `58-rss-per-key/full-10k-mixed-conns/rss_mb`, `58-rss-per-key/full-10k-mixed-conns/rss_over_used`, `58-rss-per-key/full-10k-mixed-conns/used_mb`, `58-rss-per-key/full-10k-mixed/rss_mb`, `58-rss-per-key/full-10k-mixed/rss_over_used`, `58-rss-per-key/full-10k-mixed/used_mb`, `58-rss-per-key/full-200k-4k/rss_mb`, `58-rss-per-key/full-200k-4k/rss_over_used`, `58-rss-per-key/full-200k-4k/used_mb`, `58-rss-per-key/full-50k-4k/rss_mb`, `58-rss-per-key/full-50k-4k/rss_over_used`, `58-rss-per-key/full-50k-4k/used_mb`, `58-rss-per-key/full-idle/rss_mb`, `58-rss-per-key/full-idle/used_mb`, `58-rss-per-key/idle/rss_mb`, `58-rss-per-key/idle/used_mb`, `59-zremrangebylex/n100k/bad_replies`, `59-zremrangebylex/n100k/empty_srv_us`, `59-zremrangebylex/n100k/empty_us`, `59-zremrangebylex/n100k/remove10_srv_us`, `59-zremrangebylex/n100k/remove10_us`, `59-zremrangebylex/n100k/zcard`, `59-zremrangebylex/n100k/zcard_after`, `59-zremrangebylex/n10k/bad_replies`, `59-zremrangebylex/n10k/empty_srv_us`, `59-zremrangebylex/n10k/empty_us`, `59-zremrangebylex/n10k/remove10_srv_us`, `59-zremrangebylex/n10k/remove10_us`, `59-zremrangebylex/n10k/zcard`, `59-zremrangebylex/n10k/zcard_after`, `59-zremrangebylex/n1m/bad_replies`, `59-zremrangebylex/n1m/empty_srv_us`, `59-zremrangebylex/n1m/empty_us`, `59-zremrangebylex/n1m/remove10_srv_us`, `59-zremrangebylex/n1m/remove10_us`, `59-zremrangebylex/n1m/zcard`, `59-zremrangebylex/n1m/zcard_after`, `60-instruction-counts/access/access_overhead_pct_GET_100_p16`, `60-instruction-counts/access/access_overhead_pct_GET_1K_p16`, `60-instruction-counts/access/access_overhead_pct_HGET`, `60-instruction-counts/access/access_overhead_pct_INCR`, `60-instruction-counts/access/access_overhead_pct_LPOP`, `60-instruction-counts/access/access_overhead_pct_LPUSH`, `60-instruction-counts/access/access_overhead_pct_MGET16`, `60-instruction-counts/access/access_overhead_pct_SET_100_p16`, `60-instruction-counts/access/access_overhead_pct_SET_1K_p16`, `60-instruction-counts/access/ir_GET_100_p16_no`, `60-instruction-counts/access/ir_GET_100_p16_yes`, `60-instruction-counts/access/ir_GET_1K_p16_no`, `60-instruction-counts/access/ir_GET_1K_p16_yes`, `60-instruction-counts/access/ir_HGET_no`, `60-instruction-counts/access/ir_HGET_yes`, `60-instruction-counts/access/ir_INCR_no`, `60-instruction-counts/access/ir_INCR_yes`, `60-instruction-counts/access/ir_LPOP_no`, `60-instruction-counts/access/ir_LPOP_yes`, `60-instruction-counts/access/ir_LPUSH_no`, `60-instruction-counts/access/ir_LPUSH_yes`, `60-instruction-counts/access/ir_MGET16_no`, `60-instruction-counts/access/ir_MGET16_yes`, `60-instruction-counts/access/ir_SET_100_p16_no`, `60-instruction-counts/access/ir_SET_100_p16_yes`, `60-instruction-counts/access/ir_SET_1K_p16_no`, `60-instruction-counts/access/ir_SET_1K_p16_yes`, `60-instruction-counts/core/ir_DEL`, `60-instruction-counts/core/ir_GET_100`, `60-instruction-counts/core/ir_GET_1K`, `60-instruction-counts/core/ir_INCR`, `60-instruction-counts/core/ir_LPOP`, `60-instruction-counts/core/ir_LPUSH`, `60-instruction-counts/core/ir_RPUSH`, `60-instruction-counts/core/ir_SET_100`, `60-instruction-counts/core/ir_SET_1K`, `60-instruction-counts/hashes/ir_HDEL_HSET_H10`, `60-instruction-counts/hashes/ir_HDEL_HSET_H100000`, `60-instruction-counts/hashes/ir_HDEL_HSET_H128`, `60-instruction-counts/hashes/ir_HGETALL_H10`, `60-instruction-counts/hashes/ir_HGETALL_H100000`, `60-instruction-counts/hashes/ir_HGETALL_H128`, `60-instruction-counts/hashes/ir_HGET_HIT_H10`, `60-instruction-counts/hashes/ir_HGET_HIT_H100000`, `60-instruction-counts/hashes/ir_HGET_HIT_H128`, `60-instruction-counts/hashes/ir_HINCRBY_H10`, `60-instruction-counts/hashes/ir_HINCRBY_H100000`, `60-instruction-counts/hashes/ir_HINCRBY_H128`, `60-instruction-counts/hashes/ir_HMGET_H10`, `60-instruction-counts/hashes/ir_HMGET_H100000`, `60-instruction-counts/hashes/ir_HMGET_H128`, `60-instruction-counts/hashes/ir_HSET_H10`, `60-instruction-counts/hashes/ir_HSET_H100000`, `60-instruction-counts/hashes/ir_HSET_H128`, `60-instruction-counts/search/ir_aggregate_filter_knn_ttl0`, `60-instruction-counts/search/ir_aggregate_filter_knn_ttl1`, `60-instruction-counts/search/ir_aggregate_knn_ttl0`, `60-instruction-counts/search/ir_aggregate_knn_ttl1`, `60-instruction-counts/search/ir_search_filter_knn_ttl0`, `60-instruction-counts/search/ir_search_filter_knn_ttl1`, `60-instruction-counts/search/ir_search_knn_ttl0`, `60-instruction-counts/search/ir_search_knn_ttl1`, `60-instruction-counts/search/ir_search_tag_ttl0`, `60-instruction-counts/search/ir_search_tag_ttl1`, `60-instruction-counts/sets/ir_SADD_I512`, `60-instruction-counts/sets/ir_SADD_S100000`, `60-instruction-counts/sets/ir_SADD_S128`, `60-instruction-counts/sets/ir_SINTERSTORE_S100000`, `60-instruction-counts/sets/ir_SISMEMBER_HIT_I512`, `60-instruction-counts/sets/ir_SISMEMBER_HIT_S100000`, `60-instruction-counts/sets/ir_SISMEMBER_HIT_S128`, `60-instruction-counts/sets/ir_SMEMBERS_S100000`, `60-instruction-counts/sets/ir_SMISMEMBER_I512`, `60-instruction-counts/sets/ir_SMISMEMBER_S100000`, `60-instruction-counts/sets/ir_SMISMEMBER_S128`, `60-instruction-counts/sets/ir_SPOP_SADD_I512`, `60-instruction-counts/sets/ir_SPOP_SADD_S100000`, `60-instruction-counts/sets/ir_SPOP_SADD_S128`, `60-instruction-counts/sets/ir_SREM_SADD_I512`, `60-instruction-counts/sets/ir_SREM_SADD_S100000`, `60-instruction-counts/sets/ir_SREM_SADD_S128`, `60-instruction-counts/sets/ir_SUNIONSTORE_S100000`, `60-instruction-counts/stream/ir_SET_100`, `60-instruction-counts/stream/ir_SET_100_AOF`, `60-instruction-counts/stream/ir_SET_100_BACKLOG`, `60-instruction-counts/stream/ir_SET_100_REPLICA`, `60-instruction-counts/tags/ir_EVALSHA_ALONE`, `60-instruction-counts/tags/ir_EVALSHA_TAG`, `60-instruction-counts/tags/ir_GET_100`, `60-instruction-counts/tags/ir_GET_TAG`, `60-instruction-counts/tags/ir_MGET10`, `60-instruction-counts/tags/ir_MULTI_2SET`, `60-instruction-counts/tags/ir_SET_100`, `60-instruction-counts/tags/ir_SET_TAG`, `60-instruction-counts/zsets/ir_GEOSEARCH_Z100000`, `60-instruction-counts/zsets/ir_GEOSEARCH_Z128`, `60-instruction-counts/zsets/ir_ZADD_EXISTING_Z100000`, `60-instruction-counts/zsets/ir_ZADD_EXISTING_Z128`, `60-instruction-counts/zsets/ir_ZADD_ZREMRANGEBYRANK_Z100000`, `60-instruction-counts/zsets/ir_ZADD_ZREMRANGEBYRANK_Z128`, `60-instruction-counts/zsets/ir_ZCOUNT_Z100000`, `60-instruction-counts/zsets/ir_ZCOUNT_Z128`, `60-instruction-counts/zsets/ir_ZINCRBY_Z100000`, `60-instruction-counts/zsets/ir_ZINCRBY_Z128`, `60-instruction-counts/zsets/ir_ZLEXCOUNT_EQ_Z100000`, `60-instruction-counts/zsets/ir_ZLEXCOUNT_EQ_Z128`, `60-instruction-counts/zsets/ir_ZPOPMIN_ZADD_Z100000`, `60-instruction-counts/zsets/ir_ZPOPMIN_ZADD_Z128`, `60-instruction-counts/zsets/ir_ZRANGEBYLEX_EQ_Z100000`, `60-instruction-counts/zsets/ir_ZRANGEBYLEX_EQ_Z128`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_OFFSET_Z100000`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_OFFSET_Z128`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_Z100000`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_Z128`, `60-instruction-counts/zsets/ir_ZRANGE_0_9_Z100000`, `60-instruction-counts/zsets/ir_ZRANGE_0_9_Z128`, `60-instruction-counts/zsets/ir_ZRANGE_DEEP_Z100000`, `60-instruction-counts/zsets/ir_ZRANGE_DEEP_Z128`, `60-instruction-counts/zsets/ir_ZRANK_Z100000`, `60-instruction-counts/zsets/ir_ZRANK_Z128`, `60-instruction-counts/zsets/ir_ZREVRANK_Z100000`, `60-instruction-counts/zsets/ir_ZREVRANK_Z128`, `60-instruction-counts/zsets/ir_ZSCORE_Z100000`, `60-instruction-counts/zsets/ir_ZSCORE_Z128`, `61-eviction-soak/allkeys-lfu/evicted`, `61-eviction-soak/allkeys-lfu/fruitless_logs`, `61-eviction-soak/allkeys-lfu/oom`, `61-eviction-soak/allkeys-lfu/oom_other`, `61-eviction-soak/allkeys-lfu/oom_per_million`, `61-eviction-soak/allkeys-lfu/oom_queues_behind`, `61-eviction-soak/allkeys-lfu/peak_over_held`, `61-eviction-soak/allkeys-lfu/writes`, `61-eviction-soak/allkeys-lru/evicted`, `61-eviction-soak/allkeys-lru/fruitless_logs`, `61-eviction-soak/allkeys-lru/oom`, `61-eviction-soak/allkeys-lru/oom_other`, `61-eviction-soak/allkeys-lru/oom_per_million`, `61-eviction-soak/allkeys-lru/oom_queues_behind`, `61-eviction-soak/allkeys-lru/peak_over_held`, `61-eviction-soak/allkeys-lru/writes`, `62-probabilistic-types/one-key/cf_add_per_s`, `62-probabilistic-types/one-key/cf_exists_per_s`, `62-probabilistic-types/one-key/cms_incrby_per_s`, `62-probabilistic-types/one-key/cms_query_per_s`, `62-probabilistic-types/one-key/tdigest_add_per_s`, `62-probabilistic-types/one-key/tdigest_quantile_per_s`, `62-probabilistic-types/one-key/topk_add_per_s`, `62-probabilistic-types/one-key/topk_query_per_s`

