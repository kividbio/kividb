# Profiling: cb78c223 against 1.2.2 (same session) and the recorded 1.3.0 (957b0f11) session

CPU microseconds per request (median of 3 rounds, range in brackets). Flag: cb78c223's whole range above the other build's whole range = higher beyond spread.

## Rows where cb78c223 costs more CPU per request than 1.2.2 or than the recorded 1.3.0 beyond the spread

| build | workload | recorded 1.3.0 | cb78c223 | 1.2.2 session | 1.2.2 recorded | cb78c223 vs 1.2.2 | vs 1.2.2 | cb78c223 vs recorded | vs recorded |
|---|---|---:|---:|---:|---:|---:|---|---:|---|
| --threads 16 | get-p1 | 18.57 | 19.50 (19.45-20.14) | 20.02 | 19.87 | -2.6% | within spread | +5.0% | cb78c223 higher (beyond spread) |
| default workers | get-p1 | 16.76 | 17.98 (17.23-18.23) | 18.85 | 17.53 | -4.6% | cb78c223 lower (beyond spread) | +7.3% | cb78c223 higher (beyond spread) |

## Every row

| build | workload | recorded 1.3.0 | cb78c223 (range) | 1.2.2 session (range) | 1.2.2 recorded | cb78c223 vs 1.2.2 | vs 1.2.2 | cb78c223 vs recorded 1.3.0 | vs recorded | session 1.2.2 vs recorded 1.2.2 | ops/s: recorded 1.3.0 / cb78c223 / 1.2.2 session / 1.2.2 recorded | syscalls/req cb78c223 / 1.2.2 / recorded | load gen busy |
|---|---|---:|---:|---:|---:|---:|---|---:|---|---:|---|---|---:|
| --threads 16 | get-p1 | 18.57 | 19.50 (19.45-20.14) | 20.02 (19.92-20.92) | 19.87 | -2.6% | within spread | +5.0% | cb78c223 higher (beyond spread) | +0.7% | 0.87M / 0.79M / 0.82M / 0.83M | 0.95 / 0.55 / 0.65 | 100% |
| --threads 16 | get-p16 | 2.89 | 2.88 (2.87-2.90) | 3.02 (2.99-3.03) | 3.00 | -4.6% | cb78c223 lower (beyond spread) | -0.5% | within spread | +0.5% | 4.94M / 4.82M / 4.71M / 4.91M | 0.11 / 0.11 / 0.11 | 90% |
| --threads 16 | set-p1 | 18.99 | 19.40 (19.39-20.30) | 20.61 (20.50-21.30) | 19.92 | -5.8% | cb78c223 lower (beyond spread) | +2.2% | within spread | +3.5% | 0.86M / 0.82M / 0.81M / 0.84M | 0.78 / 0.48 / 0.63 | 100% |
| --threads 16 | set-p16 | 3.32 | 3.33 (3.33-3.35) | 3.52 (3.49-3.52) | 3.52 | -5.5% | cb78c223 lower (beyond spread) | +0.2% | within spread | +0.1% | 4.49M / 4.47M / 4.27M / 4.28M | 0.13 / 0.14 / 0.13 | 85% |
| default workers | get-p1 | 16.76 | 17.98 (17.23-18.23) | 18.85 (18.83-19.01) | 17.53 | -4.6% | cb78c223 lower (beyond spread) | +7.3% | cb78c223 higher (beyond spread) | +7.6% | 0.86M / 0.78M / 0.76M / 0.83M | 0.69 / 0.48 / 0.45 | 100% |
| default workers | get-p16 | 2.71 | 2.73 (2.72-2.76) | 2.86 (2.85-2.87) | 2.87 | -4.5% | cb78c223 lower (beyond spread) | +0.4% | within spread | -0.4% | 5.02M / 4.80M / 4.67M / 4.74M | 0.10 / 0.09 / 0.08 | 90% |
| default workers | set-p1 | 17.53 | 17.68 (17.57-18.37) | 18.36 (18.32-19.36) | 17.97 | -3.7% | within spread | +0.8% | within spread | +2.2% | 0.82M / 0.82M / 0.80M / 0.81M | 0.53 / 0.32 / 0.47 | 99% |
| default workers | set-p16 | 3.13 | 3.15 (3.14-3.17) | 3.32 (3.30-3.35) | 3.29 | -5.0% | cb78c223 lower (beyond spread) | +0.9% | within spread | +1.0% | 4.30M / 4.25M / 4.06M / 4.09M | 0.11 / 0.11 / 0.10 | 83% |

## Redis 8.10.3 (io-threads 8), session against recorded (the control)

| workload | recorded us/req | session us/req | change | ops/s recorded | ops/s session |
|---|---:|---:|---:|---:|---:|
| get-p1 | 15.13 | 16.34 | +8.0% | 0.54M | 0.49M |
| get-p16 | 3.10 | 5.20 | +67.7% | 1.49M | 1.49M |
| set-p1 | 14.44 | 15.47 | +7.2% | 0.57M | 0.53M |
| set-p16 | 2.73 | 2.89 | +6.0% | 1.31M | 1.30M |

## Where the CPU goes, cb78c223 (--threads 16) against recorded 1.3.0 and 1.2.2 session, microseconds per request

**get-p1**

| category | recorded 1.3.0 | cb78c223 | 1.2.2 session |
|---|---:|---:|---:|
| building replies | 0.05 | 0.05 | 0.04 |
| command execution | 1.27 | 1.38 | 1.37 |
| event loop and connection handling | 2.28 | 2.61 | 2.17 |
| kernel: network I/O | 14.08 | 14.67 | 15.62 |
| kernel: thread sleep/wake | 0.55 | 0.71 | 0.57 |
| locks and atomics | 0.16 | 0.16 | 0.17 |
| memory allocation | 0.06 | 0.06 | 0.06 |
| other user space | 0.00 | 0.00 | 0.00 |
| parsing requests | 0.08 | 0.09 | 0.12 |

**get-p16**

| category | recorded 1.3.0 | cb78c223 | 1.2.2 session |
|---|---:|---:|---:|
| building replies | 0.03 | 0.02 | 0.02 |
| command execution | 0.74 | 0.75 | 0.78 |
| event loop and connection handling | 0.32 | 0.32 | 0.32 |
| kernel: network I/O | 1.50 | 1.50 | 1.59 |
| kernel: thread sleep/wake | 0.08 | 0.08 | 0.09 |
| locks and atomics | 0.13 | 0.12 | 0.13 |
| memory allocation | 0.03 | 0.03 | 0.03 |
| other user space | 0.00 | 0.00 | 0.00 |
| parsing requests | 0.06 | 0.05 | 0.05 |

**set-p1**

| category | recorded 1.3.0 | cb78c223 | 1.2.2 session |
|---|---:|---:|---:|
| building replies | 0.01 | 0.02 | 0.01 |
| command execution | 1.86 | 1.92 | 1.94 |
| event loop and connection handling | 2.25 | 2.38 | 2.11 |
| kernel: network I/O | 14.17 | 14.33 | 15.77 |
| kernel: thread sleep/wake | 0.56 | 0.66 | 0.61 |
| locks and atomics | 0.02 | 0.02 | 0.04 |
| memory allocation | 0.06 | 0.06 | 0.05 |
| other user space | 0.00 | 0.00 | 0.00 |
| parsing requests | 0.10 | 0.10 | 0.12 |

**set-p16**

| category | recorded 1.3.0 | cb78c223 | 1.2.2 session |
|---|---:|---:|---:|
| building replies | 0.01 | 0.01 | 0.01 |
| command execution | 1.13 | 1.12 | 1.23 |
| event loop and connection handling | 0.29 | 0.29 | 0.28 |
| kernel: network I/O | 1.61 | 1.61 | 1.69 |
| kernel: thread sleep/wake | 0.15 | 0.17 | 0.17 |
| locks and atomics | 0.02 | 0.02 | 0.03 |
| memory allocation | 0.03 | 0.03 | 0.03 |
| other user space | 0.00 | 0.00 | 0.00 |
| parsing requests | 0.08 | 0.07 | 0.07 |

## Instructions per command (callgrind): cb78c223 against recorded 1.3.0 (957b0f11), 1.2.2 and Redis

| workload | recorded 1.3.0 | cb78c223 | cb78c223 vs recorded | 1.2.2 session | 1.2.2 recorded | cb78c223 vs 1.2.2 | Redis session | Redis recorded |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| GET-100 | 3,156 | 3,140 | -0.5% | 3,168 | 3,180 | -0.9% | 4,156 | 4,150 |
| SET-100 | 3,812 | 3,780 | -0.9% | 3,862 | 3,852 | -2.1% | 5,511 | 5,510 |
| GET-1K | 3,658 | 3,710 | +1.4% | 3,678 | 3,768 | +0.8% | 4,287 | 4,279 |
| SET-1K | 3,960 | 3,962 | +0.1% | 4,002 | 3,994 | -1.0% | 5,664 | 5,666 |
| MIX-100 | 6,982 | 6,950 | -0.5% | 7,041 | 7,050 | -1.3% | 9,720 | 9,717 |
| INCR | 4,380 | 4,389 | +0.2% | 4,413 | 4,409 | -0.5% | 4,555 | 4,550 |
| DEL | 4,241 | 4,210 | -0.7% | 4,278 | 4,296 | -1.6% | 4,540 | 4,546 |
| GET-100-TTL | 3,225 | 3,216 | -0.3% | 3,240 | 3,236 | -0.7% | 4,189 | 4,184 |
