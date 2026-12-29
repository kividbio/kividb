#!/usr/bin/env bash
# Azure D32s_v5 session: every engine given every core (32), rounds in round-robin order (reversed on round 2).
#   run-session.sh <server-public> <server-private> <client-public> <out-dir> [rounds=3]
# Variants (label = engine start):
#   kividb130   1.3.0, --threads 32            kividb130d  1.3.0, no --threads (its own default)
#   kividb122   1.2.2, --threads 32            kividb122d  1.2.2, no --threads (its own default)
#   dragonfly   --proactor_threads 32          redis       --io-threads 32        valkey  --io-threads 32
#   rediscluster 32 single-threaded primaries  garnet      its own thread pool
set -uo pipefail
SERVER_PUB=$1 SERVER_PRIV=$2 CLIENT_PUB=$3 OUT=$4 ROUNDS=${5:-3}
mkdir -p "$OUT"
SSH=(ssh -i "$HOME/.ssh/id_ed25519" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=15 -o ServerAliveInterval=15 -o LogLevel=ERROR)
srv() { "${SSH[@]}" "azureuser@$SERVER_PUB" "$@"; }
cli() { "${SSH[@]}" "azureuser@$CLIENT_PUB" "$@"; }
log() { echo "[$(date -u +%T)] $*"; }
retry() { for _ in 1 2 3 4 5 6; do "$@" && return 0; sleep 10; done; return 1; }
cli "mkdir -p ~/results"

# label|engine|server env|server port|matrix mode
VARIANTS=(
 "kividb122|kividb|BIN=\$HOME/bin122 THREADS=32|6379|"
 "kividb130|kividb|BIN=\$HOME/bin130 THREADS=32|6379|"
 "kividb130d|kividb|BIN=\$HOME/bin130 DEFAULT_THREADS=1|6379|"
 "kividb122d|kividb|BIN=\$HOME/bin122 DEFAULT_THREADS=1|6379|"
 "dragonfly|dragonfly|BIN=\$HOME/bin THREADS=32|6379|"
 "redis|redis|IO_THREADS=32|6379|"
 "rediscluster|redis-cluster|SHARDS=32|7000|cluster"
 "valkey|valkey|BIN=\$HOME/bin IO_THREADS=32|6379|"
 "garnet|garnet||6379|"
)

run_one() { # variant-spec round
  IFS='|' read -r label engine env port mode <<< "$1"
  local round=$2 r=$label-r$round
  log "start $r"
  retry srv "$env CORES=32 PORT=$port ~/kivi-benchmark/scripts/start-server.sh $engine 2>&1 | tail -n 8"
  retry srv "nohup timeout 900 vmstat 5 > ~/srv-$r.vmstat 2>&1 < /dev/null &"
  retry cli "rm -f ~/$r.done; nohup bash -c 'timeout 900 vmstat 5 > ~/results/$r.vmstat 2>&1 & OUT=~/results/$r DURATION=30 SIZES=100 PIPELINES=\"1 16\" RATIOS=\"1:0 0:1\" ~/kivi-benchmark/scripts/run-matrix.sh $r $SERVER_PRIV $port $mode > ~/results-$r.log 2>&1; touch ~/$r.done; pkill -x vmstat' > /dev/null 2>&1 < /dev/null &"
  sleep 60
  local n=0
  until cli "test -f ~/$r.done" 2>/dev/null; do n=$((n+1)); [ $n -gt 120 ] && { log "$r TIMEOUT"; break; }; sleep 15; done
  srv "pkill -x vmstat" 2>/dev/null
  retry cli "grep -a -E '^(== d|Totals)' ~/results-$r.log | tr -s ' ' | cut -d' ' -f1-3 | paste -d' ' - -"
}

for round in $(seq 1 "$ROUNDS"); do
  order=("${VARIANTS[@]}")
  if [ $((round % 2)) = 0 ]; then
    order=(); for ((i=${#VARIANTS[@]}-1; i>=0; i--)); do order+=("${VARIANTS[$i]}"); done
  fi
  for v in "${order[@]}"; do run_one "$v" "$round"; done
done
retry srv "~/kivi-benchmark/scripts/stop-server.sh; cat ~/logs/launch.log" > "$OUT/launch.log"
retry srv "mkdir -p ~/srvvm; mv ~/srv-*.vmstat ~/srvvm/; tar -czf - -C ~ srvvm" > "$OUT/server-vmstat.tgz"
retry cli "tar -czf - -C ~ results" > "$OUT/client-results.tgz"
log "done"
