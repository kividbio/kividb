### CPU time per request (median of the rounds)

| engine, workload | ops/s | CPU us / request (range over rounds) | user | kernel | system calls / request | busiest thread | threads busy (cores in all) | load generator busy |
|---|---|---|---|---|---|---|---|---|
| KiviDB 1.3.0, --threads 16, GET, pipeline 1 | 0.79M | 19.50 (19.45-20.14) | 4.46 | 15.23 | 0.95 | worker 1.05 cores | 16 (16.5) | 100% |
| KiviDB 1.3.0, --threads 16, GET, pipeline 16 | 4.82M | 2.88 (2.87-2.90) | 1.32 | 1.59 | 0.11 | worker 0.91 cores | 16 (14.0) | 90% |
| KiviDB 1.3.0, --threads 16, SET, pipeline 1 | 0.82M | 19.40 (19.39-20.30) | 4.52 | 14.89 | 0.78 | worker 1.01 cores | 16 (16.0) | 100% |
| KiviDB 1.3.0, --threads 16, SET, pipeline 16 | 4.47M | 3.33 (3.33-3.35) | 1.56 | 1.77 | 0.13 | worker 0.95 cores | 16 (14.9) | 85% |
| KiviDB 1.3.0, default workers, GET, pipeline 1 | 0.78M | 17.98 (17.23-18.23) | 3.94 | 14.05 | 0.69 | worker 1.02 cores | 14 (14.1) | 100% |
| KiviDB 1.3.0, default workers, GET, pipeline 16 | 4.80M | 2.73 (2.72-2.76) | 1.26 | 1.46 | 0.10 | worker 0.96 cores | 14 (13.1) | 90% |
| KiviDB 1.3.0, default workers, SET, pipeline 1 | 0.82M | 17.68 (17.57-18.37) | 4.14 | 13.66 | 0.53 | worker 1.04 cores | 14 (14.4) | 99% |
| KiviDB 1.3.0, default workers, SET, pipeline 16 | 4.25M | 3.15 (3.14-3.17) | 1.47 | 1.69 | 0.11 | worker 0.97 cores | 14 (13.4) | 83% |
| KiviDB 1.2.2, --threads 16, GET, pipeline 1 | 0.82M | 20.02 (19.92-20.92) | 3.75 | 16.27 | 0.55 | worker 1.04 cores | 16 (16.4) | 99% |
| KiviDB 1.2.2, --threads 16, GET, pipeline 16 | 4.71M | 3.02 (2.99-3.03) | 1.31 | 1.70 | 0.11 | worker 0.90 cores | 16 (14.0) | 90% |
| KiviDB 1.2.2, --threads 16, SET, pipeline 1 | 0.81M | 20.61 (20.50-21.30) | 4.10 | 16.52 | 0.48 | worker 1.04 cores | 16 (16.5) | 99% |
| KiviDB 1.2.2, --threads 16, SET, pipeline 16 | 4.27M | 3.52 (3.49-3.52) | 1.58 | 1.92 | 0.14 | worker 0.95 cores | 16 (15.0) | 83% |
| KiviDB 1.2.2, default workers, GET, pipeline 1 | 0.76M | 18.85 (18.83-19.01) | 3.60 | 15.28 | 0.48 | worker 1.03 cores | 14 (14.4) | 100% |
| KiviDB 1.2.2, default workers, GET, pipeline 16 | 4.67M | 2.86 (2.85-2.87) | 1.26 | 1.60 | 0.09 | worker 0.97 cores | 14 (13.3) | 89% |
| KiviDB 1.2.2, default workers, SET, pipeline 1 | 0.80M | 18.36 (18.32-19.36) | 3.69 | 14.76 | 0.32 | worker 1.04 cores | 14 (14.6) | 98% |
| KiviDB 1.2.2, default workers, SET, pipeline 16 | 4.06M | 3.32 (3.30-3.35) | 1.52 | 1.82 | 0.11 | worker 0.97 cores | 14 (13.5) | 82% |
| Redis 8.10.3, io-threads 8, GET, pipeline 1 | 0.49M | 16.34 (16.17-16.43) | 3.55 | 12.62 | 2.09 | io_thd_6 1.04 cores | 8 (8.1) | 85% |
| Redis 8.10.3, io-threads 8, GET, pipeline 16 | 1.49M | 5.20 (4.98-5.31) | 2.04 | 3.16 | 3.43 | redis-server 1.04 cores | 8 (7.7) | 39% |
| Redis 8.10.3, io-threads 8, SET, pipeline 1 | 0.53M | 15.47 (15.31-15.67) | 3.32 | 12.13 | 2.11 | io_thd_5 1.04 cores | 8 (8.1) | 86% |
| Redis 8.10.3, io-threads 8, SET, pipeline 16 | 1.30M | 2.89 (2.71-2.90) | 1.55 | 1.29 | 0.29 | redis-server 1.07 cores | 8 (3.8) | 35% |

### Where the CPU goes (microseconds of CPU per request, median of the rounds; share of the total in brackets)

**KiviDB 1.3.0, --threads 16**

| Where | get-p1 | get-p16 | set-p1 | set-p16 |
|---|---:|---:|---:|---:|
| kernel: network I/O (syscalls, io_uring, TCP, softirq) | 14.67 (75%) | 1.50 (52%) | 14.33 (74%) | 1.61 (49%) |
| kernel: thread sleep/wake (futex, scheduler) | 0.71 (4%) | 0.08 (3%) | 0.66 (3%) | 0.17 (5%) |
| event loop and connection handling (user space) | 2.61 (13%) | 0.32 (11%) | 2.38 (12%) | 0.29 (9%) |
| parsing requests | 0.09 (0%) | 0.05 (2%) | 0.10 (1%) | 0.07 (2%) |
| command execution (lookup, read/write the value) | 1.38 (7%) | 0.75 (26%) | 1.92 (10%) | 1.12 (34%) |
| building replies | 0.05 (0%) | 0.02 (1%) | 0.02 (0%) | 0.01 (0%) |
| memory allocation | 0.06 (0%) | 0.03 (1%) | 0.06 (0%) | 0.03 (1%) |
| locks and atomics | 0.16 (1%) | 0.12 (4%) | 0.02 (0%) | 0.02 (1%) |
| other user space | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) |
| **total** | **19.50** | **2.88** | **19.40** | **3.33** |

**KiviDB 1.3.0, default workers**

| Where | get-p1 | get-p16 | set-p1 | set-p16 |
|---|---:|---:|---:|---:|
| kernel: network I/O (syscalls, io_uring, TCP, softirq) | 13.42 (75%) | 1.40 (51%) | 13.26 (75%) | 1.49 (47%) |
| kernel: thread sleep/wake (futex, scheduler) | 0.56 (3%) | 0.07 (3%) | 0.48 (3%) | 0.14 (4%) |
| event loop and connection handling (user space) | 2.33 (13%) | 0.29 (11%) | 2.07 (12%) | 0.26 (8%) |
| parsing requests | 0.08 (0%) | 0.05 (2%) | 0.10 (1%) | 0.07 (2%) |
| command execution (lookup, read/write the value) | 1.34 (7%) | 0.74 (27%) | 1.80 (10%) | 1.13 (36%) |
| building replies | 0.05 (0%) | 0.02 (1%) | 0.01 (0%) | 0.01 (0%) |
| memory allocation | 0.05 (0%) | 0.03 (1%) | 0.04 (0%) | 0.03 (1%) |
| locks and atomics | 0.15 (1%) | 0.12 (4%) | 0.02 (0%) | 0.02 (1%) |
| other user space | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) |
| **total** | **17.98** | **2.73** | **17.68** | **3.15** |

**KiviDB 1.2.2, --threads 16**

| Where | get-p1 | get-p16 | set-p1 | set-p16 |
|---|---:|---:|---:|---:|
| kernel: network I/O (syscalls, io_uring, TCP, softirq) | 15.62 (78%) | 1.59 (53%) | 15.77 (77%) | 1.69 (48%) |
| kernel: thread sleep/wake (futex, scheduler) | 0.57 (3%) | 0.09 (3%) | 0.61 (3%) | 0.17 (5%) |
| event loop and connection handling (user space) | 2.17 (11%) | 0.32 (11%) | 2.11 (10%) | 0.28 (8%) |
| parsing requests | 0.12 (1%) | 0.05 (2%) | 0.12 (1%) | 0.07 (2%) |
| command execution (lookup, read/write the value) | 1.37 (7%) | 0.78 (26%) | 1.94 (9%) | 1.23 (35%) |
| building replies | 0.04 (0%) | 0.02 (1%) | 0.01 (0%) | 0.01 (0%) |
| memory allocation | 0.06 (0%) | 0.03 (1%) | 0.05 (0%) | 0.03 (1%) |
| locks and atomics | 0.17 (1%) | 0.13 (4%) | 0.04 (0%) | 0.03 (1%) |
| other user space | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) |
| **total** | **20.02** | **3.02** | **20.61** | **3.52** |

**KiviDB 1.2.2, default workers**

| Where | get-p1 | get-p16 | set-p1 | set-p16 |
|---|---:|---:|---:|---:|
| kernel: network I/O (syscalls, io_uring, TCP, softirq) | 14.65 (78%) | 1.49 (52%) | 14.19 (77%) | 1.58 (48%) |
| kernel: thread sleep/wake (futex, scheduler) | 0.53 (3%) | 0.08 (3%) | 0.47 (3%) | 0.15 (5%) |
| event loop and connection handling (user space) | 2.10 (11%) | 0.29 (10%) | 1.81 (10%) | 0.25 (8%) |
| parsing requests | 0.12 (1%) | 0.05 (2%) | 0.10 (1%) | 0.07 (2%) |
| command execution (lookup, read/write the value) | 1.31 (7%) | 0.76 (27%) | 1.75 (10%) | 1.18 (36%) |
| building replies | 0.05 (0%) | 0.02 (1%) | 0.01 (0%) | 0.01 (0%) |
| memory allocation | 0.05 (0%) | 0.03 (1%) | 0.06 (0%) | 0.04 (1%) |
| locks and atomics | 0.16 (1%) | 0.12 (4%) | 0.04 (0%) | 0.03 (1%) |
| other user space | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) |
| **total** | **18.85** | **2.86** | **18.36** | **3.32** |

**Redis 8.10.3, io-threads 8**

| Where | get-p1 | get-p16 | set-p1 | set-p16 |
|---|---:|---:|---:|---:|
| kernel: network I/O (syscalls, io_uring, TCP, softirq) | 11.39 (70%) | 2.16 (41%) | 10.81 (70%) | 1.13 (39%) |
| kernel: thread sleep/wake (futex, scheduler) | 1.18 (7%) | 0.88 (17%) | 1.18 (8%) | 0.11 (4%) |
| event loop and connection handling (user space) | 2.59 (16%) | 1.33 (26%) | 1.91 (12%) | 0.45 (16%) |
| parsing requests | 0.19 (1%) | 0.11 (2%) | 0.20 (1%) | 0.15 (5%) |
| command execution (lookup, read/write the value) | 0.73 (4%) | 0.49 (10%) | 1.16 (7%) | 0.82 (29%) |
| building replies | 0.08 (1%) | 0.06 (1%) | 0.01 (0%) | 0.01 (1%) |
| memory allocation | 0.12 (1%) | 0.10 (2%) | 0.17 (1%) | 0.13 (5%) |
| locks and atomics | 0.04 (0%) | 0.07 (1%) | 0.04 (0%) | 0.01 (0%) |
| other user space | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) | 0.00 (0%) |
| **total** | **16.34** | **5.20** | **15.47** | **2.89** |

### Samples without a call chain

| engine | get-p1 | get-p16 | set-p1 | set-p16 |
|---|---:|---:|---:|---:|
| KiviDB 1.3.0, --threads 16 | 0.0% | 0.0% | 0.0% | 0.0% |
| KiviDB 1.3.0, default workers | 0.0% | 0.0% | 0.0% | 0.0% |
| KiviDB 1.2.2, --threads 16 | 0.0% | 0.0% | 0.0% | 0.0% |
| KiviDB 1.2.2, default workers | 0.0% | 0.0% | 0.0% | 0.0% |
| Redis 8.10.3, io-threads 8 | 0.0% | 0.0% | 0.0% | 0.0% |
