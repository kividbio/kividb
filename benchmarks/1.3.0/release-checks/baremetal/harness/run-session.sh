#!/usr/bin/env bash
# 1.3.0 bare-metal headline run: three server variants, 4 rounds, order reversed on rounds 2 and 3.
#   kividb122  = 1.2.2 release, --threads 32 (taskset 0-31)
#   kividb130  = 1.3.0 release, --threads 32 (taskset 0-31)   <- headline, equal worker counts
#   kividb130d = 1.3.0 release, no --threads (taskset 0-31)   <- the build's own default
#
#   run-session.sh <ssh-key> <server-public> <server-private> <client-public> <out-dir>
set -uo pipefail
KEY=$1 SERVER_PUB=$2 SERVER_PRIV=$3 CLIENT_PUB=$4 OUT=$5
mkdir -p "$OUT"
SSH=(ssh -i "$KEY" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=15 -o ServerAliveInterval=15 -o LogLevel=ERROR)
srv() { "${SSH[@]}" "ubuntu@$SERVER_PUB" "$@"; }
cli() { "${SSH[@]}" "ubuntu@$CLIENT_PUB" "$@"; }
log() { echo "[$(date -u +%T)] $*"; }
retry() { for _ in 1 2 3 4 5 6; do "$@" && return 0; sleep 10; done; return 1; }
cli "mkdir -p ~/results"

run_variant() { # label bin extra-env rounds...
  local label=$1 bin=$2 extra=$3
  shift 3
  log "start $label (BIN=$bin $extra)"
  retry srv "$extra CORES=32 PORT=6379 BIN=$bin ~/kivi-benchmark/scripts/start-server.sh kividb 2>&1 | tail -8"
  for round in "$@"; do
    local r=$label-r$round
    log "$r"
    retry srv "nohup timeout 900 vmstat 5 > ~/srv-$r.vmstat 2>&1 < /dev/null &"
    retry cli "rm -f ~/$r.done; nohup bash -c 'timeout 900 vmstat 5 > ~/results/$r.vmstat 2>&1 & OUT=~/results/$r DURATION=30 SIZES=100 PIPELINES=\"1 16\" RATIOS=\"1:0 0:1\" ~/kivi-benchmark/scripts/run-matrix.sh $r $SERVER_PRIV 6379 > ~/results-$r.log 2>&1; touch ~/$r.done; pkill -x vmstat' > /dev/null 2>&1 < /dev/null &"
    sleep 60
    local n=0
    until cli "test -f ~/$r.done" 2>/dev/null; do n=$((n+1)); [ $n -gt 120 ] && { log "$r TIMEOUT"; break; }; sleep 15; done
    srv "pkill -x vmstat" 2>/dev/null
    retry cli "grep -a -E '^(== d|Totals)' ~/results-$r.log | tr -s ' ' | cut -d' ' -f1-3 | paste -d' ' - -"
  done
}
B122='$HOME/bin122'; B130='$HOME/bin130'
run_variant kividb122  "$B122" "" 1
run_variant kividb130  "$B130" "" 1
run_variant kividb130d "$B130" "DEFAULT_THREADS=1" 1
run_variant kividb130d "$B130" "DEFAULT_THREADS=1" 2 3
run_variant kividb130  "$B130" "" 2 3
run_variant kividb122  "$B122" "" 2 3
run_variant kividb122  "$B122" "" 4
run_variant kividb130  "$B130" "" 4
run_variant kividb130d "$B130" "DEFAULT_THREADS=1" 4
retry srv "~/kivi-benchmark/scripts/stop-server.sh; cat ~/logs/launch.log" > "$OUT/launch.log"
retry srv "mkdir -p ~/srvvm; mv ~/srv-*.vmstat ~/srvvm/; tar -czf - -C ~ srvvm" > "$OUT/server-vmstat.tgz"
retry cli "tar -czf - -C ~ results" > "$OUT/client-results.tgz"
log "done"
