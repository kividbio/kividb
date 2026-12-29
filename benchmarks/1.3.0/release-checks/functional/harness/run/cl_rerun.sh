#!/usr/bin/env bash
# cl_rerun.sh: reruns on the cluster VM of the rows that differed: first IMPORT + failover round, reshard time, orphan repro.
# Alternates 1.3.0 and 1.2.2 (the binary at /opt/kv/kividb is swapped); results in ~/rerun/<version>-<n>/
export PATH=$HOME/shim:$PATH
ulimit -n 65535
cd ~
mkdir -p rerun
for n in 1 2; do
  for v in 130 122; do
    pkill -9 -x kividb; sleep 2
    . ~/swapbin.sh; if [ $v = 130 ]; then swap_bin ~/bin/kividb-default /opt/kv/kividb; else swap_bin /opt/kv122/kividb /opt/kv/kividb; fi || exit 1
    d=rerun/$v-$n; mkdir -p $d
    /opt/kv/kividb --version > $d/version.txt
    R=$HOME/res; mkdir -p $R
    (
      for dl in 0 0 0.02 0; do echo "$(cat $d/version.txt) orphan-or-fo-delay $dl $(timeout 600 ~/venv/bin/python h/repro_orphan.py /opt/kv/kividb --runs 1 --delay 0 2>&1 | tail -n 1)" >> $d/orphan.txt; done
    )
    pkill -9 -x kividb; sleep 2
    taskset -c 12-15 bash h/p1_create.sh > $d/p1.log 2>&1
    TAG=r$v-$n DELAYS="0 0 0.02 0" taskset -c 12-15 bash h/p6_fo_asm.sh > $d/p6.log 2>&1
    TAG=r$v-$n taskset -c 12-15 bash h/p2a_reshard.sh > $d/p2a.log 2>&1
    tar czf $d/res.tgz --exclude="w*.log" --exclude="w*.tl.json" --exclude=timeline.csv --exclude=state.csv -C ~ res
    mv ~/res ~/res-used-$v-$n
  done
done
echo RERUN-DONE > ~/RERUN-DONE
