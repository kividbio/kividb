# Durable disk storage for tiered values: technical details

This is the companion to [tiered-storage-disk-architecture.md](tiered-storage-disk-architecture.md), referred to here as "the design". It holds:
- exact formats;
- state machines;
- crash cases;
- ownership tables;
- the invariant and test matrix;
- the benchmark method;
- the engine behaviour the design relies on.

The two files must agree. Decision labels (Agreed, Proposed, Joint, Engine prerequisite) mean the same as in the design.

## 1. Engine behaviour this design relies on

Observed in KiviDB at commit `49bc2343c2f78765b15ef3d2ee1891f6fafc2a10` (`master` on 17 December 2026). Functions and types are named so the references survive code changes. Links pinned to that commit are used where exact behaviour matters.

### 1.1 Entries and their lifetime

Defined in [`src/store/entry.rs`](../../src/store/entry.rs).

**Layout.**
- An entry is one block with a 12-byte header: hold count and form, access word, key length, flags, and inline length.
- There are two forms today: an inline string, and a whole `KiviDBValue`.
- An optional 12-byte TTL room sits after the header. It is the precedent for an optional tier room.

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
- So a tier room moves with the block, and no reference is acquired or released.

### 1.2 Where values leave entries

- **RENAME** removes the entry, takes its value with `Taken::into_value`, and inserts a new entry under the destination key (RENAME arm of `handle` in [`src/commands/generics.rs`](../../src/commands/generics.rs)). RENAMENX rebuilds the same way, across separate lock acquisitions.
- **EXPIRE / PERSIST.** `ShardMap::set_expires` rebuilds the entry with `Entry::remade` unless the entry already has a TTL and the table is its sole holder. `ShardMap::persist` always rebuilds. `set_expires` returns `bool`, so it has no error path ([`src/store/shard_map.rs`](../../src/store/shard_map.rs)).
- **COPY** clones the value. `KiviDBValue::deep_clone` shares a string's bytes rather than copying them.
- **No variant for a disk reference.** `KiviDBValue` ([`src/types.rs`](../../src/types.rs)) has no variant that could own an extent reference.
- **Revalidation today.** `ShardMap::holds` compares entry identity: the exact entry captured.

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

## 2. Segment format and direct I/O

### 2.1 Segment header

| Field | Bytes |
| --- | ---: |
| Magic `KIVSEG01` | 8 |
| Format version, header flags (u16 each) | 4 |
| Header region size, append alignment (u32 each) | 8 |
| Segment ID (u64) | 8 |
| Store UUID | 16 |
| Reserved zero | 16 |
| CRC32C over preceding 60 bytes | 4 |
| Zero padding to header region size | variable |

- The header region is aligned, and at least 64 bytes. Data begins at the declared header region size.
- The alignment recorded at creation may differ from current filesystem requirements. Opening for direct reads must verify compatibility, or require an explicit supported migration or backend choice. Offsets are never silently reinterpreted.

### 2.2 Record

| Field | Bytes |
| --- | ---: |
| Magic `KVR1` | 4 |
| Version, flags (u16 each) | 4 |
| Extent ID, generation (u32 each) | 8 |
| Value length (u32) | 4 |
| Encoded record length (u32) | 4 |
| Value bytes | value length |
| CRC32C of header and value | 4 |

Total record bytes = 28 + value length, before batch padding.

**Validation.**
- Before returning bytes, check the magic, version, flags, ID, generation, declared lengths, exact expected record length, and CRC32C.
- Validate every addition, conversion, offset range and length against configured maxima before allocating.
- Key diagnostics are left out rather than creating misleading identity or duplicate key storage.
- A segment header identifies the store and segment. Manifest and journal metadata protect the mapping and record expected lengths.

### 2.3 Batches

- Records are packed within an aligned append batch. They can cross blocks, but not segments.
- A batch starts and ends on an append-alignment boundary. Padding is zero, and is not part of any record's length.
- A single large record uses an aligned batch if it fits; otherwise it is refused before admission.
- Metadata commits list each record's offset and length, and the segment high-water mark.
- Never append into an already committed alignment block.
- There is no per-record 4 KiB padding by default. A low-volume group can still waste a block, so measure physical amplification at realistic batch sizes.
- Sealed status and committed end are metadata, not in-place header edits.
- Segment size, maximum value size and group policy are pending measurement.

### 2.4 Direct I/O rules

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
- File handles are bounded, and handles used by in-flight operations are kept (§5).

## 3. Extent lifecycle

```text
 Free -> Reserved -> Writing -> Durable (uninstalled) -> Referenced
            |           |               |                   |
            +-----------+---------------+--> Retire candidate
                                               |
                               no runtime / root / I/O protection
                                               |
                                      durable retire event
                                               |
                                  Free (next generation)
```

**Notes on the diagram.**
- "Referenced" describes ownership, not an on-disk state.
- Runtime references and persistent protection are independent.
- A durable but uninstalled write may become an orphan.

**Retirement and reuse.**
- **The normal path.** Retirement follows the steps in design §5. Reuse persists the new generation with the allocator state.
- **Never published.** An abandoned reservation that was never published returns to Free without a durable retire event, and need not use a generation. That holds only if no persistent mapping or externally visible identity exists.
- **Ambiguous outcome.** A write with an ambiguous outcome keeps its ID quarantined until recovery resolves it. Its byte range is reclaimed only by safe truncation or segment retirement.
- **Allocator checkpoint.** It includes free and exhausted slots. Generations are never derived from remaining files.

## 4. Execution contexts

How each context behaves today (§1.3, §1.4), and what the disk module offers it. Policy for each context is the engine's (Joint).

| Context | Current behaviour | What the module offers |
| --- | --- | --- |
| Client command, io_uring worker | Can wait on its connection; deferred offload available | `try_read` through the ring adapter |
| Client command, Tokio (including TLS) | Can wait; deferred re-runs not available | `try_read` through the positional backend |
| Lua scripts and functions | Cannot wait. Many take the command gate alone. Keys may be found at run time | Tickets only before or outside the gate |
| MULTI/EXEC | Cannot wait. Takes the command gate alone, and holds the write gate for the whole transaction | Tickets only before or outside the gates |
| Multi-key writes (RENAME, COPY, BITOP and others; not MSET/MSETNX) | Take the command gate alone | Lease transfer and sharing need no I/O; reads only outside the gate |
| Replica application | Cannot wait; same gate rules as clients | Tickets. `read_wait` is not proposed here |
| AOF replay and checkpoint load at startup | Replay runs as the replica applier does; no clients are served | `read_wait` and recovery appends, with no shard lock or blocking gate held |
| Disk maintenance (root building, compaction, streaming full-sync and backup readers) | New | `read_wait` on the background lane |

## 5. Operation ownership and cancellation

The guarantees are in design §6.4. This section gives each resource and each cancellation state separately.

| Resource | Acquired | Owned while in flight by | Released when |
| --- | --- | --- | --- |
| Aligned buffer and its memory charge | At admission, before submission | The operation's retained data: inside tokio-uring for the ring adapter, the pool job for the positional backend | On delivery, the value bytes and their charge move into the `ReadResult` and the rest is freed. On abandonment, when the backend discards the terminal operation |
| Admission permit | At admission | The operation's retained data | Terminal state |
| Extent lease | Moved in by `try_read` | The operation | Terminal state |
| Physical segment pin | With the location, under the extent-table lock | The operation | Terminal state. Segment deletion waits for it |
| File handle | From the segment handle table | The operation (a tokio-uring read keeps its descriptor until completion) | Terminal state. Space counts as reclaimed only after the last handle closes |
| Completion delivery | At admission | The ticket (single owner) | The ticket takes the result, or is dropped. If dropped, the backend discards the result exactly once |
| Returned value | At delivery | The `ReadResult` | Dropped, or transferred into separately charged engine ownership |

**Ring adapter bundle.**
- **Normal completion.** tokio-uring returns the buffer. The adapter validates it, moves the value and its charge into the `ReadResult`, and releases the permit, lease and pin.
- **Abandonment.** tokio-uring drops the whole bundle when the completion arrives, which releases everything.

| State | Cancellation behaviour |
| --- | --- |
| Admitted, not submitted | Marked skipped. The backend dequeues it without submitting, which makes it terminal, and releases its resources then. No disk reservation if none was made yet |
| Submitted | Abandon delivery only. Every resource stays with the operation until it is terminal |
| Completed, not delivered | The single owner discards the result or lease and returns resources. No double completion |
| Delivered | The caller owns the result and its charge until it is dropped or explicitly transferred |

## 6. Crash cases and recovery detail

### 6.1 Metadata files

| File | Contents |
| --- | --- |
| `seg-<id>.dat` | Segment header and record batches |
| `meta-<epoch>.checkpoint`, `meta-<epoch>.journal` | Versioned, checksummed framing. Allocator state, extent mappings, segment committed ends and state, root registrations and retirements. Journal events carry sequence numbers and expected old identities and locations |
| `MANIFEST` | Store UUID, format, monotonically increasing commit sequence, selected checkpoint and journal IDs, committed journal byte boundary, checksum |
| Root inventories | Store and root ID, count and length, and a streaming checksum. Completed registrations refer to the completed inventory, never to a list in RAM |

**Provisional registrations** name a committed inventory byte boundary, a chunk sequence and a checksum. Inventory chunks are append-only and synced before their journal event. Uncommitted tails are ignored.

File formats beyond these invariants will be specified in a format-only PR, after agreement.

### 6.2 Crash points

| Crash / failure point | Recovery outcome |
| --- | --- |
| Before/during segment write or data sync | Old manifest remains authoritative; partial/unreferenced bytes are not mappings |
| After data sync, before journal/manifest commit | Old frontier; new records are unreachable orphans |
| During journal append or sync | Old frontier; ignore bytes beyond it, never skip corruption within it |
| During manifest replacement or directory sync | If old or new valid frontier survived, both are safe; no success was reported for an uncertain group |
| After manifest directory sync, before RAM update/reply | New group is recoverable; abandoned new values may be orphaned |
| Committed segment/metadata missing, malformed or corrupt | Fail recovery for required metadata/record; no empty-store fallback |
| After compaction mapping commit, before old segment unlink | New location authoritative; old file may remain as reclaimable space |
| After `DurableRoot`, before the engine publishes its checkpoint | Extra protected root; reconciled at restart (§7.3) |
| After the engine publishes, before the previous root is retired | Both roots protected; the old one is retired once the engine proves it unusable |

### 6.3 Restart cases

- **Active segments.** Recovered active segments are sealed at their committed boundary, and a fresh segment is created before any append. Uncommitted suffixes stay charged until compaction reclaims them.
- **Journal tails.** Tails beyond the manifest boundary are truncated and synced before reuse, or replaced with a new journal under the manifest protocol.
- **Crash leftovers.** A file that matches the store's naming, has a valid header with this store's UUID, but is not referenced by committed metadata is a crash leftover. It is removed only after proving that no committed mapping or registered root inventory needs it, and its space stays accounted until deletion.
- **Unknown files.** Any other file is unknown. Opening the store refuses it, and the store never deletes it.
- **No racing.** Discovery and cleanup never race another process.
- **Missing manifest.** A nonempty store without a manifest fails to open. A lost or malformed committed frontier needs explicit operator recovery.

### 6.4 Disk-store recovery steps

1. **Open.** Take the directory lock. Validate the manifest UUID, version and checksum, and the configured limits, then open only the selected metadata. Validate declared sizes before allocating. Fresh creation is explicit.
2. **Replay metadata.**
   - Stream checkpoint rows into the table in bounded chunks, rebuilding free and exhausted slots and segment metadata.
   - Stream journal frames up to the manifest's exact committed end, checking sequence, checksum, ranges and legal transitions.
   - Frames have a configured maximum, including entry count. No whole-file reads, and no list of all journal events.
3. **Check segments and inventories.**
   - Check that mapped segments exist, match their UUID, ID and header, and are at least as long as their committed ends.
   - Validate locations and non-overlap with an explicitly bounded approach, such as disk-backed sorted verification or a per-segment bounded scan. Never allocate a second dataset-sized array.
   - Stream and validate root inventories, and rebuild persistent protection counts with checked increments.
4. **Validate.**
   - Strict mode streams every live record through fixed scratch buffers. That costs I/O and time, not resident payload RAM.
   - Metadata-only startup does not detect every latent payload corruption. A live read of invalid bytes is `Corrupt`.
5. **Engine recovery and reconciliation.** As in design §8.2. Reconciliation uses the root rules in §7.3.
6. **Failure.** If recovery fails, release in-memory staging resources, but keep durable state for retry and diagnosis.

**Budget components:**
- allocated slot capacity, including free-list and generation high-water records;
- segment descriptors;
- the root catalog;
- recovery scratch;
- allocator overhead;
- concurrent I/O.

File discovery is streamed. Descriptor, segment and retained-inventory counts are capped. Payload CRC checks use bounded buffers.

**Metadata checkpointing.** Runtime hold and release continue during a metadata checkpoint, because counters are not persisted and logical reclaim is paused. Avoid copying the full table.

### 6.5 Compaction rules

- **Candidates** are ranked by dead/live ratio and reclaim benefit.
- **Staged relocations.** Once a relocation group is staged for commit, competing mapping changes are serialized until it is published.
- **Old locations.** A relocation is published before its old physical locations are freed.
- **Stable references.** Root inventories refer to stable extent IDs, never to source locations.
- **Old readers.** A reader that captured the old location completes against the old bytes, because its pin keeps the segment.
- **Tests:** sustained overwrites, delete/expiry churn, COPY fan-out, long-held snapshots, disk-full near the reserve, and abandoned reads.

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

### 7.2 Proposed mapping (Joint)

With the local checkpoint as the recovery base:
- **At step 3,** the engine assigns the root ID and captures held entries. No I/O.
- **During step 5,** the engine writes locators into the checkpoint's temporary file and into a `RootBuilder`, in bounded batches with independent leases.
- **Before step 6,** the engine calls `finish` and waits for `DurableRoot`. That is, before any file that names the new checkpoint is written or renamed.
- **After step 6's final directory sync,** the previous root may be retired once the conditions in design §10.3 hold. Before that sync completes, the interrupted-checkpoint path can still choose the old checkpoint.
- **AOF ordering is unchanged.** The root protects only what the checkpoint names.

### 7.3 Root rules

**Building.**
- An inventory may list repeated IDs. The initial proposal counts occurrences, with checked overflow; the alternative is an agreed, bounded deduplication.
- Bound the number of simultaneous builders, and their memory.
- Persist staged inventory chunks, and protect them from runtime retirement, before releasing the matching leases.
- Provisional protection is committed in bounded chunks.

**Aborting** removes provisional protection only through durable retirement, after proving that no published root uses it.

**Finishing.**
- `DurableRoot` is returned only after every locator's mapping is durable, every identity is protected, the complete inventory is synced, and a registration and completion marker is committed through the manifest.
- A builder cannot finish with missing, stale or incomplete chunks.

**Publishing.** The engine's checkpoint records the store UUID, root ID and replay boundary, and follows the engine's own file and directory sync ordering.

**Retiring.**
- The engine supplies the retirement proof. The module persists the retirement before subtracting persistent protection.
- Decrements are applied in bounded streaming batches, only after the retirement commit.
- Reclaim and reuse of the affected identities stay conservative until the decrements are done.

**Reconciliation at restart.**
1. The engine enumerates, from its durable metadata, every root a permitted recovery path could use, plus in-progress state.
2. The module validates UUIDs, root completeness and locators.
3. An unpublished provisional or complete root is retired only when the engine proves it cannot be recovered or used.
4. If the inventory cannot be established, the roots are kept, unsafe reclaim is refused, and a capacity or recovery error is reported.

Replay and reconciliation are idempotent. Inventory files stay until their retirement is durable and metadata no longer needs them for replay. After a crash, counts are rebuilt from committed active and provisional inventories.

## 8. Persistence modes and disk capacity

Current modes ([PERSISTENCE.md, "Settings"](../PERSISTENCE.md#settings) and ["When a write is acknowledged"](../PERSISTENCE.md#when-a-write-is-acknowledged)):

| Setting | Behaviour today |
| --- | --- |
| `appendonly yes`, `appendfsync everysec` (default) | With the default `aof-ack-after-write yes`, a reply waits until its record is written to the file, at most 5 s; the file is synced once a second |
| `appendonly yes`, `appendfsync always` | A reply waits for the sync; replies share syncs; a failed write or sync stops the server |
| `appendfsync no` | Treated as `everysec`, with a warning |
| `appendonly no` | Writes are accepted; snapshots only from SAVE, BGSAVE and the final save at shutdown (`save` points have no effect) |

**Root lifetime, by mode.**
- **AOF on.** A new root at each checkpoint: SAVE, BGSAVE, BGREWRITEAOF, automatic growth, shutdown, after a replica's full sync, and when the AOF is enabled at runtime.
- **AOF off.** The root of the last save stays protected until the next save, which may never come. Extents demoted after it are protected by no root. After a crash they are orphans, and keys come back as of the last save, as they do today.
- **Replica full sync with the AOF off.** The replica does not checkpoint after loading. The old dataset's root stays protected next to the new dataset's extents, so both datasets' extents stay on disk until the next save.

**Disk capacity components** (each reported separately):
- live extents;
- extents protected only by roots;
- full-sync staging while the old dataset is still protected;
- orphan bytes waiting for compaction;
- the compaction reserve and emergency headroom;
- metadata and root inventories.

## 9. Correctness invariants and test matrix

The design's guarantees, numbered, each with its planned test and substage:

| # | Invariant | Planned test (substage) |
| --- | --- | --- |
| I1 | A successful append's bytes and mapping survive crash and power loss under the stated failure model | Fault/crash at every commit barrier; controlled durability model (2b) |
| I2 | No mapping points at unsynced bytes; nothing is acknowledged before the manifest sync | Fault/crash; publication-order mutants (2b) |
| I3 | Generations never wrap; IDs are reused only after durable retirement; the high-water mark survives segment deletion | Format exhaustion; recovery allocator checks; Loom hold vs retire/reuse (2a, 2b) |
| I4 | No new hold on a retiring identity; retirement needs zero runtime references, zero root protection and no I/O pins | Loom (2c) |
| I5 | A cold entry's reference is released exactly once, on final destruction; not on let-go of a held entry, not on slab relocation | Engine contract harness; Loom release vs clone/transfer; counts at quiescence equal live entries (2c, 3) |
| I6 | Acquisition is checked before mutation; failure leaves the key unchanged | Refcount exhaustion tests; joint integration (2c, 3) |
| I7 | Release is nonblocking, thread-safe and runtime-free | Loom any-thread release; release from non-runtime threads (2c) |
| I8 | Operation resources are released only at terminal state, never by dropping a submitted operation's ticket; one delivery or discard | Loom bundle model; fault tests with late completion and drops in every state (2c) |
| I9 | Abandoned buffers held by a backend stay charged and reported | Stalled device with budget at its limit (2c) |
| I10 | A reader that captured a location completes after relocation | Loom capture vs relocation/unlink; compaction races (2e) |
| I11 | A segment is deleted only when no mapping names it and no pins remain | Compaction crash matrix; Loom (2e) |
| I12 | A root is durable before any checkpoint referencing it is published | Engine contract harness with crashes at both-module boundaries (2d) |
| I13 | Roots are retired only with engine proof; after a crash, counts come from committed inventories | Root protocol crash tests; repeated reconciliation (2d) |
| I14 | Corrupted locators are detected, with the probability the checksum gives, and stop recovery | Bit flips in locator data and inventories (2d) |
| I15 | Disk recovery never loads payloads, and stays within its metadata cap | Recovery beyond RAM under a cgroup limit (2b) |
| I16 | Recovery and staging appends are owned by entries; discarded staging releases them; after a crash they are orphans | Recovery and staging tests (2d, 3) |
| I17 | No disk wait under a shard lock, the command gate held alone, the write gate or tag locks | Joint integration; engine lock-state assertions in debug builds (3) |
| I18 | The store never opens without its lock, and never deletes unknown files | Second-process open tests; unknown-file fixtures (2b) |
| I19 | All-hot GET/SET shows no regression with tiering built in, disabled, and enabled without demotion | Instruction counts and native throughput (2f, 3) |

### Test layers

| Layer | Required checks |
| --- | --- |
| Format / identity | Round-trip golden fixtures; invalid lengths, overflow and versions; wrong store, ID or generation; every-bit mutations on small records; truncation and CRC; COPY aliasing; generation and refcount exhaustion; allocator recovery; bit flips in locator data and root inventories |
| I/O ownership | Queue, byte and buffer caps; reject before reservation; short read/write, EINTR, ENOSPC; timeout and disconnect; slow result consumer; shutdown; ticket dropped in every state of §5 on both backends; charges and permits released only at terminal state; abandoned buffers stay charged and visible |
| Loom | Hold vs retire/reuse; last runtime reference vs root registration/retirement; location capture vs relocation/unlink; completion vs abandon/drop; compaction vs retire; release on any thread vs clone/transfer; the resource bundle through admit, submit, abandon, completion and drop. No stale value, early free, leak or double completion |
| Fault/crash | Kill or inject failure at every commit barrier, root-protocol boundary (§7) and compaction deletion boundary; failed fsync, rename and directory sync; truncated or corrupt committed metadata; orphan tails; stale manifest; missing segment; repeated restart; operations that complete late or never, with the budget at its limit. Compare recovered acknowledged mappings and root reachability against a reference model |
| Recovery | Payload larger than available RAM with keys and metadata fitting, under a fixed memory or cgroup limit; streamed metadata and root lists with no payload materialization; clean failure on cap overflow; strict CRC scan vs lazy validation; recovery appends and staging discarded or crashed; repeated open/crash/checkpoint checking root counts and allocator invariants |
| Compaction | Churn to steady state, relocation/read race, held old segment, root-only extent, stalled or abandoned read, insufficient reserve, restart mid-copy/commit/unlink, reclaimed bytes and write amplification |
| Integration (joint) | All-hot with the feature off and on; cold command semantics and errors; TTL/COPY/RENAME; every execution context in §4; Tokio and TLS clients; snapshots and AOF policies; restart; failover, full sync and backup beyond RAM; restore and downgrade; Lua/MULTI/EXEC |

### Crash harness

- **Isolation.** Run each test against a temporary, dedicated store. Record acknowledged operations through a separate test oracle.
- **Process kills** cover process crashes only. The page cache survives them, so they do not simulate power loss.
- **Power loss.** Add a controlled durability model that discards unsynced writes, and tests torn and reordered writes. Then validate on a dedicated Linux VM or block-device fault rig, or with equivalent controlled power-loss validation.
- **Safety.** Never run destructive fault tests on a real dataset.
- **Records.** Keep seeds, commit IDs, the exact filesystem, device and kernel, commands and result logs. Keep failing and invalid runs, with labels.
- **Mutants** break publication ordering, root protection, generation persistence, alignment and CRC, and buffer ownership, to show the tests catch regressions.

## 10. Benchmark method

**Machine.** An idle, dedicated test machine with a real NVMe filesystem, a verified direct-I/O path, and enough disk headroom.

**Record:** kernel, CPU/NUMA, RAM/cgroup, drive and firmware, filesystem and mount options, alignment, queue depth, compiler and profile, ring/backend, and power state.

**Publish:** raw results and commands. Keep buffered separate from direct, and durable separate from unsynced. Never compare scratch writes against durable Garnet as if they were equivalent.

**Disk microbenchmarks.**
- Random cold reads at different value sizes, alignment offsets and queue depths, on both backends.
- Sequential append, durable group commit (size and time sweep), and fsync latency.
- Metadata lookup and hold/release.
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
