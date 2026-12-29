#!/usr/bin/env bash
# The 1.3.0 regression suite's single runner. See README.md.
#
#   run-all.sh --candidate <path-to-kividb | tag> [--label NAME] [--only 01,04]
#              [--engines v1_2_2,candidate,redis] [--record] [--candidate-commit SHA]
#              [--candidate-full <path-to-kividb built with lua,tls | tag>] [--min-cpus-only]
#              [--previous <tag | path>] [--previous-full <path>] [--previous-tag vX.Y.Z]
#              [--previous-commit SHA] [--pair-until <epoch seconds>]
#   FULL=1 run-all.sh ...      also the long configurations (17.5M keys with EX)
#
# A suite that declares Suite(..., min_cpus=N) is not run on a machine with
# fewer CPUs (env.json `needs_more_cpus`) unless --only names it, which makes
# the run INVALID. --min-cpus-only runs just those suites (on a machine big
# enough for all of them: exit 2 otherwise); the release gate needs such a run
# next to the full one.
#
# Configurations that need scripts (Config(lua=True)) run v1.2.2's `full`
# build and the --candidate-full binary; without it they are skipped.
#
# --previous: the release before the candidate's. The configurations with a
# failed row, and the two that always do (lib/compare.py PAIR_ALWAYS), then run
# again, it and the candidate in turn, five rounds each, and compare.py judges
# those rows a second time between the two (README.md, "Judged again beside the
# previous release"). A tag is its release tarball; for a build of it given as
# paths, say which with --previous-tag. --pair-until: no pair is started or left
# running past that time; one that is not finished clears nothing and makes the
# run INVALID.
#
# Each suite runs against v1.2.2 (the release tarball, SHA-256 checked), the
# candidate and Redis 8.10.x, one server at a time on this machine, each
# configuration on a fresh server. Results go to results/<label>/: summary.md,
# summary.json and raw.tar.gz. The exit status is 1 when a gate fails or the
# run is invalid (a suite or server failed, a recorded metric is missing, the
# VM or a reference binary differs); see lib/compare.py. --record writes the
# measured values into baseline.json, and refuses to on such a run.
#   ALLOW_VM_CHANGE=1          compare/record on another VM size than recorded
#   REGRESS_REDIS_SHA256=<sha> accept another redis-server than the pinned one
#   SCALE=0.01                 smoke run: tiny datasets, gates not checked
#   REGRESS_ALLOW_RUSTC=1      judge a candidate built by an older (or unreadable)
#                              rustc than v1.2.2 (otherwise INVALID): a deliberate check
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
export REGRESS_LIB=$here/lib
# shellcheck source=lib/engines.sh
source "$here/lib/engines.sh"

PREVIOUS= PREVIOUS_FULL= PREVIOUS_TAG= PREVIOUS_COMMIT= PAIR_UNTIL=
CANDIDATE= CANDIDATE_FULL= LABEL= ONLY= ENGINES=v1_2_2,candidate,redis RECORD= CAND_COMMIT= MIN_ONLY=0
REFERENCE_TAG=${REFERENCE_TAG:-v1.2.2}
SUITE_TIMEOUT=${SUITE_TIMEOUT:-1800}
while [ $# -gt 0 ]; do
  case $1 in
    --candidate) CANDIDATE=$2; shift 2 ;;
    --candidate-full) CANDIDATE_FULL=$2; shift 2 ;;
    --label) LABEL=$2; shift 2 ;;
    --only) ONLY=$2; shift 2 ;;
    --engines) ENGINES=$2; shift 2 ;;
    --record) RECORD=--record; shift ;;
    --candidate-commit) CAND_COMMIT=$2; shift 2 ;;
    --min-cpus-only) MIN_ONLY=1; shift ;;
    --previous) PREVIOUS=$2; shift 2 ;;
    --previous-full) PREVIOUS_FULL=$2; shift 2 ;;
    --previous-tag) PREVIOUS_TAG=$2; shift 2 ;;
    --previous-commit) PREVIOUS_COMMIT=$2; shift 2 ;;
    --pair-until) PAIR_UNTIL=$2; shift 2 ;;
    -h | --help) sed -n '2,40p' "$0"; exit 0 ;;
    *) echo "unknown argument $1" >&2; exit 2 ;;
  esac
done
[ -n "$CANDIDATE" ] || { echo "--candidate <path|tag> is required" >&2; exit 2; }
if [ -n "$PREVIOUS" ]; then
  [ -z "$RECORD" ] || { echo "--record and --previous do not go together: a baseline is recorded from the first judgement" >&2; exit 2; }
  [ -f "$PREVIOUS" ] || PREVIOUS_TAG=$PREVIOUS
  [ -n "$PREVIOUS_TAG" ] || { echo "--previous <path> needs --previous-tag" >&2; exit 2; }
  if [ -f "$PREVIOUS" ] && [ -z "$PREVIOUS_FULL" ] && [ -n "$CANDIDATE_FULL" ]; then
    echo "--previous <path> needs --previous-full beside --candidate-full" >&2; exit 2
  fi
  case ${PAIR_UNTIL:-0} in *[!0-9]*) echo "--pair-until takes seconds since the epoch" >&2; exit 2 ;; esac
fi
[ "$(uname -s)" = Linux ] || { echo "Linux only (VmRSS, io_uring)" >&2; exit 2; }
for e in ${ENGINES//,/ }; do
  case $e in v1_2_2 | candidate | redis) ;; *) echo "unknown engine $e" >&2; exit 2 ;; esac
done

# Which suites. Every --only entry must name a suite.
mapfile -t SUITES < <(cd "$here/suites" && ls [0-9][0-9]-*.py | sort)
[ ${#SUITES[@]} -gt 0 ] || { echo "no suites in $here/suites" >&2; exit 2; }
suite_matches() { case $1 in "$2" | "$2"-* | "$2".py) return 0 ;; esac; return 1; }
want_suite() {
  [ -z "$ONLY" ] && return 0
  local w
  for w in ${ONLY//,/ }; do suite_matches "$1" "$w" && return 0; done
  return 1
}
for w in ${ONLY//,/ }; do
  hit=
  for f in "${SUITES[@]}"; do suite_matches "${f%.py}" "$w" && hit=1; done
  [ -n "$hit" ] || { echo "--only $w names no suite (have: ${SUITES[*]%.py})" >&2; exit 2; }
done
want_engine() { case ",$ENGINES," in *",$1,"*) return 0 ;; esac; return 1; }

mkdir -p "$REGRESS_CACHE"
# Python: a venv with the pinned client.
VENV=$REGRESS_CACHE/venv
if [ ! -x "$VENV/bin/python" ] || ! cmp -s "$here/requirements.txt" "$VENV/.requirements"; then
  rm -rf "$VENV"
  python3 -m venv "$VENV"
  "$VENV/bin/pip" install -q --disable-pip-version-check -r "$here/requirements.txt"
  cp "$here/requirements.txt" "$VENV/.requirements"
fi
export PYTHON=$VENV/bin/python

# Engines.
declare -A BIN KIND
BIN[v1_2_2]=$(engines_fetch_release "$REFERENCE_TAG" default "$REGRESS_CACHE/releases")
BIN[candidate]=$(engines_resolve_candidate "$CANDIDATE" "$REGRESS_CACHE/releases")
# The lua,tls builds, for the configurations that need scripts (Config(lua=True)).
declare -A FULLBIN
FULLBIN[v1_2_2]=$(engines_fetch_release "$REFERENCE_TAG" full "$REGRESS_CACHE/releases")
if [ -n "$CANDIDATE_FULL" ]; then
  FULLBIN[candidate]=$(engines_resolve_candidate "$CANDIDATE_FULL" "$REGRESS_CACHE/releases" full)
fi
BIN[redis]=$(engines_resolve_redis "$REGRESS_CACHE/redis")
if [ -n "$PREVIOUS" ]; then
  BIN[previous]=$(engines_resolve_candidate "$PREVIOUS" "$REGRESS_CACHE/releases")
  if [ -n "$CANDIDATE_FULL" ]; then
    FULLBIN[previous]=$(engines_resolve_candidate "${PREVIOUS_FULL:-$PREVIOUS}" "$REGRESS_CACHE/releases" full)
  fi
fi
KIND[v1_2_2]=kividb KIND[candidate]=kividb KIND[redis]=redis
# redis-cli and redis-benchmark of the same build, for the suites that drive them.
export REGRESS_REDIS_SERVER=${BIN[redis]}
if [ -z "$CAND_COMMIT" ]; then
  CAND_COMMIT=$("${BIN[candidate]}" --version 2>/dev/null | head -1 || true)
fi
# Which allocator the candidate uses: the Lua builds (lua, full) link mimalloc,
# and suite 03 measures glibc malloc's give-back.
if grep -aq 'mimalloc' "$(readlink -f "${BIN[candidate]}")"; then CAND_ALLOC=mimalloc; else CAND_ALLOC=glibc; fi
export REGRESS_CANDIDATE_ALLOCATOR=$CAND_ALLOC
[ -n "$LABEL" ] || LABEL=run-$(date -u +%Y%m%d-%H%M%S)
OUT=$here/results/$LABEL
mkdir -p "$OUT"
rm -f "$OUT/results.jsonl"
WORK=$(mktemp -d "${TMPDIR:-/tmp}/kividb-regress-run.XXXXXX")
mkdir -p "$WORK/raw/logs"
CHILD=
# Self-hosted suites record each node's pid here (lib/nodes.py). If a suite is
# SIGKILLed its nodes are left running; reap_nodes kills those, and only those
# whose /proc/<pid>/cmdline still holds the binary the file names (a recycled
# pid is not touched). Never by process name.
export REGRESS_PIDDIR=$WORK/pids
mkdir -p "$REGRESS_PIDDIR"
reap_nodes() {
  local f pid bin
  for f in "$REGRESS_PIDDIR"/*; do
    [ -f "$f" ] || continue
    pid=${f##*/}
    bin=$(cat "$f" 2>/dev/null) || bin=
    if [ -n "$bin" ] && [ -r "/proc/$pid/cmdline" ] && tr '\0' ' ' <"/proc/$pid/cmdline" | grep -qF -- "$bin"; then
      echo "reaping leftover node $pid ($bin)" >&2
      kill -TERM "$pid" 2>/dev/null || true
      sleep 1
      if [ -r "/proc/$pid/cmdline" ] && tr '\0' ' ' <"/proc/$pid/cmdline" | grep -qF -- "$bin"; then
        kill -KILL "$pid" 2>/dev/null || true
      fi
    fi
    rm -f "$f"
  done
}
trap '[ -n "$CHILD" ] && kill "$CHILD" 2>/dev/null; reap_nodes; engine_stop; rm -rf "$WORK"' EXIT
trap 'exit 130' INT TERM

FAILURES=$WORK/failures.txt EXPECTED=$WORK/expected.jsonl
: >"$FAILURES"
: >"$EXPECTED"
status=0
fail() { echo "!!! $*" >&2; echo "$*" >>"$FAILURES"; status=1; }

vm_size() {
  curl -fs -m 2 -H Metadata:true "http://169.254.169.254/metadata/instance/compute/vmSize?api-version=2021-02-01&format=text" 2>/dev/null ||
    curl -fs -m 2 http://169.254.169.254/latest/meta-data/instance-type 2>/dev/null || echo "${VM_SIZE:-unknown}"
}

# Assigned empty: under set -u an unassigned associative array is "unbound".
declare -A CSECS=() SECS=() NEEDS_MORE=() BELOW_MIN=() SUITE_MIN=()
SKIPPED=()
# The CPUs this run may use: the affinity count (nproc), capped by a cgroup
# CPU quota (cpu.max "<quota> <period>", floored). env.json records this one.
cpus_usable() {
  local n q p
  n=$(nproc)
  if read -r q p < /sys/fs/cgroup/cpu.max 2>/dev/null && [ "$q" != max ] && [ "${p:-0}" -gt 0 ]; then
    q=$((q / p)); [ "$q" -lt 1 ] && q=1; [ "$q" -lt "$n" ] && n=$q
  fi
  echo "$n"
}
NPROC=$(cpus_usable)
export REGRESS_NPROC=$NPROC
named_in_only() { # suite -> 0 if an --only entry names it
  local w
  for w in ${ONLY//,/ }; do suite_matches "$1" "$w" && return 0; done
  return 1
}
ran=0
for f in "${SUITES[@]}"; do
  suite=${f%.py}
  want_suite "$suite" || continue
  # A suite that fails to import or to list its configurations fails the run.
  if ! cfgs=$("$PYTHON" "$here/suites/$f" --configs </dev/null) || [ -z "$cfgs" ]; then
    echo "=== $suite"
    fail "$suite: --configs failed or listed nothing"
    continue
  fi
  # The CPUs the suite needs (Suite(..., min_cpus=N)): below that the load
  # generator, not the server, is what it measures.
  min=$("$PYTHON" -c 'import json,sys;print(int(json.loads(sys.argv[1].splitlines()[0]).get("min_cpus", 0) or 0))' "$cfgs")
  [ "$min" -gt 0 ] && SUITE_MIN[$suite]=$min
  if [ "$MIN_ONLY" = 1 ] && [ "$min" -eq 0 ]; then
    continue
  fi
  if [ "$min" -gt "$NPROC" ]; then
    if [ "$MIN_ONLY" = 1 ]; then
      echo "--min-cpus-only: $suite needs $min CPUs and this machine has $NPROC" >&2
      exit 2
    fi
    if ! named_in_only "$suite"; then
      echo "=== $suite: not run (needs $min CPUs, this machine has $NPROC; run it with --min-cpus-only on one that big)"
      NEEDS_MORE[$suite]=$min
      continue
    fi
    echo "!!! $suite needs $min CPUs and this machine has $NPROC: run because --only names it; the run is not valid for the gate" >&2
    BELOW_MIN[$suite]=$min
  fi
  echo "=== $suite"
  s0=$(date +%s)
  while IFS= read -r cfg; do
    name=$("$PYTHON" -c 'import json,sys;print(json.loads(sys.argv[1])["name"])' "$cfg")
    io=$("$PYTHON" -c 'import json,sys;print(json.loads(sys.argv[1])["io"])' "$cfg")
    threads=$("$PYTHON" -c 'import json,sys;print(json.loads(sys.argv[1])["threads"])' "$cfg")
    engs=$("$PYTHON" -c 'import json,sys;print(" ".join(json.loads(sys.argv[1])["engines"]))' "$cfg")
    selfh=$("$PYTHON" -c 'import json,sys;print(int(json.loads(sys.argv[1]).get("self_hosted", False)))' "$cfg")
    lua=$("$PYTHON" -c 'import json,sys;print(int(json.loads(sys.argv[1]).get("lua", False)))' "$cfg")
    if [ "$lua" = 1 ] && [ -z "$CANDIDATE_FULL" ] && want_engine candidate; then
      echo "--- $suite $name: skipped (needs scripts: pass --candidate-full <lua,tls build>)"
      SKIPPED+=("$suite/$name")
      continue
    fi
    "$PYTHON" -c 'import json,sys;c=json.loads(sys.argv[1]);print(json.dumps({"suite":sys.argv[2],"config":c["name"],"engines":c["engines"],"lua":bool(c.get("lua"))}))' \
      "$cfg" "$suite" >>"$EXPECTED"
    for e in $engs; do
      want_engine "$e" || continue
      echo "--- $suite $name $e"
      ran=$((ran + 1))
      e0=$(date +%s)
      bin=${BIN[$e]}
      [ "$lua" = 1 ] && [ -n "${FULLBIN[$e]:-}" ] && bin=${FULLBIN[$e]}
      srv=()
      if [ "$selfh" = 1 ]; then
        # The suite starts (and always stops) its own servers from --bin.
        ENGINE_LOG=/dev/null
      else
        engine_start "${KIND[$e]}" "$bin" "$io" "$threads" || { fail "$suite $name $e: server did not start"; continue; }
        srv=(--port "$ENGINE_PORT" --pid "$ENGINE_PID")
      fi
      # In the background and waited for, so that a signal stops the run at once.
      timeout "$SUITE_TIMEOUT" "$PYTHON" "$here/suites/$f" --config "$name" --engine "$e" \
        --kind "${KIND[$e]}" "${srv[@]}" --bin "$bin" --out "$WORK" </dev/null &
      CHILD=$!
      rc=0
      wait "$CHILD" || rc=$?
      CHILD=
      reap_nodes
      [ $rc -eq 0 ] || fail "$suite $name $e: suite exited $rc"
      tail -c 65536 "$ENGINE_LOG" >"$WORK/raw/logs/$suite-$name-$e.log" 2>/dev/null || true
      engine_stop
      CSECS[$suite/$name/$e]=$(($(date +%s) - e0))
    done
  done <<<"$cfgs"
  SECS[$suite]=$(($(date +%s) - s0))
  echo "=== $suite took ${SECS[$suite]} s"
done
if [ "$MIN_ONLY" = 1 ] && [ ${#SUITE_MIN[@]} -eq 0 ]; then
  echo "--min-cpus-only: no suite declares min_cpus; nothing to run (and nothing the release gate needs)"
  rmdir "$OUT" 2>/dev/null || true
  exit 0
fi
[ $ran -gt 0 ] || fail "nothing ran (--only $ONLY, --engines $ENGINES)"
if [ -f "$WORK/results.jsonl" ]; then cp "$WORK/results.jsonl" "$OUT/results.jsonl"; fi

# Where and what: env.json.
{
  secs=$(for k in "${!SECS[@]}"; do printf '"%s": %s,' "$k" "${SECS[$k]}"; done)
  jmap() { # name of an associative array -> {"k": v, ...}
    local -n m=$1
    local k s=
    for k in "${!m[@]}"; do s+="\"$k\": ${m[$k]},"; done
    echo "{${s%,}}"
  }
  export REGRESS_NEEDS_MORE_CPUS=$(jmap NEEDS_MORE) REGRESS_BELOW_MIN_CPUS=$(jmap BELOW_MIN) \
    REGRESS_SUITE_MIN_CPUS=$(jmap SUITE_MIN) REGRESS_MIN_CPUS_ONLY=$MIN_ONLY
  "$PYTHON" - "$OUT/env.json" "$LABEL" "$CAND_COMMIT" "{${secs%,}}" "$(vm_size)" \
    "${BIN[v1_2_2]}" "${BIN[candidate]}" "${BIN[redis]}" "$FAILURES" "$EXPECTED" "$ENGINES" \
    "${SCALE:-1}" "${FULL:-0}" "$ONLY" "$CAND_ALLOC" "${FULLBIN[v1_2_2]}" "${FULLBIN[candidate]:-}" \
    "${SKIPPED[*]:-}" <<'EOF'
import json, sys, os, platform, subprocess, hashlib, datetime, re
(out, label, commit, secs, vm, b122, bcand, bredis, failures, expected, engines,
 scale, full, only, alloc, b122full, bcandfull, skipped) = sys.argv[1:19]
def sha(p):
    h = hashlib.sha256()
    with open(os.path.realpath(p), "rb") as f:
        for blk in iter(lambda: f.read(1 << 20), b""):
            h.update(blk)
    return h.hexdigest()
def ver(p):
    try:
        return subprocess.run([p, "--version"], capture_output=True, text=True, timeout=10).stdout.strip().splitlines()[0]
    except Exception as e:
        return "?"
def rustc(p):
    # The compiler named in the binary's .comment section ("rustc version
    # 1.100.0 (...)"). Two builds of the same code by two Rust releases
    # differed by 10-30 % on script and PUBLISH rows (#900): compare.py warns
    # when the candidate's differs from v1.2.2's.
    try:
        with open(os.path.realpath(p), "rb") as f:
            m = re.search(rb"rustc version ([0-9][0-9A-Za-z.\-]*)", f.read())
        return m.group(1).decode() if m else None
    except Exception:
        return None
cpu = "?"
try:
    cpu = next(l.split(":", 1)[1].strip() for l in open("/proc/cpuinfo") if l.startswith("model name"))
except Exception:
    pass
# Indicative only: best of 3 of a fixed sha256 loop, to tell a slow host from a fast one at a glance.
calib = None
try:
    import time
    best = None
    for _ in range(3):
        t = time.perf_counter()
        d = b"x" * 64
        for _ in range(200000):
            d = hashlib.sha256(d).digest()
        best = min(best or 1e9, time.perf_counter() - t)
    calib = round(best * 1000, 1)
except Exception:
    pass
import redis
env = {
    "label": label, "date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d"),
    "vm": vm, "cpu": cpu, "nproc": int(os.environ.get("REGRESS_NPROC") or os.cpu_count()), "cpu_count": os.cpu_count(), "calib_ms": calib, "kernel": platform.release(),
    "glibc": platform.libc_ver()[1], "python": platform.python_version(), "redis_py": redis.__version__,
    "candidate_commit": commit, "candidate_allocator": alloc, "suite_seconds": json.loads(secs),
    "scale": scale, "full": full, "only": only, "engines_selected": engines.split(","),
    "failures": [l.strip() for l in open(failures) if l.strip()],
    "expected": [json.loads(l) for l in open(expected) if l.strip()],
    "engines": {k: {"path": p, "sha256": sha(p), "version": ver(p), "rustc": rustc(p) if k != "redis" else None}
                for k, p in (("v1_2_2", b122), ("candidate", bcand), ("redis", bredis),
                             ("v1_2_2_full", b122full), ("candidate_full", bcandfull)) if p},
    "skipped_configs": skipped.split(),
    "rustc_override": os.environ.get("REGRESS_ALLOW_RUSTC", "") not in ("", "0"),
    # ALLOW_VM_CHANGE=1: judged on another VM size than the recorded one.
    "allow_vm_change": os.environ.get("ALLOW_VM_CHANGE", "") not in ("", "0"),
    # Redis built here from its release tarball: the tarball's checked SHA-256
    # (lib/engines.sh), which is what is pinned for such a build.
    "redis_source_sha256": (open(os.path.join(os.path.dirname(os.path.dirname(os.path.realpath(bredis))), "SOURCE_SHA256")).read().strip()
                            if os.path.exists(os.path.join(os.path.dirname(os.path.dirname(os.path.realpath(bredis))), "SOURCE_SHA256")) else None),
    # Suites that declare min_cpus: not run on this smaller machine
    # (needs_more_cpus), run below it because --only named them (not valid
    # for the gate), and what every declaring suite needs.
    "needs_more_cpus": json.loads(os.environ.get("REGRESS_NEEDS_MORE_CPUS") or "{}"),
    "ran_below_min_cpus": json.loads(os.environ.get("REGRESS_BELOW_MIN_CPUS") or "{}"),
    "suite_min_cpus": json.loads(os.environ.get("REGRESS_SUITE_MIN_CPUS") or "{}"),
    "min_cpus_only": os.environ.get("REGRESS_MIN_CPUS_ONLY") == "1",
}
env["run_failed"] = bool(env["failures"])
json.dump(env, open(out, "w"), indent=1)
EOF
}

# ── Again beside the previous release ────────────────────────────────────
# What compare.py plans from the results so far, a configuration at a time, its
# rounds together: a machine drifts over hours, and a pair must not.
pair_left() { if [ "${PAIR_UNTIL:-0}" -gt 0 ]; then echo $((PAIR_UNTIL - $(date +%s))); else echo 999999; fi; }
pair_run() { # build bin suite config io threads self_hosted rows out -> 0 if the suite ran
  local build=$1 bin=$2 suite=$3 name=$4 io=$5 threads=$6 selfh=$7 rows=$8 out=$9 rc=0 left
  local srv=()
  left=$(pair_left)
  [ "$left" -gt 0 ] || return 1
  if [ "$selfh" = 1 ]; then
    ENGINE_LOG=/dev/null
  else
    engine_start kividb "$bin" "$io" "$threads" || return 1
    srv=(--port "$ENGINE_PORT" --pid "$ENGINE_PID")
  fi
  left=$(pair_left)  # again: the server took its time to start
  if [ "$left" -le 0 ]; then engine_stop; return 1; fi
  # --engine candidate for both: a suite may do something else for v1.2.2.
  REGRESS_ROWS=$rows timeout $((left < SUITE_TIMEOUT ? left : SUITE_TIMEOUT)) "$PYTHON" "$here/suites/$suite.py" \
    --config "$name" --engine candidate --kind kividb "${srv[@]}" --bin "$bin" --out "$out" </dev/null &
  CHILD=$!
  wait "$CHILD" || rc=$?
  CHILD=
  reap_nodes
  [ $rc -eq 0 ] || tail -c 65536 "$ENGINE_LOG" >"$WORK/raw/logs/paired-$build-$suite-$name.log" 2>/dev/null || true
  engine_stop
  # The time covers the whole round: one that ended past it does not count.
  [ "$(pair_left)" -gt 0 ] || return 1
  return $rc
}
if [ -n "$PREVIOUS" ]; then
  echo "=== again beside $PREVIOUS_TAG"
  p0=$(date +%s)
  : >"$WORK/stopped.tsv"
  "$PYTHON" "$here/lib/compare.py" "$OUT" --baseline "$here/baseline.json" --plan-pairs >"$WORK/plan.tsv"
  PAIR_N=$("$PYTHON" -c 'import sys; sys.path.insert(0, sys.argv[1]); import compare; print(compare.PAIR_ROUNDS)' "$here/lib")
  # The ones that always run come first, then the quickest: what time is left
  # judges as many rows as it can.
  while IFS=$'\t' read -r config rows why; do
    key=1
    [ "$why" != always ] || key=0
    printf '%s\t%s\t%s\t%s\n' "$key" "${CSECS[$config/candidate]:-0}" "$config" "$rows"
  done <"$WORK/plan.tsv" | sort -n -k1,1 -k2,2 >"$WORK/order.tsv"
  while IFS=$'\t' read -r _ took config rows <&3; do
    suite=${config%%/*} name=${config#*/}
    [ "$rows" != "*" ] || rows=
    IFS=$'\t' read -r io threads selfh lua < <("$PYTHON" "$here/suites/$suite.py" --configs </dev/null | "$PYTHON" -c '
import json, sys
c = next(c for c in map(json.loads, sys.stdin) if c["name"] == sys.argv[1])
print(c["io"], c["threads"], int(c.get("self_hosted", False)), int(c.get("lua", False)), sep="\t")' "$name")
    pb=${BIN[previous]} cb=${BIN[candidate]}
    if [ "$lua" = 1 ]; then pb=${FULLBIN[previous]} cb=${FULLBIN[candidate]}; fi
    echo "--- $config: ${rows:-every row}; $(pair_left) s left"
    # Not begun when a round would not fit, going by the first run's time.
    if [ "$(pair_left)" -lt $((2 * took)) ]; then
      printf '%s\tno time left: not begun\n' "$config" >>"$WORK/stopped.tsv"
      echo "!!! $config: no time left" >&2
      continue
    fi
    for ((r = 1; r <= PAIR_N; r++)); do
      r0=$(date +%s)
      order="previous candidate"
      [ $((r % 2)) = 1 ] || order="candidate previous"
      for b in $order; do
        bin=$pb
        [ "$b" = previous ] || bin=$cb
        po=$WORK/pair/$suite-$name-$b-$r
        mkdir -p "$po"
        if ! pair_run "$b" "$bin" "$suite" "$name" "$io" "$threads" "$selfh" "$rows" "$po" >"$po/log" 2>&1; then
          tail -3 "$po/log" >&2 || true
          why="round $r of the $b build failed"
          [ "$(pair_left)" -gt 0 ] || why="time ran out in round $r of $PAIR_N"
          printf '%s\t%s\n' "$config" "$why" >>"$WORK/stopped.tsv"
          echo "!!! $config: $why" >&2
          break 2
        fi
        "$PYTHON" -c '
import json, sys
for l in open(sys.argv[1]):
    print(json.dumps(dict(json.loads(l), round=int(sys.argv[2]), build=sys.argv[3])))' \
          "$po/results.jsonl" "$r" "$b" >>"$WORK/raw/paired.jsonl"
      done
      each=$(($(date +%s) - r0))
      if [ "$r" -lt "$PAIR_N" ] && [ "$(pair_left)" -lt $((each * (PAIR_N - r))) ]; then
        printf '%s\tno time left for the last %s rounds, of %s s each\n' "$config" $((PAIR_N - r)) "$each" >>"$WORK/stopped.tsv"
        echo "!!! $config: no time left after round $r" >&2
        break
      fi
    done
  done 3<"$WORK/order.tsv"
  "$PYTHON" - "$OUT/env.json" "$PREVIOUS_TAG" "$PREVIOUS_COMMIT" "$PREVIOUS" "$(($(date +%s) - p0))" \
    "${PAIR_UNTIL:-0}" "$WORK/stopped.tsv" "${BIN[previous]}" "${FULLBIN[previous]:-}" <<'EOF'
import hashlib, json, os, re, sys
path, tag, commit, given, secs, until, stopped, b, bfull = sys.argv[1:10]
def about(p):
    data = open(os.path.realpath(p), "rb").read()
    m = re.search(rb"rustc version ([0-9][0-9A-Za-z.\-]*)", data)
    return {"path": p, "sha256": hashlib.sha256(data).hexdigest(), "rustc": m.group(1).decode() if m else None}
env = json.load(open(path))
env["paired"] = {
    "previous_tag": tag, "previous_commit": commit or None,
    "previous_build": "built from its tag" if os.path.isfile(given) else "its release tarball",
    "seconds": int(secs), "until": int(until) or None,
    "engines": {k: about(p) for k, p in (("previous", b), ("previous_full", bfull)) if p},
    "stopped": [dict(zip(("config", "why"), l.rstrip("\n").split("\t"))) for l in open(stopped)]}
json.dump(env, open(path, "w"), indent=1)
EOF
  if [ -f "$WORK/raw/paired.jsonl" ]; then cp "$WORK/raw/paired.jsonl" "$OUT/"; fi
  echo "=== beside $PREVIOUS_TAG took $(($(date +%s) - p0)) s"
fi

# One small tarball of the raw files; the summaries next to it.
cp "$OUT/env.json" "$WORK/raw/"
[ -f "$OUT/results.jsonl" ] && cp "$OUT/results.jsonl" "$WORK/raw/"
tar -czf "$OUT/raw.tar.gz" -C "$WORK" raw
# compare.py also judges an empty or failed run (INVALID) and refuses --record on it.
set +e
"$PYTHON" "$here/lib/compare.py" "$OUT" --baseline "$here/baseline.json" --label "$LABEL" $RECORD \
  ${ALLOW_VM_CHANGE:+--allow-vm-change}
cmp=$?
set -e
[ $cmp -ne 0 ] && status=$cmp
rm -f "$OUT/results.jsonl" "$OUT/paired.jsonl"  # they are inside raw.tar.gz
echo "results: $OUT"
exit $status
