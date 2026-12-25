#!/bin/bash
# Functional checks of the reuse profile's 18 rows on loop-mounted ext4 and XFS: each contract clean,
# every B acknowledgement covered by a sync, segments reused, and the sync and flush counters recorded.
# Correctness only: loop devices say nothing about NVMe performance. Segments are 8 MiB here, so A+B's
# flush trigger is one segment too (the profile: 64 MiB and 64 MiB). Needs root, losetup, mkfs.ext4,
# mkfs.xfs and python3; run it in a disposable VM or a privileged container.
#
#   tests/functional-reuse.sh /path/to/bench OUT_DIR
set -eu
HERE=$(cd "$(dirname "$0")/.." && pwd)
B=$1
OUT=$2
mkdir -p "$OUT"
release() { for m in /mnt/re4 /mnt/rxfs; do umount "$m" 2>/dev/null || true; done; for d in $(losetup -a | grep -E "/tmp/r(e4|xfs)\.img" | cut -d: -f1); do losetup -d "$d"; done; rm -f /tmp/re4.img /tmp/rxfs.img; }
trap release EXIT
for fs in re4 rxfs; do
  truncate -s 8G /tmp/$fs.img
  dev=$(losetup -f --show /tmp/$fs.img)
  if [ $fs = re4 ]; then mkfs.ext4 -q -E lazy_itable_init=0,lazy_journal_init=0 "$dev"; else mkfs.xfs -q -f "$dev"; fi
  mkdir -p /mnt/$fs
  mount -o noatime "$dev" /mnt/$fs
  grep -v '^#' "$HERE/reuse.tsv" | while read -r contract value producers depth group root_ms bg _queue _rate prealloc _bgms; do
    d=/mnt/$fs/run
    mkdir -p $d && touch $d/.ab-bench-run
    label="$fs-$contract-v$value-p$producers-d$depth"
    [ "$bg" = 0 ] || bg=8
    "$B" run --dir $d --contract "$contract" --value "$value" --producers "$producers" --depth "$depth" --group "$group" \
      --root-ms "$root_ms" --bg-flush-mib "$bg" --prealloc "$prealloc" --warmup 0.5 --duration 2 --io direct \
      --segment-mib 8 --keep 2 --max-gib 4 --diskstat "$(basename "$dev")" --label "$label" \
      >> "$OUT/reuse.jsonl" 2>> "$OUT/reuse.err" || echo "$label exit $?" >> "$OUT/reuse.err"
    rm -rf $d
  done
  umount /mnt/$fs
done
python3 -I "$HERE/tests/check-reuse.py" "$OUT/reuse.jsonl"
