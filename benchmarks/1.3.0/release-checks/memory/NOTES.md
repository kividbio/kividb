# Memory suite on 1.3.0 (d013eed5) against 1.2.2: notes

## Builds
- 1.3.0: the published release tarball `kividb-linux-x86_64.tar.gz` (default variant, x86_64) of commit
  `d013eed544ad7867da16d68b3c1342aa794197fe`, SHA-256 `77bd9288d71105b98671949fa36eed6246b01d859516c33ba7a1fb7ac570409b`
  (copied to the engine VM, checked); binary `dd35dcacc0e048e33021f8d23642ef51985a86c0a3a6f762fa71817fd45e610d`.
- 1.2.2: the v1.2.2 release tarball, `SHA256SUMS.txt` check OK, tarball
  `3af9821b71801006835b7fc208a16a890fb0c8fa709ffabf2ad115641da9c51d`, binary
  `38fc2cea40c131e041f4914527a98719e5d34dffdfe2abdc1f07ecb86aa6723e`.
- Neither build was rebuilt. Each binary is wrapped in `ubuntu:24.04` with the binary as ENTRYPOINT (`setup-server.sh`).

## VMs and timeline (2026-12-11 UTC)
- swedencentral, resource groups `<group>-srv` (Standard_E32ds_v5) and `<group>-cli` (Standard_D32ls_v5), created
  with `spotvm.sh` (on-demand), the same sizes and region as the previous session of this suite; the queue ran
  from the morning to 17:03 UTC, then the warefeats cells and the three re-measurements; both groups were deleted
  after the data was copied off.
- Engine and client sit in separate resource groups; the client reaches the engine on its public address (a network
  security rule allows the client's address on ports 22 and 6379). `SRV=<engine-ip>` replaces the 1.2.1 private
  address in `lib.sh`.

## Deviations from the 1.2.1 method
- **Hardware**: v5 sizes (the v7 and v6 sizes of the 1.2.1 session cannot be used with the image of the VM tool or are
  not offered to the subscription). The local disk of E32ds_v5 is the Azure temp disk (SCSI, ext4, 1.2 TB, mounted at
  `/mnt`); `/mnt/nvme` is a directory on it. `setup-server.sh` handles both cases.
- **Nothing is removed**: `eng.sh` starts every engine as a new container (`memeng-<stamp>`) on a new data directory
  (`/mnt/nvme/data/d<stamp>`) and only stops it; memtier containers are named and not removed; the sampler stop file
  is per run; the load-test dumps live in `/mnt/nvme/dumps-<round>`; `load-runner.ts` of the warefeats harness was
  patched to name its memtier containers and to keep its temporary directory (`raw/engine/warefeats-no-rm.patch`
  in `results/raw.tar.gz`). The engine VM's 1.2 TB disk held all data directories of the session.
- **Active defrag** ran on the same pair as everything else (the 1.2.1 session used a second pair B).
- **warefeats cells**: only `memory-load` and `memory-load-random` (the bytes-per-key cells), each on a fresh engine
  (a new compose project, stopped at the end). They ran with memtier on the engine VM itself, over its private
  address, because 1 connection at pipeline 1 takes 20 minutes per cell over the public path. The throughput cells
  of the warefeats matrix were not run.
- **Worker threads**: both builds start 30 workers here (the CPUs minus 2), defaults were used. The threads line of
  every start is in `engine.txt` of each run.
- **Rounds**: 3 per build for every test; a 4th round of snapshot and 100 B growth (flagged rows rerun, see README);
  one `--threads 32` repeat of those rows on 1.3.0 (`R=t32`, in `raw/pair-a-threads32`). Active defrag: 3 rounds; the
  1.2.1 control with `--activedefrag no` was not run. The load-time test ran once with `REPS=3` and covers all four
  reader/writer combinations.
- **Order**: rounds alternate the build that goes first (round 1: 1.3.0).

## What was run in what order
`harness/queue-a.txt` lists every job in the order it ran. Round 1 to 3: growth (100 B, 1 KB, both builds), snapshot,
#284 eviction, active defrag (both builds each); then the load-time test; then round 4 of snapshot and 100 B
growth, then the `--threads 32` repeats; then the warefeats cells on the engine VM (3 runs per build); then the three
re-measurements of the README (`harness/obs_rss1m.sh`, `obs_loadtrace.sh`, `obs_fork.sh`; their raw output is in
`raw/observations`). The re-measurements read `/proc` of the engine process and, for the system-call trace, attach
`strace` to it; nothing in the engine was changed.

## Analysis
`CAND_LABEL="KiviDB 1.3.0" python -I harness/analyze.py raw/pair-a raw/pair-a warefeats charts > results/tables.md`
(the warefeats JSONs are named `kividb-<build>-run<N>.json`), `python harness/loadsummary.py raw/pair-a/loadtime.csv`
for the load table (appended to `results/tables.md`), `python harness/tables2json.py results/tables.md >
results/summary.json`, then `python -I harness/make_readme.py` writes README.md from the summary, the raw data and the
text of the three re-measurements. `analyze.py` is the 1.2.1 script with the labels changed to 1.3.0 / 1.2.2, the
warefeats charts comparing the two builds, and the throughput section skipped when the cells were not run.
