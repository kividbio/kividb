#!/usr/bin/env bash
export PATH=$HOME/shim:$PATH
ulimit -n 65535
cd ~/h
while [ ! -e ~/SEN-RERUN-DONE ]; do sleep 20; done
for rep in 4 5 6; do for e in kividb kv122; do taskset -c 12-15 timeout 600 bash fo_run.sh $e kill9_promote_rejoin $rep; done; done > ~/fo-more.log 2>&1
echo done > ~/FO-MORE-DONE
