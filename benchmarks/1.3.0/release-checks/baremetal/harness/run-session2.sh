#!/usr/bin/env bash
# Session 2: 8 rounds, order alternating each round, two variants (1.2.2 and 1.3.0, both --threads 32).
# Per round and variant: server env snapshot before/after, and a 1 s sampler of total_commands_processed.
#   run-session2.sh <ssh-key> <server-private> <client-private> <out-dir>
set -uo pipefail
KEY=$1 SERVER_PRIV=$2 CLIENT_PRIV=$3 OUT=$4
mkdir -p "$OUT"
SSH=(ssh -i "$KEY" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=15 -o ServerAliveInterval=15 -o LogLevel=ERROR)
srv() { "${SSH[@]}" "ubuntu@$SERVER_PRIV" "$@"; }
cli() { "${SSH[@]}" "ubuntu@$CLIENT_PRIV" "$@"; }
log() { echo "[$(date -u +%T)] $*"; }
retry() { for _ in 1 2 3 4 5 6; do "$@" && return 0; sleep 10; done; return 1; }
cli "mkdir -p ~/results"

run_one() { # label bin round
  local label=$1 bin=$2 round=$3
  local r=$label-r$round
  log "start $r (BIN=$bin)"
  retry srv "CORES=32 PORT=6379 BIN=$bin ~/kivi-benchmark/scripts/start-server.sh kividb 2>&1 | tail -8"
  retry srv "~/envsnap.sh before $r > ~/env-$r-before.txt 2>&1"
  retry srv "nohup timeout 900 vmstat 5 > ~/srv-$r.vmstat 2>&1 < /dev/null &"
  retry cli "rm -f ~/$r.done; nohup bash -c 'timeout 900 vmstat 5 > ~/results/$r.vmstat 2>&1 & ~/sampler.sh $SERVER_PRIV ~/$r.done > ~/results/$r.cmds 2>&1 & OUT=~/results/$r DURATION=30 SIZES=100 PIPELINES=\"1 16\" RATIOS=\"1:0 0:1\" ~/kivi-benchmark/scripts/run-matrix.sh $r $SERVER_PRIV 6379 > ~/results-$r.log 2>&1; touch ~/$r.done; sleep 2; pkill -x vmstat' > /dev/null 2>&1 < /dev/null &"
  sleep 60
  local n=0
  until cli "test -f ~/$r.done" 2>/dev/null; do n=$((n+1)); [ $n -gt 120 ] && { log "$r TIMEOUT"; break; }; sleep 15; done
  sleep 4
  retry srv "~/envsnap.sh after $r > ~/env-$r-after.txt 2>&1"
  srv "pkill -x vmstat" 2>/dev/null
  retry cli "grep -a -E '^(== d|Totals)' ~/results-$r.log | tr -s ' ' | cut -d' ' -f1-3 | paste -d' ' - -"
}
B122='$HOME/bin122'; B130='$HOME/bin130'
for round in 1 2 3 4 5 6 7 8; do
  if [ $((round % 2)) = 1 ]; then
    run_one kividb122 "$B122" $round
    run_one kividb130 "$B130" $round
  else
    run_one kividb130 "$B130" $round
    run_one kividb122 "$B122" $round
  fi
done
retry srv "~/kivi-benchmark/scripts/stop-server.sh; cat ~/logs/launch.log" > "$OUT/launch.log"
retry srv "mkdir -p ~/srvvm; mv ~/srv-*.vmstat ~/env-*.txt ~/srvvm/; tar -czf - -C ~ srvvm" > "$OUT/server-vmstat.tgz"
retry cli "tar -czf - -C ~ results" > "$OUT/client-results.tgz"
log "done"
