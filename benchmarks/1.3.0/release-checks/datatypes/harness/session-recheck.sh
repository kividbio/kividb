#!/usr/bin/env bash
# on the server VM: the second data-type session. It measures again, on the final 1.3.0 build, the cells that the
# sorted-set and list storage changes touch (lists and sorted sets, 100 B and 2 KB), a few cells of other data types as
# controls, and the memory of 100k hashes, sets, sorted sets and lists. KiviDB 1.3.0 (both worker settings) and 1.2.2 run
# in three alternating rounds on the same machine, as in session.sh. Redis, Valkey and Dragonfly run the list memory test.
# Needs SRV and CLIS as session.sh does. ~/bin/kividb-1.3.0 is the final 1.3.0 release binary.
set -u
cd ~
log() { echo "$(date -u +%T) $*" | tee -a ~/master.log; }
K=kividb-1.3.0-tcpus P=kividb-1.2.2-tcpus D=kividb-1.3.0-def
CELLS="lpush-100 lpop-100 lpush-2048 lpop-2048 lrange100-2048 zadd-100 zadd-2048 zrange-100 zrange-2048"
CONTROLS="hget-100 hset-2048 sadd-100 incr"
export MEM_GROUPS="hash set zset list10"
log "binaries: $(~/bin/kividb-1.3.0 --version) / $(~/bin/kividb-1.2.2 --version)"
run() { # engine run-name cells memory-pass
  RUN=$2 MEMPASS=$4 ONLY_CMDS="$3" bash harness/datatypes.sh "$1" > ~/out/log-"$2".txt 2>&1
  grep -E "WARN|failed|ALL-DONE" ~/out/log-"$2".txt
}
for r in "" -r2 -r3; do
  mp=0; [ -z "$r" ] && mp=1
  run $K $K$r "$CELLS $CONTROLS" $mp
  run $P $P$r "$CELLS $CONTROLS" $mp
  run $D $D$r "$CELLS" $mp
done
# list memory for the competitors (their other memory rows are from the first session)
for e in redis valkey dragonfly; do
  RUN=$e MEMONLY=1 MEM_GROUPS=list10 bash harness/datatypes.sh $e > ~/out/log-mem-$e.txt 2>&1
  grep -E "failed|MEM-DONE" ~/out/log-mem-$e.txt
done
python3 harness/summarize.py ~/out/datatypes ~/out/summary
log "SESSION-DONE"
