#!/usr/bin/env bash
# plrun2.sh (operator's machine): the power-loss rounds of the earlier pass for 1.3.0, then the same rounds for 1.2.2.
# env: SV (server VM address), CL (client VM address). Logs to ../../results/persistence/powerloss/.
cd "$(dirname "$0")"
O=${OUT:-powerloss-logs}; mkdir -p $O
for ver in 130 122; do
  BD='~/bin'; [ $ver = 122 ] && BD='~/bin122'
  for r in "default uring always 1" "default uring always 2" "default uring always 3" "default tokio always 1" \
           "default tokio always 2" "full uring always 1" "full tokio always 1" "default uring everysec 1" \
           "default uring everysec 2" "default tokio everysec 1"; do
    set -- $r
    TAG=$ver BD="$BD" DATA="${DATA:-/data}" timeout 1500 bash powerloss_rounds.sh $1 $2 $3 $4 > $O/$ver-$1-$2-$3-$4.log 2>&1 < /dev/null
  done
done
echo PL-DONE > $O/PL-DONE
