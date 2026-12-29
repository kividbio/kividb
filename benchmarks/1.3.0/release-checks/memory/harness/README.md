# Memory suite harness, 1.3.0 session

The harness of [`benchmarks/1.2.1/release-checks/memory/harness/`](../../../../1.2.1/release-checks/memory/harness/README.md),
with the changes listed in [../NOTES.md](../NOTES.md):

- labels `kividb-1.3.0` and `kividb-1.2.2` in `eng.sh`, `warefeats.sh`, `analyze.py`, `setup-server.sh`;
- `eng.sh`, `loadone.sh`, `loadtime.sh`, `mon.sh`, `sampler.py`, `lib.sh`: nothing is removed (new container and data
  directory per start, named memtier containers, per-run sampler stop file);
- `eng.sh` also prints the engine's worker/thread count at every start; `snapshot.sh` and `growth.sh` pass `$ARGS` to
  the engine (used for `--threads 32`);
- `setup-server.sh` handles a local disk that is already mounted at `/mnt`; `warefeats.sh` runs only the two memory
  cells; `analyze.py` skips the throughput sections without data;
- new: `loadsummary.py` (load-time table) and `tables2json.py` (`results/summary.json`);
- `queue-a.txt` is the job list as it ran. `create-vms*.sh`, `boot.sh` and `collect.sh` are the 1.2.1 files and were
  not used: the VMs were created with the repository's VM tool and the files copied by hand.
