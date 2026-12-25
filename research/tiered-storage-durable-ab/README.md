# Tiered storage research: durability contracts for the disk tier

Standalone tools and experiments from an independent study of the durable disk tier proposed for KiviDB 1.4 (kividbio/kividb#1225 and #1214).

Nothing in this directory is part of KiviDB. The crate is its own Cargo project with no dependencies. It isn't a workspace member, and KiviDB's build, tests, CI and Docker image don't see it.

## Research status: Not a Contribution

**This directory is marked "Not a Contribution" under the KiviDB Contributor License Agreement (`CLA.md` at the repository root).** It is shared on this branch only for evaluation and benchmarking. It is not submitted for inclusion in KiviDB, and the branch is not meant to be merged. It stays under the licenses given in [`NOTICE`](NOTICE): AGPL-3.0-only for code, CC BY 4.0 for documentation.

## What is here

| Path | What it is |
|---|---|
| `harness/` | A Rust crate with two binaries, `ab` and `bench`. See [`harness/README.md`](harness/README.md) |
| `harness/src/bin/ab.rs` | **Crash-consistency harness.** Compares two durability contracts against a deterministic model of a POSIX filesystem, with crash-state enumeration, fault injection and deliberately broken variants as negative controls |
| `harness/src/bin/bench.rs` | **Append-contract benchmark (X06).** Throughput and latency of four configurations on real files |
| `linux-bench/` | Scripts to run `bench` safely on a Linux machine and summarize the results. See [`linux-bench/README.md`](linux-bench/README.md) |
| `batch-experiment/` | A follow-up session at batch caps of 64, 256 and 1,024 records, run with the unchanged benchmark. See [`batch-experiment/README.md`](batch-experiment/README.md) |
| `pipeline-experiment/` | Plain group sync, pipelined group sync and A+B at 1 KiB and 4 KiB and three concurrencies, with a revised benchmark and its functional and crash tests. See [`pipeline-experiment/README.md`](pipeline-experiment/README.md); [`pipeline-experiment/NATIVE-SESSION.md`](pipeline-experiment/NATIVE-SESSION.md) runs it together with `batch-experiment/` |
| `memory-experiment/` | Memory per key once its value is on disk, measured on the engine up to 60M keys, and a compact extent id that saves 16 B a key, with its capacity and reuse rules. See [`memory-experiment/README.md`](memory-experiment/README.md) |
| `REPORT.md` | A short report on the two experiments above: what was measured, what is proposed, and what is still open |
| `RUNS.md` | Every run behind this directory: the command as run, its parameters and its raw results |

The two contracts compared:
- **B only:** an append completes once its record is synced. The checkpoint's locators are the durable mapping, and there is no metadata journal.
- **A+B:** an append completes once written. A root (checkpoint) publication makes durable what it names.

### The four benchmark configurations

| Name | Contract | Synchronization |
|---|---|---|
| `bsync1` | B only | sync after each append |
| `bgroup` | B only | group sync |
| `ab` | A+B | sync at root publication |
| `ab` with `bg_flush_mib` > 0 | A+B | background flushing |

Experiment labels in the code: X00 is the validation of the crash layers (canaries), X01 is progress after a failed sync, X06 is the append-contract benchmark.

## What has and hasn't been checked

- **Checked (December 2026):**
  - the crate builds and its tests pass on macOS (aarch64) and on Linux aarch64 in Docker;
  - `linux-bench/run.sh` passed its safety-refusal tests and a smoke run in Docker, with buffered and direct I/O on ext4, from both the tarball and the checkout layout;
  - direct I/O was confirmed on that ext4 volume (0 of 2,048 pages cached), and correctly *not* confirmed on tmpfs (which accepts O_DIRECT but caches every page).
  - the `targeted` profile, its results checker and its new options passed functional runs in Docker on ext4 and XFS loop devices (not measurements).
  - `pipeline-experiment/`'s revised benchmark passed its functional and crash tests in Docker, on ext4 and XFS: loop devices and a simulated volatile-cache device. See its `TESTING.md`.
  - `memory-experiment/` measured memory on a release build of KiviDB in Docker on arm64. See its README for what is measured and what is stood in.
  - `memory-experiment/extent-ids/`'s model of id reuse passed its tests, and each rule broken on purpose was caught.
- **Run elsewhere:** the engine side ran the `short` profile on native Linux NVMe (Azure L8s_v3, x86-64, ext4). Those results are theirs and are not in this directory.
- **Not checked:**
  - real power loss.
- **The crash results are model results.** The harness enumerates crash states of a modelled filesystem and checks what recovery returns. That is not exhaustive verification, and not evidence about ext4, XFS or any device.
- **No throughput or latency result is claimed in this directory.** The only measurements are `memory-experiment/`'s, made in Docker on arm64, with the limits its README states.

## Quick start (Linux)

```sh
cd linux-bench
./run.sh --target /mnt/nvme0/ab-bench --profile smoke --io both --repeats 1    # about 1 minute: does it work here?
./run.sh --target /mnt/nvme0/ab-bench --profile short --io both                # about 30 minutes: the four configurations
./run.sh --target /mnt/nvme0/ab-bench --profile standard --io both             # about 3 hours: the full matrix
./run.sh --target /mnt/nvme0/ab-bench --profile targeted --io direct --max-gib 64   # about 35 minutes per filesystem: deeper submission, preallocation, equal load
python3 -I check-results.py results/<host>-<UTC time>                         # completeness and validity of a results directory
```

Everything needed is in this directory: `run.sh` builds `bench` from `../harness` with no dependencies and no network, so a Git checkout of this branch is enough. The release tarball has the same files plus checksums. `--target` must be a new directory on the filesystem to test. `linux-bench/README.md` explains what the script refuses, how direct I/O is verified, how overload is accounted for, and what each result means.
