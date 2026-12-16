### Ops/s, median and range of the rounds

| engine | GET, pipeline 16 | SET, pipeline 16 | GET, no pipelining | SET, no pipelining |
|---|---:|---:|---:|---:|
| KiviDB 1.3.0, `--threads 32` | 5.70M (5.70M-5.71M) | 5.46M (5.46M-5.48M) | 1.37M (1.36M-1.37M) | 1.36M (1.36M-1.36M) |
| KiviDB 1.3.0, default workers (30) | 5.70M (5.69M-5.71M) | 5.47M (5.47M-5.47M) | 1.36M (1.36M-1.36M) | 1.36M (1.35M-1.36M) |
| KiviDB 1.2.2, `--threads 32` | 5.66M (5.65M-5.67M) | 5.49M (5.44M-5.49M) | 1.33M (1.33M-1.34M) | 1.32M (1.32M-1.32M) |
| KiviDB 1.2.2, default workers (30) | 5.64M (5.62M-5.67M) | 5.46M (5.44M-5.46M) | 1.32M (1.31M-1.32M) | 1.30M (1.30M-1.30M) |
| Dragonfly 2.0.2, 32 proactor threads | 4.80M (4.80M-4.81M) | 4.55M (4.52M-4.55M) | 1.28M (1.27M-1.28M) | 1.28M (1.28M-1.28M) |
| Redis 8.10.3, 32 io-threads | 1.47M (1.23M-1.49M) | 1.14M (1.11M-1.18M) | 0.89M (0.88M-0.91M) | 0.78M (0.78M-0.83M) |
| Redis 8.10.3 Cluster, 32 primaries | 6.01M (5.90M-6.16M) | 5.94M (5.81M-5.96M) | 1.13M (1.04M-1.15M) | 1.86M (1.72M-2.06M) |
| Valkey 9.1.3, 32 io-threads | 1.00M (0.91M-1.01M) | 0.62M (0.58M-0.67M) | 0.74M (0.50M-0.76M) | 0.64M (0.36M-0.64M) |
| Garnet 2.2.5, own thread pool | 5.85M (5.83M-5.85M) | 5.61M (5.60M-5.64M) | 1.37M (1.36M-1.38M) | 1.37M (1.35M-1.37M) |

### Ops/s per round (3 rounds)

| scenario | engine | r1 | r2 | r3 |
|---|---|---:|---:|---:|
| GET, pipeline 16 | KiviDB 1.3.0, `--threads 32` | 5.71M | 5.70M | 5.70M |
| GET, pipeline 16 | KiviDB 1.3.0, default workers (30) | 5.70M | 5.69M | 5.71M |
| GET, pipeline 16 | KiviDB 1.2.2, `--threads 32` | 5.65M | 5.67M | 5.66M |
| GET, pipeline 16 | KiviDB 1.2.2, default workers (30) | 5.62M | 5.67M | 5.64M |
| GET, pipeline 16 | Dragonfly 2.0.2, 32 proactor threads | 4.81M | 4.80M | 4.80M |
| GET, pipeline 16 | Redis 8.10.3, 32 io-threads | 1.49M | 1.47M | 1.23M |
| GET, pipeline 16 | Redis 8.10.3 Cluster, 32 primaries | 6.01M | 6.16M | 5.90M |
| GET, pipeline 16 | Valkey 9.1.3, 32 io-threads | 0.91M | 1.00M | 1.01M |
| GET, pipeline 16 | Garnet 2.2.5, own thread pool | 5.85M | 5.83M | 5.85M |
| SET, pipeline 16 | KiviDB 1.3.0, `--threads 32` | 5.46M | 5.48M | 5.46M |
| SET, pipeline 16 | KiviDB 1.3.0, default workers (30) | 5.47M | 5.47M | 5.47M |
| SET, pipeline 16 | KiviDB 1.2.2, `--threads 32` | 5.44M | 5.49M | 5.49M |
| SET, pipeline 16 | KiviDB 1.2.2, default workers (30) | 5.46M | 5.46M | 5.44M |
| SET, pipeline 16 | Dragonfly 2.0.2, 32 proactor threads | 4.52M | 4.55M | 4.55M |
| SET, pipeline 16 | Redis 8.10.3, 32 io-threads | 1.14M | 1.11M | 1.18M |
| SET, pipeline 16 | Redis 8.10.3 Cluster, 32 primaries | 5.81M | 5.96M | 5.94M |
| SET, pipeline 16 | Valkey 9.1.3, 32 io-threads | 0.62M | 0.58M | 0.67M |
| SET, pipeline 16 | Garnet 2.2.5, own thread pool | 5.61M | 5.64M | 5.60M |
| GET, no pipelining | KiviDB 1.3.0, `--threads 32` | 1.36M | 1.37M | 1.37M |
| GET, no pipelining | KiviDB 1.3.0, default workers (30) | 1.36M | 1.36M | 1.36M |
| GET, no pipelining | KiviDB 1.2.2, `--threads 32` | 1.33M | 1.34M | 1.33M |
| GET, no pipelining | KiviDB 1.2.2, default workers (30) | 1.32M | 1.32M | 1.31M |
| GET, no pipelining | Dragonfly 2.0.2, 32 proactor threads | 1.27M | 1.28M | 1.28M |
| GET, no pipelining | Redis 8.10.3, 32 io-threads | 0.88M | 0.89M | 0.91M |
| GET, no pipelining | Redis 8.10.3 Cluster, 32 primaries | 1.04M | 1.13M | 1.15M |
| GET, no pipelining | Valkey 9.1.3, 32 io-threads | 0.50M | 0.74M | 0.76M |
| GET, no pipelining | Garnet 2.2.5, own thread pool | 1.37M | 1.38M | 1.36M |
| SET, no pipelining | KiviDB 1.3.0, `--threads 32` | 1.36M | 1.36M | 1.36M |
| SET, no pipelining | KiviDB 1.3.0, default workers (30) | 1.35M | 1.36M | 1.36M |
| SET, no pipelining | KiviDB 1.2.2, `--threads 32` | 1.32M | 1.32M | 1.32M |
| SET, no pipelining | KiviDB 1.2.2, default workers (30) | 1.30M | 1.30M | 1.30M |
| SET, no pipelining | Dragonfly 2.0.2, 32 proactor threads | 1.28M | 1.28M | 1.28M |
| SET, no pipelining | Redis 8.10.3, 32 io-threads | 0.78M | 0.78M | 0.83M |
| SET, no pipelining | Redis 8.10.3 Cluster, 32 primaries | 1.86M | 2.06M | 1.72M |
| SET, no pipelining | Valkey 9.1.3, 32 io-threads | 0.36M | 0.64M | 0.64M |
| SET, no pipelining | Garnet 2.2.5, own thread pool | 1.37M | 1.37M | 1.35M |

### Latency (ms), median of the rounds: p50 / p99 / p99.9

| engine | GET, pipeline 16 | SET, pipeline 16 | GET, no pipelining | SET, no pipelining |
|---|---:|---:|---:|---:|
| KiviDB 1.3.0, `--threads 32` | 0.831 / 1.023 / 1.215 | 0.863 / 1.103 / 1.431 | 0.855 / 1.119 / 2.703 | 0.863 / 1.151 / 2.927 |
| KiviDB 1.3.0, default workers (30) | 0.831 / 1.023 / 1.255 | 0.863 / 1.095 / 1.359 | 0.855 / 1.127 / 2.879 | 0.863 / 1.143 / 2.911 |
| KiviDB 1.2.2, `--threads 32` | 0.839 / 1.039 / 1.223 | 0.863 / 1.103 / 1.375 | 0.871 / 1.255 / 2.895 | 0.879 / 1.255 / 2.911 |
| KiviDB 1.2.2, default workers (30) | 0.839 / 1.047 / 1.247 | 0.863 / 1.111 / 1.407 | 0.879 / 1.247 / 2.863 | 0.887 / 1.335 / 3.023 |
| Dragonfly 2.0.2, 32 proactor threads | 0.975 / 1.359 / 1.927 | 1.023 / 1.479 / 1.967 | 0.927 / 1.271 / 2.991 | 0.927 / 1.263 / 3.087 |
| Redis 8.10.3, 32 io-threads | 3.343 / 3.951 / 4.319 | 4.191 / 5.311 / 6.015 | 1.303 / 2.143 / 4.127 | 1.399 / 2.911 / 4.895 |
| Redis 8.10.3 Cluster, 32 primaries | 18.047 / 39.679 / 49.663 | 17.791 / 39.167 / 49.919 | 1.663 / 37.375 / 62.719 | 3.423 / 22.783 / 38.143 |
| Valkey 9.1.3, 32 io-threads | 4.159 / 9.663 / 10.431 | 6.783 / 23.167 / 24.703 | 1.623 / 2.527 / 4.543 | 1.847 / 2.895 / 5.151 |
| Garnet 2.2.5, own thread pool | 0.815 / 0.983 / 1.111 | 0.847 / 1.047 / 1.199 | 0.839 / 1.575 / 3.039 | 0.847 / 1.583 / 3.039 |

### 1.2.2 -> 1.3.0 on the same machines (median of the rounds)

| scenario | 1.2.2 `--threads 32` | 1.3.0 `--threads 32` | change | 1.2.2 default | 1.3.0 default | change |
|---|---:|---:|---:|---:|---:|---:|
| GET, pipeline 16 | 5.66M | 5.70M | +0.8% | 5.64M | 5.70M | +1.2% |
| SET, pipeline 16 | 5.49M | 5.46M | -0.5% | 5.46M | 5.47M | +0.2% |
| GET, no pipelining | 1.33M | 1.37M | +2.9% | 1.32M | 1.36M | +3.3% |
| SET, no pipelining | 1.32M | 1.36M | +2.9% | 1.30M | 1.36M | +4.1% |

### Bytes a key after the load (10M keys of 100 B), mean of the rounds (where the engine reports used_memory)

| engine | bytes a key |
|---|---:|
| KiviDB 1.3.0, `--threads 32` | 143.5 |
| KiviDB 1.3.0, default workers (30) | 143.5 |
| KiviDB 1.2.2, `--threads 32` | 143.5 |
| KiviDB 1.2.2, default workers (30) | 143.5 |
| Dragonfly 2.0.2, 32 proactor threads | 133.8 |
| Redis 8.10.3, 32 io-threads | 178.0 |
| Redis 8.10.3 Cluster, 32 primaries | 183.3 |
| Valkey 9.1.3, 32 io-threads | 167.0 |
| Garnet 2.2.5, own thread pool | not reported |

### CPU busy % over the measurement windows (32 vCPU server, 32 vCPU load generator)

| engine | load generator mean / max | server mean / max |
|---|---:|---:|
| KiviDB 1.3.0, `--threads 32` | 69.2 / 82.7 | 63.0 / 75.0 |
| KiviDB 1.3.0, default workers (30) | 69.1 / 83.0 | 61.7 / 73.0 |
| KiviDB 1.2.2, `--threads 32` | 68.7 / 82.0 | 65.3 / 77.0 |
| KiviDB 1.2.2, default workers (30) | 68.3 / 81.3 | 64.0 / 75.3 |
| Dragonfly 2.0.2, 32 proactor threads | 66.2 / 80.0 | 100.0 / 100.0 |
| Redis 8.10.3, 32 io-threads | 54.6 / 60.7 | 60.1 / 81.7 |
| Redis 8.10.3 Cluster, 32 primaries | 92.8 / 100.0 | 63.1 / 72.7 |
| Valkey 9.1.3, 32 io-threads | 40.8 / 46.7 | 72.7 / 95.3 |
| Garnet 2.2.5, own thread pool | 67.7 / 82.7 | 68.7 / 85.0 |
