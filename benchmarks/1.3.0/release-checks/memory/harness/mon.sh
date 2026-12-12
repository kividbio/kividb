#!/bin/bash
# Server-side: start/stop the 1-second memory sampler for the running engine.
#   mon.sh start <run-name>    writes /var/tmp/mem/<run-name>.csv
#   mon.sh stop
set -euo pipefail
D=$(dirname "$0")
mkdir -p /var/tmp/mem
case $1 in
  start)
    echo "/var/tmp/mem/sampler.stop.$2" > /var/tmp/mem/sampler.stopfile
    CG=$("$D/eng.sh" cgroup); PID=$("$D/eng.sh" pid)
    sudo nohup env SAMPLER_STOP="/var/tmp/mem/sampler.stop.$2" python3 "$D/sampler.py" "/var/tmp/mem/$2.csv" "$CG" "$PID" 1 > "/var/tmp/mem/$2.sampler.log" 2>&1 < /dev/null &
    sleep 1; echo "sampler started for $2 (pid $PID, $CG)"
    ;;
  stop)
    touch "$(cat /var/tmp/mem/sampler.stopfile)"; sleep 2
    sudo pkill -f "[s]ampler.py" || true
    ;;
esac
