#!/bin/bash
# Engine VM, observation 2: the RSS of a cold start on a 30M x 1 KB snapshot, every 0.1 s from `docker run` to the first
# PONG, and 10 s after it (VmRSS, VmHWM, the anonymous part, page-table size). Uses the dumps of loadtime.sh
# (/mnt/nvme/dumps-<round>/<build>.kdb), each build reading its own dump, builds in the order A B B A, page cache
# dropped before every start. INFO memory and smaps_rollup are kept at the first PONG. Nothing is removed.
#   obs_loadtrace.sh <build-a> <build-b> [dumps-dir]
set -uo pipefail
A=${1:-kividb-1.3.0}; B=${2:-kividb-1.2.2}; DUMPS=${3:-/mnt/nvme/dumps-r1}
OUT=${OBS_OUT:-/var/tmp/obs}; mkdir -p $OUT
n=0
for E in $A $B $B $A; do
  n=$((n + 1)); RUN=load-$E-$n
  STAMP=$(date +%s%N); NAME=obs-ld$STAMP; DATA=/mnt/nvme/data/obs-ld$STAMP
  IMG=$(cat /var/tmp/$E-image)
  /opt/mem/eng.sh stop
  sudo mkdir -p $DATA && sudo chmod 777 $DATA
  sudo ln "$DUMPS/$E.kdb" $DATA/dump.kdb
  sync; echo 3 | sudo tee /proc/sys/vm/drop_caches > /dev/null; sleep 2
  T0=$(date +%s.%N)
  sudo docker run -d --name $NAME --network host --security-opt seccomp=unconfined --ulimit memlock=-1 \
    --ulimit nofile=200000:200000 -v $DATA:/data "$IMG" --port 6379 --bind 0.0.0.0 --protected-mode no --dir /data > /dev/null
  PID=$(sudo docker inspect -f '{{.State.Pid}}' $NAME)
  echo "t_s,rss_kb,hwm_kb,anon_kb,pte_kb" > $OUT/$RUN.csv
  GOT=0
  for _ in $(seq 1 6000); do
    NOW=$(date +%s.%N)
    S=$(awk '/^VmRSS:/{r=$2} /^VmHWM:/{h=$2} /^VmPTE:/{p=$2} END{print r "," h "," p}' /proc/$PID/status 2>/dev/null)
    AN=$(sudo awk '/^Anonymous:/{print $2}' /proc/$PID/smaps_rollup 2>/dev/null)
    echo "$(awk -v a="$NOW" -v b="$T0" 'BEGIN{printf "%.2f", a - b}'),$(echo $S | cut -d, -f1,2),$AN,$(echo $S | cut -d, -f3)" >> $OUT/$RUN.csv
    if redis-cli -p 6379 ping 2>/dev/null | grep -q PONG; then GOT=1; break; fi
    sleep 0.1
  done
  if [ $GOT = 1 ]; then
    redis-cli -p 6379 info memory | tr -d '\r' > $OUT/$RUN-info-memory-pong.txt
    sudo cp /proc/$PID/smaps_rollup $OUT/$RUN-smaps-rollup-pong.txt
    cp /proc/$PID/status $OUT/$RUN-status-pong.txt
    for i in 1 2 3 4 5 6 7 8 9 10; do
      sleep 1
      NOW=$(date +%s.%N)
      S=$(awk '/^VmRSS:/{r=$2} /^VmHWM:/{h=$2} /^VmPTE:/{p=$2} END{print r "," h "," p}' /proc/$PID/status)
      AN=$(sudo awk '/^Anonymous:/{print $2}' /proc/$PID/smaps_rollup)
      echo "$(awk -v a="$NOW" -v b="$T0" 'BEGIN{printf "%.2f", a - b}'),$(echo $S | cut -d, -f1,2),$AN,$(echo $S | cut -d, -f3)" >> $OUT/$RUN.csv
    done
  fi
  sudo docker logs $NAME > $OUT/$RUN.log 2>&1
  sudo docker stop -t 10 $NAME > /dev/null 2>&1
done
echo OBS-LOADTRACE-DONE
