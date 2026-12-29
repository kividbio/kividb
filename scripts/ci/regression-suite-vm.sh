#!/usr/bin/env bash
# Runs on the throwaway Azure VM of .github/workflows/regression-suite.yml
# (Ubuntu 24.04, Standard_D4s_v5, nothing installed): builds the candidate and
# runs the regression suite on it. Not for a laptop.
#
# Expects in $HOME: cand.tar (the candidate's source tree) and harness.tar (the
# suite's directory, e.g. benchmarks/1.3.0/regressions/, with its path, and
# the harnesses suites run next to it: benchmarks/1.3.0/vector-sets,
# benchmarks/redisvl-compat).
# Settings (environment): SUITE_DIR (path of the suite in harness.tar), LABEL,
# CAND_COMMIT, CAND_TAG (optional: a release tag such as v1.3.0 used as the candidate, no build; cand.tar is then not read), ONLY (comma list, optional), FULL (1 for the long configurations),
# RECORD (1: `run-all.sh --record`, to write the baseline), MIN_CPUS_ONLY (1: only the suites that declare min_cpus, `run-all.sh
# --min-cpus-only`, on the workflow's second machine, a Standard_D8s_v5).
# PREV_TAG, PREV_COMMIT (optional: the release before the candidate's, for
# `run-all.sh --previous`; its source tree in prev.tar), RUN_MINUTES (no round
# beside it runs past that many minutes from this script's start: 330).
# What the suites need and the image does not have is installed here, every
# download pinned by SHA-256 or image digest, and checked before the long build
# (see "requirements" below); an unmet one stops the run in minutes, not after
# the 20-minute build.
# Writes the suite's exit status to $HOME/run.exit; the results are in
# $HOME/harness/$SUITE_DIR/results/$LABEL.
set -uo pipefail

started=$(date +%s)
cd "$HOME"
rc=1
finish() { echo "$rc" >"$HOME/run.exit"; }
trap finish EXIT
: "${SUITE_DIR:?}" "${LABEL:?}" "${CAND_COMMIT:?}"

# Open files: a login shell gives 1024 (hard limit 1048576); 15-brpop-many-keys
# holds 4,000 connections, 55-idle-connection-memory raises Redis's maxclients
# to 20,000. The servers and the suites started below inherit it.
ulimit -n 1048576 2>/dev/null || ulimit -n "$(ulimit -H -n)" || true

export DEBIAN_FRONTEND=noninteractive
echo "=== packages"
# First boot: cloud-init and unattended upgrades may hold the apt lock.
cloud-init status --wait >/dev/null 2>&1 || true
sudo apt-get -o DPkg::Lock::Timeout=600 update -q
sudo apt-get -o DPkg::Lock::Timeout=600 install -y -q build-essential git curl pkg-config libssl-dev python3-venv xz-utils || exit 1
# For 60-instruction-counts (valgrind with perl's callgrind_annotate, and the 7.0.x
# redis-cli and redis-benchmark its counts were measured with) and 61-eviction-soak.
sudo apt-get -o DPkg::Lock::Timeout=600 install -y -q valgrind perl redis-tools || exit 1
# For 26-vector-sets-ann: the .NET 10 runtime Garnet needs (framework-dependent build).
# For the Redis modules (redisbloom.so, redisearch.so, rejson.so): docker, to take them out of the pinned redis:8.10.2 image.
sudo apt-get -o DPkg::Lock::Timeout=600 install -y -q dotnet-runtime-10.0 docker.io || exit 1
# memtier_benchmark 2.6.1 (suites 18, 20, 28, 34, 40, 61 need it): built here when the image has none.
if ! command -v memtier_benchmark >/dev/null 2>&1; then
  sudo apt-get -o DPkg::Lock::Timeout=600 install -y -q autoconf automake libpcre3-dev libevent-dev zlib1g-dev || exit 1
  memtier_src=$(mktemp -d)
  git clone -q --depth 1 --branch 2.6.1 https://github.com/redis/memtier_benchmark.git "$memtier_src" || exit 1
  (cd "$memtier_src" && autoreconf -ivf >/dev/null && ./configure >/dev/null && make -j"$(nproc)" >/dev/null && sudo make install >/dev/null) || exit 1
fi

echo "=== requirements: Garnet, the Redis modules"
# Everything below is pinned; a download that does not match its pin stops the run.
REGRESS_CACHE=$HOME/.cache/kividb-regress
export REGRESS_CACHE
mkdir -p "$REGRESS_CACHE"

# 26-vector-sets-ann: Garnet v2.2.13 (README.md of the suite), SHA-256 of the tarball.
GARNET_URL=https://github.com/microsoft/garnet/releases/download/v2.2.13/linux-x64-based.tar.xz
GARNET_SHA256=23a4f19d5ffd1c533f1db7cc9ef4c00a5f811aa2914544cc819fd23215fa557c
garnet_dir=$REGRESS_CACHE/garnet-2.2.13
if [ ! -x "$garnet_dir/net10.0/GarnetServer" ]; then
  rm -rf "$garnet_dir"; mkdir -p "$garnet_dir"
  curl -fsSL --retry 3 -o "$garnet_dir.tar.xz" "$GARNET_URL" || { echo "cannot fetch $GARNET_URL"; exit 1; }
  got=$(sha256sum "$garnet_dir.tar.xz" | cut -d' ' -f1)
  [ "$got" = "$GARNET_SHA256" ] || { echo "SHA-256 of the Garnet tarball is $got, not the pinned $GARNET_SHA256"; exit 1; }
  tar -xJf "$garnet_dir.tar.xz" -C "$garnet_dir" || exit 1
fi
export DOTNET_ROOT=/usr/lib/dotnet
export GARNET_SERVER=$garnet_dir/net10.0/GarnetServer

# 28, 41, 45, 51, 64 (redisearch.so), 45 (rejson.so), 62 (redisbloom.so): the modules of the
# redis:8.10.2 image, by the digest of its multi-platform index; each file is
# checked against its SHA-256 (linux/amd64 build).
REDIS_IMAGE=redis@sha256:97ec88159e6d7cfb5ddef9015386087d58a912de80112f06ebdfa78fa5989901
mod_dir=$REGRESS_CACHE/redis-8.10.2-modules
declare -A MOD_SHA256=(
  [redisbloom.so]=d086c7234111f252e3beed54b0ad5d5af8244f59847792a4e8964d08e51c7b3f
  [redisearch.so]=f104e1cc8e69d322cae3bc76aa87aa4e2c276bc3e3ca56b9cc02855043efa99f
  [rejson.so]=79dff208b6b64769630c0f849722c48e8c8acba1980d74c08f0e1b2868c1e5bf
)
mods_ok() {
  local m
  for m in "${!MOD_SHA256[@]}"; do
    [ -f "$mod_dir/$m" ] && [ "$(sha256sum "$mod_dir/$m" | cut -d' ' -f1)" = "${MOD_SHA256[$m]}" ] || return 1
  done
}
if ! mods_ok; then
  rm -rf "$mod_dir"; mkdir -p "$mod_dir"
  sudo docker pull -q "$REDIS_IMAGE" >/dev/null || { echo "cannot pull $REDIS_IMAGE"; exit 1; }
  cid=$(sudo docker create "$REDIS_IMAGE") || exit 1
  for m in "${!MOD_SHA256[@]}"; do
    sudo docker cp "$cid:/usr/local/lib/redis/modules/$m" "$mod_dir/$m" || { sudo docker rm "$cid" >/dev/null; echo "no $m in $REDIS_IMAGE"; exit 1; }
  done
  sudo docker rm "$cid" >/dev/null
  sudo chown -R "$(id -u):$(id -g)" "$mod_dir"
  mods_ok || { echo "a module taken from $REDIS_IMAGE does not match its pinned SHA-256:"; sha256sum "$mod_dir"/*.so; exit 1; }
fi
export REGRESS_REDISBLOOM_SO=$mod_dir/redisbloom.so
export REGRESS_REDISEARCH_SO=$mod_dir/redisearch.so
export REGRESS_REDISJSON_SO=$mod_dir/rejson.so

echo "=== preflight: what the suites need (stops here, before the build, when one is absent)"
unmet=()
need_cmd() { command -v "$1" >/dev/null 2>&1 || unmet+=("command $1"); }
need_file() { [ -x "$2" ] || unmet+=("$1 ($2 is not an executable file)"); }
for t in cc make git curl python3 perl valgrind callgrind_annotate callgrind_control redis-cli redis-benchmark memtier_benchmark; do need_cmd "$t"; done
need_file GARNET_SERVER "${GARNET_SERVER:-}"
for v in REGRESS_REDISBLOOM_SO REGRESS_REDISEARCH_SO REGRESS_REDISJSON_SO; do [ -f "${!v:-}" ] || unmet+=("$v (${!v:-unset} is not a file)"); done
# 13-cluster-reshard: redis-cli 7.0.x (Ubuntu 24.04's redis-tools is 7.0.15).
rc_v=$(redis-cli --version 2>/dev/null | sed -n 's/^redis-cli \([0-9]*\.[0-9]*\).*/\1/p')
[ "$rc_v" = 7.0 ] || unmet+=("redis-cli 7.0.x (found '${rc_v:-none}')")
# 15-brpop-many-keys, 55-idle-connection-memory.
[ "$(ulimit -n)" -ge 100000 ] || unmet+=("open-file limit of at least 100000 (ulimit -n is $(ulimit -n))")
# Two cargo target directories, the datasets of 26 (3.6 GB), the Redis build and the soak's AOF files.
free_gb=$(df -BG --output=avail "$HOME" | tail -1 | tr -dc 0-9)
[ "$free_gb" -ge 50 ] || unmet+=("50 GB free on the disk of $HOME (${free_gb} GB)")
# The datasets of 26-vector-sets-ann are fetched by the suite (SHA-256 checked there): the hosts must
# answer, when that suite is to run (REGRESS_SKIP_DATASET_CHECK=1 skips the check).
# Same revision as benchmarks/*/regressions/lib/f32data.py.
cohere_url=https://huggingface.co/datasets/YoKONCy/Cohere-1M-wikipedia-768d/resolve/25ad59fd88a30aec3370cbc4c46dcbfc1e19591f/cohere_test.f32
# run-all.sh's own rule for --only: an entry w selects suite N when N is w, w-*, or w.py (no entry: every suite).
suite_selected() {
  local name=$1 w
  [ -z "${ONLY:-}" ] && return 0
  for w in ${ONLY//,/ }; do
    case $name in "$w" | "$w"-* | "$w".py) return 0 ;; esac
  done
  return 1
}
if [ "${REGRESS_SKIP_DATASET_CHECK:-0}" != 1 ] && { suite_selected 26-vector-sets-ann || suite_selected 44-vector-sets-hnsw; }; then
  for u in https://ann-benchmarks.com/glove-100-angular.hdf5 "$cohere_url"; do
    curl -fsSL -m 30 -r 0-0 -o /dev/null "$u" || unmet+=("dataset host of suites 26 and 44 does not answer: $u")
  done
fi
if [ "${#unmet[@]}" -gt 0 ]; then
  echo "The suite cannot run on this machine. Not met:"
  printf '  - %s\n' "${unmet[@]}"
  exit 1
fi
echo "ok: ulimit -n $(ulimit -n), $free_gb GB free, redis-cli $rc_v, GARNET_SERVER=$GARNET_SERVER"
echo "ok: modules $(basename "$REGRESS_REDISBLOOM_SO") $(basename "$REGRESS_REDISEARCH_SO") $(basename "$REGRESS_REDISJSON_SO") from $REDIS_IMAGE"

echo "=== unpack"
rm -rf cand harness
mkdir cand harness
[ -n "${CAND_TAG:-}" ] || tar -xf cand.tar -C cand
tar -xf harness.tar -C harness
HERE=$HOME/harness/$SUITE_DIR
[ -x "$HERE/run-all.sh" ] || chmod +x "$HERE/run-all.sh"


echo "=== redis 8.10.2 (built from its release tarball, SHA-256 checked against the pin in lib/engines.sh)"
# shellcheck source=/dev/null
source "$HERE/lib/engines.sh"
REDIS_BIN=$(engines_resolve_redis "$REGRESS_CACHE/redis") || exit 1
export REDIS_SERVER=$REDIS_BIN
# Informational: a binary built here differs from the VM image's pinned one;
# compare.py accepts it because its source tarball matched the pin.
echo "redis-server: $REDIS_BIN sha256 $(sha256sum "$REDIS_BIN" | cut -d' ' -f1)"

install_rust() {
  if ! command -v cargo >/dev/null 2>&1 && [ ! -x "$HOME/.cargo/bin/cargo" ]; then
    curl -fsSL --retry 3 https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none || return 1
  fi
  export PATH="$HOME/.cargo/bin:$PATH"
}
rustc_of() { # binary -> the Rust release that built it, from its .comment section
  python3 -c 'import os,re,sys
m = re.search(rb"rustc version ([0-9][0-9A-Za-z.\-]*)", open(os.path.realpath(sys.argv[1]), "rb").read())
print(m.group(1).decode() if m else "")' "$1"
}

if [ -n "${CAND_TAG:-}" ]; then
  # The candidate is a published release (its tarballs, SHA-256 checked by run-all.sh): nothing to build.
  CAND_BIN=$CAND_TAG CAND_FULL_BIN=$CAND_TAG
else
echo "=== rust"
install_rust || exit 1

echo "=== build candidate ($CAND_COMMIT)"
# The toolchain the candidate pins (rust-toolchain.toml), as its own CI uses.
(cd cand && cargo build --release --locked) || exit 1
CAND_BIN=$HOME/cand/target/release/kividb
[ -x "$CAND_BIN" ] || { echo "no $CAND_BIN"; exit 1; }
"$CAND_BIN" --version | head -1
# The lua,tls build too, for the configurations that need scripts (run-all.sh
# --candidate-full; without it they are skipped and the release gate refuses
# the run). Its own target dir: a features change would rebuild in place.
(cd cand && cargo build --release --locked --features lua,tls --target-dir target-full) || exit 1
CAND_FULL_BIN=$HOME/cand/target-full/release/kividb
[ -x "$CAND_FULL_BIN" ] || { echo "no $CAND_FULL_BIN"; exit 1; }
"$CAND_FULL_BIN" --version | head -1
fi

echo "=== suite"
args=(--candidate "$CAND_BIN" --candidate-full "$CAND_FULL_BIN" --candidate-commit "$CAND_COMMIT" --label "$LABEL")
[ -n "${ONLY:-}" ] && args+=(--only "$ONLY")
[ "${MIN_CPUS_ONLY:-0}" = 1 ] && args+=(--min-cpus-only)
[ "${RECORD:-0}" = 1 ] && args+=(--record)
if [ -n "${PREV_TAG:-}" ] && [ "${RECORD:-0}" != 1 ]; then
  args+=(--previous-commit "${PREV_COMMIT:-}" --pair-until $((started + ${RUN_MINUTES:-330} * 60)))
  PREV_BIN=$(engines_fetch_release "$PREV_TAG" default "$REGRESS_CACHE/releases") || exit 1
  CAND_FILE=$(engines_resolve_candidate "$CAND_BIN" "$REGRESS_CACHE/releases") || exit 1
  want=$(rustc_of "$CAND_FILE")
  if [ "$(rustc_of "$PREV_BIN")" = "$want" ]; then
    echo "=== $PREV_TAG: its release tarballs (rustc $want, as the candidate)"
    args+=(--previous "$PREV_TAG")
  else
    # Another Rust release makes other code of the same source: by up to 10 %
    # or more on some rows. So both sides are built by the candidate's.
    echo "=== $PREV_TAG: built here with rustc $want (its release: $(rustc_of "$PREV_BIN"))"
    install_rust || exit 1
    rm -rf prev && mkdir prev && tar -xf prev.tar -C prev || exit 1
    export RUSTUP_TOOLCHAIN=$want
    (cd prev && cargo build --release --locked >../prev-default.log 2>&1) &
    b1=$!
    (cd prev && cargo build --release --locked --features lua,tls --target-dir target-full >../prev-full.log 2>&1) &
    b2=$!
    wait "$b1" || { tail -5 prev-default.log; exit 1; }
    wait "$b2" || { tail -5 prev-full.log; exit 1; }
    unset RUSTUP_TOOLCHAIN
    args+=(--previous "$HOME/prev/target/release/kividb" --previous-full "$HOME/prev/target-full/release/kividb"
      --previous-tag "$PREV_TAG")
  fi
fi
export FULL=${FULL:-0}
"$HERE/run-all.sh" "${args[@]}"
rc=$?
echo "=== run-all.sh exit $rc"

# What the machine was made of, next to the numbers: baselines are tied to it.
# (After run-all.sh, so only env.json is touched, not the verdict.)
ENV_JSON=$HERE/results/$LABEL/env.json
if [ -f "$ENV_JSON" ]; then
  IMDS=$(curl -fs -m 5 -H Metadata:true \
    "http://169.254.169.254/metadata/instance/compute/storageProfile/imageReference?api-version=2021-02-01&format=json" || echo '{}')
  python3 - "$ENV_JSON" "$IMDS" "$(uname -r)" "$(ldd --version | head -1)" "$(. /etc/os-release && echo "$PRETTY_NAME")" <<'PY' || true
import json, sys
path, imds, kernel, glibc, osname = sys.argv[1:6]
try:
    ref = json.loads(imds)
except ValueError:
    ref = {}
env = json.load(open(path))
env["ci_image"] = {"image_reference": ref, "os": osname, "kernel": kernel, "glibc": glibc}
json.dump(env, open(path, "w"), indent=1)
PY
fi
exit "$rc"
