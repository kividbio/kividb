#!/usr/bin/env bash
# Vector phases, on the load generator.
#
#   vector.sh suite   redis/vector-db-benchmark (the vector suite's two pins and
#                     engines-files, setup_client.sh), every engine with FT.SEARCH
#   vector.sh vset    VADD / VSIM (vset_bench.py) on glove-100, every engine with vector sets
#
# Engines start with start-server.sh on cores 0-31, port 6379. Redis and the
# Valkey bundle get the search-module flags in ~/h/redis-search-args.txt and
# ~/h/valkey-search-args.txt (written on the server at setup, recorded).
set -uo pipefail
SRV=${SRV:?}
KEY=${KEY:-$HOME/.ssh/bench}
H=$HOME/h
R=$HOME/results
SSH=(ssh -i "$KEY" -o StrictHostKeyChecking=no -o UserKnownHostsFile=/dev/null -o ConnectTimeout=15 -o ServerAliveInterval=15 -o LogLevel=ERROR)
srv() { "${SSH[@]}" "ubuntu@$SRV" "$@"; }
log() { echo "[$(date -u +%FT%TZ)] $*" | tee -a "$R/session.log"; }
mkdir -p "$R"

start_v() { # kividb|redis|valkey|dragonfly|garnet
  local env engine
  case $1 in
    kividb) engine=kividb env="THREADS=32" ;;
    redis) engine=redis env="IO_THREADS=8 EXTRA_ARGS='$(srv cat $H/redis-search-args.txt)'" ;;
    valkey) engine=valkey-bundle env="IO_THREADS=8 EXTRA_ARGS='$(srv cat $H/valkey-search-args.txt)'" ;;
    dragonfly) engine=dragonfly env="THREADS=32" ;;
    garnet) engine=garnet env="EXTRA_ARGS='--enable-vector-set-preview'" ;;
  esac
  log "vector start $1: CORES=32 $env $engine"
  srv "CORES=32 $env $H/start-server.sh $engine 2>&1 | tail -4" | tee -a "$R/session.log"
}

suite() {
  local datasets=(${DATASETS:-glove-25-angular dbpedia-openai-100K-1536-angular h-and-m-2048-angular-filters})
  local engines=(${ENGINES:-kividb redis valkey dragonfly})
  local i=0
  for ds in "${datasets[@]}"; do
    local list=("${engines[@]}")
    if [ $((i % 2)) = 1 ]; then list=(); for ((j=${#engines[@]}-1; j>=0; j--)); do list+=("${engines[j]}"); done; fi
    i=$((i + 1))
    for e in "${list[@]}"; do
      local te=$e   # the tool has an engine of its own for each, valkey included
      local d=$R/vector/$e/$ds; mkdir -p "$d"
      start_v "$e" || continue
      srv "rm -f ~/vstop; nohup $H/rss.sh sample ~/vmem-$e-$ds.csv ~/vstop > /dev/null 2>&1 < /dev/null &"
      sleep 3
      local dir args
      if [ "$ds" = glove-25-angular ]; then dir=~/vdb; args="--engines-file $te-engine.json --parallels 100"
      else dir=~/vdbx; args="--engines-file $te-engine.json --engines $te-m16-ef128"; fi
      cd "$dir" || continue
      [ -d results ] && mv results "results-before-$e-$ds-$(date +%s)"
      nohup mpstat 1 > "$d/client-mpstat.txt" 2>&1 &
      local mp=$!
      echo "$(date +%s.%N | cut -c1-14) RUN ./vector-db-benchmark --host $SRV $args --datasets $ds --skip-if-exists false" > "$d/tool.log"
      KIVIDB_PORT=6379 REDIS_PORT=6379 VALKEY_PORT=6379 DRAGONFLY_PORT=6379 timeout 5400 ./vector-db-benchmark \
        --host "$SRV" $args --datasets "$ds" --skip-if-exists false 2>&1 \
        | while IFS= read -r l; do echo "$(date +%s.%N | cut -c1-14) $l"; done >> "$d/tool.log"
      echo "$(date +%s.%N | cut -c1-14) EXIT ${PIPESTATUS[0]}" >> "$d/tool.log"
      kill $mp 2>/dev/null
      cp -r results "$d/results" 2>/dev/null
      srv "touch ~/vstop"; sleep 1
      srv "cat ~/vmem-$e-$ds.csv" > "$d/mem.csv"
      log "vector $ds $e: $(tail -1 "$d/tool.log")"
    done
  done
  srv "$H/stop-server.sh" > /dev/null; log "vector suite done"
}

vset() {
  local data=${VSET_DATA:-$HOME/data/glove-100-angular.hdf5}
  mkdir -p "$(dirname "$data")" "$R/vset"
  [ -f "$data" ] || curl -fsSL http://ann-benchmarks.com/glove-100-angular.hdf5 -o "$data"
  for e in ${VSET:-kividb redis garnet}; do
    local opts="Q8"
    [ "$e" = garnet ] && opts="Q8 XDISTANCE_METRIC COSINE"
    start_v "$e" || continue
    srv "rm -f ~/vstop; nohup $H/rss.sh sample ~/vsmem-$e.csv ~/vstop > /dev/null 2>&1 < /dev/null &"
    ~/venv/bin/python "$H/vset_bench.py" --host "$SRV" --port 6379 --label "$e" --hdf5 "$data" \
      --n "${VSET_N:-100000}" --nq 1000 --vadd-opts "$opts" --load-clients 8 --procs 16 \
      --clients 1,16,100 --ef "${VSET_EF:-default,200,400}" --duration 10 \
      --out "$R/vset/$e.json" 2>&1 | tee "$R/vset/$e.log" | tee -a "$R/session.log"
    srv "touch ~/vstop"; sleep 1
    srv "cat ~/vsmem-$e.csv" > "$R/vset/$e-mem.csv"
  done
  srv "$H/stop-server.sh" > /dev/null; log "vset done"
}

"$1"
