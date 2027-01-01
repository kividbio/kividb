#!/usr/bin/env bash
# Runs the large-batch profile on one filesystem with the unmodified X06 benchmark.
#
#   batch-experiment/run-batch.sh --target /mnt/nvme0/ab-batch-ext4 [more run.sh options]
#
# It checks this package and the benchmark sources against the hashes below, copies the
# benchmark into work/ with batch.tsv as its "targeted" profile, runs linux-bench/run.sh with
# --profile targeted --io direct --repeats 5 --max-gib 64, then checks the results.
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(dirname "$HERE")
WORK=$HERE/work
# harness and linux-bench scripts at e7b09f6d, profiles excluded.
BENCH_SOURCES_SHA256=0a398b19c7c284f254ffe28a4a06c2a50104197a720abc5186e10072b32f840f
# What run.sh records as source_sha256 for the work/ copy.
WORK_SOURCE_SHA256=eaf82ee3912335f2287207b6d4dcc621f24fc0ed249ed9a122932911f271676a

die() { echo "run-batch.sh: $*" >&2; exit 2; }

[ "$(uname -s)" = Linux ] || die "Linux only"
for c in sha256sum python3 cargo; do command -v "$c" >/dev/null || die "$c not found"; done
case " $* " in *" --target "*) ;; *) die "--target is required (a new directory on the filesystem under test)" ;; esac

sources_sha256() {  # dir files...
  (cd "$1" && shift && find "$@" -type f | LC_ALL=C sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
}
BENCH_FILES=(harness/Cargo.toml harness/Cargo.lock harness/src linux-bench/run.sh linux-bench/env.sh linux-bench/summarize.py linux-bench/check-results.py)

(cd "$HERE" && sha256sum --quiet -c SHA256SUMS) || die "package files differ from SHA256SUMS"
[ "$(sources_sha256 "$ROOT" "${BENCH_FILES[@]}")" = "$BENCH_SOURCES_SHA256" ] ||
  die "benchmark sources under $ROOT differ from revision e7b09f6d"

if [ ! -d "$WORK" ]; then
  mkdir -p "$WORK/harness" "$WORK/linux-bench/profiles"
  cp "$ROOT/harness/Cargo.toml" "$ROOT/harness/Cargo.lock" "$WORK/harness/"
  cp -R "$ROOT/harness/src" "$WORK/harness/src"
  cp "$ROOT/linux-bench/run.sh" "$ROOT/linux-bench/env.sh" "$ROOT/linux-bench/summarize.py" \
     "$ROOT/linux-bench/check-results.py" "$WORK/linux-bench/"
  cp "$HERE/batch.tsv" "$WORK/linux-bench/profiles/targeted.tsv"
fi
[ "$(sources_sha256 "$WORK" "${BENCH_FILES[@]}" linux-bench/profiles)" = "$WORK_SOURCE_SHA256" ] ||
  die "$WORK differs from this package; move it aside and rerun"

results_dirs() { find "$WORK/linux-bench/results" -mindepth 1 -maxdepth 1 -type d | LC_ALL=C sort; }
mkdir -p "$WORK/linux-bench/results"
before=$(results_dirs)
"$WORK/linux-bench/run.sh" --profile targeted --io direct --repeats 5 --max-gib 64 "$@"
out=$(comm -13 <(echo "$before") <(results_dirs) | tail -1)
[ -n "$out" ] || die "run.sh produced no results directory"

recorded=$(sed -n 's/^source_sha256=//p' "$out/config.txt")
[ "$recorded" = "$WORK_SOURCE_SHA256" ] || echo "WARNING: $out/config.txt records source_sha256=$recorded" >&2
status=0
python3 -I "$WORK/linux-bench/check-results.py" "$out" | tee "$out.check.txt" || status=$?
echo
echo "check-results exit status: $status (0 ok, 1 incomplete or invalid, 2 runs to rerun)"
echo "Please send back: $out.tar.gz, $out.tar.gz.sha256 and $out.check.txt"
