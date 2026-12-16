#!/usr/bin/env bash
# The whole core run for 1.3.0, from load generator 1. The io-threads sweep of
# the 1.2.0 run is not repeated: Redis and Valkey use 24 (same VM sizes, CPU, kernel).
#
#   SERVER=<addr> CLIENT2=<addr> bash run-all.sh
set -uo pipefail
H=$(cd "$(dirname "$0")" && pwd)
export SERVER=${SERVER:?server address} CLIENT2=${CLIENT2:?second load generator address}
ulimit -n 1000000 2>/dev/null || sudo prlimit --nofile=1000000:1000000 --pid $$ || true
PHASES=${PHASES:-"main"}
SSH=(ssh -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR)

for phase in $PHASES; do
  case $phase in
    main)
      # every engine once per round, three rounds, so the whole comparison shares one time window
      ENGINES="${ENGINES:-kividb-130 kividb-130d kividb-122 redis@${REDIS_IO:-24} redis-cluster valkey@${VALKEY_IO:-24} dragonfly garnet}" \
        ROUNDS="${ROUNDS:-1 2 3}" OUT=$HOME/results bash "$H/run-suite.sh" ;;
  esac
done
echo "run-all done"
