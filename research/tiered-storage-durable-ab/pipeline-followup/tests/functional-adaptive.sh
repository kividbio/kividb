#!/bin/bash
# Functional checks of adaptive group sync (badapt) on loop-mounted ext4 and XFS: the six cells, the
# changing load, the bound on unsynced bytes, and the negative controls. Every run must finish within
# a time limit, so a shutdown that hangs fails. Correctness only. Needs root, losetup, mkfs.ext4,
# mkfs.xfs, timeout and python3; run it in a disposable VM or a privileged container.
#
#   tests/functional-adaptive.sh /path/to/adaptive/bench OUT_DIR
set -eu
HERE=$(cd "$(dirname "$0")/.." && pwd)
B=$1
OUT=$2
mkdir -p "$OUT"
release() { for m in /mnt/ae4 /mnt/axfs; do umount "$m" 2>/dev/null || true; done; for d in $(losetup -a | grep -E "/tmp/a(e4|xfs)\.img" | cut -d: -f1); do losetup -d "$d"; done; rm -f /tmp/ae4.img /tmp/axfs.img; }
trap release EXIT
run() { # fs label value producers depth prealloc fault extra...
  local fs=$1 label=$2 value=$3 p=$4 depth=$5 pa=$6 f=$7; shift 7
  local d=/mnt/$fs/run
  mkdir -p $d && touch $d/.ab-bench-run
  timeout 60 "$B" run --dir $d --contract badapt --value "$value" --producers "$p" --depth "$depth" --group 64 --root-ms 1000 \
    --prealloc "$pa" --fault "$f" --warmup 0.5 --duration 3 --io direct --segment-mib 8 --keep 2 --max-gib 4 \
    --diskstat "$DEV" --label "$fs-$label" "$@" >> "$OUT/adaptive.jsonl" 2>> "$OUT/adaptive.err" ||
    echo "{\"label\":\"$fs-$label\",\"exit\":$?}" >> "$OUT/adaptive.jsonl"
  rm -rf $d
}
for fs in ae4 axfs; do
  truncate -s 8G /tmp/$fs.img
  dev=$(losetup -f --show /tmp/$fs.img)
  DEV=$(basename "$dev")
  if [ $fs = ae4 ]; then mkfs.ext4 -q -E lazy_itable_init=0,lazy_journal_init=0 "$dev"; else mkfs.xfs -q -f "$dev"; fi
  mkdir -p /mnt/$fs
  mount -o noatime "$dev" /mnt/$fs
  for c in "1024 16 1" "4096 16 1" "1024 64 1" "4096 64 1" "1024 16 8" "4096 16 8"; do
    set -- $c
    run $fs "v$1-p$2-d$3" "$1" "$2" "$3" recycle none
  done
  run $fs changing-1:8 1024 16 1:8 recycle none
  run $fs extend 1024 16 8 no none
  run $fs bound-1mib 1024 16 512 yes none --pipe-max-mib 1
  for f in acknosync ackearly skipfile nosync; do run $fs neg-$f 1024 16 8 yes $f; done
  umount /mnt/$fs
done
python3 -I "$HERE/tests/check-adaptive.py" "$OUT/adaptive.jsonl"
