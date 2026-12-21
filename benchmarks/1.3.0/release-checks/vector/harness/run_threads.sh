#!/usr/bin/env bash
# Runs on the CLIENT. Three configurations in one session, two passes, alternating order:
#   kividb-130 (1.3.0, default threads), kividb-130t32 (1.3.0 --threads 32), kividb-122 (1.2.2, default).
# 100-client rows (and 16 clients for h-and-m); search points are cut down in the engine files.
set -u
SERVER_IP=${SERVER_IP:?}
DS="h-and-m-2048-angular-filters dbpedia-openai-100K-1536-angular glove-25-angular"
export SERVER_IP DATASETS="$DS"
ssh -o StrictHostKeyChecking=no azureuser@$SERVER_IP 'echo 0 > ~/linger'
PASS=t1 MODE=full ENGINES="kividb-130 kividb-130t32 kividb-122" bash ~/run_suite.sh
PASS=t2 MODE=full ENGINES="kividb-122 kividb-130t32 kividb-130" bash ~/run_suite.sh
echo ALL-DONE > ~/out/ALL-DONE
