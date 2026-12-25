# Memory per cold key: measured to 60M keys, and a 16-byte cut

How much memory a key costs once its value is on disk, in the design proposed for KiviDB 1.4 (kividbio/kividb#1214). It was measured on the real engine up to 60 million keys. The same measurement shows that a 4-byte extent id saves 16 bytes per key.

Like the rest of this directory it is research, marked "Not a Contribution" (see [`../README.md`](../README.md) and [`../NOTICE`](../NOTICE)).

**References:**
- Source lines are KiviDB's at `b21d8866`. No file under `src/` changed from there to `a6e9a5ac`.
- "Design line N" means `docs/design/TIERED_STORAGE.md` in #1214 at commit `5670698d`.

## Results

These are for a 16-byte key without a TTL.

| Figure | Per key | At 50M keys | What it is |
|---|---|---|---|
| The design's cold form | 68–76 B over 1M–60M keys | 3.4 GB | engine measurement (RSS) with same-size stand-in entries, plus the extent-table stand-in |
| The same, while the hash tables double | about 87 B | – | computed from the growth rule. The measured peak at 60M matched it |
| The compact form, a 4-byte extent id | 52–60 B | 2.6 GB | a proposal, measured the same way with 32-byte stand-in entries |
| The compact form's saving | 16.02–16.05 B at every scale | 0.8 GB | measured: the difference in RSS |
| The design's estimate | about 48 B, or 56 B with its bucket | – | estimate, from the design text |

All of these assume ids are reused without a generation in memory (rule 1 under [extent ids](#extent-ids-capacity-exhaustion-and-reuse)). With a generation per id, both forms cost 4 B more.

**Where the design's estimate falls short.** The design estimates about 48 bytes, "before the 8-byte bucket" (design lines 87-89). It leaves out:
- the slab rounding (+8 B);
- most of the hash table, which costs 10–21 B per key, not 8.

## What is measured, what is stood in, and what is proposed

| Part | Status |
|---|---|
| Allocator, slab classes, hash table and its growth | **The production engine**, a release build of `b21d8866`, measured |
| Cold entries | **Stood in for.** The `ON_DISK` form isn't built, so each run used inline strings whose entries are exactly the cold form's size, through the same allocation path |
| Extent table | **A stand-in** data structure, measured on its own. Its 8 B per key is a floor |
| The compact form | **A proposal**, not implemented. Its saving was measured through the stand-in |
| Key-length dependency, TTL cost, the doubling peak per key | **Computed** from the same rules, and checked against the measurements where they overlap |

**What none of this is:**
- a measurement of tiered storage itself, which doesn't exist yet;
- a native result: the runs were in Docker on arm64.

## Method

**Server and environment:**
- KiviDB `b21d8866`, default release build: fat LTO, LSE atomics on arm64, glibc malloc. Builds with the `lua` feature use mimalloc on Linux and weren't measured.
- 4 CPUs, so 32 shards (8 × CPUs rounded up, `src/store/mod.rs:144-153`), in a 7 GiB container with no persistence.
- Docker Desktop on an Apple M3 Pro, Linux 6.10 arm64.

**Load:**
- `redis-cli --pipe` from a second container on other CPUs.
- Each run loaded one server through its checkpoints (1, 10, 25, 50, 55 and 60M keys) without restarting. The two 60M figures come from reruns that loaded a fresh server straight to 60M.

**Keys and values.** Keys are `k` plus a 15-digit index, 16 bytes. Values are inline strings sized so that the entry matches a cold form:

| Stands in for | Header | Key | Value | Entry | Slab block |
|---|---|---|---|---|---|
| The design's `ON_DISK` entry: header, key, 12 B locator (design lines 74-76) | 12 | 16 | 12 | 40 | 48 |
| The compact form: header, key, 4 B extent id | 12 | 16 | 4 | 32 | 32 |

**Steady state** means a growing table's old buckets have been freed:
- **1M–55M:** two samples, 4 s apart after a 6 s pause, agreed to under 1 KB.
- **60M:** tables were still being freed then, so both forms were rerun with `scale_memory.py` as shipped, which waits until `used_memory` holds still for 5 s.
  - The 32 B rerun took 29.5 s.
  - The 40 B rerun's `settle_s` field is wrong: it was recorded with a clock mix-up, since fixed.

**What each figure is:**
- **`used_memory`** is the engine's count of requested bytes: slab blocks at their class size, and tables at their allocation size. So its per-key figure follows from sizes.
- **RSS** (`VmRSS`), and the cgroup's `memory.current` and `memory.peak`, are the independent measurements.
- **Per-key figures** are increments over the empty server.

## Measured per key

These are engine measurements, with stand-in entries the size of each cold form.

| Keys | Table load | 40 B entry: `used_memory` | RSS | 32 B entry: `used_memory` | RSS | Saving in RSS |
|---|---|---|---|---|---|---|
| 1M | 0.477 | 66.88 | 67.47 | 50.88 | 51.42 | 16.05 |
| 10M | 0.596 | 63.10 | 63.21 | 47.10 | 47.19 | 16.02 |
| 25M | 0.745 | 60.08 | 60.16 | 44.08 | 44.14 | 16.03 |
| 50M | 0.745 | 60.08 | 60.15 | 44.08 | 44.12 | 16.03 |
| 55M | 0.820 | 58.98 | 59.05 | 42.98 | 43.02 | 16.03 |
| 60M | 0.447 | 68.13 | 68.20 | 52.13 | 52.17 | 16.03 |

**Checks on these numbers:**
- **`used_memory`** equals the entry blocks plus 9 B a bucket, to 0.006 B per key, at every point.
- **RSS** sits 0.04–0.08 B per key above `used_memory` from 25M on. At 1M it is 0.6 B: a fixed 0.6 MB, spread over few keys.
- **The slab allocator:** allocated bytes exceed live bytes by at most 0.67 MiB, in partly filled regions. Its full-free and pool counters stayed at 0.

**With the extent-table stand-in added** (engine RSS plus the stand-in's RSS):

| Keys | The design's cold form | Compact form |
|---|---|---|
| 1M | 75.6 B | 59.5 B |
| 10M | 71.3 B | 55.3 B |
| 25M | 68.2 B | 52.2 B |
| 50M | 68.2 B | 52.2 B |
| 60M | 76.3 B | 60.2 B |

## Part by part

Each part is counted once; the key's 16 bytes are inside the entry. Columns:
- the design's estimate (design lines 87-89);
- the same plus its 8-byte bucket;
- the measurements.

| Part | Design estimate | With its bucket | Measured, 50M | Measured, 60M |
|---|---|---|---|---|
| Entry: header 12 + key 16 + locator 12 | 40 | 40 | 40 | 40 |
| Slab rounding to the 48 B class (`src/value_slab.rs:117`: classes 16 B apart up to 512) | – | – | 8.00 | 8.00 |
| Hash table: 9 B a bucket ÷ load | – | 8 | 12.08 (0.745) | 20.13 (0.447) |
| Extent table (stand-in) | 8 | 8 | 8.06 | 8.06 |
| Other: slab regions, allocator | – | – | 0.08 | 0.08 |
| **Total** | **48** | **56** | **68.2** | **76.3** |

**The hash table** is hashbrown's: an 8 B slot and a 1 B control byte per bucket, with power-of-two buckets per shard. A full table (7/8) grows to `with_capacity(keys * 2)` (`src/store/shard_map.rs:669`), so a table is 44–87.5% full. That costs 10.3–20.6 B per key over a growth cycle, 14.3 B on average, and puts the design's form at **66–77 B, about 70 B on average.**

**Other key shapes** (computed):
- a TTL adds 12 B to the entry, plus 8–16 B in the shard's TTL list (`src/store/shard_map.rs:1901-1903`);
- a 40-byte key lands in the 64 B class.

## Hash-table resizing

**How growth runs.**
- Small tables grow in one step.
- From 2,048 keys (`src/store/shard_map.rs:2314`), a growth moves 16 keys with each write (`2166`).
- The expiry threads move 512 at a time while the shard is idle (`src/store/mod.rs:474-531`, `src/commands/helpers.rs:721`).
- Until the move is done, the old and new tables coexist.

**What that costs:**
- With uniform keys all 32 shards cross 7/8 together, at 58.7M keys here (1,835,008 a shard).
- The tables then hold 9 B × (2^21 + 2^22) × 32 = 1,812 MB: 30.9 B per key, or **about 87 B per key** with the entry and the extent table.
- Against the state just before growth that is a step of +1,208 MB, of which 604 MB stays.

**Measured:**
- At 60M, peak `used_memory` was 604 MB above the steady value: exactly the old tables.
- Peak RSS was 4.38 GiB against 3.83 GiB steady (40 B entries), and 3.49 against 2.93 GiB (32 B).
- The cgroup's `memory.peak` agreed with `VmHWM` to within 0.02 GiB.

**Why the peak matters.** `maxmemory` is measured against `used_memory`, which counts this peak. So a doubling can trigger eviction or demotion even though the steady state fits.

## The compact form: a 4-byte extent id

The design's locator is `u32 extent id | u32 record length | u8 type | u8 encoding | u16 spare` (design line 76). The compact form keeps only the u32 extent id after the key, and moves the rest into header space that an `ON_DISK` entry doesn't otherwise use:

| Locator field | Compact form | Why it is free (`src/store/entry.rs`) |
|---|---|---|
| type, encoding | the form value: one `ON_DISK` form per record `kind` (design line 357) | the form is 8 bits (`FORM_SHIFT` 24, line 96); only `INLINE` = 1 and `WHOLE` = 2 exist (lines 109-111) |
| record length | the u16 at header offset 10. A record of 65,535 B or more uses a second layout with a u32 length after the id, +4 B for those records only | only `INLINE` entries read or write it today (lines 300, 432, 553, 573, 609, 640-647, 766) |
| spare u16 | – | unused in the design |

**The extent table** stays at 8 B per slot, holding the location. Putting the length there instead would make it 12 B and leave a 12 B saving, not 16.

**What still needs no disk read:** `TYPE`, `SCAN … TYPE`, `WRONGTYPE`, `MEMORY USAGE` and the accounting of what a promotion will need. `STRLEN` reads the record in the design either way (design lines 169-170).

### Requirements

1. **Alignment.** The id goes straight after the key, unpadded, read with `read_unaligned` (as the long-key length is written, lines 309-313), or at a 4-byte boundary. Padding it to 8, as `WHOLE` values are (`whole_at`, lines 157-160), puts a 16 B key's compact entry at 36 B, the 48 B class, and **cancels the saving** for 16 B and 32 B keys.
2. **Two forms become three.** Six sites branch as if there were only `INLINE` and `WHOLE`: lines 431, 450, 565, 599, 636 and 765.
   - `write_in_place` and `write_at_in_place` write the u16 for anything that isn't `WHOLE`.
   - `whole()` checks the form only with a `debug_assert`.

   Once the u16 holds the record length, a stray in-place write corrupts it, so these sites must name `ON_DISK` and check it in release builds.
3. **Snapshots store fields, not entry bytes.** A snapshot stores each cold key's key, time to live and locator, and loading it restores the entries (design lines 250-255), so the in-memory layout isn't persisted. The compact form keeps every locator field but the unused spare, so it needs no snapshot change as long as snapshots write those fields rather than the entry's bytes.

### Key-length dependency

The compact form saves 8 entry bytes. That moves the entry down a slab class for exactly half of all key lengths, saving 16 B, and changes nothing for the rest. This is computed for an unpadded or 4-aligned id:

| Key bytes | 8 | 12 | 16 | 20 | 24 | 25 | 32 | 36 | 40 | 48 | 64 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Saving, no TTL | 0 | 16 | 16 | 0 | 0 | 16 | 16 | 0 | 0 | 16 | 16 |
| Saving, with TTL | 0 | 0 | 16 | 16 | 0 | 0 | 16 | 16 | 0 | 16 | 16 |

The average over key lengths is 8 B. The saving is 16 B for 16-byte and 32-byte keys, with or without a TTL.

**Not worth it: a direct locator** (segment and offset in the entry, no extent table). For a 16 B key:
- it saves 8 B against the design's form (48 + 0 against 48 + 8);
- it costs 8 B more than the compact form (48 against 32 + 8);
- compaction would have to rewrite entries under the engine's locks.

## Extent ids: capacity, exhaustion and reuse

An extent id names one record, a value on disk: not a segment or a byte range. The extent table, indexed by id, maps it to the record's segment and offset. Compaction moves a record and updates its slot, and the id stays (design lines 397-401). The design's locator and the compact form both store the id as a u32. Everything in this section is computed or tested in a model; none of it is a measurement.

### Capacity

- **Live records:** 2^32 ids. Keeping 0 for "no extent" leaves **4,294,967,295 records on disk at once**. The id counts records, not bytes.
- **Addressing:** an 8-byte slot holds a u32 segment number and a u32 byte offset, so segments of up to 4 GiB, 2^32 of them. That is no practical limit. The design leaves the segment size open; a record must fit in one, and a value can be 512 MiB (`proto-max-bulk-len`).
- **Record length:** it fits the header's u16 below 64 KiB. Longer records use the second layout, +4 B in memory for those keys only.
- **Transient use:**
  - compaction moves records without new ids;
  - reads, `COPY` and snapshots hold existing ids, which only delays their release;
  - an id released after the last checkpoint stays allocated until the next one completes (below).
- **Lifetime:** ids are reused, so the total written over a database's life isn't bounded by the id. With a generation per id (below), each id is issued once per generation: 2^32 × 2^32 records with u32 generations.

At the id limit, with the design's 32 B per record (1,056 B per 1 KiB value) and disk held at twice the live bytes (`tier-compaction-target`):

| Value | Live payload at the id limit | Live bytes on disk | Disk at the compaction target |
|---|---|---|---|
| 100 B | 400.0 GiB | 528.0 GiB | 1.0 TiB |
| 512 B | 2.0 TiB | 2.1 TiB | 4.2 TiB |
| 1 KiB | 4.0 TiB | 4.1 TiB | 8.2 TiB |
| 4 KiB | 16.0 TiB | 16.1 TiB | 32.2 TiB |
| 16 KiB | 64.0 TiB | 64.1 TiB | 128.2 TiB |
| 64 KiB | 256.0 TiB | 256.1 TiB | 512.2 TiB |
| 1 MiB | 4.0 PiB | 4.0 PiB | 8.0 PiB |

Memory runs out first. 4.29 billion cold 16-byte keys need 208–240 GiB for their entries, tables and extent table, at 52–60 B each (the compact form as measured). Below about 240 GiB of memory for the key index, the index sets the limit on live payload:

| Memory for keys | Cold 16-byte keys | 100 B values | 512 B values | 1 KiB values | 4 KiB values | 16 KiB values |
|---|---|---|---|---|---|---|
| 8 GiB | 143M-165M | 13.3 GiB-15.4 GiB | 68.3 GiB-78.8 GiB | 136.5 GiB-157.5 GiB | 546.1 GiB-630.2 GiB | 2.1 TiB-2.5 TiB |
| 32 GiB | 573M-661M | 53.3 GiB-61.5 GiB | 273.1 GiB-315.1 GiB | 546.1 GiB-630.2 GiB | 2.1 TiB-2.5 TiB | 8.5 TiB-9.8 TiB |
| 64 GiB | 1,145M-1,322M | 106.7 GiB-123.1 GiB | 546.1 GiB-630.2 GiB | 1.1 TiB-1.2 TiB | 4.3 TiB-4.9 TiB | 17.1 TiB-19.7 TiB |
| 256 GiB | 4,295M-4,295M (id limit) | 400.0 GiB-400.0 GiB | 2.0 TiB-2.0 TiB | 4.0 TiB-4.0 TiB | 16.0 TiB-16.0 TiB | 64.0 TiB-64.0 TiB |

These come from [`extent-ids/capacity.py`](extent-ids/capacity.py).

### When every id is taken

| Operation | What happens |
|---|---|
| Demotion | Allocation fails before anything is written. The value stays in memory, and the refusal is counted in `INFO`. Demotion backs off until an id is free, as it already stops after a failed sync (design lines 331-332) |
| Writes at `maxmemory` | With demotion refused, the configured policy applies as it does without the tier: `noeviction` refuses writes that need room, the others evict |
| Cold reads | Unaffected: they use ids that exist |
| Hot writes | Unaffected, except that they reach the `maxmemory` policy sooner |
| Deletes, expiry, overwrites | They release ids. An id is free once its last holder is gone and no completed checkpoint names it |
| Compaction | Unaffected: it allocates no ids |
| Checkpoints | Unaffected: a checkpoint names ids that exist, and its completion frees the ids it no longer names |
| Recovery | Unaffected: it rebuilds the table from ids that exist |

Nothing wraps. The allocator hands out only free ids and never reissues one that is live or still named, so a full table means refused demotions, not overwritten records.

### Reuse and stale references

The compact form needs these rules, and the design's 12-byte locator needs the same ones:

| Concern | Rule | Memory |
|---|---|---|
| ABA: an entry names an id that was freed and reused | An id is reused only after its last holder releases it. The `ON_DISK` entry owns one hold, released when the entry block is freed, not when the key leaves the table. Frozen snapshots and reads hold the entry block (`EntryRef`, `src/store/entry.rs:36-48`), so they hold the id too | none in the entry |
| `COPY` | Two entries share one record: one more hold | a "shared" bit in the slot and a side table of extra holds, or a 4 B count in every slot |
| Outstanding reads | A read that leaves the shard lock holds the id until it installs or replies, including while it waits to be submitted | none |
| Cancellation | A cancelled read keeps its id and its segment until its I/O completes, then releases once | none |
| Concurrent deletes and updates | A delete or overwrite drops the entry's hold, and a read in flight keeps the id. A changed value is a new record with a new id (design line 401) | none |
| Compaction | It moves a record and updates the slot; the id and generation stay. A segment is reclaimed only when no read in flight resolved a location in it | a reader count per segment |
| Checkpoint references | The segments the last completed checkpoint names stay until a newer checkpoint completes. They are hard-linked into the snapshot (design line 252) and must never be recycled | none |
| Restart | Either rule below binds each id the checkpoint names to the right record | see below |
| Generation wraparound | A generation that is relied on must never wrap: an id whose generations are used up is retired for good | none beyond the generation |

**No generation in the entry.** Holds make one unnecessary: an entry never sees its id reused, because the id isn't reused while the entry exists. A small generation in the entry detects reuse only until it wraps (a 16-bit one after 65,536 reuses), so it is no substitute for holds.

**Where reuse does matter: restart.** Either of two rules is enough:
1. **Without a generation.** An id is reused only after a checkpoint that no longer names it completes. Checkpoints seal the open segment, and segments are numbered in creation order, never renumbered. A restart binds each named id to its newest record in the checkpoint's segments.
2. **With a generation per id.** The record header carries it (as in #1225's format), and the allocator persists each id's latest generation before its record is written. A restart binds the pair the checkpoint names, so reuse can follow release at once. In exchange, the checkpoint must know every live id's generation.

**What each rule costs.** Rule 1 costs no memory.

Rule 2 needs every live id's generation in memory when a checkpoint is written. A u32 next to the location makes the slot 12 B (12.06 B per extent measured, chunked):

| 16-byte cold key | Rule 1 | Rule 2 |
|---|---|---|
| Compact form | 52–60 B | 56–64 B |
| Design's form | 68–76 B | 72–80 B |

The saving stays 16 B either way. Packing a 24-bit generation into the 8-byte slot avoids the cost but leaves 40 bits for the location. Neither rule puts anything in the entry.

**Detection is a backstop.** On every read, the record's id, kind and length should match the slot and the entry, and its key hash and database number should match the key (design lines 355-357). That catches a misdirected or stale location. It can't replace the rules above: a reused id points to a valid record of another key.

### Tested in a model

[`extent-ids/model.py`](extent-ids/model.py) is a model of these rules, not KiviDB code: an extent table over append-only segments, and an engine side with entries, reads, `COPY`, checkpoints and restarts. Ids are 3 bits and generations 1 or 2, so exhaustion and wraparound take a few steps. [`extent-ids/test_model.py`](extent-ids/test_model.py) has 24 tests, all passing:

- **Exhaustion:**
  - with all 7 ids live, a demotion is refused and the value stays in memory;
  - compaction, a checkpoint and a restart still work;
  - a delete frees its id once a checkpoint no longer names it;
  - an id whose generations are used up is retired.
- **Each rule, broken on purpose:**

| Broken variant | What the test sees |
|---|---|
| An id counter that wraps | a key reads another key's value |
| An id freed on delete while a read holds it | the read returns another key's value |
| A cancelled read released at cancel and again at completion | a live id is freed and reused |
| A segment reclaimed under a read | the read fails |
| The checkpoint's segments reclaimed before the next checkpoint | a restart loses the key |
| Reuse before the next checkpoint, with ids alone at restart | a restart gives a key another key's value |
| A generation that wraps | a restart finds two records for one id and generation |
| The generation high-water lost at restart | the same |
| A 1-bit generation in the entry instead of holds | it catches one reuse and misses the next |

- **Random sequences:** the correct model runs 300 random sequences of 400 steps (sets, deletes, demotions, copies, reads in flight, cancellations, compactions, checkpoints, restarts) against a reference map, under both restart rules, with no wrong result. Each broken variant fails in some of them; the lost high-water fails only in its scripted case.

## Reproducing it

**In Docker** (12 CPUs and 8 GiB for Docker):

```sh
git clone https://github.com/kividbio/kividb.git && git -C kividb checkout b21d8866
docker build -f memory-experiment/Dockerfile -t kividb-measure:b21d886 kividb
cd memory-experiment && mkdir mine
python3 -I scale_memory.py mine/current-40b.jsonl 12 1,10,25,50,55,60     # a few minutes each
python3 -I scale_memory.py mine/compact-32b.jsonl 4 1,10,25,50,55,60
docker run --rm -v "$PWD:/m:ro" rust:1-slim-bookworm sh /m/run-extent.sh > mine/extent-table.jsonl
python3 -I summarize-memory.py mine                                          # the tables above, from your samples
```

**The image** has the same binary as the measured one (same SHA-256): KiviDB 1.3.0 built by rustc 1.89.0. The Dockerfile copies only the build inputs, because the checkout's `rust-toolchain.toml` would switch to the current stable Rust.

**The extent-id model and the capacity tables** need only Python:

```sh
python3 -I -B extent-ids/test_model.py
python3 -I extent-ids/capacity.py
```

**About the output:**
- `scale_memory.py` appends to its output file, so use a new directory.
- The shipped `raw/` holds the samples behind this README; `python3 -I summarize-memory.py` recomputes every table from them.
- A fresh run settles every checkpoint, so it needs no 60M reruns.

**Natively on Linux, at any scale.** The measurement stopped at 60M keys because of Docker's memory. `native-memory.sh` runs it on a Linux machine:

```sh
git -C kividb checkout b21d8866 && cargo build --release --manifest-path kividb/Cargo.toml   # on arm64, as in Docker: RUSTFLAGS="-C target-feature=+lse"
memory-experiment/native-memory.sh kividb/target/release/kividb 12 1,10,25,50,100,200,400 > current-40b.jsonl
memory-experiment/native-memory.sh kividb/target/release/kividb 4  1,10,25,50,100,200,400 > compact-32b.jsonl
```

- **Needs:** `redis-cli`, `python3`, `taskset`, and about 80 B of free RAM per key (400M keys: 32 GiB).
- **Machine:** an 8-vCPU, 64 GiB machine such as an Azure L8s_v3 is enough. The server runs on CPUs 0-3, as in Docker; the loader uses the rest.
- **Tested so far:** in a Linux container, where it reproduced 66.88 B per key at 1M and 2M. It hasn't been run at native scale.

## Limits

- **Stand-ins:** equal-sized inline strings for cold entries, and a dense extent table.
  - A real extent table also keeps freed slots after promotion and overwrite (chunks aren't moved or shrunk, so it is sized by its high-water mark), ids waiting for the next checkpoint, and `COPY`'s extra holds. A generation per id would add 4 B a slot (rule 2).
  - Totals add the engine's RSS to the stand-in's, measured in separate processes.
- **Loads:** 16-byte keys and no TTLs, one load per run, no demotion. Fragmentation left behind by demotion isn't measured here.
- **Platform:** Docker on arm64 with glibc malloc, up to 60M keys, on one machine. Nothing native, and no x86-64.
- **The table is now the largest part that varies, at 10–21 B per key,** for hot keys as well as cold ones. A table that grew by less than 2× would lower both the average and the doubling peak, but that would be an engine-wide change, not a tiering one.

## Files

| File | What it is |
|---|---|
| `README.md` | this summary |
| `scale_memory.py`, `gen_range.py` | the measurement in Docker, and its key/value stream |
| `native-memory.sh` | the same measurement on a native Linux machine, at any scale |
| `Dockerfile` | the image the Docker measurement uses, built from a KiviDB checkout; it reproduces the measured binary |
| `extent-table/`, `run-extent.sh` | the extent-table stand-in and its measurement (Linux) |
| `extent-ids/` | the model of id allocation, holds, reuse and recovery, its tests, and the capacity calculation |
| `summarize-memory.py` | recomputes every table above from `raw/` |
| `raw/` | the samples: `current-40b*.jsonl`, `compact-32b*.jsonl` (`*-60m-rerun` for 60M) and `extent-table.jsonl` |
| `SHA256SUMS` | checksums of the files above |
