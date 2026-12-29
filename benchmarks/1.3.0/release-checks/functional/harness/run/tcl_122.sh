#!/usr/bin/env bash
R=~/res
sed "s#~/src/scripts/redis_compat.sh#~/src122/scripts/redis_compat.sh#" ~/run_suite.sh > ~/run_suite122.sh
for io in uring tokio; do
  pkill -9 -x kividb 2>/dev/null; sleep 1
  bash ~/run_suite122.sh ~/bin122/kividb-full $io $R/122-$io 6399 > $R/122-$io.run.log 2>&1
done
echo ALL-TCL-DONE
