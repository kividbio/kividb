# Smoke test of every published 1.3.0 artifact

**What this answers:** does what the 1.3.0 build published work on both CPU architectures, as a container,
a tarball and an OS package? These are the files a user downloads, not the source tree.

**Result: every artifact passes every check.**
- The base harness (`harness/smoke_all.sh`, the same one as the 1.2.0 run): 28 of 28 artifact runs pass
  (14 per architecture), 1,738 checks, 0 failures. The per-artifact check counts equal the 1.2.0 run:
  59 / 63 / 62 / 66 for default / lua / tls / full, 59 for the `.deb`, 60 for the `.rpm`.
- The extra checks (`harness/extra_checks.sh`): 107 passed, 0 failed, per architecture.
- The lock and defaults checks (`harness/lock_defaults_checks.sh`): 93 passed, 0 failed, per architecture.
- The repo's own `verify-published.sh` (16 of 16) and `replication_blackbox.sh` (19 of 19) pass on both
  architectures, and the `tests/e2e` suite passes against the published default image: 1,175 passed,
  65 skipped, 0 failed, for RESP2 and RESP3, on both architectures.
- All 16 release files match `SHA256SUMS.txt`, and all 16 files and the 4 multi-arch images carry a valid
  signed build provenance for this commit and run (20 of 20).

Build under test: version `1.3.0`, commit `957b0f11`, release run
[48965939758](https://github.com/kividbio/kividb/actions/runs/48965939758). The run succeeded, including its
own smoke-test jobs (container verify, replication black box, command surface RESP2 and RESP3, package test).
Every artifact reports `1.3.0`.

## Summary per check

| Check | amd64 | arm64 |
|---|---|---|
| Binaries (OCI artifact in GHCR, 4 variants): start; `--version` and `INFO server` give `1.3.0`; PING/SET/GET; AOF `kill -9` replay; a short redis-benchmark | PASS (4/4) | PASS (4/4) |
| `.deb`: `dpkg -i` enables and starts the unit; it runs as user `kividb`; serves; survives `systemctl kill -s KILL` with its data; purge stops it | PASS | PASS |
| `.rpm` under systemd (UBI 9 init): `dnf install` enables and starts the unit as `kividb`; serves; `dnf remove` stops it | PASS | PASS |
| `.rpm` on clean `amazonlinux:2023` (no `shadow-utils` beforehand), `dnf install`: the package declares `shadow-utils`, dnf installs it, user `kividb` exists, the server answers PING | PASS | PASS |
| `.rpm` on clean rocky 9, alma 9, fedora 41, ubi9, ubi9-minimal | PASS (5/5) | PASS (5/5) |
| `kividb.lock`, tarball: a second server in the same directory waits, logs "in use" and does not serve; it takes over with all keys after the first one's `SHUTDOWN`, and again after a `kill -9` | PASS | PASS |
| `kividb.lock`, image: a second container on the same volume waits and logs "in use", then takes over with all keys after `docker stop`; `docker stop` exits 0 inside the grace period | PASS | PASS |
| `.deb` and `.rpm` units + lock: start, `systemctl restart` x5 (0.05-0.11 s each, keys kept), stop (0.06-0.09 s, `Result=success`), start, SIGKILL then `Restart=on-failure`; a second server started by hand waits and takes over when the unit stops | PASS | PASS |
| `CONFIG GET repl-backlog-size` = `67108864` (64 MB) and `shutdown-timeout` = `10` on 4 tarballs, 4 images, the `.deb` and the `.rpm` | PASS (10/10) | PASS (10/10) |
| Images from GHCR, 4 variants: pull, run, serve, version, persistence, redis-benchmark | PASS | PASS |
| Multi-arch tags resolve to the host's architecture; the `-amd64`/`-arm64` tags are their own architecture (image config, `file` on the binary, no manifest for the other architecture) | PASS (12/12) | PASS (12/12) |
| Lua on lua/full; default and tls refuse `EVAL` with a clear `ERR`, and the connection keeps serving | PASS | PASS |
| TLS on tls/full: mutual TLS with a throwaway CA, a plain self-signed certificate with no client certificate, plaintext refused on the TLS port, redis-benchmark over TLS | PASS | PASS |
| Builds without TLS refuse to start with `--tls-port` | PASS | PASS |
| `SHA256SUMS.txt` matches all 16 files (laptop and each VM) | PASS (16/16) | PASS (16/16) |
| Signed build provenance (`gh attestation verify`): 16 files and 4 images, all signed at the 1.3.0 tag, commit 957b0f11, run 48965939758 | PASS (20/20) | (one check, both architectures) |
| Repo `docker/verify/verify-published.sh` | PASS 16/16 | PASS 16/16 |
| Repo `smoke/replication_blackbox.sh` | PASS 19/19 | PASS 19/19 |
| Repo `tests/e2e` against the published default image, RESP2 and RESP3 | PASS: 1,175 passed, 65 skipped, 0 failed (each) | PASS: the same |

## What was tested

| Artifact | Where | Tested on |
|---|---|---|
| Images `1.3.0`, `-lua`, `-tls`, `-full` (multi-arch) | `ghcr.io/kividbio/kividb` | amd64 and arm64 |
| Per-architecture tags `1.3.0[-variant]-amd64` / `-arm64` | GHCR | run on their own architecture; config and binary checked on both hosts |
| Tarballs `kividb[-lua\|-tls\|-full]-linux-{x86_64,aarch64}.tar.gz` | OCI artifact `kividb-binaries` in GHCR | their own architecture |
| `kividb_{amd64,arm64}.deb` | the same artifact | Ubuntu 24.04 host, systemd |
| `kividb.{x86_64,aarch64}.rpm` | the same artifact | `amazonlinux:2023`, 5 more clean rpm images, UBI 9 init with systemd |
| `kividb-full*` `.deb` and `.rpm` (4 files) | the same artifact | checksum and provenance only |

The 16 files of the artifact are: 8 tarballs, 4 `.deb`, 4 `.rpm`.

### 1. The base harness (`harness/smoke_all.sh`, `harness/smoke_artifact.sh`)

Each artifact starts with the AOF on and then goes through: the version; the `INFO all` sections; every data
type (strings including a 1 MB value, expiry, hash, list, set, zset, stream, HLL, bitmap, geo, JSON,
MULTI/EXEC, vector set, FT search); Lua, or its refusal; TLS, or its refusal; 20,000 keys, `kill -9`, an AOF
replay with a fingerprint match, then a clean shutdown and a snapshot load. The full table is in
`results/table.md`.

| Kind | Variant | Checks per run | Runs (amd64 + arm64) | Result |
|---|---|---:|---:|---|
| image, GHCR multi-arch tag / GHCR per-arch tag | default | 59 | 4 | PASS |
| same | lua | 63 | 4 | PASS |
| same | tls | 62 | 4 | PASS |
| same | full | 66 | 4 | PASS |
| tarball | default / lua / tls / full | 59 / 63 / 62 / 66 | 8 | PASS |
| `.deb` (systemd, `Restart=on-failure` after a SIGKILL) | default | 59 | 2 | PASS |
| `.rpm` (amazonlinux:2023, installs on its own) | default | 60 | 2 | PASS |
| **Total** | | | **28** | **28 PASS, 1,738 checks, 0 failed** |

The images are distroless (no shell). Every check goes through the server's port with `redis-cli` on the
host, or through exec-form `kividb` arguments (`docker run IMAGE --version`); the harness needs no shell in
the image.

### 2. Extra checks (`harness/extra_checks.sh`)

- **Architecture of every tag**: each of the 4 multi-arch refs pulls as the host's `linux/<arch>`; each of
  the 8 per-arch GHCR tags is pulled for its own platform, its image config says that architecture, `file`
  on `/usr/local/bin/kividb` says `x86-64` or `ARM aarch64`, and its raw manifest has no manifest for the
  other architecture. 12 of 12 on both hosts.
- **Variant features, exactly**: default and tls answer `EVAL` with an `ERR` and `PING` on the same
  connection still answers `PONG`; lua/full return the script's value; tls/full also run with a
  self-signed certificate and `--tls-auth-clients no`: `redis-cli --tls --cacert self.crt` gets `PONG`,
  SET/GET work, plaintext on the TLS port is refused, a client that does not trust the certificate fails
  verification.
- **The packages as services**: the `.deb`'s MainPID runs as `kividb` (a system user with
  `/usr/sbin/nologin`), `/var/lib/kividb` is owned by it, `SAVE` writes there, `dpkg --purge` stops it. The
  `.rpm` in `ubi9/ubi-init` with systemd as PID 1: `dnf install` enables and starts the unit, the MainPID
  runs as `kividb`, `dnf remove` stops it.
- **The rpm on clean images**: all six images install it (`rpm -qpR` lists `shadow-utils` and
  `glibc >= 2.34`).
- **redis-benchmark** (`results/raw.tar.gz`: `raw/*/extra/bench.tsv`, chart `charts/bench-set-get.svg`):
  `-t ping_mbulk,set,get,incr,lpush,lpop -n 100000 -c 50 -r 10000 -d 64`, client on the same 4-vCPU VM.
  Every artifact completes all six tests with non-zero throughput, over plain TCP and, for tls/full, over
  TLS. This is a liveness check, not a benchmark. Typical SET rates:

| | amd64 (D4s_v5) | arm64 (D4ps_v5) |
|---|---|---|
| tarballs, plain | 108k-127k | 72k-78k |
| images (docker-proxy port), plain | 88k-89k | 54k-56k |
| `.deb` / `.rpm` | 86k / 118k | 71k / 71k |
| TLS (tarball / image) | 73k-74k / 56k-57k | 42k-44k / 35k |

Images run behind Docker's userland port proxy, which costs some throughput against the bare tarballs.

### 3. Lock and defaults checks (`harness/lock_defaults_checks.sh`)

- `CONFIG GET repl-backlog-size` is `67108864` and `shutdown-timeout` is `10` on every tarball, every
  image, the `.deb` and the `.rpm`.
- **`kividb.lock`, tarball**: server A runs with the AOF on and 20,000 keys. Server B on another port in the
  same directory logs that the directory is in use and does not serve. After `SHUTDOWN` of A, B serves and
  has the 20,000 keys. A third server waits on B, and after `kill -9` of B it takes over and replays the AOF
  to the same key count.
- **`kividb.lock`, image**: two containers on one volume behave the same way; `docker stop` of the holder
  exits 0 well inside Docker's 10 s grace.
- **`.deb` on the Ubuntu host and `.rpm` in `ubi9-init`, both under systemd**: five `systemctl restart`s,
  each under 0.12 s, with all keys served again; `systemctl stop` under 0.1 s ending in `Result=success`;
  `systemctl start`; SIGKILL then `Restart=on-failure`. A server started by hand as `kividb` beside the
  running unit waits and logs that the directory is in use, and takes over when the unit stops. The reverse
  also works.

### 4. Checksums and provenance (`harness/attest_all.sh`, run from the laptop with `oras` and `gh`)

- `sha256sum -c SHA256SUMS.txt`: 16 of 16 OK, and again on each VM.
- `gh attestation verify --repo kividbio/kividb`: 16 of 16 files and the 4 multi-arch GHCR images. Every
  attestation is signed by the release workflow at the 1.3.0 tag, source commit `957b0f1196cc`, run
  `48965939758/attempts/1`.

### 5. Registry

Each multi-arch tag lists `linux/amd64` and `linux/arm64`, plus `unknown/unknown` attestation manifests
(`raw/*/manifests.txt`). Digests: default `0cb9512a...`, lua `53d36d0c...`, tls `c8625e20...`,
full `85e02022...`.

## Not covered by this run

This run tests what the build published to GHCR. The release's publish step adds channels that do not exist
yet for this build, so these are untested here and are checked on the release itself:

- Docker Hub images (`docker.io/kividb/kividb`) and their digests against GHCR;
- the apt and dnf repositories (installing the packages from the repository rather than from the file);
- the GitHub Release assets and the floating image tags (`latest`, `1.3`);
- crates.io and the Homebrew tap;
- the `1.3.0-src` source tag, and the macOS build.

The four `kividb-full*` `.deb` and `.rpm` files are checked for their checksum and provenance but are not
installed; the default `.deb` and `.rpm` are.

## Deviations from the 1.2.0 method

- Docker Hub is not part of this run (see above). The 1.2.0 run had 18 artifact runs per architecture; this
  one has 14, the 4 Docker Hub image runs being the difference.
- `harness/e2e_published.sh` starts the published image with a config file holding
  `enable-debug-command yes`, as the release workflow's command-surface job does. The first pass started it
  without the file. Two tests, `test_slowlog_latency.py::TestLatencyLatest::test_latest_entry_has_four_fields`
  and `::test_latest_timestamp_is_unix_seconds`, issue `DEBUG SLEEP`, and the server answered
  `ERR DEBUG command not allowed. If the enable-debug-command option is set to "local", ...`: check
  `DEBUG SLEEP`: expected OK, got that error. With the file, 1,175 passed and 0 failed. Both logs are in
  `results/raw.tar.gz` (`raw/*/first-e2e-*.log` for the first pass).
- The harness was adapted for the lighter registry set (GHCR only) and for 1.3.0 names; the checks are the
  ones of the 1.2.0 run.

## Hardware and software

- Azure, region Central India (the VM image is replicated to Central India and Sweden Central; West US 2
  does not have it). One resource group per VM, both deleted after the run, and `az group exists` returns
  `false` for both.
- amd64: `Standard_D4s_v5` (4 vCPU Xeon Platinum 8370C, 16 GB). arm64: `Standard_D4ps_v5` (4 vCPU
  Neoverse-N1, 16 GB). On-demand, about 40 minutes of VM time each, set-up included.
- Ubuntu 24.04.5 LTS, kernel 7.0.0-1017-azure, Docker 29.1.3, redis-tools 7.0.15, ORAS 1.2.2.
- The server reports `multiplexing_api:io_uring` on both.
- The repo at the build's tag, commit `957b0f11`.

## Reproduce

On an Ubuntu 24.04 amd64 host and on an arm64 host, with the build's tag as `$TAG`:

```bash
bash harness/vm_setup.sh $TAG                 # docker, redis-tools, oras, the repo at the tag
bash harness/run_all.sh $TAG                  # lock checks, smoke_all.sh, e2e, extra_checks.sh
python3 harness/smoke_table.py ~/smoke-results/*/summary.tsv
```

Then on any machine with `gh` and `oras` (no Docker needed):

```bash
mkdir dl && (cd dl && oras pull ghcr.io/kividbio/kividb-binaries:$TAG)
bash harness/attest_all.sh $TAG dl
python3 harness/bench_chart.py results/amd64/extra/bench.tsv results/arm64/extra/bench.tsv charts/bench-set-get.svg
```

Logs: `raw/<arch>/<artifact>.log` (base harness), `raw/<arch>/extra/*.log`, `raw/<arch>/lock/*.log`, all in
`results/raw.tar.gz` together with `summary.json`. Each log has one `PASS:`/`FAIL:` line per check.
