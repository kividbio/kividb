#!/usr/bin/env bash
# On the server: memory of the running engine, its own process plus its
# children (a forked snapshot child included), in kB.
#   rss.sh            -> "rss_kb=<main RSS> pss_kb=<PSS of main + children> procs=<n>"
#   rss.sh sample <out.csv> <stopfile>   -> 5 samples a second until <stopfile> exists
set -uo pipefail
main_pid() {
  for n in kividb GarnetServer dragonfly valkey-server redis-server; do
    p=$(pgrep -o -x "$n") && { echo "$p"; return; }
  done
}
measure() {
  local m pids rss pss
  m=$(main_pid) || true
  [ -z "$m" ] && { echo "rss_kb= pss_kb= procs=0"; return; }
  pids="$m $(pgrep -P "$m" | tr '\n' ' ')"
  rss=$(awk '/^VmRSS/ {print $2}' /proc/"$m"/status 2>/dev/null)
  pss=0; n=0
  for p in $pids; do
    v=$(awk '/^Pss:/ {print $2}' /proc/"$p"/smaps_rollup 2>/dev/null) && [ -n "$v" ] && { pss=$((pss + v)); n=$((n + 1)); }
  done
  echo "rss_kb=$rss pss_kb=$pss procs=$n"
}
if [ "${1:-}" = sample ]; then
  out=$2 stop=$3
  echo "t,rss_kb,pss_kb,procs" > "$out"
  while [ ! -e "$stop" ]; do
    line=$(measure)
    echo "$(date +%s.%N | cut -c1-14),$(echo "$line" | sed 's/[a-z_]*=//g; s/ /,/g')" >> "$out"
    sleep 0.2
  done
else
  measure
fi
