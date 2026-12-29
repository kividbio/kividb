# Notes: vector suite on 1.3.0 (957b0f11), 2026-12-12

- One session on a fresh pair: `Standard_D32ps_v5` server and `Standard_D16ps_v5` client in swedencentral (both VMs in one region, the same region as the earliest session of this suite), both created with `spotvm.sh` (on-demand), one resource group each,
  client to server over the server's public address (the server's NSG allows the client's address on ports 22 and 6380). Both groups were deleted when the data was copied off.
  About 3 h 30 min of VM time per VM.
- `harness/run_all_three.sh` (client): three passes of three configurations over four datasets (1.3.0 default, 1.3.0 `--threads 32`, 1.2.2 default), the build order
  differs in every pass, pass 3 lingers 45 s after the tool's delete, then the `MEMORY PURGE` run on 1.3.0 default and 1.2.2. 38 runs, all exit 0
  (36 suite runs, 2 purge runs). 11:33 UTC to 14:14 UTC.
- Binaries: 1.3.0 is the `dist-linux-arm64-default` artifact of the GitHub Actions release run for commit `957b0f11` (run 48965939758) (`kividb-linux-aarch64.tar.gz`, SHA-256 in the README);
  1.2.2 is fetched with `fetch_release.sh v1.2.2 122` and checked against its `SHA256SUMS.txt`. The 1.3.0 tarball hash was computed on the laptop and checked on the server (identical).
  The 1.2.2 binary hash equals the one of the earlier sessions. The 1.3.0 source differs from the earlier session's build (`d013eed5`) by one commit (filter sets in the search postings).
- Each server start prints the `kividb_version` of `INFO server` and the worker count of the startup banner; a start whose version does not match its label stops the run
  (`VERSION MISMATCH`; none occurred). The suite logs (`raw/p*/suite.log`) hold these lines for every start.

## Deviations from the 1.2.1 method

- Ubuntu 24.04 arm64, kernel 7.0.0-1017-azure (the spotvm image) instead of Ubuntu 22.04, kernel 6.8; no proximity placement group and no shared virtual network;
  the tool pins and rustc 1.99.1 are the same. Absolute 1-client numbers are not comparable with the 1.2.1 session.
- Redis 8.10.x and Dragonfly were not run, so the charts have the KiviDB configurations only (as in the earlier session of this suite).
- A third configuration (`--threads 32`) runs in the same passes as the other two. The worker-count section keeps the 16-worker rows of the earlier session
  (`harness/run_threads.sh`, two passes, 100-client rows; session of 2026-12-09) as its first column; that session's raw data is in `results/raw.tar.gz` under `earlier-session-16-workers/`.
- The default worker count of 1.3.0 is the available CPUs minus 2 (30 here), the same rule as 1.2.2; the command line of the default configuration is identical for both builds.

## Harness changes against the earlier 1.3.0 vector run

- Nothing is removed on the server or the client: `server_ctl.sh` starts every engine in a new data directory (`/tmp/kdir-<stamp>`), `run_suite.sh` moves an existing `./results` of the
  tool aside instead of deleting it, `fetch_release.sh` and `setup_client.sh` create without deleting first (the VMs are new).
- New: `make_readme.py` writes `README.md` from `summary_all.json`, `tables.md` and `summary.json` (every number in the text is computed). `make_results.py` carries the session's date.
- Raw copies in `results/raw.tar.gz` have server addresses replaced by `<server-ip>` / `<client-ip>` and the pre-release suffix of the version string removed.

## Rerun

1. Create the pair, run `setup_client.sh` on the client, copy `run_suite.sh`, `purge_test.sh`, `run_all_three.sh` there and `server_ctl.sh`, `fetch_release.sh` to the server;
   `fetch_release.sh v1.2.2 122` and `fetch_release.sh <1.3.0 tarball> 130 <sha256>` on the server; give the client an SSH key on the server and open ports 22 and 6380 for it.
2. Client: `SERVER_IP=<server> bash run_all_three.sh`.
3. Laptop: `python parse.py <raw dir> summary_all.json`; `CAND=kividb-130 BASE=kividb-122 CAND_NAME="KiviDB 1.3.0" BASE_NAME="KiviDB 1.2.2" BASE_SHORT=1.2.2 CAND_SHORT=1.3.0 python charts.py summary_all.json charts tables_main.md`;
   `python make_results.py summary_all.json <earlier summary_threads.json> tables_main.md <raw dir> results/tables.md results/summary.json`; `python chart_threads.py results/summary.json charts/qps-by-worker-count.svg`;
   `python chart_purge.py charts/memory-purge-dbpedia-1M.svg "<purge dir 1.2.2>=KiviDB 1.2.2=#56B4E9" "<purge dir 1.3.0>=KiviDB 1.3.0=#0072B2"`;
   `python make_readme.py summary_all.json results/tables.md results/summary.json README.md`.

Results: no row of default 1.3.0 has a median below 1.2.2's by more than the pass spread; recall medians differ by at most 0.0012.
