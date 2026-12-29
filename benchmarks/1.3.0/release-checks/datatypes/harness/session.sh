#!/usr/bin/env bash
# on the server VM: the whole session, in order (one engine on the server at a time).
# Needs SRV (the server address the clients use), CLIS (the load-generator VMs), ANNOUNCE_IP (= SRV, for Redis Cluster).
# KiviDB engines: kividb-<version>-tcpus (--threads = every vCPU) and kividb-<version>-def (default worker count).
set -u
cd ~
log() { echo "$(date -u +%T) $*" | tee -a ~/master.log; }
K=kividb-1.3.0-tcpus P=kividb-1.2.2-tcpus D=kividb-1.3.0-def
log "binaries: $(~/bin/kividb-1.3.0 --version) / $(~/bin/kividb-1.2.2 --version)"
bash harness/run-all.sh $K $P $D redis \
  $P:$P-r2 $K:$K-r2 $D:$D-r2 valkey dragonfly \
  $K:$K-r3 $P:$P-r3 $D:$D-r3 redis-cluster kvrocks > ~/run-all.log 2>&1
log "SESSION-DONE"
