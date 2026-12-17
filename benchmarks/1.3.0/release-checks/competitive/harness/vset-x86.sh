#!/usr/bin/env bash
# On the x86 load generator: VADD / VSIM on glove-100 (cosine), KiviDB 1.3.0,
# Redis 8.12.2 and Garnet v2.2.15 (vector-set preview), one at a time on the
# x86 server (all 32 vCPUs), every set Q8 (the default of Redis and Garnet).
#   SRV=<server private> vset-x86.sh
set -uo pipefail
SRV=${SRV:?}
KEY=$HOME/.ssh/bench
H=$HOME/h
R=$HOME/results/vset
SSH=(ssh -i "$KEY" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=15 -o LogLevel=ERROR)
srv() { "${SSH[@]}" "ubuntu@$SRV" "$@"; }
mkdir -p "$R" ~/data
data=~/data/glove-100-angular.hdf5
[ -f "$data" ] || curl -fsSL http://ann-benchmarks.com/glove-100-angular.hdf5 -o "$data"
sha256sum "$data" > "$R/dataset.sha256"
for n in ${SIZES:-100000 1000000}; do
  for e in ${ENGINES:-kividb redis garnet}; do
    case $e in
      kividb) env="THREADS=32"; opts="Q8" ;;
      redis) env="IO_THREADS=8"; opts="Q8" ;;
      garnet) env="EXTRA_ARGS='--enable-vector-set-preview'"; opts="Q8 XDISTANCE_METRIC COSINE" ;;
    esac
    srv "$env $H/start-server.sh $e 2>&1 | tail -3" | tee -a "$R/run.log"
    srv "rm -f ~/vstop; nohup $H/rss.sh sample ~/vsmem-$e-$n.csv ~/vstop > /dev/null 2>&1 < /dev/null &"
    ~/venv/bin/python "$H/vset_bench.py" --host "$SRV" --port 6379 --label "$e" --hdf5 "$data" \
      --n "$n" --nq 1000 --vadd-opts "$opts" --load-clients 8 --procs 16 \
      --clients 1,16,100 --ef "${EF:-default,200,400}" --duration 10 \
      --out "$R/$e-n$n.json" 2>&1 | tee "$R/$e-n$n.log" | tee -a "$R/run.log"
    srv "$H/rss.sh" > "$R/$e-n$n-rss-end.txt"
    srv "touch ~/vstop"; sleep 1
    srv "cat ~/vsmem-$e-$n.csv" > "$R/$e-n$n-mem.csv"
  done
done
srv "$H/stop-server.sh; cat ~/logs/launch.log" > "$R/launch.log"
echo VSET-DONE | tee -a "$R/run.log"
