#!/usr/bin/env bash
export PATH=$HOME/shim:$PATH
ulimit -n 65535
cd ~/h
# 1.2.2 control: failover scenarios, Sentinel, and the mixed-version tests with 1.2.2 on both sides
for rep in 1 2 3; do for s in kill9_promote_rejoin wait_kill9_promote_rejoin minrep_kill9_promote_rejoin; do
  taskset -c 12-15 timeout 600 bash fo_run.sh kv122 $s $rep
done; done > ~/ctl-c1.log 2>&1
for rep in 1 2 3; do taskset -c 12-15 timeout 600 bash sen_run.sh kv122 sen_kill9 $rep; done > ~/ctl-c2.log 2>&1
taskset -c 12-15 timeout 600 bash sen_run.sh kv122 sen_prio0 1 >> ~/ctl-c2.log 2>&1
pkill -9 -x kividb; sleep 2
. ~/swapbin.sh; swap_bin /opt/kv122/kividb /opt/kv/kividb || { echo "binary swap failed" > ~/CTL-FAILED; exit 1; }
for t in a a2 b back; do RES=~/mixed-ctl taskset -c 12-15 timeout 900 bash mixed.sh $t; done > ~/ctl-mixed.log 2>&1
RES=~/mixed-fexp-ctl taskset -c 12-15 timeout 1500 bash mixed_fexp.sh >> ~/ctl-mixed.log 2>&1
swap_bin ~/bin/kividb-default /opt/kv/kividb || { echo "binary swap back failed" > ~/CTL-FAILED; exit 1; }
echo CTL-DONE > ~/CTL-DONE
