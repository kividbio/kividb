# postdrain.sh: after the A2 node drain, the held dh1 (replicas 0) and dh5 (sharded) clusters: dir, keys, nodes, hold
source /h/env.sh
EV=/work/evidence/dirhold; R() { local h=$1; shift; k exec cli -- redis-cli -h $h -p 6380 "$@"; }
echo "dh1 (held, replicas 0) was drained: dir $(R dh1-0.dh1-headless.e2e.svc config get dir | tail -1) keys $(R dh1-0.dh1-headless.e2e.svc dbsize) hold $(cond dh1 RolloutProgressing | cut -d/ -f1-2)"
echo "dh5 (held, sharded): cluster_state $(R dh5-0-0.dh5-0-headless.e2e.svc cluster info | tr -d "\r" | grep cluster_state) nodes $(R dh5-0-0.dh5-0-headless.e2e.svc cluster nodes | wc -l) hold $(cond dh5 RolloutProgressing | cut -d/ -f1-2)"
for p in dh5-0-0 dh5-0-1 dh5-1-0 dh5-1-1 dh5-2-0 dh5-2-1; do s=${p%-*}; echo "$p dir $(R $p.$s-headless.e2e.svc config get dir | tail -1) dbsize $(R $p.$s-headless.e2e.svc dbsize)"; done
