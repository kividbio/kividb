#!/usr/bin/env bash
# Runs a group-commit profile on one filesystem with this package's revision of the X06 benchmark.
#
#   pipeline-experiment/run-pipeline.sh --profile matrix|factors --target /mnt/nvme0/ab-pipe-ext4 [more run.sh options]
#
# It checks this package and the published benchmark sources against the hashes below, builds
# work/<profile>/ from those sources with this package's three revised files and the profile as
# "targeted", runs linux-bench/run.sh --profile targeted --io direct --repeats 5 --max-gib 64, refuses
# results whose recorded source hash or benchmark binary differs, and checks them.
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
ROOT=$(dirname "$HERE")
# The published harness and linux-bench scripts at e7b09f6d, profiles excluded.
BENCH_SOURCES_SHA256=0a398b19c7c284f254ffe28a4a06c2a50104197a720abc5186e10072b32f840f
# What run.sh records as source_sha256 for each work/ copy.
MATRIX_SOURCE_SHA256=616628cbfc41aa8d61019d4aa21449088ae133b23135bfaa4228fdcda821e0a8
FACTORS_SOURCE_SHA256=b82486945eb96ad54a45ea8a978c56d34a7b03e4b46cab65917e08d1a4594940

die() { echo "run-pipeline.sh: $*" >&2; exit 2; }

[ "$(uname -s)" = Linux ] || die "Linux only"
for c in sha256sum python3 cargo; do command -v "$c" >/dev/null || die "$c not found"; done
[ "${1:-}" = --profile ] && [ $# -ge 2 ] || die "usage: run-pipeline.sh --profile matrix|factors --target DIR [run.sh options]"
PROFILE=$2
shift 2
case "$PROFILE" in
  matrix) EXPECTED=$MATRIX_SOURCE_SHA256 ;;
  factors) EXPECTED=$FACTORS_SOURCE_SHA256 ;;
  *) die "--profile must be matrix or factors" ;;
esac
case " $* " in *" --target "*) ;; *) die "--target is required (a new directory on the filesystem under test)" ;; esac

sources_sha256() {  # dir files...
  (cd "$1" && shift && find "$@" -type f | LC_ALL=C sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
}
BENCH_FILES=(harness/Cargo.toml harness/Cargo.lock harness/src linux-bench/run.sh linux-bench/env.sh linux-bench/summarize.py linux-bench/check-results.py)

(cd "$HERE" && sha256sum --quiet -c SHA256SUMS) || die "package files differ from SHA256SUMS"
[ "$(sources_sha256 "$ROOT" "${BENCH_FILES[@]}")" = "$BENCH_SOURCES_SHA256" ] ||
  die "benchmark sources under $ROOT differ from revision e7b09f6d"

WORK=$HERE/work/$PROFILE
if [ ! -d "$WORK" ]; then
  mkdir -p "$WORK/harness" "$WORK/linux-bench/profiles"
  cp "$ROOT/harness/Cargo.toml" "$ROOT/harness/Cargo.lock" "$WORK/harness/"
  cp -R "$ROOT/harness/src" "$WORK/harness/src"
  cp "$HERE/src/bench.rs" "$WORK/harness/src/bin/bench.rs"
  cp "$ROOT/linux-bench/run.sh" "$ROOT/linux-bench/env.sh" "$WORK/linux-bench/"
  cp "$HERE/src/summarize.py" "$HERE/src/check-results.py" "$WORK/linux-bench/"
  cp "$HERE/$PROFILE.tsv" "$WORK/linux-bench/profiles/targeted.tsv"
fi
[ "$(sources_sha256 "$WORK" "${BENCH_FILES[@]}" linux-bench/profiles)" = "$EXPECTED" ] ||
  die "$WORK differs from this package; move it aside and rerun"

results_dirs() { find "$WORK/linux-bench/results" -mindepth 1 -maxdepth 1 -type d | LC_ALL=C sort; }
mkdir -p "$WORK/linux-bench/results"
# Cargo decides freshness by mtime, so build from the checked sources every time.
rm -rf "$WORK/linux-bench/build"
before=$(results_dirs)
"$WORK/linux-bench/run.sh" --profile targeted --io direct --repeats 5 --max-gib 64 "$@"
out=$(comm -13 <(echo "$before") <(results_dirs) | tail -1)
[ -n "$out" ] || die "run.sh produced no results directory"

recorded=$(sed -n 's/^source_sha256=//p' "$out/config.txt")
if [ "$recorded" != "$EXPECTED" ]; then
  echo "source_sha256 $recorded, expected $EXPECTED" > "$out.PROVENANCE-MISMATCH"
  die "$out records source_sha256=$recorded, not this package's: the results are not valid"
fi
built=$(sha256sum "$WORK/linux-bench/build/release/bench" | cut -d' ' -f1)
binary=$(sed -n 's/^bench_binary_sha256=//p' "$out/config.txt")
if [ "$binary" != "$built" ]; then
  echo "bench_binary_sha256 $binary, built $built" > "$out.PROVENANCE-MISMATCH"
  die "$out was not run with the benchmark this script built: the results are not valid"
fi
# The analysis needs this record of a build from the checked sources.
printf 'source_sha256=%s\nbench_binary_sha256=%s\nbuilt_from_scratch=yes\n' "$EXPECTED" "$built" > "$out.provenance"
status=0
python3 -I "$WORK/linux-bench/check-results.py" "$out" | tee "$out.check.txt" || status=$?
echo
echo "check-results exit status: $status (0 ok, 1 incomplete or invalid, 2 runs to rerun)"
echo "Please send back: $out.tar.gz, $out.tar.gz.sha256, $out.provenance and $out.check.txt"
