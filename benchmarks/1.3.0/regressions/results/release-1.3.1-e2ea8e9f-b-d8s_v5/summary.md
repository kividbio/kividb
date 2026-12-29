# Regression suite: release-1.3.1-e2ea8e9f-b-d8s_v5

Verdict: **ok**

1 row failed against the recorded value and was cleared beside the previous release: 46-values-near-slab-limits/near-4k/step_4064_4072

- WARN: candidate was built by rustc 1.100.1 and v1_2_2 by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2
- WARN: candidate_full was built by rustc 1.100.1 and v1_2_2_full by rustc 1.100.0: a newer compiler may account for part of a difference against v1.2.2

- Machine: Standard_D8s_v5, 8 vCPU, Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz, kernel 7.0.0-1027-azure, glibc 2.39
- CPU: recorded on INTEL(R) XEON(R) PLATINUM 8573C / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz / Intel(R) Xeon(R) Platinum 8473C; now Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz
- calibration (indicative only): 108.0 ms for a fixed sha256 loop, 8 cores
- Client: Python 3.12.3, redis-py 5.2.1
- v1_2_2: `kividb 1.2.2`, sha256 `38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e`, rustc 1.100.0
- candidate: `kividb 1.3.1-rc3 (default build: no Lua, no TLS)`, sha256 `af4eb5742fa8cc071670823f136a3dc200b3eab51dd09f207897cf0c4703cf16`, rustc 1.100.1
- redis: `Redis server v=8.10.2 sha=00000000:1 malloc=jemalloc-5.3.0 bits=64 build=9732ccc85e42ff42`, sha256 `533d3bec76a0162836806ded656ac5a979b1006cff58c5eb9fffde4e39fe2ed9`
- v1_2_2_full: `kividb 1.2.2`, sha256 `ac5e05fe1274fd1167780e512bc03aa103340f42525a2cef4a2a762e47317ad5`, rustc 1.100.0
- candidate_full: `kividb 1.3.1-rc3 (full build: Lua, TLS)`, sha256 `8bb75532a1bfe1ceb371c820d37751effd055740676b0b7144e072b6a16c28ab`, rustc 1.100.1
- candidate commit: `e2ea8e9fa830bef287a274a49e5cff8168e701f0`
- date: 2026-12-24; FULL=1, SCALE=1
- run time: 42-alone-scripts-mix 2473s, 43-slab-churn 2338s, 44-vector-sets-hnsw 2124s, 46-values-near-slab-limits 2112s, 49-request-response 1556s, 50-keys-wildcard 92s, 51-filtered-flat-knn 699s, 54-yii2-mutex 110s, 56-burst-between-commands 22s, 63-scripts-one-key 477s, 64-ft-and-small-large 183s

Host speed (this host vs the recorded one; 1.00 = same, below 1 = slower), from v1.2.2 measured in both sessions: global 0.99x over 175 metrics
- 42-alone-scripts-mix/default: 0.99x (14 metrics)
- 43-slab-churn/pass-latency: 1.01x (4 metrics)
- 44-vector-sets-hnsw/cohere768_100k: 0.95x (5 metrics)
- 44-vector-sets-hnsw/cohere768_100k_noquant: 0.97x (5 metrics)
- 44-vector-sets-hnsw/glove100_100k: 1.01x (5 metrics)
- 44-vector-sets-hnsw/sift128_100k: 1.01x (5 metrics)
- 44-vector-sets-hnsw/sift128_100k_default: 1.00x (5 metrics)
- 44-vector-sets-hnsw/sift128_100k_noquant: 1.00x (5 metrics)
- 44-vector-sets-hnsw/sift128_10k: 0.99x (5 metrics)
- 44-vector-sets-hnsw/sift128_1m: 0.98x (5 metrics)
- 46-values-near-slab-limits/near-2k: 0.84x (6 metrics)
- 46-values-near-slab-limits/near-4k: 0.84x (16 metrics)
- 46-values-near-slab-limits/near-max: 0.85x (7 metrics)
- 49-request-response/uring4: 1.01x (15 metrics)
- 50-keys-wildcard/uring4: 0.94x (8 metrics)
- 51-filtered-flat-knn/flat1536: 0.99x (11 metrics)
- 54-yii2-mutex/uring4: 0.95x (5 metrics)
- 56-burst-between-commands/tokio: 1.03x (2 metrics, too few: the recording host's factor is used)
- 56-burst-between-commands/uring: 0.99x (2 metrics, too few: the recording host's factor is used)
- 63-scripts-one-key/uring2: 1.00x (12 metrics)
- 63-scripts-one-key/uring4: 1.00x (12 metrics)
- 64-ft-and-small-large/gorse-1m: 1.03x (21 metrics)
- recorded on Standard_D8s_v5 / INTEL(R) XEON(R) PLATINUM 8573C: 0.85x (37 metrics)
- recorded on Standard_D8s_v5 / Intel(R) Xeon(R) Platinum 8370C CPU @ 2.80GHz: 1.00x (117 metrics)
- recorded on Standard_D8s_v5 / Intel(R) Xeon(R) Platinum 8473C: 1.03x (21 metrics)

## Judged again beside v1.3.0

v1.3.0 (its release tarball, rustc 1.100.1) and the candidate in turn on this machine, 5 rounds, 3878 s. A failed row is cleared if the candidate's median is within the row's own limit of v1.3.0's. Any row fails that is past its limit, or 2% or more worse by the median with the two ranges apart.

| row | first judgement | v1.3.0 (range) | candidate (range) | the candidate is | second judgement | result |
|---|---|---:|---:|---:|---|---|
| 46-values-near-slab-limits/near-4k/rss_b_4300 | pass | 4,481 (4,480 to 4,482) | 4,478 (4,476 to 4,481) | 0.1% better | within its limit of 3% | pass |
| 46-values-near-slab-limits/near-4k/step_4064_4072 | FAIL: >= 0.97 (3% under 1) | 0.974 (0.945 to 0.989) | 0.972 (0.969 to 0.986) | 0.1% worse | within its limit of 3% | cleared |

## 42-alone-scripts-mix

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| default | appwrite_ops_c200 | ops/s | 100,643 | 222,711 | 92,580 | 135,076 | rel: >= 119,926 (10% under 133,251, recorded 135,076 scaled by host speed 0.99x (group))<br>vs_redis: 0.42x Redis <= 1x | pass<br>pass |
| default | appwrite_ops_c500 | ops/s | 96,827 | 227,961 | 87,579 | 134,280 | rel: >= 119,218 (10% under 132,465, recorded 134,280 scaled by host speed 0.99x (group))<br>vs_redis: 0.38x Redis <= 1x | pass<br>pass |
| default | appwrite_p50_ms_c200 | ms | 1.98 | 0.887 | 2.1 | 1.49 | info | info |
| default | appwrite_p50_ms_c500 | ms | 5.18 | 2.19 | 5.6 | 3.73 | info | info |
| default | appwrite_p999_ms_c200 | ms | 2.65 | 1.85 | 4.51 | 2.04 | info | info |
| default | appwrite_p999_ms_c500 | ms | 6.4 | 3.98 | 12.16 | 5.15 | info | info |
| default | appwrite_p99_ms_c200 | ms | 2.21 | 1.07 | 4.22 | 1.71 | info | info |
| default | appwrite_p99_ms_c500 | ms | 5.66 | 2.5 | 10.69 | 4.25 | info | info |
| default | appwrite_tag_ops_c200 | ops/s | 201,754 | 228,725 | 92,761 | 245,644 | rel: >= 218,092 (10% under 242,324, recorded 245,644 scaled by host speed 0.99x (group))<br>vs_redis: 0.41x Redis <= 0.556x | pass<br>pass |
| default | appwrite_tag_ops_c500 | ops/s | 201,075 | 233,992 | 87,253 | 247,389 | rel: >= 219,641 (10% under 244,045, recorded 247,389 scaled by host speed 0.99x (group))<br>vs_redis: 0.37x Redis <= 0.556x | pass<br>pass |
| default | appwrite_tag_p50_ms_c200 | ms | 0.991 | 0.871 | 2.1 | 0.807 | info | info |
| default | appwrite_tag_p50_ms_c500 | ms | 2.48 | 2.13 | 5.6 | 2.02 | info | info |
| default | appwrite_tag_p999_ms_c200 | ms | 1.46 | 1.38 | 4.51 | 1.57 | info | info |
| default | appwrite_tag_p999_ms_c500 | ms | 4.7 | 4.13 | 12.41 | 4.48 | info | info |
| default | appwrite_tag_p99_ms_c200 | ms | 1.14 | 1.03 | 4.19 | 0.927 | info | info |
| default | appwrite_tag_p99_ms_c500 | ms | 2.93 | 2.54 | 10.56 | 2.3 | info | info |
| default | cad_cad_deleted_pct_c200 | % | 3.77 | 2.25 | 5.27 | 2.69 | info | info |
| default | cad_cad_deleted_pct_c500 | % | 3.68 | 2.23 | 5.53 | 2.58 | info | info |
| default | cad_ops_c200 | ops/s | 176,886 | 293,762 | 126,217 | 247,935 | rel: >= 220,126 (10% under 244,584, recorded 247,935 scaled by host speed 0.99x (group))<br>vs_redis: 0.43x Redis <= 0.714x | pass<br>pass |
| default | cad_ops_c500 | ops/s | 181,350 | 299,006 | 117,763 | 258,536 | rel: >= 229,538 (10% under 255,043, recorded 258,536 scaled by host speed 0.99x (group))<br>vs_redis: 0.39x Redis <= 0.714x | pass<br>pass |
| default | cad_p50_ms_c200 | ms | 1.13 | 0.679 | 1.54 | 0.791 | info | info |
| default | cad_p50_ms_c500 | ms | 2.75 | 1.66 | 4.09 | 1.91 | info | info |
| default | cad_p999_ms_c200 | ms | 1.79 | 1.29 | 3.31 | 1.89 | info | info |
| default | cad_p999_ms_c500 | ms | 4.51 | 3.34 | 9.28 | 4.25 | info | info |
| default | cad_p99_ms_c200 | ms | 1.54 | 0.791 | 3.1 | 1.46 | info | info |
| default | cad_p99_ms_c500 | ms | 3.74 | 1.9 | 7.71 | 3.28 | info | info |
| default | cad_tag_cad_deleted_pct_c200 | % | 2.41 | 2.23 | 5.27 | 2.1 | info | info |
| default | cad_tag_cad_deleted_pct_c500 | % | 2.42 | 2.2 | 5.5 | 2.1 | info | info |
| default | cad_tag_ops_c200 | ops/s | 276,994 | 299,992 | 125,932 | 316,963 | rel: >= 281,411 (10% under 312,679, recorded 316,963 scaled by host speed 0.99x (group))<br>vs_redis: 0.42x Redis <= 0.556x | pass<br>pass |
| default | cad_tag_ops_c500 | ops/s | 273,200 | 306,559 | 119,428 | 318,944 | rel: >= 283,171 (10% under 314,634, recorded 318,944 scaled by host speed 0.99x (group))<br>vs_redis: 0.39x Redis <= 0.556x | pass<br>pass |
| default | cad_tag_p50_ms_c200 | ms | 0.719 | 0.663 | 1.54 | 0.631 | info | info |
| default | cad_tag_p50_ms_c500 | ms | 1.8 | 1.62 | 4.06 | 1.56 | info | info |
| default | cad_tag_p999_ms_c200 | ms | 1.38 | 1.53 | 3.34 | 1.03 | info | info |
| default | cad_tag_p999_ms_c500 | ms | 4.74 | 3.44 | 9.15 | 4.86 | info | info |
| default | cad_tag_p99_ms_c200 | ms | 0.847 | 0.775 | 3.09 | 0.727 | info | info |
| default | cad_tag_p99_ms_c500 | ms | 2.13 | 1.86 | 7.52 | 1.81 | info | info |
| default | nextcloud_cad_deleted_pct_c200 | % | 34.29 | 30.42 | 42.78 | 31.02 | info | info |
| default | nextcloud_cad_deleted_pct_c500 | % | 34.10 | 31.20 | 44.46 | 31.33 | info | info |
| default | nextcloud_noscript_ops_c200 | ops/s | 309,411 | 336,896 | 158,568 | 305,409 | rel: >= 271,154 (10% under 301,282, recorded 305,409 scaled by host speed 0.99x (group))<br>vs_redis: 0.47x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_noscript_ops_c500 | ops/s | 293,602 | 310,367 | 141,884 | 291,432 | rel: >= 258,744 (10% under 287,493, recorded 291,432 scaled by host speed 0.99x (group))<br>vs_redis: 0.46x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_noscript_p50_ms_c200 | ms | 0.599 | 0.559 | 1.22 | 0.615 | info | info |
| default | nextcloud_noscript_p50_ms_c500 | ms | 1.65 | 1.57 | 3.47 | 1.67 | info | info |
| default | nextcloud_noscript_p999_ms_c200 | ms | 1.22 | 1.13 | 2.69 | 1.33 | info | info |
| default | nextcloud_noscript_p999_ms_c500 | ms | 5.38 | 5.7 | 7.81 | 5.28 | info | info |
| default | nextcloud_noscript_p99_ms_c200 | ms | 0.951 | 0.871 | 2.45 | 0.967 | info | info |
| default | nextcloud_noscript_p99_ms_c500 | ms | 2.59 | 2.53 | 6.24 | 2.58 | info | info |
| default | nextcloud_ops_c200 | ops/s | 246,764 | 341,211 | 151,428 | 323,553 | rel: >= 287,263 (10% under 319,181, recorded 323,553 scaled by host speed 0.99x (group))<br>vs_redis: 0.44x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_ops_c500 | ops/s | 251,910 | 319,271 | 136,619 | 313,767 | rel: >= 278,574 (10% under 309,527, recorded 313,767 scaled by host speed 0.99x (group))<br>vs_redis: 0.43x Redis <= 0.714x | pass<br>pass |
| default | nextcloud_p50_ms_c200 | ms | 0.559 | 0.535 | 1.27 | 0.607 | info | info |
| default | nextcloud_p50_ms_c500 | ms | 1.44 | 1.5 | 3.55 | 1.53 | info | info |
| default | nextcloud_p999_ms_c200 | ms | 12.35 | 1.09 | 2.9 | 1.81 | info | info |
| default | nextcloud_p999_ms_c500 | ms | 21.76 | 5.63 | 8.19 | 6.01 | info | info |
| default | nextcloud_p99_ms_c200 | ms | 5.66 | 0.855 | 2.56 | 0.887 | rel: <= 1.89 (50% over 0.887, +1)<br>vs_redis: 0.33x Redis <= 0.75x | pass<br>pass |
| default | nextcloud_p99_ms_c500 | ms | 11.90 | 2.4 | 6.24 | 2.46 | rel: <= 3.69 (50% over 2.46, +1)<br>vs_redis: 0.38x Redis <= 0.75x | pass<br>pass |
| default | nextcloud_p99_over_noscript_c200 | x | 5.95 | 0.982 | 1.05 | 0.917 | bound: <= 2 | pass |
| default | nextcloud_p99_over_noscript_c500 | x | 4.59 | 0.949 | 1 | 0.957 | bound: <= 2 | pass |
| default | superset_cad_deleted_pct_c200 | % | 51.89 | 52.31 | 45.45 | 52.73 | info | info |
| default | superset_cad_deleted_pct_c500 | % | 50.71 | 50.76 | 44.66 | 51.56 | info | info |
| default | superset_ops_c200 | ops/s | 97,558 | 103,369 | 52,466 | 111,666 | rel: >= 99,141 (10% under 110,157, recorded 111,666 scaled by host speed 0.99x (group))<br>vs_redis: 0.51x Redis <= 0.833x | pass<br>pass |
| default | superset_ops_c500 | ops/s | 85,660 | 86,482 | 49,801 | 96,888 | rel: >= 86,021 (10% under 95,579, recorded 96,888 scaled by host speed 0.99x (group))<br>vs_redis: 0.58x Redis <= 0.833x | pass<br>pass |
| default | superset_p50_ms_c200 | ms | 1.95 | 1.92 | 3.79 | 1.77 | info | info |
| default | superset_p50_ms_c500 | ms | 5.7 | 5.7 | 9.98 | 5.12 | info | info |
| default | superset_p999_ms_c200 | ms | 21.76 | 4.13 | 8.06 | 4.05 | info | info |
| default | superset_p999_ms_c500 | ms | 32.00 | 14.78 | 21.38 | 11.90 | info | info |
| default | superset_p99_ms_c200 | ms | 5.95 | 2.75 | 7.23 | 2.67 | rel: <= 4.01 (50% over 2.67, +1)<br>vs_redis: 0.38x Redis <= 0.75x | pass<br>pass |
| default | superset_p99_ms_c500 | ms | 12.29 | 9.41 | 17.28 | 8.51 | rel: <= 12.77 (50% over 8.51, +1)<br>vs_redis: 0.54x Redis <= 0.75x | pass<br>pass |

## 43-slab-churn

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| b100-c10 | load_rss_mib | MiB | 155.0 | 156.9 | 174.9 | 156.5 | info | info |
| b100-c10 | load_used_mib | MiB | 141.6 | 141.6 | 159.2 | 141.6 | info | info |
| b100-c10 | peak_rss_mib | MiB | 179.2 | 182.7 | 174.9 | 182.9 | info | info |
| b100-c10 | peak_vs_off | x | 0.998 | 1.01 | 1 | 1.04 | bound: <= 1.07 | pass |
| b100-c10 | peak_x_load | x | 1.16 | 1.16 | 1 | 1.17 | rel: <= 1.23 (5% over 1.17) | pass |
| b100-c10 | peak_x_load_off | x | 1.16 | 1.15 | 1 | 1.12 | info | info |
| b100-c10 | settled_rss_mib | MiB | 179.2 | 160.7 | 170.1 | 160.8 | rel: <= 168.8 (5% over 160.8) | pass |
| b100-c10 | settled_used_mib | MiB | 141.7 | 141.7 | 160.2 | 141.7 | info | info |
| b100-c10 | settled_x_load | x | 1.16 | 1.02 | 0.972 | 1.03 | rel: <= 1.08 (5% over 1.03)<br>bound: <= 1.08 | pass<br>pass |
| b100-c20 | load_rss_mib | MiB | 156.0 | 157.0 | 174.9 | 157.5 | info | info |
| b100-c20 | load_used_mib | MiB | 141.6 | 141.6 | 159.2 | 141.6 | info | info |
| b100-c20 | peak_rss_mib | MiB | 180.5 | 184.2 | 174.9 | 184.5 | info | info |
| b100-c20 | peak_vs_off | x | 1 | 1.02 | 0.993 | 1.02 | bound: <= 1.07 | pass |
| b100-c20 | peak_x_load | x | 1.16 | 1.17 | 1 | 1.17 | rel: <= 1.23 (5% over 1.17) | pass |
| b100-c20 | peak_x_load_off | x | 1.16 | 1.15 | 1.01 | 1.15 | info | info |
| b100-c20 | settled_rss_mib | MiB | 180.5 | 165.2 | 170.7 | 165.1 | rel: <= 173.3 (5% over 165.1) | pass |
| b100-c20 | settled_used_mib | MiB | 141.7 | 141.7 | 160.9 | 141.7 | info | info |
| b100-c20 | settled_x_load | x | 1.16 | 1.05 | 0.976 | 1.05 | rel: <= 1.1 (5% over 1.05)<br>bound: <= 1.08 | pass<br>pass |
| kb1-c10 | load_rss_mib | MiB | 1,043 | 1,043 | 1,298 | 1,045 | info | info |
| kb1-c10 | load_used_mib | MiB | 1,027 | 1,027 | 1,273 | 1,027 | info | info |
| kb1-c10 | peak_rss_mib | MiB | 1,196 | 1,204 | 1,299 | 1,206 | info | info |
| kb1-c10 | peak_vs_off | x | 1 | 1.01 | 1 | 1.01 | bound: <= 1.07 | pass |
| kb1-c10 | peak_x_load | x | 1.15 | 1.15 | 1 | 1.15 | rel: <= 1.21 (5% over 1.15) | pass |
| kb1-c10 | peak_x_load_off | x | 1.14 | 1.14 | 1 | 1.14 | info | info |
| kb1-c10 | settled_rss_mib | MiB | 1,196 | 1,078 | 1,295 | 1,079 | rel: <= 1,133 (5% over 1,079) | pass |
| kb1-c10 | settled_used_mib | MiB | 1,027 | 1,027 | 1,274 | 1,027 | info | info |
| kb1-c10 | settled_x_load | x | 1.15 | 1.03 | 0.998 | 1.03 | rel: <= 1.08 (5% over 1.03)<br>bound: <= 1.07 | pass<br>pass |
| kb1-c20 | load_rss_mib | MiB | 1,043 | 1,043 | 1,298 | 1,045 | info | info |
| kb1-c20 | load_used_mib | MiB | 1,027 | 1,027 | 1,273 | 1,027 | info | info |
| kb1-c20 | peak_rss_mib | MiB | 1,326 | 1,193 | 1,300 | 1,193 | info | info |
| kb1-c20 | peak_vs_off | x | 1.13 | 1.01 | 1 | 1.01 | bound: <= 1.07 | pass |
| kb1-c20 | peak_x_load | x | 1.27 | 1.14 | 1 | 1.14 | rel: <= 1.2 (5% over 1.14) | pass |
| kb1-c20 | peak_x_load_off | x | 1.13 | 1.13 | 1 | 1.13 | info | info |
| kb1-c20 | settled_rss_mib | MiB | 1,146 | 1,080 | 1,296 | 1,099 | rel: <= 1,154 (5% over 1,099) | pass |
| kb1-c20 | settled_used_mib | MiB | 1,027 | 1,027 | 1,275 | 1,027 | info | info |
| kb1-c20 | settled_x_load | x | 1.1 | 1.04 | 0.998 | 1.05 | rel: <= 1.1 (5% over 1.05)<br>bound: <= 1.07 | pass<br>pass |
| mixed-c10 | load_rss_mib | MiB | 971.0 | 980.0 | 1,052 | 973.8 | info | info |
| mixed-c10 | load_used_mib | MiB | 954.9 | 963.2 | 1,032 | 954.9 | info | info |
| mixed-c10 | peak_rss_mib | MiB | 1,014 | 1,005 | 1,060 | 1,009 | info | info |
| mixed-c10 | peak_x_load | x | 1.04 | 1.03 | 1.01 | 1.04 | rel: <= 1.14 (10% over 1.04) | pass |
| mixed-c10 | settled_rss_mib | MiB | 1,014 | 1,005 | 1,051 | 1,009 | rel: <= 1,060 (5% over 1,009) | pass |
| mixed-c10 | settled_used_mib | MiB | 953.4 | 961.8 | 1,030 | 953.4 | info | info |
| mixed-c10 | settled_x_load | x | 1.04 | 1.03 | 0.999 | 1.04 | rel: <= 1.09 (5% over 1.04) | pass |
| mixed-c20 | load_rss_mib | MiB | 970.8 | 980.0 | 1,052 | 973.9 | info | info |
| mixed-c20 | load_used_mib | MiB | 954.9 | 963.2 | 1,032 | 954.9 | info | info |
| mixed-c20 | peak_rss_mib | MiB | 1,029 | 1,022 | 1,070 | 992.6 | info | info |
| mixed-c20 | peak_x_load | x | 1.06 | 1.04 | 1.02 | 1.02 | rel: <= 1.12 (10% over 1.02) | pass |
| mixed-c20 | settled_rss_mib | MiB | 1,029 | 1,022 | 1,052 | 992.6 | rel: <= 1,042 (5% over 992.6) | pass |
| mixed-c20 | settled_used_mib | MiB | 953.7 | 962.0 | 1,030 | 953.7 | info | info |
| mixed-c20 | settled_x_load | x | 1.06 | 1.04 | 1 | 1.02 | rel: <= 1.07 (5% over 1.02) | pass |
| pass-latency | get_ops_per_s_pass | ops/s | 154,810 | 166,926 | - | 154,320 | info | info |
| pass-latency | get_p999_ms | ms | 0.587 | 0.583 | - | 0.627 | rel: <= 0.827 (25% over 0.627, +0.2) | pass |
| pass-latency | get_p99_excess_ms | ms | -0.234 | -0.211 | - | -0.228 | bound: <= 0.2 | pass |
| pass-latency | get_p99_idle_ms | ms | 0.475 | 0.435 | - | 0.479 | info | info |
| pass-latency | get_p99_ms | ms | 0.479 | 0.447 | - | 0.487 | rel: <= 0.687 (25% over 0.487, +0.2) | pass |
| pass-latency | get_p99_pass_over_idle | x | 1.01 | 1.02 | - | 1.02 | info | info |
| pass-latency | pass_s | s | 7.17 | 14.34 | - | 18.91 | info | info |
| pass-latency | set_ops_per_s_pass | ops/s | 154,808 | 166,926 | - | 154,322 | info | info |
| pass-latency | set_p999_ms | ms | 0.567 | 0.607 | - | 0.671 | rel: <= 0.871 (25% over 0.671, +0.2) | pass |
| pass-latency | set_p99_excess_ms | ms | -0.237 | -0.215 | - | -0.232 | bound: <= 0.2 | pass |
| pass-latency | set_p99_idle_ms | ms | 0.479 | 0.443 | - | 0.479 | info | info |
| pass-latency | set_p99_ms | ms | 0.483 | 0.451 | - | 0.487 | rel: <= 0.687 (25% over 0.487, +0.2) | pass |
| pass-latency | set_p99_pass_over_idle | x | 1.01 | 1.02 | - | 1.02 | info | info |
| snapshot | bgsave_rss_mib | MiB | 2,288 | 2,286 | 2,580 | 2,289 | info | info |
| snapshot | final_rss_mib | MiB | 2,291 | 2,192 | 2,580 | 2,208 | rel: <= 2,319 (5% over 2,208) | pass |
| snapshot | final_used_mib | MiB | 2,052 | 2,053 | 2,545 | 2,053 | info | info |
| snapshot | final_x_used | x | 1.12 | 1.07 | 1.01 | 1.08 | rel: <= 1.13 (5% over 1.08) | pass |
| snapshot | load_rss_mib | MiB | 2,072 | 2,070 | 2,584 | 2,074 | info | info |
| snapshot | peak_rss_mib | MiB | 2,883 | 2,546 | 2,665 | 2,564 | info | info |
| snapshot | rewrite_rss_mib | MiB | 2,291 | 2,193 | 2,582 | 2,210 | info | info |

## 44-vector-sets-hnsw

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| cohere768_100k | bytes_per_vector | B | 3,168 | 1,254 | 1,526 | 1,253 | rel: <= 1,316 (5% over 1,253)<br>vs_redis: 0.82x Redis <= 1x | pass<br>pass |
| cohere768_100k | graph_ready_s | s | 0.0001 | 0.366 | 0.0001 | 0.313 | info | info |
| cohere768_100k | recall_at_10 | ratio | 1 | 0.947 | 0.942 | 0.947 | rel: >= 0.928 (2% under 0.947)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| cohere768_100k | vadd_per_s | VADD/s | 138,056 | 10,595 | 1,325 | 11,269 | rel: >= 9,669 (10% under 10,743, recorded 11,269 scaled by host speed 0.95x (group)) | pass |
| cohere768_100k | vsim_p50_ms_c1 | ms | 39.70 | 0.459 | 0.772 | 0.432 | info | info |
| cohere768_100k | vsim_p50_ms_c50 | ms | 500.7 | 4.97 | 8.62 | 4.56 | info | info |
| cohere768_100k | vsim_p50_ms_c8 | ms | 86.43 | 0.823 | 1.36 | 0.778 | info | info |
| cohere768_100k | vsim_p99_ms_c1 | ms | 42.37 | 0.549 | 0.994 | 0.691 | info | info |
| cohere768_100k | vsim_p99_ms_c50 | ms | 547.7 | 6.29 | 15.36 | 5.63 | info | info |
| cohere768_100k | vsim_p99_ms_c8 | ms | 89.45 | 1.52 | 2.72 | 1.27 | info | info |
| cohere768_100k | vsim_qps_c1 | q/s | 25.16 | 2,175 | 1,294 | 2,259 | rel: >= 1,831 (15% under 2,154, recorded 2,259 scaled by host speed 0.95x (group))<br>vs_redis: 0.59x Redis <= 1.2x | pass<br>pass |
| cohere768_100k | vsim_qps_c50 | q/s | 95.44 | 10,030 | 5,656 | 10,842 | rel: >= 8,785 (15% under 10,335, recorded 10,842 scaled by host speed 0.95x (group))<br>vs_redis: 0.56x Redis <= 1.15x | pass<br>pass |
| cohere768_100k | vsim_qps_c8 | q/s | 92.89 | 8,919 | 5,356 | 9,692 | rel: >= 7,853 (15% under 9,239, recorded 9,692 scaled by host speed 0.95x (group))<br>vs_redis: 0.60x Redis <= 1.15x | pass<br>pass |
| cohere768_100k_noquant | bytes_per_vector | B | 3,168 | 3,564 | 3,829 | 3,564 | rel: <= 3,743 (5% over 3,564)<br>vs_redis: 0.93x Redis <= 1x | pass<br>pass |
| cohere768_100k_noquant | graph_ready_s | s | 0.0001 | 0.887 | 0.0001 | 0.879 | info | info |
| cohere768_100k_noquant | recall_at_10 | ratio | 1 | 0.981 | 0.973 | 0.983 | rel: >= 0.963 (2% under 0.983)<br>vs_redis: 0.99x Redis <= 1.0101x | pass<br>pass |
| cohere768_100k_noquant | vadd_per_s | VADD/s | 152,494 | 4,146 | 784.2 | 4,328 | rel: >= 3,796 (10% under 4,218, recorded 4,328 scaled by host speed 0.97x (group)) | pass |
| cohere768_100k_noquant | vsim_p50_ms_c1 | ms | 39.53 | 0.873 | 1.02 | 0.929 | info | info |
| cohere768_100k_noquant | vsim_p50_ms_c50 | ms | 531.2 | 10.44 | 11.60 | 9.94 | info | info |
| cohere768_100k_noquant | vsim_p50_ms_c8 | ms | 82.59 | 1.78 | 1.95 | 1.71 | info | info |
| cohere768_100k_noquant | vsim_p99_ms_c1 | ms | 42.81 | 1.05 | 1.27 | 1.34 | info | info |
| cohere768_100k_noquant | vsim_p99_ms_c50 | ms | 873.8 | 12.05 | 20.90 | 11.27 | info | info |
| cohere768_100k_noquant | vsim_p99_ms_c8 | ms | 86.20 | 2.82 | 3.76 | 2.96 | info | info |
| cohere768_100k_noquant | vsim_qps_c1 | q/s | 25.20 | 1,155 | 986.4 | 1,073 | rel: >= 888.3 (15% under 1,045, recorded 1,073 scaled by host speed 0.97x (group))<br>vs_redis: 0.85x Redis <= 1.2x | pass<br>pass |
| cohere768_100k_noquant | vsim_qps_c50 | q/s | 96.17 | 4,781 | 4,177 | 5,026 | rel: >= 4,163 (15% under 4,897, recorded 5,026 scaled by host speed 0.97x (group))<br>vs_redis: 0.87x Redis <= 1.15x | pass<br>pass |
| cohere768_100k_noquant | vsim_qps_c8 | q/s | 96.89 | 4,411 | 3,827 | 4,449 | rel: >= 3,685 (15% under 4,336, recorded 4,449 scaled by host speed 0.97x (group))<br>vs_redis: 0.87x Redis <= 1.15x | pass<br>pass |
| glove100_100k | bytes_per_vector | B | 495.7 | 548.0 | 869.2 | 547.9 | rel: <= 575.3 (5% over 547.9) | pass |
| glove100_100k | graph_ready_s | s | 0.0001 | 0.207 | 0.0001 | 0.21 | info | info |
| glove100_100k | recall_at_10 | ratio | 1 | 0.897 | 0.874 | 0.896 | rel: >= 0.878 (2% under 0.896)<br>vs_redis: 0.97x Redis <= 1.0101x | pass<br>pass |
| glove100_100k | vadd_per_s | VADD/s | 282,739 | 15,321 | 2,239 | 13,500 | rel: >= 12,219 (10% under 13,576, recorded 13,500 scaled by host speed 1.01x (group)) | pass |
| glove100_100k | vsim_p50_ms_c1 | ms | 12.34 | 0.292 | 0.578 | 0.347 | info | info |
| glove100_100k | vsim_p50_ms_c50 | ms | 154.8 | 3.11 | 6.94 | 3.56 | info | info |
| glove100_100k | vsim_p50_ms_c8 | ms | 24.41 | 0.54 | 1.15 | 0.628 | info | info |
| glove100_100k | vsim_p99_ms_c1 | ms | 13.48 | 0.347 | 0.805 | 0.454 | info | info |
| glove100_100k | vsim_p99_ms_c50 | ms | 196.2 | 3.79 | 12.37 | 4.21 | info | info |
| glove100_100k | vsim_p99_ms_c8 | ms | 37.80 | 0.949 | 2.31 | 1.07 | info | info |
| glove100_100k | vsim_qps_c1 | q/s | 80.85 | 3,427 | 1,717 | 2,815 | rel: >= 2,406 (15% under 2,831, recorded 2,815 scaled by host speed 1.01x (group))<br>vs_redis: 0.50x Redis <= 1.2x | pass<br>pass |
| glove100_100k | vsim_qps_c50 | q/s | 331.9 | 16,360 | 7,046 | 14,211 | rel: >= 12,148 (15% under 14,292, recorded 14,211 scaled by host speed 1.01x (group))<br>vs_redis: 0.43x Redis <= 1.15x | pass<br>pass |
| glove100_100k | vsim_qps_c8 | q/s | 327.3 | 13,862 | 6,420 | 12,097 | rel: >= 10,341 (15% under 12,166, recorded 12,097 scaled by host speed 1.01x (group))<br>vs_redis: 0.46x Redis <= 1.15x | pass<br>pass |
| sift128_100k | bytes_per_vector | B | 607.8 | 612.1 | 885.4 | 612.2 | rel: <= 642.8 (5% over 612.2) | pass |
| sift128_100k | graph_ready_s | s | 0.0001 | 0.054 | 0.0001 | 0.105 | info | info |
| sift128_100k | recall_at_10 | ratio | 1 | 0.975 | 0.972 | 0.976 | rel: >= 0.956 (2% under 0.976)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| sift128_100k | vadd_per_s | VADD/s | 240,956 | 20,863 | 3,921 | 18,853 | rel: >= 17,073 (10% under 18,970, recorded 18,853 scaled by host speed 1.01x (group)) | pass |
| sift128_100k | vsim_p50_ms_c1 | ms | 12.40 | 0.28 | 0.463 | 0.294 | info | info |
| sift128_100k | vsim_p50_ms_c50 | ms | 162.4 | 2.75 | 5.76 | 2.96 | info | info |
| sift128_100k | vsim_p50_ms_c8 | ms | 25.20 | 0.471 | 0.977 | 0.522 | info | info |
| sift128_100k | vsim_p99_ms_c1 | ms | 13.19 | 0.332 | 0.582 | 0.341 | info | info |
| sift128_100k | vsim_p99_ms_c50 | ms | 172.6 | 3.3 | 10.15 | 3.57 | info | info |
| sift128_100k | vsim_p99_ms_c8 | ms | 39.80 | 0.626 | 1.8 | 0.698 | info | info |
| sift128_100k | vsim_qps_c1 | q/s | 80.61 | 3,561 | 2,158 | 3,408 | rel: >= 2,915 (15% under 3,429, recorded 3,408 scaled by host speed 1.01x (group))<br>vs_redis: 0.61x Redis <= 1.2x | pass<br>pass |
| sift128_100k | vsim_qps_c50 | q/s | 316.0 | 18,583 | 8,469 | 16,855 | rel: >= 14,415 (15% under 16,959, recorded 16,855 scaled by host speed 1.01x (group))<br>vs_redis: 0.46x Redis <= 1.15x | pass<br>pass |
| sift128_100k | vsim_qps_c8 | q/s | 316.7 | 17,047 | 7,812 | 15,264 | rel: >= 13,054 (15% under 15,358, recorded 15,264 scaled by host speed 1.01x (group))<br>vs_redis: 0.46x Redis <= 1.15x | pass<br>pass |
| sift128_100k_default | bytes_per_vector | B | 607.7 | 997.8 | 885.2 | 997.3 | rel: <= 1,047 (5% over 997.3) | pass |
| sift128_100k_default | graph_ready_s | s | 0.0001 | 0.157 | 0.0001 | 0.21 | info | info |
| sift128_100k_default | recall_at_10 | ratio | 1 | 0.998 | 0.973 | 0.998 | rel: >= 0.978 (2% under 0.998)<br>vs_redis: 0.97x Redis <= 1.0101x | pass<br>pass |
| sift128_100k_default | vadd_per_s | VADD/s | 298,699 | 16,745 | 3,802 | 15,201 | rel: >= 13,681 (10% under 15,201, host speed 1.00x (group)) | pass |
| sift128_100k_default | vsim_p50_ms_c1 | ms | 12.21 | 0.366 | 0.448 | 0.386 | info | info |
| sift128_100k_default | vsim_p50_ms_c50 | ms | 156.4 | 3.82 | 5.54 | 3.95 | info | info |
| sift128_100k_default | vsim_p50_ms_c8 | ms | 24.72 | 0.65 | 0.979 | 0.69 | info | info |
| sift128_100k_default | vsim_p99_ms_c1 | ms | 13.12 | 0.457 | 0.578 | 0.49 | info | info |
| sift128_100k_default | vsim_p99_ms_c50 | ms | 212.2 | 4.56 | 9.78 | 4.56 | info | info |
| sift128_100k_default | vsim_p99_ms_c8 | ms | 38.55 | 1.11 | 1.81 | 1.14 | info | info |
| sift128_100k_default | vsim_qps_c1 | q/s | 81.87 | 2,745 | 2,220 | 2,603 | rel: >= 2,213 (15% under 2,603, host speed 1.00x (group))<br>vs_redis: 0.81x Redis <= 1.2x | pass<br>pass |
| sift128_100k_default | vsim_qps_c50 | q/s | 318.2 | 13,340 | 8,805 | 12,691 | rel: >= 10,787 (15% under 12,691, host speed 1.00x (group))<br>vs_redis: 0.66x Redis <= 1.15x | pass<br>pass |
| sift128_100k_default | vsim_qps_c8 | q/s | 323.3 | 11,448 | 7,791 | 10,929 | rel: >= 9,290 (15% under 10,929, host speed 1.00x (group))<br>vs_redis: 0.68x Redis <= 1.15x | pass<br>pass |
| sift128_100k_noquant | bytes_per_vector | B | 607.7 | 997.5 | 1,270 | 997.4 | rel: <= 1,047 (5% over 997.4)<br>vs_redis: 0.79x Redis <= 1x | pass<br>pass |
| sift128_100k_noquant | graph_ready_s | s | 0.0001 | 0.211 | 0.0001 | 0.105 | info | info |
| sift128_100k_noquant | recall_at_10 | ratio | 1 | 0.998 | 0.995 | 0.998 | rel: >= 0.978 (2% under 0.998)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| sift128_100k_noquant | vadd_per_s | VADD/s | 270,134 | 16,854 | 3,139 | 14,781 | rel: >= 13,303 (10% under 14,781, host speed 1.00x (group)) | pass |
| sift128_100k_noquant | vsim_p50_ms_c1 | ms | 12.53 | 0.367 | 0.473 | 0.384 | info | info |
| sift128_100k_noquant | vsim_p50_ms_c50 | ms | 157.5 | 3.68 | 5.99 | 3.89 | info | info |
| sift128_100k_noquant | vsim_p50_ms_c8 | ms | 24.69 | 0.641 | 1.04 | 0.664 | info | info |
| sift128_100k_noquant | vsim_p99_ms_c1 | ms | 13.36 | 0.447 | 0.583 | 0.46 | info | info |
| sift128_100k_noquant | vsim_p99_ms_c50 | ms | 170.5 | 4.42 | 10.64 | 4.59 | info | info |
| sift128_100k_noquant | vsim_p99_ms_c8 | ms | 25.85 | 0.845 | 1.98 | 0.907 | info | info |
| sift128_100k_noquant | vsim_qps_c1 | q/s | 79.79 | 2,737 | 2,123 | 2,625 | rel: >= 2,231 (15% under 2,625, host speed 1.00x (group))<br>vs_redis: 0.78x Redis <= 1.2x | pass<br>pass |
| sift128_100k_noquant | vsim_qps_c50 | q/s | 311.8 | 13,555 | 8,125 | 12,843 | rel: >= 10,917 (15% under 12,843, host speed 1.00x (group))<br>vs_redis: 0.60x Redis <= 1.15x | pass<br>pass |
| sift128_100k_noquant | vsim_qps_c8 | q/s | 323.9 | 12,474 | 7,292 | 12,003 | rel: >= 10,203 (15% under 12,003, host speed 1.00x (group))<br>vs_redis: 0.58x Redis <= 1.15x | pass<br>pass |
| sift128_10k | bytes_per_vector | B | 632.3 | 702.4 | 884.7 | 701.9 | rel: <= 737.0 (5% over 701.9) | pass |
| sift128_10k | graph_ready_s | s | 0.0001 | 0.102 | 0.0001 | 0.153 | info | info |
| sift128_10k | recall_at_10 | ratio | 1 | 0.982 | 0.982 | 0.982 | rel: >= 0.962 (2% under 0.982)<br>vs_redis: 1.00x Redis <= 1.0101x | pass<br>pass |
| sift128_10k | vadd_per_s | VADD/s | 146,574 | 34,099 | 8,077 | 29,779 | rel: >= 26,539 (10% under 29,488, recorded 29,779 scaled by host speed 0.99x (group)) | pass |
| sift128_10k | vsim_p50_ms_c1 | ms | 0.589 | 0.212 | 0.354 | 0.238 | info | info |
| sift128_10k | vsim_p50_ms_c50 | ms | 7.52 | 1.95 | 4.53 | 2.17 | info | info |
| sift128_10k | vsim_p50_ms_c8 | ms | 1.21 | 0.366 | 0.781 | 0.395 | info | info |
| sift128_10k | vsim_p99_ms_c1 | ms | 0.654 | 0.252 | 0.449 | 0.303 | info | info |
| sift128_10k | vsim_p99_ms_c50 | ms | 8.91 | 2.54 | 7.99 | 2.73 | info | info |
| sift128_10k | vsim_p99_ms_c8 | ms | 2.18 | 0.678 | 1.34 | 0.732 | info | info |
| sift128_10k | vsim_qps_c1 | q/s | 1,688 | 4,697 | 2,793 | 4,166 | rel: >= 3,507 (15% under 4,125, recorded 4,166 scaled by host speed 0.99x (group))<br>vs_redis: 0.59x Redis <= 1.2x | pass<br>pass |
| sift128_10k | vsim_qps_c50 | q/s | 6,655 | 25,479 | 10,697 | 22,907 | rel: >= 19,280 (15% under 22,683, recorded 22,907 scaled by host speed 0.99x (group))<br>vs_redis: 0.42x Redis <= 1.15x | pass<br>pass |
| sift128_10k | vsim_qps_c8 | q/s | 6,030 | 20,525 | 9,869 | 18,742 | rel: >= 15,775 (15% under 18,558, recorded 18,742 scaled by host speed 0.99x (group))<br>vs_redis: 0.48x Redis <= 1.15x | pass<br>pass |
| sift128_1m | bytes_per_vector | B | 665.1 | 754.5 | 885.3 | 754.3 | rel: <= 792.0 (5% over 754.3) | pass |
| sift128_1m | graph_ready_s | s | 0.0001 | 0.0129 | 0.0001 | 0.0137 | info | info |
| sift128_1m | recall_at_10 | ratio | 0.999 | 0.958 | 0.953 | 0.957 | rel: >= 0.938 (2% under 0.957)<br>vs_redis: 0.99x Redis <= 1.0101x | pass<br>pass |
| sift128_1m | vadd_per_s | VADD/s | 285,727 | 14,845 | 2,091 | 12,658 | rel: >= 11,174 (10% under 12,416, recorded 12,658 scaled by host speed 0.98x (group)) | pass |
| sift128_1m | vsim_p50_ms_c1 | ms | 146.6 | 0.355 | 0.584 | 0.393 | info | info |
| sift128_1m | vsim_p50_ms_c50 | ms | 1,813 | 3.59 | 6.68 | 4.09 | info | info |
| sift128_1m | vsim_p50_ms_c8 | ms | 324.0 | 0.606 | 1.15 | 0.72 | info | info |
| sift128_1m | vsim_p99_ms_c1 | ms | 155.5 | 0.443 | 0.716 | 0.462 | info | info |
| sift128_1m | vsim_p99_ms_c50 | ms | 5,028 | 4.2 | 11.80 | 4.79 | info | info |
| sift128_1m | vsim_p99_ms_c8 | ms | 508.3 | 1.03 | 2.3 | 1.25 | info | info |
| sift128_1m | vsim_qps_c1 | q/s | 6.81 | 2,788 | 1,722 | 2,565 | rel: >= 2,138 (15% under 2,516, recorded 2,565 scaled by host speed 0.98x (group))<br>vs_redis: 0.62x Redis <= 1.2x | pass<br>pass |
| sift128_1m | vsim_qps_c50 | q/s | 25.68 | 13,968 | 7,310 | 12,248 | rel: >= 10,211 (15% under 12,013, recorded 12,248 scaled by host speed 0.98x (group))<br>vs_redis: 0.52x Redis <= 1.15x | pass<br>pass |
| sift128_1m | vsim_qps_c8 | q/s | 24.44 | 12,379 | 6,415 | 10,387 | rel: >= 8,660 (15% under 10,188, recorded 10,387 scaled by host speed 0.98x (group))<br>vs_redis: 0.52x Redis <= 1.15x | pass<br>pass |

## 46-values-near-slab-limits

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| near-2k | cpu_step_2016_2028 | x | 1.04 | 1.03 | 0.984 | 1.01 | info | info |
| near-2k | cpu_us_1900 | us | 2.12 | 2.14 | 1.84 | 1.77 | info | info |
| near-2k | cpu_us_2000 | us | 2.17 | 2.19 | 1.85 | 1.79 | info | info |
| near-2k | cpu_us_2016 | us | 2.09 | 2.13 | 1.97 | 1.79 | info | info |
| near-2k | cpu_us_2028 | us | 2.16 | 2.13 | 1.91 | 1.81 | info | info |
| near-2k | cpu_us_2100 | us | 2.25 | 2.19 | 2.05 | 1.83 | info | info |
| near-2k | cpu_us_2200 | us | 2.36 | 2.3 | 2.08 | 1.94 | info | info |
| near-2k | rss_b_1900 | B | 2,038 | 2,038 | 2,191 | 2,035 | info | info |
| near-2k | rss_b_2000 | B | 2,101 | 2,103 | 2,190 | 2,106 | info | info |
| near-2k | rss_b_2016 | B | 2,096 | 2,112 | 2,192 | 2,105 | info | info |
| near-2k | rss_b_2028 | B | 2,169 | 2,146 | 2,191 | 2,152 | info | info |
| near-2k | rss_b_2100 | B | 2,235 | 2,194 | 2,659 | 2,201 | rel: <= 2,267 (3% over 2,201) | pass |
| near-2k | rss_b_2200 | B | 2,314 | 2,297 | 2,659 | 2,297 | info | info |
| near-2k | set_kops_1900 | kops | 1,666 | 1,651 | 542.1 | 1,868 | info | info |
| near-2k | set_kops_2000 | kops | 1,635 | 1,612 | 539.2 | 1,786 | info | info |
| near-2k | set_kops_2016 | kops | 1,654 | 1,651 | 506.4 | 1,763 | info | info |
| near-2k | set_kops_2028 | kops | 1,637 | 1,635 | 521.9 | 1,770 | info | info |
| near-2k | set_kops_2100 | kops | 1,603 | 1,625 | 490.2 | 1,788 | info | info |
| near-2k | set_kops_2200 | kops | 1,508 | 1,466 | 479.2 | 1,629 | info | info |
| near-2k | step_2016_2028 | x | 0.998 | 0.989 | 1.02 | 1.01 | bound: >= 0.97 | pass |
| near-2k | used_b_1900 | B | 1,967 | 1,967 | 2,106 | 1,967 | info | info |
| near-2k | used_b_2000 | B | 2,063 | 2,063 | 2,106 | 2,063 | info | info |
| near-2k | used_b_2016 | B | 2,063 | 2,063 | 2,106 | 2,063 | info | info |
| near-2k | used_b_2028 | B | 2,127 | 2,111 | 2,106 | 2,111 | info | info |
| near-2k | used_b_2100 | B | 2,191 | 2,159 | 2,618 | 2,159 | info | info |
| near-2k | used_b_2200 | B | 2,255 | 2,255 | 2,618 | 2,255 | info | info |
| near-2k | worst_overhead_pct | % | 3.05 | 2.27 | 18.85 | 2.46 | bound: <= 3 | pass |
| near-4k | cpu_step_4048_4056 | x | 1.08 | 1.06 | 1.04 | 1.08 | info | info |
| near-4k | cpu_step_4064_4072 | x | 1.1 | 1.06 | 0.996 | 1.06 | info | info |
| near-4k | cpu_step_4088_4100 | x | 1.06 | 1.05 | 1.06 | 1.02 | info | info |
| near-4k | cpu_us_3500 | us | 3.17 | 3.15 | 3.04 | 2.58 | info | info |
| near-4k | cpu_us_3600 | us | 3.26 | 3.33 | 2.96 | 2.67 | info | info |
| near-4k | cpu_us_3700 | us | 3.35 | 3.42 | 2.88 | 2.67 | info | info |
| near-4k | cpu_us_3800 | us | 3.36 | 3.43 | 2.91 | 2.68 | info | info |
| near-4k | cpu_us_3900 | us | 3.35 | 3.51 | 3.01 | 2.74 | info | info |
| near-4k | cpu_us_4000 | us | 3.5 | 3.48 | 2.95 | 2.76 | info | info |
| near-4k | cpu_us_4048 | us | 3.24 | 3.34 | 3.07 | 2.65 | info | info |
| near-4k | cpu_us_4056 | us | 3.54 | 3.53 | 3.2 | 2.87 | info | info |
| near-4k | cpu_us_4064 | us | 3.52 | 3.56 | 3.22 | 2.84 | info | info |
| near-4k | cpu_us_4072 | us | 3.97 | 3.78 | 3.26 | 2.98 | info | info |
| near-4k | cpu_us_4088 | us | 3.98 | 3.83 | 3.28 | 2.93 | info | info |
| near-4k | cpu_us_4100 | us | 4.22 | 3.91 | 3.45 | 2.99 | info | info |
| near-4k | cpu_us_4200 | us | 4.26 | 3.93 | 3.57 | 3.05 | info | info |
| near-4k | cpu_us_4300 | us | 4.33 | 3.97 | 3.49 | 3.08 | info | info |
| near-4k | cpu_us_4400 | us | 4.47 | 4.07 | 2.75 | 3.07 | info | info |
| near-4k | cpu_us_4500 | us | 4.27 | 4.02 | 2.65 | 3.12 | info | info |
| near-4k | rss_b_3500 | B | 3,687 | 3,587 | 3,680 | 3,589 | info | info |
| near-4k | rss_b_3600 | B | 3,901 | 3,756 | 4,298 | 3,749 | info | info |
| near-4k | rss_b_3700 | B | 3,901 | 3,833 | 4,301 | 3,832 | info | info |
| near-4k | rss_b_3800 | B | 3,901 | 3,914 | 4,300 | 3,915 | info | info |
| near-4k | rss_b_3900 | B | 4,141 | 4,003 | 4,300 | 4,003 | info | info |
| near-4k | rss_b_4000 | B | 4,144 | 4,094 | 4,299 | 4,094 | info | info |
| near-4k | rss_b_4048 | B | 4,141 | 4,139 | 4,301 | 4,140 | info | info |
| near-4k | rss_b_4056 | B | 4,143 | 4,138 | 4,300 | 4,139 | info | info |
| near-4k | rss_b_4064 | B | 4,140 | 4,140 | 4,300 | 4,142 | info | info |
| near-4k | rss_b_4072 | B | 4,190 | 4,185 | 4,300 | 4,190 | info | info |
| near-4k | rss_b_4088 | B | 4,189 | 4,185 | 4,299 | 4,184 | info | info |
| near-4k | rss_b_4100 | B | 4,211 | 4,294 | 5,233 | 4,287 | info | info |
| near-4k | rss_b_4200 | B | 4,309 | 4,397 | 5,234 | 4,393 | info | info |
| near-4k | rss_b_4300 | B | 4,401 | 4,477 | 5,233 | 4,484 | rel: <= 4,618 (3% over 4,484) | pass |
| near-4k | rss_b_4400 | B | 4,499 | 4,574 | 5,233 | 4,573 | info | info |
| near-4k | rss_b_4500 | B | 4,612 | 4,700 | 5,233 | 4,695 | info | info |
| near-4k | set_kops_3500 | kops | 1,142 | 1,137 | 328.6 | 1,269 | info | info |
| near-4k | set_kops_3600 | kops | 1,097 | 1,077 | 337.4 | 1,178 | info | info |
| near-4k | set_kops_3700 | kops | 1,080 | 1,067 | 346.6 | 1,169 | info | info |
| near-4k | set_kops_3800 | kops | 1,081 | 1,060 | 344.9 | 1,172 | info | info |
| near-4k | set_kops_3900 | kops | 1,092 | 1,049 | 332.5 | 1,171 | info | info |
| near-4k | set_kops_4000 | kops | 1,054 | 1,058 | 338.8 | 1,165 | info | info |
| near-4k | set_kops_4048 | kops | 1,102 | 1,069 | 325.3 | 1,173 | info | info |
| near-4k | set_kops_4056 | kops | 1,014 | 998.2 | 313.3 | 1,098 | info | info |
| near-4k | set_kops_4064 | kops | 998.6 | 993.7 | 310.1 | 1,091 | info | info |
| near-4k | set_kops_4072 | kops | 942.8 | 960.0 | 306.1 | 1,087 | info | info |
| near-4k | set_kops_4088 | kops | 939.9 | 967.9 | 305.2 | 1,075 | info | info |
| near-4k | set_kops_4100 | kops | 898.9 | 941.6 | 289.5 | 1,074 | info | info |
| near-4k | set_kops_4200 | kops | 892.0 | 941.4 | 278.8 | 1,085 | info | info |
| near-4k | set_kops_4300 | kops | 870.1 | 894.6 | 286.3 | 1,067 | info | info |
| near-4k | set_kops_4400 | kops | 856.2 | 918.0 | 363.2 | 1,074 | info | info |
| near-4k | set_kops_4500 | kops | 851.4 | 887.7 | 376.8 | 1,051 | info | info |
| near-4k | step_4048_4056 | x | 0.931 | 0.932 | 0.963 | 0.935 | info | info |
| near-4k | step_4064_4072 | x | 0.928 | 0.966 | 1 | 1 | rel: >= 0.97 (3% under 1) | cleared |
| near-4k | step_4088_4100 | x | 0.956 | 0.972 | 0.951 | 0.988 | bound: >= 0.97 | pass |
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
| near-4k | worst_overhead_pct | % | 6.24 | 2.88 | 23.24 | 2.74 | bound: <= 3 | pass |
| near-max | cpu_step_26192_26208 | x | 0.996 | 0.984 | 0.973 | 0.973 | info | info |
| near-max | cpu_us_24000 | us | 22.03 | 21.84 | 10.09 | 18.89 | info | info |
| near-max | cpu_us_25000 | us | 16.83 | 16.15 | 10.12 | 13.92 | info | info |
| near-max | cpu_us_26000 | us | 17.85 | 17.10 | 9.99 | 14.86 | info | info |
| near-max | cpu_us_26192 | us | 17.38 | 16.37 | 10.38 | 14.51 | info | info |
| near-max | cpu_us_26208 | us | 17.49 | 16.43 | 10.03 | 14.08 | info | info |
| near-max | cpu_us_27000 | us | 17.23 | 16.64 | 10.37 | 14.39 | info | info |
| near-max | cpu_us_28000 | us | 17.51 | 16.61 | 12.10 | 14.18 | info | info |
| near-max | rss_b_24000 | B | 24,161 | 24,545 | 24,868 | 24,555 | info | info |
| near-max | rss_b_25000 | B | 25,176 | 25,761 | 28,986 | 25,761 | rel: <= 26,534 (3% over 25,761) | pass |
| near-max | rss_b_26000 | B | 26,161 | 26,386 | 28,986 | 26,390 | info | info |
| near-max | rss_b_26192 | B | 26,375 | 26,401 | 28,982 | 26,411 | info | info |
| near-max | rss_b_26208 | B | 26,385 | 26,405 | 28,986 | 26,400 | info | info |
| near-max | rss_b_27000 | B | 27,172 | 27,183 | 28,987 | 27,191 | info | info |
| near-max | rss_b_28000 | B | 28,168 | 28,215 | 28,986 | 28,197 | info | info |
| near-max | set_kops_24000 | kops | 180.7 | 181.5 | 98.88 | 210.1 | info | info |
| near-max | set_kops_25000 | kops | 235.8 | 245.2 | 98.61 | 282.3 | info | info |
| near-max | set_kops_26000 | kops | 221.9 | 231.5 | 99.91 | 261.3 | info | info |
| near-max | set_kops_26192 | kops | 228.0 | 241.3 | 96.43 | 270.8 | info | info |
| near-max | set_kops_26208 | kops | 225.8 | 240.7 | 99.87 | 279.9 | info | info |
| near-max | set_kops_27000 | kops | 229.9 | 237.6 | 96.22 | 273.9 | info | info |
| near-max | set_kops_28000 | kops | 223.4 | 231.4 | 82.72 | 272.1 | info | info |
| near-max | step_26192_26208 | x | 1 | 1.02 | 1.03 | 1.03 | bound: >= 0.97 | pass |
| near-max | used_b_24000 | B | 24,075 | 24,451 | 24,632 | 24,451 | info | info |
| near-max | used_b_25000 | B | 25,075 | 25,635 | 28,728 | 25,635 | info | info |
| near-max | used_b_26000 | B | 26,075 | 26,275 | 28,728 | 26,275 | info | info |
| near-max | used_b_26192 | B | 26,267 | 26,275 | 28,728 | 26,275 | info | info |
| near-max | used_b_26208 | B | 26,283 | 26,291 | 28,728 | 26,283 | info | info |
| near-max | used_b_27000 | B | 27,075 | 27,083 | 28,728 | 27,075 | info | info |
| near-max | used_b_28000 | B | 28,075 | 28,083 | 28,728 | 28,075 | info | info |
| near-max | worst_overhead_pct | % | 0.086 | 2.31 | 12.47 | 2.28 | bound: <= 3 | pass |

## 49-request-response

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio4 | c16_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio4 | c16_ops_per_s | ops/s | 116,249 | 116,976 | 110,995 | 117,094 | info | info |
| tokio4 | c16_p50_us | us | 132.0 | 131.0 | 139.0 | 131.0 | info | info |
| tokio4 | c16_p99_us | us | 160.0 | 161.0 | 172.0 | 160.0 | info | info |
| tokio4 | c16_server_cpus | cpus | 1.72 | 1.71 | 2.25 | 1.72 | info | info |
| tokio4 | c1_client_cpus | cpus | 0.666 | 0.671 | 0.45 | 0.685 | info | info |
| tokio4 | c1_ops_per_s | ops/s | 21,484 | 21,464 | 13,846 | 22,412 | info | info |
| tokio4 | c1_p50_us | us | 43.00 | 43.00 | 67.00 | 41.00 | info | info |
| tokio4 | c1_p99_us | us | 58.00 | 58.00 | 92.00 | 52.00 | info | info |
| tokio4 | c1_server_cpus | cpus | 0.306 | 0.306 | 0.457 | 0.301 | info | info |
| tokio4 | c48_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio4 | c48_ops_per_s | ops/s | 127,541 | 130,524 | 125,680 | 129,316 | vs_redis: 0.96x Redis <= 1.03x<br>rel: >= 116,085 (10% under 128,983, recorded 129,316 scaled by host speed 1.00x (host)) | pass<br>pass |
| tokio4 | c48_p50_us | us | 372.0 | 363.0 | 375.0 | 366.0 | info | info |
| tokio4 | c48_p99_us | us | 408.0 | 399.0 | 441.0 | 403.0 | info | info |
| tokio4 | c48_server_cpus | cpus | 1.9 | 1.87 | 2.33 | 1.89 | info | info |
| tokio4 | c4_client_cpus | cpus | 2.76 | 2.73 | 2.12 | 2.78 | info | info |
| tokio4 | c4_ops_per_s | ops/s | 58,751 | 59,385 | 47,759 | 61,406 | info | info |
| tokio4 | c4_p50_us | us | 61.00 | 61.00 | 79.00 | 58.00 | info | info |
| tokio4 | c4_p99_us | us | 92.00 | 91.00 | 103.0 | 88.00 | info | info |
| tokio4 | c4_server_cpus | cpus | 1.1 | 1.11 | 1.43 | 1.1 | info | info |
| tokio4 | c500_client_cpus | cpus | 4.01 | 4.01 | 4.01 | 4.01 | info | info |
| tokio4 | c500_ops_per_s | ops/s | 134,375 | 129,496 | 130,000 | 139,375 | vs_redis: 1.00x Redis <= 1.08x<br>rel: >= 125,115 (10% under 139,016, recorded 139,375 scaled by host speed 1.00x (host)) | pass<br>pass |
| tokio4 | c500_p50_us | us | 3,718 | 3,897 | 3,819 | 3,596 | info | info |
| tokio4 | c500_p99_us | us | 4,253 | 4,453 | 4,396 | 4,062 | info | info |
| tokio4 | c500_server_cpus | cpus | 2.06 | 2.03 | 2.34 | 2.05 | info | info |
| tokio8 | c16_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio8 | c16_ops_per_s | ops/s | 116,074 | 116,056 | 112,234 | 116,854 | info | info |
| tokio8 | c16_p50_us | us | 133.0 | 132.0 | 138.0 | 131.0 | info | info |
| tokio8 | c16_p99_us | us | 161.0 | 160.0 | 173.0 | 161.0 | info | info |
| tokio8 | c16_server_cpus | cpus | 1.75 | 1.72 | 2.21 | 1.71 | info | info |
| tokio8 | c1_client_cpus | cpus | 0.666 | 0.669 | 0.437 | 0.687 | info | info |
| tokio8 | c1_ops_per_s | ops/s | 20,362 | 21,162 | 13,772 | 22,245 | info | info |
| tokio8 | c1_p50_us | us | 45.00 | 44.00 | 67.00 | 41.00 | info | info |
| tokio8 | c1_p99_us | us | 61.00 | 59.00 | 93.00 | 57.00 | info | info |
| tokio8 | c1_server_cpus | cpus | 0.31 | 0.31 | 0.473 | 0.301 | info | info |
| tokio8 | c48_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| tokio8 | c48_ops_per_s | ops/s | 128,608 | 127,009 | 125,665 | 129,704 | vs_redis: 0.99x Redis <= 1.03x<br>rel: >= 116,433 (10% under 129,370, recorded 129,704 scaled by host speed 1.00x (host)) | pass<br>pass |
| tokio8 | c48_p50_us | us | 368.0 | 373.0 | 375.0 | 365.0 | info | info |
| tokio8 | c48_p99_us | us | 407.0 | 410.0 | 441.0 | 401.0 | info | info |
| tokio8 | c48_server_cpus | cpus | 1.92 | 1.93 | 2.34 | 1.91 | info | info |
| tokio8 | c4_client_cpus | cpus | 2.77 | 2.74 | 2.11 | 2.79 | info | info |
| tokio8 | c4_ops_per_s | ops/s | 60,369 | 59,294 | 45,241 | 61,039 | info | info |
| tokio8 | c4_p50_us | us | 59.00 | 61.00 | 83.00 | 59.00 | info | info |
| tokio8 | c4_p99_us | us | 89.00 | 91.00 | 108.0 | 89.00 | info | info |
| tokio8 | c4_server_cpus | cpus | 1.1 | 1.12 | 1.38 | 1.1 | info | info |
| tokio8 | c500_client_cpus | cpus | 4.02 | 4.01 | 4.01 | 4.01 | info | info |
| tokio8 | c500_ops_per_s | ops/s | 135,532 | 133,594 | 128,442 | 139,694 | vs_redis: 0.96x Redis <= 1.08x<br>rel: >= 125,401 (10% under 139,334, recorded 139,694 scaled by host speed 1.00x (host)) | pass<br>pass |
| tokio8 | c500_p50_us | us | 3,693 | 3,745 | 3,891 | 3,564 | info | info |
| tokio8 | c500_p99_us | us | 4,167 | 4,272 | 4,533 | 3,988 | info | info |
| tokio8 | c500_server_cpus | cpus | 1.8 | 1.81 | 2.37 | 1.76 | info | info |
| uring4 | c16_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| uring4 | c16_ops_per_s | ops/s | 108,998 | 109,894 | 112,798 | 110,606 | info | info |
| uring4 | c16_p50_us | us | 142.0 | 140.0 | 137.0 | 140.0 | info | info |
| uring4 | c16_p99_us | us | 168.0 | 167.0 | 169.0 | 166.0 | info | info |
| uring4 | c16_server_cpus | cpus | 1.56 | 1.61 | 2.24 | 1.5 | info | info |
| uring4 | c1_client_cpus | cpus | 0.649 | 0.646 | 0.434 | 0.655 | info | info |
| uring4 | c1_ops_per_s | ops/s | 20,534 | 20,419 | 13,220 | 20,221 | info | info |
| uring4 | c1_p50_us | us | 45.00 | 45.00 | 71.00 | 46.00 | info | info |
| uring4 | c1_p99_us | us | 60.00 | 61.00 | 97.00 | 62.00 | info | info |
| uring4 | c1_server_cpus | cpus | 0.353 | 0.356 | 0.492 | 0.356 | info | info |
| uring4 | c48_client_cpus | cpus | 4 | 4 | 4 | 4 | info | info |
| uring4 | c48_ops_per_s | ops/s | 121,026 | 124,079 | 125,199 | 120,845 | vs_redis: 1.01x Redis <= 1.03x<br>vs_v1_2_2: 0.98x v1.2.2 <= 0.99x<br>rel: >= 109,655 (10% under 121,839, recorded 120,845 scaled by host speed 1.01x (group)) | pass<br>pass<br>pass |
| uring4 | c48_p50_us | us | 392.0 | 382.0 | 376.0 | 393.0 | info | info |
| uring4 | c48_p99_us | us | 429.0 | 423.0 | 444.0 | 433.0 | info | info |
| uring4 | c48_server_cpus | cpus | 1.74 | 1.72 | 2.35 | 1.71 | info | info |
| uring4 | c4_client_cpus | cpus | 2.82 | 2.87 | 2.1 | 2.86 | info | info |
| uring4 | c4_ops_per_s | ops/s | 57,172 | 59,661 | 46,301 | 57,595 | info | info |
| uring4 | c4_p50_us | us | 65.00 | 61.00 | 81.00 | 64.00 | info | info |
| uring4 | c4_p99_us | us | 84.00 | 80.00 | 106.0 | 83.00 | info | info |
| uring4 | c4_server_cpus | cpus | 1.01 | 1.03 | 1.39 | 1.07 | info | info |
| uring4 | c500_client_cpus | cpus | 4.01 | 4.01 | 4.01 | 4.02 | info | info |
| uring4 | c500_ops_per_s | ops/s | 121,094 | 129,688 | 134,219 | 124,811 | vs_redis: 1.03x Redis <= 1.08x<br>rel: >= 113,254 (10% under 125,838, recorded 124,811 scaled by host speed 1.01x (group)) | pass<br>pass |
| uring4 | c500_p50_us | us | 4,152 | 3,850 | 3,724 | 3,995 | info | info |
| uring4 | c500_p99_us | us | 4,644 | 4,418 | 4,272 | 4,483 | info | info |
| uring4 | c500_server_cpus | cpus | 1.98 | 1.91 | 2.36 | 1.94 | info | info |

## 50-keys-wildcard

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| uring4 | get_max_scan_ms | ms | 1000.0 | 7.03 | 181.2 | 6.08 | vs_v1_2_2: 0.01x v1.2.2 <= 0.25x<br>vs_redis: 0.04x Redis <= 0.25x | pass<br>pass |
| uring4 | get_ops_noscan | ops/s | 144,316 | 150,017 | 155,933 | 179,084 | info | info |
| uring4 | get_ops_scan | ops/s | 142,716 | 143,892 | 45,421 | 182,457 | rel: >= 140,367 (10% under 155,964, recorded 182,457 scaled by host speed 0.85x (anchor)) | pass |
| uring4 | get_p999_noscan_ms | ms | 4.13 | 4.02 | 3.59 | 3.12 | info | info |
| uring4 | get_p999_scan_ms | ms | 332.4 | 4.5 | 179.4 | 3.58 | vs_v1_2_2: 0.01x v1.2.2 <= 0.25x<br>vs_redis: 0.03x Redis <= 0.25x | pass<br>pass |
| uring4 | get_p99_scan_ms | ms | 2.53 | 3.75 | 177.3 | 2.97 | info | info |
| uring4 | keys_ms | ms | 195.2 | 20.17 | 169.7 | 17.64 | vs_v1_2_2: 0.10x v1.2.2 <= 0.2x<br>vs_redis: 0.12x Redis <= 0.2x | pass<br>pass |
| uring4 | keys_scan_ms | ms | 332.0 | 31.14 | 175.3 | 26.25 | info | info |

## 51-filtered-flat-knn

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| flat1536 | big_c64_lookups_per_s | q/s | 410.0 | 757.7 | 451.2 | 844.1 | vs_v1_2_2: 0.54x v1.2.2 <= 0.8x<br>vs_redis: 0.60x Redis <= 0.87x<br>rel: >= 753.0 (10% under 836.6, recorded 844.1 scaled by host speed 0.99x (group)) | pass<br>pass<br>pass |
| flat1536 | big_c64_p99_ms | ms | 167.8 | 97.53 | 257.4 | 89.77 | info | info |
| flat1536 | big_c8_lookups_per_s | q/s | 409.7 | 770.8 | 445.8 | 834.2 | vs_v1_2_2: 0.53x v1.2.2 <= 0.8x<br>vs_redis: 0.58x Redis <= 0.87x<br>rel: >= 744.1 (10% under 826.8, recorded 834.2 scaled by host speed 0.99x (group)) | pass<br>pass<br>pass |
| flat1536 | big_c8_p99_ms | ms | 30.70 | 16.88 | 31.51 | 15.39 | info | info |
| flat1536 | load_docs_per_s | docs/s | 44,552 | 47,901 | 32,201 | 47,266 | info | info |
| flat1536 | none_c8_lookups_per_s | q/s | 47.60 | 77.60 | 46.30 | 83.20 | info | info |
| flat1536 | none_c8_p99_ms | ms | 258.0 | 255.0 | 226.2 | 149.6 | info | info |
| flat1536 | small_c64_lookups_per_s | q/s | 23,138 | 30,683 | 13,455 | 29,616 | info | info |
| flat1536 | small_c64_p99_ms | ms | 3.36 | 2.64 | 8.13 | 2.69 | info | info |
| flat1536 | small_c8_lookups_per_s | q/s | 19,720 | 25,371 | 10,781 | 24,517 | info | info |
| flat1536 | small_c8_p99_ms | ms | 0.614 | 0.523 | 3.22 | 0.546 | info | info |
| flat1536 | used_memory_per_doc | B | 12,992 | 12,854 | 14,780 | 12,892 | rel: <= 13,537 (5% over 12,892) | pass |
| flat1536 | wrong_top5 | queries | 0 | 0 | 0 | 0 | bound: <= 0 | pass |

## 54-yii2-mutex

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| uring4 | eval_p50_us | us | 256.0 | 134.0 | 171.0 | 125.0 | vs_redis: 0.78x Redis <= 0.9x | pass |
| uring4 | eval_p99_us | us | 724.0 | 186.0 | 289.0 | 172.0 | vs_redis: 0.64x Redis <= 1.1x | pass |
| uring4 | ops_per_s | ops/s | 125,950 | 240,111 | 184,424 | 258,952 | vs_redis: 0.77x Redis <= 0.833333x<br>vs_v1_2_2: 0.52x v1.2.2 <= 0.625x<br>rel: >= 222,434 (10% under 247,149, recorded 258,952 scaled by host speed 0.95x (group)) | pass<br>pass<br>pass |
| uring4 | server_cpus | cpus | 3.33 | 4 | 2.82 | 4 | info | info |
| uring4 | set_p50_us | us | 185.0 | 129.0 | 168.0 | 119.0 | info | info |
| uring4 | set_p99_us | us | 767.0 | 181.0 | 285.0 | 164.0 | info | info |

## 56-burst-between-commands

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| tokio | burst_cpu_us | us | 281.3 | 228.6 | 298.2 | 253.3 | info | info |
| tokio | burst_reads | reads | 13.00 | 2 | 3 | 2 | rel: <= 2.25 (0% over 2, +0.25)<br>vs_v1_2_2: 0.15x v1.2.2 <= 1.1x | pass<br>pass |
| tokio | slow_cpu_us | us | 108.4 | 110.3 | 109.1 | 120.4 | info | info |
| uring | burst_cpu_us | us | 248.1 | 298.5 | 300.5 | 252.5 | info | info |
| uring | burst_reads | reads | 2 | 2 | 3 | 2 | rel: <= 2.25 (0% over 2, +0.25)<br>vs_v1_2_2: 1.00x v1.2.2 <= 1.1x | pass<br>pass |
| uring | slow_cpu_us | us | 110.7 | 141.8 | 94.55 | 127.6 | info | info |

## 63-scripts-one-key

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| uring2 | hot_eval_ops | calls/s | 158,961 | 173,905 | 108,493 | 181,998 | vs_redis: 0.62x Redis <= 0.769231x<br>vs_v1_2_2: 0.91x v1.2.2 <= 1x<br>rel: >= 163,279 (10% under 181,421, recorded 181,998 scaled by host speed 1.00x (group)) | pass<br>pass<br>pass |
| uring2 | hot_eval_p50_us | us | 200.0 | 173.0 | 293.0 | 167.0 | info | info |
| uring2 | hot_eval_p99_us | us | 278.0 | 279.0 | 407.0 | 276.0 | info | info |
| uring2 | hot_evalsha_ops | calls/s | 142,546 | 180,523 | 112,550 | 185,143 | vs_redis: 0.62x Redis <= 0.769231x<br>vs_v1_2_2: 0.79x v1.2.2 <= 1x<br>rel: >= 166,101 (10% under 184,556, recorded 185,143 scaled by host speed 1.00x (group)) | pass<br>pass<br>pass |
| uring2 | hot_evalsha_p50_us | us | 222.0 | 170.0 | 282.0 | 165.0 | info | info |
| uring2 | hot_evalsha_p99_us | us | 303.0 | 258.0 | 394.0 | 266.0 | info | info |
| uring2 | keys_ops | calls/s | 137,304 | 163,073 | 108,454 | 173,283 | vs_redis: 0.67x Redis <= 0.714286x<br>rel: >= 155,460 (10% under 172,733, recorded 173,283 scaled by host speed 1.00x (group)) | pass<br>pass |
| uring2 | keys_p50_us | us | 229.0 | 192.0 | 293.0 | 182.0 | info | info |
| uring2 | keys_p99_us | us | 320.0 | 241.0 | 421.0 | 235.0 | info | info |
| uring2 | tags_ops | calls/s | 159,638 | 168,670 | 107,456 | 174,864 | vs_redis: 0.64x Redis <= 0.714286x<br>rel: >= 156,879 (10% under 174,310, recorded 174,864 scaled by host speed 1.00x (group)) | pass<br>pass |
| uring2 | tags_p50_us | us | 198.0 | 186.0 | 295.0 | 180.0 | info | info |
| uring2 | tags_p99_us | us | 244.0 | 238.0 | 408.0 | 233.0 | info | info |
| uring4 | hot_eval_ops | calls/s | 160,831 | 177,478 | 182,435 | 183,156 | vs_redis: 1.03x Redis <= 1.25x<br>vs_v1_2_2: 0.91x v1.2.2 <= 1x<br>rel: >= 164,347 (10% under 182,608, recorded 183,156 scaled by host speed 1.00x (group)) | pass<br>pass<br>pass |
| uring4 | hot_eval_p50_us | us | 195.0 | 140.0 | 171.0 | 136.0 | info | info |
| uring4 | hot_eval_p99_us | us | 312.0 | 391.0 | 289.0 | 391.0 | info | info |
| uring4 | hot_evalsha_ops | calls/s | 166,480 | 185,659 | 191,696 | 190,872 | vs_redis: 1.03x Redis <= 1.25x<br>vs_v1_2_2: 0.90x v1.2.2 <= 1x<br>rel: >= 171,271 (10% under 190,301, recorded 190,872 scaled by host speed 1.00x (group)) | pass<br>pass<br>pass |
| uring4 | hot_evalsha_p50_us | us | 188.0 | 135.0 | 163.0 | 131.0 | info | info |
| uring4 | hot_evalsha_p99_us | us | 312.0 | 400.0 | 283.0 | 425.0 | info | info |
| uring4 | keys_ops | calls/s | 148,798 | 221,661 | 182,743 | 227,772 | vs_redis: 0.82x Redis <= 0.909091x<br>rel: >= 204,381 (10% under 227,090, recorded 227,772 scaled by host speed 1.00x (group)) | pass<br>pass |
| uring4 | keys_p50_us | us | 211.0 | 142.0 | 171.0 | 137.0 | info | info |
| uring4 | keys_p99_us | us | 281.0 | 195.0 | 290.0 | 190.0 | info | info |
| uring4 | tags_ops | calls/s | 210,583 | 227,698 | 180,808 | 229,591 | vs_redis: 0.79x Redis <= 0.909091x<br>rel: >= 206,014 (10% under 228,904, recorded 229,591 scaled by host speed 1.00x (group)) | pass<br>pass |
| uring4 | tags_p50_us | us | 149.0 | 137.0 | 172.0 | 136.0 | info | info |
| uring4 | tags_p99_us | us | 203.0 | 187.0 | 294.0 | 188.0 | info | info |

## 64-ft-and-small-large

| config | metric | unit | v1.2.2 | candidate | Redis | recorded | gate | result |
|---|---|---|---:|---:|---:|---:|---|---|
| gorse-1m | hidden_subset_sort_hits | docs | 210.0 | 210.0 | 210.0 | 210.0 | bound: == 210.0 | pass |
| gorse-1m | hidden_subset_sort_p50_ms | ms | 7.93 | 4.88 | 4.99 | 4.81 | rel: <= 6.05 (30% over 4.65, +0.05, recorded 4.81 scaled by host speed 1.03x (group))<br>vs_redis: 0.98x Redis <= 1.5x | pass<br>pass |
| gorse-1m | hidden_subset_sort_server_us | us | 4,201 | 1,038 | 1,223 | 1,409 | rel: <= 1,772 (30% over 1,363, +10, recorded 1,409 scaled by host speed 1.03x (group))<br>vs_redis: 0.85x Redis <= 1.15x<br>vs_v1_2_2: 0.25x v1.2.2 <= 0.36x | pass<br>pass<br>pass |
| gorse-1m | i2i_absent_subset_hits | docs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| gorse-1m | i2i_absent_subset_p50_ms | ms | 2.07 | 0.0621 | 0.104 | 0.067 | rel: <= 0.115 (30% over 0.0648, +0.05, recorded 0.067 scaled by host speed 1.03x (group))<br>vs_redis: 0.60x Redis <= 1.5x | pass<br>pass |
| gorse-1m | i2i_absent_subset_server_us | us | 1,988 | 5.26 | 31.84 | 5.3 | rel: <= 15.12 (30% over 5.12, +10, recorded 5.3 scaled by host speed 1.03x (group))<br>vs_redis: 0.17x Redis <= 0.6x<br>vs_v1_2_2: 0.00x v1.2.2 <= 0.02x | pass<br>pass<br>pass |
| gorse-1m | i2i_disjoint_category_hits | docs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| gorse-1m | i2i_disjoint_category_p50_ms | ms | 2.06 | 0.0709 | 0.108 | 0.075 | rel: <= 0.123 (30% over 0.0726, +0.05, recorded 0.075 scaled by host speed 1.03x (group))<br>vs_redis: 0.66x Redis <= 1.5x | pass<br>pass |
| gorse-1m | i2i_disjoint_category_server_us | us | 1,968 | 11.15 | 34.31 | 12.63 | rel: <= 22.22 (30% over 12.22, +10, recorded 12.63 scaled by host speed 1.03x (group))<br>vs_redis: 0.32x Redis <= 0.6x<br>vs_v1_2_2: 0.01x v1.2.2 <= 0.02x | pass<br>pass<br>pass |
| gorse-1m | i2i_disjoint_subset_hits | docs | 0 | 0 | 0 | 0 | bound: == 0 | pass |
| gorse-1m | i2i_disjoint_subset_p50_ms | ms | 2.06 | 0.0653 | 0.105 | 0.0707 | rel: <= 0.118 (30% over 0.0684, +0.05, recorded 0.0707 scaled by host speed 1.03x (group))<br>vs_redis: 0.62x Redis <= 1.5x | pass<br>pass |
| gorse-1m | i2i_disjoint_subset_server_us | us | 1,990 | 10.53 | 33.80 | 10.35 | rel: <= 20.02 (30% over 10.02, +10, recorded 10.35 scaled by host speed 1.03x (group))<br>vs_redis: 0.31x Redis <= 0.6x<br>vs_v1_2_2: 0.01x v1.2.2 <= 0.02x | pass<br>pass<br>pass |
| gorse-1m | index_bytes_per_doc | B | 423.0 | 370.6 | 299.6 | 370.6 | info | info |
| gorse-1m | load_docs_per_s | docs/s | 41,907 | 43,028 | 36,634 | 42,849 | info | info |
| gorse-1m | rec_hidden_nosort_hits | docs | 155.0 | 155.0 | 155.0 | 155.0 | bound: == 155.0 | pass |
| gorse-1m | rec_hidden_nosort_p50_ms | ms | 4.89 | 2.34 | 2.39 | 2.34 | rel: <= 2.95 (30% over 2.27, +0.05, recorded 2.34 scaled by host speed 1.03x (group))<br>vs_redis: 0.98x Redis <= 1.5x | pass<br>pass |
| gorse-1m | rec_hidden_nosort_server_us | us | 3,001 | 495.2 | 541.3 | 625.0 | rel: <= 786.2 (30% over 604.8, +10, recorded 625.0 scaled by host speed 1.03x (group))<br>vs_redis: 0.91x Redis <= 1.3x<br>vs_v1_2_2: 0.17x v1.2.2 <= 0.27x | pass<br>pass<br>pass |
| gorse-1m | rec_hidden_sort_hits | docs | 130.0 | 130.0 | 130.0 | 130.0 | bound: == 130.0 | pass |
| gorse-1m | rec_hidden_sort_p50_ms | ms | 5.1 | 2.51 | 2.64 | 2.5 | rel: <= 3.14 (30% over 2.42, +0.05, recorded 2.5 scaled by host speed 1.03x (group))<br>vs_redis: 0.95x Redis <= 1.5x | pass<br>pass |
| gorse-1m | rec_hidden_sort_server_us | us | 3,187 | 537.3 | 608.0 | 682.0 | rel: <= 857.8 (30% over 659.9, +10, recorded 682.0 scaled by host speed 1.03x (group))<br>vs_redis: 0.88x Redis <= 1.3x<br>vs_v1_2_2: 0.17x v1.2.2 <= 0.27x | pass<br>pass<br>pass |
| gorse-1m | rec_sort_hits | docs | 155.0 | 155.0 | 155.0 | 155.0 | bound: == 155.0 | pass |
| gorse-1m | rec_sort_p50_ms | ms | 2.91 | 2.51 | 2.64 | 2.5 | rel: <= 3.15 (30% over 2.42, +0.05, recorded 2.5 scaled by host speed 1.03x (group))<br>vs_redis: 0.95x Redis <= 1.5x | pass<br>pass |
| gorse-1m | rec_sort_server_us | us | 905.3 | 534.4 | 603.5 | 680.2 | rel: <= 855.6 (30% over 658.2, +10, recorded 680.2 scaled by host speed 1.03x (group))<br>vs_redis: 0.89x Redis <= 1.25x | pass<br>pass |
| gorse-1m | subset_hidden_sort_hits | docs | 212.0 | 212.0 | 212.0 | 212.0 | bound: == 212.0 | pass |
| gorse-1m | subset_hidden_sort_p50_ms | ms | 8.15 | 5.04 | 5.05 | 4.91 | rel: <= 6.18 (30% over 4.76, +0.05, recorded 4.91 scaled by host speed 1.03x (group))<br>vs_redis: 1.00x Redis <= 1.5x | pass<br>pass |
| gorse-1m | subset_hidden_sort_server_us | us | 4,236 | 1,085 | 1,217 | 1,413 | rel: <= 1,778 (30% over 1,368, +10, recorded 1,413 scaled by host speed 1.03x (group))<br>vs_redis: 0.89x Redis <= 1.15x<br>vs_v1_2_2: 0.26x v1.2.2 <= 0.36x | pass<br>pass<br>pass |
| gorse-1m | subset_sort_hits | docs | 320.0 | 320.0 | 320.0 | 320.0 | bound: == 320.0 | pass |
| gorse-1m | subset_sort_p50_ms | ms | 5.71 | 4.93 | 4.98 | 4.83 | rel: <= 6.07 (30% over 4.67, +0.05, recorded 4.83 scaled by host speed 1.03x (group))<br>vs_redis: 0.99x Redis <= 1.5x | pass<br>pass |
| gorse-1m | subset_sort_server_us | us | 1,868 | 1,057 | 1,209 | 1,390 | rel: <= 1,749 (30% over 1,345, +10, recorded 1,390 scaled by host speed 1.03x (group))<br>vs_redis: 0.87x Redis <= 1.25x | pass<br>pass |
| gorse-1m | u2u_match_hits | docs | 148.0 | 148.0 | 148.0 | 148.0 | bound: == 148.0 | pass |
| gorse-1m | u2u_match_p50_ms | ms | 5.12 | 2.48 | 2.54 | 2.43 | rel: <= 3.06 (30% over 2.35, +0.05, recorded 2.43 scaled by host speed 1.03x (group))<br>vs_redis: 0.98x Redis <= 1.5x | pass<br>pass |
| gorse-1m | u2u_match_server_us | us | 3,178 | 545.7 | 590.8 | 682.5 | rel: <= 858.5 (30% over 660.4, +10, recorded 682.5 scaled by host speed 1.03x (group))<br>vs_redis: 0.92x Redis <= 1.3x<br>vs_v1_2_2: 0.17x v1.2.2 <= 0.27x | pass<br>pass<br>pass |

## Not run this time

`01-scan-match/default/dbsize`, `01-scan-match/default/hscan_match_c1000_calls`, `01-scan-match/default/hscan_match_c1000_distinct`, `01-scan-match/default/hscan_match_c1000_ms`, `01-scan-match/default/keys_schedule_ms`, `01-scan-match/default/keys_schedule_returned`, `01-scan-match/default/scan_all_c1000_calls`, `01-scan-match/default/scan_all_c1000_distinct`, `01-scan-match/default/scan_all_c1000_ms`, `01-scan-match/default/scan_infix_c1000_calls`, `01-scan-match/default/scan_infix_c1000_distinct`, `01-scan-match/default/scan_infix_c1000_ms`, `01-scan-match/default/scan_match_c10000_calls`, `01-scan-match/default/scan_match_c10000_distinct`, `01-scan-match/default/scan_match_c10000_ms`, `01-scan-match/default/scan_match_c1000_calls`, `01-scan-match/default/scan_match_c1000_distinct`, `01-scan-match/default/scan_match_c1000_ms`, `01-scan-match/default/sscan_match_c1000_calls`, `01-scan-match/default/sscan_match_c1000_distinct`, `01-scan-match/default/sscan_match_c1000_ms`, `01-scan-match/default/zscan_match_c1000_calls`, `01-scan-match/default/zscan_match_c1000_distinct`, `01-scan-match/default/zscan_match_c1000_ms`, `02-growth-ping/ex17m/dbsize`, `02-growth-ping/ex17m/load_s`, `02-growth-ping/ex17m/ping_max_ms`, `02-growth-ping/ex17m/ping_p99_ms`, `02-growth-ping/ex17m/pings`, `02-growth-ping/ex17m/pings_over_10ms`, `02-growth-ping/ex17m/rss_loaded_mib`, `02-growth-ping/ex17m/used_memory_mib`, `02-growth-ping/tokio/dbsize`, `02-growth-ping/tokio/load_s`, `02-growth-ping/tokio/ping_max_ms`, `02-growth-ping/tokio/ping_p99_ms`, `02-growth-ping/tokio/pings`, `02-growth-ping/tokio/pings_over_10ms`, `02-growth-ping/tokio/rss_loaded_mib`, `02-growth-ping/tokio/used_memory_mib`, `02-growth-ping/uring1/dbsize`, `02-growth-ping/uring1/load_s`, `02-growth-ping/uring1/ping_max_ms`, `02-growth-ping/uring1/ping_p99_ms`, `02-growth-ping/uring1/pings`, `02-growth-ping/uring1/pings_over_10ms`, `02-growth-ping/uring1/rss_loaded_mib`, `02-growth-ping/uring1/used_memory_mib`, `03-give-back/churn/delete_ms`, `03-give-back/churn/rss_after_15s_mib`, `03-give-back/churn/rss_after_1_5s_mib`, `03-give-back/churn/rss_after_5s_mib`, `03-give-back/churn/rss_loaded_mib`, `03-give-back/churn/rss_start_mib`, `03-give-back/churn/used_after_mib`, `03-give-back/churn/used_loaded_mib`, `03-give-back/hashdel/delete_ms`, `03-give-back/hashdel/rss_after_15s_mib`, `03-give-back/hashdel/rss_after_1_5s_mib`, `03-give-back/hashdel/rss_after_5s_mib`, `03-give-back/hashdel/rss_loaded_mib`, `03-give-back/hashdel/rss_start_mib`, `03-give-back/hashdel/used_after_mib`, `03-give-back/hashdel/used_loaded_mib`, `03-give-back/hdel/delete_ms`, `03-give-back/hdel/rss_after_15s_mib`, `03-give-back/hdel/rss_after_1_5s_mib`, `03-give-back/hdel/rss_after_5s_mib`, `03-give-back/hdel/rss_loaded_mib`, `03-give-back/hdel/rss_start_mib`, `03-give-back/hdel/used_after_mib`, `03-give-back/hdel/used_loaded_mib`, `04-long-commands/tokio/dbsize`, `04-long-commands/tokio/del_cmd_ms`, `04-long-commands/tokio/del_probes_stalled`, `04-long-commands/tokio/del_reply`, `04-long-commands/tokio/del_worst_ping_max_ms`, `04-long-commands/tokio/del_worst_ping_ms`, `04-long-commands/tokio/keys_cmd_ms`, `04-long-commands/tokio/keys_probes_stalled`, `04-long-commands/tokio/keys_reply`, `04-long-commands/tokio/keys_worst_ping_max_ms`, `04-long-commands/tokio/keys_worst_ping_ms`, `04-long-commands/tokio/scan_cmd_ms`, `04-long-commands/tokio/scan_probes_stalled`, `04-long-commands/tokio/scan_reply`, `04-long-commands/tokio/scan_worst_ping_max_ms`, `04-long-commands/tokio/scan_worst_ping_ms`, `04-long-commands/uring/dbsize`, `04-long-commands/uring/del_cmd_ms`, `04-long-commands/uring/del_least_worst_ping_ms`, `04-long-commands/uring/del_probes_stalled`, `04-long-commands/uring/del_reply`, `04-long-commands/uring/del_worst_ping_max_ms`, `04-long-commands/uring/del_worst_ping_ms`, `04-long-commands/uring/keys_cmd_ms`, `04-long-commands/uring/keys_least_worst_ping_ms`, `04-long-commands/uring/keys_probes_stalled`, `04-long-commands/uring/keys_reply`, `04-long-commands/uring/keys_worst_ping_max_ms`, `04-long-commands/uring/keys_worst_ping_ms`, `04-long-commands/uring/scan_cmd_ms`, `04-long-commands/uring/scan_least_worst_ping_ms`, `04-long-commands/uring/scan_probes_stalled`, `04-long-commands/uring/scan_reply`, `04-long-commands/uring/scan_worst_ping_max_ms`, `04-long-commands/uring/scan_worst_ping_ms`, `04-long-commands/uring1/dbsize`, `04-long-commands/uring1/del_cmd_ms`, `04-long-commands/uring1/del_get_over_10ms`, `04-long-commands/uring1/del_get_p999_ms`, `04-long-commands/uring1/del_get_worst_ms`, `04-long-commands/uring1/del_multi_cmd_ms`, `04-long-commands/uring1/del_multi_get_over_10ms`, `04-long-commands/uring1/del_multi_get_p999_ms`, `04-long-commands/uring1/del_multi_get_worst_ms`, `04-long-commands/uring1/del_multi_probes_stalled`, `04-long-commands/uring1/del_multi_reply`, `04-long-commands/uring1/del_multi_set_over_10ms`, `04-long-commands/uring1/del_multi_set_p999_ms`, `04-long-commands/uring1/del_multi_set_worst_ms`, `04-long-commands/uring1/del_multi_worst_ping_max_ms`, `04-long-commands/uring1/del_multi_worst_ping_ms`, `04-long-commands/uring1/del_probes_stalled`, `04-long-commands/uring1/del_reply`, `04-long-commands/uring1/del_set_over_10ms`, `04-long-commands/uring1/del_set_p999_ms`, `04-long-commands/uring1/del_set_worst_ms`, `04-long-commands/uring1/del_worst_ping_max_ms`, `04-long-commands/uring1/del_worst_ping_ms`, `04-long-commands/uring1/hgetall_cmd_ms`, `04-long-commands/uring1/hgetall_get_over_10ms`, `04-long-commands/uring1/hgetall_get_p999_ms`, `04-long-commands/uring1/hgetall_get_worst_ms`, `04-long-commands/uring1/hgetall_probes_stalled`, `04-long-commands/uring1/hgetall_reply`, `04-long-commands/uring1/hgetall_set_over_10ms`, `04-long-commands/uring1/hgetall_set_p999_ms`, `04-long-commands/uring1/hgetall_set_worst_ms`, `04-long-commands/uring1/hgetall_worst_ping_max_ms`, `04-long-commands/uring1/hgetall_worst_ping_ms`, `04-long-commands/uring1/keys_cmd_ms`, `04-long-commands/uring1/keys_get_over_10ms`, `04-long-commands/uring1/keys_get_p999_ms`, `04-long-commands/uring1/keys_get_worst_ms`, `04-long-commands/uring1/keys_probes_stalled`, `04-long-commands/uring1/keys_reply`, `04-long-commands/uring1/keys_set_over_10ms`, `04-long-commands/uring1/keys_set_p999_ms`, `04-long-commands/uring1/keys_set_worst_ms`, `04-long-commands/uring1/keys_worst_ping_max_ms`, `04-long-commands/uring1/keys_worst_ping_ms`, `04-long-commands/uring1/scan_cmd_ms`, `04-long-commands/uring1/scan_get_over_10ms`, `04-long-commands/uring1/scan_get_p999_ms`, `04-long-commands/uring1/scan_get_worst_ms`, `04-long-commands/uring1/scan_probes_stalled`, `04-long-commands/uring1/scan_reply`, `04-long-commands/uring1/scan_set_over_10ms`, `04-long-commands/uring1/scan_set_p999_ms`, `04-long-commands/uring1/scan_set_worst_ms`, `04-long-commands/uring1/scan_worst_ping_max_ms`, `04-long-commands/uring1/scan_worst_ping_ms`, `05-stream-memory/one1m/one_field_bytes_per_entry`, `05-stream-memory/one1m/one_field_load_s`, `05-stream-memory/one1m/one_field_rss_mib`, `05-stream-memory/one1m/one_field_used_mib`, `05-stream-memory/shapes/shared5_bytes_per_entry`, `05-stream-memory/shapes/shared5_load_s`, `05-stream-memory/shapes/unique5_bytes_per_entry`, `05-stream-memory/shapes/unique5_load_s`, `05-stream-memory/shapes/val200_bytes_per_entry`, `05-stream-memory/shapes/val200_load_s`, `05-stream-memory/shapes/xadd5_rps`, `05-stream-memory/shapes/xrange5_count10_rps`, `05-stream-memory/shapes/xrange_one_id_rps`, `06-stream-consumers/pel/pending_bytes_per_entry`, `06-stream-consumers/pel/xadd_other_stream_max_ms`, `06-stream-consumers/pel/xadd_other_stream_rps`, `06-stream-consumers/pel/xadd_polled_stream_max_ms`, `06-stream-consumers/pel/xadd_polled_stream_rps`, `06-stream-consumers/pel/xinfo_consumers_ms`, `06-stream-consumers/pel/xinfo_polls`, `06-stream-consumers/pel/xpending_c50_ms`, `06-stream-consumers/pel/xpending_summary_ms`, `06-stream-consumers/pel/xreadgroup_c50_history_ms`, `07-save-ping/tokio1/ping_during_save_max_ms`, `07-save-ping/tokio1/ping_during_save_ms`, `07-save-ping/tokio1/save_ms`, `08-ft-info/ftinfo/ft_info_polls_per_s`, `08-ft-info/ftinfo/ft_info_text_ms`, `08-ft-info/ftinfo/ft_info_vec_ms`, `08-ft-info/ftinfo/hset_vec_doc_rps`, `08-ft-info/ftinfo/populate_s`, `08-ft-info/ftinfo/set_rps_beside_ft_info`, `08-ft-info/ftinfo/vec_doc_bytes`, `09-vector-sets/bin_768_50k/bytes_per_vector`, `09-vector-sets/bin_768_50k/recall_at_10`, `09-vector-sets/bin_768_50k/vadd_per_s`, `09-vector-sets/bin_768_50k/vsim_qps`, `09-vector-sets/f32_768_10k/recall_at_10`, `09-vector-sets/f32_768_10k/vadd_per_s`, `09-vector-sets/f32_768_10k/vsim_p50_ms`, `09-vector-sets/f32_768_10k/vsim_qps`, `09-vector-sets/q8_768_10k/recall_at_10`, `09-vector-sets/q8_768_10k/vadd_per_s`, `09-vector-sets/q8_768_10k/vsim_p50_ms`, `09-vector-sets/q8_768_10k/vsim_qps`, `09-vector-sets/q8_768_50k/bytes_per_vector`, `09-vector-sets/q8_768_50k/recall_at_10`, `09-vector-sets/q8_768_50k/vadd_per_s`, `09-vector-sets/q8_768_50k/vsim_qps`, `10-redisvl/redisvl/checks_failed`, `10-redisvl/redisvl/checks_passed`, `10-redisvl/redisvl/lua_commands_sent`, `11-migrate-conns/migrate/keys_left_on_source`, `11-migrate-conns/migrate/keys_on_target`, `11-migrate-conns/migrate/migrate_ms`, `11-migrate-conns/migrate/target_connections`, `12-search-fanout/cluster3/peer_connections_max`, `12-search-fanout/cluster3/peer_kept_clients_max`, `12-search-fanout/cluster3/searches_per_s`, `12-search-fanout/cluster3/searches_wrong_count`, `13-cluster-reshard/reshard1000/cluster_check_failed`, `13-cluster-reshard/reshard1000/keys_after`, `13-cluster-reshard/reshard1000/keys_moved`, `13-cluster-reshard/reshard1000/load_s`, `13-cluster-reshard/reshard1000/reshard_s`, `14-sinter-big-small/default/1m_big_card`, `14-sinter-big-small/default/1m_sdiff_small_big_ms`, `14-sinter-big-small/default/1m_sdiff_small_big_reply`, `14-sinter-big-small/default/1m_sdiffstore_big_small_ms`, `14-sinter-big-small/default/1m_sdiffstore_big_small_reply`, `14-sinter-big-small/default/1m_sinter_big_small_ms`, `14-sinter-big-small/default/1m_sinter_big_small_reply`, `14-sinter-big-small/default/1m_sinter_small_big_ms`, `14-sinter-big-small/default/1m_sinter_small_big_reply`, `14-sinter-big-small/default/1m_sintercard_limit_ms`, `14-sinter-big-small/default/1m_sintercard_limit_reply`, `14-sinter-big-small/default/1m_sintercard_ms`, `14-sinter-big-small/default/1m_sintercard_reply`, `14-sinter-big-small/default/1m_sinterstore_ms`, `14-sinter-big-small/default/1m_sinterstore_reply`, `14-sinter-big-small/default/5m_big_card`, `14-sinter-big-small/default/5m_sdiff_small_big_ms`, `14-sinter-big-small/default/5m_sdiff_small_big_reply`, `14-sinter-big-small/default/5m_sdiffstore_big_small_ms`, `14-sinter-big-small/default/5m_sdiffstore_big_small_reply`, `14-sinter-big-small/default/5m_sinter_big_small_ms`, `14-sinter-big-small/default/5m_sinter_big_small_reply`, `14-sinter-big-small/default/5m_sinter_small_big_ms`, `14-sinter-big-small/default/5m_sinter_small_big_reply`, `14-sinter-big-small/default/5m_sintercard_limit_ms`, `14-sinter-big-small/default/5m_sintercard_limit_reply`, `14-sinter-big-small/default/5m_sintercard_ms`, `14-sinter-big-small/default/5m_sintercard_reply`, `14-sinter-big-small/default/5m_sinterstore_ms`, `14-sinter-big-small/default/5m_sinterstore_reply`, `14-sinter-big-small/n20m/20m_big_card`, `14-sinter-big-small/n20m/20m_sdiff_small_big_ms`, `14-sinter-big-small/n20m/20m_sdiff_small_big_reply`, `14-sinter-big-small/n20m/20m_sdiffstore_big_small_ms`, `14-sinter-big-small/n20m/20m_sdiffstore_big_small_reply`, `14-sinter-big-small/n20m/20m_sinter_big_small_ms`, `14-sinter-big-small/n20m/20m_sinter_big_small_reply`, `14-sinter-big-small/n20m/20m_sinter_small_big_ms`, `14-sinter-big-small/n20m/20m_sinter_small_big_reply`, `14-sinter-big-small/n20m/20m_sintercard_limit_ms`, `14-sinter-big-small/n20m/20m_sintercard_limit_reply`, `14-sinter-big-small/n20m/20m_sintercard_ms`, `14-sinter-big-small/n20m/20m_sintercard_reply`, `14-sinter-big-small/n20m/20m_sinterstore_ms`, `14-sinter-big-small/n20m/20m_sinterstore_reply`, `14-sinter-big-small/sunion/sunion_ms`, `14-sinter-big-small/sunion/sunion_reply`, `14-sinter-big-small/sunion/sunion_worst_sadd_ms`, `15-brpop-many-keys/c1000/blocked_after`, `15-brpop-many-keys/c1000/jobs_per_s`, `15-brpop-many-keys/c1000/lost`, `15-brpop-many-keys/c1000/ping_max_ms`, `15-brpop-many-keys/c1000/ping_p99_ms`, `15-brpop-many-keys/c1000x1/blocked_after`, `15-brpop-many-keys/c1000x1/jobs_per_s`, `15-brpop-many-keys/c1000x1/lost`, `15-brpop-many-keys/c1000x1/ping_max_ms`, `15-brpop-many-keys/c1000x1/ping_p99_ms`, `15-brpop-many-keys/c4000/blocked_after`, `15-brpop-many-keys/c4000/jobs_per_s`, `15-brpop-many-keys/c4000/lost`, `15-brpop-many-keys/c4000/ping_max_ms`, `15-brpop-many-keys/c4000/ping_p99_ms`, `16-random-sample/n100/bad_replies`, `16-random-sample/n100/hlen`, `16-random-sample/n100/hrandfield_10_us`, `16-random-sample/n100/hrandfield_10_wv_us`, `16-random-sample/n100/hrandfield_1_us`, `16-random-sample/n100/hrandfield_m10_us`, `16-random-sample/n100/hrandfield_m1_us`, `16-random-sample/n100/hrandfield_none_us`, `16-random-sample/n100/zcard`, `16-random-sample/n100/zrandmember_10_us`, `16-random-sample/n100/zrandmember_10_ws_us`, `16-random-sample/n100/zrandmember_1_us`, `16-random-sample/n100/zrandmember_m10_us`, `16-random-sample/n100/zrandmember_m1_us`, `16-random-sample/n100/zrandmember_none_us`, `16-random-sample/n10k/bad_replies`, `16-random-sample/n10k/hlen`, `16-random-sample/n10k/hrandfield_10_us`, `16-random-sample/n10k/hrandfield_10_wv_us`, `16-random-sample/n10k/hrandfield_1_us`, `16-random-sample/n10k/hrandfield_m10_us`, `16-random-sample/n10k/hrandfield_m1_us`, `16-random-sample/n10k/hrandfield_none_us`, `16-random-sample/n10k/zcard`, `16-random-sample/n10k/zrandmember_10_us`, `16-random-sample/n10k/zrandmember_10_ws_us`, `16-random-sample/n10k/zrandmember_1_us`, `16-random-sample/n10k/zrandmember_m10_us`, `16-random-sample/n10k/zrandmember_m1_us`, `16-random-sample/n10k/zrandmember_none_us`, `16-random-sample/n1m/bad_replies`, `16-random-sample/n1m/hlen`, `16-random-sample/n1m/hrandfield_10_us`, `16-random-sample/n1m/hrandfield_10_wv_us`, `16-random-sample/n1m/hrandfield_1_us`, `16-random-sample/n1m/hrandfield_m10_us`, `16-random-sample/n1m/hrandfield_m1_us`, `16-random-sample/n1m/hrandfield_none_us`, `16-random-sample/n1m/zcard`, `16-random-sample/n1m/zrandmember_10_us`, `16-random-sample/n1m/zrandmember_10_ws_us`, `16-random-sample/n1m/zrandmember_1_us`, `16-random-sample/n1m/zrandmember_m10_us`, `16-random-sample/n1m/zrandmember_m1_us`, `16-random-sample/n1m/zrandmember_none_us`, `17-set-memory/ints/bytes_per_member_10`, `17-set-memory/ints/bytes_per_member_100`, `17-set-memory/ints/bytes_per_member_1000`, `17-set-memory/ints/bytes_per_member_100000`, `17-set-memory/ints/bytes_per_member_1000000`, `17-set-memory/ints/bytes_per_member_3000000`, `17-set-memory/ints/bytes_per_member_3211264`, `17-set-memory/ints/bytes_per_member_3211265`, `17-set-memory/ints/encoding_10`, `17-set-memory/ints/encoding_100`, `17-set-memory/ints/encoding_1000`, `17-set-memory/ints/encoding_100000`, `17-set-memory/ints/encoding_1000000`, `17-set-memory/ints/encoding_3000000`, `17-set-memory/ints/encoding_3211264`, `17-set-memory/ints/encoding_3211265`, `17-set-memory/ints/load_1000000_s`, `17-set-memory/ints/load_100000_s`, `17-set-memory/ints/load_1000_s`, `17-set-memory/ints/load_100_s`, `17-set-memory/ints/load_10_s`, `17-set-memory/ints/load_3000000_s`, `17-set-memory/ints/load_3211264_s`, `17-set-memory/ints/load_3211265_s`, `17-set-memory/strings/bytes_per_member_10`, `17-set-memory/strings/bytes_per_member_100`, `17-set-memory/strings/bytes_per_member_1000`, `17-set-memory/strings/bytes_per_member_100000`, `17-set-memory/strings/bytes_per_member_1000000`, `17-set-memory/strings/bytes_per_member_3000000`, `17-set-memory/strings/bytes_per_member_3211264`, `17-set-memory/strings/bytes_per_member_3211265`, `17-set-memory/strings/encoding_10`, `17-set-memory/strings/encoding_100`, `17-set-memory/strings/encoding_1000`, `17-set-memory/strings/encoding_100000`, `17-set-memory/strings/encoding_1000000`, `17-set-memory/strings/encoding_3000000`, `17-set-memory/strings/encoding_3211264`, `17-set-memory/strings/encoding_3211265`, `17-set-memory/strings/load_1000000_s`, `17-set-memory/strings/load_100000_s`, `17-set-memory/strings/load_1000_s`, `17-set-memory/strings/load_100_s`, `17-set-memory/strings/load_10_s`, `17-set-memory/strings/load_3000000_s`, `17-set-memory/strings/load_3211264_s`, `17-set-memory/strings/load_3211265_s`, `18-mastodon-feed-fanout/default/bytes_per_member`, `18-mastodon-feed-fanout/default/feeds`, `18-mastodon-feed-fanout/default/ops_c200`, `18-mastodon-feed-fanout/default/ops_c500`, `18-mastodon-feed-fanout/default/ops_paced`, `18-mastodon-feed-fanout/default/p99_ms_c200`, `18-mastodon-feed-fanout/default/p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_c200`, `18-mastodon-feed-fanout/default/read_p50_ms_c500`, `18-mastodon-feed-fanout/default/read_p50_ms_paced`, `18-mastodon-feed-fanout/default/read_p99_ms_c200`, `18-mastodon-feed-fanout/default/read_p99_ms_c500`, `18-mastodon-feed-fanout/default/read_p99_ms_paced`, `18-mastodon-feed-fanout/default/used_memory_mib`, `19-hash-memory/plain/bytes_per_field_10`, `19-hash-memory/plain/bytes_per_field_100`, `19-hash-memory/plain/bytes_per_field_1000`, `19-hash-memory/plain/bytes_per_field_100000`, `19-hash-memory/plain/bytes_per_field_3000000`, `19-hash-memory/plain/bytes_per_field_3211264`, `19-hash-memory/plain/bytes_per_field_3211265`, `19-hash-memory/plain/encoding_10`, `19-hash-memory/plain/encoding_100`, `19-hash-memory/plain/encoding_1000`, `19-hash-memory/plain/encoding_100000`, `19-hash-memory/plain/encoding_3000000`, `19-hash-memory/plain/encoding_3211264`, `19-hash-memory/plain/encoding_3211265`, `19-hash-memory/plain/load_100000_s`, `19-hash-memory/plain/load_1000_s`, `19-hash-memory/plain/load_100_s`, `19-hash-memory/plain/load_10_s`, `19-hash-memory/plain/load_3000000_s`, `19-hash-memory/plain/load_3211264_s`, `19-hash-memory/plain/load_3211265_s`, `19-hash-memory/small-table/encoding_small_table`, `19-hash-memory/small-table/load_small_table_s`, `19-hash-memory/small-table/memory_usage_small_table`, `19-hash-memory/small-table/rss_per_key_small_table`, `19-hash-memory/small-table/used_per_key_small_table`, `19-hash-memory/ttl/bytes_per_field_10`, `19-hash-memory/ttl/bytes_per_field_100`, `19-hash-memory/ttl/bytes_per_field_1000`, `19-hash-memory/ttl/bytes_per_field_100000`, `19-hash-memory/ttl/bytes_per_field_3000000`, `19-hash-memory/ttl/bytes_per_field_3211264`, `19-hash-memory/ttl/bytes_per_field_3211265`, `19-hash-memory/ttl/encoding_10`, `19-hash-memory/ttl/encoding_100`, `19-hash-memory/ttl/encoding_1000`, `19-hash-memory/ttl/encoding_100000`, `19-hash-memory/ttl/encoding_3000000`, `19-hash-memory/ttl/encoding_3211264`, `19-hash-memory/ttl/encoding_3211265`, `19-hash-memory/ttl/load_100000_s`, `19-hash-memory/ttl/load_1000_s`, `19-hash-memory/ttl/load_100_s`, `19-hash-memory/ttl/load_10_s`, `19-hash-memory/ttl/load_3000000_s`, `19-hash-memory/ttl/load_3211264_s`, `19-hash-memory/ttl/load_3211265_s`, `20-envoy-ratelimit/default/keys_without_ttl`, `20-envoy-ratelimit/default/ops_c200`, `20-envoy-ratelimit/default/ops_c500`, `20-envoy-ratelimit/default/p99_ms_c200`, `20-envoy-ratelimit/default/p99_ms_c500`, `21-list-memory/packed/bytes_per_element_10`, `21-list-memory/packed/bytes_per_element_100`, `21-list-memory/packed/bytes_per_element_1000`, `21-list-memory/packed/bytes_per_element_100000`, `21-list-memory/packed/encoding_10`, `21-list-memory/packed/encoding_100`, `21-list-memory/packed/encoding_1000`, `21-list-memory/packed/encoding_100000`, `21-list-memory/packed/load_100000_s`, `21-list-memory/packed/load_1000_s`, `21-list-memory/packed/load_100_s`, `21-list-memory/packed/load_10_s`, `21-list-memory/plain/bytes_per_element_10`, `21-list-memory/plain/bytes_per_element_100`, `21-list-memory/plain/bytes_per_element_1000`, `21-list-memory/plain/bytes_per_element_100000`, `21-list-memory/plain/encoding_10`, `21-list-memory/plain/encoding_100`, `21-list-memory/plain/encoding_1000`, `21-list-memory/plain/encoding_100000`, `21-list-memory/plain/load_100000_s`, `21-list-memory/plain/load_1000_s`, `21-list-memory/plain/load_100_s`, `21-list-memory/plain/load_10_s`, `21-list-memory/queue/bullmq_200000_bytes_per_element`, `21-list-memory/queue/memory_usage_bullmq_200000`, `21-list-memory/queue/memory_usage_rotated_200000`, `21-list-memory/queue/memory_usage_sawtooth_low_1000000`, `21-list-memory/queue/rotated_200000_bytes_per_element`, `21-list-memory/queue/sawtooth_low_1000000_bytes_per_element`, `21-list-memory/short/bytes_per_element_10`, `21-list-memory/short/bytes_per_element_100`, `21-list-memory/short/bytes_per_element_1000`, `21-list-memory/short/bytes_per_element_100000`, `21-list-memory/short/encoding_10`, `21-list-memory/short/encoding_100`, `21-list-memory/short/encoding_1000`, `21-list-memory/short/encoding_100000`, `21-list-memory/short/load_100000_s`, `21-list-memory/short/load_1000_s`, `21-list-memory/short/load_100_s`, `21-list-memory/short/load_10_s`, `22-scan-large-count/t4/dbsize`, `22-scan-large-count/t4/ping_max_ms`, `22-scan-large-count/t4/ping_p99_ms`, `22-scan-large-count/t4/scan_call_us`, `22-scan-large-count/t4/scan_calls`, `22-scan-large-count/t4/scan_returned`, `22-scan-large-count/t4/scan_server_us`, `23-pubsub-pattern-fanout/channel/delivered_per_s`, `23-pubsub-pattern-fanout/channel/delivery_p99_ms`, `23-pubsub-pattern-fanout/channel/lost`, `23-pubsub-pattern-fanout/channel/published_per_s`, `23-pubsub-pattern-fanout/pattern/delivered_per_s`, `23-pubsub-pattern-fanout/pattern/delivery_p99_ms`, `23-pubsub-pattern-fanout/pattern/lost`, `23-pubsub-pattern-fanout/pattern/published_per_s`, `24-snapshot-size/coll-default/keys`, `24-snapshot-size/coll-default/load_ms`, `24-snapshot-size/coll-default/save_ms`, `24-snapshot-size/coll-default/snapshot_mb`, `24-snapshot-size/coll-yes/keys`, `24-snapshot-size/coll-yes/load_ms`, `24-snapshot-size/coll-yes/save_ms`, `24-snapshot-size/coll-yes/snapshot_mb`, `24-snapshot-size/issue-default/keys`, `24-snapshot-size/issue-default/load_ms`, `24-snapshot-size/issue-default/save_ms`, `24-snapshot-size/issue-default/snapshot_mb`, `24-snapshot-size/issue-yes/keys`, `24-snapshot-size/issue-yes/load_ms`, `24-snapshot-size/issue-yes/save_ms`, `24-snapshot-size/issue-yes/snapshot_mb`, `25-centrifuge-scripts-publish/publish/publish_8x16_per_s`, `25-centrifuge-scripts-publish/publish/publish_p16_per_s`, `25-centrifuge-scripts-publish/scripts/add_calls_per_s`, `25-centrifuge-scripts-publish/scripts/history_calls_per_s`, `26-vector-sets-ann/cohere768_100k/bytes_per_vector`, `26-vector-sets-ann/cohere768_100k/ef`, `26-vector-sets-ann/cohere768_100k/recall_at_10`, `26-vector-sets-ann/cohere768_100k/rss_per_vector`, `26-vector-sets-ann/cohere768_100k/vadd_per_s`, `26-vector-sets-ann/cohere768_100k/vsim_p99_ms_c1`, `26-vector-sets-ann/cohere768_100k/vsim_p99_ms_c100`, `26-vector-sets-ann/cohere768_100k/vsim_p99_ms_c16`, `26-vector-sets-ann/cohere768_100k/vsim_qps_c1`, `26-vector-sets-ann/cohere768_100k/vsim_qps_c100`, `26-vector-sets-ann/cohere768_100k/vsim_qps_c16`, `26-vector-sets-ann/glove100_100k/bytes_per_vector`, `26-vector-sets-ann/glove100_100k/ef`, `26-vector-sets-ann/glove100_100k/recall_at_10`, `26-vector-sets-ann/glove100_100k/rss_per_vector`, `26-vector-sets-ann/glove100_100k/vadd_per_s`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c1`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c100`, `26-vector-sets-ann/glove100_100k/vsim_p99_ms_c16`, `26-vector-sets-ann/glove100_100k/vsim_qps_c1`, `26-vector-sets-ann/glove100_100k/vsim_qps_c100`, `26-vector-sets-ann/glove100_100k/vsim_qps_c16`, `27-ratelimit-restarted/t2/checks_per_s_bg0k`, `27-ratelimit-restarted/t2/checks_per_s_bg100k`, `27-ratelimit-restarted/t2/checks_per_s_bg50k`, `27-ratelimit-restarted/t2/p99_ms_bg0k`, `27-ratelimit-restarted/t2/p99_ms_bg100k`, `27-ratelimit-restarted/t2/p99_ms_bg50k`, `27-ratelimit-restarted/t2/set_p100_per_s`, `27-ratelimit-restarted/t2/set_p16_per_s`, `28-ft-hnsw/beside/getset_ops_beside_build`, `28-ft-hnsw/beside/getset_p99_ms_beside_build`, `28-ft-hnsw/beside/ingest_docs_per_s_beside`, `28-ft-hnsw/beside/knn_p50_ms_beside_ingest`, `28-ft-hnsw/pipeline-n3/acked_docs_per_s`, `28-ft-hnsw/pipeline-n3/build_docs_per_s`, `28-ft-hnsw/pipeline-n3/knn_p99_ms_ef100`, `28-ft-hnsw/pipeline-n3/knn_qps_ef100`, `28-ft-hnsw/pipeline-n3/knn_recall_at_10`, `28-ft-hnsw/pipeline-n3/rss_per_doc`, `28-ft-hnsw/pipeline/acked_docs_per_s`, `28-ft-hnsw/pipeline/build_docs_per_s`, `28-ft-hnsw/pipeline/knn_p99_ms_ef100`, `28-ft-hnsw/pipeline/knn_qps_ef100`, `28-ft-hnsw/pipeline/knn_recall_at_10`, `28-ft-hnsw/pipeline/rss_per_doc`, `30-script-call-cost/scripts/lock_calls_per_s`, `30-script-call-cost/scripts/lock_cpu_us_per_call`, `30-script-call-cost/scripts/lock_tag_calls_per_s`, `30-script-call-cost/scripts/lock_tag_cpu_us_per_call`, `30-script-call-cost/scripts/return1_calls_per_s`, `30-script-call-cost/scripts/return1_cpu_us_per_call`, `30-script-call-cost/scripts/return1_tag_calls_per_s`, `30-script-call-cost/scripts/return1_tag_cpu_us_per_call`, `30-script-call-cost/scripts/tyk_calls_per_s`, `30-script-call-cost/scripts/tyk_cpu_us_per_call`, `30-script-call-cost/scripts/tyk_tag_calls_per_s`, `30-script-call-cost/scripts/tyk_tag_cpu_us_per_call`, `31-zset-memory/float/bytes_per_member_10`, `31-zset-memory/float/bytes_per_member_100`, `31-zset-memory/float/bytes_per_member_1000`, `31-zset-memory/float/bytes_per_member_100000`, `31-zset-memory/float/bytes_per_member_128`, `31-zset-memory/float/bytes_per_member_129`, `31-zset-memory/float/bytes_per_member_3000000`, `31-zset-memory/float/encoding_10`, `31-zset-memory/float/encoding_100`, `31-zset-memory/float/encoding_1000`, `31-zset-memory/float/encoding_100000`, `31-zset-memory/float/encoding_128`, `31-zset-memory/float/encoding_129`, `31-zset-memory/float/encoding_3000000`, `31-zset-memory/float/load_100000_s`, `31-zset-memory/float/load_1000_s`, `31-zset-memory/float/load_100_s`, `31-zset-memory/float/load_10_s`, `31-zset-memory/float/load_128_s`, `31-zset-memory/float/load_129_s`, `31-zset-memory/float/load_3000000_s`, `31-zset-memory/int/bytes_per_member_10`, `31-zset-memory/int/bytes_per_member_100`, `31-zset-memory/int/bytes_per_member_1000`, `31-zset-memory/int/bytes_per_member_100000`, `31-zset-memory/int/bytes_per_member_128`, `31-zset-memory/int/bytes_per_member_129`, `31-zset-memory/int/bytes_per_member_3000000`, `31-zset-memory/int/encoding_10`, `31-zset-memory/int/encoding_100`, `31-zset-memory/int/encoding_1000`, `31-zset-memory/int/encoding_100000`, `31-zset-memory/int/encoding_128`, `31-zset-memory/int/encoding_129`, `31-zset-memory/int/encoding_3000000`, `31-zset-memory/int/load_100000_s`, `31-zset-memory/int/load_1000_s`, `31-zset-memory/int/load_100_s`, `31-zset-memory/int/load_10_s`, `31-zset-memory/int/load_128_s`, `31-zset-memory/int/load_129_s`, `31-zset-memory/int/load_3000000_s`, `32-default-threads/shared/default_threads`, `32-default-threads/shared/get_c50_rps_best`, `32-default-threads/shared/get_c50_rps_best_threads`, `32-default-threads/shared/get_c50_rps_default`, `32-default-threads/shared/get_c50_rps_default_vs_best`, `32-default-threads/shared/pubsub_lost`, `32-default-threads/shared/pubsub_per_s_best`, `32-default-threads/shared/pubsub_per_s_best_threads`, `32-default-threads/shared/pubsub_per_s_default`, `32-default-threads/shared/pubsub_per_s_default_vs_best`, `32-default-threads/shared/set_p16_rps_best`, `32-default-threads/shared/set_p16_rps_best_threads`, `32-default-threads/shared/set_p16_rps_default`, `32-default-threads/shared/set_p16_rps_default_vs_best`, `32-default-threads/shared/xadd5_rps_best`, `32-default-threads/shared/xadd5_rps_best_threads`, `32-default-threads/shared/xadd5_rps_default`, `32-default-threads/shared/xadd5_rps_default_vs_best`, `33-ft-aggregate-groupby/docs2m/avg_groups`, `33-ft-aggregate-groupby/docs2m/avg_ms`, `33-ft-aggregate-groupby/docs2m/bytes_per_doc`, `33-ft-aggregate-groupby/docs2m/count_groups`, `33-ft-aggregate-groupby/docs2m/count_ms`, `33-ft-aggregate-groupby/docs2m/filtered_groups`, `33-ft-aggregate-groupby/docs2m/filtered_ms`, `33-ft-aggregate-groupby/docs2m/load_s`, `33-ft-aggregate-groupby/docs2m/postings_ids_mib`, `33-ft-aggregate-groupby/docs2m/postings_numeric_mib`, `33-ft-aggregate-groupby/docs2m/postings_tag_mib`, `33-ft-aggregate-groupby/docs2m/rss_loaded_mib`, `33-ft-aggregate-groupby/docs2m/rss_peak_load_mib`, `33-ft-aggregate-groupby/docs2m/rss_peak_mib`, `33-ft-aggregate-groupby/docs2m/text_docs_mib`, `33-ft-aggregate-groupby/docs2m/text_postings_mib`, `33-ft-aggregate-groupby/docs2m/text_terms_mib`, `33-ft-aggregate-groupby/docs2m/used_memory_mib`, `34-kong-ratelimit/default/eval_plain_keys_without_ttl`, `34-kong-ratelimit/default/eval_plain_ops_c200`, `34-kong-ratelimit/default/eval_plain_ops_c500`, `34-kong-ratelimit/default/eval_plain_p99_ms_c200`, `34-kong-ratelimit/default/eval_plain_p99_ms_c500`, `34-kong-ratelimit/default/eval_tag_keys_without_ttl`, `34-kong-ratelimit/default/eval_tag_ops_c200`, `34-kong-ratelimit/default/eval_tag_ops_c500`, `34-kong-ratelimit/default/eval_tag_p99_ms_c200`, `34-kong-ratelimit/default/eval_tag_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_plain_ops_c200`, `34-kong-ratelimit/default/evalsha_plain_ops_c500`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/default/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/default/evalsha_tag_ops_c200`, `34-kong-ratelimit/default/evalsha_tag_ops_c500`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/default/evalsha_tag_p99_ms_c500`, `34-kong-ratelimit/serial/eval_plain_keys_without_ttl`, `34-kong-ratelimit/serial/eval_plain_ops_c200`, `34-kong-ratelimit/serial/eval_plain_ops_c500`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c200`, `34-kong-ratelimit/serial/eval_plain_p99_ms_c500`, `34-kong-ratelimit/serial/eval_tag_keys_without_ttl`, `34-kong-ratelimit/serial/eval_tag_ops_c200`, `34-kong-ratelimit/serial/eval_tag_ops_c500`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c200`, `34-kong-ratelimit/serial/eval_tag_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_plain_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_plain_ops_c200`, `34-kong-ratelimit/serial/evalsha_plain_ops_c500`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_plain_p99_ms_c500`, `34-kong-ratelimit/serial/evalsha_tag_keys_without_ttl`, `34-kong-ratelimit/serial/evalsha_tag_ops_c200`, `34-kong-ratelimit/serial/evalsha_tag_ops_c500`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c200`, `34-kong-ratelimit/serial/evalsha_tag_p99_ms_c500`, `35-tokio-pipelined-reads/tokio/set_1k_p16_per_s`, `35-tokio-pipelined-reads/tokio/set_4k_p32_per_s`, `35-tokio-pipelined-reads/tokio/small_rcvbuf_pipeline_ok`, `35-tokio-pipelined-reads/tokio/small_rcvbuf_pipeline_s`, `36-litellm-ratelimit/default/keys_without_ttl`, `36-litellm-ratelimit/default/parallel_key_team_ops_c200`, `36-litellm-ratelimit/default/parallel_key_team_ops_c500`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/parallel_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/request_mix_ops_c200`, `36-litellm-ratelimit/default/request_mix_ops_c500`, `36-litellm-ratelimit/default/request_mix_p99_ms_c200`, `36-litellm-ratelimit/default/request_mix_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_ops_c200`, `36-litellm-ratelimit/default/rpm_key_ops_c500`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_p99_ms_c500`, `36-litellm-ratelimit/default/rpm_key_team_ops_c200`, `36-litellm-ratelimit/default/rpm_key_team_ops_c500`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/rpm_key_team_p99_ms_c500`, `36-litellm-ratelimit/default/tpm_key_team_ops_c200`, `36-litellm-ratelimit/default/tpm_key_team_ops_c500`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c200`, `36-litellm-ratelimit/default/tpm_key_team_p99_ms_c500`, `37-zrandmember-by-count/n100k/bad_replies`, `37-zrandmember-by-count/n100k/c1000_srv_us`, `37-zrandmember-by-count/n100k/c1000_us`, `37-zrandmember-by-count/n100k/c1000_ws_srv_us`, `37-zrandmember-by-count/n100k/c1000_ws_us`, `37-zrandmember-by-count/n100k/c10_srv_us`, `37-zrandmember-by-count/n100k/c10_us`, `37-zrandmember-by-count/n100k/c10_ws_srv_us`, `37-zrandmember-by-count/n100k/c10_ws_us`, `37-zrandmember-by-count/n100k/c1_srv_us`, `37-zrandmember-by-count/n100k/c1_us`, `37-zrandmember-by-count/n100k/c1_ws_srv_us`, `37-zrandmember-by-count/n100k/c1_ws_us`, `37-zrandmember-by-count/n100k/m1000_srv_us`, `37-zrandmember-by-count/n100k/m1000_us`, `37-zrandmember-by-count/n100k/m1000_ws_srv_us`, `37-zrandmember-by-count/n100k/m1000_ws_us`, `37-zrandmember-by-count/n100k/m10_srv_us`, `37-zrandmember-by-count/n100k/m10_us`, `37-zrandmember-by-count/n100k/m10_ws_srv_us`, `37-zrandmember-by-count/n100k/m10_ws_us`, `37-zrandmember-by-count/n100k/none_srv_us`, `37-zrandmember-by-count/n100k/none_us`, `37-zrandmember-by-count/n100k/zcard`, `37-zrandmember-by-count/n1k/bad_replies`, `37-zrandmember-by-count/n1k/c1000_srv_us`, `37-zrandmember-by-count/n1k/c1000_us`, `37-zrandmember-by-count/n1k/c1000_ws_srv_us`, `37-zrandmember-by-count/n1k/c1000_ws_us`, `37-zrandmember-by-count/n1k/c10_srv_us`, `37-zrandmember-by-count/n1k/c10_us`, `37-zrandmember-by-count/n1k/c10_ws_srv_us`, `37-zrandmember-by-count/n1k/c10_ws_us`, `37-zrandmember-by-count/n1k/c1_srv_us`, `37-zrandmember-by-count/n1k/c1_us`, `37-zrandmember-by-count/n1k/c1_ws_srv_us`, `37-zrandmember-by-count/n1k/c1_ws_us`, `37-zrandmember-by-count/n1k/m1000_srv_us`, `37-zrandmember-by-count/n1k/m1000_us`, `37-zrandmember-by-count/n1k/m1000_ws_srv_us`, `37-zrandmember-by-count/n1k/m1000_ws_us`, `37-zrandmember-by-count/n1k/m10_srv_us`, `37-zrandmember-by-count/n1k/m10_us`, `37-zrandmember-by-count/n1k/m10_ws_srv_us`, `37-zrandmember-by-count/n1k/m10_ws_us`, `37-zrandmember-by-count/n1k/none_srv_us`, `37-zrandmember-by-count/n1k/none_us`, `37-zrandmember-by-count/n1k/zcard`, `37-zrandmember-by-count/n1m/bad_replies`, `37-zrandmember-by-count/n1m/c1000_srv_us`, `37-zrandmember-by-count/n1m/c1000_us`, `37-zrandmember-by-count/n1m/c1000_ws_srv_us`, `37-zrandmember-by-count/n1m/c1000_ws_us`, `37-zrandmember-by-count/n1m/c10_srv_us`, `37-zrandmember-by-count/n1m/c10_us`, `37-zrandmember-by-count/n1m/c10_ws_srv_us`, `37-zrandmember-by-count/n1m/c10_ws_us`, `37-zrandmember-by-count/n1m/c1_srv_us`, `37-zrandmember-by-count/n1m/c1_us`, `37-zrandmember-by-count/n1m/c1_ws_srv_us`, `37-zrandmember-by-count/n1m/c1_ws_us`, `37-zrandmember-by-count/n1m/m1000_srv_us`, `37-zrandmember-by-count/n1m/m1000_us`, `37-zrandmember-by-count/n1m/m1000_ws_srv_us`, `37-zrandmember-by-count/n1m/m1000_ws_us`, `37-zrandmember-by-count/n1m/m10_srv_us`, `37-zrandmember-by-count/n1m/m10_us`, `37-zrandmember-by-count/n1m/m10_ws_srv_us`, `37-zrandmember-by-count/n1m/m10_ws_us`, `37-zrandmember-by-count/n1m/none_srv_us`, `37-zrandmember-by-count/n1m/none_us`, `37-zrandmember-by-count/n1m/zcard`, `38-centrifuge-history/default/list_add_many_per_s`, `38-centrifuge-history/default/list_add_one_per_s`, `38-centrifuge-history/default/list_read_many_per_s`, `38-centrifuge-history/default/list_read_one_per_s`, `38-centrifuge-history/default/stream_add_many_per_s`, `38-centrifuge-history/default/stream_add_one_per_s`, `38-centrifuge-history/default/xrange_many_per_s`, `38-centrifuge-history/default/xrange_one_per_s`, `38-centrifuge-history/default/xrevrange_many_per_s`, `38-centrifuge-history/default/xrevrange_one_per_s`, `38-centrifuge-history/threads4/list_add_many_per_s`, `38-centrifuge-history/threads4/list_add_one_per_s`, `38-centrifuge-history/threads4/list_read_many_per_s`, `38-centrifuge-history/threads4/list_read_one_per_s`, `38-centrifuge-history/threads4/stream_add_many_per_s`, `38-centrifuge-history/threads4/stream_add_one_per_s`, `38-centrifuge-history/threads4/xrange_many_per_s`, `38-centrifuge-history/threads4/xrange_one_per_s`, `38-centrifuge-history/threads4/xrevrange_many_per_s`, `38-centrifuge-history/threads4/xrevrange_one_per_s`, `39-bgsave-strings/mixed/bgsave_ok`, `39-bgsave-strings/mixed/bgsave_s`, `39-bgsave-strings/mixed/fits_1_5gib`, `39-bgsave-strings/mixed/idle_mib`, `39-bgsave-strings/mixed/peak_mib`, `39-bgsave-strings/mixed/peak_x_idle`, `39-bgsave-strings/mixed/writes`, `39-bgsave-strings/small64/bgsave_ok`, `39-bgsave-strings/small64/bgsave_s`, `39-bgsave-strings/small64/fits_1_5gib`, `39-bgsave-strings/small64/idle_mib`, `39-bgsave-strings/small64/peak_mib`, `39-bgsave-strings/small64/peak_x_idle`, `39-bgsave-strings/small64/writes`, `40-wp-object-cache/d2048/bytes_per_key`, `40-wp-object-cache/d2048/get_p50_ms`, `40-wp-object-cache/d2048/get_p99_ms`, `40-wp-object-cache/d2048/get_rps`, `40-wp-object-cache/d2048/keys`, `40-wp-object-cache/d2048/rss_mib`, `40-wp-object-cache/d2048/set_p50_ms`, `40-wp-object-cache/d2048/set_p99_ms`, `40-wp-object-cache/d2048/set_rps`, `40-wp-object-cache/d2048/used_memory_mib`, `40-wp-object-cache/d512/bytes_per_key`, `40-wp-object-cache/d512/get_p50_ms`, `40-wp-object-cache/d512/get_p99_ms`, `40-wp-object-cache/d512/get_rps`, `40-wp-object-cache/d512/keys`, `40-wp-object-cache/d512/rss_mib`, `40-wp-object-cache/d512/set_p50_ms`, `40-wp-object-cache/d512/set_p99_ms`, `40-wp-object-cache/d512/set_rps`, `40-wp-object-cache/d512/used_memory_mib`, `41-ft-hnsw-vs-redis/d384/build_docs_per_s`, `41-ft-hnsw-vs-redis/d384/narrow_default_qps`, `41-ft-hnsw-vs-redis/d384/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_default_qps`, `41-ft-hnsw-vs-redis/d384/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef100_qps`, `41-ft-hnsw-vs-redis/d384/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef200_qps`, `41-ft-hnsw-vs-redis/d384/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d384/none_ef50_qps`, `41-ft-hnsw-vs-redis/d384/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d384/peak_rss_mib`, `41-ft-hnsw-vs-redis/d384/wide_default_qps`, `41-ft-hnsw-vs-redis/d384/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d384/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d384/wide_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/build_docs_per_s`, `41-ft-hnsw-vs-redis/d64/knn_max_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/knn_p99_ms_beside_writes`, `41-ft-hnsw-vs-redis/d64/narrow_default_qps`, `41-ft-hnsw-vs-redis/d64/narrow_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_default_qps`, `41-ft-hnsw-vs-redis/d64/none_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef100_qps`, `41-ft-hnsw-vs-redis/d64/none_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef200_qps`, `41-ft-hnsw-vs-redis/d64/none_ef200_recall_at_10`, `41-ft-hnsw-vs-redis/d64/none_ef50_qps`, `41-ft-hnsw-vs-redis/d64/none_ef50_recall_at_10`, `41-ft-hnsw-vs-redis/d64/peak_rss_mib`, `41-ft-hnsw-vs-redis/d64/wide_default_qps`, `41-ft-hnsw-vs-redis/d64/wide_default_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef100_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef100_recall_at_10`, `41-ft-hnsw-vs-redis/d64/wide_ef50_qps`, `41-ft-hnsw-vs-redis/d64/wide_ef50_recall_at_10`, `45-json-embedding-memory/flat/bytes_per_doc`, `45-json-embedding-memory/flat/get_same`, `45-json-embedding-memory/flat/json_debug_memory_embedding`, `45-json-embedding-memory/flat/knn_hits`, `45-json-embedding-memory/flat/load_s`, `45-json-embedding-memory/flat/memory_usage_per_doc`, `45-json-embedding-memory/flat/peak_per_doc`, `45-json-embedding-memory/flat/rss_per_doc`, `45-json-embedding-memory/hnsw/bytes_per_doc`, `45-json-embedding-memory/hnsw/get_same`, `45-json-embedding-memory/hnsw/json_debug_memory_embedding`, `45-json-embedding-memory/hnsw/knn_hits`, `45-json-embedding-memory/hnsw/load_s`, `45-json-embedding-memory/hnsw/memory_usage_per_doc`, `45-json-embedding-memory/hnsw/peak_per_doc`, `45-json-embedding-memory/hnsw/rss_per_doc`, `45-json-embedding-memory/plain/bytes_per_doc`, `45-json-embedding-memory/plain/get_same`, `45-json-embedding-memory/plain/json_debug_memory_embedding`, `45-json-embedding-memory/plain/load_s`, `45-json-embedding-memory/plain/memory_usage_per_doc`, `45-json-embedding-memory/plain/number_forms_kept`, `45-json-embedding-memory/plain/peak_per_doc`, `45-json-embedding-memory/plain/rss_per_doc`, `47-bgsave-collections/hash/bgsave_ok`, `47-bgsave-collections/hash/bgsave_s`, `47-bgsave-collections/hash/cgroup_growth_mib`, `47-bgsave-collections/hash/dirty_peak_mib`, `47-bgsave-collections/hash/dump_mib`, `47-bgsave-collections/hash/growth_mib`, `47-bgsave-collections/hash/idle_mib`, `47-bgsave-collections/hash/peak_mib`, `47-bgsave-collections/hash/peak_x_idle`, `47-bgsave-collections/hash/worst_write_ms`, `47-bgsave-collections/hash/writes`, `47-bgsave-collections/zset/bgsave_ok`, `47-bgsave-collections/zset/bgsave_s`, `47-bgsave-collections/zset/cgroup_growth_mib`, `47-bgsave-collections/zset/dirty_peak_mib`, `47-bgsave-collections/zset/dump_mib`, `47-bgsave-collections/zset/growth_mib`, `47-bgsave-collections/zset/idle_mib`, `47-bgsave-collections/zset/peak_mib`, `47-bgsave-collections/zset/peak_x_idle`, `47-bgsave-collections/zset/worst_write_ms`, `47-bgsave-collections/zset/writes`, `48-zset-rank-range/n100k/bad_replies`, `48-zset-rank-range/n100k/zadd_new_srv_us`, `48-zset-rank-range/n100k/zcard`, `48-zset-rank-range/n100k/zcard_after`, `48-zset-rank-range/n100k/zcount_srv_us`, `48-zset-rank-range/n100k/zcount_us`, `48-zset-rank-range/n100k/zincrby_move_srv_us`, `48-zset-rank-range/n100k/zrange_deep_srv_us`, `48-zset-rank-range/n100k/zrange_deep_us`, `48-zset-rank-range/n100k/zrangebyscore_10_srv_us`, `48-zset-rank-range/n100k/zrangebyscore_10_us`, `48-zset-rank-range/n100k/zrangebyscore_off_srv_us`, `48-zset-rank-range/n100k/zrangebyscore_off_us`, `48-zset-rank-range/n100k/zrank_srv_us`, `48-zset-rank-range/n100k/zrank_us`, `48-zset-rank-range/n100k/zrem_srv_us`, `48-zset-rank-range/n100k/zrevrank_srv_us`, `48-zset-rank-range/n100k/zrevrank_us`, `48-zset-rank-range/n1k/bad_replies`, `48-zset-rank-range/n1k/zadd_new_srv_us`, `48-zset-rank-range/n1k/zcard`, `48-zset-rank-range/n1k/zcard_after`, `48-zset-rank-range/n1k/zcount_srv_us`, `48-zset-rank-range/n1k/zcount_us`, `48-zset-rank-range/n1k/zincrby_move_srv_us`, `48-zset-rank-range/n1k/zrange_deep_srv_us`, `48-zset-rank-range/n1k/zrange_deep_us`, `48-zset-rank-range/n1k/zrangebyscore_10_srv_us`, `48-zset-rank-range/n1k/zrangebyscore_10_us`, `48-zset-rank-range/n1k/zrangebyscore_off_srv_us`, `48-zset-rank-range/n1k/zrangebyscore_off_us`, `48-zset-rank-range/n1k/zrank_srv_us`, `48-zset-rank-range/n1k/zrank_us`, `48-zset-rank-range/n1k/zrem_srv_us`, `48-zset-rank-range/n1k/zrevrank_srv_us`, `48-zset-rank-range/n1k/zrevrank_us`, `48-zset-rank-range/n1m/bad_replies`, `48-zset-rank-range/n1m/zadd_new_srv_us`, `48-zset-rank-range/n1m/zcard`, `48-zset-rank-range/n1m/zcard_after`, `48-zset-rank-range/n1m/zcount_srv_us`, `48-zset-rank-range/n1m/zcount_us`, `48-zset-rank-range/n1m/zincrby_move_srv_us`, `48-zset-rank-range/n1m/zrange_deep_srv_us`, `48-zset-rank-range/n1m/zrange_deep_us`, `48-zset-rank-range/n1m/zrangebyscore_10_srv_us`, `48-zset-rank-range/n1m/zrangebyscore_10_us`, `48-zset-rank-range/n1m/zrangebyscore_off_srv_us`, `48-zset-rank-range/n1m/zrangebyscore_off_us`, `48-zset-rank-range/n1m/zrank_srv_us`, `48-zset-rank-range/n1m/zrank_us`, `48-zset-rank-range/n1m/zrem_srv_us`, `48-zset-rank-range/n1m/zrevrank_srv_us`, `48-zset-rank-range/n1m/zrevrank_us`, `52-small-lists-memory/load-batch/list_len`, `52-small-lists-memory/load-batch/push_s`, `52-small-lists-memory/load-batch/rss_per_element`, `52-small-lists-memory/load-batch/usage_one`, `52-small-lists-memory/load-batch/used_per_element`, `52-small-lists-memory/load/list_len`, `52-small-lists-memory/load/push_s`, `52-small-lists-memory/load/rss_per_element`, `52-small-lists-memory/load/usage_one`, `52-small-lists-memory/load/used_per_element`, `52-small-lists-memory/size32/list_len`, `52-small-lists-memory/size32/push_s`, `52-small-lists-memory/size32/rss_per_element`, `52-small-lists-memory/size32/usage_one`, `52-small-lists-memory/size32/used_per_element`, `52-small-lists-memory/size64/list_len`, `52-small-lists-memory/size64/push_s`, `52-small-lists-memory/size64/rss_per_element`, `52-small-lists-memory/size64/usage_one`, `52-small-lists-memory/size64/used_per_element`, `52-small-lists-memory/timeline/list_len`, `52-small-lists-memory/timeline/push_s`, `52-small-lists-memory/timeline/rss_per_element`, `52-small-lists-memory/timeline/usage_one`, `52-small-lists-memory/timeline/used_per_element`, `52-small-lists-memory/tiny/list_len`, `52-small-lists-memory/tiny/push_s`, `52-small-lists-memory/tiny/rss_per_element`, `52-small-lists-memory/tiny/usage_one`, `52-small-lists-memory/tiny/used_per_element`, `53-large-string-writes/s64m/append_1k_srv_us`, `53-large-string-writes/s64m/append_1k_strlen`, `53-large-string-writes/s64m/append_1k_us`, `53-large-string-writes/s64m/append_3b_srv_us`, `53-large-string-writes/s64m/append_3b_strlen`, `53-large-string-writes/s64m/append_3b_us`, `53-large-string-writes/s64m/bad_replies`, `53-large-string-writes/s64m/bitfield_get_srv_us`, `53-large-string-writes/s64m/bitfield_get_us`, `53-large-string-writes/s64m/setbit_change_srv_us`, `53-large-string-writes/s64m/setbit_change_us`, `53-large-string-writes/s64m/setbit_noop_srv_us`, `53-large-string-writes/s64m/setbit_noop_us`, `53-large-string-writes/s64m/setrange_gap_srv_us`, `53-large-string-writes/s64m/setrange_gap_strlen`, `53-large-string-writes/s64m/setrange_gap_us`, `53-large-string-writes/s64m/setrange_grow_srv_us`, `53-large-string-writes/s64m/setrange_grow_strlen`, `53-large-string-writes/s64m/setrange_grow_us`, `55-idle-connection-memory/tokio-idle/clients`, `55-idle-connection-memory/tokio-idle/open_s`, `55-idle-connection-memory/tokio-idle/rss_per_conn`, `55-idle-connection-memory/tokio-idle/used_per_conn`, `55-idle-connection-memory/tokio-ping/clients`, `55-idle-connection-memory/tokio-ping/open_s`, `55-idle-connection-memory/tokio-ping/rss_per_conn`, `55-idle-connection-memory/tokio-ping/used_per_conn`, `55-idle-connection-memory/uring-idle/clients`, `55-idle-connection-memory/uring-idle/open_s`, `55-idle-connection-memory/uring-idle/rss_per_conn`, `55-idle-connection-memory/uring-idle/used_per_conn`, `55-idle-connection-memory/uring-ping/clients`, `55-idle-connection-memory/uring-ping/open_s`, `55-idle-connection-memory/uring-ping/rss_per_conn`, `55-idle-connection-memory/uring-ping/used_per_conn`, `57-xinfo-stream-nodes/per-node/radix_tree_keys`, `57-xinfo-stream-nodes/per-node/xadd_alone_avg_ms`, `57-xinfo-stream-nodes/per-node/xadd_alone_max_ms`, `57-xinfo-stream-nodes/per-node/xadd_alone_p99_ms`, `57-xinfo-stream-nodes/per-node/xadd_beside_avg_ms`, `57-xinfo-stream-nodes/per-node/xadd_beside_max_ms`, `57-xinfo-stream-nodes/per-node/xadd_beside_p99_ms`, `57-xinfo-stream-nodes/per-node/xinfo_avg_ms`, `57-xinfo-stream-nodes/per-node/xinfo_beside_avg_ms`, `57-xinfo-stream-nodes/per-node/xinfo_beside_calls`, `57-xinfo-stream-nodes/per-node/xinfo_p99_ms`, `57-xinfo-stream-nodes/per-node/xinfo_srv_us`, `57-xinfo-stream-nodes/s1m/radix_tree_keys`, `57-xinfo-stream-nodes/s1m/xadd_alone_avg_ms`, `57-xinfo-stream-nodes/s1m/xadd_alone_max_ms`, `57-xinfo-stream-nodes/s1m/xadd_alone_p99_ms`, `57-xinfo-stream-nodes/s1m/xadd_beside_avg_ms`, `57-xinfo-stream-nodes/s1m/xadd_beside_max_ms`, `57-xinfo-stream-nodes/s1m/xadd_beside_p99_ms`, `57-xinfo-stream-nodes/s1m/xinfo_avg_ms`, `57-xinfo-stream-nodes/s1m/xinfo_beside_avg_ms`, `57-xinfo-stream-nodes/s1m/xinfo_beside_calls`, `57-xinfo-stream-nodes/s1m/xinfo_p99_ms`, `57-xinfo-stream-nodes/s1m/xinfo_srv_us`, `58-rss-per-key/10k-4k/rss_mb`, `58-rss-per-key/10k-4k/rss_over_used`, `58-rss-per-key/10k-4k/used_mb`, `58-rss-per-key/10k-mixed-conns/rss_mb`, `58-rss-per-key/10k-mixed-conns/rss_over_used`, `58-rss-per-key/10k-mixed-conns/used_mb`, `58-rss-per-key/10k-mixed/rss_mb`, `58-rss-per-key/10k-mixed/rss_over_used`, `58-rss-per-key/10k-mixed/used_mb`, `58-rss-per-key/200k-4k/rss_mb`, `58-rss-per-key/200k-4k/rss_over_used`, `58-rss-per-key/200k-4k/used_mb`, `58-rss-per-key/50k-4k/rss_mb`, `58-rss-per-key/50k-4k/rss_over_used`, `58-rss-per-key/50k-4k/used_mb`, `58-rss-per-key/full-10k-4k/rss_mb`, `58-rss-per-key/full-10k-4k/rss_over_used`, `58-rss-per-key/full-10k-4k/used_mb`, `58-rss-per-key/full-10k-mixed-conns/rss_mb`, `58-rss-per-key/full-10k-mixed-conns/rss_over_used`, `58-rss-per-key/full-10k-mixed-conns/used_mb`, `58-rss-per-key/full-10k-mixed/rss_mb`, `58-rss-per-key/full-10k-mixed/rss_over_used`, `58-rss-per-key/full-10k-mixed/used_mb`, `58-rss-per-key/full-200k-4k/rss_mb`, `58-rss-per-key/full-200k-4k/rss_over_used`, `58-rss-per-key/full-200k-4k/used_mb`, `58-rss-per-key/full-50k-4k/rss_mb`, `58-rss-per-key/full-50k-4k/rss_over_used`, `58-rss-per-key/full-50k-4k/used_mb`, `58-rss-per-key/full-idle/rss_mb`, `58-rss-per-key/full-idle/used_mb`, `58-rss-per-key/idle/rss_mb`, `58-rss-per-key/idle/used_mb`, `59-zremrangebylex/n100k/bad_replies`, `59-zremrangebylex/n100k/empty_srv_us`, `59-zremrangebylex/n100k/empty_us`, `59-zremrangebylex/n100k/remove10_srv_us`, `59-zremrangebylex/n100k/remove10_us`, `59-zremrangebylex/n100k/zcard`, `59-zremrangebylex/n100k/zcard_after`, `59-zremrangebylex/n10k/bad_replies`, `59-zremrangebylex/n10k/empty_srv_us`, `59-zremrangebylex/n10k/empty_us`, `59-zremrangebylex/n10k/remove10_srv_us`, `59-zremrangebylex/n10k/remove10_us`, `59-zremrangebylex/n10k/zcard`, `59-zremrangebylex/n10k/zcard_after`, `59-zremrangebylex/n1m/bad_replies`, `59-zremrangebylex/n1m/empty_srv_us`, `59-zremrangebylex/n1m/empty_us`, `59-zremrangebylex/n1m/remove10_srv_us`, `59-zremrangebylex/n1m/remove10_us`, `59-zremrangebylex/n1m/zcard`, `59-zremrangebylex/n1m/zcard_after`, `60-instruction-counts/access/access_overhead_pct_GET_100_p16`, `60-instruction-counts/access/access_overhead_pct_GET_1K_p16`, `60-instruction-counts/access/access_overhead_pct_HGET`, `60-instruction-counts/access/access_overhead_pct_INCR`, `60-instruction-counts/access/access_overhead_pct_LPOP`, `60-instruction-counts/access/access_overhead_pct_LPUSH`, `60-instruction-counts/access/access_overhead_pct_MGET16`, `60-instruction-counts/access/access_overhead_pct_SET_100_p16`, `60-instruction-counts/access/access_overhead_pct_SET_1K_p16`, `60-instruction-counts/access/ir_GET_100_p16_no`, `60-instruction-counts/access/ir_GET_100_p16_yes`, `60-instruction-counts/access/ir_GET_1K_p16_no`, `60-instruction-counts/access/ir_GET_1K_p16_yes`, `60-instruction-counts/access/ir_HGET_no`, `60-instruction-counts/access/ir_HGET_yes`, `60-instruction-counts/access/ir_INCR_no`, `60-instruction-counts/access/ir_INCR_yes`, `60-instruction-counts/access/ir_LPOP_no`, `60-instruction-counts/access/ir_LPOP_yes`, `60-instruction-counts/access/ir_LPUSH_no`, `60-instruction-counts/access/ir_LPUSH_yes`, `60-instruction-counts/access/ir_MGET16_no`, `60-instruction-counts/access/ir_MGET16_yes`, `60-instruction-counts/access/ir_SET_100_p16_no`, `60-instruction-counts/access/ir_SET_100_p16_yes`, `60-instruction-counts/access/ir_SET_1K_p16_no`, `60-instruction-counts/access/ir_SET_1K_p16_yes`, `60-instruction-counts/core/ir_DEL`, `60-instruction-counts/core/ir_GET_100`, `60-instruction-counts/core/ir_GET_1K`, `60-instruction-counts/core/ir_INCR`, `60-instruction-counts/core/ir_LPOP`, `60-instruction-counts/core/ir_LPUSH`, `60-instruction-counts/core/ir_RPUSH`, `60-instruction-counts/core/ir_SET_100`, `60-instruction-counts/core/ir_SET_1K`, `60-instruction-counts/hashes/ir_HDEL_HSET_H10`, `60-instruction-counts/hashes/ir_HDEL_HSET_H100000`, `60-instruction-counts/hashes/ir_HDEL_HSET_H128`, `60-instruction-counts/hashes/ir_HGETALL_H10`, `60-instruction-counts/hashes/ir_HGETALL_H100000`, `60-instruction-counts/hashes/ir_HGETALL_H128`, `60-instruction-counts/hashes/ir_HGET_HIT_H10`, `60-instruction-counts/hashes/ir_HGET_HIT_H100000`, `60-instruction-counts/hashes/ir_HGET_HIT_H128`, `60-instruction-counts/hashes/ir_HINCRBY_H10`, `60-instruction-counts/hashes/ir_HINCRBY_H100000`, `60-instruction-counts/hashes/ir_HINCRBY_H128`, `60-instruction-counts/hashes/ir_HMGET_H10`, `60-instruction-counts/hashes/ir_HMGET_H100000`, `60-instruction-counts/hashes/ir_HMGET_H128`, `60-instruction-counts/hashes/ir_HSET_H10`, `60-instruction-counts/hashes/ir_HSET_H100000`, `60-instruction-counts/hashes/ir_HSET_H128`, `60-instruction-counts/search/ir_aggregate_filter_knn_ttl0`, `60-instruction-counts/search/ir_aggregate_filter_knn_ttl1`, `60-instruction-counts/search/ir_aggregate_knn_ttl0`, `60-instruction-counts/search/ir_aggregate_knn_ttl1`, `60-instruction-counts/search/ir_search_filter_knn_ttl0`, `60-instruction-counts/search/ir_search_filter_knn_ttl1`, `60-instruction-counts/search/ir_search_knn_ttl0`, `60-instruction-counts/search/ir_search_knn_ttl1`, `60-instruction-counts/search/ir_search_tag_ttl0`, `60-instruction-counts/search/ir_search_tag_ttl1`, `60-instruction-counts/sets/ir_SADD_I512`, `60-instruction-counts/sets/ir_SADD_S100000`, `60-instruction-counts/sets/ir_SADD_S128`, `60-instruction-counts/sets/ir_SINTERSTORE_S100000`, `60-instruction-counts/sets/ir_SISMEMBER_HIT_I512`, `60-instruction-counts/sets/ir_SISMEMBER_HIT_S100000`, `60-instruction-counts/sets/ir_SISMEMBER_HIT_S128`, `60-instruction-counts/sets/ir_SMEMBERS_S100000`, `60-instruction-counts/sets/ir_SMISMEMBER_I512`, `60-instruction-counts/sets/ir_SMISMEMBER_S100000`, `60-instruction-counts/sets/ir_SMISMEMBER_S128`, `60-instruction-counts/sets/ir_SPOP_SADD_I512`, `60-instruction-counts/sets/ir_SPOP_SADD_S100000`, `60-instruction-counts/sets/ir_SPOP_SADD_S128`, `60-instruction-counts/sets/ir_SREM_SADD_I512`, `60-instruction-counts/sets/ir_SREM_SADD_S100000`, `60-instruction-counts/sets/ir_SREM_SADD_S128`, `60-instruction-counts/sets/ir_SUNIONSTORE_S100000`, `60-instruction-counts/stream/ir_SET_100`, `60-instruction-counts/stream/ir_SET_100_AOF`, `60-instruction-counts/stream/ir_SET_100_BACKLOG`, `60-instruction-counts/stream/ir_SET_100_REPLICA`, `60-instruction-counts/tags/ir_EVALSHA_ALONE`, `60-instruction-counts/tags/ir_EVALSHA_TAG`, `60-instruction-counts/tags/ir_GET_100`, `60-instruction-counts/tags/ir_GET_TAG`, `60-instruction-counts/tags/ir_MGET10`, `60-instruction-counts/tags/ir_MULTI_2SET`, `60-instruction-counts/tags/ir_SET_100`, `60-instruction-counts/tags/ir_SET_TAG`, `60-instruction-counts/zsets/ir_GEOSEARCH_Z100000`, `60-instruction-counts/zsets/ir_GEOSEARCH_Z128`, `60-instruction-counts/zsets/ir_ZADD_EXISTING_Z100000`, `60-instruction-counts/zsets/ir_ZADD_EXISTING_Z128`, `60-instruction-counts/zsets/ir_ZADD_ZREMRANGEBYRANK_Z100000`, `60-instruction-counts/zsets/ir_ZADD_ZREMRANGEBYRANK_Z128`, `60-instruction-counts/zsets/ir_ZCOUNT_Z100000`, `60-instruction-counts/zsets/ir_ZCOUNT_Z128`, `60-instruction-counts/zsets/ir_ZINCRBY_Z100000`, `60-instruction-counts/zsets/ir_ZINCRBY_Z128`, `60-instruction-counts/zsets/ir_ZLEXCOUNT_EQ_Z100000`, `60-instruction-counts/zsets/ir_ZLEXCOUNT_EQ_Z128`, `60-instruction-counts/zsets/ir_ZPOPMIN_ZADD_Z100000`, `60-instruction-counts/zsets/ir_ZPOPMIN_ZADD_Z128`, `60-instruction-counts/zsets/ir_ZRANGEBYLEX_EQ_Z100000`, `60-instruction-counts/zsets/ir_ZRANGEBYLEX_EQ_Z128`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_OFFSET_Z100000`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_OFFSET_Z128`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_Z100000`, `60-instruction-counts/zsets/ir_ZRANGEBYSCORE_Z128`, `60-instruction-counts/zsets/ir_ZRANGE_0_9_Z100000`, `60-instruction-counts/zsets/ir_ZRANGE_0_9_Z128`, `60-instruction-counts/zsets/ir_ZRANGE_DEEP_Z100000`, `60-instruction-counts/zsets/ir_ZRANGE_DEEP_Z128`, `60-instruction-counts/zsets/ir_ZRANK_Z100000`, `60-instruction-counts/zsets/ir_ZRANK_Z128`, `60-instruction-counts/zsets/ir_ZREVRANK_Z100000`, `60-instruction-counts/zsets/ir_ZREVRANK_Z128`, `60-instruction-counts/zsets/ir_ZSCORE_Z100000`, `60-instruction-counts/zsets/ir_ZSCORE_Z128`, `61-eviction-soak/allkeys-lfu/evicted`, `61-eviction-soak/allkeys-lfu/fruitless_logs`, `61-eviction-soak/allkeys-lfu/oom`, `61-eviction-soak/allkeys-lfu/oom_other`, `61-eviction-soak/allkeys-lfu/oom_per_million`, `61-eviction-soak/allkeys-lfu/oom_queues_behind`, `61-eviction-soak/allkeys-lfu/peak_over_held`, `61-eviction-soak/allkeys-lfu/writes`, `61-eviction-soak/allkeys-lru/evicted`, `61-eviction-soak/allkeys-lru/fruitless_logs`, `61-eviction-soak/allkeys-lru/oom`, `61-eviction-soak/allkeys-lru/oom_other`, `61-eviction-soak/allkeys-lru/oom_per_million`, `61-eviction-soak/allkeys-lru/oom_queues_behind`, `61-eviction-soak/allkeys-lru/peak_over_held`, `61-eviction-soak/allkeys-lru/writes`, `62-probabilistic-types/one-key/cf_add_per_s`, `62-probabilistic-types/one-key/cf_exists_per_s`, `62-probabilistic-types/one-key/cms_incrby_per_s`, `62-probabilistic-types/one-key/cms_query_per_s`, `62-probabilistic-types/one-key/tdigest_add_per_s`, `62-probabilistic-types/one-key/tdigest_quantile_per_s`, `62-probabilistic-types/one-key/topk_add_per_s`, `62-probabilistic-types/one-key/topk_query_per_s`

