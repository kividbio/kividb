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
# CAND_COMMIT, ONLY (comma list, optional), FULL (1 for the long configurations),
# MIN_CPUS_ONLY (1: only the suites that declare min_cpus, `run-all.sh
# --min-cpus-only`, on the workflow's second machine, a Standard_D8s_v5).
# Writes the suite's exit status to $HOME/run.exit; the results are in
# $HOME/harness/$SUITE_DIR/results/$LABEL.
set -uo pipefail

cd "$HOME"
rc=1
finish() { echo "$rc" >"$HOME/run.exit"; }
trap finish EXIT
: "${SUITE_DIR:?}" "${LABEL:?}" "${CAND_COMMIT:?}"

export DEBIAN_FRONTEND=noninteractive
echo "=== packages"
# First boot: cloud-init and unattended upgrades may hold the apt lock.
cloud-init status --wait >/dev/null 2>&1 || true
sudo apt-get -o DPkg::Lock::Timeout=600 update -q
sudo apt-get -o DPkg::Lock::Timeout=600 install -y -q build-essential git curl pkg-config libssl-dev python3-venv xz-utils || exit 1
# For 60-instruction-counts (valgrind with perl's callgrind_annotate, and the 7.0.x
# redis-cli and redis-benchmark its counts were measured with) and 61-eviction-soak.
sudo apt-get -o DPkg::Lock::Timeout=600 install -y -q valgrind perl redis-tools || exit 1
# memtier_benchmark 2.6.1 (suites 18, 20, 28, 34, 40, 61 need it): built here when the image has none.
if ! command -v memtier_benchmark >/dev/null 2>&1; then
  sudo apt-get -o DPkg::Lock::Timeout=600 install -y -q autoconf automake libpcre3-dev libevent-dev zlib1g-dev || exit 1
  memtier_src=$(mktemp -d)
  git clone -q --depth 1 --branch 2.6.1 https://github.com/redis/memtier_benchmark.git "$memtier_src" || exit 1
  (cd "$memtier_src" && autoreconf -ivf >/dev/null && ./configure >/dev/null && make -j"$(nproc)" >/dev/null && sudo make install >/dev/null) || exit 1
fi

echo "=== unpack"
rm -rf cand harness
mkdir cand harness
tar -xf cand.tar -C cand
tar -xf harness.tar -C harness

echo "=== rust"
if ! command -v cargo >/dev/null 2>&1 && [ ! -x "$HOME/.cargo/bin/cargo" ]; then
  curl -fsSL --retry 3 https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none || exit 1
fi
export PATH="$HOME/.cargo/bin:$PATH"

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

HERE=$HOME/harness/$SUITE_DIR
[ -x "$HERE/run-all.sh" ] || chmod +x "$HERE/run-all.sh"

echo "=== redis 8.10.2 (built from its release tarball, SHA-256 checked against the pin in lib/engines.sh)"
export REGRESS_CACHE=$HOME/.cache/kividb-regress
# shellcheck source=/dev/null
source "$HERE/lib/engines.sh"
REDIS_BIN=$(engines_resolve_redis "$REGRESS_CACHE/redis") || exit 1
export REDIS_SERVER=$REDIS_BIN
# Informational: a binary built here differs from the VM image's pinned one;
# compare.py accepts it because its source tarball matched the pin.
echo "redis-server: $REDIS_BIN sha256 $(sha256sum "$REDIS_BIN" | cut -d' ' -f1)"

echo "=== suite"
args=(--candidate "$CAND_BIN" --candidate-full "$CAND_FULL_BIN" --candidate-commit "$CAND_COMMIT" --label "$LABEL")
[ -n "${ONLY:-}" ] && args+=(--only "$ONLY")
[ "${MIN_CPUS_ONLY:-0}" = 1 ] && args+=(--min-cpus-only)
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
