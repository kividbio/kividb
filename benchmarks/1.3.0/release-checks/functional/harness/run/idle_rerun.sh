#!/usr/bin/env bash
ulimit -n 65535
R=~/res/rerun; mkdir -p $R
n=0
for spec in "130 uring" "122 uring" "130 uring" "122 uring" "130 tokio" "122 tokio"; do
  set -- $spec; n=$((n+1))
  pkill -9 -f "^$HOME/kividb-" 2>/dev/null; sleep 2
  ~/venv/bin/python ~/harness/idle.py ~/kividb-$1 $2 $R/idle-$1-$2-$n > $R/idle-$1-$2-$n.console.log 2>&1
done
echo IDLE-RERUN-DONE > ~/IDLE-RERUN-DONE
