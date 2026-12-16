#!/usr/bin/env bash
# The runs that chose the deleted-node budgets: the budget of an unfiltered
# search at 90% deleted (no compaction), and what a filtered walk pays for
# deleted nodes at 15% deleted.
#   tune.sh all|hops|charge|second
# Binaries in ~/bins: kividb-master, kividb-pr0 (the change before the
# budgets), kividb-exp (this change built from a tree tune_patch.py patched).
set -u
B=$(cd "$(dirname "$0")" && pwd)
OUT=$HOME/knn/tune
mkdir -p "$OUT"
PORT=6391
PY=$HOME/venv/bin/python

one() {
  local label=$1 bin=$2 mode=$3 frac=$4; shift 4
  mkdir -p "$OUT/d-$label"
  env "$@" taskset -c 0,1 "$bin" --port $PORT --bind 127.0.0.1 --threads 2 --dir "$OUT/d-$label" \
    --save '' --appendonly no --loglevel warning > "$OUT/d-$label/server.log" 2>&1 &
  for _ in $(seq 1 100); do redis-cli -p $PORT ping 2>/dev/null | grep -q PONG && break; sleep 0.2; done
  echo "== $label $mode $frac $*" | tee -a "$OUT/tune.log"
  taskset -c 2,3 $PY "$B/knn.py" $PORT "$mode" "$frac" 2>&1 | tee -a "$OUT/tune.log" | tail -1
  redis-cli -p $PORT shutdown nosave > /dev/null 2>&1
  for _ in $(seq 1 50); do redis-cli -p $PORT ping > /dev/null 2>&1 || break; sleep 0.2; done
}

E=$HOME/bins/kividb-exp
case ${1:-all} in
  hops|all)
    one unbounded $E expire 0.90 EXP_NO_SWEEP=1 EXP_HOPS_PER_EF=100000 EXP_HOPS_MIN=100000000
    one f1m64 $E expire 0.90 EXP_NO_SWEEP=1 EXP_HOPS_PER_EF=1 EXP_HOPS_MIN=64
    one f4m256 $E expire 0.90 EXP_NO_SWEEP=1 EXP_HOPS_PER_EF=4 EXP_HOPS_MIN=256
    one f16m1024 $E expire 0.90 EXP_NO_SWEEP=1 EXP_HOPS_PER_EF=16 EXP_HOPS_MIN=1024
    one master $HOME/bins/kividb-master expire 0.90 X=1
    ;;&
  charge|all)
    one master $HOME/bins/kividb-master del 0.15 X=1
    one pr0 $HOME/bins/kividb-pr0 del 0.15 X=1
    one charge $E del 0.15 EXP_CHARGE_DELETED=1
    one nocharge $E del 0.15 X=1
    ;;
  second)
    one master2 $HOME/bins/kividb-master del 0.15 X=1
    one hops0 $E del 0.15 EXP_HOPS_PER_EF=0 EXP_HOPS_MIN=0
    one hops64 $E del 0.15 EXP_HOPS_PER_EF=1 EXP_HOPS_MIN=64
    one f8m512 $E expire 0.90 EXP_NO_SWEEP=1 EXP_HOPS_PER_EF=8 EXP_HOPS_MIN=512
    ;;
esac
echo TUNE_DONE >> "$OUT/tune.log"
