#!/usr/bin/env bash
# CI entry point for this harness (the contract is in benchmarks/README.md).
#   ci.sh setup DIR              clone mhenrixon/sidekiq-unique-jobs at v8.1.0 and bundle install it with the gems of Gemfile.lock, in the pinned Ruby image
#   ci.sh run DIR PORT OUT.xml   its rspec suite against 127.0.0.1:6379, as JUnit XML
# sidekiq-unique-jobs 8.1.0 with Sidekiq 8.1.7; its whole rspec suite (about 1,070 examples).
# Gemfile.lock fixes every gem's version: Sidekiq 8.1.8 refuses the suite's second
# `config.redis=` assignment, so the suite must not float to the newest Sidekiq.
# The suite hardcodes localhost:6379 in places, so it runs with host networking on port 6379
# (benchmarks/ci/ruby.sh). Needs Docker. The checks that fail on Redis too (environment) are
# compared as they are: only a check that passes on Redis and fails on KiviDB fails the job.
# A run in which fewer than MIN_PASSING examples pass leaves no results, on either server: the suite
# did not load, and comparing two empty runs would show nothing.
set -euo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=../ci/ruby.sh
. "$here/../ci/ruby.sh"
MIN_PASSING=900
cmd=${1:-} dir=${2:-}
case $cmd in
  setup) ruby_setup "$dir" mhenrixon/sidekiq-unique-jobs v8.1.0 "$here/Gemfile.lock" ;;
  run)
    ruby_run "$dir" "$3" "$4" spec
    # <testsuite tests="N" skipped="S" failures="F" errors="E" ...>
    suite=$(grep -o -m1 '<testsuite [^>]*>' "$4")
    attr() { sed -n "s/.* $1=\"\([0-9]*\)\".*/\1/p" <<<"$suite"; }
    passing=$(($(attr tests) - $(attr skipped) - $(attr failures) - $(attr errors)))
    if [ "$passing" -lt "$MIN_PASSING" ]; then
      echo "sidekiq-unique-jobs: only $passing examples passed (at least $MIN_PASSING expected): the suite did not run" >&2
      rm -f "$4"
      exit 1
    fi
    ;;
  *) echo "usage: ci.sh setup DIR | ci.sh run DIR PORT OUT.xml" >&2; exit 2 ;;
esac
