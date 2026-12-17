# Durable disk storage for tiered values (v1.4)

**Status:** Stage 1 design for review. This document approves no production implementation.  
**Author:** Parikalp Bhardwaj  
**Scope:** the disk storage module and its contract with the KiviDB engine.  
**Companion:** [tiered-storage-disk-specification.md](tiered-storage-disk-specification.md) has the exact formats, state machines, crash cases, ownership and test tables, the benchmark method, and the engine behaviour this design relies on. The two files must agree. This one is enough to review the architecture and the interface.

**Decision labels.**
- **Agreed**: approved by the maintainer (§13.1).
- **Proposed**: this design's proposal. One that crosses the interface is also Joint.
- **Joint**: a cross-team decision, open until both teams agree (§13.3).
- **Engine prerequisite**: engine work this design depends on. Each is a production release blocker (§13.4).

Nothing here is formally verified. Loom checks are bounded models, and the crash and fault tests are planned, not run.

## 1. Motivation and scope

KiviDB should keep cold string values on SSD without replacing the sharded in-memory engine. The disk tier must:
- preserve cold values across restart;
- support a database larger than RAM, provided its resident metadata fits;
- support replication through the engine.

Garnet is the v1.4 performance and feature-compatibility target (Agreed); precise Linux NVMe targets are pending. This design does not reimplement Garnet or claim parity with it.

**Prototype results.** These come from standalone Rust prototypes run on macOS, outside KiviDB:
- The native all-hot matrix measured a 2.2% geometric-mean throughput loss (worst 9.8%; target inconclusive).
- The isolation experiment measured 474k hot operations/s without cold traffic, 12k with blocking cold reads and 431k with parked reads, at saturation.
- The approximate 100 B/cold-key footprint, and the 73% modeled/accounted saving at 80% cold with 1 KiB values, are not production RSS results.
- The generic prototypes ran 400 standard test executions and 40 Loom models at each of bounds 2, 3 and 4, and detected 31/31 injected defects.

None are integrated KiviDB or native Linux NVMe results, none has established integrated KiviDB performance, and none establishes crash durability.

The prototypes also showed three things:
- RENAME and COPY need immutable extent identity, not key identity.
- A wrapping generation, or a volatile reference count, cannot back durable storage.
- The earlier scratch-tier proposal (discard segments on restart, rebuild values from snapshots) is superseded, and so is the generic prototype's key/version record.

### Responsibilities

| Disk module (this design) | Engine (separate design) |
| --- | --- |
| Segment files, extent identity and table, integrity, admission, I/O backends, durable metadata, recovery, segment compaction | Key index, entry layout, TTL, command semantics, deferred execution, residency policy and maxmemory |
| Durable references, recovery-root protection interface, disk accounting, bounded byte access for streaming callers | Logical checkpoint/AOF/replication, recovery-root selection, replay, full sync, backups and startup orchestration |
| Unit, Loom, crash/fault and disk performance tests | Integrated command, persistence, replication, and all-hot performance tests |

**Constraints.**
- **Agreed layout.** An optional 8-byte tier room (u32 extent ID + u32 value length), not a field on every key. Held entries stay immutable.
- **No engine dependencies.** The module does not depend on `EntryRef`, RESP, shard locks, command contexts or the replication protocol.
- **Off by default.** Tiering is disabled by default. Disabling it with live cold references must fail or require an explicit, safe migration, and never deletes data. No production cold entries until both sides meet the release gates.
- **Strings first.** Supported value sizes, commands and the feature matrix need engine agreement (Joint).

## 2. Architecture

```text
 Engine key index / held entries     Engine checkpoint / AOF / replication
              |                                  |
       runtime extent lease             durable root protection
              |                                  |
              +----------- disk module ----------+
                           |
           extent table: identity -> location + ownership
                           |
          bounded I/O admission / completion ownership
           |               |                    |
   read backends      append coordinator    segment compactor
 (worker ring, positional)  |                    |
           +------- immutable records -----------+
                           |
          segments + durable metadata journal/checkpoint + manifest
```

**Store directory (Proposed).** The store has its own directory, separate from the engine's `dir`, and one writer process. It opens only under an exclusive OS lock (not a PID file). The configuration name is Joint.

**Segments.**
- A store UUID namespaces every persistent locator.
- Segment IDs are monotonic u64 and never reused. After a crash, allocation skips existing names, and fails rather than wrapping.
- File names come from IDs, never from user input.
- Sealed segments are immutable, the active segment is append-only, and committed bytes never change.
- Segments are not key indexes. A metadata journal and checkpoint record each extent's committed copy, and a small manifest selects the durable frontier.
- Compaction changes mappings, never identities.

**Locking.**
- One coordinator serializes durable state changes at first. Readers take short table locks, and no extent lock is held during disk I/O. The table may be partitioned after measurement.
- Lock order is engine shard -> extent table. The module never calls engine code under a disk lock.
- No disk syscall, queue wait, fsync or completion wait happens under a shard lock or a blocking engine gate: the command gate held alone, the write gate, or tag locks.
- Waiting while holding the command gate shared also holds back gate-alone commands, so the engine should avoid it too (Joint).
- Runtime release never does disk I/O or waits for queue capacity. Reclaim work is found from state, not from an unbounded drop queue.

**Backends (Proposed).**
- io_uring-served connections read through an adapter on the worker's tokio-uring runtime.
- Tokio-served connections read through a bounded positional-I/O backend under the same admission contract. Tokio serves `--io-model tokio`, the automatic fallback, non-Linux builds and TLS.
- Tiering is not silently limited to ring-served clients. Any restriction, and the supported backends and platforms, are Joint.
- Background append, sync, metadata, root and compaction work run on bounded non-worker threads.

## 3. Engine-facing API and ownership

The names and types below specify semantics, not a final Rust ABI. Exact signatures, the ring adapter, the value-level representation and the entry destruction hook are Joint.

```rust
// Illustrative interface; not production Rust.
struct ExtentKey { id: u32, generation: u32 }
struct PersistentExtent { store: StoreUuid, key: ExtentKey, value_len: u32 }
struct ExtentLease { /* private: owns one runtime reference */ }
struct ReadTicket { /* owns completion delivery only; drop abandons delivery */ }
struct WriteTicket { /* same; a successful result owns a durable lease */ }
struct ReadResult { /* validated value bytes + their memory charge */ }
struct SpaceReservation { /* disk bytes set aside for one purpose */ }
struct RootId { /* unique, never reused within this store */ }

// Short, no I/O, checked; the caller holds a live entry or lease.
fn hold_entry_extent(id: u32, len: u32) -> Result<ExtentLease, DiskError>;
fn try_clone_lease(lease: &ExtentLease) -> Result<ExtentLease, DiskError>;
// Dropping a lease releases its runtime reference: nonblocking, any thread,
// no runtime context needed.

// Nonblocking admission; no hidden queue. On refusal return owned input.
fn try_read(lease: ExtentLease, deadline: Deadline, lane: IoLane)
    -> Result<ReadTicket, Rejected<ExtentLease>>;
fn try_append(input: ChargedBytes, space: Space, deadline: Deadline, lane: IoLane)
    -> Result<WriteTicket, Rejected<ChargedBytes>>;
// Ticket completion: Result<ReadResult, DiskError> / Result<ExtentLease, DiskError>.
// A successful append completion is durable (section 7).
// `space` is the general disk budget or a SpaceReservation (section 8.3).

// Blocking positional read, only in the contexts section 3.3 permits.
fn read_wait(lease: ExtentLease, deadline: Deadline, lane: IoLane)
    -> Result<ReadResult, DiskError>;
fn reserve_space(bytes: u64, purpose: SpacePurpose)
    -> Result<SpaceReservation, DiskError>;

// Recovery / checkpoint operations, outside engine locks, streaming and bounded.
fn open(config: DiskConfig) -> Result<RecoveringStore, DiskError>;
fn recover_extent(locator: PersistentExtent) -> Result<ExtentLease, DiskError>;
fn begin_root(root: RootId) -> Result<RootBuilder, DiskError>;
// RootBuilder: add bounded batches of leases, finish -> DurableRoot;
// root publication and retirement use the protocol in section 10.
fn retire_root(root: RootId, proof: EngineRetirement) -> Result<(), DiskError>;
fn finish_recovery(roots: EngineRootInventory) -> Result<ReadyStore, DiskError>;
fn stats() -> DiskStats;
fn shutdown(store: ReadyStore) -> Result<(), DiskError>; // section 6.5
```

**API rules.**
- `hold_entry_extent` is valid only while an existing entry's reference keeps the ID alive, and the engine lock or a held entry protects it. It captures the generation and checks the length. It is never a lookup by an arbitrary or stale u32.
- Persistent callers pass the full locator and store UUID, never a bare ID.
- `RootBuilder` takes independent holds before the engine releases its captured entries.
- Recovery is a separate state that the interface makes explicit. Reads, recovery appends and reservations are allowed in it; retirement, ID reuse and compaction are not (§8.2).

### 3.1 Ownership of extent references (Proposed)

Each entry with a tier room owns one runtime reference, including a clean disk copy if that is supported. The entry may store only the ID, by taking over one lease.

Cold values also leave entries: RENAME, an entry rebuild for a TTL change or PERSIST, and COPY. Today those paths go through `KiviDBValue`, which cannot hold a reference ([details §1](tiered-storage-disk-specification.md#1-engine-behaviour-this-design-relies-on)), so the engine needs a value-level form that owns a lease. Its shape is Joint.

- **Checked acquisition.** A new reference is acquired before anything changes. On failure the command fails and the key is unchanged; rebuild paths that cannot report errors today must acquire first, or be restructured.
- **Transfer.** Moving ownership (RENAME, MOVE, a staging swap) transfers the reference: it acquires nothing and cannot fail. Failed allocations roll back.
- **Overflow is never silent.** Whether overflow is a checked error, an abort at a documented limit (as `Entry::retain` does), or ruled out by counter width stays open (Joint) until the reachable bound and the engine's constraints are known.
- **Exactly-once release.** The reference is released exactly once, in the entry's final destruction (`Entry::release`). It is not released when the table lets go of a still-held entry, nor when slab compaction relocates the block.
- **Cheap release.** Release is nonblocking, thread-safe and runtime-free, on any engine thread.
- **No unchecked release.** There is no public `release(id)`. Any raw-ID bridge is private, audited and tied to entry ownership.
- **I/O and results.** An I/O request owns its lease and a location pin until it is terminal (§6.4). A `ReadResult` keeps its charge until it is sent, dropped, or atomically transferred into separately charged engine ownership. A rejected append returns its input and allocates no disk space.

### 3.2 Identity and revalidation

| Identity | Meaning | Owner |
| --- | --- | --- |
| Held entry | The exact entry captured, plus a hold. Changes on every rebuild, including a TTL-only change on a held entry | Engine |
| Extent | `(store UUID, extent ID, generation)`: immutable bytes. Stable across relocation, COPY, RENAME and TTL-only changes; a new logical value gets a new identity | Disk module |
| Logical key state | Existence, type, TTL, expiry and each command's preconditions | Engine |

A matching extent identity shows only that the bytes are the same. It does not make a mutation safe: the key may have expired and been rewritten, been recreated by COPY from a key that shares the extent, or been renamed away and back. Demotion validation, expiry, delete-and-reinsert and command-specific revalidation are engine contracts.

Following the agreed direction (§13.1), the module adds no per-key version. The engine may use extent identity as one input, so a TTL-only change need not abort a read or a demotion; the prototypes hit unbounded retries when they revalidated on the entry alone.

### 3.3 Cold reads, demotion and execution contexts

**Cold read.** The engine:
1. captures the lease under the shard lock, then unlocks;
2. has the read admitted, and suspends through deferred execution;
3. on completion, validates the bytes, then replies or revalidates for a mutation.

**Demotion.** The engine:
1. captures the immutable hot bytes, then unlocks;
2. submits a charged append, and waits off lock for durable completion;
3. revalidates under the write lock (§3.2), and installs only if that passes; otherwise it drops the lease.

**What stays in the engine.** The module has no command-specific effects, and demotion and promotion are not logical writes. A plain GET can use the captured bytes. RMW, TTL, MGET snapshot semantics and retries belong to the engine.

**Demotion holds cost something.** The capture holds the entry through the append and its commit, so:
- slab compaction skips the entry;
- writes cannot reuse the entry's block in place;
- a replaced entry stays allocated.

Measure the hold time, and bound concurrent demotions.

**Deferred execution (Agreed direction).** Today's implementation offloads long work: it re-runs whole read commands, or frees large values, on a small pool. It does not suspend a request on an I/O completion ([details §1](tiered-storage-disk-specification.md#1-engine-behaviour-this-design-relies-on)). Extending it to cold reads is engine work.

Whatever the engine builds, the disk API offers or requires:
1. nonblocking admission, where a refusal returns the input;
2. asynchronous completion through a waker or channel, without polling the disk;
3. bounded pending work: a permit from a fixed budget, no hidden queue, no unbounded waiter list;
4. worker-local ring tickets, created and completed on the owning worker, and not `Send`;
5. no shard lock or blocking engine gate held while waiting;
6. per-connection reply order kept by the engine (the module does not order completions across tickets).

**Execution contexts.**
- Lua scripts and functions, MULTI/EXEC, the replica applier and AOF replay cannot wait for a completion today.
- EXEC, many scripts, flushes, SWAPDB and writes naming several keys (RENAME, COPY, BITOP and similar) hold the command gate alone.

Each context's cold-value policy is the engine's (Joint; per-context table in [details §4](tiered-storage-disk-specification.md#4-execution-contexts)).

**Proposed constraints.**
- No synchronous disk read under the command gate held alone, the write gate, tag locks or a shard lock, as a default or as a fallback.
- Resolving declared keys before entering a gate may help EXEC and scripts that declare their keys. It does not help scripts that find keys at run time.
- `read_wait` is only for recovery and dedicated maintenance work, where locking rules allow it, and never on a ring worker. Even there no shard lock or blocking gate is held; during AOF replay the engine arranges that.

**Errors.** `Busy` (admission refused), `Timeout`, `Cancelled` (removed before submission, for example at shutdown; a submitted operation is never cancelled), `DiskFull` (configured or physical), `Io` (with a diagnostic cause), `Corrupt` (bad identity or checksum, or missing committed data), `UnsupportedFormat`, `Capacity` (a metadata, ID or size limit), `ReadOnly`/`ShuttingDown`.
- Not-found is an engine lookup result, never a stand-in for a failed read.
- `Busy` is retryable within the original deadline; corruption is not.
- A write failure leaves the existing logical value intact.
- The engine chooses RESP errors and policy.

## 4. Segment and record format (proposed v1)

**Encoding.** Explicit little-endian encoding, not Rust struct layout, with validated magic, versions and reserved fields. An unknown incompatible version fails startup; there is no permissive fallback.

**Segment header.** Each segment begins with an aligned header of at least 64 bytes, carrying the segment ID, the store UUID, the append alignment and a CRC32C.

**Records.**
- A record carries magic, version, extent ID, generation, value length, encoded length, the value and a CRC32C: 28 bytes plus the value.
- It carries no key, TTL, version or physical address.
- Every field, the exact length and the CRC are checked before bytes are returned.
- CRC32C detects accidental corruption, not tampering.

**Batches.** Records are packed into aligned, zero-padded append batches, never into an already committed block. Metadata records each record's offset and length, so recovery never infers liveness by scanning.

Exact layouts, validation and batch rules are in [details §2](tiered-storage-disk-specification.md#2-segment-format-and-direct-io). The lengths are proposals, not compatibility promises.

## 5. Extent identity and lifecycle

**Identity.** `(store_uuid, extent_id, generation)` names immutable bytes, not a key or an address.
- It survives COPY/RENAME, TTL changes and relocation.
- Equal bytes are not automatically the same extent.
- Each new logical value written gets a new identity.

**Slots.** A slot records the generation, location, lengths, runtime count, root protection, state and pin bookkeeping. Its size must be measured: the prototype's 24 B slot and 100 B/cold-key are not guarantees, and no particular size is required before correctness costs are measured. Avoid an `Arc` per key if compact counted slots suffice.

States and transitions are in [details §3](tiered-storage-disk-specification.md#3-extent-lifecycle).

**Rules.**
- **Independence.** Runtime references and persistent protection are independent. Durable but uninstalled writes may become orphans.
- **Retirement** needs zero runtime references, zero root protection, and no active operation able to reacquire the identity. The steps:
  1. Mark the slot retiring under the table lock.
  2. Reject new holds.
  3. Persist a retirement record.
  4. Only then free the ID.
- **Generations.** Reuse increments the generation and persists the allocator state with the new mapping.
  - Generations never wrap; an exhausted ID retires permanently.
  - The high-water mark outlives deleted segments, and is never derived from the files that remain.
  - Slot count and high-water memory are capped with checked limits.
- **Location pins.** A read validates the identity, copies the location and takes a segment pin in one critical section, so relocation cannot invalidate a submitted read. Owning the entry or the extent does not protect an old location.

## 6. I/O, admission and cancellation

### 6.1 Direct I/O

**Alignment.** Direct I/O uses per-file alignment from `statx` and `STATX_DIOALIGN` (no assumed 4096), checked arithmetic, and explicitly aligned buffers (ordinary `Vec<u8>` alignment is not enough).

**Reads.** A read rounds the record range out to alignment and returns only validated value bytes. Appends write whole aligned batches, so rounded reads stay inside committed bytes.

**Buffered mode,** if offered, is explicit and benchmarked separately. Overlapping buffered and direct data I/O needs an explicit coherence protocol. macOS `F_NOCACHE` is not `O_DIRECT`.

Full rules: [details §2](tiered-storage-disk-specification.md#2-segment-format-and-direct-io).

### 6.2 Backends (Proposed)

**Ring adapter.** It runs on each worker's single-threaded tokio-uring 0.5 runtime, without raw completion-queue access. In tokio-uring 0.5 ([details §1](tiered-storage-disk-specification.md#1-engine-behaviour-this-design-relies-on)):
- an individual in-flight operation cannot be cancelled;
- a dropped operation's buffer and file handle stay with the runtime until the kernel completes;
- operations are not `Send`;
- `File::read_at` accepts a custom aligned buffer, and `O_DIRECT` can be set as an open flag.

So the adapter keeps everything an operation needs inside what tokio-uring retains (§6.4), cancels only by abandoning, and never needs a `Send` ticket.

**Positional backend.** A bounded thread pool using `pread`/`preadv2` serves Tokio and TLS connections, `read_wait` and maintenance reads. It has the same budget, lanes, deadlines, ownership and abandon-only cancellation as the ring adapter. It is also the portable test backend.

Neither backend's tests prove Linux direct-I/O performance.

### 6.3 Admission, lanes and memory

**Admission.**
- Before submission and before any disk reservation, admission reserves an operation slot, the real aligned buffer capacity, a queue or completion entry, input and result bytes, and lane resources. It charges allocation capacity, not logical length.
- A fixed budget covers queued, submitted, completing, abandoned-in-flight and delivered-but-retained buffers, plus idle pools, descriptors, root builders, compaction workspace and metadata.
- Oversized requests fail at once. No one waits for more resources while holding partial reservations that block progress.
- There is no unbounded waiter list and no automatic retry. `Busy` before an append reservation uses no disk space.
- One absolute deadline covers all reads and retries; no layer renews it. No read coalescing at first.
- Batch and MGET aggregate reservations, or bounded windows, are the engine's decision.

**Lanes.**
- **foreground:** client cold reads;
- **maintenance:** demotion appends;
- **background:** root building, checkpoint and streaming full-sync/backup readers, compaction, and recovery.

Foreground capacity is reserved, and the other lanes keep enough progress to avoid deadlock. Exact limits, scheduling weights and queue depth depend on Linux results.

**Memory accounting.** The disk budget is the module's own limit, separate from engine memory accounting.
- Disk allocations already go through the process allocator the engine counts, so the module never adds them to engine totals again.
- It reports a breakdown: extent table, in-flight and abandoned buffers, root builders and recovery scratch.
- A charge transferred to the engine leaves the disk budget at that moment.
- How this maps onto `maxmemory` and INFO is Joint.

### 6.4 Ownership and cancellation guarantees

An operation owns its aligned buffer and charge, admission permit, extent lease, segment pin, file handle, completion delivery and returned value. It is **terminal** once it can no longer touch memory or files: either it was dequeued before submission, or the backend has its completion and has delivered or discarded it.

**Guarantees.**
- **Resources stay until terminal.** The buffer, charge, permit, lease, pin and file handle stay with the operation until it is terminal. Dropping a ticket never releases a submitted operation's resources. An unsubmitted operation releases them when it is dequeued.
- **Delivery has one owner,** the ticket, and each result is delivered or discarded exactly once. On delivery, the value bytes and their charge move into the `ReadResult`, and everything else is released.
- **The ring adapter carries a bundle.** The permit, lease and pin travel inside the buffer object handed to tokio-uring, so an abandoned operation keeps them until tokio-uring drops the buffer after completion. Abandoned buffers stay charged and reported. Guards release on whatever thread drops them, thread-safely and without blocking.
- **Abandon-only cancellation.** A submitted operation can only be abandoned. A stalled device keeps abandoned operations and their resources until the kernel completes them; the budget bounds how many, and stats show them. Deadlines bound how long a client waits, not how long resources stay held.
- **Writes.** A dropped client cannot cancel a shared group commit. An abandoned append may become a durable orphan; it is never handed to an engine that abandoned it, and its partial bytes are never reused. Failed writes keep their range quarantined until safe truncation or segment retirement.
- **No synchronous I/O on a ring worker.**

Per-resource and per-state tables: [details §5](tiered-storage-disk-specification.md#5-operation-ownership-and-cancellation).

### 6.5 Shutdown

**Explicit module shutdown** (tests, tools, a future engine hook) refuses new work, waits for outstanding operations and commit state, and closes handles. If it cannot finish, it reports failure and leaves the rest to crash recovery, never freeing kernel-owned buffers early.

**Engine exit.** The engine exits the process after its final save without draining workers; for the module that is a crash, which §7 makes safe. A clean exit only needs the final checkpoint's root to be durable before the engine publishes that checkpoint (§10.3).

## 7. Durability and crash consistency

**What a successful append means.** It returns a lease only after the record and its mapping survive process crash and power loss, on a filesystem and device that honor flush ordering. The module guarantees durable bytes and identity, not that a key points to them after restart. The engine owns acknowledgement, the persistence mode and recovery roots.

**Limits.**
- An unacknowledged operation may still have committed. Recovery may keep an orphan, but never invents a key.
- Media loss, filesystem corruption and devices that lie about flushes are out of scope.
- Detectable corruption is reported, never silently repaired, and no finite checksum catches everything.
- A failed sync leaves the outcome uncertain.

**Metadata.** It lives in the store directory: metadata checkpoints and journals with versioned, checksummed framing, a checksummed `MANIFEST` naming the committed journal boundary, and immutable streamed root inventories. Journal events carry sequence numbers and the expected prior state, so replay rejects invalid transitions.

**Commit protocol.** One coordinator chooses a group of bounded append, relocation and metadata changes. For each group:

1. Reserve capacity (including alignment padding, metadata and recovery/compaction headroom). Allocate disjoint append ranges. Create segment files with exclusive creation; write header and batch. No mapping visible yet.
2. Complete data writes; `fdatasync`/`fsync` all affected segments. Sync directory after new file creation before making any persistent metadata refer to them. Root inventory files must likewise be durable before a registration event.
3. Append a complete, checksummed journal group with all mapping/allocator/high-water/root updates. Sync journal. If a new journal was created, make its directory entry durable too.
4. Write and sync a temporary manifest with the new committed journal boundary, atomically rename it over `MANIFEST` in the same directory, then sync the directory. This publishes the durable frontier. Do not acknowledge before successful sync. Initial creation follows the same ordering.
5. Under short locks, publish new mappings or retirements to RAM, release group-owned resources and complete tickets. A relocation publication must precede freeing old physical locations; a new mapping always points at synced bytes.

**Why a committed boundary.** Scanning to the last valid-looking record cannot tell a torn tail from corruption inside acknowledged groups. The price is a manifest and directory sync per group, so groups are batched and the cost is measured, not assumed to match Garnet. Another journal protocol is acceptable only with equivalent acknowledgement and corruption semantics. `O_DIRECT` is not a durability barrier.

**Failures.**
- A failed `fsync`, or an uncertain publication, freezes durability changes and reclamation. The module never continues on a guessed frontier.
- Reads of verified, still-pinned mappings may continue only under an explicit degraded-mode policy.
- Recovery uses the actual durable manifest, never an older one.

**At restart, the module:**
- never appends after an untrusted tail;
- never overwrites committed bytes;
- removes crash leftovers only after proving nothing committed needs them;
- refuses, and never deletes, unknown files;
- fails rather than initializing over a nonempty store that has no manifest.

Crash points and outcomes: [details §6](tiered-storage-disk-specification.md#6-crash-cases-and-recovery-detail).

**Possible later optimization (not adopted).** An append could complete once its data is synced, with its mapping committed by the next group or root registration. That changes what completion means to the engine. It needs joint agreement, a crash model covering allocator and generation state, and performance evidence.

## 8. Recovery

### 8.1 Two kinds of bounded recovery

**Disk-store recovery (this module).** Rebuilds the extent table, allocator and root protection from metadata. It never reads cold payloads.

**Logical engine recovery (engine).** Loads the recovery root and replays the AOF. Today it decodes the whole checkpoint, and reads and parses the whole AOF before applying it, without eviction. Streaming checkpoint load and memory-bounded AOF replay are Engine prerequisites (§13.4).

**Memory versus restart time.** These are separate concerns. A streamed replay that can demote stays bounded however long the AOF is, and this design sets no AOF size limit relative to RAM.

### 8.2 Disk-store recovery

Recovery uses O(retained slots + segment and root metadata) RAM plus fixed scratch, not constant memory. Values may exceed RAM; the engine's keys, staging stores and largest value must fit their budgets.

**Steps.** The module:
1. takes the directory lock and validates the manifest;
2. streams the metadata checkpoint, and the journal up to the committed end, in bounded frames;
3. checks segments and streamed root inventories, and rebuilds protection counts with checked increments. Runtime counts start at zero, no payloads load, and recovered active segments are sealed;
4. verifies identity and CRC on each read (an optional strict mode scans every live record).

**Engine part (prerequisite).**
- The engine streams its recovery root, leasing every locator with UUID, generation and length checks and comparing the stream with the root inventory (§10.4).
- It then replays its AOF. Reads, recovery appends and reservations are allowed, so replay can demote. Retirement, ID reuse and compaction wait for reconciliation.
- Extents appended now have no root until the next checkpoint, and are orphans after a crash.
- The engine supplies every root a permitted recovery path could use, and runtime ownership is rebuilt from real entries, never by assuming zero references means a root is dead.

**Finish.** After conservative orphan reconciliation, the store becomes ready and reclaim starts. A failed recovery keeps durable state, and a partially recovered dataset is never served. Missing required extents prevent readiness; the engine picks the readiness policy.

Step detail: [details §6](tiered-storage-disk-specification.md#6-crash-cases-and-recovery-detail).

**Metadata budget.** It has a configured cap. Exceeding it is a capacity error, never an OOM or a dropped key. Many tiny values, or high historical slot counts, may make this design unsuitable. Values larger than the single-operation budget are rejected until chunked streaming exists.

**Metadata checkpointing** bounds journal replay, separately from the engine checkpoint. It pauses durable metadata changes (not hot requests), serializes the table, allocator and root catalog in bounded chunks without holding locks across writes, syncs the checkpoint and new journal, publishes them through the manifest, and retires the old files with a directory sync. Measure the pause, the cold-write backpressure and the restart time. If any is unacceptable, design incremental checkpointing before production.

### 8.3 What the module provides for streaming engine operations

For recovery, full sync, backup and export:
- **Bounded reads.** Tickets, or `read_wait` on the background lane, with a caller-chosen window.
- **Recovery appends,** with retirement, ID reuse and compaction disabled.
- **Staging ownership.** Extents appended while the engine loads a staging store (a replica full sync) are ordinary references owned by the staging entries.
  - Discarding the staging store releases them.
  - No root protects them until the engine checkpoints the new dataset, so after a crash they are orphans.
- **Space reservations.** `reserve_space` sets disk bytes aside for one purpose (full-sync staging, recovery, compaction), which demotion cannot use. They are in memory only and end at restart.
- **Accounting.** Each kind of disk byte in §10.5 is reported separately.

## 9. Segment compaction and concurrent readers

Compaction reclaims dead physical bytes, not engine entries, and starts with sealed segments.

**Before starting.**
- Rank candidates by dead/live ratio.
- Every physical byte counts against the disk limit: allocated and reserved bytes, padding, orphan tails, obsolete files and compaction staging.
- Reserve destination and metadata space first, and keep emergency headroom that demotion cannot use.
- If nothing fits, stop new writes with `DiskFull` or `Busy`. Never overwrite live bytes.

**For each bounded batch of a victim segment:**
1. **Capture.** Under the table lock, capture identities, locations and pins. Copy and CRC-check the records outside locks.
   - Root-only extents are live.
   - Corrupt live data stops compaction; it is never dropped.
2. **Relocate.** Append the records under the same identity and sync them.
   - Revalidate mappings and protection before commit. The coordinator serializes relocation and retirement, and rejects stale mappings.
   - Persist the relocation through §7 before swapping in-memory mappings.
   - Unneeded copies become garbage, not new extents.
3. **Switch.** Under a short table lock, switch new readers to the destination. Older readers keep their pin and finish against the old bytes. No shard lock, engine callback or I/O wait is involved.
4. **Delete** the victim only when no committed or in-memory mapping names it, no writer can add to it, and every pin is gone, including those of queued, submitted and abandoned reads. Then persist its retirement, unlink it and sync the directory.
   - Open file handles delay reporting the space as reclaimed.
   - A crash after the mapping commit leaves a harmless obsolete file for recovery.

**Afterwards.** A stalled read can delay reclaim, never permit unsafe reuse.
- Victims, buffers, destination bytes, work per pass and bandwidth are bounded.
- Foreground reads keep their reserved admission, and read-only workloads pay for no global compaction lock.
- Stats expose physical, logical, live, dead and reserved bytes, amplification, backlog, stalled pins and throughput.

Thresholds depend on Linux results.

## 10. Coordination with engine persistence and replication

This is the main cross-team decision.
- A durable record without durable key-to-extent metadata is not a durable database.
- A persisted locator to unsynced or reclaimed data is a dangling reference.
- Disk storage is not a second logical AOF, and never infers keys or TTLs from segment bytes.

### 10.1 Persistence contract (Proposed)

**The contract.**
- A tier-aware local checkpoint holds full persistent locators for cold values, and logical data for hot ones.
- Replication, backups, DUMP and exports stay logical (key, TTL, bytes); only the local checkpoint may contain locators.
- The AOF keeps its logical semantics, with tier-aware replay.
- Machine-local bare IDs never go into the AOF or replication. Local-locator AOF records, if ever needed, first need root-equivalent protection and replay ordering.

A bytes-only approach can be correct, but it rewrites or replays cold data at restart and may miss the Garnet recovery target; compare with measurements.

**A local checkpoint is not a portable backup.** It is valid only with its store UUID, its registered root, and the disk metadata and files, including relocated copies. A volume snapshot must capture the engine files and the disk store at one coordinated cut. Portable export streams values through bounded leases and buffers, while the engine controls consistency, order and backpressure. Segment shipping is an optional later addition, not needed for correctness.

**SAVE** runs on the client's worker thread today. A tier-aware SAVE would wait there for root durability, and a logical one would read cold values there. Where SAVE runs with tiering on is Joint; the module only requires that root building and cold reads follow §3.3.

### 10.2 The local checkpoint file and compatibility

Today `dump.kdb` is a self-contained logical snapshot ([PERSISTENCE.md](../PERSISTENCE.md)). It is the single recovery base, any node can load it with `--preload-file rdb:`, operators copy it as a backup, and older releases read it.

**The problem.** Making `dump.kdb` machine-local would quietly break all of that:
- a copy fails on another node, because the store UUID differs;
- it fails on its own node once its root is retired, and the server then refuses to start;
- older releases cannot read it.

**Proposal.** Keep `dump.kdb` and portable backups logical, and write the tier-aware checkpoint as a separate file in the engine's directory that names its store UUID and root ID before any locator.

**Joint decisions.**
- The file's name and format.
- Whether `dump.kdb` is still written with tiering on, which means reading every cold value per checkpoint, and if not, how a stale one is kept from being taken as current.
- How `--preload-file`, the generation file and the AOF header treat the new file.

**Restore and downgrade.**
- Restoring elsewhere uses a portable logical backup, under a new store UUID.
- A local checkpoint restores only on its own store, while its root is protected.
- Downgrading to a release without tiering needs a portable backup first, and the dataset must fit in that release's RAM.
- Disabling tiering with cold references fails or migrates safely (§1).

### 10.3 Root protocol

A root is the durable protection behind one engine checkpoint.

**Build.**
- The engine takes a consistent cut (it owns key, TTL and AOF-position consistency), captures held entries, assigns a never-reused root ID, and streams cold locators into both its checkpoint and the module's root inventory, holding independent leases.
- Inventory chunks are made durable and protected before the matching leases are released.
- An in-progress root has durable provisional protection. No checkpoint referencing it is published yet.

**Make durable.** The module makes every referenced mapping durable, syncs the complete inventory, commits its registration through the manifest, and only then returns `DurableRoot`.

**Publish.** A new root is durable before the engine publishes any checkpoint that references it. Today, that means before any file naming the new checkpoint is written or renamed into place ([details §7](tiered-storage-disk-specification.md#7-mapping-onto-the-current-checkpoint)). Logical durability is acknowledged by the agreed persistence mode, never by a disk append result.

**Retire.** A previous root stays protected until all three hold:
- its replacement is durably published;
- no recovery path the engine still permits can choose it, including the interrupted-checkpoint path and save-number checks;
- no active user (backup, export, restore) needs it, unless that user holds its own protection.

The engine supplies the proof, and the module persists the retirement before reclaiming. Roots are never retired on age, on checkpoint completion alone, or on a zero in-memory count. The module supports a configured, bounded number of roots, and does not rely on today's flow of one published root plus one in progress.

**Crashes.** An interruption between the two modules' commits leaves extra protected data, never missing data.
- Reconciliation at restart is conservative and idempotent.
- Root IDs are never recycled.
- Counts come from committed inventories.
- A root whose status cannot be established is kept, and unsafe reclaim is refused.

Full build, retirement and reconciliation rules: [details §7](tiered-storage-disk-specification.md#7-mapping-onto-the-current-checkpoint).

**Example.**
1. Checkpoint R1 refers to extent E.
2. A SET replaces the key, so E has no runtime references, but R1 still protects it.
3. E can retire, and its ID be reused, only after R2 is durable and R1 is no longer recoverable.
4. A crash before that point can still recover R1.

No per-key version is needed.

### 10.4 Locator integrity

A segment CRC proves that a record matches its own identity. It does not prove that a locator stored in a checkpoint is intact. Generations are mostly small and value lengths often repeat, so a corrupted ID can match another live extent and silently return another key's value. The plain `dump.kdb` format has no checksum today.

**Proposed rules.**
- Locator data is checksummed (format Joint).
- Recovery compares the locator stream, in order, with the separately checksummed root inventory.
- Any mismatch stops recovery; nothing is skipped or substituted.

A finite checksum makes undetected corruption unlikely, not impossible.

### 10.5 Persistence modes and disk capacity

**Current modes.** `appendfsync everysec` (the default) or `always`; `appendfsync no` means `everysec`. With the AOF off, snapshots come only from SAVE, BGSAVE and the shutdown save.

**Root lifetime.**
- With the AOF on, each checkpoint publishes a new root.
- With it off, the last save's root may stay protected indefinitely, and extents demoted after it are orphans after a crash.
- A replica with the AOF off does not checkpoint after a full sync, so its old dataset's root stays beside the new extents.

Details and examples: [details §8](tiered-storage-disk-specification.md#8-persistence-modes-and-disk-capacity).

**Disk capacity** covers, each reported separately: live extents, root-only extents, full-sync staging beside a still-protected old dataset, orphan bytes, the compaction reserve and headroom, and metadata.

**Durability policy (Joint).** The engine decides the logical durability policy for tiering; this design does not require the AOF.
- Surviving restart does not by itself say which logical writes survive, and demoting an unsaved key creates no durable mapping.
- Acknowledgement semantics never change silently.
- Clean shutdown, the crash rollback window, checkpoint compatibility, restore and full sync must be settled before enablement.
- A disk append is always durable before demotion installs it, even when the AOF policy allows recent logical writes to be lost.

### 10.6 Full sync, backup and replication

**Today,** a master builds its full-sync image in memory, a replica reads the whole payload into one buffer before loading a staging store, and BACKUP builds its base image in memory. With cold values, each of these would bring the whole dataset into RAM. Streaming full sync on both ends, a streaming backup base and streaming checkpoint load are Engine prerequisites (§13.4). The module's part is §8.3.

**Requirements.**
- Stream logical records, bound staging and reply bytes, keep checkpoint and replay ordering, and enforce the metadata fit.
- A replica uses its own UUID and IDs, tiers independently, and never serves incomplete state.
- A logical mutation that needs a cold value resolves it before applying, and before propagation where necessary.
- Disk corruption never becomes a missing key, or a replication of wrong data.
- The engine owns failover. The module cannot promise zero loss on asynchronous promotion.
- Supported commands, Lua/MULTI/EXEC, persistence and replication are production gates, not post-release items.

## 11. Testing and performance requirements

**Status of existing evidence.** No prototype result is a durability test. Earlier tests are regression evidence, not substitutes, and every milestone has executable stop conditions.

**Test layers.** Format/identity, I/O ownership, Loom, fault/crash, recovery, compaction and joint integration ([details §9](tiered-storage-disk-specification.md#9-correctness-invariants-and-test-matrix)).
- Loom models are bounded. They cover locks, atomics and abstract durable events, not tokio-uring, the kernel or power loss.
- Process kills do not simulate power loss. That needs a controlled durability model and a Linux fault rig, or equivalent controlled power-loss validation.

**Correctness invariants.** The guarantees in §3 and §5–§10 are collected as invariants I1–I19 in [details §9](tiered-storage-disk-specification.md#9-correctness-invariants-and-test-matrix), each with its planned test and substage.

**Performance.**
- **No hot-path regression (Agreed).** All-hot GET/SET must not regress with the feature built in, disabled, or enabled without demotion. Disk-only PRs add no common-path work.
- **Instruction counts (Agreed).** Use the existing tooling ([scripts/perf/run.sh](../../scripts/perf/run.sh)) under both I/O models, plus native throughput and tail latency. The acceptance threshold and noise treatment are Joint; the existing regression gate's tolerance is not adopted.
- **Disk performance** is measured on Linux NVMe through a verified direct-I/O path, against Garnet configurations and targets the maintainer provides.
- **No parity claim** before integrated acceptance.

Method: [details §10](tiered-storage-disk-specification.md#10-benchmark-method).

## 12. Incremental milestones and review gates

Each PR is small, targets master and can be reviewed on its own. No production code is written before Stage 1 agreement, and the prototypes remain standalone research.

| PR / substage | Scope | Gate |
| --- | --- | --- |
| 1 — design | This document; align interface, persistence protocol, disk format direction and benchmarks | Explicit maintainer and engine-team agreement; record unresolved items and ownership (§13.3) |
| 2a — codec and segments | Versioned encoders/decoders, checked alignment/limits, positional I/O test backend; no engine hooks | Golden/fault fixtures and bounded allocations; agree concrete format before compatibility promise |
| 2b — durable metadata and recovery | Store directory and lock, manifest/journal/checkpoint, allocator/extent identity, append barrier, restart; no reclaim of live files | Crash model and restart tests, bounded metadata replay, no acknowledged data loss under stated model |
| 2c — ownership/admission | Extent/physical leases, bounded tickets, direct reads, tokio-uring 0.5 adapter and bounded positional backend | Loom and fault tests for every ownership transition in §6.4; verified Linux direct I/O; no hot-path engine changes |
| 2d — root protection | Streamed root building/registration/retirement, locator checks, recovery reconciliation, recovery appends and reservations | Engine contract harness for the checkpoint mapping, including crashes at both-module boundaries |
| 2e — segment compaction | Durable relocation, safe unlink, budget/reserve, churn | Concurrent reader/Loom and crash matrix; sustained bounded disk use under stated workload/headroom |
| 2f — Linux benchmarks | Reproduction scripts, measurements and tuning | Agreed Garnet targets evaluated; evidence shared, no unsupported parity claims |
| 3 — joint integration | Engine cold reads through deferred execution, demotion/promotion, persistence and replication wiring | Engine prerequisites (§13.4) done; integrated crash/recovery/correctness, compatibility and performance gates; off by default until release readiness |

Substages may be split further. An earlier internal append API without root support is test-only and never wired into the live engine. Cross-team contract changes return to design review. Benchmarks can run in parallel after review, and good throughput never waives a correctness gate.

## 13. Decisions

### 13.1 Agreed by the maintainer

v1.4, durable SSD tier, compact optional tier room, extent identity, held-entry immutability, deferred execution, worker ring preference, no shard lock during reads, disabled default, demotion before eviction/separate disk cap, no hot GET/SET regression, instruction-count validation, Linux-driven slab changes and Garnet target.

Use extent IDs and generations instead of per-key versions for cold value identity.

"Deferred execution" is the direction for suspending cold reads; §3.3 states what the disk API requires from it.

### 13.2 Proposed by this design (not approved)

| Decision | Proposed answer |
| --- | --- |
| Logical persistence authority and disabled persistence | Separate tier-aware local checkpoint with full locators; logical AOF, replication and backups; the engine decides the logical durability policy |
| Cross-module ownership | Entry owns one runtime reference; value-level ownership when values leave entries; durable root inventories are separate; operation resources stay with the operation until terminal |
| Crash commit protocol | Synced data -> synced journal -> synced atomic manifest publication; group commits; refuse ambiguous recovery |
| Append contract | Successful append = bytes and mapping recoverable; data-synced completion is possible future work only |
| Recovery | Stream metadata and root inventory, validate required locators against the inventory; payload CRC on read plus optional strict streaming scrub; metadata cap |
| Physical format | Packed keyless records with CRC32C, aligned immutable batches, stable u32 ID/generation, no wrap; checksummed locator data |
| I/O backends | tokio-uring 0.5 worker adapter with abandon-only cancellation; bounded positional backend for Tokio/TLS, recovery and maintenance; same admission contract |
| Store directory | Dedicated directory; open refused without its exclusive lock |
| Limits and performance | Decide value/segment size, metadata budgets, compaction reserve, fsync/group targets, direct-I/O requirements and Garnet feature matrix from Linux evidence |

Persistence authority, ownership, the crash protocol and recovery block durable implementation, not just engine integration, so they must be agreed before coding. The remaining tunables can be settled with reproducible experiments once the interface and invariants are accepted. A larger durable extent table and persistent protection metadata may change the RAM-cost trade-off seen in the prototypes.

### 13.3 Cross-team interface decisions (Joint)

1. How deferred execution suspends and resumes a cold read; how tickets are held and completions observed (§3.3).
2. Policy for cold values in each execution context: Lua, MULTI/EXEC, multi-key writes, replica application, AOF replay (§3.3).
3. The value-level cold representation; clone, transfer and overflow rules; the destruction hook (§3.1).
4. Revalidation rules for demotion and read-modify-write (§3.2).
5. Local checkpoint file name and format; `dump.kdb` with tiering on; `--preload-file`; generation files (§10.2).
6. Root mapping onto the checkpoint sequence, and the retirement proof (§10.3).
7. Locator checksum format (§10.4).
8. Logical durability policy and persistence modes with tiering (§10.5).
9. Where SAVE runs with tiering on (§10.1).
10. Supported backends and platforms, including TLS and Tokio-model clients (§2, §6.2).
11. How disk memory is reported against `used_memory`, `maxmemory` and INFO (§6.3).
12. Store directory configuration (§2).
13. Hot-path acceptance threshold and noise treatment for instruction counts (§11).
14. The append durability level, if the §7 optimization is ever pursued.
15. Supported value sizes, commands and feature matrix for v1.4 (§1).

### 13.4 Production release blockers

Engine prerequisites:
1. Streaming full sync on master and replica, with bounded staging and demotion during load.
2. A streaming backup base.
3. Streaming local checkpoint load.
4. Memory-bounded AOF replay (streamed reading, with demotion during replay).
5. Cold-read suspension through deferred execution, for every connection type tiering supports (§13.3 #10).
6. An agreed policy for each execution context in §3.3.
7. The agreed persistence contract implemented (§13.3 #5–6). If the tier-aware local checkpoint is adopted, that means writing split by destination and the root protocol wired into the checkpoint.

Disk module:

8. Gates of substages 2a–2f met, including recovery beyond RAM and the Loom/fault ownership tests.
9. Linux NVMe direct-I/O results against agreed Garnet targets.

Joint:

10. Every §13.3 decision recorded, and the integrated crash/recovery, correctness, compatibility (restore, downgrade) and performance gates passed.

## 14. References

- [tiered-storage-disk-specification.md](tiered-storage-disk-specification.md): supporting detail and the engine behaviour behind this design.
- KiviDB: [PERSISTENCE.md](../PERSISTENCE.md), [EXEC_ATOMICITY.md](../EXEC_ATOMICITY.md), [IO_URING_BLOCKING_COMMANDS.md](../IO_URING_BLOCKING_COMMANDS.md).
- tokio-uring 0.5: [source at v0.5.0](https://github.com/tokio-rs/tokio-uring/tree/v0.5.0), [DESIGN.md](https://github.com/tokio-rs/tokio-uring/blob/v0.5.0/DESIGN.md).
- Linux: [statx(2)](https://man7.org/linux/man-pages/man2/statx.2.html), [open(2)](https://man7.org/linux/man-pages/man2/open.2.html), [fsync(2)](https://man7.org/linux/man-pages/man2/fsync.2.html), [io_uring_prep_cancel(3)](https://man7.org/linux/man-pages/man3/io_uring_prep_cancel.3.html). These describe OS behaviour; they do not prove the proposed protocol.
