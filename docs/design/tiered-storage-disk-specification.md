# Durable disk storage for tiered values: technical details

This is the companion to [tiered-storage-disk-architecture.md](tiered-storage-disk-architecture.md), referred to here as "the design". It holds:
- exact formats;
- state machines;
- crash cases;
- ownership tables;
- the invariant and test matrix;
- the benchmark method;
- the engine behaviour the design relies on;
- the commit method, with the measurements behind it.

The two files must agree, and both follow the engine design (`docs/design/TIERED_STORAGE.md`, #1214, #1255 and #1258, at `fa000f88`). Decision labels (Requirement, Accepted, Proposed, Pending, Gate) mean the same as in the design.

## 1. Engine behaviour this design relies on

This is today's engine, which the engine design changes in places; the notes say where. Observed in KiviDB at commit `49bc2343c2f78765b15ef3d2ee1891f6fafc2a10` (`master` on 17 December 2026). Functions and types are named so the references survive code changes. Links pinned to that commit are used where exact behaviour matters.

### 1.1 Entries and their lifetime

Defined in [`src/store/entry.rs`](../../src/store/entry.rs).

**Layout.**
- An entry is one block with a 12-byte header: hold count and form, access word, key length, flags, and inline length.
- There are two forms today: an inline string, and a whole `KiviDBValue`.
- An optional 12-byte TTL room sits after the header. It is the precedent for the engine design's `ON_DISK` form, which keeps a 4-byte extent id after the key.

**Holds and immutability.**
- An `EntryRef` is a hold. Holds are taken only from the table, under the shard lock (`ShardMap::get_ref`, `EntryView::hold`). Nothing takes a new hold on an entry the table has let go of.
- A held entry is immutable. The value and TTL are written in place only when the table is the sole holder (`Entry::fits_in_place`, `ShardMap::set_expires`).

**Destruction.**
- Final destruction happens in one place, [`Entry::release`](https://github.com/kividbio/kividb/blob/49bc2343c2f78765b15ef3d2ee1891f6fafc2a10/src/store/entry.rs#L746-L767): the last hold frees the block and drops the value.
- That last hold can go on several threads: a worker, the lazy-free thread, a snapshot/AOF/replication writer dropping its `EntryRef`, the deferred pool, or the replica thread after a staging swap.
- `Entry::let_go` (the table letting go) only decrements the count when others still hold the entry. Their memory is then counted as not given back until the last hold goes (`Entry::left_held`).
- `Entry::retain` aborts the process beyond a fixed hold limit.

**Slab compaction.**
- `Entry::relocate` moves an entry only when the table is its sole holder. A held entry is skipped.
- The move is a bitwise copy, and the old block is freed without dropping the value (`Moving`, `Left`).
- So an `ON_DISK` entry's id moves with the block, and nothing is acquired or released.

### 1.2 Where values leave entries

- **RENAME** removes the entry, takes its value with `Taken::into_value`, and inserts a new entry under the destination key (RENAME arm of `handle` in [`src/commands/generics.rs`](../../src/commands/generics.rs)). RENAMENX rebuilds the same way, across separate lock acquisitions.
- **EXPIRE / PERSIST.** `ShardMap::set_expires` rebuilds the entry with `Entry::remade` unless the entry already has a TTL and the table is its sole holder. `ShardMap::persist` always rebuilds. `set_expires` returns `bool`, so it has no error path ([`src/store/shard_map.rs`](../../src/store/shard_map.rs)).
- **COPY** clones the value. `KiviDBValue::deep_clone` shares a string's bytes rather than copying them.
- **No variant for a disk reference.** `KiviDBValue` ([`src/types.rs`](../../src/types.rs)) has no variant that could own an extent reference. The engine design does not add one: a key on disk is an entry form, and lookups return `ValueRef::OnDisk`.
- **Revalidation today.** `ShardMap::holds` compares entry identity: the exact entry captured.

**With keys on disk (engine design).** `RENAME`, `RENAMENX` and `MOVE` hand the extent id to the destination's entry, in the extended form when the key changes; `EXPIRE` and `PERSIST` rebuild the entry with its record identity; `COPY` promotes its source first (design §3.1).

### 1.3 Deferred execution and parking

**Offload, not suspension.** [`src/deferred.rs`](https://github.com/kividbio/kividb/blob/49bc2343c2f78765b15ef3d2ee1891f6fafc2a10/src/deferred.rs#L1-L43) offloads long work:
- `Offload::Rerun` and `RerunAlone` re-run a whole read command on another thread. `Offload::Free` frees large values there.
- The pool has up to one thread per CPU, and its job queue is an unbounded `VecDeque`.
- A pool job holds the command gate shared, plus any shard read lock the command takes, so a command that needs the gate alone waits for it.
- Re-runs happen only on io_uring workers (`may_run_elsewhere`). On Tokio, `finish_on_tokio` answers a re-run with an error.
- Nothing moves inside MULTI/EXEC, a script, or a gate-alone command, and key-naming reads don't move in cluster mode.
- A connection's replies keep their order.

**Parking.** Blocking commands park through `BlockingCtl` and `BlockingWait` in [`src/commands/blocking.rs`](../../src/commands/blocking.rs). Some contexts build their context with `blocking: None` and cannot park:
- Lua;
- MULTI/EXEC;
- the replica applier (`execute_applied` in [`src/replication/replica_client.rs`](../../src/replication/replica_client.rs));
- AOF replay, which runs commands as the replica applier does ([PERSISTENCE.md, "How recovery works"](../PERSISTENCE.md#how-recovery-works)).

### 1.4 Gates

**The command gate** ([`src/command_gate.rs`](../../src/command_gate.rs)). Every command takes it shared. EXEC, functions, and scripts that may touch any key take it alone ([EXEC_ATOMICITY.md](../EXEC_ATOMICITY.md)). `gate_alone_rule` and `writes_several_keys` in [`src/commands/handler.rs`](../../src/commands/handler.rs) also send these alone:
- flushes and SWAPDB, except during AOF replay;
- writes naming several distinct keys, except MSET/MSETNX;
- some SORT forms.

The replica applier follows the same rule.

**The write gate** ([`src/write_gate.rs`](../../src/write_gate.rs)) is shared by writers. `cut` takes it exclusively for a checkpoint, backup or full sync. EXEC holds it for the whole transaction, so a cut waits for EXEC.

### 1.5 I/O models and tokio-uring

**KiviDB side.**
- Each io_uring worker runs its own single-threaded tokio-uring runtime (`run_uring` in [`src/main.rs`](../../src/main.rs)). [`Cargo.toml`](../../Cargo.toml) pins tokio-uring 0.5.
- TLS connections are served by the Tokio server even in io_uring builds. `--io-model auto` falls back to Tokio, and non-Linux builds always use Tokio ([IO_URING_BLOCKING_COMMANDS.md](../IO_URING_BLOCKING_COMMANDS.md)).
- KiviDB does not touch submission or completion queues directly. The comment on `handle_replica_connection_uring` in [`src/server_uring.rs`](../../src/server_uring.rs) records that tokio-uring cannot cancel an in-flight operation, and that a buffer must live until its completion.

**tokio-uring 0.5.0 side** ([source](https://github.com/tokio-rs/tokio-uring/tree/v0.5.0)):
- A dropped operation's data moves to `Lifecycle::Ignored`, and is dropped when the completion arrives (`src/runtime/driver/mod.rs`).
- `AsyncCancel` is issued only when the driver itself is dropped.
- `Op` holds an `Rc`-based driver handle, so it is not `Send` (`src/runtime/driver/op/mod.rs`).
- A read operation owns its `SharedFd` and its buffer, so the descriptor stays open until completion (`src/io/read.rs`).
- `File::read_at` takes any `BoundedBufMut` (`src/fs/file.rs`), and `OpenOptions::custom_flags` can set `O_DIRECT`.

### 1.6 Persistence

**Files.** There is one `dump.kdb`, plus the AOF as a delta on top of it ([PERSISTENCE.md](../PERSISTENCE.md)).
- The checkpoint sequence is in §7.
- The plain snapshot image has no checksum. `rdbcompression yes` adds block checksums ([PERSISTENCE.md, "Settings"](../PERSISTENCE.md#settings)).

**Startup** ([`src/snapshot.rs`](../../src/snapshot.rs), [`src/aof.rs`](../../src/aof.rs)):
- `LoadedSnapshot` decodes the whole image into per-database hash maps, and `restore_into_store` inserts them afterwards.
- `replay_aof` reads the whole AOF with `std::fs::read` and parses every record before applying any.
- `run_command` does not evict while applying replicated or replayed commands.
- A load failure is fatal (`fatal_persistence`). The server does not start empty.

**SAVE and BGSAVE.** SAVE runs inline on the client's worker thread (`off_the_runtime` in [`src/cluster/migration.rs`](../../src/cluster/migration.rs)). BGSAVE uses a blocking thread.

**One writer for every destination.** `capture_run` holds strings by `EntryRef` during the cut, and `FrozenDataset::write_to` writes string bytes. The same frozen dataset feeds `dump.kdb`, full sync and backup.

**Spill files.** Only a capture for `dump.kdb` spills today: each capture thread writes 1 MiB parts to an unnamed file in the data directory, at most 64 MiB queued a save, checks each part's xxh3 as it is read back, and gives its blocks back once copied. A full sync or backup makes its image in memory ([PERSISTENCE.md](../PERSISTENCE.md)). The design writes every capture's resolved locations to a spill file (§7.3).

### 1.7 Replication and backup

- **Master.** `begin_full_sync` returns [`FullSync { payload: Vec<u8> }`](https://github.com/kividbio/kividb/blob/49bc2343c2f78765b15ef3d2ee1891f6fafc2a10/src/replication/mod.rs#L5672-L5681). `FrozenDataset::into_image_as` reserves the whole image up front.
- **Replica.** [`run_replication_session`](https://github.com/kividbio/kividb/blob/49bc2343c2f78765b15ef3d2ee1891f6fafc2a10/src/replication/replica_client.rs#L1158-L1168) allocates the whole payload, decodes it into a staging store, and swaps it in under a cut. With the AOF on, the replica then checkpoints ([PERSISTENCE.md, "A full sync rebases the log"](../PERSISTENCE.md#a-full-sync-rebases-the-log)).
- **BACKUP.** `run_backup` in [`src/commands/backup.rs`](../../src/commands/backup.rs) builds its base image with `into_image_as`.

### 1.8 Memory, locks and exit

- **Memory accounting.** The global allocator, `memory_use::Counting`, counts every allocation. `counted()` is what `maxmemory` is compared against ([`src/memory_use.rs`](../../src/memory_use.rs)).
- **Data-directory lock.** `lock_data_dir` takes an exclusive `flock`, but logs a warning and continues without it if the lock cannot be opened or taken (`src/main.rs`).
- **Exit.** After the final save, the process exits without draining its workers (`run_uring`; `shutdown::Final::run` in [`src/shutdown.rs`](../../src/shutdown.rs)).

### 1.9 Performance tooling

- **`scripts/perf/run.sh`** ([`scripts/perf/run.sh`](../../scripts/perf/run.sh)) measures callgrind instructions per command, with `MODEL=uring|tokio`.
  - On io_uring, whole-server counts move between runs of one binary, so the `-EXEC` rows are the stable figure.
  - It does not see cache misses or kernel time.
- **Regression suite 60** ([`60-instruction-counts.py`](../../benchmarks/1.3.0/regressions/suites/60-instruction-counts.py)) runs Tokio only and gates at 3%. The design does not adopt that threshold.

## 2. Files, segment format and direct I/O

### 2.1 Directories and files

| Path | Contents | Kept until |
| --- | --- | --- |
| `<tier>/identity` | Tier id (16 bytes), record-hash seed (8 bytes), segment-number limit (u64, exclusive), format version, CRC32C | For the life of the tier. Written under a temporary name, synced and renamed into place, and its directory synced, before the first segment exists, and again each time the limit is raised by 1,024. The tier id and seed never change (Accepted) |
| `<tier>/seg-<number>.dat` | Segment header and record batches | No slot points into it, no pin is held, and compaction does not hold it; then the tier unlinks it. Other links keep the file |
| `<tier>/capture-<number>.tmp/`, `<tier>/snap-<number>/` | A capture's directory, and a snapshot's. One hard link per segment the capture named; a snapshot's directory also holds its manifest | A snapshot's: until the engine reports a later checkpoint installed (`installed`, design §10.4). A full sync's or backup's: until it ends, and at start |
| Manifest (in a snapshot's directory) | Tier id, seed, format, the snapshot's number, its highest extent id, each segment the snapshot names with its number and its logical end, CRC32C (§2.1.1) | With its directory |
| Spill file (engine, data directory) | The capture's resolved locations, 12 bytes a key on disk | Unnamed, so it goes when the capture ends |

- Names come from numbers, never from user input (Proposed). Captures and snapshots take theirs from the same limit as segments, so a snapshot's number is higher than that of any published before, after a start too. A snapshot gets its own number when it is published, one at a time.
- A capture's directory is made with its first link, or when it is published: taking the turn waits for no disk.
- A capture directory has a temporary name until a snapshot's is renamed into place (§7.2), and a new or reused segment file has one until its header is synced (§3.2).
- Capture directories are inside the tier directory, because hard links cannot cross filesystems (Proposed).
- A start that finds segments but no identity file refuses to load rather than draw a new seed (Accepted).
- **A segment's logical end** in the manifest is the end of its synced records when the snapshot was taken (Accepted). It is not the file's length: records appended after the capture lie past it in the same file, and a reused file can be longer (§2.4).

#### 2.1.1 Manifest

`<tier>/snap-<number>/manifest`, little-endian:

| Field | Bytes |
| --- | ---: |
| Magic `KIVMAN01` | 8 |
| Format version (u32) | 4 |
| Number of segments (u32) | 4 |
| Tier id | 16 |
| Record-hash seed (u64) | 8 |
| The snapshot's number (u64) | 8 |
| The highest extent id it names (u32), 0 for none; reserved zero (u32) | 8 |
| For each segment, from the lowest number: its number (u64), its logical end (u32), reserved zero (u32) | 16 each |
| CRC32C over everything before it | 4 |

A start checks all of it against the identity file and the directory's name. It is read whole, 16 bytes a segment, unless it is longer than one with every number below the identity file's limit. `bind` refuses an id above the highest one, before the extent table grows for it.

### 2.2 Segment header

| Field | Bytes |
| --- | ---: |
| Magic `KIVSEG02` | 8 |
| Format version, header flags (u16 each) | 4 |
| Header region size, append alignment (u32 each) | 8 |
| Segment number (u64) | 8 |
| Tier id | 16 |
| Reserved zero | 16 |
| CRC32C over preceding 60 bytes | 4 |
| Zero padding to header region size | variable |

- The header region is aligned, and at least 64 bytes. Data begins at the declared header region size.
- The header does not give the segment's length, so segments may differ in it (§2.4).
- The alignment recorded at creation may differ from current filesystem requirements. Opening for direct reads must verify compatibility, or require an explicit supported migration or backend choice. Offsets are never silently reinterpreted.
- A file reused for a new segment gets a new header, with its new number, before any record is written into it and before it takes its new name (§3.2).

### 2.3 Record

| Field | Bytes |
| --- | ---: |
| Magic `KVR2` | 4 |
| Version (u8), kind (u8), flags (u16) | 4 |
| Database identity (u16), reserved zero (u16) | 4 |
| Record hash of the key (u64) | 8 |
| Extent id the record was appended under (u32) | 4 |
| Payload length (u32) | 4 |
| Payload | payload length |
| CRC32C of the segment number, header and payload | 4 |

Total record bytes = 32 + payload length, before batch padding: 1,056 bytes for a 1 KiB value.

**Checksum input.** The segment's number as a little-endian u64, which is not stored in the record, then the record from its magic to the end of its payload; the CRC field is not part of its own input. That the number is covered is Accepted; this encoding is Proposed. A record left in a reused file by the segment before fails the check, even with the same key, database, length and offset, because no file gets a segment number it had before (design §2). It can still pass by chance, with the probability of a 32-bit collision.

**Validation.**
- Before returning bytes, check the magic, version, flags, reserved fields, the payload length against the length the entry holds, the exact record length, and the CRC32C, computed with the number of the segment the location names.
- Refuse a record that crosses its segment's logical end (§2.4).
- Compaction checks a source record with its victim's number, and writes the copy with a CRC computed for the destination segment.
- Check the record hash and database identity against what the entry expects: the record identity of an extended entry, otherwise the hash of the entry's own key and its database's identity (Accepted). A mismatch is `InvalidData`.
- Validate every addition, conversion, offset range and length against configured maxima before allocating.
- The extent id field tells compaction which slot to compare (§6.4). Reads and recovery do not rely on it: ids are reused, and what names a record is its location.
- The kind byte is opaque to the module.

### 2.4 Batches

- Records are packed within an aligned append batch. They can cross blocks, but not segments.
- A batch starts and ends on an append-alignment boundary. Padding is zero, and is not part of any record's length.
- A single large record uses an aligned batch if it fits in a segment. One that does not gets a segment of its own (Requirement, step 3, design §4.1); until then it is refused before admission, with `InvalidInput`.
- That segment is its header region, the one record, and zeros up to the append alignment. With 4 KiB for the region and the alignment, a 512 MB payload (536,870,912 bytes) takes 536,879,104 bytes. Offsets and ends are u32, so the longest payload is then 4,294,959,072 bytes.
- Never append into an already written alignment block.
- There is no per-record 4 KiB padding by default. A low-volume group can still waste a block, so measure physical amplification at realistic batch sizes.
- No metadata lists records. The manifest gives each segment's logical end; after a restart, reads, strict mode and compaction stop at that end, never at the file's length, and a record that crosses it is refused (Accepted). A segment from before a restart is never appended to again: a fresh segment is started.
- The segment table keeps each segment's end in memory: the manifest's end for segments from before the restart, and the written end for segments of this run, which for the active one is its live append position (Proposed).
- It also keeps each segment's synced end: the end of the last batch that a sync covered, with every batch before it. Records do not cross batches, so a record is synced when it starts before that end, and no length is needed to tell (design §7.2).
- Segment size and batch size are set from native measurements (Gate).

### 2.5 Direct I/O rules

**Alignment.**
- Query per-file requirements with `statx` and `STATX_DIOALIGN`, including read-specific alignment when available.
- Use platform constants, checked alignment arithmetic, and explicitly aligned buffers. Ordinary `Vec<u8>` alignment is not sufficient.
- Probe and validate the filesystem and backend on open. If alignment is unknown, use a verified platform-specific fallback, or reject direct mode.

**Reading a record at offset `o` with length `n`:**
1. Align the start down and the end up to the read requirement.
2. Read into an aligned buffer.
3. Slice `[o, o+n)`, validate the record, and return only the value bytes.

Append alignment is a checked common multiple of the read and write requirements.

**Other rules.**
- Metadata may use buffered I/O on separate files. Overlapping buffered and direct data I/O needs an explicit coherence protocol.
- Handle EINTR, and short or zero reads and writes, explicitly. Direct-I/O retries keep alignment, or fail or quarantine.
- File handles are bounded, and handles used by in-flight operations are kept (§5). Every segment in use has its file open, so a tier has as many as `maxdisk` has segments, and 32 for the rest. The segments of a start that are shorter than a new one count beside those that `maxdisk` still has room for. They are kept apart from those of clients: the open-file limit is raised for them, or `maxclients` is lowered to what fits beside them, and a start that leaves no room for a client fails with an error that says so. A load that goes past `maxdisk` can need more: an `append` that cannot make its segment then fails, and the value stays in memory.

## 3. Lifecycles

### 3.1 Extent ids and slots (Accepted)

```text
 Free --append: id taken before writing--> In flight (the slot holds its location)
   ^                                            |                         |
   |                                     install (engine)         never installed
   |                                            v                         |
   |                                          Named  <-- RENAME, MOVE,    |
   |                                            |        TTL rebuilds     |
   |                                     release (once)                   |
   |                                            v                         |
   +----- no capture holds the turn ------- Released <--------------------+
   |                                            |
   |                                     a capture holds the turn
   |                                            v
   +------- sweep, chunk by chunk ---------- Marked (keeps its location)
```

- `release` is called once per record, when no entry names it. A held block let go of by its last holder never calls it.
- A record in flight is installed only once it is synced. If its sync fails, it takes the never-installed path (Accepted, design §7.2, §7.3). It is not released before a `durable` call that names it has answered (Accepted, #1258).
- Compaction may move the slot of a record in flight or named; the id stays (§6.4).
- An id is marked only while a capture holds the turn, from before its freeze until its resolution ends. The sweep after resolution frees every marked slot, and the next capture waits for it. A release takes its chunk's lock, then its slot's lock, to mark or free the slot, and the sweep starts only after marking is cleared (the locks are Accepted, design §2; the order against marking is in design §5). Under that contract no mark is left behind a finished sweep, which Loom's models show for the orders they run.
- Free ids sit on per-chunk lists threaded through their own slots. A release allocates nothing.
- Every change to a slot's 8 bytes happens under its slot lock; freeing an id, taking one or moving its slot also holds its chunk's lock first (Accepted, design §2).
- The table grows only in `append`, which refuses (`OutOfMemory`) when no id can be had; the value then stays in memory. Top chunks whose ids are all free are returned in the background, but for the lowest of them (design §5).
- At restart every id is free until `bind` names it, and `bind` allocates the chunks the snapshot's ids need. The snapshot lists its keys on disk first, so every id is bound before the first `append`; `bound()` then frees the ids not bound, unlinks what the crash left behind (§6.2) and allows appends (Accepted). `started()` ends the start (§6.3). On a running replica, `loading()` and `started()` bracket the load of a full sync (§8.3).

### 3.2 Segments and files

```text
 Active (appending) -> Sealed -> Synced -> Compacting (index held while copying)
                                    |
              no slot points into it, no pin, compaction done
                                    |
                  +-----------------+------------------+
                  |                                    |
    only the module's link left:            unlinked by the tier; the file
    reused under a new number               goes when no other link is left
    and header -> Active
```

- A segment is kept while any slot points into it (records in flight included), any pin is held, or compaction holds it (Accepted).
- When the tier unlinks it, snapshot and capture directories that link it keep the file. Its space counts once, under its holders (§8.3).
- The segment of one long record takes no other record and is never reused (Accepted, step 3, design §4.1). It goes under the same conditions as any other.
- A reused file takes a new number. Numbers never repeat, across restarts too: one is used only while it is below the identity file's durable limit (Accepted, design §2).
- A failed write or a failed sync seals the segment, and nothing more is appended to it (Proposed). After a failed sync `append` is refused, and the module goes on in a new segment with the retry (Accepted, design §7.3). Compaction may empty the sealed one like any other, up to its synced end (Accepted, design §7.3).
- A new or reused file is written under a temporary name and renamed to its segment name only after its header is synced (Proposed). The tier directory is synced after that, and no record in the file counts as synced before (Accepted, #1258). If a step fails, also by a panic, there is no segment; a file that cannot be removed then counts against `maxdisk` until it is (§8.3). After a crash, a file with a segment name that the loaded snapshot does not link is unlinked at `bound()`, never reused, whatever its header says (Accepted).

**A segment in a file that was used before (implemented).** The thread that removes the files of empty segments keeps up to two of them (design §7.2), under their old names. Whoever makes the next segment takes one before it makes a new file:
1. The file gets the temporary name of the new number. A file with a segment's name therefore has that segment's header at every moment.
2. The new header is written over the old one, with zeros to the end of its region, and synced.
3. The file gets its segment name, and the tier directory is synced.

What is after the header stays until it is written over. It is no record of the new segment: reads stop at the end of what this one has, and the checksum of a record covers its segment's number, so that one left from before fails even where a write was not kept (§2.3). If a step fails, also by a panic, the file is unlinked, under whichever name it has. If it cannot be, it counts until it is gone, as above. A start finds the kept files as leftovers and unlinks them.

A loss of power can bring back the directory of a snapshot that was removed, with a link to a file that has been used again since. No start loads that snapshot: it went because the dump that names a later one was in place, durably (design §10.4).

**The next segment is made ahead of time (Accepted, #1277),** so that the `append` that needs it does not wait for its two syncs. There is one at the most. The `kividb-tier` thread, which also removes the files of empty segments, starts on it when a segment comes into use. The first `append` makes its own.
- It is given to an `append` only after both syncs.
- An `append` that needs it while it is being made waits for that, and does not make a second one. One whose record fits in the segment in use does not wait.
- It counts against `maxdisk` as any segment does (§8.3). None is made where an `append` could not make one, and nothing is removed to make room for it. At the bound, the `append` that needs a segment takes it.
- When it cannot be made, the `append` that needs a segment makes it at once, and gives only its own error. The thread tries again after 100 ms, and doubles the delay with each failure up to 60 s, since each try uses up a number (the delays are Proposed). Files of empty segments are removed meanwhile. A segment that comes into use ends the delay.
- While a file is left that could not be removed after a segment was not made, no other is made ahead of time, so these tries leave one at the most. It counts as a segment until it is gone (§8.3), and an `append` at the bound tries to remove it first.
- **The one exception (Accepted): such a file can be why an `append` is refused.** If it still cannot be removed, the `append` at the bound gets `StorageFull`, where without preparation it might have made its segment. To let it through would take the tier past `maxdisk`.
- Should the thread end in a panic, whoever waits is woken. From then on every `append` that needs a segment makes it, and files of empty segments are removed by an `append` at the bound.

### 3.3 Captures (Accepted)

```text
 capture(kind): wait for the previous sweep, take the turn
   -> engine: cut, freeze (keys on disk frozen as entries)
   -> Resolving: resolve(id) for each frozen id: pin, link once per segment, unpin; location to the spill file
   -> resolved(): Sweeping (marked slots freed chunk by chunk) -> the turn passes on
   -> Streaming: a checkpoint writes locations; a full sync or backup reads through its links
   -> publish() for a checkpoint; the others end when they are dropped
   -> a published checkpoint: engine installs the dump -> installed(snapshot): the snapshot directories before it go
```

| Outcome | What happens to the capture's directory |
| --- | --- |
| Published (checkpoint) | Kept, and so is every snapshot directory before it. Those go at `installed(snapshot)`, which the engine calls once the dump that names this one is renamed into place and its data directory synced, without an error |
| Published, but the engine's installation fails or is cut short | Kept, with every directory before it, until a later checkpoint is installed. `installed` is not called for it |
| Failed (checkpoint), before the directory's rename | Links dropped and its own directory removed. Every earlier snapshot stays |
| Unknown (checkpoint) | It and every directory before it stay, with all their links, until a later checkpoint is installed. A start that loads one of them removes none |
| Ended (full sync, backup) | Removed |
| Cancelled | While resolving: links dropped and resolution ended, sweep included. While streaming: links dropped |

## 4. Execution contexts

How each context behaves today (§1.3, §1.4), what the engine design does with a key on disk, and what the disk module offers it.

| Context | Today | With a key on disk (engine design) | What the module offers |
| --- | --- | --- | --- |
| Client command, io_uring worker | Can wait on its connection; deferred offload available | Parked, promoted, run again | `read`, completed on the module's threads or the worker's ring (Pending, design §6.2) |
| Client command, Tokio (including TLS) | Can wait; deferred re-runs not available | Parked, promoted, run again | `read` through the positional backend |
| Lua scripts and functions | Cannot wait. Many take the command gate alone. Keys may be found at run time | Declared keys promoted first and pinned. Undeclared keys read in place, admitted within `tier-read-timeout` and counted, or refused with `tier-undeclared-key-reads no` | `read` before the script; `read_now` for undeclared keys |
| MULTI/EXEC | Cannot wait. Takes the command gate alone, and holds the write gate for the whole transaction | Keys promoted first and pinned. `RENAME`, `RENAMENX` and `MOVE` leave their source on disk (key-spec flag) unless a later command names the destination; a value still met on disk is read in place, bounded and counted | `read` before `EXEC`; `read_now` for values still met |
| Multi-key writes (RENAME, COPY, BITOP and others; not MSET/MSETNX) | Take the command gate alone | `RENAME`, `RENAMENX` and `MOVE`: entry changes only, no I/O. `COPY` and the rest promote first, like any command that wants a value | Nothing for entry changes; `read` for promotions |
| Replica application | Cannot wait; same gate rules as clients | Promotes in place. A write that replaces a value does not read | `read_now` |
| AOF replay and snapshot load at startup | Replay runs as the replica applier does; no clients are served | Replay promotes in place; loaders demote as they go | `read_now`, `append`, `recover` and `bind` |
| Disk work (compaction, capture resolution, streaming full-sync and backup reads) | New | — | The background lane |

`read_now` always runs on the positional backend, with no shard lock held (Proposed).

## 5. Operation ownership and cancellation

The guarantees are in design §6.4. This section gives each resource and each cancellation state separately.

| Resource | Acquired | Owned while in flight by | Released when |
| --- | --- | --- | --- |
| Aligned buffer and its memory charge | At admission, before submission | The operation's retained data: inside tokio-uring for a worker-ring adapter, the module's operation record for module threads, the pool job for the positional backend | On delivery, the value bytes and their charge move into the `ReadResult` and the rest is freed. On abandonment, when the backend discards the terminal operation |
| Admission permit, with the read's bytes | At admission | The operation's retained data | Terminal state, before the result is delivered |
| Segment pin | Taken by `pin` at the lookup, under the slot's lock | The operation | Terminal state. The segment is not reclaimed while it is held |
| File handle | From the segment handle table | The operation (with a worker-ring adapter, a tokio-uring read keeps its descriptor until completion) | Terminal state. Space counts as reclaimed only after the last handle closes |
| Completion delivery | At admission | The ticket (single owner) | The ticket takes the result, or is dropped. If dropped, the backend discards the result exactly once |
| Returned value | At delivery | The `ReadResult` | Dropped, or transferred into separately charged engine ownership |

**Worker-ring adapter bundle** (if that form is chosen, design §6.2).
- **Normal completion.** tokio-uring returns the buffer. The adapter validates it, moves the payload and its charge into the `ReadResult`, and releases the permit and pin.
- **Abandonment.** tokio-uring drops the whole bundle when the completion arrives, which releases everything.

| State | Cancellation behaviour |
| --- | --- |
| Waiting for admission | Holds its pin and nothing else. At its deadline it fails with `WouldBlock` and drops the pin |
| Refused, since too many wait already | Never waits. It drops its pin and fails with `WouldBlock` before the call returns, and is counted (design §6.3) |
| Admitted, not submitted | Marked skipped. The backend dequeues it without submitting, which makes it terminal, and releases its resources then. No disk reservation if none was made yet |
| Submitted | Abandon delivery only. Every resource stays with the operation until it is terminal |
| Completed, not delivered | Its permit and pin are released already. The single owner discards the result. No double completion |
| Delivered | The caller owns the result and its charge until it is dropped or explicitly transferred |

## 6. Crash cases and recovery detail

### 6.1 Crash points

| Crash / failure point | Recovery outcome |
| --- | --- |
| Before the identity file is renamed and its directory synced | No segment exists yet; the start makes the tier again |
| While the segment-number limit is raised, before the directory sync completes | The start finds the old limit or the new one. No number at or above the old limit was used, so either is safe |
| After the limit is raised, before a segment uses it | The start numbers from the new limit; the numbers below it that were not used are skipped |
| During a start, after `bound()` unlinked the leftovers | The next start loads the same snapshot again, which names none of them |
| An unlink fails at `bound()` | The start goes on. The module logs it and tries again with a growing delay, and at the next start; until the file is gone it counts against `maxdisk` and shows in `INFO` (§6.2) |
| Free space is down to the reserve during a start | Demotion stops. If the start needs more, it fails with an error that says so, and every file the snapshot and the AOF need is kept |
| A replica crashes, or its primary goes away, while it loads a full sync | The replica's last snapshot, whose files are kept, is the recovery base. With the AOF on, a restart replays the AOF that goes on from it, writes logged after the snapshot included; with it off, the restart returns the snapshot. No snapshot names the new dataset's records, and segments the last snapshot does not name are unlinked at `bound()` |
| A replica's full sync fails, a lack of filesystem space for both datasets included | The error says so. The last snapshot and its files are kept, and `started()` ends the load |
| After a full sync is loaded, before a checkpoint of the new dataset is installed | Until the new dump is renamed into place, the last snapshot is the recovery base, with the AOF that goes on from it if the AOF is on. After the rename and until the checkpoint is installed, a start may load either snapshot. Both stay, each with its links and the AOF that goes with it. If that checkpoint fails, the replica's AOF does not match its dataset until a later one succeeds, as today ([ERRORS.md](../ERRORS.md)) |
| During an append or its sync, or after the sync and before the entry is installed | No entry names the record; it is free space after the restart. With the AOF on, the key comes back from the snapshot and the AOF. With it off, the key is as of the last save: one created since does not come back |
| After a failed sync, before one on a new segment succeeds | No entry names a record the failed sync covered, and the loaded snapshot names only synced records. The keys come back as in the row above |
| After a demotion installed, before the next checkpoint | The loaded snapshot does not name the record, which is free space. The key comes back as in the first of the two rows above, by whether the AOF is on |
| During resolution | The capture's directory has a temporary name and is not published; it is removed at start |
| Publication, before step 3 completes | Links may be lost, and the directory was not renamed. The previous snapshot is the base; the temporary directory is removed at start |
| After step 3, before the rename | Same: not published |
| After the rename, before step 5 completes, or step 5's sync failed | Unknown outcome. A start may find either snapshot; both directories stay with all their links until a later checkpoint is installed, whichever one a start loads |
| After directory publication (step 5), before the engine's installation is durable | A start may load either snapshot, by the engine's interrupted-checkpoint rules. Both directories stay until a later checkpoint is installed |
| The process is killed after the dump's rename and before its sync, a start loads the new snapshot from the page cache, and power fails after that | The next start may find the dump before it. The start in between removed no snapshot directory, so whichever dump is found has its directory, links and AOF. The tier directory can be on another filesystem than the dump, so the order of the two does not help |
| A checkpoint fails at any step | No snapshot directory is removed, and `installed` is not called. The snapshots a start might find, and their AOF, stay |
| After the engine's installation is durable | The new snapshot is the base. The directories before it go at `installed`. If a crash comes first, the start cannot tell that the installation was durable, so it keeps them until a later checkpoint is installed |
| Compaction, after its copies are synced, before any slot moves | Slots still point at the originals; the copies are free space |
| Compaction, after slots move, before the victim is unlinked | The loaded snapshot names whatever it named; slots after the restart come from it, and the victim is free space unless a snapshot links it |
| A round at the bound (§6.4), before its checkpoint is installed | A start loads a snapshot that names the victims' records, or, if the round's own was already published, possibly the one that names the copies. Each has its files through its own links. Copies the loaded snapshot does not name are unlinked at `bound()` |
| A round's checkpoint fails | The victims stay, linked by the snapshots before it. No further output is started until a checkpoint succeeds. If its directory was already renamed into place, its manifest stays and counts too (§8.3) |
| A segment file holds bytes past the manifest's end (records appended after the snapshot, or a reused file's older bytes) | Not records: reads, strict mode and compaction stop at the end |
| A directory or segment the loaded snapshot names is missing, or a segment's header is damaged or does not match, or its file is shorter than its end | The load fails with an error that names it; never an older snapshot, never an empty store |
| A record the loaded snapshot names is damaged | A normal load reads no record, so it succeeds. The first read of the record finds the damage (`InvalidData`, `-IOERR` to a client); compaction, a full sync or a backup can meet it first (§6.4, §7.3). Until then nothing reports it. In strict mode the load finds it and fails (Proposed) |

A failed sync is in §11 and design §7.3.

### 6.2 Restart cases

- **Identity.** The identity file gives the tier id, the seed and the segment-number limit. Segments without it refuse the start.
- **The snapshot's files.** Every segment the manifest lists must be linked in that snapshot's own directory, with the tier id and its number in its header. A link anywhere else does not count.
- **Numbering (Accepted).** A start numbers from the identity file's limit, never from the manifest or the files present. The limit is exclusive, so the start raises it, durably, before it makes its first segment. A number at or above the limit found, in the manifest or on a segment file, refuses the load.
  - Example: the limit is 1,024, the last manifest names segments up to 10, and segment 11 was made after it. The server crashes, and the start unlinks 11. However many crashes follow, the next segment is numbered 1,024 or above, never 11.
  - Freed blocks of an old segment that show through in a new one after a lost write therefore fail the CRC, which covers the segment's number.
  - A restart skips at most 1,024 numbers.
- **Old segments** are never appended to again; a fresh segment is created before any append.
- **Directories.** Those of full syncs and backups, and any capture directory never renamed into place, are removed at start. Every other snapshot directory stays, with its manifest and links, whichever one is loaded (Accepted). With two candidates (an unknown outcome, or a published directory whose installation was cut short) and the AOF on, the engine requests a checkpoint after `started()`; with the AOF off, the older one stays until the next save. They go when a later checkpoint is installed, and `INFO` shows what they hold until then.
- **Leftovers (Accepted).** At `bound()`, before the AOF is replayed, every segment and temporary file in the tier directory that the loaded snapshot does not name is unlinked, never reused for a new segment. No `append` has run yet, so no segment of this run is among them. Files the loaded snapshot names stay, and links in other directories are not touched, so another snapshot that may still be found keeps every file it names. Dead records inside named segments are left to compaction.
  - The segment that was made ahead of time and not used (§3.2) is one of them, after a clean stop too. Its number, which is below the durable limit, is not used again.
  - An unlink that fails does not fail the start (Accepted). The module owns the cleanup: it logs the failure and tries again with a growing delay, and at the next start. A file that is already gone counts as removed.
  - Until it is gone, the file counts against `maxdisk` and shows in `INFO`. Its number and name are never used again.
- **Unknown files.** Any file outside the tier's naming is unknown. Opening the store refuses it, and the store never deletes it. A file with a segment name that the loaded snapshot does not link is the tier's own leftover and is unlinked in the same way, whatever its header says (Accepted). `lost+found` at the tier directory's root, which ext4 creates there, is allowed: the store neither reads, enters nor removes it, and any other unexpected name still refuses the start (Accepted).
- **No racing.** Discovery and cleanup never race another process.

### 6.3 Disk-side recovery steps

1. **Open.** Take the directory lock. Read and check the identity file, which gives the segment-number limit. Validate the configured limits. Fresh creation is explicit.
2. **Recover.** Read the manifest of the snapshot the engine loads, in bounded chunks. Check that each listed segment is linked in that snapshot's directory, matches the tier id and its number, and is at least as long as the end the manifest gives it (Proposed). Refuse a number at or above the limit, in the manifest or on a segment file (Accepted). Fail with the name of anything missing.
3. **Bind.** For each key on disk, which the snapshot lists before any value, `bind(id, location, len)`: the segment must be in the manifest and the location before the end it gives. Nothing is read.
4. **Bound.** `bound()` frees the ids that were not bound and unlinks the leftovers (§6.2), and `append` is allowed from here on.
5. **Validate.** Every read checks the checksum, with its segment's number, the record identity and the segment's end. A normal load therefore does not detect a damaged record. Strict mode reads every named record at start, through fixed scratch buffers, and fails the load on a damaged one (Proposed). It costs I/O and time, not resident payload RAM.
6. **Engine recovery.** As in design §8.1: the engine replays its AOF, promoting in place and demoting as memory fills. Demotion may pass `maxdisk` until step 7 (§8.3).
7. **Started.** Once the AOF is replayed and before the first client is served, the engine calls `started()`, and `maxdisk` bounds `append` from here on (Accepted). A new, empty tier gets the same call. If the start found two candidate snapshots and the AOF is on, the engine then requests a checkpoint (Accepted).
8. **Failure.** If recovery fails, release in-memory staging, but keep every file the snapshot and the AOF need. If the start needs more disk space than the filesystem has above the reserve, the error says so (Accepted). No retry needs the leftovers that `bound()` unlinks.

**Budget components:**
- the extent table: 8 bytes a bound id, in chunks of 65,536;
- segment descriptors;
- manifest reading, in bounded chunks;
- recovery scratch and concurrent I/O.

All of it counts against `maxmemory`; there is no separate metadata cap.

### 6.4 Compaction rules

- **Candidates** are sealed segments, ranked by dead/live ratio and reclaim benefit (Proposed). In normal operation they are files only the tier links. A segment sealed by a failed sync is one like any other (Accepted, design §7.3). The segment of one long record is never one (Accepted, design §4.1).
- **At the bound, with the AOF on (Accepted, design §9.1).** Compaction works in rounds. Candidates are the sparsest segments, those a snapshot links included; a segment that a full sync or a backup links is not one. A round fills as many outputs as fit in the room (§8.3), and may leave a victim partly emptied. It then waits for a checkpoint whose cut comes after its moves. The emptied victims go once that checkpoint is installed and nothing pins them. If it fails, no further output is started until one succeeds. Rounds stop under the bound less the reserve, or when the candidates' dead records add up to less than one segment.
- **At the bound, with the AOF off (Accepted).** Candidates are only files that nothing but the tier links.
- **Hold.** A victim's segment index is not reused while compaction holds it (Accepted).
- **Copy.** Records are read up to the victim's synced end, or for a segment from before a restart its manifest's end, and CRC-checked with its segment number; bytes past the end are not records. The extent id in each header names the slot to compare. Copies get a CRC computed for their destination segment. Corrupt live data stops compaction of that segment and is reported; the record is never dropped.
- **Sync, then move.** Copies are synced before any slot moves (Proposed). If that sync fails, no slot moves, the copies are dropped, and compaction stops (design §7.3). Under the slot's lock the whole slot is compared with the exact location copied from (segment and offset, unmarked); it moves only if equal. Otherwise the copy is dropped (Accepted).
- **Old readers.** A reader that pinned the old location completes against the old bytes.
- **Let go.** The tier unlinks the victim once no slot points into it and its pin count is zero. Snapshots and captures that link it keep the file.
- **Tests:** sustained overwrites, delete and expiry churn, long-held snapshots and slow full syncs, an id reused by the same key while its old record is being copied, a release meeting the move on one slot, a reused victim file longer than its end after a restart, disk full near the reserve, abandoned reads, and rounds at the bound: a victim emptied over two outputs and over two rounds, a checkpoint already running when the moves end, and one that fails.

## 7. Mapping onto the current checkpoint

### 7.1 The current checkpoint sequence

`checkpoint_inner` in [`src/aof.rs`](../../src/aof.rs) runs in this order:

1. Take the next save number.
2. Prepare and sync the new AOF.
3. Under the write-gate cut, capture the dataset (strings are held, not copied), queue the AOF turn-over, and release the cut.
4. Move the old AOF aside as `appendonly.aof.prev`.
5. Write the snapshot to a temporary file, and sync it.
6. [`install_dump`](https://github.com/kividbio/kividb/blob/49bc2343c2f78765b15ef3d2ee1891f6fafc2a10/src/aof.rs#L3687-L3695): write `dump.kdb.gen` (save number and fingerprint), sync the directory, rename the temporary file to `dump.kdb`, then sync the directory again.
7. Remove `.prev`.

**Recovery around this sequence.**
- If the process stops between steps 4 and 6, recovery uses the old snapshot, then `.prev`, then the new AOF ([PERSISTENCE.md, "Checkpoints"](../PERSISTENCE.md#checkpoints)).
- A delta whose save number does not match the snapshot is left out or refused ([PERSISTENCE.md, "How recovery works"](../PERSISTENCE.md#how-recovery-works)).
- Cut-short temporary dumps are removed at startup.

### 7.2 Captures mapped onto it (as built; the sequence is the engine's)

With the local snapshot as the recovery base:
- **Before step 3's cut,** with `CHECKPOINT_LOCK` held, the engine calls `capture`, which waits for the previous capture's sweep and takes the turn. Whether steps 1 and 2 come before or after this is the engine's choice.
- **At step 3,** under the cut, the engine freezes the dataset; keys on disk are frozen as their entries. No I/O.
- **After the cut,** the engine calls `resolve` for each frozen id and writes each location to the spill file, then `resolved`, which runs the sweep and passes the turn on.
- **Before step 5,** the engine marks the save in `dump.kdb.saving`, synced, if it has values on disk, and the module publishes the directory: files and directory synced, renamed into place, parent synced (design §10.4). The records it names are synced already. So the snapshot is there before anything names it.
- **During step 5,** the snapshot's temporary file takes its locations from the spill file. Nothing is read for keys on disk.
- **Before step 6,** the mark is written again with the snapshot's number and the temporary file's name. That name is gone once the dump is in place, so a start knows from the mark whether the save got as far (engine design, "Persistence, restart, replication").
- **After step 6's final directory sync** returns without an error, the checkpoint is installed, and the engine calls `installed(snapshot)`, which removes the snapshot directories before it; the mark goes first. Before that, the interrupted-checkpoint path can still choose an earlier snapshot. If any part of step 6 fails, the engine does not call it.
- **AOF ordering is unchanged.** The AOF that goes with an earlier snapshot stays as long as a start might find that snapshot (Accepted).

A full sync or backup takes the turn and the cut, without `CHECKPOINT_LOCK`, resolves and sweeps the same way, streams through its links, and removes its directory when it ends.

### 7.3 Capture rules

- **One at a time.** One capture resolves at a time. The turn covers the freeze, the resolution and the sweep, and the next capture waits for the sweep (Accepted).
- **From marking to the sweep.** Taking the turn sets the marking state before the cut. A release marks or frees its slot under its chunk's lock, then its slot's lock. `resolved` clears the marking state before the first chunk and passes the turn on after the last (design §5).
- **Inside a write.** A caller inside a write (a `SAVE` in a `MULTI`) only tries the turn, and is told that a capture is in progress (Accepted).
- **Links.** A capture links each segment it names once, while that segment is pinned (Accepted). It notes the segment's synced end with the link, which is the end in the manifest: what it names was synced before its cut.
- **Room.** A file's room is shared by the segment and by every directory that links it, and comes back with the last of them. A manifest takes its room also at the bound, since its snapshot is what lets the ones before go.
- **Spill.** Every capture writes its resolved locations to its spill file, 12 bytes a key on disk, never to a list in memory (Accepted). The spill writer's bounded queue bounds the memory, and each part is checked as it is read back, as today.
- **Failure.** A failed link or spill write fails the capture, which then drops its links and ends resolution with its sweep (Proposed).
- **Streaming failure.** A failed read through a link (a damaged record, an I/O error, a deadline) ends a full sync or backup: the full sync is dropped and the replica syncs again, the backup fails, and its links are dropped. Wrong bytes are never streamed and a damaged record is never skipped (Proposed). The error names the key, so that an operator can delete or rewrite it (Accepted).
- **Cancellation.** While resolving: links dropped, resolution ended, sweep included. While streaming: links dropped (Accepted).
- **Resources.** Resolution holds one segment pin at a time. The capture's links count against `maxdisk` by holder; its spill file is in the engine's data directory (§8.3).

## 8. Persistence modes and disk capacity

### 8.1 Modes

Current modes ([PERSISTENCE.md, "Settings"](../PERSISTENCE.md#settings) and ["When a write is acknowledged"](../PERSISTENCE.md#when-a-write-is-acknowledged)):

| Setting | Behaviour today |
| --- | --- |
| `appendonly yes`, `appendfsync everysec` (default) | With the default `aof-ack-after-write yes`, a reply waits until its record is written to the file, at most 5 s; the file is synced once a second |
| `appendonly yes`, `appendfsync always` | A reply waits for the sync; replies share syncs; a failed write or sync stops the server |
| `appendfsync no` | Treated as `everysec`, with a warning |
| `appendonly no` | Writes are accepted; snapshots only from SAVE, BGSAVE and the final save at shutdown (`save` points have no effect) |

### 8.2 Snapshot lifetime, by mode

- **AOF on.** A new snapshot directory at each checkpoint (`SAVE`, `BGSAVE`, `BGREWRITEAOF`, automatic growth, shutdown, after a replica's full sync, and when the AOF is enabled at runtime). Once one is installed, the directories before it go. A checkpoint that fails removes none, and a start that finds two candidates keeps both and has a checkpoint requested after `started()`.
- **AOF off.** The last save's directory stays, with every file it links, until the next save, which may never come. So does an older candidate that a start found beside it. Records demoted after it are named by no snapshot: after a crash they are free space, and keys come back as of the last save, as they do today.
- **Replica full sync with the AOF off.** The replica does not checkpoint after loading. The old snapshot's directory stays next to the new dataset's records, so both datasets' files stay on disk until the next save. No checkpoint is requested to free them (§8.3).

### 8.3 Disk and memory accounting

**What `maxdisk` counts (Accepted).** Every segment file, once however many directories link it. `INFO` shows bytes by holder:
- files the tier links;
- files only snapshots link: the published one, an older base still needed, every candidate of an unknown outcome;
- files full syncs and backups link while they stream;
- files that reads and compaction pin;
- compaction's output, from its first byte, and manifests;
- leftovers whose unlink failed, until they are gone (§6.2), also that of a segment that could not be made.

A file with several holders is shown under the first in that list (Proposed). The compaction target applies to files only the tier links.

**Sizes.** `maxdisk` is compared with the sum of the files' own lengths, each at the most the file may grow to, and not with a number of files times the segment size (Accepted, #1277). So far every segment has the normal size. From step 3 on, the segment of one long record counts at its own length, before any of it is written (Accepted, design §4.1). `stats()` gives the files' lengths instead, which are smaller while segments fill. Neither is the live bytes, which count payloads only, nor the blocks the filesystem has allocated.

**From before a file is made until it is gone (Proposed).**
- The room for a file is taken in one step before the file is made, or not at all. So the files that exist and those being made never pass `maxdisk` together, however many are made at once.
- It then goes with the file, and is never counted a second time: to the segment, also one made ahead of time (§3.2), or, when the segment was not made and its file could not be removed, to that file. Such a file keeps all the room that was taken for it, though it is shorter.
- It is given back once the file is unlinked and closed, or as soon as making it failed and left no file, also by a panic. An `append` that waited for that segment finds the room free.
- An unlink that fails, also by a panic, gives nothing back. It is tried again.

**The reserve (Accepted).** Demotion stops short of `maxdisk` by a segment and a manifest, so that compaction and the next checkpoint's publication still have room. No segment is made ahead of time (§3.2) when only the reserve is left (Accepted, #1277; from step 3 on).

**A start (Accepted).** No checkpoint can publish during a start (snapshot, then AOF). Until `started()`, the reserve is kept on the filesystem instead of under `maxdisk`: demotion may pass `maxdisk`, which is logged, and stops when free space is down to the reserve. The files are counted as always.

**A replica's full-sync load (Accepted)** follows the rules of a start, from `loading()` to `started()`, which also ends a load that fails.
- The replica's last snapshot, and the files it links, stay until a checkpoint of the new dataset is installed, so the disk can hold both datasets for a time.
- If the filesystem has no room for both above the reserve, the full sync fails with an error that says so, and the last snapshot is kept.
- `RESTORE` and slot import keep the `maxdisk` bound.

**After a start or a full-sync load that ended above `maxdisk` (Accepted).**
- Nothing is demoted until the tier is under `maxdisk` less the reserve.
- With the AOF on, the engine requests a checkpoint first, and the tier then reclaims in rounds (§6.4). With it off, none is requested, the last save's files stay until the next save, and compaction takes only files that nothing but the tier links.
- In both cases compaction's output has to fit under what the tier held at `started()` plus the reserve.
- Until the next `loading()`, the tier never holds more than it did at `started()` plus the reserve: one output segment and one manifest. A new `loading()` starts another load under the filesystem's limit, and the guarantee applies afresh from the `started()` that ends it. This is the accepted design's guarantee, not a verified result (I25). Failed checkpoints, and files that a snapshot, full sync, backup or read still holds, can delay the return under the bound (design §8.3).

**The room of a round (Accepted).** The bound, less what the tier holds now, less a manifest. The bound is `maxdisk`, or, while the tier is above it, what the tier held at `started()` plus the reserve. An output counts from its first byte, an emptied victim until it is gone, and a manifest as long as its snapshot directory is kept, one left by a failed checkpoint included. The reserve has space for one manifest, so the limit does not allow checkpoints to be retried without end. How retries are limited or delayed is left to step 4 (design §9.1).

**When demotion stops (Accepted).** In normal operation, space is reclaimed according to who holds it: compaction for dead records, with the AOF on in rounds that also take segments snapshots link (§6.4), and with it off only in files the tier alone links; a requested checkpoint, with the AOF on, for files only snapshots link; and for files a full sync or backup links, its end, or after `tier-capture-disk-timeout` the cancellation of the capture holding the most bytes that nothing else links. Compaction does not take segments that a full sync or a backup links. The timeout's value and the order between captures are Pending (engine), open until step 4. With the AOF off, no checkpoint is requested at the bound; the eviction policy applies, and `INFO` and the log say how much the last save holds.

**The engine's data directory** is not counted against `maxdisk`. It needs its own room for the dump, the temporary file of the next one, the AOF with any older log kept for an earlier snapshot, and spill files. A round's checkpoint writes every key there. On a filesystem shared with the tier, the free space has to cover both.

**Spill files.** They are the engine's, in its data directory: 12 bytes a key on disk for every capture. They are not counted against `maxdisk`, which bounds the tier directory (Accepted). Their memory is bounded by the spill writer's queue, and a spill write that fails, a full disk included, fails the capture.

**Memory (Accepted).** Everything the module allocates is counted by the global allocator and so against `maxmemory`. `INFO` shows the extent table's size. The table has no cap of its own: it grows only in `append`, which can refuse. Batches and read buffers are counted, and nothing refuses them. There is at most one open batch, and one closed batch for each append that is writing one and for the thread that syncs; a batch is as long as the batch size, or as its one record when that is longer. A read has one buffer of its record's length once a thread reads it, `read_now` included. The bytes admitted at once bound these buffers until their I/O is done. A read gives its bytes back then, before it is answered: answers that nobody has looked at yet, or that a caller keeps, come on top, and count against `maxmemory` like the rest. The pool of design §6.3 is not there yet.

## 9. Correctness invariants and test matrix

The design's guarantees, numbered, each with its planned test and the engine design's step:

| # | Invariant | Planned test (step) |
| --- | --- | --- |
| I1 | Records are immutable; a read returns the bytes appended or `InvalidData`, never other bytes. The CRC covers the segment's number, so a record left by an earlier segment in a reused file fails | Every-bit mutations, truncation, wrong key hash or database; a stale record with the same key, database, length and offset in a reused file after a lost write; fault injection (1) |
| I2 | A published snapshot names only synced records and links every segment it names in its own directory, durably, before its rename. Recovery reads only the snapshot; the module keeps no durable index | Crash at every publication step; a durability model that drops unsynced links (4) |
| I3 | Recovery binds exactly the location the snapshot names, in a file that snapshot's directory links. Footers, compaction copies, orphans and torn records are never selected; a missing file is an error that names it | Recovery after compaction and id reuse; links lost in a crash; missing segment (4) |
| I4 | An id is reused only once nothing can resolve it: free at once when no capture holds the turn, otherwise marked until the sweep. No mark is left behind a finished sweep, and the next capture waits for the sweep. Ids never installed follow the same rule | The reviewed model's cases; Loom release against the turn, `resolved` and each chunk's sweep (1, 4) |
| I5 | `release` is called once per record, when no entry names it, never for a rebuilt, renamed or moved entry or a let-go held block. It never allocates, blocks or does I/O | Engine contract harness; at quiescence the ids in use equal those named, in flight and marked (1) |
| I6 | Compaction moves a slot only if it still holds the exact location copied from; a victim's index is not reused while held | A stale copy after reuse by the same key; Loom: release against the move on one slot, and compare against release and reuse (3) |
| I7 | Reads pin at the lookup. A segment is reclaimed only when no slot points into it and its pin count is zero, so a reader that saw an old location completes | Loom pin against slot move; compaction races (2, 3) |
| I8 | A record is checked against the key it was written for. `RENAME`, `RENAMENX` and `MOVE` carry its identity; `COPY` promotes; `SWAPDB` moves database identities; the seed never changes | Renames across TTL changes, snapshots, `SWAPDB` and restart; `COPY` promoting; a start without the identity file refuses (1, 4) |
| I9 | Segment numbers never repeat, across restarts too: a number is used only below a limit already durable in the identity file. A file is reused only while the module holds its only link, and what a crash leaves is unlinked, never reused | Restart numbering, with a segment newer than the manifest unlinked before a second crash; a crash or failure at each step of raising the limit; a number at or above the limit refuses the load; overflow; leftovers never reused, also when their unlink failed; reuse against snapshot links (1, 4) |
| I10 | The capture turn is taken before the freeze and covers resolution and the sweep; streaming never resolves ids; cancellation in either phase drops links and ends resolution with its sweep | Overlapping checkpoints, full syncs and backups; a slow full sync while checkpoints and reuse go on; cancellation (4) |
| I11 | A snapshot directory is removed only at `installed` for a later checkpoint. Until then every snapshot a start might find keeps its directory, manifest, links and AOF; a failed checkpoint, `publish` and a start that loaded another candidate remove none | A failed sync after the directory's rename and after the dump's; restarts choosing either; repeated restarts and failed checkpoints before one is installed, with the AOF on (checkpoint requested after `started()`) and off (kept until the next save); a kill between the dump's rename and its sync, a start, then a power cut, with the engine's data directory and the tier directory on separate filesystems: the next start loads whichever dump it finds; a crash between the installation and the removal (4) |
| I12 | `maxdisk` counts each file once; after `started()` demotion stops at the reserve under `maxdisk`; before it, during a start or a replica's full-sync load, at the reserve on the filesystem, and passing `maxdisk` is logged; space is reclaimed by holder. At the bound compaction's output fits in the room of its round, and takes segments snapshots link only with the AOF on, and never one a full sync or backup links | Files counted once, a leftover whose unlink failed included; a checkpoint publishes at the bound; rounds at `maxdisk` with the AOF on, with snapshot-linked victims and the tier never above `maxdisk`; with it off, only files the tier alone links taken; segments a full sync or a backup links left out; free space down to the reserve during replay, where the start completes or fails with every needed file kept; demotion during `RESTORE` and slot import stopping at the normal bound; capture cancellation after the timeout (3, 4) |
| I13 | Outside a load the extent table allocates only in `append`, which may refuse; at a load `bind` also allocates the chunks the snapshot's ids need. All of it counts against `maxmemory` | Id exhaustion refused before writing; memory-limit tests (1, 4) |
| I14 | Operation resources are released only at terminal state, never by dropping a submitted operation's ticket; one delivery or discard | Loom bundle model; fault tests with late completion and drops in every state (2) |
| I15 | Abandoned buffers held by a backend stay charged and reported | Stalled device with the budget at its limit (2) |
| I16 | Disk recovery never loads payloads; its memory is the extent table, segment descriptors and scratch | Recovery beyond RAM under a cgroup limit (4) |
| I17 | No disk wait under a shard lock or slot lock. Under the command gate held alone, only `read_now` where the engine design allows it: a script's undeclared keys (bounded and counted) and the applier of the replica stream and AOF replay | Lock-state assertions in debug builds; joint integration (2) |
| I18 | The store never opens without its lock, and never deletes unknown files | Second-process open tests; unknown-file fixtures (1) |
| I19 | All-hot GET/SET stays within 3 instructions per command of the tier-off build, built in, disabled, and enabled without demotion | Instruction counts and native throughput (every step) |
| I20 | A failed sync is never treated as a success, and no later sync makes up for it. A `durable()` call that names a record it left unsynced fails, whenever it is made; those records are never installed, and the keys keep their values in memory. Other calls are not affected. The segment is sealed; demotion and compaction stop, and resume only once a retry succeeds: one at a time, whose sync began after the latest failure and covers bytes written after it. No checkpoint and no key already on disk depends on the failed sync | Failed-fsync injection: on one of several segments a sync round covers; while the next batch is being written; on the retry, with its growing delay; on another segment while the retry is under way; a sync of what was written before the failure, and one with nothing to write; appends at once, of which one is the retry; a retry whose record is released, and one with no room at the bound; on compaction's copies, where no slot moves; a sync of the same segment that succeeds after the failure, which acknowledges nothing the failure left unsynced; a call made after the failure, for a record synced before it, for one it left, and for both; a checkpoint taken while demotion is stopped, which succeeds (1, 2, 3, 4) |
| I21 | Corrupted location data in a snapshot is detected, with the probability its XXH3-64 part checksums give, and stops the load | Bit flips in the snapshot's location data (4) |
| I22 | After a restart, no `append` before `bound()`: every id the snapshot names is bound first, and `bound()` frees the rest and unlinks what the crash left behind, keeping every file the loaded snapshot names and every link in another directory. An unlink that fails does not fail the start | Leftovers gone before AOF replay; a crash after `bound()`; an unlink that fails at `bound()`: retried with a growing delay and at the next start, counted and shown in `INFO` until gone, and a file already gone taken as removed; loads that demote, with sparse and high ids; an append attempted before `bound()` (4) |
| I23 | Bytes past a segment's logical end are never taken for records, and a record that crosses the end is refused | A reused file longer than its end; records appended after the snapshot in a linked file; compaction after a restart reports no corruption past the end (3, 4) |
| I24 | Every change to a slot happens under its slot lock; locks are taken in the order shard, table, chunk, slot, never across I/O (Accepted by the engine side; Loom validation is a gate) | Loom: release against compaction's move, release against the sweep of its chunk, `append` against release on one free list, returning a top chunk against `append`, compaction's move and the sweep; lock-order assertions in debug builds (1, 3, 4) |
| I25 | After a start or a replica's full-sync load that ended above `maxdisk`, and until the next `loading()`, the tier never holds more than it did at `started()` plus the reserve, and demotes nothing until it is under `maxdisk` less the reserve. With the AOF on, an emptied victim goes only once a checkpoint whose cut follows its moves is installed, and a failed checkpoint starts no further output | A start, and a full-sync load, that end above `maxdisk`, with the AOF on (checkpoint requested first) and off (none requested, the last save's files kept until the next save); peak tier bytes sampled from `started()` until under the bound, with victims held by read pins and by an outgoing full sync's capture that starts meanwhile; an incoming full-sync load that starts before the tier is under the bound, with the peak measured afresh from the `started()` that ends it; segments at 60% live, of which no two complete victims fit one output; a victim emptied over two outputs and over two rounds; a checkpoint running when the moves end not taken for the round's; a round's checkpoint that fails at each step; a crash in each step of a round; several outputs in one round within the limit, emptied files counted until gone, and manifests that failed checkpoints left counted while they are kept (4) |
| I26 | A replica's last snapshot and the files it links stay until a checkpoint of the new dataset is installed. `started()` ends every full-sync load, also one that fails | The primary lost, and the replica killed, part-way through a load and while the checkpoint that follows it is running, before its dump is renamed: a restart loads the last snapshot and, with the AOF on, replays the AOF that goes on from it, so writes logged after the snapshot come back; with the AOF off it returns the snapshot alone; the replica killed after that rename and before the checkpoint is installed: a restart may load either snapshot, and both are still there, each with its links and its AOF; a filesystem without room for both datasets: the full sync fails with a clear error and the last snapshot still loads; `maxdisk` bounds demotion again after a load that succeeds and one that fails (4) |
| I27 | No entry is installed, and no slot moved to a copy, before a sync that began after the record's write and covers its segment has succeeded. `durable()` succeeds only when that holds for every record it names | The event checker and the negative controls of §11; a call that waits for a batch whose write had not returned when a round began, completed only by a later round; a call whose records are in several segments; a crash at every step from append to install, with unsynced writes dropped (1, 2, 3, 4) |
| I28 | A value that no segment of the normal size holds goes to disk in a segment of its own, which counts in full before it is written, takes no other record, and is never reused or copied. Small records do not wait for its write or its sync | Payloads of the longest that fits in a segment, one byte more, and 512 MB; one past the limit of §2.4 refused; no room for all of it, and a full device part-way, with nothing kept; its sync failing; its file kept by a pin and by a snapshot's link after the release; compaction passing over it, also after a restart; the latency of small batches while it is written (3, 4) |

### Test layers

| Layer | Required checks |
| --- | --- |
| Format / identity | Round-trip golden fixtures; invalid lengths, overflow and versions; wrong tier, key hash or database; every-bit mutations on small records; truncation and CRC; a stale record in a reused file, which only the segment number in the CRC catches; the identity file and seed; segment numbering across restarts; bit flips in location data |
| I/O ownership | Queue, byte and buffer caps; reject before reservation; short read/write, EINTR, ENOSPC; timeout and disconnect; slow result consumer; shutdown; ticket dropped in every state of §5 on both backends; charges and permits released only at terminal state; abandoned buffers stay charged and visible |
| Loom | Pin against slot move; release against compaction's move on one slot; release against the capture turn, `resolved` and the sweep of its chunk; `append` against release on one chunk's free list; returning a top chunk against `append`, compaction's move and the sweep; compaction's compare against release and reuse; completion against abandon and drop; release on any thread; the resource bundle through admit, submit, abandon, completion and drop. No stale value, early free, leak or double completion |
| Fault/crash | Kill or inject failure at every publication step, during resolution and the sweep, and at compaction's copy, move and unlink; failed fsync, rename and directory sync; unsynced links dropped; unknown outcomes kept across restarts and failed checkpoints; a power cut with the engine's data directory and the tier directory on separate filesystems; a missing segment; repeated restart; operations that complete late or never, with the budget at its limit; the commit method's negative controls (§11). Compare recovered keys and values with a reference model |
| Recovery | Payload larger than available RAM with keys and the extent table fitting, under a fixed memory or cgroup limit; exact locations bound; ids never bound free; a start without the identity file; numbering from the identity file's limit; leftovers unlinked at `bound()`, with the links of another candidate snapshot left alone; loads that demote after `bound()`, past `maxdisk` included; a start that ends above `maxdisk`, with the AOF on and off; free space down to the reserve during replay; an unlink that fails at `bound()`; `started()` on a new, empty tier; a restart after a full-sync load cut short; segment ends after a restart; `lost+found` at the root |
| Compaction | Churn to steady state, relocation/read race, release against the move, a reused victim longer than its end after a restart, held old segment, files a snapshot links, a stale copy after id reuse, insufficient reserve, rounds at and above `maxdisk` with the AOF on and off, partly emptied victims, peak tier bytes through failed checkpoints, victims a full sync or backup links left out, restart mid-copy, mid-move and mid-unlink, reclaimed bytes and write amplification |
| Captures | Overlapping kinds; the turn before the freeze; cancellation in both phases; a slow full sync while ids are reused; spill and link failures; a full sync stopped by a damaged record names its key; disk at the bound with the capture timeout |
| Integration (joint) | All-hot with the feature off and on; every command at every key position with that key demoted (the engine design's equivalence test); TTL, `COPY`, `RENAME`, `MOVE` and `SWAPDB`; every execution context in §4; Tokio and TLS clients; snapshots and AOF policies; restart; failover, full sync and backup beyond RAM; restore and downgrade |

### Crash harness

- **Isolation.** Run each test against a temporary, dedicated store. Record acknowledged operations through a separate test oracle.
- **Process kills** cover process crashes only. The page cache survives them, so they do not simulate power loss.
- **Power loss.** Add a controlled durability model that discards unsynced writes, and tests torn and reordered writes. It keeps the engine's data directory and the tier directory as separate filesystems, with no order between what each has persisted. Then validate on a dedicated Linux VM or block-device fault rig, or with equivalent controlled power-loss validation.
- **Safety.** Never run destructive fault tests on a real dataset.
- **Records.** Keep seeds, commit IDs, the exact filesystem, device and kernel, commands and result logs. Keep failing and invalid runs, with labels.
- **Mutants** break the commit method (§11), publication ordering, the removal of snapshots at `installed` only, the order of a round's moves and its checkpoint's cut, the capture turn, the mark bit and the sweep, compaction's comparison, link durability, alignment and CRC, and buffer ownership, to show the tests catch regressions.

## 10. Benchmark method

**Machine.** An idle, dedicated test machine with a real NVMe filesystem, a verified direct-I/O path, and enough disk headroom.

**Record:** kernel, CPU/NUMA, RAM/cgroup, drive and firmware, filesystem and mount options, alignment, queue depth, compiler and profile, ring/backend, and power state.

**Publish:** raw results and commands. Keep buffered separate from direct, and durable separate from unsynced. Never compare scratch writes against durable Garnet as if they were equivalent.

**A drive with a volatile write cache.** The commit method (§11) was measured only on a drive that reports no such cache. A run on a drive whose volatile write cache is enabled stays useful for tuning, and nothing waits for it. Record the device's write-cache facts separately: the cache's presence, its current setting, the kernel's write-cache policy and the flush requests counted.

**Disk microbenchmarks.**
- Random cold reads at different value sizes, alignment offsets and queue depths, on both backends.
- Sequential append, durable group commit (batch size and appends outstanding), and fsync latency.
- Slot lookup, pin and release; capture resolution and linking.
- Segment relocation, steady-state churn, restart time and bytes read.

**What to report.**
- Successful throughput, offered load, and Busy and error rates.
- p50, p95, p99 and p99.9 latency, including admission, queue and sync time.
- CPU per operation, RSS/cgroup peak and accounted memory.
- Device bytes and IOPS, disk amplification, and compaction duty cycle.

Include queue saturation and injected stalls, not just averages. Test below and above RAM with identical workloads and reproducible seeds. Repeat runs and report variability. Use a fixed duration and warmup, and explain any comparison between different success rates.

**Engine integration.**
- Measure all-hot behaviour with the feature built in, disabled, and enabled without demotion.
- Compare GET/SET instruction counts with `scripts/perf/run.sh` under `MODEL=uring` and `MODEL=tokio`, using identical profiles and commits. Use the `-EXEC` rows on io_uring (§1.9).
- Also measure native throughput and tail latency, since instruction counts miss cache misses and kernel time.
- Agree how statistical acceptance and noise are handled. Report each workload, not just a geometric mean.
- Mixed traffic: measure hot tail latency and throughput at matching cold offered load, success rate and error rate.

**Garnet comparison.**
- Agree the exact version, persistence guarantees, data model, replica policy, initial and resident set, recovery semantics, cache or direct mode, workload, memory and disk caps, and success criteria.
- Compare equivalent features, not a favourable subset, and record the limitations.
- No v1.4 parity claim until integrated acceptance.

## 11. Commit method

Pipelined group sync, into reused segments (Accepted, #1255). The contract is in design §7.2 and §7.3.

**From append to install.**
1. `append` gives the record its id and location and puts it in the current batch (§2.4).
2. The module writes the batch, also while a sync of an earlier one runs (Accepted).
3. The sync owner starts a round. It takes the batches whose writes have returned, and syncs every segment they are in (Proposed).
4. When the round's syncs have returned, each `durable()` call whose records are now all synced completes, also when the sync of another segment failed. A batch whose write had not returned when the round began waits for a later one, and so does a call that waits for that batch.
5. The engine installs the entry if the value has not changed, or releases the record (design §3.3).

A record with a segment of its own is written and synced outside the rounds, and is installed on the same condition (step 3, design §4.1).

**When a sync of the round fails,** every waiting `durable()` call that names a record of that segment past its synced end fails, also one that waits for a batch written there while the round ran. A call whose records are all in other segments, or before that end, is not affected (#1258). The rest is in design §7.3 and I20.

**The stop (the rules: Accepted, design §7.3; this form: Proposed).** Three things are kept apart:
- **The health of a segment** is its own and final. It decides what `durable()` answers, and the stop does not change it.
- **The number of failures** grows with each failed sync, and with each retry that fails before its sync. A retry notes it before its first byte is written.
- **The stop** is one for the store, with its delay and whether a retry is under way.

| While demotion | Event | Then |
| --- | --- | --- |
| Goes on | A sync fails | Stopped for 100 ms. That is known before the segment shows the failure, so whoever learns of it from `durable()` finds `append` refusing |
| Is stopped | An `append`, before the delay has passed or with a retry under way | `WouldBlock` |
| Is stopped | An `append`, after that, with no retry under way | It is the retry. The segment in use is sealed, and the record goes into another |
| Is stopped | `maxdisk` has no room for the retry's segment, and no file was tried | `StorageFull`. The next `append` is the retry, with no further delay |
| Is stopped | The retry's record is synced, and the number is the one it noted | Goes on |
| Is stopped | The same, and the number has grown | Stopped, for the delay that the later failure began |
| Is stopped | The retry fails, also because the device is full, or whatever holds it goes without an answer | Stopped, for twice the delay, 60 s at the most. Counted once, also when its own sync failed |
| Is stopped | Another sync fails | The same. A retry that is under way stays the only one, and can no longer end the stop |
| Is stopped | Another sync succeeds, or a segment is made | No change |

The right to retry goes from the `append` to the thread that syncs, with the record's segment, before `append` returns the id. So nothing that the caller does or leaves out can keep it: releasing the record, dropping the answer of `durable()`, or never asking. Closing the store ends it like any sync that is awaited.

An `append` that was under way when the sync failed may still succeed: it came first. Its record is synced or not like any other, and does not end the stop.

**What a reused file saves, measured.** Records of 1,056 bytes, buffered writes, segments of 64 MiB, kernel 7.0. `fdatasync` after each round, one writer. Values a second, and bytes at the device for each value with the padding of a round to 4 KiB (1,088, 1,056 and 1,056 bytes reach the file):

| Values a sync | File | ext4, memory | xfs, memory | ext4, network disk |
| ---: | --- | ---: | ---: | ---: |
| 64 | growing | 380,000, 1,441 bytes | 510,000, 1,113 | 17,800, 1,478 |
| 64 | `fallocate` | 414,000, 1,280 | 541,000, 1,120 | 17,900, 1,282 |
| 64 | zeros before | 865,000, 1,088 | 975,000, 1,088 | 31,200, 1,088 |
| 64 | used before | 836,000, 1,088 | 939,000, 1,088 | 30,700, 1,088 |
| 256 | growing | 966,000, 1,136 | 1,361,000, 1,062 | 55,500, 1,136 |
| 256 | used before | 1,781,000, 1,056 | 2,015,000, 1,056 | 83,900, 1,056 |
| 1,024 | growing | 1,539,000, 1,076 | 1,917,000, 1,058 | 149,600, 1,076 |
| 1,024 | used before | 2,387,000, 1,056 | 2,706,000, 1,056 | 161,100, 1,056 |

"Memory" is a loop device over a file in memory, which takes a flush at no cost. In a growing file each sync commits the filesystem's journal: a second flush there, and a third write on ext4. These runs are of the writes alone, one run a cell, on a virtual machine: not a measurement of an NVMe drive.

**Reused segments.** Reuse waits for no separate deferred flush, which root sync would have needed. The other conditions stand: no slot points into the segment, no pin is held, compaction does not hold it, and the module has the file's only link (§3.2). An outstanding operation keeps its buffer, pin and file handle until it is terminal (design §6.4).

**Controls.** An event checker counts every acknowledgement that no sync covers (I27). These negative controls must be caught:
- acknowledging without a sync, or never syncing;
- acknowledging early: a batch written while the sync ran;
- skipping one of the segments a round has to sync;
- repeating a failed sync and taking its success for the first one's;
- reusing a file that a snapshot still links.

**What was measured (#1247).** Two sets of native runs on Azure L8s_v3 machines, each with a local NVMe drive that reports no volatile write cache: direct I/O, ext4 and XFS, 5 repeats a cell. A+B below is root sync, where the entry is installed before the sync and the checkpoint waits for it.
- **First comparison, 450 valid runs:** plain group sync, pipelined group sync and A+B. With reused segments, measured at 16 × 256 outstanding only, pipelined had the highest median throughput in every cell. With new or growing files it was behind A+B in many cells: at 16 × 1, the medians of the paired throughput ratios were 0.41 to 0.49.
- **Follow-up, 280 valid runs, reused segments only:** the same three and adaptive group sync, which waits when no append is queued. The ratios are of throughput, paired within each repeat, and each figure is the median of a cell's pairs. Pipelined against A+B was 1.13 to 1.56 over the 14 cells; in three of them the range of the pairs reaches 1.0 or below. Adaptive against the faster of plain and pipelined in the same repeat was 0.97 to 1.01, not enough to justify another mode.

The engine design has the follow-up's table ("When a record is synced"). Plain group sync, adaptive group sync and A+B are not production methods, and the crash tests cover only the chosen one.

**Limits.** These runs measure the append path alone, on one kind of machine and drive, where a sync of a reused segment took about 1 µs and, in the follow-up, no flush request reached the drive. What a sync costs depends on the device, the filesystem and whether durability takes a flush, a forced write (FUA) or neither, so a drive with a volatile write cache may give other ratios (§10). The benchmark's correctness checks ran in Docker and are not performance results.
