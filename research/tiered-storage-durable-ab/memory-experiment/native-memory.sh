#!/usr/bin/env bash
# Memory per key at scale on a native Linux machine, with entries sized like a cold key's.
# Starts KiviDB on CPUs 0-3 (32 shards), loads 16-byte keys up to each checkpoint, waits until
# used_memory holds still, and prints one JSON line per sample.
#
#   native-memory.sh KIVIDB_BINARY VALUE_BYTES CHECKPOINTS_IN_MILLIONS > out.jsonl
#     VALUE_BYTES 12: 40-byte entries, the size of the design's cold form (48-byte slab block)
#     VALUE_BYTES 4:  32-byte entries, the size of the compact form (32-byte slab block)
#   e.g. native-memory.sh ./kividb 12 1,10,25,50,100,200,400 > current-40b.jsonl
#
# Needs redis-cli, python3 and taskset, and about 80 B of free RAM per key (400M keys: 32 GiB).
set -euo pipefail
HERE=$(cd "$(dirname "$0")" && pwd)
BIN=$1
VB=$2
CHECKPOINTS=$3
PORT=${PORT:-6399}
# The load must reach only the server started here: refuse a port that is taken.
if ! python3 -I -c 'import socket, sys; socket.socket().bind(("127.0.0.1", int(sys.argv[1])))' "$PORT" 2>/dev/null; then
  echo "native-memory.sh: port $PORT is in use; pick a free one with PORT=" >&2
  exit 1
fi
DIR=$(mktemp -d)
taskset -c 0-3 "$BIN" --dir "$DIR" --save "" --appendonly no --port "$PORT" > "$DIR/server.log" 2>&1 &
PID=$!
trap 'kill $PID 2>/dev/null; wait $PID 2>/dev/null; rm -rf "$DIR"' EXIT
owner() { redis-cli -p "$PORT" INFO server 2>/dev/null | tr -d '\r' | sed -n 's/^process_id://p' || true; }
refuse() { echo "native-memory.sh: the server on port $PORT is not the one started here (pid $PID)" >&2; exit 1; }
for _ in $(seq 1 100); do got=$(owner); [ -n "$got" ] && break; kill -0 "$PID" 2>/dev/null || break; sleep 0.1; done
[ "${got:-}" = "$PID" ] || refuse
sample() {  # label keys
  python3 -I - "$PID" "$PORT" "$1" "$2" "$VB" <<'PY'
import json, subprocess, sys
pid, port, label, n, vb = sys.argv[1:6]
out = subprocess.run(["redis-cli", "-p", port, "INFO", "memory"], capture_output=True, text=True).stdout
info = dict(l.strip().split(":", 1) for l in out.splitlines() if ":" in l)
status = {k: int(v.split()[0]) * 1024 for k, _, v in (l.partition(":") for l in open(f"/proc/{pid}/status")) if k in ("VmRSS", "VmHWM")}
dbsize = int(subprocess.run(["redis-cli", "-p", port, "DBSIZE"], capture_output=True, text=True).stdout)
keep = ("used_memory", "used_memory_peak", "value_slab_bytes", "value_slab_live_bytes")
print(json.dumps({"label": label, "n": int(n), "value_bytes": int(vb), "key_bytes": 16, "dbsize": dbsize,
                  "info": {k: info.get(k) for k in keep}, "proc": status}))
PY
}
sleep 2
sample baseline 0
done=0
for m in ${CHECKPOINTS//,/ }; do
  n=$((m * 1000000))
  [ "$(owner)" = "$PID" ] || refuse
  python3 -I "$HERE/gen_range.py" "$done" "$n" 16 "$VB" | redis-cli -p "$PORT" --pipe > /dev/null
  done=$n
  prev=""
  for _ in $(seq 1 36); do
    sleep 5
    cur=$(redis-cli -p "$PORT" INFO memory | sed -n 's/^used_memory:\([0-9]*\).*/\1/p')
    [ "$cur" = "$prev" ] && break
    prev=$cur
  done
  sample "$m" "$n"
done
grep -m1 -i 'shards per db' "$DIR/server.log" >&2 || true
