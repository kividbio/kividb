### Ops/s per round

| scenario | build | r1 | r2 | r3 | r4 |
|---|---|---:|---:|---:|---:|
| GET, pipeline 16 | 1.3.0, 32 workers | 20.88M | 21.82M | 20.95M | 20.95M |
| GET, pipeline 16 | 1.2.2, 32 workers | 21.99M | 21.52M | 20.93M | 22.36M |
| GET, pipeline 16 | 1.3.0, default workers | 21.46M | 20.77M | 20.36M | 21.30M |
| SET, pipeline 16 | 1.3.0, 32 workers | 18.79M | 18.63M | 18.80M | 18.71M |
| SET, pipeline 16 | 1.2.2, 32 workers | 19.12M | 18.97M | 19.01M | 18.78M |
| SET, pipeline 16 | 1.3.0, default workers | 18.02M | 17.49M | 17.46M | 18.07M |
| GET, no pipelining | 1.3.0, 32 workers | 3.40M | 3.13M | 3.21M | 3.23M |
| GET, no pipelining | 1.2.2, 32 workers | 3.20M | 3.07M | 3.42M | 3.00M |
| GET, no pipelining | 1.3.0, default workers | 3.05M | 2.90M | 3.20M | 3.22M |
| SET, no pipelining | 1.3.0, 32 workers | 3.33M | 3.58M | 3.17M | 3.52M |
| SET, no pipelining | 1.2.2, 32 workers | 3.47M | 3.28M | 3.10M | 3.28M |
| SET, no pipelining | 1.3.0, default workers | 3.12M | 3.41M | 3.40M | 3.43M |

### Ops/s, median and range (4 rounds)

| scenario | 1.3.0, 32 workers | 1.2.2, 32 workers | 1.3.0, default workers | 1.3.0 vs 1.2.2 (median) | 1.3.0 default vs 1.2.2 |
|---|---:|---:|---:|---:|---:|
| GET, pipeline 16 | 20.95M (20.88M-21.82M, spread 4.5%) | 21.76M (20.93M-22.36M, spread 6.6%) | 21.04M (20.36M-21.46M, spread 5.2%) | -3.7% | -3.3% |
| SET, pipeline 16 | 18.75M (18.63M-18.80M, spread 0.9%) | 18.99M (18.78M-19.12M, spread 1.8%) | 17.75M (17.46M-18.07M, spread 3.4%) | -1.3% | -6.5% |
| GET, no pipelining | 3.22M (3.13M-3.40M, spread 8.3%) | 3.14M (3.00M-3.42M, spread 13.4%) | 3.13M (2.90M-3.22M, spread 10.4%) | +2.7% | -0.2% |
| SET, no pipelining | 3.43M (3.17M-3.58M, spread 12.2%) | 3.28M (3.10M-3.47M, spread 11.4%) | 3.41M (3.12M-3.43M, spread 9.1%) | +4.3% | +3.7% |

### Latency (ms), median of 4 rounds, pipeline 16 and no pipelining

| scenario | metric | 1.3.0, 32 workers | 1.2.2, 32 workers | 1.3.0, default workers | 1.3.0 vs 1.2.2 |
|---|---|---:|---:|---:|---:|
| GET, pipeline 16 | p50 | 0.199 (0.199-0.199) | 0.199 (0.199-0.199) | 0.207 (0.207-0.215) | +0.0% |
| GET, pipeline 16 | p99 | 0.375 (0.359-0.375) | 0.355 (0.351-0.367) | 0.363 (0.359-0.375) | +5.6% |
| GET, pipeline 16 | p99.9 | 0.459 (0.439-0.463) | 0.435 (0.431-0.455) | 0.443 (0.431-0.455) | +5.5% |
| SET, pipeline 16 | p50 | 0.247 (0.247-0.255) | 0.247 (0.239-0.247) | 0.267 (0.263-0.271) | +0.0% |
| SET, pipeline 16 | p99 | 0.451 (0.447-0.455) | 0.427 (0.423-0.439) | 0.459 (0.455-0.463) | +5.6% |
| SET, pipeline 16 | p99.9 | 0.543 (0.543-0.551) | 0.511 (0.503-0.527) | 0.547 (0.535-0.551) | +6.3% |
| GET, no pipelining | p50 | 0.347 (0.327-0.359) | 0.359 (0.327-0.383) | 0.363 (0.351-0.399) | -3.3% |
| GET, no pipelining | p99 | 0.619 (0.599-0.631) | 0.639 (0.599-0.663) | 0.643 (0.623-0.687) | -3.1% |
| GET, no pipelining | p99.9 | 0.707 (0.679-0.719) | 0.723 (0.679-0.743) | 0.731 (0.703-0.767) | -2.2% |
| SET, no pipelining | p50 | 0.323 (0.303-0.351) | 0.343 (0.319-0.367) | 0.327 (0.319-0.359) | -5.8% |
| SET, no pipelining | p99 | 0.603 (0.567-0.631) | 0.619 (0.583-0.647) | 0.599 (0.591-0.639) | -2.6% |
| SET, no pipelining | p99.9 | 0.687 (0.663-0.719) | 0.711 (0.671-0.751) | 0.687 (0.679-0.727) | -3.4% |

### Bytes a key (10M keys of 100 B), mean of 4 rounds

| 1.3.0, 32 workers | 1.2.2, 32 workers | 1.3.0, default workers |
|---:|---:|---:|
| 143.5 | 143.5 | 143.5 |

### CPU busy % during the measurement windows (64 vCPU machines; load generator is not pinned, server is on cores 0-31)

| build | client mean | client max | server mean | server max |
|---|---:|---:|---:|---:|
| 1.3.0, 32 workers | 78.5 | 95.0 | 48.2 | 50.2 |
| 1.2.2, 32 workers | 78.6 | 95.0 | 47.6 | 50.8 |
| 1.3.0, default workers | 74.4 | 95.0 | 46.3 | 48.5 |
