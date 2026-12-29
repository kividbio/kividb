#!/usr/bin/env bash
# Sorted-set memory and throughput, one build against another (see README.md).
#
#   run.sh mem  OUT label=/path/to/kividb ...    memory per shape, a fresh server per shape
#   run.sh tput OUT label=/path/to/kividb ...    ZRANGE/ZSCORE/ZRANK/ZINCRBY/ZADD, ROUNDS rounds
#
# Needs memtier_benchmark and redis-cli on the PATH. The server runs on
# CPUs $SRV_CPUS with --threads 2; memtier runs on $CLI_CPUS.
set -u
MODE=${1:?mode}; OUT=${2:?out dir}; shift 2
PORT=${PORT:-7400}
SRV_CPUS=${SRV_CPUS:-0,1} CLI_CPUS=${CLI_CPUS:-2,3}
ROUNDS=${ROUNDS:-3} SECS=${SECS:-15}
mkdir -p "$OUT"
DIR=$(mktemp -d)

R() { redis-cli -p "$PORT" "$@"; }

up() { # binary
  (cd "$DIR" && setsid -f taskset -c "$SRV_CPUS" "$1" --port "$PORT" --threads 2 \
    --dir "$DIR" --loglevel warning > "$DIR/log" 2>&1 < /dev/null)
  for _ in $(seq 100); do R ping 2> /dev/null | grep -q PONG && break; sleep 0.1; done
  R config set save "" > /dev/null
  R config set appendonly no > /dev/null
}

down() {
  R shutdown nosave > /dev/null 2>&1
  for _ in $(seq 100); do R ping > /dev/null 2>&1 || break; sleep 0.1; done
  sleep 0.5
}

rss_kb() { awk '/VmRSS/ {print $2}' "/proc/$(pgrep -f "port $PORT --threads 2" | head -1)/status"; }
used() { R info memory | tr -d '\r' | awk -F: '$1 == "used_memory" {print $2}'; }

# keys ZADD __key__ with N members of V bytes, random data, keys 1..KEYS
# (key pattern P: each key once, in order). memtier's random data changes
# between placeholders, so the N members differ (ZCARD is checked).
load() { # keys n v [known]
  local keys=$1 n=$2 v=$3 args="" i
  for i in $(seq "$n"); do args="$args $i __data__"; done
  if [ "${4:-}" = known ]; then
    # One member every key shares (memtier's fixed data), for ZSCORE/ZRANK.
    taskset -c "$CLI_CPUS" memtier_benchmark -p "$PORT" --hide-histogram -t 1 -c 1 --pipeline 32 \
      --key-prefix=z: --key-minimum=1 --key-maximum=$((keys + 1)) -n allkeys \
      -d "$v" --command="ZADD __key__ 0 __data__" --command-key-pattern=P > /dev/null 2>&1
  fi
  taskset -c "$CLI_CPUS" memtier_benchmark -p "$PORT" --hide-histogram -t 1 -c 1 --pipeline 32 \
    --key-prefix=z: --key-minimum=1 --key-maximum=$((keys + 1)) -n allkeys \
    -d "$v" -R --command="ZADD __key__$args" --command-key-pattern=P > /dev/null 2>&1
}

case $MODE in
mem)
  # shape = keys:members:bytes
  SHAPES=${SHAPES:-"100000:10:100 100000:10:2048 100000:10:16 100000:10:64 10000:100:100 1000:1000:16 100000:1:100 100000:32:100 50000:33:100"}
  echo "build,shape,keys,members,bytes,rss_empty_kb,rss_kb,used_empty,used,zcard_min,zcard_max,encoding,memory_usage_key" > "$OUT/memory.csv"
  for shape in $SHAPES; do
    IFS=: read -r keys n v <<< "$shape"
    for b in "$@"; do
      label=${b%%=*} bin=${b#*=}
      up "$bin"
      sleep 1
      r0=$(rss_kb) u0=$(used)
      load "$keys" "$n" "$v"
      sleep 3
      r1=$(rss_kb) u1=$(used)
      zmin=999999 zmax=0
      for k in 1 2 $((keys / 2)) $((keys - 1)) "$keys"; do
        c=$(R zcard "z:$k"); [ "$c" -lt "$zmin" ] && zmin=$c; [ "$c" -gt "$zmax" ] && zmax=$c
      done
      enc=$(R object encoding "z:$((keys / 2))") mu=$(R memory usage "z:$((keys / 2))")
      echo "$label,${n}x${v}B,$keys,$n,$v,$r0,$r1,$u0,$u1,$zmin,$zmax,$enc,$mu" | tee -a "$OUT/memory.csv"
      down
    done
  done ;;
tput)
  echo "round,build,bytes,command,pipeline,ops_s,p50_ms,p99_ms" > "$OUT/throughput.csv"
  bench() { # label bytes name pipeline args...
    local label=$1 v=$2 name=$3 p=$4; shift 4
    local conns=25 extra=(--test-time="$SECS")
    [ "$p" -gt 1 ] && conns=8
    if [ "$name" = zadd ]; then
      # A fixed count: each new member grows the sets, so every build adds as many.
      extra=(-n $((1000000 / (2 * conns))))
    fi
    taskset -c "$CLI_CPUS" memtier_benchmark -p "$PORT" --hide-histogram -t 2 -c "$conns" --pipeline "$p" \
      --key-prefix=z: --key-minimum=1 --key-maximum=100000 --distinct-client-seed \
      "${extra[@]}" -d "$v" "$@" --command-key-pattern=R > "$DIR/mt.txt" 2>&1
    awk -v r="$round" -v b="$label" -v v="$v" -v c="$name" -v p="$p" \
      '$1 == "Totals" {print r "," b "," v "," c "," p "," $2 "," $6 "," $7}' "$DIR/mt.txt" | tee -a "$OUT/throughput.csv"
  }
  for round in $(seq "$ROUNDS"); do
    for b in "$@"; do
      label=${b%%=*} bin=${b#*=}
      for v in ${TPUT_SIZES:-100 2048}; do
        up "$bin"
        load 100000 9 "$v" known
        for p in 1 16; do
          bench "$label" "$v" zrange "$p" --command="ZRANGE __key__ 0 9 WITHSCORES"
          bench "$label" "$v" zscore "$p" --command="ZSCORE __key__ __data__"
          bench "$label" "$v" zrank "$p" --command="ZRANK __key__ __data__"
          bench "$label" "$v" zincrby "$p" --command="ZINCRBY __key__ 1 __data__"
        done
        for p in 1 16; do
          bench "$label" "$v" zadd "$p" -R --command="ZADD __key__ 1 __data__"
        done
        down
      done
    done
  done ;;
*) echo "mode: mem or tput" >&2; exit 2 ;;
esac
