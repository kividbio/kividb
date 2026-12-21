#!/bin/bash
# Engine VM, observation 3: how long the fork of BGSAVE takes. A fresh engine of each build (data directory on tmpfs,
# so the 31 GB dump does not need the disk) gets 30M keys x 1 KB of random bytes, then strace (seccomp-bpf, clone only)
# is attached to the main process and BGSAVE is issued with no other traffic. Records the duration of the clone call,
# and before it VmRSS, VmPTE (page tables, which the fork copies), the number of mappings, the anonymous and
# huge-page parts. Builds in the order A B B A. Nothing is removed.
#   obs_fork.sh <build-a> <build-b>
set -uo pipefail
A=${1:-kividb-1.3.0}; B=${2:-kividb-1.2.2}
OUT=${OBS_OUT:-/var/tmp/obs}; mkdir -p $OUT
MT_IMG=ghcr.io/warefeats/memtier-benchmark:2.5.1
n=0
for E in $A $B $B $A; do
  n=$((n + 1)); RUN=fork-$E-$n
  STAMP=$(date +%s%N); NAME=obs-fk$STAMP; DATA=/dev/shm/obs-fk$STAMP
  IMG=$(cat /var/tmp/$E-image)
  /opt/mem/eng.sh stop
  sudo mkdir -p $DATA && sudo chmod 777 $DATA
  sudo docker run -d --name $NAME --network host --security-opt seccomp=unconfined --cap-add SYS_PTRACE --ulimit memlock=-1 \
    --ulimit nofile=200000:200000 -v $DATA:/data "$IMG" --port 6379 --bind 0.0.0.0 --protected-mode no --dir /data > /dev/null
  for _ in $(seq 1 120); do redis-cli -p 6379 ping 2>/dev/null | grep -q PONG && break; sleep 0.5; done
  PID=$(sudo docker inspect -f '{{.State.Pid}}' $NAME)
  docker run --name obs-mt-$(date +%s%N) --network host $MT_IMG memtier_benchmark -s 127.0.0.1 -p 6379 --protocol=redis \
    --ratio=1:0 --random-data --data-size=1024 --key-pattern=P:P --key-minimum=1 --key-maximum=30000000 \
    --requests=allkeys --threads=8 --clients=8 --pipeline=32 --hide-histogram > $OUT/$RUN-load.memtier.txt 2>&1
  sleep 20
  {
    echo "dbsize=$(redis-cli -p 6379 dbsize)"
    redis-cli -p 6379 info memory | tr -d '\r' | grep -E '^(used_memory|used_memory_rss):'
    grep -E '^(VmRSS|VmPTE|VmHWM|Threads):' /proc/$PID/status
    sudo grep -E '^(Rss|Pss|Anonymous|AnonHugePages|Private_Dirty):' /proc/$PID/smaps_rollup
    echo "maps=$(sudo cat /proc/$PID/maps | wc -l)"
    echo "thp=$(cat /sys/kernel/mm/transparent_hugepage/enabled)"
  } > $OUT/$RUN.before.txt
  # strace ends by itself after 120 s (the fork happens within the first seconds after BGSAVE)
  sudo timeout 120 strace --seccomp-bpf -f -e trace=clone,clone3,fork,vfork -T -tt -p $PID -o $OUT/$RUN.strace > /dev/null 2>&1 &
  STR=$!
  sleep 3
  redis-cli -p 6379 bgsave > $OUT/$RUN.bgsave-reply.txt
  for _ in $(seq 1 600); do
    redis-cli -p 6379 info persistence | tr -d '\r' | grep -q '^rdb_bgsave_in_progress:0' && break; sleep 1
  done
  redis-cli -p 6379 info persistence | tr -d '\r' > $OUT/$RUN.persistence.txt
  wait $STR
  sudo docker logs $NAME > $OUT/$RUN.log 2>&1
  sudo docker stop -t 20 $NAME > /dev/null 2>&1
done
echo OBS-FORK-DONE
