# X06 append-contract comparison

28 runs. Medians across repeats; spread is min-max and coefficient of variation of append rate.
Append = when the caller may proceed; durable = when a crash can no longer lose the record.
bsync1/bgroup are durable at append. ab is durable at the root (or background flush) that covers it.
Offered 'closed' = closed loop (latency from submission, at saturation). A number = open loop at that
rate: latency runs from each append's due time, and appends never sent count as completing at the end.

## Throughput and latency

| io | value | producers x depth | offered/s | root ms | contract | group | bg flush MiB(+age) | appends/s (median) | spread | x vs bgroup | append p50/p99/p99.9 ms | durable p50/p99/p99.9 ms | append p99 ms during / outside root | syncs/s | sync p99 ms | root p99 ms | unsynced max MiB | queued max (MiB) | blocked % | CPU us/append |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| direct | 1024 | 16 recyclex1 | closed | 1000 | bgroup | 64 | 0 | 47330 | n=1 | 1.00 | 0.171 / 1.957 / 5.160 | 0.171 / 1.957 / 5.160 | 3.036 / 1.953 | 3678 | 1.687 | 3.928 | 0.0 | 16 (0.02) | 0.0 | 8.8 |
| direct | 1024 | 16 recyclex1 | closed | 1000 | bpipe | 64 | 0 | 25636 | n=1 | 0.54 | 0.393 / 3.372 / 3.946 | 0.393 / 3.372 / 3.946 | 4.030 / 3.370 | 3192 | 1.855 | 5.875 | 0.0 | 16 (0.02) | 1.2 | 14.4 |
| direct | 1024 | 16 recyclex1 | closed | 1000 | badapt | 64 | 0 | 37996 | n=1 | 0.80 | 0.220 / 2.265 / 8.315 | 0.220 / 2.265 / 8.315 | 2.755 / 2.241 | 2910 | 1.867 | 8.956 | 0.0 | 16 (0.02) | 0.0 | 10.8 |
| direct | 1024 | 16 recyclex1 | closed | 1000 | ab | 64 | 64 | 167796 | n=1 | - | 0.087 / 0.157 / 0.772 | 180.621 / 365.612 / 382.875 | 0.770 / 0.157 | 7 | 26.285 | 11.226 | 71.9 | 16 (0.02) | 0.1 | 9.7 |
| direct | 1024 | 16 recyclex8 | closed | 1000 | bgroup | 64 | 0 | 170624 | n=1 | 1.00 | 0.582 / 3.227 / 7.484 | 0.582 / 3.227 / 7.484 | 29.337 / 3.185 | 2664 | 1.767 | 32.019 | 0.1 | 128 (0.13) | 0.1 | 1.9 |
| direct | 1024 | 16 recyclex8 | closed | 1000 | bpipe | 64 | 0 | 187412 | n=1 | 1.10 | 0.523 / 2.559 / 4.007 | 0.523 / 2.559 / 4.007 | 2.722 / 2.557 | 2600 | 1.757 | 3.778 | 0.1 | 128 (0.13) | 1.6 | 4.1 |
| direct | 1024 | 16 recyclex8 | closed | 1000 | badapt | 64 | 0 | 168088 | n=1 | 0.99 | 0.575 / 3.435 / 6.345 | 0.575 / 3.435 / 6.345 | 8.193 / 3.396 | 2624 | 1.987 | 10.590 | 0.1 | 128 (0.13) | 0.1 | 1.9 |
| direct | 1024 | 16 recyclex(1/8 changing) | closed | 1000 | bgroup | 64 | 0 | 94358 | n=1 | 1.00 | 0.462 / 3.546 / 18.948 | 0.462 / 3.546 / 18.948 | 6.155 / 3.546 | 2442 | 2.094 | 8.443 | 0.1 | 128 (0.13) | 0.1 | 3.3 |
| direct | 1024 | 16 recyclex(1/8 changing) | closed | 1000 | bpipe | 64 | 0 | 110914 | n=1 | 1.18 | 0.483 / 2.501 / 5.073 | 0.483 / 2.501 / 5.073 | 3.107 / 2.482 | 3116 | 1.770 | 5.223 | 0.1 | 128 (0.13) | 1.3 | 5.2 |
| direct | 1024 | 16 recyclex(1/8 changing) | closed | 1000 | badapt | 64 | 0 | 104550 | n=1 | 1.11 | 0.529 / 3.190 / 10.351 | 0.529 / 3.190 / 10.351 | 1.376 / 3.190 | 2464 | 1.917 | 2.634 | 0.1 | 128 (0.13) | 0.1 | 3.4 |
| direct | 1024 | 16 recyclex8 | closed | 1000 | ab | 64 | 64 | 890976 | n=1 | - | 0.136 / 0.304 / 1.645 | 63.095 / 109.210 / 117.673 | 0.791 / 0.301 | 30 | 18.262 | 53.452 | 107.9 | 128 (0.13) | 0.4 | 2.0 |
| direct | 1024 | 16 recyclex(1/8 changing) | closed | 1000 | ab | 64 | 64 | 512925 | n=1 | - | 0.134 / 0.294 / 2.542 | 65.006 / 307.838 / 333.449 | 0.142 / 0.295 | 18 | 21.878 | 16.751 | 106.0 | 128 (0.13) | 0.3 | 3.4 |
| direct | 1024 | 64 recyclex1 | closed | 1000 | bgroup | 64 | 0 | 93438 | n=1 | 1.00 | 0.461 / 2.403 / 9.027 | 0.461 / 2.403 / 9.027 | 2.512 / 2.400 | 1511 | 2.080 | 4.732 | 0.1 | 64 (0.06) | 0.0 | 10.5 |
| direct | 1024 | 64 recyclex1 | closed | 1000 | bpipe | 64 | 0 | 89126 | n=1 | 0.95 | 0.589 / 2.474 / 4.314 | 0.589 / 2.474 / 4.314 | 4.446 / 2.455 | 1945 | 1.840 | 5.081 | 0.1 | 64 (0.06) | 0.5 | 11.8 |
| direct | 1024 | 64 recyclex1 | closed | 1000 | badapt | 64 | 0 | 100136 | n=1 | 1.07 | 0.478 / 2.432 / 5.710 | 0.478 / 2.432 / 5.710 | 5.179 / 2.397 | 1766 | 1.974 | 8.968 | 0.1 | 64 (0.06) | 0.0 | 8.8 |
| direct | 1024 | 64 recyclex1 | closed | 1000 | ab | 64 | 64 | 246432 | n=1 | - | 0.236 / 0.561 / 3.463 | 145.141 / 301.252 / 359.929 | 1.499 / 0.554 | 8 | 25.050 | 43.844 | 73.4 | 64 (0.06) | 0.1 | 9.4 |
| direct | 4096 | 16 recyclex1 | closed | 1000 | bgroup | 64 | 0 | 7706 | n=1 | 1.00 | 1.743 / 9.067 / 24.176 | 1.743 / 9.067 / 24.176 | 10.404 / 9.000 | 616 | 6.858 | 17.469 | 0.1 | 16 (0.06) | 0.0 | 12.2 |
| direct | 4096 | 16 recyclex1 | closed | 1000 | bpipe | 64 | 0 | 22300 | n=1 | 2.89 | 0.492 / 3.523 / 15.848 | 0.492 / 3.523 / 15.848 | 3.179 / 3.523 | 2784 | 1.881 | 5.035 | 0.1 | 16 (0.06) | 0.8 | 15.4 |
| direct | 4096 | 16 recyclex1 | closed | 1000 | badapt | 64 | 0 | 39687 | n=1 | 5.15 | 0.306 / 1.901 / 2.279 | 0.306 / 1.901 / 2.279 | 4.056 / 1.893 | 2695 | 1.773 | 6.496 | 0.1 | 16 (0.06) | 0.0 | 9.9 |
| direct | 4096 | 16 recyclex1 | closed | 1000 | ab | 64 | 64 | 150110 | n=1 | - | 0.089 / 0.182 / 4.313 | 79.570 / 167.740 / 182.829 | 1.351 / 0.181 | 20 | 26.751 | 37.426 | 110.0 | 16 (0.06) | 0.1 | 10.3 |
| direct | 4096 | 16 recyclex8 | closed | 1000 | bgroup | 64 | 0 | 108128 | n=1 | 1.00 | 0.746 / 4.108 / 7.502 | 0.746 / 4.108 / 7.502 | 2.902 / 4.108 | 1690 | 2.279 | 3.877 | 0.3 | 128 (0.50) | 0.1 | 2.5 |
| direct | 4096 | 16 recyclex8 | closed | 1000 | bpipe | 64 | 0 | 129586 | n=1 | 1.20 | 0.679 / 4.061 / 8.726 | 0.679 / 4.061 / 8.726 | 4.505 / 4.050 | 1928 | 2.302 | 5.450 | 0.5 | 128 (0.50) | 0.9 | 4.5 |
| direct | 4096 | 16 recyclex8 | closed | 1000 | badapt | 64 | 0 | 143104 | n=1 | 1.32 | 0.657 / 2.768 / 4.814 | 0.657 / 2.768 / 4.814 | 4.230 / 2.731 | 2236 | 2.049 | 5.301 | 0.5 | 128 (0.50) | 0.1 | 2.5 |
| direct | 4096 | 16 recyclex8 | closed | 1000 | ab | 64 | 64 | 340579 | n=1 | - | 0.271 / 2.697 / 26.595 | 646.272 / 1071.485 / 1085.742 | 3.774 / 0.879 | 37 | 113.811 | 974.906 | 1244.5 | 128 (0.50) | 0.2 | 2.8 |
| direct | 4096 | 64 recyclex1 | closed | 1000 | bgroup | 64 | 0 | 79777 | n=1 | 1.00 | 0.595 / 3.283 / 18.315 | 0.595 / 3.283 / 18.315 | 4.745 / 3.198 | 1300 | 2.820 | 8.581 | 0.3 | 64 (0.25) | 0.0 | 9.3 |
| direct | 4096 | 64 recyclex1 | closed | 1000 | bpipe | 64 | 0 | 73626 | n=1 | 0.92 | 0.664 / 3.366 / 6.073 | 0.664 / 3.366 / 6.073 | 2.306 / 3.367 | 1690 | 2.026 | 3.757 | 0.3 | 64 (0.25) | 0.2 | 11.8 |
| direct | 4096 | 64 recyclex1 | closed | 1000 | badapt | 64 | 0 | 70233 | n=1 | 0.88 | 0.698 / 3.635 / 5.181 | 0.698 / 3.635 / 5.181 | 4.007 / 3.588 | 1282 | 3.003 | 3.773 | 0.3 | 64 (0.25) | 0.0 | 9.1 |
| direct | 4096 | 64 recyclex1 | closed | 1000 | ab | 64 | 64 | 207964 | n=1 | - | 0.263 / 1.340 / 3.947 | 62.786 / 176.677 / 218.500 | 3.887 / 0.968 | 26 | 23.350 | 88.561 | 102.2 | 64 (0.25) | 0.1 | 10.7 |

## Batches, outstanding appends, syncs and durability

Batch = records per segment write (window). Outstanding = appends submitted and not yet acknowledged (sampled every 2 ms).
acks before durable = B-contract acknowledgements sent before a sync covered the record; must be 0.

| io | value | producers x depth | offered/s | contract | bg flush MiB(+age) | batch p50 / p99 / max | outstanding mean / max | syncs/s | age flushes | durable p50 / p99 ms | acks before durable |
|---|---|---|---|---|---|---|---|---|---|---|---|
| direct | 1024 | 16 recyclex1 | closed | bgroup | 0 | 13 / 14 / 16 | 15.1 / 16 | 3678 | 0 | 0.171 / 1.957 | 0 |
| direct | 1024 | 16 recyclex1 | closed | bpipe | 0 | 4 / 9 / 14 | 15.1 / 16 | 3192 | 0 | 0.393 / 3.372 | 0 |
| direct | 1024 | 16 recyclex1 | closed | badapt | 0 | 16 / 16 / 16 | 14.9 / 16 | 2910 | 0 | 0.220 / 2.265 | 0 |
| direct | 1024 | 16 recyclex1 | closed | ab | 64 | 12 / 14 / 16 | 14.0 / 16 | 7 | 0 | 180.621 / 365.612 | - |
| direct | 1024 | 16 recyclex8 | closed | bgroup | 0 | 64 / 64 / 64 | 126.0 / 128 | 2664 | 0 | 0.582 / 3.227 | 0 |
| direct | 1024 | 16 recyclex8 | closed | bpipe | 0 | 17 / 64 / 64 | 122.9 / 128 | 2600 | 0 | 0.523 / 2.559 | 0 |
| direct | 1024 | 16 recyclex8 | closed | badapt | 0 | 64 / 64 / 64 | 126.0 / 128 | 2624 | 0 | 0.575 / 3.435 | 0 |
| direct | 1024 | 16 recyclex(1/8 changing) | closed | bgroup | 0 | 64 / 64 / 64 | 69.5 / 128 | 2442 | 0 | 0.462 / 3.546 | 0 |
| direct | 1024 | 16 recyclex(1/8 changing) | closed | bpipe | 0 | 7 / 63 / 64 | 68.9 / 128 | 3116 | 0 | 0.483 / 2.501 | 0 |
| direct | 1024 | 16 recyclex(1/8 changing) | closed | badapt | 0 | 64 / 64 / 64 | 69.5 / 128 | 2464 | 0 | 0.529 / 3.190 | 0 |
| direct | 1024 | 16 recyclex8 | closed | ab | 64 | 64 / 64 / 64 | 118.8 / 128 | 30 | 0 | 63.095 / 109.210 | - |
| direct | 1024 | 16 recyclex(1/8 changing) | closed | ab | 64 | 13 / 64 / 64 | 66.9 / 128 | 18 | 0 | 65.006 / 307.838 | - |
| direct | 1024 | 64 recyclex1 | closed | bgroup | 0 | 62 / 63 / 64 | 62.2 / 64 | 1511 | 0 | 0.461 / 2.403 | 0 |
| direct | 1024 | 64 recyclex1 | closed | bpipe | 0 | 7 / 22 / 59 | 61.7 / 64 | 1945 | 0 | 0.589 / 2.474 | 0 |
| direct | 1024 | 64 recyclex1 | closed | badapt | 0 | 64 / 64 / 64 | 62.4 / 64 | 1766 | 0 | 0.478 / 2.432 | 0 |
| direct | 1024 | 64 recyclex1 | closed | ab | 64 | 62 / 63 / 64 | 60.8 / 64 | 8 | 0 | 145.141 / 301.252 | - |
| direct | 4096 | 16 recyclex1 | closed | bgroup | 0 | 13 / 14 / 16 | 15.7 / 16 | 616 | 0 | 1.743 / 9.067 | 0 |
| direct | 4096 | 16 recyclex1 | closed | bpipe | 0 | 4 / 9 / 13 | 15.4 / 16 | 2784 | 0 | 0.492 / 3.523 | 0 |
| direct | 4096 | 16 recyclex1 | closed | badapt | 0 | 16 / 16 / 16 | 15.2 / 16 | 2695 | 0 | 0.306 / 1.901 | 0 |
| direct | 4096 | 16 recyclex1 | closed | ab | 64 | 12 / 14 / 16 | 14.0 / 16 | 20 | 0 | 79.570 / 167.740 | - |
| direct | 4096 | 16 recyclex8 | closed | bgroup | 0 | 64 / 64 / 64 | 125.7 / 128 | 1690 | 0 | 0.746 / 4.108 | 0 |
| direct | 4096 | 16 recyclex8 | closed | bpipe | 0 | 18 / 64 / 64 | 123.8 / 128 | 1928 | 0 | 0.679 / 4.061 | 0 |
| direct | 4096 | 16 recyclex8 | closed | badapt | 0 | 64 / 64 / 64 | 124.9 / 128 | 2236 | 0 | 0.657 / 2.768 | 0 |
| direct | 4096 | 16 recyclex8 | closed | ab | 64 | 64 / 64 / 64 | 123.0 / 128 | 37 | 0 | 646.272 / 1071.485 | - |
| direct | 4096 | 64 recyclex1 | closed | bgroup | 0 | 62 / 63 / 64 | 62.3 / 64 | 1300 | 0 | 0.595 / 3.283 | 0 |
| direct | 4096 | 64 recyclex1 | closed | bpipe | 0 | 8 / 23 / 59 | 62.0 / 64 | 1690 | 0 | 0.664 / 3.366 | 0 |
| direct | 4096 | 64 recyclex1 | closed | badapt | 0 | 64 / 64 / 64 | 62.7 / 64 | 1282 | 0 | 0.698 / 3.635 | 0 |
| direct | 4096 | 64 recyclex1 | closed | ab | 64 | 61 / 64 / 64 | 60.5 / 64 | 26 | 0 | 62.786 / 176.677 | - |

## Bytes written per payload byte

Segment-file bytes / payload = 1 + record overhead (header and CRC) + batch padding (alignment). Device bytes come from
/sys/class/block/<dev>/stat over the window: they add filesystem metadata and journal, checkpoint files and anything else on the device.

| io | value | producers x depth | offered/s | contract | group | bg flush MiB | records per write | segment bytes / payload | record overhead | batch padding | device bytes / payload |
|---|---|---|---|---|---|---|---|---|---|---|---|
| direct | 1024 | 16 recyclex1 | closed | bgroup | 64 | 0 | 12.87 | 1.236 | 0.020 | 0.217 | 1.240 |
| direct | 1024 | 16 recyclex1 | closed | bpipe | 64 | 0 | 4.21 | 1.660 | 0.020 | 0.640 | 1.666 |
| direct | 1024 | 16 recyclex1 | closed | badapt | 64 | 0 | 14.31 | 1.252 | 0.020 | 0.232 | 1.255 |
| direct | 1024 | 16 recyclex1 | closed | ab | 64 | 64 | 11.86 | 1.236 | 0.020 | 0.217 | 1.236 |
| direct | 1024 | 16 recyclex8 | closed | bgroup | 64 | 0 | 64.00 | 1.063 | 0.020 | 0.043 | 1.063 |
| direct | 1024 | 16 recyclex8 | closed | bpipe | 64 | 0 | 20.69 | 1.124 | 0.020 | 0.104 | 1.125 |
| direct | 1024 | 16 recyclex8 | closed | badapt | 64 | 0 | 63.96 | 1.063 | 0.020 | 0.043 | 1.064 |
| direct | 1024 | 16 recyclex(1/8 changing) | closed | bgroup | 64 | 0 | 33.64 | 1.101 | 0.020 | 0.081 | 1.091 |
| direct | 1024 | 16 recyclex(1/8 changing) | closed | bpipe | 64 | 0 | 12.67 | 1.209 | 0.020 | 0.189 | 1.187 |
| direct | 1024 | 16 recyclex(1/8 changing) | closed | badapt | 64 | 0 | 37.51 | 1.102 | 0.020 | 0.082 | 1.091 |
| direct | 1024 | 16 recyclex8 | closed | ab | 64 | 64 | 63.96 | 1.063 | 0.020 | 0.043 | 1.063 |
| direct | 1024 | 16 recyclex(1/8 changing) | closed | ab | 64 | 64 | 34.76 | 1.100 | 0.020 | 0.080 | 1.095 |
| direct | 1024 | 64 recyclex1 | closed | bgroup | 64 | 0 | 61.81 | 1.039 | 0.020 | 0.019 | 1.041 |
| direct | 1024 | 64 recyclex1 | closed | bpipe | 64 | 0 | 7.79 | 1.329 | 0.020 | 0.310 | 1.332 |
| direct | 1024 | 64 recyclex1 | closed | badapt | 64 | 0 | 54.17 | 1.069 | 0.020 | 0.050 | 1.071 |
| direct | 1024 | 64 recyclex1 | closed | ab | 64 | 64 | 61.02 | 1.044 | 0.020 | 0.024 | 1.043 |
| direct | 4096 | 16 recyclex1 | closed | bgroup | 64 | 0 | 12.65 | 1.079 | 0.005 | 0.074 | 1.084 |
| direct | 4096 | 16 recyclex1 | closed | bpipe | 64 | 0 | 4.16 | 1.240 | 0.005 | 0.235 | 1.242 |
| direct | 4096 | 16 recyclex1 | closed | badapt | 64 | 0 | 14.74 | 1.068 | 0.005 | 0.063 | 1.069 |
| direct | 4096 | 16 recyclex1 | closed | ab | 64 | 64 | 12.05 | 1.083 | 0.005 | 0.078 | 1.084 |
| direct | 4096 | 16 recyclex8 | closed | bgroup | 64 | 0 | 63.99 | 1.016 | 0.005 | 0.011 | 1.016 |
| direct | 4096 | 16 recyclex8 | closed | bpipe | 64 | 0 | 22.73 | 1.044 | 0.005 | 0.039 | 1.044 |
| direct | 4096 | 16 recyclex8 | closed | badapt | 64 | 0 | 64.00 | 1.016 | 0.005 | 0.011 | 1.016 |
| direct | 4096 | 16 recyclex8 | closed | ab | 64 | 64 | 63.98 | 1.016 | 0.005 | 0.011 | 1.015 |
| direct | 4096 | 64 recyclex1 | closed | bgroup | 64 | 0 | 61.33 | 1.016 | 0.005 | 0.011 | 1.017 |
| direct | 4096 | 64 recyclex1 | closed | bpipe | 64 | 0 | 8.43 | 1.119 | 0.005 | 0.114 | 1.119 |
| direct | 4096 | 64 recyclex1 | closed | badapt | 64 | 0 | 48.98 | 1.020 | 0.005 | 0.016 | 1.021 |
| direct | 4096 | 64 recyclex1 | closed | ab | 64 | 64 | 59.31 | 1.017 | 0.005 | 0.012 | 1.017 |
