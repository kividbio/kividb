#!/usr/bin/env bash
# Wall-clock cross-check of walks of a large sorted set's index (see
# README.md, "Walks of a large set"): one set `z` of SIZE members
# `m:<12-digit i>` at score i, and one geo set `g` of as many points; then
# redis-benchmark (its __rand_int__ is a 12-digit number below SIZE) runs
# each command at pipeline 16, ROUNDS rounds, the builds alternating.
#
#   walks.sh OUT label=/path/to/kividb ...
#
# The server runs on CPUs $SRV_CPUS with --threads 2; redis-benchmark on
# $CLI_CPUS.
set -u
OUT=${1:?out dir}; shift
PORT=${PORT:-7400}
SRV_CPUS=${SRV_CPUS:-0,1} CLI_CPUS=${CLI_CPUS:-2,3}
ROUNDS=${ROUNDS:-3} SIZES=${SIZES:-"10000 1000000"} REQS=${REQS:-2000000}
mkdir -p "$OUT"
DIR=$(mktemp -d)
R() { redis-cli -p "$PORT" "$@"; }

up() {
  (cd "$DIR" && setsid -f taskset -c "$SRV_CPUS" "$1" --port "$PORT" --threads 2 \
    --dir "$DIR" --loglevel warning > "$DIR/log" 2>&1 < /dev/null)
  for _ in $(seq 100); do R ping 2> /dev/null | grep -q PONG && break; sleep 0.1; done
  R config set save "" > /dev/null
}

down() {
  R shutdown nosave > /dev/null 2>&1
  for _ in $(seq 100); do R ping > /dev/null 2>&1 || break; sleep 0.1; done
  sleep 0.5
}

load() { # size
  awk -v size="$1" 'BEGIN {
    side = sqrt(size) / 100; srand(1)
    for (i = 0; i < size; i += 1000) {
      hi = (i + 1000 < size) ? i + 1000 : size
      printf "*%d\r\n$4\r\nZADD\r\n$1\r\nz\r\n", 2 * (hi - i) + 2
      for (j = i; j < hi; j++) { s = sprintf("%d", j); m = sprintf("m:%012d", j)
        printf "$%d\r\n%s\r\n$%d\r\n%s\r\n", length(s), s, length(m), m }
      printf "*%d\r\n$6\r\nGEOADD\r\n$1\r\ng\r\n", 3 * (hi - i) + 2
      for (j = i; j < hi; j++) { x = sprintf("%.6f", side * rand()); y = sprintf("%.6f", side * rand())
        m = sprintf("m:%012d", j)
        printf "$%d\r\n%s\r\n$%d\r\n%s\r\n$%d\r\n%s\r\n", length(x), x, length(y), y, length(m), m }
    }
  }' | R --pipe > /dev/null
}

echo "round,build,size,command,rps" > "$OUT/walks.csv"
for round in $(seq "$ROUNDS"); do
  for b in "$@"; do
    label=${b%%=*} bin=${b#*=}
    for size in $SIZES; do
      up "$bin"
      load "$size"
      [ "$(R zcard z)" = "$size" ] || echo "WARN zcard $(R zcard z)" >&2
      while read -r name cmd; do
        # shellcheck disable=SC2086
        rps=$(taskset -c "$CLI_CPUS" redis-benchmark -p "$PORT" -c 50 -P 16 -n "$REQS" -r "$size" -q --csv $cmd \
          | tail -1 | awk -F'"' '{print $4}')
        echo "$round,$label,$size,$name,$rps" | tee -a "$OUT/walks.csv"
      done << 'EOF'
ZRANK ZRANK z m:__rand_int__
ZRANGEBYSCORE-10 ZRANGEBYSCORE z __rand_int__ +inf LIMIT 0 10
ZRANGEBYSCORE-100 ZRANGEBYSCORE z __rand_int__ +inf LIMIT 0 100
ZREVRANGEBYSCORE-10 ZREVRANGEBYSCORE z __rand_int__ -inf LIMIT 0 10
ZRANGE-BYSCORE-10 ZRANGE z __rand_int__ +inf BYSCORE LIMIT 0 10
GEOSEARCH GEOSEARCH g FROMMEMBER m:__rand_int__ BYRADIUS 5 km ASC COUNT 10
EOF
      down
    done
  done
done
