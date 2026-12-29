# 1.3.0 gate: the whole suite on the published build

The 1.3.0 gate (`benchmarks/1.3.0/regressions/`, suites 01-64) run on the published
1.3.0 release binaries (default build, and the `lua,tls` build for the suites that need
scripts), against v1.2.2's release tarball and Redis 8.10.2 in the same session. The candidate
is built by rustc 1.100.1, v1.2.2 by 1.100.0 (the run warns about it; it is not a reason to fail).
No gate and no baseline value was edited.

- `Standard_D4s_v5`: `FULL=1 run-all.sh --candidate <default> --candidate-full <full>`, every suite whose
  `min_cpus` is at most 4 (1,013 metrics): `results/release-1.3.0-d4s_v5`.
- `Standard_D8s_v5`: the same with `--min-cpus-only` (991 metrics): `results/release-1.3.0-d8s_v5`.
- The two ran in parallel on separate VMs. `REGRESS_REDISEARCH_SO`, `REGRESS_REDISJSON_SO` and
  `REGRESS_REDISBLOOM_SO` name the modules of the `redis:8.10.2` image, `GARNET_SERVER=none`
  (Garnet's rows are not gated). Thread counts and CPU placement are the ones each suite declares for every engine.
- A failing row was run again: the suite once on the same VM, and once more on a fresh VM when it failed
  again (`results/release-1.3.0-d4s_v5-rerun1`, `-rerun2`, `results/release-1.3.0-d8s_v5-rerun1`).
  Each result directory holds `env.json`, `summary.md`, `summary.json` and one `raw.tar.gz` with the run's raw data.

## Verdict

**On `cb78c223` (2026-12-15) all 64 suites pass.** Three runs on the published binaries of that commit, set up as described above (`FULL=1`, `GARNET_SERVER=none`, the modules of the `redis:8.10.2` image, v1.2.2's release tarball fetched and checksum-checked in the session), each reading `ok` with 0 rows outside their gate and no suite run twice:

- `Standard_D4s_v5`, every suite whose `min_cpus` is at most 4 (42 suites, 1,013 metrics): `results/release-1.3.0-cb78c223-d4s_v5`.
- `Standard_D8s_v5`, suites 04, 18, 19, 20, 31, 36, 38, 39, 40, 41, 44, 49, 50, 51, 54, 56, 63, 64 (580 metrics): `results/release-1.3.0-cb78c223-d8s_v5`.
- `Standard_D8s_v5`, suites 34, 42, 43, 46 (305 metrics): `results/release-1.3.0-cb78c223-d8s_v5-b`.

Suites 29, 35 and 47 declare `min_cpus=4` and ran on the D4s_v5. The headline rows of this run are in [REPORT.md](../../REPORT.md) section 7. The rest of this file describes the runs on the earlier commits `d013eed5` and `957b0f11`; the table below shows their rows.

Two runs are recorded here. The first, on commit d013eed5, ran all 64 suites: 63 passed and suite 60 (instruction
counts) failed four search rows, in all three of its runs on two VMs. After it, one source commit changed
anything, `3e3a0c40` (search filter sets: only `src/vector/postings.rs` and `src/commands/search.rs`), then the version
commit 957b0f11. The second run, on the published 957b0f11 binaries, ran again every suite whose workload uses
`FT.*` or vector search: 08, 09, 10, 12, 26, 28, 33, 41, 44, 45, 51, 60 (whole suite, every configuration) and 64.
All 13 pass, with no failing row and no re-run needed, and the four suite 60 rows pass.

**The rows of every other suite in the table below are from d013eed5; only the 13 suites named above show
957b0f11** (their verdict column says so). The only source change between the two commits is the search filter-set
commit, which no other suite's workload reaches.

Suites left out of the second run, and why: the other 51 suites send no `FT.*`, `VADD` or `VSIM` command (a search of
the suites directory finds those commands in exactly the 13 above), so the filter-set commit is not on their path.

How the second run was set up, as the first: the published release binaries (default build, and the `lua,tls`
build for the suites that need scripts) of the 957b0f11 release run, v1.2.2's release tarball, Redis 8.10.2 with the
modules of the `redis:8.10.2` image (`REGRESS_REDISEARCH_SO`, `REGRESS_REDISJSON_SO`, `REGRESS_REDISBLOOM_SO`),
`FULL=1`, `GARNET_SERVER=none`, on three fresh VMs in parallel (the baseline and gates of the branch, edited by nobody):

- `Standard_D4s_v5`, suites 08, 09, 10, 12, 26, 28, 33, 45 (110 metrics): `results/release-1.3.0-957b0f11-d4s_v5`.
- `Standard_D4s_v5`, suite 60 alone (124 metrics, callgrind): `results/release-1.3.0-957b0f11-d4s_v5-60`.
- `Standard_D8s_v5`, suites 41, 44, 51, 64 (187 metrics): `results/release-1.3.0-957b0f11-d8s_v5`.

Each directory holds `env.json`, `summary.md`, `summary.json` and one `raw.tar.gz`. All three runs read `ok`.

### Suite 60, the four search rows from the first run, on 957b0f11

Gate: 1 % over the recorded value. The recorded value is from 2026-12-02 (commit 21c21724).

| row | recorded | d013eed5 (run 1) | 957b0f11 | limit |
|---|---:|---:|---:|---:|
| `search/ir_search_tag_ttl1` | 4,517,048 | 4,716,824 | 4,440,424 | 4,562,218 |
| `search/ir_search_filter_knn_ttl1` | 4,712,555 | 4,909,314 | 4,653,121 | 4,759,681 |
| `search/ir_aggregate_filter_knn_ttl0` | 6,239,214 | 6,490,627 | 6,273,027 | 6,301,606 |
| `search/ir_aggregate_filter_knn_ttl1` | 10,842,915 | 11,301,816 | 10,872,635 | 10,951,344 |

The other six search rows of the suite, on 957b0f11:

| row | recorded | 957b0f11 | limit |
|---|---:|---:|---:|
| `search/ir_aggregate_knn_ttl0` | 18,226,077 | 18,252,986 | 18,408,338 |
| `search/ir_aggregate_knn_ttl1` | 21,699,569 | 21,742,422 | 21,916,565 |
| `search/ir_search_filter_knn_ttl0` | 354,857 | 298,221 | 358,406 |
| `search/ir_search_knn_ttl0` | 561,935 | 505,661 | 567,554 |
| `search/ir_search_knn_ttl1` | 566,432 | 506,750 | 572,096 |
| `search/ir_search_tag_ttl0` | 182,344 | 104,086 | 184,167 |

The two `aggregate_filter_knn` rows sit 0.5 % and 0.7 % under their limits; `aggregate_knn` rows 0.8 %. The tag and
filter-KNN rows are 1.7 to 43 % under the recorded value.

### Rows of the second run within 2 % of their gate (pass)

- `51-filtered-flat-knn/flat1536/big_c64_lookups_per_s` 792.3 against a floor of 788.6, and `big_c8_lookups_per_s`
  784.7 against 779.3 (floors 10 % under the recorded value scaled by the host speed, 1.04x).
- The suite 60 rows above.

### Suite 64 against v1.2.2 and Redis 8.10.2 (957b0f11, `Standard_D8s_v5`, server us per call)

| row | v1.2.2 | 1.3.0 | Redis 8.10.2 |
|---|---:|---:|---:|
| `gorse-1m/i2i_absent_subset_server_us` | 2,012 | 5.23 | 32.8 |
| `gorse-1m/i2i_disjoint_category_server_us` | 1,994 | 11.2 | 34.7 |
| `gorse-1m/i2i_disjoint_subset_server_us` | 1,955 | 13.1 | 34.7 |
| `gorse-1m/rec_sort_server_us` | 952 | 512 | 597 |
| `gorse-1m/rec_hidden_sort_server_us` | 3,139 | 511 | 595 |
| `gorse-1m/rec_hidden_nosort_server_us` | 3,138 | 466 | 539 |
| `gorse-1m/u2u_match_server_us` | 3,250 | 551 | 575 |
| `gorse-1m/subset_sort_server_us` | 1,750 | 1,132 | 1,225 |
| `gorse-1m/subset_hidden_sort_server_us` | 4,190 | 1,130 | 1,236 |
| `gorse-1m/hidden_subset_sort_server_us` | 4,101 | 1,090 | 1,234 |

Every row returns the same number of hits on the three engines.

### The first run (d013eed5), as recorded
Suites 22, 30 and 43 failed one row in the first run of d013eed5 and pass on its re-run.
Suite 61 gates the candidate alone and suite 62 gates it against Redis, so neither has a 1.2.2 column.

The D8s_v5 run's own verdict reads `INVALID`, only because suites 35 and 47 declare `min_cpus=4`, were
recorded on a D4s_v5, and `--min-cpus-only` runs them on the D8s_v5 as well; every row of the run is judged,
the one row that failed there passes on the re-run, and 35 and 47 pass in the D4s_v5 run.

One table: the headline row of each suite is its gated row with the largest gain over 1.2.2 (suites 32 and 60 show a
chosen row instead; 61 and 62 have no 1.2.2 value, so they show their first gated row). The machine column says where the
suite ran; a suite on both machines (29, 35, 47) shows the D4s_v5 run. "(gated)" marks a Redis value the suite gates on.

| suite | machine | verdict | rows (gated) | headline row | 1.2.2 | 1.3.0 | Redis 8.10.2 |
|---|---|---|---|---|---:|---:|---:|
| 01-scan-match | D4s_v5 | pass | 24 (17) | default/zscan_match_c1000_ms (ms) | 636 | 13.9 | 31.2 |
| 02-growth-ping | D4s_v5 | pass | 24 (18) | uring1/ping_max_ms (ms) | 68.5 | 2.37 | - |
| 03-give-back | D4s_v5 | pass | 24 (15) | hashdel/rss_after_15s_mib (MiB) | 196 | 15.5 | 28.2 |
| 04-long-commands | D8s_v5 | pass | 91 (45) | tokio/scan_worst_ping_ms (ms) | 269 | 0.117 | 468 |
| 05-stream-memory | D4s_v5 | pass | 13 (8) | shapes/shared5_bytes_per_entry (B) | 478 | 14.9 | 26.2 |
| 06-stream-consumers | D4s_v5 | pass | 10 (8) | pel/xinfo_consumers_ms (ms) | 66.8 | 0.395 | 0.362 |
| 07-save-ping | D4s_v5 | pass | 3 (2) | tokio1/ping_during_save_ms (ms) | 343 | 2.51 | 550 |
| 08-ft-info | D4s_v5 | pass (957b0f11) | 7 (5) | ftinfo/set_rps_beside_ft_info (req/s) | 106 | 52,165 | - |
| 09-vector-sets | D4s_v5 | pass (957b0f11) | 16 (10) | q8_768_10k/vsim_qps (q/s) | 773 | 11,961 | 7,431 |
| 10-redisvl | D4s_v5 | pass (957b0f11) | 3 (2) | redisvl/checks_passed (checks) | 59 | 67 | - |
| 11-migrate-conns | D4s_v5 | pass | 4 (3) | migrate/target_connections (connections) | 2,000 | 1 | 1 |
| 12-search-fanout | D4s_v5 | pass (957b0f11) | 4 (3) | cluster3/peer_connections_max (connections) | 2,000 | 1 | - |
| 13-cluster-reshard | D4s_v5 | pass | 6 (4) | reshard1000/reshard_gate_s (s) | 369 | 29.6 | 9.35 |
| 14-sinter-big-small | D4s_v5 | pass | 48 (48) | n20m/20m_sintercard_limit_ms (ms) | 2,447 | 0.0539 | 0.128 |
| 15-brpop-many-keys | D4s_v5 | pass | 15 (12) | c4000/ping_max_ms (ms) | 8,769 | 42.1 | 228 |
| 16-random-sample | D4s_v5 | pass | 45 (45) | n1m/zrandmember_1_us (us) | 6,553 | 51.1 | 51 |
| 17-set-memory | D4s_v5 | pass | 48 (32) | ints/bytes_per_member_100 (B) | 47.4 | 3.51 | 2.81 |
| 18-mastodon-feed-fanout | D8s_v5 | pass | 14 (7) | default/used_memory_mib (MiB) | 1,727 | 1,012 | 1,214 |
| 19-hash-memory | D8s_v5 | pass | 47 (31) | plain/bytes_per_field_1000 (B) | 167 | 66 | 69.8 |
| 20-envoy-ratelimit | D8s_v5 | pass | 5 (3) | default/ops_c500 (ops/s) | 536,943 | 590,841 | 262,696 (gated) |
| 21-list-memory | D4s_v5 | pass | 42 (27) | queue/sawtooth_low_1000000_bytes_per_element (B) | 192 | 9.09 | 5.06 |
| 22-scan-large-count | D4s_v5 | pass on re-run | 7 (5) | t4/scan_server_us (us) | 578 | 82.5 | 512 |
| 23-pubsub-pattern-fanout | D4s_v5 | pass | 8 (6) | channel/delivery_p99_ms (ms) | 0.997 | 0.559 | 0.843 |
| 24-snapshot-size | D4s_v5 | pass | 16 (12) | issue-yes/snapshot_mb (MB) | 1,007 | 49.5 | 214 (gated) |
| 25-centrifuge-scripts-publish | D4s_v5 | pass | 4 (4) | scripts/history_calls_per_s (calls/s) | 57,233 | 86,663 | 70,363 |
| 26-vector-sets-ann | D4s_v5 | pass (957b0f11) | 22 (12) | laion768_100k/vsim_qps_c100 (q/s) | 68.3 | 9,747 | 4,873 |
| 27-ratelimit-restarted | D4s_v5 | pass | 8 (8) | t2/p99_ms_bg100k (ms) | 3 | 0.081 | 0.121 |
| 28-ft-hnsw | D4s_v5 | pass (957b0f11) | 16 (10) | pipeline-n3/build_docs_per_s (docs/s) | 1,540 | 4,566 | 3,820 (gated) |
| 29-unpipelined-commands | D4s_v5 | pass | 80 (10) | uring1/pttl_per_s (req/s) | 142,461 | 145,536 | - |
| 30-script-call-cost | D4s_v5 | pass on re-run | 12 (12) | scripts/tyk_tag_calls_per_s (calls/s) | 55,334 | 67,100 | 77,799 |
| 31-zset-memory | D8s_v5 | pass | 42 (28) | int/bytes_per_member_128 (B) | 132 | 19 | 20.4 |
| 32-default-threads | D4s_v5 | pass | 18 (1) | shared/xadd5_rps_default (req/s) | 324,199 | 567,914 | - |
| 33-ft-aggregate-groupby | D4s_v5 | pass (957b0f11) | 18 (9) | docs2m/avg_groups (groups) | 10 | 1,000 | - |
| 34-kong-ratelimit | D8s_v5 | pass | 40 (24) | serial/evalsha_tag_ops_c500 (ops/s) | 151,307 | 221,169 | 113,971 (gated) |
| 35-tokio-pipelined-reads | D4s_v5 | pass | 4 (3) | tokio/set_4k_p32_per_s (req/s) | 103,505 | 270,031 | - |
| 36-litellm-ratelimit | D8s_v5 | pass | 21 (11) | default/parallel_key_team_ops_c500 (ops/s) | 31,796 | 114,749 | 49,008 (gated) |
| 37-zrandmember-by-count | D4s_v5 | pass | 72 (72) | n1m/none_srv_us (us) | 5,336 | 0.113 | 1.31 |
| 38-centrifuge-history | D8s_v5 | pass | 20 (20) | threads4/xrange_many_per_s (calls/s) | 26,722 | 63,682 | 42,650 |
| 39-bgsave-strings | D8s_v5 | pass | 14 (7) | mixed/peak_mib (MiB) | 2,198 | 1,608 | 1,828 (gated) |
| 40-wp-object-cache | D8s_v5 | pass | 20 (6) | d2048/set_rps (ops/s) | 285,388 | 333,111 | 133,262 |
| 41-ft-hnsw-vs-redis | D8s_v5 | pass (957b0f11) | 38 (37) | d64/build_docs_per_s (docs/s) | 2,494 | 15,721 | 15,236 (gated) |
| 42-alone-scripts-mix | D8s_v5 | pass | 66 (20) | default/nextcloud_p99_ms_c200 (ms) | 5.18 | 0.839 | 2.54 (gated) |
| 43-slab-churn | D8s_v5 | pass on re-run | 70 (30) | b100-c10/settled_rss_mib (MiB) | 181 | 160 | 174 |
| 44-vector-sets-hnsw | D8s_v5 | pass (957b0f11) | 104 (48) | sift128_1m/vsim_qps_c50 (q/s) | 26.2 | 14,641 | 7,349 (gated) |
| 45-json-embedding-memory | D4s_v5 | pass (957b0f11) | 24 (12) | plain/bytes_per_doc (B) | 111,651 | 6,994 | 19,779 (gated) |
| 46-values-near-slab-limits | D8s_v5 | pass | 129 (10) | near-4k/worst_overhead_pct (%) | 6.11 | 2.68 | 23.2 |
| 47-bgsave-collections | D4s_v5 | pass | 22 (10) | hash/growth_mib (MiB) | 642 | 2.65 | 484 |
| 48-zset-rank-range | D4s_v5 | pass | 54 (19) | n1m/zrangebyscore_off_us (us) | 10,513 | 62 | 69.1 |
| 49-request-response | D8s_v5 | pass | 75 (6) | uring4/c500_ops_per_s (ops/s) | 132,188 | 135,781 | 139,375 (gated) |
| 50-keys-wildcard | D8s_v5 | pass | 8 (4) | uring4/get_max_scan_ms (ms) | 1000 | 6.56 | 190 (gated) |
| 51-filtered-flat-knn | D8s_v5 | pass (957b0f11) | 13 (4) | flat1536/big_c64_lookups_per_s (q/s) | 441 | 792 | 482 (gated) |
| 52-small-lists-memory | D4s_v5 | pass | 30 (17) | timeline/rss_per_element (B) | 96.6 | 16.7 | 14.3 (gated) |
| 53-large-string-writes | D4s_v5 | pass | 19 (19) | s64m/setrange_grow_srv_us (us) | 73,887 | 0.021 | 0.29 |
| 54-yii2-mutex | D8s_v5 | pass | 6 (3) | uring4/eval_p99_us (us) | 685 | 179 | 293 (gated) |
| 55-idle-connection-memory | D4s_v5 | pass | 16 (12) | uring-idle/used_per_conn (B) | 170,616 | 12,398 | 2,800 |
| 56-burst-between-commands | D8s_v5 | pass | 6 (2) | tokio/burst_reads (reads) | 13 | 2 | 3 |
| 57-xinfo-stream-nodes | D4s_v5 | pass | 24 (8) | s1m/xinfo_srv_us (us) | 29,214 | 3.42 | 2.65 |
| 58-rss-per-key | D4s_v5 | pass | 34 (22) | full-10k-mixed-conns/rss_over_used (x) | 4.76 | 1.27 | 1.64 |
| 59-zremrangebylex | D4s_v5 | pass | 21 (13) | n1m/empty_us (us) | 15,369 | 66.8 | 62.8 (gated) |
| 60-instruction-counts | D4s_v5 | pass (957b0f11) | 124 (124) | stream/ir_SET_100_REPLICA (instr) | 8,322 | 5,070 | - |
| 61-eviction-soak | D4s_v5 | pass | 16 (6) | allkeys-lfu/evicted (keys) | - | 36,846,196 | - |
| 62-probabilistic-types | D4s_v5 | pass | 8 (8) | one-key/cf_add_per_s (cmds/s) | - | 923,584 | 914,437 (gated) |
| 63-scripts-one-key | D8s_v5 | pass | 24 (8) | uring4/keys_ops (calls/s) | 151,097 | 227,357 | 182,855 (gated) |
| 64-ft-and-small-large | D8s_v5 | pass (957b0f11) | 32 (30) | gorse-1m/i2i_absent_subset_server_us (us) | 2,012 | 5.23 | 32.8 (gated) |

## Failing rows (d013eed5)

On d013eed5, suite 60 counts the instructions of one command in the shipped binary; the counts repeat to within 0.1 % between runs.
Gate: 1 % over the recorded value.

| row | recorded | run 1 (D4s_v5) | run 2 (same VM) | run 3 (fresh VM) | limit |
|---|---:|---:|---:|---:|---:|
| `search/ir_search_tag_ttl1` | 4,517,048 | 4,716,824 | 4,715,730 | 4,716,322 | 4,562,218 |
| `search/ir_search_filter_knn_ttl1` | 4,712,555 | 4,909,314 | 4,909,427 | 4,909,453 | 4,759,681 |
| `search/ir_aggregate_filter_knn_ttl0` | 6,239,214 | 6,490,627 | 6,488,737 | 6,489,680 | 6,301,606 |
| `search/ir_aggregate_filter_knn_ttl1` | 10,842,915 | 11,301,816 | 11,307,684 | 11,311,659 | 10,951,344 |

The four rows read 3.5 to 4.3 % above the value recorded on 2026-12-02 (commit 21c21724); every other search row
and every non-search row of the suite is within its gate. The search paths changed after the recording
(#1171 AND from the smallest clause, #1138, #1147, #1133); which one adds the instructions is not established here. On 957b0f11 all four rows pass (above).

Rows that failed once and pass on the re-run (same VM):

| row | gate | first run | re-run | 1.2.2 (re-run) |
|---|---|---:|---:|---:|
| `22-scan-large-count/t4/scan_call_us` | at most 165.8 (recorded 144.1, 25 % + 30 µs) | 180.9 | 139.1 | 665.3 |
| `30-script-call-cost/scripts/tyk_cpu_us_per_call` | at most 15.07 (recorded 12.60, 10 %) | 15.12 | 14.47 | 16.87 |
| `43-slab-churn/b100-c10/peak_vs_off` (D8s_v5) | at most 1.07 | 1.0709 | 1.0585 | 1.0052 |

`60-instruction-counts/zsets/ir_ZREVRANK_Z100000` read 4,231 against a limit of 4,187 in the third run only; it reads
4,033 in the other two.

## Rows within 2 % of their gate (pass)

- `26-vector-sets-ann` recall@10 0.959 (glove-100) and 0.962 (LAION), gate 0.95 or more.
- `30-script-call-cost/scripts/tyk_calls_per_s` 66,292 against 65,863 (first run).
- `38-centrifuge-history/default` (the default worker count on 8 CPUs): all ten rows read 9 to 10 % under the recorded
  values, six of them within 2 % of the floor (10 % under recorded): `stream_add_many_per_s` 54,523 (floor 54,015),
  `list_add_many_per_s` 58,105 (57,381), `stream_add_one_per_s` 54,916 (54,103), `list_read_one_per_s` 82,137 (80,810),
  `list_read_many_per_s` 81,559 (80,023), `xrange_many_per_s` 58,057 (56,896). The same rows of v1.2.2 in the session
  read 25,700 to 52,600, Redis 43,300 to 69,600. The `threads4` configuration of the suite is not near its floor.
- `41-ft-hnsw-vs-redis` recall rows at their recorded values (1.4 to 2 % above the floor, which sits 2 % under the recorded recall).
- `44-vector-sets-hnsw` recall@10 against Redis, 1.00x against a bound of 1.0101x on five configurations.
- `46-values-near-slab-limits`: `near-2k/worst_overhead_pct` 2.96 (limit 3), `near-4k/step_4088_4100` 0.98 (0.97), `near-4k/step_4064_4072` 0.983 (0.97).
- `49-request-response/uring4/c48_ops_per_s` 1.01x Redis against a bound of 1.03x.
- `60-instruction-counts/search/ir_aggregate_knn_ttl0` and `ttl1` 0.8 % under the limit; `tags/ir_EVALSHA_*`, `zsets/ir_ZRANK_Z128` 1.7 %.

## Cleanup

The three VMs (two D4s_v5, one D8s_v5) were deleted when their runs ended.
