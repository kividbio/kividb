# Regression suite: release-1.3.0-cb78c223-d8s_v5

Verdict: **ok**

- WARN: candidate was built by rustc 1.100.1 and v1_2_2 by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2
- WARN: candidate_full was built by rustc 1.100.1 and v1_2_2_full by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2

- Machine: Standard_D8s_v5, 8 vCPU, Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz, kernel 7.0.0-1017-azure, glibc 2.39
- CPU: recorded on INTEL(R) XEON(R) PLATINUM 8573C / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz / Intel(R) Xeon(R) Platinum 8473C; now Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz
- calibration (indicative only): 92.4 ms for a fixed sha256 loop, 8 cores
- Client: Python 3.12.3, redis-py 5.2.1
- v1_2_2: `kividb 1.2.2`, sha256 `38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e`, rustc 1.100.0
- candidate: `kividb 1.3.0 (default build: no Lua, no TLS)`, sha256 `e0aaa652c148519e3ac86ed45e13b9cbe092e40303632c785286a1adb673e0b0`, rustc 1.100.1
- redis: `Redis server v=8.10.2 sha=00000000:1 malloc=jemalloc-5.3.0 bits=64 build=75a9b36b1f0aa00`, sha256 `b0cd304980112fa6cd8dced524fdd6b136fd8efb802f5cf9e81610051a11891c`
- v1_2_2_full: `kividb 1.2.2`, sha256 `ac5e05fe1274fd1167780e512bc03aa103340f42525a2cef4a2a762e47317ad5`, rustc 1.100.0
- candidate_full: `kividb 1.3.0 (full build: Lua, TLS)`, sha256 `0608a9172d44cfe56e9dbacfcfd1e6804960b44668e81aa48ff29ea98bfeb37e`, rustc 1.100.1
- candidate commit: `cb78c223`
- date: 2026-12-15; FULL=1, SCALE=1
- run time: 04-long-commands 345s, 18-mastodon-feed-fanout 778s, 19-hash-memory 383s, 20-envoy-ratelimit 446s, 31-zset-memory 349s, 36-litellm-ratelimit 1606s, 38-centrifuge-history 725s, 39-bgsave-strings 99s, 40-wp-object-cache 335s, 41-ft-hnsw-vs-redis 490s, 44-vector-sets-hnsw 2187s, 49-request-response 1553s, 50-keys-wildcard 91s, 51-filtered-flat-knn 698s, 54-yii2-mutex 110s, 56-burst-between-commands 23s, 63-scripts-one-key 477s, 64-ft-and-small-large 180s

Host speed (this host vs the recorded one; 1.00 = same, below 1 = slower), from v1.2.2 measured in both sessions: global 1.02x over 226 metrics
- 04-long-commands/tokio: 1.04x (3 metrics)
- 04-long-commands/uring: 1.03x (3 metrics)
- 04-long-commands/uring1: 1.01x (5 metrics)
- 18-mastodon-feed-fanout/default: 1.00x (3 metrics)
- 19-hash-memory/plain: 1.01x (7 metrics)
- 19-hash-memory/small-table: 1.04x (1 metrics, too few: the recording host's factor is used)
- 19-hash-memory/ttl: 1.03x (7 metrics)
- 20-envoy-ratelimit/default: 1.00x (2 metrics, too few: the recording host's factor is used)
- 31-zset-memory/float: 1.08x (7 metrics)
- 31-zset-memory/int: 1.07x (7 metrics)
- 36-litellm-ratelimit/default: 1.01x (10 metrics)
- 38-centrifuge-history/default: 1.00x (10 metrics)
- 38-centrifuge-history/threads4: 0.99x (10 metrics)
- 40-wp-object-cache/d2048: 1.00x (2 metrics, too few: the recording host's factor is used)
- 40-wp-object-cache/d512: 1.00x (2 metrics, too few: the recording host's factor is used)
- 41-ft-hnsw-vs-redis/d384: 0.82x (9 metrics)
- 41-ft-hnsw-vs-redis/d64: 0.95x (10 metrics)
- 44-vector-sets-hnsw/glove100_100k: 1.07x (5 metrics)
- 44-vector-sets-hnsw/laion768_100k: 1.04x (5 metrics)
- 44-vector-sets-hnsw/laion768_100k_noquant: 1.00x (5 metrics)
- 44-vector-sets-hnsw/sift128_100k: 1.06x (5 metrics)
- 44-vector-sets-hnsw/sift128_100k_default: 1.01x (5 metrics)
- 44-vector-sets-hnsw/sift128_100k_noquant: 1.03x (5 metrics)
- 44-vector-sets-hnsw/sift128_10k: 0.97x (5 metrics)
- 44-vector-sets-hnsw/sift128_1m: 1.03x (5 metrics)
- 49-request-response/uring4: 1.05x (15 metrics)
- 50-keys-wildcard/uring4: 1.01x (8 metrics)
- 51-filtered-flat-knn/flat1536: 1.04x (11 metrics)
- 54-yii2-mutex/uring4: 1.00x (5 metrics)
- 56-burst-between-commands/tokio: 1.12x (2 metrics, too few: the recording host's factor is used)
- 56-burst-between-commands/uring: 1.01x (2 metrics, too few: the recording host's factor is used)
- 63-scripts-one-key/uring2: 0.98x (12 metrics)
- 63-scripts-one-key/uring4: 1.02x (12 metrics)
- 64-ft-and-small-large/gorse-1m: 1.08x (21 metrics)
- recorded on Standard_D8s_v5 / INTEL(R) XEON(R) PLATINUM 8573C: 0.94x (26 metrics)
- recorded on Standard_D8s_v5 / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz: 1.02x (179 metrics)
- recorded on Standard_D8s_v5 / Intel(R) Xeon(R) Platinum 8473C: 1.08x (21 metrics)

Metrics whose own v1.2.2 factor differs from their group's by more than 1.3x (rule applied in brackets):

- 41-ft-hnsw-vs-redis/d384/build_docs_per_s: own 1.08x, group 0.82x (own-capped)

## 04-long-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | dbsize | keys | 2,000,000 | 2,000,000 | 2,000,000 | 2,000,000 | bound: == 2,000,000 | pass |
| tokio | del_cmd_ms | ms | 126.5 | 95.94 | 325.6 | 135.2 | rel: <= 142.7 (10% over 129.8, recorded 135.2 scaled by host speed 1.04x (group)) | pass |
| tokio | del_probes_stalled | probes | 4 | 0 | 4 | 0 | info | info |
| tokio | del_reply | items | 1 | 1 | 1 | 1 | bound: == 1 | pass |
| tokio | del_worst_ping_max_ms | ms | 126.3 | 0.115 | 327.9 | 1.67 | bound: <= 20.00 | pass |
| tokio | del_worst_ping_ms | ms | 125.4 | 0.111 | 324.7 | 0.754 | bound: <= 20.00 | pass |
| tokio | keys_cmd_ms | ms | 134.3 | 61.98 | 212.5 | 89.24 | rel: <= 94.19 (10% over 85.63, recorded 89.24 scaled by host speed 1.04x (group))<br>vs_v1_2_2: 0.46x v1.2.2 <= 0.85x | pass<br>pass |
| tokio | keys_probes_stalled | probes | 4 | 0 | 4 | 0 | info | info |
| tokio | keys_reply | items | 11,111 | 11,111 | 11,111 | 11,111 | bound: == 11,111 | pass |
| tokio | keys_worst_ping_max_ms | ms | 127.3 | 0.11 | 201.5 | 1.91 | bound: <= 20.00 | pass |
| tokio | keys_worst_ping_ms | ms | 123.9 | 0.101 | 201.5 | 0.381 | bound: <= 20.00 | pass |
| tokio | scan_cmd_ms | ms | 271.6 | 60.52 | 458.8 | 61.63 | rel: <= 65.05 (10% over 59.14, recorded 61.63 scaled by host speed 1.04x (group)) | pass |
| tokio | scan_probes_stalled | probes | 4 | 0 | 4 | 0 | info | info |
| tokio | scan_reply | items | 11,111 | 11,111 | 11,111 | 11,111 | info | info |
| tokio | scan_worst_ping_max_ms | ms | 265.3 | 0.256 | 451.3 | 2.48 | bound: <= 20.00 | pass |
| tokio | scan_worst_ping_ms | ms | 261.7 | 0.0961 | 448.3 | 0.534 | bound: <= 20.00 | pass |
| uring | dbsize | keys | 2,000,000 | 2,000,000 | - | 2,000,000 | bound: == 2,000,000 | pass |
| uring | del_cmd_ms | ms | 125.5 | 94.41 | - | 132.7 | rel: <= 142.0 (10% over 129.1, recorded 132.7 scaled by host speed 1.03x (group)) | pass |
| uring | del_least_worst_ping_ms | ms | 0.06 | 0.08 | - | 0.07 | rel: <= 10.07 (50% over 0.07, +10) | pass |
| uring | del_probes_stalled | probes | 2 | 0 | - | 0 | info | info |
| uring | del_reply | items | 1 | 1 | - | 1 | bound: == 1 | pass |
| uring | del_worst_ping_max_ms | ms | 129.0 | 0.181 | - | 0.977 | bound: <= 20.00 | pass |
| uring | del_worst_ping_ms | ms | 124.4 | 0.125 | - | 0.125 | bound: <= 20.00 | pass |
| uring | keys_cmd_ms | ms | 136.0 | 61.24 | - | 89.78 | rel: <= 96.12 (10% over 87.38, recorded 89.78 scaled by host speed 1.03x (group))<br>vs_v1_2_2: 0.45x v1.2.2 <= 0.85x | pass<br>pass |
| uring | keys_least_worst_ping_ms | ms | 0.07 | 0.12 | - | 0.06 | rel: <= 10.06 (50% over 0.06, +10) | pass |
| uring | keys_probes_stalled | probes | 2 | 0 | - | 0 | info | info |
| uring | keys_reply | items | 11,111 | 11,111 | - | 11,111 | bound: == 11,111 | pass |
| uring | keys_worst_ping_max_ms | ms | 128.6 | 0.608 | - | 6.03 | bound: <= 20.00 | pass |
| uring | keys_worst_ping_ms | ms | 124.8 | 0.225 | - | 0.604 | bound: <= 20.00 | pass |
| uring | scan_cmd_ms | ms | 281.0 | 59.89 | - | 63.79 | rel: <= 68.30 (10% over 62.09, recorded 63.79 scaled by host speed 1.03x (group)) | pass |
| uring | scan_least_worst_ping_ms | ms | 0.07 | 0.06 | - | 0.07 | rel: <= 10.07 (50% over 0.07, +10) | pass |
| uring | scan_probes_stalled | probes | 1 | 0 | - | 0 | info | info |
| uring | scan_reply | items | 11,111 | 11,111 | - | 11,111 | info | info |
| uring | scan_worst_ping_max_ms | ms | 278.1 | 0.207 | - | 0.639 | bound: <= 20.00 | pass |
| uring | scan_worst_ping_ms | ms | 270.9 | 0.181 | - | 0.13 | bound: <= 20.00 | pass |
| uring1 | dbsize | keys | 2,000,000 | 2,000,000 | - | 2,000,000 | bound: == 2,000,000 | pass |
| uring1 | del_cmd_ms | ms | 127.4 | 102.1 | - | 149.7 | rel: <= 163.3 (10% over 148.5, recorded 149.7 scaled by host speed 1.01x (group)) | pass |
| uring1 | del_get_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | del_get_p999_ms | ms | 127.0 | 0.0911 | - | 0.272 | info | info |
| uring1 | del_get_worst_ms | ms | 127.0 | 0.0911 | - | 0.272 | info | info |
| uring1 | del_multi_cmd_ms | ms | 127.1 | 97.87 | - | 132.4 | rel: <= 144.5 (10% over 131.3, recorded 132.4 scaled by host speed 1.01x (group)) | pass |
| uring1 | del_multi_get_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | del_multi_get_p999_ms | ms | 126.5 | 0.104 | - | 0.081 | info | info |
| uring1 | del_multi_get_worst_ms | ms | 126.5 | 0.104 | - | 0.081 | info | info |
| uring1 | del_multi_probes_stalled | probes | 4 | 0 | - | 0 | info | info |
| uring1 | del_multi_reply | items | 2 | 2 | - | 2 | bound: == 2 | pass |
| uring1 | del_multi_set_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | del_multi_set_p999_ms | ms | 126.5 | 0.0855 | - | 0.0978 | info | info |
| uring1 | del_multi_set_worst_ms | ms | 126.5 | 0.0855 | - | 0.0978 | info | info |
| uring1 | del_multi_worst_ping_max_ms | ms | 126.9 | 0.0963 | - | 0.0793 | bound: <= 20.00 | pass |
| uring1 | del_multi_worst_ping_ms | ms | 126.4 | 0.0915 | - | 0.073 | bound: <= 20.00 | pass |
| uring1 | del_probes_stalled | probes | 4 | 0 | - | 0 | info | info |
| uring1 | del_reply | items | 1 | 1 | - | 1 | bound: == 1 | pass |
| uring1 | del_set_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | del_set_p999_ms | ms | 126.6 | 0.0881 | - | 0.222 | info | info |
| uring1 | del_set_worst_ms | ms | 126.6 | 0.0881 | - | 0.222 | info | info |
| uring1 | del_worst_ping_max_ms | ms | 199.6 | 0.125 | - | 4.64 | bound: <= 20.00 | pass |
| uring1 | del_worst_ping_ms | ms | 127.0 | 0.114 | - | 0.113 | bound: <= 20.00 | pass |
| uring1 | hgetall_cmd_ms | ms | 2,030 | 1,972 | - | 1,994 | rel: <= 2,176 (10% over 1,978, recorded 1,994 scaled by host speed 1.01x (group)) | pass |
| uring1 | hgetall_get_over_10ms | requests | 4 | 4 | - | 0 | info | info |
| uring1 | hgetall_get_p999_ms | ms | 0.469 | 0.733 | - | 2.67 | info | info |
| uring1 | hgetall_get_worst_ms | ms | 61.82 | 14.12 | - | 8.29 | info | info |
| uring1 | hgetall_probes_stalled | probes | 0 | 0 | - | 0 | info | info |
| uring1 | hgetall_reply | items | 1,000,000 | 1,000,000 | - | 1,000,000 | bound: == 1,000,000 | pass |
| uring1 | hgetall_set_over_10ms | requests | 4 | 4 | - | 0 | info | info |
| uring1 | hgetall_set_p999_ms | ms | 0.442 | 0.741 | - | 1.28 | info | info |
| uring1 | hgetall_set_worst_ms | ms | 61.76 | 14.19 | - | 8.29 | info | info |
| uring1 | hgetall_worst_ping_max_ms | ms | 62.21 | 14.91 | - | 10.27 | info | info |
| uring1 | hgetall_worst_ping_ms | ms | 61.77 | 14.20 | - | 8.28 | info | info |
| uring1 | keys_cmd_ms | ms | 135.4 | 63.56 | - | 92.20 | rel: <= 100.6 (10% over 91.44, recorded 92.20 scaled by host speed 1.01x (group))<br>vs_v1_2_2: 0.47x v1.2.2 <= 0.85x | pass<br>pass |
| uring1 | keys_get_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | keys_get_p999_ms | ms | 123.6 | 0.0841 | - | 1.07 | info | info |
| uring1 | keys_get_worst_ms | ms | 123.6 | 0.0841 | - | 1.07 | info | info |
| uring1 | keys_probes_stalled | probes | 4 | 0 | - | 0 | info | info |
| uring1 | keys_reply | items | 11,111 | 11,111 | - | 11,111 | bound: == 11,111 | pass |
| uring1 | keys_set_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | keys_set_p999_ms | ms | 123.3 | 0.098 | - | 1.11 | info | info |
| uring1 | keys_set_worst_ms | ms | 123.3 | 0.098 | - | 1.11 | info | info |
| uring1 | keys_worst_ping_max_ms | ms | 125.4 | 0.112 | - | 1.1 | bound: <= 20.00 | pass |
| uring1 | keys_worst_ping_ms | ms | 123.7 | 0.0819 | - | 1.08 | bound: <= 20.00 | pass |
| uring1 | scan_cmd_ms | ms | 274.4 | 61.01 | - | 66.11 | rel: <= 72.13 (10% over 65.57, recorded 66.11 scaled by host speed 1.01x (group)) | pass |
| uring1 | scan_get_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | scan_get_p999_ms | ms | 263.6 | 0.358 | - | 0.671 | info | info |
| uring1 | scan_get_worst_ms | ms | 263.6 | 0.358 | - | 0.671 | info | info |
| uring1 | scan_probes_stalled | probes | 4 | 0 | - | 0 | info | info |
| uring1 | scan_reply | items | 11,111 | 11,111 | - | 11,111 | info | info |
| uring1 | scan_set_over_10ms | requests | 4 | 0 | - | 0 | info | info |
| uring1 | scan_set_p999_ms | ms | 263.4 | 0.585 | - | 0.707 | info | info |
| uring1 | scan_set_worst_ms | ms | 263.4 | 0.585 | - | 0.707 | info | info |
| uring1 | scan_worst_ping_max_ms | ms | 266.3 | 0.509 | - | 1.74 | bound: <= 20.00 | pass |
| uring1 | scan_worst_ping_ms | ms | 263.3 | 0.442 | - | 0.581 | bound: <= 20.00 | pass |

## 18-mastodon-feed-fanout

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | bytes_per_member | bytes | 113.2 | 66.31 | 79.55 | 80.01 | info | info |
| default | feeds | keys | 20,000 | 20,000 | 20,000 | 20,000 | bound: == 20,000 | pass |
| default | ops_c200 | ops/s | 266,535 | 274,924 | 127,660 | 260,802 | rel: >= 234,806 (10% under 260,895, recorded 260,802 scaled by host speed 1.00x (group))<br>vs_redis: 0.46x Redis <= 0.571x<br>vs_v1_2_2: 0.97x v1.2.2 <= 1.1x | pass<br>pass<br>pass |
| default | ops_c500 | ops/s | 262,261 | 276,740 | 134,888 | 258,713 | rel: >= 232,924 (10% under 258,805, recorded 258,713 scaled by host speed 1.00x (group))<br>vs_redis: 0.49x Redis <= 0.571x<br>vs_v1_2_2: 0.95x v1.2.2 <= 1.1x | pass<br>pass<br>pass |
| default | ops_paced | ops/s | 199,933 | 199,943 | 127,475 | 199,928 | info | info |
| default | p99_ms_c200 | ms | 3.89 | 1.42 | 2.94 | 1.44 | info | info |
| default | p99_ms_c500 | ms | 5.54 | 2.91 | 7.04 | 3.39 | info | info |
| default | read_p50_ms_c200 | ms | 0.511 | 0.671 | 1.48 | 0.703 | vs_redis: 0.45x Redis <= 0.55x<br>rel: <= 0.808 (15% over 0.703)<br>vs_v1_2_2: 1.31x v1.2.2 <= 1.5x | pass<br>pass<br>pass |
| default | read_p50_ms_c500 | ms | 1.65 | 1.72 | 3.57 | 1.81 | vs_redis: 0.48x Redis <= 0.55x<br>rel: <= 2.08 (15% over 1.81)<br>vs_v1_2_2: 1.04x v1.2.2 <= 1.5x | pass<br>pass<br>pass |
| default | read_p50_ms_paced | ms | 0.535 | 0.487 | 1.46 | 0.527 | vs_v1_2_2: 0.91x v1.2.2 <= 1.15x | pass |
| default | read_p99_ms_c200 | ms | 3.9 | 1.43 | 2.96 | 1.45 | info | info |
| default | read_p99_ms_c500 | ms | 5.57 | 2.93 | 7.2 | 3.41 | info | info |
| default | read_p99_ms_paced | ms | 1.28 | 1.09 | 2.93 | 1.1 | info | info |
| default | used_memory_mib | MiB | 1,727 | 1,012 | 1,214 | 1,221 | rel: <= 1,282 (5% over 1,221)<br>ratio: gain over v1.2.2 1.71x >= 0.85x (60% of recorded 1.41x) | pass<br>pass |

## 19-hash-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| plain | bytes_per_field_10 | B | 162.4 | 65.79 | 56.76 | 65.78 | rel: <= 69.07 (5% over 65.78, +1)<br>ratio: gain over v1.2.2 2.47x >= 1.48x (60% of recorded 2.47x) | pass<br>pass |
| plain | bytes_per_field_100 | B | 129.2 | 55.21 | 51.77 | 55.21 | rel: <= 57.97 (5% over 55.21, +1)<br>ratio: gain over v1.2.2 2.34x >= 1.40x (60% of recorded 2.34x) | pass<br>pass |
| plain | bytes_per_field_1000 | B | 166.6 | 65.99 | 70.06 | 66.02 | rel: <= 69.32 (5% over 66.02, +1) | pass |
| plain | bytes_per_field_100000 | B | 128.8 | 61.77 | 76.81 | 61.77 | rel: <= 64.86 (5% over 61.77, +1) | pass |
| plain | bytes_per_field_3000000 | B | 133.3 | 61.68 | 77.91 | 61.68 | rel: <= 64.76 (5% over 61.68, +1) | pass |
| plain | bytes_per_field_3211264 | B | 128.6 | 61.35 | 76.76 | 61.37 | rel: <= 64.44 (5% over 61.37, +1) | pass |
| plain | bytes_per_field_3211265 | B | 128.6 | 69.18 | 76.76 | 69.18 | rel: <= 72.64 (5% over 69.18, +1) | pass |
| plain | encoding_10 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| plain | encoding_100 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| plain | encoding_1000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| plain | encoding_100000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| plain | encoding_3000000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| plain | encoding_3211264 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| plain | encoding_3211265 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| plain | load_100000_s | s | 2.37 | 2.26 | 2.48 | 2.26 | info | info |
| plain | load_1000_s | s | 2.32 | 2.2 | 3.05 | 2.19 | info | info |
| plain | load_100_s | s | 2.31 | 2.16 | 2.25 | 2.18 | info | info |
| plain | load_10_s | s | 2.67 | 2.51 | 2.56 | 2.53 | info | info |
| plain | load_3000000_s | s | 7.72 | 6.96 | 8.07 | 6.99 | info | info |
| plain | load_3211264_s | s | 8.23 | 7.47 | 8.66 | 7.45 | info | info |
| plain | load_3211265_s | s | 8.36 | 7.44 | 8.66 | 7.48 | info | info |
| small-table | encoding_small_table | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| small-table | load_small_table_s | s | 3.36 | 3.24 | 3.42 | 3.35 | info | info |
| small-table | memory_usage_small_table | B | 2,629 | 2,235 | 2,433 | 2,235 | info | info |
| small-table | rss_per_key_small_table | B | 2,893 | 2,272 | 2,498 | 2,272 | rel: <= 2,499 (10% over 2,272, +1) | pass |
| small-table | used_per_key_small_table | B | 2,630 | 2,236 | 2,415 | 2,236 | rel: <= 2,258 (1% over 2,236, +1) | pass |
| ttl | bytes_per_field_10 | B | 192.2 | 92.41 | 72.14 | 92.41 | rel: <= 97.03 (5% over 92.41, +1)<br>ratio: gain over v1.2.2 2.08x >= 1.25x (60% of recorded 2.08x) | pass<br>pass |
| ttl | bytes_per_field_100 | B | 131.5 | 57.23 | 62.26 | 57.23 | rel: <= 60.09 (5% over 57.23, +1)<br>ratio: gain over v1.2.2 2.30x >= 1.38x (60% of recorded 2.30x) | pass<br>pass |
| ttl | bytes_per_field_1000 | B | 166.9 | 66.21 | 69.98 | 66.21 | rel: <= 69.52 (5% over 66.21, +1) | pass |
| ttl | bytes_per_field_100000 | B | 128.9 | 61.77 | 76.80 | 61.77 | rel: <= 64.86 (5% over 61.77, +1) | pass |
| ttl | bytes_per_field_3000000 | B | 133.3 | 61.68 | 77.90 | 61.68 | rel: <= 64.76 (5% over 61.68, +1) | pass |
| ttl | bytes_per_field_3211264 | B | 128.6 | 61.35 | 76.75 | 61.35 | rel: <= 64.42 (5% over 61.35, +1) | pass |
| ttl | bytes_per_field_3211265 | B | 128.6 | 69.18 | 76.75 | 69.18 | rel: <= 72.64 (5% over 69.18, +1) | pass |
| ttl | encoding_10 | code | 4 | 4 | 4 | 4 | bound: == 4 | pass |
| ttl | encoding_100 | code | 4 | 4 | 4 | 4 | bound: == 4 | pass |
| ttl | encoding_1000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| ttl | encoding_100000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| ttl | encoding_3000000 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| ttl | encoding_3211264 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| ttl | encoding_3211265 | code | 3 | 3 | 3 | 3 | bound: == 3 | pass |
| ttl | load_100000_s | s | 2.38 | 2.26 | 2.45 | 2.34 | info | info |
| ttl | load_1000_s | s | 2.34 | 2.22 | 3.1 | 2.28 | info | info |
| ttl | load_100_s | s | 2.43 | 2.26 | 2.37 | 2.34 | info | info |
| ttl | load_10_s | s | 3.53 | 3.47 | 3.39 | 3.63 | info | info |
| ttl | load_3000000_s | s | 7.72 | 6.98 | 8.06 | 7.23 | info | info |
| ttl | load_3211264_s | s | 8.28 | 7.48 | 8.65 | 7.71 | info | info |
| ttl | load_3211265_s | s | 8.22 | 7.39 | 8.63 | 7.77 | info | info |

## 20-envoy-ratelimit

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | ops_c200 | ops/s | 567,666 | 615,571 | 293,733 | 564,750 | rel: >= 519,570 (10% under 577,300, recorded 564,750 scaled by host speed 1.02x (host))<br>vs_redis: 0.48x Redis <= 0.556x<br>vs_v1_2_2: 0.92x v1.2.2 <= 1.08x | pass<br>pass<br>pass |
| default | ops_c500 | ops/s | 552,062 | 590,608 | 297,633 | 545,100 | rel: >= 501,492 (10% under 557,213, recorded 545,100 scaled by host speed 1.02x (host))<br>vs_redis: 0.50x Redis <= 0.556x<br>vs_v1_2_2: 0.93x v1.2.2 <= 1.08x | pass<br>pass<br>pass |
| default | p99_ms_c200 | ms | 1.03 | 0.951 | 2.65 | 1.05 | info | info |
| default | p99_ms_c500 | ms | 2.67 | 2.53 | 6.53 | 2.75 | info | info |

## 31-zset-memory

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| float | bytes_per_member_10 | B | 118.8 | 37.59 | 27.96 | 37.58 | rel: <= 39.46 (5% over 37.58, +1)<br>ratio: gain over v1.2.2 3.16x >= 1.90x (60% of recorded 3.16x) | pass<br>pass |
| float | bytes_per_member_100 | B | 116.4 | 27.31 | 26.16 | 27.31 | rel: <= 28.67 (5% over 27.31, +1)<br>ratio: gain over v1.2.2 4.26x >= 2.56x (60% of recorded 4.26x) | pass<br>pass |
| float | bytes_per_member_1000 | B | 132.5 | 64.66 | 68.01 | 76.39 | rel: <= 80.21 (5% over 76.39, +1)<br>ratio: gain over v1.2.2 2.05x >= 1.04x (60% of recorded 1.73x) | pass<br>pass |
| float | bytes_per_member_100000 | B | 113.7 | 58.09 | 74.16 | 72.05 | rel: <= 75.66 (5% over 72.05, +1)<br>ratio: gain over v1.2.2 1.96x >= 0.95x (60% of recorded 1.58x) | pass<br>pass |
| float | bytes_per_member_128 | B | 131.7 | 26.96 | 24.42 | 26.96 | rel: <= 28.31 (5% over 26.96, +1)<br>ratio: gain over v1.2.2 4.89x >= 2.93x (60% of recorded 4.89x) | pass<br>pass |
| float | bytes_per_member_129 | B | 130.9 | 75.58 | 78.94 | 79.12 | rel: <= 83.08 (5% over 79.12, +1)<br>ratio: gain over v1.2.2 1.73x >= 0.99x (60% of recorded 1.65x) | pass<br>pass |
| float | bytes_per_member_3000000 | B | 115.9 | 57.97 | 75.23 | 71.94 | rel: <= 75.54 (5% over 71.94, +1)<br>ratio: gain over v1.2.2 2.00x >= 0.97x (60% of recorded 1.61x) | pass<br>pass |
| float | encoding_10 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| float | encoding_100 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| float | encoding_1000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| float | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| float | encoding_128 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| float | encoding_129 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| float | encoding_3000000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| float | load_100000_s | s | 2.24 | 2.23 | 2.5 | 2.31 | info | info |
| float | load_1000_s | s | 2.2 | 2.15 | 2.28 | 2.23 | info | info |
| float | load_100_s | s | 2.18 | 2.11 | 3.71 | 2.13 | info | info |
| float | load_10_s | s | 2.54 | 2.46 | 2.73 | 2.72 | info | info |
| float | load_128_s | s | 2.16 | 2.11 | 4.11 | 2.15 | info | info |
| float | load_129_s | s | 2.17 | 2.15 | 2.23 | 2.26 | info | info |
| float | load_3000000_s | s | 7.25 | 7.04 | 8.36 | 7.43 | info | info |
| int | bytes_per_member_10 | B | 118.8 | 29.59 | 24.76 | 29.58 | rel: <= 31.06 (5% over 29.58, +1)<br>ratio: gain over v1.2.2 4.01x >= 2.41x (60% of recorded 4.02x) | pass<br>pass |
| int | bytes_per_member_100 | B | 116.4 | 19.31 | 21.04 | 19.31 | rel: <= 20.31 (5% over 19.31, +1)<br>ratio: gain over v1.2.2 6.03x >= 3.62x (60% of recorded 6.03x) | pass<br>pass |
| int | bytes_per_member_1000 | B | 132.5 | 64.67 | 68.02 | 76.40 | rel: <= 80.22 (5% over 76.40, +1)<br>ratio: gain over v1.2.2 2.05x >= 1.04x (60% of recorded 1.73x) | pass<br>pass |
| int | bytes_per_member_100000 | B | 113.7 | 58.09 | 74.15 | 72.05 | rel: <= 75.66 (5% over 72.05, +1)<br>ratio: gain over v1.2.2 1.96x >= 0.95x (60% of recorded 1.58x) | pass<br>pass |
| int | bytes_per_member_128 | B | 131.7 | 18.96 | 20.42 | 18.96 | rel: <= 19.96 (5% over 18.96, +1)<br>ratio: gain over v1.2.2 6.95x >= 4.17x (60% of recorded 6.95x) | pass<br>pass |
| int | bytes_per_member_129 | B | 130.9 | 75.59 | 78.69 | 79.13 | rel: <= 83.08 (5% over 79.13, +1)<br>ratio: gain over v1.2.2 1.73x >= 0.99x (60% of recorded 1.65x) | pass<br>pass |
| int | bytes_per_member_3000000 | B | 115.9 | 57.97 | 75.24 | 71.96 | rel: <= 75.56 (5% over 71.96, +1)<br>ratio: gain over v1.2.2 2.00x >= 0.97x (60% of recorded 1.61x) | pass<br>pass |
| int | encoding_10 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| int | encoding_100 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| int | encoding_1000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| int | encoding_100000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| int | encoding_128 | code | 2 | 2 | 2 | 2 | bound: == 2 | pass |
| int | encoding_129 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| int | encoding_3000000 | code | 5 | 5 | 5 | 5 | bound: == 5 | pass |
| int | load_100000_s | s | 2.23 | 2.23 | 2.48 | 2.43 | info | info |
| int | load_1000_s | s | 2.2 | 2.15 | 2.26 | 2.25 | info | info |
| int | load_100_s | s | 2.15 | 2.11 | 3.2 | 2.3 | info | info |
| int | load_10_s | s | 2.52 | 2.42 | 2.57 | 2.5 | info | info |
| int | load_128_s | s | 2.15 | 2.09 | 3.47 | 2.13 | info | info |
| int | load_129_s | s | 2.15 | 2.15 | 2.2 | 2.37 | info | info |
| int | load_3000000_s | s | 7.24 | 6.98 | 8.26 | 8.63 | info | info |

## 36-litellm-ratelimit

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | keys_without_ttl | keys | 0 | 0 | 0 | 0 | bound: <= 0 | pass |
| default | parallel_key_team_ops_c200 | ops/s | 33,249 | 116,357 | 52,059 | 117,500 | rel: >= 106,636 (10% under 118,484, recorded 117,500 scaled by host speed 1.01x (group))<br>vs_redis: 0.45x Redis <= 0.625x | pass<br>pass |
| default | parallel_key_team_ops_c500 | ops/s | 33,625 | 117,686 | 50,471 | 119,404 | rel: >= 108,364 (10% under 120,404, recorded 119,404 scaled by host speed 1.01x (group))<br>vs_redis: 0.43x Redis <= 0.625x | pass<br>pass |
| default | parallel_key_team_p99_ms_c200 | ms | 6.94 | 1.9 | 7.49 | 1.85 | info | info |
| default | parallel_key_team_p99_ms_c500 | ms | 16.25 | 4.58 | 18.82 | 4.51 | info | info |
| default | request_mix_ops_c200 | ops/s | 76,385 | 229,533 | 92,622 | 232,043 | rel: >= 210,588 (10% under 233,987, recorded 232,043 scaled by host speed 1.01x (group))<br>vs_redis: 0.40x Redis <= 0.588x | pass<br>pass |
| default | request_mix_ops_c500 | ops/s | 74,294 | 231,991 | 88,290 | 234,294 | rel: >= 212,631 (10% under 236,256, recorded 234,294 scaled by host speed 1.01x (group))<br>vs_redis: 0.38x Redis <= 0.588x | pass<br>pass |
| default | request_mix_p99_ms_c200 | ms | 7.9 | 1.5 | 4.25 | 1.41 | info | info |
| default | request_mix_p99_ms_c500 | ms | 19.58 | 3.87 | 11.39 | 3.63 | info | info |
| default | rpm_key_ops_c200 | ops/s | 183,222 | 223,929 | 85,538 | 224,614 | rel: >= 203,846 (10% under 226,495, recorded 224,614 scaled by host speed 1.01x (group))<br>vs_redis: 0.38x Redis <= 0.556x | pass<br>pass |
| default | rpm_key_ops_c500 | ops/s | 185,104 | 227,013 | 85,140 | 225,923 | rel: >= 205,034 (10% under 227,815, recorded 225,923 scaled by host speed 1.01x (group))<br>vs_redis: 0.38x Redis <= 0.556x | pass<br>pass |
| default | rpm_key_p99_ms_c200 | ms | 1.22 | 1.02 | 4.58 | 1.07 | info | info |
| default | rpm_key_p99_ms_c500 | ms | 2.96 | 2.45 | 11.26 | 2.73 | info | info |
| default | rpm_key_team_ops_c200 | ops/s | 61,311 | 165,520 | 69,181 | 167,294 | rel: >= 151,826 (10% under 168,695, recorded 167,294 scaled by host speed 1.01x (group))<br>vs_redis: 0.42x Redis <= 0.588x | pass<br>pass |
| default | rpm_key_team_ops_c500 | ops/s | 59,173 | 166,248 | 66,603 | 166,639 | rel: >= 151,231 (10% under 168,034, recorded 166,639 scaled by host speed 1.01x (group))<br>vs_redis: 0.40x Redis <= 0.588x | pass<br>pass |
| default | rpm_key_team_p99_ms_c200 | ms | 3.62 | 1.36 | 5.63 | 1.36 | info | info |
| default | rpm_key_team_p99_ms_c500 | ms | 12.03 | 3.65 | 14.59 | 3.73 | info | info |
| default | tpm_key_team_ops_c200 | ops/s | 40,192 | 118,734 | 47,547 | 119,169 | rel: >= 108,151 (10% under 120,168, recorded 119,169 scaled by host speed 1.01x (group))<br>vs_redis: 0.40x Redis <= 0.588x | pass<br>pass |
| default | tpm_key_team_ops_c500 | ops/s | 42,225 | 119,392 | 46,159 | 121,206 | rel: >= 109,999 (10% under 122,221, recorded 121,206 scaled by host speed 1.01x (group))<br>vs_redis: 0.39x Redis <= 0.588x | pass<br>pass |
| default | tpm_key_team_p99_ms_c200 | ms | 5.54 | 1.84 | 8.16 | 1.85 | info | info |
| default | tpm_key_team_p99_ms_c500 | ms | 13.18 | 4.61 | 20.73 | 4.51 | info | info |

## 38-centrifuge-history

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | list_add_many_per_s | calls/s | 44,417 | 58,464 | 59,097 | 64,365 | rel: >= 57,770 (10% under 64,189, recorded 64,365 scaled by host speed 1.00x (group)) | pass |
| default | list_add_one_per_s | calls/s | 44,285 | 59,020 | 59,570 | 64,933 | rel: >= 58,279 (10% under 64,755, recorded 64,933 scaled by host speed 1.00x (group)) | pass |
| default | list_read_many_per_s | calls/s | 52,519 | 82,573 | 69,727 | 89,763 | rel: >= 80,566 (10% under 89,518, recorded 89,763 scaled by host speed 1.00x (group)) | pass |
| default | list_read_one_per_s | calls/s | 53,702 | 82,997 | 70,428 | 90,646 | rel: >= 81,358 (10% under 90,398, recorded 90,646 scaled by host speed 1.00x (group)) | pass |
| default | stream_add_many_per_s | calls/s | 41,591 | 55,839 | 47,547 | 60,590 | rel: >= 54,382 (10% under 60,424, recorded 60,590 scaled by host speed 1.00x (group)) | pass |
| default | stream_add_one_per_s | calls/s | 42,919 | 55,784 | 48,298 | 60,689 | rel: >= 54,470 (10% under 60,523, recorded 60,689 scaled by host speed 1.00x (group)) | pass |
| default | xrange_many_per_s | calls/s | 25,888 | 59,508 | 44,267 | 63,821 | rel: >= 57,281 (10% under 63,646, recorded 63,821 scaled by host speed 1.00x (group)) | pass |
| default | xrange_one_per_s | calls/s | 26,123 | 59,745 | 44,424 | 63,780 | rel: >= 57,245 (10% under 63,605, recorded 63,780 scaled by host speed 1.00x (group)) | pass |
| default | xrevrange_many_per_s | calls/s | 26,419 | 59,327 | 43,764 | 63,707 | rel: >= 57,179 (10% under 63,532, recorded 63,707 scaled by host speed 1.00x (group)) | pass |
| default | xrevrange_one_per_s | calls/s | 27,332 | 59,823 | 44,056 | 63,505 | rel: >= 56,998 (10% under 63,331, recorded 63,505 scaled by host speed 1.00x (group)) | pass |
| threads4 | list_add_many_per_s | calls/s | 46,897 | 63,037 | 59,154 | 64,360 | rel: >= 57,436 (10% under 63,818, recorded 64,360 scaled by host speed 0.99x (group)) | pass |
| threads4 | list_add_one_per_s | calls/s | 47,661 | 63,996 | 60,231 | 64,787 | rel: >= 57,816 (10% under 64,240, recorded 64,787 scaled by host speed 0.99x (group)) | pass |
| threads4 | list_read_many_per_s | calls/s | 56,749 | 88,497 | 69,859 | 89,624 | rel: >= 79,982 (10% under 88,868, recorded 89,624 scaled by host speed 0.99x (group)) | pass |
| threads4 | list_read_one_per_s | calls/s | 56,701 | 89,169 | 69,949 | 89,833 | rel: >= 80,167 (10% under 89,075, recorded 89,833 scaled by host speed 0.99x (group)) | pass |
| threads4 | stream_add_many_per_s | calls/s | 45,037 | 59,771 | 47,798 | 60,703 | rel: >= 54,172 (10% under 60,191, recorded 60,703 scaled by host speed 0.99x (group)) | pass |
| threads4 | stream_add_one_per_s | calls/s | 45,186 | 59,937 | 48,424 | 61,294 | rel: >= 54,700 (10% under 60,777, recorded 61,294 scaled by host speed 0.99x (group)) | pass |
| threads4 | xrange_many_per_s | calls/s | 26,673 | 62,887 | 43,939 | 63,413 | rel: >= 56,590 (10% under 62,878, recorded 63,413 scaled by host speed 0.99x (group)) | pass |
| threads4 | xrange_one_per_s | calls/s | 26,871 | 63,547 | 44,232 | 63,790 | rel: >= 56,927 (10% under 63,252, recorded 63,790 scaled by host speed 0.99x (group)) | pass |
| threads4 | xrevrange_many_per_s | calls/s | 27,005 | 62,901 | 43,369 | 63,745 | rel: >= 56,887 (10% under 63,207, recorded 63,745 scaled by host speed 0.99x (group)) | pass |
| threads4 | xrevrange_one_per_s | calls/s | 26,700 | 63,198 | 43,719 | 63,809 | rel: >= 56,944 (10% under 63,271, recorded 63,809 scaled by host speed 0.99x (group)) | pass |

## 39-bgsave-strings

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| mixed | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| mixed | bgsave_s | s | 6.45 | 6.5 | 6.62 | 6.4 | info | info |
| mixed | fits_1_5gib | bool | 0 | 0 | 0 | 0 | info | info |
| mixed | idle_mib | MiB | 1,060 | 1,067 | 1,146 | 1,062 | rel: <= 1,115 (5% over 1,062) | pass |
| mixed | peak_mib | MiB | 2,215 | 1,614 | 1,835 | 2,176 | vs_redis: 0.88x Redis <= 1.3x<br>rel: <= 2,502 (15% over 2,176) | pass<br>pass |
| mixed | peak_x_idle | x | 2.09 | 1.51 | 1.6 | 2.05 | info | info |
| mixed | writes | SETs | 1,024,960 | 1,122,680 | 969,440 | 947,920 | info | info |
| small64 | bgsave_ok | bool | 1 | 1 | 1 | 1 | bound: >= 1 | pass |
| small64 | bgsave_s | s | 5.49 | 6.35 | 11.55 | 6.65 | info | info |
| small64 | fits_1_5gib | bool | 1 | 1 | 0 | 1 | bound: >= 1 | pass |
| small64 | idle_mib | MiB | 1,074 | 1,075 | 1,261 | 1,076 | rel: <= 1,129 (5% over 1,076) | pass |
| small64 | peak_mib | MiB | 1,165 | 1,166 | 2,331 | 1,165 | vs_redis: 0.50x Redis <= 0.6x<br>bound: <= 1,536<br>rel: <= 1,339 (15% over 1,165) | pass<br>pass<br>pass |
| small64 | peak_x_idle | x | 1.09 | 1.08 | 1.85 | 1.08 | info | info |
| small64 | writes | SETs | 1,368,320 | 1,522,240 | 2,451,320 | 1,484,880 | info | info |

## 40-wp-object-cache

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| d2048 | bytes_per_key | B | 2,131 | 2,115 | 2,614 | 2,131 | info | info |
| d2048 | get_p50_ms | ms | 0.183 | 0.167 | 0.711 | 0.183 | info | info |
| d2048 | get_p99_ms | ms | 0.263 | 0.247 | 1.43 | 0.279 | info | info |
| d2048 | get_rps | ops/s | 296,165 | 333,222 | 133,298 | 296,165 | rel: >= 272,472 (10% under 302,746, recorded 296,165 scaled by host speed 1.02x (host))<br>vs_redis: 0.40x Redis <= 0.769x | pass<br>pass |
| d2048 | keys | keys | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | info | info |
| d2048 | rss_mib | MiB | 2,052 | 2,034 | 2,531 | 2,055 | vs_redis: 0.80x Redis <= 1x<br>rel: <= 2,158 (5% over 2,055) | pass<br>pass |
| d2048 | set_p50_ms | ms | 0.183 | 0.167 | 0.671 | 0.183 | info | info |
| d2048 | set_p99_ms | ms | 0.263 | 0.247 | 1.36 | 0.279 | info | info |
| d2048 | set_rps | ops/s | 285,388 | 333,111 | 133,298 | 285,551 | rel: >= 262,707 (10% under 291,897, recorded 285,551 scaled by host speed 1.02x (host)) | pass |
| d2048 | used_memory_mib | MiB | 2,034 | 2,018 | 2,494 | 2,034 | info | info |
| d512 | bytes_per_key | B | 562.9 | 562.9 | 694.1 | 562.9 | info | info |
| d512 | get_p50_ms | ms | 0.175 | 0.159 | 0.639 | 0.183 | info | info |
| d512 | get_p99_ms | ms | 0.255 | 0.239 | 1.29 | 0.271 | info | info |
| d512 | get_rps | ops/s | 307,550 | 333,222 | 148,126 | 296,209 | rel: >= 272,512 (10% under 302,791, recorded 296,209 scaled by host speed 1.02x (host)) | pass |
| d512 | keys | keys | 1,000,000 | 1,000,000 | 1,000,000 | 1,000,000 | info | info |
| d512 | rss_mib | MiB | 554.3 | 555.1 | 687.5 | 554.7 | vs_redis: 0.81x Redis <= 1x<br>rel: <= 582.5 (5% over 554.7) | pass<br>pass |
| d512 | set_p50_ms | ms | 0.175 | 0.159 | 0.655 | 0.183 | info | info |
| d512 | set_p99_ms | ms | 0.255 | 0.247 | 1.32 | 0.279 | info | info |
| d512 | set_rps | ops/s | 285,551 | 333,111 | 142,816 | 285,551 | rel: >= 262,707 (10% under 291,897, recorded 285,551 scaled by host speed 1.02x (host)) | pass |
| d512 | used_memory_mib | MiB | 538.4 | 538.4 | 662.8 | 538.4 | info | info |

## 41-ft-hnsw-vs-redis

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| d384 | build_docs_per_s | docs/s | 1,640 | 7,830 | 7,366 | 8,199 | rel: >= 7,379 (10% under 8,199, host speed 1.00x (own-capped))<br>vs_redis: 0.94x Redis <= 1.05x | pass<br>pass |
| d384 | narrow_default_qps | q/s | 2,996 | 2,461 | 1,929 | 3,204 | rel: >= 2,368 (10% under 2,631, recorded 3,204 scaled by host speed 0.82x (group))<br>vs_redis: 0.78x Redis <= 1x | pass<br>pass |
| d384 | narrow_default_recall_at_10 | ratio | 1 | 1 | 1 | 1 | rel: >= 0.98 (2% under 1) | pass |
| d384 | none_default_qps | q/s | 2,784 | 3,374 | 4,631 | 3,301 | rel: >= 2,439 (10% under 2,710, recorded 3,301 scaled by host speed 0.82x (group))<br>vs_redis: 1.37x Redis <= 2.2x | pass<br>pass |
| d384 | none_default_recall_at_10 | ratio | 0.378 | 0.378 | 0.109 | 0.372 | rel: >= 0.364 (2% under 0.372)<br>vs_redis: 0.29x Redis <= 1x | pass<br>pass |
| d384 | none_ef100_qps | q/s | 1,793 | 2,087 | 1,871 | 2,229 | rel: >= 1,647 (10% under 1,830, recorded 2,229 scaled by host speed 0.82x (group))<br>vs_redis: 0.90x Redis <= 1.1x | pass<br>pass |
| d384 | none_ef100_recall_at_10 | ratio | 0.529 | 0.528 | 0.469 | 0.525 | rel: >= 0.515 (2% under 0.525)<br>vs_redis: 0.89x Redis <= 1x | pass<br>pass |
| d384 | none_ef200_qps | q/s | 1,091 | 1,365 | 1,185 | 1,364 | rel: >= 1,008 (10% under 1,120, recorded 1,364 scaled by host speed 0.82x (group))<br>vs_redis: 0.87x Redis <= 1.1x | pass<br>pass |
| d384 | none_ef200_recall_at_10 | ratio | 0.683 | 0.681 | 0.626 | 0.681 | rel: >= 0.667 (2% under 0.681)<br>vs_redis: 0.92x Redis <= 1x | pass<br>pass |
| d384 | none_ef50_qps | q/s | 2,837 | 3,532 | 3,006 | 3,213 | rel: >= 2,374 (10% under 2,638, recorded 3,213 scaled by host speed 0.82x (group))<br>vs_redis: 0.85x Redis <= 1.1x | pass<br>pass |
| d384 | none_ef50_recall_at_10 | ratio | 0.378 | 0.378 | 0.332 | 0.372 | rel: >= 0.364 (2% under 0.372)<br>vs_redis: 0.88x Redis <= 1x | pass<br>pass |
| d384 | peak_rss_mib | MiB | 212.6 | 208.3 | 240.2 | 216.0 | rel: <= 226.8 (5% over 216.0)<br>vs_redis: 0.87x Redis <= 1x | pass<br>pass |
| d384 | wide_default_qps | q/s | 1,734 | 2,034 | 2,421 | 1,959 | rel: >= 1,447 (10% under 1,608, recorded 1,959 scaled by host speed 0.82x (group))<br>vs_redis: 1.19x Redis <= 1.8x | pass<br>pass |
| d384 | wide_default_recall_at_10 | ratio | 0.494 | 0.494 | 0.185 | 0.493 | rel: >= 0.483 (2% under 0.493)<br>vs_redis: 0.37x Redis <= 1x | pass<br>pass |
| d384 | wide_ef100_qps | q/s | 1,091 | 1,199 | 1,215 | 1,283 | rel: >= 947.8 (10% under 1,053, recorded 1,283 scaled by host speed 0.82x (group))<br>vs_redis: 1.01x Redis <= 1.2x | pass<br>pass |
| d384 | wide_ef100_recall_at_10 | ratio | 0.651 | 0.65 | 0.467 | 0.649 | rel: >= 0.636 (2% under 0.649)<br>vs_redis: 0.72x Redis <= 1x | pass<br>pass |
| d384 | wide_ef50_qps | q/s | 1,463 | 1,823 | 1,567 | 2,026 | rel: >= 1,497 (10% under 1,664, recorded 2,026 scaled by host speed 0.82x (group))<br>vs_redis: 0.86x Redis <= 1.2x | pass<br>pass |
| d384 | wide_ef50_recall_at_10 | ratio | 0.494 | 0.494 | 0.344 | 0.493 | rel: >= 0.483 (2% under 0.493)<br>vs_redis: 0.70x Redis <= 1x | pass<br>pass |
| d64 | build_docs_per_s | docs/s | 2,538 | 16,082 | 15,879 | 15,276 | rel: >= 13,100 (10% under 14,556, recorded 15,276 scaled by host speed 0.95x (group))<br>vs_redis: 0.99x Redis <= 1.15x | pass<br>pass |
| d64 | knn_max_ms_beside_writes | ms | 1.59 | 1.12 | 67.26 | 4.96 | info | info |
| d64 | knn_p99_ms_beside_writes | ms | 0.313 | 0.234 | 0.399 | 0.278 | rel: <= 0.478 (50% over 0.278, +0.2) | pass |
| d64 | narrow_default_qps | q/s | 1,097 | 1,222 | 921.8 | 1,297 | rel: >= 1,113 (10% under 1,236, recorded 1,297 scaled by host speed 0.95x (group))<br>vs_redis: 0.75x Redis <= 1x | pass<br>pass |
| d64 | narrow_default_recall_at_10 | ratio | 1 | 1 | 1 | 1 | rel: >= 0.98 (2% under 1) | pass |
| d64 | none_default_qps | q/s | 4,939 | 5,132 | 5,859 | 5,073 | rel: >= 4,350 (10% under 4,834, recorded 5,073 scaled by host speed 0.95x (group))<br>vs_redis: 1.14x Redis <= 2.2x | pass<br>pass |
| d64 | none_default_recall_at_10 | ratio | 0.506 | 0.499 | 0.156 | 0.502 | rel: >= 0.492 (2% under 0.502)<br>vs_redis: 0.31x Redis <= 1x | pass<br>pass |
| d64 | none_ef100_qps | q/s | 3,281 | 3,814 | 2,583 | 3,395 | rel: >= 2,912 (10% under 3,235, recorded 3,395 scaled by host speed 0.95x (group))<br>vs_redis: 0.68x Redis <= 1.1x | pass<br>pass |
| d64 | none_ef100_recall_at_10 | ratio | 0.67 | 0.661 | 0.594 | 0.667 | rel: >= 0.654 (2% under 0.667)<br>vs_redis: 0.90x Redis <= 1x | pass<br>pass |
| d64 | none_ef200_qps | q/s | 2,060 | 2,399 | 1,740 | 2,006 | rel: >= 1,720 (10% under 1,911, recorded 2,006 scaled by host speed 0.95x (group))<br>vs_redis: 0.73x Redis <= 1.1x | pass<br>pass |
| d64 | none_ef200_recall_at_10 | ratio | 0.815 | 0.812 | 0.757 | 0.815 | rel: >= 0.799 (2% under 0.815)<br>vs_redis: 0.93x Redis <= 1x | pass<br>pass |
| d64 | none_ef50_qps | q/s | 4,812 | 5,593 | 3,576 | 5,133 | rel: >= 4,402 (10% under 4,891, recorded 5,133 scaled by host speed 0.95x (group))<br>vs_redis: 0.64x Redis <= 1.1x | pass<br>pass |
| d64 | none_ef50_recall_at_10 | ratio | 0.506 | 0.499 | 0.433 | 0.502 | rel: >= 0.492 (2% under 0.502)<br>vs_redis: 0.87x Redis <= 1x | pass<br>pass |
| d64 | peak_rss_mib | MiB | 318.3 | 275.7 | 361.7 | 315.2 | rel: <= 331.0 (5% over 315.2)<br>vs_redis: 0.76x Redis <= 1x | pass<br>pass |
| d64 | wide_default_qps | q/s | 1,896 | 2,384 | 1,914 | 2,302 | rel: >= 1,974 (10% under 2,194, recorded 2,302 scaled by host speed 0.95x (group))<br>vs_redis: 0.80x Redis <= 1.8x | pass<br>pass |
| d64 | wide_default_recall_at_10 | ratio | 0.632 | 0.624 | 0.245 | 0.627 | rel: >= 0.614 (2% under 0.627)<br>vs_redis: 0.39x Redis <= 1x | pass<br>pass |
| d64 | wide_ef100_qps | q/s | 1,268 | 1,679 | 1,282 | 1,562 | rel: >= 1,340 (10% under 1,488, recorded 1,562 scaled by host speed 0.95x (group))<br>vs_redis: 0.76x Redis <= 1.2x | pass<br>pass |
| d64 | wide_ef100_recall_at_10 | ratio | 0.785 | 0.787 | 0.577 | 0.784 | rel: >= 0.768 (2% under 0.784)<br>vs_redis: 0.73x Redis <= 1x | pass<br>pass |
| d64 | wide_ef50_qps | q/s | 1,867 | 2,358 | 1,519 | 2,302 | rel: >= 1,974 (10% under 2,194, recorded 2,302 scaled by host speed 0.95x (group))<br>vs_redis: 0.64x Redis <= 1.2x | pass<br>pass |
| d64 | wide_ef50_recall_at_10 | ratio | 0.632 | 0.624 | 0.423 | 0.627 | rel: >= 0.614 (2% under 0.627)<br>vs_redis: 0.68x Redis <= 1x | pass<br>pass |

## 44-vector-sets-hnsw

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| glove100_100k | bytes_per_vector | B | 495.8 | 547.9 | 869.3 | 547.9 | rel: <= 575.3 (5% over 547.9) | pass |
| glove100_100k | graph_ready_s | s | 0.0001 | 0.106 | 0.0001 | 0.21 | info | info |
| glove100_100k | recall_at_10 | ratio | 1 | 0.895 | 0.873 | 0.896 | rel: >= 0.878 (2% under 0.896)<br>vs_redis: 0.98x Redis <= 1.0101x | pass<br>pass |
| glove100_100k | vadd_per_s | VADD/s | 296,588 | 15,535 | 2,585 | 13,500 | rel: >= 12,990 (10% under 14,434, recorded 13,500 scaled by host speed 1.07x (group)) | pass |
| glove100_100k | vsim_p50_ms_c1 | ms | 11.04 | 0.284 | 0.507 | 0.347 | info | info |
| glove100_100k | vsim_p50_ms_c50 | ms | 145.8 | 2.92 | 6.48 | 3.56 | info | info |
| glove100_100k | vsim_p50_ms_c8 | ms | 23.04 | 0.518 | 1.08 | 0.628 | info | info |
| glove100_100k | vsim_p99_ms_c1 | ms | 12.27 | 0.335 | 0.733 | 0.454 | info | info |
| glove100_100k | vsim_p99_ms_c50 | ms | 158.0 | 3.47 | 11.42 | 4.21 | info | info |
| glove100_100k | vsim_p99_ms_c8 | ms | 36.34 | 0.89 | 2.13 | 1.07 | info | info |
| glove100_100k | vsim_qps_c1 | q/s | 90.41 | 3,521 | 1,940 | 2,815 | rel: >= 2,558 (15% under 3,009, recorded 2,815 scaled by host speed 1.07x (group))<br>vs_redis: 0.55x Redis <= 1.2x | pass<br>pass |
| glove100_100k | vsim_qps_c50 | q/s | 339.7 | 17,037 | 7,543 | 14,211 | rel: >= 12,915 (15% under 15,194, recorded 14,211 scaled by host speed 1.07x (group))<br>vs_redis: 0.44x Redis <= 1.15x | pass<br>pass |
| glove100_100k | vsim_qps_c8 | q/s | 346.4 | 14,363 | 6,938 | 12,097 | rel: >= 10,994 (15% under 12,934, recorded 12,097 scaled by host speed 1.07x (group))<br>vs_redis: 0.48x Redis <= 1.15x | pass<br>pass |
| laion768_100k | bytes_per_vector | B | 3,168 | 1,254 | 1,526 | 1,253 | rel: <= 1,316 (5% over 1,253) | pass |
| laion768_100k | graph_ready_s | s | 0.0001 | 0.313 | 0.0001 | 0.365 | info | info |
| laion768_100k | recall_at_10 | ratio | 0.998 | 0.971 | 0.965 | 0.969 | rel: >= 0.95 (2% under 0.969)<br>vs_redis: 0.99x Redis <= 1.0101x | pass<br>pass |
| laion768_100k | vadd_per_s | VADD/s | 132,331 | 12,299 | 1,850 | 9,848 | rel: >= 9,200 (10% under 10,223, recorded 9,848 scaled by host speed 1.04x (group)) | pass |
| laion768_100k | vsim_p50_ms_c1 | ms | 38.85 | 0.414 | 0.636 | 0.492 | info | info |
| laion768_100k | vsim_p50_ms_c50 | ms | 482.8 | 4.31 | 7.22 | 5.28 | info | info |
| laion768_100k | vsim_p50_ms_c8 | ms | 77.72 | 0.757 | 1.21 | 0.909 | info | info |
| laion768_100k | vsim_p99_ms_c1 | ms | 41.39 | 0.553 | 0.844 | 0.629 | info | info |
| laion768_100k | vsim_p99_ms_c50 | ms | 1,095 | 5.02 | 12.86 | 6.27 | info | info |
| laion768_100k | vsim_p99_ms_c8 | ms | 120.2 | 1.26 | 2.41 | 1.61 | info | info |
| laion768_100k | vsim_qps_c1 | q/s | 25.62 | 2,406 | 1,572 | 2,052 | rel: >= 1,810 (15% under 2,130, recorded 2,052 scaled by host speed 1.04x (group))<br>vs_redis: 0.65x Redis <= 1.2x | pass<br>pass |
| laion768_100k | vsim_qps_c50 | q/s | 99.86 | 11,587 | 6,772 | 9,493 | rel: >= 8,376 (15% under 9,855, recorded 9,493 scaled by host speed 1.04x (group))<br>vs_redis: 0.58x Redis <= 1.15x | pass<br>pass |
| laion768_100k | vsim_qps_c8 | q/s | 102.2 | 10,169 | 6,096 | 8,305 | rel: >= 7,328 (15% under 8,621, recorded 8,305 scaled by host speed 1.04x (group))<br>vs_redis: 0.60x Redis <= 1.15x | pass<br>pass |
| laion768_100k_noquant | bytes_per_vector | B | 3,168 | 3,564 | 3,830 | 3,564 | rel: <= 3,742 (5% over 3,564)<br>vs_redis: 0.93x Redis <= 1x | pass<br>pass |
| laion768_100k_noquant | graph_ready_s | s | 0.0001 | 0.726 | 0.0001 | 0.787 | info | info |
| laion768_100k_noquant | recall_at_10 | ratio | 0.998 | 0.993 | 0.99 | 0.992 | rel: >= 0.972 (2% under 0.992)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| laion768_100k_noquant | vadd_per_s | VADD/s | 132,847 | 4,809 | 1,051 | 4,849 | rel: >= 4,386 (10% under 4,873, recorded 4,849 scaled by host speed 1.00x (group)) | pass |
| laion768_100k_noquant | vsim_p50_ms_c1 | ms | 38.84 | 0.739 | 0.801 | 0.753 | info | info |
| laion768_100k_noquant | vsim_p50_ms_c50 | ms | 475.2 | 8.76 | 9.83 | 8.98 | info | info |
| laion768_100k_noquant | vsim_p50_ms_c8 | ms | 78.58 | 1.42 | 1.63 | 1.49 | info | info |
| laion768_100k_noquant | vsim_p99_ms_c1 | ms | 40.73 | 0.998 | 1.11 | 1.02 | info | info |
| laion768_100k_noquant | vsim_p99_ms_c50 | ms | 522.6 | 10.48 | 17.59 | 10.57 | info | info |
| laion768_100k_noquant | vsim_p99_ms_c8 | ms | 121.4 | 1.91 | 3.13 | 2.68 | info | info |
| laion768_100k_noquant | vsim_qps_c1 | q/s | 25.70 | 1,360 | 1,251 | 1,333 | rel: >= 1,139 (15% under 1,340, recorded 1,333 scaled by host speed 1.00x (group))<br>vs_redis: 0.92x Redis <= 1.2x | pass<br>pass |
| laion768_100k_noquant | vsim_qps_c50 | q/s | 100.4 | 5,692 | 4,946 | 5,590 | rel: >= 4,775 (15% under 5,618, recorded 5,590 scaled by host speed 1.00x (group))<br>vs_redis: 0.87x Redis <= 1.15x | pass<br>pass |
| laion768_100k_noquant | vsim_qps_c8 | q/s | 101.6 | 5,632 | 4,584 | 5,173 | rel: >= 4,419 (15% under 5,199, recorded 5,173 scaled by host speed 1.00x (group))<br>vs_redis: 0.81x Redis <= 1.15x | pass<br>pass |
| sift128_100k | bytes_per_vector | B | 607.8 | 612.0 | 885.7 | 612.2 | rel: <= 642.8 (5% over 612.2) | pass |
| sift128_100k | graph_ready_s | s | 0.0001 | 0.104 | 0.0001 | 0.105 | info | info |
| sift128_100k | recall_at_10 | ratio | 1 | 0.976 | 0.973 | 0.976 | rel: >= 0.956 (2% under 0.976)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| sift128_100k | vadd_per_s | VADD/s | 278,633 | 21,805 | 4,258 | 18,853 | rel: >= 18,063 (10% under 20,070, recorded 18,853 scaled by host speed 1.06x (group)) | pass |
| sift128_100k | vsim_p50_ms_c1 | ms | 11.31 | 0.26 | 0.425 | 0.294 | info | info |
| sift128_100k | vsim_p50_ms_c50 | ms | 156.2 | 2.57 | 5.32 | 2.96 | info | info |
| sift128_100k | vsim_p50_ms_c8 | ms | 23.95 | 0.459 | 0.926 | 0.522 | info | info |
| sift128_100k | vsim_p99_ms_c1 | ms | 12.32 | 0.307 | 0.542 | 0.341 | info | info |
| sift128_100k | vsim_p99_ms_c50 | ms | 160.7 | 3.12 | 9.38 | 3.57 | info | info |
| sift128_100k | vsim_p99_ms_c8 | ms | 37.40 | 0.797 | 1.64 | 0.698 | info | info |
| sift128_100k | vsim_qps_c1 | q/s | 88.05 | 3,834 | 2,344 | 3,408 | rel: >= 3,084 (15% under 3,628, recorded 3,408 scaled by host speed 1.06x (group))<br>vs_redis: 0.61x Redis <= 1.2x | pass<br>pass |
| sift128_100k | vsim_qps_c50 | q/s | 329.0 | 19,401 | 9,147 | 16,855 | rel: >= 15,252 (15% under 17,943, recorded 16,855 scaled by host speed 1.06x (group))<br>vs_redis: 0.47x Redis <= 1.15x | pass<br>pass |
| sift128_100k | vsim_qps_c8 | q/s | 332.9 | 16,165 | 8,272 | 15,264 | rel: >= 13,812 (15% under 16,249, recorded 15,264 scaled by host speed 1.06x (group))<br>vs_redis: 0.51x Redis <= 1.15x | pass<br>pass |
| sift128_100k_default | bytes_per_vector | B | 607.7 | 997.5 | 885.8 | 997.3 | rel: <= 1,047 (5% over 997.3) | pass |
| sift128_100k_default | graph_ready_s | s | 0.0001 | 0.209 | 0.0001 | 0.21 | info | info |
| sift128_100k_default | recall_at_10 | ratio | 1 | 0.998 | 0.973 | 0.998 | rel: >= 0.978 (2% under 0.998)<br>vs_redis: 0.97x Redis <= 1.0101x | pass<br>pass |
| sift128_100k_default | vadd_per_s | VADD/s | 276,330 | 17,664 | 4,275 | 15,201 | rel: >= 13,774 (10% under 15,304, recorded 15,201 scaled by host speed 1.01x (group)) | pass |
| sift128_100k_default | vsim_p50_ms_c1 | ms | 11.89 | 0.359 | 0.425 | 0.386 | info | info |
| sift128_100k_default | vsim_p50_ms_c50 | ms | 150.9 | 3.57 | 5.28 | 3.95 | info | info |
| sift128_100k_default | vsim_p50_ms_c8 | ms | 24.28 | 0.604 | 0.933 | 0.69 | info | info |
| sift128_100k_default | vsim_p99_ms_c1 | ms | 13.09 | 0.478 | 0.546 | 0.49 | info | info |
| sift128_100k_default | vsim_p99_ms_c50 | ms | 163.5 | 4.37 | 9.34 | 4.56 | info | info |
| sift128_100k_default | vsim_p99_ms_c8 | ms | 37.88 | 1.04 | 1.67 | 1.14 | info | info |
| sift128_100k_default | vsim_qps_c1 | q/s | 83.98 | 2,740 | 2,339 | 2,603 | rel: >= 2,228 (15% under 2,621, recorded 2,603 scaled by host speed 1.01x (group))<br>vs_redis: 0.85x Redis <= 1.2x | pass<br>pass |
| sift128_100k_default | vsim_qps_c50 | q/s | 324.4 | 14,005 | 9,194 | 12,691 | rel: >= 10,860 (15% under 12,776, recorded 12,691 scaled by host speed 1.01x (group))<br>vs_redis: 0.66x Redis <= 1.15x | pass<br>pass |
| sift128_100k_default | vsim_qps_c8 | q/s | 328.4 | 12,342 | 8,198 | 10,929 | rel: >= 9,353 (15% under 11,003, recorded 10,929 scaled by host speed 1.01x (group))<br>vs_redis: 0.66x Redis <= 1.15x | pass<br>pass |
| sift128_100k_noquant | bytes_per_vector | B | 607.7 | 997.4 | 1,269 | 997.4 | rel: <= 1,047 (5% over 997.4)<br>vs_redis: 0.79x Redis <= 1x | pass<br>pass |
| sift128_100k_noquant | graph_ready_s | s | 0.0001 | 0.209 | 0.0001 | 0.105 | info | info |
| sift128_100k_noquant | recall_at_10 | ratio | 1 | 0.997 | 0.995 | 0.998 | rel: >= 0.978 (2% under 0.998)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| sift128_100k_noquant | vadd_per_s | VADD/s | 282,247 | 17,335 | 3,478 | 14,781 | rel: >= 13,643 (10% under 15,158, recorded 14,781 scaled by host speed 1.03x (group)) | pass |
| sift128_100k_noquant | vsim_p50_ms_c1 | ms | 11.81 | 0.37 | 0.463 | 0.384 | info | info |
| sift128_100k_noquant | vsim_p50_ms_c50 | ms | 150.8 | 3.59 | 5.74 | 3.89 | info | info |
| sift128_100k_noquant | vsim_p50_ms_c8 | ms | 24.37 | 0.616 | 0.999 | 0.664 | info | info |
| sift128_100k_noquant | vsim_p99_ms_c1 | ms | 12.98 | 0.491 | 0.565 | 0.46 | info | info |
| sift128_100k_noquant | vsim_p99_ms_c50 | ms | 165.8 | 4.35 | 10.06 | 4.59 | info | info |
| sift128_100k_noquant | vsim_p99_ms_c8 | ms | 37.79 | 0.813 | 1.83 | 0.907 | info | info |
| sift128_100k_noquant | vsim_qps_c1 | q/s | 84.44 | 2,642 | 2,169 | 2,625 | rel: >= 2,288 (15% under 2,692, recorded 2,625 scaled by host speed 1.03x (group))<br>vs_redis: 0.82x Redis <= 1.2x | pass<br>pass |
| sift128_100k_noquant | vsim_qps_c50 | q/s | 329.7 | 13,930 | 8,501 | 12,843 | rel: >= 11,196 (15% under 13,171, recorded 12,843 scaled by host speed 1.03x (group))<br>vs_redis: 0.61x Redis <= 1.15x | pass<br>pass |
| sift128_100k_noquant | vsim_qps_c8 | q/s | 327.0 | 12,996 | 7,621 | 12,003 | rel: >= 10,463 (15% under 12,310, recorded 12,003 scaled by host speed 1.03x (group))<br>vs_redis: 0.59x Redis <= 1.15x | pass<br>pass |
| sift128_10k | bytes_per_vector | B | 632.2 | 705.4 | 885.1 | 701.9 | rel: <= 737.0 (5% over 701.9) | pass |
| sift128_10k | graph_ready_s | s | 0.0001 | 0.102 | 0.0001 | 0.153 | info | info |
| sift128_10k | recall_at_10 | ratio | 1 | 0.982 | 0.982 | 0.982 | rel: >= 0.962 (2% under 0.982)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| sift128_10k | vadd_per_s | VADD/s | 196,734 | 34,628 | 8,430 | 29,779 | rel: >= 25,937 (10% under 28,819, recorded 29,779 scaled by host speed 0.97x (group)) | pass |
| sift128_10k | vsim_p50_ms_c1 | ms | 0.638 | 0.205 | 0.292 | 0.238 | info | info |
| sift128_10k | vsim_p50_ms_c50 | ms | 7.59 | 1.92 | 4.42 | 2.17 | info | info |
| sift128_10k | vsim_p50_ms_c8 | ms | 1.34 | 0.361 | 0.753 | 0.395 | info | info |
| sift128_10k | vsim_p99_ms_c1 | ms | 0.704 | 0.266 | 0.419 | 0.303 | info | info |
| sift128_10k | vsim_p99_ms_c50 | ms | 8.86 | 2.43 | 7.68 | 2.73 | info | info |
| sift128_10k | vsim_p99_ms_c8 | ms | 2.13 | 0.667 | 1.28 | 0.732 | info | info |
| sift128_10k | vsim_qps_c1 | q/s | 1,562 | 4,844 | 3,269 | 4,166 | rel: >= 3,427 (15% under 4,032, recorded 4,166 scaled by host speed 0.97x (group))<br>vs_redis: 0.67x Redis <= 1.2x | pass<br>pass |
| sift128_10k | vsim_qps_c50 | q/s | 6,504 | 25,903 | 10,967 | 22,907 | rel: >= 18,843 (15% under 22,168, recorded 22,907 scaled by host speed 0.97x (group))<br>vs_redis: 0.42x Redis <= 1.15x | pass<br>pass |
| sift128_10k | vsim_qps_c8 | q/s | 5,874 | 20,593 | 10,267 | 18,742 | rel: >= 15,417 (15% under 18,138, recorded 18,742 scaled by host speed 0.97x (group))<br>vs_redis: 0.50x Redis <= 1.15x | pass<br>pass |
| sift128_1m | bytes_per_vector | B | 665.1 | 754.4 | 885.4 | 754.3 | rel: <= 792.0 (5% over 754.3) | pass |
| sift128_1m | graph_ready_s | s | 0.0001 | 0.0119 | 0.0001 | 0.0137 | info | info |
| sift128_1m | recall_at_10 | ratio | 0.999 | 0.958 | 0.952 | 0.957 | rel: >= 0.938 (2% under 0.957)<br>vs_redis: 0.99x Redis <= 1.0101x | pass<br>pass |
| sift128_1m | vadd_per_s | VADD/s | 300,989 | 15,523 | 2,218 | 12,658 | rel: >= 11,752 (10% under 13,058, recorded 12,658 scaled by host speed 1.03x (group)) | pass |
| sift128_1m | vsim_p50_ms_c1 | ms | 141.2 | 0.355 | 0.554 | 0.393 | info | info |
| sift128_1m | vsim_p50_ms_c50 | ms | 1,887 | 3.31 | 6.51 | 4.09 | info | info |
| sift128_1m | vsim_p50_ms_c8 | ms | 298.5 | 0.579 | 1.11 | 0.72 | info | info |
| sift128_1m | vsim_p99_ms_c1 | ms | 144.0 | 0.45 | 0.694 | 0.462 | info | info |
| sift128_1m | vsim_p99_ms_c50 | ms | 4,829 | 3.98 | 11.50 | 4.79 | info | info |
| sift128_1m | vsim_p99_ms_c8 | ms | 490.1 | 1.03 | 2.23 | 1.25 | info | info |
| sift128_1m | vsim_qps_c1 | q/s | 7.07 | 2,752 | 1,809 | 2,565 | rel: >= 2,249 (15% under 2,646, recorded 2,565 scaled by host speed 1.03x (group))<br>vs_redis: 0.66x Redis <= 1.2x | pass<br>pass |
| sift128_1m | vsim_qps_c50 | q/s | 25.87 | 15,071 | 7,499 | 12,248 | rel: >= 10,740 (15% under 12,635, recorded 12,248 scaled by host speed 1.03x (group))<br>vs_redis: 0.50x Redis <= 1.15x | pass<br>pass |
| sift128_1m | vsim_qps_c8 | q/s | 26.38 | 12,920 | 6,615 | 10,387 | rel: >= 9,108 (15% under 10,715, recorded 10,387 scaled by host speed 1.03x (group))<br>vs_redis: 0.51x Redis <= 1.15x | pass<br>pass |

## 49-request-response

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio4 | c16_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio4 | c16_ops_per_s | ops/s | 117,844 | 117,948 | 113,218 | 117,094 | info | info |
| tokio4 | c16_p50_us | us | 130.0 | 131.0 | 137.0 | 131.0 | info | info |
| tokio4 | c16_p99_us | us | 158.0 | 158.0 | 169.0 | 160.0 | info | info |
| tokio4 | c16_server_cpus | cpus | 1.69 | 1.72 | 2.22 | 1.72 | info | info |
| tokio4 | c1_client_cpus | cpus | 0.681 | 0.683 | 0.452 | 0.685 | info | info |
| tokio4 | c1_ops_per_s | ops/s | 22,306 | 22,381 | 14,700 | 22,412 | info | info |
| tokio4 | c1_p50_us | us | 41.00 | 41.00 | 63.00 | 41.00 | info | info |
| tokio4 | c1_p99_us | us | 56.00 | 56.00 | 87.00 | 52.00 | info | info |
| tokio4 | c1_server_cpus | cpus | 0.3 | 0.302 | 0.45 | 0.301 | info | info |
| tokio4 | c48_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio4 | c48_ops_per_s | ops/s | 130,161 | 130,329 | 126,646 | 129,316 | vs_redis: 0.97x Redis <= 1.03x<br>rel: >= 118,971 (10% under 132,190, recorded 129,316 scaled by host speed 1.02x (host)) | pass<br>pass |
| tokio4 | c48_p50_us | us | 364.0 | 364.0 | 372.0 | 366.0 | info | info |
| tokio4 | c48_p99_us | us | 397.0 | 397.0 | 436.0 | 403.0 | info | info |
| tokio4 | c48_server_cpus | cpus | 1.85 | 1.87 | 2.33 | 1.89 | info | info |
| tokio4 | c4_client_cpus | cpus | 2.78 | 2.79 | 2.12 | 2.78 | info | info |
| tokio4 | c4_ops_per_s | ops/s | 61,400 | 61,765 | 49,172 | 61,406 | info | info |
| tokio4 | c4_p50_us | us | 58.00 | 58.00 | 76.00 | 58.00 | info | info |
| tokio4 | c4_p99_us | us | 88.00 | 87.00 | 100.0 | 88.00 | info | info |
| tokio4 | c4_server_cpus | cpus | 1.09 | 1.1 | 1.45 | 1.1 | info | info |
| tokio4 | c500_client_cpus | cpus | 4.01 | 4.01 | 4.01 | 4.01 | info | info |
| tokio4 | c500_ops_per_s | ops/s | 139,110 | 138,906 | 139,054 | 139,375 | vs_redis: 1.00x Redis <= 1.08x<br>rel: >= 128,225 (10% under 142,472, recorded 139,375 scaled by host speed 1.02x (host)) | pass<br>pass |
| tokio4 | c500_p50_us | us | 3,603 | 3,604 | 3,599 | 3,596 | info | info |
| tokio4 | c500_p99_us | us | 4,048 | 4,045 | 4,090 | 4,062 | info | info |
| tokio4 | c500_server_cpus | cpus | 2.02 | 2.03 | 2.37 | 2.05 | info | info |
| tokio8 | c16_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio8 | c16_ops_per_s | ops/s | 117,620 | 117,615 | 113,499 | 116,854 | info | info |
| tokio8 | c16_p50_us | us | 131.0 | 130.0 | 136.0 | 131.0 | info | info |
| tokio8 | c16_p99_us | us | 159.0 | 159.0 | 168.0 | 161.0 | info | info |
| tokio8 | c16_server_cpus | cpus | 1.7 | 1.71 | 2.2 | 1.71 | info | info |
| tokio8 | c1_client_cpus | cpus | 0.68 | 0.682 | 0.444 | 0.687 | info | info |
| tokio8 | c1_ops_per_s | ops/s | 22,070 | 22,240 | 14,426 | 22,245 | info | info |
| tokio8 | c1_p50_us | us | 41.00 | 41.00 | 64.00 | 41.00 | info | info |
| tokio8 | c1_p99_us | us | 55.00 | 56.00 | 90.00 | 57.00 | info | info |
| tokio8 | c1_server_cpus | cpus | 0.296 | 0.298 | 0.46 | 0.301 | info | info |
| tokio8 | c48_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio8 | c48_ops_per_s | ops/s | 130,334 | 130,094 | 126,664 | 129,704 | vs_redis: 0.97x Redis <= 1.03x<br>rel: >= 119,327 (10% under 132,586, recorded 129,704 scaled by host speed 1.02x (host)) | pass<br>pass |
| tokio8 | c48_p50_us | us | 364.0 | 364.0 | 372.0 | 365.0 | info | info |
| tokio8 | c48_p99_us | us | 397.0 | 397.0 | 436.0 | 401.0 | info | info |
| tokio8 | c48_server_cpus | cpus | 1.87 | 1.89 | 2.33 | 1.91 | info | info |
| tokio8 | c4_client_cpus | cpus | 2.79 | 2.79 | 2.12 | 2.79 | info | info |
| tokio8 | c4_ops_per_s | ops/s | 61,181 | 61,871 | 47,619 | 61,039 | info | info |
| tokio8 | c4_p50_us | us | 58.00 | 58.00 | 79.00 | 59.00 | info | info |
| tokio8 | c4_p99_us | us | 88.00 | 88.00 | 103.0 | 89.00 | info | info |
| tokio8 | c4_server_cpus | cpus | 1.09 | 1.1 | 1.41 | 1.1 | info | info |
| tokio8 | c500_client_cpus | cpus | 4.01 | 4.01 | 4.01 | 4.01 | info | info |
| tokio8 | c500_ops_per_s | ops/s | 139,168 | 139,844 | 137,918 | 139,694 | vs_redis: 0.99x Redis <= 1.08x<br>rel: >= 128,518 (10% under 142,798, recorded 139,694 scaled by host speed 1.02x (host)) | pass<br>pass |
| tokio8 | c500_p50_us | us | 3,599 | 3,581 | 3,608 | 3,564 | info | info |
| tokio8 | c500_p99_us | us | 4,066 | 4,061 | 3,979 | 3,988 | info | info |
| tokio8 | c500_server_cpus | cpus | 1.76 | 1.84 | 2.33 | 1.76 | info | info |
| uring4 | c16_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| uring4 | c16_ops_per_s | ops/s | 111,312 | 113,031 | 113,234 | 110,606 | info | info |
| uring4 | c16_p50_us | us | 139.0 | 136.0 | 137.0 | 140.0 | info | info |
| uring4 | c16_p99_us | us | 164.0 | 162.0 | 168.0 | 166.0 | info | info |
| uring4 | c16_server_cpus | cpus | 1.55 | 1.51 | 2.21 | 1.5 | info | info |
| uring4 | c1_client_cpus | cpus | 0.66 | 0.663 | 0.433 | 0.655 | info | info |
| uring4 | c1_ops_per_s | ops/s | 21,469 | 21,372 | 14,044 | 20,221 | info | info |
| uring4 | c1_p50_us | us | 43.00 | 43.00 | 67.00 | 46.00 | info | info |
| uring4 | c1_p99_us | us | 56.00 | 59.00 | 92.00 | 62.00 | info | info |
| uring4 | c1_server_cpus | cpus | 0.348 | 0.345 | 0.487 | 0.356 | info | info |
| uring4 | c48_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| uring4 | c48_ops_per_s | ops/s | 121,069 | 123,819 | 126,095 | 120,845 | vs_redis: 1.02x Redis <= 1.03x<br>vs_v1_2_2: 0.98x v1.2.2 <= 0.99x<br>rel: >= 114,616 (10% under 127,351, recorded 120,845 scaled by host speed 1.05x (group)) | pass<br>pass<br>pass |
| uring4 | c48_p50_us | us | 392.0 | 383.0 | 373.0 | 393.0 | info | info |
| uring4 | c48_p99_us | us | 425.0 | 422.0 | 438.0 | 433.0 | info | info |
| uring4 | c48_server_cpus | cpus | 1.7 | 1.71 | 2.33 | 1.71 | info | info |
| uring4 | c4_client_cpus | cpus | 2.91 | 2.92 | 2.14 | 2.86 | info | info |
| uring4 | c4_ops_per_s | ops/s | 60,879 | 60,665 | 47,599 | 57,595 | info | info |
| uring4 | c4_p50_us | us | 60.00 | 60.00 | 79.00 | 64.00 | info | info |
| uring4 | c4_p99_us | us | 79.00 | 79.00 | 101.0 | 83.00 | info | info |
| uring4 | c4_server_cpus | cpus | 1.04 | 1.01 | 1.4 | 1.07 | info | info |
| uring4 | c500_client_cpus | cpus | 4.01 | 4.01 | 4.02 | 4.02 | info | info |
| uring4 | c500_ops_per_s | ops/s | 130,625 | 133,660 | 136,508 | 124,811 | vs_redis: 1.02x Redis <= 1.08x<br>rel: >= 118,377 (10% under 131,531, recorded 124,811 scaled by host speed 1.05x (group)) | pass<br>pass |
| uring4 | c500_p50_us | us | 3,822 | 3,726 | 3,649 | 3,995 | info | info |
| uring4 | c500_p99_us | us | 4,264 | 4,260 | 4,059 | 4,483 | info | info |
| uring4 | c500_server_cpus | cpus | 1.88 | 1.89 | 2.36 | 1.94 | info | info |

## 50-keys-wildcard

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| uring4 | get_max_scan_ms | ms | 1000.0 | 6.78 | 175.9 | 6.08 | vs_v1_2_2: 0.01x v1.2.2 <= 0.25x<br>vs_redis: 0.04x Redis <= 0.25x | pass<br>pass |
| uring4 | get_ops_noscan | ops/s | 148,043 | 150,550 | 157,460 | 179,084 | info | info |
| uring4 | get_ops_scan | ops/s | 148,198 | 153,023 | 51,853 | 182,457 | rel: >= 145,760 (10% under 161,955, recorded 182,457 scaled by host speed 0.89x (anchor)) | pass |
| uring4 | get_p999_noscan_ms | ms | 3.61 | 4 | 3.84 | 3.12 | info | info |
| uring4 | get_p999_scan_ms | ms | 307.4 | 4.07 | 174.5 | 3.58 | vs_v1_2_2: 0.01x v1.2.2 <= 0.25x<br>vs_redis: 0.02x Redis <= 0.25x | pass<br>pass |
| uring4 | get_p99_scan_ms | ms | 2.44 | 3.45 | 171.9 | 2.97 | info | info |
| uring4 | keys_ms | ms | 189.9 | 19.79 | 165.9 | 17.64 | vs_v1_2_2: 0.10x v1.2.2 <= 0.2x<br>vs_redis: 0.12x Redis <= 0.2x | pass<br>pass |
| uring4 | keys_scan_ms | ms | 307.0 | 27.60 | 170.0 | 26.25 | info | info |

## 51-filtered-flat-knn

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| flat1536 | big_c64_lookups_per_s | q/s | 440.3 | 842.0 | 490.7 | 844.1 | vs_v1_2_2: 0.52x v1.2.2 <= 0.8x<br>vs_redis: 0.58x Redis <= 0.87x<br>rel: >= 792.5 (10% under 880.6, recorded 844.1 scaled by host speed 1.04x (group)) | pass<br>pass<br>pass |
| flat1536 | big_c64_p99_ms | ms | 155.8 | 89.35 | 231.5 | 89.77 | info | info |
| flat1536 | big_c8_lookups_per_s | q/s | 441.9 | 844.6 | 476.1 | 834.2 | vs_v1_2_2: 0.52x v1.2.2 <= 0.8x<br>vs_redis: 0.56x Redis <= 0.87x<br>rel: >= 783.2 (10% under 870.2, recorded 834.2 scaled by host speed 1.04x (group)) | pass<br>pass<br>pass |
| flat1536 | big_c8_p99_ms | ms | 27.81 | 15.76 | 30.07 | 15.39 | info | info |
| flat1536 | load_docs_per_s | docs/s | 47,525 | 49,550 | 35,265 | 47,266 | info | info |
| flat1536 | none_c8_lookups_per_s | q/s | 48.40 | 80.40 | 48.50 | 83.20 | info | info |
| flat1536 | none_c8_p99_ms | ms | 252.2 | 158.8 | 229.9 | 149.6 | info | info |
| flat1536 | small_c64_lookups_per_s | q/s | 24,160 | 31,742 | 14,167 | 29,616 | info | info |
| flat1536 | small_c64_p99_ms | ms | 3.1 | 2.56 | 7.9 | 2.69 | info | info |
| flat1536 | small_c8_lookups_per_s | q/s | 20,302 | 25,444 | 10,858 | 24,517 | info | info |
| flat1536 | small_c8_p99_ms | ms | 0.638 | 0.524 | 3.49 | 0.546 | info | info |
| flat1536 | used_memory_per_doc | B | 12,992 | 12,854 | 14,764 | 12,892 | rel: <= 13,537 (5% over 12,892) | pass |
| flat1536 | wrong_top5 | queries | 0 | 0 | 0 | 0 | bound: <= 0 | pass |

## 54-yii2-mutex

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| uring4 | eval_p50_us | us | 245.0 | 127.0 | 170.0 | 125.0 | vs_redis: 0.75x Redis <= 0.9x | pass |
| uring4 | eval_p99_us | us | 694.0 | 174.0 | 287.0 | 172.0 | vs_redis: 0.61x Redis <= 1.1x | pass |
| uring4 | ops_per_s | ops/s | 131,120 | 254,224 | 185,994 | 258,952 | vs_redis: 0.73x Redis <= 0.833333x<br>vs_v1_2_2: 0.52x v1.2.2 <= 0.625x<br>rel: >= 232,050 (10% under 257,833, recorded 258,952 scaled by host speed 1.00x (group)) | pass<br>pass<br>pass |
| uring4 | server_cpus | cpus | 3.35 | 4 | 2.83 | 4 | info | info |
| uring4 | set_p50_us | us | 181.0 | 122.0 | 166.0 | 119.0 | info | info |
| uring4 | set_p99_us | us | 732.0 | 168.0 | 282.0 | 164.0 | info | info |

## 56-burst-between-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | burst_cpu_us | us | 268.3 | 222.8 | 287.3 | 253.3 | info | info |
| tokio | burst_reads | reads | 13.00 | 2 | 3 | 2 | rel: <= 2.25 (0% over 2, +0.25)<br>vs_v1_2_2: 0.15x v1.2.2 <= 1.1x | pass<br>pass |
| tokio | slow_cpu_us | us | 96.73 | 106.3 | 96.87 | 120.4 | info | info |
| uring | burst_cpu_us | us | 244.0 | 240.6 | 291.5 | 252.5 | info | info |
| uring | burst_reads | reads | 2 | 2 | 3 | 2 | rel: <= 2.25 (0% over 2, +0.25)<br>vs_v1_2_2: 1.00x v1.2.2 <= 1.1x | pass<br>pass |
| uring | slow_cpu_us | us | 109.5 | 123.2 | 87.73 | 127.6 | info | info |

## 63-scripts-one-key

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| uring2 | hot_eval_ops | calls/s | 146,326 | 182,534 | 109,406 | 181,998 | vs_redis: 0.60x Redis <= 0.769231x<br>vs_v1_2_2: 0.80x v1.2.2 <= 1x<br>rel: >= 160,567 (10% under 178,407, recorded 181,998 scaled by host speed 0.98x (group)) | pass<br>pass<br>pass |
| uring2 | hot_eval_p50_us | us | 215.0 | 168.0 | 291.0 | 167.0 | info | info |
| uring2 | hot_eval_p99_us | us | 298.0 | 262.0 | 401.0 | 276.0 | info | info |
| uring2 | hot_evalsha_ops | calls/s | 139,737 | 187,417 | 112,144 | 185,143 | vs_redis: 0.60x Redis <= 0.769231x<br>vs_v1_2_2: 0.75x v1.2.2 <= 1x<br>rel: >= 163,341 (10% under 181,490, recorded 185,143 scaled by host speed 0.98x (group)) | pass<br>pass<br>pass |
| uring2 | hot_evalsha_p50_us | us | 226.0 | 165.0 | 283.0 | 165.0 | info | info |
| uring2 | hot_evalsha_p99_us | us | 299.0 | 250.0 | 395.0 | 266.0 | info | info |
| uring2 | keys_ops | calls/s | 139,525 | 177,713 | 110,004 | 173,283 | vs_redis: 0.62x Redis <= 0.714286x<br>rel: >= 152,878 (10% under 169,864, recorded 173,283 scaled by host speed 0.98x (group)) | pass<br>pass |
| uring2 | keys_p50_us | us | 225.0 | 176.0 | 289.0 | 182.0 | info | info |
| uring2 | keys_p99_us | us | 314.0 | 217.0 | 409.0 | 235.0 | info | info |
| uring2 | tags_ops | calls/s | 166,300 | 179,180 | 109,564 | 174,864 | vs_redis: 0.61x Redis <= 0.714286x<br>rel: >= 154,273 (10% under 171,414, recorded 174,864 scaled by host speed 0.98x (group)) | pass<br>pass |
| uring2 | tags_p50_us | us | 191.0 | 177.0 | 290.0 | 180.0 | info | info |
| uring2 | tags_p99_us | us | 238.0 | 218.0 | 417.0 | 233.0 | info | info |
| uring4 | hot_eval_ops | calls/s | 165,282 | 184,134 | 185,560 | 183,156 | vs_redis: 1.01x Redis <= 1.25x<br>vs_v1_2_2: 0.90x v1.2.2 <= 1x<br>rel: >= 168,722 (10% under 187,469, recorded 183,156 scaled by host speed 1.02x (group)) | pass<br>pass<br>pass |
| uring4 | hot_eval_p50_us | us | 190.0 | 135.0 | 168.0 | 136.0 | info | info |
| uring4 | hot_eval_p99_us | us | 301.0 | 385.0 | 288.0 | 391.0 | info | info |
| uring4 | hot_evalsha_ops | calls/s | 167,624 | 191,149 | 193,516 | 190,872 | vs_redis: 1.01x Redis <= 1.25x<br>vs_v1_2_2: 0.88x v1.2.2 <= 1x<br>rel: >= 175,831 (10% under 195,367, recorded 190,872 scaled by host speed 1.02x (group)) | pass<br>pass<br>pass |
| uring4 | hot_evalsha_p50_us | us | 186.0 | 131.0 | 161.0 | 131.0 | info | info |
| uring4 | hot_evalsha_p99_us | us | 307.0 | 391.0 | 278.0 | 425.0 | info | info |
| uring4 | keys_ops | calls/s | 151,728 | 232,959 | 185,854 | 227,772 | vs_redis: 0.80x Redis <= 0.909091x<br>rel: >= 209,822 (10% under 233,136, recorded 227,772 scaled by host speed 1.02x (group)) | pass<br>pass |
| uring4 | keys_p50_us | us | 207.0 | 135.0 | 168.0 | 137.0 | info | info |
| uring4 | keys_p99_us | us | 276.0 | 185.0 | 286.0 | 190.0 | info | info |
| uring4 | tags_ops | calls/s | 217,481 | 236,513 | 184,264 | 229,591 | vs_redis: 0.78x Redis <= 0.909091x<br>rel: >= 211,498 (10% under 234,998, recorded 229,591 scaled by host speed 1.02x (group)) | pass<br>pass |
| uring4 | tags_p50_us | us | 144.0 | 133.0 | 170.0 | 136.0 | info | info |
| uring4 | tags_p99_us | us | 195.0 | 181.0 | 282.0 | 188.0 | info | info |

## 64-ft-and-small-large

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| gorse-1m | hidden_subset_sort_hits | docs | 210.0 | 210.0 | 210.0 | 210.0 | bound: == 210.0 | pass |
| gorse-1m | hidden_subset_sort_p50_ms | ms | 7.48 | 4.74 | 4.91 | 4.81 | rel: <= 5.76 (30% over 4.43, +0.05, recorded 4.81 scaled by host speed 1.08x (group))<br>vs_redis: 0.97x Redis <= 1.5x | pass<br>pass |
| gorse-1m | hidden_subset_sort_server_us | us | 3,805 | 1,050 | 1,251 | 1,409 | rel: <= 1,689 (30% over 1,299, +10, recorded 1,409 scaled by host speed 1.08x (group))<br>vs_redis: 0.84x Redis <= 1.15x<br>vs_v1_2_2: 0.28x v1.2.2 <= 0.36x | pass<br>pass<br>pass |
| gorse-1m | i2i_absent_subset_hits | docs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| gorse-1m | i2i_absent_subset_p50_ms | ms | 1.96 | 0.0631 | 0.102 | 0.067 | rel: <= 0.112 (30% over 0.0618, +0.05, recorded 0.067 scaled by host speed 1.08x (group))<br>vs_redis: 0.62x Redis <= 1.5x | pass<br>pass |
| gorse-1m | i2i_absent_subset_server_us | us | 1,869 | 5.35 | 32.25 | 5.3 | rel: <= 14.88 (30% over 4.88, +10, recorded 5.3 scaled by host speed 1.08x (group))<br>vs_redis: 0.17x Redis <= 0.6x<br>vs_v1_2_2: 0.00x v1.2.2 <= 0.02x | pass<br>pass<br>pass |
| gorse-1m | i2i_disjoint_category_hits | docs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| gorse-1m | i2i_disjoint_category_p50_ms | ms | 2.01 | 0.0712 | 0.107 | 0.075 | rel: <= 0.119 (30% over 0.0691, +0.05, recorded 0.075 scaled by host speed 1.08x (group))<br>vs_redis: 0.66x Redis <= 1.5x | pass<br>pass |
| gorse-1m | i2i_disjoint_category_server_us | us | 1,919 | 10.88 | 34.76 | 12.63 | rel: <= 21.64 (30% over 11.64, +10, recorded 12.63 scaled by host speed 1.08x (group))<br>vs_redis: 0.31x Redis <= 0.6x<br>vs_v1_2_2: 0.01x v1.2.2 <= 0.02x | pass<br>pass<br>pass |
| gorse-1m | i2i_disjoint_subset_hits | docs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| gorse-1m | i2i_disjoint_subset_p50_ms | ms | 2.01 | 0.0663 | 0.104 | 0.0707 | rel: <= 0.115 (30% over 0.0652, +0.05, recorded 0.0707 scaled by host speed 1.08x (group))<br>vs_redis: 0.64x Redis <= 1.5x | pass<br>pass |
| gorse-1m | i2i_disjoint_subset_server_us | us | 1,916 | 10.44 | 34.09 | 10.35 | rel: <= 19.54 (30% over 9.54, +10, recorded 10.35 scaled by host speed 1.08x (group))<br>vs_redis: 0.31x Redis <= 0.6x<br>vs_v1_2_2: 0.01x v1.2.2 <= 0.02x | pass<br>pass<br>pass |
| gorse-1m | index_bytes_per_doc | B | 423.0 | 370.6 | 299.6 | 370.6 | info | info |
| gorse-1m | load_docs_per_s | docs/s | 42,416 | 43,394 | 36,912 | 42,849 | info | info |
| gorse-1m | rec_hidden_nosort_hits | docs | 155.0 | 155.0 | 155.0 | 155.0 | bound: == 155.0 | pass |
| gorse-1m | rec_hidden_nosort_p50_ms | ms | 4.57 | 2.3 | 2.34 | 2.34 | rel: <= 2.81 (30% over 2.16, +0.05, recorded 2.34 scaled by host speed 1.08x (group))<br>vs_redis: 0.98x Redis <= 1.5x | pass<br>pass |
| gorse-1m | rec_hidden_nosort_server_us | us | 2,725 | 471.5 | 523.2 | 625.0 | rel: <= 749.1 (30% over 576.2, +10, recorded 625.0 scaled by host speed 1.08x (group))<br>vs_redis: 0.90x Redis <= 1.3x<br>vs_v1_2_2: 0.17x v1.2.2 <= 0.27x | pass<br>pass<br>pass |
| gorse-1m | rec_hidden_sort_hits | docs | 130.0 | 130.0 | 130.0 | 130.0 | bound: == 130.0 | pass |
| gorse-1m | rec_hidden_sort_p50_ms | ms | 4.78 | 2.42 | 2.52 | 2.5 | rel: <= 2.99 (30% over 2.3, +0.05, recorded 2.5 scaled by host speed 1.08x (group))<br>vs_redis: 0.96x Redis <= 1.5x | pass<br>pass |
| gorse-1m | rec_hidden_sort_server_us | us | 2,835 | 499.2 | 582.5 | 682.0 | rel: <= 817.3 (30% over 628.7, +10, recorded 682.0 scaled by host speed 1.08x (group))<br>vs_redis: 0.86x Redis <= 1.3x<br>vs_v1_2_2: 0.18x v1.2.2 <= 0.27x | pass<br>pass<br>pass |
| gorse-1m | rec_sort_hits | docs | 155.0 | 155.0 | 155.0 | 155.0 | bound: == 155.0 | pass |
| gorse-1m | rec_sort_p50_ms | ms | 2.87 | 2.47 | 2.63 | 2.5 | rel: <= 3 (30% over 2.31, +0.05, recorded 2.5 scaled by host speed 1.08x (group))<br>vs_redis: 0.94x Redis <= 1.5x | pass<br>pass |
| gorse-1m | rec_sort_server_us | us | 880.0 | 497.0 | 634.8 | 680.2 | rel: <= 815.2 (30% over 627.1, +10, recorded 680.2 scaled by host speed 1.08x (group))<br>vs_redis: 0.78x Redis <= 1.25x | pass<br>pass |
| gorse-1m | subset_hidden_sort_hits | docs | 212.0 | 212.0 | 212.0 | 212.0 | bound: == 212.0 | pass |
| gorse-1m | subset_hidden_sort_p50_ms | ms | 7.57 | 4.84 | 5.07 | 4.91 | rel: <= 5.89 (30% over 4.53, +0.05, recorded 4.91 scaled by host speed 1.08x (group))<br>vs_redis: 0.96x Redis <= 1.5x | pass<br>pass |
| gorse-1m | subset_hidden_sort_server_us | us | 3,750 | 1,076 | 1,248 | 1,413 | rel: <= 1,694 (30% over 1,303, +10, recorded 1,413 scaled by host speed 1.08x (group))<br>vs_redis: 0.86x Redis <= 1.15x<br>vs_v1_2_2: 0.29x v1.2.2 <= 0.36x | pass<br>pass<br>pass |
| gorse-1m | subset_sort_hits | docs | 320.0 | 320.0 | 320.0 | 320.0 | bound: == 320.0 | pass |
| gorse-1m | subset_sort_p50_ms | ms | 5.45 | 4.79 | 4.97 | 4.83 | rel: <= 5.78 (30% over 4.45, +0.05, recorded 4.83 scaled by host speed 1.08x (group))<br>vs_redis: 0.96x Redis <= 1.5x | pass<br>pass |
| gorse-1m | subset_sort_server_us | us | 1,694 | 1,057 | 1,204 | 1,390 | rel: <= 1,666 (30% over 1,282, +10, recorded 1,390 scaled by host speed 1.08x (group))<br>vs_redis: 0.88x Redis <= 1.25x | pass<br>pass |
| gorse-1m | u2u_match_hits | docs | 148.0 | 148.0 | 148.0 | 148.0 | bound: == 148.0 | pass |
| gorse-1m | u2u_match_p50_ms | ms | 4.96 | 2.44 | 2.43 | 2.43 | rel: <= 2.92 (30% over 2.24, +0.05, recorded 2.43 scaled by host speed 1.08x (group))<br>vs_redis: 1.00x Redis <= 1.5x | pass<br>pass |
| gorse-1m | u2u_match_server_us | us | 3,009 | 522.6 | 542.8 | 682.5 | rel: <= 818.0 (30% over 629.2, +10, recorded 682.5 scaled by host speed 1.08x (group))<br>vs_redis: 0.96x Redis <= 1.3x<br>vs_v1_2_2: 0.17x v1.2.2 <= 0.27x | pass<br>pass<br>pass |

## Not run this time

`01-scan-match/default/dbsize`, `01-scan-match/default/hscan_match_c1000_calls`, `01-scan-match/default/hscan_match_c1000_distinct`, `01-scan-match/default/hscan_match_c1000_ms`, `01-scan-match/default/keys_schedule_ms`, `01-scan-match/default/keys_schedule_returned`, `01-scan-match/default/scan_all_c1000_calls`, `01-scan-match/default/scan_all_c1000_distinct`, `01-scan-match/default/scan_all_c1000_ms`, `01-scan-match/default/scan_infix_c1000_calls`, `01-scan-match/default/scan_infix_c1000_distinct`, `01-scan-match/default/scan_infix_c1000_ms`, `01-scan-match/default/scan_match_c10000_calls`, `01-scan-match/default/scan_match_c10000_distinct`, `01-scan-match/default/scan_match_c10000_ms`, `01-scan-match/default/scan_match_c1000_calls`, `01-scan-match/default/scan_match_c1000_distinct`, `01-scan-match/default/scan_match_c1000_ms`, `01-scan-match/default/sscan_match_c1000_calls`, `01-scan-match/default/sscan_match_c1000_distinct`, `01-scan-match/default/sscan_match_c1000_ms`, `01-scan-match/default/zscan_match_c1000_calls`, `01-scan-match/default/zscan_match_c1000_distinct`, `01-scan-match/default/zscan_match_c1000_ms`, `02-growth-ping/ex17m/dbsize`, `02-growth-ping/ex17m/load_s`, `02-growth-ping/ex17m/ping_max_ms`, `02-growth-ping/ex17m/ping_p99_ms`, `02-growth-ping/ex17m/pings`, `02-growth-ping/ex17m/pings_over_10ms`, `02-growth-ping/ex17m/rss_loaded_mib`, `02-growth-ping/ex17m/used_memory_mib`, `02-growth-ping/tokio/dbsize`, `02-growth-ping/tokio/load_s`, `02-growth-ping/tokio/ping_max_ms`, `02-growth-ping/tokio/ping_p99_ms`, `02-growth-ping/tokio/pings`, `02-growth-ping/tokio/pings_over_10ms`, `02-growth-ping/tokio/rss_loaded_mib`, `02-growth-ping/tokio/used_memory_mib`, `02-growth-ping/uring1/dbsize`, `02-growth-ping/uring1/load_s`, `02-growth-ping/uring1/ping_max_ms`, `02-growth-ping/uring1/ping_p99_ms`, `02-growth-ping/uring1/pings`, `02-growth-ping/uring1/pings_over_10ms`, `02-growth-ping/uring1/rss_loaded_mib`, `02-growth-ping/uring1/used_memory_mib`, `03-give-back/churn/delete_ms`, `03-give-back/churn/rss_after_15s_mib`, `03-give-back/churn/rss_after_1_5s_mib`, `03-give-back/churn/rss_after_5s_mib`, `03-give-back/churn/rss_loaded_mib`, `03-give-back/churn/rss_start_mib`, `03-give-back/churn/used_after_mib`, `03-give-back/churn/used_loaded_mib`, `03-give-back/hashdel/delete_ms`, `03-give-back/hashdel/rss_after_15s_mib`, `03-give-back/hashdel/rss_after_1_5s_mib`, `03-give-back/hashdel/rss_after_5s_mib`, `03-give-back/hashdel/rss_loaded_mib`, `03-give-back/hashdel/rss_start_mib`, `03-give-back/hashdel/used_after_mib`, `03-give-back/hashdel/used_loaded_mib`, `03-give-back/hdel/delete_ms`, `03-give-back/hdel/rss_after_15s_mib`, `03-give-back/hdel/rss_after_1_5s_mib`, `03-give-back/hdel/rss_after_5s_mib`, `03-give-back/hdel/rss_loaded_mib`, `03-give-back/hdel/rss_start_mib`, `03-give-back/hdel/used_after_mib`, `03-give-back/hdel/used_loaded_mib`, `05-stream-memory/one1m/one_field_bytes_per_entry`, `05-stream-memory/one1m/one_field_load_s`, `05-stream-memory/one1m/one_field_rss_mib`, `05-stream-memory/one1m/one_field_used_mib`, `05-stream-memory/shapes/shared5_bytes_per_entry`, `05-stream-memory/shapes/shared5_load_s`, `05-stream-memory/shapes/unique5_bytes_per_entry`, `05-stream-memory/shapes/unique5_load_s`, `05-stream-memory/shapes/val200_bytes_per_entry`, `05-stream-memory/shapes/val200_load_s`, `05-stream-memory/shapes/xadd5_rps`, `05-stream-memory/shapes/xrange5_count10_rps`, `05-stream-memory/shapes/xrange_one_id_rps`, `06-stream-consumers/pel/pending_bytes_per_entry`, `06-stream-consumers/pel/xadd_other_stream_max_ms`, `06-stream-consumers/pel/xadd_other_stream_rps`, `06-stream-consumers/pel/xadd_polled_stream_max_ms`, `06-stream-consumers/pel/xadd_polled_stream_rps`, `06-stream-consumers/pel/xinfo_consumers_ms`, `06-stream-consumers/pel/xinfo_polls`, `06-stream-consumers/pel/xpending_c50_ms`, `06-stream-consumers/pel/xpending_summary_ms`, `06-stream-consumers/pel/xreadgroup_c50_history_ms`, `07-save-ping/tokio1/ping_during_save_max_ms`, `07-save-ping/tokio1/ping_during_save_ms`, `07-save-ping/tokio1/save_ms`, `08-ft-info/ftinfo/ft_info_polls_per_s`, `08-ft-info/ftinfo/ft_info_text_ms`, `08-ft-info/ftinfo/ft_info_vec_ms`, `08-ft-info/ftinfo/hset_vec_doc_rps`, `08-ft-info/ftinfo/populate_s`, `08-ft-info/ftinfo/set_rps_beside_ft_info`, `08-ft-info/ftinfo/vec_doc_bytes`, `09-vector-sets/bin_768_50k/bytes_per_vector`, `09-vector-sets/bin_768_50k/recall_at_10`, `09-vector-sets/bin_768_50k/vadd_per_s`, `09-vector-sets/bin_768_50k/vsim_qps`, `09-vector-sets/f32_768_10k/recall_at_10`, `09-vector-sets/f32_768_10k/vadd_per_s`, `09-vector-sets/f32_768_10k/vsim_p50_ms`, `09-vector-sets/f32_768_10k/vsim_qps`, `09-vector-sets/q8_768_10k/recall_at_10`, `09-vector-sets/q8_768_10k/vadd_per_s`, `09-vector-sets/q8_768_10k/vsim_p50_ms`, `09-vector-sets/q8_768_10k/vsim_qps`, `09-vector-sets/q8_768_50k/bytes_per_vector`, `09-vector-sets/q8_768_50k/recall_at_10`, `09-vector-sets/q8_768_50k/vadd_per_s`, `09-vector-sets/q8_768_50k/vsim_qps`, `10-redisvl/redisvl/checks_failed`, `10-redisvl/redisvl/checks_passed`, `10-redisvl/redisvl/lua_commands_sent`, `11-migrate-conns/migrate/keys_left_on_source`, `11-migrate-conns/migrate/keys_on_target`, `11-migrate-conns/migrate/migrate_ms`, `11-migrate-conns/migrate/target_connections`, `12-search-fanout/cluster3/peer_connections_max`, `12-search-fanout/cluster3/peer_kept_clients_max`, `12-search-fanout/cluster3/searches_per_s`, `12-search-fanout/cluster3/searches_wrong_count`, `13-cluster-reshard/reshard1000/cluster_check_failed`, `13-cluster-reshard/reshard1000/keys_after`, `13-cluster-reshard/reshard1000/keys_moved`, `13-cluster-reshard/reshard1000/load_s`, `13-cluster-reshard/reshard1000/reshard_s`, `14-sinter-big-small/default/1m_big_card`, `14-sinter-big-small/default/1m_sdiff_small_big_ms`, `14-sinter-big-small/default/1m_sdiff_small_big_reply`, `14-sinter-big-small/default/1m_sdiffstore_big_small_ms`, `14-sinter-big-small/default/1m_sdiffstore_big_small_reply`, `14-sinter-big-small/default/1m_sinter_big_small_ms`, `14-sinter-big-small/default/1m_sinter_big_small_reply`, `14-sinter-big-small/default/1m_sinter_small_big_ms`, `14-sinter-big-small/default/1m_sinter_small_big_reply`, `14-sinter-big-small/default/1m_sintercard_limit_ms`, `14-sinter-big-small/default/1m_sintercard_limit_reply`, `14-sinter-big-small/default/1m_sintercard_ms`, `14-sinter-big-small/default/1m_sintercard_reply`, `14-sinter-big-small/default/1m_sinterstore_ms`, `14-sinter-big-small/default/1m_sinterstore_reply`, `14-sinter-big-small/default/5m_big_card`, `14-sinter-big-small/default/5m_sdiff_small_big_ms`, `14-sinter-big-small/default/5m_sdiff_small_big_reply`, `14-sinter-big-small/default/5m_sdiffstore_big_small_ms`, `14-sinter-big-small/default/5m_sdiffstore_big_small_reply`, `14-sinter-big-small/default/5m_sinter_big_small_ms`, `14-sinter-big-small/default/5m_sinter_big_small_reply`, `14-sinter-big-small/default/5m_sinter_small_big_ms`, `14-sinter-big-small/default/5m_sinter_small_big_reply`, `14-sinter-big-small/default/5m_sintercard_limit_ms`, `14-sinter-big-small/default/5m_sintercard_limit_reply`, `14-sinter-big-small/default/5m_sintercard_ms`, `14-sinter-big-small/default/5m_sintercard_reply`, `14-sinter-big-small/default/5m_sinterstore_ms`, `14-sinter-big-small/default/5m_sinterstore_reply`, `14-sinter-big-small/n20m/20m_big_card`, `14-sinter-big-small/n20m/20m_sdiff_small_big_ms`, `14-sinter-big-small/n20m/20m_sdiff_small_big_reply`, `14-sinter-big-small/n20m/20m_sdiffstore_big_small_ms`, `14-sinter-big-small/n20m/20m_sdiffstore_big_small_reply`, `14-sinter-big-small/n20m/20m_sinter_big_small_ms`, `14-sinter-big-small/n20m/20m_sinter_big_small_reply`, `14-sinter-big-small/n20m/20m_sinter_small_big_ms`, `14-sinter-big-small/n20m/20m_sinter_small_big_reply`, `14-sinter-big-small/n20m/20m_sintercard_limit_ms`, `14-sinter-big-small/n20m/20m_sintercard_limit_reply`, `14-sinter-big-small/n20m/20m_sintercard_ms`, `14-sinter-big-small/n20m/20m_sintercard_reply`, `14-sinter-big-small/n20m/20m_sinterstore_ms`, `14-sinter-big-small/n20m/20m_sinterstore_reply`, `14-sinter-big-small/sunion/sunion_ms`, `14-sinter-big-small/sunion/sunion_reply`, `14-sinter-big-small/sunion/sunion_worst_sadd_ms`, `15-brpop-many-keys/c1000/blocked_after`, `15-brpop-many-keys/c1000/jobs_per_s`, `15-brpop-many-keys/c1000/lost`, `15-brpop-many-keys/c1000/ping_max_ms`, `15-brpop-many-keys/c1000/ping_p99_ms`, `15-brpop-many-keys/c1000x1/blocked_after`, `15-brpop-many-keys/c1000x1/jobs_per_s`, `15-brpop-many-keys/c1000x1/lost`, `15-brpop-many-keys/c1000x1/ping_max_ms`, `15-brpop-many-keys/c1000x1/ping_p99_ms`, `15-brpop-many-keys/c4000/blocked_after`, `15-brpop-many-keys/c4000/jobs_per_s`, `15-brpop-many-keys/c4000/lost`, `15-brpop-many-keys/c4000/ping_max_ms`, `15-brpop-many-keys/c4000/ping_p99_ms`, `16-random-sample/n100/bad_replies`, `16-random-sample/n100/hlen`, `16-random-sample/n100/hrandfield_10_us`, `16-random-sample/n100/hrandfield_10_wv_us`, `16-random-sample/n100/hrandfield_1_us`, `16-random-sample/n100/hrandfield_m10_us`, `16-random-sample/n100/hrandfield_m1_us`, `16-random-sample/n100/hrandfield_none_us`, `16-random-sample/n100/zcard`, `16-random-sample/n100/zrandmember_10_us`, `16-random-sample/n100/zrandmember_10_ws_us`, `16-random-sample/n100/zrandmember_1_us`, `16-random-sample/n100/zrandmember_m10_us`, `16-random-sample/n100/zrandmember_m1_us`, `16-random-sample/n100/zrandmember_none_us`, `16-random-sample/n10k/bad_replies`, `16-random-sample/n10k/hlen`, `16-random-sample/n10k/hrandfield_10_us`, `16-random-sample/n10k/hrandfield_10_wv_us`, `16-random-sample/n10k/hrandfield_1_us`, `16-random-sample/n10k/hrandfield_m10_us`, `16-random-sample/n10k/hrandfield_m1_us`, `16-random-sample/n10k/hrandfield_none_us`, `16-random-sample/n10k/zcard`, `16-random-sample/n10k/zrandmember_10_us`, `16-random-sample/n10k/zrandmember_10_ws_us`, `16-random-sample/n10k/zrandmember_1_us`, `16-random-sample/n10k/zrandmember_m10_us`, `16-random-sample/n10k/zrandmember_m1_us`, `16-random-sample/n10k/zrandmember_none_us`, `16-random-sample/n1m/bad_replies`, `16-random-sample/n1m/hlen`, `16-random-sample/n1m/hrandfield_10_us`, `16-random-sample/n1m/hrandfield_10_wv_us`, `16-random-sample/n1m/hrandfield_1_us`, `16-random-sample/n1m/hrandfield_m10_us`, `16-random-sample/n1m/hrandfield_m1_us`, `16-random-sample/n1m/hrandfield_none_us`, `16-random-sample/n1m/zcard`, `16-random-sample/n1m/zrandmember_10_us`, `16-random-sample/n1m/zrandmember_10_ws_us`, `16-random-sample/n1m/zrandmember_1_us`, `16-random-sample/n1m/zrandmember_m10_us`, `16-random-sample/n1m/zrandmember_m1_us`, `16-random-sample/n1m/zrandmember_none_us`, `17-set-memory/ints/bytes_per_member_10`, `17-set-memory/ints/bytes_per_member_100`, `17-set-memory/ints/bytes_per_member_1000`, `17-set-memory/ints/bytes_per_member_100000`, `17-set-memory/ints/bytes_per_member_1000000`, `17-set-memory/ints/bytes_per_member_3000000`, `17-set-memory/ints/bytes_per_member_3211264`, `17-set-memory/ints/bytes_per_member_3211265`, `17-set-memory/ints/encoding_10`, `17-set-memory/ints/encoding_100`, `17-set-memory/ints/encoding_1000`, `17-set-memory/ints/encoding_100000`, `17-set-memory/ints/encoding_1000000`, `17-set-memory/ints/encoding_3000000`, `17-set-memory/ints/encoding_3211264`, `17-set-memory/ints/encoding_3211265`, `17-set-memory/ints/load_1000000_s`, `17-set-memory/ints/load_100000_s`, `17-set-memory/ints/load_1000_s`, `17-set-memory/ints/load_100_s`, `17-set-memory/ints/load_10_s`, `17-set-memory/ints/load_3000000_s`, `17-set-memory/ints/load_3211264_s`, `17-set-memory/ints/load_3211265_s`, `17-set-memory/strings/bytes_per_member_10`, `17-set-memory/strings/bytes_per_member_100`, `17-set-memory/strings/bytes_per_member_1000`, `17-set-memory/strings/bytes_per_member_100000`, `17-set-memory/strings/bytes_per_member_1000000`, `17-set-memory/strings/bytes_per_member_3000000`, `17-set-memory/strings/bytes_per_member_3211264`, `17-set-memory/strings/bytes_per_member_3211265`, `17-set-memory/strings/encoding_10`, `17-set-memory/strings/encoding_100`, `17-set-memory/strings/encoding_1000`, `17-set-memory/strings/encoding_100000`, `17-set-memory/strings/encoding_1000000`, `17-set-memory/strings/encoding_3000000`, `17-set-memory/strings/encoding_3211264`, `17-set-memory/strings/encoding_3211265`, `17-set-memory/strings/load_1000000_s`, `17-set-memory/strings/load_100000_s`, `17-set-memory/strings/load_1000_s`, `17-set-memory/strings/load_100_s`, `17-set-memory/strings/load_10_s`, `17-set-memory/strings/load_3000000_s`, `17-set-memory/strings/load_3211264_s`, `17-set-memory/strings/load_3211265_s`, `21-list-memory/packed/bytes_per_element_10`, `21-list-memory/packed/bytes_per_element_100`, `21-list-memory/packed/bytes_per_element_1000`, `21-list-memory/packed/bytes_per_element_100000`, `21-list-memory/packed/encoding_10`, `21-list-memory/packed/encoding_100`, `21-list-memory/packed/encoding_1000`, `21-list-memory/packed/encoding_100000`, `21-list-memory/packed/load_100000_s`, `21-list-memory/packed/load_1000_s`, `21-list-memory/packed/load_100_s`, `21-list-memory/packed/load_10_s`, `21-list-memory/plain/bytes_per_element_10`, `21-list-memory/plain/bytes_per_element_100`, `21-list-memory/plain/bytes_per_element_1000`, `21-list-memory/plain/bytes_per_element_100000`, `21-list-memory/plain/encoding_10`, `21-list-memory/plain/encoding_100`, `21-list-memory/plain/encoding_1000`, `21-list-memory/plain/encoding_100000`, `21-list-memory/plain/load_100000_s`, `21-list-memory/plain/load_1000_s`, `21-list-memory/plain/load_100_s`, `21-list-memory/plain/load_10_s`, `21-list-memory/queue/bullmq_200000_bytes_per_element`, `21-list-memory/queue/memory_usage_bullmq_200000`, `21-list-memory/queue/memory_usage_rotated_200000`, `21-list-memory/queue/memory_usage_sawtooth_low_1000000`, `21-list-memory/queue/rotated_200000_bytes_per_element`, `21-list-memory/queue/sawtooth_low_1000000_bytes_per_element`, `21-list-memory/short/bytes_per_element_10`, `21-list-memory/short/bytes_per_element_100`, `21-list-memory/short/bytes_per_element_1000`, `21-list-memory/short/bytes_per_element_100000`, `21-list-memory/short/encoding_10`, `21-list-memory/short/encoding_100`, `21-list-memory/short/encoding_1000`, `21-list-memory/short/encoding_100000`, `21-list-memory/short/load_100000_s`, `21-list-memory/short/load_1000_s`, `21-list-memory/short/load_100_s`, `21-list-memory/short/load_10_s`, `22-scan-large-count/t4/dbsize`, `22-scan-large-count/t4/ping_max_ms`, `22-scan-large-count/t4/ping_p99_ms`, `22-scan-large-count/t4/scan_call_us`, `22-scan-large-count/t4/scan_calls`, `22-scan-large-count/t4/scan_returned`, `22-scan-large-count/t4/scan_server_us`, `23-pubsub-pattern-fanout/channel/delivered_per_s`, `23-pubsub-pattern-fanout/channel/delivery_p99_ms`, `23-pubsub-pattern-fanout/channel/lost`, `23-pubsub-pattern-fanout/channel/published_per_s`, `23-pubsub-pattern-fanout/pattern/delivered_per_s`, `23-pubsub-pattern-fanout/pattern/delivery_p99_ms`, `23-pubsub-pattern-fanout/pattern/lost`, `23-pubsub-pattern-fanout/pattern/published_per_s`, `24-snapshot-size/coll-default/keys`, `24-snapshot-size/coll-default/load_ms`, `24-snapshot-size/coll-default/save_ms`, `24-snapshot-size/coll-default/snapshot_mb`, `24-snapshot-size/coll-yes/keys`, `24-snapshot-size/coll-yes/load_ms`, `24-snapshot-size/coll-yes/save_ms`, `24-snapshot-size/coll-yes/snapshot_mb`, `24-snapshot-size/issue-default/keys`, `24-snapshot-size/issue-default/load_ms`, `24-snapshot-size/issue-default/save_ms`, `24-snapshot-size/issue-default/snapshot_mb`, `24-snapshot-size/issue-yes/keys`, `24-snapshot-size/issue-yes/load_ms`, `24-snapshot-size/issue-yes/save_ms`, `24-snapshot-size/issue-yes/snapshot_mb`, `25-centrifuge-scripts-publish/publish/publish_8x16_per_s`, `25-centrifuge-scripts-publish/publish/publish_p16_per_s`, `25-centrifuge-scripts-publish/scripts/add_calls_per_s`, `25-centrifuge-scripts-publish/scripts/history_calls_per_s`, `26-vector-sets-ann/glove100_100k/bytes_per_vector`, `26-vector-sets-ann/glove100_100k/ef`, `26-vector-sets-ann/glove100_100k/recall_at_10`, `26-vector-sets-ann/glove100_100k/rss_per_vector`, `26-vector-sets-ann/glove100_100k/vadd_per_s`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c1`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c100`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c16`, `26-vector-sets-ann/glove100_100k/vsim_qps_c1`, `26-vector-sets-ann/glove100_100k/vsim_qps_c100`, `26-vector-sets-ann/glove100_100k/vsim_qps_c16`, `26-vector-sets-ann/laion768_100k/bytes_per_vector`, `26-vector-sets-ann/laion768_100k/ef`, `26-vector-sets-ann/laion768_100k/recall_at_10`, `26-vector-sets-ann/laion768_100k/rss_per_vector`, `26-vector-sets-ann/laion768_100k/vadd_per_s`, `26-vector-sets-ann/laion768_100k/vsim_p99_ms_c1`, `26-vector-sets-ann/laion768_100k/vsim_p99_ms_c100`, `26-vector-sets-ann/laion768_100k/vsim_p99_ms_c16`, `26-vector-sets-ann/laion768_100k/vsim_qps_c1`, `26-vector-sets-ann/laion768_100k/vsim_qps_c100`, `26-vector-sets-ann/laion768_100k/vsim_qps_c16`, `27-ratelimit-restarted/t2/checks_per_s_bg0k`, `27-ratelimit-restarted/t2/checks_per_s_bg100k`, `27-ratelimit-restarted/t2/checks_per_s_bg50k`, `27-ratelimit-restarted/t2/p99_ms_bg0k`, `27-ratelimit-restarted/t2/p99_ms_bg100k`, `27-ratelimit-restarted/t2/p99_ms_bg50k`, `27-ratelimit-restarted/t2/set_p100_per_s`, `27-ratelimit-restarted/t2/set_p16_per_s`, `28-ft-hnsw/beside/getset_ops_beside_build`, `28-ft-hnsw/beside/getset_p99_ms_beside_build`, `28-ft-hnsw/beside/ingest_docs_per_s_beside`, `28-ft-hnsw/beside/knn_p50_ms_beside_ingest`, `28-ft-hnsw/pipeline-n3/acked_docs_per_s`, `28-ft-hnsw/pipeline-n3/build_docs_per_s`, `28-ft-hnsw/pipeline-n3/knn_p99_ms_ef100`, `28-ft-hnsw/pipeline-n3/knn_qps_ef100`, `28-ft-hnsw/pipeline-n3/knn_recall_at_10`, `28-ft-hnsw/pipeline-n3/rss_per_doc`, `28-ft-hnsw/pipeline/acked_docs_per_s`, `28-ft-hnsw/pipeline/build_docs_per_s`, `28-ft-hnsw/pipeline/knn_p99_ms_ef100`, `28-ft-hnsw/pipeline/knn_qps_ef100`, `28-ft-hnsw/pipeline/knn_recall_at_10`, `28-ft-hnsw/pipeline/rss_per_doc`, `30-script-call-cost/scripts/lock_calls_per_s`, `30-script-call-cost/scripts/lock_cpu_us_per_call`, `30-script-call-cost/scripts/lock_tag_calls_per_s`, `30-script-call-cost/scripts/lock_tag_cpu_us_per_call`, `30-script-call-cost/scripts/return1_calls_per_s`, `30-script-call-cost/scripts/return1_cpu_us_per_call`, `30-script-call-cost/scripts/return1_tag_calls_per_s`, `30-script-call-cost/scripts/return1_tag_cpu_us_per_call`, `30-script-call-cost/scripts/tyk_calls_per_s`, `30-script-call-cost/scripts/tyk_cpu_us_per_call`, `30-script-call-cost/scripts/tyk_tag_calls_per_s`, `30-script-call-cost/scripts/tyk_tag_cpu_us_per_call`, `32-default-threads/shared/default_threads`, `32-default-threads/shared/get_c50_rps_best`, `32-default-threads/shared/get_c50_rps_best_threads`, `32-default-threads/shared/get_c50_rps_default`, `32-default-threads/shared/get_c50_rps_default_vs_best`, `32-default-threads/shared/pubsub_lost`, `32-default-threads/shared/pubsub_per_s_best`, `32-default-threads/shared/pubsub_per_s_best_threads`, `32-default-threads/shared/pubsub_per_s_default`, `32-default-threads/shared/pubsub_per_s_default_vs_best`, `32-default-threads/shared/set_p16_rps_best`, `32-default-threads/shared/set_p16_rps_best_threads`, `32-default-threads/shared/set_p16_rps_default`, `32-default-threads/shared/set_p16_rps_default_vs_best`, `32-default-threads/shared/xadd5_rps_best`, `32-default-threads/shared/xadd5_rps_best_threads`, `32-default-threads/shared/xadd5_rps_default`, `32-default-threads/shared/xadd5_rps_default_vs_best`, `33-ft-aggregate-groupby/docs2m/avg_groups`, `33-ft-aggregate-groupby/docs2m/avg_ms`, `33-ft-aggregate-groupby/docs2m/bytes_per_doc`, `33-ft-aggregate-groupby/docs2m/count_groups`, `33-ft-aggregate-groupby/docs2m/count_ms`, `33-ft-aggregate-groupby/docs2m/filtered_groups`, `33-ft-aggregate-groupby/docs2m/filtered_ms`, `33-ft-aggregate-groupby/docs2m/load_s`, `33-ft-aggregate-groupby/docs2m/postings_ids_mib`, `33-ft-aggregate-groupby/docs2m/postings_numeric_mib`, `33-ft-aggregate-groupby/docs2m/postings_tag_mib`, `33-ft-aggregate-groupby/docs2m/rss_loaded_mib`, `33-ft-aggregate-groupby/docs2m/rss_peak_load_mib`, `33-ft-aggregate-groupby/docs2m/rss_peak_mib`, `33-ft-aggregate-groupby/docs2m/text_docs_mib`, `33-ft-aggregate-groupby/docs2m/text_postings_mib`, `33-ft-aggregate-groupby/docs2m/text_terms_mib`, `33-ft-aggregate-groupby/docs2m/used_memory_mib`, `34-kong-ratelimit/default/eval_plain_keys_without_ttl`, `34-kong-ratelimit/default/eval_plain_ops_c200`, `34-kong-ratelimit/default/eval_plain_ops_c500`, `34-kong-ratelimit/default/eval_plain_p99_ms_c200`, `34-kong-ratelimit/default/eval_plain_p99_ms_c500`, `34-kong-ratelimit/default/eval_tag_keys_without_ttl`, `34-kong-ratelimit/default/eval_tag_ops_c200`, `34-kong-ratelimit/default/eval_tag_ops_c500`, `34-kong-ratelimit/default/eval_tag_p99_ms_c200`, `34-kong-ratelimit/default/eval_tag_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_plain_ops_c200`, `34-kong-ratelimit/default/evalsha_plain_ops_c500`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_tag_ops_c200`, `34-kong-ratelimit/default/evalsha_tag_ops_c500`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c500`, `34-kong-ratelimit/serial/eval_plain_keys_without_ttl`, `34-kong-ratelimit/serial/eval_plain_ops_c200`, `34-kong-ratelimit/serial/eval_plain_ops_c500`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c200`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c500`, `34-kong-ratelimit/serial/eval_tag_keys_without_ttl`, `34-kong-ratelimit/serial/eval_tag_ops_c200`, `34-kong-ratelimit/serial/eval_tag_ops_c500`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c200`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_plain_ops_c200`, `34-kong-ratelimit/serial/evalsha_plain_ops_c500`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_tag_ops_c200`, `34-kong-ratelimit/serial/evalsha_tag_ops_c500`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c500`, `35-tokio-pipelined-reads/tokio/set_1k_p16_per_s`, `35-tokio-pipelined-reads/tokio/set_4k_p32_per_s`, `35-tokio-pipelined-reads/tokio/small_rcvbuf_pipeline_ok`, `35-tokio-pipelined-reads/tokio/small_rcvbuf_pipeline_s`, `37-zrandmember-by-count/n100k/bad_replies`, `37-zrandmember-by-count/n100k/c1000_srv_us`, `37-zrandmember-by-count/n100k/c1000_us`, `37-zrandmember-by-count/n100k/c1000_ws_srv_us`, `37-zrandmember-by-count/n100k/c1000_ws_us`, `37-zrandmember-by-count/n100k/c10_srv_us`, `37-zrandmember-by-count/n100k/c10_us`, `37-zrandmember-by-count/n100k/c10_ws_srv_us`, `37-zrandmember-by-count/n100k/c10_ws_us`, `37-zrandmember-by-count/n100k/c1_srv_us`, `37-zrandmember-by-count/n100k/c1_us`, `37-zrandmember-by-count/n100k/c1_ws_srv_us`, `37-zrandmember-by-count/n100k/c1_ws_us`, `37-zrandmember-by-count/n100k/m1000_srv_us`, `37-zrandmember-by-count/n100k/m1000_us`, `37-zrandmember-by-count/n100k/m1000_ws_srv_us`, `37-zrandmember-by-count/n100k/m1000_ws_us`, `37-zrandmember-by-count/n100k/m10_srv_us`, `37-zrandmember-by-count/n100k/m10_us`, `37-zrandmember-by-count/n100k/m10_ws_srv_us`, `37-zrandmember-by-count/n100k/m10_ws_us`, `37-zrandmember-by-count/n100k/none_srv_us`, `37-zrandmember-by-count/n100k/none_us`, `37-zrandmember-by-count/n100k/zcard`, `37-zrandmember-by-count/n1k/bad_replies`, `37-zrandmember-by-count/n1k/c1000_srv_us`, `37-zrandmember-by-count/n1k/c1000_us`, `37-zrandmember-by-count/n1k/c1000_ws_srv_us`, `37-zrandmember-by-count/n1k/c1000_ws_us`, `37-zrandmember-by-count/n1k/c10_srv_us`, `37-zrandmember-by-count/n1k/c10_us`, `37-zrandmember-by-count/n1k/c10_ws_srv_us`, `37-zrandmember-by-count/n1k/c10_ws_us`, `37-zrandmember-by-count/n1k/c1_srv_us`, `37-zrandmember-by-count/n1k/c1_us`, `37-zrandmember-by-count/n1k/c1_ws_srv_us`, `37-zrandmember-by-count/n1k/c1_ws_us`, `37-zrandmember-by-count/n1k/m1000_srv_us`, `37-zrandmember-by-count/n1k/m1000_us`, `37-zrandmember-by-count/n1k/m1000_ws_srv_us`, `37-zrandmember-by-count/n1k/m1000_ws_us`, `37-zrandmember-by-count/n1k/m10_srv_us`, `37-zrandmember-by-count/n1k/m10_us`, `37-zrandmember-by-count/n1k/m10_ws_srv_us`, `37-zrandmember-by-count/n1k/m10_ws_us`, `37-zrandmember-by-count/n1k/none_srv_us`, `37-zrandmember-by-count/n1k/none_us`, `37-zrandmember-by-count/n1k/zcard`, `37-zrandmember-by-count/n1m/bad_replies`, `37-zrandmember-by-count/n1m/c1000_srv_us`, `37-zrandmember-by-count/n1m/c1000_us`, `37-zrandmember-by-count/n1m/c1000_ws_srv_us`, `37-zrandmember-by-count/n1m/c1000_ws_us`, `37-zrandmember-by-count/n1m/c10_srv_us`, `37-zrandmember-by-count/n1m/c10_us`, `37-zrandmember-by-count/n1m/c10_ws_srv_us`, `37-zrandmember-by-count/n1m/c10_ws_us`, `37-zrandmember-by-count/n1m/c1_srv_us`, `37-zrandmember-by-count/n1m/c1_us`, `37-zrandmember-by-count/n1m/c1_ws_srv_us`, `37-zrandmember-by-count/n1m/c1_ws_us`, `37-zrandmember-by-count/n1m/m1000_srv_us`, `37-zrandmember-by-count/n1m/m1000_us`, `37-zrandmember-by-count/n1m/m1000_ws_srv_us`, `37-zrandmember-by-count/n1m/m1000_ws_us`, `37-zrandmember-by-count/n1m/m10_srv_us`, `37-zrandmember-by-count/n1m/m10_us`, `37-zrandmember-by-count/n1m/m10_ws_srv_us`, `37-zrandmember-by-count/n1m/m10_ws_us`, `37-zrandmember-by-count/n1m/none_srv_us`, `37-zrandmember-by-count/n1m/none_us`, `37-zrandmember-by-count/n1m/zcard`, `42-alone-scripts-mix/default/appwrite_ops_c200`, `42-alone-scripts-mix/default/appwrite_ops_c500`, `42-alone-scripts-mix/default/appwrite_p50_ms_c200`, `42-alone-scripts-mix/default/appwrite_p50_ms_c500`, `42-alone-scripts-mix/default/appwrite_p999_ms_c200`, `42-alone-scripts-mix/default/appwrite_p999_ms_c500`, `42-alone-scripts-mix/default/appwrite_p99_ms_c200`, `42-alone-scripts-mix/default/appwrite_p99_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_ops_c200`, `42-alone-scripts-mix/default/appwrite_tag_ops_c500`, `42-alone-scripts-mix/default/appwrite_tag_p50_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p50_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_p999_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p999_ms_c500`, `42-alone-scripts-mix/default/appwrite_tag_p99_ms_c200`, `42-alone-scripts-mix/default/appwrite_tag_p99_ms_c500`, `42-alone-scripts-mix/default/cad_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/cad_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/cad_ops_c200`, `42-alone-scripts-mix/default/cad_ops_c500`, `42-alone-scripts-mix/default/cad_p50_ms_c200`, `42-alone-scripts-mix/default/cad_p50_ms_c500`, `42-alone-scripts-mix/default/cad_p999_ms_c200`, `42-alone-scripts-mix/default/cad_p999_ms_c500`, `42-alone-scripts-mix/default/cad_p99_ms_c200`, `42-alone-scripts-mix/default/cad_p99_ms_c500`, `42-alone-scripts-mix/default/cad_tag_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/cad_tag_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/cad_tag_ops_c200`, `42-alone-scripts-mix/default/cad_tag_ops_c500`, `42-alone-scripts-mix/default/cad_tag_p50_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p50_ms_c500`, `42-alone-scripts-mix/default/cad_tag_p999_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p999_ms_c500`, `42-alone-scripts-mix/default/cad_tag_p99_ms_c200`, `42-alone-scripts-mix/default/cad_tag_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/nextcloud_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_ops_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_ops_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p50_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p50_ms_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p999_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p999_ms_c500`, `42-alone-scripts-mix/default/nextcloud_noscript_p99_ms_c200`, `42-alone-scripts-mix/default/nextcloud_noscript_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_ops_c200`, `42-alone-scripts-mix/default/nextcloud_ops_c500`, `42-alone-scripts-mix/default/nextcloud_p50_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p50_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p999_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p999_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p99_ms_c200`, `42-alone-scripts-mix/default/nextcloud_p99_ms_c500`, `42-alone-scripts-mix/default/nextcloud_p99_over_noscript_c200`, `42-alone-scripts-mix/default/nextcloud_p99_over_noscript_c500`, `42-alone-scripts-mix/default/superset_cad_deleted_pct_c200`, `42-alone-scripts-mix/default/superset_cad_deleted_pct_c500`, `42-alone-scripts-mix/default/superset_ops_c200`, `42-alone-scripts-mix/default/superset_ops_c500`, `42-alone-scripts-mix/default/superset_p50_ms_c200`, `42-alone-scripts-mix/default/superset_p50_ms_c500`, `42-alone-scripts-mix/default/superset_p999_ms_c200`, `42-alone-scripts-mix/default/superset_p999_ms_c500`, `42-alone-scripts-mix/default/superset_p99_ms_c200`, `42-alone-scripts-mix/default/superset_p99_ms_c500`, `43-slab-churn/b100-c10/load_rss_mib`, `43-slab-churn/b100-c10/load_used_mib`, `43-slab-churn/b100-c10/peak_rss_mib`, `43-slab-churn/b100-c10/peak_vs_off`, `43-slab-churn/b100-c10/peak_x_load`, `43-slab-churn/b100-c10/peak_x_load_off`, `43-slab-churn/b100-c10/settled_rss_mib`, `43-slab-churn/b100-c10/settled_used_mib`, `43-slab-churn/b100-c10/settled_x_load`, `43-slab-churn/b100-c20/load_rss_mib`, `43-slab-churn/b100-c20/load_used_mib`, `43-slab-churn/b100-c20/peak_rss_mib`, `43-slab-churn/b100-c20/peak_vs_off`, `43-slab-churn/b100-c20/peak_x_load`, `43-slab-churn/b100-c20/peak_x_load_off`, `43-slab-churn/b100-c20/settled_rss_mib`, `43-slab-churn/b100-c20/settled_used_mib`, `43-slab-churn/b100-c20/settled_x_load`, `43-slab-churn/kb1-c10/load_rss_mib`, `43-slab-churn/kb1-c10/load_used_mib`, `43-slab-churn/kb1-c10/peak_rss_mib`, `43-slab-churn/kb1-c10/peak_vs_off`, `43-slab-churn/kb1-c10/peak_x_load`, `43-slab-churn/kb1-c10/peak_x_load_off`, `43-slab-churn/kb1-c10/settled_rss_mib`, `43-slab-churn/kb1-c10/settled_used_mib`, `43-slab-churn/kb1-c10/settled_x_load`, `43-slab-churn/kb1-c20/load_rss_mib`, `43-slab-churn/kb1-c20/load_used_mib`, `43-slab-churn/kb1-c20/peak_rss_mib`, `43-slab-churn/kb1-c20/peak_vs_off`, `43-slab-churn/kb1-c20/peak_x_load`, `43-slab-churn/kb1-c20/peak_x_load_off`, `43-slab-churn/kb1-c20/settled_rss_mib`, `43-slab-churn/kb1-c20/settled_used_mib`, `43-slab-churn/kb1-c20/settled_x_load`, `43-slab-churn/mixed-c10/load_rss_mib`, `43-slab-churn/mixed-c10/load_used_mib`, `43-slab-churn/mixed-c10/peak_rss_mib`, `43-slab-churn/mixed-c10/peak_x_load`, `43-slab-churn/mixed-c10/settled_rss_mib`, `43-slab-churn/mixed-c10/settled_used_mib`, `43-slab-churn/mixed-c10/settled_x_load`, `43-slab-churn/mixed-c20/load_rss_mib`, `43-slab-churn/mixed-c20/load_used_mib`, `43-slab-churn/mixed-c20/peak_rss_mib`, `43-slab-churn/mixed-c20/peak_x_load`, `43-slab-churn/mixed-c20/settled_rss_mib`, `43-slab-churn/mixed-c20/settled_used_mib`, `43-slab-churn/mixed-c20/settled_x_load`, `43-slab-churn/pass-latency/get_ops_per_s_pass`, `43-slab-churn/pass-latency/get_p999_ms`, `43-slab-churn/pass-latency/get_p99_excess_ms`, `43-slab-churn/pass-latency/get_p99_idle_ms`, `43-slab-churn/pass-latency/get_p99_ms`, `43-slab-churn/pass-latency/get_p99_pass_over_idle`, `43-slab-churn/pass-latency/pass_s`, `43-slab-churn/pass-latency/set_ops_per_s_pass`, `43-slab-churn/pass-latency/set_p999_ms`, `43-slab-churn/pass-latency/set_p99_excess_ms`, `43-slab-churn/pass-latency/set_p99_idle_ms`, `43-slab-churn/pass-latency/set_p99_ms`, `43-slab-churn/pass-latency/set_p99_pass_over_idle`, `43-slab-churn/snapshot/bgsave_rss_mib`, `43-slab-churn/snapshot/final_rss_mib`, `43-slab-churn/snapshot/final_used_mib`, `43-slab-churn/snapshot/final_x_used`, `43-slab-churn/snapshot/load_rss_mib`, `43-slab-churn/snapshot/peak_rss_mib`, `43-slab-churn/snapshot/rewrite_rss_mib`, `45-json-embedding-memory/flat/bytes_per_doc`, `45-json-embedding-memory/flat/get_same`, `45-json-embedding-memory/flat/json_debug_memory_embedding`, `45-json-embedding-memory/flat/knn_hits`, `45-json-embedding-memory/flat/load_s`, `45-json-embedding-memory/flat/memory_usage_per_doc`, `45-json-embedding-memory/flat/peak_per_doc`, `45-json-embedding-memory/flat/rss_per_doc`, `45-json-embedding-memory/hnsw/bytes_per_doc`, `45-json-embedding-memory/hnsw/get_same`, `45-json-embedding-memory/hnsw/json_debug_memory_embedding`, `45-json-embedding-memory/hnsw/knn_hits`, `45-json-embedding-memory/hnsw/load_s`, `45-json-embedding-memory/hnsw/memory_usage_per_doc`, `45-json-embedding-memory/hnsw/peak_per_doc`, `45-json-embedding-memory/hnsw/rss_per_doc`, `45-json-embedding-memory/plain/bytes_per_doc`, `45-json-embedding-memory/plain/get_same`, `45-json-embedding-memory/plain/json_debug_memory_embedding`, `45-json-embedding-memory/plain/load_s`, `45-json-embedding-memory/plain/memory_usage_per_doc`, `45-json-embedding-memory/plain/number_forms_kept`, `45-json-embedding-memory/plain/peak_per_doc`, `45-json-embedding-memory/plain/rss_per_doc`, `46-values-near-slab-limits/near-2k/cpu_step_2016_2028`, `46-values-near-slab-limits/near-2k/cpu_us_1900`, `46-values-near-slab-limits/near-2k/cpu_us_2000`, `46-values-near-slab-limits/near-2k/cpu_us_2016`, `46-values-near-slab-limits/near-2k/cpu_us_2028`, `46-values-near-slab-limits/near-2k/cpu_us_2100`, `46-values-near-slab-limits/near-2k/cpu_us_2200`, `46-values-near-slab-limits/near-2k/rss_b_1900`, `46-values-near-slab-limits/near-2k/rss_b_2000`, `46-values-near-slab-limits/near-2k/rss_b_2016`, `46-values-near-slab-limits/near-2k/rss_b_2028`, `46-values-near-slab-limits/near-2k/rss_b_2100`, `46-values-near-slab-limits/near-2k/rss_b_2200`, `46-values-near-slab-limits/near-2k/set_kops_1900`, `46-values-near-slab-limits/near-2k/set_kops_2000`, `46-values-near-slab-limits/near-2k/set_kops_2016`, `46-values-near-slab-limits/near-2k/set_kops_2028`, `46-values-near-slab-limits/near-2k/set_kops_2100`, `46-values-near-slab-limits/near-2k/set_kops_2200`, `46-values-near-slab-limits/near-2k/step_2016_2028`, `46-values-near-slab-limits/near-2k/used_b_1900`, `46-values-near-slab-limits/near-2k/used_b_2000`, `46-values-near-slab-limits/near-2k/used_b_2016`, `46-values-near-slab-limits/near-2k/used_b_2028`, `46-values-near-slab-limits/near-2k/used_b_2100`, `46-values-near-slab-limits/near-2k/used_b_2200`, `46-values-near-slab-limits/near-2k/worst_overhead_pct`, `46-values-near-slab-limits/near-4k/cpu_step_4048_4056`, `46-values-near-slab-limits/near-4k/cpu_step_4064_4072`, `46-values-near-slab-limits/near-4k/cpu_step_4088_4100`, `46-values-near-slab-limits/near-4k/cpu_us_3500`, `46-values-near-slab-limits/near-4k/cpu_us_3600`, `46-values-near-slab-limits/near-4k/cpu_us_3700`, `46-values-near-slab-limits/near-4k/cpu_us_3800`, `46-values-near-slab-limits/near-4k/cpu_us_3900`, `46-values-near-slab-limits/near-4k/cpu_us_4000`, `46-values-near-slab-limits/near-4k/cpu_us_4048`, `46-values-near-slab-limits/near-4k/cpu_us_4056`, `46-values-near-slab-limits/near-4k/cpu_us_4064`, `46-values-near-slab-limits/near-4k/cpu_us_4072`, `46-values-near-slab-limits/near-4k/cpu_us_4088`, `46-values-near-slab-limits/near-4k/cpu_us_4100`, `46-values-near-slab-limits/near-4k/cpu_us_4200`, `46-values-near-slab-limits/near-4k/cpu_us_4300`, `46-values-near-slab-limits/near-4k/cpu_us_4400`, `46-values-near-slab-limits/near-4k/cpu_us_4500`, `46-values-near-slab-limits/near-4k/rss_b_3500`, `46-values-near-slab-limits/near-4k/rss_b_3600`, `46-values-near-slab-limits/near-4k/rss_b_3700`, `46-values-near-slab-limits/near-4k/rss_b_3800`, `46-values-near-slab-limits/near-4k/rss_b_3900`, `46-values-near-slab-limits/near-4k/rss_b_4000`, `46-values-near-slab-limits/near-4k/rss_b_4048`, `46-values-near-slab-limits/near-4k/rss_b_4056`, `46-values-near-slab-limits/near-4k/rss_b_4064`, `46-values-near-slab-limits/near-4k/rss_b_4072`, `46-values-near-slab-limits/near-4k/rss_b_4088`, `46-values-near-slab-limits/near-4k/rss_b_4100`, `46-values-near-slab-limits/near-4k/rss_b_4200`, `46-values-near-slab-limits/near-4k/rss_b_4300`, `46-values-near-slab-limits/near-4k/rss_b_4400`, `46-values-near-slab-limits/near-4k/rss_b_4500`, `46-values-near-slab-limits/near-4k/set_kops_3500`, `46-values-near-slab-limits/near-4k/set_kops_3600`, `46-values-near-slab-limits/near-4k/set_kops_3700`, `46-values-near-slab-limits/near-4k/set_kops_3800`, `46-values-near-slab-limits/near-4k/set_kops_3900`, `46-values-near-slab-limits/near-4k/set_kops_4000`, `46-values-near-slab-limits/near-4k/set_kops_4048`, `46-values-near-slab-limits/near-4k/set_kops_4056`, `46-values-near-slab-limits/near-4k/set_kops_4064`, `46-values-near-slab-limits/near-4k/set_kops_4072`, `46-values-near-slab-limits/near-4k/set_kops_4088`, `46-values-near-slab-limits/near-4k/set_kops_4100`, `46-values-near-slab-limits/near-4k/set_kops_4200`, `46-values-near-slab-limits/near-4k/set_kops_4300`, `46-values-near-slab-limits/near-4k/set_kops_4400`, `46-values-near-slab-limits/near-4k/set_kops_4500`, `46-values-near-slab-limits/near-4k/step_4048_4056`, `46-values-near-slab-limits/near-4k/step_4064_4072`, `46-values-near-slab-limits/near-4k/step_4088_4100`, `46-values-near-slab-limits/near-4k/used_b_3500`, `46-values-near-slab-limits/near-4k/used_b_3600`, `46-values-near-slab-limits/near-4k/used_b_3700`, `46-values-near-slab-limits/near-4k/used_b_3800`, `46-values-near-slab-limits/near-4k/used_b_3900`, `46-values-near-slab-limits/near-4k/used_b_4000`, `46-values-near-slab-limits/near-4k/used_b_4048`, `46-values-near-slab-limits/near-4k/used_b_4056`, `46-values-near-slab-limits/near-4k/used_b_4064`, `46-values-near-slab-limits/near-4k/used_b_4072`, `46-values-near-slab-limits/near-4k/used_b_4088`, `46-values-near-slab-limits/near-4k/used_b_4100`, `46-values-near-slab-limits/near-4k/used_b_4200`, `46-values-near-slab-limits/near-4k/used_b_4300`, `46-values-near-slab-limits/near-4k/used_b_4400`, `46-values-near-slab-limits/near-4k/used_b_4500`, `46-values-near-slab-limits/near-4k/worst_overhead_pct`, `46-values-near-slab-limits/near-max/cpu_step_26192_26208`, `46-values-near-slab-limits/near-max/cpu_us_24000`, `46-values-near-slab-limits/near-max/cpu_us_25000`, `46-values-near-slab-limits/near-max/cpu_us_26000`, `46-values-near-slab-limits/near-max/cpu_us_26192`, `46-values-near-slab-limits/near-max/cpu_us_26208`, `46-values-near-slab-limits/near-max/cpu_us_27000`, `46-values-near-slab-limits/near-max/cpu_us_28000`, `46-values-near-slab-limits/near-max/rss_b_24000`, `46-values-near-slab-limits/near-max/rss_b_25000`, `46-values-near-slab-limits/near-max/rss_b_26000`, `46-values-near-slab-limits/near-max/rss_b_26192`, `46-values-near-slab-limits/near-max/rss_b_26208`, `46-values-near-slab-limits/near-max/rss_b_27000`, `46-values-near-slab-limits/near-max/rss_b_28000`, `46-values-near-slab-limits/near-max/set_kops_24000`, `46-values-near-slab-limits/near-max/set_kops_25000`, `46-values-near-slab-limits/near-max/set_kops_26000`, `46-values-near-slab-limits/near-max/set_kops_26192`, `46-values-near-slab-limits/near-max/set_kops_26208`, `46-values-near-slab-limits/near-max/set_kops_27000`, `46-values-near-slab-limits/near-max/set_kops_28000`, `46-values-near-slab-limits/near-max/step_26192_26208`, `46-values-near-slab-limits/near-max/used_b_24000`, `46-values-near-slab-limits/near-max/used_b_25000`, `46-values-near-slab-limits/near-max/used_b_26000`, `46-values-near-slab-limits/near-max/used_b_26192`, `46-values-near-slab-limits/near-max/used_b_26208`, `46-values-near-slab-limits/near-max/used_b_27000`, `46-values-near-slab-limits/near-max/used_b_28000`, `46-values-near-slab-limits/near-max/worst_overhead_pct`, `47-bgsave-collections/hash/bgsave_ok`, `47-bgsave-collections/hash/bgsave_s`, `47-bgsave-collections/hash/cgroup_growth_mib`, `47-bgsave-collections/hash/dirty_peak_mib`, `47-bgsave-collections/hash/dump_mib`, `47-bgsave-collections/hash/growth_mib`, `47-bgsave-collections/hash/idle_mib`, `47-bgsave-collections/hash/peak_mib`, `47-bgsave-collections/hash/peak_x_idle`, `47-bgsave-collections/hash/worst_write_ms`, `47-bgsave-collections/hash/writes`, `47-bgsave-collections/zset/bgsave_ok`, `47-bgsave-collections/zset/bgsave_s`, `47-bgsave-collections/zset/cgroup_growth_mib`, `47-bgsave-collections/zset/dirty_peak_mib`, `47-bgsave-collections/zset/dump_mib`, `47-bgsave-collections/zset/growth_mib`, `47-bgsave-collections/zset/idle_mib`, `47-bgsave-collections/zset/peak_mib`, `47-bgsave-collections/zset/peak_x_idle`, `47-bgsave-collections/zset/worst_write_ms`, `47-bgsave-collections/zset/writes`, `48-zset-rank-range/n100k/bad_replies`, `48-zset-rank-range/n100k/zadd_new_srv_us`, `48-zset-rank-range/n100k/zcard`, `48-zset-rank-range/n100k/zcard_after`, `48-zset-rank-range/n100k/zcount_srv_us`, `48-zset-rank-range/n100k/zcount_us`, `48-zset-rank-range/n100k/zincrby_move_srv_us`, `48-zset-rank-range/n100k/zrange_deep_srv_us`, `48-zset-rank-range/n100k/zrange_deep_us`, `48-zset-rank-range/n100k/zrangebyscore_10_srv_us`, `48-zset-rank-range/n100k/zrangebyscore_10_us`, `48-zset-rank-range/n100k/zrangebyscore_off_srv_us`, `48-zset-rank-range/n100k/zrangebyscore_off_us`, `48-zset-rank-range/n100k/zrank_srv_us`, `48-zset-rank-range/n100k/zrank_us`, `48-zset-rank-range/n100k/zrem_srv_us`, `48-zset-rank-range/n100k/zrevrank_srv_us`, `48-zset-rank-range/n100k/zrevrank_us`, `48-zset-rank-range/n1k/bad_replies`, `48-zset-rank-range/n1k/zadd_new_srv_us`, `48-zset-rank-range/n1k/zcard`, `48-zset-rank-range/n1k/zcard_after`, `48-zset-rank-range/n1k/zcount_srv_us`, `48-zset-rank-range/n1k/zcount_us`, `48-zset-rank-range/n1k/zincrby_move_srv_us`, `48-zset-rank-range/n1k/zrange_deep_srv_us`, `48-zset-rank-range/n1k/zrange_deep_us`, `48-zset-rank-range/n1k/zrangebyscore_10_srv_us`, `48-zset-rank-range/n1k/zrangebyscore_10_us`, `48-zset-rank-range/n1k/zrangebyscore_off_srv_us`, `48-zset-rank-range/n1k/zrangebyscore_off_us`, `48-zset-rank-range/n1k/zrank_srv_us`, `48-zset-rank-range/n1k/zrank_us`, `48-zset-rank-range/n1k/zrem_srv_us`, `48-zset-rank-range/n1k/zrevrank_srv_us`, `48-zset-rank-range/n1k/zrevrank_us`, `48-zset-rank-range/n1m/bad_replies`, `48-zset-rank-range/n1m/zadd_new_srv_us`, `48-zset-rank-range/n1m/zcard`, `48-zset-rank-range/n1m/zcard_after`, `48-zset-rank-range/n1m/zcount_srv_us`, `48-zset-rank-range/n1m/zcount_us`, `48-zset-rank-range/n1m/zincrby_move_srv_us`, `48-zset-rank-range/n1m/zrange_deep_srv_us`, `48-zset-rank-range/n1m/zrange_deep_us`, `48-zset-rank-range/n1m/zrangebyscore_10_srv_us`, `48-zset-rank-range/n1m/zrangebyscore_10_us`, `48-zset-rank-range/n1m/zrangebyscore_off_srv_us`, `48-zset-rank-range/n1m/zrangebyscore_off_us`, `48-zset-rank-range/n1m/zrank_srv_us`, `48-zset-rank-range/n1m/zrank_us`, `48-zset-rank-range/n1m/zrem_srv_us`, `48-zset-rank-range/n1m/zrevrank_srv_us`, `48-zset-rank-range/n1m/zrevrank_us`, `52-small-lists-memory/load-batch/list_len`, `52-small-lists-memory/load-batch/push_s`, `52-small-lists-memory/load-batch/rss_per_element`, `52-small-lists-memory/load-batch/usage_one`, `52-small-lists-memory/load-batch/used_per_element`, `52-small-lists-memory/load/list_len`, `52-small-lists-memory/load/push_s`, `52-small-lists-memory/load/rss_per_element`, `52-small-lists-memory/load/usage_one`, `52-small-lists-memory/load/used_per_element`, `52-small-lists-memory/size32/list_len`, `52-small-lists-memory/size32/push_s`, `52-small-lists-memory/size32/rss_per_element`, `52-small-lists-memory/size32/usage_one`, `52-small-lists-memory/size32/used_per_element`, `52-small-lists-memory/size64/list_len`, `52-small-lists-memory/size64/push_s`, `52-small-lists-memory/size64/rss_per_element`, `52-small-lists-memory/size64/usage_one`, `52-small-lists-memory/size64/used_per_element`, `52-small-lists-memory/timeline/list_len`, `52-small-lists-memory/timeline/push_s`, `52-small-lists-memory/timeline/rss_per_element`, `52-small-lists-memory/timeline/usage_one`, `52-small-lists-memory/timeline/used_per_element`, `52-small-lists-memory/tiny/list_len`, `52-small-lists-memory/tiny/push_s`, `52-small-lists-memory/tiny/rss_per_element`, `52-small-lists-memory/tiny/usage_one`, `52-small-lists-memory/tiny/used_per_element`, `53-large-string-writes/s64m/append_1k_srv_us`, `53-large-string-writes/s64m/append_1k_strlen`, `53-large-string-writes/s64m/append_1k_us`, `53-large-string-writes/s64m/append_3b_srv_us`, `53-large-string-writes/s64m/append_3b_strlen`, `53-large-string-writes/s64m/append_3b_us`, `53-large-string-writes/s64m/bad_replies`, `53-large-string-writes/s64m/bitfield_get_srv_us`, `53-large-string-writes/s64m/bitfield_get_us`, `53-large-string-writes/s64m/setbit_change_srv_us`, `53-large-string-writes/s64m/setbit_change_us`, `53-large-string-writes/s64m/setbit_noop_srv_us`, `53-large-string-writes/s64m/setbit_noop_us`, `53-large-string-writes/s64m/setrange_gap_srv_us`, `53-large-string-writes/s64m/setrange_gap_strlen`, `53-large-string-writes/s64m/setrange_gap_us`, `53-large-string-writes/s64m/setrange_grow_srv_us`, `53-large-string-writes/s64m/setrange_grow_strlen`, `53-large-string-writes/s64m/setrange_grow_us`, `55-idle-connection-memory/tokio-idle/clients`, `55-idle-connection-memory/tokio-idle/open_s`, `55-idle-connection-memory/tokio-idle/rss_per_conn`, `55-idle-connection-memory/tokio-idle/used_per_conn`, `55-idle-connection-memory/tokio-ping/clients`, `55-idle-connection-memory/tokio-ping/open_s`, `55-idle-connection-memory/tokio-ping/rss_per_conn`, `55-idle-connection-memory/tokio-ping/used_per_conn`, `55-idle-connection-memory/uring-idle/clients`, `55-idle-connection-memory/uring-idle/open_s`, `55-idle-connection-memory/uring-idle/rss_per_conn`, `55-idle-connection-memory/uring-idle/used_per_conn`, `55-idle-connection-memory/uring-ping/clients`, `55-idle-connection-memory/uring-ping/open_s`, `55-idle-connection-memory/uring-ping/rss_per_conn`, `55-idle-connection-memory/uring-ping/used_per_conn`, `57-xinfo-stream-nodes/per-node/radix_tree_keys`, `57-xinfo-stream-nodes/per-node/xadd_alone_avg_ms`, `57-xinfo-stream-nodes/per-node/xadd_alone_max_ms`, `57-xinfo-stream-nodes/per-node/xadd_alone_p99_ms`, `57-xinfo-stream-nodes/per-node/xadd_beside_avg_ms`, `57-xinfo-stream-nodes/per-node/xadd_beside_max_ms`, `57-xinfo-stream-nodes/per-node/xadd_beside_p99_ms`, `57-xinfo-stream-nodes/per-node/xinfo_avg_ms`, `57-xinfo-stream-nodes/per-node/xinfo_beside_avg_ms`, `57-xinfo-stream-nodes/per-node/xinfo_beside_calls`, `57-xinfo-stream-nodes/per-node/xinfo_p99_ms`, `57-xinfo-stream-nodes/per-node/xinfo_srv_us`, `57-xinfo-stream-nodes/s1m/radix_tree_keys`, `57-xinfo-stream-nodes/s1m/xadd_alone_avg_ms`, `57-xinfo-stream-nodes/s1m/xadd_alone_max_ms`, `57-xinfo-stream-nodes/s1m/xadd_alone_p99_ms`, `57-xinfo-stream-nodes/s1m/xadd_beside_avg_ms`, `57-xinfo-stream-nodes/s1m/xadd_beside_max_ms`, `57-xinfo-stream-nodes/s1m/xadd_beside_p99_ms`, `57-xinfo-stream-nodes/s1m/xinfo_avg_ms`, `57-xinfo-stream-nodes/s1m/xinfo_beside_avg_ms`, `57-xinfo-stream-nodes/s1m/xinfo_beside_calls`, `57-xinfo-stream-nodes/s1m/xinfo_p99_ms`, `57-xinfo-stream-nodes/s1m/xinfo_srv_us`, `58-rss-per-key/10k-4k/rss_mb`, `58-rss-per-key/10k-4k/rss_over_used`, `58-rss-per-key/10k-4k/used_mb`, `58-rss-per-key/10k-mixed-conns/rss_mb`, `58-rss-per-key/10k-mixed-conns/rss_over_used`, `58-rss-per-key/10k-mixed-conns/used_mb`, `58-rss-per-key/10k-mixed/rss_mb`, `58-rss-per-key/10k-mixed/rss_over_used`, `58-rss-per-key/10k-mixed/used_mb`, `58-rss-per-key/200k-4k/rss_mb`, `58-rss-per-key/200k-4k/rss_over_used`, `58-rss-per-key/200k-4k/used_mb`, `58-rss-per-key/50k-4k/rss_mb`, `58-rss-per-key/50k-4k/rss_over_used`, `58-rss-per-key/50k-4k/used_mb`, `58-rss-per-key/full-10k-4k/rss_mb`, `58-rss-per-key/full-10k-4k/rss_over_used`, `58-rss-per-key/full-10k-4k/used_mb`, `58-rss-per-key/full-10k-mixed-conns/rss_mb`, `58-rss-per-key/full-10k-mixed-conns/rss_over_used`, `58-rss-per-key/full-10k-mixed-conns/used_mb`, `58-rss-per-key/full-10k-mixed/rss_mb`, `58-rss-per-key/full-10k-mixed/rss_over_used`, `58-rss-per-key/full-10k-mixed/used_mb`, `58-rss-per-key/full-200k-4k/rss_mb`, `58-rss-per-key/full-200k-4k/rss_over_used`, `58-rss-per-key/full-200k-4k/used_mb`, `58-rss-per-key/full-50k-4k/rss_mb`, `58-rss-per-key/full-50k-4k/rss_over_used`, `58-rss-per-key/full-50k-4k/used_mb`, `58-rss-per-key/full-idle/rss_mb`, `58-rss-per-key/full-idle/used_mb`, `58-rss-per-key/idle/rss_mb`, `58-rss-per-key/idle/used_mb`, `59-zremrangebylex/n100k/bad_replies`, `59-zremrangebylex/n100k/empty_srv_us`, `59-zremrangebylex/n100k/empty_us`, `59-zremrangebylex/n100k/remove10_srv_us`, `59-zremrangebylex/n100k/remove10_us`, `59-zremrangebylex/n100k/zcard`, `59-zremrangebylex/n100k/zcard_after`, `59-zremrangebylex/n10k/bad_replies`, `59-zremrangebylex/n10k/empty_srv_us`, `59-zremrangebylex/n10k/empty_us`, `59-zremrangebylex/n10k/remove10_srv_us`, `59-zremrangebylex/n10k/remove10_us`, `59-zremrangebylex/n10k/zcard`, `59-zremrangebylex/n10k/zcard_after`, `59-zremrangebylex/n1m/bad_replies`, `59-zremrangebylex/n1m/empty_srv_us`, `59-zremrangebylex/n1m/empty_us`, `59-zremrangebylex/n1m/remove10_srv_us`, `59-zremrangebylex/n1m/remove10_us`, `59-zremrangebylex/n1m/zcard`, `59-zremrangebylex/n1m/zcard_after`, `60-instruction-counts/access/access_overhead_pct_GET_100_p16`, `60-instruction-counts/access/access_overhead_pct_GET_1K_p16`, `60-instruction-counts/access/access_overhead_pct_HGET`, `60-instruction-counts/access/access_overhead_pct_INCR`, `60-instruction-counts/access/access_overhead_pct_LPOP`, `60-instruction-counts/access/access_overhead_pct_LPUSH`, `60-instruction-counts/access/access_overhead_pct_MGET16`, `60-instruction-counts/access/access_overhead_pct_SET_100_p16`, `60-instruction-counts/access/access_overhead_pct_SET_1K_p16`, `60-instruction-counts/access/ir_GET_100_p16_no`, `60-instruction-counts/access/ir_GET_100_p16_yes`, `60-instruction-counts/access/ir_GET_1K_p16_no`, `60-instruction-counts/access/ir_GET_1K_p16_yes`, `60-instruction-counts/access/ir_HGET_no`, `60-instruction-counts/access/ir_HGET_yes`, `60-instruction-counts/access/ir_INCR_no`, `60-instruction-counts/access/ir_INCR_yes`, `60-instruction-counts/access/ir_LPOP_no`, `60-instruction-counts/access/ir_LPOP_yes`, `60-instruction-counts/access/ir_LPUSH_no`, `60-instruction-counts/access/ir_LPUSH_yes`, `60-instruction-counts/access/ir_MGET16_no`, `60-instruction-counts/access/ir_MGET16_yes`, `60-instruction-counts/access/ir_SET_100_p16_no`, `60-instruction-counts/access/ir_SET_100_p16_yes`, `60-instruction-counts/access/ir_SET_1K_p16_no`, `60-instruction-counts/access/ir_SET_1K_p16_yes`, `60-instruction-counts/core/ir_DEL`, `60-instruction-counts/core/ir_GET_100`, `60-instruction-counts/core/ir_GET_1K`, `60-instruction-counts/core/ir_INCR`, `60-instruction-counts/core/ir_LPOP`, `60-instruction-counts/core/ir_LPUSH`, `60-instruction-counts/core/ir_RPUSH`, `60-instruction-counts/core/ir_SET_100`, `60-instruction-counts/core/ir_SET_1K`, `60-instruction-counts/hashes/ir_HDEL_HSET_H10`, `60-instruction-counts/hashes/ir_HDEL_HSET_H100000`, `60-instruction-counts/hashes/ir_HDEL_HSET_H128`, `60-instruction-counts/hashes/ir_HGETALL_H10`, `60-instruction-counts/hashes/ir_HGETALL_H100000`, `60-instruction-counts/hashes/ir_HGETALL_H128`, `60-instruction-counts/hashes/ir_HGET_HIT_H10`, `60-instruction-counts/hashes/ir_HGET_HIT_H100000`, `60-instruction-counts/hashes/ir_HGET_HIT_H128`, `60-instruction-counts/hashes/ir_HINCRBY_H10`, `60-instruction-counts/hashes/ir_HINCRBY_H100000`, `60-instruction-counts/hashes/ir_HINCRBY_H128`, `60-instruction-counts/hashes/ir_HMGET_H10`, `60-instruction-counts/hashes/ir_HMGET_H100000`, `60-instruction-counts/hashes/ir_HMGET_H128`, `60-instruction-counts/hashes/ir_HSET_H10`, `60-instruction-counts/hashes/ir_HSET_H100000`, `60-instruction-counts/hashes/ir_HSET_H128`, `60-instruction-counts/search/ir_aggregate_filter_knn_ttl0`, `60-instruction-counts/search/ir_aggregate_filter_knn_ttl1`, `60-instruction-counts/search/ir_aggregate_knn_ttl0`, `60-instruction-counts/search/ir_aggregate_knn_ttl1`, `60-instruction-counts/search/ir_search_filter_knn_ttl0`, `60-instruction-counts/search/ir_search_filter_knn_ttl1`, `60-instruction-counts/search/ir_search_knn_ttl0`, `60-instruction-counts/search/ir_search_knn_ttl1`, `60-instruction-counts/search/ir_search_tag_ttl0`, `60-instruction-counts/search/ir_search_tag_ttl1`, `60-instruction-counts/sets/ir_SADD_I512`, `60-instruction-counts/sets/ir_SADD_S100000`, `60-instruction-counts/sets/ir_SADD_S128`, `60-instruction-counts/sets/ir_SINTERSTORE_S100000`, `60-instruction-counts/sets/ir_SISMEMBER_HIT_I512`, `60-instruction-counts/sets/ir_SISMEMBER_HIT_S100000`, `60-instruction-counts/sets/ir_SISMEMBER_HIT_S128`, `60-instruction-counts/sets/ir_SMEMBERS_S100000`, `60-instruction-counts/sets/ir_SMISMEMBER_I512`, `60-instruction-counts/sets/ir_SMISMEMBER_S100000`, `60-instruction-counts/sets/ir_SMISMEMBER_S128`, `60-instruction-counts/sets/ir_SPOP_SADD_I512`, `60-instruction-counts/sets/ir_SPOP_SADD_S100000`, `60-instruction-counts/sets/ir_SPOP_SADD_S128`, `60-instruction-counts/sets/ir_SREM_SADD_I512`, `60-instruction-counts/sets/ir_SREM_SADD_S100000`, `60-instruction-counts/sets/ir_SREM_SADD_S128`, `60-instruction-counts/sets/ir_SUNIONSTORE_S100000`, `60-instruction-counts/stream/ir_SET_100`, `60-instruction-counts/stream/ir_SET_100_AOF`, `60-instruction-counts/stream/ir_SET_100_BACKLOG`, `60-instruction-counts/stream/ir_SET_100_REPLICA`, `60-instruction-counts/tags/ir_EVALSHA_ALONE`, `60-instruction-counts/tags/ir_EVALSHA_TAG`, `60-instruction-counts/tags/ir_GET_100`, `60-instruction-counts/tags/ir_GET_TAG`, `60-instruction-counts/tags/ir_MGET10`, `60-instruction-counts/tags/ir_MULTI_2SET`, `60-instruction-counts/tags/ir_SET_100`, `60-instruction-counts/tags/ir_SET_TAG`, `60-instruction-counts/zsets/ir_GEOSEARCH_Z100000`, `60-instruction-counts/zsets/ir_GEOSEARCH_Z128`, `60-instruction-counts/zsets/ir_ZADD_EXISTING_Z100000`, `60-instruction-counts/zsets/ir_ZADD_EXISTING_Z128`, `60-instruction-counts/zsets/ir_ZADD_ZREMRANGEBYRANK_Z100000`, `60-instruction-counts/zsets/ir_ZADD_ZREMRANGEBYRANK_Z128`, `60-instruction-counts/zsets/ir_ZCOUNT_Z100000`, `60-instruction-counts/zsets/ir_ZCOUNT_Z128`, `60-instruction-counts/zsets/ir_ZINCRBY_Z100000`, `60-instruction-counts/zsets/ir_ZINCRBY_Z128`, `60-instruction-counts/zsets/ir_ZLEXCOUNT_EQ_Z100000`, `60-instruction-counts/zsets/ir_ZLEXCOUNT_EQ_Z128`, `60-instruction-counts/zsets/ir_ZPOPMIN_ZADD_Z100000`, `60-instruction-counts/zsets/ir_ZPOPMIN_ZADD_Z128`, `60-instruction-counts/zsets/ir_ZRANGEBYLEX_EQ_Z100000`, `60-instruction-counts/zsets/ir_ZRANGEBYLEX_EQ_Z128`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_OFFSET_Z100000`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_OFFSET_Z128`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_Z100000`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_Z128`, `60-instruction-counts/zsets/ir_ZRANGE_0_9_Z100000`, `60-instruction-counts/zsets/ir_ZRANGE_0_9_Z128`, `60-instruction-counts/zsets/ir_ZRANGE_DEEP_Z100000`, `60-instruction-counts/zsets/ir_ZRANGE_DEEP_Z128`, `60-instruction-counts/zsets/ir_ZRANK_Z100000`, `60-instruction-counts/zsets/ir_ZRANK_Z128`, `60-instruction-counts/zsets/ir_ZREVRANK_Z100000`, `60-instruction-counts/zsets/ir_ZREVRANK_Z128`, `60-instruction-counts/zsets/ir_ZSCORE_Z100000`, `60-instruction-counts/zsets/ir_ZSCORE_Z128`, `61-eviction-soak/allkeys-lfu/evicted`, `61-eviction-soak/allkeys-lfu/fruitless_logs`, `61-eviction-soak/allkeys-lfu/oom`, `61-eviction-soak/allkeys-lfu/oom_other`, `61-eviction-soak/allkeys-lfu/oom_per_million`, `61-eviction-soak/allkeys-lfu/oom_queues_behind`, `61-eviction-soak/allkeys-lfu/peak_over_held`, `61-eviction-soak/allkeys-lfu/writes`, `61-eviction-soak/allkeys-lru/evicted`, `61-eviction-soak/allkeys-lru/fruitless_logs`, `61-eviction-soak/allkeys-lru/oom`, `61-eviction-soak/allkeys-lru/oom_other`, `61-eviction-soak/allkeys-lru/oom_per_million`, `61-eviction-soak/allkeys-lru/oom_queues_behind`, `61-eviction-soak/allkeys-lru/peak_over_held`, `61-eviction-soak/allkeys-lru/writes`, `62-probabilistic-types/one-key/cf_add_per_s`, `62-probabilistic-types/one-key/cf_exists_per_s`, `62-probabilistic-types/one-key/cms_incrby_per_s`, `62-probabilistic-types/one-key/cms_query_per_s`, `62-probabilistic-types/one-key/tdigest_add_per_s`, `62-probabilistic-types/one-key/tdigest_quantile_per_s`, `62-probabilistic-types/one-key/topk_add_per_s`, `62-probabilistic-types/one-key/topk_query_per_s`

