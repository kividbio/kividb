# dh071.sh <step>: check 3 (and 8) of the data-dir hold: clusters made by operator 0.7.1 that run in a `dir` made by hand,
# then the current operator takes over. Run in the runner pod after the rest of the run: the operator is swapped, so the
# other clusters must be gone. Clusters (all in e2e, 1 Gi volumes):
#   dh3   replicated, no replica, dir sub, CONFIG allowed
#   dh3b  replicated, no replica, dir sub, CONFIG denied to the default user
#   dh3s  sharded 2 x (1 master + 1 replica), dir sub
source "$(dirname "$0")/env.sh"
EV="$D/evidence/dh071"; mkdir -p "$EV"
R() { local h=$1; shift; k exec cli -- redis-cli -h $h -p 6380 "$@"; }
PODH() { echo $1.${1%-*}-headless.e2e.svc; }
ok() { local id=$1 what=$2 want=$3 got=$4; if [ "$want" = "$got" ]; then echo "CHK $id $what -> $got PASS"; else echo "CHK $id $what -> got '$got' want '$want' FAIL"; fi | tee -a "$EV/chk.log"; }
cfg() { local d=""; [ "$2" != "-" ] && d="    dir: $2"
  printf 'apiVersion: kividb.io/v1alpha1\nkind: KividbConfig\nmetadata: {name: %s-cfg, namespace: e2e}\nspec:\n  directives:\n    maxmemory-policy: allkeys-lru\n%s\n' $1 "$d" | k apply -f - >/dev/null; }
mkdirs() { # mkdirs <pvc> ...: a pod on the node of the pod that uses the volume makes /data/sub (the engine does not make it)
  for pvc in "$@"; do local pod=${pvc#data-}; local node=$(k get pod $pod -o jsonpath='{.spec.nodeName}'); local n=mk-$pod
    printf 'apiVersion: v1\nkind: Pod\nmetadata: {name: %s, namespace: e2e}\nspec:\n  restartPolicy: Never\n  nodeName: %s\n  containers:\n  - name: m\n    image: busybox:1.37\n    command: ["sh","-c","mkdir -p /data/sub && chmod 777 /data/sub && ls -ld /data/sub"]\n    volumeMounts: [{name: d, mountPath: /data}]\n  volumes: [{name: d, persistentVolumeClaim: {claimName: %s}}]\n' $n $node $pvc | k apply -f - >/dev/null
    for i in $(seq 1 60); do [ "$(k get pod $n -o jsonpath='{.status.phase}')" = Succeeded ] && break; sleep 3; done; k logs $n | tee -a "$EV/mkdir.log"; done; }
agentpid() { local pod=$1; local node=$(k get pod $pod -o jsonpath='{.spec.nodeName}'); local nd=$(k get pod -l app=nd -o jsonpath="{.items[?(@.spec.nodeName=='$node')].metadata.name}")
  echo $nd $(k exec $nd -- sh -c "for p in \$(pidof agent); do tr '\0' '\n' < /proc/\$p/environ | grep -qx HOSTNAME=$pod && echo \$p; done"); }
agentsig() { set -- "$1" "$2" $(agentpid $1); k exec $3 -- sh -c "kill -$2 $4 && echo $1 agent pid $4 SIG$2 \$(grep State /proc/$4/status)"; }
# after a hold: what the operator says
holdmsg() { cond $1 RolloutProgressing; echo; }
"$@"
