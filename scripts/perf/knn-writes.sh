#!/usr/bin/env bash
# One paced writer of vectors beside KNN searchers, on each server in turn.
#
#   scripts/perf/knn-writes.sh OUT SERVER...
#
# SERVER is a kividb binary, or `redis` (the redis:8.12 image, in Docker). The
# server has cpus 0-3 (4 threads; Redis 4 I/O threads and 4 search workers),
# the load cpus 4-7: an 8-CPU Linux machine. Persistence is off.
#
#   DOCS=50000 DIM=1536 SHAPES="all kb file" SEARCHERS="8 32" RATES="0 500"
#   SECS=10 REPS=3 WRITE=new ARGS="" (extra arguments for kividb)
#   SERVER_CPUS=0-3 THREADS=4 LOAD_CPUS=4-7 PER=100 (documents a `file`)
#   WRITERS=1 (connections that write, each at RATES; 100000: with no pace)
#   ROWS="4:kb:8:100000 ..." (writers:filter:searchers:rate, instead of every
#   combination of SHAPES, SEARCHERS and RATES)
#
# A server is loaded once for each repetition, and the servers take turns.
# What each line says: scripts/perf/knn-writes.c.
#
# A semantic cache on 2 cores (WRITE=cache, FLAT):
#   ALGO=FLAT WRITE=cache PER=1000 DOCS=100000 SERVER_CPUS=0,2 THREADS=2 \
#     ARGS='--io-model tokio' ROWS='64:file:64:8 64:file:64:32' knn-writes.sh OUT SERVER...
set -eu
here=$(cd "$(dirname "$0")" && pwd)
out=${1:?usage: knn-writes.sh OUT SERVER...}
shift
mkdir -p "$out"
port=7391
cpus=${SERVER_CPUS:-0-3} threads=${THREADS:-4}
docs=${DOCS:-50000} dim=${DIM:-1536}
bench=$out/knn-writes
cc -O3 -march=native -o "$bench" "$here/knn-writes.c" -lpthread -lm
# What the server took to run a command, on average (INFO commandstats).
ran() {
    redis-cli -p "$port" info commandstats | tr -d '\r' |
        sed -n "s/^cmdstat_$1:.*usec_per_call=\([0-9]*\).*/$1 \1/Ip"
}
load() { taskset -c "${LOAD_CPUS:-4-7}" "$bench" "$port" "$@"; }

rows=${ROWS:-}
if [ -z "$rows" ]; then
    for shape in ${SHAPES:-all kb file}; do
        for n in ${SEARCHERS:-8 32}; do
            for rate in ${RATES:-0 500}; do rows="$rows ${WRITERS:-1}:$shape:$n:$rate"; done
        done
    done
fi

for rep in $(seq "${REPS:-3}"); do
    for server in "$@"; do
        name=$(basename "$server")
        if [ "$server" = redis ]; then
            docker run -d --name "knnw-$$-$rep" --network host --cpuset-cpus "$cpus" redis:8.12 \
                redis-server --port "$port" --save "" --appendonly no --io-threads "$threads" \
                --search-workers "$threads" --protected-mode no >/dev/null
        else
            data=$(mktemp -d "$out/data-XXXXXX")
            # shellcheck disable=SC2086
            taskset -c "$cpus" "$server" --port "$port" --threads "$threads" --dir "$data" \
                ${ARGS:-} >"$out/$name-$rep.log" 2>&1 &
            pid=$!
        fi
        for _ in $(seq 100); do
            redis-cli -p "$port" ping 2>/dev/null | grep -q PONG && break
            sleep 0.1
        done
        load load "$docs" "$dim" "${ALGO:-HNSW}" | sed "s/^/$name $rep /" | tee -a "$out/results.txt"
        for row in $rows; do
            IFS=: read -r w shape n rate <<<"$row"
            sleep 2 # what the run before left to do in the background
            redis-cli -p "$port" config resetstat >/dev/null
            line=$(WRITERS=$w load run "$shape" "$n" "$rate" "${SECS:-10}" "$dim" "$docs" "${WRITE:-new}")
            echo "$name $rep $line | ran $(ran hset) $(ran ft.search) us" |
                tee -a "$out/results.txt"
        done
        if [ "$server" = redis ]; then
            docker stop "knnw-$$-$rep" >/dev/null
        else
            kill "$pid"
            wait "$pid" || true
        fi
    done
done
