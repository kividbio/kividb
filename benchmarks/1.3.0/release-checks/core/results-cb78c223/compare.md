# Core string benchmark, cb78c223 against 1.2.2 (same session) and the recorded 1.3.0 session

### cb78c223 --threads 32: rows behind 1.2.2 or behind recorded 1.3.0 beyond the spread (every round of cb78c223 below every round of the other)

| Row | recorded 1.3.0 (957b0f11) | cb78c223 | cb78c223 min-max | 1.2.2 this session | 1.2.2 recorded | cb78c223 vs 1.2.2 | spread cb78c223 / 1.2.2 | verdict vs 1.2.2 | cb78c223 vs recorded 1.3.0 | session 1.2.2 vs recorded 1.2.2 | us/req cb78c223 / 1.2.2 / recorded | limit (cb78c223 / recorded) |
|---|---:|---:|---:|---:|---:|---:|---:|---|---:|---:|---|---|
| 1 KB GET p16 | 1.89M | 1.88M | 1.87M-1.88M | 1.88M | 1.90M | -0.2% | 0.3% / 0.5% | within spread | -0.8% | -1.0% | 7.93 / 8.0 / 8.38 | nic / nic |

### cb78c223 --threads 32: every row

| Row | recorded 1.3.0 (957b0f11) | cb78c223 | cb78c223 min-max | 1.2.2 this session | 1.2.2 recorded | cb78c223 vs 1.2.2 | spread cb78c223 / 1.2.2 | verdict vs 1.2.2 | cb78c223 vs recorded 1.3.0 | session 1.2.2 vs recorded 1.2.2 | us/req cb78c223 / 1.2.2 / recorded | limit (cb78c223 / recorded) |
|---|---:|---:|---:|---:|---:|---:|---:|---|---:|---:|---|---|
| 100 B GET p1 | 1.43M | 1.60M | 1.58M-1.72M | 1.60M | 1.39M | -0.2% | 8.5% / 6.0% | within spread | +12.0% | +15.4% | 19.25 / 19.66 / 20.92 | client / client |
| 100 B GET p16 | 6.10M | 11.21M | 11.17M-11.25M | 10.71M | 6.05M | +4.7% | 0.7% / 0.9% | ahead (beyond spread) | +83.8% | +77.0% | 2.71 / 2.87 / 3.68 | client / net |
| 100 B SET p1 | 1.42M | 1.61M | 1.60M-1.62M | 1.64M | 1.36M | -2.0% | 1.3% / 3.5% | within spread | +13.8% | +20.8% | 19.17 / 19.29 / 21.32 | client / - |
| 100 B SET p16 | 5.86M | 8.78M | 8.74M-8.86M | 8.57M | 5.71M | +2.5% | 1.4% / 1.0% | ahead (beyond spread) | +49.9% | +50.0% | 3.32 / 3.43 / 4.19 | - / net |
| 1 KB GET p1 | 1.39M | 1.53M | 1.53M-1.62M | 1.57M | 1.34M | -2.1% | 5.9% / 4.0% | within spread | +10.3% | +17.2% | 20.21 / 20.32 / 21.89 | client / client |
| 1 KB GET p16 | 1.89M | 1.88M | 1.87M-1.88M | 1.88M | 1.90M | -0.2% | 0.3% / 0.5% | within spread | -0.8% | -1.0% | 7.93 / 8.0 / 8.38 | nic / nic |
| 1 KB SET p1 | 1.37M | 1.56M | 1.55M-1.57M | 1.55M | 1.32M | +0.6% | 1.6% / 4.5% | within spread | +14.0% | +17.6% | 19.98 / 20.45 / 22.31 | client+nic / client |
| 1 KB SET p16 | 2.82M | 2.80M | 2.80M-2.81M | 2.80M | 2.83M | +0.0% | 0.5% / 0.2% | ahead (beyond spread) | -0.8% | -1.1% | 5.66 / 6.06 / 7.53 | nic / nic |
| 2 KB GET p1 | 925K | 922K | 920K-923K | 922K | 921K | -0.0% | 0.3% / 0.5% | within spread | -0.3% | +0.1% | 27.59 / 28.11 / 27.61 | nic / nic |
| 2 KB GET p16 | 959K | 942K | 941K-950K | 949K | 968K | -0.8% | 1.0% / 1.3% | within spread | -1.8% | -2.0% | 14.17 / 14.16 / 13.9 | nic / nic |
| 2 KB SET p1 | 1.19M | 1.28M | 1.28M-1.30M | 1.26M | 1.06M | +2.2% | 1.6% / 3.0% | ahead (beyond spread) | +7.7% | +18.6% | 24.53 / 25.14 / 26.1 | client+nic / client+nic |
| 2 KB SET p16 | 1.45M | 1.43M | 1.43M-1.46M | 1.43M | 1.44M | +0.1% | 2.1% / 0.0% | ahead (beyond spread) | -1.5% | -0.4% | 7.85 / 9.06 / 10.38 | nic / nic |
| GET p1 (300 conn) 100 B | 453K | 1.21M | 1.20M-1.23M | 1.18M | 453K | +2.3% | 2.0% / 1.4% | ahead (beyond spread) | +167.2% | +161.0% | 23.31 / 24.0 / 39.16 | - / - |
| GET p4 (300 conn) 100 B | 1.78M | 4.33M | 4.31M-4.37M | 4.17M | 1.77M | +3.9% | 1.4% / 2.4% | ahead (beyond spread) | +143.3% | +135.6% | 6.74 / 7.13 / 10.64 | - / net |
| GET p64 (300 conn) 100 B | 16.32M | 17.46M | 17.33M-17.53M | 17.45M | 16.01M | +0.1% | 1.1% / 0.5% | within spread | +7.0% | +9.0% | 1.83 / 1.83 / 1.94 | client+nic / client+nic |
| MGET10 p1 100 B | 1.11M | 1.21M | 1.18M-1.21M | 1.20M | 988K | +1.4% | 2.4% / 3.7% | within spread | +9.1% | +21.0% | 26.31 / 26.67 / 28.71 | client / client |
| MSET10 p1 100 B | 591K | 615K | 613K-617K | 591K | 569K | +4.1% | 0.6% / 2.2% | ahead (beyond spread) | +4.0% | +3.9% | 51.46 / 53.57 / 53.27 | - / - |

### cb78c223 default workers (30): rows behind 1.2.2 or behind recorded 1.3.0 beyond the spread (every round of cb78c223 below every round of the other)

| Row | recorded 1.3.0 (957b0f11) | cb78c223 | cb78c223 min-max | 1.2.2 this session | 1.2.2 recorded | cb78c223 vs 1.2.2 | spread cb78c223 / 1.2.2 | verdict vs 1.2.2 | cb78c223 vs recorded 1.3.0 | session 1.2.2 vs recorded 1.2.2 | us/req cb78c223 / 1.2.2 / recorded | limit (cb78c223 / recorded) |
|---|---:|---:|---:|---:|---:|---:|---:|---|---:|---:|---|---|
| 1 KB GET p16 | 1.89M | 1.87M | 1.87M-1.87M | 1.88M | 1.90M | -0.4% | 0.1% / 0.5% | BEHIND (beyond spread) | -0.8% | -1.0% | 7.73 / 8.0 / 8.24 | nic / nic |
| GET p64 (300 conn) 100 B | 15.89M | 17.16M | 16.91M-17.32M | 17.45M | 16.01M | -1.6% | 2.4% / 0.5% | BEHIND (beyond spread) | +8.0% | +9.0% | 1.76 / 1.83 / 1.89 | client+nic / client+nic |

### cb78c223 default workers (30): every row

| Row | recorded 1.3.0 (957b0f11) | cb78c223 | cb78c223 min-max | 1.2.2 this session | 1.2.2 recorded | cb78c223 vs 1.2.2 | spread cb78c223 / 1.2.2 | verdict vs 1.2.2 | cb78c223 vs recorded 1.3.0 | session 1.2.2 vs recorded 1.2.2 | us/req cb78c223 / 1.2.2 / recorded | limit (cb78c223 / recorded) |
|---|---:|---:|---:|---:|---:|---:|---:|---|---:|---:|---|---|
| 100 B GET p1 | 1.43M | 1.68M | 1.67M-1.70M | 1.60M | 1.39M | +4.6% | 2.0% / 6.0% | within spread | +16.9% | +15.4% | 17.85 / 19.66 / 20.31 | client / - |
| 100 B GET p16 | 6.09M | 11.20M | 11.10M-11.27M | 10.71M | 6.05M | +4.6% | 1.5% / 0.9% | ahead (beyond spread) | +83.8% | +77.0% | 2.64 / 2.87 / 3.62 | client / net |
| 100 B SET p1 | 1.42M | 1.67M | 1.57M-1.67M | 1.64M | 1.36M | +1.3% | 6.0% / 3.5% | within spread | +17.6% | +20.8% | 18.06 / 19.29 / 20.72 | client / - |
| 100 B SET p16 | 5.83M | 8.73M | 8.72M-8.82M | 8.57M | 5.71M | +1.9% | 1.2% / 1.0% | ahead (beyond spread) | +49.8% | +50.0% | 3.24 / 3.43 / 4.1 | - / net |
| 1 KB GET p1 | 1.40M | 1.61M | 1.54M-1.64M | 1.57M | 1.34M | +2.8% | 5.9% / 4.0% | within spread | +15.3% | +17.2% | 18.63 / 20.32 / 21.16 | client+nic / client |
| 1 KB GET p16 | 1.89M | 1.87M | 1.87M-1.87M | 1.88M | 1.90M | -0.4% | 0.1% / 0.5% | BEHIND (beyond spread) | -0.8% | -1.0% | 7.73 / 8.0 / 8.24 | nic / nic |
| 1 KB SET p1 | 1.38M | 1.56M | 1.56M-1.58M | 1.55M | 1.32M | +0.8% | 1.4% / 4.5% | ahead (beyond spread) | +13.1% | +17.6% | 19.25 / 20.45 / 21.45 | client+nic / client |
| 1 KB SET p16 | 2.82M | 2.80M | 2.79M-2.82M | 2.80M | 2.83M | -0.0% | 0.9% / 0.2% | within spread | -0.7% | -1.1% | 6.19 / 6.06 / 7.84 | nic / nic |
| 2 KB GET p1 | 922K | 922K | 919K-923K | 922K | 921K | -0.1% | 0.4% / 0.5% | within spread | +0.0% | +0.1% | 27.21 / 28.11 / 27.17 | nic / nic |
| 2 KB GET p16 | 963K | 951K | 941K-980K | 949K | 968K | +0.2% | 4.1% / 1.3% | within spread | -1.3% | -2.0% | 13.83 / 14.16 / 13.41 | nic / nic |
| 2 KB SET p1 | 1.19M | 1.27M | 1.26M-1.31M | 1.26M | 1.06M | +1.6% | 3.8% / 3.0% | within spread | +7.5% | +18.6% | 23.74 / 25.14 / 25.26 | client+nic / nic |
| 2 KB SET p16 | 1.43M | 1.43M | 1.43M-1.43M | 1.43M | 1.44M | +0.0% | 0.0% / 0.0% | within spread | -0.1% | -0.4% | 9.13 / 9.06 / 10.61 | nic / nic |
| GET p1 (300 conn) 100 B | 454K | 1.21M | 1.21M-1.22M | 1.18M | 453K | +2.5% | 1.0% / 1.4% | ahead (beyond spread) | +167.1% | +161.0% | 22.79 / 24.0 / 38.12 | - / - |
| GET p4 (300 conn) 100 B | 1.78M | 4.34M | 4.33M-4.35M | 4.17M | 1.77M | +4.3% | 0.6% / 2.4% | ahead (beyond spread) | +143.9% | +135.6% | 6.58 / 7.13 / 10.49 | - / net |
| GET p64 (300 conn) 100 B | 15.89M | 17.16M | 16.91M-17.32M | 17.45M | 16.01M | -1.6% | 2.4% / 0.5% | BEHIND (beyond spread) | +8.0% | +9.0% | 1.76 / 1.83 / 1.89 | client+nic / client+nic |
| MGET10 p1 100 B | 1.07M | 1.19M | 1.17M-1.19M | 1.20M | 988K | -0.6% | 1.9% / 3.7% | within spread | +11.4% | +21.0% | 25.43 / 26.67 / 28.27 | client / client |
| MSET10 p1 100 B | 583K | 600K | 594K-604K | 591K | 569K | +1.6% | 1.6% / 2.2% | within spread | +2.9% | +3.9% | 49.97 / 53.57 / 51.26 | - / - |

