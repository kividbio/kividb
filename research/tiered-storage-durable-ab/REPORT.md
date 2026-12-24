# Cold-key memory and pipelined group commit: results so far

This is a short report on [`memory-experiment/`](memory-experiment/README.md) and [`pipeline-experiment/`](pipeline-experiment/README.md), for the disk tier proposed in kividbio/kividb#1214 and #1225. Like the rest of this directory it is research, not a contribution. [`RUNS.md`](RUNS.md) lists every run: its command, parameters and raw results.

## Measured

### Memory per key once its value is on disk

These were measured on a release build of KiviDB `b21d8866` in Docker on arm64, for 16-byte keys without a TTL:
- the allocator, slab classes and hash table are the engine's own;
- cold entries are stood in for by entries of exactly their size;
- the extent table is a stand-in.

| Figure | Per key | At 50M keys | What it is |
|---|---|---|---|
| The design's cold form | 68–76 B over 1M–60M keys | 3.4 GB | engine measurement with stand-ins |
| The same, while the hash tables double | about 87 B | – | computed; the measured 60M peak matched it |
| With a 4-byte extent id (proposed) | 52–60 B | 2.6 GB | engine measurement with stand-ins |
| The saving | 16.02–16.05 B at every scale | 0.8 GB | measured difference |

The 52–60 B assume ids are reused without a generation kept in memory. With one, both forms cost 4 B more (see the reuse rule below).

**Where the bytes go,** at 50M keys:

| Part | Bytes |
|---|---|
| Entry (header, key, locator) | 40 |
| Rounding to the 48-byte slab class | 8.0 |
| Hash table | 12.1 |
| Extent table | 8.1 |
| Other | 0.1 |
| **Total** | **68.2** |

**Why the design's estimate is low.** The design estimates about 48 B "before the 8-byte bucket". It leaves out:
- the slab rounding;
- most of the hash table, which costs 10–21 B per key as tables fill to 7/8 and double. It's 14 B on average over a growth cycle.

**The doubling peak.** When the tables double, old and new coexist until the keys have moved. That takes the table to 31 B per key at that moment, and `used_memory`, which `maxmemory` is measured against, counts it.

### The pipelined group-commit benchmark

The revised benchmark adds a pipelined group sync to the existing contracts: one thread writes while another syncs. Its correctness was checked in Docker, on ext4 and XFS:

- **Functional checks, 32 of 32.** Every correct variant leaves no acknowledgement without a covering sync, over checked batches, in every space mode. Every deliberately broken variant is flagged.
- **Crash and fault tests** on a simulated volatile-cache device:
  - 52 of 52 runs of correct protocols, fault stops and the checker were as expected, with no acknowledged batch lost;
  - every broken variant lost acknowledged data on each filesystem.
- **Analysis and provenance:**
  - the run script refuses changed files and changed shared sources;
  - the run script rebuilds the benchmark from scratch for every run, and refuses results whose recorded source or binary differs;
  - the analysis gives no reading for changed settings, an extra option, an unknown filesystem, an incomplete run, or results without the run script's record of that build. All of these cases were tested, including a stale binary and a source changed mid-run.

**No throughput result yet:** that needs the native session.

## Proposed

1. **A 4-byte extent id in the `ON_DISK` entry,** with the type and encoding in the form value and the record length in the header's u16. It saves 16 B per key for half of all key lengths, including 16 and 32, and 8 B on average.
   - **The id must not be padded to 8 bytes.**
   - **Six sites in `entry.rs`** that assume two forms must name the third.
   - **Ids must live as long as their entry's holds,** the rule promotion installs need anyway.
   - **Capacity:** 4,294,967,295 records on disk at once. The id counts records, not bytes: 4 TiB of 1 KiB values, 64 TiB of 16 KiB values. Memory for the key index runs out first, below about 240 GiB of it (computed).
   - **When ids run out,** demotion is refused before anything is written, the value stays in memory, and the `maxmemory` policy applies. Nothing wraps.
   - **Reuse rule:** an id is reused only after its last hold goes, and then either only after the next checkpoint completes (no generation, no memory), or with a persisted generation per id (+4 B a cold key in the extent table). Neither puts anything in the entry. A model with 3-bit ids checks each rule and catches each rule broken on purpose (24 tests).
   - **No snapshot migration:** a snapshot stores each cold key's key, time to live and locator (lines 250-253 of the design, `docs/design/TIERED_STORAGE.md` at `5670698d`), and the compact form keeps every locator field but the unused spare. That holds as long as snapshots write those fields, not the entry's bytes.
2. **Plan capacity with the doubling peak** of about 87 B per key, not the steady state. Decide whether cold entries count toward `maxmemory`.
3. **Run the native session** in [`pipeline-experiment/NATIVE-SESSION.md`](pipeline-experiment/NATIVE-SESSION.md): about 2 hours on an L8s_v3, or 3.7 hours with the optional factors. It measures:
   - plain group sync, pipelined group sync and A+B on the requested matrix: 1 KiB and 4 KiB, 16×1, 64×1 and 16×8, ext4 and XFS;
   - with the large-batch session, so batch size and segment reuse stay separate factors.

## Still open

- **Nothing native yet:**
  - no NVMe throughput for any contract;
  - memory only to 60M keys, in Docker. `memory-experiment/native-memory.sh` runs it natively to 400M.
- **Stand-ins:**
  - no `ON_DISK` entries exist, so cold entries were inline strings of the same size;
  - the extent table's 8 B is a floor: a real one also keeps freed slots, ids waiting for the next checkpoint, and `COPY`'s extra holds.
- **Which reuse rule:** without a generation, reuse waits for the next checkpoint; with one, the extent table costs 4 B more a key, or its location field gets narrower. The rules, the capacity figures and the model are in [`memory-experiment/README.md`](memory-experiment/README.md#extent-ids-capacity-exhaustion-and-reuse).
- **The crash tests use a simulated device** on one arm64 kernel, test the benchmark rather than KiviDB's disk module, and include no real power loss.
- **One weak negative control:** one broken variant (`ackearly`) lost data in only 4 of 15 XFS crash runs, so it now runs 12 times. The benchmark's event checker flags it on every run.
- **The hash table** is now the largest variable cost per key, for hot keys too. A table that grows by less than 2× would lower both its average and its peak. That is an engine-wide change, not part of tiering.
