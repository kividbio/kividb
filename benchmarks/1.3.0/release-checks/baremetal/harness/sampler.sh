#!/usr/bin/env bash
# sampler.sh <server> <donefile>: once a second, epoch time and the server's total_commands_processed
S=$1 DONE=$2
while [ ! -f "$DONE" ]; do
  t=$(date +%s.%N)
  v=$(redis-cli -h "$S" -p 6379 info stats 2>/dev/null | grep -a total_commands_processed | tr -d '\r')
  echo "$t $v"
  sleep 1
done
