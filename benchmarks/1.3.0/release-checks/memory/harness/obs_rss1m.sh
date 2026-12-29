#!/bin/bash
# Engine VM, observation 1: RSS after the first million keys. Writes 100 B random values in steps of 100k keys
# (then 2M, 3M, 4M, 5M, 6M) into a fresh engine of each build, builds in the order A B B A, and after every step
# records keys, used_memory, VmRSS, the anonymous and huge-page parts (smaps_rollup), the page-table size (VmPTE)
# and the number of mappings. INFO memory is kept in full at 1M and 2M keys. Nothing is removed.
#   obs_rss1m.sh <build-a> <build-b>
set -uo pipefail
A=${1:-kividb-1.3.0}; B=${2:-kividb-1.2.2}
OUT=${OBS_OUT:-/var/tmp/obs}; mkdir -p $OUT
MT_IMG=ghcr.io/warefeats/memtier-benchmark:2.5.1
STEPS="100000 200000 300000 400000 500000 600000 700000 800000 900000 1000000 1100000 1200000 1300000 1400000 1500000 2000000 3000000 4000000 5000000 6000000"
n=0
for E in $A $B $B $A; do
  n=$((n + 1)); RUN=rss1m-$E-$n
  /opt/mem/eng.sh stop
  /opt/mem/eng.sh start "$E" plain | tee $OUT/$RUN.engine.txt
  PID=$(/opt/mem/eng.sh pid)
  echo "keys,used_memory,rss_kb,anon_kb,anon_huge_kb,vm_pte_kb,maps,threads" > $OUT/$RUN.csv
  row() {
    local k=$1
    local used rss anon huge pte maps thr
    used=$(redis-cli -p 6379 info memory | tr -d '\r' | awk -F: '/^used_memory:/{print $2}')
    rss=$(awk '/^VmRSS:/{print $2}' /proc/$PID/status)
    pte=$(awk '/^VmPTE:/{print $2}' /proc/$PID/status)
    thr=$(awk '/^Threads:/{print $2}' /proc/$PID/status)
    anon=$(sudo awk '/^Anonymous:/{print $2}' /proc/$PID/smaps_rollup)
    huge=$(sudo awk '/^AnonHugePages:/{print $2}' /proc/$PID/smaps_rollup)
    maps=$(sudo cat /proc/$PID/maps | wc -l)
    echo "$k,$used,$rss,$anon,$huge,$pte,$maps,$thr" >> $OUT/$RUN.csv
  }
  sleep 3; row 0
  prev=0
  for C in $STEPS; do
    docker run --name obs-mt-$(date +%s%N) --network host $MT_IMG memtier_benchmark -s 127.0.0.1 -p 6379 --protocol=redis \
      --ratio=1:0 --random-data --data-size=100 --key-pattern=P:P --key-minimum=$((prev + 1)) --key-maximum=$C \
      --requests=allkeys --threads=8 --clients=8 --pipeline=32 --hide-histogram > $OUT/$RUN-to-$C.memtier.txt 2>&1
    sleep 10
    row $C
    if [ "$C" = 1000000 ] || [ "$C" = 2000000 ]; then
      redis-cli -p 6379 info memory | tr -d '\r' > $OUT/$RUN-info-memory-$C.txt
      sudo cp /proc/$PID/smaps_rollup $OUT/$RUN-smaps-rollup-$C.txt
      cp /proc/$PID/status $OUT/$RUN-status-$C.txt
    fi
    prev=$C
  done
  /opt/mem/eng.sh stop
done
echo OBS-RSS1M-DONE
