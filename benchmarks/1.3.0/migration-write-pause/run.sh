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
# With STORM="NAME ...", also runs the multi-key load STORM_REPS times (default
# 3): 256 lists of 1 MB in the slot, clients LMOVE between them at RATE a
# second (default 10000) for at most STORM_S seconds (default 60), and the
# destination must hold every element once. One line per run (and the
# source's capture log line) in results/storm-NAME.txt.
#
# Environment: TYPES (default "hash set zset plist list string"), REPS
# (default 3), MB (default 1024), PYTHON (default python3, with redis-py),
# OUT (default ./results), DIR (scratch space, default /tmp/migpause).
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
out=${OUT:-$here/results}
types=${TYPES-"hash set zset plist list string"}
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

if [ -n "${STORM:-}" ]; then
    for spec in "$@"; do
        name=${spec%%=*}
        case " $STORM " in *" $name "*) ;; *) continue ;; esac
        for rep in $(seq 1 "${STORM_REPS:-3}"); do
            "$py" "$here/harness.py" storm --bin "${spec#*=}" --rate "${RATE:-10000}" \
                --storm-s "${STORM_S:-60}" --seed "$rep" --dir "$dir" \
                | sed "s/^/build=$name rep=$rep /" | tee -a "$out/storm-$name.txt" || true
        done
    done
fi
