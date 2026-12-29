#!/usr/bin/env bash
# on the server VM: Redis Cluster and kvrocks, run after session.sh's KiviDB, Redis, Valkey and Dragonfly rounds.
# The first matrix run of Redis Cluster stopped at its memory pass (memory.csv kept); this is the rerun with the
# per-run time limit (MT_TIMEOUT, see datatypes.sh): a memtier run that does not finish in 60 s is stopped and repeated.
# Redis Cluster at pipeline 1 with write commands (and INCR) did not finish under memtier's cluster mode on this network
# path in any of four tries per run, so those cells are empty. kvrocks ran with the same limit; ZADD/ZRANGE at 2 KB,
# pipeline 16 ran again with MT_TIMEOUT=300 because RocksDB's write throttling makes those runs long.
set -u
cd ~
source ~/env.sh
export MT_TIMEOUT=60
RUN=redis-cluster MEMPASS=0 bash harness/datatypes.sh redis-cluster > ~/out/log-redis-cluster.txt 2>&1
cp ~/keep/cluster-memory.csv ~/out/datatypes/redis-cluster/memory.csv
bash harness/run-all.sh kvrocks > ~/run-all2.log 2>&1
export MT_TIMEOUT=300
RUN=kvrocks-r2 MEMPASS=0 GROUPS_=zset SIZES=2048 ONLY_P=16 bash harness/datatypes.sh kvrocks > ~/out/log-kvrocks-r2.txt 2>&1
