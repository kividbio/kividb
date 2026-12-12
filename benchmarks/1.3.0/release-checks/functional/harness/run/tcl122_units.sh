#!/usr/bin/env bash
until test -e ~/IDLE-RERUN-DONE; do sleep 20; done
R=~/res/122-units; mkdir -p $R
UNITS="unit/expire unit/type/hash-field-expire unit/maxmemory"
for f in ~/redis-tests/tests/integration/replication*.tcl; do UNITS="$UNITS integration/$(basename $f .tcl)"; done
for io in uring tokio; do
  pkill -9 -x kividb 2>/dev/null; sleep 1
  (cd ~/redis-tests && UNITS="$UNITS" PORT=6399 SERVER_ARGS="--io-model $io" bash ~/src122/scripts/redis_compat.sh ~/bin122/kividb-full ~/redis-tests $R/tcl-$io > $R/tcl-$io.console.log 2>&1)
done
echo T122-DONE > ~/T122-DONE
