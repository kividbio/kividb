#!/usr/bin/env bash
# Client write pause of an atomic slot migration, per data type.
#
#   bash run.sh NAME=PATH/TO/kividb [NAME=PATH ...]
#
# For each build and data type: two nodes on this host, about 1 GB in one
# slot, the slot moved with CLUSTER MIGRATION IMPORT while a client sends SETs
# to an unrelated key on the source. One line per run in results/pause-NAME.txt.
#
# With CHECK=NAME (one of the builds), also runs the consistency check SEEDS
# times (default 20): clients write to keys inside the moving slot throughout,
# and every key on the destination is compared with a model of the
# acknowledged writes. One line per seed in results/check-NAME.txt.
#
# Environment: TYPES (default "hash set zset plist list string"), REPS
# (default 3), MB (default 1024), PYTHON (default python3, with redis-py),
# OUT (default ./results), DIR (scratch space, default /tmp/migpause).
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
out=${OUT:-$here/results}
types=${TYPES:-"hash set zset plist list string"}
reps=${REPS:-3}
mb=${MB:-1024}
py=${PYTHON:-python3}
dir=${DIR:-/tmp/migpause}
mkdir -p "$out"

for spec in "$@"; do
    name=${spec%%=*}
    bin=${spec#*=}
    for type in $types; do
        for rep in $(seq 1 "$reps"); do
            line=$("$py" "$here/harness.py" pause --bin "$bin" --type "$type" --mb "$mb" --dir "$dir")
            echo "build=$name rep=$rep $line" | tee -a "$out/pause-$name.txt"
        done
    done
done

if [ -n "${CHECK:-}" ]; then
    bin=""
    for spec in "$@"; do
        [ "${spec%%=*}" = "$CHECK" ] && bin=${spec#*=}
    done
    [ -n "$bin" ] || { echo "CHECK=$CHECK is not one of the builds" >&2; exit 2; }
    for seed in $(seq 1 "${SEEDS:-20}"); do
        "$py" "$here/harness.py" check --bin "$bin" --seed "$seed" --dir "$dir" \
            | sed "s/^/build=$CHECK /" | tee -a "$out/check-$CHECK.txt" || true
    done
fi
