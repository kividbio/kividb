# dh071c.sh <step>: check 3 and 8 of the data-dir hold, driven end to end (run in the runner pod after everything else).
# Steps in order: clean, old (operator 0.7.1 released images), make (dh3, dh3b, dh3s, dh8 in a hand-made /data/sub),
# new (the operator under test), hold (dir removed: held, message), dist (disturbances), back3 (dir set back on dh3 and dh3s),
# deny (dh3b: CONFIG denied, set back does not end the hold, then +config|get does), c8 (failover timing on dh8).
MYARGS=("$@"); set --
noop() { :; }
source "$(dirname "$0")/dh071b.sh" noop
EV="$D/evidence/dh071"; mkdir -p "$EV"
CH=/h/chart
aclcfg() { # aclcfg <name> <deny config 0|1>
  if [ "$2" = 1 ]; then printf 'apiVersion: kividb.io/v1alpha1\nkind: KividbAclConfig\nmetadata: {name: %s, namespace: e2e}\nspec:\n  users:\n  - name: default\n    noPass: true\n    keyPatterns: ["~*"]\n    commandRules: ["+@all", "-config"]\n' $1 | k apply -f - >/dev/null
  else printf 'apiVersion: kividb.io/v1alpha1\nkind: KividbAclConfig\nmetadata: {name: %s, namespace: e2e}\nspec:\n  users:\n  - name: default\n    noPass: true\n    keyPatterns: ["~*"]\n    commandRules: ["+@all"]\n' $1 | k apply -f - >/dev/null; fi; }
mk() { # mk <name> <replicas> <shards or 0> <acl or ->
  { printf 'apiVersion: kividb.io/v1alpha1\nkind: KividbCluster\nmetadata: {name: %s, namespace: e2e}\nspec:\n  replicas: %s\n  image: %s\n  storage: {size: 1Gi}\n' $1 $2 $ENG
    [ "$3" != 0 ] && printf '  shards: %s\n' $3; [ "$4" != - ] && printf '  aclConfigRef: {name: %s}\n' $4; } | k apply -f - >/dev/null; }
nodesof() { R $1 cluster nodes | wc -l; }
tot() { local c=$1 n=$2 s=0 x; for x in $(k exec cli -- sh -c "for s in \$(seq 0 $((n-1))); do for r in 0 1; do redis-cli -h $c-\$s-\$r.$c-\$s-headless.e2e.svc -p 6380 info replication | grep -q role:master && redis-cli -h $c-\$s-\$r.$c-\$s-headless.e2e.svc -p 6380 dbsize; done; done" | tr -d '\r'); do s=$((s+x)); done; echo $s; }
clean() { k delete kividbcluster --all --wait=false >/dev/null; k delete kividbconfig --all >/dev/null; k delete kividbaclconfig --all >/dev/null; k delete kividbsnapshotconfig --all >/dev/null; k delete kividbsnapshot --all >/dev/null
  k scale deploy loader-rep loader-shd --replicas=0 >/dev/null; for i in $(seq 1 60); do [ "$(k get pods --no-headers | grep -E '^(rep|shd|dh)' | wc -l)" = 0 ] && break; sleep 5; done
  k delete pvc --all --wait=false >/dev/null; k delete job --all >/dev/null; sleep 20; k get pods,pvc --no-headers | cut -c1-80; }
old() { helm upgrade kividb-operator $CH -n kividb-system --reuse-values --set manager.image.repository=ghcr.io/kividbio/kividb-operator,manager.image.tag=0.7.1,manager.image.pullPolicy=IfNotPresent,agent.image.repository=ghcr.io/kividbio/kividb-operator-agent,agent.image.tag=0.7.1,agent.image.pullPolicy=IfNotPresent,gui.image.repository=ghcr.io/kividbio/kividb-operator-gui,gui.image.tag=0.7.1,gui.image.pullPolicy=IfNotPresent --wait --timeout 5m | tail -2
  kubectl -n kividb-system get pods -o jsonpath='{range .items[*]}{.spec.containers[*].image}{"\n"}{end}'; }
new() { helm upgrade kividb-operator $CH -n kividb-system --reuse-values -f /h/values-operator.yaml --wait --timeout 5m | tail -2
  kubectl -n kividb-system get pods -o jsonpath='{range .items[*]}{.spec.containers[*].image}{"\n"}{end}'; }
make1() { local c=$1 acl=$2 deny=$3; [ "$acl" != - ] && aclcfg $acl $deny
  mk $c 0 0 $acl; runningwait $c; mkdirs data-$c-0; cfg $c sub; k patch kividbcluster $c --type merge -p "{\"spec\":{\"configRef\":{\"name\":\"$c-cfg\"}}}" >/dev/null
  sleep 20; runningwait $c; waitready $c-0 300; sleep 5
  echo "made $c under 0.7.1: dir $(dirof $c-0)" | tee -a "$EV/made.txt"; fill $c-0 5000; ok 3 "$c keys before" 5000 "$(dbs $c-0)"; }
makesh() { local c=$1 n=$2; mk $c 1 $n -; runningwait $c; local pv=""; for s in $(seq 0 $((n-1))); do for r in 0 1; do pv="$pv data-$c-$s-$r"; done; done; mkdirs $pv
  cfg $c sub; k patch kividbcluster $c --type merge -p "{\"spec\":{\"configRef\":{\"name\":\"$c-cfg\"}}}" >/dev/null; sleep 30; runningwait $c; sleep 30; runningwait $c
  k exec cli -- sh -c "seq 1 6000 | sed 's/.*/SET dhk& dhv&/' | redis-cli -c -h $c -p 6380 | grep -c OK"
  for s in $(seq 0 $((n-1))); do echo "made $c-$s-0 under 0.7.1: dir $(R $c-$s-0.$c-$s-headless.e2e.svc config get dir | tail -1)" | tee -a "$EV/made.txt"; done
  ok 3 "$c nodes before" $((n*2)) "$(nodesof $c-0-0.$c-0-headless.e2e.svc)"; ok 3 "$c keys before" 6000 "$(tot $c $n)"; }
make() { mark "dh071 make start"; make1 dh3 - 0; make1 dh3b dh3b-acl 1; makesh dh3s 2; makesh dh8 3; mark "dh071 make done"; k get pods -l app.kubernetes.io/instance=dh3 -o jsonpath='{.items[*].spec.initContainers[*].name}' | tee -a "$EV/made.txt"; echo; }
holdstep() { mark "dh071 hold start"; for c in dh3 dh3b dh3s dh8; do cfg $c -; done; for c in dh3 dh3b dh3s dh8; do waithold $c; echo "$c: $(cond $c RolloutProgressing)" | tee -a "$EV/hold-msgs.txt"; done
  for c in dh3 dh3b dh3s dh8; do k get events --field-selector involvedObject.name=$c --no-headers | grep -i RolloutHeld | tail -n 1 | cut -c1-400 | tee -a "$EV/hold-msgs.txt"; done; mark "dh071 hold done"; }
back3() { mark "dh071 back3 start"
  cfg dh3 sub; for i in $(seq 1 90); do [ "$(k get pod dh3-0 -o jsonpath='{.spec.initContainers[*].name}' 2>/dev/null)" != "" ] && break; sleep 5; done; runningwait dh3; waitready dh3-0 300; sleep 10
  ok 3 "dh3 set back: dir" /data/sub "$(dirof dh3-0)"; ok 3 "dh3 set back: keys" 5000 "$(dbs dh3-0)"; ok 3 "dh3 set back: sampled values wrong" 0 "$(sample dh3-0)"; ok 3 "dh3 set back: hold ended" True "$(hold_status dh3)"
  echo "dh3 init containers: $(k get pod dh3-0 -o jsonpath='{.spec.initContainers[*].name}')" | tee -a "$EV/back3.txt"
  local t0=$(date +%s); cfg dh3s sub
  for i in $(seq 1 120); do n=$(k get pods -l app.kubernetes.io/instance=dh3s -o jsonpath='{range .items[*]}{.spec.initContainers[*].name}{"\n"}{end}' | grep -c data-dir); [ "$n" = 4 ] && break; sleep 5; done
  runningwait dh3s; sleep 20
  ok 3 "dh3s set back: pods with data-dir init container" 4 "$n"; ok 3 "dh3s set back: nodes" 4 "$(nodesof dh3s-0-0.dh3s-0-headless.e2e.svc)"
  ok 3 "dh3s set back: cluster_state" ok "$(R dh3s-0-0.dh3s-0-headless.e2e.svc cluster info | tr -d '\r' | grep cluster_state | cut -d: -f2)"; ok 3 "dh3s set back: keys" 6000 "$(tot dh3s 2)"
  k get events --no-headers | grep -E 'dh3s' | grep -i -E 'failover|switchover' | cut -c1-200 | tee -a "$EV/back3.txt"; mark "dh071 back3 done ($(( $(date +%s) - t0 )) s sharded)"; }
hold_status() { cond $1 RolloutProgressing | cut -d/ -f1; }
deny() { mark "dh071 deny start"; c=dh3b
  echo "held message with CONFIG denied: $(cond $c RolloutProgressing)" | tee -a "$EV/deny.txt"
  cfg $c sub; sleep 90; echo "after set back, CONFIG denied: $(cond $c RolloutProgressing)" | tee -a "$EV/deny.txt"; ok 3 "dh3b set back, CONFIG denied: hold ended (docs say it does)" True "$(hold_status $c)"
  aclcfg dh3b-acl 0; sleep 100; echo "after +config allowed: $(cond $c RolloutProgressing)" | tee -a "$EV/deny.txt"
  for i in $(seq 1 60); do [ "$(hold_status $c)" = True ] && break; sleep 5; done; runningwait $c; sleep 10
  echo "final: hold $(hold_status $c), dir $(dirof $c-0), keys $(dbs $c-0), init $(k get pod $c-0 -o jsonpath='{.spec.initContainers[*].name}')" | tee -a "$EV/deny.txt"; mark "dh071 deny done"; }
c3c() { mark "dh071 c3c start"; c=dh3c; cfg $c -; waithold $c; echo "held, pod not recreated, CONFIG denied: $(cond $c RolloutProgressing)" | tee -a "$EV/deny-fresh.txt"
  cfg $c sub; sleep 90; echo "after set back (no disturbance), CONFIG denied: $(cond $c RolloutProgressing)" | tee -a "$EV/deny-fresh.txt"; ok 3 "dh3c fresh 0.7.1 pod, CONFIG denied, set back: hold ended" True "$(hold_status $c)"
  aclcfg dh3c-acl 0; sleep 100; echo "after +config allowed: $(cond $c RolloutProgressing)" | tee -a "$EV/deny-fresh.txt"
  for i in $(seq 1 60); do [ "$(hold_status $c)" = True ] && break; sleep 5; done; runningwait $c; sleep 10
  echo "final: hold $(hold_status $c), dir $(dirof $c-0), keys $(dbs $c-0), init $(k get pod $c-0 -o jsonpath='{.spec.initContainers[*].name}')" | tee -a "$EV/deny-fresh.txt"; mark "dh071 c3c done"; }
"${MYARGS[@]}"
