# dh071b.sh <step>: the second half of check 3 and check 8, after dh071.sh set up dh3, dh3b, dh3s (0.7.1-made, hold active).
ARGS=("$@"); set --
source "$(dirname "$0")/dh071.sh"
source "$(dirname "$0")/dirhold.sh"
EV="$D/evidence/dh071"; mkdir -p "$EV"
# disturbances of the held, 0.7.1-made replicated clusters: the pod comes back where its files are, with its keys
dist() {
  for c in dh3 dh3b; do p=$c-0; for how in delete kill evict; do disturb $how $p $c
    if [ $c = dh3 ]; then ok 3 "$c $how: dir" /data/sub "$(dirof $p)"; else ok 3 "$c $how: CONFIG denied, dir not readable" NOPERM "$(R $(PODH $p) config get dir | head -c 6)"; fi
    ok 3 "$c $how: keys" 5000 "$(dbs $p)"; ok 3 "$c $how: sampled values wrong" 0 "$(sample $p)"; ok 3 "$c $how: hold still" False/WouldLoseData "$(hold $c | cut -d/ -f1-2)"; done; done; }
# failtime <cluster> <shard> [stopagents]: (agents of every pod stopped first when asked) SIGSTOP the shard's master engine; seconds until its replica holds the master role
failtime() { local c=$1 s=$2 ag=$3; local m=$(k get pods -l app.kubernetes.io/instance=$c -o name | sed 's|pod/||' | grep "^$c-$s-" | while read x; do [ "$(R $x.$c-$s-headless.e2e.svc role | head -1 | tr -d '')" = master ] && echo $x; done | head -1)
  local rep=$c-$s-$(( 1 - ${m##*-} )); local os=$(( (s+1) % 3 )); local o=$c-$os-0; local r0=$(restarts $m)
  if [ -n "$ag" ]; then for p in $(k get pods -l app.kubernetes.io/instance=$c -o name | sed 's|pod/||'); do agentsig $p STOP; done | tee -a "$EV/failtime.txt"; sleep 10; fi
  local t0=$(date +%s.%N); mark "$c shard $s: SIGSTOP master $m (replica $rep) agents-stopped=${ag:-no}"; hsig $m STOP >/dev/null
  local t1=""; for i in $(seq 1 300); do if k exec cli -- redis-cli -h $o.$c-$os-headless.e2e.svc -p 6380 cluster nodes | grep -F "$rep.$c-$s-headless" | grep -q " master "; then t1=$(date +%s.%N); break; fi; sleep 0.2; done
  if [ -n "$ag" ]; then for p in $(k get pods -l app.kubernetes.io/instance=$c -o name | sed 's|pod/||'); do agentsig $p CONT; done | tee -a "$EV/failtime.txt"; fi
  echo "FAILTIME $c shard $s master $m stopped (agents stopped: ${ag:-no}), $rep took the master role after $(python3 -c "print(round($t1-$t0,1))" 2>/dev/null || echo '?') s" | tee -a "$EV/failtime.txt"
  for i in $(seq 1 120); do [ "$(restarts $m)" != "$r0" ] && break; sleep 2; done; waitready $m 300; runningwait $c; sleep 15; }
check8() { local c=${1:-dh8}
  mark "dh CHECK8 start"; echo "hold: $(hold $c | cut -d/ -f1-2)" | tee -a "$EV/failtime.txt"
  failtime $c 0                      # held, agents answering
  failtime $c 1 stopagents           # held, every agent stopped: the engines cannot be asked
  mark "dh CHECK8 done"; }
"${ARGS[@]}"
