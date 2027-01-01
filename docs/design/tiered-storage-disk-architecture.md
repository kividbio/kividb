# Durable disk storage for tiered values (v1.4)

**Status:** accepted for 1.4, aligned with the engine design in `docs/design/TIERED_STORAGE.md` (#1214, #1255 and #1258, at `fa000f88`). Step 1 (§12) is in `src/tier/`. So are the asynchronous `read` of step 2, with positional reads on threads of the module's own, `durable()` in batches, and the stop after a failed sync with `append`'s retry (§7.3). Free chunks of the extent table are returned in the background (§5), one segment is made ahead of time (§2), and `maxdisk` counts each file at its own length (§10.6). Captures, snapshots and the restart of step 4 are there too (§8.2, §10.3, §10.4), without the rounds of §9.1, and the engine goes by them: its checkpoints name the snapshots that `publish` gives, its full syncs and backups read through captures, and its starts bind what the dump names. It uses the store only in debug builds, for tests: there is no setting for it yet, and a release build opens none. The rest is not implemented: `read` has one queue and one budget for all callers, without the lanes and the buffer pool of §6.3, and a worker-ring adapter is still to be measured against it (§6.2). There is no compaction (§9), so the disk bound keeps no reserve (§10.6). So far, I/O is buffered (§6.1), and a value too long for a segment is refused (§4.1). The files of empty segments are used for the next ones, two of them at the most (§7.2).\
**Author:** Parikalp Bhardwaj\
**Scope:** the disk module (`src/tier/`) and its contract with the KiviDB engine.\
**Companion:** [tiered-storage-disk-specification.md](tiered-storage-disk-specification.md) has the exact formats, state machines, crash cases, ownership and test tables, the benchmark method, and the engine behaviour this design relies on. The two files must agree. This one is enough to review the architecture and the interface.

**Which document wins.** The engine design fixes the module's interface and its guarantees (its section "The disk module"). This design adds the disk-side detail. Where the two disagree, the engine design is right and this document is out of date.

**Decision labels.**
- **Requirement**: a design constraint that the implementation must satisfy (§13.1).
- **Accepted**: accepted by the engine side, in the engine design, in the review that accepted it, or in the engine review of this design (§13.2). The engine design is accepted for 1.4.
- **Proposed**: this design's proposal for something the engine design leaves to the disk side.
- **Pending**: an open decision. The owner is named: the maintainer, the engine side, the disk side, or both sides (§13.4).
- **Gate**: an implementation or validation condition, such as an engine prerequisite, a native measurement or a test that must pass (§13.5).

Nothing here is formally verified. The model reviewed with the engine design (74 tests, 1,000 random sequences) checks the lifetime rules in a reduced, sequential form, so it says nothing about concurrent interleavings; Loom checks are bounded models. What is in `src/tier/` has unit, fault and Loom tests, and the engine's tests of values on disk run on files too. They pass on Linux; none of them cuts the power. Those of captures and of a start copy the directory at every step of a checkpoint, as a process that is killed there leaves it, and the engine's kill a server at each step of a save and start another from its files. The tests of compaction, of records longer than a segment, and with a real loss of power are planned, not written or run.

## 1. Motivation and scope

KiviDB should keep cold values on SSD without replacing the sharded in-memory engine. The disk tier must:
- preserve cold values across restart;
- support a dataset larger than RAM, provided its keys and resident metadata fit;
- support replication through the engine.

Garnet is the v1.4 performance and feature-compatibility target (Requirement). The figures are in the engine design's "Targets". This design does not reimplement Garnet or claim parity with it.

**Prototype results.** These come from standalone Rust prototypes run on macOS, outside KiviDB:
- The native all-hot matrix measured a 2.2% geometric-mean throughput loss (worst 9.8%; target inconclusive).
- The isolation experiment measured 474k hot operations/s without cold traffic, 12k with blocking cold reads and 431k with parked reads, at saturation.
- The generic prototypes ran 400 standard test executions and 40 Loom models at each of bounds 2, 3 and 4, and detected 31/31 injected defects.

The prototypes' 100 B a cold key and 24 B slot are superseded. For the engine design's layout a slot is 8 bytes, and a 16-byte cold key is estimated at 52 to 60 bytes from stand-ins (§5). None of these are integrated KiviDB or native Linux NVMe results, and none establishes crash durability.

**What the prototypes showed, and what replaced it.**
- A wrapping generation, or a volatile reference count, cannot back durable storage. The engine design has neither: the snapshot records exact locations, and ids are runtime names (§5).
- RENAME and COPY cannot use key identity as it stood. The engine design checks each record against the key it was written for, carries that identity in the entry when a key is renamed or moved, and has COPY promote (§3.1).
- The earlier scratch-tier proposal (discard segments on restart, rebuild values from snapshots) is superseded, and so is the generic prototype's key/version record.

### Responsibilities

| Disk module (this design) | Engine (engine design) |
| --- | --- |
| Segment files and records, the extent table, checksums and record identity checks, read admission, I/O backends, capture resolution and links, snapshot directory publication and removal, recovery from a snapshot's manifest, segment compaction, disk accounting by holder | Key index, entry forms (`ON_DISK` and its extended form), TTL, command semantics, parking and re-runs, residency policy, `maxmemory` and `maxdisk` policy |
| Read pins, file lifetime, the reserve, `INFO` figures for the tier | Snapshots, AOF, replication, full sync and backups; which snapshot to load; when a checkpoint is installed; the order of calls |
| Unit, Loom, crash/fault and disk performance tests | Integrated command, persistence, replication and all-hot performance tests |

**Constraints.**
- **Entry layout (Accepted).** The engine's `ON_DISK` form keeps a 4-byte extent id after the key, the record's length in the header (or a u32 after the id for records of 65,535 bytes or more), and, only for a key renamed or moved while on disk, a 10-byte record identity. The module sees an `ExtentId(u32)` and never the entry. Held entries stay immutable.
- **No engine dependencies.** The module does not depend on `EntryRef`, RESP, shard locks, command contexts or the replication protocol.
- **Off by default.** Tiering is disabled by default. Disabling it with keys on disk must fail or require an explicit, safe migration, and never deletes data (Proposed). No production cold entries until both sides meet the release gates.
- **Blind to record kinds.** The module stores an opaque kind byte and payload. Which types 1.4 demotes is the engine design's ("Status"); the module does not change either way.

## 2. Architecture

```text
 Engine entries (ON_DISK form)             Engine captures: checkpoint, full sync, backup
          |  ExtentId; pin at the lookup              |  capture turn, resolve, read through links
          +---------------- disk module --------------+
                              |
        extent table: ExtentId -> (segment index, mark bit, offset), 8 B a slot
                              |
          bounded read queue (tier-io-depth) / completion ownership
           |                  |                     |
    read backends        append + durable()    segment compactor
   (worker ring, positional)  |                     |
           +--------- immutable records ------------+
                              |
   tier directory: identity file, segments    capture directories: hard links (+ manifest)
```

Recovery uses the engine's snapshot, which names each record by its exact location, and the module keeps no durable index of its own (Accepted, §7.1). The extent table lives in memory and is rebuilt from the snapshot at restart (§8).

**Directories (Proposed).**
- The tier has its own directory, separate from the engine's `dir`, and one writer process. It opens only under an exclusive OS lock, not a PID file (Accepted). The configuration name is Pending (engine).
- The module creates its files with mode 0600, since segments hold values. Whoever makes the tier's directory keeps other users out of it (mode 0700, for example): one who can open it sees the names and sizes of the files, and can take the lock, which keeps the tier from opening. The module does not check the directory's mode.
- The tier's **identity file** holds the tier id, the record-hash seed (§3.2) and the segment-number limit (below) (Accepted). The id is a random 16-byte UUID (Proposed).
- **Capture directories** (one per checkpoint, full sync or backup) live inside the tier directory, because hard links cannot cross filesystems. A snapshot's directory also holds its manifest.

**Segments.**
- Each segment's header carries the tier id and its number (Accepted).
- **Segment numbers never repeat, across restarts too (Accepted).** They are monotonic u64. The manifest and the files present do not ensure this alone, since a segment made after the loaded snapshot can be unlinked with nothing left to record its number.
  - The identity file holds an exclusive limit. A number is used only while it is below a limit that is already durable.
  - To pass the limit, the module writes the identity file again with the limit raised by 1,024: written under a temporary name, synced, renamed into place, and its directory synced. Only then does it make the segment. The tier id and the seed are carried over unchanged.
  - A start numbers from the limit it finds. It refuses to load if the manifest or a segment file has a number at or above that limit.
  - If any step of the write fails, the limit in use does not move and no segment is made. Raising the limit fails rather than wrapping (Proposed).
- **Leftovers are unlinked at `bound()`, never reused (Accepted).** A segment or temporary file from before a restart that the loaded snapshot does not name never becomes the file of a new segment (§8.2).
- File names come from numbers, never from user input.
- Records are immutable. The active segment is append-only, and written bytes never change while any slot, pin or link can reach the file. A file is reused for a new segment, under a new number, only while the module holds its only link (Accepted).
- A new or reused file is written under a temporary name and renamed to its segment name only after its header, with its number, is synced. A file with a segment name therefore always carries a matching header (Proposed). The tier directory is synced after the rename, before any record in the file counts as synced (Accepted).
- One segment is made ahead of time, off the `append` that needs it (Accepted, #1277; [details §3.2](tiered-storage-disk-specification.md#32-segments-and-files)).
- Compaction moves a slot to a copy; the id stays, and entries are not touched (§9).

**Locking (Accepted by the engine side).** The engine review accepted the rules and the table below. They are not validated: Loom validation is a gate (§13.5).
- **One order.** The engine's shard lock, then the table's lock, then a chunk's lock, then a slot's lock. An operation takes only the ones it needs, in that order, and the module never calls engine code while holding one.
- **The table's lock is never taken while a chunk's lock is held.** It is needed to add or return a chunk, to clear a chunk's bit in the map of chunks with free ids, and for `bound()`. An `append` that finds its chunk without a free id lets go of the chunk's lock first. Whoever then takes the table's lock takes the chunk's again and checks again. A release or sweep does not take the table's lock: chunks are returned by a thread of the module (§5).
- **One mechanism decides a slot's state: its slot lock.** Every change to a slot's 8 bytes, whether a location written, moved, marked, cleared or threaded onto a free list, happens under that slot's lock. Slots are not changed by compare-and-swap.
- **A chunk's lock guards its free list and the marking decision.** Whatever frees an id or takes one from a free list holds the chunk's lock, then the slot's. The map of chunks with free ids is a bitmap that release and the sweep set atomically under the chunk's lock, and that `append` clears under the table's and the chunk's locks after checking the free list.
- **A chunk can go only when all its ids are free.** An id that an entry names, or that a capture froze, keeps its chunk, so `pin`, `release` and `resolve` always find it. `append`, compaction and the sweep can reach a chunk that is being returned: they take its lock and check that it is still in the table before they touch a slot. A chunk's lock therefore outlives the chunk, and growing the chunk directory or the map never invalidates a lookup in progress.
- **No I/O under a lock.** No disk syscall, queue wait, sync or completion wait happens under a shard, table, chunk or slot lock. Waits under the command gate held alone are limited to what the engine design allows (§3.3).
- `release` does no disk I/O, takes no queue capacity and allocates nothing.

| Operation | Locks, in order | What it does under them |
| --- | --- | --- |
| `append` | (table, only to add a chunk or clear its bit in the map), chunk, slot | Takes a free id and writes the record's location into the slot. The record is written after the locks are let go |
| `bind` | (table, only to add a chunk), chunk, slot | Writes the snapshot's location into the slot. Runs before `bound()`, so no `append` competes |
| `bound()` | table, then each chunk in turn, and each unbound slot in it | Puts every id the snapshot did not name on its chunk's free list, then allows `append` |
| `release` | chunk, slot | Reads the marking state; marks the slot, or clears it and puts the id on the chunk's free list |
| `pin` | (shard, held by the engine), slot | Reads the slot and pins its segment |
| `resolve` | slot | Reads the slot and pins the segment; links the segment after letting go of the lock |
| Compaction's move | chunk, slot | Checks that the chunk is still in the table, compares the whole slot with the exact location copied from, and moves it only if equal |
| The sweep | chunk, then each marked slot in it | Clears marks and puts the ids on the free list; one chunk at a time. A chunk returned meanwhile had no marks, and one added after marking stopped gets none |
| Returning a top chunk | table, chunk, slot | On the `kividb-tier` thread. Only when every id in it and in the chunk below is free, so no slot is named. Its memory is freed once the locks are let go |

`release` and compaction's move meet on the chunk's lock and the slot's: the move sees either the slot as it was, and moves it before the release clears it, or a free or marked slot, and drops its copy. A release and the sweep meet on the chunk's lock (§5).

**Backends.**
- **Where reads complete is Pending.** The engine design's trait completes them on the module's own threads, with io_uring where available. The recorded worker-ring preference (§13.1) points to an adapter on each worker's tokio-uring runtime. Step 2 builds the module-thread form first, since it serves both I/O models, and measures a worker-ring adapter against it before the choice is made (Accepted). The `read` interface is the same for both. §6.2 describes both.
- Tokio-served connections read through a bounded positional-I/O backend under the same admission contract (Proposed). Tokio serves `--io-model tokio`, the automatic fallback, non-Linux builds and TLS.
- `read_now` (for callers that cannot park) always uses the positional backend, never the calling worker's own ring (Proposed).
- Tiering is not silently limited to ring-served clients. The supported backends and platforms are Pending (engine and disk).
- Appends, syncs, capture resolution and publication, and compaction run on bounded non-worker threads (Proposed).

## 3. Engine-facing interface and ownership

The trait in the engine design ("The disk module") is the interface. In summary:

| Call | What the module does |
| --- | --- |
| `append(record) -> ExtentId` | Takes an id before anything is written, then puts the record in the current segment's buffer. The slot holds the record's location from here, so its segment is kept. Refuses when no id can be had (the table cannot grow within `maxmemory`) or, outside a start or a full-sync load, demotion has reached the disk reserve, or for a while after a failed sync (§7.3); the value then stays in memory. Until `started()` ends either, only the filesystem's free space, less the reserve, bounds it (§8.3). After a restart, allowed only after `bound()`; a full-sync load into a running store does not call `bound()` again |
| `durable(ids)` | Completes when the records it names are synced, batched across callers. A demotion waits for it before its entry is installed (§7.2). An error says that some of them are not and never will be: none of them may be installed. It says nothing of other records (§7.3) |
| `record_hash(key) -> u64` | The record hash of a key, with the tier's seed (§3.2) |
| `pin(id, expect) -> Pinned` | Called at the lookup with the shard locked. `expect` is what the entry says of the record: its length, and the key hash and database it was written for. Reads the slot and pins its segment under the slot's lock. The read then needs neither the id nor the entry |
| `read(pinned, deadline)`, `read_now(...)` | Reads one record through the bounded queue and checks it against `expect`, its segment's number and its segment's end (§4, §8.2). `read_now` does the same in place |
| `release(id, len)` | No entry names the record any more. Called once per record. `len` is the payload's length, which the slot does not hold, so that live bytes are counted without a read |
| `capture(kind)`, `resolve`, `resolved`, `read_captured(capture, at, expect, deadline)`, `publish(capture) -> SnapshotId` | The two phases of a capture, and how a checkpoint's ends (§10.3, §10.4). `read_captured` takes `expect` from the frozen entry. `publish` removes no snapshot directory. Any other capture ends when it is dropped, and so does one that failed or was cancelled |
| `installed(snapshot)` | The dump that names this published snapshot is renamed into place and the engine's data directory synced, without an error. Every snapshot directory before it goes (§10.4) |
| `tier_id()`, `published()` | The tier's id, and the snapshots that are there, each with its number and whether it holds records. One that is to go is listed until its directory has lost its name, and one without a manifest counts as one with records. The engine asks at a start, between `recover` and `bound`, whether it knows of each why it is there, and refuses the start if not (§10.2) |
| `recover(place, snapshot)`, `bind(id, location, len)`, `bound()` | Restart from the snapshot being loaded (§8.2) |
| `loading()` | A replica is about to load a full sync into a running store. Until `started()`, `append` is bounded as during a start (§8.3) |
| `started()` | The start is done (the AOF is replayed and no client has been served yet), or the load of a full sync is done, also one that failed. `maxdisk` bounds `append` from here on (§8.3). A new, empty tier gets the same call |
| `stats()` | Live bytes; files on disk, each once, by holder; extent table size; queue depth; read latency; whether a reclamation round waits for a checkpoint (§9.1); whether demotion is stopped (§7.3) |

**Interface rules (Accepted).**
- Ids are runtime names. They never go into the AOF, replication or a portable file. A snapshot stores each key's id together with its location, so that `bind` can rebuild the table under the same ids.
- The engine calls `release` exactly once per record, when no entry names it: deleted, overwritten, expired, flushed, promoted, or never installed. An entry rebuilt, renamed or moved still names its record, and a block let go of by its last holder never calls `release`.
- A record that a `durable` call names is not released before that call answers.
- Calls come in the order `append` -> `durable` -> (install), (drop) -> `release`; `pin` at the lookup before a read; `capture` -> (cut, freeze) -> `resolve` for each id on disk -> `resolved` -> `read_captured`, or for a checkpoint `publish` -> (install the dump) -> `installed`; and after a restart `recover` -> `bind` for every key on disk -> `bound` -> (AOF replay, with appends) -> `started` -> (first client). A replica's full sync is `loading` -> (the load, with appends) -> `started`, on success and on failure.
- The engine calls `installed` only when every step of the checkpoint succeeded: the publication (§10.4), the dump's rename and the data directory's sync. After an error in any of them it does not call it for that snapshot, also when a later sync succeeds.
- **Ids at a load.** The snapshot lists its keys on disk before any value, so a load binds every id before its first `append`, and a demotion during the load cannot take an id that is still to be bound. `bound()` frees the ids that were not bound, unlinks what the crash left behind (§8.2) and allows appends. No id range is set aside, and the table spans what it did before the restart.

### 3.1 Record ownership (Accepted)

**One owner per record.** A record is named by at most one entry. No record is shared, so the module keeps no hold counts, leases or reference counts, and there is nothing to overflow.

**Commands that rename a value** keep the record and its check, without disk I/O:
- `RENAME`, `RENAMENX` and `MOVE` of a key on disk hand its extent id to the destination's entry. The record is not released. The destination takes the extended form, with the record's own key hash and database identity, unless those are the destination's own (`RENAME` back to the record's key). An entry that already has them passes them on unchanged.
- `MOVE` moves an extended block as it is, and rebuilds a plain one in the extended form, so the first `MOVE` of a key on disk allocates one entry block. `RENAME` builds the destination's entry, as it does for a key in memory.
- None of these reads or writes the disk, or takes an extent id or a pool buffer, so a full disk, `-TIERBUSY` and a lack of ids cannot fail them. They run with memory full, with the one entry block each allocates.
- Inside `MULTI`, these three commands only move the entry, which a key-spec flag says, so their source stays on disk. It is promoted before the transaction only if a later command of the same transaction names the destination; names are compared without regard to the database, which can only promote more. A value on disk that a transaction still meets, through `SORT ... BY` for one, is read in place, bounded and counted, as for an undeclared key of a script (§3.3).
- `EXPIRE`, `PERSIST` and the other changes to a time to live rebuild the entry with its record identity.
- `SWAPDB` moves each database's identity with its keys, so no record changes database and no entry changes.

**`COPY` promotes.** It reads its source before it looks at the destination, so a source on disk is promoted and the command runs again, like any command that wants a value. The copy is a value of its own, admitted as any write is, and is demoted later, if at all, into a record of its own. With memory full, `COPY` is refused before it runs. A failed read answers `-IOERR` and changes nothing.

**Replicas and AOF replay** run these commands the same way: entry changes for `RENAME`, `RENAMENX` and `MOVE`, a promotion in place for `COPY`.

**I/O operations.** A read owns its segment pin until it is terminal (§6.4). A `ReadResult` keeps its memory charge until it is sent, dropped, or moved into separately charged engine ownership.

### 3.2 Identity and revalidation

| Identity | Meaning | Owner |
| --- | --- | --- |
| Held entry | The exact entry captured, plus a hold. Changes on every rebuild, including a TTL-only change | Engine |
| Extent id | A u32 runtime name for one record's current location. Stable across compaction, `RENAME`, `MOVE` and TTL changes. Reused once nothing can still resolve it (§5) | Disk module |
| Record identity | The record hash of the key the record was written for, and that database's identity. In the record's header, and in an extended entry | Engine supplies, module checks |
| Location | Segment number and offset. What a snapshot uses to name a record | Disk module |
| Logical key state | Existence, type, TTL, expiry and each command's preconditions | Engine |

**The record hash (Accepted).** XXH3-64 of the key's bytes, as the client sent them and nothing else, with a 64-bit seed. The seed is drawn from the operating system when the tier directory is made and stored with the tier id in the identity file, which is written, synced and renamed into place, and its directory synced, before the first segment exists. The seed and the tier id never change, also when the file is written again to raise the segment-number limit (§2), and every manifest carries both. A start that finds segments but no identity file refuses to load rather than draw a new seed. The shard map's per-process hash never goes into a record. The module offers `record_hash(key)`, so the engine and the module share one implementation.

**The check (Accepted).** Every read compares the record's key hash and database identity with what the entry expects: the record identity of an extended entry, otherwise the hash of the entry's own key and its database's identity. A match is a check, not proof, since two keys can share a hash. What names a key's record is its location.

**Revalidation is the engine's.** For strings the demoter swaps only if the key still maps to the same entry and nothing else holds it; for collections a write generation, which comes with collection demotion. The module adds no per-key version (Accepted).

### 3.3 Cold reads, demotion and execution contexts

**Cold read.** The engine:
1. finds an `ON_DISK` entry and calls `pin` under the shard lock, then unlocks;
2. parks the command and submits `read(pinned, deadline)`;
3. on completion, runs the command again with the key promoted, or, for the first read of a string, may reply from the record and leave it on disk.

**Demotion.** The engine serializes the value and calls `append` with nothing held. Once the record is synced (§7.2), it swaps the entry for its `ON_DISK` form under the ordering the engine design gives, if the value has not changed meanwhile. Otherwise, or if the sync failed (§7.3), it releases the record, which was never installed. The value stays in memory until the swap. Holding a string from its append until then keeps slab compaction from moving it and keeps a replaced entry allocated, so the hold time is measured and concurrent demotions are bounded.

**Parking (Accepted).** The engine parks a command that meets a value on disk and runs it again once its keys are resident, on both I/O models. It does not hold the gate across the read. What the disk interface provides for it:
1. `read` never blocks its caller, and completes through a waker, on the module's threads or on the worker's ring (Pending, §6.2);
2. bounded pending work: past `tier-io-depth` a read waits for room until its deadline, then fails with `WouldBlock`, or at once when too many wait already (§6.3). The engine answers both as `-TIERBUSY`;
3. with a worker-ring adapter, worker-local tickets, created and completed on the owning worker, and not `Send`;
4. no shard lock or slot lock held while waiting;
5. per-connection reply order kept by the engine (the module does not order completions across reads).

**Execution contexts (Accepted).**

| Context | What happens to a key on disk |
| --- | --- |
| A command of its own | Parked, the key promoted, the command run again |
| `MULTI`/`EXEC`, scripts with declared keys, functions | Keys promoted first, with the connection parked, and pinned in memory until the end. `RENAME`, `RENAMENX` and `MOVE` leave their source on disk unless a later command names the destination; a value still met on disk is read in place, as below, and counted (§3.1) |
| A script that reaches an undeclared key | `read_now` in place, under the gate it holds alone, admitted within `tier-read-timeout` (§6.3) and counted (`tier_reads_in_script`). `tier-undeclared-key-reads no` makes the script fail instead |
| Blocking commands | The key is promoted, then the command blocks or is served |
| Replica apply and AOF replay | One applier, which promotes in place with `read_now`. A write that replaces a value does not read |

Promotions of one key by several commands share one read (engine).

**Disk-side constraints (Proposed).**
- No disk wait under a shard lock or a slot lock, ever.
- `read_now` runs only where the engine design uses it, never on a ring worker's own ring, and with no shard lock held.
- A read that its deadline or a refusal ends was never admitted: it has no buffer, and its pin is released before it is answered. An admitted read keeps its pin and buffer until it is terminal (§6.4).

**Errors.** A read returns the bytes appended or an error.
- `InvalidData`: a torn or damaged record, a bad checksum, or a record identity that does not match. The engine answers `-IOERR`; a key that exists is never reported as absent.
- `WouldBlock`: not admitted before the deadline, or refused at once because too many reads wait already (`-TIERBUSY`).
- `append` refuses with `OutOfMemory` (no id can be had), `StorageFull` (the reserve or the device), `WouldBlock` (for a while after a failed sync, §7.3) or `InvalidInput` (a payload longer than the module keeps in one record: until step 3 one that does not fit in a segment, then one past the limit of §4.1).
- `Io`, with a diagnostic cause; `UnsupportedFormat`; `ShuttingDown`.
- Corruption is not retryable. A failed append leaves the value in memory. The engine chooses the replies and the policy.

## 4. Segment and record format (Proposed v2)

**Encoding.** Explicit little-endian encoding, not Rust struct layout, with validated magic, versions and reserved fields. An unknown incompatible version fails startup; there is no permissive fallback.

**Segment header.** Each segment begins with an aligned header of at least 64 bytes, carrying the segment number, the tier id, the append alignment and a CRC32C.

**Records.**
- A record carries magic, version, kind, flags, the database identity, the record hash of its key, the extent id it was appended under, the payload length, the payload and a CRC32C: 32 bytes plus the payload, so a 1 KiB value takes 1,056 bytes before batch padding.
- **The CRC also covers the segment's number** (Accepted), which is not stored in the record, so it costs no bytes. The CRC input is the segment number as a little-endian u64, then the record from its magic to the end of its payload (Proposed: the encoding). A record left in a reused file by the segment before therefore fails the check, even with the same key, database, length and offset, because no file gets a segment number it had before (§2).
- Reads, strict recovery and compaction verify the CRC with the number of the segment they expect. Compaction computes a new CRC for the copy, with the number of the segment it writes to.
- The extent id in the header only helps compaction find the slot to compare (§9). Recovery never uses it: ids are reused, and footers do not choose.
- It carries no key, TTL or physical address.
- Every field, the exact length (from the entry) and the CRC are checked before bytes are returned, and so is the record identity (§3.2).
- CRC32C detects accidental corruption, not tampering. A stale record can still pass by chance, with the probability of a 32-bit collision.

**Batches.** Records are packed into aligned, zero-padded append batches, never into an already written block. No durable metadata lists records: the snapshot names the ones that matter. Its manifest gives each segment's logical end, and bytes past that end are never read as records (§8.2). Recovery never infers liveness by scanning.

Exact layouts, validation and batch rules are in [details §2](tiered-storage-disk-specification.md#2-files-segment-format-and-direct-io). The lengths are proposals, not compatibility promises.

### 4.1 Records longer than a segment (step 3)

**Requirement (#1254).** In v1.4, values that do not fit in a segment of the normal size have to go to disk too. The longest string is 512 MB. Step 3 brings this (§12). Until then `append` refuses such a payload with `InvalidInput`, and the value stays in memory.

**How (Accepted, #1254).**
- The record gets a segment of its own, as long as the header region, the record and its padding need. It is the only record there, right after the header region.
- The formats stay as they are: the segment header, the record and its checksum, the location, links, manifests and the synced end. Neither the header nor a location says how long a segment is. The interface does not change either.
- The file is not kept for reuse, and compaction never copies the record. Once the record is released, the tier unlinks the file under the same conditions as any other: no slot points into it and no pin is held. A snapshot, full sync or backup that links it keeps it until it lets go (§10.6).
- The whole segment counts against `maxdisk` before any of it is written. Without room for all of it, `append` refuses with `StorageFull`; a shorter record may still fit. The reserve stays a segment of the normal size and a manifest, since compaction never writes such a segment.
- It is written and synced outside the rounds of §7.2, so that batches of small records do not wait for it. `durable()` promises the same for its record, and a failed sync of it is one like any other (§7.3).
- A payload has at most `u32::MAX` bytes in the interface. Offsets are u32 too, so the header region, the record's 32 bytes and the padding come off that: with 4 KiB for the region and the alignment, 4,294,959,072 bytes are left. `InvalidInput` stays for anything longer.

**After a restart (Proposed).** Nothing on disk marks such a segment, and nothing has to. Its record is either live, and then there are no dead bytes to reclaim, or released, and then the whole file goes.

**Left to step 3 (§13.4).** How the record is written without a second copy of it in memory, how many are written and read at once, and which buffers and deadline their reads get.

## 5. Extent ids and the extent table (Accepted)

**Slots.** A slot is 8 bytes: a 31-bit index into the module's table of segments (which holds each segment's 64-bit number), a mark bit, and a 32-bit offset. Lengths stay in the entry; pins are counted on the segment.

**The table.**
- It is allocated in chunks of 65,536 ids. An append takes the lowest chunk with a free id, or a new chunk. The id is taken before anything is written, so appends in flight cannot overshoot.
- Chunks are returned from the top only, and only while all their ids are free. A chunk below one with an id in use stays, free or not, so a single id high up keeps every chunk below it. The table spans up to the most ids that were in use at once (named by entries, in flight, or marked), rounded up to a chunk, however few are in use now.
- Of the free chunks at the top, the lowest stays. Once the others are returned, and with no append or release meanwhile, at most one free chunk is left at the top. An implementation choice, not part of the accepted design: the chunk that stays serves the next appends, so that appends and releases at a chunk's edge do not allocate and free one each time. It keeps its ids and its free list, and counts like the others. A store that has not been used has no chunk; one that was used and is empty keeps one, 512 KiB.
- The `kividb-tier` thread, which also removes the files of empty segments, returns them. A release holds a shard's lock, and returning chunks takes longer the more there are. A release or sweep that leaves a chunk all free looks at the chunks next to it, one lock at a time, and wakes the thread if the two top chunks are now all free. An `append` that fails and gives its id back does the same.
- Chunks therefore go a little after the release, and count until they do. The thread returns them before it makes a segment or removes files, but a wake that finds it at either waits for that to end: a filesystem that stalls keeps free chunks in memory as it keeps empty segments on disk. Appends use them meanwhile. When the engine frees memory for `maxmemory`, what a release gives back this way does not show at once. A store that is dropped joins the thread and frees the whole table, the chunk that stays included.
- It has no cap of its own. All its allocations (a chunk, the chunk directory, the map of chunks with free ids) happen in `append`, which can refuse; they count against `maxmemory`, and `INFO` shows the table's size. Deletion, expiry and every other release never allocate.
- At a load, `bind` also allocates the chunks the snapshot's ids need. A load whose table does not fit in `maxmemory` fails, like one whose keys do not fit (Accepted).
- Ids left in top chunks after large deletions stay there in 1.4. Moving them (a callback that rewrites the entry's id) is after 1.4.

**When an id is reused (Accepted).** Snapshots record locations, so no checkpoint depends on an id, and captures stream from locations; apart from a lookup, only a capture's resolution resolves ids.
- An id released while no capture holds the turn is free at once.
- One released while a capture holds the turn (from before its freeze until its resolution ends) sets its slot's mark bit and keeps its location until that resolution ends. The sweep that follows frees the marked slots chunk by chunk, and the next capture takes the turn only after it.
- An id taken by a demotion that never installed follows the same rule.
- Free ids sit on per-chunk lists threaded through their own slots, so a release allocates nothing.

**From marking to the sweep (implemented).** The engine design fixes when marking runs (from the turn until `resolved`), that the sweep frees marked slots chunk by chunk under each chunk's lock, and that the next capture waits for the sweep. It does not say how a release that runs at the same time as `resolved` is ordered against the sweep, and the reviewed model, which runs each step alone, does not show it either. The contract:
1. **Marking starts with the turn.** `capture` sets the marking state as it takes the turn, before the engine takes the cut.
2. **A release decides under its chunk's lock.** It takes the chunk's lock, reads the marking state, then takes the slot's lock and marks or frees the slot, without letting go of the chunk's lock in between.
3. **The sweep starts after marking stops.** `resolved` clears the marking state, and only then takes the first chunk's lock. Each chunk is swept under its own lock, which is let go of after the slots behind each slot lock, so that a release waits for a look at 256 slots at most. Each chunk counts its marked slots, and one without any is passed over.
4. **The turn passes after the last chunk.** The next `capture` waits until the sweep has covered every chunk.

Under this contract a release holds its chunk's lock either before the sweep does, so its mark is swept, or after, when it sees marking cleared and frees the id at once. No mark is left behind a finished sweep, and a capture cancelled while resolving goes through the same steps. Loom runs releases against the sweep and against `resolve`, and a capture that waits against the sweep of the one before (`src/tier/extent.rs`, `src/tier/disk.rs`).

A marked slot keeps its segment: the record counts out of the live bytes at its release, and the segment stays until the sweep has freed the slot.

**Location pins.** `pin` reads the slot and pins its segment under the slot's lock, with the shard locked. Moving a slot takes the same lock, and a segment is reclaimed only once no slot points into it and its pin count is zero, so a read that saw the old location has pinned it first. Owning the entry does not protect an old location.

**What went away.** Generations, durable retirement records, runtime and root reference counts, a durable allocator state and a metadata cap. The model reviewed with the engine design runs these rules step by step, including stale compaction copies after reuse and captures that overlap. It does not test how concurrent steps interleave; that is Loom's job (§11).

**Memory (estimates).** A slot is 8 bytes. For a 16-byte key without a time to live and a short record, the engine design estimates 52 to 60 bytes a cold key. The figure combines stand-ins measured on `b21d8866` from 1M to 60M keys: inline strings whose entries have the cold form's size, and the extent table measured on its own (8.06 bytes a key). The `ON_DISK` form is in the tree since, and is not measured yet, so this is no measurement of KiviDB with the tier. The extended form's extra 10 bytes on average is computed from slab classes. The table can stay at its peak after large deletions. Measuring an implementation is a gate of step 1 (§13.5).

States and transitions are in [details §3](tiered-storage-disk-specification.md#3-lifecycles).

## 6. I/O, admission and cancellation

### 6.1 Direct I/O (Proposed)

**Alignment.** Direct I/O uses per-file alignment from `statx` and `STATX_DIOALIGN` (no assumed 4096), checked arithmetic, and explicitly aligned buffers (ordinary `Vec<u8>` alignment is not enough).

**Reads.** A read rounds the record range out to alignment and returns only validated payload bytes. Appends write whole aligned batches, so rounded reads stay inside written bytes.

**Buffered mode,** if offered, is explicit and benchmarked separately. Overlapping buffered and direct data I/O needs an explicit coherence protocol. macOS `F_NOCACHE` is not `O_DIRECT`.

Full rules: [details §2](tiered-storage-disk-specification.md#2-files-segment-format-and-direct-io).

### 6.2 Backends

**Where reads complete (Pending).** Step 2 builds the first form and measures the second against it before the choice is made (Accepted). Two forms are on the table:
- **Module threads** (the engine design's trait). The module's own threads run the reads, with io_uring where available, and a waker hands each completion to the parked command, across threads.
- **A worker-ring adapter** (the recorded worker-ring preference, §13.1). The adapter runs on each worker's single-threaded tokio-uring 0.5 runtime, without raw completion-queue access, and its tickets stay on that worker.

Either way the ownership rules of §6.4 hold. An adapter also meets tokio-uring 0.5's constraints ([details §1](tiered-storage-disk-specification.md#1-engine-behaviour-this-design-relies-on)):
- an individual in-flight operation cannot be cancelled;
- a dropped operation's buffer and file handle stay with the runtime until the kernel completes;
- operations are not `Send`;
- `File::read_at` accepts a custom aligned buffer, and `O_DIRECT` can be set as an open flag.

So an adapter keeps everything an operation needs inside what tokio-uring retains (§6.4), cancels only by abandoning, and never needs a `Send` ticket. With module threads, the module's own operation record holds those resources until the completion arrives.

**Positional backend (Proposed).** A bounded thread pool using `pread`/`preadv2` serves Tokio and TLS connections, `read_now`, capture streaming and maintenance reads. It has the same budget, lanes, deadlines, ownership and abandon-only cancellation as ring reads. It is also the portable test backend.

Neither backend's tests prove Linux direct-I/O performance.

### 6.3 Admission, lanes and memory

**Admission.**
- Reads go through a bounded queue, `tier-io-depth` (Accepted). Past its depth a read waits for room, without blocking its caller, until its deadline, and then fails with `WouldBlock`. A waiting read holds only its pin.
- The module bounds the reads that wait (Accepted). Connection limits and pipeline depth do not: one command can start a read for each key it names. At most 16,384 wait, a constant to be tuned once there are measurements on NVMe. One more is refused: it fails with `WouldBlock` at once, whatever its deadline, and its pin is released before the call returns. `stats()` counts these refusals, and not the reads whose deadline passed, so that `INFO` can show that the limit was too low.
- The engine is to bound what one caller starts (agreed, engine side, not part of the module): at most 256 reads at a time for a command, 32 for a snapshot and 64 for the sweep of expired fields. The last two try again after `WouldBlock`.
- Before submission, admission reserves an operation slot, the real aligned buffer capacity, a queue or completion entry and lane resources. Buffers come from a fixed pool, and admission charges allocation capacity, not logical length.
- Oversized requests fail at once. A record with a segment of its own is not refused for its length alone (§4.1). No one waits for more resources while holding partial reservations that block progress.
- A deadline is absolute, and for admission only: once a read is admitted, nothing bounds how long the disk takes over it. The module does not try a read again or renew its deadline. No read coalescing in the module at first: the engine shares one read among promotions of the same key.
- A string reply served from a record counts against the client's output buffer limit before its read is admitted (engine).

**Lanes.**
- **foreground:** client cold reads;
- **maintenance:** demotion appends;
- **background:** capture resolution and linking, checkpoint and streaming full-sync and backup reads, compaction, and recovery.

Foreground capacity is reserved, and the other lanes keep enough progress to avoid deadlock. Exact limits, scheduling weights and queue depth are set from native measurements (Gate).

**Memory accounting (Accepted).** Everything the module allocates goes through the counting allocator, so it is in `used_memory` and counts against `maxmemory`; the module never adds it again. `INFO` shows the extent table's size and the module's own lines (pool buffers, in-flight and abandoned buffers, recovery scratch). The extent table has no cap of its own; it grows only in `append`, which can refuse. A charge moved to the engine leaves the module's figures at that moment.

### 6.4 Ownership and cancellation guarantees

An operation owns its aligned buffer and charge, admission permit, segment pin, file handle, completion delivery and returned value. It is **terminal** once it can no longer touch memory or files: either it was dequeued before submission, or the backend has its completion.

**Guarantees.**
- **Resources stay until terminal.** The buffer, charge, permit, pin and file handle stay with the operation until it is terminal. Dropping a ticket never releases a submitted operation's resources. An unsubmitted operation releases them when it is dequeued.
- **Delivery has one owner,** the ticket, and each result is delivered or discarded exactly once. The payload and its charge move into the `ReadResult`. The permit, which covers the read's bytes, and the pin are released before the result is delivered: another read can be admitted before anyone looks at this one's result.
- **The resources travel with the operation.** With a worker-ring adapter, the permit and pin travel inside the buffer object handed to tokio-uring, so an abandoned operation keeps them until tokio-uring drops the buffer after completion. With module threads, the module's operation record keeps them until the completion arrives. Abandoned buffers stay charged and reported. Guards release on whatever thread drops them, thread-safely and without blocking.
- **Abandon-only cancellation.** A submitted operation can only be abandoned. A stalled device keeps abandoned operations and their resources until the kernel completes them; the budget bounds how many, and stats show them. A deadline bounds how long a read waits to be admitted, not how long an admitted one takes or its resources stay held.
- **Appends.** A demotion that gives up never installs, and releases its id under the never-installed rule (§5). A failed write's range is never reused; its segment is sealed and reclaimed like any other once nothing names it.
- **No synchronous I/O on a ring worker.**

Per-resource and per-state tables: [details §5](tiered-storage-disk-specification.md#5-operation-ownership-and-cancellation).

### 6.5 Shutdown

**Explicit module shutdown** (tests, tools, a future engine hook) refuses new work, waits for outstanding operations, and closes handles. If it cannot finish, it reports failure and leaves the rest to crash recovery, never freeing kernel-owned buffers early.

**Engine exit.** The engine exits the process after its final save without draining workers; for the module that is a crash, which §7 makes safe. A clean exit needs only the final checkpoint's publication (§10.4) before the engine installs that checkpoint.

## 7. Durability and crash consistency

### 7.1 What recovery relies on

- **Recovery uses the snapshot's exact locations (Accepted).** The engine's snapshot names each key's record by its location, and recovery binds exactly that location, in a file that snapshot's own directory links (§8.2). Footers never choose.
- **A snapshot names only synced records (Accepted).** A checkpoint's directory is not published until every record it names is synced, with the tier directory's entries for their segments (§10.4, step 1).
- **Restart depends on nothing newer than its snapshot.** This follows from the two rules above. A restart loads the last snapshot whose installation is durable and replays the AOF written after it. A value demoted after that snapshot was either in it (in full, or as a record it names) or written since, and then the AOF has the command. With the AOF off, a restart returns the last save, and writes since then are lost, as today. So no restart depends on a record appended, before the crash, after the snapshot it loaded. Records nothing names after a restart are free space.
- **No durable index of the module's own (Accepted).** The engine's checkpoint is the only durable map from keys to records. This is proposal B of #1225, and it stands with the commit method of §7.2.
- **Records are immutable,** and a read returns the bytes appended or an error (Accepted).
- **Segment numbers never repeat, across restarts too,** and a file is reused only while the module holds its only link (Accepted, §2).

**Limits.**
- An unacknowledged demotion may still have written its record; recovery may keep an orphan, but never invents a key.
- Media loss, filesystem corruption and devices that lie about flushes are out of scope.
- Detectable corruption is reported, never silently repaired, and no finite checksum catches everything.
- `O_DIRECT` is not a durability barrier: a record is durable only after a sync.

### 7.2 The commit method: pipelined group sync (Accepted)

The maintainer chose pipelined group sync, into reused segments (#1255).

**The rule.** A key gives up its value only after its record is synced. The demoter appends, waits for `durable()`, and only then installs the entry, if the value has not changed meanwhile (§3.3). A key on disk therefore never depends on bytes that are not synced.

**What `durable()` promises (#1258).**
- It completes when the records it names are synced. One sync serves every caller waiting at that moment whose records it covers. There is no setting for how durable a record has to be.
- A sync counts for a record only if it began after the record's write had returned, and covers the segment the record is in. If the records of a call are in several segments, every one of those segments has to be synced first.
- It promises nothing about any other record.

**A segment's synced end.** The module keeps one for each segment. A sync moves it to the end of what was written, without a gap, when the sync began. Each record is written whole in one batch, so that end is never inside a record: a record that starts before it is synced, and one at or past it is not. No entry names a record past it.

**The records of a call.** The module looks up each id once, and holds the segment from there on. It does not go by the id again, so the caller must not release a record before the call answers (§3).

**How the syncs run.**
- The module writes the next batch while a sync of the one before it runs.
- One sync owner runs the syncs in rounds (Proposed, as in the measured benchmark). A round completes only the waiting calls whose records are now all synced. A call that waits for a batch whose write had not returned when the round began waits for a later round. A record that waits in a batch still open is written by the round, so a call does not depend on a further append.
- A record with a segment of its own is written and synced outside the rounds (Accepted, §4.1).
- Records written and not yet synced are bounded by what waits for them: concurrent demotions (§3.3) and compaction's batches (§9). There is no separate flush bound.

**Reused segments.** Segments go into files that were written once and are reused (§2). In a new or growing file a sync also writes the file's metadata, which makes it slower. Space set aside with `fallocate` changes little: the first write to it is metadata too.
- **Which files (implemented).** The file of an empty segment is kept when nobody else has it open, no snapshot or capture has a link to it or its room, and no write or sync of it has failed. Any other is unlinked, and so is one that a start found.
- **How many.** Two at the most (Proposed; the number is to be set from native measurements, §13.4). They count against `maxdisk` at a segment each, like any other segment file (§10.6), and take no room from others there: the next segment is made in one of them before room for a new file is looked for.
- **The first use writes a file out.** A new file grows as its first segment is written, at the cost above, and is as long as that from then on. Zeros written before the first use would make that as fast as a later one, and would write every new file twice: 1,056 bytes more for each 1 KiB value of a dataset that only grows. So nothing is written ahead (Proposed).
- **The steps** are in [details §3.2](tiered-storage-disk-specification.md#32-segments-and-files), and figures in [details §11](tiered-storage-disk-specification.md#11-commit-method).

**Measurements.** Those behind the choice, and their limits, are in [details §11](tiered-storage-disk-specification.md#11-commit-method). A drive with a volatile write cache is not measured yet. A sync there usually needs the drive to write its cache out, so demotion may be slower. The cost depends on the device, the filesystem and how the data is made durable. What a key on disk depends on is the same. A run on such a drive is for tuning, and nothing waits for it.

### 7.3 A failed sync

**What happens (Accepted).**
- A `durable()` call fails if one of its records is past the synced end of the segment whose sync failed, whenever it is made. The demotions that wait for it fail: their records are released as never installed (§5), and the keys stay in memory. A call that names no such record is not affected, so a record that was released holds nobody up.
- Demotion and compaction stop. `append` refuses with `WouldBlock` until a delay has passed, then takes a record into a new segment, whose first sync is the retry. Success ends the stop, and failure doubles the delay. The engine gets no other signal; `stats()` says that demotion is stopped (`demotion_stopped`), for `INFO`.
- There is one retry at a time, whether it comes from `append` or from compaction (#1277). Until it has ended, every other `append` gets `WouldBlock`, also once the delay has passed.
- Only a sync that began after the latest failure, and that covers bytes written after it, ends the stop (#1277). One that had nothing to write succeeds without telling anything of the device. The retry ends the stop and nothing else: the records that the failed sync left stay failed.
- No checkpoint, and no key already on disk, depends on the failed sync: every record an entry names was synced before the entry was installed, or before its slot was moved (§9). A checkpoint waits for no sync of an append (§10.4).
- Compaction may empty the failed segment like any other, reading up to its synced end. Nothing past that end is ever named (§9).

**Disk-side rules (Proposed).**
- A failed sync is never treated as a success. A later sync that succeeds proves nothing about the earlier data: Linux reports a failed writeback once. So a record that was not synced before the failure is never reported as synced. A later demotion appends the value again, as a new record.
- The module seals the segment and appends nothing more to it. Records in it that an earlier sync covered stay readable.
- A failed write does the same to its segment: nothing past the segment's synced end is synced afterwards. It does not begin the stop.

**The retry of `append` (Proposed, within the rules above).** The states and what moves between them are in [details §11](tiered-storage-disk-specification.md#11-commit-method).
- One record is the retry. The module syncs it without being asked: whoever appended it may release it, or never call `durable()`, and the stop must not depend on that.
- A sync elsewhere that succeeds meanwhile, in a segment that was in use before the failure, answers its `durable()` calls and does not end the stop. Nor do the syncs that make a segment (§2), and one of those that fails does not begin it: it leaves no record unsynced.
- A retry that cannot be written, or whose segment cannot be made, has failed as one whose sync fails.
- The delay is 100 ms at first and 60 s at the most.

**A retry at the disk bound (Accepted, #1277).**
- `append`'s retry takes the segment made ahead of time if there is one. Otherwise it needs room for a file, as any `append` that makes a segment. When `maxdisk` has none it answers `StorageFull`, and the stop lasts until room comes. Nothing was tried then, so the delay does not grow. A device that is full gives the same error, but there the file was tried: the retry has failed, and the delay doubles (Proposed).
- From step 3's compaction on, compaction may make the retry too, once the delay has passed. It may use the reserve's segment for it, never the manifest's part. That is safe because no slot moves before the sync. The sync of a healthy destination that is already open may count as the retry, under the same rules. This is not implemented.
- What a failed retry of compaction leaves depends on its destination (Proposed, not implemented). In both cases the copies that were not synced are dropped, and their slots still name the victim.
  - A new one has no slot pointing into it. Its file goes, and the reserve is whole again.
  - One that was open before may hold records that earlier syncs covered and whose slots have moved there. They stay readable, so it is a failed segment like any other: its file stays, and keeps the room it took, until no slot points into it. Where that is the reserve's, compaction has no room for another retry, and the stop lasts until room comes some other way.
- A segment of one long record is never the retry, and while demotion is stopped it is refused with `WouldBlock`. A failed sync of one begins the stop like any other. This is not implemented either.

## 8. Recovery

### 8.1 Two kinds of recovery

**Disk-side recovery (this module).** `recover` and `bind` rebuild the extent table from the snapshot being loaded. They never read payloads.

**Logical recovery (engine).** The engine loads the snapshot and replays the AOF. Every loader demotes as it goes once memory reaches the limit, so a dataset larger than memory loads in bounded memory (engine design). Streaming snapshot load and memory-bounded AOF replay are engine prerequisites (Gate, §13.5).

### 8.2 Disk-side recovery

**Steps.** Steps 2 to 6 follow the engine design.
1. Take the directory lock (Accepted) and read the identity file (tier id, seed and segment-number limit). Segments without an identity file refuse the start (Accepted).
2. `recover(place, snapshot)` with the snapshot that the engine's dump names, by the tier's id and the snapshot's number, and the manifest in its directory. Every segment the manifest lists must be linked in that snapshot's own directory, with the tier id and its number in its header. A link anywhere else does not count. A missing segment or directory fails the load with an error that names it, never an older snapshot. A number at or above the limit, in the manifest or on a segment file, refuses the load (Accepted, §2), before anything is unlinked. A segment whose name in the tier directory is gone, or is another file, is linked there again from the snapshot's directory, so that the next capture can link it.
3. `bind(id, location, len)` for each key on disk, as the engine loads it: the segment must be in the manifest and the location before the end the manifest gives it. Nothing is read. The snapshot lists its keys on disk before any value, so every id is bound before the first `append`.
4. `bound()`, before the AOF is replayed (Accepted): the ids that were not bound become free. Every segment and temporary file in the tier directory that the loaded snapshot does not name is unlinked, never reused, whatever its header says, so that the replay has the space. `append` is allowed from here on, so no segment of this run can be among them. The unlinking holds none of the module's locks (§2).
5. New segments are numbered from the limit read in step 1 (§2).
6. `started()`, once the AOF is replayed and before the first client is served (Accepted): `maxdisk` bounds demotion from here on (§8.3). A new, empty tier gets the same call.

**What `bound()` leaves alone.** It keeps every file the loaded snapshot names, and does not touch links in other directories, so another snapshot that may still be needed keeps its files through its own directory. No restart needs what it unlinks: a start that fails later loads the same snapshot again (Accepted). The directories of full syncs and backups are removed at start, and so is a capture directory that was never renamed into place. Every other snapshot directory stays, with its manifest and all its links, whichever one the start loaded: loading one of two candidates does not settle which one the next start finds (§10.4).

**An unlink that fails at `bound()` (Accepted)** does not fail the start. The module logs it and tries again with a growing delay, and at the next start. A file that is already gone counts as removed. Until the file is gone it counts against `maxdisk` and shows in `INFO`. Its number and name are never used again, so nothing can read it for another.

Footers never choose: a compaction copy, an orphan, a record written after the snapshot or one torn by the crash is never selected. Every read still verifies the checksum and record identity; a normal load reads no record, so a damaged one is found only when something reads it. An optional strict mode reads every named record at start, and fails the load on a damaged one (Proposed).

**Segment ends (Accepted).** The manifest gives each segment's end: the end of its synced records when the snapshot was taken, which covers every record the snapshot names in it. This captured end differs from a segment's live append position: records appended after the capture lie past it, in the same file, since a snapshot's link and the tier's name are the same file. A reused file can also be longer than its end. After a restart, `bind`, reads and compaction go by the manifest's end, not by the file's length, and bytes past it are never taken for records. A read, which knows the record's length from `expect`, refuses a record that would cross the end (Proposed). The segment table keeps each segment's end: the manifest's for segments from before the restart, the written end for segments of this run (Proposed).

**Memory.** The extent table (8 bytes a bound id, in chunks), the segment table and bounded scratch, all counted against `maxmemory`. Values may exceed RAM; the keys and the extent table must fit.

**Files the store does not know (Accepted).** Files outside the tier's naming are unknown: opening refuses them and never deletes them. The one exception is `lost+found` at the tier directory's root, which ext4 creates when the tier directory is the root of its own filesystem: it is allowed, and the store neither reads, enters nor removes it (Accepted). Discovery and cleanup never race another process.

**Failure.** A failed recovery keeps every file the snapshot and the AOF need, and a partly recovered dataset is never served. The engine picks the readiness policy.

Step detail: [details §6](tiered-storage-disk-specification.md#6-crash-cases-and-recovery-detail).

### 8.3 What the module provides for streaming engine operations

For loading, full sync, backup and export:
- **Captures.** Resolution to locations and links, then reads through the capture's own links, with no ids (§10.3).
- **Bounded reads.** `read` on the background lane, or `read_now` where nothing can park, with a caller-chosen window.
- **Appends during load,** so loaders can demote.
- **The reserve.** Demotion stops short of `maxdisk` by a segment and a manifest, so that compaction and the next checkpoint's publication still have room (Accepted).
- **A start near `maxdisk` (Accepted).** No checkpoint can publish during a start (snapshot, then AOF), so the files of the snapshot being loaded cannot be freed, and a server that stopped near the bound could need more than `maxdisk` to come back.
  - Until `started()`, demotion may therefore pass `maxdisk`, and the log says so. The reserve is kept on the filesystem instead of under `maxdisk`: demotion stops when free space is down to it.
  - If the start needs more than that, it fails with an error that says so, and every file the snapshot and the AOF need is kept.
- **A replica's full-sync load (Accepted)** follows the rules of a start.
  - The replica keeps its last snapshot, and the files that one links, until a checkpoint of the new dataset is installed (§10.4). If the primary goes away part-way, a restart takes that snapshot as its recovery base. With the AOF on, it then replays the AOF that goes on from that snapshot, so the recovered dataset includes the writes logged after it; with the AOF off, it is the snapshot alone. For a time the disk can therefore hold both datasets.
  - The engine calls `loading()` before the load. Until `started()`, demotion may pass `maxdisk`, down to the reserve on the filesystem, and the log says so. `started()` ends the load, also one that fails, and the rules below apply from there.
  - If the filesystem has no room for both datasets, the full sync fails with an error that says so, and the last snapshot is kept.
  - `RESTORE` and slot import are not such loads: they keep the `maxdisk` bound.
- **Getting back under `maxdisk` (Accepted).** After `started()`, `maxdisk` bounds demotion again. A tier above it at that point follows these rules:
  - Nothing is demoted until the tier is under `maxdisk` less the reserve.
  - With the AOF on, the engine requests a checkpoint first, since the files of the loaded snapshot, or of a replica's previous one, go only when that is installed. It then reclaims in rounds (§9.1). With it off, none is requested, those files stay until the next save (§10.6), and compaction takes only files that nothing but the tier links.
  - In both cases compaction's output has to fit under what the tier held at `started()` plus the reserve. Emptied files count until they are gone.
  - Until the next `loading()`, the tier therefore never holds more than it did at `started()` plus the reserve. A new `loading()` starts another load under the filesystem's limit, and the guarantee applies afresh from the `started()` that ends it. This is a guarantee of the accepted design; the tests for it are planned, not run (I25 in [details §9](tiered-storage-disk-specification.md#9-correctness-invariants-and-test-matrix)).
  - When it is back under the bound is not guaranteed: it depends on checkpoints that succeed, on full syncs, backups and reads that let go, and on enough dead records (§9.1).
- **Accounting by holder** (§10.6).

## 9. Segment compaction and concurrent readers

Compaction copies the live records out of sparse segments so that the tier can unlink them. It never changes entries or ids, and the engine is not called. A victim that a snapshot, full sync or backup also links stays on disk until they let go; for a snapshot, that is when a later checkpoint is installed (§10.4).

**Choosing victims (Proposed).** Sealed segments, ranked by dead/live ratio, each read up to its synced end, whether or not a sync failed there (the end: Accepted, §7.3). A segment of one long record is never a victim (Accepted, §4.1). In normal operation they are files only the tier links; at the bound, §9.1 says which. Compaction's output counts against `maxdisk` from its first byte, and it may use the reserve. After a start or a full-sync load that ended above `maxdisk`, the limit of §8.3 applies instead. If nothing fits, it stops; it never overwrites live bytes.

**For each bounded batch of a victim (compare-and-move: Accepted).**
1. **Hold the victim.** Its segment index is not reused while compaction holds it, so the comparison below cannot match a newer record.
2. **Copy.** Read the records up to the victim's synced end (for a segment from before a restart, the end its manifest gives), check their CRCs with the victim's segment number, and append live ones to a new segment, each with a CRC computed for that segment. The extent id in each record's header says which slot to compare. Corrupt live data stops compaction of that segment and is reported. The record is never dropped, and the segment stays until its key is overwritten or deleted, or an operator acts (Proposed).
3. **Sync** the copies before any slot moves (Proposed), so that no key on disk depends on bytes that are not synced (§7.2). If the sync fails, no slot moves, the copies are dropped, and compaction stops (§7.3).
4. **Move.** Under the slot's lock, compare the whole slot with the exact location copied from (segment and offset, unmarked). Move it only if they are equal. A free or marked slot, or any other location, means the record died or was released meanwhile, and the copy is dropped. A live slot is not enough: an id freed and reused, even by the same key, is live at another location.
5. **Let go.** The tier unlinks the victim once no slot points into it and its pin count is zero. Older readers keep their pin and finish against the old bytes. Snapshots, full syncs and backups that link the file keep it until they let go.

**Pacing (Accepted).** Compaction aims at `tier-compaction-target` (default 2x live bytes) for the files only the tier links, paced to `tier-compaction-cycle-max` per cent of one core and a share of the I/O queue, and yields to reads. It is a target, not a bound: `maxdisk` bounds the total.

**Afterwards.** A stalled read can delay reclaim, never permit unsafe reuse. Victims, buffers, destination bytes, work per pass and bandwidth are bounded. Stats expose physical, live and dead bytes, amplification over all physical bytes, backlog, stalled pins and throughput. Thresholds are set from native measurements (Gate).

### 9.1 Reclaiming at the bound (Accepted)

Right after a checkpoint, its snapshot links every segment with a live record. If compaction took only files the tier alone links, it would have nothing left to reclaim. With the AOF on, a tier that has to get back under its bound, whether demotion stopped at `maxdisk` or a load ended above it, therefore works in rounds:

1. **Relocate.** Compaction copies live records out of the sparsest segments, those a snapshot links included, and moves their slots by the steps above. It fills as many output segments as fit in the room there is. A victim may be emptied part-way, and the rest of it in a later round.
2. **Checkpoint.** The engine takes a checkpoint whose cut comes after those moves, so that its snapshot names the copies. A checkpoint already running does not count. `stats()` says when a round waits for one.
3. **Reclaim.** When that checkpoint is installed (§10.4), the snapshots before it let go, and the victims that are empty are unlinked, once nothing pins them. Their space is the room of the next round.

**The room** is the bound, less what the tier holds now, less a manifest. The bound is `maxdisk`, or, while the tier is above `maxdisk`, what it held at `started()` plus the reserve. What the tier holds includes emptied victims until they are gone, and the manifest of every snapshot directory that is still kept.

**What is not a candidate.** A segment that a full sync or a backup links, since a checkpoint does not free it. Those go by `tier-capture-disk-timeout` (§10.6).

**Failures.** Until step 3 every victim's file stays, through the links of the snapshots that name it. A crash before the round's dump is renamed into place therefore restarts from one of those, and the copies, which it does not name, are among what `bound()` unlinks. After that rename and before the checkpoint is installed, a start may load the round's own snapshot instead: the copies it names stay. In both cases `bound()` leaves the links of every other snapshot that a start might find. If the checkpoint fails, nothing is removed, and no further output is started until one succeeds.

**Repeated failures.** A checkpoint that fails after its directory was renamed into place leaves that directory and its manifest, and the manifest stays charged to the room. The reserve has space for one manifest, so the peak of §8.3 does not allow checkpoints to be retried without limit. How retries are limited or delayed is left to step 4, with the engine side; this design sets no policy for it.

**When rounds stop.** When the tier is under the bound less the reserve, or when the dead records in the candidates add up to less than one segment. From there the eviction policy decides (§10.6). The first round may have room for one segment only, and may free no more than it wrote. Rounds do not promise to reach the bound, or to pack records in the fewest segments.

**With the AOF off** there are no rounds: no checkpoint is requested, and compaction takes only files that nothing but the tier links.

## 10. Captures, persistence and replication

The engine owns logical persistence. The module's part is to keep every file a snapshot, full sync or backup may still read, and to make published snapshots durable in a fixed order.

### 10.1 Persistence contract (Accepted)

- **The local snapshot** stores, per key on disk, the key, its time to live, the record's kind and length, its extent id, its location (segment number and offset) and, for an extended entry, the record identity; and with each database, its identity. The segments it names are hard-linked into its directory. Loading it restores the entries and the extent table without reading a value.
- **Portable files** (`save`/`BGSAVE` to a single file for another machine, backups) write the values out in full, streamed from the records, in the existing format, so they load on a node with the tier off, memory permitting.
- **Replication, `MIGRATE` and slot migration** stay logical: the primary streams keys on disk from their records without promoting them, and the receiver demotes under its own limit.
- **The AOF** keeps its logical semantics; replay promotes what it must, in place. Ids never go into the AOF or replication.

### 10.2 The local snapshot and compatibility

Today `dump.kdb` is a self-contained logical snapshot ([PERSISTENCE.md](../PERSISTENCE.md)): the single recovery base, loadable on any node with `--preload-file rdb:`, copied by operators as a backup, and readable by older releases. A snapshot that names locations is valid only with its tier, its directory of links and its manifest, so it must not quietly take `dump.kdb`'s place.

**Accepted.** Portable files stay logical and are written in full (§10.1). With tiering on, the local snapshot is the restart base, and the engine installs the file that names its directory only after that directory is published (§10.4). `SAVE` runs off the client's worker when tiering is on (Accepted).

**As built (engine design, "Persistence, restart, replication").**
- The local snapshot is `dump.kdb`. With values on disk it begins with `KIVIDBT1` and the places, and the plain image with the keys in memory follows; with none it is the plain file, once no older snapshot with values is left either: until then the file names its snapshot all the same. No checkpoint reads a cold value.
- Releases without tiering, a server without that tier and `--preload-file` refuse a file that names places. The generation file and the AOF header treat it as any other dump.
- A start is refused, with nothing removed or written, when the tier holds values that do not go with the dump: those are the dump's snapshot and older ones, and those of saves that did not end, which the engine marks in `dump.kdb.saving`. `--preload-file` needs a tier that holds none.

**Restore and downgrade (Proposed).**
- Restoring elsewhere uses a portable file, under a new tier id.
- A local snapshot restores only on its own tier, while its directory and links exist (as built).
- Downgrading to a release without tiering needs a portable file first, and the dataset must fit in that release's RAM.
- Disabling tiering with keys on disk fails or migrates safely (§1).

### 10.3 Captures (Accepted)

A checkpoint (and `SAVE`), a full sync and a backup each capture the dataset. Only what writes the restart snapshot takes `CHECKPOINT_LOCK`; full syncs and backups take only the write gate's cut, so they overlap checkpoints and each other. With keys on disk a capture has two phases.

**1. Resolution, one capture at a time.**
- The capture takes the tier's capture turn, then the cut, and freezes the dataset. The turn comes after `CHECKPOINT_LOCK` and before the cut. A caller inside a write (a `SAVE` in a `MULTI`) only tries it, and is told that a capture is in progress.
- From the moment it has the turn, a release marks its slot instead of freeing it, so every id it froze keeps its location. The turn covers taking the entries, not only resolving them: a slot's mark bit does not say which capture set it, so a capture that froze while another was resolving would lose ids to the other's sweep.
- A key on disk of any type is frozen as its entry, never encoded.
- For each frozen id, `resolve` reads the slot under its lock, pins the segment, links it into the capture's directory (once per segment), and drops the pin.
- The location (12 bytes a key on disk) goes to the capture's spill file in every case, never to a list in memory (engine design).
- `resolved` ends resolution: the marked slots are freed chunk by chunk, each under its own lock, with foreground work going on between chunks. Only after that sweep does the next capture take the turn.

**2. Streaming, side by side.** The capture writes out what it froze. For a key on disk a checkpoint writes the location, and a full sync or backup reads the record through its own link (`read_captured`). Neither looks an id up again: ids released now are free at once, and compaction may move or reclaim anything, since the capture's links keep the files it named.

**Cancellation and failure.**
- A capture cancelled or failed while resolving drops its links and ends resolution, sweep included. One cancelled while streaming drops its links.
- A failed link (no space, a filesystem error) or a failed spill write fails the capture (Proposed); a checkpoint then fails as a save whose spill fails does today, and the previous snapshot stays.
- A slow replica holds files, never ids: checkpoints complete and ids are reused while it streams, and the files it holds count against `maxdisk`.
- The directories of full syncs and backups are removed when they end, and at start.
- A read through a link that fails while a full sync or backup streams (a damaged record, an I/O error, a deadline) ends that capture: a full sync is dropped and the replica syncs again, a backup fails, and its links are dropped. Wrong bytes are never streamed, and a damaged record is never skipped (Proposed). A checkpoint reads nothing while it streams.
- A damaged record would end every retry of a full sync the same way, so the error names the key, which the engine knows; an operator can then delete or rewrite that key (Accepted).

**Resources.** Resolution holds one segment pin at a time. A capture's memory is the engine's frozen dataset plus the spill writer's bounded queue; its disk use is its links (counted by holder, §10.6) and its spill file (§10.6).

Mapping onto today's checkpoint sequence: [details §7](tiered-storage-disk-specification.md#7-mapping-onto-the-current-checkpoint).

### 10.4 Publication and installation (Accepted)

Two steps make a checkpoint the recovery base, and they become durable at different moments.

**Directory publication (disk).** The capture's directory is published in this order:
1. every record it names is synced, with the tier directory's entries for their segments. Both are so already: no entry names a record before its sync, and a record counts as synced only once its segment's directory entry is. The publication calls no `durable()`, waits for no sync of an append, and is not touched by one that fails;
2. its segments are linked into its directory (during resolution);
3. its files and its directory are synced, so that the links are durable;
4. the directory is renamed into place;
5. the parent directory is synced.

A crash before step 3 completes can lose links that were made, so a rename before it could publish a directory without them.

**Snapshot installation (engine).** After step 5 the engine installs the snapshot file that names the directory, as `install_dump` installs `dump.kdb` today: the generation file, a directory sync, the rename, and a final directory sync ([details §7](tiered-storage-disk-specification.md#7-mapping-onto-the-current-checkpoint)). A checkpoint is **installed** once its directory is published and that final sync has returned, every step without an error. The engine then calls `installed(snapshot)`. Until then a start may still choose an earlier snapshot.

**An unknown outcome.** If a rename succeeded, the directory's or the dump's, and the sync after it failed, a start may find either snapshot. So it is when the directory's rename gives an error and its new name is there, or cannot be looked for. Two things do not settle it:
- **A later directory sync that succeeds.** Linux reports a failed writeback once, and a sync after that can succeed even if the rename never reached the disk.
- **A start that loads one of the candidates.** After a crash of the process alone, a start reads the new dump from the page cache, whether or not its rename has reached the disk. If power then fails, the next start can find the dump before it. The tier can be on another filesystem than the dump, with nothing that orders the two, so removing the older directory in between could reach the disk first.

**Retiring snapshots.** A snapshot is removed only once a later checkpoint is installed. `installed(snapshot)` is the only call that removes one: every snapshot directory before the one it names goes.
- Until then every snapshot that a start might find stays: its directory and manifest, all its links, and the AOF that goes with it, which the engine keeps.
- A checkpoint that fails at any step removes no snapshot. If its directory was already renamed into place, that directory stays too.
- `publish` removes nothing, since the dump that names the directory is not installed yet.
- A directory that goes loses its name first: it is renamed to a capture's temporary name, its links are unlinked, and it is removed. A start therefore never finds a snapshot with a part of its links, and removes what is left of one. A removal that fails is tried again by the `kividb-tier` thread.
- A start that finds two candidates keeps both. With the AOF on, the engine requests a checkpoint after `started()`, which settles it once installed. With the AOF off, the older one stays until the next save. `INFO` shows what it holds.
- A directory never goes on age or on a zero count in memory.

### 10.5 Location integrity

A record's CRC and identity check catch most corrupted locations: a location that points into another key's record fails the hash comparison. They do not catch a location that points at an older record of the same key in the same segment, which passes both checks. The plain `dump.kdb` format has no checksum today.

**Accepted.** The snapshot's locations are checksummed, and a mismatch stops the load (engine design); nothing is skipped or substituted. Each part is checksummed with XXH3-64, as spill files' parts are today (Accepted). A finite checksum makes undetected corruption unlikely, not impossible.

### 10.6 Persistence modes and disk capacity

**Current modes.** `appendfsync everysec` (the default) or `always`; `appendfsync no` means `everysec`. With the AOF off, snapshots come only from `SAVE`, `BGSAVE` and the shutdown save.

**Snapshot lifetime.**
- With the AOF on, each checkpoint publishes a new snapshot directory and, once it is installed, the ones before it go (§10.4). Checkpoints that fail after their directory was renamed into place, and starts that find two candidates, leave more than one until then.
- With it off, the last save's directory stays, with every file it links, until the next save; records demoted after it are orphans after a crash.
- A replica with the AOF off does not checkpoint after a full sync, so its old snapshot's files stay beside the new dataset's records until the next save.

Details and examples: [details §8](tiered-storage-disk-specification.md#8-persistence-modes-and-disk-capacity).

**What `maxdisk` counts (Accepted).** Every segment file on disk, each once however many directories link it: those the tier links; those only snapshots link (the published one, an older base still needed, every candidate of an unknown outcome); those full syncs and backups link while they stream; and those reads and compaction pin. Compaction's output counts from its first byte, a segment of one long record in full before it is written (§4.1), and manifests count too. Each file counts at its own length, the most it may grow to ([details §8.3](tiered-storage-disk-specification.md#83-disk-and-memory-accounting)). `INFO` shows the bytes by holder. The compaction target (2x) applies to files only the tier links.

**What operators need to know (Accepted).** While a replica loads a full sync, it needs free disk space for a second copy of the data, beyond `maxdisk` if need be (§8.3). With the AOF on, the previous snapshot lets go of the first copy once the checkpoint of the new dataset is installed; with it off, at the next save. That does not always free the space at once: a segment that something else still holds, such as a backup or an outgoing full sync, takes up space until that holder lets go. The documentation for `maxdisk` must say so.

**What `maxdisk` does not count.** The engine's own files, in its data directory: the dump and the temporary file of the next one, the AOF with any older log kept for an earlier snapshot, and spill files. A round's checkpoint (§9.1) writes every key, so that directory needs room for one more dump while `maxdisk` is reached. If both directories are on one filesystem, its free space has to cover both.

**Spill files.** A capture's spill file is the engine's, in the engine's data directory, not in the tier directory. With locations spilled in every case it holds 12 bytes a key on disk, and full syncs and backups gain a spill file they do not have today. Spill files are not counted against `maxdisk`, which bounds the tier directory (Accepted). Their memory stays bounded by the spill writer's queue, the data directory needs room for them, and a spill write that fails, a full disk included, fails the capture (§10.3).

**When demotion stops (Accepted).** This is normal operation; §8.3 has the rules for a start, for a replica's full-sync load, and for a tier still above the bound after either. Space is reclaimed according to who holds it:
- **Dead records** go to compaction. With the AOF on it works in rounds and also takes segments that snapshots link (§9.1); with it off it takes only files that nothing but the tier links.
- **Files only snapshots link** go once a later checkpoint is installed, so one is requested, with the AOF on. Its installation also settles an unknown outcome.
- **Files a full sync or backup links** go when it ends. If space is still short after `tier-capture-disk-timeout`, the capture holding the most bytes that nothing else links is cancelled: a full sync is dropped (the replica syncs again), a backup fails with an error.

Compaction does not take segments that a full sync or a backup links: the copies would add bytes, and the files would stay until those holders let go.

With the AOF off, no checkpoint is requested at the bound, since it would change what a restart returns. The eviction policy applies, and `INFO` and the log say how much space the last save holds (Accepted).

Meanwhile the configured eviction policy applies to keys on disk as it does to keys in memory, but only for space that deleting keys frees. The timeout's value, and which capture to cancel first when a checkpoint cannot free the space, are Pending (engine), open until step 4.

**Durability policy.** The engine decides the logical durability policy for tiering; this design does not require the AOF.
- Demoting an unsaved key creates no durable mapping, and acknowledgement semantics never change silently.
- A record is synced before its demotion installs, in every persistence mode (§7.2).

### 10.7 Full sync, backup and replication

**Today,** a master builds its full-sync image in memory, a replica reads the whole payload into one buffer before loading a staging store, and BACKUP builds its base image in memory. With keys on disk, each would bring the whole dataset into RAM. Streaming full sync on both ends, a streaming backup base and streaming snapshot load are engine prerequisites (Gate, §13.5).

**Requirements.**
- Stream logical records from captures, bound staging and reply bytes, and keep checkpoint and replay ordering.
- A replica uses its own tier id and ids, tiers by its own memory, and never serves incomplete state. It keeps its last snapshot until a checkpoint of the new dataset is installed (§8.3).
- Demotion and promotion are not writes: no keyspace event, no AOF record, nothing to replicas.
- Disk corruption never becomes a missing key, or a replication of wrong data.
- The engine owns failover. The module cannot promise zero loss on asynchronous promotion.

## 11. Testing and performance requirements

**Status of existing evidence.** No prototype result is a durability test. The model reviewed with the engine design checks the lifetime rules in a reduced, sequential form; it is not KiviDB code and does not show concurrent correctness. Every milestone has executable stop conditions.

**Test layers.** Format and identity, I/O ownership, Loom, fault and crash, recovery, compaction, captures and joint integration ([details §9](tiered-storage-disk-specification.md#9-correctness-invariants-and-test-matrix)).
- Loom models are bounded. They cover locks, atomics and abstract durable events, not tokio-uring, the kernel or power loss. They include pin against slot move; release against compaction's move on the same slot; release against `capture`, `resolved` and the sweep of its chunk (§5); `append` against release on one chunk's free list; returning a top chunk against `append`, compaction's move and the sweep; and compaction's compare against release and reuse.
- Process kills do not simulate power loss. That needs a controlled durability model and a Linux fault rig, or equivalent controlled power-loss validation.
- Crash tests cover the one commit method (§7.2), with negative controls that break it ([details §11](tiered-storage-disk-specification.md#11-commit-method)).

**Correctness invariants.** The guarantees in §3 and §5–§10 are collected as invariants in [details §9](tiered-storage-disk-specification.md#9-correctness-invariants-and-test-matrix), each with its planned test and step.

**Performance.**
- **No hot-path regression (Requirement).** All-hot GET/SET must not regress with the feature built in, disabled, or enabled without demotion. Disk-only PRs add no common-path work.
- **Instruction counts (Requirement; the 3-instruction bar is Accepted).** Plain `GET` and `SET` within 3 instructions per command of the tier-off build, on the `-EXEC` rows of [scripts/perf/run.sh](../../scripts/perf/run.sh) under both I/O models, plus native throughput and tail latency.
- **Disk performance** is measured on Linux NVMe through a verified direct-I/O path, against the engine design's targets.
- **No parity claim** before integrated acceptance.

Method: [details §10](tiered-storage-disk-specification.md#10-benchmark-method).

## 12. Milestones and review gates

**The choice of commit method no longer holds up steps 1 to 3.** The design is accepted for 1.4, and the method is decided (§7.2). Each step still has to settle its own open questions (§13.4) and pass its gates, below and in §13.5.

The engine design's order of work is the plan: each step is one pull request with its own tests and its own measurement on Linux NVMe, and the hot-path check runs on every one. The disk module's part:

| Step | Disk module | Gate |
| --- | --- | --- |
| 1 | Segment files, extent table, record format and checksums (with the segment number in the CRC), `append`/`durable`/`read_now`/`release`/`record_hash`, the identity file with its seed and segment-number limit, model and fault tests | Golden and fault fixtures, including a stale record left in a reused file; numbers never repeating across restarts and crashes while the limit is raised; table rules (chunks, reuse, never-installed ids) under the reviewed model's cases; Loom on `append` against release and on returning a top chunk, and on `durable` against the writes of appends; bounded allocations |
| 2 | Async `read` with the bounded queue and deadlines; `durable()` batching by pipelined group sync, with its failed-sync rules (§7.2, §7.3); module-thread reads first, then a worker-ring adapter measured against them (§6.2); the positional backend | Loom and fault tests for every ownership transition in §6.4; the commit method's negative controls caught; verified Linux direct I/O; no hot-path engine changes |
| 3 | Segment compaction with stable ids (compare-and-move, logical ends); pacing; accounting by holder and the reserve; segments of one long record, which v1.4 requires (§4.1) | Loom on release against compaction's move, and on compare against release and reuse; crash matrix; sustained bounded disk use under a stated workload; a 512 MB string written, read back and released, and small batches not held up meanwhile |
| 4 | `capture`, `resolve`, `resolved`, `read_captured`, `publish`, `installed`, `recover`, `bind`, `bound`, `loading` and `started`; reclamation rounds (§9.1); crash tests with power-cut injection | Overlapping captures, cancellation in both phases, unknown outcomes kept across restarts and failed checkpoints, a power cut with the engine's data directory and the tier directory on separate filesystems, links lost in a crash, restart binding exact locations before any append, leftovers unlinked at `bound()` and an unlink that fails there, a start that ends above `maxdisk` with the AOF on and off, free space down to the reserve during replay, the disk bound after `started()`, rounds at and above `maxdisk` with partly emptied victims and failed checkpoints, a replica's full-sync load past `maxdisk` that succeeds, fails or runs out of filesystem space, segment ends after a restart; Loom on the marking-to-sweep contract (§5) |
| 5 | Tuning against the targets | The engine design's targets evaluated; evidence shared, no unsupported parity claims |

Cross-team contract changes return to design review, and good throughput never waives a correctness gate.

## 13. Decisions

### 13.1 Recorded design requirements

These requirements were recorded when this design was first written. They are requirements, not a record of maintainer approval. Where the engine review of this design (17 December) or the engine design supports one, the table says so.

| Requirement | Support |
| --- | --- |
| v1.4 | Engine design (its scope) |
| A durable SSD tier | Engine review, targets |
| A compact optional tier room | Engine review, item 5; now the engine design's `ON_DISK` form (§1) |
| Extent identity | Engine review, item 6 |
| Held-entry immutability | Engine review (its reading of entry holds) |
| Deferred execution, as the direction for suspending cold reads | Engine review, item 1; now parking and re-runs (§3.3) |
| A worker ring preference | Engine review, item 1 (worker-local tickets). The engine design's trait completes reads on the module's threads instead; Pending (§6.2, §13.4) |
| No shard lock during reads | Engine review, item 3 |
| Disabled by default | Engine design |
| Demotion before eviction, and a separate disk cap | Engine design |
| No hot GET/SET regression | Engine review, item 10; engine design targets |
| Instruction-count validation | Engine review, item 10 (the 3-instruction bar) |
| Values longer than a segment on disk (added on 28 December; step 3, §4.1) | Review (#1254); engine design since #1260 |
| Linux-driven slab changes | Engine design |
| The Garnet target | Engine review, targets; engine design targets |
| Extent ids and generations instead of per-key versions | Engine review, item 6. The engine design keeps the ids, still has no per-key version, and replaces generations with exact locations and the capture mark bit (§5); accepted with #1214 |

The changes noted in the table are accepted, except that the I/O ownership choice waits on step 2's measurement (§13.4).

### 13.2 Accepted decisions

The engine design is accepted for 1.4 (#1214), with the commit method decided in #1255. "Review" marks answers accepted in review that the engine design's text does not yet carry.

| Decision | Where | Source |
| --- | --- | --- |
| 4-byte runtime extent ids, an 8-byte slot, a table in chunks with no cap of its own, counted in `maxmemory` and shown in `INFO`; `bind` allocates at a load and fails it if the table does not fit | §5, §6.3 | Engine design |
| Recovery binds the exact location the snapshot names; footers never choose | §7.1, §8.2 | Engine design |
| No durable index of the module's own (B) | §7.1 | Engine design |
| No generations, retirement records or reference counts; an id is reused once nothing can resolve it | §5 | Engine design |
| One entry names a record; `release` once per record | §3.1 | Engine design |
| A persistent record hash (XXH3-64 with the tier's seed), offered by the module as `record_hash(key)`, and a database identity, checked on every read | §3.2 | Engine design |
| `pin` and `read_captured` take the record's length and identity from the entry (`expect`) | §3 | Engine design |
| A record's CRC covers its segment's number | §4 | Engine design |
| The manifest gives each segment's end; `bind` and compaction go by it, not by the file's length | §8.2, §9 | Engine design |
| Keys on disk come first in a snapshot; every id is bound before the first `append`; `bound()` frees the rest | §3, §8.2 | Engine design |
| `RENAME`, `RENAMENX` and `MOVE` keep the record and carry its identity in the entry; `COPY` promotes its source | §3.1 | Engine design |
| In `MULTI`, the renames leave their source on disk unless a later command names the destination; values still met are read in place | §3.1 | Engine design |
| Compaction moves a slot only from the exact location it copied; a victim's index is held | §9 | Engine design |
| Reads pin at the lookup; a record in flight keeps its segment | §5 | Engine design |
| Captures in two phases; the turn is taken before the freeze and covers resolution and the sweep; marked slots freed chunk by chunk | §5, §10.3 | Engine design |
| Streaming side by side, from links and locations, never ids | §10.3 | Engine design |
| Resolved locations go to the capture's spill file in every case | §10.3 | Engine design |
| The snapshot's locations are checksummed; each part with XXH3-64 | §10.5 | Engine design |
| Segment files kept while anything may read them; reuse only with the module's only link, under a new number | §2 | Engine design |
| Segment numbers never repeat, across restarts too: the identity file holds an exclusive limit, made durable before a number below it is used and raised by 1,024 at a time | §2, §8.2 | Engine design |
| What a crash leaves is unlinked at `bound()`, before AOF replay, and never reused | §2, §8.2 | Engine design |
| An unlink that fails at `bound()` does not fail the start: logged, retried with a growing delay and at the next start, counted against `maxdisk` until it succeeds; a file already gone counts as removed | §8.2 | Engine design; already gone: review |
| `started()` ends the start, after AOF replay and before the first client; a new, empty tier gets it too | §3, §8.2 | Engine design; empty tier: review |
| Until `started()`, demotion may pass `maxdisk` while the filesystem keeps the reserve free, and the log says so | §8.3 | Engine design |
| A replica's full-sync load follows the rules of a start, from `loading()` to `started()`, which also ends a load that fails; the last snapshot and its files stay until a checkpoint of the new dataset is installed; without room for both datasets the full sync fails | §8.3 | Engine design |
| `RESTORE` and slot import keep the `maxdisk` bound; the `maxdisk` documentation tells operators of the second copy a syncing replica needs | §8.3, §10.6 | Review |
| A tier above `maxdisk` at `started()` demotes nothing until under the bound less the reserve, requests a checkpoint first with the AOF on, and keeps compaction's output within what it held at `started()` plus the reserve; until the next `loading()`, it never holds more than at `started()` plus the reserve | §8.3, §9 | Engine design |
| At the bound with the AOF on, compaction works in rounds: the sparsest segments, linked by snapshots or not, into as many outputs as the room allows, then a checkpoint whose cut comes after the moves, then the emptied victims go. Segments a full sync or backup links are left out; a failed checkpoint starts no further output. With the AOF off, only files the tier alone links | §9.1 | Engine design |
| The locking order and table; a slot changes only under its slot lock (Loom validation is a gate) | §2 | Review |
| Directory publication in five steps; installation after it | §10.4 | Engine design |
| A snapshot is removed only once a later checkpoint is installed, through `installed(snapshot)`; not by `publish`, a failed checkpoint or a start that loaded one of two candidates. With two candidates and the AOF on, a checkpoint is requested after `started()` | §3, §8.2, §10.4 | Engine design |
| `maxdisk` counts every segment file once, by holder, and bounds the tier directory; spill files are not counted | §10.6 | Engine design |
| Each file counts against `maxdisk` at its own length, not as one of a number of files of the segment size | §10.6 | #1277 |
| Space reclaimed according to who holds it; with the AOF off, no checkpoint is requested at the bound | §10.6 | Engine design |
| Pipelined group sync, into reused segments: an entry is installed only after its record is synced, with no setting for it | §7.2 | Engine design (#1255) |
| `durable(ids)` completes when the records it names are synced, and fails, whenever it is called, if one of them never will be. It says nothing of other records. None of them is released before it answers | §3, §7.2, §7.3 | Engine design (#1258) |
| After a failed sync: the demotions that wait for it fail, their records are released and the keys stay in memory; demotion and compaction stop. `append` refuses with `WouldBlock` until a delay has passed, then takes records into a new segment, whose first sync is the retry: success ends the stop, failure doubles the delay | §7.3 | Engine design (#1255, #1258) |
| One retry at a time, from `append` or from compaction. Only a sync that began after the latest failure and covers bytes written after it ends the stop, and it changes nothing for records that are already failed | §7.3 | #1277 |
| At `maxdisk`, compaction may make the retry in the reserve's segment, or with the next sync of a healthy destination that is open. Without a victim worth copying the stop lasts until room comes. A long record is never the retry | §7.3 | #1277 |
| `stats()` says that demotion is stopped | §7.3 | Review (#1257) |
| Compaction may empty a segment whose sync failed, reading up to its synced end; nothing past that end is ever named | §7.3, §9 | Engine design (#1258) |
| A checkpoint waits for no sync of an append: the records it names were synced before their entries were installed, and a record counts as synced only once its segment's directory entry is | §10.4 | Engine design (#1258) |
| A record that does not fit in a segment of the normal size gets one of its own, with the formats as they are. It is not reused or copied, counts in full before it is written, and is written and synced outside the rounds. Step 3; until then `InvalidInput` | §4.1, §12 | Review (#1254) |
| A full sync that meets a damaged record fails, and the error names the key | §10.3 | Review |
| Unknown files refuse the start and are never deleted; `lost+found` is allowed at the tier directory's root | §8.2 | Engine design |
| Module-thread reads are built first in step 2, and a worker-ring adapter is measured against them | §6.2, §12 | Review |
| Parking and re-runs; contexts that cannot park read in place, bounded and counted; a bounded read queue | §3.3, §6.3 | Engine design |
| At most 16,384 reads wait to be admitted, until there are measurements on NVMe. One more fails with `WouldBlock` at once, releases its pin and is counted in `stats()` | §6.3 | Review (#1263) |
| Module memory counted in `maxmemory` with its own `INFO` lines; `SAVE` off the worker; the 3-instruction bar; the store opens only under its lock | §6.3, §10.2, §11, §2 | Engine review of this design |

### 13.3 Disk-side proposals

| Decision | Proposed answer |
| --- | --- |
| From marking to the sweep | A release decides under its chunk's lock and changes the slot under its slot's lock; `resolved` clears marking before the first chunk and passes the turn on after the last (§5) |
| Checksum encoding | The segment number as a little-endian u64, then the record from its magic to the end of its payload (§4) |
| Segment ends at runtime | The segment table keeps each segment's end, and its synced end, which is always the end of a batch (§7.2); a read refuses a record that crosses the first (§8.2) |
| Physical format | Little-endian records of 32 bytes plus the payload: kind, flags, database identity, record hash, the extent id as a compaction hint, payload length and CRC32C; aligned immutable batches (§4) |
| Directories | A dedicated tier directory, with capture directories inside it for hard links (§2) |
| I/O backends | A bounded positional backend for Tokio, TLS, `read_now`, captures and maintenance; abandon-only cancellation and one admission contract, whichever ring form is chosen (§6.2) |
| Compaction | Sealed victims; copies synced before any slot moves; corrupt live data reported, never dropped (§9) |
| Segment files | New and reused files written under a temporary name and renamed once their header is synced (§2) |
| Streaming failures | End the full sync or backup; never stream wrong bytes or skip a damaged record (§10.3) |
| Sync owner | One owner runs the syncs in rounds, and a round completes only the waiting `durable()` calls whose records are all synced (§7.2) |
| Failed sync | Seal the segment; a later sync never makes up for a failed one. One record is the retry, synced without being asked; the delay goes from 100 ms to 60 s (§7.3) |
| Files at start | Optional strict read of every named record (§8.2) |
| Disabling tiering | Fails or migrates safely; never deletes data (§1) |

### 13.4 Pending decisions

| Decision | Owner | Waits on |
| --- | --- | --- |
| Where reads complete, finally: the module's threads or a worker-ring adapter (§6.2) | Both | Measuring the adapter against module threads in step 2 |
| The check that `append` asks before the extent table grows: it reserves nothing, so several appends can each be told that the same memory is free (§6.3) | Both | Step 3 |
| `tier-capture-disk-timeout`, and which capture to cancel first (§10.6) | Engine | Step 4 |
| Whether a first read of a string replies from the record by default | Engine | The skewed-read measurement in step 3 |
| Supported backends and platforms, including TLS and Tokio-model clients (§2) | Both | — |
| Tier directory configuration name (§2) | Engine | — |
| Records with a segment of their own: writing one without a second copy in memory, how many are written and read at once, and the buffers and deadline of their reads (§4.1, §6.3) | Disk | Step 3 |
| Segment size, how many files to keep for reuse (§7.2), queue depth and lane weights | Disk | Native measurements |
| After 1.4: moving ids out of top chunks; encryption at rest; indexed documents on disk; piecewise demotion of large collections | Engine | — |

### 13.5 Implementation and validation gates

Engine prerequisites:
1. Streaming full sync on master and replica, with bounded staging and demotion during load.
2. A streaming backup base.
3. Streaming snapshot load, with keys on disk first.
4. Memory-bounded AOF replay (streamed reading, with demotion during replay).
5. Parking and re-runs for every connection type tiering supports.
6. The `ON_DISK` form, the extended form and the key-spec flag for commands that only move the entry.
7. Captures in two phases wired into checkpoints, full syncs and backups, with resolved locations spilled.

Disk module:

8. The gates of steps 1–5 met, including recovery beyond RAM and the Loom and fault ownership tests.
9. Linux NVMe direct-I/O results against the engine design's targets.
10. The memory figures measured on an implementation (§5).
11. Loom validation of the locking order in §2 and the marking-to-sweep contract in §5, with the interleavings listed in §11.

Both sides:

12. Every Pending item recorded, and the integrated crash and recovery, correctness, compatibility (restore, downgrade) and performance gates passed.

## 14. References

- The engine design: `docs/design/TIERED_STORAGE.md` (#1214, #1255 and #1258, at `fa000f88`), and the interface in the code, `src/tier/mod.rs` (#1254, #1258).
- The commit method's benchmark and results: #1247.
- [tiered-storage-disk-specification.md](tiered-storage-disk-specification.md): supporting detail and the engine behaviour behind this design.
- KiviDB: [PERSISTENCE.md](../PERSISTENCE.md), [EXEC_ATOMICITY.md](../EXEC_ATOMICITY.md), [IO_URING_BLOCKING_COMMANDS.md](../IO_URING_BLOCKING_COMMANDS.md).
- tokio-uring 0.5: [source at v0.5.0](https://github.com/tokio-rs/tokio-uring/tree/v0.5.0), [DESIGN.md](https://github.com/tokio-rs/tokio-uring/blob/v0.5.0/DESIGN.md).
- Linux: [statx(2)](https://man7.org/linux/man-pages/man2/statx.2.html), [open(2)](https://man7.org/linux/man-pages/man2/open.2.html), [fsync(2)](https://man7.org/linux/man-pages/man2/fsync.2.html), [link(2)](https://man7.org/linux/man-pages/man2/link.2.html), [io_uring_prep_cancel(3)](https://man7.org/linux/man-pages/man3/io_uring_prep_cancel.3.html). These describe OS behaviour; they do not prove the proposed protocol.
