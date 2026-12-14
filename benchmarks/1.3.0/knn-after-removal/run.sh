#!/usr/bin/env bash
# KNN after removal: each binary in turn, server on cpus 0-1 (--threads 2),
# load on cpus 2-3.
#   run.sh <out-dir> <reps> <kividb binaries...>
# Env: SUITES="knn bgsave reach reachsave" PY=python3
# (reachsave: reach.py with a SAVE and a restart once the group has left)
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
PORT=6391

start() {
  local bin=$1 dir=$2
  mkdir -p "$dir"
  taskset -c 0,1 "$bin" --port $PORT --bind 127.0.0.1 --threads 2 --dir "$dir" \
    --save '' --appendonly no --enable-debug-command yes --loglevel warning \
    > "$dir/server.log" 2>&1 &
  for _ in $(seq 1 100); do
    redis-cli -p $PORT ping 2>/dev/null | grep -q PONG && return 0
    sleep 0.2
  done
  echo "server $bin did not start" >&2
  return 1
}

stop() {
  redis-cli -p $PORT shutdown nosave > /dev/null 2>&1
  for _ in $(seq 1 50); do redis-cli -p $PORT ping > /dev/null 2>&1 || break; sleep 0.2; done
}

# run.sh __restart <binary> <dir>: what reach.py runs as RESTART_CMD.
if [ "${1:-}" = __restart ]; then
  stop
  start "$2" "$3" || exit 1
  redis-cli -p $PORT DEBUG SET-ACTIVE-EXPIRE 0 > /dev/null
  exit 0
fi

OUT=$1; REPS=$2; shift 2
BINS=("$@")
SUITES=${SUITES:-"knn bgsave reach reachsave"}
PY=${PY:-python3}
mkdir -p "$OUT"

for rep in $(seq 1 "$REPS"); do
  for bin in "${BINS[@]}"; do
    name=$(basename "$bin")
    for suite in $SUITES; do
      case $suite in
        knn)
          for row in "none 0" "del 0.15" "expire 0.90"; do
            set -- $row
            start "$bin" "$OUT/data-$name" || continue
            echo "== $name rep $rep knn $1 $2" | tee -a "$OUT/knn.log"
            taskset -c 2,3 $PY "$HERE/knn.py" $PORT "$1" "$2" 2>&1 | tee -a "$OUT/knn.log"
            stop
          done
          ;;
        bgsave)
          start "$bin" "$OUT/data-$name" || continue
          echo "== $name rep $rep bgsave" | tee -a "$OUT/bgsave.log"
          taskset -c 2,3 $PY "$HERE/bgsave.py" $PORT 2>&1 | tee -a "$OUT/bgsave.log"
          stop
          ;;
        reach|reachsave)
          start "$bin" "$OUT/data-$name" || continue
          redis-cli -p $PORT DEBUG SET-ACTIVE-EXPIRE 0 > /dev/null
          restart=
          [ $suite = reachsave ] && restart="bash $HERE/run.sh __restart $bin $OUT/data-$name"
          for ef in 4000 10; do
            for mode in del expireactive overwrite delreuse compact; do
              echo "== $name rep $rep $suite $mode ef $ef" >> "$OUT/$suite.log"
              RESTART_CMD=$restart taskset -c 2,3 $PY "$HERE/reach.py" $PORT $mode 5 $ef 2>&1 \
                | tee -a "$OUT/$suite.log" | grep SUMMARY
            done
          done
          stop
          ;;
      esac
    done
  done
done
