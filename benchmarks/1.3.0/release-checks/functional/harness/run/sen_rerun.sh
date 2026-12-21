#!/usr/bin/env bash
export PATH=$HOME/shim:$PATH
ulimit -n 65535
cd ~/h
while [ ! -e ~/CTL-DONE ]; do sleep 20; done
export RES=~/sen-results2
for e in kividb kv122; do
  for rep in 1 2 3; do taskset -c 12-15 timeout 600 bash sen_run.sh $e sen_kill9 $rep; done
  taskset -c 12-15 timeout 600 bash sen_run.sh $e sen_prio0 1
done > ~/sen-rerun.log 2>&1
echo done > ~/SEN-RERUN-DONE
