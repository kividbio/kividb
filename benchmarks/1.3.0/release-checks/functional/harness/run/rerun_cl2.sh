#!/usr/bin/env bash
# rerun_cl2.sh: the replication rerun on one VM (namespaces), builds alternating; engines kv130 (/opt/kv130) and kv122
# (/opt/kv122) are separate files, nothing is swapped. Every run checks INFO server against its label and aborts on a mismatch.
export PATH=$HOME/shim:$PATH
ulimit -n 65535
cd ~/h
export RES=~/fo-results2 SRES=~/sen-results3
for i in 1 2 3 4 5 6 7 8 9; do
  for e in kv130 kv122; do
    RES=$RES taskset -c 12-15 timeout 600 bash fo_run.sh $e kill9_promote_rejoin $i || { echo "FAILED $e kill9 $i" >> ~/rerun-failed.txt; exit 1; }
  done
done > ~/rerun-fo.log 2>&1
for i in 1 2 3 4 5 6; do
  for e in kv130 kv122; do
    RES=$SRES taskset -c 12-15 timeout 600 bash sen_run.sh $e sen_kill9 $i || { echo "FAILED $e sen_kill9 $i" >> ~/rerun-failed.txt; exit 1; }
  done
done > ~/rerun-sen.log 2>&1
for i in 1 2; do
  for e in kv130 kv122; do
    RES=$SRES taskset -c 12-15 timeout 600 bash sen_run.sh $e sen_prio0 $i || { echo "FAILED $e sen_prio0 $i" >> ~/rerun-failed.txt; exit 1; }
  done
done >> ~/rerun-sen.log 2>&1
echo done > ~/RERUN2-DONE
