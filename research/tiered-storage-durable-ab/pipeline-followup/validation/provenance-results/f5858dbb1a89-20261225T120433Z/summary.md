# X06 append-contract comparison

18 runs. Medians across repeats; spread is min-max and coefficient of variation of append rate.
Append = when the caller may proceed; durable = when a crash can no longer lose the record.
bsync1/bgroup are durable at append. ab is durable at the root (or background flush) that covers it.
Offered 'closed' = closed loop (latency from submission, at saturation). A number = open loop at that
rate: latency runs from each append's due time, and appends never sent count as completing at the end.

**Runs with appends never covered by a root before the end (1):** direct-ab-v4096-p16-d8-g64-r1000-f64-t0-q0-o0-arecycle-rep1

## Throughput and latency

| io | value | producers x depth | offered/s | root ms | contract | group | bg flush MiB(+age) | appends/s (median) | spread | x vs bgroup | append p50/p99/p99.9 ms | durable p50/p99/p99.9 ms | append p99 ms during / outside root | syncs/s | sync p99 ms | root p99 ms | unsynced max MiB | queued max (MiB) | blocked % | CPU us/append |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| direct | 1024 | 16 recyclex1 | closed | 1000 | bgroup | 64 | 0 | 42705 | n=1 | 1.00 | 0.166 / 2.909 / 8.734 | 0.166 / 2.909 / 8.734 | 2.677 / 2.910 | 3302 | 2.015 | 3.300 | 0.0 | 16 (0.02) | 0.0 | 8.7 |
| direct | 1024 | 16 recyclex1 | closed | 1000 | bpipe | 64 | 0 | 29056 | n=1 | 0.68 | 0.282 / 2.755 / 4.310 | 0.282 / 2.755 / 4.310 | 3.901 / 2.733 | 3614 | 1.779 | 5.153 | 0.0 | 16 (0.02) | 1.4 | 15.2 |
| direct | 1024 | 16 recyclex1 | closed | 1000 | ab | 64 | 64 | 167612 | n=1 | - | 0.086 / 0.151 / 0.427 | 176.142 / 339.511 / 349.118 | 0.182 / 0.150 | 7 | 25.509 | 11.263 | 70.7 | 16 (0.02) | 0.2 | 10.0 |
| direct | 1024 | 16 recyclex8 | closed | 1000 | bgroup | 64 | 0 | 168224 | n=1 | 1.00 | 0.582 / 3.162 / 5.940 | 0.582 / 3.162 / 5.940 | 5.548 / 3.138 | 2627 | 1.810 | 8.099 | 0.1 | 128 (0.13) | 0.1 | 1.7 |
| direct | 1024 | 16 recyclex8 | closed | 1000 | bpipe | 64 | 0 | 124824 | n=1 | 0.74 | 0.797 / 4.105 / 6.316 | 0.797 / 4.105 / 6.316 | 4.983 / 4.072 | 1760 | 2.644 | 9.854 | 0.2 | 128 (0.13) | 1.0 | 4.2 |
| direct | 1024 | 16 recyclex8 | closed | 1000 | ab | 64 | 64 | 682026 | n=1 | - | 0.141 / 1.011 / 6.875 | 79.850 / 171.094 / 217.691 | 6.373 / 0.882 | 24 | 27.059 | 82.358 | 117.9 | 128 (0.13) | 0.4 | 2.2 |
| direct | 1024 | 64 recyclex1 | closed | 1000 | bgroup | 64 | 0 | 92976 | n=1 | 1.00 | 0.568 / 2.956 / 3.781 | 0.568 / 2.956 / 3.781 | 3.503 / 2.931 | 1512 | 2.150 | 5.937 | 0.1 | 64 (0.06) | 0.0 | 8.5 |
| direct | 1024 | 64 recyclex1 | closed | 1000 | bpipe | 64 | 0 | 90772 | n=1 | 0.98 | 0.589 / 2.445 / 3.576 | 0.589 / 2.445 / 3.576 | 3.504 / 2.425 | 1987 | 1.863 | 4.351 | 0.1 | 64 (0.06) | 0.4 | 11.8 |
| direct | 1024 | 64 recyclex1 | closed | 1000 | ab | 64 | 64 | 240708 | n=1 | - | 0.240 / 0.495 / 4.675 | 141.530 / 374.527 / 395.628 | 1.477 / 0.483 | 8 | 24.131 | 24.682 | 74.0 | 64 (0.06) | 0.1 | 9.6 |
| direct | 4096 | 16 recyclex1 | closed | 1000 | bgroup | 64 | 0 | 8787 | n=1 | 1.00 | 0.345 / 9.460 / 21.570 | 0.345 / 9.460 / 21.570 | 9.715 / 9.459 | 694 | 7.119 | 14.079 | 0.1 | 16 (0.06) | 0.0 | 13.2 |
| direct | 4096 | 16 recyclex1 | closed | 1000 | bpipe | 64 | 0 | 24064 | n=1 | 2.74 | 0.307 / 5.236 / 7.371 | 0.307 / 5.236 / 7.371 | 2.901 / 5.238 | 2998 | 2.040 | 4.414 | 0.1 | 16 (0.06) | 0.7 | 14.3 |
| direct | 4096 | 16 recyclex1 | closed | 1000 | ab | 64 | 64 | 133099 | n=1 | - | 0.090 / 0.249 / 6.729 | 94.285 / 225.105 / 240.349 | 4.954 / 0.238 | 19 | 36.857 | 81.980 | 124.7 | 16 (0.06) | 0.1 | 10.9 |
| direct | 4096 | 16 recyclex8 | closed | 1000 | bgroup | 64 | 0 | 112736 | n=1 | 1.00 | 0.730 / 4.086 / 5.669 | 0.730 / 4.086 / 5.669 | 4.787 / 4.034 | 1761 | 2.296 | 5.493 | 0.3 | 128 (0.50) | 0.1 | 2.5 |
| direct | 4096 | 16 recyclex8 | closed | 1000 | bpipe | 64 | 0 | 116741 | n=1 | 1.04 | 0.749 / 4.192 / 7.087 | 0.749 / 4.192 / 7.087 | 5.025 / 4.161 | 1736 | 2.275 | 5.358 | 0.5 | 128 (0.50) | 0.8 | 4.6 |
| direct | 4096 | 16 recyclex8 | closed | 1000 | ab | 64 | 64 | 261526 | n=1 | - | 0.299 / 1.757 / 27.658 | 6758.958 / 6960.741 / 6964.515 | 1.669 / 2.189 | 4 | 5917.637 | 6463.842 | 2906.5 | 128 (0.50) | 0.2 | 2.9 |
| direct | 4096 | 64 recyclex1 | closed | 1000 | bgroup | 64 | 0 | 84918 | n=1 | 1.00 | 0.566 / 2.870 / 7.256 | 0.566 / 2.870 / 7.256 | 24.215 / 2.814 | 1382 | 2.291 | 43.974 | 0.3 | 64 (0.25) | 0.0 | 9.3 |
| direct | 4096 | 64 recyclex1 | closed | 1000 | bpipe | 64 | 0 | 72220 | n=1 | 0.85 | 0.660 / 3.453 / 14.039 | 0.660 / 3.453 / 14.039 | 6.302 / 3.377 | 1696 | 2.137 | 7.001 | 0.3 | 64 (0.25) | 0.2 | 12.6 |
| direct | 4096 | 64 recyclex1 | closed | 1000 | ab | 64 | 64 | 206036 | n=1 | - | 0.254 / 1.557 / 7.557 | 75.337 / 137.016 / 153.323 | 6.745 / 0.684 | 28 | 26.026 | 73.717 | 137.8 | 64 (0.25) | 0.1 | 9.5 |

## Batches, outstanding appends, syncs and durability

Batch = records per segment write (window). Outstanding = appends submitted and not yet acknowledged (sampled every 2 ms).
acks before durable = B-contract acknowledgements sent before a sync covered the record; must be 0.

| io | value | producers x depth | offered/s | contract | bg flush MiB(+age) | batch p50 / p99 / max | outstanding mean / max | syncs/s | age flushes | durable p50 / p99 ms | acks before durable |
|---|---|---|---|---|---|---|---|---|---|---|---|
| direct | 1024 | 16 recyclex1 | closed | bgroup | 0 | 13 / 14 / 16 | 15.2 / 16 | 3302 | 0 | 0.166 / 2.909 | 0 |
| direct | 1024 | 16 recyclex1 | closed | bpipe | 0 | 4 / 9 / 12 | 14.9 / 16 | 3614 | 0 | 0.282 / 2.755 | 0 |
| direct | 1024 | 16 recyclex1 | closed | ab | 64 | 12 / 14 / 16 | 13.9 / 16 | 7 | 0 | 176.142 / 339.511 | - |
| direct | 1024 | 16 recyclex8 | closed | bgroup | 0 | 64 / 64 / 64 | 125.6 / 128 | 2627 | 0 | 0.582 / 3.162 | 0 |
| direct | 1024 | 16 recyclex8 | closed | bpipe | 0 | 19 / 64 / 64 | 123.5 / 128 | 1760 | 0 | 0.797 / 4.105 | 0 |
| direct | 1024 | 16 recyclex8 | closed | ab | 64 | 64 / 64 / 64 | 119.5 / 128 | 24 | 0 | 79.850 / 171.094 | - |
| direct | 1024 | 64 recyclex1 | closed | bgroup | 0 | 62 / 63 / 64 | 62.1 / 64 | 1512 | 0 | 0.568 / 2.956 | 0 |
| direct | 1024 | 64 recyclex1 | closed | bpipe | 0 | 7 / 22 / 56 | 61.7 / 64 | 1987 | 0 | 0.589 / 2.445 | 0 |
| direct | 1024 | 64 recyclex1 | closed | ab | 64 | 62 / 63 / 64 | 60.8 / 64 | 8 | 0 | 141.530 / 374.527 | - |
| direct | 4096 | 16 recyclex1 | closed | bgroup | 0 | 13 / 15 / 16 | 15.3 / 16 | 694 | 0 | 0.345 / 9.460 | 0 |
| direct | 4096 | 16 recyclex1 | closed | bpipe | 0 | 4 / 9 / 13 | 15.3 / 16 | 2998 | 0 | 0.307 / 5.236 | 0 |
| direct | 4096 | 16 recyclex1 | closed | ab | 64 | 12 / 14 / 16 | 14.1 / 16 | 19 | 0 | 94.285 / 225.105 | - |
| direct | 4096 | 16 recyclex8 | closed | bgroup | 0 | 64 / 64 / 64 | 126.1 / 128 | 1761 | 0 | 0.730 / 4.086 | 0 |
| direct | 4096 | 16 recyclex8 | closed | bpipe | 0 | 19 / 64 / 64 | 123.4 / 128 | 1736 | 0 | 0.749 / 4.192 | 0 |
| direct | 4096 | 16 recyclex8 | closed | ab | 64 | 64 / 64 / 64 | 123.4 / 128 | 4 | 0 | 6758.958 / 6960.741 | - |
| direct | 4096 | 64 recyclex1 | closed | bgroup | 0 | 62 / 63 / 64 | 62.2 / 64 | 1382 | 0 | 0.566 / 2.870 | 0 |
| direct | 4096 | 64 recyclex1 | closed | bpipe | 0 | 8 / 25 / 60 | 61.9 / 64 | 1696 | 0 | 0.660 / 3.453 | 0 |
| direct | 4096 | 64 recyclex1 | closed | ab | 64 | 61 / 63 / 64 | 61.2 / 64 | 28 | 0 | 75.337 / 137.016 | - |

## Bytes written per payload byte

Segment-file bytes / payload = 1 + record overhead (header and CRC) + batch padding (alignment). Device bytes come from
/sys/class/block/<dev>/stat over the window: they add filesystem metadata and journal, checkpoint files and anything else on the device.

| io | value | producers x depth | offered/s | contract | group | bg flush MiB | records per write | segment bytes / payload | record overhead | batch padding | device bytes / payload |
|---|---|---|---|---|---|---|---|---|---|---|---|
| direct | 1024 | 16 recyclex1 | closed | bgroup | 64 | 0 | 12.95 | 1.232 | 0.020 | 0.213 | 1.235 |
| direct | 1024 | 16 recyclex1 | closed | bpipe | 64 | 0 | 4.21 | 1.657 | 0.020 | 0.638 | 1.655 |
| direct | 1024 | 16 recyclex1 | closed | ab | 64 | 64 | 12.08 | 1.254 | 0.020 | 0.234 | 1.254 |
| direct | 1024 | 16 recyclex8 | closed | bgroup | 64 | 0 | 64.00 | 1.063 | 0.020 | 0.043 | 1.063 |
| direct | 1024 | 16 recyclex8 | closed | bpipe | 64 | 0 | 21.36 | 1.120 | 0.020 | 0.101 | 1.120 |
| direct | 1024 | 16 recyclex8 | closed | ab | 64 | 64 | 63.92 | 1.063 | 0.020 | 0.043 | 1.063 |
| direct | 1024 | 64 recyclex1 | closed | bgroup | 64 | 0 | 61.70 | 1.040 | 0.020 | 0.020 | 1.042 |
| direct | 1024 | 64 recyclex1 | closed | bpipe | 64 | 0 | 7.80 | 1.328 | 0.020 | 0.309 | 1.330 |
| direct | 1024 | 64 recyclex1 | closed | ab | 64 | 64 | 61.21 | 1.044 | 0.020 | 0.024 | 1.045 |
| direct | 4096 | 16 recyclex1 | closed | bgroup | 64 | 0 | 12.66 | 1.079 | 0.005 | 0.074 | 1.081 |
| direct | 4096 | 16 recyclex1 | closed | bpipe | 64 | 0 | 4.19 | 1.239 | 0.005 | 0.234 | 1.242 |
| direct | 4096 | 16 recyclex1 | closed | ab | 64 | 64 | 11.99 | 1.083 | 0.005 | 0.079 | 1.083 |
| direct | 4096 | 16 recyclex8 | closed | bgroup | 64 | 0 | 63.99 | 1.016 | 0.005 | 0.011 | 1.016 |
| direct | 4096 | 16 recyclex8 | closed | bpipe | 64 | 0 | 22.95 | 1.044 | 0.005 | 0.039 | 1.044 |
| direct | 4096 | 16 recyclex8 | closed | ab | 64 | 64 | 63.97 | 1.016 | 0.005 | 0.011 | 1.016 |
| direct | 4096 | 64 recyclex1 | closed | bgroup | 64 | 0 | 61.60 | 1.016 | 0.005 | 0.011 | 1.017 |
| direct | 4096 | 64 recyclex1 | closed | bpipe | 64 | 0 | 8.56 | 1.117 | 0.005 | 0.112 | 1.117 |
| direct | 4096 | 64 recyclex1 | closed | ab | 64 | 64 | 60.58 | 1.017 | 0.005 | 0.012 | 1.017 |
