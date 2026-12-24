# Group-commit results

## ext4, matrix: ccb3ce53be68-20261224T124407Z

- Device `loop0`, mount options `rw,noatime`, 18 runs
- Built by `rustc 1.100.0 (0ef1bc386 2026-11-09)`, bench binary sha256 `0c8acd1a44df52239e53b595603857026457bc02982baa99b003e771b57994e7`
- Provenance: repeats=1, expected 5; duration=2, expected 10; warmup=0.5, expected 3; quiesce_s=5, expected 60; force_busy=yes, expected no; run.sh ran with extra options: --duration --force-busy --quiesce-s --warmup; 18 runs (18 distinct), expected 90: incomplete
- Invalid runs: 0 of 18

### Per cell and contract (medians of valid runs)

| Cell | Contract | Valid | Appends/s (min-max) | CV % | Append p99 ms | Durable p99 ms | Device B per payload B | Records per sync |
|---|---|---|---|---|---|---|---|---|
| 1 KiB, 16x1, cap 64, no, closed | bgroup | 1 of 1 | 6,732 (6,732-6,732) | 0 | 6.593 | 6.593 | 3.16 | 13 |
| 1 KiB, 16x1, cap 64, no, closed | bpipe | 1 of 1 | 4,234 (4,234-4,234) | 0 | 7.131 | 7.131 | 4.68 | 8 |
| 1 KiB, 16x1, cap 64, no, closed | ab | 1 of 1 | 77,780 (77,780-77,780) | 0 | 0.867 | 768.609 | 1.25 | 25,930 |
| 1 KiB, 64x1, cap 64, no, closed | bgroup | 1 of 1 | 26,142 (26,142-26,142) | 0 | 6.409 | 6.409 | 1.43 | 62 |
| 1 KiB, 64x1, cap 64, no, closed | bpipe | 1 of 1 | 17,302 (17,302-17,302) | 0 | 9.499 | 9.499 | 1.86 | 42 |
| 1 KiB, 64x1, cap 64, no, closed | ab | 1 of 1 | 98,178 (98,178-98,178) | 0 | 3.912 | 948.492 | 1.05 | 19,659 |
| 1 KiB, 16x8, cap 64, no, closed | bgroup | 1 of 1 | 28,800 (28,800-28,800) | 0 | 11.075 | 11.075 | 1.44 | 64 |
| 1 KiB, 16x8, cap 64, no, closed | bpipe | 1 of 1 | 27,184 (27,184-27,184) | 0 | 8.927 | 8.927 | 1.47 | 65 |
| 1 KiB, 16x8, cap 64, no, closed | ab | 1 of 1 | 122,342 (122,342-122,342) | 0 | 7.362 | 664.657 | 1.06 | 30,530 |
| 4 KiB, 16x1, cap 64, no, closed | bgroup | 1 of 1 | 9,236 (9,236-9,236) | 0 | 5.920 | 5.920 | 1.56 | 13 |
| 4 KiB, 16x1, cap 64, no, closed | bpipe | 1 of 1 | 3,946 (3,946-3,946) | 0 | 11.197 | 11.197 | 1.99 | 8 |
| 4 KiB, 16x1, cap 64, no, closed | ab | 1 of 1 | 24,401 (24,401-24,401) | 0 | 4.630 | 895.534 | 1.08 | 6,093 |
| 4 KiB, 64x1, cap 64, no, closed | bgroup | 1 of 1 | 20,091 (20,091-20,091) | 0 | 8.589 | 8.589 | 1.11 | 61 |
| 4 KiB, 64x1, cap 64, no, closed | bpipe | 1 of 1 | 11,885 (11,885-11,885) | 0 | 15.892 | 15.892 | 1.26 | 35 |
| 4 KiB, 64x1, cap 64, no, closed | ab | 1 of 1 | 21,884 (21,884-21,884) | 0 | 18.120 | 723.846 | 1.02 | 6,417 |
| 4 KiB, 16x8, cap 64, no, closed | bgroup | 1 of 1 | 18,624 (18,624-18,624) | 0 | 25.039 | 25.039 | 1.11 | 64 |
| 4 KiB, 16x8, cap 64, no, closed | bpipe | 1 of 1 | 20,550 (20,550-20,550) | 0 | 26.849 | 26.849 | 1.13 | 63 |
| 4 KiB, 16x8, cap 64, no, closed | ab | 1 of 1 | 27,392 (27,392-27,392) | 0 | 24.407 | 924.187 | 1.02 | 9,120 |

### Ratios of appends/s, paired within each repeat

Median of valid pairs (min-max, pairs); at least 3 of 5 pairs. Open-loop cells are for latency only.

| Cell | bpipe / ab | bgroup / ab | bpipe / bgroup |
|---|---|---|---|

## Readings

- **ext4 (matrix): no reading.** repeats=1, expected 5; duration=2, expected 10; warmup=0.5, expected 3; quiesce_s=5, expected 60; force_busy=yes, expected no; run.sh ran with extra options: --duration --force-busy --quiesce-s --warmup; 18 runs (18 distinct), expected 90: incomplete. Its tables are diagnostics only.
