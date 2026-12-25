#!/bin/sh
# Crash and fault tests on a simulated volatile-cache NBD device, ext4 then XFS.
# Needs root, the nbd kernel module, nbd-client, mkfs.ext4, mkfs.xfs and python3; run it in a
# disposable VM or a privileged container, never on a machine whose /dev/nbd6 is in use.
#
#   tests/crash-run.sh /path/to/bench OUT_DIR [REPEATS]
set -eu
HERE=$(cd "$(dirname "$0")" && pwd)
BENCH=$1
OUT=$2
REPEATS=${3:-3}
for fs in ext4 xfs; do
  mkdir -p "$OUT/$fs"
  python3 -I "$HERE/faultnbd.py" 1024 10809 /tmp/ctl.sock "$OUT/$fs/nbd.log" &
  NBD=$!
  for i in $(seq 1 50); do [ -S /tmp/ctl.sock ] && break; sleep 0.2; done; sleep 0.5
  nbd-client -N x -b 512 127.0.0.1 10809 /dev/nbd6 >/dev/null 2>&1
  echo "write_cache=$(cat /sys/block/nbd6/queue/write_cache) fua=$(cat /sys/block/nbd6/queue/fua)" > "$OUT/$fs/queue.txt"
  python3 -I "$HERE/crash.py" "$fs" /dev/nbd6 /tmp/ctl.sock "$BENCH" "$OUT/$fs" "$REPEATS" > "$OUT/$fs/crash.log" 2>&1 || echo "crash.py exited $?" >> "$OUT/$fs/crash.log"
  umount /mnt/t 2>/dev/null || true
  nbd-client -d /dev/nbd6 >/dev/null 2>&1 || true
  kill $NBD 2>/dev/null || true
  wait $NBD 2>/dev/null || true
  rm -f /tmp/ctl.sock
done
python3 -I - "$OUT" <<'PY'
import collections, json, sys
runs = []
for fs in ("ext4", "xfs"):
    for line in open(f"{sys.argv[1]}/{fs}/crash.log"):
        if line.startswith("{"):
            runs.append(dict(json.loads(line), fs=fs))
must = [r for r in runs if r.get("expect") == "intact" or "flagged" in r]
failed = [r for r in must if not r.get("as_expected", r.get("flagged"))]
controls = collections.defaultdict(list)
for r in runs:
    if r.get("expect") == "loses":
        controls[(r["fs"], r["case"])].append(r["outcome"] == "lost acked data")
# A negative control must show loss at least once; timing can hide it.
missed = sorted(k for k, lost in controls.items() if not any(lost))
print(f"{len(must) - len(failed)} of {len(must)} protocol, fault and checker cases as expected")
print(f"{sum(map(sum, controls.values()))} of {sum(map(len, controls.values()))} negative-control runs lost acknowledged data")
for (fs, case), lost in sorted(controls.items()):
    if not all(lost):
        print(f"  {fs} {case}: lost data in {sum(lost)} of {len(lost)} runs")
for r in failed:
    print(f"FAILED {r['fs']} {r['case']}: {r.get('outcome')}")
for fs, case in missed:
    print(f"UNDETECTED {fs} {case}: no run lost data")
sys.exit(1 if failed or missed else 0)
PY
