# 1.3.0 functional release checks: per-round rows

The headline tables are in `../README.md`; structured values are in `summary.json`; raw data is in `raw.tar.gz`.

## Power loss rounds (sysrq-b, `appendfsync always`), acked / not found

| build | variant | I/O model | appendfsync | acked | not found | seconds |
|---|---|---|---|---:|---:|---:|
| 1.3.0 | default | tokio | always | 16083 | 0 | 0 |
| 1.3.0 | default | tokio | always | 10354 | 0 | 0 |
| 1.3.0 | default | io_uring | always | 19826 | 0 | 0 |
| 1.3.0 | default | io_uring | always | 10780 | 0 | 0 |
| 1.3.0 | default | io_uring | always | 15549 | 0 | 0 |
| 1.3.0 | full | tokio | always | 20614 | 0 | 0 |
| 1.3.0 | full | io_uring | always | 17406 | 0 | 0 |
| 1.2.2 | default | tokio | always | 13877 | 0 | 0 |
| 1.2.2 | default | tokio | always | 7470 | 0 | 0 |
| 1.2.2 | default | io_uring | always | 14140 | 0 | 0 |
| 1.2.2 | default | io_uring | always | 16341 | 0 | 0 |
| 1.2.2 | default | io_uring | always | 13949 | 0 | 0 |
| 1.2.2 | full | tokio | always | 17088 | 0 | 0 |
| 1.2.2 | full | io_uring | always | 11376 | 0 | 0 |

## Persistence, acked writes per section (not found: 0 in every cell)

See `persistence/pers-summary.txt` in `raw.tar.gz` (acked counts of `always16`, `everysec16`, rewrite and `BGSAVE` per variant).
