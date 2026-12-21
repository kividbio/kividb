# Tiered storage: design

Status: proposal for 1.4, open for review. Nothing here is implemented.

Tiered storage lets a dataset be larger than memory: values that are rarely
used live on a local NVMe disk, and the keys, and the values in use, stay in
memory. It is off unless configured. With it off, the server runs the code it
runs today.

This page fixes three things before any code: the targets, the engine side
(how commands meet a value that is on disk), and the interface of the disk
module, so that the two halves can be built side by side.

## Targets

The bar is what Garnet 2.2.15 delivers with its storage tier on, measured on
an Azure `Standard_L8s_v3` (local NVMe), the server on 4 cores, 1 KiB
values, 8 GiB of memory for data, and a dataset of four times that. KiviDB
with the tier on has to be at these figures or better on the same machine.

| Measure | Target |
|---|---|
| All data in memory, tier on vs tier off | no measurable difference; plain `GET`/`SET` within 3 instructions of the tier-off build |
| Memory as the dataset grows to 4x | flat: the configured limit plus the key index |
| Load, pipeline 16 | 1.0M keys/s |
| `GET` of values on disk, uniform keys | 85k ops/s unpipelined, 300k at pipeline 16; p99 1.2 ms |
| Skewed reads (Zipf) at 4x | 225k ops/s or more, p99 under 2 ms |
| Keys in memory while others are read from disk | p99 under 1.2 ms; throughput at least 55% of the same clients alone |
| `SET` over a value on disk | no disk read; 300k ops/s |
| Disk used per 1 KiB value | 1,056 bytes written; at most 2x the live data at rest, held there by segment compaction |
| Restart at 4x | under 10 s from a snapshot |
| Full sync of a 4 GB primary | under 20 s; the replica tiers what it receives |

And on behaviour, where the bar is KiviDB's own, tier off:

- Every command and every data type works on a key whose value is on disk,
  with the reply it gives today. `EXISTS`, `TYPE`, `TTL`, `EXPIRE`,
  `PERSIST`, `DEL`, `UNLINK`, `DBSIZE`, `SCAN`, `KEYS` and `RANDOMKEY`
  answer from memory, exactly, without a disk read; `DEL` counts the key.
- What is on disk survives a restart and a power cut to the same degree as
  what is in memory does, under the same `appendonly` / `appendfsync` /
  `save` settings. There is no setting under which the disk tier alone
  comes back empty.
- Replication (standalone, Sentinel and cluster), `MIGRATE`, slot
  migration, snapshots, the AOF and its rewrite, keyspace notifications,
  eviction policies, `WAIT`, transactions, `WATCH`, scripts and functions
  keep their meaning.
- A failed disk read is an error reply (`-IOERR`), never a nil: a key that
  exists is not reported as absent.

## Vocabulary

- **In memory / on disk.** Where a key's value is. The key itself, its
  time to live and its type are always in memory.
- **Demote.** Write a value to disk and replace its entry with a small one
  that says where it is.
- **Promote.** Read a value back and make its entry whole again.
- **Segment.** An append-only file of value records. **Extent**: one
  record's place in a segment, named by an extent id.
- **Segment compaction.** Copying the live records out of a sparse segment
  so the file can be deleted. (Not active defrag, which moves blocks in
  memory, and not eviction.)

## The engine side

### A third entry form

An entry (`src/store/entry.rs`) is one block: a 12-byte header, an optional
time to live, the key, and the value, in one of two forms: `INLINE` (a
string's bytes) or `WHOLE` (a `KiviDBValue`). A demoted key gets a third
form, `ON_DISK`:

```text
header (12)  [time to live (12)]  [long key length (4)]  key  locator (12)

locator:  u32 extent id | u32 record length | u8 type | u8 encoding | u16 spare
```

- The header's form bits say `ON_DISK`; no flag byte changes for keys that
  were never demoted, and a key in memory is laid out as it is today.
- The time to live stays where it is, so expiry, `TTL` and the
  `volatile-*` policies work on the entry alone.
- The type is in the locator so `TYPE`, `SCAN ... TYPE` and `WRONGTYPE`
  checks need no read. The record length feeds `MEMORY USAGE` and the
  accounting of what a promotion will need.
- The access word stays, so a promoted key keeps its LRU/LFU history.
- A 16-byte key with a 1 KiB value goes from about 1,060 bytes of memory to
  40 for its entry plus 8 for the extent table: about 48 bytes a key on
  disk, before the 8-byte bucket.

### How a command meets a value on disk

Commands reach values through `ShardMap::get` and its siblings, which hand
back a `ValueRef`. There are several hundred `match` sites on it. They do
not change. Instead:

1. `ValueRef` gains one variant, `OnDisk(Locator)`. The typed helpers the
   handlers already use (`zset_at`, `sets_at`, `with_hash_read`, the string
   readers) treat it as they treat a value of another type: they stop
   before changing anything.
2. A lookup that returns `OnDisk` to a caller that wants the value also
   records the fact for the command in flight (one store to a field of
   the command's own context).
3. When the handler returns, the runner looks at that field. Set: the
   reply is dropped, nothing is propagated, the command's keys (from its
   key specs, `src/keyspec.rs`) are promoted, and the command runs again
   from the start. Not set: nothing else happens. The promoted keys stay
   pinned in memory until that command has run again, so one more run
   serves every key the first run met; a command that reaches further
   keys through a value (`SORT … BY`, an undeclared key of a script) can
   meet another one, and each round pins what it promoted.

Step 3 relies on a rule the code already keeps: a command that finds a
value of another type changes nothing before it says so. Replication
depends on the same rule today (a command that replies with an error is
not sent to replicas). The test for it is mechanical: for every command in
the command table and every key position, run it with that key demoted and
with it in memory, and compare the reply, the resulting dataset digest and
what a replica received.

Lookups that do not want the value never set the field, and so never
promote: existence, type, time to live, deletion, rename of the entry,
`SET` and the other writes that replace a value whole (the old record's
extent is released; nothing is read).

The cost for a key in memory is the form test in the lookup, on a header
word the lookup has already loaded to compare the key, and the runner's
test of the field after the handler, placed on a word it already reads.
`handler::check_memory_limit`, `run_command` and `execute_command` keep
their instruction counts within the usual budget of 3, measured with
`scripts/perf/run.sh`.

### Where the wait happens

A promotion is a disk read, and no worker thread waits for one.

- **A command of its own** (the common case). The connection is parked the
  way long work is today (`src/deferred.rs`): its ring thread, or its Tokio
  task, serves other connections; when the read completes the command runs
  again and the reply goes out in order. The gate is not held across the
  read.
- **`MULTI`/`EXEC`, scripts with declared keys, functions.** Their keys are
  known before they start. Those on disk are promoted first, with the
  connection parked as above, and the keys are pinned in memory until the
  transaction or script ends. Then it runs alone, as today, and meets no
  value on disk.
- **A script that reaches an undeclared key on disk.** It holds the gate
  alone and has no connection to park. The read is done in place, bounded
  by `tier-read-timeout`, and counted (`tier_reads_in_script` in `INFO`);
  the documentation says to declare keys. A new setting,
  `tier-undeclared-key-reads no`, makes such a script fail with an error
  instead.
- **Blocking commands** (`BLPOP` and the rest) on a key on disk: the key is
  promoted, then the command blocks or is served as today.
- **Replicas applying the stream, and AOF replay.** One applier; it
  promotes in place. A write that replaces a value does not read.

Promotions of the same key by several commands share one read. Reads are
admitted through a bounded queue (`tier-io-depth`); past its limit a
command waits its turn, and past `tier-read-timeout` it gets `-BUSY`-class
error text of its own (`-TIERBUSY`), so that keys in memory keep their
latency while the disk is saturated.

### Reading without promoting

Promotion on every read would churn memory under a uniform scan of cold
keys. Two refinements, both inside the same mechanism:

- **`GET`, `MGET`, `GETRANGE`, `STRLEN` of a string on disk** may reply
  from the record and leave the key on disk when its access word says it
  is not coming into use (first read after demotion). A second read
  within the policy's window promotes. The bytes of such a reply count
  against the client's output buffer limit before the read is admitted,
  so replies from records are bounded like any other reply.
- **Promotion is refused while memory is over the limit and nothing can be
  demoted in time**; the read is then served from the record (strings) or
  waits (collections).

### Demotion and `maxmemory`

With the tier on, reaching `maxmemory` demotes before it evicts.

- The eviction sampler (`src/eviction.rs`) picks candidates as it does
  today. With `tier-enabled yes` a candidate is demoted: its value is
  serialized (the `DUMP` encoding of the type, without the footer) and
  appended to a segment; when the record is as durable as the contract
  asks ([When a record is synced](#when-a-record-is-synced)), the entry is swapped for an `ON_DISK` one under the shard's
  write lock, if the value has not changed meanwhile (same block, same
  holders rule as active defrag: a value something else holds is left for
  the next round).
- Demotion runs on its own threads, ahead of need (`tier-demote-ahead`,
  a fraction of `maxmemory`), so that a writer at the limit normally finds
  room. A writer that still finds none waits for a demotion in flight,
  bounded, before the policy's last resort applies.
- `maxdisk` bounds the segments. At that bound the configured policy
  applies to keys on disk as it applies to keys in memory today:
  `noeviction` refuses writes that need room, the others delete keys,
  sampled across both tiers.
- Values under `tier-min-value-size` (default 64 bytes) are not demoted:
  the entry on disk would save nothing.
- Collections are demoted whole and promoted whole. A collection in use
  stays in memory by the same access rule as a string; a very large
  collection that is touched often is simply never chosen.
- Search and vector indexes hold the documents they index in memory:
  an indexed hash or JSON key is not demoted in 1.4.
- Demotion and promotion are not writes to the dataset: no keyspace event,
  no `WATCH` invalidation, no tracking invalidation, nothing in the AOF,
  nothing to replicas. Each node tiers by its own memory.

**Ordering of the swap.** Replacing an entry by its `ON_DISK` form is
ordered as a write of that key is, the way the active expiry sweep orders a
delete (`expire_batch`): inside the command gate (shared), the write gate,
the key's hash-tag lock if it has one (not waited for: a key whose tag is
held is left for the next round), and the key's write order held whole,
then the shard's write lock. A transaction or a script, which holds the
gate alone and takes no per-key order, and a command that names the key,
which holds its order from before its first lookup to its end, therefore
never see a key change form part-way (a command such as `SMOVE` looks its
destination up twice). On a replica the applier takes the order of the keys
it names while the tier is enabled, as it does when field TTLs are watched.
None of this is held across the disk write, and none of it is on the path
of a command: the demotion thread takes it.

**Strings.** The demoter takes a hold on the entry, serializes it, and
appends with nothing held. Back under the ordering above it swaps only if
the key still maps to that same entry and nothing else holds it; otherwise
the record is released and the key is left for a later round. While the
hold is out a `SET` of the key makes a new entry, as it does while a
snapshot holds one, so "the same entry" means "the same value".

**Collections.** A collection changes in place under its own lock, so the
entry does not show a change (`SADD`, `HSET`, `RPUSH`). Demoting one needs
a write generation on the collection, read when it is serialized and
compared, under the ordering above and the collection's read lock, before
the swap. Neither the collection's lock nor the gate is held across the
append. The generation is work on every collection type's write paths, and
each command that looks a key up more than once needs its handling of an
`ON_DISK` entry checked; both come with collection demotion.

### Slabs

Demoting a value frees its block, and blocks freed across many slabs do
not return memory by themselves. Demotion therefore hands the slabs it
thinned to active defrag (`src/compaction.rs`) as candidates, within the
existing `active-defrag-cycle-max` budget. Whether the thresholds need to
move is decided from Linux RSS measurements, not ahead of them.

### Persistence, restart, replication

- **Snapshot.** A snapshot holds every key. For keys on disk it does not
  copy the values: the disk module seals its current segment and returns a
  manifest (the segments, hard-linked into the snapshot's directory); the
  snapshot stores, per key on disk, the key, time to live and locator.
  Loading it restores the entries and the extent table without reading a
  value: restart time follows the number of keys, not the bytes on disk.
  `save`/`BGSAVE` to a single portable file (`dump.kdb` for another
  machine, a backup) writes the values out in full, streamed from the
  segments, in the existing format: such a file loads on a node with the
  tier off, memory permitting.
- **AOF.** Commands are logged as today. The base of a rewrite is a
  snapshot as above. Replay promotes what it must, in place.
- **Loading with less memory than data.** Every loader (snapshot, AOF
  base, full sync, `RESTORE`, slot import) demotes as it goes once memory
  reaches the limit, so a dataset larger than memory loads in bounded
  memory.
- **Crash consistency.** After a crash, the entries recovered from the
  snapshot and the AOF name only records that exist and were synced;
  records nothing names are reclaimed by segment compaction. A record's
  checksum is verified on every read. When a record must be synced is
  the subject of the next section.
- **Full sync.** The primary streams keys on disk from their records
  without promoting them; the replica demotes under its own limit.
  `MIGRATE` and slot migration do the same per key.

### When a record is synced

Two contracts were measured. Which one 1.4 takes is open (see
[Open points](#open-points)); the engine side recommends the second.

- **Group sync.** The demoter appends, waits for `durable()` (one sync
  serves every caller waiting at that moment), and only then swaps the
  entry. A key on disk never depends on bytes that are not synced.
- **Root sync** (proposals A and B of #1225, together).
  *A:* the demoter swaps as soon as the record is in the segment. Records
  are synced in the background, and at the latest by the next checkpoint,
  which does not complete until every record its locators name is synced.
  *B:* the engine's checkpoint is the only durable map from keys to
  records. The module keeps no durable index of its own; it rebuilds its
  extent table from the checkpoint's manifest and the segment footers.

Why root sync holds after a crash: a restart loads the last completed
checkpoint and replays the AOF written after it. Every record that
checkpoint names was synced before it completed. A value demoted after
that checkpoint was either in the checkpoint (in full, or as a record it
names) or written since, and then the AOF has the command. No restart
therefore reads a record appended after the last completed checkpoint.
With the AOF off a restart returns the last save, as it does today.

Measured on an Azure L8s_v3 (8 vCPU, local NVMe, ext4 `noatime`), with
the harness of #1225, closed loop, 16 producers, appends a second, median
of three runs:

| I/O | Record | Sync per append | Group sync | Root sync | Root sync, 64 MiB flush bound |
|---|---|---:|---:|---:|---:|
| direct | 1 KiB | 10,533 | 75,468 | 162,114 | 160,496 |
| direct | 4 KiB | 10,060 | 73,285 | 121,824 | 120,360 |
| buffered | 1 KiB | 8,414 | 76,295 | 252,460 | 243,640 |
| buffered | 4 KiB | 7,327 | 59,299 | 190,714 | 182,069 |

Several rows varied by 12 to 26 % between runs, so the ratios are good to
one digit: root sync appends 1.7 to 2.2 times what group sync does with
direct I/O, and writes about half the device bytes per payload byte (1.07
to 1.17 against 1.55 to 2.9). For reference, on the same machine size
Garnet's `SET` to a dataset larger than memory ran at 306,000 a second;
the workloads differ. The crash model of the same harness found no
violation for either contract in about 3.5 million crash states.

What root sync brings with it:

- **A flush bound from the start.** With a root every second and no
  bound, 185 to 513 MiB of appended records are not yet synced at
  saturation (direct I/O). A background flush every 64 MiB
  (`tier-flush-bytes`) holds that at 64 to 100 MiB for 1 to 5 % of the
  throughput.
- **Direct I/O for segments.** Buffered appends leave hundreds of MiB to
  the checkpoint's own sync: its 99th percentile is 216 to 538 ms
  buffered without the bound, and about 1 ms with direct I/O.
- **A rule for a sync that fails.** The checkpoint that needed it fails,
  and nothing else does: the previous checkpoint and its AOF stay the
  recovery base, the AOF keeps growing, and `INFO persistence` and the log
  report it the way a failed checkpoint is reported today. The store
  stops demoting, compacting and retiring segments. The module reports
  the records the failed sync covered; the engine reads each one, and
  what reads back and passes its checksum it appends again to a new
  segment and syncs. In the measurement, waiting for a later sync of the
  same data instead never completed another checkpoint once little
  promotion headroom was left, and appending again completed one on the
  first round. A record that does not read back makes its key answer an
  error that names the condition, never an empty or another value, and
  the key is not deleted; its value comes back from the last checkpoint
  and the AOF (a restart does that; doing it for single keys on a live
  server is step 4 work). With the AOF off the last saved value is what
  comes back, as today.

## The disk module

Everything below this line is one module (`src/tier/`), with no knowledge
of keys' meaning, commands or locks above it. The engine calls it; it
calls back only where said.

```rust
pub struct ExtentId(u32);

pub struct Record<'a> {
    pub key_hash: u64,       // for compaction's callback and for recovery checks
    pub db: u16,
    pub kind: u8,            // type + encoding, opaque to the module
    pub payload: &'a [u8],
}

pub trait SegmentStore: Send + Sync {
    /// Appends a record. Returns once it is in the current segment's buffer.
    fn append(&self, record: Record<'_>) -> io::Result<ExtentId>;

    /// Completes when every record appended before the call is as durable
    /// as `tier-fsync` asks. Batched across callers.
    fn durable(&self) -> Completion<io::Result<()>>;

    /// Reads one record and verifies its checksum. Never blocks the caller:
    /// admitted through the bounded queue, completed on the module's
    /// threads (io_uring where available, O_DIRECT).
    fn read(&self, extent: ExtentId, deadline: Instant) -> Completion<io::Result<Buf>>;

    /// The same, in place, for the callers that cannot park.
    fn read_now(&self, extent: ExtentId, deadline: Instant) -> io::Result<Buf>;

    /// No entry names the record from here on.
    fn release(&self, extent: ExtentId);

    /// Another holder of the same record (COPY, a snapshot in progress).
    fn retain(&self, extent: ExtentId);

    /// Seals the current segment and returns what a snapshot must keep.
    fn checkpoint(&self) -> io::Result<Manifest>;

    /// Opens a directory after a restart, given the manifest the loaded
    /// snapshot names, and rebuilds the extent table from segment footers
    /// without reading payloads.
    fn recover(dir: &Path, manifest: &Manifest) -> io::Result<Self> where Self: Sized;

    fn stats(&self) -> TierStats;   // bytes live, bytes on disk, queue depth, read latency
}
```

What the module guarantees:

- **Extent ids are stable.** Segment compaction moves a record and updates
  the module's own extent table (id to segment and offset); entries are
  not touched and the engine is not called. An id is reused only after
  `release` has brought its holders to zero.
- **Records are immutable.** A value that changes is a new record.
- **A read returns the bytes appended or an error.** A torn or damaged
  record is `io::ErrorKind::InvalidData`, never other bytes.
- **Bounded memory and bounded queues.** Buffers come from a fixed pool;
  `read` past the queue's depth waits until `deadline` and then fails with
  `WouldBlock`.
- **Segment compaction keeps disk use within `tier-compaction-target`**
  (default 2x live bytes), paced to `tier-compaction-cycle-max` per cent
  of one core and a share of the I/O queue, and yields to reads.
- **After a crash**, `recover` with a manifest returns a store in which
  every extent the manifest's snapshot names reads back, plus every record
  made durable since; the rest is free space.

What it needs from the engine: a directory, the configuration values named
above, and calls in the order `append` → `durable` → (install locator) and
(drop locator) → `release`. Under root sync the order is `append` →
(install locator), with `durable` awaited by the checkpoint before it
completes; the module then also reports which records a failed sync
covered.

## Order of work

Each step is one pull request with its own tests and its own measurement on
Linux NVMe; the hot-path check runs on every one.

| # | Engine | Disk module |
|---|---|---|
| 1 | `ON_DISK` form, `ValueRef::OnDisk`, the re-run in the runner, with a module stub that keeps records in memory. The every-command equivalence test. | Segment files, extent table, checksums, `append`/`read_now`/`release`, model and fault tests. |
| 2 | Parked promotion for single commands on both I/O models; `MULTI`, scripts, blocking commands, replica apply. | Async `read` with the bounded queue and deadlines; `durable` batching. |
| 3 | Demotion from the eviction sampler, `maxmemory`/`maxdisk`, slabs handed to active defrag; reads served from the record. | Segment compaction with stable extent ids; pacing. |
| 4 | Snapshot with a manifest, restart, bounded-memory loading, AOF rewrite, full sync, `MIGRATE`, slot migration. | `checkpoint`, `recover`, crash tests with power-cut injection. |
| 5 | Configuration, `INFO` section, metrics, documentation, the benchmark suite that records every target above. | Tuning against the targets. |

## Open points

- Group sync or root sync ([When a record is synced](#when-a-record-is-synced)):
  the maintainer's decision. The measurements favour root sync with a
  flush bound and direct I/O.
- Which types 1.4 demotes: strings first, with collections once their
  write generation exists (see [Demotion and `maxmemory`](#demotion-and-maxmemory)),
  or all of them in 1.4.
- Whether a first read of a string on disk replies from the record by
  default, or promotes: decided by the skewed-read measurement in step 3.
- Encryption of segments at rest: not in 1.4.
- Indexed documents on disk (search, vectors): after 1.4.
- Demotion of single large collections piecewise: after 1.4; whole-key
  demotion comes first.
