#!/bin/bash
# Runs the two bytes-per-key cells of the warefeats/kv-stores harness (pinned a324d29), unchanged, as its
# .github/workflows/kv-bench-cloud.yml "Run benchmark" step does, with ssh to the engine VM in place of AWS SSM.
# Client-side.
#   warefeats.sh <engine-ip> <memtier-threads> <smoke|full> <variant...>
# Variants: kividb-1.2.2 kividb-1.3.0 (anything after a further dash is a rerun label, e.g. kividb-1.2.2-run2).
# Per variant: a fresh engine for the ASCII memory-load cell, then another fresh engine for the random-bytes
# memory-load-random cell. The throughput cells of the warefeats matrix are not run. The engine compose files are
# warefeats' own (compose/cloud-*.yml); only the KiviDB image is swapped per variant. Every engine is a new
# compose project (stopped at the end, never removed).
set -uo pipefail
ENGINE_IP=$1; MEMTIER_THREADS=$2; MATRIX=$3; shift 3
VARIANTS="$*"
OUT=/var/tmp/wf; mkdir -p $OUT
ENG="ssh -i $HOME/.ssh/id_mem -o StrictHostKeyChecking=no -o ServerAliveInterval=30 azureuser@$ENGINE_IP"
SMOKE_FLAG=""; [ "$MATRIX" = smoke ] && SMOKE_FLAG="--smoke"
OLD_IMG=$($ENG cat /var/tmp/kividb-1.2.2-image)
NEW_IMG=$($ENG cat /var/tmp/kividb-1.3.0-image)
ENGINE_THREADS=$($ENG nproc)

for V in $VARIANTS; do
  case $V in
    kividb-1.2.2*) ENGINE=kividb; IMG=$OLD_IMG ;;
    kividb-1.3.0*) ENGINE=kividb; IMG=$NEW_IMG ;;
    *) echo "unknown variant $V" >&2; exit 2 ;;
  esac
  COMPOSE="-f compose/docker-compose.${ENGINE}.yml -f compose/cloud-overlay.yml -f compose/cloud-${ENGINE}.yml"
  $ENG "printf 'services:\n  engine:\n    image: %s\n' '$IMG' > /opt/bench/compose/variant-$V.yml"
  COMPOSE="$COMPOSE -f compose/variant-$V.yml"
  PROJ=""
  engine_up() { PROJ="kv-$ENGINE-$(date +%s)"; $ENG "cd /opt/bench && sudo ENGINE_THREADS=$ENGINE_THREADS docker compose $COMPOSE -p $PROJ up -d engine --wait --wait-timeout 120"; }
  engine_down() {
    $ENG "cd /opt/bench && sudo docker compose $COMPOSE -p $PROJ logs --no-color engine" > $OUT/$V-$1-engine.log 2>&1
    $ENG "cd /opt/bench && sudo docker compose $COMPOSE -p $PROJ stop" || true
  }
  show_start() {
    $ENG "cd /opt/bench && for i in \$(seq 1 60); do redis-cli -p 6379 ping 2>/dev/null | grep -q PONG && break; sleep 1; done; sudo ENGINE_THREADS=$ENGINE_THREADS docker compose $COMPOSE -p $PROJ config | grep -E 'image:|seccomp|memlock|proactor' ; sudo docker compose $COMPOSE -p $PROJ logs --no-color engine | head -n 80; redis-cli -p 6379 INFO server | head -n 30" > $OUT/$V-$1-startup.log 2>&1
  }
  client_run() {
    (cd /opt/bench && ENGINE_HOST=$ENGINE_IP CLOUD_MODE=1 ENGINE_IMAGE=$IMG MEMTIER_THREADS=$MEMTIER_THREADS \
      MEMTIER_IMAGE=ghcr.io/warefeats/memtier-benchmark:2.5.1 \
      /usr/local/bin/bun run src/run.ts --engine=$ENGINE $SMOKE_FLAG --resume --output=$OUT/$V.json "$@")
  }
  echo "=== $V ($IMG) $(date -u +%FT%TZ) ==="
  engine_up; show_start memory-load
  client_run --workload=memory-load
  engine_down memory-load
  echo "--- $V random-bytes memory cell $(date -u +%FT%TZ) ---"
  engine_up; show_start random
  client_run --workload=memory-load-random
  engine_down random
done
echo "ALL DONE $(date -u +%FT%TZ)"
