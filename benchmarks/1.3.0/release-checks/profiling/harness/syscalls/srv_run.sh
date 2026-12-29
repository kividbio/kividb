#!/usr/bin/env bash
# srv_run.sh: runs on the server VM. For each round, each build (order rotates),
# start the build with --threads 16, load 1,000,000 keys of 100 B, then for each load:
# memtier on the client ($CLI, over ssh) for $T s; from second $W0:
#   window 1 ($SECS s): the harness's counters: /proc utime+stime, perf stat
#     raw_syscalls:sys_enter, context-switches, task-clock; per-thread voluntary and
#     involuntary switches; INFO commands processed (ops in the window); client CPU busy
#   window 2 ($SECS s): perf stat of raw_syscalls and the syscalls seen (which syscalls; other = raw - those two)
# Output: ~/sysc/<build>/r<round>/<load>.{stat1,stat2,json,txt} and ~/sysc/rows.csv
set -u
CLI=${CLI:?} SRV=${SRV:?} PORT=${PORT:-7001}
ROUNDS=${ROUNDS:-5} SECS=${SECS:-10} T=${T:-34} W0=${W0:-8}
BUILDS=${BUILDS:-"1.2.2 957b0f11 cb78c223"}
LOADS=${LOADS:-"c512p1 c64p1 c1p1 c128p16"}
OUT=~/sysc; mkdir -p "$OUT"
HZ=$(getconf CLK_TCK)
ROWS=$OUT/rows.csv
[ -f "$ROWS" ] || echo "build,round,load,secs,user_s,sys_s,ops_window,ops_memtier,us_per_op,syscalls_per_op,ctxsw_per_op,vol_per_op,invol_per_op,client_busy,uring_enter_per_op,futex_per_op,other_sc_per_op" > "$ROWS"
SSHO="-o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR"

cmds() { redis-cli -p "$PORT" info stats | tr -d '\r' | awk -F: '/^total_commands_processed:/ {print $2}'; }
ctx() { # summed voluntary and involuntary switches of every thread
  cat /proc/"$1"/task/*/status 2> /dev/null | awk '/^voluntary_ctxt_switches/ {v+=$2} /^nonvoluntary_ctxt_switches/ {n+=$2} END {print v+0, n+0}'
}
start() { # build
  redis-cli -p "$PORT" shutdown nosave > /dev/null 2>&1; sleep 1; pkill -f -- "--port $PORT " ; sleep 1
  rm -rf /tmp/srv; mkdir -p /tmp/srv
  (cd /tmp/srv && setsid -f ~/bin/kividb-"$1" --port "$PORT" --bind 0.0.0.0 --protected-mode no --dir /tmp/srv \
    --loglevel warning --threads 16 > /tmp/srv/log 2>&1 < /dev/null)
  for _ in $(seq 100); do redis-cli -p "$PORT" ping 2> /dev/null | grep -q PONG && break; sleep 0.1; done
  redis-cli -p "$PORT" config set save "" > /dev/null
  PID=$(redis-cli -p "$PORT" info server | tr -d '\r' | awk -F: '/^process_id:/ {print $2}')
  ssh $SSHO "$CLI" "memtier_benchmark -s $SRV -p $PORT --hide-histogram --key-prefix=key: -t 1 -c 1 --pipeline 64 \
    -n allkeys --key-minimum=1 --key-maximum=1000001 --key-pattern=P:P --ratio=1:0 -d 100 > /dev/null 2>&1"
  echo "$(date -u +%T) $1 up pid $PID dbsize $(redis-cli -p "$PORT" dbsize) $(~/bin/kividb-"$1" --version 2>&1 | head -1)"
}

one() { # build round load
  local b=$1 r=$2 l=$3 t c p d=$OUT/$1/r$2
  mkdir -p "$d"
  case $l in
    c512p1) t=32 c=16 p=1 ;; c64p1) t=8 c=8 p=1 ;; c1p1) t=1 c=1 p=1 ;; c128p16) t=32 c=4 p=16 ;;
    *) echo "bad load $l"; return ;;
  esac
  ssh $SSHO "$CLI" "ulimit -n 65535; memtier_benchmark -s $SRV -p $PORT --hide-histogram --key-prefix=key: -t $t -c $c \
    --pipeline $p --test-time $T --ratio=0:1 --key-pattern=R:R --key-minimum=1 --key-maximum=1000000 -d 100 \
    --distinct-client-seed --json-out-file=/tmp/m.json > /tmp/m.txt 2>&1; cat /tmp/m.json" > "$d/$l.json" &
  local mpid=$!
  sleep "$W0"
  local u0 s0 u1 s1 k0 k1 v0 n0 v1 n1 cpu0 cpu1
  read -r u0 s0 < <(awk '{print $14, $15}' "/proc/$PID/stat")
  read -r v0 n0 < <(ctx "$PID")
  k0=$(cmds); cpu0=$(ssh $SSHO "$CLI" "head -1 /proc/stat")
  sudo prlimit --nofile=65535 perf stat -e raw_syscalls:sys_enter,context-switches,cpu-migrations,task-clock -p "$PID" -o "$d/$l.stat1" -- sleep "$SECS" 2> /dev/null
  k1=$(cmds); cpu1=$(ssh $SSHO "$CLI" "head -1 /proc/stat")
  read -r u1 s1 < <(awk '{print $14, $15}' "/proc/$PID/stat")
  read -r v1 n1 < <(ctx "$PID")
  local busy
  busy=$(echo "$cpu0 $cpu1" | awk '{ t0=0; t1=0; for (i=2;i<=11;i++) { t0+=$i; t1+=$(i+11) }
      id0=$5+$6; id1=$16+$17; printf "%.1f", 100*(1-(id1-id0)/(t1-t0)) }')
  # window 2: which syscalls
  local k2 k3
  k2=$(cmds)
  sudo prlimit --nofile=65535 perf stat -e raw_syscalls:sys_enter,syscalls:sys_enter_io_uring_enter,syscalls:sys_enter_epoll_pwait,syscalls:sys_enter_futex,syscalls:sys_enter_sched_yield,syscalls:sys_enter_clock_nanosleep,syscalls:sys_enter_write,syscalls:sys_enter_read,syscalls:sys_enter_sendto,syscalls:sys_enter_recvfrom -p "$PID" -o "$d/$l.stat2" -- sleep "$SECS" 2> /dev/null
  k3=$(cmds)
  wait $mpid
  local opsm
  opsm=$(python3 -c "import json,sys; print(json.load(open(sys.argv[1]))['ALL STATS']['Totals']['Ops/sec'])" "$d/$l.json" 2> /dev/null || echo 0)
  local sc cs ue fx tot2
  sc=$(awk '/raw_syscalls:sys_enter/ {gsub(",", "", $1); print $1}' "$d/$l.stat1")
  cs=$(awk '/context-switches/ {gsub(",", "", $1); print $1}' "$d/$l.stat1")
  ue=$(awk '/syscalls:sys_enter_io_uring_enter/ {gsub(",", "", $1); print $1}' "$d/$l.stat2")
  fx=$(awk '/syscalls:sys_enter_futex / || /syscalls:sys_enter_futex$/ {gsub(",", "", $1); print $1}' "$d/$l.stat2")
  tot2=$(awk '/raw_syscalls:sys_enter/ {gsub(",", "", $1); print $1}' "$d/$l.stat2")
  awk -v b="$b" -v r="$r" -v l="$l" -v secs="$SECS" -v u0="$u0" -v u1="$u1" -v s0="$s0" -v s1="$s1" -v hz="$HZ" \
    -v k0="$k0" -v k1="$k1" -v k2="$k2" -v k3="$k3" -v opsm="$opsm" -v sc="${sc:-0}" -v cs="${cs:-0}" \
    -v v0="$v0" -v v1="$v1" -v n0="$n0" -v n1="$n1" -v busy="$busy" -v ue="${ue:-0}" -v fx="${fx:-0}" -v tot2="$tot2" 'BEGIN {
      u = (u1 - u0) / hz; s = (s1 - s0) / hz; n = k1 - k0; n2 = k3 - k2; if (n < 1) n = 1; if (n2 < 1) n2 = 1
      printf "%s,%s,%s,%s,%.2f,%.2f,%.0f,%.0f,%.3f,%.4f,%.5f,%.5f,%.5f,%s,%.4f,%.5f,%.4f\n", b, r, l, secs, u, s, n / secs, opsm,
        (u + s) * 1e6 / n, sc / n, cs / n, (v1 - v0) / n, (n1 - n0) / n, busy, ue / n2, fx / n2, (tot2 - ue - fx) / n2 }' >> "$ROWS"
  echo "$(date -u +%T) $b r$r $l $(tail -1 "$ROWS")"
}

for r in $(seq "${R0:-1}" "$ROUNDS"); do
  set -- $BUILDS
  n=$#; k=$(( (r - 1) % n )); order=$BUILDS
  if [ "$k" != 0 ]; then shift "$k"; order="$* $(echo $BUILDS | cut -d' ' -f1-$k)"; fi
  # reverse every other round so each build is both early and late
  [ $((r % 2)) = 0 ] && order=$(echo $order | tr ' ' '\n' | tac | tr '\n' ' ')
  echo "$(date -u +%T) round $r order: $order"
  for b in $order; do
    start "$b"
    for l in $LOADS; do one "$b" "$r" "$l"; done
  done
done
redis-cli -p "$PORT" shutdown nosave > /dev/null 2>&1
echo "$(date -u +%T) ALL-DONE"
