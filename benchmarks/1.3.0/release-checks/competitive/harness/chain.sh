#!/usr/bin/env bash
# After the core phase: the remaining phases in order, on the load generator.
#   SRV=<server private> chain.sh <pid of the running core phase>
set -u
while kill -0 "$1" 2>/dev/null; do sleep 20; done
H=$HOME/h
# Round 1's MGET/MSET of the first two engines did not run (a CRLF line ending
# in run-multikey.sh, fixed during the round): run them again on their own.
for l in kividb32 garnet; do
  s=$(bash -c "source <(sed -n '/^spec()/,/^}/p' $H/session.sh); spec $l")
  d=$HOME/results/core/r1/$l
  ssh -i ~/.ssh/bench -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR ubuntu@$SRV \
    "CORES=32 ${s#*|} $H/start-server.sh ${s%%|*} > /dev/null 2>&1"
  OUT=$d/mk DURATION=20 $H/run-multikey.sh "$l" "$SRV" 6379 > "$d/mk.log" 2>&1
done
bash $H/session.sh latency
bash $H/session.sh lua
bash $H/session.sh memory
bash $H/session.sh compat
bash $H/vector.sh suite
echo CHAIN-DONE >> $HOME/results/session.log
