#!/usr/bin/env bash
# The session driver. Runs on the load generator under nohup, reaching the
# server over the private network, so nothing depends on the laptop.
#
#   session.sh <phase> [args]       phases: tune core latency lua memory compat vector vset
#
# Environment: SRV (server private address), KEY (ssh key to the server),
# ROUNDS (core: 3), DURATION (20 s a scenario).
set -uo pipefail
SRV=${SRV:?server private address}
KEY=${KEY:-$HOME/.ssh/bench}
H=$HOME/h                      # this harness, on both machines
R=$HOME/results
DURATION=${DURATION:-20}
SSH=(ssh -i "$KEY" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=15 -o ServerAliveInterval=15 -o LogLevel=ERROR)
srv() { "${SSH[@]}" "ubuntu@$SRV" "$@"; }
log() { echo "[$(date -u +%FT%TZ)] $*" | tee -a "$R/session.log"; }
retry() { for _ in 1 2 3 4 5; do "$@" && return 0; sleep 5; done; return 1; }
mkdir -p "$R"
export RSS_CMD="${SSH[*]} ubuntu@$SRV ~/h/rss.sh"

# label -> "engine|environment" (every engine on cores 0-31 of the server)
spec() {
  case $1 in
    kividb32)    echo "kividb|THREADS=32" ;;
    kividbdef)   echo "kividb|DEFAULT_THREADS=1" ;;
    kividb32aff) echo "kividb|THREADS=32 EXTRA_ARGS='--worker-cpu-affinity auto'" ;;
    kividb31)    echo "kividb|THREADS=31" ;;
    kividbtokio) echo "kividb|THREADS=32 EXTRA_ARGS='--io-model tokio'" ;;
    kividbfull)  echo "kividb-full|THREADS=32" ;;
    garnet)      echo "garnet|" ;;
    garnetlua)   echo "garnet|EXTRA_ARGS='--lua'" ;;
    garnetvec)   echo "garnet|EXTRA_ARGS='--enable-vector-set-preview'" ;;
    garnetall)   echo "garnet|EXTRA_ARGS='--lua --enable-vector-set-preview'" ;;
    dragonfly)   echo "dragonfly|THREADS=32" ;;
    redis)       echo "redis|IO_THREADS=${REDIS_IO:-8}" ;;
    redis4)      echo "redis|IO_THREADS=4" ;;
    redis16)     echo "redis|IO_THREADS=16" ;;
    valkey)      echo "valkey|IO_THREADS=${VALKEY_IO:-8}" ;;
    valkey4)     echo "valkey|IO_THREADS=4" ;;
    valkey16)    echo "valkey|IO_THREADS=16" ;;
    valkeybundle) echo "valkey-bundle|IO_THREADS=${VALKEY_IO:-8}" ;;
    rcluster)    echo "redis-cluster|SHARDS=32" ;;
    *) echo "unknown label $1" >&2; return 1 ;;
  esac
}
port_of() { [ "$1" = rcluster ] && echo 7000 || echo 6379; }
start() { # label [more environment]
  local s engine env
  s=$(spec "$1") || return 1
  engine=${s%%|*}; env=${s#*|}
  log "start $1: CORES=32 $env ${2:-} $engine"
  retry srv "CORES=32 $env ${2:-} $H/start-server.sh $engine 2>&1 | tail -6" | tee -a "$R/session.log"
}
stop() { srv "$H/stop-server.sh" >> "$R/session.log" 2>&1; }

# ── tune: the configurations each engine could run in, short, GET and SET at
# pipeline 16 with 300 and 600 connections, and without pipelining ──────────
phase_tune() {
  for l in ${TUNE:-kividb32 kividb32aff kividb31 kividbtokio kividbdef garnet dragonfly redis4 redis redis16 valkey4 valkey valkey16}; do
    for cp in 5 10; do
      start "$l" || continue
      OUT=$R/tune/$l-c$cp CLIENTS_P=$cp DURATION=15 SIZES=100 PIPELINES="16" RATIOS="1:0 0:1" \
        $H/run-matrix.sh "$l-c$cp" "$SRV" 6379 > "$R/tune-$l-c$cp.log" 2>&1
      grep -a -E "^(== d|Totals)" "$R/tune-$l-c$cp.log" | paste -d' ' - - | tr -s ' ' | cut -d' ' -f2,4,5 | tee -a "$R/session.log"
    done
    start "$l" || continue
    OUT=$R/tune/$l-p1 DURATION=15 SIZES=100 PIPELINES="1" RATIOS="1:0 0:1" \
      $H/run-matrix.sh "$l-p1" "$SRV" 6379 > "$R/tune-$l-p1.log" 2>&1
    grep -a -E "^(== d|Totals)" "$R/tune-$l-p1.log" | paste -d' ' - - | tr -s ' ' | cut -d' ' -f2,4,5 | tee -a "$R/session.log"
  done
  stop; log "tune done"
}

# ── core: every engine, ROUNDS rounds, order reversed on even rounds ──────────
core_one() { # label round
  local l=$1 r=$2 port d=$R/core/r$2/$1 mode=""
  port=$(port_of "$l"); [ "$l" = rcluster ] && mode=cluster
  mkdir -p "$d"
  srv "nohup timeout 1200 vmstat 5 > ~/vm-core-r$r-$l.txt 2>&1 < /dev/null &"
  start "$l" || return
  OUT=$d/d100 DURATION=$DURATION SIZES=100 PIPELINES="1 16 64" RATIOS="1:0 0:1" \
    $H/run-matrix.sh "$l" "$SRV" "$port" $mode > "$d/d100.log" 2>&1
  start "$l" || return
  OUT=$d/d1k DURATION=$DURATION SIZES=1024 PIPELINES="1 16" RATIOS="1:0 0:1" \
    $H/run-matrix.sh "$l" "$SRV" "$port" $mode > "$d/d1k.log" 2>&1
  if [ "$l" != rcluster ]; then
    start "$l" || return
    OUT=$d/mk DURATION=$DURATION $H/run-multikey.sh "$l" "$SRV" "$port" > "$d/mk.log" 2>&1
  fi
  srv "pkill -x vmstat" 2>/dev/null
  grep -a -h -E "^(== |Totals)" "$d"/*.log | grep -v load | paste -d' ' - - | tr -s ' ' | cut -d' ' -f2,4,5 | sed "s/^/$l r$r /" | tee -a "$R/session.log"
}
phase_core() {
  local order=(${CORE:-kividb32 garnet dragonfly valkey redis rcluster kividbdef})
  for r in $(seq "${FROM:-1}" "${ROUNDS:-3}"); do
    if [ $((r % 2)) = 1 ]; then list=("${order[@]}"); else list=(); for ((i=${#order[@]}-1; i>=0; i--)); do list+=("${order[i]}"); done; fi
    for l in "${list[@]}"; do core_one "$l" "$r"; done
  done
  stop; log "core done"
}

# ── latency at the same offered load for every engine (memtier rate limit) ───
phase_latency() {
  local rounds=${LROUNDS:-2} order=(${LAT:-kividb32 garnet dragonfly valkey redis})
  for r in $(seq 1 "$rounds"); do
    if [ $((r % 2)) = 1 ]; then list=("${order[@]}"); else list=(); for ((i=${#order[@]}-1; i>=0; i--)); do list+=("${order[i]}"); done; fi
    for l in "${list[@]}"; do
      local d=$R/latency/r$r/$l; mkdir -p "$d"
      start "$l" || continue
      redis-cli -h "$SRV" flushall > /dev/null
      memtier_benchmark -s "$SRV" -p 6379 --hide-histogram --key-minimum=1 --key-maximum=10000000 \
        --ratio 1:0 --key-pattern P:P -n allkeys -t 60 -c 5 --pipeline 16 -d 100 > "$d/load.txt" 2>&1
      # total ops/s : pipeline : connections a thread
      for case in "2000000:16:5" "5000000:16:5" "500000:1:20" "1000000:1:20"; do
        IFS=: read -r rate pipe cpt <<< "$case"
        local per=$((rate / (60 * cpt)))
        for ratio in 1:0 0:1; do
          local name="rate${rate}_p${pipe}_r${ratio/:/-}"
          memtier_benchmark -s "$SRV" -p 6379 --distinct-client-seed --hide-histogram --key-minimum=1 --key-maximum=10000000 \
            --ratio "$ratio" --key-pattern R:R --test-time="$DURATION" -t 60 -c "$cpt" --pipeline "$pipe" -d 100 \
            --rate-limiting="$per" --print-percentiles 50,90,99,99.9,99.99,100 \
            --json-out-file "$d/$name.json" > "$d/$name.txt" 2>&1
          echo "$l r$r $name $(grep -a '^Totals' "$d/$name.txt" | tail -1 | tr -s ' ')" | tee -a "$R/session.log"
        done
      done
    done
  done
  stop; log "latency done"
}

# ── Lua: EVALSHA of a one-key rate limiter, 64 and 512 connections ────────────
LUA_SCRIPT="local c = redis.call('INCR', KEYS[1]) if c == 1 then redis.call('PEXPIRE', KEYS[1], 60000) end return c"
phase_lua() {
  local rounds=${LUAROUNDS:-2} order=(${LUA:-kividbfull garnetlua dragonfly valkey redis})
  for r in $(seq 1 "$rounds"); do
    if [ $((r % 2)) = 1 ]; then list=("${order[@]}"); else list=(); for ((i=${#order[@]}-1; i>=0; i--)); do list+=("${order[i]}"); done; fi
    for l in "${list[@]}"; do
      local d=$R/lua/r$r/$l; mkdir -p "$d"
      start "$l" || continue
      local sha; sha=$(redis-cli -h "$SRV" script load "$LUA_SCRIPT" | tr -d '\r')
      echo "sha=$sha" > "$d/sha.txt"
      for case in "16:4" "32:16"; do
        IFS=: read -r t c <<< "$case"
        local n=$((t * c)) name="evalsha_c$((t * c))"
        memtier_benchmark -s "$SRV" -p 6379 --distinct-client-seed --hide-histogram --key-minimum=1 --key-maximum=100000 \
          "--command=EVALSHA $sha 1 __key__" --command-key-pattern=R --test-time="$DURATION" -t "$t" -c "$c" --pipeline 1 \
          --json-out-file "$d/$name.json" > "$d/$name.txt" 2>&1
        echo "$l r$r $name $(grep -a '^Totals' "$d/$name.txt" | tail -1 | tr -s ' ') errors=$(grep -a -c -i 'error' "$d/$name.txt")" | tee -a "$R/session.log"
      done
    done
  done
  stop; log "lua done"
}

# ── memory: snapshot of 10M x 1 KB under 100k SET/s ───────────────────────────
mem_extra() {
  case $1 in
    garnet) echo "EXTRA_ARGS='--checkpointdir /home/ubuntu/run/ckpt'" ;;
    dragonfly) echo "EXTRA_ARGS='--dbfilename=dump --dir=/home/ubuntu/run'" ;;
    redis|valkey) echo "EXTRA_ARGS='--dir /home/ubuntu/run --dbfilename dump.rdb'" ;;
    *) echo "" ;;
  esac
}
phase_memory() {
  local rounds=${MROUNDS:-2} order=(${MEM:-kividb32 garnet dragonfly valkey redis})
  for r in $(seq 1 "$rounds"); do
    if [ $((r % 2)) = 1 ]; then list=("${order[@]}"); else list=(); for ((i=${#order[@]}-1; i>=0; i--)); do list+=("${order[i]}"); done; fi
    for l in "${list[@]}"; do
      local d=$R/memory/r$r/$l; mkdir -p "$d"
      start "$l" "$(mem_extra "$l")" || continue
      srv "$H/rss.sh" > "$d/rss-empty.txt"
      memtier_benchmark -s "$SRV" -p 6379 --hide-histogram --key-minimum=1 --key-maximum=10000000 \
        --ratio 1:0 --key-pattern P:P -n allkeys -t 60 -c 5 --pipeline 16 -d 1024 > "$d/load.txt" 2>&1
      sleep 10
      srv "$H/rss.sh" > "$d/rss-loaded.txt"
      redis-cli -h "$SRV" dbsize > "$d/dbsize.txt"
      srv "rm -f ~/memstop; nohup $H/rss.sh sample ~/mem-$l-r$r.csv ~/memstop > /dev/null 2>&1 < /dev/null &"
      # 100k SET/s: 50 connections x 2,000 a second, random keys over the 10M
      memtier_benchmark -s "$SRV" -p 6379 --distinct-client-seed --hide-histogram --key-minimum=1 --key-maximum=10000000 \
        --ratio 1:0 --key-pattern R:R --test-time=150 -t 10 -c 5 --pipeline 1 -d 1024 --rate-limiting=2000 \
        --print-percentiles 50,99,99.9,99.99,100 --json-out-file "$d/writes.json" > "$d/writes.txt" 2>&1 &
      local mt=$!
      sleep 20
      local before; before=$(redis-cli -h "$SRV" lastsave | tr -d '\r')
      local t0; t0=$(date +%s.%N)
      echo "bgsave_start=$t0 lastsave_before=$before" > "$d/bgsave.txt"
      redis-cli -h "$SRV" bgsave >> "$d/bgsave.txt" 2>&1
      local done_at=""
      for _ in $(seq 1 1200); do
        sleep 0.25
        local now; now=$(redis-cli -h "$SRV" lastsave 2>/dev/null | tr -d '\r')
        local prog; prog=$(redis-cli -h "$SRV" info persistence 2>/dev/null | tr -d '\r' | grep -a -E '^(rdb_bgsave_in_progress|saving):' | cut -d: -f2 | head -1)
        if [ -n "$now" ] && [ "$now" != "$before" ] && [ "${prog:-0}" = 0 ]; then done_at=$(date +%s.%N); break; fi
      done
      echo "bgsave_end=$done_at lastsave_after=$(redis-cli -h "$SRV" lastsave | tr -d '\r')" >> "$d/bgsave.txt"
      redis-cli -h "$SRV" info persistence > "$d/info-persistence.txt" 2>&1
      wait $mt
      srv "touch ~/memstop"; sleep 1
      srv "cat ~/mem-$l-r$r.csv" > "$d/mem.csv"
      srv "ls -la /home/ubuntu/run /home/ubuntu/run/ckpt 2>/dev/null | head -30; du -sh /home/ubuntu/run" > "$d/files.txt" 2>&1
      echo "$l r$r loaded=$(cat "$d/rss-loaded.txt") $(tr '\n' ' ' < "$d/bgsave.txt") writes: $(grep -a '^Totals' "$d/writes.txt" | tail -1 | tr -s ' ')" | tee -a "$R/session.log"
    done
  done
  stop; log "memory done"
}

# ── compatibility probe ────────────────────────────────────────────────────────
phase_compat() {
  mkdir -p "$R/compat"
  for l in ${COMPAT:-kividb32 kividbfull garnet garnetall dragonfly redis valkey valkeybundle}; do
    local extra=""
    [ "$l" = redis ] && extra="EXTRA_ARGS='$(srv cat $H/redis-loadmodules.txt)'"
    start "$l" "$extra" || continue
    ~/venv/bin/python "$H/compat.py" --host "$SRV" --port 6379 --label "$l" --out "$R/compat/$l.json" | tee -a "$R/session.log"
  done
  stop; log "compat done"
}

"phase_$1" "${@:2}"
