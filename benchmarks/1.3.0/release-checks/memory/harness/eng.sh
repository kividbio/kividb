#!/bin/bash
# Server-side engine control for the memory suite. Every engine runs in Docker with host networking on
# port 6379, data directory on the local NVMe disk (/mnt/nvme/data/d<stamp>), one engine at a time.
#
#   eng.sh start <engine> <profile> [extra engine args]
#                                      engine:  kividb-1.2.2 | kividb-1.3.0 (images built by setup-server.sh)
#                                      profile: plain   (no persistence)
#                                               persist (AOF on where the engine has one, automatic rewrites off)
#   eng.sh stop                        stop the engine
#   eng.sh pid                         host PID of the engine's main process
#   eng.sh cgroup                      the engine container's cgroup directory
#
# The KiviDB builds under test are named by /var/tmp/kividb-1.3.0-image and /var/tmp/kividb-1.2.2-image (the published
# release tarballs), both wrapped by setup-server.sh.
# Nothing is ever removed: every start gets a new container name and a new data directory under /mnt/nvme/data
# (the current ones are in /var/tmp/mem/engname and /var/tmp/mem/datadir); stop only stops the container.
set -euo pipefail
BASE=/mnt/nvme/data
mkdir -p /var/tmp/mem
NAME=$(cat /var/tmp/mem/engname 2>/dev/null || echo memeng)
DATA=$(cat /var/tmp/mem/datadir 2>/dev/null || echo $BASE)
NCPU=$(nproc)

start() {
  local E=$1 P=$2 IMG ARGS
  shift 2; local EXTRA="$*"
  local STAMP; STAMP=$(date +%s%N)
  NAME=memeng-$STAMP; DATA=$BASE/d$STAMP
  echo $NAME > /var/tmp/mem/engname; echo $DATA > /var/tmp/mem/datadir
  sudo mkdir -p $DATA && sudo chmod 777 $DATA
  case $E in
    kividb-*)
      IMG=$(cat /var/tmp/$E-image)
      ARGS="--port 6379 --bind 0.0.0.0 --protected-mode no --dir /data"
      [ "$P" = persist ] && ARGS="$ARGS --aof --aof-rewrite-percentage 0"
      ;;
    *) echo "unknown engine $E" >&2; exit 2 ;;
  esac
  # shellcheck disable=SC2086
  eval sudo docker run -d --name $NAME --network host --security-opt seccomp=unconfined \
    --ulimit memlock=-1 --ulimit nofile=200000:200000 -v $DATA:/data $IMG $ARGS $EXTRA > /dev/null
  for _ in $(seq 1 120); do redis-cli -p 6379 ping 2>/dev/null | grep -q PONG && break; sleep 0.5; done
  redis-cli -p 6379 ping | grep -q PONG
  echo "$E $P $(sudo docker inspect -f '{{.Config.Image}}' $NAME) $(redis-cli -p 6379 info server | grep -E '^(redis_version|kividb_version|dragonfly_version|valkey_version):' | tr -d '\r' | tr '\n' ' ')"
  sudo docker inspect -f '{{.Config.Cmd}}' $NAME
  # record repl-backlog-size, and that no backlog is allocated without a replica
  case $E in kividb-*) echo "backlog: repl-backlog-size=$(redis-cli -p 6379 config get repl-backlog-size | tail -1) $( (redis-cli -p 6379 info replication | tr -d '\r' | grep -E '^(role|connected_slaves|repl_backlog_active|repl_backlog_size|repl_backlog_histlen):' | tr '\n' ' ') || true)" ;; esac
  # the engine's thread count (OS threads) and any worker/thread line its log prints
  echo "threads: $(ls /proc/$(sudo docker inspect -f '{{.State.Pid}}' $NAME)/task | wc -l) os-threads; log: $(sudo docker logs $NAME 2>&1 | grep -iE 'worker|thread|shard' | head -3 | tr '\n' '|')"
  sleep 2; echo "start-memory: $(redis-cli -p 6379 info memory | tr -d '\r' | grep -E '^(used_memory|used_memory_rss):' | tr '\n' ' ')"
}
stop() {
  sudo docker logs $NAME > /var/tmp/mem/last-engine.log 2>&1 || true
  sudo docker stop -t 10 $NAME > /dev/null 2>&1 || true
  sync; echo 3 | sudo tee /proc/sys/vm/drop_caches > /dev/null
}
mkdir -p /var/tmp/mem
case $1 in
  start) shift; start "$@" ;;
  stop) stop ;;
  pid) sudo docker inspect -f '{{.State.Pid}}' $NAME ;;
  cgroup) echo "/sys/fs/cgroup/system.slice/docker-$(sudo docker inspect -f '{{.Id}}' $NAME).scope" ;;
  *) echo "usage: eng.sh start|stop|pid|cgroup" >&2; exit 2 ;;
esac
