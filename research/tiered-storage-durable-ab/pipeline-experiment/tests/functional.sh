#!/bin/bash
# Functional checks of the B contracts and the negative controls on loop-mounted ext4 and XFS.
# Correctness only: loop devices say nothing about NVMe performance. Needs root, losetup, mkfs.ext4,
# mkfs.xfs and python3; run it in a disposable VM or a privileged container.
#
#   tests/functional.sh /path/to/bench OUT_DIR
set -eu
B=$1
OUT=$2
mkdir -p "$OUT"
release() { for m in /mnt/fe4 /mnt/fxfs; do umount "$m" 2>/dev/null || true; done; for d in $(losetup -a | grep -E "/tmp/f(e4|xfs)\.img" | cut -d: -f1); do losetup -d "$d"; done; rm -f /tmp/fe4.img /tmp/fxfs.img; }
trap release EXIT
run() { # fs label contract prealloc fault extra...
  local fs=$1 label=$2 c=$3 pa=$4 f=$5; shift 5
  local d=/mnt/$fs/run; mkdir -p $d; touch $d/.ab-bench-run
  "$B" run --dir $d --contract $c --prealloc $pa --fault $f --value 1024 --producers 16 --depth 64 --group 16 \
    --root-ms 1000 --warmup 0.5 --duration 3 --io direct --segment-mib 4 --keep 2 --max-gib 4 --label $fs-$label "$@" >> "$OUT/func.jsonl" 2>> "$OUT/func.err" || echo "$fs $label exit $?" >> "$OUT/func.err"
  rm -rf $d
}
for fs in fe4 fxfs; do
  truncate -s 16G /tmp/$fs.img; dev=$(losetup -f --show /tmp/$fs.img)
  if [ $fs = fe4 ]; then mkfs.ext4 -q -E lazy_itable_init=0,lazy_journal_init=0 $dev; else mkfs.xfs -q -f $dev; fi
  mkdir -p /mnt/$fs; mount -o noatime $dev /mnt/$fs
  run $fs bgroup bgroup yes none
  run $fs bpipe bpipe yes none
  run $fs bgroup-extend bgroup no none
  run $fs bpipe-extend bpipe no none
  run $fs bgroup-recycle bgroup recycle none
  run $fs bpipe-recycle bpipe recycle none
  run $fs ab ab yes none --bg-flush-mib 64
  run $fs grow bpipe grow none
  run $fs bound-1mib bpipe yes none --depth 512 --pipe-max-mib 1
  run $fs pins bpipe recycle none --pin-every 2
  run $fs neg-bgroup-acknosync bgroup yes acknosync
  run $fs neg-bpipe-acknosync bpipe yes acknosync
  run $fs neg-bpipe-ackearly bpipe yes ackearly
  run $fs neg-bpipe-skipfile bpipe yes skipfile
  run $fs neg-bpipe-nosync bpipe yes nosync
  run $fs neg-reusepinned bpipe recycle reusepinned --pin-every 2
  umount /mnt/$fs
done
python3 -I - "$OUT/func.jsonl" <<'PY'
import json, sys
bad = n = 0
for line in open(sys.argv[1]):
    r = json.loads(line)
    lab = r["label"].split("-", 1)[1]
    n += 1
    clean = not r["failure"] and r["unfinished_at_end"] == 0 and r["not_durable_at_end"] == 0
    checked = r["contract"] == "ab" or (r["acks_before_durable"] == 0 and r["acks_checked_batches"] > 0)
    if lab == "neg-reusepinned":
        ok = r["pins_checked"] > 0 and r["pins_changed"] > 0
    elif lab.startswith("neg-"):
        ok = isinstance(r["acks_before_durable"], int) and r["acks_before_durable"] > 0
    elif lab == "pins":
        # Pinned files leave the pool, so misses are expected here.
        ok = clean and checked and r["pins_checked"] > 0 and r["pins_changed"] == 0
    else:
        ok = clean and checked and r["recycle_misses"] == 0
        if lab == "bound-1mib":
            ok = ok and r["unsynced_bytes_max"] <= 2 * r["pipe_max_bytes"]
    bad += not ok
    print(("ok   " if ok else "FAIL ") + r["label"])
print(f"{n - bad} of {n} as expected")
sys.exit(1 if bad else 0)
PY
