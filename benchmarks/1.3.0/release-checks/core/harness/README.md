# Harness

Everything used for the 1.3.0 core string benchmark, in the order it runs. All scripts are plain
bash and run as the VM's login user; nothing here holds a secret or an address of the machine that
started the run. This is the 1.2.0 harness ([benchmarks/1.2.0/core/harness](../../../../1.2.0/core/harness/README.md)) with the changes listed below.

| Script | Where | What |
|---|---|---|
| `create-vms.sh` | your machine (`az` signed in) | the server and two load generators through the VM helper, one resource group each, and the security-group steps in its closing comment |
| `setup-server.sh` | server | Redis, Valkey, Dragonfly, Garnet; OS limits |
| `setup-client.sh` | each load generator | memtier_benchmark 2.5.2, redis-cli, sysstat |
| `fetch-kividb.sh` | server | a published KiviDB arm64 release binary as `~/bin/kividb-<name>`, SHA-256 checked (from a release tag or from a tarball on the server) |
| `engine.sh` | server | start/stop one engine with its flags; appends the command line and version to `~/logs/launch.log` |
| `sample.sh` | all three | CPU (user / kernel) and NIC bytes over the middle of a scenario |
| `run-suite.sh` | load generator 1 | loads the key space, runs every scenario from both load generators at once |
| `run-all.sh` | load generator 1 | all eight engine configurations, `ROUNDS` rounds, each engine once per round |
| `summarize.py` | anywhere with Python + `hdrhistogram` | `runs.csv` and `summary.csv` (merged latency histograms; the `limit` column) |
| `charts.py` | anywhere with Python + matplotlib | the SVG charts (`MAIN_ENGINES` picks and orders the engines) |
| `tables.py` | anywhere with Python | the Markdown tables of the suite's README |

## Changes from the 1.2.0 harness

- `engine.sh`: `kividb-130` (`--threads` = every vCPU), `kividb-130d` (default workers) and `kividb-122`; Redis Cluster nodes announce the server's public address as their hostname (`PUBLIC_HOST`).
- `run-suite.sh`: `SERVER` and `CLIENT2` are the addresses the load generators use; a measured run or a load that did not finish is repeated up to three times; Redis Cluster's key count and memory are read on the server; Redis Cluster runs the pipelined scenarios only (README, "Redis Cluster"); the client CPU of both generators is logged.
- `summarize.py`: a `net` limit for pipelined 300-connection rows that the network path bounds (README, "What differs").
- `fetch-kividb.sh`: release binaries only, checked against their SHA-256; no building on the VM.
- No rust toolchain, no 1.1.3 binary, no io-threads sweep, no profiling script run.

## Steps

```bash
# 1. machines (64 vCPU of the DPSv5 family)
HELPER=path/to/spotvm.sh REGION=centralindia bash create-vms.sh
# then the security-group rules, the ssh key from load generator 1, and the open-file limit (closing comment of create-vms.sh)

# 2. copy this folder to ~/h on all three machines, then
ssh srv 'bash ~/h/setup-server.sh'
scp kividb-linux-aarch64.tar.gz srv:src130.tgz
ssh srv 'bash ~/h/fetch-kividb.sh --file ~/src130.tgz <sha256 of the 1.3.0 tarball> 130'
ssh srv 'bash ~/h/fetch-kividb.sh v1.2.2 122'
ssh cl1 'bash ~/h/setup-client.sh'; ssh cl2 'bash ~/h/setup-client.sh'

# 3. the run (about 4.5 hours)
ssh cl1 'SERVER=<server address> CLIENT2=<load generator 2 address> nohup bash ~/h/run-all.sh > run-all.out 2>&1 &'

# 4. summarise and draw
python3 summarize.py results
MAIN_ENGINES="kividb-130 kividb-130d kividb-122 garnet dragonfly redis-cluster redis@24 valkey@24" python3 charts.py results charts
python3 tables.py results > tables.md

# 5. tear down: spotvm.sh --delete <rg> for each of the three groups
```
