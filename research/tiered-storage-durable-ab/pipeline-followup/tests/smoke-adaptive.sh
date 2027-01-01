#!/bin/bash
# Runs the adaptive profile once through run-followup.sh, run.sh, summarize.py, check-results.py and the
# analysis, on a temporary copy of the research tree, at 1 repeat of 2 s: correctness of the pipeline only.
# Needs root, losetup, cargo, python3 and an ext4 image of at least 72 GiB (IMG, made with mkfs.ext4).
#
#   IMG=/path/to/e4.img tests/smoke-adaptive.sh
set -u
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
IMG=${IMG:?set IMG to an ext4 image of at least 72 GiB}
COPY=$(mktemp -d)
cp -R "$ROOT/." "$COPY"
cd "$COPY/pipeline-followup"
rm -rf work
sha256sum run-followup.sh analyze-followup.py device.sh reuse.tsv adaptive.tsv src/bench.rs adaptive/bench.rs adaptive/summarize.py tests/provenance.sh tests/smoke-adaptive.sh > /out/smoke-adaptive-code.sha256 2>/dev/null || true
fails=0
ok() { echo "ok   $*"; }
bad() { echo "FAIL $*"; fails=$((fails + 1)); }
check() { if eval "$1"; then ok "$2"; else bad "$2"; fi; }
keep() {  # results-dir dest: the small files and the side records, for analysing again later
  mkdir -p "$2/$(basename "$1")"
  cp "$1"/config.txt "$1"/runs.jsonl "$1"/summary.md "$1"/env.txt "$1"/order.tsv "$1"/direct-io-probe.txt "$2/$(basename "$1")/" 2>/dev/null
  for s in provenance check.txt device-before.txt device-after.txt; do cp "$1.$s" "$2/" 2>/dev/null; done
}

dev=$(losetup -f --show "$IMG")
mkdir -p /mnt/fsmoke && mount -o noatime "$dev" /mnt/fsmoke && mkdir -p /mnt/fsmoke/t
trap 'umount /mnt/fsmoke 2>/dev/null; losetup -d "$dev" 2>/dev/null; rm -rf "$COPY"' EXIT

./run-followup.sh --profile adaptive --target /mnt/fsmoke/t/a --repeats 1 --duration 2 --warmup 0.5 --quiesce-s 5 --force-busy > "$COPY/a.log" 2>&1
status=$?
check '[ $status -eq 0 ]' "completes the adaptive profile (run-followup.sh exit $status)"
out=$(ls -d work/adaptive/linux-bench/results/*/ | LC_ALL=C sort | tail -1 | sed 's#/$##')
keep "$out" /out/smoke-adaptive-results
check '[ "$(wc -l < $out/runs.jsonl)" = 28 ]' "28 runs"
check '[ "$(grep -c "\"contract\":\"badapt\"" $out/runs.jsonl)" = 7 ] && [ "$(grep -c "\"depth_schedule\":\"1:8\"" $out/runs.jsonl)" = 4 ]' "7 adaptive runs and 4 changing-load runs"
check 'grep -q "(1/8 changing)" $out/summary.md && grep -q "| badapt |" $out/summary.md' "summary.md lists adaptive and changing-load rows apart"
check '[ -f $out.provenance ] && [ -f $out.check.txt ] && [ -f $out.device-before.txt ]' "writes the build record, the check and the device record"
check '[ "$(sed -n "s/^source_sha256=//p" $out/config.txt)" = "$(sed -n "s/^ADAPTIVE_SOURCE_SHA256=//p" run-followup.sh)" ]' "config.txt records the adaptive profile's expected source hash"
check '[ "$(sed -n "s/^bench_binary_sha256=//p" $out.provenance)" = "$(sed -n "s/^bench_binary_sha256=//p" $out/config.txt)" ] && [ "$(sed -n "s/^bench_binary_sha256=//p" $out/config.txt)" = "$(sha256sum work/adaptive/linux-bench/build/release/bench | cut -d" " -f1)" ]' "every run used the binary built from those sources"
check '[ "$(sed -n "s/^device=//p" $out.device-before.txt)" = "$(sed -n "s/.* device=\([^ ]*\).*/\1/p" $out/config.txt)" ]' "the device record names the device whose counters the runs read"
check 'python3 -I -c "import json,sys; rs=[json.loads(l) for l in open(sys.argv[1])]; ch=[r for r in rs if r[\"depth_schedule\"]]; ad=[r for r in rs if r[\"contract\"]==\"badapt\"]; sys.exit(not (len(ch)==4 and all(r[\"depth_schedule\"]==\"1:8\" and r[\"depth\"]==8 and r[\"queue\"]==128 and r[\"producers\"]==16 for r in ch) and all(r[\"adaptive_plain_batches\"] is not None and r[\"adaptive_switches\"] is not None for r in ad) and all(r[\"adaptive_plain_batches\"] is None for r in rs if r[\"contract\"]!=\"badapt\")))" $out/runs.jsonl' "the changing load runs 16 producers at 1 and 8 outstanding, and only badapt records decisions"
python3 -I analyze-followup.py "$out" > "$COPY/analysis.md" 2>&1
check 'grep -q "### Adaptive group sync" "$COPY/analysis.md" && grep -q "16x(1/8 changing)" "$COPY/analysis.md"' "the analysis has the adaptive and changing-load tables"
check 'grep -q "no reading" "$COPY/analysis.md"' "and gives a smoke run no reading"
cp "$COPY/analysis.md" /out/smoke-adaptive-analysis.md 2>/dev/null || true
cp "$out/summary.md" /out/smoke-adaptive-summary.md 2>/dev/null || true
echo "$fails failed"
exit $((fails > 0))
