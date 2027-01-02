# Tiered storage: design

Status: accepted for 1.4, and being built. There is no setting for it yet: a
release build opens no tier, and a debug build opens one for the tests.

| | In the tree | Not yet |
|---|---|---|
| Commands | every command on a value on disk, parked on both I/O models; transactions, scripts, blocking commands, a replica's stream and the log's replay | replies from the record of a string that stay on disk |
| Demotion | by a thread of its own, every type but vector sets, time series linked to others and documents that an index covers; strings up to 32 MB, other values up to 8 MB | longer values; the settings |
| Captures, saves and starts | checkpoints that name places, full syncs and backups that read the records, starts from the snapshot a dump names, on the real disk store | loading in bounded memory, a full sync streamed as it is laid out; the rounds of [Reclaiming at the bound](#reclaiming-at-the-bound) |
| Disk module | segments, asynchronous reads, syncs in batches, the stop after a failed sync, captures, snapshots, recovery | segment compaction and the reserve; segments of one long record; direct I/O |
| Around it | | configuration, `INFO`, metrics, user documentation, the measurements against the targets below |

Tiered storage lets a dataset be larger than memory: values that are rarely
used live on a local NVMe disk, and the keys, and the values in use, stay in
memory. It is off unless configured. With it off, the server runs the code it
runs today.

This page fixes three things: the targets, the engine side (how commands
meet a value that is on disk), and the interface of the disk module, so that
the two halves can be built side by side.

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
| Disk used per 1 KiB value | 1,056 bytes written; 2x the live data at rest as a target, held by segment compaction; snapshots, full syncs and backups can hold more while they last, within `maxdisk` |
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
form, `ON_DISK`, which keeps only its record's extent id after the key:

```text
header (12)  [time to live (12)]  [long key length (4)]  key  extent id (4)  [record length (4)]  [record identity (10)]
```

- The header's form bits say `ON_DISK`, with one form value per record
  kind (type and encoding), so `TYPE`, `SCAN ... TYPE` and `WRONGTYPE`
  checks need no read. The form is 8 bits, and only `INLINE` and `WHOLE`
  use it today (`src/store/entry.rs` at `b21d8866`, lines 96 and
  109-111). No flag byte changes for keys that were never demoted, and a
  key in memory is laid out as it is today.
- The record's length is the header's u16 at offset 10, which only
  `INLINE` entries use today. A record of 65,535 bytes or more stores
  65,535 there and its length in a u32 after the id. The length feeds
  `MEMORY USAGE` and the accounting of what a promotion will need.
- The record identity is there only for a key renamed or moved while its
  value is on disk (the extended form, see
  [How a command meets a value on disk](#how-a-command-meets-a-value-on-disk)):
  the record hash of the key the record was written for (8 bytes) and that
  database's identity (2 bytes). A bit of the flags byte says it is there;
  that byte holds `HAS_TTL` and `BLESSED` and has six bits free (line 17).
- The id follows the key unpadded, accessed unaligned as the long key's
  length is (lines 309-313), or at a 4-byte boundary. Padded to 8, as
  `WHOLE` values are (`whole_at`, lines 157-160), it would cancel the
  saving below.
- Six sites assume two forms (lines 431, 450, 565, 599, 636 and 765), and
  `write_in_place` and `write_at_in_place` write the u16 for anything that
  is not `WHOLE`. They name `ON_DISK`, checked in release builds, since
  the u16 now holds a length. `Entry::remade` (line 510), which rebuilds
  an entry for a new time to live, must copy everything after the key.
- The time to live stays where it is, so expiry, `TTL` and the
  `volatile-*` policies work on the entry alone.
- The access word stays, so a promoted key keeps its LRU/LFU history.

What a key on disk costs, for a 16-byte key without a time to live and a
record under 65,535 bytes: 32 bytes of entry (its slab class), 8 for the
extent table, and its share of the hash table: 9 bytes a bucket, 10 to 21
bytes a key as tables fill to 7/8 and double. Measured with stand-ins on
`b21d8866`, from 1M to 60M keys (the memory experiment in #1247): no
`ON_DISK` form exists yet, so inline strings whose entries have exactly the
cold form's size stood in for it, and the extent table was a separate
stand-in measured on its own (8.06 bytes a key, a floor). That gives 52 to
60 bytes a key, against 68 to 76 with a 12-byte locator, and 16.02 to 16.05
bytes saved at every scale. An implementation is to be measured again.
While the tables double, the old ones add about 19 bytes a key.

The 16 bytes are one slab class, so the saving depends on the key's
length:
- **Records under 65,535 bytes:** 16 bytes for the lengths at which the
  shorter entry drops a class, 16 and 32 among them, and nothing for the
  rest. That is 126 of the lengths from 1 to 255 without a time to live,
  127 with one: about 8 bytes a key on average if every length were
  equally likely.
- **Records of 65,535 bytes or more** take the longer layout: 16 bytes for
  a quarter of the lengths, 4 on average, and nothing for a 16-byte key
  without a time to live (16 with one).
- These averages assume a spread of key lengths; they are not measured.
  A key set saves 16 bytes for each key at a length that gains.

The extended form adds 10 bytes, which rounded to a slab class cost 16
bytes for 158 to 161 of the key lengths from 1 to 255 and nothing for the
rest: about 10 bytes on average, 2 more than the 12-byte locator for short
records and 6 more for long ones. A 16-byte key without a time to live and
with a short record goes from 32 to 48 bytes. Only keys renamed or moved
while on disk pay it, and `RENAME` back to the record's own key drops it.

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

The rule holds for a command that names one key, whose first look at it
tells. It does not for one that names several: `BLPOP a b` may have popped
from `a` by the time it looks at `b`, and would pop again on its second run.
So a command that names several keys has all of them read back before it
starts, unless it needs no value of theirs (`DEL`, `EXISTS`, `RENAME`, `MSET`
and the like). The runner asks this, and whether a value was met, only when
the tier is on, behind the flags it tests before every command for keyspace
events. What a lookup keeps is a hold of the entry it met, so it is that
value that is read back, whatever key and database the command reached it by
(`src/store/promote.rs`; the test is `tests/on_disk_commands.rs`).

Lookups that do not want the value never set the field, and so never
promote: existence, type, time to live, deletion, rename of the entry,
`SET` and the other writes that replace a value whole (the old record's
extent is released; nothing is read).

A record carries the record hash of the key it was written for and its
database's identity, and every read checks them
([The disk module](#the-disk-module)). Commands that give a value another
name keep that check without touching the disk:
- `RENAME`, `RENAMENX` and `MOVE` of a key on disk hand its extent id to
  the destination's entry. The record stays as it is and is not released.
  The destination's entry takes the extended form, with the record's own
  hash and database identity, unless those are the destination's (`RENAME`
  back to the record's own key). An entry that already has them passes
  them on, so they name the key and database the record was written for
  however often the key moves.
- `MOVE` moves the entry block itself today (`src/commands/generics.rs`,
  `put_back`), and an extended block still does. A plain one is rebuilt in
  the extended form with its access word, time to live and `BLESS` flag,
  so the first `MOVE` of a key on disk allocates a block where today it
  allocates none. `RENAME` builds the destination's entry, as it does for
  a key in memory.
- None of these reads or writes the disk, or takes an extent id or a pool
  buffer, so a full disk, `-TIERBUSY` and a lack of ids cannot fail them.
  They run with memory full, as `src/eviction.rs` allows
  (`allowed_when_out_of_memory`), with the one entry block each allocates.
- `COPY` reads its source before it looks at the destination
  (`src/commands/generics.rs`, `COPY`), so a source on disk is promoted
  and the command runs again, as for any command that wants a value. The
  copy is a value of its own in memory, admitted as any write is, and is
  demoted later, if at all, into a record of its own. With memory full
  `COPY` is refused before it runs, since `allowed_when_out_of_memory`
  does not list it. A failed read answers `-IOERR` and changes nothing. A
  `COPY` onto a key that exists, without `REPLACE`, still promotes its
  source and then answers 0; promotion is not a write, so the dataset is as
  it was.
- `SWAPDB` moves each database's identity with its keys, so no record
  changes database and no entry changes.
- `EXPIRE`, `PERSIST` and the other changes to a time to live rebuild the
  entry with its record identity.
- Replicas applying the stream and AOF replay run these commands the same
  way: entry changes for `RENAME`, `RENAMENX` and `MOVE`, a promotion in
  place for `COPY`.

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
  transaction or script ends. Then it runs alone, as today.
  `RENAME`, `RENAMENX` and `MOVE` only move the entry, which a key-spec
  flag says, so their source stays on disk, unless a later command of the
  same transaction names the destination (names are compared without
  regard to the database, which can only promote more). A value on disk
  that a transaction still meets, through `SORT ... BY` for one, is read
  in place, as for an undeclared key of a script, below.
- **A script that reaches an undeclared key on disk.** It holds the gate
  alone and has no connection to park. The read is done in place, admitted
  within `tier-read-timeout`, and counted (`tier_reads_in_script` in `INFO`);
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
  serialized (this server's own encoding, whole: a `DUMP` of a sketch leaves
  out what Redis does not have) and
  appended to a segment; when the record is synced
  ([When a record is synced](#when-a-record-is-synced)), the entry is swapped for an `ON_DISK` one under the shard's
  write lock, if the value has not changed meanwhile (same block, same
  holders rule as active defrag: a value something else holds is left for
  the next round).
- Demotion runs on its own threads, ahead of need (`tier-demote-ahead`,
  a fraction of `maxmemory`), so that a writer at the limit normally finds
  room. A writer that still finds none waits for a demotion in flight,
  bounded, before the policy's last resort applies. A demotion takes its
  extent id when it appends, before anything is written; when the module
  has none to give, the value stays in memory.
- `maxdisk` bounds every segment file on disk, each counted once however
  many directories link it: those the tier links, those only snapshots
  link (the published one, an older base still needed, both candidates of
  a publication whose outcome is unknown), those full syncs and backups
  link while they stream ([Captures](#captures)), and those reads and
  compaction pin. Compaction's output counts from its first byte, and
  manifests count too; `INFO` shows the bytes by holder. Demotion stops
  short of `maxdisk` by a reserve (a segment and a manifest), so that
  compaction and the next checkpoint's publication still have room.
  `maxdisk` bounds the tier directory only: a capture's spill file is the
  engine's, in its data directory, and is not counted.
- When demotion stops: compaction frees what only the tier links; if files
  only snapshots link take space, a checkpoint is requested, since
  installing it removes the directories it supersedes. Right after a
  checkpoint its snapshot links every segment with a live record, so
  compaction must be able to take those too, or nothing would be left to
  reclaim: with the AOF on, it goes by the rounds of
  [Reclaiming at the bound](#reclaiming-at-the-bound). With the AOF off no
  checkpoint is requested, since it would change what a restart returns,
  and compaction takes only what the tier alone links; the policy below
  applies, and `INFO` and the log say how much the last save holds. Files a full sync or backup holds go when it ends. If space is
  still short after `tier-capture-disk-timeout`, the capture holding the
  most bytes that nothing else links is cancelled: a full sync is dropped,
  as one past its queue limit is today (`src/replication/mod.rs`), and the
  replica syncs again; a backup fails with an error. Meanwhile the
  configured policy applies to keys on disk as it applies to keys in memory
  today: `noeviction` refuses writes that need room, the others delete
  keys, sampled across both tiers, but only for space that deleting keys
  frees.
- Values under `tier-min-value-size` (default 64 bytes) are not demoted:
  the entry on disk would save nothing.
- Collections are demoted whole and promoted whole. A collection in use
  stays in memory by the same access rule as a string; a very large
  collection that is touched often is simply never chosen.
- Not demoted yet, and to be before 1.4 is released: hashes and sets whose
  fields or members have deadlines (the sweep that keeps those looks at the
  value), time series, vector sets, and values longer than a segment.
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

### Reclaiming at the bound

With the AOF on, a tier that has to get back under its bound works in
rounds:

1. Compaction copies live records out of the sparsest segments, those a
   snapshot links included, and moves their slots. It fills as many output
   segments as fit in the room there is: the bound (`maxdisk`, or what the
   tier held at `started()` plus the reserve while it is above `maxdisk`)
   less what the tier holds now, less a manifest. A victim may be emptied
   part-way, and the rest of it in a later round.
2. The engine takes a checkpoint whose cut comes after those moves, so that
   its snapshot names the copies. A checkpoint already running does not
   count. `stats()` says when a round waits for one.
3. When that checkpoint is installed, the snapshots before it let go, and
   the victims that are empty are unlinked. Their space is the room of the
   next round.

Until step 3 every victim's file stays, through the links of the snapshots
that name it, so a crash at any point restarts from one of those, and the
copies are among what `bound()` unlinks. If the checkpoint fails, nothing
is removed and no further output is started until one succeeds.

The first round may have room for one segment only, and may free no more
than it wrote. The room grows as rounds go on, and using all of it matters:
a checkpoint writes every key. In a model of 400 segments, each 60% live,
going down to 240 takes 240 checkpoints with one output each and 11 when
each round fills the room, with the same peak of 401 segments.

Rounds stop when the tier is under the bound less the reserve, or when the
dead records in the candidates add up to less than one segment; from there
the policy decides, as above. A segment that a full sync or a backup links
is not a candidate, since a checkpoint does not free it; those go by
`tier-capture-disk-timeout`.

### Slabs

Demoting a value frees its block, and blocks freed across many slabs do
not return memory by themselves. Demotion therefore hands the slabs it
thinned to active defrag (`src/compaction.rs`) as candidates, within the
existing `active-defrag-cycle-max` budget. Whether the thresholds need to
move is decided from Linux RSS measurements, not ahead of them.

### Persistence, restart, replication

- **Snapshot.** A snapshot holds every key. For keys on disk it does not
  copy the values. It stores, per key on disk, the key, time to live,
  record kind and length, extent id, the record's location (segment number
  and offset) and, for an entry in the extended form, the record's
  identity; and with each database, its identity. The segments it names
  are hard-linked into its directory ([Captures](#captures)). Loading it
  restores the entries and the extent table without reading a value:
  restart time follows the number of keys, not the bytes on disk. The keys
  on disk come first in the file, before any value: a load binds every id
  the snapshot names, and only then appends, so a demotion during the load
  cannot take an id that is still to be bound. The locations are
  checksummed, each part with XXH3-64 as the parts of a spill file are
  today, and a mismatch stops the load.

  Such a file starts with `KIVIDBT1`, then the keys on disk in parts of at
  most 1 MiB, each with its length and the XXH3-64 of its bytes seeded with
  its number, up to a part of no bytes. The first part begins with the
  snapshot's id (the tier's and its number), then each database's identity
  and how many of its keys follow. Databases that the server does not have,
  but the one that saved the dump it started from had, are among them: an
  identity stays taken. The image with the keys in memory comes
  after that, as in a file without the tier, compressed or not. A release
  before 1.4 refuses the file by its first bytes, and so does a server
  without that tier, a `preload-file` and the tools that compress a
  snapshot. With no value on disk, the file is the image alone, which any
  release reads.

  A start reads the time series on disk, for the labels they are found by;
  they stay on disk. One that cannot be read, after a few times, fails the
  start. A master also reads the values on disk for the fingerprint of its
  dataset (`src/replication/digest.rs`), by which a replica that holds the
  same is continued, if they are at most 1 GiB (4 KiB added for each) and
  read within two seconds. Otherwise it has no fingerprint, and replicas
  are sent the dataset.

  A save that is installed removes the snapshots before it, so a start goes
  ahead only if every snapshot with values in the tier is known for what it
  is:

  - the one the dump names, or an older one of that tier; or
  - one of a save that did not end. Before a save publishes a snapshot with
    values, it writes and syncs `dump.kdb.saving` in the data directory, with
    the tier's id and the newest snapshot there is: later ones of that tier
    are its own. A mark that is there stays, and explains those of the saves
    after it too; it goes once a dump is installed and synced. Before a dump
    takes its place, the mark is written again with the snapshot's number and
    the dump's temporary name. That name is there until the dump has its
    place, in one step, so the mark says for itself whether the save got as
    far: if it did, neither that snapshot nor an earlier one is of a save
    that did not end, also when the dump is gone by the next start and the
    mark is still there. A start settles this before it removes temporary
    files.

  Any other belongs to a dump that is not here: there is none, as with a
  volume that is not mounted, or it names no values, or those of another
  tier or of an earlier save. The start is refused before anything is
  removed or written, with an error that names what was found, the tier's
  directory and the ways out. A file named by `preload-file` is refused
  with any tier that holds values: it is to be given an empty one. A
  snapshot that cannot be read counts as one with values.

  While the tier has values of an earlier snapshot, a dump with every value
  in it names its snapshot all the same, so that a start between its rename
  and the removal of the earlier ones knows that they are older. The next
  save without a value on disk writes the plain file again.
  `save`/`BGSAVE` to a single portable file (`dump.kdb` for another
  machine, a backup) writes the values out in full, streamed from the
  segments, in the existing format: such a file loads on a node with the
  tier off, memory permitting.
- **AOF.** Commands are logged as today. The base of a rewrite is a
  snapshot as above. Replay promotes what it must, in place. It asks a busy
  disk again for up to a minute; any other failed read stops the start, with
  the dump and the logs as they were, since a write that is left out makes
  another dataset.
- **Loading with less memory than data.** Every loader (snapshot, AOF
  base, full sync, `RESTORE`, slot import) demotes as it goes once memory
  reaches the limit, so a dataset larger than memory loads in bounded
  memory. A start (snapshot, then AOF) deletes no key for room, as today,
  and no checkpoint can be published during it to free the files of the
  snapshot being loaded. A server that was near `maxdisk` when it stopped
  could therefore need more than `maxdisk` to start. Demotion during a
  start may therefore pass `maxdisk`, until the filesystem's free space is
  down to the reserve (a segment and a manifest), and the log says so. If
  the start needs more than that, it fails with an error that says so, and
  every file the snapshot and the AOF need is kept.
  The engine calls `started()` once the AOF is replayed and before the
  first client is served; from then on `maxdisk` bounds demotion again.
  A tier above `maxdisk` at that point demotes nothing until it is back
  under the bound less the reserve. With the AOF on, the engine requests a
  checkpoint first, since the files of the loaded snapshot go only when
  that is installed, and then reclaims in rounds
  ([Reclaiming at the bound](#reclaiming-at-the-bound)). With the AOF off,
  compaction takes only files that nothing but the tier links. In both
  cases its output has to fit under what the tier held at `started()` plus
  the reserve, so the tier never holds more than that.
- **Crash consistency.** After a crash, the entries recovered from the
  snapshot and the AOF name only records that exist and were synced;
  records nothing names are reclaimed by segment compaction. A record's
  checksum is verified on every read. When a record must be synced is
  the subject of the next section.
- **Full sync.** The primary streams keys on disk from their records
  without promoting them; the replica demotes under its own limit.
  The replica keeps its last snapshot, and the files that one links, until
  a checkpoint of the new dataset is installed: if the primary goes away
  part-way, that snapshot is what a restart returns. For a time it can
  therefore hold two datasets on disk. The load follows the rules of a
  start: the engine calls `loading()` before it, demotion may pass
  `maxdisk` until the filesystem's free space is down to the reserve, and
  `started()` ends it, with the same way back under the bound. If the
  filesystem has no room for both, the full sync fails with an error that
  says so, and the last snapshot is kept.
  `MIGRATE` and slot migration do the same per key.

### Captures

A checkpoint (and `SAVE`), a full sync and a backup each capture the
dataset: they take the write gate's cut, freeze the dataset
(`freeze_dataset`, `src/snapshot.rs`, which holds string entries as
`EntryRef`s), and write it out after the cut, with writes going on. Only
what writes `dump.kdb` takes `CHECKPOINT_LOCK` (`src/aof.rs`); a full sync
(`begin_full_sync`, `src/replication/mod.rs`) and a backup (`run_backup`,
`src/commands/backup.rs`) take only the cut, so they overlap checkpoints
and each other. With keys on disk a capture has two phases:

1. **Resolution, one capture at a time.** The capture takes the tier's
   capture turn, then the cut, and freezes the dataset. From the moment it
   has the turn, a release marks its slot instead of freeing it, so every
   id it froze keeps its location. A key on disk of any type is frozen as
   its entry, as strings are, never encoded. For each frozen id it reads
   the slot under the slot's lock and pins the segment, links that segment
   into its own directory, and drops the pin. The location (12 bytes a key
   on disk) goes to the capture's spill file in every case, a full sync's
   and a backup's too, never to a list in memory.
   Resolution then ends: the marked slots are freed chunk by chunk, each
   under its own lock, with foreground work going on between chunks, and
   only after that does the next capture take the turn.
2. **Streaming, side by side.** The capture writes out what it froze. For
   a key on disk a checkpoint writes the location, and a full sync or
   backup reads the record through its own link. Neither looks an id up
   again: ids released now are free at once, and compaction may move or
   reclaim anything, since the capture's links keep the files it named.

The turn covers taking the entries, not only resolving them. A slot's mark
bit does not say which capture set it: a capture that froze while another
was resolving would have ids it froze freed by the other's sweep, and
reused, before it resolved them. For the same reason the next capture
waits for the sweep. The turn comes after `CHECKPOINT_LOCK` and before the
cut, in the order `checkpoint_turn` already keeps; a caller inside a write
(a `SAVE` in a `MULTI`) only tries it, and is told that a capture is in
progress, as it is told about a checkpoint today.

Dropping a capture, `resolve`, `resolved`, `publish` and `installed` work on
the filesystem or go over the marked slots. The engine calls them with no lock
held and writes going on, so one whose freeze fails is dropped after the cut,
and never on a thread that serves clients, but for a `SAVE`, whose client waits.

A capture cancelled while resolving drops its links and ends resolution,
sweep included; one cancelled while streaming drops its links. A slow
replica holds files, never ids: checkpoints complete and ids are reused
while it streams, and the files it holds count against `maxdisk`. The
directories of full syncs and backups are removed when they end, and at
start.

A checkpoint is published in this order:
1. every record it names is synced, with the tier directory's entries for
   their segments. Both are so already: no entry names a record before its
   sync, and a record counts as synced only once its segment's directory
   entry is. The checkpoint waits for no sync of an append, and one that
   fails does not touch it;
2. its segments are linked into its directory (during resolution);
3. its files and its directory are synced, so that the links are durable;
4. the directory is renamed into place;
5. the parent directory is synced.

The engine installs the dump that names the directory after step 5. A crash
before step 3 completes can lose links that were made, so a rename before
it could publish a directory without them.

**A snapshot is removed only once a later checkpoint is installed:** its
directory published in the five steps, and the dump that names it renamed
into place with the engine's data directory synced, every step without an
error. Until then every snapshot that a start might find stays, with all
its links and the AOF that goes with it. A checkpoint that fails at any
step removes nothing.

- If a rename succeeded and the sync after it failed, the outcome is
  unknown and a start may find either snapshot. A later directory sync that
  succeeds does not settle it: Linux reports a failed writeback once, and a
  sync after that can succeed even if the rename never reached the disk.
- A start that loads one of two candidates does not settle it either. After
  a crash of the process alone, a start reads the new dump from the page
  cache, whether or not its rename has reached the disk. If power then
  fails, the next start can find the dump before it. The tier can be on
  another filesystem than the dump, with nothing that orders the two, so
  removing the older directory in between could reach the disk first.

A start that finds two candidates therefore keeps both, and the module says in
its statistics how many snapshots there are. With the AOF on,
the engine requests a checkpoint after `started()`, which settles it; with
the AOF off the older one stays until the next save. `INFO` shows what it
holds.

### When a record is synced

**Before its key gives up the value.** The demoter appends, waits for
`durable()` (one sync serves every caller waiting at that moment), and only
then swaps the entry. A key on disk never depends on bytes that are not
synced. This is pipelined group sync: the module writes the next batch while
a sync of the one before it runs, into segments that were written once and
are reused.

**When a sync fails,** the demotions waiting for it fail: their records are
released and their keys stay in memory. Demotion and compaction stop:
`append` refuses until a delay has passed, then takes records into a new
segment, whose first sync is the retry. Success ends the stop, and failure
doubles the delay. No checkpoint, and no key already on disk, depends on the
failed sync. Nothing past the failed segment's synced end is ever named, so
compaction can empty that segment as any other, reading up to that end.

The other method measured was root sync (proposals A and B of #1225,
together): the swap comes as soon as the record is in the segment, and the
next checkpoint syncs what it names. It leaves values whose only copies are
the AOF and bytes not yet synced, needs a flush bound, and needs a rule for
rereading and rewriting records after a failed sync. Its part B stands under
either method: the engine's checkpoint is the only durable map from keys to
records, and the module keeps no durable index of its own.

Appends a second, as a multiple of root sync's, on an Azure L8s_v3 (local
NVMe without a volatile write cache), direct I/O, reused segments, batches of
at most 64, median of 5 pairs, with the harness of #1247:

| Record | Appends outstanding | ext4 | XFS |
|---|---|---:|---:|
| 1 KiB | 16 | 1.30 | 1.17 |
| 1 KiB | 64 | 1.40 | 1.39 |
| 1 KiB | 128 | 1.54 | 1.51 |
| 4 KiB | 16 | 1.14 | 1.13 |
| 4 KiB | 64 | 1.55 | 1.56 |
| 4 KiB | 128 | 1.13 | 1.15 |
| 1 KiB | 16 and 128 in turn | 1.42 | 1.42 |

In three of these the pairs reach 1.0 or below (4 KiB at 16 on both, 4 KiB
at 128 on ext4). At the most, 772,000 records of 1 KiB a second were synced,
and the 99th percentile until a record is synced was 0.13 to 0.90 ms, against
61 to 809 ms.

- **Reused segments are part of the choice.** With segments that are new or
  grow, a sync also writes the file's metadata, and group sync was slower
  than root sync in earlier runs: 0.69 to 0.78 of it on XFS.
- **A mode that waits when nothing is queued** (adaptive group sync) was
  0.97 to 1.01 times the better of plain and pipelined, and is left out.
- **A drive with a volatile write cache** is not measured yet. A sync costs a
  flush there, so demotion may be slower; what a key on disk depends on is
  the same.

## The disk module

Everything below this line is one module (`src/tier/`), with no knowledge
of keys' meaning, commands or locks above it. The engine calls it; it
calls back only where said.
The calls are in the code as traits, which have the exact signatures: those
that keep, read and release records in `src/tier/mod.rs`, and those for
captures and restarts in `src/tier/capture.rs`.

```rust
pub struct ExtentId(u32);

pub struct Location {
    pub segment: u64,        // never reused, also across restarts
    pub offset: u32,
}

pub struct Record<'a> {
    pub key_hash: u64,       // the record hash of its key: XXH3-64 with the tier's seed
    pub db: u16,             // the database's identity, which SWAPDB moves with it
    pub kind: u8,            // type + encoding, opaque to the module
    pub payload: &'a [u8],
}

pub trait SegmentStore: Send + Sync {
    /// Appends a record. Returns once it is in the current segment's buffer.
    fn append(&self, record: Record<'_>) -> io::Result<ExtentId>;

    /// Completes when these records are synced, batched across callers. An
    /// error means that some of them never will be: none may be named, and
    /// each is released. It says nothing of other records.
    fn durable(&self, extents: &[ExtentId]) -> Completion<io::Result<()>>;

    /// The record hash of a key, with the tier's seed.
    fn record_hash(&self, key: &[u8]) -> u64;

    /// Where the record is now, pinned: called at the lookup, with the
    /// shard locked. `expect` is what the entry says of the record: its
    /// length, and the key hash and database it was written for. A read then
    /// needs neither the id nor the entry, and the segment stays until the
    /// pin is dropped.
    fn pin(&self, extent: ExtentId, expect: Expect) -> Pinned;

    /// Reads one record and verifies its checksum. Never blocks the caller:
    /// admitted through the bounded queue, completed on the module's
    /// threads (io_uring where available, O_DIRECT).
    fn read(&self, pinned: Pinned, deadline: Instant) -> Completion<io::Result<Buf>>;

    /// The same, in place, for the callers that cannot park.
    fn read_now(&self, pinned: Pinned, deadline: Instant) -> io::Result<Buf>;

    /// No entry names the record from here on: deleted, overwritten,
    /// expired, flushed, promoted, or never installed. Called once per
    /// record. An entry rebuilt, renamed or moved still names it, and a
    /// block let go of by its last holder never calls it. `len` is the
    /// payload's length, as in `Expect`: the slot does not hold it, and the
    /// module counts live bytes by segment without a read.
    fn release(&self, extent: ExtentId, len: u32);

    /// Takes the capture turn once the previous capture's sweep is done.
    /// Releases mark their slots from here until `resolved`. The engine
    /// takes the write gate's cut and freezes the dataset next.
    /// `try_capture` does not wait.
    fn capture(&self, kind: CaptureKind) -> io::Result<Resolving>;

    /// Where a frozen id's record is: the slot read under its lock, the
    /// segment pinned, linked into the capture's directory, then unpinned.
    /// Called from several threads, once writes go on again.
    fn resolve(&self, capture: &Resolving, extent: ExtentId) -> io::Result<Location>;

    /// Ends resolution. Marked slots are freed chunk by chunk, each under
    /// its own lock, and then the turn passes to the next capture.
    fn resolved(&self, capture: Resolving) -> Resolved;

    /// Reads a captured record through the capture's own link.
    fn read_captured(&self, capture: &Resolved, at: Location, expect: Expect, deadline: Instant) -> Completion<Buf>;

    /// Publishes a checkpoint's capture, in the five steps of Captures,
    /// with its manifest. Removes no other snapshot: `installed` does. An
    /// error is a failure or an unknown outcome. A capture of any other
    /// kind, and one that failed or was cancelled, ends when it is dropped,
    /// and its directory with it.
    fn publish(&self, capture: Resolved) -> io::Result<SnapshotId>;

    /// The dump that names this published snapshot is renamed into place
    /// and its directory synced, without an error: every snapshot directory
    /// before it goes.
    fn installed(&self, snapshot: SnapshotId);

    /// The tier's id, and the snapshots that are there, each with its number and
    /// whether it holds records (one that is damaged counts as one that does).
    /// One that is to go is listed until its files have gone. Asked at a start
    /// before `bound()`, with nothing removed until then.
    fn tier_id(&self) -> [u8; 16];
    fn published(&self) -> Vec<Published>;

    /// Opens a directory after a restart, from the snapshot that the loaded
    /// dump names, by the manifest in that snapshot's directory. Every
    /// segment the manifest lists must be linked there, with the tier's id
    /// and its number in its header; a link anywhere else does not count.
    /// The record-hash seed comes from the tier's identity file. A snapshot is
    /// named by the tier's id and its number, and one of another tier is
    /// refused: a dump can be copied to a server that has one of that number.
    /// `None` when there is no dump (the AOF alone, after a crash before the
    /// first checkpoint) or it holds every value: no record is anyone's then,
    /// and the snapshots there are stay until a later one is installed.
    fn recover(place: Self::Place, snapshot: Option<SnapshotId>) -> io::Result<Self> where Self: Sized;

    /// Binds an id the loaded snapshot names to the location it names,
    /// without reading the record. Fails if that segment is not in the
    /// manifest or the location lies past the end the manifest gives it.
    /// `len`, which the snapshot has, is counted as in `release`. The id is the
    /// one the record had, as its header says: compaction finds the slot by it.
    fn bind(&self, extent: ExtentId, at: Location, len: u32) -> io::Result<()>;

    /// Every id of the snapshot is bound: the others are free, what the
    /// crash left behind is unlinked, and `append` is allowed from here on.
    fn bound(&self);

    /// A full sync is about to be loaded into a running store: until
    /// `started()`, `append` is bounded as during a start.
    fn loading(&self);

    /// The start, or the load of a full sync, is done. `maxdisk` bounds
    /// `append` from here on; before it, only the filesystem's free space
    /// does. A load that fails ends with this call too.
    fn started(&self);

    fn stats(&self) -> TierStats;   // bytes live; files on disk, each once, by holder; extent table size; queue depth; read latency
}
```

What the module guarantees:

- **Extent ids are stable.** Segment compaction moves a record and updates
  the module's own extent table (id to segment and offset); entries are
  not touched and the engine is not called. A slot is 8 bytes: a 31-bit
  index into the module's table of segments, which holds each segment's
  64-bit number, a mark bit (below), and a 32-bit offset.
- **Compaction moves a slot only from where it copied.** Under the slot's
  lock it compares the whole slot with the exact location it copied from
  (segment and offset, unmarked), and moves it only if they are equal; a
  free or marked slot, or any other location, means the record died or was
  released meanwhile, and the copy is dropped. A live slot is not enough:
  an id freed and reused, even by the same key, is live at another
  location. A segment's index is not reused while compaction holds that
  segment, so the comparison cannot match a newer record.
- **A record is checked against the key it was written for.** Its header
  carries the record hash of that key and that database's identity. Every
  read compares them with what the entry expects: the record identity of
  an extended entry, otherwise the record hash of the entry's own key and
  its database's identity. A match is a check, not proof: two keys can
  share a hash. What names a key's record is its location. No record is
  shared, so the extent table keeps no hold counts.
- **The record hash is persistent.** It is XXH3-64 of the key's bytes, as
  the client sent them and nothing else, with a 64-bit seed. KiviDB
  already relies on XXH3-64 values that outlive the process (`xxhash-rust`;
  `hash_of_end`, `src/aof.rs` at `b21d8866`, line 452), and its output is
  fixed by its specification. The seed is drawn from the operating system
  when the tier directory is made, and stored with the tier's id in its
  identity file, which is written, synced and renamed into place, and its
  directory synced, before the first segment exists. The seed never changes
  when that file is written again (for segment numbers, below), and
  every manifest carries it too. A start that finds segments but no
  identity file refuses to load rather than draw a new seed. The hash the
  shard map uses (`ahash::RandomState::new()` per shard,
  `src/store/shard_map.rs`, lines 360 and 524) is seeded anew in every
  process and never goes into a record.
- **Reads pin at the lookup.** `pin` reads the slot and pins its segment
  under the slot's lock, with the shard locked, so a read needs neither
  the id nor the entry while it waits or runs. Moving a slot takes the same
  lock; a segment is reclaimed only once no slot points into it and its
  pin count is zero, so a read that saw the old location has pinned it
  first.
- **An id is reused once nothing can still resolve it.** Snapshots record
  locations, so no checkpoint depends on an id, and captures stream from
  locations, so apart from a lookup only a capture's resolution resolves
  ids. An id released
  while no capture resolves is free at once. One released while a capture
  resolves sets its slot's mark bit and keeps its location until that
  resolution ends; the sweep that follows frees the marked slots chunk by
  chunk, and the next capture takes the turn only after it. An id taken by
  a demotion that never installed follows the same rule. Free ids sit on
  per-chunk lists threaded through their own slots, so a release writes
  only into its own slot and allocates nothing.
- **The extent table grows only for demotion.** It is allocated in chunks
  of 65,536 ids. An append takes the lowest chunk with a free id, or a new
  chunk; the id is taken before anything is written, so appends in flight
  cannot overshoot. A top chunk whose ids are all free is returned. The
  table spans the most ids in use at once (named by entries, in flight, or
  marked), rounded up to a chunk. It has no cap of its own: all of its
  allocations (a chunk, the chunk directory, the map of chunks with free
  ids) happen in `append`, which can refuse, or at a load in `bind`, which
  fails the load, and count against
  `maxmemory`, and `INFO` shows its size. Deletion, expiry and every other
  release never allocate. Ids left in top chunks after large deletions
  stay there in 1.4.
- **Segments are kept while anything may need them.** The slot of a record
  in flight holds its location from `append`, so its segment is kept. The
  module unlinks a segment once no slot points into it and nothing pins
  it. A capture links each segment it names while that segment is pinned,
  so the file stays while a published, running or possibly published
  snapshot, a full sync or a backup may read it. A file is reused for a
  new segment only while the module holds its only link, and nobody reads
  it any more; two are kept for that at the most. A reused
  file takes a new number, and each segment's header carries the tier's id
  and its number.
- **Segment numbers never repeat, across restarts too.** The manifest and
  the files present do not ensure that alone: a segment made after the
  loaded snapshot can be unlinked with nothing left to record its number.
  The tier's identity file therefore holds a limit, and a number is used
  only while it is below a limit already synced. To pass it, the module
  writes the file again with the limit raised by 1,024, synced, renamed
  into place and its directory synced, before it makes the segment. A
  start numbers from the limit it finds, and refuses to load if the
  manifest or a segment file has a number at or above it. That is one
  small write for every 1,024 segments, and a restart skips at most 1,024
  of the 2^64 numbers. If the write fails, no segment is made, as when a
  segment's own sync fails.
- **What a crash leaves is unlinked, never reused.** At `bound()` the
  module unlinks from the tier directory every segment and temporary file
  the loaded snapshot does not name, before the AOF is replayed, so that
  the replay has the space. No restart needs them: a start that fails
  after that loads the same snapshot again. Links in other directories are
  not touched. An unlink that fails does not fail the start: it is logged
  and tried again with a growing delay, and at the next start. Until it
  succeeds the file counts against `maxdisk` and shows in `INFO`; its
  number and its name are never used again, so nothing can read it for
  another. A name the module does not know refuses the start and is
  never removed, except `lost+found`, which is left alone.
- **Records are immutable.** A value that changes is a new record.
- **A read returns the bytes appended or an error.** A torn or damaged
  record is `io::ErrorKind::InvalidData`, never other bytes. A record's
  checksum also covers its segment's number, which is not stored in it, so
  that a record left in a reused file by the segment before does not pass
  for one of this segment.
- **A manifest gives each segment's end,** the end of its synced records
  when the snapshot was taken. After a restart, `bind` and compaction go by
  that end, not by the file's length: a reused file is longer.
- **Bounded memory and bounded queues.** Buffers come from a fixed pool;
  `read` past the queue's depth waits until `deadline` and then fails with
  `WouldBlock`. When too many wait already, it fails so at once.
- **Segment compaction aims at `tier-compaction-target`** (default 2x live
  bytes) for the files only the tier links (at the bound it also takes
  those a snapshot links: [Reclaiming at the bound](#reclaiming-at-the-bound)), paced to
  `tier-compaction-cycle-max` per cent of one core and a share of the I/O
  queue, and yields to reads. It is a target, not a bound: files that
  snapshots, full syncs and backups link stay until those let go, and
  `maxdisk` bounds the total.
- **A snapshot is published** in five steps: its records synced, its
  segments linked (during resolution), its files and directory synced, the
  directory renamed into place, the parent directory synced
  ([Captures](#captures)). The directories before it stay, with all their
  links, until the engine says that a later checkpoint is installed.
  Neither a failed checkpoint nor a start that loaded one of them removes
  any.
- **After a crash**, `recover` with the snapshot the dump names, then `bind`
  for each key on disk, returns a store in which every extent the snapshot names reads
  back exactly the record it named: the location is the snapshot's, the
  file is the one that snapshot's own directory links, and that file has
  not been rewritten. A segment linked only in the tier's directory or
  another snapshot's does not count. Footers do not choose: a compaction
  copy, an orphan, a record written after the snapshot or one torn by the
  crash is never selected. A segment or directory that is missing fails the
  load with an error that names it, never an older snapshot, as #1225
  requires too. The rest is free space.

What it needs from the engine: a directory, the configuration values named
above, and calls in the order `append` → `durable` → (install locator),
(drop locator) → `release` (once per record), `pin` at the lookup before
a `read`, `capture` → (cut, freeze) → `resolve` for each id on disk →
`resolved` → `read_captured` → `publish` → (install the dump) →
`installed` for a checkpoint, and after a restart `recover` →
`bind` → `bound` → (AOF replay) → `started`.

## Order of work

Each step is one pull request with its own tests and its own measurement on
Linux NVMe; the hot-path check runs on every one.

| # | Engine | Disk module |
|---|---|---|
| 1 | `ON_DISK` form, `ValueRef::OnDisk`, the re-run in the runner, with a module stub that keeps records in memory. The every-command equivalence test. | Segment files, extent table, checksums, `append`/`read_now`/`release`, model and fault tests. |
| 2 | Parked promotion for single commands on both I/O models; `MULTI`, scripts, blocking commands, replica apply. | Async `read` with the bounded queue and deadlines; `durable` batching. |
| 3 | Demotion from the eviction sampler, `maxmemory`/`maxdisk`, slabs handed to active defrag; reads served from the record. | Segment compaction with stable extent ids; pacing. |
| 4 | Captures in two phases (checkpoint, full sync, backup), snapshot with a manifest, restart, bounded-memory loading, AOF rewrite, `MIGRATE`, slot migration. | `capture`, `resolve`, `resolved`, `publish`, `recover`, crash tests with power-cut injection. |
| 5 | Configuration, `INFO` section, metrics, documentation, the benchmark suite that records every target above. | Tuning against the targets. |

## Open points

- Whether a first read of a string on disk replies from the record by
  default, or promotes: decided by the skewed-read measurement in step 3.
- Encryption of segments at rest: not in 1.4.
- Indexed documents on disk (search, vectors): after 1.4.
- Demotion of single large collections piecewise: after 1.4; whole-key
  demotion comes first.
- Moving ids out of the extent table's top chunks after large deletions
  (a callback that rewrites the entry's id): after 1.4.
- `tier-capture-disk-timeout`, and which capture to cancel first when a
  checkpoint cannot free the space.
- The memory figures above come from stand-ins and are to be measured
  again on an implementation.
