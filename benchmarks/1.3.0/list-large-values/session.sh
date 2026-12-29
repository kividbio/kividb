#!/usr/bin/env bash
# session.sh BIN OUTDIR: start the server BIN on CPUs $SCPU (--threads $STHR),
# then run the steps in $STEPS with memtier_benchmark ($CT threads) on CPUs
# $CCPU. One line per step on stdout; memtier's output in OUTDIR.
#
# A step is NAME:PIPELINE:REQUESTS:VALUE_BYTES:
#   lpush, rpush   q:1..10000, a new random value each request
#   lpop           q:1..10000
#   lrange, lindex l:1..10000 (LRANGE k 0 99, LINDEX k 50)
#   sadd           s:1..100000, a new random member each request
#   loadl:0:0:V    10,000 lists l:1..10000 of 100 elements of V bytes
#   memsmall:0:0:V 100,000 lists m:1..100000 of 10 elements of V bytes:
#                  used_memory before and after, and per key
#   flush          FLUSHALL
# Connections: 16 per memtier thread at pipeline 1, 4 at pipeline 16 (as
# the release-check harness). Keys are drawn at random.
# PERF=stat: perf stat of the server for each step (page faults, mprotect
# and other system calls), in OUTDIR/*.perfstat. PERF=record: perf record -g
# of the server for each step, in OUTDIR/*.perf.data.
set -u
BIN=$1 OUT=$2
PORT=${PORT:-7001} SCPU=${SCPU:-0-3} STHR=${STHR:-4} CCPU=${CCPU:-4-7} CT=${CT:-4}
mkdir -p "$OUT"
redis-cli -p "$PORT" shutdown nosave > /dev/null 2>&1
sleep 1
D=$(mktemp -d)
cd "$D" || exit 1
taskset -c "$SCPU" "$BIN" --port "$PORT" --threads "$STHR" --protected-mode no --dir "$D" > "$OUT/server.log" 2>&1 &
SPID=$!
for _ in $(seq 50); do redis-cli -p "$PORT" ping > /dev/null 2>&1 && break; sleep 0.2; done
redis-cli -p "$PORT" config set save "" > /dev/null
ticks() { awk '{print $14 + $15}' "/proc/$SPID/stat"; }
sys_ticks() { awk '{print $15}' "/proc/$SPID/stat"; }
used_memory() { redis-cli -p "$PORT" info memory | tr -d '\r' | awk -F: '/^used_memory:/ {print $2}'; }
cmd_of() {
  case $1 in
    lpush) echo "LPUSH __key__ __data__" ;;
    rpush) echo "RPUSH __key__ __data__" ;;
    lpop) echo "LPOP __key__" ;;
    lrange) echo "LRANGE __key__ 0 99" ;;
    lindex) echo "LINDEX __key__ 50" ;;
    sadd) echo "SADD __key__ __data__" ;;
  esac
}
args_of() {
  case $1 in
    lpush|rpush) echo "--key-prefix=q: -R --key-maximum=10000" ;;
    lpop) echo "--key-prefix=q: --key-maximum=10000" ;;
    lrange|lindex) echo "--key-prefix=l: --key-maximum=10000" ;;
    sadd) echo "--key-prefix=s: -R --key-maximum=100000" ;;
  esac
}
k=0
for step in $STEPS; do
  k=$((k + 1))
  IFS=: read -r name p total v <<< "$step"
  case $name in
    loadl)
      args=""; for _ in $(seq 100); do args="$args __data__"; done
      taskset -c "$CCPU" memtier_benchmark -p "$PORT" --hide-histogram -t 1 -c 1 --pipeline 32 -n allkeys \
        --command="RPUSH __key__$args" --command-key-pattern=P --key-minimum=1 --key-maximum=10001 \
        --key-prefix=l: -d "$v" > "$OUT/load.txt" 2>&1
      echo "loaded l:777 llen=$(redis-cli -p "$PORT" llen l:777) $(redis-cli -p "$PORT" object encoding l:777)"
      continue ;;
    memsmall)
      sleep 1; m0=$(used_memory)
      args=""; for _ in $(seq 10); do args="$args __data__"; done
      taskset -c "$CCPU" memtier_benchmark -p "$PORT" --hide-histogram -t 1 -c 1 --pipeline 32 -n allkeys \
        --command="RPUSH __key__$args" --command-key-pattern=P --key-minimum=1 --key-maximum=100001 \
        --key-prefix=m: -d "$v" > "$OUT/memsmall-$v.txt" 2>&1
      sleep 1; m1=$(used_memory)
      echo "memsmall-$v keys=$(redis-cli -p "$PORT" dbsize) llen=$(redis-cli -p "$PORT" llen m:777)" \
        "enc=$(redis-cli -p "$PORT" object encoding m:777) used_memory_delta=$((m1 - m0)) per_key=$(((m1 - m0) / 100000))"
      continue ;;
    flush) redis-cli -p "$PORT" flushall > /dev/null; sleep 1; continue ;;
  esac
  c=16; [ "$p" = 16 ] && c=4
  n=$((total / (CT * c)))
  f="$OUT/$k-$name-$v-p$p"
  PP=
  if [ "${PERF:-}" = stat ]; then
    sudo perf stat -e task-clock,page-faults,context-switches,syscalls:sys_enter_mmap,syscalls:sys_enter_munmap,syscalls:sys_enter_mprotect,syscalls:sys_enter_madvise,syscalls:sys_enter_futex \
      -p "$SPID" -o "$f.perfstat" &
    PP=$!
    sleep 0.5
  elif [ "${PERF:-}" = record ]; then
    sudo perf record -g -p "$SPID" -o "$f.perf.data" > /dev/null 2>&1 &
    PP=$!
    sleep 0.5
  fi
  t0=$(ticks); s0=$(sys_ticks)
  # shellcheck disable=SC2046
  taskset -c "$CCPU" memtier_benchmark -p "$PORT" --hide-histogram -t "$CT" -c "$c" --pipeline "$p" -n "$n" \
    --distinct-client-seed --randomize --key-minimum=1 -d "$v" \
    --command="$(cmd_of "$name")" --command-key-pattern=R $(args_of "$name") > "$f.txt" 2>&1
  t1=$(ticks); s1=$(sys_ticks)
  if [ -n "$PP" ]; then sudo kill -INT $(pgrep -P "$PP") "$PP" 2> /dev/null; wait "$PP" 2> /dev/null; sleep 0.5; fi
  ops=$(awk '/^Totals/ {print $2}' "$f.txt")
  awk -v n="$name-$v" -v p="$p" -v o="$ops" -v t0="$t0" -v t1="$t1" -v s0="$s0" -v s1="$s1" -v req="$((n * CT * c))" \
    'BEGIN {printf "%s p%s %s ops/s server_cpu=%.1fs (sys %.1fs) cpu_us_per_op=%.2f\n", n, p, o, (t1-t0)/100, (s1-s0)/100, (t1-t0)*1e4/req}'
done
redis-cli -p "$PORT" shutdown nosave > /dev/null 2>&1
wait "$SPID" 2> /dev/null
