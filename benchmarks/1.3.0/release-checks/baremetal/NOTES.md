# Notes (bare metal, 1.3.0 vs 1.2.2)

- AWS us-east-1f, two c7gn.metal (server and load generator), Ubuntu 22.04 arm64 AMI ami-009a0aab2094cd1f4, 100 GB gp3 root, cluster placement group, a security group allowing SSH from one address, and SSH and 6379-6380 from the group itself. Launched with shutdown behaviour `terminate` and a `shutdown -h +180` timer as a safety net. Launched 08:29 UTC, session 08:32-08:58 UTC (about 26 minutes), instances terminated afterwards. Both machines were then released together with their volume, key pair, placement group and security group.
- Binaries: the 1.3.0 default-variant `linux-aarch64` binary (commit `957b0f11`) was copied to the server from the laptop; 1.2.2 was downloaded on the server from the release page and checked against `SHA256SUMS.txt`. Nothing was built.
- The session driver (`harness/run-session.sh`) ran on the load-generator machine under `nohup`, reaching the server and itself over the private network, so the run did not depend on the laptop connection.
- Method as in the 1.2.1 check, with three server variants per round: 1.2.2 with `--threads 32`, 1.3.0 with `--threads 32`, and 1.3.0 without `--threads` (`DEFAULT_THREADS=1` in `harness/start-server.sh`). The start script records the worker count and the log lines about threads in `launch.log`. With no `--threads`, 1.3.0 started 30 workers on the 32 permitted cores.
- Order: 1.2.2, 1.3.0, 1.3.0-default in round 1; reversed in rounds 2 and 3; forward again in round 4.
- `vmstat 5` on both machines during every round, for the CPU table.
- Garnet, Dragonfly and Redis were not run; the user-data scripts install only what the two machines need (redis-cli, memtier 2.5.2).
- memtier, scenario matrix, connections, key count, value size and duration are the same as in the earlier check.
- To rerun: launch the two machines with `harness/user_data-*.sh`, copy `start-server.sh`, `stop-server.sh` to the server and `run-matrix.sh`, `summarize.py` to the load generator under `~/kivi-benchmark/scripts/`, put the binaries in `~/bin122` and `~/bin130`, then `harness/run-session.sh <key> <server-public> <server-private> <client-public> <out>`. `harness/aggregate.py <unpacked client results> <unpacked server vmstat> <out>` makes the tables (the server vmstat directory holds a `srvvm/` folder).
- The CPU figure averages the `vmstat` samples above half the machine's peak sample, which keeps the measurement windows and drops the load phase and the gaps between scenarios.
- Addresses in the raw output are replaced by `SERVER`.
