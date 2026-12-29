### Ops/s, median and range of the rounds

| engine | GET, pipeline 16 | SET, pipeline 16 | GET, no pipelining | SET, no pipelining |
|---|---:|---:|---:|---:|
| KiviDB 1.3.0, `--threads 32` | 7.11M (7.06M-7.20M) | 6.69M (6.60M-6.82M) | 1.54M (1.53M-1.54M) | 1.52M (1.51M-1.52M) |
| KiviDB 1.3.0, default workers (30) | 7.19M (6.98M-7.19M) | 6.64M (6.64M-6.73M) | 1.52M (1.51M-1.52M) | 1.49M (1.49M-1.50M) |
| KiviDB 1.2.2, `--threads 32` | 7.14M (6.96M-7.17M) | 6.57M (6.47M-6.67M) | 1.47M (1.46M-1.47M) | 1.45M (1.44M-1.45M) |
| KiviDB 1.2.2, default workers (30) | 7.10M (7.01M-7.11M) | 6.52M (6.44M-6.68M) | 1.44M (1.43M-1.44M) | 1.41M (1.41M-1.42M) |

### Ops/s per round (3 rounds)

| scenario | engine | r1 | r2 | r3 |
|---|---|---:|---:|---:|
| GET, pipeline 16 | KiviDB 1.3.0, `--threads 32` | 7.06M | 7.11M | 7.20M |
| GET, pipeline 16 | KiviDB 1.3.0, default workers (30) | 6.98M | 7.19M | 7.19M |
| GET, pipeline 16 | KiviDB 1.2.2, `--threads 32` | 7.14M | 6.96M | 7.17M |
| GET, pipeline 16 | KiviDB 1.2.2, default workers (30) | 7.10M | 7.01M | 7.11M |
| SET, pipeline 16 | KiviDB 1.3.0, `--threads 32` | 6.60M | 6.69M | 6.82M |
| SET, pipeline 16 | KiviDB 1.3.0, default workers (30) | 6.64M | 6.73M | 6.64M |
| SET, pipeline 16 | KiviDB 1.2.2, `--threads 32` | 6.47M | 6.67M | 6.57M |
| SET, pipeline 16 | KiviDB 1.2.2, default workers (30) | 6.52M | 6.44M | 6.68M |
| GET, no pipelining | KiviDB 1.3.0, `--threads 32` | 1.53M | 1.54M | 1.54M |
| GET, no pipelining | KiviDB 1.3.0, default workers (30) | 1.52M | 1.51M | 1.52M |
| GET, no pipelining | KiviDB 1.2.2, `--threads 32` | 1.46M | 1.47M | 1.47M |
| GET, no pipelining | KiviDB 1.2.2, default workers (30) | 1.44M | 1.44M | 1.43M |
| SET, no pipelining | KiviDB 1.3.0, `--threads 32` | 1.51M | 1.52M | 1.52M |
| SET, no pipelining | KiviDB 1.3.0, default workers (30) | 1.49M | 1.50M | 1.49M |
| SET, no pipelining | KiviDB 1.2.2, `--threads 32` | 1.44M | 1.45M | 1.45M |
| SET, no pipelining | KiviDB 1.2.2, default workers (30) | 1.42M | 1.41M | 1.41M |

### Latency (ms), median of the rounds: p50 / p99 / p99.9

| engine | GET, pipeline 16 | SET, pipeline 16 | GET, no pipelining | SET, no pipelining |
|---|---:|---:|---:|---:|
| KiviDB 1.3.0, `--threads 32` | 0.663 / 1.031 / 1.511 | 0.703 / 1.095 / 1.551 | 0.759 / 1.367 / 2.991 | 0.775 / 1.383 / 3.039 |
| KiviDB 1.3.0, default workers (30) | 0.655 / 1.023 / 1.487 | 0.703 / 1.111 / 1.559 | 0.783 / 1.359 / 3.023 | 0.783 / 1.431 / 3.071 |
| KiviDB 1.2.2, `--threads 32` | 0.655 / 1.039 / 1.511 | 0.711 / 1.135 / 1.687 | 0.791 / 1.495 / 3.071 | 0.799 / 1.535 / 3.119 |
| KiviDB 1.2.2, default workers (30) | 0.663 / 1.047 / 1.535 | 0.703 / 1.143 / 1.807 | 0.807 / 1.551 / 3.263 | 0.815 / 1.543 / 3.391 |

### 1.2.2 -> 1.3.0 on the same machines (median of the rounds)

| scenario | 1.2.2 `--threads 32` | 1.3.0 `--threads 32` | change | 1.2.2 default | 1.3.0 default | change |
|---|---:|---:|---:|---:|---:|---:|
| GET, pipeline 16 | 7.14M | 7.11M | -0.4% | 7.10M | 7.19M | +1.2% |
| SET, pipeline 16 | 6.57M | 6.69M | +1.9% | 6.52M | 6.64M | +1.9% |
| GET, no pipelining | 1.47M | 1.54M | +5.1% | 1.44M | 1.52M | +5.0% |
| SET, no pipelining | 1.45M | 1.52M | +4.9% | 1.41M | 1.49M | +6.0% |

### Bytes a key after the load (10M keys of 100 B), mean of the rounds (where the engine reports used_memory)

| engine | bytes a key |
|---|---:|
| KiviDB 1.3.0, `--threads 32` | 143.5 |
| KiviDB 1.3.0, default workers (30) | 143.5 |
| KiviDB 1.2.2, `--threads 32` | 143.5 |
| KiviDB 1.2.2, default workers (30) | 143.5 |

### CPU busy % over the measurement windows (32 vCPU server, 32 vCPU load generator)

| engine | load generator mean / max | server mean / max |
|---|---:|---:|
| KiviDB 1.3.0, `--threads 32` | 72.6 / 87.0 | 69.7 / 81.3 |
| KiviDB 1.3.0, default workers (30) | 71.9 / 86.7 | 69.1 / 80.7 |
| KiviDB 1.2.2, `--threads 32` | 71.4 / 86.0 | 71.7 / 83.7 |
| KiviDB 1.2.2, default workers (30) | 71.2 / 85.7 | 71.3 / 83.3 |
