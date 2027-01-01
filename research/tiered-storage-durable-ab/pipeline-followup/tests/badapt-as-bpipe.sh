#!/bin/bash
# Runs $ADAPTIVE_BENCH with --contract badapt wherever it is asked for bpipe, so the published crash
# tests (../pipeline-experiment/tests/crash-run.sh) exercise adaptive group sync unchanged.
args=()
for a in "$@"; do
  [ "$a" = bpipe ] && a=badapt
  args+=("$a")
done
exec "${ADAPTIVE_BENCH:?set ADAPTIVE_BENCH to the adaptive bench}" "${args[@]}"
