#!/usr/bin/env bash
# Inside a node container: install the BullMQ soak's dependencies (cached on
# /src) and run it. Environment is passed through to soak.mjs. BULLMQ_TAG is the
# release benchmarks/bullmq-compat/version.sh pins (run.sh passes it), so the soak and
# the suites run the same BullMQ.
set -euo pipefail
V=${BULLMQ_TAG:?set BULLMQ_TAG: run.sh passes it from benchmarks/bullmq-compat/version.sh}
V=${V#v}
W=/src/soak-bullmq
mkdir -p "$W"
cp /h/soak/bullmq/soak.mjs /h/soak/bullmq/package.json "$W/"
cd "$W"
if [ ! -d node_modules/bullmq ] || ! grep -q "\"version\": \"$V\"" node_modules/bullmq/package.json; then
  npm install --no-audit --no-fund --loglevel=error "bullmq@$V" > /dev/null
fi
exec node soak.mjs
