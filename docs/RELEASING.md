# Releasing: notes for maintainers

The release workflow (`.github/workflows/release.yml`) runs when a `v*` tag is
pushed. This page covers the parts of a release that need an owner to set
something up or to act by hand.

- [Before tagging: the regression suite](#before-tagging-the-regression-suite)
- [Before tagging: the operator and the documentation](#before-tagging-the-operator-and-the-documentation)
- [What a stable release publishes](#what-a-stable-release-publishes)
- [After publishing: what follows the same day](#after-publishing-what-follows-the-same-day)
- [crates.io](#cratesio)
- [Withdrawing a release](#withdrawing-a-release)

## Before tagging: the regression suite

Every performance, latency or memory improvement of a minor release has a
suite in `benchmarks/X.Y.0/regressions/` (for 1.3.0: scan, growth, give-back,
long commands), with the values it recorded and a tolerance. A stable tag is
refused unless a run of the whole suite on the build that is to be released
is committed. The release workflow checks this in its first job
(`verify-version`, which every build waits for), so an absent result fails in
seconds and nothing is built or published.

1. Freeze the scope and tag the build that is to be released, with a suffix
   (`vX.Y.Z-<suffix>`; a tag with a `-` is built and tested but publishes no
   release). Do not measure a build that may still change.
2. Run the suite on it: **Actions, "Regression suite", Run workflow** (from
   `master`; the Azure sign-in trusts `master` runs only). `ref` is the
   tag or commit of that build (`v1.3.0-<suffix>`), `label` names the run
   (`v1.3.0-<suffix>-d4s_v5`), and `only` stays empty. Tick `full` for the long
   configurations: leave it ticked (it is the default), the gate requires a FULL run. The workflow makes one
   `Standard_D4s_v5` (the size `baseline.json` was recorded on), builds the
   candidate on it (the default build and the `lua,tls` build that suite 25's
   scripts need, as `--candidate-full`), runs `run-all.sh`, uploads `results/<label>/` as an
   artifact and deletes the machine whatever happens. It fails when
   `run-all.sh` exits non-zero. Setup (packages, Redis, the two release builds
   on 4 vCPUs) takes about 20 minutes, the measuring about 3.5 hours on the
   D4s_v5 (the suites' own run times add up to 208 minutes; the eviction soak 61
   alone takes 23, the callgrind suite 60 19), so the job runs about 4 hours. With `big` (leave it ticked, the default) it also
   makes two `Standard_D8s_v5`, the same way, for the suites that declare
   `min_cpus` (`run-all.sh --only`, half of the suites each: results
   `<label>-a-d8s_v5` and `<label>-b-d8s_v5`; one machine would need more
   than the 355 minutes a job may take; their run times add up to 166 and 198
   minutes, plus the setup): on the D4s_v5 those are not run, and
   the gate needs their runs from machines that big. Each machine installs
   what the suites need before it builds (Garnet, the Redis modules, the open-file limit, the
   tools) and stops within minutes, with a list, when one is absent
   (`scripts/ci/regression-suite-vm.sh`).
   After the suites, each machine runs the configurations with failed rows
   again, the previous release and the candidate in turn, five rounds each, and
   judges those rows a second time between the two; suite 35 and the `SET` rows
   of suite 27 always run this way
   ([how](../benchmarks/1.3.0/regressions/README.md#judged-again-beside-the-previous-release)).
   `previous` names that release; empty is the newest stable release before the
   version in the candidate's `Cargo.toml`, the only one the gate accepts. It
   takes what is left of the job's time, up to 330 minutes from the start.
3. Read `summary.md`. The verdict must be `ok`. A row that failed against its
   recorded value and is `cleared` beside the previous release counts as passed;
   the table "Judged again beside vX.Y.Z" shows both judgements.
   - `REGRESSED`: a gate failed and was not cleared, or a row of the runs beside
     the previous release failed there: its median is past the row's own limit, or
     2 % or more worse with no overlap between the ranges of the two builds'
     rounds (`jitter` rows have their own limit only). Either fix the cause (and
     tag a new build), or, for an intended change, explain it in the release PR
     and re-record the baseline (below). Re-recording settles a failure against a
     recorded value only: it changes nothing between the two builds, and the gate
     has no exception for an intended loss there. That takes a reviewed change of
     the rule itself (`lib/compare.py`) and a new run.
   - `INVALID`: the run cannot be judged, so it proves nothing. A suite or
     server failed, a recorded metric has no value, the rounds beside the
     previous release are not all there (out of time, for one), or the VM size or a
     reference binary (v1.2.2, Redis) differs from the recorded one. Fix the
     cause and run again; never commit an `INVALID` run as the release's
     result.
   - `SMOKE`: `SCALE` was not 1; only a harness check.
4. Download the artifacts and commit each `results/<label>/` (`env.json`,
   `summary.json`, `summary.md`, `raw.tar.gz`; the D4s_v5 run and the D8s_v5
   one) on the release branch, with the version bump. Tag that commit. The
   gate needs the runs together to cover every suite, and each run's `candidate_commit`
   to be an ancestor of the tag with `src/`, `Cargo.toml`, `Cargo.lock` and
   `rust-toolchain.toml` unchanged since, apart from the package version line.
   Any code change after the run means running it again.
5. Check it before pushing the tag:

   ```bash
   scripts/release/check-regression-results.sh vX.Y.Z --ref HEAD
   ```

   It needs bash and python3 and reads the repository through git. It prints
   why each committed run does not count, or `OK`.

   It does not trust a run's `summary.json`: it judges each run again from
   its `raw.tar.gz` (`env.json`, `results.jsonl`, and `paired.jsonl`, the rounds
   beside the previous release) with the tagged tree's
   `lib/compare.py` and `baseline.json`, so an edited summary or a baseline
   loosened after the run is seen. It refuses a run made with
   `ALLOW_VM_CHANGE=1` or `REGRESS_ALLOW_RUSTC=1`, a run of suite 35 or 27
   without the rounds beside the previous release, or beside another release
   than the newest stable one before the tag (by tag and commit), a run on another machine
   size than a covered suite was recorded on, rows with no recorded value
   (`new`), a suite of the tree with no rows in `baseline.json`, and any
   change to `benchmarks/X.Y.0/regressions/` since the candidate commit other
   than added `results/` directories.

   **What it cannot check yet:** that the measured binary is the released
   one. `env.json` records the candidate's SHA-256, but the gate runs in
   `release.yml`'s first job (`verify-version`), before anything is built,
   and the release builds its binaries afresh from the tag in containers
   (Amazon Linux 2023), so there is no artifact to compare with at that
   point, and the Actions run's binaries are built on the VM, not taken from
   the release. The link is the candidate commit (ancestor of the tag, code
   and harness unchanged since) and the rustc rule; comparing hashes would
   need the release's build to be the one measured.

The gate counts a run only when its verdict is `ok`, with no failed gate, at
full scale (no `SCALE`, no `only`), with `FULL=1`, no metric "not run", all suites
and all three engines, the `scale`, `only`, `engines_selected` and `full` keys
present in `env.json` (a run from an older `run-all.sh` is refused), and with a
candidate commit that exists. One kind of run with `only` counts: one that ran
nothing but suites that declare `min_cpus`, on a machine with that many CPUs.
It counts for the suites it ran, under every other condition above, so the
`min_cpus` suites can be covered by several such runs instead of one
`--min-cpus-only` run. A minor release with no
`benchmarks/X.Y.0/regressions/` directory (every release before 1.3.0, and
their patch releases) is not checked; a tag with a `-` is never checked. A
patch release of a minor that has a suite needs a fresh run, because it changes
`src/`.

The baselines are tied to the machine they were recorded on: `Standard_D4s_v5`
and Ubuntu 24.04 (kernel, glibc). The workflow's `image` input defaults to the
latest Ubuntu 24.04 image; the version it resolved, the kernel and glibc are
written to `env.json` as `ci_image`. If a new image moves the numbers, compare
`ci_image` with the recorded run before blaming the candidate, and re-record
(below) on the new image if it is the cause.

### Re-recording the baselines

`baseline.json` holds the recorded value and gate of every metric. Re-record
only for a change you can explain (a deliberate trade, a new suite, a new
tolerance), never to make a red run green:

```bash
# on a Standard_D4s_v5 with the candidate built, from a clean tree
cargo build --release --features lua,tls --target-dir target-full
FULL=1 benchmarks/1.3.0/regressions/run-all.sh --candidate target/release/kividb \
    --candidate-full target-full/release/kividb \
    --candidate-commit "$(git rev-parse --short HEAD)" --label <label> --record
```

`--record` refuses an `INVALID` run, a `SCALE` run, a run without all three
engines and a null value. Review the diff of `baseline.json`, then commit it
with `results/<label>/`. The suite's README ("Baselines") has the details; the
Actions workflow never records.

A run made before that commit does not count for the release, the `--record` run
included: the gate refuses one whose candidate commit has another
`baseline.json`, and `--record` does not run beside the previous release. So
after the baseline is committed, tag a new build that contains it and run the
workflow on that (steps 1 and 2 above).

If the Azure workflow's Redis differs from the one the pin names (the workflow
builds 8.10.2 from its tag on the machine, where the pin is the build on our
VM image), it accepts the built binary's SHA-256 for that run; the gates
that compare with Redis compare within the same session, so the pin only
exists to keep the reference fixed for the recorded values.

## Before tagging: the operator and the documentation

For every stable tag, patch releases included. The request to approve a
release lists each of these with its state, and names the ones still open.

1. **[kividb-operator](https://github.com/kividbio/kividb-operator) works with
   the build that is to be released.** With that build's images, on kind:
   - every suite of its `hack/e2e/run-all.sh`, none skipped. The end-to-end
     job on that repository's pull requests leaves out snapshots, failover,
     restore, fencing and the unsynced replica;
   - an upgrade from the previous operator and engine releases to the new pair
     while clients write, for a replicated cluster and for a sharded one. Every
     acknowledged write is read back at the end.
2. **The operator's patch release is ready**: a green pull request that makes
   the new version the default engine image.
3. **The documentation is ready**: `CHANGELOG.md`, `docs/releases/`, the pages
   in [kividb-docs](https://github.com/kividbio/kividb-docs) and the website's
   copy of them.

## What a stable release publishes

A stable tag (`vX.Y.Z`, with no `-`) runs, besides the builds and the checks
above:

- **The GitHub Release**, with the tarballs for Linux (x86_64, aarch64) and
  macOS, the `.deb` and `.rpm` packages, and `SHA256SUMS.txt`.
- **Docker images** on GHCR (`ghcr.io/kividbio/kividb`) and Docker Hub
  (`kividb/kividb`), for amd64 and arm64: `vX.Y.Z` (default), `vX.Y.Z-lua`,
  `vX.Y.Z-tls` and `vX.Y.Z-full`, and for the default variant also `X.Y` and
  `latest`. They are built on distroless Debian 13, with no shell.
- **The apt and dnf repositories** at `packages.kividb.io` (`kividb` and
  `kividb-full`), signed. The repositories keep the newest 16 releases of
  `kividb` and 8 of `kividb-full` (`KEEP` and `KEEP_FULL` in
  `.github/workflows/package-repos.yml`), to stay within GitHub Pages' size
  limit.
- **The Homebrew tap** (`kividbio/tap`: `kividb` and `kividb-full`).
- **The source tag `X.Y.Z-src`**, with no `v`, on the same commit as
  `vX.Y.Z`, for ports and packagers that fetch GitHub's source tarball by
  tag (the FreeBSD port, #319). It is not a separate release and starts no
  release run.
- **The crate** on crates.io (below).

A tag with a `-` is built and its images are pushed and tested. It gets no
GitHub Release, no packages in the apt and dnf repositories, no tap update,
no `-src` tag and no crate.

**A patch of an older minor** (say 1.3.9 after 1.4.0) is published in the same way, and
takes `latest` from nobody: GitHub's latest release, `latest` on Docker and the
Homebrew formulas stay with the highest version. `scripts/release/newest.sh vX.Y.Z`
says which of them a tag would move. GitHub itself would call the release published
last the latest one. The workflow that runs is the one at the tag, so a branch from
before this first needs the newest release's `release.yml`, with the workflows it
calls, `scripts/release/newest.sh` and `packaging/repos/build-repos.sh`.

## After publishing: what follows the same day

1. Check what was published: the files and checksums on the release page, the
   image tags in both registries, the `-src` tag, crates.io, the Homebrew tap
   and the package repositories.
2. Publish the operator's patch release, then the documentation and the
   website's copy of it.
3. Update what names a version: the OpenEverest provider, the Terraform
   provider's examples and `setup-kividb`.
4. Bring a release branch's version, changelog section, release notes and
   regression results to `master`.

## crates.io

After a stable release's GitHub Release is published, the `crates-io` job
publishes the crate [`kividb`](https://crates.io/crates/kividb):

1. It is skipped, with a notice, while the `CARGO_REGISTRY_TOKEN` secret is
   not set.
2. It is skipped when crates.io already has the version (a re-run: a version
   can be published only once). Any answer from crates.io other than 200 or
   404 fails the job.
3. `cargo package --locked`, with no token in its environment, packs the files
   `Cargo.toml`'s `include` lists (everything under `src/`, the lockfile, the
   README, CHANGELOG, LICENSE and NOTICE, and the three fixtures the
   HyperLogLog unit tests read) and builds that package as a check.
4. `cargo publish --locked --no-verify` uploads it. It is the only step that
   has the token.

The library in the crate is built from the same sources so the integration
tests can use them; it is not a public API. The `kividb` binary is not built
from it: `src/main.rs` declares its own modules.

### One-time setup

1. **Reserve the name soon.** Until `kividb` is published, anyone can register
   it on crates.io. The first stable release after this job was added
   publishes it; to hold the name sooner, publish 1.2.0 by hand from a
   checkout of `v1.2.0` with the `Cargo.toml` changes that added this job
   applied (the `v1.2.0` tree has no `include`, so it would pack the
   benchmarks and go over crates.io's 10 MB limit):

   ```bash
   git checkout v1.2.0
   git diff <merge-commit>^1 <merge-commit> -- Cargo.toml | git apply
   cargo package --locked --allow-dirty
   cargo publish --locked --allow-dirty
   ```

   `<merge-commit>` is the commit on `master` that merged pull request #457.
   The tarballs `cargo binstall` downloads for 1.2.0 are on the v1.2.0
   GitHub Release already.
2. Create a crates.io API token with the scopes `publish-new` and
   `publish-update`, limited to the crate `kividb`, and add it as the
   `CARGO_REGISTRY_TOKEN` repository secret.

### The README section, after the first publish

The README gets its "With Cargo" install section once `kividb` is on
crates.io. What it should say:

```bash
cargo install --locked kividb                      # default variant
cargo install --locked kividb --features lua,tls   # full (or lua, or tls)
cargo binstall kividb                              # the release's binary
```

- KiviDB runs on Linux and macOS only.
- `cargo install` builds from source. `--locked` builds with the dependency
  versions the release was built and tested with. The release profile uses
  fat LTO, so the build takes several minutes. Since it compiles on the
  machine itself, it also works with a glibc older than 2.34.
- `cargo binstall` downloads the release's own binary of the default variant,
  for Linux (x86_64, aarch64) and macOS (x86_64, Apple Silicon), and compiles
  only on other targets. The Linux binaries need glibc 2.34 or newer (Debian
  12, Ubuntu 22.04, RHEL 9, Amazon Linux 2023, or later), and the aarch64 one
  an ARMv8.1 CPU or newer, for its LSE atomics: Graviton2 and later, Ampere,
  but not a Raspberry Pi 4. On an older system, use `cargo install`.

## Withdrawing a release

A faulty release is withdrawn (yanked), never deleted: its tag, its images and
its downloads stay.

1. Add its tag to `.github/withdrawn-releases`, with a comment saying why and
   which release replaces it. A stable release's notes then count from the
   release before it.
2. Mark it `[YANKED]` in `CHANGELOG.md`.
3. Yank it on crates.io, with a token that has the `yank` scope:

   ```bash
   cargo yank --version X.Y.Z kividb
   ```

   A yanked version stays downloadable for a `Cargo.lock` that already names
   it, but `cargo install kividb` and `cargo binstall kividb` do not pick
   it. `cargo yank --version X.Y.Z --undo kividb` reverses it.
