#!/usr/bin/env bash
# Runs on the CLIENT: the 1.3.0 session, three configurations in one go.
#   kividb-130     1.3.0, default workers (30 on 32 CPUs)
#   kividb-130t32  1.3.0, --threads 32
#   kividb-122     1.2.2, default workers (30)
# Three full passes over four datasets, the build order differs in every pass; pass 3 lingers 45 s after the
# tool's delete (memory after delete); then the MEMORY PURGE run on 1.3.0 default and 1.2.2.
# Usage: SERVER_IP=<server> bash run_all_three.sh
set -u
SERVER_IP=${SERVER_IP:?}
SSH="ssh -o StrictHostKeyChecking=no ${VM_USER:-azureuser}@$SERVER_IP"
DS="h-and-m-2048-angular-filters dbpedia-openai-100K-1536-angular glove-25-angular dbpedia-openai-1M-1536-angular"
export SERVER_IP DATASETS="$DS"
$SSH 'echo 0 > ~/linger'
PASS=p1 MODE=full ENGINES="kividb-130 kividb-130t32 kividb-122" bash ~/run_suite.sh
PASS=p2 MODE=full ENGINES="kividb-122 kividb-130t32 kividb-130" bash ~/run_suite.sh
$SSH 'echo 45 > ~/linger'
PASS=p3 MODE=full ENGINES="kividb-130t32 kividb-122 kividb-130" bash ~/run_suite.sh
$SSH 'echo 0 > ~/linger'
ENGINE=kividb-130 bash ~/purge_test.sh
ENGINE=kividb-122 bash ~/purge_test.sh
echo ALL-DONE > ~/out/ALL-DONE
