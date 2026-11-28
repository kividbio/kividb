#!/usr/bin/env bash
# CI entry point for this harness (the contract is in benchmarks/README.md).
#   ci.sh setup DIR              fetch taskforcesh/bullmq at the commit in version.sh, install it from
#                                its own yarn.lock and build it, in the pinned Node image
#   ci.sh run DIR PORT OUT.xml   its vitest suite against 127.0.0.1:6379, as JUnit XML
# BullMQ's own suite in its default config (vitest.config.ts): the adapter-agnostic tests on
# ioredis, about 1,130 of them, which is also all that BullMQ's Valkey CI job runs. The
# ioredis-only config (vitest.ioredis.config.ts) is left out: one of its files needs a cluster,
# and its relay test expects a version check BullMQ makes only for servers it reads as Redis,
# which since #1039 KiviDB's INFO is not (BullMQ reads valkey_version, 9.0.1). Node is the LTS
# BullMQ's CI uses. The suite connects to localhost:6379 in places, so it runs with host
# networking on port 6379. Needs Docker, git and python3.
# postprocess.py reports the tests not-compared.txt lists as skipped on both servers, with its
# reason, and numbers the tests BullMQ gives the same name; the JUnit as vitest wrote it is kept
# next to OUT.xml as OUT.raw.xml.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=version.sh
. "$here/version.sh"
NODE_IMAGE=${NODE_IMAGE:-node:26.13.1-slim@sha256:abe7e5a82b61a8ef67b315b85497c9e65173387ccf2f4a029248184b8e020be5}
# BullMQ's packageManager. The Node 26 image has no yarn (nor corepack), so it is installed
# into DIR/tools from npm.
YARN_VERSION=1.22.22

_node() {
  local dir=$1
  shift
  docker run --rm --network host --user "$(id -u):$(id -g)" \
    -e HOME=/tmp -e CI=true -e HUSKY=0 -e YARN_CACHE_FOLDER=/work/yarn-cache \
    -v "$dir":/work -w /work/src "$NODE_IMAGE" "$@"
}

setup() {
  local dir=$1
  rm -rf "$dir/src" "$dir/tools" "$dir/yarn-cache"
  mkdir -p "$dir/src"
  git -C "$dir/src" init -q
  git -C "$dir/src" fetch -q --depth 1 https://github.com/taskforcesh/bullmq.git "$BULLMQ_COMMIT"
  git -C "$dir/src" -c advice.detachedHead=false checkout -q FETCH_HEAD
  [ "$(git -C "$dir/src" rev-parse HEAD)" = "$BULLMQ_COMMIT" ] || return 1
  docker pull -q "$NODE_IMAGE" >/dev/null
  _node "$dir" npm install --silent --no-audit --no-fund --prefix /work/tools "yarn@$YARN_VERSION"
  _node "$dir" /work/tools/node_modules/.bin/yarn install --frozen-lockfile --non-interactive
  # The build generates the script modules the tests load (`yarn test` would regenerate them for
  # each server), and the child-pool tests run the built dist/ in child processes.
  _node "$dir" /work/tools/node_modules/.bin/yarn build
}

# run DIR PORT OUT: the suite hardcodes port 6379 in places.
run() {
  local dir=$1 port=$2 out=$3
  if [ "$port" != 6379 ]; then
    echo "the suite expects the server on port 6379, not $port" >&2
    return 2
  fi
  rm -f "$dir/junit.xml" "$out" "${out%.xml}.raw.xml"
  _node "$dir" node_modules/.bin/vitest run --no-file-parallelism \
    --reporter=dot --reporter=junit --outputFile.junit=/work/junit.xml || true
  test -s "$dir/junit.xml" || return 1
  cp "$dir/junit.xml" "${out%.xml}.raw.xml"
  python3 "$here/postprocess.py" "$here/not-compared.txt" "$dir/junit.xml" "$out"
}

cmd=${1:-}
case $cmd in
  setup) setup "$2" ;;
  run) run "$2" "$3" "$4" ;;
  *) echo "usage: ci.sh setup DIR | ci.sh run DIR PORT OUT.xml" >&2; exit 2 ;;
esac
