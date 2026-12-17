## Core strings: median of 3 rounds, ops/s

| scenario | KiviDB 1.3.0 (32 workers) | KiviDB 1.3.0 (default, 30 workers) | Garnet 2.2.15 | Dragonfly 2.2.0 | Valkey 9.2.2 (io-threads 8) | Redis 8.12.2 (io-threads 8) | Redis 8.12.2 Cluster (32 primaries) |
|---|---:|---:|---:|---:|---:|---:|---:|
| GET, no pipelining | **3.24M** | 3.12M | 2.49M | 2.75M | 1.03M | 1.29M | 1.42M |
| SET, no pipelining | **3.40M** | 3.29M | 2.67M | 2.78M | 834K | 1.32M | 1.49M |
| GET, pipeline 16 | **20.70M** | 19.92M | 19.87M | 8.66M | 1.63M | 2.38M | 4.78M |
| SET, pipeline 16 | 17.36M | 16.72M | **19.97M** | 8.14M | 980K | 1.84M | 4.83M |
| GET, pipeline 64 | 22.10M | 21.09M | **22.22M** | 12.18M | 2.16M | 1.83M | 5.64M |
| SET, pipeline 64 | **22.42M** | 21.75M | 21.68M | 11.45M | 977K | 1.39M | 5.58M |
| GET 1 KB, no pipelining | **3.51M** | 3.22M | 2.46M | 2.47M | 940K | 1.22M | 1.43M |
| SET 1 KB, no pipelining | 3.00M | **3.03M** | 2.48M | 2.43M | 994K | 1.11M | 1.39M |
| GET 1 KB, pipeline 16 | 9.71M | **9.74M** | 9.28M | 5.23M | 1.44M | 2.10M | 3.76M |
| SET 1 KB, pipeline 16 | 10.81M | 10.39M | **11.09M** | 5.48M | 1.35M | 1.63M | 4.42M |
| MGET of 10 keys (commands/s) | **2.13M** | 2.05M | 1.66M | 1.08M | 206K | 221K | - |
| MSET of 10 keys (commands/s) | 893K | 877K | **1.64M** | 832K | 136K | 206K | - |

Latency, ms, median of the rounds (p50 / p99 / p99.9):

| scenario | KiviDB 1.3.0 (32 workers) | KiviDB 1.3.0 (default, 30 workers) | Garnet 2.2.15 | Dragonfly 2.2.0 | Valkey 9.2.2 (io-threads 8) | Redis 8.12.2 (io-threads 8) | Redis 8.12.2 Cluster (32 primaries) |
|---|---:|---:|---:|---:|---:|---:|---:|
| GET, no pipelining | 0.351 / 0.639 / 0.743 | 0.359 / 0.655 / 0.759 | 0.215 / 3.743 / 10.239 | 0.415 / 0.775 / 0.903 | 1.167 / 1.367 / 1.503 | 0.935 / 1.663 / 1.959 | 11.935 / 16.159 / 16.767 |
| SET, no pipelining | 0.335 / 0.623 / 0.743 | 0.343 / 0.631 / 0.735 | 0.215 / 3.439 / 14.719 | 0.415 / 0.767 / 0.871 | 1.431 / 1.719 / 3.215 | 0.863 / 1.407 / 2.447 | 11.263 / 15.487 / 16.159 |
| GET, pipeline 16 | 0.215 / 0.383 / 0.463 | 0.223 / 0.391 / 0.471 | 0.183 / 0.999 / 3.055 | 0.527 / 0.935 / 1.103 | 2.927 / 3.231 / 3.359 | 2.007 / 2.255 / 3.759 | 25.151 / 28.223 / 28.543 |
| SET, pipeline 16 | 0.271 / 0.479 / 0.575 | 0.279 / 0.487 / 0.575 | 0.183 / 1.015 / 2.799 | 0.551 / 1.095 / 1.303 | 4.895 / 5.215 / 5.407 | 2.607 / 2.847 / 5.183 | 24.831 / 27.967 / 28.863 |
| GET, pipeline 64 | 0.815 / 1.223 / 1.407 | 0.847 / 1.271 / 1.463 | 0.759 / 1.215 / 1.439 | 1.495 / 2.991 / 3.711 | 8.895 / 9.151 / 9.279 | 9.663 / 19.455 / 19.839 | 92.927 / 132.607 / 151.039 |
| SET, pipeline 64 | 0.767 / 1.263 / 1.479 | 0.807 / 1.223 / 1.407 | 0.743 / 1.503 / 2.175 | 1.575 / 3.279 / 4.159 | 19.711 / 20.095 / 20.351 | 11.583 / 23.551 / 24.703 | 89.599 / 111.871 / 113.407 |
| GET 1 KB, no pipelining | 0.335 / 0.655 / 0.775 | 0.359 / 0.687 / 0.799 | 0.223 / 3.743 / 10.623 | 0.455 / 0.871 / 0.999 | 1.271 / 1.495 / 1.599 | 0.991 / 1.735 / 2.023 | 11.711 / 16.191 / 16.895 |
| SET 1 KB, no pipelining | 0.375 / 0.711 / 0.871 | 0.375 / 0.735 / 0.871 | 0.231 / 3.887 / 11.007 | 0.439 / 0.975 / 1.175 | 1.199 / 1.543 / 1.959 | 1.039 / 1.727 / 2.639 | 12.159 / 16.415 / 17.151 |
| GET 1 KB, pipeline 16 | 0.479 / 0.887 / 1.055 | 0.471 / 0.903 / 1.055 | 0.335 / 2.799 / 5.791 | 0.831 / 1.855 / 2.303 | 3.327 / 3.663 / 3.791 | 1.879 / 3.759 / 3.919 | 31.807 / 46.207 / 56.319 |
| SET 1 KB, pipeline 16 | 0.415 / 0.815 / 1.071 | 0.431 / 0.823 / 1.071 | 0.279 / 2.575 / 5.247 | 0.759 / 1.903 / 2.351 | 3.519 / 4.079 / 4.287 | 2.607 / 5.311 / 5.439 | 27.903 / 32.767 / 37.119 |
| MGET of 10 keys (commands/s) | 0.511 / 0.839 / 0.959 | 0.551 / 0.863 / 0.975 | 0.279 / 5.663 / 14.911 | 0.991 / 1.983 / 2.431 | 5.855 / 6.207 / 6.367 | 5.439 / 5.791 / 6.335 | - |
| MSET of 10 keys (commands/s) | 1.335 / 1.855 / 2.095 | 1.359 / 1.855 / 2.063 | 0.279 / 7.903 / 15.359 | 1.311 / 2.703 / 4.479 | 8.831 / 9.215 / 9.407 | 5.439 / 10.431 / 11.519 | - |

Every round, ops/s (range, spread):

| scenario | engine | rounds | median | range | spread |
|---|---|---|---:|---|---:|
| GET, no pipelining | KiviDB 1.3.0 (32 workers) | 3.24M / 3.10M / 3.24M | 3.24M | 3.10M-3.24M | 4.3% |
| GET, no pipelining | KiviDB 1.3.0 (default, 30 workers) | 3.20M / 3.05M / 3.12M | 3.12M | 3.05M-3.20M | 4.6% |
| GET, no pipelining | Garnet 2.2.15 | 2.45M / 2.49M / 2.75M | 2.49M | 2.45M-2.75M | 11.8% |
| GET, no pipelining | Dragonfly 2.2.0 | 2.73M / 2.75M / 2.77M | 2.75M | 2.73M-2.77M | 1.4% |
| GET, no pipelining | Valkey 9.2.2 (io-threads 8) | 1.01M / 1.03M / 1.17M | 1.03M | 1.01M-1.17M | 15.5% |
| GET, no pipelining | Redis 8.12.2 (io-threads 8) | 1.29M / 1.31M / 1.23M | 1.29M | 1.23M-1.31M | 5.6% |
| GET, no pipelining | Redis 8.12.2 Cluster (32 primaries) | 1.49M / 1.35M | 1.42M | 1.35M-1.49M | 10.4% |
| SET, no pipelining | KiviDB 1.3.0 (32 workers) | 3.40M / 3.14M / 3.42M | 3.40M | 3.14M-3.42M | 8.1% |
| SET, no pipelining | KiviDB 1.3.0 (default, 30 workers) | 3.57M / 3.15M / 3.29M | 3.29M | 3.15M-3.57M | 12.7% |
| SET, no pipelining | Garnet 2.2.15 | 2.67M / 2.67M / 2.89M | 2.67M | 2.67M-2.89M | 8.3% |
| SET, no pipelining | Dragonfly 2.2.0 | 2.75M / 2.78M / 2.79M | 2.78M | 2.75M-2.79M | 1.4% |
| SET, no pipelining | Valkey 9.2.2 (io-threads 8) | 834K / 755K / 855K | 834K | 755K-855K | 12.0% |
| SET, no pipelining | Redis 8.12.2 (io-threads 8) | 1.32M / 1.35M / 1.28M | 1.32M | 1.28M-1.35M | 5.3% |
| SET, no pipelining | Redis 8.12.2 Cluster (32 primaries) | 1.47M / 1.51M | 1.49M | 1.47M-1.51M | 2.8% |
| GET, pipeline 16 | KiviDB 1.3.0 (32 workers) | 20.74M / 20.52M / 20.70M | 20.70M | 20.52M-20.74M | 1.0% |
| GET, pipeline 16 | KiviDB 1.3.0 (default, 30 workers) | 19.74M / 19.92M / 19.98M | 19.92M | 19.74M-19.98M | 1.2% |
| GET, pipeline 16 | Garnet 2.2.15 | 19.54M / 19.87M / 21.04M | 19.87M | 19.54M-21.04M | 7.5% |
| GET, pipeline 16 | Dragonfly 2.2.0 | 8.66M / 8.68M / 8.66M | 8.66M | 8.66M-8.68M | 0.3% |
| GET, pipeline 16 | Valkey 9.2.2 (io-threads 8) | 1.63M / 1.63M / 1.65M | 1.63M | 1.63M-1.65M | 1.7% |
| GET, pipeline 16 | Redis 8.12.2 (io-threads 8) | 2.40M / 2.38M / 2.35M | 2.38M | 2.35M-2.40M | 2.2% |
| GET, pipeline 16 | Redis 8.12.2 Cluster (32 primaries) | 4.86M / 4.71M | 4.78M | 4.71M-4.86M | 3.0% |
| SET, pipeline 16 | KiviDB 1.3.0 (32 workers) | 17.37M / 17.33M / 17.36M | 17.36M | 17.33M-17.37M | 0.2% |
| SET, pipeline 16 | KiviDB 1.3.0 (default, 30 workers) | 16.44M / 16.72M / 16.74M | 16.72M | 16.44M-16.74M | 1.8% |
| SET, pipeline 16 | Garnet 2.2.15 | 19.97M / 19.73M / 20.48M | 19.97M | 19.73M-20.48M | 3.7% |
| SET, pipeline 16 | Dragonfly 2.2.0 | 8.14M / 8.14M / 8.14M | 8.14M | 8.14M-8.14M | 0.1% |
| SET, pipeline 16 | Valkey 9.2.2 (io-threads 8) | 974K / 980K / 997K | 980K | 974K-997K | 2.4% |
| SET, pipeline 16 | Redis 8.12.2 (io-threads 8) | 1.84M / 1.84M / 1.83M | 1.84M | 1.83M-1.84M | 0.8% |
| SET, pipeline 16 | Redis 8.12.2 Cluster (32 primaries) | 4.83M / 4.84M | 4.83M | 4.83M-4.84M | 0.3% |
| GET, pipeline 64 | KiviDB 1.3.0 (32 workers) | 20.96M / 22.15M / 22.10M | 22.10M | 20.96M-22.15M | 5.4% |
| GET, pipeline 64 | KiviDB 1.3.0 (default, 30 workers) | 22.37M / 21.09M / 20.92M | 21.09M | 20.92M-22.37M | 6.9% |
| GET, pipeline 64 | Garnet 2.2.15 | 22.29M / 22.22M / 20.93M | 22.22M | 20.93M-22.29M | 6.1% |
| GET, pipeline 64 | Dragonfly 2.2.0 | 12.15M / 12.18M / 12.21M | 12.18M | 12.15M-12.21M | 0.5% |
| GET, pipeline 64 | Valkey 9.2.2 (io-threads 8) | 2.16M / 2.16M / 2.19M | 2.16M | 2.16M-2.19M | 1.6% |
| GET, pipeline 64 | Redis 8.12.2 (io-threads 8) | 1.83M / 1.84M / 1.83M | 1.83M | 1.83M-1.84M | 0.9% |
| GET, pipeline 64 | Redis 8.12.2 Cluster (32 primaries) | 5.63M / 5.64M | 5.64M | 5.63M-5.64M | 0.2% |
| SET, pipeline 64 | KiviDB 1.3.0 (32 workers) | 21.09M / 22.42M / 22.93M | 22.42M | 21.09M-22.93M | 8.2% |
| SET, pipeline 64 | KiviDB 1.3.0 (default, 30 workers) | 21.58M / 21.75M / 21.86M | 21.75M | 21.58M-21.86M | 1.3% |
| SET, pipeline 64 | Garnet 2.2.15 | 22.48M / 21.68M / 20.91M | 21.68M | 20.91M-22.48M | 7.2% |
| SET, pipeline 64 | Dragonfly 2.2.0 | 11.39M / 11.45M / 11.46M | 11.45M | 11.39M-11.46M | 0.7% |
| SET, pipeline 64 | Valkey 9.2.2 (io-threads 8) | 977K / 963K / 1.00M | 977K | 963K-1.00M | 3.9% |
| SET, pipeline 64 | Redis 8.12.2 (io-threads 8) | 1.39M / 1.39M / 1.38M | 1.39M | 1.38M-1.39M | 0.9% |
| SET, pipeline 64 | Redis 8.12.2 Cluster (32 primaries) | 5.55M / 5.61M | 5.58M | 5.55M-5.61M | 1.2% |
| GET 1 KB, no pipelining | KiviDB 1.3.0 (32 workers) | 3.51M / 3.51M / 3.19M | 3.51M | 3.19M-3.51M | 9.1% |
| GET 1 KB, no pipelining | KiviDB 1.3.0 (default, 30 workers) | 3.22M / 3.38M / 3.15M | 3.22M | 3.15M-3.38M | 7.2% |
| GET 1 KB, no pipelining | Garnet 2.2.15 | 2.49M / 2.37M / 2.46M | 2.46M | 2.37M-2.49M | 4.8% |
| GET 1 KB, no pipelining | Dragonfly 2.2.0 | 2.43M / 2.48M / 2.47M | 2.47M | 2.43M-2.48M | 1.8% |
| GET 1 KB, no pipelining | Valkey 9.2.2 (io-threads 8) | 940K / 940K / 1.09M | 940K | 940K-1.09M | 15.9% |
| GET 1 KB, no pipelining | Redis 8.12.2 (io-threads 8) | 1.22M / 1.19M / 1.23M | 1.22M | 1.19M-1.23M | 3.1% |
| GET 1 KB, no pipelining | Redis 8.12.2 Cluster (32 primaries) | 1.44M / 1.42M | 1.43M | 1.42M-1.44M | 1.5% |
| SET 1 KB, no pipelining | KiviDB 1.3.0 (32 workers) | 2.99M / 3.00M / 3.24M | 3.00M | 2.99M-3.24M | 8.3% |
| SET 1 KB, no pipelining | KiviDB 1.3.0 (default, 30 workers) | 2.92M / 3.26M / 3.03M | 3.03M | 2.92M-3.26M | 11.3% |
| SET 1 KB, no pipelining | Garnet 2.2.15 | 2.53M / 2.40M / 2.48M | 2.48M | 2.40M-2.53M | 5.1% |
| SET 1 KB, no pipelining | Dragonfly 2.2.0 | 2.41M / 2.43M / 2.43M | 2.43M | 2.41M-2.43M | 0.8% |
| SET 1 KB, no pipelining | Valkey 9.2.2 (io-threads 8) | 967K / 994K / 1.03M | 994K | 967K-1.03M | 6.5% |
| SET 1 KB, no pipelining | Redis 8.12.2 (io-threads 8) | 1.11M / 1.16M / 1.02M | 1.11M | 1.02M-1.16M | 12.2% |
| SET 1 KB, no pipelining | Redis 8.12.2 Cluster (32 primaries) | 1.39M / 1.40M | 1.39M | 1.39M-1.40M | 0.8% |
| GET 1 KB, pipeline 16 | KiviDB 1.3.0 (32 workers) | 10.04M / 9.71M / 9.53M | 9.71M | 9.53M-10.04M | 5.3% |
| GET 1 KB, pipeline 16 | KiviDB 1.3.0 (default, 30 workers) | 9.74M / 9.22M / 9.82M | 9.74M | 9.22M-9.82M | 6.1% |
| GET 1 KB, pipeline 16 | Garnet 2.2.15 | 9.65M / 9.28M / 8.54M | 9.28M | 8.54M-9.65M | 11.9% |
| GET 1 KB, pipeline 16 | Dragonfly 2.2.0 | 5.22M / 5.24M / 5.23M | 5.23M | 5.22M-5.24M | 0.2% |
| GET 1 KB, pipeline 16 | Valkey 9.2.2 (io-threads 8) | 1.41M / 1.44M / 1.51M | 1.44M | 1.41M-1.51M | 6.9% |
| GET 1 KB, pipeline 16 | Redis 8.12.2 (io-threads 8) | 2.10M / 2.13M / 2.09M | 2.10M | 2.09M-2.13M | 2.2% |
| GET 1 KB, pipeline 16 | Redis 8.12.2 Cluster (32 primaries) | 3.75M / 3.77M | 3.76M | 3.75M-3.77M | 0.4% |
| SET 1 KB, pipeline 16 | KiviDB 1.3.0 (32 workers) | 10.84M / 10.81M / 10.77M | 10.81M | 10.77M-10.84M | 0.7% |
| SET 1 KB, pipeline 16 | KiviDB 1.3.0 (default, 30 workers) | 10.39M / 10.44M / 10.33M | 10.39M | 10.33M-10.44M | 1.0% |
| SET 1 KB, pipeline 16 | Garnet 2.2.15 | 11.15M / 11.08M / 11.09M | 11.09M | 11.08M-11.15M | 0.7% |
| SET 1 KB, pipeline 16 | Dragonfly 2.2.0 | 5.48M / 5.48M / 5.41M | 5.48M | 5.41M-5.48M | 1.3% |
| SET 1 KB, pipeline 16 | Valkey 9.2.2 (io-threads 8) | 1.30M / 1.35M / 1.40M | 1.35M | 1.30M-1.40M | 7.4% |
| SET 1 KB, pipeline 16 | Redis 8.12.2 (io-threads 8) | 1.62M / 1.64M / 1.63M | 1.63M | 1.62M-1.64M | 0.8% |
| SET 1 KB, pipeline 16 | Redis 8.12.2 Cluster (32 primaries) | 4.39M / 4.46M | 4.42M | 4.39M-4.46M | 1.5% |
| MGET of 10 keys (commands/s) | KiviDB 1.3.0 (32 workers) | 2.13M / 2.16M / 2.12M | 2.13M | 2.12M-2.16M | 1.6% |
| MGET of 10 keys (commands/s) | KiviDB 1.3.0 (default, 30 workers) | 2.05M / 2.05M / 2.03M | 2.05M | 2.03M-2.05M | 1.2% |
| MGET of 10 keys (commands/s) | Garnet 2.2.15 | 1.57M / 1.69M / 1.66M | 1.66M | 1.57M-1.69M | 7.8% |
| MGET of 10 keys (commands/s) | Dragonfly 2.2.0 | 1.08M / 1.09M / 1.08M | 1.08M | 1.08M-1.09M | 0.5% |
| MGET of 10 keys (commands/s) | Valkey 9.2.2 (io-threads 8) | 204K / 206K / 213K | 206K | 204K-213K | 4.3% |
| MGET of 10 keys (commands/s) | Redis 8.12.2 (io-threads 8) | 217K / 221K / 223K | 221K | 217K-223K | 2.9% |
| MSET of 10 keys (commands/s) | KiviDB 1.3.0 (32 workers) | 892K / 901K / 893K | 893K | 892K-901K | 1.1% |
| MSET of 10 keys (commands/s) | KiviDB 1.3.0 (default, 30 workers) | 881K / 877K / 874K | 877K | 874K-881K | 0.7% |
| MSET of 10 keys (commands/s) | Garnet 2.2.15 | 1.56M / 1.67M / 1.64M | 1.64M | 1.56M-1.67M | 6.5% |
| MSET of 10 keys (commands/s) | Dragonfly 2.2.0 | 837K / 832K / 824K | 832K | 824K-837K | 1.6% |
| MSET of 10 keys (commands/s) | Valkey 9.2.2 (io-threads 8) | 135K / 136K / 140K | 136K | 135K-140K | 3.8% |
| MSET of 10 keys (commands/s) | Redis 8.12.2 (io-threads 8) | 202K / 210K / 206K | 206K | 202K-210K | 4.0% |

### Memory after the load (bytes a key; RSS growth of the server process over the load / keys; `used_memory` / keys where reported)

| engine | 10M x 100 B, RSS | 10M x 100 B, used_memory | 10M x 1 KB, RSS | 10M x 1 KB, used_memory |
|---|---:|---:|---:|---:|
| KiviDB 1.3.0 (32 workers) | 144.5 | 143.5 | 1075.0 | 1071.5 |
| KiviDB 1.3.0 (default, 30 workers) | 144.6 | 143.5 | 1074.9 | 1071.5 |
| Garnet 2.2.15 | 253.2 | - | 1174.6 | - |
| Dragonfly 2.2.0 | 133.5 | 133.8 | 962.2 | 949.8 |
| Valkey 9.2.2 (io-threads 8) | 169.3 | 166.9 | 1347.3 | 1335.1 |
| Redis 8.12.2 (io-threads 8) | 179.1 | 177.7 | 1356.8 | 1345.7 |
| Redis 8.12.2 Cluster (32 primaries) | - | 183.9 | - | 1352.3 |

## Latency at the same offered load (memtier --rate-limiting), median of 2 rounds

Achieved ops/s and p50 / p99 / p99.9 / max, ms. An engine that cannot reach the offered load shows the rate it reached.

| offered load | KiviDB 1.3.0 (32 workers) | Garnet 2.2.15 | Dragonfly 2.2.0 | Valkey 9.2.2 (io-threads 8) | Redis 8.12.2 (io-threads 8) |
|---|---|---|---|---|---|
| GET 2M/s, pipeline 16 | 1.97M: 0.135 / 0.291 / 0.391 / 0.655 | 1.97M: 0.135 / 0.299 / 0.591 / 23.935 | 1.97M: 0.303 / 0.687 / 0.835 / 2.727 | 1.66M: 2.871 / 3.175 / 3.303 / 4.335 | 1.97M: 1.919 / 2.319 / 2.527 / 4.575 |
| SET 2M/s, pipeline 16 | 1.97M: 0.143 / 0.319 / 0.411 / 0.695 | 1.97M: 0.135 / 0.311 / 0.483 / 9.583 | 1.97M: 0.335 / 0.835 / 1.039 / 3.111 | 996K: 4.815 / 5.119 / 5.279 / 6.335 | 1.64M: 2.735 / 4.719 / 5.823 / 12.383 |
| GET 5M/s, pipeline 16 | 4.91M: 0.159 / 0.339 / 0.423 / 3.495 | 4.91M: 0.139 / 0.491 / 0.871 / 7.103 | 4.91M: 0.419 / 0.903 / 1.079 / 3.343 | 1.66M: 2.871 / 3.175 / 3.303 / 4.239 | 2.30M: 2.087 / 2.351 / 3.175 / 4.575 |
| SET 5M/s, pipeline 16 | 4.91M: 0.199 / 0.415 / 0.511 / 1.683 | 4.91M: 0.143 / 0.511 / 0.887 / 2.887 | 4.91M: 0.447 / 1.027 / 1.291 / 3.239 | 994K: 4.831 / 5.135 / 5.279 / 6.287 | 1.78M: 2.687 / 2.935 / 5.167 / 5.775 |
| GET 0.5M/s, no pipelining | 497K: 0.155 / 0.347 / 1.059 / 2.415 | 497K: 0.171 / 0.939 / 1.651 / 22.399 | 497K: 0.203 / 0.595 / 1.091 / 2.423 | 497K: 0.883 / 1.223 / 1.543 / 3.031 | 497K: 0.531 / 1.395 / 1.663 / 3.447 |
| SET 0.5M/s, no pipelining | 497K: 0.147 / 0.323 / 1.059 / 2.439 | 496K: 0.167 / 0.887 / 1.619 / 38.399 | 497K: 0.203 / 0.575 / 1.103 / 17.407 | 497K: 1.195 / 1.575 / 1.755 / 3.623 | 497K: 0.539 / 1.175 / 1.455 / 3.335 |
| GET 1M/s, no pipelining | 1000K: 0.203 / 0.511 / 0.903 / 4.023 | 1000K: 0.191 / 1.911 / 3.127 / 8.527 | 1000K: 0.287 / 0.771 / 0.999 / 2.431 | 992K: 1.179 / 1.427 / 1.547 / 3.511 | 1000K: 0.711 / 1.707 / 1.979 / 3.703 |
| SET 1M/s, no pipelining | 1000K: 0.191 / 0.451 / 0.887 / 3.119 | 999K: 0.191 / 1.711 / 2.983 / 18.047 | 1000K: 0.275 / 0.731 / 0.983 / 2.767 | 748K: 1.603 / 1.827 / 1.919 / 4.183 | 1000K: 0.719 / 1.403 / 1.631 / 4.087 |

## Lua: EVALSHA of a one-key rate limiter (INCR + PEXPIRE on KEYS[1]), 100,000 keys, median of 2 rounds

| engine | 64 connections ops/s | p99 ms | 512 connections ops/s | p99 ms |
|---|---:|---:|---:|---:|
| KiviDB 1.3.0 full build (32 workers) | 1.04M | 0.143 | 2.12M | 0.487 |
| Garnet 2.2.15 (--lua) | 1.06M | 0.147 | 1.82M | 2.287 |
| Dragonfly 2.2.0 | 949K | 0.199 | 1.81M | 0.559 |
| Valkey 9.2.2 (io-threads 8) | 376K | 0.295 | 391K | 1.563 |
| Redis 8.12.2 (io-threads 8) | 424K | 0.279 | 457K | 1.291 |

## Snapshot of 10M x 1 KB under 100k SET/s (2 rounds, median)

Memory = PSS of the engine process and its children (a forked child included), sampled 5 times a second.

| engine | loaded, GiB | memory added by the snapshot, GiB | snapshot time, s | writes p99 / p99.9 / max, ms | writes ops/s |
|---|---:|---:|---:|---|---:|
| KiviDB 1.3.0 (32 workers) | 10.03 | 0.54 | 11.0 | 0.275 / 0.371 / 76.543 | 100K |
| Garnet 2.2.15 | 11.16 | 1.14 | 12.4 | 0.275 / 0.371 / 42.367 | 100K |
| Dragonfly 2.2.0 | 9.00 | 0.05 | 0.8 | 0.319 / 0.403 / 4.199 | 100K |
| Valkey 9.2.2 (io-threads 8) | 12.56 | 4.89 | 16.9 | 0.439 / 0.547 / 114.431 | 100K |
| Redis 8.12.2 (io-threads 8) | 12.64 | 4.95 | 13.2 | 0.279 / 0.439 / 113.663 | 100K |

## Command families answered (compat.py; evidence in compat/*.json)

| family | dragonfly | garnet | garnetall | kividb32 | kividbfull | redis | valkey | valkeybundle |
|---|---|---|---|---|---|---|---|---|
| strings | yes | yes | yes | yes | yes | yes | yes | yes |
| hash field expiry (HEXPIRE) | yes | yes | yes | yes | yes | yes | yes | yes |
| streams + consumer groups | yes | no | no | yes | yes | yes | yes | yes |
| Lua scripting (EVAL) | yes | no | yes | no | yes | yes | yes | yes |
| functions (FUNCTION LOAD / FCALL) | no | no | no | no | yes | yes | yes | yes |
| pub/sub (PUBLISH) | yes | yes | yes | yes | yes | yes | yes | yes |
| client-side caching (CLIENT TRACKING, RESP3) | yes | no | no | yes | yes | yes | yes | yes |
| JSON (JSON.SET / JSON.GET) | yes | no | no | yes | yes | yes | no | yes |
| search: text index (FT.CREATE / FT.SEARCH) | yes | no | no | yes | yes | yes | no | yes |
| search: vector index (FT.SEARCH KNN) | yes | no | no | yes | yes | yes | no | yes |
| search: aggregation (FT.AGGREGATE) | yes | no | no | yes | yes | yes | no | yes |
| vector sets (VADD / VSIM) | no | no | no | yes | yes | yes | no | no |
| time series (TS.CREATE / TS.RANGE) | no | no | no | yes | yes | yes | no | no |
| Bloom filter (BF.ADD) | yes | no | no | yes | yes | yes | no | yes |
| cuckoo filter (CF.ADD) | yes | no | no | yes | yes | yes | no | no |
| count-min sketch (CMS) | yes | no | no | yes | yes | yes | no | no |
| top-k (TOPK) | yes | no | no | yes | yes | yes | no | no |
| t-digest (TDIGEST) | no | no | no | yes | yes | yes | no | no |
| geo (GEOADD / GEOSEARCH) | yes | yes | yes | yes | yes | yes | yes | yes |
| HyperLogLog | yes | yes | yes | yes | yes | yes | yes | yes |
| WAIT / replication command | yes | no | no | yes | yes | yes | yes | yes |
| ACL | yes | no | no | yes | yes | yes | yes | yes |
| cluster mode (CLUSTER INFO) | no | no | no | yes | yes | no | no | no |
| **total** | 18/23 | 5/23 | 6/23 | 21/23 | 23/23 | 22/23 | 11/23 | 16/23 |
