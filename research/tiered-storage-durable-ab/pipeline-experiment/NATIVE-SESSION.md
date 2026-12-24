# One native session: large batches, the three-way matrix, and memory at scale

This runs the two benchmark packages on the same machine, one after the other:
- [`../batch-experiment`](../batch-experiment/README.md): larger batches, with the unchanged benchmark;
- this directory: plain group sync, pipelined group sync and A+B.

Optionally, it also runs [`../memory-experiment`](../memory-experiment/README.md)'s measurement past 60M keys. Each package checks its own files and the shared benchmark sources before it runs.

## Requirements

**Machine.** One idle Linux machine, x86-64 or aarch64, with a dedicated NVMe device. The earlier native runs used an Azure L8s_v3 (8 vCPUs, 64 GiB, local NVMe); the same type keeps the results comparable.

**Software:**
- Rust 1.78 or newer on x86-64 (1.80 on aarch64);
- `python3`, `mkfs.ext4`, `mkfs.xfs` and `taskset`;
- `redis-cli`, for the memory runs only.

**Storage:**
- **Device under test:** each filesystem freshly made on it, mounted `noatime`, with at least 66 GiB free.
- **Checkout:** keep it off the device under test, with about 6 GB free for results. Reformatting for XFS erases anything left on the device.

**Memory:**
- the benchmarks need little;
- the memory runs need about 80 B per key: 32 GiB for 400M keys.

## Time

| Run | Per filesystem |
|---|---|
| `batch-experiment` | about 30 minutes |
| this package, `matrix` | about 30 minutes |
| this package, `factors` (optional) | about 50 minutes |

- **Total:** about 2 hours for both filesystems, or 3.7 hours with the factors.
- **Memory runs (optional):** about 30 minutes more, once, including the KiviDB build.

## Commands

Run from a checkout of this branch:

```sh
sudo apt-get install -y build-essential python3 redis-tools xfsprogs util-linux
git clone --depth 1 -b research/tiered-storage-durable-ab https://github.com/Parikalp-Bhardwaj/kividb.git ~/ab
cd ~/ab/research/tiered-storage-durable-ab

# ext4
sudo mkfs.ext4 -F -E lazy_itable_init=0,lazy_journal_init=0 /dev/nvme0n1
sudo mkdir -p /mnt/nvme0 && sudo mount -o noatime /dev/nvme0n1 /mnt/nvme0 && sudo chown "$USER" /mnt/nvme0
(cd batch-experiment && ./run-batch.sh --target /mnt/nvme0/ab-batch-ext4)
(cd pipeline-experiment && ./run-pipeline.sh --profile matrix --target /mnt/nvme0/ab-pipe-ext4)
(cd pipeline-experiment && ./run-pipeline.sh --profile factors --target /mnt/nvme0/ab-factors-ext4)   # optional

# XFS: reformat, then wait until the load average is below 1.0
sudo umount /mnt/nvme0 && sudo mkfs.xfs -f /dev/nvme0n1
sudo mount -o noatime /dev/nvme0n1 /mnt/nvme0 && sudo chown "$USER" /mnt/nvme0
(cd batch-experiment && ./run-batch.sh --target /mnt/nvme0/ab-batch-xfs)
(cd pipeline-experiment && ./run-pipeline.sh --profile matrix --target /mnt/nvme0/ab-pipe-xfs)
(cd pipeline-experiment && ./run-pipeline.sh --profile factors --target /mnt/nvme0/ab-factors-xfs)    # optional

# Analysis
(cd batch-experiment && python3 -I analyze-batch.py work/linux-bench/results/<ext4 run> work/linux-bench/results/<xfs run> > work/analysis.md)
(cd pipeline-experiment && python3 -I analyze-pipeline.py work/matrix/linux-bench/results/*/ > work/matrix-analysis.md)
(cd pipeline-experiment && python3 -I analyze-pipeline.py work/factors/linux-bench/results/*/ > work/factors-analysis.md)

# Memory past 60M keys (optional; no disk involved)
git clone https://github.com/kividbio/kividb.git ~/kividb && git -C ~/kividb checkout b21d8866
cargo build --release --manifest-path ~/kividb/Cargo.toml
memory-experiment/native-memory.sh ~/kividb/target/release/kividb 12 1,10,25,50,100,200,400 > ~/current-40b.jsonl
memory-experiment/native-memory.sh ~/kividb/target/release/kividb 4  1,10,25,50,100,200,400 > ~/compact-32b.jsonl
```

**If a check fails.**
- If `run-pipeline.sh` or `run-batch.sh` refuses to start, nothing was measured. The message says which check failed: the package's checksums, the shared benchmark sources, or the target.
- A results directory whose `check-results` status isn't 0 lists the runs to repeat.

## What each run answers

| Run | Question |
|---|---|
| `batch-experiment` | Does a larger batch close the gap between plain group sync and A+B? |
| `matrix` | Plain group sync, pipelined group sync and A+B at 1 KiB and 4 KiB, 16×1, 64×1 and 16×8 outstanding, 64-record batches |
| `factors` | Batch size and segment reuse, apart and together, and how much of the pipelined gain at 16×8 is a larger sync group |
| memory | The memory per cold key past 60M keys, natively, and the compact form's saving there |

Every benchmark run reports throughput, append p99 and device bytes per payload byte, on ext4 and XFS.

## Please send back

**For each benchmark run:**
- the `.tar.gz`, its `.sha256` and the `.check.txt`;
- for this package's runs, also the `.provenance`;
- the analysis files.

**For the memory runs:** the two `.jsonl` files.

**For the session:**
- the instance type;
- `uname -a`;
- the `mkfs` commands and mount options;
- `nvme id-ctrl /dev/nvme0n1 | grep -E '^(mn|vwc)'`, which says whether the device has a volatile write cache.
