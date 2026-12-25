#!/bin/bash
# Checks run-followup.sh and the analysis for provenance, on a temporary copy of the research tree.
# Needs root, losetup, cargo, python3 and an ext4 image of at least 72 GiB (IMG, made with mkfs.ext4):
# use a disposable VM or privileged container. Runs the reuse profile once at 1 repeat of 2 s.
#
#   IMG=/path/to/e4.img tests/provenance.sh
set -u
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
IMG=${IMG:?set IMG to an ext4 image of at least 72 GiB}
COPY=$(mktemp -d)
cp -R "$ROOT/." "$COPY"
cd "$COPY/pipeline-followup"
rm -rf work
sha256sum run-followup.sh analyze-followup.py device.sh reuse.tsv adaptive.tsv src/bench.rs adaptive/bench.rs adaptive/summarize.py tests/provenance.sh tests/smoke-adaptive.sh > /out/provenance-code.sha256 2>/dev/null || true
SMOKE="--repeats 1 --duration 2 --warmup 0.5 --quiesce-s 5 --force-busy"
fails=0
ok() { echo "ok   $*"; }
bad() { echo "FAIL $*"; fails=$((fails + 1)); }
check() { if eval "$1"; then ok "$2"; else bad "$2"; fi; }
keep() {  # results-dir dest: the small files and the side records, for analysing again later
  mkdir -p "$2/$(basename "$1")"
  cp "$1"/config.txt "$1"/runs.jsonl "$1"/summary.md "$1"/env.txt "$1"/order.tsv "$1"/direct-io-probe.txt "$2/$(basename "$1")/" 2>/dev/null
  for s in provenance check.txt device-before.txt device-after.txt; do cp "$1.$s" "$2/" 2>/dev/null; done
}
latest() { ls -d work/reuse/linux-bench/results/*/ | LC_ALL=C sort | tail -1 | sed 's#/$##'; }

dev=$(losetup -f --show "$IMG")
mkdir -p /mnt/fprov && mount -o noatime "$dev" /mnt/fprov && mkdir -p /mnt/fprov/t
trap 'umount /mnt/fprov 2>/dev/null; losetup -d "$dev" 2>/dev/null; rm -rf "$COPY"' EXIT

# Before anything runs.
check '! ./run-followup.sh --profile other --target /mnt/x >/dev/null 2>&1' "refuses an unknown profile"
check './run-followup.sh --profile reuse 2>&1 | grep -q "target is required"' "refuses a missing --target"
echo "# x" >> reuse.tsv
check './run-followup.sh --profile reuse --target /mnt/x 2>&1 | grep -q "differ from SHA256SUMS"' "refuses a file changed against SHA256SUMS"
sed -i '$ d' reuse.tsv
echo x >> ../pipeline-experiment/README.md
check './run-followup.sh --profile reuse --target /mnt/x 2>&1 | grep -q "differs from its published SHA256SUMS"' "refuses a changed published pipeline-experiment"
sed -i '$ d' ../pipeline-experiment/README.md
echo "// x" >> ../harness/src/store.rs
check './run-followup.sh --profile reuse --target /mnt/x 2>&1 | grep -q "differ from revision e7b09f6d"' "refuses a changed shared benchmark source"
sed -i '$ d' ../harness/src/store.rs

# One smoke run of the whole profile.
./run-followup.sh --profile reuse --target /mnt/fprov/t/a $SMOKE > "$COPY/a.log" 2>&1
status=$?
check '[ $status -eq 0 ]' "completes the reuse profile (run-followup.sh exit $status)"
out=$(latest)
keep "$out" /out/provenance-results
check '[ -f $out.provenance ] && [ -f $out.check.txt ] && [ -f $out.device-before.txt ] && [ -f $out.device-after.txt ]' "writes the build record, the check and both device records"
check 'grep -q "^queue_write_cache=" $out.device-before.txt && grep -q "^stat_flushes=" $out.device-after.txt' "the device records hold the write-cache state and the flush counter"
check '[ "$(sed -n "s/^device=//p" $out.device-before.txt)" = "$(sed -n "s/.* device=\([^ ]*\).*/\1/p" $out/config.txt)" ]' "the device record names the device whose counters the runs read"
check '[ "$(wc -l < $out/runs.jsonl)" = 18 ] && [ "$(grep -c "\"recycle\":true" $out/runs.jsonl)" = 18 ]' "18 runs, all on reused segments"
check 'python3 -I -c "import json,sys; rs=[json.loads(l) for l in open(sys.argv[1])]; sys.exit(not all(isinstance(r[\"sync_calls_in_window\"], int) and \"device_flushes_in_window\" in r for r in rs))" $out/runs.jsonl' "every run records sync calls and device flushes"
check '[ "$(sed -n "s/^source_sha256=//p" $out/config.txt)" = "$(sed -n "s/^REUSE_SOURCE_SHA256=//p" run-followup.sh)" ]' "config.txt records the expected source hash"
python3 -I analyze-followup.py "$out" > "$COPY/analysis.md" 2>&1
check 'grep -q "no reading" "$COPY/analysis.md" && grep -q "repeats=1, expected 5" "$COPY/analysis.md"' "the analysis gives a smoke run no reading, and says why"
check 'grep -q "Device flushes/s" "$COPY/analysis.md" && grep -q "## ext4, " "$COPY/analysis.md"' "and prints its tables with the device's class"
cp "$COPY/analysis.md" /out/provenance-smoke-analysis.md 2>/dev/null || true

# Afterwards.
echo "# x" >> work/reuse/linux-bench/profiles/targeted.tsv
check './run-followup.sh --profile reuse --target /mnt/fprov/t/b 2>&1 | grep -q "differs from this package"' "refuses a changed work/ copy"
mv "$out.provenance" "$out.provenance.moved"
check 'python3 -I analyze-followup.py $out | grep -q "no matching .provenance record"' "the analysis refuses results without the build record"
mv "$out.device-before.txt" "$out.device.moved"
check 'python3 -I analyze-followup.py $out | grep -q "no .device-before.txt record"' "and results without the device record"

echo "$fails failed"
exit $((fails > 0))
