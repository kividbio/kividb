# dirhold.sh <check>: real-cluster checks of the operator's data-dir hold (KividbConfig `dir` change), run in the runner pod.
# Small clusters dh1..dh5 in namespace e2e, no password, 1 Gi volumes. Every check prints lines "CHK <id> <what> -> <value> PASS|FAIL".
# Disturbances: evict (Eviction API on the pod), delete (kubectl delete pod), dbops (KividbDbOps restart), kill (SIGKILL of the
# engine by its host PID, container restarts in place).
source "$(dirname "$0")/env.sh"
EV="$D/evidence/dirhold"; mkdir -p "$EV"
R() { local h=$1; shift; k exec cli -- redis-cli -h $h -p 6380 "$@"; }
PODH() { echo $1.${1%-*}-headless.e2e.svc; }            # pod name -> headless FQDN (replicated: dh1-0 -> dh1-0.dh1-headless)
ok() { local id=$1 what=$2 want=$3 got=$4; if [ "$want" = "$got" ]; then echo "CHK $id $what -> $got PASS"; else echo "CHK $id $what -> got '$got' want '$want' FAIL"; fi | tee -a "$EV/chk.log"; }
cfg() { # cfg <name> <dir or ->
  local d=""; [ "$2" != "-" ] && d="    dir: $2"
  printf 'apiVersion: kividb.io/v1alpha1\nkind: KividbConfig\nmetadata: {name: %s-cfg, namespace: e2e}\nspec:\n  directives:\n    maxmemory-policy: allkeys-lru\n%s\n' $1 "$d" | k apply -f - >/dev/null; }
cluster() { # cluster <name> <replicas> <shards or 0> <withconfig 0|1>
  { printf 'apiVersion: kividb.io/v1alpha1\nkind: KividbCluster\nmetadata: {name: %s, namespace: e2e}\nspec:\n  replicas: %s\n  image: %s\n  storage: {size: 1Gi}\n' $1 $2 ${IMG:-$ENG}
    [ "$3" != 0 ] && printf '  shards: %s\n' $3; [ "$4" = 1 ] && printf '  configRef: {name: %s-cfg}\n' $1; } | k apply -f - >/dev/null; }
runningwait() { for i in $(seq 1 120); do [ "$(k get kividbcluster $1 -o jsonpath='{.status.phase}' 2>/dev/null)" = Running ] && [ "$(k get pods -l app.kubernetes.io/instance=$1 --no-headers 2>/dev/null | grep -vc ' 2/2 ')" = 0 ] && return 0; sleep 5; done; return 1; }
fill() { # fill <pod> <n>: SET key<i> val<i> through one connection (pipe mode)
  k exec cli -- sh -c "seq 1 $2 | sed 's/.*/SET dhk& dhv&/' | redis-cli -h $(PODH $1) -p 6380 | grep -c OK"; }
dirof() { R $(PODH $1) config get dir | tail -1; }
dbs() { R $(PODH $1) dbsize | tr -d '\r'; }
sample() { local bad=0 i; for i in 1 77 1000 2500 4999 5000; do [ "$(R $(PODH $1) get dhk$i | tr -d '\r')" = "dhv$i" ] || bad=$((bad+1)); done; echo $bad; }
hold() { cond $1 RolloutProgressing; }
waithold() { for i in $(seq 1 60); do case "$(hold $1)" in False/WouldLoseData*) return 0;; esac; sleep 3; done; return 1; }
waitready() { for i in $(seq 1 $(( ${2:-300} / 3 ))); do [ "$(k get pod $1 -o jsonpath='{.status.containerStatuses[?(@.name=="kividb")].ready}' 2>/dev/null)" = true ] && return 0; sleep 3; done; return 1; }
# disturb <how> <pod> <cluster>: do it, wait until the pod is Ready again
disturb() { local how=$1 p=$2 c=$3 uid0=$(k get pod $2 -o jsonpath='{.metadata.uid}') r0=$(restarts $2)
  case $how in
   evict) printf '{"apiVersion":"policy/v1","kind":"Eviction","metadata":{"name":"%s","namespace":"e2e"}}' $p | kubectl create --raw /api/v1/namespaces/e2e/pods/$p/eviction -f - >/dev/null;;
   delete) k delete pod $p --wait=false >/dev/null;;
   dbops) local n=$(echo "$c-dbops-$(date +%H%M%S)"); printf 'apiVersion: kividb.io/v1alpha1\nkind: KividbDbOps\nmetadata: {name: %s, namespace: e2e}\nspec:\n  clusterRef: {name: %s}\n  op: restart\n' $n $c | k apply -f - >/dev/null
          for i in $(seq 1 120); do ph=$(k get kividbdbops $n -o jsonpath='{.status.phase}'); [ "$ph" = Completed -o "$ph" = Failed ] && break; sleep 5; done; echo "dbops $n $ph";;
   kill) hsig $p KILL >/dev/null; for i in $(seq 1 40); do [ "$(restarts $p)" != "$r0" ] && break; sleep 1; done;;
  esac
  if [ $how != kill ] && [ $how != dbops ]; then for i in $(seq 1 90); do u=$(k get pod $p -o jsonpath='{.metadata.uid}' 2>/dev/null); [ -n "$u" ] && [ "$u" != "$uid0" ] && break; sleep 2; done; fi
  waitready $p 300; for i in $(seq 1 40); do [ "$(R $(PODH $p) ping 2>/dev/null | tr -d '\r')" = PONG ] && break; sleep 3; done; sleep 3; }

check1() { # replicas 0, dir sub with keys; remove dir (held); evict, delete, dbops, kill: back in /data/sub with keys, hold stays
  local c=dh1 p=dh1-0; mark "dh CHECK1 start"; cfg $c sub; cluster $c 0 0 1; runningwait $c
  ok 1 "dir before" /data/sub "$(dirof $p)"; fill $p 5000; ok 1 "keys before" 5000 "$(dbs $p)"
  cfg $c -; waithold $c; ok 1 "hold after dir removed" "False/WouldLoseData" "$(hold $c | cut -d/ -f1-2)"; echo "$(hold $c)" > "$EV/check1-hold.txt"; k get events | grep -i RolloutHeld | tail -n 2 >> "$EV/check1-hold.txt"
  for how in evict delete dbops kill; do disturb $how $p $c
    ok 1 "$how: dir" /data/sub "$(dirof $p)"; ok 1 "$how: keys" 5000 "$(dbs $p)"; ok 1 "$how: sampled values wrong" 0 "$(sample $p)"; ok 1 "$how: hold still" False/WouldLoseData "$(hold $c | cut -d/ -f1-2)"; done
  mark "dh CHECK1 done"; }
check6() { # on dh1 (held): delete the StatefulSet with --cascade=orphan; scale it to 0
  local c=dh1 p=dh1-0; mark "dh CHECK6 start"
  k delete sts $c --cascade=orphan >/dev/null; sleep 45
  ok 6 "sts not recreated while held" 0 "$(k get sts $c --no-headers 2>/dev/null | wc -l)"; ok 6 "pod still running in old dir" /data/sub "$(dirof $p)"; ok 6 "keys" 5000 "$(dbs $p)"
  echo "events: $(k get events --field-selector involvedObject.name=$c --no-headers | tail -n 3 | tr '\n' '|')" >> "$EV/check6.txt"
  cfg $c sub; for i in $(seq 1 60); do [ "$(k get sts $c --no-headers 2>/dev/null | wc -l)" = 1 ] && break; sleep 3; done; sleep 10
  ok 6 "sts recreated after dir set back" 1 "$(k get sts $c --no-headers 2>/dev/null | wc -l)"; runningwait $c
  ok 6 "pod dir after sts back" /data/sub "$(dirof $p)"; ok 6 "keys after sts back" 5000 "$(dbs $p)"
  cfg $c -; waithold $c; ok 6 "held again" False/WouldLoseData "$(hold $c | cut -d/ -f1-2)"
  k scale sts $c --replicas=0 >/dev/null; sleep 60
  echo "after scale 0: sts replicas $(k get sts $c -o jsonpath='{.spec.replicas}') pods $(k get pods -l app.kubernetes.io/instance=$c --no-headers | wc -l)" | tee -a "$EV/check6.txt"
  for i in $(seq 1 60); do [ "$(k get sts $c -o jsonpath='{.status.readyReplicas}')" = 1 ] && break; sleep 5; done; waitready $p 200
  ok 6 "scaled back to 1 pod" 1 "$(k get pods -l app.kubernetes.io/instance=$c --no-headers | wc -l)"; ok 6 "dir after scale 0 and back" /data/sub "$(dirof $p)"; ok 6 "keys after scale 0 and back" 5000 "$(dbs $p)"
  mark "dh CHECK6 done"; }
check2() { # no dir, keys; add dir sub: held, pod stays in /data
  local c=dh2 p=dh2-0; mark "dh CHECK2 start"; cluster $c 0 0 0; runningwait $c; ok 2 "dir before" /data "$(dirof $p)"; fill $p 5000
  cfg $c sub; k patch kividbcluster $c --type merge -p "{\"spec\":{\"configRef\":{\"name\":\"$c-cfg\"}}}" >/dev/null; waithold $c
  ok 2 "hold after dir added" "False/WouldLoseData" "$(hold $c | cut -d/ -f1-2)"
  for how in evict delete dbops kill; do disturb $how $p $c
    ok 2 "$how: dir" /data "$(dirof $p)"; ok 2 "$how: keys" 5000 "$(dbs $p)"; ok 2 "$how: sampled values wrong" 0 "$(sample $p)"; ok 2 "$how: hold still" False/WouldLoseData "$(hold $c | cut -d/ -f1-2)"; done
  mark "dh CHECK2 done"; }
check4() { # replicas 0 in /data/sub, dir removed (held); add a replica: held until in sync, then replica-first roll, no key lost
  local c=dh4 p=dh4-0; mark "dh CHECK4 start"; cfg $c sub; cluster $c 0 0 1; runningwait $c; fill $p 5000; ok 4 "keys before" 5000 "$(dbs $p)"
  cfg $c -; waithold $c; ok 4 "held with no replica" False/WouldLoseData "$(hold $c | cut -d/ -f1-2)"
  k get pods -l app.kubernetes.io/instance=$c -o jsonpath='{range .items[*]}{.metadata.name} {.metadata.uid}{"\n"}{end}' > "$EV/check4-uids0.txt"
  mark "dh CHECK4 replicas 1"; k patch kividbcluster $c --type merge -p '{"spec":{"replicas":1}}' >/dev/null
  for i in $(seq 1 30); do [ "$(k get pod $c-1 --no-headers 2>/dev/null | wc -l)" = 1 ] && break; sleep 2; done; waitready $c-1 300
  echo "replica made: dir $(dirof $c-1) hold $(hold $c)" | tee -a "$EV/check4.txt"
  for i in $(seq 1 120); do d0=$(dirof $c-0); d1=$(dirof $c-1); h=$(hold $c | cut -d/ -f1-2); [ "$d0" = /data ] && [ "$d1" = /data ] && [ "$h" != False/WouldLoseData ] && break; sleep 5; done
  echo "final: master $(k get kividbcluster $c -o jsonpath='{.status.masterPod}') dirs $d0 $d1 hold $(hold $c)" | tee -a "$EV/check4.txt"
  runningwait $c; sleep 20; k get events --field-selector involvedObject.name=$c --no-headers | tail -n 15 >> "$EV/check4.txt"
  ok 4 "pod 0 dir" /data "$(dirof $c-0)"; ok 4 "pod 1 dir" /data "$(dirof $c-1)"; ok 4 "keys pod 0" 5000 "$(dbs $c-0)"; ok 4 "keys pod 1" 5000 "$(dbs $c-1)"
  ok 4 "sampled values wrong pod 0" 0 "$(sample $c-0)"; ok 4 "sampled values wrong pod 1" 0 "$(sample $c-1)"
  # check 7 (best effort): the engine of the master restarts in place right after the hold released
  local m=$(k get kividbcluster $c -o jsonpath='{.status.masterPod}'); disturb kill $m $c; ok 7 "after release, in-place kill: dir" /data "$(dirof $m)"; ok 7 "after release, in-place kill: keys" 5000 "$(dbs $m)"
  mark "dh CHECK4 done"; }
check5() { # 3 shards x (1 replica), dir sub, dir removed: held; eviction + delete of masters; no new node
  local c=dh5; mark "dh CHECK5 start"; cfg $c sub; cluster $c 1 3 1; runningwait $c
  k exec cli -- sh -c "seq 1 6000 | sed 's/.*/SET dhk& dhv&/' | redis-cli -c -h $c -p 6380 | grep -c OK"
  nodes() { R $c-0-0.$c-0-headless.e2e.svc cluster nodes | wc -l; }
  tot() { local s=0 x; for x in $(k exec cli -- sh -c "for s in 0 1 2; do for r in 0 1; do redis-cli -h $c-\$s-\$r.$c-\$s-headless.e2e.svc -p 6380 info replication | grep -q role:master && redis-cli -h $c-\$s-\$r.$c-\$s-headless.e2e.svc -p 6380 dbsize; done; done" | tr -d '\r'); do s=$((s+x)); done; echo $s; }
  ok 5 "nodes before" 6 "$(nodes)"; ok 5 "keys before" 6000 "$(tot)"
  cfg $c -; waithold $c; ok 5 "held" False/WouldLoseData "$(hold $c | cut -d/ -f1-2)"; echo "$(hold $c)" > "$EV/check5-hold.txt"
  for how in evict delete; do for s in 0 1 2; do local pm=$(k get pods -l app.kubernetes.io/instance=$c -o name | sed 's|pod/||' | grep "^$c-$s-" | while read x; do [ "$(R $x.$c-$s-headless.e2e.svc role | head -1 | tr -d '\r')" = master ] && echo $x; done | head -1)
    disturb $how $pm $c; sleep 20; runningwait $c; ok 5 "$how $pm: nodes" 6 "$(nodes)"; ok 5 "$how $pm: dir" /data/sub "$(R $pm.$c-$s-headless.e2e.svc config get dir | tail -1)"; done; done
  sleep 20; ok 5 "cluster_state" ok "$(R $c-0-0.$c-0-headless.e2e.svc cluster info | tr -d '\r' | grep cluster_state | cut -d: -f2)"; ok 5 "keys after" 6000 "$(tot)"; ok 5 "hold still" False/WouldLoseData "$(hold $c | cut -d/ -f1-2)"
  echo "CLUSTER NODES: $(R $c-0-0.$c-0-headless.e2e.svc cluster nodes | awk '{print $1,$3}' | tr '\n' ';')" >> "$EV/check5-hold.txt"
  mark "dh CHECK5 done"; }
"$@"
