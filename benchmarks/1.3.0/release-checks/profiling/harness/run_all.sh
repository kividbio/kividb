#!/usr/bin/env bash
# run_all.sh: every engine, three rounds, order alternating between rounds.
# KiviDB 1.3.0 and 1.2.2 are the published release binaries (~/bin/kividb-1.3.0, ~/bin/kividb-1.2.2),
# once with --threads 16 (every core of the server) and once with the default worker count.
# Output: ~/out/profiling/<engine>-r<round>/
set -u
HERE=$(cd "$(dirname "$0")" && pwd)
ulimit -n 65535
for r in 1 2 3; do
  case $r in
    1) order="kividb-1.3.0-t16 kividb-1.3.0 kividb-1.2.2-t16 kividb-1.2.2 redis" ;;
    2) order="redis kividb-1.2.2 kividb-1.2.2-t16 kividb-1.3.0 kividb-1.3.0-t16" ;;
    3) order="kividb-1.2.2-t16 kividb-1.3.0-t16 redis kividb-1.3.0 kividb-1.2.2" ;;
  esac
  for e in $order; do
    RUN=$e-r$r bash "$HERE/profile.sh" "$e" || echo "FAILED $e r$r"
  done
done
echo ALL-DONE
