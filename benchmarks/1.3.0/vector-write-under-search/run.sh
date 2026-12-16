#!/usr/bin/env bash
# Issue 1183 run: servers on cpus 0-1, load on 2-7, persistence off.
#   run.sh <out-dir> <reps> <servers...>   server = redis | path to a kividb binary
# Env: RATES="0 500 2000" VARIANTS="full" DUR=15 ALGO=HNSW DIM=384 PERF=0
set -u
OUT=$1; REPS=$2; shift 2
SERVERS=("$@")
RATES=${RATES:-"0 500 2000"}
VARIANTS=${VARIANTS:-full}
DUR=${DUR:-15}
ALGO=${ALGO:-HNSW}
DIM=${DIM:-384}
PORT=6390
mkdir -p "$OUT"
BENCH=$HOME/i1183/kvbench
N=0

wait_port() {
  for _ in $(seq 1 100); do
    redis-cli -p $PORT ping 2>/dev/null | grep -q PONG && return 0
    sleep 0.2
  done
  return 1
}

start_server() {
  N=$((N+1))
  if [ "$1" = redis ]; then
    docker run -d --name "r1183-$(date +%s)-$N" --network host --cpuset-cpus 0,1 redis:8.12 \
      redis-server --port $PORT --save '' --appendonly no --protected-mode no > /dev/null
  else
    taskset -c 0,1 "$1" --port $PORT --bind 127.0.0.1 --threads 2 --save '' --appendonly no \
      --loglevel warning > "$OUT/server-$N.log" 2>&1 &
  fi
  wait_port
}

stop_server() {
  if [ "$1" = redis ]; then
    docker stop $(docker ps -q --filter name=r1183) > /dev/null
  else
    redis-cli -p $PORT shutdown nosave > /dev/null 2>&1
    sleep 1
    pkill -f "[k]ividb.*--port $PORT" 2>/dev/null
  fi
  for _ in $(seq 1 50); do redis-cli -p $PORT ping > /dev/null 2>&1 || break; sleep 0.2; done
}

settle() {
  for _ in $(seq 1 120); do
    info=$(redis-cli -p $PORT FT.INFO "octelium:vec:idx:$DIM" 2>/dev/null | tr '\n' ' ')
    case "$info" in *"indexing 0"*) break;; esac
    sleep 1
  done
  sleep 5
}

name_of() { if [ "$1" = redis ]; then echo redis; else basename "$1"; fi; }

for rep in $(seq 1 "$REPS"); do
  for s in "${SERVERS[@]}"; do
    name=$(name_of "$s")
    start_server "$s"
    redis-cli -p $PORT CONFIG GET save | tr '\n' ' ' >> "$OUT/config.txt"; echo " $name" >> "$OUT/config.txt"
    KV_MODE=preload KV_ALGO=$ALGO KV_DIM=$DIM KV_ADDR=127.0.0.1:$PORT taskset -c 2-7 "$BENCH" \
      -test.run TestKV1183 -test.v -test.timeout 30m 2>&1 | grep -E "PRELOAD|FAIL|preload" | sed "s/^/$name rep$rep /" >> "$OUT/preload.txt"
    settle
    redis-cli -p $PORT dbsize | sed "s/^/$name rep$rep dbsize /" >> "$OUT/preload.txt"
    for v in $VARIANTS; do
      for r in $RATES; do
        [ "$r" = 0 ] && [ "$v" != full ] && continue
        if [ "${PERF:-0}" = 1 ] && [ "$r" != 0 ]; then
          pid=$(pgrep -f "[k]ividb.*--port $PORT" | head -1)
          [ -z "$pid" ] && pid=$(pgrep -f "[r]edis-server.*$PORT" | head -1)
          ( sleep 3; sudo perf record -F 999 -g -p "$pid" -o "$OUT/perf-$name-$v-$r-rep$rep.data" -- sleep 8 > /dev/null 2>&1 ) &
          PERFPID=$!
        fi
        KV_MODE=run KV_RATE=$r KV_VARIANT=$v KV_DUR=$DUR KV_DIM=$DIM KV_LABEL="$name rep$rep" \
          KV_ADDR=127.0.0.1:$PORT taskset -c 2-7 "$BENCH" -test.run TestKV1183 -test.v -test.timeout 10m 2>&1 \
          | grep -E "^RESULT|upsert:" >> "$OUT/results.txt"
        [ -n "${PERFPID:-}" ] && wait "$PERFPID"
        PERFPID=
      done
    done
    stop_server "$s"
  done
done
echo ALLDONE >> "$OUT/results.txt"
