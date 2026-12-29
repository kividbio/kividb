# Vector search: 1.3.0 against 1.2.2

The vector suite of [`benchmarks/1.2.1/release-checks/vector/`](../../../1.2.1/release-checks/vector/README.md) run on the **1.3.0 release binary (commit `957b0f1196ccd5a680b7548a94d838b7375454ed`, release build of the GitHub Actions run of that commit)** and on the **1.2.2 release binary**, in one session on 2026-12-12 (UTC), on servers of the same sizes as the earlier 1.3.0 vector runs (Azure swedencentral, both VMs in one region), with the same tool pins, datasets, engine flags and repetition rules. 1.3.0 ran twice per pass, with its default settings and with `--threads 32` (all cores). Redis and Dragonfly were not run (see Caveats).

## Headlines

| Metric | 1.3.0 (default, 30 workers) | 1.3.0 `--threads 32` | 1.2.2 (default, 30 workers) |
|---|---:|---:|---:|
| h-and-m q/s, ef 128, 100 clients | 4,499 | 4,595 | 4,388 |
| dbpedia-100K q/s, ef 128, 100 clients | 10,411 | 10,613 | 9,980 |
| glove-25 q/s, ef 128, 100 clients | 50,698 | 52,718 | 33,825 |
| dbpedia-1M q/s, ef 128, 100 clients | 6,582 | 6,732 | 6,219 |
| dbpedia-1M ingest (upload + index), median of 3 loads | 163.7 s | 163.8 s | 232.2 s |
| RSS 45 s after deleting every vector, dbpedia-1M | 0.18 GiB | 0.14 GiB | 10.61 GiB |

## Summary

- **Worker count**: the default `--threads 0` of 1.3.0 starts 30 workers on this 32-vCPU server (the available CPUs minus 2; the startup banner reads `Worker threads : 30 (auto: the available CPUs minus 2, all of them below 4)`, 13 of 13 starts), the same count as 1.2.2 (banner `Worker threads : 30`). `--threads 32` starts 32 workers (12 of 12 starts). Every start was checked against `kividb_version` in `INFO server` (1.3.0 or 1.2.2 as labelled).
- **At 100 clients, 1.3.0 with its default is level with or above 1.2.2 on every row**: h-and-m 1.025x, dbpedia-100K 1.043x, dbpedia-1M 1.058x, glove-25 ef 64/128/256/512 1.423x / 1.499x / 1.658x / 1.779x. With `--threads 32` the same rows are 1.047x, 1.063x, 1.083x and 1.465x / 1.559x / 1.768x / 1.877x of 1.2.2.
- **1 and 16 clients**: h-and-m 1.032x to 1.044x of 1.2.2, dbpedia-100K 1.067x to 1.152x, dbpedia-1M 1.098x to 1.179x (default 1.3.0); `--threads 32` is 1.016x to 1.172x of 1.2.2 on these rows.
- **Ingest** (upload plus index wait): 0.705x to 0.733x of 1.2.2's time on all four datasets (h-and-m 11.0 s against 15.4, dbpedia-100K 8.9 s against 12.2, glove-25 22.9 s against 32.4, dbpedia-1M 163.7 s against 232.2); the worker count does not change it (`--threads 32`: 10.9, 9.0, 23.3, 163.8).
- **Memory**: RSS per vector after load is 0.2% to 12.7% lower than 1.2.2's (glove-25 995 against 1,140 bytes); RSS 45 s after deleting everything is 0.07-0.18 GiB (default) against 0.65-10.61 GiB; after `MEMORY PURGE` 1.3.0 holds 0.13 GiB and 1.2.2 0.06 GiB.
- **p99 at 100 clients** is lower than 1.2.2's on 7 of 7 rows (for example glove-25 ef 128 2.88 against 3.90 ms, dbpedia-100K 13.40 against 13.92 ms, h-and-m 84.57 against 85.92 ms).
- **Recall**: the largest gap between 3-pass medians of 1.3.0 (default) and 1.2.2 is 0.0012 (dbpedia-100K ef 64, 1 client(s)); for `--threads 32` it is 0.0014. The largest same-pass gap is 0.0053 for the default (dbpedia-100K ef 64, 1 client(s), p3) and 0.0020 for `--threads 32` (dbpedia-1M ef 64, 1 client(s), p3). On the default's row the three passes span 0.0045 for 1.3.0 and 0.0037 for 1.2.2, so the gap is of the size of the build-to-build spread of the index (every pass builds a new index).

## Where 1.3.0 is behind

No row. No row of default 1.3.0 has a median below 1.2.2's by more than the pass spread. Every row of default 1.3.0 has a median at or above 1.2.2's.

## Search (q/s = median of 3 repetitions per pass; the three passes are listed in order p1/p2/p3)

Ratio = median over passes of 1.3.0 / median over passes of 1.2.2. Recall is listed per pass (1.3.0 default ; 1.3.0 `--threads 32` ; 1.2.2), p99 is the median over the passes (same order).

| dataset | ef | clients | 1.3.0 default q/s (p1/p2/p3) | 1.3.0 --threads 32 q/s | 1.2.2 default q/s | 1.3.0 default / 1.2.2 | 1.3.0 --threads 32 / 1.2.2 | spread 1.3.0 default / 1.2.2 | recall (1.3.0 default, 1.3.0 t32, 1.2.2; p1/p2/p3) | p99 ms (same order; median of 3) |
|---|---:|---:|---|---|---|---:|---:|---|---|---|
| h-and-m | 64 | 1 | 279 / 281 / 281 | 271 / 280 / 278 | 264 / 272 / 276 | 1.034 | 1.025 | 0.6% / 4.6% | 0.9983/0.9983/0.9983 ; 0.9981/0.9983/0.9983 ; 0.9983/0.9982/0.9983 | 28.45 / 28.40 / 28.96 |
| h-and-m | 128 | 1 | 245 / 244 / 241 | 240 / 240 / 238 | 234 / 237 / 232 | 1.044 | 1.028 | 1.4% / 1.9% | 0.9984/0.9985/0.9984 ; 0.9984/0.9985/0.9985 ; 0.9984/0.9984/0.9984 | 17.30 / 17.29 / 18.05 |
| h-and-m | 256 | 1 | 208 / 206 / 213 | 204 / 205 / 208 | 203 / 202 / 202 | 1.032 | 1.016 | 3.0% / 0.8% | 0.9985/0.9985/0.9985 ; 0.9985/0.9985/0.9985 ; 0.9985/0.9985/0.9985 | 21.31 / 21.48 / 21.83 |
| h-and-m | 128 | 16 | 3,044 / 3,036 / 3,042 | 3,035 / 3,058 / 3,062 | 2,993 / 2,938 / 2,948 | 1.032 | 1.037 | 0.3% / 1.9% | 0.9984/0.9985/0.9984 ; 0.9984/0.9985/0.9985 ; 0.9984/0.9984/0.9984 | 22.53 / 22.32 / 23.09 |
| h-and-m | 128 | 100 | 4,516 / 4,499 / 4,473 | 4,586 / 4,595 / 4,607 | 4,392 / 4,370 / 4,388 | 1.025 | 1.047 | 1.0% / 0.5% | 0.9984/0.9985/0.9984 ; 0.9984/0.9985/0.9985 ; 0.9984/0.9984/0.9984 | 84.57 / 86.99 / 85.92 |
| dbpedia-100K | 64 | 1 | 966 / 921 / 977 | 928 / 940 / 928 | 871 / 808 / 838 | 1.152 | 1.107 | 5.9% / 7.5% | 0.9683/0.9679/0.9638 ; 0.9652/0.9668/0.9672 ; 0.9654/0.9667/0.9691 | 1.41 / 1.47 / 1.57 |
| dbpedia-100K | 128 | 1 | 618 / 618 / 607 | 623 / 617 / 580 | 571 / 554 / 574 | 1.082 | 1.080 | 1.8% / 3.5% | 0.9856/0.9857/0.9850 ; 0.9849/0.9847/0.9857 ; 0.9856/0.9852/0.9863 | 2.23 / 2.22 / 2.43 |
| dbpedia-100K | 256 | 1 | 375 / 382 / 377 | 370 / 382 / 380 | 349 / 359 / 346 | 1.082 | 1.090 | 2.0% / 3.9% | 0.9938/0.9933/0.9941 ; 0.9936/0.9937/0.9936 ; 0.9935/0.9941/0.9936 | 3.71 / 3.62 / 4.01 |
| dbpedia-100K | 128 | 16 | 7,412 / 7,420 / 7,332 | 7,363 / 7,360 / 7,372 | 6,981 / 6,911 / 6,947 | 1.067 | 1.060 | 1.2% / 1.0% | 0.9856/0.9857/0.9850 ; 0.9849/0.9847/0.9857 ; 0.9856/0.9852/0.9863 | 2.98 / 3.03 / 3.24 |
| dbpedia-100K | 128 | 100 | 10,431 / 10,411 / 10,300 | 10,588 / 10,613 / 10,643 | 9,964 / 10,063 / 9,980 | 1.043 | 1.063 | 1.3% / 1.0% | 0.9856/0.9857/0.9850 ; 0.9849/0.9847/0.9857 ; 0.9856/0.9852/0.9863 | 13.40 / 13.57 / 13.92 |
| glove-25 | 64 | 100 | 53,896 / 53,152 / 53,638 | 53,693 / 55,193 / 55,225 | 37,617 / 37,888 / 37,684 | 1.423 | 1.465 | 1.4% / 0.7% | 0.9478/0.9479/0.9479 ; 0.9479/0.9480/0.9478 ; 0.9480/0.9478/0.9478 | 2.99 / 3.16 / 3.65 |
| glove-25 | 128 | 100 | 50,698 / 49,962 / 50,902 | 52,224 / 53,195 / 52,718 | 33,825 / 33,956 / 33,468 | 1.499 | 1.559 | 1.9% / 1.4% | 0.9647/0.9647/0.9647 ; 0.9648/0.9648/0.9648 ; 0.9648/0.9648/0.9647 | 2.88 / 3.00 / 3.90 |
| glove-25 | 256 | 100 | 38,888 / 38,332 / 38,172 | 40,241 / 40,932 / 40,878 | 23,065 / 23,506 / 23,117 | 1.658 | 1.768 | 1.9% / 1.9% | 0.9908/0.9908/0.9908 ; 0.9908/0.9908/0.9908 ; 0.9908/0.9908/0.9908 | 3.46 / 3.43 / 5.89 |
| glove-25 | 512 | 100 | 26,490 / 26,290 / 26,372 | 27,333 / 27,860 / 27,815 | 14,769 / 14,820 / 15,032 | 1.779 | 1.877 | 0.8% / 1.8% | 0.9983/0.9983/0.9983 ; 0.9983/0.9983/0.9983 ; 0.9983/0.9983/0.9983 | 5.12 / 4.99 / 9.32 |
| dbpedia-1M | 64 | 1 | 447 / 444 / 450 | 454 / 430 / 442 | 382 / 382 / 388 | 1.169 | 1.157 | 1.3% / 1.5% | 0.9465/0.9461/0.9440 ; 0.9443/0.9454/0.9446 ; 0.9460/0.9449/0.9466 | 2.86 / 2.92 / 3.36 |
| dbpedia-1M | 128 | 1 | 380 / 388 / 391 | 388 / 380 / 389 | 333 / 328 / 332 | 1.170 | 1.170 | 2.9% / 1.5% | 0.9613/0.9613/0.9600 ; 0.9608/0.9607/0.9605 ; 0.9604/0.9601/0.9616 | 3.34 / 3.40 / 3.97 |
| dbpedia-1M | 256 | 1 | 249 / 244 / 252 | 248 / 252 / 247 | 213 / 211 / 209 | 1.179 | 1.172 | 3.1% / 2.1% | 0.9828/0.9828/0.9830 ; 0.9827/0.9829/0.9827 ; 0.9830/0.9825/0.9829 | 5.43 / 5.41 / 6.48 |
| dbpedia-1M | 128 | 16 | 4,664 / 4,684 / 4,743 | 4,731 / 4,660 / 4,715 | 4,267 / 4,287 / 4,116 | 1.098 | 1.105 | 1.7% / 4.0% | 0.9613/0.9613/0.9600 ; 0.9608/0.9607/0.9605 ; 0.9604/0.9601/0.9616 | 4.45 / 4.46 / 5.03 |
| dbpedia-1M | 128 | 100 | 6,530 / 6,608 / 6,582 | 6,813 / 6,712 / 6,732 | 6,262 / 6,219 / 6,100 | 1.058 | 1.083 | 1.2% / 2.6% | 0.9613/0.9613/0.9600 ; 0.9608/0.9607/0.9605 ; 0.9604/0.9601/0.9616 | 20.88 / 21.47 / 21.82 |

| dataset | ingest s 1.3.0 default (p1/p2/p3) | 1.3.0 --threads 32 | 1.2.2 | ratio default | RSS B/vec 1.3.0 default (p1/p2/p3) | RSS B/vec 1.2.2 | peak RSS GiB 1.3.0 / 1.2.2 | after-delete RSS GiB (p3) 1.3.0 / 1.2.2 |
|---|---|---|---|---:|---|---|---|---|
| h-and-m | 10.9 / 11.5 / 11.0 | 10.9 / 11.0 / 10.8 | 15.4 / 15.4 / 15.5 | 0.711 | 20,264 / 20,238 / 20,244 | 22,099 | 2.00 / 2.19 | 0.10 / 1.28 |
| dbpedia-100K | 8.9 / 8.7 / 9.0 | 8.7 / 9.1 / 9.0 | 12.2 / 12.5 / 12.1 | 0.733 | 13,398 / 13,399 / 13,395 | 13,426 | 1.25 / 1.25 | 0.07 / 0.65 |
| glove-25 | 23.5 / 22.9 / 22.9 | 23.4 / 22.7 / 23.3 | 32.2 / 32.4 / 32.4 | 0.708 | 995 / 994 / 995 | 1,140 | 1.10 / 1.26 | 0.10 / 1.04 |
| dbpedia-1M | 163.8 / 163.1 / 163.7 | 163.5 / 164.4 / 163.8 | 231.8 / 232.2 / 232.7 | 0.705 | 13,100 / 13,100 / 13,101 | 13,219 | 12.20 / 12.31 | 0.18 / 10.61 |

Ingest = the tool's upload time plus index wait. RSS bytes per vector = server RSS when indexing completed divided by keys.
After-delete RSS = RSS 45 s after the tool's delete, pass 3.

## Memory after deleting everything (dbpedia-1M, upload then delete, `MEMORY PURGE` sent 60 s after the delete)

| | peak RSS GiB | RSS 5 s after delete | 30 s | 45 s | 60 s | after `MEMORY PURGE` |
|---|---:|---:|---:|---:|---:|---:|
| 1.3.0 | 12.19 | 3.24 | 0.13 | 0.13 | 0.13 | 0.13 |
| 1.2.2 | 12.30 | 10.64 | 10.59 | 10.59 | 10.59 | 0.06 |

The delete itself takes a few seconds (the tool's cleanup stage); the 5 s sample can fall before the engine has given the memory back.

## Worker thread count at 100 clients

The default worker count of 1.3.0 is 30 here (the CPUs minus 2). For comparison the table also shows a 16-worker configuration (half the CPUs): the 16-worker column is an earlier session (a separate pair of VMs of the same sizes in swedencentral, session of 2026-12-09; 2 passes t1/t2; the ratio is against 1.2.2 measured in that session) and shows what a lower worker count costs on these rows; the 30-worker, 32-worker and 1.2.2 columns are this session (median of 3 passes; ratios against 1.2.2 of this session). Workers per start, counted from the startup banner: 1.3.0 default 30, 1.3.0 `--threads 32` 32, 1.2.2 default 30; threads named `kividb` in the process: 44 / 46 / 44, all threads 49 / 51 / 47.

| dataset | ef | clients | 16 workers (earlier session) q/s (t1/t2) | 1.2.2 in that session | 16 workers / 1.2.2 | 30 workers (1.3.0 default) q/s (p1/p2/p3) | 32 workers (`--threads 32`) | 1.2.2 default (30) | 30 workers / 1.2.2 | 32 workers / 1.2.2 |
|---|---:|---:|---|---|---:|---|---|---|---:|---:|
| h-and-m | 128 | 100 | 3,087 / 3,106 | 4,413 / 4,459 | 0.698 | 4,516 / 4,499 / 4,473 | 4,586 / 4,595 / 4,607 | 4,392 / 4,370 / 4,388 | 1.025 | 1.047 |
| dbpedia-100K | 128 | 100 | 7,531 / 7,526 | 10,042 / 10,018 | 0.751 | 10,431 / 10,411 / 10,300 | 10,588 / 10,613 / 10,643 | 9,964 / 10,063 / 9,980 | 1.043 | 1.063 |
| glove-25 | 64 | 100 | 28,684 / 28,720 | 38,198 / 36,792 | 0.765 | 53,896 / 53,152 / 53,638 | 53,693 / 55,193 / 55,225 | 37,617 / 37,888 / 37,684 | 1.423 | 1.465 |
| glove-25 | 128 | 100 | 26,792 / 27,221 | 34,051 / 33,096 | 0.804 | 50,698 / 49,962 / 50,902 | 52,224 / 53,195 / 52,718 | 33,825 / 33,956 / 33,468 | 1.499 | 1.559 |

- With 16 workers 1.3.0 is 0.698x to 0.804x of 1.2.2 at 100 clients on h-and-m, dbpedia-100K and glove-25; with 30 workers the same rows are 1.025x, 1.043x, 1.423x and 1.499x.
- 30 versus 32 workers: h-and-m and dbpedia-100K differ by 0.022x and 0.020x; glove-25 gains 3% to 7% with 32 workers (ef 64 1.029x, ef 128 1.040x, ef 256 1.066x, ef 512 1.055x of the 30-worker row).
- Client CPU on the 16-vCPU load generator peaks at 83.8% (glove with `--threads 32`, pass 1); the tool's `client_saturated` flag is never set. The glove-25 `--threads 32` rows are closest to the load generator's limit.

## Charts

![comparison against 1.2.2](charts/comparison-vs-1.2.2.png)
![q/s by worker count at 100 clients](charts/qps-by-worker-count.png)
![q/s vs recall, filtered h-and-m](charts/qps-vs-recall-h-and-m.png)
![q/s vs recall, dbpedia 100K](charts/qps-vs-recall-dbpedia-100K.png)
![q/s vs recall, dbpedia 1M](charts/qps-vs-recall-dbpedia-1M.png)
![q/s vs recall, glove-25](charts/qps-vs-recall-glove-25.png)
![q/s by clients, filtered h-and-m](charts/qps-by-parallel-h-and-m.png)
![q/s by clients, dbpedia 100K](charts/qps-by-parallel-dbpedia-100K.png)
![q/s by clients, dbpedia 1M](charts/qps-by-parallel-dbpedia-1M.png)
![ingest time](charts/ingest-time.png)
![bytes per vector](charts/memory-per-vector.png)
![memory over time, h-and-m](charts/memory-over-time-h-and-m.png)
![memory over time, dbpedia 100K](charts/memory-over-time-dbpedia-100K.png)
![memory over time, dbpedia 1M](charts/memory-over-time-dbpedia-1M.png)
![memory over time, glove-25](charts/memory-over-time-glove-25.png)
![memory vs vectors, h-and-m](charts/memory-vs-vectors-h-and-m.png)
![memory vs vectors, dbpedia 100K](charts/memory-vs-vectors-dbpedia-100K.png)
![memory vs vectors, dbpedia 1M](charts/memory-vs-vectors-dbpedia-1M.png)
![memory vs vectors, glove-25](charts/memory-vs-vectors-glove-25.png)
![memory after delete, dbpedia 1M](charts/memory-after-delete-dbpedia-1M.png)
![MEMORY PURGE, dbpedia 1M](charts/memory-purge-dbpedia-1M.png)

Charts show the two KiviDB builds (1.3.0 default and 1.3.0 `--threads 32` where drawn, and 1.2.2); Redis and Dragonfly were not run.

## How it was measured

The method of `benchmarks/1.2.1/release-checks/vector/`, with the third configuration added: `harness/run_all_three.sh` (three full passes over four datasets and the three configurations, the build order differs in every pass: p1 1.3.0 default, `--threads 32`, 1.2.2; p2 1.2.2, `--threads 32`, 1.3.0 default; p3 `--threads 32`, 1.2.2, 1.3.0 default; pass 3 samples 45 s after the tool's delete; then the `MEMORY PURGE` run on 1.3.0 default and 1.2.2). Started 2026-12-12 11:33 UTC, finished 14:14 UTC. All 38 runs exit 0; the tool's `client_saturated` flag is never set.
Engine command line for all configurations: `--bind 0.0.0.0 --port 6380 --loglevel error`, plus `--threads 32` for the third.

| | |
|---|---|
| Cloud | Azure swedencentral, one server and one client VM, each in its own resource group, client reaches the server over its public address (NSG opened for the client on ports 22 and 6380); no proximity placement group |
| Server | `Standard_D32ps_v5`: 32 vCPU Ampere Altra (Neoverse-N1), 128 GB |
| Client | `Standard_D16ps_v5`: 16 vCPU Neoverse-N1, 64 GB (load generator only) |
| OS | Ubuntu 24.04 LTS arm64, kernel 7.0.0-1017-azure (both VMs) |
| Tool | redis/vector-db-benchmark `d22d44e` (h-and-m, dbpedia) and `31a28b5` (glove-25), built with rustc 1.99.1 |

| Build | What | tarball SHA-256 | binary SHA-256 |
|---|---|---|---|
| 1.3.0 | `kividb-linux-aarch64.tar.gz` (artifact `dist-linux-arm64-default`) of the release build of commit `957b0f11`; `kividb --version`: `kividb 1.3.0 (default build: no Lua, no TLS)` | `3652a95b0bbaa049986bf52e8a65983b5e93b1c2fc32376c13363a4f54599855` | `7e0dba28b0ff4ffd1ba14dfdc0b69d12bb36b0dfa426a53fdc80729522c34541` |
| 1.2.2 | `kividb-linux-aarch64.tar.gz` of the v1.2.2 GitHub release, `sha256sum -c` against its `SHA256SUMS.txt`: OK | `03ad857dae7ea37fc220f699be862b4a292ad31b5b6391ee29df538fdf023fdd` | `3fe28780398fc7c0fd4af262779de7101677038b14ab69aeccf1eca20cb776c8` |

No compiler ran on the server. Files: `results/tables.md` (every row), `results/summary.json` (the same rows, machine-readable), `charts/`, `results/raw.tar.gz` (`raw/<pass>/<engine>/<dataset>/`: tool output, result JSON, server memory samples, client mpstat, `purge.log`; `summary_all.json` from `harness/parse.py`; `earlier-session-16-workers/`: the raw data and summary of the 16-worker session), `harness/` (the 1.2.1 scripts plus `run_all_three.sh`, `analyze_three.py`, `make_results.py`, `make_readme.py`, `chart_threads.py`).

## Caveats

- The build label in the raw files reads `1.3.0`; the binary's own version string carries a pre-release suffix that is removed in the raw copies, as are server addresses.
- The 1.3.0 `--threads 32` configuration is the one to use for comparisons with other engines; the default is the CPUs minus 2 (30 here).
- This session ran in swedencentral on a new pair of VMs (the region of the earliest session of this suite); the ratios between the builds are what compares across sessions. The 16-worker column comes from the earliest session; its ratios are against that session's 1.2.2 and its absolute q/s differ from this session's.
- The load generator is closest to its limit on glove-25 with `--threads 32` (83.8% CPU peak); the q/s of those rows may be limited by the client.
- Differences from the 1.2.1 method: Ubuntu 24.04 / kernel 7.0 (the VM image the tooling provides) instead of 22.04 / 6.8; server and client are in separate resource groups and talk over public addresses instead of one proximity placement group and virtual network; absolute 1-client numbers are therefore not comparable with the 1.2.1 session, only the builds with each other.
- Redis 8.10.x and Dragonfly were not run in this session.
- The 1.3.0 filtered-search changes (TAG/NUMERIC index) are exercised by the h-and-m dataset only (a filtered 2048-d query set).

The charts shown on this page are PNG files; their SVG sources are in `svg.tar.gz` of this folder.

The JSON summaries are packed with the raw data: `results/summary.json` is `summary/summary.json` in `results/raw.tar.gz`.
