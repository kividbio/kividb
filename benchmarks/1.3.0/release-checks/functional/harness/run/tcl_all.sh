#!/usr/bin/env bash
# tcl_all.sh: Redis 8.10.2 Tcl suite, per unit, both I/O models, 1.3.0 then 1.2.2 (full builds). Scripts from the 1.3.0 tree
# (1.3.0 runs) and from the 1.2.2 tree (1.2.2 runs).
set -u
R=~/res; mkdir -p $R
cp ~/harness/redis-suite/run_suite.sh ~/run_suite.sh
[ -d ~/redis-tests ] || git clone -q --depth 1 --branch 8.10.2 https://github.com/redis/redis.git ~/redis-tests
git -C ~/kividb fetch -q --tags origin
git -C ~/kividb checkout -q --detach v1.3.0-rc5
mkdir -p ~/src/scripts ~/src122/scripts
cp ~/kividb/scripts/redis_compat*.sh ~/kividb/scripts/redis_compat_known_failures.txt ~/src/scripts/
git -C ~/kividb show v1.2.2:scripts/redis_compat.sh > ~/src122/scripts/redis_compat.sh
for f in redis_compat_known_failures.txt; do git -C ~/kividb show v1.2.2:scripts/$f > ~/src122/scripts/$f 2>/dev/null; done
sed "s#~/src/scripts/redis_compat.sh#~/src122/scripts/redis_compat.sh#" ~/run_suite.sh > ~/run_suite122.sh
for ver in 130 122; do
  BIN=~/bin/kividb-full; RS=~/run_suite.sh; [ $ver = 122 ] && BIN=~/bin122/kividb-full && RS=~/run_suite122.sh
  for io in uring tokio; do
    pkill -9 -x kividb 2>/dev/null; sleep 1
    (ss -ltn | grep -q ':6399 ') && { echo "port 6399 busy"; exit 1; }
    bash $RS $BIN $io $R/$ver-$io 6399 > $R/$ver-$io.run.log 2>&1
    echo "$ver $io done $(date -u +%T): $(tail -n 2 $R/$ver-$io.run.log | head -1)"
  done
done
echo ALL-TCL-DONE
