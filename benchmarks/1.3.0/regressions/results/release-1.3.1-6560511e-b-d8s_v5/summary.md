# Regression suite: release-1.3.1-6560511e-b-d8s_v5

Verdict: **ok**

- WARN: candidate was built by rustc 1.100.1 and v1_2_2 by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2
- WARN: candidate_full was built by rustc 1.100.1 and v1_2_2_full by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2

- Machine: Standard_D8s_v5, 8 vCPU, Intel(R) Xeon(R) Platinum 8473C, kernel 7.0.0-1027-azure, glibc 2.39
- CPU: recorded on INTEL(R) XEON(R) PLATINUM 8573C / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz / Intel(R) Xeon(R) Platinum 8473C; now Intel(R) Xeon(R) Platinum 8473C
- calibration (indicative only): 87.9 ms for a fixed sha256 loop, 8 cores
- Client: Python 3.12.3, redis-py 5.2.1
- v1_2_2: `kividb 1.2.2`, sha256 `38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e`, rustc 1.100.0
- candidate: `kividb 1.3.1-rc5 (default build: no Lua, no TLS)`, sha256 `4e1b6cd9cc50a85eda9f90fdf8b44a9a1f1a0df535bf2854247c6bb2d0773396`, rustc 1.100.1
- redis: `Redis server v=8.10.2 sha=00000000:1 malloc=jemalloc-5.3.0 bits=64 build=9f0011d6c0feb2c7`, sha256 `b357732164cdee1b64b236b7ee1793810acc016c2935ade3313465561ce31ddd`
- v1_2_2_full: `kividb 1.2.2`, sha256 `ac5e05fe1274fd1167780e512bc03aa103340f42525a2cef4a2a762e47317ad5`, rustc 1.100.0
- candidate_full: `kividb 1.3.1-rc5 (full build: Lua, TLS)`, sha256 `9ec19a9b52c0a3f7c6352809f43c5d5107af0f7cba3820a91bbcb2a27a1a0455`, rustc 1.100.1
- candidate commit: `6560511e1ac8a24cc37b1b46ac8b3aa4d076a381`
- date: 2026-12-25; FULL=1, SCALE=1
- run time: 42-alone-scripts-mix 2452s, 43-slab-churn 2325s, 44-vector-sets-hnsw 2122s, 46-values-near-slab-limits 2113s, 49-request-response 1545s, 50-keys-wildcard 92s, 51-filtered-flat-knn 700s, 54-yii2-mutex 109s, 56-burst-between-commands 23s, 63-scripts-one-key 476s, 64-ft-and-small-large 174s

Host speed (this host vs the recorded one; 1.00 = same, below 1 = slower), from v1.2.2 measured in both sessions: global 0.97x over 175 metrics
- 42-alone-scripts-mix/default: 0.96x (14 metrics)
- 43-slab-churn/pass-latency: 0.94x (4 metrics)
- 44-vector-sets-hnsw/cohere768_100k: 0.95x (5 metrics)
- 44-vector-sets-hnsw/cohere768_100k_noquant: 0.98x (5 metrics)
- 44-vector-sets-hnsw/glove100_100k: 1.17x (5 metrics)
- 44-vector-sets-hnsw/sift128_100k: 1.14x (5 metrics)
- 44-vector-sets-hnsw/sift128_100k_default: 1.11x (5 metrics)
- 44-vector-sets-hnsw/sift128_100k_noquant: 1.11x (5 metrics)
- 44-vector-sets-hnsw/sift128_10k: 1.01x (5 metrics)
- 44-vector-sets-hnsw/sift128_1m: 1.02x (5 metrics)
- 46-values-near-slab-limits/near-2k: 0.86x (6 metrics)
- 46-values-near-slab-limits/near-4k: 0.90x (16 metrics)
- 46-values-near-slab-limits/near-max: 0.91x (7 metrics)
- 49-request-response/uring4: 1.03x (15 metrics)
- 50-keys-wildcard/uring4: 0.95x (8 metrics)
- 51-filtered-flat-knn/flat1536: 0.94x (11 metrics)
- 54-yii2-mutex/uring4: 0.90x (5 metrics)
- 56-burst-between-commands/tokio: 1.16x (2 metrics, too few: the recording host's factor is used)
- 56-burst-between-commands/uring: 1.07x (2 metrics, too few: the recording host's factor is used)
- 63-scripts-one-key/uring2: 0.92x (12 metrics)
- 63-scripts-one-key/uring4: 0.96x (12 metrics)
- 64-ft-and-small-large/gorse-1m: 1.12x (21 metrics)
- recorded on Standard_D8s_v5 / INTEL(R) XEON(R) PLATINUM 8573C: 0.90x (37 metrics)
- recorded on Standard_D8s_v5 / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz: 0.98x (117 metrics)
- recorded on Standard_D8s_v5 / Intel(R) Xeon(R) Platinum 8473C: 1.12x (21 metrics)

## Judged again beside v1.3.0

v1.3.0 (its release tarball, rustc 1.100.1) and the candidate in turn on this machine, 5 rounds, 0 s. A failed row is cleared if the candidate's median is within the row's own limit of v1.3.0's. Any row fails that is past its limit, or 2% or more worse by the median with the two ranges apart.

No row was judged again.

## 42-alone-scripts-mix

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | appwrite_ops_c200 | ops/s | 96,560 | 226,030 | 89,674 | 135,076 | rel: >= 116,819 (10% under 129,799, recorded 135,076 scaled by host speed 0.96x (group))<br>vs_redis: 0.40x Redis <= 1x | pass<br>pass |
| default | appwrite_ops_c500 | ops/s | 94,951 | 227,986 | 87,793 | 134,280 | rel: >= 116,130 (10% under 129,033, recorded 134,280 scaled by host speed 0.96x (group))<br>vs_redis: 0.39x Redis <= 1x | pass<br>pass |
| default | appwrite_p50_ms_c200 | ms | 2.08 | 0.887 | 2.14 | 1.49 | info | info |
| default | appwrite_p50_ms_c500 | ms | 5.28 | 2.19 | 5.5 | 3.73 | info | info |
| default | appwrite_p999_ms_c200 | ms | 3.74 | 1.87 | 5.54 | 2.04 | info | info |
| default | appwrite_p999_ms_c500 | ms | 7.17 | 4.16 | 12.22 | 5.15 | info | info |
| default | appwrite_p99_ms_c200 | ms | 2.4 | 1.14 | 4.35 | 1.71 | info | info |
| default | appwrite_p99_ms_c500 | ms | 5.86 | 2.51 | 11.07 | 4.25 | info | info |
| default | appwrite_tag_ops_c200 | ops/s | 203,202 | 230,679 | 90,022 | 245,644 | rel: >= 212,442 (10% under 236,046, recorded 245,644 scaled by host speed 0.96x (group))<br>vs_redis: 0.39x Redis <= 0.556x | pass<br>pass |
| default | appwrite_tag_ops_c500 | ops/s | 205,423 | 230,104 | 87,112 | 247,389 | rel: >= 213,950 (10% under 237,723, recorded 247,389 scaled by host speed 0.96x (group))<br>vs_redis: 0.38x Redis <= 0.556x | pass<br>pass |
| default | appwrite_tag_p50_ms_c200 | ms | 0.983 | 0.863 | 2.13 | 0.807 | info | info |
| default | appwrite_tag_p50_ms_c500 | ms | 2.43 | 2.17 | 5.5 | 2.02 | info | info |
| default | appwrite_tag_p999_ms_c200 | ms | 2.08 | 1.74 | 5.47 | 1.57 | info | info |
| default | appwrite_tag_p999_ms_c500 | ms | 4.74 | 4.89 | 12.61 | 4.48 | info | info |
| default | appwrite_tag_p99_ms_c200 | ms | 1.22 | 1.04 | 4.35 | 0.927 | info | info |
| default | appwrite_tag_p99_ms_c500 | ms | 3.06 | 2.91 | 11.01 | 2.3 | info | info |
| default | cad_cad_deleted_pct_c200 | % | 3.9 | 2.33 | 5.63 | 2.69 | info | info |
| default | cad_cad_deleted_pct_c500 | % | 3.81 | 2.34 | 5.91 | 2.58 | info | info |
| default | cad_ops_c200 | ops/s | 171,044 | 285,647 | 118,211 | 247,935 | rel: >= 214,423 (10% under 238,247, recorded 247,935 scaled by host speed 0.96x (group))<br>vs_redis: 0.41x Redis <= 0.714x | pass<br>pass |
| default | cad_ops_c500 | ops/s | 174,897 | 283,127 | 112,758 | 258,536 | rel: >= 223,591 (10% under 248,435, recorded 258,536 scaled by host speed 0.96x (group))<br>vs_redis: 0.40x Redis <= 0.714x | pass<br>pass |
| default | cad_p50_ms_c200 | ms | 1.17 | 0.695 | 1.63 | 0.791 | info | info |
| default | cad_p50_ms_c500 | ms | 2.86 | 1.75 | 4.29 | 1.91 | info | info |
| default | cad_p999_ms_c200 | ms | 1.97 | 3.46 | 4.86 | 1.89 | info | info |
| default | cad_p999_ms_c500 | ms | 4.67 | 4.64 | 9.6 | 4.25 | info | info |
| default | cad_p99_ms_c200 | ms | 1.72 | 0.807 | 3.31 | 1.46 | info | info |
| default | cad_p99_ms_c500 | ms | 3.89 | 2.08 | 8.64 | 3.28 | info | info |
| default | cad_tag_cad_deleted_pct_c200 | % | 2.47 | 2.24 | 5.76 | 2.1 | info | info |
| default | cad_tag_cad_deleted_pct_c500 | % | 2.46 | 2.27 | 6.22 | 2.1 | info | info |
| default | cad_tag_ops_c200 | ops/s | 269,730 | 298,885 | 116,336 | 316,963 | rel: >= 274,121 (10% under 304,578, recorded 316,963 scaled by host speed 0.96x (group))<br>vs_redis: 0.39x Redis <= 0.556x | pass<br>pass |
| default | cad_tag_ops_c500 | ops/s | 270,970 | 294,180 | 110,127 | 318,944 | rel: >= 275,834 (10% under 306,483, recorded 318,944 scaled by host speed 0.96x (group))<br>vs_redis: 0.37x Redis <= 0.556x | pass<br>pass |
| default | cad_tag_p50_ms_c200 | ms | 0.743 | 0.671 | 1.66 | 0.631 | info | info |
| default | cad_tag_p50_ms_c500 | ms | 1.82 | 1.7 | 4.35 | 1.56 | info | info |
| default | cad_tag_p999_ms_c200 | ms | 1.54 | 1.16 | 4.61 | 1.03 | info | info |
| default | cad_tag_p999_ms_c500 | ms | 5.09 | 4.89 | 10.24 | 4.86 | info | info |
| default | cad_tag_p99_ms_c200 | ms | 0.847 | 0.759 | 3.38 | 0.727 | info | info |
| default | cad_tag_p99_ms_c500 | ms | 2.61 | 1.96 | 8.7 | 1.81 | info | info |
| default | nextcloud_cad_deleted_pct_c200 | % | 35.28 | 30.92 | 45.57 | 31.02 | info | info |
| default | nextcloud_cad_deleted_pct_c500 | % | 34.97 | 31.36 | 46.69 | 31.33 | info | info |
| default | nextcloud_noscript_ops_c200 | ops/s | 292,752 | 323,081 | 137,134 | 305,409 | rel: >= 264,129 (10% under 293,476, recorded 305,409 scaled by host speed 0.96x (group))<br>vs_redis: 0.42x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_noscript_ops_c500 | ops/s | 285,693 | 314,545 | 131,536 | 291,432 | rel: >= 252,041 (10% under 280,045, recorded 291,432 scaled by host speed 0.96x (group))<br>vs_redis: 0.42x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_noscript_p50_ms_c200 | ms | 0.639 | 0.583 | 1.41 | 0.615 | info | info |
| default | nextcloud_noscript_p50_ms_c500 | ms | 1.68 | 1.55 | 3.66 | 1.67 | info | info |
| default | nextcloud_noscript_p999_ms_c200 | ms | 1.43 | 1.22 | 3.63 | 1.33 | info | info |
| default | nextcloud_noscript_p999_ms_c500 | ms | 5.47 | 5.38 | 8.57 | 5.28 | info | info |
| default | nextcloud_noscript_p99_ms_c200 | ms | 1.01 | 0.911 | 2.86 | 0.967 | info | info |
| default | nextcloud_noscript_p99_ms_c500 | ms | 2.61 | 2.35 | 7.36 | 2.58 | info | info |
| default | nextcloud_ops_c200 | ops/s | 232,672 | 325,666 | 133,718 | 323,553 | rel: >= 279,820 (10% under 310,911, recorded 323,553 scaled by host speed 0.96x (group))<br>vs_redis: 0.41x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_ops_c500 | ops/s | 237,315 | 314,382 | 126,878 | 313,767 | rel: >= 271,357 (10% under 301,507, recorded 313,767 scaled by host speed 0.96x (group))<br>vs_redis: 0.40x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_p50_ms_c200 | ms | 0.591 | 0.559 | 1.44 | 0.607 | info | info |
| default | nextcloud_p50_ms_c500 | ms | 1.45 | 1.53 | 3.81 | 1.53 | info | info |
| default | nextcloud_p999_ms_c200 | ms | 13.05 | 1.38 | 3.94 | 1.81 | info | info |
| default | nextcloud_p999_ms_c500 | ms | 24.19 | 5.6 | 8.89 | 6.01 | info | info |
| default | nextcloud_p99_ms_c200 | ms | 5.98 | 0.895 | 2.94 | 0.887 | rel: <= 1.89 (50% over 0.887, +1)<br>vs_redis: 0.30x Redis <= 0.75x | pass<br>pass |
| default | nextcloud_p99_ms_c500 | ms | 13.44 | 2.35 | 7.55 | 2.46 | rel: <= 3.69 (50% over 2.46, +1)<br>vs_redis: 0.31x Redis <= 0.75x | pass<br>pass |
| default | nextcloud_p99_over_noscript_c200 | x | 5.89 | 0.982 | 1.03 | 0.917 | bound: <= 2 | pass |
| default | nextcloud_p99_over_noscript_c500 | x | 5.16 | 1 | 1.03 | 0.957 | bound: <= 2 | pass |
| default | superset_cad_deleted_pct_c200 | % | 52.25 | 52.38 | 43.75 | 52.73 | info | info |
| default | superset_cad_deleted_pct_c500 | % | 51.31 | 51.00 | 43.50 | 51.56 | info | info |
| default | superset_ops_c200 | ops/s | 102,516 | 106,064 | 47,691 | 111,666 | rel: >= 96,572 (10% under 107,303, recorded 111,666 scaled by host speed 0.96x (group))<br>vs_redis: 0.45x Redis <= 0.833x | pass<br>pass |
| default | superset_ops_c500 | ops/s | 90,704 | 88,591 | 46,117 | 96,888 | rel: >= 83,792 (10% under 93,102, recorded 96,888 scaled by host speed 0.96x (group))<br>vs_redis: 0.52x Redis <= 0.833x | pass<br>pass |
| default | superset_p50_ms_c200 | ms | 1.79 | 1.87 | 4.13 | 1.77 | info | info |
| default | superset_p50_ms_c500 | ms | 5.34 | 5.54 | 10.88 | 5.12 | info | info |
| default | superset_p999_ms_c200 | ms | 28.29 | 4.35 | 9.47 | 4.05 | info | info |
| default | superset_p999_ms_c500 | ms | 30.59 | 14.65 | 22.78 | 11.90 | info | info |
| default | superset_p99_ms_c200 | ms | 6.78 | 2.77 | 8.1 | 2.67 | rel: <= 4.01 (50% over 2.67, +1)<br>vs_redis: 0.34x Redis <= 0.75x | pass<br>pass |
| default | superset_p99_ms_c500 | ms | 12.16 | 9.47 | 18.69 | 8.51 | rel: <= 12.77 (50% over 8.51, +1)<br>vs_redis: 0.51x Redis <= 0.75x | pass<br>pass |

## 43-slab-churn

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| b100-c10 | load_rss_mib | MiB | 155.2 | 156.7 | 174.9 | 156.5 | info | info |
| b100-c10 | load_used_mib | MiB | 141.6 | 141.6 | 159.2 | 141.6 | info | info |
| b100-c10 | peak_rss_mib | MiB | 180.0 | 182.7 | 175.6 | 182.9 | info | info |
| b100-c10 | peak_vs_off | x | 1 | 1.05 | 1 | 1.04 | bound: <= 1.07 | pass |
| b100-c10 | peak_x_load | x | 1.16 | 1.17 | 1 | 1.17 | rel: <= 1.23 (5% over 1.17) | pass |
| b100-c10 | peak_x_load_off | x | 1.16 | 1.11 | 1 | 1.12 | info | info |
| b100-c10 | settled_rss_mib | MiB | 180.0 | 160.6 | 170.0 | 160.8 | rel: <= 168.8 (5% over 160.8) | pass |
| b100-c10 | settled_used_mib | MiB | 141.7 | 141.7 | 160.2 | 141.7 | info | info |
| b100-c10 | settled_x_load | x | 1.16 | 1.02 | 0.972 | 1.03 | rel: <= 1.08 (5% over 1.03)<br>bound: <= 1.08 | pass<br>pass |
| b100-c20 | load_rss_mib | MiB | 156.2 | 156.6 | 174.8 | 157.5 | info | info |
| b100-c20 | load_used_mib | MiB | 141.6 | 141.6 | 159.2 | 141.6 | info | info |
| b100-c20 | peak_rss_mib | MiB | 179.4 | 183.7 | 176.1 | 184.5 | info | info |
| b100-c20 | peak_vs_off | x | 1 | 1.02 | 1.01 | 1.02 | bound: <= 1.07 | pass |
| b100-c20 | peak_x_load | x | 1.15 | 1.17 | 1.01 | 1.17 | rel: <= 1.23 (5% over 1.17) | pass |
| b100-c20 | peak_x_load_off | x | 1.14 | 1.15 | 1 | 1.15 | info | info |
| b100-c20 | settled_rss_mib | MiB | 178.9 | 164.7 | 170.6 | 165.1 | rel: <= 173.3 (5% over 165.1) | pass |
| b100-c20 | settled_used_mib | MiB | 141.7 | 141.7 | 160.9 | 141.7 | info | info |
| b100-c20 | settled_x_load | x | 1.15 | 1.05 | 0.976 | 1.05 | rel: <= 1.1 (5% over 1.05)<br>bound: <= 1.08 | pass<br>pass |
| kb1-c10 | load_rss_mib | MiB | 1,043 | 1,043 | 1,298 | 1,045 | info | info |
| kb1-c10 | load_used_mib | MiB | 1,027 | 1,027 | 1,273 | 1,027 | info | info |
| kb1-c10 | peak_rss_mib | MiB | 1,196 | 1,204 | 1,300 | 1,206 | info | info |
| kb1-c10 | peak_vs_off | x | 1 | 1.02 | 1 | 1.01 | bound: <= 1.07 | pass |
| kb1-c10 | peak_x_load | x | 1.15 | 1.15 | 1 | 1.15 | rel: <= 1.21 (5% over 1.15) | pass |
| kb1-c10 | peak_x_load_off | x | 1.15 | 1.13 | 1 | 1.14 | info | info |
| kb1-c10 | settled_rss_mib | MiB | 1,196 | 1,078 | 1,295 | 1,079 | rel: <= 1,133 (5% over 1,079) | pass |
| kb1-c10 | settled_used_mib | MiB | 1,027 | 1,027 | 1,274 | 1,027 | info | info |
| kb1-c10 | settled_x_load | x | 1.15 | 1.03 | 0.998 | 1.03 | rel: <= 1.08 (5% over 1.03)<br>bound: <= 1.07 | pass<br>pass |
| kb1-c20 | load_rss_mib | MiB | 1,044 | 1,045 | 1,298 | 1,045 | info | info |
| kb1-c20 | load_used_mib | MiB | 1,027 | 1,027 | 1,273 | 1,027 | info | info |
| kb1-c20 | peak_rss_mib | MiB | 1,336 | 1,193 | 1,300 | 1,193 | info | info |
| kb1-c20 | peak_vs_off | x | 1.13 | 1.01 | 1 | 1.01 | bound: <= 1.07 | pass |
| kb1-c20 | peak_x_load | x | 1.28 | 1.14 | 1 | 1.14 | rel: <= 1.2 (5% over 1.14) | pass |
| kb1-c20 | peak_x_load_off | x | 1.13 | 1.13 | 1 | 1.13 | info | info |
| kb1-c20 | settled_rss_mib | MiB | 1,145 | 1,080 | 1,296 | 1,099 | rel: <= 1,154 (5% over 1,099) | pass |
| kb1-c20 | settled_used_mib | MiB | 1,027 | 1,027 | 1,275 | 1,027 | info | info |
| kb1-c20 | settled_x_load | x | 1.1 | 1.03 | 0.998 | 1.05 | rel: <= 1.1 (5% over 1.05)<br>bound: <= 1.07 | pass<br>pass |
| mixed-c10 | load_rss_mib | MiB | 971.1 | 980.4 | 1,052 | 973.8 | info | info |
| mixed-c10 | load_used_mib | MiB | 954.9 | 963.2 | 1,032 | 954.9 | info | info |
| mixed-c10 | peak_rss_mib | MiB | 1,005 | 1,007 | 1,057 | 1,009 | info | info |
| mixed-c10 | peak_x_load | x | 1.03 | 1.03 | 1 | 1.04 | rel: <= 1.14 (10% over 1.04) | pass |
| mixed-c10 | settled_rss_mib | MiB | 1,005 | 1,007 | 1,051 | 1,009 | rel: <= 1,060 (5% over 1,009) | pass |
| mixed-c10 | settled_used_mib | MiB | 953.4 | 961.7 | 1,030 | 953.4 | info | info |
| mixed-c10 | settled_x_load | x | 1.03 | 1.03 | 0.999 | 1.04 | rel: <= 1.09 (5% over 1.04) | pass |
| mixed-c20 | load_rss_mib | MiB | 971.1 | 980.6 | 1,052 | 973.9 | info | info |
| mixed-c20 | load_used_mib | MiB | 954.9 | 963.2 | 1,032 | 954.9 | info | info |
| mixed-c20 | peak_rss_mib | MiB | 1,049 | 1,022 | 1,070 | 992.6 | info | info |
| mixed-c20 | peak_x_load | x | 1.08 | 1.04 | 1.02 | 1.02 | rel: <= 1.12 (10% over 1.02) | pass |
| mixed-c20 | settled_rss_mib | MiB | 1,049 | 1,022 | 1,052 | 992.6 | rel: <= 1,042 (5% over 992.6) | pass |
| mixed-c20 | settled_used_mib | MiB | 953.7 | 962.0 | 1,030 | 953.7 | info | info |
| mixed-c20 | settled_x_load | x | 1.08 | 1.04 | 1 | 1.02 | rel: <= 1.07 (5% over 1.02) | pass |
| pass-latency | get_ops_per_s_pass | ops/s | 144,764 | 159,172 | - | 154,320 | info | info |
| pass-latency | get_p999_ms | ms | 0.647 | 0.547 | - | 0.627 | rel: <= 0.827 (25% over 0.627, +0.2) | pass |
| pass-latency | get_p99_excess_ms | ms | -0.254 | -0.226 | - | -0.228 | bound: <= 0.2 | pass |
| pass-latency | get_p99_idle_ms | ms | 0.515 | 0.459 | - | 0.479 | info | info |
| pass-latency | get_p99_ms | ms | 0.515 | 0.463 | - | 0.487 | rel: <= 0.687 (25% over 0.487, +0.2) | pass |
| pass-latency | get_p99_pass_over_idle | x | 1.01 | 1.01 | - | 1.02 | info | info |
| pass-latency | pass_s | s | 6.17 | 18.80 | - | 18.91 | info | info |
| pass-latency | set_ops_per_s_pass | ops/s | 144,766 | 159,172 | - | 154,322 | info | info |
| pass-latency | set_p999_ms | ms | 0.619 | 0.555 | - | 0.671 | rel: <= 0.871 (25% over 0.671, +0.2) | pass |
| pass-latency | set_p99_excess_ms | ms | -0.26 | -0.232 | - | -0.232 | bound: <= 0.2 | pass |
| pass-latency | set_p99_idle_ms | ms | 0.519 | 0.463 | - | 0.479 | info | info |
| pass-latency | set_p99_ms | ms | 0.519 | 0.463 | - | 0.487 | rel: <= 0.687 (25% over 0.487, +0.2) | pass |
| pass-latency | set_p99_pass_over_idle | x | 1 | 1 | - | 1.02 | info | info |
| snapshot | bgsave_rss_mib | MiB | 2,288 | 2,295 | 2,580 | 2,289 | info | info |
| snapshot | final_rss_mib | MiB | 2,304 | 2,180 | 2,580 | 2,208 | rel: <= 2,319 (5% over 2,208) | pass |
| snapshot | final_used_mib | MiB | 2,052 | 2,053 | 2,545 | 2,053 | info | info |
| snapshot | final_x_used | x | 1.12 | 1.06 | 1.01 | 1.08 | rel: <= 1.13 (5% over 1.08) | pass |
| snapshot | load_rss_mib | MiB | 2,071 | 2,070 | 2,583 | 2,074 | info | info |
| snapshot | peak_rss_mib | MiB | 2,843 | 2,529 | 2,593 | 2,564 | info | info |
| snapshot | rewrite_rss_mib | MiB | 2,303 | 2,179 | 2,582 | 2,210 | info | info |

## 44-vector-sets-hnsw

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| cohere768_100k | bytes_per_vector | B | 3,168 | 1,254 | 1,525 | 1,253 | rel: <= 1,316 (5% over 1,253)<br>vs_redis: 0.82x Redis <= 1x | pass<br>pass |
| cohere768_100k | graph_ready_s | s | 0.0001 | 0.366 | 0.0001 | 0.313 | info | info |
| cohere768_100k | recall_at_10 | ratio | 1 | 0.948 | 0.938 | 0.947 | rel: >= 0.928 (2% under 0.947)<br>vs_redis: 0.99x Redis <= 1.0101x | pass<br>pass |
| cohere768_100k | vadd_per_s | VADD/s | 138,671 | 10,510 | 1,384 | 11,269 | rel: >= 9,664 (10% under 10,737, recorded 11,269 scaled by host speed 0.95x (group)) | pass |
| cohere768_100k | vsim_p50_ms_c1 | ms | 39.16 | 0.48 | 0.765 | 0.432 | info | info |
| cohere768_100k | vsim_p50_ms_c50 | ms | 509.1 | 4.94 | 8.73 | 4.56 | info | info |
| cohere768_100k | vsim_p50_ms_c8 | ms | 82.50 | 0.814 | 1.48 | 0.778 | info | info |
| cohere768_100k | vsim_p99_ms_c1 | ms | 40.65 | 0.634 | 1.11 | 0.691 | info | info |
| cohere768_100k | vsim_p99_ms_c50 | ms | 1,147 | 5.49 | 15.23 | 5.63 | info | info |
| cohere768_100k | vsim_p99_ms_c8 | ms | 128.0 | 1.45 | 2.93 | 1.27 | info | info |
| cohere768_100k | vsim_qps_c1 | q/s | 25.52 | 2,051 | 1,288 | 2,259 | rel: >= 1,830 (15% under 2,153, recorded 2,259 scaled by host speed 0.95x (group))<br>vs_redis: 0.63x Redis <= 1.2x | pass<br>pass |
| cohere768_100k | vsim_qps_c50 | q/s | 95.39 | 10,273 | 5,602 | 10,842 | rel: >= 8,780 (15% under 10,330, recorded 10,842 scaled by host speed 0.95x (group))<br>vs_redis: 0.55x Redis <= 1.15x | pass<br>pass |
| cohere768_100k | vsim_qps_c8 | q/s | 96.34 | 9,113 | 4,966 | 9,692 | rel: >= 7,849 (15% under 9,234, recorded 9,692 scaled by host speed 0.95x (group))<br>vs_redis: 0.54x Redis <= 1.15x | pass<br>pass |
| cohere768_100k_noquant | bytes_per_vector | B | 3,168 | 3,564 | 3,830 | 3,564 | rel: <= 3,743 (5% over 3,564)<br>vs_redis: 0.93x Redis <= 1x | pass<br>pass |
| cohere768_100k_noquant | graph_ready_s | s | 0.0001 | 0.837 | 0.0001 | 0.879 | info | info |
| cohere768_100k_noquant | recall_at_10 | ratio | 1 | 0.983 | 0.973 | 0.983 | rel: >= 0.963 (2% under 0.983)<br>vs_redis: 0.99x Redis <= 1.0101x | pass<br>pass |
| cohere768_100k_noquant | vadd_per_s | VADD/s | 146,378 | 4,927 | 787.9 | 4,328 | rel: >= 3,835 (10% under 4,261, recorded 4,328 scaled by host speed 0.98x (group)) | pass |
| cohere768_100k_noquant | vsim_p50_ms_c1 | ms | 38.98 | 0.869 | 1.04 | 0.929 | info | info |
| cohere768_100k_noquant | vsim_p50_ms_c50 | ms | 494.7 | 9.09 | 11.92 | 9.94 | info | info |
| cohere768_100k_noquant | vsim_p50_ms_c8 | ms | 81.39 | 1.51 | 1.99 | 1.71 | info | info |
| cohere768_100k_noquant | vsim_p99_ms_c1 | ms | 46.25 | 1.07 | 1.3 | 1.34 | info | info |
| cohere768_100k_noquant | vsim_p99_ms_c50 | ms | 868.1 | 11.24 | 21.62 | 11.27 | info | info |
| cohere768_100k_noquant | vsim_p99_ms_c8 | ms | 83.83 | 2.86 | 3.81 | 2.96 | info | info |
| cohere768_100k_noquant | vsim_qps_c1 | q/s | 25.55 | 1,156 | 965.6 | 1,073 | rel: >= 897.6 (15% under 1,056, recorded 1,073 scaled by host speed 0.98x (group))<br>vs_redis: 0.84x Redis <= 1.2x | pass<br>pass |
| cohere768_100k_noquant | vsim_qps_c50 | q/s | 97.17 | 5,615 | 4,070 | 5,026 | rel: >= 4,206 (15% under 4,948, recorded 5,026 scaled by host speed 0.98x (group))<br>vs_redis: 0.72x Redis <= 1.15x | pass<br>pass |
| cohere768_100k_noquant | vsim_qps_c8 | q/s | 98.25 | 5,041 | 3,751 | 4,449 | rel: >= 3,724 (15% under 4,381, recorded 4,449 scaled by host speed 0.98x (group))<br>vs_redis: 0.74x Redis <= 1.15x | pass<br>pass |
| glove100_100k | bytes_per_vector | B | 495.8 | 547.6 | 869.4 | 547.9 | rel: <= 575.3 (5% over 547.9) | pass |
| glove100_100k | graph_ready_s | s | 0.0001 | 0.157 | 0.0001 | 0.21 | info | info |
| glove100_100k | recall_at_10 | ratio | 1 | 0.896 | 0.875 | 0.896 | rel: >= 0.878 (2% under 0.896)<br>vs_redis: 0.98x Redis <= 1.0101x | pass<br>pass |
| glove100_100k | vadd_per_s | VADD/s | 323,895 | 15,910 | 2,179 | 13,500 | rel: >= 14,246 (10% under 15,829, recorded 13,500 scaled by host speed 1.17x (group)) | pass |
| glove100_100k | vsim_p50_ms_c1 | ms | 10.60 | 0.293 | 0.576 | 0.347 | info | info |
| glove100_100k | vsim_p50_ms_c50 | ms | 125.0 | 3.05 | 6.8 | 3.56 | info | info |
| glove100_100k | vsim_p50_ms_c8 | ms | 19.85 | 0.505 | 1.17 | 0.628 | info | info |
| glove100_100k | vsim_p99_ms_c1 | ms | 11.82 | 0.339 | 1.06 | 0.454 | info | info |
| glove100_100k | vsim_p99_ms_c50 | ms | 144.4 | 3.83 | 12.27 | 4.21 | info | info |
| glove100_100k | vsim_p99_ms_c8 | ms | 32.88 | 0.879 | 2.32 | 1.07 | info | info |
| glove100_100k | vsim_qps_c1 | q/s | 94.27 | 3,425 | 1,685 | 2,815 | rel: >= 2,805 (15% under 3,300, recorded 2,815 scaled by host speed 1.17x (group))<br>vs_redis: 0.49x Redis <= 1.2x | pass<br>pass |
| glove100_100k | vsim_qps_c50 | q/s | 402.7 | 16,746 | 7,150 | 14,211 | rel: >= 14,164 (15% under 16,663, recorded 14,211 scaled by host speed 1.17x (group))<br>vs_redis: 0.43x Redis <= 1.15x | pass<br>pass |
| glove100_100k | vsim_qps_c8 | q/s | 402.8 | 14,690 | 6,347 | 12,097 | rel: >= 12,057 (15% under 14,184, recorded 12,097 scaled by host speed 1.17x (group))<br>vs_redis: 0.43x Redis <= 1.15x | pass<br>pass |
| sift128_100k | bytes_per_vector | B | 607.8 | 611.4 | 885.1 | 612.2 | rel: <= 642.8 (5% over 612.2) | pass |
| sift128_100k | graph_ready_s | s | 0.0001 | 0.0021 | 0.0001 | 0.105 | info | info |
| sift128_100k | recall_at_10 | ratio | 1 | 0.975 | 0.973 | 0.976 | rel: >= 0.956 (2% under 0.976)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| sift128_100k | vadd_per_s | VADD/s | 285,949 | 20,738 | 3,857 | 18,853 | rel: >= 19,344 (10% under 21,494, recorded 18,853 scaled by host speed 1.14x (group)) | pass |
| sift128_100k | vsim_p50_ms_c1 | ms | 10.92 | 0.27 | 0.427 | 0.294 | info | info |
| sift128_100k | vsim_p50_ms_c50 | ms | 139.3 | 2.6 | 5.74 | 2.96 | info | info |
| sift128_100k | vsim_p50_ms_c8 | ms | 22.33 | 0.449 | 1 | 0.522 | info | info |
| sift128_100k | vsim_p99_ms_c1 | ms | 12.16 | 0.31 | 0.579 | 0.341 | info | info |
| sift128_100k | vsim_p99_ms_c50 | ms | 155.7 | 3.2 | 10.27 | 3.57 | info | info |
| sift128_100k | vsim_p99_ms_c8 | ms | 37.50 | 0.821 | 1.85 | 0.698 | info | info |
| sift128_100k | vsim_qps_c1 | q/s | 91.73 | 3,713 | 2,299 | 3,408 | rel: >= 3,303 (15% under 3,885, recorded 3,408 scaled by host speed 1.14x (group))<br>vs_redis: 0.62x Redis <= 1.2x | pass<br>pass |
| sift128_100k | vsim_qps_c50 | q/s | 358.0 | 19,141 | 8,463 | 16,855 | rel: >= 16,333 (15% under 19,216, recorded 16,855 scaled by host speed 1.14x (group))<br>vs_redis: 0.44x Redis <= 1.15x | pass<br>pass |
| sift128_100k | vsim_qps_c8 | q/s | 358.2 | 16,435 | 7,572 | 15,264 | rel: >= 14,791 (15% under 17,402, recorded 15,264 scaled by host speed 1.14x (group))<br>vs_redis: 0.46x Redis <= 1.15x | pass<br>pass |
| sift128_100k_default | bytes_per_vector | B | 607.8 | 997.3 | 885.4 | 997.3 | rel: <= 1,047 (5% over 997.3) | pass |
| sift128_100k_default | graph_ready_s | s | 0.0001 | 0.26 | 0.0001 | 0.21 | info | info |
| sift128_100k_default | recall_at_10 | ratio | 1 | 0.998 | 0.973 | 0.998 | rel: >= 0.978 (2% under 0.998)<br>vs_redis: 0.97x Redis <= 1.0101x | pass<br>pass |
| sift128_100k_default | vadd_per_s | VADD/s | 300,338 | 16,700 | 4,006 | 15,201 | rel: >= 15,127 (10% under 16,807, recorded 15,201 scaled by host speed 1.11x (group)) | pass |
| sift128_100k_default | vsim_p50_ms_c1 | ms | 10.63 | 0.398 | 0.432 | 0.386 | info | info |
| sift128_100k_default | vsim_p50_ms_c50 | ms | 139.9 | 3.65 | 5.67 | 3.95 | info | info |
| sift128_100k_default | vsim_p50_ms_c8 | ms | 21.49 | 0.641 | 1.01 | 0.69 | info | info |
| sift128_100k_default | vsim_p99_ms_c1 | ms | 11.99 | 0.517 | 0.579 | 0.49 | info | info |
| sift128_100k_default | vsim_p99_ms_c50 | ms | 162.6 | 4.29 | 9.99 | 4.56 | info | info |
| sift128_100k_default | vsim_p99_ms_c8 | ms | 25.24 | 1.11 | 1.83 | 1.14 | info | info |
| sift128_100k_default | vsim_qps_c1 | q/s | 93.92 | 2,513 | 2,278 | 2,603 | rel: >= 2,446 (15% under 2,878, recorded 2,603 scaled by host speed 1.11x (group))<br>vs_redis: 0.91x Redis <= 1.2x | pass<br>pass |
| sift128_100k_default | vsim_qps_c50 | q/s | 356.3 | 13,946 | 8,582 | 12,691 | rel: >= 11,927 (15% under 14,031, recorded 12,691 scaled by host speed 1.11x (group))<br>vs_redis: 0.62x Redis <= 1.15x | pass<br>pass |
| sift128_100k_default | vsim_qps_c8 | q/s | 372.5 | 11,861 | 7,569 | 10,929 | rel: >= 10,271 (15% under 12,084, recorded 10,929 scaled by host speed 1.11x (group))<br>vs_redis: 0.64x Redis <= 1.15x | pass<br>pass |
| sift128_100k_noquant | bytes_per_vector | B | 607.8 | 997.4 | 1,269 | 997.4 | rel: <= 1,047 (5% over 997.4)<br>vs_redis: 0.79x Redis <= 1x | pass<br>pass |
| sift128_100k_noquant | graph_ready_s | s | 0.0001 | 0.157 | 0.0001 | 0.105 | info | info |
| sift128_100k_noquant | recall_at_10 | ratio | 1 | 0.999 | 0.995 | 0.998 | rel: >= 0.978 (2% under 0.998)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| sift128_100k_noquant | vadd_per_s | VADD/s | 286,904 | 16,701 | 3,355 | 14,781 | rel: >= 14,820 (10% under 16,466, recorded 14,781 scaled by host speed 1.11x (group)) | pass |
| sift128_100k_noquant | vsim_p50_ms_c1 | ms | 11.16 | 0.378 | 0.46 | 0.384 | info | info |
| sift128_100k_noquant | vsim_p50_ms_c50 | ms | 142.0 | 3.57 | 6.19 | 3.89 | info | info |
| sift128_100k_noquant | vsim_p50_ms_c8 | ms | 20.89 | 0.65 | 1.07 | 0.664 | info | info |
| sift128_100k_noquant | vsim_p99_ms_c1 | ms | 12.23 | 0.475 | 0.59 | 0.46 | info | info |
| sift128_100k_noquant | vsim_p99_ms_c50 | ms | 157.2 | 4.35 | 11.32 | 4.59 | info | info |
| sift128_100k_noquant | vsim_p99_ms_c8 | ms | 34.82 | 1.12 | 1.98 | 0.907 | info | info |
| sift128_100k_noquant | vsim_qps_c1 | q/s | 89.77 | 2,648 | 2,155 | 2,625 | rel: >= 2,485 (15% under 2,924, recorded 2,625 scaled by host speed 1.11x (group))<br>vs_redis: 0.81x Redis <= 1.2x | pass<br>pass |
| sift128_100k_noquant | vsim_qps_c50 | q/s | 357.6 | 13,995 | 7,847 | 12,843 | rel: >= 12,162 (15% under 14,308, recorded 12,843 scaled by host speed 1.11x (group))<br>vs_redis: 0.56x Redis <= 1.15x | pass<br>pass |
| sift128_100k_noquant | vsim_qps_c8 | q/s | 381.7 | 11,532 | 7,060 | 12,003 | rel: >= 11,366 (15% under 13,372, recorded 12,003 scaled by host speed 1.11x (group))<br>vs_redis: 0.61x Redis <= 1.15x | pass<br>pass |
| sift128_10k | bytes_per_vector | B | 632.3 | 702.9 | 886.4 | 701.9 | rel: <= 737.0 (5% over 701.9) | pass |
| sift128_10k | graph_ready_s | s | 0.0001 | 0.102 | 0.0001 | 0.153 | info | info |
| sift128_10k | recall_at_10 | ratio | 1 | 0.982 | 0.982 | 0.982 | rel: >= 0.962 (2% under 0.982)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| sift128_10k | vadd_per_s | VADD/s | 193,807 | 32,946 | 7,523 | 29,779 | rel: >= 27,088 (10% under 30,098, recorded 29,779 scaled by host speed 1.01x (group)) | pass |
| sift128_10k | vsim_p50_ms_c1 | ms | 0.612 | 0.212 | 0.317 | 0.238 | info | info |
| sift128_10k | vsim_p50_ms_c50 | ms | 7.36 | 1.94 | 4.96 | 2.17 | info | info |
| sift128_10k | vsim_p50_ms_c8 | ms | 1.22 | 0.341 | 0.819 | 0.395 | info | info |
| sift128_10k | vsim_p99_ms_c1 | ms | 0.671 | 0.25 | 0.512 | 0.303 | info | info |
| sift128_10k | vsim_p99_ms_c50 | ms | 10.85 | 2.46 | 8.73 | 2.73 | info | info |
| sift128_10k | vsim_p99_ms_c8 | ms | 2.04 | 0.638 | 1.43 | 0.732 | info | info |
| sift128_10k | vsim_qps_c1 | q/s | 1,629 | 4,701 | 3,020 | 4,166 | rel: >= 3,579 (15% under 4,211, recorded 4,166 scaled by host speed 1.01x (group))<br>vs_redis: 0.64x Redis <= 1.2x | pass<br>pass |
| sift128_10k | vsim_qps_c50 | q/s | 6,792 | 25,755 | 9,792 | 22,907 | rel: >= 19,679 (15% under 23,152, recorded 22,907 scaled by host speed 1.01x (group))<br>vs_redis: 0.38x Redis <= 1.15x | pass<br>pass |
| sift128_10k | vsim_qps_c8 | q/s | 6,196 | 21,605 | 9,394 | 18,742 | rel: >= 16,101 (15% under 18,943, recorded 18,742 scaled by host speed 1.01x (group))<br>vs_redis: 0.43x Redis <= 1.15x | pass<br>pass |
| sift128_1m | bytes_per_vector | B | 665.1 | 754.3 | 885.1 | 754.3 | rel: <= 792.0 (5% over 754.3) | pass |
| sift128_1m | graph_ready_s | s | 0.0002 | 0.0134 | 0.0002 | 0.0137 | info | info |
| sift128_1m | recall_at_10 | ratio | 0.999 | 0.957 | 0.953 | 0.957 | rel: >= 0.938 (2% under 0.957)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| sift128_1m | vadd_per_s | VADD/s | 298,316 | 14,713 | 2,009 | 12,658 | rel: >= 11,609 (10% under 12,899, recorded 12,658 scaled by host speed 1.02x (group)) | pass |
| sift128_1m | vsim_p50_ms_c1 | ms | 143.3 | 0.355 | 0.548 | 0.393 | info | info |
| sift128_1m | vsim_p50_ms_c50 | ms | 1,827 | 3.33 | 6.93 | 4.09 | info | info |
| sift128_1m | vsim_p50_ms_c8 | ms | 309.4 | 0.585 | 1.18 | 0.72 | info | info |
| sift128_1m | vsim_p99_ms_c1 | ms | 149.3 | 0.427 | 0.692 | 0.462 | info | info |
| sift128_1m | vsim_p99_ms_c50 | ms | 4,853 | 4.02 | 12.33 | 4.79 | info | info |
| sift128_1m | vsim_p99_ms_c8 | ms | 496.9 | 0.986 | 2.38 | 1.25 | info | info |
| sift128_1m | vsim_qps_c1 | q/s | 6.95 | 2,822 | 1,827 | 2,565 | rel: >= 2,222 (15% under 2,614, recorded 2,565 scaled by host speed 1.02x (group))<br>vs_redis: 0.65x Redis <= 1.2x | pass<br>pass |
| sift128_1m | vsim_qps_c50 | q/s | 25.21 | 14,960 | 7,034 | 12,248 | rel: >= 10,609 (15% under 12,481, recorded 12,248 scaled by host speed 1.02x (group))<br>vs_redis: 0.47x Redis <= 1.15x | pass<br>pass |
| sift128_1m | vsim_qps_c8 | q/s | 25.77 | 12,695 | 6,226 | 10,387 | rel: >= 8,997 (15% under 10,585, recorded 10,387 scaled by host speed 1.02x (group))<br>vs_redis: 0.49x Redis <= 1.15x | pass<br>pass |

## 46-values-near-slab-limits

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| near-2k | cpu_step_2016_2028 | x | 1.03 | 1.04 | 0.997 | 1.01 | info | info |
| near-2k | cpu_us_1900 | us | 2.08 | 2.13 | 1.88 | 1.77 | info | info |
| near-2k | cpu_us_2000 | us | 2.1 | 2.13 | 1.84 | 1.79 | info | info |
| near-2k | cpu_us_2016 | us | 2.07 | 2.09 | 1.99 | 1.79 | info | info |
| near-2k | cpu_us_2028 | us | 2.13 | 2.17 | 1.98 | 1.81 | info | info |
| near-2k | cpu_us_2100 | us | 2.18 | 2.2 | 2.05 | 1.83 | info | info |
| near-2k | cpu_us_2200 | us | 2.23 | 2.27 | 2.08 | 1.94 | info | info |
| near-2k | rss_b_1900 | B | 2,036 | 2,038 | 2,190 | 2,035 | info | info |
| near-2k | rss_b_2000 | B | 2,098 | 2,113 | 2,191 | 2,106 | info | info |
| near-2k | rss_b_2016 | B | 2,100 | 2,108 | 2,191 | 2,105 | info | info |
| near-2k | rss_b_2028 | B | 2,166 | 2,158 | 2,191 | 2,152 | info | info |
| near-2k | rss_b_2100 | B | 2,240 | 2,203 | 2,657 | 2,201 | rel: <= 2,267 (3% over 2,201) | pass |
| near-2k | rss_b_2200 | B | 2,317 | 2,296 | 2,660 | 2,297 | info | info |
| near-2k | set_kops_1900 | kops | 1,644 | 1,620 | 532.4 | 1,868 | info | info |
| near-2k | set_kops_2000 | kops | 1,590 | 1,590 | 542.2 | 1,786 | info | info |
| near-2k | set_kops_2016 | kops | 1,549 | 1,568 | 502.2 | 1,763 | info | info |
| near-2k | set_kops_2028 | kops | 1,542 | 1,571 | 505.3 | 1,770 | info | info |
| near-2k | set_kops_2100 | kops | 1,552 | 1,555 | 487.7 | 1,788 | info | info |
| near-2k | set_kops_2200 | kops | 1,421 | 1,430 | 481.5 | 1,629 | info | info |
| near-2k | step_2016_2028 | x | 0.991 | 0.998 | 1 | 1.01 | bound: >= 0.97 | pass |
| near-2k | used_b_1900 | B | 1,967 | 1,967 | 2,106 | 1,967 | info | info |
| near-2k | used_b_2000 | B | 2,063 | 2,063 | 2,106 | 2,063 | info | info |
| near-2k | used_b_2016 | B | 2,063 | 2,063 | 2,106 | 2,063 | info | info |
| near-2k | used_b_2028 | B | 2,127 | 2,111 | 2,106 | 2,111 | info | info |
| near-2k | used_b_2100 | B | 2,191 | 2,159 | 2,618 | 2,159 | info | info |
| near-2k | used_b_2200 | B | 2,255 | 2,255 | 2,618 | 2,255 | info | info |
| near-2k | worst_overhead_pct | % | 2.73 | 2.45 | 18.81 | 2.46 | bound: <= 3 | pass |
| near-4k | cpu_step_4048_4056 | x | 1.07 | 1.08 | 1.03 | 1.08 | info | info |
| near-4k | cpu_step_4064_4072 | x | 1.11 | 1.03 | 1.01 | 1.06 | info | info |
| near-4k | cpu_step_4088_4100 | x | 1.02 | 1.03 | 1.06 | 1.02 | info | info |
| near-4k | cpu_us_3500 | us | 2.96 | 2.98 | 3.07 | 2.58 | info | info |
| near-4k | cpu_us_3600 | us | 3.13 | 3.19 | 3.04 | 2.67 | info | info |
| near-4k | cpu_us_3700 | us | 3.14 | 3.14 | 2.97 | 2.67 | info | info |
| near-4k | cpu_us_3800 | us | 3.12 | 3.15 | 3.01 | 2.68 | info | info |
| near-4k | cpu_us_3900 | us | 3.18 | 3.22 | 3.1 | 2.74 | info | info |
| near-4k | cpu_us_4000 | us | 3.18 | 3.21 | 3.09 | 2.76 | info | info |
| near-4k | cpu_us_4048 | us | 3.08 | 3.12 | 3.19 | 2.65 | info | info |
| near-4k | cpu_us_4056 | us | 3.33 | 3.38 | 3.27 | 2.87 | info | info |
| near-4k | cpu_us_4064 | us | 3.33 | 3.4 | 3.44 | 2.84 | info | info |
| near-4k | cpu_us_4072 | us | 3.67 | 3.49 | 3.49 | 2.98 | info | info |
| near-4k | cpu_us_4088 | us | 3.73 | 3.49 | 3.49 | 2.93 | info | info |
| near-4k | cpu_us_4100 | us | 3.81 | 3.57 | 3.68 | 2.99 | info | info |
| near-4k | cpu_us_4200 | us | 3.84 | 3.55 | 3.73 | 3.05 | info | info |
| near-4k | cpu_us_4300 | us | 3.87 | 3.62 | 3.14 | 3.08 | info | info |
| near-4k | cpu_us_4400 | us | 3.87 | 3.63 | 2.98 | 3.07 | info | info |
| near-4k | cpu_us_4500 | us | 3.88 | 3.61 | 2.56 | 3.12 | info | info |
| near-4k | rss_b_3500 | B | 3,685 | 3,586 | 3,675 | 3,589 | info | info |
| near-4k | rss_b_3600 | B | 3,902 | 3,753 | 4,299 | 3,749 | info | info |
| near-4k | rss_b_3700 | B | 3,902 | 3,833 | 4,299 | 3,832 | info | info |
| near-4k | rss_b_3800 | B | 3,900 | 3,915 | 4,299 | 3,915 | info | info |
| near-4k | rss_b_3900 | B | 4,141 | 4,002 | 4,300 | 4,003 | info | info |
| near-4k | rss_b_4000 | B | 4,141 | 4,094 | 4,299 | 4,094 | info | info |
| near-4k | rss_b_4048 | B | 4,143 | 4,143 | 4,300 | 4,140 | info | info |
| near-4k | rss_b_4056 | B | 4,142 | 4,146 | 4,300 | 4,139 | info | info |
| near-4k | rss_b_4064 | B | 4,142 | 4,142 | 4,300 | 4,142 | info | info |
| near-4k | rss_b_4072 | B | 4,189 | 4,192 | 4,299 | 4,190 | info | info |
| near-4k | rss_b_4088 | B | 4,192 | 4,196 | 4,300 | 4,184 | info | info |
| near-4k | rss_b_4100 | B | 4,212 | 4,283 | 5,233 | 4,287 | info | info |
| near-4k | rss_b_4200 | B | 4,307 | 4,396 | 5,234 | 4,393 | info | info |
| near-4k | rss_b_4300 | B | 4,402 | 4,482 | 5,233 | 4,484 | rel: <= 4,618 (3% over 4,484) | pass |
| near-4k | rss_b_4400 | B | 4,498 | 4,574 | 5,232 | 4,573 | info | info |
| near-4k | rss_b_4500 | B | 4,610 | 4,697 | 5,232 | 4,695 | info | info |
| near-4k | set_kops_3500 | kops | 1,178 | 1,155 | 325.9 | 1,269 | info | info |
| near-4k | set_kops_3600 | kops | 1,114 | 1,094 | 328.6 | 1,178 | info | info |
| near-4k | set_kops_3700 | kops | 1,108 | 1,101 | 335.0 | 1,169 | info | info |
| near-4k | set_kops_3800 | kops | 1,114 | 1,113 | 331.9 | 1,172 | info | info |
| near-4k | set_kops_3900 | kops | 1,110 | 1,100 | 322.2 | 1,171 | info | info |
| near-4k | set_kops_4000 | kops | 1,091 | 1,096 | 323.7 | 1,165 | info | info |
| near-4k | set_kops_4048 | kops | 1,114 | 1,109 | 314.3 | 1,173 | info | info |
| near-4k | set_kops_4056 | kops | 1,017 | 1,031 | 305.2 | 1,098 | info | info |
| near-4k | set_kops_4064 | kops | 1,007 | 1,017 | 291.7 | 1,091 | info | info |
| near-4k | set_kops_4072 | kops | 980.3 | 1,011 | 287.6 | 1,087 | info | info |
| near-4k | set_kops_4088 | kops | 987.4 | 1,008 | 286.7 | 1,075 | info | info |
| near-4k | set_kops_4100 | kops | 964.2 | 1,006 | 271.7 | 1,074 | info | info |
| near-4k | set_kops_4200 | kops | 950.6 | 998.0 | 268.1 | 1,085 | info | info |
| near-4k | set_kops_4300 | kops | 953.5 | 996.5 | 319.2 | 1,067 | info | info |
| near-4k | set_kops_4400 | kops | 951.6 | 991.7 | 335.8 | 1,074 | info | info |
| near-4k | set_kops_4500 | kops | 928.1 | 947.7 | 389.8 | 1,051 | info | info |
| near-4k | step_4048_4056 | x | 0.922 | 0.928 | 0.973 | 0.935 | info | info |
| near-4k | step_4064_4072 | x | 0.974 | 1 | 0.991 | 1 | rel: >= 0.97 (3% under 1) | pass |
| near-4k | step_4088_4100 | x | 0.975 | 0.998 | 0.947 | 0.988 | bound: >= 0.97 | pass |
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
| near-4k | worst_overhead_pct | % | 6.24 | 2.8 | 23.37 | 2.74 | bound: <= 3 | pass |
| near-max | cpu_step_26192_26208 | x | 1.01 | 0.999 | 0.991 | 0.973 | info | info |
| near-max | cpu_us_24000 | us | 21.26 | 20.73 | 9.04 | 18.89 | info | info |
| near-max | cpu_us_25000 | us | 15.89 | 15.45 | 9.44 | 13.92 | info | info |
| near-max | cpu_us_26000 | us | 16.98 | 15.56 | 9.65 | 14.86 | info | info |
| near-max | cpu_us_26192 | us | 16.12 | 15.54 | 9.84 | 14.51 | info | info |
| near-max | cpu_us_26208 | us | 15.96 | 15.06 | 9.69 | 14.08 | info | info |
| near-max | cpu_us_27000 | us | 16.11 | 15.39 | 9.78 | 14.39 | info | info |
| near-max | cpu_us_28000 | us | 16.17 | 15.57 | 11.55 | 14.18 | info | info |
| near-max | rss_b_24000 | B | 24,168 | 24,563 | 24,869 | 24,555 | info | info |
| near-max | rss_b_25000 | B | 25,172 | 25,764 | 28,984 | 25,761 | rel: <= 26,534 (3% over 25,761) | pass |
| near-max | rss_b_26000 | B | 26,159 | 26,403 | 28,987 | 26,390 | info | info |
| near-max | rss_b_26192 | B | 26,369 | 26,412 | 28,986 | 26,411 | info | info |
| near-max | rss_b_26208 | B | 26,385 | 26,410 | 28,987 | 26,400 | info | info |
| near-max | rss_b_27000 | B | 27,180 | 27,188 | 28,984 | 27,191 | info | info |
| near-max | rss_b_28000 | B | 28,168 | 28,188 | 28,988 | 28,197 | info | info |
| near-max | set_kops_24000 | kops | 186.8 | 191.5 | 110.6 | 210.1 | info | info |
| near-max | set_kops_25000 | kops | 248.7 | 254.8 | 105.5 | 282.3 | info | info |
| near-max | set_kops_26000 | kops | 232.7 | 253.4 | 103.7 | 261.3 | info | info |
| near-max | set_kops_26192 | kops | 244.7 | 254.3 | 101.7 | 270.8 | info | info |
| near-max | set_kops_26208 | kops | 247.8 | 262.0 | 103.3 | 279.9 | info | info |
| near-max | set_kops_27000 | kops | 245.3 | 256.9 | 102.1 | 273.9 | info | info |
| near-max | set_kops_28000 | kops | 239.9 | 251.2 | 86.41 | 272.1 | info | info |
| near-max | step_26192_26208 | x | 0.985 | 1 | 1.01 | 1.03 | bound: >= 0.97 | pass |
| near-max | used_b_24000 | B | 24,075 | 24,451 | 24,632 | 24,451 | info | info |
| near-max | used_b_25000 | B | 25,075 | 25,635 | 28,728 | 25,635 | info | info |
| near-max | used_b_26000 | B | 26,075 | 26,275 | 28,728 | 26,275 | info | info |
| near-max | used_b_26192 | B | 26,267 | 26,275 | 28,728 | 26,275 | info | info |
| near-max | used_b_26208 | B | 26,283 | 26,291 | 28,728 | 26,283 | info | info |
| near-max | used_b_27000 | B | 27,075 | 27,083 | 28,728 | 27,075 | info | info |
| near-max | used_b_28000 | B | 28,075 | 28,083 | 28,728 | 28,075 | info | info |
| near-max | worst_overhead_pct | % | 0.0804 | 2.3 | 12.46 | 2.28 | bound: <= 3 | pass |

## 49-request-response

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio4 | c16_client_cpus | cpus | 4 | 4 | 3.99 | 4 | info | info |
| tokio4 | c16_ops_per_s | ops/s | 125,374 | 125,435 | 117,571 | 117,094 | info | info |
| tokio4 | c16_p50_us | us | 123.0 | 123.0 | 131.0 | 131.0 | info | info |
| tokio4 | c16_p99_us | us | 155.0 | 154.0 | 176.0 | 160.0 | info | info |
| tokio4 | c16_server_cpus | cpus | 1.98 | 1.95 | 2.39 | 1.72 | info | info |
| tokio4 | c1_client_cpus | cpus | 0.609 | 0.619 | 0.389 | 0.685 | info | info |
| tokio4 | c1_ops_per_s | ops/s | 19,964 | 20,041 | 12,586 | 22,412 | info | info |
| tokio4 | c1_p50_us | us | 47.00 | 46.00 | 76.00 | 41.00 | info | info |
| tokio4 | c1_p99_us | us | 62.00 | 64.00 | 100.0 | 52.00 | info | info |
| tokio4 | c1_server_cpus | cpus | 0.31 | 0.308 | 0.458 | 0.301 | info | info |
| tokio4 | c48_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio4 | c48_ops_per_s | ops/s | 141,264 | 140,585 | 134,419 | 129,316 | vs_redis: 0.96x Redis <= 1.03x<br>rel: >= 113,678 (10% under 126,309, recorded 129,316 scaled by host speed 0.98x (host)) | pass<br>pass |
| tokio4 | c48_p50_us | us | 335.0 | 336.0 | 351.0 | 366.0 | info | info |
| tokio4 | c48_p99_us | us | 390.0 | 390.0 | 428.0 | 403.0 | info | info |
| tokio4 | c48_server_cpus | cpus | 2.18 | 2.13 | 2.5 | 1.89 | info | info |
| tokio4 | c4_client_cpus | cpus | 2.37 | 2.37 | 1.85 | 2.78 | info | info |
| tokio4 | c4_ops_per_s | ops/s | 53,828 | 54,595 | 41,260 | 61,406 | info | info |
| tokio4 | c4_p50_us | us | 68.00 | 67.00 | 92.00 | 58.00 | info | info |
| tokio4 | c4_p99_us | us | 105.0 | 103.0 | 122.0 | 88.00 | info | info |
| tokio4 | c4_server_cpus | cpus | 1.17 | 1.18 | 1.35 | 1.1 | info | info |
| tokio4 | c500_client_cpus | cpus | 4.01 | 4.01 | 4.01 | 4.01 | info | info |
| tokio4 | c500_ops_per_s | ops/s | 152,412 | 154,375 | 147,262 | 139,375 | vs_redis: 0.95x Redis <= 1.08x<br>rel: >= 122,520 (10% under 136,134, recorded 139,375 scaled by host speed 0.98x (host)) | pass<br>pass |
| tokio4 | c500_p50_us | us | 3,267 | 3,236 | 3,395 | 3,596 | info | info |
| tokio4 | c500_p99_us | us | 3,735 | 3,768 | 3,897 | 4,062 | info | info |
| tokio4 | c500_server_cpus | cpus | 2.31 | 2.32 | 2.49 | 2.05 | info | info |
| tokio8 | c16_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio8 | c16_ops_per_s | ops/s | 126,404 | 125,585 | 117,011 | 116,854 | info | info |
| tokio8 | c16_p50_us | us | 122.0 | 123.0 | 132.0 | 131.0 | info | info |
| tokio8 | c16_p99_us | us | 154.0 | 154.0 | 176.0 | 161.0 | info | info |
| tokio8 | c16_server_cpus | cpus | 1.95 | 1.93 | 2.37 | 1.71 | info | info |
| tokio8 | c1_client_cpus | cpus | 0.61 | 0.611 | 0.387 | 0.687 | info | info |
| tokio8 | c1_ops_per_s | ops/s | 20,151 | 20,245 | 12,298 | 22,245 | info | info |
| tokio8 | c1_p50_us | us | 46.00 | 46.00 | 76.00 | 41.00 | info | info |
| tokio8 | c1_p99_us | us | 61.00 | 62.00 | 105.0 | 57.00 | info | info |
| tokio8 | c1_server_cpus | cpus | 0.311 | 0.311 | 0.468 | 0.301 | info | info |
| tokio8 | c48_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio8 | c48_ops_per_s | ops/s | 140,348 | 140,325 | 133,031 | 129,704 | vs_redis: 0.95x Redis <= 1.03x<br>rel: >= 114,019 (10% under 126,687, recorded 129,704 scaled by host speed 0.98x (host)) | pass<br>pass |
| tokio8 | c48_p50_us | us | 336.0 | 337.0 | 354.0 | 365.0 | info | info |
| tokio8 | c48_p99_us | us | 432.0 | 417.0 | 432.0 | 401.0 | info | info |
| tokio8 | c48_server_cpus | cpus | 1.82 | 1.88 | 2.5 | 1.91 | info | info |
| tokio8 | c4_client_cpus | cpus | 2.37 | 2.37 | 1.84 | 2.79 | info | info |
| tokio8 | c4_ops_per_s | ops/s | 55,359 | 55,195 | 40,319 | 61,039 | info | info |
| tokio8 | c4_p50_us | us | 65.00 | 66.00 | 94.00 | 59.00 | info | info |
| tokio8 | c4_p99_us | us | 101.0 | 102.0 | 126.0 | 89.00 | info | info |
| tokio8 | c4_server_cpus | cpus | 1.18 | 1.18 | 1.37 | 1.1 | info | info |
| tokio8 | c500_client_cpus | cpus | 4.01 | 4.01 | 4.01 | 4.01 | info | info |
| tokio8 | c500_ops_per_s | ops/s | 154,286 | 155,175 | 145,416 | 139,694 | vs_redis: 0.94x Redis <= 1.08x<br>rel: >= 122,801 (10% under 136,445, recorded 139,694 scaled by host speed 0.98x (host)) | pass<br>pass |
| tokio8 | c500_p50_us | us | 3,206 | 3,198 | 3,428 | 3,564 | info | info |
| tokio8 | c500_p99_us | us | 3,776 | 3,764 | 3,891 | 3,988 | info | info |
| tokio8 | c500_server_cpus | cpus | 1.65 | 1.64 | 2.49 | 1.76 | info | info |
| uring4 | c16_client_cpus | cpus | 4 | 4 | 3.99 | 4 | info | info |
| uring4 | c16_ops_per_s | ops/s | 112,128 | 117,302 | 116,839 | 110,606 | info | info |
| uring4 | c16_p50_us | us | 138.0 | 132.0 | 132.0 | 140.0 | info | info |
| uring4 | c16_p99_us | us | 165.0 | 161.0 | 177.0 | 166.0 | info | info |
| uring4 | c16_server_cpus | cpus | 1.69 | 1.67 | 2.37 | 1.5 | info | info |
| uring4 | c1_client_cpus | cpus | 0.594 | 0.595 | 0.373 | 0.655 | info | info |
| uring4 | c1_ops_per_s | ops/s | 19,155 | 19,060 | 12,091 | 20,221 | info | info |
| uring4 | c1_p50_us | us | 48.00 | 49.00 | 77.00 | 46.00 | info | info |
| uring4 | c1_p99_us | us | 66.00 | 65.00 | 109.0 | 62.00 | info | info |
| uring4 | c1_server_cpus | cpus | 0.365 | 0.36 | 0.506 | 0.356 | info | info |
| uring4 | c48_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| uring4 | c48_ops_per_s | ops/s | 122,489 | 129,738 | 132,810 | 120,845 | vs_redis: 1.02x Redis <= 1.03x<br>vs_v1_2_2: 0.94x v1.2.2 <= 0.99x<br>rel: >= 112,056 (10% under 124,507, recorded 120,845 scaled by host speed 1.03x (group)) | pass<br>pass<br>pass |
| uring4 | c48_p50_us | us | 388.0 | 366.0 | 355.0 | 393.0 | info | info |
| uring4 | c48_p99_us | us | 429.0 | 414.0 | 436.0 | 433.0 | info | info |
| uring4 | c48_server_cpus | cpus | 1.86 | 1.87 | 2.5 | 1.71 | info | info |
| uring4 | c4_client_cpus | cpus | 2.6 | 2.57 | 1.86 | 2.86 | info | info |
| uring4 | c4_ops_per_s | ops/s | 56,484 | 55,712 | 41,514 | 57,595 | info | info |
| uring4 | c4_p50_us | us | 65.00 | 66.00 | 90.00 | 64.00 | info | info |
| uring4 | c4_p99_us | us | 86.00 | 88.00 | 126.0 | 83.00 | info | info |
| uring4 | c4_server_cpus | cpus | 1.13 | 1.1 | 1.4 | 1.07 | info | info |
| uring4 | c500_client_cpus | cpus | 4.01 | 4.01 | 4.01 | 4.02 | info | info |
| uring4 | c500_ops_per_s | ops/s | 130,781 | 139,679 | 145,929 | 124,811 | vs_redis: 1.04x Redis <= 1.08x<br>rel: >= 115,734 (10% under 128,593, recorded 124,811 scaled by host speed 1.03x (group)) | pass<br>pass |
| uring4 | c500_p50_us | us | 3,815 | 3,575 | 3,408 | 3,995 | info | info |
| uring4 | c500_p99_us | us | 4,166 | 3,939 | 3,850 | 4,483 | info | info |
| uring4 | c500_server_cpus | cpus | 2.01 | 2.05 | 2.49 | 1.94 | info | info |

## 50-keys-wildcard

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| uring4 | get_max_scan_ms | ms | 1000.0 | 9.19 | 454.3 | 6.08 | vs_v1_2_2: 0.01x v1.2.2 <= 0.25x<br>vs_redis: 0.02x Redis <= 0.25x | pass<br>pass |
| uring4 | get_ops_noscan | ops/s | 147,684 | 165,710 | 171,202 | 179,084 | info | info |
| uring4 | get_ops_scan | ops/s | 153,827 | 168,292 | 43,368 | 182,457 | rel: >= 151,296 (10% under 168,106, recorded 182,457 scaled by host speed 0.92x (anchor)) | pass |
| uring4 | get_p999_noscan_ms | ms | 5.05 | 3.36 | 4.05 | 3.12 | info | info |
| uring4 | get_p999_scan_ms | ms | 318.9 | 4.68 | 260.4 | 3.58 | vs_v1_2_2: 0.01x v1.2.2 <= 0.25x<br>vs_redis: 0.02x Redis <= 0.25x | pass<br>pass |
| uring4 | get_p99_scan_ms | ms | 3.66 | 3.28 | 191.8 | 2.97 | info | info |
| uring4 | keys_ms | ms | 200.3 | 18.71 | 184.1 | 17.64 | vs_v1_2_2: 0.09x v1.2.2 <= 0.2x<br>vs_redis: 0.10x Redis <= 0.2x | pass<br>pass |
| uring4 | keys_scan_ms | ms | 317.9 | 27.25 | 187.6 | 26.25 | info | info |

## 51-filtered-flat-knn

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| flat1536 | big_c64_lookups_per_s | q/s | 383.4 | 1,204 | 682.5 | 844.1 | vs_v1_2_2: 0.32x v1.2.2 <= 0.8x<br>vs_redis: 0.57x Redis <= 0.87x<br>rel: >= 711.3 (10% under 790.4, recorded 844.1 scaled by host speed 0.94x (group)) | pass<br>pass<br>pass |
| flat1536 | big_c64_p99_ms | ms | 184.5 | 63.12 | 172.7 | 89.77 | info | info |
| flat1536 | big_c8_lookups_per_s | q/s | 383.6 | 1,363 | 633.4 | 834.2 | vs_v1_2_2: 0.28x v1.2.2 <= 0.8x<br>vs_redis: 0.46x Redis <= 0.87x<br>rel: >= 703.0 (10% under 781.1, recorded 834.2 scaled by host speed 0.94x (group)) | pass<br>pass<br>pass |
| flat1536 | big_c8_p99_ms | ms | 23.22 | 7.83 | 22.98 | 15.39 | info | info |
| flat1536 | load_docs_per_s | docs/s | 45,865 | 50,586 | 33,455 | 47,266 | info | info |
| flat1536 | none_c8_lookups_per_s | q/s | 44.40 | 66.80 | 44.00 | 83.20 | info | info |
| flat1536 | none_c8_p99_ms | ms | 273.4 | 133.7 | 226.5 | 149.6 | info | info |
| flat1536 | small_c64_lookups_per_s | q/s | 22,642 | 29,642 | 13,172 | 29,616 | info | info |
| flat1536 | small_c64_p99_ms | ms | 3.53 | 2.72 | 8.56 | 2.69 | info | info |
| flat1536 | small_c8_lookups_per_s | q/s | 20,340 | 25,921 | 10,397 | 24,517 | info | info |
| flat1536 | small_c8_p99_ms | ms | 0.564 | 0.523 | 3.25 | 0.546 | info | info |
| flat1536 | used_memory_per_doc | B | 12,992 | 12,854 | 14,764 | 12,892 | rel: <= 13,537 (5% over 12,892) | pass |
| flat1536 | wrong_top5 | queries | 0 | 0 | 0 | 0 | bound: <= 0 | pass |

## 54-yii2-mutex

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| uring4 | eval_p50_us | us | 272.0 | 135.0 | 190.0 | 125.0 | vs_redis: 0.71x Redis <= 0.9x | pass |
| uring4 | eval_p99_us | us | 791.0 | 188.0 | 332.0 | 172.0 | vs_redis: 0.57x Redis <= 1.1x | pass |
| uring4 | ops_per_s | ops/s | 118,710 | 238,991 | 164,874 | 258,952 | vs_redis: 0.69x Redis <= 0.833333x<br>vs_v1_2_2: 0.50x v1.2.2 <= 0.625x<br>rel: >= 209,066 (10% under 232,295, recorded 258,952 scaled by host speed 0.90x (group)) | pass<br>pass<br>pass |
| uring4 | server_cpus | cpus | 3.26 | 4 | 2.85 | 4 | info | info |
| uring4 | set_p50_us | us | 192.0 | 130.0 | 187.0 | 119.0 | info | info |
| uring4 | set_p99_us | us | 827.0 | 181.0 | 327.0 | 164.0 | info | info |

## 56-burst-between-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | burst_cpu_us | us | 313.1 | 243.9 | 310.6 | 253.3 | info | info |
| tokio | burst_reads | reads | 13.00 | 2 | 3 | 2 | rel: <= 2.25 (0% over 2, +0.25)<br>vs_v1_2_2: 0.15x v1.2.2 <= 1.1x | pass<br>pass |
| tokio | slow_cpu_us | us | 80.52 | 109.4 | 75.42 | 120.4 | info | info |
| uring | burst_cpu_us | us | 255.3 | 251.1 | 315.3 | 252.5 | info | info |
| uring | burst_reads | reads | 2 | 2 | 3 | 2 | rel: <= 2.25 (0% over 2, +0.25)<br>vs_v1_2_2: 1.00x v1.2.2 <= 1.1x | pass<br>pass |
| uring | slow_cpu_us | us | 93.21 | 95.23 | 68.33 | 127.6 | info | info |

## 63-scripts-one-key

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| uring2 | hot_eval_ops | calls/s | 146,495 | 156,798 | 86,571 | 181,998 | vs_redis: 0.55x Redis <= 0.769231x<br>vs_v1_2_2: 0.93x v1.2.2 <= 1x<br>rel: >= 150,021 (10% under 166,690, recorded 181,998 scaled by host speed 0.92x (group)) | pass<br>pass<br>pass |
| uring2 | hot_eval_p50_us | us | 215.0 | 198.0 | 365.0 | 167.0 | info | info |
| uring2 | hot_eval_p99_us | us | 295.0 | 290.0 | 512.0 | 276.0 | info | info |
| uring2 | hot_evalsha_ops | calls/s | 128,782 | 158,181 | 89,242 | 185,143 | vs_redis: 0.56x Redis <= 0.769231x<br>vs_v1_2_2: 0.81x v1.2.2 <= 1x<br>rel: >= 152,613 (10% under 169,571, recorded 185,143 scaled by host speed 0.92x (group)) | pass<br>pass<br>pass |
| uring2 | hot_evalsha_p50_us | us | 245.0 | 196.0 | 355.0 | 165.0 | info | info |
| uring2 | hot_evalsha_p99_us | us | 332.0 | 290.0 | 499.0 | 266.0 | info | info |
| uring2 | keys_ops | calls/s | 126,001 | 150,647 | 86,316 | 173,283 | vs_redis: 0.57x Redis <= 0.714286x<br>rel: >= 142,837 (10% under 158,708, recorded 173,283 scaled by host speed 0.92x (group)) | pass<br>pass |
| uring2 | keys_p50_us | us | 251.0 | 211.0 | 365.0 | 182.0 | info | info |
| uring2 | keys_p99_us | us | 351.0 | 256.0 | 519.0 | 235.0 | info | info |
| uring2 | tags_ops | calls/s | 144,130 | 152,479 | 86,636 | 174,864 | vs_redis: 0.57x Redis <= 0.714286x<br>rel: >= 144,140 (10% under 160,156, recorded 174,864 scaled by host speed 0.92x (group)) | pass<br>pass |
| uring2 | tags_p50_us | us | 219.0 | 206.0 | 365.0 | 180.0 | info | info |
| uring2 | tags_p99_us | us | 272.0 | 255.0 | 517.0 | 233.0 | info | info |
| uring4 | hot_eval_ops | calls/s | 157,984 | 174,430 | 163,985 | 183,156 | vs_redis: 0.94x Redis <= 1.25x<br>vs_v1_2_2: 0.91x v1.2.2 <= 1x<br>rel: >= 158,752 (10% under 176,391, recorded 183,156 scaled by host speed 0.96x (group)) | pass<br>pass<br>pass |
| uring4 | hot_eval_p50_us | us | 194.0 | 145.0 | 190.0 | 136.0 | info | info |
| uring4 | hot_eval_p99_us | us | 413.0 | 429.0 | 328.0 | 391.0 | info | info |
| uring4 | hot_evalsha_ops | calls/s | 161,083 | 184,372 | 171,009 | 190,872 | vs_redis: 0.93x Redis <= 1.25x<br>vs_v1_2_2: 0.87x v1.2.2 <= 1x<br>rel: >= 165,440 (10% under 183,823, recorded 190,872 scaled by host speed 0.96x (group)) | pass<br>pass<br>pass |
| uring4 | hot_evalsha_p50_us | us | 186.0 | 138.0 | 181.0 | 131.0 | info | info |
| uring4 | hot_evalsha_p99_us | us | 431.0 | 498.0 | 319.0 | 425.0 | info | info |
| uring4 | keys_ops | calls/s | 139,608 | 218,394 | 163,051 | 227,772 | vs_redis: 0.75x Redis <= 0.909091x<br>rel: >= 197,424 (10% under 219,359, recorded 227,772 scaled by host speed 0.96x (group)) | pass<br>pass |
| uring4 | keys_p50_us | us | 225.0 | 144.0 | 190.0 | 137.0 | info | info |
| uring4 | keys_p99_us | us | 336.0 | 193.0 | 327.0 | 190.0 | info | info |
| uring4 | tags_ops | calls/s | 206,065 | 221,529 | 164,619 | 229,591 | vs_redis: 0.74x Redis <= 0.909091x<br>rel: >= 199,000 (10% under 221,112, recorded 229,591 scaled by host speed 0.96x (group)) | pass<br>pass |
| uring4 | tags_p50_us | us | 153.0 | 142.0 | 189.0 | 136.0 | info | info |
| uring4 | tags_p99_us | us | 204.0 | 192.0 | 325.0 | 188.0 | info | info |

## 64-ft-and-small-large

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| gorse-1m | hidden_subset_sort_hits | docs | 210.0 | 210.0 | 210.0 | 210.0 | bound: == 210.0 | pass |
| gorse-1m | hidden_subset_sort_p50_ms | ms | 6.92 | 4.29 | 4.44 | 4.81 | rel: <= 5.56 (30% over 4.28, +0.05, recorded 4.81 scaled by host speed 1.12x (group))<br>vs_redis: 0.97x Redis <= 1.5x | pass<br>pass |
| gorse-1m | hidden_subset_sort_server_us | us | 3,790 | 1,036 | 1,226 | 1,409 | rel: <= 1,631 (30% over 1,254, +10, recorded 1,409 scaled by host speed 1.12x (group))<br>vs_redis: 0.84x Redis <= 1.15x<br>vs_v1_2_2: 0.27x v1.2.2 <= 0.36x | pass<br>pass<br>pass |
| gorse-1m | i2i_absent_subset_hits | docs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| gorse-1m | i2i_absent_subset_p50_ms | ms | 2.07 | 0.0635 | 0.109 | 0.067 | rel: <= 0.11 (30% over 0.0596, +0.05, recorded 0.067 scaled by host speed 1.12x (group))<br>vs_redis: 0.58x Redis <= 1.5x | pass<br>pass |
| gorse-1m | i2i_absent_subset_server_us | us | 1,993 | 5.03 | 30.75 | 5.3 | rel: <= 14.71 (30% over 4.71, +10, recorded 5.3 scaled by host speed 1.12x (group))<br>vs_redis: 0.16x Redis <= 0.6x<br>vs_v1_2_2: 0.00x v1.2.2 <= 0.02x | pass<br>pass<br>pass |
| gorse-1m | i2i_disjoint_category_hits | docs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| gorse-1m | i2i_disjoint_category_p50_ms | ms | 2.12 | 0.0714 | 0.116 | 0.075 | rel: <= 0.117 (30% over 0.0668, +0.05, recorded 0.075 scaled by host speed 1.12x (group))<br>vs_redis: 0.62x Redis <= 1.5x | pass<br>pass |
| gorse-1m | i2i_disjoint_category_server_us | us | 2,039 | 10.47 | 34.31 | 12.63 | rel: <= 21.24 (30% over 11.24, +10, recorded 12.63 scaled by host speed 1.12x (group))<br>vs_redis: 0.31x Redis <= 0.6x<br>vs_v1_2_2: 0.01x v1.2.2 <= 0.02x | pass<br>pass<br>pass |
| gorse-1m | i2i_disjoint_subset_hits | docs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| gorse-1m | i2i_disjoint_subset_p50_ms | ms | 2.12 | 0.0671 | 0.113 | 0.0707 | rel: <= 0.113 (30% over 0.0629, +0.05, recorded 0.0707 scaled by host speed 1.12x (group))<br>vs_redis: 0.59x Redis <= 1.5x | pass<br>pass |
| gorse-1m | i2i_disjoint_subset_server_us | us | 2,036 | 9.96 | 33.27 | 10.35 | rel: <= 19.22 (30% over 9.22, +10, recorded 10.35 scaled by host speed 1.12x (group))<br>vs_redis: 0.30x Redis <= 0.6x<br>vs_v1_2_2: 0.00x v1.2.2 <= 0.02x | pass<br>pass<br>pass |
| gorse-1m | index_bytes_per_doc | B | 423.0 | 370.6 | 299.6 | 370.6 | info | info |
| gorse-1m | load_docs_per_s | docs/s | 44,760 | 45,779 | 39,677 | 42,849 | info | info |
| gorse-1m | rec_hidden_nosort_hits | docs | 155.0 | 155.0 | 155.0 | 155.0 | bound: == 155.0 | pass |
| gorse-1m | rec_hidden_nosort_p50_ms | ms | 4.47 | 2.08 | 2.09 | 2.34 | rel: <= 2.71 (30% over 2.09, +0.05, recorded 2.34 scaled by host speed 1.12x (group))<br>vs_redis: 1.00x Redis <= 1.5x | pass<br>pass |
| gorse-1m | rec_hidden_nosort_server_us | us | 2,861 | 462.0 | 475.9 | 625.0 | rel: <= 723.3 (30% over 556.4, +10, recorded 625.0 scaled by host speed 1.12x (group))<br>vs_redis: 0.97x Redis <= 1.3x<br>vs_v1_2_2: 0.16x v1.2.2 <= 0.27x | pass<br>pass<br>pass |
| gorse-1m | rec_hidden_sort_hits | docs | 130.0 | 130.0 | 130.0 | 130.0 | bound: == 130.0 | pass |
| gorse-1m | rec_hidden_sort_p50_ms | ms | 4.64 | 2.21 | 2.3 | 2.5 | rel: <= 2.89 (30% over 2.22, +0.05, recorded 2.5 scaled by host speed 1.12x (group))<br>vs_redis: 0.96x Redis <= 1.5x | pass<br>pass |
| gorse-1m | rec_hidden_sort_server_us | us | 2,932 | 495.1 | 587.5 | 682.0 | rel: <= 789.2 (30% over 607.1, +10, recorded 682.0 scaled by host speed 1.12x (group))<br>vs_redis: 0.84x Redis <= 1.3x<br>vs_v1_2_2: 0.17x v1.2.2 <= 0.27x | pass<br>pass<br>pass |
| gorse-1m | rec_sort_hits | docs | 155.0 | 155.0 | 155.0 | 155.0 | bound: == 155.0 | pass |
| gorse-1m | rec_sort_p50_ms | ms | 2.56 | 2.24 | 2.32 | 2.5 | rel: <= 2.89 (30% over 2.23, +0.05, recorded 2.5 scaled by host speed 1.12x (group))<br>vs_redis: 0.97x Redis <= 1.5x | pass<br>pass |
| gorse-1m | rec_sort_server_us | us | 872.7 | 499.5 | 578.5 | 680.2 | rel: <= 787.1 (30% over 605.5, +10, recorded 680.2 scaled by host speed 1.12x (group))<br>vs_redis: 0.86x Redis <= 1.25x | pass<br>pass |
| gorse-1m | subset_hidden_sort_hits | docs | 212.0 | 212.0 | 212.0 | 212.0 | bound: == 212.0 | pass |
| gorse-1m | subset_hidden_sort_p50_ms | ms | 7.13 | 4.41 | 4.56 | 4.91 | rel: <= 5.69 (30% over 4.37, +0.05, recorded 4.91 scaled by host speed 1.12x (group))<br>vs_redis: 0.97x Redis <= 1.5x | pass<br>pass |
| gorse-1m | subset_hidden_sort_server_us | us | 3,822 | 1,061 | 1,238 | 1,413 | rel: <= 1,636 (30% over 1,258, +10, recorded 1,413 scaled by host speed 1.12x (group))<br>vs_redis: 0.86x Redis <= 1.15x<br>vs_v1_2_2: 0.28x v1.2.2 <= 0.36x | pass<br>pass<br>pass |
| gorse-1m | subset_sort_hits | docs | 320.0 | 320.0 | 320.0 | 320.0 | bound: == 320.0 | pass |
| gorse-1m | subset_sort_p50_ms | ms | 4.94 | 4.32 | 4.49 | 4.83 | rel: <= 5.58 (30% over 4.3, +0.05, recorded 4.83 scaled by host speed 1.12x (group))<br>vs_redis: 0.96x Redis <= 1.5x | pass<br>pass |
| gorse-1m | subset_sort_server_us | us | 1,707 | 1,048 | 1,192 | 1,390 | rel: <= 1,609 (30% over 1,238, +10, recorded 1,390 scaled by host speed 1.12x (group))<br>vs_redis: 0.88x Redis <= 1.25x | pass<br>pass |
| gorse-1m | u2u_match_hits | docs | 148.0 | 148.0 | 148.0 | 148.0 | bound: == 148.0 | pass |
| gorse-1m | u2u_match_p50_ms | ms | 4.69 | 2.23 | 2.23 | 2.43 | rel: <= 2.82 (30% over 2.17, +0.05, recorded 2.43 scaled by host speed 1.12x (group))<br>vs_redis: 1.00x Redis <= 1.5x | pass<br>pass |
| gorse-1m | u2u_match_server_us | us | 3,017 | 521.9 | 537.9 | 682.5 | rel: <= 789.8 (30% over 607.5, +10, recorded 682.5 scaled by host speed 1.12x (group))<br>vs_redis: 0.97x Redis <= 1.3x<br>vs_v1_2_2: 0.17x v1.2.2 <= 0.27x | pass<br>pass<br>pass |

## Not run this time

`01-scan-match/default/dbsize`, `01-scan-match/default/hscan_match_c1000_calls`, `01-scan-match/default/hscan_match_c1000_distinct`, `01-scan-match/default/hscan_match_c1000_ms`, `01-scan-match/default/keys_schedule_ms`, `01-scan-match/default/keys_schedule_returned`, `01-scan-match/default/scan_all_c1000_calls`, `01-scan-match/default/scan_all_c1000_distinct`, `01-scan-match/default/scan_all_c1000_ms`, `01-scan-match/default/scan_infix_c1000_calls`, `01-scan-match/default/scan_infix_c1000_distinct`, `01-scan-match/default/scan_infix_c1000_ms`, `01-scan-match/default/scan_match_c10000_calls`, `01-scan-match/default/scan_match_c10000_distinct`, `01-scan-match/default/scan_match_c10000_ms`, `01-scan-match/default/scan_match_c1000_calls`, `01-scan-match/default/scan_match_c1000_distinct`, `01-scan-match/default/scan_match_c1000_ms`, `01-scan-match/default/sscan_match_c1000_calls`, `01-scan-match/default/sscan_match_c1000_distinct`, `01-scan-match/default/sscan_match_c1000_ms`, `01-scan-match/default/zscan_match_c1000_calls`, `01-scan-match/default/zscan_match_c1000_distinct`, `01-scan-match/default/zscan_match_c1000_ms`, `02-growth-ping/ex17m/dbsize`, `02-growth-ping/ex17m/load_s`, `02-growth-ping/ex17m/ping_max_ms`, `02-growth-ping/ex17m/ping_p99_ms`, `02-growth-ping/ex17m/pings`, `02-growth-ping/ex17m/pings_over_10ms`, `02-growth-ping/ex17m/rss_loaded_mib`, `02-growth-ping/ex17m/used_memory_mib`, `02-growth-ping/tokio/dbsize`, `02-growth-ping/tokio/load_s`, `02-growth-ping/tokio/ping_max_ms`, `02-growth-ping/tokio/ping_p99_ms`, `02-growth-ping/tokio/pings`, `02-growth-ping/tokio/pings_over_10ms`, `02-growth-ping/tokio/rss_loaded_mib`, `02-growth-ping/tokio/used_memory_mib`, `02-growth-ping/uring1/dbsize`, `02-growth-ping/uring1/load_s`, `02-growth-ping/uring1/ping_max_ms`, `02-growth-ping/uring1/ping_p99_ms`, `02-growth-ping/uring1/pings`, `02-growth-ping/uring1/pings_over_10ms`, `02-growth-ping/uring1/rss_loaded_mib`, `02-growth-ping/uring1/used_memory_mib`, `03-give-back/churn/delete_ms`, `03-give-back/churn/rss_after_15s_mib`, `03-give-back/churn/rss_after_1_5s_mib`, `03-give-back/churn/rss_after_5s_mib`, `03-give-back/churn/rss_loaded_mib`, `03-give-back/churn/rss_start_mib`, `03-give-back/churn/used_after_mib`, `03-give-back/churn/used_loaded_mib`, `03-give-back/hashdel/delete_ms`, `03-give-back/hashdel/rss_after_15s_mib`, `03-give-back/hashdel/rss_after_1_5s_mib`, `03-give-back/hashdel/rss_after_5s_mib`, `03-give-back/hashdel/rss_loaded_mib`, `03-give-back/hashdel/rss_start_mib`, `03-give-back/hashdel/used_after_mib`, `03-give-back/hashdel/used_loaded_mib`, `03-give-back/hdel/delete_ms`, `03-give-back/hdel/rss_after_15s_mib`, `03-give-back/hdel/rss_after_1_5s_mib`, `03-give-back/hdel/rss_after_5s_mib`, `03-give-back/hdel/rss_loaded_mib`, `03-give-back/hdel/rss_start_mib`, `03-give-back/hdel/used_after_mib`, `03-give-back/hdel/used_loaded_mib`, `04-long-commands/tokio/dbsize`, `04-long-commands/tokio/del_cmd_ms`, `04-long-commands/tokio/del_probes_stalled`, `04-long-commands/tokio/del_reply`, `04-long-commands/tokio/del_worst_ping_max_ms`, `04-long-commands/tokio/del_worst_ping_ms`, `04-long-commands/tokio/keys_cmd_ms`, `04-long-commands/tokio/keys_probes_stalled`, `04-long-commands/tokio/keys_reply`, `04-long-commands/tokio/keys_worst_ping_max_ms`, `04-long-commands/tokio/keys_worst_ping_ms`, `04-long-commands/tokio/scan_cmd_ms`, `04-long-commands/tokio/scan_probes_stalled`, `04-long-commands/tokio/scan_reply`, `04-long-commands/tokio/scan_worst_ping_max_ms`, `04-long-commands/tokio/scan_worst_ping_ms`, `04-long-commands/uring/dbsize`, `04-long-commands/uring/del_cmd_ms`, `04-long-commands/uring/del_least_worst_ping_ms`, `04-long-commands/uring/del_probes_stalled`, `04-long-commands/uring/del_reply`, `04-long-commands/uring/del_worst_ping_max_ms`, `04-long-commands/uring/del_worst_ping_ms`, `04-long-commands/uring/keys_cmd_ms`, `04-long-commands/uring/keys_least_worst_ping_ms`, `04-long-commands/uring/keys_probes_stalled`, `04-long-commands/uring/keys_reply`, `04-long-commands/uring/keys_worst_ping_max_ms`, `04-long-commands/uring/keys_worst_ping_ms`, `04-long-commands/uring/scan_cmd_ms`, `04-long-commands/uring/scan_least_worst_ping_ms`, `04-long-commands/uring/scan_probes_stalled`, `04-long-commands/uring/scan_reply`, `04-long-commands/uring/scan_worst_ping_max_ms`, `04-long-commands/uring/scan_worst_ping_ms`, `04-long-commands/uring1/dbsize`, `04-long-commands/uring1/del_cmd_ms`, `04-long-commands/uring1/del_get_over_10ms`, `04-long-commands/uring1/del_get_p999_ms`, `04-long-commands/uring1/del_get_worst_ms`, `04-long-commands/uring1/del_multi_cmd_ms`, `04-long-commands/uring1/del_multi_get_over_10ms`, `04-long-commands/uring1/del_multi_get_p999_ms`, `04-long-commands/uring1/del_multi_get_worst_ms`, `04-long-commands/uring1/del_multi_probes_stalled`, `04-long-commands/uring1/del_multi_reply`, `04-long-commands/uring1/del_multi_set_over_10ms`, `04-long-commands/uring1/del_multi_set_p999_ms`, `04-long-commands/uring1/del_multi_set_worst_ms`, `04-long-commands/uring1/del_multi_worst_ping_max_ms`, `04-long-commands/uring1/del_multi_worst_ping_ms`, `04-long-commands/uring1/del_probes_stalled`, `04-long-commands/uring1/del_reply`, `04-long-commands/uring1/del_set_over_10ms`, `04-long-commands/uring1/del_set_p999_ms`, `04-long-commands/uring1/del_set_worst_ms`, `04-long-commands/uring1/del_worst_ping_max_ms`, `04-long-commands/uring1/del_worst_ping_ms`, `04-long-commands/uring1/hgetall_cmd_ms`, `04-long-commands/uring1/hgetall_get_over_10ms`, `04-long-commands/uring1/hgetall_get_p999_ms`, `04-long-commands/uring1/hgetall_get_worst_ms`, `04-long-commands/uring1/hgetall_probes_stalled`, `04-long-commands/uring1/hgetall_reply`, `04-long-commands/uring1/hgetall_set_over_10ms`, `04-long-commands/uring1/hgetall_set_p999_ms`, `04-long-commands/uring1/hgetall_set_worst_ms`, `04-long-commands/uring1/hgetall_worst_ping_max_ms`, `04-long-commands/uring1/hgetall_worst_ping_ms`, `04-long-commands/uring1/keys_cmd_ms`, `04-long-commands/uring1/keys_get_over_10ms`, `04-long-commands/uring1/keys_get_p999_ms`, `04-long-commands/uring1/keys_get_worst_ms`, `04-long-commands/uring1/keys_probes_stalled`, `04-long-commands/uring1/keys_reply`, `04-long-commands/uring1/keys_set_over_10ms`, `04-long-commands/uring1/keys_set_p999_ms`, `04-long-commands/uring1/keys_set_worst_ms`, `04-long-commands/uring1/keys_worst_ping_max_ms`, `04-long-commands/uring1/keys_worst_ping_ms`, `04-long-commands/uring1/scan_cmd_ms`, `04-long-commands/uring1/scan_get_over_10ms`, `04-long-commands/uring1/scan_get_p999_ms`, `04-long-commands/uring1/scan_get_worst_ms`, `04-long-commands/uring1/scan_probes_stalled`, `04-long-commands/uring1/scan_reply`, `04-long-commands/uring1/scan_set_over_10ms`, `04-long-commands/uring1/scan_set_p999_ms`, `04-long-commands/uring1/scan_set_worst_ms`, `04-long-commands/uring1/scan_worst_ping_max_ms`, `04-long-commands/uring1/scan_worst_ping_ms`, `05-stream-memory/one1m/one_field_bytes_per_entry`, `05-stream-memory/one1m/one_field_load_s`, `05-stream-memory/one1m/one_field_rss_mib`, `05-stream-memory/one1m/one_field_used_mib`, `05-stream-memory/shapes/shared5_bytes_per_entry`, `05-stream-memory/shapes/shared5_load_s`, `05-stream-memory/shapes/unique5_bytes_per_entry`, `05-stream-memory/shapes/unique5_load_s`, `05-stream-memory/shapes/val200_bytes_per_entry`, `05-stream-memory/shapes/val200_load_s`, `05-stream-memory/shapes/xadd5_rps`, `05-stream-memory/shapes/xrange5_count10_rps`, `05-stream-memory/shapes/xrange_one_id_rps`, `06-stream-consumers/pel/pending_bytes_per_entry`, `06-stream-consumers/pel/xadd_other_stream_max_ms`, `06-stream-consumers/pel/xadd_other_stream_rps`, `06-stream-consumers/pel/xadd_polled_stream_max_ms`, `06-stream-consumers/pel/xadd_polled_stream_rps`, `06-stream-consumers/pel/xinfo_consumers_ms`, `06-stream-consumers/pel/xinfo_polls`, `06-stream-consumers/pel/xpending_c50_ms`, `06-stream-consumers/pel/xpending_summary_ms`, `06-stream-consumers/pel/xreadgroup_c50_history_ms`, `07-save-ping/tokio1/ping_during_save_max_ms`, `07-save-ping/tokio1/ping_during_save_ms`, `07-save-ping/tokio1/save_ms`, `08-ft-info/ftinfo/ft_info_polls_per_s`, `08-ft-info/ftinfo/ft_info_text_ms`, `08-ft-info/ftinfo/ft_info_vec_ms`, `08-ft-info/ftinfo/hset_vec_doc_rps`, `08-ft-info/ftinfo/populate_s`, `08-ft-info/ftinfo/set_rps_beside_ft_info`, `08-ft-info/ftinfo/vec_doc_bytes`, `09-vector-sets/bin_768_50k/bytes_per_vector`, `09-vector-sets/bin_768_50k/recall_at_10`, `09-vector-sets/bin_768_50k/vadd_per_s`, `09-vector-sets/bin_768_50k/vsim_qps`, `09-vector-sets/f32_768_10k/recall_at_10`, `09-vector-sets/f32_768_10k/vadd_per_s`, `09-vector-sets/f32_768_10k/vsim_p50_ms`, `09-vector-sets/f32_768_10k/vsim_qps`, `09-vector-sets/q8_768_10k/recall_at_10`, `09-vector-sets/q8_768_10k/vadd_per_s`, `09-vector-sets/q8_768_10k/vsim_p50_ms`, `09-vector-sets/q8_768_10k/vsim_qps`, `09-vector-sets/q8_768_50k/bytes_per_vector`, `09-vector-sets/q8_768_50k/recall_at_10`, `09-vector-sets/q8_768_50k/vadd_per_s`, `09-vector-sets/q8_768_50k/vsim_qps`, `10-redisvl/redisvl/checks_failed`, `10-redisvl/redisvl/checks_passed`, `10-redisvl/redisvl/lua_commands_sent`, `11-migrate-conns/migrate/keys_left_on_source`, `11-migrate-conns/migrate/keys_on_target`, `11-migrate-conns/migrate/migrate_ms`, `11-migrate-conns/migrate/target_connections`, `12-search-fanout/cluster3/peer_connections_max`, `12-search-fanout/cluster3/peer_kept_clients_max`, `12-search-fanout/cluster3/searches_per_s`, `12-search-fanout/cluster3/searches_wrong_count`, `13-cluster-reshard/reshard1000/cluster_check_failed`, `13-cluster-reshard/reshard1000/keys_after`, `13-cluster-reshard/reshard1000/keys_moved`, `13-cluster-reshard/reshard1000/load_s`, `13-cluster-reshard/reshard1000/reshard_s`, `14-sinter-big-small/default/1m_big_card`, `14-sinter-big-small/default/1m_sdiff_small_big_ms`, `14-sinter-big-small/default/1m_sdiff_small_big_reply`, `14-sinter-big-small/default/1m_sdiffstore_big_small_ms`, `14-sinter-big-small/default/1m_sdiffstore_big_small_reply`, `14-sinter-big-small/default/1m_sinter_big_small_ms`, `14-sinter-big-small/default/1m_sinter_big_small_reply`, `14-sinter-big-small/default/1m_sinter_small_big_ms`, `14-sinter-big-small/default/1m_sinter_small_big_reply`, `14-sinter-big-small/default/1m_sintercard_limit_ms`, `14-sinter-big-small/default/1m_sintercard_limit_reply`, `14-sinter-big-small/default/1m_sintercard_ms`, `14-sinter-big-small/default/1m_sintercard_reply`, `14-sinter-big-small/default/1m_sinterstore_ms`, `14-sinter-big-small/default/1m_sinterstore_reply`, `14-sinter-big-small/default/5m_big_card`, `14-sinter-big-small/default/5m_sdiff_small_big_ms`, `14-sinter-big-small/default/5m_sdiff_small_big_reply`, `14-sinter-big-small/default/5m_sdiffstore_big_small_ms`, `14-sinter-big-small/default/5m_sdiffstore_big_small_reply`, `14-sinter-big-small/default/5m_sinter_big_small_ms`, `14-sinter-big-small/default/5m_sinter_big_small_reply`, `14-sinter-big-small/default/5m_sinter_small_big_ms`, `14-sinter-big-small/default/5m_sinter_small_big_reply`, `14-sinter-big-small/default/5m_sintercard_limit_ms`, `14-sinter-big-small/default/5m_sintercard_limit_reply`, `14-sinter-big-small/default/5m_sintercard_ms`, `14-sinter-big-small/default/5m_sintercard_reply`, `14-sinter-big-small/default/5m_sinterstore_ms`, `14-sinter-big-small/default/5m_sinterstore_reply`, `14-sinter-big-small/n20m/20m_big_card`, `14-sinter-big-small/n20m/20m_sdiff_small_big_ms`, `14-sinter-big-small/n20m/20m_sdiff_small_big_reply`, `14-sinter-big-small/n20m/20m_sdiffstore_big_small_ms`, `14-sinter-big-small/n20m/20m_sdiffstore_big_small_reply`, `14-sinter-big-small/n20m/20m_sinter_big_small_ms`, `14-sinter-big-small/n20m/20m_sinter_big_small_reply`, `14-sinter-big-small/n20m/20m_sinter_small_big_ms`, `14-sinter-big-small/n20m/20m_sinter_small_big_reply`, `14-sinter-big-small/n20m/20m_sintercard_limit_ms`, `14-sinter-big-small/n20m/20m_sintercard_limit_reply`, `14-sinter-big-small/n20m/20m_sintercard_ms`, `14-sinter-big-small/n20m/20m_sintercard_reply`, `14-sinter-big-small/n20m/20m_sinterstore_ms`, `14-sinter-big-small/n20m/20m_sinterstore_reply`, `14-sinter-big-small/sunion/sunion_ms`, `14-sinter-big-small/sunion/sunion_reply`, `14-sinter-big-small/sunion/sunion_worst_sadd_ms`, `15-brpop-many-keys/c1000/blocked_after`, `15-brpop-many-keys/c1000/jobs_per_s`, `15-brpop-many-keys/c1000/lost`, `15-brpop-many-keys/c1000/ping_max_ms`, `15-brpop-many-keys/c1000/ping_p99_ms`, `15-brpop-many-keys/c1000x1/blocked_after`, `15-brpop-many-keys/c1000x1/jobs_per_s`, `15-brpop-many-keys/c1000x1/lost`, `15-brpop-many-keys/c1000x1/ping_max_ms`, `15-brpop-many-keys/c1000x1/ping_p99_ms`, `15-brpop-many-keys/c4000/blocked_after`, `15-brpop-many-keys/c4000/jobs_per_s`, `15-brpop-many-keys/c4000/lost`, `15-brpop-many-keys/c4000/ping_max_ms`, `15-brpop-many-keys/c4000/ping_p99_ms`, `16-random-sample/n100/bad_replies`, `16-random-sample/n100/hlen`, `16-random-sample/n100/hrandfield_10_us`, `16-random-sample/n100/hrandfield_10_wv_us`, `16-random-sample/n100/hrandfield_1_us`, `16-random-sample/n100/hrandfield_m10_us`, `16-random-sample/n100/hrandfield_m1_us`, `16-random-sample/n100/hrandfield_none_us`, `16-random-sample/n100/zcard`, `16-random-sample/n100/zrandmember_10_us`, `16-random-sample/n100/zrandmember_10_ws_us`, `16-random-sample/n100/zrandmember_1_us`, `16-random-sample/n100/zrandmember_m10_us`, `16-random-sample/n100/zrandmember_m1_us`, `16-random-sample/n100/zrandmember_none_us`, `16-random-sample/n10k/bad_replies`, `16-random-sample/n10k/hlen`, `16-random-sample/n10k/hrandfield_10_us`, `16-random-sample/n10k/hrandfield_10_wv_us`, `16-random-sample/n10k/hrandfield_1_us`, `16-random-sample/n10k/hrandfield_m10_us`, `16-random-sample/n10k/hrandfield_m1_us`, `16-random-sample/n10k/hrandfield_none_us`, `16-random-sample/n10k/zcard`, `16-random-sample/n10k/zrandmember_10_us`, `16-random-sample/n10k/zrandmember_10_ws_us`, `16-random-sample/n10k/zrandmember_1_us`, `16-random-sample/n10k/zrandmember_m10_us`, `16-random-sample/n10k/zrandmember_m1_us`, `16-random-sample/n10k/zrandmember_none_us`, `16-random-sample/n1m/bad_replies`, `16-random-sample/n1m/hlen`, `16-random-sample/n1m/hrandfield_10_us`, `16-random-sample/n1m/hrandfield_10_wv_us`, `16-random-sample/n1m/hrandfield_1_us`, `16-random-sample/n1m/hrandfield_m10_us`, `16-random-sample/n1m/hrandfield_m1_us`, `16-random-sample/n1m/hrandfield_none_us`, `16-random-sample/n1m/zcard`, `16-random-sample/n1m/zrandmember_10_us`, `16-random-sample/n1m/zrandmember_10_ws_us`, `16-random-sample/n1m/zrandmember_1_us`, `16-random-sample/n1m/zrandmember_m10_us`, `16-random-sample/n1m/zrandmember_m1_us`, `16-random-sample/n1m/zrandmember_none_us`, `17-set-memory/ints/bytes_per_member_10`, `17-set-memory/ints/bytes_per_member_100`, `17-set-memory/ints/bytes_per_member_1000`, `17-set-memory/ints/bytes_per_member_100000`, `17-set-memory/ints/bytes_per_member_1000000`, `17-set-memory/ints/bytes_per_member_3000000`, `17-set-memory/ints/bytes_per_member_3211264`, `17-set-memory/ints/bytes_per_member_3211265`, `17-set-memory/ints/encoding_10`, `17-set-memory/ints/encoding_100`, `17-set-memory/ints/encoding_1000`, `17-set-memory/ints/encoding_100000`, `17-set-memory/ints/encoding_1000000`, `17-set-memory/ints/encoding_3000000`, `17-set-memory/ints/encoding_3211264`, `17-set-memory/ints/encoding_3211265`, `17-set-memory/ints/load_1000000_s`, `17-set-memory/ints/load_100000_s`, `17-set-memory/ints/load_1000_s`, `17-set-memory/ints/load_100_s`, `17-set-memory/ints/load_10_s`, `17-set-memory/ints/load_3000000_s`, `17-set-memory/ints/load_3211264_s`, `17-set-memory/ints/load_3211265_s`, `17-set-memory/strings/bytes_per_member_10`, `17-set-memory/strings/bytes_per_member_100`, `17-set-memory/strings/bytes_per_member_1000`, `17-set-memory/strings/bytes_per_member_100000`, `17-set-memory/strings/bytes_per_member_1000000`, `17-set-memory/strings/bytes_per_member_3000000`, `17-set-memory/strings/bytes_per_member_3211264`, `17-set-memory/strings/bytes_per_member_3211265`, `17-set-memory/strings/encoding_10`, `17-set-memory/strings/encoding_100`, `17-set-memory/strings/encoding_1000`, `17-set-memory/strings/encoding_100000`, `17-set-memory/strings/encoding_1000000`, `17-set-memory/strings/encoding_3000000`, `17-set-memory/strings/encoding_3211264`, `17-set-memory/strings/encoding_3211265`, `17-set-memory/strings/load_1000000_s`, `17-set-memory/strings/load_100000_s`, `17-set-memory/strings/load_1000_s`, `17-set-memory/strings/load_100_s`, `17-set-memory/strings/load_10_s`, `17-set-memory/strings/load_3000000_s`, `17-set-memory/strings/load_3211264_s`, `17-set-memory/strings/load_3211265_s`, `18-mastodon-feed-fanout/default/bytes_per_member`, `18-mastodon-feed-fanout/default/feeds`, `18-mastodon-feed-fanout/default/ops_c200`, `18-mastodon-feed-fanout/default/ops_c500`, `18-mastodon-feed-fanout/default/ops_paced`, `18-mastodon-feed-fanout/default/p99_ms_c200`, `18-mastodon-feed-fanout/default/p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_c200`, `18-mastodon-feed-fanout/default/read_p50_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_paced`, `18-mastodon-feed-fanout/default/read_p99_ms_c200`, `18-mastodon-feed-fanout/default/read_p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p99_ms_paced`, `18-mastodon-feed-fanout/default/used_memory_mib`, `19-hash-memory/plain/bytes_per_field_10`, `19-hash-memory/plain/bytes_per_field_100`, `19-hash-memory/plain/bytes_per_field_1000`, `19-hash-memory/plain/bytes_per_field_100000`, `19-hash-memory/plain/bytes_per_field_3000000`, `19-hash-memory/plain/bytes_per_field_3211264`, `19-hash-memory/plain/bytes_per_field_3211265`, `19-hash-memory/plain/encoding_10`, `19-hash-memory/plain/encoding_100`, `19-hash-memory/plain/encoding_1000`, `19-hash-memory/plain/encoding_100000`, `19-hash-memory/plain/encoding_3000000`, `19-hash-memory/plain/encoding_3211264`, `19-hash-memory/plain/encoding_3211265`, `19-hash-memory/plain/load_100000_s`, `19-hash-memory/plain/load_1000_s`, `19-hash-memory/plain/load_100_s`, `19-hash-memory/plain/load_10_s`, `19-hash-memory/plain/load_3000000_s`, `19-hash-memory/plain/load_3211264_s`, `19-hash-memory/plain/load_3211265_s`, `19-hash-memory/small-table/encoding_small_table`, `19-hash-memory/small-table/load_small_table_s`, `19-hash-memory/small-table/memory_usage_small_table`, `19-hash-memory/small-table/rss_per_key_small_table`, `19-hash-memory/small-table/used_per_key_small_table`, `19-hash-memory/ttl/bytes_per_field_10`, `19-hash-memory/ttl/bytes_per_field_100`, `19-hash-memory/ttl/bytes_per_field_1000`, `19-hash-memory/ttl/bytes_per_field_100000`, `19-hash-memory/ttl/bytes_per_field_3000000`, `19-hash-memory/ttl/bytes_per_field_3211264`, `19-hash-memory/ttl/bytes_per_field_3211265`, `19-hash-memory/ttl/encoding_10`, `19-hash-memory/ttl/encoding_100`, `19-hash-memory/ttl/encoding_1000`, `19-hash-memory/ttl/encoding_100000`, `19-hash-memory/ttl/encoding_3000000`, `19-hash-memory/ttl/encoding_3211264`, `19-hash-memory/ttl/encoding_3211265`, `19-hash-memory/ttl/load_100000_s`, `19-hash-memory/ttl/load_1000_s`, `19-hash-memory/ttl/load_100_s`, `19-hash-memory/ttl/load_10_s`, `19-hash-memory/ttl/load_3000000_s`, `19-hash-memory/ttl/load_3211264_s`, `19-hash-memory/ttl/load_3211265_s`, `20-envoy-ratelimit/default/keys_without_ttl`, `20-envoy-ratelimit/default/ops_c200`, `20-envoy-ratelimit/default/ops_c500`, `20-envoy-ratelimit/default/p99_ms_c200`, `20-envoy-ratelimit/default/p99_ms_c500`, `21-list-memory/packed/bytes_per_element_10`, `21-list-memory/packed/bytes_per_element_100`, `21-list-memory/packed/bytes_per_element_1000`, `21-list-memory/packed/bytes_per_element_100000`, `21-list-memory/packed/encoding_10`, `21-list-memory/packed/encoding_100`, `21-list-memory/packed/encoding_1000`, `21-list-memory/packed/encoding_100000`, `21-list-memory/packed/load_100000_s`, `21-list-memory/packed/load_1000_s`, `21-list-memory/packed/load_100_s`, `21-list-memory/packed/load_10_s`, `21-list-memory/plain/bytes_per_element_10`, `21-list-memory/plain/bytes_per_element_100`, `21-list-memory/plain/bytes_per_element_1000`, `21-list-memory/plain/bytes_per_element_100000`, `21-list-memory/plain/encoding_10`, `21-list-memory/plain/encoding_100`, `21-list-memory/plain/encoding_1000`, `21-list-memory/plain/encoding_100000`, `21-list-memory/plain/load_100000_s`, `21-list-memory/plain/load_1000_s`, `21-list-memory/plain/load_100_s`, `21-list-memory/plain/load_10_s`, `21-list-memory/queue/bullmq_200000_bytes_per_element`, `21-list-memory/queue/memory_usage_bullmq_200000`, `21-list-memory/queue/memory_usage_rotated_200000`, `21-list-memory/queue/memory_usage_sawtooth_low_1000000`, `21-list-memory/queue/rotated_200000_bytes_per_element`, `21-list-memory/queue/sawtooth_low_1000000_bytes_per_element`, `21-list-memory/short/bytes_per_element_10`, `21-list-memory/short/bytes_per_element_100`, `21-list-memory/short/bytes_per_element_1000`, `21-list-memory/short/bytes_per_element_100000`, `21-list-memory/short/encoding_10`, `21-list-memory/short/encoding_100`, `21-list-memory/short/encoding_1000`, `21-list-memory/short/encoding_100000`, `21-list-memory/short/load_100000_s`, `21-list-memory/short/load_1000_s`, `21-list-memory/short/load_100_s`, `21-list-memory/short/load_10_s`, `22-scan-large-count/t4/dbsize`, `22-scan-large-count/t4/ping_max_ms`, `22-scan-large-count/t4/ping_p99_ms`, `22-scan-large-count/t4/scan_call_us`, `22-scan-large-count/t4/scan_calls`, `22-scan-large-count/t4/scan_returned`, `22-scan-large-count/t4/scan_server_us`, `23-pubsub-pattern-fanout/channel/delivered_per_s`, `23-pubsub-pattern-fanout/channel/delivery_p99_ms`, `23-pubsub-pattern-fanout/channel/lost`, `23-pubsub-pattern-fanout/channel/published_per_s`, `23-pubsub-pattern-fanout/pattern/delivered_per_s`, `23-pubsub-pattern-fanout/pattern/delivery_p99_ms`, `23-pubsub-pattern-fanout/pattern/lost`, `23-pubsub-pattern-fanout/pattern/published_per_s`, `24-snapshot-size/coll-default/keys`, `24-snapshot-size/coll-default/load_ms`, `24-snapshot-size/coll-default/save_ms`, `24-snapshot-size/coll-default/snapshot_mb`, `24-snapshot-size/coll-yes/keys`, `24-snapshot-size/coll-yes/load_ms`, `24-snapshot-size/coll-yes/save_ms`, `24-snapshot-size/coll-yes/snapshot_mb`, `24-snapshot-size/issue-default/keys`, `24-snapshot-size/issue-default/load_ms`, `24-snapshot-size/issue-default/save_ms`, `24-snapshot-size/issue-default/snapshot_mb`, `24-snapshot-size/issue-yes/keys`, `24-snapshot-size/issue-yes/load_ms`, `24-snapshot-size/issue-yes/save_ms`, `24-snapshot-size/issue-yes/snapshot_mb`, `25-centrifuge-scripts-publish/publish/publish_8x16_per_s`, `25-centrifuge-scripts-publish/publish/publish_p16_per_s`, `25-centrifuge-scripts-publish/scripts/add_calls_per_s`, `25-centrifuge-scripts-publish/scripts/history_calls_per_s`, `26-vector-sets-ann/cohere768_100k/bytes_per_vector`, `26-vector-sets-ann/cohere768_100k/ef`, `26-vector-sets-ann/cohere768_100k/recall_at_10`, `26-vector-sets-ann/cohere768_100k/rss_per_vector`, `26-vector-sets-ann/cohere768_100k/vadd_per_s`, `26-vector-sets-ann/cohere768_100k/vsim_p99_ms_c1`, `26-vector-sets-ann/cohere768_100k/vsim_p99_ms_c100`, `26-vector-sets-ann/cohere768_100k/vsim_p99_ms_c16`, `26-vector-sets-ann/cohere768_100k/vsim_qps_c1`, `26-vector-sets-ann/cohere768_100k/vsim_qps_c100`, `26-vector-sets-ann/cohere768_100k/vsim_qps_c16`, `26-vector-sets-ann/glove100_100k/bytes_per_vector`, `26-vector-sets-ann/glove100_100k/ef`, `26-vector-sets-ann/glove100_100k/recall_at_10`, `26-vector-sets-ann/glove100_100k/rss_per_vector`, `26-vector-sets-ann/glove100_100k/vadd_per_s`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c1`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c100`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c16`, `26-vector-sets-ann/glove100_100k/vsim_qps_c1`, `26-vector-sets-ann/glove100_100k/vsim_qps_c100`, `26-vector-sets-ann/glove100_100k/vsim_qps_c16`, `27-ratelimit-restarted/t2/checks_per_s_bg0k`, `27-ratelimit-restarted/t2/checks_per_s_bg100k`, `27-ratelimit-restarted/t2/checks_per_s_bg50k`, `27-ratelimit-restarted/t2/p99_ms_bg0k`, `27-ratelimit-restarted/t2/p99_ms_bg100k`, `27-ratelimit-restarted/t2/p99_ms_bg50k`, `27-ratelimit-restarted/t2/set_p100_per_s`, `27-ratelimit-restarted/t2/set_p16_per_s`, `28-ft-hnsw/beside/getset_ops_beside_build`, `28-ft-hnsw/beside/getset_p99_ms_beside_build`, `28-ft-hnsw/beside/ingest_docs_per_s_beside`, `28-ft-hnsw/beside/knn_p50_ms_beside_ingest`, `28-ft-hnsw/pipeline-n3/acked_docs_per_s`, `28-ft-hnsw/pipeline-n3/build_docs_per_s`, `28-ft-hnsw/pipeline-n3/knn_p99_ms_ef100`, `28-ft-hnsw/pipeline-n3/knn_qps_ef100`, `28-ft-hnsw/pipeline-n3/knn_recall_at_10`, `28-ft-hnsw/pipeline-n3/rss_per_doc`, `28-ft-hnsw/pipeline/acked_docs_per_s`, `28-ft-hnsw/pipeline/build_docs_per_s`, `28-ft-hnsw/pipeline/knn_p99_ms_ef100`, `28-ft-hnsw/pipeline/knn_qps_ef100`, `28-ft-hnsw/pipeline/knn_recall_at_10`, `28-ft-hnsw/pipeline/rss_per_doc`, `30-script-call-cost/scripts/lock_calls_per_s`, `30-script-call-cost/scripts/lock_cpu_us_per_call`, `30-script-call-cost/scripts/lock_tag_calls_per_s`, `30-script-call-cost/scripts/lock_tag_cpu_us_per_call`, `30-script-call-cost/scripts/return1_calls_per_s`, `30-script-call-cost/scripts/return1_cpu_us_per_call`, `30-script-call-cost/scripts/return1_tag_calls_per_s`, `30-script-call-cost/scripts/return1_tag_cpu_us_per_call`, `30-script-call-cost/scripts/tyk_calls_per_s`, `30-script-call-cost/scripts/tyk_cpu_us_per_call`, `30-script-call-cost/scripts/tyk_tag_calls_per_s`, `30-script-call-cost/scripts/tyk_tag_cpu_us_per_call`, `31-zset-memory/float/bytes_per_member_10`, `31-zset-memory/float/bytes_per_member_100`, `31-zset-memory/float/bytes_per_member_1000`, `31-zset-memory/float/bytes_per_member_100000`, `31-zset-memory/float/bytes_per_member_128`, `31-zset-memory/float/bytes_per_member_129`, `31-zset-memory/float/bytes_per_member_3000000`, `31-zset-memory/float/encoding_10`, `31-zset-memory/float/encoding_100`, `31-zset-memory/float/encoding_1000`, `31-zset-memory/float/encoding_100000`, `31-zset-memory/float/encoding_128`, `31-zset-memory/float/encoding_129`, `31-zset-memory/float/encoding_3000000`, `31-zset-memory/float/load_100000_s`, `31-zset-memory/float/load_1000_s`, `31-zset-memory/float/load_100_s`, `31-zset-memory/float/load_10_s`, `31-zset-memory/float/load_128_s`, `31-zset-memory/float/load_129_s`, `31-zset-memory/float/load_3000000_s`, `31-zset-memory/int/bytes_per_member_10`, `31-zset-memory/int/bytes_per_member_100`, `31-zset-memory/int/bytes_per_member_1000`, `31-zset-memory/int/bytes_per_member_100000`, `31-zset-memory/int/bytes_per_member_128`, `31-zset-memory/int/bytes_per_member_129`, `31-zset-memory/int/bytes_per_member_3000000`, `31-zset-memory/int/encoding_10`, `31-zset-memory/int/encoding_100`, `31-zset-memory/int/encoding_1000`, `31-zset-memory/int/encoding_100000`, `31-zset-memory/int/encoding_128`, `31-zset-memory/int/encoding_129`, `31-zset-memory/int/encoding_3000000`, `31-zset-memory/int/load_100000_s`, `31-zset-memory/int/load_1000_s`, `31-zset-memory/int/load_100_s`, `31-zset-memory/int/load_10_s`, `31-zset-memory/int/load_128_s`, `31-zset-memory/int/load_129_s`, `31-zset-memory/int/load_3000000_s`, `32-default-threads/shared/default_threads`, `32-default-threads/shared/get_c50_rps_best`, `32-default-threads/shared/get_c50_rps_best_threads`, `32-default-threads/shared/get_c50_rps_default`, `32-default-threads/shared/get_c50_rps_default_vs_best`, `32-default-threads/shared/pubsub_lost`, `32-default-threads/shared/pubsub_per_s_best`, `32-default-threads/shared/pubsub_per_s_best_threads`, `32-default-threads/shared/pubsub_per_s_default`, `32-default-threads/shared/pubsub_per_s_default_vs_best`, `32-default-threads/shared/set_p16_rps_best`, `32-default-threads/shared/set_p16_rps_best_threads`, `32-default-threads/shared/set_p16_rps_default`, `32-default-threads/shared/set_p16_rps_default_vs_best`, `32-default-threads/shared/xadd5_rps_best`, `32-default-threads/shared/xadd5_rps_best_threads`, `32-default-threads/shared/xadd5_rps_default`, `32-default-threads/shared/xadd5_rps_default_vs_best`, `33-ft-aggregate-groupby/docs2m/avg_groups`, `33-ft-aggregate-groupby/docs2m/avg_ms`, `33-ft-aggregate-groupby/docs2m/bytes_per_doc`, `33-ft-aggregate-groupby/docs2m/count_groups`, `33-ft-aggregate-groupby/docs2m/count_ms`, `33-ft-aggregate-groupby/docs2m/filtered_groups`, `33-ft-aggregate-groupby/docs2m/filtered_ms`, `33-ft-aggregate-groupby/docs2m/load_s`, `33-ft-aggregate-groupby/docs2m/postings_ids_mib`, `33-ft-aggregate-groupby/docs2m/postings_numeric_mib`, `33-ft-aggregate-groupby/docs2m/postings_tag_mib`, `33-ft-aggregate-groupby/docs2m/rss_loaded_mib`, `33-ft-aggregate-groupby/docs2m/rss_peak_load_mib`, `33-ft-aggregate-groupby/docs2m/rss_peak_mib`, `33-ft-aggregate-groupby/docs2m/text_docs_mib`, `33-ft-aggregate-groupby/docs2m/text_postings_mib`, `33-ft-aggregate-groupby/docs2m/text_terms_mib`, `33-ft-aggregate-groupby/docs2m/used_memory_mib`, `34-kong-ratelimit/default/eval_plain_keys_without_ttl`, `34-kong-ratelimit/default/eval_plain_ops_c200`, `34-kong-ratelimit/default/eval_plain_ops_c500`, `34-kong-ratelimit/default/eval_plain_p99_ms_c200`, `34-kong-ratelimit/default/eval_plain_p99_ms_c500`, `34-kong-ratelimit/default/eval_tag_keys_without_ttl`, `34-kong-ratelimit/default/eval_tag_ops_c200`, `34-kong-ratelimit/default/eval_tag_ops_c500`, `34-kong-ratelimit/default/eval_tag_p99_ms_c200`, `34-kong-ratelimit/default/eval_tag_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_plain_ops_c200`, `34-kong-ratelimit/default/evalsha_plain_ops_c500`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_tag_ops_c200`, `34-kong-ratelimit/default/evalsha_tag_ops_c500`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c500`, `34-kong-ratelimit/serial/eval_plain_keys_without_ttl`, `34-kong-ratelimit/serial/eval_plain_ops_c200`, `34-kong-ratelimit/serial/eval_plain_ops_c500`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c200`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c500`, `34-kong-ratelimit/serial/eval_tag_keys_without_ttl`, `34-kong-ratelimit/serial/eval_tag_ops_c200`, `34-kong-ratelimit/serial/eval_tag_ops_c500`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c200`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_plain_ops_c200`, `34-kong-ratelimit/serial/evalsha_plain_ops_c500`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_tag_ops_c200`, `34-kong-ratelimit/serial/evalsha_tag_ops_c500`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c500`, `35-tokio-pipelined-reads/tokio/set_1k_p16_per_s`, `35-tokio-pipelined-reads/tokio/set_4k_p32_per_s`, `35-tokio-pipelined-reads/tokio/small_rcvbuf_pipeline_ok`, `35-tokio-pipelined-reads/tokio/small_rcvbuf_pipeline_s`, `36-litellm-ratelimit/default/keys_without_ttl`, `36-litellm-ratelimit/default/parallel_key_team_ops_c200`, `36-litellm-ratelimit/default/parallel_key_team_ops_c500`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/request_mix_ops_c200`, `36-litellm-ratelimit/default/request_mix_ops_c500`, `36-litellm-ratelimit/default/request_mix_p99_ms_c200`, `36-litellm-ratelimit/default/request_mix_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_ops_c200`, `36-litellm-ratelimit/default/rpm_key_ops_c500`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_team_ops_c200`, `36-litellm-ratelimit/default/rpm_key_team_ops_c500`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/tpm_key_team_ops_c200`, `36-litellm-ratelimit/default/tpm_key_team_ops_c500`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c500`, `37-zrandmember-by-count/n100k/bad_replies`, `37-zrandmember-by-count/n100k/c1000_srv_us`, `37-zrandmember-by-count/n100k/c1000_us`, `37-zrandmember-by-count/n100k/c1000_ws_srv_us`, `37-zrandmember-by-count/n100k/c1000_ws_us`, `37-zrandmember-by-count/n100k/c10_srv_us`, `37-zrandmember-by-count/n100k/c10_us`, `37-zrandmember-by-count/n100k/c10_ws_srv_us`, `37-zrandmember-by-count/n100k/c10_ws_us`, `37-zrandmember-by-count/n100k/c1_srv_us`, `37-zrandmember-by-count/n100k/c1_us`, `37-zrandmember-by-count/n100k/c1_ws_srv_us`, `37-zrandmember-by-count/n100k/c1_ws_us`, `37-zrandmember-by-count/n100k/m1000_srv_us`, `37-zrandmember-by-count/n100k/m1000_us`, `37-zrandmember-by-count/n100k/m1000_ws_srv_us`, `37-zrandmember-by-count/n100k/m1000_ws_us`, `37-zrandmember-by-count/n100k/m10_srv_us`, `37-zrandmember-by-count/n100k/m10_us`, `37-zrandmember-by-count/n100k/m10_ws_srv_us`, `37-zrandmember-by-count/n100k/m10_ws_us`, `37-zrandmember-by-count/n100k/none_srv_us`, `37-zrandmember-by-count/n100k/none_us`, `37-zrandmember-by-count/n100k/zcard`, `37-zrandmember-by-count/n1k/bad_replies`, `37-zrandmember-by-count/n1k/c1000_srv_us`, `37-zrandmember-by-count/n1k/c1000_us`, `37-zrandmember-by-count/n1k/c1000_ws_srv_us`, `37-zrandmember-by-count/n1k/c1000_ws_us`, `37-zrandmember-by-count/n1k/c10_srv_us`, `37-zrandmember-by-count/n1k/c10_us`, `37-zrandmember-by-count/n1k/c10_ws_srv_us`, `37-zrandmember-by-count/n1k/c10_ws_us`, `37-zrandmember-by-count/n1k/c1_srv_us`, `37-zrandmember-by-count/n1k/c1_us`, `37-zrandmember-by-count/n1k/c1_ws_srv_us`, `37-zrandmember-by-count/n1k/c1_ws_us`, `37-zrandmember-by-count/n1k/m1000_srv_us`, `37-zrandmember-by-count/n1k/m1000_us`, `37-zrandmember-by-count/n1k/m1000_ws_srv_us`, `37-zrandmember-by-count/n1k/m1000_ws_us`, `37-zrandmember-by-count/n1k/m10_srv_us`, `37-zrandmember-by-count/n1k/m10_us`, `37-zrandmember-by-count/n1k/m10_ws_srv_us`, `37-zrandmember-by-count/n1k/m10_ws_us`, `37-zrandmember-by-count/n1k/none_srv_us`, `37-zrandmember-by-count/n1k/none_us`, `37-zrandmember-by-count/n1k/zcard`, `37-zrandmember-by-count/n1m/bad_replies`, `37-zrandmember-by-count/n1m/c1000_srv_us`, `37-zrandmember-by-count/n1m/c1000_us`, `37-zrandmember-by-count/n1m/c1000_ws_srv_us`, `37-zrandmember-by-count/n1m/c1000_ws_us`, `37-zrandmember-by-count/n1m/c10_srv_us`, `37-zrandmember-by-count/n1m/c10_us`, `37-zrandmember-by-count/n1m/c10_ws_srv_us`, `37-zrandmember-by-count/n1m/c10_ws_us`, `37-zrandmember-by-count/n1m/c1_srv_us`, `37-zrandmember-by-count/n1m/c1_us`, `37-zrandmember-by-count/n1m/c1_ws_srv_us`, `37-zrandmember-by-count/n1m/c1_ws_us`, `37-zrandmember-by-count/n1m/m1000_srv_us`, `37-zrandmember-by-count/n1m/m1000_us`, `37-zrandmember-by-count/n1m/m1000_ws_srv_us`, `37-zrandmember-by-count/n1m/m1000_ws_us`, `37-zrandmember-by-count/n1m/m10_srv_us`, `37-zrandmember-by-count/n1m/m10_us`, `37-zrandmember-by-count/n1m/m10_ws_srv_us`, `37-zrandmember-by-count/n1m/m10_ws_us`, `37-zrandmember-by-count/n1m/none_srv_us`, `37-zrandmember-by-count/n1m/none_us`, `37-zrandmember-by-count/n1m/zcard`, `38-centrifuge-history/default/list_add_many_per_s`, `38-centrifuge-history/default/list_add_one_per_s`, `38-centrifuge-history/default/list_read_many_per_s`, `38-centrifuge-history/default/list_read_one_per_s`, `38-centrifuge-history/default/stream_add_many_per_s`, `38-centrifuge-history/default/stream_add_one_per_s`, `38-centrifuge-history/default/xrange_many_per_s`, `38-centrifuge-history/default/xrange_one_per_s`, `38-centrifuge-history/default/xrevrange_many_per_s`, `38-centrifuge-history/default/xrevrange_one_per_s`, `38-centrifuge-history/threads4/list_add_many_per_s`, `38-centrifuge-history/threads4/list_add_one_per_s`, `38-centrifuge-history/threads4/list_read_many_per_s`, `38-centrifuge-history/threads4/list_read_one_per_s`, `38-centrifuge-history/threads4/stream_add_many_per_s`, `38-centrifuge-history/threads4/stream_add_one_per_s`, `38-centrifuge-history/threads4/xrange_many_per_s`, `38-centrifuge-history/threads4/xrange_one_per_s`, `38-centrifuge-history/threads4/xrevrange_many_per_s`, `38-centrifuge-history/threads4/xrevrange_one_per_s`, `39-bgsave-strings/mixed/bgsave_ok`, `39-bgsave-strings/mixed/bgsave_s`, `39-bgsave-strings/mixed/fits_1_5gib`, `39-bgsave-strings/mixed/idle_mib`, `39-bgsave-strings/mixed/peak_mib`, `39-bgsave-strings/mixed/peak_x_idle`, `39-bgsave-strings/mixed/writes`, `39-bgsave-strings/small64/bgsave_ok`, `39-bgsave-strings/small64/bgsave_s`, `39-bgsave-strings/small64/fits_1_5gib`, `39-bgsave-strings/small64/idle_mib`, `39-bgsave-strings/small64/peak_mib`, `39-bgsave-strings/small64/peak_x_idle`, `39-bgsave-strings/small64/writes`, `40-wp-object-cache/d2048/bytes_per_key`, `40-wp-object-cache/d2048/get_p50_ms`, `40-wp-object-cache/d2048/get_p99_ms`, `40-wp-object-cache/d2048/get_rps`, `40-wp-object-cache/d2048/keys`, `40-wp-object-cache/d2048/rss_mib`, `40-wp-object-cache/d2048/set_p50_ms`, `40-wp-object-cache/d2048/set_p99_ms`, `40-wp-object-cache/d2048/set_rps`, `40-wp-object-cache/d2048/used_memory_mib`, `40-wp-object-cache/d512/bytes_per_key`, `40-wp-object-cache/d512/get_p50_ms`, `40-wp-object-cache/d512/get_p99_ms`, `40-wp-object-cache/d512/get_rps`, `40-wp-object-cache/d512/keys`, `40-wp-object-cache/d512/rss_mib`, `40-wp-object-cache/d512/set_p50_ms`, `40-wp-object-cache/d512/set_p99_ms`, `40-wp-object-cache/d512/set_rps`, `40-wp-object-cache/d512/used_memory_mib`, `41-ft-hnsw-vs-redis/d384/build_docs_per_s`, `41-ft-hnsw-vs-redis/d384/narrow_default_qps`, `41-ft-hnsw-vs-redis/d384/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_default_qps`, `41-ft-hnsw-vs-redis/d384/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef100_qps`, `41-ft-hnsw-vs-redis/d384/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef200_qps`, `41-ft-hnsw-vs-redis/d384/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef50_qps`, `41-ft-hnsw-vs-redis/d384/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d384/peak_rss_mib`, `41-ft-hnsw-vs-redis/d384/wide_default_qps`, `41-ft-hnsw-vs-redis/d384/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/build_docs_per_s`, `41-ft-hnsw-vs-redis/d64/knn_max_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/knn_p99_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/narrow_default_qps`, `41-ft-hnsw-vs-redis/d64/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_default_qps`, `41-ft-hnsw-vs-redis/d64/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef100_qps`, `41-ft-hnsw-vs-redis/d64/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef200_qps`, `41-ft-hnsw-vs-redis/d64/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef50_qps`, `41-ft-hnsw-vs-redis/d64/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/peak_rss_mib`, `41-ft-hnsw-vs-redis/d64/wide_default_qps`, `41-ft-hnsw-vs-redis/d64/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef50_recall_at_10`, `45-json-embedding-memory/flat/bytes_per_doc`, `45-json-embedding-memory/flat/get_same`, `45-json-embedding-memory/flat/json_debug_memory_embedding`, `45-json-embedding-memory/flat/knn_hits`, `45-json-embedding-memory/flat/load_s`, `45-json-embedding-memory/flat/memory_usage_per_doc`, `45-json-embedding-memory/flat/peak_per_doc`, `45-json-embedding-memory/flat/rss_per_doc`, `45-json-embedding-memory/hnsw/bytes_per_doc`, `45-json-embedding-memory/hnsw/get_same`, `45-json-embedding-memory/hnsw/json_debug_memory_embedding`, `45-json-embedding-memory/hnsw/knn_hits`, `45-json-embedding-memory/hnsw/load_s`, `45-json-embedding-memory/hnsw/memory_usage_per_doc`, `45-json-embedding-memory/hnsw/peak_per_doc`, `45-json-embedding-memory/hnsw/rss_per_doc`, `45-json-embedding-memory/plain/bytes_per_doc`, `45-json-embedding-memory/plain/get_same`, `45-json-embedding-memory/plain/json_debug_memory_embedding`, `45-json-embedding-memory/plain/load_s`, `45-json-embedding-memory/plain/memory_usage_per_doc`, `45-json-embedding-memory/plain/number_forms_kept`, `45-json-embedding-memory/plain/peak_per_doc`, `45-json-embedding-memory/plain/rss_per_doc`, `47-bgsave-collections/hash/bgsave_ok`, `47-bgsave-collections/hash/bgsave_s`, `47-bgsave-collections/hash/cgroup_growth_mib`, `47-bgsave-collections/hash/dirty_peak_mib`, `47-bgsave-collections/hash/dump_mib`, `47-bgsave-collections/hash/growth_mib`, `47-bgsave-collections/hash/idle_mib`, `47-bgsave-collections/hash/peak_mib`, `47-bgsave-collections/hash/peak_x_idle`, `47-bgsave-collections/hash/worst_write_ms`, `47-bgsave-collections/hash/writes`, `47-bgsave-collections/zset/bgsave_ok`, `47-bgsave-collections/zset/bgsave_s`, `47-bgsave-collections/zset/cgroup_growth_mib`, `47-bgsave-collections/zset/dirty_peak_mib`, `47-bgsave-collections/zset/dump_mib`, `47-bgsave-collections/zset/growth_mib`, `47-bgsave-collections/zset/idle_mib`, `47-bgsave-collections/zset/peak_mib`, `47-bgsave-collections/zset/peak_x_idle`, `47-bgsave-collections/zset/worst_write_ms`, `47-bgsave-collections/zset/writes`, `48-zset-rank-range/n100k/bad_replies`, `48-zset-rank-range/n100k/zadd_new_srv_us`, `48-zset-rank-range/n100k/zcard`, `48-zset-rank-range/n100k/zcard_after`, `48-zset-rank-range/n100k/zcount_srv_us`, `48-zset-rank-range/n100k/zcount_us`, `48-zset-rank-range/n100k/zincrby_move_srv_us`, `48-zset-rank-range/n100k/zrange_deep_srv_us`, `48-zset-rank-range/n100k/zrange_deep_us`, `48-zset-rank-range/n100k/zrangebyscore_10_srv_us`, `48-zset-rank-range/n100k/zrangebyscore_10_us`, `48-zset-rank-range/n100k/zrangebyscore_off_srv_us`, `48-zset-rank-range/n100k/zrangebyscore_off_us`, `48-zset-rank-range/n100k/zrank_srv_us`, `48-zset-rank-range/n100k/zrank_us`, `48-zset-rank-range/n100k/zrem_srv_us`, `48-zset-rank-range/n100k/zrevrank_srv_us`, `48-zset-rank-range/n100k/zrevrank_us`, `48-zset-rank-range/n1k/bad_replies`, `48-zset-rank-range/n1k/zadd_new_srv_us`, `48-zset-rank-range/n1k/zcard`, `48-zset-rank-range/n1k/zcard_after`, `48-zset-rank-range/n1k/zcount_srv_us`, `48-zset-rank-range/n1k/zcount_us`, `48-zset-rank-range/n1k/zincrby_move_srv_us`, `48-zset-rank-range/n1k/zrange_deep_srv_us`, `48-zset-rank-range/n1k/zrange_deep_us`, `48-zset-rank-range/n1k/zrangebyscore_10_srv_us`, `48-zset-rank-range/n1k/zrangebyscore_10_us`, `48-zset-rank-range/n1k/zrangebyscore_off_srv_us`, `48-zset-rank-range/n1k/zrangebyscore_off_us`, `48-zset-rank-range/n1k/zrank_srv_us`, `48-zset-rank-range/n1k/zrank_us`, `48-zset-rank-range/n1k/zrem_srv_us`, `48-zset-rank-range/n1k/zrevrank_srv_us`, `48-zset-rank-range/n1k/zrevrank_us`, `48-zset-rank-range/n1m/bad_replies`, `48-zset-rank-range/n1m/zadd_new_srv_us`, `48-zset-rank-range/n1m/zcard`, `48-zset-rank-range/n1m/zcard_after`, `48-zset-rank-range/n1m/zcount_srv_us`, `48-zset-rank-range/n1m/zcount_us`, `48-zset-rank-range/n1m/zincrby_move_srv_us`, `48-zset-rank-range/n1m/zrange_deep_srv_us`, `48-zset-rank-range/n1m/zrange_deep_us`, `48-zset-rank-range/n1m/zrangebyscore_10_srv_us`, `48-zset-rank-range/n1m/zrangebyscore_10_us`, `48-zset-rank-range/n1m/zrangebyscore_off_srv_us`, `48-zset-rank-range/n1m/zrangebyscore_off_us`, `48-zset-rank-range/n1m/zrank_srv_us`, `48-zset-rank-range/n1m/zrank_us`, `48-zset-rank-range/n1m/zrem_srv_us`, `48-zset-rank-range/n1m/zrevrank_srv_us`, `48-zset-rank-range/n1m/zrevrank_us`, `52-small-lists-memory/load-batch/list_len`, `52-small-lists-memory/load-batch/push_s`, `52-small-lists-memory/load-batch/rss_per_element`, `52-small-lists-memory/load-batch/usage_one`, `52-small-lists-memory/load-batch/used_per_element`, `52-small-lists-memory/load/list_len`, `52-small-lists-memory/load/push_s`, `52-small-lists-memory/load/rss_per_element`, `52-small-lists-memory/load/usage_one`, `52-small-lists-memory/load/used_per_element`, `52-small-lists-memory/size32/list_len`, `52-small-lists-memory/size32/push_s`, `52-small-lists-memory/size32/rss_per_element`, `52-small-lists-memory/size32/usage_one`, `52-small-lists-memory/size32/used_per_element`, `52-small-lists-memory/size64/list_len`, `52-small-lists-memory/size64/push_s`, `52-small-lists-memory/size64/rss_per_element`, `52-small-lists-memory/size64/usage_one`, `52-small-lists-memory/size64/used_per_element`, `52-small-lists-memory/timeline/list_len`, `52-small-lists-memory/timeline/push_s`, `52-small-lists-memory/timeline/rss_per_element`, `52-small-lists-memory/timeline/usage_one`, `52-small-lists-memory/timeline/used_per_element`, `52-small-lists-memory/tiny/list_len`, `52-small-lists-memory/tiny/push_s`, `52-small-lists-memory/tiny/rss_per_element`, `52-small-lists-memory/tiny/usage_one`, `52-small-lists-memory/tiny/used_per_element`, `53-large-string-writes/s64m/append_1k_srv_us`, `53-large-string-writes/s64m/append_1k_strlen`, `53-large-string-writes/s64m/append_1k_us`, `53-large-string-writes/s64m/append_3b_srv_us`, `53-large-string-writes/s64m/append_3b_strlen`, `53-large-string-writes/s64m/append_3b_us`, `53-large-string-writes/s64m/bad_replies`, `53-large-string-writes/s64m/bitfield_get_srv_us`, `53-large-string-writes/s64m/bitfield_get_us`, `53-large-string-writes/s64m/setbit_change_srv_us`, `53-large-string-writes/s64m/setbit_change_us`, `53-large-string-writes/s64m/setbit_noop_srv_us`, `53-large-string-writes/s64m/setbit_noop_us`, `53-large-string-writes/s64m/setrange_gap_srv_us`, `53-large-string-writes/s64m/setrange_gap_strlen`, `53-large-string-writes/s64m/setrange_gap_us`, `53-large-string-writes/s64m/setrange_grow_srv_us`, `53-large-string-writes/s64m/setrange_grow_strlen`, `53-large-string-writes/s64m/setrange_grow_us`, `55-idle-connection-memory/tokio-idle/clients`, `55-idle-connection-memory/tokio-idle/open_s`, `55-idle-connection-memory/tokio-idle/rss_per_conn`, `55-idle-connection-memory/tokio-idle/used_per_conn`, `55-idle-connection-memory/tokio-ping/clients`, `55-idle-connection-memory/tokio-ping/open_s`, `55-idle-connection-memory/tokio-ping/rss_per_conn`, `55-idle-connection-memory/tokio-ping/used_per_conn`, `55-idle-connection-memory/uring-idle/clients`, `55-idle-connection-memory/uring-idle/open_s`, `55-idle-connection-memory/uring-idle/rss_per_conn`, `55-idle-connection-memory/uring-idle/used_per_conn`, `55-idle-connection-memory/uring-ping/clients`, `55-idle-connection-memory/uring-ping/open_s`, `55-idle-connection-memory/uring-ping/rss_per_conn`, `55-idle-connection-memory/uring-ping/used_per_conn`, `57-xinfo-stream-nodes/per-node/radix_tree_keys`, `57-xinfo-stream-nodes/per-node/xadd_alone_avg_ms`, `57-xinfo-stream-nodes/per-node/xadd_alone_max_ms`, `57-xinfo-stream-nodes/per-node/xadd_alone_p99_ms`, `57-xinfo-stream-nodes/per-node/xadd_beside_avg_ms`, `57-xinfo-stream-nodes/per-node/xadd_beside_max_ms`, `57-xinfo-stream-nodes/per-node/xadd_beside_p99_ms`, `57-xinfo-stream-nodes/per-node/xinfo_avg_ms`, `57-xinfo-stream-nodes/per-node/xinfo_beside_avg_ms`, `57-xinfo-stream-nodes/per-node/xinfo_beside_calls`, `57-xinfo-stream-nodes/per-node/xinfo_p99_ms`, `57-xinfo-stream-nodes/per-node/xinfo_srv_us`, `57-xinfo-stream-nodes/s1m/radix_tree_keys`, `57-xinfo-stream-nodes/s1m/xadd_alone_avg_ms`, `57-xinfo-stream-nodes/s1m/xadd_alone_max_ms`, `57-xinfo-stream-nodes/s1m/xadd_alone_p99_ms`, `57-xinfo-stream-nodes/s1m/xadd_beside_avg_ms`, `57-xinfo-stream-nodes/s1m/xadd_beside_max_ms`, `57-xinfo-stream-nodes/s1m/xadd_beside_p99_ms`, `57-xinfo-stream-nodes/s1m/xinfo_avg_ms`, `57-xinfo-stream-nodes/s1m/xinfo_beside_avg_ms`, `57-xinfo-stream-nodes/s1m/xinfo_beside_calls`, `57-xinfo-stream-nodes/s1m/xinfo_p99_ms`, `57-xinfo-stream-nodes/s1m/xinfo_srv_us`, `58-rss-per-key/10k-4k/rss_mb`, `58-rss-per-key/10k-4k/rss_over_used`, `58-rss-per-key/10k-4k/used_mb`, `58-rss-per-key/10k-mixed-conns/rss_mb`, `58-rss-per-key/10k-mixed-conns/rss_over_used`, `58-rss-per-key/10k-mixed-conns/used_mb`, `58-rss-per-key/10k-mixed/rss_mb`, `58-rss-per-key/10k-mixed/rss_over_used`, `58-rss-per-key/10k-mixed/used_mb`, `58-rss-per-key/200k-4k/rss_mb`, `58-rss-per-key/200k-4k/rss_over_used`, `58-rss-per-key/200k-4k/used_mb`, `58-rss-per-key/50k-4k/rss_mb`, `58-rss-per-key/50k-4k/rss_over_used`, `58-rss-per-key/50k-4k/used_mb`, `58-rss-per-key/full-10k-4k/rss_mb`, `58-rss-per-key/full-10k-4k/rss_over_used`, `58-rss-per-key/full-10k-4k/used_mb`, `58-rss-per-key/full-10k-mixed-conns/rss_mb`, `58-rss-per-key/full-10k-mixed-conns/rss_over_used`, `58-rss-per-key/full-10k-mixed-conns/used_mb`, `58-rss-per-key/full-10k-mixed/rss_mb`, `58-rss-per-key/full-10k-mixed/rss_over_used`, `58-rss-per-key/full-10k-mixed/used_mb`, `58-rss-per-key/full-200k-4k/rss_mb`, `58-rss-per-key/full-200k-4k/rss_over_used`, `58-rss-per-key/full-200k-4k/used_mb`, `58-rss-per-key/full-50k-4k/rss_mb`, `58-rss-per-key/full-50k-4k/rss_over_used`, `58-rss-per-key/full-50k-4k/used_mb`, `58-rss-per-key/full-idle/rss_mb`, `58-rss-per-key/full-idle/used_mb`, `58-rss-per-key/idle/rss_mb`, `58-rss-per-key/idle/used_mb`, `59-zremrangebylex/n100k/bad_replies`, `59-zremrangebylex/n100k/empty_srv_us`, `59-zremrangebylex/n100k/empty_us`, `59-zremrangebylex/n100k/remove10_srv_us`, `59-zremrangebylex/n100k/remove10_us`, `59-zremrangebylex/n100k/zcard`, `59-zremrangebylex/n100k/zcard_after`, `59-zremrangebylex/n10k/bad_replies`, `59-zremrangebylex/n10k/empty_srv_us`, `59-zremrangebylex/n10k/empty_us`, `59-zremrangebylex/n10k/remove10_srv_us`, `59-zremrangebylex/n10k/remove10_us`, `59-zremrangebylex/n10k/zcard`, `59-zremrangebylex/n10k/zcard_after`, `59-zremrangebylex/n1m/bad_replies`, `59-zremrangebylex/n1m/empty_srv_us`, `59-zremrangebylex/n1m/empty_us`, `59-zremrangebylex/n1m/remove10_srv_us`, `59-zremrangebylex/n1m/remove10_us`, `59-zremrangebylex/n1m/zcard`, `59-zremrangebylex/n1m/zcard_after`, `60-instruction-counts/access/access_overhead_pct_GET_100_p16`, `60-instruction-counts/access/access_overhead_pct_GET_1K_p16`, `60-instruction-counts/access/access_overhead_pct_HGET`, `60-instruction-counts/access/access_overhead_pct_INCR`, `60-instruction-counts/access/access_overhead_pct_LPOP`, `60-instruction-counts/access/access_overhead_pct_LPUSH`, `60-instruction-counts/access/access_overhead_pct_MGET16`, `60-instruction-counts/access/access_overhead_pct_SET_100_p16`, `60-instruction-counts/access/access_overhead_pct_SET_1K_p16`, `60-instruction-counts/access/ir_GET_100_p16_no`, `60-instruction-counts/access/ir_GET_100_p16_yes`, `60-instruction-counts/access/ir_GET_1K_p16_no`, `60-instruction-counts/access/ir_GET_1K_p16_yes`, `60-instruction-counts/access/ir_HGET_no`, `60-instruction-counts/access/ir_HGET_yes`, `60-instruction-counts/access/ir_INCR_no`, `60-instruction-counts/access/ir_INCR_yes`, `60-instruction-counts/access/ir_LPOP_no`, `60-instruction-counts/access/ir_LPOP_yes`, `60-instruction-counts/access/ir_LPUSH_no`, `60-instruction-counts/access/ir_LPUSH_yes`, `60-instruction-counts/access/ir_MGET16_no`, `60-instruction-counts/access/ir_MGET16_yes`, `60-instruction-counts/access/ir_SET_100_p16_no`, `60-instruction-counts/access/ir_SET_100_p16_yes`, `60-instruction-counts/access/ir_SET_1K_p16_no`, `60-instruction-counts/access/ir_SET_1K_p16_yes`, `60-instruction-counts/core/ir_DEL`, `60-instruction-counts/core/ir_GET_100`, `60-instruction-counts/core/ir_GET_1K`, `60-instruction-counts/core/ir_INCR`, `60-instruction-counts/core/ir_LPOP`, `60-instruction-counts/core/ir_LPUSH`, `60-instruction-counts/core/ir_RPUSH`, `60-instruction-counts/core/ir_SET_100`, `60-instruction-counts/core/ir_SET_1K`, `60-instruction-counts/hashes/ir_HDEL_HSET_H10`, `60-instruction-counts/hashes/ir_HDEL_HSET_H100000`, `60-instruction-counts/hashes/ir_HDEL_HSET_H128`, `60-instruction-counts/hashes/ir_HGETALL_H10`, `60-instruction-counts/hashes/ir_HGETALL_H100000`, `60-instruction-counts/hashes/ir_HGETALL_H128`, `60-instruction-counts/hashes/ir_HGET_HIT_H10`, `60-instruction-counts/hashes/ir_HGET_HIT_H100000`, `60-instruction-counts/hashes/ir_HGET_HIT_H128`, `60-instruction-counts/hashes/ir_HINCRBY_H10`, `60-instruction-counts/hashes/ir_HINCRBY_H100000`, `60-instruction-counts/hashes/ir_HINCRBY_H128`, `60-instruction-counts/hashes/ir_HMGET_H10`, `60-instruction-counts/hashes/ir_HMGET_H100000`, `60-instruction-counts/hashes/ir_HMGET_H128`, `60-instruction-counts/hashes/ir_HSET_H10`, `60-instruction-counts/hashes/ir_HSET_H100000`, `60-instruction-counts/hashes/ir_HSET_H128`, `60-instruction-counts/search/ir_aggregate_filter_knn_ttl0`, `60-instruction-counts/search/ir_aggregate_filter_knn_ttl1`, `60-instruction-counts/search/ir_aggregate_knn_ttl0`, `60-instruction-counts/search/ir_aggregate_knn_ttl1`, `60-instruction-counts/search/ir_search_filter_knn_ttl0`, `60-instruction-counts/search/ir_search_filter_knn_ttl1`, `60-instruction-counts/search/ir_search_knn_ttl0`, `60-instruction-counts/search/ir_search_knn_ttl1`, `60-instruction-counts/search/ir_search_tag_ttl0`, `60-instruction-counts/search/ir_search_tag_ttl1`, `60-instruction-counts/sets/ir_SADD_I512`, `60-instruction-counts/sets/ir_SADD_S100000`, `60-instruction-counts/sets/ir_SADD_S128`, `60-instruction-counts/sets/ir_SINTERSTORE_S100000`, `60-instruction-counts/sets/ir_SISMEMBER_HIT_I512`, `60-instruction-counts/sets/ir_SISMEMBER_HIT_S100000`, `60-instruction-counts/sets/ir_SISMEMBER_HIT_S128`, `60-instruction-counts/sets/ir_SMEMBERS_S100000`, `60-instruction-counts/sets/ir_SMISMEMBER_I512`, `60-instruction-counts/sets/ir_SMISMEMBER_S100000`, `60-instruction-counts/sets/ir_SMISMEMBER_S128`, `60-instruction-counts/sets/ir_SPOP_SADD_I512`, `60-instruction-counts/sets/ir_SPOP_SADD_S100000`, `60-instruction-counts/sets/ir_SPOP_SADD_S128`, `60-instruction-counts/sets/ir_SREM_SADD_I512`, `60-instruction-counts/sets/ir_SREM_SADD_S100000`, `60-instruction-counts/sets/ir_SREM_SADD_S128`, `60-instruction-counts/sets/ir_SUNIONSTORE_S100000`, `60-instruction-counts/stream/ir_SET_100`, `60-instruction-counts/stream/ir_SET_100_AOF`, `60-instruction-counts/stream/ir_SET_100_BACKLOG`, `60-instruction-counts/stream/ir_SET_100_REPLICA`, `60-instruction-counts/tags/ir_EVALSHA_ALONE`, `60-instruction-counts/tags/ir_EVALSHA_TAG`, `60-instruction-counts/tags/ir_GET_100`, `60-instruction-counts/tags/ir_GET_TAG`, `60-instruction-counts/tags/ir_MGET10`, `60-instruction-counts/tags/ir_MULTI_2SET`, `60-instruction-counts/tags/ir_SET_100`, `60-instruction-counts/tags/ir_SET_TAG`, `60-instruction-counts/zsets/ir_GEOSEARCH_Z100000`, `60-instruction-counts/zsets/ir_GEOSEARCH_Z128`, `60-instruction-counts/zsets/ir_ZADD_EXISTING_Z100000`, `60-instruction-counts/zsets/ir_ZADD_EXISTING_Z128`, `60-instruction-counts/zsets/ir_ZADD_ZREMRANGEBYRANK_Z100000`, `60-instruction-counts/zsets/ir_ZADD_ZREMRANGEBYRANK_Z128`, `60-instruction-counts/zsets/ir_ZCOUNT_Z100000`, `60-instruction-counts/zsets/ir_ZCOUNT_Z128`, `60-instruction-counts/zsets/ir_ZINCRBY_Z100000`, `60-instruction-counts/zsets/ir_ZINCRBY_Z128`, `60-instruction-counts/zsets/ir_ZLEXCOUNT_EQ_Z100000`, `60-instruction-counts/zsets/ir_ZLEXCOUNT_EQ_Z128`, `60-instruction-counts/zsets/ir_ZPOPMIN_ZADD_Z100000`, `60-instruction-counts/zsets/ir_ZPOPMIN_ZADD_Z128`, `60-instruction-counts/zsets/ir_ZRANGEBYLEX_EQ_Z100000`, `60-instruction-counts/zsets/ir_ZRANGEBYLEX_EQ_Z128`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_OFFSET_Z100000`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_OFFSET_Z128`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_Z100000`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_Z128`, `60-instruction-counts/zsets/ir_ZRANGE_0_9_Z100000`, `60-instruction-counts/zsets/ir_ZRANGE_0_9_Z128`, `60-instruction-counts/zsets/ir_ZRANGE_DEEP_Z100000`, `60-instruction-counts/zsets/ir_ZRANGE_DEEP_Z128`, `60-instruction-counts/zsets/ir_ZRANK_Z100000`, `60-instruction-counts/zsets/ir_ZRANK_Z128`, `60-instruction-counts/zsets/ir_ZREVRANK_Z100000`, `60-instruction-counts/zsets/ir_ZREVRANK_Z128`, `60-instruction-counts/zsets/ir_ZSCORE_Z100000`, `60-instruction-counts/zsets/ir_ZSCORE_Z128`, `61-eviction-soak/allkeys-lfu/evicted`, `61-eviction-soak/allkeys-lfu/fruitless_logs`, `61-eviction-soak/allkeys-lfu/oom`, `61-eviction-soak/allkeys-lfu/oom_other`, `61-eviction-soak/allkeys-lfu/oom_per_million`, `61-eviction-soak/allkeys-lfu/oom_queues_behind`, `61-eviction-soak/allkeys-lfu/peak_over_held`, `61-eviction-soak/allkeys-lfu/writes`, `61-eviction-soak/allkeys-lru/evicted`, `61-eviction-soak/allkeys-lru/fruitless_logs`, `61-eviction-soak/allkeys-lru/oom`, `61-eviction-soak/allkeys-lru/oom_other`, `61-eviction-soak/allkeys-lru/oom_per_million`, `61-eviction-soak/allkeys-lru/oom_queues_behind`, `61-eviction-soak/allkeys-lru/peak_over_held`, `61-eviction-soak/allkeys-lru/writes`, `62-probabilistic-types/one-key/cf_add_per_s`, `62-probabilistic-types/one-key/cf_exists_per_s`, `62-probabilistic-types/one-key/cms_incrby_per_s`, `62-probabilistic-types/one-key/cms_query_per_s`, `62-probabilistic-types/one-key/tdigest_add_per_s`, `62-probabilistic-types/one-key/tdigest_quantile_per_s`, `62-probabilistic-types/one-key/topk_add_per_s`, `62-probabilistic-types/one-key/topk_query_per_s`

