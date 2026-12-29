
### 100 B values

| Engine | Workload | ops/s | min-max | p50 / p99 / p99.9 ms | Server CPU | Client CPU | Limit |
|---|---|---:|---:|---:|---:|---:|---|
| KiviDB 1.3.0, --threads 32 | GET, pipeline 1 | 1.60M | 1.58M-1.72M | 0.75 / 1.20 / 2.29 | 96% | 95% | client |
| KiviDB 1.3.0, default workers (30) | GET, pipeline 1 | 1.68M | 1.67M-1.70M | 0.72 / 1.08 / 2.13 | 94% | 95% | client |
| KiviDB 1.2.2, --threads 32 | GET, pipeline 1 | 1.60M | 1.58M-1.67M | 0.75 / 1.16 / 2.58 | 98% | 95% | client |
| KiviDB 1.3.0, --threads 32 | GET, pipeline 16 | 11.21M | 11.17M-11.25M | 0.41 / 0.81 / 1.46 | 95% | 92% | client |
| KiviDB 1.3.0, default workers (30) | GET, pipeline 16 | 11.20M | 11.10M-11.27M | 0.41 / 0.69 / 1.14 | 92% | 92% | client |
| KiviDB 1.2.2, --threads 32 | GET, pipeline 16 | 10.71M | 10.70M-10.80M | 0.42 / 0.86 / 1.53 | 96% | 91% | client |
| KiviDB 1.3.0, --threads 32 | SET, pipeline 1 | 1.61M | 1.60M-1.62M | 0.74 / 1.19 / 2.61 | 97% | 95% | client |
| KiviDB 1.3.0, default workers (30) | SET, pipeline 1 | 1.67M | 1.57M-1.67M | 0.72 / 1.08 / 2.14 | 94% | 95% | client |
| KiviDB 1.2.2, --threads 32 | SET, pipeline 1 | 1.64M | 1.59M-1.65M | 0.72 / 1.13 / 2.86 | 99% | 95% | client |
| KiviDB 1.3.0, --threads 32 | SET, pipeline 16 | 8.78M | 8.74M-8.86M | 0.52 / 1.16 / 1.75 | 91% | 79% |  |
| KiviDB 1.3.0, default workers (30) | SET, pipeline 16 | 8.73M | 8.72M-8.82M | 0.54 / 0.97 / 1.32 | 88% | 79% |  |
| KiviDB 1.2.2, --threads 32 | SET, pipeline 16 | 8.57M | 8.55M-8.63M | 0.54 / 1.14 / 1.74 | 92% | 78% |  |

### 1 KB values

| Engine | Workload | ops/s | min-max | p50 / p99 / p99.9 ms | Server CPU | Client CPU | Limit |
|---|---|---:|---:|---:|---:|---:|---|
| KiviDB 1.3.0, --threads 32 | GET, pipeline 1 | 1.53M | 1.53M-1.62M | 0.77 / 1.27 / 2.53 | 97% | 95% | client |
| KiviDB 1.3.0, default workers (30) | GET, pipeline 1 | 1.61M | 1.54M-1.64M | 0.74 / 1.11 / 2.25 | 94% | 95% | client+nic |
| KiviDB 1.2.2, --threads 32 | GET, pipeline 1 | 1.57M | 1.55M-1.61M | 0.76 / 1.14 / 2.69 | 100% | 95% | client+nic |
| KiviDB 1.3.0, --threads 32 | GET, pipeline 16 | 1.88M | 1.87M-1.88M | 1.18 / 7.39 / 8.13 | 46% | 44% | nic |
| KiviDB 1.3.0, default workers (30) | GET, pipeline 16 | 1.87M | 1.87M-1.87M | 1.19 / 7.36 / 8.00 | 45% | 45% | nic |
| KiviDB 1.2.2, --threads 32 | GET, pipeline 16 | 1.88M | 1.87M-1.88M | 1.18 / 7.36 / 8.10 | 47% | 44% | nic |
| KiviDB 1.3.0, --threads 32 | SET, pipeline 1 | 1.56M | 1.55M-1.57M | 0.78 / 1.22 / 2.78 | 97% | 95% | client+nic |
| KiviDB 1.3.0, default workers (30) | SET, pipeline 1 | 1.56M | 1.56M-1.58M | 0.78 / 1.14 / 2.35 | 94% | 95% | client+nic |
| KiviDB 1.2.2, --threads 32 | SET, pipeline 1 | 1.55M | 1.48M-1.55M | 0.77 / 1.18 / 3.04 | 99% | 95% | client+nic |
| KiviDB 1.3.0, --threads 32 | SET, pipeline 16 | 2.80M | 2.80M-2.81M | 0.77 / 7.01 / 7.58 | 50% | 38% | nic |
| KiviDB 1.3.0, default workers (30) | SET, pipeline 16 | 2.80M | 2.79M-2.82M | 0.73 / 7.13 / 7.62 | 54% | 38% | nic |
| KiviDB 1.2.2, --threads 32 | SET, pipeline 16 | 2.80M | 2.79M-2.80M | 0.75 / 7.07 / 7.71 | 53% | 38% | nic |

### 2 KB values

| Engine | Workload | ops/s | min-max | p50 / p99 / p99.9 ms | Server CPU | Client CPU | Limit |
|---|---|---:|---:|---:|---:|---:|---|
| KiviDB 1.3.0, --threads 32 | GET, pipeline 1 | 922K | 920K-923K | 1.18 / 2.81 / 4.32 | 80% | 86% | nic |
| KiviDB 1.3.0, default workers (30) | GET, pipeline 1 | 922K | 919K-923K | 1.19 / 2.73 / 4.29 | 78% | 86% | nic |
| KiviDB 1.2.2, --threads 32 | GET, pipeline 1 | 922K | 920K-924K | 1.20 / 2.78 / 4.38 | 81% | 86% | nic |
| KiviDB 1.3.0, --threads 32 | GET, pipeline 16 | 942K | 941K-950K | 6.97 / 9.21 / 9.98 | 42% | 42% | nic |
| KiviDB 1.3.0, default workers (30) | GET, pipeline 16 | 951K | 941K-980K | 3.21 / 9.15 / 9.92 | 41% | 42% | nic |
| KiviDB 1.2.2, --threads 32 | GET, pipeline 16 | 949K | 944K-956K | 3.54 / 9.21 / 10.05 | 42% | 41% | nic |
| KiviDB 1.3.0, --threads 32 | SET, pipeline 1 | 1.28M | 1.28M-1.30M | 0.93 / 1.53 / 3.34 | 98% | 95% | client+nic |
| KiviDB 1.3.0, default workers (30) | SET, pipeline 1 | 1.27M | 1.26M-1.31M | 0.94 / 1.50 / 2.94 | 94% | 95% | client+nic |
| KiviDB 1.2.2, --threads 32 | SET, pipeline 1 | 1.26M | 1.23M-1.27M | 0.94 / 1.55 / 3.29 | 99% | 95% | client+nic |
| KiviDB 1.3.0, --threads 32 | SET, pipeline 16 | 1.43M | 1.43M-1.46M | 1.19 / 9.15 / 10.05 | 35% | 27% | nic |
| KiviDB 1.3.0, default workers (30) | SET, pipeline 16 | 1.43M | 1.43M-1.43M | 0.94 / 9.15 / 9.98 | 41% | 27% | nic |
| KiviDB 1.2.2, --threads 32 | SET, pipeline 16 | 1.43M | 1.43M-1.43M | 1.04 / 9.15 / 10.11 | 40% | 28% | nic |

### MGET and MSET of 10 keys, 100 B, pipeline 1 (commands/s; keys/s is ten times that)

| Engine | MGET10 | p50 / p99 / p99.9 ms | MSET10 | p50 / p99 / p99.9 ms | Client CPU (MGET / MSET) | Limit (MGET / MSET) |
|---|---:|---:|---:|---:|---:|---|
| KiviDB 1.3.0, --threads 32 | 1.21M | 0.97 / 1.39 / 4.08 | 615K | 1.94 / 2.86 / 5.57 | 95% / 69% | client / - |
| KiviDB 1.3.0, default workers (30) | 1.19M | 0.99 / 1.45 / 3.76 | 600K | 2.00 / 2.73 / 5.15 | 95% / 67% | client / - |
| KiviDB 1.2.2, --threads 32 | 1.20M | 0.97 / 1.42 / 4.01 | 591K | 2.02 / 2.99 / 5.79 | 95% / 67% | client / - |

### GET throughput by pipeline depth, 100 B, 300 connections

| Engine | depth 1 | depth 4 | depth 16 | depth 64 |
|---|---:|---:|---:|---:|
| KiviDB 1.3.0, --threads 32 | 1.21M | 4.33M | 11.21M (client) | 17.46M (client+nic) |
| KiviDB 1.3.0, default workers (30) | 1.21M | 4.34M | 11.20M (client) | 17.16M (client+nic) |
| KiviDB 1.2.2, --threads 32 | 1.18M | 4.17M | 10.71M (client) | 17.45M (client+nic) |
| Garnet 2.2.5 | - | - | - | - |
| Dragonfly 2.0.2 | - | - | - | - |
| Redis Cluster 8.10.3 (32 shards) | - | - | - | - |
| Redis 8.10.3, io-threads 24 | - | - | - | - |
| Valkey 9.1.3, io-threads 24 | - | - | - | - |

### Server CPU per request, GET 100 B, 300 connections (µs, total (user / kernel))

| Engine | depth 1 | depth 4 | depth 16 | depth 64 |
|---|---:|---:|---:|---:|
| KiviDB 1.3.0, --threads 32 | 23.31 (4.95 / 18.20) | 6.74 (2.05 / 4.70) | 2.71 (1.30 / 1.41) | 1.83 (1.13 / 0.71) |
| KiviDB 1.3.0, default workers (30) | 22.79 (4.80 / 17.97) | 6.58 (2.02 / 4.55) | 2.64 (1.29 / 1.34) | 1.76 (1.10 / 0.67) |
| KiviDB 1.2.2, --threads 32 | 24.00 (4.74 / 19.26) | 7.13 (2.04 / 5.09) | 2.87 (1.33 / 1.53) | 1.83 (1.11 / 0.72) |
| Garnet 2.2.5 | - | - | - | - |
| Dragonfly 2.0.2 | - | - | - | - |
| Redis Cluster 8.10.3 (32 shards) | - | - | - | - |
| Redis 8.10.3, io-threads 24 | - | - | - | - |
| Valkey 9.1.3, io-threads 24 | - | - | - | - |

### Server CPU per request, 100 B (µs, total (user / kernel))

| Engine | GET p1 | GET p16 | SET p1 | SET p16 |
|---|---:|---:|---:|---:|
| KiviDB 1.3.0, --threads 32 | 19.25 (3.96 / 15.29) | 2.71 (1.30 / 1.41) | 19.17 (4.27 / 15.00) | 3.32 (1.57 / 1.75) |
| KiviDB 1.3.0, default workers (30) | 17.85 (3.58 / 14.23) | 2.64 (1.29 / 1.34) | 18.06 (3.96 / 14.13) | 3.24 (1.54 / 1.69) |
| KiviDB 1.2.2, --threads 32 | 19.66 (3.76 / 15.88) | 2.87 (1.33 / 1.53) | 19.29 (3.83 / 15.62) | 3.43 (1.59 / 1.81) |
| Garnet 2.2.5 | - | - | - | - |
| Dragonfly 2.0.2 | - | - | - | - |
| Redis Cluster 8.10.3 (32 shards) | - | - | - | - |
| Redis 8.10.3, io-threads 24 | - | - | - | - |
| Valkey 9.1.3, io-threads 24 | - | - | - | - |

### 1.3.0 against 1.2.2 (median, [min - max] of the rounds)

| Scenario | 1.2.2 | 1.3.0 | Change | Beyond spread? | p99 ms, old → new | server µs/req, old → new |
|---|---:|---:|---:|---|---:|---:|
| 100 B GET p1 | 1.60M [1.58M - 1.67M] (3) | 1.60M [1.58M - 1.72M] (3) | -0.2% | no | 1.16 → 1.20 | 19.66 → 19.25 |
| 100 B GET p16 | 10.71M [10.70M - 10.80M] (3) | 11.21M [11.17M - 11.25M] (3) | +4.7% | faster | 0.86 → 0.81 | 2.87 → 2.71 |
| 100 B SET p1 | 1.64M [1.59M - 1.65M] (3) | 1.61M [1.60M - 1.62M] (3) | -2.0% | no | 1.13 → 1.19 | 19.29 → 19.17 |
| 100 B SET p16 | 8.57M [8.55M - 8.63M] (3) | 8.78M [8.74M - 8.86M] (3) | +2.5% | faster | 1.14 → 1.16 | 3.43 → 3.32 |
| 1 KB GET p1 | 1.57M [1.55M - 1.61M] (3) | 1.53M [1.53M - 1.62M] (3) | -2.2% | no | 1.14 → 1.27 | 20.32 → 20.21 |
| 1 KB GET p16 | 1.88M [1.87M - 1.88M] (3) | 1.88M [1.87M - 1.88M] (3) | -0.2% | no (NIC) | 7.36 → 7.39 | 8.00 → 7.93 |
| 1 KB SET p1 | 1.55M [1.48M - 1.55M] (3) | 1.56M [1.55M - 1.57M] (3) | +0.6% | no (NIC) | 1.18 → 1.22 | 20.45 → 19.98 |
| 1 KB SET p16 | 2.80M [2.79M - 2.80M] (3) | 2.80M [2.80M - 2.81M] (3) | +0.0% | faster | 7.07 → 7.01 | 6.06 → 5.66 |
| 2 KB GET p1 | 922K [920K - 924K] (3) | 922K [920K - 923K] (3) | -0.0% | no (NIC) | 2.78 → 2.81 | 28.11 → 27.59 |
| 2 KB GET p16 | 949K [944K - 956K] (3) | 942K [941K - 950K] (3) | -0.8% | no (NIC) | 9.21 → 9.21 | 14.16 → 14.17 |
| 2 KB SET p1 | 1.26M [1.23M - 1.27M] (3) | 1.28M [1.28M - 1.30M] (3) | +2.2% | faster | 1.55 → 1.53 | 25.14 → 24.53 |
| 2 KB SET p16 | 1.43M [1.43M - 1.43M] (3) | 1.43M [1.43M - 1.46M] (3) | +0.1% | faster | 9.15 → 9.15 | 9.06 → 7.85 |
| 100 B MGET10 p1 | 1.20M [1.16M - 1.20M] (3) | 1.21M [1.18M - 1.21M] (3) | +1.3% | no | 1.42 → 1.39 | 26.67 → 26.31 |
| 100 B MSET10 p1 | 591K [584K - 597K] (3) | 615K [613K - 617K] (3) | +4.1% | faster | 2.99 → 2.86 | 53.57 → 51.46 |
| 100 B GET p1 | 1.18M [1.17M - 1.19M] (3) | 1.21M [1.20M - 1.23M] (3) | +2.3% | faster | 0.51 → 0.50 | 24.00 → 23.31 |
| 100 B GET p4 | 4.17M [4.13M - 4.23M] (3) | 4.33M [4.31M - 4.37M] (3) | +3.9% | faster | 0.60 → 0.57 | 7.13 → 6.74 |
| 100 B GET p64 | 17.45M [17.38M - 17.46M] (3) | 17.46M [17.33M - 17.53M] (3) | +0.1% | no (NIC) | 1.61 → 1.66 | 1.83 → 1.83 |
