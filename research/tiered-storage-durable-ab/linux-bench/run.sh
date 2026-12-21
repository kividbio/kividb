#!/usr/bin/env bash
# X06 append-contract benchmark. Writes only inside a new directory it creates under --target's
# parent, and deletes only the files the benchmark created there.
#
#   linux-bench/run.sh --target /mnt/nvme0/ab-bench [--profile smoke|short|standard] [--io buffered|direct|both]
#            [--repeats N] [--duration S] [--warmup S] [--max-gib G] [--prealloc yes|no]
#            [--allow-root-fs] [--allow-fs-type TYPE] [--force-busy]
set -euo pipefail

HERE=$(cd "$(dirname "$0")" && pwd)
ORIG_ARGS="$*"
TARGET=""
PROFILE=standard
IO=both
REPEATS=3
DURATION=""
WARMUP=""
MAX_GIB=16
PREALLOC=no
ALLOW_ROOT_FS=no
ALLOW_FS_TYPE=""
FORCE_BUSY=no
MARKER=.ab-bench-target

die() { echo "run.sh: $*" >&2; exit 2; }

while [ $# -gt 0 ]; do
  case "$1" in
    --target) TARGET=$2; shift 2 ;;
    --profile) PROFILE=$2; shift 2 ;;
    --io) IO=$2; shift 2 ;;
    --repeats) REPEATS=$2; shift 2 ;;
    --duration) DURATION=$2; shift 2 ;;
    --warmup) WARMUP=$2; shift 2 ;;
    --max-gib) MAX_GIB=$2; shift 2 ;;
    --prealloc) PREALLOC=$2; shift 2 ;;
    --allow-root-fs) ALLOW_ROOT_FS=yes; shift ;;
    --allow-fs-type) ALLOW_FS_TYPE=$2; shift 2 ;;
    --force-busy) FORCE_BUSY=yes; shift ;;
    *) die "unknown argument $1 (see the top of this file)" ;;
  esac
done

case "$PROFILE" in
  smoke) : "${DURATION:=2}" "${WARMUP:=0.5}" ;;
  short) : "${DURATION:=10}" "${WARMUP:=3}" ;;
  standard) : "${DURATION:=20}" "${WARMUP:=5}" ;;
  *) die "--profile must be smoke, short or standard" ;;
esac
PROFILE_FILE=$HERE/profiles/$PROFILE.tsv
[ -f "$PROFILE_FILE" ] || die "missing $PROFILE_FILE"
case "$IO" in buffered) IOS=buffered ;; direct) IOS=direct ;; both) IOS="buffered direct" ;; *) die "--io must be buffered, direct or both" ;; esac
[ "$(uname -s)" = Linux ] || die "Linux only"

# --- the target path -------------------------------------------------------------------------
[ -n "$TARGET" ] || die "--target is required (a new directory on the filesystem under test)"
case "$TARGET" in /*) ;; *) die "--target must be an absolute path" ;; esac
TARGET=$(realpath -m "$TARGET")
for p in / /bin /boot /dev /etc /home /lib /lib64 /mnt /media /opt /proc /root /run /sbin /srv /sys /tmp /usr /var "${HOME:-/nonexistent}"; do
  [ "$TARGET" != "$(realpath -m "$p")" ] || die "refusing --target $TARGET: a system or home directory; give a new subdirectory"
done
[ "$(echo "$TARGET" | tr -cd / | wc -c)" -ge 2 ] || die "refusing --target $TARGET: must be at least two levels deep"
PARENT=$(dirname "$TARGET")
[ -d "$PARENT" ] || die "parent directory $PARENT does not exist"
if [ -e "$TARGET" ]; then
  [ -d "$TARGET" ] && [ -f "$TARGET/$MARKER" ] || die "refusing --target $TARGET: it exists and was not created by this package"
  [ -z "$(find "$TARGET" -mindepth 1 -maxdepth 1 ! -name "$MARKER" -print -quit)" ] || die "refusing --target $TARGET: not empty (left over from an interrupted run? inspect and remove it yourself)"
fi

FSTYPE=$(findmnt -no FSTYPE -T "$PARENT")
case "$FSTYPE" in
  tmpfs|ramfs|overlay|nfs|nfs4|cifs|smb3|fuse*|9p|virtiofs|squashfs|devtmpfs|proc|sysfs)
    [ "$ALLOW_FS_TYPE" = "$FSTYPE" ] || die "refusing filesystem type $FSTYPE at $PARENT (pass --allow-fs-type $FSTYPE to override)" ;;
esac
SRC=$(findmnt -no SOURCE -T "$PARENT")
ROOTSRC=$(findmnt -no SOURCE /)
# The block device behind the target, for the device write counter (optional).
DEV=$(lsblk -no PKNAME "${SRC%%\[*}" 2>/dev/null | head -1 || true)
[ -n "$DEV" ] || DEV=$(basename "${SRC%%\[*}")
[ -f "/sys/class/block/$DEV/stat" ] || DEV=""
if [ "$SRC" = "$ROOTSRC" ] && [ "$ALLOW_ROOT_FS" != yes ]; then
  die "refusing: $PARENT is on the root filesystem ($SRC); use a dedicated data disk or pass --allow-root-fs"
fi
AVAIL=$(df -B1 --output=avail "$PARENT" | tail -1 | tr -d ' ')
NEED=$(( (MAX_GIB + 2) << 30 ))
[ "$AVAIL" -ge "$NEED" ] || die "not enough free space at $PARENT: $AVAIL bytes, need $NEED (--max-gib $MAX_GIB + 2 GiB)"

LOAD=$(cut -d' ' -f1 /proc/loadavg)
if awk -v l="$LOAD" 'BEGIN{exit !(l > 1.0)}'; then
  [ "$FORCE_BUSY" = yes ] || die "load average is $LOAD; the machine should be idle (pass --force-busy to run anyway; the results will be labelled)"
fi

command -v cargo >/dev/null || die "cargo not found: install Rust (https://rustup.rs), then rerun"

exec 9>"$HERE/.run.lock"
flock -n 9 || die "another run.sh is running from this package"

# --- build ---------------------------------------------------------------------------------------
echo "building..."
# The crate sits beside this script in the release tarball, and one level up in the repository.
CRATE=$HERE/harness
[ -f "$CRATE/Cargo.toml" ] || CRATE=$HERE/../harness
[ -f "$CRATE/Cargo.toml" ] || die "harness crate not found next to or above $HERE"
(cd "$CRATE" && CARGO_TARGET_DIR="$HERE/build" cargo build --release --offline --bin bench -q)
BENCH=$HERE/build/release/bench

TS=$(date -u +%Y%m%dT%H%M%SZ)
OUT=$HERE/results/$(hostname -s)-$TS
mkdir -p "$OUT/raw"
mkdir "$TARGET" 2>/dev/null || true
touch "$TARGET/$MARKER"
RUN_DIR=$TARGET/run

cleanup_run_dir() {
  [ -d "$RUN_DIR" ] || return 0
  [ -f "$RUN_DIR/.ab-bench-run" ] || { echo "warning: $RUN_DIR has no marker; left alone" >&2; return 0; }
  find "$RUN_DIR" -maxdepth 1 -type f \( -name 'seg-*.dat' -o -name 'ckpt' -o -name 'ckpt.tmp' -o -name 'probe.dat' -o -name .ab-bench-run \) -delete
  rmdir "$RUN_DIR" 2>/dev/null || echo "warning: $RUN_DIR not empty after cleanup; left alone" >&2
}
cleanup_all() {
  cleanup_run_dir
  if [ -f "$TARGET/$MARKER" ] && [ -z "$(find "$TARGET" -mindepth 1 -maxdepth 1 ! -name "$MARKER" -print -quit)" ]; then
    rm -f "$TARGET/$MARKER" && rmdir "$TARGET"
  fi
}
trap cleanup_all EXIT

new_run_dir() {
  cleanup_run_dir
  mkdir "$RUN_DIR"
  touch "$RUN_DIR/.ab-bench-run"
}

# --- environment ---------------------------------------------------------------------------------
"$HERE/env.sh" "$PARENT" > "$OUT/env.txt" 2>&1 || true
{
  echo "profile=$PROFILE io=$IOS repeats=$REPEATS duration=$DURATION warmup=$WARMUP max_gib=$MAX_GIB prealloc=$PREALLOC"
  echo "target=$TARGET fstype=$FSTYPE source=$SRC device=${DEV:-unknown} load_at_start=$LOAD force_busy=$FORCE_BUSY"
  echo "package_sha256=$(cat "$HERE/../PACKAGE.sha256" 2>/dev/null || echo "none (not run from a release tarball)")"
  if git -C "$HERE" rev-parse --git-dir >/dev/null 2>&1; then
    echo "git_commit=$(git -C "$HERE" rev-parse HEAD)"
    echo "git_branch=$(git -C "$HERE" rev-parse --abbrev-ref HEAD)"
    echo "git_dirty_files=$(git -C "$HERE/.." status --porcelain -- . | wc -l | tr -d ' ')"
  else
    echo "git_commit=none (not a git checkout)"
  fi
  # A hash of every source file, so runs from a tarball and from a checkout can be matched.
  echo "source_sha256=$(cd "$CRATE/.." && find harness/Cargo.toml harness/Cargo.lock harness/src linux-bench/run.sh linux-bench/env.sh linux-bench/summarize.py linux-bench/profiles -type f | LC_ALL=C sort | xargs sha256sum | sha256sum | cut -d' ' -f1)"
  echo "bench_binary_sha256=$(sha256sum "$BENCH" | cut -d' ' -f1)"
  echo "rustc=$(rustc --version 2>/dev/null)"
  echo "command=$0 $ORIG_ARGS"
} > "$OUT/config.txt"

new_run_dir
"$BENCH" probe --dir "$RUN_DIR" | tee "$OUT/direct-io-probe.txt"
if echo "$IOS" | grep -q direct && ! grep -q '^direct_io_verdict: confirmed$' "$OUT/direct-io-probe.txt"; then
  die "direct I/O is not confirmed at $PARENT (see $OUT/direct-io-probe.txt); rerun with --io buffered"
fi

# --- runs ----------------------------------------------------------------------------------------
mapfile -t CONFIGS < <(grep -v '^#' "$PROFILE_FILE" | grep -v '^[[:space:]]*$')
TOTAL=$(( ${#CONFIGS[@]} * REPEATS * $(echo "$IOS" | wc -w) ))
echo "$TOTAL runs, about $(( TOTAL * ${DURATION%.*} / 60 + TOTAL / 30 )) minutes or more"
N=0
for rep in $(seq 1 "$REPEATS"); do
  for io in $IOS; do
    # A fresh random order each repeat, so drift doesn't line up with one contract.
    mapfile -t ORDER < <(printf '%s\n' "${CONFIGS[@]}" | shuf --random-source=<(yes "$rep$io"))
    for line in "${ORDER[@]}"; do
      read -r contract value producers depth group root_ms bg queue rate <<< "$line"
      rate=${rate:-0}
      N=$((N + 1))
      id="$io-$contract-v$value-p$producers-d$depth-g$group-r$root_ms-f$bg-q$queue-o$rate-rep$rep"
      echo "[$N/$TOTAL] $id"
      new_run_dir
      args=(run --dir "$RUN_DIR" --contract "$contract" --value "$value" --producers "$producers" --depth "$depth"
            --group "$group" --root-ms "$root_ms" --bg-flush-mib "$bg" --warmup "$WARMUP" --duration "$DURATION"
            --io "$io" --max-gib "$MAX_GIB" --prealloc "$PREALLOC" --raw "$OUT/raw/$id" --label "$id"
            --rate "$rate" --diskstat "$DEV")
      [ "$queue" = 0 ] || args+=(--queue "$queue")
      if ! "$BENCH" "${args[@]}" >> "$OUT/runs.jsonl" 2>> "$OUT/errors.txt"; then
        echo "  failed; see $OUT/errors.txt" >&2
      fi
      cleanup_run_dir
      sync
      sleep 2
    done
  done
done

if command -v python3 >/dev/null; then
  python3 -I "$HERE/summarize.py" "$OUT/runs.jsonl" > "$OUT/summary.md"
  echo "summary: $OUT/summary.md"
else
  echo "python3 not found: summarize later with  python3 summarize.py $OUT/runs.jsonl"
fi
echo "results: $OUT"
