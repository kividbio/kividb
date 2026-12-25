#!/bin/bash
# Checks run-pipeline.sh and the analysis for provenance, on a temporary copy of the research tree.
# Needs root, losetup, mkfs.ext4, cargo and python3: use a disposable VM or privileged container.
# Runs the matrix profile three times at 1 repeat of 2 s: correctness only.
#
#   tests/provenance.sh
set -u
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
COPY=$(mktemp -d)
cp -R "$ROOT/." "$COPY"
cd "$COPY/pipeline-experiment"
rm -rf work
W=work/matrix
B=$W/linux-bench/build/release/bench
SMOKE="--repeats 1 --duration 2 --warmup 0.5 --quiesce-s 5 --force-busy"
EXPECTED=$(sed -n 's/^MATRIX_SOURCE_SHA256=//p' run-pipeline.sh)
fails=0
ok() { echo "ok   $*"; }
bad() { echo "FAIL $*"; fails=$((fails + 1)); }
check() { if eval "$1"; then ok "$2"; else bad "$2"; fi; }
latest() { ls -d $W/linux-bench/results/*/ | LC_ALL=C sort | tail -1 | sed 's#/$##'; }
work_hash() {
  (cd $W && find harness/Cargo.toml harness/Cargo.lock harness/src linux-bench/run.sh linux-bench/env.sh linux-bench/summarize.py linux-bench/check-results.py linux-bench/profiles -type f | LC_ALL=C sort | xargs sha256sum | sha256sum | cut -d' ' -f1)
}

truncate -s 72G "$COPY/e4.img"
dev=$(losetup -f --show "$COPY/e4.img")
mkfs.ext4 -q -E lazy_itable_init=0,lazy_journal_init=0 "$dev"
mkdir -p /mnt/prov && mount -o noatime "$dev" /mnt/prov && mkdir -p /mnt/prov/t
trap 'umount /mnt/prov 2>/dev/null; losetup -d "$dev" 2>/dev/null; rm -rf "$COPY"' EXIT

# Before anything runs.
check '! ./run-pipeline.sh --profile other --target /mnt/x >/dev/null 2>&1' "refuses an unknown profile"
cp SHA256SUMS "$COPY/sums" && echo x >> README.md
check './run-pipeline.sh --profile matrix --target /mnt/x 2>&1 | grep -q "differ from SHA256SUMS"' "refuses a file changed against SHA256SUMS"
cp "$COPY/sums" SHA256SUMS && sed -i '$ d' README.md
echo "// x" >> ../harness/src/store.rs
check './run-pipeline.sh --profile matrix --target /mnt/x 2>&1 | grep -q "differ from revision e7b09f6d"' "refuses a changed shared benchmark source"
sed -i '$ d' ../harness/src/store.rs

# Builds from a changed bench.rs, then restores the original source with its old mtime.
stale_build() {
  ./run-pipeline.sh --profile matrix --target /proc/x >/dev/null 2>&1
  f=$W/harness/src/bin/bench.rs
  cp -p "$f" "$COPY/bench.rs.orig"
  python3 -c "import sys; p=sys.argv[1]; s=open(p).read(); a=r'{{\\\"label\\\":'; assert s.count(a) == 1; open(p, 'w').write(s.replace(a, r'{{\\\"stale_binary\\\":true,\\\"label\\\":'))" "$f"
  (cd $W/harness && CARGO_TARGET_DIR=$PWD/../linux-bench/build cargo build --release --offline --bin bench -q)
  cp -p "$COPY/bench.rs.orig" "$f"
  (cd $W/harness && CARGO_TARGET_DIR=$PWD/../linux-bench/build cargo build --release --offline --bin bench -q)
  check 'grep -q stale_binary $B' "cargo keeps the stale binary once the source is restored"
  check '[ "$(work_hash)" = "$EXPECTED" ]' "the work tree still has the expected source hash"
}

stale_build
stale=$(sha256sum $B | cut -d' ' -f1)
./run-pipeline.sh --profile matrix --target /mnt/prov/t/a $SMOKE > "$COPY/a.log" 2>&1
status=$?
check '[ $status -eq 0 ]' "run-pipeline.sh completes over a stale build"
out=$(latest)
check '[ "$(sed -n "s/^bench_binary_sha256=//p" $out/config.txt)" != "$stale" ]' "it rebuilt: the recorded binary is not the stale one"
check '! grep -q stale_binary $out/runs.jsonl' "no run used the stale binary"
check '[ "$(sed -n "s/^bench_binary_sha256=//p" $out.provenance)" = "$(sed -n "s/^bench_binary_sha256=//p" $out/config.txt)" ]' ".provenance records the binary run.sh used"
check '! python3 -I analyze-pipeline.py $out | grep -q "no matching .provenance record"' "the analysis accepts that record"

stale_build
$W/linux-bench/run.sh --profile targeted --io direct --repeats 5 --max-gib 64 --target /mnt/prov/t/b $SMOKE > "$COPY/b.log" 2>&1
out=$(latest)
check '[ "$(grep -c stale_binary $out/runs.jsonl)" = "$(wc -l < $out/runs.jsonl)" ]' "run.sh called directly used the stale binary for every run"
check '[ "$(sed -n "s/^source_sha256=//p" $out/config.txt)" = "$EXPECTED" ]' "and recorded the expected source hash"
check 'python3 -I analyze-pipeline.py $out | grep -q "no matching .provenance record"' "the analysis refuses it: no build record"

./run-pipeline.sh --profile matrix --target /mnt/prov/t/c $SMOKE > "$COPY/c.log" 2>&1 &
pid=$!
for _ in $(seq 1 600); do grep -qs building "$COPY/c.log" && break; sleep 0.1; done
echo "# changed while run.sh was building" >> $W/linux-bench/profiles/targeted.tsv
wait $pid
status=$?
check '[ $status -eq 2 ]' "a source changed during the build: run-pipeline.sh exits 2"
out=$(latest)
check '[ -f $out.PROVENANCE-MISMATCH ]' "and writes PROVENANCE-MISMATCH"
check '[ ! -e $out.provenance ] && [ ! -e $out.check.txt ]' "with no .provenance or .check.txt"
check 'python3 -I analyze-pipeline.py $out | grep -q "no reading"' "the analysis gives no reading"

echo "$fails failed"
exit $((fails > 0))
