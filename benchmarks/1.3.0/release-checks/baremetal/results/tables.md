### Ops/s per round

| scenario | build | r1 | r2 | r3 | r4 |
|---|---|---:|---:|---:|---:|
| GET, pipeline 16 | 1.3.0, 32 workers | 21.90M | 21.25M | 21.90M | 21.86M |
| GET, pipeline 16 | 1.2.2, 32 workers | 20.94M | 21.81M | 21.30M | 21.61M |
| GET, pipeline 16 | 1.3.0, default workers | 21.10M | 21.28M | 21.23M | 21.27M |
| SET, pipeline 16 | 1.3.0, 32 workers | 18.64M | 18.83M | 18.78M | 18.55M |
| SET, pipeline 16 | 1.2.2, 32 workers | 18.98M | 19.11M | 19.04M | 18.87M |
| SET, pipeline 16 | 1.3.0, default workers | 17.87M | 17.70M | 17.63M | 17.99M |
| GET, no pipelining | 1.3.0, 32 workers | 2.92M | 3.14M | 2.99M | 3.32M |
| GET, no pipelining | 1.2.2, 32 workers | 3.42M | 3.34M | 3.16M | 3.19M |
| GET, no pipelining | 1.3.0, default workers | 3.46M | 3.31M | 3.16M | 3.26M |
| SET, no pipelining | 1.3.0, 32 workers | 3.49M | 3.42M | 3.31M | 3.13M |
| SET, no pipelining | 1.2.2, 32 workers | 3.04M | 3.42M | 3.39M | 3.10M |
| SET, no pipelining | 1.3.0, default workers | 3.15M | 3.25M | 3.17M | 3.42M |

### Ops/s, median and range (4 rounds)

| scenario | 1.3.0, 32 workers | 1.2.2, 32 workers | 1.3.0, default workers | 1.3.0 vs 1.2.2 (median) | 1.3.0 default vs 1.2.2 |
|---|---:|---:|---:|---:|---:|
| GET, pipeline 16 | 21.88M (21.25M-21.90M, spread 3.0%) | 21.46M (20.94M-21.81M, spread 4.0%) | 21.25M (21.10M-21.28M, spread 0.9%) | +2.0% | -0.9% |
| SET, pipeline 16 | 18.71M (18.55M-18.83M, spread 1.4%) | 19.01M (18.87M-19.11M, spread 1.3%) | 17.79M (17.63M-17.99M, spread 2.0%) | -1.6% | -6.4% |
| GET, no pipelining | 3.06M (2.92M-3.32M, spread 13.1%) | 3.26M (3.16M-3.42M, spread 8.2%) | 3.28M (3.16M-3.46M, spread 9.0%) | -6.1% | +0.6% |
| SET, no pipelining | 3.36M (3.13M-3.49M, spread 10.7%) | 3.24M (3.04M-3.42M, spread 11.7%) | 3.21M (3.15M-3.42M, spread 8.3%) | +3.7% | -1.1% |

### Latency (ms), median of 4 rounds, pipeline 16 and no pipelining

| scenario | metric | 1.3.0, 32 workers | 1.2.2, 32 workers | 1.3.0, default workers | 1.3.0 vs 1.2.2 |
|---|---|---:|---:|---:|---:|
| GET, pipeline 16 | p50 | 0.199 (0.199-0.199) | 0.199 (0.199-0.199) | 0.207 (0.207-0.207) | +0.0% |
| GET, pipeline 16 | p99 | 0.359 (0.351-0.367) | 0.359 (0.351-0.367) | 0.363 (0.359-0.367) | +0.0% |
| GET, pipeline 16 | p99.9 | 0.439 (0.431-0.447) | 0.443 (0.431-0.447) | 0.439 (0.439-0.447) | -0.9% |
| SET, pipeline 16 | p50 | 0.251 (0.247-0.255) | 0.243 (0.239-0.247) | 0.271 (0.263-0.271) | +3.3% |
| SET, pipeline 16 | p99 | 0.439 (0.439-0.447) | 0.427 (0.423-0.431) | 0.459 (0.447-0.463) | +2.8% |
| SET, pipeline 16 | p99.9 | 0.535 (0.527-0.543) | 0.511 (0.503-0.519) | 0.539 (0.527-0.543) | +4.7% |
| GET, no pipelining | p50 | 0.371 (0.335-0.399) | 0.343 (0.327-0.359) | 0.339 (0.319-0.359) | +8.2% |
| GET, no pipelining | p99 | 0.651 (0.607-0.679) | 0.615 (0.591-0.631) | 0.619 (0.591-0.631) | +5.9% |
| GET, no pipelining | p99.9 | 0.735 (0.695-0.759) | 0.695 (0.671-0.711) | 0.703 (0.679-0.719) | +5.8% |
| SET, no pipelining | p50 | 0.331 (0.319-0.359) | 0.347 (0.327-0.375) | 0.351 (0.327-0.359) | -4.6% |
| SET, no pipelining | p99 | 0.607 (0.583-0.647) | 0.631 (0.599-0.655) | 0.631 (0.591-0.639) | -3.8% |
| SET, no pipelining | p99.9 | 0.691 (0.671-0.727) | 0.711 (0.679-0.735) | 0.715 (0.679-0.727) | -2.8% |

### Bytes a key (10M keys of 100 B), mean of 4 rounds

| 1.3.0, 32 workers | 1.2.2, 32 workers | 1.3.0, default workers |
|---:|---:|---:|
| 143.5 | 143.5 | 143.5 |

### CPU busy % during the measurement windows (64 vCPU machines; load generator is not pinned, server is on cores 0-31)

| build | client mean | client max | server mean | server max |
|---|---:|---:|---:|---:|
| 1.3.0, 32 workers | 77.3 | 94.8 | 47.9 | 51.0 |
| 1.2.2, 32 workers | 79.6 | 95.0 | 47.6 | 50.2 |
| 1.3.0, default workers | 76.1 | 95.0 | 46.1 | 48.5 |
