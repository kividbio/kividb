#!/usr/bin/env bash
# run.sh ROUNDS NAME=BINARY...: the list rows of README.md for each build,
# ROUNDS rounds, the builds alternating within each round. Each set of rows
# runs on a fresh server. Output: results/<NAME>.txt (appended), and
# memtier's own output under $OUT (default ~/out/list-large-values).
#
#   benchmarks/1.3.0/list-large-values/run.sh 3 \
#       1.2.2=$HOME/r/target/release/kividb master=$HOME/m/target/release/kividb \
#       branch=target/release/kividb
#
# Needs an 8-vCPU Linux host (the server on CPUs 0-3, memtier on 4-7; see
# session.sh for SCPU/CCPU), memtier_benchmark, redis-cli, and about 24 GB of
# memory: the 2 KB LPUSH rows leave 10,000 lists of ~500 elements.
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
ROUNDS=${1:?usage: run.sh ROUNDS NAME=BINARY...}
shift
OUT=${OUT:-$HOME/out/list-large-values}
mkdir -p "$HERE/results" "$OUT"

# 100-byte elements: 10,000 lists of 100 to read, then pushes and pops on q:.
S100="loadl:0:0:100 lrange:16:400000:100 lrange:1:200000:100 lindex:16:4000000:100 lindex:1:1500000:100"
S100="$S100 lpush:16:4000000:100 lpush:1:1500000:100 rpush:16:4000000:100 rpush:1:1500000:100"
S100="$S100 lpop:16:4000000:100 lpop:1:1500000:100"
# 2 KB elements, the same rows.
S2K="loadl:0:0:2048 lrange:16:40000:2048 lrange:1:30000:2048 lindex:16:3000000:2048 lindex:1:1500000:2048"
S2K="$S2K lpush:16:1500000:2048 lpush:1:1000000:2048 rpush:16:1500000:2048 rpush:1:1000000:2048"
S2K="$S2K lpop:16:1500000:2048 lpop:1:1000000:2048"
# The order of the release check: 2 KB set members first (12 GB), FLUSHALL,
# then LPUSH of 2 KB.
HIST="sadd:16:6000000:2048 flush lpush:16:1500000:2048 lpush:1:1000000:2048"
# used_memory per key of 100,000 lists of 10 elements.
MEM="memsmall:0:0:100 flush memsmall:0:0:2048"

for r in $(seq "$ROUNDS"); do
  for build in "$@"; do
    name=${build%%=*} bin=${build#*=}
    for set in S100 S2K HIST MEM; do
      {
        echo "== round $r $name $set ($("$bin" --version 2> /dev/null | head -1))"
        STEPS="${!set}" bash "$HERE/session.sh" "$bin" "$OUT/$name-$set-r$r"
      } | tee -a "$HERE/results/$name.txt"
    done
  done
done
